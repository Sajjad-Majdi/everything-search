//! Quick Settings pages (round 5, Windows parity): Wi-Fi, Bluetooth, Sound, Project, Accessibility. Each page
//! takes the quick panel's place, like Windows: a back arrow, the title (and the radio switch), the list, and a
//! "More ... settings" link. Every change runs on the quick worker in live.rs; the page shows the answer.
use crate::gfx::*;
use crate::model::*;
use crate::theme::Theme;
use crate::ui::*;
use windows::Win32::Graphics::Direct2D::ID2D1Image;

pub const PAGE_W: f32 = 372.0;
const ROW: f32 = 52.0;

/// The rows of the Project page: (label, mode).
pub const PROJECT: [(&str, &str); 4] = [("PC screen only", "pc"), ("Duplicate", "duplicate"), ("Extend", "extend"), ("Second screen only", "second")];
/// The switches of the Accessibility page: (label, key, glyph).
pub const A11Y: [(&str, &str, u32); 6] = [
    ("Magnifier", "magnifier", 0xE71E),
    ("Color filters", "color_filters", 0xE790),
    ("Narrator", "narrator", 0xE7F5),
    ("Mono audio", "mono_audio", 0xE767),
    ("Live captions", "live_captions", 0xED1E),
    ("Sticky keys", "sticky_keys", 0xE765),
];

pub fn a11y_on(a: &rtbcore::quick::A11y, key: &str) -> bool {
    match key {
        "magnifier" => a.magnifier,
        "color_filters" => a.color_filters,
        "narrator" => a.narrator,
        "mono_audio" => a.mono_audio,
        "live_captions" => a.live_captions,
        "sticky_keys" => a.sticky_keys,
        _ => false,
    }
}

pub fn page_title(p: QPage) -> &'static str {
    match p {
        QPage::Wifi => "Wi-Fi",
        QPage::Bt => "Bluetooth",
        QPage::Sound => "Sound",
        QPage::Project => "Project",
        QPage::A11y => "Accessibility",
        QPage::Background => "Background",
        QPage::None => "",
    }
}

pub fn page_link(p: QPage) -> (&'static str, &'static str) {
    match p {
        QPage::Wifi => ("More Wi-Fi settings", "ms-settings:network-wifi"),
        QPage::Bt => ("More Bluetooth settings", "ms-settings:bluetooth"),
        QPage::Sound => ("More volume settings", "ms-settings:apps-volume"),
        QPage::Project => ("Display settings", "ms-settings:display"),
        QPage::A11y => ("More accessibility settings", "ms-settings:easeofaccess"),
        QPage::Background => ("More background settings", "ms-settings:personalization-background"),
        QPage::None => ("", ""),
    }
}

/// The Wi-Fi rows: the visible networks (the connected one first), at most 9.
pub fn wifi_rows(m: &Model) -> Vec<rtbcore::wlan::Network> {
    m.qdata.wifi.as_ref().map(|w| w.networks.iter().take(9).cloned().collect()).unwrap_or_default()
}

/// The Bluetooth rows: paired devices, then the nearby ones found by "Add device".
pub fn bt_rows(m: &Model) -> Vec<rtbcore::bt::BtDevice> {
    m.qdata.bt.clone().unwrap_or_default().into_iter().take(10).collect()
}

fn button(cv: &Canvas, t: &Theme, m: &Model, r: R, label: &str, primary: bool, hit: Hit, s: f32) {
    let hov = m.hover == Some(hit) || m.pressed == Some(hit);
    if primary {
        cv.fill_round(r, 8.0 * s, if hov { t.accent.mix(C::hex(0xFFFFFF), 0.12) } else { t.accent });
        cv.text(label, r, 12.5 * s, 600, Align::Center, t.on_accent);
    } else {
        cv.fill_round(r, 8.0 * s, if hov { t.hover } else { t.tile });
        cv.stroke_round(r, 8.0 * s, t.tile_border, 1.0);
        cv.text(label, r, 12.5 * s, 500, Align::Center, t.text);
    }
}

fn switch(cv: &Canvas, t: &Theme, r: R, on: bool, s: f32) {
    cv.fill_round(r, r.h / 2.0, if on { t.accent } else { t.track });
    if !on {
        cv.stroke_round(r, r.h / 2.0, t.tile_border, 1.0);
    }
    let k = r.h / 2.0 - 4.0 * s;
    cv.circle(if on { r.r() - r.h / 2.0 } else { r.x + r.h / 2.0 }, r.cy(), k, if on { t.on_accent } else { t.text2 }, true, 0.0);
}

