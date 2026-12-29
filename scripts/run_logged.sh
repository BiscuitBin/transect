#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 2 ]; then
  echo "Usage: $0 <log_file|-> <command> [args...]" >&2
  exit 2
fi

LOG_FILE="$1"
shift

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"

get_cpu_model() {
  if [ -r /proc/cpuinfo ]; then
    awk -F: '/^model name/{gsub(/^[ \t]+/, "", $2); print $2; exit}' /proc/cpuinfo
  elif command -v sysctl >/dev/null 2>&1; then
    sysctl -n machdep.cpu.brand_string 2>/dev/null || sysctl -n hw.model 2>/dev/null || echo "unknown"
  else
    echo "unknown"
  fi
}

get_cores() {
  if command -v nproc >/dev/null 2>&1; then
    nproc
  elif command -v sysctl >/dev/null 2>&1; then
    sysctl -n hw.ncpu 2>/dev/null || echo "unknown"
  else
    echo "unknown"
  fi
}

get_memory() {
  if [ -r /proc/meminfo ]; then
    awk '/^MemTotal:/{print $2 " " $3}' /proc/meminfo
  elif command -v sysctl >/dev/null 2>&1; then
    bytes="$(sysctl -n hw.memsize 2>/dev/null || echo 0)"
    echo "${bytes} bytes"
  else
    echo "unknown"
  fi
}

get_loadavg() {
  if [ -r /proc/loadavg ]; then
    cat /proc/loadavg
  elif command -v sysctl >/dev/null 2>&1; then
    sysctl -n vm.loadavg 2>/dev/null || uptime
  else
    uptime
  fi
}

emit_header() {
  echo "=== RUN HEADER ==="
  printf 'command:'
  for arg in "$@"; do
    printf ' %q' "$arg"
  done
  printf '\n'
  echo "commit: $(git -C "$REPO_ROOT" rev-parse HEAD 2>/dev/null || echo unknown)"
  echo "date_utc: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
  echo "date_local: $(date)"
  echo "os_kernel: $(uname -a)"
  echo "cpu_model: $(get_cpu_model)"
  echo "cores: $(get_cores)"
  echo "memory: $(get_memory)"
  echo "load_average_start: $(get_loadavg)"
  echo "rustc_version: $(cd "$REPO_ROOT" && rustc --version)"
  echo "=== OUTPUT ==="
}

emit_footer() {
  local rc="$1"
  echo "=== RUN FOOTER ==="
  echo "exit_code: ${rc}"
  echo "load_average_end: $(get_loadavg)"
  echo "date_utc_end: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
}

run_inner() {
  emit_header "$@"
  local rc=0
  set +e
  "$@" 2>&1
  rc=$?
  set -e
  emit_footer "$rc"
  return "$rc"
}

if [ "$LOG_FILE" = "-" ]; then
  run_inner "$@"
else
  mkdir -p "$(dirname "$LOG_FILE")"
  set +e
  run_inner "$@" > "$LOG_FILE"
  rc=$?
  set -e
  exit "$rc"
fi
