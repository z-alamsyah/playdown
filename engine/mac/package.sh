#!/bin/bash
# Makes the two files of a release for a Mac out of the built app (app/desktop,
# tool/build_app.sh):
#
#   Playdown_<version>_aarch64.dmg   for people, and for install.sh
#   Playdown_aarch64.app.tar.gz      for the update from inside Playdown
#
#   engine/mac/package.sh <Playdown.app> <folder for the files>
#
# CODESIGN_IDENTITY   "Developer ID Application: ...", in a keychain that is open.
#                     Without it the app is signed ad hoc, as before version 2.
# NOTARY_KEY, NOTARY_KEY_ID, NOTARY_ISSUER
#                     The key of App Store Connect with which Apple looks at the
#                     app: the .p8 file, its ID, and whose it is. Needed with an
#                     identity.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
[ $# = 2 ] && [ -d "$1/Contents" ] || { sed -n '2,17p' "$0" >&2; exit 2; }
mkdir -p "$2"
from=$1 out=$(cd "$2" && pwd)
identity=${CODESIGN_IDENTITY:--}
fail() { echo "package.sh: $1" >&2; exit 1; }
if [ "$identity" != - ]; then
  : "${NOTARY_KEY:?with an identity}" "${NOTARY_KEY_ID:?with an identity}" "${NOTARY_ISSUER:?with an identity}"
fi

work=$(mktemp -d)
trap 'hdiutil detach "$work/mnt" -quiet 2>/dev/null || true; rm -rf "$work"' EXIT
app=$work/disk/Playdown.app
engine=$app/Contents/MacOS/playdown-engine
mkdir "$work/disk"
ditto "$from" "$app"
[ -x "$engine" ] || fail "there is no engine in $from"
for program in "$app/Contents/MacOS/"*; do
  [ "$(lipo -archs "$program")" = arm64 ] || fail "$program is not for Apple silicon only"
done
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")

# ---- the signatures ---------------------------------------------------------
# From the inside out: each one covers those of what is in it.
sign() { # <what> [options]
  local what=$1
  shift
  if [ "$identity" = - ]; then
    codesign --force --sign - "$@" "$what"
  else
    codesign --force --sign "$identity" --timestamp --options runtime "$@" "$what"
  fi
}
if [ "$identity" != - ]; then
  # Flutter, the plugins and the icon in the menu bar have the signature of the build.
  while IFS= read -r -d '' part; do
    sign "$part" --preserve-metadata=identifier,entitlements
  done < <(find "$app/Contents" -depth \( -name '*.dylib' -o -name '*.framework' -o -name '*.app' -o -name '*.xpc' \) -print0)
fi
sign "$engine" --options runtime --identifier app.playdown.engine --entitlements "$here/entitlements.plist"
# As the build has them, but for the one that lets a debugger in: Apple refuses it.
codesign -d --entitlements - --xml "$app" > "$work/app.plist" 2>/dev/null || true
if [ -s "$work/app.plist" ]; then
  /usr/libexec/PlistBuddy -c 'Delete :com.apple.security.get-task-allow' "$work/app.plist" 2>/dev/null || true
  sign "$app" --preserve-metadata=identifier,flags --entitlements "$work/app.plist"
else
  sign "$app" --preserve-metadata=identifier,flags
fi
codesign --verify --deep --strict "$app"

# ---- what Apple says --------------------------------------------------------
notarize() { # <file>
  local said status
  said=$(xcrun notarytool submit "$1" --key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID" \
    --issuer "$NOTARY_ISSUER" --wait --timeout 40m --output-format json) || true
  status=$(plutil -extract status raw - <<< "$said" 2>/dev/null) || status="no answer"
  [ "$status" = Accepted ] && return
  echo "$said" >&2
  xcrun notarytool log "$(plutil -extract id raw - <<< "$said")" --key "$NOTARY_KEY" \
    --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER" >&2 || true
  fail "Apple has not accepted ${1##*/}: $status"
}
if [ "$identity" != - ]; then
  ditto -c -k --keepParent "$app" "$work/app.zip"
  notarize "$work/app.zip"
  # The answer goes into the app, so that a Mac without a network has it too.
  xcrun stapler staple -q "$app"
fi

# ---- the files --------------------------------------------------------------
dmg=$out/Playdown_${version}_aarch64.dmg
tar=$out/Playdown_aarch64.app.tar.gz
rm -f "$dmg" "$tar"
COPYFILE_DISABLE=1 tar -C "$work/disk" -czf "$tar" Playdown.app
ln -s /Applications "$work/disk/Applications"
hdiutil create -quiet -volname Playdown -srcfolder "$work/disk" -fs APFS -format ULMO "$dmg"
if [ "$identity" != - ]; then
  codesign --sign "$identity" --timestamp "$dmg"
  notarize "$dmg"
  xcrun stapler staple -q "$dmg"
fi

# ---- as somebody gets them --------------------------------------------------
check() { # <the app>
  codesign --verify --deep --strict "$1"
  [ "$(plutil -extract CFBundleShortVersionString raw "$1/Contents/Info.plist")" = "$version" ]
  "$1/Contents/MacOS/playdown-engine" --version
  [ "$identity" = - ] || spctl --assess --type execute "$1"
}
mkdir "$work/tar" "$work/mnt"
tar -C "$work/tar" -xzf "$tar"
check "$work/tar/Playdown.app"
hdiutil attach "$dmg" -quiet -nobrowse -readonly -mountpoint "$work/mnt"
check "$work/mnt/Playdown.app"
[ "$(readlink "$work/mnt/Applications")" = /Applications ]
hdiutil detach "$work/mnt" -quiet
[ "$identity" != - ] || echo "Signed ad hoc: macOS does not know who made it."
(cd "$out" && shasum -a 256 "${dmg##*/}" "${tar##*/}" && du -h "${dmg##*/}" "${tar##*/}")
