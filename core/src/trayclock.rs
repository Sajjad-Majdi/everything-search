//! The Windows taskbar clock, for Rust Seek & Date: where Explorer's clock is on each taskbar, and where our own
//! clock window goes (or whether it hides).
//!
//! Windows 11 draws its taskbar in XAML: the clock has no window of its own. UI Automation finds it, as apps like
//! ElevenClock do: under Shell_TrayWnd (and each Shell_SecondaryTrayWnd) the text "TimeInnerTextBlock" lies inside
//! the clock button (class "SystemTray.OmniButton"). Windows 10 still has a TrayClockWClass window.
//! Nothing here changes the taskbar: it is only looked at.
use crate::util::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// One of Explorer's taskbars.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taskbar {
    pub hwnd: isize,
    pub primary: bool,
}

/// Explorer's taskbars on this desktop: the main one and those of other monitors. Windows of the same classes made
/// by other programs (Rust Taskbar's own tray host is a "Shell_TrayWnd") are left out.
pub fn taskbars() -> Vec<Taskbar> {
    // FindWindowExW walks every top-level window of the desktop; EnumWindows was seen to skip the taskbar for a few
    // seconds at times (it then counts as gone)
    let mut found = vec![];
    for (class, primary) in [("Shell_TrayWnd", true), ("Shell_SecondaryTrayWnd", false)] {
        let c = wide(class);
        let mut prev: Option<HWND> = None;
        for _ in 0..16 {
            let Ok(h) = (unsafe { FindWindowExW(None, prev, PCWSTR(c.as_ptr()), PCWSTR::null()) }) else { break };
            if h.is_invalid() {
                break;
            }
            prev = Some(h);
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if is_explorer(&process_path(pid)) {
                found.push(Taskbar { hwnd: h.0 as isize, primary });
            }
        }
    }
    if !found.is_empty() {
        return found;
    }
    let mut out = vec![];
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> windows::core::BOOL {
        let v = unsafe { &mut *(lp.0 as *mut Vec<Taskbar>) };
        let c = class_name(h);
        let primary = c == "Shell_TrayWnd";
        if primary || c == "Shell_SecondaryTrayWnd" {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if is_explorer(&process_path(pid)) {
                v.push(Taskbar { hwnd: h.0 as isize, primary });
            }
        }
        windows::core::BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

/// Is this program path Windows' own shell?
pub fn is_explorer(path: &str) -> bool {
    path.rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"))
}

/// Finds the clock of each taskbar with UI Automation and keeps the element, so later reads are one quick call.
/// Use it on one thread (a worker: a hung Explorer must never hold the UI thread).
pub struct ClockFinder {
    uia: Option<IUIAutomation>,
    found: Vec<(isize, IUIAutomationElement)>,
}

impl Default for ClockFinder {
    fn default() -> Self {
        Self::new()
    }
}

impl ClockFinder {
    pub fn new() -> ClockFinder {
        let uia: Option<IUIAutomation> = unsafe { windows::Win32::System::Com::CoCreateInstance(&CUIAutomation, None, windows::Win32::System::Com::CLSCTX_INPROC_SERVER).ok() };
        // a busy Explorer answers late: give up after 2 s instead of UI Automation's 20 s
        if let Some(u) = &uia {
            if let Ok(u2) = windows_core::Interface::cast::<IUIAutomation2>(u) {
                unsafe {
                    let _ = u2.SetConnectionTimeout(2000);
                    let _ = u2.SetTransactionTimeout(2000);
                }
            }
        }
        ClockFinder { uia, found: vec![] }
    }

    /// The clock button of taskbar `tray`, in screen pixels, or None (no clock shown, or it cannot be read).
    pub fn clock(&mut self, tray: isize) -> Option<RECT> {
        if let Some(i) = self.found.iter().position(|(h, _)| *h == tray) {
            let r = unsafe { self.found[i].1.CurrentBoundingRectangle() }.ok().filter(|r| r.right > r.left && r.bottom > r.top);
            if r.is_some() {
                return r;
            }
            self.found.remove(i);
        }
        if let Some(e) = self.find(tray) {
            let r = unsafe { e.CurrentBoundingRectangle() }.ok().filter(|r| r.right > r.left && r.bottom > r.top);
            if r.is_some() {
                self.found.push((tray, e));
                return r;
            }
        }
        win10_clock(tray)
    }

    /// Forget taskbars that are gone (Explorer restarted, a monitor went away).
    pub fn keep_only(&mut self, trays: &[isize]) {
        self.found.retain(|(h, _)| trays.contains(h));
    }

    fn find(&self, tray: isize) -> Option<IUIAutomationElement> {
        let uia = self.uia.as_ref()?;
        unsafe {
            let root = uia.ElementFromHandle(HWND(tray as *mut _)).ok()?;
            // Some Windows 11 builds do not expose the time text, only the clock button itself (class exactly
            // "SystemTray.OmniButton"; volume is "...OmniButtonCenter", Show Desktop "...ShowDesktopButton").
            let by_class = uia.CreatePropertyCondition(UIA_ClassNamePropertyId, &windows::Win32::System::Variant::VARIANT::from("SystemTray.OmniButton")).ok()?;
            let cond = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &windows::Win32::System::Variant::VARIANT::from("TimeInnerTextBlock")).ok()?;
            let text = match root.FindFirst(TreeScope_Descendants, &cond) {
                Ok(t) => t,
                Err(_) => return root.FindFirst(TreeScope_Descendants, &by_class).ok(),
            };
            // the button around the two text lines (its hover plate is the clock's whole place)
            let walker = uia.RawViewWalker().ok()?;
            let parent = walker.GetParentElement(&text).ok();
            match parent {
                Some(p) if p.CurrentClassName().map(|c| c.to_string().starts_with("SystemTray.")).unwrap_or(false) => Some(p),
                // an unknown layout: the time text itself is better than nothing
                _ => Some(text),
            }
        }
    }
}

/// Windows 10: the clock is a window of its own.
fn win10_clock(tray: isize) -> Option<RECT> {
    unsafe {
        let n = wide("TrayNotifyWnd");
        let c = wide("TrayClockWClass");
        let notify = FindWindowExW(Some(HWND(tray as *mut _)), None, PCWSTR(n.as_ptr()), PCWSTR::null()).ok()?;
        let clock = FindWindowExW(Some(notify), None, PCWSTR(c.as_ptr()), PCWSTR::null()).ok()?;
        let mut r = RECT::default();
        GetWindowRect(clock, &mut r).ok()?;
        (r.right > r.left && IsWindowVisible(clock).as_bool()).then_some(r)
    }
}

/// The taskbar's colour on each row of the clock, just left and just right of it (3 pixel columns each, averaged),
/// read from the screen. Those columns are bare taskbar: our clock window never covers them. A side that is not on
/// the taskbar (the clock at its very end) is left out; None when nothing could be read.
pub fn sample_sides(clock: &RECT, tray: &RECT) -> Option<(Vec<[u8; 3]>, Vec<[u8; 3]>)> {
    use windows::Win32::Graphics::Gdi::*;
    let h = clock.bottom - clock.top;
    if h <= 0 || h > 400 {
        return None;
    }
    let lx = clock.left - 4;
    let rx = clock.right + 1;
    let left_ok = lx >= tray.left;
    let right_ok = rx + 3 <= tray.right;
    if !left_ok && !right_ok {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: 6, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(mem), &bi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            return None;
        };
        let old = SelectObject(mem, bmp.into());
        let mut ok = true;
        if left_ok {
            ok &= BitBlt(mem, 0, 0, 3, h, Some(screen), lx, clock.top, SRCCOPY).is_ok();
        }
        if right_ok {
            ok &= BitBlt(mem, 3, 0, 3, h, Some(screen), rx, clock.top, SRCCOPY).is_ok();
        }
        let _ = GdiFlush();
        let px = std::slice::from_raw_parts(bits as *const u8, (6 * h * 4) as usize).to_vec();
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if !ok {
            return None;
        }
        let side = |x0: usize| -> Vec<[u8; 3]> {
            (0..h as usize)
                .map(|y| {
                    let mut s = [0u32; 3];
                    for x in x0..x0 + 3 {
                        let o = (y * 6 + x) * 4;
                        s[0] += px[o + 2] as u32;
                        s[1] += px[o + 1] as u32;
                        s[2] += px[o] as u32;
                    }
                    [(s[0] / 3) as u8, (s[1] / 3) as u8, (s[2] / 3) as u8]
                })
                .collect()
        };
        let (l, r) = (left_ok.then(|| side(0)), right_ok.then(|| side(3)));
        let l = l.or_else(|| r.clone())?;
        let r = r.unwrap_or_else(|| l.clone());
        Some((l, r))
    }
}

