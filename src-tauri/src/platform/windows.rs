use std::process::Command;

use crossbeam_channel::Sender;

/// Not wired up yet on this OS: a crashed app may leave the engine running.
pub fn tie_to_parent(_command: &mut Command) {}

/// Not wired up yet on this OS: the engine still finishes files when the app closes its stdin.
pub fn on_terminate(_notify: Sender<()>) {}
