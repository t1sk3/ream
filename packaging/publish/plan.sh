#!/bin/bash
# Decides what goes to the package managers:
#   gh api --paginate --slurp repos/t1sk3/ream/releases | plan.sh VERSION
# Prints lines of KEY=VALUE:
#   version   the version asked for, without the v
#   stable    false for a version for testing, which goes nowhere
#   newest    the newest version that is published
#   previous  the version before that one
#   keep      the newest three, for apt and dnf
# Everything follows from what is published, not from what an earlier run did,
# so running it again does no harm, also for an old version.
set -euo pipefail
version=${1#v}
number='(0|[1-9][0-9]{0,5})'
if ! [[ $version =~ ^$number\.$number\.$number(-[0-9A-Za-z.-]{1,40})?$ ]]; then
    echo "Not a version of Ream, such as 0.11.0" >&2
    exit 1
fi
releases=$(jq 'if (.[0] | type) == "array" then add else . end')
found=$(jq -r --arg tag "v$version" \
    '[.[] | select(.tag_name == $tag and (.draft | not))][0] | if . == null then "none" else .prerelease end' <<<"$releases")
if [ "$found" = none ]; then
    echo "Version $version is not published" >&2
    exit 1
fi
echo "version=$version"
if [ "$found" = true ] || [[ $version == *-* ]]; then
    echo "stable=false"
    exit 0
fi
# Versions from before Ream signed its releases cannot be checked.
versions=$(jq -r '
    [.[] | select((.draft or .prerelease) | not)
         | select(.tag_name | test("^v[0-9]+\\.[0-9]+\\.[0-9]+$"))
         | (.tag_name | ltrimstr("v")) as $version
         | select([.assets[].name] | contains(["SHA256SUMS", "ream_\($version)_amd64.deb.minisig"]))
         | $version]
    | unique | sort_by(split(".") | map(tonumber)) | reverse | .[]' <<<"$releases")
if ! grep -qxF "$version" <<<"$versions"; then
    echo "Version $version has no signed files" >&2
    exit 1
fi
echo "stable=true"
echo "newest=$(sed -n 1p <<<"$versions")"
echo "previous=$(sed -n 2p <<<"$versions")"
echo "keep=$(head -n 3 <<<"$versions" | xargs)"
