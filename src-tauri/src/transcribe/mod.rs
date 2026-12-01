//! Speech to text. One job runs in its own worker process (`talkloom --transcribe`): a crash
//! or an out-of-memory in whisper.cpp can never take a running recording down with it.

mod audio;
mod conversation;
pub mod models;
pub mod project;
mod resample;
mod whisper;

use std::io::{BufRead, Write};

use crate::protocol::{TranscribeErrorCode, TranscribeJob, TranscribeStage, WorkerEvent};
pub use conversation::Segment;
use whisper::Transcriber;

pub fn run() {
    // whisper.cpp logs every step to stderr; routed into `log` without a logger, it stays quiet.
    whisper_rs::install_logging_hooks();
    let mut line = String::new();
    if std::io::stdin().lock().read_line(&mut line).is_err() {
        return;
    }
    let job: TranscribeJob = match serde_json::from_str(&line) {
        Ok(job) => job,
        Err(error) => {
            return fail(
                TranscribeErrorCode::Recognition,
                &format!("bad job: {error}"),
            );
        }
    };
    if !models::ready() {
        return fail(
            TranscribeErrorCode::ModelMissing,
            "speech model not downloaded",
        );
    }
    let first = job.files.first().map_or(0, |f| f.id);
    emit(&WorkerEvent::Progress {
        file: first,
        stage: TranscribeStage::LoadingModel,
        fraction: 0.0,
    });
    let mut transcriber =
        match Transcriber::load(&models::path(&models::WHISPER), &models::path(&models::VAD)) {
            Ok(transcriber) => transcriber,
            Err(error) => return fail(TranscribeErrorCode::ModelBroken, &error.to_string()),
        };

    // One file failing never stops the others.
    for file in &job.files {
        let id = file.id;
        emit(&WorkerEvent::Progress {
            file: id,
            stage: TranscribeStage::Preparing,
            fraction: 0.0,
        });
        let samples = match audio::load(&file.path) {
            Ok(samples) => samples,
            Err(error) => {
                emit(&WorkerEvent::FileFailed {
                    file: id,
                    code: TranscribeErrorCode::Unreadable,
                    message: error.to_string(),
                });
                continue;
            }
        };
        let duration_ms = samples.len() as u64 * 1000 / u64::from(audio::WHISPER_RATE);
        let result = transcriber.run(&samples, job.language.as_deref(), |fraction| {
            emit(&WorkerEvent::Progress {
                file: id,
                stage: TranscribeStage::Recognizing,
                fraction,
            })
        });
        match result {
            Ok((segments, language)) => emit(&WorkerEvent::FileDone {
                file: id,
                language,
                duration_ms,
                segments,
            }),
            Err(error) => emit(&WorkerEvent::FileFailed {
                file: id,
                code: TranscribeErrorCode::Recognition,
                message: error.to_string(),
            }),
        }
    }
    emit(&WorkerEvent::Done);
}

fn fail(code: TranscribeErrorCode, message: &str) {
    emit(&WorkerEvent::Failed {
        code,
        message: message.into(),
    });
}

fn emit(event: &WorkerEvent) {
    let mut out = std::io::stdout().lock();
    if serde_json::to_writer(&mut out, event).is_ok() {
        let _ = out.write_all(b"\n");
        let _ = out.flush();
    }
}
