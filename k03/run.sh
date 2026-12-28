#!/usr/bin/env bash
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

PROFILE="mac"
LOG_FILE=""
SKIP_BUILD=0
JOBS=""
ORIG_CMD="$0"
if [ "$#" -gt 0 ]; then
    ORIG_CMD="$0 $*"
fi

while [ "$#" -gt 0 ]; do
    case "$1" in
        --profile)
            shift
            PROFILE="${1:-}"
            ;;
        --log)
            shift
            LOG_FILE="${1:-}"
            ;;
        --skip-build)
            SKIP_BUILD=1
            ;;
        --jobs)
            shift
            JOBS="${1:-}"
            ;;
        *)
            echo "Unknown argument: $1" >&2
            exit 2
            ;;
    esac
    shift
done

get_cpu_model() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m
    else
        awk -F: '/model name/{sub(/^[ \t]+/,"",$2); print $2; exit}' /proc/cpuinfo 2>/dev/null || uname -m
    fi
}

get_cores() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n hw.ncpu 2>/dev/null || getconf _NPROCESSORS_ONLN
    else
        nproc 2>/dev/null || getconf _NPROCESSORS_ONLN
    fi
}

get_memory() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n hw.memsize 2>/dev/null | awk '{printf "%.2f GiB (%s bytes)\n", $1/1024/1024/1024, $1}'
    else
        awk '/MemTotal/{printf "%.2f GiB (%s %s)\n", $2/1024/1024, $2, $3}' /proc/meminfo 2>/dev/null || echo "unknown"
    fi
}

get_loadavg() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n vm.loadavg 2>/dev/null || uptime
    else
        cat /proc/loadavg 2>/dev/null || uptime
    fi
}

run_all() {
    local commit_sha dirty_count rc=0
    commit_sha="$(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null || echo "unknown")"
    dirty_count="$(git -C "$REPO_ROOT" status --porcelain 2>/dev/null | wc -l | tr -d ' ')"

    echo "=== RUN HEADER ==="
    echo "command: $ORIG_CMD"
    echo "commit: $commit_sha (dirty_paths=$dirty_count)"
    echo "date_utc: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
    echo "date_local: $(date)"
    echo "os_kernel: $(uname -a)"
    if command -v sw_vers >/dev/null 2>&1; then
        echo "macos_version: $(sw_vers -productName) $(sw_vers -productVersion) ($(sw_vers -buildVersion))"
    fi
    echo "cpu_model: $(get_cpu_model)"
    echo "cores: $(get_cores)"
    echo "memory: $(get_memory)"
    echo "load_average_start: $(get_loadavg)"
    echo "rustc_version: $(cd "$REPO_ROOT" && rustc --version)"
    echo "cargo_version: $(cd "$REPO_ROOT" && cargo --version)"
    echo "=================="

    if [ "$SKIP_BUILD" -eq 0 ]; then
        echo "=== BUILD ==="
        if [ -n "$JOBS" ]; then
            (cd "$REPO_ROOT" && cargo build --release --locked -j "$JOBS" --manifest-path "$SCRIPT_DIR/Cargo.toml")
        else
            (cd "$REPO_ROOT" && cargo build --release --locked --manifest-path "$SCRIPT_DIR/Cargo.toml")
        fi
        rc=$?
        if [ "$rc" -ne 0 ]; then
            echo "=== RUN FOOTER ==="
            echo "exit_code: $rc"
            echo "date_utc_end: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
            echo "load_average_end: $(get_loadavg)"
            return "$rc"
        fi
        echo "load_average_post_build: $(get_loadavg)"
    fi

    echo "=== RUN ==="
    "$SCRIPT_DIR/target/release/k03" --profile "$PROFILE"
    rc=$?

    echo "=== RUN FOOTER ==="
    echo "exit_code: $rc"
    echo "date_utc_end: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
    echo "load_average_end: $(get_loadavg)"
    return "$rc"
}

if [ -n "$LOG_FILE" ]; then
    mkdir -p "$(dirname "$LOG_FILE")"
    run_all 2>&1 | tee "$LOG_FILE"
    exit "${PIPESTATUS[0]}"
else
    run_all 2>&1
    exit $?
fi
