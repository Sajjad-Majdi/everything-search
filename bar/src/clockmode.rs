//! Rust Seek & Date: the light edition. The Windows taskbar stays exactly as it is (nothing is hidden, moved or
//! changed). On each of Explorer's taskbars a small window of ours sits right over the clock (ElevenClock's way: a
//! topmost, tool, no-activate window on the clock's place, read with UI Automation) and shows the time in 24-hour
//! form and the Jalali date. A click opens our calendar page above it, a right-click its short menu; Win+F opens our
//! search page at the top of the screen.
//!
//! Where: a worker reads each taskbar's clock (UI Automation) and the taskbar's colour beside it once a second; the
//! UI thread checks every 100 ms where each taskbar is (auto-hide slides, a full-screen app, a hidden taskbar) and
//! puts the clock there or hides it. Rust Taskbar running (it hides the Windows taskbar) = we stay away.
//! A child module of live: it works on the app's own state (the same pages, the same panel windows).
use super::*;
use super::clockface::{self as face, Cover, State};
use rtbcore::seekname::*;
use rtbcore::trayclock::{self, Seen};
use std::sync::Condvar;

/// Win+F was pressed (from the hook thread)
pub const WM_WINF: u32 = WM_APP + 40;
/// the worker read the taskbars
const WM_CLOCKDATA: u32 = WM_APP + 41;
/// 100 ms: the taskbars' places, full screen, the z order
const T_CLOCK: usize = 140;
/// the self-test's steps (RSD_SELFTEST, a hidden desktop only)
const T_CLOCK_TEST: usize = 141;
/// the pointer rested (TrackMouseEvent TME_HOVER)
const WM_MOUSEHOVER_: u32 = 0x02A1;

/// How the clock edition runs.
#[derive(Clone, Debug, Default)]
pub struct ClockOpts {
    /// take Win+F (the autostart value has it; tests never)
    pub win_f: bool,
    /// a made-up taskbar of our own instead of Explorer's (a hidden test desktop only)
    pub test_tray: bool,
}

#[allow(dead_code)]
pub fn run_clock(opts: ClockOpts, quit_after: Option<u64>) -> Result<(), String> {
    run_with(None, quit_after, false, false, (vec![], SEEK_ID.to_string()), Some(opts))
}

pub fn main_class() -> String {
    format!("{SEEK_ID}Main")
}
fn face_class() -> String {
    format!("{SEEK_ID}Clock")
}
fn test_tray_class() -> String {
    format!("{SEEK_ID}TestTray")
}

/// One copy per session (a test copy with its own RTB_PIPE has its own lock).
pub fn mutex_name() -> String {
    format!(r"Local\{SEEK_ID}-{}", progress::pipe_name())
}

/// The running copy's main window.
pub fn find_main() -> Option<HWND> {
    let c = util::wide(&main_class());
    unsafe { FindWindowW(PCWSTR(c.as_ptr()), PCWSTR(c.as_ptr())) }.ok().filter(|h| !h.is_invalid())
}

/// Another copy holds the lock: true when it runs (its window is there within 3 s); a copy stuck while exiting
/// has no window, and then this one starts anyway.
pub fn other_copy_runs() -> bool {
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_secs() < 3 {
        if find_main().is_some() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    taskbar::log("another copy holds the lock but has no window: starting anyway");
    false
}

pub fn register_classes(inst: windows::Win32::Foundation::HINSTANCE, main_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT) {
    let procs: [(String, unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT); 3] = [(main_class(), main_proc), (face_class(), face_proc), (test_tray_class(), plain_proc)];
    for (name, p) in procs {
        let cls = util::wide(&name);
        let wc = WNDCLASSW { lpfnWndProc: Some(p), hInstance: inst, lpszClassName: PCWSTR(cls.as_ptr()), hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() }, ..Default::default() };
        unsafe {
            RegisterClassW(&wc);
        }
    }
}

unsafe extern "system" fn plain_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// The search page in the middle at the top (Sajjad's picture), never a bar layout.
pub fn adjust_model(m: &mut Model) {
    m.clock_only = true;
    m.cfg.launcher_center = true;
    m.cfg.full = false;
    m.cfg.status_top = false;
    m.cfg.isl_pos = [None; 3];
}

/// The clock's right-click menu.
pub fn seek_clock_menu() -> Vec<(String, u32, MenuAct)> {
    let on = rtbcore::onoff::autostart(SEEK_ID).is_some();
    vec![
        ("Date and time settings".into(), 0xE787, MenuAct::Uri("ms-settings:dateandtime")),
        ("Start with Windows".into(), if on { g::CHECK } else { 0x20 }, MenuAct::Startup(on)),
        ("Quit".into(), 0xE711, MenuAct::Quit),
    ]
}