#[allow(clippy::too_many_arguments)]
fn field(cv: &Canvas, t: &Theme, m: &Model, r: R, which: EditField, placeholder: &str, secret: bool, hit: Hit, s: f32) {
    let stored = match which {
        EditField::WifiPass => m.qpass.as_str(),
        EditField::WifiSsid => m.qssid.as_str(),
        _ => "",
    };
    let editing = matches!(&m.edit, Some((f, _)) if *f == which);
    cv.fill_round(r, 8.0 * s, t.field);
    cv.stroke_round(r, 8.0 * s, if editing { t.accent.a(0.8) } else { t.field_border }, 1.0);
    let text = match &m.edit {
        Some((f, b)) if *f == which => {
            if secret {
                "•".repeat(b.chars().count().min(64))
            } else {
                b.clone()
            }
        }
        _ => {
            if secret {
                "•".repeat(stored.chars().count().min(64))
            } else {
                stored.to_string()
            }
        }
    };
    let tr = R::new(r.x + 10.0 * s, r.y, r.w - 20.0 * s, r.h);
    if text.is_empty() && !editing {
        cv.text(placeholder, tr, 12.5 * s, 400, Align::Left, t.text3);
    } else {
        cv.text(&text, tr, 12.5 * s, 400, Align::Left, t.text);
    }
    if editing && m.caret {
        let cx = (tr.x + cv.measure(&text, 12.5 * s, 400).min(tr.w) + 1.0).round();
        cv.fill(R::new(cx, (r.cy() - 8.0 * s).round(), 1.0, (16.0 * s).round()), t.accent);
    }
    let _ = hit;
}

fn check(cv: &Canvas, t: &Theme, r: R, on: bool, label: &str, s: f32) {
    let b = R::new(r.x, r.cy() - 9.0 * s, 18.0 * s, 18.0 * s);
    if on {
        cv.fill_round(b, 4.0 * s, t.accent);
        cv.glyph(0xE73E, b, 10.0 * s, t.on_accent);
    } else {
        cv.stroke_round(b, 4.0 * s, t.text2, 1.0);
    }
    cv.text(label, R::new(b.r() + 8.0 * s, r.y, r.w - 26.0 * s, r.h), 12.5 * s, 400, Align::Left, t.text);
}

fn row_plate(cv: &Canvas, t: &Theme, m: &Model, r: R, hit: Hit, open: bool, s: f32) {
    if open {
        cv.fill_round(r, 10.0 * s, t.tile);
        cv.stroke_round(r, 10.0 * s, t.tile_border, 1.0);
        cv.fill_round(R::new(r.x + 1.0 * s, r.y + 12.0 * s, 3.0 * s, 18.0 * s), 1.5 * s, t.accent);
    } else if m.hover == Some(hit) || m.pressed == Some(hit) {
        cv.fill_round(r, 10.0 * s, t.hover);
    }
}

/// A message line under an open row: an error (red) or a note.
fn msg_line(cv: &Canvas, t: &Theme, m: &Model, key: &str, r: R, s: f32) -> bool {
    match &m.qmsg {
        Some((k, text, err)) if k == key => {
            cv.glyph(if *err { 0xE783 } else { 0xE946 }, R::new(r.x, r.y, 16.0 * s, r.h), 11.0 * s, if *err { t.danger } else { t.text2 });
            cv.text(text, R::new(r.x + 22.0 * s, r.y, r.w - 22.0 * s, r.h), 12.0 * s, 500, Align::Left, if *err { t.danger } else { t.text2 });
            true
        }
        _ => false,
    }
}

/// Height of one page's middle part.
fn body_h(cv: &Canvas, m: &Model, s: f32) -> f32 {
    let _ = cv;
    let row = ROW * s;
    match m.qpage {
        QPage::Wifi => {
            let w = m.qdata.wifi.as_ref();
            if w.is_some_and(|w| !w.radio_on) {
                return 80.0 * s;
            }
            let mut h = 0.0;
            for n in wifi_rows(m) {
                h += row + if m.qopen.as_deref() == Some(n.ssid.as_str()) { wifi_open_h(m, &n, s) } else { 0.0 };
            }
            h += row + if m.qopen.as_deref() == Some(HIDDEN) { 150.0 * s + msg_h(m, HIDDEN, s) } else { 0.0 };
            if w.is_some_and(|w| w.location_blocked) {
                h += 74.0 * s;
            }
            if w.is_none() {
                h += row;
            }
            h
        }
        QPage::Bt => {
            if m.status.bt_radio != Some(true) {
                return 80.0 * s;
            }
            let mut h = 0.0;
            for d in bt_rows(m) {
                h += row + if m.qopen.as_deref() == Some(d.id.as_str()) { 46.0 * s + msg_h(m, &d.id, s) } else { 0.0 };
            }
            h + row + if m.qdata.bt.is_none() { row } else { 0.0 }
        }
        QPage::Sound => {
            let d = &m.qdata;
            30.0 * s + d.outputs.len().max(1) as f32 * 40.0 * s + 44.0 * s + 30.0 * s + d.inputs.len().max(1).min(6) as f32 * 40.0 * s + 30.0 * s + d.sessions.len().max(1).min(8) as f32 * 46.0 * s
        }
        QPage::Project => (PROJECT.len() + 1) as f32 * row,
        QPage::A11y => A11Y.len() as f32 * row,
        QPage::Background => crate::ui::bg_page_h(m, (PAGE_W - 28.0) * s, s),
        QPage::None => 0.0,
    }
}

