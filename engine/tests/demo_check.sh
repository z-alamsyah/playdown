#!/bin/sh
# The demo engine from start to stop, through its own socket: each group of
# tests/ws_check.py on an engine of its own, side by side, and then nothing may
# be left running. Everything is in a temporary folder; ~/.playdown* is not
# touched.
#
#   tests/demo_check.sh                 all groups
#   tests/demo_check.sh chat files      only these
#   BIN=<playdown-engine> tests/demo_check.sh     a program built already
#                                                 (with --features demo)
set -eu
cd "$(dirname "$0")/.."
if [ -z "${BIN:-}" ]; then
  cargo build --features demo
  BIN=${CARGO_TARGET_DIR:-target}/debug/playdown-engine
fi
[ $# -gt 0 ] || set -- sessions chat terminal files meters
TOP=$(cd "$(mktemp -d /tmp/pde.XXXXXX)" && pwd -P)

# One group: its own engine in $TOP/<group>.
check() {
  PLAYDOWN_ENGINE_HOME=$TOP/$1
  export PLAYDOWN_ENGINE_HOME
  "$BIN" start --demo || return 1
  pid=$("$BIN" status --json | sed 's/.*"pid":\([0-9]*\).*/\1/')
  good=0
  python3 -B tests/ws_check.py "$TOP/$1/engine.sock" - "$TOP/$1/demo" "--$1" || good=1
  "$BIN" stop || good=1
  if kill -0 "$pid" 2>/dev/null; then
    echo "the engine (pid $pid) is still there after stop"
    good=1
  fi
  return $good
}

for group in "$@"; do
  (check "$group" >"$TOP/$group.out" 2>&1 && echo ok >"$TOP/$group.ok") &
done
wait

failed=0
for group in "$@"; do
  if [ -f "$TOP/$group.ok" ]; then
    echo "$group: $(grep -c '^PASS' "$TOP/$group.out") passed, $(grep -c '^SKIP' "$TOP/$group.out" || true) left out"
  else
    failed=1
    echo "== $group FAILED"
    cat "$TOP/$group.out"
    [ ! -f "$TOP/$group/engine.log" ] || tail -20 "$TOP/$group/engine.log"
  fi
done
# What an engine started has the folder in its command line.
if left=$(ps -axo pid,command | grep -F "$TOP/" | grep -v grep); then
  failed=1
  echo "== still running:"
  echo "$left"
fi
if [ $failed = 0 ]; then
  rm -rf "${TOP:?}"
  echo "nothing left running"
else
  echo "left to look at: $TOP"
fi
exit $failed