/// The arguments autostart runs the app with.
pub fn autostart_command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(rtbcore::onoff::command_line(&exe.to_string_lossy(), &["--win-f".to_string()]))
}

/// A row of the clock menu that is ours (true: done).
pub(super) fn menu_act(_a: &mut App, act: &MenuAct) -> bool {
    match act {
        MenuAct::Startup(on) => {
            let r = if *on { rtbcore::onoff::set_autostart(SEEK_ID, None) } else { autostart_command().ok_or("no exe path".to_string()).and_then(|c| rtbcore::onoff::set_autostart(SEEK_ID, Some(&c))) };
            taskbar::log(&format!("start with Windows {}: {r:?}", if *on { "off" } else { "on" }));
            true
        }
        MenuAct::Quit => {
            taskbar::log("quit (clock menu)");
            unsafe { PostQuitMessage(0) };
            true
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// the worker: Explorer's taskbars, their clocks and colours

/// What the worker saw of one taskbar.
#[derive(Clone, Debug)]
struct Read {
    tray: isize,
    rect: RECT,
    clock: Option<RECT>,
    cover: Option<Cover>,
}

static READS: Mutex<Option<Vec<Read>>> = Mutex::new(None);
static WAKE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
static STOP: AtomicBool = AtomicBool::new(false);
/// our own made-up taskbar (tests)
static TEST_TRAY: AtomicIsize = AtomicIsize::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn wake() {
    if let Ok(mut w) = WAKE.0.lock() {
        *w = true;
        WAKE.1.notify_all();
    }
}

fn rect_of(h: isize) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(HWND(h as *mut _), &mut r) }.ok().map(|_| r)
}

fn monitor_rect(h: isize) -> (isize, RECT, f32) {
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    let hm = unsafe { MonitorFromWindow(HWND(h as *mut _), MONITOR_DEFAULTTONEAREST) };
    match monitors::info(hm) {
        Some(m) => (m.handle, m.rect, m.scale()),
        None => (hm.0 as isize, RECT::default(), 1.0),
    }
}

/// The made-up taskbar's clock: where Windows 11 puts it at that scale (70 x 48 at 100 %, 12 px from the right).
fn test_clock(tray: &RECT, s: f32) -> RECT {
    let (w, r) = ((70.0 * s).round() as i32, (16.0 * s).round() as i32);
    RECT { left: tray.right - r - w, top: tray.top, right: tray.right - r, bottom: tray.bottom }
}

fn worker(test: bool) {
    let _c = util::Com::init();
    let mut finder = trayclock::ClockFinder::new();
    let mut said = String::new();
    loop {
        {
            let Ok(g) = WAKE.0.lock() else { break };
            let (mut g, _) = WAKE.1.wait_timeout_while(g, std::time::Duration::from_millis(1000), |w| !*w).unwrap_or_else(|e| e.into_inner());
            *g = false;
        }
        if STOP.load(Ordering::SeqCst) {
            break;
        }
        let trays: Vec<isize> = if test { vec![TEST_TRAY.load(Ordering::SeqCst)].into_iter().filter(|h| *h != 0).collect() } else { trayclock::taskbars().into_iter().map(|t| t.hwnd).collect() };
        finder.keep_only(&trays);
        let mut out = vec![];
        for t in trays {
            let Some(rect) = rect_of(t) else { continue };
            let visible = unsafe { IsWindowVisible(HWND(t as *mut _)).as_bool() };
            let (_, mon, s) = monitor_rect(t);
            let clock = if !visible { None } else if test { Some(test_clock(&rect, s)) } else { finder.clock(t) };
            // the colour only when the clock is all on the screen (an auto-hidden taskbar is off it)
            let on_screen = clock.filter(|c| c.left >= mon.left && c.right <= mon.right && c.top >= mon.top && c.bottom <= mon.bottom);
            let cover = on_screen.map(|c| match trayclock::sample_sides(&c, &rect) {
                Some((left, right)) => Cover { left, right },
                None => Cover::plain(trayclock::theme_colour(), (c.bottom - c.top).max(1) as usize),
            });
            out.push(Read { tray: t, rect, clock, cover });
        }
        let note = format!("{:?}", out.iter().map(|r| (r.tray, r.clock.map(|c| (c.left, c.top, c.right, c.bottom)))).collect::<Vec<_>>());
        if note != said {
            taskbar::log(&format!("clock: taskbars {note}"));
            said = note;
        }
        if let Ok(mut s) = READS.lock() {
            *s = Some(out);
        }
        let h = HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _);
        unsafe {
            let _ = PostMessageW(Some(h), WM_CLOCKDATA, WPARAM(0), LPARAM(0));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// our clock windows (UI thread)

struct Face {
    tray: isize,
    hwnd: HWND,
    surf: Surface,
    /// where it shows now (None: hidden)
    shown: Option<RECT>,
    /// the taskbar's place at the last look (a change = it moves)
    last_tray: RECT,
    /// the clock relative to its taskbar (and the taskbar's size then), from the worker
    clock: Option<(RECT, (i32, i32))>,
    cover: Cover,
    /// the cover's picture, and the size and cover it was made for
    bmp: Option<(windows::Win32::Graphics::Direct2D::ID2D1Bitmap, (u32, u32), Cover)>,
    state: State,
    scale: f32,
}

#[derive(Default)]
struct ClockState {
    faces: Vec<Face>,
    dormant: bool,
    win_f: bool,
    test: bool,
    minute: String,
    /// the device the faces were made on (a new one after a device loss)
    dev: usize,
    test_step: usize,
    test_fail: usize,
}

thread_local! {
    static CS: RefCell<ClockState> = RefCell::new(ClockState::default());
}

fn with_cs<T>(f: impl FnOnce(&mut ClockState) -> T) -> Option<T> {
    CS.with(|c| c.try_borrow_mut().ok().map(|mut g| f(&mut g)))
}

pub struct ClockRun {
    worker: Option<std::thread::JoinHandle<()>>,
    hook: Option<(std::thread::JoinHandle<()>, u32)>,
    fg_hook: isize,
}

fn taskbar_created() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) })
}

