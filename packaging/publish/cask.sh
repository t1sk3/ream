#!/bin/bash
# Prints the Homebrew cask of a version: cask.sh VERSION SHA256, with the
# checksum of Ream-VERSION-macos.dmg.
set -euo pipefail
version=$1
sum=$2
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Not a version: $version" >&2; exit 1; }
[[ $sum =~ ^[0-9a-f]{64}$ ]] || { echo "Not a SHA-256 checksum: $sum" >&2; exit 1; }
cat <<EOF
# Written by packaging/publish/cask.sh of https://github.com/t1sk3/ream for
# each release. A change made here is lost with the next one.
cask "ream" do
  version "$version"
  sha256 "$sum"

  url "https://github.com/t1sk3/ream/releases/download/v#{version}/Ream-#{version}-macos.dmg"
  name "Ream"
  desc "Editor for LaTeX and Typst"
  homepage "https://github.com/t1sk3/ream"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on macos: :big_sur

  app "Ream.app"
  binary "#{appdir}/Ream.app/Contents/MacOS/ream"
  binary "#{appdir}/Ream.app/Contents/MacOS/ream-node"

  caveats <<~EOS
    Ream is not signed with a paid certificate, so macOS refuses to open it
    the first time. Try once, then choose "Open Anyway" in System Settings,
    under "Privacy & Security".
  EOS
end
EOF
