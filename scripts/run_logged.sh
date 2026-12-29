#!/usr/bin/env bash
set -euo pipefail

if [ "$#" -lt 2 ]; then
  echo "Usage: $0 <log-file> <command> [args...]" >&2
  exit 2
fi

LOG_FILE="$1"
shift

mkdir -p "$(dirname "$LOG_FILE")"

get_cpu_model() {
  case "$(uname -s)" in
    Darwin)
      sysctl -n machdep.cpu.brand_string 2>/dev/null || echo "unknown"
      ;;
    Linux)
      awk -F: '/^model name/{gsub(/^[ \t]+/,"",$2); print $2; exit}' /proc/cpuinfo 2>/dev/null || lscpu | awk -F: '/Model name/{gsub(/^[ \t]+/,"",$2); print $2; exit}' || echo "unknown"
      ;;
    *)
      echo "unknown"
      ;;
  esac
}

get_cores() {
  case "$(uname -s)" in
    Darwin)
      sysctl -n hw.ncpu 2>/dev/null || echo "unknown"
      ;;
    Linux)
      nproc 2>/dev/null || grep -c '^processor' /proc/cpuinfo 2>/dev/null || echo "unknown"
      ;;
    *)
      echo "unknown"
      ;;
  esac
}

get_memory() {
  case "$(uname -s)" in
    Darwin)
      sysctl -n hw.memsize 2>/dev/null | awk '{printf "%s bytes (%.2f GiB)\n", $1, $1/1024/1024/1024}' || echo "unknown"
      ;;
    Linux)
      awk '/^MemTotal:/{tot=$2} /^MemAvailable:/{avail=$2} END{printf "MemTotal: %s kB (%.2f GiB), MemAvailable: %s kB (%.2f GiB)\n", tot, tot/1024/1024, avail, avail/1024/1024}' /proc/meminfo 2>/dev/null || echo "unknown"
      ;;
    *)
      echo "unknown"
      ;;
  esac
}

get_loadavg() {
  case "$(uname -s)" in
    Darwin)
      sysctl -n vm.loadavg 2>/dev/null || uptime
      ;;
    Linux)
      cat /proc/loadavg 2>/dev/null || uptime
      ;;
    *)
      uptime
      ;;
  esac
}

COMMIT="$(git rev-parse HEAD 2>/dev/null || echo "unknown")"
DIRTY="$(git status --porcelain 2>/dev/null | wc -l | tr -d ' ')"

{
  echo "=== LOG HEADER ==="
  printf "command:"
  for arg in "$@"; do
    printf " %q" "$arg"
  done
  printf "\n"
  echo "commit: ${COMMIT} (dirty_entries=${DIRTY})"
  echo "date_utc: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
  echo "date_local: $(date '+%Y-%m-%d %H:%M:%S %Z')"
  echo "os_kernel: $(uname -a)"
  echo "cpu_model: $(get_cpu_model)"
  echo "cores: $(get_cores)"
  echo "memory: $(get_memory)"
  echo "load_average_before: $(get_loadavg)"
  echo "rustc_version: $(rustc --version)"
  echo "=== OUTPUT ==="
} > "$LOG_FILE"

set +e
"$@" 2>&1 | tee -a "$LOG_FILE"
RC="${PIPESTATUS[0]}"
set -e

{
  echo "=== LOG FOOTER ==="
  echo "exit_code: ${RC}"
  echo "load_average_after: $(get_loadavg)"
} | tee -a "$LOG_FILE"

exit "$RC"
