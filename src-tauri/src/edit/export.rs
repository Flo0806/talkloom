//! Writes an edit to a file: the mix, or one file per track. FLAC or WAV by the file extension.

use std::{
    fs::File,
    io::{self, BufWriter, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use thiserror::Error;

use super::{
    model::EditModel,
    render::{CHANNELS, Renderer},
};
use crate::flac::Encoder;

pub const RATE: u32 = 48_000;
const BLOCK_FRAMES: usize = 8192;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("cannot read a track")]
    Read,
    #[error("cannot write the file")]
    Write,
    #[error("cancelled")]
    Cancelled,
}

/// `talkloom --export <edit.json> <out.flac|out.wav>`: exports a saved edit without a window, for
/// checks and scripts. Prints the time taken; exit code 1 on failure.
pub fn run() {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let [edit, out] = args.as_slice() else {
        eprintln!("usage: talkloom --export <edit.json> <out.flac|out.wav>");
        std::process::exit(2);
    };
    let model: EditModel = match std::fs::read(edit)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
    {
        Some(mut model) => {
            EditModel::complete(&mut model);
            model
        }
        None => {
            eprintln!("cannot read the edit {edit}");
            std::process::exit(1);
        }
    };
    let started = std::time::Instant::now();
    match export(&model, Path::new(out), &AtomicBool::new(false), |_| {}) {
        Ok(()) => println!(
            "exported {} ms of audio in {:.2} s",
            model.length(),
            started.elapsed().as_secs_f64()
        ),
        Err(error) => {
            eprintln!("export failed: {error}");
            std::process::exit(1);
        }
    }
}

/// Renders `model` into `path`; `progress` gets 0..1. Writes next to it first and replaces
/// `path` only when complete, so a failed or stopped export never damages an existing file.
pub fn export(
    model: &EditModel,
    path: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(f32),
) -> Result<(), ExportError> {
    export_all(&[(path.to_owned(), model.clone())], cancel, progress)
}

/// Several files as one export: all are rendered next to their place first and only then put
/// there together. A failure or a stop leaves every existing file as it was and no new one.
pub fn export_all(
    targets: &[(PathBuf, EditModel)],
    cancel: &AtomicBool,
    mut progress: impl FnMut(f32),
) -> Result<(), ExportError> {
    let count = targets.len().max(1) as f32;
    let partials: Vec<PathBuf> = targets.iter().map(|(path, _)| partial(path)).collect();
    let clean = |partials: &[PathBuf]| {
        for p in partials {
            let _ = std::fs::remove_file(p);
        }
    };
    for (index, ((path, model), part)) in targets.iter().zip(&partials).enumerate() {
        let result = write(model, path, part, cancel, |f| {
            progress((index as f32 + f) / count);
        });
        if let Err(error) = result {
            clean(&partials);
            return Err(error);
        }
    }
    for (at, ((path, _), part)) in targets.iter().zip(&partials).enumerate() {
        if std::fs::rename(part, path).is_err() {
            clean(&partials[at..]);
            return Err(ExportError::Write);
        }
    }
    Ok(())
}

fn partial(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    path.with_file_name(format!(".{}.part", name.unwrap_or_default()))
}

fn write(
    model: &EditModel,
    path: &Path,
    partial: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(f32),
) -> Result<(), ExportError> {
    let mut renderer = Renderer::new(model, RATE).map_err(|_| ExportError::Read)?;
    let total = (model.length() * u64::from(RATE) / 1000).max(1);
    let wav = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
    let mut sink: Box<dyn Sink> = if wav {
        Box::new(Wav::create(partial).map_err(|_| ExportError::Write)?)
    } else {
        Box::new(
            Encoder::create_float(partial, RATE, CHANNELS as u32)
                .map_err(|_| ExportError::Write)?,
        )
    };
    let mut buffer = vec![0.0; BLOCK_FRAMES * CHANNELS];
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        let frames = renderer
            .render(&mut buffer)
            .map_err(|_| ExportError::Read)?;
        if frames == 0 {
            break;
        }
        sink.write(&buffer[..frames * CHANNELS])
            .map_err(|_| ExportError::Write)?;
        done += frames as u64;
        progress((done as f64 / total as f64).min(1.0) as f32);
    }
    sink.finish().map_err(|_| ExportError::Write)
}

trait Sink {
    fn write(&mut self, samples: &[f32]) -> io::Result<()>;
    fn finish(self: Box<Self>) -> io::Result<()>;
}

impl Sink for Encoder {
    fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        self.write_float(samples).map_err(io::Error::other)
    }
    fn finish(self: Box<Self>) -> io::Result<()> {
        Encoder::finish(*self).map_err(io::Error::other)
    }
}

/// 16-bit PCM WAV, the format every program opens.
struct Wav {
    file: BufWriter<File>,
    bytes: u32,
}

impl Wav {
    fn create(path: &Path) -> io::Result<Self> {
        let mut wav = Self {
            file: BufWriter::new(File::create(path)?),
            bytes: 0,
        };
        wav.header()?;
        Ok(wav)
    }

