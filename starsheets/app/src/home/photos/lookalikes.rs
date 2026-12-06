//! Photos > Duplicates > Look-alikes (card #199 PR-b): smaller, re-saved, turned and edited
//! copies of a picture, grouped around a best copy. Server: `GET /api/photos/lookalikes`
//! (crates/server/src/photos/lookalike_route.rs). Ticked copies go to the Drive's bin (Undo works).

use egui::{Color32, RichText, Sense, Ui, vec2};
use serde_json::{Value as Json, json};

use super::albums::{post, post_get};
use super::dups::human;
use super::keepdetails::{self as kd, Preview};
use super::{PhotoMode, Pic, SMALL, cover_uv};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// One picture in a look-alike group.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct LPic {
    pub pic: Pic,
    pub best: bool,
    pub ticked: bool,
    pub can_bin: bool,
    pub why_not: Option<String>,
    pub reason: String,
    /// Exact copies of this picture (same content) inside the folder: they go with it.
    pub copies: Vec<String>,
    pub all_size: u64,
    /// The folder it is in, as the Drive shows it to me (card 218).
    pub folder: String,
    pub w: u64,
    pub h: u64,
}

#[derive(Clone, Debug, Default)]
pub(in crate::home) struct LGroup {
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // read by the wasm test hook
    pub key: String,
    pub kind: String,
    pub pics: Vec<LPic>,
    pub pairs: Json,
    /// What Keep will put in the kept copy (card 260), asked for `preview_for` (best, bins, choices).
    pub preview: Option<Preview>,
    pub preview_for: String,
    /// The person's own choices in Compare details: field -> the copy whose value goes in.
    pub choose: std::collections::BTreeMap<String, String>,
}

impl LGroup {
    /// An Exact copies group in the same shape: the first copy is kept, every other copy I may
    /// bin is ticked (card 288: both tabs use the Keep details screens in keepui.rs).
    pub fn from_exact(g: &super::dups::Group) -> LGroup {
        let key = format!("x:{}", g.pics.first().map(|(p, _, _)| p.id.as_str()).unwrap_or(""));
        let pics = g
            .pics
            .iter()
            .enumerate()
            .map(|(i, (p, folder, can_bin))| LPic {
                pic: p.clone(),
                best: i == 0,
                ticked: i > 0 && *can_bin,
                can_bin: *can_bin,
                folder: folder.clone(),
                all_size: p.size,
                ..LPic::default()
            })
            .collect();
        LGroup { key, kind: "exact".into(), pics, ..LGroup::default() }
    }
    pub fn best_id(&self) -> Option<String> {
        self.pics.iter().find(|p| p.best).map(|p| p.pic.id.clone())
    }
    /// The Keep (and preview) body for this group as it stands now, `etag` when known.
    pub fn keep_body(&self, etag: &str) -> Option<Json> {
        let keep = self.best_id()?;
        let bins = self.bin_ids();
        (!bins.is_empty()).then(|| kd::keep_body(&keep, &bins, etag, &self.choose))
    }
    /// Files "Keep best, bin N" moves to the bin: ticked pictures and their exact copies.
    pub fn bin_ids(&self) -> Vec<String> {
        self.pics
            .iter()
            .filter(|p| p.ticked && !p.best && p.can_bin)
            .flat_map(|p| std::iter::once(p.pic.id.clone()).chain(p.copies.iter().cloned()))
            .collect()
    }
    /// The group chip: "could free X", or why not when no copy may be binned (card 288).
    pub fn free_chip(&self) -> String {
        let any_bin = self.pics.iter().any(|p| !p.best && p.can_bin);
        if !any_bin && self.pics.iter().any(|p| !p.best) {
            "nothing to free: not yours to bin".into()
        } else {
            format!("could free {}", human(self.free()))
        }
    }
    pub fn free(&self) -> u64 {
        self.pics.iter().filter(|p| p.ticked && !p.best && p.can_bin).map(|p| p.all_size).sum()
    }
    /// "Make best copy": the badge moves; the old best copy is ticked if it may be binned.
    pub fn make_best(&mut self, i: usize) {
        if i >= self.pics.len() {
            return;
        }
        for (k, p) in self.pics.iter_mut().enumerate() {
            if k == i {
                p.best = true;
                p.ticked = false;
            } else if p.best {
                p.best = false;
                p.ticked = p.can_bin && p.why_not.is_none();
            }
        }
    }
}

