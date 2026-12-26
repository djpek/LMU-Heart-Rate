//! Recording a session: ask the game where you are, pair it with the heart
//! rate, and write a row per sample.

use crate::hyperate::Heart;
use crate::lmu;
use crate::settings::{sessions_dir, Settings};
use std::collections::VecDeque;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub lap: u32,
    pub dist: f64,
    pub x: f64,
    pub z: f64,
    pub bpm: Option<u16>,
    pub in_pit: bool,
    /// the game's own time for the lap that just ended, when one did
    pub lap_time: Option<f64>,
}

pub const HEADER: &str = "t,lap,dist,x,z,bpm,in_pit,game_lap_time";

pub fn csv_line(s: &Sample) -> String {
    format!(
        "{:.2},{},{:.1},{:.1},{:.1},{},{},{}",
        s.t,
        s.lap,
        s.dist,
        s.x,
        s.z,
        s.bpm.map(|b| b.to_string()).unwrap_or_default(),
        s.in_pit as u8,
        s.lap_time.map(|v| format!("{v:.3}")).unwrap_or_default()
    )
}

/// Reads a session file back. Returns the track name and the samples.
pub fn read_csv(path: &Path) -> Result<(String, Vec<Sample>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("couldn't open {}: {e}", path.display()))?;
    let mut track = String::new();
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("# track,") {
            track = rest.trim().to_string();
            continue;
        }
        if line.starts_with('#') || line.starts_with("t,") || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split(',').collect();
        if f.len() < 7 {
            continue;
        }
        let n = |i: usize| f.get(i).and_then(|v| v.trim().parse::<f64>().ok());
        out.push(Sample {
            t: n(0).unwrap_or(0.0),
            lap: n(1).unwrap_or(0.0) as u32,
            dist: n(2).unwrap_or(0.0),
            x: n(3).unwrap_or(0.0),
            z: n(4).unwrap_or(0.0),
            bpm: n(5).map(|v| v as u16),
            in_pit: n(6).unwrap_or(0.0) != 0.0,
            lap_time: n(7),
        });
    }
    if out.is_empty() {
        return Err(format!("{} has no samples in it", path.display()));
    }
    Ok((track, out))
}

pub fn list_sessions() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(sessions_dir()).map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map(|x| x == "csv").unwrap_or(false)).collect()).unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

