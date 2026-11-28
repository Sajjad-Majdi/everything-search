//! Live activities from other programs: scripts send progress to the bar through a named pipe
//! (`rtb progress "AIVA" 0.3 --detail "epoch 3/10"`, `rtb done AIVA`, `rtb fail AIVA --error "..." --log x.txt`).
//!
//! Pipe `\\.\pipe\rust-taskbar` (or `\\.\pipe\LOCAL\...` under a packaged parent); `RTB_PIPE` overrides the name so
//! tests never meet the real bar. One JSON line per connection, one JSON reply.
//! Rules (plan): finished shows ~6 s then leaves; failed stays until dismissed; order failed > running > finished.
use crate::util::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::core::PCWSTR;

pub const PIPE: &str = "rust-taskbar";
pub const DONE_HOLD: Duration = Duration::from_secs(6);

pub fn pipe_name() -> String {
    std::env::var("RTB_PIPE").ok().filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or_else(|| PIPE.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Running,
    Done,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Activity {
    pub name: String,
    /// 0..1, None = no number yet (spinner)
    pub value: Option<f64>,
    pub detail: String,
    pub state: State,
    pub error: String,
    pub log: String,
    pub started: Instant,
    pub updated: Instant,
    /// the bar holds a finished one while the pointer is on it
    pub hovered: bool,
}

impl Activity {
    pub fn json(&self) -> Value {
        json!({
            "name": self.name, "value": self.value, "detail": self.detail,
            "state": match self.state { State::Running => "running", State::Done => "done", State::Failed => "failed" },
            "error": self.error, "log": self.log, "age_s": self.updated.elapsed().as_secs_f64(),
            "eta_s": self.eta_s(),
        })
    }
    /// Time left from the speed so far (None until there is a value past 2%).
    pub fn eta_s(&self) -> Option<f64> {
        let v = self.value?;
        if self.state != State::Running || !(0.02..1.0).contains(&v) {
            return None;
        }
        let spent = self.updated.duration_since(self.started).as_secs_f64();
        (spent > 1.0).then(|| spent * (1.0 - v) / v)
    }
}

#[derive(Default)]
pub struct Activities {
    pub list: Vec<Activity>,
}

/// "0.3", "30%", "3/10" -> 0..1
pub fn parse_value(s: &str) -> Option<f64> {
    let s = to_ascii_digits(s.trim());
    let v = if let Some(p) = s.strip_suffix('%') {
        p.trim().parse::<f64>().ok()? / 100.0
    } else if let Some((a, b)) = s.split_once('/') {
        let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        if b <= 0.0 {
            return None;
        }
        a / b
    } else {
        let v: f64 = s.parse().ok()?;
        if v > 1.0 && v <= 100.0 { v / 100.0 } else { v }
    };
    v.is_finite().then(|| v.clamp(0.0, 1.0))
}

impl Activities {
    fn get(&mut self, name: &str) -> &mut Activity {
        if let Some(i) = self.list.iter().position(|a| a.name == name) {
            return &mut self.list[i];
        }
        let now = Instant::now();
        self.list.push(Activity { name: name.into(), value: None, detail: String::new(), state: State::Running, error: String::new(), log: String::new(), started: now, updated: now, hovered: false });
        self.list.last_mut().unwrap()
    }

    /// Apply one message; returns the reply.
    pub fn handle(&mut self, msg: &Value) -> Value {
        let cmd = msg["cmd"].as_str().unwrap_or("");
        let name = msg["name"].as_str().unwrap_or("").trim().chars().take(60).collect::<String>();
        if cmd != "list" && name.is_empty() {
            return json!({"ok": false, "error": "name is needed"});
        }
        let now = Instant::now();
        match cmd {
            "progress" => {
                let a = self.get(&name);
                if a.state != State::Running {
                    // a new run with the same name
                    a.started = now;
                    a.error.clear();
                }
                a.state = State::Running;
                a.value = msg["value"].as_f64().map(|v| v.clamp(0.0, 1.0)).or_else(|| msg["value"].as_str().and_then(parse_value)).or(a.value);
                if let Some(d) = msg["detail"].as_str() {
                    a.detail = d.chars().take(200).collect();
                }
                a.updated = now;
            }
            "done" => {
                let a = self.get(&name);
                a.state = State::Done;
                a.value = Some(1.0);
                if let Some(d) = msg["detail"].as_str() {
                    a.detail = d.chars().take(200).collect();
                }
                a.updated = now;
            }
            "fail" => {
                let a = self.get(&name);
                a.state = State::Failed;
                a.error = msg["error"].as_str().unwrap_or("").chars().take(2000).collect();
                a.log = msg["log"].as_str().unwrap_or("").into();
                a.updated = now;
            }
            "clear" | "dismiss" => self.list.retain(|a| a.name != name),
            "list" => {}
            _ => return json!({"ok": false, "error": format!("unknown command {cmd}")}),
        }
        json!({"ok": true, "activities": self.sorted().iter().map(|a| a.json()).collect::<Vec<_>>()})
    }

    /// Drop finished ones after DONE_HOLD (not while hovered). Failed ones stay.
    pub fn expire(&mut self, now: Instant) -> bool {
        let n = self.list.len();
        self.list.retain(|a| !(a.state == State::Done && !a.hovered && now.duration_since(a.updated) >= DONE_HOLD));
        n != self.list.len()
    }

    /// Most important first: failed > running > finished; newest first inside.
    pub fn sorted(&self) -> Vec<&Activity> {
        let rank = |a: &Activity| match a.state {
            State::Failed => 0,
            State::Running => 1,
            State::Done => 2,
        };
        let mut v: Vec<&Activity> = self.list.iter().collect();
        v.sort_by(|a, b| rank(a).cmp(&rank(b)).then(b.updated.cmp(&a.updated)));
        v
    }
}

// ---------------------------------------------------------------------------------------------------------------
// pipe

fn full(name: &str, local: bool) -> String {
    if local { format!(r"\\.\pipe\LOCAL\{name}") } else { format!(r"\\.\pipe\{name}") }
}

fn open(p: &str) -> windows::core::Result<HANDLE> {
    let w = wide(p);
    unsafe { CreateFileW(PCWSTR(w.as_ptr()), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }
}

/// Send one message to the bar; returns its reply. Gives up after about a second when no bar runs.
pub fn send(msg: &Value) -> Res<Value> {
    let name = pipe_name();
    let mut h = Err(windows::core::Error::empty());
    for _ in 0..20 {
        h = open(&full(&name, false)).or_else(|_| open(&full(&name, true)));
        if h.is_ok() {
            break;
        }
        let w = wide(&full(&name, false));
        if !unsafe { WaitNamedPipeW(PCWSTR(w.as_ptr()), 25) }.as_bool() {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    let h = h.map_err(|_| "Rust Taskbar is not running".to_string())?;
    let line = msg.to_string();
    unsafe {
        let mut n = 0u32;
        let r = WriteFile(h, Some(line.as_bytes()), Some(&mut n), None);
        if r.is_err() {
            let _ = CloseHandle(h);
            return Err("write failed".into());
        }
        let mut out = vec![];
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut got = 0u32;
            let r = ReadFile(h, Some(&mut buf), Some(&mut got), None);
            out.extend_from_slice(&buf[..got as usize]);
            match r {
                Ok(()) => break,
                Err(e) if e.code().0 as u32 == 0x800700EA => continue, // ERROR_MORE_DATA
                Err(e) => {
                    let _ = CloseHandle(h);
                    return Err(e.message());
                }
            }
        }
        let _ = CloseHandle(h);
        serde_json::from_slice(&out).map_err(|e| format!("bad reply: {e}"))
    }
}

fn create(p: &str) -> HANDLE {
    let w = wide(p);
    unsafe { CreateNamedPipeW(PCWSTR(w.as_ptr()), PIPE_ACCESS_DUPLEX, PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 4, 1 << 16, 1 << 16, 0, None) }
}

/// Serve the pipe on this thread until `stop` is set (a last connection wakes it). `on_change` runs after each
/// accepted message (the bar redraws).
pub fn serve(store: Arc<Mutex<Activities>>, stop: Arc<AtomicBool>, on_change: impl Fn()) {
    let name = pipe_name();
    let mut cur = full(&name, false);
    while !stop.load(Ordering::SeqCst) {
        unsafe {
            let mut h = create(&cur);
            if h.is_invalid() && !cur.contains("LOCAL") {
                cur = full(&name, true);
                h = create(&cur);
            }
            if h.is_invalid() {
                return;
            }
            if ConnectNamedPipe(h, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED {
                let mut buf = vec![0u8; 1 << 16];
                let mut got = 0u32;
                if ReadFile(h, Some(&mut buf), Some(&mut got), None).is_ok() && !stop.load(Ordering::SeqCst) {
                    let reply = match serde_json::from_slice::<Value>(&buf[..got as usize]) {
                        Ok(m) => store.lock().map(|mut s| s.handle(&m)).unwrap_or_else(|_| json!({"ok": false})),
                        Err(e) => json!({"ok": false, "error": format!("bad JSON: {e}")}),
                    };
                    let s = reply.to_string();
                    let mut n = 0u32;
                    let _ = WriteFile(h, Some(s.as_bytes()), Some(&mut n), None);
                    let _ = FlushFileBuffers(h);
                    on_change();
                }
                let _ = DisconnectNamedPipe(h);
            }
            let _ = CloseHandle(h);
        }
    }
}

/// Stop the serving thread for good: wake it, and cancel a read that a silent client holds open (a connected
/// client that sends nothing would block ReadFile, and so the bar's quit, forever).
pub fn stop_thread(t: std::thread::JoinHandle<()>) {
    use std::os::windows::io::AsRawHandle;
    wake();
    for _ in 0..40 {
        if t.is_finished() {
            break;
        }
        unsafe {
            let _ = windows::Win32::System::IO::CancelSynchronousIo(HANDLE(t.as_raw_handle()));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if t.is_finished() {
        let _ = t.join();
    }
}

/// Wake a serving thread so it sees `stop`.
pub fn wake() {
    let name = pipe_name();
    if let Ok(h) = open(&full(&name, false)).or_else(|_| open(&full(&name, true))) {
        unsafe {
            let mut n = 0u32;
            let _ = WriteFile(h, Some(b"{}"), Some(&mut n), None);
            let _ = CloseHandle(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values() {
        assert_eq!(parse_value("0.3"), Some(0.3));
        assert_eq!(parse_value("30%"), Some(0.3));
        assert_eq!(parse_value("3/10"), Some(0.3));
        assert_eq!(parse_value("45"), Some(0.45));
        assert_eq!(parse_value("۳/۱۰"), Some(0.3));
        assert_eq!(parse_value("x"), None);
        assert_eq!(parse_value("3/0"), None);
        assert_eq!(parse_value("150%"), Some(1.0));
    }
    #[test]
    fn lifecycle_and_order() {
        let mut s = Activities::default();
        s.handle(&json!({"cmd": "progress", "name": "AIVA", "value": 0.3, "detail": "epoch 3/10"}));
        s.handle(&json!({"cmd": "progress", "name": "Backup", "value": "50%"}));
        s.handle(&json!({"cmd": "fail", "name": "Backup", "error": "disk full", "log": "C:\\x.log"}));
        s.handle(&json!({"cmd": "done", "name": "Copy"}));
        let order: Vec<&str> = s.sorted().iter().map(|a| a.name.as_str()).collect();
        assert_eq!(order, ["Backup", "AIVA", "Copy"]);
        assert_eq!(s.list.iter().find(|a| a.name == "AIVA").unwrap().detail, "epoch 3/10");
        // finished leaves after the hold, failed stays
        let later = Instant::now() + DONE_HOLD + Duration::from_millis(10);
        assert!(s.expire(later));
        let names: Vec<&str> = s.list.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["AIVA", "Backup"]);
        // hovered finished one stays
        s.handle(&json!({"cmd": "done", "name": "AIVA"}));
        s.list.iter_mut().for_each(|a| a.hovered = a.name == "AIVA");
        assert!(!s.expire(later + DONE_HOLD));
        s.handle(&json!({"cmd": "dismiss", "name": "Backup"}));
        assert_eq!(s.list.len(), 1);
        assert_eq!(s.handle(&json!({"cmd": "progress"}))["ok"], false);
    }
}
