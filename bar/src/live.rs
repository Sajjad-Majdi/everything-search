//! The running bar: one window per monitor (shaped to its islands), the launcher and quick panel windows, the
//! taskbar owner thread, the tray host, the progress pipe, window events and a 1 s tick.
//!
//! Every window is drawn by Direct2D into a DirectComposition swap chain (premultiplied alpha) and shaped with a
//! window region (clicks between islands go to the windows below). The glass blur behind is DWM's acrylic
//! (SetWindowCompositionAttribute); our tint, sheen and light edge are drawn on top.
use crate::gfx::*;
use crate::model::*;
use crate::theme::Theme;
use crate::ui::*;
use rtbcore::settings::Mode;
use rtbcore::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

const WM_STATUS: u32 = WM_APP + 10;
const WM_APPS: u32 = WM_APP + 11;
const WM_ACTS: u32 = WM_APP + 12;
const WM_WINS: u32 = WM_APP + 13;
const WM_WINKEY: u32 = WM_APP + 14;
/// quit cleanly (also sent by `rtb quit` to the window of class RustTaskbarMain)
pub const WM_RTB_QUIT: u32 = WM_APP + 20;
const MAIN_CLASS: &str = "RustTaskbarMain";
const T_TICK: usize = 1;
const T_QUIT: usize = 2;
const T_ANIM: usize = 3;
const T_PREVIEW: usize = 4;
const T_PREVIEW_CLOSE: usize = 5;

/// Run the 60 fps animation timer (stops itself when nothing moves).
fn start_anim() {
    let main = HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _);
    unsafe {
        SetTimer(Some(main), T_ANIM, 15, None);
    }
}

/// A DWM live thumbnail of `src` drawn into `dst` at `r` (window coordinates), keeping its shape.
fn thumbnail(dst: HWND, src: HWND, r: R) -> Option<isize> {
    use windows::Win32::Graphics::Dwm::*;
    unsafe {
        let th = DwmRegisterThumbnail(dst, src).ok()?;
        let sz = DwmQueryThumbnailSourceSize(th).unwrap_or_default();
        let (sw, sh) = (sz.cx.max(1) as f32, sz.cy.max(1) as f32);
        let k = (r.w / sw).min(r.h / sh);
        let (w, h) = (sw * k, sh * k);
        let (x, y) = (r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0);
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 },
            opacity: 255,
            fVisible: true.into(),
            fSourceClientAreaOnly: false.into(),
            ..Default::default()
        };
        let _ = DwmUpdateThumbnailProperties(th, &props);
        Some(th)
    }
}
const WM_MOUSELEAVE: u32 = 0x02A3;
const BAR_CLASS: &str = "RustTaskbarBar";
const PANEL_CLASS: &str = "RustTaskbarPanel";

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy, PartialEq, Debug)]
enum PanelKind {
    Start,
    Launcher,
    Quick,
    Tray,
    /// right-click menu of dock item i
    Menu(usize),
    /// right-click menu of workspace i
    WsMenu(usize),
    Settings,
    /// window previews of dock item i (never takes the focus)
    Preview(usize),
}

struct Surface {
    hwnd: HWND,
    cv: Canvas<'static>,
    swap: Option<Swap>,
    icons: IconCache,
}

/// One island = one window of exactly its size (DWM's acrylic ignores window regions: a strip-wide window
/// blurred the gaps between islands too).
struct Island {
    surf: Surface,
    /// in strip coordinates
    rect: R,
}

struct Bar {
    isl: Vec<Island>,
    mon: monitors::Monitor,
    origin: (i32, i32),
    size: (i32, i32),
    lay: BarLayout,
    dock: Vec<DockItem>,
    hover: Option<Hit>,
    hidden_for_fullscreen: bool,
    /// hover plate gliding: from, to, start
    glide: Option<(R, R, std::time::Instant)>,
    /// a dock item waiting for its preview (hover delay)
    preview_wait: Option<usize>,
}

struct Panel {
    kind: PanelKind,
    surf: Surface,
    bar: usize,
    origin: (i32, i32),
    /// the panel itself, in monitor coordinates; the window is exactly this size (acrylic covers only it)
    rect: R,
    hits: Vec<(R, Hit)>,
    hover: Option<Hit>,
    power_armed: Option<usize>,
    sliders: Vec<R>,
    drag: Option<usize>,
    /// opening time (motion)
    born: std::time::Instant,
    rise: i32,
    /// DWM thumbnails in a preview, and the frames they were made for
    thumbs: Vec<isize>,
    thumbs_for: Vec<(R, isize)>,
}

struct App {
    dev: &'static Dev,
    /// text measuring for layout (no target)
    meas: Canvas<'static>,
    m: Model,
    bars: Vec<Bar>,
    panel: Option<Panel>,
    acts: Arc<Mutex<progress::Activities>>,
    status_slot: Arc<Mutex<Option<Status>>>,
    apps_slot: Arc<Mutex<Option<Vec<rtbcore::apps::App>>>>,
    meter: meter::Meter,
    last_minute: String,
    no_layout_fix: bool,
    tray_on: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

// ---------------------------------------------------------------------------------------------------------------
// window helpers

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    gradient: u32,
    anim: u32,
}

#[repr(C)]
struct CompAttr {
    attrib: u32,
    data: *mut core::ffi::c_void,
    size: usize,
}

/// DWM acrylic blur behind the window (undocumented SetWindowCompositionAttribute; silently skipped when missing).
fn set_acrylic(h: HWND, on: bool) {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe {
        let Ok(u) = LoadLibraryW(windows::core::w!("user32.dll")) else { return };
        let Some(f) = GetProcAddress(u, windows::core::s!("SetWindowCompositionAttribute")) else { return };
        let f: unsafe extern "system" fn(HWND, *mut CompAttr) -> BOOL32 = std::mem::transmute(f);
        // ACCENT_ENABLE_ACRYLICBLURBEHIND with an almost clear tint: our own tint is drawn on top
        let mut p = AccentPolicy { state: if on { 4 } else { 0 }, flags: 0, gradient: 0x0110_1010, anim: 0 };
        let mut d = CompAttr { attrib: 19, data: &mut p as *mut _ as *mut _, size: size_of::<AccentPolicy>() };
        f(h, &mut d);
    }
}
type BOOL32 = i32;

fn create_window(class: &str, ex: WINDOW_EX_STYLE, x: i32, y: i32, w: i32, h: i32) -> Option<HWND> {
    unsafe {
        let inst = GetModuleHandleW(None).ok()?;
        let cls = rtbcore::util::wide(class);
        CreateWindowExW(ex | WS_EX_NOREDIRECTIONBITMAP, PCWSTR(cls.as_ptr()), PCWSTR(cls.as_ptr()), WS_POPUP, x, y, w, h, None, None, Some(inst.into()), None).ok()
    }
}

