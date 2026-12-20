#!/bin/sh
# Makes Rustex-VERSION-ARCH.AppImage from programs that are built already:
# appimage.sh BINARIES OUT. It holds no libraries of its own, so like the
# other packages it runs on RHEL 9, Ubuntu 22.04, Debian 12 and later.
set -eu
bin=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
arch=$(uname -m)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Fixed versions of the tools, checked against what GitHub published.
tool=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage
runtime=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch
case $arch in
x86_64)
    tool_sum=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    ;;
aarch64)
    tool_sum=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    runtime_sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
    ;;
*)
    echo "No AppImage for $arch" >&2
    exit 1
    ;;
esac
curl -fsSL --retry 3 -o "$work/appimagetool" "$tool"
curl -fsSL --retry 3 -o "$work/runtime" "$runtime"
printf '%s  %s\n' "$tool_sum" "$work/appimagetool" "$runtime_sum" "$work/runtime" | sha256sum -c --quiet
chmod +x "$work/appimagetool"

sh packaging/linux/stage.sh "$bin" "$work/staged"
dir=$work/Rustex.AppDir
cp -a "$work/staged/app" "$dir"
cp packaging/linux/rustex.desktop crates/app/icon/rustex.svg "$dir/"
cp crates/app/icon/rustex-256.png "$dir/.DirIcon"
ln -s usr/bin/rustex "$dir/AppRun"
# Without FUSE, as in a container, the tool unpacks itself first.
ARCH=$arch APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" --no-appstream \
    --runtime-file "$work/runtime" "$dir" "$out/Rustex-$version-$arch.AppImage"
ls "$out"
