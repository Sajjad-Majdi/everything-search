//! Media playing now, from Windows' media sessions (GlobalSystemMediaTransportControlsSessionManager), with
//! play/pause/next/previous. Commands take `Mode`; tests and probes never send one.
use crate::settings::Mode;
use crate::util::Res;
use serde_json::{Value, json};
use windows::Media::Control::*;

#[derive(Clone, Debug, Default)]
pub struct Track {
    /// AUMID of the app playing (e.g. "Chrome", "Spotify.exe")
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// "playing" | "paused" | "stopped" | "changing" | "closed" | "opened"
    pub status: String,
    pub position_s: f64,
    pub duration_s: f64,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub has_art: bool,
}

impl Track {
    pub fn json(&self) -> Value {
        json!({
            "app": self.app, "title": self.title, "artist": self.artist, "album": self.album, "status": self.status,
            "position_s": self.position_s, "duration_s": self.duration_s, "can_play_pause": self.can_play_pause,
            "can_next": self.can_next, "can_previous": self.can_previous, "has_art": self.has_art,
        })
    }
}

fn manager() -> Res<GlobalSystemMediaTransportControlsSessionManager> {
    GlobalSystemMediaTransportControlsSessionManager::RequestAsync().map_err(|e| e.message())?.get().map_err(|e| e.message())
}

fn read(s: &GlobalSystemMediaTransportControlsSession) -> Track {
    let mut t = Track { app: s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default(), ..Default::default() };
    if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|op| op.get()) {
        t.title = p.Title().map(|h| h.to_string()).unwrap_or_default();
        t.artist = p.Artist().map(|h| h.to_string()).unwrap_or_default();
        t.album = p.AlbumTitle().map(|h| h.to_string()).unwrap_or_default();
        t.has_art = p.Thumbnail().is_ok();
    }
    if let Ok(pi) = s.GetPlaybackInfo() {
        t.status = match pi.PlaybackStatus() {
            Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing) => "playing",
            Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused) => "paused",
            Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped) => "stopped",
            Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing) => "changing",
            Ok(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Opened) => "opened",
            _ => "closed",
        }
        .into();
        if let Ok(c) = pi.Controls() {
            t.can_play_pause = c.IsPlayPauseToggleEnabled().unwrap_or(false);
            t.can_next = c.IsNextEnabled().unwrap_or(false);
            t.can_previous = c.IsPreviousEnabled().unwrap_or(false);
        }
    }
    if let Ok(tl) = s.GetTimelineProperties() {
        // TimeSpan = 100 ns ticks
        t.position_s = tl.Position().map(|d| d.Duration as f64 / 1e7).unwrap_or(0.0);
        let end = tl.EndTime().map(|d| d.Duration as f64 / 1e7).unwrap_or(0.0);
        let start = tl.StartTime().map(|d| d.Duration as f64 / 1e7).unwrap_or(0.0);
        t.duration_s = (end - start).max(0.0);
    }
    t
}

/// The current session (the one Windows shows in its own media flyout), if any.
pub fn current() -> Res<Option<Track>> {
    let m = manager()?;
    Ok(m.GetCurrentSession().ok().map(|s| read(&s)))
}

/// Every media session.
pub fn all() -> Res<Vec<Track>> {
    let m = manager()?;
    let list = m.GetSessions().map_err(|e| e.message())?;
    Ok(list.into_iter().map(|s| read(&s)).collect())
}

/// play_pause | play | pause | next | previous on the current session.
pub fn command(what: &str, mode: Mode) -> Res<Value> {
    if !["play_pause", "play", "pause", "next", "previous"].contains(&what) {
        return Err("unknown media command".into());
    }
    let m = manager()?;
    let s = m.GetCurrentSession().map_err(|_| "nothing is playing".to_string())?;
    let t = read(&s);
    if mode == Mode::DryRun {
        return Ok(json!({"dry_run": true, "would": format!("{what} on {} ({})", t.app, t.title)}));
    }
    let op = match what {
        "play_pause" => s.TryTogglePlayPauseAsync(),
        "play" => s.TryPlayAsync(),
        "pause" => s.TryPauseAsync(),
        "next" => s.TrySkipNextAsync(),
        _ => s.TrySkipPreviousAsync(),
    }
    .map_err(|e| e.message())?;
    let ok = op.get().map_err(|e| e.message())?;
    Ok(json!({"sent": what, "accepted": ok}))
}

/// Album art of the current session as encoded bytes (usually PNG/JPEG), for the bar to decode.
pub fn art() -> Res<Vec<u8>> {
    use windows::Storage::Streams::*;
    let m = manager()?;
    let s = m.GetCurrentSession().map_err(|_| "nothing is playing".to_string())?;
    let p = s.TryGetMediaPropertiesAsync().map_err(|e| e.message())?.get().map_err(|e| e.message())?;
    let r = p.Thumbnail().map_err(|_| "no art".to_string())?;
    let st = r.OpenReadAsync().map_err(|e| e.message())?.get().map_err(|e| e.message())?;
    let n = st.Size().map_err(|e| e.message())? as u32;
    let reader = DataReader::CreateDataReader(&st).map_err(|e| e.message())?;
    reader.LoadAsync(n).map_err(|e| e.message())?.get().map_err(|e| e.message())?;
    let mut buf = vec![0u8; n as usize];
    reader.ReadBytes(&mut buf).map_err(|e| e.message())?;
    Ok(buf)
}
