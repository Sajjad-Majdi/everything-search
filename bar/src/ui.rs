//! Layout and drawing of the bar islands, the launcher and the quick panel. Coordinates are physical pixels
//! local to one monitor; `s` is the monitor scale (1.0 at 96 DPI).
use crate::gfx::*;
use crate::model::*;
use crate::theme::Theme;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1Image};

pub const ISL_H: f32 = 54.0;
pub const EDGE: f32 = 8.0;
pub const RAD: f32 = 18.0;
pub const TILE: f32 = 44.0;
pub const ICON: f32 = 28.0;

// Segoe Fluent Icons
pub mod g {
    pub const SEARCH: u32 = 0xE721;
    pub const CHEVRON_UP: u32 = 0xE70E;
    pub const CHEVRON_RIGHT: u32 = 0xE76C;
    pub const SHIELD: u32 = 0xEA18;
    pub const WIFI: [u32; 4] = [0xE872, 0xE873, 0xE874, 0xE701];
    pub const ETHERNET: u32 = 0xE839;
    pub const GLOBE: u32 = 0xE774;
    pub const VOL: [u32; 4] = [0xE992, 0xE993, 0xE994, 0xE995];
    pub const MUTE: u32 = 0xE74F;
    pub const BLUETOOTH: u32 = 0xE702;
    pub const SUN: u32 = 0xE706;
    pub const MOON: u32 = 0xE708;
    pub const COLOR: u32 = 0xE790;
    pub const VPN: u32 = 0xE705;
    pub const POWER: u32 = 0xE7E8;
    pub const SETTINGS: u32 = 0xE713;
    pub const PLAY: u32 = 0xE768;
    pub const PAUSE: u32 = 0xE769;
    pub const NEXT: u32 = 0xE893;
    pub const PREV: u32 = 0xE892;
    pub const LOCK: u32 = 0xE72E;
    pub const RESTART: u32 = 0xE777;
    pub const SIGNOUT: u32 = 0xE748;
    pub const SLEEP: u32 = 0xE708;
    pub const CALC: u32 = 0xE8EF;
    pub const DOC: u32 = 0xE8A5;
    pub const FOLDER: u32 = 0xE8B7;
    pub const OPEN_EXT: u32 = 0xE8A7;
    pub const APPS: u32 = 0xE71D;
    pub const WINDOW: u32 = 0xE737;
    pub const CHECK: u32 = 0xE73E;
    pub const ERROR: u32 = 0xE783;
    pub const ALL_APPS: u32 = 0xE8FD;
    pub const UNDO: u32 = 0xE7A7;
    pub const QUIT: u32 = 0xE8BB;
    pub const ADD: u32 = 0xE710;
    pub const PIN: u32 = 0xE718;
    pub const UNPIN: u32 = 0xE77A;
    pub const ADMIN: u32 = 0xE7EF;
    pub const NEW_WINDOW: u32 = 0xE78B;
    pub const CLOSE: u32 = 0xE8BB;
    pub const DELETE: u32 = 0xE74D;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Start,
    Search,
    Dock(usize),
    Tray,
    Meter,
    Lang,
    Quick,
    Clock,
    Activity(usize),
    // launcher
    Field,
    Result(usize),
    StartApp(usize),
    Recent(usize),
    Power(usize),
    AllApp(usize),
    LayoutUndo,
    // quick panel
    QTile(usize),
    QSlider(usize),
    QMedia(usize),
    QPower,
    QSettings,
    QQuit,
    Workspace(usize),
    WsAdd,
    /// right-click menu row
    Menu(usize),
    /// settings page: (option, value)
    SetOpt(u8, u8),
    /// preview thumbnail k: open / close
    Thumb(usize),
    ThumbClose(usize),
}

/// Where everything on one monitor's bar is.
#[derive(Clone, Debug, Default)]
pub struct BarLayout {
    /// the workspace switcher (far left)
    pub ws_isl: R,
    pub apps_isl: R,
    pub status_isl: R,
    pub acts: Vec<R>,
    pub tile: f32,
    pub hits: Vec<(R, Hit)>,
    pub divider_x: Option<f32>,
    /// the line after Start and Search
    pub lead_divider_x: Option<f32>,
}

impl BarLayout {
    pub fn islands(&self) -> Vec<R> {
        let mut v = vec![self.ws_isl, self.apps_isl, self.status_isl];
        v.extend(self.acts.iter().copied());
        v.retain(|r| r.w > 0.0);
        v
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().find(|(r, _)| r.has(x, y)).map(|(_, h)| *h)
    }
}

pub struct StatusParts {
    pub tray: bool,
    pub meter_w: f32,
    pub clock_w: f32,
}

fn clock_lines(m: &Model) -> (String, String) {
    let c = &m.clock;
    let month_day = c.gregorian.rsplit_once(',').map(|(a, _)| a.to_string()).unwrap_or_default();
    (format!("{} {}", c.time, c.ampm), format!("{} · {}", c.jalali, month_day))
}

pub fn layout_bar(cv: &Canvas, m: &Model, dock: &[DockItem], w: f32, h: f32, s: f32) -> BarLayout {
    let mut lay = BarLayout::default();
    let ih = ISL_H * s;
    let y = h - EDGE * s - ih;
    let pad = 5.0 * s;
    // status island width from its parts
    let (l1, l2) = clock_lines(m);
    let clock_w = cv.measure(&l1, 12.5 * s, 600).max(cv.measure(&l2, 11.0 * s, 400)) + 22.0 * s;
    let meter_w = if m.cfg.meter { 128.0 * s } else { 0.0 };
    let tray_w = 34.0 * s;
    let lang_w = 40.0 * s;
    let cluster_w = (16.0 * 3.0 + 12.0 * 4.0) * s + if m.status.battery.present { 40.0 * s } else { 0.0 } + 16.0 * s;
    let seps = 3.0 * 7.0 * s;
    let status_w = pad * 2.0 + tray_w + meter_w + lang_w + cluster_w + clock_w + seps;
    let sy = if m.cfg.status_top { EDGE * s } else { y };
    lay.status_isl = R::new(w - EDGE * s - status_w, sy, status_w, ih);
    // status hits
    let mut x = lay.status_isl.x + pad;
    let cell = |x: f32, cw: f32| R::new(x, sy + 4.0 * s, cw, ih - 8.0 * s);
    lay.hits.push((cell(x, tray_w), Hit::Tray));
    x += tray_w + 7.0 * s;
    if meter_w > 0.0 {
        lay.hits.push((cell(x, meter_w), Hit::Meter));
        x += meter_w + 7.0 * s;
    }
    lay.hits.push((cell(x, lang_w), Hit::Lang));
    x += lang_w + 7.0 * s;
    lay.hits.push((cell(x, cluster_w), Hit::Quick));
    x += cluster_w;
    lay.hits.push((cell(x, lay.status_isl.r() - pad - x), Hit::Clock));

    // live activities: pills left of the status island (bar row)
    let mut ax = if m.cfg.status_top { w - EDGE * s } else { lay.status_isl.x - 8.0 * s };
    for (i, a) in m.activities.iter().enumerate().take(3) {
        let label = activity_label(a);
        let pw = (cv.measure(&label, 12.0 * s, 600) + 44.0 * s).min(220.0 * s);
        let r = R::new(ax - pw, y + 6.0 * s, pw, ih - 12.0 * s);
        lay.acts.push(r);
        lay.hits.push((r, Hit::Activity(i)));
        ax = r.x - 8.0 * s;
    }
    let right_limit = if m.cfg.status_top { ax } else { ax.min(lay.status_isl.x - 8.0 * s) };

    // workspaces, far left: names as text, the current one on a plate, "+" at the end
    let mut wx = EDGE * s + pad;
    for (i, wsp) in m.ws.list.iter().enumerate() {
        let ww = cv.measure(&wsp.name, 13.0 * s, 600) + 24.0 * s;
        lay.hits.push((R::new(wx, y + 9.0 * s, ww, ih - 18.0 * s), Hit::Workspace(i)));
        wx += ww + 2.0 * s;
    }
    lay.hits.push((R::new(wx, y + 9.0 * s, 32.0 * s, ih - 18.0 * s), Hit::WsAdd));
    wx += 32.0 * s + pad;
    lay.ws_isl = R::new(EDGE * s, y, wx - EDGE * s, ih);

    // ONE centre island (Sajjad): [Start][Search icon] | pinned apps | open apps, exactly centred;
    // tiles shrink (never fold) to fit
    let n = dock.len() as f32;
    let pinned = dock.iter().filter(|d| d.pinned).count();
    let has_div = pinned > 0 && pinned < dock.len();
    let lead = 2.0 * TILE * s + if dock.is_empty() { 0.0 } else { 13.0 * s };
    let mut tile = TILE * s;
    loop {
        let aw = pad * 2.0 + lead * (tile / (TILE * s)) + n * tile + if has_div { 13.0 * s } else { 0.0 };
        let ax0 = (w - aw) / 2.0;
        let fits = ax0 >= lay.ws_isl.r() + 8.0 * s && ax0 + aw <= right_limit;
        if fits || tile <= 30.0 * s {
            lay.apps_isl = R::new(ax0, y, aw, ih);
            break;
        }
        tile -= 1.0 * s;
    }
    lay.tile = tile;
    let ty = y + (ih - tile) / 2.0;
    let mut tx = lay.apps_isl.x + pad;
    lay.hits.push((R::new(tx, ty, tile, tile), Hit::Start));
    tx += tile;
    lay.hits.push((R::new(tx, ty, tile, tile), Hit::Search));
    tx += tile;
    if !dock.is_empty() {
        lay.lead_divider_x = Some(tx + 6.5 * s);
        tx += 13.0 * s;
    }
    for (i, _) in dock.iter().enumerate() {
        if has_div && i == pinned {
            lay.divider_x = Some(tx + 6.5 * s);
            tx += 13.0 * s;
        }
        lay.hits.push((R::new(tx, ty, tile, tile), Hit::Dock(i)));
        tx += tile;
    }
    lay
}

