//! "This is also…" (card 182 step 2): say that two People entries are the same person, even when
//! Photos never suggested it. A picker shows every other person and not-named group as faces,
//! most alike first (`GET api/photos/people/ID/alike`), with a name search; Merge asks first with
//! words that say exactly what happens, then the shared message bar offers Undo
//! (`POST api/photos/people/merge`, `POST api/photos/people/merges/ID/undo`).
//!
//! The named one always wins: picking Sam on a not-named group's page joins the group into Sam;
//! otherwise the pick joins the page's (or right-clicked card's) entry.

use egui::{Sense, Ui, vec2};
use serde_json::{Value as Json, json};

use super::super::albums::{self, Card};
use super::super::{Got, PhotoMode};
use super::{one_line, pictures};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;

/// How long the "Merged … · Undo" bar stays (seconds).
const NOTE_SECS: f64 = 10.0;
/// A picker tile: width, face (narrow face), the name and count lines.
const TILE_W: f32 = 96.0;
const TILE_FACE: f32 = 64.0;
const TILE_FACE_NARROW: f32 = 48.0;
const LINE: f32 = 16.0;
/// The picker's width (dialog M) and its confirm's (dialog S); at 640 the window less 16.
const PICKER_W: f32 = 600.0;
const CONFIRM_W: f32 = 460.0;
/// Below this window width the picker drops its help line and uses the small faces.
const NARROW: f32 = 760.0;

/// The picker, its confirm and the Undo bar.
#[derive(Default)]
pub(in crate::home) struct Merge {
    /// The entry "This is also…" was pressed for (its page, or a card's right-click).
    pub from: Option<Card>,
    pub query: String,
    /// Every other entry, most alike first; None while it loads.
    pub alike: Option<Vec<Card>>,
    /// The picked entry's id; the confirm shows while `confirm` is set.
    pub picked: Option<String>,
    pub confirm: bool,
    pub note: Option<Note>,
}

/// A join question's answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Answer {
    None,
    Go,
    /// Cancel (picker: back to it) or Keep separate (naming).
    Alt,
    Close,
}

/// The message bar after a merge ("Merged 14 pictures into Sam · Undo") or an undo.
pub(in crate::home) struct Note {
    pub text: String,
    /// The merge record to undo (None: no Undo button).
    pub merge: Option<i64>,
    pub until: f64,
}

impl Merge {
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let (people, groups) = self.alike.as_deref().map(|a| filter(a, &self.query)).unwrap_or_default();
        let tiles: Vec<Json> = people.iter().chain(&groups).map(|c| json!({"id": c.id, "name": c.name, "count": c.count})).collect();
        json!({
            "open": self.from.is_some(),
            "from": self.from.as_ref().map(|c| c.id.clone()),
            "query": self.query,
            "loading": self.from.is_some() && self.alike.is_none(),
            "tiles": tiles,
            "people_tiles": people.len(),
            "picked": self.picked,
            "can_merge": self.picked.is_some(),
            "confirm": self.confirm,
            "note": self.note.as_ref().map(|n| n.text.clone()),
            "note_undo": self.note.as_ref().is_some_and(|n| n.merge.is_some()),
        })
    }

    fn close(&mut self) {
        self.from = None;
        self.alike = None;
        self.picked = None;
        self.confirm = false;
        self.query.clear();
    }
}

fn named(c: &Card) -> bool {
    !c.name.trim().is_empty()
}

/// The picker's two lists for `query`, in the server's order (most alike first): the named
/// people whose name holds the query (any case), then the not-named entries, which hide while a
/// query is typed (they have no name to match).
pub(super) fn filter<'a>(alike: &'a [Card], query: &str) -> (Vec<&'a Card>, Vec<&'a Card>) {
    let q = query.trim().to_lowercase();
    let people = alike.iter().filter(|c| named(c) && c.name.to_lowercase().contains(&q)).collect();
    let groups = if q.is_empty() { alike.iter().filter(|c| !named(c)).collect() } else { Vec::new() };
    (people, groups)
}

/// Which way a merge goes: (moved, kept). The named one wins; otherwise the pick joins `from`.
pub(super) fn direction<'a>(from: &'a Card, pick: &'a Card) -> (&'a Card, &'a Card) {
    if !named(from) && named(pick) { (from, pick) } else { (pick, from) }
}

