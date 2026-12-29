#!/usr/bin/env bash
set -uo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"

run_check() {
  local label="$1"
  local manifest="$2"
  local pkg="$3"
  shift 3

  echo "------------------------------------------------------------"
  echo "CASE: ${label}"
  echo "CMD: cargo $* --manifest-path ${manifest} --locked --color=never"

  cargo clean -p "${pkg}" --manifest-path "${manifest}" >/dev/null 2>&1 || true

  local out
  local rc
  set +e
  out=$(cargo "$@" --manifest-path "${manifest}" --locked --color=never 2>&1)
  rc=$?
  set -e

  echo "${out}"
  local err_lines
  err_lines=$(printf '%s\n' "${out}" | grep -cE '^error(\[E[0-9]+\])?:' || true)
  local summary_line
  summary_line=$(printf '%s\n' "${out}" | grep -E 'could not compile|aborting due to' | tail -n 1 || true)
  echo "RESULT ${label}: exit_code=${rc} compiles=$([ "${rc}" -eq 0 ] && echo true || echo false) error_header_count=${err_lines} summary=\"${summary_line}\""
}

run_rustc_flag() {
  local label="$1"
  local manifest="$2"
  local pkg="$3"
  local flag="$4"

  echo "------------------------------------------------------------"
  echo "CASE: ${label}"
  echo "CMD: cargo rustc --manifest-path ${manifest} --locked --color=never --lib -- ${flag} unsafe-code"

  cargo clean -p "${pkg}" --manifest-path "${manifest}" >/dev/null 2>&1 || true

  local out
  local rc
  set +e
  out=$(cargo rustc --manifest-path "${manifest}" --locked --color=never --lib -- "${flag}" unsafe-code 2>&1)
  rc=$?
  set -e

  echo "${out}"
  local err_lines
  err_lines=$(printf '%s\n' "${out}" | grep -cE '^error(\[E[0-9]+\])?:' || true)
  local summary_line
  summary_line=$(printf '%s\n' "${out}" | grep -E 'could not compile|aborting due to' | tail -n 1 || true)
  echo "RESULT ${label}: exit_code=${rc} compiles=$([ "${rc}" -eq 0 ] && echo true || echo false) error_header_count=${err_lines} summary=\"${summary_line}\""
}

echo "=== K07 PART C CONTROLS (k07-lint-control, no napi) ==="
run_check "ctrl_clean_forbid" "$DIR/lint-control/Cargo.toml" "k07-lint-control" check --features lint_forbid
run_check "ctrl_clean_deny" "$DIR/lint-control/Cargo.toml" "k07-lint-control" check --features lint_deny
run_check "ctrl_bare_unsafe_forbid" "$DIR/lint-control/Cargo.toml" "k07-lint-control" check --features lint_forbid,case_bare_unsafe
run_check "ctrl_bare_unsafe_deny" "$DIR/lint-control/Cargo.toml" "k07-lint-control" check --features lint_deny,case_bare_unsafe
run_check "ctrl_allowed_unsafe_forbid" "$DIR/lint-control/Cargo.toml" "k07-lint-control" check --features lint_forbid,case_allowed_unsafe
run_check "ctrl_allowed_unsafe_deny" "$DIR/lint-control/Cargo.toml" "k07-lint-control" check --features lint_deny,case_allowed_unsafe

echo ""
echo "=== K07 PART C EXPERIMENT (k07-napi-probe: napi=3.17.0 napi8 + napi-derive=3.8.0) ==="
run_check "napi_attr_forbid" "$DIR/napi-probe/Cargo.toml" "k07-napi-probe" check --features lint_forbid
run_check "napi_attr_deny" "$DIR/napi-probe/Cargo.toml" "k07-napi-probe" check --features lint_deny
run_rustc_flag "napi_cli_forbid" "$DIR/napi-probe/Cargo.toml" "k07-napi-probe" "-F"
run_rustc_flag "napi_cli_deny" "$DIR/napi-probe/Cargo.toml" "k07-napi-probe" "-D"
