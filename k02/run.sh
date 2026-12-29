#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"

echo "=== k02 Mac/Portable Runner ==="
echo "date_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
echo "os_kernel: $(uname -a)"
echo "rustc_version: $(rustc --version)"

cargo build --manifest-path "$DIR/Cargo.toml" --locked
"$DIR/target/debug/k02" --all
