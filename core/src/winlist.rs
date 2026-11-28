//! Open app windows, the way a taskbar sees them, kept live by events (no polling).
//!
//! - Which windows: visible, not cloaked (DWMWA_CLOAKED: other virtual desktops, suspended UWP frames), not tool
//!   windows, not owned (dialogs), unless WS_EX_APPWINDOW asks for a button.
//! - Grouping: AppUserModelID from the window's property store (SHGetPropertyStoreForWindow), else the packaged
//!   process's AUMID, else the exe path (lower case).
//! - Events: SetWinEventHook (out of context, passive) for create/destroy/show/hide/cloak/title/foreground/
//!   minimize/move; a shell hook window (RegisterShellHookWindow) for HSHELL_FLASH = "asks for attention".
use crate::util::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default)]
pub struct WinInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub class: String,
    pub aumid: String,
    pub exe: String,
    /// grouping key: AUMID, else exe path (lower case)
    pub group: String,
    pub monitor: isize,
    pub minimized: bool,
    /// maximized (a change is told like a new title: the bar's islands go away over a maximized app)
    pub maximized: bool,
    pub attention: bool,
    /// opening order (smaller = opened earlier); windows found at start keep Z order
    pub seq: u64,
}

impl WinInfo {
    pub fn json(&self) -> Value {
        json!({
            "hwnd": self.hwnd, "pid": self.pid, "title": self.title, "class": self.class, "aumid": self.aumid,
            "exe": self.exe, "group": self.group, "monitor": self.monitor, "minimized": self.minimized,
            "maximized": self.maximized, "attention": self.attention, "seq": self.seq,
        })
    }
}

/// Classes that never get a button.
const SKIP_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "RustTaskbarOwner", "RustTaskbarShellHook"];

pub fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as *mut _, 4) }.is_ok() && v != 0
}

/// Does this window get a taskbar button?
pub fn is_app_window(h: HWND) -> bool {
    app_window_rule(h, true)
}

fn app_window_rule(h: HWND, check_cloak: bool) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || (check_cloak && cloaked(h)) {
            return false;
        }
        let cls = class_name(h);
        if SKIP_CLASSES.contains(&cls.as_str()) || cls.starts_with("RustTaskbar") {
            return false;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_APPWINDOW.0 != 0 {
            return true;
        }
        if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
            return false;
        }
        if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
            return false;
        }
        if GetWindowTextLengthW(h) == 0 {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            if r.right - r.left <= 1 || r.bottom - r.top <= 1 {
                return false;
            }
        }
        true
    }
}

/// AppUserModelID set on the window (property store), if any.
pub fn window_aumid(h: HWND) -> String {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::*;
    use windows::Win32::UI::Shell::PropertiesSystem::*;
    unsafe {
        let Ok(ps) = SHGetPropertyStoreForWindow::<IPropertyStore>(h) else { return String::new() };
        let Ok(mut pv) = ps.GetValue(&PKEY_AppUserModel_ID) else { return String::new() };
        let s = PropVariantToBSTR(&pv).map(|b| b.to_string()).unwrap_or_default();
        let _ = PropVariantClear(&mut pv);
        s
    }
}

/// AUMID of a packaged process (empty for normal desktop apps).
pub fn process_aumid(pid: u32) -> String {
    use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    use windows::Win32::System::Threading::*;
    unsafe {
        let Ok(hp) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut n = 256u32;
        let mut b = [0u16; 256];
        let r = GetApplicationUserModelId(hp, &mut n, Some(windows::core::PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(hp);
        if r.is_ok() { from_wide(&b) } else { String::new() }
    }
}

/// UWP apps live in ApplicationFrameHost: the real app is the CoreWindow child of another process.
fn frame_child_pid(h: HWND, frame_pid: u32) -> Option<u32> {
    struct S {
        frame: u32,
        found: u32,
    }
    unsafe extern "system" fn cb(c: HWND, lp: LPARAM) -> windows::core::BOOL {
        let s = unsafe { &mut *(lp.0 as *mut S) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(c, Some(&mut pid)) };
        if pid != 0 && pid != s.frame {
            s.found = pid;
            return windows::core::BOOL(0);
        }
        windows::core::BOOL(1)
    }
    let mut s = S { frame: frame_pid, found: 0 };
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(cb), LPARAM(&mut s as *mut _ as isize));
    }
    (s.found != 0).then_some(s.found)
}