pub fn activity_label(a: &rtbcore::progress::Activity) -> String {
    use rtbcore::progress::State;
    match a.state {
        State::Running => match a.value {
            Some(v) => format!("{} {}%", a.name, (v * 100.0).round() as u32),
            None => a.name.clone(),
        },
        State::Done => format!("{} done", a.name),
        State::Failed => format!("{} failed", a.name),
    }
}

/// Liquid glass: soft shadow, the (blurred) backdrop, a tint, a sheen on the upper half, a light top edge.
pub fn glass(cv: &Canvas, t: &Theme, r: R, rad: f32, s: f32, backdrop: Option<&ID2D1Image>, strong: bool, blur: bool) {
    cv.shadow(r, rad, 6.0 * s, 16.0 * s, t.shadow);
    if let Some(img) = backdrop {
        if cv.clip_round(r, rad) {
            cv.draw_image(img);
            cv.pop_layer();
        }
    }
    let tint = if !blur && backdrop.is_none() { t.solid } else if strong { t.glass_strong } else { t.glass };
    cv.fill_round(r, rad, tint);
    cv.fill_round_vgrad(r, rad, t.sheen, t.sheen.a(0.0), 0.55);
    cv.stroke_round_vgrad(r, rad, t.edge_top, t.edge_bottom, 1.0_f32.max(s.floor()));
}

/// Bitmaps for icons, per canvas.
pub struct IconCache(pub HashMap<String, Option<ID2D1Bitmap>>);

impl IconCache {
    pub fn get(&mut self, cv: &Canvas, m: &mut Model, key: &str, size: u32) -> Option<ID2D1Bitmap> {
        let k = format!("{size}|{key}");
        if let Some(b) = self.0.get(&k) {
            return b.clone();
        }
        let b = m.icon(key, size).and_then(|img| cv.make_bitmap(img.w, img.h, &img.px));
        self.0.insert(k, b.clone());
        b
    }
}

fn start_logo(cv: &Canvas, t: &Theme, c: R, s: f32) {
    let q = 10.5 * s;
    let gap = 2.5 * s;
    let x0 = c.cx() - q - gap / 2.0;
    let y0 = c.cy() - q - gap / 2.0;
    let alphas = [1.0, 0.75, 0.75, 0.55];
    for i in 0..4 {
        let (dx, dy) = ((i % 2) as f32, (i / 2) as f32);
        cv.fill_round(R::new(x0 + dx * (q + gap), y0 + dy * (q + gap), q, q), 3.0 * s, t.accent.a(alphas[i]));
    }
}

fn battery_shape(cv: &Canvas, t: &Theme, x: f32, cy: f32, s: f32, pct: u32, charging: bool) {
    let (bw, bh) = (20.0 * s, 10.0 * s);
    let r = R::new(x, cy - bh / 2.0, bw, bh);
    cv.stroke_round(r, 2.5 * s, t.text.a(0.85), 1.2 * s);
    cv.fill_round(R::new(r.r() + 0.5 * s, cy - 2.5 * s, 2.0 * s, 5.0 * s), 1.0 * s, t.text.a(0.85));
    let col = if charging { t.ok } else if pct < 10 { t.danger } else if pct < 20 { t.warn } else { t.text };
    let fw = (bw - 4.0 * s) * (pct.min(100) as f32 / 100.0);
    cv.fill_round(R::new(x + 2.0 * s, cy - bh / 2.0 + 2.0 * s, fw.max(1.0), bh - 4.0 * s), 1.0 * s, col);
}

