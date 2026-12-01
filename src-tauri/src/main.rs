// Hides the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--engine") => talkloom_lib::engine::run(),
        Some("--transcribe") => talkloom_lib::transcribe::run(),
        Some("--transcript") => talkloom_lib::transcribe::cli::run(),
        Some("--export") => talkloom_lib::edit::export::run(),
        _ => talkloom_lib::app::run(),
    }
}
