//! Photos > Duplicates: the one group card and the one picture tile both tabs draw (card 302).
//! Exact copies (dups.rs; its groups as `LGroup`s in `Dups::exact`) and Look-alikes
//! (lookalikes.rs) differ only in the title, the secondary action and the reason words. Groups
//! outside the visible part of the list only take their height (nothing drawn, no thumbnails asked).

use std::rc::Rc;

use egui::{Color32, RichText, Sense, Ui, vec2};

use super::albums::post_get;
use super::dups::{human, where_line};
use super::keepdetails as kd;
use super::lookalikes::{LGroup, LPic};
use super::{Got, PhotoMode, Pic, SMALL, cover_uv};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// A tile's picture size and the rows under it (mockup: lines ~16 px apart).
const TILE_W: f32 = 180.0;
const PIC_H: f32 = 120.0;
const LINE: f32 = 16.0;
/// The tick row, plus one dim line under it for why a copy is left (card 259).
const ROW_H: f32 = 22.0 + LINE;
/// The "Make best copy" link's real height: house::link is a frameless button with the shared
/// BUTTON_HEIGHT minimum (measured 2026-12-02: link rect 36 px tall).
const LINK_H: f32 = house::BUTTON_HEIGHT;
/// Lines kept for the reason (every tile keeps both, so ticks line up in a row).
const WHY_ROWS: usize = 2;
/// Name, folder and size lines above the date / place / camera rows.
const HEAD_ROWS: f32 = 3.0;
/// The dim line in place of the details box when Keep adds nothing and nothing differs (Look-alikes).
pub(super) const SAME: &str = kd::SAME_TEXT;

/// A tile's height with `rows` date / place / camera lines (only the rows some copy has, kd::rows).
fn tile_h(rows: usize) -> f32 {
    PIC_H + house::XS + 2.0 + (HEAD_ROWS + rows as f32 + WHY_ROWS as f32) * LINE + house::XS + ROW_H + LINK_H
}

/// What a click on a card or tile asks for (group index, picture index).
pub(super) enum Act {
    Open(usize, usize),
    Tick(usize, usize, bool),
    Best(usize, usize),
    Keep(usize),
    /// The tab's own link at the right of the title ("Not duplicates" on Look-alikes).
    Secondary(usize),
    Compare(usize),
}

/// The line over both tabs' groups: the same words, the tab says which kind. `free` is the
/// server's total over ALL groups, not just the ones loaded.
pub(super) fn page_line(n: usize, free: u64) -> String {
    format!(
        "{} {} across your Photos folders · binning the ticked copies frees {}",
        starbase_design::ui::thousands(n as u64),
        if n == 1 { "group" } else { "groups" },
        human(free)
    )
}

/// A group's title: the server's kind on Look-alikes; where the copies are on Exact copies.
pub(super) fn title(g: &LGroup, exact: bool) -> String {
    if !exact {
        // Card 319 (design v2 B16): the neutral title when the copies differ.
        return match g.counts.as_ref().map(|c| c.kind.as_str()) {
            Some("copies") => "Look-alike copies".into(),
            _ => g.kind.clone(),
        };
    }
    let folders: std::collections::BTreeSet<&str> = g.pics.iter().map(|p| p.folder.as_str()).collect();
    if folders.len() <= 1 {
        format!("Same picture {} times in one folder", g.pics.len())
    } else {
        format!("Same picture in {} folders", folders.len())
    }
}

/// "3 versions" ("photos" when they were taken a moment apart: different photos, card 320).
fn versions_chip(c: &super::lookalikes::Counts) -> String {
    let unit = if c.kind == "moment" { ("photo", "photos") } else { ("version", "versions") };
    format!("{} {}", starbase_design::ui::thousands(c.versions), if c.versions == 1 { unit.0 } else { unit.1 })
}

/// The Keep button: "Keep best, bin 5 files" when the server counted files, else as before. `bn`
/// is what Keep sends (`bin_ids`), and the header's Bin count is the same number.
fn keep_label(g: &LGroup, bn: usize) -> String {
    if g.counts.is_some() {
        format!("Keep best, bin {}", super::lookalikes::files_word(bn as u64))
    } else {
        format!("Keep best, bin {bn}")
    }
}

