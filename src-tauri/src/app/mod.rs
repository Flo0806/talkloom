//! The window process: UI glue only. Audio work happens in the engine process, speech
//! recognition in a worker process per job.

mod engine_process;
mod models;
mod transcripts;

use std::{path::PathBuf, sync::Arc};

use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::protocol::{Command, ModelStatus, ProjectSnapshot};
use engine_process::EngineProcess;
use models::Models;
use transcripts::Transcripts;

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

type Shared<'a> = State<'a, Arc<Transcripts>>;

#[tauri::command]
fn project_get(transcripts: Shared<'_>) -> Option<ProjectSnapshot> {
    transcripts.snapshot()
}

#[tauri::command]
fn project_add(paths: Vec<PathBuf>, transcripts: Shared<'_>) {
    transcripts.add(paths);
}

#[tauri::command]
fn project_close(transcripts: Shared<'_>) {
    transcripts.close();
}

#[tauri::command]
fn project_rename(file: u32, speaker: String, transcripts: Shared<'_>) {
    transcripts.change(|p| p.rename(file, &speaker));
}

#[tauri::command]
fn project_remove(file: u32, transcripts: Shared<'_>) {
    transcripts.change(|p| p.remove(file));
}

#[tauri::command]
fn project_redo(file: u32, transcripts: Shared<'_>) {
    transcripts.change(|p| p.redo(file));
}

#[tauri::command]
fn project_language(language: Option<String>, transcripts: Shared<'_>) {
    transcripts.change(|p| p.set_language(language));
}

#[tauri::command]
fn project_discard(transcripts: Shared<'_>) -> Result<(), String> {
    transcripts.discard()
}

#[tauri::command]
fn transcribe_start(transcripts: Shared<'_>) -> Result<(), String> {
    transcripts.start()
}

#[tauri::command]
fn transcribe_cancel(transcripts: Shared<'_>) {
    transcripts.cancel();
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
            app.manage(Transcripts::new(app.handle().clone()));
            app.manage(Arc::new(Models::default()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            engine_send,
            reveal,
            open_file,
            project_get,
            project_add,
            project_close,
            project_rename,
            project_remove,
            project_redo,
            project_language,
            project_discard,
            transcribe_start,
            transcribe_cancel,
            models_status,
            models_download,
            models_cancel
        ])
        .run(tauri::generate_context!())
        .expect("error while running Talkloom");
}
