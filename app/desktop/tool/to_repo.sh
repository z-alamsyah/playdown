#!/bin/zsh
# Copies the app into a checkout of the playdown repo, as app/desktop. Commits
# nothing. Experiments stay here. In the copy, pictures have 256 colours (a
# sixth of the size) and folders of this Mac are taken out of the text.
#
#   tool/to_repo.sh <folder of the checkout, on feat/playdown_2.0>
set -e
to=${1:?folder of the checkout}
[[ $(git -C $to branch --show-current) == feat/playdown_2.0 ]] || { echo "$to is not on feat/playdown_2.0"; exit 2 }
mkdir -p $to/app/desktop
rsync -a --delete \
  --exclude /experiments --exclude /dist --exclude /build --exclude /shots \
  --exclude .dart_tool --exclude .idea --exclude '*.iml' --exclude .DS_Store --exclude .flutter-plugins-dependencies \
  --exclude ephemeral --exclude xcuserdata --exclude Pods --exclude /LICENSE.md \
  ${0:A:h:h}/ $to/app/desktop/
cd $to/app/desktop
find docs design -name '*.png' -print0 | xargs -0 -P 6 -I{} magick {} -strip -dither None -colors 256 PNG8:{}
{ grep -rIlE '/private/tmp/claude-|/Volumes/' docs design || true } | while read -r f; do
  sed -i '' -E 's#/private/tmp/claude-[0-9]+/[^/ ]+/[0-9a-f-]+/scratchpad#/tmp/playdown#g; s#/private/tmp/claude-[0-9]+/[^/ '"'"']+#/tmp/playdown#g; s#[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}/scratchpad/##g; s#/Volumes/Projects/PLAYDOWN/##g' $f
done
git -C $to status --short app/desktop | head -20
