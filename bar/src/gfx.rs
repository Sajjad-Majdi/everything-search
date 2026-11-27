//! Direct2D / DirectWrite drawing for the bar: one D3D11 + D2D device, a device context per target (a window's
//! DirectComposition swap chain, or an offscreen bitmap for screenshots), cached text formats, Vazirmatn for
//! Persian (bundled, from Win Tools), Segoe Fluent Icons for glyphs. Units are physical pixels (DPI 96 on the
//! context); layout multiplies by the monitor scale itself.
use rtbcore::util::wide;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCWSTR};
use windows_numerics::{Matrix3x2, Vector2};

static VAZIR: &[u8] = include_bytes!("../assets/Vazirmatn-Regular.ttf");

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct C(pub f32, pub f32, pub f32, pub f32);

impl C {
    pub const fn hex(v: u32) -> C {
        C(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0)
    }
    pub const fn a(self, a: f32) -> C {
        C(self.0, self.1, self.2, a)
    }
    pub fn mix(self, o: C, t: f32) -> C {
        C(self.0 + (o.0 - self.0) * t, self.1 + (o.1 - self.1) * t, self.2 + (o.2 - self.2) * t, self.3 + (o.3 - self.3) * t)
    }
    fn d2(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl R {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> R {
        R { x, y, w, h }
    }
    pub fn r(&self) -> f32 {
        self.x + self.w
    }
    pub fn b(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.r() && y >= self.y && y < self.b()
    }
    pub fn inset(&self, dx: f32, dy: f32) -> R {
        R::new(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }
    pub fn d2(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    Ui,
    Display,
    Icon,
    Fa,
}

/// The shared device (one per process).
pub struct Dev {
    pub d2: ID2D1Factory1,
    pub dw: IDWriteFactory,
    pub d3d: ID3D11Device,
    pub d2dev: ID2D1Device,
    pub dxgi: IDXGIDevice,
    pub icon_family: String,
    fa: RefCell<Option<IDWriteFontCollection>>,
}

impl Dev {
    pub fn new() -> windows::core::Result<Dev> {
        unsafe {
            let d2: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, Some(&D2D1_FACTORY_OPTIONS::default()))?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut dev: Option<ID3D11Device> = None;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let hw = D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, None);
            if hw.is_err() || dev.is_none() {
                D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, None)?;
            }
            let d3d = dev.ok_or_else(|| windows::core::Error::from_hresult(windows::core::HRESULT(0x80004005u32 as i32)))?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let d2dev = d2.CreateDevice(&dxgi)?;
            let has = |name: &str| -> bool {
                let mut coll = None;
                if dw.GetSystemFontCollection(&mut coll, false).is_err() {
                    return false;
                }
                let Some(c) = coll else { return false };
                let w = wide(name);
                let mut idx = 0u32;
                let mut exists = windows::core::BOOL(0);
                c.FindFamilyName(PCWSTR(w.as_ptr()), &mut idx, &mut exists).is_ok() && exists.as_bool()
            };
            let icon_family = if has("Segoe Fluent Icons") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" }.to_string();
            Ok(Dev { d2, dw, d3d, d2dev, dxgi, icon_family, fa: RefCell::new(None) })
        }
    }

    fn fa_collection(&self) -> Option<IDWriteFontCollection> {
        if let Some(c) = self.fa.borrow().as_ref() {
            return Some(c.clone());
        }
        unsafe {
            let f5: IDWriteFactory5 = self.dw.cast().ok()?;
            let loader = f5.CreateInMemoryFontFileLoader().ok()?;
            f5.RegisterFontFileLoader(&loader).ok()?;
            let file = loader.CreateInMemoryFontFileReference(&f5, VAZIR.as_ptr() as *const _, VAZIR.len() as u32, None).ok()?;
            let b: IDWriteFontSetBuilder1 = f5.CreateFontSetBuilder().ok()?.cast().ok()?;
            b.AddFontFile(&file).ok()?;
            let set = b.CreateFontSet().ok()?;
            let coll = f5.CreateFontCollectionFromFontSet(&set).ok()?.cast::<IDWriteFontCollection>().ok()?;
            *self.fa.borrow_mut() = Some(coll.clone());
            Some(coll)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FmtKey(Font, u32, u32, Align, bool);

/// A drawing surface: a device context + one brush + text format cache.
pub struct Canvas<'a> {
    pub dev: &'a Dev,
    pub dc: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    formats: RefCell<HashMap<FmtKey, IDWriteTextFormat>>,
}

pub fn is_rtl_text(s: &str) -> bool {
    s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| ('\u{0590}'..='\u{08FF}').contains(&c) || ('\u{FB1D}'..='\u{FEFF}').contains(&c))
}

impl<'a> Canvas<'a> {
    pub fn new(dev: &'a Dev) -> windows::core::Result<Canvas<'a>> {
        unsafe {
            let dc = dev.d2dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetDpi(96.0, 96.0);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = dc.CreateSolidColorBrush(&C(0.0, 0.0, 0.0, 1.0).d2(), None)?;
            Ok(Canvas { dev, dc, brush, formats: RefCell::new(HashMap::new()) })
        }
    }

    fn b(&self, c: C) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c.d2()) };
        &self.brush
    }

