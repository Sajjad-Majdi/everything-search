//! Rust Taskbar's own settings page (Sajjad, 2026-11-28: «نمیتونستی بهتر طراحی کنی؟ ... اسلایدر ... آیکون‌های
//! مرتبط ... بدون خوندن بتونه بفهمه چی چیه»). The on/off card on top, then cards in two columns: Appearance and
//! Live meter on the left, Layout and AI wallpapers on the right. Every row has its own icon; the colour strength
//! and the transparency are sliders; the theme is three small pictures of the bar. On a narrow screen the cards
//! stack in one column, and a page taller than the screen scrolls.
use crate::gfx::*;
use crate::model::*;
use crate::theme::Theme;
use crate::ui::{ACCENTS, Hit, glass, g};

const ROW: f32 = 52.0;
const CARD_HEAD: f32 = 42.0;
const THEME_ROW: f32 = 104.0;

/// One row of a card.
enum Row {
    Theme,
    Accent,
    /// slider index, glyph, label, value 0..100, the text for 0
    Slider(usize, u32, &'static str, u8, &'static str),
    /// option, glyph, label, items (glyph, text), current
    Seg(u8, u32, &'static str, Vec<(u32, &'static str)>, usize),
    /// option, glyph, label, on
    Switch(u8, u32, &'static str, bool),
    /// text field: 0 key, 1 relay
    Field(u8, u32, &'static str),
}

impl Row {
    fn h(&self) -> f32 {
        if matches!(self, Row::Theme) { THEME_ROW } else { ROW }
    }
}

struct Card {
    glyph: u32,
    title: &'static str,
    rows: Vec<Row>,
}

impl Card {
    fn h(&self, s: f32) -> f32 {
        (CARD_HEAD + self.rows.iter().map(|r| r.h()).sum::<f32>() + 6.0) * s
    }
}

fn cards(m: &Model) -> (Vec<Card>, Vec<Card>) {
    let _theme_i = match m.cfg.theme {
        ThemeMode::Auto => 0,
        ThemeMode::Dark => 1,
        ThemeMode::Light => 2,
    };
    let look = Card {
        glyph: 0xE771,
        title: "Appearance",
        rows: vec![
            Row::Theme,
            Row::Accent,
            Row::Slider(0, 0xE7E6, "Colour strength", m.cfg.strength, "Grey"),
            Row::Slider(1, 0xE81E, "Transparency", m.cfg.transp, "Solid"),
        ],
    };
    let meter = Card {
        glyph: 0xE9D9,
        title: "Live meter",
        rows: vec![
            Row::Switch(2, 0xE8CE, "Internet speed", m.cfg.meter),
            Row::Switch(20, 0xE950, "Processor (CPU)", m.cfg.meter_cpu),
            Row::Switch(21, 0xE964, "Memory (RAM)", m.cfg.meter_ram),
            Row::Switch(3, 0xE7F4, "Graphics card (GPU)", m.cfg.meter_gpu),
        ],
    };
    let layout = Card {
        glyph: 0xE8A1,
        title: "Layout",
        rows: vec![
            Row::Seg(12, 0xE7C4, "Left island", vec![(0xE8A9, "Spaces"), (0xE7C4, "Desktops"), (0xE711, "None")], m.cfg.left.min(2) as usize),
            Row::Seg(5, 0xE701, "Status area", vec![(0xE74B, "Bottom"), (0xE74A, "Top")], if m.cfg.status_top { 1 } else { 0 }),
            Row::Switch(13, 0xE76B, "Hide status area until pointed at", m.cfg.status_fold),
            Row::Switch(14, 0xE8A3, "Magnify apps under the pointer", m.cfg.magnify),
            Row::Seg(4, g::SEARCH, "Search page", vec![(0xE740, "Centre"), (0xE74B, "Bottom")], if m.cfg.launcher_center { 0 } else { 1 }),
        ],
    };
    let mut ai_rows = vec![Row::Switch(7, 0xEB9F, "Make wallpapers with AI", m.ai_on)];
    if m.ai_on {
        ai_rows.push(Row::Seg(9, 0xE945, "Picture maker", vec![(0xE734, "Free"), (0xE8D7, "Own key")], if m.ai_gemini { 1 } else { 0 }));
        if m.ai_gemini {
            ai_rows.push(Row::Field(0, 0xE8D7, "Gemini key"));
            ai_rows.push(Row::Field(1, g::GLOBE, "Relay (optional)"));
        }
    }
    let ai = Card { glyph: 0xEB9F, title: "AI wallpapers", rows: ai_rows };
    (vec![look, meter], vec![layout, ai])
}

/// The page; also the two slider tracks (colour strength, transparency) for dragging.
pub fn draw_settings(cv: &Canvas, t: &Theme, m: &mut Model, w: f32, h: f32, s: f32, hover: Option<Hit>) -> (R, Vec<(R, Hit)>, Vec<R>) {
    let pad = 20.0 * s;
    let gap = 14.0 * s;
    let two = w >= 940.0 * s;
    let col_w = 412.0 * s;
    let pw = if two { pad * 2.0 + col_w * 2.0 + gap } else { pad * 2.0 + col_w };
    let head_h = 72.0 * s;
    let (left, right) = cards(m);
    let col_h = |cs: &[Card]| cs.iter().map(|c| c.h(s)).sum::<f32>() + gap * (cs.len().saturating_sub(1)) as f32;
    let body_full = if two { col_h(&left).max(col_h(&right)) } else { col_h(&left) + gap + col_h(&right) };
    let ph_full = pad + head_h + gap + body_full + pad;
    let ph = ph_full.min(h - 16.0 * s).round();
    let panel = R::new(((w - pw) / 2.0).round(), ((h - ph) / 2.0 - 30.0 * s).max(8.0 * s).round(), pw.round(), ph);
    glass(cv, t, panel, 24.0 * s, s, None, true, m.cfg.blur);
    let max_scroll = (ph_full - ph).max(0.0);
    m.set_scroll = m.set_scroll.clamp(0.0, max_scroll);
    let m = &*m;
    let mut hits: Vec<(R, Hit)> = vec![];
    let mut sliders = vec![R::default(); 2];
    let hov = |hh: Hit| hover == Some(hh);
    let ix = panel.x + pad;

    // the on/off card: what Rust Taskbar is doing now, and its switch
    {
        let on = !m.standalone;
        let card = R::new(ix, panel.y + pad, pw - 2.0 * pad, head_h);
        cv.fill_round(card, 16.0 * s, if hov(Hit::SetOpt(8, 0)) { t.hover.mix(t.tile, 0.5) } else { t.tile });
        cv.stroke_round(card, 16.0 * s, t.tile_border, 1.0);
        let badge = R::new(card.x + 14.0 * s, card.cy() - 21.0 * s, 42.0 * s, 42.0 * s);
        cv.fill_round(badge, 12.0 * s, if on { t.accent } else { t.track });
        cv.glyph(g::POWER, badge, 18.0 * s, if on { t.on_accent } else { t.text2 });
        let tx = badge.r() + 14.0 * s;
        cv.text("Rust Taskbar", R::new(tx, card.y + 13.0 * s, card.w - 200.0 * s, 24.0 * s), 16.0 * s, 600, Align::Left, t.text);
        let sub = if on { "On: replaces the Windows taskbar and starts with Windows" } else { "Off: the Windows taskbar is in use, also after a restart" };
        cv.text(sub, R::new(tx, card.y + 38.0 * s, card.w - 200.0 * s, 20.0 * s), 12.5 * s, 400, Align::Left, t.text2);
        switch(cv, t, R::new(card.r() - 16.0 * s - 50.0 * s, card.cy() - 13.0 * s, 50.0 * s, 26.0 * s), on, s);
        hits.push((card, Hit::SetOpt(8, 0)));
    }

    // the cards (they scroll under the on/off card when the page is taller than the screen)
    let body = R::new(panel.x, panel.y + pad + head_h + gap * 0.5, pw, panel.b() - pad * 0.5 - (panel.y + pad + head_h + gap * 0.5));
    cv.clip(body);
    let top = panel.y + pad + head_h + gap - m.set_scroll;
    let columns: Vec<(f32, Vec<&Card>)> = if two {
        vec![(ix, left.iter().collect()), (ix + col_w + gap, right.iter().collect())]
    } else {
        vec![(ix, left.iter().chain(right.iter()).collect())]
    };
    for (cx, cs) in columns {
        let mut y = top;
        for c in cs {
            let ch = c.h(s);
            let cr = R::new(cx, y, col_w, ch);
            cv.fill_round(cr, 16.0 * s, t.tile);
            cv.stroke_round(cr, 16.0 * s, t.tile_border, 1.0);
            cv.glyph(c.glyph, R::new(cr.x + 14.0 * s, cr.y + 10.0 * s, 22.0 * s, 22.0 * s), 13.0 * s, t.accent);
            cv.text(c.title, R::new(cr.x + 42.0 * s, cr.y + 10.0 * s, 260.0 * s, 22.0 * s), 13.5 * s, 600, Align::Left, t.text);
            let mut ry = cr.y + CARD_HEAD * s;
            for (k, row) in c.rows.iter().enumerate() {
                let rr = R::new(cr.x + 12.0 * s, ry, col_w - 24.0 * s, row.h() * s);
                if k > 0 {
                    cv.line(rr.x + 42.0 * s, ry, rr.r(), ry, t.line, 1.0);
                }
                draw_row(cv, t, m, row, rr, s, hover, &mut hits, &mut sliders);
                ry += row.h() * s;
            }
            y += ch + gap;
        }
    }
    cv.unclip();
    // what scrolled out of sight cannot be clicked; only the visible part of a row can (the on/off card is above
    // the scrolling part and always stays)
    hits.retain_mut(|(r, hh)| {
        if *hh == Hit::SetOpt(8, 0) {
            return true;
        }
        if r.cy() < body.y || r.cy() > body.b() {
            return false;
        }
        let (y0, y1) = (r.y.max(body.y), r.b().min(body.b()));
        *r = R::new(r.x, y0, r.w, y1 - y0);
        true
    });
    for sl in sliders.iter_mut() {
        if sl.cy() < body.y || sl.cy() > body.b() {
            *sl = R::default();
        }
    }
    if max_scroll > 0.5 {
        let vis = body.h / (body.h + max_scroll);
        let th = (body.h * vis).max(30.0 * s);
        let ty = body.y + (body.h - th) * (m.set_scroll / max_scroll);
        cv.fill_round(R::new(panel.r() - 8.0 * s, ty, 3.0 * s, th), 1.5 * s, t.text3.a(0.5));
    }
    (panel, hits, sliders)
}

fn switch(cv: &Canvas, t: &Theme, r: R, on: bool, s: f32) {
    cv.fill_round(r, r.h / 2.0, if on { t.accent } else { t.track });
    let kx = if on { r.r() - r.h / 2.0 } else { r.x + r.h / 2.0 };
    cv.circle(kx, r.cy(), r.h / 2.0 - 4.0 * s, if on { t.on_accent } else { t.text }, true, 0.0);
}

/// The row's icon chip and label; the label's right end.
fn label(cv: &Canvas, t: &Theme, rr: R, glyph: u32, text: &str, s: f32) -> f32 {
    let chip = R::new(rr.x, rr.cy() - 15.0 * s, 30.0 * s, 30.0 * s);
    cv.fill_round(chip, 9.0 * s, t.accent.a(if t.dark { 0.18 } else { 0.12 }));
    cv.glyph(glyph, chip, 14.0 * s, t.accent);
    let lx = chip.r() + 12.0 * s;
    cv.text(text, R::new(lx, rr.y, rr.r() - lx, rr.h), 13.5 * s, 500, Align::Left, t.text);
    lx + cv.measure(text, 13.5 * s, 500)
}

#[allow(clippy::too_many_arguments)]
fn draw_row(cv: &Canvas, t: &Theme, m: &Model, row: &Row, rr: R, s: f32, hover: Option<Hit>, hits: &mut Vec<(R, Hit)>, sliders: &mut [R]) {
    let hov = |hh: Hit| hover == Some(hh);
    match row {
        Row::Theme => {
            // three small pictures of the bar: Windows (half light, half dark), Dark, Light
            let cur = match m.cfg.theme {
                ThemeMode::Auto => 0,
                ThemeMode::Dark => 1,
                ThemeMode::Light => 2,
            };
            label(cv, t, R::new(rr.x, rr.y, 120.0 * s, 52.0 * s), 0xE706, "Theme", s);
            let (tw, th) = (84.0 * s, 58.0 * s);
            let mut x = rr.r() - 3.0 * tw - 2.0 * 10.0 * s;
            for (k, name) in ["Windows", "Dark", "Light"].iter().enumerate() {
                let tile = R::new(x, rr.y + 12.0 * s, tw, th);
                let hh = Hit::SetOpt(0, k as u8);
                theme_tile(cv, t, tile, k, s, m.accent());
                cv.stroke_round(tile, 12.0 * s, if k == cur { t.accent } else if hov(hh) { t.text3 } else { t.tile_border }, if k == cur { 2.0 * s } else { 1.0 });
                cv.text(name, R::new(tile.x, tile.b() + 4.0 * s, tw, 20.0 * s), 12.0 * s, if k == cur { 600 } else { 500 }, Align::Center, if k == cur { t.accent } else { t.text2 });
                hits.push((R::new(tile.x, tile.y, tw, th + 24.0 * s), hh));
                x += tw + 10.0 * s;
            }
        }
        Row::Accent => {
            label(cv, t, rr, 0xE790, "Accent colour", s);
            let d = 24.0 * s;
            let mut x = rr.r() - (ACCENTS.len() + 1) as f32 * (d + 9.0 * s) + 9.0 * s;
            let win = m.status.accent.unwrap_or(0x4CC2FF);
            for (k, col) in std::iter::once(win).chain(ACCENTS.iter().copied()).enumerate() {
                let r = R::new(x, rr.cy() - d / 2.0, d, d);
                let cur = if k == 0 { m.cfg.accent.is_none() } else { m.cfg.accent == Some(col) };
                cv.circle(r.cx(), r.cy(), d / 2.0, C::hex(col), true, 0.0);
                if k == 0 {
                    // Windows' own accent: a small Windows mark on it
                    cv.glyph(0xE770, r, 10.0 * s, C::hex(0xFFFFFF).a(0.9));
                }
                if cur {
                    cv.circle(r.cx(), r.cy(), d / 2.0 + 3.5 * s, t.text, false, 2.0 * s);
                } else if hov(Hit::SetOpt(1, k as u8)) {
                    cv.circle(r.cx(), r.cy(), d / 2.0 + 3.5 * s, t.text3, false, 1.0 * s);
                }
                hits.push((r.inset(-3.0 * s, -3.0 * s), Hit::SetOpt(1, k as u8)));
                x += d + 9.0 * s;
            }
        }
        Row::Slider(i, glyph, text, v, zero) => {
            label(cv, t, rr, *glyph, text, s);
            let tw = 170.0 * s;
            let track = R::new(rr.r() - tw - 6.0 * s, rr.cy() - 2.0 * s, tw, 4.0 * s);
            let k = *v as f32 / 100.0;
            cv.fill_round(track, 2.0 * s, t.track);
            cv.fill_round(R::new(track.x, track.y, track.w * k, track.h), 2.0 * s, t.accent);
            let kx = track.x + track.w * k;
            let dragging = hov(Hit::QSlider(*i));
            cv.circle(kx, track.cy(), if dragging { 9.0 } else { 8.0 } * s, t.accent, true, 0.0);
            cv.circle(kx, track.cy(), 4.0 * s, t.on_accent, true, 0.0);
            let val = if *v == 0 { zero.to_string() } else { format!("{v}%") };
            cv.text(&val, R::new(track.x - 60.0 * s, rr.y, 50.0 * s, rr.h), 12.5 * s, 500, Align::Right, t.text2);
            // the whole track area takes the press, a little taller than the line
            let hit = R::new(track.x - 10.0 * s, rr.y + 8.0 * s, track.w + 20.0 * s, rr.h - 16.0 * s);
            hits.push((hit, Hit::QSlider(*i)));
            sliders[*i] = track;
        }
        Row::Seg(opt, glyph, text, items, cur) => {
            label(cv, t, rr, *glyph, text, s);
            let sw = if items.len() > 2 { 86.0 * s } else { 100.0 * s };
            let total = sw * items.len() as f32;
            let r0 = R::new(rr.r() - total, rr.y + 9.0 * s, total, rr.h - 18.0 * s);
            cv.fill_round(r0, 10.0 * s, t.field);
            cv.stroke_round(r0, 10.0 * s, t.tile_border, 1.0);
            for (k, (gl, it)) in items.iter().enumerate() {
                let r = R::new(r0.x + k as f32 * sw, r0.y, sw, r0.h).inset(2.0 * s, 2.0 * s);
                let hh = Hit::SetOpt(*opt, k as u8);
                let on = k == *cur;
                if on {
                    cv.fill_round(r, 8.0 * s, t.accent);
                } else if hov(hh) {
                    cv.fill_round(r, 8.0 * s, t.hover);
                }
                let fg = if on { t.on_accent } else { t.text };
                let tw = cv.measure(it, 12.0 * s, 500);
                let gx = r.cx() - (tw + 18.0 * s) / 2.0;
                cv.glyph(*gl, R::new(gx, r.y, 13.0 * s, r.h), 11.0 * s, fg);
                cv.text(it, R::new(gx + 18.0 * s, r.y, tw + 4.0 * s, r.h), 12.0 * s, 500, Align::Left, fg);
                hits.push((r, hh));
            }
        }
        Row::Switch(opt, glyph, text, on) => {
            label(cv, t, rr, *glyph, text, s);
            let hh = Hit::SetOpt(*opt, 0);
            if hov(hh) {
                cv.fill_round(rr.inset(-6.0 * s, 3.0 * s), 10.0 * s, t.hover.a(t.hover.3 * 0.6));
            }
            switch(cv, t, R::new(rr.r() - 48.0 * s, rr.cy() - 12.0 * s, 48.0 * s, 24.0 * s), *on, s);
            hits.push((rr, hh));
        }
        Row::Field(k, glyph, text) => {
            label(cv, t, rr, *glyph, text, s);
            let fw = 210.0 * s;
            let r = R::new(rr.r() - fw, rr.y + 10.0 * s, fw, rr.h - 20.0 * s);
            let editing = matches!((&m.edit, k), (Some((EditField::Key, _)), 0) | (Some((EditField::Relay, _)), 1));
            cv.fill_round(r, 10.0 * s, t.field);
            cv.stroke_round(r, 10.0 * s, if editing { t.accent.a(0.7) } else { t.field_border }, 1.0);
            let (relay, _) = rtbcore::aiwall::relay_saved();
            let shown = if *k == 0 { if m.ai_key { "Saved ••••••••".to_string() } else { String::new() } } else { relay.clone() };
            let clear = if *k == 0 { m.ai_key } else { !relay.is_empty() };
            let placeholder = if *k == 0 { "Paste your key" } else { "https://…" };
            let txt = match (&m.edit, k) {
                (Some((EditField::Key, b)), 0) => "•".repeat(b.chars().count().min(40)),
                (Some((EditField::Relay, b)), 1) => b.clone(),
                _ => shown,
            };
            let tr = R::new(r.x + 10.0 * s, r.y, r.w - if clear { 40.0 * s } else { 20.0 * s }, r.h);
            if txt.is_empty() {
                cv.text(placeholder, tr, 12.5 * s, 400, Align::Left, t.text3);
            } else {
                cv.text(&txt, tr, 12.5 * s, 400, Align::Left, t.text);
            }
            if editing && m.caret {
                let cx = (tr.x + cv.measure(&txt, 12.5 * s, 400).min(tr.w) + 1.0).round();
                cv.fill(R::new(cx, (r.cy() - 8.0 * s).round(), 1.0, (16.0 * s).round()), t.accent);
            }
            hits.push((r, Hit::SetField(*k)));
            if clear {
                let c = R::new(r.r() - 28.0 * s, r.cy() - 11.0 * s, 22.0 * s, 22.0 * s);
                if hov(Hit::SetClear(*k)) {
                    cv.fill_round(c, 11.0 * s, t.hover);
                }
                cv.glyph(g::CLOSE, c, 9.0 * s, t.text2);
                hits.insert(0, (c, Hit::SetClear(*k)));
            }
        }
    }
}

/// A small picture of the bar in one theme: a soft backdrop of the accent, and a bar pill with three app dots.
fn theme_tile(cv: &Canvas, t: &Theme, r: R, k: usize, s: f32, accent: u32) {
    let acc = C::hex(accent);
    let (light, dark) = (C::hex(0xEEF2F6), C::hex(0x1E2530));
    let bg_l = C::hex(0xDDE6F0).mix(acc, 0.18);
    let bg_d = C::hex(0x2A3442).mix(acc, 0.18);
    let fill = |rr: R, c: C| cv.fill_round(rr, 12.0 * s, c);
    let pill = R::new(r.x + 10.0 * s, r.b() - 20.0 * s, r.w - 20.0 * s, 12.0 * s);
    let draw = |bg: C, bar: C, dot: C| {
        fill(r, bg);
        cv.fill_round(pill, 6.0 * s, bar);
        for i in 0..3 {
            cv.circle(pill.cx() + (i as f32 - 1.0) * 9.0 * s, pill.cy(), 2.4 * s, if i == 1 { acc } else { dot }, true, 0.0);
        }
    };
    match k {
        1 => draw(bg_d, dark, C::hex(0x8C98A8)),
        2 => draw(bg_l, light, C::hex(0x6C7885)),
        _ => {
            // Windows: light on the left half, dark on the right half
            draw(bg_l, light, C::hex(0x6C7885));
            cv.clip(R::new(r.cx(), r.y, r.w / 2.0, r.h));
            draw(bg_d, dark, C::hex(0x8C98A8));
            cv.unclip();
        }
    }
    let _ = t;
}
