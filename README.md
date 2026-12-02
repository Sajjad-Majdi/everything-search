# Everything Search

A light Windows 11 add-on, written in Rust with plain Win32 and Direct2D (no web view). The Windows taskbar stays as
it is; Everything Search only adds:

- **its own clock over the Windows tray clock**: 24-hour time and the Jalali (Persian) date;
- **a calendar** that opens with a click on that clock;
- **a search page on Win+F**: apps, files (through [Everything](https://www.voidtools.com/) by voidtools, if
  installed) and every Windows settings page and dialog (in English or Persian), with an optional "Ask AI".

It was called "Rust Seek & Date" up to 0.1.0; the new setup replaces that install and keeps its settings. It is not
made by or tied to voidtools; it only uses their Everything for the file index.

Its pages follow the Windows taskbar theme (light or dark) and the Windows accent color.

It is the light edition of [Rust Taskbar](https://github.com/Sajjad-Majdi/rust-taskbar) and shares its code
(`core` and the drawing code in `bar`); it never installs, starts or changes Rust Taskbar.

## Setup

Run `EverythingSearch-<version>-setup.exe`. It installs for the current user only, in
`%LOCALAPPDATA%\Programs\Everything Search`, starts with Windows (with Win+F) and adds a Start menu shortcut; the app
itself needs no administrator rights. When Everything is missing, the setup also installs it (Windows asks for
administrator rights for that step only).

Uninstall from Settings > Apps > Installed apps > Everything Search. Your data in `%LOCALAPPDATA%\EverythingSearch` is
kept.

Command line: `EverythingSearch.exe [--win-f] [--data DIR]`, `EverythingSearch.exe --quit` (the running copy quits).

## Build from source

Windows 10/11, Rust (stable, GNU toolchain for the icon and version resource):

```
cd "Source Code"
cargo build --release -p rustbar --bin EverythingSearch
```

The shared `core` crate also holds Rust Taskbar's AI-wallpaper client, which reads `worker/app-token.txt` at build
time; that file is not in git, so create an empty one first.

The setup: `powershell -File tools\release.ps1` (needs NSIS and the signed Everything setup in
`installer\third-party\`). It writes `EverythingSearch-<version>-setup.exe` to `..\Executables`. Every name and the version
come from `core/src/seekname.rs`.

Written in Rust. Not affiliated with or endorsed by the Rust Project or the Rust Foundation.
Third-party notices: `installer/LICENSES.txt`.
