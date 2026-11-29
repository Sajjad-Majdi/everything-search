// Rust Seek & Date: the light edition (search on Win+F and our calendar on the Windows clock; the Windows
// taskbar itself is never changed). Every name people or Windows see comes from here: the window classes, the data
// folder, the one-copy lock, the autostart value, the setup's folder and Apps & features entry (tools\release-clock.ps1
// reads these lines and hands them to installer\rustseekdate.nsi). A new name = change these lines, plus the [[bin]]
// name in bar\Cargo.toml (it must equal SEEK_ID; the release script checks).
// Also read by bar\build.rs (include!): plain constants only.

/// What people see (Apps & features, the setup, the menu).
pub const SEEK_NAME: &str = "Rust Seek & Date";
/// The file-safe name: the exe (SEEK_ID.exe), the setup, the autostart value, the data folder, the lock and classes.
pub const SEEK_ID: &str = "RustSeekDate";
/// The install folder under %LOCALAPPDATA%\Programs.
pub const SEEK_DIR: &str = "Rust Seek & Date";
/// The Apps & features key.
pub const SEEK_APPID: &str = "com.sajjad.rustseekdate";
/// Its own version (Rust Taskbar's crates keep theirs).
pub const SEEK_VERSION: &str = "0.1.0";
