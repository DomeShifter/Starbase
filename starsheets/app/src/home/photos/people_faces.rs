//! A person's page, card 240 slice 2: the "Photos N | Faces N" tabs (with "N to check") and the
//! Faces tab: a sort, "Jump to…", the count, then a virtual grid of 96 px faces. Only the rows on
//! screen and one screen each way are drawn; faces come 200 at a time from
//! `GET people/ID/faces?copies=1&from=&limit=200&sort=` (at most 3 asks at once), and pages far from the
//! view are dropped, so a person with 300,000 faces never holds more than a few hundred.

use starbase_design::half_written::WindowField;
use std::collections::{BTreeMap, BTreeSet};

use egui::{Rect, Sense, Ui, pos2, vec2};
use serde_json::{Value as Json, json};
use starbase_design::vscroll;

use super::super::albums::Card;
use super::super::{Got, PhotoMode};
use super::face_menu::{self, FaceAct, MARKS};
use super::{FaceCard, face_card, who_label};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;

/// Faces per ask (the server's most).
pub const PAGE: usize = 200;
/// Asks in flight at once.
const IN_FLIGHT: usize = 3;
/// Restarts in a row (the faces changed while paging) before asking stops until "Try again" (card 280).
const MAX_RESTARTS: u32 = 3;
/// Spec 3: a face is 96 px, 12 px apart.
const FACE: f32 = 96.0;
const GAP: f32 = 12.0;
const ROW: f32 = FACE + GAP;
/// The warning mark on a face to check (amber, like the warning on the "N to check" button).
/// The tabs: Photos first, always.
#[cfg_attr(not(test), allow(dead_code))] // the default tab; tests name it
pub const PHOTOS: usize = 0;
pub const FACES: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Sort {
    #[default]
    Sure,
    New,
    Old,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::Sure, Sort::New, Sort::Old];
    fn key(self) -> &'static str {
        match self {
            Sort::Sure => "sure",
            Sort::New => "new",
            Sort::Old => "old",
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Sort::Sure => "Least sure first",
            Sort::New => "Newest",
            Sort::Old => "Oldest",
        }
    }
}

/// The person page's tab, the Faces tab's sort and the pages of faces it holds.
#[derive(Default)]
pub struct Pages {
    pub tab: usize,
    pub sort: Sort,
    /// The person these are for (a new person starts again on Photos).
    person: String,
    /// From the person's answer: faces, pictures and faces under the sure line.
    pub faces_total: usize,
    pub photos_total: usize,
    pub to_check: usize,
    /// Faces in this sort (the last page's answer; the person's count until then).
    pub total: usize,
    pages: BTreeMap<usize, Vec<FaceCard>>,
    /// Card 654: the tile of every face seen here (people_copies.rs).
    pub(super) known: super::copies::Known,
    asked: BTreeSet<usize>,
    /// Bumped whenever what is held is thrown away, so a late answer is not taken.
    pub generation: u64,
    pub failed: bool,
    /// A scroll position to go to next frame ("Jump to…", a sort change, "N to check").
    pub jump: Option<f32>,
    /// "N to check" is on: only the faces under the sure line are asked for and shown (card 255).
    pub check: bool,
    /// The sure line from the person's answer; faces under it carry the warning mark.
    pub sure_line: u8,
    pub jump_text: String,
    /// The "where am I" bubble's words and until when it shows (egui time).
    bubble: Option<(String, f64)>,
    offset: f32,
    /// The server's `version` of this person's faces (slice 1 PR #525, ADD-only field):
    /// when a later page carries another one, everything held is dropped and asked again from the top.
    version: Option<String>,
    /// Page restarts in a row because the server's `version` changed (card 280: at most [`MAX_RESTARTS`]).
    restarts: u32,
    /// Test hook: rows drawn, faces drawn and faces on screen last frame.
    drawn: (usize, usize),
    seen: (usize, usize),
    /// The places of the faces at least half on screen ("Select all on screen").
    pub shown: (usize, usize),
}

impl Pages {
    /// The page of `person` opens: a different person starts on Photos, least sure first.
    pub fn open(&mut self, person: &str) {
        if self.person != person {
            *self = Pages { person: person.to_string(), generation: self.generation + 1, ..Default::default() };
        }
    }

    /// The person's own answer (`GET people/ID`): the counts; held faces are asked for again.
    pub fn take_person(&mut self, v: &Json) {
        self.restarts = 0;
        let len = |k: &str| v[k].as_array().map_or(0, Vec::len);
        let n = |k: &str, d: usize| v[k].as_u64().map_or(d, |n| n as usize);
        self.faces_total = n("faces_total", len("faces"));
        self.photos_total = n("photos_total", len("photos"));
        self.to_check = n("to_check", 0);
        self.sure_line = n("sure_line", 60).min(100) as u8;
        if self.to_check == 0 {
            self.check = false;
        }
        self.total = if self.check { self.to_check } else { self.faces_total };
        self.forget();
    }

    fn forget(&mut self) {
        self.pages.clear();
        self.version = None;
        self.asked.clear();
        self.failed = false;
        self.generation += 1;
    }

    pub fn set_sort(&mut self, s: Sort) {
        if self.sort != s {
            self.sort = s;
            self.forget();
        }
        self.jump = Some(0.0);
    }

    /// "N to check": the Faces tab, least sure first, at the top.
    pub fn open_to_check(&mut self) {
        self.tab = FACES;
        self.set_sort(Sort::Sure);
        self.set_check(true);
    }

