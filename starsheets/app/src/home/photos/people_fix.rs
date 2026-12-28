//! Card 240 slice 3: fixing faces on a person's page. Shift+click takes every face between the
//! last clicked one and this one, "Select all on screen" the ones in view (the
//! selection is a set of face ids, so it stays while the virtual grid scrolls, sorts and pages);
//! "Not Sam…" asks first, with an optional "Who are they?" name (empty = Not named yet, as
//! before; a name moves the faces there in one step); Hide and Not a face go at once. Every job
//! goes in chunks of at most [`CHUNK`], each with a name of its own (`"send"`), and ends with the
//! shared message bar's Undo, which undoes them by those names (`POST people/undo`, card 666): the
//! server put down what each face was before, and leaves alone what changed since. On the Photos tab, the selection bar's More has "Sam
//! isn't in these…" (only this person's face leaves the pictures).

use serde_json::{Value as Json, json};
use starbase_design::half_written::WindowField;
use starbase_design::ui::plural;

use super::super::albums::Card;
use super::super::{Got, PhotoMode};
use super::copies::Count;
use super::faces::Pages;
use super::who_label;
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;

/// The server's most faces (or pictures) per call (`MAX_REMOVE`).
pub const CHUNK: usize = 500;
/// How long the Undo bar stays (seconds).
const UNDO_SECS: f64 = 30.0;
/// "Undoing…" stays until its answer.
const UNDOING_SECS: f64 = 3600.0;
/// Answers this close together are one press (Hide for several people).
const OTHERS_SECS: f64 = 3.0;

/// One fixing job on many faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Remove,
    Hide,
    NotFace,
    /// "Yes, this is Sam": the faces are confirmed (no longer to check).
    Confirm,
}

impl Job {
    fn fail_words(self) -> &'static str {
        match self {
            Job::Remove => "take those faces out",
            Job::Hide => "hide those faces",
            Job::NotFace => "mark those as not faces",
            Job::Confirm => "confirm those faces",
        }
    }
    fn act(self) -> &'static str {
        match self {
            Job::Remove => "remove",
            Job::Hide => "ignore",
            Job::NotFace => "notface",
            Job::Confirm => "confirm",
        }
    }
}

/// The fixing state of the open person page.
#[derive(Default)]
pub struct Fix {
    /// The last clicked face (its place in the current order): Shift+click selects from here.
    pub anchor: Option<usize>,
    /// The "Who are they?" box of the open "Not Sam…" dialog.
    pub name: String,
    /// "Sam isn't in these…": the selected pictures the dialog is about.
    pub photos: Option<Vec<String>>,
    /// The bar: its words, whether it has Undo, when it goes.
    pub note: Option<(String, bool, f64)>,
    /// The last press, which the bar and its Undo are about, and how many there were.
    pub press: Option<Press>,
    pub presses: u64,
    /// Faces left alone for another account in the last answers, and until when the next one adds to them.
    pub others: Option<(usize, f64)>,
    /// The last press was refused (all or part): Retry brings the bar back.
    pub retried: bool,
    /// Test hook: the last job sent (act, faces or pictures, chunks, the name given).
    pub last: Json,
}

/// The faces from place `a` to place `b` (either way round) that are here, at most [`CHUNK`].
pub fn range_ids(pg: &Pages, a: usize, b: usize) -> Vec<i64> {
    let (lo, hi) = (a.min(b), a.max(b));
    let mut out = Vec::new();
    for ids in (lo..=hi).filter_map(|i| pg.face(i).map(|f| f.ids())) {
        if out.len() + ids.len() > CHUNK {
            break; // never part of a tile
        }
        out.extend(ids);
    }
    out
}

/// "Select all on screen": every face the grid holds in places `shown`.
pub fn shown_ids(pg: &Pages, shown: std::ops::Range<usize>) -> Vec<i64> {
    shown.filter_map(|i| pg.face(i).map(|f| f.ids())).flatten().collect()
}

