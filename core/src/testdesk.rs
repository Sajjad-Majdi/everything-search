//! Hidden desktops for tests: windows made there never show on the owner's screen. A thread with no windows
//! moves onto it with `enter`; child processes start on it with `spawn`.
use crate::util::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::core::{PCWSTR, PWSTR};

pub struct HiddenDesktop {
    h: HDESK,
    pub name: String,
}

impl HiddenDesktop {
    pub fn create(name: &str) -> Res<HiddenDesktop> {
        let n = wide(name);
        let h = unsafe { CreateDesktopW(PCWSTR(n.as_ptr()), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0), 0x10000000 /* GENERIC_ALL */, None) }
            .map_err(|e| format!("CreateDesktop: {}", e.message()))?;
        Ok(HiddenDesktop { h, name: name.to_string() })
    }

    /// Move the calling thread onto this desktop (the thread must not own windows or hooks yet).
    pub fn enter(&self) -> Res<()> {
        unsafe { SetThreadDesktop(self.h) }.map_err(|e| format!("SetThreadDesktop: {}", e.message()))
    }

    /// "WinSta0\<name>" for STARTUPINFO.lpDesktop.
    pub fn full_name(&self) -> String {
        format!("{}\\{}", window_station(), self.name)
    }

    /// Start a process on this desktop. Returns (process handle, pid).
    pub fn spawn(&self, cmdline: &str) -> Res<(HANDLE, u32)> {
        let mut cw = wide(cmdline);
        let mut desk = wide(&self.full_name());
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(desk.as_mut_ptr()), ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        unsafe {
            CreateProcessW(None, Some(PWSTR(cw.as_mut_ptr())), None, None, false, CREATE_NO_WINDOW, None, PCWSTR::null(), &si, &mut pi)
                .map_err(|e| format!("CreateProcess: {}", e.message()))?;
            let _ = CloseHandle(pi.hThread);
        }
        Ok((pi.hProcess, pi.dwProcessId))
    }
}

// a desktop handle may be used from any thread of the process
unsafe impl Send for HiddenDesktop {}
unsafe impl Sync for HiddenDesktop {}

impl Drop for HiddenDesktop {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseDesktop(self.h);
        }
    }
}

fn window_station() -> String {
    unsafe {
        let Ok(ws) = GetProcessWindowStation() else { return "WinSta0".into() };
        let mut b = [0u16; 128];
        let mut need = 0u32;
        if GetUserObjectInformationW(HANDLE(ws.0), UOI_NAME, Some(b.as_mut_ptr() as *mut _), 256, Some(&mut need)).is_ok() {
            from_wide(&b)
        } else {
            "WinSta0".into()
        }
    }
}

/// Name of the calling thread's desktop.
pub fn current_desktop() -> String {
    unsafe {
        let Ok(d) = GetThreadDesktop(GetCurrentThreadId()) else { return String::new() };
        let mut b = [0u16; 128];
        let mut need = 0u32;
        if GetUserObjectInformationW(HANDLE(d.0), UOI_NAME, Some(b.as_mut_ptr() as *mut _), 256, Some(&mut need)).is_ok() { from_wide(&b) } else { String::new() }
    }
}

/// Pump this thread's messages for `ms` (windows owned by a test thread must answer cross-process calls).
pub fn pump_for(ms: u64) {
    use windows::Win32::UI::WindowsAndMessaging::*;
    let t0 = std::time::Instant::now();
    let mut msg = MSG::default();
    while t0.elapsed().as_millis() < ms as u128 {
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Pump until `f` is true or `ms` passed. Returns whether `f` became true.
pub fn pump_until(ms: u64, mut f: impl FnMut() -> bool) -> bool {
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_millis() < ms as u128 {
        if f() {
            return true;
        }
        pump_for(15);
    }
    f()
}
