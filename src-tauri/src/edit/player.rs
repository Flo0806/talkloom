//! Plays an edit on the default sound output. The renderer runs on its own thread and keeps a
//! short queue filled; the sound card's callback only copies from it. The position comes from
//! the samples the card actually took, so the playhead matches what is heard.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded, unbounded};
use thiserror::Error;

use super::{
    model::EditModel,
    render::{CHANNELS, Renderer},
};

const BLOCK_FRAMES: usize = 1024;
/// About a tenth of a second ahead at 48 kHz: enough against dropouts, short enough to react.
const QUEUE_BLOCKS: usize = 6;

#[derive(Debug, Error)]
pub enum PlayError {
    #[error("no sound output found")]
    NoOutput,
    #[error("the sound output refused to play: {0}")]
    Output(String),
    #[error("cannot read a track")]
    Read,
}

enum Control {
    Mix(EditModel),
}

pub struct Playback {
    stop: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    played: Arc<AtomicU64>,
    control: Sender<Control>,
    thread: Option<JoinHandle<()>>,
    from_ms: u64,
    rate: u32,
}

impl Playback {
    /// Starts playing `model` at edited time `from_ms`.
    pub fn start(model: &EditModel, from_ms: u64) -> Result<Self, PlayError> {
        let (stop, finished) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let played = Arc::new(AtomicU64::new(0));
        let (control, commands) = unbounded();
        let (ready_tx, ready_rx) = bounded(1);
        let model = model.clone();
        let thread = std::thread::Builder::new()
            .name("playback".into())
            .spawn({
                let (stop, finished, played) = (stop.clone(), finished.clone(), played.clone());
                move || {
                    run(
                        model, from_ms, &stop, &finished, &played, &commands, &ready_tx,
                    )
                }
            })
            .map_err(|e| PlayError::Output(e.to_string()))?;
        let rate = ready_rx
            .recv()
            .map_err(|_| PlayError::Output("playback thread ended".into()))??;
        Ok(Self {
            stop,
            finished,
            played,
            control,
            thread: Some(thread),
            from_ms,
            rate,
        })
    }

    /// Volumes, mute and solo while playing, without a jump.
    pub fn set_mix(&self, model: &EditModel) {
        let _ = self.control.send(Control::Mix(model.clone()));
    }

    /// The edited time being heard now.
    pub fn position_ms(&self) -> u64 {
        self.from_ms + self.played.load(Ordering::Relaxed) * 1000 / u64::from(self.rate)
    }

    /// The edit has played to its end.
    pub fn finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    model: EditModel,
    from_ms: u64,
    stop: &AtomicBool,
    finished: &Arc<AtomicBool>,
    played: &Arc<AtomicU64>,
    commands: &Receiver<Control>,
    ready: &Sender<Result<u32, PlayError>>,
) {
    let Output {
        stream,
        blocks,
        mut renderer,
        rate,
    } = match open_output(&model, from_ms, played) {
        Ok(output) => output,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok(rate));

    let mut pending: Option<Vec<f32>> = None;
    let mut ended = false;
    while !stop.load(Ordering::Relaxed) {
        for command in commands.try_iter() {
            let Control::Mix(model) = command;
            renderer.set_mix(&model);
        }
        if pending.is_none() && !ended {
            let mut block = vec![0.0; BLOCK_FRAMES * CHANNELS];
            match renderer.render(&mut block) {
                Ok(0) | Err(_) => ended = true,
                Ok(frames) => {
                    block.truncate(frames * CHANNELS);
                    pending = Some(block);
                }
            }
        }
        match pending.take() {
            Some(block) => match blocks.try_send(block) {
                Ok(()) => {}
                Err(TrySendError::Full(block)) => {
                    pending = Some(block);
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(TrySendError::Disconnected(_)) => break,
            },
            None if ended => {
                // Done once the card has taken everything that was queued.
                if blocks.is_empty() {
                    std::thread::sleep(Duration::from_millis(150));
                    finished.store(true, Ordering::Relaxed);
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            None => {}
        }
    }
    drop(stream);
}

struct Output {
    stream: cpal::Stream,
    blocks: Sender<Vec<f32>>,
    renderer: Renderer,
    rate: u32,
}

fn open_output(
    model: &EditModel,
    from_ms: u64,
    played: &Arc<AtomicU64>,
) -> Result<Output, PlayError> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or(PlayError::NoOutput)?;
    let config = device
        .default_output_config()
        .map_err(|e| PlayError::Output(e.to_string()))?;
    let rate = config.sample_rate();
    let channels = usize::from(config.channels());
    let mut renderer = Renderer::new(model, rate).map_err(|_| PlayError::Read)?;
    renderer.seek(from_ms).map_err(|_| PlayError::Read)?;
    let (blocks, queue) = bounded::<Vec<f32>>(QUEUE_BLOCKS);
    let stream = build_stream(&device, config.into(), channels, queue, played.clone())?;
    stream
        .play()
        .map_err(|e| PlayError::Output(e.to_string()))?;
    Ok(Output {
        stream,
        blocks,
        renderer,
        rate,
    })
}

fn build_stream(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    blocks: Receiver<Vec<f32>>,
    played: Arc<AtomicU64>,
) -> Result<cpal::Stream, PlayError> {
    let mut current: Vec<f32> = Vec::new();
    let mut at = 0;
    device
        .build_output_stream(
            config,
            move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let mut frames = 0u64;
                for frame in out.chunks_mut(channels) {
                    if at >= current.len() {
                        match blocks.try_recv() {
                            Ok(block) => (current, at) = (block, 0),
                            Err(_) => {
                                frame.fill(0.0);
                                continue;
                            }
                        }
                    }
                    for (c, sample) in frame.iter_mut().enumerate() {
                        *sample = if c < CHANNELS { current[at + c] } else { 0.0 };
                    }
                    at += CHANNELS;
                    frames += 1;
                }
                played.fetch_add(frames, Ordering::Relaxed);
            },
            |error| eprintln!("talkloom playback: {error}"),
            None,
        )
        .map_err(|e| PlayError::Output(e.to_string()))
}
