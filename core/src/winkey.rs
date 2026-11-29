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
    /// time (ms) of the last Win key-down
    last: u32,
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
        let t = self.last;
        self.feed_at(vk, down, injected, t)
    }

    /// One key event at time `t` (ms, the hook's own clock). A Win key-down more than a second after the last one
    /// is a new press even when no key-up was seen (Win+L goes to the lock screen and the release is lost; the
    /// next tap used to pass through and open Windows' own Start).
    pub fn feed_at(&mut self, vk: u32, down: bool, injected: bool, t: u32) -> Decision {
        let is_win = vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32;
        if injected {
            // another program's hook ate the real key of a Win combo and sent its own key instead (Rust File
            // Explorer's Win+E helper swallows E and sends 0xE8; Sajjad 2026-11-29: Win+E opened our Start). Any
            // key sent while Win is held makes it a combo. Our own mask key is only sent after Win is let go, or
            // when the press is already a combo, so it never counts wrongly. A sent Win key itself changes nothing.
            if !is_win && down && self.down {
                self.other = true;
            }
            return Decision::Pass;
        }
        if is_win {
            if down {
                if !self.down || t.wrapping_sub(self.last) > 1000 {
                    self.down = true;
                    self.other = false;
                }
                self.last = t;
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

static STATE: Mutex<WinKey> = Mutex::new(WinKey { down: false, other: false, last: 0 });
static TARGET: AtomicIsize = AtomicIsize::new(0);
static MSG: AtomicU32 = AtomicU32::new(0);

fn mask_start() {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Is the desktop (or no window, or our own bar) in front? Then Ctrl+F belongs to no app.
fn desktop_in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};
    let h = unsafe { GetForegroundWindow() };
    if h.0.is_null() {
        return true;
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    is_desktop_class(&class)
}

/// The window classes of the desktop, the Windows taskbar and our own bar.
pub fn is_desktop_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "RustTaskbarBar" | "RustTaskbarMain")
}

/// the key eaten last (Win+S/A/digit), until it goes up
static EATEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let m = wp.0 as u32;
        let down = m == WM_KEYDOWN || m == WM_SYSKEYDOWN;
        let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
        // Win+1..9: the n-th button of OUR bar (Explorer's hidden taskbar would get it otherwise); the key is eaten
        // Win+S: our search (100), Win+A: our Quick Settings (101), Win+1..9: button n
        let ours = match k.vkCode {
            0x31..=0x39 => Some((k.vkCode - 0x30) as usize),
            0x53 => Some(100),
            0x41 => Some(101),
            _ => None,
        };
        // a held key repeats its down: the toggle runs once per press (audit N10)
        if ours.is_some() && !injected {
            if !down && EATEN.load(Ordering::SeqCst) == k.vkCode {
                EATEN.store(0, Ordering::SeqCst);
            } else if down && EATEN.load(Ordering::SeqCst) == k.vkCode {
                return LRESULT(1);
            }
        }
        // Ctrl+F with the desktop (or nothing) in front: our search (100); in any app Ctrl+F stays the app's
        if k.vkCode == 0x46 && !injected {
            if !down && EATEN.load(Ordering::SeqCst) == 0x46 {
                EATEN.store(0, Ordering::SeqCst);
            } else if down && EATEN.load(Ordering::SeqCst) == 0x46 {
                return LRESULT(1);
            } else if down && desktop_in_front() {
                let ctrl = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 };
                let other = unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 || GetAsyncKeyState(VK_MENU.0 as i32) < 0 || GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0 };
                if ctrl && !other {
                    EATEN.store(0x46, Ordering::SeqCst);
                    let h = HWND(TARGET.load(Ordering::SeqCst) as *mut _);
                    unsafe {
                        let _ = PostMessageW(Some(h), MSG.load(Ordering::SeqCst), WPARAM(100), LPARAM(0));
                    }
                    return LRESULT(1);
                }
            }
        }
        if let (true, false, Some(code)) = (down, injected, ours) {
            // Win really held now (a release lost at Win+L must never turn plain digits into bar clicks)
            let win_down = STATE.lock().map(|s| s.down).unwrap_or(false) && unsafe { GetAsyncKeyState(VK_LWIN.0 as i32) < 0 || GetAsyncKeyState(VK_RWIN.0 as i32) < 0 };
            let other_mod = unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 || GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 || GetAsyncKeyState(VK_MENU.0 as i32) < 0 };
            if win_down && !other_mod {
                if let Ok(mut s) = STATE.lock() {
                    s.other = true;
                }
                EATEN.store(k.vkCode, Ordering::SeqCst);
                // Windows never saw this key, so it would take the Win release as "Win alone" and open its Start
                mask_start();
                let h = HWND(TARGET.load(Ordering::SeqCst) as *mut _);
                unsafe {
                    let _ = PostMessageW(Some(h), MSG.load(Ordering::SeqCst), WPARAM(code), LPARAM(0));
                }
                return LRESULT(1);
            }
        }
        let d = STATE.lock().map(|mut s| s.feed_at(k.vkCode, down, injected, k.time)).unwrap_or(Decision::Pass);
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

