//! A transcript project: the files of one transcript, who speaks in each, and what was already
//! recognised. It lives in the app's data folder (one file per transcript folder), so names can
//! change, files come and go and single files be redone without recognising everything again.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    conversation::{self, Header, Segment},
    models,
};
use crate::protocol::{
    FileState, PreviewLine, ProjectFile, ProjectSnapshot, TranscribeErrorCode, WorkerFile,
};

const VERSION: u32 = 1;
/// Turns sent to the window; the full transcript is in the files.
const PREVIEW_TURNS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Fingerprint {
    size: u64,
    modified_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recognised {
    language: Option<String>,
    duration_ms: u64,
    segments: Vec<Segment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    id: u32,
    path: PathBuf,
    speaker: String,
    fingerprint: Option<Fingerprint>,
    result: Option<Recognised>,
    failed: Option<TranscribeErrorCode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    version: u32,
    folder: PathBuf,
    language: Option<String>,
    markdown: Option<PathBuf>,
    json: Option<PathBuf>,
    next_id: u32,
    files: Vec<StoredFile>,
}

pub struct Project {
    store: PathBuf,
    data: Stored,
}

/// `~/.local/share/talkloom/projects` on Linux, `%LOCALAPPDATA%\talkloom\projects` on Windows,
/// `~/Library/Application Support/talkloom/projects` on macOS.
pub fn default_store_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("TALKLOOM_DATA") {
        return PathBuf::from(dir).join("projects");
    }
    dirs::data_local_dir()
        .unwrap_or_default()
        .join("talkloom")
        .join("projects")
}

