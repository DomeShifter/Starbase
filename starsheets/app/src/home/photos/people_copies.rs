//! Card 654: a person's Faces tab shows each photo once. A face kept in several files (the same file, or
//! one saved again, made smaller or recoloured: the server decides) is one tile with a small mark, "3".
//! The mark opens the list of those files. What is done with a tile is done with exactly the faces the
//! server listed for it ([`FaceCard::ids`]).

use std::collections::{HashMap, HashSet};

use egui::{Color32, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde_json::Value as Json;
use starbase_design::ui::plural;
use starbase_design::vscroll::thousands;

use super::super::{PhotoMode, SMALL, Viewer};
use super::faces::Pages;
use super::fix::CHUNK;
use super::{FaceCard, face_card};
use crate::house;
use crate::store::Backend;
use crate::theme;

/// One face behind a tile, and the files it is in.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) struct FaceCopy {
    pub face: i64,
    pub id: String,
    pub v: String,
    pub bx: [f32; 4],
    pub files: Vec<String>,
}

/// The `copies` of one face of the server's page.
pub(super) fn copies_of(f: &Json) -> Vec<FaceCopy> {
    let one = |c: &Json| {
        let FaceCard { face, id, v, bx, .. } = face_card(c)?;
        let files = c["files"].as_array()?.iter().filter_map(|i| i.as_str().map(str::to_string)).collect();
        Some(FaceCopy { face, id, v, bx, files })
    };
    f["copies"].as_array().into_iter().flatten().filter_map(one).collect()
}

impl FaceCard {
    /// Every face this tile stands for: what an answer about it is sent for.
    pub fn ids(&self) -> Vec<i64> {
        if self.copies.is_empty() { vec![self.face] } else { self.copies.iter().map(|c| c.face).collect() }
    }

    /// The files it is in.
    pub fn files(&self) -> usize {
        self.copies.iter().map(|c| c.files.len()).sum::<usize>().max(1)
    }

    /// What is left of the tile when `keep` changed its copies; None: nothing.
    fn left(mut self, keep: impl Fn(&mut FaceCopy) -> bool) -> Option<FaceCard> {
        self.copies.retain_mut(|c| keep(c) && !c.files.is_empty());
        let shown = self.copies.iter().find(|c| c.face == self.face).or(self.copies.first())?.clone();
        (self.face, self.v, self.bx) = (shown.face, shown.v, shown.bx);
        if !shown.files.contains(&self.id) {
            self.id = shown.files[0].clone();
        }
        if self.files() == 1 {
            self.copies.clear();
        }
        Some(self)
    }
}

/// Tiles, and the files they stand for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub faces: usize,
    pub files: usize,
}

impl Count {
    /// "1 face (5 copies)", "3 faces (7 files)", or just "3 faces".
    pub fn words(self) -> String {
        self.with("face", "faces")
    }

    /// "1 face selected (5 copies)".
    pub fn selected(self) -> String {
        self.with("face selected", "faces selected")
    }

    fn with(self, one: &str, many: &str) -> String {
        let n = plural(self.faces as u64, one, many);
        match self {
            Count { faces, files } if files <= faces => n,
            Count { faces: 1, files } => format!("{n} ({} copies)", thousands(files as u64)),
            Count { files, .. } => format!("{n} ({} files)", thousands(files as u64)),
        }
    }

    /// The question's own line about them, when there are copies.
    pub fn counts_for(self) -> Option<String> {
        match self {
            Count { faces, files } if files <= faces => None,
            Count { faces: 1, files } => Some(format!("This counts for all {} copies of the photo.", thousands(files as u64))),
            Count { files, .. } => Some(format!("This counts for every copy of these photos, {} files in all.", thousands(files as u64))),
        }
    }
}

/// Which tile each face seen on this person's page is in (its shown face) and in how many files: what is
/// ticked is still counted right when the grid has let go of its page.
#[derive(Default)]
pub(super) struct Known(HashMap<i64, (i64, usize)>);

