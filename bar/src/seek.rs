//! EverythingSearch.exe: Everything Search (was Rust Seek & Date), the light edition of Rust Taskbar. The Windows
//! taskbar stays as it is; our clock sits over its clock (24-hour time, Jalali date), a click opens our calendar,
//! Win+F our search.
//!
//! Run:      EverythingSearch.exe [--win-f] [--data DIR] [--quit-after SECS]
//!           --win-f takes Win+F (the autostart value has it; tests never pass it).
//!           --test-tray: a made-up taskbar of our own (a hidden test desktop only; RSD_SELFTEST=1 runs the self-test).
//! Quit:     EverythingSearch.exe --quit   (the running copy quits; waits up to 5 s)
//! Shots:    EverythingSearch.exe --shot out.png --kind face|calendar|search [--dark|--light] [--scale 1.5] [--query TEXT]
//! Sign-in:  EverythingSearch.exe --ai-login deepseek|mistral, --ai-logout ...   (the search page's Ask AI)
#![windows_subsystem = "windows"]
// the bar's own modules are shared: what only the bar uses is not dead code
#![allow(dead_code)]
mod calpage;
mod clockshot;
mod field;
mod gfx;
mod live;
mod model;
mod pages;
mod qpages;
mod setpage;
mod shot;
mod theme;
mod ui;
mod workspaces;

use rtbcore::seekname::*;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let val = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let flag = |k: &str| a.iter().any(|x| x == k);
    // its own data folder: settings, search history, the calendar's cached occasions, the AI sign-in
    let data = val("--data").unwrap_or_else(|| {
        let base = std::env::var("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let (new, old) = (base.join(SEEK_ID), base.join(SEEK_OLD_ID));
        // the first start after the rename takes the old data folder over (settings, history, the AI sign-in); an
        // empty new folder (made by a setup) does not count
        let empty = |p: &std::path::Path| std::fs::read_dir(p).map(|mut d| d.next().is_none()).unwrap_or(true);
        if old.is_dir() && !empty(&old) && empty(&new) {
            let _ = std::fs::remove_dir(&new);
            let _ = std::fs::rename(&old, &new);
        }
        new.to_string_lossy().into_owned()
    });
    unsafe { std::env::set_var("RTB_DATA_DIR", &data) };
    rtbcore::util::dpi_aware();

    if flag("--quit") {
        std::process::exit(quit_running());
    }
    if let Some(who) = val("--ai-login").or_else(|| val("--ai-logout")) {
        let Some(p) = rtbcore::aiweb::Provider::parse(&who) else { std::process::exit(2) };
        let ok = if flag("--ai-login") { rtbcore::ailogin::run(Some(p), None).is_ok() } else { rtbcore::ailogin::forget(p).is_ok() };
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Some(out) = val("--shot") {
        let o = clockshot::Opts {
            out: out.clone(),
            kind: val("--kind").unwrap_or_else(|| "face".into()),
            dark: !flag("--light"),
            scale: val("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.0),
            query: val("--query").unwrap_or_default(),
        };
        let r = clockshot::run(&o);
        let _ = std::fs::write(format!("{out}.txt"), match &r {
            Ok(s) => format!("ok {s}"),
            Err(e) => format!("error {e}"),
        });
        std::process::exit(if r.is_ok() { 0 } else { 1 });
    }
    let opts = live::ClockOpts { win_f: flag("--win-f"), test_tray: flag("--test-tray") };
    let quit_after = val("--quit-after").and_then(|s| s.parse::<u64>().ok());
    let code = match live::run_clock(opts, quit_after) {
        Ok(()) => 0,
        Err(e) => {
            rtbcore::taskbar::log(&format!("{SEEK_NAME} failed: {e}"));
            1
        }
    };
    // everything is saved: end now, without the DLL unload code (see main.rs)
    unsafe {
        let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), code);
    }
}

/// Ask the running copy to quit and wait until it is gone. 0 = none runs any more.
fn quit_running() -> i32 {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW};
    let Some(h) = live::find_seek_main() else { return 0 };
    unsafe {
        let _ = PostMessageW(Some(h), live::WM_RTB_QUIT, WPARAM(0), LPARAM(0));
    }
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_secs() < 5 {
        if !unsafe { IsWindow(Some(h)).as_bool() } {
            return 0;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    1
}
