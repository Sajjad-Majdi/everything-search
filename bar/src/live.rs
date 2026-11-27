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
const T_TICK: usize = 1;
const T_QUIT: usize = 2;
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
}

struct Surface {
    hwnd: HWND,
    cv: Canvas<'static>,
    swap: Option<Swap>,
    icons: IconCache,
}

struct Bar {
    surf: Surface,
    mon: monitors::Monitor,
    origin: (i32, i32),
    size: (i32, i32),
    lay: BarLayout,
    dock: Vec<DockItem>,
    hover: Option<Hit>,
    hidden_for_fullscreen: bool,
    region_key: Vec<(i32, i32, i32, i32)>,
}

struct Panel {
    kind: PanelKind,
    surf: Surface,
    bar: usize,
    origin: (i32, i32),
    hits: Vec<(R, Hit)>,
    hover: Option<Hit>,
    power_armed: Option<usize>,
    sliders: Vec<R>,
    drag: Option<usize>,
}

struct App {
    dev: &'static Dev,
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
    fn build_bars(&mut self) {
        for b in self.bars.drain(..) {
            unsafe {
                let _ = DestroyWindow(b.surf.hwnd);
            }
        }
        for mon in monitors::list() {
            let s = mon.scale();
            let strip = ((ISL_H + EDGE * 2.0) * s).ceil() as i32;
            let (x, w) = (mon.rect.left, mon.rect.right - mon.rect.left);
            // the status island at the top (option) needs the whole height
            let (y, h) = if self.m.cfg.status_top { (mon.rect.top, mon.rect.bottom - mon.rect.top) } else { (mon.rect.bottom - strip, strip) };
            let Some(hwnd) = create_window(BAR_CLASS, WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, x, y, w, h) else { continue };
            set_acrylic(hwnd, self.m.cfg.blur);
            let Some(surf) = surface(self.dev, hwnd, w, h) else { continue };
            self.bars.push(Bar { surf, mon, origin: (x, y), size: (w, h), lay: BarLayout::default(), dock: vec![], hover: None, hidden_for_fullscreen: false, region_key: vec![] });
            unsafe {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }

    fn paint_bar(&mut self, i: usize) {
        let t = bar_theme(&self.m);
        let Some(b) = self.bars.get_mut(i) else { return };
        let s = b.mon.scale();
        let monitor = if monitors::list().len() > 1 { Some(b.mon.handle) } else { None };
        b.dock = dock(&self.m.cfg.pins, &self.m.apps, &self.m.windows, self.m.fg, monitor);
        let (w, h) = (b.size.0 as f32, b.size.1 as f32);
        let mut lay = layout_bar(&b.surf.cv, &self.m, &b.dock, w, h, s);
        if self.m.cfg.status_top {
            // the window covers the monitor; the bottom row's islands sit at the bottom already
            let _ = &mut lay;
        }
        // shape the window to its islands
        let key: Vec<(i32, i32, i32, i32)> = lay.islands().iter().map(|r| (r.x as i32, r.y as i32, r.r() as i32, r.b() as i32)).collect();
        if key != b.region_key {
            set_region(b.surf.hwnd, &key, (RAD * 2.0 * s) as i32);
            b.region_key = key;
        }
        let cv = &b.surf.cv;
        unsafe {
            cv.dc.BeginDraw();
            cv.clear(C(0.0, 0.0, 0.0, 0.0));
        }
        draw_bar(cv, &t, &mut self.m, &mut b.surf.icons, &b.dock, &lay, s, None, b.hover);
        unsafe {
            let _ = cv.dc.EndDraw(None, None);
        }
        if let Some(sw) = &b.surf.swap {
            sw.present();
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
        // a panel window covers its monitor (transparent outside the panel; shaped by a region once drawn)
        let Some(hwnd) = create_window(PANEL_CLASS, WS_EX_TOOLWINDOW | WS_EX_TOPMOST, x, y, w, h) else { return };
        set_acrylic(hwnd, self.m.cfg.blur);
        let Some(surf) = surface(self.dev, hwnd, w, h) else { return };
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
        self.panel = Some(Panel { kind, surf, bar, origin: (x, y), hits: vec![], hover: None, power_armed: None, sliders: vec![], drag: None });
        self.paint_panel();
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        }
    }

    fn close_panel(&mut self) {
        if let Some(p) = self.panel.take() {
            unsafe {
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
        let cv = &p.surf.cv;
        unsafe {
            cv.dc.BeginDraw();
            cv.clear(C(0.0, 0.0, 0.0, 0.0));
        }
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
                let anchor = shift(b.lay.hits.iter().find(|(_, h)| *h == Hit::Tray).map(|(r, _)| *r).unwrap_or(b.lay.status_isl));
                draw_tray(cv, &t, &mut self.m, &mut p.surf.icons, anchor, s)
            }
        };
        if let Some(i) = p.power_armed {
            if let Some((r, _)) = hits.iter().find(|(_, h)| *h == Hit::Power(i)) {
                cv.fill_round(*r, 12.0 * s, t.danger);
                cv.text(&format!("{}?", POWER[i].0), *r, 12.5 * s, 600, Align::Center, C::hex(0xFFF4F4));
            }
        }
        unsafe {
            let _ = cv.dc.EndDraw(None, None);
        }
        if let Some(sw) = &p.surf.swap {
            sw.present();
        }
        set_region(p.surf.hwnd, &[(panel_r.x as i32, panel_r.y as i32, panel_r.r() as i32, panel_r.b() as i32)], (40.0 * s) as i32);
        p.hits = hits;
        p.sliders = sliders;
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
                unsafe {
                    let _ = ShowWindow(b.surf.hwnd, if hide { SW_HIDE } else { SW_SHOWNA });
                }
            }
        }
    }

