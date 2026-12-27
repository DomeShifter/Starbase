//! People beside the photo grid: faces grouped by the server (crates/server/src/photos/faces.rs)
//! as round crops; name a person, merge two, take wrong faces out (select, or right-click "Not
//! X", always confirmed), open a person's pictures. "Same person?" questions first (borderline
//! matches the server didn't join on its own), then named people, unnamed groups below, and at
//! the bottom, folded under "Hidden people" (strangers and dolls): right-click a group or a face
//! for "Hide" / "Not a face"; each one can be shown again or given to a person there.

use std::collections::{BTreeSet, HashMap, HashSet};

use egui::{Color32, Pos2, Rect, RichText, Sense, TextureId, Ui, pos2, vec2};
use serde_json::{Value as Json, json};

use super::albums::{Card, Tab};
use super::{Got, PhotoMode, SMALL};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;

/// One face in an opened person.
#[derive(Clone, Debug)]
pub(in crate::home) struct FaceCard {
    pub face: i64,
    pub id: String,
    pub v: String,
    pub bx: [f32; 4],
    /// The group it is (or, ignored / not a face, was) in.
    pub grp: Option<i64>,
    /// How sure the computer is it is this person (0..100); None where the answer has none.
    pub sure: Option<u8>,
    /// Card 654: the faces and files this one stands for, itself first; empty when that is one file.
    pub copies: Vec<copies::FaceCopy>,
}

/// "Same person?": face `a` (alone or in a group) looks somewhat like person `person` (face `b`).
#[derive(Clone, Debug)]
pub(in crate::home) struct Question {
    pub face: i64,
    pub person: String,
    pub name: String,
    /// How many pictures the asked-about group is in ("14 pictures").
    pub count: u64,
    pub a: FaceCard,
    pub b: FaceCard,
    /// Up to two more faces of the asked-about group (the card shows up to three).
    pub more: Vec<FaceCard>,
    /// How many faces the question is about. Only a card that shows them all has a Yes (card 650).
    pub faces: usize,
    /// The faces this card showed before a list re-read changed `a` / `b` (card 208: while face
    /// finding runs, the group's first face changes): drawn until the new face's picture is here,
    /// so a loaded face never turns into an empty circle.
    pub was: [Option<FaceCard>; 2],
}

impl Question {
    /// The card's identity across list re-reads: the person and the group (or loose face) asked
    /// about, as the server's list() keys its questions.
    fn card(&self) -> (String, i64) {
        (self.person.clone(), self.a.grp.unwrap_or(-self.face))
    }

    /// The faces the card shows.
    fn on_card(&self) -> Vec<i64> {
        std::iter::once(&self.a).chain(&self.more).map(|f| f.face).collect()
    }

    fn shows_all(&self) -> bool {
        self.faces == 1 + self.more.len()
    }
}

fn face_card(f: &Json) -> Option<FaceCard> {
    let b = f["box"].as_array()?;
    let n = |i: usize| b.get(i).and_then(Json::as_f64).unwrap_or(0.0) as f32;
    Some(FaceCard {
        face: f["face"].as_i64()?,
        id: f["id"].as_str()?.to_string(),
        v: f["v"].as_str()?.to_string(),
        bx: [n(0), n(1), n(2), n(3)],
        grp: f["grp"].as_i64(),
        sure: f["sure"].as_u64().map(|n| n.min(100) as u8),
        copies: copies::copies_of(f),
    })
}

#[path = "people_copies.rs"]
mod copies;
#[path = "people_face_menu.rs"]
mod face_menu;
#[path = "people_faces.rs"]
mod faces;
#[path = "people_fix.rs"]
pub(super) mod fix;
#[path = "people_instant.rs"]
mod instant;
#[path = "people_merge.rs"]
mod merge;
#[path = "people_naming.rs"]
mod naming;
#[path = "people_pictures.rs"]
mod pictures;
#[path = "people_same.rs"]
mod same;
#[cfg(test)]
#[path = "people_same_tests.rs"]
mod same_tests;
#[path = "people_select.rs"]
mod select;

#[derive(Default)]
pub(in crate::home) struct People {
    pub asked: bool,
    /// The people list has arrived at least once (its side-menu count shows only then).
    pub got: bool,
    pub named: Vec<Card>,
    pub groups: Vec<Card>,
    /// How many unnamed entries there are in all, and how many to ask for (the server sends 300
    /// at a time; "Show more" raises it, so none is hidden by the page size).
    pub groups_total: usize,
    pub groups_want: usize,
    /// The list's state: on, note, missing models, progress.
    pub state: Json,
    pub faces: Vec<FaceCard>,
    /// A person's page: its tab and the Faces tab's pages of faces (card 240, people_faces.rs).
    pub pages: faces::Pages,
    /// Card 607 (people_pictures.rs): what the open page's last answer showed, and when a read of
    /// it that is still out was sent (egui time).
    sum: u64,
    read_at: Option<f64>,
    pub(super) text: String,
    /// "This is also…": the picker, its confirm and the Undo bar (people_merge.rs).
    pub merge: merge::Merge,
    /// "Look at all 32": the window with every face of a question (card 650, people_same.rs).
    pub sheets: same::Sheets,
    /// Changes shown before the server answers (card 257, people_instant.rs).
    pub instant: instant::Instant,
    /// When the list was last asked for again while models download (seconds, egui time).
    poll: f64,
    /// Card 257: list reads still to make after a scan ended (the server may still add a group
    /// a few seconds after its progress says done), see [`People::poll_secs`].
    tail: u8,
    /// A fingerprint of the last read's lists, to see two reads in a row that match.
    seen: u64,
    /// The card whose name is being typed in place on the People list (its id), and whether
    /// the box still needs the keyboard.
    pub editing: Option<String>,
    focus: bool,
    /// The naming list's highlighted row (Enter takes it), whether it opened above the box, and
    /// the "… already exists" question (people_naming.rs).
    pick: usize,
    list_above: bool,
    exists: Option<naming::Exists>,
    /// "Same person?" questions from the list, and whether "See all" shows every one.
    pub questions: Vec<Question>,
    same_all: bool,
    /// How many questions there are in all, and how many to ask for (20 at first; See all asks
    /// for every one).
    pub questions_total: usize,
    pub questions_want: usize,
    /// Questions skipped (card 224): hidden until People is next opened, nothing saved.
    pub skipped: std::collections::HashSet<(String, i64)>,
    /// "Same person?" questions already answered here (Yes or No sent): gone from the list at
    /// once, and kept out of any list that arrives later (one asked before the answer landed
    /// still has them), until an Undo. A refused answer puts its question back.
    pub answered: std::collections::BTreeMap<i64, Question>,
    /// The tallest "Same person?" card last frame: every card is made this tall (one even row).
    same_h: f32,
    /// Test hook (card 208): per shown "Same person?" card last frame, the faces asked for, the
    /// faces held from before a list re-read, and whether each circle had a picture.
    same_seen: Vec<Json>,
    /// Per place in the row of "Same person?" cards: which card is there, and for how long.
    same_looks: Vec<CardLook>,
    /// The time and the number of the frame that last drew those cards.
    same_clock: (f64, u64),
    /// "See all" on Not named yet (more than two rows), and the folded Hidden people row.
    unnamed_all: bool,
    hidden_open: bool,
    /// The faces ticked on a person's page, and the ones the "Remove …?" question is about.
    pub selected: BTreeSet<i64>,
    /// The list's select mode (Select → tick cards → Merge into one / Hide).
    pub many: select::Many,
    pub(super) confirm: Option<Vec<i64>>,
    /// The tile whose copies are listed in a window (card 654).
    pub(super) copies: Option<FaceCard>,
    /// Card 240: Shift+click, "Not Sam…" with a name, Undo (people_fix.rs).
    pub fix: fix::Fix,
    /// "Not this person" (person page ⋮): clicking a face selects it, to take the selected ones
    /// out of the person.
    pub picking: bool,
    /// "Ignored" and "Not faces" at the bottom of the list (at most the server's 500 each).
    pub ignored: Vec<FaceCard>,
    pub notfaces: Vec<FaceCard>,
    /// The ignored or "not a face" tile (its faces) whose "Assign to" picker is open, and the
    /// tile opened to show its faces.
    assign: Option<Vec<i64>>,
    marked_open: Option<Vec<i64>>,
}

/// A "Same person?" card at its place in the row. An answered card goes at once and the next one
/// slides under the pointer: Yes and No sleep until a card has been there for [`same::LOOK`], so
/// the second click of a double click doesn't answer a question nobody read.
#[derive(Default)]
struct CardLook {
    card: (String, i64),
    faces: Vec<i64>,
    /// Seconds at this place, and seconds of it with every face's own picture.
    there: f32,
    seen: f32,
}

impl People {
    /// Seconds since the cards were last drawn; all of them start again when something else was
    /// on screen meanwhile (another tab, the window with all faces).
    fn cards_drawn(&mut self, ctx: &egui::Context, n: usize) -> f32 {
        let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
        let (was, last) = std::mem::replace(&mut self.same_clock, (now, frame));
        if frame > last + 1 || self.sheets.sheet.is_some() {
            self.same_looks.clear();
        }
        self.same_looks.resize_with(n, CardLook::default);
        ((now - was) as f32).clamp(0.0, same::FRAME)
    }

    /// One frame of card `q` at place `k`: whether Yes and No are awake, and whether one of them
    /// will wake by itself. `drawn`: every face has its own picture.
    fn card_awake(&mut self, k: usize, q: &Question, drawn: bool, dt: f32) -> (bool, bool, bool) {
        let l = &mut self.same_looks[k];
        if l.card != q.card() || l.faces != q.on_card() {
            *l = CardLook { card: q.card(), faces: q.on_card(), ..Default::default() };
        } else {
            l.there += dt;
            l.seen += if drawn { dt } else { 0.0 };
        }
        let (yes, no) = (drawn && l.seen >= same::LOOK, l.there >= same::LOOK);
        (yes, no, !no || (drawn && !yes))
    }

