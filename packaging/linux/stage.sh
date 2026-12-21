#!/bin/sh
# Puts the built programs and their files where a Linux package installs
# them: stage.sh BINARIES ROOT, with BINARIES the folder that holds ream and
# ream-node. The packages for each system are made from ROOT.
set -eu
bin=$1
root=$2
cd "$(dirname "$0")/../.."
rm -rf "$root"
install -Dm755 "$bin/ream" "$root/app/usr/bin/ream"
install -Dm644 packaging/linux/ream.desktop "$root/app/usr/share/applications/ream.desktop"
install -Dm644 crates/app/icon/ream.svg "$root/app/usr/share/icons/hicolor/scalable/apps/ream.svg"
install -Dm644 crates/app/icon/ream-256.png "$root/app/usr/share/icons/hicolor/256x256/apps/ream.png"
install -Dm755 "$bin/ream-node" "$root/node/usr/bin/ream-node"
mkdir -p "$root/node/usr/lib/systemd/system"
# The service waits for the user to start it, and reads the program from
# where the package put it.
{
    printf '%s\n' '# Keeps Ream projects available. To start it now and at every boot:' \
        '#' '#   sudo systemctl enable --now ream-node' '#   sudo cat /var/lib/ream-node/code.txt' ''
    sed -e '1,/^$/d' -e 's|/usr/local/bin/ream-node|/usr/bin/ream-node|' packaging/node/ream-node.service
} >"$root/node/usr/lib/systemd/system/ream-node.service"