fn set_region(h: HWND, rects: &[(i32, i32, i32, i32)], rad: i32) {
    unsafe {
        let rgn = CreateRectRgn(0, 0, 0, 0);
        for &(l, t, r, b) in rects {
            let one = CreateRoundRectRgn(l, t, r + 1, b + 1, rad, rad);
            let _ = CombineRgn(Some(rgn), Some(rgn), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        // the system owns the region after this call
        SetWindowRgn(h, Some(rgn), true);
    }
}

fn surface(dev: &'static Dev, hwnd: HWND, w: i32, h: i32) -> Option<Surface> {
    let cv = Canvas::new(dev).ok()?;
    let swap = Swap::new(dev, &cv, hwnd, w as u32, h as u32).ok();
    Some(Surface { hwnd, cv, swap, icons: IconCache(HashMap::new()) })
}

fn bar_theme(m: &Model) -> Theme {
    Theme::new(m.dark(), m.accent())
}

// ---------------------------------------------------------------------------------------------------------------
// building

impl App {
    fn destroy_bars(&mut self) {
        for b in self.bars.drain(..) {
            for i in b.isl {
                unsafe {
                    let _ = DestroyWindow(i.surf.hwnd);
                }
            }
        }
    }

    fn build_bars(&mut self) {
        self.destroy_bars();
        for mon in monitors::list() {
            let s = mon.scale();
            let strip = ((ISL_H + EDGE * 2.0) * s).ceil() as i32;
            let (x, w) = (mon.rect.left, mon.rect.right - mon.rect.left);
            // the status island at the top (option) needs the whole height
            let (y, h) = if self.m.cfg.status_top { (mon.rect.top, mon.rect.bottom - mon.rect.top) } else { (mon.rect.bottom - strip, strip) };
            self.bars.push(Bar { isl: vec![], mon, origin: (x, y), size: (w, h), lay: BarLayout::default(), dock: vec![], hover: None, hidden_for_fullscreen: false, glide: None, preview_wait: None });
        }
    }

    fn paint_bar(&mut self, i: usize) {
        let t = bar_theme(&self.m);
        let Some(b) = self.bars.get_mut(i) else { return };
        let s = b.mon.scale();
        let monitor = if monitors::list().len() > 1 { Some(b.mon.handle) } else { None };
        b.dock = dock(&self.m.cfg.pins, &self.m.apps, &self.m.windows, self.m.fg, monitor);
        let (w, h) = (b.size.0 as f32, b.size.1 as f32);
        let lay = layout_bar(&self.meas, &self.m, &b.dock, w, h, s);
        // motion: the hover plate glides between tiles in 120 ms
        self.m.hover_glide = match b.glide {
            Some((from, to, t0)) => {
                let k = (t0.elapsed().as_secs_f32() / 0.12).min(1.0);
                let e = 1.0 - (1.0 - k).powi(3);
                if k >= 1.0 {
                    b.glide = None;
                    None
                } else {
                    Some(R::new(from.x + (to.x - from.x) * e, from.y + (to.y - from.y) * e, from.w + (to.w - from.w) * e, from.h + (to.h - from.h) * e))
                }
            }
            None => None,
        };
        let rects: Vec<R> = lay.islands().iter().map(|r| R::new(r.x.floor(), r.y.floor(), r.w.ceil(), r.h.ceil())).collect();
        // one window per island: add, remove, move and resize to match the layout
        while b.isl.len() > rects.len() {
            if let Some(i) = b.isl.pop() {
                unsafe {
                    let _ = DestroyWindow(i.surf.hwnd);
                }
            }
        }
        while b.isl.len() < rects.len() {
            let Some(hwnd) = create_window(BAR_CLASS, WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, 0, 0, 1, 1) else { break };
            set_acrylic(hwnd, self.m.cfg.blur);
            let Some(surf) = surface(self.dev, hwnd, 1, 1) else { break };
            b.isl.push(Island { surf, rect: R::default() });
        }
        for (k, isl) in b.isl.iter_mut().enumerate() {
            let r = rects[k];
            if r != isl.rect {
                isl.rect = r;
                unsafe {
                    let _ = SetWindowPos(isl.surf.hwnd, Some(HWND_TOPMOST), b.origin.0 + r.x as i32, b.origin.1 + r.y as i32, r.w as i32, r.h as i32, SWP_NOACTIVATE | if b.hidden_for_fullscreen { SWP_HIDEWINDOW } else { SWP_SHOWWINDOW });
                }
                if let Some(sw) = isl.surf.swap.as_mut() {
                    let _ = sw.resize(&isl.surf.cv, r.w as u32, r.h as u32);
                }
                // pills are fully round
                set_region(isl.surf.hwnd, &[(0, 0, r.w as i32, r.h as i32)], r.h.min(RAD * 2.0 * s) as i32);
            }
            let cv = &isl.surf.cv;
            unsafe {
                cv.dc.BeginDraw();
                cv.offset(0.0, 0.0);
                cv.clear(C(0.0, 0.0, 0.0, 0.0));
            }
            cv.offset(-r.x, -r.y);
            draw_bar(cv, &t, &mut self.m, &mut isl.surf.icons, &b.dock, &lay, s, None, b.hover);
            cv.offset(0.0, 0.0);
            unsafe {
                let _ = cv.dc.EndDraw(None, None);
            }
            if let Some(sw) = &isl.surf.swap {
                sw.present();
            }
        }
        b.lay = lay;
    }

    fn paint_all(&mut self) {
        for i in 0..self.bars.len() {
            self.paint_bar(i);
        }
        self.paint_panel();
    }

    fn open_panel(&mut self, kind: PanelKind, bar: usize) {
        self.close_panel();
        let Some(b) = self.bars.get(bar) else { return };
        let mon = b.mon.clone();
        let (x, y, w, h) = (mon.rect.left, mon.rect.top, mon.rect.right - mon.rect.left, mon.rect.bottom - mon.rect.top);
        // the window is made tiny and hidden; the first paint measures the panel and sizes the window to it,
        // so the blur behind covers the panel only (Sajjad: nothing else on the screen may blur)
        let _ = (w, h);
        let ex = if matches!(kind, PanelKind::Preview(_)) { WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE } else { WS_EX_TOOLWINDOW | WS_EX_TOPMOST };
        let Some(hwnd) = create_window(PANEL_CLASS, ex, x, y, 1, 1) else { return };
        set_acrylic(hwnd, self.m.cfg.blur);
        round_corners(hwnd);
        let Some(surf) = surface(self.dev, hwnd, 1, 1) else { return };
        if kind == PanelKind::Start {
            self.m.sel = 0;
            self.m.start_scroll = 0;
        }
        if kind == PanelKind::Launcher {
            self.m.query.clear();
            self.m.results = search::Results::default();
            self.m.sel = 0;
            self.m.recent = recent_files(5);
            self.no_layout_fix = false;
        }
        self.panel = Some(Panel { kind, surf, bar, origin: (x, y), rect: R::default(), hits: vec![], hover: None, power_armed: None, sliders: vec![], drag: None, born: std::time::Instant::now(), rise: 0, thumbs: vec![], thumbs_for: vec![] });
        self.paint_panel();
        unsafe {
            if matches!(kind, PanelKind::Preview(_)) {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE);
                let main = HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _);
                SetTimer(Some(main), T_PREVIEW_CLOSE, 250, None);
            } else {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
            }
        }
    }

    fn close_panel(&mut self) {
        if let Some(p) = self.panel.take() {
            unsafe {
                for th in p.thumbs {
                    let _ = windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail(th);
                }
                let _ = DestroyWindow(p.surf.hwnd);
            }
        }
    }

    fn paint_panel(&mut self) {
        let t = bar_theme(&self.m);
        let Some(p) = self.panel.as_mut() else { return };
        let Some(b) = self.bars.get(p.bar) else { return };
        let s = b.mon.scale();
        let (w, h) = ((b.mon.rect.right - b.mon.rect.left) as f32, (b.mon.rect.bottom - b.mon.rect.top) as f32);
        // islands in panel (monitor) coordinates
        let off_y = (b.origin.1 - p.origin.1) as f32;
        let shift = |r: R| R::new(r.x, r.y + off_y, r.w, r.h);
        let hit_rect = |want: Hit| b.lay.hits.iter().find(|(_, x)| *x == want).map(|(r, _)| shift(*r));
        // motion: a panel rises 10 px and fades in over 170 ms
        let k = (p.born.elapsed().as_secs_f32() / 0.17).min(1.0);
        let ease = 1.0 - (1.0 - k).powi(3);
        let cv = &p.surf.cv;
        let (ox, oy) = (p.rect.x, p.rect.y);
        unsafe {
            cv.dc.BeginDraw();
            cv.offset(0.0, 0.0);
            cv.clear(C(0.0, 0.0, 0.0, 0.0));
        }
        let layer = p.rect.w > 0.0 && ease < 1.0 && cv.push_opacity(R::new(0.0, 0.0, p.rect.w, p.rect.h), ease);
        cv.offset(-ox, -oy);
        let mut frames = vec![];
        let (panel_r, hits, sliders) = match p.kind {
            PanelKind::Launcher => {
                let l = draw_launcher(cv, &t, &mut self.m, &mut p.surf.icons, w, h, s, shift(b.lay.apps_isl).y, None);
                (l.panel, l.hits, vec![])
            }
            PanelKind::Start => {
                let l = draw_start(cv, &t, &mut self.m, &mut p.surf.icons, w, s, shift(b.lay.apps_isl), None);
                (l.panel, l.hits, vec![])
            }
            PanelKind::Quick => {
                let q = draw_quick(cv, &t, &mut self.m, &mut p.surf.icons, shift(b.lay.status_isl), s, None);
                (q.panel, q.hits, q.sliders)
            }
            PanelKind::Tray => {
                let anchor = hit_rect(Hit::Tray).unwrap_or(shift(b.lay.status_isl));
                draw_tray(cv, &t, &mut self.m, &mut p.surf.icons, anchor, s)
            }
            PanelKind::Menu(i) => {
                let rows = b.dock.get(i).map(dock_menu).unwrap_or_default();
                let anchor = hit_rect(Hit::Dock(i)).unwrap_or(shift(b.lay.apps_isl));
                let (r, hs) = draw_menu(cv, &t, &self.m, &rows, anchor, w, s, p.hover);
                (r, hs, vec![])
            }
            PanelKind::WsMenu(i) => {
                let rows = ws_menu(&self.m);
                let anchor = hit_rect(Hit::Workspace(i)).unwrap_or(shift(b.lay.ws_isl));
                let (r, hs) = draw_menu(cv, &t, &self.m, &rows, anchor, w, s, p.hover);
                (r, hs, vec![])
            }
            PanelKind::Settings => {
                let (r, hs) = draw_settings(cv, &t, &self.m, w, h, s, p.hover);
                (r, hs, vec![])
            }
            PanelKind::Preview(i) => {
                let d = b.dock.get(i).cloned().unwrap_or_default();
                let anchor = hit_rect(Hit::Dock(i)).unwrap_or(shift(b.lay.apps_isl));
                let (r, hs, fr) = draw_preview(cv, &t, &mut self.m, &mut p.surf.icons, &d, anchor, w, s, p.hover);
                frames = fr.into_iter().zip(d.windows.iter().copied()).collect::<Vec<(R, isize)>>();
                (r, hs, vec![])
            }
        };
        if let Some(i) = p.power_armed {
            if let Some((r, _)) = hits.iter().find(|(_, h)| *h == Hit::Power(i)) {
                cv.fill_round(*r, 12.0 * s, t.danger);
                cv.text(&format!("{}?", POWER[i].0), *r, 12.5 * s, 600, Align::Center, C::hex(0xFFF4F4));
            }
        }
        cv.offset(0.0, 0.0);
        if layer {
            cv.pop_layer();
        }
        unsafe {
            let _ = cv.dc.EndDraw(None, None);
        }
        p.hits = hits;
        p.sliders = sliders;
        // the window follows the panel: same place, same size, rounded like it
        let want = R::new(panel_r.x.floor(), panel_r.y.floor(), panel_r.w.ceil(), panel_r.h.ceil());
        let (mx, my) = (b.mon.rect.left, b.mon.rect.top);
        let rise = ((1.0 - ease) * 10.0 * s).round() as i32;
        if want != p.rect {
            p.rect = want;
            let rad = match p.kind {
                PanelKind::Launcher => 26.0,
                PanelKind::Start | PanelKind::Settings => 24.0,
                PanelKind::Quick => 20.0,
                PanelKind::Preview(_) => 16.0,
                PanelKind::Tray | PanelKind::Menu(_) | PanelKind::WsMenu(_) => 14.0,
            } * s;
            unsafe {
                let _ = SetWindowPos(p.surf.hwnd, None, mx + want.x as i32, my + want.y as i32 + rise, want.w as i32, want.h as i32, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            if let Some(sw) = p.surf.swap.as_mut() {
                let _ = sw.resize(&p.surf.cv, want.w as u32, want.h as u32);
            }
            set_region(p.surf.hwnd, &[(0, 0, want.w as i32, want.h as i32)], (rad * 2.0) as i32);
            p.thumbs_for = vec![];
            self.paint_panel();
            return;
        }
        if rise != p.rise {
            p.rise = rise;
            unsafe {
                let _ = SetWindowPos(p.surf.hwnd, None, mx + want.x as i32, my + want.y as i32 + rise, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE);
            }
        }
        // live window previews: DWM draws each window's thumbnail into its frame
        if !frames.is_empty() && p.thumbs_for != frames {
            for th in p.thumbs.drain(..) {
                unsafe {
                    let _ = windows::Win32::Graphics::Dwm::DwmUnregisterThumbnail(th);
                }
            }
            for (fr, hw) in &frames {
                if let Some(th) = thumbnail(p.surf.hwnd, HWND(*hw as *mut _), R::new(fr.x - want.x, fr.y - want.y, fr.w, fr.h)) {
                    p.thumbs.push(th);
                }
            }
            p.thumbs_for = frames;
        }
        if let Some(sw) = &p.surf.swap {
            sw.present();
        }
        if ease < 1.0 {
            start_anim();
        }
    }

    // -----------------------------------------------------------------------------------------------------------
    // ticks and data

    fn tick(&mut self) {
        let smp = self.meter.refresh(self.m.cfg.meter_gpu).clone();
        self.m.push_meter(smp);
        self.m.clock = datetime::now();
        if let Ok(mut a) = self.acts.lock() {
            a.expire(std::time::Instant::now());
            self.m.activities = a.sorted().into_iter().cloned().collect();
        }
        if self.tray_on {
            tray::keep_on_top();
            self.m.tray = tray::icons();
        }
        self.check_fullscreen();
        for i in 0..self.bars.len() {
            self.paint_bar(i);
        }
    }

    fn check_fullscreen(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        let full = fullscreen::fullscreen_monitor(fg);
        for b in &mut self.bars {
            let hide = full == Some(b.mon.handle);
            if hide != b.hidden_for_fullscreen {
                b.hidden_for_fullscreen = hide;
                for i in &b.isl {
                    unsafe {
                        let _ = ShowWindow(i.surf.hwnd, if hide { SW_HIDE } else { SW_SHOWNA });
                    }
                }
            }
        }
    }

    /// The bar an island window belongs to, and the island's offset (strip coordinates).
    fn bar_of(&self, h: HWND) -> Option<(usize, f32, f32)> {
        self.bars.iter().enumerate().find_map(|(i, b)| b.isl.iter().find(|x| x.surf.hwnd == h).map(|x| (i, x.rect.x, x.rect.y)))
    }

    // -----------------------------------------------------------------------------------------------------------
    // actions (real: they run only from the user's own clicks and keys)

    fn activate_item(&mut self, bar: usize, i: usize) {
        let Some(d) = self.bars.get(bar).and_then(|b| b.dock.get(i)).cloned() else { return };
        if d.windows.is_empty() {
            if let Some(id) = &d.app_id {
                let _ = apps::launch(id, false);
            }
            return;
        }
        let fg = self.m.fg;
        unsafe {
            if d.windows.len() == 1 && d.windows[0] == fg {
                let _ = ShowWindow(HWND(fg as *mut _), SW_MINIMIZE);
                return;
            }
            let pos = d.windows.iter().position(|w| *w == fg).map(|p| (p + 1) % d.windows.len()).unwrap_or(0);
            let h = HWND(d.windows[pos] as *mut _);
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            SwitchToThisWindow(h, true);
        }
    }

    fn act_hit(&mut self, hit: &search::Hit, second: bool) -> bool {
        match hit.kind {
            "app" => {
                let _ = apps::launch(&hit.target, false);
            }
            "window" => {
                if let Ok(h) = hit.target.parse::<isize>() {
                    let h = HWND(h as *mut _);
                    unsafe {
                        if second {
                            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                        } else {
                            if IsIconic(h).as_bool() {
                                let _ = ShowWindow(h, SW_RESTORE);
                            }
                            SwitchToThisWindow(h, true);
                        }
                    }
                }
            }
            "file" => {
                let target = if second { std::path::Path::new(&hit.target).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default() } else { hit.target.clone() };
                shell_open(&target);
            }
            "setting" => {
                let st = &self.m.status;
                let nums: Option<u32> = self.m.query.split_whitespace().filter_map(|w| util::to_ascii_digits(w).trim_end_matches('%').parse().ok()).next();
                let on_word = self.m.query.split_whitespace().any(|w| w == "on" || w == "روشن");
                let off_word = self.m.query.split_whitespace().any(|w| w == "off" || w == "خاموش");
                let flip = |cur: bool| if on_word { true } else if off_word { false } else { !cur };
                let r = match hit.target.as_str() {
                    _ if second => settings::find(&hit.target).map(|s| settings::open_uri(s.uri, Mode::Apply)).unwrap_or(Err(String::new())),
                    "dark" => settings::set_dark_mode(flip(st.dark), Mode::Apply),
                    "mute" => audio::set_mute(flip(st.muted), Mode::Apply),
                    "volume" => match nums {
                        Some(n) => audio::set_volume(n, Mode::Apply),
                        None => settings::open_uri("ms-settings:sound", Mode::Apply),
                    },
                    "brightness" => match nums {
                        Some(n) => settings::set_brightness(n, Mode::Apply),
                        None => settings::open_uri("ms-settings:display", Mode::Apply),
                    },
                    "wifi" => settings::set_radio("wifi", flip(st.wifi_radio == Some(true)), Mode::Apply),
                    "bluetooth" => settings::set_radio("bluetooth", flip(st.bt_radio == Some(true)), Mode::Apply),
                    "proxy" => settings::set_proxy(flip(st.proxy_on), None, Mode::Apply),
                    "keyboard" => settings::next_keyboard_language(Mode::Apply),
                    id => settings::find(id).map(|s| settings::open_uri(s.uri, Mode::Apply)).unwrap_or(Err(String::new())),
                };
                if let Err(e) = r {
                    taskbar::log(&format!("setting {}: {e}", hit.target));
                }
                return false; // keep the launcher open to show the new state
            }
            "action" => {
                let _ = settings::power_action(&hit.target, Mode::Apply);
            }
            _ => {}
        }
        true
    }

    fn top_hits(&self) -> Vec<search::Hit> {
        let mut v = vec![];
        if let Some(t) = self.m.results.top() {
            v.push(t.clone());
        }
        for (_, g) in result_groups(&self.m) {
            v.extend(g.into_iter().take(5));
        }
        v
    }

    fn launcher_enter(&mut self, second: bool) {
        if let Some(c) = &self.m.results.calc {
            copy_text(&c.text);
            self.close_panel();
            return;
        }
        if self.m.query.trim().is_empty() {
            if self.panel.as_ref().map(|p| p.kind) != Some(PanelKind::Start) {
                return;
            }
            let pins: Vec<String> = self.m.cfg.pins.clone();
            if let Some(id) = pins.get(self.m.sel) {
                let _ = apps::launch(id, false);
                self.close_panel();
            }
            return;
        }
        let hits = self.top_hits();
        let Some(h) = hits.get(self.m.sel).cloned() else { return };
        if h.kind == "action" && self.panel.as_ref().and_then(|p| p.power_armed).is_none() {
            // power needs a second Enter
            if let Some(i) = POWER.iter().position(|p| p.2 == h.target) {
                if let Some(p) = self.panel.as_mut() {
                    p.power_armed = Some(i);
                }
                return;
            }
        }
        if self.act_hit(&h, second) {
            self.close_panel();
        } else {
            self.refresh_status_now();
        }
    }

    fn refresh_status_now(&mut self) {
        let st = read_status();
        self.m.status = st;
        self.paint_all();
    }

    fn search_now(&mut self) {
        self.m.run_search(!self.no_layout_fix);
        if self.m.results.layout_switched.is_some() {
            switch_to_english();
        }
    }

    fn panel_click(&mut self, hit: Hit, x: f32) {
        let kind = self.panel.as_ref().map(|p| p.kind);
        match hit {
            Hit::Result(i) => {
                self.m.sel = i;
                self.launcher_enter(false);
            }
            Hit::AllApp(i) => {
                if let Some(id) = self.m.apps.get(i).map(|a| a.id.clone()) {
                    let _ = apps::launch(&id, false);
                }
                self.close_panel();
            }
            Hit::StartApp(i) => {
                if let Some(id) = self.m.cfg.pins.get(i).cloned() {
                    let _ = apps::launch(&id, false);
                }
                self.close_panel();
            }
            Hit::Recent(i) => {
                if let Some((_, p)) = self.m.recent.get(i).cloned() {
                    shell_open(&p);
                }
                self.close_panel();
            }
            Hit::Power(i) => {
                let armed = self.panel.as_ref().and_then(|p| p.power_armed);
                if armed == Some(i) {
                    let _ = settings::power_action(POWER[i].2, Mode::Apply);
                    self.close_panel();
                } else if let Some(p) = self.panel.as_mut() {
                    p.power_armed = Some(i);
                }
            }
            Hit::LayoutUndo => {
                if let Some(u) = self.m.undo.take() {
                    self.m.query = u;
                }
                self.no_layout_fix = true;
                self.search_now();
            }
            Hit::QTile(i) => {
                let tiles = quick_tiles(&self.m);
                if let Some(tl) = tiles.get(i) {
                    let st = self.m.status.clone();
                    let r = match tl.name {
                        "Wi-Fi" => settings::set_radio("wifi", st.wifi_radio != Some(true), Mode::Apply),
                        "Bluetooth" => settings::set_radio("bluetooth", st.bt_radio != Some(true), Mode::Apply),
                        "Dark mode" => settings::set_dark_mode(!st.dark, Mode::Apply),
                        "Proxy" => settings::set_vpn("v2rayn", !st.proxy_on, Mode::Apply),
                        "Night light" => settings::open_uri("ms-settings:nightlight", Mode::Apply),
                        // Windscribe: read-only by rule
                        _ => Ok(serde_json::Value::Null),
                    };
                    if let Err(e) = r {
                        taskbar::log(&format!("quick tile {}: {e}", tl.name));
                    }
                    self.refresh_status_now();
                }
            }
            Hit::QSlider(i) => {
                if let Some(p) = self.panel.as_mut() {
                    p.drag = Some(i);
                }
                self.slider_to(i, x);
            }
            Hit::QMedia(i) => {
                let _ = media::command(["previous", "play_pause", "next"][i], Mode::Apply);
                self.refresh_status_now();
            }
            Hit::QPower => {
                let bar = self.panel.as_ref().map(|p| p.bar).unwrap_or(0);
                self.close_panel();
                self.open_panel(PanelKind::Start, bar);
            }
            Hit::QSettings => {
                let bar = self.panel.as_ref().map(|p| p.bar).unwrap_or(0);
                self.close_panel();
                self.open_panel(PanelKind::Settings, bar);
                return;
            }
            Hit::Menu(k) => {
                self.menu_act(k);
                return;
            }
            Hit::SetOpt(o, v) => {
                self.set_option(o, v);
                return;
            }
            Hit::Thumb(k) => {
                if let Some(PanelKind::Preview(i)) = kind {
                    let bar = self.panel.as_ref().map(|p| p.bar).unwrap_or(0);
                    if let Some(hw) = self.bars.get(bar).and_then(|b| b.dock.get(i)).and_then(|d| d.windows.get(k).copied()) {
                        let h = HWND(hw as *mut _);
                        unsafe {
                            if IsIconic(h).as_bool() {
                                let _ = ShowWindow(h, SW_RESTORE);
                            }
                            SwitchToThisWindow(h, true);
                        }
                    }
                }
                self.close_panel();
                return;
            }
            Hit::ThumbClose(k) => {
                if let Some(PanelKind::Preview(i)) = kind {
                    let bar = self.panel.as_ref().map(|p| p.bar).unwrap_or(0);
                    if let Some(hw) = self.bars.get(bar).and_then(|b| b.dock.get(i)).and_then(|d| d.windows.get(k).copied()) {
                        unsafe {
                            let _ = PostMessageW(Some(HWND(hw as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                        }
                    }
                }
                self.close_panel();
                return;
            }
            Hit::QQuit => {
                self.close_panel();
                unsafe { PostQuitMessage(0) };
            }
            Hit::Dock(i) if kind == Some(PanelKind::Tray) => {
                // tray icon i: left click goes to its app
                if let Some(ic) = self.m.tray.get(i).cloned() {
                    let mut pt = POINT::default();
                    unsafe {
                        let _ = GetCursorPos(&mut pt);
                    }
                    let _ = tray::click(ic.owner, ic.uid, tray::Click::Left, pt.x, pt.y);
                }
                self.close_panel();
            }
            _ => {}
        }
        self.paint_panel();
    }

    /// A row of a right-click menu.
    fn menu_act(&mut self, k: usize) {
        let Some(p) = self.panel.as_ref() else { return };
        let (kind, bar) = (p.kind, p.bar);
        let rows = match kind {
            PanelKind::Menu(i) => self.bars.get(bar).and_then(|b| b.dock.get(i)).map(dock_menu).unwrap_or_default(),
            PanelKind::WsMenu(_) => ws_menu(&self.m),
            _ => vec![],
        };
        let Some((_, _, act)) = rows.get(k).cloned() else { return };
        let item = match kind {
            PanelKind::Menu(i) => self.bars.get(bar).and_then(|b| b.dock.get(i)).cloned(),
            _ => None,
        };
        self.close_panel();
        match act {
            MenuAct::NewWindow => {
                if let Some(id) = item.as_ref().and_then(|d| d.app_id.clone()) {
                    let _ = apps::launch(&id, false);
                }
            }
            MenuAct::Pin => {
                if let Some(id) = item.as_ref().and_then(|d| d.app_id.clone()) {
                    if !self.m.cfg.pins.contains(&id) {
                        self.m.cfg.pins.push(id);
                        self.m.cfg.save();
                    }
                }
            }
            MenuAct::Unpin => {
                if let Some(id) = item.as_ref().and_then(|d| d.app_id.clone()) {
                    self.m.cfg.pins.retain(|p| *p != id);
                    self.m.cfg.save();
                }
            }
            MenuAct::RunAdmin => {
                if let Some(d) = &item {
                    let target = self.m.apps.iter().find(|a| Some(&a.id) == d.app_id.as_ref()).map(|a| if a.path.is_empty() { a.launch_target() } else { a.path.clone() });
                    if let Some(tg) = target {
                        let w = util::wide(&tg);
                        unsafe {
                            windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::w!("runas"), PCWSTR(w.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
                        }
                    }
                }
            }
            MenuAct::CloseAll => {
                for hw in item.map(|d| d.windows).unwrap_or_default() {
                    unsafe {
                        let _ = PostMessageW(Some(HWND(hw as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            MenuAct::NewWorkspace => {
                let i = self.m.ws.add();
                self.m.cfg.workspaces = self.m.ws.names();
                self.m.cfg.save();
                self.switch_ws(i);
            }
            MenuAct::DeleteWorkspace => {
                if let PanelKind::WsMenu(i) = kind {
                    let show = self.m.ws.remove(i);
                    for hw in show {
                        unsafe {
                            let _ = ShowWindowAsync(HWND(hw as *mut _), SW_SHOWNA);
                        }
                    }
                    taskbar::save_hidden_windows(&self.m.ws.hidden());
                    self.m.cfg.workspaces = self.m.ws.names();
                    self.m.cfg.save();
                }
            }
        }
        self.paint_all();
    }

    /// Switch workspace: hide the old one's windows, show the new one's (crash-safe list on disk).
    fn switch_ws(&mut self, to: usize) {
        let (hide, show) = self.m.ws.switch(to);
        // the list is written first, so a crash between the two steps still shows everything again
        taskbar::save_hidden_windows(&self.m.ws.hidden());
        unsafe {
            for hw in hide {
                let _ = ShowWindowAsync(HWND(hw as *mut _), SW_HIDE);
            }
            for hw in &show {
                let _ = ShowWindowAsync(HWND(*hw as *mut _), SW_SHOWNA);
            }
            if let Some(first) = show.first() {
                SwitchToThisWindow(HWND(*first as *mut _), true);
            }
        }
        self.paint_all();
    }

    /// Show every window hidden by workspaces (quit).
    fn show_all_workspaces(&mut self) {
        for hw in self.m.ws.hidden() {
            unsafe {
                let _ = ShowWindowAsync(HWND(hw as *mut _), SW_SHOWNA);
            }
        }
        taskbar::save_hidden_windows(&[]);
    }

    /// The settings page: option `o` set to `v`.
    fn set_option(&mut self, o: u8, v: u8) {
        let c = &mut self.m.cfg;
        let mut rebuild = false;
        match o {
            0 => c.theme = [ThemeMode::Auto, ThemeMode::Dark, ThemeMode::Light][v.min(2) as usize].clone(),
            1 => c.accent = if v == 0 { None } else { ACCENTS.get(v as usize - 1).copied() },
            2 => c.meter = !c.meter,
            3 => c.meter_gpu = !c.meter_gpu,
            4 => c.launcher_center = v == 0,
            5 => {
                c.status_top = v == 1;
                rebuild = true;
            }
            6 => {
                c.blur = !c.blur;
                rebuild = true;
            }
            _ => {}
        }
        c.save();
        // icons are drawn per theme only once: a new theme or glass keeps them; a rebuild makes new windows
        if rebuild {
            let bar = self.panel.as_ref().map(|p| p.bar).unwrap_or(0);
            self.close_panel();
            self.build_bars();
            self.paint_all();
            self.open_panel(PanelKind::Settings, bar);
        } else {
            self.paint_all();
        }
    }

    /// Motion frame: hover plates gliding, panels opening.
    fn anim_frame(&mut self) -> bool {
        let mut moving = false;
        for i in 0..self.bars.len() {
            if self.bars[i].glide.is_some() {
                self.paint_bar(i);
                moving |= self.bars[i].glide.is_some();
            }
        }
        if self.panel.as_ref().is_some_and(|p| p.born.elapsed().as_secs_f32() < 0.2) {
            self.paint_panel();
            moving = true;
        }
        moving
    }

    fn slider_to(&mut self, i: usize, x: f32) {
        let Some(p) = self.panel.as_ref() else { return };
        let idx = if self.m.status.brightness.is_some() { i } else { 0 };
        let Some(tr) = p.sliders.get(idx) else { return };
        let v = (((x - tr.x) / tr.w).clamp(0.0, 1.0) * 100.0).round() as u32;
        if i == 0 && self.m.status.brightness.is_some() {
            self.m.status.brightness = Some(v);
            let _ = settings::set_brightness(v, Mode::Apply);
        } else {
            self.m.status.volume = v;
            let _ = audio::set_volume(v, Mode::Apply);
        }
        self.paint_panel();
    }
}

fn draw_tray(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, anchor: R, s: f32) -> (R, Vec<(R, Hit)>, Vec<R>) {
    let n = m.tray.len().max(1);
    let cols = n.min(6);
    let rows = n.div_ceil(6);
    let cell = 40.0 * s;
    let pad = 10.0 * s;
    let (pw, ph) = (cols as f32 * cell + pad * 2.0, rows as f32 * cell + pad * 2.0);
    let panel = R::new((anchor.cx() - pw / 2.0).max(8.0 * s), anchor.y - 10.0 * s - ph, pw, ph);
    glass(cv, t, panel, 14.0 * s, s, None, true, m.cfg.blur);
    let mut hits = vec![];
    let tray = m.tray.clone();
    for (i, ic) in tray.iter().enumerate() {
        let r = R::new(panel.x + pad + (i % 6) as f32 * cell, panel.y + pad + (i / 6) as f32 * cell, cell, cell);
        let key = format!("trayicon:{}:{}", ic.owner, ic.uid);
        let k = format!("{}|{key}", (20.0 * s) as u32);
        if !icons.0.contains_key(&k) {
            let b = icons::hicon_to_image(windows::Win32::UI::WindowsAndMessaging::HICON(ic.icon as *mut _), (20.0 * s) as u32).and_then(|img| cv.make_bitmap(img.w, img.h, &img.px));
            icons.0.insert(k.clone(), b);
        }
        if let Some(Some(b)) = icons.0.get(&k) {
            cv.bitmap(b, R::new(r.cx() - 10.0 * s, r.cy() - 10.0 * s, 20.0 * s, 20.0 * s), 1.0);
        }
        hits.push((r, Hit::Dock(i)));
    }
    if tray.is_empty() {
        cv.text("—", panel, 12.0 * s, 400, Align::Center, t.text3);
    }
    (panel, hits, vec![])
}

/// After a wrong-layout fix the keyboard of the launcher switches to English (plan).
fn switch_to_english() {
    let (_, en) = layout::installed();
    if let Some(hkl) = en {
        unsafe {
            let _ = ActivateKeyboardLayout(hkl, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0));
        }
    }
}

fn shell_open(target: &str) {
    if target.is_empty() {
        return;
    }
    let w = util::wide(target);
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::w!("open"), PCWSTR(w.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

fn copy_text(s: &str) {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    let w = util::wide(s);
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(hm) = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2) {
            let p = GlobalLock(hm) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                let _ = GlobalUnlock(hm);
                let _ = SetClipboardData(13, Some(HANDLE(hm.0))); // CF_UNICODETEXT
            }
        }
        let _ = CloseClipboard();
    }
}

// ---------------------------------------------------------------------------------------------------------------
// window procedures

fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

/// Win11: ask DWM for rounded corners on a popup (the acrylic is clipped by the window's own shape).
fn round_corners(h: HWND) {
    use windows::Win32::Graphics::Dwm::*;
    let pref = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as *const _, 4);
    }
}

/// Mouse point in a panel window -> monitor coordinates (the panel draws in monitor coordinates).
fn panel_xy(a: &App, lp: LPARAM) -> (f32, f32) {
    let (x, y) = lparam_xy(lp);
    let (ox, oy) = a.panel.as_ref().map(|p| (p.rect.x, p.rect.y)).unwrap_or((0.0, 0.0));
    (x + ox, y + oy)
}

fn lparam_xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32)
}

unsafe extern "system" fn bar_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = match m {
        WM_MOUSEMOVE => with_app(|a| {
            let (x, y) = lparam_xy(lp);
            if let Some((i, ox, oy)) = a.bar_of(h) {
                let (x, y) = (x + ox, y + oy);
                let hit = a.bars[i].lay.hit(x, y);
                if hit != a.bars[i].hover {
                    let old = a.bars[i].hover;
                    let rect_of = |b: &Bar, h: Option<Hit>| h.and_then(|h| b.lay.hits.iter().find(|(_, x)| *x == h).map(|(r, _)| *r));
                    // the plate glides from one app tile to the next
                    if let (Some(Hit::Dock(_)), Some(Hit::Dock(_))) = (old, hit) {
                        let from = a.m.hover_glide.or_else(|| rect_of(&a.bars[i], old));
                        if let (Some(f), Some(t)) = (from, rect_of(&a.bars[i], hit)) {
                            a.bars[i].glide = Some((f, t, std::time::Instant::now()));
                            start_anim();
                        }
                    }
                    a.bars[i].hover = hit;
                    a.paint_bar(i);
                    // window previews: after 350 ms on an app with windows; at once while a preview is open
                    match hit {
                        Some(Hit::Dock(d)) if a.bars[i].dock.get(d).is_some_and(|x| !x.windows.is_empty()) => {
                            let showing = a.panel.as_ref().is_some_and(|p| matches!(p.kind, PanelKind::Preview(_)));
                            if showing {
                                a.open_panel(PanelKind::Preview(d), i);
                            } else if a.panel.is_none() {
                                a.bars[i].preview_wait = Some(d);
                                let main = HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _);
                                unsafe {
                                    SetTimer(Some(main), T_PREVIEW, 350, None);
                                }
                            }
                        }
                        _ => a.bars[i].preview_wait = None,
                    }
                }
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
        })
        .is_some(),
        WM_MOUSELEAVE => with_app(|a| {
            if let Some((i, _, _)) = a.bar_of(h) {
                a.bars[i].hover = None;
                a.paint_bar(i);
            }
        })
        .is_some(),
        WM_LBUTTONUP | WM_MBUTTONUP => with_app(|a| {
            let (x, y) = lparam_xy(lp);
            let Some((i, ox, oy)) = a.bar_of(h) else { return };
            let Some(hit) = a.bars[i].lay.hit(x + ox, y + oy) else { return };
            let open = a.panel.as_ref().map(|p| (p.kind, p.bar));
            match hit {
                Hit::Start => {
                    if open == Some((PanelKind::Start, i)) {
                        a.close_panel();
                    } else {
                        a.open_panel(PanelKind::Start, i);
                    }
                }
                Hit::Search => {
                    if open == Some((PanelKind::Launcher, i)) {
                        a.close_panel();
                    } else {
                        a.open_panel(PanelKind::Launcher, i);
                    }
                }
                Hit::Dock(d) => {
                    if m == WM_MBUTTONUP {
                        // middle click: a new window
                        if let Some(id) = a.bars[i].dock.get(d).and_then(|x| x.app_id.clone()) {
                            let _ = apps::launch(&id, false);
                        }
                    } else {
                        a.activate_item(i, d);
                    }
                }
                Hit::Quick => {
                    if open == Some((PanelKind::Quick, i)) {
                        a.close_panel();
                    } else {
                        a.open_panel(PanelKind::Quick, i);
                    }
                }
                Hit::Tray => {
                    if open == Some((PanelKind::Tray, i)) {
                        a.close_panel();
                    } else {
                        a.open_panel(PanelKind::Tray, i);
                    }
                }
                Hit::Lang => {
                    let _ = settings::next_keyboard_language(Mode::Apply);
                }
                Hit::Clock => shell_open("ms-actioncenter:"),
                Hit::Meter => {
                    if let Some(app) = a.m.apps.iter().find(|x| x.name == "Rust Task Manager").cloned() {
                        let _ = apps::launch(&app.id, false);
                    }
                }
                Hit::Workspace(w) => a.switch_ws(w),
                Hit::WsAdd => {
                    let w = a.m.ws.add();
                    a.m.cfg.workspaces = a.m.ws.names();
                    a.m.cfg.save();
                    a.switch_ws(w);
                }
                Hit::Activity(k) => {
                    let name = a.m.activities.get(k).map(|x| x.name.clone());
                    if let (Some(n), Ok(mut acts)) = (name, a.acts.lock()) {
                        acts.handle(&serde_json::json!({"cmd": "dismiss", "name": n}));
                    }
                }
                _ => {}
            }
        })
        .is_some(),
        WM_MOUSEWHEEL => with_app(|a| {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: lparam_xy(lp).0 as i32, y: lparam_xy(lp).1 as i32 };
            unsafe {
                let _ = ScreenToClient(h, &mut pt);
            }
            if let Some((i, ox, oy)) = a.bar_of(h) {
                if a.bars[i].lay.hit(pt.x as f32 + ox, pt.y as f32 + oy) == Some(Hit::Quick) {
                    let v = (a.m.status.volume as i32 + delta.signum() * 2).clamp(0, 100) as u32;
                    a.m.status.volume = v;
                    let _ = audio::set_volume(v, Mode::Apply);
                    a.paint_bar(i);
                }
            }
        })
        .is_some(),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // `rtb quit` / the Quit button: leave the message loop; run() restores the taskbar
        WM_RTB_QUIT => {
            unsafe { PostQuitMessage(0) };
            true
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => with_app(|a| {
            a.close_panel();
            a.build_bars();
            a.paint_all();
        })
        .is_some(),
        WM_SETTINGCHANGE => with_app(|a| {
            let st = read_status();
            a.m.status = st;
            a.paint_all();
        })
        .is_some(),
        WM_TIMER if wp.0 == T_TICK => with_app(|a| a.tick()).is_some(),
        WM_TIMER if wp.0 == T_ANIM => with_app(|a| {
            if !a.anim_frame() {
                unsafe {
                    let _ = KillTimer(Some(h), T_ANIM);
                }
            }
        })
        .is_some(),
        WM_TIMER if wp.0 == T_PREVIEW => with_app(|a| {
            unsafe {
                let _ = KillTimer(Some(h), T_PREVIEW);
            }
            for i in 0..a.bars.len() {
                if let Some(d) = a.bars[i].preview_wait.take() {
                    if a.bars[i].hover == Some(Hit::Dock(d)) && a.panel.is_none() {
                        a.open_panel(PanelKind::Preview(d), i);
                    }
                }
            }
        })
        .is_some(),
        WM_TIMER if wp.0 == T_PREVIEW_CLOSE => with_app(|a| {
            // a preview stays while the pointer is on it or on an app tile
            let Some(p) = a.panel.as_ref() else {
                unsafe {
                    let _ = KillTimer(Some(h), T_PREVIEW_CLOSE);
                }
                return;
            };
            if !matches!(p.kind, PanelKind::Preview(_)) {
                unsafe {
                    let _ = KillTimer(Some(h), T_PREVIEW_CLOSE);
                }
                return;
            }
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }
            let mut wr = RECT::default();
            unsafe {
                let _ = GetWindowRect(p.surf.hwnd, &mut wr);
            }
            let on_panel = pt.x >= wr.left && pt.x < wr.right && pt.y >= wr.top && pt.y < wr.bottom;
            let on_tile = a.bars.iter().any(|b| matches!(b.hover, Some(Hit::Dock(_))));
            if !on_panel && !on_tile {
                a.close_panel();
                unsafe {
                    let _ = KillTimer(Some(h), T_PREVIEW_CLOSE);
                }
            }
        })
        .is_some(),
        WM_RBUTTONUP => with_app(|a| {
            let (x, y) = lparam_xy(lp);
            let Some((i, ox, oy)) = a.bar_of(h) else { return };
            match a.bars[i].lay.hit(x + ox, y + oy) {
                Some(Hit::Dock(d)) => a.open_panel(PanelKind::Menu(d), i),
                Some(Hit::Workspace(w)) => a.open_panel(PanelKind::WsMenu(w), i),
                _ => {}
            }
        })
        .is_some(),
        WM_TIMER if wp.0 == T_QUIT => {
            unsafe { PostQuitMessage(0) };
            true
        }
        WM_STATUS => with_app(|a| {
            if let Some(st) = a.status_slot.lock().ok().and_then(|mut s| s.take()) {
                a.m.status = st;
                a.paint_all();
            }
        })
        .is_some(),
        WM_APPS => with_app(|a| {
            if let Some(v) = a.apps_slot.lock().ok().and_then(|mut s| s.take()) {
                if a.m.cfg.pins.is_empty() {
                    a.m.cfg.pins = default_pins(&v);
                    a.m.cfg.save();
                }
                a.m.apps = v;
                a.paint_all();
            }
        })
        .is_some(),
        WM_ACTS => with_app(|a| {
            if let Ok(x) = a.acts.lock() {
                a.m.activities = x.sorted().into_iter().cloned().collect();
            }
            for i in 0..a.bars.len() {
                a.paint_bar(i);
            }
        })
        .is_some(),
        WM_WINKEY => with_app(|a| {
            // the launcher opens on the monitor of the active window
            let fg = unsafe { GetForegroundWindow() };
            let mon = monitors::of_window(fg).map(|m| m.handle);
            let bar = a.bars.iter().position(|b| Some(b.mon.handle) == mon).unwrap_or(0);
            // Win alone = the Start page (like Windows); typing there moves to the search page
            if a.panel.as_ref().is_some_and(|p| p.kind == PanelKind::Start || p.kind == PanelKind::Launcher) {
                a.close_panel();
            } else {
                a.open_panel(PanelKind::Start, bar);
            }
        })
        .is_some(),
        WM_WINS => with_app(|a| {
            a.m.windows = winlist::windows();
            let visible: Vec<isize> = a.m.windows.iter().map(|w| w.hwnd).collect();
            a.m.ws.sync(&visible, |h| unsafe { IsWindow(Some(HWND(h as *mut _))).as_bool() });
            a.m.fg = unsafe { GetForegroundWindow().0 as isize };
            a.check_fullscreen();
            for i in 0..a.bars.len() {
                a.paint_bar(i);
            }
        })
        .is_some(),
        _ => false,
    };
    if handled && !matches!(m, WM_DISPLAYCHANGE | WM_SETTINGCHANGE) {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

unsafe extern "system" fn panel_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = match m {
        WM_MOUSEACTIVATE => {
            let preview = with_app(|a| a.panel.as_ref().is_some_and(|p| matches!(p.kind, PanelKind::Preview(_)))).unwrap_or(false);
            if preview {
                return LRESULT(MA_NOACTIVATE as isize);
            }
            false
        }
        WM_ACTIVATE if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE => with_app(|a| {
            if a.panel.as_ref().is_some_and(|p| p.surf.hwnd == h) {
                // closing later: destroying inside WM_ACTIVATE is unsafe
                unsafe {
                    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        })
        .is_some(),
        WM_CLOSE => with_app(|a| {
            if a.panel.as_ref().is_some_and(|p| p.surf.hwnd == h) {
                a.close_panel();
            }
        })
        .is_some(),
        WM_MOUSEMOVE => with_app(|a| {
            let (x, y) = panel_xy(a, lp);
            let drag = a.panel.as_ref().and_then(|p| p.drag);
            if let Some(i) = drag {
                a.slider_to(i, x);
                return;
            }
            let Some(p) = a.panel.as_mut() else { return };
            let hit = p.hits.iter().find(|(r, _)| r.has(x, y)).map(|(_, h)| *h);
            if hit != p.hover {
                p.hover = hit;
                let repaint = matches!(p.kind, PanelKind::Menu(_) | PanelKind::WsMenu(_) | PanelKind::Settings | PanelKind::Preview(_));
                if let Some(Hit::Result(i)) = hit {
                    a.m.sel = i;
                    a.paint_panel();
                } else if repaint {
                    a.paint_panel();
                }
            }
        })
        .is_some(),
        WM_LBUTTONDOWN => with_app(|a| {
            let (x, y) = panel_xy(a, lp);
            let Some(p) = a.panel.as_ref() else { return };
            let hit = p.hits.iter().find(|(r, _)| r.has(x, y)).map(|(_, h)| *h);
            match hit {
                Some(Hit::QSlider(i)) => {
                    unsafe {
                        SetCapture(h);
                    }
                    a.panel_click(Hit::QSlider(i), x);
                }
                Some(hit) => a.panel_click(hit, x),
                // a click outside the panel closes it
                None => a.close_panel(),
            }
        })
        .is_some(),
        WM_MOUSEWHEEL => with_app(|a| {
            // the Start page's All apps list scrolls by rows
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as i32;
            if a.panel.as_ref().map(|p| p.kind) == Some(PanelKind::Start) {
                let total = a.m.apps.len().div_ceil(2).saturating_sub(ALL_ROWS);
                a.m.start_scroll = if delta > 0 { a.m.start_scroll.saturating_sub(3) } else { (a.m.start_scroll + 3).min(total) };
                a.paint_panel();
            }
        })
        .is_some(),
        WM_LBUTTONUP => with_app(|a| {
            if let Some(p) = a.panel.as_mut() {
                p.drag = None;
            }
            unsafe {
                let _ = ReleaseCapture();
            }
        })
        .is_some(),
        WM_CHAR => with_app(|a| {
            let c = char::from_u32(wp.0 as u32).unwrap_or('\0');
            // typing on the Start page opens the search page with that letter
            if a.panel.as_ref().map(|p| p.kind) == Some(PanelKind::Start) && !c.is_control() {
                let bar = a.panel.as_ref().map(|p| p.bar).unwrap_or(0);
                a.open_panel(PanelKind::Launcher, bar);
            }
            if a.panel.as_ref().map(|p| p.kind) != Some(PanelKind::Launcher) {
                return;
            }
            match c {
                '\u{8}' => {
                    a.m.query.pop();
                    a.m.undo = None;
                }
                '\r' | '\u{1b}' | '\t' => return,
                c if !c.is_control() => a.m.query.push(c),
                _ => return,
            }
            if let Some(p) = a.panel.as_mut() {
                p.power_armed = None;
            }
            a.no_layout_fix = false;
            a.search_now();
            a.paint_panel();
        })
        .is_some(),
        WM_KEYDOWN => with_app(|a| {
            let k = VIRTUAL_KEY(wp.0 as u16);
            let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            match k {
                VK_ESCAPE => {
                    if !a.m.query.is_empty() {
                        a.m.query.clear();
                        a.m.results = search::Results::default();
                        a.m.sel = 0;
                        a.paint_panel();
                    } else {
                        a.close_panel();
                    }
                }
                VK_RETURN => {
                    a.launcher_enter(ctrl);
                    a.paint_panel();
                }
                VK_DOWN => {
                    a.m.sel += 1;
                    let n = if a.m.query.is_empty() { a.m.cfg.pins.len() } else { a.top_hits().len() };
                    a.m.sel = a.m.sel.min(n.saturating_sub(1));
                    a.paint_panel();
                }
                VK_UP => {
                    a.m.sel = a.m.sel.saturating_sub(1);
                    a.paint_panel();
                }
                _ => {}
            }
        })
        .is_some(),
        _ => false,
    };
    if handled {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

// ---------------------------------------------------------------------------------------------------------------

pub fn run(target: Option<taskbar::Target>, quit_after: Option<u64>, win_key: bool) -> Result<(), String> {
    let _com = util::Com::init();
    // one bar per session (per pipe name, so test copies with RTB_PIPE never meet the real one)
    let mutex_name = util::wide(&format!("Local\\RustTaskbar-{}", progress::pipe_name()));
    let _mutex = unsafe { windows::Win32::System::Threading::CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) };
    if unsafe { windows::Win32::Foundation::GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(());
    }
    unsafe {
        let inst = GetModuleHandleW(None).map_err(|e| e.message())?;
        for (name, proc_) in [(BAR_CLASS, bar_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (PANEL_CLASS, panel_proc), (MAIN_CLASS, bar_proc)] {
            let cls = util::wide(name);
            let wc = WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: inst.into(), lpszClassName: PCWSTR(cls.as_ptr()), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
            RegisterClassW(&wc);
        }
    }
    let dev: &'static Dev = Box::leak(Box::new(Dev::new().map_err(|e| e.message())?));
    let (cfg, _) = Config::load();
    let mut m = Model::new(cfg);
    m.status = read_status();
    m.recent = recent_files(5);
    let acts = Arc::new(Mutex::new(progress::Activities::default()));
    let status_slot = Arc::new(Mutex::new(None));
    let apps_slot = Arc::new(Mutex::new(None));
    let meas = Canvas::new(dev).map_err(|e| e.message())?;
    let app = App { dev, meas, m, bars: vec![], panel: None, acts: acts.clone(), status_slot: status_slot.clone(), apps_slot: apps_slot.clone(), meter: meter::Meter::new(), last_minute: String::new(), no_layout_fix: false, tray_on: target.is_some() };
    APP.with(|a| *a.borrow_mut() = Some(app));
    with_app(|a| {
        a.build_bars();
        let _ = &a.last_minute;
    });
    // a hidden top-level window owns the timers and gets broadcasts (display and setting changes)
    let main = unsafe {
        let inst = GetModuleHandleW(None).map_err(|e| e.message())?;
        let cls = util::wide(MAIN_CLASS);
        CreateWindowExW(WS_EX_TOOLWINDOW, PCWSTR(cls.as_ptr()), PCWSTR(cls.as_ptr()), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None).map_err(|e| e.message())?
    };
    MAIN_HWND.store(main.0 as isize, Ordering::SeqCst);
    let post = |msg: u32| {
        let h = HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _);
        unsafe {
            let _ = PostMessageW(Some(h), msg, WPARAM(0), LPARAM(0));
        }
    };

    // the Windows taskbar: hidden (with its guard) on its own thread
    let holder = target.clone().map(|t| {
        std::thread::spawn(move || {
            let _ = taskbar::hold(taskbar::HoldOpts { target: t, guard: true, poll_ms: 1500 });
        })
    });
    // tray icons of other apps: only while we replace Explorer's taskbar
    if let Some(t) = &target {
        let real = t.is_real();
        let _ = tray::start(real, move || post(WM_STATUS));
        if real {
            let _ = tray::announce(Mode::Apply);
        }
    }
    // apps (about 250 ms) and status on workers
    let stop = Arc::new(AtomicBool::new(false));
    {
        let slot = apps_slot.clone();
        std::thread::spawn(move || {
            let _c = util::Com::init();
            let v = apps::list().unwrap_or_default();
            *slot.lock().unwrap() = Some(v);
            post(WM_APPS);
        });
        let slot = status_slot.clone();
        let stop2 = stop.clone();
        std::thread::spawn(move || {
            let _c = util::Com::init();
            while !stop2.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let st = read_status();
                *slot.lock().unwrap() = Some(st);
                post(WM_STATUS);
            }
        });
    }
    // live activities pipe
    let pipe_stop = Arc::new(AtomicBool::new(false));
    let pipe_thread = {
        let (store, stop3) = (acts.clone(), pipe_stop.clone());
        std::thread::spawn(move || progress::serve(store, stop3, move || post(WM_ACTS)))
    };
    // windows: event hooks on this thread
    let _ = winlist::start(move |_c| post(WM_WINS));
    with_app(|a| {
        a.m.windows = winlist::windows();
        a.m.fg = unsafe { GetForegroundWindow().0 as isize };
        a.tick();
    });
    let hook = if win_key { winkey::install(main, WM_WINKEY) } else { None };
    unsafe {
        SetTimer(Some(main), T_TICK, 1000, None);
        if let Some(sec) = quit_after {
            SetTimer(Some(main), T_QUIT, (sec * 1000) as u32, None);
        }
        taskbar::log(&format!("bar running: {} monitor(s), taskbar target {:?}", with_app(|a| a.bars.len()).unwrap_or(0), target.as_ref().map(|t| t.id())));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // shut down: windows hidden by workspaces come back, then the taskbar
    with_app(|a| a.show_all_workspaces());
    stop.store(true, Ordering::SeqCst);
    // our tray host (class Shell_TrayWnd, on THIS thread) goes first: the restore below asks "Shell_TrayWnd" to
    // put auto-hide back (SHAppBarMessage), and while this thread waits in join() it could never answer
    // (real run 2: `rtb quit` hung until the bar was killed and the guard restored)
    tray::stop();
    if let Some(h) = holder {
        taskbar::release();
        let _ = h.join();
    }
    pipe_stop.store(true, Ordering::SeqCst);
    progress::wake();
    let _ = pipe_thread.join();
    if let Some(h) = hook {
        winkey::uninstall(h);
    }
    winlist::stop();
    tray::stop();
    with_app(|a| {
        a.close_panel();
        a.destroy_bars();
    });
    unsafe {
        let _ = DestroyWindow(main);
    }
    taskbar::log("bar stopped");
    Ok(())
}