pub fn info(h: HWND, seq: u64) -> WinInfo {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let class = class_name(h);
    let mut app_pid = pid;
    if class == "ApplicationFrameWindow" {
        if let Some(p) = frame_child_pid(h, pid) {
            app_pid = p;
        }
    }
    let mut aumid = window_aumid(h);
    if aumid.is_empty() {
        aumid = process_aumid(app_pid);
    }
    let exe = process_path(app_pid);
    let group = if !aumid.is_empty() {
        aumid.clone()
    } else if !exe.is_empty() {
        exe.to_lowercase()
    } else {
        format!("pid:{app_pid}")
    };
    let monitor = unsafe { windows::Win32::Graphics::Gdi::MonitorFromWindow(h, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST).0 as isize };
    WinInfo { hwnd: h.0 as isize, pid: app_pid, title: window_text(h), class, aumid, exe, group, monitor, minimized: unsafe { IsIconic(h).as_bool() }, maximized: unsafe { IsZoomed(h).as_bool() }, attention: false, seq }
}

/// All app windows now, in Z order (top first).
pub fn snapshot() -> Vec<WinInfo> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> windows::core::BOOL {
        let v = unsafe { &mut *(lp.0 as *mut Vec<HWND>) };
        v.push(h);
        windows::core::BOOL(1)
    }
    let mut hs: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut hs as *mut _ as isize));
    }
    hs.into_iter().filter(|&h| is_app_window(h)).enumerate().map(|(i, h)| info(h, i as u64)).collect()
}