/// Windows' taskbar colour when the screen cannot be read: the light or dark theme's (Personalize\SystemUsesLightTheme).
pub fn theme_colour() -> [u8; 3] {
    let light = crate::settings::reg_dword(windows::Win32::System::Registry::HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme") == Some(1);
    if light { [0xEE, 0xEE, 0xEE] } else { [0x1C, 0x1C, 0x1C] }
}

static FG_CB: std::sync::Mutex<Option<fn()>> = std::sync::Mutex::new(None);

unsafe extern "system" fn on_fg(_h: windows::Win32::UI::Accessibility::HWINEVENTHOOK, _e: u32, _w: HWND, _o: i32, _c: i32, _t: u32, _ms: u32) {
    let cb = FG_CB.lock().ok().and_then(|g| *g);
    if let Some(f) = cb {
        f();
    }
}

/// Call `cb` on this thread (it must pump messages) whenever another window comes to the front: a click on the
/// taskbar puts it above our clock, and the clock goes back on top at once. Returns the hook (for `unwatch`).
pub fn watch_foreground(cb: fn()) -> isize {
    use windows::Win32::UI::Accessibility::SetWinEventHook;
    if let Ok(mut g) = FG_CB.lock() {
        *g = Some(cb);
    }
    unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_fg), 0, 0, WINEVENT_OUTOFCONTEXT).0 as isize }
}

