# Talkloom - handoff

Written 2026-12-01 at the end of the prototype session in `~/projects/audio`.
Start here, then talk to Flo before writing code (his Taktung: goal, concept, limits, then his yes).

## Vision

Open-source desktop app for people who are **not** developers: install like an Apple app, start,
enjoy. No terminal, no manual model downloads, no config files.

Look: Apple-like - glass surfaces ("Liquid Glass" feel), calm, noble, few controls, large rounded
corners. The glass is inside the app only; seeing the desktop through the window is not required
(and not possible on Wayland anyway).

Three tasks, each a tile on the start screen:

1. **Record** - audio of one or more apps/browser tabs into one file. Option: one track per source
   as well (feeds the transcriber, see below).
2. **Edit** - put several files on a timeline (e.g. Craig per-speaker tracks + extra audio). Cut,
   short fades only, volume per track, loudness matching. "Simple" means: everything an editor can
   do, every function clickable and obvious. Flo knows this is the hardest part.
   Optional AI chat on top ("cut out the pause" -> "which one, the one at 23:11?" -> does it).
3. **Transcribe** - local Whisper, optional cloud API for people who cannot run a model. Several
   files = one speaker each (file name = speaker), merged into a conversation by time. One file
   with several speakers (legacy recordings, Flo has many) = diarization, plus an optional LLM pass
   on the finished text to decide who said what. Per-speaker tracks are the clear recommendation
   and the app says so.

## Decisions so far

