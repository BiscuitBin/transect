#!/usr/bin/env bash
set -euo pipefail

CARD_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$CARD_DIR/.." && pwd)"

cd "$CARD_DIR"
cargo build --release --locked
"$REPO_ROOT/scripts/run_logged.sh" - "$CARD_DIR/target/release/k16" "$@"
