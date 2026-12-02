//! Proof of where a settings row lands, for agents (`rtb probe-open ID`): open it, list the NEW top-level windows of
//! this thread's desktop (title, class, process, the selected tab and the texts of the page shown), then close them.
//! Run it on a hidden desktop (`rtb run-hidden`), never on the user's screen.
//!
//! A row is never started when it would leave the hidden desktop or could not be closed again: Settings and Windows
//! Security (packaged apps), Explorer folders and Control Panel pages (`control.exe`, `shell:`), consoles (mmc.exe
//! is highestAvailable), Notepad (packaged on Windows 11), and every program whose manifest asks for admin rights
//! (requireAdministrator / highestAvailable / autoElevate) or that starts such a program (resmon -> perfmon).
use crate::setcat::Tool;
use crate::util::*;
use serde_json::{Value, json};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// The full path of a program named in a command (System32 first, then the Windows folder).
pub fn exe_path(file: &str) -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from(file);
    if p.is_absolute() {
        return p.exists().then_some(p);
    }
    let root = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    [root.join("System32").join(file), root.join(file)].into_iter().find(|x| x.exists())
}

/// (requestedExecutionLevel, autoElevate) from the program's own manifest (resource RT_MANIFEST #1).
pub fn manifest(path: &std::path::Path) -> Option<(String, bool)> {
    use windows::Win32::System::LibraryLoader::*;
    let w = wide(&path.to_string_lossy());
    unsafe {
        let h = LoadLibraryExW(PCWSTR(w.as_ptr()), None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE).ok()?;
        let text = (|| {
            let r = FindResourceW(Some(h), PCWSTR(1 as *const u16), PCWSTR(24 as *const u16));
            if r.is_invalid() {
                return None;
            }
            let n = SizeofResource(Some(h), r) as usize;
            let g = LoadResource(Some(h), r).ok()?;
            let p = LockResource(g) as *const u8;
            if p.is_null() || n == 0 {
                return None;
            }
            Some(String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned())
        })();
        let _ = FreeLibrary(h);
        let t = text?;
        let level = t.find("requestedExecutionLevel").and_then(|i| {
            let rest = &t[i..];
            let a = rest.find("level=")? + 7;
            let b = rest[a..].find(['"', '\''])?;
            Some(rest[a..a + b].to_string())
        });
        let auto = t.find("autoElevate>").map(|i| t[i + 12..].trim_start().to_lowercase().starts_with("true")).unwrap_or(false);
        Some((level.unwrap_or_else(|| "none".into()), auto))
    }
}

/// Classic .cpl applets that show their own dialog in rundll32 (the others hand the page to Explorer).
const OWN_DIALOG_CPL: &[&str] = &["sysdm.cpl", "mmsys.cpl", "main.cpl", "timedate.cpl", "intl.cpl", "inetcpl.cpl", "joy.cpl", "telephon.cpl"];

/// Why a row must not be started by the probe (None: safe on a hidden desktop).
pub fn block_reason(id: &str) -> Option<String> {
    if id.starts_with("ms-settings:") || id == "net:dns" {
        return Some("Settings app (packaged; shows on the user's desktop): checked by name only".into());
    }
    if id.starts_with("windowsdefender:") {
        return Some("Windows Security app (packaged; shows on the user's desktop): checked by name only".into());
    }
    if id.starts_with(crate::netadapt::PREFIX) {
        return Some("adapter Properties: its verb carries the admin shield (elevated COM may show on the user's desktop); proved by finding the item and its verb".into());
    }
    let Some(t) = crate::setcat::tool(id) else { return Some("not a tool".into()) };
    tool_block_reason(t)
}