pub const HIDDEN: &str = "\u{1}hidden";

fn msg_h(m: &Model, key: &str, s: f32) -> f32 {
    if matches!(&m.qmsg, Some((k, _, _)) if k == key) { 26.0 * s } else { 0.0 }
}

/// The key field shows for a secured network without a saved key, or when the saved key was refused.
pub fn wifi_needs_key(m: &Model, n: &rtbcore::wlan::Network) -> bool {
    n.secured && (!n.saved || matches!(&m.qmsg, Some((k, _, true)) if *k == n.ssid))
}

fn wifi_open_h(m: &Model, n: &rtbcore::wlan::Network, s: f32) -> f32 {
    let base = if n.connected {
        46.0 * s
    } else if wifi_needs_key(m, n) {
        // password, connect automatically, buttons
        40.0 * s + 34.0 * s + 46.0 * s
    } else {
        34.0 * s + 46.0 * s
    };
    base + msg_h(m, &n.ssid, s)
}

/// The page in the quick panel's place. `anchor` = the status island (the panel rises from it).
pub fn draw_qpage(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, anchor: R, s: f32, backdrop: Option<&ID2D1Image>) -> QuickLayout {
    let pw = PAGE_W * s;
    let pad = 14.0 * s;
    let head = 50.0 * s;
    let foot = 46.0 * s;
    // a long page scrolls inside: the panel never leaves the screen
    let full = body_h(cv, m, s);
    let chrome = pad + head + 8.0 * s + foot;
    let room = if anchor.y < 200.0 { if m.scr_h > 0.0 { m.scr_h - anchor.b() - 18.0 * s } else { 900.0 * s } } else { anchor.y - 18.0 * s };
    let body_vis = full.min((room - chrome).max(140.0 * s));
    m.qscroll = m.qscroll.clamp(0.0, (full - body_vis).max(0.0));
    let ph = (chrome + body_vis).round();
    let px = anchor.r() - pw;
    let py = if anchor.y < 200.0 { anchor.b() + 10.0 * s } else { anchor.y - 10.0 * s - ph };
    let panel = R::new(px, py, pw, ph);
    glass(cv, t, panel, 20.0 * s, s, backdrop, true, m.cfg.blur);
    let mut hits = vec![];
    let mut sliders = vec![];
    let ix = px + pad;
    let iw = pw - 2.0 * pad;
    // header: back, title, the radio switch
    let mut y = py + pad;
    let back = R::new(ix - 4.0 * s, y + 4.0 * s, 34.0 * s, 34.0 * s);
    if m.hover == Some(Hit::QBack) {
        cv.fill_round(back, 8.0 * s, t.hover);
    }
    cv.glyph(0xE72B, back, 13.0 * s, t.text);
    hits.push((back, Hit::QBack));
    cv.text(page_title(m.qpage), R::new(back.r() + 8.0 * s, y, iw - 120.0 * s, 42.0 * s), 15.0 * s, 600, Align::Left, t.text);
    let radio = match m.qpage {
        QPage::Wifi => Some(m.status.wifi_radio == Some(true)),
        QPage::Bt => Some(m.status.bt_radio == Some(true)),
        _ => None,
    };
    if let Some(on) = radio {
        let sw = R::new(ix + iw - 44.0 * s, y + 11.0 * s, 44.0 * s, 22.0 * s);
        switch(cv, t, sw, on, s);
        hits.push((sw.inset(-6.0 * s, -6.0 * s), Hit::QPageToggle));
    }
    y += head;
    cv.line(px, y - 4.0 * s, px + pw, y - 4.0 * s, t.line, 1.0);
    let row = ROW * s;
    let body_r = R::new(px, y - 3.0 * s, pw, body_vis + 3.0 * s);
    cv.clip(body_r);
    let head_hits = hits.len();
    y -= m.qscroll;
    if !m.qdata.loaded && m.qpage != QPage::Background {
        cv.text("Loading…", R::new(ix + 10.0 * s, y, iw, row), 13.0 * s, 400, Align::Left, t.text2);
    }
    match m.qpage {
        QPage::Wifi => draw_wifi(cv, t, m, ix, iw, &mut y, &mut hits, s),
        QPage::Bt => draw_bt(cv, t, m, ix, iw, &mut y, &mut hits, s),
        QPage::Sound => draw_sound(cv, t, m, icons, ix, iw, &mut y, &mut hits, &mut sliders, s),
        QPage::Project => {
            let cur = m.qdata.project.clone().unwrap_or_default();
            for (i, (label, key)) in PROJECT.iter().enumerate() {
                let r = R::new(ix, y, iw, row - 4.0 * s);
                row_plate(cv, t, m, r, Hit::QRow(i), *key == cur, s);
                let fg = t.text;
                cv.glyph([0xE7F4, 0xE8C8, 0xE7FB, 0xE7F8][i], R::new(r.x + 10.0 * s, r.y, 24.0 * s, r.h), 15.0 * s, fg);
                cv.text(label, R::new(r.x + 46.0 * s, r.y, r.w - 80.0 * s, r.h), 13.5 * s, 500, Align::Left, fg);
                if *key == cur {
                    cv.glyph(0xE73E, R::new(r.r() - 32.0 * s, r.y, 20.0 * s, r.h), 12.0 * s, t.accent);
                }
                hits.push((r, Hit::QRow(i)));
                y += row;
            }
            let r = R::new(ix, y, iw, row - 4.0 * s);
            row_plate(cv, t, m, r, Hit::QRow(PROJECT.len()), false, s);
            cv.glyph(0xEC15, R::new(r.x + 10.0 * s, r.y, 24.0 * s, r.h), 15.0 * s, t.text);
            cv.text("Connect to a wireless display", R::new(r.x + 46.0 * s, r.y, r.w - 80.0 * s, r.h), 13.5 * s, 500, Align::Left, t.text);
            cv.glyph(0xE8A7, R::new(r.r() - 32.0 * s, r.y, 20.0 * s, r.h), 10.0 * s, t.text2);
            hits.push((r, Hit::QRow(PROJECT.len())));
            y += row;
        }
        QPage::A11y => {
            for (i, (label, key, gl)) in A11Y.iter().enumerate() {
                let r = R::new(ix, y, iw, row - 4.0 * s);
                row_plate(cv, t, m, r, Hit::QRow(i), false, s);
                cv.glyph(*gl, R::new(r.x + 10.0 * s, r.y, 24.0 * s, r.h), 15.0 * s, t.text);
                cv.text(label, R::new(r.x + 46.0 * s, r.y, r.w - 110.0 * s, r.h), 13.5 * s, 500, Align::Left, t.text);
                let busy = m.qbusy.as_deref() == Some(*key);
                let sw = R::new(r.r() - 52.0 * s, r.cy() - 11.0 * s, 44.0 * s, 22.0 * s);
                switch(cv, t, sw, a11y_on(&m.qdata.a11y, key) != busy, s);
                hits.push((r, Hit::QRow(i)));
                y += row;
            }
        }
        QPage::Background => crate::ui::draw_bg_page(cv, t, m, icons, ix, iw, &mut y, &mut hits, s),
        QPage::None => {}
    }
    cv.unclip();
    // what scrolled out of sight cannot be clicked
    let mut k = head_hits;
    while k < hits.len() {
        if hits[k].0.cy() < body_r.y || hits[k].0.cy() > body_r.b() {
            hits.remove(k);
        } else {
            let r = hits[k].0;
            let (y0, y1) = (r.y.max(body_r.y), r.b().min(body_r.b()));
            hits[k].0 = R::new(r.x, y0, r.w, y1 - y0);
            k += 1;
        }
    }
    if full > body_vis + 1.0 {
        // a thin scroll mark at the right edge
        let th = (body_vis * body_vis / full).max(24.0 * s);
        let ty = body_r.y + (body_vis - th) * (m.qscroll / (full - body_vis));
        cv.fill_round(R::new(px + pw - 6.0 * s, ty, 3.0 * s, th), 1.5 * s, t.text3);
    }
    // footer link
    let fy = panel.b() - foot;
    cv.line(px, fy, px + pw, fy, t.line, 1.0);
    let (label, _) = page_link(m.qpage);
    let lr = R::new(ix, fy + 6.0 * s, cv.measure(label, 12.5 * s, 500) + 34.0 * s, foot - 12.0 * s);
    if m.hover == Some(Hit::QLink) {
        cv.fill_round(lr, 8.0 * s, t.hover);
    }
    cv.text(label, R::new(lr.x + 8.0 * s, lr.y, lr.w, lr.h), 12.5 * s, 500, Align::Left, t.text);
    cv.glyph(0xE8A7, R::new(lr.r() - 22.0 * s, lr.y, 14.0 * s, lr.h), 9.0 * s, t.text2);
    hits.push((lr, Hit::QLink));
    if m.qpage == QPage::Wifi || m.qpage == QPage::Bt {
        // a busy page shows it at the bottom right
        if m.qbusy.is_some() || m.qdata.bt_scanning {
            cv.text("Working…", R::new(ix + iw - 120.0 * s, fy, 120.0 * s, foot), 12.0 * s, 400, Align::Right, t.text2);
        }
    }
    QuickLayout { panel, hits, sliders }
}

