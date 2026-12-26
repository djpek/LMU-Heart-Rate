//! Turning a recorded session into laps, a track map and hot spots.

use crate::record::Sample;

#[derive(Clone, Debug, PartialEq)]
pub struct Lap {
    pub lap: u32,
    pub time: f64,
    pub pit: bool,
    /// didn't cover the whole track, or is far too quick to be real: an out-lap,
    /// a teleport back to the garage, a restart
    pub short: bool,
    pub avg: Option<f64>,
    pub max: Option<u16>,
    pub min: Option<u16>,
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub bpm: Option<f64>,
    pub x: Option<f64>,
    pub z: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HotSpot {
    pub start: f64,
    pub bpm: f64,
    pub rise: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub laps: Vec<Lap>,
    /// laps with no pit visit and no obvious spin
    pub clean: Vec<Lap>,
    pub best: Option<Lap>,
    pub segments: Vec<Segment>,
    pub track_len: f64,
    pub session_avg: Option<f64>,
    pub peak: Option<u16>,
    pub lowest: Option<u16>,
    pub hot: Vec<HotSpot>,
    pub segment_m: f64,
    pub duration: f64,
}

fn mean<I: IntoIterator<Item = f64>>(it: I) -> Option<f64> {
    let (sum, n) = it.into_iter().fold((0.0, 0u32), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / n as f64)
}
fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(v[v.len() / 2])
}
pub fn fmt_lap(sec: f64) -> String {
    if sec <= 0.0 {
        return "-".into();
    }
    format!("{}:{:06.3}", (sec / 60.0) as u32, sec % 60.0)
}

/// The watch is a few seconds behind: the reading recorded at time t was
/// really your pulse at t minus the delay. This moves each reading back to
/// where you were when your heart was actually doing it.
pub fn shift_heart_rate(samples: &[Sample], delay: f64) -> Vec<Sample> {
    if delay <= 0.0 || samples.is_empty() {
        return samples.to_vec();
    }
    let mut out = samples.to_vec();
    let mut j = 0;
    for i in 0..out.len() {
        let want = samples[i].t + delay;
        while j < samples.len() && samples[j].t < want {
            j += 1;
        }
        out[i].bpm = if j < samples.len() { samples[j].bpm } else { None };
    }
    out
}

