//! Screenshots without any window: the whole scene (wallpaper, bar, launcher or quick panel) is drawn with the
//! same code into an offscreen bitmap and saved as PNG. The glass blurs the real wallpaper. Data is real and
//! read-only: apps, the windows of the Default desktop, settings, meter, clock.
use crate::gfx::*;
use crate::model::*;
use crate::theme::Theme;
use crate::ui::*;
use rtbcore::*;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::PCWSTR;

pub struct ShotOpts {
    pub out: String,
    pub dark: Option<bool>,
    pub scale: f32,
    pub w: u32,
    pub h: u32,
    pub panel: String,
    pub query: String,
    pub activity: Option<(String, f64)>,
    /// workspace names to show (shots only; the live bar reads bar.json)
    pub workspaces: Vec<String>,
    /// which workspace is current
    pub ws_cur: usize,
}

fn load_picture(cv: &Canvas, path: &str, max_w: u32) -> Option<ID2D1Bitmap> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wp = util::wide(path);
        let dec = f.CreateDecoderFromFilename(PCWSTR(wp.as_ptr()), None, GENERIC_READ_ACCESS, WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).ok()?;
        let src: IWICBitmapSource = if w > max_w {
            let sc = f.CreateBitmapScaler().ok()?;
            let nh = (h as f64 * max_w as f64 / w as f64).round() as u32;
            sc.Initialize(&frame, max_w, nh, WICBitmapInterpolationModeFant).ok()?;
            windows::core::Interface::cast(&sc).ok()?
        } else {
            windows::core::Interface::cast(&frame).ok()?
        };
        let conv = f.CreateFormatConverter().ok()?;
        conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut).ok()?;
        cv.dc.CreateBitmapFromWicBitmap(&conv, None).ok().map(|b| windows::core::Interface::cast(&b).unwrap())
    }
}

const GENERIC_READ_ACCESS: windows::Win32::Foundation::GENERIC_ACCESS_RIGHTS = windows::Win32::Foundation::GENERIC_READ;

