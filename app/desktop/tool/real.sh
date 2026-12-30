#!/bin/zsh
# Opens the app on the engine itself: real terminals of this Mac, in your own
# folders. What the engine keeps is in a folder of its own, not ~/.playdown.
#
#   tool/real.sh <playdown-engine>
#   APP=<binary> tool/real.sh …        another build of the app
set -e
engine=$1
[[ -x $engine ]] || { echo "which engine? tool/real.sh /path/to/playdown-engine"; exit 2 }
here=${0:A:h:h}
export PLAYDOWN_ENGINE_HOME=${PLAYDOWN_ENGINE_HOME:-/tmp/playdown-real-$UID}
mkdir -p $PLAYDOWN_ENGINE_HOME
export PLAYDOWN_ENGINE_BIN=${engine:A}
exec ${APP:-$here/dist/Playdown.app/Contents/MacOS/Playdown}
