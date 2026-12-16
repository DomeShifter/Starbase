//! Card 319 S11c: the Exact copies "Compare details" pop-up (design v3 scene D, James 14 Dec).
//! Read-only, no checks table: the files are the same bytes, so there is only one thing to say
//! (they are identical, and why this one is kept), where every file is, and the details of the
//! copy that is kept. The words come from what the page already holds: each copy's tick (the S10
//! v3 answer), its folder, name, size and saved date. Fails closed: a group that is not on the v3
//! answer gets no pop-up from here (the older screen stays for an older server).

use egui::{Align, Layout, RichText, Ui, vec2};

use super::compare_model::{FileRow, FolderRow};
use super::compare_ui::{FILE_LIST_MAX, MAX_W, Out, View, bin_line, day_words, folder_table, label, section_head, summary_boxes};
use super::dups::human;
use super::keepdetails::when;
use super::lookalike_v3::{hard_note, ids, shows_best};
use super::lookalikes::{LGroup, LPic, files_word};
use crate::house;
use crate::theme;

/// One of the kept copy's details and how the other copies compare.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) struct Detail {
    pub name: &'static str,
    pub value: Option<String>,
    /// "the same on every copy" / "Not recorded in any file" (None = nothing to add).
    pub note: Option<&'static str>,
}

/// Everything the pop-up shows, worked out from the page's ticks.
#[derive(Clone, Debug)]
pub(in crate::home) struct ExactModel {
    pub keep_files: u64,
    pub bin_files: u64,
    pub frees: u64,
    /// Files kept only because they are not mine (Ben's, shared).
    pub not_mine: u64,
    pub files: Vec<FileRow>,
    pub folders: Vec<FolderRow>,
    /// The server's reason for the kept copy ("Oldest file").
    pub why: String,
    pub details: Vec<Detail>,
}

/// A copy the Bin tick would bin (ticked, and one I may bin).
fn binned(p: &LPic) -> bool {
    p.ticked && !ids(p).is_empty()
}

fn place_of(p: &LPic) -> Option<String> {
    p.pic.place.clone().filter(|s| !s.is_empty()).or_else(|| p.pic.gps.map(|(la, lo)| format!("{la:.4}, {lo:.4}")))
}

impl ExactModel {
    /// `None` unless this is an Exact group on the v3 answer with every copy's tick known (fail closed).
    pub fn build(g: &LGroup) -> Option<ExactModel> {
        if g.kind != "exact" || !g.is_v3() || g.pics.is_empty() {
            return None;
        }
        let mut files = Vec::new();
        for p in &g.pics {
            let keep = !binned(p);
            files.push(FileRow {
                id: p.pic.id.clone(),
                name: p.pic.name.clone(),
                folder: p.folder.clone(),
                size: p.pic.size,
                saved: Some(p.pic.modified).filter(|s| *s > 0),
                column: files.len(),
                version: 0,
                keep,
                why: if keep { hard_note(p) } else { None },
            });
        }
        let mut by: std::collections::BTreeMap<String, FolderRow> = Default::default();
        for f in &files {
            let t = by.entry(f.folder.clone()).or_insert_with(|| FolderRow { folder: f.folder.clone(), files: 0, bytes: 0, keep: 0, bin: 0 });
            t.files += 1;
            t.bytes += f.size;
            if f.keep {
                t.keep += 1;
            } else {
                t.bin += 1;
            }
        }
        let mut folders: Vec<FolderRow> = by.into_values().collect();
        folders.sort_by(|a, b| b.files.cmp(&a.files).then_with(|| a.folder.cmp(&b.folder)));
        let bin_files = files.iter().filter(|f| !f.keep).count() as u64;
        let kept = g.pics.iter().find(|p| shows_best(p) && !binned(p)).or_else(|| g.pics.iter().find(|p| !binned(p)));
        let all = |f: fn(&LPic) -> Option<String>| -> (Option<String>, bool) {
            let first = kept.and_then(f);
            (first.clone(), g.pics.iter().all(|p| f(p) == first))
        };
        let mut details = Vec::new();
        for (name, f) in [
            ("Date taken", (|p: &LPic| p.pic.taken.as_deref().map(when)) as fn(&LPic) -> Option<String>),
            ("Place", place_of as fn(&LPic) -> Option<String>),
            ("Camera", (|p: &LPic| p.pic.camera.clone().filter(|c| !c.is_empty())) as fn(&LPic) -> Option<String>),
        ] {
            let (value, same) = all(f);
            let note = match (&value, same) {
                (Some(_), true) => Some("the same on every copy"),
                (None, true) => Some("Not recorded in any file"),
                (None, false) => Some("Not recorded in this file"),
                (Some(_), false) => None,
            };
            details.push(Detail { name, value, note });
        }
        Some(ExactModel {
            keep_files: files.len() as u64 - bin_files,
            bin_files,
            frees: g.v3_free(),
            not_mine: files.iter().filter(|f| f.keep && f.why.is_some()).count() as u64,
            files,
            folders,
            why: kept.map(|p| p.reason.trim().trim_end_matches('.').to_string()).unwrap_or_default(),
            details,
        })
    }