/// The remove call's body: with a name, the faces go straight to that person.
pub fn remove_body(key: &str, ids: Json, name: &str) -> Json {
    let n = name.trim();
    if n.is_empty() { json!({ key: ids }) } else { json!({ key: ids, "move_to_name": n }) }
}

/// One press of Remove, Hide, Not a face or Yes: what was asked and what the server did.
#[derive(Clone, Debug)]
pub struct Press {
    pub no: u64,
    person: String,
    who: String,
    job: Job,
    /// "Who are they?" ("" = Not named yet).
    to: String,
    /// Photos tab: the number of pictures it was about.
    pics: Option<usize>,
    /// Faces tab: the tiles it was about, and their files (card 654).
    tiles: Option<Count>,
    /// The name of each part, by which the server knows it again (at most [`CHUNK`] faces each).
    pub sends: Vec<String>,
    /// Parts without an answer.
    out: usize,
    changed: usize,
    left: usize,
    /// Of `left`: another account has named them.
    theirs: usize,
    refused: bool,
    undoing: bool,
}

impl Default for Press {
    fn default() -> Self {
        Press {
            no: 0,
            person: String::new(),
            who: String::new(),
            job: Job::Remove,
            to: String::new(),
            pics: None,
            tiles: None,
            sends: Vec::new(),
            out: 0,
            changed: 0,
            left: 0,
            theirs: 0,
            refused: false,
            undoing: false,
        }
    }
}

impl Press {
    /// What the server did, once every part has answered.
    fn words(&self) -> String {
        let left = match self.left - self.theirs.min(self.left) {
            0 => String::new(),
            n => format!("{} had changed meanwhile and {} left alone.", n, if n == 1 { "was" } else { "were" }),
        };
        let theirs = theirs_words(self.theirs);
        let how = if self.theirs > 0 && self.job == Job::Remove { "To take out a wrong face, name this person first." } else { "" };
        let left = [left.as_str(), &theirs, how].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        if self.changed == 0 {
            return format!("Nothing was changed. {left}").trim_end().to_string();
        }
        let all = self.left == 0 && !self.refused;
        let done = match (self.pics, self.tiles) {
            (Some(n), _) if all => pics_words(n, &self.who, &self.to),
            (_, Some(n)) if all => done_words_of(self.job, &n.words(), &self.who, &self.to),
            _ => done_words(self.job, self.changed, &self.who, &self.to),
        };
        format!("{done} {left}").trim_end().to_string()
    }
}

/// What is said of `n` faces that another account of this server has named: never who, or which name.
pub(super) fn theirs_words(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => "1 was left as it is: someone else has named it.".into(),
        n => format!("{n} were left as they are: someone else has named them."),
    }
}

/// The server's answer to one part of a press.
#[derive(Debug)]
pub enum Answer {
    /// What the opened person is called now, faces changed, faces left alone, and how many of those
    /// because another account named them.
    Saved(Option<String>, usize, usize, usize),
    /// Why not, and what Retry sends (only when trying again can help).
    Refused(String, Option<(String, Json, &'static str)>),
}

/// The Photos tab's words.
fn pics_words(n: usize, who: &str, to: &str) -> String {
    let pics = plural(n as u64, "picture", "pictures");
    if to.trim().is_empty() { format!("Took {who} out of {pics}.") } else { format!("Moved {who}'s face in {pics} to {}.", to.trim()) }
}

/// The server's answer to Undo, in faces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Undone {
    /// Put back.
    pub back: usize,
    /// Left alone.
    pub left: usize,
    /// Of `left`: a "Yes, this is Sam" that stays, as nothing else says any more that it is Sam.
    pub yes: usize,
    /// Not put back because the server lost its note of the change.
    pub lost: usize,
}

/// What is said of `n` faces an Undo left alone, after what it did.
pub(super) fn left_words(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => " 1 face had changed since and was left alone.".into(),
        n => format!(" {n} faces had changed since and were left alone."),
    }
}