#[derive(Default)]
pub(in crate::home) struct Looks {
    pub asked: Option<String>,
    pub loaded: bool,
    pub enabled: bool,
    pub ai_on: bool,
    /// Sketched pictures, all pictures, pairs waiting for the close check.
    pub checking: (i64, i64, i64),
    /// Held behind an Rc: drawing takes a cheap handle, not a copy of every group each frame.
    pub groups: std::rc::Rc<Vec<LGroup>>,
    pub page: super::dups::Paging,
    pub hidden: Vec<LGroup>,
    pub show_hidden: bool,
    /// The last "Not duplicates" (its pairs), for the Undo bar.
    pub undo: Option<(Json, f64)>,
    /// Compare details open: the group and the choices being made (Save keeps them).
    pub compare: Option<(usize, std::collections::BTreeMap<String, String>)>,
    /// The Keep toast: its words, the Undo body (None after Undo) and when it goes.
    pub kept: Option<(String, Option<Json>, f64)>,
    /// Compare details was opened from the Exact copies tab (its groups are `Dups::exact`).
    pub compare_exact: bool,
}

fn parse(g: &Json) -> LGroup {
    let pics = PhotoMode::parse_pics(g);
    let raw = g["photos"].as_array().cloned().unwrap_or_default();
    LGroup {
        key: g["key"].as_str().unwrap_or("").into(),
        kind: g["kind"].as_str().unwrap_or("").into(),
        pairs: g["pairs"].clone(),
        preview: None,
        preview_for: String::new(),
        choose: Default::default(),
        pics: pics
            .into_iter()
            .zip(raw)
            .map(|(pic, j)| LPic {
                pic,
                best: j["best"].as_bool().unwrap_or(false),
                ticked: j["ticked"].as_bool().unwrap_or(false),
                can_bin: j["can_bin"].as_bool().unwrap_or(false),
                why_not: j["why_not"].as_str().map(str::to_string),
                reason: j["reason"].as_str().unwrap_or("").into(),
                copies: j["copies"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_string)).collect(),
                all_size: j["size"].as_u64().unwrap_or(0) + j["copies_size"].as_u64().unwrap_or(0),
                folder: j["where"].as_str().unwrap_or("").into(),
                w: j["pixels"][0].as_u64().unwrap_or(0),
                h: j["pixels"][1].as_u64().unwrap_or(0),
            })
            .collect(),
    }
}

impl Looks {
    pub fn take(&mut self, folder: &str, v: &Json) {
        if self.asked.as_deref() != Some(folder) {
            return;
        }
        self.loaded = true;
        self.enabled = v["enabled"].as_bool().unwrap_or(false);
        self.ai_on = v["ai_tags"] == "on";
        let c = &v["checking"];
        self.checking = (c["done"].as_i64().unwrap_or(0), c["total"].as_i64().unwrap_or(0), c["waiting"].as_i64().unwrap_or(0));
        let page: Vec<LGroup> = v["groups"].as_array().into_iter().flatten().map(parse).collect();
        let n = page.len();
        let groups = std::rc::Rc::make_mut(&mut self.groups);
        if v["offset"].as_u64().unwrap_or(0) == 0 {
            groups.clear();
        }
        groups.extend(page);
        self.page.take(v, n);
        self.hidden = v["hidden"].as_array().into_iter().flatten().map(parse).collect();
    }

