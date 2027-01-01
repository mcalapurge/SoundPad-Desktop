# Builds for 64-bit PCs with Linux. Debian 12 is older than any SteamOS 3.5 or newer, so the program starts there too.
FROM rust:1-bookworm
RUN dpkg --add-architecture amd64 && apt-get update \
 && apt-get install -y --no-install-recommends gcc-x86-64-linux-gnu libc6-dev-amd64-cross pkg-config libasound2-dev:amd64 libudev-dev:amd64 \
 && rustup target add x86_64-unknown-linux-gnu
ENV PKG_CONFIG_ALLOW_CROSS=1 \
    PKG_CONFIG_LIBDIR=/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_DIR=/src/target/linux
WORKDIR /src
