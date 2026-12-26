//! The window, in the Night Stint colours.

use crate::analyse::{analyse, fmt_lap};
use crate::hyperate::{Heart, State};
use crate::record::{self, Session, Status};
use crate::report;
use crate::settings::{sessions_dir, Settings};
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const BG: Color32 = Color32::from_rgb(0x05, 0x0c, 0x1a);
const BG2: Color32 = Color32::from_rgb(0x0d, 0x2a, 0x52);
const CARD: Color32 = Color32::from_rgb(0x0f, 0x1c, 0x30);
const TEXT: Color32 = Color32::from_rgb(0xe6, 0xf0, 0xff);
const ACCENT: Color32 = Color32::from_rgb(0x3f, 0xd0, 0xff);
const ACCENT_D: Color32 = Color32::from_rgb(0x03, 0x20, 0x2c);
const GOOD: Color32 = Color32::from_rgb(0x5e, 0xe3, 0x9a);
const WARN: Color32 = Color32::from_rgb(0xff, 0xd2, 0x4a);
const BAD: Color32 = Color32::from_rgb(0xff, 0x7b, 0x7b);

fn mix(base: Color32, c: Color32, a: u8) -> Color32 {
    let t = a as f32 / 255.0;
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(base.r(), c.r()), f(base.g(), c.g()), f(base.b(), c.b()))
}
fn muted() -> Color32 {
    mix(CARD, Color32::from_rgb(0xb4, 0xc8, 0xe8), 0xb8)
}
fn faint() -> Color32 {
    mix(CARD, Color32::from_rgb(0xb4, 0xc8, 0xe8), 0x80)
}
fn white(a: u8) -> Color32 {
    mix(CARD, Color32::from_rgb(0xa8, 0xcc, 0xff), a)
}
fn tint(c: Color32, a: u8) -> Color32 {
    mix(CARD, c, a)
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}

fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    for (name, bytes) in [("sn-regular", &include_bytes!("../assets/SNPro-Regular.ttf")[..]), ("sn-semi", &include_bytes!("../assets/SNPro-SemiBold.ttf")[..]), ("sn-bold", &include_bytes!("../assets/SNPro-Bold.ttf")[..])] {
        f.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    let fallback = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (fam, first) in [(FontFamily::Proportional, "sn-regular"), (FontFamily::Name("semi".into()), "sn-semi"), (FontFamily::Name("bold".into()), "sn-bold")] {
        let mut v = vec![first.to_string()];
        v.extend(fallback.iter().cloned());
        f.families.insert(fam, v);
    }
    ctx.set_fonts(f);
}

fn style(ctx: &egui::Context) {
    let mut st = (*ctx.style()).clone();
    st.visuals = egui::Visuals::dark();
    st.visuals.override_text_color = Some(TEXT);
    st.visuals.panel_fill = BG;
    st.visuals.window_fill = Color32::from_rgb(0x0c, 0x18, 0x2b);
    st.visuals.selection.bg_fill = tint(ACCENT, 0x70);
    st.visuals.extreme_bg_color = mix(CARD, Color32::BLACK, 0x40);
    st.visuals.widgets.inactive.bg_fill = white(0x26);
    st.visuals.widgets.inactive.weak_bg_fill = white(0x14);
    st.visuals.widgets.hovered.bg_fill = white(0x3a);
    st.visuals.widgets.hovered.weak_bg_fill = white(0x26);
    st.visuals.widgets.active.weak_bg_fill = white(0x30);
    for w in [&mut st.visuals.widgets.inactive, &mut st.visuals.widgets.hovered, &mut st.visuals.widgets.active, &mut st.visuals.widgets.noninteractive, &mut st.visuals.widgets.open] {
        w.corner_radius = CornerRadius::same(10);
        w.bg_stroke = Stroke::new(1.0_f32, white(0x1c));
        w.fg_stroke = Stroke::new(1.0_f32, TEXT);
    }
    st.spacing.item_spacing = vec2(8.0, 8.0);
    st.spacing.interact_size.y = 26.0;
    st.spacing.scroll.floating = true;
    st.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.5));
    st.text_styles.insert(egui::TextStyle::Button, semi(14.5));
    st.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.5));
    ctx.set_style(st);
}