    pub fn take(&mut self, v: &Json) {
        self.got = true;
        let (was, now) = (scan_count(&self.state).is_some(), scan_count(v).is_some());
        let fp = fingerprint(v);
        self.tail = if now {
            0
        } else if was {
            TAIL_READS
        } else if fp == self.seen {
            0 // two reads in a row match: the server has settled
        } else {
            self.tail.saturating_sub(1)
        };
        self.seen = fp;
        let old = std::mem::take(&mut self.questions);
        self.named = super::albums::cards(v, "people");
        self.groups = super::albums::cards(v, "groups");
        self.questions_total = v["questions_total"].as_u64().map_or(0, |n| n as usize);
        self.groups_total = v["groups_total"].as_u64().map_or(self.groups.len(), |n| n as usize);
        self.questions = v["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|q| {
                Some(Question {
                    face: q["face"].as_i64()?,
                    person: q["person"].as_str()?.to_string(),
                    name: q["name"].as_str().unwrap_or("").to_string(),
                    count: q["count"].as_u64().unwrap_or(1),
                    a: face_card(&q["a"])?,
                    b: face_card(&q["b"])?,
                    more: q["more"].as_array().into_iter().flatten().filter_map(face_card).collect(),
                    faces: q["faces"].as_u64().unwrap_or(0) as usize,
                    was: [None, None],
                })
            })
            .filter(|q: &Question| !self.answered.contains_key(&q.face))
            .collect();
        self.hold_shown_faces(old);
        let marks = |k: &str| v[k].as_array().into_iter().flatten().filter_map(face_card).collect::<Vec<_>>();
        self.ignored = marks("ignored");
        self.notfaces = marks("notfaces");
        // A tile changed (undone, assigned, grouped again): its picker and its open faces close.
        let tiles: Vec<Vec<i64>> =
            mark_groups(&self.ignored).into_iter().chain(mark_groups(&self.notfaces)).map(|g| g.iter().map(|f| f.face).collect()).collect();
        if self.assign.as_ref().is_some_and(|a| !tiles.contains(a)) {
            self.assign = None;
        }
        if self.marked_open.as_ref().is_some_and(|a| !tiles.contains(a)) {
            self.marked_open = None;
        }
        self.state = v.clone();
    }

    pub fn take_faces(&mut self, v: &Json) {
        self.faces = v["faces"].as_array().into_iter().flatten().filter_map(face_card).collect();
        let have: HashSet<i64> = self.faces.iter().map(|f| f.face).collect();
        self.selected.retain(|f| have.contains(f));
        self.pages.take_person(v);
        self.sum = pictures::person_sum(v);
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let c = |v: &Vec<Card>| {
            v.iter()
                .map(|c| json!({"id": c.id, "name": c.name, "count": c.count, "face": c.face, "cover": c.cover.as_ref().map(|x| &x.0)}))
                .collect::<Vec<_>>()
        };
        json!({"fix": json!({"anchor": self.fix.anchor, "last": self.fix.last, "note": self.fix.note.as_ref().map(|n| &n.0), "dialog_photos": self.fix.photos, "name": self.fix.name}), "named": c(&self.named), "groups": c(&self.groups), "groups_total": self.groups_total, "groups_want": self.groups_want, "on": self.state["on"], "restoring": self.state["restoring"], "faces": self.faces.len(), "can_download": self.state["can_download"], "download": self.state["download"], "missing": self.state["missing"].as_array().map_or(0, Vec::len), "progress": self.state["progress"], "editing": self.editing, "merging": self.merge.from.is_some(), "merge": self.merge.test_state(), "instant": self.instant.test_state(), "naming": naming::test_state(&self.named, &self.text, self.editing.as_deref(), self.pick, self.list_above, self.exists.as_ref()), "questions": self.asking().len(), "sheet": self.sheets.test_state(), "answered": self.answered.keys().collect::<Vec<_>>(), "same_all": self.same_all, "same": self.same_seen, "unnamed_all": self.unnamed_all, "hidden_open": self.hidden_open, "meta": meta_line(self.named.len(), self.groups_total), "hidden_tiles": mark_groups(&self.ignored).len() + mark_groups(&self.notfaces).len(), "selected": self.selected.iter().collect::<Vec<_>>(), "confirm": self.confirm.as_ref().map(Vec::len), "copies": self.copies.as_ref().map(FaceCard::files), "ignored": self.ignored.iter().map(|f| f.face).collect::<Vec<_>>(), "notfaces": self.notfaces.iter().map(|f| f.face).collect::<Vec<_>>(), "ignored_count": self.state["ignored_count"], "notfaces_count": self.state["notfaces_count"], "assigning": self.assign, "marked_open": self.marked_open, "ignored_tiles": mark_groups(&self.ignored).iter().map(Vec::len).collect::<Vec<_>>(), "notface_tiles": mark_groups(&self.notfaces).iter().map(Vec::len).collect::<Vec<_>>(), "picking": self.picking, "many": self.many.test_state(), "off_page": off_page(&self.state), "view": self.view().word(), "scan": scan_words(&self.state), "page": self.pages.test_state()})
    }

    /// Which page People shows: loading, off, empty or the list (card 182 frames 7.3-7.5).
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
    fn view(&self) -> PeopleView {
        let any = !self.named.is_empty() || !self.groups.is_empty() || !self.ignored.is_empty() || !self.notfaces.is_empty();
        people_view(&self.state, any)
    }

    /// Card 257: how often an open People page asks for the list again, so it keeps up with the
    /// server without a reload: the off page (someone may turn recognition on elsewhere) and the
    /// empty page now and then, every page while a scan runs and for a few reads after it ends.
    fn poll_secs(&self, view: PeopleView) -> Option<f64> {
        match view {
            PeopleView::Off | PeopleView::Empty => Some(QUIET_POLL),
            _ if self.state.is_null() => None,
            _ if scan_count(&self.state).is_some() || self.tail > 0 => Some(2.0),
            _ => None,
        }
    }

    /// A "Same person?" answer goes out: its box goes at once (and stays gone).
    pub fn answer_sent(&mut self, q: &Question) {
        self.questions.retain(|o| o.face != q.face);
        self.answered.insert(q.face, q.clone());
    }

    /// The server refused an answer (not "already answered"): the question comes back, first.
    pub fn answer_refused(&mut self, face: i64) {
        if let Some(q) = self.answered.remove(&face)
            && !self.questions.iter().any(|o| o.face == face)
        {
            self.questions.insert(0, q);
        }
    }

    /// The questions not skipped.
    /// Card 208: a card that stays across a list re-read keeps showing the face it showed (`was`)
    /// when the list now names another face, until that one has loaded.
    fn hold_shown_faces(&mut self, old: Vec<Question>) {
        let shown: HashMap<(String, i64), [FaceCard; 2]> = old
            .into_iter()
            .map(|q| {
                let [wa, wb] = q.was.clone();
                (q.card(), [wa.unwrap_or_else(|| q.a.clone()), wb.unwrap_or_else(|| q.b.clone())])
            })
            .collect();
        for q in &mut self.questions {
            let Some([a, b]) = shown.get(&q.card()) else { continue };
            q.was = [(a.face != q.a.face).then(|| a.clone()), (b.face != q.b.face).then(|| b.clone())];
        }
    }

    /// The card's face `which` (0 the group asked about, 1 the person) has shown its new picture.
    fn face_shown(&mut self, card: &(String, i64), which: usize) {
        if let Some(q) = self.questions.iter_mut().find(|q| &q.card() == card) {
            q.was[which] = None;
        }
    }

    fn asking(&self) -> Vec<Question> {
        self.questions.iter().filter(|q| !self.skipped.contains(&q.card())).cloned().collect()
    }
}

/// What a "Same person?" answer's reply means. 200 is done; so is 404 ("That question was
/// already answered": a second click, or another tab got there first), with no message.
/// Anything else is refused: the question comes back with the server's words.
#[derive(Debug, PartialEq)]
pub(in crate::home) enum SameReply {
    Done,
    AlreadyDone,
    Refused,
}

pub(in crate::home) fn same_reply(status: u16) -> SameReply {
    match status {
        200 => SameReply::Done,
        404 => SameReply::AlreadyDone,
        _ => SameReply::Refused,
    }
}

/// The part of a thumbnail `[tw, th]` around face box `bx`, square, with some room around it.
pub(in crate::home) fn face_uv(bx: [f32; 4], tw: f32, th: f32) -> Rect {
    let (cx, cy) = (bx[0] + bx[2] / 2.0, bx[1] + bx[3] / 2.0);
    let side = (bx[2] * tw).max(bx[3] * th) * 1.5;
    let (hu, hv) = (side / 2.0 / tw.max(1.0), side / 2.0 / th.max(1.0));
    Rect::from_min_max(pos2(cx - hu, cy - hv), pos2(cx + hu, cy + hv))
}

/// A round crop of texture `tex` (part `uv`) in a circle.
fn round(p: &egui::Painter, tex: TextureId, c: Pos2, r: f32, uv: Rect) {
    let mut m = egui::Mesh::with_texture(tex);
    let cu = uv.center();
    m.vertices.push(egui::epaint::Vertex { pos: c, uv: cu, color: Color32::WHITE });
    const N: u32 = 48;
    for i in 0..=N {
        let (s, co) = (i as f32 / N as f32 * std::f32::consts::TAU).sin_cos();
        m.vertices.push(egui::epaint::Vertex {
            pos: c + vec2(co, s) * r,
            uv: pos2(cu.x + co * uv.width() / 2.0, cu.y + s * uv.height() / 2.0),
            color: Color32::WHITE,
        });
    }
    for i in 1..=N {
        m.add_triangle(0, i, i + 1);
    }
    p.add(m);
}

impl PhotoMode {
    pub(super) fn people_boot(&mut self, ctx: &egui::Context, store: &Backend) {
        if !self.alb.ppl.asked {
            self.alb.ppl.asked = true;
            let want = self.alb.ppl.groups_want;
            let qwant = self.alb.ppl.questions_want;
            let mut args = Vec::new();
            if want > 300 {
                args.push(format!("groups={want}"));
            }
            if qwant > QUESTIONS {
                args.push(format!("questions={qwant}"));
            }
            let url = if args.is_empty() { "api/photos/people".to_string() } else { format!("api/photos/people?{}", args.join("&")) };
            let sent = self.alb.ppl.instant.era();
            super::albums::get(ctx, store, &self.library_inbox, &url, move |v| Got::PeopleRead(sent, Box::new(Got::Cards(Tab::People, v))));
        }
    }

    /// After a change: the list and the opened one again (`id`: what the opened one is now).
    pub(super) fn people_changed(&mut self, ctx: &egui::Context, store: &Backend, id: Option<String>) {
        self.alb.ppl.asked = false;
        self.people_boot(ctx, store);
        if let (Some(id), Some(c)) = (id, self.alb.open.as_mut()) {
            // The page is another person now (a merge): nothing stays ticked from the old one.
            let moved = c.id != id;
            c.id = id.clone();
            if moved {
                self.drop_choices();
            }
            let sent = self.alb.ppl.instant.era();
            super::albums::get(ctx, store, &self.library_inbox, &format!("api/photos/people/{id}?copies=1"), move |v| {
                Got::PeopleRead(sent, Box::new(Got::Opened(Tab::People, id, v)))
            });
        }
    }

    /// Called before a change is shown at once: keeps the screen as it was, to undo a refusal.
    pub(super) fn instant_begin(&mut self) {
        let open = self.alb.open.clone();
        let ppl = &mut self.alb.ppl;
        ppl.instant.begin(|| instant::Snap { named: ppl.named.clone(), groups: ppl.groups.clone(), open });
    }

