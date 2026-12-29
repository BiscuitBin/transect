#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

print_sysinfo() {
  echo "=== RUN HEADER (k05) ==="
  echo "date_utc: $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
  echo "os_kernel: $(uname -a)"
  case "$(uname -s)" in
    Darwin)
      echo "cpu_model: $(sysctl -n machdep.cpu.brand_string 2>/dev/null || echo unknown)"
      echo "cores: $(sysctl -n hw.ncpu 2>/dev/null || echo unknown)"
      echo "memory: $(sysctl -n hw.memsize 2>/dev/null | awk '{printf "%s bytes (%.2f GiB)", $1, $1/1024/1024/1024}' || echo unknown)"
      echo "load_average_before: $(sysctl -n vm.loadavg 2>/dev/null || uptime)"
      ;;
    Linux)
      echo "cpu_model: $(awk -F: '/^model name/{gsub(/^[ \t]+/,"",$2); print $2; exit}' /proc/cpuinfo 2>/dev/null || echo unknown)"
      echo "cores: $(nproc 2>/dev/null || echo unknown)"
      echo "memory: $(awk '/^MemTotal:/{printf "%s kB (%.2f GiB)", $2, $2/1024/1024}' /proc/meminfo 2>/dev/null || echo unknown)"
      echo "load_average_before: $(cat /proc/loadavg 2>/dev/null || uptime)"
      ;;
  esac
  echo "rustc_version: $(rustc --version)"
}

cargo build --release --locked
print_sysinfo
set +e
./target/release/k05 "$@"
RC=$?
set -e
echo "=== RUN FOOTER (k05) ==="
echo "exit_code: ${RC}"
case "$(uname -s)" in
  Darwin) echo "load_average_after: $(sysctl -n vm.loadavg 2>/dev/null || uptime)" ;;
  Linux) echo "load_average_after: $(cat /proc/loadavg 2>/dev/null || uptime)" ;;
esac
exit "$RC"
