//! The window process: UI glue only. Audio work happens in the engine process, speech
//! recognition in a worker process per job.

mod engine_process;
mod models;
mod transcribe_process;

use std::{path::PathBuf, sync::Arc};

use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::protocol::{Command, ModelStatus, TranscribeJob};
use engine_process::EngineProcess;
use models::Models;
use transcribe_process::TranscribeProcess;

#[tauri::command]
fn engine_send(command: Command, engine: State<'_, Arc<EngineProcess>>) -> Result<(), String> {
    engine.send(&command)
}

#[tauri::command]
fn reveal(path: PathBuf, app: AppHandle) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}

/// Opens a file with the program the desktop uses for it (a text editor for transcripts).
#[tauri::command]
fn open_file(path: PathBuf, app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn transcribe_start(
    job: TranscribeJob,
    app: AppHandle,
    process: State<'_, TranscribeProcess>,
) -> Result<(), String> {
    process.start(app, &job)
}

#[tauri::command]
fn transcribe_cancel(process: State<'_, TranscribeProcess>) {
    process.cancel();
}

#[tauri::command]
fn models_status(models: State<'_, Arc<Models>>) -> ModelStatus {
    models.status()
}

#[tauri::command]
fn models_download(app: AppHandle, models: State<'_, Arc<Models>>) {
    models.download(app);
}

#[tauri::command]
fn models_cancel(models: State<'_, Arc<Models>>) {
    models.cancel();
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(EngineProcess::start(app.handle().clone()));
            app.manage(TranscribeProcess::default());
            app.manage(Arc::new(Models::default()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            engine_send,
            reveal,
            open_file,
            transcribe_start,
            transcribe_cancel,
            models_status,
            models_download,
            models_cancel
        ])
        .run(tauri::generate_context!())
        .expect("error while running Talkloom");
}
