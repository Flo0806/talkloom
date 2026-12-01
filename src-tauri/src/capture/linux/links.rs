//! Which source port feeds which tap port. Pure, so it is easy to test.

/// A port with its PipeWire id and `audio.channel` (`FL`, `FR`, `MONO`, ...).
#[derive(Debug, Clone, Copy)]
pub struct PortRef<'a> {
    pub id: u32,
    pub channel: &'a str,
}

/// Pairs `(output port, input port)` that connect a source to a stereo tap.
/// Mono goes to both sides; unknown layouts alternate left/right so nothing is dropped.
pub fn plan(source: &[PortRef], tap: &[PortRef]) -> Vec<(u32, u32)> {
    let side = |channel: &str| tap.iter().find(|p| p.channel == channel).map(|p| p.id);
    let (Some(left), Some(right)) = (side("FL"), side("FR")) else {
        return Vec::new();
    };

    let mut pairs = Vec::new();
    for (index, port) in source.iter().enumerate() {
        match port.channel {
            "FL" => pairs.push((port.id, left)),
            "FR" => pairs.push((port.id, right)),
            "MONO" => pairs.extend([(port.id, left), (port.id, right)]),
            _ if source.len() == 1 => pairs.extend([(port.id, left), (port.id, right)]),
            _ => pairs.push((port.id, if index % 2 == 0 { left } else { right })),
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAP: [PortRef; 2] = [
        PortRef {
            id: 10,
            channel: "FL",
        },
        PortRef {
            id: 11,
            channel: "FR",
        },
    ];

    #[test]
    fn stereo_maps_side_to_side() {
        let source = [
            PortRef {
                id: 1,
                channel: "FR",
            },
            PortRef {
                id: 2,
                channel: "FL",
            },
        ];
        assert_eq!(plan(&source, &TAP), vec![(1, 11), (2, 10)]);
    }

    #[test]
    fn mono_feeds_both_sides() {
        assert_eq!(
            plan(
                &[PortRef {
                    id: 1,
                    channel: "MONO"
                }],
                &TAP
            ),
            vec![(1, 10), (1, 11)]
        );
    }

    #[test]
    fn single_unknown_channel_feeds_both_sides() {
        assert_eq!(
            plan(
                &[PortRef {
                    id: 1,
                    channel: "AUX0"
                }],
                &TAP
            ),
            vec![(1, 10), (1, 11)]
        );
    }

    #[test]
    fn surround_keeps_every_channel() {
        let source = [
            PortRef {
                id: 1,
                channel: "FL",
            },
            PortRef {
                id: 2,
                channel: "FR",
            },
            PortRef {
                id: 3,
                channel: "FC",
            },
            PortRef {
                id: 4,
                channel: "LFE",
            },
        ];
        assert_eq!(
            plan(&source, &TAP),
            vec![(1, 10), (2, 11), (3, 10), (4, 11)]
        );
    }

    #[test]
    fn tap_without_ports_yet_plans_nothing() {
        assert!(
            plan(
                &[PortRef {
                    id: 1,
                    channel: "FL"
                }],
                &TAP[..1]
            )
            .is_empty()
        );
    }
}
