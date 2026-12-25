//! Duplicates > Look-alikes: the Keep details screens (card 260 slice 3). The summary box under a
//! group's title, the date / place / camera lines on each tile, Compare details (pick a value per
//! field) and the Keep toast with Undo. The words come from keepdetails.rs; the server decides.

use egui::{Color32, RichText};
use serde_json::{Value as Json, json};

use super::albums::{post_get, post_get_then};
use super::keepdetails::{self as kd, Preview};
use super::lookalikes::{LGroup, LPic};
use super::{Got, PhotoMode};
use crate::house;
use crate::store::Backend;
use crate::theme;

const AMBER: fn() -> Color32 = || starbase_design::ui::warning_colour(true);

/// At most this many "what would Keep do" requests are out at once.
pub(super) const PREVIEWS_OUT: usize = 2;

/// Counts the preview requests that are out: each holds a place until it is answered, has failed or
/// is dropped.
#[derive(Clone, Default)]
pub(in crate::home) struct Places(std::sync::Arc<()>);

impl Places {
    fn take(&self) -> std::sync::Arc<()> {
        self.0.clone()
    }
    pub(super) fn out(&self) -> usize {
        std::sync::Arc::strong_count(&self.0) - 1
    }
}

impl PhotoMode {
    /// Before drawing: a group whose best copy, ticks or choices changed needs a new answer to "what
    /// would Keep do". From here on an answer to the older question is dropped ([`Dups::take_preview`]).
    pub(super) fn mark_previews(&mut self) {
        // Both tabs' groups: Look-alikes and Exact copies share this one path (card 288).
        for exact in [false, true] {
            let list = if exact { &mut self.dups.exact } else { &mut self.dups.look.groups };
            let sig_of = |g: &LGroup| g.keep_body("").map(|b| b.to_string()).unwrap_or_default();
            let changed: Vec<(usize, String)> =
                list.iter().enumerate().map(|(i, g)| (i, sig_of(g))).filter(|(i, sig)| *sig != list[*i].preview_for).collect();
            if changed.is_empty() {
                continue;
            }
            let groups = std::rc::Rc::make_mut(list);
            for (i, sig) in changed {
                let g = &mut groups[i];
                g.preview_due = !sig.is_empty();
                if sig.is_empty() {
                    g.preview = None;
                }
                g.preview_for = sig;
            }
        }
    }

    /// After drawing one tab: ask what Keep would do for the groups in `near` (on screen and a little
    /// below, top first), at most [`PREVIEWS_OUT`] at a time. The browser has only a few connections to
    /// the server: asking for all 100 groups at once made the next page wait behind them (card 312).
    /// Nothing is queued: a group not asked yet is simply never asked once the page is left.
    pub(super) fn send_previews(&mut self, ctx: &egui::Context, store: &Backend, exact: bool, near: &[usize]) {
        let list = if exact { &mut self.dups.exact } else { &mut self.dups.look.groups };
        // An older server's Exact group (no v3): its Keep sends the preview's etag, also from "Keep best
        // in N groups", so those are asked for off screen too, after the ones on screen.
        let rest = (0..list.len()).filter(|i| exact && !near.contains(i) && !list[*i].is_v3());
        let free = PREVIEWS_OUT.saturating_sub(self.dups.previews_out.out());
        let due: Vec<usize> = near.iter().copied().chain(rest).filter(|i| list.get(*i).is_some_and(|g| g.preview_due)).take(free).collect();
        if due.is_empty() {
            return;
        }
        let groups = std::rc::Rc::make_mut(list);
        for i in due {
            let g = &mut groups[i];
            g.preview_due = false;
            let (key, sig) = (g.key.clone(), g.preview_for.clone());
            let mut body: Json = serde_json::from_str(&sig).unwrap_or_default();
            // Card 319 S0: name the copies left unticked too, so the details line reads every copy.
            if !exact {
                let also: Vec<&str> =
                    g.pics.iter().filter(|p| !p.best && !(p.ticked && super::lookalikes::binnable(p))).map(|p| p.pic.id.as_str()).collect();
                if !also.is_empty() {
                    body["also"] = serde_json::json!(also);
                }
            }
            let place = self.dups.previews_out.take();
            let wrap = move |v| Got::DupPreview(key, sig, v);
            post_get_then(ctx, store, &self.library_inbox, "api/photos/duplicates/preview", body, wrap, move || drop(place));
        }
    }

