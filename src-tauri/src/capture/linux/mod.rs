//! Linux capture on PipeWire. Runs the PipeWire main loop on its own thread; everything
//! PipeWire-related stays on that thread.

mod graph;
mod links;
mod tap;

use std::{cell::RefCell, rc::Rc, thread::JoinHandle};

use crossbeam_channel::Sender;
use pipewire::{
    self as pw,
    context::ContextRc,
    main_loop::MainLoopRc,
    node::{Node, NodeChangeMask, NodeState},
    types::ObjectType,
};

use super::{AudioCapture, CaptureError, CaptureEvent, CaptureHandle, TapSpec};
use graph::Graph;

enum Message {
    SetTaps(Vec<TapSpec>),
    Quit,
}

pub struct PipeWireCapture;

impl AudioCapture for PipeWireCapture {
    fn start(
        self: Box<Self>,
        events: Sender<CaptureEvent>,
    ) -> Result<Box<dyn CaptureHandle>, CaptureError> {
        let (sender, receiver) = pw::channel::channel();
        let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
        let thread = std::thread::Builder::new()
            .name("pipewire".into())
            .spawn(move || {
                if let Err(error) = run(events, receiver, &ready_tx) {
                    let _ = ready_tx.send(Err(error));
                }
            })
            .map_err(|e| CaptureError::AudioSystem(e.to_string()))?;

        ready_rx
            .recv()
            .map_err(|_| CaptureError::AudioSystem("capture thread ended".into()))??;
        Ok(Box::new(PipeWireHandle {
            sender,
            thread: Some(thread),
        }))
    }
}

struct PipeWireHandle {
    sender: pw::channel::Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

impl CaptureHandle for PipeWireHandle {
    fn set_taps(&self, taps: Vec<TapSpec>) {
        let _ = self.sender.send(Message::SetTaps(taps));
    }
}

impl Drop for PipeWireHandle {
    fn drop(&mut self) {
        let _ = self.sender.send(Message::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    events: Sender<CaptureEvent>,
    receiver: pw::channel::Receiver<Message>,
    ready: &Sender<Result<(), CaptureError>>,
) -> Result<(), CaptureError> {
    let fail = |e: pw::Error| CaptureError::AudioSystem(e.to_string());
    pw::init();
    let mainloop = MainLoopRc::new(None).map_err(fail)?;
    let context = ContextRc::new(&mainloop, None).map_err(fail)?;
    let core = context.connect_rc(None).map_err(fail)?;
    let registry = core.get_registry_rc().map_err(fail)?;
    let graph = Rc::new(RefCell::new(Graph::new(core.clone(), events.clone())));

    let _core_listener = core
        .add_listener_local()
        .error({
            let (mainloop, events) = (mainloop.clone(), events.clone());
            move |id, _seq, res, message| {
                // Only a broken connection is fatal. The server also reports smaller things on
                // the core (a link it already removed, ...), and those must not stop capture.
                if id == pw::core::PW_ID_CORE && res == -libc::EPIPE {
                    let _ = events.send(CaptureEvent::Failed(CaptureError::AudioSystem(format!(
                        "PipeWire connection lost ({res}): {message}"
                    ))));
                    mainloop.quit();
                }
            }
        })
        .register();

    let _registry_listener = registry
        .add_listener_local()
        .global({
            let (graph, registry) = (graph.clone(), registry.downgrade());
            move |global| {
                let Some(props) = global.props else { return };
                match global.type_ {
                    ObjectType::Node if props.get("media.class") == Some("Stream/Output/Audio") => {
                        let Some(registry) = registry.upgrade() else {
                            return;
                        };
                        let Some((app, _)) = graph::describe_source(props) else {
                            return;
                        };
                        let Some(serial) = props.get("object.serial").map(str::to_owned) else {
                            return;
                        };
                        let Ok(proxy) = registry.bind::<Node, _>(global) else {
                            return;
                        };
                        let id = global.id;
                        let listener = proxy
                            .add_listener_local()
                            .info({
                                let graph = Rc::downgrade(&graph);
                                move |info| {
                                    let Some(graph) = graph.upgrade() else { return };
                                    // Props are only complete in an update that changed them.
                                    let described = info
                                        .change_mask()
                                        .contains(NodeChangeMask::PROPS)
                                        .then(|| info.props())
                                        .flatten()
                                        .and_then(graph::describe_source);
                                    let playing = matches!(info.state(), NodeState::Running);
                                    graph.borrow_mut().update_source(id, playing, described);
                                }
                            })
                            .register();
                        graph
                            .borrow_mut()
                            .add_source(id, serial, app, (proxy, listener));
                    }
                    ObjectType::Port => {
                        if let Some(port) = graph::port_from_props(props) {
                            let mut graph = graph.borrow_mut();
                            graph.ports.insert(global.id, port);
                            graph.sync();
                        }
                    }
                    _ => {}
                }
            }
        })
        .global_remove({
            let graph = graph.clone();
            move |id| {
                let mut graph = graph.borrow_mut();
                let removed = graph.nodes.remove(&id).is_some() | graph.ports.remove(&id).is_some();
                if removed {
                    graph.sync();
                }
            }
        })
        .register();

    let _receiver = receiver.attach(mainloop.loop_(), {
        let (graph, mainloop) = (graph.clone(), mainloop.clone());
        move |message| match message {
            Message::SetTaps(specs) => graph.borrow_mut().set_taps(specs),
            Message::Quit => mainloop.quit(),
        }
    });

    let _ = ready.send(Ok(()));
    mainloop.run();

    // Streams and links must go before the core they belong to.
    drop(_receiver);
    graph.borrow_mut().set_taps(Vec::new());
    Ok(())
}