#[allow(clippy::too_many_arguments)]
fn draw_wifi(cv: &Canvas, t: &Theme, m: &Model, ix: f32, iw: f32, y: &mut f32, hits: &mut Vec<(R, Hit)>, s: f32) {
    let row = ROW * s;
    let Some(w) = m.qdata.wifi.clone() else {
        cv.text("Looking for networks…", R::new(ix + 10.0 * s, *y, iw, row), 13.0 * s, 400, Align::Left, t.text2);
        *y += row;
        // the hidden-network row still shows
        hidden_row(cv, t, m, ix, iw, y, hits, s);
        return;
    };
    if !w.radio_on {
        cv.glyph(0xEB55, R::new(ix, *y + 10.0 * s, iw, 30.0 * s), 20.0 * s, t.text3);
        cv.text("Wi-Fi is off", R::new(ix, *y + 42.0 * s, iw, 24.0 * s), 13.0 * s, 500, Align::Center, t.text2);
        *y += 80.0 * s;
        return;
    }
    for (i, n) in wifi_rows(m).iter().enumerate() {
        let open = m.qopen.as_deref() == Some(n.ssid.as_str());
        let h = row + if open { wifi_open_h(m, n, s) } else { 0.0 };
        let r = R::new(ix, *y, iw, h - 4.0 * s);
        row_plate(cv, t, m, r, Hit::QRow(i), open, s);
        let lvl = ((n.signal as usize) * 4 / 101).min(3);
        let gr = R::new(r.x + 8.0 * s, r.y + 6.0 * s, 28.0 * s, 36.0 * s);
        cv.glyph(g::WIFI[lvl], gr, 17.0 * s, t.text);
        if n.secured {
            cv.glyph(0xE72E, R::new(gr.r() - 12.0 * s, gr.y + 18.0 * s, 12.0 * s, 14.0 * s), 8.0 * s, t.text);
        }
        cv.text(&n.ssid, R::new(r.x + 46.0 * s, r.y + 6.0 * s, r.w - 60.0 * s, 20.0 * s), 13.5 * s, 500, Align::Left, t.text);
        let busy = m.qbusy.as_deref() == Some(n.ssid.as_str());
        let sub = if busy {
            if n.connected { "Disconnecting…".to_string() } else { "Connecting…".to_string() }
        } else if n.connected {
            if n.secured { "Connected, secured".into() } else { "Connected".into() }
        } else if n.secured {
            format!("Secured{}", if n.saved { " · Saved" } else { "" })
        } else {
            "Open".into()
        };
        cv.text(&sub, R::new(r.x + 46.0 * s, r.y + 25.0 * s, r.w - 60.0 * s, 18.0 * s), 11.5 * s, 400, Align::Left, if n.connected { t.accent } else { t.text2 });
        hits.push((R::new(r.x, r.y, r.w, row - 4.0 * s), Hit::QRow(i)));
        if open {
            let mut yy = r.y + row - 2.0 * s;
            if n.connected {
                let bw = 110.0 * s;
                let b2 = R::new(r.r() - 10.0 * s - bw, yy, bw, 32.0 * s);
                let b1 = R::new(b2.x - 8.0 * s - bw, yy, bw, 32.0 * s);
                button(cv, t, m, b1, "Properties", false, Hit::QBtn(i, 1), s);
                button(cv, t, m, b2, "Disconnect", false, Hit::QBtn(i, 0), s);
                hits.push((b1, Hit::QBtn(i, 1)));
                hits.push((b2, Hit::QBtn(i, 0)));
                yy += 46.0 * s;
            } else {
                if wifi_needs_key(m, n) {
                    let fr = R::new(r.x + 46.0 * s, yy, r.w - 56.0 * s, 32.0 * s);
                    field(cv, t, m, fr, EditField::WifiPass, "Enter the network security key", true, Hit::QField(0), s);
                    hits.push((fr, Hit::QField(0)));
                    yy += 40.0 * s;
                }
                let cr = R::new(r.x + 46.0 * s, yy, r.w - 56.0 * s, 28.0 * s);
                check(cv, t, cr, m.qauto, "Connect automatically", s);
                hits.push((cr, Hit::QCheck));
                yy += 34.0 * s;
                let bw = 110.0 * s;
                let b0 = R::new(r.r() - 10.0 * s - bw, yy, bw, 32.0 * s);
                button(cv, t, m, b0, "Connect", true, Hit::QBtn(i, 2), s);
                hits.push((b0, Hit::QBtn(i, 2)));
                if n.saved {
                    let bf = R::new(b0.x - 8.0 * s - bw, yy, bw, 32.0 * s);
                    button(cv, t, m, bf, "Forget", false, Hit::QBtn(i, 3), s);
                    hits.push((bf, Hit::QBtn(i, 3)));
                }
                yy += 46.0 * s;
            }
            msg_line(cv, t, m, &n.ssid, R::new(r.x + 46.0 * s, yy - 6.0 * s, r.w - 56.0 * s, 24.0 * s), s);
        }
        *y += h;
    }
    hidden_row(cv, t, m, ix, iw, y, hits, s);
    if w.location_blocked {
        let r = R::new(ix, *y + 4.0 * s, iw, 66.0 * s);
        cv.fill_round(r, 10.0 * s, t.accent_soft);
        cv.text_wrap("Windows lists other networks only when Location services are on.", R::new(r.x + 12.0 * s, r.y + 8.0 * s, r.w - 130.0 * s, 50.0 * s), 12.0 * s, 400, t.text, 2);
        let b = R::new(r.r() - 112.0 * s, r.cy() - 16.0 * s, 100.0 * s, 32.0 * s);
        button(cv, t, m, b, "Open settings", true, Hit::QLocation, s);
        hits.push((b, Hit::QLocation));
        *y += 74.0 * s;
    }
}