impl Project {
    /// The project for `folder`: what was stored for it before, or a new one.
    pub fn open(store_dir: &Path, folder: &Path) -> Self {
        let store = store_dir.join(format!("{}.json", folder_key(folder)));
        let data = fs::read(&store)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Stored>(&bytes).ok())
            .filter(|d| d.version == VERSION)
            .unwrap_or_else(|| Stored {
                version: VERSION,
                folder: folder.to_owned(),
                language: None,
                markdown: None,
                json: None,
                next_id: 1,
                files: Vec::new(),
            });
        let mut project = Self { store, data };
        project.forget_changed_files();
        project
    }

    pub fn folder(&self) -> &Path {
        &self.data.folder
    }

    /// Adds files that are not in the project yet, named after their file.
    pub fn add(&mut self, paths: &[PathBuf], name: impl Fn(&Path) -> String) {
        for path in paths {
            if self.data.files.iter().any(|f| &f.path == path) {
                continue;
            }
            let id = self.data.next_id;
            self.data.next_id += 1;
            self.data.files.push(StoredFile {
                id,
                path: path.clone(),
                speaker: name(path),
                fingerprint: fingerprint(path),
                result: None,
                failed: None,
            });
        }
    }

    pub fn rename(&mut self, id: u32, speaker: &str) {
        if let Some(file) = self.file_mut(id) {
            file.speaker = speaker.trim().to_owned();
        }
    }

    pub fn remove(&mut self, id: u32) {
        self.data.files.retain(|f| f.id != id);
    }

    /// Marks a file to be recognised again.
    pub fn redo(&mut self, id: u32) {
        if let Some(file) = self.file_mut(id) {
            file.result = None;
            file.failed = None;
            file.fingerprint = fingerprint(&file.path);
        }
    }

    /// A different language means everything is recognised again.
    pub fn set_language(&mut self, language: Option<String>) {
        if self.data.language == language {
            return;
        }
        self.data.language = language;
        let ids: Vec<u32> = self.data.files.iter().map(|f| f.id).collect();
        for id in ids {
            self.redo(id);
        }
    }

    pub fn language(&self) -> Option<&str> {
        self.data.language.as_deref()
    }

    /// Files that still need recognising, failed ones included.
    pub fn pending(&self) -> Vec<WorkerFile> {
        self.data
            .files
            .iter()
            .filter(|f| f.result.is_none())
            .map(|f| WorkerFile {
                id: f.id,
                path: f.path.clone(),
            })
            .collect()
    }

    pub fn record(
        &mut self,
        id: u32,
        language: Option<String>,
        duration_ms: u64,
        segments: Vec<Segment>,
    ) {
        if let Some(file) = self.file_mut(id) {
            file.result = Some(Recognised {
                language,
                duration_ms,
                segments,
            });
            file.failed = None;
        }
    }

    pub fn fail(&mut self, id: u32, code: TranscribeErrorCode) {
        if let Some(file) = self.file_mut(id) {
            file.failed = Some(code);
        }
    }

    pub fn save(&self) -> io::Result<()> {
        if let Some(dir) = self.store.parent() {
            fs::create_dir_all(dir)?;
        }
        let partial = self.store.with_extension("json.part");
        fs::write(
            &partial,
            serde_json::to_vec(&self.data).map_err(io::Error::other)?,
        )?;
        fs::rename(partial, &self.store)
    }

    /// Writes `Transkript.md` and `.json` from everything recognised so far. Next to the audio
    /// files when that folder is writable, else in `Documents/Talkloom/<folder name>`.
    pub fn render(&mut self) -> io::Result<()> {
        let (header, turns) = self.transcript();
        if turns.is_empty() && self.data.markdown.is_none() {
            return Ok(());
        }
        let markdown = conversation::markdown(&header, &turns);
        let json = conversation::json(&header, &turns);
        if let (Some(md), Some(js)) = (&self.data.markdown, &self.data.json)
            && write_whole(md, &markdown)
                .and_then(|()| write_whole(js, &json))
                .is_ok()
        {
            return Ok(());
        }
        let fallback = dirs::document_dir()
            .unwrap_or_default()
            .join("Talkloom")
            .join(self.data.folder.file_name().unwrap_or_default());
        for folder in [self.data.folder.clone(), fallback] {
            let _ = fs::create_dir_all(&folder);
            let (md, js) = output_paths(&folder);
            if write_whole(&md, &markdown)
                .and_then(|()| write_whole(&js, &json))
                .is_ok()
            {
                self.data.markdown = Some(md);
                self.data.json = Some(js);
                return Ok(());
            }
        }
        Err(io::Error::other("no writable folder for the transcript"))
    }

    /// Moves the written transcript to the trash and forgets the project.
    pub fn discard(&self) -> io::Result<()> {
        let outputs: Vec<&PathBuf> = [&self.data.markdown, &self.data.json]
            .into_iter()
            .flatten()
            .collect();
        let existing: Vec<&PathBuf> = outputs.into_iter().filter(|p| p.exists()).collect();
        if !existing.is_empty() {
            trash::delete_all(existing).map_err(io::Error::other)?;
        }
        match fs::remove_file(&self.store) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    pub fn snapshot(&self, running: bool) -> ProjectSnapshot {
        let (header, turns) = self.transcript();
        let preview = turns
            .iter()
            .take(PREVIEW_TURNS)
            .map(|t| PreviewLine {
                start_ms: t.start_ms,
                speaker: header.speakers.get(t.speaker).cloned().unwrap_or_default(),
                text: t.text.clone(),
                overlaps: t.overlaps,
            })
            .collect();
        ProjectSnapshot {
            folder: self.data.folder.clone(),
            files: self
                .data
                .files
                .iter()
                .map(|f| ProjectFile {
                    id: f.id,
                    path: f.path.clone(),
                    speaker: f.speaker.clone(),
                    state: match (&f.result, f.failed) {
                        (Some(r), _) => FileState::Done {
                            turns: conversation::conversation(r.segments.clone()).len(),
                            duration_ms: r.duration_ms,
                        },
                        (None, Some(code)) => FileState::Failed { code },
                        (None, None) => FileState::Pending,
                    },
                })
                .collect(),
            language: self.data.language.clone(),
            detected_language: self
                .data
                .files
                .iter()
                .find_map(|f| f.result.as_ref().and_then(|r| r.language.clone())),
            markdown: self.data.markdown.clone(),
            json: self.data.json.clone(),
            preview,
            running,
        }
    }

    /// Everything recognised so far as one conversation; a speaker per recognised file.
    fn transcript(&self) -> (Header, Vec<conversation::Turn>) {
        let done: Vec<(&StoredFile, &Recognised)> = self
            .data
            .files
            .iter()
            .filter_map(|f| f.result.as_ref().map(|r| (f, r)))
            .collect();
        let segments = done
            .iter()
            .enumerate()
            .flat_map(|(speaker, (_, r))| {
                r.segments
                    .iter()
                    .cloned()
                    .map(move |s| Segment { speaker, ..s })
            })
            .collect();
        let header = Header {
            speakers: done.iter().map(|(f, _)| f.speaker.clone()).collect(),
            files: done.iter().map(|(f, _)| file_name(&f.path)).collect(),
            duration_ms: done.iter().map(|(_, r)| r.duration_ms).max().unwrap_or(0),
            model: models::WHISPER_NAME.into(),
            created: jiff::Zoned::now().strftime("%Y-%m-%d %H:%M").to_string(),
        };
        (header, conversation::conversation(segments))
    }

    /// A file changed on disk since it was recognised is recognised again. A missing one (an
    /// unplugged drive) keeps what was recognised and is only marked unreadable.
    fn forget_changed_files(&mut self) {
        for file in &mut self.data.files {
            let now = fingerprint(&file.path);
            if now.is_none() {
                file.failed = Some(TranscribeErrorCode::Unreadable);
                continue;
            }
            if now != file.fingerprint {
                file.result = None;
                file.fingerprint = now;
            }
        }
    }

    fn file_mut(&mut self, id: u32) -> Option<&mut StoredFile> {
        self.data.files.iter_mut().find(|f| f.id == id)
    }
}

fn fingerprint(path: &Path) -> Option<Fingerprint> {
    let meta = fs::metadata(path).ok()?;
    let modified_ms = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis() as u64;
    Some(Fingerprint {
        size: meta.len(),
        modified_ms,
    })
}

pub(crate) fn folder_key(folder: &Path) -> String {
    let canonical = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_owned());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Replaces a file only once its new content is complete: a full disk leaves the old version.
