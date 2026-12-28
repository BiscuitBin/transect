#!/usr/bin/env bash
set -euo pipefail

# Runs the complete k01 experiment suite (controls, Part A x5, Part B x3, Part C x3, Diagnostics D2 & D3).
# Default (for macOS coordinator run): prints all wrapped logs to stdout, leaves no stray files.
# Optional: ./k01/run.sh --log-dir logs/k01 saves each run to its own file under logs/k01/.

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
LOG_WRAPPER="$SCRIPT_DIR/log_run.sh"
LOG_DIR=""

if [ "$#" -ge 2 ] && [ "$1" = "--log-dir" ]; then
  LOG_DIR="$2"
  shift 2
fi

if [ "$#" -ne 0 ]; then
  echo "Usage: $0 [--log-dir <dir>]" >&2
  exit 2
fi

# Build in dev (debug) profile using pinned Cargo.lock.
cargo build --manifest-path "$SCRIPT_DIR/Cargo.toml" --locked

BIN="$SCRIPT_DIR/target/debug/k01"

run_one() {
  name="$1"
  shift
  if [ -n "$LOG_DIR" ]; then
    "$LOG_WRAPPER" "$LOG_DIR/${name}.log" "$BIN" "$@"
  else
    "$LOG_WRAPPER" - "$BIN" "$@"
  fi
}

run_one "01_controls" controls

for r in 1 2 3 4 5; do
  run_one "02_part_a_run${r}" part-a --run "$r" --trials 2000 --window-ms 35 --extended-count 3 --extended-ms 2000
done

for r in 1 2 3; do
  run_one "03_part_b_run${r}" part-b --run "$r" --trials 200 --window-ms 40 --extended-count 3 --extended-ms 5000
done

for r in 1 2 3; do
  run_one "04_part_c_run${r}" part-c --run "$r" --trials 200 --timeout-ms 40 --outer-window-ms 500
done

run_one "05_diag_d2" diag-d2 --trials 100 --window-ms 200
run_one "06_diag_d3" diag-d3 --run 1 --trials 300 --window-ms 35 --extended-count 3 --extended-ms 2000
run_one "07_diag_d4_reverse" diag-d4-reverse --trials 200 --timeout-ms 40 --outer-window-ms 500
