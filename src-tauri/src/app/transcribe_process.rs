//! Runs one transcription job in a worker process (`talkloom --transcribe`) and forwards its
//! events to the window. A worker that ends without a result is reported as crashed.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command as Process, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use tauri::{AppHandle, Emitter};

use crate::{
    platform,
    protocol::{TranscribeErrorCode, TranscribeEvent, TranscribeJob},
};

pub const EVENT: &str = "transcribe";

struct Running {
    child: Child,
    /// Set before killing, so the reader knows the end was wanted and reports no crash.
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct TranscribeProcess {
    running: Mutex<Option<Running>>,
}

impl TranscribeProcess {
    /// Starts a job; a job that is still running is cancelled first.
    pub fn start(&self, app: AppHandle, job: &TranscribeJob) -> Result<(), String> {
        self.cancel();
        let mut command = Process::new(std::env::current_exe().map_err(|e| e.to_string())?);
        command
            .arg("--transcribe")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        platform::tie_to_parent(&mut command);
        let mut child = command.spawn().map_err(|e| e.to_string())?;

        let mut line = serde_json::to_vec(job).map_err(|e| e.to_string())?;
        line.push(b'\n');
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&line).map_err(|e| e.to_string())?;
        }
        let stdout = child.stdout.take().ok_or("worker has no output")?;

        let cancelled = Arc::new(AtomicBool::new(false));
        let wanted = cancelled.clone();
        std::thread::spawn(move || {
            let mut ended = false;
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let Ok(event) = serde_json::from_str::<TranscribeEvent>(&line) else {
                    continue;
                };
                ended |= !matches!(event, TranscribeEvent::Progress { .. });
                let _ = app.emit(EVENT, event);
            }
            if !ended && !wanted.load(Ordering::Relaxed) {
                let _ = app.emit(EVENT, crashed());
            }
        });

        *self.running.lock().map_err(|_| "worker lock poisoned")? =
            Some(Running { child, cancelled });
        Ok(())
    }

    pub fn cancel(&self) {
        let Ok(mut running) = self.running.lock() else {
            return;
        };
        if let Some(mut job) = running.take() {
            job.cancelled.store(true, Ordering::Relaxed);
            let _ = job.child.kill();
            let _ = job.child.wait();
        }
    }
}

fn crashed() -> TranscribeEvent {
    TranscribeEvent::Failed {
        code: TranscribeErrorCode::Crashed,
        file: None,
        message: "the transcription worker stopped without a result".into(),
    }
}
