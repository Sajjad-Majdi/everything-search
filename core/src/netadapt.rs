//! Network adapters in search (Sajjad 2026-12-02: «صفحه تغییر dns و ip ... با یک سرچ و یک کلیک»): one «IP and DNS
//! · <adapter>» row per adapter (Wi-Fi and Ethernet first).
//!
//! Windows has no command that opens the "Internet Protocol Version 4 (TCP/IPv4) Properties" dialog itself: it is
//! opened by netshell's adapter Properties sheet (a double-click on the TCP/IPv4 item), with no tab argument, no
//! rundll32 entry and no documented API. So the row opens that adapter's Properties dialog through the shell: the
//! adapter's item in the Network Connections folder (FOLDERID_ConnectionsFolder), verb "properties". TCP/IPv4 is one
//! double-click away there. When the item is not found, Network Connections (ncpa.cpl) opens instead.
use crate::settings::{Kind, Mode, Setting};
use crate::util::*;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::*;

/// Ids of adapter rows: "net:ip:<connection name>".
pub const PREFIX: &str = "net:ip:";

#[derive(Clone, Debug)]
pub struct Adapter {
    /// the connection name ("Wi-Fi", "Ethernet 2"): the Network Connections folder shows the same name
    pub name: String,
    pub desc: String,
    pub wifi: bool,
    pub ethernet: bool,
    pub up: bool,
}

/// The adapters, Wi-Fi and Ethernet first, connected ones first (read again after 20 s; search calls it per key).
pub fn list() -> Vec<Adapter> {
    static CACHE: Mutex<Option<(Instant, Vec<Adapter>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = c.as_ref() {
        if t.elapsed() < Duration::from_secs(20) {
            return v.clone();
        }
    }
    let v = read();
    *c = Some((Instant::now(), v.clone()));
    v
}

fn read() -> Vec<Adapter> {
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::Networking::WinSock::AF_UNSPEC;
    let mut out = vec![];
    unsafe {
        let mut sz = 32 * 1024u32;
        let mut buf = vec![0u8; sz as usize];
        let flags = GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut r = GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(buf.as_mut_ptr() as *mut _), &mut sz);
        if r == ERROR_BUFFER_OVERFLOW.0 {
            buf = vec![0u8; sz as usize];
            r = GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(buf.as_mut_ptr() as *mut _), &mut sz);
        }
        if r != 0 {
            return out;
        }
        let mut p = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !p.is_null() {
            let a = &*p;
            let name = a.FriendlyName.to_string().unwrap_or_default();
            let desc = a.Description.to_string().unwrap_or_default();
            let t = a.IfType;
            // loopback (24) and tunnels (131) are not in Network Connections; nor the hidden Wi-Fi Direct and kernel
            // debug adapters ("Local Area Connection* 1")
            if t != 24 && t != 131 && !name.is_empty() && !name.contains('*') {
                let d = desc.to_lowercase();
                let virt = ["virtual", "bluetooth", "hyper-v", "vpn", "tap-", "wireguard", "wintun", "vmware", "virtualbox"].iter().any(|k| d.contains(k));
                out.push(Adapter { name, desc, wifi: t == 71 && !virt, ethernet: t == 6 && !virt, up: a.OperStatus == windows::Win32::NetworkManagement::Ndis::IfOperStatusUp });
            }
            p = a.Next;
        }
    }
    out.sort_by_key(|a| (!(a.wifi || a.ethernet), !a.up));
    out
}

/// The Settings page for DNS when no adapter row fits: Ethernet when a cable is in use, else Wi-Fi.
pub fn dns_page() -> &'static str {
    if list().iter().any(|a| a.ethernet && a.up) { "ms-settings:network-ethernet" } else { "ms-settings:network-wifi" }
}

const WORDS: &[&str] = &[
    "ip", "ip address", "ipv4", "ipv6", "tcp/ip", "tcp ip", "tcp ipv4", "dns", "dns server", "dns servers", "nameserver", "preferred dns",
    "gateway", "default gateway", "subnet", "subnet mask", "static ip", "set static ip", "dhcp", "adapter properties", "network adapter properties",
    "internet protocol version 4", "آی پی", "آیپی", "آی‌پی", "دی ان اس", "دی‌ان‌اس", "آدرس آی پی", "آی پی ثابت", "گیت وی", "دروازه پیش فرض",
    "ساب نت", "پروتکل اینترنت", "ویژگی‌های کارت شبکه", "تنظیمات کارت شبکه",
];

/// The row of adapter `name` (made once per name; a few adapters per PC, so they are kept for the app's life).
pub fn setting(name: &str) -> &'static Setting {
    static SETS: Mutex<Vec<&'static Setting>> = Mutex::new(Vec::new());
    let id = format!("{PREFIX}{name}");
    let mut v = SETS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = v.iter().find(|s| s.id == id) {
        return s;
    }
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let id: &'static str = leak(id);
    let s: &'static Setting = Box::leak(Box::new(Setting { id, en: leak(format!("IP and DNS · {name}")), fa: leak(format!("آی‌پی و DNS · {name}")), words: WORDS, uri: id, kind: Kind::Link, admin: false }));
    v.push(s);
    s
}