    /// "N to check" on (only those faces, asked for again) or "Show all" (every face again); back to the top.
    pub fn set_check(&mut self, on: bool) {
        if self.check != on {
            self.check = on;
            self.total = if on { self.to_check } else { self.faces_total };
            self.forget();
        }
        self.jump = Some(0.0);
    }

    /// Nothing is left to check here: the view ends; the page's own answer follows.
    fn confirmed_all(&mut self) {
        self.pages.clear();
        self.to_check = 0;
        self.check = false;
        self.total = self.faces_total;
        self.forget();
        self.jump = Some(0.0);
    }

    /// Card 280: faces `ids` were confirmed here: the ones held under the sure line leave the count at
    /// once (sure now), and with none left to check the "to check" view ends. The person's answer follows.
    pub fn confirmed(&mut self, ids: &[i64]) {
        let line = self.sure_line;
        let mut n = 0;
        for f in self.pages.values_mut().flatten().filter(|f| f.ids().iter().all(|i| ids.contains(i))) {
            if f.sure.is_some_and(|s| s < line) {
                n += 1;
            }
            f.sure = Some(100);
        }
        self.to_check = self.to_check.saturating_sub(n);
        if self.check {
            self.total = self.total.saturating_sub(n);
            if self.to_check == 0 {
                self.confirmed_all();
            }
        }
    }

    /// Faces held that carry the warning mark (test hook).
    fn marked(&self) -> usize {
        self.pages.values().flatten().filter(|f| self.is_check(f)).count()
    }

    /// Is this face one of those to check (under the sure line)?
    pub fn is_check(&self, f: &FaceCard) -> bool {
        f.sure.is_some_and(|s| s < self.sure_line)
    }

    /// One page's answer (None: the ask failed).
    pub fn take_page(&mut self, generation: u64, page: usize, v: Option<&Json>) {
        if generation != self.generation {
            return;
        }
        self.asked.remove(&page);
        match v {
            Some(_) if self.failed => {} // an answer still in flight after a failure must not restart the asking
            Some(v) => {
                let ver = v["version"].as_str().map(str::to_owned);
                if ver.is_some() && self.version.is_some() && ver != self.version {
                    // Card 280: the faces keep changing under us (a scan, someone fixing them): after a few
                    // restarts in a row stop asking until "Try again", so the grid can never ask forever.
                    self.restarts += 1;
                    if self.restarts > MAX_RESTARTS {
                        self.restarts = 0;
                        self.failed = true;
                        return;
                    }
                    let restarts = self.restarts;
                    self.forget();
                    self.restarts = restarts;
                    self.version = ver;
                    self.jump = Some(0.0);
                    return;
                }
                if ver.is_some() {
                    self.version = ver;
                }
                self.restarts = 0;
                self.total = v["total"].as_u64().map_or(self.total, |n| n as usize);
                if self.check && v["total"].is_u64() && self.total < self.to_check {
                    // Card 280: the server has fewer to check than the count said (they were confirmed
                    // meanwhile): the count follows it, and with none left the view ends.
                    self.to_check = self.total;
                    if self.to_check == 0 {
                        self.confirmed_all();
                        return;
                    }
                }
                let list: Vec<FaceCard> = v["faces"].as_array().into_iter().flatten().filter_map(face_card).collect();
                self.known.take(&list);
                self.pages.insert(page, list);
            }
            None => self.failed = true,
        }
    }

    pub fn face(&self, i: usize) -> Option<&FaceCard> {
        self.pages.get(&(i / PAGE))?.get(i % PAGE)
    }

    /// Faces held now.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // read by the web test hook
    pub fn held(&self) -> usize {
        self.pages.values().map(Vec::len).sum()
    }

    /// For faces `want` (end not included): drops pages outside them and gives the pages still to
    /// ask for, at most [`IN_FLIGHT`] asks at once. Nothing is asked after a failure until "Try again".
    pub fn plan(&mut self, want: std::ops::Range<usize>) -> Vec<usize> {
        if want.is_empty() {
            return Vec::new();
        }
        let need = want.start / PAGE..=(want.end - 1) / PAGE;
        self.pages.retain(|p, _| need.contains(p));
        if self.failed {
            return Vec::new();
        }
        let room = IN_FLIGHT.saturating_sub(self.asked.len());
        let ask: Vec<usize> = need.filter(|p| !self.pages.contains_key(p) && !self.asked.contains(p)).take(room).collect();
        self.asked.extend(&ask);
        ask
    }

    /// Every face held.
    pub(super) fn held_faces(&self) -> impl Iterator<Item = &FaceCard> {
        self.pages.values().flatten()
    }

    /// Every face held becomes what `f` makes of it (None: gone).
    pub(super) fn change(&mut self, f: impl Fn(FaceCard) -> Option<FaceCard>) {
        for p in self.pages.values_mut() {
            *p = std::mem::take(p).into_iter().filter_map(&f).collect();
        }
    }

