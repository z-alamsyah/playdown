#!/bin/sh
# A made-up Node.js for the tests: with it npm installs a made-up quota-axi, and
# that says what it is told here. Nothing goes over a network.
#
# Beside it are files that change what it does (`slow`, `broken`), and `asked`, in
# which it notes how quota-axi was run.
here=$(dirname "$0")
program=$1
[ $# -gt 0 ] && shift
case "$program" in
--version)
  echo v99.0.1 ;;
*/npm-cli.js)
  # install --prefix <folder> quota-axi@<version> ...
  if [ -e "$here/slow" ]; then
    sleep 60 &
    echo $! > "$here/slow"
    wait
  fi
  if [ -e "$here/broken" ]; then
    printf 'npm error code E404\n\nnpm error 404 Not Found\n' >&2
    exit 1
  fi
  at="$3/node_modules/quota-axi"
  mkdir -p "$at/dist/bin"
  echo made up > "$at/dist/bin/quota-axi.js"
  printf '{"name":"quota-axi","version":"%s"}' "${4#quota-axi@}" > "$at/package.json" ;;
*/quota-axi.js)
  mkdir -p "$XDG_CACHE_HOME"
  echo "$*|claude=$CLAUDE_CONFIG_DIR|more=$QUOTA_AXI_CLAUDE_PROFILES" >> "$here/asked"
  if [ "$1" = auth ]; then
    claude='"status":"skipped","error":"keychain_prompt_required","credentialPresent":true'
    [ -n "$CLAUDE_CONFIG_DIR" ] && claude='"status":"missing"'
    cat <<END
{"schemaVersion":1,"auth":[
  {"provider":"claude","sources":[{"source":"oauth-file","status":"missing"},{"source":"keychain",$claude}]},
  {"provider":"codex","sources":[{"source":"auth-json","status":"expired"}]},
  {"provider":"zai","sources":[{"source":"opencode:auth.json","status":"available"}]},
  {"provider":"grok","sources":[{"source":"auth-json","status":"missing"}]},
  {"provider":"someday","sources":[{"source":"x","status":"available"}]}
]}
END
    exit
  fi
  cat <<END
{"generatedAt":"2026-12-18T09:00:00Z","schemaVersion":6,"providers":[
  {"provider":"claude","accountKey":"profile:db85","plan":"max","account":{"email":"me@example.com"},
   "accountLocator":{"kind":"config-dir","path":"/usual/.claude"},
   "windows":[
     {"id":"five_hour","label":"5-hour","kind":"session","percentUsed":40,"percentRemaining":60,
      "resetsAt":"2026-12-18T11:00:00Z","pace":{"status":"ahead","timeRemainingPercent":40}},
     {"id":"extra","label":"Extra","kind":"monthly","spentUsd":4.2,"limitUsd":20}],
   "state":{"status":"fresh","stale":false,"authStatus":"usable","refreshedAt":"2026-12-18T09:00:00.120Z"}},
  {"provider":"claude","accountKey":"profile:254c","accountLocator":{"kind":"config-dir","path":"$QUOTA_AXI_CLAUDE_PROFILES"},
   "notSetUp":true,"windows":[],"state":{"status":"auth_required"}},
  {"provider":"openrouter","windows":[],"credits":{"remaining":12.4,"unit":"usd"},"state":{"status":"fresh"}},
  {"provider":"someday","windows":[],"state":{"status":"fresh"}}
]}
END
  exit 1 ;;
*)
  echo "not known here: $program" >&2
  exit 1 ;;
esac
