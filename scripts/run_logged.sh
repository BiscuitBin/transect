#!/usr/bin/env bash
set -uo pipefail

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
  elif command -v lscpu >/dev/null 2>&1; then
    lscpu | awk -F: '/Model name/ {gsub(/^[ \t]+/, "", $2); print $2; exit}'
  elif [ -r /proc/cpuinfo ]; then
    awk -F: '/model name/ {gsub(/^[ \t]+/, "", $2); print $2; exit}' /proc/cpuinfo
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
    bytes=$(sysctl -n hw.memsize 2>/dev/null || echo 0)
    awk -v b="$bytes" 'BEGIN { printf "%.2f GiB (%s bytes)\n", b/1073741824, b }'
  elif [ -r /proc/meminfo ]; then
    awk '/^MemTotal:/ { printf "%.2f GiB (%s %s)\n", $2/1048576, $2, $3 }' /proc/meminfo
  else
    echo "unknown"
  fi
}

get_loadavg() {
  if [ -r /proc/loadavg ]; then
    cat /proc/loadavg
  elif [ "$(uname -s)" = "Darwin" ]; then
    sysctl -n vm.loadavg 2>/dev/null || uptime
  else
    uptime
  fi
}

get_os_detail() {
  if [ "$(uname -s)" = "Darwin" ]; then
    sw_vers 2>/dev/null | tr '\n' '; ' || true
  elif [ -r /etc/os-release ]; then
    awk -F= '/^PRETTY_NAME=/ { gsub(/"/, "", $2); print $2 }' /etc/os-release
  fi
}

CMD_STR=$(printf '%q ' "$@")
COMMIT=$(git rev-parse HEAD 2>/dev/null || echo "unknown")
DIRTY=$(git status --porcelain 2>/dev/null | wc -l | tr -d ' ')
RUSTC_VER=$(rustc --version 2>/dev/null || echo "unavailable")

{
  echo "=== LOG HEADER ==="
  echo "command: ${CMD_STR}"
  echo "commit: ${COMMIT} (dirty_files=${DIRTY})"
  echo "date_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
  echo "date_local: $(date)"
  echo "os_kernel: $(uname -a)"
  echo "os_detail: $(get_os_detail)"
  echo "cpu_model: $(get_cpu_model)"
  echo "cpu_cores: $(get_cores)"
  echo "memory: $(get_memory)"
  echo "load_average_before: $(get_loadavg)"
  echo "rustc_version: ${RUSTC_VER}"
  echo "=== OUTPUT BEGIN ==="
} > "$LOG_FILE"

set +e
"$@" >> "$LOG_FILE" 2>&1
EXIT_CODE=$?
set -e

{
  echo "=== OUTPUT END ==="
  echo "exit_code: ${EXIT_CODE}"
  echo "load_average_after: $(get_loadavg)"
  echo "finished_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
  echo "=== LOG FOOTER ==="
} >> "$LOG_FILE"

exit "$EXIT_CODE"