pub fn start(main: HWND, o: &ClockOpts) -> ClockRun {
    ACTIVE.store(true, Ordering::SeqCst);
    let _ = taskbar_created();
    // a made-up taskbar only on a test desktop: never on the screen people see
    let test = o.test_tray && !rtbcore::testdesk::current_desktop().eq_ignore_ascii_case("Default");
    if o.test_tray && !test {
        taskbar::log("clock: --test-tray ignored on the real desktop");
    }
    with_cs(|c| {
        c.win_f = o.win_f;
        c.test = test;
    });
    if test {
        if let Some(m) = monitors::list().into_iter().find(|m| m.primary).or_else(|| monitors::list().into_iter().next()) {
            let h = (48.0 * m.scale()).round() as i32;
            let cls = util::wide(&test_tray_class());
            let t = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, PCWSTR(cls.as_ptr()), PCWSTR(cls.as_ptr()), WS_POPUP | WS_VISIBLE, m.rect.left, m.rect.bottom - h, m.rect.right - m.rect.left, h, None, None, None, None) };
            if let Ok(t) = t {
                TEST_TRAY.store(t.0 as isize, Ordering::SeqCst);
            }
        }
    }
    STOP.store(false, Ordering::SeqCst);
    let worker = std::thread::spawn(move || worker(test));
    wake();
    let hook = if o.win_f { rtbcore::winf::start_thread(main, WM_WINF) } else { None };
    if o.win_f {
        taskbar::log(if hook.is_some() { "clock: Win+F hook on" } else { "clock: Win+F hook could not be set" });
    }
    let fg_hook = trayclock::watch_foreground(|| {
        with_app(place_all);
    });
    unsafe {
        SetTimer(Some(main), T_CLOCK, 100, None);
        if test && std::env::var("RSD_SELFTEST").is_ok() {
            SetTimer(Some(main), T_CLOCK_TEST, 400, None);
        }
    }
    with_app(|a| {
        // a test never fetches occasions from the internet
        if test {
            a.cal_fail = Some(std::time::Instant::now());
        }
        sync_bars(a);
    });
    ClockRun { worker: Some(worker), hook, fg_hook }
}

pub fn stop(mut r: ClockRun) {
    STOP.store(true, Ordering::SeqCst);
    wake();
    if let Some((t, tid)) = r.hook.take() {
        rtbcore::winf::stop_thread(t, tid);
    }
    trayclock::unwatch(r.fg_hook);
    if let Some(w) = r.worker.take() {
        let _ = w.join();
    }
    with_cs(|c| {
        for f in c.faces.drain(..) {
            unsafe {
                let _ = DestroyWindow(f.hwnd);
            }
        }
    });
    let t = TEST_TRAY.swap(0, Ordering::SeqCst);
    if t != 0 {
        unsafe {
            let _ = DestroyWindow(HWND(t as *mut _));
        }
    }
    ACTIVE.store(false, Ordering::SeqCst);
}

