# Talkloom

Record what your apps play, cut it on a timeline, and turn conversations into text. Everything
stays on your computer. No terminal, no config files.

## For people

### Install (Linux)

Download `Talkloom_<version>_amd64.deb` and open it with your software centre, or run
`sudo apt install ./Talkloom_<version>_amd64.deb`. Talkloom needs PipeWire (the sound system of
current Ubuntu, Fedora and Debian). Windows and macOS follow.

### Record

1. Start what you want to record: a call, a video, music.
2. Open **Aufnehmen** and tick the sources. The level shows which ones make sound right now.
3. With several sources, choose how to save: one mixed file, one track per source, or both.
4. Press the round button. Press it again to stop. A crash never ruins a recording: it is
   finished cleanly the next time Talkloom starts.

### Transcribe

1. Open **Transkribieren**. The first time, load the speech model once (about 900 MB).
2. Drop in one file per person; the file name becomes the person's name (you can change it).
3. Press **Transkribieren**. `Transkript.md` and `Transkript.json` appear next to your files.
   Add files or fix a name later and only that part is redone.

### Edit

1. Open **Schneiden** and drop in your tracks.
2. Drag across the tracks to mark a stretch, then **Entfernen** (everything after moves up) or
   **Durch Stille ersetzen**. Drag a clip by its top bar to move it: it docks to its neighbour,
   pulled further it pushes it along. Nothing is ever cut by dragging.
3. Drag a clip's edge to shorten or lengthen it, right-click for more, undo anything.
4. **Angleichen** brings all speakers to the same loudness, **Exportieren…** writes FLAC or WAV.
   Your files are never changed; the cuts are remembered for the folder.

## For developers

Tauri 2 with a Rust core, frontend Vue 3 + TypeScript + Vite, plain CSS with design tokens.

```bash
pnpm install
pnpm dev:app      # the app (Rust is built once, not on every save)
pnpm verify       # every gate, cheap to expensive; exit 0 or not
```

`pnpm verify` runs: format, lint and types (oxfmt, oxlint, vue-tsc); `cargo fmt` and clippy;
`cargo test` (unit, property and renderer reference tests); Vitest; Playwright journeys, a layout
check and visual baselines in WebKit against a mocked backend (`e2e/`); and the engine with real
PipeWire streams on a silent null sink (`scripts/e2e-engine.py`, skipped without PipeWire).

Linux build dependencies: `libwebkit2gtk-4.1-dev`, `libpipewire-0.3-dev`, `libasound2-dev`,
`libvulkan-dev`, `glslc`, `cmake`, `clang`. Package: `pnpm tauri build --bundles deb`.

### Architecture in short

- One binary, four roles: the app (`talkloom`), the capture engine (`--engine`, JSON lines over
  stdin/stdout, finishes files when the app dies), a transcription worker per job
  (`--transcribe`), and two headless helpers for scripts: `--transcript <files>` and
  `--export <edit.json> <out>`.
- `src-tauri/src/capture/`: PipeWire graph, own capture streams, links made by us. OS specifics
  sit behind small platform modules.
- `src-tauri/src/transcribe/`: whisper.cpp (Vulkan on Linux) with Silero VAD; one file per
  speaker, merged into a conversation by time.
- `src-tauri/src/edit/`: the edit model (tracks of clips, every change a command with undo), one
  renderer for playback and export with a -1 dBTP true-peak limiter, EBU R128 loudness.
- `src/`: the window; it mirrors Rust's state and keeps only what the window needs.

### Gentle builds

The build is set up so the machine stays usable: dependencies are optimised without debug info,
our own crate with line tables only (`Cargo.toml`), cargo runs at most four jobs
(`src-tauri/.cargo/config.toml`), and `pnpm verify` runs under `nice` with two jobs.
