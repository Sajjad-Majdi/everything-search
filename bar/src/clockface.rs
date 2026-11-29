//! Rust Seek & Date's clock face: what sits over the Windows taskbar clock. Same place, size and type as Windows'
//! own (two lines of 12 px Segoe UI, right-aligned, hover and press plates like the taskbar's), with our text: the
//! time in 24-hour form and the Jalali date, in Persian digits (like the bar's status island).
//!
//! The taskbar's glass cannot be copied, so the face covers Windows' clock with the taskbar's own colours: each
//! row of the cover blends the pixels just left and just right of the clock (both are bare taskbar). The text
//! colour follows how light that cover is (a light, dark or accent-coloured taskbar).
use crate::gfx::*;
use rtbcore::datetime::ClockText;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// The two lines: "۰۱:۴۱" over "۱۴۰۵/۰۹/۰۹".
pub fn lines(c: &ClockText) -> (String, String) {
    (c.time24_fa.clone(), c.jalali_short.clone())
}

/// The taskbar's colour on each row next to the clock: left of it and right of it (RGB).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Cover {
    pub left: Vec<[u8; 3]>,
    pub right: Vec<[u8; 3]>,
}

impl Cover {
    /// One colour everywhere (shots, and before the first look at the screen).
    pub fn plain(rgb: [u8; 3], rows: usize) -> Cover {
        Cover { left: vec![rgb; rows], right: vec![rgb; rows] }
    }

    /// The colour of row `y` of `h` rows, `k` of the way from left (0) to right (1).
    fn at(&self, y: u32, h: u32, k: f32) -> [f32; 3] {
        let pick = |v: &[[u8; 3]]| -> [f32; 3] {
            if v.is_empty() {
                return [0.0; 3];
            }
            // rows read at another height are stretched to this one
            let i = ((y as f32 + 0.5) * v.len() as f32 / h.max(1) as f32) as usize;
            let c = v[i.min(v.len() - 1)];
            [c[0] as f32, c[1] as f32, c[2] as f32]
        };
        let (a, b) = (pick(&self.left), pick(if self.right.is_empty() { &self.left } else { &self.right }));
        [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
    }

    /// The cover as opaque BGRA pixels, `w` x `h`.
    pub fn pixels(&self, w: u32, h: u32) -> Vec<u8> {
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let k = if w <= 1 { 0.0 } else { x as f32 / (w - 1) as f32 };
                let c = self.at(y, h, k);
                let o = ((y * w + x) * 4) as usize;
                px[o] = c[2].round() as u8;
                px[o + 1] = c[1].round() as u8;
                px[o + 2] = c[0].round() as u8;
                px[o + 3] = 255;
            }
        }
        px
    }

    /// How light the cover is, 0..1 (relative luminance of its mean colour).
    pub fn luminance(&self) -> f32 {
        let all: Vec<&[u8; 3]> = self.left.iter().chain(self.right.iter()).collect();
        if all.is_empty() {
            return 0.0;
        }
        let n = all.len() as f32;
        let mean = |i: usize| all.iter().map(|c| c[i] as f32).sum::<f32>() / n / 255.0;
        let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(mean(0)) + 0.7152 * lin(mean(1)) + 0.0722 * lin(mean(2))
    }

    /// Dark text on it (a light taskbar)?
    pub fn wants_dark_text(&self) -> bool {
        // black and white text are equally readable at a luminance of about 0.18
        self.luminance() > 0.18
    }
}

/// The face's colours for light or dark text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub text: C,
    pub hover: C,
    pub press: C,
    pub edge: C,
    pub press_text: C,
}

