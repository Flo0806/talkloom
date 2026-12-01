//! Any common audio file, decoded block by block, with seeking. Pure Rust, so nobody has to
//! install ffmpeg.

use std::{fs::File, path::Path};

use symphonia::core::{
    codecs::audio::{AudioDecoder, AudioDecoderOptions},
    errors::Error as DecodeError,
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
    units::{Time, TimeBase},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("cannot open the file")]
    Open,
    #[error("not an audio file Talkloom can read")]
    Format,
    #[error("cannot convert the audio")]
    Resample,
}

pub struct Reader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    pub rate: u32,
    pub channels: usize,
    /// Frames to drop after a seek, which lands on the packet before the wanted time.
    skip: usize,
}

impl Reader {
    pub fn open(path: &Path) -> Result<Self, AudioError> {
        let file = File::open(path).map_err(|_| AudioError::Open)?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|_| AudioError::Format)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or(AudioError::Format)?;
        let (track_id, time_base) = (track.id, track.time_base);
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or(AudioError::Format)?;
        let rate = params.sample_rate.ok_or(AudioError::Format)?;
        let channels = params.channels.as_ref().map_or(1, |c| c.count()).max(1);
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|_| AudioError::Format)?;
        Ok(Self {
            format,
            decoder,
            track_id,
            time_base,
            rate,
            channels,
            skip: 0,
        })
    }

    /// The next block of interleaved samples at the file's rate and channel count, or `false`
    /// at the end. A cut-off end (hard-killed recording, broken download) ends early.
    pub fn next_block(&mut self, out: &mut Vec<f32>) -> bool {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) | Err(_) => return false,
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let buffer = match self.decoder.decode(&packet) {
                Ok(buffer) => buffer,
                Err(DecodeError::DecodeError(_)) => continue,
                Err(_) => return false,
            };
            // Files whose channel count only shows when decoding keep the count from the header;
            // a block that disagrees is mixed to fit rather than misread.
            let channels = buffer.spec().channels().count().max(1);
            out.resize(buffer.samples_interleaved(), 0.0);
            buffer.copy_to_slice_interleaved(&mut out[..]);
            if channels != self.channels {
                *out = remix(out, channels, self.channels);
            }
            let skip = (self.skip * self.channels).min(out.len());
            out.drain(..skip);
            self.skip -= skip / self.channels;
            if !out.is_empty() {
                return true;
            }
        }
    }

    /// Jumps so that the next block starts exactly at `ms`.
    pub fn seek(&mut self, ms: u64) -> Result<(), AudioError> {
        let time = Time::try_from_secs_f64(ms as f64 / 1000.0).ok_or(AudioError::Format)?;
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|_| AudioError::Format)?;
        self.decoder.reset();
        let gap = seeked
            .required_ts
            .get()
            .saturating_sub(seeked.actual_ts.get())
            .max(0);
        self.skip = match self.time_base {
            Some(base) => {
                let seconds =
                    gap as f64 * f64::from(base.numer.get()) / f64::from(base.denom.get());
                (seconds * f64::from(self.rate)).round() as usize
            }
            None => gap as usize,
        };
        Ok(())
    }
}

/// Mono to many by copying, many to fewer by averaging.
fn remix(input: &[f32], from: usize, to: usize) -> Vec<f32> {
    input
        .chunks_exact(from)
        .flat_map(|frame| {
            let mono = frame.iter().sum::<f32>() / from as f32;
            (0..to).map(move |c| {
                if from == 1 || to == 1 {
                    mono
                } else {
                    frame[c.min(from - 1)]
                }
            })
        })
        .collect()
}
