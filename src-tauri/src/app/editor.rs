//! The open edit, its playback and its background jobs. Every change is saved at once, so the
//! cuts survive closing the app; the files themselves are never touched.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use tauri::{AppHandle, Emitter};

use super::transcripts::speaker_name;
use crate::{
    edit::{
        export, loudness,
        model::{EditCommand, EditModel, History, Track},
        peaks,
        player::{PlayError, Playback},
    },
    protocol::{EditError, EditJob, EditSnapshot, EditTrack, Playhead},
    transcribe::project::folder_key,
};

pub const EDIT_EVENT: &str = "edit";
pub const PLAYHEAD_EVENT: &str = "playhead";
const PLAYHEAD_EVERY: Duration = Duration::from_millis(33);

struct Session {
    /// Which opening of an edit this is: background work only touches the session it began in.
    id: u64,
    /// Stops the running job; one flag per job, so a new job never revives a stopped one.
    cancel: Arc<AtomicBool>,
    store: PathBuf,
    folder: PathBuf,
    model: EditModel,
    /// Tracks whose file is gone, kept with their cuts and saved along.
    missing: Vec<Track>,
    history: History,
    loading: Vec<PathBuf>,
    peaks: HashMap<u32, Arc<Vec<u8>>>,
    job: Option<EditJob>,
    job_fraction: f32,
    exported: Vec<PathBuf>,
    error: Option<EditError>,
    error_file: Option<PathBuf>,
}

impl Session {
    fn fail(&mut self, error: EditError, file: Option<PathBuf>) {
        self.error = Some(error);
        self.error_file = file;
    }
}

/// A background job and the session it belongs to.
struct Job {
    session: u64,
    cancel: Arc<AtomicBool>,
    model: EditModel,
}

pub struct Editor {
    app: AppHandle,
    session: Mutex<Option<Session>>,
    playback: Mutex<Option<Playback>>,
    sessions: AtomicU64,
}

fn store_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TALKLOOM_DATA") {
        return PathBuf::from(dir).join("edits");
    }
    dirs::data_local_dir()
        .unwrap_or_default()
        .join("talkloom")
        .join("edits")
}

impl Editor {
    pub fn new(app: AppHandle) -> Arc<Self> {
        Arc::new(Self {
            app,
            session: Mutex::new(None),
            playback: Mutex::new(None),
            sessions: AtomicU64::new(0),
        })
    }

    pub fn snapshot(&self) -> Option<EditSnapshot> {
        self.session().as_ref().map(snapshot)
    }

    /// Adds files; without an open edit, opens the one of the first file's folder with the cuts
    /// remembered from before. Returns the files of the edit among `paths` that are still gone.
    pub fn add(self: &Arc<Self>, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let (mut reread, mut fresh, mut gone) = (Vec::new(), Vec::new(), Vec::new());
        {
            let mut session = self.session();
            if session.is_none()
                && let Some(folder) = paths.first().and_then(|p| p.parent())
            {
                let id = self.sessions.fetch_add(1, Ordering::Relaxed) + 1;
                let opened = open_session(folder, id);
                reread.extend(opened.model.tracks.iter().map(|t| (t.id, t.path.clone())));
                *session = Some(opened);
            }
            let Some(session) = session.as_mut() else {
                return gone;
            };
            for path in paths {
                // A missing file that is back returns with its cuts.
                if let Some(at) = session.missing.iter().position(|t| t.path == path) {
                    if path.exists() {
                        let track = session.missing.remove(at);
                        reread.push((track.id, path.clone()));
                        session.history.include(&track);
                        session.model.tracks.push(track);
                        session.model.tracks.sort_by_key(|t| t.id);
                    } else {
                        gone.push(path);
                    }
                    continue;
                }
                let known = session.model.tracks.iter().any(|t| t.path == path)
                    || session.loading.contains(&path);
                if !known {
                    session.loading.push(path.clone());
                    fresh.push(path);
                }
            }
        }
        self.emit();
        let Some(session_id) = self.session().as_ref().map(|s| s.id) else {
            return gone;
        };
        // Tracks remembered from before only need their waveform; new files are read in fully.
        for (id, path) in reread {
            self.load(session_id, Some(id), path);
        }
        for path in fresh {
            self.load(session_id, None, path);
        }
        gone
    }

