//! What we know about the PipeWire graph, and the one place that brings sources, taps and
//! links in line with it.

use std::collections::{BTreeMap, HashMap};

use crossbeam_channel::Sender;
use pipewire::{
    core::CoreRc,
    link::Link,
    node::{Node, NodeListener},
    properties::properties,
    spa::utils::dict::DictRef,
};

use super::{
    links::{self, PortRef},
    tap::Tap,
};
use crate::capture::{CaptureEvent, TapId, TapSpec};
use crate::protocol::{Source, SourceId};

/// Desktop noise that is never worth recording.
const IGNORED_APPS: [&str; 1] = ["speech-dispatcher"];

pub struct SourceNode {
    serial: SourceId,
    /// The source this stream belongs to, set once its full props are known and then fixed,
    /// so a later title change never moves it out of a selection or a running recording.
    group: Option<SourceId>,
    app: String,
    title: String,
    playing: bool,
    _proxy: Node,
    _listener: NodeListener,
}

pub type NodeHandle = (Node, NodeListener);

pub struct Port {
    pub node: u32,
    pub output: bool,
    pub channel: String,
}

struct TapEntry {
    spec: TapSpec,
    tap: Tap,
}

pub struct Graph {
    core: CoreRc,
    events: Sender<CaptureEvent>,
    pub nodes: HashMap<u32, SourceNode>,
    pub ports: HashMap<u32, Port>,
    taps: BTreeMap<TapId, TapEntry>,
    links: HashMap<(u32, u32), Link>,
    sent_sources: Option<Vec<Source>>,
}

impl Graph {
    pub fn new(core: CoreRc, events: Sender<CaptureEvent>) -> Self {
        Self {
            core,
            events,
            nodes: HashMap::new(),
            ports: HashMap::new(),
            taps: BTreeMap::new(),
            links: HashMap::new(),
            sent_sources: None,
        }
    }

    pub fn set_taps(&mut self, specs: Vec<TapSpec>) {
        let removed: Vec<u32> = self
            .taps
            .iter()
            .filter(|(id, _)| !specs.iter().any(|s| s.id == **id))
            .filter_map(|(_, entry)| entry.tap.node_id())
            .collect();
        // The server drops a removed node's links itself; we only let go of our proxies.
        let ports = &self.ports;
        self.links
            .retain(|(_, input), _| !ports.get(input).is_some_and(|p| removed.contains(&p.node)));
        self.taps.retain(|id, _| specs.iter().any(|s| s.id == *id));
        for spec in specs {
            match self.taps.get_mut(&spec.id) {
                Some(entry) => entry.spec = spec,
                None => match Tap::new(&self.core, spec.id, self.events.clone()) {
                    Ok(tap) => {
                        self.taps.insert(spec.id, TapEntry { spec, tap });
                    }
                    Err(error) => {
                        let message = format!("could not create capture stream: {error}");
                        let _ = self.events.send(CaptureEvent::Failed(
                            crate::capture::CaptureError::AudioSystem(message),
                        ));
                    }
                },
            }
        }
        self.sync();
    }

    /// Adds a playback stream. It stays hidden until its first info brings the title.
    pub fn add_source(&mut self, id: u32, serial: String, app: String, node: NodeHandle) {
        let (proxy, listener) = node;
        let node = SourceNode {
            serial,
            group: None,
            app,
            title: String::new(),
            playing: false,
            _proxy: proxy,
            _listener: listener,
        };
        self.nodes.insert(id, node);
    }

