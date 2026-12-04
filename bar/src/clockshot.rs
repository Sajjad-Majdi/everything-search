//! Rust Seek & Date screenshots, drawn offscreen (no window): a Windows 11 taskbar made up from its measured
//! sizes (48 px, the clock button 70 x 48 with 4 px gaps, Segoe Fluent tray icons) over the real wallpaper, Windows'
//! own clock text under ours, and our clock on top with its cover taken from the picture's own pixels beside the
//! clock (the same way the live app reads the screen). Kinds:
//!   face      the right end of the taskbar three times: at rest, hovered, pressed
//!   calendar  the whole screen with the calendar page open above the clock
//!   search    the whole screen with the Win+F search page (--query TEXT)
use crate::gfx::*;
use crate::live::clockface::{self as face, Cover, State};
use crate::model::*;
use crate::theme::Theme;
use rtbcore::*;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::*;

pub struct Opts {
    pub out: String,
    pub kind: String,
    pub dark: bool,
    pub scale: f32,
    pub query: String,
}

/// A Windows 11 taskbar at the bottom of a `w` wide picture whose top is `y`: its glass, the tray icons, and
/// Windows' own clock text. Returns the clock button's place.
fn taskbar(cv: &Canvas, blurred: &ID2D1Image, dark: bool, x0: f32, y: f32, w: f32, s: f32, apps: bool) -> R {
    let h = (48.0 * s).round();
    let bar = R::new(x0, y, w, h);
    cv.clip(bar);
    cv.draw_image(blurred);
    cv.unclip();
    // Windows 11's taskbar material: a dense tint over the blurred wallpaper, a faint line on top
    cv.fill(bar, if dark { C(0.11, 0.11, 0.11, 0.86) } else { C(0.93, 0.93, 0.93, 0.86) });
    cv.fill(R::new(x0, y, w, 1.0), if dark { C(1.0, 1.0, 1.0, 0.08) } else { C(0.0, 0.0, 0.0, 0.07) });
    let ink = if dark { C(1.0, 1.0, 1.0, 1.0) } else { C(0.0, 0.0, 0.0, 0.894) };
    let cy = y + h / 2.0;
    let right = x0 + w;
    // from the right: show-desktop sliver (12), gap 4, clock 70, gap 8, battery, volume, network, language, chevron
    let clock = R::new(right - (12.0 + 4.0 + 70.0) * s, y, (70.0 * s).round(), h);
    let icon = |code: u32, cx: f32| cv.glyph(code, R::new(cx - 8.0 * s, cy - 8.0 * s, 16.0 * s, 16.0 * s), 16.0 * s, ink);
    let bx = clock.x - 8.0 * s - 61.0 * s;
    icon(0xE83F, bx + 14.0 * s);
    cv.text_font("100%", R::new(bx + 27.0 * s, cy - 8.0 * s, 32.0 * s, 16.0 * s), Font::Ui, (12.0 * s).round(), 400, Align::Left, ink, false);
    icon(0xE995, bx - 16.0 * s);
    icon(0xE701, bx - 44.0 * s);
    cv.text_font("فا", R::new(bx - 104.0 * s, cy - 9.0 * s, 44.0 * s, 18.0 * s), Font::Fa, (12.0 * s).round(), 400, Align::Center, ink, true);
    icon(0xE70E, bx - 124.0 * s);
    if apps {
        // Start, search and a few app tiles in the middle (plain shapes: only a hint of the real taskbar)
        let mid = x0 + w / 2.0;
        for k in -4..5 {
            let r = R::new(mid + k as f32 * 44.0 * s - 12.0 * s, cy - 12.0 * s, 24.0 * s, 24.0 * s);
            cv.fill_round(r, 5.0 * s, if k == -4 { C(0.0, 0.47, 0.84, 1.0) } else { ink.a(0.28) });
        }
    }
    // Windows' own clock (ours covers it)
    let (t, d) = face::text_rects(clock.w, clock.h, s);
    let at = |r: R| R::new(clock.x + r.x, clock.y + r.y, r.w, r.h);
    cv.text_font("1:52 AM", at(t), Font::Ui, (12.0 * s).round(), 400, Align::Right, ink, false);
    cv.text_font("11/30/2026", at(d), Font::Ui, (12.0 * s).round(), 400, Align::Right, ink, false);
    clock
}