    /// The two boxes' words, as the card header says them.
    pub fn box_words(&self) -> (String, String, String, String) {
        let mut keep = "the best copy".to_string();
        let extra = self.keep_files.saturating_sub(self.not_mine + 1);
        match extra {
            0 => {}
            1 => keep.push_str(" \u{b7} 1 more you chose to keep"),
            n => keep.push_str(&format!(" \u{b7} {n} more you chose to keep")),
        }
        match self.not_mine {
            0 => {}
            1 => keep.push_str(" \u{b7} 1 file is not yours, so it is kept"),
            n => keep.push_str(&format!(" \u{b7} {n} files are not yours, so they are kept")),
        }
        (format!("Keep {}", files_word(self.keep_files)), keep, format!("Bin {}", files_word(self.bin_files)), bin_line(self.bin_files, self.frees))
    }

    pub fn subtitle(&self) -> String {
        let f = self.folders.len();
        format!("Exact copies \u{b7} {} in {f} {}", files_word(self.keep_files + self.bin_files), if f == 1 { "folder" } else { "folders" })
    }
}

/// The dialog (split from the state so a test can draw it).
pub(in crate::home) fn exact_dialog(ctx: &egui::Context, g: &LGroup, view: &mut View) -> Out {
    let look = theme::look();
    let model = ExactModel::build(g);
    let width = MAX_W.min(ctx.content_rect().width() - 64.0);
    let sub = model.as_ref().map(ExactModel::subtitle).unwrap_or_default();
    let mut out = Out::default();
    let shown = starbase_design::ui::pick_dialog(ctx, look, "photos-compare-exact", width, "Compare details", &sub, |ui| {
        let max_h = (ctx.content_rect().height() - 220.0).max(200.0);
        let scroll = egui::ScrollArea::vertical().id_salt("exact-cmp-v").max_height(max_h).min_scrolled_height(max_h);
        scroll.auto_shrink([false, true]).show(ui, |ui| match &model {
            Some(m) => body(ui, m, g.pics.len(), view),
            None => {
                let r = label(ui, "These details are not ready yet. Close this and open it again in a moment.", house::BODY, look.dim);
                house::target(ctx, "look:cmp:notready", r.rect);
            }
        });
        ui.add_space(house::M);
        let (_, b) = starbase_design::ui::dialog_footer_note(
            ui,
            look,
            "Nothing here changes your picture files. This shows what Keep will write onto the copy you keep.",
            &["Close"],
            true,
        );
        if let Some(r) = b.first() {
            house::target(ctx, "look:cmp:close", r.rect);
            if r.clicked() {
                out.close = true;
            }
        }
    });
    house::target(ctx, "look:cmp", shown.rect);
    if shown.dismiss {
        out.close = true;
    }
    out
}

