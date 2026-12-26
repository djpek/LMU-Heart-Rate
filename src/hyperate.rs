//! HypeRate's websocket (the same ID and key the VRChat chatbox uses).
//! It speaks Phoenix channels: join a topic, then `hr_update` messages arrive.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Off,
    NoKey,
    Connecting,
    Connected,
    Retrying(String),
    Fake,
}

#[derive(Default)]
struct Inner {
    bpm: Option<u16>,
    at: Option<Instant>,
    state: Option<State>,
}

/// The live heart rate. Clone it freely: all clones see the same reading.
#[derive(Clone)]
pub struct Heart {
    inner: Arc<Mutex<Inner>>,
    stop: Arc<AtomicBool>,
}

impl Default for Heart {
    fn default() -> Self {
        Heart { inner: Default::default(), stop: Arc::new(AtomicBool::new(false)) }
    }
}

impl Heart {
    /// The current reading, or None if nothing has arrived for 15 seconds.
    pub fn live(&self) -> Option<u16> {
        let g = self.inner.lock().unwrap();
        g.at.filter(|t| t.elapsed() < Duration::from_secs(15)).and(g.bpm)
    }
    pub fn state(&self) -> State {
        self.inner.lock().unwrap().state.clone().unwrap_or(State::Off)
    }
    fn set(&self, bpm: u16) {
        let mut g = self.inner.lock().unwrap();
        g.bpm = Some(bpm);
        g.at = Some(Instant::now());
    }
    fn say(&self, s: State) {
        self.inner.lock().unwrap().state = Some(s);
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Starts a background connection. `fake` makes up a plausible heart rate
    /// instead, for the demo and for testing without a watch.
    pub fn start(id: &str, key: &str, fake: bool) -> Heart {
        let h = Heart::default();
        let (id, key, h2) = (id.to_string(), key.to_string(), h.clone());
        if fake {
            h.say(State::Fake);
            std::thread::spawn(move || {
                let mut bpm = 95i32;
                while !h2.stop.load(Ordering::Relaxed) {
                    bpm = (bpm + rand::random::<i32>().rem_euclid(7) - 3).clamp(70, 150);
                    h2.set(bpm as u16);
                    std::thread::sleep(Duration::from_secs(1));
                }
            });
            return h;
        }
        if id.is_empty() || key.is_empty() {
            h.say(State::NoKey);
            return h;
        }
        std::thread::spawn(move || run(h2, id, key));
        h
    }
}

/// Pulls the beats per minute out of one Phoenix message.
pub fn bpm_in(raw: &str) -> Option<u16> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    if v.get("event")?.as_str()? != "hr_update" {
        return None;
    }
    let hr = v.get("payload")?.get("hr")?;
    hr.as_u64().or_else(|| hr.as_str()?.parse().ok()).map(|n| n as u16)
}

fn run(h: Heart, id: String, key: String) {
    let url = format!("wss://app.hyperate.io/socket/websocket?token={key}");
    let mut wait = Duration::from_secs(2);
    while !h.stop.load(Ordering::Relaxed) {
        h.say(State::Connecting);
        match tungstenite::connect(&url) {
            Ok((mut ws, _)) => {
                let join = serde_json::json!({"topic": format!("hr:{id}"), "event": "phx_join", "payload": {}, "ref": 0}).to_string();
                if ws.send(tungstenite::Message::Text(join)).is_ok() {
                    h.say(State::Connected);
                    wait = Duration::from_secs(2);
                    // a read timeout lets the loop check for a stop request and send heartbeats
                    match ws.get_mut() {
                        tungstenite::stream::MaybeTlsStream::Plain(s) => {
                            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                        }
                        tungstenite::stream::MaybeTlsStream::Rustls(s) => {
                            let _ = s.get_mut().set_read_timeout(Some(Duration::from_secs(5)));
                        }
                        _ => {}
                    }
                    let mut beat = Instant::now();
                    loop {
                        if h.stop.load(Ordering::Relaxed) {
                            let _ = ws.close(None);
                            return;
                        }
                        match ws.read() {
                            Ok(tungstenite::Message::Text(t)) => {
                                if let Some(b) = bpm_in(&t) {
                                    h.set(b);
                                }
                            }
                            Ok(tungstenite::Message::Close(_)) => break,
                            Ok(_) => {}
                            Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {}
                            Err(e) => {
                                h.say(State::Retrying(e.to_string()));
                                break;
                            }
                        }
                        // the server drops a quiet connection, so say hello every 10 s
                        if beat.elapsed() > Duration::from_secs(10) {
                            beat = Instant::now();
                            let hb = serde_json::json!({"topic": "phoenix", "event": "heartbeat", "payload": {}, "ref": 0}).to_string();
                            if ws.send(tungstenite::Message::Text(hb)).is_err() {
                                break;
                            }
                        }
                    }
                }
            }
            Err(e) => h.say(State::Retrying(friendly(&e))),
        }
        for _ in 0..(wait.as_millis() / 200) {
            if h.stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        wait = (wait * 2).min(Duration::from_secs(60));
    }
}

fn friendly(e: &tungstenite::Error) -> String {
    match e {
        tungstenite::Error::Http(r) if r.status().as_u16() == 403 => "HypeRate refused the API key".into(),
        tungstenite::Error::Io(_) => "no internet connection".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_heart_rate_message() {
        assert_eq!(bpm_in(r#"{"event":"hr_update","payload":{"hr":131},"topic":"hr:D9EB6","ref":null}"#), Some(131));
        assert_eq!(bpm_in(r#"{"event":"hr_update","payload":{"hr":"88"}}"#), Some(88));
        assert_eq!(bpm_in(r#"{"event":"phx_reply","payload":{"status":"ok"}}"#), None);
        assert_eq!(bpm_in("not json"), None);
        assert_eq!(bpm_in(r#"{"event":"hr_update","payload":{}}"#), None);
    }

    #[test]
    fn without_a_key_it_says_so_instead_of_connecting() {
        let h = Heart::start("", "", false);
        assert_eq!(h.state(), State::NoKey);
        assert_eq!(h.live(), None);
    }

    #[test]
    fn the_fake_heart_beats() {
        let h = Heart::start("", "", true);
        std::thread::sleep(Duration::from_millis(80));
        let b = h.live().expect("a reading");
        assert!((70..=150).contains(&b));
        h.stop();
    }
}