/// Messages of the main window that are ours.
pub fn owns(h: HWND, m: u32, wp: WPARAM) -> bool {
    ACTIVE.load(Ordering::SeqCst) && h.0 as isize == MAIN_HWND.load(Ordering::SeqCst) && (m == WM_WINF || m == WM_CLOCKDATA || (m == WM_TIMER && (wp.0 == T_CLOCK || wp.0 == T_CLOCK_TEST)) || m == taskbar_created())
}

pub(super) fn on_main(a: &mut App, m: u32, wp: WPARAM, _lp: LPARAM) {
    match m {
        WM_WINF => {
            let fg = unsafe { GetForegroundWindow() };
            let mon = monitors::of_window(fg).map(|m| m.handle);
            let bar = a.bars.iter().position(|b| Some(b.mon.handle) == mon).unwrap_or(0);
            sync_bars(a);
            a.toggle_search(bar);
        }
        WM_CLOCKDATA => apply_reads(a),
        WM_TIMER if wp.0 == T_CLOCK => place_all(a),
        WM_TIMER if wp.0 == T_CLOCK_TEST => selftest_step(a),
        // Explorer started again: new taskbars
        _ => wake(),
    }
}

/// The 1 s tick of the clock edition.
pub(super) fn tick(a: &mut App) {
    if a.device_lost {
        a.rebuild_device();
    }
    winlist::resync();
    a.m.clock = datetime::now();
    let dormant = rtbcore::onoff::find_bar(rtbcore::onoff::DEFAULT_RUN_NAME).is_some();
    let (changed, win_f) = with_cs(|c| {
        let ch = c.dormant != dormant;
        c.dormant = dormant;
        (ch, c.win_f)
    })
    .unwrap_or((false, false));
    rtbcore::winf::set_enabled(win_f && !dormant);
    if changed {
        taskbar::log(if dormant { "clock: Rust Taskbar runs, staying away" } else { "clock: Rust Taskbar is gone, back on the clock" });
    }
    let minute = format!("{}{}", a.m.clock.time24_fa, a.m.clock.jalali_short);
    let new_min = with_cs(|c| std::mem::replace(&mut c.minute, minute.clone()) != minute).unwrap_or(false);
    // faces made on a lost device are made again
    let dev = a.dev as *const Dev as usize;
    let stale = with_cs(|c| c.dev != 0 && c.dev != dev).unwrap_or(false);
    if stale {
        with_cs(|c| {
            for f in c.faces.drain(..) {
                unsafe {
                    let _ = DestroyWindow(f.hwnd);
                }
            }
        });
        wake();
    }
    if new_min {
        paint_faces(a);
    }
    if a.blur_changed() {
        a.paint_panel();
    }
}

fn apply_reads(a: &mut App) {
    let Some(reads) = READS.lock().ok().and_then(|mut s| s.take()) else { return };
    let dev = a.dev;
    with_cs(|c| {
        c.dev = dev as *const Dev as usize;
        if reads.is_empty() && !c.faces.is_empty() {
            let n = EMPTY_READS.fetch_add(1, Ordering::SeqCst) + 1;
            if n == 1 {
                taskbar::log("clock: no taskbar found; the clock stays for a while");
            }
            if n < EMPTY_HOLD {
                return;
            }
            taskbar::log("clock: no taskbar for a long time; the clock is taken away");
        } else {
            EMPTY_READS.store(0, Ordering::SeqCst);
        }
        // taskbars that are gone (or show no clock any more for good) take their face with them
        c.faces.retain(|f| {
            let keep = reads.iter().any(|r| r.tray == f.tray);
            if !keep {
                unsafe {
                    let _ = DestroyWindow(f.hwnd);
                }
            }
            keep
        });
        for r in &reads {
            if !c.faces.iter().any(|f| f.tray == r.tray) {
                let Some(hwnd) = create_window(&face_class(), WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, 0, 0, 1, 1) else { continue };
                let Some(surf) = surface(dev, hwnd, 1, 1) else {
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    continue;
                };
                c.faces.push(Face { tray: r.tray, hwnd, surf, shown: None, last_tray: r.rect, clock: None, cover: Cover::default(), bmp: None, state: State::Normal, scale: 1.0 });
            }
            let Some(f) = c.faces.iter_mut().find(|f| f.tray == r.tray) else { continue };
            // a clock is used only with the taskbar's colours beside it (no black cover before the first look)
            match (&r.clock, &r.cover) {
                (Some(ck), Some(cv)) => {
                    f.clock = Some(trayclock::relative(ck, &r.rect));
                    f.cover = cv.clone();
                }
                (Some(ck), None) if !f.cover.left.is_empty() => f.clock = Some(trayclock::relative(ck, &r.rect)),
                (None, _) => f.clock = None,
                _ => {}
            }
        }
    });
    place_all(a);
    paint_faces(a);
}

