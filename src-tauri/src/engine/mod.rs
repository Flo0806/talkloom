//! The engine process: owns capture and every file it writes. Talks JSON lines over
//! stdin/stdout, so a crash of the window can never leave a recording half-written.

mod leftovers;
mod session;

use std::{
    collections::{BTreeMap, HashMap},
    io::{BufRead, Write},
    path::PathBuf,
    time::Duration,
};

use crossbeam_channel::{Receiver, select, tick, unbounded};

use crate::{
    capture::{self, CaptureError, CaptureEvent, CaptureHandle, TapId, TapSpec},
    platform,
    protocol::{Command, ErrorCode, Event, RecordMode, Source, SourceId},
};
use session::Session;

const TICK: Duration = Duration::from_millis(50);

/// Where recordings go: `~/Music/Talkloom` (localized music folder where the OS has one).
/// `TALKLOOM_RECORDINGS` overrides it, so tests never write into the real music folder.
pub fn recordings_root() -> PathBuf {
    if let Some(dir) = std::env::var_os("TALKLOOM_RECORDINGS") {
        return dir.into();
    }
    dirs::audio_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Music")))
        .unwrap_or_default()
        .join("Talkloom")
}

pub fn run() {
    let root = recordings_root();
    let (term_tx, term_rx) = unbounded();
    platform::on_terminate(term_tx);
    let commands = read_commands();

    let repaired = leftovers::repair_all(&root);
    if !repaired.repaired.is_empty() {
        emit(&Event::Repaired {
            files: repaired.repaired,
        });
    }
    for file in repaired.failed {
        emit_error(
            ErrorCode::Repair,
            &format!("could not repair {}", file.display()),
        );
    }

    let (capture_tx, capture_rx) = unbounded();
    let mut engine = Engine::new(root);
    // Our own sender keeps the channel open, so a failed backend cannot make `select` spin.
    match capture::backend().start(capture_tx.clone()) {
        Ok(handle) => engine.capture = Some(handle),
        Err(error) => engine.fail(&error),
    }

    let ticker = tick(TICK);
    loop {
        select! {
            recv(capture_rx) -> event => if let Ok(event) = event {
                engine.on_capture(event);
            },
            recv(commands) -> command => match command {
                Ok(command) => engine.on_command(command),
                Err(_) => break,
            },
            recv(term_rx) -> _ => break,
            recv(ticker) -> _ => engine.tick(),
        }
    }
    engine.stop_recording();
}

/// Commands from stdin; the channel closes when the app goes away.
fn read_commands() -> Receiver<Command> {
    let (tx, rx) = unbounded();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str(&line) {
                Ok(command) => {
                    if tx.send(command).is_err() {
                        break;
                    }
                }
                Err(error) => eprintln!("talkloom engine: ignoring bad command: {error}"),
            }
        }
    });
    rx
}

fn emit(event: &Event) {
    let mut out = std::io::stdout().lock();
    if serde_json::to_writer(&mut out, event).is_ok() {
        let _ = out.write_all(b"\n");
        let _ = out.flush();
    }
}

fn emit_error(code: ErrorCode, message: &str) {
    emit(&Event::Error {
        code,
        message: message.into(),
    });
}

struct Engine {
    root: PathBuf,
    capture: Option<Box<dyn CaptureHandle>>,
    failure: Option<(ErrorCode, String)>,
    sources: Vec<Source>,
    /// Every listed source is metered, so people can see which stream is the right one.
    meters: BTreeMap<SourceId, TapId>,
    peaks: HashMap<TapId, f32>,
    next_tap: TapId,
    mix: Option<(TapId, Vec<SourceId>)>,
    session: Option<Session>,
}