/// Card 319 header rows under the title: "Keep 1 file + Bin 5 files = 6 files" (and "Goes to the
/// Bin. You can restore it." at the right), then "Why the others lost:" with one chip per reason.
fn tally_rows(ui: &mut Ui, ctx: &egui::Context, gi: usize, g: &LGroup) {
    let (Some(c), Some((keep, bin, stay))) = (g.counts.as_ref(), g.tally()) else { return };
    let dark = ui.visuals().dark_mode;
    let dim = |t: &str| RichText::new(t.to_string()).size(house::NOTE).color(theme::text_dim());
    let fw = super::lookalikes::files_word;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = house::XS;
        let r = ui.label(RichText::new(format!("Keep {}", fw(keep))).size(house::NOTE).color(starbase_design::ui::kept_colour(dark)));
        let mut rect = r.rect;
        let mut parts = vec![dim("+"), dim(&format!("Bin {}", fw(bin)))];
        if stay > 0 {
            parts.extend([dim("+"), dim(&format!("Stay {}", fw(stay)))]);
        }
        parts.push(dim(&format!("= {}", fw(c.files))));
        for t in parts {
            rect = rect.union(ui.label(t).rect);
        }
        house::target(ctx, &format!("look:tally:{gi}"), rect);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.label(dim("Goes to the Bin. You can restore it."));
            house::target(ctx, &format!("look:bin-note:{gi}"), r.rect);
        });
    });
    // Why the others lost: the server's reasons while its best copy stands; after "Make this the
    // best copy" those reasons no longer hold, so the line says what changed instead.
    let moved = g.pics.iter().any(|p| p.best != p.server_best);
    if c.lost.is_empty() && !moved {
        return;
    }
    ui.add_space(house::XS);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = house::S;
        ui.label(dim("Why the others lost:"));
        let amber = starbase_design::ui::warning_colour(dark);
        if moved {
            let r = ui.add(starbase_design::ui::tone_chip("You chose another copy", amber));
            house::target(ctx, &format!("look:lost:{gi}:chosen"), r.rect);
            return;
        }
        for (key, n) in &c.lost {
            let unit = if *n == 1 { "version" } else { "versions" };
            let r = ui.add(starbase_design::ui::tone_chip(&format!("{} · {n} {unit}", super::lookalikes::lost_words(key)), amber));
            house::target(ctx, &format!("look:lost:{gi}:{key}"), r.rect);
        }
    });
}

/// The tab's link at the right of the title, if it has one.
fn secondary(exact: bool) -> Option<&'static str> {
    // Exact copies: "Keep all" hides a group kept on purpose (James 7 Dec, Q2), with Undo.
    Some(if exact { "Keep all" } else { "Not duplicates" })
}

/// A file name that fits a tile: shortened in the middle so the extension stays visible.
pub(super) fn name_line(name: &str) -> String {
    const MAX: usize = 26;
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= MAX {
        return name.to_string();
    }
    let ext = name.rfind('.').map(|i| &name[i..]).filter(|e| e.chars().count() <= 6).unwrap_or("");
    let stem = &chars[..chars.len() - ext.chars().count()];
    let keep = MAX - 1 - ext.chars().count();
    let head = keep * 2 / 3;
    let tail = keep - head;
    format!("{}…{}{ext}", stem[..head].iter().collect::<String>(), stem[stem.len() - tail..].iter().collect::<String>())
}

