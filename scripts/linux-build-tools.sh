#!/bin/sh
# Installs what a build needs in a fresh AlmaLinux 9 container, as root.
set -eu
dnf install -y 'dnf-command(config-manager)'
dnf config-manager --set-enabled crb
dnf install -y gcc gcc-c++ make cmake git tar gzip fontconfig-devel libxcb-devel \
    libxkbcommon-devel libxkbcommon-x11-devel wayland-devel
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs |
    sh -s -- -y --profile minimal --default-toolchain none
