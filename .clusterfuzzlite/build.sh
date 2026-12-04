#!/usr/bin/env bash
# Builds the fuzz targets of fuzz/ into $OUT, in the image of .clusterfuzzlite/Dockerfile
set -euo pipefail
cd "$SRC/pals"

# Same Rust as everywhere else (rust-toolchain.toml); RUSTC_BOOTSTRAP lets it take the -Z flags of
# the sanitizers, which only a nightly accepts otherwise
unset RUSTUP_TOOLCHAIN
export RUSTC_BOOTSTRAP=1 SQLX_OFFLINE=true
cargo fuzz build --release --debug-assertions

for target in $(cargo fuzz list); do
  cp "fuzz/target/x86_64-unknown-linux-gnu/release/$target" "$OUT/"
done
