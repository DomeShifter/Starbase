//! Card 240 slice 3: fixing faces on a person's page. Shift+click takes every face between the
//! last clicked one and this one, "Select all shown" / "Select next 100" for big blocks (the
//! selection is a set of face ids, so it stays while the virtual grid scrolls, sorts and pages);
//! "Not Sam…" asks first, with an optional "Who are they?" name (empty = Not named yet, as
//! before; a name moves the faces there in one step); Hide and Not a face go at once. Every job
//! goes in chunks of at most [`CHUNK`] and ends with the shared message bar's Undo, which gives
//! the faces back (`POST people/ID/take`). On the Photos tab, selected pictures get "Sam isn't
//! in these…" (only this person's face leaves the pictures).

use std::sync::{Arc, Mutex};

use serde_json::{Value as Json, json};
use starbase_design::ui::{SelectionAction, plural, selection_bar};

use super::super::albums::Card;
use super::super::{Got, PhotoMode};
use super::faces::Pages;
use super::who_label;
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;

/// The server's most faces (or pictures) per call (`MAX_REMOVE`).
pub const CHUNK: usize = 500;
/// "Select next 100 from here".
pub const NEXT: usize = 100;
/// How long the Undo bar stays (seconds).
const UNDO_SECS: f64 = 30.0;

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
    /// The Undo bar: words, the person and faces to give back (None: no Undo), when it goes.
    pub note: Option<(String, Option<Undo>, f64)>,
    /// Faces the server says left (the Photos tab's job only knows pictures).
    pub gone: Arc<Mutex<Vec<i64>>>,
    /// Test hook: the last job sent (act, faces or pictures, chunks, the name given).
    pub last: Json,
    /// What Undo sends: `take` (faces back to the person) or `unconfirm`.
    pub undo_act: &'static str,
}

/// The faces from place `a` to place `b` (either way round) that are here, at most [`CHUNK`].
pub fn range_ids(pg: &Pages, a: usize, b: usize) -> Vec<i64> {
    let (lo, hi) = (a.min(b), a.max(b));
    (lo..=hi).filter_map(|i| pg.face(i).map(|f| f.face)).take(CHUNK).collect()
}

/// "Select next 100 from here": the next `n` faces here after place `from` (or from the top).
pub fn next_ids(pg: &Pages, from: Option<usize>, n: usize) -> Vec<i64> {
    let start = from.map_or(0, |i| i + 1);
    (start..pg.total).filter_map(|i| pg.face(i).map(|f| f.face)).take(n).collect()
}

/// "Select all shown": every face the grid holds in places `shown`.
pub fn shown_ids(pg: &Pages, shown: std::ops::Range<usize>) -> Vec<i64> {
    shown.filter_map(|i| pg.face(i).map(|f| f.face)).collect()
}

/// The remove call's body: with a name, the faces go straight to that person.
pub fn remove_body(key: &str, ids: Json, name: &str) -> Json {
    let n = name.trim();
    if n.is_empty() { json!({ key: ids }) } else { json!({ key: ids, "move_to_name": n }) }
}

/// What Undo gives back: the person's id and the faces.
pub type Undo = (String, Vec<i64>);

