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

/// Card 319: the verdict, kind line, up to WHY_LONG lines of Why kept / Why binned and the
/// "N files in N folders" line, in place of the WHY_ROWS reason lines.
const WHY_LONG: usize = 5;
/// Verdict, stays line, version label + the why lines (the stack line is under the name since S7b).
const VERDICT_ROWS: usize = 3 + WHY_LONG;
use starbase_design::ui::photo_stack::PAD;

/// A tile's height with `rows` date / place / camera lines (only the rows some copy has, kd::rows);
/// `rich` when the server sent verdicts (card 319).
fn tile_h(rows: usize, rich: bool) -> f32 {
    let why = if rich { VERDICT_ROWS } else { WHY_ROWS };
    PIC_H + 2.0 * PAD + house::XS + 2.0 + (HEAD_ROWS + rows as f32 + why as f32) * LINE + house::XS + ROW_H + LINK_H
}

fn rich(g: &LGroup) -> bool {
    g.pics.iter().any(|p| super::lookalikes::verdict(p).is_some())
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
    if g.is_v3() {
        g.v3_button()
    } else if g.counts.is_some() {
        format!("Keep best, bin {}", super::lookalikes::files_word(bn as u64))
    } else {
        format!("Keep best, bin {bn}")
    }
}

/// Card 319 header rows under the title: "Keep 1 file + Bin 5 files = 6 files" (and "Goes to the
/// Bin. You can restore it." at the right), then "Why binned:" with one chip per reason.
fn tally_rows(ui: &mut Ui, ctx: &egui::Context, pre: &str, gi: usize, g: &LGroup) {
    let (Some(c), Some((keep, bin, stay))) = (g.counts.as_ref(), g.tally()) else { return };
    let dark = ui.visuals().dark_mode;
    let dim = |t: &str| RichText::new(t.to_string()).size(house::NOTE).color(theme::text_dim());
    let fw = super::lookalikes::files_word;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = house::XS;
        let r = ui.label(RichText::new(format!("Keep {}", fw(keep + stay))).size(house::NOTE).color(starbase_design::ui::kept_colour(dark)));
        let mut rect = r.rect;
        // Card 319 S7a: no third bucket; the files Keep leaves count under Keep.
        let mut parts = vec![dim("+"), dim(&format!("Bin {}", fw(bin)))];
        parts.push(dim(&format!("= {}", fw(c.files))));
        for t in parts {
            rect = rect.union(ui.label(t).rect);
        }
        house::target(ctx, &format!("{pre}:tally:{gi}"), rect);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.label(dim("Goes to the Bin. You can restore it."));
            house::target(ctx, &format!("{pre}:bin-note:{gi}"), r.rect);
        });
    });
    // Not on Exact copies: its one version has no "each version" to explain.
    if g.is_v3() && g.kind != "exact" {
        let r = ui.label(dim(super::lookalike_v3::RULE_LINE));
        house::target(ctx, &format!("{pre}:rule:{gi}"), r.rect);
    }
    // Why binned: the server's reasons while its best copy stands; after "Make this the
    // best copy" those reasons no longer hold, so the line says what changed instead.
    if g.is_v3() {
        // v3 (rule 16): one chip per reason of the columns ticked NOW, counted in files.
        let chips = g.v3_chips();
        if chips.is_empty() {
            return;
        }
        ui.add_space(house::XS);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = house::S;
            ui.label(dim("Why binned:"));
            for (i, (w, n)) in chips.iter().enumerate() {
                let r = ui.add(starbase_design::ui::tone_chip(&format!("{w} · {}", fw(*n)), starbase_design::ui::warning_colour(dark)));
                house::target(ctx, &format!("{pre}:lost:{gi}:{i}"), r.rect);
            }
        });
        return;
    }
    let moved = g.pics.iter().any(|p| p.best != p.server_best);
    if c.lost.is_empty() && !moved {
        return;
    }
    ui.add_space(house::XS);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = house::S;
        ui.label(dim("Why binned:"));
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

