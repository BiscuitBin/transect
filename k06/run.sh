#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
"$SCRIPT_DIR/target/release/k06" --runs 5
