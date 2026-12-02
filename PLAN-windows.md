# Stage 4 - Talkloom on Windows

Written 2026-12-02 on Linux for the session on Flo's Windows machine. Read `CLAUDE.md`,
`HANDOFF.md` and `README.md` first. Flo works alongside (collaboration, not a goal run): say the
plan before each slice, he says yes, commit on `main` when a part works, push only when he says.

Goal (Flo's view): "On Windows I install Talkloom, cut and transcribe like on Linux, and record
Discord and my browser."

Concept:

1. The app builds on Windows (MSVC) into an installer; editor and transcription run unchanged,
   transcription on the GPU via Vulkan where the Vulkan SDK is there, else on the CPU.
2. `capture/windows.rs` implements `AudioCapture` with WASAPI process loopback: sources are the
   processes with an audio session, one capture stream per chosen process (its process tree), the
   same JSON protocol, level meters, mix / tracks / both, files finished cleanly.
3. `platform/windows.rs`: a Job Object so the engine dies with the app, as on Linux.

Limits known before starting:

- Process loopback needs Windows 10 2004 (build 19041) or newer; older Windows gets the existing
  "not supported" message.
- Per process, not per browser tab. Chrome and Edge play audio from a separate "Audio Service"
  utility process; capturing the browser's main process with its tree should include it (check).
  Discord: all voices in one stream, as on Linux.
- The installer is unsigned: SmartScreen warns on first start (signing is a later decision).
- The PipeWire engine test (`scripts/e2e-engine.py`) is Linux only; `pnpm verify` skips it on
  Windows. Recording on Windows needs its own scripted check (W3).
- Visual baselines are per platform (`*-webkit-win32.png`): create them on Windows with
  `pnpm exec playwright test e2e/visual.spec.ts --update-snapshots`, look at every image, commit.
- Craig test data and the speech model are not on the Windows machine; the model downloads in the
  app (874 MB), test audio can be any recording.

## Slices

### [ ] W0 - Builds and verifies on Windows

Tools: Visual Studio Build Tools (C++), Rust (MSVC), Node + pnpm, CMake, LLVM (for whisper-rs
bindgen), Git for Windows (its bash runs `pnpm verify`), Python 3. Accept: `pnpm tauri build`
gives an installer; `pnpm verify` gates 1-5 green (gate 6 says skipped); win32 baselines looked at.

### [ ] W1 - Transcribe and edit on Windows

Vulkan feature of whisper-rs also for Windows if the Vulkan SDK builds, else CPU; say which.
Accept: `talkloom --transcript` on a few minutes of multi-speaker audio, time noted; an export via
`talkloom --export`; in the app (Flo starts it): load model, transcribe, cut, play, export.

### [ ] W2 - Engine dies with the app

Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` in `tie_to_parent`. Accept: killing the app
process ends the engine; a closed stdin still finishes files (already shared code).

### [ ] W3 - Recording with WASAPI process loopback

Sources from the audio sessions (`IAudioSessionManager2`), grouped by process, names from the
executable / window title. Capture via `ActivateAudioInterfaceAsync` with
`AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` (`INCLUDE_TARGET_PROCESS_TREE`), resampled to the
engine's 48 kHz stereo. Accept: a scripted check like the Linux one (a helper process plays a
known tone, the engine lists it, records it, the file has the tone and the right length; stopping
and a hard kill behave as on Linux, the leftover is repaired); Flo records Discord plus a browser.

### [ ] W4 - Installer

Accept: the installer installs, the app starts from the start menu, uninstall leaves the user's
recordings and transcripts alone.
