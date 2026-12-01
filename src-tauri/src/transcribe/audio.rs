//! Any common audio file in, 16 kHz mono f32 out (what Whisper expects). Pure Rust, so
//! nobody has to install ffmpeg.

use std::{fs::File, path::Path};

use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error as DecodeError,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};
use thiserror::Error;

use super::resample::Downsampler;

pub const WHISPER_RATE: u32 = 16_000;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("cannot open the file")]
    Open,
    #[error("not an audio file Talkloom can read")]
    Format,
    #[error("cannot convert the audio")]
    Resample,
}

pub fn load(path: &Path) -> Result<Vec<f32>, AudioError> {
    let file = File::open(path).map_err(|_| AudioError::Open)?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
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
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(AudioError::Format)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|_| AudioError::Format)?;

    // Converted to 16 kHz packet by packet, so the file never sits in memory at its own rate.
    let mut sink: Option<Sink> = None;
    let (mut interleaved, mut mono) = (Vec::<f32>::new(), Vec::<f32>::new());
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A cut-off end (hard-killed recording, broken download) still yields what came before.
            Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(DecodeError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let rate = buffer.spec().rate();
        let channels = buffer.spec().channels().count().max(1);
        interleaved.resize(buffer.samples_interleaved(), 0.0);
        buffer.copy_to_slice_interleaved(&mut interleaved);
        mono.clear();
        mono.extend(
            interleaved
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() / channels as f32),
        );
        if sink.is_none() {
            sink = Some(Sink::new(rate)?);
        }
        if let Some(sink) = sink.as_mut() {
            sink.push(&mono)?;
        }
    }
    sink.ok_or(AudioError::Format)?.finish()
}

/// Collects 16 kHz audio, converting when the file has another rate.
enum Sink {
    Direct(Vec<f32>),
    Converted(Box<Downsampler>),
}

impl Sink {
    fn new(rate: u32) -> Result<Self, AudioError> {
        if rate == WHISPER_RATE {
            return Ok(Self::Direct(Vec::new()));
        }
        Downsampler::new(rate, WHISPER_RATE)
            .map(|d| Self::Converted(Box::new(d)))
            .map_err(|_| AudioError::Resample)
    }

    fn push(&mut self, mono: &[f32]) -> Result<(), AudioError> {
        match self {
            Self::Direct(out) => out.extend_from_slice(mono),
            Self::Converted(d) => d.push(mono).map_err(|_| AudioError::Resample)?,
        }
        Ok(())
    }

    fn finish(self) -> Result<Vec<f32>, AudioError> {
        match self {
            Self::Direct(out) => Ok(out),
            Self::Converted(d) => d.finish().map_err(|_| AudioError::Resample),
        }
    }
}