/// The picker's title: "Who else is Sam?" or, for a not-named group, "Who else is this person?".
pub(super) fn picker_title(from: &Card) -> String {
    if named(from) { format!("Who else is {}?", from.name) } else { "Who else is this person?".into() }
}

/// The picker's footer: what is picked and its size.
pub(super) fn picked_line(pick: Option<&Card>) -> String {
    match pick {
        Some(c) if named(c) => format!("Picked: {} · {}", c.name, pictures(c.count)),
        Some(c) => format!("Picked: Not named yet · {}", pictures(c.count)),
        None => "Pick who it is".into(),
    }
}

/// The confirm's title and words for joining `moved` into `kept`.
pub(super) fn confirm_words(moved: &Card, kept: &Card) -> (String, String) {
    let into = if named(kept) { kept.name.clone() } else { "this group".into() };
    let title = if named(kept) { format!("Merge into {into}?") } else { "Merge into one?".into() };
    let body = if named(moved) {
        format!("Join {}'s {} into {into}? The name {} goes. You can undo this.", moved.name, pictures(moved.count), moved.name)
    } else if named(kept) {
        format!("Join {} of this not-named group into {into}? You can undo this.", pictures(moved.count))
    } else {
        format!("Join {} of the other not-named group into this one? You can undo this.", pictures(moved.count))
    };
    (title, body)
}

/// The message bar's words after joining `moved` into `kept`.
pub(super) fn merged_words(moved: &Card, kept: &Card) -> String {
    let into = if named(kept) { kept.name.as_str() } else { "one group" };
    format!("Merged {} into {into}", pictures(moved.count))
}

impl PhotoMode {
    /// "This is also…" pressed for `c`: open the picker and ask for the entries most like it.
    pub(super) fn merge_open(&mut self, ctx: &egui::Context, store: &Backend, c: &Card) {
        let m = &mut self.alb.ppl.merge;
        m.close();
        m.from = Some(c.clone());
        let id = c.id.clone();
        albums::get(ctx, store, &self.library_inbox, &format!("api/photos/people/{id}/alike"), move |v| Got::Alike(id, v));
    }

    pub(in crate::home) fn take_alike(&mut self, id: &str, v: &Json) {
        let m = &mut self.alb.ppl.merge;
        if m.from.as_ref().is_some_and(|c| c.id == id) {
            m.alike = Some(albums::cards(&json!({ "a": v }), "a").into_iter().filter(|c| c.id != id).collect());
        }
    }

    /// The merge answered: the Undo bar, then the list (and the opened page, now the kept one).
    pub(in crate::home) fn merged(&mut self, ctx: &egui::Context, store: &Backend, v: &Json, words: String, name: String) {
        let merge = v["merge"].as_i64().or_else(|| v["merge"].as_str().and_then(|s| s.parse().ok()));
        let until = ctx.input(|i| i.time) + NOTE_SECS;
        self.alb.ppl.merge.note = Some(Note { text: words, merge, until });
        let person = v["person"].as_str().map(str::to_string);
        if let Some(op) = self.alb.open.as_mut()
            && op.name.is_empty()
        {
            op.name = name;
        }
        let open = self.alb.open.is_some();
        self.people_changed(ctx, store, if open { person } else { None });
    }

    pub(in crate::home) fn unmerged(&mut self, ctx: &egui::Context, store: &Backend) {
        let until = ctx.input(|i| i.time) + NOTE_SECS;
        self.alb.ppl.merge.note = Some(Note { text: "Merge undone".into(), merge: None, until });
        let id = self.alb.open.as_ref().map(|c| c.id.clone());
        self.people_changed(ctx, store, id);
    }

