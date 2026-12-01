// Hides the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--engine") {
        talkloom_lib::engine::run();
    } else {
        talkloom_lib::app::run();
    }
}
