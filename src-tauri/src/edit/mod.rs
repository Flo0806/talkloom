//! The editor: tracks on one timeline, stretches removed, volumes set. Files are never changed;
//! an edit is a list of commands on top of them.

pub mod export;
pub mod limiter;
pub mod loudness;
pub mod model;
#[cfg(test)]
mod model_props;
pub mod peaks;
pub mod player;
pub mod render;
#[cfg(test)]
mod render_reference;