impl Engine {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            capture: None,
            failure: None,
            sources: Vec::new(),
            meters: BTreeMap::new(),
            peaks: HashMap::new(),
            next_tap: 1,
            mix: None,
            session: None,
        }
    }

    fn fail(&mut self, error: &CaptureError) {
        let code = match error {
            CaptureError::Unsupported(_) => ErrorCode::Unsupported,
            CaptureError::AudioSystem(_) => ErrorCode::AudioSystem,
        };
        self.failure = Some((code, error.to_string()));
        emit_error(code, &error.to_string());
    }

    fn on_capture(&mut self, event: CaptureEvent) {
        match event {
            CaptureEvent::Sources(sources) => {
                self.sources = sources;
                self.update_meters();
                emit(&Event::Sources {
                    sources: self.sources.clone(),
                });
            }
            CaptureEvent::Audio { tap, samples } => {
                let peak = samples.iter().fold(0f32, |max, s| max.max(s.abs()));
                let slot = self.peaks.entry(tap).or_default();
                *slot = slot.max(peak);
                if let Some(session) = self.session.as_mut()
                    && let Err(error) = session.write(tap, &samples)
                {
                    emit_error(ErrorCode::Write, &error.to_string());
                    self.stop_recording();
                }
            }
            CaptureEvent::Failed(error) => {
                self.stop_recording();
                self.capture = None;
                self.fail(&error);
            }
        }
    }

    fn on_command(&mut self, command: Command) {
        match command {
            Command::Sync => {
                emit(&Event::Sources {
                    sources: self.sources.clone(),
                });
                if let Some((code, message)) = &self.failure {
                    emit_error(*code, message);
                }
                if let Some(session) = &self.session {
                    emit(&Event::RecordingStarted {
                        folder: session.folder.clone(),
                    });
                }
            }
            Command::StartRecording { sources, mode } => self.start_recording(&sources, mode),
            Command::StopRecording => self.stop_recording(),
        }
    }

    fn tick(&mut self) {
        let levels = self
            .meters
            .iter()
            .map(|(source, tap)| (source.clone(), self.peaks.remove(tap).unwrap_or(0.0)));
        emit(&Event::Tick {
            levels: levels.collect(),
            recording_ms: self.session.as_ref().map(Session::elapsed_ms),
        });
    }

    /// One tap per listed source. Taps being recorded stay even if their source vanished, so
    /// the file keeps running (as silence) and stays aligned with the others.
    fn update_meters(&mut self) {
        let recorded: Vec<TapId> = self
            .session
            .as_ref()
            .map(|s| s.taps().collect())
            .unwrap_or_default();
        self.meters.retain(|source, tap| {
            recorded.contains(tap) || self.sources.iter().any(|s| &s.id == source)
        });
        for source in &self.sources {
            if !self.meters.contains_key(&source.id) {
                self.meters.insert(source.id.clone(), self.next_tap);
                self.next_tap += 1;
            }
        }
        self.push_taps();
    }

    fn push_taps(&self) {
        let Some(capture) = &self.capture else { return };
        let mut taps: Vec<TapSpec> = self
            .meters
            .iter()
            .map(|(source, &id)| TapSpec {
                id,
                sources: vec![source.clone()],
            })
            .collect();
        if let Some((id, sources)) = &self.mix {
            taps.push(TapSpec {
                id: *id,
                sources: sources.clone(),
            });
        }
        capture.set_taps(taps);
    }

    fn start_recording(&mut self, requested: &[SourceId], mode: RecordMode) {
        if self.session.is_some() {
            return;
        }
        let chosen: Vec<&Source> = self
            .sources
            .iter()
            .filter(|s| requested.contains(&s.id))
            .collect();
        if chosen.is_empty() || self.capture.is_none() {
            emit_error(
                ErrorCode::NoSources,
                "none of the chosen sources is available",
            );
            return;
        }

        // With one source, mix and track are the same file.
        let tracks = chosen.len() == 1 || mode != RecordMode::Mix;
        let mix = chosen.len() > 1 && mode != RecordMode::Tracks;

        let mut files: Vec<(TapId, String)> = Vec::new();
        if mix {
            let id = self.next_tap;
            self.next_tap += 1;
            self.mix = Some((id, chosen.iter().map(|s| s.id.clone()).collect()));
            files.push((id, "Mix".into()));
        }
        if tracks {
            for source in &chosen {
                let label = if source.title.is_empty() {
                    source.app.clone()
                } else {
                    format!("{} - {}", source.app, source.title)
                };
                files.push((self.meters[&source.id], label));
            }
        }

        match Session::start(&self.root, &files) {
            Ok(session) => {
                emit(&Event::RecordingStarted {
                    folder: session.folder.clone(),
                });
                self.session = Some(session);
                self.push_taps();
            }
            Err(error) => {
                self.mix = None;
                emit_error(ErrorCode::Write, &error.to_string());
            }
        }
    }

    fn stop_recording(&mut self) {
        let Some(session) = self.session.take() else {
            return;
        };
        self.mix = None;
        let folder = session.folder.clone();
        let (files, errors) = session.finish();
        for error in errors {
            emit_error(ErrorCode::Write, &error.to_string());
        }
        emit(&Event::RecordingFinished { folder, files });
        self.update_meters();
    }
}
