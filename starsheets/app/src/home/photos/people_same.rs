//! "Look at all 32" (card 650): a window with every face of a "Same person?" group, so nobody is
//! added to a person unseen. The person's known faces first, then the asked-about ones, least like
//! the person first, in batches of [`BATCH`]. All start ticked; a click takes a face out. Each
//! batch is saved by itself; closing keeps what was saved, and the rest stays a question.
//!
//! A face counts as seen after [`LOOK`] on screen with its own picture (not the blurred stand-in
//! cut from the photo), so a second press right after "Add" can't add faces nobody looked at. The
//! main button waits for every face of the batch, and always wakes in the end: "Show them" goes to
//! faces that were scrolled past, and a face whose picture can't be had (or doesn't come for
//! [`PATIENCE`]) is not sent, so it stays a question.

use std::collections::{HashMap, HashSet};

use egui::{Rect, Sense, Ui, pos2, vec2};
use serde_json::{Value as Json, json};

use super::super::{Got, LARGE, PhotoMode, SMALL};
use super::fix::{done_and_left, left_words};
use super::{FaceCard, Question, face_card, who_label};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;

/// The most faces of one batch (the server takes no more).
pub(super) const BATCH: usize = 60;
const WIDTH: f32 = 1120.0;
const FACE: f32 = 88.0;
const GAP: f32 = 10.0;
const KNOWN: f32 = 56.0;
/// Seconds a face must have been on screen, in total, to count as seen.
pub(super) const LOOK: f32 = 1.0;
/// One drawn frame counts for at most this long: a stall isn't looking.
pub(super) const FRAME: f32 = 0.1;
/// Seconds without any new picture before the ones still missing are left out of the batch.
const PATIENCE: f32 = 10.0;
/// The face beside its whole photo, at most.
const BIG: f32 = 256.0;
/// The line with the last batch's Undo.
const LINE: f32 = 24.0;
/// The window's height without the grid: title, known faces, headings, lines, footer, margins.
const AROUND: f32 = 420.0;
/// While it isn't known whether a batch was saved.
const STILL: &str = "The ticks can't change until you press the button again";
const NOT_KNOWN: &str = "It isn't known whether the last faces were saved.";

/// A refused or failed request: the HTTP status (0: no answer) and the words.
type Refused = (u16, String);

/// What the window asks: its words, what it loads and what it sends. The window itself (list,
/// ticks, batches, the whole photo, Undo) is the same for every use; another use is another case.
#[derive(Clone)]
enum Ask {
    /// "Is this Sam?" about the group of `face`.
    Question { face: i64, person: String, name: String },
}

impl Ask {
    fn name(&self) -> &str {
        match self {
            Ask::Question { name, .. } => name,
        }
    }

    fn title(&self) -> String {
        match self {
            Ask::Question { name, .. } if name.trim().is_empty() => "Are these all the same person?".into(),
            Ask::Question { name, .. } => format!("Are these all {name}?"),
        }
    }

    fn known_heading(&self) -> String {
        match self {
            Ask::Question { name, .. } => format!("Already {}", who_label(name)),
        }
    }

    /// Over the faces asked about: they are not this person's yet.
    fn heading(&self) -> String {
        match self {
            Ask::Question { name, .. } => format!("Maybe {}", who_label(name)),
        }
    }

    /// Over the grid; `any`: a face of the batch is ticked.
    fn hint(&self, any: bool) -> String {
        match self {
            Ask::Question { name, .. } if !any => {
                format!("Click a face to tick it: the others are kept as not {}. The least alike come first.", who_label(name))
            }
            Ask::Question { name, .. } => format!("Click a face to untick it: it is kept as not {}. The least alike come first.", who_label(name)),
        }
    }

    /// The main button's words, for `n` ticked faces.
    fn main(&self, n: usize) -> String {
        match self {
            Ask::Question { name, .. } if n == 0 => format!("None of these is {}", who_label(name)),
            Ask::Question { name, .. } => format!("Add {n} to {}", who_label(name)),
        }
    }

    /// Beside the whole photo: what the tick means.
    fn tick_note(&self, on: bool) -> String {
        match self {
            Ask::Question { name, .. } if on => format!("Ticked: this is {}", who_label(name)),
            Ask::Question { name, .. } => format!("Not ticked: this is not {}", who_label(name)),
        }
    }

