#!/bin/sh
# Makes Rustex.app and Rustex-VERSION-macos.dmg on a Mac, from programs that
# are built already: bundle.sh BINARIES OUT. Without a paid certificate the
# app is only signed for this computer, so macOS asks before opening it.
set -eu
bin=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

app=$work/disk/Rustex.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin/rustex" "$bin/rustex-node" "$app/Contents/MacOS/"
cp crates/app/icon/rustex.icns "$app/Contents/Resources/"
cp LICENSE "$app/Contents/Resources/"
sed "s/@VERSION@/$version/" packaging/macos/Info.plist >"$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --deep --sign - "$app"

ln -s /Applications "$work/disk/Applications"
rm -f "$out/Rustex-$version-macos.dmg"
hdiutil create -volname Rustex -srcfolder "$work/disk" -fs HFS+ -format UDZO \
    "$out/Rustex-$version-macos.dmg"
ls "$out"
