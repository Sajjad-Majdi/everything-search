//! Win+F for Rust Seek & Date: opens our search page instead of Windows' Feedback Hub. Only that one combo is taken:
//! Win alone (Start), every other Win combo and F without Win stay Windows' own.
//!
//! A WH_KEYBOARD_LL hook on its own thread. The F key of Win+F is eaten (down, its repeats and its up), so Windows
//! never sees it; it would then take the later Win release as "Win alone" and open Start, so a harmless key (0xE8)
//! is sent right away, as in winkey.rs.
//!
//! SAFETY: installed only when the app is started with `--win-f` (the autostart value has it; tests never pass
//! it). The decision is a pure state machine (`WinF`), tested on its own.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const VK_F: u32 = 0x46;

/// The modifier keys held at a key event (besides Win).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Default, Debug)]
pub struct WinF {
    /// a Win key is down (seen by this hook)
    win: bool,
    /// the F of a Win+F was eaten: its repeats and its release are eaten too
    eaten: bool,
}

#[derive(Debug, PartialEq)]
pub enum Act {
    /// let the key through untouched
    Pass,
    /// eat the key (a repeat or the release of an eaten F)
    Eat,
    /// Win+F: eat it, mask Start and open our search
    Open,
}

impl WinF {
    /// One key event: virtual key, down?, sent by a program?, the other modifiers held, and whether Windows says a
    /// Win key is down right now (a Win release lost at Win+L must never turn a plain F into our search).
    pub fn feed(&mut self, vk: u32, down: bool, injected: bool, mods: Mods, win_now: bool) -> Act {
        let is_win = vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32;
        if is_win && !injected {
            self.win = down;
            return Act::Pass;
        }
        if vk != VK_F {
            return Act::Pass;
        }
        if !down {
            if self.eaten {
                self.eaten = false;
                return Act::Eat;
            }
            return Act::Pass;
        }
        // a held F repeats its down: one search per press
        if self.eaten {
            return Act::Eat;
        }
        if injected || !(self.win && win_now) || mods.ctrl || mods.shift || mods.alt {
            return Act::Pass;
        }
        self.eaten = true;
        Act::Open
    }
}

static STATE: Mutex<WinF> = Mutex::new(WinF { win: false, eaten: false });
static TARGET: AtomicIsize = AtomicIsize::new(0);
static MSG: AtomicU32 = AtomicU32::new(0);
/// Off while Rust Taskbar runs (then this app stays out of the way and Win+F is Windows' own again).
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Turn the combo off or on (the hook stays installed).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
}

