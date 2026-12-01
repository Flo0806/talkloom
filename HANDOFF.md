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

## Stage 1 - proposal (agreed in principle, confirm with Flo before building)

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

## Open with Flo

- Confirm stage 1 as written above.

## Stage 2 (Transcribe) - status 2026-12-01 19:30, paused (Flo's D&D evening)

Done, not committed yet (clippy fails only because `ModelStatus` is not used until the app
side exists):

- `src-tauri/src/transcribe/`: `audio` (symphonia decode + rubato to 16 kHz mono), `models`
  (pinned Hugging Face URLs, SHA-256 check; models already downloaded to
  `~/.local/share/talkloom/models`), `packing` (pack VAD speech into <=28 s windows, map times
  back), `whisper` (whisper-rs + Vulkan, language detected once per file, hallucination filter),
  `conversation` (timeline, overlaps, Markdown + JSON), `mod.rs` (worker `talkloom --transcribe`).
- 26 unit tests green. First real run (6 Craig tracks, 5 min) worked on the GPU but took 118 s
  because every tiny VAD window cost a full 30 s Whisper pass; `packing` is the fix, not yet
  measured on real data.

Next:

1. Measure packing on the Craig excerpt (scratchpad job file `job5.json`), compare speed and
   check timestamps against the old run.
2. App side: worker process supervisor, model download commands with progress, dialog plugin.
3. Transcribe view (drop zone, speaker names, model card, progress, result) + "Transkribieren"
   button after a recording. Then commit.
