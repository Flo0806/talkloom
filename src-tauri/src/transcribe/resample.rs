//! Converts mono audio to 16 kHz while it is being decoded, so a 3 h track never sits in memory
//! at its original rate (2 GB at 48 kHz) but only as the 16 kHz result (0.7 GB).

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler};

pub struct Downsampler {
    resampler: Fft<f32>,
    ratio: f64,
    pending: Vec<f32>,
    chunk: Vec<f32>,
    out: Vec<f32>,
    /// Silence the filter puts in front of the signal; dropped, as `process_all` does.
    delay_left: usize,
    total_in: usize,
}

pub struct ResampleFailed;

impl Downsampler {
    pub fn new(from: u32, to: u32) -> Result<Self, ResampleFailed> {
        // 100 ms chunks divide evenly for common rates (48 kHz -> 4800, 44.1 kHz -> 4410).
        let chunk_in = (from as usize / 10).max(1);
        let resampler = Fft::<f32>::new(from as usize, to as usize, chunk_in, 1, FixedSync::Input)
            .map_err(|_| ResampleFailed)?;
        let chunk = vec![0.0; resampler.output_frames_max()];
        Ok(Self {
            delay_left: resampler.output_delay(),
            ratio: f64::from(to) / f64::from(from),
            resampler,
            pending: Vec::new(),
            chunk,
            out: Vec::new(),
            total_in: 0,
        })
    }

    pub fn push(&mut self, samples: &[f32]) -> Result<(), ResampleFailed> {
        self.total_in += samples.len();
        self.pending.extend_from_slice(samples);
        let mut used = 0;
        while self.pending.len() - used >= self.resampler.input_frames_next() {
            let need = self.resampler.input_frames_next();
            used += self.process(used, need, None)?;
        }
        self.pending.drain(..used);
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<f32>, ResampleFailed> {
        let expected = (self.ratio * self.total_in as f64).ceil() as usize;
        let rest = self.pending.len();
        if rest > 0 {
            self.process(0, rest, Some(rest))?;
        }
        // Pump silence until the delayed tail is out, then cut to the exact length.
        while self.out.len() < expected {
            self.process(0, 0, Some(0))?;
        }
        self.out.truncate(expected);
        Ok(self.out)
    }

    fn process(
        &mut self,
        from: usize,
        len: usize,
        partial: Option<usize>,
    ) -> Result<usize, ResampleFailed> {
        let need = self.resampler.input_frames_next();
        // A partial last chunk still needs a full-size input buffer; the rest counts as silence.
        let padded;
        let input: &[f32] = if partial.is_some() {
            padded = {
                let mut buffer = vec![0.0; need];
                buffer[..len].copy_from_slice(&self.pending[from..from + len]);
                buffer
            };
            &padded
        } else {
            &self.pending[from..from + need]
        };
        let input = InterleavedSlice::new(input, 1, need).map_err(|_| ResampleFailed)?;
        let frames_out = self.chunk.len();
        let mut output = InterleavedSlice::new_mut(&mut self.chunk[..], 1, frames_out)
            .map_err(|_| ResampleFailed)?;
        let indexing = Indexing {
            partial_len: partial,
            ..Indexing::default()
        };
        let (used, produced) = self
            .resampler
            .process_into_buffer(&input, &mut output, Some(&indexing))
            .map_err(|_| ResampleFailed)?;
        let skip = self.delay_left.min(produced);
        self.delay_left -= skip;
        self.out.extend_from_slice(&self.chunk[skip..produced]);
        Ok(if partial.is_some() { len } else { used })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| ((i as f32) * 0.013).sin() * 0.5 + ((i as f32) * 0.0021).cos() * 0.3)
            .collect()
    }

    fn whole(input: &[f32], from: u32) -> Vec<f32> {
        let mut r = Fft::<f32>::new(
            from as usize,
            16_000,
            from as usize / 10,
            1,
            FixedSync::Input,
        )
        .unwrap();
        let adapter = InterleavedSlice::new(input, 1, input.len()).unwrap();
        r.process_all(&adapter, input.len(), None)
            .unwrap()
            .take_data()
    }

    fn streamed(input: &[f32], from: u32, pieces: &[usize]) -> Vec<f32> {
        let mut d = Downsampler::new(from, 16_000).ok().unwrap();
        let (mut at, mut i) = (0, 0);
        while at < input.len() {
            let n = pieces[i % pieces.len()].min(input.len() - at);
            d.push(&input[at..at + n]).ok().unwrap();
            at += n;
            i += 1;
        }
        d.finish().ok().unwrap()
    }

    #[test]
    fn streaming_matches_resampling_everything_at_once() {
        for (from, len) in [
            (48_000, 48_000 * 3 + 1234),
            (44_100, 44_100 * 2 + 17),
            (32_000, 999),
        ] {
            let input = signal(len);
            let a = whole(&input, from);
            let b = streamed(&input, from, &[1152, 777, 4096, 1]);
            assert_eq!(a.len(), b.len(), "length at {from} Hz");
            let worst = a
                .iter()
                .zip(&b)
                .map(|(x, y)| (x - y).abs())
                .fold(0.0, f32::max);
            assert!(worst < 1e-5, "{from} Hz differs by {worst}");
        }
    }

    #[test]
    fn length_follows_the_rate() {
        let out = streamed(&signal(48_000 * 2), 48_000, &[4800]);
        assert_eq!(out.len(), 32_000);
    }

    #[test]
    fn empty_input_gives_empty_output() {
        let d = Downsampler::new(48_000, 16_000).ok().unwrap();
        assert!(d.finish().ok().unwrap().is_empty());
    }
}