- **Rust + Tauri**, frontend Vue 3 + TypeScript (Flo's home turf). Not Nuxt: no server needed.
- Clean, senior-level structure: whatever differs per OS sits behind an internal interface with
  small separate platform parts, never `if windows ... else ...` spread through the code. A few
  more lines for clearly separated, maintainable pieces are worth it.
- Linux capture natively via `pipewire-rs`, not by shelling out to `pw-record` (end users may not
  have the CLI tools).
- Windows/macOS modules: scaffold that compiles and reports "not supported yet". Real
  implementations later (Windows: WASAPI process loopback, Win10 2004+; macOS: Core Audio process
  taps, 14.4+). They can only be tested on those platforms or in CI.
- Whisper embedded via `whisper-rs` (whisper.cpp). Model download inside the app: one button,
  progress bar, done.
- **Editor: command layer from day one.** Every edit (cut, fade, gain, find silence, ...) is an
  undoable command. The AI chat later gets exactly these commands as tools. Chat only after the
  editor works without AI; whether it ships in 1.0 is decided then.
- **Stages, each usable and accepted by Flo on its own:**
  1. Tauri shell with the Talkloom look + Record (Linux)
  2. Transcribe
  3. Edit

## Stage 1 (Record) - accepted by Flo 2026-12-01

Goal (user's view): "I install Talkloom, pick Discord and my browser tab, press record and get a
file - without ever seeing a terminal."

- Tauri app, three tiles; only Record is active, the others say "soon".
- Rust core with an `AudioCapture` trait; Linux module on PipeWire; Windows/macOS scaffold.
- Several sources at once: one mixed file, one track per source, or both. Live level meter per
  source. Crash safety as in the prototype (see below).

## Transcript output

- Markdown for reading and further use: header (files, speakers, duration, model, date), then one
  line per turn: `[00:12:03-00:12:07] **Lena:** ...`. Overlaps (people talking over each other)
  are marked.
- Plus JSON with everything down to word level (start, end, speaker, probability), so others can
  build on it.
- **Skip silence before Whisper.** Whisper hallucinates in long silence ("Untertitel im Auftrag
  des ZDF", loops). Use VAD (Silero; whisper.cpp has VAD support) to cut speech segments, transcribe
  only those, keep their original timestamps. Conversation = all segments of all speakers sorted
  by start time.

## Learnings to carry over

From the Linux prototype (`~/projects/audio`, Python/GTK, works, Flo used it):

- Wayland/GNOME gives no window -> process mapping. Pick audio **streams**, not windows.
- Firefox/Zen: one stream per tab, `media.name` = tab title. Chrome: all tabs in one stream
  (per-tab needs a browser extension with `tabCapture`). Discord: all voices in one stream (per
  voice: Craig).
- A stream with state "running" can still be silent - only a level meter tells the truth.
- Recording a stream: link its output ports to our capture node. Set no-fallback/no-reconnect,
  otherwise WirePlumber silently relinks to another stream or the microphone when the source ends.
- Recorder processes must die with the app (prototype: `PR_SET_PDEATHSIG`). App crash -> file is
  finalized cleanly. Recorder hard-killed -> audio intact but FLAC STREAMINFO has no length.
  `ffmpeg -c copy` does **not** fix that; re-encoding does (lossless, verified bit-identical).
  Proposed for Talkloom: write `*.recording.flac`, rename on clean stop, repair leftovers at start.
- Level data arrives in bursts: meter with peak hold + falloff, label derived from the bar.

From Flo's Brevoria transcription tool (`/mnt/data/ai/tools/transcribe`, faster-whisper large-v3

- pyannote community-1, works well on German D&D sessions). Use as experience, Talkloom must not
  depend on it:

* Do not give Whisper a name list as prompt: it dropped speech and invented names in quiet parts.
* pyannote without a speaker count invents far too many speakers (12 for 5). Ask the user for the
  number of speakers.
* Mixed-file diarization labels are rough (one label = two people, label switches mid-sentence):
  treat as hints; the LLM pass decides by content.
* Diarization in Rust without Python: look at `sherpa-onnx` (pyannote segmentation + speaker
  embedding as ONNX). Not decided, research item.

## Before the first public release

Signed builds, otherwise macOS blocks the app ("unverified developer") and Windows shows
SmartScreen. macOS needs the Apple Developer Program (99 USD/year). Windows has free options for
OSS. Check exactly before Flo pays anything.

## Environment (Flo's machine, checked 2026-12-01)

Ubuntu, GNOME on Wayland, PipeWire 1.6.2, Rust 1.96, Node 24, pnpm 11, clang/libclang 21,
webkit2gtk-4.1 2.52, RTX 4060 Ti 16 GB.
Missing: `libpipewire-0.3-dev` (apt), `tauri-cli` (`cargo install tauri-cli` or via pnpm).
Installing them is Flo's machine - say what and why first.

## Settled with Flo

- **Git:** commit cleanly straight on `main` until 1.0, feature branches after that. Write this
  into the project `CLAUDE.md`.
- **Tooling:** Rust project - use what is modern, common and helpful, no need to ask.

## Stage 2 (Transcribe) - accepted by Flo 2026-12-01 (first version)

- Worker process per job (`talkloom --transcribe`), whisper.cpp via whisper-rs with Vulkan,
  Silero VAD, language detected once per file on its longest speech window.
- Transcript projects: stored in the OS data folder (`transcribe/project.rs`), outputs
  `Transkript.md` / `.json` next to the audio. Rename, add, remove, redo one file, change
  language, discard (to the trash) without recognising everything again.
- UI: status ring per file, live preview, one next action in the bottom bar, busy tiles on the
  home screen, warning when closing during a recording or transcription.
- Lessons: dev builds need optimised dependencies (generic code from libraries is compiled in
  our crate; `opt-level = 1` for it too), and full debug info made `target/` 17 GB and stalled
  Flo's disk.
- Open: the full 3 h session test (PLAN.md S1), then the rest of PLAN.md.

## Stage 3 (Edit) - first version accepted by Flo 2026-12-01

- `src-tauri/src/edit/`: `model` (tracks of clips, every change an `EditCommand` with undo by
  model snapshots; these commands are the future AI assistant's tools), `render` (one renderer
  for playback and export: clips per track, silence in gaps, 10 ms fades at clip edges except
  seamless splits), `player` (cpal, renderer thread feeds a short queue), `export` (FLAC/WAV),
  `loudness` (EBU R128 to -20 LUFS), `peaks` (waveform, 100/s, cached). `media/` holds the shared
  file reader with seeking and the streaming resampler.
- `src/components/EditTimeline.vue`: one canvas for the visible part; waveform mipmaps; overlays
  for selection and playhead; the playhead glides between Rust's 30 Hz updates.

Editor rules Flo set (keep them):

- **Dragging never cuts or covers anything.** A moved or stretched clip docks to its neighbour
  (sticks for 28 px), pulled further it pushes the neighbours along like wagons; order on a track
  stays. Flo: cutting on drag is what annoys him in other programs.
- **The preview of a drag is computed by Rust (`edit_preview`) with the same rule as the drop**;
  never mirror model rules in TypeScript.
- **Young to old:** everything clickable and labelled, shortcuts only as extras in tooltips.
  Before UI decisions, research Apple's way (GarageBand, Logic, Final Cut guides, HIG); Flo wants
  it "perfekt", not improvised.
- Apple patterns in use: clip header strip moves (Shift: whole track), edges trim, dragging in
  the waveform is a marquee over exactly the swept tracks (ruler: all tracks), Shift-click on a
  track head toggles it in the selection, split affects only the chosen clip's track, right-click
  menus short with verbs, groups, red for deleting, unavailable entries dimmed.
- Two ways to delete a marked stretch: "Entfernen" (closes the gap) and "Durch Stille ersetzen".
- Transport bar in three zones (transport + LCD time, context actions, tools). Text must never
  overlap at any window width: one row with tool labels when wide, icons only in the middle, two
  rows (context under the controls) when narrow; widths measured, `e2e/layout.spec.ts` checks
  760/1040/1600 px in light and dark.

Working with Flo on this project (2026-12-01):

- Build freely, commit when a part works; start nothing (app, GPU runs, browser tests) without
  asking; say the plan before building and wait for his yes.
- His PC: builds with `nice -n 19 -j 2`; small `target/` (no full debug info); the app is started
  by Flo with `pnpm dev:app` when Claude says "guck".
- sudo only in Flo's own terminal; give him the command.
- No version bump, tag, release or push without Flo.

## Hardening goal run (2026-12-01/02)

`PLAN.md` has every slice with its result and numbers. What changed for the next session:

- `pnpm verify` is the one gate (see CLAUDE.md). E2E runs in WebKit against `e2e/mock/`, which
  plays the backend (engine, worker, editor) and records the commands the UI sends.
- Editor rounded off: vertical scrolling with an own ruler strip, zoom buttons in the corner
  above the heads, Ctrl+A / Escape, a -1 dBTP true-peak limiter (`edit/limiter.rs`) in the one
  render path, clear problem states, missing files waiting aside with their cuts.
- Rules found by tests and now enforced: no clip under 50 ms (a split that close to an edge does
  nothing, a cut takes slivers along); tracks added outside commands stay in every undo state;
  track ids are never reused; an export is all or nothing and never damages an existing file.
- Headless modes for scripts: `talkloom --transcript <files>`, `talkloom --export <edit> <out>`.
- An independent review found nine crash/data-loss risks in stages 2 and 3; seven are fixed
  (emptied tracks coming back, per-track export replacing files, silent save failures,
  background work landing in a newer edit or project, stuck play button, drifting waveforms at
  22.05 kHz, transcripts written in place). Two are design questions for Flo at the top of
  `PLAN.md` (renamed folders, hand edits in `Transkript.md`).
- Background work in the editor carries its session id; in transcription a run carries its
  project folder. Keep that when adding new background jobs.

Next: Stage 4 on Windows, planned in `PLAN-windows.md` (Flo works on it at his Windows machine).
Then Flo reviews the goal run. After that Flo has ideas for the editor;
candidates: shorten pauses, edit by text, filler words, noise reduction, automatic sync, copy and
paste; before 1.0: UI in English and German, about dialog with version and new icon.
