//! Speech to text. One job runs in its own worker process (`talkloom --transcribe`): a crash
//! or an out-of-memory in whisper.cpp can never take a running recording down with it.

mod audio;
mod conversation;
pub mod models;
mod whisper;

use std::{
    io::{BufRead, Write},
    path::{Path, PathBuf},
};

use crate::protocol::{TranscribeErrorCode, TranscribeEvent, TranscribeJob, TranscribeStage};
use conversation::Header;
use whisper::Transcriber;

const PREVIEW_TURNS: usize = 12;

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
                None,
                &format!("bad job: {error}"),
            );
        }
    };
    match transcribe(&job) {
        Ok(event) => emit(&event),
        Err((code, file, message)) => fail(code, file, &message),
    }
}

type Failure = (TranscribeErrorCode, Option<usize>, String);

fn transcribe(job: &TranscribeJob) -> Result<TranscribeEvent, Failure> {
    use TranscribeErrorCode as Code;
    if !models::ready() {
        return Err((
            Code::ModelMissing,
            None,
            "speech model not downloaded".into(),
        ));
    }
    progress(0, TranscribeStage::LoadingModel, 0.0);
    let mut transcriber =
        Transcriber::load(&models::path(&models::WHISPER), &models::path(&models::VAD))
            .map_err(|e| (Code::ModelBroken, None, e.to_string()))?;

    let (mut segments, mut duration_ms) = (Vec::new(), 0);
    for (index, file) in job.files.iter().enumerate() {
        progress(index, TranscribeStage::Reading, 0.0);
        let samples =
            audio::load(&file.path).map_err(|e| (Code::Unreadable, Some(index), e.to_string()))?;
        duration_ms = duration_ms.max(samples.len() as u64 * 1000 / u64::from(audio::WHISPER_RATE));
        let found = transcriber
            .run(&samples, index, job.language.as_deref(), |f| {
                progress(index, TranscribeStage::Recognizing, f)
            })
            .map_err(|e| (Code::Recognition, Some(index), e.to_string()))?;
        segments.extend(found);
    }

    progress(
        job.files.len().saturating_sub(1),
        TranscribeStage::Writing,
        0.0,
    );
    let header = Header {
        speakers: job.files.iter().map(|f| f.speaker.clone()).collect(),
        files: job.files.iter().map(|f| file_name(&f.path)).collect(),
        duration_ms,
        model: models::WHISPER_NAME.into(),
        created: jiff::Zoned::now().strftime("%Y-%m-%d %H:%M").to_string(),
    };
    let turns = conversation::conversation(segments);
    let folder = job
        .files
        .first()
        .and_then(|f| f.path.parent())
        .unwrap_or(Path::new("."));
    let (markdown, json) = output_paths(folder);
    let write_error = |e: std::io::Error| (Code::Write, None, e.to_string());
    std::fs::write(&markdown, conversation::markdown(&header, &turns)).map_err(write_error)?;
    std::fs::write(&json, conversation::json(&header, &turns)).map_err(write_error)?;

    let preview = conversation::markdown(&header, &turns[..turns.len().min(PREVIEW_TURNS)]);
    let preview = preview
        .split("\n\n")
        .skip(2)
        .collect::<Vec<_>>()
        .join("\n\n");
    Ok(TranscribeEvent::Finished {
        markdown,
        json,
        preview,
    })
}

/// `Transkript.md` / `.json`, numbered when a transcript already exists there.
fn output_paths(folder: &Path) -> (PathBuf, PathBuf) {
    (1..)
        .map(|n| {
            if n == 1 {
                "Transkript".to_owned()
            } else {
                format!("Transkript {n}")
            }
        })
        .map(|name| {
            (
                folder.join(format!("{name}.md")),
                folder.join(format!("{name}.json")),
            )
        })
        .find(|(md, json)| !md.exists() && !json.exists())
        .expect("a free name")
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn progress(file: usize, stage: TranscribeStage, fraction: f32) {
    emit(&TranscribeEvent::Progress {
        file,
        stage,
        fraction,
    });
}

fn fail(code: TranscribeErrorCode, file: Option<usize>, message: &str) {
    emit(&TranscribeEvent::Failed {
        code,
        file,
        message: message.into(),
    });
}

fn emit(event: &TranscribeEvent) {
    let mut out = std::io::stdout().lock();
    if serde_json::to_writer(&mut out, event).is_ok() {
        let _ = out.write_all(b"\n");
        let _ = out.flush();
    }
}
