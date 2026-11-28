//! Rust Taskbar's own settings page (Sajjad, 2026-11-28: «نمیتونستی بهتر طراحی کنی؟ ... اسلایدر ... آیکون‌های
//! مرتبط ... بدون خوندن بتونه بفهمه چی چیه»). The on/off card on top, then cards in two columns: Appearance and
//! Live meter on the left, Layout and AI wallpapers on the right. Every row has its own icon; the colour strength
//! and the transparency are sliders; the theme is three small pictures of the bar. On a narrow screen the cards
//! stack in one column, and a page taller than the screen scrolls.
use crate::gfx::*;
use crate::model::*;
use crate::theme::Theme;
use crate::ui::{ACCENTS, Hit, glass, g, switch_fx};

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
    // the islands have their own card (`draw_islands`); the search page's place stays here
    let layout = Card {
        glyph: 0xE8A1,
        title: "Layout",
        rows: vec![Row::Seg(4, g::SEARCH, "Search page", vec![(0xE740, "Centre"), (0xE74B, "Bottom")], if m.cfg.launcher_center { 0 } else { 1 })],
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
    (vec![look, ai], vec![meter, layout])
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
    // the Islands card: across both columns, or the first card of the one column
    let isl_w = if two { pw - 2.0 * pad } else { col_w };
    let isl_h = islands_h(isl_w, s);
    let body_full = isl_h + gap + if two { col_h(&left).max(col_h(&right)) } else { col_h(&left) + gap + col_h(&right) };
    let ph_full = pad + head_h + gap + body_full + pad;
    let ph = ph_full.min(h - 16.0 * s).round();
    let panel = R::new(((w - pw) / 2.0).round(), ((h - ph) / 2.0 - 30.0 * s).max(8.0 * s).round(), pw.round(), ph);
    glass(cv, t, panel, 24.0 * s, s, None, true, m.cfg.blur);
    let max_scroll = (ph_full - ph).max(0.0);
    m.set_scroll = m.set_scroll.clamp(0.0, max_scroll);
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
        let hot = hov(Hit::SetOpt(8, 0));
        switch_fx(cv, t, m, "set:onoff", R::new(card.r() - 16.0 * s - 50.0 * s, card.cy() - 13.0 * s, 50.0 * s, 26.0 * s), on, hot, s);
        hits.push((card, Hit::SetOpt(8, 0)));
    }

    // the cards (they scroll under the on/off card when the page is taller than the screen)
    let body = R::new(panel.x, panel.y + pad + head_h + gap * 0.5, pw, panel.b() - pad * 0.5 - (panel.y + pad + head_h + gap * 0.5));
    cv.clip(body);
    let top = panel.y + pad + head_h + gap - m.set_scroll;
    draw_islands(cv, t, m, R::new(ix, top, isl_w, isl_h), s, hover, &mut hits);
    let top = top + isl_h + gap;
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
fn draw_row(cv: &Canvas, t: &Theme, m: &mut Model, row: &Row, rr: R, s: f32, hover: Option<Hit>, hits: &mut Vec<(R, Hit)>, sliders: &mut [R]) {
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
            switch_fx(cv, t, m, &format!("set:{opt}"), R::new(rr.r() - 48.0 * s, rr.cy() - 12.0 * s, 48.0 * s, 24.0 * s), *on, hov(hh), s);
            hits.push((rr, hh));
        }
        Row::Field(k, glyph, text) => {
            label(cv, t, rr, *glyph, text, s);
            let fw = 210.0 * s;
            let r = R::new(rr.r() - fw, rr.y + 10.0 * s, fw, rr.h - 20.0 * s);
            let which = if *k == 0 { EditField::Key } else { EditField::Relay };
            let editing = matches!(&m.edit, Some((f, _)) if *f == which);
            let fk = m.fx.get(&format!("sf:{k}"), if editing { 1.0 } else { 0.0 }, 0.15);
            cv.fill_round(r, 10.0 * s, t.field);
            cv.stroke_round(r, 10.0 * s, t.field_border.mix(t.accent.a(0.7), fk), 1.0);
            let (relay, _) = rtbcore::aiwall::relay_saved();
            let shown = if *k == 0 { if m.ai_key { "Saved \u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}".to_string() } else { String::new() } } else { relay.clone() };
            let clear = if *k == 0 { m.ai_key } else { !relay.is_empty() };
            let placeholder = if *k == 0 { "Paste your key" } else { "https://\u{2026}" };
            let tr = R::new(r.x + 10.0 * s, r.y, r.w - if clear { 40.0 * s } else { 20.0 * s }, r.h);
            crate::ui::edit_text(cv, t, m, which, tr, 12.5 * s, &shown, placeholder, s);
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

// ---------------------------------------------------------------------------------------------------------------
// the Islands card (Sajjad 2026-11-28): everything about showing and hiding the three islands in one place. On
// top a picture of the screen with the three islands as they are set (an island set to hide is a dotted place
// and a handle at its edge; it slides there when the choice changes). Under each island its own choices, as
// picture tiles like the theme's: what it holds or where it is, then Shown or Auto-hide. The card's head holds
// the switch for all of them: away while an app is maximized.

/// the screen picture's height, a choice picture's height, the name under it, an island's head
const PV_H: f32 = 76.0;
const PIC_H: f32 = 40.0;
const LBL_H: f32 = 20.0;
const BLK_HEAD: f32 = 26.0;
const BLK_GAP: f32 = 14.0;
const MAX_LABEL: &str = "Hide all when an app is maximized";

fn stacked(w: f32, s: f32) -> bool {
    w < 700.0 * s
}

fn block_h(s: f32) -> f32 {
    (BLK_HEAD + PIC_H + LBL_H + 10.0 + PIC_H + LBL_H) * s
}

fn islands_h(w: f32, s: f32) -> f32 {
    let blocks = if stacked(w, s) { 3.0 * block_h(s) + 2.0 * BLK_GAP * s + ROW * s } else { block_h(s) };
    CARD_HEAD * s + PV_H * s + 14.0 * s + blocks + 12.0 * s
}

/// The island a settings item belongs to (its picture on the screen is marked while the pointer is there).
fn hover_island(h: Option<Hit>) -> Option<usize> {
    match h? {
        Hit::SetOpt(30, 2) => None,
        Hit::SetOpt(o @ 30..=32, _) => Some((o - 30) as usize),
        Hit::SetOpt(12, _) => Some(LEFT),
        Hit::SetOpt(14, _) => Some(APPS),
        Hit::SetOpt(5, _) => Some(STATUS),
        _ => None,
    }
}

/// The colours of the little pictures: the screen (top, bottom), an island on it, its edge, its marks.
struct Pic {
    top: C,
    bottom: C,
    isl: C,
    rim: C,
    mark: C,
    acc: C,
}

fn pic_colours(t: &Theme) -> Pic {
    let acc = t.accent;
    if t.dark {
        Pic { top: C::hex(0x2E3A4B).mix(acc, 0.22), bottom: C::hex(0x1B2330).mix(acc, 0.12), isl: C::hex(0x46536A), rim: C::hex(0xFFFFFF).a(0.12), mark: C::hex(0xA9B4C2), acc }
    } else {
        Pic { top: C::hex(0xE4EBF3).mix(acc, 0.18), bottom: C::hex(0xCCD8E5).mix(acc, 0.16), isl: C::hex(0xF4F7FA), rim: C::hex(0x0F1A2A).a(0.10), mark: C::hex(0x6C7885), acc }
    }
}

/// A small island on a picture: the left one (spaces as names, desktops as numbers), the apps island (Start and
/// apps), or the status island (icons and the clock).
fn mini_island(cv: &Canvas, p: &Pic, r: R, k: usize, left: u8, s: f32) {
    cv.fill_round(r, r.h / 2.0, p.isl);
    cv.stroke_round(r, r.h / 2.0, p.rim, 1.0);
    let u = r.h / 24.0;
    match k {
        LEFT if left == 1 => {
            // numbers, the first one current
            let cw = 15.0 * u;
            let x0 = r.x + 6.0 * u;
            for i in 0..3 {
                let c = R::new(x0 + i as f32 * (cw + 2.0 * u), r.y + 4.0 * u, cw, r.h - 8.0 * u);
                if i == 0 {
                    cv.fill_round(c, 4.0 * u, p.acc.a(0.28));
                }
                cv.text(&(i + 1).to_string(), c, (10.0 * u).max(7.0 * s), 600, Align::Center, if i == 0 { p.mark.mix(p.acc, 0.6) } else { p.mark });
            }
        }
        LEFT => {
            // names: the current one on a plate
            let mut x = r.x + 6.0 * u;
            for (i, w) in [22.0f32, 16.0].iter().enumerate() {
                let c = R::new(x, r.y + 4.0 * u, (w + 8.0) * u, r.h - 8.0 * u);
                if i == 0 {
                    cv.fill_round(c, 4.0 * u, p.acc.a(0.28));
                }
                cv.fill_round(R::new(c.x + 4.0 * u, c.cy() - 1.5 * u, w * u, 3.0 * u), 1.5 * u, if i == 0 { p.mark.mix(p.acc, 0.6) } else { p.mark.a(0.8) });
                x = c.r() + 2.0 * u;
            }
        }
        APPS => {
            // Start (four squares), then apps
            let q = 4.0 * u;
            let (sx, sy) = (r.x + 8.0 * u, r.cy() - q - 0.6 * u);
            for i in 0..4 {
                let (dx, dy) = ((i % 2) as f32, (i / 2) as f32);
                cv.fill_round(R::new(sx + dx * (q + 1.2 * u), sy + dy * (q + 1.2 * u), q, q), 1.0 * u, p.acc.a([1.0, 0.75, 0.75, 0.55][i]));
            }
            let n = ((r.w - 26.0 * u) / (13.0 * u)).floor().clamp(1.0, 9.0) as usize;
            for i in 0..n {
                let cx = r.x + 26.0 * u + i as f32 * 13.0 * u;
                cv.fill_round(R::new(cx - 4.0 * u, r.cy() - 4.0 * u, 8.0 * u, 8.0 * u), 2.5 * u, if i == 1 { p.acc.a(0.85) } else { p.mark.a(0.75) });
            }
        }
        _ => {
            // three status icons, then the clock's two lines
            for i in 0..3 {
                cv.circle(r.x + 9.0 * u + i as f32 * 8.0 * u, r.cy(), 2.2 * u, p.mark, true, 0.0);
            }
            let cx = r.r() - 9.0 * u;
            cv.fill_round(R::new(cx - 16.0 * u, r.cy() - 4.5 * u, 16.0 * u, 3.0 * u), 1.5 * u, p.mark);
            cv.fill_round(R::new(cx - 12.0 * u, r.cy() + 1.5 * u, 12.0 * u, 2.5 * u), 1.25 * u, p.mark.a(0.7));
        }
    }
}

/// The handle an island leaves at its screen edge `edge` (a picture's rectangle) when it is away.
fn mini_handle(cv: &Canvas, c: C, isl: R, edge: R, k: usize, s: f32) {
    let (len, th) = ((isl.h * 0.62).max(10.0 * s), 2.5 * s);
    match k {
        LEFT => cv.fill_round(R::new(edge.x + 2.5 * s, isl.cy() - len / 2.0, th, len), th / 2.0, c),
        APPS => cv.fill_round(R::new(isl.cx() - len * 0.8, edge.b() - th - 2.5 * s, len * 1.6, th), th / 2.0, c),
        _ => cv.fill_round(R::new(edge.r() - th - 2.5 * s, isl.cy() - len / 2.0, th, len), th / 2.0, c),
    }
}

/// An island on a picture `pic`, out (`out` = 1) or away (0): it slides into its edge and leaves a dotted place
/// and the handle.
#[allow(clippy::too_many_arguments)]
fn island_on(cv: &Canvas, t: &Theme, p: &Pic, pic: R, rad: f32, r: R, k: usize, left: u8, out: f32, s: f32) {
    let away = 1.0 - out;
    if away > 0.001 {
        cv.stroke_round_dots(r, r.h / 2.0, t.text2.a(0.85 * away), 1.6 * s);
    }
    let (dx, dy) = match k {
        LEFT => (-away * (r.r() - pic.x + 4.0 * s), 0.0),
        APPS => (0.0, away * (pic.b() - r.y + 4.0 * s)),
        _ => (away * (pic.r() - r.x + 4.0 * s), 0.0),
    };
    if out > 0.001 && cv.clip_round(pic, rad) {
        mini_island(cv, p, R::new(r.x + dx, r.y + dy, r.w, r.h), k, left, s);
        cv.pop_layer();
    }
    if away > 0.001 {
        mini_handle(cv, t.text.a(0.8 * away), r, pic, k, s);
    }
}

fn pic_bg(cv: &Canvas, p: &Pic, r: R, rad: f32) {
    cv.fill_round_vgrad(r, rad, p.top, p.bottom, 1.0);
}

/// How a choice's name starts: with nothing, an eye (open or dotted), or a glyph.
#[derive(Clone, Copy)]
enum Mark {
    None,
    Eye(bool),
    Glyph(u32),
}

/// A row of picture tiles, one of them chosen: a ring slides to the chosen one and its name turns the accent
/// colour. `pic` draws a tile's picture.
#[allow(clippy::too_many_arguments)]
fn choices(cv: &Canvas, t: &Theme, m: &mut Model, key: &str, r: R, names: &[(&str, Mark)], cur: Option<usize>, opt: u8, s: f32, hover: Option<Hit>, hits: &mut Vec<(R, Hit)>, live: bool, pic: &dyn Fn(R, usize)) {
    let n = names.len();
    let gap = 8.0 * s;
    let tw = ((r.w - gap * (n - 1) as f32) / n as f32).floor();
    let ph = PIC_H * s;
    let rad = 10.0 * s;
    let p = pic_colours(t);
    for (j, (name, mark)) in names.iter().enumerate() {
        let tile = R::new(r.x + j as f32 * (tw + gap), r.y, tw, ph);
        let hh = Hit::SetOpt(opt, j as u8);
        let hot = live && hover == Some(hh);
        let pk = m.fx.get(&format!("{key}:p{j}"), if live && m.pressed == Some(hh) { 1.0 } else { 0.0 }, 0.08);
        let tile = tile.inset(1.5 * s * pk, 1.5 * s * pk);
        pic_bg(cv, &p, tile, rad);
        pic(tile, j);
        // pressed: a little smaller and darker
        if pk > 0.001 {
            cv.fill_round(tile, rad, C(0.0, 0.0, 0.0, 0.10 * pk));
        }
        let hk = m.fx.get(&format!("{key}:h{j}"), if hot { 1.0 } else { 0.0 }, 0.12);
        cv.stroke_round(tile, rad, t.tile_border.mix(t.text3, hk), 1.0);
        let on = m.fx.get(&format!("{key}:o{j}"), if Some(j) == cur { 1.0 } else { 0.0 }, 0.2);
        let col = t.text2.mix(t.accent, on);
        let weight = if Some(j) == cur { 600 } else { 500 };
        let fs = 12.0 * s;
        let tw_txt = cv.measure(name, fs, weight);
        let icon_w = if matches!(mark, Mark::None) { 0.0 } else { 18.0 * s };
        let lx = (tile.cx() - (tw_txt + icon_w) / 2.0).round();
        let ly = R::new(lx + icon_w, r.y + ph + 2.0 * s, tw_txt + 4.0 * s, LBL_H * s - 2.0 * s);
        match mark {
            Mark::Eye(dotted) => cv.eye(lx + 7.5 * s, ly.cy(), 15.0 * s, col, 1.3 * s, *dotted),
            Mark::Glyph(gl) => cv.glyph(*gl, R::new(lx, ly.y, 14.0 * s, ly.h), 11.0 * s, col),
            Mark::None => {}
        }
        cv.text(name, ly, fs, weight, Align::Left, col);
        if live {
            hits.push((R::new(r.x + j as f32 * (tw + gap), r.y, tw, (PIC_H + LBL_H) * s), hh));
        }
    }
    // the ring slides to the chosen tile (none chosen: it fades where it was)
    let ra = m.fx.get(&format!("{key}:ra"), if cur.is_some() { 1.0 } else { 0.0 }, 0.2);
    let v = m.fx.get(&format!("{key}:ring"), cur.map(|c| c as f32).unwrap_or_else(|| m.fx.peek(&format!("{key}:ring"))), 0.24);
    if ra > 0.001 {
        let ring = R::new(r.x + v * (tw + gap), r.y, tw, ph).inset(-3.0 * s, -3.0 * s);
        cv.stroke_round(ring, rad + 3.0 * s, t.accent.a(ra), 2.0 * s);
    }
}

/// One island's part of the card: its name, then what it holds or where it is, then Shown or Auto-hide.
#[allow(clippy::too_many_arguments)]
fn island_block(cv: &Canvas, t: &Theme, m: &mut Model, k: usize, r: R, s: f32, hover: Option<Hit>, hits: &mut Vec<(R, Hit)>) {
    let (glyph, name) = match k {
        LEFT => (0xE7C4, "Left island"),
        APPS => (0xE71D, "Apps island"),
        _ => (0xE823, "Status island"),
    };
    let chip = R::new(r.x, r.y + 1.0 * s, 22.0 * s, 22.0 * s);
    cv.fill_round(chip, 7.0 * s, t.accent.a(if t.dark { 0.18 } else { 0.12 }));
    cv.glyph(glyph, chip, 11.0 * s, t.accent);
    cv.text(name, R::new(chip.r() + 9.0 * s, r.y, r.w - 32.0 * s, 24.0 * s), 13.0 * s, 600, Align::Left, t.text);
    let p = pic_colours(t);
    let row_a = R::new(r.x, r.y + BLK_HEAD * s, r.w, (PIC_H + LBL_H) * s);
    let row_b = R::new(r.x, row_a.b() + 10.0 * s, r.w, (PIC_H + LBL_H) * s);
    let top = m.cfg.status_top;
    // where the island sits on a choice's picture
    let spot = |pic: R, k: usize| match k {
        LEFT => R::new(pic.x + 8.0 * s, pic.cy() - 8.0 * s, 48.0 * s, 16.0 * s),
        APPS => R::new(pic.cx() - 34.0 * s, pic.b() - 6.0 * s - 16.0 * s, 68.0 * s, 16.0 * s),
        _ => R::new(pic.r() - 8.0 * s - 46.0 * s, if top { pic.y + 6.0 * s } else { pic.b() - 6.0 * s - 16.0 * s }, 46.0 * s, 16.0 * s),
    };
    let left = m.cfg.left.min(2);
    match k {
        LEFT => {
            // what it holds: workspaces by name, or Windows' desktops by number (off: none chosen; a choice turns
            // it on with that)
            let names = [("Spaces", Mark::None), ("Desktops", Mark::None)];
            choices(cv, t, m, "isl:lc", row_a, &names, (left < 2).then_some(left as usize), 12, s, hover, hits, true, &|pic, j| {
                mini_island(cv, &p, R::new(pic.cx() - 30.0 * s, pic.cy() - 9.0 * s, 60.0 * s, 18.0 * s), LEFT, j as u8, s);
            });
        }
        APPS => {
            // the magnifier: one switch tile, its picture a row of icons growing in the middle
            let card = R::new(row_a.x, row_a.y, row_a.w, (PIC_H + LBL_H - 4.0) * s);
            let hh = Hit::SetOpt(14, 0);
            let hot = hover == Some(hh);
            let pk = m.fx.get("isl:mag:p", if m.pressed == Some(hh) { 1.0 } else { 0.0 }, 0.08);
            let hk = m.fx.get("isl:mag:h", if hot { 1.0 } else { 0.0 }, 0.12);
            let card = card.inset(1.5 * s * pk, 1.5 * s * pk);
            cv.fill_round(card, 10.0 * s, t.field.mix(t.hover, hk * 0.6));
            cv.stroke_round(card, 10.0 * s, t.tile_border.mix(t.text3, hk), 1.0);
            let pill = R::new(card.x + 8.0 * s, card.cy() - 9.0 * s, 70.0 * s, 18.0 * s);
            cv.fill_round(pill, 9.0 * s, p.isl);
            cv.stroke_round(pill, 9.0 * s, p.rim, 1.0);
            let on = m.cfg.magnify;
            let grow = m.fx.get("isl:mag:k", if on { 1.0 } else { 0.0 }, 0.2);
            let mut x = pill.x + 8.0 * s;
            for (i, base) in [1.0f32, 1.0, 1.0, 1.0, 1.0].iter().enumerate() {
                let g = [1.0, 1.35, 1.8, 1.35, 1.0][i];
                let sz = 7.0 * s * (base + (g - 1.0) * grow);
                cv.fill_round(R::new(x + (11.0 * s - sz) / 2.0, pill.cy() + 3.5 * s - sz, sz, sz), 2.5 * s, if i == 2 { p.acc.a(0.9) } else { p.mark.a(0.8) });
                x += 11.0 * s;
            }
            cv.text("Magnify icons", R::new(pill.r() + 12.0 * s, card.y, card.w - 150.0 * s, card.h), 12.5 * s, 500, Align::Left, t.text);
            if pk > 0.001 {
                cv.fill_round(card, 10.0 * s, C(0.0, 0.0, 0.0, 0.10 * pk));
            }
            crate::ui::switch_fx(cv, t, m, "set:14", R::new(card.r() - 12.0 * s - 40.0 * s, card.cy() - 11.0 * s, 40.0 * s, 22.0 * s), on, hot, s);
            hits.push((card, hh));
        }
        _ => {
            let names = [("Bottom", Mark::Glyph(0xE74B)), ("Top", Mark::Glyph(0xE74A))];
            choices(cv, t, m, "isl:sp", row_a, &names, Some(if top { 1 } else { 0 }), 5, s, hover, hits, true, &|pic, j| {
                // the apps island stays at the bottom; the status island at the bottom or the top
                let a = R::new(pic.cx() - 26.0 * s, pic.b() - 5.0 * s - 12.0 * s, 52.0 * s, 12.0 * s);
                cv.fill_round(a, 6.0 * s, p.isl.a(0.55));
                let st = R::new(pic.r() - 7.0 * s - 40.0 * s, if j == 1 { pic.y + 5.0 * s } else { pic.b() - 5.0 * s - 14.0 * s }, 40.0 * s, 14.0 * s);
                mini_island(cv, &p, st, STATUS, 0, s);
            });
        }
    }
    // Shown, Auto-hide, and for the left island Off (not there at all)
    let mut names = vec![("Shown", Mark::Eye(false)), ("Auto-hide", Mark::Eye(true))];
    if k == LEFT {
        names.push(("Off", Mark::Glyph(0xED1A)));
    }
    let content = if left < 2 { left } else { m.cfg.left_was.min(1) };
    let cur = if k == LEFT && left >= 2 { 2 } else { m.cfg.autohide[k] as usize };
    let pal = &p;
    choices(cv, t, m, &format!("isl:v{k}"), row_b, &names, Some(cur), 30 + k as u8, s, hover, hits, true, &|pic, j| {
        if j < 2 {
            island_on(cv, t, pal, pic, 10.0 * s, spot(pic, k), k, content, if j == 0 { 1.0 } else { 0.0 }, s);
        } else {
            // off: the island's place is empty, with a "no" sign
            let c = spot(pic, k);
            let rr = 6.5 * s;
            let (cx, cy) = (c.cx(), c.cy());
            cv.circle(cx, cy, rr, pal.mark, false, 1.6 * s);
            let d = rr * std::f32::consts::FRAC_1_SQRT_2;
            cv.line(cx - d, cy + d, cx + d, cy - d, pal.mark, 1.6 * s);
        }
    });
}

/// The screen picture: the three islands where they are, each out or away as set; the one whose choices the
/// pointer is on gets a ring.
fn islands_picture(cv: &Canvas, t: &Theme, m: &mut Model, pv: R, s: f32, hover: Option<Hit>) {
    let p = pic_colours(t);
    let rad = 12.0 * s;
    pic_bg(cv, &p, pv, rad);
    cv.stroke_round(pv, rad, t.tile_border, 1.0);
    let (e, ih) = (8.0 * s, 24.0 * s);
    let yb = pv.b() - e - ih;
    let left = m.cfg.left.min(2);
    // None: the island fades out with what it held
    let content = if left < 2 {
        m.fx.snap("pv:lc", left as f32);
        left
    } else {
        m.fx.peek("pv:lc") as u8
    };
    let lw = m.fx.get("pv:lw", if left == 1 { 64.0 } else { 74.0 }, 0.2) * s;
    let top = m.fx.get("pv:top", if m.cfg.status_top { 1.0 } else { 0.0 }, 0.26);
    // a narrow page (one column): the islands get narrower with the picture, never on top of each other
    let f = (pv.w / (780.0 * s)).min(1.0);
    let rects = [
        R::new(pv.x + e, yb, lw, ih),
        R::new(pv.cx() - 100.0 * s * f, yb, 200.0 * s * f, ih),
        R::new(pv.r() - e - 120.0 * s * f, yb + (pv.y + e - yb) * top, 120.0 * s * f, ih),
    ];
    let shown = [0, 1, 2].map(|k| m.fx.get(&format!("pv:{k}"), if m.cfg.autohide[k] { 0.0 } else { 1.0 }, 0.26));
    let there = m.fx.get("pv:l", if left < 2 { 1.0 } else { 0.0 }, 0.26);
    let hk = hover_island(hover);
    for k in 0..3 {
        let a = if k == LEFT { there } else { 1.0 };
        if a <= 0.001 {
            continue;
        }
        let layer = a < 0.999 && cv.push_opacity(pv, a);
        island_on(cv, t, &p, pv, rad, rects[k], k, content, shown[k], s);
        let ring = m.fx.get(&format!("pv:ring{k}"), if hk == Some(k) { 1.0 } else { 0.0 }, 0.14);
        if ring > 0.001 {
            let r = rects[k].inset(-3.0 * s, -3.0 * s);
            cv.stroke_round(r, r.h / 2.0, t.accent.a(ring), 1.6 * s);
        }
        if layer {
            cv.pop_layer();
        }
    }
}

/// The switch for all islands: away while an app is maximized (an icon, its name, the switch).
#[allow(clippy::too_many_arguments)]
fn max_switch(cv: &Canvas, t: &Theme, m: &mut Model, right: f32, cy: f32, s: f32, hover: Option<Hit>, hits: &mut Vec<(R, Hit)>) {
    let hh = Hit::SetOpt(33, 0);
    let hot = hover == Some(hh);
    let sw = R::new(right - 44.0 * s, cy - 11.0 * s, 44.0 * s, 22.0 * s);
    let fs = 12.5 * s;
    let lw = cv.measure(MAX_LABEL, fs, 500);
    let lx = sw.x - 12.0 * s - lw;
    let chip = R::new(lx - 9.0 * s - 24.0 * s, cy - 12.0 * s, 24.0 * s, 24.0 * s);
    let area = R::new(chip.x - 8.0 * s, cy - 17.0 * s, sw.r() + 8.0 * s - (chip.x - 8.0 * s), 34.0 * s);
    let hk = m.fx.get("isl:max:h", if hot { 1.0 } else { 0.0 }, 0.12);
    if hk > 0.001 {
        cv.fill_round(area, 10.0 * s, t.hover.a(t.hover.3 * 0.6 * hk));
    }
    cv.fill_round(chip, 7.0 * s, t.accent.a(if t.dark { 0.18 } else { 0.12 }));
    cv.glyph(0xE740, chip, 12.0 * s, t.accent);
    cv.text(MAX_LABEL, R::new(lx, cy - 12.0 * s, lw + 4.0 * s, 24.0 * s), fs, 500, Align::Left, t.text);
    let on = m.cfg.hide_on_max;
    crate::ui::switch_fx(cv, t, m, "set:33", sw, on, hot, s);
    hits.push((area, hh));
}

fn draw_islands(cv: &Canvas, t: &Theme, m: &mut Model, cr: R, s: f32, hover: Option<Hit>, hits: &mut Vec<(R, Hit)>) {
    cv.fill_round(cr, 16.0 * s, t.tile);
    cv.stroke_round(cr, 16.0 * s, t.tile_border, 1.0);
    cv.glyph(0xE8A1, R::new(cr.x + 14.0 * s, cr.y + 10.0 * s, 22.0 * s, 22.0 * s), 13.0 * s, t.accent);
    cv.text("Islands", R::new(cr.x + 42.0 * s, cr.y + 10.0 * s, 200.0 * s, 22.0 * s), 13.5 * s, 600, Align::Left, t.text);
    let one = stacked(cr.w, s);
    if !one {
        max_switch(cv, t, m, cr.r() - 16.0 * s, cr.y + 21.0 * s, s, hover, hits);
    }
    let pv = R::new(cr.x + 12.0 * s, cr.y + CARD_HEAD * s, cr.w - 24.0 * s, PV_H * s);
    islands_picture(cv, t, m, pv, s, hover);
    let by = pv.b() + 14.0 * s;
    let inner = R::new(cr.x + 16.0 * s, by, cr.w - 32.0 * s, block_h(s));
    if one {
        for k in 0..3 {
            let r = R::new(inner.x, by + k as f32 * (block_h(s) + BLK_GAP * s), inner.w, block_h(s));
            island_block(cv, t, m, k, r, s, hover, hits);
        }
        let yb = by + 3.0 * block_h(s) + 2.0 * BLK_GAP * s;
        max_switch(cv, t, m, inner.r(), yb + ROW * s / 2.0, s, hover, hits);
    } else {
        let cw = ((inner.w - 2.0 * 2.0 * BLK_GAP * s) / 3.0).floor();
        for k in 0..3 {
            let r = R::new(inner.x + k as f32 * (cw + 2.0 * BLK_GAP * s), by, cw, block_h(s));
            island_block(cv, t, m, k, r, s, hover, hits);
            // a soft line between the islands' parts
            if k > 0 {
                let x = (r.x - BLK_GAP * s).round() + 0.5;
                cv.line(x, by + 4.0 * s, x, by + block_h(s) - 4.0 * s, t.line, 1.0);
            }
        }
    }
}
