//! Settings, kept in the usual config folder (the Python version kept them
//! next to the script; those are read once and carried over).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub hyperate_id: String,
    pub hyperate_api_key: String,
    pub lmu_api: String,
    /// how many times a second the game is asked where you are
    pub poll_hz: u32,
    /// the track is cut into chunks this long for the map and the hot spots
    pub segment_m: f64,
    /// watch to HypeRate delay: the heart rate is shifted back by this much
    pub hr_delay_s: f64,
    /// finish the session if the game goes quiet this long
    pub end_after_idle_s: f64,
    pub new_recording_each_session: bool,
    pub open_report: bool,
    /// when a session ends (you leave it, the game goes quiet, a new one starts) finish
    /// that file, then wait for the next session and carry on; only Stop ends it
    pub keep_recording: bool,
    /// start recording (waiting for the game) as soon as the window opens
    pub record_on_open: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { hyperate_id: String::new(), hyperate_api_key: String::new(), lmu_api: "127.0.0.1:6397".into(), poll_hz: 5, segment_m: 50.0, hr_delay_s: 7.0, end_after_idle_s: 60.0, new_recording_each_session: true, open_report: true, keep_recording: true, record_on_open: true }
    }
}

pub fn config_dir() -> PathBuf {
    if let Ok(d) = std::env::var("HEARTLAP_CONFIG_DIR") {
        return PathBuf::from(d);
    }
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("lmu-heart-rate")
}
pub fn sessions_dir() -> PathBuf {
    if let Ok(d) = std::env::var("HEARTLAP_SESSIONS_DIR") {
        return PathBuf::from(d);
    }
    dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join("Documents/LMU heart rate")
}

impl Settings {
    pub fn path() -> PathBuf {
        config_dir().join("settings.json")
    }

    pub fn load() -> (Settings, Option<String>) {
        if let Ok(b) = std::fs::read(Self::path()) {
            return (serde_json::from_slice(&b).unwrap_or_default(), None);
        }
        if let Some(home) = dirs::home_dir() {
            let old = home.join("linux-simracing-utils/lmu-heart-rate/config.json");
            if let Some(s) = std::fs::read_to_string(&old).ok().and_then(|t| import_old(&t)) {
                return (s, Some(format!("Brought over your settings from {}", old.display())));
            }
        }
        (Settings::default(), None)
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = p.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }

    /// "127.0.0.1:6397", however it was written in the settings.
    pub fn host(&self) -> String {
        let h = self.lmu_api.trim().trim_start_matches("http://").trim_end_matches('/').to_string();
        if h.contains(':') {
            h
        } else {
            format!("{h}:6397")
        }
    }
}

pub fn import_old(text: &str) -> Option<Settings> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let mut s = Settings::default();
    let str_of = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let num_of = |k: &str| v.get(k).and_then(|x| x.as_f64());
    s.hyperate_id = str_of("hyperate_id");
    s.hyperate_api_key = str_of("hyperate_api_key");
    if !str_of("lmu_api").is_empty() {
        s.lmu_api = str_of("lmu_api");
    }
    if let Some(n) = num_of("poll_hz") {
        s.poll_hz = n as u32;
    }
    if let Some(n) = num_of("segment_m") {
        s.segment_m = n;
    }
    if let Some(n) = num_of("hr_delay_s") {
        s.hr_delay_s = n;
    }
    if let Some(n) = num_of("end_after_idle_s") {
        s.end_after_idle_s = n;
    }
    if let Some(b) = v.get("new_recording_each_session").and_then(|x| x.as_bool()) {
        s.new_recording_each_session = b;
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_carry_over() {
        let s = import_old(r#"{"hyperate_id":"D9EB6","hyperate_api_key":"abc","lmu_api":"http://127.0.0.1:6397","poll_hz":5,"segment_m":50,"hr_delay_s":16.0,"end_after_idle_s":60,"new_recording_each_session":true}"#).unwrap();
        assert_eq!(s.hyperate_id, "D9EB6");
        assert_eq!(s.hr_delay_s, 16.0);
        assert_eq!(s.host(), "127.0.0.1:6397");
    }

    #[test]
    fn host_is_tidied_however_it_is_written() {
        let mut s = Settings::default();
        for (given, want) in [("http://127.0.0.1:6397/", "127.0.0.1:6397"), ("127.0.0.1", "127.0.0.1:6397"), ("  localhost:6397 ", "localhost:6397")] {
            s.lmu_api = given.into();
            assert_eq!(s.host(), want);
        }
    }
}
