# RustPlayer

[日本語](README.md) · [Website](https://rustplayer.nolozy.com/) · [Download](https://github.com/nolozy/rustplayer/releases/latest) · [Feedback](https://rustplayer.nolozy.com/feedback)

A lightweight Windows video player for people who take notes while watching long recordings. Built with Rust, egui and libmpv. No Electron.

![RustPlayer](docs/screenshot-en.png)

## Features

- **Long recordings stay light**: a 9-hour, 14 GB MP4 is read only where it is needed
- **Nothing on top of the video in windowed mode**: controls live in the bar below and the panel on the right (in fullscreen, the bar appears only when you move the pointer to the bottom edge)
- **Timestamped notes**: `Ctrl+T` inserts the current time, and each time you write becomes a marker on the seek bar
- **Save or copy any frame**: `Ctrl+S` for a PNG, `Ctrl+Shift+S` for the clipboard
- **Frame stepping, A-B loop, 0.25x to 3x speed**
- **Subtitles and multiple audio tracks**, and a checkerboard behind transparent video
- **Japanese and English**, with no usage tracking

## Getting started

1. Download the ZIP from the [latest release](https://github.com/nolozy/rustplayer/releases/latest) and extract it anywhere
2. Open `RustPlayer.exe` and drop a video on it

Keep `RustPlayer.exe`, `libmpv-2.dll` and the `vulkan` folder together (videos won't play if you open it from inside the ZIP). Requires Windows 10 or 11 (x64).

The exe is not code-signed, so Windows may show "Windows protected your PC" the first time. Choose "More info", then "Run anyway". You can check the file against the SHA-256 listed in the release.

## Keyboard shortcuts

Press `F1` in the app for the full list.

| Key | Action |
| --- | --- |
| `Space` / `K` | Play / pause (`Ctrl+Space` while typing) |
| `←` / `→`, `J` / `L` | Skip, move 10 seconds |
| `,` / `.` | Previous / next frame |
| `↑` / `↓`, `M` | Volume, mute |
| `[` / `]`, `1` | Speed, back to normal speed |
| `A` / `B` / `R` | Loop start / end / clear |
| `Alt+←` / `Alt+→` | Previous / next video |
| `Tab` | Open or close the notes panel |
| `Ctrl+T` | Insert the current time |
| `N` / `Shift+N` | Next / previous marker |
| `F11` / double-click | Fullscreen (`Esc` to exit) |
| `Ctrl+I` | Media info |

## Network use

RustPlayer only contacts GitHub, to check for updates and to download one when you choose to install it. The startup check can be turned off in the `•••` menu.

## Building from source

You need:

- [Rust](https://rustup.rs/) with `stable-x86_64-pc-windows-gnullvm`
- LLVM-MinGW (`winget install MartinStorsjo.LLVM-MinGW.UCRT`)

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnullvm
rustup override set stable-x86_64-pc-windows-gnullvm
.\setup_mpv.ps1   # downloads libmpv-2.dll and the Vulkan runtime (first time only)
.\build.ps1       # builds RustPlayer.exe
```

Run the tests with `cargo test`. Set `RUSTPLAYER_TEST_LONG_MP4` to a recording of several hours to include the long-file check.

`cargo build --features uitest` adds a scripted UI driver, controlled by `RUSTPLAYER_UITEST` (the script) and `RUSTPLAYER_UITEST_OUT` (the output folder). It is never part of a release.

## Feedback

RustPlayer is developed by one person, and GitHub issues and pull requests are not accepted. Please send bug reports and requests through the [feedback page](https://rustplayer.nolozy.com/feedback).

## License

[GNU General Public License v3.0](LICENSE)

Licenses of bundled components, including libmpv, are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
