#!/bin/sh
# Installs Ream from its apt or dnf repository, as the guide tells people to,
# in a clean container, and upgrades it:
#   try-linux.sh URL VERSION [PREVIOUS]
# URL is where the repositories are; VERSION is the newest there.
set -eu
url=${1%/}
version=$2
previous=${3:-}

is() {
    found=$(ream --version)
    echo "$found"
    [ "$found" = "ream $1" ] || { echo "expected version $1" >&2; exit 1; }
    ream-node --help >/dev/null
}

if command -v apt-get >/dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -q
    apt-get install -yq ca-certificates wget
    wget -nv -O /etc/apt/sources.list.d/ream.sources "$url/ream.sources"
    offers() { apt-get update -q && apt-cache policy ream | grep -qF "Candidate: $version"; }
    install() { apt-get install -yq "ream=$1" "ream-node=$1"; }
    upgrade() { apt-get upgrade -yq; }
else
    curl -fsSL -o /etc/yum.repos.d/ream.repo "$url/ream.repo"
    offers() { dnf -y --refresh --repo ream list --available ream | grep -qF "$version-"; }
    install() { dnf install -y "ream-$1" "ream-node-$1"; }
    upgrade() { dnf upgrade -y ream ream-node; }
fi

# GitHub Pages can show the site of before for some minutes.
tries=0
until offers; do
    tries=$((tries + 1))
    [ "$tries" -lt "${TRIES:-20}" ] || { echo "$url does not offer $version" >&2; exit 1; }
    sleep 60
done

if [ -n "$previous" ]; then
    install "$previous"
    is "$previous"
    upgrade
else
    install "$version"
fi
is "$version"
