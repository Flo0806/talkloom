//! The window process: UI glue only. All audio work happens in the engine process.

mod engine_process;

use std::{path::PathBuf, sync::Arc};

use tauri::State;
use tauri_plugin_opener::OpenerExt;

use crate::protocol::Command;
use engine_process::EngineProcess;

#[tauri::command]
fn engine_send(command: Command, engine: State<'_, Arc<EngineProcess>>) -> Result<(), String> {
    engine.send(&command)
}

#[tauri::command]
fn reveal(path: PathBuf, app: tauri::AppHandle) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let engine = EngineProcess::start(app.handle().clone());
            tauri::Manager::manage(app, engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![engine_send, reveal])
        .run(tauri::generate_context!())
        .expect("error while running Talkloom");
}
