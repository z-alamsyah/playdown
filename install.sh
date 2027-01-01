#!/usr/bin/env bash
#
# Playdown installer — macOS & Linux (incl. WSL).
#   curl -fsSL https://raw.githubusercontent.com/z-alamsyah/playdown/main/install.sh | bash
#
set -euo pipefail

REPO="z-alamsyah/playdown"
APP="Playdown"
OS="$(uname -s)"

# Print the URL of the newest release file matching a regex. Not every release
# has files for every platform, so look further back when the latest has none.
asset_url() {
  local from url
  for from in /latest '?per_page=30'; do
    url=$(curl -fsSL "https://api.github.com/repos/$REPO/releases$from" \
      | grep -o "https://[^\"]*$1" | sed -n 1p) || true
    if [ -n "$url" ]; then echo "$url"; return 0; fi
  done
  return 1
}

# ---------------------------------------------------------------- macOS ------
if [ "$OS" = "Darwin" ]; then
  echo "==> Installing Playdown (macOS)…"
  # Apple Silicon → aarch64, Intel → x64. Asked of the chip, because uname says
  # x86_64 on Apple Silicon too in a shell that runs under Rosetta.
  if [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then ARCH='aarch64'; else ARCH='x64'; fi
  # Never the other chip's: an Intel Mac can't open the Apple Silicon app.
  DMG_URL=$(asset_url "_${ARCH}\.dmg") \
    || { echo "No .dmg for this Mac ($ARCH) in the recent releases."; exit 1; }
  TMP="$(mktemp -d)"
  trap 'hdiutil detach "$TMP/mnt" >/dev/null 2>&1 || true; rm -rf "$TMP"' EXIT
  MNT="$TMP/mnt"
  echo "==> Downloading: $DMG_URL"
  curl -fSL --progress-bar "$DMG_URL" -o "$TMP/playdown.dmg"
  hdiutil attach "$TMP/playdown.dmg" -nobrowse -quiet -mountpoint "$MNT"
  # An app that this macOS cannot open does not take the place of one that it can.
  NEED=$(defaults read "$MNT/$APP.app/Contents/Info" LSMinimumSystemVersion 2>/dev/null || echo 0)
  HAVE=$(sw_vers -productVersion)
  if [ "${HAVE%%.*}" -lt "${NEED%%.*}" ]; then
    echo "This Playdown needs macOS $NEED or later, and this Mac has $HAVE. Nothing was changed." >&2
    exit 1
  fi
  # Copy next to the installed app, then swap: a stop halfway leaves the old
  # one whole.
  NEW="/Applications/.$APP.app.new"
  rm -rf "$NEW"
  cp -R "$MNT/$APP.app" "$NEW"
  hdiutil detach "$MNT" -quiet
  xattr -dr com.apple.quarantine "$NEW" 2>/dev/null || true
  rm -rf "/Applications/$APP.app"
  mv "$NEW" "/Applications/$APP.app"
  if [ -e "/Applications/$APP.app/Contents/MacOS/playdown-engine" ]; then
    # Version 2. Word by word what its Settings install as well: it knows its own
    # command by the text, and can take it away again.
    cat > "$TMP/playdown" <<'WRAP'
#!/bin/sh
# Playdown Desktop 2: opens a folder, or the one a file is in.
p=${1:-.}
[ -d "$p" ] || p=$(dirname "$p")
exec open -b app.playdown.playdownDesktop "$p"
WRAP
  else
    cat > "$TMP/playdown" <<'WRAP'
#!/bin/sh
BIN="/Applications/Playdown.app/Contents/MacOS/playdown"
case "$1" in
  --version|-v|--help|-h|--update) exec "$BIN" "$1" ;;
esac
target="${1:-.}"
abs=$(cd "$target" 2>/dev/null && pwd) || abs="$target"
open -a Playdown --args "$abs"
WRAP
  fi
  for dir in /opt/homebrew/bin /usr/local/bin "$HOME/.local/bin"; do
    mkdir -p "$dir" 2>/dev/null || true
    if [ -d "$dir" ] && [ -w "$dir" ]; then
      cat "$TMP/playdown" > "$dir/playdown"
      chmod +x "$dir/playdown"
      echo "==> Installed 'playdown' command → $dir/playdown"
      break
    fi
  done
  if [ -n "${PLAYDOWN_NO_OPEN:-}" ]; then
    echo "==> Done." # run by Playdown itself, which is open and restarts later
  else
    echo "==> Done. Launching $APP."
    open "/Applications/$APP.app"
  fi

# ---------------------------------------------------------------- Linux ------
elif [ "$OS" = "Linux" ]; then
  echo "==> Installing Playdown (Linux)…"
  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT

  if command -v apt-get >/dev/null 2>&1 || command -v dpkg >/dev/null 2>&1; then
    URL=$(asset_url '_amd64\.deb') || { echo "No .deb in the latest release."; exit 1; }
    echo "==> Downloading: $URL"
    curl -fSL --progress-bar "$URL" -o "$TMP/playdown.deb"
    echo "==> Installing (needs sudo)…"
    sudo apt-get update -qq || true
    sudo apt-get install -y "$TMP/playdown.deb" || {
      sudo dpkg -i "$TMP/playdown.deb" || true
      sudo apt-get install -f -y
    }
  elif command -v dnf >/dev/null 2>&1; then
    URL=$(asset_url '\.x86_64\.rpm') || { echo "No .rpm in the latest release."; exit 1; }
    echo "==> Downloading: $URL"
    curl -fSL --progress-bar "$URL" -o "$TMP/playdown.rpm"
    sudo dnf install -y "$TMP/playdown.rpm"
  elif command -v rpm >/dev/null 2>&1; then
    URL=$(asset_url '\.x86_64\.rpm') || { echo "No .rpm in the latest release."; exit 1; }
    curl -fSL --progress-bar "$URL" -o "$TMP/playdown.rpm"
    sudo rpm -i "$TMP/playdown.rpm"
  else
    # Portable AppImage fallback — also serves as the `playdown` command.
    URL=$(asset_url '_amd64\.AppImage') || { echo "No .AppImage in the latest release."; exit 1; }
    mkdir -p "$HOME/.local/bin"
    DEST="$HOME/.local/bin/playdown"
    echo "==> Downloading: $URL"
    curl -fSL --progress-bar "$URL" -o "$DEST"
    chmod +x "$DEST"
    echo "==> Installed AppImage → $DEST"
    case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo "   (add ~/.local/bin to your PATH)";; esac
    echo "   If it won't launch (no FUSE, e.g. WSL): playdown --appimage-extract-and-run ."
  fi

  echo "==> Done. Run:  playdown ."
  if grep -qi microsoft /proc/version 2>/dev/null; then
    echo
    echo "WSL detected — GUI needs WSLg (Windows 11 / recent Win10) + a WSL2 distro."
    echo "If the window doesn't appear, ensure WSLg is enabled (wsl --update)."
  fi

# -------------------------------------------------------------- other --------
else
  echo "Unsupported OS: $OS."
  echo "Windows: download the .msi/.exe from https://github.com/$REPO/releases/latest"
  exit 1
fi