    pub fn free(&self) -> u64 {
        self.groups.iter().map(LGroup::free).sum()
    }

    /// The server's preview for a group, if it is still the one asked for.
    pub fn take_preview(&mut self, key: &str, sig: &str, v: &Json) {
        if let Some(g) = std::rc::Rc::make_mut(&mut self.groups).iter_mut().find(|g| g.key == key && g.preview_for == sig) {
            g.preview = Some(Preview::parse(v));
        }
    }

    /// "Keep best, bin N": the files to bin; the group goes (the screen now asks the server: keepui.rs).
    #[cfg(test)]
    pub fn keep_best(&mut self, g: usize) -> Option<Vec<String>> {
        let ids = self.groups.get(g)?.bin_ids();
        if ids.is_empty() {
            return None;
        }
        std::rc::Rc::make_mut(&mut self.groups).remove(g);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        Some(ids)
    }

    /// "Not duplicates": the group moves to the hidden list; returns its pairs.
    pub fn dismiss(&mut self, g: usize) -> Option<Json> {
        if g >= self.groups.len() {
            return None;
        }
        let grp = std::rc::Rc::make_mut(&mut self.groups).remove(g);
        self.page.total = self.page.total.saturating_sub(1);
        self.page.sent = self.page.sent.saturating_sub(1);
        let pairs = grp.pairs.clone();
        self.hidden.push(grp);
        Some(pairs)
    }

    /// "Show again" (or Undo): a hidden group comes back, found by its pairs.
    pub fn show_again(&mut self, pairs: &Json) -> bool {
        let Some(i) = self.hidden.iter().position(|h| &h.pairs == pairs) else { return false };
        let grp = self.hidden.remove(i);
        std::rc::Rc::make_mut(&mut self.groups).push(grp);
        self.page.total += 1;
        self.page.sent += 1;
        true
    }

    #[cfg(target_arch = "wasm32")]
    pub fn test_state(&self) -> Json {
        let g = |g: &LGroup| {
            json!({"key": g.key, "kind": g.kind, "bin_n": g.bin_ids().len(), "free": g.free(),
                "photos": g.pics.iter().map(|p| json!({"id": p.pic.id, "name": p.pic.name, "best": p.best, "ticked": p.ticked,
                    "can_bin": p.can_bin, "folder": p.folder, "why_not": p.why_not, "reason": p.reason, "copies": p.copies.len()})).collect::<Vec<_>>(),
                "summary": g.preview.as_ref().map(kd::summary), "choose": g.choose, "etag": g.preview.as_ref().map(|p| p.etag.clone())})
        };
        json!({"loaded": self.loaded, "enabled": self.enabled, "ai_on": self.ai_on, "free": self.free(),
            "checking": [self.checking.0, self.checking.1, self.checking.2], "total": self.page.total, "sent": self.page.sent, "more": self.page.more(), "show_hidden": self.show_hidden, "undo": self.undo.is_some(),
            "compare": self.compare.as_ref().map(|c| json!({"group": c.0, "choose": c.1})), "kept": self.kept.as_ref().map(|k| json!({"text": k.0, "undo": k.1.is_some()})),
            "groups": self.groups.iter().map(g).collect::<Vec<_>>(), "hidden": self.hidden.iter().map(g).collect::<Vec<_>>()})
    }
}

/// A look-alike tile's picture size and the rows under it (mockup: two lines ~16 px apart).
const TILE_W: f32 = 180.0;
const PIC_H: f32 = 120.0;
const LINE: f32 = 16.0;
/// The tick row, plus one dim line under it for why a copy is left (card 259).
const ROW_H: f32 = 22.0 + LINE;
/// The "Make best copy" link's real height: house::link is a frameless button with the shared
/// BUTTON_HEIGHT minimum, so a ROW_H row let it hang 14 px out of the tile and a wrapped row started
/// 2 px under it (measured 2026-12-02: link rect 36 px tall).
const LINK_H: f32 = house::BUTTON_HEIGHT;
/// Lines kept for the reason under the size line (every tile keeps both, so ticks line up in a row).
const WHY_ROWS: usize = 2;
/// A tile's height with `rows` date / place / camera lines under the folder line (card 260; only the
/// rows some copy has a value for, card 288: kd::rows).
fn tile_h(rows: usize) -> f32 {
    PIC_H + house::XS + 2.0 + (2.0 + rows as f32 + WHY_ROWS as f32) * LINE + house::XS + ROW_H + LINK_H
}

