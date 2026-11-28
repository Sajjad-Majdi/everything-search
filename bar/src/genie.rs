//! Genie: a window pours into its bar icon like into a funnel when it minimizes, and pours back out of it when the
//! bar restores it (Sajjad 2026-11-28: "like a black hole", as on macOS).
//!
//! How: DWM keeps the last picture of a minimized window. A click-through overlay over all screens holds N live
//! DWM thumbnails of the window, one per horizontal strip of it. Each frame every strip gets a narrower, lower place
//! on a funnel that ends in the icon. No pixels are copied; DWM draws it all.
//!
//! Windows' own animations stay on (maximize and restore keep theirs, Sajjad 2026-11-29). Its minimize flight goes
//! into the same icon under the strips (HSHELL_GETMINRECT); a restore the genie pours out tells Windows the window
//! comes from its own place, so nothing flies twice.
use crate::gfx::R;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Strips of the window: more is smoother at the funnel's edges.
/// (Sajjad 2026-11-29: faster, and finer: 56 strips showed big steps at the funnel's edges)
pub const STRIPS: usize = 140;
pub const MIN_S: f32 = 0.34;
pub const OUT_S: f32 = 0.30;
/// after a restore, how long the last picture covers Windows' own restore
pub const HOLD_S: f32 = 0.35;

/// One strip on the screen: source rows v0..v1 (0..1 of the window's height) and where they are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub v0: f32,
    pub v1: f32,
    pub dst: R,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn ease_in_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}

/// The genie's shape at `t` (0 = the window as it is, 1 = all of it inside the icon). First the window's lower
/// part bends into a funnel toward the icon, then the window slides down the funnel and is squeezed into the icon.
/// An icon above the window (a bar at the top) is the same picture upside down.
pub fn strips(from: R, to: R, t: f32, n: usize) -> Vec<Strip> {
    let up = to.cy() < from.cy();
    // work as if the icon were below: flip the y axis around 0 when it is above
    let fl = |r: R| if up { R::new(r.x, -r.b(), r.w, r.h) } else { r };
    let (from, to) = (fl(from), fl(to));
    let t = t.clamp(0.0, 1.0);
    // the funnel forms in the first part, the slide starts a little before it is done
    let bend = ease_in_out(t / 0.42);
    let slide = ease_in_out((t - 0.28) / 0.72);
    let span = (to.y - from.y).max(1.0);
    let edge = |y: f32| -> (f32, f32) {
        let u = smooth((y - from.y) / span) * bend;
        (from.x + (to.x - from.x) * u, from.r() + (to.r() - from.r()) * u)
    };
    // where a source row is drawn: slid down by the slide; past the icon's top it is squeezed into the icon
    let drop = (to.b() - from.y) * slide;
    let row_y = |v: f32| {
        let y = from.y + v * from.h + drop;
        if y <= to.y { y } else { (to.y + (y - to.y) * 0.12).min(to.b()) }
    };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (v0, v1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        let (y0, y1) = (row_y(v0), row_y(v1));
        if y1 - y0 < 0.25 {
            continue;
        }
        let (l, r) = edge((y0 + y1) / 2.0);
        let dst = R::new(l, y0, (r - l).max(1.0), y1 - y0);
        // flipped, the window's top row is the one nearest the icon: its rows count from the other end
        out.push(if up { Strip { v0: 1.0 - v1, v1: 1.0 - v0, dst: R::new(dst.x, -dst.b(), dst.w, dst.h) } } else { Strip { v0, v1, dst } });
    }
    out.sort_by(|a, b| a.v0.total_cmp(&b.v0));
    out
}

struct Run {
    src: isize,
    /// the window's own place and its icon, in screen pixels
    from: R,
    to: R,
    t0: std::time::Instant,
    dur: f32,
    /// true: pouring out of the icon (a restore); the window is restored when it ends
    out: bool,
    thumbs: Vec<isize>,
    size: (f32, f32),
    /// a restore: when the window was told to come back (its last picture stays on top until Windows' own
    /// restore has run under it)
    restored: Option<std::time::Instant>,
}

enum Cmd {
    Start { src: isize, icon: R, out: bool, reply: std::sync::mpsc::Sender<bool> },
    Stop,
}

