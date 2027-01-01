#!/bin/sh
# Builds, on a Mac, dist/SoundPad.app with a zip of it, a zip for the ROG Ally and other Windows PCs, and an archive for SteamOS.
# Needs, once:  rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-gnu && brew install mingw-w64
# SteamOS also needs Docker, running.
# Nothing here is signed with a real certificate; see the README.
set -e
cd "$(dirname "$0")/.."
export COPYFILE_DISABLE=1
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf dist
mkdir -p dist

# without this, the programs would contain the folder names of this computer
remap="--remap-path-prefix=$HOME/.cargo=cargo --remap-path-prefix=$HOME/.rustup=rustup --remap-path-prefix=$PWD=soundpad"
build() {
    RUSTFLAGS="$remap $2" cargo build --release --target "$1"
}
v3="-C target-cpu=x86-64-v3"
export MACOSX_DEPLOYMENT_TARGET=12.0
build aarch64-apple-darwin
build x86_64-apple-darwin "$v3"
app=dist/SoundPad.app/Contents
mkdir -p $app/MacOS $app/Resources
lipo -create -output $app/MacOS/SoundPad target/aarch64-apple-darwin/release/SoundPad target/x86_64-apple-darwin/release/SoundPad
strip -x $app/MacOS/SoundPad
cp assets/icon.icns assets/Roboto-LICENSE.txt assets/THIRD-PARTY.txt $app/Resources/
cat > $app/Info.plist <<X
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>SoundPad</string>
<key>CFBundleExecutable</key><string>SoundPad</string>
<key>CFBundleIdentifier</key><string>app.soundpad.desktop</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>${version%%-*}</string>
<key>CFBundleVersion</key><string>${version%%-*}</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.music</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
X
/usr/bin/xattr -cr dist/SoundPad.app
codesign --force -s - dist/SoundPad.app

/usr/bin/ditto -c -k --norsrc --keepParent dist/SoundPad.app "dist/SoundPad-$version-macOS.zip"

build x86_64-pc-windows-gnu "$v3"
mkdir dist/SoundPad
cp target/x86_64-pc-windows-gnu/release/SoundPad.exe assets/Roboto-LICENSE.txt assets/THIRD-PARTY.txt dist/SoundPad/
x86_64-w64-mingw32-strip dist/SoundPad/SoundPad.exe
(cd dist && zip -qrX "SoundPad-$version-Windows.zip" SoundPad && rm -r SoundPad)

tools/linux.sh
cp -R tools/steamos dist/SoundPad
cp target/linux/x86_64-unknown-linux-gnu/release/SoundPad assets/icon.png assets/Roboto-LICENSE.txt assets/THIRD-PARTY.txt dist/SoundPad/
chmod +x dist/SoundPad/SoundPad dist/SoundPad/install.sh
(cd dist && tar --no-xattrs --uid 0 --gid 0 --uname '' --gname '' -czf "SoundPad-$version-SteamOS.tar.gz" SoundPad && rm -r SoundPad)
(cd dist && shasum -a 256 ./SoundPad-*)
