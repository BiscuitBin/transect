#!/usr/bin/env bash
# Portable raw-log runner for Linux and macOS (Apple silicon).
# Usage: scripts/run_logged.sh <log_file> <command...>
set -u

if [ "$#" -lt 2 ]; then
  echo "Usage: $0 <log_file> <command...>" >&2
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
    bytes="$(sysctl -n hw.memsize 2>/dev/null || echo 0)"
    awk -v b="$bytes" 'BEGIN { printf "%.2f GiB (%s bytes)\n", b/1073741824, b }'
  elif command -v free >/dev/null 2>&1; then
    free -h | awk '/^Mem:/ {print "total=" $2 " used=" $3 " free=" $4 " available=" $7}'
  elif [ -r /proc/meminfo ]; then
    awk '/^MemTotal:/ {print $2 " " $3}' /proc/meminfo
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

COMMIT="$(git rev-parse HEAD 2>/dev/null || echo unknown)"
DIRTY="$(git status --porcelain 2>/dev/null | wc -l | tr -d ' ')"
NOW_UTC="$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
OS_KERNEL="$(uname -a)"
CPU_MODEL="$(get_cpu_model)"
CORES="$(get_cores)"
MEMORY="$(get_memory)"
LOAD_START="$(get_loadavg)"
RUSTC_VER="$(rustc --version 2>&1 || echo unavailable)"

{
  echo "=== LOG HEADER ==="
  printf "command:"
  for arg in "$@"; do
    printf " %q" "$arg"
  done
  printf "\n"
  echo "commit: ${COMMIT} (dirty_files=${DIRTY})"
  echo "datetime_utc: ${NOW_UTC}"
  echo "os_kernel: ${OS_KERNEL}"
  echo "cpu_model: ${CPU_MODEL}"
  echo "cores: ${CORES}"
  echo "memory: ${MEMORY}"
  echo "load_avg_start: ${LOAD_START}"
  echo "rustc_version: ${RUSTC_VER}"
  echo "=== OUTPUT ==="
} > "$LOG_FILE"

set +e
"$@" >> "$LOG_FILE" 2>&1
RC=$?
set -e

LOAD_END="$(get_loadavg)"
{
  echo "=== LOG FOOTER ==="
  echo "exit_code: ${RC}"
  echo "load_avg_end: ${LOAD_END}"
} >> "$LOG_FILE"

exit "$RC"
