#!/bin/sh
set -eu

repo_root="$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$repo_root"

echo "=== k05 Mac/Linux self-contained runner ==="
uname -a
rustc --version
if [ "$(uname -s)" = "Darwin" ]; then
    sysctl -n machdep.cpu.brand_string hw.ncpu hw.memsize vm.loadavg 2>/dev/null || true
    df -h "${TMPDIR:-/tmp}" 2>/dev/null || true
else
    cat /proc/loadavg 2>/dev/null || true
    df -Th "${TMPDIR:-/tmp}" 2>/dev/null || true
fi

cargo build --release --manifest-path k05/Cargo.toml --locked

bin="$repo_root/k05/target/release/k05"
"$bin" all

echo "=== k05 done ==="
if [ "$(uname -s)" = "Darwin" ]; then
    sysctl -n vm.loadavg 2>/dev/null || true
else
    cat /proc/loadavg 2>/dev/null || true
fi
