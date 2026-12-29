#!/bin/sh
set -eu

repo_root="$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$repo_root"

echo "=== k06 Mac/Linux self-contained runner ==="
uname -a
rustc --version
if [ "$(uname -s)" = "Darwin" ]; then
    sysctl -n machdep.cpu.brand_string hw.ncpu hw.memsize vm.loadavg kern.ipc.maxsockbuf net.local.stream.sendspace net.local.stream.recvspace 2>/dev/null || true
else
    cat /proc/loadavg 2>/dev/null || true
fi

cargo build --release --manifest-path k06/Cargo.toml --locked

bin="$repo_root/k06/target/release/k06"
shm_fill="mmap"
if [ "$(uname -s)" = "Linux" ]; then
    shm_fill="write"
fi
"$bin" controls --runs 2
"$bin" suite --part all --runs 6 --shm-fill "$shm_fill"
"$bin" diag-ceiling

echo "=== k06 done ==="
if [ "$(uname -s)" = "Darwin" ]; then
    sysctl -n vm.loadavg 2>/dev/null || true
else
    cat /proc/loadavg 2>/dev/null || true
fi