/// The rows of the adapters on this PC, in `list` order.
pub fn settings() -> Vec<&'static Setting> {
    list().iter().map(|a| setting(&a.name)).collect()
}

/// The Network Connections folder and the item of connection `name` (absolute PIDL, free with ILFree).
unsafe fn find_item(name: &str) -> Res<Option<(IShellFolder, *mut ITEMIDLIST, *mut ITEMIDLIST)>> {
    unsafe {
        let root = SHGetKnownFolderIDList(&FOLDERID_ConnectionsFolder, KF_FLAG_DEFAULT.0 as u32, None).map_err(|e| format!("Network Connections folder: {}", e.message()))?;
        let desk = SHGetDesktopFolder().map_err(|e| e.message())?;
        let folder: IShellFolder = desk.BindToObject(root, None).map_err(|e| format!("bind Network Connections: {}", e.message()))?;
        let mut en: Option<IEnumIDList> = None;
        let _ = folder.EnumObjects(windows::Win32::Foundation::HWND::default(), (SHCONTF_FOLDERS.0 | SHCONTF_NONFOLDERS.0) as u32, &mut en);
        let Some(en) = en else {
            ILFree(Some(root));
            return Err("cannot list Network Connections".into());
        };
        loop {
            let mut item = [std::ptr::null_mut::<ITEMIDLIST>(); 1];
            let mut got = 0u32;
            if en.Next(&mut item, Some(&mut got)).is_err() || got == 0 || item[0].is_null() {
                break;
            }
            let mut sr = STRRET::default();
            let mut shown = String::new();
            if folder.GetDisplayNameOf(item[0], SHGDN_NORMAL, &mut sr).is_ok() {
                let mut p = windows::core::PWSTR::null();
                if StrRetToStrW(&mut sr, Some(item[0]), &mut p).is_ok() {
                    shown = take_pwstr(p);
                }
            }
            if shown.eq_ignore_ascii_case(name) {
                return Ok(Some((folder, root, item[0])));
            }
            ILFree(Some(item[0]));
        }
        ILFree(Some(root));
        Ok(None)
    }
}

/// The verbs of the item (its context menu, not invoked): proof that "properties" is there.
unsafe fn verbs(folder: &IShellFolder, item: *const ITEMIDLIST) -> Vec<String> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut out = vec![];
    unsafe {
        let Ok(cm) = folder.GetUIObjectOf::<IContextMenu>(windows::Win32::Foundation::HWND::default(), &[item], None) else { return out };
        let Ok(menu) = CreatePopupMenu() else { return out };
        if cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL).is_ok() {
            for i in 0..GetMenuItemCount(Some(menu)).max(0) {
                let id = GetMenuItemID(menu, i);
                if id == u32::MAX || id < 1 {
                    continue;
                }
                let mut b = [0u16; 128];
                if cm.GetCommandString((id - 1) as usize, GCS_VERBW, None, windows::core::PSTR(b.as_mut_ptr() as *mut u8), b.len() as u32).is_ok() {
                    let v = from_wide(&b);
                    if !v.is_empty() {
                        out.push(v);
                    }
                }
            }
        }
        let _ = DestroyMenu(menu);
    }
    out
}

/// Proof without opening anything: is the adapter's item in Network Connections, and does it have "properties".
pub fn resolve(name: &str) -> Res<Value> {
    let _c = Com::init();
    unsafe {
        match find_item(name)? {
            Some((folder, root, item)) => {
                let v = verbs(&folder, item);
                ILFree(Some(root));
                ILFree(Some(item));
                Ok(json!({"adapter": name, "found": true, "verbs": v, "has_properties": v.iter().any(|x| x.eq_ignore_ascii_case("properties"))}))
            }
            None => Ok(json!({"adapter": name, "found": false})),
        }
    }
}

/// Open the Properties dialog of adapter `name` (the TCP/IPv4 item is one double-click away there).
pub fn open_properties(name: &str, mode: Mode) -> Res<Value> {
    if mode == Mode::DryRun {
        return Ok(json!({"dry_run": true, "would": format!("open the Properties of network connection \"{name}\" (Network Connections item, verb properties); TCP/IPv4 is one double-click away")}));
    }
    let _c = Com::init();
    unsafe {
        if let Ok(Some((folder, root, item))) = find_item(name) {
            let abs = ILCombine(Some(root), Some(item));
            ILFree(Some(root));
            ILFree(Some(item));
            drop(folder);
            let mut sei = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_INVOKEIDLIST | SEE_MASK_NOASYNC,
                lpVerb: windows::core::w!("properties"),
                lpIDList: abs as *mut _,
                nShow: windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL.0,
                ..Default::default()
            };
            let r = ShellExecuteExW(&mut sei);
            ILFree(Some(abs));
            if r.is_ok() {
                return Ok(json!({"opened": format!("{PREFIX}{name}")}));
            }
        }
    }
    // not found (renamed, removed): the Network Connections folder
    crate::setcat::open("run:ncpa.cpl", Mode::Apply).map(|_| json!({"opened": "run:ncpa.cpl", "adapter_not_found": name}))
}