fn tool_block_reason(t: &Tool) -> Option<String> {
    let f = t.file.to_lowercase();
    if t.verb == "runas" {
        return Some("starts as administrator (UAC)".into());
    }
    if f.starts_with("shell:") || f.starts_with('%') || f == "explorer.exe" {
        return Some("opens a folder in Explorer (user's desktop)".into());
    }
    if f == "control.exe" {
        return Some("control.exe may hand the page to Explorer (user's desktop)".into());
    }
    if f == "mmc.exe" {
        return Some("mmc.exe asks for highestAvailable (elevates)".into());
    }
    if f == "notepad.exe" {
        return Some("Notepad is a packaged app on Windows 11 (user's desktop)".into());
    }
    if f == "resmon.exe" {
        return Some("starts perfmon.exe (highestAvailable: elevates)".into());
    }
    if f == "useraccountcontrolsettings.exe" {
        return Some("its dialog lives in a COM surrogate (dllhost) that outlives the probe (proved once on 2026-12-02)".into());
    }
    if f == "osk.exe" {
        return Some("accessibility tools start through the AT broker (may show on the user's desktop)".into());
    }
    if f == "rundll32.exe" {
        let a = t.args.to_lowercase();
        // Folder Options: rundll32 ends in 14 ms and the dialog is Explorer's (none shows on a hidden desktop)
        if a.contains("options_rundll") {
            return Some("Folder Options is shown by Explorer (rundll32 hands it over and ends)".into());
        }
        if let Some(i) = a.find("control_rundll ") {
            let cpl = a[i + 15..].split(',').next().unwrap_or("").trim().to_string();
            if cpl.ends_with(".cpl") && !OWN_DIALOG_CPL.contains(&cpl.as_str()) {
                return Some(format!("{cpl} may open in Explorer (user's desktop)"));
            }
        }
    }
    let Some(path) = exe_path(t.file) else { return Some(format!("{} not found", t.file)) };
    match manifest(&path) {
        Some((level, auto)) if level != "asInvoker" || auto => Some(format!("elevates (manifest: level={level}, autoElevate={auto})")),
        None => Some("no manifest read: not started".into()),
        _ => None,
    }
}

fn top_windows() -> Vec<HWND> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> windows::core::BOOL {
        let v = unsafe { &mut *(lp.0 as *mut Vec<HWND>) };
        v.push(h);
        windows::core::BOOL(1)
    }
    let mut v: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

fn send_text(h: HWND) -> String {
    let mut b = [0u16; 512];
    let mut r = 0usize;
    unsafe {
        let _ = SendMessageTimeoutW(h, WM_GETTEXT, WPARAM(b.len()), LPARAM(b.as_mut_ptr() as isize), SMTO_ABORTIFHUNG, 500, Some(&mut r));
    }
    from_wide(&b).replace('&', "")
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// A window, its tab (property sheets) and the texts of the page it shows.
fn describe(h: HWND) -> Value {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> windows::core::BOOL {
        let v = unsafe { &mut *(lp.0 as *mut Vec<HWND>) };
        v.push(h);
        windows::core::BOOL(1)
    }
    let mut kids: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(cb), LPARAM(&mut kids as *mut _ as isize));
    }
    let mut tab = Value::Null;
    let mut texts: Vec<String> = vec![];
    for k in kids {
        let class = class_name(k);
        if class == "SysTabControl32" {
            let mut r = 0usize;
            unsafe {
                let _ = SendMessageTimeoutW(k, 0x130B /* TCM_GETCURSEL */, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 500, Some(&mut r));
            }
            let mut n = 0usize;
            unsafe {
                let _ = SendMessageTimeoutW(k, 0x1304 /* TCM_GETITEMCOUNT */, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 500, Some(&mut n));
            }
            tab = json!({"selected": r as i64, "count": n as i64});
            continue;
        }
        if !unsafe { IsWindowVisible(k) }.as_bool() || texts.len() >= 14 {
            continue;
        }
        let t = send_text(k);
        let t = t.trim();
        if !t.is_empty() && t.len() < 80 && ["Button", "Static", "SysLink"].contains(&class.as_str()) {
            texts.push(t.to_string());
        }
    }
    let pid = pid_of(h);
    let exe = process_path(pid);
    json!({"hwnd": h.0 as isize, "title": window_text(h), "class": class_name(h), "pid": pid,
        "process": std::path::Path::new(&exe).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        "tab": tab, "page_texts": texts})
}

fn alive(pid: u32) -> Option<HANDLE> {
    use windows::Win32::System::Threading::*;
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid).ok()?;
        if WaitForSingleObject(h, 0) == WAIT_TIMEOUT {
            Some(h)
        } else {
            let _ = CloseHandle(h);
            None
        }
    }
}

/// Open row `id` (only when `block_reason` is None), wait up to `wait_ms` for its windows, report and close them.
pub fn probe(id: &str, wait_ms: u64) -> Value {
    let desktop = crate::testdesk::current_desktop();
    let would = crate::setcat::open(id, crate::settings::Mode::DryRun).ok().and_then(|v| v.get("would").cloned()).unwrap_or(Value::Null);
    if let Some(name) = id.strip_prefix(crate::netadapt::PREFIX) {
        let r = crate::netadapt::resolve(name).unwrap_or_else(|e| json!({"error": e}));
        return json!({"id": id, "launched": false, "why": block_reason(id), "would": would, "resolve": r, "desktop": desktop});
    }
    if let Some(why) = block_reason(id) {
        let file = crate::setcat::tool(id).map(|t| t.file).unwrap_or("");
        let exists = crate::setcat::tool(id).map(|t| t.file.starts_with("shell:") || t.file.starts_with('%') || exe_path(&crate::setcat::expand(t.file)).is_some());
        return json!({"id": id, "launched": false, "why": why, "would": would, "file": file, "file_exists": exists, "desktop": desktop});
    }
    if desktop.eq_ignore_ascii_case("Default") {
        return json!({"id": id, "launched": false, "why": "this is the user's own desktop: run it through `rtb run-hidden`", "would": would});
    }
    probe_tool(id, crate::setcat::tool(id).expect("checked"), wait_ms)
}