/// The one dim note under a column the page does not tick: a Hard column's words (from the
/// server's hard id), else the server's `why_not` line.
fn note_text(p: &LPic) -> Option<String> {
    super::lookalike_v3::hard_note(p).or_else(|| p.why_not.clone())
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
    2.0 * house::L + house::BUTTON_HEIGHT + house::S + boxh + lines * tile_h(rows, rich(g)) + (lines - 1.0).max(0.0) * house::L
}

impl PhotoMode {
    /// Every group of one tab, inside the tab's scroll area. A group outside the visible part only
    /// takes its height (remembered from when it was drawn, else estimated): 100 groups cost what
    /// is on screen, and only visible tiles ask for thumbnails. Also returns the groups on screen and
    /// up to one screen below, top first: the ones whose Keep preview is worth asking for.
    pub(super) fn dup_groups(&mut self, ui: &mut Ui, store: &Backend, exact: bool, groups: &[LGroup]) -> (Option<Act>, Vec<usize>) {
        let (mut act, mut near) = (None, Vec::new());
        let clip = ui.clip_rect();
        for (gi, g) in groups.iter().enumerate() {
            let hid =
                egui::Id::unique(("dupcard-h", exact, g.key.as_str(), g.pics.len(), g.preview.is_some(), self.dups.look.all_shown.contains(&g.key)));
            let h = ui.data(|d| d.get_temp::<f32>(hid)).unwrap_or_else(|| estimate(ui.available_width(), g));
            let top = ui.cursor().top();
            if top + h >= clip.top() && top <= clip.bottom() + clip.height() {
                near.push(gi);
            }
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
        (act, near)
    }

    /// One group: title, chips and actions; the details box when it has something to say; the tiles.
    fn group_card(&mut self, ui: &mut Ui, store: &Backend, exact: bool, gi: usize, g: &LGroup) -> (Option<Act>, f32) {
        let ctx = ui.ctx().clone();
        let pre = if exact { "dups" } else { "look" };
        let look = theme::look();
        let mut act = None;
        let frame = house::card_outlined_frame().show(ui, |ui| {
            // Card 319 S7b (FEEDBACK 3): the card is never wider than the room it is given, so a long
            // title row or many columns can never push tiles off the right edge (the Exact-copies
            // width test in dups_exact_tests.rs holds this; the old `.min(seen)` / `.min(room)` did nothing, L3).
            let w = ui.available_width();
            ui.set_width(w);
            ui.set_max_width(w);
            // The actions sit at the right of the title row while they fit; on a narrow window they
            // move to their own row (right-aligned) instead of running over the chips (verify 2026-12-02).
            let actions = |ui: &mut Ui| -> (Option<Act>, f32) {
                let mut act = None;
                let inner = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let bn = g.bin_ids().len();
                    // v3 with nothing ticked: "Keep all 7 files", a real button (card 319 S6b, rule 10).
                    let r = if g.keep_all_body().is_some() {
                        ui.add(house::primary(&g.v3_button()))
                    } else if bn == 0 {
                        ui.add_enabled(false, house::primary_off(&if g.is_v3() && !exact { g.v3_button() } else { "Nothing to bin".into() }))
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
            ui.horizontal_wrapped(|ui| {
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
            // Card 319 S10: Exact copies on the v3 answer show the same live tally; an older server's don't.
            if !exact || g.is_v3() {
                tally_rows(ui, &ctx, pre, gi, g);
            }
            // The box only when Keep adds something or the copies differ. Nothing to say: Exact
            // copies show just the "Compare details" link (S11c: the files are the same, so no line);
            // Look-alikes one dim line, as the pictures themselves differ.
            if let Some(p) = &g.preview {
                // One plain line (all the same, or the coverage line) is the dim line; more is the box.
                let vmap = g.version_of_ids();
                let ver = |id: &str| vmap.get(id).copied();
                let lines = kd::summary_v(p, &ver);
                let plain = lines.len() == 1 && (lines[0] == kd::SAME_TEXT || kd::coverage_v(p, &ver).as_deref() == Some(lines[0].as_str()));
                let news = !plain;
                if news {
                    ui.add_space(house::S);
                    if self.summary_box(ui, (exact, gi), p) {
                        act = Some(Act::Compare(gi));
                    }
                } else if !exact {
                    ui.add_space(house::S);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = house::S;
                        ui.label(RichText::new(lines[0].as_str()).size(house::BODY).color(theme::text_dim()));
                        if p.copies.len().max(p.all.len()) > 1 {
                            let r = inline_link(ui, "Compare details");
                            house::target(&ctx, &format!("{pre}:compare:{gi}"), r.rect);
                            if r.clicked() {
                                act = Some(Act::Compare(gi));
                            }
                        }
                    });
                }
            }
            // S11c: an Exact group on the v3 answer always has the link to its read-only pop-up.
            if exact && g.is_v3() && g.pics.len() > 1 {
                ui.add_space(house::S);
                let r = inline_link(ui, "Compare details");
                house::target(&ctx, &format!("{pre}:compare:{gi}"), r.rect);
                if r.clicked() {
                    act = Some(Act::Compare(gi));
                }
            }
            ui.add_space(house::S);
            // Tiles wrap onto new rows (shared card_row: how many fit), every tile the same fixed
            // rows under the picture so the lines sit on one baseline across a row.
            let gap = house::L;
            let rows = (kd::rows(g.preview.as_ref()).len(), rich(g));
            let (per_row, _) = starbase_design::ui::card_row(ui.available_width(), gap, TILE_W, g.pics.len());
            // Look-alikes: one row of tiles that fit, then "Show all N versions" (card 319 scene E).
            let all = exact || g.counts.is_none() || self.dups.look.all_shown.contains(&g.key);
            let mut order = g.shown(per_row, all);
            // Columns run in version order (stable: the server's order inside a version), so a
            // version is one run; a run that wraps onto the next row repeats its label "(continued)".
            if g.is_v3() {
                order.sort_by_key(|&i| g.pics[i].v3.as_ref().map_or(0, |v| v.version));
            }
            let labels = if exact { Vec::new() } else { g.version_labels_wrapped(&order, per_row) };
            #[cfg(target_arch = "wasm32")]
            if !exact {
                let l = &mut self.dups.look.painted;
                l.insert(format!("shown:{gi}"), order.len().to_string());
                l.insert(format!("keep:{gi}"), keep_label(g, g.bin_ids().len()));
                l.remove(&format!("show:{gi}"));
                l.remove(&format!("others:{gi}"));
            }
            for (ri, row) in order.chunks(per_row.max(1)).enumerate() {
                if ri > 0 {
                    ui.add_space((gap - ui.spacing().item_spacing.y).max(0.0));
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(gap, gap);
                    for &pi in row {
                        let label = labels.get(pi).cloned().flatten();
                        if let Some(a) = self.dup_tile(ui, store, exact, (gi, pi, rows, label), &g.pics[pi]) {
                            act = Some(a);
                        }
                    }
                });
            }
            if !exact && g.counts.is_some() && g.pics.len() > per_row {
                ui.add_space(house::S);
                ui.horizontal_wrapped(|ui| {
                    let label = if all { "Show fewer versions".to_string() } else { format!("Show all {} versions", g.pics.len()) };
                    let r = ui.add(starbase_design::ui::fold_button(look, &label));
                    house::target(&ctx, &format!("{pre}:show-all:{gi}"), r.rect);
                    #[cfg(target_arch = "wasm32")]
                    self.dups.look.painted.insert(format!("show:{gi}"), label.clone());
                    if r.clicked() {
                        if all {
                            self.dups.look.all_shown.remove(&g.key);
                        } else {
                            self.dups.look.all_shown.insert(g.key.clone());
                        }
                    }
                    if let Some(t) = g.others_line(&order).filter(|_| !all) {
                        #[cfg(target_arch = "wasm32")]
                        let t_line = t.clone();
                        let r = ui.label(RichText::new(t).size(house::NOTE).color(theme::text_dim()));
                        house::target(&ctx, &format!("{pre}:others:{gi}"), r.rect);
                        #[cfg(target_arch = "wasm32")]
                        self.dups.look.painted.insert(format!("others:{gi}"), t_line);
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
    fn dup_tile(
        &mut self,
        ui: &mut Ui,
        store: &Backend,
        exact: bool,
        (gi, pi, (rows, rich), label): (usize, usize, (usize, bool), Option<String>),
        p: &LPic,
    ) -> Option<Act> {
        let ctx = ui.ctx().clone();
        let pre = if exact { "dups" } else { "look" };
        let look = theme::look();
        let mut act = None;
        let (tile, _) = ui.allocate_exact_size(vec2(TILE_W, tile_h(rows, rich)), Sense::hover());
        // Room around the picture for a stack's turned copies (card 319, design v2 B1).
        let rect = egui::Rect::from_min_size(tile.min + vec2(PAD, PAD), vec2(TILE_W - 2.0 * PAD, PIC_H));
        let files = if rich { p.files_total } else { 1 };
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
        starbase_design::ui::photo_stack::paint_back(&painter, rect, files);
        painter.rect_filled(rect, 8, theme::menu_hover());
        self.want_id(&ctx, store, &p.pic.id, p.pic.v.as_deref(), SMALL);
        let frame = self.frame;
        if let Some(t) = self.tex.get(&(p.pic.id.clone(), SMALL), frame) {
            let [tw, th] = t.size();
            painter.image(t.id(), rect, cover_uv(tw as f32 * PIC_H / rect.width(), th as f32), Color32::WHITE);
        }
        if let Some(r) = starbase_design::ui::photo_stack::paint_front(ui, &painter, rect, files) {
            house::target(&ctx, &format!("{pre}:stack:{gi}:{pi}"), r);
        }
        if resp.clicked() {
            act = Some(Act::Open(gi, pi));
        }
        // v3: on each version's best (card 319 S6b, rule 12).
        if super::lookalike_v3::shows_best(p) {
            let at = egui::Rect::from_min_size(rect.min + vec2(house::S, house::S), vec2(84.0, 22.0));
            // A child Ui, not ui.put: put moves the row's cursor back and the next tile overlapped.
            let r = ui.new_child(egui::UiBuilder::new().max_rect(at)).add(starbase_design::ui::chip(look, "Best copy", true));
            house::target(&ctx, &format!("{pre}:badge:{gi}"), r.rect);
        }
        let id = |what: &str| egui::Id::unique((pre, what, gi, pi));
        let x = tile.left();
        let y0 = rect.bottom() + PAD + house::XS + 2.0;
        let r = line(ui, &painter, id("name"), egui::pos2(x, y0), &name_line(&name), theme::text(), Some(&name));
        house::target(&ctx, &format!("{pre}:name:{gi}:{pi}"), r);
        // The END of the folder path (the part that differs between copies); full path on hover.
        // Card 319 S7b (James FEEDBACK 2): a stack has no single location, so "3 files in 3 folders"
        // (every folder on hover) stands here, under the name; a single file keeps its folder.
        match rich.then(|| super::lookalikes::files_in_folders(p)).flatten() {
            Some(t) => {
                let mut folders: Vec<&str> = p.files.iter().map(|f| f.folder.as_str()).collect();
                folders.dedup();
                let r = line(ui, &painter, id("folders"), egui::pos2(x, y0 + LINE), &t, theme::look().accent, Some(&folders.join("\n")));
                house::target(&ctx, &format!("{pre}:folders:{gi}:{pi}"), r);
            }
            None => {
                let r = line(ui, &painter, id("where"), egui::pos2(x, y0 + LINE), &where_line(&p.folder), theme::text_dim(), Some(&p.folder));
                house::target(&ctx, &format!("{pre}:where:{gi}:{pi}"), r);
            }
        }
        // Pixels and size only: the date has its own row below (it was shown twice on Exact copies).
        // Card 319: a value this version lost at (picture size, check 2; file size, check 9) in amber.
        let amber = starbase_design::ui::warning_colour(true);
        let weak = |c: u64| if p.lost_checks.contains(&c) { amber } else { theme::text() };
        let mut parts = vec![(human(p.pic.size), weak(9))];
        if p.w > 0 && p.h > 0 {
            parts.insert(0, (format!("{} × {}", p.w, p.h), weak(2)));
        }
        let size = parts.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(" · ");
        let mut job = egui::text::LayoutJob::default();
        for (k, (t, c)) in parts.iter().enumerate() {
            let sep = if k > 0 { " · " } else { "" };
            job.append(
                &format!("{sep}{t}"),
                0.0,
                egui::TextFormat { font_id: egui::FontId::proportional(house::NOTE), color: *c, ..Default::default() },
            );
        }
        let at = egui::pos2(x, y0 + 2.0 * LINE);
        let galley = painter.layout_job(job);
        let r = egui::Rect::from_min_size(at, galley.size());
        painter.galley(at, galley, theme::text());
        if parts.iter().any(|x| x.1 == amber) && amber != theme::text() {
            painter.circle_filled(egui::pos2(r.right() + 7.0, r.center().y), 3.5, amber);
        }
        ui.interact(r, id("size"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &size));
        house::target(&ctx, &format!("{pre}:size:{gi}:{pi}"), r);
        self.detail_lines(ui, &painter, (exact, gi, pi), p, (x, y0 + HEAD_ROWS * LINE));
        let y0 = y0 + rows as f32 * LINE;
        let mut why = if exact && !p.best && p.reason.is_empty() { "Same file".to_string() } else { p.reason.clone() };
        if !p.copies.is_empty() {
            why = format!("{why} · +{} exact {}", p.copies.len(), if p.copies.len() == 1 { "copy" } else { "copies" });
        }
        let font = egui::FontId::proportional(house::NOTE);
        let why_rows = if rich { VERDICT_ROWS } else { WHY_ROWS };
        if rich {
            self.verdict_lines(ui, &painter, (pre, gi, pi, label), p, egui::pos2(x, y0 + HEAD_ROWS * LINE));
        } else if !why.is_empty() {
            // Up to WHY_ROWS lines inside the tile; anything longer ends in "…" (verify 2026-12-03).
            let mut job = egui::text::LayoutJob::simple(why.clone(), font.clone(), theme::text_dim(), TILE_W);
            job.wrap.max_rows = WHY_ROWS;
            let galley = painter.layout_job(job);
            let why_rect = egui::Rect::from_min_size(egui::pos2(x, y0 + HEAD_ROWS * LINE), galley.size());
            house::target(&ctx, &format!("{pre}:why:{gi}:{pi}"), why_rect);
            painter.galley(why_rect.min, galley, theme::text_dim());
            ui.interact(why_rect, id("why"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &why));
        }
        let tick_row = egui::Rect::from_min_size(egui::pos2(x, y0 + (HEAD_ROWS + why_rows as f32) * LINE + house::XS), vec2(TILE_W, ROW_H));
        let link_row = egui::Rect::from_min_size(tick_row.left_bottom(), vec2(TILE_W, LINK_H));
        let one_line = |text: &str| {
            let mut job = egui::text::LayoutJob::simple(text.to_string(), font.clone(), theme::text_dim(), TILE_W);
            job.wrap.max_rows = 1;
            painter.layout_job(job)
        };
        if p.best && rich && p.v3.is_none() {
            return act; // the verdict says "Keep · 1 file"; v3: the best copy has a box too
        }
        if p.best && p.v3.is_none() && !exact {
            return act; // an older server's Look-alikes: no verdict words (it sends none)
        }
        if p.best && p.v3.is_none() {
            let text = format!("Keep \u{b7} {}", super::lookalikes::files_word(p.files_total.max(1)));
            let galley = one_line(&text);
            let at = egui::Rect::from_min_size(egui::pos2(x, tick_row.top() + (22.0 - galley.size().y) / 2.0), galley.size());
            house::target(&ctx, &format!("{pre}:kept:{gi}"), at);
            ui.interact(at, id("kept"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
            painter.galley(at.min, galley, theme::text_dim());
            return act;
        }
        // Rows are child Uis (new_child), never scope_builder/put: those move the tile row's cursor
        // back, so the next tile was drawn over this one (verify 2026-12-02).
        let left = |r| egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center));
        // Card 319 (data review r1 M2): a tick box only where Keep would really bin the copy, the
        // same rule as the server's verify_keep (lookalikes::binnable); a changed copy has none.
        if super::lookalikes::binnable(p) {
            let ui = &mut ui.new_child(left(egui::Rect::from_min_size(tick_row.min, vec2(TILE_W, 22.0))));
            let mut on = p.ticked;
            // Always the same words (card 259); a copy left unticked on purpose says why under the box.
            // Card 319 (design v2 B12): the tick says how many files it bins.
            let list: &[LGroup] = if exact { &self.dups.exact } else { &self.dups.look.groups };
            let moment = !exact && list.get(gi).and_then(|g| g.counts.as_ref()).is_some_and(|c| c.kind == "moment");
            let word = if moment { "photo" } else { "copy" };
            let label = if p.v3.is_some() {
                super::lookalike_v3::tick_label(p, moment)
            } else if rich {
                format!("Bin this {word} ({})", super::lookalikes::files_word(super::lookalikes::bin_files(p)))
            } else {
                "Bin this copy".into()
            };
            // v3 rule 7: the last column that keeps a file of mine is greyed, with the hover.
            let last = list.get(gi).is_some_and(|g| g.is_v3() && g.last_kept(pi));
            let boxed = egui::Checkbox::new(&mut on, RichText::new(label.clone()).size(house::NOTE));
            let r = ui.add_enabled(!last, boxed).on_disabled_hover_text(super::lookalike_v3::LAST_HOVER);
            let now = on;
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, !last, now, format!("{label}: {whose}")));
            house::target(&ctx, &format!("{pre}:tick:{gi}:{pi}"), r.rect);
            if r.changed() {
                act = Some(Act::Tick(gi, pi, on));
            }
            // Card 368 S5a: the amber "Smaller: …" lines say it; the old note is gone there.
            let smaller = !exact && list.get(gi).is_some_and(|g| g.smaller_lines(pi).is_some());
            if let Some(w) = note_text(p).as_ref().filter(|_| !p.ticked && !smaller) {
                let galley = one_line(w);
                let at = egui::Rect::from_min_size(egui::pos2(x, tick_row.top() + 22.0), galley.size());
                house::target(&ctx, &format!("{pre}:note:{gi}:{pi}"), at);
                // Named, so a test (and a reader) finds why the copy stays ("starred").
                ui.interact(at, id("note"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, w));
                painter.galley(at.min, galley, theme::text_dim());
            }
        } else if let Some(w) = &note_text(p) {
            // No tick box: not yours to bin ("Shared with you, so it is kept"), one dim line.
            let galley = one_line(w);
            let at = egui::Rect::from_min_size(egui::pos2(x, tick_row.top() + (22.0 - galley.size().y) / 2.0), galley.size());
            house::target(&ctx, &format!("{pre}:note:{gi}:{pi}"), at);
            ui.interact(at, id("note"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, w));
            painter.galley(at.min, galley, theme::text_dim());
        }
        if super::lookalike_v3::shows_best(p) {
            return act; // v3: a version's best has its box, no "Make this the best copy" (rule 12)
        }
        let ui = &mut ui.new_child(left(link_row));
        let r = ui.add(house::link(super::lookalikes::BEST_LINK)).on_hover_text(super::lookalike_v3::BEST_HOVER);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {whose}", super::lookalikes::BEST_LINK)));
        house::target(&ctx, &format!("{pre}:best:{gi}:{pi}"), r.rect);
        if r.clicked() {
            act = Some(Act::Best(gi, pi));
        }
        act
    }

    /// The card and tile actions both tabs share. Returns the tab's own action (Secondary).
    /// Card 319 (design v2 C/D, S7a words): "Keep · 1 file" (green) / "Bin · 3 files", the version
    /// label, the reason ("Biggest picture · people tags", "No people tags"; the longer sentence
    /// on hover) and "3 files in 3 folders" (every file's folder on hover).
    fn verdict_lines(&self, ui: &Ui, painter: &egui::Painter, (pre, gi, pi, label): (&str, usize, usize, Option<String>), p: &LPic, at: egui::Pos2) {
        use super::lookalikes as la;
        let ctx = ui.ctx().clone();
        let Some((bucket, text)) = la::verdict(p) else { return };
        let id = |what: &str| egui::Id::unique((pre, what, gi, pi));
        let colour = if bucket == "keep" { starbase_design::ui::kept_colour(true) } else { theme::text() };
        let font = egui::FontId::proportional(house::BODY);
        let r = painter.text(at, egui::Align2::LEFT_TOP, &text, font, colour);
        ui.interact(r, id("verdict"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
        house::target(&ctx, &format!("{pre}:verdict:{gi}:{pi}"), r);
        let mut y = at.y + LINE;
        // Files of a binned version the server keeps (other people's or shared): their own line.
        if let Some(t) = la::stays_line(p) {
            let r = line(ui, painter, id("stays"), egui::pos2(at.x, y), &t, theme::text_dim(), None);
            house::target(&ctx, &format!("{pre}:stays:{gi}:{pi}"), r);
        }
        y += LINE;
        // Card 319 S7a: the per-tile kind line is gone; the row holds the version's label ("Version
        // 2 \u{b7} Cropped") on the first column of each version.
        if let Some(t) = &label {
            let r = line(ui, painter, id("version"), egui::pos2(at.x, y), t, theme::text_dim(), None);
            house::target(&ctx, &format!("{pre}:version:{gi}:{pi}"), r);
        }
        y += LINE;
        let chose = super::lookalike_v3::chose_line(p);
        if let Some(c) = chose {
            // v3: the person's own choice replaces the rule's words (accent colour).
            let r = line(ui, painter, id("chose"), egui::pos2(at.x, y), c, theme::look().accent, None);
            house::target(&ctx, &format!("{pre}:chose:{gi}:{pi}"), r);
            y += LINE;
        }
        let smaller = if pre == "look" { self.dups.look.groups.get(gi).and_then(|g| g.smaller_lines(pi)) } else { None };
        if let Some((m, to)) = super::lookalike_v3::moves_line(p) {
            // Card 319 S6b: after "Make this the best copy", where this copy's details now go.
            // Card 368 S5a: 30 letters a line, the file on its own line, the whole sentence on hover.
            let full = format!("{m} {to}");
            let r = line(ui, painter, id("moves"), egui::pos2(at.x, y), &super::lookalike_v3::cut(&m), theme::text_dim(), Some(&full));
            house::target(&ctx, &format!("{pre}:moves:{gi}:{pi}"), r);
            let r = line(ui, painter, id("moves_to"), egui::pos2(at.x, y + LINE), &name_line(&to), theme::text_dim(), Some(&full));
            house::target(&ctx, &format!("{pre}:moves_to:{gi}:{pi}"), r);
        } else if let Some((a, b)) = &smaller {
            // Card 368 S5a: he chose a smaller copy; amber, in place of "A changed copy".
            let amber = starbase_design::ui::warning_colour(true);
            let r = line(ui, painter, id("smaller"), egui::pos2(at.x, y), &super::lookalike_v3::cut(a), amber, Some(a));
            house::target(&ctx, &format!("{pre}:smaller:{gi}:{pi}"), r);
            let r = line(ui, painter, id("smaller_than"), egui::pos2(at.x, y + LINE), &super::lookalike_v3::cut(b), amber, Some(b));
            house::target(&ctx, &format!("{pre}:smaller_than:{gi}:{pi}"), r);
        } else if chose.is_some() || super::lookalike_v3::stale_why(p) {
            // Its own choice (or a changed best) replaces the rule's reason.
        } else if let Some((words, hover)) = la::reason_line(p) {
            let r = line(
                ui,
                painter,
                id("why"),
                egui::pos2(at.x, y),
                &words,
                theme::text_dim(),
                Some(&hover).filter(|h| !h.is_empty()).map(|h| h.as_str()),
            );
            house::target(&ctx, &format!("{pre}:why:{gi}:{pi}"), r);
        }
    }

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
                // v3 with nothing ticked: "Keep all N files" is the tab's own call (lookalikes.rs).
                if !exact && grp.keep_all_body().is_some() {
                    return Some(act);
                }
                // v3: `{lookalike, bin, chosen}`; the toast needs the group's file count.
                if let (true, Some(body), Some(keep)) = (grp.is_v3(), grp.v3_keep_body(), grp.best_id()) {
                    let files = grp.v3_files();
                    let wrap = move |mut v: serde_json::Value| {
                        v["v3_files"] = files.into();
                        Got::DupKept(keep, v)
                    };
                    post_get(ctx, store, &self.library_inbox, "api/photos/duplicates/keep", body, wrap);
                    return None;
                }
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