/// The Undo bar's words.
pub fn done_words(job: Job, n: usize, who: &str, to: &str) -> String {
    let faces = plural(n as u64, "face", "faces");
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
    pub(super) fn fix_faces(&mut self, ctx: &egui::Context, store: &Backend, c: &Card, job: Job, ids: Vec<i64>, name: &str) {
        if ids.is_empty() {
            return;
        }
        let url = format!("api/photos/people/{}/{}", c.id, job.act());
        let chunks: Vec<&[i64]> = ids.chunks(CHUNK).collect();
        for part in &chunks {
            let body = if job == Job::Remove { remove_body("faces", json!(part), name) } else { json!({ "faces": part }) };
            self.fix_post(ctx, store, &url, body, Some(job.fail_words()));
        }
        self.alb.ppl.fix.last = json!({"act": job.act(), "faces": ids, "chunks": chunks.len(), "name": name.trim()});
        let ppl = &mut self.alb.ppl;
        ppl.selected.clear();
        ppl.picking = false;
        ppl.faces.retain(|f| !ids.contains(&f.face));
        if job != Job::Confirm {
            // Shown at once: the counts drop by the faces taken out (the answer puts the true ones).
            let gone = ids.len() as u64;
            ppl.pages.lessen(ids.len());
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
        let undo = c.id.starts_with('p').then(|| (c.id.clone(), ids.clone()));
        ppl.fix.undo_act = if job == Job::Confirm { "unconfirm" } else { "take" };
        ppl.fix.note = Some((done_words(job, ids.len(), who_label(&c.name), name), undo, ctx.input(|i| i.time) + UNDO_SECS));
    }

    /// "Confirm all N": every face still to check is confirmed (the server finds them; its answer names them, for Undo).
    pub(super) fn confirm_all(&mut self, ctx: &egui::Context, store: &Backend, c: &Card) {
        self.alb.ppl.fix.gone.lock().map(|mut g| g.clear()).ok();
        let n = self.alb.ppl.pages.to_check;
        self.fix_post(ctx, store, &format!("api/photos/people/{}/confirm", c.id), json!({"all": true}), Some("confirm those faces"));
        let ppl = &mut self.alb.ppl;
        ppl.fix.last = json!({"act": "confirm", "all": true});
        ppl.selected.clear();
        ppl.picking = false;
        ppl.pages.confirmed_all();
        let undo = c.id.starts_with('p').then(|| (c.id.clone(), Vec::new()));
        ppl.fix.undo_act = "unconfirm";
        ppl.fix.note = Some((done_words(Job::Confirm, n, who_label(&c.name), ""), undo, ctx.input(|i| i.time) + UNDO_SECS));
    }

    /// "Sam isn't in these…": this person's faces in the selected pictures leave (the server
    /// finds them; its answer names them, for Undo).
    fn fix_photos(&mut self, ctx: &egui::Context, store: &Backend, c: &Card, pics: Vec<String>, name: &str) {
        self.alb.ppl.fix.gone.lock().map(|mut g| g.clear()).ok();
        let url = format!("api/photos/people/{}/remove", c.id);
        for part in pics.chunks(CHUNK) {
            self.fix_post(ctx, store, &url, remove_body("photos", json!(part), name), Some("take them out"));
        }
        self.alb.ppl.fix.last = json!({"act": "remove", "photos": pics, "name": name.trim()});
        self.alb.selected.clear();
        let who = who_label(&c.name);
        let words = if name.trim().is_empty() {
            format!("Took {who} out of {}.", plural(pics.len() as u64, "picture", "pictures"))
        } else {
            format!("Moved {who}'s face in {} to {}.", plural(pics.len() as u64, "picture", "pictures"), name.trim())
        };
        let undo = c.id.starts_with('p').then(|| (c.id.clone(), Vec::new()));
        self.alb.ppl.fix.note = Some((words, undo, ctx.input(|i| i.time) + UNDO_SECS));
    }

    /// A fixing call: its answer's faces are kept for Undo; then the page reads itself again.
    fn fix_post(&mut self, ctx: &egui::Context, store: &Backend, url: &str, body: Json, what: Option<&'static str>) {
        if what.is_some() {
            self.instant_begin();
        }
        let (inbox, ctx2, gone, url2, body2) =
            (self.library_inbox.clone(), ctx.clone(), self.alb.ppl.fix.gone.clone(), url.to_string(), body.clone());
        store.call(
            ctx,
            Method::Post,
            url,
            Some(body.to_string().into_bytes()),
            Box::new(move |a| {
                let g = match a {
                    Ok((200, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        if let (Ok(mut g), Some(f)) = (gone.lock(), v["faces"].as_array()) {
                            g.extend(f.iter().filter_map(Json::as_i64));
                        }
                        Got::PersonIs(v["id"].as_str().map(str::to_string))
                    }
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        PhotoMode::refused(
                            what,
                            v["error"].as_str().map_or(format!("The server said {s}."), str::to_string),
                            (s >= 500).then_some((url2.as_str(), &body2)),
                        )
                    }
                    Err(e) => PhotoMode::refused(what, e, Some((url2.as_str(), &body2))),
                };
                PhotoMode::push(&inbox, &ctx2, g);
            }),
        );
    }

    /// The Undo bar after a fix: Undo gives every face back to the person.
    pub(super) fn fix_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some((text, undo, until)) = self.alb.ppl.fix.note.clone() else { return };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text,
            action: undo.as_ref().map(|_| "Undo".to_string()),
            owner: "photos-people-fix".into(),
            until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked
            && let Some((person, mut ids)) = undo
        {
            if ids.is_empty() {
                ids = self.alb.ppl.fix.gone.lock().map(|g| g.clone()).unwrap_or_default();
            }
            for part in ids.chunks(CHUNK) {
                self.fix_post(ctx, store, &format!("api/photos/people/{person}/{}", self.alb.ppl.fix.undo_act), json!({ "faces": part }), None);
            }
            self.alb.ppl.fix.last = json!({"act": self.alb.ppl.fix.undo_act, "faces": ids});
            self.alb.ppl.pages.open(&person);
            self.alb.ppl.fix.note = Some(("Undone.".into(), None, ctx.input(|i| i.time) + 4.0));
        } else if out.closed || msg.is_none() {
            self.alb.ppl.fix.note = None;
        }
    }

    /// The Photos tab's bar while pictures are selected: "2 pictures selected · Sam isn't in
    /// these… · Cancel".
    pub(super) fn photos_fix_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, c: &Card) {
        let n = self.alb.selected.len();
        if n == 0 {
            return;
        }
        let not = format!("{} isn't in these…", who_label(&c.name));
        let acts = [SelectionAction::main(&not, true), SelectionAction::plain("Cancel", true)];
        let (bar, b) = selection_bar(ui, theme::look(), &plural(n as u64, "picture selected", "pictures selected"), &acts);
        house::target(ctx, "people:photos-bar", bar.rect);
        house::target(ctx, "people:photos-not", b[0].rect);
        house::target(ctx, "people:photos-cancel", b[1].rect);
        if b[0].clicked() {
            let mut pics: Vec<String> = self.alb.selected.iter().cloned().collect();
            pics.sort();
            self.alb.ppl.fix.name.clear();
            self.alb.ppl.fix.photos = Some(pics);
        } else if b[1].clicked() {
            self.alb.selected.clear();
        }
        ui.add_space(house::S);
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
        let title = match (&faces, &pics) {
            (Some(ids), _) => format!("Take {} out of {who}'s page?", plural(ids.len() as u64, "face", "faces")),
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
            if person {
                ui.add_space(house::M);
                ui.label(egui::RichText::new("Or say who they are (optional)").size(house::NOTE).color(theme::text_dim()));
                let f = starbase_design::ui::text_field(ui, theme::look(), "people-not-name", &mut name, "Who are they?");
                house::target(ctx, "people:remove-name", f.rect);
            }
            ui.add_space(house::L);
            ui.horizontal(|ui| {
                let n = faces.as_ref().map_or(0, Vec::len);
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
    fn shift_click_takes_the_faces_between_either_way_and_next_100_starts_after() {
        let pg = pages(150);
        assert_eq!(range_ids(&pg, 3, 6), vec![1003, 1004, 1005, 1006]);
        assert_eq!(range_ids(&pg, 6, 3), range_ids(&pg, 3, 6));
        // Places not here yet (past the held page) are skipped, never made up.
        assert_eq!(range_ids(&pg, 148, 400).len(), 2);
        assert_eq!(next_ids(&pg, Some(9), NEXT).first(), Some(&1010));
        assert_eq!(next_ids(&pg, Some(9), NEXT).len(), NEXT);
        assert_eq!(next_ids(&pg, None, 3), vec![1000, 1001, 1002]);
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
}
