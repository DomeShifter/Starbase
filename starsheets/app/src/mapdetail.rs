//! "Map detail" (card 45): which map Photos → Places shows, and for the owner the larger ones to
//! download or remove. ONE piece for both places that show it: Settings → Photos and the round
//! button on the Places map. It talks to `api/photos/map`; the server decides who may do what.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::cell::RefCell;
use std::rc::Rc;

use egui::{RichText, Ui};
use serde_json::{Value as Json, json};
use starbase_design::ui::{Confirm, MessageTone, inline_message::message_colour};

use crate::store::{Backend, Method};
use crate::{house, theme};

/// Asked again this often while a download runs, else now and then (another owner may act).
const RUNNING: f64 = 1.5;
const QUIET: f64 = 15.0;
/// A row this narrow has its buttons under the words; one with two buttons already from [`WIDE`].
const NARROW: f32 = 330.0;
const WIDE: f32 = 480.0;

const CHANGES: &str = "map-changes";

/// How often this page saw the server's map change: Places asks which one it is now when it rises.
pub(crate) fn changes(ctx: &egui::Context) -> u64 {
    ctx.data(|d| d.get_temp(egui::Id::unique(CHANGES))).unwrap_or(0)
}

enum Reply {
    /// The state asked for by this number (None: it couldn't be had).
    State(u64, Option<Json>),
    /// What was pressed is done, or why not.
    Did(Option<String>),
}

#[derive(Default)]
pub(crate) struct MapDetail {
    state: Option<Json>,
    failed: bool,
    /// The number of the state asked for last; an answer to an older one is out of date.
    number: u64,
    asking: bool,
    ask_at: f64,
    /// A button was pressed and the server hasn't answered yet.
    sent: bool,
    said: Option<String>,
    /// The map about to be removed: its id, name and size.
    confirm: Option<(String, String, u64)>,
    inbox: Rc<RefCell<Vec<Reply>>>,
}

/// "412 MB", "1.3 GB", "1 GB", "212 GB".
pub(crate) fn size_words(bytes: u64) -> String {
    if bytes >= 10_000_000_000 {
        return format!("{} GB", bytes / 1_000_000_000);
    }
    let w = starbase_design::ui::gb_words(bytes);
    w.replace(".0 GB", " GB")
}

/// Free space: rounded down, never more than there is.
fn free_words(bytes: u64) -> String {
    size_words(if bytes >= 1_000_000_000 { bytes / 100_000_000 * 100_000_000 } else { bytes })
}

/// What a level adds, in a sentence.
fn sentence(level: u64) -> &'static str {
    match level {
        0..=7 => "Countries, cities and main roads. Comes with Starbase.",
        8 | 9 => "Adds towns and more roads.",
        _ => "Adds villages, small roads and rivers.",
    }
}

/// What somebody who isn't the owner reads.
fn for_others(level: Option<u64>) -> &'static str {
    match level {
        None => "This map shows countries and the largest cities.",
        Some(0..=7) => "This map shows countries, cities and main roads. The owner of this server can add towns and villages in Settings.",
        Some(8 | 9) => "This map shows countries, cities, towns and roads. The owner of this server can add villages in Settings.",
        Some(_) => "This map shows countries, cities, towns, villages and small roads. The owner of this server can change this in Settings.",
    }
}

/// The part under a download's row, the same for every download (maps, face models, AI tags): a
/// thin line, and the words. Returns where it is.
pub(crate) fn progress(ui: &mut Ui, done: f32, words: &str) -> egui::Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = house::XS;
        let w = ui.available_width();
        starbase_design::ui::progress_line(ui, theme::look(), w, done);
        house::note(ui, words);
    })
    .response
}

/// What went wrong with a download, or keeps it from starting; it can be copied.
pub(crate) fn problem(ui: &mut Ui, tone: MessageTone, words: &str) -> egui::Response {
    let ink = message_colour(theme::look(), tone, ui.visuals().dark_mode);
    ui.add(starbase_design::ui::copyable(RichText::new(words).size(house::NOTE).color(ink)).wrap())
}

fn line(ui: &mut Ui) {
    ui.add_space(house::M);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::divider());
    ui.add_space(house::M);
}

/// A button of a row: what it does, its words, whether it works now.
struct Act {
    /// The address's last word.
    what: &'static str,
    words: &'static str,
    id: String,
    on: bool,
}

/// What one row shows, worked out from the server's answer (no drawing).
struct Row {
    name: String,
    sentence: String,
    bytes: u64,
    in_use: bool,
    acts: Vec<Act>,
    /// The line and its words.
    progress: Option<(f32, String)>,
    problem: Option<(MessageTone, String)>,
}

