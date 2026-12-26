use lmu_heart_rate::analyse::analyse;
use lmu_heart_rate::record;
use lmu_heart_rate::report;
use lmu_heart_rate::settings::{sessions_dir, Settings};
use lmu_heart_rate::ui::{App, VERSION};
use std::path::PathBuf;

fn probe(s: &Settings) {
    let host = s.host();
    println!("Asking the game on {host}…\n");
    for path in ["/rest/watch/sessionInfo", "/rest/watch/standings"] {
        match lmu_heart_rate::lmu::get_json(&host, path) {
            Ok(v) => {
                let text = serde_json::to_string_pretty(&v).unwrap_or_default();
                println!("--- {path} ---\n{}\n", text.chars().take(2000).collect::<String>());
            }
            Err(e) => println!("--- {path} ---\n{e}\n"),
        }
    }
    match lmu_heart_rate::lmu::get_json(&host, "/rest/watch/standings").ok().as_ref().and_then(lmu_heart_rate::lmu::find_player) {
        Some(p) => println!("Found your car: {} at {:.0} m round the lap.", p.name, p.dist),
        None => println!("Couldn't pick out your car. Are you in the car, with the session running?"),
    }
}

fn main() {
    // HypeRate connects over TLS; rustls needs a crypto provider chosen before the first connection
    let _ = rustls::crypto::ring::default_provider().install_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    if has("--version") || has("-V") {
        println!("LMU Heart Rate {VERSION}");
        return;
    }
    if has("--help") || has("-h") {
        println!("LMU Heart Rate {VERSION} - record your heart rate around the track\n\n  lmu-heart-rate                 open the app\n  lmu-heart-rate --demo          a pretend drive with a made-up heart rate\n  lmu-heart-rate --probe         show what the game's API is sending\n  lmu-heart-rate --report FILE   rebuild the report for a saved session\n  lmu-heart-rate --sessions      list saved sessions");
        return;
    }
    let (s, note) = Settings::load();
    if has("--probe") {
        probe(&s);
        return;
    }
    if has("--sessions") {
        println!("{}", sessions_dir().display());
        for p in record::list_sessions() {
            println!("  {}", p.display());
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--report") {
        let Some(f) = args.get(i + 1) else {
            eprintln!("--report needs a file");
            std::process::exit(1);
        };
        match report::build(&PathBuf::from(f), s.segment_m, s.hr_delay_s) {
            Ok(p) => {
                println!("{}", p.display());
                if !has("--no-open") {
                    report::open_in_browser(&p);
                }
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if has("--demo-report") {
        let (track, samples) = report::demo_samples();
        let a = analyse(&samples, s.segment_m);
        let dir = sessions_dir();
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("demo-report.html");
        std::fs::write(&p, report::html(&track, "a made-up session", &samples, &a)).ok();
        println!("{}", p.display());
        if !has("--no-open") {
            report::open_in_browser(&p);
        }
        return;
    }
    let demo = has("--demo");
    let vp = egui::ViewportBuilder::default().with_title("LMU Heart Rate").with_app_id("lmu-heart-rate").with_inner_size([600.0, 880.0]).with_min_inner_size([440.0, 460.0]);
    if let Err(e) = eframe::run_native("LMU Heart Rate", eframe::NativeOptions { viewport: vp, ..Default::default() }, Box::new(move |cc| Ok(Box::new(App::new(cc, s, note, demo))))) {
        eprintln!("LMU Heart Rate couldn't open its window: {e}");
        std::process::exit(1);
    }
}