#[allow(clippy::too_many_arguments)]
fn hidden_row(cv: &Canvas, t: &Theme, m: &Model, ix: f32, iw: f32, y: &mut f32, hits: &mut Vec<(R, Hit)>, s: f32) {
    let row = ROW * s;
    let n = wifi_rows(m).len();
    let open = m.qopen.as_deref() == Some(HIDDEN);
    let h = row + if open { 150.0 * s + msg_h(m, HIDDEN, s) } else { 0.0 };
    let r = R::new(ix, *y, iw, h - 4.0 * s);
    row_plate(cv, t, m, r, Hit::QRow(n), open, s);
    cv.glyph(0xE710, R::new(r.x + 8.0 * s, r.y, 28.0 * s, row - 4.0 * s), 13.0 * s, t.text2);
    cv.text("Hidden network", R::new(r.x + 46.0 * s, r.y, r.w - 60.0 * s, row - 4.0 * s), 13.5 * s, 500, Align::Left, t.text);
    hits.push((R::new(r.x, r.y, r.w, row - 4.0 * s), Hit::QRow(n)));
    if open {
        let mut yy = r.y + row - 2.0 * s;
        let f1 = R::new(r.x + 46.0 * s, yy, r.w - 56.0 * s, 32.0 * s);
        field(cv, t, m, f1, EditField::WifiSsid, "Network name (SSID)", false, Hit::QField(1), s);
        hits.push((f1, Hit::QField(1)));
        yy += 40.0 * s;
        let f2 = R::new(r.x + 46.0 * s, yy, r.w - 56.0 * s, 32.0 * s);
        field(cv, t, m, f2, EditField::WifiPass, "Security key (empty for an open network)", true, Hit::QField(0), s);
        hits.push((f2, Hit::QField(0)));
        yy += 40.0 * s;
        let cr = R::new(r.x + 46.0 * s, yy, r.w - 56.0 * s, 28.0 * s);
        check(cv, t, cr, m.qauto, "Connect automatically", s);
        hits.push((cr, Hit::QCheck));
        yy += 34.0 * s;
        let bw = 110.0 * s;
        let b0 = R::new(r.r() - 10.0 * s - bw, yy - 2.0 * s, bw, 32.0 * s);
        button(cv, t, m, b0, "Connect", true, Hit::QBtn(n, 2), s);
        hits.push((b0, Hit::QBtn(n, 2)));
        msg_line(cv, t, m, HIDDEN, R::new(r.x + 46.0 * s, yy + 34.0 * s, r.w - 56.0 * s, 24.0 * s), s);
    }
    *y += h;
}