/// `done` ("Merge undone") for the server's answer `v` to an Undo, with the faces it left alone.
pub(super) fn done_and_left(done: &str, v: &Json) -> String {
    match v["left"].as_u64() {
        None | Some(0) => done.into(),
        Some(n) => format!("{done}.{}", left_words(n as usize)),
    }
}

/// What the bar says after Undo's answer about `who`'s faces.
pub fn undone_words(r: &Result<Undone, String>, who: &str) -> String {
    let u = match r {
        Err(e) => return format!("Couldn't undo: {}.", e.trim().trim_end_matches('.')),
        Ok(u) => *u,
    };
    // The change that put the face with Sam was undone meanwhile: without the Yes nobody says it.
    let yes = |start: &str| {
        let (they, faces) = if u.yes == 1 { ("it is", "the face") } else { ("they are", "the faces") };
        format!("{start}only this Yes still says that {they} {who}. \"Not {who}…\" takes {faces} out.")
    };
    if u.left + u.lost == 0 {
        return "Undone.".into();
    }
    if u.back == 0 {
        return match (u.yes, u.left) {
            (0, 0) => "Nothing was undone: the server no longer knows that change.".into(),
            (0, _) => "Nothing was undone: those faces have changed since.".into(),
            _ => yes("Nothing was undone: "),
        };
    }
    let mut words = format!("Undone for {}.", plural(u.back as u64, "face", "faces")) + &left_words(u.left - u.yes.min(u.left));
    if u.yes > 0 {
        words += &yes(&format!(" {} left as {}: ", plural(u.yes as u64, "face", "faces"), if u.yes == 1 { "it was" } else { "they were" }));
    }
    if u.lost > 0 {
        words += &format!(" {} couldn't be undone: the server no longer knows that change.", plural(u.lost as u64, "face", "faces"));
    }
    words
}

/// The Undo bar's words.
pub fn done_words(job: Job, n: usize, who: &str, to: &str) -> String {
    done_words_of(job, &plural(n as u64, "face", "faces"), who, to)
}

/// The same for `faces` in words ("1 face (5 copies)").
fn done_words_of(job: Job, faces: &str, who: &str, to: &str) -> String {
    match job {
        Job::Remove if to.trim().is_empty() => format!("Removed {faces} from {who}. They are now under Not named yet."),
        Job::Remove => format!("Moved {faces} from {who} to {}.", to.trim()),
        Job::Hide => format!("Hid {faces}."),
        Job::NotFace => format!("Marked {faces} as not a face."),
        Job::Confirm => format!("Confirmed {faces} as {who}."),
    }
}

impl PhotoMode {
    /// Sends `job` for `ids` in chunks; the selection closes and the faces leave the grid at
    /// once (the grid keeps its place), then the Undo bar.
    pub(in crate::home::photos) fn fix_faces(&mut self, ctx: &egui::Context, store: &Backend, c: &Card, job: Job, ids: Vec<i64>, name: &str) {
        if ids.is_empty() {
            return;
        }
        let count = self.alb.ppl.pages.count(ids.iter().copied());
        let parts = self.alb.ppl.pages.parts(&ids);
        let bodies = parts.iter().map(|p| if job == Job::Remove { remove_body("faces", json!(p), name) } else { json!({ "faces": p }) });
        self.press(ctx, store, c, job, name, None, bodies.collect());
        if let Some(p) = self.alb.ppl.fix.press.as_mut() {
            p.tiles = Some(count);
        }
        self.alb.ppl.fix.last = json!({"act": job.act(), "faces": ids, "chunks": parts.len(), "name": name.trim()});
        let ppl = &mut self.alb.ppl;
        ppl.selected.clear();
        ppl.picking = false;
        // The places in the grid change: a Shift+click starts anew.
        ppl.fix.anchor = None;
        ppl.faces.retain(|f| !ids.contains(&f.face));
        if job != Job::Confirm {
            // Shown at once: the counts drop by the faces taken out (the answer puts the true ones).
            let gone = count.files as u64;
            ppl.pages.lessen(&ids);
            for p in ppl.named.iter_mut().chain(ppl.groups.iter_mut()).filter(|p| p.id == c.id) {
                p.count = p.count.saturating_sub(gone);
            }
            if let Some(o) = self.alb.open.as_mut().filter(|o| o.id == c.id) {
                o.count = o.count.saturating_sub(gone);
            }
        }
        let ppl = &mut self.alb.ppl;
        if job == Job::Confirm {
            // Card 280: the "N to check" count drops at once (the person's answer follows).
            ppl.pages.confirmed(&ids);
        }
        ppl.pages.drop_faces(&ids);
        self.fix_bar(ctx, done_words_of(job, &count.words(), who_label(&c.name), name), UNDO_SECS);
    }