/// The cover of a clock at `clock` from the picture's own pixels (3 columns on each side, like the live app).
fn cover_from(px: &[u8], pw: u32, clock: R) -> Cover {
    let (x0, y0, w, h) = (clock.x as i32, clock.y as i32, clock.w as i32, clock.h as i32);
    let side = |xs: i32| -> Vec<[u8; 3]> {
        (0..h)
            .map(|y| {
                let mut s = [0u32; 3];
                for x in xs..xs + 3 {
                    let o = (((y0 + y) as u32 * pw + x as u32) * 4) as usize;
                    s[0] += px[o + 2] as u32;
                    s[1] += px[o + 1] as u32;
                    s[2] += px[o] as u32;
                }
                [(s[0] / 3) as u8, (s[1] / 3) as u8, (s[2] / 3) as u8]
            })
            .collect()
    };
    Cover { left: side(x0 - 4), right: side(x0 + w + 1) }
}

fn put_face(cv: &Canvas, clock: R, s: f32, cover: &Cover, m: &Model, st: State) {
    let (w, h) = (clock.w as u32, clock.h as u32);
    let bmp = face::bitmap(cv, &cover.pixels(w, h), w, h);
    cv.offset(clock.x, clock.y);
    face::draw(cv, bmp.as_ref(), clock.w, clock.h, s, &face::lines(&m.clock), &face::look(cover.wants_dark_text()), st);
    cv.offset(0.0, 0.0);
}

