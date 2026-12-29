#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

echo "=== k13: feature tree (default features) ==="
cargo tree --locked --manifest-path "$SCRIPT_DIR/Cargo.toml" -e features -i futures-concurrency
echo ""
echo "=== k13: run with futures-concurrency default features (debug build) ==="
cargo run --locked --manifest-path "$SCRIPT_DIR/Cargo.toml"

echo ""
echo "=== k13: feature tree (alloc only) ==="
cargo tree --locked --no-default-features --manifest-path "$SCRIPT_DIR/Cargo.toml" -e features -i futures-concurrency
echo ""
echo "=== k13: run with futures-concurrency alloc-only (debug build) ==="
cargo run --locked --no-default-features --manifest-path "$SCRIPT_DIR/Cargo.toml"
