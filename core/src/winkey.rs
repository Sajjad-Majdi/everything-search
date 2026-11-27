//! Win key: pressed and released alone, it opens our launcher instead of Start. Win + any other key stays
//! Windows' own (Win+E, Win+D, Win+Shift+S ...). Approach from Win Tools' winkey.rs: a WH_KEYBOARD_LL hook that
//! only watches; when Win is let go alone, a harmless key (0xE8) is sent first so Windows does not open Start.
//!
//! SAFETY: the hook is installed only by the bar when started with `--win-key` (never by tests or probes). The
//! decision logic is a pure state machine (`WinKey`), tested on its own.
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Default, Debug)]
pub struct WinKey {
    down: bool,
    other: bool,
}

#[derive(Debug, PartialEq)]
pub enum Decision {
    /// let the key through untouched
    Pass,
    /// Win was released alone: mask Start, let the release through, open the launcher
    OpenLauncher,
}

impl WinKey {
    /// One key event (virtual key, down?, injected?).
    pub fn feed(&mut self, vk: u32, down: bool, injected: bool) -> Decision {
        let is_win = vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32;
        if injected {
            return Decision::Pass;
        }
        if is_win {
            if down {
                if !self.down {
                    self.down = true;
                    self.other = false;
                }
                return Decision::Pass;
            }
            let alone = self.down && !self.other;
            self.down = false;
            return if alone { Decision::OpenLauncher } else { Decision::Pass };
        }
        if self.down && down {
            self.other = true;
        }
        Decision::Pass
    }
}

static STATE: Mutex<WinKey> = Mutex::new(WinKey { down: false, other: false });
static TARGET: AtomicIsize = AtomicIsize::new(0);
static MSG: AtomicU32 = AtomicU32::new(0);

fn mask_start() {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let m = wp.0 as u32;
        let down = m == WM_KEYDOWN || m == WM_SYSKEYDOWN;
        let d = STATE.lock().map(|mut s| s.feed(k.vkCode, down, k.flags.0 & LLKHF_INJECTED.0 != 0)).unwrap_or(Decision::Pass);
        if d == Decision::OpenLauncher {
            mask_start();
            let h = HWND(TARGET.load(Ordering::SeqCst) as *mut _);
            unsafe {
                let _ = PostMessageW(Some(h), MSG.load(Ordering::SeqCst), WPARAM(0), LPARAM(0));
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// Install the hook on this thread (it must pump messages); `msg` is posted to `target` when Win is tapped alone.
pub fn install(target: HWND, msg: u32) -> Option<HHOOK> {
    TARGET.store(target.0 as isize, Ordering::SeqCst);
    MSG.store(msg, Ordering::SeqCst);
    unsafe {
        let inst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok()?;
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(inst.into()), 0).ok()
    }
}

pub fn uninstall(h: HHOOK) {
    unsafe {
        let _ = UnhookWindowsHookEx(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIN: u32 = 0x5B;
    const E: u32 = 0x45;
    #[test]
    fn win_alone_opens_launcher() {
        let mut w = WinKey::default();
        assert_eq!(w.feed(WIN, true, false), Decision::Pass);
        assert_eq!(w.feed(WIN, true, false), Decision::Pass); // auto-repeat
        assert_eq!(w.feed(WIN, false, false), Decision::OpenLauncher);
    }
    #[test]
    fn win_combos_stay_windows_own() {
        let mut w = WinKey::default();
        w.feed(WIN, true, false);
        w.feed(E, true, false);
        w.feed(E, false, false);
        assert_eq!(w.feed(WIN, false, false), Decision::Pass);
        // next tap alone works again
        w.feed(WIN, true, false);
        assert_eq!(w.feed(WIN, false, false), Decision::OpenLauncher);
    }
    #[test]
    fn injected_keys_are_ignored() {
        let mut w = WinKey::default();
        w.feed(WIN, true, false);
        w.feed(0xE8, true, true); // our own mask key
        assert_eq!(w.feed(WIN, false, false), Decision::OpenLauncher);
        // a key up without a down never opens
        assert_eq!(w.feed(WIN, false, false), Decision::Pass);
    }
}
