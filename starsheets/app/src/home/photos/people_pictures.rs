//! Card 607: a person's page is also a place to find pictures and do things with them. The Photos
//! tab has All photos' own selection bar (pick.rs); on the Faces tab "Their pictures" offers the
//! same actions for the pictures the ticked faces are in. After pictures were binned or put back
//! the open page is read again, so its tiles and counts are the server's.
//!
//! No "Move to bin" for faces: when the same picture is there twice, a face names only one of the
//! files (the first the server finds, which may be somebody else's). The Photos tab shows both.

use std::collections::{BTreeSet, HashSet};

use serde_json::{Value as Json, json};
use starbase_design::ui::plural;

use super::super::albums::{Card, Tab};
use super::super::pick::{Act, sel_rows};
use super::super::{Got, PASTE_RELIST_FOR, PhotoMode, Pic, RELIST};
use super::{FaceCard, menu_row_at};
use crate::house;
use crate::store::{Backend, Method};

/// The page's own read counts as lost after this long (s), and the next one may go out.
const READ_LOST: f64 = 10.0;

/// The pictures the `ticked` faces are in, in the order of `pics` (two faces in one picture: that
/// picture once). None unless every one of them is known and listed: never a part of them.
pub(super) fn pictures_of(faces: &[FaceCard], ticked: &BTreeSet<i64>, pics: &[Pic]) -> Option<Vec<String>> {
    let known: Vec<&FaceCard> = faces.iter().filter(|f| ticked.contains(&f.face)).collect();
    let ids: HashSet<&str> = known.iter().map(|f| f.id.as_str()).collect();
    let out: Vec<String> = pics.iter().filter(|p| ids.contains(p.id.as_str())).map(|p| p.id.clone()).collect();
    (!out.is_empty() && known.len() == ticked.len() && out.len() == ids.len()).then_some(out)
}

/// What the page shows of an answer: a read that says the same changes nothing on screen.
pub(super) fn person_sum(v: &Json) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for k in ["name", "version", "faces_total", "photos_total", "to_check"] {
        v[k].to_string().hash(&mut h);
    }
    for p in v["photos"].as_array().into_iter().flatten() {
        (p["id"].as_str(), p["v"].as_str(), p["starred"].as_bool()).hash(&mut h);
    }
    h.finish()
}

impl PhotoMode {
    /// The person (or group) whose page is open.
    pub(in crate::home) fn person_open(&self) -> Option<&Card> {
        self.alb.open.as_ref().filter(|_| self.alb.tab == Tab::People)
    }

    /// What was picked on a person's page belongs to that page: ticked pictures and faces, a question
    /// about them, and where a Shift-click would start.
    pub(super) fn drop_choices(&mut self) {
        self.clear_selection();
        self.alb.ppl.selected.clear();
        self.alb.ppl.confirm = None;
        self.alb.ppl.fix.photos = None;
        self.alb.ppl.fix.anchor = None;
    }

    /// The Faces tab's "Their pictures" menu, under its button in the selection bar.
    pub(super) fn pictures_menu(&mut self, ctx: &egui::Context, store: &Backend, button: &egui::Response) {
        let mut chosen = None;
        egui::Popup::menu(button).show(|ui| {
            house::menu(ui, 220.0);
            let Some(ids) = pictures_of(&self.alb.ppl.faces, &self.alb.ppl.selected, &self.pics) else {
                house::note(ui, "Not all of these pictures are on the Photos tab now. Clear the search, or try again in a moment.");
                return;
            };
            house::caps(ui, &plural(ids.len() as u64, "picture", "pictures"));
            for (act, icon, label, _) in sel_rows(false) {
                if matches!(act, Act::AddTo | Act::Favourite | Act::Download | Act::Share)
                    && menu_row_at(ui, ctx, icon, label, &format!("people:pics-{}", label.to_lowercase().replace(' ', "-")))
                {
                    chosen = Some((act, ids.clone()));
                }
            }
        });
        if let Some((act, ids)) = chosen {
            self.act(ctx, store, act, ids, None);
        }
    }