    /// Applies an info update. Streams of one app with one title (a browser tab often opens
    /// several) become one source, because that is what people see and pick. Browsers name a
    /// new stream only once it plays, so a stream follows its title into the matching source.
    pub fn update_source(&mut self, id: u32, playing: bool, described: Option<(String, String)>) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        node.playing = playing;
        let Some((app, title)) = described else {
            self.sync();
            return;
        };
        node.app = app;
        node.title = title;
        let (own, serial) = (node.group.clone(), node.serial.clone());
        let mut others: Vec<(&u32, &SourceNode)> = self
            .nodes
            .iter()
            .filter(|(other, _)| **other != id)
            .collect();
        others.sort_by_key(|(other, _)| **other);
        let node = &self.nodes[&id];
        let matching: Vec<&SourceId> = others
            .iter()
            .filter(|(_, n)| n.app == node.app && n.title == node.title)
            .filter_map(|(_, n)| n.group.as_ref())
            .collect();
        let group = choose_group(own.as_ref(), &serial, &matching);
        if let Some(node) = self.nodes.get_mut(&id) {
            node.group = Some(group);
        }
        self.sync();
    }

    /// Call after every change: announces sources and fixes links.
    pub fn sync(&mut self) {
        self.announce_sources();
        self.reconcile_links();
    }

    fn announce_sources(&mut self) {
        let mut members: Vec<(&u32, &SourceNode)> = self.nodes.iter().collect();
        members.sort_by_key(|(id, _)| **id);
        let mut groups: BTreeMap<&SourceId, Source> = BTreeMap::new();
        for (_, node) in members {
            let Some(group) = &node.group else { continue };
            // The oldest stream names the source; any playing stream makes it playing.
            let source = groups.entry(group).or_insert_with(|| Source {
                id: group.clone(),
                app: node.app.clone(),
                title: node.title.clone(),
                playing: false,
            });
            source.playing |= node.playing;
        }
        let mut sources: Vec<Source> = groups.into_values().collect();
        sources.sort_by_key(|s| {
            (
                !s.playing,
                s.app.to_lowercase(),
                s.title.to_lowercase(),
                s.id.clone(),
            )
        });
        if self.sent_sources.as_ref() != Some(&sources) {
            self.sent_sources = Some(sources.clone());
            let _ = self.events.send(CaptureEvent::Sources(sources));
        }
    }

    fn reconcile_links(&mut self) {
        let mut wanted = Vec::new();
        for entry in self.taps.values() {
            let Some(tap_node) = entry.tap.node_id() else {
                continue;
            };
            let tap_ports = self.ports_of(tap_node, false);
            let members = self.nodes.iter().filter(|(_, n)| {
                n.group
                    .as_ref()
                    .is_some_and(|g| entry.spec.sources.contains(g))
            });
            for (&node_id, _) in members {
                for (out_port, in_port) in links::plan(&self.ports_of(node_id, true), &tap_ports) {
                    wanted.push((out_port, in_port, node_id, tap_node));
                }
            }
        }

        let stale: Vec<_> = self
            .links
            .keys()
            .filter(|key| !wanted.iter().any(|w| (w.0, w.1) == **key))
            .copied()
            .collect();
        for key in stale {
            if let Some(link) = self.links.remove(&key)
                && self.ports.contains_key(&key.0)
                && self.ports.contains_key(&key.1)
            {
                let _ = self.core.destroy_object(link);
            }
        }

        for (out_port, in_port, out_node, in_node) in wanted {
            if self.links.contains_key(&(out_port, in_port)) {
                continue;
            }
            let props = properties! {
                "link.output.node" => out_node.to_string(),
                "link.output.port" => out_port.to_string(),
                "link.input.node" => in_node.to_string(),
                "link.input.port" => in_port.to_string(),
                "object.linger" => "false",
            };
            if let Ok(link) = self.core.create_object::<Link>("link-factory", &props) {
                self.links.insert((out_port, in_port), link);
            }
        }
    }

    fn ports_of(&self, node: u32, output: bool) -> Vec<PortRef<'_>> {
        let mut ports: Vec<_> = self
            .ports
            .iter()
            .filter(|(_, p)| p.node == node && p.output == output)
            .map(|(&id, p)| PortRef {
                id,
                channel: p.channel.as_str(),
            })
            .collect();
        ports.sort_by_key(|p| p.id);
        ports
    }
}

/// The source a stream belongs to: its current one if that still matches its app and title,
/// else the matching source of other streams, else the one it has, else a new one of its own.
/// Never splitting a source keeps a running recording intact when a tab changes its title.
fn choose_group(own: Option<&SourceId>, serial: &str, matching: &[&SourceId]) -> SourceId {
    if let Some(own) = own.filter(|own| matching.contains(own)) {
        return own.clone();
    }
    matching
        .first()
        .map(|g| (*g).clone())
        .or_else(|| own.cloned())
        .unwrap_or_else(|| serial.to_owned())
}

/// Reads app and title of a playback stream; `None` for streams we never offer.
pub fn describe_source(props: &DictRef) -> Option<(String, String)> {
    let app = props
        .get("application.name")
        .or_else(|| props.get("node.description"))
        .or_else(|| props.get("node.name"))
        .unwrap_or("Unknown")
        .to_owned();
    if IGNORED_APPS.iter().any(|ignored| app.starts_with(ignored)) {
        return None;
    }
    let title = props.get("media.name").unwrap_or_default();
    // Generic names carry no information: "Playback" (Chrome, Discord, ...) and "AudioStream"
    // (Firefox and Zen, until the stream plays and gets the tab title).
    let generic = ["playback", "audiostream"]
        .iter()
        .any(|g| title.eq_ignore_ascii_case(g));
    let title = if generic || title == app { "" } else { title };
    Some((app, title.to_owned()))
}

pub fn port_from_props(props: &DictRef) -> Option<Port> {
    if props.get("port.monitor") == Some("true") {
        return None;
    }
    Some(Port {
        node: props.get("node.id")?.parse().ok()?,
        output: props.get("port.direction")? == "out",
        channel: props.get("audio.channel").unwrap_or("UNK").to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::choose_group;

    fn id(s: &str) -> String {
        s.to_owned()
    }

    #[test]
    fn first_stream_starts_its_own_source() {
        assert_eq!(choose_group(None, "7", &[]), "7");
    }

    #[test]
    fn second_stream_of_a_tab_joins_the_first() {
        assert_eq!(choose_group(None, "9", &[&id("7")]), "7");
    }

    #[test]
    fn renamed_stream_moves_to_the_matching_source() {
        // Zen: a new stream is "AudioStream" first and gets the tab title when it plays.
        assert_eq!(choose_group(Some(&id("9")), "9", &[&id("7")]), "7");
    }

    #[test]
    fn stream_keeps_its_source_while_it_still_matches() {
        assert_eq!(
            choose_group(Some(&id("7")), "9", &[&id("3"), &id("7")]),
            "7"
        );
    }

    #[test]
    fn title_change_without_match_keeps_the_source() {
        assert_eq!(choose_group(Some(&id("7")), "9", &[]), "7");
    }
}