fn card(ui: &mut Ui, title: &str, trailing: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, white(0x2b)))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(18))
        .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_rgba_unmultiplied(0, 0, 0, 0x50) })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(4.0, 18.0), Sense::hover());
                ui.painter().rect_filled(r, 2.0, ACCENT);
                ui.label(RichText::new(title).font(semi(17.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), trailing);
            });
            ui.add_space(4.0);
            body(ui);
        });
    ui.add_space(6.0);
}
fn caption(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).size(12.5).color(muted()));
}
fn section(ui: &mut Ui, s: &str) {
    ui.add_space(2.0);
    ui.label(RichText::new(s.to_uppercase()).font(semi(11.5)).color(faint()).extra_letter_spacing(0.6));
}
fn pill(ui: &mut Ui, s: &str, c: Color32) {
    egui::Frame::new().fill(tint(c, 0x30)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (r, _) = ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, c);
            ui.label(RichText::new(s).size(12.5).color(c));
        });
    });
}

#[derive(Clone, Copy, PartialEq)]
#[allow(dead_code)]
enum Btn {
    Primary,
    Soft,
    Danger,
    Stop,
}
fn button(ui: &mut Ui, label: &str, kind: Btn, full: bool) -> egui::Response {
    let (bg, fg) = match kind {
        Btn::Primary => (ACCENT, ACCENT_D),
        Btn::Soft => (white(0x1c), TEXT),
        Btn::Danger => (tint(BAD, 0x38), BAD),
        Btn::Stop => (Color32::from_rgb(0xe5, 0x48, 0x4d), Color32::WHITE),
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), semi(14.5), fg);
    let w = if full { ui.available_width() } else { galley.size().x + 32.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
    let t = ui.ctx().animate_bool(resp.id, resp.hovered());
    let fill = mix(bg, Color32::WHITE, (t * if matches!(kind, Btn::Primary | Btn::Stop) { 50.0 } else { 26.0 }) as u8);
    let rect = if resp.is_pointer_button_down_on() { rect.shrink(1.0) } else { rect };
    ui.painter().rect_filled(rect, 19.0, fill);
    if kind == Btn::Soft {
        ui.painter().rect_stroke(rect, 19.0, Stroke::new(1.0_f32, white(0x1c)), StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
fn switch_row(ui: &mut Ui, label: &str, help: &str, on: &mut bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(semi(14.5)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
            let t = ui.ctx().animate_bool(resp.id, *on);
            ui.painter().rect_filled(rect, 12.0, mix(white(0x26), ACCENT, (t * 255.0) as u8));
            let x = egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t);
            ui.painter().circle_filled(pos2(x, rect.center().y), 9.0, Color32::WHITE);
            clicked = resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        });
    });
    if !help.is_empty() {
        caption(ui, help);
    }
    if clicked {
        *on = !*on;
    }
    clicked
}

