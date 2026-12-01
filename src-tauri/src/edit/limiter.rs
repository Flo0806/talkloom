//! A true-peak limiter at -1 dBTP on the mix: matching loudness or a loud speaker can never make
//! playback or an export clip, also not between samples. Below the ceiling it changes nothing,
//! bit for bit; above it, it turns the whole stereo frame down just enough, ahead of time.
//!
//! How: inter-sample peaks are found by 4x oversampling (as EBU R128 / BS.1770 measure true
//! peak). Each peak asks for a gain; a minimum over the look-ahead window followed by a moving
//! average of the same length gives a smooth gain that is never above what any peak asked for.
//! The audio is delayed by the look-ahead, so the gain is already down when the peak arrives.

use std::collections::VecDeque;

use super::render::CHANNELS;

/// -1 dBTP, the usual ceiling for files that are converted or streamed later.
pub const CEILING: f32 = 0.891_250_9;
/// -1.2 dB: a short interpolator reads high tones a little lower than a BS.1770 meter, so it
/// aims under the ceiling.
const AIM: f32 = 0.870_963_6;
const LOOKAHEAD_MS: f64 = 5.0;
const RELEASE_MS: f64 = 80.0;
const PHASES: usize = 4;
const TAPS: usize = 24;
/// The interpolated points lag the newest sample by up to this many frames.
const DETECT_LAG: usize = TAPS / 2;

pub struct Limiter {
    /// Polyphase interpolation filter, `PHASES` rows of `TAPS`.
    filter: [[f32; TAPS]; PHASES],
    /// The last `TAPS` samples per channel, newest first.
    history: [[f32; TAPS]; CHANNELS],
    /// Audio waiting for its gain, interleaved.
    delay: VecDeque<f32>,
    delay_frames: usize,
    /// Sliding minimum of the asked-for gains: (frame, gain), gains rising.
    hold: VecDeque<(u64, f32)>,
    hold_frames: u64,
    /// The last `average_frames` held gains and their sum.
    held: VecDeque<f32>,
    held_sum: f64,
    /// How many of `held` are below 1, so silence-free unity stays exactly 1.
    held_below: usize,
    average_frames: usize,
    gain: f32,
    release: f32,
    frame: u64,
}

impl Limiter {
    pub fn new(rate: u32) -> Self {
        let average_frames = ((LOOKAHEAD_MS * f64::from(rate) / 1000.0) as usize).max(1);
        let delay_frames = average_frames + DETECT_LAG;
        Self {
            filter: interpolation_filter(),
            history: [[0.0; TAPS]; CHANNELS],
            delay: VecDeque::from(vec![0.0; delay_frames * CHANNELS]),
            delay_frames,
            hold: VecDeque::new(),
            hold_frames: delay_frames as u64 + 1,
            held: VecDeque::from(vec![1.0; average_frames]),
            held_sum: average_frames as f64,
            held_below: 0,
            average_frames,
            gain: 1.0,
            release: (1.0 - (-1.0 / (RELEASE_MS * f64::from(rate) / 1000.0)).exp()) as f32,
            frame: 0,
        }
    }

    /// How many frames the output lags the input.
    pub fn latency(&self) -> usize {
        self.delay_frames
    }

    /// Limits interleaved stereo in place; the output is the input of `latency()` frames ago.
    pub fn process(&mut self, block: &mut [f32]) {
        for frame in block.chunks_exact_mut(CHANNELS) {
            let asked = self.asked_gain(frame);
            let target = self.smooth(asked);
            // Down at once, up slowly: both stay at or below what the peaks asked for.
            self.gain = if target <= self.gain {
                target
            } else {
                let next = self.gain + (target - self.gain) * self.release;
                if target - next < 1e-5 { target } else { next }
            };
            for sample in frame.iter_mut() {
                self.delay.push_back(*sample);
                let out = self.delay.pop_front().unwrap_or(0.0);
                *sample = if self.gain == 1.0 {
                    out
                } else {
                    out * self.gain
                };
            }
            self.frame += 1;
        }
    }

    /// The gain this frame's true peak asks for (1 when it is below the ceiling).
    fn asked_gain(&mut self, frame: &[f32]) -> f32 {
        let mut peak = 0.0f32;
        for (channel, &sample) in frame.iter().enumerate() {
            let history = &mut self.history[channel];
            history.copy_within(0..TAPS - 1, 1);
            history[0] = sample;
            peak = peak.max(sample.abs());
            for phase in &self.filter {
                let value: f32 = phase.iter().zip(history.iter()).map(|(h, x)| h * x).sum();
                peak = peak.max(value.abs());
            }
        }
        if peak > AIM { AIM / peak } else { 1.0 }
    }

    /// Minimum over the hold window, then the moving average over the look-ahead.
    fn smooth(&mut self, asked: f32) -> f32 {
        while self.hold.back().is_some_and(|&(_, g)| g >= asked) {
            self.hold.pop_back();
        }
        self.hold.push_back((self.frame, asked));
        while self
            .hold
            .front()
            .is_some_and(|&(f, _)| f + self.hold_frames <= self.frame)
        {
            self.hold.pop_front();
        }
        let held = self.hold.front().map_or(1.0, |&(_, g)| g);

        self.held.push_back(held);
        self.held_sum += f64::from(held);
        self.held_below += usize::from(held < 1.0);
        if let Some(old) = self.held.pop_front() {
            self.held_sum -= f64::from(old);
            self.held_below -= usize::from(old < 1.0);
        }
        if self.held_below == 0 {
            1.0
        } else {
            ((self.held_sum / self.average_frames as f64) as f32).min(1.0)
        }
    }
}

