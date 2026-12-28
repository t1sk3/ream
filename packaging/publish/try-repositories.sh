#!/bin/bash
# Makes the apt and dnf repositories with a throwaway key, serves them on
# this computer, and installs and upgrades from them in clean containers:
#   try-repositories.sh RELEASES WORK [SYSTEM...]
# RELEASES has a folder for each version, from fetch.sh; WORK is a new folder.
# Needs podman or docker, and python3; everything else is in containers.
set -euo pipefail
root=$(realpath "$(dirname "$0")/../..")
releases=$(realpath "$1")
mkdir "$2"
work=$(realpath "$2")
shift 2
systems=("$@")
[ $# -gt 0 ] || systems=(ubuntu:22.04 ubuntu:24.04 debian:12 debian:13 fedora:latest rockylinux:9)
run=$(command -v podman || command -v docker)
mapfile -t versions < <(ls "$releases" | sort -rV)
port=${PORT:-8765}
url=http://localhost:$port

"$run" run --rm -v "$root:/ream:ro,z" -v "$releases:/releases:ro,z" -v "$work:/work:z" \
    -e URL="$url" -e OWNER="$(id -u):$(id -g)" -e ROOTLESS="$([[ $run == *podman ]] && echo yes)" \
    ubuntu:24.04 bash -euo pipefail -c '
        apt-get update -qq
        apt-get install -yqq apt-utils createrepo-c gnupg minisign rpm >/dev/null
        /ream/packaging/publish/tests.sh /releases
        export GNUPGHOME=$(mktemp -d)
        gpg --batch --quiet --passphrase "" --quick-generate-key "Throwaway key" rsa4096 sign never
        # Packages are signed with the time of the key and a second. Were that
        # now, gpg would let its clock run on, and the bytes would differ.
        sleep 2
        /ream/packaging/publish/repositories.sh /releases /work/site "$URL"
        # Again, as when the workflow is started again: the packages have to
        # be the same to the last byte.
        /ream/packaging/publish/repositories.sh /releases /work/again "$URL"
        for part in apt/pool rpm/x86_64 rpm/aarch64; do
            diff -r --exclude=repodata "/work/site/$part" "/work/again/$part"
        done
        rm -r /work/again
        echo "Made again, the packages are the same"
        [ "$ROOTLESS" = yes ] || chown -R "$OWNER" /work'

python3 -m http.server --bind 127.0.0.1 --directory "$work/site" "$port" >"$work/server.log" 2>&1 &
server=$!
trap 'kill $server' EXIT
sleep 1

declare -A running
for system in "${systems[@]}"; do
    "$run" run --rm --network host -v "$root/packaging/publish:/publish:ro,z" -e TRIES=1 "$system" \
        sh /publish/try-linux.sh "$url" "${versions[0]}" "${versions[1]:-}" >"$work/${system//[:\/]/-}.log" 2>&1 &
    running[$system]=$!
done
failed=0
for system in "${systems[@]}"; do
    if wait "${running[$system]}"; then
        echo "$system: installed and upgraded: $(grep -x 'ream [0-9.]*' "$work/${system//[:\/]/-}.log" | xargs)"
    else
        echo "$system: FAILED"
        tail -n 40 "$work/${system//[:\/]/-}.log"
        failed=1
    fi
done
exit $failed
