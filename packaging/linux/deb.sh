#!/bin/sh
# Makes the .deb packages of Rustex on Debian or Ubuntu with dpkg-dev, from
# programs that are built already: deb.sh BINARIES OUT. The libraries the
# programs link to have to be installed, so that their packages are known:
#   apt-get install dpkg-dev libxcb1 libxkbcommon0 libxkbcommon-x11-0
set -eu
bin=$(realpath "$1")
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
arch=$(dpkg --print-architecture)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sh packaging/linux/stage.sh "$bin" "$work/staged"
licence=$PWD/LICENSE

# The libraries a program links to, as Debian packages.
depends_of() {
    mkdir -p "$work/shlibs/debian"
    printf 'Source: rustex\n\nPackage: rustex\nArchitecture: any\n' >"$work/shlibs/debian/control"
    found=$(cd "$work/shlibs" && dpkg-shlibdeps -O "$1")
    echo "$found" | sed -n 's/^shlibs:Depends=//p'
}

# package NAME DEPENDS RECOMMENDS DESCRIPTION
package() {
    root=$work/staged/$1
    name=$2
    mkdir -p "$root/DEBIAN" "$root/usr/share/doc/$name"
    cp "$licence" "$root/usr/share/doc/$name/copyright"
    size=$(du -sk --exclude=DEBIAN "$root" | cut -f 1)
    {
        echo "Package: $name"
        echo "Version: $version"
        echo "Architecture: $arch"
        echo "Maintainer: Rustex developers"
        echo "Installed-Size: $size"
        echo "Depends: $3"
        [ -z "$4" ] || echo "Recommends: $4"
        echo "Section: $6"
        echo "Priority: optional"
        echo "Description: $5"
    } >"$root/DEBIAN/control"
    mkdir -p "$out"
    dpkg-deb --root-owner-group --build "$root" "$out/${name}_${version}_$arch.deb"
}

app=$(depends_of "$work/staged/app/usr/bin/rustex") || exit 1
node=$(depends_of "$work/staged/node/usr/bin/rustex-node") || exit 1
# Loaded while running, so dpkg-shlibdeps does not see them.
package app rustex "$app, fonts-dejavu-core, hicolor-icon-theme, libegl1, libvulkan1, libwayland-client0" \
    "libegl-mesa0, mesa-vulkan-drivers, xdg-desktop-portal" \
    "Editor for LaTeX and Typst
 Rustex writes LaTeX and Typst documents with a live preview, builds LaTeX
 without a TeX installation, chats with AI agents, and lets people work on a
 project together, straight between their computers." editors
package node rustex-node "$node" "" \
    "Server that keeps Rustex projects available
 rustex-node keeps Rustex projects available when nobody who works on them is
 online, on a Raspberry Pi, a NAS or a rented server." net
ls "$out"