/// Windowed-sinc 4x interpolator: phase `p` gives the point `(p + 0.5) / 4` of a sample step
/// between two input samples (about `DETECT_LAG` frames back).
fn interpolation_filter() -> [[f32; TAPS]; PHASES] {
    let n = PHASES * TAPS;
    let center = (n as f64 - 1.0) / 2.0;
    let mut filter = [[0.0f32; TAPS]; PHASES];
    for (phase, row) in filter.iter_mut().enumerate() {
        let mut sum = 0.0;
        let mut taps = [0.0f64; TAPS];
        for (k, tap) in taps.iter_mut().enumerate() {
            let i = k * PHASES + phase;
            let t = (i as f64 - center) / PHASES as f64;
            let sinc = if t == 0.0 {
                1.0
            } else {
                (std::f64::consts::PI * t).sin() / (std::f64::consts::PI * t)
            };
            let x = i as f64 / (n as f64 - 1.0);
            let window = 0.42 - 0.5 * (2.0 * std::f64::consts::PI * x).cos()
                + 0.08 * (4.0 * std::f64::consts::PI * x).cos();
            *tap = sinc * window;
            sum += *tap;
        }
        for (out, tap) in row.iter_mut().zip(taps) {
            *out = (tap / sum) as f32;
        }
    }
    filter
}

#[cfg(test)]
mod tests {
    use super::*;
    use ebur128::{EbuR128, Mode};

    const RATE: u32 = 48_000;

    fn true_peak_db(samples: &[f32]) -> f64 {
        let mut meter = EbuR128::new(2, RATE, Mode::TRUE_PEAK).unwrap();
        meter.add_frames_f32(samples).unwrap();
        let peak = meter.true_peak(0).unwrap().max(meter.true_peak(1).unwrap());
        20.0 * peak.log10()
    }

    /// Runs a signal through and returns it aligned with the input (latency flushed).
    fn limit(input: &[f32]) -> Vec<f32> {
        let mut limiter = Limiter::new(RATE);
        let latency = limiter.latency() * CHANNELS;
        let mut buffer = input.to_vec();
        buffer.extend(std::iter::repeat_n(0.0, latency));
        for chunk in buffer.chunks_mut(1000 * CHANNELS) {
            limiter.process(chunk);
        }
        buffer.split_off(latency)
    }

    /// Speech-like: a few tones with a slow swell and some short loud bursts.
    fn signal(peak: f32, seconds: f32) -> Vec<f32> {
        let frames = (RATE as f32 * seconds) as usize;
        let mut raw: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let t = i as f32 / RATE as f32;
                let swell = 0.6 + 0.4 * (t * 1.3).sin();
                let burst = if (t * 3.0).fract() < 0.05 { 1.0 } else { 0.5 };
                let l = (t * 2.0 * std::f32::consts::PI * 220.0).sin() * 0.6
                    + (t * 2.0 * std::f32::consts::PI * 3_517.0).sin() * 0.4;
                let r = (t * 2.0 * std::f32::consts::PI * 11_987.0).sin();
                [l * swell * burst, r * swell * burst]
            })
            .collect();
        let max = raw.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        raw.iter_mut().for_each(|s| *s *= peak / max);
        raw
    }

    #[test]
    fn six_db_too_loud_comes_out_at_the_ceiling() {
        // Sample peak at +5 dBFS: 6 dB above the -1 dBTP ceiling.
        let input = signal(10f32.powf(5.0 / 20.0), 4.0);
        let output = limit(&input);
        let measured = true_peak_db(&output);
        assert!(measured <= -1.0, "true peak {measured:.3} dBTP");
        assert!(output.iter().all(|s| s.abs() <= CEILING));
        // It turns down, it does not mute.
        assert!(measured > -2.5, "true peak {measured:.3} dBTP");
    }

    #[test]
    fn high_tones_and_noise_stay_under_the_ceiling() {
        let loud = 10f32.powf(5.0 / 20.0);
        let frames = RATE as usize;
        let mut cases: Vec<(String, Vec<f32>)> = [1_000.0, 5_000.0, 10_000.0, 15_000.0, 19_000.0]
            .into_iter()
            .map(|hz: f32| {
                let tone = (0..frames)
                    .flat_map(|i| {
                        let v = (i as f32 / RATE as f32 * 2.0 * std::f32::consts::PI * hz + 0.3)
                            .sin()
                            * loud;
                        [v, -v]
                    })
                    .collect();
                (format!("{hz} Hz"), tone)
            })
            .collect();
        // Deterministic white noise.
        let mut seed = 0x2545_f491u32;
        let noise = (0..frames * CHANNELS)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * loud
            })
            .collect();
        cases.push(("noise".into(), noise));
        for (name, input) in cases {
            let measured = true_peak_db(&limit(&input));
            assert!(measured <= -1.0, "{name}: true peak {measured:.3} dBTP");
        }
    }

    #[test]
    fn just_over_the_ceiling_is_pulled_down() {
        let input = signal(10f32.powf(-0.6 / 20.0), 2.0);
        assert!(true_peak_db(&input) > -0.6);
        let measured = true_peak_db(&limit(&input));
        assert!(measured <= -1.0, "true peak {measured:.3} dBTP");
    }

    #[test]
    fn a_single_full_scale_spike_is_caught() {
        let mut input = vec![0.0; RATE as usize * CHANNELS];
        input[24_000 * CHANNELS] = 1.5;
        input[24_000 * CHANNELS + 3] = -1.5;
        let output = limit(&input);
        assert!(true_peak_db(&output) <= -1.0);
    }

    #[test]
    fn below_the_ceiling_nothing_changes() {
        // Sample peak at -3 dBFS, true peak a little higher but below -1 dBTP.
        let input = signal(10f32.powf(-3.0 / 20.0), 3.0);
        assert!(true_peak_db(&input) < -1.0);
        assert_eq!(limit(&input), input);
    }
}
