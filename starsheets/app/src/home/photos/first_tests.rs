//! Card 312 S3: the first page of a listing shows before the whole list. A fake store holds each
//! GET until the test answers it; the real grid is drawn by egui (no browser, no GPU).
use super::*;
use crate::store::{Done, Store};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Held {
    calls: RefCell<Vec<(String, Option<Done>)>>,
}

impl Held {
    fn urls(&self) -> Vec<String> {
        self.calls.borrow().iter().map(|c| c.0.clone()).collect()
    }
    fn index(&self, part: &str) -> Option<usize> {
        self.calls.borrow().iter().position(|c| c.0.contains(part) && c.1.is_some())
    }
    fn answer(&self, n: usize, status: u16, body: &Json) {
        let done = self.calls.borrow_mut()[n].1.take().expect("already answered");
        done(Ok((status, serde_json::to_vec(body).unwrap())));
    }
}

impl Store for Held {
    fn call(&self, _: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, done: Done) {
        if url.starts_with("api/files/uploads") {
            return; // the upload list (card 193) is not a photo call: the tests count photo calls
        }
        self.calls.borrow_mut().push((url.to_string(), Some(done)));
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
    fn has_photos(&self) -> bool {
        true
    }
}

struct Rig {
    ctx: egui::Context,
    store: Backend,
    held: Rc<Held>,
    pm: PhotoMode,
    t: f64,
    open: Option<String>,
}

impl Rig {
    fn new() -> Rig {
        let held = Rc::new(Held::default());
        let pm = PhotoMode { on: true, ..Default::default() };
        let mut r = Rig { ctx: egui::Context::default(), store: Backend(held.clone()), held, pm, t: 10.0, open: None };
        r.frame(); // the clock starts: a listing asked for now is stamped 10 s, not 0
        r
    }

    fn frame(&mut self) {
        self.t += 0.016;
        self.step(0.0);
    }

    fn step(&mut self, dt: f64) {
        self.t += dt;
        let input = egui::RawInput {
            time: Some(self.t),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0))),
            ..Default::default()
        };
        let (pm, store, open) = (&mut self.pm, &self.store, &self.open);
        let mut out = self.ctx.run_ui(input, |ui| {
            pm.logic(&ui.ctx().clone(), store, open.clone());
            pm.grid(ui, store);
        });
        out.textures_delta.clear();
    }
}

/// Rows `ids`, newest first, one every 6 hours (a few pictures a day).
fn rows(ids: impl Iterator<Item = usize>) -> Vec<Json> {
    ids.map(|i| {
        serde_json::json!({
            "id": format!("p{i:04}"), "name": format!("p{i:04}.jpg"), "folder": "ann/Trip", "state": "ready", "v": "abc",
            "modified": 1_700_000_000_i64 - i as i64 * 21_600, "width": 300, "height": 200, "media": "image/jpeg",
        })
    })
    .collect()
}

fn page(rows: Vec<Json>, total: usize, partial: bool) -> Json {
    let mut v = serde_json::json!({"photos": rows, "enabled": true, "can_enable": false, "can_disable": false, "waiting": 0});
    if partial {
        v["partial"] = true.into();
        v["total"] = total.into();
    }
    v
}

/// The library asks for 200 first; those rows show at once; the whole list is asked for next,
/// without `first`, and replaces them. The tree's counts (`counts=1`) wait for 2 s.
#[test]
fn the_first_page_shows_then_the_whole_list_replaces_it() {
    let mut r = Rig::new();
    r.pm.shell.scope = shell::Scope::Folder;
    r.pm.list(&r.ctx.clone(), &r.store, "ann/Trip");
    let urls = r.held.urls();
    assert_eq!(urls.len(), 1, "{urls:?}");
    assert!(urls[0].starts_with("api/photos?folder=ann%2FTrip") && urls[0].ends_with("&first=200"), "{urls:?}");
    r.held.answer(0, 200, &page(rows(0..200), 450, true));
    r.frame();
    assert_eq!(r.pm.pics.len(), 200, "the first page is on screen before the whole list");
    assert!(r.pm.partial);
    let rest: Vec<String> = r.held.urls().into_iter().filter(|u| u.starts_with("api/photos?folder")).collect();
    assert_eq!(rest.len(), 2, "the whole list is asked for next: {rest:?}");
    assert!(!rest[1].contains("first="), "{rest:?}");
    r.held.answer(1, 200, &page(rows(0..450), 450, false));
    r.frame();
    assert_eq!((r.pm.pics.len(), r.pm.partial), (450, false));
    // The counts come 2 s after the first page (no 50 previews yet), not before.
    assert!(r.held.index("counts=1").is_none(), "{:?}", r.held.urls());
    r.step(2.5);
    let c = r.held.index("api/photos?counts=1").expect("counts asked after 2 s");
    r.held.answer(c, 200, &serde_json::json!({"folders": {"ann/Trip": 450}, "favourites": 3, "total": 450}));
    r.frame();
    assert_eq!(r.pm.counts.as_ref().and_then(|c| c.get("ann/Trip")), Some(&450));
    assert!(r.held.urls().iter().all(|u| !u.contains("all=1")), "no second whole-library listing for the counts: {:?}", r.held.urls());
}

