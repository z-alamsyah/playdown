#!/bin/zsh
# Opens the app on the engine's demo mode: made-up projects, terminals and
# chats, no `claude`, none of your files, no port.
#
#   tool/demo.sh <playdown-engine>     a development build (--features demo)
#   APP=<binary> tool/demo.sh …        another build of the app
#   DEMO_ARGS='--scenario crash' …     what else `start` gets (contract, K7)
#
# The app knows nothing of the demo: it starts the small script written here.
set -e
engine=${1:-$PLAYDOWN_DEMO_ENGINE}
[[ -x $engine ]] || { echo "which engine? tool/demo.sh /path/to/playdown-engine"; exit 2 }
here=${0:A:h:h}
export PLAYDOWN_ENGINE_HOME=${PLAYDOWN_ENGINE_HOME:-/tmp/playdown-demo-$UID}
mkdir -p $PLAYDOWN_ENGINE_HOME
bin=$PLAYDOWN_ENGINE_HOME/start.sh
cat > $bin <<EOF
#!/bin/zsh
[[ \$1 == start ]] && exec ${(q)engine:A} "\$@" --demo $DEMO_ARGS
exec ${(q)engine:A} "\$@" --demo
EOF
chmod +x $bin
export PLAYDOWN_ENGINE_BIN=$bin
exec ${APP:-$here/dist/Playdown.app/Contents/MacOS/Playdown}