/// The genie runs on its own thread: its overlay and DWM calls never hold up the bar's drawing (140 strips cost
/// about 7 ms a frame on the bar's thread, so the magnifier would drop frames).
pub struct Genie {
    tx: Option<std::sync::mpsc::Sender<Cmd>>,
    busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// average ms per frame of the last run (tests)
    pub last_ms: std::sync::Arc<std::sync::Mutex<f32>>,
    pub on: bool,
}

const CLASS: &str = "RustTaskbarGenie";

impl Genie {
    pub fn new() -> Genie {
        Genie { tx: None, busy: Default::default(), last_ms: Default::default(), on: false }
    }

    pub fn enable(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.stop();
        }
    }

    pub fn busy(&self) -> bool {
        self.busy.load(std::sync::atomic::Ordering::SeqCst)
    }

    fn sender(&mut self) -> Option<&std::sync::mpsc::Sender<Cmd>> {
        if self.tx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
            let (busy, last) = (self.busy.clone(), self.last_ms.clone());
            std::thread::Builder::new().name("genie".into()).spawn(move || Worker { hwnd: HWND::default(), origin: (0, 0), run: None, busy, last, frames: 0, spent: 0.0 }.serve(rx)).ok()?;
            self.tx = Some(tx);
        }
        self.tx.as_ref()
    }

    /// Start pouring `src` into `icon` (screen pixels), or out of it (`out`: a restore; the window is restored
    /// at the end). False when it cannot (no picture of the window): the caller just minimizes or restores.
    pub fn start(&mut self, src: isize, icon: R, out: bool) -> bool {
        if !self.on {
            return false;
        }
        let (reply, rx) = std::sync::mpsc::channel();
        let Some(tx) = self.sender() else { return false };
        if tx.send(Cmd::Start { src, icon, out, reply }).is_err() {
            self.tx = None;
            return false;
        }
        rx.recv_timeout(std::time::Duration::from_millis(400)).unwrap_or(false)
    }

    pub fn stop(&mut self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Cmd::Stop);
        }
    }
}

struct Worker {
    hwnd: HWND,
    origin: (i32, i32),
    run: Option<Run>,
    busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    last: std::sync::Arc<std::sync::Mutex<f32>>,
    frames: u32,
    spent: f32,
}

impl Worker {
    fn serve(mut self, rx: std::sync::mpsc::Receiver<Cmd>) {
        use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
        loop {
            // the overlay's own messages (a setting broadcast must never wait on this thread)
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            let cmd = if self.run.is_some() {
                // one step per compositor frame (a hidden desktop has none: at most 20 ms)
                unsafe {
                    let _ = windows::Win32::Graphics::DirectComposition::DCompositionWaitForCompositorClock(None, 20);
                }
                match rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match rx.recv_timeout(std::time::Duration::from_millis(50)) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            };
            match cmd {
                Some(Cmd::Start { src, icon, out, reply }) => {
                    let ok = self.start(src, icon, out);
                    let _ = reply.send(ok);
                }
                Some(Cmd::Stop) => self.stop(),
                None => {}
            }
            if self.run.is_some() {
                let t0 = std::time::Instant::now();
                self.frame();
                self.frames += 1;
                self.spent += t0.elapsed().as_secs_f32() * 1000.0;
            }
        }
    }