    /// Pictures `ids` (`n` of them listed here) went to the bin from this person's page: its counts
    /// and faces follow at once; the page is read again once the server has answered.
    pub(in crate::home::photos) fn person_lost(&mut self, ids: &[String], n: usize) {
        let Some(key) = self.person_open().map(|c| c.id.clone()) else { return };
        // A read on its way still has them.
        self.alb.ppl.instant.outdate();
        self.relist_until = 0.0;
        let (ids, left): (HashSet<&String>, HashSet<&str>) = (ids.iter().collect(), self.shell.full.iter().filter_map(|p| p.v.as_deref()).collect());
        let ppl = &mut self.alb.ppl;
        // A second copy of the picture still listed keeps its faces.
        let gone: BTreeSet<i64> = ppl.faces.iter().filter(|f| ids.contains(&f.id) && !left.contains(f.v.as_str())).map(|f| f.face).collect();
        ppl.faces.retain(|f| !gone.contains(&f.face));
        ppl.selected.retain(|f| !gone.contains(f));
        ppl.pages.drop_faces(&gone.iter().copied().collect::<Vec<_>>());
        ppl.pages.lessen(gone.len());
        ppl.pages.photos_total = ppl.pages.photos_total.saturating_sub(n);
        for c in ppl.named.iter_mut().chain(ppl.groups.iter_mut()).chain(self.alb.open.as_mut()).filter(|c| c.id == key) {
            c.count = c.count.saturating_sub(n as u64);
        }
        // The bin's own message (with Undo) is the newest one.
        ppl.fix.note = None;
    }

    /// Files were binned or put back: the open person's page is read again, and with `a_while` a few
    /// times more (the server finds what came back some seconds later). False: no such page is open.
    pub(in crate::home) fn person_files_changed(&mut self, ctx: &egui::Context, store: &Backend, a_while: bool) -> bool {
        let Some(key) = self.person_open().map(|c| c.id.clone()) else { return false };
        if a_while {
            self.relist_until = ctx.input(|i| i.time) + PASTE_RELIST_FOR;
        }
        self.alb.ppl.instant.outdate();
        self.alb.ppl.asked = false;
        self.person_read(ctx, store, key, false);
        true
    }

    /// Each frame: the reads that follow [`Self::person_files_changed`].
    pub(in crate::home::photos) fn person_poll(&mut self, ctx: &egui::Context, store: &Backend, now: f64) {
        let free = !self.alb.ppl.instant.busy() && self.alb.ppl.read_at.is_none_or(|t| now - t > READ_LOST);
        if now < self.relist_until
            && now - self.listed_at.0 > RELIST
            && free
            && let Some(key) = self.person_open().map(|c| c.id.clone())
        {
            self.person_read(ctx, store, key, true);
        }
    }

    fn person_read(&mut self, ctx: &egui::Context, store: &Backend, key: String, poll: bool) {
        let now = ctx.input(|i| i.time);
        self.listed_at.0 = now;
        self.alb.ppl.read_at = Some(now);
        let (sent, inbox, ctx2) = (self.alb.ppl.instant.era(), self.library_inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            &format!("api/photos/people/{key}"),
            None,
            Box::new(move |a| {
                let r = match a {
                    Ok((200, b)) => serde_json::from_slice::<Json>(&b).map_err(|_| "The server's answer couldn't be read.".to_string()),
                    // Whether that is an empty page depends on what is on it: see take_person_again.
                    Ok((404, b)) => Ok(json!({"none": super::super::said(&serde_json::from_slice(&b).unwrap_or_default(), 404)})),
                    Ok((s, b)) => Err(super::super::said(&serde_json::from_slice(&b).unwrap_or_default(), s)),
                    Err(e) => Err(e),
                };
                PhotoMode::push(&inbox, &ctx2, Got::PeopleRead(sent, Box::new(Got::PersonAgain(key, poll, r))));
            }),
        );
    }

    /// The answer to [`Self::person_read`]. One that can't be read changes nothing on the page; so does "no
    /// such person" while pictures are listed here.
    pub(in crate::home::photos) fn take_person_again(&mut self, key: &str, poll: bool, r: Result<Json, String>) {
        self.alb.ppl.read_at = None;
        // Late, about somebody whose page is no longer open: not even its error belongs here.
        if self.person_open().is_none_or(|c| c.id != key) {
            return;
        }
        let r = r.and_then(|v| match v["none"].as_str() {
            // Their last picture is in the bin: the page stays open, empty, for Undo.
            Some(_) if self.alb.ppl.pages.photos_total == 0 => Ok(json!({"faces": [], "photos": []})),
            // Pictures are still listed here: "no such person" doesn't mean they are gone.
            Some(e) => Err(e.to_string()),
            None => Ok(v),
        });
        match r {
            Ok(v) if poll && person_sum(&v) == self.alb.ppl.sum => {}
            Ok(v) => {
                // The People list's numbers follow too.
                self.alb.ppl.asked &= !poll;
                self.take_opened(Tab::People, key, &v);
            }
            Err(e) if !poll => self.error = Some(e),
            Err(_) => {}
        }
    }
}