    /// The filled box under a group's title: what Keep adds, each field that differs, and
    /// "Compare details". True when Compare details was clicked.
    pub(super) fn summary_box(&self, ui: &mut egui::Ui, (exact, gi): (bool, usize), p: &Preview) -> bool {
        let pre = if exact { "dups" } else { "look" };
        let ctx = ui.ctx().clone();
        let mut open = false;
        let lines = kd::summary(p);
        let frame = egui::Frame::new().fill(theme::menu_hover()).corner_radius(house::PANEL_RADIUS).inner_margin(house::M).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let last = lines.len().saturating_sub(1);
            for (i, line) in lines.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (dot, rest) = match line.strip_prefix('\u{25cf}') {
                        Some(r) => (true, r.trim_start()),
                        None => (false, line.as_str()),
                    };
                    if dot {
                        ui.label(RichText::new("\u{25cf}").size(house::NOTE).color(AMBER()));
                    }
                    match rest.split_once(": ") {
                        Some((head, tail)) => {
                            ui.label(RichText::new(format!("{head}:")).size(house::BODY).strong().color(theme::text()));
                            ui.label(RichText::new(tail).size(house::BODY).color(theme::text_dim()));
                        }
                        None => {
                            ui.label(RichText::new(rest).size(house::BODY).color(theme::text_dim()));
                        }
                    }
                    if i == last && p.copies.len() > 1 {
                        let r = super::dupcard::inline_link(ui, "Compare details");
                        house::target(&ctx, &format!("{pre}:compare:{gi}"), r.rect);
                        open = r.clicked();
                    }
                });
            }
        });
        house::target(&ctx, &format!("{pre}:summary:{gi}"), frame.response.rect);
        open
    }

    /// A tile's date, place and camera lines: dim "No date" when the copy has none, an amber dot
    /// when the copies differ, a green "+ value" on the best copy for a value Keep adds.
    pub(super) fn detail_lines(&self, ui: &egui::Ui, painter: &egui::Painter, (exact, gi, pi): (bool, usize, usize), p: &LPic, (x, y): (f32, f32)) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        let groups = std::rc::Rc::clone(if exact { &self.dups.exact } else { &self.dups.look.groups });
        let pre = if exact { "dups" } else { "look" };
        let Some(pv) = groups.get(gi).and_then(|g| g.preview.as_ref()) else { return };
        let font = egui::FontId::proportional(house::NOTE);
        let copy = pv.copy(&p.pic.id);
        // The house icons the Info panel uses for the same fields (When / Where / Camera).
        let rows = kd::rows(Some(pv));
        for (k, (field, none, icon)) in [("date", "No date", "event"), ("place", "No place", "location_on"), ("camera", "No camera", "photo_mode")]
            .into_iter()
            .filter(|r| rows.contains(&r.0))
            .enumerate()
        {
            let at = egui::pos2(x, y + k as f32 * 16.0);
            let differs = kd::options(pv, field).len() > 1;
            let own = copy.and_then(|c| kd::value(field, &c.d));
            let added = p.best && own.is_none() && pv.added.iter().any(|a| a.0 == field && !a.2);
            let (text, colour) = match (own, added) {
                (Some(v), _) => (v, theme::text()),
                (None, true) => (format!("+ {}", kd::value(field, &pv.new).unwrap_or_default()), house::GREEN),
                (None, false) => (none.to_string(), theme::text_dim()),
            };
            if let Some(img) = crate::icons::icon_in(icon, theme::text_dim()) {
                img.paint_at(ui, egui::Rect::from_min_size(at + egui::vec2(0.0, 1.0), egui::vec2(14.0, 14.0)));
            }
            let r = painter.text(at + egui::vec2(20.0, 0.0), egui::Align2::LEFT_TOP, text, font.clone(), colour);
            if differs {
                painter.circle_filled(egui::pos2(r.right() + 7.0, r.center().y), 3.5, AMBER());
            }
            house::target(ctx, &format!("{pre}:detail:{gi}:{pi}:{field}"), r);
        }
    }

    /// Compare details. Look-alikes: the read-only v3 pop-up (card 319 S11b, `compare_ui.rs`;
    /// James 14 Dec: no choice, no Save). Exact copies: still card 260's picker until S11c.
    pub(super) fn compare_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some((gi, mut draft)) = self.dups.look.compare.clone() else { return };
        let exact = self.dups.look.compare_exact;
        if !exact {
            self.compare_v3_ui(ctx, store, gi);
            return;
        }
        // Card 319 S11c: an Exact group on the v3 answer gets the read-only pop-up; an older server's keeps card 260's picker.
        if self.dups.exact.get(gi).is_some_and(|g| g.is_v3()) {
            self.compare_exact_v3_ui(ctx, gi);
            return;
        }
        let groups = std::rc::Rc::clone(if exact { &self.dups.exact } else { &self.dups.look.groups });
        let Some(pv) = groups.get(gi).and_then(|g| g.preview.clone()) else {
            self.dups.look.compare = None;
            return;
        };
        let look = theme::look();
        let line = "What you pick goes into the copy you keep. Picture files are never changed.";
        let best = pv.copies.first().map(|c| c.id.clone()).unwrap_or_default();
        let out = starbase_design::ui::pick_dialog(ctx, look, "photos-compare", 600.0, "Compare details", line, |ui| {
            let head = |ui: &mut egui::Ui, name: &str, icon: &str, n: usize| {
                ui.horizontal(|ui| {
                    if let Some(img) = crate::icons::icon_in(icon, theme::text_dim()) {
                        ui.add(img.fit_to_exact_size(egui::vec2(18.0, 18.0)));
                    }
                    ui.label(RichText::new(name).size(house::BODY).strong().color(theme::text()));
                    if n > 1 {
                        ui.add_space(house::L);
                        ui.label(RichText::new(format!("\u{25cf} {n} different")).size(house::NOTE).color(AMBER()));
                    }
                });
            };
            for field in kd::FIELDS {
                let opts = kd::options(&pv, field);
                if opts.is_empty() {
                    continue;
                }
                let (name, icon) = match field {
                    "date" => ("Date taken", "event"),
                    "place" => ("Place", "location_on"),
                    "camera" => ("Camera", "photo_mode"),
                    "title" => ("Title", "description"),
                    _ => ("Caption", "description"),
                };
                let from = |o: &kd::Opt| {
                    let mut f =
                        if o.id == best { "Best copy".to_string() } else { o.folders.iter().map(|f| kd::short(f)).collect::<Vec<_>>().join(", ") };
                    if o.id != best && pv.added.iter().any(|a| a.0 == field) && opts.len() == 1 {
                        f.push_str(" \u{b7} added");
                    }
                    f
                };
                // The value as shown, and the quieter note beside it: the time zone, or the place's coordinates.
                let text_of = |o: &kd::Opt| {
                    let main = if opts.len() == 1 && o.id != best { format!("+ {}", o.text) } else { o.text.clone() };
                    let c = pv.copies.iter().find(|c| c.id == o.id);
                    let note = match field {
                        "date" => c.and_then(|c| c.d.taken.as_deref()).map(kd::zone_note).unwrap_or_default(),
                        "place" => c.and_then(|c| kd::coords(&c.d)).filter(|x| *x != o.text).unwrap_or_default(),
                        _ => String::new(),
                    };
                    (main, note)
                };
                if let [o] = opts.as_slice() {
                    // One value only: nothing to choose, so plain text on the heading's own line (frames),
                    // under it only when the line doesn't fit.
                    let (main, note) = text_of(o);
                    let right = from(o);
                    let colour = main.starts_with("+ ").then_some(house::GREEN);
                    let tw = |ui: &egui::Ui, s: &str, size: f32| {
                        if s.is_empty() {
                            0.0
                        } else {
                            ui.painter().layout_no_wrap(s.to_string(), egui::FontId::proportional(size), egui::Color32::WHITE).size().x
                        }
                    };
                    let need = 18.0
                        + tw(ui, name, house::BODY)
                        + 24.0
                        + tw(ui, &main, house::BODY)
                        + tw(ui, &note, house::NOTE)
                        + tw(ui, &right, house::NOTE)
                        + 5.0 * house::L;
                    let r = if need <= ui.available_width() {
                        ui.horizontal(|ui| {
                            if let Some(img) = crate::icons::icon_in(icon, theme::text_dim()) {
                                ui.add(img.fit_to_exact_size(egui::vec2(18.0, 18.0)));
                            }
                            ui.label(RichText::new(name).size(house::BODY).strong().color(theme::text()));
                            starbase_design::ui::detail_line(ui, look, &main, &note, &right, colour)
                        })
                        .inner
                    } else {
                        head(ui, name, icon, 1);
                        starbase_design::ui::detail_line(ui, look, &main, &note, &right, colour)
                    };
                    house::target(ctx, &format!("look:cmp:{field}:0"), r.rect);
                    ui.add_space(house::XS);
                } else {
                    head(ui, name, icon, opts.len());
                    for (i, o) in opts.iter().enumerate() {
                        let on = draft.get(field).map_or(o.picked, |id| *id == o.id);
                        let (main, note) = text_of(o);
                        let r = starbase_design::ui::choice_row(ui, look, on, &main, &note, &from(o));
                        house::target(ctx, &format!("look:cmp:{field}:{i}"), r.rect);
                        if r.clicked() {
                            draft.insert(field.to_string(), o.id.clone());
                        }
                        ui.add_space(house::XS);
                    }
                }
                if field == "date"
                    && let Some(n) = kd::not_offered(&pv)
                {
                    let r = ui.add(egui::Label::new(RichText::new(n).size(house::NOTE).color(theme::text_dim())).wrap());
                    house::target(ctx, "look:cmp:notoffered", r.rect);
                }
                ui.add_space(house::S);
            }
            let had = pv.copies.first().map(|c| c.d.labels.clone()).unwrap_or_default();
            if !pv.new.labels.is_empty() {
                head(ui, "Labels", "label", 1);
                ui.horizontal_wrapped(|ui| {
                    for (i, l) in pv.new.labels.iter().enumerate() {
                        let old = had.contains(l);
                        let r = ui.add(starbase_design::ui::chip(look, &if old { l.clone() } else { format!("+ {l}") }, old));
                        house::target(ctx, &format!("look:cmp:labels:{i}"), r.rect);
                    }
                    ui.label(RichText::new("all kept").size(house::NOTE).color(theme::text_dim()));
                });
            }
            ui.add_space(house::M);
            let (_, b) = starbase_design::ui::dialog_footer_note(ui, look, "Goes in when you keep this group.", &["Cancel", "Save"], true);
            if let Some(r) = b.first() {
                house::target(ctx, "look:cmp:cancel", r.rect);
            }
            if let Some(r) = b.get(1) {
                house::target(ctx, "look:cmp:save", r.rect);
            }
            (b.first().is_some_and(|r| r.clicked()), b.get(1).is_some_and(|r| r.clicked()))
        });
        house::target(ctx, "look:cmp", out.rect);
        let (cancel, save) = out.inner;
        if save {
            if let Some(g) = std::rc::Rc::make_mut(if exact { &mut self.dups.exact } else { &mut self.dups.look.groups }).get_mut(gi) {
                g.choose = draft;
            }
            self.dups.look.compare = None;
        } else if cancel || out.dismiss {
            self.dups.look.compare = None;
        } else {
            self.dups.look.compare = Some((gi, draft));
        }
    }

    /// Keep's reply: the toast (with Undo) and the list again.
    pub(super) fn dup_kept(&mut self, ctx: &egui::Context, store: &Backend, keep: String, v: Json) {
        let now = ctx.input(|i| i.time);
        let until = starbase_design::ui::Message::new(now, "photos-keep", "", Some("Undo")).until;
        // Card 319 v3 S6a: a v3 Keep's toast names what moved; its Undo goes by `keep_id`.
        if let Some(files) = v["v3_files"].as_u64() {
            let (text, undo) = super::lookalike_v3::kept(&v, files, &keep);
            self.dups.look.kept = Some((text, Some(undo), until));
            self.ask_dups(ctx, store, self.dups.tab, 0);
            return;
        }
        let undo = json!({"keep": keep, "etag": v["etag"], "keep_id": v["keep_id"], "binned": v["binned"]});
        self.dups.look.kept = Some((kd::toast(&v), Some(undo), until));
        self.ask_dups(ctx, store, self.dups.tab, 0);
    }

    /// Clear many's reply: the groups done leave the list, one toast with one Undo for all of them.
    pub(super) fn dups_kept_many(&mut self, ctx: &egui::Context, store: &Backend, v: Json) {
        let now = ctx.input(|i| i.time);
        let until = starbase_design::ui::Message::new(now, "photos-keep", "", Some("Undo")).until;
        let (text, undo) = self.dups.take_many(&v);
        self.dups.look.kept = Some((text, undo, until));
        self.ask_dups(ctx, store, 0, 0);
    }

    /// Undo's reply: say what came back, and the list again.
    pub(super) fn dup_undone(&mut self, ctx: &egui::Context, store: &Backend, v: Json) {
        let now = ctx.input(|i| i.time);
        let until = starbase_design::ui::Message::new(now, "photos-keep", "", None).until;
        // Clear many's Undo answers per group: the put-backs of all of them in one line.
        let v = match v["done"].as_array() {
            Some(done) => {
                let all = |k: &str| done.iter().flat_map(|d| d["reply"][k].as_array().cloned().unwrap_or_default()).collect::<Vec<_>>();
                json!({"unbinned": all("unbinned"), "left": all("left")})
            }
            None => v,
        };
        self.dups.look.kept = Some((kd::undo_toast(&v), None, until));
        self.ask_dups(ctx, store, self.dups.tab, 0);
    }

    /// The shared message bar after Keep: "Kept 1 copy, moved 2 to the bin. Added … · Undo".
    pub(super) fn kept_note(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some((text, undo, until)) = self.dups.look.kept.clone() else { return };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text,
            action: undo.as_ref().map(|_| "Undo".into()),
            owner: "photos-keep".into(),
            until,
        });
        let out = starbase_design::ui::message_bar(ctx, theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        if out.action_clicked {
            self.dups.look.kept = None;
            if let Some(body) = undo {
                // Clear many's one Undo puts back every group (`undomany`), else one group.
                let url = if body.get("groups").is_some() { "api/photos/duplicates/undomany" } else { "api/photos/duplicates/undo" };
                post_get(ctx, store, &self.library_inbox, url, body, Got::DupUndone);
            }
        } else if out.closed || msg.is_none() {
            self.dups.look.kept = None;
        } else if let (Some(k), Some(m)) = (self.dups.look.kept.as_mut(), msg) {
            k.2 = m.until;
        }
    }
}

#[cfg(test)]
#[path = "keep_previews_tests.rs"]
mod keep_previews_tests;