/// Probe a raw command (finding the right tab argument): the same checks as a row, never on the user's desktop.
pub fn probe_command(file: &str, args: &str, wait_ms: u64) -> Value {
    let leak = |s: &str| -> &'static str { Box::leak(s.to_string().into_boxed_str()) };
    let t: &'static Tool = Box::leak(Box::new(Tool {
        s: crate::settings::Setting { id: "probe:cmd", en: "command", fa: "command", words: &[], uri: "probe:cmd", kind: crate::settings::Kind::Link, admin: false },
        file: leak(file),
        args: leak(args),
        verb: "open",
        opens: "",
    }));
    let would = crate::setcat::command_line(t);
    if let Some(why) = tool_block_reason(t) {
        return json!({"command": would, "launched": false, "why": why});
    }
    if crate::testdesk::current_desktop().eq_ignore_ascii_case("Default") {
        return json!({"command": would, "launched": false, "why": "this is the user's own desktop: run it through `rtb run-hidden`"});
    }
    probe_tool(&would, t, wait_ms)
}

fn probe_tool(id: &str, t: &Tool, wait_ms: u64) -> Value {
    let desktop = crate::testdesk::current_desktop();
    let would = crate::setcat::command_line(t);
    let before = top_windows();
    let me = std::process::id();
    let t0 = std::time::Instant::now();
    let h = match crate::setcat::launch(t, true) {
        Ok(h) => h,
        Err(e) => return json!({"id": id, "launched": false, "error": e, "would": would, "desktop": desktop}),
    };
    let launched_pid = h.map(|h| unsafe { windows::Win32::System::Threading::GetProcessId(h) }).unwrap_or(0);
    // new visible windows; done when some showed and the list stayed the same for 800 ms
    let fresh = || top_windows().into_iter().filter(|w| !before.contains(w) && unsafe { IsWindowVisible(*w) }.as_bool() && pid_of(*w) != me).collect::<Vec<_>>();
    let mut last: Vec<HWND> = vec![];
    let mut stable = std::time::Instant::now();
    while t0.elapsed().as_millis() < wait_ms as u128 {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let now = fresh();
        if now != last {
            last = now;
            stable = std::time::Instant::now();
        } else if !last.is_empty() && stable.elapsed().as_millis() >= 800 {
            break;
        }
    }
    // let the dialog paint its page before reading it
    std::thread::sleep(std::time::Duration::from_millis(300));
    let wins = fresh();
    // windows with a title or dialogs (not the untitled helper windows such as the input indicator)
    let seen: Vec<Value> = wins.iter().filter(|w| !window_text(**w).is_empty() || class_name(**w) == "#32770").map(|w| describe(*w)).collect();
    let ms = t0.elapsed().as_millis() as u64;
    // close: WM_CLOSE, then end the processes this probe started that are still there
    for w in &wins {
        unsafe {
            let _ = PostMessageW(Some(*w), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    let t1 = std::time::Instant::now();
    while t1.elapsed().as_millis() < 2500 && wins.iter().any(|w| unsafe { IsWindow(Some(*w)) }.as_bool()) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let closed = wins.iter().all(|w| !unsafe { IsWindow(Some(*w)) }.as_bool());
    let mut pids: Vec<u32> = wins.iter().map(|w| pid_of(*w)).filter(|p| *p != 0 && *p != me).collect();
    if launched_pid != 0 {
        pids.push(launched_pid);
    }
    pids.sort();
    pids.dedup();
    let mut ended = vec![];
    std::thread::sleep(std::time::Duration::from_millis(300));
    for p in pids {
        if let Some(ph) = alive(p) {
            unsafe {
                let _ = windows::Win32::System::Threading::TerminateProcess(ph, 1);
                let _ = CloseHandle(ph);
            }
            ended.push(p);
        }
    }
    if let Some(h) = h {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
    json!({"id": id, "launched": true, "would": would, "desktop": desktop, "launched_pid": launched_pid, "ms_to_windows": ms,
        "windows": seen, "closed_by_wm_close": closed, "terminated_pids": ended})
}