/// Draw one monitor's bar. `hover`: the hit under the pointer.
pub fn draw_bar(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, dock: &[DockItem], lay: &BarLayout, s: f32, backdrop: Option<&ID2D1Image>, hover: Option<Hit>) {
    let blur = m.cfg.blur;
    let rad = RAD * s;
    let hov = |h: Hit| hover == Some(h);
    // workspaces
    glass(cv, t, lay.ws_isl, rad, s, backdrop, false, blur);
    for (r, h) in &lay.hits {
        match *h {
            Hit::Workspace(i) => {
                let cur = i == m.ws.cur;
                if cur {
                    cv.fill_round(*r, 11.0 * s, t.tile.mix(t.hover, 0.5));
                    cv.stroke_round(*r, 11.0 * s, t.tile_border, 1.0);
                } else if hov(*h) {
                    cv.fill_round(*r, 11.0 * s, t.hover);
                }
                let name = m.ws.list.get(i).map(|w| w.name.clone()).unwrap_or_default();
                cv.text(&name, *r, 13.0 * s, if cur { 600 } else { 500 }, Align::Center, if cur { t.text } else { t.text2 });
            }
            Hit::WsAdd => {
                if hov(*h) {
                    cv.fill_round(*r, 11.0 * s, t.hover);
                }
                cv.glyph(g::ADD, *r, 12.0 * s, t.text2);
            }
            _ => {}
        }
    }
    // the centre island: Start, the search icon, then the apps
    glass(cv, t, lay.apps_isl, rad, s, backdrop, false, blur);
    // motion: the hover plate glides from tile to tile
    if let Some(gr) = m.hover_glide {
        cv.fill_round(gr, 13.0 * s, t.hover);
    }
    for (r, h) in &lay.hits {
        match h {
            Hit::Start => {
                if hov(*h) {
                    cv.fill_round(*r, 13.0 * s, t.hover);
                }
                start_logo(cv, t, *r, s);
            }
            Hit::Search => {
                if hov(*h) {
                    cv.fill_round(*r, 13.0 * s, t.hover);
                }
                cv.glyph(g::SEARCH, *r, 17.0 * s * (lay.tile / (TILE * s)), t.text);
            }
            _ => {}
        }
    }
    if let Some(dx) = lay.lead_divider_x {
        cv.line(dx, lay.apps_isl.y + 14.0 * s, dx, lay.apps_isl.b() - 14.0 * s, t.line, 1.0);
    }
    if let Some(dx) = lay.divider_x {
        cv.line(dx, lay.apps_isl.y + 14.0 * s, dx, lay.apps_isl.b() - 14.0 * s, t.line, 1.0);
    }
    let icon_px = (ICON * s * (lay.tile / (TILE * s))).round() as u32;
    for (r, h) in &lay.hits {
        let Hit::Dock(i) = *h else { continue };
        let d = &dock[i];
        if d.active {
            cv.fill_round(*r, 13.0 * s, t.accent_soft.a(t.accent_soft.3 * 0.8));
        } else if hov(*h) && m.hover_glide.is_none() {
            cv.fill_round(*r, 13.0 * s, t.hover);
        }
        if d.attention {
            cv.fill_round(*r, 13.0 * s, t.warn.a(0.20));
        }
        let ir = R::new(r.cx() - icon_px as f32 / 2.0, r.cy() - icon_px as f32 / 2.0 - 2.0 * s, icon_px as f32, icon_px as f32);
        match icons.get(cv, m, &d.icon, icon_px) {
            Some(b) => cv.bitmap(&b, ir, 1.0),
            None => {
                cv.fill_round(ir, 7.0 * s, t.tile);
                cv.text(&d.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(), ir, 13.0 * s, 600, Align::Center, t.text);
            }
        }
        // marks: dim dot = open, accent pill = in front, warm = asks for attention
        let my = r.b() - 4.0 * s;
        if !d.windows.is_empty() {
            let (mw, c) = if d.active { (16.0 * s, t.accent) } else if d.attention { (16.0 * s, t.warn) } else { (5.0 * s, t.text3) };
            cv.fill_round(R::new(r.cx() - mw / 2.0, my - 1.5 * s, mw, 3.0 * s), 1.5 * s, c);
            if d.windows.len() > 1 && !d.active {
                cv.fill_round(R::new(r.cx() + 4.0 * s, my - 1.5 * s, 3.0 * s, 3.0 * s), 1.5 * s, c);
                cv.fill_round(R::new(r.cx() - 7.0 * s, my - 1.5 * s, 3.0 * s, 3.0 * s), 1.5 * s, c);
            }
        }
    }
    // activities
    for (i, r) in lay.acts.iter().enumerate() {
        let a = &m.activities[i];
        glass(cv, t, *r, r.h / 2.0, s, backdrop, false, blur);
        use rtbcore::progress::State;
        let (fill_c, v) = match a.state {
            State::Running => (t.accent.a(0.30), a.value.unwrap_or(0.0)),
            State::Done => (t.ok.a(0.30), 1.0),
            State::Failed => (t.danger.a(0.30), 1.0),
        };
        if cv.clip_round(*r, r.h / 2.0) {
            cv.fill(R::new(r.x, r.y, r.w * v as f32, r.h), fill_c);
            cv.pop_layer();
        }
        let gl = match a.state {
            State::Done => Some((g::CHECK, t.ok)),
            State::Failed => Some((g::ERROR, t.danger)),
            State::Running => None,
        };
        let cx = r.x + 18.0 * s;
        match gl {
            Some((code, c)) => cv.glyph(code, R::new(cx - 9.0 * s, r.y, 18.0 * s, r.h), 13.0 * s, c),
            None => {
                cv.circle(cx, r.cy(), 7.0 * s, t.track, false, 2.0 * s);
                cv.ring(cx, r.cy(), 7.0 * s, a.value.unwrap_or(0.15) as f32, t.accent, 2.0 * s);
            }
        }
        cv.text(&activity_label(a), R::new(r.x + 32.0 * s, r.y, r.w - 42.0 * s, r.h), 12.0 * s, 600, Align::Left, t.text);
    }
    // status island
    let si = lay.status_isl;
    glass(cv, t, si, rad, s, backdrop, false, blur);
    let sep = |x: f32| cv.line(x, si.y + 15.0 * s, x, si.b() - 15.0 * s, t.line, 1.0);
    for (r, h) in &lay.hits {
        let r = *r;
        if matches!(h, Hit::Tray | Hit::Meter | Hit::Lang | Hit::Quick | Hit::Clock) && hov(*h) {
            cv.fill_round(r, 12.0 * s, t.hover);
        }
        match h {
            Hit::Tray => {
                cv.glyph(g::CHEVRON_UP, r, 11.0 * s, t.text2);
                sep(r.r() + 3.5 * s);
            }
            Hit::Meter => {
                let x = r.x + 8.0 * s;
                let mt = &m.meter;
                cv.text(&format!("↓ {}", rtbcore::meter::rate(mt.down)), R::new(x, r.cy() - 15.0 * s, 72.0 * s, 15.0 * s), 11.0 * s, 500, Align::Left, t.text);
                cv.text(&format!("↑ {}", rtbcore::meter::rate(mt.up)), R::new(x, r.cy(), 72.0 * s, 15.0 * s), 11.0 * s, 500, Align::Left, t.text2);
                // mini CPU graph + RAM bar
                let gx = r.r() - 48.0 * s;
                let gr = R::new(gx, r.cy() - 13.0 * s, 42.0 * s, 18.0 * s);
                let n = m.cpu_hist.len();
                if n > 1 {
                    let pts: Vec<(f32, f32)> = m.cpu_hist.iter().enumerate().map(|(i, v)| (gr.x + gr.w * i as f32 / 29.0, gr.b() - gr.h * (v / 100.0).clamp(0.0, 1.0))).collect();
                    cv.polyline(&pts, t.accent, 1.4 * s);
                } else {
                    cv.line(gr.x, gr.b(), gr.r(), gr.b(), t.accent.a(0.6), 1.2 * s);
                }
                let rb = R::new(gx, r.cy() + 9.0 * s, 42.0 * s, 3.0 * s);
                cv.fill_round(rb, 1.5 * s, t.track);
                cv.fill_round(R::new(rb.x, rb.y, rb.w * (mt.ram / 100.0).clamp(0.0, 1.0), rb.h), 1.5 * s, t.mem);
                sep(r.r() + 3.5 * s);
            }
            Hit::Lang => {
                let mark = if m.status.kb_mark.is_empty() { "ENG".to_string() } else { m.status.kb_mark.clone() };
                if mark == "ENG" {
                    cv.text(&mark, r, 11.0 * s, 600, Align::Center, t.text);
                } else {
                    cv.text_mixed(&mark, r, 14.0 * s, 500, Align::Center, t.text);
                }
                sep(r.r() + 3.5 * s);
            }
            Hit::Quick => {
                let st = &m.status;
                let mut x = r.x + 10.0 * s;
                let cy = r.cy();
                let gbox = |x: f32| R::new(x, cy - 10.0 * s, 16.0 * s, 20.0 * s);
                // proxy shield: green dot when the system proxy is on
                cv.glyph(g::SHIELD, gbox(x), 14.0 * s, if st.proxy_on { t.text } else { t.text3 });
                cv.circle(x + 14.0 * s, cy + 5.0 * s, 3.2 * s, if st.proxy_on { t.ok } else { t.text3.a(0.6) }, true, 0.0);
                x += 28.0 * s;
                let net = if !st.wifi_ssid.is_empty() { g::WIFI[((st.wifi_signal as usize) * 4 / 101).min(3)] } else if st.online { g::ETHERNET } else { g::GLOBE };
                cv.glyph(net, gbox(x), 14.0 * s, if st.online || !st.wifi_ssid.is_empty() { t.text } else { t.text3 });
                x += 28.0 * s;
                let vg = if st.muted { g::MUTE } else { g::VOL[((st.volume as usize) * 4 / 101).min(3)] };
                cv.glyph(vg, gbox(x), 14.0 * s, t.text);
                x += 28.0 * s;
                if st.battery.present {
                    battery_shape(cv, t, x, cy, s, st.battery.percent, st.battery.charging);
                    cv.text(&format!("{}%", st.battery.percent), R::new(x + 25.0 * s, cy - 9.0 * s, 34.0 * s, 18.0 * s), 11.5 * s, 500, Align::Left, t.text);
                }
                sep(r.r() + 3.5 * s);
            }
            Hit::Clock => {
                let (l1, _) = clock_lines(m);
                cv.text(&l1, R::new(r.x, r.cy() - 16.0 * s, r.w - 10.0 * s, 16.0 * s), 12.5 * s, 600, Align::Right, t.text);
                // second line: the Gregorian date at the right end, the Persian date (its own right-to-left run)
                // before it, so the bidi order of the two never mixes
                let greg = m.clock.gregorian.rsplit_once(',').map(|(a, _)| a.to_string()).unwrap_or_default();
                let gw = cv.measure(&greg, 11.0 * s, 400);
                let line = R::new(r.x, r.cy() + 1.0 * s, r.w - 10.0 * s, 15.0 * s);
                cv.text(&greg, line, 11.0 * s, 400, Align::Right, t.text2);
                let dot = R::new(line.x, line.y, line.w - gw - 4.0 * s, line.h);
                cv.text("·", dot, 11.0 * s, 400, Align::Right, t.text3);
                let fa = R::new(line.x, line.y, line.w - gw - 14.0 * s, line.h);
                cv.text(&m.clock.jalali, fa, 11.0 * s, 400, Align::Right, t.text2);
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// launcher

pub struct LauncherLayout {
    pub panel: R,
    pub field: R,
    pub hits: Vec<(R, Hit)>,
}

pub const POWER: [(&str, u32, &str); 5] = [("Lock", g::LOCK, "lock"), ("Sleep", g::SLEEP, "sleep"), ("Restart", g::RESTART, "restart"), ("Shut down", g::POWER, "shutdown"), ("Sign out", g::SIGNOUT, "signout")];

fn kind_glyph(kind: &str) -> u32 {
    match kind {
        "app" => g::APPS,
        "window" => g::WINDOW,
        "setting" => g::SETTINGS,
        "action" => g::POWER,
        "file" => g::DOC,
        _ => g::SEARCH,
    }
}

/// The rows the launcher shows for the current query: (group heading, hits).
pub fn result_groups(m: &Model) -> Vec<(&'static str, Vec<rtbcore::search::Hit>)> {
    let r = &m.results;
    let top = r.top().cloned();
    let mut out = vec![];
    let skip = |v: &Vec<rtbcore::search::Hit>| -> Vec<rtbcore::search::Hit> { v.iter().filter(|h| top.as_ref().is_none_or(|t| !(t.kind == h.kind && t.target == h.target))).cloned().collect() };
    for (name, v) in [("Apps", skip(&r.apps)), ("Windows", skip(&r.windows)), ("Settings", skip(&r.settings)), ("Files", skip(&r.files))] {
        if !v.is_empty() {
            out.push((name, v));
        }
    }
    out
}

pub fn draw_launcher(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, w: f32, h: f32, s: f32, bar_top: f32, backdrop: Option<&ID2D1Image>) -> LauncherLayout {
    let pw = (760.0 * s).min(w - 64.0 * s);
    let px = (w - pw) / 2.0;
    let pad = 14.0 * s;
    let field_h = 52.0 * s;
    let row_h = 40.0 * s;
    // content height
    let mut ch = pad + field_h + 10.0 * s;
    let empty = m.query.trim().is_empty();
    let groups = if empty { vec![] } else { result_groups(m) };
    let top = if empty { None } else { m.results.top().cloned() };
    let calc = if empty { None } else { m.results.calc.clone() };
    if empty {
        if !m.recent.is_empty() {
            ch += 26.0 * s + m.recent.len().min(5) as f32 * row_h;
        }
    } else {
        if calc.is_some() || top.is_some() {
            ch += 72.0 * s + 8.0 * s;
        }
        for (_, v) in &groups {
            ch += 24.0 * s + v.len().min(5) as f32 * row_h + 4.0 * s;
        }
        if groups.is_empty() && top.is_none() && calc.is_none() {
            ch += row_h;
        }
        if !m.results.files_note.is_empty() {
            ch += row_h;
        }
    }
    ch += pad;
    let ch = ch.min(h * 0.78);
    let py = if m.cfg.launcher_center { (h * 0.16).min(h - ch - 20.0 * s) } else { bar_top - 10.0 * s - ch };
    let panel = R::new(px, py, pw, ch);
    let mut hits = vec![];
    glass(cv, t, panel, 26.0 * s, s, backdrop, true, m.cfg.blur);
    let inner_x = px + pad;
    let inner_w = pw - pad * 2.0;
    // field
    let field = R::new(inner_x, py + pad, inner_w, field_h);
    cv.fill_round(field, 16.0 * s, t.field);
    cv.stroke_round(field, 16.0 * s, t.accent.a(0.55), 1.5 * s);
    cv.glyph(if calc.is_some() { g::CALC } else { g::SEARCH }, R::new(field.x + 12.0 * s, field.y, 26.0 * s, field.h), 17.0 * s, t.text2);
    let tx = R::new(field.x + 46.0 * s, field.y, field.w - 60.0 * s, field.h);
    if empty {
        cv.text("Search apps, files, settings", tx, 17.0 * s, 400, Align::Left, t.text3);
    } else {
        let rtl = is_rtl_text(&m.query);
        cv.text(&m.query, tx, 17.0 * s, 400, if rtl { Align::Right } else { Align::Left }, t.text);
    }
    hits.push((field, Hit::Field));
    if let Some(orig) = m.undo.clone().filter(|_| !empty) {
        // the text as it was typed, with ↺ to put it back, at the field's right end
        let label = format!("{orig}  ↺");
        let cw = cv.measure(&label, 12.0 * s, 500) + 20.0 * s;
        let chip = R::new(field.r() - cw - 10.0 * s, field.y + 12.0 * s, cw, field.h - 24.0 * s);
        cv.fill_round(chip, chip.h / 2.0, t.tile);
        cv.stroke_round(chip, chip.h / 2.0, t.tile_border, 1.0);
        cv.text_mixed(&label, chip, 12.0 * s, 500, Align::Center, t.text2);
        hits.push((chip, Hit::LayoutUndo));
    }
    let mut y = field.b() + 10.0 * s;
    let heading = |y: f32, text: &str| cv.text(text, R::new(inner_x + 6.0 * s, y, inner_w, 22.0 * s), 11.5 * s, 600, Align::Left, t.text3);
    if empty {
        // the search page before typing: recent files only (the Start page has its own panel)
        if !m.recent.is_empty() {
            heading(y, "Recent");
            y += 26.0 * s;
        }
        let recent = m.recent.clone();
        for (i, (name, path)) in recent.iter().enumerate().take(5) {
            let r = R::new(inner_x, y, inner_w, row_h);
            let ir = R::new(r.x + 10.0 * s, r.cy() - 10.0 * s, 20.0 * s, 20.0 * s);
            match icons.get(cv, m, &format!("file:{path}"), (20.0 * s) as u32) {
                Some(b) => cv.bitmap(&b, ir, 1.0),
                None => cv.glyph(g::DOC, ir, 15.0 * s, t.text2),
            }
            cv.text(name, R::new(r.x + 42.0 * s, r.y, r.w - 60.0 * s, r.h), 13.5 * s, 400, Align::Left, t.text);
            hits.push((r, Hit::Recent(i)));
            y += row_h;
        }
        return LauncherLayout { panel, field, hits };
    }
    // top card: calculator answer, or the best hit with its actions
    if let Some(c) = &calc {
        let r = R::new(inner_x, y, inner_w, 72.0 * s);
        cv.fill_round(r, 14.0 * s, t.tile);
        cv.stroke_round(r, 14.0 * s, t.accent.a(0.45), 1.0);
        cv.text_mixed(&c.expr, R::new(r.x + 18.0 * s, r.y + 8.0 * s, r.w - 140.0 * s, 20.0 * s), 12.5 * s, 400, Align::Left, t.text2);
        cv.text_mixed(&format!("= {}", c.text), R::new(r.x + 18.0 * s, r.y + 28.0 * s, r.w - 140.0 * s, 36.0 * s), 26.0 * s, 600, Align::Left, t.text);
        action_button(cv, t, R::new(r.r() - 112.0 * s, r.cy() - 15.0 * s, 98.0 * s, 30.0 * s), "Copy  ↵", true, s);
        hits.push((r, Hit::Result(0)));
        y += 80.0 * s;
    } else if let Some(top) = &top {
        let r = R::new(inner_x, y, inner_w, 72.0 * s);
        cv.fill_round(r, 14.0 * s, t.tile);
        cv.stroke_round(r, 14.0 * s, if m.sel == 0 { t.accent.a(0.55) } else { t.tile_border }, 1.0);
        let ir = R::new(r.x + 16.0 * s, r.cy() - 18.0 * s, 36.0 * s, 36.0 * s);
        draw_hit_icon(cv, t, m, icons, top, ir, (36.0 * s) as u32, 22.0 * s);
        cv.text_marked(&top.title, R::new(r.x + 66.0 * s, r.y + 12.0 * s, r.w - 360.0 * s, 26.0 * s), 15.5 * s, 600, t.text, t.accent, &top.matched);
        let detail = hit_detail(m, top);
        cv.text(&detail, R::new(r.x + 66.0 * s, r.y + 38.0 * s, r.w - 360.0 * s, 22.0 * s), 12.5 * s, 400, Align::Left, t.text2);
        let mut acts = hit_actions(top);
        let mut bx = r.r() - 14.0 * s;
        let mut primary = true;
        // a setting that is on/off shows its live switch
        if let Some(on) = setting_state(m, &top.target).filter(|_| top.kind == "setting") {
            acts.retain(|a| !a.starts_with("Change"));
            let sw = R::new(bx - 46.0 * s, r.cy() - 12.0 * s, 46.0 * s, 24.0 * s);
            cv.fill_round(sw, 12.0 * s, if on { t.accent } else { t.track });
            let kx = if on { sw.r() - 12.0 * s } else { sw.x + 12.0 * s };
            cv.circle(kx, sw.cy(), 8.0 * s, if on { t.on_accent } else { t.text }, true, 0.0);
            bx = sw.x - 10.0 * s;
            primary = false; // the switch is the main control
        }
        for (i, a) in acts.iter().enumerate().rev() {
            let bw = cv.measure(a, 12.0 * s, 500) + 26.0 * s;
            bx -= bw;
            action_button(cv, t, R::new(bx, r.cy() - 15.0 * s, bw, 30.0 * s), a, primary && i == 0, s);
            bx -= 8.0 * s;
        }
        hits.push((r, Hit::Result(0)));
        y += 80.0 * s;
    }
    let mut idx = 1;
    for (name, v) in &groups {
        heading(y, name);
        y += 24.0 * s;
        for hit in v.iter().take(5) {
            let r = R::new(inner_x, y, inner_w, row_h);
            if y + row_h > panel.b() - pad {
                break;
            }
            if m.sel == idx {
                cv.fill_round(r, 10.0 * s, t.hover);
                cv.fill_round(R::new(r.x + 2.0 * s, r.y + 11.0 * s, 3.0 * s, row_h - 22.0 * s), 1.5 * s, t.accent);
            }
            let ir = R::new(r.x + 12.0 * s, r.cy() - 10.0 * s, 20.0 * s, 20.0 * s);
            draw_hit_icon(cv, t, m, icons, hit, ir, (20.0 * s) as u32, 15.0 * s);
            let tw = (cv.measure(&hit.title, 13.5 * s, 400) + 4.0 * s).min(r.w * 0.55);
            cv.text_marked(&hit.title, R::new(r.x + 44.0 * s, r.y + 9.0 * s, tw, 22.0 * s), 13.5 * s, 400, t.text, t.accent, &hit.matched);
            cv.text(&hit_detail(m, hit), R::new(r.x + 54.0 * s + tw, r.y, r.w - tw - 70.0 * s, r.h), 12.0 * s, 400, Align::Left, t.text3);
            hits.push((r, Hit::Result(idx)));
            idx += 1;
            y += row_h;
        }
        y += 4.0 * s;
    }
    if groups.is_empty() && top.is_none() && calc.is_none() {
        cv.text("No results", R::new(inner_x + 12.0 * s, y, inner_w, row_h), 13.5 * s, 400, Align::Left, t.text2);
    }
    if !m.results.files_note.is_empty() {
        let note = if m.results.files_note.contains("not running") { "Files: start Everything to search files".to_string() } else { format!("Files: {}", m.results.files_note) };
        cv.text(&note, R::new(inner_x + 12.0 * s, panel.b() - pad - row_h, inner_w, row_h), 12.5 * s, 400, Align::Left, t.text3);
    }
    LauncherLayout { panel, field, hits }
}

/// Rows of the Start page's "All apps" list shown at once (two columns).
pub const ALL_ROWS: usize = 7;

/// The Start page (Start button / Win key): bottom centre, just above the bar. Pinned apps, all apps (A to Z,
/// two columns, wheel scrolls), power buttons. Typing opens the search page.
pub fn draw_start(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, w: f32, s: f32, island: R, backdrop: Option<&ID2D1Image>) -> LauncherLayout {
    let pw = (680.0 * s).min(w - 32.0 * s);
    let pad = 14.0 * s;
    let row_h = 36.0 * s;
    let pins: Vec<(String, String)> = m.cfg.pins.iter().filter_map(|p| m.apps.iter().find(|a| &a.id == p).map(|a| (a.id.clone(), a.name.clone()))).take(12).collect();
    let cols = 6usize;
    let pin_rows = pins.len().max(1).div_ceil(cols);
    let ch = pad + 24.0 * s + pin_rows as f32 * 84.0 * s + 8.0 * s + 24.0 * s + ALL_ROWS as f32 * row_h + 14.0 * s + 48.0 * s + pad;
    let px = (island.cx() - pw / 2.0).clamp(8.0 * s, w - pw - 8.0 * s);
    let py = island.y - 10.0 * s - ch;
    let panel = R::new(px, py, pw, ch);
    let mut hits = vec![];
    glass(cv, t, panel, 24.0 * s, s, backdrop, true, m.cfg.blur);
    let ix = px + pad;
    let iw = pw - 2.0 * pad;
    let heading = |y: f32, text: &str| cv.text(text, R::new(ix + 6.0 * s, y, iw, 22.0 * s), 11.5 * s, 600, Align::Left, t.text3);
    let mut y = py + pad;
    heading(y, "Pinned");
    y += 24.0 * s;
    let cell_w = iw / cols as f32;
    for (i, (id, name)) in pins.iter().enumerate() {
        let r = R::new(ix + (i % cols) as f32 * cell_w, y + (i / cols) as f32 * 84.0 * s, cell_w, 80.0 * s);
        if m.sel == i {
            cv.fill_round(r.inset(3.0 * s, 0.0), 12.0 * s, t.hover);
        }
        let ir = R::new(r.cx() - 16.0 * s, r.y + 12.0 * s, 32.0 * s, 32.0 * s);
        if let Some(b) = icons.get(cv, m, &format!("app:{id}"), (32.0 * s) as u32) {
            cv.bitmap(&b, ir, 1.0);
        }
        cv.text(name, R::new(r.x + 4.0 * s, r.y + 50.0 * s, r.w - 8.0 * s, 22.0 * s), 12.0 * s, 400, Align::Center, t.text);
        hits.push((r, Hit::StartApp(i)));
    }
    y += pin_rows as f32 * 84.0 * s + 8.0 * s;
    heading(y, &format!("All apps · {}", m.apps.len()));
    y += 24.0 * s;
    // A to Z in two columns, row by row; the wheel moves by rows
    let total_rows = m.apps.len().div_ceil(2);
    let first = m.start_scroll.min(total_rows.saturating_sub(ALL_ROWS));
    let col_w = iw / 2.0;
    let list = R::new(ix, y, iw, ALL_ROWS as f32 * row_h);
    cv.clip(list);
    let apps: Vec<(String, String)> = m.apps.iter().map(|a| (a.id.clone(), a.name.clone())).collect();
    for row in 0..ALL_ROWS {
        for col in 0..2 {
            let i = (first + row) * 2 + col;
            let Some((id, name)) = apps.get(i) else { continue };
            let r = R::new(ix + col as f32 * col_w, y + row as f32 * row_h, col_w - 4.0 * s, row_h);
            let ir = R::new(r.x + 10.0 * s, r.cy() - 10.0 * s, 20.0 * s, 20.0 * s);
            if let Some(b) = icons.get(cv, m, &format!("app:{id}"), (20.0 * s) as u32) {
                cv.bitmap(&b, ir, 1.0);
            }
            cv.text(name, R::new(r.x + 40.0 * s, r.y, r.w - 46.0 * s, r.h), 13.0 * s, 400, Align::Left, t.text);
            hits.push((r, Hit::AllApp(i)));
        }
    }
    cv.unclip();
    // a thin scroll mark
    if total_rows > ALL_ROWS {
        let track = R::new(px + pw - 7.0 * s, list.y, 3.0 * s, list.h);
        let k = ALL_ROWS as f32 / total_rows as f32;
        let pos = first as f32 / (total_rows - ALL_ROWS) as f32;
        let th = (track.h * k).max(18.0 * s);
        cv.fill_round(R::new(track.x, track.y + (track.h - th) * pos, track.w, th), 1.5 * s, t.text3.a(0.6));
    }
    y += list.h + 14.0 * s;
    cv.line(ix + 6.0 * s, y - 7.0 * s, ix + iw - 6.0 * s, y - 7.0 * s, t.line, 1.0);
    // power buttons, right aligned
    let bw = 106.0 * s;
    let mut bx = ix + iw - bw * POWER.len() as f32;
    for (i, (label, gl, _)) in POWER.iter().enumerate() {
        let r = R::new(bx + 6.0 * s, y + 4.0 * s, bw - 6.0 * s, 40.0 * s);
        cv.fill_round(r, 12.0 * s, t.tile);
        cv.stroke_round(r, 12.0 * s, t.tile_border, 1.0);
        cv.glyph(*gl, R::new(r.x + 8.0 * s, r.y, 20.0 * s, r.h), 13.0 * s, if i == 3 { t.danger } else { t.text2 });
        cv.text(label, R::new(r.x + 32.0 * s, r.y, r.w - 36.0 * s, r.h), 12.5 * s, 500, Align::Left, t.text);
        hits.push((r, Hit::Power(i)));
        bx += bw;
    }
    LauncherLayout { panel, field: R::default(), hits }
}

fn action_button(cv: &Canvas, t: &Theme, r: R, label: &str, primary: bool, s: f32) {
    if primary {
        cv.fill_round(r, 10.0 * s, t.accent);
        cv.text(label, r, 12.0 * s, 600, Align::Center, t.on_accent);
    } else {
        cv.fill_round(r, 10.0 * s, t.hover);
        cv.stroke_round(r, 10.0 * s, t.tile_border, 1.0);
        cv.text(label, r, 12.0 * s, 500, Align::Center, t.text);
    }
}

pub fn hit_actions(h: &rtbcore::search::Hit) -> Vec<&'static str> {
    match h.kind {
        "app" => vec!["Open  ↵", "Run as admin", "File location"],
        "window" => vec!["Switch to  ↵", "Close"],
        "file" => vec!["Open  ↵", "Open folder", "Copy path"],
        "setting" => match rtbcore::settings::find(&h.target).map(|s| s.kind) {
            Some(rtbcore::settings::Kind::Link) => vec!["Open ↗"],
            _ => vec!["Change  ↵", "Settings ↗"],
        },
        "action" => vec!["Do it  ↵"],
        _ => vec!["Open  ↵"],
    }
}

/// On/off state of a toggle setting (None for other kinds).
fn setting_state(m: &Model, id: &str) -> Option<bool> {
    let st = &m.status;
    match id {
        "dark" => Some(st.dark),
        "mute" => Some(st.muted),
        "wifi" => st.wifi_radio,
        "bluetooth" => st.bt_radio,
        "proxy" => Some(st.proxy_on),
        _ => None,
    }
}

fn hit_detail(m: &Model, h: &rtbcore::search::Hit) -> String {
    match h.kind {
        "app" => "App".into(),
        "window" => format!("Window · {}", h.detail),
        "file" => h.detail.clone(),
        "setting" => {
            let st = &m.status;
            match h.target.as_str() {
                "dark" => format!("Setting · {}", if st.dark { "On" } else { "Off" }),
                "volume" => format!("Setting · {}%", st.volume),
                "mute" => format!("Setting · {}", if st.muted { "On" } else { "Off" }),
                "wifi" => format!("Setting · {}", if st.wifi_radio == Some(true) { if st.wifi_ssid.is_empty() { "On".to_string() } else { st.wifi_ssid.clone() } } else { "Off".into() }),
                "bluetooth" => format!("Setting · {}", if st.bt_radio == Some(true) { "On" } else { "Off" }),
                "brightness" => st.brightness.map(|b| format!("Setting · {b}%")).unwrap_or_else(|| "Setting".into()),
                "proxy" => format!("Setting · {}", if st.proxy_on { st.proxy_server.as_str() } else { "Off" }),
                _ => "Setting".into(),
            }
        }
        "action" => "Power".into(),
        _ => h.detail.clone(),
    }
}

fn draw_hit_icon(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, h: &rtbcore::search::Hit, r: R, px: u32, gsize: f32) {
    let key = match h.kind {
        "app" => Some(format!("app:{}", h.target)),
        "file" => Some(format!("file:{}", h.target)),
        "window" => Some(format!("hwnd:{}", h.target)),
        _ => None,
    };
    if let Some(k) = key {
        if let Some(b) = icons.get(cv, m, &k, px) {
            cv.bitmap(&b, r, 1.0);
            return;
        }
    }
    // a window whose own icon cannot be read: its exe's icon
    if h.kind == "window" {
        let exe = m.windows.iter().find(|w| w.hwnd.to_string() == h.target).map(|w| w.exe.clone()).unwrap_or_default();
        if !exe.is_empty() {
            if let Some(b) = icons.get(cv, m, &format!("exe:{exe}"), px) {
                cv.bitmap(&b, r, 1.0);
                return;
            }
        }
    }
    cv.fill_round(r, r.w * 0.28, t.accent_soft);
    let gl = match h.target.as_str() {
        "dark" => g::COLOR,
        "volume" | "mute" | "output" => g::VOL[3],
        "brightness" => g::SUN,
        "wifi" => g::WIFI[3],
        "bluetooth" => g::BLUETOOTH,
        "proxy" => g::SHIELD,
        "vpn" => g::VPN,
        "nightlight" => g::MOON,
        "lock" => g::LOCK,
        "restart" => g::RESTART,
        "signout" => g::SIGNOUT,
        _ => kind_glyph(h.kind),
    };
    cv.glyph(gl, r, gsize * 0.8, t.accent);
}

// ---------------------------------------------------------------------------------------------------------------
// quick panel

pub struct Tile {
    pub name: &'static str,
    pub glyph: u32,
    pub on: bool,
    pub detail: String,
    pub link: bool,
    pub enabled: bool,
}

pub fn quick_tiles(m: &Model) -> Vec<Tile> {
    let st = &m.status;
    let v2 = st.vpns.iter().find(|v| v.id == "v2rayn");
    let ws = st.vpns.iter().find(|v| v.id == "windscribe");
    let mut v = vec![
        Tile { name: "Wi-Fi", glyph: g::WIFI[3], on: st.wifi_radio == Some(true), detail: if st.wifi_radio == Some(true) { if st.wifi_ssid.is_empty() { "Not connected".into() } else { st.wifi_ssid.clone() } } else { "Off".into() }, link: false, enabled: st.wifi_radio.is_some() },
        Tile { name: "Bluetooth", glyph: g::BLUETOOTH, on: st.bt_radio == Some(true), detail: if st.bt_radio == Some(true) { "On".into() } else { "Off".into() }, link: false, enabled: st.bt_radio.is_some() },
        Tile { name: "Dark mode", glyph: g::COLOR, on: st.dark, detail: if st.dark { "On".into() } else { "Off".into() }, link: false, enabled: true },
        Tile { name: "Proxy", glyph: g::SHIELD, on: st.proxy_on, detail: if st.proxy_on { format!("v2rayN · {}", st.proxy_server) } else { "Off".into() }, link: false, enabled: v2.is_some_and(|v| v.installed_running) || !st.proxy_server.is_empty() },
    ];
    if let Some(w) = ws {
        // read-only (hub rule): shows the state, never toggles
        v.push(Tile { name: "Windscribe", glyph: g::VPN, on: w.connected, detail: if w.connected { "Connected".into() } else if w.installed_running { "Off".into() } else { "Not running".into() }, link: false, enabled: false });
    }
    v.push(Tile { name: "Night light", glyph: g::MOON, on: false, detail: "Settings ↗".into(), link: true, enabled: true });
    v
}

pub struct QuickLayout {
    pub panel: R,
    pub hits: Vec<(R, Hit)>,
    pub sliders: Vec<R>,
}

pub fn draw_quick(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, anchor: R, s: f32, backdrop: Option<&ID2D1Image>) -> QuickLayout {
    let pw = 372.0 * s;
    let pad = 14.0 * s;
    let tiles = quick_tiles(m);
    let rows = tiles.len().div_ceil(3);
    let tile_h = 70.0 * s;
    let has_media = m.status.media.as_ref().is_some_and(|t| !t.title.is_empty());
    let sliders = if m.status.brightness.is_some() { 2 } else { 1 };
    let ph = pad + 34.0 * s + rows as f32 * (tile_h + 8.0 * s) + 6.0 * s + sliders as f32 * 40.0 * s + if has_media { 82.0 * s } else { 0.0 } + pad;
    let px = anchor.r() - pw;
    let py = if anchor.y < 200.0 { anchor.b() + 10.0 * s } else { anchor.y - 10.0 * s - ph };
    let panel = R::new(px, py, pw, ph);
    glass(cv, t, panel, 20.0 * s, s, backdrop, true, m.cfg.blur);
    let mut hits = vec![];
    let ix = px + pad;
    let iw = pw - 2.0 * pad;
    // top line: battery left, settings + power right
    let mut y = py + pad;
    let b = &m.status.battery;
    if b.present {
        battery_shape(cv, t, ix + 2.0 * s, y + 13.0 * s, s, b.percent, b.charging);
        let left = b.seconds_left.map(rtbcore::settings::format_duration).map(|d| format!(" · {d}")).unwrap_or_else(|| if b.on_ac { " · Plugged in".into() } else { String::new() });
        cv.text(&format!("{}%{left}", b.percent), R::new(ix + 30.0 * s, y, iw - 120.0 * s, 26.0 * s), 12.5 * s, 500, Align::Left, t.text);
    }
    // Quit Rust Taskbar (the Windows taskbar comes back), the bar's settings, power
    for (i, (gl, hit)) in [(g::QUIT, Hit::QQuit), (g::SETTINGS, Hit::QSettings), (g::POWER, Hit::QPower)].iter().enumerate() {
        let r = R::new(ix + iw - (3 - i) as f32 * 34.0 * s, y - 2.0 * s, 30.0 * s, 30.0 * s);
        cv.fill_round(r, 15.0 * s, t.tile);
        cv.stroke_round(r, 15.0 * s, t.tile_border, 1.0);
        cv.glyph(*gl, r, 13.0 * s, t.text2);
        hits.push((r, *hit));
    }
    y += 34.0 * s;
    let tw = (iw - 16.0 * s) / 3.0;
    for (i, tl) in tiles.iter().enumerate() {
        let r = R::new(ix + (i % 3) as f32 * (tw + 8.0 * s), y + (i / 3) as f32 * (tile_h + 8.0 * s), tw, tile_h);
        let (bg, fg, fg2) = if tl.on && tl.enabled { (t.accent, t.on_accent, t.on_accent.a(0.8)) } else if tl.on { (t.accent.a(0.45), t.on_accent, t.on_accent.a(0.8)) } else { (t.tile, if tl.enabled { t.text } else { t.text2 }, t.text3) };
        cv.fill_round(r, 12.0 * s, bg);
        if !tl.on {
            cv.stroke_round(r, 12.0 * s, t.tile_border, 1.0);
        }
        cv.glyph(tl.glyph, R::new(r.x + 10.0 * s, r.y + 8.0 * s, 20.0 * s, 20.0 * s), 14.0 * s, fg);
        if tl.link {
            cv.glyph(g::OPEN_EXT, R::new(r.r() - 26.0 * s, r.y + 8.0 * s, 18.0 * s, 18.0 * s), 10.0 * s, fg2);
        }
        cv.text(tl.name, R::new(r.x + 12.0 * s, r.y + 32.0 * s, r.w - 18.0 * s, 18.0 * s), 12.5 * s, 600, Align::Left, fg);
        cv.text(&tl.detail, R::new(r.x + 12.0 * s, r.y + 49.0 * s, r.w - 18.0 * s, 16.0 * s), 11.0 * s, 400, Align::Left, fg2);
        hits.push((r, Hit::QTile(i)));
    }
    y += rows as f32 * (tile_h + 8.0 * s) + 6.0 * s;
    let mut srs = vec![];
    let mut slider = |y: f32, gl: u32, v: u32, idx: usize| {
        cv.glyph(gl, R::new(ix, y, 24.0 * s, 32.0 * s), 15.0 * s, t.text);
        let tr = R::new(ix + 36.0 * s, y + 14.0 * s, iw - 84.0 * s, 4.0 * s);
        cv.fill_round(tr, 2.0 * s, t.track);
        let fx = tr.w * (v.min(100) as f32 / 100.0);
        cv.fill_round(R::new(tr.x, tr.y, fx, tr.h), 2.0 * s, t.accent);
        cv.circle(tr.x + fx, tr.cy(), 9.0 * s, if t.dark { crate::gfx::C::hex(0x2A323C) } else { crate::gfx::C::hex(0xF3F6F9) }, true, 0.0);
        cv.circle(tr.x + fx, tr.cy(), 9.0 * s, t.tile_border, false, 1.0);
        cv.circle(tr.x + fx, tr.cy(), 4.5 * s, t.accent, true, 0.0);
        cv.text(&v.to_string(), R::new(tr.r() + 12.0 * s, y, 36.0 * s, 32.0 * s), 12.5 * s, 500, Align::Right, t.text2);
        let hr = R::new(tr.x - 8.0 * s, y, tr.w + 16.0 * s, 32.0 * s);
        hits.push((hr, Hit::QSlider(idx)));
        srs.push(tr);
    };
    if let Some(bv) = m.status.brightness {
        slider(y, g::SUN, bv, 0);
        y += 40.0 * s;
    }
    let vol_glyph = if m.status.muted { g::MUTE } else { g::VOL[3] };
    slider(y, vol_glyph, m.status.volume, 1);
    y += 40.0 * s;
    if has_media {
        let tr = m.status.media.clone().unwrap_or_default();
        let r = R::new(ix, y + 4.0 * s, iw, 70.0 * s);
        cv.fill_round(r, 14.0 * s, t.tile);
        cv.stroke_round(r, 14.0 * s, t.tile_border, 1.0);
        let art = R::new(r.x + 10.0 * s, r.y + 10.0 * s, 50.0 * s, 50.0 * s);
        let app_icon = m.apps.iter().find(|a| a.id == tr.app || a.path.to_lowercase().ends_with(&tr.app.to_lowercase())).map(|a| format!("app:{}", a.id));
        cv.fill_round(art, 10.0 * s, t.accent_soft);
        if let Some(b) = app_icon.and_then(|k| icons.get(cv, m, &k, (32.0 * s) as u32)) {
            cv.bitmap(&b, R::new(art.cx() - 16.0 * s, art.cy() - 16.0 * s, 32.0 * s, 32.0 * s), 1.0);
        }
        cv.text(&tr.title, R::new(art.r() + 12.0 * s, r.y + 14.0 * s, r.w - 190.0 * s, 20.0 * s), 13.0 * s, 600, Align::Left, t.text);
        cv.text(&tr.artist, R::new(art.r() + 12.0 * s, r.y + 34.0 * s, r.w - 190.0 * s, 18.0 * s), 11.5 * s, 400, Align::Left, t.text2);
        if tr.duration_s > 0.0 {
            let pr = R::new(art.r() + 12.0 * s, r.y + 56.0 * s, r.w - 190.0 * s, 3.0 * s);
            cv.fill_round(pr, 1.5 * s, t.track);
            cv.fill_round(R::new(pr.x, pr.y, pr.w * (tr.position_s / tr.duration_s).clamp(0.0, 1.0) as f32, pr.h), 1.5 * s, t.accent);
        }
        let playing = tr.status == "playing";
        for (i, gl) in [g::PREV, if playing { g::PAUSE } else { g::PLAY }, g::NEXT].iter().enumerate() {
            let br = R::new(r.r() - 118.0 * s + i as f32 * 36.0 * s, r.cy() - 16.0 * s, 32.0 * s, 32.0 * s);
            if i == 1 {
                cv.circle(br.cx(), br.cy(), 16.0 * s, t.accent, true, 0.0);
            }
            cv.glyph(*gl, br, 13.0 * s, if i == 1 { t.on_accent } else { t.text });
            hits.push((br, Hit::QMedia(i)));
        }
    }
    QuickLayout { panel, hits, sliders: srs }
}

// ---------------------------------------------------------------------------------------------------------------
// right-click menu, settings page, window previews

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuAct {
    NewWindow,
    Pin,
    Unpin,
    RunAdmin,
    CloseAll,
    NewWorkspace,
    DeleteWorkspace,
}

/// The rows of a dock item's menu.
pub fn dock_menu(d: &DockItem) -> Vec<(String, u32, MenuAct)> {
    let mut v = vec![];
    if d.app_id.is_some() {
        v.push(("New window".to_string(), g::NEW_WINDOW, MenuAct::NewWindow));
        if d.pinned {
            v.push(("Unpin from the bar".to_string(), g::UNPIN, MenuAct::Unpin));
        } else {
            v.push(("Pin to the bar".to_string(), g::PIN, MenuAct::Pin));
        }
        v.push(("Run as administrator".to_string(), g::ADMIN, MenuAct::RunAdmin));
    }
    match d.windows.len() {
        0 => {}
        1 => v.push(("Close window".to_string(), g::CLOSE, MenuAct::CloseAll)),
        n => v.push((format!("Close all {n} windows"), g::CLOSE, MenuAct::CloseAll)),
    }
    v
}

/// The rows of a workspace's menu.
pub fn ws_menu(m: &Model) -> Vec<(String, u32, MenuAct)> {
    let mut v = vec![("New workspace".to_string(), g::ADD, MenuAct::NewWorkspace)];
    if m.ws.list.len() > 1 {
        v.push(("Delete (windows stay)".to_string(), g::DELETE, MenuAct::DeleteWorkspace));
    }
    v
}

/// A small glass menu rising from `anchor`.
pub fn draw_menu(cv: &Canvas, t: &Theme, m: &Model, rows: &[(String, u32, MenuAct)], anchor: R, w: f32, s: f32, hover: Option<Hit>) -> (R, Vec<(R, Hit)>) {
    let pw = 236.0 * s;
    let rh = 36.0 * s;
    let pad = 6.0 * s;
    let ph = pad * 2.0 + rows.len().max(1) as f32 * rh;
    let px = (anchor.cx() - pw / 2.0).clamp(8.0 * s, w - pw - 8.0 * s);
    let py = anchor.y - 12.0 * s - ph;
    let panel = R::new(px, py, pw, ph);
    glass(cv, t, panel, 14.0 * s, s, None, true, m.cfg.blur);
    let mut hits = vec![];
    for (i, (label, gl, act)) in rows.iter().enumerate() {
        let r = R::new(px + pad, py + pad + i as f32 * rh, pw - 2.0 * pad, rh);
        if hover == Some(Hit::Menu(i)) {
            cv.fill_round(r, 9.0 * s, t.hover);
        }
        let c = if matches!(act, MenuAct::CloseAll | MenuAct::DeleteWorkspace) { t.danger } else { t.text };
        cv.glyph(*gl, R::new(r.x + 8.0 * s, r.y, 20.0 * s, r.h), 13.0 * s, c);
        cv.text(label, R::new(r.x + 36.0 * s, r.y, r.w - 40.0 * s, r.h), 13.0 * s, 500, Align::Left, c);
        hits.push((r, Hit::Menu(i)));
    }
    (panel, hits)
}

pub const ACCENTS: [u32; 6] = [0x4CC2FF, 0x8C9BFF, 0x5ED0A0, 0xF2B84B, 0xFF7A90, 0xC48BFF];

/// The bar's own settings page (centre of the screen).
pub fn draw_settings(cv: &Canvas, t: &Theme, m: &Model, w: f32, h: f32, s: f32, hover: Option<Hit>) -> (R, Vec<(R, Hit)>) {
    let pw = 560.0 * s;
    let rh = 52.0 * s;
    let pad = 18.0 * s;
    let rows = 7.0;
    let ph = pad + 34.0 * s + rows * rh + 14.0 * s + 44.0 * s + pad;
    let panel = R::new((w - pw) / 2.0, (h - ph) / 2.0 - 40.0 * s, pw, ph);
    glass(cv, t, panel, 24.0 * s, s, None, true, m.cfg.blur);
    let mut hits = vec![];
    let ix = panel.x + pad;
    let iw = pw - 2.0 * pad;
    cv.text("Rust Taskbar settings", R::new(ix, panel.y + pad, iw, 26.0 * s), 16.0 * s, 600, Align::Left, t.text);
    let mut y = panel.y + pad + 34.0 * s;
    let label = |y: f32, text: &str| cv.text(text, R::new(ix, y, 200.0 * s, rh), 13.5 * s, 500, Align::Left, t.text);
    // segmented control
    let seg = |hits: &mut Vec<(R, Hit)>, y: f32, opt: u8, items: &[&str], cur: usize| {
        let sw = 104.0 * s;
        let total = sw * items.len() as f32;
        let r0 = R::new(ix + iw - total, y + 10.0 * s, total, rh - 20.0 * s);
        cv.fill_round(r0, 10.0 * s, t.tile);
        cv.stroke_round(r0, 10.0 * s, t.tile_border, 1.0);
        for (k, it) in items.iter().enumerate() {
            let r = R::new(r0.x + k as f32 * sw, r0.y, sw, r0.h).inset(2.0 * s, 2.0 * s);
            if k == cur {
                cv.fill_round(r, 8.0 * s, t.accent);
            } else if hover == Some(Hit::SetOpt(opt, k as u8)) {
                cv.fill_round(r, 8.0 * s, t.hover);
            }
            cv.text(it, r, 12.5 * s, 500, Align::Center, if k == cur { t.on_accent } else { t.text });
            hits.push((r, Hit::SetOpt(opt, k as u8)));
        }
    };
    let switch = |hits: &mut Vec<(R, Hit)>, y: f32, opt: u8, on: bool| {
        let r = R::new(ix + iw - 46.0 * s, y + (rh - 24.0 * s) / 2.0, 46.0 * s, 24.0 * s);
        cv.fill_round(r, 12.0 * s, if on { t.accent } else { t.track });
        cv.circle(if on { r.r() - 12.0 * s } else { r.x + 12.0 * s }, r.cy(), 8.0 * s, if on { t.on_accent } else { t.text }, true, 0.0);
        hits.push((R::new(ix, y, iw, rh), Hit::SetOpt(opt, 0)));
    };
    let theme_i = match m.cfg.theme {
        ThemeMode::Auto => 0,
        ThemeMode::Dark => 1,
        ThemeMode::Light => 2,
    };
    label(y, "Theme");
    seg(&mut hits, y, 0, &["Windows", "Dark", "Light"], theme_i);
    y += rh;
    label(y, "Accent colour");
    {
        let d = 26.0 * s;
        let mut x = ix + iw - (ACCENTS.len() + 1) as f32 * (d + 10.0 * s);
        // Windows' own accent first
        let win = m.status.accent.unwrap_or(0x4CC2FF);
        for (k, col) in std::iter::once(win).chain(ACCENTS.iter().copied()).enumerate() {
            let r = R::new(x, y + (rh - d) / 2.0, d, d);
            let cur = if k == 0 { m.cfg.accent.is_none() } else { m.cfg.accent == Some(col) };
            cv.circle(r.cx(), r.cy(), d / 2.0, crate::gfx::C::hex(col), true, 0.0);
            if k == 0 {
                cv.glyph(0xE770, r, 11.0 * s, crate::gfx::C::hex(0xFFFFFF).a(0.9));
            }
            if cur {
                cv.circle(r.cx(), r.cy(), d / 2.0 + 3.0 * s, t.text, false, 2.0 * s);
            }
            hits.push((r, Hit::SetOpt(1, k as u8)));
            x += d + 10.0 * s;
        }
    }
    y += rh;
    label(y, "Live meter (net, CPU, RAM)");
    switch(&mut hits, y, 2, m.cfg.meter);
    y += rh;
    label(y, "GPU in the meter");
    switch(&mut hits, y, 3, m.cfg.meter_gpu);
    y += rh;
    label(y, "Search page");
    seg(&mut hits, y, 4, &["Centre", "Bottom"], if m.cfg.launcher_center { 0 } else { 1 });
    y += rh;
    label(y, "Status area");
    seg(&mut hits, y, 5, &["Bottom right", "Top right"], if m.cfg.status_top { 1 } else { 0 });
    y += rh;
    label(y, "Glass blur");
    switch(&mut hits, y, 6, m.cfg.blur);
    y += rh + 14.0 * s;
    cv.line(ix, y - 7.0 * s, ix + iw, y - 7.0 * s, t.line, 1.0);
    let q = R::new(ix + iw - 190.0 * s, y, 190.0 * s, 40.0 * s);
    cv.fill_round(q, 12.0 * s, if hover == Some(Hit::QQuit) { t.danger.a(0.25) } else { t.tile });
    cv.stroke_round(q, 12.0 * s, t.tile_border, 1.0);
    cv.glyph(g::QUIT, R::new(q.x + 10.0 * s, q.y, 20.0 * s, q.h), 12.0 * s, t.danger);
    cv.text("Quit Rust Taskbar", R::new(q.x + 36.0 * s, q.y, q.w - 40.0 * s, q.h), 13.0 * s, 500, Align::Left, t.text);
    hits.push((q, Hit::QQuit));
    (panel, hits)
}

pub const THUMB_W: f32 = 220.0;
pub const THUMB_H: f32 = 132.0;

/// Window previews above a dock item: one frame per window (up to 4) with its title. The live bar puts DWM's
/// live thumbnail into each frame; a screenshot shows the app icon there instead.
pub fn draw_preview(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, d: &DockItem, anchor: R, w: f32, s: f32, hover: Option<Hit>) -> (R, Vec<(R, Hit)>, Vec<R>) {
    let n = d.windows.len().clamp(1, 4);
    let pad = 10.0 * s;
    let (tw, th) = (THUMB_W * s, THUMB_H * s);
    let title_h = 26.0 * s;
    let pw = pad + n as f32 * (tw + pad);
    let ph = pad + title_h + th + pad;
    let px = (anchor.cx() - pw / 2.0).clamp(8.0 * s, w - pw - 8.0 * s);
    let py = anchor.y - 12.0 * s - ph;
    let panel = R::new(px, py, pw, ph);
    glass(cv, t, panel, 16.0 * s, s, None, true, m.cfg.blur);
    let mut hits = vec![];
    let mut frames = vec![];
    for k in 0..n {
        let x = px + pad + k as f32 * (tw + pad);
        let hwnd = d.windows.get(k).copied().unwrap_or(0);
        let title = m.windows.iter().find(|x| x.hwnd == hwnd).map(|x| x.title.clone()).unwrap_or_else(|| d.name.clone());
        let ir = R::new(x, py + pad + 3.0 * s, 18.0 * s, 18.0 * s);
        if let Some(b) = icons.get(cv, m, &d.icon, (18.0 * s) as u32) {
            cv.bitmap(&b, ir, 1.0);
        }
        cv.text(&title, R::new(x + 24.0 * s, py + pad, tw - 52.0 * s, title_h - 2.0 * s), 12.0 * s, 500, Align::Left, t.text);
        let close = R::new(x + tw - 24.0 * s, py + pad + 1.0 * s, 22.0 * s, 22.0 * s);
        if hover == Some(Hit::ThumbClose(k)) {
            cv.fill_round(close, 6.0 * s, t.danger.a(0.85));
        }
        cv.glyph(g::CLOSE, close, 9.0 * s, t.text2);
        let fr = R::new(x, py + pad + title_h, tw, th);
        cv.fill_round(fr, 8.0 * s, t.tile);
        cv.stroke_round(fr, 8.0 * s, if hover == Some(Hit::Thumb(k)) { t.accent } else { t.tile_border }, 1.0_f32.max(s));
        // stand-in under the live thumbnail
        if let Some(b) = icons.get(cv, m, &d.icon, (40.0 * s) as u32) {
            cv.bitmap(&b, R::new(fr.cx() - 20.0 * s, fr.cy() - 20.0 * s, 40.0 * s, 40.0 * s), 0.55);
        }
        hits.push((close, Hit::ThumbClose(k)));
        hits.push((R::new(x, py + pad, tw, title_h + th), Hit::Thumb(k)));
        frames.push(fr.inset(1.0 * s, 1.0 * s));
    }
    (panel, hits, frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_labels() {
        let now = std::time::Instant::now();
        let a = rtbcore::progress::Activity { name: "AIVA".into(), value: Some(0.3), detail: String::new(), state: rtbcore::progress::State::Running, error: String::new(), log: String::new(), started: now, updated: now, hovered: false };
        assert_eq!(activity_label(&a), "AIVA 30%");
        let d = rtbcore::progress::Activity { state: rtbcore::progress::State::Done, ..a.clone() };
        assert_eq!(activity_label(&d), "AIVA done");
    }
}