    /// "Sam isn't in these…": this person's faces in the selected pictures leave (the server
    /// finds them).
    fn fix_photos(&mut self, ctx: &egui::Context, store: &Backend, c: &Card, pics: Vec<String>, name: &str) {
        let bodies = pics.chunks(CHUNK).map(|p| remove_body("photos", json!(p), name)).collect();
        self.press(ctx, store, c, Job::Remove, name, Some(pics.len()), bodies);
        self.clear_selection();
        self.fix_bar(ctx, pics_words(pics.len(), who_label(&c.name), name), UNDO_SECS);
        self.alb.ppl.fix.last = json!({"act": "remove", "photos": pics, "name": name.trim()});
    }

    /// One press: every part gets a name of its own, so that Undo can be about exactly this.
    #[allow(clippy::too_many_arguments)]
    fn press(&mut self, ctx: &egui::Context, store: &Backend, c: &Card, job: Job, name: &str, pics: Option<usize>, bodies: Vec<Json>) {
        let fix = &mut self.alb.ppl.fix;
        fix.presses += 1;
        let no = fix.presses;
        let sends: Vec<String> = bodies.iter().map(|_| format!("{:013x}", crate::home::kanban_model::random_52_bits())).collect();
        fix.press = Some(Press {
            no,
            person: c.id.clone(),
            who: who_label(&c.name).to_string(),
            job,
            to: name.trim().to_string(),
            pics,
            sends: sends.clone(),
            ..Default::default()
        });
        let url = format!("api/photos/people/{}/{}", c.id, job.act());
        for (mut body, send) in bodies.into_iter().zip(sends) {
            body["send"] = json!(send);
            self.fix_post(ctx, store, &url, body, job.fail_words(), no);
        }
    }

    /// The bar about the last press, with Undo when that can still do something.
    fn fix_bar(&mut self, ctx: &egui::Context, words: String, secs: f64) {
        let fix = &mut self.alb.ppl.fix;
        let undo = fix.press.as_ref().is_some_and(|p| p.person.starts_with('p') && !p.undoing && (p.out > 0 || p.changed > 0));
        fix.note = Some((words, undo, ctx.input(|i| i.time) + secs));
    }

    /// Sends one part of press `no` (0: a press nobody shows any more).
    pub(super) fn fix_post(&mut self, ctx: &egui::Context, store: &Backend, url: &str, body: Json, what: &'static str, no: u64) {
        self.instant_begin();
        self.pick.note = None; // this fix's own message, with Undo, is the newest one
        self.pick.fresh = true;
        if let Some(p) = self.alb.ppl.fix.press.as_mut().filter(|p| p.no == no) {
            p.out += 1;
        }
        let asked = body["faces"].as_array().or(body["photos"].as_array()).map_or(0, Vec::len);
        let (inbox, ctx2, url2, body2) = (self.library_inbox.clone(), ctx.clone(), url.to_string(), body.clone());
        store.call(
            ctx,
            Method::Post,
            url,
            Some(body.to_string().into_bytes()),
            Box::new(move |a| {
                let retry = || Some((url2.clone(), body2.clone(), what));
                let a = match a {
                    Ok((200, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        let n = |k: &str| v[k].as_u64().map(|n| n as usize);
                        let changed = n("changed").or(v["faces"].as_array().map(Vec::len)).unwrap_or(asked);
                        Answer::Saved(v["id"].as_str().map(str::to_string), changed, n("left").unwrap_or(0), n("theirs").unwrap_or(0))
                    }
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        let why = v["error"].as_str().map_or(format!("The server said {s}."), str::to_string);
                        Answer::Refused(super::instant::failed_words(what, &why), if s >= 500 { retry() } else { None })
                    }
                    // Nobody knows whether it arrived. Sent again it is never done twice.
                    Err(e) => Answer::Refused(
                        format!("No answer while trying to {what}: {}. It may or may not be saved; Retry is safe.", e.trim().trim_end_matches('.')),
                        retry(),
                    ),
                };
                PhotoMode::push(&inbox, &ctx2, Got::Fixed(no, a));
            }),
        );
    }