fn row(state: &Json, r: &Json) -> Row {
    let d = &state["detail"];
    let (level, name) = (r["level"].as_u64().unwrap_or(0), r["name"].as_str().unwrap_or("").to_string());
    let text = |v: &Json| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let job = Some(&d["job"]).filter(|j| j.is_object());
    let mine = job.filter(|j| j["level"] == r["level"]);
    let outside = d["outside"] == true;
    let (here, comes_with) = (r["here"] == true, r["comes_with"] == true);
    let mut out = Row {
        sentence: if comes_with || level >= 8 { sentence(level).into() } else { String::new() },
        bytes: r["bytes"].as_u64().unwrap_or(0),
        in_use: r["in_use"] == true,
        acts: vec![],
        progress: None,
        problem: None,
        name,
    };
    let act = |what, words, id: Option<String>, on| Act { what, words, id: id.unwrap_or_default(), on };
    let full = |rest: u64| {
        let (free, spare) = (d["free"].as_u64()?, d["spare"].as_u64().unwrap_or(0));
        (free < rest.saturating_add(spare)).then(|| {
            let (rest, spare, free) = (size_words(rest), size_words(spare), free_words(free));
            (MessageTone::Warning, format!("Not enough space. It needs {rest} and {spare} must stay free; this server has {free} free."))
        })
    };
    if let Some(j) = mine {
        let (got, all) = (j["got"].as_u64().unwrap_or(0), j["bytes"].as_u64().unwrap_or(0).max(1));
        let id = text(&j["id"]);
        if j["running"] == true {
            let done = (got as f64 / all as f64) as f32;
            let words = if j["checking"] == true {
                "Checking the map. It is used as soon as that is done.".to_string()
            } else {
                format!("Downloading: {} of {}. It goes on when you leave this page.", size_words(got), size_words(all))
            };
            out.progress = Some((done, words));
            out.acts.push(act("stop", "Stop", id, true));
        } else {
            let kept = if got > 0 { format!(" The {} already here is kept.", size_words(got)) } else { String::new() };
            if j["old"] == true {
                out.problem = Some((MessageTone::Warning, "This unfinished download is of a map that isn't offered any more.".into()));
            } else {
                let space = full(all.saturating_sub(got));
                let why = match text(&j["why"]) {
                    Some(w) => (MessageTone::Problem, format!("The download stopped: {w}{kept}")),
                    None => (MessageTone::Warning, format!("The download was stopped.{kept}")),
                };
                out.acts.push(act("download", "Continue", id.clone(), space.is_none() && !outside));
                out.problem = Some(space.unwrap_or(why));
            }
            out.acts.push(act("discard", "Discard", id, true));
        }
    } else if let Some(o) = Some(&r["offer"]).filter(|o| o.is_object()) {
        // A smaller map than the one in use adds nothing: no button (unless it is here itself).
        if r["included_in"].is_null() || here {
            let bytes = o["bytes"].as_u64().unwrap_or(0);
            let space = full(bytes).filter(|_| job.is_none());
            out.acts.push(act("download", if here { "Update" } else { "Download" }, text(&o["id"]), space.is_none() && job.is_none()));
            if here {
                out.sentence = format!("{} A newer map is there: {}.", out.sentence, size_words(bytes));
            }
            out.problem = space;
        }
    }
    if here {
        out.acts.push(act("remove", "Remove", text(&r["id"]), mine.is_none_or(|j| j["running"] != true)));
    }
    if let Some(n) = text(&r["included_in"]).filter(|_| !here && mine.is_none() && !comes_with) {
        out.sentence = format!("Included in {n}.");
    }
    if let Some(why) = text(&r["fault"]).filter(|_| mine.is_none()) {
        out.problem = Some((MessageTone::Problem, format!("This map can't be used: {}.", why.trim_end_matches('.'))));
    }
    if let Some(why) = text(&r["said"]).filter(|_| mine.is_none()) {
        out.problem = Some((MessageTone::Problem, why));
    }
    out
}

/// The grey sentences at the foot.
fn foot(d: &Json) -> String {
    let mut out = d["free"].as_u64().map(|f| format!("This server has {} free. ", free_words(f))).unwrap_or_default();
    let larger = d["rows"].as_array().into_iter().flatten().any(|r| r["here"] == true);
    if larger {
        out.push_str("Only one larger map is kept: a new one takes its place. ");
    }
    if d["outside"] != true {
        out.push_str("Larger maps come from Starbase's own page on github.com. ");
    }
    out + "Map data © OpenStreetMap"
}

