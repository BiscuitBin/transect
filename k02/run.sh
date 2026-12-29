#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cargo build --manifest-path "$SCRIPT_DIR/Cargo.toml" --locked
exec "$SCRIPT_DIR/target/debug/k02"
