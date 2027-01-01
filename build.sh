#!/usr/bin/env bash
# Makes the finished RunePlanner.exe in dist/. Needs Git Bash and Rust (the releases use 1.101.0, x86_64-pc-windows-gnu).
# No paths of the building PC get into the program, then its icon and version details are added.
set -euo pipefail
cd "$(dirname "$0")"
out="${CARGO_TARGET_DIR:-target}/release"
home="$(cygpath -w "${CARGO_HOME:-$USERPROFILE/.cargo}")"
# these replace the flags in .cargo/config.toml; every CPU since about 2015 has what x86-64-v3 needs (AVX2)
export CARGO_ENCODED_RUSTFLAGS="-Ctarget-cpu=x86-64-v3"$'\x1f'"-Clink-self-contained=yes"$'\x1f'"--remap-path-prefix=$home=cargo"
cargo build --release --locked
mkdir -p dist
cp "$out/RunePlanner.exe" dist/
sha256sum dist/RunePlanner.exe | sed 's/$/ (before icon and version)/'
"$out/check.exe" stamp dist/RunePlanner.exe
"$out/check.exe" icon dist/icon.ico
"$out/check.exe" synth dist/test-picture.png
sha256sum dist/RunePlanner.exe
