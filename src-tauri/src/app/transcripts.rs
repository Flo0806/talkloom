//! The open transcript project and the worker that recognises its files. Every result is saved
//! and written out at once, so closing the app or a crash never loses finished work.

use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

use tauri::{AppHandle, Emitter};

use crate::{
    platform,
    protocol::{ProjectSnapshot, RunEvent, TranscribeErrorCode, TranscribeJob, WorkerEvent},
    transcribe::project::{self, Project},
};

pub const PROJECT_EVENT: &str = "project";
pub const RUN_EVENT: &str = "run";

struct Running {
    child: Child,
    /// Set before killing, so the reader knows the end was wanted and reports no crash.
    cancelled: Arc<AtomicBool>,
}

pub struct Transcripts {
    app: AppHandle,
    project: Mutex<Option<Project>>,
    running: Mutex<Option<Running>>,
}

impl Transcripts {
    pub fn new(app: AppHandle) -> Arc<Self> {
        Arc::new(Self {
            app,
            project: Mutex::new(None),
            running: Mutex::new(None),
        })
    }

    pub fn snapshot(&self) -> Option<ProjectSnapshot> {
        let running = self.is_running();
        self.project().as_ref().map(|p| p.snapshot(running))
    }

    /// Adds files; without an open project, opens the one of the first file's folder, with
    /// everything remembered from earlier.
    pub fn add(&self, paths: Vec<PathBuf>) {
        let mut project = self.project();
        if project.is_none()
            && let Some(folder) = paths.first().and_then(|p| p.parent())
        {
            *project = Some(Project::open(&project::default_store_dir(), folder));
        }
        let Some(project) = project.as_mut() else {
            return;
        };
        project.add(&paths, speaker_name);
        let _ = self.finish_change(project);
    }

    /// Closes the open project; it stays stored and comes back when its folder is used again.
    pub fn close(&self) {
        self.cancel();
        *self.project() = None;
    }

    pub fn change(&self, edit: impl FnOnce(&mut Project)) {
        let mut project = self.project();
        if let Some(project) = project.as_mut() {
            edit(project);
            let _ = self.finish_change(project);
        }
    }

    /// Like `change`, but only while the project of `folder` is the open one: a worker's results
    /// never land in a project opened after it started.
    fn change_in(&self, folder: &Path, edit: impl FnOnce(&mut Project)) {
        let mut project = self.project();
        if let Some(project) = project.as_mut().filter(|p| p.folder() == folder) {
            edit(project);
            let _ = self.finish_change(project);
        }
    }

    /// Moves the transcript to the trash and forgets the project; when that fails, everything
    /// stays as it was.
    pub fn discard(&self) -> Result<(), String> {
        self.cancel();
        let mut project = self.project();
        if let Some(open) = project.as_ref() {
            open.discard().map_err(|e| e.to_string())?;
        }
        *project = None;
        Ok(())
    }

