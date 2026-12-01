//! Any common audio file in, 16 kHz mono f32 out (what Whisper expects). Pure Rust, so
//! nobody has to install ffmpeg.

use std::{fs::File, path::Path};

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error as DecodeError,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};
use thiserror::Error;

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
    let (mono, rate) = decode_mono(path)?;
    resample(&mono, rate)
}

fn decode_mono(path: &Path) -> Result<(Vec<f32>, u32), AudioError> {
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

    let (mut mono, mut rate, mut interleaved) = (Vec::new(), 0, Vec::<f32>::new());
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
        rate = buffer.spec().rate();
        let channels = buffer.spec().channels().count().max(1);
        interleaved.resize(buffer.samples_interleaved(), 0.0);
        buffer.copy_to_slice_interleaved(&mut interleaved);
        mono.extend(
            interleaved
                .chunks_exact(channels)
                .map(|frame| frame.iter().sum::<f32>() / channels as f32),
        );
    }
    if rate == 0 {
        return Err(AudioError::Format);
    }
    Ok((mono, rate))
}

fn resample(mono: &[f32], rate: u32) -> Result<Vec<f32>, AudioError> {
    if rate == WHISPER_RATE || mono.is_empty() {
        return Ok(mono.to_vec());
    }
    let chunk = (rate as usize / 10).max(1);
    let mut resampler = Fft::<f32>::new(
        rate as usize,
        WHISPER_RATE as usize,
        chunk,
        1,
        FixedSync::Input,
    )
    .map_err(|_| AudioError::Resample)?;
    let input = InterleavedSlice::new(mono, 1, mono.len()).map_err(|_| AudioError::Resample)?;
    let output = resampler
        .process_all(&input, mono.len(), None)
        .map_err(|_| AudioError::Resample)?;
    Ok(output.take_data())
}
