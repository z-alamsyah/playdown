#!/bin/zsh
# The release app, as small as it gets: dist/Playdown.app, and the names for
# reading its crashes in dist/symbols. README.md, "How to check".
#
#   tool/build_app.sh
set -e
cd ${0:A:h:h}
flutter=${FLUTTER:-${PWD:h}/tools/flutter-3.50.4/bin/flutter}
limit=40 # MB, of the 60 with the engine (docs/SPEC-playdown-desktop.md, N-11)
$flutter build macos --release --suppress-analytics --split-debug-info=build/symbols
app=build/macos/Build/Products/Release/Playdown.app
codesign --verify --deep --strict $app
[[ $(lipo -archs $app/Contents/MacOS/Playdown) == arm64 ]] || { echo "not for Apple silicon only"; exit 1 }
size=$(find $app -type f -print0 | xargs -0 stat -f %z | awk '{s+=$1} END {printf "%.1f", s/1e6}')
echo "$size MB"
(( size <= limit )) || { echo "more than $limit MB"; exit 1 }
# A running copy keeps its files until it quits.
rm -rf dist/Playdown.app dist/symbols
mkdir -p dist
ditto $app dist/Playdown.app
ditto build/symbols dist/symbols
rm -rf build # 1.4 GB
