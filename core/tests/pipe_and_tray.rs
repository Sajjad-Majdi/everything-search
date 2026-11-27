//! Progress pipe (own pipe name, never the real bar's) and the tray icon host (hidden desktop only: no Explorer
//! tray there, nothing on the owner's screen, the real tray is never touched).
use rtbcore::testdesk::{HiddenDesktop, pump_until};
use rtbcore::{progress, tray};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const RTB: &str = env!("CARGO_BIN_EXE_rtb");

#[test]
fn progress_pipe_end_to_end() {
    let pipe = format!("rtb-test-{}", std::process::id());
    unsafe { std::env::set_var("RTB_PIPE", &pipe) };
    let store = Arc::new(Mutex::new(progress::Activities::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let changes = Arc::new(AtomicU32::new(0));
    let (s2, st2, c2) = (store.clone(), stop.clone(), changes.clone());
    let th = std::thread::spawn(move || progress::serve(s2, st2, move || {
        c2.fetch_add(1, Ordering::SeqCst);
    }));
    let run = |args: &[&str]| {
        let out = std::process::Command::new(RTB).args(args).env("RTB_PIPE", &pipe).output().unwrap();
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let r = run(&["progress", "AIVA", "3/10", "--detail", "epoch 3/10"]);
    assert_eq!(r["ok"], true, "{r}");
    run(&["progress", "Backup", "50%"]);
    let r = run(&["fail", "Backup", "--error", "disk full", "--log", "C:\\x.log"]);
    let list = r["activities"].as_array().unwrap();
    assert_eq!(list[0]["name"], "Backup");
    assert_eq!(list[0]["state"], "failed");
    assert_eq!(list[1]["name"], "AIVA");
    assert!((list[1]["value"].as_f64().unwrap() - 0.3).abs() < 1e-9);
    assert_eq!(list[1]["detail"], "epoch 3/10");
    run(&["done", "AIVA"]);
    assert_eq!(changes.load(Ordering::SeqCst), 4);
    {
        let s = store.lock().unwrap();
        assert_eq!(s.list.iter().find(|a| a.name == "AIVA").unwrap().state, progress::State::Done);
    }
    stop.store(true, Ordering::SeqCst);
    progress::wake();
    th.join().unwrap();
    // no bar: the client gives up fast with a clear error
    let t0 = std::time::Instant::now();
    let r = run(&["progress", "X", "0.1"]);
    assert!(r["error"].as_str().unwrap().contains("not running"));
    assert!(t0.elapsed().as_secs_f64() < 5.0);
}

static CLICKS: Mutex<Vec<(usize, isize)>> = Mutex::new(vec![]);
const CB: u32 = WM_APP + 42;

unsafe extern "system" fn client_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == CB {
        CLICKS.lock().unwrap().push((wp.0, lp.0));
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

#[test]
fn tray_host_on_hidden_desktop() {
    let desk = Arc::new(HiddenDesktop::create(&format!("rtb_tray_{}", std::process::id())).unwrap());
    desk.enter().unwrap();
    let changed = Arc::new(AtomicU32::new(0));
    let c2 = changed.clone();
    let host = tray::start(false, move || {
        c2.fetch_add(1, Ordering::SeqCst);
    })
    .unwrap();
    assert!(host != 0);

    // the "app": another thread on the same hidden desktop, calling the real Shell_NotifyIconW
    let d2 = desk.clone();
    let owner = Arc::new(Mutex::new(0isize));
    let o2 = owner.clone();
    let step = Arc::new(AtomicU32::new(0));
    let s2 = step.clone();
    let app = std::thread::spawn(move || unsafe {
        d2.enter().unwrap();
        let cls = windows::core::w!("RtbTrayTestClient");
        let wc = WNDCLASSW { lpfnWndProc: Some(client_proc), lpszClassName: cls, ..Default::default() };
        RegisterClassW(&wc);
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), cls, cls, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
        *o2.lock().unwrap() = h.0 as isize;
        let mut nid = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 7, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: CB, ..Default::default() };
        nid.hIcon = LoadIconW(None, IDI_APPLICATION).unwrap();
        for (i, c) in "Rtb test icon".encode_utf16().enumerate() {
            nid.szTip[i] = c;
        }
        let added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let ver = Shell_NotifyIconW(NIM_SETVERSION, &nid).as_bool();
        s2.store(if added && ver { 1 } else { 99 }, Ordering::SeqCst);
        // wait for the click check, pumping so posted callback messages arrive
        let mut msg = MSG::default();
        while s2.load(Ordering::SeqCst) < 2 {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let mut nid2 = nid;
        nid2.uFlags = NIF_TIP;
        nid2.szTip = [0; 128];
        for (i, c) in "Changed".encode_utf16().enumerate() {
            nid2.szTip[i] = c;
        }
        let modified = Shell_NotifyIconW(NIM_MODIFY, &nid2).as_bool();
        s2.store(if modified { 3 } else { 98 }, Ordering::SeqCst);
        while s2.load(Ordering::SeqCst) < 4 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let deleted = Shell_NotifyIconW(NIM_DELETE, &nid).as_bool();
        s2.store(if deleted { 5 } else { 97 }, Ordering::SeqCst);
        let _ = DestroyWindow(h);
    });

    assert!(pump_until(5000, || step.load(Ordering::SeqCst) != 0));
    assert_eq!(step.load(Ordering::SeqCst), 1, "Shell_NotifyIcon add / set version did not reach the host");
    let icons = tray::icons();
    assert_eq!(icons.len(), 1);
    let ic = &icons[0];
    assert_eq!(ic.tip, "Rtb test icon");
    assert_eq!(ic.uid, 7);
    assert_eq!(ic.version, 4);
    assert!(ic.icon != 0);
    assert_eq!(ic.owner, *owner.lock().unwrap());
    let img = rtbcore::icons::hicon_to_image(HICON(ic.icon as *mut _), 16).unwrap();
    assert!(img.opaque_pixels() > 20);

    // a left click goes back as version-4 callbacks (anchor in wParam, event | id<<16 in lParam)
    tray::click(ic.owner, 7, tray::Click::Left, 100, 200).unwrap();
    assert!(pump_until(3000, || CLICKS.lock().unwrap().len() >= 3));
    let clicks = CLICKS.lock().unwrap().clone();
    assert_eq!(clicks[1], ((200usize << 16) | 100, ((7isize) << 16) | WM_LBUTTONUP as isize));
    step.store(2, Ordering::SeqCst);

    assert!(pump_until(5000, || step.load(Ordering::SeqCst) >= 3));
    assert_eq!(step.load(Ordering::SeqCst), 3);
    assert_eq!(tray::icons()[0].tip, "Changed");
    step.store(4, Ordering::SeqCst);
    assert!(pump_until(5000, || step.load(Ordering::SeqCst) >= 5));
    assert_eq!(step.load(Ordering::SeqCst), 5);
    assert!(tray::icons().is_empty());
    assert!(changed.load(Ordering::SeqCst) >= 4);
    app.join().unwrap();
    tray::stop();
}
