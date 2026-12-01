//! One recording: a folder with one file per writer. Files are written as `*.recording.flac`
//! and get their real name only when finished cleanly.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use crate::{
    capture::{CHANNELS, SAMPLE_RATE, TapId},
    flac::{Encoder, FlacError},
};

pub const PARTIAL_SUFFIX: &str = ".recording.flac";

struct Writer {
    encoder: Encoder,
    partial: PathBuf,
    target: PathBuf,
}

pub struct Session {
    pub folder: PathBuf,
    writers: HashMap<TapId, Writer>,
    /// Frames written by the first tap; the clock shown to the user.
    frames: u64,
    clock_tap: Option<TapId>,
}

impl Session {
    /// `files` maps each tap to the file name (without extension) it is recorded into.
    pub fn start(root: &Path, files: &[(TapId, String)]) -> Result<Self, FlacError> {
        let stamp = jiff::Zoned::now().strftime("%Y-%m-%d %H-%M-%S").to_string();
        let folder = numbered(&stamp)
            .map(|n| root.join(n))
            .find(|p| !p.exists())
            .expect("a free name");
        fs::create_dir_all(&folder).map_err(|_| FlacError::Create(folder.display().to_string()))?;

        let mut writers = HashMap::new();
        for (tap, name) in files {
            let free = |n: &String| {
                !folder.join(format!("{n}.flac")).exists()
                    && !folder.join(format!("{n}{PARTIAL_SUFFIX}")).exists()
            };
            let name = numbered(&sanitize(name)).find(free).expect("a free name");
            let (partial, target) = (
                folder.join(format!("{name}{PARTIAL_SUFFIX}")),
                folder.join(format!("{name}.flac")),
            );
            let encoder = Encoder::create_float(&partial, SAMPLE_RATE, CHANNELS)?;
            writers.insert(
                *tap,
                Writer {
                    encoder,
                    partial,
                    target,
                },
            );
        }
        let clock_tap = files.first().map(|(tap, _)| *tap);
        Ok(Self {
            folder,
            writers,
            frames: 0,
            clock_tap,
        })
    }

    pub fn write(&mut self, tap: TapId, samples: &[f32]) -> Result<(), FlacError> {
        let Some(writer) = self.writers.get_mut(&tap) else {
            return Ok(());
        };
        writer.encoder.write_float(samples)?;
        if Some(tap) == self.clock_tap {
            self.frames += (samples.len() / CHANNELS as usize) as u64;
        }
        Ok(())
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.frames * 1000 / u64::from(SAMPLE_RATE)
    }

    /// Finishes every file, even if one fails, and returns the finished paths.
    pub fn finish(self) -> (Vec<PathBuf>, Vec<FlacError>) {
        let (mut files, mut errors) = (Vec::new(), Vec::new());
        for writer in self.writers.into_values() {
            match writer.encoder.finish().and_then(|()| {
                fs::rename(&writer.partial, &writer.target)
                    .map_err(|_| FlacError::Create(writer.target.display().to_string()))
            }) {
                Ok(()) => files.push(writer.target),
                Err(error) => errors.push(error),
            }
        }
        files.sort();
        (files, errors)
    }

    pub fn taps(&self) -> impl Iterator<Item = TapId> + '_ {
        self.writers.keys().copied()
    }
}

/// File-system safe name that still reads like the source ("Firefox - Lofi Beats").
pub fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned
        .trim_matches('.')
        .chars()
        .take(80)
        .collect::<String>();
    if cleaned.is_empty() {
        "Audio".into()
    } else {
        cleaned
    }
}

/// `name`, `name 2`, `name 3`, ...
fn numbered(name: &str) -> impl Iterator<Item = String> + '_ {
    (1..).map(move |n| {
        if n == 1 {
            name.to_owned()
        } else {
            format!("{name} {n}")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_keeps_readable_names() {
        assert_eq!(sanitize("Firefox - Lofi Beats"), "Firefox - Lofi Beats");
        assert_eq!(sanitize("a/b:c?"), "a b c");
        assert_eq!(sanitize("  ..  "), "Audio");
        assert_eq!(sanitize("x\ny"), "x y");
    }
}