pub fn run(o: &ShotOpts) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let step = |n: &str| {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(format!("{}.log", o.out)) {
            let _ = writeln!(f, "{:>8.1} ms {n}", t0.elapsed().as_secs_f64() * 1000.0);
        }
    };
    step("start");
    let _com = util::Com::init();
    let (mut cfg, found) = Config::load();
    let apps = apps::list().unwrap_or_default();
    if !found || cfg.pins.is_empty() {
        cfg.pins = default_pins(&apps);
    }
    step("apps");
    let mut m = Model::new(cfg);
    m.apps = apps;
    // the real desktop's windows, read from wherever this runs (a hidden desktop included)
    m.windows = if rtbcore::testdesk::current_desktop().eq_ignore_ascii_case("Default") { winlist::snapshot() } else { winlist::snapshot_default_relay() };
    // window messages do not reach another desktop: use exe icons
    m.fg = m.windows.first().map(|w| w.hwnd).unwrap_or(0);
    step("windows");
    m.status = read_status();
    step("status");
    let mut met = meter::Meter::new();
    met.refresh(false);
    for _ in 0..12 {
        std::thread::sleep(std::time::Duration::from_millis(60));
        let smp = met.refresh(false).clone();
        m.push_meter(smp);
    }
    m.clock = datetime::now();
    m.recent = recent_files(5);
    if let Some((name, v)) = &o.activity {
        let now = std::time::Instant::now();
        m.activities.push(progress::Activity { name: name.clone(), value: Some(*v), detail: String::new(), state: progress::State::Running, error: String::new(), log: String::new(), started: now, updated: now, hovered: false });
    }
    if !o.workspaces.is_empty() {
        m.ws = crate::workspaces::Workspaces::new(&o.workspaces);
        m.ws.cur = o.ws_cur.min(m.ws.list.len() - 1);
    }
    if let Some(d) = o.dark {
        m.cfg.theme = if d { ThemeMode::Dark } else { ThemeMode::Light };
    }
    m.query = o.query.clone();
    if !m.query.is_empty() {
        m.run_search(true);
    }
    let t = Theme::new(m.dark(), m.accent());
    let s = o.scale;
    let (w, h) = ((o.w as f32 * s).round() as u32, (o.h as f32 * s).round() as u32);
    step("search");
    let dev = Dev::new().map_err(|e| e.message())?;
    step("device");
    let cv = Canvas::new(&dev).map_err(|e| e.message())?;
    // 1. the backdrop: wallpaper (or a calm gradient) at screen size
    let back = Offscreen::new(&cv, w, h).map_err(|e| e.message())?;
    let wall = settings::wallpapers().into_iter().map(|(_, p)| p).find(|p| std::path::Path::new(p).is_file());
    let pic = wall.as_deref().and_then(|p| load_picture(&cv, p, w.max(1920)));
    unsafe {
        cv.dc.BeginDraw();
        cv.clear(if t.dark { C::hex(0x0C1117) } else { C::hex(0xD9E1EA) });
        match &pic {
            Some(b) => cv.bitmap_cover(b, R::new(0.0, 0.0, w as f32, h as f32)),
            None => cv.fill_round_vgrad(R::new(0.0, 0.0, w as f32, h as f32), 0.0, C::hex(0x3A6EA5), C::hex(0x13233A), 1.0),
        }
        cv.dc.EndDraw(None, None).map_err(|e| e.message())?;
    }
    let back_bmp: ID2D1Bitmap = windows::core::Interface::cast(&back.target).map_err(|e: windows::core::Error| e.message())?;
    // 2. the scene
    let out = Offscreen::new(&cv, w, h).map_err(|e| e.message())?;
    let blurred = cv.blurred(&back_bmp, 28.0 * s).ok_or("blur effect")?;
    let mut icons = IconCache(HashMap::new());
    let monitor = None; // a shot shows every window on its one bar
    let dock = dock(&m.cfg.pins, &m.apps, &m.windows, m.fg, monitor);
    let lay = layout_bar(&cv, &m, &dock, w as f32, h as f32, s);
    unsafe {
        cv.dc.BeginDraw();
        cv.bitmap(&back_bmp, R::new(0.0, 0.0, w as f32, h as f32), 1.0);
        // a dim veil behind open panels (the launcher dims the desktop)
        if o.panel == "launcher" || o.panel == "search" {
            cv.fill(R::new(0.0, 0.0, w as f32, h as f32), C(0.0, 0.0, 0.0, if t.dark { 0.28 } else { 0.12 }));
        }
        let hover = match o.panel.as_str() {
            "quick" => Some(Hit::Quick),
            "start" => Some(Hit::Start),
            "menu" | "preview" => dock.iter().position(|d| !d.windows.is_empty()).map(Hit::Dock),
            "search" | "launcher" => Some(Hit::Search),
            _ => None,
        };
        draw_bar(&cv, &t, &mut m, &mut icons, &dock, &lay, s, Some(&blurred), hover);
        match o.panel.as_str() {
            "launcher" | "search" => {
                let _ = draw_launcher(&cv, &t, &mut m, &mut icons, w as f32, h as f32, s, lay.apps_isl.y, Some(&blurred));
            }
            "start" => {
                let _ = draw_start(&cv, &t, &mut m, &mut icons, w as f32, s, lay.apps_isl, Some(&blurred));
            }
            "menu" | "preview" => {
                // the first app with an open window (else the first app)
                let i = dock.iter().position(|d| !d.windows.is_empty()).unwrap_or(0);
                let anchor = lay.hits.iter().find(|(_, x)| *x == Hit::Dock(i)).map(|(r, _)| *r).unwrap_or(lay.apps_isl);
                if let Some(d) = dock.get(i) {
                    if o.panel == "menu" {
                        let rows = dock_menu(d);
                        let _ = draw_menu(&cv, &t, &m, &rows, anchor, w as f32, s, Some(Hit::Menu(0)));
                    } else {
                        let _ = draw_preview(&cv, &t, &mut m, &mut icons, d, anchor, w as f32, s, Some(Hit::Thumb(0)));
                    }
                }
            }
            "wsmenu" => {
                let anchor = lay.hits.iter().find(|(_, x)| *x == Hit::Workspace(m.ws.cur)).map(|(r, _)| *r).unwrap_or(lay.ws_isl);
                let rows = ws_menu(&m);
                let _ = draw_menu(&cv, &t, &m, &rows, anchor, w as f32, s, None);
            }
            "settings" => {
                let _ = draw_settings(&cv, &t, &m, w as f32, h as f32, s, None);
            }
            "quick" => {
                let _ = draw_quick(&cv, &t, &mut m, &mut icons, lay.status_isl, s, Some(&blurred));
            }
            _ => {}
        }
        cv.dc.EndDraw(None, None).map_err(|e| e.message())?;
    }
    step("drawn");
    let px = out.read(&cv).map_err(|e| e.message())?;
    let img = icons::Image { w, h, px };
    icons::save_png(&img, &o.out)?;
    let _ = (D2D1_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, D2D_SIZE_U::default());
    Ok(format!("{} ({}x{}, {} dock items, {} windows, theme {})", o.out, w, h, dock.len(), m.windows.len(), if t.dark { "dark" } else { "light" }))
}
