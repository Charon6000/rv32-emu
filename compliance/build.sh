#!/usr/bin/env bash
# Builds the official riscv-tests rv32ui programs into ELF files that
# `cargo test --test riscv_tests` (or `rvemu run`) can execute.
#
#   compliance/build.sh [OUT_DIR]        default OUT_DIR: target/riscv-tests
#
# Environment:
#   RISCV_TESTS_SRC   use this existing riscv-tests checkout instead of
#                     fetching the pinned revision from GitHub
#   CC                compiler command (default: clang --target=riscv32-unknown-elf;
#                     with clang the linker is lld)
#
# The tests are assembled with our own minimal environment header
# (compliance/env/riscv_test.h), because the upstream one needs CSRs and
# privilege modes that this emulator does not implement.

set -euo pipefail

# Pinned so that results are reproducible.
REV=43127247b7c94e73101e0b00f39b4ed5ef384311
URL=https://github.com/riscv-software-src/riscv-tests

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
out=$(realpath -m "${1:-$here/../target/riscv-tests}")
build=$out/build

if [ -n "${RISCV_TESTS_SRC:-}" ]; then
    src=$(realpath "$RISCV_TESTS_SRC")
else
    src=$out/riscv-tests
    if [ ! -d "$src/.git" ]; then
        mkdir -p "$src"
        git init -q "$src"
        git -C "$src" remote add origin "$URL"
    fi
    if [ "$(git -C "$src" rev-parse -q --verify HEAD 2>/dev/null || true)" != "$REV" ]; then
        echo "fetching riscv-tests $REV"
        git -C "$src" fetch -q --depth 1 origin "$REV"
        git -C "$src" checkout -q FETCH_HEAD
    fi
fi

CC=${CC:-clang --target=riscv32-unknown-elf}
case "$CC" in
    clang*) LINK_FLAGS="-fuse-ld=lld" ;;
    *)      LINK_FLAGS="" ;;
esac

# rv32i plus Zifencei: fence_i.S uses `fence.i`. No M, no C.
CFLAGS="-march=rv32i_zifencei -mabi=ilp32 -mno-relax -static -nostdlib"
CFLAGS="$CFLAGS -I$here/env -I$src/isa/macros/scalar -T$here/link.ld $LINK_FLAGS"

rm -rf "$build"
mkdir -p "$build"

count=0
for source in "$src"/isa/rv32ui/*.S; do
    name=$(basename "$source" .S)
    # shellcheck disable=SC2086  # CC and CFLAGS are intentionally word-split
    $CC $CFLAGS "$source" -o "$build/rv32ui-$name.elf"
    count=$((count + 1))
done

echo "built $count rv32ui tests in $build"