    fn load(self: &Arc<Self>, session_id: u64, id: Option<u32>, path: PathBuf) {
        let this = self.clone();
        std::thread::spawn(move || {
            let result = peaks::load(&path, &peaks::default_cache_dir());
            let mut session = this.session();
            let Some(session) = session.as_mut().filter(|s| s.id == session_id) else {
                return;
            };
            session.loading.retain(|p| p != &path);
            match (result, id) {
                (Ok(found), Some(id)) => {
                    session.peaks.insert(id, Arc::new(found.values));
                }
                (Ok(found), None) => {
                    let id = session
                        .model
                        .tracks
                        .iter()
                        .chain(&session.missing)
                        .map(|t| t.id)
                        .max()
                        .unwrap_or(0)
                        .max(session.history.highest_track_id())
                        + 1;
                    session.model.add_track(Track {
                        id,
                        name: speaker_name(&path),
                        path,
                        length_ms: found.length_ms,
                        gain_db: 0.0,
                        muted: false,
                        solo: false,
                        clips: Vec::new(),
                    });
                    if let Some(added) = session.model.tracks.last() {
                        session.history.include(added);
                    }
                    session.peaks.insert(id, Arc::new(found.values));
                    save(session);
                }
                (Err(_), Some(id)) => {
                    // Kept like a missing file: its cuts must not be lost to an unreadable moment.
                    if let Some(at) = session.model.tracks.iter().position(|t| t.id == id) {
                        let track = session.model.tracks.remove(at);
                        session.missing.push(track);
                    }
                    session.fail(EditError::Unreadable, Some(path));
                }
                (Err(_), None) => session.fail(EditError::Unreadable, Some(path)),
            }
            let snapshot = snapshot(session);
            let _ = this.app.emit(EDIT_EVENT, snapshot);
        });
    }

    /// What the tracks would look like after `command`, without changing anything: the window
    /// shows a drag with exactly the rules the drop will use.
    pub fn preview(&self, command: &EditCommand) -> Vec<EditTrack> {
        let session = self.session();
        let Some(session) = session.as_ref() else {
            return Vec::new();
        };
        let mut model = session.model.clone();
        model.apply(command);
        tracks_of(session, &model)
    }

    pub fn peaks(&self, track: u32) -> Option<Arc<Vec<u8>>> {
        self.session()
            .as_ref()
            .and_then(|s| s.peaks.get(&track).cloned())
    }

    pub fn command(self: &Arc<Self>, command: &EditCommand) {
        self.change(None, |s| {
            let mut model = std::mem::take(&mut s.model);
            s.history.apply(&mut model, command);
            s.model = model;
        });
    }

    pub fn undo(self: &Arc<Self>) {
        self.change(None, |s| {
            let mut model = std::mem::take(&mut s.model);
            s.history.undo(&mut model);
            s.model = model;
        });
    }

    pub fn redo(self: &Arc<Self>) {
        self.change(None, |s| {
            let mut model = std::mem::take(&mut s.model);
            s.history.redo(&mut model);
            s.model = model;
        });
    }

    /// The one place every edit passes: save, keep playback in step, tell the window. With
    /// `only_in`, the change is dropped when another edit has been opened meanwhile.
    fn change(self: &Arc<Self>, only_in: Option<u64>, edit: impl FnOnce(&mut Session)) {
        let (timeline_changed, model) = {
            let mut session = self.session();
            let Some(session) = session
                .as_mut()
                .filter(|s| only_in.is_none_or(|id| s.id == id))
            else {
                return;
            };
            let before = session.model.clone();
            edit(session);
            // An undo can bring back a track that was set aside; the edit then holds it.
            let model = &session.model;
            session
                .missing
                .retain(|m| model.tracks.iter().all(|t| t.id != m.id));
            session.error = None;
            session.error_file = None;
            save(session);
            (
                before.timeline_differs(&session.model),
                session.model.clone(),
            )
        };
        let restart_at = {
            let playback = self.playback.lock().unwrap_or_else(|e| e.into_inner());
            match playback.as_ref() {
                Some(p) if timeline_changed => Some(p.position_ms().min(model.length())),
                Some(p) => {
                    p.set_mix(&model);
                    None
                }
                None => None,
            }
        };
        if let Some(at) = restart_at {
            self.play(at);
        }
        self.emit();
    }