    fn header(&mut self) -> io::Result<()> {
        let channels = CHANNELS as u16;
        let block = channels * 2;
        self.file.write_all(b"RIFF")?;
        self.file
            .write_all(&36u32.saturating_add(self.bytes).to_le_bytes())?;
        self.file.write_all(b"WAVEfmt ")?;
        self.file.write_all(&16u32.to_le_bytes())?;
        self.file.write_all(&1u16.to_le_bytes())?;
        self.file.write_all(&channels.to_le_bytes())?;
        self.file.write_all(&RATE.to_le_bytes())?;
        self.file
            .write_all(&(RATE * u32::from(block)).to_le_bytes())?;
        self.file.write_all(&block.to_le_bytes())?;
        self.file.write_all(&16u16.to_le_bytes())?;
        self.file.write_all(b"data")?;
        self.file.write_all(&self.bytes.to_le_bytes())
    }
}

impl Sink for Wav {
    fn write(&mut self, samples: &[f32]) -> io::Result<()> {
        for sample in samples {
            let value = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            self.file.write_all(&value.to_le_bytes())?;
        }
        self.bytes = self.bytes.saturating_add((samples.len() * 2) as u32);
        Ok(())
    }

    fn finish(mut self: Box<Self>) -> io::Result<()> {
        // The sizes in the header are known only now.
        self.file.seek(SeekFrom::Start(0))?;
        self.header()?;
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::model::{EditCommand, Track};
    use crate::media::Reader;

    fn source(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("in.flac");
        let mut encoder = Encoder::create_float(&path, RATE, 2).unwrap();
        encoder
            .write_float(&vec![0.25; RATE as usize * 2 * 4])
            .unwrap();
        encoder.finish().unwrap();
        path
    }

    fn model(path: std::path::PathBuf) -> EditModel {
        EditModel::with_tracks(vec![Track {
            id: 1,
            path,
            name: "A".into(),
            length_ms: 4000,
            gain_db: 0.0,
            muted: false,
            solo: false,
            clips: Vec::new(),
        }])
    }

    fn frames(path: &Path) -> usize {
        let mut reader = Reader::open(path).unwrap();
        let (mut block, mut total) = (Vec::new(), 0);
        while reader.next_block(&mut block) {
            total += block.len() / reader.channels;
        }
        total
    }

    #[test]
    fn flac_and_wav_have_the_edited_length() {
        let dir = std::env::temp_dir().join(format!("talkloom-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut m = model(source(&dir));
        m.apply(&EditCommand::Remove {
            start_ms: 1000,
            end_ms: 2500,
            close_gap: true,
            tracks: Vec::new(),
        });
        let cancel = AtomicBool::new(false);
        for name in ["out.flac", "out.wav"] {
            let out = dir.join(name);
            let mut last = 0.0;
            export(&m, &out, &cancel, |p| last = p).unwrap();
            assert_eq!(frames(&out), RATE as usize * 5 / 2, "{name}");
            assert!((last - 1.0).abs() < 1e-6);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cancelled_export_leaves_no_file_and_keeps_the_old_one() {
        let dir = std::env::temp_dir().join(format!("talkloom-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let m = model(source(&dir));
        let out = dir.join("out.flac");
        let result = export(&m, &out, &AtomicBool::new(true), |_| {});
        assert!(matches!(result, Err(ExportError::Cancelled)));
        assert!(!out.exists());
        std::fs::write(&out, b"older export").unwrap();
        let result = export(&m, &out, &AtomicBool::new(true), |_| {});
        assert!(matches!(result, Err(ExportError::Cancelled)));
        assert_eq!(std::fs::read(&out).unwrap(), b"older export");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            2,
            "only in.flac and out.flac"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn several_files_are_all_or_nothing() {
        let dir = std::env::temp_dir().join(format!("talkloom-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let good = model(source(&dir));
        let mut broken = good.clone();
        broken.tracks[0].path = dir.join("gone.flac");
        let (mix, track) = (dir.join("Mix.flac"), dir.join("Mix - A.flac"));
        std::fs::write(&mix, b"older export").unwrap();
        let result = export_all(
            &[(mix.clone(), good.clone()), (track.clone(), broken)],
            &AtomicBool::new(false),
            |_| {},
        );
        assert!(matches!(result, Err(ExportError::Read)));
        assert_eq!(std::fs::read(&mix).unwrap(), b"older export");
        assert!(!track.exists());
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            2,
            "in.flac and Mix.flac"
        );
        export_all(
            &[(mix.clone(), good.clone()), (track.clone(), good)],
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        assert_eq!(frames(&mix), RATE as usize * 4);
        assert_eq!(frames(&track), RATE as usize * 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unwritable_place_fails_cleanly() {
        let dir = std::env::temp_dir().join(format!("talkloom-nowrite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let m = model(source(&dir));
        let out = dir.join("no such folder").join("out.flac");
        let result = export(&m, &out, &AtomicBool::new(false), |_| {});
        assert!(matches!(result, Err(ExportError::Write)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
