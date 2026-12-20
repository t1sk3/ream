#!/bin/sh
# Puts the built programs and their files where a Linux package installs
# them: stage.sh BINARIES ROOT, with BINARIES the folder that holds rustex and
# rustex-node. The packages for each system are made from ROOT.
set -eu
bin=$1
root=$2
cd "$(dirname "$0")/../.."
rm -rf "$root"
install -Dm755 "$bin/rustex" "$root/app/usr/bin/rustex"
install -Dm644 packaging/linux/rustex.desktop "$root/app/usr/share/applications/rustex.desktop"
install -Dm644 crates/app/icon/rustex.svg "$root/app/usr/share/icons/hicolor/scalable/apps/rustex.svg"
install -Dm644 crates/app/icon/rustex-256.png "$root/app/usr/share/icons/hicolor/256x256/apps/rustex.png"
install -Dm755 "$bin/rustex-node" "$root/node/usr/bin/rustex-node"
mkdir -p "$root/node/usr/lib/systemd/system"
# The service waits for the user to start it, and reads the program from
# where the package put it.
{
    printf '%s\n' '# Keeps Rustex projects available. To start it now and at every boot:' \
        '#' '#   sudo systemctl enable --now rustex-node' '#   sudo cat /var/lib/rustex-node/code.txt' ''
    sed -e '1,/^$/d' -e 's|/usr/local/bin/rustex-node|/usr/bin/rustex-node|' packaging/node/rustex-node.service
} >"$root/node/usr/lib/systemd/system/rustex-node.service"