/// With a map from outside Starbase: is there anything to do in the rows below?
fn outside_words(state: &Json) -> &'static str {
    let left = state["detail"]["rows"].as_array().into_iter().flatten().any(|r| !row(state, r).acts.is_empty());
    if left {
        "This server is set to use a map from outside Starbase. What was downloaded before isn't shown; it can be taken away below."
    } else {
        "This server is set to use a map from outside Starbase, so there is nothing to choose here."
    }
}

/// Which map Places shows once the one with this id is removed.
fn left_after(d: &Json, id: &str) -> String {
    let find = |f: &dyn Fn(&Json) -> bool| d["rows"].as_array().into_iter().flatten().find(|r| f(r));
    if find(&|r| r["id"] == id && r["in_use"] == true).is_none() {
        return "The map shown in Places stays the same.".into();
    }
    match find(&|r| r["comes_with"] == true).and_then(|r| r["name"].as_str()) {
        Some(n) => format!("The map goes back to {n}."),
        None => "The map goes back to countries and the largest cities.".into(),
    }
}

impl MapDetail {
    /// Whether the question "Remove…?" is open: Escape is its own then.
    pub fn asks(&self) -> bool {
        self.confirm.is_some()
    }

    fn ask(&mut self, ctx: &egui::Context, store: &Backend) {
        self.number += 1;
        self.asking = true;
        let (inbox, ctx2, n) = (self.inbox.clone(), ctx.clone(), self.number);
        let done = Box::new(move |a: Result<(u16, Vec<u8>), String>| {
            let v = a.ok().filter(|a| a.0 == 200).and_then(|a| serde_json::from_slice(&a.1).ok());
            inbox.borrow_mut().push(Reply::State(n, v));
            ctx2.request_repaint();
        });
        store.call(ctx, Method::Get, "api/photos/map", None, done);
    }

    fn send(&mut self, ctx: &egui::Context, store: &Backend, what: &str, id: &str) {
        self.sent = true;
        self.said = None;
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        let done = Box::new(move |a: Result<(u16, Vec<u8>), String>| {
            let no = match a {
                Ok((s, _)) if s < 400 => None,
                Ok((_, b)) => {
                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                    Some(v["error"].as_str().unwrap_or("The server couldn't do that. Try again.").to_string())
                }
                Err(_) => Some("The server can't be reached. Try again.".to_string()),
            };
            inbox.borrow_mut().push(Reply::Did(no));
            ctx2.request_repaint();
        });
        store.call(ctx, Method::Post, &format!("api/photos/map/{what}"), Some(json!({"id": id}).to_string().into_bytes()), done);
    }

    fn take(&mut self, ctx: &egui::Context, now: f64) {
        let got = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in got {
            match r {
                Reply::Did(no) => {
                    self.sent = false;
                    self.said = no;
                    // Whatever was asked before this is out of date.
                    self.number += 1;
                    self.asking = false;
                    self.ask_at = now;
                }
                Reply::State(n, v) if n == self.number => {
                    self.asking = false;
                    self.failed = v.is_none();
                    let running = v.as_ref().or(self.state.as_ref()).is_some_and(|v| v["detail"]["job"]["running"] == true);
                    self.ask_at = now + if running { RUNNING } else { QUIET };
                    if let Some(v) = v {
                        if self.state.as_ref().is_some_and(|old| old["map"]["version"] != v["map"]["version"]) {
                            ctx.data_mut(|d| *d.get_temp_mut_or_default::<u64>(egui::Id::unique(CHANGES)) += 1);
                        }
                        self.state = Some(v);
                    }
                }
                Reply::State(..) => {}
            }
        }
    }

