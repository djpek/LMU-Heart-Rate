//! Le Mans Ultimate's own local web API (127.0.0.1:6397). No plugins needed;
//! it works the same under Proton.

use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// A plain HTTP GET, hand-rolled: the API is on this machine, so there is no
/// TLS, no redirects and no reason to pull in an HTTP client.
pub fn get_json(base: &str, path: &str) -> Result<Value, String> {
    let host = base.trim_start_matches("http://").trim_end_matches('/');
    let addr = host.to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no address")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(900)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_millis(1500))).ok();
    s.set_write_timeout(Some(Duration::from_millis(900))).ok();
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept: application/json\r\n\r\n").map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    // the game closes its end briskly; a reset after the answer arrived is fine
    if let Err(e) = s.read_to_end(&mut buf) {
        if buf.is_empty() || e.kind() != std::io::ErrorKind::ConnectionReset {
            return Err(e.to_string());
        }
    }
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n").ok_or("no response header")?;
    let head = String::from_utf8_lossy(&buf[..split]).to_string();
    let body = &buf[split + 4..];
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    if status != 200 {
        return Err(format!("the game answered {status}"));
    }
    let body = if head.to_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_vec() };
    serde_json::from_slice(&body).map_err(|e| format!("couldn't read the answer: {e}"))
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(nl) = b.windows(2).position(|w| w == b"\r\n") {
        let n = usize::from_str_radix(String::from_utf8_lossy(&b[..nl]).trim().split(';').next().unwrap_or(""), 16).unwrap_or(0);
        if n == 0 || nl + 2 + n > b.len() {
            break;
        }
        out.extend_from_slice(&b[nl + 2..nl + 2 + n]);
        b = &b[(nl + 2 + n + 2).min(b.len())..];
    }
    out
}

/// First of several possible spellings; the API isn't formally documented.
pub fn pick<'a>(v: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|n| v.get(*n).filter(|x| !x.is_null()))
}
fn num(v: &Value, names: &[&str]) -> Option<f64> {
    pick(v, names).and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))
}
fn text(v: &Value, names: &[&str]) -> String {
    pick(v, names).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub dist: f64,
    pub x: f64,
    pub z: f64,
    pub in_pit: bool,
    pub last_lap: f64,
    pub name: String,
}

/// Your own car out of the standings list.
pub fn find_player(standings: &Value) -> Option<Player> {
    let list = if standings.is_array() { standings.clone() } else { pick(standings, &["standings", "vehicles", "cars"])?.clone() };
    let car = list.as_array()?.iter().find(|c| matches!(pick(c, &["player"]), Some(p) if p == &Value::Bool(true) || p == &Value::from(1) || p.as_str() == Some("true")))?;
    let pos = pick(car, &["carPosition", "position"]).cloned().unwrap_or(Value::Null);
    let pit_state = text(car, &["pitState"]).to_uppercase();
    Some(Player {
        dist: num(car, &["lapDistance", "lapDist"]).unwrap_or(0.0),
        x: num(&pos, &["x"]).unwrap_or(0.0),
        z: num(&pos, &["z"]).unwrap_or(0.0),
        in_pit: pick(car, &["inPits", "pitting"]).and_then(|v| v.as_bool()).unwrap_or(false) || !(pit_state.is_empty() || pit_state == "NONE"),
        last_lap: num(car, &["lastLapTime"]).unwrap_or(0.0),
        name: text(car, &["driverName", "name"]),
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionInfo {
    pub track: String,
    pub session: String,
    pub et: Option<f64>,
}

pub fn session_info(base: &str) -> SessionInfo {
    let Ok(v) = get_json(base, "/rest/watch/sessionInfo") else { return SessionInfo::default() };
    SessionInfo { track: text(&v, &["trackName", "track", "TrackName"]), session: text(&v, &["session", "sessionType"]), et: num(&v, &["currentEventTime", "elapsedTime", "currentET", "sessionTime"]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_player_whatever_the_spelling() {
        let v: Value = serde_json::from_str(r#"{"standings":[
            {"player":false,"lapDist":10},
            {"player":true,"lapDistance":1234.5,"carPosition":{"x":10.5,"y":1,"z":-20.25},"pitState":"NONE","lastLapTime":95.321,"driverName":"Sam Taylor"}]}"#).unwrap();
        let p = find_player(&v).unwrap();
        assert_eq!(p.dist, 1234.5);
        assert_eq!((p.x, p.z), (10.5, -20.25));
        assert!(!p.in_pit);
        assert_eq!(p.last_lap, 95.321);
        assert_eq!(p.name, "Sam Taylor");

        let v2: Value = serde_json::from_str(r#"[{"player":"true","lapDist":"500","position":{"x":1,"z":2},"pitState":"ENTERING"}]"#).unwrap();
        let p2 = find_player(&v2).unwrap();
        assert_eq!(p2.dist, 500.0);
        assert!(p2.in_pit, "a pit state other than NONE counts as being in the pits");

        assert!(find_player(&serde_json::json!({"standings": [{"player": false}]})).is_none());
        assert!(find_player(&Value::Null).is_none());
    }

    #[test]
    fn unchunks_a_chunked_body() {
        assert_eq!(dechunk(b"5\r\nhello\r\n3\r\n it\r\n0\r\n\r\n"), b"hello it");
        assert_eq!(dechunk(b"0\r\n\r\n"), b"");
    }

    #[test]
    fn reads_a_real_looking_response() {
        use std::net::TcpListener;
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut junk = [0u8; 512];
            let mut got = 0;
            while got < junk.len() && !junk[..got].windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut junk[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got += n,
                }
            }
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n1b\r\n{\"trackName\":\"Spa\",\"et\":12}\r\n0\r\n\r\n").unwrap();
        });
        let v = get_json(&format!("127.0.0.1:{port}"), "/rest/watch/sessionInfo").unwrap();
        assert_eq!(v["trackName"], "Spa");
    }

    #[test]
    fn a_closed_port_is_an_error_not_a_panic() {
        assert!(get_json("127.0.0.1:1", "/x").is_err());
    }
}
