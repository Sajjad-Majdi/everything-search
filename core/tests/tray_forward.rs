//! The tray host stands in front of Explorer's taskbar window (same class, first in Z order), so everything
//! that looks the taskbar up with FindWindow("Shell_TrayWnd") reaches the host. Explorer's own touchpad gesture
//! code does that: three fingers down posts 0x579 to it (show desktop) and asks 0x5C6 (is the desktop shown?).
//! The host must hand such messages on to Explorer's window, or the gesture does nothing.
//!
//! Hidden desktop only. "Explorer's taskbar" here is a window of a second process (this test program started
//! again as a helper); the real taskbar is never touched.
use rtbcore::testdesk::{HiddenDesktop, pump_until};
use rtbcore::tray;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const HELPER_ENV: &str = "RTB_TEST_FAKE_EXPLORER_TRAY";
/// Explorer's messages (Windows 11 26200, twinui.pcshell.dll, MultitaskingViewGestureHandler)
const TM_DESKTOP: u32 = 0x579;
const TM_IS_DESKTOP: u32 = 0x5C6;
/// test only: "which WM_COMMAND came last?"
const ASK_COMMAND: u32 = WM_USER + 1;

static LAST_DESKTOP: AtomicUsize = AtomicUsize::new(0);
static LAST_COMMAND: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn fake_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        TM_DESKTOP => {
            LAST_DESKTOP.store(wp.0, Ordering::SeqCst);
            LRESULT(0)
        }
        TM_IS_DESKTOP => LRESULT(0x100 + LAST_DESKTOP.load(Ordering::SeqCst) as isize),
        WM_COMMAND => {
            LAST_COMMAND.store(wp.0, Ordering::SeqCst);
            LRESULT(0)
        }
        ASK_COMMAND => LRESULT(LAST_COMMAND.load(Ordering::SeqCst) as isize),
        WM_CLOSE => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

/// Helper mode (second process): be "Explorer's taskbar window" for up to 30 s. A plain run does nothing.
#[test]
fn fake_explorer_tray() {
    if std::env::var(HELPER_ENV).is_err() {
        return;
    }
    unsafe {
        let wc = WNDCLASSW { lpfnWndProc: Some(fake_proc), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&wc);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("Shell_TrayWnd"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
        let _ = SetPropW(h, w!("TaskbarMonitor"), Some(HANDLE(0x1234 as *mut _)));
        let _ = SetPropW(h, w!("IsAutoHideEnabled"), Some(HANDLE(1 as *mut _)));
        SetTimer(Some(h), 1, 30_000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER {
                break;
            }
            DispatchMessageW(&msg);
        }
    }
}

fn find_tray() -> isize {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.map(|h| h.0 as isize).unwrap_or(0)
}

#[test]
fn taskbar_messages_reach_explorers_window() {
    let desk = Arc::new(HiddenDesktop::create(&format!("rtb_fwd_{}", std::process::id())).unwrap());
    desk.enter().unwrap();
    let exe = std::env::current_exe().unwrap();
    unsafe { std::env::set_var(HELPER_ENV, "1") };
    let (hproc, _pid) = desk.spawn(&format!("\"{}\" fake_explorer_tray --exact --test-threads=1", exe.display())).unwrap();
    unsafe { std::env::remove_var(HELPER_ENV) };
    assert!(pump_until(15_000, || find_tray() != 0), "the helper's taskbar window did not appear");
    let fake = find_tray();

    let host = tray::start(true, || {}).unwrap();
    assert!(host != 0 && host != fake);

    // "Explorer's gesture code": another thread that finds the taskbar by class, as twinui.pcshell.dll does
    let step = Arc::new(AtomicU32::new(0));
    let (s2, d2) = (step.clone(), desk.clone());
    let caller = std::thread::spawn(move || unsafe {
        d2.enter().unwrap();
        let fail = |n: u32| s2.store(100 + n, Ordering::SeqCst);
        let found = find_tray();
        if found != host {
            return fail(1); // the host must be the first Shell_TrayWnd (it takes the tray icon messages)
        }
        let t = HWND(found as *mut _);
        let ask = |m: u32| SendMessageW(t, m, None, None).0;
        let wait = |m: u32, want: isize| {
            let t0 = std::time::Instant::now();
            while t0.elapsed().as_secs() < 5 {
                if ask(m) == want {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            false
        };
        // three fingers down: PostMessage(tray, 0x579, 2, 0), then the state query answers from Explorer
        let _ = PostMessageW(Some(t), TM_DESKTOP, WPARAM(2), LPARAM(0));
        if !wait(TM_IS_DESKTOP, 0x102) {
            return fail(2);
        }
        // three fingers up while the desktop shows: PostMessage(tray, 0x579, 3, 0)
        let _ = PostMessageW(Some(t), TM_DESKTOP, WPARAM(3), LPARAM(0));
        if !wait(TM_IS_DESKTOP, 0x103) {
            return fail(3);
        }
        // "minimize all" of scripts and tools: WM_COMMAND 419, sent
        SendMessageW(t, WM_COMMAND, Some(WPARAM(419)), None);
        if !wait(ASK_COMMAND, 419) {
            return fail(4);
        }
        // sent without waiting
        let _ = SendNotifyMessageW(t, TM_DESKTOP, WPARAM(7), LPARAM(0));
        if !wait(TM_IS_DESKTOP, 0x107) {
            return fail(5);
        }
        // Explorer's values on its window read the same from ours
        if GetPropW(t, w!("TaskbarMonitor")).0 as usize != 0x1234 || GetPropW(t, w!("IsAutoHideEnabled")).0 as usize != 1 {
            return fail(6);
        }
        s2.store(1, Ordering::SeqCst);
    });
    assert!(pump_until(40_000, || step.load(Ordering::SeqCst) != 0), "the caller did not finish");
    let got = step.load(Ordering::SeqCst);
    caller.join().unwrap();
    unsafe {
        let _ = PostMessageW(Some(HWND(fake as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        if WaitForSingleObject(hproc, 5000) != WAIT_OBJECT_0 {
            let _ = TerminateProcess(hproc, 1);
        }
        let _ = CloseHandle(hproc);
    }
    tray::stop();
    assert_eq!(got, 1, "step {} failed: a taskbar message did not get through the tray host to Explorer's window", got.saturating_sub(100));
}