pub fn run(o: &Opts) -> Result<String, String> {
    let _com = util::Com::init();
    let (cfg, _) = Config::load();
    let mut m = Model::new(cfg);
    m.clock_only = true;
    m.cfg.launcher_center = true;
    m.cfg.theme = if o.dark { ThemeMode::Dark } else { ThemeMode::Light };
    m.cfg.blur = m.cfg.transp > 0;
    m.clock = datetime::now();
    let s = o.scale;
    let t = Theme::new(m.dark(), m.accent(), m.cfg.strength, m.cfg.transp);
    let whole = o.kind != "face";
    let (w, h) = if whole { ((1920.0 * s).round() as u32, (1080.0 * s).round() as u32) } else { ((560.0 * s).round() as u32, ((48.0 * 3.0 + 16.0 * 4.0) * s).round() as u32) };
    if o.kind == "search" {
        m.apps = apps::list().unwrap_or_default();
        m.windows = if rtbcore::testdesk::current_desktop().eq_ignore_ascii_case("Default") { winlist::snapshot() } else { winlist::snapshot_default_relay() };
        m.status = read_status();
        m.searches = load_searches();
        m.query.set(&o.query);
        if !o.query.is_empty() {
            m.run_search(true, true);
            // file hits come from Everything on a worker in the app; here at once
            if let Ok((_, files)) = rtbcore::search::search_files(&o.query, m.n_files() as u32) {
                m.results.files = files;
            }
        }
    }
    if o.kind == "calendar" {
        let (jy, jm, jd) = crate::calpage::today_jalali();
        m.cal_month = (jy, jm);
        m.cal_sel = (jy, jm, jd);
        // shots of the occasions' settings: RSD_SHOT_CALSETS="1011" (lunar, republic, iranian, gregorian) opens them
        // shots of the update notice: RSD_SHOT_UPD="0.2.9" (a pretend offer), "0.2.9:later" (put off: the settings
        // panel's button), "0.2.9:42" (downloading, 42 %)
        if let Ok(v) = std::env::var("RSD_SHOT_UPD") {
            let mut it = v.split(':');
            let ver = it.next().unwrap_or("0.2.9").to_string();
            m.upd = Some(rtbcore::update::Offer { version: ver, url: String::new(), size: 0, notes: vec![] });
            match it.next() {
                Some("later") => {
                    m.upd_later = true;
                    m.cal_opts = true;
                }
                Some(p) => m.upd_prog = p.parse::<f32>().ok().map(|x| x / 100.0),
                None => {}
            }
        }
        if let Ok(v) = std::env::var("RSD_SHOT_CALSETS") {
            m.cal_opts = true;
            for (k, c) in v.chars().take(4).enumerate() {
                m.cfg.cal_sets[k] = c == '1';
            }
        }
        if let Some(l) = rtbcore::timeir::month(jy, jm) {
            m.cal_events.insert((jy, jm), l);
        }
    }
    let dev = Dev::new().map_err(|e| e.message())?;
    let cv = Canvas::new(&dev).map_err(|e| e.message())?;
    // the wallpaper
    let back = Offscreen::new(&cv, w, h).map_err(|e| e.message())?;
    let wall = settings::wallpapers().into_iter().map(|(_, p)| p).find(|p| std::path::Path::new(p).is_file());
    let pic = wall.as_deref().and_then(|p| crate::shot::load_picture(&cv, p, w.max(1920)));
    unsafe {
        cv.dc.BeginDraw();
        cv.clear(if o.dark { C::hex(0x0C1117) } else { C::hex(0xD9E1EA) });
        match &pic {
            Some(b) => cv.bitmap_cover(b, R::new(0.0, 0.0, w as f32, h as f32)),
            None => cv.fill_round_vgrad(R::new(0.0, 0.0, w as f32, h as f32), 0.0, C::hex(0x3A6EA5), C::hex(0x13233A), 1.0),
        }
        cv.dc.EndDraw(None, None).map_err(|e| e.message())?;
    }
    let back_bmp: ID2D1Bitmap = windows::core::Interface::cast(&back.target).map_err(|e: windows::core::Error| e.message())?;
    let blurred = cv.blurred(&back_bmp, 40.0 * s).ok_or("blur effect")?;
    let out = Offscreen::new(&cv, w, h).map_err(|e| e.message())?;
    let strips: Vec<f32> = if whole { vec![h as f32 - (48.0 * s).round()] } else { (0..3).map(|k| ((16.0 + k as f32 * 64.0) * s).round()).collect() };
    // 1. the scene with Windows' clock; its pixels give the cover
    let draw_scene = |clocks: &mut Vec<R>| unsafe {
        cv.dc.BeginDraw();
        cv.bitmap(&back_bmp, R::new(0.0, 0.0, w as f32, h as f32), 1.0);
        clocks.clear();
        for &y in &strips {
            clocks.push(taskbar(&cv, &blurred, o.dark, 0.0, y, w as f32, s, whole));
        }
    };
    let mut clocks = vec![];
    draw_scene(&mut clocks);
    unsafe { cv.dc.EndDraw(None, None).map_err(|e| e.message())? };
    let px = out.read(&cv).map_err(|e| e.message())?;
    let covers: Vec<Cover> = clocks.iter().map(|c| cover_from(&px, w, *c)).collect();
    // 2. again, with our clock on top, and the page
    draw_scene(&mut clocks);
    let states = if whole { vec![if o.kind == "calendar" { State::Hover } else { State::Normal }] } else { vec![State::Normal, State::Hover, State::Pressed] };
    for ((c, cover), st) in clocks.iter().zip(&covers).zip(states) {
        put_face(&cv, *c, s, cover, &m, st);
    }
    let mut icons = crate::ui::IconCache(HashMap::new());
    match o.kind.as_str() {
        "calendar" => {
            // the live page has Windows' blur behind it (a backdrop visual): here the blurred wallpaper under it
            let (r, _) = crate::calpage::draw_calendar(&cv, &t, &m, clocks[0], w as f32, h as f32, s, None);
            if cv.clip_round(r, 20.0 * s) {
                cv.draw_image(&blurred);
                cv.pop_layer();
            }
            let _ = crate::calpage::draw_calendar(&cv, &t, &m, clocks[0], w as f32, h as f32, s, None);
        }
        "search" => {
            let _ = crate::pages::draw_launcher(&cv, &t, &mut m, &mut icons, w as f32, h as f32, s, clocks[0].y, Some(&blurred));
        }
        _ => {}
    }
    unsafe { cv.dc.EndDraw(None, None).map_err(|e| e.message())? };
    let px = out.read(&cv).map_err(|e| e.message())?;
    icons::save_png(&icons::Image { w, h, px }, &o.out)?;
    let dark_text: Vec<bool> = covers.iter().map(|c| c.wants_dark_text()).collect();
    Ok(format!("{} ({w}x{h}, {}, lines {:?}, dark text {dark_text:?})", o.out, o.kind, face::lines(&m.clock)))
}
