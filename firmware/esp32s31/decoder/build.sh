#!/bin/sh
# Scope freestanding headers and the S31 float ABI to this opt-in build only.
set -eu
cd "$(dirname "$0")/.."
export CC_riscv32imafc_unknown_none_elf=clang
export AR_riscv32imafc_unknown_none_elf=llvm-ar
export CFLAGS_riscv32imafc_unknown_none_elf="--target=riscv32-none-elf -march=rv32imafc -mabi=ilp32f -ffreestanding -DNDEBUG -DXXH_NO_STDLIB -DZSTD_STRIP_ERROR_STRINGS -I$PWD/decoder/include"
if [ "${1:-}" = flash-library ]; then
    shift
    exec cargo build --locked --release --features flash-library "$@"
fi
exec cargo build --locked --release --example catalog --features article-bench "$@"