/// The app windows of the Default desktop, asked from another desktop (a hidden test desktop): window details
/// cannot be read across desktops, so a windowless `rtb windows` (next to this exe) runs on WinSta0\Default and
/// prints them. Read-only.
pub fn snapshot_default_relay() -> Vec<WinInfo> {
    use windows::Win32::Security::SECURITY_ATTRIBUTES;
    use windows::Win32::Storage::FileSystem::ReadFile;
    use windows::Win32::System::Pipes::CreatePipe;
    use windows::Win32::System::Threading::*;
    let Some(exe) = std::env::current_exe().ok().map(|p| p.with_file_name("rtb.exe")).filter(|p| p.is_file()) else { return vec![] };
    let mut out = vec![];
    unsafe {
        let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
        let (mut rd, mut wr) = (HANDLE::default(), HANDLE::default());
        if CreatePipe(&mut rd, &mut wr, Some(&sa), 1 << 20).is_err() {
            return vec![];
        }
        let _ = SetHandleInformation(rd, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
        let mut cmd = wide(&format!("\"{}\" windows", exe.display()));
        let mut desk = wide(r"WinSta0\Default");
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: windows::core::PWSTR(desk.as_mut_ptr()), dwFlags: STARTF_USESTDHANDLES, hStdOutput: wr, hStdError: wr, ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        let ok = CreateProcessW(None, Some(windows::core::PWSTR(cmd.as_mut_ptr())), None, None, true, CREATE_NO_WINDOW, None, windows::core::PCWSTR::null(), &si, &mut pi);
        let _ = CloseHandle(wr);
        if ok.is_ok() {
            let _ = CloseHandle(pi.hThread);
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let mut got = 0u32;
                if ReadFile(rd, Some(&mut buf), Some(&mut got), None).is_err() || got == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..got as usize]);
            }
            let _ = WaitForSingleObject(pi.hProcess, 3000);
            let _ = CloseHandle(pi.hProcess);
        }
        let _ = CloseHandle(rd);
    }
    let Ok(v) = serde_json::from_slice::<Value>(&out) else { return vec![] };
    v["windows"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|w| WinInfo {
                    hwnd: w["hwnd"].as_i64().unwrap_or(0) as isize,
                    pid: w["pid"].as_u64().unwrap_or(0) as u32,
                    title: w["title"].as_str().unwrap_or("").into(),
                    class: w["class"].as_str().unwrap_or("").into(),
                    aumid: w["aumid"].as_str().unwrap_or("").into(),
                    exe: w["exe"].as_str().unwrap_or("").into(),
                    group: w["group"].as_str().unwrap_or("").into(),
                    monitor: w["monitor"].as_i64().unwrap_or(0) as isize,
                    minimized: w["minimized"].as_bool().unwrap_or(false),
                    maximized: w["maximized"].as_bool().unwrap_or(false),
                    attention: w["attention"].as_bool().unwrap_or(false),
                    seq: w["seq"].as_u64().unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Windows grouped by app, groups in order of their first window.
pub fn groups(ws: &[WinInfo]) -> Vec<(String, Vec<&WinInfo>)> {
    let mut order: Vec<String> = vec![];
    let mut map: HashMap<&str, Vec<&WinInfo>> = HashMap::new();
    let mut sorted: Vec<&WinInfo> = ws.iter().collect();
    sorted.sort_by_key(|w| w.seq);
    for w in sorted {
        if !map.contains_key(w.group.as_str()) {
            order.push(w.group.clone());
        }
        map.entry(w.group.as_str()).or_default().push(w);
    }
    order.into_iter().map(|g| {
        let v = map.remove(g.as_str()).unwrap_or_default();
        (g, v)
    }).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// live tracking

#[derive(Clone, Debug)]
pub enum Change {
    Added(WinInfo),
    Removed(isize),
    Updated(WinInfo),
    Foreground(isize),
    Attention(isize, bool),
}

impl Change {
    pub fn json(&self) -> Value {
        match self {
            Change::Added(w) => json!({"event": "added", "window": w.json()}),
            Change::Removed(h) => json!({"event": "removed", "hwnd": h}),
            Change::Updated(w) => json!({"event": "updated", "window": w.json()}),
            Change::Foreground(h) => json!({"event": "foreground", "hwnd": h}),
            Change::Attention(h, on) => json!({"event": "attention", "hwnd": h, "on": on}),
        }
    }
}

struct Tracker {
    wins: HashMap<isize, WinInfo>,
    next_seq: u64,
    cb: Box<dyn FnMut(&Change)>,
    shell_msg: u32,
    hooks: Vec<HWINEVENTHOOK>,
    shell_wnd: HWND,
}

thread_local! {
    static TRACKER: RefCell<Option<Tracker>> = const { RefCell::new(None) };
}

fn emit(c: Change) {
    // the callback runs outside the borrow so it may read `windows()`
    let cb = TRACKER.with(|t| t.borrow_mut().as_mut().map(|t| std::mem::replace(&mut t.cb, Box::new(|_| {}))));
    if let Some(mut cb) = cb {
        cb(&c);
        TRACKER.with(|t| {
            if let Some(t) = t.borrow_mut().as_mut() {
                t.cb = cb;
            }
        });
    }
}

/// Re-check one window: add, remove or update it.
fn recheck(h: HWND) {
    let key = h.0 as isize;
    let is_app = is_app_window(h);
    let known = TRACKER.with(|t| t.borrow().as_ref().and_then(|t| t.wins.get(&key).cloned()));
    match (known, is_app) {
        (None, true) => {
            let seq = TRACKER.with(|t| t.borrow_mut().as_mut().map(|t| { t.next_seq += 1; t.next_seq }).unwrap_or(0));
            let w = info(h, seq);
            TRACKER.with(|t| {
                if let Some(t) = t.borrow_mut().as_mut() {
                    t.wins.insert(key, w.clone());
                }
            });
            emit(Change::Added(w));
        }
        (Some(_), false) => {
            TRACKER.with(|t| {
                if let Some(t) = t.borrow_mut().as_mut() {
                    t.wins.remove(&key);
                }
            });
            emit(Change::Removed(key));
        }
        (Some(old), true) => {
            let title = window_text(h);
            let minimized = unsafe { IsIconic(h).as_bool() };
            let maximized = unsafe { IsZoomed(h).as_bool() };
            let monitor = unsafe { windows::Win32::Graphics::Gdi::MonitorFromWindow(h, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST).0 as isize };
            if title != old.title || minimized != old.minimized || maximized != old.maximized || monitor != old.monitor {
                let w = WinInfo { title, minimized, maximized, monitor, ..old };
                TRACKER.with(|t| {
                    if let Some(t) = t.borrow_mut().as_mut() {
                        t.wins.insert(key, w.clone());
                    }
                });
                emit(Change::Updated(w));
            }
        }
        (None, false) => {}
    }
}

fn set_attention(h: isize, on: bool) {
    let changed = TRACKER.with(|t| {
        let mut b = t.borrow_mut();
        let Some(t) = b.as_mut() else { return false };
        match t.wins.get_mut(&h) {
            Some(w) if w.attention != on => {
                w.attention = on;
                true
            }
            _ => false,
        }
    });
    if changed {
        emit(Change::Attention(h, on));
    }
}

unsafe extern "system" fn win_event(_hk: HWINEVENTHOOK, ev: u32, h: HWND, id_obj: i32, id_child: i32, _th: u32, _t: u32) {
    if h.is_invalid() || id_obj != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 {
        return;
    }
    // only top-level windows matter
    let top = unsafe { GetAncestor(h, GA_ROOT) };
    if top != h {
        return;
    }
    match ev {
        EVENT_OBJECT_DESTROY => {
            let key = h.0 as isize;
            let known = TRACKER.with(|t| t.borrow_mut().as_mut().and_then(|t| t.wins.remove(&key)).is_some());
            if known {
                emit(Change::Removed(key));
            }
        }
        EVENT_SYSTEM_FOREGROUND => {
            recheck(h);
            set_attention(h.0 as isize, false);
            emit(Change::Foreground(h.0 as isize));
        }
        EVENT_OBJECT_LOCATIONCHANGE => {
            // frequent while dragging: only known windows, only a monitor or minimize change counts
            let known = TRACKER.with(|t| t.borrow().as_ref().is_some_and(|t| t.wins.contains_key(&(h.0 as isize))));
            if known {
                recheck(h);
            }
        }
        _ => recheck(h),
    }
}

unsafe extern "system" fn shell_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let sm = TRACKER.with(|t| t.borrow().as_ref().map(|t| t.shell_msg).unwrap_or(0));
    if m != 0 && m == sm {
        let code = wp.0 as u32;
        let target = lp.0;
        match code {
            0x8006 => set_attention(target, true), // HSHELL_FLASH
            4 | 0x8004 => set_attention(target, false), // HSHELL_WINDOWACTIVATED / RUDEAPPACTIVATED
            6 => recheck(HWND(target as *mut _)), // HSHELL_REDRAW: title changed
            // HSHELL_LANGUAGE: the input language changed; listeners read the new layout at once
            8 => emit(Change::Foreground(unsafe { GetForegroundWindow() }.0 as isize)),
            _ => {}
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// Start tracking on this thread (the thread must pump messages). The callback gets every change; the current
/// windows arrive first as `Added`, in Z order. Stop with `stop()`.
pub fn start(cb: impl FnMut(&Change) + 'static) -> Res<()> {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    if TRACKER.with(|t| t.borrow().is_some()) {
        return Err("already tracking on this thread".into());
    }
    unsafe {
        let inst = GetModuleHandleW(None).map_err(|e| e.message())?;
        let cls = windows::core::w!("RustTaskbarShellHook");
        let wc = WNDCLASSW { lpfnWndProc: Some(shell_proc), hInstance: inst.into(), lpszClassName: cls, ..Default::default() };
        RegisterClassW(&wc);
        let shell_wnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, cls, cls, WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None).map_err(|e| e.message())?;
        let shell_msg = RegisterWindowMessageW(windows::core::w!("SHELLHOOK"));
        TRACKER.with(|t| *t.borrow_mut() = Some(Tracker { wins: HashMap::new(), next_seq: 0, cb: Box::new(cb), shell_msg, hooks: vec![], shell_wnd }));
        let _ = RegisterShellHookWindow(shell_wnd);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let mut hooks = vec![];
        for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE), (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)] {
            let hk = SetWinEventHook(a, b, None, Some(win_event), 0, 0, flags);
            if !hk.is_invalid() {
                hooks.push(hk);
            }
        }
        TRACKER.with(|t| {
            if let Some(t) = t.borrow_mut().as_mut() {
                t.hooks = hooks;
            }
        });
    }
    // the windows open now (bottom of Z order first gets the lowest seq: roughly opening order)
    let mut now = snapshot();
    now.reverse();
    for w in now {
        recheck(HWND(w.hwnd as *mut _));
    }
    Ok(())
}

pub fn stop() {
    if let Some(t) = TRACKER.with(|t| t.borrow_mut().take()) {
        unsafe {
            for h in t.hooks {
                let _ = UnhookWinEvent(h);
            }
            let _ = DeregisterShellHookWindow(t.shell_wnd);
            let _ = DestroyWindow(t.shell_wnd);
        }
    }
}

/// Check every known window again and add open ones that were missed. Windows does not deliver the WinEvents of
/// an app running as administrator (Windscribe, Magnifier) to a normal process, so such a window that hid or closed
/// stayed as a ghost button: a click opened nothing and End task had nothing to close (Sajjad 2026-11-28).
/// Call it on the tracking thread, every second or two.
pub fn resync() {
    let known: Vec<isize> = TRACKER.with(|t| t.borrow().as_ref().map(|t| t.wins.keys().copied().collect()).unwrap_or_default());
    for k in known {
        recheck(HWND(k as *mut _));
    }
    let mut now = snapshot();
    now.reverse();
    for w in now {
        if TRACKER.with(|t| t.borrow().as_ref().is_some_and(|t| !t.wins.contains_key(&w.hwnd))) {
            recheck(HWND(w.hwnd as *mut _));
        }
    }
}

/// The tracked windows, in opening order.
pub fn windows() -> Vec<WinInfo> {
    let mut v: Vec<WinInfo> = TRACKER.with(|t| t.borrow().as_ref().map(|t| t.wins.values().cloned().collect()).unwrap_or_default());
    v.sort_by_key(|w| w.seq);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouping_keeps_first_seen_order() {
        let w = |h: isize, g: &str, seq: u64| WinInfo { hwnd: h, group: g.into(), seq, ..Default::default() };
        let ws = vec![w(1, "b", 5), w(2, "a", 1), w(3, "b", 2), w(4, "c", 9)];
        let g = groups(&ws);
        let names: Vec<&str> = g.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(g[1].1.iter().map(|w| w.hwnd).collect::<Vec<_>>(), [3, 1]);
    }
}
