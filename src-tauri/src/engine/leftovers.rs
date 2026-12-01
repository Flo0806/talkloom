//! Recordings that were still open when the engine was hard-killed.

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::session::PARTIAL_SUFFIX;
use crate::flac;

pub struct Outcome {
    pub repaired: Vec<PathBuf>,
    pub failed: Vec<PathBuf>,
}

/// Finds `*.recording.flac` in the session folders under `root` and turns each into a normal,
/// complete file next to it. Unreadable ones are renamed so they are not retried forever.
pub fn repair_all(root: &Path) -> Outcome {
    let mut outcome = Outcome {
        repaired: Vec::new(),
        failed: Vec::new(),
    };
    for partial in find(root) {
        let stem = partial
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(PARTIAL_SUFFIX));
        let Some(stem) = stem.map(str::to_owned) else {
            continue;
        };
        let folder = partial.parent().unwrap_or(root);
        let target = (1..)
            .map(|n| {
                if n == 1 {
                    stem.clone()
                } else {
                    format!("{stem} {n}")
                }
            })
            .map(|name| folder.join(format!("{name}.flac")))
            .find(|p| !p.exists())
            .expect("a free name");

        match flac::repair(&partial, &target) {
            Ok(()) => {
                let _ = fs::remove_file(&partial);
                outcome.repaired.push(target);
            }
            Err(_) => {
                let _ = fs::remove_file(&target);
                let _ = fs::rename(&partial, folder.join(format!("{stem}.unreadable.flac")));
                outcome.failed.push(partial);
            }
        }
    }
    outcome
}

fn find(root: &Path) -> Vec<PathBuf> {
    let Ok(sessions) = fs::read_dir(root) else {
        return Vec::new();
    };
    sessions
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| fs::read_dir(entry.path()).ok())
        .flat_map(|files| files.flatten().map(|f| f.path()))
        .filter(|path| path.to_str().is_some_and(|p| p.ends_with(PARTIAL_SUFFIX)))
        .collect()
}
