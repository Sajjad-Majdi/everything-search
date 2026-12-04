//! The calendar page (a click on the clock; Sajjad 2026-11-28: the full dates and the day's occasions, like the
//! Persian calendar apps). Top: the chosen day in the three calendars. Then the Jalali month as a grid (Saturday on
//! the right, Fridays and holidays red, each day with its Gregorian number), then that day's occasions: time.ir's
//! list when its month is cached, else the built-in table.
use crate::gfx::*;
use crate::model::Model;
use crate::theme::Theme;
use crate::ui::{Hit, glass, g};
use rtbcore::calendar as cal;
use rtbcore::datetime;

pub const CAL_W: f32 = 376.0;

/// Today, as (Gregorian y, m, d).
pub fn today() -> (i64, i64, i64) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (t.wYear as i64, t.wMonth as i64, t.wDay as i64)
}

/// Today in the Jalali calendar.
pub fn today_jalali() -> (i64, i64, i64) {
    let (gy, gm, gd) = today();
    datetime::to_jalali(gy, gm, gd).unwrap_or((1405, 1, 1))
}

fn fa(n: i64) -> String {
    cal::fa_digits(&n.to_string())
}

/// The occasions of a Jalali day the user keeps on (the calendar's settings): (text, holiday).
pub fn day_occasions(m: &Model, jy: i64, jm: i64, jd: i64) -> Vec<(String, bool)> {
    day_all(m, jy, jm, jd).into_iter().filter(|(t, _)| m.cfg.cal_sets[cal::occasion_set(t)]).collect()
}

/// All occasions of a Jalali day: (text, holiday). time.ir's when its month is cached, else the built-in table.
/// (A hidden kind still makes its official holiday red: the day is off all the same.)
pub fn day_all(m: &Model, jy: i64, jm: i64, jd: i64) -> Vec<(String, bool)> {
    if let Some(list) = m.cal_events.get(&(jy, jm)) {
        return list.iter().filter(|e| e.jd == jd).map(|e| (e.title.clone(), e.holiday)).collect();
    }
    let Some((gy, gm, gd)) = datetime::from_jalali(jy, jm, jd) else { return vec![] };
    cal::occasions(gy, gm, gd).into_iter().map(|o| (o.text.to_string(), o.holiday)).collect()
}

