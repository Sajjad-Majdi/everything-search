//! Adds the app icon and the version resource to RustTaskbar.exe (and RustSeekDate.exe, with its own name and
//! version) with windres (GNU toolchain), the same way as the Win Tools apps. The GNU preprocessor breaks on paths
//! with spaces, so the inputs are staged in a space-free temp folder first. On other toolchains the exes build without
//! resources.
use std::path::PathBuf;
use std::process::Command;

// Rust Seek & Date's names and version (one place for them)
#[allow(dead_code)]
mod seek {
    include!("../core/src/seekname.rs");
}

/// Compile one resource (icon + version info) and link it into the exe `bin` only.
fn resource(stage: &PathBuf, bin: &str, product: &str, v: &str) -> bool {
    let n: Vec<&str> = v.split('.').collect();
    let rc = format!(
        "1 ICON \"app.ico\"
1 VERSIONINFO
FILEVERSION {0},{1},{2},0
PRODUCTVERSION {0},{1},{2},0
BEGIN
 BLOCK \"StringFileInfo\"
 BEGIN
  BLOCK \"040904B0\"
  BEGIN
   VALUE \"CompanyName\", \"Sajjad Majdi\"
   VALUE \"FileDescription\", \"{4}\"
   VALUE \"FileVersion\", \"{3}\"
   VALUE \"ProductName\", \"{4}\"
   VALUE \"ProductVersion\", \"{3}\"
   VALUE \"LegalCopyright\", \"Copyright (c) 2026 Sajjad Majdi\"
  END
 END
 BLOCK \"VarFileInfo\"
 BEGIN
  VALUE \"Translation\", 0x409, 1200
 END
END
",
        n[0], n[1], n[2], v, product
    );
    let (rcf, obj) = (format!("{bin}.rc"), format!("{bin}_res.o"));
    std::fs::write(stage.join(&rcf), rc).unwrap();
    let ok = Command::new("windres").current_dir(stage).args(["-O", "coff", "-i", &rcf, "-o", &obj]).status().map(|s| s.success()).unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bin={bin}={}", stage.join(&obj).display());
    }
    ok
}

fn main() {
    println!("cargo:rerun-if-changed=assets/rtb.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../core/src/seekname.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        println!("cargo:warning=no icon/version resource (needs the GNU toolchain with windres)");
        return;
    }
    let stage = PathBuf::from(std::env::var("TEMP").or_else(|_| std::env::var("TMP")).unwrap_or_else(|_| ".".into())).join("rtb-res-bar");
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::copy("assets/rtb.ico", stage.join("app.ico")).unwrap();
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    if !resource(&stage, "RustTaskbar", "Rust Taskbar", &v) {
        println!("cargo:warning=windres failed: RustTaskbar.exe built without icon/version resource");
    }
    if !resource(&stage, seek::SEEK_ID, seek::SEEK_NAME, seek::SEEK_VERSION) {
        println!("cargo:warning=windres failed: {}.exe built without icon/version resource", seek::SEEK_ID);
    }
}
