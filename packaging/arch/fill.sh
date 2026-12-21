#!/bin/sh
# Writes the PKGBUILD and .SRCINFO of ream-bin for a release into OUT, from
# the tarballs of that release: fill.sh TARBALLS OUT.
set -eu
tarballs=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
sum() {
    file=$tarballs/ream-$version-linux-$1.tar.gz
    if [ -f "$file" ]; then sha256sum "$file" | cut -d ' ' -f 1; else echo SKIP; fi
}
x86=$(sum x86_64)
arm=$(sum aarch64)
sed -e "s/@VERSION@/$version/" -e "s/@SHA256_X86_64@/$x86/" -e "s/@SHA256_AARCH64@/$arm/" \
    -e '1d' packaging/arch/PKGBUILD.in >"$out/PKGBUILD"
url=https://github.com/t1sk3/ream/releases/download/v$version
cat >"$out/.SRCINFO" <<EOF
pkgbase = ream-bin
	pkgdesc = Editor for LaTeX and Typst
	pkgver = $version
	pkgrel = 1
	url = https://github.com/t1sk3/ream
	arch = x86_64
	arch = aarch64
	license = GPL-3.0-or-later
	depends = fontconfig
	depends = gcc-libs
	depends = glibc
	depends = hicolor-icon-theme
	depends = libglvnd
	depends = ttf-dejavu
	depends = libxcb
	depends = libxkbcommon
	depends = libxkbcommon-x11
	depends = vulkan-icd-loader
	depends = wayland
	optdepends = mesa: drawing without Vulkan
	optdepends = vulkan-driver: drawing with the graphics card
	optdepends = vulkan-swrast: drawing without a graphics card
	optdepends = xdg-desktop-portal: the system file dialogs
	optdepends = git: versions with Git
	optdepends = libxcrypt-compat: Biber for biblatex
	provides = ream
	provides = ream-node
	conflicts = ream
	conflicts = ream-node
	options = !strip
	options = !debug
	source_x86_64 = $url/ream-$version-linux-x86_64.tar.gz
	sha256sums_x86_64 = $x86
	source_aarch64 = $url/ream-$version-linux-aarch64.tar.gz
	sha256sums_aarch64 = $arm

pkgname = ream-bin
EOF
ls -A "$out"