    fn merge_call(&mut self, ctx: &egui::Context, store: &Backend, url: String, body: Json, done: impl FnOnce(Json) -> Got + 'static) {
        let (inbox, ctx2) = (self.library_inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Post,
            &url,
            Some(body.to_string().into_bytes()),
            Box::new(move |a| {
                let g = match a {
                    Ok((200, b)) => done(serde_json::from_slice(&b).unwrap_or_default()),
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        Got::Error(v["error"].as_str().map_or(format!("The server said {s}."), str::to_string))
                    }
                    Err(e) => Got::Error(e),
                };
                PhotoMode::push(&inbox, &ctx2, g);
            }),
        );
    }

    /// The picker, its confirm and the Undo bar (each only when it shows).
    pub(super) fn merge_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        self.merge_note(ctx, store);
        let Some(from) = self.alb.ppl.merge.from.clone() else { return };
        let alike = self.alb.ppl.merge.alike.clone();
        let pick = self.alb.ppl.merge.picked.as_ref().and_then(|id| alike.iter().flatten().find(|c| &c.id == id)).cloned();
        if self.alb.ppl.merge.confirm
            && let Some(pick) = pick
        {
            self.merge_confirm(ctx, store, &from, &pick);
            return;
        }
        let screen = ctx.content_rect();
        let narrow = screen.width() < NARROW;
        let width = PICKER_W.min(screen.width() - 2.0 * house::L);
        let (mut close, mut cancel, mut go) = (false, false, false);
        let mut query = std::mem::take(&mut self.alb.ppl.merge.query);
        let mut clicked = None;
        house::dialog(ctx, "people_merge_picker", width, &picker_title(&from), Some(&mut close), |ui| {
            if !narrow {
                let who = if named(&from) { from.name.as_str() } else { "this person" };
                house::note(ui, &format!("Pick any person or group that is really {who}, even if Photos never suggested it."));
                ui.add_space(house::S);
            }
            let s = house::search_box(ui, "people_merge_find", &mut query, "Search names");
            house::target(ctx, "people:merge-search", s.rect);
            ui.add_space(house::S);
            let Some(alike) = alike.as_deref() else {
                house::status_line(ui, house::Status::Loading, "Finding the most alike…");
                return;
            };
            let (people, groups) = filter(alike, &query);
            let face = if narrow { TILE_FACE_NARROW } else { TILE_FACE };
            let max_h = (screen.height() - 300.0).max(160.0);
            let r = egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                let like = if named(&from) { format!("most like {} first", from.name) } else { "most alike first".into() };
                heading(ui, "People", &like);
                let mut n = 0;
                clicked = clicked.take().or(self.merge_tiles(ui, ctx, store, &people, face, &mut n));
                if people.is_empty() {
                    house::note(ui, if query.trim().is_empty() { "No named people yet." } else { "No names match." });
                }
                if !groups.is_empty() {
                    ui.add_space(house::M);
                    heading(ui, "Not named yet", &groups.len().to_string());
                    clicked = clicked.take().or(self.merge_tiles(ui, ctx, store, &groups, face, &mut n));
                }
            });
            house::target(ctx, "people:merge-list", r.inner_rect);
            let picked = self.alb.ppl.merge.picked.as_ref().and_then(|id| alike.iter().find(|c| &c.id == id));
            let look = theme::look();
            let (note, b) = starbase_design::ui::dialog_footer_note(ui, look, &picked_line(picked), &["Cancel", "Merge"], picked.is_some());
            house::target(ctx, "people:merge-picked", note);
            house::target(ctx, "people:merge-cancel", b[0].rect);
            house::target(ctx, "people:merge-go", b[1].rect);
            cancel = b[0].clicked();
            go = b[1].clicked() && picked.is_some();
        });
        let m = &mut self.alb.ppl.merge;
        m.query = query;
        if let Some(id) = clicked {
            m.picked = Some(id);
        }
        if close || cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            m.close();
        } else if go {
            m.confirm = true;
        }
    }

    /// One wrapped row of face tiles; returns the clicked one's id. `n` numbers the tiles across
    /// both lists (`people:pick:N`, in the snapshot's `tiles` order).
    fn merge_tiles(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, list: &[&Card], face: f32, n: &mut usize) -> Option<String> {
        let mut out = None;
        let picked = self.alb.ppl.merge.picked.clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(house::S, house::S);
            for c in list {
                let h = house::S + face + house::XS + if named(c) { 2.0 * LINE } else { LINE } + house::S;
                let (rect, resp) = ui.allocate_exact_size(vec2(TILE_W, h), Sense::click());
                house::target(ctx, &format!("people:pick:{n}"), rect);
                *n += 1;
                let on = picked.as_deref() == Some(c.id.as_str());
                let p = ui.painter_at(rect);
                if on {
                    p.rect_filled(rect, house::PANEL_RADIUS, theme::BLUE.gamma_multiply(0.25));
                } else if resp.hovered() {
                    p.rect_filled(rect, house::PANEL_RADIUS, theme::menu_hover());
                }
                let centre = rect.center_top() + vec2(0.0, house::S + face / 2.0);
                match (&c.cover, c.bx) {
                    (Some((id, v)), Some(bx)) => self.face_ui(ctx, store, &p, (id, v, bx), c.face, centre, face / 2.0),
                    _ => {
                        p.circle_filled(centre, face / 2.0, theme::menu_hover());
                    }
                }
                if on {
                    p.circle_stroke(centre, face / 2.0 + 1.5, egui::Stroke::new(3.0, theme::BLUE));
                }
                let mut y = rect.min.y + house::S + face + house::XS;
                if named(c) {
                    one_line(&p, egui::pos2(rect.center().x, y), &c.name, TILE_W - house::S, house::NOTE, theme::text());
                    y += LINE;
                }
                one_line(&p, egui::pos2(rect.center().x, y), &pictures(c.count), TILE_W - house::S, house::NOTE, theme::text_dim());
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    out = Some(c.id.clone());
                }
            }
        });
        out
    }

    /// "Merge into Sam?": both faces, the words, Cancel / Merge.
    fn merge_confirm(&mut self, ctx: &egui::Context, store: &Backend, from: &Card, pick: &Card) {
        let (moved, kept) = direction(from, pick);
        let (title, body) = confirm_words(moved, kept);
        match self.join_dialog(ctx, store, "people_merge_confirm", (moved, kept), (&title, &body), "Cancel", "people:merge-confirm") {
            Answer::Go => {
                self.alb.ppl.merge.close();
                self.join(ctx, store, moved, kept);
            }
            // Back to the picker, the pick kept.
            Answer::Alt => self.alb.ppl.merge.confirm = false,
            Answer::Close => self.alb.ppl.merge.close(),
            Answer::None => {}
        }
    }

    /// A join question (picker confirm, naming's "already exists"): both faces with an arrow,
    /// the words, then `alt` / Merge. Targets `<targets>-cancel` (the `alt` button) and `-go`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn join_dialog(
        &mut self,
        ctx: &egui::Context,
        store: &Backend,
        id: &str,
        (moved, kept): (&Card, &Card),
        (title, body): (&str, &str),
        alt: &str,
        targets: &str,
    ) -> Answer {
        let width = CONFIRM_W.min(ctx.content_rect().width() - 2.0 * house::L);
        let (mut close, mut cancel, mut go) = (false, false, false);
        house::dialog(ctx, id, width, title, Some(&mut close), |ui| {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), TILE_FACE + house::M), Sense::hover());
            let p = ui.painter_at(row);
            let mid = row.center();
            for (c, dx) in [(moved, -TILE_FACE), (kept, TILE_FACE)] {
                let centre = mid + vec2(dx, 0.0);
                match (&c.cover, c.bx) {
                    (Some((id, v)), Some(bx)) => self.face_ui(ctx, store, &p, (id, v, bx), c.face, centre, TILE_FACE / 2.0),
                    _ => {
                        p.circle_filled(centre, TILE_FACE / 2.0, theme::menu_hover());
                    }
                }
            }
            one_line(&p, mid - vec2(0.0, house::NOTE), "→", TILE_FACE, house::TITLE, theme::text_dim());
            house::note(ui, body);
            let b = starbase_design::ui::dialog_footer(ui, theme::look(), &[alt, "Merge"], true);
            house::target(ctx, &format!("{targets}-cancel"), b[0].rect);
            house::target(ctx, &format!("{targets}-go"), b[1].rect);
            cancel = b[0].clicked();
            go = b[1].clicked();
        });
        if go {
            Answer::Go
        } else if cancel {
            Answer::Alt
        } else if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            Answer::Close
        } else {
            Answer::None
        }
    }

    /// Join `moved` into `kept` (the merge call; its answer shows the Undo bar).
    pub(super) fn join(&mut self, ctx: &egui::Context, store: &Backend, moved: &Card, kept: &Card) {
        let words = merged_words(moved, kept);
        let name = kept.name.clone();
        let body = json!({"ids": [moved.id], "into": kept.id});
        self.merge_call(ctx, store, "api/photos/people/merge".into(), body, move |v| Got::Merged(v, words, name));
    }

    /// The shared message bar: "Merged 14 pictures into Sam · Undo", then "Merge undone".
    fn merge_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(note) = self.alb.ppl.merge.note.as_ref() else { return };
        let undo = note.merge;
        let mut msg = Some(starbase_design::ui::Message {
            text: note.text.clone(),
            action: undo.map(|_| "Undo".to_string()),
            owner: "photos-people".into(),
            until: note.until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked
            && let Some(m) = undo
        {
            self.alb.ppl.merge.note = None;
            self.merge_call(ctx, store, format!("api/photos/people/merges/{m}/undo"), json!({}), |_| Got::Unmerged);
        } else if out.closed || msg.is_none() {
            self.alb.ppl.merge.note = None;
        } else if let (Some(n), Some(m)) = (self.alb.ppl.merge.note.as_mut(), msg) {
            n.until = m.until;
        }
    }
}

