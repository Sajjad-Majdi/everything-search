//! Full-screen detection: the bar on a monitor steps away while the foreground app covers that monitor.
//!
//! Because the work area is the whole monitor (windows run under the bar), a MAXIMIZED window also covers the
//! monitor. It is not full screen: full screen = covers the monitor and is not maximized, or is maximized with
//! no caption (F11 in browsers, games, video players).
use crate::util::*;
use serde_json::{Value, json};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Pure rule, for tests.
pub fn classify(win: &RECT, mon: &RECT, zoomed: bool, caption: bool) -> bool {
    let covers = win.left <= mon.left && win.top <= mon.top && win.right >= mon.right && win.bottom >= mon.bottom;
    covers && (!zoomed || !caption)
}

const NOT_APPS: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "RustTaskbarBar", "RustTaskbarOwner"];

/// Is `h` full screen? Returns its monitor handle when it is.
pub fn fullscreen_monitor(h: HWND) -> Option<isize> {
    unsafe {
        if h.is_invalid() || !IsWindowVisible(h).as_bool() || crate::winlist::cloaked(h) {
            return None;
        }
        if NOT_APPS.contains(&class_name(h).as_str()) {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        let hm = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(hm, &mut mi).as_bool() {
            return None;
        }
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let caption = style & WS_CAPTION.0 == WS_CAPTION.0;
        classify(&r, &mi.rcMonitor, IsZoomed(h).as_bool(), caption).then_some(hm.0 as isize)
    }
}

/// Windows' own view (presentation mode, D3D full screen, busy = a full-screen app).
pub fn notification_state() -> &'static str {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(QUNS_NOT_PRESENT) => "not_present",
        Ok(QUNS_BUSY) => "busy_fullscreen_app",
        Ok(QUNS_RUNNING_D3D_FULL_SCREEN) => "d3d_fullscreen",
        Ok(QUNS_PRESENTATION_MODE) => "presentation_mode",
        Ok(QUNS_ACCEPTS_NOTIFICATIONS) => "normal",
        Ok(QUNS_QUIET_TIME) => "quiet_time",
        Ok(QUNS_APP) => "app_fullscreen",
        _ => "unknown",
    }
}

pub fn probe() -> Value {
    let fg = unsafe { GetForegroundWindow() };
    json!({
        "foreground": fg.0 as isize, "class": class_name(fg), "title": window_text(fg),
        "fullscreen_monitor": fullscreen_monitor(fg), "windows_state": notification_state(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(l: i32, t: i32, rr: i32, b: i32) -> RECT {
        RECT { left: l, top: t, right: rr, bottom: b }
    }
    #[test]
    fn rules() {
        let m = r(0, 0, 1920, 1080);
        assert!(classify(&m, &m, false, false)); // game / video popup
        assert!(classify(&r(-1, -1, 1921, 1081), &m, false, true)); // borderless with a caption style
        assert!(!classify(&r(-8, -8, 1928, 1088), &m, true, true)); // maximized: runs under the bar
        assert!(classify(&m, &m, true, false)); // maximized without caption (F11)
        assert!(!classify(&r(0, 0, 1920, 1040), &m, false, false)); // not covering
        assert!(!classify(&m, &r(1920, 0, 3840, 1080), false, false)); // other monitor
    }
}