    pub fn close(&self) {
        self.pause();
        if let Some(session) = self.session().take() {
            session.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn play(self: &Arc<Self>, from_ms: u64) {
        self.pause();
        let Some(model) = self.session().as_ref().map(|s| s.model.clone()) else {
            return;
        };
        match Playback::start(&model, from_ms.min(model.length())) {
            Ok(playback) => {
                *self.playback.lock().unwrap_or_else(|e| e.into_inner()) = Some(playback);
                self.follow();
            }
            Err(error) => {
                if let Some(session) = self.session().as_mut() {
                    let error = match error {
                        PlayError::NoOutput => EditError::NoOutput,
                        PlayError::Read => EditError::Unreadable,
                        PlayError::Output(_) => EditError::Playback,
                    };
                    session.fail(error, None);
                }
                // The window set itself to playing; without this it would wait forever.
                let _ = self.app.emit(
                    PLAYHEAD_EVENT,
                    Playhead {
                        playing: false,
                        position_ms: from_ms,
                    },
                );
                self.emit();
            }
        }
    }

    pub fn pause(&self) {
        let stopped = self
            .playback
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(playback) = stopped {
            let position_ms = playback.position_ms();
            drop(playback);
            let _ = self.app.emit(
                PLAYHEAD_EVENT,
                Playhead {
                    playing: false,
                    position_ms,
                },
            );
        }
    }

    /// Reports the playhead while playing and stops at the end.
    fn follow(self: &Arc<Self>) {
        let this = self.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(PLAYHEAD_EVERY);
                let playback = this.playback.lock().unwrap_or_else(|e| e.into_inner());
                let Some(p) = playback.as_ref() else { return };
                let (position_ms, finished) = (p.position_ms(), p.finished());
                drop(playback);
                if finished {
                    this.pause();
                    return;
                }
                let _ = this.app.emit(
                    PLAYHEAD_EVENT,
                    Playhead {
                        playing: true,
                        position_ms,
                    },
                );
            }
        });
    }

    pub fn match_loudness(self: &Arc<Self>) {
        let Some(job) = self.start_job(EditJob::Loudness) else {
            return;
        };
        let this = self.clone();
        std::thread::spawn(move || {
            let tracks = &job.model.tracks;
            let mut gains = Vec::new();
            for (index, track) in tracks.iter().enumerate() {
                if job.cancel.load(Ordering::Relaxed) {
                    return this.end_job(job.session, None);
                }
                let measured = loudness::measure(&track.path).ok().flatten();
                gains.push((track.id, loudness::gain_for(measured)));
                this.job_progress(job.session, (index + 1) as f32 / tracks.len() as f32);
            }
            this.end_job(job.session, None);
            this.change(Some(job.session), |s| {
                let mut model = std::mem::take(&mut s.model);
                s.history
                    .apply(&mut model, &EditCommand::SetGains { gains });
                s.model = model;
            });
        });
    }

    /// Writes the mix to `path`, and with `per_track` one more file per track next to it.
    pub fn export(self: &Arc<Self>, path: PathBuf, per_track: bool) {
        let Some(job) = self.start_job(EditJob::Export) else {
            return;
        };
        let this = self.clone();
        std::thread::spawn(move || {
            let model = &job.model;
            let mut targets = vec![(path.clone(), model.clone())];
            if per_track {
                for track in &model.tracks {
                    let mut single = model.clone();
                    single.tracks.retain(|t| t.id == track.id);
                    single.tracks[0].solo = false;
                    let taken: Vec<&Path> = targets.iter().map(|(p, _)| p.as_path()).collect();
                    let target = sibling(&path, &track.name, &taken);
                    targets.push((target, single));
                }
            }
            let result = export::export_all(&targets, &job.cancel, |f| {
                this.job_progress(job.session, f);
            });
            let error = match result {
                Ok(()) => None,
                Err(export::ExportError::Cancelled) => Some(EditError::Cancelled),
                Err(export::ExportError::Read) => Some(EditError::Unreadable),
                Err(export::ExportError::Write) => Some(EditError::Write),
            };
            if error.is_none()
                && let Some(session) = this.session().as_mut().filter(|s| s.id == job.session)
            {
                session.exported = targets.into_iter().map(|(p, _)| p).collect();
            }
            this.end_job(job.session, error);
        });
    }

    pub fn cancel_job(&self) {
        if let Some(session) = self.session().as_ref() {
            session.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn start_job(&self, kind: EditJob) -> Option<Job> {
        let job = {
            let mut session = self.session();
            let session = session.as_mut()?;
            if session.job.is_some() {
                return None;
            }
            session.job = Some(kind);
            session.job_fraction = 0.0;
            session.exported.clear();
            session.cancel = Arc::new(AtomicBool::new(false));
            Job {
                session: session.id,
                cancel: session.cancel.clone(),
                model: session.model.clone(),
            }
        };
        self.emit();
        Some(job)
    }

    fn job_progress(&self, session_id: u64, fraction: f32) {
        if let Some(session) = self.session().as_mut().filter(|s| s.id == session_id) {
            session.job_fraction = fraction;
        }
        self.emit();
    }

    fn end_job(&self, session_id: u64, error: Option<EditError>) {
        if let Some(session) = self.session().as_mut().filter(|s| s.id == session_id) {
            session.job = None;
            session.error = error;
            session.error_file = None;
        }
        self.emit();
    }

    fn emit(&self) {
        if let Some(snapshot) = self.snapshot() {
            let _ = self.app.emit(EDIT_EVENT, snapshot);
        }
    }

    fn session(&self) -> MutexGuard<'_, Option<Session>> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn open_session(folder: &Path, id: u64) -> Session {
    let store = store_dir().join(format!("{}.json", folder_key(folder)));
    let mut model: EditModel = match fs::read(&store) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            // Unreadable cuts are put aside, never overwritten by the next save.
            let _ = fs::rename(&store, store.with_extension("json.unreadable"));
            EditModel::default()
        }),
        Err(_) => EditModel::default(),
    };
    // A file that is gone cannot be played; its track waits aside with its cuts until it is back.
    let (present, missing) = std::mem::take(&mut model.tracks)
        .into_iter()
        .partition(|t| t.path.exists());
    model.tracks = present;
    model.complete();
    Session {
        id,
        cancel: Arc::new(AtomicBool::new(false)),
        store,
        folder: folder.to_owned(),
        model,
        missing,
        history: History::default(),
        loading: Vec::new(),
        peaks: HashMap::new(),
        job: None,
        job_fraction: 0.0,
        exported: Vec::new(),
        error: None,
        error_file: None,
    }
}

