#!/bin/sh
# Signs a copy of the locally built app. The original alpha archive stays intact.
set -eu
cd "$(dirname "$0")/.."
identity=${1:?Supply the Developer ID Application identity}
profile=${2:?Supply the notarytool keychain profile}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
test -n "$version" && test -d dist/SoundPad.app || { echo "Build the app with tools/pack.sh first" >&2; exit 1; }
work=$(mktemp -d dist/notary.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
app="$work/SoundPad.app"
ditto dist/SoundPad.app "$app"
codesign --force --options runtime --timestamp --sign "$identity" "$app"
codesign --verify --strict --verbose "$app"
ditto -c -k --keepParent "$app" "$work/submit.zip"
xcrun notarytool submit "$work/submit.zip" --keychain-profile "$profile" --wait
xcrun stapler staple "$app"
xcrun stapler validate "$app"
spctl --assess --type execute --verbose "$app"
out="dist/SoundPad-$version-macOS-notarized.zip"
ditto -c -k --keepParent "$app" "$work/final.zip"
mv "$work/final.zip" "$out"
shasum -a 256 "$out"
