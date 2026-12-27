#!/bin/bash
# Puts the cask of a version in the tap: tap.sh VERSION SHA256 TAP
# TAP is a clone of the tap. Commits there, and leaves pushing to the
# workflow. Never goes back to an older version; the same one changes nothing.
set -euo pipefail
here=$(realpath "$(dirname "$0")")
version=$1
sum=$2
cd "$3"
cask=Casks/ream.rb
new=$("$here/cask.sh" "$version" "$sum")
if [ -f "$cask" ]; then
    there=$(sed -n 's/^  version "\([0-9.]*\)"$/\1/p' "$cask")
    if [ -n "$there" ] && [ "$there" != "$version" ] &&
        [ "$(printf '%s\n' "$there" "$version" | sort -V | tail -n 1)" = "$there" ]; then
        echo "::notice::The tap has $there already, which is newer than $version"
        exit 0
    fi
fi
mkdir -p Casks
printf '%s\n' "$new" >"$cask"
git add "$cask"
if git diff --cached --quiet; then
    echo "The tap has $version already"
    exit 0
fi
git -c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
    commit -q -m "Ream $version"
echo "Ream $version is in the tap"