    /// A shown-at-once call answered: the last one reads the server's state (after putting the
    /// screen back, with a message, if one was refused).
    pub(super) fn people_settled(
        &mut self,
        ctx: &egui::Context,
        store: &Backend,
        err: Option<String>,
        id: Option<String>,
        retry: Option<(String, Json, &'static str)>,
    ) {
        let Some((instant::Settled::Done(msg), snap)) = self.alb.ppl.instant.answer(err) else { return };
        let mut id = id;
        if let Some(s) = snap {
            self.alb.ppl.named = s.named;
            self.alb.ppl.groups = s.groups;
            // Another page may be open by now: what was picked on it doesn't go along.
            match (self.alb.open.as_ref().map(|c| c.id.clone()), s.open) {
                (Some(_), None) => self.person_close(),
                (Some(was), Some(o)) => {
                    let moved = was != o.id;
                    self.alb.open = Some(o);
                    if moved {
                        self.drop_choices();
                    }
                }
                (None, _) => {}
            }
            id = self.alb.open.as_ref().map(|c| c.id.clone());
        }
        if msg.is_some() {
            self.error = msg;
            self.people_retry = retry;
        }
        self.people_changed(ctx, store, id);
    }

    fn people_post(&mut self, ctx: &egui::Context, store: &Backend, url: &str, body: Json) {
        self.people_send(ctx, store, url, body, None);
    }

    /// `what` (e.g. "save that name"): the change is shown at once; a refusal puts it back.
    pub(super) fn people_send(&mut self, ctx: &egui::Context, store: &Backend, url: &str, body: Json, what: Option<&'static str>) {
        if let (Some(w), Some(send)) = (what, body["send"].as_str()) {
            // Retry of a fix (people_fix.rs): it is still that press, with its Undo.
            let press = self.alb.ppl.fix.press.as_ref().filter(|p| p.sends.iter().any(|s| s == send)).map_or(0, |p| p.no);
            return self.fix_post(ctx, store, url, body, w, press);
        }
        if what.is_some() {
            self.instant_begin();
        }
        let (inbox, ctx2, url2, body2) = (self.library_inbox.clone(), ctx.clone(), url.to_string(), body.clone());
        store.call(
            ctx,
            Method::Post,
            url,
            Some(body.to_string().into_bytes()),
            Box::new(move |a| {
                let g = match a {
                    Ok((200, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        let id = v["id"].as_str().map(str::to_string);
                        match v["theirs"].as_u64() {
                            None | Some(0) => Got::PersonIs(id),
                            Some(n) => Got::OthersLeft(id, n as usize),
                        }
                    }
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        Self::refused(
                            what,
                            v["error"].as_str().map_or(format!("The server said {s}."), str::to_string),
                            (s >= 500).then_some((url2.as_str(), &body2)),
                        )
                    }
                    Err(e) => Self::refused(what, e, Some((url2.as_str(), &body2))),
                };
                PhotoMode::push(&inbox, &ctx2, g);
            }),
        );
    }

    /// A refused call: an undo-and-say for a change shown at once, else the plain error.
    /// `temp`: the reason is temporary (network or server error), so a Retry is offered.
    pub(super) fn refused(what: Option<&'static str>, why: String, temp: Option<(&str, &Json)>) -> Got {
        match what {
            Some(w) => Got::PeopleFailed(instant::failed_words(w, &why), temp.map(|(u, b)| (u.to_string(), b.clone(), w))),
            None => Got::Error(why),
        }
    }

    /// A round face from picture `id` (content tag `v`), box `bx`, centred at `c`. With the face's
    /// id, the server's sharp face picture (cut from the big thumbnail); while it loads, the small
    /// thumbnail when it is already here; without (or when that fails), cut from the small one.
    #[allow(clippy::too_many_arguments)]
    fn face_ui(
        &mut self,
        ctx: &egui::Context,
        store: &Backend,
        p: &egui::Painter,
        (id, v, bx): (&str, &str, [f32; 4]),
        face: Option<i64>,
        c: Pos2,
        r: f32,
    ) {
        // No backing circle under the picture: its anti-aliased edge showed as a light ring
        // around every face (the picture's own edge isn't feathered). A placeholder only while
        // nothing is drawn, in the theme's colour.
        if !self.face_drawn(ctx, store, p, (id, v, bx), face, c, r) {
            p.circle_filled(c, r, theme::hover());
        }
    }

    /// Draws the face; false when there is nothing to draw yet.
    #[allow(clippy::too_many_arguments)]
    fn face_drawn(
        &mut self,
        ctx: &egui::Context,
        store: &Backend,
        p: &egui::Painter,
        (id, v, bx): (&str, &str, [f32; 4]),
        face: Option<i64>,
        c: Pos2,
        r: f32,
    ) -> bool {
        let frame = self.frame;
        if let Some(f) = face {
            let key = format!("face/{f}/{id}");
            self.want_id(ctx, store, &key, Some(v), SMALL);
            if let Some(t) = self.tex.get(&(key.clone(), SMALL), frame) {
                round(p, t.id(), c, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
                return true;
            }
            // The server said "not yet" for the face picture (it retries): ask for the small
            // thumbnail meanwhile, so the circle is never left empty while it waits.
            let waiting = self.retry_at.contains_key(&(key.clone(), SMALL));
            if !self.failed.contains(&(key, SMALL)) && !waiting {
                if let Some(t) = self.tex.get(&(id.to_string(), SMALL), frame) {
                    let [w, h] = t.size();
                    round(p, t.id(), c, r, face_uv(bx, w as f32, h as f32));
                    return true;
                }
                return false;
            }
        }
        self.want_id(ctx, store, id, Some(v), SMALL);
        if let Some(t) = self.tex.get(&(id.to_string(), SMALL), frame) {
            let [w, h] = t.size();
            round(p, t.id(), c, r, face_uv(bx, w as f32, h as f32));
            return true;
        }
        false
    }

    /// One card on the People page (at least 144 × 184, `cw` wide): a 120 px round face, padding [`house::M`], the
    /// name (typed in place) and the picture count [`house::XS`] apart under it.
    fn person_card(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, c: &Card, n: usize, cw: f32) -> bool {
        // Card 231: the card widens to fill the row; the face keeps its size, the name and count
        // lines take the extra width.
        let line_w = cw - 2.0 * house::M;
        let (rect, resp) = ui.allocate_exact_size(vec2(cw, CARD_H), Sense::click());
        house::target(ctx, &format!("person:{n}"), rect);
        let p = ui.painter_at(rect);
        let choosing = self.alb.ppl.many.on;
        let ticked = choosing && self.alb.ppl.many.ids.contains(&c.id);
        if resp.hovered() && !ticked {
            p.rect_filled(rect, house::PANEL_RADIUS, theme::menu_hover());
        }
        if ticked {
            p.rect_filled(rect, house::PANEL_RADIUS, theme::look().selected);
        }
        let centre = rect.min + vec2(cw / 2.0, house::M + CARD_FACE / 2.0);
        if let (Some((id, v)), Some(bx)) = (&c.cover, c.bx) {
            self.face_ui(ctx, store, &p, (id, v, bx), c.face, centre, CARD_FACE / 2.0);
        }
        if choosing {
            // Frame 6.1: a tick on every card, the name only shown (no naming, no menu); a click
            // ticks.
            self.many_mark(&p, rect, ticked);
            house::target(ctx, &format!("people:tick:{n}"), rect);
            let top = house::M + CARD_FACE + house::XS;
            one_line(&p, rect.min + vec2(cw / 2.0, top + 2.0), &c.name, line_w, house::BODY, theme::text());
            let count = rect.min + vec2(cw / 2.0, COUNT_Y);
            one_line(&p, count, &pictures(c.count), line_w, house::NOTE, theme::text_dim());
            if resp.clicked() {
                self.alb.ppl.many.toggle(&c.id);
            }
            return false;
        }
        if resp.hovered() {
            p.circle_stroke(centre, CARD_FACE / 2.0 + 1.0, egui::Stroke::new(3.0, theme::SHARE));
        }
        let top = house::M + CARD_FACE + house::XS;
        self.card_name(ui, ctx, store, c, n, Rect::from_min_size(rect.min + vec2(house::M, top), vec2(line_w, NAME_H)));
        let count = Rect::from_min_size(rect.min + vec2(house::M, COUNT_Y), vec2(line_w, 14.0));
        house::target(ctx, &format!("person:{n}:count"), count);
        one_line(&p, count.center_top(), &pictures(c.count), line_w, house::NOTE, theme::text_dim());
        let (mut mark, mut also) = (None, false);
        crate::house::context_menu(&resp, |ui| {
            house::menu(ui, 220.0);
            also = menu_row_at(ui, ctx, "call_merge", ALSO, "people:ctx-merge");
            mark = mark_rows(ui, ctx);
            house::target(ctx, "people:card-menu", ui.min_rect());
        });
        if let Some(act) = mark {
            self.people_post(ctx, store, &format!("api/photos/people/{}/{act}", c.id), json!({}));
        }
        if also {
            self.merge_open(ctx, store, c);
        }
        resp.clicked()
    }

    /// Start typing a name for `c` in place.
    fn start_naming(&mut self, c: &Card) {
        self.alb.ppl.editing = Some(c.id.clone());
        self.alb.ppl.text = c.name.clone();
        self.alb.ppl.focus = true;
        self.alb.ppl.pick = 0;
    }

    /// A card's name on the People list: click it (or "Add a name") to type it in place.
    fn card_name(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, c: &Card, n: usize, r: Rect) {
        let target = format!("people:name:{n}");
        if self.alb.ppl.editing.as_deref() == Some(c.id.as_str()) {
            self.name_box(ui, ctx, store, c, Some(r), &[&target]);
            return;
        }
        let resp = ui.interact(r, ui.scope_id().with(("people-name", &c.id)), Sense::click()).on_hover_cursor(egui::CursorIcon::Text);
        house::target(ctx, &target, r);
        let col = if c.name.is_empty() || resp.hovered() { theme::text_dim() } else { theme::text() };
        one_line(&ui.painter_at(r), r.center_top() + vec2(0.0, 2.0), shown_name(&c.name), r.width(), house::BODY, col);
        if resp.clicked() {
            self.start_naming(c);
        }
    }

    /// Ask the list again every `secs` seconds while faces are being looked for (or models fetched).
    fn people_poll(&mut self, ui: &Ui, secs: f64) {
        let now = ui.input(|i| i.time);
        if now - self.alb.ppl.poll > secs {
            self.alb.ppl.poll = now;
            self.alb.ppl.asked = false;
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(secs));
    }

    /// "Finding faces · 4 of 10 pictures" over a thin progress line (frame 7.5); true while the
    /// scan is running. After a face finder update, older photos are looked at once more:
    /// "Checking older photos again · 4 of 10 pictures". Targets `people:scan` and `people:progress`.
    fn scan_bar(&mut self, ui: &mut Ui, st: &Json, wide: bool) -> bool {
        scan_line(ui, st, wide)
    }

    /// Turn face recognition on (fetching the models first when they are missing).
    #[cfg(not(target_arch = "wasm32"))]
    fn turn_on(&mut self, ctx: &egui::Context, store: &Backend, st: &Json) {
        self.people_post(ctx, store, "api/photos/faces", json!({"on": true}));
        if needs_models(st) {
            self.people_post(ctx, store, "api/photos/faces/models", json!({}));
        }
    }

    /// The page title row: only the page title (Guide rule 6, "Settings live in Settings": face
    /// recognition on/off, the model download and "Scan for new photos now" are in Settings →
    /// Photos). Targets `people:title` and `photos:page-title`.
    fn people_header(&mut self, ui: &mut Ui) {
        house::page_title_row(ui, "people", "People", |_| {});
    }

    /// Work in progress and problems under the title: the model download, missing model files,
    /// the scan bar. Asks the list again while something runs.
    fn people_working(&mut self, ui: &mut Ui, ctx: &egui::Context, st: &Json) {
        let on = st["on"].as_bool() == Some(true);
        self.download_ui(ui, ctx, st);
        if !on {
            return;
        }
        let missing = st["missing"].as_array().filter(|m| !m.is_empty());
        if let Some(m) = missing {
            if st["can_download"].as_bool() == Some(true) {
                if st["download"]["busy"].as_bool() != Some(true) {
                    let files: Vec<String> =
                        m.iter().map(|f| format!("{} ({})", f["what"].as_str().unwrap_or(""), f["licence"].as_str().unwrap_or(""))).collect();
                    let t = format!("Face recognition needs model files: {}. Download them in Settings, under Photos.", files.join(", "));
                    ui.label(RichText::new(t).size(house::NOTE).color(theme::text_dim()));
                }
            } else {
                let files: Vec<String> = m
                    .iter()
                    .map(|f| {
                        format!("{} ({}, {})", f["file"].as_str().unwrap_or(""), f["what"].as_str().unwrap_or(""), f["url"].as_str().unwrap_or(""))
                    })
                    .collect();
                let t =
                    format!("Model files are missing. Put them in {}: {}.", st["models"].as_str().unwrap_or("the models folder"), files.join("; "));
                ui.add(starbase_design::ui::copyable(RichText::new(t).size(house::NOTE).color(house::ERROR)));
            }
        }
        let scanning = self.scan_bar(ui, st, true);
        if scanning || missing.is_some() {
            self.people_poll(ui, 2.0);
        }
    }

    /// [`Self::people_working`] for the off, empty and loading pages: the download and model
    /// notes only (the loading page draws the scan line itself), and the list asked again while
    /// a scan runs.
    fn people_working_quiet(&mut self, ui: &mut Ui, ctx: &egui::Context, st: &Json, view: PeopleView) {
        if view == PeopleView::Off {
            self.download_ui(ui, ctx, st);
            return;
        }
        let mut quiet = st.clone();
        quiet["progress"] = Json::Null;
        self.people_working(ui, ctx, &quiet);
        if scan_count(st).is_some() {
            self.people_poll(ui, 2.0);
        }
    }

    /// Open a person's page (from the list or the strip).
    pub(in crate::home) fn people_open(&mut self, ctx: &egui::Context, store: &Backend, c: Card) {
        self.drop_choices();
        self.pics.clear();
        self.viewer = None;
        self.alb.ppl.faces.clear();
        self.alb.ppl.merge = Default::default();
        self.alb.ppl.editing = None;
        self.loading = true;
        let key = c.id.clone();
        self.alb.open = Some(c);
        super::albums::get(ctx, store, &self.library_inbox, &format!("api/photos/people/{key}?copies=1"), move |v| Got::Opened(Tab::People, key, v));
    }

    /// The model download's progress and errors (the button itself is in the face recognition
    /// menu, or the off page's main button).
    fn download_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, st: &Json) {
        if st["can_download"].as_bool() != Some(true) {
            return;
        }
        let d = &st["download"];
        let mb = |b: u64| b as f64 / 1_048_576.0;
        if d["busy"].as_bool() == Some(true) {
            let (got, total) = (d["got"].as_u64().unwrap_or(0), d["total"].as_u64().unwrap_or(0).max(1));
            ui.horizontal_wrapped(|ui| {
                let r = ui.add(egui::ProgressBar::new(got as f32 / total as f32).desired_width(160.0));
                house::target(ctx, "people:download", r.rect);
                ui.label(
                    RichText::new(format!("Downloading {}: {:.0} of {:.0} MB", d["file"].as_str().unwrap_or("the models"), mb(got), mb(total)))
                        .size(house::NOTE)
                        .color(theme::text_dim()),
                );
            });
            // Ask again every second while it runs.
            let now = ui.input(|i| i.time);
            if now - self.alb.ppl.poll > 1.0 {
                self.alb.ppl.poll = now;
                self.alb.ppl.asked = false;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            return;
        }
        if let Some(e) = d["error"].as_str() {
            ui.add(starbase_design::ui::copyable(RichText::new(format!("The download failed: {e}")).size(house::NOTE).color(house::ERROR)));
        }
    }

    /// The people and groups, or the opened one.
    pub(super) fn people_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        #[cfg(target_arch = "wasm32")]
        if ctx.data_mut(|data| data.remove_temp::<bool>(egui::Id::unique(crate::account::FACES_SETTINGS_CHANGED))).unwrap_or(false) {
            self.people_changed(&ctx, store, None);
        }
        self.people_boot(&ctx, store);
        if let Some(e) = self.error.clone()
            && house::status_line(ui, house::Status::Error, &e)
        {
            self.error = None;
            self.people_retry = None;
        }
        if self.error.is_some()
            && self.people_retry.is_some()
            && {
                let r = ui.add(house::quiet_with(Some("refresh"), "Retry", false));
                house::target(ui.ctx(), "people:retry", r.rect);
                r.clicked()
            }
            && let Some((url, body, what)) = self.people_retry.take()
        {
            self.error = None;
            self.people_send(&ctx, store, &url, body, Some(what));
        }
        self.alb.share.ui(&ctx, store, &self.library_inbox);
        self.merge_ui(&ctx, store);
        self.exists_ui(&ctx, store);
        self.sheet_ui(&ctx, store);
        if let Some(c) = self.alb.open.clone() {
            self.person_ui(ui, &ctx, store, &c);
            return;
        }
        let st = self.alb.ppl.state.clone();
        self.people_header(ui);
        ui.add_space(house::S);
        let marked = !self.alb.ppl.ignored.is_empty() || !self.alb.ppl.notfaces.is_empty();
        let any = !self.alb.ppl.named.is_empty() || !self.alb.ppl.groups.is_empty() || marked;
        let view = people_view(&st, any);
        // Card 332 S6c: the newest reply says choices are still being put back.
        if view != PeopleView::Off && st["restoring"].as_bool() == Some(true) {
            super::dups::restoring_line(ui, &ctx, "people");
            ui.add_space(house::S);
        }
        if !st.is_null() {
            self.people_working_quiet(ui, &ctx, &st, view);
        }
        if let Some(secs) = self.alb.ppl.poll_secs(view) {
            self.people_poll(ui, secs);
        }
        if view != PeopleView::List {
            match states_ui(ui, view, &st, cfg!(target_arch = "wasm32")) {
                Some(StateClick::Settings) => {
                    #[cfg(target_arch = "wasm32")]
                    let _ = crate::account::request(&ctx, "faces-settings");
                }
                Some(StateClick::TurnOn) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    self.turn_on(&ctx, store, &st);
                }
                Some(StateClick::Scan) => {
                    #[cfg(target_arch = "wasm32")]
                    let _ = crate::account::request(&ctx, "photos-scan");
                    self.people_changed(&ctx, store, None);
                }
                None => {}
            }
            return;
        }
        self.people_working(ui, &ctx, &st);
        let (named, groups) = (self.alb.ppl.named.clone(), self.alb.ppl.groups.clone());
        let (mut open, mut n) = (None, 0);
        let (mut named, mut groups) = (named, groups);
        list_order(&mut named, &mut groups);
        // "6 people · 12 not named yet" under the title.
        // In select mode the selection bar takes its place (frame 6.1).
        if self.alb.ppl.many.on {
            self.many_bar(ui, &ctx, store);
        } else {
            // One button-high row, both centred on it: the line sits level with Select.
            ui.allocate_ui_with_layout(vec2(ui.available_width(), house::BUTTON_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = house::M;
                let meta = ui.label(RichText::new(meta_line(named.len(), self.alb.ppl.groups_total)).size(house::NOTE).color(theme::text_dim()));
                house::target(&ctx, "people:meta", meta.rect);
                let sel = ui.add(house::secondary("Select"));
                house::target(&ctx, "people:select", sel.rect);
                if sel.clicked() {
                    self.alb.ppl.many = select::Many { on: true, ..Default::default() };
                }
            });
        }
        // Card 234: fitted before the scroll area, so the scroll bar can't change it frame to frame.
        let width = house::grid_width(ui);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if !self.alb.ppl.many.on {
                self.same_ui(ui, &ctx, store);
            }
            let total = self.alb.ppl.groups_total;
            for (title, list, target) in [("Named", &named[..], "people:named-heading"), ("Not named yet", &groups[..], "people:groups-heading")] {
                if list.is_empty() {
                    continue;
                }
                let unnamed = title != "Named";
                let count = if unnamed { total } else { list.len() };
                let shown = if unnamed { unnamed_shown(list.len(), width, self.alb.ppl.unnamed_all) } else { list.len() };
                ui.add_space(house::L);
                let more = unnamed && (count > shown || self.alb.ppl.unnamed_all) && count > per_row(width) * UNNAMED_ROWS;
                // A button-high row: the heading and "See all" share one centre line.
                ui.allocate_ui_with_layout(vec2(width, house::BUTTON_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let h = house::group_heading(ui, title, &count.to_string());
                    house::target(&ctx, target, h.rect);
                    if more {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let all = self.alb.ppl.unnamed_all;
                            let r = ui.add(house::link(if all { "Show fewer" } else { "See all" }));
                            house::target(&ctx, "people:groups-all", r.rect);
                            if r.clicked() {
                                self.alb.ppl.unnamed_all = !all;
                            }
                        });
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(house::L, house::S);
                    let cw = card_width(width);
                    for c in &list[..shown] {
                        n += 1;
                        if self.person_card(ui, &ctx, store, c, n - 1, cw) {
                            open = Some(c.clone());
                        }
                    }
                });
                let left = if unnamed && self.alb.ppl.unnamed_all { total.saturating_sub(list.len()) } else { 0 };
                if left > 0 {
                    ui.add_space(house::M);
                    let r = ui.add(house::quiet(&format!("Show {} more ({left} left)", left.min(300))));
                    house::target(&ctx, "people:show-more", r.rect);
                    if r.clicked() {
                        self.alb.ppl.groups_want = list.len() + left.min(300);
                        self.alb.ppl.asked = false;
                    }
                }
            }
            self.marked_ui(ui, &ctx, store);
        });
        if let Some(c) = open {
            self.people_open(&ctx, store, c);
        }
    }

    /// "Ignored" and "Not faces" at the bottom of the list: one tile per group that was marked
    /// (its cover face and how many faces), a loose face on its own tile. A tile's buttons act on
    /// the whole group: the way back ("Stop ignoring" / "It is a face"), "Group again" (ignored
    /// only) and "Assign to…" a person. Clicking the face opens its faces, each undone alone.
    fn marked_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend) {
        let st = self.alb.ppl.state.clone();
        let lists = [
            (true, "Hidden", "people:ignored", "ignored_count", mark_groups(&self.alb.ppl.ignored)),
            (false, "Not faces", "people:notfaces", "notfaces_count", mark_groups(&self.alb.ppl.notfaces)),
        ];
        // All of it folds under one "▸ Hidden people N" row at the bottom (N = tiles).
        let hidden: usize = lists.iter().map(|l| l.4.len()).sum();
        if hidden == 0 {
            return;
        }
        let mut fold = self.alb.ppl.hidden_open;
        let row = starbase_design::ui::fold_row(ui, &house::house_look(), "Hidden people", &hidden.to_string(), &mut fold);
        house::target(ctx, "people:hidden-row", row.rect);
        self.alb.ppl.hidden_open = fold;
        if !fold {
            return;
        }
        let mut post: Option<(&str, Json)> = None;
        for (ignored, title, target, key, tiles) in lists {
            if tiles.is_empty() {
                continue;
            }
            let all: usize = tiles.iter().map(Vec::len).sum();
            ui.add_space(house::M);
            let n_faces = st[key].as_u64().unwrap_or(all as u64);
            let h = house::group_heading(ui, title, &pictures_or_faces(n_faces));
            house::target(ctx, target, h.rect);
            let hint = if ignored {
                "Not shown in People, never grouped or asked about. Click a face to see its group."
            } else {
                "Not faces (dolls, posters): never found again in the same picture. Click a face to see its group."
            };
            ui.label(RichText::new(hint).size(house::NOTE).color(theme::text_dim()));
            ui.add_space(house::M);
            let (tile, back, back_act, assign) = if ignored {
                ("people:ignored-tile", "people:unignore", "unignore", "people:assign")
            } else {
                ("people:notface-tile", "people:isface", "isface", "people:nf-assign")
            };
            let back_label = SHOW_AGAIN;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(house::L, house::L);
                for (n, g) in tiles.iter().enumerate() {
                    let ids: Vec<i64> = g.iter().map(|f| f.face).collect();
                    let f = &g[0];
                    let rows = 2.0;
                    // Fixed-size tiles, top-down and centred: every tile's buttons line up.
                    let size = vec2(MARK_W, MARK_FACE + NAME_H + rows * MARK_BTN + (rows + 1.0) * house::XS);
                    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Center), |ui| {
                        ui.set_min_size(size);
                        ui.spacing_mut().item_spacing.y = house::XS;
                        let (rect, resp) = ui.allocate_exact_size(vec2(MARK_FACE, MARK_FACE), Sense::click());
                        house::target(ctx, &format!("{tile}:{n}"), rect);
                        let p = ui.painter_at(rect);
                        self.face_ui(ctx, store, &p, (&f.id, &f.v, f.bx), Some(f.face), rect.center(), MARK_FACE / 2.0);
                        let open = self.alb.ppl.marked_open.as_ref() == Some(&ids);
                        if resp.hovered() || open {
                            p.circle_stroke(rect.center(), MARK_FACE / 2.0 - 1.0, egui::Stroke::new(3.0, theme::SHARE));
                        }
                        if resp.on_hover_text("Show the faces in this group").clicked() {
                            self.alb.ppl.marked_open = if open { None } else { Some(ids.clone()) };
                        }
                        let count = starbase_design::ui::plural(g.len() as u64, "face", "faces");
                        ui.add_sized(vec2(MARK_W, NAME_H), egui::Label::new(RichText::new(count).size(house::NOTE).color(theme::text_dim())));
                        let button = |ui: &mut Ui, label: &str, name: String| {
                            let r = ui.add_sized(vec2(MARK_W, MARK_BTN), house::quiet(label));
                            house::target(ctx, &name, r.rect);
                            r.clicked()
                        };
                        if button(ui, back_label, format!("{back}:{n}")) {
                            post = Some((back_act, json!({"faces": ids})));
                        }
                        if button(ui, "Assign to…", format!("{assign}:{n}")) {
                            self.alb.ppl.assign = if self.alb.ppl.assign.as_ref() == Some(&ids) { None } else { Some(ids.clone()) };
                        }
                    });
                }
            });
            // The faces of the opened tile, each with its own way back.
            let opened =
                self.alb.ppl.marked_open.clone().and_then(|o| tiles.iter().find(|g| g.iter().map(|f| f.face).eq(o.iter().copied())).cloned());
            if let Some(faces) = opened {
                ui.add_space(house::S);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(house::M, house::M);
                    for (i, f) in faces.iter().enumerate() {
                        let size = vec2(MARK_W, 48.0 + MARK_BTN + house::XS);
                        ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Center), |ui| {
                            ui.set_min_size(size);
                            ui.spacing_mut().item_spacing.y = house::XS;
                            let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                            house::target(ctx, &format!("people:marked-face:{i}"), rect);
                            let p = ui.painter_at(rect);
                            self.face_ui(ctx, store, &p, (&f.id, &f.v, f.bx), Some(f.face), rect.center(), 24.0);
                            let r = ui.add_sized(vec2(MARK_W, MARK_BTN), house::quiet(back_label));
                            house::target(ctx, &format!("people:marked-undo:{i}"), r.rect);
                            if r.clicked() {
                                post = Some((back_act, json!({"faces": [f.face]})));
                            }
                        });
                    }
                });
            }
            if let Some(ids) = self.alb.ppl.assign.clone().filter(|a| tiles.iter().flatten().any(|f| a.contains(&f.face))) {
                ui.add_space(house::S);
                ui.label(RichText::new("Assign to:").size(house::NOTE).color(theme::text_dim()));
                let others: Vec<Card> = self.alb.ppl.named.iter().chain(&self.alb.ppl.groups).cloned().collect();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(house::S, house::S);
                    for (i, o) in others.iter().take(60).enumerate() {
                        let label = if o.name.is_empty() { format!("Not named yet ({})", o.count) } else { o.name.clone() };
                        let r = ui.add(house::secondary_in(&label, theme::BLUE));
                        house::target(ctx, &format!("people:assign-to:{i}"), r.rect);
                        if r.clicked() {
                            post = Some(("assign", json!({"faces": ids, "into": o.id})));
                        }
                    }
                    let x = ui.add(house::quiet("Cancel"));
                    house::target(ctx, "people:assign-cancel", x.rect);
                    if x.clicked() {
                        self.alb.ppl.assign = None;
                    }
                });
            }
        }
        if let Some((act, body)) = post {
            self.alb.ppl.assign = None;
            self.people_post(ctx, store, &format!("api/photos/people/marked/{act}"), body);
        }
    }

    /// Back from a person's page to the list.
    pub(super) fn person_close(&mut self) {
        self.alb.open = None;
        // The "Merged … · Undo" bar outlives the page: every merge can be undone from the list too.
        let note = self.alb.ppl.merge.note.take();
        self.alb.ppl.merge = Default::default();
        self.alb.ppl.merge.note = note;
        self.alb.ppl.editing = None;
        self.drop_choices();
        self.alb.ppl.picking = false;
        self.pics.clear();
        self.viewer = None;
    }

    /// "Same person?" on the People list: cards with the group's face beside the person's,
    /// "Is this Sam?", how many pictures, filled Yes and outlined No. Yes joins them (with Undo
    /// in the message bar), No is remembered (never asked again). A group of more faces than the
    /// card shows has "Look at all 32" instead of Yes (card 650, people_same.rs). Three cards (one on a narrow
    /// page), "See all" shows every one.
    fn same_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend) {
        let qs = self.alb.ppl.asking();
        if qs.is_empty() {
            return;
        }
        let cap = if ui.available_width() < PAGE_NARROW { 1 } else { SAME_WIDE };
        let all = self.alb.ppl.same_all;
        // A button-high row like the other sections: the heading and "See all" share one centre line
        // (was ui.horizontal: "See all" sat 6 px lower than the heading).
        ui.allocate_ui_with_layout(vec2(ui.available_width(), house::BUTTON_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let h = house::group_heading(
                ui,
                "Same person?",
                &shown_count(self.alb.ppl.questions_total, self.alb.ppl.questions.len(), qs.len()).to_string(),
            );
            house::target(ctx, "people:same-heading", h.rect);
            if qs.len() > cap {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add(house::link(if all { "Show fewer" } else { "See all" }));
                    house::target(ctx, "people:same-all", r.rect);
                    if r.clicked() {
                        self.alb.ppl.same_all = !all;
                        // See all asks the server for every question, not just the first page.
                        let ppl = &mut self.alb.ppl;
                        if !all && ppl.questions_total > ppl.questions.len() {
                            ppl.questions_want = ppl.questions_total;
                            ppl.asked = false;
                        }
                    }
                });
            }
        });
        let look = house::house_look();
        let mut answer = None;
        let mut skip = None;
        let mut look_at = None;
        // Tidy rows of equal cards, tops aligned: as many as fit, each wide enough that its words
        // never wrap a letter at a time (a 3rd card squeezed at the edge did), the rest on the
        // next row; every card as tall as the tallest one last frame.
        let (want, mut tallest) = (self.alb.ppl.same_h, 0.0_f32);
        let shown: Vec<&Question> = qs.iter().take(if all { qs.len() } else { cap }).collect();
        let mut seen = Vec::new();
        let dt = self.alb.ppl.cards_drawn(ctx, shown.len());
        let mut wakes = false;
        let cards = starbase_design::ui::question_cards(ui, &look, shown.len(), SAME_CARD_MIN, |ui, k| {
            let q = shown[k];
            ui.set_min_height(want);
            let inner = ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                // Up to three faces of the group (most first), a gap, then the person's face (card 224).
                let behind = q.faces.saturating_sub(1 + q.more.len());
                let n = 1 + q.more.len() + usize::from(behind > 0);
                let row_w = n as f32 * SAME_FACE + (n - 1) as f32 * house::XS + house::M + SAME_FACE;
                let sense = if q.shows_all() { Sense::hover() } else { Sense::click() };
                let (r, faces) = ui.allocate_exact_size(vec2(row_w, SAME_FACE), sense);
                if faces.clicked() {
                    look_at = Some(q.clone());
                }
                house::target(ctx, &format!("people:same-faces:{k}"), r);
                let p = ui.painter_at(r);
                let rad = SAME_FACE / 2.0;
                let at = |i: usize| r.left_center() + vec2(rad + i as f32 * (SAME_FACE + house::XS), 0.0);
                let la = self.same_face(ctx, store, &p, q, 0, at(0), rad);
                for (i, m) in q.more.iter().enumerate() {
                    let sharp = self.face_drawn(ctx, store, &p, (&m.id, &m.v, m.bx), Some(m.face), at(i + 1), rad);
                    if !sharp {
                        p.circle_filled(at(i + 1), rad, theme::hover());
                    }
                }
                if behind > 0 {
                    // The faces the card has no room for: "+29".
                    let c = at(n - 1);
                    p.circle_filled(c, rad, theme::hover());
                    let font = egui::FontId::proportional(house::NOTE);
                    p.text(c, egui::Align2::CENTER_CENTER, format!("+{behind}"), font, theme::text());
                }
                // Each with its own picture, not the blurred cut-out from the photo.
                let own = |f: &FaceCard| self.tex.has(&(same::own_picture(f), SMALL));
                let all_drawn = q.was[0].is_none() && own(&q.a) && q.more.iter().all(own);
                let (yes, no, soon) = self.alb.ppl.card_awake(k, q, all_drawn, dt);
                wakes |= soon;
                let lb = self.same_face(ctx, store, &p, q, 1, r.right_center() - vec2(rad, 0.0), rad);
                seen.push(json!({"face": q.face, "a": q.a.face, "b": q.b.face, "more": q.more.iter().map(|m| m.face).collect::<Vec<_>>(),
                    "held": q.was.iter().map(|w| w.as_ref().map(|f| f.face)).collect::<Vec<_>>(), "drawn": [la, lb], "awake": [yes, no]}));
                ui.add_space(house::XS);
                starbase_design::ui::question_words(ui, &look, &same_words(&q.name), &pictures(q.count));
                ui.add_space(house::XS);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = house::XS;
                    let look_all = format!("Look at all {}", q.faces);
                    for label in [if q.shows_all() { "Yes" } else { look_all.as_str() }, "No", "Skip"] {
                        let b = match label {
                            "No" => ui.add_enabled(no, house::secondary(label)),
                            "Skip" => ui.add(house::secondary(label)),
                            // No Yes to a face whose picture isn't on the card yet.
                            "Yes" => ui.add_enabled(yes, house::primary(label)),
                            _ => ui.add(house::primary(label)),
                        };
                        let word = if label == look_all { "look".to_string() } else { label.to_lowercase() };
                        let name = format!("people:same-{word}");
                        house::target(ctx, &format!("{name}:{k}"), b.rect);
                        if k == 0 {
                            house::target(ctx, &name, b.rect);
                        }
                        if b.clicked() {
                            match label {
                                "Skip" => skip = Some(q.card()),
                                l if l == look_all => look_at = Some(q.clone()),
                                _ => answer = Some((q.clone(), label == "Yes")),
                            }
                        }
                    }
                });
            });
            tallest = tallest.max(inner.response.rect.height());
        });
        for (k, card) in cards.iter().enumerate() {
            house::target(ctx, &format!("people:same-card:{k}"), card.rect);
        }
        self.alb.ppl.same_seen = seen;
        if wakes {
            ctx.request_repaint_after(std::time::Duration::from_secs_f32(same::FRAME));
        }
        if (tallest - want).abs() > 0.5 {
            self.alb.ppl.same_h = tallest;
            ctx.request_repaint();
        }
        if let Some(card) = skip {
            self.alb.ppl.skipped.insert(card);
        }
        if let Some(q) = look_at {
            self.sheet_open(ctx, store, &q);
        }
        if let Some((q, yes)) = answer {
            self.alb.ppl.answer_sent(&q);
            self.same_send(ctx, store, &q, yes);
        }
    }

    /// One face of a "Same person?" card (`which`: 0 the group asked about, 1 the person). Card
    /// 208: when a list re-read names a new face whose picture isn't here yet, the face the card
    /// showed before stays (asking for the new one meanwhile); the new one takes over once loaded.
    /// Whether the circle had a picture.
    #[allow(clippy::too_many_arguments)]
    fn same_face(&mut self, ctx: &egui::Context, store: &Backend, p: &egui::Painter, q: &Question, which: usize, c: Pos2, r: f32) -> bool {
        let f = if which == 0 { &q.a } else { &q.b };
        let sharp = |pm: &Self, f: &FaceCard| pm.tex.has(&(format!("face/{}/{}", f.face, f.id), SMALL));
        if let Some(old) = q.was[which].as_ref().filter(|o| !sharp(self, f) && sharp(self, o)) {
            self.want_id(ctx, store, &format!("face/{}/{}", f.face, f.id), Some(&f.v), SMALL);
            return self.face_drawn(ctx, store, p, (&old.id, &old.v, old.bx), Some(old.face), c, r);
        }
        if q.was[which].is_some() {
            self.alb.ppl.face_shown(&q.card(), which);
        }
        let drawn = self.face_drawn(ctx, store, p, (&f.id, &f.v, f.bx), Some(f.face), c, r);
        if !drawn {
            p.circle_filled(c, r, theme::hover());
        }
        drawn
    }

    /// Sends a "Same person?" answer. Yes joins, No is remembered, both with the Undo bar; a 404
    /// ("already answered") counts as done, quietly; any other refusal brings the question back
    /// (a 409: the group has more faces by now, so the list is read again too).
    fn same_send(&mut self, ctx: &egui::Context, store: &Backend, q: &Question, yes: bool) {
        let (inbox, ctx2, face) = (self.library_inbox.clone(), ctx.clone(), q.face);
        let (words, name) = (format!("Merged {} into {}", pictures(q.count), who_label(&q.name)), q.name.clone());
        // Yes names the faces the card showed: the server adds those and no other.
        let body = if yes { json!({"shown": q.on_card(), "yes": q.on_card()}) } else { json!({"face": q.face, "yes": false}) };
        store.call(
            ctx,
            Method::Post,
            &format!("api/photos/people/{}/same", q.person),
            Some(body.to_string().into_bytes()),
            Box::new(move |a| {
                let g = match a {
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        match same_reply(s) {
                            SameReply::Done if yes && v["left"].as_u64().unwrap_or(0) == 0 => Got::Merged(v, words, name),
                            SameReply::Done if !v["merge"].is_null() => {
                                let words = same::saved_words(&v, &name);
                                Got::Merged(v, words, name)
                            }
                            SameReply::Done | SameReply::AlreadyDone => Got::PersonIs(None),
                            SameReply::Refused => {
                                Got::SameRefused(face, v["error"].as_str().map_or(format!("The server said {s}."), str::to_string), s == 409)
                            }
                        }
                    }
                    Err(e) => Got::SameRefused(face, e, false),
                };
                PhotoMode::push(&inbox, &ctx2, g);
            }),
        );
    }

    /// A person's page (card 182 frames 2.1-2.4): "People ›", then the round face beside the name
    /// (click to rename) and, under it, the count, the filled "This is also…", Slideshow and ⋮
    /// (Rename, Not Sam: remove faces, Hide Sam; Slideshow too at 640); then the faces and the
    /// same grid as Photos.
    fn person_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, c: &Card) {
        let url = format!("api/photos/people/{}", c.id);
        self.alb.ppl.pages.open(&c.id);
        let back = ui.add(house::quiet_with(None, "People ›", false));
        house::target(ctx, "people:back", back.rect);
        if back.clicked() {
            self.person_close();
            return;
        }
        ui.add_space(house::S);
        let narrow = ui.available_width() < PAGE_NARROW;
        let mut act = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = house::M;
            let (fr, _) = ui.allocate_exact_size(vec2(PERSON_FACE, PERSON_FACE), Sense::hover());
            house::target(ctx, "people:face", fr);
            if let (Some((id, v)), Some(bx)) = (&c.cover, c.bx) {
                let p = ui.painter_at(fr);
                self.face_ui(ctx, store, &p, (id, v, bx), c.face, fr.center(), PERSON_FACE / 2.0);
            }
            ui.vertical(|ui| {
                if self.alb.ppl.editing.as_deref() == Some(c.id.as_str()) {
                    self.name_box(ui, ctx, store, c, None, &["name field", "people:title"]);
                } else {
                    let col = if c.name.is_empty() { theme::text_dim() } else { theme::text() };
                    let t = ui
                        .add(egui::Label::new(RichText::new(page_title(&c.name)).size(house::TITLE).color(col)).sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::Text)
                        .on_hover_text("Click to rename");
                    house::target(ctx, "people:title", t.rect);
                    if t.clicked() {
                        self.start_naming(c);
                    }
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = house::S;
                    let count = ui.label(RichText::new(pictures(c.count)).size(house::NOTE).color(theme::text_dim()));
                    house::target(ctx, "people:count", count.rect);
                    ui.add_space(house::S);
                    let busy = self.alb.ppl.merge.from.is_some() || self.alb.ppl.picking;
                    let also = ui.add_enabled(!busy, house::primary_in(ALSO, theme::BLUE));
                    house::target(ctx, "people:also", also.rect);
                    if also.clicked() {
                        act = Some(PageAct::Also);
                    }
                    if !narrow {
                        let s = ui.add_enabled(!self.pics.is_empty(), house::secondary_in("▶ Slideshow", theme::BLUE));
                        house::target(ctx, "people:slideshow", s.rect);
                        if s.clicked() {
                            act = Some(PageAct::Slideshow);
                        }
                    }
                    let more = house::icon_button(ui, "more_vert", "More", busy);
                    house::target(ctx, "people:more", more.rect);
                    egui::Popup::menu(&more).show(|ui| {
                        // As wide as its longest row.
                        let rows = person_menu(&c.name, narrow);
                        house::menu(ui, house::fit_width(ui, rows.iter().map(|r| r.1.as_str()), true).max(240.0));
                        for (icon, label, target, a) in rows {
                            if a == PageAct::Hide {
                                ui.separator();
                            }
                            if menu_row_at(ui, ctx, icon, &label, target) {
                                act = Some(a);
                            }
                        }
                        house::target(ctx, "people:menu", ui.min_rect());
                    });
                });
            });
        });
        match act {
            Some(PageAct::Also) => self.merge_open(ctx, store, c),
            Some(PageAct::Slideshow) => self.slideshow(ctx),
            Some(PageAct::Rename) => self.start_naming(c),
            Some(PageAct::Hide) => {
                // The group leaves People: back to the list, then mark it.
                self.person_close();
                // By the page's faces: after one face left, the group itself may already be gone
                // (regrouped), so its id would no longer be found (verify of #183).
                let ids: Vec<i64> = self.alb.ppl.faces.iter().map(|f| f.face).collect();
                if ids.is_empty() {
                    self.people_post(ctx, store, &format!("{url}/ignore"), json!({}));
                } else {
                    self.people_post(ctx, store, "api/photos/people/faces/ignore", json!({"faces": ids}));
                }
                return;
            }
            None => {}
        }
        ui.add_space(house::M);
        // Card 240: "Photos N | Faces N" (+ "N to check"); Photos first, at the same place for
        // every person; Faces is the virtual grid (people_faces.rs).
        self.person_tabs(ui, ctx, c);
        if self.alb.ppl.pages.tab == faces::FACES {
            self.faces_tab(ui, ctx, store, c);
        } else if self.pics.is_empty() {
            if self.loading {
                house::status_line(ui, house::Status::Loading, "Loading…");
            } else {
                let r = ui.label(RichText::new(format!("No pictures of {} yet", who_label(&c.name))).size(house::BODY).color(theme::text_dim()));
                house::target(ctx, "people:no-photos", r.rect);
            }
        } else {
            // Card 607: the same bar as in All photos, with "Sam isn't in these…" under More.
            if !self.alb.selected.is_empty() {
                self.sel_bar_ui(ui, store);
                ui.add_space(house::S);
            }
            self.grid(ui, store);
        }
        self.not_dialog(ctx, store, c);
        self.copies_window(ctx, store);
        self.fix_note(ctx, store);
    }
}