/// A slider row. Double-click the name to put it back to `reset`.
fn slider(ui: &mut Ui, name: &str, help: &str, v: &mut f32, lo: f32, hi: f32, reset: f32, show: impl Fn(f32) -> String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let r = ui.add(egui::Label::new(RichText::new(name).font(semi(14.5))).sense(Sense::click())).on_hover_text(format!("{help}\nDouble-click to reset."));
        if r.double_clicked() {
            *v = reset;
            changed = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(show(*v)).font(semi(14.0)).color(ACCENT)));
    });
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click_and_drag());
    let track = Rect::from_min_max(pos2(rect.left() + 9.0, rect.center().y - 2.0), pos2(rect.right() - 9.0, rect.center().y + 2.0));
    if let (true, Some(p)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let steps = 200.0;
        let nv = lo + (t * steps).round() / steps * (hi - lo);
        changed |= nv != *v;
        *v = nv;
    }
    let t = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let x = track.left() + t * track.width();
    ui.painter().rect_filled(track, 2.0, white(0x26));
    ui.painter().rect_filled(Rect::from_min_max(track.min, pos2(x, track.bottom())), 2.0, ACCENT);
    ui.painter().circle_filled(pos2(x, rect.center().y), 8.0, ACCENT);
    ui.painter().circle_filled(pos2(x, rect.center().y), 3.0, Color32::WHITE);
    changed
}
fn stat(ui: &mut Ui, label: &str, value: &str, c: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(label.to_uppercase()).font(semi(10.5)).color(faint()).extra_letter_spacing(0.5));
        ui.label(RichText::new(value).font(bold(19.0)).color(c));
    });
}
fn entry(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    egui::Frame::new()
        .fill(white(0x14))
        .stroke(Stroke::new(1.0_f32, white(0x1c)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| ui.add(egui::TextEdit::singleline(text).hint_text(RichText::new(hint).color(faint())).frame(false).desired_width(width)))
        .inner
}


pub struct App {
    s: Settings,
    heart: Heart,
    session: Option<Session>,
    sessions: Vec<std::path::PathBuf>,
    sessions_at: Option<Instant>,
    note: String,
    note_at: Instant,
    show_key: bool,
    dirty: bool,
    last_save: Instant,
    demo: bool,
}

/// Everything the window needs from the recorder for one frame.
#[derive(Default)]
struct View {
    status: Status,
    track: String,
    lap: u32,
    dist: f64,
    bpm: Option<u16>,
    rows: u64,
    points: Vec<(f32, f32, Option<u16>)>,
    lap_times: Vec<(u32, f64)>,
    note: String,
}
impl Default for Status {
    fn default() -> Self {
        Status::Idle
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, s: Settings, note: Option<String>, demo: bool) -> Self {
        fonts(&cc.egui_ctx);
        style(&cc.egui_ctx);
        let heart = Heart::start(&s.hyperate_id, &s.hyperate_api_key, demo);
        let auto = s.record_on_open && !demo;
        let mut app = App { s, heart, session: None, sessions: vec![], sessions_at: None, note: note.unwrap_or_default(), note_at: Instant::now(), show_key: false, dirty: false, last_save: Instant::now(), demo };
        if auto {
            app.start();
            app.say("Recording started by itself; it waits for you to get in the car.");
        }
        app
    }

    fn say(&mut self, s: impl Into<String>) {
        self.note = s.into();
        self.note_at = Instant::now();
    }

    fn view(&self) -> View {
        match self.session.as_ref() {
            Some(s) => {
                let g = s.live.lock().unwrap();
                View { status: g.status(), track: g.track.clone(), lap: g.lap, dist: g.dist, bpm: g.bpm, rows: g.rows, points: g.points.clone(), lap_times: g.lap_times.clone(), note: g.note.clone() }
            }
            None => View { bpm: self.heart.live(), ..Default::default() },
        }
    }

    fn start(&mut self) {
        self.heart.stop();
        self.heart = Heart::start(&self.s.hyperate_id, &self.s.hyperate_api_key, self.demo);
        self.session = Some(Session::start(&self.s, self.heart.clone(), self.demo));
        self.say("Recording. Get in the car; the map draws itself as you drive.");
    }

    fn finish(&mut self) {
        if let Some(s) = self.session.as_ref() {
            s.stop();
            self.say("Finishing up…");
        }
    }

    fn make_report(&mut self, csv: &std::path::Path) {
        match report::build(csv, self.s.segment_m, self.s.hr_delay_s) {
            Ok(p) => {
                if self.s.open_report {
                    report::open_in_browser(&p);
                }
                self.say(format!("Report saved to {}", p.display()));
            }
            Err(e) => self.say(format!("Couldn't build the report: {e}")),
        }
    }

    fn heart_pill(&self, ui: &mut Ui) {
        match self.heart.state() {
            State::Connected | State::Fake => match self.heart.live() {
                Some(b) => pill(ui, &format!("{b} bpm"), GOOD),
                None => pill(ui, "No reading yet", WARN),
            },
            State::NoKey => pill(ui, "No HypeRate key", WARN),
            State::Connecting => pill(ui, "Connecting", WARN),
            State::Retrying(_) => pill(ui, "Reconnecting", BAD),
            State::Off => pill(ui, "Heart rate off", faint()),
        }
    }

    fn header(&mut self, ui: &mut Ui, v: &View) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
            ui.painter().rect_filled(r, 12.0, ACCENT);
            // a heartbeat line
            let c = r.center();
            let p: Vec<egui::Pos2> = [(-15.0, 0.0), (-7.0, 0.0), (-4.0, -8.0), (0.0, 9.0), (4.0, -5.0), (7.0, 0.0), (15.0, 0.0)].iter().map(|(x, y)| c + vec2(*x, *y)).collect();
            ui.painter().add(egui::Shape::line(p, Stroke::new(2.4_f32, ACCENT_D)));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("LMU Heart Rate").font(bold(22.0)));
                ui.label(RichText::new("Your heart rate around the track").size(13.0).color(muted()));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match &v.status {
                    Status::Recording => pill(ui, if self.demo { "Demo recording" } else { "Recording" }, GOOD),
                    Status::Waiting => pill(ui, "Waiting for the game", WARN),
                    Status::Failed(_) => pill(ui, "Stopped", BAD),
                    _ => {}
                }
                self.heart_pill(ui);
            });
        });
        ui.add_space(8.0);
    }

    fn live_card(&mut self, ui: &mut Ui, v: &View) {
        let recording = matches!(v.status, Status::Recording | Status::Waiting);
        let demo = self.demo;
        let track = if v.track.is_empty() { "Le Mans Ultimate".to_string() } else { v.track.clone() };
        let mut act: Option<&'static str> = None;
        card(
            ui,
            "Session",
            |ui| {
                if recording {
                    caption(ui, &format!("{} rows", v.rows));
                }
            },
            |ui| {
                if recording {
                    ui.label(RichText::new(track).font(semi(16.0)));
                    ui.add_space(2.0);
                    ui.columns(4, |c| {
                        stat(&mut c[0], "Heart rate", &v.bpm.map(|b| b.to_string()).unwrap_or("–".into()), if v.bpm.is_some() { ACCENT } else { muted() });
                        stat(&mut c[1], "Lap", &v.lap.to_string(), TEXT);
                        stat(&mut c[2], "Round the lap", &format!("{:.0} m", v.dist), TEXT);
                        stat(&mut c[3], "Last lap", &v.lap_times.last().map(|(_, t)| fmt_lap(*t)).unwrap_or("–".into()), TEXT);
                    });
                    ui.add_space(6.0);
                    draw_map(ui, &v.points);
                    if matches!(v.status, Status::Waiting) {
                        caption(ui, "Nothing from the game yet. Start Le Mans Ultimate and get in the car.");
                    }
                    ui.add_space(4.0);
                    if button(ui, "Stop and make the report", Btn::Primary, true).clicked() {
                        act = Some("stop");
                    }
                } else {
                    caption(ui, if demo { "Demo mode: a pretend drive with a made-up heart rate, so you can see what you get." } else { "Press start, then drive. The report is built when you stop." });
                    ui.add_space(4.0);
                    ui.columns(2, |c| {
                        if button(&mut c[0], "Start recording", Btn::Primary, true).clicked() {
                            act = Some("start");
                        }
                        if button(&mut c[1], "Demo report", Btn::Soft, true).on_hover_text("Builds a report from a made-up session.").clicked() {
                            act = Some("demo");
                        }
                    });
                }
            },
        );
        match act {
            Some("start") => self.start(),
            Some("stop") => self.finish(),
            Some("demo") => {
                let (track, samples) = report::demo_samples();
                let a = analyse(&samples, self.s.segment_m);
                let dir = sessions_dir();
                let _ = std::fs::create_dir_all(&dir);
                let p = dir.join("demo-report.html");
                match std::fs::write(&p, report::html(&track, "a made-up session", &samples, &a)) {
                    Ok(()) => {
                        report::open_in_browser(&p);
                        self.say(format!("Demo report saved to {}", p.display()));
                    }
                    Err(e) => self.say(format!("Couldn't write the demo report: {e}")),
                }
            }
            _ => {}
        }
    }

    fn laps_card(&mut self, ui: &mut Ui, v: &View) {
        if v.lap_times.is_empty() {
            return;
        }
        // the best lap is the quickest of the plausible ones: anything far
        // quicker than the rest is an out-lap or a reset, not a lap
        let mut times: Vec<f64> = v.lap_times.iter().map(|(_, t)| *t).collect();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = times[times.len() / 2];
        let best = times.iter().copied().filter(|t| *t >= med * 0.75).fold(f64::MAX, f64::min);
        card(ui, "Laps", |_| {}, |ui| {
            egui::ScrollArea::vertical().id_salt("laps").max_height(150.0).stick_to_bottom(true).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (n, t) in &v.lap_times {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Lap {n}")).color(muted()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if *t <= best {
                                pill(ui, "best", ACCENT);
                            } else if *t < med * 0.75 {
                                pill(ui, "part lap", faint());
                            }
                            ui.label(RichText::new(fmt_lap(*t)).font(semi(14.5)));
                        });
                    });
                }
            });
        });
    }

    fn sessions_card(&mut self, ui: &mut Ui) {
        if self.sessions_at.map(|t| t.elapsed() > Duration::from_secs(4)).unwrap_or(true) {
            self.sessions_at = Some(Instant::now());
            self.sessions = record::list_sessions();
        }
        let list = self.sessions.clone();
        let mut open: Option<std::path::PathBuf> = None;
        card(
            ui,
            "Earlier sessions",
            |ui| caption(ui, &sessions_dir().display().to_string()),
            |ui| {
                if list.is_empty() {
                    caption(ui, "Nothing recorded yet.");
                }
                egui::ScrollArea::vertical().id_salt("sessions").max_height(180.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for p in &list {
                        ui.horizontal(|ui| {
                            let name = p.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default();
                            ui.label(RichText::new(name).size(13.5));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.link(RichText::new("open report").size(12.5).color(ACCENT)).clicked() {
                                    open = Some(p.clone());
                                }
                            });
                        });
                    }
                });
            },
        );
        if let Some(p) = open {
            let html = p.with_extension("html");
            if html.exists() {
                report::open_in_browser(&html);
                self.say(format!("Opened {}", html.display()));
            } else {
                self.make_report(&p);
            }
        }
    }

    fn settings_card(&mut self, ui: &mut Ui) {
        let before = self.s.clone();
        let mut s = self.s.clone();
        let mut reconnect = false;
        let show_key = &mut self.show_key;
        card(ui, "Settings", |_| {}, |ui| {
            section(ui, "HypeRate");
            ui.horizontal(|ui| {
                ui.label(RichText::new("ID").color(muted()));
                if entry(ui, &mut s.hyperate_id, "e.g. D9EB6", 120.0).lost_focus() {
                    reconnect = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link(RichText::new(if *show_key { "hide key" } else { "show key" }).size(12.5).color(muted())).clicked() {
                        *show_key = !*show_key;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("API key").color(muted()));
                let w = ui.available_width() - 40.0;
                if *show_key {
                    if entry(ui, &mut s.hyperate_api_key, "from hyperate.io", w).lost_focus() {
                        reconnect = true;
                    }
                } else {
                    let mut hidden = "•".repeat(s.hyperate_api_key.chars().count().min(32));
                    entry(ui, &mut hidden, "from hyperate.io", w);
                }
            });
            caption(ui, "Your key stays on this computer. Without it, laps are still recorded, just with no heart rate.");
            section(ui, "Recording");
            let mut delay = s.hr_delay_s as f32;
            if slider(ui, "Watch delay", "How long your watch takes to get the reading to HypeRate. The heart rate is shifted back by this much so it lines up with where you were.", &mut delay, 0.0, 30.0, 7.0, |v| format!("{v:.0} s")) {
                s.hr_delay_s = delay as f64;
            }
            let mut seg = s.segment_m as f32;
            if slider(ui, "Map detail", "How finely the track is chopped up for the map and the hot spots.", &mut seg, 10.0, 200.0, 50.0, |v| format!("{v:.0} m")) {
                s.segment_m = seg as f64;
            }
            let mut hz = s.poll_hz as f32;
            if slider(ui, "Samples a second", "How often the game is asked where you are.", &mut hz, 1.0, 20.0, 5.0, |v| format!("{v:.0} a second")) {
                s.poll_hz = hz.round() as u32;
            }
            switch_row(ui, "A file per session", "Finish the recording and start a new one when practice turns into qualifying, or the session restarts.", &mut s.new_recording_each_session);
            switch_row(ui, "Keep recording between sessions", "When you leave a session, that file is finished and its report made, then it waits for the next session and carries on. Only Stop ends it.", &mut s.keep_recording);
            switch_row(ui, "Start recording when it opens", "No need to press Start: it begins waiting for the game as soon as the window opens.", &mut s.record_on_open);
            switch_row(ui, "Open the report when it's ready", "", &mut s.open_report);
            section(ui, "Advanced");
            ui.horizontal(|ui| {
                ui.label(RichText::new("Game address").color(muted()));
                entry(ui, &mut s.lmu_api, "127.0.0.1:6397", ui.available_width() - 20.0);
            });
        });
        if s != before {
            self.s = s;
            self.dirty = true;
        }
        if reconnect && self.session.is_none() {
            self.heart.stop();
            self.heart = Heart::start(&self.s.hyperate_id, &self.s.hyperate_api_key, self.demo);
        }
    }
}