    /// Where the faces come from: `{"known", "faces"}`.
    fn load(&self) -> (String, Json) {
        match self {
            Ask::Question { face, person, .. } => (format!("api/photos/people/{person}/same/open"), json!({ "face": face })),
        }
    }

    /// Where a batch goes: the faces shown and the ticked ones.
    fn save(&self, shown: &[i64], ticked: &[i64]) -> (String, Json) {
        match self {
            Ask::Question { person, .. } => (format!("api/photos/people/{person}/same"), json!({"shown": shown, "yes": ticked})),
        }
    }

    /// What a saved batch did, from the server's answer.
    fn saved(&self, v: &Json) -> String {
        match self {
            Ask::Question { name, .. } => saved_words(v, name),
        }
    }
}

/// A batch that was saved, for Undo.
struct Saved {
    words: String,
    /// The record to undo (None: nothing was changed).
    merge: Option<i64>,
    start: usize,
}

/// The open window.
pub(super) struct Sheet {
    /// Which opening this is: an answer to an earlier one is not for this window.
    opening: u64,
    ask: Ask,
    known: Vec<FaceCard>,
    /// Every face, in the order of this sitting (None: still loading).
    pub(super) faces: Option<Vec<FaceCard>>,
    /// The first face of the batch on screen.
    start: usize,
    /// The unticked faces of every batch of this sitting: a batch keeps its ticks while another
    /// one is undone or saved.
    pub(super) off: HashSet<i64>,
    /// The faces that were looked at since their batch came on screen ([`Sheet::go_to`]).
    seen: HashSet<i64>,
    /// How many times a batch came on screen: each starts at the top.
    visits: usize,
    /// Seconds each face was on screen so far, and the time of the last frame.
    looked: HashMap<i64, f32>,
    clock: f64,
    /// Pictures of the batch that are here, and the seconds since the last one came.
    here: usize,
    quiet: f32,
    /// "Show them" was pressed: scroll to the first face not seen.
    jump: bool,
    /// The last save got no clear answer: it may have been kept or not. The ticks stand still until
    /// that is known: a face unticked now could have been added already.
    unsure: bool,
    /// What the last save sent (shown, ticked): pressing again while unsure sends the same.
    sent: (Vec<i64>, Vec<i64>),
    /// The last Undo got no clear answer.
    undo_unsure: bool,
    /// A save or an undo is under way.
    busy: bool,
    error: Option<String>,
    last: Option<Saved>,
    /// Something was saved: the list is read again when the window closes.
    changed: bool,
    /// The face whose whole photo is shown instead of the grid.
    pub(super) photo: Option<FaceCard>,
}

#[derive(Default)]
pub(in crate::home) struct Sheets {
    pub(super) sheet: Option<Sheet>,
    openings: u64,
}

impl Sheets {
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let Some(s) = &self.sheet else { return Json::Null };
        json!({"faces": s.faces.as_ref().map(Vec::len), "start": s.start, "batch": s.batch().iter().map(|f| f.face).collect::<Vec<_>>(),
            "off": s.batch().iter().filter(|f| s.off.contains(&f.face)).count(), "unsure": s.unsure, "shown": s.shown().len(), "here": s.here, "busy": s.busy, "error": s.error, "last": s.last.as_ref().map(|l| &l.words), "photo": s.photo.as_ref().map(|f| f.face)})
    }
}

/// What was pressed this frame.
enum Do {
    Toggle(i64),
    Photo(FaceCard),
    Faces,
    Save,
    Undo,
    Close,
}

impl Sheet {
    fn batch(&self) -> &[FaceCard] {
        let all = self.faces.as_deref().unwrap_or_default();
        &all[self.start.min(all.len())..(self.start + BATCH).min(all.len())]
    }

    /// "32 faces", or "61-120 of 266" when there is more than one batch.
    fn place(&self) -> String {
        let all = self.faces.as_ref().map_or(0, Vec::len);
        if all <= BATCH {
            starbase_design::ui::plural(all as u64, "face", "faces")
        } else {
            format!("{}-{} of {all}", self.start + 1, self.start + self.batch().len())
        }
    }

    /// The faces of the batch that were shown: the answer is about these.
    fn shown(&self) -> Vec<i64> {
        self.batch().iter().map(|f| f.face).filter(|f| self.seen.contains(f)).collect()
    }

