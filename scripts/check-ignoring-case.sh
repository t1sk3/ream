#!/bin/sh
# Runs the tests of crates/collab on a disk where `a.tex` and `A.tex` are the
# same file, as on macOS and Windows. Needs Linux 6.13 or newer, but no root:
# the disk is in memory and only these tests see it.
# Arguments go to cargo, such as -j4.
set -eu
cd "$(dirname "$0")/.."
cargo test -p rustex-collab --lib --locked --no-run "$@"
folder=$(mktemp -d)
trap 'rmdir "$folder"' EXIT
unshare -Urm sh -euc '
    folder=$1
    shift
    mount -t tmpfs -o casefold tmpfs "$folder"
    mkdir "$folder/t"
    chattr +F "$folder/t"
    touch "$folder/t/a"
    test -e "$folder/t/A"
    TMPDIR="$folder/t" cargo test -p rustex-collab --lib --locked "$@"
' sh "$folder" "$@"
