#!/bin/sh
# Builds the icon of the menu bar into Playdown.app/Contents/Helpers. Xcode runs
# this in the Runner target, before it signs the app.
#
#   macos/MenuBar/build.sh <Playdown.app/Contents> [<another main.swift>]
#
# The other one: of test/engine/menu_bar_test.dart.
set -e
here=$(cd "$(dirname "$0")" && pwd)
app=$1/Helpers/PlaydownMenuBar.app/Contents
mkdir -p "$app/MacOS"
cp "$here/Info.plist" "$app/Info.plist"
# Xcode's own settings of the SDK and the compiler are for the app.
env -i PATH="$PATH" HOME="$HOME" TMPDIR="$TMPDIR" DEVELOPER_DIR="$DEVELOPER_DIR" \
  xcrun --sdk macosx swiftc -Osize -wmo -module-name MenuBar -target arm64-apple-macos12.0 \
  "${2:-$here/main.swift}" "$here/MenuBar.swift" "$here/Status.swift" "$here/Usage.swift" "$here/Wire.swift" \
  -o "$app/MacOS/playdown-menubar"
strip -x "$app/MacOS/playdown-menubar"
codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" --options runtime "$1/Helpers/PlaydownMenuBar.app"
