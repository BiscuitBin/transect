#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
echo "=== k12: tokio =1.54.2 JoinSet (multi_thread, 2 workers, debug build) ==="
cargo run --locked --manifest-path "$SCRIPT_DIR/Cargo.toml"