    /// Part of press `no` answered: once all have, the bar says what the server really did.
    pub(in crate::home::photos) fn fix_answered(&mut self, ctx: &egui::Context, store: &Backend, no: u64, a: Answer) {
        let mut undoing = false;
        if let Some(p) = self.alb.ppl.fix.press.as_mut().filter(|p| p.no == no) {
            p.out = p.out.saturating_sub(1);
            undoing = p.undoing;
            match &a {
                Answer::Saved(_, changed, left, theirs) => {
                    (p.changed, p.left, p.theirs) = (p.changed + changed, p.left + left, p.theirs + theirs);
                }
                Answer::Refused(..) => p.refused = true,
            }
            if p.out == 0 && !p.undoing {
                let (words, all, some) = (p.words(), p.left == 0 && !p.refused, !p.refused || p.changed + p.left > 0);
                let showing = self.alb.ppl.fix.note.as_ref().map(|n| n.2);
                if !some {
                    // Refused: the message says so, and there is nothing to undo.
                    self.alb.ppl.fix.note = None;
                } else if let Some(until) = showing.filter(|_| all) {
                    // As it said already: its time runs on.
                    let secs = until - ctx.input(|i| i.time);
                    self.fix_bar(ctx, words, secs);
                } else if !all || showing.is_none() && self.alb.ppl.fix.retried {
                    self.fix_bar(ctx, words, UNDO_SECS);
                }
                self.alb.ppl.fix.retried = self.alb.ppl.fix.press.as_ref().is_some_and(|p| p.refused);
                if let Some(p) = self.alb.ppl.fix.press.as_mut() {
                    p.refused = false; // A Retry starts clean.
                }
            }
        }
        match a {
            Answer::Saved(id, ..) => self.people_settled(ctx, store, None, id, None),
            // Undo was pressed meanwhile: its own answer says how that went.
            Answer::Refused(..) if undoing => {
                let id = self.alb.open.as_ref().map(|c| c.id.clone());
                self.people_settled(ctx, store, None, id, None);
            }
            Answer::Refused(m, retry) => self.people_settled(ctx, store, Some(m), None, retry),
        }
    }

    /// Hide from the list or a person's menu left `n` faces that another account has named: said once, for
    /// all the people of one press together (each has its own answer).
    pub(in crate::home::photos) fn others_left(&mut self, ctx: &egui::Context, n: usize) {
        let now = ctx.input(|i| i.time);
        let before = self.alb.ppl.fix.others.filter(|o| now < o.1).map_or(0, |o| o.0);
        self.alb.ppl.fix.others = Some((before + n, now + OTHERS_SECS));
        self.say(ctx, theirs_words(before + n), None);
    }

    /// The Undo bar after a fix: Undo puts back what this press changed (the server knows what).
    pub(super) fn fix_note(&mut self, ctx: &egui::Context, store: &Backend) {
        // One message at a time: Photos' own ("Added 3 to Trip") or Home's ("Undone") first, then this one again.
        if self.pick.note.is_some() || self.pick.wait {
            return;
        }
        let Some((text, undo, until)) = self.alb.ppl.fix.note.clone() else { return };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text,
            action: undo.then(|| "Undo".to_string()),
            owner: "photos-people-fix".into(),
            until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked && undo {
            self.fix_undo(ctx, store);
        } else if out.closed || msg.is_none() {
            self.alb.ppl.fix.note = None;
        }
    }

