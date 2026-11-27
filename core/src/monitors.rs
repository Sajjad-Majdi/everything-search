//! Monitors: rectangles, work areas, DPI, and where each monitor's bar goes.
//!
//! Sajjad (2026-11-20): maximized windows run UNDER the floating bar (like macOS). No space is reserved; the bar
//! is a top-most layer over the bottom of each monitor. `bar_rect` only says where the bar window sits.
use crate::util::rect_json;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;

/// Bar strip height at 100% scale (plan: islands 38 px, 5 px above the edge, 48 px strip).
pub const BAR_STRIP_PX: i32 = 48;

#[derive(Clone, Debug)]
pub struct Monitor {
    pub handle: isize,
    pub device: String,
    pub rect: RECT,
    pub work: RECT,
    pub primary: bool,
    pub dpi: u32,
}

impl Monitor {
    pub fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }
    /// Where this monitor's bar window goes (physical pixels).
    pub fn bar_rect(&self) -> RECT {
        bar_rect(&self.rect, self.dpi)
    }
    /// Narrow monitor: compact bar form (plan: < ~1500 px, measured in DIPs, chosen once per monitor).
    pub fn compact(&self) -> bool {
        ((self.rect.right - self.rect.left) as f32 / self.scale()) < 1500.0
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "handle": self.handle, "device": self.device, "primary": self.primary,
            "rect": rect_json(&self.rect), "work": rect_json(&self.work), "dpi": self.dpi,
            "scale": self.scale(), "bar": rect_json(&self.bar_rect()), "compact": self.compact(),
        })
    }
}

/// The bar strip for a monitor rectangle at a DPI: full width, BAR_STRIP_PX scaled, at the bottom edge.
pub fn bar_rect(mon: &RECT, dpi: u32) -> RECT {
    let h = (BAR_STRIP_PX as f32 * dpi as f32 / 96.0).round() as i32;
    RECT { left: mon.left, top: mon.bottom - h, right: mon.right, bottom: mon.bottom }
}

unsafe extern "system" fn enum_proc(hm: HMONITOR, _dc: HDC, _r: *mut RECT, lp: LPARAM) -> windows::core::BOOL {
    let out = unsafe { &mut *(lp.0 as *mut Vec<Monitor>) };
    if let Some(m) = info(hm) {
        out.push(m);
    }
    windows::core::BOOL(1)
}

pub fn info(hm: HMONITOR) -> Option<Monitor> {
    unsafe {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(hm, &mut mi as *mut _ as *mut MONITORINFO).as_bool() {
            return None;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() {
            dx = 96;
        }
        Some(Monitor {
            handle: hm.0 as isize,
            device: crate::util::from_wide(&mi.szDevice),
            rect: mi.monitorInfo.rcMonitor,
            work: mi.monitorInfo.rcWork,
            primary: mi.monitorInfo.dwFlags & 1 != 0, // MONITORINFOF_PRIMARY
            dpi: dx,
        })
    }
}

/// Every monitor, primary first, then left to right.
pub fn list() -> Vec<Monitor> {
    let mut v: Vec<Monitor> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(enum_proc), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|m| (!m.primary, m.rect.left, m.rect.top));
    v
}

/// Monitor of a window (nearest).
pub fn of_window(h: HWND) -> Option<Monitor> {
    unsafe { info(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) }
}

/// Index in `list()` of the monitor that holds most of `r` (None when off every monitor).
pub fn index_for_rect(mons: &[Monitor], r: &RECT) -> Option<usize> {
    let mut best = (0i64, None);
    for (i, m) in mons.iter().enumerate() {
        let a = overlap(&m.rect, r);
        if a > best.0 {
            best = (a, Some(i));
        }
    }
    best.1
}

pub fn overlap(a: &RECT, b: &RECT) -> i64 {
    let w = (a.right.min(b.right) - a.left.max(b.left)).max(0) as i64;
    let h = (a.bottom.min(b.bottom) - a.top.max(b.top)).max(0) as i64;
    w * h
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(l: i32, t: i32, rr: i32, b: i32) -> RECT {
        RECT { left: l, top: t, right: rr, bottom: b }
    }
    #[test]
    fn bar_rect_scales_with_dpi() {
        let m = r(0, 0, 2560, 1440);
        let b = bar_rect(&m, 96);
        assert_eq!((b.top, b.bottom, b.left, b.right), (1392, 1440, 0, 2560));
        let b = bar_rect(&m, 144); // 150%
        assert_eq!(b.bottom - b.top, 72);
        let m2 = r(-1920, 200, 0, 1280);
        let b = bar_rect(&m2, 120); // 125%: 60 px
        assert_eq!((b.left, b.top, b.right, b.bottom), (-1920, 1220, 0, 1280));
    }
    #[test]
    fn picks_monitor_with_most_overlap() {
        let mons = vec![
            Monitor { handle: 1, device: "A".into(), rect: r(0, 0, 1920, 1080), work: r(0, 0, 1920, 1080), primary: true, dpi: 96 },
            Monitor { handle: 2, device: "B".into(), rect: r(1920, 0, 3840, 1080), work: r(1920, 0, 3840, 1080), primary: false, dpi: 96 },
        ];
        assert_eq!(index_for_rect(&mons, &r(1800, 10, 2400, 500)), Some(1));
        assert_eq!(index_for_rect(&mons, &r(10, 10, 100, 100)), Some(0));
        assert_eq!(index_for_rect(&mons, &r(-500, 0, -10, 10)), None);
    }
    #[test]
    fn compact_uses_dips() {
        let m = Monitor { handle: 1, device: "A".into(), rect: r(0, 0, 2560, 1600), work: r(0, 0, 2560, 1600), primary: true, dpi: 192 };
        assert!(m.compact()); // 1280 DIPs
        let m = Monitor { dpi: 96, ..m };
        assert!(!m.compact());
    }
}