/// The hook on a thread of its own with its own message loop: every key press of every app waits for the
/// hook's thread, so it must never be the bar's UI thread (a slow call there lagged all typing, and Windows
/// drops a hook that times out). Returns the thread and its id (stop with `stop_thread`).
pub fn start_thread(target: HWND, msg: u32) -> Option<(std::thread::JoinHandle<()>, u32)> {
    let target = target.0 as isize;
    let (tx, rx) = std::sync::mpsc::channel();
    let t = std::thread::spawn(move || {
        let tid = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        let hook = install(HWND(target as *mut _), msg);
        let _ = tx.send(hook.is_some().then_some(tid));
        let Some(h) = hook else { return };
        let mut m = MSG::default();
        unsafe {
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        uninstall(h);
    });
    match rx.recv().ok().flatten() {
        Some(tid) => Some((t, tid)),
        None => {
            let _ = t.join();
            None
        }
    }
}

/// End the hook's thread (the hook goes with it).
pub fn stop_thread(t: std::thread::JoinHandle<()>, tid: u32) {
    unsafe {
        let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
    }
    let _ = t.join();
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
    fn lost_release_does_not_stick() {
        let mut w = WinKey::default();
        // Win+L: the release never comes
        w.feed_at(WIN, true, false, 1000);
        w.feed_at(0x4C, true, false, 1010);
        // after unlock, a plain tap opens ours again
        w.feed_at(WIN, true, false, 60_000);
        assert_eq!(w.feed_at(WIN, false, false, 60_100), Decision::OpenLauncher);
        // held Win (auto-repeat every ~33 ms) is still one press
        w.feed_at(WIN, true, false, 70_000);
        w.feed_at(0x45, true, false, 70_010);
        w.feed_at(WIN, true, false, 70_040);
        assert_eq!(w.feed_at(WIN, false, false, 70_100), Decision::Pass);
    }
    #[test]
    fn injected_keys() {
        let mut w = WinKey::default();
        w.feed(WIN, true, false);
        assert_eq!(w.feed(WIN, false, false), Decision::OpenLauncher);
        // our own mask key comes after the release: the next tap still opens
        w.feed(0xE8, true, true);
        w.feed(0xE8, false, true);
        w.feed(WIN, true, false);
        assert_eq!(w.feed(WIN, false, false), Decision::OpenLauncher);
        // a key up without a down never opens
        assert_eq!(w.feed(WIN, false, false), Decision::Pass);
        // a sent Win key (virtual desktop switch: Ctrl+Win+arrow) is not a press of ours
        w.feed(WIN, true, true);
        assert_eq!(w.feed(WIN, false, true), Decision::Pass);
    }
    #[test]
    fn combo_eaten_by_another_hook() {
        // Rust File Explorer's helper swallows E of Win+E and sends 0xE8 down + up while Win is held
        let mut w = WinKey::default();
        w.feed(WIN, true, false);
        w.feed(0xE8, true, true);
        w.feed(0xE8, false, true);
        assert_eq!(w.feed(WIN, false, false), Decision::Pass);
        // and the next lone tap opens again
        w.feed(WIN, true, false);
        assert_eq!(w.feed(WIN, false, false), Decision::OpenLauncher);
    }
    #[test]
    fn every_win_combo_passes() {
        // Win+E, Win+D, Win+R, Win+Tab, Win+Shift+S, Win+Left, Win+V, Win+period, Win+Ctrl+D
        for keys in [&[0x45u32][..], &[0x44], &[0x52], &[0x09], &[0xA0, 0x53], &[0x25], &[0x56], &[0xBE], &[0xA2, 0x44]] {
            let mut w = WinKey::default();
            w.feed(WIN, true, false);
            for &k in keys {
                w.feed(k, true, false);
            }
            for &k in keys.iter().rev() {
                w.feed(k, false, false);
            }
            assert_eq!(w.feed(WIN, false, false), Decision::Pass, "{keys:?}");
        }
        // Win let go before the other key: still a combo
        let mut w = WinKey::default();
        w.feed(WIN, true, false);
        w.feed(0x45, true, false);
        assert_eq!(w.feed(WIN, false, false), Decision::Pass);
        w.feed(0x45, false, false);
        // the right Win key alone opens like the left one
        w.feed(0x5C, true, false);
        assert_eq!(w.feed(0x5C, false, false), Decision::OpenLauncher);
    }
}

#[cfg(test)]
mod ctrl_f_tests {
    use super::is_desktop_class;
    #[test]
    fn ctrl_f_only_from_the_desktop() {
        assert!(is_desktop_class("Progman") && is_desktop_class("WorkerW") && is_desktop_class("RustTaskbarBar"));
        // an app, and our own open search page, keep their Ctrl+F
        assert!(!is_desktop_class("Chrome_WidgetWin_1") && !is_desktop_class("RustTaskbarPanel") && !is_desktop_class("CabinetWClass"));
    }
}