impl Known {
    pub fn take(&mut self, list: &[FaceCard]) {
        for f in list {
            self.0.insert(f.face, (f.face, 1));
            for c in &f.copies {
                self.0.insert(c.face, (f.face, c.files.len()));
            }
        }
    }

    pub fn count(&self, ids: impl IntoIterator<Item = i64>) -> Count {
        let (mut tiles, mut files) = (HashSet::new(), 0);
        for i in ids {
            let (tile, n) = self.0.get(&i).copied().unwrap_or((i, 1));
            tiles.insert(tile);
            files += n;
        }
        Count { faces: tiles.len(), files }
    }

    /// `ids` in parts of at most [`CHUNK`], cut between tiles: a tile's faces go in one step, or none.
    pub fn parts(&self, ids: &[i64]) -> Vec<Vec<i64>> {
        let tile = |i: &i64| self.0.get(i).map_or(*i, |t| t.0);
        let mut ids = ids.to_vec();
        ids.sort_by_key(|i| (tile(i), *i));
        let mut out: Vec<Vec<i64>> = Vec::new();
        for t in ids.chunk_by(|a, b| tile(a) == tile(b)) {
            for t in t.chunks(CHUNK) {
                match out.last_mut() {
                    Some(p) if p.len() + t.len() <= CHUNK => p.extend(t),
                    _ => out.push(t.to_vec()),
                }
            }
        }
        out
    }
}

impl Pages {
    pub fn count(&self, ids: impl IntoIterator<Item = i64>) -> Count {
        self.known.count(ids)
    }

    pub fn parts(&self, ids: &[i64]) -> Vec<Vec<i64>> {
        self.known.parts(ids)
    }

    /// Faces taken out here: gone from the grid at once. A tile that keeps a copy stays.
    pub fn drop_faces(&mut self, ids: &[i64]) {
        self.change(|f| if f.copies.is_empty() { (!ids.contains(&f.face)).then_some(f) } else { f.left(|c| !ids.contains(&c.face)) });
    }

    /// Files that went to the bin: no longer among a tile's copies (their own faces: [`Self::drop_faces`]).
    pub fn drop_files(&mut self, gone: &HashSet<&String>) {
        self.change(|f| {
            if f.copies.is_empty() {
                return Some(f);
            }
            f.left(|c| {
                c.files.retain(|i| !gone.contains(i));
                true
            })
        });
    }

    /// The totals follow at once when `ids` are taken out (the server's answer puts the true ones).
    pub fn lessen(&mut self, ids: &[i64]) {
        let stay = self.held_faces().filter(|f| f.ids().iter().any(|i| ids.contains(i)) && !f.ids().iter().all(|i| ids.contains(i))).count();
        let n = self.count(ids.iter().copied()).faces.saturating_sub(stay);
        self.faces_total = self.faces_total.saturating_sub(n);
        self.total = self.total.saturating_sub(n);
    }
}

/// The mark's height, and its icon.
const MARK_H: f32 = 22.0;
const MARK_ICON: f32 = 13.0;
/// The window: width, a row, its small picture, and the height it leaves free around the list.
const WIDTH: f32 = 520.0;
const ROW: f32 = 60.0;
const THUMB: egui::Vec2 = vec2(56.0, 44.0);
const AROUND: f32 = 300.0;

/// The number on the mark.
fn mark_words(files: usize) -> String {
    if files > 999 { "999+".into() } else { files.to_string() }
}