    fn ticked(&self) -> Vec<i64> {
        self.shown().into_iter().filter(|f| !self.off.contains(f)).collect()
    }

    /// What "Add" sends now: the faces shown and the ticked ones.
    fn to_send(&self) -> (Vec<i64>, Vec<i64>) {
        if self.unsure { self.sent.clone() } else { (self.shown(), self.ticked()) }
    }

    fn toggle(&mut self, face: i64) {
        if !self.busy && !self.unsure && !self.off.remove(&face) {
            self.off.insert(face);
        }
    }

    /// To the batch that starts at `start`, with the ticks it had. It has to be looked at, also
    /// when it was on screen before.
    pub(super) fn go_to(&mut self, start: usize) {
        self.start = start;
        self.visits += 1;
        let faces: Vec<i64> = self.batch().iter().map(|f| f.face).collect();
        for f in &faces {
            self.seen.remove(f);
            self.looked.remove(f);
        }
        (self.here, self.quiet, self.jump) = (0, 0.0, false);
        self.photo = None;
    }
}

#[cfg(test)]
impl Sheet {
    pub(super) fn saved_for_test(&mut self, words: &str) {
        self.last = Some(Saved { words: words.into(), merge: Some(1), start: 180 });
        self.changed = true;
    }

    /// As after a save without an answer.
    pub(super) fn unsure_for_test(&mut self) {
        self.sent = (self.shown(), self.ticked());
        (self.unsure, self.changed) = (true, true);
    }
}

/// The id of a face's own picture (the face cut out sharp, not the photo it is in).
pub(super) fn own_picture(f: &FaceCard) -> String {
    format!("face/{}/{}", f.face, f.id)
}

/// No answer, or the server stumbled: what was asked may have been done.
fn no_answer(code: u16) -> bool {
    code == 0 || code >= 500
}

/// The words [`Ask::saved`] put with a batch's answer.
fn words_of(v: &Json) -> String {
    v["words"].as_str().unwrap_or_default().to_string()
}

/// What a saved batch did: "Added 57 to Sam. 3 are not Sam."
pub(super) fn saved_words(v: &Json, name: &str) -> String {
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    let who = who_label(name);
    let mut out = Vec::new();
    if n("added") > 0 {
        out.push(format!("Added {} to {who}.", n("added")));
    }
    match n("not") {
        0 => {}
        1 => out.push(format!("1 is not {who}.")),
        k => out.push(format!("{k} are not {who}.")),
    }
    match n("left") {
        0 => {}
        1 => out.push("1 was left alone: it was answered meanwhile.".into()),
        k => out.push(format!("{k} were left alone: they were answered meanwhile.")),
    }
    out.join(" ")
}