    fn fix_undo(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(p) = self.alb.ppl.fix.press.as_mut() else { return };
        p.undoing = true;
        let (no, sends, changed) = (p.no, p.sends.clone(), p.changed);
        self.alb.ppl.fix.last = json!({"act": "undo", "parts": sends.len()});
        self.fix_bar(ctx, "Undoing…".into(), UNDOING_SECS);
        // A Retry of what is being undone would do nothing.
        if self.people_retry.as_ref().is_some_and(|(_, b, _)| sends.iter().any(|s| b["send"] == json!(s))) {
            (self.people_retry, self.error) = (None, None);
        }
        let (inbox, ctx2) = (self.library_inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Post,
            "api/photos/people/undo",
            Some(json!({ "sends": sends }).to_string().into_bytes()),
            Box::new(move |a| {
                let r = match a {
                    Ok((200, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        let n = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
                        // Fewer than the server said it changed: it lost its note of the rest.
                        let (back, left) = (n("back"), n("left"));
                        Ok(Undone { back, left, yes: n("yes"), lost: changed.saturating_sub(back + left) })
                    }
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        Err(v["error"].as_str().map_or(format!("The server said {s}."), str::to_string))
                    }
                    Err(e) => Err(e),
                };
                PhotoMode::push(&inbox, &ctx2, Got::FixUndone(no, r));
            }),
        );
    }

    /// The answer to Undo of press `no`: only now does the bar say how it went.
    pub(in crate::home::photos) fn fix_undone(&mut self, ctx: &egui::Context, store: &Backend, no: u64, r: Result<Undone, String>) {
        let press = self.alb.ppl.fix.press.as_ref().filter(|p| p.no == no);
        let words = undone_words(&r, press.map_or("this person", |p| &p.who));
        let plain = r.as_ref().is_ok_and(|u| u.left + u.lost == 0);
        match self.alb.ppl.fix.press.as_mut().filter(|p| p.no == no) {
            Some(p) => {
                // Not undone: Undo is offered again.
                p.undoing = r.is_ok();
                self.fix_bar(ctx, words, if plain { 4.0 } else { UNDO_SECS });
                if let (Err(_), Some(n)) = (&r, self.alb.ppl.fix.note.as_mut()) {
                    n.1 = true;
                }
            }
            // Another press has the bar now.
            None if !plain => self.error = Some(words),
            None => {}
        }
        // A list on its way is from before the Undo.
        self.alb.ppl.instant.outdate();
        let id = self.alb.open.as_ref().map(|c| c.id.clone());
        self.people_changed(ctx, store, id);
    }

    /// The Photos tab's extra row under More in the selection bar: "Sam isn't in these…". None
    /// when no person's page is open.
    pub(in crate::home::photos) fn not_in_these(&self) -> Option<String> {
        self.person_open().map(|c| format!("{} isn't in these…", who_label(&c.name)))
    }

    /// That row was clicked: the question is about the selected pictures.
    pub(in crate::home::photos) fn ask_not_in_these(&mut self) {
        let mut pics: Vec<String> = self.alb.selected.iter().cloned().collect();
        pics.sort();
        self.alb.ppl.fix.name.clear();
        self.alb.ppl.fix.photos = Some(pics);
    }

