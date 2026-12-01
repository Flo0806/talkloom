//! Starts the engine as a child process, forwards its events to the window and restarts it
//! if it dies. The engine repairs any recording it left open when it starts again.

use std::{
    io::{BufRead, BufReader, Write},
    process::{ChildStdin, Command as Process, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter};

use crate::{
    platform,
    protocol::{Command, ErrorCode, Event},
};

pub const EVENT: &str = "engine";
const MAX_RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(60);

pub struct EngineProcess {
    stdin: Mutex<Option<ChildStdin>>,
}

impl EngineProcess {
    pub fn start(app: AppHandle) -> Arc<Self> {
        let process = Arc::new(Self {
            stdin: Mutex::new(None),
        });
        let supervisor = process.clone();
        std::thread::spawn(move || supervisor.supervise(&app));
        process
    }

    pub fn send(&self, command: &Command) -> Result<(), String> {
        let mut stdin = self.stdin.lock().map_err(|_| "engine lock poisoned")?;
        let stdin = stdin.as_mut().ok_or("engine is not running")?;
        let mut line = serde_json::to_vec(command).map_err(|e| e.to_string())?;
        line.push(b'\n');
        stdin
            .write_all(&line)
            .and_then(|()| stdin.flush())
            .map_err(|e| e.to_string())
    }

    fn supervise(&self, app: &AppHandle) {
        let mut restarts: Vec<Instant> = Vec::new();
        loop {
            if let Err(error) = self.run_once(app) {
                emit_error(
                    app,
                    ErrorCode::AudioSystem,
                    &format!("cannot start the engine: {error}"),
                );
                return;
            }
            restarts.retain(|t| t.elapsed() < RESTART_WINDOW);
            if restarts.len() >= MAX_RESTARTS {
                emit_error(app, ErrorCode::AudioSystem, "the engine keeps crashing");
                return;
            }
            restarts.push(Instant::now());
            emit_error(
                app,
                ErrorCode::EngineRestarted,
                "the engine stopped unexpectedly and was restarted",
            );
        }
    }

    /// Runs the engine until it exits.
    fn run_once(&self, app: &AppHandle) -> std::io::Result<()> {
        let mut command = Process::new(std::env::current_exe()?);
        command
            .arg("--engine")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        platform::tie_to_parent(&mut command);
        let mut child = command.spawn()?;

        *self.stdin.lock().expect("engine lock") = child.stdin.take();
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                match serde_json::from_str::<Event>(&line) {
                    Ok(event) => {
                        let _ = app.emit(EVENT, event);
                    }
                    Err(error) => eprintln!("talkloom: bad engine event: {error}"),
                }
            }
        }
        *self.stdin.lock().expect("engine lock") = None;
        child.wait()?;
        Ok(())
    }
}

fn emit_error(app: &AppHandle, code: ErrorCode, message: &str) {
    let _ = app.emit(
        EVENT,
        Event::Error {
            code,
            message: message.into(),
        },
    );
}
