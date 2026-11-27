//! Colour tokens: the old Win Tools bar look (light glass, tinted dark) + stronger liquid glass. The accent colour
//! (Windows' accent by default, or the user's pick) tints every surface a little (Sajjad's rule); nothing is pure
//! white or pure black.
use crate::gfx::C;

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub dark: bool,
    pub glass: C,
    pub glass_strong: C,
    pub edge_top: C,
    pub edge_bottom: C,
    pub sheen: C,
    pub text: C,
    pub text2: C,
    pub text3: C,
    pub accent: C,
    pub on_accent: C,
    pub accent_soft: C,
    pub hover: C,
    pub press: C,
    pub line: C,
    pub track: C,
    pub field: C,
    pub field_border: C,
    pub tile: C,
    pub tile_border: C,
    pub ok: C,
    pub warn: C,
    pub danger: C,
    pub net_up: C,
    pub mem: C,
    pub shadow: f32,
    /// opaque fallback when the backdrop blur is off
    pub solid: C,
}

/// A colour of the same lightness pushed toward the accent hue by `k`.
fn tint(base: C, accent: C, k: f32) -> C {
    let a = base.3;
    base.mix(accent.a(a), k).a(a)
}

impl Theme {
    pub fn new(dark: bool, accent: u32) -> Theme {
        let acc = C::hex(accent);
        // the accent as text and controls: lighter in dark mode, deeper in light mode, so it always reads
        let lum = 0.2126 * acc.0 + 0.7152 * acc.1 + 0.0722 * acc.2;
        let accent_c = if dark {
            if lum < 0.55 { acc.mix(C::hex(0xFFFFFF), 0.35) } else { acc }
        } else if lum > 0.45 {
            acc.mix(C::hex(0x000000), 0.35)
        } else {
            acc
        };
        if dark {
            Theme {
                dark,
                glass: tint(C::hex(0x161C24).a(0.52), acc, 0.07),
                glass_strong: tint(C::hex(0x1A2029).a(0.80), acc, 0.07),
                edge_top: C::hex(0xFFFFFF).a(0.26),
                edge_bottom: C::hex(0xFFFFFF).a(0.05),
                sheen: C::hex(0xFFFFFF).a(0.10),
                text: C::hex(0xE8ECF2),
                text2: C::hex(0xA6B0BC),
                text3: C::hex(0x77828F),
                accent: accent_c,
                on_accent: C::hex(0x04141F),
                accent_soft: accent_c.a(0.20),
                hover: C::hex(0xFFFFFF).a(0.08),
                press: C::hex(0xFFFFFF).a(0.04),
                line: C::hex(0xFFFFFF).a(0.10),
                track: C::hex(0xFFFFFF).a(0.16),
                field: C::hex(0x090D12).a(0.40),
                field_border: C::hex(0xFFFFFF).a(0.16),
                tile: C::hex(0xFFFFFF).a(0.06),
                tile_border: C::hex(0xFFFFFF).a(0.09),
                ok: C::hex(0x4FD58A),
                warn: C::hex(0xF2B84B),
                danger: C::hex(0xFF6B6B),
                net_up: C::hex(0xF2B84B),
                mem: C::hex(0xA98BFF),
                shadow: 1.0,
                solid: tint(C::hex(0x1A2029).a(0.95), acc, 0.07),
            }
        } else {
            Theme {
                dark,
                glass: tint(C::hex(0xEDF2F7).a(0.58), acc, 0.06),
                glass_strong: tint(C::hex(0xF1F5F9).a(0.84), acc, 0.06),
                edge_top: C::hex(0xFFFFFF).a(0.85),
                edge_bottom: C::hex(0x12283F).a(0.10),
                sheen: C::hex(0xFFFFFF).a(0.45),
                text: C::hex(0x151B21),
                text2: C::hex(0x4D5966),
                text3: C::hex(0x6C7885),
                accent: accent_c,
                on_accent: C::hex(0xF2F8FD),
                accent_soft: accent_c.a(0.14),
                hover: C::hex(0x0E2238).a(0.07),
                press: C::hex(0x0E2238).a(0.12),
                line: C::hex(0x0E2238).a(0.11),
                track: C::hex(0x0E2238).a(0.18),
                field: C::hex(0xF7FAFC).a(0.70),
                field_border: C::hex(0x0E2238).a(0.20),
                tile: C::hex(0xF7FAFC).a(0.55),
                tile_border: C::hex(0x0E2238).a(0.10),
                ok: C::hex(0x1F8A4C),
                warn: C::hex(0xA86A00),
                danger: C::hex(0xC93636),
                net_up: C::hex(0xB97C0C),
                mem: C::hex(0x7656DA),
                shadow: 0.55,
                solid: tint(C::hex(0xEEF2F6).a(0.96), acc, 0.06),
            }
        }
    }
}
