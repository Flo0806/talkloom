# Talkloom

Open-source desktop app for non-developers: record app/tab audio, edit on a timeline, transcribe
locally. Install, start, enjoy: no terminal, no config files. Background and decisions: `HANDOFF.md`.
Stack: Tauri 2 + Rust core, frontend Vue 3 + TypeScript + Vite, plain CSS with design tokens.

## Workflow

- Git: commit straight on `main` until 1.0, feature branches after that (Flo, 2026-12-01).
  Commit on your own whenever a part works (Flo, 2026-12-01). One-line Conventional Commit,
  no body, no trailers.
- Remote: `origin` = github.com/Flo0806/talkloom. Push only when Flo asks. Never merge or release.
- Stages, each accepted by Flo on its own: 1. shell + Record (Linux), 2. Transcribe, 3. Edit.
- Talk before code, investigate before changing, one usable step at a time.
- Rust tooling: use what is modern and common, no need to ask.
- Keep Flo's PC usable (2026-12-01): cargo is capped at 4 jobs (`src-tauri/.cargo/config.toml`).
  Run own builds with `nice -n 19` (ionice does nothing on his NVMe) and prefer `cargo check`
  over `cargo build`.
- Nothing is started without asking Flo first: no app, no transcription run, no browser or E2E
  test (2026-12-01). Building and `cargo check` are fine. When something should run, ask; Flo
  starts the app with `pnpm dev:app` (no Rust rebuild on every save). Exception: inside a goal
  run Flo started, `pnpm verify` and headless checks may run (never the app window, never sound).
- `pnpm verify` is the one yes/no: six gates (frontend format/lint/types, cargo fmt/clippy,
  cargo test, Vitest, Playwright WebKit against `e2e/mock/`, engine E2E on a null sink).
  Visual baselines: `pnpm exec playwright test e2e/visual.spec.ts --update-snapshots` after an
  intended UI change, and look at the new images before committing them.

## Architecture

- `src-tauri/src/engine/` runs in its own process (`talkloom --engine`), spawned by the app. It owns
  all capture and file writing and talks JSON lines over stdin/stdout (`protocol.rs`). It dies with
  the app (SIGTERM) and then finishes every file cleanly.
- Everything that differs per OS sits behind an interface with small platform modules
  (`capture/linux`, `capture/windows`, `capture/macos`, `platform/`). Never spread `cfg` checks
  through the code.
- Recordings are written as `*.recording.flac` and renamed on clean stop; leftovers from a hard kill
  are repaired by re-encoding at engine start.
- Headless helpers in the same binary, for checks and scripts: `--transcript <files>` (the app's
  transcript path without a window) and `--export <edit.json> <out>`.
- The E2E mock (`e2e/mock/backend.ts`) answers commands and plays events; it never copies Rust's
  edit rules. Edit journeys assert the commands the UI sends.
- Linux capture talks to PipeWire natively (`pipewire` crate), no CLI tools. We link source ports to
  our own nodes ourselves, so WirePlumber never relinks to a fallback.

## Code rules

- All code, names, ids, comments and docs in English; UI text is German.
- Comments: short, senior style, only the why.
- No em-dashes or en-dashes anywhere. Use a plain hyphen.
- Rust: `cargo fmt`, `cargo clippy -- -D warnings`. Frontend: `pnpm fmt`, `pnpm lint` (oxfmt, oxlint),
  `pnpm typecheck` (vue-tsc).
- Design tokens live in `src/styles/tokens.css`, everything else reads them.