struct Writer {
    path: PathBuf,
    file: BufWriter<std::fs::File>,
    rows: u64,
}
impl Writer {
    fn new(track: &str) -> Result<Writer, String> {
        let dir = sessions_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
        let safe: String = track.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        let safe = safe.trim_matches('_').to_string();
        let stem = format!("{}_{}", chrono::Local::now().format("%Y-%m-%d_%H%M"), if safe.is_empty() { "LMU".into() } else { safe });
        let mut path = dir.join(format!("{stem}.csv"));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{stem}_{n}.csv"));
            n += 1;
        }
        let mut file = BufWriter::new(std::fs::File::create(&path).map_err(|e| format!("couldn't write {}: {e}", path.display()))?);
        writeln!(file, "# track,{track}").ok();
        writeln!(file, "{HEADER}").ok();
        Ok(Writer { path, file, rows: 0 })
    }
    fn write(&mut self, s: &Sample) {
        writeln!(self.file, "{}", csv_line(s)).ok();
        self.rows += 1;
        if self.rows % 25 == 0 {
            self.file.flush().ok();
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Waiting,
    Recording,
    Finished(PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct Live {
    pub status: Option<Status>,
    pub track: String,
    pub lap: u32,
    pub dist: f64,
    pub bpm: Option<u16>,
    /// x, z, bpm for the map in the window
    pub points: Vec<(f32, f32, Option<u16>)>,
    pub lap_times: Vec<(u32, f64)>,
    pub rows: u64,
    pub note: String,
    /// sessions finished while the recording carries on (keep_recording): each wants a report
    pub done: Vec<PathBuf>,
}
impl Live {
    pub fn status(&self) -> Status {
        self.status.clone().unwrap_or(Status::Idle)
    }
}

pub struct Session {
    pub live: Arc<Mutex<Live>>,
    stop: Arc<AtomicBool>,
    pub heart: Heart,
}

impl Session {
    pub fn start(s: &Settings, heart: Heart, fake_lmu: bool) -> Session {
        let live: Arc<Mutex<Live>> = Default::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (l2, st2, h2, cfg) = (live.clone(), stop.clone(), heart.clone(), s.clone());
        std::thread::spawn(move || run(cfg, h2, l2, st2, fake_lmu));
        Session { live, stop, heart }
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Closes the file of a session that just ended and hands it over for a report, while
/// the recording itself carries on (waiting for the next session).
fn finish_part(writer: &mut Option<Writer>, live: &Arc<Mutex<Live>>, note: &str) {
    if let Some(mut w) = writer.take() {
        w.file.flush().ok();
        let mut g = live.lock().unwrap();
        if w.rows > 0 {
            g.done.push(w.path);
        }
        g.status = Some(Status::Waiting);
        g.points.clear();
        g.lap_times.clear();
        g.rows = 0;
        g.lap = 0;
        g.dist = 0.0;
        g.note = note.into();
    }
}

/// A pretend drive: an oval, a lap every 45 s, with the heart rate rising in the corners.
pub fn fake_player(t: f64) -> (lmu::Player, f64) {
    let lap_len = 4000.0;
    let dist = (t / 45.0 * lap_len) % lap_len;
    let a = dist / lap_len * std::f64::consts::TAU;
    let (r, k) = (600.0, 1.0 + 0.35 * (2.0 * a).sin());
    (lmu::Player { dist, x: a.cos() * r * k, z: a.sin() * r * 0.6 * k, in_pit: false, last_lap: 0.0, name: "demo".into() }, lap_len)
}

fn run(cfg: Settings, heart: Heart, live: Arc<Mutex<Live>>, stop: Arc<AtomicBool>, fake_lmu: bool) {
    let host = cfg.host();
    let period = Duration::from_secs_f64(1.0 / cfg.poll_hz.max(1) as f64);
    let mut writer: Option<Writer> = None;
    let mut t0 = Instant::now();
    let mut lap = 0u32;
    let mut last_dist: Option<f64> = None;
    let mut last_game_lap: Option<f64> = None;
    let mut last_seen = Instant::now();
    let mut next_check = Instant::now();
    let mut key = (String::new(), String::new());
    let mut et: Option<f64> = None;
    // samples wait here until the heart rate for that moment catches up
    let mut pending: VecDeque<(Instant, usize)> = VecDeque::new();
    let delay = Duration::from_secs_f64(cfg.hr_delay_s.max(0.0));
    live.lock().unwrap().status = Some(Status::Waiting);
    let start = Instant::now();

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let now = Instant::now();
        let player = if fake_lmu { Some(fake_player(start.elapsed().as_secs_f64()).0) } else { lmu::get_json(&host, "/rest/watch/standings").ok().as_ref().and_then(lmu::find_player) };
        let Some(p) = player else {
            if writer.is_some() && last_seen.elapsed().as_secs_f64() > cfg.end_after_idle_s {
                if !cfg.keep_recording {
                    live.lock().unwrap().note = "The game stopped sending; finishing the session.".into();
                    break;
                }
                // the session's over (back in the menus, game closed): file it and wait for the next
                finish_part(&mut writer, &live, "That session's over; its report is on the way. Waiting for the next one.");
                lap = 0;
                last_dist = None;
                last_game_lap = None;
                pending.clear();
            }
            std::thread::sleep(Duration::from_millis(700));
            continue;
        };
        last_seen = now;

        if writer.is_none() {
            let info = if fake_lmu { lmu::SessionInfo { track: "Demo Oval".into(), session: "Practice".into(), et: Some(0.0) } } else { lmu::session_info(&host) };
            match Writer::new(&info.track) {
                Ok(w) => {
                    t0 = now;
                    key = (info.track.clone(), info.session.clone());
                    et = info.et;
                    next_check = now + Duration::from_secs(3);
                    let mut g = live.lock().unwrap();
                    g.status = Some(Status::Recording);
                    g.track = if info.track.is_empty() { "Le Mans Ultimate".into() } else { info.track.clone() };
                    writer = Some(w);
                }
                Err(e) => {
                    live.lock().unwrap().status = Some(Status::Failed(e));
                    return;
                }
            }
        } else if now >= next_check && !fake_lmu {
            // did a new session start (practice to qualifying, a restart, another server)?
            next_check = now + Duration::from_secs(3);
            let info = lmu::session_info(&host);
            let k2 = (info.track.clone(), info.session.clone());
            let restarted = matches!((et, info.et), (Some(a), Some(b)) if b < a - 10.0);
            let both_named = !(k2.0.is_empty() && k2.1.is_empty()) && !(key.0.is_empty() && key.1.is_empty());
            if cfg.new_recording_each_session && ((both_named && k2 != key) || restarted) {
                if !cfg.keep_recording {
                    live.lock().unwrap().note = "A new session started; finishing this one.".into();
                    break;
                }
                // a new session: file the old one and start a fresh file straight away
                finish_part(&mut writer, &live, "A new session started; the last one's report is on the way.");
                lap = 0;
                last_dist = None;
                last_game_lap = None;
                pending.clear();
                std::thread::sleep(period);
                continue;
            }
            if info.et.is_some() {
                et = info.et;
            }
            if both_named {
                key = k2;
            }
        }

        // a new lap when the distance wraps back to about zero
        if let Some(l) = last_dist {
            if l - p.dist > 500.0 {
                lap += 1;
            }
        }
        last_dist = Some(p.dist);
        let mut lap_time = None;
        if p.last_lap > 0.0 && Some(p.last_lap) != last_game_lap {
            if last_game_lap.is_some() {
                lap_time = Some(p.last_lap);
                live.lock().unwrap().lap_times.push((lap.saturating_sub(1), p.last_lap));
            }
            last_game_lap = Some(p.last_lap);
        }

        let bpm = heart.live();
        let mut s = Sample { t: now.duration_since(t0).as_secs_f64(), lap, dist: p.dist, x: p.x, z: p.z, bpm: None, in_pit: p.in_pit, lap_time };
        {
            let mut g = live.lock().unwrap();
            g.lap = lap;
            g.dist = p.dist;
            g.bpm = bpm;
            if g.points.len() < 40000 {
                g.points.push((p.x as f32, p.z as f32, None));
                pending.push_back((now, g.points.len() - 1));
            }
            // the reading arriving now belongs to where you were a few seconds ago
            while pending.front().map(|(at, _)| now.duration_since(*at) >= delay).unwrap_or(false) {
                let (_, i) = pending.pop_front().unwrap();
                if let Some(b) = bpm {
                    g.points[i].2 = Some(b);
                }
            }
            g.rows += 1;
        }
        // the row written now carries the delayed reading too, so the file matches the map
        if delay.is_zero() {
            s.bpm = bpm;
        }
        if let Some(w) = writer.as_mut() {
            if !delay.is_zero() {
                // hold the row back by the same delay: write it when its reading is known
                w.write(&Sample { bpm, ..s });
            } else {
                w.write(&s);
            }
        }
        std::thread::sleep(period);
    }

    let mut g = live.lock().unwrap();
    g.status = Some(match writer {
        Some(mut w) => {
            w.file.flush().ok();
            Status::Finished(w.path)
        }
        None => Status::Idle,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_round_trips_through_the_file() {
        let dir = std::env::temp_dir().join(format!("hl-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("s.csv");
        let rows = [Sample { t: 1.0, lap: 2, dist: 300.5, x: -10.25, z: 4.0, bpm: Some(120), in_pit: false, lap_time: None }, Sample { t: 1.2, lap: 2, dist: 310.0, x: -9.0, z: 5.0, bpm: None, in_pit: true, lap_time: Some(95.321) }];
        let body = format!("# track,Spa\n{HEADER}\n{}\n{}\n", csv_line(&rows[0]), csv_line(&rows[1]));
        std::fs::write(&p, body).unwrap();
        let (track, back) = read_csv(&p).unwrap();
        assert_eq!(track, "Spa");
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].bpm, Some(120));
        assert_eq!(back[0].dist, 300.5);
        assert!(back[1].in_pit && back[1].bpm.is_none());
        assert_eq!(back[1].lap_time, Some(95.321));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_empty_or_missing_file_is_an_error() {
        assert!(read_csv(Path::new("/nope/none.csv")).is_err());
        let p = std::env::temp_dir().join(format!("hl-empty-{}.csv", std::process::id()));
        std::fs::write(&p, "# track,X\nt,lap,dist,x,z,bpm,in_pit,game_lap_time\n").unwrap();
        assert!(read_csv(&p).is_err());
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn the_pretend_drive_goes_round_and_round() {
        let (a, len) = fake_player(0.0);
        let (b, _) = fake_player(22.5);
        let (c, _) = fake_player(45.0);
        assert!(a.dist < 10.0 && (b.dist - len / 2.0).abs() < 50.0 && c.dist < 10.0);
        assert!((a.x - c.x).abs() < 1.0, "back where it started after a lap");
    }

    #[test]
    fn records_a_pretend_session_to_a_file() {
        let dir = std::env::temp_dir().join(format!("hl-rec-{}", std::process::id()));
        std::env::set_var("HEARTLAP_SESSIONS_DIR", &dir);
        let mut cfg = Settings { poll_hz: 50, hr_delay_s: 0.0, ..Settings::default() };
        cfg.new_recording_each_session = false;
        let s = Session::start(&cfg, Heart::start("", "", true), true);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(s.live.lock().unwrap().status(), Status::Recording);
        s.stop();
        std::thread::sleep(Duration::from_millis(300));
        let Status::Finished(path) = s.live.lock().unwrap().status() else { panic!("should have finished with a file") };
        let (track, rows) = read_csv(&path).unwrap();
        assert_eq!(track, "Demo Oval");
        assert!(rows.len() > 10, "{} rows", rows.len());
        assert!(rows.iter().any(|r| r.bpm.is_some()), "the fake heart rate was recorded");
        std::fs::remove_dir_all(&dir).ok();
    }
}
