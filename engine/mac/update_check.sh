#!/bin/bash
# The update from an earlier Playdown: while it runs, install.sh puts the new one in
# its place, and a restart opens that. The Settings of one before version 2 do just
# this. From version 2 on the engine does it, the same way, and goes on meanwhile.
#
#   engine/mac/update_check.sh <the .dmg of the earlier one> <the new .dmg> [<folder for a picture>]
#
# For CI only: it works in /Applications, and in this person's home.
set -euo pipefail
[ "${CI:-}" = true ] || { echo "only in CI: it changes this computer" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
before=$1 after=$2 pictures=${3:-}
app=/Applications/Playdown.app
engine=$app/Contents/MacOS/playdown-engine
theirs="$HOME/Library/Application Support/id.alamsyah.playdown"

ok() { echo "OK   $1"; }
fail() {
  echo "FAIL $1" >&2
  [ ! -x "$engine" ] || "$engine" logs >&2 || true
  exit 1
}
within() { # <seconds> <what> <command...>
  local left=$(($1 * 5)) what=$2
  shift 2
  until "$@"; do
    left=$((left - 1))
    [ $left -gt 0 ] || fail "$what"
    sleep 0.2
  done
}
runs() { kill -0 "$1" 2>/dev/null; }
gone() { ! runs "$1"; }
program() { pgrep -f "^$app/Contents/MacOS/[Pp]laydown$" > /dev/null; }
pid() { pgrep -f "^$app/Contents/MacOS/[Pp]laydown$"; }
is() { "$engine" status --json | jq -r ".$1"; }
is_on() { [ "$(is running)" = true ]; }
# The engine that runs is the one in the app, and not one from before the update.
is_new() {
  is_on && [ "$(is pid)" != "$old_engine" ] &&
    [[ "$("$engine" --version)" = "playdown-engine $(is version) "* ]]
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# GitHub, whose newest release has the file that is to be installed.
mkdir "$work/bin"
cat > "$work/bin/curl" <<'CURL'
#!/bin/bash
while [ $# -gt 0 ]; do
  case $1 in
    -o) to=$2; shift ;;
    https://*) from=$1 ;;
  esac
  shift
done
case $from in
  https://api.github.com/*) echo "{\"browser_download_url\": \"https://made.up/${FILE##*/}\"}" ;;
  *) cp "$FILE" "$to" ;;
esac
CURL
chmod +x "$work/bin/curl"
install() { FILE=$1 PATH="$work/bin:$PATH" PLAYDOWN_NO_OPEN=1 bash "$here/../../install.sh"; }

[ ! -e "$app" ] || fail "there is a Playdown here already"
install "$before"
old=$("$app/Contents/MacOS/playdown" --version)
old_engine=
# What a Playdown before 2 leaves. The first one after it takes that over.
mkdir -p "$theirs" "$HOME/.playdown"
echo '{"agentCommand": "claude --verbose", "theme": "dark"}' > "$theirs/settings.json"
now=$(date +%s) key=$(printf 'ab%.0s' $(seq 32))
cat > "$HOME/.playdown/remote-devices.json" <<DEVICES
{"v": 1, "devices": [{"id": "0000000000000001", "name": "My iPad", "key": "$key",
  "created": $now, "seen": $now, "kind": "app", "access": "full", "platform": "iOS", "via": "tailscale"}]}
DEVICES
open "$app"
within 30 "$old does not open" program
sleep 5
was=$(pid) || fail "$old does not stay open"
if [ -x "$engine" ]; then
  within 30 "the engine of $old does not start" is_on
  old_engine=$(is pid)
fi
ok "$old is installed, and open${old_engine:+, with an engine}"

install "$after"
runs "$was" || fail "the update ended the one that is open"
[ -z "$old_engine" ] || runs "$old_engine" || fail "the update ended the engine"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
# What the one before asks the new one, under the name that it knows.
said=$(perl -e 'alarm 20; exec @ARGV' "$app/Contents/MacOS/playdown" --version)
[ "$said" = "playdown $version" ] || fail "it says \"$said\", not \"playdown $version\""
grep -q playdownDesktop "$(command -v playdown)" || fail "the command playdown is still the one before"
ok "$version is in its place, and $old is still open"

kill "$was"
within 20 "$old does not quit" gone "$was"
env -i /usr/bin/open -n "$app"
within 60 "$version does not open" program
within 60 "its engine does not start" is_new
[ -z "$old_engine" ] || gone "$old_engine" || fail "the engine of $old is still there"
# An engine that no Desktop holds ends after a minute.
sleep 75
program || fail "$version does not stay open"
is_new || fail "its engine ended"
[ -z "$pictures" ] || screencapture -x "$pictures/after.png" || true
ok "$version is open, with the engine $(is version) in $(dirname "$(is sock)")"

case $(is version) in
  [01].*)
    [ "$(dirname "$(is sock)")" = "$HOME/.playdown-next" ] || fail "it is not beside the one before"
    ok "this engine is one for trying out: it leaves the data of the one before alone"
    ;;
  *)
    [ "$(dirname "$(is sock)")" = "$HOME/.playdown/engine" ] || fail "it is not in the place of the one before"
    "$engine" devices | grep -q "My iPad" || fail "the paired devices are gone"
    [ "$(jq -r .agentCommand "$HOME/.playdown/engine/settings.json")" = "claude --verbose" ] || fail "the settings are gone"
    ok "the devices and the settings of the one before are there"
    ;;
esac
