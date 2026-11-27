//! Windows hidden by workspaces come back through the saved list (own test binary: it sets RTB_DATA_DIR).
use rtbcore::testdesk::{HiddenDesktop, pump_until};
use rtbcore::util::wide;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

unsafe extern "system" fn fake_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

fn make_fake(class: &str, rect: (i32, i32, i32, i32)) -> HWND {
    unsafe {
        let cw = wide(class);
        let wc = WNDCLASSW { lpfnWndProc: Some(fake_proc), lpszClassName: PCWSTR(cw.as_ptr()), ..Default::default() };
        RegisterClassW(&wc);
        CreateWindowExW(WS_EX_TOOLWINDOW, PCWSTR(cw.as_ptr()), PCWSTR::null(), WS_POPUP | WS_VISIBLE, rect.0, rect.1, rect.2, rect.3, None, None, None, None).unwrap()
    }
}

fn vis(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() }
}

/// What the guard and restore-taskbar do.
#[test]
fn hidden_workspace_windows_come_back() {
    let data = std::env::temp_dir().join(format!("rtb-test-ws-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&data);
    let desk = HiddenDesktop::create(&format!("rtb_ws_{}", std::process::id())).unwrap();
    desk.enter().unwrap();
    // own process env: set before any thread reads it (this test file's other test sets its own dir later)
    unsafe { std::env::set_var("RTB_DATA_DIR", &data) };
    let a = make_fake(&format!("RtbFakeWsA{}", std::process::id()), (0, 0, 200, 100));
    let b = make_fake(&format!("RtbFakeWsB{}", std::process::id()), (0, 200, 200, 100));
    unsafe {
        let _ = ShowWindow(a, SW_HIDE);
        let _ = ShowWindow(b, SW_HIDE);
    }
    rtbcore::taskbar::save_hidden_windows(&[a.0 as isize, b.0 as isize]);
    // the guard runs this in another thread or process: pump here so the async show lands
    let n = rtbcore::taskbar::show_hidden_windows();
    assert_eq!(n, 2);
    assert!(pump_until(3000, || vis(a) && vis(b)));
    // the list is cleared: a second call shows nothing
    assert_eq!(rtbcore::taskbar::show_hidden_windows(), 0);
    unsafe {
        let _ = DestroyWindow(a);
        let _ = DestroyWindow(b);
    }
    let _ = std::fs::remove_dir_all(&data);
}
