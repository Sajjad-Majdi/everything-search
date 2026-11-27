//! FA <-> EN keyboard-layout fix for typed search text: «قعسف» typed on the Persian layout meant "rust".
//!
//! Each character is mapped through the key that makes it: with the user's INSTALLED layouts when both a Persian
//! and an English layout are loaded (VkKeyScanExW + ToUnicodeEx, exact for "Persian" and "Persian (Standard)"),
//! else through the built-in table of the Windows "Persian" layout (00000429) and US English.
//!
//! Search rule (plan): use the other-layout text only when the typed text finds nothing and the other one finds
//! something (`should_switch`).
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// US key -> Persian char, Windows "Persian" layout (00000429), unshifted, plus the common shifted letters.
const TABLE: &[(char, char)] = &[
    ('q', 'ض'), ('w', 'ص'), ('e', 'ث'), ('r', 'ق'), ('t', 'ف'), ('y', 'غ'), ('u', 'ع'), ('i', 'ه'), ('o', 'خ'), ('p', 'ح'),
    ('[', 'ج'), (']', 'چ'), ('\\', 'پ'),
    ('a', 'ش'), ('s', 'س'), ('d', 'ی'), ('f', 'ب'), ('g', 'ل'), ('h', 'ا'), ('j', 'ت'), ('k', 'ن'), ('l', 'م'), (';', 'ک'), ('\'', 'گ'),
    ('z', 'ظ'), ('x', 'ط'), ('c', 'ز'), ('v', 'ر'), ('b', 'ذ'), ('n', 'د'), ('m', 'ئ'), (',', 'و'),
    ('H', 'آ'), ('C', 'ژ'), ('?', '؟'),
    ('1', '۱'), ('2', '۲'), ('3', '۳'), ('4', '۴'), ('5', '۵'), ('6', '۶'), ('7', '۷'), ('8', '۸'), ('9', '۹'), ('0', '۰'),
];

/// Other Persian letters seen on common layouts and what they come from on a US key.
const EXTRA_FA: &[(char, char)] = &[
    ('ي', 'd'), // Arabic yeh (Arabic layout / old texts)
    ('ك', ';'), // Arabic kaf
    ('ء', 'M'),
];

pub fn is_persian(s: &str) -> bool {
    s.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{FB50}'..='\u{FDFF}').contains(&c))
}

fn table_fa_to_en(c: char) -> Option<char> {
    TABLE.iter().find(|(_, f)| *f == c).map(|(e, _)| *e).or_else(|| EXTRA_FA.iter().find(|(f, _)| *f == c).map(|(_, e)| *e))
}

fn table_en_to_fa(c: char) -> Option<char> {
    let lc = c.to_ascii_lowercase();
    TABLE.iter().find(|(e, _)| *e == c).or_else(|| TABLE.iter().find(|(e, _)| *e == lc)).map(|(_, f)| *f)
}

/// The text as if typed on the other layout, with the built-in table. Characters with no key stay as they are
/// (spaces, digits typed as ASCII, etc.).
pub fn convert_table(s: &str) -> String {
    let s = &caps_fix(s);
    if is_persian(s) {
        s.chars().map(|c| table_fa_to_en(c).unwrap_or(c)).collect()
    } else {
        s.chars().map(|c| table_en_to_fa(c).unwrap_or(c)).collect()
    }
}

/// Caps Lock left on: an all-capitals text is read as lower case (Shift+H would give آ).
fn caps_fix(s: &str) -> String {
    let letters = s.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if letters >= 2 && !s.chars().any(|c| c.is_ascii_lowercase()) { s.to_ascii_lowercase() } else { s.to_string() }
}

/// Installed layouts: (first Persian HKL, first English HKL).
pub fn installed() -> (Option<HKL>, Option<HKL>) {
    let mut v = vec![HKL::default(); 32];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut v)) } as usize;
    let lang = |h: &HKL| (h.0 as usize & 0xFFFF) as u16;
    let fa = v[..n].iter().find(|h| lang(h) & 0x3FF == 0x29).copied(); // LANG_PERSIAN
    let en = v[..n].iter().find(|h| lang(h) & 0x3FF == 0x09).copied(); // LANG_ENGLISH
    (fa, en)
}

fn map_char(c: char, from: HKL, to: HKL) -> Option<char> {
    if c.len_utf16() != 1 {
        return None;
    }
    unsafe {
        let r = VkKeyScanExW(c as u16, from);
        if r == -1 {
            return None;
        }
        let vk = (r & 0xFF) as u32;
        let shift = (r >> 8) & 0xFF;
        if shift & !1 != 0 {
            return None; // Ctrl / Alt combinations: no plain typing mistake
        }
        let mut state = [0u8; 256];
        if shift & 1 != 0 {
            state[VK_SHIFT.0 as usize] = 0x80;
        }
        let scan = MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC, Some(to));
        let mut out = [0u16; 8];
        // flag 4: do not change the keyboard state (no dead-key side effects; Windows 10 1607+)
        let n = ToUnicodeEx(vk, scan, &state, &mut out, 4, Some(to));
        if n == 1 { char::from_u32(out[0] as u32) } else { None }
    }
}

/// The text as if typed on the other layout: installed layouts when both exist, else the built-in table.
pub fn convert(s: &str) -> String {
    let s = &caps_fix(s);
    let (fa, en) = installed();
    let (Some(fa), Some(en)) = (fa, en) else { return convert_table(s) };
    let (from, to) = if is_persian(s) { (fa, en) } else { (en, fa) };
    s.chars()
        .map(|c| {
            if c == ' ' {
                return c;
            }
            map_char(c, from, to).or_else(|| if is_persian(&c.to_string()) { table_fa_to_en(c) } else { table_en_to_fa(c) }).unwrap_or(c)
        })
        .collect()
}

/// Only when the typed text finds nothing and the other-layout text finds something.
pub fn should_switch(typed_hits: usize, other_hits: usize) -> bool {
    typed_hits == 0 && other_hits > 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persian_to_english() {
        assert_eq!(convert_table("قعسف"), "rust");
        assert_eq!(convert_table("اثممخ"), "hello");
        assert_eq!(convert_table("زاقخئث"), "chrome");
        assert_eq!(convert_table("پ"), "\\");
        assert_eq!(convert_table("حغفاخد"), "python");
        assert_eq!(convert_table("ؤخیث"), "ؤode"); // ؤ has no plain key here: left as it is
    }
    #[test]
    fn english_to_persian() {
        assert_eq!(convert_table("sghl"), "سلام");
        assert_eq!(convert_table("rust"), "قعسف");
        assert_eq!(convert_table("SGHL"), "سلام"); // caps lock on
        assert_eq!(convert_table("hdk"), "این");
    }
    #[test]
    fn round_trip_letters() {
        for w in ["notepad", "word", "excel", "telegram", "settings", "vlc"] {
            assert_eq!(convert_table(&convert_table(w)), w, "{w}");
        }
    }
    #[test]
    fn switch_rule() {
        assert!(should_switch(0, 3));
        assert!(!should_switch(2, 3));
        assert!(!should_switch(0, 0));
    }
    #[test]
    fn installed_layouts_agree_with_table_when_present() {
        // read-only: uses whatever layouts are installed; skips when Persian is not installed
        let (fa, en) = installed();
        if fa.is_some() && en.is_some() {
            assert_eq!(convert("قعسف"), "rust");
            assert_eq!(convert("sghl"), "سلام");
        }
    }
}
