#!/bin/sh
# Makes the .rpm packages of Rustex on a system with rpmbuild, from programs
# that are built already: rpm.sh BINARIES OUT. Build on RHEL 9 or a copy of
# it, so that they also work on later Fedora and RHEL.
set -eu
bin=$(realpath "$1")
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sh packaging/linux/stage.sh "$bin" "$work/staged"
rpmbuild -bb packaging/linux/rustex.spec \
    --define "_topdir $work/rpm" \
    --define "rustex_version $version" \
    --define "staged $work/staged" \
    --define "licence $PWD/LICENSE"
mkdir -p "$out"
find "$work/rpm/RPMS" -name '*.rpm' -exec cp {} "$out" \;
ls "$out"