    /// Draws the heading, the rows and the foot; `at` begins the names of the test-hook targets.
    pub fn ui(&mut self, ui: &mut Ui, store: &Backend, at: &str) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.take(&ctx, now);
        if !self.asking && !self.sent && now >= self.ask_at {
            self.ask(&ctx, store);
        }
        if !self.asking {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((self.ask_at - now).max(0.05)));
        }
        let title = house::section(ui, "Map detail");
        house::target(&ctx, at, title.rect);
        house::note(ui, "How much the map in Places shows, for everyone on this server.");
        let Some(state) = self.state.clone() else {
            ui.add_space(house::S);
            if self.failed {
                house::note(ui, "The maps of this server can't be read right now.");
            } else {
                starbase_design::ui::loading_line(ui, theme::look());
            }
            return;
        };
        let d = &state["detail"];
        if d["outside"] == true {
            ui.add_space(house::S);
            house::note(ui, outside_words(&state));
        }
        if d["owner"] != true {
            if d["outside"] != true {
                ui.add_space(house::S);
                house::note(ui, for_others(state["map"]["level"].as_u64()));
            }
            return;
        }
        let mut pressed: Option<(&'static str, String)> = None;
        for r in d["rows"].as_array().into_iter().flatten() {
            line(ui);
            let v = row(&state, r);
            if let Some((what, id)) = self.row_ui(ui, at, &v) {
                if what == "remove" {
                    self.confirm = Some((id, v.name.clone(), v.bytes));
                } else {
                    pressed = Some((what, id));
                }
            }
        }
        if let Some(why) = &self.said {
            ui.add_space(house::S);
            problem(ui, MessageTone::Problem, why);
        }
        line(ui);
        house::note(ui, &foot(d));
        if let Some((id, name, bytes)) = self.confirm.clone() {
            let words = format!("Removes {} from this server. {} Your pictures and their places stay.", size_words(bytes), left_after(d, &id));
            match house::confirm(&ctx, &format!("{at}:remove-map"), &format!("Remove the {name} map?"), &words, "Remove") {
                Confirm::Open => {}
                Confirm::Cancel => self.confirm = None,
                Confirm::Yes => {
                    self.confirm = None;
                    pressed = Some(("remove", id));
                }
            }
        }
        if let Some((what, id)) = pressed {
            self.send(&ctx, store, what, &id);
        }
    }

    fn row_ui(&self, ui: &mut Ui, at: &str, v: &Row) -> Option<(&'static str, String)> {
        let mut hit = None;
        let wide = ui.available_width();
        let under = !v.acts.is_empty() && (wide < NARROW || v.acts.len() > 1 && wide < WIDE);
        let buttons = |ui: &mut Ui, hit: &mut Option<(&'static str, String)>, back: bool| {
            let mut one = |a: &Act| {
                let on = a.on && !self.sent;
                let r = ui.add_enabled(on, house::secondary(a.words));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, format!("{} {}", a.words, v.name)));
                house::target(ui.ctx(), &format!("{at}:{}:{}", v.name.to_lowercase(), a.words.to_lowercase()), r.rect);
                if r.clicked() {
                    *hit = Some((a.what, a.id.clone()));
                }
            };
            if back { v.acts.iter().rev().for_each(&mut one) } else { v.acts.iter().for_each(&mut one) }
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = house::S;
            house::setting_row(ui, &v.name, &v.sentence, |ui| {
                // From the right.
                if !under {
                    buttons(ui, &mut hit, true);
                }
                if v.in_use {
                    if !under && !v.acts.is_empty() {
                        ui.add_space(house::S);
                    }
                    let green = starbase_design::ui::kept_colour(ui.visuals().dark_mode);
                    ui.spacing_mut().item_spacing.x = house::XS;
                    let r = ui.label(RichText::new("In use").size(house::BODY).color(green));
                    house::target(ui.ctx(), &format!("{at}:{}:in-use", v.name.to_lowercase()), r.rect);
                    if let Some(i) = crate::icons::icon_in("check", green) {
                        ui.add(i);
                    }
                    ui.add_space(house::S);
                }
                ui.label(RichText::new(size_words(v.bytes)).size(house::BODY).color(theme::text_dim()));
            });
            if under {
                ui.horizontal(|ui| buttons(ui, &mut hit, false));
            }
            if let Some((done, words)) = &v.progress {
                let r = progress(ui, *done, words);
                house::target(ui.ctx(), &format!("{at}:{}:progress", v.name.to_lowercase()), r.rect);
            }
            if let Some((tone, words)) = &v.problem {
                let r = problem(ui, *tone, words);
                house::target(ui.ctx(), &format!("{at}:{}:problem", v.name.to_lowercase()), r.rect);
            }
        });
        hit
    }

    /// What it shows, for the browser checks.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let Some(s) = &self.state else { return json!({"loaded": false, "failed": self.failed}) };
        let rows = s["detail"]["rows"].as_array().into_iter().flatten().map(|r| {
            let v = row(s, r);
            json!({
                "name": v.name, "sentence": v.sentence, "size": size_words(v.bytes), "in_use": v.in_use,
                "buttons": v.acts.iter().map(|a| json!([a.words, a.on && !self.sent])).collect::<Vec<_>>(),
                "progress": v.progress.as_ref().map(|p| &p.1), "problem": v.problem.as_ref().map(|p| &p.1),
            })
        });
        json!({
            "loaded": true, "owner": s["detail"]["owner"], "outside": s["detail"]["outside"], "version": s["map"]["version"],
            "level": s["map"]["level"], "rows": rows.collect::<Vec<_>>(), "foot": foot(&s["detail"]), "said": self.said, "confirm": self.asks(),
        })
    }
}

#[cfg(test)]
#[path = "mapdetail_tests.rs"]
mod tests;