pub fn analyse(samples: &[Sample], segment_m: f64) -> Analysis {
    let segment_m = segment_m.max(5.0);
    let track_len = samples.iter().map(|s| s.dist).fold(0.0, f64::max);
    let last_lap_n = samples.iter().map(|s| s.lap).max().unwrap_or(0);
    let mut laps: Vec<Lap> = Vec::new();

    let mut i = 0;
    while i < samples.len() {
        let n = samples[i].lap;
        let from = i;
        while i < samples.len() && samples[i].lap == n {
            i += 1;
        }
        let to = i; // exclusive
        if n == 0 {
            continue; // you join part way round, out of the garage or the pits
        }
        if n == last_lap_n && samples[to - 1].dist < track_len * 0.95 {
            continue; // the last lap was never finished
        }
        let pts = &samples[from..to];
        let bpms: Vec<f64> = pts.iter().filter_map(|p| p.bpm).map(|b| b as f64).collect();
        let lo = pts.iter().map(|p| p.dist).fold(f64::MAX, f64::min);
        let hi = pts.iter().map(|p| p.dist).fold(f64::MIN, f64::max);
        // a real lap starts at the line and reaches the far end of the track
        let covered = lo < track_len * 0.08 && hi > track_len * 0.92;
        laps.push(Lap {
            lap: n,
            time: pts[to - from - 1].t - pts[0].t,
            pit: pts.iter().any(|p| p.in_pit),
            short: !covered,
            avg: mean(bpms.iter().copied()),
            max: pts.iter().filter_map(|p| p.bpm).max(),
            min: pts.iter().filter_map(|p| p.bpm).min(),
            from,
            to,
        });
    }

    // the game's own lap times are better than ours; match them up from the end
    let game: Vec<f64> = samples.iter().filter_map(|s| s.lap_time).collect();
    if game.len() >= laps.len() && !laps.is_empty() {
        let tail = &game[game.len() - laps.len()..];
        for (lap, gt) in laps.iter_mut().zip(tail.iter()) {
            if (gt - lap.time).abs() < 3.0 {
                lap.time = *gt;
            }
        }
    }

    // anything far quicker than the rest can't be a full lap either (pit lane
    // shortcuts, a reset to the pits, a session restart)
    if let Some(med) = median(laps.iter().filter(|l| !l.short).map(|l| l.time).collect()) {
        for l in laps.iter_mut() {
            if l.time < med * 0.75 {
                l.short = true;
            }
        }
    }
    let mut clean: Vec<Lap> = laps.iter().filter(|l| !l.pit && !l.short).cloned().collect();
    if clean.len() >= 3 {
        if let Some(med) = median(clean.iter().map(|l| l.time).collect()) {
            clean.retain(|l| l.time < med * 1.07); // drop spins and off-track laps
        }
    }
    let best = clean.iter().min_by(|a, b| a.time.partial_cmp(&b.time).unwrap()).cloned();

    // heart rate per chunk of track, from the clean laps
    let nseg = ((track_len / segment_m).ceil() as usize).max(1);
    let mut seg_bpm: Vec<Vec<f64>> = vec![vec![]; nseg];
    let mut seg_xy: Vec<Vec<(f64, f64)>> = vec![vec![]; nseg];
    let idx = |d: f64| ((d / segment_m) as usize).min(nseg - 1);
    for l in &clean {
        for p in &samples[l.from..l.to] {
            let i = idx(p.dist);
            if let Some(b) = p.bpm {
                seg_bpm[i].push(b as f64);
            }
            seg_xy[i].push((p.x, p.z));
        }
    }
    if seg_xy.iter().all(|v| v.is_empty()) {
        // no clean laps: draw the map from everything, including the messy laps
        for p in samples {
            seg_xy[idx(p.dist)].push((p.x, p.z));
        }
    }
    let segments: Vec<Segment> = (0..nseg)
        .map(|i| Segment { start: i as f64 * segment_m, bpm: mean(seg_bpm[i].iter().copied()), x: mean(seg_xy[i].iter().map(|p| p.0)), z: mean(seg_xy[i].iter().map(|p| p.1)) })
        .collect();

    let clean_bpm: Vec<f64> = clean.iter().flat_map(|l| samples[l.from..l.to].iter().filter_map(|p| p.bpm)).map(|b| b as f64).collect();
    let session_avg = mean(clean_bpm.iter().copied());

    // hot spots: the biggest rises above your own average, kept apart by 500 m
    let mut hot: Vec<HotSpot> = Vec::new();
    if let Some(avg) = session_avg {
        let mut cand: Vec<&Segment> = segments.iter().filter(|s| s.bpm.is_some()).collect();
        cand.sort_by(|a, b| b.bpm.partial_cmp(&a.bpm).unwrap());
        for s in cand {
            let bpm = s.bpm.unwrap();
            if bpm - avg < 3.0 || hot.len() == 3 {
                break;
            }
            if hot.iter().all(|h| (s.start - h.start).abs() > 500.0) {
                hot.push(HotSpot { start: s.start, bpm, rise: bpm - avg });
            }
        }
    }

    Analysis {
        laps,
        clean,
        best,
        segments,
        track_len,
        session_avg,
        peak: samples.iter().filter_map(|s| s.bpm).max(),
        lowest: samples.iter().filter_map(|s| s.bpm).min(),
        hot,
        segment_m,
        duration: samples.last().map(|s| s.t).unwrap_or(0.0) - samples.first().map(|s| s.t).unwrap_or(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three laps of a 1000 m track: the heart rate rises in the second half.
    fn session() -> Vec<Sample> {
        let mut v = Vec::new();
        let mut t = 0.0;
        for lap in 0..4u32 {
            for step in 0..100 {
                let dist = step as f64 * 10.0;
                let bpm = if dist > 500.0 { 140 } else { 110 };
                v.push(Sample { t, lap, dist, x: dist.cos() * 100.0, z: dist.sin() * 100.0, bpm: Some(bpm), in_pit: lap == 2 && step < 5, lap_time: None });
                t += 0.6;
            }
        }
        v
    }

    #[test]
    fn counts_laps_and_leaves_out_the_partial_ones() {
        let mut s = session();
        s.truncate(s.len() - 50); // the last lap is only half done
        let a = analyse(&s, 50.0);
        assert_eq!(a.laps.iter().map(|l| l.lap).collect::<Vec<_>>(), vec![1, 2], "lap 0 is a joining lap and lap 3 is unfinished");
        assert!((a.laps[0].time - 59.4).abs() < 0.5, "{}", a.laps[0].time);
        assert!(a.laps[1].pit, "the pit lap is marked");
        assert_eq!(a.clean.len(), 1);
        assert_eq!(a.best.unwrap().lap, 1);
    }

    #[test]
    fn an_out_lap_or_a_reset_is_never_the_best_lap() {
        let mut s = session();
        s.truncate(s.len() - 50);
        // lap 2 is replaced by a quick trip from the pit exit (half way round) to the line
        let mut fake: Vec<Sample> = Vec::new();
        for x in &s {
            if x.lap == 2 {
                if x.dist >= 500.0 {
                    fake.push(Sample { in_pit: false, ..*x });
                }
            } else {
                fake.push(*x);
            }
        }
        let a = analyse(&fake, 50.0);
        let two = a.laps.iter().find(|l| l.lap == 2).unwrap();
        assert!(two.short, "a lap that starts half way round is marked short");
        assert!(two.time < a.laps[0].time / 2.0);
        assert_eq!(a.best.unwrap().lap, 1, "the short lap isn't the best lap");
        assert!(a.clean.iter().all(|l| l.lap != 2));
    }

    #[test]
    fn a_full_lap_that_is_merely_quick_still_counts() {
        let mut s = session();
        s.truncate(s.len() - 50);
        // lap 2 is 10 % faster than lap 1 but goes the whole way round
        for x in s.iter_mut() {
            if x.lap >= 2 {
                x.t -= 6.0;
            }
            x.in_pit = false;
        }
        let a = analyse(&s, 50.0);
        assert!(a.laps.iter().all(|l| !l.short));
        assert_eq!(a.best.unwrap().lap, 2);
    }

    #[test]
    fn prefers_the_games_own_lap_times() {
        let mut s = session();
        s.truncate(s.len() - 50);
        s[100].lap_time = Some(59.0);
        s[200].lap_time = Some(58.5);
        let a = analyse(&s, 50.0);
        assert_eq!(a.laps[0].time, 59.0);
        assert_eq!(a.laps[1].time, 58.5);
        // a wildly different time is left alone
        s[100].lap_time = Some(400.0);
        let a2 = analyse(&s, 50.0);
        assert!(a2.laps[0].time < 70.0);
    }

    #[test]
    fn finds_where_the_heart_rate_rises() {
        let mut s = session();
        s.truncate(s.len() - 50);
        let a = analyse(&s, 50.0);
        assert!((a.session_avg.unwrap() - 125.0).abs() < 2.0);
        assert_eq!(a.peak, Some(140));
        assert!(!a.hot.is_empty());
        assert!(a.hot.iter().all(|h| h.start >= 500.0), "the rise is in the second half: {:?}", a.hot);
        assert!(a.hot.windows(2).all(|w| (w[0].start - w[1].start).abs() > 500.0));
    }

    #[test]
    fn a_steady_heart_rate_has_no_hot_spots() {
        let mut s = session();
        s.truncate(s.len() - 50);
        for x in s.iter_mut() {
            x.bpm = Some(120);
        }
        assert!(analyse(&s, 50.0).hot.is_empty());
    }

    #[test]
    fn the_map_still_gets_drawn_without_a_clean_lap() {
        let mut s = session();
        s.truncate(s.len() - 50);
        for x in s.iter_mut() {
            x.in_pit = true;
        }
        let a = analyse(&s, 50.0);
        assert!(a.clean.is_empty());
        assert!(a.segments.iter().filter(|g| g.x.is_some()).count() > 10);
    }

    #[test]
    fn copes_with_nothing_useful() {
        let a = analyse(&[], 50.0);
        assert!(a.laps.is_empty() && a.best.is_none() && a.session_avg.is_none());
        let no_hr = vec![Sample { t: 0.0, lap: 1, dist: 10.0, ..Default::default() }];
        let a2 = analyse(&no_hr, 50.0);
        assert!(a2.session_avg.is_none() && a2.hot.is_empty());
    }

    #[test]
    fn the_delay_moves_readings_back_to_where_they_belong() {
        let s: Vec<Sample> = (0..10).map(|i| Sample { t: i as f64, bpm: Some(100 + i as u16), ..Default::default() }).collect();
        let moved = shift_heart_rate(&s, 3.0);
        assert_eq!(moved[0].bpm, Some(103), "the reading from 3 s later belongs here");
        assert_eq!(moved[6].bpm, Some(109));
        assert_eq!(moved[7].bpm, None, "nothing arrived for the last few seconds");
        assert_eq!(shift_heart_rate(&s, 0.0)[0].bpm, Some(100));
    }

    #[test]
    fn lap_times_read_properly() {
        assert_eq!(fmt_lap(95.321), "1:35.321");
        assert_eq!(fmt_lap(0.0), "-");
        assert_eq!(fmt_lap(3601.5), "60:01.500");
    }
}
