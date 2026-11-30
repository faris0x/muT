#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# Start the TUI in a pty, quit with Ctrl+Q, and check that the alternate screen
# was restored. This is the part of phase 0 that a unit test cannot cover.
set -euo pipefail

bin=${1:-target/debug/mut}
if [ ! -x "$bin" ]; then
  echo "check-tty: $bin is not executable" >&2
  exit 1
fi

out=$(mktemp)
trap 'rm -f "$out"' EXIT

set +e
( sleep 0.8; printf '\021' ) | timeout 10 script -qec "stty rows 40 cols 120; $bin" /dev/null >"$out" 2>&1
status=$?
set -e

if [ "$status" -ne 0 ]; then
  echo "check-tty: μT exited with $status" >&2
  cat -v "$out" >&2
  exit 1
fi

if ! grep -qF "$(printf '\033[?1049l')" "$out"; then
  echo "check-tty: the alternate screen was not restored" >&2
  cat -v "$out" >&2
  exit 1
fi

echo "check-tty: start and quit ok"

# A deliberate panic must restore the screen before the report is printed.
set +e
timeout 10 script -qec "stty rows 40 cols 120; $bin --selftest-panic" /dev/null >"$out" 2>&1
status=$?
set -e

if [ "$status" -eq 0 ]; then
  echo "check-tty: the panic selftest exited successfully" >&2
  exit 1
fi

if ! grep -qF "$(printf '\033[?1049l')" "$out"; then
  echo "check-tty: the panic path did not restore the alternate screen" >&2
  cat -v "$out" >&2
  exit 1
fi

echo "check-tty: panic restore ok"

# A signal from outside must restore the screen too. timeout reports 124
# because it sent the signal, which is expected here.
set +e
timeout 10 script -qec "stty rows 40 cols 120; timeout -s TERM 1 $bin" /dev/null >"$out" 2>&1
set -e

if ! grep -qF "$(printf '\033[?1049l')" "$out"; then
  echo "check-tty: the signal path did not restore the alternate screen" >&2
  cat -v "$out" >&2
  exit 1
fi

echo "check-tty: signal restore ok"
