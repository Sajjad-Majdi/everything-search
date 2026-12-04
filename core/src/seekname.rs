// Everything Search (was "Rust Seek & Date" up to 0.1.0): search on Win+F and our calendar on the Windows clock; the
// Windows taskbar itself is never changed. Every name people or Windows see comes from here: the window classes, the
// data folder, the one-copy lock, the autostart value, the setup's folder and Apps & features entry (tools\release.ps1
// reads these lines and hands them to installer\everythingsearch.nsi). A new name = change these lines, plus the
// [[bin]] name in bar\Cargo.toml (it must equal SEEK_ID; the release script checks), and move the old names to the
// SEEK_OLD_* lines so the setup and the app take the old install over.
// Also read by bar\build.rs (include!): plain constants only.

/// What people see (Apps & features, the setup, the menu). Sajjad, 2026-12-02: Â«Ø§Ø³Ù… seek and date Ø±Ùˆ Ú©Ù† Everything SearchÂ».
pub const SEEK_NAME: &str = "Everything Search";
/// The file-safe name: the exe (SEEK_ID.exe), the setup, the autostart value, the data folder, the lock and classes.
pub const SEEK_ID: &str = "EverythingSearch";
/// The install folder under %LOCALAPPDATA%\Programs.
pub const SEEK_DIR: &str = "Everything Search";
/// The Apps & features key.
pub const SEEK_APPID: &str = "com.sm.everythingsearch";
/// Its own version (Rust Taskbar's crates keep theirs).
pub const SEEK_VERSION: &str = "0.2.3";

/// The names before the rename: the setup removes that install (shortcut, autostart, Apps & features entry, files)
/// and the app moves its data folder (settings, history, AI sign-in) to the new one on its first start.
pub const SEEK_OLD_NAME: &str = "Rust Seek & Date";
pub const SEEK_OLD_ID: &str = "RustSeekDate";
pub const SEEK_OLD_DIR: &str = "Rust Seek & Date";
pub const SEEK_OLD_APPID: &str = "com.sajjad.rustseekdate";
