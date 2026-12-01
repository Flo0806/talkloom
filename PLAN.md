# Goal run - harden stages 1 to 3

Goal (Flo's view): "Record, transcribe and edit work as they do now, and stay that way: every
promise the app makes is checked by a machine, the package installs cleanly, and the next session
knows exactly where things stand."

Goal condition: **every slice below is checked and `pnpm verify` exits 0.**

Tier: application, unattended. The editor is rounded off (G1), nothing beyond that: Flo has ideas
for new editor features and those come as concepts first. Flo reviews the result the next day.

State at the start (2026-12-01): stage 1 (record) and the first versions of stage 2 (transcribe
projects) and stage 3 (editor with clips: split, move with docking and pushing, trim, marquee,
context menu, loudness, export) are accepted by Flo and committed. 73 Rust tests, no frontend
tests, no E2E yet.

## For Flo (questions from the run, nothing blocked)

1. **Renamed or moved folders:** cuts and transcripts are remembered per folder path. After a
   rename the edit opens empty and a transcript starts over (the stored work is untouched, just
   not found). Options: find the old store by the files' names and sizes, or ask "Ist das die
   Runde von vorher?". Your call, not built.
2. **Hand edits in `Transkript.md`:** every change in the app (a name, a new file) writes the
   transcript anew, so edits made in a text editor are lost. Options: leave a file alone once it
   was changed outside the app and write `Transkript 2.md`, or say so in the app. Your call.

## Rules for the run

- Commit per slice on `main` (one-line Conventional Commit, no body, no trailers).
- **No version bump, no tag, no release, no push.** Flo accepts everything before any of these.
- Gentle on Flo's PC: `nice -n 19` and at most `-j 2` for builds; `ionice` does nothing on his
  NVMe, so keep `target/` small (no full debug info, see `Cargo.toml`). GPU runs are fine.
- Running tests, headless browsers and GPU transcription is allowed in this run. Do not open the
  Tauri window and do not play sound on the speakers.
- Flo's data is read-only: Craig zips in `~/Downloads` are copied to the scratchpad, never moved
  or changed. Real-data results stay in the scratchpad and are not committed.
- sudo does not work from any shell Claude starts. If a step needs a system package, note it at
  the top of this file and continue with the next independent slice.
- Every claim is backed by a check that ran; numbers go into the slice's "Result".
- At a real fork that changes what Flo gets (not a technical detail), stop that slice, note the
  question at the top of this file and continue with the next independent slice.

## Slices

### [x] G0 - `pnpm verify`

One command, cheap to expensive, exit 0 or not:

1. `oxfmt --check`, `oxlint`, `vue-tsc`
2. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`
3. `cargo test` (unit and property tests)
4. `vitest run` (frontend logic, see G4)
5. Playwright E2E in **WebKit** (Tauri on Linux renders with WebKitGTK) against the frontend with
   a mocked backend (`e2e/mock/`, grown from the scratchpad prototype), plus visual baselines
6. Engine E2E with real PipeWire streams on a null sink (`scripts/e2e-engine.py`, from the
   scratchpad; 17 checks), skipped with a clear message when PipeWire is not running

Accept:

- `pnpm verify` runs all six gates and exits 0.
- Sabotage probe: breaking one rule in each gate (on a copy, restored afterwards) makes it fail.
- Playwright WebKit needs a browser download (~100 MB). If it also needs system packages, use
  Chromium for this run and note it at the top for Flo.

Result: `scripts/verify.sh` (`pnpm verify`) runs the six gates under `nice -n 19` with two jobs and
exits 0 (73 Rust tests, engine E2E 17/17). Playwright WebKit 27.2 runs headless without system
packages. Sabotage probes, each on a copy and restored: misformatted line (oxfmt), unused function
(oxlint), unused Rust fn (clippy), `MIN_CLIP_MS` 50 -> 5 (cargo test; this one first stayed green
because the test compared against the constant, now pinned to 50 ms), `padStart(1)` (vitest),
changed home heading (Playwright), copy instead of rename on stop (engine E2E): all seven fail.

### [x] G1 - Round off the editor

What people expect from a finished editor, without new big features. Apple patterns as in the
GarageBand and Logic guides and the HIG (see HANDOFF.md); everything clickable, shortcuts in the
tooltips.

1. **Many tracks:** the timeline scrolls vertically, track heads and lanes stay in line, the ruler
   stays visible at the top.
2. **Zoom without shortcuts:** visible zoom out / zoom in buttons, "Alles zeigen" (fit), "Auswahl
   zeigen" (zoom to the marked stretch or chosen clip). Ctrl+wheel keeps working.
3. **Limiter on export:** a true-peak limiter at -1 dBTP on the mix, always on, no setting, so
   matching loudness can never make the export clip. Playback uses the same chain.
4. **Select all and deselect:** Ctrl+A and a context menu entry mark the whole timeline; Escape
   and a click on empty space deselect, consistently.
5. **Editing while playing:** a cut restarts playback at the same timeline position; volume, mute
   and solo never interrupt it (check, fix where not).
6. **Empty and error states:** missing file, unreadable file, failed or cancelled export, no sound
   output: each with a clear German message from `messages.ts` and a way forward.

Accept:

- Rust tests for the limiter: a signal 6 dB too loud comes out with no sample above -1 dBTP, a
  quiet signal passes unchanged (bit-identical below the threshold).
- G5 journeys cover points 1, 2, 4 and 6 (vertical scroll with 10 tracks, the zoom buttons,
  Ctrl+A, the error messages).
- Nothing here changes how existing gestures behave.

Result:

- Timeline: own ruler strip on top, lanes scroll both ways, heads follow (also by wheel over the
  heads). Zoom buttons -/+, "Alles", "Auswahl" in the corner above the heads, plus Ctrl +/-/0;
  drawing moved to `src/timeline.ts`. Escape during a drag puts the clip back.
- Limiter (`edit/limiter.rs`): 4x oversampled true-peak detection, 5 ms look-ahead, min-hold plus
  moving average, aims at -1.2 dB so a BS.1770 meter (ebur128) never reads above -1 dBTP. Tests:
  +5 dBFS speech-like signal, tones 1-19 kHz and noise, a spike, a signal just over the ceiling,
  a track turned up +12 dB through the renderer (also after a seek): all at or below -1 dBTP; a
  -3 dBFS signal passes bit-identical; the old renderer tests stay bit-exact. Sabotage: no
  limiter in `render` and a 10 % higher threshold both fail.
- Ctrl+A and "Alles auswählen" in the context menu; Escape and a click on empty space let go. A
  fading context menu no longer swallows the next click.
- Playing: `EditModel::timeline_differs` decides restart vs. new mix, tested for every command;
  removing while playing no longer makes the playhead jump.
- Problems: unreadable names the file; no output, playback, write and cancelled export each say
  what to do (cancelled in a calm tone). Export writes a `.part` file and renames it, so an
  existing file is never damaged, and a stopped or failed export removes all its files.
- Found and fixed on the way (data loss): a missing file used to drop its track and cuts from the
  saved edit; now it waits aside, is shown with "Erneut prüfen" and returns with its cuts. Undo
  after adding a track removed the track; added tracks now stay in every undo state and track ids
  are never reused.
- Journeys (`e2e/editor.spec.ts`, WebKit): ten tracks scroll in line, zoom buttons, Ctrl+A and
  deselecting, five problem messages, the missing-file row. Sabotage: heads not following and
  no Ctrl+A each fail.

### [x] G2 - Edit model holds its promises for any sequence of edits

`proptest` over random command sequences (split, remove with and without closing the gap, move
clip, move track, trim, delete clip, undo, redo) on random tracks.

Accept, after every step of every sequence:

- clips on a track never overlap and keep their order
- every clip plays only audio that exists in its file (source range inside the file length)
- no clip is shorter than the minimum length
- undo after any command restores the model exactly; redo restores the edited one
- moving or trimming never removes audio from other clips (sum of clip lengths of the other
  clips is unchanged)

Result: `edit/model_props.rs`, 2000 random sequences of up to 40 steps on 1 to 4 tracks; times
anywhere or within 120 ms of a clip edge (where the rules have their corners). Checked after every
step: order and no overlap, source inside the file, minimum length, unique clip ids, undo and redo
against an own record, move/trim/move-track change nothing the other clips play (stronger than the
sum: every other clip keeps its exact source range). It found one real case at once: a split or
cut within 50 ms of an edge left a sliver of 1 ms. Now a split that close does nothing (like at an
edge) and a cut takes slivers along; the old cut list conversion does the same. Sabotage, each
caught: no push to the right, slivers kept, broken redo, trim past the file end, a move that
shortens the neighbour. The failing seed stays in `proptest-regressions/`.

### [x] G3 - Renderer and export at full size

- Render a 6-track edit with 200 clips (split, moved, trimmed, gaps) and compare against a
  reference built sample by sample from the source files: identical apart from the fades.
- Export the 5-minute, 6-track Craig excerpt with 20 cuts to FLAC and WAV; record the time.

Accept: reference comparison passes; export of the excerpt below 10 s on Flo's machine; peak memory
of a 3 h track export below 500 MB (`/usr/bin/time -v`).

Result:

- `edit/render_reference.rs`: six 60 s noise files, random edits (splits, removes with and
  without gap, moves, trims, track moves) until 200 clips, three seeds; the render matches the
  reference built from the decoded files **bit for bit** outside the 10 ms fades, also after a
  seek. Sabotage: reading one frame late after 2 s fails at once.
- Export via the release binary (`talkloom --export`, new headless mode), measured while the E2E
  flaky hunt ran on two workers: Craig excerpt, 6 tracks x 5 min, 20 cuts -> 4:30 of audio:
  FLAC 1.7 s, WAV 1.3 s, 53 MB peak. One 2:55 h track: 45 s, 52 MB peak. The mix of all six
  2:55 h tracks: 60 s, 53 MB peak. Memory does not grow with length.

### [x] G4 - Frontend logic tests (Vitest)

`format.ts` (durations, bytes, remaining time, language names), `names.ts` (audio files,
`transcribable`), `edit.ts` (clip lookup, selection with tracks, toggling a track), the transcribe
store's position and remaining-time maths. Property tests with `fast-check` where there are inputs.

Accept: all pass; each new rule has a sabotage probe that fails.

Result: 23 tests in `src/*.test.ts` (format, names, edit, transcribe), fast-check properties for
durations (read back to the second), bytes (MB/GB border), remaining time (never 60 Min.), file
names (Linux and Windows), audio extensions, `transcribable`, clip lookup and double track
toggles. The transcribe store runs against mocked `listen`/`invoke`, so no test-only exports.
Twelve sabotage probes (one per rule), each fails. Found on the way: `start()` kept the last
run's current file, so the first file of a new run could count as a 0 s file in the time
estimate (now reset); a bare name like `flac` without a folder counted as audio (now by the
file name's extension).

### [x] G5 - UI journeys and layout (Playwright WebKit, mocked backend)

Journeys:

- record: choose two sources, record, stop, "Transkribieren" opens the transcript view
- transcribe: no model, download, add files, rename a speaker, start, progress rings, done, new
  transcript asks first
- edit: add tracks, marquee over one track, "Entfernen" and "Durch Stille ersetzen", clip header
  drag docks then pushes, edge trim, right-click menu entries (enabled and disabled ones), undo

Layout (the bug class Flo found in the transport bar): at window widths 760, 1040 and 1600 px,
light and dark, no two visible text boxes overlap in any bar or header, and nothing is clipped.

Accept: journeys pass 20 times in a row (flaky hunt); overlap check passes; visual baselines
stored for home, record, transcribe and edit.

Result:

- `e2e/mock/backend.ts` now plays the engine (sources, recording clock, finished files), the
  model download, a transcription run, the dialogs (file pick, save, ask with own labels) and
  the editor (commands recorded, undo possible). It never copies Rust's edit rules.
- Journeys: `record.spec.ts` (two sources, "Beides", the clock runs, sources locked, saved,
  "Transkribieren" hands over the tracks without the mix), `transcribe.spec.ts` (model download,
  add, rename, run with "1 von 2", done, "Neues Transkript" asks and "Abbrechen" keeps
  everything), `edit.spec.ts` (add with a non-audio file named, marquee on one and on two tracks,
  silence vs. remove, header drag docks at exactly 10.000 s then pushes, edge trim, the clip
  menu with a disabled entry, undo/redo), plus `editor.spec.ts` from G1.
- The edit journey found a real layout bug at once: at 1040 px with a marked stretch,
  "Entfernen" lay over "Trennen" (the context group needs 370 px, it got 277). The transport bar
  now has three measured layouts: one row with tool labels, one row with icons, two rows below
  880 px (context under the controls, with a quiet hint when nothing is chosen).
- `layout.spec.ts`: ten states (home, record x3, transcribe, edit x5 incl. marked, clip,
  exporting, problem) at 760/1040/1600 px, light and dark: no two text pieces overlap and none is
  cut off by its box. Sabotage: the old transport bar fails at 760 and 1040 (the overlap and a
  cut-off problem message), as it should.
- `visual.spec.ts`: baselines of home, record, transcribe and edit in light and dark
  (`e2e/visual.spec.ts-snapshots/`).
- Flaky hunt: all journeys and baselines 20 times in a row, 460/460 passed; the layout check 5
  times, 30/30 passed.

### [x] G6 - Transcription on a full session

S1/S5 of the previous plan, still open:

- One full Craig session (about 3 h, 6 tracks) through the release build: time and peak memory.
- `scripts/check-transcript.py` asserts on any `Transkript.json`: no known hallucination lines, no
  empty turns, word times ascending inside each segment, every speaker present, segments lie on
  real speech of their speaker (energy check as used on 2026-12-01).

Accept: finishes without error, peak memory below 1.5 GB, checker passes; numbers recorded here.

Result: the full Craig session (6 tracks of 2:52-2:55 h, about 17.5 h of audio) through the
release binary (`talkloom --transcript`, the app's own path, Vulkan GPU, `nice -n 19`):
**17:03 min**, **988 MB peak** (`/usr/bin/time -v`, worker included), exit 0.
`scripts/check-transcript.py`: 1587 turns, 2647 segments, 2567/2647 (97.0 %) on speech of their
speaker, all 6 speakers, no hallucination line, no empty turn, word times in order: 0 failures.
The checker on older transcripts of the excerpt made with the dropped window packing fails
(55/80, 10/15 on speech), and on copies with an injected ZDF credit, words going back in time or
an empty turn it fails too. The transcript stays in the scratchpad (Flo's data, not committed).

### [x] G7 - Package

- `.deb` depends on PipeWire, WebKit, GTK, Vulkan and ALSA (`dpkg-deb -f`); `ldd` on the packaged
  binary finds every library.
- The release binary transcribes the 5-minute excerpt and exports an edit (no GUI needed: worker
  and export are callable headless).

Accept: checks pass; `.deb` path and size recorded here.

Result: `src-tauri/target/release/bundle/deb/Talkloom_0.1.0_amd64.deb`, 18.6 MiB (19 468 166
bytes), built with `pnpm tauri build --bundles deb` (8 min at two jobs, LTO). Depends:
`libpipewire-0.3-0t64 | libpipewire-0.3-0, libvulkan1, libasound2t64 | libasound2,
libwebkit2gtk-4.1-0, libgtk-3-0`. Every library the binary links directly (`readelf` NEEDED)
belongs to a listed package or one they pull in (cairo, soup, glib, gdk-pixbuf, dbus, JSC via
WebKit/GTK; libc, libstdc++, libgcc are essential); `ldd` on the packaged binary finds all;
`apt-get install --simulate` resolves on Ubuntu 26.04 (`libgtk-3-0` is provided by
`libgtk-3-0t64`). The packaged release binary, no window: `--transcript` on the 6-track 5-min
excerpt 30.5 s, 347 MB peak, checker 72/74 on speech and 0 failures; `--export` of the
20-cut edit 1.5 s, 53 MB, 4:30 long.

### [x] G8 - Hand-over

- README for people (install, record, transcribe, edit) and for developers (setup, `pnpm verify`,
  architecture in a few lines, the PC-friendly build settings).
- `HANDOFF.md` and `CLAUDE.md` updated: editor design decisions (clips, docking and pushing instead
  of cutting, one rule in Rust also for previews, Apple patterns from the GarageBand/Logic guides,
  timeline performance), numbers from G3 and G6, what is open.
- One independent review agent reads the stage 2 and 3 code for crash and data-loss risks; each
  real finding becomes a test and a fix.

Accept: documents match the code; review findings fixed or listed here with a reason.

Review (independent agent, read-only, stage 2 and 3, crash and data-loss risks). Every finding
checked in the code first; fixed with a test where a test can reach it:

1. Emptied tracks came back full: deleting every clip of a track, then adding a file or
   reopening, gave the track its whole file again and saved that. Fixed (`complete()` only
   fills a fresh or first-version edit, new tracks get their clip from `add_track`); unit tests
   plus a "save and reopen changes nothing" step in the property test (sabotage: fails).
2. Per-track export could replace files and then delete them on a later failure, and two tracks
   of the same name wrote one file. Fixed: `export_all` renders all files first and puts them in
   place only together; names are made unique ("… 2"). Tests for both.
3. Failed saves of the cuts were silent and an unreadable store was overwritten. Fixed: new
   message "Deine Schnitte konnten nicht gespeichert werden…" (journey covers it); the
   unreadable store is renamed to `.json.unreadable` and kept.
4. Renamed folder loses track of its work: by design, question 1 above.
5. Transcript written in place: now written whole and renamed (test: no `.part` left). Hand
   edits: question 2 above.
6. Background work not tied to its edit (a file loading, loudness or an export finishing into
   an edit opened meanwhile; a new job reviving a stopped export). Fixed: every session has an
   id that loads, loudness, export progress and results check; one cancel flag per job. Needs
   the running app to test; reasoned in the code.
7. Play button stuck on "Pause" when playback cannot start: Rust now also reports "not
   playing" on that path.
8. Waveforms drifted for rates like 22.05 kHz (about 8 s per hour) and a cache cut short by a
   kill was trusted. Fixed (each frame to its exact 10 ms; caches written whole, checked by
   length, old caches recomputed); test at 22.05 kHz with a level change at exactly 30 s
   (red before: 6014 values instead of 6000). A 0 Hz header is an error, not a panic.
9. Transcription worker: a stopped worker's buffered results could land in a project opened
   after it, and its end could clear a newly started run. Fixed: results only for the project
   the run began in, nothing read after a stop, a run only clears itself. Discarding keeps the
   project when moving to the trash fails. Losing a long file stopped at 90 % is by design
   (results are stored per finished file).
   Also fixed: WAV header size near the 4 GB limit (saturating).

## Not in this run

New editor features (Flo has ideas; candidates so far: shorten pauses, edit by text, filler words,
noise reduction, automatic sync, copy and paste of clips), diarization, LLM speaker pass, cloud API,
Windows/macOS capture, UI languages, the about dialog.