/// The mark at the lower right of a face at `rect`: the copy sign and how many files. Filled under the pointer.
/// It takes its own clicks, not the face's.
pub(super) fn mark(ui: &mut Ui, ctx: &egui::Context, rect: Rect, i: usize, f: &FaceCard) -> egui::Response {
    let n = mark_words(f.files());
    let painter = ui.painter().clone();
    let text = |c| painter.layout_no_wrap(n.clone(), egui::FontId::proportional(house::NOTE), c);
    let w = MARK_ICON + text(Color32::WHITE).size().x + 20.0;
    let at = Rect::from_min_max(rect.right_bottom() + vec2(5.0 - w, 3.0 - MARK_H), rect.right_bottom() + vec2(5.0, 3.0));
    let r = ui.interact(at, ui.scope_id().with(("face-copies", f.face)), Sense::click());
    // It may stand out of the face into the gap, but never out of the grid.
    let p = painter.with_clip_rect(at.expand(1.0).intersect(ui.clip_rect()));
    let look = theme::look();
    let (fill, ink, edge) = if r.hovered() { (look.accent, look.on_accent, look.accent) } else { (look.dialog, look.text, theme::text_dim()) };
    p.rect(at, MARK_H / 2.0, fill, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    let icon = Rect::from_center_size(pos2(at.left() + 7.0 + MARK_ICON / 2.0, at.center().y), vec2(MARK_ICON, MARK_ICON));
    if let Some(img) = crate::icons::icon_in("content_copy", ink) {
        img.paint_at(&ui.new_child(egui::UiBuilder::new().max_rect(at).layer_id(ui.layer_id())), icon);
    }
    let g = text(ink);
    p.galley(pos2(icon.right() + 5.0, at.center().y - g.size().y / 2.0), g, ink);
    let shown = at.intersect(ui.clip_rect());
    if shown.height() >= MARK_H / 2.0 {
        house::target(ctx, &format!("people:face-copies:{i}"), shown);
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{} copies", f.files())));
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{} copies", thousands(f.files() as u64)))
}

/// A picture's folder: "Media › Photos from 2023".
fn folder_words(path: &str) -> String {
    let (name, above) = super::super::super::viewer::folder_label(path);
    if above.is_empty() { name } else { format!("{above} › {name}") }
}

impl PhotoMode {
    /// The window behind the mark: the files the photo is in, each with Open. Its list follows the page.
    pub(super) fn copies_window(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(mut f) = self.alb.ppl.copies.take() else { return };
        // The page may have been read again under it.
        if let Some(now) = self.alb.ppl.pages.held_faces().find(|x| x.ids().contains(&f.face)) {
            f = now.clone();
        }
        let at: Vec<usize> = f.copies.iter().flat_map(|c| &c.files).filter_map(|id| self.pics.iter().position(|p| &p.id == id)).collect();
        if at.len() < 2 {
            return;
        }
        let screen = ctx.content_rect();
        let width = WIDTH.min(screen.width() - 4.0 * house::L);
        let (mut close, mut done, mut open) = (false, false, None);
        let title = format!("{} copies of this photo", thousands(at.len() as u64));
        house::dialog(ctx, "people_face_copies", width, &title, Some(&mut close), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = house::M;
                let (r, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                let p = ui.painter_at(r);
                self.face_ui(ctx, store, &p, (&f.id, &f.v, f.bx), Some(f.face), r.center(), 24.0);
                let line = "What you decide about this face counts for all of them.";
                ui.add(egui::Label::new(egui::RichText::new(line).size(house::BODY).color(theme::text_dim())).wrap());
            });
            ui.add_space(house::S);
            let height = (screen.height() - AROUND).max(2.0 * ROW);
            ui.spacing_mut().item_spacing.y = 0.0;
            let out = egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show_rows(ui, ROW, at.len(), |ui, rows| {
                for n in rows {
                    if self.copy_row(ui, ctx, store, n, at[n]) {
                        open = Some(at[n]);
                    }
                }
            });
            house::target(ctx, "people:copies-list", out.inner_rect);
            let b = starbase_design::ui::dialog_footer(ui, theme::look(), &["Close"], true);
            house::target(ctx, "people:copies-close", b[0].rect);
            done = b[0].clicked();
        });
        // Escape is this window's, and nothing else's in this frame.
        let escape = starbase_design::typing::consume_escape(ctx);
        if let Some(i) = open {
            self.viewer = Some(Viewer::new(i, self.pics.len()));
        } else if !(close || done || escape) {
            self.alb.ppl.copies = Some(f);
        }
    }

    /// One file: its small picture, name, folder and size, and Open. True when that was clicked.
    fn copy_row(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, n: usize, i: usize) -> bool {
        let look = theme::look();
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - house::SCROLL_ROOM, ROW), Sense::hover());
        house::target(ctx, &format!("people:copy:{n}"), r.intersect(ui.clip_rect()));
        ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, theme::divider()));
        let (id, v, name, folder, size) = {
            let p = &self.pics[i];
            (p.id.clone(), p.v.clone(), p.name.clone(), folder_words(&p.folder), super::super::super::size_text(p.size))
        };
        let pic = Rect::from_center_size(pos2(r.left() + THUMB.x / 2.0, r.center().y), THUMB);
        self.want_id(ctx, store, &id, v.as_deref(), SMALL);
        let frame = self.frame;
        match self.tex.get(&(id, SMALL), frame) {
            Some(t) => {
                let s = t.size_vec2();
                let uv = super::super::albums::fill_uv(s.x, s.y, THUMB.x / THUMB.y);
                ui.painter().add(egui::epaint::RectShape::filled(pic, 4, Color32::WHITE).with_texture(t.id(), uv));
            }
            None => {
                ui.painter().rect_filled(pic, 4, theme::hover());
            }
        }
        let button = Rect::from_min_max(pos2(r.right() - 72.0, r.top()), r.right_bottom());
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(button).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let open = row.add(house::link("Open"));
        house::target(ctx, &format!("people:copy-open:{n}"), open.rect.intersect(ui.clip_rect()));
        let g = ui.painter().layout_no_wrap(size, egui::FontId::proportional(house::NOTE), theme::text_dim());
        let size_at = pos2(button.left() - house::S - g.size().x, r.center().y - g.size().y / 2.0);
        ui.painter().galley(size_at, g, theme::text_dim());
        let words = Rect::from_min_max(pos2(pic.right() + house::M, r.top() + 9.0), pos2(size_at.x - house::M, r.bottom() - 6.0));
        let mut words = ui.new_child(egui::UiBuilder::new().max_rect(words).layout(egui::Layout::top_down(egui::Align::Min)));
        words.spacing_mut().item_spacing.y = 2.0;
        words.add(egui::Label::new(egui::RichText::new(&name).size(house::BODY).color(look.text)).truncate()).on_hover_text(&name);
        words.add(egui::Label::new(egui::RichText::new(&folder).size(house::NOTE).color(theme::text_dim())).truncate()).on_hover_text(&folder);
        open.clicked()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A tile of faces `f` (face, files), the first one shown.
    fn tile(f: &[(i64, &[&str])]) -> Json {
        let one = |(face, files): &(i64, &[&str])| json!({"face": face, "id": files[0], "v": format!("v{face}"), "box": [0.1, 0.1, 0.2, 0.2], "files": files});
        let mut v = one(&f[0]);
        v["sure"] = json!(10);
        v["copies"] = json!(f.iter().map(one).collect::<Vec<_>>());
        v
    }

    fn plain(face: i64) -> Json {
        json!({"face": face, "id": format!("p{face}"), "v": "1", "box": [0.1, 0.1, 0.2, 0.2], "sure": 90})
    }

    fn pages(faces: Vec<Json>) -> Pages {
        let mut p = Pages::default();
        p.open("p1");
        p.take_person(&json!({"faces_total": faces.len(), "photos_total": 9, "to_check": 1, "sure_line": 60}));
        let _ = p.plan(0..faces.len());
        p.take_page(p.generation, 0, Some(&json!({"total": faces.len(), "from": 0, "faces": faces, "version": "a"})));
        p
    }

    #[test]
    fn words_say_faces_and_copies_and_stay_as_they_were_without_copies() {
        let c = |faces, files| Count { faces, files };
        assert_eq!((c(1, 1).words(), c(2, 2).selected()), ("1 face".into(), "2 faces selected".into()));
        assert_eq!((c(1, 5).words(), c(1, 5).selected()), ("1 face (5 copies)".into(), "1 face selected (5 copies)".into()));
        assert_eq!((c(3, 7).words(), c(3, 7).selected()), ("3 faces (7 files)".into(), "3 faces selected (7 files)".into()));
        assert_eq!(c(0, 0).selected(), "0 faces selected");
        assert_eq!(c(2, 2).counts_for(), None);
        assert_eq!(c(1, 5).counts_for().unwrap(), "This counts for all 5 copies of the photo.");
        assert_eq!(c(3, 7).counts_for().unwrap(), "This counts for every copy of these photos, 7 files in all.");
        assert_eq!((mark_words(5), mark_words(999), mark_words(1000)), ("5".into(), "999".into(), "999+".into()));
        assert_eq!((folder_words("Media/Photos from 2023"), folder_words("Media")), ("Media › Photos from 2023".into(), "Media".into()));
    }

    #[test]
    fn a_tile_that_loses_faces_or_files_keeps_the_rest() {
        let mut p = pages(vec![tile(&[(1, &["a", "a2"]), (2, &["b"])]), plain(3)]);
        assert_eq!(p.face(0).unwrap().ids(), [1, 2]);
        assert_eq!((p.face(0).unwrap().files(), p.face(1).unwrap().files()), (3, 1));
        // Not the whole tile: it stays, and the total with it.
        p.lessen(&[1]);
        p.drop_faces(&[1]);
        let f = p.face(0).unwrap();
        assert_eq!((f.face, f.id.as_str(), f.v.as_str(), f.files(), f.copies.len(), p.faces_total), (2, "b", "v2", 1, 0, 2));
        // All of it, ticked a page ago or not.
        p.lessen(&[2, 3]);
        p.drop_faces(&[2, 3]);
        assert_eq!((p.held(), p.faces_total), (0, 0));
        // Files in the bin.
        let mut p = pages(vec![tile(&[(1, &["a", "a2"]), (2, &["b"])])]);
        p.drop_files(&HashSet::from([&"a".to_string()]));
        let f = p.face(0).unwrap();
        assert_eq!((f.face, f.id.as_str(), f.files()), (1, "a2", 2));
        p.drop_files(&HashSet::from([&"a2".to_string()]));
        let f = p.face(0).unwrap();
        assert_eq!((f.face, f.id.as_str(), f.files(), f.ids()), (2, "b", 1, vec![2]));
    }

    #[test]
    fn a_yes_for_a_tile_is_one_less_to_check() {
        let mut p = pages(vec![tile(&[(1, &["a"]), (2, &["b"])]), plain(3)]);
        p.confirmed(&[1]);
        assert_eq!(p.to_check, 1, "one copy is not the tile");
        p.confirmed(&[1, 2]);
        assert_eq!(p.to_check, 0);
    }

    #[test]
    fn a_selection_and_its_parts_never_cut_a_tile() {
        // 260 tiles of three faces: 780 faces.
        let faces: Vec<Json> = (0..200).map(|i| tile(&[(i * 3 + 2, &["a"]), (i * 3, &["b"]), (i * 3 + 1, &["c", "d"])])).collect();
        let p = pages(faces);
        assert_eq!(p.count([0, 1, 2, 5]), Count { faces: 2, files: 5 }, "of the second tile one face, as ticked");
        let some = super::super::fix::range_ids(&p, 0, 199);
        assert_eq!(some.len(), 498, "whole tiles, at most 500 faces");
        let all = super::super::fix::shown_ids(&p, 0..200);
        assert_eq!((all.len(), p.count(all.iter().copied())), (600, Count { faces: 200, files: 800 }));
        let parts = p.parts(&all);
        assert_eq!(parts.iter().map(Vec::len).collect::<Vec<_>>(), [498, 102]);
        for part in &parts {
            assert!(part.iter().all(|f| (0..3).all(|k| part.contains(&(f / 3 * 3 + k)))), "a tile in two parts");
        }
        let mut sent = parts.concat();
        sent.sort_unstable();
        assert_eq!(sent, (0..600).collect::<Vec<i64>>());
        // Faces nobody has seen on a page stand for themselves.
        assert_eq!(p.count([9001, 9002]), Count { faces: 2, files: 2 });
    }
}