enum Act {
    Open(usize, usize),
    Tick(usize, usize, bool),
    Best(usize, usize),
    Keep(usize),
    Dismiss(usize),
    ShowAgain(usize),
    Compare(usize),
}

impl PhotoMode {
    /// The Look-alikes tab body (under the Duplicates tabs).
    pub(super) fn looks_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let dim = |t: &str| RichText::new(t.to_string()).size(house::BODY).color(theme::text_dim());
        let l = &self.dups.look;
        if !l.loaded {
            ui.label(dim("Looking for look-alikes…"));
            return;
        }
        if !l.enabled {
            ui.label(dim("Turn Photos on for a folder first (Photos tab)."));
            return;
        }
        self.ask_previews(&ctx, store);
        let l = &self.dups.look;
        let n = l.page.total;
        let summary = if n == 0 {
            "No look-alikes found.".to_string()
        } else {
            format!(
                "{n} {} of look-alike pictures across your Photos folders; binning the ticked copies frees {}",
                if n == 1 { "group" } else { "groups" },
                human(l.free())
            )
        };
        ui.label(RichText::new(summary).size(house::BODY).color(theme::text()));
        let (done, total, waiting) = l.checking;
        if done < total || waiting > 0 {
            ui.label(dim(&format!("Still checking {} of {} pictures; more may appear.", done.max(0), total.max(0))));
        }
        if !l.ai_on {
            ui.label(dim("Turn on AI tags to also find cropped copies and strong colour changes (the owner can turn on AI tags)."));
        }
        ui.add_space(house::S);
        let mut act = None;
        let look = theme::look();
        let groups = std::rc::Rc::clone(&self.dups.look.groups);
        let mut more = false;
        let hidden = self.dups.look.hidden.clone();
        let show_hidden = self.dups.look.show_hidden;
        let mut toggle_hidden = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (gi, g) in groups.iter().enumerate() {
                let frame = house::card_outlined_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // The actions sit at the right of the title row while they fit; on a narrow window
                    // they move to their own row (right-aligned) instead of running over the chips
                    // (verify 2026-12-02, 640 wide: "could free" ran under "Not duplicates").
                    let actions = |ui: &mut egui::Ui| -> (Option<Act>, f32) {
                        let mut act = None;
                        let inner = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let bn = g.bin_ids().len();
                            let r = if bn == 0 {
                                ui.add_enabled(false, house::primary_off("Nothing to bin"))
                            } else {
                                ui.add(house::primary(&format!("Keep best, bin {bn}")))
                            };
                            house::target(&ctx, &format!("look:keep:{gi}"), r.rect);
                            if r.clicked() {
                                act = Some(Act::Keep(gi));
                            }
                            let r = ui.add(house::link("Not duplicates"));
                            house::target(&ctx, &format!("look:not:{gi}"), r.rect);
                            if r.clicked() {
                                act = Some(Act::Dismiss(gi));
                            }
                            r.rect.left()
                        });
                        (act, inner.response.rect.right() - inner.inner)
                    };
                    // Width the actions took last frame (first frame: a generous guess).
                    let wid = ui.scope_id().with(("look-actions-w", gi));
                    let need = ui.data(|d| d.get_temp::<f32>(wid)).unwrap_or(280.0);
                    let mut below = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&g.kind).size(house::BODY).strong().color(theme::text()));
                        let _ = ui.add(starbase_design::ui::chip(look, &format!("{} pictures", g.pics.len()), false));
                        let r = ui.add(starbase_design::ui::chip(look, &g.free_chip(), false));
                        house::target(&ctx, &format!("look:free:{gi}"), r.rect);
                        if ui.available_width() >= need + house::L {
                            let (a, w) = actions(ui);
                            if a.is_some() {
                                act = a;
                            }
                            ui.data_mut(|d| d.insert_temp(wid, w));
                        } else {
                            below = true;
                        }
                    });
                    if below {
                        ui.horizontal(|ui| {
                            let (a, w) = actions(ui);
                            if a.is_some() {
                                act = a;
                            }
                            ui.data_mut(|d| d.insert_temp(wid, w));
                        });
                    }
                    if let Some(p) = &g.preview {
                        ui.add_space(house::S);
                        if self.summary_box(ui, (false, gi), p) {
                            act = Some(Act::Compare(gi));
                        }
                    }
                    ui.add_space(house::S);
                    // Tiles wrap onto new rows (shared card_row: how many fit), every tile the same
                    // fixed rows under the picture so the lines sit on one baseline across a row.
                    let gap = house::L;
                    let (per_row, _) = starbase_design::ui::card_row(ui.available_width(), gap, TILE_W, g.pics.len());
                    for (ri, row) in g.pics.chunks(per_row.max(1)).enumerate() {
                        if ri > 0 {
                            // A wrapped row starts the same gap below the row above as tiles sit apart.
                            ui.add_space((gap - ui.spacing().item_spacing.y).max(0.0));
                        }
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing = vec2(gap, gap);
                            for (k, p) in row.iter().enumerate() {
                                let pi = ri * per_row.max(1) + k;
                                if let Some(a) = self.look_tile(ui, store, gi, pi, p) {
                                    act = Some(a);
                                }
                            }
                        });
                    }
                });
                house::target(&ctx, &format!("look:group:{gi}"), frame.response.rect);
                ui.add_space(house::M);
            }
            more = Self::more_button(ui, "look", self.dups.look.page);
            if !hidden.is_empty() {
                let r = ui.add(house::link(&if show_hidden {
                    "Hide groups marked not duplicates".to_string()
                } else {
                    format!("Show groups marked not duplicates ({})", hidden.len())
                }));
                house::target(&ctx, "look:hidden-link", r.rect);
                if r.clicked() {
                    toggle_hidden = true;
                }
                if show_hidden {
                    for (hi, g) in hidden.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let names: Vec<&str> = g.pics.iter().map(|p| p.pic.name.as_str()).collect();
                            ui.label(RichText::new(format!("{}: {}", g.kind, names.join(", "))).size(house::BODY).color(theme::text_dim()));
                            let r = ui.add(house::link("Show again"));
                            house::target(&ctx, &format!("look:show-again:{hi}"), r.rect);
                            if r.clicked() {
                                act = Some(Act::ShowAgain(hi));
                            }
                        });
                    }
                }
            }
        });
        if toggle_hidden {
            self.dups.look.show_hidden = !show_hidden;
        }
        let now = ctx.input(|i| i.time);
        match act {
            Some(Act::Open(g, i)) => {
                // The same viewer as the grid (dups.rs): the grid's own list comes back on close.
                let pics: Vec<Pic> = groups[g].pics.iter().map(|p| p.pic.clone()).collect();
                self.open_from_dups(pics, i);
            }
            Some(Act::Tick(g, i, on)) => {
                if let Some(p) = std::rc::Rc::make_mut(&mut self.dups.look.groups).get_mut(g).and_then(|g| g.pics.get_mut(i)) {
                    p.ticked = on;
                }
            }
            Some(Act::Best(g, i)) => {
                if let Some(grp) = std::rc::Rc::make_mut(&mut self.dups.look.groups).get_mut(g) {
                    grp.make_best(i);
                }
            }
            Some(Act::Keep(g)) => {
                // One Keep call (card 260): details go into the kept copy, then the others go to the bin.
                let grp = &groups[g];
                let etag = grp.preview.as_ref().map_or("", |p| p.etag.as_str());
                if let (Some(body), Some(keep)) = (grp.keep_body(etag), grp.best_id()) {
                    post_get(&ctx, store, &self.library_inbox, "api/photos/duplicates/keep", body, move |v| super::Got::DupKept(keep, v));
                }
            }
            Some(Act::Compare(g)) => {
                self.dups.look.compare_exact = false;
                self.dups.look.compare = Some((g, groups[g].choose.clone()));
            }
            Some(Act::Dismiss(g)) => {
                if let Some(pairs) = self.dups.look.dismiss(g) {
                    post(&ctx, store, &self.library_inbox, "api/photos/lookalikes/dismiss", json!({ "pairs": pairs }));
                    let until = starbase_design::ui::Message::new(now, "photos-looks", "", Some("Undo")).until;
                    self.dups.look.undo = Some((pairs, until));
                }
            }
            Some(Act::ShowAgain(h)) => {
                if let Some(pairs) = hidden.get(h).map(|g| g.pairs.clone())
                    && self.dups.look.show_again(&pairs)
                {
                    post(&ctx, store, &self.library_inbox, "api/photos/lookalikes/undismiss", json!({ "pairs": pairs }));
                }
            }
            None => {}
        }
        if more {
            self.ask_dups(&ctx, store, 1, self.dups.look.page.sent);
        }
        self.looks_note(&ctx, store);
        self.compare_ui(&ctx);
        self.kept_note(&ctx, store);
    }

    /// The shared message bar after "Not duplicates": "Marked as not duplicates · Undo".
    /// One look-alike tile: the picture (Best copy badge on it), then fixed rows under it: size,
    /// reason, the tick (or why it is not ticked) and "Make best copy". Tapping the picture opens
    /// the viewer.
    fn look_tile(&mut self, ui: &mut Ui, store: &Backend, gi: usize, pi: usize, p: &LPic) -> Option<Act> {
        let ctx = ui.ctx().clone();
        let look = theme::look();
        let mut act = None;
        let rows = kd::rows(self.dups.look.groups.get(gi).and_then(|g| g.preview.as_ref())).len();
        let (tile, _) = ui.allocate_exact_size(vec2(TILE_W, tile_h(rows)), Sense::hover());
        let rect = egui::Rect::from_min_size(tile.min, vec2(TILE_W, PIC_H));
        let resp = ui.interact(rect, ui.scope_id().with(("look-pic", gi, pi)), Sense::click());
        house::target(&ctx, &format!("look:pic:{gi}:{pi}"), rect);
        let painter = ui.painter_at(tile);
        painter.rect_filled(rect, 8, theme::menu_hover());
        self.want_id(&ctx, store, &p.pic.id, p.pic.v.as_deref(), SMALL);
        let frame = self.frame;
        if let Some(t) = self.tex.get(&(p.pic.id.clone(), SMALL), frame) {
            let [tw, th] = t.size();
            painter.image(t.id(), rect, cover_uv(tw as f32 * PIC_H / TILE_W, th as f32), Color32::WHITE);
        }
        if resp.clicked() {
            act = Some(Act::Open(gi, pi));
        }
        if p.best {
            let at = egui::Rect::from_min_size(rect.min + vec2(house::S, house::S), vec2(84.0, 22.0));
            // A child Ui, not ui.put: put allocates in the row and moves its cursor back to the
            // badge's right edge, so the next tile was drawn over this one.
            let r = ui.new_child(egui::UiBuilder::new().max_rect(at)).add(starbase_design::ui::chip(look, "Best copy", true));
            house::target(&ctx, &format!("look:badge:{gi}"), r.rect);
        }
        // Text lines LINE apart, painted (not widgets: nothing steals the picture's click).
        let font = egui::FontId::proportional(house::NOTE);
        let y0 = rect.bottom() + house::XS + 2.0;
        let size = format!("{} × {} · {}", p.w, p.h, human(p.pic.size));
        painter.text(egui::pos2(tile.left(), y0), egui::Align2::LEFT_TOP, size, font.clone(), theme::text());
        // The folder it is in (card 218), the same line as Exact copies; full path on hover.
        let at = egui::Rect::from_min_size(egui::pos2(tile.left(), y0 + LINE), vec2(TILE_W, LINE));
        painter.text(at.min, egui::Align2::LEFT_TOP, super::dups::where_line(&p.folder), font.clone(), theme::text_dim());
        house::target(&ctx, &format!("look:where:{gi}:{pi}"), at);
        ui.interact(at, egui::Id::unique(("look-where", gi, pi)), Sense::hover()).on_hover_text(&p.folder);
        self.detail_lines(ui, &painter, (false, gi, pi), p, (tile.left(), y0 + 2.0 * LINE));
        let y0 = y0 + rows as f32 * LINE;
        let mut why = p.reason.clone();
        if !p.copies.is_empty() {
            why = format!("{why} · +{} exact {}", p.copies.len(), if p.copies.len() == 1 { "copy" } else { "copies" });
        }
        // The reason wraps onto up to WHY_ROWS lines inside the tile (it was clipped at the tile edge:
        // "Cropped (about 30% cut), black ar", verify 2026-12-03); anything longer ends in "…".
        let mut job = egui::text::LayoutJob::simple(why, font.clone(), theme::text_dim(), TILE_W);
        job.wrap.max_rows = WHY_ROWS;
        let galley = painter.layout_job(job);
        let why_rect = egui::Rect::from_min_size(egui::pos2(tile.left(), y0 + 2.0 * LINE), galley.size());
        house::target(&ctx, &format!("look:why:{gi}:{pi}"), why_rect);
        painter.galley(why_rect.min, galley, theme::text_dim());
        if p.best {
            return act;
        }
        let tick_row = egui::Rect::from_min_size(egui::pos2(tile.left(), y0 + (2.0 + WHY_ROWS as f32) * LINE + house::XS), vec2(TILE_W, ROW_H));
        let link_row = egui::Rect::from_min_size(tick_row.left_bottom(), vec2(TILE_W, LINK_H));
        // Rows are child Uis (new_child), never scope_builder/put: those allocate in the tile row and
        // move its cursor back, so the next tile was drawn over this one (verify 2026-12-02).
        let left = |r| egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center));
        if p.can_bin {
            let ui = &mut ui.new_child(left(egui::Rect::from_min_size(tick_row.min, vec2(TILE_W, 22.0))));
            let mut on = p.ticked;
            // Always the same words (card 259, James: "Ticked: goes to the bin" was confusing). A copy left
            // unticked on purpose (album, starred...) says why on the dim line under the box.
            let r = ui.checkbox(&mut on, RichText::new("Bin this copy").size(house::NOTE));
            house::target(&ctx, &format!("look:tick:{gi}:{pi}"), r.rect);
            if r.changed() {
                act = Some(Act::Tick(gi, pi, on));
            }
            if let Some(w) = p.why_not.as_ref().filter(|_| !p.ticked) {
                let mut job = egui::text::LayoutJob::simple(w.clone(), font.clone(), theme::text_dim(), TILE_W);
                job.wrap.max_rows = 1;
                let galley = painter.layout_job(job);
                let at = egui::Rect::from_min_size(egui::pos2(tile.left(), tick_row.top() + 22.0), galley.size());
                house::target(&ctx, &format!("look:note:{gi}:{pi}"), at);
                painter.galley(at.min, galley, theme::text_dim());
            }
        } else if let Some(w) = &p.why_not {
            // No tick box: not yours to bin ("Stays: shared with you"), one dim line, inside the column.
            let mut job = egui::text::LayoutJob::simple(w.clone(), font.clone(), theme::text_dim(), TILE_W);
            job.wrap.max_rows = 1;
            let galley = painter.layout_job(job);
            let at = egui::Rect::from_min_size(egui::pos2(tile.left(), tick_row.top() + (22.0 - galley.size().y) / 2.0), galley.size());
            house::target(&ctx, &format!("look:note:{gi}:{pi}"), at);
            painter.galley(at.min, galley, theme::text_dim());
        }
        {
            let ui = &mut ui.new_child(left(link_row));
            let r = ui.add(house::link("Make best copy"));
            house::target(&ctx, &format!("look:best:{gi}:{pi}"), r.rect);
            if r.clicked() {
                act = Some(Act::Best(gi, pi));
            }
        }
        act
    }

    fn looks_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some((pairs, until)) = self.dups.look.undo.clone() else { return };
        let mut msg = Some(starbase_design::ui::Message {
            text: "Marked as not duplicates".into(),
            action: Some("Undo".into()),
            owner: "photos-looks".into(),
            until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            self.dups.look.undo = None;
            if self.dups.look.show_again(&pairs) {
                post(ctx, store, &self.library_inbox, "api/photos/lookalikes/undismiss", json!({ "pairs": pairs }));
            }
        } else if out.closed || msg.is_none() {
            self.dups.look.undo = None;
        } else if let (Some(u), Some(m)) = (self.dups.look.undo.as_mut(), msg) {
            u.1 = m.until;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pic(id: &str, best: bool, ticked: bool, can_bin: bool) -> LPic {
        LPic { pic: Pic { id: id.into(), size: 100, ..Pic::default() }, best, ticked, can_bin, all_size: 100, ..LPic::default() }
    }

    #[test]
    fn untick_make_best_keep_and_undo() {
        let mut l = Looks::default();
        let mut c = pic("c", false, true, true);
        c.copies = vec!["c2".into()];
        c.all_size = 200;
        std::rc::Rc::make_mut(&mut l.groups).push(LGroup {
            key: "k".into(),
            pairs: json!([["x", "y"]]),
            pics: vec![pic("a", true, false, true), pic("b", false, true, true), c],
            ..LGroup::default()
        });
        assert_eq!(l.groups[0].bin_ids(), vec!["b", "c", "c2"], "exact copies go with their picture");
        assert_eq!(l.free(), 300);
        std::rc::Rc::make_mut(&mut l.groups)[0].pics[1].ticked = false;
        assert_eq!(l.groups[0].bin_ids().len(), 2, "unticking drops the count");
        std::rc::Rc::make_mut(&mut l.groups)[0].make_best(2);
        assert!(l.groups[0].pics[2].best && !l.groups[0].pics[0].best && l.groups[0].pics[0].ticked);
        let pairs = l.dismiss(0).unwrap();
        assert!(l.groups.is_empty() && l.hidden.len() == 1);
        assert!(l.show_again(&pairs));
        assert_eq!(l.groups.len(), 1);
        assert_eq!(l.keep_best(0).unwrap(), vec!["a"]);
        assert!(l.groups.is_empty());
    }

    #[test]
    fn the_free_chip_says_why_nothing_can_be_freed() {
        let mut g = LGroup { pics: vec![pic("a", true, false, true), pic("b", false, false, false)], ..LGroup::default() };
        assert_eq!(g.free_chip(), "nothing to free: not yours to bin");
        g.pics[1].can_bin = true;
        g.pics[1].ticked = true;
        assert!(g.free_chip().starts_with("could free "));
    }

    #[test]
    fn view_only_pictures_are_never_binned() {
        let g = LGroup { pics: vec![pic("a", true, false, true), pic("b", false, true, false)], ..LGroup::default() };
        assert!(g.bin_ids().is_empty());
    }
}