/// A link inside a line of text: a clickable label, so it sits on the text's baseline (a
/// house::link button is BUTTON_HEIGHT tall and hung ~10 px low in the details box).
pub(super) fn inline_link(ui: &mut Ui, text: &str) -> egui::Response {
    let colour = ui.visuals().hyperlink_color;
    ui.add(egui::Label::new(RichText::new(text).size(house::BODY).color(colour)).sense(Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One painted line of a tile, also named for screen readers (and tests); `hover`: full text.
fn line(ui: &Ui, painter: &egui::Painter, id: egui::Id, pos: egui::Pos2, text: &str, colour: Color32, hover: Option<&str>) -> egui::Rect {
    let r = painter.text(pos, egui::Align2::LEFT_TOP, text, egui::FontId::proportional(house::NOTE), colour);
    let resp = ui.interact(r, id, Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    if let Some(h) = hover.filter(|h| *h != text) {
        resp.on_hover_text(h);
    }
    r
}

/// A group's height before it was ever drawn (then its real height is remembered).
fn estimate(width: f32, g: &LGroup) -> f32 {
    let rows = kd::rows(g.preview.as_ref()).len();
    let (per_row, _) = starbase_design::ui::card_row((width - 2.0 * house::L).max(TILE_W), house::L, TILE_W, g.pics.len());
    let lines = g.pics.len().div_ceil(per_row.max(1)) as f32;
    let boxh = if g.preview.is_some() { 48.0 + house::S } else { 0.0 };
    2.0 * house::L + house::BUTTON_HEIGHT + house::S + boxh + lines * tile_h(rows) + (lines - 1.0).max(0.0) * house::L
}

impl PhotoMode {
    /// Every group of one tab, inside the tab's scroll area. A group outside the visible part only
    /// takes its height (remembered from when it was drawn, else estimated): 100 groups cost what
    /// is on screen, and only visible tiles ask for thumbnails.
    pub(super) fn dup_groups(&mut self, ui: &mut Ui, store: &Backend, exact: bool, groups: &[LGroup]) -> Option<Act> {
        let mut act = None;
        let clip = ui.clip_rect();
        for (gi, g) in groups.iter().enumerate() {
            let hid = egui::Id::unique(("dupcard-h", exact, g.key.as_str(), g.pics.len(), g.preview.is_some()));
            let h = ui.data(|d| d.get_temp::<f32>(hid)).unwrap_or_else(|| estimate(ui.available_width(), g));
            let top = ui.cursor().top();
            if top > clip.bottom() || top + h < clip.top() {
                ui.allocate_space(vec2(ui.available_width(), h));
            } else {
                let (a, real) = self.group_card(ui, store, exact, gi, g);
                if a.is_some() {
                    act = a;
                }
                ui.data_mut(|d| d.insert_temp(hid, real));
            }
            ui.add_space(house::M);
        }
        act
    }

    /// One group: title, chips and actions; the details box when it has something to say; the tiles.
    fn group_card(&mut self, ui: &mut Ui, store: &Backend, exact: bool, gi: usize, g: &LGroup) -> (Option<Act>, f32) {
        let ctx = ui.ctx().clone();
        let pre = if exact { "dups" } else { "look" };
        let look = theme::look();
        let mut act = None;
        let frame = house::card_outlined_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The actions sit at the right of the title row while they fit; on a narrow window they
            // move to their own row (right-aligned) instead of running over the chips (verify 2026-12-02).
            let actions = |ui: &mut Ui| -> (Option<Act>, f32) {
                let mut act = None;
                let inner = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let bn = g.bin_ids().len();
                    let r = if bn == 0 {
                        ui.add_enabled(false, house::primary_off("Nothing to bin"))
                    } else {
                        ui.add(house::primary(&keep_label(g, bn)))
                    };
                    house::target(&ctx, &format!("{pre}:keep:{gi}"), r.rect);
                    if r.clicked() {
                        act = Some(Act::Keep(gi));
                    }
                    let mut left = r.rect.left();
                    if let Some(s) = secondary(exact) {
                        let r = ui.add(house::link(s));
                        house::target(&ctx, &format!("{pre}:not:{gi}"), r.rect);
                        if r.clicked() {
                            act = Some(Act::Secondary(gi));
                        }
                        left = r.rect.left();
                    }
                    left
                });
                (act, inner.response.rect.right() - inner.inner)
            };
            let wid = ui.scope_id().with(("dup-actions-w", exact, gi));
            let need = ui.data(|d| d.get_temp::<f32>(wid)).unwrap_or(280.0);
            let mut below = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new(title(g, exact)).size(house::BODY).strong().color(theme::text()));
                // Card 319: versions and files are counted apart ("3 versions", "6 files").
                match g.counts.as_ref().filter(|_| !exact) {
                    Some(c) => {
                        let r = ui.add(starbase_design::ui::chip(look, &versions_chip(c), false));
                        house::target(&ctx, &format!("{pre}:versions:{gi}"), r.rect);
                        let r = ui.add(starbase_design::ui::chip(look, &super::lookalikes::files_word(c.files), false));
                        house::target(&ctx, &format!("{pre}:files:{gi}"), r.rect);
                    }
                    None => {
                        let _ = ui.add(starbase_design::ui::chip(look, &format!("{} copies", g.pics.len()), false));
                    }
                }
                let r = ui.add(starbase_design::ui::chip(look, &g.free_chip(), false));
                house::target(&ctx, &format!("{pre}:free:{gi}"), r.rect);
                if ui.available_width() >= need + house::L {
                    let (a, w) = actions(ui);
                    act = act.take().or(a);
                    ui.data_mut(|d| d.insert_temp(wid, w));
                } else {
                    below = true;
                }
            });
            if below {
                ui.horizontal(|ui| {
                    let (a, w) = actions(ui);
                    act = act.take().or(a);
                    ui.data_mut(|d| d.insert_temp(wid, w));
                });
            }
            if !exact {
                tally_rows(ui, &ctx, gi, g);
            }
            // The box only when Keep adds something or the copies differ. Nothing to say: Exact
            // copies show nothing (the files are the same); Look-alikes one dim line, as the
            // pictures themselves differ.
            if let Some(p) = &g.preview {
                let news = kd::summary(p) != [kd::SAME_TEXT.to_string()];
                if news {
                    ui.add_space(house::S);
                    if self.summary_box(ui, (exact, gi), p) {
                        act = Some(Act::Compare(gi));
                    }
                } else if !exact {
                    ui.add_space(house::S);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = house::S;
                        ui.label(RichText::new(SAME).size(house::BODY).color(theme::text_dim()));
                        if p.copies.len() > 1 {
                            let r = inline_link(ui, "Compare details");
                            house::target(&ctx, &format!("{pre}:compare:{gi}"), r.rect);
                            if r.clicked() {
                                act = Some(Act::Compare(gi));
                            }
                        }
                    });
                }
            }
            ui.add_space(house::S);
            // Tiles wrap onto new rows (shared card_row: how many fit), every tile the same fixed
            // rows under the picture so the lines sit on one baseline across a row.
            let gap = house::L;
            let rows = kd::rows(g.preview.as_ref()).len();
            let (per_row, _) = starbase_design::ui::card_row(ui.available_width(), gap, TILE_W, g.pics.len());
            for (ri, row) in g.pics.chunks(per_row.max(1)).enumerate() {
                if ri > 0 {
                    ui.add_space((gap - ui.spacing().item_spacing.y).max(0.0));
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(gap, gap);
                    for (k, p) in row.iter().enumerate() {
                        let pi = ri * per_row.max(1) + k;
                        if let Some(a) = self.dup_tile(ui, store, exact, (gi, pi, rows), p) {
                            act = Some(a);
                        }
                    }
                });
            }
        });
        house::target(&ctx, &format!("{pre}:group:{gi}"), frame.response.rect);
        (act, frame.response.rect.height())
    }

    /// One tile: the picture (Best copy badge on it; a click opens the viewer), then fixed rows:
    /// name, folder end, size, date / place / camera, reason, then "Will be kept" on the best copy
    /// or the tick (or why not) and "Make best copy" on the others.
    fn dup_tile(&mut self, ui: &mut Ui, store: &Backend, exact: bool, (gi, pi, rows): (usize, usize, usize), p: &LPic) -> Option<Act> {
        let ctx = ui.ctx().clone();
        let pre = if exact { "dups" } else { "look" };
        let look = theme::look();
        let mut act = None;
        let (tile, _) = ui.allocate_exact_size(vec2(TILE_W, tile_h(rows)), Sense::hover());
        let rect = egui::Rect::from_min_size(tile.min, vec2(TILE_W, PIC_H));
        // Screen readers hear which copy a control is for: "IMG_1.jpg in Lake trip".
        let name = p.pic.name.clone();
        let whose = match p.folder.rsplit('/').next().filter(|f| !f.is_empty()) {
            Some(f) => format!("{name} in {f}"),
            None => name.clone(),
        };
        let resp = ui.interact(rect, ui.scope_id().with((pre, "pic", gi, pi)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Open {whose}")));
        house::target(&ctx, &format!("{pre}:pic:{gi}:{pi}"), rect);
        let painter = ui.painter_at(tile);
        // Dark placeholder in both tabs (Photos is always dark; Exact copies' light grey broke it).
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
            // A child Ui, not ui.put: put moves the row's cursor back and the next tile overlapped.
            let r = ui.new_child(egui::UiBuilder::new().max_rect(at)).add(starbase_design::ui::chip(look, "Best copy", true));
            house::target(&ctx, &format!("{pre}:badge:{gi}"), r.rect);
        }
        let id = |what: &str| egui::Id::unique((pre, what, gi, pi));
        let x = tile.left();
        let y0 = rect.bottom() + house::XS + 2.0;
        let r = line(ui, &painter, id("name"), egui::pos2(x, y0), &name_line(&name), theme::text(), Some(&name));
        house::target(&ctx, &format!("{pre}:name:{gi}:{pi}"), r);
        // The END of the folder path (the part that differs between copies); full path on hover.
        let r = line(ui, &painter, id("where"), egui::pos2(x, y0 + LINE), &where_line(&p.folder), theme::text_dim(), Some(&p.folder));
        house::target(&ctx, &format!("{pre}:where:{gi}:{pi}"), r);
        // Pixels and size only: the date has its own row below (it was shown twice on Exact copies).
        let size = if p.w > 0 && p.h > 0 { format!("{} × {} · {}", p.w, p.h, human(p.pic.size)) } else { human(p.pic.size) };
        line(ui, &painter, id("size"), egui::pos2(x, y0 + 2.0 * LINE), &size, theme::text(), None);
        self.detail_lines(ui, &painter, (exact, gi, pi), p, (x, y0 + HEAD_ROWS * LINE));
        let y0 = y0 + rows as f32 * LINE;
        let mut why = if exact && !p.best && p.reason.is_empty() { "Same file".to_string() } else { p.reason.clone() };
        if !p.copies.is_empty() {
            why = format!("{why} · +{} exact {}", p.copies.len(), if p.copies.len() == 1 { "copy" } else { "copies" });
        }
        let font = egui::FontId::proportional(house::NOTE);
        if !why.is_empty() {
            // Up to WHY_ROWS lines inside the tile; anything longer ends in "…" (verify 2026-12-03).
            let mut job = egui::text::LayoutJob::simple(why.clone(), font.clone(), theme::text_dim(), TILE_W);
            job.wrap.max_rows = WHY_ROWS;
            let galley = painter.layout_job(job);
            let why_rect = egui::Rect::from_min_size(egui::pos2(x, y0 + HEAD_ROWS * LINE), galley.size());
            house::target(&ctx, &format!("{pre}:why:{gi}:{pi}"), why_rect);
            painter.galley(why_rect.min, galley, theme::text_dim());
            ui.interact(why_rect, id("why"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &why));
        }
        let tick_row = egui::Rect::from_min_size(egui::pos2(x, y0 + (HEAD_ROWS + WHY_ROWS as f32) * LINE + house::XS), vec2(TILE_W, ROW_H));
        let link_row = egui::Rect::from_min_size(tick_row.left_bottom(), vec2(TILE_W, LINK_H));
        let one_line = |text: &str| {
            let mut job = egui::text::LayoutJob::simple(text.to_string(), font.clone(), theme::text_dim(), TILE_W);
            job.wrap.max_rows = 1;
            painter.layout_job(job)
        };
        if p.best {
            let galley = one_line("Will be kept");
            let at = egui::Rect::from_min_size(egui::pos2(x, tick_row.top() + (22.0 - galley.size().y) / 2.0), galley.size());
            house::target(&ctx, &format!("{pre}:kept:{gi}"), at);
            painter.galley(at.min, galley, theme::text_dim());
            return act;
        }
        // Rows are child Uis (new_child), never scope_builder/put: those move the tile row's cursor
        // back, so the next tile was drawn over this one (verify 2026-12-02).
        let left = |r| egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center));
        if p.can_bin {
            let ui = &mut ui.new_child(left(egui::Rect::from_min_size(tick_row.min, vec2(TILE_W, 22.0))));
            let mut on = p.ticked;
            // Always the same words (card 259); a copy left unticked on purpose says why under the box.
            // Look-alikes say how many files the tick sends (the picture and its exact copies);
            // photos taken a moment apart are "photos", not copies (James 10 Dec).
            let what = match (exact, self.dups.look.groups.get(gi)) {
                (false, Some(g)) => {
                    let word = if g.counts.as_ref().is_some_and(|c| c.kind == "moment") { "photo" } else { "copy" };
                    format!("Bin this {word} ({})", super::lookalikes::files_word(1 + p.copies.len() as u64))
                }
                _ => "Bin this copy".to_string(),
            };
            let r = ui.checkbox(&mut on, RichText::new(what.clone()).size(house::NOTE));
            let now = on;
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, now, format!("{what}: {whose}")));
            house::target(&ctx, &format!("{pre}:tick:{gi}:{pi}"), r.rect);
            if r.changed() {
                act = Some(Act::Tick(gi, pi, on));
            }
            if let Some(w) = p.why_not.as_ref().filter(|_| !p.ticked) {
                let galley = one_line(w);
                let at = egui::Rect::from_min_size(egui::pos2(x, tick_row.top() + 22.0), galley.size());
                house::target(&ctx, &format!("{pre}:note:{gi}:{pi}"), at);
                // Named, so a test (and a reader) finds why the copy stays ("Left: starred").
                ui.interact(at, id("note"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, w));
                painter.galley(at.min, galley, theme::text_dim());
            }
        } else if let Some(w) = &p.why_not {
            // No tick box: not yours to bin ("Stays: shared with you"), one dim line.
            let galley = one_line(w);
            let at = egui::Rect::from_min_size(egui::pos2(x, tick_row.top() + (22.0 - galley.size().y) / 2.0), galley.size());
            house::target(&ctx, &format!("{pre}:note:{gi}:{pi}"), at);
            ui.interact(at, id("note"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, w));
            painter.galley(at.min, galley, theme::text_dim());
        }
        let ui = &mut ui.new_child(left(link_row));
        let r = ui.add(house::link("Make this the best copy")).on_hover_text("To keep both, untick \"Bin this copy\" instead.");
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Make this the best copy: {whose}")));
        house::target(&ctx, &format!("{pre}:best:{gi}:{pi}"), r.rect);
        if r.clicked() {
            act = Some(Act::Best(gi, pi));
        }
        act
    }

    /// The card and tile actions both tabs share. Returns the tab's own action (Secondary).
    pub(super) fn dup_act(&mut self, ctx: &egui::Context, store: &Backend, exact: bool, act: Act) -> Option<Act> {
        let list = if exact { &mut self.dups.exact } else { &mut self.dups.look.groups };
        match act {
            Act::Open(g, i) => {
                // The same viewer as the grid: the grid's own list comes back on close (dups.rs).
                let pics: Vec<Pic> = list.get(g)?.pics.iter().map(|p| p.pic.clone()).collect();
                self.open_from_dups(pics, i);
            }
            Act::Tick(g, i, on) => {
                if let Some(p) = Rc::make_mut(list).get_mut(g).and_then(|g| g.pics.get_mut(i)) {
                    p.ticked = on;
                }
            }
            Act::Best(g, i) => {
                if let Some(grp) = Rc::make_mut(list).get_mut(g) {
                    grp.make_best(i);
                }
            }
            Act::Keep(g) => {
                // One Keep call (card 260): details go into the kept copy, then the ticked copies go to
                // the Drive's bin (never deleted); the toast offers Undo.
                let grp = list.get(g)?;
                let etag = grp.preview.as_ref().map_or("", |p| p.etag.as_str());
                if let (Some(body), Some(keep)) = (grp.keep_body(etag), grp.best_id()) {
                    post_get(ctx, store, &self.library_inbox, "api/photos/duplicates/keep", body, move |v| Got::DupKept(keep, v));
                }
            }
            Act::Compare(g) => {
                let choose = list.get(g)?.choose.clone();
                self.dups.look.compare_exact = exact;
                self.dups.look.compare = Some((g, choose));
            }
            Act::Secondary(_) => return Some(act),
        }
        None
    }
}