/// Writes the cuts at once (all of them, missing tracks included); a failure is shown, because
/// cutting on without saving would lose the work on closing.
fn save(session: &mut Session) {
    let mut stored = session.model.clone();
    stored.tracks.extend(session.missing.iter().cloned());
    stored.tracks.sort_by_key(|t| t.id);
    let partial = session.store.with_extension("json.part");
    let written = session
        .store
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| serde_json::to_vec(&stored).map_err(std::io::Error::other))
        .and_then(|bytes| fs::write(&partial, bytes))
        .and_then(|()| fs::rename(&partial, &session.store));
    if written.is_err() {
        session.fail(EditError::NotSaved, None);
    }
}

fn snapshot(session: &Session) -> EditSnapshot {
    let model = &session.model;
    EditSnapshot {
        folder: session.folder.clone(),
        tracks: tracks_of(session, model),
        loading: session.loading.clone(),
        length_ms: model.length(),
        can_undo: session.history.can_undo(),
        can_redo: session.history.can_redo(),
        job: session.job,
        job_fraction: session.job_fraction,
        exported: session.exported.clone(),
        error: session.error,
        error_file: session.error_file.clone(),
        missing: session.missing.iter().map(|t| t.path.clone()).collect(),
    }
}

fn tracks_of(session: &Session, model: &EditModel) -> Vec<EditTrack> {
    model
        .tracks
        .iter()
        .map(|t| EditTrack {
            id: t.id,
            name: t.name.clone(),
            path: t.path.clone(),
            length_ms: t.length_ms,
            gain_db: t.gain_db,
            muted: t.muted,
            solo: t.solo,
            audible: model.audible(t),
            peaks: session.peaks.contains_key(&t.id),
            clips: t.clips.clone(),
        })
        .collect()
}

/// `Mix.flac` + `Lena` -> `Mix - Lena.flac`; `Mix - Lena 2.flac` when that name is `taken` already
/// in this export (two tracks of the same name).
fn sibling(path: &Path, name: &str, taken: &[&Path]) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_else(|| "flac".into());
    let clean: String = name
        .chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { ' ' } else { c })
        .collect();
    let clean = clean.trim();
    (1..)
        .map(|n| match n {
            1 => path.with_file_name(format!("{stem} - {clean}.{ext}")),
            n => path.with_file_name(format!("{stem} - {clean} {n}.{ext}")),
        })
        .find(|candidate| !taken.contains(&candidate.as_path()))
        .unwrap_or_else(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_track_names_never_collide() {
        let mix = Path::new("/out/Mix.flac");
        let first = sibling(mix, "Firefox - Tab", &[mix]);
        assert_eq!(first, Path::new("/out/Mix - Firefox - Tab.flac"));
        let second = sibling(mix, "Firefox - Tab", &[mix, &first]);
        assert_eq!(second, Path::new("/out/Mix - Firefox - Tab 2.flac"));
        assert_eq!(
            sibling(mix, "a/b:c", &[]),
            Path::new("/out/Mix - a b c.flac")
        );
    }
}
