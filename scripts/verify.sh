#!/usr/bin/env bash
# One yes/no for the whole project, cheap gates first. Gentle on the machine: nice and two jobs.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=2 CMAKE_BUILD_PARALLEL_LEVEL=2
# Windows (Git Bash) has no nice; there the gates simply run at normal priority.
if command -v nice >/dev/null; then run() { nice -n 19 "$@"; }; else run() { "$@"; }; fi
gate() { printf '\n\033[1m== %s\033[0m\n' "$1"; }

gate "1/6 frontend: format, lint, types"
run pnpm exec oxfmt --check
run pnpm exec oxlint --deny-warnings
run pnpm exec vue-tsc --noEmit

gate "2/6 rust: format, clippy"
(cd src-tauri && run cargo fmt --check && run cargo clippy --all-targets -- -D warnings)

gate "3/6 rust: tests"
(cd src-tauri && run cargo test)

gate "4/6 frontend: unit tests"
run pnpm exec vitest run

gate "5/6 ui journeys (WebKit, mocked backend)"
run pnpm exec playwright test

gate "6/6 engine with real PipeWire streams"
if [ "$(uname -s)" = "Linux" ]; then
  (cd src-tauri && run cargo build --bin talkloom)
  run python3 scripts/e2e-engine.py
else
  echo "engine e2e: SKIPPED, recording is checked on Linux only so far"
fi

printf '\n\033[1;32mverify: all gates passed\033[0m\n'