/// A picker section heading: "People" and a muted note ("most like Sam first", a count).
fn heading(ui: &mut Ui, title: &str, note: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).size(house::BODY).color(theme::text()));
        ui.label(egui::RichText::new(note).size(house::NOTE).color(theme::text_dim()));
    });
    ui.add_space(house::XS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn card(id: &str, name: &str, count: u64) -> Card {
        Card { id: id.into(), name: name.into(), count, ..Default::default() }
    }

    #[test]
    fn picker_filters_by_name_and_hides_groups_while_typing() {
        let all = [card("p1", "Ada", 188), card("g1", "", 14), card("p2", "Mae", 61), card("p3", "Grandad Ted", 40), card("g2", "", 9)];
        let (p, g) = filter(&all, "");
        assert_eq!(p.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["p1", "p2", "p3"]);
        assert_eq!(g.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["g1", "g2"]);
        let (p, g) = filter(&all, "mAe");
        assert_eq!(p.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Mae"]);
        assert!(g.is_empty());
        let (p, _) = filter(&all, "zz");
        assert!(p.is_empty());
    }

    #[test]
    fn merge_waits_for_a_pick() {
        let mut m = Merge { from: Some(card("p1", "Sam", 214)), alike: Some(vec![card("g1", "", 14)]), ..Default::default() };
        assert_eq!(m.test_state()["can_merge"], false);
        assert_eq!(picked_line(None), "Pick who it is");
        m.picked = Some("g1".into());
        assert_eq!(m.test_state()["can_merge"], true);
        assert_eq!(picked_line(Some(&card("g1", "", 14))), "Picked: Not named yet · 14 pictures");
        assert_eq!(picked_line(Some(&card("p2", "Mae", 1))), "Picked: Mae · 1 picture");
    }

    #[test]
    fn confirm_says_what_happens_and_the_named_one_wins() {
        let (sam, ada, g) = (card("p1", "Sam", 214), card("p2", "Ada", 188), card("g1", "", 14));
        let (moved, kept) = direction(&sam, &g);
        assert_eq!((moved.id.as_str(), kept.id.as_str()), ("g1", "p1"));
        assert_eq!(
            confirm_words(moved, kept),
            ("Merge into Sam?".to_string(), "Join 14 pictures of this not-named group into Sam? You can undo this.".to_string())
        );
        // From a not-named page, picking Sam joins the group into Sam.
        let (moved, kept) = direction(&g, &sam);
        assert_eq!((moved.id.as_str(), kept.id.as_str()), ("g1", "p1"));
        let (moved, kept) = direction(&sam, &ada);
        assert_eq!(confirm_words(moved, kept).1, "Join Ada's 188 pictures into Sam? The name Ada goes. You can undo this.");
        assert_eq!(merged_words(&g, &sam), "Merged 14 pictures into Sam");
        assert_eq!(picker_title(&sam), "Who else is Sam?");
        assert_eq!(picker_title(&g), "Who else is this person?");
    }

    fn press(h: &mut egui_kittest::Harness<'_, PhotoMode>, target: &str) {
        let c = house::targets(&h.ctx).get(target).cloned().unwrap_or_else(|| panic!("missing target {target}"));
        let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(3);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(3);
        }
    }

    fn picker(from: Card) -> egui_kittest::Harness<'static, PhotoMode> {
        let store = Backend::default();
        let mut p = PhotoMode::default();
        p.alb.ppl.merge.from = Some(from);
        p.alb.ppl.merge.alike = Some(vec![card("p2", "Mae", 1), card("p3", "Sam", 214), card("g2", "", 14)]);
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_accessibility_check(false)
            .build_ui_state(move |ui, p: &mut PhotoMode| p.merge_ui(ui.ctx(), &store), p);
        // Fonts and the house theme before the first frame (as web.rs does).
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h.run_steps(3);
        h
    }

    /// Rendered: typing "Mae" leaves only Mae; Merge does nothing until a pick; the confirm
    /// says what happens for a not-named group joining a named person.
    #[test]
    fn kittest_picker_filters_waits_for_a_pick_and_confirms() {
        let mut h = picker(card("g1", "", 3));
        assert!(house::targets(&h.ctx).get("people:pick:2").is_some(), "three tiles before typing");
        press(&mut h, "people:merge-search");
        h.event(egui::Event::Text("Mae".into()));
        h.run_steps(3);
        let t = house::targets(&h.ctx);
        assert!(t.get("people:pick:0").is_some() && !t.get("people:pick:1").is_some(), "only Mae after typing Mae");
        assert_eq!(h.state().alb.ppl.merge.test_state()["tiles"][0]["name"], "Mae");
        press(&mut h, "people:merge-go");
        assert!(!h.state().alb.ppl.merge.confirm, "Merge must wait for a pick");
        press(&mut h, "people:pick:0");
        assert_eq!(h.state().alb.ppl.merge.picked.as_deref(), Some("p2"));
        press(&mut h, "people:merge-go");
        assert!(h.state().alb.ppl.merge.confirm, "Merge after a pick opens the confirm");
        assert!(h.query_by_label_contains("Merge into Mae?").is_some(), "confirm title");
        assert!(h.query_by_label_contains("Join 3 pictures of this not-named group into Mae?").is_some(), "confirm body");
    }

    /// Back to the People list after a merge: the picker closes but the Undo bar stays.
    #[test]
    fn leaving_the_page_keeps_the_undo_bar() {
        let mut p = PhotoMode::default();
        p.alb.open = Some(card("p1", "Mae", 12));
        p.alb.ppl.merge.from = Some(card("g1", "", 2));
        p.alb.ppl.merge.note = Some(Note { text: "Merged 2 pictures into Mae".into(), merge: Some(7), until: 10.0 });
        p.person_close();
        assert!(p.alb.open.is_none() && p.alb.ppl.merge.from.is_none(), "page and picker closed");
        let s = p.alb.ppl.merge.test_state();
        assert_eq!(s["note"], "Merged 2 pictures into Mae");
        assert_eq!(s["note_undo"], true, "Undo still offered on the list");
    }

    /// After a merge the reopened page counts the joined pictures (was the old "2 pictures").
    #[test]
    fn reopened_page_after_a_merge_shows_the_new_count() {
        let mut p = PhotoMode::default();
        p.alb.tab = albums::Tab::People;
        p.alb.open = Some(card("p1", "Mae", 2));
        let key = p.alb.open.as_ref().map(Card::key).unwrap_or_default();
        let photos: Vec<Json> = (0..6).map(|i| json!({ "id": format!("x{i}") })).collect();
        p.take_opened(albums::Tab::People, &key, &json!({ "id": "p1", "name": "Mae", "faces": [], "photos": photos }));
        assert_eq!(p.alb.open.as_ref().map(|c| c.count), Some(6));
    }

    /// Rendered: a named person picked from a named page: the pick's name goes.
    #[test]
    fn kittest_confirm_for_two_named_people() {
        let mut h = picker(card("p1", "Ada", 188));
        press(&mut h, "people:pick:0");
        press(&mut h, "people:merge-go");
        assert!(h.query_by_label_contains("Merge into Ada?").is_some(), "confirm title");
        assert!(h.query_by_label_contains("The name Mae goes.").is_some(), "confirm body");
    }
}
