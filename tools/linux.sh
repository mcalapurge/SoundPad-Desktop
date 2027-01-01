#!/bin/sh
# Builds the SteamOS program in Docker: target/linux/x86_64-unknown-linux-gnu/release/SoundPad. Extra arguments go to cargo.
set -e
cd "$(dirname "$0")/.."
docker build -q -t soundpad-linux - < tools/linux.Dockerfile
docker run --rm -v "$PWD:/src" -v soundpad-cargo:/usr/local/cargo/registry \
    -e RUSTFLAGS="-C target-cpu=x86-64-v3 -C strip=symbols --remap-path-prefix=/usr/local/cargo=cargo --remap-path-prefix=/src=soundpad" \
    soundpad-linux cargo build --release --locked --target x86_64-unknown-linux-gnu "$@"
