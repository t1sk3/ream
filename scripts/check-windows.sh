#!/usr/bin/env bash
# Checks from Linux or macOS that everything compiles for Windows. Only the
# types: C code in dependencies is not compiled, and nothing is linked or run.
set -euo pipefail
cd "$(dirname "$0")/.."

tools=$(mktemp -d)
trap 'rm -rf "$tools"' EXIT
# Takes the place of the compiler for C and writes empty files.
cat > "$tools/clang-cl" <<'STUB'
#!/usr/bin/env bash
while [ $# -gt 0 ]; do
    case "$1" in
        -Fo | /Fo | -o) shift; : > "$1" ;;
        -Fo* | /Fo*) : > "${1:3}" ;;
        -out:* | -OUT:* | /out:* | /OUT:*) : > "${1:5}" ;;
    esac
    shift
done
STUB
chmod +x "$tools/clang-cl"
cp "$tools/clang-cl" "$tools/llvm-lib"
cp "$tools/clang-cl" "$tools/llvm-rc"

target=x86_64-pc-windows-msvc
rustup target add "$target"
export PATH="$tools:$PATH"
export CC_x86_64_pc_windows_msvc="$tools/clang-cl"
export CXX_x86_64_pc_windows_msvc="$tools/clang-cl"
export AR_x86_64_pc_windows_msvc="$tools/llvm-lib"
# Apart from real builds, which must not find the empty files.
export CARGO_TARGET_DIR=target/check-windows
cargo clippy --workspace --all-targets --locked --target "$target" "$@" -- -D warnings