#[allow(clippy::too_many_arguments)]
fn draw_bt(cv: &Canvas, t: &Theme, m: &Model, ix: f32, iw: f32, y: &mut f32, hits: &mut Vec<(R, Hit)>, s: f32) {
    let row = ROW * s;
    if m.status.bt_radio != Some(true) {
        cv.glyph(g::BLUETOOTH, R::new(ix, *y + 10.0 * s, iw, 30.0 * s), 20.0 * s, t.text3);
        cv.text("Bluetooth is off", R::new(ix, *y + 42.0 * s, iw, 24.0 * s), 13.0 * s, 500, Align::Center, t.text2);
        *y += 80.0 * s;
        return;
    }
    if m.qdata.bt.is_none() {
        cv.text("Looking for devices…", R::new(ix + 10.0 * s, *y, iw, row), 13.0 * s, 400, Align::Left, t.text2);
        *y += row;
    }
    let rows = bt_rows(m);
    for (i, d) in rows.iter().enumerate() {
        let open = m.qopen.as_deref() == Some(d.id.as_str());
        let h = row + if open { 46.0 * s + msg_h(m, &d.id, s) } else { 0.0 };
        let r = R::new(ix, *y, iw, h - 4.0 * s);
        row_plate(cv, t, m, r, Hit::QRow(i), open, s);
        let gl = match d.kind.as_str() {
            "audio" => 0xE7F6,
            "input" => 0xE765,
            "phone" => 0xE8EA,
            "computer" => 0xE7F8,
            _ => g::BLUETOOTH,
        };
        cv.glyph(gl, R::new(r.x + 8.0 * s, r.y, 28.0 * s, row - 4.0 * s), 15.0 * s, t.text);
        cv.text(&d.name, R::new(r.x + 46.0 * s, r.y + 6.0 * s, r.w - 60.0 * s, 20.0 * s), 13.5 * s, 500, Align::Left, t.text);
        let busy = m.qbusy.as_deref() == Some(d.id.as_str());
        let sub = if busy {
            "Working…".to_string()
        } else if d.connected {
            match d.battery {
                Some(b) => format!("Connected · Battery {b}%"),
                None => "Connected".into(),
            }
        } else if d.paired {
            "Paired".into()
        } else {
            "Ready to pair".into()
        };
        cv.text(&sub, R::new(r.x + 46.0 * s, r.y + 25.0 * s, r.w - 60.0 * s, 18.0 * s), 11.5 * s, 400, Align::Left, if d.connected { t.accent } else { t.text2 });
        hits.push((R::new(r.x, r.y, r.w, row - 4.0 * s), Hit::QRow(i)));
        if open {
            let yy = r.y + row - 2.0 * s;
            let bw = 110.0 * s;
            let mut bx = r.r() - 10.0 * s - bw;
            if d.paired {
                let b = R::new(bx, yy, bw, 32.0 * s);
                if m.armed.as_deref() == Some(format!("btremove:{}", d.id).as_str()) {
                    cv.fill_round(b, 8.0 * s, t.danger);
                    cv.text("Remove?", b, 12.5 * s, 600, Align::Center, C::hex(0xFFF5F5));
                } else {
                    button(cv, t, m, b, "Remove", false, Hit::QBtn(i, 3), s);
                }
                hits.push((b, Hit::QBtn(i, 3)));
                bx -= bw + 8.0 * s;
                if d.kind == "audio" {
                    let b = R::new(bx, yy, bw, 32.0 * s);
                    if d.connected {
                        button(cv, t, m, b, "Disconnect", false, Hit::QBtn(i, 0), s);
                        hits.push((b, Hit::QBtn(i, 0)));
                    } else {
                        button(cv, t, m, b, "Connect", true, Hit::QBtn(i, 2), s);
                        hits.push((b, Hit::QBtn(i, 2)));
                    }
                }
            } else {
                let b = R::new(bx, yy, bw, 32.0 * s);
                button(cv, t, m, b, "Pair", true, Hit::QBtn(i, 4), s);
                hits.push((b, Hit::QBtn(i, 4)));
            }
            msg_line(cv, t, m, &d.id, R::new(r.x + 46.0 * s, yy + 38.0 * s, r.w - 56.0 * s, 24.0 * s), s);
        }
        *y += h;
    }
    // add device: looks for nearby devices
    let n = rows.len();
    let r = R::new(ix, *y, iw, row - 4.0 * s);
    row_plate(cv, t, m, r, Hit::QRow(n), false, s);
    cv.glyph(0xE710, R::new(r.x + 8.0 * s, r.y, 28.0 * s, r.h), 13.0 * s, t.text2);
    cv.text(if m.qdata.bt_scanning { "Looking for nearby devices…" } else { "Add device" }, R::new(r.x + 46.0 * s, r.y, r.w - 60.0 * s, r.h), 13.5 * s, 500, Align::Left, t.text);
    hits.push((r, Hit::QRow(n)));
    *y += row;
}

