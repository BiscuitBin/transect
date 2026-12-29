#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
TMP_BASE="${TMPDIR:-/tmp}"
TMP_BASE="${TMP_BASE%/}"
TMPDIR_K07="$(mktemp -d "${TMP_BASE}/k07-run.XXXXXX")"
trap 'rm -rf "$TMPDIR_K07"' EXIT

echo "=== k07 Mac/Portable Runner ==="
echo "date_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
echo "os_kernel: $(uname -a)"
echo "rustc_version: $(rustc --version)"
echo "node_version: $(node --version)"

mkdir -p "$TMPDIR_K07/js" "$TMPDIR_K07/streams" "$TMPDIR_K07/npm-cache"
cp "$DIR/js/package.json" "$DIR/js/package-lock.json" "$DIR/js/generate.mjs" "$TMPDIR_K07/js/"
if [ -d "$DIR/js/node_modules" ]; then
  cp -R "$DIR/js/node_modules" "$TMPDIR_K07/js/node_modules"
else
  npm --prefix "$TMPDIR_K07/js" --cache "$TMPDIR_K07/npm-cache" ci --no-audit --no-fund
fi

node "$TMPDIR_K07/js/generate.mjs" "$TMPDIR_K07/streams"
echo "=== Verifying regenerated streams match committed k07/fixtures/sha256sums.txt ==="
diff -u "$DIR/fixtures/sha256sums.txt" "$TMPDIR_K07/streams/sha256sums.txt"
echo "SHA-256 verification: EXACT MATCH (28/28 streams)"

cargo build --manifest-path "$DIR/Cargo.toml" --locked
"$DIR/target/debug/k07" "$TMPDIR_K07/streams"

"$DIR/run_part_c.sh"