    fn url(&self, page: usize) -> String {
        format!(
            "api/photos/people/{}/faces?copies=1&from={}&limit={PAGE}&sort={}{}",
            crate::store::enc(&self.person),
            page * PAGE,
            self.sort.key(),
            if self.check { "&check=1" } else { "" }
        )
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // read by the web test hook
    pub fn test_state(&self) -> Json {
        json!({"tab": if self.tab == FACES { "faces" } else { "photos" }, "sort": self.sort.key(), "faces_total": self.faces_total,
            "photos_total": self.photos_total, "to_check": self.to_check, "total": self.total, "held": self.held(),
            "pages": self.pages.keys().collect::<Vec<_>>(), "asking": self.asked.len(), "failed": self.failed,
            "rows_drawn": self.drawn.0, "faces_drawn": self.drawn.1, "seen_from": self.seen.0, "seen_to": self.seen.1,
            "offset": self.offset, "check": self.check, "restarts": self.restarts, "marked": self.marked(), "bubble": self.bubble.as_ref().map(|b| &b.0)})
    }
}

/// The rows whose faces are at least half on screen (like the part of a face that takes a click).
fn rows_in_view(top: f32, height: f32, rows: usize) -> std::ops::Range<usize> {
    let first = ((top - FACE / 2.0).max(0.0) / ROW).ceil() as usize;
    let end = (((top + height - FACE / 2.0) / ROW).floor() + 1.0).max(0.0) as usize;
    first.min(rows)..end.min(rows).max(first.min(rows))
}

/// "422 faces in 511 pictures"; with more files than faces some photo is there more than once (card 654):
/// "12 different faces in 20 files".
pub fn count_line(faces: usize, photos: usize) -> String {
    let s = |n: usize, one: &str, many: &str| format!("{} {}", vscroll::thousands(n as u64), if n == 1 { one } else { many });
    if photos > faces {
        return format!("{} in {}", s(faces, "face", "different faces"), s(photos, "file", "files"));
    }
    format!("{} in {}", s(faces, "face", "faces"), s(photos, "picture", "pictures"))
}

/// The "N to check" hover words (V12).
pub fn to_check_tip(n: usize, label: &str) -> String {
    let who = if n == 1 { "face the computer is less sure is" } else { "faces the computer is less sure are" };
    format!("{} {who} {label}. Open Faces to check them.", vscroll::thousands(n as u64))
}

impl PhotoMode {
    fn ask_face_page(&mut self, ctx: &egui::Context, store: &Backend, page: usize) {
        let pages = &self.alb.ppl.pages;
        let (person, generation, url) = (pages.person.clone(), pages.generation, pages.url(page));
        let (inbox, ctx2) = (self.library_inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            &url,
            None,
            Box::new(move |a| {
                let v = match a {
                    Ok((200, b)) => serde_json::from_slice::<Json>(&b).ok(),
                    _ => None,
                };
                PhotoMode::push(&inbox, &ctx2, Got::FacePage(person, generation, page, v));
            }),
        );
    }

    pub(in crate::home) fn take_face_page(&mut self, person: &str, generation: u64, page: usize, v: Option<&Json>) {
        if self.alb.ppl.pages.person == person {
            self.alb.ppl.pages.take_page(generation, page, v);
        }
    }

    /// "Photos 511 | Faces 422" and, when some are, "⚠ 12 to check" beside them.
    pub(super) fn person_tabs(&mut self, ui: &mut Ui, ctx: &egui::Context, c: &Card) {
        let pg = &self.alb.ppl.pages;
        let labels =
            [format!("Photos {}", vscroll::thousands(pg.photos_total as u64)), format!("Faces {}", vscroll::thousands(pg.faces_total as u64))];
        let (to_check, mut tab, lit) = (pg.to_check, pg.tab, pg.check);
        let mut check = false;
        let row = ui.horizontal(|ui| {
            house::tabs(ui, &mut tab, &[labels[0].as_str(), labels[1].as_str()]);
            if to_check > 0 {
                // Set apart from the tabs (it is a filter, not a tab), and lit while the filter is on.
                ui.add_space(house::L);
                let r = ui
                    .add(house::quiet_with(Some("warning"), &format!("{} to check", vscroll::thousands(to_check as u64)), lit))
                    .on_hover_text(to_check_tip(to_check, who_label(&c.name)));
                house::target(ctx, "people:to-check", r.rect);
                check = r.clicked();
            }
        });
        house::target(ctx, "people:tabs", row.response.rect);
        ui.add_space(house::L);
        // Card 607: ticks of faces and of pictures stay on their own tab.
        if self.alb.ppl.pages.tab != tab {
            self.alb.ppl.selected.clear();
            self.clear_selection();
        }
        let pg = &mut self.alb.ppl.pages;
        pg.tab = tab;
        if check {
            pg.open_to_check();
            self.alb.ppl.selected.clear();
            self.clear_selection();
        }
    }

