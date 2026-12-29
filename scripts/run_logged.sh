#!/bin/sh
set -eu

if [ "$#" -lt 3 ]; then
    echo "usage: $0 <log_file> -- <command> [args...]" >&2
    exit 2
fi

log_file="$1"
shift
if [ "$1" != "--" ]; then
    echo "usage: $0 <log_file> -- <command> [args...]" >&2
    exit 2
fi
shift

mkdir -p "$(dirname "$log_file")"

get_cpu_model() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n machdep.cpu.brand_string 2>/dev/null || echo "unknown"
    elif [ -r /proc/cpuinfo ]; then
        awk -F': ' '/^model name/ { print $2; exit }' /proc/cpuinfo
    else
        echo "unknown"
    fi
}

get_cpu_cores() {
    if [ "$(uname -s)" = "Darwin" ]; then
        sysctl -n hw.ncpu 2>/dev/null || echo "unknown"
    elif command -v nproc >/dev/null 2>&1; then
        nproc
    elif [ -r /proc/cpuinfo ]; then
        grep -c '^processor' /proc/cpuinfo
    else
        echo "unknown"
    fi
}

get_memory() {
    if [ "$(uname -s)" = "Darwin" ]; then
        bytes="$(sysctl -n hw.memsize 2>/dev/null || echo 0)"
        awk -v b="$bytes" 'BEGIN { printf "%.2f GiB (%s bytes)\n", b / (1024*1024*1024), b }'
    elif [ -r /proc/meminfo ]; then
        awk '/^MemTotal:/ { printf "%.2f GiB (%s kB)\n", $2 / (1024*1024), $2; exit }' /proc/meminfo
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

get_commit() {
    sha="$(git rev-parse HEAD 2>/dev/null || echo unknown)"
    dirty=""
    if [ -n "$(git status --porcelain 2>/dev/null || true)" ]; then
        dirty=" (dirty)"
    fi
    printf '%s%s' "$sha" "$dirty"
}

{
    printf 'command:'
    for arg in "$@"; do
        printf ' %s' "$arg"
    done
    printf '\n'
    printf 'commit: %s\n' "$(get_commit)"
    printf 'datetime_utc: %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
    printf 'datetime_local: %s\n' "$(date '+%Y-%m-%d %H:%M:%S %Z')"
    printf 'os_kernel: %s\n' "$(uname -a)"
    printf 'cpu_model: %s\n' "$(get_cpu_model)"
    printf 'cpu_cores: %s\n' "$(get_cpu_cores)"
    printf 'memory: %s\n' "$(get_memory)"
    printf 'load_average_start: %s\n' "$(get_loadavg)"
    printf 'rustc_version: %s\n' "$(rustc --version 2>&1 || echo unknown)"
    printf '=== OUTPUT START ===\n'
} >"$log_file"

rc=0
"$@" >>"$log_file" 2>&1 || rc=$?

{
    printf '=== OUTPUT END ===\n'
    printf 'exit_code: %s\n' "$rc"
    printf 'load_average_end: %s\n' "$(get_loadavg)"
    printf 'datetime_end_utc: %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
} >>"$log_file"

exit "$rc"
