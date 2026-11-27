//! rtb.exe: Rust Taskbar CLI. Probes print JSON; nothing that changes the PC runs without an explicit flag.
use rtbcore::*;
use serde_json::{Value, json};

const HELP: &str = r#"rtb - Rust Taskbar command line (JSON output)

Global: --data DIR   use DIR as the data folder (tests use their own)

Taskbar
  restore-taskbar [--fake CLASS] [--dry-run]   bring the Windows taskbar back (always safe; no-op when shown)
  taskbar status [--fake CLASS]                 taskbar windows, state file, work areas
  taskbar hold --fake CLASS [--no-guard] [--poll-ms N]
  taskbar hold --real-taskbar                   hide the REAL taskbar until closed (the bar app does this)
Monitors
  monitors                                      monitors, work areas, DPI, bar rectangles
  fullscreen                                    is the foreground window full screen, on which monitor
Windows
  windows [--watch SECONDS]                     app windows (taskbar rules); --watch prints live changes
  groups                                        windows grouped by app (AUMID / exe)
  icon (--hwnd H | --app ID | --file PATH) [--size N] --out FILE.png
Search helpers
  layout-fix TEXT                               the text as typed on the other layout (FA <-> EN)
  calc EXPR                                     calculator answer
  clock                                         12-hour time, Persian and Gregorian dates
"#;

fn print(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn fail(e: impl std::fmt::Display) -> ! {
    print(&json!({"error": e.to_string()}));
    std::process::exit(1);
}

struct Args {
    pos: Vec<String>,
    all: Vec<String>,
}

impl Args {
    fn flag(&self, k: &str) -> bool {
        self.all.iter().any(|a| a == k)
    }
    fn val(&self, k: &str) -> Option<String> {
        self.all.iter().position(|a| a == k).and_then(|i| self.all.get(i + 1)).cloned()
    }
}

/// Options that take a value; their values are not positional arguments.
const VALUED: &[&str] = &["--data", "--watch", "--file", "--fake", "--poll-ms", "--seconds", "--size", "--out", "--hwnd", "--app", "--max", "--pipe", "--detail", "--log", "--error"];

fn parse() -> Args {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let mut pos = vec![];
    let mut i = 0;
    while i < all.len() {
        if VALUED.contains(&all[i].as_str()) {
            i += 2;
            continue;
        }
        if !all[i].starts_with("--") {
            pos.push(all[i].clone());
        }
        i += 1;
    }
    Args { pos, all }
}

fn target(a: &Args) -> taskbar::Target {
    match a.val("--fake") {
        Some(c) => taskbar::Target::fake(&c).unwrap_or_else(|e| fail(e)),
        None => taskbar::Target::Real,
    }
}

fn main() {
    let a = parse();
    if let Some(d) = a.val("--data") {
        unsafe { std::env::set_var("RTB_DATA_DIR", d) };
    }
    util::dpi_aware();
    let p: Vec<&str> = a.pos.iter().map(|s| s.as_str()).collect();
    match p.as_slice() {
        ["restore-taskbar"] => {
            let t = target(&a);
            match taskbar::restore(&t, a.flag("--dry-run")) {
                Ok(v) => print(&v),
                Err(e) => fail(e),
            }
        }
        ["taskbar", "status"] => print(&taskbar::status(&target(&a))),
        ["taskbar", "hold"] => {
            let t = target(&a);
            if t.is_real() {
                if !a.flag("--real-taskbar") {
                    fail("hold needs --fake CLASS, or --real-taskbar to hide the real Windows taskbar");
                }
                taskbar::allow_real(true);
            }
            let poll = a.val("--poll-ms").and_then(|s| s.parse().ok()).unwrap_or(1500);
            if let Err(e) = taskbar::hold(taskbar::HoldOpts { target: t, guard: !a.flag("--no-guard"), poll_ms: poll }) {
                fail(e);
            }
        }
        ["windows"] => cmd_windows(&a),
        ["groups"] => {
            let ws = winlist::snapshot();
            let g: Vec<Value> = winlist::groups(&ws)
                .iter()
                .map(|(k, v)| json!({"group": k, "count": v.len(), "titles": v.iter().map(|w| w.title.clone()).collect::<Vec<_>>()}))
                .collect();
            print(&json!(g));
        }
        ["icon"] => cmd_icon(&a),
        ["layout-fix", rest @ ..] => {
            let t = rest.join(" ");
            print(&json!({"typed": t, "other_layout": layout::convert(&t), "table": layout::convert_table(&t), "installed": {"persian": layout::installed().0.is_some(), "english": layout::installed().1.is_some()}}));
        }
        ["calc", rest @ ..] => {
            let t = rest.join(" ");
            match calc::eval(&t) {
                Some(x) => print(&json!({"expr": x.expr, "value": x.value, "text": x.text})),
                None => print(&json!({"expr": t, "value": null})),
            }
        }
        ["clock"] => print(&datetime::now().json()),
        ["fullscreen"] => print(&fullscreen::probe()),
        ["monitors"] => print(&json!(monitors::list().iter().map(|m| m.json()).collect::<Vec<_>>())),
        [] | ["help"] => print!("{HELP}"),
        _ => {
            eprint!("{HELP}");
            fail(format!("unknown command: {}", p.join(" ")));
        }
    }
}

fn cmd_windows(a: &Args) {
    let secs: u64 = a.val("--seconds").or_else(|| a.val("--watch")).and_then(|s| s.parse().ok()).unwrap_or(0);
    if !a.flag("--watch") {
        let t0 = std::time::Instant::now();
        let ws = winlist::snapshot();
        print(&json!({"ms": t0.elapsed().as_secs_f64() * 1000.0, "count": ws.len(), "windows": ws.iter().map(|w| w.json()).collect::<Vec<_>>()}));
        return;
    }
    // live: one JSON line per change (passive event hooks; changes nothing)
    let t0 = std::time::Instant::now();
    if let Err(e) = winlist::start(move |c| println!("{}", json!({"t_ms": t0.elapsed().as_millis() as u64, "change": c.json()}))) {
        fail(e);
    }
    testdesk::pump_for(secs.max(1) * 1000);
    winlist::stop();
}

fn cmd_icon(a: &Args) {
    let size: u32 = a.val("--size").and_then(|s| s.parse().ok()).unwrap_or(32);
    let out = a.val("--out").unwrap_or_else(|| fail("--out FILE.png is needed"));
    let _com = util::Com::init();
    let img = if let Some(h) = a.val("--hwnd") {
        let h: isize = h.parse().unwrap_or_else(|_| fail("bad --hwnd"));
        let hw = windows::Win32::Foundation::HWND(h as *mut _);
        icons::window_icon(hw).and_then(|i| icons::hicon_to_image(i, size))
    } else if let Some(id) = a.val("--app") {
        icons::shell_icon(&format!("shell:AppsFolder\\{id}"), size)
    } else if let Some(p) = a.val("--file") {
        icons::file_icon(&p, size)
    } else {
        fail("--hwnd, --app or --file is needed")
    };
    let Some(img) = img else { fail("no icon") };
    match icons::save_png(&img, &out) {
        Ok(()) => print(&json!({"out": out, "w": img.w, "h": img.h, "opaque_pixels": img.opaque_pixels()})),
        Err(e) => fail(e),
    }
}