    /// Draw everything shifted by (dx, dy): panels keep monitor coordinates in a window of their own size.
    pub fn offset(&self, dx: f32, dy: f32) {
        unsafe { self.dc.SetTransform(&Matrix3x2::translation(dx, dy)) };
    }

    pub fn clear(&self, c: C) {
        unsafe { self.dc.Clear(Some(&c.d2())) };
    }

    pub fn fill(&self, r: R, c: C) {
        if c.3 > 0.0 {
            unsafe { self.dc.FillRectangle(&r.d2(), self.b(c)) };
        }
    }

    pub fn fill_round(&self, r: R, rad: f32, c: C) {
        if c.3 <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let rad = rad.min(r.h / 2.0).min(r.w / 2.0);
        unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }, self.b(c)) };
    }

    pub fn stroke_round(&self, r: R, rad: f32, c: C, w: f32) {
        if c.3 <= 0.0 {
            return;
        }
        let r = r.inset(w / 2.0, w / 2.0);
        let rad = (rad - w / 2.0).max(0.0).min(r.h / 2.0).min(r.w / 2.0);
        unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }, self.b(c), w, None) };
    }

    /// Vertical gradient brush fill of a rounded rect (top colour -> bottom colour, ending at `stop` of the height).
    pub fn fill_round_vgrad(&self, r: R, rad: f32, top: C, bottom: C, stop: f32) {
        unsafe {
            let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: top.d2() }, D2D1_GRADIENT_STOP { position: stop.clamp(0.01, 1.0), color: bottom.d2() }];
            let Ok(coll) = self.dc.CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_STRAIGHT) else { return };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: r.x, Y: r.y }, endPoint: Vector2 { X: r.x, Y: r.b() } };
            let Ok(br) = self.dc.CreateLinearGradientBrush(&props, None, &coll) else { return };
            let rad = rad.min(r.h / 2.0).min(r.w / 2.0);
            self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }, &br);
        }
    }

    /// A rounded outline whose colour runs from `top` to `bottom` (the light edge of liquid glass).
    pub fn stroke_round_vgrad(&self, r: R, rad: f32, top: C, bottom: C, w: f32) {
        unsafe {
            let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: top.d2() }, D2D1_GRADIENT_STOP { position: 1.0, color: bottom.d2() }];
            let Ok(coll) = self.dc.CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_STRAIGHT) else { return };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: r.x, Y: r.y }, endPoint: Vector2 { X: r.x, Y: r.b() } };
            let Ok(br) = self.dc.CreateLinearGradientBrush(&props, None, &coll) else { return };
            let r = r.inset(w / 2.0, w / 2.0);
            let rad = (rad - w / 2.0).max(0.0).min(r.h / 2.0).min(r.w / 2.0);
            self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }, &br, w, None);
        }
    }

    /// Soft shadow under a rounded shape (widening translucent layers; no blur effect needed).
    pub fn shadow(&self, r: R, rad: f32, dy: f32, spread: f32, alpha: f32) {
        let n = 10;
        for i in (0..n).rev() {
            let t = (i + 1) as f32 / n as f32;
            let e = spread * t;
            let rr = R::new(r.x - e, r.y - e * 0.5 + dy, r.w + e * 2.0, r.h + e * 1.6);
            self.fill_round(rr, rad + e, C(0.02, 0.04, 0.08, alpha * 0.22 * (1.0 - t) * (1.0 - t)));
        }
    }

    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: C, w: f32) {
        unsafe { self.dc.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, self.b(c), w, None) };
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, c: C, fill: bool, w: f32) {
        let e = D2D1_ELLIPSE { point: Vector2 { X: cx, Y: cy }, radiusX: r, radiusY: r };
        unsafe {
            if fill {
                self.dc.FillEllipse(&e, self.b(c));
            } else {
                self.dc.DrawEllipse(&e, self.b(c), w, None);
            }
        }
    }

    /// An arc ring from angle 0 (top) clockwise to `t` (0..1) of the circle.
    pub fn ring(&self, cx: f32, cy: f32, r: f32, t: f32, c: C, w: f32) {
        let t = t.clamp(0.0, 1.0);
        if t >= 0.999 {
            self.circle(cx, cy, r, c, false, w);
            return;
        }
        if t <= 0.0 {
            return;
        }
        unsafe {
            let Ok(path) = self.dev.d2.CreatePathGeometry() else { return };
            let Ok(sink) = path.Open() else { return };
            let a = t * std::f32::consts::TAU;
            sink.BeginFigure(Vector2 { X: cx, Y: cy - r }, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { X: cx + r * a.sin(), Y: cy - r * a.cos() },
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if t > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            self.dc.DrawGeometry(&path, self.b(c), w, None);
        }
    }

    /// Polyline (meter graph).
    pub fn polyline(&self, pts: &[(f32, f32)], c: C, w: f32) {
        if pts.len() < 2 {
            return;
        }
        unsafe {
            let Ok(path) = self.dev.d2.CreatePathGeometry() else { return };
            let Ok(sink) = path.Open() else { return };
            sink.BeginFigure(Vector2 { X: pts[0].0, Y: pts[0].1 }, D2D1_FIGURE_BEGIN_HOLLOW);
            for p in &pts[1..] {
                sink.AddLine(Vector2 { X: p.0, Y: p.1 });
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            self.dc.DrawGeometry(&path, self.b(c), w, None);
        }
    }

    pub fn clip_round(&self, r: R, rad: f32) -> bool {
        unsafe {
            let Ok(g) = self.dev.d2.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: rad, radiusY: rad }) else { return false };
            let params = D2D1_LAYER_PARAMETERS {
                contentBounds: r.d2(),
                geometricMask: std::mem::ManuallyDrop::new(Some(g.cast().unwrap())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            let rt: &ID2D1RenderTarget = &self.dc;
            rt.PushLayer(&params, None);
            true
        }
    }

    /// Draw what follows at `opacity` (fade in); undo with pop_layer.
    pub fn push_opacity(&self, r: R, opacity: f32) -> bool {
        unsafe {
            let params = D2D1_LAYER_PARAMETERS {
                contentBounds: r.d2(),
                geometricMask: std::mem::ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: opacity.clamp(0.0, 1.0),
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            let rt: &ID2D1RenderTarget = &self.dc;
            rt.PushLayer(&params, None);
        }
        true
    }

    pub fn pop_layer(&self) {
        unsafe { self.dc.PopLayer() };
    }

    pub fn clip(&self, r: R) {
        unsafe { self.dc.PushAxisAlignedClip(&r.d2(), D2D1_ANTIALIAS_MODE_ALIASED) };
    }

    pub fn unclip(&self) {
        unsafe { self.dc.PopAxisAlignedClip() };
    }

    fn format(&self, font: Font, size: f32, weight: u32, align: Align, rtl: bool) -> Option<IDWriteTextFormat> {
        let key = FmtKey(font, (size * 10.0) as u32, weight, align, rtl);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Some(f.clone());
        }
        let coll = if font == Font::Fa { self.dev.fa_collection() } else { None };
        let family = match font {
            Font::Ui => "Segoe UI Variable Text".to_string(),
            Font::Display => "Segoe UI Variable Display".to_string(),
            Font::Icon => self.dev.icon_family.clone(),
            Font::Fa => if coll.is_some() { "Vazirmatn" } else { "Segoe UI" }.to_string(),
        };
        let fam = wide(&family);
        let loc = wide(if font == Font::Fa { "fa-IR" } else { "en-us" });
        unsafe {
            let f = self.dev.dw.CreateTextFormat(PCWSTR(fam.as_ptr()), coll.as_ref(), DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, PCWSTR(loc.as_ptr())).ok()?;
            if rtl {
                let _ = f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
            }
            let _ = f.SetTextAlignment(match (align, rtl) {
                (Align::Left, false) | (Align::Right, true) => DWRITE_TEXT_ALIGNMENT_LEADING,
                (Align::Center, _) => DWRITE_TEXT_ALIGNMENT_CENTER,
                _ => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            if let Ok(sign) = self.dev.dw.CreateEllipsisTrimmingSign(&f) {
                let _ = f.SetTrimming(&trim, &sign);
            }
            self.formats.borrow_mut().insert(key, f.clone());
            Some(f)
        }
    }

    /// One line of text, centred vertically in `r`, trimmed with an ellipsis. Persian text gets Vazirmatn, RTL
    /// reading order and a taller box so dots never clip.
    pub fn text(&self, s: &str, r: R, size: f32, weight: u32, align: Align, c: C) {
        if s.is_empty() || r.w <= 1.0 || c.3 <= 0.0 {
            return;
        }
        let rtl = is_rtl_text(s);
        let font = if rtl { Font::Fa } else { Font::Ui };
        self.text_font(s, r, font, size, weight, align, c, rtl);
    }

    /// Text that may mix Persian and Latin but keeps left-to-right reading (dates, numbers): Vazirmatn when it
    /// holds Persian letters or digits.
    pub fn text_mixed(&self, s: &str, r: R, size: f32, weight: u32, align: Align, c: C) {
        let fa = s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
        self.text_font(s, r, if fa { Font::Fa } else { Font::Ui }, size, weight, align, c, false);
    }

    pub fn text_font(&self, s: &str, r: R, font: Font, size: f32, weight: u32, align: Align, c: C, rtl: bool) {
        let Some(f) = self.format(font, size, weight, align, rtl) else { return };
        let w: Vec<u16> = s.encode_utf16().collect();
        // a little room above and below so Persian dots and descenders are never cut
        let rr = R::new(r.x, r.y - size * 0.3, r.w, r.h + size * 0.6);
        unsafe { self.dc.DrawText(&w, &f, &rr.d2(), self.b(c), D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL) };
    }

    /// Width of a text run.
    pub fn measure(&self, s: &str, size: f32, weight: u32) -> f32 {
        let rtl = is_rtl_text(s);
        let fa = s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
        let Some(f) = self.format(if fa { Font::Fa } else { Font::Ui }, size, weight, Align::Left, rtl) else { return 0.0 };
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Ok(l) = self.dev.dw.CreateTextLayout(&w, &f, 10000.0, 1000.0) else { return 0.0 };
            let mut m = DWRITE_TEXT_METRICS::default();
            if l.GetMetrics(&mut m).is_ok() { m.widthIncludingTrailingWhitespace } else { 0.0 }
        }
    }

    /// Text with some characters coloured (search matches), left aligned.
    pub fn text_marked(&self, s: &str, r: R, size: f32, weight: u32, c: C, mark: C, marked: &[usize]) {
        let rtl = is_rtl_text(s);
        let font = if rtl { Font::Fa } else { Font::Ui };
        let Some(f) = self.format(font, size, weight, Align::Left, rtl) else { return };
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Ok(l) = self.dev.dw.CreateTextLayout(&w, &f, r.w.max(1.0), r.h + size * 0.6) else { return };
            if !marked.is_empty() {
                // char index -> UTF-16 range
                let mut starts = vec![];
                let mut u = 0u32;
                for ch in s.chars() {
                    starts.push((u, ch.len_utf16() as u32));
                    u += ch.len_utf16() as u32;
                }
                let Ok(mb) = self.dc.CreateSolidColorBrush(&mark.d2(), None) else { return };
                for &i in marked {
                    if let Some((st, n)) = starts.get(i) {
                        let range = DWRITE_TEXT_RANGE { startPosition: *st, length: *n };
                        let _ = l.SetDrawingEffect(&mb, range);
                        let _ = l.SetFontWeight(DWRITE_FONT_WEIGHT((weight + 100).min(900) as i32), range);
                    }
                }
            }
            self.dc.DrawTextLayout(Vector2 { X: r.x, Y: r.y - size * 0.3 }, &l, self.b(c), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }

    /// A Segoe Fluent Icons glyph centred in `r`.
    pub fn glyph(&self, code: u32, r: R, size: f32, c: C) {
        let s: String = char::from_u32(code).map(|c| c.to_string()).unwrap_or_default();
        let Some(f) = self.format(Font::Icon, size, 400, Align::Center, false) else { return };
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe { self.dc.DrawText(&w, &f, &r.d2(), self.b(c), D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL) };
    }

    /// A straight-alpha BGRA image as a premultiplied D2D bitmap.
    pub fn make_bitmap(&self, w: u32, h: u32, bgra: &[u8]) -> Option<ID2D1Bitmap> {
        let mut px = bgra.to_vec();
        for p in px.chunks_exact_mut(4) {
            let a = p[3] as u32;
            for c in 0..3 {
                p[c] = ((p[c] as u32 * a + 127) / 255) as u8;
            }
        }
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
        let rt: &ID2D1RenderTarget = &self.dc;
        unsafe { rt.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as *const _), w * 4, &props).ok() }
    }

    pub fn bitmap(&self, bmp: &ID2D1Bitmap, r: R, opacity: f32) {
        let rt: &ID2D1RenderTarget = &self.dc;
        unsafe { rt.DrawBitmap(bmp, Some(&r.d2()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
    }

    /// Cover `r` with the bitmap (crop to fill, like CSS background-size: cover).
    pub fn bitmap_cover(&self, bmp: &ID2D1Bitmap, r: R) {
        unsafe {
            let s = bmp.GetSize();
            let k = (r.w / s.width).max(r.h / s.height);
            let (sw, sh) = (r.w / k, r.h / k);
            let src = D2D_RECT_F { left: (s.width - sw) / 2.0, top: (s.height - sh) / 2.0, right: (s.width + sw) / 2.0, bottom: (s.height + sh) / 2.0 };
            let rt: &ID2D1RenderTarget = &self.dc;
            rt.DrawBitmap(bmp, Some(&r.d2()), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, Some(&src));
        }
    }

    /// Gaussian blur of a bitmap drawn at (0,0) (screenshot glass: the backdrop under the islands).
    pub fn blurred(&self, img: &ID2D1Bitmap, sigma: f32) -> Option<ID2D1Image> {
        unsafe {
            let fx = self.dc.CreateEffect(&CLSID_D2D1GaussianBlur).ok()?;
            fx.SetInput(0, img, true);
            fx.SetValue(D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &sigma.to_le_bytes()).ok()?;
            let border = 1u32; // D2D1_BORDER_MODE_HARD: no dark fringe at the edges
            fx.SetValue(1, D2D1_PROPERTY_TYPE_ENUM, &border.to_le_bytes()).ok()?;
            fx.GetOutput().ok()
        }
    }

    pub fn draw_image(&self, img: &ID2D1Image) {
        unsafe { self.dc.DrawImage(img, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER) };
    }
}

// ---------------------------------------------------------------------------------------------------------------
// targets

/// An offscreen target for screenshots: draw, then `read()` the pixels.
pub struct Offscreen {
    pub target: ID2D1Bitmap1,
    pub w: u32,
    pub h: u32,
}

impl Offscreen {
    pub fn new(cv: &Canvas, w: u32, h: u32) -> windows::core::Result<Offscreen> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let target = cv.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &props)?;
            cv.dc.SetTarget(&target);
            Ok(Offscreen { target, w, h })
        }
    }

    /// Straight-alpha BGRA pixels.
    pub fn read(&self, cv: &Canvas) -> windows::core::Result<Vec<u8>> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let cpu = cv.dc.CreateBitmap(D2D_SIZE_U { width: self.w, height: self.h }, None, 0, &props)?;
            cpu.CopyFromBitmap(None, &self.target, None)?;
            let m = cpu.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = vec![0u8; (self.w * self.h * 4) as usize];
            for y in 0..self.h as usize {
                let src = std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), self.w as usize * 4);
                out[y * self.w as usize * 4..(y + 1) * self.w as usize * 4].copy_from_slice(src);
            }
            cpu.Unmap()?;
            for p in out.chunks_exact_mut(4) {
                let a = p[3] as u32;
                if a > 0 && a < 255 {
                    for c in 0..3 {
                        p[c] = ((p[c] as u32 * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
            Ok(out)
        }
    }
}

/// A window's DirectComposition swap chain (premultiplied alpha: transparent where nothing is drawn).
pub struct Swap {
    swap: IDXGISwapChain1,
    _dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    pub size: (u32, u32),
}

impl Swap {
    pub fn new(dev: &Dev, cv: &Canvas, hwnd: HWND, w: u32, h: u32) -> windows::core::Result<Swap> {
        unsafe {
            let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForComposition(&dev.d3d, &desc, None)?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dev.dxgi)?;
            let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;
            let s = Swap { swap, _dcomp: dcomp, _target: target, _visual: visual, size: (w.max(1), h.max(1)) };
            s.bind(cv)?;
            Ok(s)
        }
    }

    fn bind(&self, cv: &Canvas) -> windows::core::Result<()> {
        unsafe {
            let surf: IDXGISurface = self.swap.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = cv.dc.CreateBitmapFromDxgiSurface(&surf, Some(&props))?;
            cv.dc.SetTarget(&bmp);
            Ok(())
        }
    }

    pub fn resize(&mut self, cv: &Canvas, w: u32, h: u32) -> windows::core::Result<()> {
        if (w.max(1), h.max(1)) == self.size {
            return Ok(());
        }
        unsafe {
            cv.dc.SetTarget(None);
            self.swap.ResizeBuffers(0, w.max(1), h.max(1), DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
        }
        self.size = (w.max(1), h.max(1));
        self.bind(cv)
    }

    /// Show the frame (D3D11 keeps buffer 0 pointing at the current back buffer, so the binding stays valid).
    pub fn present(&self) {
        unsafe {
            let _ = self.swap.Present(1, DXGI_PRESENT(0));
        }
    }
}