pub fn unwatch(h: isize) {
    if h != 0 {
        unsafe {
            let _ = windows::Win32::UI::Accessibility::UnhookWinEvent(windows::Win32::UI::Accessibility::HWINEVENTHOOK(h as *mut _));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// where our clock goes: pure rules, tested with made-up rectangles

/// What was seen of one taskbar now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// the taskbar window, in screen pixels
    pub tray: RECT,
    pub tray_visible: bool,
    /// its monitor
    pub monitor: RECT,
    /// the clock relative to the taskbar's top-left corner, and the taskbar's size when that was read
    pub clock: Option<(RECT, (i32, i32))>,
    /// a full-screen app is in front on this monitor
    pub fullscreen: bool,
    /// the taskbar did not move since the last look (it slides when it auto-hides)
    pub stable: bool,
    /// Rust Taskbar runs (the Windows taskbar is hidden by it): we stay away
    pub dormant: bool,
}

/// Where our clock window goes (screen pixels), or None: hidden.
pub fn place(s: &Seen) -> Option<RECT> {
    if s.dormant || !s.tray_visible || s.fullscreen || !s.stable {
        return None;
    }
    let (rel, size) = s.clock?;
    // the taskbar changed size since the clock was read (a new DPI or resolution): wait for a fresh read
    if size != (s.tray.right - s.tray.left, s.tray.bottom - s.tray.top) {
        return None;
    }
    let r = RECT { left: s.tray.left + rel.left, top: s.tray.top + rel.top, right: s.tray.left + rel.right, bottom: s.tray.top + rel.bottom };
    if r.right <= r.left || r.bottom <= r.top {
        return None;
    }
    // all of it on the monitor: a taskbar that auto-hid (slid out) or is sliding back shows no clock
    let inside = r.left >= s.monitor.left && r.top >= s.monitor.top && r.right <= s.monitor.right && r.bottom <= s.monitor.bottom;
    inside.then_some(r)
}

/// The clock relative to its taskbar (what `Seen::clock` holds), from two screen rectangles read at the same time.
pub fn relative(clock: &RECT, tray: &RECT) -> (RECT, (i32, i32)) {
    (RECT { left: clock.left - tray.left, top: clock.top - tray.top, right: clock.right - tray.left, bottom: clock.bottom - tray.top }, (tray.right - tray.left, tray.bottom - tray.top))
}

/// Is `top` (our window) above `other` in the z order? `above` lists the windows from the top down.
pub fn is_above(order_top_down: &[isize], top: isize, other: isize) -> bool {
    match (order_top_down.iter().position(|h| *h == top), order_top_down.iter().position(|h| *h == other)) {
        (Some(a), Some(b)) => a < b,
        (Some(_), None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(l: i32, t: i32, rr: i32, b: i32) -> RECT {
        RECT { left: l, top: t, right: rr, bottom: b }
    }
    /// his PC: 1920x1080 at 100 %, taskbar 48 px, clock button 1834,1032 .. 1904,1080 (read with UI Automation)
    fn seen() -> Seen {
        let tray = r(0, 1032, 1920, 1080);
        Seen { tray, tray_visible: true, monitor: r(0, 0, 1920, 1080), clock: Some(relative(&r(1834, 1032, 1904, 1080), &tray)), fullscreen: false, stable: true, dormant: false }
    }

    #[test]
    fn sits_on_the_clock() {
        assert!(rect_eq(&place(&seen()).unwrap(), &r(1834, 1032, 1904, 1080)));
    }

    #[test]
    fn hides_when_it_should() {
        let changes: [fn(&mut Seen); 5] = [|s| s.tray_visible = false, |s| s.fullscreen = true, |s| s.stable = false, |s| s.dormant = true, |s| s.clock = None];
        for f in changes {
            let mut s = seen();
            f(&mut s);
            assert!(place(&s).is_none());
        }
    }

    #[test]
    fn auto_hide_slide() {
        // auto-hidden: the taskbar slid down, 2 px stay on the screen
        let mut s = seen();
        s.tray = r(0, 1078, 1920, 1126);
        assert!(place(&s).is_none());
        // half way back: still hidden
        s.tray = r(0, 1050, 1920, 1098);
        assert!(place(&s).is_none());
        // back in place: the clock follows the taskbar
        s.tray = r(0, 1032, 1920, 1080);
        assert!(rect_eq(&place(&s).unwrap(), &r(1834, 1032, 1904, 1080)));
    }

    #[test]
    fn new_size_waits_for_a_fresh_read() {
        // 150 %: the taskbar is 72 px; the old read (48 px) is not used
        let mut s = seen();
        s.tray = r(0, 1008, 1920, 1080);
        assert!(place(&s).is_none());
        // the new read
        s.clock = Some(relative(&r(1797, 1008, 1902, 1080), &s.tray));
        assert!(rect_eq(&place(&s).unwrap(), &r(1797, 1008, 1902, 1080)));
    }

    #[test]
    fn second_monitor_left_and_taskbar_at_top() {
        // a monitor left of the main one (negative x), 2560x1440 at 150 %
        let tray = r(-2560, 1368, 0, 1440);
        let s = Seen { tray, tray_visible: true, monitor: r(-2560, 0, 0, 1440), clock: Some(relative(&r(-120, 1368, -18, 1440), &tray)), fullscreen: false, stable: true, dormant: false };
        assert!(rect_eq(&place(&s).unwrap(), &r(-120, 1368, -18, 1440)));
        // a taskbar moved to the top (old Windows, or a tool)
        let tray = r(0, 0, 1920, 48);
        let s = Seen { tray, monitor: r(0, 0, 1920, 1080), clock: Some(relative(&r(1834, 0, 1904, 48), &tray)), ..seen() };
        assert!(rect_eq(&place(&s).unwrap(), &r(1834, 0, 1904, 48)));
        // the clock of a monitor on the right is never put on the main one
        let tray = r(1920, 1032, 3840, 1080);
        let s = Seen { tray, monitor: r(1920, 0, 3840, 1080), clock: Some(relative(&r(3754, 1032, 3824, 1080), &tray)), ..seen() };
        let p = place(&s).unwrap();
        assert!(p.left >= 1920 && rect_eq(&p, &r(3754, 1032, 3824, 1080)));
    }

    #[test]
    fn wider_clock_text_moves_its_left_edge() {
        // 9:59 -> 10:00: Windows' clock grows to the left; the next read is used as is
        let mut s = seen();
        s.clock = Some(relative(&r(1826, 1032, 1904, 1080), &s.tray));
        assert!(rect_eq(&place(&s).unwrap(), &r(1826, 1032, 1904, 1080)));
    }

    #[test]
    fn z_order() {
        assert!(is_above(&[5, 9, 2], 5, 9));
        assert!(!is_above(&[9, 5, 2], 5, 9));
        assert!(is_above(&[5, 2], 5, 9));
        assert!(!is_above(&[9, 2], 5, 9));
    }

    #[test]
    fn explorer_only() {
        assert!(is_explorer(r"C:\Windows\explorer.exe") && is_explorer(r"C:\WINDOWS\Explorer.EXE"));
        assert!(!is_explorer(r"C:\Users\x\AppData\Local\Programs\Rust Taskbar\RustTaskbar.exe") && !is_explorer(""));
    }
}
