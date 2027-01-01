#!/bin/sh
# Adds SoundPad to the application menu and, on SteamOS, to the Steam library.
# It starts from this folder, so put the folder where it can stay. Run this again after moving it.
set -e
here=$(cd "$(dirname "$0")" && pwd)
apps=${XDG_DATA_HOME:-$HOME/.local/share}/applications
mkdir -p "$apps"
chmod +x "$here/SoundPad"
cat > "$apps/app.soundpad.desktop" <<X
[Desktop Entry]
Type=Application
Name=SoundPad
Comment=Groovebox and small DAW
Exec="$here/SoundPad" %f
Icon=$here/icon.png
Terminal=false
Categories=AudioVideo;Audio;Music;
StartupWMClass=app.soundpad
X
chmod +x "$apps/app.soundpad.desktop"
echo "SoundPad is in the application menu now."
if [ "$1" = "--no-steam" ]; then
    exit
elif command -v steamos-add-to-steam >/dev/null; then
    steamos-add-to-steam "$apps/app.soundpad.desktop"
    echo "Steam was asked to add it to the library too."
else
    echo "To have it in Steam: Games > Add a Non-Steam Game > SoundPad."
fi
