#!/bin/bash
# Checks the files of a release before anything is done with them:
#   check.sh VERSION FOLDER
# Each has to be in SHA256SUMS and to have a signature of Ream that names it,
# so that no other file, and no other version, can take its place.
set -euo pipefail
version=$1
folder=$2
root=$(realpath "$(dirname "$0")/../..")
key=$(sed -n 's/^pub const PUBLIC_KEY: &str = "\(.*\)";$/\1/p' "$root/crates/toolchain/src/self_update.rs")
[ -n "$key" ] || { echo "The public key of Ream was not found" >&2; exit 1; }
cd "$folder"
count=0
for file in *; do
    case $file in *.minisig | SHA256SUMS) continue ;; esac
    refuse() {
        echo "$file is refused: $1" >&2
        exit 1
    }
    [[ $file =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || refuse "a strange name"
    [[ $file == *"$version"* ]] || refuse "it is not of version $version"
    # Two spaces, or a space and a star for a file read as binary.
    line=$(awk -v name="$file" '$2 == name || $2 == "*" name' SHA256SUMS)
    [ "$(printf '%s' "$line" | grep -c '')" = 1 ] || refuse "it is not once in SHA256SUMS"
    sha256sum --check --strict --quiet - <<<"$line" || refuse "its checksum differs"
    signed=$(minisign -V -Q -P "$key" -m "$file") || refuse "its signature does not match"
    [ "$signed" = "file:$file" ] || refuse "its signature is for another file"
    echo "$file is right"
    count=$((count + 1))
done
[ "$count" -gt 0 ] || { echo "No files to check in $folder" >&2; exit 1; }
