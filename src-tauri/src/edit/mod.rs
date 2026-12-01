//! The editor: tracks on one timeline, stretches removed, volumes set. Files are never changed;
//! an edit is a list of commands on top of them.

pub mod model;
pub mod render;
