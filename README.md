<p align="center"><img src="docs/mockups/ally-hero.jpg" alt="SoundPad's piano roll on a ROG Ally" width="100%"></p>

# SoundPad for Windows, SteamOS and Mac

The desktop version of [SoundPad for Android](https://github.com/mcalapurge/SoundPad-Android): a groovebox and small DAW for the ROG Ally, other Windows PCs, SteamOS handhelds and the Mac. It plays with a gamepad, touch, mouse or keyboard, and shares its projects with the Android app and with [SoundPad for the FM-1](https://github.com/mcalapurge/SoundPad-FM1).

> [!NOTE]
> **This project is in no way associated with Ableton, Image-Line (FL Studio), Roland, ASUS, Microsoft, Valve, Apple or any other maker of music gear, software or devices.** Names such as 303, 808, 909 and JP only describe the kind of sound.

## The SoundPad family

| | Runs on | What it is |
|---|---|---|
| **[SoundPad for Android](https://github.com/mcalapurge/SoundPad-Android)** | RG477V and other Android 14+ handhelds | The full app, for touch and built-in controls |
| **SoundPad for Windows, SteamOS and Mac** (this one) | ROG Ally and other Windows PCs, SteamOS, Linux, Mac | The full app, for gamepad, touch, mouse and keyboard |
| **[SoundPad for the FM-1](https://github.com/mcalapurge/SoundPad-FM1)** | M-VAVE FM-1 (experimental, only tested on an emulator) | A small version for the synth's own knobs and keys |

<img src="docs/mockups/family.jpg" width="100%" alt="SoundPad on a ROG Ally, an FM-1 and an RG477V">
<p align="center"><sub>3D mockup with real app screenshots. Sizes are approximate.</sub></p>

All three use the same `.soundpad` project files:

- **Android and desktop** open each other's projects complete, samples included.
- **The FM-1** takes the clips, notes, sounds and mixer. Samples, the song timeline, tape and phaser stay in the original file and are still there when the project comes back.

A change to the project format or the sound engine has to be made in all three.

## On the ROG Ally

<p align="center"><img src="docs/mockups/ally-front.png" alt="Clips on a ROG Ally, from the front" width="100%"></p>

| Pads in play mode | Next to the RG477V with [SoundPad for Android](https://github.com/mcalapurge/SoundPad-Android) |
|---|---|
| ![Pads](docs/mockups/ally-closeup.jpg) | ![ROG Ally and RG477V](docs/mockups/ally-together.jpg) |

<p align="center"><img src="docs/mockups/ally-four.jpg" alt="Song, mixer, tape and sound pages" width="100%"></p>

<sub>These are 3D mockups with real app screenshots on the screen, not photos. The handheld was modelled for this page and is not an official ASUS image.</sub>

## Screens

| | |
|---|---|
| ![Clips](docs/clips.png) | ![Song](docs/song.png) |
| ![Piano roll](docs/notes.png) | ![Steps](docs/notes-drums.png) |
| ![Sound](docs/sound.png) | ![Mixer](docs/mixer.png) |
| ![Tape](docs/tape.png) | ![Ideas](docs/ideas.png) |

Written in Rust with [egui](https://github.com/emilk/egui) for the screen and [cpal](https://github.com/RustAudio/cpal) for sound. The synth engine is a port of the Android app's C++ engine and gives the same samples, bit for bit, in 109 test scenes.

## Build from source

Install Git and [stable Rust](https://rustup.rs/). Use the native build tools for your system.

- **Windows** — Install Visual Studio Build Tools with **Desktop development with C++** and the Windows SDK.
- **macOS** — Install the Xcode command line tools with `xcode-select --install`.
- **Linux** — Install a C compiler, pkg-config and the ALSA and udev development libraries. On Debian or Ubuntu run `sudo apt install build-essential pkg-config libasound2-dev libudev-dev`.

```sh
git clone https://github.com/mcalapurge/SoundPad-Desktop.git
cd SoundPad-Desktop
cargo run --locked --release
```

Cargo builds and starts SoundPad. On later runs you can start `target/release/SoundPad` directly, or `target\release\SoundPad.exe` on Windows.

## Platform notes

**Windows, including the ROG Ally** (64-bit, processor with AVX2)

On the Ally, set the control mode in Armoury Crate to **Gamepad**. Otherwise the buttons act as mouse and keys.

It opens full screen; F11 or SETUP > Options changes that.

**SteamOS 3** on a Steam Deck, ROG Ally or other handheld, and other 64-bit Linux (processor with AVX2, glibc 2.35 or newer)

In Desktop Mode, add the compiled executable to Steam with **Games > Add a Non-Steam Game**. In Gaming Mode, choose a controller layout of the **Gamepad** kind.

File windows only open in Desktop Mode. In Gaming Mode, **Save to a file...** writes to `Music/SoundPad` without asking.

**Mac** (macOS 12 or newer, Apple silicon or Intel with AVX2)

Run the same Cargo command on Apple silicon and Intel Macs.

**What has been tested:** the Mac version on an Apple silicon Mac, and its Intel part there through Rosetta. The Windows version has only been run in Wine so far, not on real Windows or a ROG Ally. The SteamOS version has been run on Arch Linux, which SteamOS is based on, in an emulated PC: windows on X11 and Wayland, sound through PipeWire, and virtual gamepads including the one Steam adds. It has not been run on SteamOS itself or on a Steam Deck. No version has been tried with a physical gamepad or touchscreen yet. Reports are welcome.

## Moving projects between devices

SETUP > Project > **Save to a file...** writes a `.soundpad` file with the project and its samples. Open it on the other device with **Open a file...**, or drop it on the window. A sample never replaces a different one of the same name.

For the M-VAVE FM-1, the same file goes over USB with a small tool: see [SoundPad for the FM-1](https://github.com/mcalapurge/SoundPad-FM1#moving-projects).

## Controls

| | Gamepad | Keyboard |
|---|---|---|
| Move, select, back | D-pad or left stick, A, B | arrows, Enter, Esc |
| Turn a value | right stick, or A + left/right | Enter, then left/right |
| Delete or reset | X | Backspace |
| Fine, second function | Y | Shift |
| Page, track | LB RB, LT RT | Q E, 1 2 |
| Play, record | MENU, L3 | Space, R |
| Play mode | VIEW | Tab |
| Undo | R3 | Z, or Ctrl/Cmd + Z |

In play mode the gamepad plays 12 pads and the keyboard 16 (`Z`-`V`, `A`-`F`, `Q`-`R`, `1`-`4`). Every gamepad button can be changed in SETUP > Buttons. With the mouse: drag or wheel turns, double click resets, right click deletes.

## Files

Projects, samples and settings are in `%APPDATA%\SoundPad` on Windows, `~/.local/share/SoundPad` on SteamOS and `~/Library/Application Support/SoundPad` on the Mac. Exports go to `Music/SoundPad`. Set `SOUNDPAD_HOME` to use another folder.

## Project file limits

A .soundpad project can contain up to 128 WAV samples. The expanded project must fit in 256 MiB, including at most 64 MiB of JSON and 128 MiB per sample. Keep the original if a larger project needs to be split.

## Checks

Run these commands from the desktop project folder. The second and third need the [Android project](https://github.com/mcalapurge/SoundPad-Android) next to this folder, named `SoundPad`.

    cargo test                                    # sound, logic, files, and every page of the app without a window
    tools/exchange.sh                             # project files in both directions, with the Android code
    cargo run --release --example compare -- ../SoundPad/app/src/main/cpp/engine.h
    cargo run --release --example soak -- 10      # real sound output, counts dropouts
    cargo run --release --example pads -- 10      # prints what the gamepad does

GitHub runs the tests on Windows, Linux and Mac for every pull request, and compares the two engines.

## Licence

[MIT](LICENSE). Dependencies keep their own licences. See [THIRD-PARTY.txt](assets/THIRD-PARTY.txt).
