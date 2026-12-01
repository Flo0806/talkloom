//! The models Talkloom downloads on first use. URLs point at fixed repository revisions and
//! every file is checked against its SHA-256, so a changed or broken download never runs.

use std::{
    fs::{self, File},
    io::{Read, Write},
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use sha2::{Digest, Sha256};
use thiserror::Error;

pub struct ModelFile {
    pub file_name: &'static str,
    url: &'static str,
    sha256: &'static str,
    pub size: u64,
}

/// Name shown in transcripts.
pub const WHISPER_NAME: &str = "Whisper large-v3-turbo (q8_0)";

pub const WHISPER: ModelFile = ModelFile {
    file_name: "ggml-large-v3-turbo-q8_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q8_0.bin",
    sha256: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
    size: 874_188_075,
};

pub const VAD: ModelFile = ModelFile {
    file_name: "ggml-silero-v5.1.2.bin",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v5.1.2.bin",
    sha256: "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf",
    size: 885_098,
};

const ALL: [&ModelFile; 2] = [&WHISPER, &VAD];

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("no connection to the download server")]
    Network,
    #[error("the download was damaged")]
    Checksum,
    #[error("cannot write the model file")]
    Write,
    #[error("cancelled")]
    Cancelled,
}

/// `~/.local/share/talkloom/models`; `TALKLOOM_MODELS` overrides it for tests.
pub fn dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TALKLOOM_MODELS") {
        return dir.into();
    }
    dirs::data_dir()
        .unwrap_or_default()
        .join("talkloom")
        .join("models")
}

pub fn path(model: &ModelFile) -> PathBuf {
    dir().join(model.file_name)
}

/// Checksums are verified when downloading; here the size is enough to spot a missing file.
pub fn ready() -> bool {
    ALL.iter()
        .all(|m| fs::metadata(path(m)).is_ok_and(|meta| meta.len() == m.size))
}

pub fn total_size() -> u64 {
    ALL.iter().map(|m| m.size).sum()
}

/// Downloads whatever is missing. `progress` gets (done, total) bytes over all files.
pub fn download(
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<(), DownloadError> {
    fs::create_dir_all(dir()).map_err(|_| DownloadError::Write)?;
    let total = total_size();
    let mut done = 0;
    for model in ALL {
        let target = path(model);
        if fs::metadata(&target).is_ok_and(|meta| meta.len() == model.size) {
            done += model.size;
            progress(done, total);
            continue;
        }
        let partial = target.with_extension("part");
        let result = fetch(model, &partial, cancel, |n| progress(done + n, total));
        if result.is_err() {
            let _ = fs::remove_file(&partial);
        }
        result?;
        fs::rename(&partial, &target).map_err(|_| DownloadError::Write)?;
        done += model.size;
    }
    Ok(())
}

fn fetch(
    model: &ModelFile,
    partial: &PathBuf,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<(), DownloadError> {
    let response = ureq::get(model.url)
        .call()
        .map_err(|_| DownloadError::Network)?;
    let mut body = response.into_body().into_reader();
    let mut file = File::create(partial).map_err(|_| DownloadError::Write)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let mut written = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let n = body.read(&mut buffer).map_err(|_| DownloadError::Network)?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n])
            .map_err(|_| DownloadError::Write)?;
        hasher.update(&buffer[..n]);
        written += n as u64;
        progress(written);
    }
    file.sync_all().map_err(|_| DownloadError::Write)?;
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if digest != model.sha256 {
        return Err(DownloadError::Checksum);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real network download with checksum check: `cargo test -- --ignored download_models`.
    #[test]
    #[ignore = "downloads about 875 MB"]
    fn download_models() {
        let cancel = AtomicBool::new(false);
        let mut last = 0;
        download(&cancel, |done, total| {
            let percent = done * 100 / total;
            if percent >= last + 10 {
                last = percent;
                eprintln!("{percent}%");
            }
        })
        .expect("download and checksum");
        assert!(ready());
    }
}