/// People page card: width, height, face circle (spec 3.7).
const CARD_W: f32 = 144.0;
const CARD_H: f32 = 184.0;
const CARD_FACE: f32 = 120.0;
/// The name line's height under a card's face.
const NAME_H: f32 = 18.0;
/// Top of the "N pictures" line on a card: [`house::S`] under the open name box (which grows
/// [`house::XS`] past the name line), so the two never nearly touch (card 198).
const COUNT_Y: f32 = house::M + CARD_FACE + house::XS + NAME_H + house::XS + house::S;
/// The round face at the left of a person page's title row.
const PERSON_FACE: f32 = 56.0;
/// A face in a "Same person?" question.
const SAME_FACE: f32 = 56.0;
/// "Same person?" questions asked for at first (See all asks for every one).
const QUESTIONS: usize = 20;
/// "Same person?" cards shown before "See all": three on a wide page, one on a narrow one.
const SAME_WIDE: usize = 3;
/// A "Same person?" card's narrowest width: two faces, "Is this James Moss?" and Yes / No.
const SAME_CARD_MIN: f32 = 340.0;
/// Rows of Not named yet cards shown before "See all".
const UNNAMED_ROWS: usize = 2;
/// The one word for hiding a person, group or face ("Hidden people" at the bottom).
const HIDE: &str = "Hide";
/// The way back for a hidden group or face (and a "not a face").
const SHOW_AGAIN: &str = "Show again";

