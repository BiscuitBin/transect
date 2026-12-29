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
    case "$(uname -s)" in
        Linux)
            awk -F: '/model name/{gsub(/^[ \t]+/, "", $2); print $2; exit}' /proc/cpuinfo 2>/dev/null || echo "unknown"
            ;;
        Darwin)
            sysctl -n machdep.cpu.brand_string 2>/dev/null || echo "unknown"
            ;;
        *)
            echo "unknown"
            ;;
    esac
}

get_cores() {
    case "$(uname -s)" in
        Linux)
            nproc 2>/dev/null || echo "unknown"
            ;;
        Darwin)
            sysctl -n hw.ncpu 2>/dev/null || echo "unknown"
            ;;
        *)
            echo "unknown"
            ;;
    esac
}

get_memory() {
    case "$(uname -s)" in
        Linux)
            awk '/MemTotal|MemAvailable/{printf "%s %s %s; ", $1, $2, $3}' /proc/meminfo 2>/dev/null || free -h 2>/dev/null | tr '\n' ';'
            ;;
        Darwin)
            bytes="$(sysctl -n hw.memsize 2>/dev/null || echo 0)"
            awk -v b="$bytes" 'BEGIN { printf "%.2f GiB (%s bytes)", b / 1073741824.0, b }'
            ;;
        *)
            echo "unknown"
            ;;
    esac
}

get_loadavg() {
    case "$(uname -s)" in
        Linux)
            cat /proc/loadavg 2>/dev/null || uptime
            ;;
        Darwin)
            sysctl -n vm.loadavg 2>/dev/null || uptime
            ;;
        *)
            uptime
            ;;
    esac
}

COMMIT="$(git rev-parse HEAD 2>/dev/null || echo unknown)"
DATETIME_UTC="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
DATETIME_LOCAL="$(date +"%Y-%m-%d %H:%M:%S %Z")"
OS_KERNEL="$(uname -a)"
CPU_MODEL="$(get_cpu_model)"
CORES="$(get_cores)"
MEMORY="$(get_memory)"
LOAD_START="$(get_loadavg)"
RUSTC_VER="$(rustc --version 2>/dev/null || echo unknown)"

{
    echo "command: $*"
    echo "commit: $COMMIT"
    echo "datetime_utc: $DATETIME_UTC"
    echo "datetime_local: $DATETIME_LOCAL"
    echo "os_kernel: $OS_KERNEL"
    echo "cpu_model: $CPU_MODEL"
    echo "cores: $CORES"
    echo "memory: $MEMORY"
    echo "load_average_start: $LOAD_START"
    echo "rustc_version: $RUSTC_VER"
    echo "--- BEGIN OUTPUT ---"
} | tee "$LOG_FILE"

set +e
"$@" 2>&1 | tee -a "$LOG_FILE"
RC=${PIPESTATUS[0]}
set -e

LOAD_END="$(get_loadavg)"
DATETIME_UTC_END="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"

{
    echo "--- END OUTPUT ---"
    echo "exit_code: $RC"
    echo "load_average_end: $LOAD_END"
    echo "datetime_utc_end: $DATETIME_UTC_END"
} | tee -a "$LOG_FILE"

exit "$RC"
