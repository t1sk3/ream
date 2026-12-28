#!/bin/bash
# Writes the three manifests of a version for winget:
#   winget.sh VERSION FILES OUT
# FILES holds both installers of that version, from fetch.sh. The schema:
# https://github.com/microsoft/winget-pkgs/tree/master/doc/manifest
set -euo pipefail
version=$1
files=$2
out=$3
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Not a version: $version" >&2; exit 1; }
schema=1.28.0
mkdir -p "$out"

top() {
    echo "# yaml-language-server: \$schema=https://aka.ms/winget-manifest.$1.$schema.schema.json"
    echo
    echo "PackageIdentifier: t1sk3.Ream"
    echo "PackageVersion: $version"
}
foot() {
    echo "ManifestType: $1"
    echo "ManifestVersion: $schema"
}

{
    top version
    echo "DefaultLocale: en-US"
    foot version
} >"$out/t1sk3.Ream.yaml"

{
    top installer
    # The ProductCode is the AppId of packaging/windows/ream.iss. By it,
    # winget sees the version that is really there, also after Ream updated
    # itself.
    cat <<EOF
InstallerType: inno
UpgradeBehavior: install
ProductCode: '{A2B4EF3B-0B94-4B2F-9045-84BB04D607B4}_is1'
FileExtensions:
- tex
- typ
Installers:
EOF
    for pair in x64:x86_64 arm64:aarch64; do
        name=Ream-$version-windows-${pair#*:}-setup.exe
        sum=$(sha256sum "$files/$name" | cut -d ' ' -f 1)
        for scope in user:CURRENTUSER machine:ALLUSERS; do
            cat <<EOF
- Architecture: ${pair%%:*}
  Scope: ${scope%%:*}
  InstallerUrl: https://github.com/t1sk3/ream/releases/download/v$version/$name
  InstallerSha256: ${sum^^}
  InstallerSwitches:
    Custom: /${scope#*:}
EOF
        done
    done
    foot installer
} >"$out/t1sk3.Ream.installer.yaml"

{
    top defaultLocale
    cat <<EOF
PackageLocale: en-US
Publisher: Ream developers
PublisherUrl: https://github.com/t1sk3
PublisherSupportUrl: https://github.com/t1sk3/ream/issues
PackageName: Ream
PackageUrl: https://github.com/t1sk3/ream
License: GPL-3.0-or-later
LicenseUrl: https://github.com/t1sk3/ream/blob/v$version/LICENSE
ShortDescription: Editor for LaTeX and Typst
Description: |-
  Ream writes LaTeX and Typst documents with a live preview, builds LaTeX
  without a TeX installation, chats with AI agents, and lets people work on a
  project together, straight between their computers.
Moniker: ream
Tags:
- editor
- latex
- tex
- typst
ReleaseNotesUrl: https://github.com/t1sk3/ream/releases/tag/v$version
EOF
    foot defaultLocale
} >"$out/t1sk3.Ream.locale.en-US.yaml"
ls "$out"
