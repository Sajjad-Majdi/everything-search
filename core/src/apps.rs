//! Installed apps from shell:AppsFolder (what Start's "All apps" lists): name, id (AUMID or a path with a known
//! folder prefix), and the exe path when there is one. Icons: `icons::shell_icon("shell:AppsFolder\<id>")`.
use crate::util::*;
use serde_json::{Value, json};
use windows::Win32::UI::Shell::*;
use windows::core::{GUID, PCWSTR};

#[derive(Clone, Debug, Default)]
pub struct App {
    pub name: String,
    /// parsing name inside AppsFolder: an AUMID ("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Chrome") or a
    /// path that may start with a known-folder GUID ("{6D809377-...}\Foo\foo.exe")
    pub id: String,
    /// the id with its known-folder GUID turned into a real path (desktop apps), else empty
    pub path: String,
    /// packaged (Store / MSIX) app
    pub packaged: bool,
}

impl App {
    pub fn json(&self) -> Value {
        json!({"name": self.name, "id": self.id, "path": self.path, "packaged": self.packaged})
    }
    /// Grouping key matching `winlist::WinInfo::group`: the AUMID, or the exe path in lower case.
    pub fn group_key(&self) -> String {
        if !self.path.is_empty() { self.path.to_lowercase() } else { self.id.clone() }
    }
    /// What starts it.
    pub fn launch_target(&self) -> String {
        format!("shell:AppsFolder\\{}", self.id)
    }
}

/// "{GUID}\rest" -> known folder path + "\rest".
pub fn resolve_known_folder(id: &str) -> Option<String> {
    let close = id.find('}')?;
    if !id.starts_with('{') {
        return None;
    }
    let g = GUID::try_from(&id[1..close]).ok()?;
    unsafe {
        let p = SHGetKnownFolderPath(&g, KF_FLAG_DEFAULT, None).ok()?;
        let base = take_pwstr(p);
        Some(format!("{base}{}", &id[close + 1..]))
    }
}

/// Is `id` an AUMID of a packaged app ("Family_publisherid!App")?
pub fn is_packaged_id(id: &str) -> bool {
    id.contains('!') && id.contains('_') && !id.contains('\\')
}

/// Every app in AppsFolder, sorted by name (case-insensitive). Call with COM initialised.
pub fn list() -> Res<Vec<App>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None).map_err(|e| e.message())?;
        let en: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems).map_err(|e| e.message())?;
        let mut out = vec![];
        loop {
            let mut items: [Option<IShellItem>; 32] = Default::default();
            let mut got = 0u32;
            let hr = en.Next(&mut items, Some(&mut got));
            for it in items.iter().take(got as usize).flatten() {
                let name = it.GetDisplayName(SIGDN_NORMALDISPLAY).map(take_pwstr).unwrap_or_default();
                let id = it.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(take_pwstr).unwrap_or_default();
                if name.is_empty() || id.is_empty() {
                    continue;
                }
                let mut path = if id.starts_with('{') {
                    resolve_known_folder(&id).unwrap_or_default()
                } else if id.len() > 2 && id.as_bytes()[1] == b':' {
                    id.clone()
                } else {
                    String::new()
                };
                // a shortcut with its own AUMID ("WinTools.RustFileExplorer"): its exe, so its windows match it
                if path.is_empty() && !is_packaged_id(&id) {
                    use windows::core::Interface;
                    if let Ok(i2) = it.cast::<IShellItem2>() {
                        if let Ok(p) = i2.GetString(&windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath) {
                            let t = take_pwstr(p);
                            if t.to_lowercase().ends_with(".exe") {
                                path = t;
                            }
                        }
                    }
                }
                out.push(App { packaged: is_packaged_id(&id), name, id, path });
            }
            if hr.is_err() || got == 0 {
                break;
            }
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        Ok(out)
    }
}

/// Start an app. `dry`: only say what would run.
pub fn launch(id: &str, dry: bool) -> Res<String> {
    let target = format!("shell:AppsFolder\\{id}");
    if dry {
        return Ok(format!("would open {target}"));
    }
    let wt = wide(&target);
    let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), PCWSTR(wt.as_ptr()), PCWSTR::null(), PCWSTR::null(), windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(format!("opened {target}")) } else { Err(format!("could not open {target}")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packaged_ids() {
        assert!(is_packaged_id("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        assert!(!is_packaged_id("Chrome"));
        assert!(!is_packaged_id("{6D809377-6AF0-444B-8957-A3773F02200E}\\a_b\\x!.exe"));
    }
    #[test]
    fn known_folder_paths() {
        let _c = Com::init();
        // FOLDERID_System
        let p = resolve_known_folder("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\notepad.exe").unwrap();
        assert!(p.to_lowercase().ends_with("\\system32\\notepad.exe"), "{p}");
        assert!(resolve_known_folder("Chrome").is_none());
    }
}