fn body(ui: &mut Ui, m: &ExactModel, copies: usize, view: &mut View) {
    let look = theme::look();
    let ctx = ui.ctx().clone();
    summary_boxes(ui, m.box_words());
    section_head(ui, "1 \u{b7} Why this one is kept");
    let r = label(
        ui,
        &format!("These {copies} files are identical: same picture, same details, byte for byte. Any of them can be the one you keep."),
        house::BODY,
        look.text,
    );
    house::target(&ctx, "look:cmp:identical", r.rect);
    if !m.why.is_empty() {
        let r = label(ui, &format!("Why this one is kept: {}.", m.why), house::BODY, look.text);
        house::target(&ctx, "look:cmp:whykept", r.rect);
    }
    section_head(ui, "2 \u{b7} Where every file is");
    let nf = m.folders.len();
    let fw = if nf == 1 { "1 folder".to_string() } else { format!("{nf} folders") };
    label(ui, &format!("{} in {fw}. Keep or Bin follows the tick on the card.", files_word(m.files.len() as u64)), house::NOTE, look.dim);
    ui.add_space(house::S);
    if nf >= 6 || m.files.len() > FILE_LIST_MAX {
        folder_table(ui, &m.folders, true, None, view);
    } else {
        file_list(ui, m);
    }
    section_head(ui, "3 \u{b7} Details for the copy you keep");
    label(ui, "Read-only. The copies are identical, so there is nothing to move.", house::NOTE, look.dim);
    ui.add_space(house::S);
    for d in &m.details {
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(140.0, 0.0), |ui| {
                ui.set_width(140.0);
                ui.label(RichText::new(d.name).size(house::BODY).color(look.text));
            });
            ui.vertical(|ui| {
                let (text, colour) = match &d.value {
                    Some(v) => (v.as_str(), look.text),
                    None => ("Not recorded in this file", look.dim),
                };
                let text = if d.value.is_none() && d.note == Some("Not recorded in any file") { "Not recorded in any file" } else { text };
                let r = ui.label(RichText::new(text).size(house::BODY).color(colour));
                house::target(&ctx, &format!("look:cmp:xdetail:{}", d.name), r.rect);
                if let (Some(n), true) = (d.note, d.value.is_some()) {
                    label(ui, n, house::NOTE, look.dim);
                }
            });
        });
        ui.add_space(house::S);
    }
}

/// Every file as a row: folder, name, size, saved date and the result of the tick.
fn file_list(ui: &mut Ui, m: &ExactModel) {
    let look = theme::look();
    let ctx = ui.ctx().clone();
    let cell = |ui: &mut Ui, frac: f32, w: f32, s: &str, c: egui::Color32| {
        ui.allocate_ui(vec2(w * frac, 0.0), |ui| {
            ui.set_width(w * frac);
            label(ui, s, house::NOTE, c);
        });
    };
    ui.horizontal(|ui| {
        let w = ui.available_width();
        for (frac, h) in [(0.40, "Folder"), (0.18, "Name"), (0.10, "Size"), (0.16, "Saved")] {
            cell(ui, frac, w, h, look.dim);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new("Result").size(house::NOTE).color(look.dim)));
    });
    for (k, f) in m.files.iter().enumerate() {
        let r = ui.horizontal_top(|ui| {
            let w = ui.available_width();
            cell(ui, 0.40, w, &f.folder, look.text);
            cell(ui, 0.18, w, &f.name, look.dim);
            cell(ui, 0.10, w, &human(f.size), look.dim);
            cell(ui, 0.16, w, &f.saved.map(|s| format!("saved {}", day_words(s))).unwrap_or_default(), look.dim);
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                let (word, col) = if f.keep { ("Keep", house::GREEN) } else { ("Bin", look.text) };
                ui.label(RichText::new(word).size(house::NOTE).color(col));
                if let Some(why) = &f.why {
                    label(ui, why, house::NOTE, look.dim);
                }
            });
        });
        house::target(&ctx, &format!("look:cmp:xfile:{k}"), r.response.rect);
    }
}

impl super::PhotoMode {
    /// The Exact copies pop-up for group `gi`. Read-only.
    pub(super) fn compare_exact_v3_ui(&mut self, ctx: &egui::Context, gi: usize) {
        let groups = std::rc::Rc::clone(&self.dups.exact);
        let Some(g) = groups.get(gi) else {
            self.dups.look.compare = None;
            return;
        };
        let mut view = std::mem::take(&mut self.dups.look.compare_view);
        if view.group != Some(gi) {
            view = View { group: Some(gi), ..View::default() };
        }
        if exact_dialog(ctx, g, &mut view).close {
            self.dups.look.compare = None;
            view = View::default();
        }
        self.dups.look.compare_view = view;
    }
}
