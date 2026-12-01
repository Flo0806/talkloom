//! The waveform of a track: its loudest sample per 10 ms, one byte each (a 3 h track is about
//! 1 MB). Computed once per file version and kept in the app's data folder.

use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use sha2::{Digest, Sha256};

use crate::media::{AudioError, Reader};

pub const PER_SECOND: u32 = 100;

pub struct Peaks {
    pub values: Vec<u8>,
    pub length_ms: u64,
}

/// Peaks of `path`, from the cache when the file has not changed since.
pub fn load(path: &Path, cache_dir: &Path) -> Result<Peaks, AudioError> {
    let cache = cache_file(path, cache_dir);
    if let Some(peaks) = cache.as_ref().and_then(|c| read_cache(c)) {
        return Ok(peaks);
    }
    let peaks = compute(path)?;
    if let Some(cache) = cache {
        let _ = fs::create_dir_all(cache_dir);
        let mut bytes = peaks.length_ms.to_le_bytes().to_vec();
        bytes.extend_from_slice(&peaks.values);
        let _ = fs::write(cache, bytes);
    }
    Ok(peaks)
}

pub fn default_cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TALKLOOM_DATA") {
        return PathBuf::from(dir).join("peaks");
    }
    dirs::data_local_dir()
        .unwrap_or_default()
        .join("talkloom")
        .join("peaks")
}

fn compute(path: &Path) -> Result<Peaks, AudioError> {
    let mut reader = Reader::open(path)?;
    let channels = reader.channels;
    let bucket = (reader.rate / PER_SECOND).max(1) as usize;
    let (mut values, mut block) = (Vec::new(), Vec::new());
    let (mut peak, mut in_bucket, mut frames) = (0f32, 0usize, 0u64);
    while reader.next_block(&mut block) {
        for frame in block.chunks_exact(channels) {
            peak = frame.iter().fold(peak, |p, s| p.max(s.abs()));
            in_bucket += 1;
            if in_bucket == bucket {
                values.push(to_byte(peak));
                (peak, in_bucket) = (0.0, 0);
            }
        }
        frames += (block.len() / channels) as u64;
    }
    if in_bucket > 0 {
        values.push(to_byte(peak));
    }
    Ok(Peaks {
        values,
        length_ms: frames * 1000 / u64::from(reader.rate),
    })
}

/// Square root scale: quiet speech stays visible next to loud laughter.
fn to_byte(peak: f32) -> u8 {
    (peak.clamp(0.0, 1.0).sqrt() * 255.0).round() as u8
}

fn cache_file(path: &Path, dir: &Path) -> Option<PathBuf> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis();
    let key = format!("{}|{}|{modified}", path.display(), meta.len());
    let digest = Sha256::digest(key.as_bytes());
    let name: String = digest.iter().take(10).map(|b| format!("{b:02x}")).collect();
    Some(dir.join(format!("{name}.peaks")))
}

fn read_cache(cache: &Path) -> Option<Peaks> {
    let bytes = fs::read(cache).ok()?;
    let (head, values) = bytes.split_at_checked(8)?;
    let length_ms = u64::from_le_bytes(head.try_into().ok()?);
    Some(Peaks {
        values: values.to_vec(),
        length_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flac::Encoder;

    #[test]
    fn peaks_follow_the_level_and_are_cached() {
        let dir = std::env::temp_dir().join(format!("talkloom-peaks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.flac");
        let mut encoder = Encoder::create_float(&path, 48_000, 1).unwrap();
        // One second quiet, one second at full level.
        encoder.write_float(&vec![0.0; 48_000]).unwrap();
        encoder.write_float(&vec![1.0; 48_000]).unwrap();
        encoder.finish().unwrap();

        let cache = dir.join("cache");
        let peaks = load(&path, &cache).unwrap();
        assert_eq!(peaks.length_ms, 2000);
        assert_eq!(peaks.values.len(), 200);
        assert_eq!(peaks.values[50], 0);
        assert_eq!(peaks.values[150], 255);

        // From the cache now: changing the cached bytes shows up in the result.
        let cached = fs::read_dir(&cache)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut bytes = fs::read(&cached).unwrap();
        bytes[8] = 7;
        fs::write(&cached, bytes).unwrap();
        assert_eq!(load(&path, &cache).unwrap().values[0], 7);
        let _ = fs::remove_dir_all(&dir);
    }
}