    fn bar_of(&self, h: HWND) -> Option<usize> {
        self.bars.iter().position(|b| b.surf.hwnd == h)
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
            Hit::QSettings => shell_open(&util::data_dir().join("bar.json").to_string_lossy()),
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

fn lparam_xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32)
}

unsafe extern "system" fn bar_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = match m {
        WM_MOUSEMOVE => with_app(|a| {
            let (x, y) = lparam_xy(lp);
            if let Some(i) = a.bar_of(h) {
                let hit = a.bars[i].lay.hit(x, y);
                if hit != a.bars[i].hover {
                    a.bars[i].hover = hit;
                    a.paint_bar(i);
                }
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
        })
        .is_some(),
        WM_MOUSELEAVE => with_app(|a| {
            if let Some(i) = a.bar_of(h) {
                a.bars[i].hover = None;
                a.paint_bar(i);
            }
        })
        .is_some(),
        WM_LBUTTONUP | WM_MBUTTONUP => with_app(|a| {
            let (x, y) = lparam_xy(lp);
            let Some(i) = a.bar_of(h) else { return };
            let Some(hit) = a.bars[i].lay.hit(x, y) else { return };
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
            if let Some(i) = a.bar_of(h) {
                if a.bars[i].lay.hit(pt.x as f32, pt.y as f32) == Some(Hit::Quick) {
                    let v = (a.m.status.volume as i32 + delta.signum() * 2).clamp(0, 100) as u32;
                    a.m.status.volume = v;
                    let _ = audio::set_volume(v, Mode::Apply);
                    a.paint_bar(i);
                }
            }
        })
        .is_some(),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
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
            let (x, y) = lparam_xy(lp);
            let drag = a.panel.as_ref().and_then(|p| p.drag);
            if let Some(i) = drag {
                a.slider_to(i, x);
                return;
            }
            let Some(p) = a.panel.as_mut() else { return };
            let hit = p.hits.iter().find(|(r, _)| r.has(x, y)).map(|(_, h)| *h);
            if hit != p.hover {
                p.hover = hit;
                if let Some(Hit::Result(i)) = hit {
                    a.m.sel = i;
                    a.paint_panel();
                }
            }
        })
        .is_some(),
        WM_LBUTTONDOWN => with_app(|a| {
            let (x, y) = lparam_xy(lp);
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
        for (name, proc_) in [(BAR_CLASS, bar_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (PANEL_CLASS, panel_proc)] {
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
    let app = App { dev, m, bars: vec![], panel: None, acts: acts.clone(), status_slot: status_slot.clone(), apps_slot: apps_slot.clone(), meter: meter::Meter::new(), last_minute: String::new(), no_layout_fix: false, tray_on: target.is_some() };
    APP.with(|a| *a.borrow_mut() = Some(app));
    with_app(|a| {
        a.build_bars();
        let _ = &a.last_minute;
    });
    let main = with_app(|a| a.bars.first().map(|b| b.surf.hwnd)).flatten().ok_or("no monitor")?;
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
    // shut down: restore the taskbar first
    stop.store(true, Ordering::SeqCst);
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
        for b in a.bars.drain(..) {
            unsafe {
                let _ = DestroyWindow(b.surf.hwnd);
            }
        }
    });
    taskbar::log("bar stopped");
    Ok(())
}