#[allow(clippy::too_many_arguments)]
fn draw_sound(cv: &Canvas, t: &Theme, m: &mut Model, icons: &mut IconCache, ix: f32, iw: f32, y: &mut f32, hits: &mut Vec<(R, Hit)>, sliders: &mut Vec<R>, s: f32) {
    let d = m.qdata.clone();
    let head = |y: f32, text: &str| cv.text(text, R::new(ix + 4.0 * s, y, iw, 26.0 * s), 12.0 * s, 600, Align::Left, t.text2);
    let dev_row = |hits: &mut Vec<(R, Hit)>, y: f32, i: usize, name: &str, def: bool, gl: u32| {
        let r = R::new(ix, y, iw, 38.0 * s);
        row_plate(cv, t, m, r, Hit::QRow(i), def, s);
        cv.glyph(gl, R::new(r.x + 8.0 * s, r.y, 24.0 * s, r.h), 13.0 * s, t.text);
        cv.text(name, R::new(r.x + 40.0 * s, r.y, r.w - 76.0 * s, r.h), 13.0 * s, if def { 600 } else { 400 }, Align::Left, t.text);
        if def {
            cv.glyph(0xE73E, R::new(r.r() - 30.0 * s, r.y, 20.0 * s, r.h), 11.0 * s, t.accent);
        }
        hits.push((r, Hit::QRow(i)));
    };
    head(*y, "Output");
    *y += 30.0 * s;
    if d.outputs.is_empty() {
        cv.text("No output device", R::new(ix + 10.0 * s, *y, iw, 40.0 * s), 12.5 * s, 400, Align::Left, t.text3);
        *y += 40.0 * s;
    }
    for (i, o) in d.outputs.iter().enumerate() {
        dev_row(hits, *y, i, &o.name, o.default, 0xE7F5);
        *y += 40.0 * s;
    }
    // the master volume
    let slider = |hits: &mut Vec<(R, Hit)>, sliders: &mut Vec<R>, y: f32, x0: f32, w: f32, v: u32, idx: usize| {
        let tr = R::new(x0, y + 14.0 * s, w, 4.0 * s);
        cv.fill_round(tr, 2.0 * s, t.track);
        let fx = tr.w * (v.min(100) as f32 / 100.0);
        cv.fill_round(R::new(tr.x, tr.y, fx, tr.h), 2.0 * s, t.accent);
        cv.circle(tr.x + fx, tr.cy(), 8.0 * s, if t.dark { C::hex(0x2A323C) } else { C::hex(0xF3F6F9) }, true, 0.0);
        cv.circle(tr.x + fx, tr.cy(), 8.0 * s, t.tile_border, false, 1.0);
        cv.circle(tr.x + fx, tr.cy(), 4.0 * s, t.accent, true, 0.0);
        hits.push((R::new(tr.x - 8.0 * s, y, tr.w + 16.0 * s, 32.0 * s), Hit::QSlider(idx)));
        sliders.push(tr);
    };
    cv.glyph(if m.status.muted { g::MUTE } else { g::VOL[3] }, R::new(ix + 6.0 * s, *y, 24.0 * s, 32.0 * s), 14.0 * s, t.text);
    slider(hits, sliders, *y, ix + 40.0 * s, iw - 84.0 * s, m.status.volume, 0);
    cv.text(&m.status.volume.to_string(), R::new(ix + iw - 40.0 * s, *y, 36.0 * s, 32.0 * s), 12.5 * s, 500, Align::Right, t.text2);
    *y += 44.0 * s;
    head(*y, "Input");
    *y += 30.0 * s;
    if d.inputs.is_empty() {
        cv.text("No microphone", R::new(ix + 10.0 * s, *y, iw, 40.0 * s), 12.5 * s, 400, Align::Left, t.text3);
        *y += 40.0 * s;
    }
    for (i, o) in d.inputs.iter().take(6).enumerate() {
        dev_row(hits, *y, 1000 + i, &o.name, o.default, 0xE720);
        *y += 40.0 * s;
    }
    head(*y, "Volume mixer");
    *y += 30.0 * s;
    if d.sessions.is_empty() {
        cv.text("No app is playing sound", R::new(ix + 10.0 * s, *y, iw, 46.0 * s), 12.5 * s, 400, Align::Left, t.text3);
        *y += 46.0 * s;
    }
    for (k, ss) in d.sessions.iter().take(8).enumerate() {
        let ir = R::new(ix + 6.0 * s, *y + 6.0 * s, 20.0 * s, 20.0 * s);
        let key = if ss.exe.is_empty() { String::new() } else { format!("exe:{}", ss.exe) };
        match (!key.is_empty()).then(|| icons.get(cv, m, &key, (20.0 * s) as u32)).flatten() {
            Some(b) => cv.bitmap(&b, ir, 1.0),
            None => cv.glyph(g::VOL[2], ir, 12.0 * s, t.text2),
        }
        cv.text(&ss.name, R::new(ix + 34.0 * s, *y, iw - 80.0 * s, 16.0 * s), 11.5 * s, 500, Align::Left, t.text2);
        slider(hits, sliders, *y + 6.0 * s, ix + 34.0 * s, iw - 120.0 * s, ss.volume, k + 1);
        let mb = R::new(ix + iw - 76.0 * s, *y + 10.0 * s, 30.0 * s, 28.0 * s);
        if m.hover == Some(Hit::QMixMute(k)) {
            cv.fill_round(mb, 6.0 * s, t.hover);
        }
        cv.glyph(if ss.muted { g::MUTE } else { g::VOL[2] }, mb, 12.0 * s, if ss.muted { t.danger } else { t.text });
        hits.push((mb, Hit::QMixMute(k)));
        cv.text(&ss.volume.to_string(), R::new(ix + iw - 40.0 * s, *y + 6.0 * s, 36.0 * s, 32.0 * s), 12.0 * s, 500, Align::Right, t.text2);
        *y += 46.0 * s;
    }
}
