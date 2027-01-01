#!/bin/bash
# The engine with systemd, as on a server without a screen: installed, started,
# killed, and there again after a restart of the computer, with nobody logged in.
#
#   tests/systemd_check.sh <playdown-engine-....tar.gz>
#
# For CI only: it installs into this person's home, switches lingering on, and
# stops everything that systemd runs for this person.
set -euo pipefail
[ "${CI:-}" = true ] || { echo "only in CI: it changes this computer" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
file=$(realpath "$1")
uid=$(id -u)
export XDG_RUNTIME_DIR=/run/user/$uid
export PATH="$HOME/.local/bin:$PATH"
units="$HOME/.config/systemd/user"

ok() { echo "OK   $1"; }
fail() {
  echo "FAIL $1" >&2
  systemctl --user --no-pager list-units --all 'playdown*' >&2 || true
  playdown-engine logs >&2 || true
  exit 1
}
is() { playdown-engine status --json | jq -r ".$1"; }
until_is() {
  for _ in $(seq 100); do
    [ "$(is "$1")" = "$2" ] && return
    sleep 0.1
  done
  fail "$1 is $(is "$1"), not $2, after 10 seconds"
}
# What systemd runs it as.
unit() { sed 's|.*/||' "/proc/$(is pid)/cgroup"; }

sudo loginctl disable-linger "$uid"
playdown-engine --version 2>/dev/null && fail "it is there already"
PLAYDOWN_ENGINE_FILE=$file "$here/../install.sh"
[ "$(is running)" = true ] || fail "it does not run"
[ "$(is mode)" = engine ] || fail "its mode is $(is mode)"
[ "$(loginctl show-user "$uid" --property=Linger)" = Linger=yes ] || fail "it ends with the login"
case "$(unit)" in playdown-engine-*-now.service) ;; *) fail "it runs in $(unit)" ;; esac
ok "installed, and started by systemd"

service=$(basename "$(ls "$units"/playdown-engine-*.service)")
systemd-analyze --user verify "$units/$service" 2>&1 | grep -F "$service" && fail "systemd does not like $service"
[ "$(systemctl --user is-enabled "$service")" = enabled ] || fail "$service is not enabled"
playdown-engine mode | grep -qx 'Start with the computer: on' || fail "mode: $(playdown-engine mode)"
ok "it is to start with the computer"

old=$(is pid)
kill -9 "$old"
for _ in $(seq 100); do
  new=$(is pid)
  [ "$new" != null ] && [ "$new" != "$old" ] && break
  sleep 0.1
done
[ "$new" != null ] && [ "$new" != "$old" ] || fail "it is not there again after a crash"
ok "after a crash it is there again"

PLAYDOWN_ENGINE_FILE=$file "$here/../install.sh" | grep -q 'goes on as it is' || fail "an update stopped it"
[ "$(is pid)" = "$new" ] || fail "an update stopped it"
ok "an update leaves the one that runs alone"

# A newer one: a few bytes more make it another build.
program=$HOME/.local/bin/playdown-engine
{ cat "$program"; echo newer; } > "$program.new"
chmod 755 "$program.new"
mv -f "$program.new" "$program"
playdown-engine start | grep -q 'made way' || fail "the one before does not make way"
[ "$(is running)" = true ] && [ "$(is pid)" != "$new" ] || fail "the new one does not run"
case "$(unit)" in playdown-engine-*-now.service) ;; *) fail "the new one runs in $(unit)" ;; esac
ok "one that nobody uses makes way for a newer one"

playdown-engine stop
sleep 2.5
[ "$(is running)" = false ] || fail "it is there again after stop"
playdown-engine start
kill -9 "$(is pid)"
playdown-engine stop
sleep 2.5
[ "$(is running)" = false ] || fail "it is there again after a crash and stop"
[ -z "$(systemctl --user --no-legend list-units --all 'playdown-engine-*-now.service')" ] || fail "systemd still has something of it"
systemctl --user --quiet is-failed "$service" && fail "systemd takes it for failed"
ok "stopped is stopped"

# What a restart of the computer is to the services of a person who lingers.
playdown-engine start
sudo systemctl stop "user@$uid.service"
[ "$(is running)" = false ] || fail "it outlived the computer"
sudo systemctl start "user@$uid.service"
until_is running true
[ "$(unit)" = "$service" ] || fail "it runs in $(unit)"
[ "$(is mode)" = engine ] || fail "its mode is $(is mode)"
ok "after a restart of the computer it is there, with nobody logged in"

playdown-engine mode off
[ "$(is running)" = true ] || fail "mode off ended the one that runs"
playdown-engine stop
[ -z "$(ls "$units"/playdown-engine-* "$units"/default.target.wants/playdown-engine-* 2>/dev/null)" ] || fail "mode off left something"
sudo systemctl restart "user@$uid.service"
sleep 2
[ "$(is running)" = false ] || fail "it is there again after mode off"
ok "and off is off"