/// Draw the page above (or under, when the status area is at the top) `anchor`, the clock.
pub fn draw_calendar(cv: &Canvas, t: &Theme, m: &Model, anchor: R, w: f32, h: f32, s: f32, hover: Option<Hit>) -> (R, Vec<(R, Hit)>) {
    let pad = 18.0 * s;
    let pw = (CAL_W * s).round();
    let iw = pw - 2.0 * pad;
    let (jy, jm) = m.cal_month;
    let (sy, sm, sd) = m.cal_sel;
    let today = today_jalali();
    let mut occ = day_occasions(m, sy, sm, sd);
    occ.truncate(6);
    // sizes first: the header, the month, the grid, the occasions, the footer
    let head_h = 86.0 * s;
    let month_h = 40.0 * s;
    let wk_h = 24.0 * s;
    let cell_h = 44.0 * s;
    let first = cal::month_start_weekday(jy, jm);
    let days = cal::month_days(jy, jm);
    let rows = ((first as i64 + days + 6) / 7) as f32;
    let occ_line = 22.0 * s;
    let occ_h = if occ.is_empty() { 0.0 } else { 14.0 * s + occ.iter().map(|(o, _)| if cv.measure(o, 12.5 * s, 400) > iw - 18.0 * s { 2.0 } else { 1.0 }).sum::<f32>() * occ_line };
    let foot_h = 44.0 * s;
    // the update notice at the top (a newer version, not put off with Later; or its download / failure)
    let notice = m.upd.is_some() && (!m.upd_later || m.upd_prog.is_some() || m.upd_err.is_some());
    let note_h = if notice { 44.0 * s } else { 0.0 };
    let ph = (pad + note_h + head_h + 10.0 * s + month_h + wk_h + rows * cell_h + 8.0 * s + occ_h + foot_h).round();
    let px = (anchor.r() - pw).clamp(8.0 * s, w - pw - 8.0 * s).round();
    let py = if anchor.y > h / 2.0 { anchor.y - 12.0 * s - ph } else { anchor.b() + 12.0 * s }.clamp(8.0 * s, (h - ph - 8.0 * s).max(8.0 * s)).round();
    let panel = R::new(px, py, pw, ph);
    glass(cv, t, panel, 20.0 * s, s, None, true, m.cfg.blur);
    let mut hits = vec![];
    let ix = panel.x + pad;
    let hov = |hh: Hit| hover == Some(hh);

    // 0. the update notice: a small line with Update and Later (like Rust File Explorer's)
    let mut y = panel.y + pad;
    if notice && let Some(o) = &m.upd {
        let nr = R::new(ix, y - 6.0 * s, iw, 36.0 * s);
        cv.fill_round(nr, 10.0 * s, t.accent.a(0.14));
        let (msg, buttons) = match (m.upd_prog, &m.upd_err) {
            (Some(p), _) if p >= 1.0 => ("Installing the update...".to_string(), false),
            (Some(p), _) => (format!("Downloading {}... {}%", o.version, (p * 100.0).round() as i64), false),
            (None, Some(e)) => (e.clone(), true),
            (None, None) => (format!("Version {} is ready", o.version), true),
        };
        let mut bx = nr.r() - 6.0 * s;
        if buttons {
            for (label, hh, main) in [("Later", Hit::CalUpdLater, false), ("Update", Hit::CalUpd, true)] {
                let bw = cv.measure(label, 12.0 * s, 600) + 22.0 * s;
                let br = R::new(bx - bw, nr.y + 5.0 * s, bw, nr.h - 10.0 * s);
                if main {
                    cv.fill_round(br, 8.0 * s, if hov(hh) { t.accent.a(0.85) } else { t.accent });
                } else if hov(hh) {
                    cv.fill_round(br, 8.0 * s, t.hover);
                }
                cv.text(label, br, 12.0 * s, 600, Align::Center, if main { t.on_accent } else { t.text2 });
                hits.push((br, hh));
                bx = br.x - 4.0 * s;
            }
        } else if let Some(p) = m.upd_prog {
            // a thin bar under the line while it downloads
            let tr = R::new(nr.x + 12.0 * s, nr.b() - 7.0 * s, nr.w - 24.0 * s, 3.0 * s);
            cv.fill_round(tr, 1.5 * s, t.track);
            cv.fill_round(R::new(tr.x, tr.y, (tr.w * p).max(3.0 * s), tr.h), 1.5 * s, t.accent);
        }
        cv.glyph(0xE896, R::new(nr.x + 8.0 * s, nr.y, 18.0 * s, nr.h), 12.0 * s, t.accent);
        cv.text(&msg, R::new(nr.x + 30.0 * s, nr.y, bx - nr.x - 34.0 * s, nr.h), 12.5 * s, 500, Align::Left, t.text);
        y += note_h;
    }

    // 1. the chosen day in the three calendars: the day number big on the left, the dates right-aligned
    let (gy, gm, gd) = datetime::from_jalali(sy, sm, sd).unwrap_or((2026, 1, 1));
    let wd = datetime::weekday(gy, gm, gd);
    let is_friday = wd == 4;
    cv.text_font(&fa(sd), R::new(ix, y, 84.0 * s, head_h - 8.0 * s), Font::Fa, 46.0 * s, 600, Align::Left, if is_friday { t.danger } else { t.accent }, false);
    let tx = ix + 90.0 * s;
    let tw = panel.r() - pad - tx;
    let jal = format!("{} {} {} {}", cal::WEEKDAYS_FA[wd], fa(sd), cal::JALALI_MONTHS[(sm - 1) as usize], fa(sy));
    cv.text_mixed(&jal, R::new(tx, y + 4.0 * s, tw, 24.0 * s), 16.0 * s, 600, Align::Right, t.text);
    let en_wd = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][wd];
    let en_m = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][(gm - 1) as usize];
    cv.text(&format!("{en_wd}, {en_m} {gd}, {gy}"), R::new(tx, y + 34.0 * s, tw, 18.0 * s), 12.5 * s, 400, Align::Right, t.text2);
    let (hy, hm, hd) = cal::hijri(gy, gm, gd);
    let hij = format!("\u{200f}{} {} {}", fa(hd), cal::HIJRI_MONTHS[((hm - 1).clamp(0, 11)) as usize], fa(hy));
    cv.text_mixed(&hij, R::new(tx, y + 58.0 * s, tw, 18.0 * s), 12.5 * s, 400, Align::Right, t.text2);
    y += head_h;
    cv.line(ix, y + 4.0 * s, panel.r() - pad, y + 4.0 * s, t.line, 1.0);
    y += 10.0 * s;

    // 2. the month: the name in the middle; the right arrow goes back in time (the grid runs right to left)
    let title = format!("{} {}", cal::JALALI_MONTHS[(jm - 1) as usize], fa(jy));
    cv.text_mixed(&title, R::new(ix + 40.0 * s, y, iw - 80.0 * s, month_h), 15.0 * s, 600, Align::Center, t.text);
    let next_r = R::new(ix, y + 4.0 * s, 32.0 * s, month_h - 8.0 * s);
    let prev_r = R::new(panel.r() - pad - 32.0 * s, y + 4.0 * s, 32.0 * s, month_h - 8.0 * s);
    for (r, hh, glyph) in [(next_r, Hit::CalNext, 0xE76Bu32), (prev_r, Hit::CalPrev, g::CHEVRON_RIGHT)] {
        if hov(hh) {
            cv.fill_round(r, 10.0 * s, t.hover);
        }
        cv.glyph(glyph, r, 12.0 * s, t.text2);
        hits.push((r, hh));
    }
    y += month_h;

    // 3. the grid: Saturday at the right, Friday at the left (red)
    let cw = iw / 7.0;
    let col_x = |c: usize| panel.r() - pad - (c as f32 + 1.0) * cw;
    for (c, d) in cal::WEEKDAYS_SHORT_SAT_FA.iter().enumerate() {
        cv.text_mixed(d, R::new(col_x(c), y, cw, wk_h), 12.0 * s, 600, Align::Center, if c == 6 { t.danger } else { t.text3 });
    }
    y += wk_h;
    for d in 1..=days {
        let k = first as i64 + d - 1;
        let (row, col) = ((k / 7) as f32, (k % 7) as usize);
        let r = R::new(col_x(col), y + row * cell_h, cw, cell_h);
        let hh = Hit::CalDay(d as u8);
        let is_today = (jy, jm, d) == today;
        let is_sel = (jy, jm, d) == (sy, sm, sd);
        let dayocc = day_occasions(m, jy, jm, d);
        let red = col == 6 || day_all(m, jy, jm, d).iter().any(|(_, hol)| *hol);
        let dot = R::new(r.cx() - 18.0 * s, r.y + 3.0 * s, 36.0 * s, 36.0 * s);
        if is_today {
            cv.fill_round(dot, 18.0 * s, t.accent);
        } else if is_sel {
            cv.stroke_round(dot, 18.0 * s, t.accent, 1.5 * s);
        } else if hov(hh) {
            cv.fill_round(dot, 18.0 * s, t.hover);
        }
        let (fg, fg2) = if is_today { (t.on_accent, t.on_accent.a(0.8)) } else if red { (t.danger, t.danger.a(0.7)) } else { (t.text, t.text3) };
        cv.text_font(&fa(d), R::new(r.x, r.y + 5.0 * s, r.w, 20.0 * s), Font::Fa, 14.0 * s, if is_today { 700 } else { 500 }, Align::Center, fg, false);
        if let Some((_, _, gday)) = datetime::from_jalali(jy, jm, d) {
            cv.text(&gday.to_string(), R::new(r.x, r.y + 24.0 * s, r.w, 12.0 * s), 9.5 * s, 400, Align::Center, fg2);
        }
        if !dayocc.is_empty() && !is_today {
            cv.circle(r.cx(), r.y + 41.0 * s, 1.8 * s, if red { t.danger } else { t.accent }, true, 0.0);
        }
        hits.push((r, hh));
    }
    y += rows * cell_h + 8.0 * s;

    // 4. the chosen day's occasions (holidays red)
    if !occ.is_empty() {
        cv.line(ix, y, panel.r() - pad, y, t.line, 1.0);
        y += 10.0 * s;
        for (o, hol) in &occ {
            let two = cv.measure(o, 12.5 * s, 400) > iw - 18.0 * s;
            let lh = if two { 2.0 * occ_line } else { occ_line };
            let c = if *hol { t.danger } else { t.text };
            cv.circle(panel.r() - pad - 3.0 * s, y + occ_line / 2.0, 2.2 * s, if *hol { t.danger } else { t.accent }, true, 0.0);
            cv.text_wrap_at(o, R::new(ix, y + 2.0 * s, iw - 14.0 * s, lh), 12.5 * s, 400, c, if two { 2 } else { 1 }, Align::Right);
            y += lh;
        }
    }

    // 5. the footer: back to today, Windows' notifications, the date settings; the occasions' settings at the end
    let fy = panel.b() - foot_h + 6.0 * s;
    let or = R::new(panel.r() - pad - 30.0 * s, fy + 2.0 * s, 30.0 * s, 30.0 * s);
    if hov(Hit::CalOpts) || m.cal_opts {
        cv.fill_round(or, 9.0 * s, t.hover);
    }
    cv.glyph(0xE713, or, 13.0 * s, if m.cal_opts { t.accent } else { t.text2 });
    hits.push((or, Hit::CalOpts));

    // the occasions' small panel: opens above its button, over the page, and closes again (the button, or a click
    // anywhere else); one switch per kind of occasion
    if m.cal_opts {
        let (row_h, head) = (34.0 * s, 34.0 * s);
        let ver_h = 34.0 * s;
        let (qw, qh) = (220.0 * s, head + 4.0 * row_h + 6.0 * s + ver_h);
        let q = R::new(or.r() - qw, or.y - 8.0 * s - qh, qw, qh);
        cv.shadow(q, 14.0 * s, 6.0 * s, 18.0 * s, if t.solid.0 < 0.5 { 0.45 } else { 0.18 });
        cv.fill_round(q, 14.0 * s, t.solid);
        cv.stroke_round(q, 14.0 * s, t.line, 1.0);
        let qx = q.x + 12.0 * s;
        let qiw = qw - 24.0 * s;
        cv.text_mixed("\u{0645}\u{0646}\u{0627}\u{0633}\u{0628}\u{062a}\u{200c}\u{0647}\u{0627}", R::new(qx, q.y + 8.0 * s, qiw, 22.0 * s), 12.5 * s, 600, Align::Right, t.text2);
        let mut ph_hits = vec![];
        for (k, name) in cal::SET_NAMES.iter().enumerate() {
            let r = R::new(q.x + 6.0 * s, q.y + head + k as f32 * row_h, qw - 12.0 * s, row_h);
            let hh = Hit::CalSet(k as u8);
            if hov(hh) {
                cv.fill_round(r, 8.0 * s, t.hover);
            }
            let on = m.cfg.cal_sets[k];
            // a tick box at the right (the first thing an RTL reader meets), the name to its left
            let bx = R::new(r.r() - 6.0 * s - 18.0 * s, r.cy() - 9.0 * s, 18.0 * s, 18.0 * s);
            if on {
                cv.fill_round(bx, 5.0 * s, t.accent);
                cv.glyph(0xE73E, bx, 11.0 * s, t.on_accent);
            } else {
                cv.stroke_round(bx, 5.0 * s, t.text3, 1.2 * s);
            }
            cv.text_mixed(name, R::new(r.x + 8.0 * s, r.y, bx.x - r.x - 16.0 * s, r.h), 13.0 * s, 500, Align::Right, if on { t.text } else { t.text2 });
            ph_hits.push((r, hh));
        }
        // the version, small, at the bottom; with an update put off by Later, its Update button beside it
        let vy = q.b() - ver_h;
        cv.line(q.x + 12.0 * s, vy, q.r() - 12.0 * s, vy, t.line, 1.0);
        let vr = R::new(qx, vy, qiw, ver_h);
        cv.text(&format!("Version {}", rtbcore::seekname::SEEK_VERSION), vr, 11.5 * s, 400, Align::Right, t.text3);
        if let Some(o) = m.upd.as_ref().filter(|_| m.upd_later && m.upd_prog.is_none()) {
            let label = format!("Update to {}", o.version);
            let bw = cv.measure(&label, 11.5 * s, 600) + 18.0 * s;
            let br = R::new(vr.x, vr.y + 5.0 * s, bw, vr.h - 10.0 * s);
            cv.fill_round(br, 7.0 * s, if hov(Hit::CalUpd) { t.accent.a(0.85) } else { t.accent });
            cv.text(&label, br, 11.5 * s, 600, Align::Center, t.on_accent);
            ph_hits.push((br, Hit::CalUpd));
        }
        // its rows first, then the panel itself: they win over the page under it
        ph_hits.push((q, Hit::CalPop));
        ph_hits.extend(hits);
        hits = ph_hits;
    }
    cv.line(ix, fy - 4.0 * s, panel.r() - pad, fy - 4.0 * s, t.line, 1.0);
    let mut fx = ix;
    let not_today = (jy, jm) != (today.0, today.1) || (sy, sm, sd) != today;
    let links: Vec<(&str, Hit)> = if not_today { vec![("Today", Hit::CalToday), ("Notifications", Hit::CalLink(0)), ("Date and time", Hit::CalLink(1))] } else { vec![("Notifications", Hit::CalLink(0)), ("Date and time", Hit::CalLink(1))] };
    for (label, hh) in links {
        let lw = cv.measure(label, 12.5 * s, 500) + 20.0 * s;
        let r = R::new(fx, fy + 2.0 * s, lw, 30.0 * s);
        if hov(hh) {
            cv.fill_round(r, 9.0 * s, t.hover);
        }
        cv.text(label, r, 12.5 * s, 500, Align::Center, if hh == Hit::CalToday { t.accent } else { t.text2 });
        hits.push((r, hh));
        fx += lw + 4.0 * s;
    }
    (panel, hits)
}

/// The month `d` months away from (jy, jm).
pub fn add_months(jy: i64, jm: i64, d: i64) -> (i64, i64) {
    let k = jy * 12 + (jm - 1) + d;
    (k.div_euclid(12), k.rem_euclid(12) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn months_roll_over_the_year() {
        assert_eq!(add_months(1405, 12, 1), (1406, 1));
        assert_eq!(add_months(1405, 1, -1), (1404, 12));
        assert_eq!(add_months(1405, 9, 0), (1405, 9));
    }
}
