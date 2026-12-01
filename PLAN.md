# Stage 2 - Transcribe (goal run plan)

Goal (Flo's view): "I drop the tracks of a recording in, press Transcribe and get a conversation
with names and timestamps, without installing anything."

Goal condition: **every slice below is checked and `pnpm verify` exits 0.**

Tier: application, unattended. Flo reviews this plan and its criteria before the run starts.

## Rules for the run

- Commit per slice on `main` (one-line Conventional Commit, no body, no trailers). Never push.
- Only local work: GPU and CPU are free at night, no paid services, no network except the
  downloads named below.
- Flo's data is read-only: Craig zips in `~/Downloads` are copied to the scratchpad, never moved
  or changed. Real-data results stay in the scratchpad and are not committed.
- Every claim in a slice is backed by a check that ran; numbers go into the slice's "Result".
- At a real fork that changes what Flo gets (not a technical detail), stop that slice, note the
  question at the top of this file and continue with the next independent slice.

## Slices

### [ ] S0 - `pnpm verify` and test harness

One command, cheap to expensive, exit 0 or not:

1. `oxfmt --check`, `oxlint`, `vue-tsc`
2. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`
3. `cargo test` (unit + property tests)
4. `vitest run` (frontend logic)
5. Playwright E2E in **WebKit** (Tauri on Linux renders with WebKitGTK) against the frontend with
   a mocked engine (`e2e/mock/`, moved from the scratchpad prototype), plus visual baselines
6. Engine E2E with real PipeWire streams on a null sink (`scripts/e2e-engine.py`, moved from the
   scratchpad, 17 checks today); skipped with a clear message when PipeWire is not running

Accept:

- `pnpm verify` runs all six gates and exits 0 on the current code.
- Sabotage probe: breaking one rule in each gate (a copy of a file, restored afterwards) makes
  `pnpm verify` exit non-zero.
- Needs: Playwright WebKit download (~100 MB). If WebKit needs system packages, install them with
  `sudo npx playwright install-deps webkit` in a Terminal-panel tab (sudo works there, not in the
  sandboxed shell). Never type a password: if sudo asks for one, fall back to Chromium for this
  run and note it here for Flo.

### [ ] S1 - Fast and memory-safe recognition

- Measure the packed windows on the 5-minute Craig excerpt against the first run (118 s).
- Decode and resample in a stream instead of whole files in memory: a 3 h track at 48 kHz is
  2 GB as f32 today.
- Property tests (`proptest`) for `packing`: every speech sample lands in exactly one piece,
  windows never exceed 28 s, `to_original_ms` is monotonic and inside the file.

Accept:

- 5-minute, 6-track excerpt: at most 45 s on Flo's RTX 4060 Ti (was 118 s).
- Timestamps: for segments with the same text in the old and new run, start times differ by at
  most 0.5 s.
- One full Craig session (about 3 h, 6 tracks) finishes without error; time and peak memory
  (`/usr/bin/time -v`) recorded here. Peak memory below 1.5 GB.

### [ ] S2 - Worker and model handling in the app

- App starts one `talkloom --transcribe` worker per job, forwards its events, can cancel it,
  reports a crash as `crashed` (never a silent stop).
- Model status and download as Tauri commands with progress events and cancel; a failed or
  cancelled download leaves no partial file behind.
- `tauri-plugin-dialog` for choosing files.

Accept:

- Rust tests: a job with an unreadable file ends in `failed/unreadable` with the file index; a
  killed worker ends in `crashed`; a cancelled download removes its `.part` file.
- `ModelStatus` is used (the current clippy error is gone).

### [ ] S3 - Transcribe view

- Model card: what it is, size, one button, progress bar, readable error, retry.
- Add files by button and by drag and drop; one row per file with an editable speaker name.
  Default names: Craig `3-telospyr.flac` -> `telospyr`, Talkloom `Firefox - Tab.flac` ->
  `Firefox - Tab`, otherwise the file name without extension.
- Language: from the system language (German -> "Deutsch"), or "Automatisch erkennen".
- Start, cancel, progress per file with the current stage in plain German.
- Result: preview of the first turns, "Öffnen", "Im Ordner zeigen".
- All errors in plain German through `messages.ts`, never raw codes.
- The home tile "Transkribieren" is active.

Accept (Playwright WebKit journeys against the mocked engine):

- no model -> download -> progress -> ready
- add three files -> rename one speaker -> start -> progress -> result with preview
- cancel during recognition -> back to the file list, files kept
- unreadable file -> German error naming the file
- visual baselines for: empty, files added, running, done (light and dark)
- Vitest: speaker-name defaults for the three patterns above, plus umlauts and dots in names.

### [ ] S4 - From recording to transcript

- After a recording, "Transkribieren" opens the view with the recorded tracks (not `Mix.flac`
  when per-source tracks exist; the mix alone when it is the only file).

Accept: Playwright journey record -> stop -> "Transkribieren" -> files listed with the right
speaker names.

### [ ] S5 - Transcript quality checks on real data

On the full Craig session from S1 (local only, not committed):

- no known hallucination lines, no empty turns
- in the JSON, word times inside each segment are ascending and inside the segment
- every speaker of the session appears
- overlaps are marked where two tracks have speech at the same time

Accept: a small checker (`scripts/check-transcript.py`) that asserts the four points on any
`Transkript.json`, run on the session, result recorded here.

### [ ] S6 - Package

- `.deb` depends on `libvulkan1` too (whisper uses Vulkan), checked with `dpkg-deb -f`.
- `ldd` on the packaged binary finds every library.
- Release build transcribes the 5-minute excerpt (proves the packaged binary has working GPU
  code, not only the dev build).

Accept: the three checks above pass; `.deb` path and size recorded here.

### [ ] S7 - Hand-over

- README for people (install, first recording, first transcript) and for developers (setup,
  `pnpm verify`, architecture in a few lines).
- `HANDOFF.md` updated: what was built, numbers from S1/S5, what is open.
- One independent review agent reads the stage-2 diff for crash and data-loss risks; each real
  finding becomes a test and a fix.

Accept: README and HANDOFF exist and match the code; review findings resolved or listed here
with a reason.

## Not in this run

Diarization of single-file recordings, LLM speaker pass, cloud API, Windows/macOS capture, the
about dialog. Each comes after Flo accepts stage 2.