/// A small folder: the first page is the whole list; nothing more is asked.
#[test]
fn a_page_that_is_the_whole_list_asks_for_nothing_more() {
    let mut r = Rig::new();
    r.pm.shell.scope = shell::Scope::Folder;
    r.pm.list(&r.ctx.clone(), &r.store, "ann/Trip");
    r.held.answer(0, 200, &page(rows(0..30), 30, false));
    r.frame();
    assert_eq!((r.pm.pics.len(), r.pm.partial), (30, false));
    assert_eq!(r.held.urls().iter().filter(|u| u.starts_with("api/photos?folder")).count(), 1);
}

/// The whole list fails after the first page: the 200 rows stay, the error line shows, no crash;
/// the next relist asks for the whole list again (without `first`).
#[test]
fn a_failed_whole_list_keeps_the_first_page_and_shows_the_error() {
    let mut r = Rig::new();
    r.pm.shell.scope = shell::Scope::Folder;
    r.pm.enabled = Some(true);
    r.pm.list(&r.ctx.clone(), &r.store, "ann/Trip");
    r.held.answer(0, 200, &page(rows(0..200), 450, true));
    r.frame();
    r.held.answer(1, 500, &serde_json::json!({"error": "server error"}));
    r.frame();
    assert_eq!(r.pm.pics.len(), 200, "the first page stays");
    assert!(r.pm.error.is_some(), "the usual error line shows");
    assert!(!r.pm.loading);
    r.pm.folder = Some("ann/Trip".into());
    r.open = Some("ann/Trip".into());
    r.step(4.0);
    let again: Vec<String> = r.held.urls().into_iter().filter(|u| u.starts_with("api/photos?folder")).collect();
    assert_eq!(again.len(), 3, "relisted: {again:?}");
    assert!(!again[2].contains("first="), "{again:?}");
}

/// The tile at the top-left of the screen is the same before and after the whole list lands, even
/// when a picture above it was deleted between the two requests.
#[test]
fn the_top_left_tile_stays_put_when_the_whole_list_lands() {
    let mut r = Rig::new();
    r.pm.list(&r.ctx.clone(), &r.store, "");
    let first = r.held.urls();
    assert!(first[0].starts_with("api/photos?all=1") && first[0].ends_with("&first=200"), "{first:?}");
    r.held.answer(0, 200, &page(rows(0..200), 450, true));
    r.frame();
    r.frame();
    r.pm.dated.scroll_to = Some(3000.0);
    r.frame();
    r.frame();
    let (id, delta) = r.pm.top_left().expect("dated grid is drawn");
    assert!(r.pm.dated.offset > 2000.0, "scrolled: {}", r.pm.dated.offset);
    // p0003 (above the viewed place) was deleted before the whole list was answered.
    let mut all = rows(0..450);
    all.retain(|p| p["id"] != "p0003");
    r.held.answer(1, 200, &page(all, 450, false));
    r.frame();
    r.frame();
    r.frame();
    assert_eq!(r.pm.pics.len(), 449);
    let (id2, delta2) = r.pm.top_left().expect("still drawn");
    assert_eq!(id2, id, "same tile at the top-left");
    assert!((delta2 - delta).abs() < 2.0, "same place: {delta} -> {delta2}");
    assert!(r.pm.pics.iter().all(|p| p.id != "p0003"), "the deleted picture is gone");
}

/// Review #6: Select all while only the first page is shown selects the WHOLE list once it lands.
#[test]
fn select_all_during_the_first_page_selects_the_full_set_when_the_list_lands() {
    let mut r = Rig::new();
    r.pm.shell.scope = shell::Scope::Folder;
    r.pm.list(&r.ctx.clone(), &r.store, "ann/Trip");
    r.held.answer(0, 200, &page(rows(0..200), 450, true));
    r.frame();
    assert!(r.pm.partial);
    r.pm.select_all();
    assert!(r.pm.alb.selected.is_empty(), "not a half answer: only 200 of 450 are here");
    assert!(r.pm.select_all_pending);
    r.held.answer(1, 200, &page(rows(0..450), 450, false));
    r.frame();
    assert_eq!(r.pm.alb.selected.len(), 450, "the full set");
    assert!(!r.pm.select_all_pending);
}

/// Review #7: the open viewer stays on the same picture (by id) when the whole list replaces the
/// first page, even though a picture above it was deleted in between.
#[test]
fn the_open_viewer_stays_on_the_same_picture_when_the_whole_list_lands() {
    let mut r = Rig::new();
    r.pm.shell.scope = shell::Scope::Folder;
    r.pm.list(&r.ctx.clone(), &r.store, "ann/Trip");
    r.held.answer(0, 200, &page(rows(0..200), 450, true));
    r.frame();
    let at = r.pm.pics.iter().position(|p| p.id == "p0007").unwrap();
    r.pm.viewer = Some(Viewer::new(at, r.pm.pics.len()));
    let shown = |r: &Rig| r.pm.viewer.as_ref().and_then(|w| w.order.get(w.pos).and_then(|&i| r.pm.pics.get(i)).map(|p| p.id.clone()));
    assert_eq!(shown(&r).as_deref(), Some("p0007"));
    let mut all = rows(0..450);
    all.retain(|p| p["id"] != "p0003");
    r.held.answer(1, 200, &page(all, 450, false));
    r.frame();
    assert_eq!(r.pm.pics.len(), 449);
    assert_eq!(shown(&r).as_deref(), Some("p0007"), "same picture, new place in the list");
}