/// Windows 11 taskbar colours: white text on a dark taskbar, near-black on a light one; the hover plate is a thin
/// white veil on dark and a stronger one on light, pressed a little less.
pub fn look(dark_text: bool) -> Look {
    if dark_text {
        Look { text: C(0.0, 0.0, 0.0, 0.894), hover: C(1.0, 1.0, 1.0, 0.70), press: C(1.0, 1.0, 1.0, 0.50), edge: C(0.0, 0.0, 0.0, 0.06), press_text: C(0.0, 0.0, 0.0, 0.62) }
    } else {
        Look { text: C(1.0, 1.0, 1.0, 1.0), hover: C(1.0, 1.0, 1.0, 0.085), press: C(1.0, 1.0, 1.0, 0.05), edge: C(1.0, 1.0, 1.0, 0.07), press_text: C(1.0, 1.0, 1.0, 0.79) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Normal,
    Hover,
    Pressed,
}

/// Where the two lines go in a clock of `w` x `h` (scale `s`): Windows puts 16 px lines one pixel above the middle,
/// 4 px in from the left and 3 px from the right.
pub fn text_rects(w: f32, h: f32, s: f32) -> (R, R) {
    let cy = (h / 2.0).round();
    let (x0, x1) = ((4.0 * s).round(), w - (3.0 * s).round());
    let lh = (16.0 * s).round();
    (R::new(x0, cy - lh - (1.0 * s).round(), x1 - x0, lh), R::new(x0, cy - (1.0 * s).round(), x1 - x0, lh))
}

/// The hover plate: the clock's place less 4 px above and below (the taskbar buttons' plates).
pub fn plate_rect(w: f32, h: f32, s: f32) -> R {
    let iy = (4.0 * s).round();
    R::new(0.0, iy, w, (h - 2.0 * iy).max(1.0))
}

/// Draw the face at (0, 0): the cover (a picture made from `Cover::pixels`), the plate, the two lines.
pub fn draw(cv: &Canvas, cover: Option<&ID2D1Bitmap>, w: f32, h: f32, s: f32, lines: &(String, String), lk: &Look, st: State) {
    if let Some(b) = cover {
        cv.bitmap(b, R::new(0.0, 0.0, w, h), 1.0);
    }
    let plate = plate_rect(w, h, s);
    let rad = (4.0 * s).round();
    match st {
        State::Hover => {
            cv.fill_round(plate, rad, lk.hover);
            cv.stroke_round(plate.inset(0.5, 0.5), rad, lk.edge, 1.0);
        }
        State::Pressed => cv.fill_round(plate, rad, lk.press),
        State::Normal => {}
    }
    let c = if st == State::Pressed { lk.press_text } else { lk.text };
    let (r1, r2) = text_rects(w, h, s);
    let size = (12.0 * s).round();
    cv.text_font(&lines.0, r1, Font::Ui, size, 400, Align::Right, c, false);
    cv.text_font(&lines.1, r2, Font::Ui, size, 400, Align::Right, c, false);
}

/// A picture of BGRA pixels (opaque), for the cover.
pub fn bitmap(cv: &Canvas, px: &[u8], w: u32, h: u32) -> Option<ID2D1Bitmap> {
    if w == 0 || h == 0 || px.len() < (w * h * 4) as usize {
        return None;
    }
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    let b = unsafe { cv.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as *const _), w * 4, &props) }.ok()?;
    windows::core::Interface::cast(&b).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persian_24_hour_lines() {
        // 30 Nov 2026 01:41 = 9 Azar 1405
        let c = rtbcore::datetime::clock_text(2026, 11, 30, 1, 41);
        assert_eq!(lines(&c), ("۰۱:۴۱".to_string(), "۱۴۰۵/۰۹/۰۹".to_string()));
        // the afternoon is 13..23, never AM/PM
        let c = rtbcore::datetime::clock_text(2026, 11, 30, 13, 5);
        assert_eq!(lines(&c).0, "۱۳:۰۵");
        let c = rtbcore::datetime::clock_text(2026, 11, 30, 0, 0);
        assert_eq!(lines(&c).0, "۰۰:۰۰");
        let c = rtbcore::datetime::clock_text(2026, 11, 30, 23, 59);
        assert_eq!(lines(&c).0, "۲۳:۵۹");
        // Nowruz and the last day of a leap year
        assert_eq!(lines(&rtbcore::datetime::clock_text(2026, 3, 21, 9, 0)).1, "۱۴۰۵/۰۱/۰۱");
        assert_eq!(lines(&rtbcore::datetime::clock_text(2025, 3, 20, 9, 0)).1, "۱۴۰۳/۱۲/۳۰");
        // no Latin digits anywhere
        let (a, b) = lines(&rtbcore::datetime::clock_text(2027, 1, 2, 7, 8));
        assert!(!a.chars().chain(b.chars()).any(|ch| ch.is_ascii_digit()), "{a} {b}");
    }

    #[test]
    fn cover_blends_left_to_right() {
        let c = Cover { left: vec![[0, 0, 0], [10, 10, 10]], right: vec![[100, 50, 0], [10, 10, 10]] };
        let px = c.pixels(3, 2);
        // row 0: black .. (100,50,0); BGRA order
        assert_eq!(&px[0..4], &[0, 0, 0, 255]);
        assert_eq!(&px[4..8], &[0, 25, 50, 255]);
        assert_eq!(&px[8..12], &[0, 50, 100, 255]);
        // row 1: one colour
        assert_eq!(&px[12..16], &[10, 10, 10, 255]);
        assert_eq!(&px[20..24], &[10, 10, 10, 255]);
        // read at another height: stretched, never out of range
        let c = Cover { left: vec![[1, 2, 3]; 48], right: vec![] };
        assert_eq!(c.pixels(2, 72).len(), 2 * 72 * 4);
        assert_eq!(&c.pixels(2, 72)[0..4], &[3, 2, 1, 255]);
    }

    #[test]
    fn text_colour_follows_the_taskbar() {
        // Windows 11 dark taskbar (#202020), light (#F3F3F3), a dark blue accent, a light yellow accent
        assert!(!Cover::plain([0x20, 0x20, 0x20], 48).wants_dark_text());
        assert!(Cover::plain([0xF3, 0xF3, 0xF3], 48).wants_dark_text());
        assert!(!Cover::plain([0x00, 0x3E, 0x92], 48).wants_dark_text());
        assert!(Cover::plain([0xF2, 0xD7, 0x6B], 48).wants_dark_text());
        assert_eq!(look(true).text.3 < 1.0, true);
        assert_eq!(look(false).text, C(1.0, 1.0, 1.0, 1.0));
    }

    #[test]
    fn lines_sit_where_windows_puts_them() {
        // his PC: a 70 x 48 clock; Windows' time text at y 7..23, date at 23..39, 4 px in from the left, 3 from the right
        let (t, d) = text_rects(70.0, 48.0, 1.0);
        assert_eq!((t.x, t.y, t.w, t.h), (4.0, 7.0, 63.0, 16.0));
        assert_eq!((d.y, d.h), (23.0, 16.0));
        // 150 %: a 72 px taskbar
        let (t, d) = text_rects(105.0, 72.0, 1.5);
        assert_eq!((t.y, t.h, d.y), (10.0, 24.0, 34.0));
        assert_eq!(t.b(), d.y);
        let p = plate_rect(70.0, 48.0, 1.0);
        assert_eq!((p.y, p.h), (4.0, 40.0));
    }
}
