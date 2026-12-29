#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

get_cpu_model() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n machdep.cpu.brand_string 2>/dev/null || echo "unknown"
    elif [ -r /proc/cpuinfo ]; then
        grep -m1 -E '^(model name|Hardware|Processor)' /proc/cpuinfo | cut -d: -f2- | sed 's/^[[:space:]]*//' || echo "unknown"
    else
        echo "unknown"
    fi
}

get_cores() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n hw.ncpu 2>/dev/null || echo "unknown"
    elif command -v nproc >/dev/null 2>&1; then
        nproc
    else
        echo "unknown"
    fi
}

get_memory() {
    if [ "$(uname -s)" = "Darwin" ]; then
        local bytes
        bytes="$(sysctl -n hw.memsize 2>/dev/null || echo 0)"
        awk -v b="$bytes" 'BEGIN { printf "%.2f GiB (%s bytes)\n", b / (1024*1024*1024), b }'
    elif command -v free >/dev/null 2>&1; then
        free -h | awk 'NR==2 { printf "total=%s used=%s free=%s available=%s\n", $2, $3, $4, $7 }'
    else
        echo "unknown"
    fi
}

get_loadavg() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n vm.loadavg 2>/dev/null || uptime
    elif [ -r /proc/loadavg ]; then
        cat /proc/loadavg
    else
        uptime
    fi
}

cargo build --manifest-path "$SCRIPT_DIR/Cargo.toml" --locked

echo "=== K08 MAC/PORTABLE RUN HEADER ==="
echo "date_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
echo "os_kernel: $(uname -a)"
echo "cpu_model: $(get_cpu_model)"
echo "cores: $(get_cores)"
echo "memory: $(get_memory)"
echo "load_average_start: $(get_loadavg)"
echo "rustc_version: $(rustc --version)"
echo "=== OUTPUT ==="

set +e
"$SCRIPT_DIR/target/debug/k08" all
RC=$?
set -e

echo "=== K08 RUN FOOTER ==="
echo "exit_code: ${RC}"
echo "end_date_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
echo "load_average_end: $(get_loadavg)"
exit "$RC"
