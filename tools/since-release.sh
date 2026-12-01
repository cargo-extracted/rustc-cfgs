#!/usr/bin/env bash
# Who changed this branch since the last release?
#
# Prints, one per line for $GITHUB_OUTPUT:
#   last=v0.3.0 | none        the nearest `v*` tag, the last release
#   automatic=true | false    whether every commit since it is the bot's
#   others=...                the other authors, with commit counts
#
# publish.yml publishes on its own only when `automatic` is true: a release
# is cut automatically on top of a release or of other automatic updates,
# never on top of a person's change, which a maintainer releases by hand.
set -euo pipefail
bot=${BOT_EMAIL:-cargo-extracted-bot@protonmail.com}
last=$(git describe --tags --abbrev=0 --match 'v*' 2>/dev/null || true)
others=$(git log --format='%ae %an' "${last:+$last..}HEAD" | grep -v "^$bot " | cut -d' ' -f2- | sort | uniq -c | sort -rn | awk '{c=$1; $1=""; printf "%s%s (%d)", sep, substr($0,2), c; sep=", "}' || true)
echo "last=${last:-none}"
echo "automatic=$([ -z "$others" ] && echo true || echo false)"
echo "others=$others"
