#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

VENV_DIR="$(mktemp -d "${TMPDIR:-/tmp}/k10_venv.XXXXXX")"
cleanup() {
  rm -rf "$VENV_DIR"
}
trap cleanup EXIT

find_python() {
  for cand in python3.12 python3.13 python3; do
    if command -v "$cand" >/dev/null 2>&1; then
      if "$cand" -c 'import sys; raise SystemExit(0 if (3, 12) <= sys.version_info[:2] <= (3, 13) and (sys._is_gil_enabled() if hasattr(sys, "_is_gil_enabled") else True) else 1)' 2>/dev/null; then
        command -v "$cand"
        return 0
      fi
    fi
  done
  return 1
}

if command -v uv >/dev/null 2>&1; then
  if PY_BIN="$(find_python)"; then
    uv venv "$VENV_DIR" --python "$PY_BIN"
  else
    uv venv "$VENV_DIR" --python 3.12
  fi
  uv pip install --python "$VENV_DIR/bin/python" "pyarrow==26.0.1" "polars==2.2.0" "maturin>=1.7,<2.0"
else
  PY_BIN="$(find_python)" || { echo "Need CPython 3.12 or 3.13 with GIL" >&2; exit 1; }
  "$PY_BIN" -m venv "$VENV_DIR"
  "$VENV_DIR/bin/pip" install --quiet "pyarrow==26.0.1" "polars==2.2.0" "maturin>=1.7,<2.0"
fi

export VIRTUAL_ENV="$VENV_DIR"
export PATH="$VENV_DIR/bin:$PATH"

(cd "$SCRIPT_DIR" && "$VENV_DIR/bin/maturin" develop --release)
"$VENV_DIR/bin/python" "$SCRIPT_DIR/experiment.py"
