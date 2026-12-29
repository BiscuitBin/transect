#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 2 ]; then
    echo "Usage: $0 <log_file> <command> [args...]" >&2
    exit 2
fi

LOG_FILE="$1"
shift

mkdir -p "$(dirname "$LOG_FILE")"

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

GIT_COMMIT="$(git rev-parse HEAD 2>/dev/null || echo 'no-git')"
GIT_DIRTY="$(git status --short 2>/dev/null | wc -l | tr -d ' ')"

{
    echo "=== RUN HEADER ==="
    printf "command:"
    for arg in "$@"; do
        printf " %q" "$arg"
    done
    printf "\n"
    echo "commit: ${GIT_COMMIT} (dirty_paths=${GIT_DIRTY})"
    echo "date_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    echo "date_local: $(date)"
    echo "os_kernel: $(uname -a)"
    echo "cpu_model: $(get_cpu_model)"
    echo "cores: $(get_cores)"
    echo "memory: $(get_memory)"
    echo "load_average_start: $(get_loadavg)"
    echo "rustc_version: $(rustc --version)"
    echo "cargo_version: $(cargo --version)"
    echo "=== OUTPUT ==="
} > "$LOG_FILE"

set +e
"$@" 2>&1 | tee -a "$LOG_FILE"
RC=${PIPESTATUS[0]}
set -e

{
    echo "=== RUN FOOTER ==="
    echo "exit_code: ${RC}"
    echo "end_date_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    echo "load_average_end: $(get_loadavg)"
} | tee -a "$LOG_FILE"

exit "$RC"
