#!/bin/sh
# all prototype tests, four groups at once. needs PD_RUNTIME and PD_SHOTS
cd "$(dirname "$0")"; r=0
node test.mjs start allow files find & a=$!
node test.mjs notes terminal details sessions "new agent" & b=$!
node test.mjs devices search & c=$!
node test.mjs settings quit unwired & d=$!
for p in $a $b $c $d; do wait $p || r=1; done; exit $r