/// "1 face", "5 faces" (a hidden section's count).
fn pictures_or_faces(n: u64) -> String {
    starbase_design::ui::plural(n, "face", "faces")
}
/// A face in "Ignored" / "Not faces", and the room for its buttons.
const MARK_FACE: f32 = 64.0;
const MARK_W: f32 = 128.0;
/// A tile button's height.
const MARK_BTN: f32 = 28.0;

/// "Ignore …" and "Not a face" in a right-click or More menu: the server action picked.
/// Ignored or "not a face" faces as tiles: one per group they were in (in list order), a face
/// without a group alone.
fn mark_groups(list: &[FaceCard]) -> Vec<Vec<FaceCard>> {
    let mut out: Vec<Vec<FaceCard>> = Vec::new();
    let mut at: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    for f in list {
        match f.grp.and_then(|g| at.get(&g).copied()) {
            Some(i) => out[i].push(f.clone()),
            None => {
                if let Some(g) = f.grp {
                    at.insert(g, out.len());
                }
                out.push(vec![f.clone()]);
            }
        }
    }
    out
}

fn mark_rows(ui: &mut Ui, ctx: &egui::Context) -> Option<&'static str> {
    let mut out = None;
    for (icon, label, act, target) in
        [("visibility_off", HIDE, "ignore", "people:ctx-ignore"), ("close", "Not a face", "notface", "people:ctx-notface")]
    {
        if menu_row_at(ui, ctx, icon, label, target) {
            out = Some(act);
        }
    }
    out
}

