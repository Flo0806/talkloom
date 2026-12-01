//! `talkloom --transcript <audio>...`: makes `Transkript.md` and `.json` for these files without
//! a window, the way the app does it (a project, the worker process, the same writing), for
//! checks and scripts. The project is kept in a temporary folder, not in the user's data.

use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    time::Instant,
};

use super::project::Project;
use crate::protocol::{TranscribeJob, WorkerEvent};

pub fn run() {
    let paths: Vec<PathBuf> = std::env::args().skip(2).map(PathBuf::from).collect();
    let Some(folder) = paths.first().and_then(|p| p.parent()).map(PathBuf::from) else {
        eprintln!("usage: talkloom --transcript <audio file>...");
        std::process::exit(2);
    };
    let store = std::env::temp_dir().join(format!("talkloom-transcript-{}", std::process::id()));
    let mut project = Project::open(&store, &folder);
    project.add(&paths, crate::app::speaker_name);
    let job = TranscribeJob {
        files: project.pending(),
        language: project.language().map(str::to_owned),
    };
    let started = Instant::now();
    let exe = std::env::current_exe().unwrap_or_else(|_| "talkloom".into());
    let mut worker = match Command::new(exe)
        .arg("--transcribe")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
    {
        Ok(worker) => worker,
        Err(error) => fail(&format!("cannot start the worker: {error}")),
    };
    if let Some(mut stdin) = worker.stdin.take() {
        let _ = writeln!(stdin, "{}", serde_json::to_string(&job).unwrap_or_default());
    }
    let stdout = worker
        .stdout
        .take()
        .unwrap_or_else(|| fail("worker has no output"));
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(event) = serde_json::from_str::<WorkerEvent>(&line) else {
            continue;
        };
        match event {
            WorkerEvent::Progress {
                file,
                stage,
                fraction,
            } => {
                eprintln!(
                    "{:7.1} s  file {file} {stage:?} {fraction:.2}",
                    started.elapsed().as_secs_f64()
                );
            }
            WorkerEvent::FileDone {
                file,
                language,
                duration_ms,
                segments,
            } => project.record(file, language, duration_ms, segments),
            WorkerEvent::FileFailed {
                file,
                code,
                message,
            } => {
                eprintln!("file {file} failed: {code:?} {message}");
                project.fail(file, code);
            }
            WorkerEvent::Failed { code, message } => fail(&format!("{code:?}: {message}")),
            WorkerEvent::Done => break,
        }
    }
    let status = worker.wait();
    if !status.is_ok_and(|s| s.success()) {
        fail("the worker ended without finishing");
    }
    if let Err(error) = project.render() {
        fail(&format!("cannot write the transcript: {error}"));
    }
    let snapshot = project.snapshot(false);
    let _ = std::fs::remove_dir_all(&store);
    println!(
        "transcribed in {:.1} s: {}",
        started.elapsed().as_secs_f64(),
        snapshot
            .json
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    );
}

fn fail(message: &str) -> ! {
    eprintln!("transcript failed: {message}");
    std::process::exit(1);
}