fn write_whole(path: &Path, content: &str) -> io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let partial = path.with_file_name(format!(".{}.part", name.unwrap_or_default()));
    fs::write(&partial, content)
        .and_then(|()| fs::rename(&partial, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&partial);
        })
}

/// `Transkript.md` / `.json`, numbered when another transcript already exists there.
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("talkloom-test-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("audio")).unwrap();
            Self(dir)
        }
        fn audio(&self, name: &str) -> PathBuf {
            let path = self.0.join("audio").join(name);
            fs::write(&path, name).unwrap();
            path
        }
        fn store(&self) -> PathBuf {
            self.0.join("store")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn seg(text: &str, start: u64) -> Segment {
        Segment {
            speaker: 0,
            start_ms: start,
            end_ms: start + 500,
            text: text.into(),
            words: Vec::new(),
        }
    }

    fn name(path: &Path) -> String {
        path.file_stem().unwrap().to_string_lossy().into_owned()
    }

    #[test]
    fn new_files_are_pending_and_recorded_ones_are_not() {
        let s = Scratch::new("pending");
        let (a, b) = (s.audio("lena.flac"), s.audio("tom.flac"));
        let mut p = Project::open(&s.store(), &s.0.join("audio"));
        p.add(&[a.clone(), b.clone(), a.clone()], name);
        assert_eq!(p.pending().len(), 2);
        p.record(1, Some("de".into()), 1000, vec![seg("Hallo", 0)]);
        assert_eq!(
            p.pending()
                .iter()
                .map(|f| f.path.clone())
                .collect::<Vec<_>>(),
            vec![b]
        );
    }

    #[test]
    fn renaming_changes_the_transcript_without_recognising_again() {
        let s = Scratch::new("rename");
        let mut p = Project::open(&s.store(), &s.0.join("audio"));
        p.add(&[s.audio("x.flac")], name);
        p.record(1, None, 1000, vec![seg("Hallo", 0)]);
        p.render().unwrap();
        p.rename(1, "  Lena ");
        p.render().unwrap();
        let md = fs::read_to_string(p.data.markdown.as_ref().unwrap()).unwrap();
        assert!(md.contains("**Lena:** Hallo"));
        assert!(p.pending().is_empty());
    }

    #[test]
    fn rendering_again_keeps_the_same_files() {
        let s = Scratch::new("same");
        let mut p = Project::open(&s.store(), &s.0.join("audio"));
        p.add(&[s.audio("x.flac")], name);
        p.record(1, None, 1000, vec![seg("Eins", 0)]);
        p.render().unwrap();
        let first = p.data.markdown.clone();
        p.render().unwrap();
        assert_eq!(p.data.markdown, first);
        assert!(!s.0.join("audio/Transkript 2.md").exists());
        // Written whole and put in place: nothing half-written is left next to it.
        let leftovers: Vec<_> = fs::read_dir(s.0.join("audio"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn reopening_restores_names_and_results() {
        let s = Scratch::new("reopen");
        let folder = s.0.join("audio");
        let path = s.audio("x.flac");
        let mut p = Project::open(&s.store(), &folder);
        p.add(&[path], name);
        p.rename(1, "Lena");
        p.record(1, None, 1000, vec![seg("Hallo", 0)]);
        p.save().unwrap();
        let again = Project::open(&s.store(), &folder);
        let snap = again.snapshot(false);
        assert_eq!(snap.files[0].speaker, "Lena");
        assert!(matches!(snap.files[0].state, FileState::Done { .. }));
    }

    #[test]
    fn a_changed_file_is_recognised_again_after_reopening() {
        let s = Scratch::new("changed");
        let folder = s.0.join("audio");
        let path = s.audio("x.flac");
        let mut p = Project::open(&s.store(), &folder);
        p.add(std::slice::from_ref(&path), name);
        p.record(1, None, 1000, vec![seg("Hallo", 0)]);
        p.save().unwrap();
        fs::write(&path, "a longer, different recording").unwrap();
        assert_eq!(Project::open(&s.store(), &folder).pending().len(), 1);
    }

    #[test]
    fn a_new_language_redoes_every_file() {
        let s = Scratch::new("language");
        let mut p = Project::open(&s.store(), &s.0.join("audio"));
        p.add(&[s.audio("a.flac"), s.audio("b.flac")], name);
        p.record(1, None, 1000, vec![seg("Hallo", 0)]);
        p.record(2, None, 1000, vec![seg("Hi", 0)]);
        p.set_language(Some("en".into()));
        assert_eq!(p.pending().len(), 2);
    }

    #[test]
    fn speakers_follow_the_recognised_files() {
        let s = Scratch::new("speakers");
        let mut p = Project::open(&s.store(), &s.0.join("audio"));
        p.add(
            &[s.audio("a.flac"), s.audio("b.flac"), s.audio("c.flac")],
            name,
        );
        p.record(1, None, 5000, vec![seg("Erster", 0)]);
        p.record(3, None, 5000, vec![seg("Dritter", 1000)]);
        let preview = p.snapshot(false).preview;
        let who: Vec<_> = preview.iter().map(|l| l.speaker.as_str()).collect();
        assert_eq!(who, vec!["a", "c"]);
    }
}
