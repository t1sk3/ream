#!/bin/bash
# Installs Ream from its Homebrew tap, as the guide tells people to, and
# upgrades it from the version before, if the tap ever had one:
#   try-macos.sh TAP VERSION [ADDRESS]
# TAP is such as t1sk3/tap; ADDRESS is where it is, if not on GitHub.
# For a Mac that may be changed, such as those of CI.
set -euo pipefail
tap=$1
version=$2
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1
app=/Applications/Ream.app

is() {
    found=$("$(brew --prefix)/bin/ream" --version)
    echo "$found"
    [ "$found" = "ream $1" ] || { echo "expected version $1" >&2; exit 1; }
    "$(brew --prefix)/bin/ream-node" --version
    [ "$(defaults read "$app/Contents/Info" CFBundleShortVersionString)" = "$1" ]
}

brew tap "$tap" ${3:+"$3"}
folder=$(brew --repository "$tap")
cask=Casks/ream.rb
grep -qF "version \"$version\"" "$folder/$cask" || { echo "The tap does not offer $version" >&2; exit 1; }
previous=
for commit in $(git -C "$folder" log --format=%H -- "$cask"); do
    there=$(git -C "$folder" show "$commit:$cask" | sed -n 's/^  version "\(.*\)"$/\1/p')
    if [ "$there" != "$version" ]; then
        previous=$there
        break
    fi
done
if [ -n "$previous" ]; then
    git -C "$folder" show "$commit:$cask" >"$folder/$cask"
    brew install --cask "$tap/ream"
    is "$previous"
    git -C "$folder" checkout -q -- "$cask"
    # Named, a cask is always upgraded; what matters is that it is also
    # found without that, though it says that it updates itself.
    brew outdated --cask | grep -E '(^|/)ream( |$)'
    brew upgrade --cask "$tap/ream"
else
    brew install --cask "$tap/ream"
fi
is "$version"
if brew outdated --cask | grep -E '(^|/)ream( |$)'; then
    echo "Homebrew still wants to upgrade Ream" >&2
    exit 1
fi