/// The track as it's driven, coloured by heart rate.
fn draw_map(ui: &mut Ui, points: &[(f32, f32, Option<u16>)]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), Sense::hover());
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 12.0, mix(CARD, Color32::BLACK, 0x40));
    if points.len() < 3 {
        p.text(rect.center(), Align2::CENTER_CENTER, "The track draws itself as you drive", FontId::proportional(13.0), faint());
        return;
    }
    let (mut minx, mut maxx, mut minz, mut maxz) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for (x, z, _) in points {
        minx = minx.min(*x);
        maxx = maxx.max(*x);
        minz = minz.min(*z);
        maxz = maxz.max(*z);
    }
    let inner = rect.shrink(14.0);
    let scale = (inner.width() / (maxx - minx).max(1.0)).min(inner.height() / (maxz - minz).max(1.0));
    let at = |x: f32, z: f32| pos2(rect.center().x + (x - (minx + maxx) / 2.0) * scale, rect.center().y - (z - (minz + maxz) / 2.0) * scale);
    let bpms: Vec<u16> = points.iter().filter_map(|p| p.2).collect();
    let (lo, hi) = (bpms.iter().copied().min().unwrap_or(0) as f64, bpms.iter().copied().max().unwrap_or(1) as f64);
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let pa = at(a.0, a.1);
        let pb = at(b.0, b.1);
        if (pb - pa).length() > inner.width() / 3.0 {
            continue;
        }
        let col = match a.2 {
            Some(v) => {
                let hex = crate::report::ramp(v as f64, lo, hi).trim_start_matches('#');
                let n = u32::from_str_radix(hex, 16).unwrap_or(0x3fd0ff);
                Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
            }
            None => white(0x40),
        };
        p.line_segment([pa, pb], Stroke::new(4.0_f32, col));
    }
    if let Some(last) = points.last() {
        p.circle_filled(at(last.0, last.1), 4.5, Color32::WHITE);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let v = self.view();
        if !v.note.is_empty() && v.note != self.note {
            self.say(v.note.clone());
        }
        // sessions finished while the recording carries on each get their report
        let done: Vec<std::path::PathBuf> = self.session.as_ref().map(|s| std::mem::take(&mut s.live.lock().unwrap().done)).unwrap_or_default();
        for p in done {
            self.make_report(&p);
        }
        // a finished recording turns into a report
        if let Status::Finished(path) = v.status.clone() {
            self.session = None;
            self.make_report(&path);
        }
        if let Status::Failed(e) = v.status.clone() {
            self.session = None;
            self.say(e);
        }
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ctx, |ui| {
            let r = ui.max_rect();
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(r.left_top(), BG2);
            mesh.colored_vertex(r.right_top(), BG);
            mesh.colored_vertex(r.right_bottom(), BG2);
            mesh.colored_vertex(r.left_bottom(), BG);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(egui::Shape::mesh(mesh));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let w = ui.available_width().min(620.0);
                let pad = ((ui.available_width() - w) / 2.0).max(0.0) + 16.0;
                egui::Frame::new().inner_margin(Margin { left: pad as i8, right: pad as i8, top: 16, bottom: 16 }).show(ui, |ui| {
                    self.header(ui, &v);
                    if !self.note.is_empty() && self.note_at.elapsed() < Duration::from_secs(20) {
                        egui::Frame::new().fill(tint(ACCENT, 0x26)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&self.note).size(13.0).color(ACCENT));
                        });
                        ui.add_space(4.0);
                    }
                    self.live_card(ui, &v);
                    self.laps_card(ui, &v);
                    self.sessions_card(ui);
                    self.settings_card(ui);
                    ui.vertical_centered(|ui| ui.label(RichText::new(format!("LMU Heart Rate {VERSION} · heart rate from HypeRate, lap data from the game")).size(11.5).color(faint())));
                });
            });
        });
        if self.dirty && self.last_save.elapsed() > Duration::from_millis(700) && !ctx.input(|i| i.pointer.any_down()) {
            self.dirty = false;
            self.last_save = Instant::now();
            self.s.save();
        }
        ctx.request_repaint_after(Duration::from_millis(200));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.s.save();
        if let Some(s) = self.session.as_ref() {
            s.stop();
        }
        self.heart.stop();
    }
}
