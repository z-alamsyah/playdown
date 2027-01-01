#!/bin/sh
# Fetch playdown-remote 0.12.1, which the frozen examples were recorded from,
# into a folder: contract/reference.sh <folder>
# It is only for contract/check.py, which starts it with a home folder and a
# port of its own.
set -eu
[ $# = 1 ] || { echo "usage: contract/reference.sh <folder>" >&2; exit 2; }
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) FOR=darwin-arm64 SUM=25309125b3729b080583810b243004503fa4be4e8e7c7eb8cd7c2f21517bd2f3 ;;
  Linux-x86_64) FOR=linux-x64 SUM=01cccf79ec39d7a2b68acd15e60192e66143d18a374c92c8af089ae97b2566b0 ;;
  Linux-aarch64) FOR=linux-arm64 SUM=49efb7ec4f69e2d13c1da6919d8b4d991f5d5888af573150cdcc28fa39d4165a ;;
  *) echo "0.12.1 was not released for this computer" >&2; exit 1 ;;
esac
mkdir -p "$1"
FILE=$1/playdown-remote-v0.12.1-$FOR.tar.gz
curl -fsSL -o "$FILE" "https://github.com/z-alamsyah/playdown-remote/releases/download/v0.12.1/${FILE##*/}"
if command -v sha256sum >/dev/null; then GOT=$(sha256sum "$FILE"); else GOT=$(shasum -a 256 "$FILE"); fi
[ "${GOT%% *}" = "$SUM" ] || { echo "not the released file: ${GOT%% *}" >&2; exit 1; }
tar -C "$1" -xzf "$FILE" playdown-remote
echo "$1/playdown-remote"
