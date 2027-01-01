#!/bin/zsh
# The release app, as small as it gets: dist/Playdown.app, and the names for
# reading its crashes in dist/symbols. README.md, "How to check".
#
#   tool/build_app.sh [<folder of the engine's source>]
#
# The engine is built from source and goes inside, beside the app's own program.
# Without a folder: the one of the repo this is in.
#
# Each build has a number of its own, one more than the last: the one after the +
# in pubspec.yaml. On GitHub (CI) it stays what it is there.
set -e
cd ${0:A:h:h}
flutter=${FLUTTER:-${PWD:h}/tools/flutter-3.50.4/bin/flutter}
limit=45 # MB, of the 60 that it may be (docs/SPEC-playdown-desktop.md, N-11)
engine=${1:-${ENGINE_SOURCE:-../../engine}}
[[ -f $engine/Cargo.toml ]] || { echo "where is the engine? tool/build_app.sh /path/to/playdown/engine"; exit 2 }
version=$(sed -n 's/^version: *\(.*\)+.*/\1/p' pubspec.yaml) build=$(sed -n 's/^version: .*+//p' pubspec.yaml)
[[ -n $CI ]] || (( ++build ))
echo "Playdown $version ($build)"
# Release: without the demo. For the same macOS as the app.
MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --release --locked --manifest-path $engine/Cargo.toml --target-dir ${ENGINE_TARGET:-build/engine} \
  --target aarch64-apple-darwin &
# What it kept of the last build has no symbols with it.
rm -rf .dart_tool/flutter_build
$flutter build macos --release --suppress-analytics --split-debug-info=build/symbols \
  --build-number=$build --dart-define=PLAYDOWN_BUILD=$build
wait $!
app=build/macos/Build/Products/Release/Playdown.app
cp ${ENGINE_TARGET:-build/engine}/aarch64-apple-darwin/release/playdown-engine $app/Contents/MacOS/
# With the signature of the app, which has to be made again after it.
sign=${CODESIGN_IDENTITY:--}
codesign --force --sign $sign --options runtime $app/Contents/MacOS/playdown-engine
codesign --force --sign $sign --preserve-metadata=identifier,entitlements,flags $app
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
sed -i '' "s/^version: .*/version: $version+$build/" pubspec.yaml
rm -rf build # 1.4 GB
