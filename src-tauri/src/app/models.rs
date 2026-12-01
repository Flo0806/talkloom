//! Model status and download for the window. The download runs on its own thread and reports
//! progress a few times per second; a cancelled or failed download leaves no partial file.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter};

use crate::{
    protocol::{ModelError, ModelStatus},
    transcribe::models::{self, DownloadError},
};

pub const EVENT: &str = "models";
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct Models {
    status: Mutex<ModelStatus>,
    cancel: Arc<AtomicBool>,
}

impl Models {
    pub fn status(&self) -> ModelStatus {
        let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        if !status.downloading {
            status.ready = models::ready();
            status.total_bytes = models::total_size();
        }
        status.clone()
    }

    pub fn download(self: &Arc<Self>, app: AppHandle) {
        {
            let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
            if status.downloading {
                return;
            }
            *status = ModelStatus {
                downloading: true,
                total_bytes: models::total_size(),
                ..ModelStatus::default()
            };
        }
        self.cancel.store(false, Ordering::Relaxed);
        let this = self.clone();
        std::thread::spawn(move || {
            let mut last = Instant::now();
            let result = models::download(&this.cancel, |done, total| {
                if last.elapsed() >= PROGRESS_EVERY || done == total {
                    last = Instant::now();
                    this.update(&app, |s| s.done_bytes = done);
                }
            });
            this.update(&app, |s| {
                s.downloading = false;
                s.ready = models::ready();
                s.error = match result {
                    Ok(()) | Err(DownloadError::Cancelled) => None,
                    Err(DownloadError::Network) => Some(ModelError::Network),
                    Err(DownloadError::Checksum) => Some(ModelError::Checksum),
                    Err(DownloadError::Write) => Some(ModelError::Write),
                };
            });
        });
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn update(&self, app: &AppHandle, change: impl FnOnce(&mut ModelStatus)) {
        let snapshot = {
            let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
            change(&mut status);
            status.clone()
        };
        let _ = app.emit(EVENT, snapshot);
    }
}
