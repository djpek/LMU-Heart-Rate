//! The report: one self-contained HTML file, no internet needed to read it.

use crate::analyse::{analyse, fmt_lap, Analysis};
use crate::record::Sample;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Calm to working hard. Ordered so a glance reads low as cool, high as warm.
pub const RAMP: [&str; 7] = ["#2a6fb0", "#3fa8e0", "#3fd0ff", "#7fe3c0", "#ffd24a", "#ff9247", "#ff5a5a"];

pub fn ramp(v: f64, lo: f64, hi: f64) -> &'static str {
    if hi <= lo {
        return RAMP[3];
    }
    RAMP[(((v - lo) / (hi - lo)) * 6.999).clamp(0.0, 6.0) as usize]
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Fits the track's own coordinates into a drawing box.
struct Fit {
    minx: f64,
    minz: f64,
    scale: f64,
    w: f64,
    h: f64,
}
impl Fit {
    fn new(pts: &[(f64, f64)], w: f64, h: f64, pad: f64) -> Fit {
        let (mut minx, mut maxx, mut minz, mut maxz) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for (x, z) in pts {
            minx = minx.min(*x);
            maxx = maxx.max(*x);
            minz = minz.min(*z);
            maxz = maxz.max(*z);
        }
        if minx > maxx {
            return Fit { minx: 0.0, minz: 0.0, scale: 1.0, w, h };
        }
        let scale = ((w - pad * 2.0) / (maxx - minx).max(1.0)).min((h - pad * 2.0) / (maxz - minz).max(1.0));
        Fit { minx: (minx + maxx) / 2.0, minz: (minz + maxz) / 2.0, scale, w, h }
    }
    fn at(&self, x: f64, z: f64) -> (f64, f64) {
        (self.w / 2.0 + (x - self.minx) * self.scale, self.h / 2.0 - (z - self.minz) * self.scale)
    }
}

fn track_map(a: &Analysis) -> String {
    let pts: Vec<(f64, f64)> = a.segments.iter().filter_map(|s| Some((s.x?, s.z?))).collect();
    if pts.len() < 3 {
        return "<p class=\"none\">Not enough position data to draw the track.</p>".into();
    }
    let (w, h) = (720.0, 420.0);
    let fit = Fit::new(&pts, w, h, 36.0);
    let vals: Vec<f64> = a.segments.iter().filter_map(|s| s.bpm).collect();
    let (lo, hi) = (vals.iter().cloned().fold(f64::MAX, f64::min), vals.iter().cloned().fold(f64::MIN, f64::max));
    let mut out = format!("<svg viewBox=\"0 0 {w} {h}\" class=\"map\" role=\"img\" aria-label=\"The track, coloured by heart rate\">");
    // the lap drawn as a chain of short pieces, each in its own colour
    let n = a.segments.len();
    for i in 0..n {
        let (s, t) = (&a.segments[i], &a.segments[(i + 1) % n]);
        let (Some(x1), Some(z1), Some(x2), Some(z2)) = (s.x, s.z, t.x, t.z) else { continue };
        let (ax, ay) = fit.at(x1, z1);
        let (bx, by) = fit.at(x2, z2);
        if (bx - ax).hypot(by - ay) > (w / 3.0) {
            continue; // a jump: don't draw a line across the middle
        }
        let col = s.bpm.map(|b| ramp(b, lo, hi)).unwrap_or("#2b3f5e");
        let _ = write!(out, "<path d=\"M{ax:.1} {ay:.1}L{bx:.1} {by:.1}\" stroke=\"{col}\" stroke-width=\"11\" stroke-linecap=\"round\" fill=\"none\"><title>{:.0} m{}</title></path>", s.start, s.bpm.map(|b| format!(" · {b:.0} bpm")).unwrap_or_default());
    }
    for (i, hot) in a.hot.iter().enumerate() {
        if let Some(seg) = a.segments.iter().find(|s| (s.start - hot.start).abs() < 0.01) {
            if let (Some(x), Some(z)) = (seg.x, seg.z) {
                let (px, py) = fit.at(x, z);
                let _ = write!(out, "<circle cx=\"{px:.1}\" cy=\"{py:.1}\" r=\"15\" fill=\"none\" stroke=\"#ff5a5a\" stroke-width=\"2.5\"/><text x=\"{px:.1}\" y=\"{:.1}\" class=\"pin\">{}</text>", py + 5.0, i + 1);
            }
        }
    }
    out.push_str("</svg>");
    if !vals.is_empty() {
        out.push_str("<div class=\"legend\">");
        let _ = write!(out, "<span>{lo:.0} bpm</span>");
        for c in RAMP {
            let _ = write!(out, "<i style=\"background:{c}\"></i>");
        }
        let _ = write!(out, "<span>{hi:.0} bpm</span></div>");
    }
    out
}