/// A menu row with house target `target` over the whole row.
pub(super) fn menu_row_at(ui: &mut Ui, ctx: &egui::Context, icon: &str, label: &str, target: &str) -> bool {
    let y = ui.cursor().min.y;
    let hit = house::menu_row(ui, Some(icon), label, "", true);
    let row = Rect::from_min_max(pos2(ui.max_rect().min.x, y), pos2(ui.max_rect().max.x, ui.cursor().min.y.max(y + 32.0)));
    house::target(ctx, target, row);
    hit
}

/// The main button on a person's page and on a card's right-click menu.
const ALSO: &str = "This is also…";
/// Below this width the person page's Slideshow moves into ⋮ (frame 2.4).
const PAGE_NARROW: f32 = 560.0;

/// What the person page's buttons and ⋮ menu do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageAct {
    Also,
    Slideshow,
    Rename,
    Hide,
}

/// A person page's ⋮ menu (frame 2.2), in order: (Slideshow at 640), Rename (Add a name when not
/// named), a line, Hide Sam (the group leaves People). Icon, label, target, action.
fn person_menu(name: &str, narrow: bool) -> Vec<(&'static str, String, &'static str, PageAct)> {
    let who = if name.trim().is_empty() { "this person" } else { name };
    let mut out = Vec::new();
    if narrow {
        out.push(("slideshow", "Slideshow".to_string(), "people:menu-slideshow", PageAct::Slideshow));
    }
    let rename = if name.trim().is_empty() { "Add a name" } else { "Rename" };
    out.push(("edit", rename.to_string(), "people:menu-rename", PageAct::Rename));
    out.push(("visibility_off", format!("Hide {who}"), "people:menu-hide", PageAct::Hide));
    out
}

/// A person page's title: the name, or "Not named yet" (frame 2, not-named page).
fn page_title(name: &str) -> &str {
    if name.trim().is_empty() { "Not named yet" } else { name }
}

/// How a person without a name is shown, everywhere (cards, person page).
fn shown_name(name: &str) -> &str {
    if name.trim().is_empty() { "Add a name" } else { name }
}

/// A person or group in a sentence ("Remove 2 from Ann", "Is this Ann?").
fn who_label(name: &str) -> &str {
    if name.trim().is_empty() { "this person" } else { name }
}

/// A "Same person?" card's question: "Is this Sam?", or "Same person?" when not named yet
/// ("Is this this person?" read badly).
/// The number in the "Same person?" heading: all the server counted, less the ones answered or
/// skipped here (`held` come from the list, `left` are still asked).
fn shown_count(total: usize, held: usize, left: usize) -> usize {
    total.saturating_sub(held.saturating_sub(left)).max(left)
}

fn same_words(name: &str) -> String {
    if name.trim().is_empty() { "Same person?".to_string() } else { format!("Is this {name}?") }
}

/// "1 picture", "5 pictures".
fn pictures(n: u64) -> String {
    starbase_design::ui::plural(n, "picture", "pictures")
}

/// The line under the title: "6 people · 12 not named yet" (a part left out when 0).
fn meta_line(named: usize, unnamed: usize) -> String {
    let mut parts = Vec::new();
    if named > 0 {
        parts.push(starbase_design::ui::plural(named as u64, "person", "people"));
    }
    if unnamed > 0 {
        parts.push(format!("{unnamed} not named yet"));
    }
    parts.join(" · ")
}

/// How many cards fit in one row `width` wide (at least one).
fn per_row(width: f32) -> usize {
    starbase_design::virt::fill_row(width, CARD_W, house::L).0
}

/// Card 231: a person card's width in a row `width` wide, so the row is filled ([`CARD_W`] is
/// the smallest).
fn card_width(width: f32) -> f32 {
    starbase_design::virt::fill_row(width, CARD_W, house::L).1
}

/// How many Not named yet cards show: two rows, or all with "See all".
fn unnamed_shown(total: usize, width: f32, all: bool) -> usize {
    if all { total } else { total.min(per_row(width) * UNNAMED_ROWS) }
}

/// Named people sorted by name; not-named groups by pictures, most first.
fn list_order(named: &mut [Card], groups: &mut [Card]) {
    named.sort_by_key(|c| c.name.to_lowercase());
    groups.sort_by_key(|c| std::cmp::Reverse(c.count));
}

/// The name to save after typing in place, or None (Esc, empty or unchanged).
fn name_commit(esc: bool, typed: &str, old: &str) -> Option<String> {
    let t = typed.trim();
    (!esc && !t.is_empty() && t != old).then(|| t.to_string())
}

/// True when model files are missing and this user may download them.
fn needs_models(st: &Json) -> bool {
    st["can_download"].as_bool() == Some(true) && st["missing"].as_array().is_some_and(|m| !m.is_empty())
}

/// The off page (the shared empty page, frame 7.4): heading, line and the one outlined button.
/// In the browser (`web`) the owner's button is "Open Settings" (Settings → Photos, scrolled to
/// Face recognition, which also fetches missing models); family members, who may not turn it on,
/// get no button. The desktop app turns it on in place (none while the models download).
fn off_view(st: &Json, web: bool) -> (&'static str, &'static str, Option<&'static str>) {
    const TITLE: &str = "Face recognition is off";
    if st["can_toggle"].as_bool() != Some(true) {
        return (TITLE, "Ask the server's owner to turn it on.", None);
    }
    let hint = "Turn it on in Settings to group pictures by person.";
    if web {
        (TITLE, hint, Some("Open Settings"))
    } else if st["download"]["busy"].as_bool() == Some(true) {
        (TITLE, hint, None)
    } else if needs_models(st) {
        (TITLE, hint, Some("Download face models and turn on"))
    } else {
        (TITLE, hint, Some("Turn on face recognition"))
    }
}

/// Which page People shows (card 182 frames 7.3-7.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PeopleView {
    /// Nothing read yet, or a scan running with no people found so far: scan line + grey cards.
    Loading,
    /// Face recognition is off: the off page.
    Off,
    /// On, nothing found and no scan running: "No people yet" + Scan now.
    Empty,
    /// The people list.
    List,
}

impl PeopleView {
    #[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
    fn word(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Off => "off",
            Self::Empty => "empty",
            Self::List => "list",
        }
    }
}

/// Card 257: most list reads after a scan ends (2 s apart: 60 s); the page stops sooner once two
/// reads in a row are identical. Also how often the off and empty pages ask again (QUIET_POLL).
const TAIL_READS: u8 = 30;

/// What the page shows from a read: two equal fingerprints in a row = nothing changed.
fn fingerprint(v: &Json) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for k in ["people", "groups", "questions", "questions_total", "groups_total"] {
        v[k].to_string().hash(&mut h);
    }
    h.finish()
}
const QUIET_POLL: f64 = 5.0;

