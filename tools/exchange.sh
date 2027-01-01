#!/bin/sh
# Checks that project files go both ways between this app and the Android app, using the code of both.
# Usage: tools/exchange.sh [folder of the Android project]
set -e
cd "$(dirname "$0")/.."
android=$(cd "${1:-../SoundPad}" && pwd)
SOUNDPAD_EXCHANGE=$(mktemp -d)
export SOUNDPAD_EXCHANGE
cargo test -q --test logic exchange
(cd "$android" && ./gradlew --console=plain -q :app:testDebugUnitTest --tests '*bundles*' --rerun)
test -s "$SOUNDPAD_EXCHANGE/from-android.soundpad"
cargo test -q --test logic exchange -- --nocapture | grep "read the file from Android"
rm -r "$SOUNDPAD_EXCHANGE"
echo "Project files work in both directions"