fn trace(samples: &[Sample], a: &Analysis) -> String {
    let pts: Vec<(f64, f64)> = samples.iter().filter_map(|s| Some((s.t, s.bpm? as f64))).collect();
    if pts.len() < 3 {
        return String::new();
    }
    let (w, h, pad) = (720.0, 200.0, 34.0);
    let t_end = pts.last().unwrap().0.max(1.0);
    let lo = pts.iter().map(|p| p.1).fold(f64::MAX, f64::min).floor() - 2.0;
    let hi = pts.iter().map(|p| p.1).fold(f64::MIN, f64::max).ceil() + 2.0;
    let x = |t: f64| pad + t / t_end * (w - pad - 10.0);
    let y = |v: f64| h - pad - (v - lo) / (hi - lo).max(1.0) * (h - pad - 12.0);
    let mut out = format!("<svg viewBox=\"0 0 {w} {h}\" class=\"trace\" role=\"img\" aria-label=\"Heart rate through the session\">");
    for v in [lo.ceil(), (lo + hi) / 2.0, hi.floor()] {
        let _ = write!(out, "<line x1=\"{pad}\" y1=\"{:.1}\" x2=\"{w}\" y2=\"{:.1}\" class=\"grid\"/><text x=\"4\" y=\"{:.1}\" class=\"tick\">{v:.0}</text>", y(v), y(v), y(v) + 4.0);
    }
    // a mark where each lap started
    for l in &a.laps {
        if let Some(s) = samples.get(l.from) {
            let _ = write!(out, "<line x1=\"{:.1}\" y1=\"12\" x2=\"{:.1}\" y2=\"{:.1}\" class=\"lapline\"/>", x(s.t), x(s.t), h - pad);
        }
    }
    let d: String = pts.iter().enumerate().map(|(i, (t, v))| format!("{}{:.1} {:.1}", if i == 0 { "M" } else { "L" }, x(*t), y(*v))).collect();
    let _ = write!(out, "<path d=\"{d}\" fill=\"none\" stroke=\"#3fd0ff\" stroke-width=\"2\"/>");
    if let Some(avg) = a.session_avg {
        let _ = write!(out, "<line x1=\"{pad}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" class=\"avgline\"/><text x=\"{:.1}\" y=\"{:.1}\" class=\"tick\" text-anchor=\"end\">average {avg:.0}</text>", y(avg), w - 86.0, y(avg), w - 6.0, y(avg) - 7.0);
    }
    let _ = write!(out, "<text x=\"{pad}\" y=\"{:.1}\" class=\"tick\">0 min</text><text x=\"{:.1}\" y=\"{:.1}\" class=\"tick\" text-anchor=\"end\">{:.0} min</text></svg>", h - 8.0, w - 6.0, h - 8.0, t_end / 60.0);
    out
}