/// The page for the face state `st` (`Json::Null` = not read yet) and whether any person,
/// group or marked face is in the list.
fn people_view(st: &Json, any: bool) -> PeopleView {
    if st.is_null() {
        PeopleView::Loading
    } else if st["on"].as_bool() != Some(true) {
        PeopleView::Off
    } else if any {
        PeopleView::List
    } else if scan_count(st).is_some() {
        PeopleView::Loading
    } else {
        PeopleView::Empty
    }
}

/// The running scan: (what, done, all), or None when nothing is left to look at.
fn scan_count(st: &Json) -> Option<(&'static str, u64, u64)> {
    let pr = &st["progress"];
    let n = |v: &Json| v.as_u64().unwrap_or(0);
    let (done, all) = (n(&pr["done"]), n(&pr["all"]));
    if done < all {
        return Some(("Finding faces", done, all));
    }
    let (done, all) = (n(&pr["recheck"]["done"]), n(&pr["recheck"]["all"]));
    (done < all).then_some(("Checking older photos again", done, all))
}

/// "Finding faces · 7,120 of 18,730 pictures" (null when no scan runs).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
fn scan_words(st: &Json) -> Json {
    scan_count(st).map_or(Json::Null, |(what, done, all)| {
        let mut words = format!("{what} · {} of {}", starbase_design::ui::thousands(done), pictures(all));
        match st["progress"]["eta"].as_str() {
            Some("less than 5 min") => words.push_str(". Less than 5 min left."),
            Some(e) => words.push_str(&format!(". About {e} left.")),
            None => {}
        }
        json!(words)
    })
}

/// The scan meta line and the progress line under it; false (nothing drawn) when no scan runs.
fn scan_line(ui: &mut Ui, st: &Json, wide: bool) -> bool {
    let (Some((_, done, all)), Json::String(words)) = (scan_count(st), scan_words(st)) else {
        return false;
    };
    let l = ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
    house::target(ui.ctx(), "people:scan", l.rect);
    ui.add_space(house::XS);
    let r = starbase_design::ui::progress_line(
        ui,
        crate::theme::look(),
        if wide { SCAN_LINE_W } else { SCAN_LINE_NARROW },
        done as f32 / all.max(1) as f32,
    );
    house::target(ui.ctx(), "people:progress", r);
    ui.add_space(house::M);
    true
}

/// The width of the scan progress line (frame 7.5), and in a narrow window.
const SCAN_LINE_W: f32 = 320.0;
const SCAN_LINE_NARROW: f32 = 220.0;

/// What was clicked on an off, empty or loading page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StateClick {
    /// Off page, browser: open Settings → Photos at Face recognition.
    Settings,
    /// Off page, desktop: turn it on here.
    TurnOn,
    /// Empty page: Scan now.
    Scan,
}

/// The off (7.4), empty (7.3) and loading (7.5) pages, all from shared parts: the shared empty
/// page with one outlined button, or the scan line over two rows of grey placeholder cards.
/// Targets: `empty:people-off`, `empty:people-empty` (+ `:second`, `empty:<label>`),
/// `people:scan`, `people:progress`, `people:loading-cards`.
fn states_ui(ui: &mut Ui, view: PeopleView, st: &Json, web: bool) -> Option<StateClick> {
    match view {
        PeopleView::Off => {
            let (title, line, button) = off_view(st, web);
            let click = house::empty_view_face(ui, "people-off", title, line, None, button);
            // The way to turn faces on, whatever its words (card 181: the test clicks it).
            if let Some(r) = button.and_then(|b| house::target_rect(ui.ctx(), &format!("empty:{b}"))) {
                house::target(ui.ctx(), "people:enable", r);
            }
            let click = click?;
            (click == house::EmptyClick::Second).then_some(if web { StateClick::Settings } else { StateClick::TurnOn })
        }
        PeopleView::Empty => {
            let hint = "Photos groups faces after it scans your pictures. People will show up here.";
            let click = house::empty_view_face(ui, "people-empty", "No people yet", hint, None, Some("Scan now"))?;
            (click == house::EmptyClick::Second).then_some(StateClick::Scan)
        }
        PeopleView::Loading => {
            let wide = ui.available_width() >= 600.0;
            scan_line(ui, st, wide);
            let r = starbase_design::ui::loading_cards(ui, crate::theme::look(), 2, egui::vec2(CARD_W, CARD_H), CARD_FACE);
            house::target(ui.ctx(), "people:loading-cards", r);
            None
        }
        PeopleView::List => None,
    }
}

/// The browser's off page for the test hook: `{heading, line, button}` (button null when none).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
fn off_page(st: &Json) -> Json {
    let (heading, line, button) = off_view(st, true);
    json!({"heading": heading, "line": line, "button": button})
}

