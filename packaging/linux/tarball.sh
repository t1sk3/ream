#!/bin/sh
# Packs the built programs with their menu entry and icons into
# rustex-VERSION-linux-ARCH.tar.gz: tarball.sh BINARIES OUT. Unpacked into
# ~/.local or /usr/local, Rustex shows among the applications.
set -eu
bin=$(realpath "$1")
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
arch=$(uname -m)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sh packaging/linux/stage.sh "$bin" "$work/staged"
mkdir -p "$work/all" "$out"
cp -a "$work/staged/app/usr/." "$work/staged/node/usr/." "$work/all/"
install -Dm644 LICENSE "$work/all/share/licenses/rustex/LICENSE"
tar --owner=0 --group=0 -czf "$out/rustex-$version-linux-$arch.tar.gz" -C "$work/all" .
ls "$out"