    pub fn start(self: &Arc<Self>) -> Result<(), String> {
        self.cancel();
        let (folder, job) = {
            let project = self.project();
            let Some(project) = project.as_ref() else {
                return Ok(());
            };
            let job = TranscribeJob {
                files: project.pending(),
                language: project.language().map(str::to_owned),
            };
            (project.folder().to_owned(), job)
        };
        if job.files.is_empty() {
            return Ok(());
        }
        let mut command = Process::new(std::env::current_exe().map_err(|e| e.to_string())?);
        command
            .arg("--transcribe")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        platform::tie_to_parent(&mut command);
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let mut line = serde_json::to_vec(&job).map_err(|e| e.to_string())?;
        line.push(b'\n');
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&line).map_err(|e| e.to_string())?;
        }
        let stdout = child.stdout.take().ok_or("worker has no output")?;
        let cancelled = Arc::new(AtomicBool::new(false));
        *self.running.lock().unwrap_or_else(|e| e.into_inner()) = Some(Running {
            child,
            cancelled: cancelled.clone(),
        });
        self.emit_snapshot();

        let this = self.clone();
        std::thread::spawn(move || {
            let mut ended = false;
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                // A stopped worker's last lines are not news any more.
                if cancelled.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(event) = serde_json::from_str::<WorkerEvent>(&line) {
                    ended |= matches!(event, WorkerEvent::Done | WorkerEvent::Failed { .. });
                    this.on_worker(&folder, event);
                }
            }
            if !ended && !cancelled.load(Ordering::Relaxed) {
                this.emit_run(RunEvent::Failed {
                    code: TranscribeErrorCode::Crashed,
                });
            }
            if !cancelled.load(Ordering::Relaxed) {
                // Only this run is cleared up, never one started after it; and the wait for the
                // process happens outside the lock.
                let finished = {
                    let mut running = this.running.lock().unwrap_or_else(|e| e.into_inner());
                    match running.as_ref() {
                        Some(job) if Arc::ptr_eq(&job.cancelled, &cancelled) => running.take(),
                        _ => None,
                    }
                };
                if let Some(mut job) = finished {
                    let _ = job.child.wait();
                }
                this.emit_snapshot();
            }
        });
        Ok(())
    }

    pub fn cancel(&self) {
        let job = self
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(mut job) = job {
            job.cancelled.store(true, Ordering::Relaxed);
            let _ = job.child.kill();
            let _ = job.child.wait();
            self.emit_snapshot();
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.lock().is_ok_and(|r| r.is_some())
    }

    fn on_worker(&self, folder: &Path, event: WorkerEvent) {
        match event {
            WorkerEvent::Progress {
                file,
                stage,
                fraction,
            } => {
                self.emit_run(RunEvent::Progress {
                    file,
                    stage,
                    fraction,
                });
            }
            WorkerEvent::FileDone {
                file,
                language,
                duration_ms,
                segments,
            } => {
                self.change_in(folder, |p| p.record(file, language, duration_ms, segments));
            }
            WorkerEvent::FileFailed { file, code, .. } => {
                self.change_in(folder, |p| p.fail(file, code));
            }
            WorkerEvent::Failed { code, .. } => self.emit_run(RunEvent::Failed { code }),
            WorkerEvent::Done => {}
        }
    }

    /// The one place every change passes: save, write the transcript, tell the window.
    fn finish_change(&self, project: &mut Project) -> Result<(), ()> {
        let written = project.save().and_then(|()| project.render());
        let snapshot = project.snapshot(self.is_running());
        let _ = self.app.emit(PROJECT_EVENT, snapshot);
        written.map_err(|_| {
            self.emit_run(RunEvent::Failed {
                code: TranscribeErrorCode::Write,
            })
        })
    }

    fn emit_snapshot(&self) {
        if let Some(snapshot) = self.snapshot() {
            let _ = self.app.emit(PROJECT_EVENT, snapshot);
        }
    }

    fn emit_run(&self, event: RunEvent) {
        let _ = self.app.emit(RUN_EVENT, event);
    }

    fn project(&self) -> MutexGuard<'_, Option<Project>> {
        self.project.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The speaker a file stands for: Craig names tracks `3-telospyr.flac` (a short track number),
/// Talkloom
/// `Firefox - Tab.flac`; anything else is its file name without the extension.
pub fn speaker_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = match stem.split_once('-') {
        Some((number, rest))
            if (1..=3).contains(&number.len()) && number.chars().all(|c| c.is_ascii_digit()) =>
        {
            rest
        }
        _ => stem.as_str(),
    };
    let name = name.trim();
    if name.is_empty() {
        "Sprecher".into()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::speaker_name;
    use std::path::Path;

    #[test]
    fn speaker_names_from_file_names() {
        assert_eq!(speaker_name(Path::new("/a/3-telospyr.flac")), "telospyr");
        assert_eq!(
            speaker_name(Path::new("/a/Firefox - Lofi Beats.flac")),
            "Firefox - Lofi Beats"
        );
        assert_eq!(speaker_name(Path::new("/a/Jörg Müller.mp3")), "Jörg Müller");
        assert_eq!(speaker_name(Path::new("/a/v1.2 Probe.wav")), "v1.2 Probe");
        assert_eq!(speaker_name(Path::new("/a/2024-03-01.wav")), "2024-03-01");
        assert_eq!(speaker_name(Path::new("/a/.flac")), ".flac");
    }
}