/// `text` on one line centred under `top`, cut with "…" when wider than `width`.
fn one_line(p: &egui::Painter, top: Pos2, text: &str, width: f32, size: f32, colour: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), egui::FontId::proportional(size), colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let g = p.layout_job(job);
    p.galley(top - vec2(g.size().x / 2.0, 0.0), g, colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(face: i64) -> Question {
        let fc =
            |f: i64| FaceCard { face: f, id: format!("f{f}"), v: "1".into(), bx: [0.1, 0.1, 0.2, 0.2], grp: None, sure: None, copies: Vec::new() };
        Question { face, person: "p1".into(), name: "Sam".into(), count: 2, faces: 1, a: fc(face), b: fc(100), was: [None, None], more: vec![] }
    }

    fn listed(faces: &[i64]) -> Json {
        let f = |n: i64| json!({"face": n, "id": format!("f{n}"), "v": "1", "box": [0.1, 0.1, 0.2, 0.2]});
        json!({"questions": faces.iter().map(|&n| json!({"face": n, "person": "p1", "name": "Sam", "count": 2, "a": f(n), "b": f(100)})).collect::<Vec<_>>()})
    }

    /// A list where group `grp`'s question shows face `a` (card 208: face finding changes it).
    fn asked(qs: &[(i64, i64)]) -> Json {
        let f = |n: i64, g: Option<i64>| json!({"face": n, "id": format!("f{n}"), "v": "1", "box": [0.1, 0.1, 0.2, 0.2], "grp": g});
        json!({"questions": qs.iter().map(|&(g, a)| json!({"face": a, "person": "p1", "name": "Sam", "count": 2, "a": f(a, Some(g)), "b": f(100, None)})).collect::<Vec<_>>()})
    }

    #[test]
    fn a_skipped_question_is_hidden_and_the_heading_count_follows() {
        let mut p = People::default();
        p.take(&listed(&[1, 2, 3]));
        p.questions_total = 506;
        assert_eq!(p.asking().len(), 3);
        p.skipped.insert(p.questions[0].card());
        assert_eq!(p.asking().iter().map(|q| q.face).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(shown_count(506, 3, 2), 505, "one skipped of 506");
        assert_eq!(shown_count(3, 3, 3), 3);
    }

    #[test]
    fn a_question_carries_up_to_two_more_faces_of_its_group() {
        let f = |n: i64| json!({"face": n, "id": format!("f{n}"), "v": "1", "box": [0.1, 0.1, 0.2, 0.2]});
        let mut p = People::default();
        p.take(&json!({"questions": [{"face": 1, "person": "p1", "name": "Sam", "count": 9, "a": f(1), "more": [f(2), f(3)], "b": f(100)}], "questions_total": 1}));
        assert_eq!(p.questions[0].more.iter().map(|m| m.face).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn a_card_keeps_the_face_it_showed_when_the_list_names_another() {
        // Card 208 (James): faces showed, then the second face of each card went grey while
        // face finding ran: each list re-read named a new first face for the group asked about.
        let mut p = People::default();
        p.take(&asked(&[(7, 1), (8, 5)]));
        assert!(p.questions.iter().all(|q| q.was.iter().all(Option::is_none)), "first list: nothing held");
        p.take(&asked(&[(7, 2), (8, 5)]));
        let held = |p: &People, g: i64| p.questions.iter().find(|q| q.a.grp == Some(g)).map(|q| q.was[0].as_ref().map(|f| f.face));
        assert_eq!(held(&p, 7), Some(Some(1)), "group 7 now names face 2: face 1 stays until 2 is here");
        assert_eq!(held(&p, 8), Some(None), "group 8 unchanged");
        p.take(&asked(&[(7, 3), (8, 5)]));
        assert_eq!(held(&p, 7), Some(Some(1)), "still the face that was on screen, not the one never loaded");
        p.face_shown(&("p1".into(), 7), 0);
        assert_eq!(held(&p, 7), Some(None), "the new face has loaded: nothing held");
        p.take(&asked(&[(9, 4)]));
        assert_eq!(held(&p, 9), Some(None), "a new card holds nothing");
    }

    #[test]
    fn an_answered_question_goes_at_once_and_stays_gone() {
        let mut p = People::default();
        p.take(&listed(&[1, 2, 3]));
        assert_eq!(p.questions.len(), 3);
        p.answer_sent(&question(2));
        assert_eq!(p.questions.iter().map(|q| q.face).collect::<Vec<_>>(), [1, 3]);
        // A list asked before the answer landed still has it: it stays gone (no second click).
        p.take(&listed(&[1, 2, 3]));
        assert_eq!(p.questions.iter().map(|q| q.face).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(p.answered.keys().copied().collect::<Vec<_>>(), [2]);
        // Refused for another reason: it comes back, first, and is no longer hidden.
        p.answer_refused(2);
        assert_eq!(p.questions.iter().map(|q| q.face).collect::<Vec<_>>(), [2, 1, 3]);
        p.take(&listed(&[1, 2]));
        assert_eq!(p.questions.len(), 2);
        // Refusing twice (or one never sent) adds nothing.
        p.answer_refused(2);
        assert_eq!(p.questions.len(), 2);
    }

    #[test]
    fn already_answered_counts_as_done() {
        assert_eq!(same_reply(200), SameReply::Done);
        assert_eq!(same_reply(404), SameReply::AlreadyDone);
        for s in [400, 403, 409, 500, 503] {
            assert_eq!(same_reply(s), SameReply::Refused, "{s}");
        }
    }

    #[test]
    fn unnamed_reads_add_a_name() {
        assert_eq!(shown_name(""), "Add a name");
        assert_eq!(shown_name("  "), "Add a name");
        assert_eq!(shown_name("Ada"), "Ada");
        assert_eq!(pictures(1), "1 picture");
        assert_eq!(pictures(3), "3 pictures");
    }

    #[test]
    fn list_meta_order_and_two_row_cap() {
        assert_eq!(meta_line(6, 12), "6 people · 12 not named yet");
        assert_eq!(meta_line(1, 1), "1 person · 1 not named yet");
        assert_eq!(meta_line(0, 3), "3 not named yet");
        assert_eq!(meta_line(2, 0), "2 people");
        // 144 px cards, 16 px apart: 1280-wide main fits 6 per row, so two rows = 12.
        assert_eq!(per_row(960.0), 6);
        assert_eq!(unnamed_shown(30, 960.0, false), 12);
        assert_eq!(unnamed_shown(30, 960.0, true), 30);
        assert_eq!(unnamed_shown(3, 960.0, false), 3);
        assert_eq!(per_row(100.0), 1);
        // Card 231: the six cards widen to fill the 960 px row (five 16 px gaps).
        assert_eq!(card_width(960.0), 146.0);
        assert!(card_width(1100.0) * per_row(1100.0) as f32 + house::L * (per_row(1100.0) - 1) as f32 > 1100.0 - 7.0);
        let c = |id: &str, name: &str, count| Card { id: id.into(), name: name.into(), count, ..Default::default() };
        let (mut named, mut groups) = (vec![c("p1", "sam", 3), c("p2", "Ada", 9)], vec![c("g1", "", 1), c("g2", "", 14)]);
        list_order(&mut named, &mut groups);
        assert_eq!(named.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["p2", "p1"]);
        assert_eq!(groups.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["g2", "g1"]);
        assert_eq!(same_words("Sam"), "Is this Sam?");
        assert_eq!(same_words(" "), "Same person?");
        assert_eq!((HIDE, SHOW_AGAIN), ("Hide", "Show again"));
    }

    #[test]
    fn card_menu_says_hide_and_no_skip_or_ignore_is_left() {
        let mut h = egui_kittest::Harness::new_ui(|ui| {
            let ctx = ui.ctx().clone();
            let _ = mark_rows(ui, &ctx);
        });
        h.run();
        use egui_kittest::kittest::Queryable;
        assert!(h.query_by_label_contains("Hide").is_some());
        assert!(h.query_by_label_contains("Not a face").is_some());
    }

    #[test]
    fn typed_name_saves_only_when_new() {
        assert_eq!(name_commit(false, " Ada ", ""), Some("Ada".into()));
        assert_eq!(name_commit(true, "Ada", ""), None);
        assert_eq!(name_commit(false, "  ", "Ben"), None);
        assert_eq!(name_commit(false, "Ben", "Ben"), None);
    }

    #[test]
    fn face_menu_and_off_page() {
        let owner = json!({"on": false, "can_toggle": true, "can_download": true, "missing": [{"file": "a"}], "download": {}});
        assert_eq!(off_view(&owner, false).2, Some("Download face models and turn on"));
        // Frame 7.4: in the browser the owner gets one outlined "Open Settings".
        assert_eq!(off_view(&owner, true).2, Some("Open Settings"));
        let ready = json!({"on": false, "can_toggle": true, "can_download": true, "missing": [], "download": {}});
        assert_eq!(off_view(&ready, true), ("Face recognition is off", "Turn it on in Settings to group pictures by person.", Some("Open Settings")));
        let busy = json!({"on": false, "can_toggle": true, "download": {"busy": true}});
        assert_eq!(off_view(&busy, false).2, None);
        // Family members (not the owner) get the off message and no button.
        let guest = json!({"on": false, "can_toggle": false});
        assert_eq!(off_view(&guest, true), ("Face recognition is off", "Ask the server's owner to turn it on.", None));
        assert_eq!(off_view(&guest, false).2, None);
        assert_eq!(off_page(&guest)["button"], Json::Null);
        assert_eq!(off_page(&ready)["button"], "Open Settings");
        assert_eq!(off_page(&ready)["heading"], "Face recognition is off");
    }

    /// Frames 7.3-7.5: which page shows, and the scan words with grouped thousands.
    #[test]
    fn people_view_picks_loading_off_empty_or_list() {
        assert_eq!(people_view(&Json::Null, false), PeopleView::Loading);
        assert_eq!(people_view(&json!({"on": false}), true), PeopleView::Off);
        let scanning = json!({"on": true, "progress": {"done": 7120, "all": 18730}});
        assert_eq!(people_view(&scanning, false), PeopleView::Loading);
        assert_eq!(people_view(&scanning, true), PeopleView::List);
        let done = json!({"on": true, "progress": {"done": 5, "all": 5}});
        assert_eq!(people_view(&done, false), PeopleView::Empty);
        assert_eq!(scan_words(&scanning), "Finding faces · 7,120 of 18,730 pictures");
        assert_eq!(scan_words(&done), Json::Null);
        // Card 245: an account that can see no pictures is told 0 of 0: no "Finding faces" line, no placeholders.
        let none = json!({"on": true, "progress": {"done": 0, "all": 0, "recheck": {"done": 0, "all": 0}}});
        assert_eq!(scan_words(&none), Json::Null);
        assert_eq!(people_view(&none, false), PeopleView::Empty);
        let timed = json!({"on": true, "progress": {"done": 7120, "all": 18730, "eta": "3 h"}});
        assert_eq!(scan_words(&timed), "Finding faces · 7,120 of 18,730 pictures. About 3 h left.");
        let soon = json!({"on": true, "progress": {"done": 7120, "all": 18730, "eta": "less than 5 min"}});
        assert_eq!(scan_words(&soon), "Finding faces · 7,120 of 18,730 pictures. Less than 5 min left.");
        let again = json!({"on": true, "progress": {"done": 5, "all": 5, "recheck": {"done": 0, "all": 1}}});
        assert_eq!(scan_words(&again), "Checking older photos again · 0 of 1 picture");
        assert_eq!(PeopleView::Off.word(), "off");
    }

    fn states_kit(view: PeopleView, st: Json, web: bool) -> (egui_kittest::Harness<'static>, std::rc::Rc<std::cell::Cell<Option<StateClick>>>) {
        let got = std::rc::Rc::new(std::cell::Cell::new(None));
        let g = got.clone();
        let h = egui_kittest::Harness::builder().with_size(egui::vec2(1000.0, 600.0)).build_ui(move |ui| {
            ui.ctx().set_visuals(egui::Visuals::dark());
            if let Some(c) = states_ui(ui, view, &st, web) {
                g.set(Some(c));
            }
        });
        (h, got)
    }

    /// Frame 7.4: the owner's outlined Open Settings is a real button; a family member sees none.
    #[test]
    fn off_page_owner_opens_settings_family_has_no_button() {
        use egui_kittest::kittest::Queryable;
        let (mut h, got) = states_kit(PeopleView::Off, json!({"on": false, "can_toggle": true}), true);
        h.run();
        h.get_by_label("Face recognition is off");
        h.get_by_label("Open Settings").click();
        h.run();
        assert_eq!(got.get(), Some(StateClick::Settings));
        let (mut h, _) = states_kit(PeopleView::Off, json!({"on": false, "can_toggle": false}), true);
        h.run();
        h.get_by_label("Ask the server's owner to turn it on.");
        assert!(h.query_by_label("Open Settings").is_none());
    }

    /// Frames 7.3 and 7.5: the empty page's Scan now, and the loading page's scan words.
    #[test]
    fn empty_page_scans_and_loading_page_says_progress() {
        use egui_kittest::kittest::Queryable;
        let (mut h, got) = states_kit(PeopleView::Empty, json!({"on": true}), true);
        h.run();
        h.get_by_label("No people yet");
        h.get_by_label("Scan now").click();
        h.run();
        assert_eq!(got.get(), Some(StateClick::Scan));
        let (mut h, got) = states_kit(PeopleView::Loading, json!({"on": true, "progress": {"done": 7120, "all": 18730}}), true);
        h.run();
        h.get_by_label("Finding faces · 7,120 of 18,730 pictures");
        assert_eq!(got.get(), None);
    }

    /// Frames 7.3, 7.4 and 7.5 at 1280x800, drawn on the CPU and saved as PNGs for a person to
    /// compare with the mockup (`~/.cache/starbase-shots/v452/kit-7.x.png`, when HOME is set).
    #[test]
    fn state_pages_render_for_the_mockup_check() {
        let pages = [
            ("7.3", PeopleView::Empty, json!({"on": true})),
            ("7.4", PeopleView::Off, json!({"on": false, "can_toggle": true})),
            ("7.5", PeopleView::Loading, json!({"on": true, "progress": {"done": 7120, "all": 18730}})),
        ];
        for (frame, view, st) in pages {
            let ctx = egui::Context::default();
            // Fonts and the house theme before the first frame (as web.rs does).
            crate::fonts::install();
            let mut defs = gridcraft_ui_egui::theme::font_definitions();
            starbase_design::fonts::add_shared_faces(&mut defs);
            ctx.set_fonts(defs);
            crate::theme::install(&ctx);
            crate::theme::set_photo_dark(true);
            ctx.set_visuals(egui::Visuals::dark());
            let shot = starbase_design::shot::render(&ctx, egui::vec2(1280.0, 800.0), 3, |ui| {
                ui.add_space(24.0);
                let _ = states_ui(ui, view, &st, true);
            });
            crate::theme::set_photo_dark(false);
            assert_eq!((shot.width, shot.height), (1280, 800));
            // Something besides the background was drawn (the face, the words, the cards).
            let first = &shot.rgba[..4];
            assert!(shot.rgba.chunks(4).filter(|p| *p != first).count() > 2000, "frame {frame} is blank");
            let Some(home) = std::env::var_os("HOME") else { continue };
            let dir = std::path::Path::new(&home).join(".cache/starbase-shots/v452");
            if std::fs::create_dir_all(&dir).is_err() {
                continue;
            }
            let file = std::fs::File::create(dir.join(format!("kit-{frame}.png"))).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), shot.width, shot.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&shot.rgba).unwrap();
        }
    }

    #[test]
    fn person_menu_has_rename_and_hide() {
        let labels = |name, narrow| person_menu(name, narrow).into_iter().map(|m| m.1).collect::<Vec<_>>();
        assert_eq!(labels("Sam", false), ["Rename", "Hide Sam"]);
        assert_eq!(labels("", false), ["Add a name", "Hide this person"]);
        assert_eq!(labels("Sam", true)[0], "Slideshow");
        for (icon, _, target, _) in person_menu("Sam", true) {
            assert!(crate::icons::has(icon), "icon {icon}");
            assert!(target.starts_with("people:menu-"));
        }
        assert!(crate::icons::has("call_merge"));
        assert_eq!(page_title(""), "Not named yet");
    }

    #[test]
    fn ignored_and_not_faces_are_read_from_the_list() {
        let face = |n: i64, g: Option<i64>| json!({"face": n, "id": "f1", "v": "t", "box": [0.1, 0.1, 0.2, 0.2], "grp": g});
        let mut p = People { assign: Some(vec![7, 8]), marked_open: Some(vec![7, 8]), ..Default::default() };
        p.take(&json!({"ignored": [face(7, Some(3)), face(8, Some(3))], "notfaces": [face(9, None)], "ignored_count": 2, "notfaces_count": 1}));
        assert_eq!(p.ignored.iter().map(|f| f.face).collect::<Vec<_>>(), [7, 8]);
        assert_eq!(p.notfaces[0].face, 9);
        assert_eq!(p.assign, Some(vec![7, 8]), "still listed: the picker stays open");
        p.take(&json!({"ignored": [face(7, Some(3))], "notfaces": [face(9, None)]}));
        assert_eq!((p.assign.clone(), p.marked_open.clone()), (None, None), "the tile changed: picker and faces close");
    }

    /// Verify of #183: an ignored group of 7 is one tile, not 7; loose faces are a tile each.
    #[test]
    fn marked_faces_are_one_tile_per_group() {
        let f = |face: i64, grp: Option<i64>| FaceCard { face, id: "x".into(), v: "v".into(), bx: [0.0; 4], grp, sure: None, copies: Vec::new() };
        let list: Vec<FaceCard> = (1..=7).map(|i| f(i, Some(1))).chain([f(20, None), f(21, Some(21)), f(30, None)]).chain([f(8, Some(1))]).collect();
        let tiles = mark_groups(&list);
        assert_eq!(tiles.iter().map(Vec::len).collect::<Vec<_>>(), [8, 1, 1, 1]);
        assert_eq!(tiles[0].iter().map(|x| x.face).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(mark_groups(&[]).is_empty());
    }
    /// Card 257: the server's list with `groups` unnamed groups, recognition `on`, the scan at `done` of 20.
    fn served(on: bool, done: u64, groups: usize) -> Json {
        let g: Vec<Json> = (0..groups).map(|n| json!({"id": format!("g{n}"), "name": "", "count": 2})).collect();
        json!({"on": on, "progress": {"done": done, "all": 20, "recheck": {"done": 0, "all": 0}}, "people": [], "groups": g})
    }

    #[test]
    fn a_group_added_after_the_scan_says_done_still_shows() {
        let mut p = People::default();
        p.take(&served(true, 12, 6));
        assert_eq!(p.poll_secs(p.view()), Some(2.0));
        p.take(&served(true, 20, 18)); // the read that says done: the page keeps asking
        assert_eq!(p.poll_secs(p.view()), Some(2.0), "a read after done");
        p.take(&served(true, 20, 19)); // the server grouped one more 2.4 s later
        assert_eq!(p.groups.len(), 19);
        assert_eq!(p.poll_secs(p.view()), Some(2.0), "that read changed the list");
        p.take(&served(true, 20, 19));
        assert_eq!(p.poll_secs(p.view()), None, "two reads in a row match: stop");
    }

    #[test]
    fn a_list_that_keeps_changing_is_read_for_at_most_a_minute() {
        let mut p = People::default();
        p.take(&served(true, 12, 6));
        p.take(&served(true, 20, 7));
        let mut reads = 0;
        while p.poll_secs(p.view()).is_some() {
            reads += 1;
            p.take(&served(true, 20, 7 + reads));
            assert!(reads <= 30, "never ends");
        }
        assert_eq!(reads, 30, "30 reads 2 s apart is 60 s");
    }

    #[test]
    fn a_page_opened_while_recognition_is_off_shows_people_once_it_is_on() {
        let mut p = People::default();
        assert_eq!(p.poll_secs(p.view()), None, "the first read is still on its way");
        p.take(&served(false, 0, 0));
        assert_eq!(p.view(), PeopleView::Off);
        assert_eq!(p.poll_secs(PeopleView::Off), Some(QUIET_POLL), "the off page asks again");
        p.take(&served(true, 3, 2)); // turned on elsewhere, scan running
        assert_eq!((p.view(), p.groups.len()), (PeopleView::List, 2));
        assert_eq!(p.poll_secs(p.view()), Some(2.0));
    }
}
