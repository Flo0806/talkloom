//! Changes the sample rate of interleaved audio while it streams through. Transcription uses it
//! so a 3 h track is only ever held at 16 kHz (0.7 GB, not 2 GB at 48 kHz); the editor uses it to
//! play any file at the sound card's rate.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler as _};

pub struct Resampler {
    fft: Fft<f32>,
    channels: usize,
    ratio: f64,
    pending: Vec<f32>,
    chunk: Vec<f32>,
    out: Vec<f32>,
    /// Silence the filter puts in front of the signal, in frames; dropped like `process_all` does.
    delay_left: usize,
    frames_in: usize,
    frames_out: usize,
}

#[derive(Debug)]
pub struct ResampleFailed;

impl Resampler {
    pub fn new(from: u32, to: u32, channels: usize) -> Result<Self, ResampleFailed> {
        // 100 ms chunks divide evenly for common rates (48 kHz -> 4800, 44.1 kHz -> 4410).
        let chunk_in = (from as usize / 10).max(1);
        let fft = Fft::<f32>::new(
            from as usize,
            to as usize,
            chunk_in,
            channels,
            FixedSync::Input,
        )
        .map_err(|_| ResampleFailed)?;
        let chunk = vec![0.0; fft.output_frames_max() * channels];
        Ok(Self {
            delay_left: fft.output_delay(),
            ratio: f64::from(to) / f64::from(from),
            fft,
            channels,
            pending: Vec::new(),
            chunk,
            out: Vec::new(),
            frames_in: 0,
            frames_out: 0,
        })
    }

    /// Feeds interleaved samples; converted ones collect until `take` or `finish`.
    pub fn push(&mut self, samples: &[f32]) -> Result<(), ResampleFailed> {
        self.frames_in += samples.len() / self.channels;
        self.pending.extend_from_slice(samples);
        let mut used = 0;
        while (self.pending.len() - used) / self.channels >= self.fft.input_frames_next() {
            let need = self.fft.input_frames_next();
            used += self.process(used, need, None)? * self.channels;
        }
        self.pending.drain(..used);
        Ok(())
    }

    /// Hands out what is converted so far.
    pub fn take(&mut self) -> Vec<f32> {
        self.frames_out += self.out.len() / self.channels;
        std::mem::take(&mut self.out)
    }

    /// Converts the rest; together with everything taken it is exactly the input's length at
    /// the new rate.
    pub fn finish(mut self) -> Result<Vec<f32>, ResampleFailed> {
        let expected = (self.ratio * self.frames_in as f64).ceil() as usize;
        let rest = self.pending.len() / self.channels;
        if rest > 0 {
            self.process(0, rest, Some(rest))?;
        }
        while self.frames_out + self.out.len() / self.channels < expected {
            self.process(0, 0, Some(0))?;
        }
        let keep = expected.saturating_sub(self.frames_out) * self.channels;
        self.out.truncate(keep);
        Ok(self.out)
    }

    /// Processes `frames` frames from `pending` at sample `from`; returns frames consumed.
    fn process(
        &mut self,
        from: usize,
        frames: usize,
        partial: Option<usize>,
    ) -> Result<usize, ResampleFailed> {
        let need = self.fft.input_frames_next();
        let c = self.channels;
        // A partial last chunk still needs a full-size input buffer; the rest counts as silence.
        let padded;
        let input: &[f32] = if partial.is_some() {
            let mut buffer = vec![0.0; need * c];
            buffer[..frames * c].copy_from_slice(&self.pending[from..from + frames * c]);
            padded = buffer;
            &padded
        } else {
            &self.pending[from..from + need * c]
        };
        let input = InterleavedSlice::new(input, c, need).map_err(|_| ResampleFailed)?;
        let max_out = self.chunk.len() / c;
        let mut output = InterleavedSlice::new_mut(&mut self.chunk[..], c, max_out)
            .map_err(|_| ResampleFailed)?;
        let indexing = Indexing {
            partial_len: partial,
            ..Indexing::default()
        };
        let (used, produced) = self
            .fft
            .process_into_buffer(&input, &mut output, Some(&indexing))
            .map_err(|_| ResampleFailed)?;
        let skip = self.delay_left.min(produced);
        self.delay_left -= skip;
        self.out
            .extend_from_slice(&self.chunk[skip * c..produced * c]);
        Ok(if partial.is_some() { frames } else { used })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(frames: usize, channels: usize) -> Vec<f32> {
        (0..frames * channels)
            .map(|i| {
                let (f, c) = ((i / channels) as f32, (i % channels) as f32);
                (f * (0.013 + c * 0.004)).sin() * 0.5 + (f * 0.0021).cos() * 0.3
            })
            .collect()
    }

    fn whole(input: &[f32], from: u32, channels: usize) -> Vec<f32> {
        let frames = input.len() / channels;
        let mut r = Fft::<f32>::new(
            from as usize,
            16_000,
            from as usize / 10,
            channels,
            FixedSync::Input,
        )
        .unwrap();
        let adapter = InterleavedSlice::new(input, channels, frames).unwrap();
        r.process_all(&adapter, frames, None).unwrap().take_data()
    }

    fn streamed(
        input: &[f32],
        from: u32,
        channels: usize,
        pieces: &[usize],
        take_between: bool,
    ) -> Vec<f32> {
        let mut r = Resampler::new(from, 16_000, channels).unwrap();
        let (mut at, mut i, mut out) = (0, 0, Vec::new());
        while at < input.len() {
            let n = (pieces[i % pieces.len()] * channels).min(input.len() - at);
            r.push(&input[at..at + n]).unwrap();
            if take_between {
                out.extend(r.take());
            }
            at += n;
            i += 1;
        }
        out.extend(r.finish().unwrap());
        out
    }

    #[test]
    fn streaming_matches_resampling_everything_at_once() {
        for channels in [1, 2] {
            for (from, frames) in [
                (48_000, 48_000 * 3 + 1234),
                (44_100, 44_100 * 2 + 17),
                (32_000, 999),
            ] {
                let input = signal(frames, channels);
                let a = whole(&input, from, channels);
                for take_between in [false, true] {
                    let b = streamed(&input, from, channels, &[1152, 777, 4096, 1], take_between);
                    assert_eq!(a.len(), b.len(), "length at {from} Hz, {channels} ch");
                    let worst = a
                        .iter()
                        .zip(&b)
                        .map(|(x, y)| (x - y).abs())
                        .fold(0.0, f32::max);
                    assert!(worst < 1e-5, "{from} Hz, {channels} ch differs by {worst}");
                }
            }
        }
    }

    #[test]
    fn length_follows_the_rate() {
        let out = streamed(&signal(48_000 * 2, 2), 48_000, 2, &[4800], true);
        assert_eq!(out.len(), 32_000 * 2);
    }

    #[test]
    fn empty_input_gives_empty_output() {
        let r = Resampler::new(48_000, 16_000, 1).unwrap();
        assert!(r.finish().unwrap().is_empty());
    }
}