impl PhotoMode {
    fn sheet_call(&self, ctx: &egui::Context, store: &Backend, url: &str, body: &Json, got: impl FnOnce(Result<Json, Refused>) -> Got + 'static) {
        let (inbox, ctx2) = (self.library_inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Post,
            url,
            Some(body.to_string().into_bytes()),
            Box::new(move |a| {
                let r = match a {
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        if s == 200 { Ok(v) } else { Err((s, v["error"].as_str().map_or(format!("The server said {s}."), str::to_string))) }
                    }
                    Err(e) => Err((0, e)),
                };
                PhotoMode::push(&inbox, &ctx2, got(r));
            }),
        );
    }

    /// "Look at all 32": the window opens at once, the faces follow.
    pub(super) fn sheet_open(&mut self, ctx: &egui::Context, store: &Backend, q: &Question) {
        self.sheet_show(ctx, store, Ask::Question { face: q.face, person: q.person.clone(), name: q.name.clone() });
    }

    fn sheet_show(&mut self, ctx: &egui::Context, store: &Backend, ask: Ask) {
        let (url, body) = ask.load();
        let s = &mut self.alb.ppl.sheets;
        s.openings += 1;
        let opening = s.openings;
        s.sheet = Some(Sheet {
            opening,
            ask,
            known: Vec::new(),
            faces: None,
            start: 0,
            off: HashSet::new(),
            seen: HashSet::new(),
            visits: 0,
            looked: HashMap::new(),
            clock: 0.0,
            here: 0,
            quiet: 0.0,
            jump: false,
            unsure: false,
            sent: Default::default(),
            undo_unsure: false,
            busy: false,
            error: None,
            last: None,
            changed: false,
            photo: None,
        });
        self.sheet_call(ctx, store, &url, &body, move |r| Got::SheetOpened(opening, r));
    }

    fn sheet_of(&mut self, opening: u64) -> Option<&mut Sheet> {
        self.alb.ppl.sheets.sheet.as_mut().filter(|s| s.opening == opening)
    }

    pub(in crate::home) fn sheet_opened(&mut self, ctx: &egui::Context, store: &Backend, opening: u64, r: Result<Json, Refused>) {
        let Some(s) = self.sheet_of(opening) else { return };
        let cards = |v: &Json| v.as_array().into_iter().flatten().filter_map(face_card).collect::<Vec<_>>();
        match r {
            Ok(v) if v["faces"].as_array().is_some_and(|f| !f.is_empty()) => {
                s.known = cards(&v["known"]);
                s.faces = Some(cards(&v["faces"]));
            }
            // Answered meanwhile (another tab, another person): nothing to look at.
            Ok(_) | Err((404, _)) => {
                self.alb.ppl.sheets.sheet = None;
                self.error = Some("That question was already answered.".into());
                self.people_changed(ctx, store, None);
            }
            // The question is still on the page: opened again, it asks again.
            Err((_, e)) => {
                self.alb.ppl.sheets.sheet = None;
                self.error = Some(e);
            }
        }
    }

    pub(in crate::home) fn sheet_saved(&mut self, ctx: &egui::Context, store: &Backend, opening: u64, name: String, r: Result<Json, Refused>) {
        // Every face of the batch was answered elsewhere: there is nothing left to do for it.
        let r = match r {
            Err((404, _)) => Ok(json!({"left": 0, "gone": true})),
            r => r,
        };
        let Some(s) = self.sheet_of(opening) else {
            // The window was closed before the answer: the bar at the bottom says what happened.
            match r {
                Ok(v) => self.sheet_bar(ctx, store, v["merge"].as_i64(), words_of(&v), name),
                Err((code, e)) => {
                    self.error = Some(if no_answer(code) { format!("{e} {NOT_KNOWN}") } else { e });
                    self.people_changed(ctx, store, None);
                }
            }
            return;
        };
        s.busy = false;
        match r {
            Ok(v) => {
                let gone = v["gone"] == true;
                let words = match (gone, std::mem::take(&mut s.unsure)) {
                    (false, _) => words_of(&v),
                    (true, false) => "These faces were answered meanwhile. Nothing was changed.".into(),
                    (true, true) => "These faces are answered already.".into(),
                };
                s.last = Some(Saved { words, merge: v["merge"].as_i64(), start: s.start });
                s.undo_unsure = false;
                s.changed = true;
                self.sheet_next(ctx, store);
            }
            // No answer, or the server stumbled: the batch may be saved. Pressing again tells, as
            // the server then answers with what it kept.
            Err((code, e)) => {
                if no_answer(code) {
                    // An Undo without an answer came before this save: "undone already" says
                    // nothing about these faces any more.
                    (s.unsure, s.undo_unsure, s.changed) = (true, false, true);
                    s.error = Some(format!("{e} It isn't known whether these faces were saved: press the button again to see."));
                } else {
                    s.error = Some(e);
                }
            }
        }
    }

    pub(in crate::home) fn sheet_undone(&mut self, ctx: &egui::Context, store: &Backend, opening: u64, r: Result<Json, Refused>) {
        let Some(s) = self.sheet_of(opening) else {
            match r {
                Ok(v) => self.unmerged(ctx, store, &done_and_left("Undone", &v)),
                Err((_, e)) => self.error = Some(e),
            }
            return;
        };
        s.busy = false;
        // The window shows the batch again: a face that stayed where it was is named.
        if let Ok(Some(n)) = r.as_ref().map(|v| v["left"].as_u64().filter(|n| *n > 0)) {
            s.error = Some(left_words(n as usize).trim_start().into());
        }
        match r {
            Err((code, e)) if !(code == 409 && s.undo_unsure && e.contains("undone already")) => {
                s.error = Some(e);
                if no_answer(code) {
                    s.undo_unsure = true;
                    if let Some(l) = s.last.as_mut() {
                        l.words = "The last faces may be undone already.".into();
                    }
                }
            }
            // Undone, now or by the Undo whose answer got lost. The server only undoes the latest
            // batch, so one sent after it without an answer was not kept so far: the ticks are free.
            // Should it still land, the server takes it as the answer only to the same ticks.
            _ => {
                (s.unsure, s.undo_unsure) = (false, false);
                if let Some(l) = s.last.take() {
                    s.go_to(l.start);
                }
            }
        }
    }

    /// The next batch, or the end: the window closes and the bar offers the last batch's Undo.
    fn sheet_next(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(s) = self.alb.ppl.sheets.sheet.as_mut() else { return };
        let next = s.start + BATCH;
        if next < s.faces.as_ref().map_or(0, Vec::len) {
            s.go_to(next);
        } else {
            self.sheet_close(ctx, store);
        }
    }

    fn sheet_close(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(s) = self.alb.ppl.sheets.sheet.take() else { return };
        let name = s.ask.name().to_string();
        match s.last {
            Some(l) if s.unsure => self.sheet_bar(ctx, store, l.merge, format!("{} {NOT_KNOWN}", l.words), name),
            Some(l) => self.sheet_bar(ctx, store, l.merge, l.words, name),
            None if s.unsure => self.sheet_bar(ctx, store, None, NOT_KNOWN.into(), name),
            None if s.changed => self.people_changed(ctx, store, None),
            None => {}
        }
    }

    fn sheet_bar(&mut self, ctx: &egui::Context, store: &Backend, merge: Option<i64>, words: String, name: String) {
        if words.is_empty() {
            self.people_changed(ctx, store, None);
        } else {
            self.merged(ctx, store, &json!({ "merge": merge }), words, name);
        }
    }

    /// People was left or opened again: the window doesn't come along.
    pub(in crate::home::photos) fn sheet_drop(&mut self) {
        self.alb.ppl.sheets.sheet = None;
    }

    pub(super) fn sheet_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        // Out of `self` while it draws (drawing a face needs all of `self`); answers arrive between frames.
        let Some(mut s) = self.alb.ppl.sheets.sheet.take() else { return };
        let screen = ctx.content_rect();
        let width = WIDTH.min(screen.width() - 4.0 * house::L);
        let height = (screen.height() - AROUND).max(FACE + GAP);
        let (mut close, mut act) = (false, None);
        house::dialog(ctx, "people_same_sheet", width, &s.ask.title(), Some(&mut close), |ui| {
            if let Some(e) = s.error.clone()
                && house::status_line(ui, house::Status::Error, &e)
            {
                s.error = None;
            }
            if s.faces.is_none() {
                house::status_line(ui, house::Status::Loading, "Getting the faces…");
            } else if let Some(f) = s.photo.clone() {
                act = self.sheet_photo(ui, ctx, store, &s, &f, height + KNOWN);
            } else {
                act = self.sheet_faces(ui, ctx, store, &mut s, height);
            }
        });
        // One Escape does one thing: from the photo back to the faces, from the faces out.
        if starbase_design::typing::consume_escape(ctx) {
            act = Some(if s.photo.is_some() { Do::Faces } else { Do::Close });
        } else if close {
            act = Some(Do::Close);
        }
        let (opening, busy) = (s.opening, s.busy);
        match act {
            Some(Do::Toggle(f)) => s.toggle(f),
            Some(Do::Photo(f)) => s.photo = Some(f),
            Some(Do::Faces) => s.photo = None,
            Some(Do::Save) if !busy => {
                let (shown, ticked) = s.to_send();
                s.error = None;
                if shown.is_empty() {
                    // Not one picture could be had: nothing to answer, on to the next.
                    self.alb.ppl.sheets.sheet = Some(s);
                    self.sheet_next(ctx, store);
                    return;
                }
                s.busy = true;
                let (url, body) = s.ask.save(&shown, &ticked);
                s.sent = (shown, ticked);
                let (ask, name) = (s.ask.clone(), s.ask.name().to_string());
                self.sheet_call(ctx, store, &url, &body, move |r| {
                    let r = r.map(|mut v| {
                        v["words"] = json!(ask.saved(&v));
                        v
                    });
                    Got::SheetSaved(opening, name, r)
                });
            }
            Some(Do::Undo) if !busy => {
                if let Some(m) = s.last.as_ref().and_then(|l| l.merge) {
                    s.busy = true;
                    s.error = None;
                    self.sheet_call(ctx, store, &format!("api/photos/people/merges/{m}/undo"), &json!({}), move |r| Got::SheetUndone(opening, r));
                }
            }
            Some(Do::Close) => {
                self.alb.ppl.sheets.sheet = Some(s);
                self.sheet_close(ctx, store);
                return;
            }
            _ => {}
        }
        self.alb.ppl.sheets.sheet = Some(s);
    }

    /// The known faces, the batch, and the footer.
    fn sheet_faces(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, s: &mut Sheet, height: f32) -> Option<Do> {
        let mut act = None;
        self.sheet_known(ui, ctx, store, s);
        let batch = s.batch().to_vec();
        let any = batch.iter().any(|f| !s.off.contains(&f.face));
        ui.horizontal(|ui| {
            let h = house::group_heading(ui, &s.ask.heading(), &s.place());
            house::target(ctx, "people:sheet-place", h.rect);
            let r = ui.add_enabled(!s.busy && !s.unsure, house::link(if any { "Untick all" } else { "Tick all" }));
            house::target(ctx, "people:sheet-all", r.rect);
            if r.clicked() {
                for f in &batch {
                    if any {
                        s.off.insert(f.face)
                    } else {
                        s.off.remove(&f.face)
                    };
                }
            }
        });
        house::note(ui, &s.ask.hint(any));
        ui.add_space(house::S);
        let now = ctx.input(|i| i.time);
        let dt = ((now - s.clock) as f32).clamp(0.0, FRAME);
        s.clock = now;
        s.quiet += dt;
        // Not seen yet: with a picture (how many of them out of sight), without one, without hope.
        let (mut unseen, mut away, mut waiting, mut lost, mut here) = (0, 0, 0, 0, 0);
        egui::ScrollArea::vertical().id_salt(("people-sheet", s.opening, s.visits)).max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            let width = (ui.available_width() - house::SCROLL_ROOM).max(FACE);
            let per = (((width + GAP) / (FACE + GAP)) as usize).max(1);
            let (_, all) = ui.allocate_space(vec2(width, batch.len().div_ceil(per) as f32 * (FACE + GAP)));
            for (i, f) in batch.iter().enumerate() {
                let at = all.min + vec2((i % per) as f32, (i / per) as f32) * (FACE + GAP);
                let rect = Rect::from_min_size(at, vec2(FACE, FACE));
                // Every picture of the batch is fetched now, also the ones further down.
                let p = ui.painter_at(rect);
                let drawn = self.face_drawn(ctx, store, &p, (&f.id, &f.v, f.bx), Some(f.face), rect.center(), FACE / 2.0);
                let visible = rect.intersect(ui.clip_rect());
                if !drawn {
                    p.circle_filled(rect.center(), FACE / 2.0, theme::hover());
                }
                let key = (own_picture(f), SMALL);
                let own = self.tex.has(&key);
                here += usize::from(own);
                if !s.seen.contains(&f.face) {
                    let in_view = visible.is_positive() && visible.height() >= FACE * 0.6;
                    if own && in_view {
                        let t = s.looked.entry(f.face).or_default();
                        *t += dt;
                        if *t >= LOOK {
                            s.seen.insert(f.face);
                        }
                    }
                    if own && !s.seen.contains(&f.face) {
                        unseen += 1;
                        away += usize::from(!in_view);
                        if !in_view && std::mem::take(&mut s.jump) {
                            ui.scroll_to_rect(rect.expand(GAP), Some(egui::Align::Min));
                        }
                    } else if !own && (self.failed.contains(&key) || s.quiet >= PATIENCE) {
                        lost += 1;
                    } else if !own {
                        waiting += 1;
                    }
                    if !own {
                        // No picture of its own: it isn't sent, so it has no tick and takes no click.
                        p.circle_filled(rect.center(), FACE / 2.0, theme::look().card.gamma_multiply(0.7));
                        continue;
                    }
                }
                match self.sheet_tile(ui, ctx, &p, s, i, f, rect) {
                    // At once: "Add" may be pressed in this same frame.
                    Some(Do::Toggle(f)) => s.toggle(f),
                    Some(d) => act = Some(d),
                    None => {}
                }
            }
        });
        if here > s.here {
            (s.here, s.quiet) = (here, 0.0);
        }
        if unseen + waiting > 0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f32(FRAME));
        }
        ui.add_space(house::S);
        // Always there, so that the buttons under it keep their place.
        ui.horizontal(|ui| {
            ui.set_min_height(LINE);
            if let Some(l) = &s.last {
                house::note(ui, &l.words);
                if l.merge.is_some() {
                    let r = ui.add_enabled(!s.busy, house::link("Undo"));
                    house::target(ctx, "people:sheet-undo", r.rect);
                    if r.clicked() {
                        act = Some(Do::Undo);
                    }
                }
            }
            if away > 0 && !s.busy {
                let r = ui.add(house::link("Show the faces you haven't seen"));
                house::target(ctx, "people:sheet-unseen", r.rect);
                if r.clicked() {
                    s.jump = true;
                    ctx.request_repaint();
                }
            }
        });
        let (shown, ticked) = s.to_send();
        let (shown, ticked) = (shown.len(), ticked.len());
        let ready = s.unsure || shown + lost >= batch.len();
        let note = if s.busy {
            "Saving…".to_string()
        } else if s.unsure {
            STILL.to_string()
        } else if unseen > 0 {
            format!("{} not seen yet", starbase_design::ui::plural(unseen as u64, "face", "faces"))
        } else if !ready {
            format!("Waiting for {}", starbase_design::ui::plural(waiting as u64, "picture", "pictures"))
        } else if lost > 0 {
            format!("{} can't be shown and will be asked again", starbase_design::ui::plural(lost as u64, "face", "faces"))
        } else {
            String::new()
        };
        // Before every face was seen the button counts what will be added when they all are.
        let n = if ready { ticked } else { batch.iter().filter(|f| !s.off.contains(&f.face)).count() };
        let main = if ready && shown == 0 { "Go on".to_string() } else { s.ask.main(n) };
        let labels = [if s.changed { "Stop here" } else { "Cancel" }, main.as_str()];
        let (r, b) = starbase_design::ui::dialog_footer_note(ui, theme::look(), &note, &labels, ready && !s.busy);
        house::target(ctx, "people:sheet-note", r);
        house::target(ctx, "people:sheet-close", b[0].rect);
        house::target(ctx, "people:sheet-go", b[1].rect);
        if b[1].clicked() {
            act = Some(Do::Save);
        } else if b[0].clicked() {
            act = Some(Do::Close);
        }
        act
    }

    /// One face: its tick, and the small button that shows the whole photo.
    #[allow(clippy::too_many_arguments)]
    fn sheet_tile(&self, ui: &mut Ui, ctx: &egui::Context, p: &egui::Painter, s: &Sheet, i: usize, f: &FaceCard, rect: Rect) -> Option<Do> {
        let on = !s.off.contains(&f.face);
        let look = theme::look();
        let resp = ui.interact(rect, ui.scope_id().with(("sheet-face", f.face)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, !s.busy, on, format!("Face {}", s.start + i + 1)));
        let visible = rect.intersect(ui.clip_rect());
        if visible.is_positive() && visible.height() >= FACE / 2.0 {
            house::target(ctx, &format!("people:sheet-face:{i}"), visible);
        }
        if on {
            p.circle_stroke(rect.center(), FACE / 2.0 - 1.5, egui::Stroke::new(3.0, look.accent));
        } else {
            p.circle_filled(rect.center(), FACE / 2.0, look.card.gamma_multiply(0.7));
        }
        starbase_design::ui::tick_mark(p, look, rect.right_top() + vec2(-12.0, 12.0), 10.0, on);
        let zoom = Rect::from_center_size(rect.right_bottom() + vec2(-12.0, -12.0), vec2(24.0, 24.0));
        p.circle_filled(zoom.center(), 11.0, look.card);
        if let Some(img) = crate::icons::icon("zoom_in") {
            img.paint_at(ui, Rect::from_center_size(zoom.center(), vec2(16.0, 16.0)));
        }
        if visible.contains_rect(zoom) {
            house::target(ctx, &format!("people:sheet-photo:{i}"), zoom);
        }
        if resp.has_focus() {
            starbase_design::ui::focus_ring(p, look, rect.shrink(1.0), house::PANEL_RADIUS.into());
        }
        let resp = resp.on_hover_text("Click to tick or untick; the magnifier shows the whole photo");
        let mut act = None;
        house::context_menu(&resp, |ui| {
            if house::menu_row(ui, Some("open_in_new"), "Open picture", "", true) {
                act = Some(Do::Photo(f.clone()));
            }
        });
        if resp.clicked() {
            let photo = resp.interact_pointer_pos().is_some_and(|q| zoom.contains(q));
            act = Some(if photo { Do::Photo(f.clone()) } else { Do::Toggle(f.face) });
        }
        act
    }

    /// The person's own faces, to compare with.
    fn sheet_known(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, s: &Sheet) {
        if s.known.is_empty() {
            return;
        }
        house::note(ui, &s.ask.known_heading());
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), KNOWN), Sense::hover());
        house::target(ctx, "people:sheet-known", r);
        let p = ui.painter_at(r);
        let fit = ((r.width() + house::S) / (KNOWN + house::S)) as usize;
        for (i, f) in s.known.iter().take(fit).enumerate() {
            let c = r.left_center() + vec2(KNOWN / 2.0 + i as f32 * (KNOWN + house::S), 0.0);
            self.face_ui(ctx, store, &p, (&f.id, &f.v, f.bx), Some(f.face), c, KNOWN / 2.0);
        }
        ui.add_space(house::S);
    }

    /// The face large, and beside it the whole photo with a frame around it, in place of the grid.
    fn sheet_photo(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, s: &Sheet, f: &FaceCard, height: f32) -> Option<Do> {
        self.sheet_known(ui, ctx, store, s);
        let (mut r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        self.want_id(ctx, store, &f.id, Some(&f.v), LARGE);
        let frame = self.frame;
        if let Some(t) = self.tex.get(&(own_picture(f), SMALL), frame) {
            let side = BIG.min(r.height()).min(r.width() * 0.34);
            let t_size = t.size_vec2();
            let at = Rect::from_center_size(r.left_center() + vec2(side / 2.0, 0.0), t_size * (side / t_size.max_elem()));
            ui.painter_at(r).image(t.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
            house::target(ctx, "people:sheet-big", at);
            r.min.x += side + house::L;
        }
        house::target(ctx, "people:sheet-whole", r);
        let size = if self.tex.has(&(f.id.clone(), LARGE)) { LARGE } else { SMALL };
        let look = theme::look();
        let words = if let Some(t) = self.tex.get(&(f.id.clone(), size), frame) {
            let t_size = t.size_vec2();
            let fit = (r.width() / t_size.x).min(r.height() / t_size.y);
            let at = Rect::from_center_size(r.center(), t_size * fit);
            let p = ui.painter_at(r);
            p.image(t.id(), at, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
            let [x, y, w, h] = f.bx;
            let face = Rect::from_min_size(at.min + vec2(x * at.width(), y * at.height()), vec2(w * at.width(), h * at.height()));
            p.rect_stroke(face.expand(4.0), house::PANEL_RADIUS, egui::Stroke::new(3.0, look.accent), egui::StrokeKind::Outside);
            ""
        } else if self.failed.contains(&(f.id.clone(), LARGE)) {
            "This photo can't be shown."
        } else {
            "Getting the photo…"
        };
        // Always there, also empty: egui numbers the buttons after it, and a photo that came
        // between press and release ate the click on "Untick".
        ui.put(r, egui::Label::new(egui::RichText::new(words).size(house::NOTE).color(theme::text_dim())));
        let on = !s.off.contains(&f.face);
        let note = if s.unsure { STILL.to_string() } else { s.ask.tick_note(on) };
        let flip = if on { "Untick" } else { "Tick" };
        let (_, b) = starbase_design::ui::dialog_footer_note(ui, look, &note, &[flip, "Back to the faces"], true);
        house::target(ctx, "people:sheet-flip", b[0].rect);
        house::target(ctx, "people:sheet-back", b[1].rect);
        if b[1].clicked() {
            Some(Do::Faces)
        } else if b[0].clicked() {
            Some(Do::Toggle(f.face))
        } else {
            None
        }
    }
}
