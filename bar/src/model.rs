//! What the bar shows: settings (bar.json), apps and pins, windows grouped into dock items, status snapshot,
//! clock, meter history, live activities, media, launcher state.
use rtbcore::apps::App;
use rtbcore::icons::Image;
use rtbcore::winlist::WinInfo;
use rtbcore::*;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Debug, PartialEq)]
pub enum ThemeMode {
    Auto,
    Dark,
    Light,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub theme: ThemeMode,
    /// None = Windows' accent colour
    pub accent: Option<u32>,
    pub meter: bool,
    pub meter_gpu: bool,
    /// launcher in the middle of the screen (default) or rising from the bar
    pub launcher_center: bool,
    /// status island bottom-right (default) or top-right (macOS style)
    pub status_top: bool,
    pub pins: Vec<String>,
    /// backdrop blur behind the glass (off = thicker tint)
    pub blur: bool,
    /// workspace names, in order
    pub workspaces: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config { theme: ThemeMode::Auto, accent: None, meter: true, meter_gpu: false, launcher_center: true, status_top: false, pins: vec![], blur: true, workspaces: vec!["Main".into()] }
    }
}

fn cfg_path() -> std::path::PathBuf {
    util::data_dir().join("bar.json")
}

impl Config {
    pub fn load() -> (Config, bool) {
        let Ok(s) = std::fs::read_to_string(cfg_path()) else { return (Config::default(), false) };
        let Ok(v) = serde_json::from_str::<Value>(&s) else { return (Config::default(), false) };
        let d = Config::default();
        let c = Config {
            theme: match v["theme"].as_str() {
                Some("dark") => ThemeMode::Dark,
                Some("light") => ThemeMode::Light,
                _ => ThemeMode::Auto,
            },
            accent: v["accent"].as_str().and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok()),
            meter: v["meter"].as_bool().unwrap_or(d.meter),
            meter_gpu: v["meter_gpu"].as_bool().unwrap_or(d.meter_gpu),
            launcher_center: v["launcher"].as_str() != Some("bottom"),
            status_top: v["status"].as_str() == Some("top-right"),
            pins: v["pins"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
            blur: v["blur"].as_bool().unwrap_or(true),
            workspaces: v["workspaces"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_else(|| vec!["Main".into()]),
        };
        (c, true)
    }

    pub fn save(&self) {
        let v = json!({
            "theme": match self.theme { ThemeMode::Auto => "auto", ThemeMode::Dark => "dark", ThemeMode::Light => "light" },
            "accent": self.accent.map(|a| format!("#{a:06X}")).unwrap_or_else(|| "windows".into()),
            "meter": self.meter, "meter_gpu": self.meter_gpu,
            "launcher": if self.launcher_center { "center" } else { "bottom" },
            "status": if self.status_top { "top-right" } else { "bottom-right" },
            "pins": self.pins, "blur": self.blur, "workspaces": self.workspaces,
        });
        let _ = util::write_atomic(&cfg_path(), serde_json::to_string_pretty(&v).unwrap_or_default().as_bytes());
    }
}

/// First run: pin the common apps that are installed (the user reorders and changes them later).
pub fn default_pins(apps: &[App]) -> Vec<String> {
    const WANT: &[&str] = &["Google Chrome", "Rust File Explorer", "Telegram", "Telegram Desktop", "Visual Studio Code", "Claude", "Rust Task Manager", "Windows Terminal"];
    let mut out = vec![];
    for w in WANT {
        if let Some(a) = apps.iter().find(|a| a.name.eq_ignore_ascii_case(w)) {
            if !out.contains(&a.id) {
                out.push(a.id.clone());
            }
        }
        if out.len() >= 6 {
            break;
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct DockItem {
    pub key: String,
    pub name: String,
    /// icon cache key
    pub icon: String,
    pub app_id: Option<String>,
    pub windows: Vec<isize>,
    pub active: bool,
    pub attention: bool,
    pub pinned: bool,
}

/// Pinned apps in the user's order, then open apps that are not pinned, in opening order.
/// `monitor`: only windows on that monitor count (each bar shows its own screen's windows).
pub fn dock(pins: &[String], apps: &[App], wins: &[WinInfo], fg: isize, monitor: Option<isize>) -> Vec<DockItem> {
    let wins: Vec<&WinInfo> = wins.iter().filter(|w| monitor.is_none_or(|m| w.monitor == m)).collect();
    let mut used = vec![false; wins.len()];
    let mut out = vec![];
    let matches = |a: &App, w: &WinInfo| {
        let k = a.group_key();
        w.group == k || (!w.aumid.is_empty() && w.aumid == a.id) || (!a.path.is_empty() && w.exe.eq_ignore_ascii_case(&a.path))
    };
    for p in pins {
        let Some(a) = apps.iter().find(|a| &a.id == p) else { continue };
        let mut it = DockItem { key: a.group_key(), name: a.name.clone(), icon: format!("app:{}", a.id), app_id: Some(a.id.clone()), pinned: true, ..Default::default() };
        for (i, w) in wins.iter().enumerate() {
            if !used[i] && matches(a, w) {
                used[i] = true;
                it.windows.push(w.hwnd);
                it.active |= w.hwnd == fg;
                it.attention |= w.attention;
            }
        }
        out.push(it);
    }
    let mut extra: Vec<DockItem> = vec![];
    let mut sorted: Vec<(usize, &&WinInfo)> = wins.iter().enumerate().collect();
    sorted.sort_by_key(|(_, w)| w.seq);
    for (i, w) in sorted {
        if used[i] {
            continue;
        }
        match extra.iter_mut().find(|d| d.key == w.group) {
            Some(d) => {
                d.windows.push(w.hwnd);
                d.active |= w.hwnd == fg;
                d.attention |= w.attention;
            }
            None => {
                let app = apps.iter().find(|a| matches(a, w));
                let name = app.map(|a| a.name.clone()).unwrap_or_else(|| if w.title.is_empty() { std::path::Path::new(&w.exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() } else { w.title.clone() });
                let icon = match app {
                    Some(a) => format!("app:{}", a.id),
                    None if !w.exe.is_empty() => format!("exe:{}", w.exe),
                    None => format!("hwnd:{}", w.hwnd),
                };
                extra.push(DockItem { key: w.group.clone(), name, icon, app_id: app.map(|a| a.id.clone()), windows: vec![w.hwnd], active: w.hwnd == fg, attention: w.attention, pinned: false });
            }
        }
    }
    out.extend(extra);
    out
}

/// Status island + quick panel values (read on a worker; changes nothing).
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub kb_mark: String,
    pub proxy_on: bool,
    pub proxy_server: String,
    pub wifi_radio: Option<bool>,
    pub bt_radio: Option<bool>,
    pub wifi_ssid: String,
    pub wifi_signal: u32,
    pub online: bool,
    pub volume: u32,
    pub muted: bool,
    pub sound_device: String,
    pub battery: settings::Battery,
    pub dark: bool,
    pub accent: Option<u32>,
    pub brightness: Option<u32>,
    pub vpns: Vec<settings::Vpn>,
    pub media: Option<media::Track>,
}

/// Full read (about 100-150 ms; run off the UI thread, COM initialised).
pub fn read_status() -> Status {
    let (apps_dark, _) = settings::dark_mode();
    let px = settings::proxy();
    let wf = settings::wifi();
    let radios = settings::radios().unwrap_or_default();
    let radio = |k: &str| radios.iter().find(|(n, _)| n == k).map(|(_, on)| *on);
    let vol = audio::volume().unwrap_or_default();
    let online = wf.connected || !settings::adapters_up().iter().all(|(n, d)| n.to_lowercase().contains("loopback") || d.to_lowercase().contains("loopback"));
    Status {
        kb_mark: settings::keyboard_language().1,
        proxy_on: px.on(),
        proxy_server: px.server.clone(),
        wifi_radio: radio("WiFi"),
        bt_radio: radio("Bluetooth"),
        wifi_ssid: wf.ssid,
        wifi_signal: wf.signal,
        online,
        volume: vol.level,
        muted: vol.muted,
        sound_device: vol.device,
        battery: settings::battery(),
        dark: apps_dark,
        accent: settings::windows_accent(),
        brightness: settings::brightness(),
        vpns: settings::vpns(),
        media: media::current().ok().flatten(),
    }
}

pub struct Model {
    pub cfg: Config,
    pub apps: Vec<App>,
    pub windows: Vec<WinInfo>,
    pub fg: isize,
    pub status: Status,
    pub clock: datetime::ClockText,
    pub meter: meter::Sample,
    pub cpu_hist: VecDeque<f32>,
    pub activities: Vec<progress::Activity>,
    pub tray: Vec<tray::TrayIcon>,
    pub icons: HashMap<String, Option<Image>>,
    pub recent: Vec<(String, String)>,
    /// launcher
    pub query: String,
    /// the text as typed before a wrong-layout fix (the ↺ chip puts it back)
    pub undo: Option<String>,
    pub results: search::Results,
    pub sel: usize,
    pub ws: crate::workspaces::Workspaces,
    /// the hover plate while it glides between two tiles (motion)
    pub hover_glide: Option<crate::gfx::R>,
    /// first visible row of the Start page's All apps list
    pub start_scroll: usize,
}

impl Model {
    pub fn new(cfg: Config) -> Model {
        let ws = crate::workspaces::Workspaces::new(&cfg.workspaces);
        Model {
            cfg,
            apps: vec![],
            windows: vec![],
            fg: 0,
            status: Status::default(),
            clock: datetime::now(),
            meter: meter::Sample::default(),
            cpu_hist: VecDeque::new(),
            activities: vec![],
            tray: vec![],
            icons: HashMap::new(),
            recent: vec![],
            query: String::new(),
            undo: None,
            results: search::Results::default(),
            sel: 0,
            ws,
            hover_glide: None,
            start_scroll: 0,
        }
    }

    pub fn dark(&self) -> bool {
        match self.cfg.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::Auto => self.status.dark,
        }
    }

    pub fn accent(&self) -> u32 {
        self.cfg.accent.or(self.status.accent).unwrap_or(0x4CC2FF)
    }

    pub fn push_meter(&mut self, s: meter::Sample) {
        self.cpu_hist.push_back(s.cpu);
        while self.cpu_hist.len() > 30 {
            self.cpu_hist.pop_front();
        }
        self.meter = s;
    }

    /// An icon by cache key ("app:<id>", "exe:<path>", "hwnd:<h>"), read once.
    pub fn icon(&mut self, key: &str, size: u32) -> Option<&Image> {
        let k = format!("{size}|{key}");
        if !self.icons.contains_key(&k) {
            let img = if let Some(id) = key.strip_prefix("app:") {
                icons::shell_icon(&format!("shell:AppsFolder\\{id}"), size)
            } else if let Some(p) = key.strip_prefix("exe:") {
                icons::file_icon(p, size)
            } else if let Some(h) = key.strip_prefix("hwnd:").and_then(|h| h.parse::<isize>().ok()) {
                icons::window_icon(windows::Win32::Foundation::HWND(h as *mut _)).and_then(|i| icons::hicon_to_image(i, size))
            } else if let Some(p) = key.strip_prefix("file:") {
                icons::file_icon(p, size)
            } else {
                None
            };
            self.icons.insert(k.clone(), img);
        }
        self.icons.get(&k).and_then(|x| x.as_ref())
    }

    /// Search; a wrong-layout fix replaces the query with the fixed text and keeps the typed one for undo.
    pub fn run_search(&mut self, fix_layout: bool) {
        self.results = search::run_opts(&self.query, &self.apps, &self.windows, true, fix_layout);
        if let Some(fixed) = self.results.layout_switched.clone() {
            self.undo = Some(std::mem::replace(&mut self.query, fixed));
        }
        self.sel = 0;
    }
}

/// Recent files from the shell's Recent folder: (name, target path) newest first.
pub fn recent_files(max: usize) -> Vec<(String, String)> {
    let Ok(appdata) = std::env::var("APPDATA") else { return vec![] };
    let dir = std::path::Path::new(&appdata).join(r"Microsoft\Windows\Recent");
    let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
    let mut v: Vec<(std::time::SystemTime, String, String)> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| {
            let t = e.metadata().ok()?.modified().ok()?;
            let name = e.path().file_stem()?.to_string_lossy().into_owned();
            Some((t, name, e.path().to_string_lossy().into_owned()))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(max).map(|(_, n, p)| (n, p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dock_order_pins_then_open() {
        let apps = vec![
            App { name: "Chrome".into(), id: "Chrome".into(), ..Default::default() },
            App { name: "Files".into(), id: "x".into(), path: r"C:\F\files.exe".into(), ..Default::default() },
        ];
        let w = |h: isize, group: &str, aumid: &str, exe: &str, seq: u64| WinInfo { hwnd: h, group: group.into(), aumid: aumid.into(), exe: exe.into(), seq, monitor: 1, ..Default::default() };
        let wins = vec![w(10, "Chrome", "Chrome", "chrome.exe", 3), w(11, r"c:\n\notepad.exe", "", r"C:\N\notepad.exe", 1), w(12, r"c:\f\files.exe", "", r"C:\F\files.exe", 2), w(13, "Chrome", "Chrome", "chrome.exe", 4)];
        let d = dock(&["x".into(), "Chrome".into()], &apps, &wins, 13, None);
        assert_eq!(d.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Files", "Chrome", "notepad"]);
        assert_eq!(d[1].windows, vec![10, 13]);
        assert!(d[1].active && !d[0].active);
        assert!(d[2].icon.starts_with("exe:"));
        // other monitor: pins stay, no windows
        let d = dock(&["x".into()], &apps, &wins, 0, Some(2));
        assert_eq!(d.len(), 1);
        assert!(d[0].windows.is_empty());
    }
    #[test]
    fn config_round_trip() {
        let dir = std::env::temp_dir().join(format!("rtb-bar-cfg-{}", std::process::id()));
        unsafe { std::env::set_var("RTB_DATA_DIR", &dir) };
        let c = Config { theme: ThemeMode::Light, accent: Some(0x123456), pins: vec!["a".into()], status_top: true, ..Default::default() };
        c.save();
        let (l, found) = Config::load();
        assert!(found);
        assert_eq!(l.theme, ThemeMode::Light);
        assert_eq!(l.accent, Some(0x123456));
        assert_eq!(l.pins, vec!["a".to_string()]);
        assert!(l.status_top && l.launcher_center);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
