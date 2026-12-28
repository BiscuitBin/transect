#!/usr/bin/env bash
set -euo pipefail

# Portable raw-log wrapper (Linux & macOS Apple silicon) per RULES.md Rule 6.
# Usage: ./k01/log_run.sh <log_file_or_dash> <command> [args...]

if [ "$#" -lt 2 ]; then
  echo "Usage: $0 <log_file_or_dash> <command> [args...]" >&2
  exit 2
fi

LOG_TARGET="$1"
shift

get_os_kernel() {
  uname -a
}

get_cpu_model() {
  case "$(uname -s)" in
    Darwin)
      sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m
      ;;
    Linux)
      if [ -r /proc/cpuinfo ]; then
        model="$(awk -F: '/model name/ {gsub(/^[ \t]+/, "", $2); print $2; exit}' /proc/cpuinfo)"
        if [ -n "$model" ]; then
          printf '%s\n' "$model"
          return
        fi
      fi
      lscpu 2>/dev/null | awk -F: '/Model name/ {gsub(/^[ \t]+/, "", $2); print $2; exit}' || uname -m
      ;;
    *)
      uname -m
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
      bytes="$(sysctl -n hw.memsize 2>/dev/null || echo 0)"
      awk -v b="$bytes" 'BEGIN { printf "%.2f GiB (%s bytes)\n", b/1073741824, b }'
      ;;
    Linux)
      if [ -r /proc/meminfo ]; then
        awk '/^MemTotal:/ { printf "%.2f GiB (%s %s)\n", $2/1048576, $2, $3 }' /proc/meminfo
      else
        free -h 2>/dev/null | awk 'NR==2 {print $2}' || echo "unknown"
      fi
      ;;
    *)
      echo "unknown"
      ;;
  esac
}

get_load_avg() {
  case "$(uname -s)" in
    Darwin)
      sysctl -n vm.loadavg 2>/dev/null || uptime
      ;;
    Linux)
      if [ -r /proc/loadavg ]; then
        cat /proc/loadavg
      else
        uptime
      fi
      ;;
    *)
      uptime
      ;;
  esac
}

get_commit() {
  if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    sha="$(git rev-parse HEAD 2>/dev/null || echo unknown)"
    dirty=""
    if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
      dirty=" (dirty)"
    fi
    printf '%s%s\n' "$sha" "$dirty"
  else
    echo "not-a-git-repo"
  fi
}

run_wrapped() {
  echo "=== LOG HEADER ==="
  printf 'command:'
  for arg in "$@"; do
    printf ' %q' "$arg"
  done
  printf '\n'
  echo "commit: $(get_commit)"
  echo "date_utc: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
  echo "date_local: $(date)"
  echo "os_kernel: $(get_os_kernel)"
  echo "cpu_model: $(get_cpu_model)"
  echo "cpu_cores: $(get_cores)"
  echo "memory: $(get_memory)"
  echo "load_average_start: $(get_load_avg)"
  echo "rustc_version: $(rustc --version 2>&1 || echo unavailable)"
  echo "=== OUTPUT ==="

  set +e
  "$@" 2>&1
  rc=$?
  set -e

  echo "=== LOG FOOTER ==="
  echo "exit_code: $rc"
  echo "load_average_end: $(get_load_avg)"
  echo "date_utc_end: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
  return "$rc"
}

if [ "$LOG_TARGET" = "-" ]; then
  run_wrapped "$@"
else
  mkdir -p "$(dirname "$LOG_TARGET")"
  run_wrapped "$@" | tee "$LOG_TARGET"
fi
