#!/bin/zsh
# Analyzes and tests a copy of the project, so that several agents can check at
# the same time without fighting over .dart_tool.
#
#   tool/check.sh <name> [test paths …]
#
#   tool/check.sh files test/files              analyze, then these tests
#   tool/check.sh files                         analyze, then all tests
#   NO_TESTS=1 tool/check.sh files              only analyze
#   NAME='text in the test name' tool/check.sh files test/files
#
# <name>: one word, yours alone (files, chat, sessions, devices, commands).
# The copy is kept between runs, which makes the next one fast. Pictures go to
# <copy>/shots. Everything is written outside the project.
set -e -o pipefail
name=${1:?name of your copy, for example: tool/check.sh files test/files}
[[ $name =~ '^[a-z0-9_-]+$' ]] || { echo "the name is one word: a-z 0-9 - _"; exit 2 }
shift
here=${0:A:h:h}
root=${UI_ROOT:-${${TMPDIR:-/tmp}%/}/playdown-ui}
flutter=${FLUTTER:-${here:h}/tools/flutter-3.50.4/bin/flutter}
copy=$root/$name
mkdir -p $copy
# Two runs with one name would mix their files.
if ! mkdir $copy.lock 2>/dev/null; then echo "$name is being checked already ($copy.lock)"; exit 3; fi
trap 'rmdir $copy.lock' EXIT

rsync -a --delete \
  --exclude /build --exclude /.dart_tool --exclude /design --exclude /experiments --exclude /docs \
  --exclude /macos --exclude /third_party --exclude /shots --exclude /pubspec_overrides.yaml --exclude /pubspec.yaml --exclude /pubspec.lock --exclude .DS_Store \
  $here/ $copy/
# In a copy the paths must be absolute.
sed "s|path: ../playdown-mobile|path: ${here:h}/playdown-mobile|" $here/pubspec.yaml > $copy/pubspec.yaml.new
cat > $copy/pubspec_overrides.yaml.new <<EOF
dependency_overrides:
  playdown_mobile: {path: ${here:h}/playdown-mobile}
  re_editor: {path: $here/third_party/re_editor}
  xterm: {path: $here/third_party/xterm}
EOF
cd $copy
changed=
for f in pubspec.yaml pubspec_overrides.yaml; do
  if cmp -s $f.new $f; then rm $f.new; else mv $f.new $f; changed=1; fi
done
if [[ -n $changed || ! -f .dart_tool/package_config.json ]]; then
  cp $here/pubspec.lock .
  $flutter pub get --offline --suppress-analytics > pub.log 2>&1 || { cat pub.log; rm -f .dart_tool/package_config.json; exit 1 }
fi

# For the tests on the engine: its own made-up Claude Code.
claude=$here/../../engine/tests/claude.py
[[ -n $PLAYDOWN_DEMO_ENGINE && -z $PLAYDOWN_TEST_CLAUDE && -f $claude ]] && export PLAYDOWN_TEST_CLAUDE=${claude:A}

ok=0
$flutter analyze --no-pub --suppress-analytics || ok=1
if [[ -z $NO_TESTS ]]; then
  export PD_SHOTS=$copy/shots
  # Without the phone's own sync log.
  $flutter test --no-pub --suppress-analytics -r failures-only ${NAME:+--plain-name=$NAME} "$@" | { grep -v "^PDSYNC" || true } || ok=1
  echo "pictures: $PD_SHOTS"
fi
exit $ok
