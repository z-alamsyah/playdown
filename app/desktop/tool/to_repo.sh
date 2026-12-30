#!/bin/zsh
# Copies the app into a checkout of the playdown repo, as app/desktop. Commits
# nothing. Design, documents and experiments stay here.
#
#   tool/to_repo.sh <folder of the checkout, on feat/playdown_2.0>
set -e
to=${1:?folder of the checkout}
[[ $(git -C $to branch --show-current) == feat/playdown_2.0 ]] || { echo "$to is not on feat/playdown_2.0"; exit 2 }
mkdir -p $to/app/desktop
rsync -a --delete \
  --exclude /design --exclude /docs --exclude /experiments --exclude /dist --exclude /build --exclude /shots \
  --exclude .dart_tool --exclude .idea --exclude '*.iml' --exclude .DS_Store --exclude .flutter-plugins-dependencies \
  --exclude ephemeral --exclude xcuserdata --exclude Pods --exclude /LICENSE.md \
  ${0:A:h:h}/ $to/app/desktop/
git -C $to status --short app/desktop | head -20