    fn overlay(&mut self) -> Option<HWND> {
        unsafe {
            let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            let (w, h) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
            if self.hwnd.is_invalid() || !IsWindow(Some(self.hwnd)).as_bool() {
                let inst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok()?;
                let cls = rtbcore::util::wide(CLASS);
                let wc = WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: inst.into(), lpszClassName: windows::core::PCWSTR(cls.as_ptr()), ..Default::default() };
                RegisterClassW(&wc);
                // click-through, never focused, nothing of its own drawn: only the thumbnails show
                let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP;
                self.hwnd = CreateWindowExW(ex, windows::core::PCWSTR(cls.as_ptr()), windows::core::PCWSTR(cls.as_ptr()), WS_POPUP, x, y, w, h, None, None, Some(inst.into()), None).ok()?;
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
                // its own showing and hiding never animates
                let off = windows::core::BOOL(1);
                let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as *const _, 4);
            } else {
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
            }
            self.origin = (x, y);
            Some(self.hwnd)
        }
    }

    fn start(&mut self, src: isize, icon: R, out: bool) -> bool {
        self.stop();
        let Some(from) = normal_rect(src) else { return false };
        let Some(ov) = self.overlay() else { return false };
        let mut thumbs = vec![];
        let mut size = (0.0, 0.0);
        unsafe {
            for _ in 0..STRIPS {
                match DwmRegisterThumbnail(ov, HWND(src as *mut _)) {
                    Ok(th) => thumbs.push(th),
                    Err(_) => break,
                }
            }
            if let Some(th) = thumbs.first() {
                if let Ok(sz) = DwmQueryThumbnailSourceSize(*th) {
                    size = (sz.cx as f32, sz.cy as f32);
                }
            }
        }
        if thumbs.len() < STRIPS || size.0 < 8.0 || size.1 < 8.0 {
            for th in thumbs {
                let _ = unsafe { DwmUnregisterThumbnail(th) };
            }
            return false;
        }
        // DWM's picture may be a little bigger than the placement (the invisible resize borders): keep it centred
        let from = R::new(from.cx() - size.0 / 2.0, from.cy() - size.1 / 2.0, size.0, size.1);
        self.run = Some(Run { src, from, to: icon, t0: std::time::Instant::now(), dur: if out { OUT_S } else { MIN_S }, out, thumbs, size, restored: None });
        self.frames = 0;
        self.spent = 0.0;
        self.busy.store(true, std::sync::atomic::Ordering::SeqCst);
        self.place();
        unsafe {
            let _ = ShowWindow(ov, SW_SHOWNOACTIVATE);
        }
        true
    }

    fn frame(&mut self) {
        let Some(r) = self.run.as_mut() else { return };
        let k = r.t0.elapsed().as_secs_f32() / r.dur;
        if k >= 1.0 {
            if r.out && r.restored.is_none() {
                // the window comes back right under the last picture, which stays until it is fully back; Windows is
                // told it comes from its own place (no second flight out of the icon)
                let h = HWND(r.src as *mut _);
                if let Some(n) = normal_rect(r.src) {
                    rtbcore::winlist::min_rect_override(r.src, [n.x as i16, n.y as i16, n.r() as i16, n.b() as i16]);
                }
                unsafe {
                    let _ = ShowWindowAsync(h, SW_RESTORE);
                    SwitchToThisWindow(h, true);
                }
                r.restored = Some(std::time::Instant::now());
            }
            // Windows hides the window for a moment and plays its own short restore under the picture (Sajjad
            // 2026-11-29: the window blinked out and in again after the genie): the picture stays 0.35 s longer
            if !r.out || r.restored.is_some_and(|t| t.elapsed().as_secs_f32() > HOLD_S) {
                self.stop();
                return;
            }
        }
        self.place();
    }

    fn place(&mut self) {
        let Some(r) = self.run.as_ref() else { return };
        let k = (r.t0.elapsed().as_secs_f32() / r.dur).min(1.0);
        let t = if r.out { 1.0 - k } else { k };
        let (ox, oy) = (self.origin.0 as f32, self.origin.1 as f32);
        let list = strips(r.from, r.to, t, STRIPS);
        // the last bit fades into the icon
        let op = (255.0 * (1.0 - smooth((t - 0.82) / 0.18))) as u8;
        let mut at: Vec<Option<&Strip>> = vec![None; r.thumbs.len()];
        for s in &list {
            if let Some(x) = at.get_mut((s.v0 * STRIPS as f32).round() as usize) {
                *x = Some(s);
            }
        }
        for (i, th) in r.thumbs.iter().enumerate() {
            // one pixel of overlap downward: no seam between strips
            let props = match at[i] {
                Some(s) => DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
                    rcDestination: RECT { left: (s.dst.x - ox).round() as i32, top: (s.dst.y - oy).round() as i32, right: (s.dst.r() - ox).round() as i32, bottom: (s.dst.b() - oy).round() as i32 + 1 },
                    rcSource: RECT { left: 0, top: (s.v0 * r.size.1).round() as i32, right: r.size.0 as i32, bottom: (s.v1 * r.size.1).round() as i32 },
                    opacity: op,
                    fVisible: true.into(),
                    fSourceClientAreaOnly: false.into(),
                    ..Default::default()
                },
                None => DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE, fVisible: false.into(), ..Default::default() },
            };
            unsafe {
                let _ = DwmUpdateThumbnailProperties(*th, &props);
            }
        }
    }

    fn stop(&mut self) {
        if let Some(r) = self.run.take() {
            for th in r.thumbs {
                let _ = unsafe { DwmUnregisterThumbnail(th) };
            }
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            if self.frames > 0 {
                if let Ok(mut g) = self.last.lock() {
                    *g = self.spent / self.frames as f32;
                }
            }
        }
        self.busy.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// Where a window is when it is not minimized (screen pixels): its normal place, or its screen's work area when
/// it comes back maximized.
pub fn normal_rect(hwnd: isize) -> Option<R> {
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let h = HWND(hwnd as *mut _);
        let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(h, &mut wp).ok()?;
        let n = wp.rcNormalPosition;
        let mon = MonitorFromRect(&n, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let zoomed = IsZoomed(h).as_bool() || (IsIconic(h).as_bool() && wp.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0);
        let rc = if zoomed {
            mi.rcWork
        } else if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            n
        } else {
            // a normal window's placement is in work-area coordinates
            let (dx, dy) = (mi.rcWork.left - mi.rcMonitor.left, mi.rcWork.top - mi.rcMonitor.top);
            RECT { left: n.left + dx, top: n.top + dy, right: n.right + dx, bottom: n.bottom + dy }
        };
        let r = R::new(rc.left as f32, rc.top as f32, (rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32);
        (r.w >= 8.0 && r.h >= 8.0).then_some(r)
    }
}

fn note_path() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("RustTaskbar").join("min-anim-off")
}