    /// The Faces tab: the toolbar (or the selection bar), one hint line, then the grid.
    pub(super) fn faces_tab(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, c: &Card) {
        let label = who_label(&c.name).to_string();
        // Esc belongs to an open menu or to the bar first (looked at before either is drawn).
        let choosing = self.alb.ppl.picking || !self.alb.ppl.selected.is_empty();
        let window = self.alb.ppl.copies.is_some() || self.alb.ppl.confirm.is_some();
        let esc_taken = choosing || window || egui::Popup::is_any_open(ctx);
        if choosing {
            self.faces_bar(ui, ctx, store, c);
            ui.add_space(house::S);
        } else {
            self.faces_toolbar(ui, ctx);
        }
        let pg = &self.alb.ppl.pages;
        let total = pg.total;
        if pg.faces_total == 0 && total == 0 {
            house::empty_state(ui, None, "No faces yet", "They appear as pictures are scanned.", None);
            return;
        }
        if pg.check {
            let n = pg.to_check;
            let mut all = false;
            ui.horizontal(|ui| {
                let words = format!("{} {} to check", vscroll::thousands(n as u64), if n == 1 { "face" } else { "faces" });
                let r = ui.label(egui::RichText::new(words).size(house::BODY).color(theme::text()));
                house::target(ctx, "people:check-bar", r.rect);
                let b = ui.add(house::quiet_with(None, "Show all", false));
                house::target(ctx, "people:check-all", b.rect);
                all = b.clicked();
            });
            ui.add_space(house::S);
            // Esc also clears it, unless something is being typed or picked.
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.egui_wants_keyboard_input() && !esc_taken && self.viewer.is_none();
            if all || esc {
                self.alb.ppl.pages.set_check(false);
            }
        }
        let pg = &self.alb.ppl.pages;
        let total = pg.total;
        let note = if pg.check {
            None
        } else if total <= 3 {
            Some(format!("Only {total} {} so far. More appear as new pictures are added.", if total == 1 { "face" } else { "faces" }))
        } else if pg.sort == Sort::Sure && pg.to_check > 0 {
            Some(format!("Least sure first. Select faces that are not {label}."))
        } else {
            None
        };
        if let Some(n) = note {
            let r = ui.label(egui::RichText::new(n).size(house::NOTE).color(theme::text_dim()));
            house::target(ctx, "people:faces-note", r.rect);
            ui.add_space(house::S);
        }
        if pg.failed {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Couldn't load faces.").size(house::BODY).color(theme::text()));
                let r = ui.add(house::secondary_in("Try again", theme::BLUE));
                house::target(ctx, "people:faces-retry", r.rect);
                if r.clicked() {
                    self.alb.ppl.pages.failed = false;
                }
            });
            ui.add_space(house::S);
        }
        self.faces_grid(ui, ctx, store, c);
    }

    /// Sort, "Jump to…" (when there is more than one page), the count, and Select at the right.
    fn faces_toolbar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let look = theme::look();
        let pg = &self.alb.ppl.pages;
        let (sort, total, faces, photos) = (pg.sort, pg.total, pg.faces_total, pg.photos_total);
        let mut pick = None;
        let mut jump = None;
        let mut select = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = house::S;
            let r = ui.add(starbase_design::ui::dropdown_button(look, crate::icons::icon("sort"), sort.word()));
            house::target(ctx, "people:faces-sort", r.rect);
            egui::Popup::menu(&r).show(|ui| {
                house::menu(ui, 200.0);
                for s in Sort::ALL {
                    if house::menu_row(ui, (s == sort).then_some("check"), s.word(), "", true) {
                        pick = Some(s);
                    }
                }
                house::target(ctx, "people:faces-sort-menu", ui.min_rect());
            });
            if total > PAGE {
                let r = ui.add(starbase_design::ui::dropdown_button(look, None, "Jump to…"));
                house::target(ctx, "people:faces-jump", r.rect);
                egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    house::menu(ui, 220.0);
                    if house::menu_row(ui, Some("vertical_align_top"), "Top", "", true) {
                        jump = Some(0);
                        ui.close();
                    }
                    let mut t = std::mem::take(&mut self.alb.ppl.pages.jump_text);
                    let f = starbase_design::ui::text_field(
                        ui,
                        look,
                        "faces-jump-to",
                        &mut WindowField(&mut t),
                        &format!("Face number (1–{})", vscroll::thousands(total as u64)),
                    );
                    house::target(ctx, "people:faces-jump-field", f.rect);
                    if f.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if let Ok(n) = t.trim().replace(',', "").parse::<usize>() {
                            jump = Some(n.clamp(1, total.max(1)) - 1);
                            ui.close();
                        }
                        t.clear();
                    }
                    self.alb.ppl.pages.jump_text = t;
                    house::target(ctx, "people:faces-jump-menu", ui.min_rect());
                });
            }
            let n = ui.label(egui::RichText::new(count_line(faces, photos)).size(house::NOTE).color(theme::text_dim()));
            house::target(ctx, "people:faces-count", n.rect);
            if faces > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add(house::link("Select"));
                    house::target(ctx, "people:select-faces", r.rect);
                    select = r.clicked();
                });
            }
        });
        ui.add_space(house::S);
        let pg = &mut self.alb.ppl.pages;
        if let Some(s) = pick {
            pg.set_sort(s);
        }
        if let Some(i) = jump {
            // The row of face i, worked out with the grid's width next frame: keep the index.
            pg.jump = Some(-(i as f32) - 1.0);
        }
        if select {
            self.alb.ppl.picking = true;
        }
    }

    /// The virtual grid: placeholders for faces not here yet; click opens the picture, the tick
    /// selects, right-click offers "Not X" and the marks. Every removal is asked first.
    fn faces_grid(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, c: &Card) {
        let total = self.alb.ppl.pages.total;
        let width = (ui.available_width() - house::SCROLL_ROOM).max(FACE);
        let per = vscroll::per_row(width, FACE, GAP);
        let rows = vscroll::row_count(total, per);
        let content = rows as f32 * ROW;
        let mut area = egui::ScrollArea::vertical().id_salt(("person-faces", self.alb.ppl.pages.sort.key())).auto_shrink([false, false]);
        if let Some(j) = self.alb.ppl.pages.jump.take() {
            // Negative: a face index (-(i + 1)); else a scroll position.
            let y = if j < 0.0 { ((-j - 1.0) as usize / per) as f32 * ROW } else { j };
            area = area.vertical_scroll_offset(y);
        }
        let (n, picking) = (self.alb.ppl.selected.len(), self.alb.ppl.picking);
        let any = n > 0 || picking;
        let (mut open, mut toggle, mut menu, mut copies) = (None, None, None, None);
        let mut want = 0..0;
        let mut seen = 0..0;
        let mut in_view = 0..0;
        let mut drawn = (0, 0);
        let mut top = 0.0_f32;
        let now = ctx.input(|i| i.time);
        let out = area.show_viewport(ui, |ui, view| {
            top = view.min.y;
            let (_, all) = ui.allocate_space(vec2(width, content));
            house::target(ctx, "people:faces-grid", view.translate(all.min.to_vec2()).intersect(ui.clip_rect()));
            let draw = vscroll::rows_to_draw(view.min.y, view.height(), ROW, rows);
            let on = vscroll::rows_on_screen(view.min.y, view.height(), ROW, rows);
            seen = (on.start * per).min(total)..(on.end * per).min(total);
            let on = rows_in_view(view.min.y, view.height(), rows);
            in_view = (on.start * per).min(total)..(on.end * per).min(total);
            want = (draw.start * per).min(total)..(draw.end * per).min(total);
            drawn.0 = draw.len();
            for row in draw {
                for col in 0..per {
                    let i = row * per + col;
                    if i >= total {
                        break;
                    }
                    let rect = Rect::from_min_size(all.min + vec2(col as f32 * ROW, row as f32 * ROW), vec2(FACE, FACE));
                    let p = ui.painter_at(rect);
                    let Some(f) = self.alb.ppl.pages.face(i).cloned() else {
                        p.circle_filled(rect.center(), FACE / 2.0, theme::hover());
                        continue;
                    };
                    drawn.1 += 1;
                    let resp = ui.interact(rect, ui.scope_id().with(("face", f.face)), Sense::click());
                    // Only the part on screen is a target (a row half under the pinned toolbar is not clickable there).
                    let shown = rect.intersect(ui.clip_rect());
                    if shown.height() >= FACE / 2.0 {
                        house::target(ctx, &format!("face:{i}"), shown);
                    }
                    let dot = Rect::from_center_size(rect.right_top() + vec2(-12.0, 12.0), vec2(24.0, 24.0));
                    house::target(ctx, &format!("people:face-select:{i}"), dot);
                    self.face_ui(ctx, store, &p, (&f.id, &f.v, f.bx), Some(f.face), rect.center(), FACE / 2.0);
                    let on = f.ids().iter().any(|i| self.alb.ppl.selected.contains(i));
                    if on {
                        p.circle_stroke(rect.center(), FACE / 2.0 - 1.5, egui::Stroke::new(3.0, super::super::super::ACCENT));
                    }
                    if self.alb.ppl.pages.is_check(&f) {
                        // The warning mark (card 255; card 279: painted after the picture so it sits on top): a small amber disc with a "!" at the lower left.
                        let at = rect.left_bottom() + vec2(14.0, -14.0);
                        p.circle_filled(at, 11.0, starbase_design::ui::inline_message::warning_colour(true));
                        p.text(
                            at,
                            egui::Align2::CENTER_CENTER,
                            "!",
                            egui::FontId::proportional(starbase_design::guide::text::SECTION_TITLE),
                            egui::Color32::BLACK,
                        );
                        house::target(ctx, &format!("people:face-warn:{i}"), Rect::from_center_size(at, vec2(22.0, 22.0)));
                    }
                    // Card 654: how many files the photo is in, a button of its own on the face.
                    let mark = (f.files() > 1).then(|| super::copies::mark(ui, ctx, rect, i, &f));
                    if on || any || resp.hovered() || mark.as_ref().is_some_and(|m| m.hovered()) {
                        starbase_design::ui::tick_mark(&p, theme::look(), dot.center(), 10.0, on);
                    }
                    let resp = resp.on_hover_text("Click to open; the circle selects; right-click for more");
                    if resp.clicked() {
                        let shift = ui.input(|k| k.modifiers.shift);
                        if picking || shift || resp.interact_pointer_pos().is_some_and(|q| dot.contains(q)) {
                            toggle = Some((i, f.ids(), shift));
                        } else {
                            open = Some(f.id.clone());
                        }
                    }
                    let is_check = self.alb.ppl.pages.is_check(&f);
                    // A right-click on the mark is one on the face.
                    let whole = mark.as_ref().map_or(resp.clone(), |m| resp.union(m.clone()));
                    if mark.is_some_and(|m| m.clicked()) {
                        copies = Some(f.clone());
                    }
                    crate::house::context_menu(&whole, |ui| {
                        // Card 240 (frame V7): each row with its one-line help at the right.
                        let mut rows = vec![
                            (FaceAct::Open, "people:ctx-open"),
                            (FaceAct::Cover, "people:ctx-cover"),
                            (FaceAct::Not, "people:ctx-not"),
                            (FaceAct::Else, "people:ctx-else"),
                        ];
                        rows.extend(MARKS.into_iter().zip(["people:ctx-notface", "people:ctx-ignore"]));
                        if is_check {
                            rows.insert(0, (FaceAct::Confirm, "people:ctx-confirm"));
                        }
                        let acts: Vec<FaceAct> = rows.iter().map(|r| r.0).collect();
                        house::menu(ui, face_menu::width(ui, &acts, &c.name, 1));
                        for (act, target) in rows {
                            if act == FaceAct::Not {
                                ui.separator();
                            }
                            if face_menu::row(ui, act, &c.name, 1, target) {
                                menu = Some((act, f.clone()));
                            }
                            if act == FaceAct::Confirm {
                                ui.separator();
                            }
                        }
                        house::target(ctx, "people:face-menu", ui.min_rect());
                    });
                }
            }
        });
        // Where am I: while the scrollbar is dragged, or for a second after Page Up / Down, on
        // grids taller than five screens.
        let view_h = out.inner_rect.height();
        let bar = Rect::from_min_max(pos2(out.inner_rect.right() - house::SCROLL_ROOM, out.inner_rect.top()), out.inner_rect.right_bottom());
        let dragging = ctx.input(|i| i.pointer.primary_down() && i.pointer.press_origin().is_some_and(|p| bar.contains(p)));
        let paged = ctx.input(|i| i.key_pressed(egui::Key::PageDown) || i.key_pressed(egui::Key::PageUp));
        let pg = &mut self.alb.ppl.pages;
        let moved = (top - pg.offset).abs() > 0.5;
        pg.offset = top;
        if content > 5.0 * view_h && (dragging && moved || paged) {
            pg.bubble = Some((vscroll::position_text("Faces", seen.clone(), total), now + 1.0));
        }
        if let Some((words, until)) = pg.bubble.clone() {
            if now > until && !dragging {
                pg.bubble = None;
            } else {
                let y = out.inner_rect.top() + vscroll::thumb_centre(view_h, content, pg.offset);
                let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, ui.scope_id().with("faces-bubble")));
                let r = vscroll::position_bubble(&painter, theme::look(), pos2(bar.left() - house::S, y), &words);
                house::target(ctx, "people:faces-bubble", r);
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        pg.drawn = drawn;
        pg.seen = (seen.start, seen.end);
        pg.shown = (in_view.start, in_view.end);
        for page in pg.plan(want) {
            self.ask_face_page(ctx, store, page);
        }
        let ppl = &mut self.alb.ppl;
        if let Some((i, f, shift)) = toggle {
            // Shift+click: everything between the last clicked face and this one (card 240).
            match ppl.fix.anchor.filter(|_| shift) {
                Some(a) => ppl.selected.extend(super::fix::range_ids(&ppl.pages, a, i)),
                // Its copies go along, on and off.
                None if f.iter().any(|x| ppl.selected.contains(x)) => ppl.selected.retain(|x| !f.contains(x)),
                None => ppl.selected.extend(f),
            }
            ppl.fix.anchor = Some(i);
            ppl.picking = true;
        }
        if copies.is_some() {
            ppl.copies = copies;
        }
        match menu {
            Some((FaceAct::Open, f)) => open = Some(f.id),
            Some((FaceAct::Cover, f)) => {
                self.people_post(ctx, store, &format!("api/photos/people/{}/cover", c.id), json!({"face": f.face}));
            }
            Some((FaceAct::Confirm, f)) => self.fix_faces(ctx, store, c, super::fix::Job::Confirm, f.ids(), ""),
            Some((FaceAct::Not | FaceAct::Else, f)) => {
                self.alb.ppl.fix.name.clear();
                self.alb.ppl.confirm = Some(f.ids());
            }
            Some((FaceAct::Hide, f)) => self.fix_faces(ctx, store, c, super::fix::Job::Hide, f.ids(), ""),
            Some((FaceAct::NotFace, f)) => self.fix_faces(ctx, store, c, super::fix::Job::NotFace, f.ids(), ""),
            Some((FaceAct::OnScreen, _)) | None => {}
        }
        if let Some(id) = open
            && let Some(i) = self.pics.iter().position(|p| p.id == id)
        {
            self.viewer = Some(super::super::Viewer::new(i, self.pics.len()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(from: usize, n: usize, total: usize) -> Json {
        let faces: Vec<Json> = (from..from + n).map(|i| json!({"face": i, "id": format!("p{i}"), "v": "t", "box": [0.1, 0.1, 0.2, 0.2]})).collect();
        json!({"total": total, "from": from, "faces": faces})
    }

    #[test]
    fn counts_that_land_before_the_page_is_drawn_stay() {
        // card 255 (Firefox): the person's answer came before the page's first draw, whose open() wiped it.
        let mut p = Pages::default();
        p.open("p7"); // as the answer lands
        p.take_person(&json!({"faces_total": 24, "photos_total": 12, "to_check": 24}));
        p.open("p7"); // the first draw
        assert_eq!((p.faces_total, p.photos_total, p.to_check), (24, 12, 24));
    }

    #[test]
    fn asks_two_hundred_at_a_time_three_at_once_and_drops_far_pages() {
        let mut p = Pages::default();
        p.open("42");
        p.take_person(&json!({"faces_total": 300_000, "photos_total": 301_850, "to_check": 12}));
        assert_eq!((p.tab, p.sort, p.total, p.to_check), (PHOTOS, Sort::Sure, 300_000, 12));
        assert!(p.url(3).ends_with("people/42/faces?copies=1&from=600&limit=200&sort=sure"), "{}", p.url(3));
        // A view needing pages 0..=4: three asked, the rest wait.
        assert_eq!(p.plan(0..1000), vec![0, 1, 2]);
        assert_eq!(p.plan(0..1000), Vec::<usize>::new());
        let g = p.generation;
        for n in [0, 1, 2] {
            p.take_page(g, n, Some(&page(n * PAGE, PAGE, 300_000)));
        }
        assert_eq!(p.plan(0..1000), vec![3, 4]);
        assert_eq!(p.face(201).map(|f| f.face), Some(201));
        assert!(p.face(800).is_none());
        // Far down: the early pages go, memory stays small.
        p.take_page(g, 3, Some(&page(600, PAGE, 300_000)));
        assert_eq!(p.plan(150_000..150_300), vec![750, 751]);
        assert_eq!(p.held(), 0);
        assert!(p.held() <= 3 * PAGE);
    }

    #[test]
    fn a_new_faces_version_starts_again_from_the_top() {
        let mut p = Pages::default();
        p.open("9");
        p.take_person(&json!({"faces_total": 500, "photos_total": 500}));
        assert_eq!(p.plan(0..400), vec![0, 1]);
        let g = p.generation;
        let mut a = page(0, PAGE, 500);
        a["version"] = json!("v1");
        p.take_page(g, 0, Some(&a));
        assert_eq!(p.held(), PAGE);
        let mut b = page(PAGE, PAGE, 500);
        b["version"] = json!("v2");
        p.take_page(g, 1, Some(&b));
        // The faces changed under us: nothing old is kept, back to the top, ask again.
        assert_eq!((p.held(), p.jump), (0, Some(0.0)));
        assert_ne!(p.generation, g);
        assert_eq!(p.version.as_deref(), Some("v2"));
        assert_eq!(p.plan(0..400), vec![0, 1]);
    }

    #[test]
    fn late_and_failed_answers() {
        let mut p = Pages::default();
        p.open("7");
        p.take_person(&json!({"faces": [{}, {}, {}], "photos": [{}, {}]}));
        assert_eq!((p.faces_total, p.photos_total, p.total), (3, 2, 3));
        let g = p.generation;
        assert_eq!(p.plan(0..3), vec![0]);
        p.set_sort(Sort::New);
        // The answer for the old sort is not taken.
        p.take_page(g, 0, Some(&page(0, 3, 3)));
        assert_eq!(p.held(), 0);
        assert_eq!(p.plan(0..3), vec![0]);
        p.take_page(p.generation, 0, None);
        assert!(p.failed);
        assert!(p.plan(0..3).is_empty(), "nothing asked again until Try again");
        p.failed = false;
        assert_eq!(p.plan(0..3), vec![0]);
        p.take_page(p.generation, 0, Some(&page(0, 3, 3)));
        p.drop_faces(&[1]);
        assert_eq!(p.held(), 2);
        // Another person starts again on Photos.
        p.tab = FACES;
        p.open("8");
        assert_eq!((p.tab, p.sort, p.held()), (PHOTOS, Sort::Sure, 0));
        p.open("8");
        p.open_to_check();
        assert_eq!((p.tab, p.sort), (FACES, Sort::Sure));
    }

    #[test]
    fn to_check_filters_from_photos_and_from_a_scrolled_faces_tab_and_show_all_clears_it() {
        let mut p = Pages::default();
        p.take_person(&json!({"faces_total": 300, "photos_total": 40, "to_check": 12, "sure_line": 60}));
        assert_eq!((p.tab, p.check, p.total), (PHOTOS, false, 300));
        assert!(!p.url(0).contains("check"));
        // From Photos.
        p.open_to_check();
        assert_eq!((p.tab, p.sort, p.check, p.total, p.jump), (FACES, Sort::Sure, true, 12, Some(0.0)));
        assert!(p.url(0).ends_with("&sort=sure&check=1"), "{}", p.url(0));
        // Faces under the line carry the mark, the others do not.
        p.take_page(
            p.generation,
            0,
            Some(&json!({"total": 12, "faces": [
            {"face": 1, "id": "a", "v": "1", "box": [0, 0, 1, 1], "sure": 20}, {"face": 2, "id": "b", "v": "1", "box": [0, 0, 1, 1], "sure": 90}]})),
        );
        assert_eq!((p.held(), p.marked(), p.total), (2, 1, 12));
        // From a scrolled Faces tab on another sort: back to least sure first, the filter, the top.
        p.set_check(false);
        p.set_sort(Sort::New);
        p.jump = None;
        p.open_to_check();
        assert_eq!((p.sort, p.check, p.jump, p.held()), (Sort::Sure, true, Some(0.0), 0));
        // Already filtered and scrolled: still jumps to the top.
        p.jump = None;
        p.open_to_check();
        assert_eq!(p.jump, Some(0.0));
        // Show all.
        p.set_check(false);
        assert_eq!((p.check, p.total, p.jump), (false, 300, Some(0.0)));
        assert!(!p.url(0).contains("check"));
        // A person with nothing to check never keeps the filter.
        p.set_check(true);
        p.take_person(&json!({"faces_total": 300, "to_check": 0}));
        assert!(!p.check);
    }

    #[test]
    fn a_row_counts_as_seen_from_half_a_face() {
        assert_eq!(rows_in_view(0.0, 2.0 * ROW, 9), 0..2);
        assert_eq!(rows_in_view(FACE / 2.0, 2.0 * ROW, 9), 0..3);
        assert_eq!(rows_in_view(FACE / 2.0 + 1.0, 2.0 * ROW, 9), 1..3);
        assert_eq!(rows_in_view(0.0, 2.0 * ROW + FACE / 2.0 - 1.0, 9), 0..2);
        assert_eq!(rows_in_view(0.0, 5000.0, 3), 0..3);
        assert_eq!(rows_in_view(0.0, 10.0, 3), 0..0, "a sliver of a row is not seen");
    }

    #[test]
    fn words() {
        assert_eq!(count_line(422, 311), "422 faces in 311 pictures");
        assert_eq!(count_line(12, 20), "12 different faces in 20 files");
        assert_eq!(count_line(1, 5), "1 face in 5 files");
        assert_eq!(count_line(1, 1), "1 face in 1 picture");
        assert_eq!(count_line(300_000, 301_850), "300,000 different faces in 301,850 files");
        assert_eq!(to_check_tip(12, "Mira"), "12 faces the computer is less sure are Mira. Open Faces to check them.");
    }

    /// A check page as the server answers it: `n` faces under the line from `from`, `total` in all.
    fn check_page(from: usize, n: usize, total: usize, ver: &str) -> Json {
        let faces: Vec<Json> =
            (from..from + n).map(|i| json!({"face": i, "id": format!("p{i}"), "v": "t", "box": [0.1, 0.1, 0.2, 0.2], "sure": 10})).collect();
        json!({"total": total, "from": from, "faces": faces, "version": ver})
    }

    /// Asks and answers like the grid does each frame, `frames` times; gives the number of asks.
    fn run(p: &mut Pages, frames: usize, answer: impl Fn(usize, usize) -> Json) -> usize {
        let mut asks = 0;
        for f in 0..frames {
            let want = 0..p.total.min(400);
            let g = p.generation;
            for page in p.plan(want) {
                asks += 1;
                p.take_page(g, page, Some(&answer(f, page)));
            }
        }
        asks
    }

    #[test]
    fn a_stale_to_check_count_ends_the_view_when_the_server_has_none_left() {
        // Card 280 (live 6 Dec): the count said 69 but all 69 were confirmed: the check pages come back empty.
        let mut p = Pages::default();
        p.open("p1");
        p.take_person(&json!({"faces_total": 300, "photos_total": 120, "to_check": 69}));
        p.open_to_check();
        assert!(p.check && p.total == 69);
        let asks = run(&mut p, 1, |_, page| check_page(page * PAGE, 0, 0, "v2"));
        assert!(asks <= 2, "asks stop: {asks}");
        assert_eq!((p.to_check, p.check, p.total), (0, false, 300), "the count is gone and the view is all faces again");
        // Fewer than the count said: the count follows the server, the view stays.
        p.take_person(&json!({"faces_total": 300, "photos_total": 120, "to_check": 69}));
        p.open_to_check();
        run(&mut p, 5, |_, page| check_page(page * PAGE, 4, 4, "v3"));
        assert_eq!((p.to_check, p.check, p.total, p.held()), (4, true, 4, 4));
    }

    #[test]
    fn faces_that_keep_changing_never_make_the_grid_ask_forever() {
        // Every answer carries a new version (faces changing under us): asking stops after a few restarts.
        let mut p = Pages::default();
        p.open("p1");
        p.take_person(&json!({"faces_total": 300, "photos_total": 120, "to_check": 600}));
        p.open_to_check();
        let asks = run(&mut p, 1000, |f, page| check_page(page * PAGE, PAGE, 600, &format!("v{f}-{page}")));
        assert!(asks <= 3 * (MAX_RESTARTS as usize + 2), "bounded: {asks}");
        assert!(p.failed, "Try again is offered");
        // A steady answer after Try again: the faces come.
        p.failed = false;
        run(&mut p, 5, |_, page| check_page(page * PAGE, PAGE, 600, "steady"));
        assert_eq!((p.held(), p.restarts, p.failed), (400, 0, false));
    }

    #[test]
    fn confirming_selected_faces_drops_the_count_at_once_and_ends_the_view_at_zero() {
        let mut p = Pages::default();
        p.open("p1");
        p.take_person(&json!({"faces_total": 100, "photos_total": 50, "to_check": 69, "sure_line": 60}));
        p.open_to_check();
        run(&mut p, 2, |_, page| check_page(page * PAGE, 69, 69, "v1"));
        assert_eq!(p.marked(), 69);
        p.confirmed(&(0..10).collect::<Vec<i64>>());
        assert_eq!((p.to_check, p.total, p.check), (59, 59, true));
        p.confirmed(&(0..69).collect::<Vec<i64>>());
        assert_eq!((p.to_check, p.check, p.total), (0, false, 100));
        // Out of the check view: confirming faces above the line changes nothing.
        p.take_person(&json!({"faces_total": 100, "photos_total": 50, "to_check": 5, "sure_line": 60}));
        run(&mut p, 2, |_, page| page_with_sure(page * PAGE, 100));
        p.confirmed(&[90, 91]);
        assert_eq!((p.to_check, p.check, p.total), (5, false, 100));
    }

    fn page_with_sure(from: usize, total: usize) -> Json {
        let faces: Vec<Json> = (from..total.min(from + PAGE))
            .map(|i| json!({"face": i, "id": format!("p{i}"), "v": "t", "box": [0.1, 0.1, 0.2, 0.2], "sure": if i < 5 { 10 } else { 90 }}))
            .collect();
        json!({"total": total, "from": from, "faces": faces, "version": "a"})
    }
}