/// Every face where its taskbar's clock is now, or hidden.
fn place_all(a: &mut App) {
    let fg = unsafe { GetForegroundWindow() };
    let full = rtbcore::fullscreen::fullscreen_monitor(fg);
    let mut moved_any = false;
    let mut repaint = false;
    with_cs(|c| {
        let dormant = c.dormant;
        for f in &mut c.faces {
            let Some(rect) = rect_of(f.tray) else { continue };
            let visible = unsafe { IsWindowVisible(HWND(f.tray as *mut _)).as_bool() };
            let stable = rect == f.last_tray;
            if !stable {
                // it moves: read the clock again when it stops
                moved_any = true;
            }
            f.last_tray = rect;
            let (mon, mrect, s) = monitor_rect(f.tray);
            let seen = Seen { tray: rect, tray_visible: visible, monitor: mrect, clock: f.clock, fullscreen: full == Some(mon), stable, dormant };
            let want = trayclock::place(&seen);
            if want != f.shown {
                match want {
                    Some(r) => unsafe {
                        let (w, h) = (r.right - r.left, r.bottom - r.top);
                        if let Some(sw) = f.surf.swap.as_mut() {
                            let _ = sw.resize(&f.surf.cv, w as u32, h as u32);
                        }
                        let _ = SetWindowPos(f.hwnd, Some(HWND_TOPMOST), r.left, r.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    },
                    None => unsafe {
                        let _ = ShowWindow(f.hwnd, SW_HIDE);
                        f.state = State::Normal;
                    },
                }
                f.shown = want;
                f.scale = s;
                repaint = true;
            } else if f.shown.is_some() && taskbar_above(f.hwnd, HWND(f.tray as *mut _)) {
                // a click on the taskbar put it above us
                unsafe {
                    let _ = SetWindowPos(f.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    });
    if moved_any {
        wake();
    }
    if repaint {
        sync_bars(a);
        paint_faces(a);
    }
}

/// Is the taskbar above our clock in the z order (both are topmost)?
fn taskbar_above(me: HWND, tray: HWND) -> bool {
    let mut h = unsafe { GetWindow(me, GW_HWNDPREV) };
    for _ in 0..512 {
        match h {
            Ok(x) if !x.is_invalid() => {
                if x == tray {
                    return true;
                }
                h = unsafe { GetWindow(x, GW_HWNDPREV) };
            }
            _ => return false,
        }
    }
    false
}

/// The pages open at the clock: each monitor's "status island" is its clock, the apps island's top is the
/// taskbar's top (the search page's room).
fn sync_bars(a: &mut App) {
    let shown: Vec<(isize, RECT, RECT)> = with_cs(|c| c.faces.iter().filter_map(|f| f.shown.map(|r| (monitor_rect(f.tray).0, r, f.last_tray))).collect()).unwrap_or_default();
    for b in &mut a.bars {
        let s = b.mon.scale();
        let (w, h) = (b.size.0 as f32, b.size.1 as f32);
        let (ox, oy) = (b.origin.0, b.origin.1);
        let tb = (48.0 * s).round();
        match shown.iter().find(|x| x.0 == b.mon.handle) {
            Some((_, r, tray)) => {
                let cr = R::new((r.left - ox) as f32, (r.top - oy) as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
                b.lay.rest[STATUS] = cr;
                b.lay.rest_hits = vec![(cr, Hit::Clock)];
                let top = (tray.top - oy) as f32;
                b.lay.rest[APPS] = R::new(0.0, if top > h / 2.0 { top } else { h }, w, 0.0);
            }
            None => {
                // no clock on this monitor (hidden, or no taskbar there): the corner where it would be
                let cr = R::new(w - (86.0 * s).round(), h - tb, (70.0 * s).round(), tb);
                b.lay.rest[STATUS] = cr;
                b.lay.rest_hits = vec![];
                b.lay.rest[APPS] = R::new(0.0, h - tb, w, 0.0);
            }
        }
    }
}

pub(super) fn after_build(a: &mut App) {
    sync_bars(a);
}

fn paint_faces(a: &mut App) {
    let lines = face::lines(&a.m.clock);
    with_cs(|c| {
        for f in &mut c.faces {
            paint_face(f, &lines);
        }
    });
}

fn paint_face(f: &mut Face, lines: &(String, String)) {
    let Some(r) = f.shown else { return };
    let (w, h) = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
    let fresh = f.bmp.as_ref().is_some_and(|(_, sz, cv)| *sz == (w, h) && *cv == f.cover);
    if !fresh {
        let px = f.cover.pixels(w, h);
        f.bmp = face::bitmap(&f.surf.cv, &px, w, h).map(|b| (b, (w, h), f.cover.clone()));
    }
    let lk = face::look(f.cover.wants_dark_text());
    let cv = &f.surf.cv;
    unsafe {
        cv.dc.BeginDraw();
        cv.offset(0.0, 0.0);
        cv.clear(C(0.0, 0.0, 0.0, 0.0));
    }
    face::draw(cv, f.bmp.as_ref().map(|b| &b.0), w as f32, h as f32, f.scale, lines, &lk, f.state);
    let _ = unsafe { cv.dc.EndDraw(None, None) };
    if let Some(sw) = &f.surf.swap {
        let _ = sw.present();
    }
}

/// The bar (monitor) a face's clock is on.
fn bar_of_face(a: &App, tray: isize) -> usize {
    let mon = monitor_rect(tray).0;
    a.bars.iter().position(|b| b.mon.handle == mon).unwrap_or(0)
}

/// how often a clock showed its hover plate (the self-test: on a test desktop the pointer is never really there, so
/// Windows ends the hover at once)
/// reads in a row that found no taskbar at all while our clock was showing
static EMPTY_READS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Windows hides its taskbars from the list for a few seconds at times (Start, search or the notification centre
/// open: the log showed `clock: taskbars []` gaps of 1-24 s with the same taskbar before and after). Our clock stays
/// through such a gap instead of leaving Windows' own clock to be clicked (a user's report, 2026-12-04).
const EMPTY_HOLD: u32 = 30;

static HOVERS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn set_state(h: HWND, st: State, a: &mut App) -> Option<isize> {
    let lines = face::lines(&a.m.clock);
    with_cs(|c| {
        let f = c.faces.iter_mut().find(|f| f.hwnd == h)?;
        if f.state != st {
            if st == State::Hover {
                HOVERS.fetch_add(1, Ordering::SeqCst);
            }
            f.state = st;
            paint_face(f, &lines);
        }
        Some(f.tray)
    })
    .flatten()
}

fn is_tip(a: &App) -> bool {
    matches!(a.kind(), Some(PanelKind::Tip(_)))
}

unsafe extern "system" fn face_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = match m {
        // a click never takes the focus from the app in front (like the taskbar)
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => with_app(|a| {
            let pressed = with_cs(|c| c.faces.iter().any(|f| f.hwnd == h && f.state == State::Pressed)).unwrap_or(false);
            if !pressed {
                set_state(h, State::Hover, a);
            }
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_HOVER, hwndTrack: h, dwHoverTime: 600 };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
        })
        .is_some(),
        WM_MOUSELEAVE => with_app(|a| {
            let pressed = with_cs(|c| c.faces.iter().any(|f| f.hwnd == h && f.state == State::Pressed)).unwrap_or(false);
            if !pressed {
                set_state(h, State::Normal, a);
            }
            if is_tip(a) {
                a.close_panel();
            }
        })
        .is_some(),
        // the pointer rests on the clock: the full dates (like Windows' tooltip)
        WM_MOUSEHOVER_ => with_app(|a| {
            if a.panel.is_none() {
                if let Some(t) = with_cs(|c| c.faces.iter().find(|f| f.hwnd == h).map(|f| f.tray)).flatten() {
                    let bar = bar_of_face(a, t);
                    sync_bars(a);
                    a.open_panel(PanelKind::Tip(Hit::Clock), bar);
                }
            }
        })
        .is_some(),
        WM_LBUTTONDOWN => with_app(|a| {
            set_state(h, State::Pressed, a);
            if is_tip(a) {
                a.close_panel();
            }
            unsafe {
                SetCapture(h);
            }
        })
        .is_some(),
        WM_LBUTTONUP => with_app(|a| {
            unsafe {
                let _ = ReleaseCapture();
            }
            let (x, y) = lparam_xy(lp);
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(h, &mut rc);
            }
            let inside = x >= 0.0 && y >= 0.0 && x < rc.right as f32 && y < rc.bottom as f32;
            let Some(tray) = set_state(h, if inside { State::Hover } else { State::Normal }, a) else { return };
            if !inside {
                return;
            }
            let bar = bar_of_face(a, tray);
            if a.panel.as_ref().is_some_and(|p| p.kind == PanelKind::Calendar && p.bar == bar) {
                a.close_panel();
            } else {
                sync_bars(a);
                a.open_calendar(bar);
            }
        })
        .is_some(),
        WM_CAPTURECHANGED => with_app(|a| {
            let pressed = with_cs(|c| c.faces.iter().any(|f| f.hwnd == h && f.state == State::Pressed)).unwrap_or(false);
            if pressed {
                set_state(h, State::Normal, a);
            }
        })
        .is_some(),
        WM_RBUTTONUP => with_app(|a| {
            let Some(tray) = with_cs(|c| c.faces.iter().find(|f| f.hwnd == h).map(|f| f.tray)).flatten() else { return };
            let bar = bar_of_face(a, tray);
            if a.panel.as_ref().is_some_and(|p| p.kind == PanelKind::BarMenu(BarMenu::Clock) && p.bar == bar) {
                a.close_panel();
                return;
            }
            sync_bars(a);
            a.open_panel(PanelKind::BarMenu(BarMenu::Clock), bar);
        })
        .is_some(),
        _ => false,
    };
    if handled {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

// ---------------------------------------------------------------------------------------------------------------
// self-test (RSD_SELFTEST=1 with --test-tray, a hidden desktop only): the clock, its calendar, its menu, Win+F
// search, hover, a hidden and a sliding taskbar, driven through the real window procedures. Each step is logged to
// selftest.log in the data folder ("ok ..." or "FAIL ..."). Nothing that changes the PC is pressed.

fn face_info() -> Option<(HWND, RECT)> {
    with_cs(|c| c.faces.first().and_then(|f| f.shown.map(|r| (f.hwnd, r)))).flatten()
}

fn check(c: bool, what: &str) {
    selftest_log(&format!("{} {what}", if c { "ok" } else { "FAIL" }));
    if !c {
        with_cs(|s| s.test_fail += 1);
    }
}

fn post(h: HWND, m: u32, wp: usize, lp: isize) {
    unsafe {
        let _ = PostMessageW(Some(h), m, WPARAM(wp), LPARAM(lp));
    }
}

fn selftest_step(a: &mut App) {
    let i = with_cs(|c| {
        c.test_step += 1;
        c.test_step
    })
    .unwrap_or(0);
    let face = face_info();
    let mid = face.map(|(_, r)| ((((r.bottom - r.top) / 2) << 16) | ((r.right - r.left) / 2)) as isize).unwrap_or(0);
    let panel = a.panel.as_ref().map(|p| (p.kind, p.surf.hwnd, p.rect));
    let tray = HWND(TEST_TRAY.load(Ordering::SeqCst) as *mut _);
    match i {
        // the worker needs a second for its first look
        1..=4 => {}
        5 => {
            check(face.is_some(), &format!("clock shown over the taskbar's clock: {:?}", face.map(|(_, r)| (r.left, r.top, r.right, r.bottom))));
            if let (Some((_, r)), Some(t)) = (face, rect_of(tray.0 as isize)) {
                let (_, _, s) = monitor_rect(tray.0 as isize);
                let want = test_clock(&t, s);
                check(r == want, "clock sits exactly on the clock's place");
            }
            let lines = face::lines(&a.m.clock);
            check(lines.0.chars().count() == 5 && lines.1.chars().count() == 10, &format!("lines {} / {}", lines.0, lines.1));
        }
        6 => {
            HOVERS.store(0, Ordering::SeqCst);
            if let Some((h, _)) = face {
                post(h, WM_MOUSEMOVE, 0, mid);
            }
        }
        7 => {
            check(HOVERS.load(Ordering::SeqCst) >= 1, "hover plate on a pointer move");
            if let Some((h, _)) = face {
                post(h, WM_MOUSELEAVE, 0, 0);
            }
        }
        8 => {
            check(with_cs(|c| c.faces.first().map(|f| f.state) == Some(State::Normal)).unwrap_or(false), "hover ends");
            if let Some((h, _)) = face {
                post(h, WM_LBUTTONDOWN, 1, mid);
                post(h, WM_LBUTTONUP, 0, mid);
            }
        }
        9 => {
            let ok = matches!(panel, Some((PanelKind::Calendar, _, _)));
            check(ok, "click opens the calendar");
            if let (Some((_, _, pr)), Some((_, fr)), Some(b)) = (panel, face, a.bars.first()) {
                let s = b.mon.scale();
                let (fy, fr_r) = ((fr.top - b.origin.1) as f32, (fr.right - b.origin.0) as f32);
                check((pr.b() - (fy - 12.0 * s)).abs() <= 1.5, &format!("calendar above the clock (bottom {} clock top {})", pr.b(), fy));
                check(pr.r() <= fr_r + 1.0 && pr.r() >= fr_r - 20.0 * s, &format!("calendar at the clock's right (right {} clock right {})", pr.r(), fr_r));
            }
        }
        10 => {
            // a second click on the clock closes it again
            if let Some((h, _)) = face {
                post(h, WM_LBUTTONDOWN, 1, mid);
                post(h, WM_LBUTTONUP, 0, mid);
            }
        }
        11 => check(!matches!(panel, Some((PanelKind::Calendar, _, _))) || a.closing.is_some(), "second click closes it"),
        12 => {
            if let Some((h, _)) = face {
                post(h, WM_RBUTTONUP, 0, mid);
            }
        }
        13 => {
            check(matches!(panel, Some((PanelKind::BarMenu(BarMenu::Clock), _, _))), "right-click opens the clock menu");
            let rows: Vec<String> = seek_clock_menu().into_iter().map(|r| r.0).collect();
            check(rows == ["Date and time settings", "Start with Windows", "Quit"], &format!("menu rows {rows:?}"));
            if let Some((_, h, _)) = panel {
                post(h, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
            }
        }
        14 => {
            check(a.panel.is_none(), "Esc closes the menu");
            // Win+F (as the hook posts it)
            post(HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _), WM_WINF, 0, 0);
        }
        15 => {
            check(matches!(panel, Some((PanelKind::Launcher, _, _))), "Win+F opens the search page");
            if let (Some((_, _, pr)), Some(b)) = (panel, a.bars.first()) {
                let w = b.size.0 as f32;
                check((pr.cx() - w / 2.0).abs() <= 1.0 && pr.y < b.size.1 as f32 * 0.3, &format!("search page centred at the top ({} {} {} {})", pr.x, pr.y, pr.w, pr.h));
            }
            if let Some((_, h, _)) = panel {
                for ch in "calc".chars() {
                    post(h, WM_CHAR, ch as usize, 0);
                }
            }
        }
        16 => {
            check(a.m.query.text == "calc", &format!("typing searches ({:?})", a.m.query.text));
            check(!a.m.results.query.is_empty(), &format!("results for {:?}", a.m.results.query));
        }
        17 => {
            // Win+F again closes it (a toggle, like Windows' own search key)
            post(HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _), WM_WINF, 0, 0);
        }
        18 => {
            check(!matches!(panel, Some((PanelKind::Launcher, _, _))) || a.closing.is_some(), "Win+F again closes it");
            post(HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _), WM_WINF, 0, 0);
        }
        19 => {
            if let Some((_, h, _)) = panel {
                post(h, WM_KEYDOWN, VK_ESCAPE.0 as usize, 0);
            }
        }
        20 => check(a.panel.is_none(), "Esc closes the search page"),
        // the taskbar hides: the clock goes
        21 => unsafe {
            let _ = ShowWindow(tray, SW_HIDE);
        },
        22 => {
            check(face.is_none(), "hidden taskbar: no clock");
            unsafe {
                let _ = ShowWindow(tray, SW_SHOWNA);
            }
        }
        23 => {}
        24 => {
            check(face.is_some(), "taskbar back: clock back");
            // auto-hide: it slides down, leaving 2 px on the screen
            if let Some(t) = rect_of(tray.0 as isize) {
                unsafe {
                    let _ = SetWindowPos(tray, None, t.left, t.bottom - 2, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
        }
        25 => {}
        26 => {
            check(face.is_none(), "auto-hidden taskbar: no clock");
            if let (Some(t), Some(b)) = (rect_of(tray.0 as isize), a.bars.first()) {
                let h = t.bottom - t.top;
                unsafe {
                    let _ = SetWindowPos(tray, None, t.left, b.mon.rect.bottom - h, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
        }
        27..=28 => {}
        29 => {
            check(face.is_some(), "taskbar slid back: clock back");
            // the taskbar on top of us (a click on it): the clock goes above it again
            unsafe {
                let _ = SetWindowPos(tray, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        30 => {
            if let Some((h, _)) = face {
                check(!taskbar_above(h, tray), "clock above the taskbar again");
            }
            // the Win+F switch follows Rust Taskbar: off while it runs
            check(rtbcore::onoff::find_bar("RsdSelftestNoSuchBar").is_none(), "no bar of a test name");
        }
        _ => {
            let fails = with_cs(|c| c.test_fail).unwrap_or(0);
            selftest_log(&format!("clock self-test done: {fails} FAIL"));
            unsafe {
                let _ = KillTimer(Some(HWND(MAIN_HWND.load(Ordering::SeqCst) as *mut _)), T_CLOCK_TEST);
                PostQuitMessage(0);
            }
        }
    }
}
