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
  else
    awk -F: '/^model name[[:space:]]*:/ { sub(/^[[:space:]]+/, "", $2); print $2; exit }' /proc/cpuinfo 2>/dev/null \
      || lscpu 2>/dev/null | awk -F: '/Model name/ { sub(/^[[:space:]]+/, "", $2); print $2; exit }' \
      || echo "unknown"
  fi
}

get_cores() {
  if [ "$(uname -s)" = "Darwin" ]; then
    sysctl -n hw.ncpu 2>/dev/null || echo "unknown"
  else
    nproc 2>/dev/null || echo "unknown"
  fi
}

get_memory() {
  if [ "$(uname -s)" = "Darwin" ]; then
    local bytes
    bytes=$(sysctl -n hw.memsize 2>/dev/null || echo 0)
    awk -v b="$bytes" 'BEGIN { printf "%.2f GiB (%s bytes)\n", b / 1073741824.0, b }'
  else
    free -h 2>/dev/null | awk '/^Mem:/ { print "total=" $2 " used=" $3 " free=" $4 " available=" $7 }' \
      || awk '/^MemTotal:/ { print $2 " " $3 }' /proc/meminfo 2>/dev/null \
      || echo "unknown"
  fi
}

get_load_avg() {
  if [ "$(uname -s)" = "Darwin" ]; then
    sysctl -n vm.loadavg 2>/dev/null || uptime
  elif [ -r /proc/loadavg ]; then
    cat /proc/loadavg
  else
    uptime
  fi
}

GIT_COMMIT="$(git rev-parse HEAD 2>/dev/null || echo 'unknown')"
if git diff --quiet 2>/dev/null && git diff --cached --quiet 2>/dev/null; then
  GIT_DIRTY="clean"
else
  GIT_DIRTY="dirty"
fi

CMD_STR="$(printf '%q ' "$@")"

{
  echo "=== RUN HEADER ==="
  echo "command: ${CMD_STR}"
  echo "commit: ${GIT_COMMIT} (${GIT_DIRTY})"
  echo "datetime_utc: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
  echo "datetime_local: $(date '+%Y-%m-%dT%H:%M:%S%z')"
  echo "os_kernel: $(uname -a)"
  echo "cpu_model: $(get_cpu_model)"
  echo "cores: $(get_cores)"
  echo "memory: $(get_memory)"
  echo "load_average_start: $(get_load_avg)"
  echo "rustc_version: $(rustc --version 2>&1)"
  echo "=== OUTPUT ==="
} > "$LOG_FILE"

"$@" >> "$LOG_FILE" 2>&1
RC=$?

{
  echo "=== RUN FOOTER ==="
  echo "exit_code: ${RC}"
  echo "load_average_end: $(get_load_avg)"
} >> "$LOG_FILE"

exit "$RC"
