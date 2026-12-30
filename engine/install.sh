#!/bin/sh
# Installs playdown-engine on a Linux computer, or a newer one over it. On a Mac
# it comes with Playdown.
#   curl -fsSL https://raw.githubusercontent.com/z-alamsyah/playdown/main/engine/install.sh | sh
#
# Never needs root: the program goes to ~/.local/bin, and systemd starts it with
# the computer, for this person. With --no-start it is only put there.
#
# PLAYDOWN_ENGINE_FILE=<a .tar.gz>   take this one instead of downloading
set -eu

REPO="z-alamsyah/playdown"
DEST="$HOME/.local/bin"
START=1
for arg in "$@"; do
  case "$arg" in
    --no-start) START=0 ;;
    *) echo "unknown option: $arg" >&2; exit 2 ;;
  esac
done
fail() { echo "$1" >&2; exit 1; }

[ "$(uname -s)" = Linux ] || fail "This is for Linux. On a Mac the engine comes with Playdown."
case "$(uname -m)" in
  aarch64 | arm64) arch=arm64 ;;
  x86_64 | amd64) arch=x64 ;;
  *) fail "There is no playdown-engine for $(uname -m)." ;;
esac

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
if [ -n "${PLAYDOWN_ENGINE_FILE:-}" ]; then
  cp "$PLAYDOWN_ENGINE_FILE" "$TMP/engine.tar.gz"
else
  # Its releases stand between those of Playdown itself.
  url=$(curl -fsSL "https://api.github.com/repos/$REPO/releases?per_page=100" |
    grep -o "https://[^\"]*/playdown-engine-v[^\"/]*-linux-$arch\.tar\.gz\"" | sed -n 1p | tr -d '"')
  [ -n "$url" ] || fail "There is no playdown-engine for linux-$arch in the recent releases."
  echo "Downloading ${url##*/}"
  curl -fsSL "$url" -o "$TMP/engine.tar.gz"
  sum=$(curl -fsSL "$url.sha256" | cut -d' ' -f1)
  [ "$(sha256sum "$TMP/engine.tar.gz" | cut -d' ' -f1)" = "$sum" ] ||
    fail "The download is damaged: its checksum is not the one of the release."
fi
tar -C "$TMP" -xzf "$TMP/engine.tar.gz" playdown-engine
"$TMP/playdown-engine" --version >/dev/null || fail "This playdown-engine does not run here."

# In one step: a copy that runs keeps its own file.
mkdir -p "$DEST"
install -m 755 "$TMP/playdown-engine" "$DEST/.playdown-engine.new"
mv -f "$DEST/.playdown-engine.new" "$DEST/playdown-engine"
engine="$DEST/playdown-engine"
echo "Installed $("$engine" --version) in $DEST"
case ":$PATH:" in
  *":$DEST:"*) call=playdown-engine ;;
  *) call=$engine ;;
esac

[ "$START" = 1 ] || exit 0
if "$engine" status --json | grep -q '"running":true'; then
  echo "The one that runs goes on as it is, with its sessions. To change over, which"
  echo "ends its terminals:"
  echo "  $call stop && $call start"
  exit 0
fi
"$engine" mode on --login
"$engine" start
echo
echo "To let a phone, a tablet or a browser in, over Tailscale:"
echo "  $call remote on"
echo "  $call pair"