/// 0.4.8 switched Windows' minimize animation off for the session; if it did not live to switch it back, do it now.
pub fn repair_after_crash() {
    if note_path().exists() {
        set_sys_min_anim(true);
        let _ = std::fs::remove_file(note_path());
    }
}

/// For this sign-in only: no SPIF_UPDATEINIFILE, the user's saved setting is never changed.
fn set_sys_min_anim(on: bool) {
    let mut ai = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: on as i32 };
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETANIMATION, ai.cbSize, Some(&mut ai as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_as_the_window_and_ends_in_the_icon() {
        let from = R::new(200.0, 100.0, 1000.0, 700.0);
        let icon = R::new(900.0, 1030.0, 44.0, 44.0);
        let a = strips(from, icon, 0.0, STRIPS);
        assert_eq!(a.len(), STRIPS);
        for s in &a {
            assert!((s.dst.x - from.x).abs() < 0.5 && (s.dst.r() - from.r()).abs() < 0.5);
        }
        assert!((a[0].dst.y - from.y).abs() < 0.5 && (a.last().unwrap().dst.b() - from.b()).abs() < 0.5);
        // the end: nothing left outside the icon
        for s in strips(from, icon, 1.0, STRIPS) {
            assert!(s.dst.x >= icon.x - 0.5 && s.dst.r() <= icon.r() + 0.5 && s.dst.y >= icon.y - 0.5 && s.dst.b() <= icon.b() + 0.5, "{s:?}");
        }
        // half way: lower strips are narrower than upper ones (a funnel), rows stay in order, nothing overlaps
        let m = strips(from, icon, 0.5, STRIPS);
        assert!(m.last().unwrap().dst.w < m[0].dst.w);
        for w in m.windows(2) {
            assert!(w[1].dst.y >= w[0].dst.b() - 0.5);
        }
    }

    /// Prints the shape at a few moments (for a picture of it): cargo test genie_dump -- --ignored --nocapture
    #[test]
    #[ignore]
    fn genie_dump() {
        let from = R::new(360.0, 120.0, 1200.0, 760.0);
        let icon = R::new(1010.0, 1022.0, 44.0, 44.0);
        for t in [0.0f32, 0.15, 0.3, 0.45, 0.6, 0.75, 0.9] {
            for s in strips(from, icon, t, STRIPS) {
                println!("G {t} {} {} {} {} {} {}", s.v0, s.v1, s.dst.x, s.dst.y, s.dst.w, s.dst.h);
            }
        }
    }

    #[test]
    fn an_icon_above_is_the_same_funnel_upside_down() {
        let from = R::new(200.0, 300.0, 800.0, 600.0);
        let icon = R::new(600.0, 4.0, 40.0, 40.0);
        for s in strips(from, icon, 1.0, STRIPS) {
            assert!(s.dst.y >= icon.y - 0.5 && s.dst.b() <= icon.b() + 0.5, "{s:?}");
        }
        let m = strips(from, icon, 0.5, STRIPS);
        assert!(m[0].dst.w < m.last().unwrap().dst.w);
    }
}
