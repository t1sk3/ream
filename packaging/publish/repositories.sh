#!/bin/bash
# Makes the apt and dnf repositories, as a folder that is the whole website:
#   repositories.sh RELEASES SITE URL
# RELEASES has a folder for each version, with its .deb and .rpm files, which
# fetch.sh downloaded and checked. URL is where SITE will be. The GPG key is
# the only secret key in GNUPGHOME. Needs apt-utils, createrepo-c, gpg and rpm.
set -euo pipefail
releases=$(realpath "$1")
site=$2
url=${3%/}
# GitHub Pages allows 1 GB. The newest versions that fit are kept.
limit=${LIMIT:-950000000}
[[ $url =~ ^https?://[A-Za-z0-9./:_-]+$ ]] || { echo "Not an address: $url" >&2; exit 1; }
if [ -e "$site" ] && [ -n "$(ls -A "$site")" ]; then
    echo "$site is not empty" >&2
    exit 1
fi
mkdir -p "$site"
site=$(realpath "$site")

secret=$(gpg --batch --list-secret-keys --with-colons)
key=$(awk -F: '$1 == "sec" { sec = 1 } $1 == "fpr" && sec { print $10; sec = 0 }' <<<"$secret")
made=$(awk -F: '$1 == "sec" { print $6 }' <<<"$secret")
[[ $key =~ ^[0-9A-F]{40}$ ]] || { echo "There has to be one GPG key, without another beside it" >&2; exit 1; }

mapfile -t versions < <(ls "$releases" | sort -rV)
used=0
kept=()
for version in "${versions[@]}"; do
    size=$(cat "$releases/$version"/*.deb "$releases/$version"/*.rpm | wc -c)
    [ $((used + size)) -le "$limit" ] || break
    used=$((used + size))
    kept+=("$version")
done
echo "Keeping ${kept[*]:-nothing}, $((used / 1000000)) MB"
[ ${#kept[@]} -gt 0 ] || { echo "The newest version alone is too large for GitHub Pages" >&2; exit 1; }
if [ ${#kept[@]} -lt 2 ] && [ ${#versions[@]} -gt 1 ]; then
    echo "::warning::Only one version fits into the repositories"
fi

mkdir -p "$site/apt/pool" "$site/rpm/x86_64" "$site/rpm/aarch64"
for version in "${kept[@]}"; do
    # All four, so that nobody is left behind without a word.
    for name in ream ream-node; do
        for arch in amd64 arm64; do
            cp "$releases/$version/${name}_${version}_$arch.deb" "$site/apt/pool/"
        done
        for arch in x86_64 aarch64; do
            cp "$releases/$version/$name-$version"-*."$arch.rpm" "$site/rpm/$arch/"
        done
    done
done

# dnf checks a signature inside each package. It is made with the time at
# which the package was built, so that the same package gets the same bytes in
# each run: a computer that still has the list of before could otherwise not
# download it. No signature can be older than its key.
while IFS= read -r file; do
    built=$(rpm -qp --nosignature --queryformat '%{BUILDTIME}' "$file")
    [ "$built" -gt "$made" ] || built=$((made + 1))
    time=$(date -u -d "@$built" +%Y%m%dT%H%M%S)
    rpmsign --addsign --define "__gpg $(command -v gpg)" --define "_gpg_name $key" --define "_gpg_digest_algo sha256" \
        --define "_gpg_sign_cmd_extra_args --batch --faked-system-time $time!" "$file" >/dev/null
done < <(find "$site/rpm" -name '*.rpm')

gpg --batch --armor --export "$key" >"$site/ream.asc"

cd "$site/apt"
for arch in amd64 arm64; do
    list=dists/stable/main/binary-$arch
    mkdir -p "$list"
    apt-ftparchive --arch "$arch" packages pool >"$list/Packages"
    gzip -9nk "$list/Packages"
    # Under names that hold their checksum, so that a list never goes with
    # another Release than its own.
    mkdir -p "$list/by-hash/SHA256"
    for file in "$list"/Packages*; do
        cp "$file" "$list/by-hash/SHA256/$(sha256sum "$file" | cut -d ' ' -f 1)"
    done
done
release=$(mktemp)
apt-ftparchive -o APT::FTPArchive::Release::Origin=Ream -o APT::FTPArchive::Release::Label=Ream \
    -o APT::FTPArchive::Release::Suite=stable -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Architectures="amd64 arm64" -o APT::FTPArchive::Release::Components=main \
    -o APT::FTPArchive::Release::Acquire-By-Hash=yes \
    release dists/stable >"$release"
mv "$release" dists/stable/Release
chmod 644 dists/stable/Release
gpg --batch --yes --local-user "$key" --digest-algo SHA512 --clearsign -o dists/stable/InRelease dists/stable/Release
gpg --batch --yes --local-user "$key" --digest-algo SHA512 --armor --detach-sign -o dists/stable/Release.gpg dists/stable/Release

for arch in x86_64 aarch64; do
    createrepo_c --quiet "$site/rpm/$arch"
    gpg --batch --yes --local-user "$key" --armor --detach-sign "$site/rpm/$arch/repodata/repomd.xml"
done

# The one file that adds the repository, with the key in it.
{
    echo "# Ream, https://github.com/t1sk3/ream"
    echo "Types: deb"
    echo "URIs: $url/apt"
    echo "Suites: stable"
    echo "Components: main"
    echo "Signed-By:"
    sed -e 's/^$/./' -e 's/^/ /' "$site/ream.asc"
} >"$site/ream.sources"
cat >"$site/ream.repo" <<EOF
# Ream, https://github.com/t1sk3/ream
[ream]
name=Ream
baseurl=$url/rpm/\$basearch
enabled=1
gpgcheck=1
gpgkey=$url/ream.asc
metadata_expire=6h
EOF
cat >"$site/index.html" <<EOF
<!DOCTYPE html>
<html lang="en">
<meta charset="utf-8">
<title>Ream for apt and dnf</title>
<p>The packages of <a href="https://github.com/t1sk3/ream">Ream</a> for apt and dnf.
The <a href="https://github.com/t1sk3/ream/blob/master/docs/guide.md#linux">guide</a> shows how to add them.</p>
</html>
EOF
total=$(find "$site" -type f -printf '%s\n' | awk '{ sum += $1 } END { print sum }')
echo "The site is $((total / 1000000)) MB, signed with $key"
[ "$total" -le 1000000000 ] || { echo "That is more than GitHub Pages allows" >&2; exit 1; }