fn mask_start() {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

fn held(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let m = wp.0 as u32;
        let down = m == WM_KEYDOWN || m == WM_SYSKEYDOWN;
        let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
        // the modifier state is read only for F (every other key costs nothing here)
        let (mods, win_now) = if k.vkCode == VK_F && ENABLED.load(Ordering::SeqCst) {
            (Mods { ctrl: held(VK_CONTROL), shift: held(VK_SHIFT), alt: held(VK_MENU) }, held(VK_LWIN) || held(VK_RWIN))
        } else {
            (Mods::default(), false)
        };
        let act = STATE.lock().map(|mut s| s.feed(k.vkCode, down, injected, mods, win_now)).unwrap_or(Act::Pass);
        match act {
            Act::Pass => {}
            Act::Eat => return LRESULT(1),
            Act::Open => {
                mask_start();
                let h = HWND(TARGET.load(Ordering::SeqCst) as *mut _);
                unsafe {
                    let _ = PostMessageW(Some(h), MSG.load(Ordering::SeqCst), WPARAM(0), LPARAM(0));
                }
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// The hook on a thread of its own (every key press of every app waits for the hook's thread, so never the UI
/// thread). `msg` is posted to `target` on Win+F. Returns the thread and its id (stop with `stop_thread`).
pub fn start_thread(target: HWND, msg: u32) -> Option<(std::thread::JoinHandle<()>, u32)> {
    TARGET.store(target.0 as isize, Ordering::SeqCst);
    MSG.store(msg, Ordering::SeqCst);
    let (tx, rx) = std::sync::mpsc::channel();
    let t = std::thread::spawn(move || {
        let tid = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        let hook = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok().and_then(|inst| SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(inst.into()), 0).ok()) };
        let _ = tx.send(hook.is_some().then_some(tid));
        let Some(h) = hook else { return };
        let mut m = MSG::default();
        unsafe {
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let _ = UnhookWindowsHookEx(h);
        }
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
    const RWIN: u32 = 0x5C;
    const F: u32 = 0x46;
    const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };

    #[test]
    fn win_f_opens_search_and_eats_the_f() {
        let mut w = WinF::default();
        assert_eq!(w.feed(WIN, true, false, NONE, true), Act::Pass);
        assert_eq!(w.feed(F, true, false, NONE, true), Act::Open);
        // the held F repeats: eaten, no second search
        assert_eq!(w.feed(F, true, false, NONE, true), Act::Eat);
        assert_eq!(w.feed(F, true, false, NONE, true), Act::Eat);
        assert_eq!(w.feed(F, false, false, NONE, true), Act::Eat);
        // the Win release goes to Windows (our mask key was sent before it: no Start)
        assert_eq!(w.feed(WIN, false, false, NONE, false), Act::Pass);
        // and again with the right Win key
        assert_eq!(w.feed(RWIN, true, false, NONE, true), Act::Pass);
        assert_eq!(w.feed(F, true, false, NONE, true), Act::Open);
        assert_eq!(w.feed(F, false, false, NONE, true), Act::Eat);
        assert_eq!(w.feed(RWIN, false, false, NONE, false), Act::Pass);
    }

    #[test]
    fn win_alone_stays_windows_own() {
        let mut w = WinF::default();
        assert_eq!(w.feed(WIN, true, false, NONE, true), Act::Pass);
        assert_eq!(w.feed(WIN, true, false, NONE, true), Act::Pass); // auto-repeat
        assert_eq!(w.feed(WIN, false, false, NONE, false), Act::Pass);
    }

    #[test]
    fn other_win_combos_stay_windows_own() {
        // Win+E, Win+D, Win+S, Win+R, Win+Tab, Win+Shift+S, Win+Left, Win+V, Win+period, Win+L
        for k in [0x45u32, 0x44, 0x53, 0x52, 0x09, 0xA0, 0x25, 0x56, 0xBE, 0x4C, 0x41] {
            let mut w = WinF::default();
            assert_eq!(w.feed(WIN, true, false, NONE, true), Act::Pass);
            assert_eq!(w.feed(k, true, false, NONE, true), Act::Pass, "{k:#x}");
            assert_eq!(w.feed(k, false, false, NONE, true), Act::Pass, "{k:#x}");
            assert_eq!(w.feed(WIN, false, false, NONE, false), Act::Pass);
        }
        // Win+F with Ctrl (Find computers), Shift or Alt: Windows' own
        for mods in [Mods { ctrl: true, ..NONE }, Mods { shift: true, ..NONE }, Mods { alt: true, ..NONE }] {
            let mut w = WinF::default();
            w.feed(WIN, true, false, NONE, true);
            assert_eq!(w.feed(F, true, false, mods, true), Act::Pass, "{mods:?}");
            assert_eq!(w.feed(F, false, false, mods, true), Act::Pass);
        }
    }

    #[test]
    fn f_without_win_is_typing() {
        let mut w = WinF::default();
        assert_eq!(w.feed(F, true, false, NONE, false), Act::Pass);
        assert_eq!(w.feed(F, false, false, NONE, false), Act::Pass);
        // Win was let go before F
        w.feed(WIN, true, false, NONE, true);
        w.feed(WIN, false, false, NONE, false);
        assert_eq!(w.feed(F, true, false, NONE, false), Act::Pass);
        assert_eq!(w.feed(F, false, false, NONE, false), Act::Pass);
    }

    #[test]
    fn lost_release_and_sent_keys() {
        // Win+L: the Win release never reaches the hook; after unlock a plain F is typing (Windows says no Win is down)
        let mut w = WinF::default();
        w.feed(WIN, true, false, NONE, true);
        assert_eq!(w.feed(F, true, false, NONE, false), Act::Pass);
        assert_eq!(w.feed(F, false, false, NONE, false), Act::Pass);
        // a program's sent F (or a sent Win key) is never ours
        let mut w = WinF::default();
        w.feed(WIN, true, false, NONE, true);
        assert_eq!(w.feed(F, true, true, NONE, true), Act::Pass);
        assert_eq!(w.feed(F, false, true, NONE, true), Act::Pass);
        let mut w = WinF::default();
        w.feed(WIN, true, true, NONE, true);
        assert_eq!(w.feed(F, true, false, NONE, true), Act::Pass);
        // a key up without its down is let through
        let mut w = WinF::default();
        assert_eq!(w.feed(F, false, false, NONE, true), Act::Pass);
    }

    #[test]
    fn f_let_go_after_win() {
        // Win released first, then F: the F release is still eaten (its down was)
        let mut w = WinF::default();
        w.feed(WIN, true, false, NONE, true);
        assert_eq!(w.feed(F, true, false, NONE, true), Act::Open);
        assert_eq!(w.feed(WIN, false, false, NONE, false), Act::Pass);
        assert_eq!(w.feed(F, false, false, NONE, false), Act::Eat);
        // the next F alone is typing again
        assert_eq!(w.feed(F, true, false, NONE, false), Act::Pass);
    }
}