    /// "Not Sam…" (faces) or "Sam isn't in these…" (pictures): says where the faces go, with the
    /// optional "Who are they?" box; Remove sends it in chunks.
    pub(super) fn not_dialog(&mut self, ctx: &egui::Context, store: &Backend, c: &Card) {
        let faces = self.alb.ppl.confirm.clone();
        let pics = self.alb.ppl.fix.photos.clone();
        if faces.is_none() && pics.is_none() {
            return;
        }
        let who = who_label(&c.name).to_string();
        let count = faces.as_ref().map(|ids| self.alb.ppl.pages.count(ids.iter().copied())).unwrap_or_default();
        let title = match (&faces, &pics) {
            (Some(_), _) => format!("Take {} out of {who}'s page?", plural(count.faces as u64, "face", "faces")), // the copies: in the line below
            (None, Some(p)) => format!("Take {who}'s face out of {}?", plural(p.len() as u64, "picture", "pictures")),
            _ => unreachable!(),
        };
        let person = c.id.starts_with('p');
        let (mut close, mut yes, mut cancel) = (false, false, false);
        let mut name = std::mem::take(&mut self.alb.ppl.fix.name);
        house::dialog(ctx, "people_remove_confirm", 420.0, &title, Some(&mut close), |ui| {
            let body = match (&pics, person) {
                (Some(_), _) => format!("Only {who}'s face is removed. The pictures and anyone else in them stay."),
                (None, true) => {
                    "They will be moved to People > Not named yet, where you can name them later. The pictures stay in your library.".into()
                }
                (None, false) => "They will be taken out of this group.".into(),
            };
            house::note(ui, &body);
            if let Some(all) = count.counts_for() {
                ui.add_space(house::XS);
                house::note(ui, &all);
            }
            if person {
                ui.add_space(house::M);
                ui.label(egui::RichText::new("Or say who they are (optional)").size(house::NOTE).color(theme::text_dim()));
                let f = starbase_design::ui::text_field(ui, theme::look(), "people-not-name", &mut WindowField(&mut name), "Who are they?");
                house::target(ctx, "people:remove-name", f.rect);
            }
            ui.add_space(house::L);
            ui.horizontal(|ui| {
                let n = count.faces;
                let label = if n > 0 { format!("Remove {}", plural(n as u64, "face", "faces")) } else { "Remove".into() };
                let y = ui.add(house::primary(&label));
                house::target(ctx, "people:remove-yes", y.rect);
                yes = y.clicked();
                let no = ui.add(house::secondary("Cancel"));
                house::target(ctx, "people:remove-cancel", no.rect);
                cancel = no.clicked();
            });
        });
        if starbase_design::typing::escape_pressed(ctx) {
            close = true;
        }
        let name = if person { name } else { String::new() };
        if yes {
            self.alb.ppl.confirm = None;
            self.alb.ppl.fix.photos = None;
            match (faces, pics) {
                (Some(ids), _) => self.fix_faces(ctx, store, c, Job::Remove, ids, &name),
                (None, Some(p)) => self.fix_photos(ctx, store, c, p, &name),
                _ => {}
            }
        } else if close || cancel {
            self.alb.ppl.confirm = None;
            self.alb.ppl.fix.photos = None;
        } else {
            self.alb.ppl.fix.name = name;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(n: usize) -> Pages {
        let mut pg = Pages::default();
        pg.open("p1");
        let faces: Vec<Json> =
            (0..n.min(200)).map(|i| json!({"face": 1000 + i, "id": format!("pic{i}"), "v": "1", "box": [0.1, 0.1, 0.2, 0.2], "sure": i})).collect();
        let _ = pg.plan(0..200);
        pg.take_page(pg.generation, 0, Some(&json!({"total": n, "from": 0, "faces": faces, "version": "a"})));
        pg
    }

    #[test]
    fn faces_another_account_named_are_said_apart_from_changed_ones() {
        let p = |job, changed, left, theirs| Press { job, who: "Sam".into(), changed, left, theirs, ..Default::default() }.words();
        assert_eq!(p(Job::Hide, 0, 1, 1), "Nothing was changed. 1 was left as it is: someone else has named it.");
        assert_eq!(
            p(Job::Hide, 0, 3, 2),
            "Nothing was changed. 1 had changed meanwhile and was left alone. 2 were left as they are: someone else has named them."
        );
        assert_eq!(
            p(Job::Remove, 0, 2, 2),
            "Nothing was changed. 2 were left as they are: someone else has named them. To take out a wrong face, name this person first."
        );
        assert!(p(Job::Hide, 4, 2, 2).ends_with(" 2 were left as they are: someone else has named them."));
        assert_eq!(p(Job::Hide, 0, 2, 0), "Nothing was changed. 2 had changed meanwhile and were left alone.", "as before");
    }

    #[test]
    fn shift_click_takes_the_faces_between_either_way() {
        let pg = pages(150);
        assert_eq!(range_ids(&pg, 3, 6), vec![1003, 1004, 1005, 1006]);
        assert_eq!(range_ids(&pg, 6, 3), range_ids(&pg, 3, 6));
        // Places not here yet (past the held page) are skipped, never made up.
        assert_eq!(range_ids(&pg, 148, 400).len(), 2);
        assert_eq!(shown_ids(&pg, 10..13), vec![1010, 1011, 1012]);
    }

    #[test]
    fn the_selection_stays_while_the_grid_scrolls_away_and_back() {
        let mut pg = pages(150);
        let mut sel: std::collections::BTreeSet<i64> = range_ids(&pg, 0, 29).into_iter().collect();
        sel.extend(range_ids(&pg, 40, 41));
        assert_eq!(sel.len(), 32);
        // Scrolled far away: the held pages change, the selection (face ids) does not.
        let _ = pg.plan(10_000..10_200);
        pg.drop_faces(&[2000]);
        assert_eq!(sel.len(), 32);
        assert!(sel.contains(&1000) && sel.contains(&1029));
    }

    #[test]
    fn the_dialog_has_two_ways_empty_name_is_not_named_yet() {
        assert_eq!(remove_body("faces", json!([1, 2]), "  "), json!({"faces": [1, 2]}));
        assert_eq!(remove_body("faces", json!([1]), " Theo Brandt "), json!({"faces": [1], "move_to_name": "Theo Brandt"}));
        assert_eq!(remove_body("photos", json!(["a"]), ""), json!({"photos": ["a"]}));
        assert_eq!(done_words(Job::Remove, 3, "Mira", ""), "Removed 3 faces from Mira. They are now under Not named yet.");
        assert_eq!(done_words(Job::Remove, 1, "Mira", "Theo"), "Moved 1 face from Mira to Theo.");
        assert_eq!(done_words(Job::Hide, 2, "Mira", ""), "Hid 2 faces.");
        assert_eq!(done_words(Job::NotFace, 1, "Mira", ""), "Marked 1 face as not a face.");
    }

    #[test]
    fn undo_says_how_many_it_put_back_and_how_many_it_left() {
        let say = |back, left, yes, lost| undone_words(&Ok(Undone { back, left, yes, lost }), "Sam");
        assert_eq!(say(3, 0, 0, 0), "Undone.");
        assert_eq!(say(2, 1, 0, 0), "Undone for 2 faces. 1 face had changed since and was left alone.");
        assert_eq!(say(1, 4, 0, 0), "Undone for 1 face. 4 faces had changed since and were left alone.");
        assert_eq!(say(0, 0, 0, 0), "Undone.", "undone before it was done");
        assert_eq!(say(0, 0, 0, 3), "Nothing was undone: the server no longer knows that change.");
        assert_eq!(say(2, 0, 0, 3), "Undone for 2 faces. 3 faces couldn't be undone: the server no longer knows that change.");
        assert_eq!(say(0, 2, 0, 0), "Nothing was undone: those faces have changed since.");
        assert_eq!(say(0, 1, 1, 0), "Nothing was undone: only this Yes still says that it is Sam. \"Not Sam…\" takes the face out.");
        assert_eq!(
            say(1, 3, 2, 0),
            "Undone for 1 face. 1 face had changed since and was left alone. \
             2 faces left as they were: only this Yes still says that they are Sam. \"Not Sam…\" takes the faces out."
        );
        assert_eq!(undone_words(&Err("no connection".into()), "Sam"), "Couldn't undo: no connection.");
    }
}
