#!/bin/bash
# Downloads files of a published release and checks them:
#   fetch.sh VERSION FOLDER PATTERN...
# with patterns such as '*.deb'. Needs gh and minisign.
set -euo pipefail
version=$1
folder=$2
shift 2
wanted=(-p SHA256SUMS)
for pattern in "$@"; do wanted+=(-p "$pattern" -p "$pattern.minisig"); done
mkdir -p "$folder"
gh release download "v$version" -R "${GITHUB_REPOSITORY:-t1sk3/ream}" -D "$folder" --clobber "${wanted[@]}"
"$(dirname "$0")/check.sh" "$version" "$folder"
