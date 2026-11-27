//! RustTaskbar.exe: the bar (one per monitor), the launcher and the quick panel.
//!
//! Run:      RustTaskbar.exe [--real-taskbar | --fake-taskbar CLASS] [--win-key] [--data DIR]
//!           Without --real-taskbar the Windows taskbar is left alone (the bar then sits over it).
//! Shots:    RustTaskbar.exe --shot out.png [--dark|--light] [--scale 1.5] [--size 1920x1080]
//!           [--panel launcher|quick] [--query TEXT] [--activity NAME=0.3]
//!           Draws offscreen: no window is made at all.
#![windows_subsystem = "windows"]
mod gfx;
mod live;
mod model;
mod shot;
mod theme;
mod ui;
mod workspaces;

fn main() {
    if std::env::var("RTB_TRACE_START").is_ok() {
        let _ = std::fs::write(std::env::temp_dir().join("rtb-main-start.log"), format!("main reached, pid {}", std::process::id()));
    }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let val = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let flag = |k: &str| a.iter().any(|x| x == k);
    if let Some(d) = val("--data") {
        unsafe { std::env::set_var("RTB_DATA_DIR", d) };
    }
    rtbcore::util::dpi_aware();
    if std::env::var("RTB_TRACE_START").is_ok() {
        let _ = std::fs::write(std::env::temp_dir().join("rtb-main-dpi.log"), "dpi done");
    }
    if let Some(out) = val("--shot") {
        let (w, h) = val("--size").and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1920), b.parse().unwrap_or(1080)))).unwrap_or((1920, 1080));
        let o = shot::ShotOpts {
            out: out.clone(),
            dark: if flag("--dark") { Some(true) } else if flag("--light") { Some(false) } else { None },
            scale: val("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.0),
            w,
            h,
            panel: val("--panel").unwrap_or_default(),
            query: val("--query").unwrap_or_default(),
            workspaces: val("--workspaces").map(|s| s.split(',').map(|x| x.trim().to_string()).collect()).unwrap_or_default(),
            ws_cur: val("--ws-cur").and_then(|s| s.parse().ok()).unwrap_or(0),
            activity: val("--activity").and_then(|s| s.split_once('=').map(|(n, v)| (n.to_string(), v.parse().unwrap_or(0.3)))),
        };
        let r = shot::run(&o);
        // windows subsystem: the result goes to a file next to the picture
        let _ = std::fs::write(format!("{out}.txt"), match &r {
            Ok(s) => format!("ok {s}"),
            Err(e) => format!("error {e}"),
        });
        std::process::exit(if r.is_ok() { 0 } else { 1 });
    }
    let target = if flag("--real-taskbar") {
        rtbcore::taskbar::allow_real(true);
        Some(rtbcore::taskbar::Target::Real)
    } else {
        val("--fake-taskbar").and_then(|c| rtbcore::taskbar::Target::fake(&c).ok())
    };
    let quit_after = val("--quit-after").and_then(|s| s.parse::<u64>().ok());
    // Win alone opens the launcher: a low-level keyboard hook, only when asked for
    let win_key = flag("--win-key");
    if let Err(e) = live::run(target, quit_after, win_key) {
        rtbcore::taskbar::log(&format!("bar failed: {e}"));
        std::process::exit(1);
    }
}
