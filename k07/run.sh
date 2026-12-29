#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/k07.XXXXXX")"
cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

echo "=== k07: JS Arrow IPC stream generation ==="
STREAMS_DIR="$SCRIPT_DIR/streams"
if command -v node >/dev/null 2>&1 && command -v npm >/dev/null 2>&1; then
  if [ ! -d "$SCRIPT_DIR/js/node_modules/apache-arrow" ]; then
    npm --prefix "$SCRIPT_DIR/js" ci --no-audit --no-fund
  fi
  echo "node_version: $(node --version)"
  echo "apache_arrow_version: $(node -p "require('$SCRIPT_DIR/js/node_modules/apache-arrow/package.json').version")"
  node "$SCRIPT_DIR/js/generate.mjs" "$TMP_DIR/streams"
  echo "Comparing freshly generated streams against committed k07/streams/:"
  diff -r "$SCRIPT_DIR/streams" "$TMP_DIR/streams"
  echo "Fresh streams match committed streams byte-for-byte."
  STREAMS_DIR="$TMP_DIR/streams"
else
  echo "WARNING: node/npm not found; using committed streams in $STREAMS_DIR"
fi

echo ""
echo "=== k07: Parts A & B (arrow-ipc =60.2.0 StreamDecoder alignment) ==="
cargo run --locked --manifest-path "$SCRIPT_DIR/Cargo.toml" -- "$STREAMS_DIR"

echo ""
echo "=== k07: Part C (napi =3.17.0 / napi-derive =3.8.0 unsafe_code lints) ==="
run_napi_check() {
  label="$1"
  shift
  echo "--- Part C case: $label ---"
  cargo clean --manifest-path "$SCRIPT_DIR/napi_lint/Cargo.toml" -p k07_napi_lint 2>/dev/null || true
  set +e
  cargo check --locked --manifest-path "$SCRIPT_DIR/napi_lint/Cargo.toml" "$@" 2>&1
  rc=$?
  set -e
  echo "case=$label exit_code=$rc"
}

run_napi_check "negative_control_no_lint"
run_napi_check "lint_forbid" --features lint-forbid
run_napi_check "lint_deny" --features lint-deny
run_napi_check "positive_control_forbid_deliberate_unsafe" --features lint-forbid,deliberate-unsafe
run_napi_check "positive_control_deny_deliberate_unsafe" --features lint-deny,deliberate-unsafe