const CSS: &str = r#"
:root { color-scheme: dark; }
* { box-sizing: border-box; }
body { margin: 0; padding: 28px 20px 56px; background: radial-gradient(ellipse 60% 55% at 76% 10%, #17508a, #0b2244 42%, #050c1a 78%) fixed, #050c1a;
  color: #e6f0ff; font: 15px/1.55 "Inter", "Ubuntu", system-ui, sans-serif; }
.wrap { max-width: 820px; margin: 0 auto; }
h1 { font-size: 27px; margin: 0 0 2px; }
h2 { font-size: 17px; margin: 0 0 12px; }
.sub { color: #8497b6; margin: 0 0 22px; }
.card { background: rgba(15,34,63,.74); border: 1px solid rgba(127,184,255,.22); border-radius: 18px; padding: 18px 20px; margin-bottom: 16px; }
.tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); gap: 14px; }
.tile .k { font-size: 11px; letter-spacing: .6px; text-transform: uppercase; color: #8497b6; font-weight: 600; }
.tile .v { font-size: 26px; font-weight: 700; }
.map, .trace { width: 100%; height: auto; display: block; }
.legend { display: flex; align-items: center; gap: 4px; justify-content: center; margin-top: 8px; color: #8497b6; font-size: 12.5px; }
.legend i { width: 30px; height: 10px; border-radius: 2px; display: inline-block; }
.pin { fill: #ff5a5a; font-size: 13px; font-weight: 700; text-anchor: middle; }
.grid { stroke: rgba(127,184,255,.16); }
.lapline { stroke: rgba(127,184,255,.22); stroke-dasharray: 3 4; }
.avgline { stroke: #ffd24a; stroke-dasharray: 5 4; }
.tick { fill: #8497b6; font-size: 11px; }
table { width: 100%; border-collapse: collapse; }
th { text-align: left; font-size: 11px; letter-spacing: .6px; text-transform: uppercase; color: #8497b6; padding: 0 8px 8px; }
td { padding: 7px 8px; border-top: 1px solid rgba(127,184,255,.14); }
td.n, th.n { text-align: right; font-variant-numeric: tabular-nums; }
tr.best td { background: rgba(63,208,255,.12); }
.tag { font-size: 11px; font-weight: 700; border-radius: 8px; padding: 1px 7px; background: rgba(127,184,255,.16); color: #8497b6; }
.tag.best { background: rgba(63,208,255,.22); color: #3fd0ff; }
.hot { display: flex; gap: 12px; align-items: baseline; padding: 7px 0; border-top: 1px solid rgba(127,184,255,.14); }
.hot b { color: #ff5a5a; }
.none { color: #8497b6; }
footer { color: #8497b6; font-size: 12px; text-align: center; margin-top: 26px; }
"#;

pub fn html(track: &str, when: &str, samples: &[Sample], a: &Analysis) -> String {
    let tile = |k: &str, v: String| format!("<div class=\"tile\"><div class=\"k\">{k}</div><div class=\"v\">{v}</div></div>");
    let dash = "–".to_string();
    let mut s = String::new();
    let _ = write!(
        s,
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{} · heart rate</title><style>{CSS}</style></head><body><div class=\"wrap\">\
         <h1>{}</h1><p class=\"sub\">{} · {:.0} min on track · {} laps</p>",
        esc(track),
        esc(track),
        esc(when),
        a.duration / 60.0,
        a.laps.len()
    );
    let _ = write!(
        s,
        "<div class=\"card\"><div class=\"tiles\">{}{}{}{}{}</div></div>",
        tile("Average", a.session_avg.map(|v| format!("{v:.0}")).unwrap_or(dash.clone())),
        tile("Peak", a.peak.map(|v| v.to_string()).unwrap_or(dash.clone())),
        tile("Lowest", a.lowest.map(|v| v.to_string()).unwrap_or(dash.clone())),
        tile("Best lap", a.best.as_ref().map(|l| fmt_lap(l.time)).unwrap_or(dash.clone())),
        tile("On the best lap", a.best.as_ref().and_then(|l| l.avg).map(|v| format!("{v:.0}")).unwrap_or(dash.clone()))
    );
    let _ = write!(s, "<div class=\"card\"><h2>Where your heart rate went</h2>{}</div>", track_map(a));

    if !a.hot.is_empty() {
        s.push_str("<div class=\"card\"><h2>Hot spots</h2>");
        for (i, h) in a.hot.iter().enumerate() {
            let _ = write!(s, "<div class=\"hot\"><b>{}</b><span>{:.0} m into the lap</span><span class=\"n\">{:.0} bpm</span><span class=\"none\">+{:.0} above your average</span></div>", i + 1, h.start, h.bpm, h.rise);
        }
        s.push_str("</div>");
    }
    let t = trace(samples, a);
    if !t.is_empty() {
        let _ = write!(s, "<div class=\"card\"><h2>Through the session</h2>{t}</div>");
    }
    if !a.laps.is_empty() {
        s.push_str("<div class=\"card\"><h2>Laps</h2><table><tr><th>Lap</th><th class=\"n\">Time</th><th class=\"n\">Average</th><th class=\"n\">Lowest</th><th class=\"n\">Peak</th><th></th></tr>");
        let best_lap = a.best.as_ref().map(|l| l.lap);
        for l in &a.laps {
            let n = |v: Option<f64>| v.map(|x| format!("{x:.0}")).unwrap_or(dash.clone());
            let tag = if Some(l.lap) == best_lap { "<span class=\"tag best\">best</span>" } else if l.pit { "<span class=\"tag\">pits</span>" } else if l.short { "<span class=\"tag\">part lap</span>" } else { "" };
            let _ = write!(
                s,
                "<tr class=\"{}\"><td>{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td>{tag}</td></tr>",
                if Some(l.lap) == best_lap { "best" } else { "" },
                l.lap,
                fmt_lap(l.time),
                n(l.avg),
                n(l.min.map(|v| v as f64)),
                n(l.max.map(|v| v as f64))
            );
        }
        s.push_str("</table></div>");
    }
    s.push_str("<footer>Made by LMU Heart Rate · heart rate from HypeRate, lap data from the game itself</footer></div></body></html>");
    s
}

/// Builds the report next to the session file and returns its path.
pub fn build(csv: &Path, segment_m: f64, hr_delay_s: f64) -> Result<PathBuf, String> {
    let (track, samples) = crate::record::read_csv(csv)?;
    let samples = crate::analyse::shift_heart_rate(&samples, hr_delay_s);
    let a = analyse(&samples, segment_m);
    let track = if track.trim().is_empty() { "Le Mans Ultimate".to_string() } else { track };
    let when = csv.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default();
    let out = csv.with_extension("html");
    std::fs::write(&out, html(&track, &when, &samples, &a)).map_err(|e| format!("couldn't write {}: {e}", out.display()))?;
    Ok(out)
}

pub fn open_in_browser(p: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(p).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

/// A made-up session, so the report can be seen without driving.
pub fn demo_samples() -> (String, Vec<Sample>) {
    let mut v = Vec::new();
    let mut t = 0.0;
    let mut bpm = 96.0;
    for lap in 0..6u32 {
        for step in 0..450 {
            let (p, len) = crate::record::fake_player(t);
            let frac = p.dist / len;
            // two corners that get the pulse up, plus a slow drift upward over the session
            let effort = 14.0 * (-((frac - 0.28) / 0.07).powi(2)).exp() + 18.0 * (-((frac - 0.72) / 0.06).powi(2)).exp();
            let target = 104.0 + effort + lap as f64 * 1.6 + if lap == 3 { 6.0 } else { 0.0 };
            bpm += (target - bpm) * 0.08 + (step as f64 * 0.7).sin() * 0.3;
            v.push(Sample { t, lap, dist: p.dist, x: p.x, z: p.z, bpm: Some(bpm.round() as u16), in_pit: lap == 3 && step < 30, lap_time: (step == 0 && lap > 0).then_some(44.9 + lap as f64 * 0.1) });
            t += 0.1;
        }
    }
    ("Demo Oval".into(), v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colour_ramp_is_ordered_and_safe() {
        assert_eq!(ramp(100.0, 100.0, 160.0), RAMP[0]);
        assert_eq!(ramp(160.0, 100.0, 160.0), RAMP[6]);
        assert_eq!(ramp(130.0, 100.0, 160.0), RAMP[3]);
        assert_eq!(ramp(999.0, 100.0, 160.0), RAMP[6], "out of range is clamped");
        assert_eq!(ramp(120.0, 120.0, 120.0), RAMP[3], "a flat session doesn't divide by zero");
    }

    #[test]
    fn a_demo_report_has_the_parts_that_matter() {
        let (track, samples) = demo_samples();
        let a = analyse(&samples, 50.0);
        let h = html(&track, "today", &samples, &a);
        assert!(h.starts_with("<!doctype html>") && h.ends_with("</html>"));
        assert!(h.contains("Demo Oval"));
        assert!(h.contains("<svg"), "the track map is drawn");
        assert!(h.contains("Hot spots"), "{:?}", a.hot);
        assert!(h.contains("Laps") && h.contains("class=\"tag best\">best"));
        assert!(!a.laps.is_empty() && a.session_avg.unwrap() > 100.0);
    }

    #[test]
    fn escapes_anything_odd_in_a_track_name() {
        let h = html("<script>bad</script>", "x", &[], &Analysis::default());
        assert!(!h.contains("<script>bad"));
        assert!(h.contains("&lt;script&gt;bad"));
    }

    #[test]
    fn writes_a_report_next_to_the_session() {
        let dir = std::env::temp_dir().join(format!("hl-rep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("2026-11-13_0700_Demo.csv");
        let (_, samples) = demo_samples();
        let mut body = format!("# track,Demo Oval\n{}\n", crate::record::HEADER);
        for s in &samples {
            body.push_str(&crate::record::csv_line(s));
            body.push('\n');
        }
        std::fs::write(&csv, body).unwrap();
        let out = build(&csv, 50.0, 0.0).unwrap();
        assert_eq!(out.extension().unwrap(), "html");
        assert!(std::fs::read_to_string(&out).unwrap().contains("Demo Oval"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_session_with_no_heart_rate_still_makes_a_report() {
        let (_, mut samples) = demo_samples();
        for s in samples.iter_mut() {
            s.bpm = None;
        }
        let a = analyse(&samples, 50.0);
        let h = html("Demo Oval", "today", &samples, &a);
        assert!(h.contains("<svg"), "the map is still drawn from the positions");
        assert!(h.contains("–"), "missing numbers show as a dash");
    }
}
