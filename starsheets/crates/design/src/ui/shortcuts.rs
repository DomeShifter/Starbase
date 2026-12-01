//! The keyboard-shortcuts dialog (shared parts F): a title with ✕, a search box, the shortcuts in
//! titled groups (two columns when the dialog is 640 wide or more, else one) with each key as a
//! keycap, then a footer hint and Close. Every app passes its own groups; the dialog is the same.

use super::{DIALOG_RADIUS, Look, secondary_button};
use crate::current::{space, text};
use egui::{Align2, CornerRadius, FontId, Frame, Margin, RichText, Sense, Stroke, Ui, vec2};

/// One shortcut: what it does and its keys in order ("Ctrl", "Z").
#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub name: String,
    pub keys: Vec<String>,
}

/// A titled run of shortcuts ("Common", "Format").
#[derive(Clone, Debug, PartialEq)]
pub struct ShortcutGroup {
    pub title: String,
    pub rows: Vec<Shortcut>,
}

/// What the dialog drew this frame.
pub struct ShortcutsOut {
    /// Close, ✕, Esc or a click outside.
    pub closed: bool,
    /// 1 or 2.
    pub columns: usize,
    /// The shortcut names showing after the search.
    pub shown: Vec<String>,
    pub targets: Vec<(String, egui::Rect)>,
}

const WIDTH: f32 = 760.0;
const ROW: f32 = 40.0;
const CAP_H: f32 = 28.0;

/// The groups left after `search` (matching a name or a key, any case); empty groups drop out.
pub fn filter_shortcuts(groups: &[ShortcutGroup], search: &str) -> Vec<ShortcutGroup> {
    let q = search.trim().to_lowercase();
    groups
        .iter()
        .filter_map(|g| {
            let rows: Vec<Shortcut> = g
                .rows
                .iter()
                .filter(|r| q.is_empty() || r.name.to_lowercase().contains(&q) || r.keys.iter().any(|k| k.to_lowercase().contains(&q)))
                .cloned()
                .collect();
            (!rows.is_empty()).then(|| ShortcutGroup { title: g.title.clone(), rows })
        })
        .collect()
}

/// Splits groups into `n` columns in order, so the columns end up about as tall as each other.
pub fn split_columns(groups: Vec<ShortcutGroup>, n: usize) -> Vec<Vec<ShortcutGroup>> {
    let total: usize = groups.iter().map(|g| g.rows.len() + 2).sum();
    let mut cols: Vec<Vec<ShortcutGroup>> = (0..n).map(|_| Vec::new()).collect();
    let mut used = 0;
    for g in groups {
        let col = ((used * n) / total.max(1)).min(n - 1);
        used += g.rows.len() + 2;
        cols[col].push(g);
    }
    cols
}

/// Draws the dialog. `search` is the box's text (kept by the caller); `hint` the footer line
/// ("Ctrl+/ opens this in every app"); `icon` gives the "search" and "close" icons.
pub fn shortcuts_dialog(
    ctx: &egui::Context,
    look: &Look,
    search: &mut String,
    groups: &[ShortcutGroup],
    hint: &str,
    icon: &dyn Fn(&str, egui::Color32) -> Option<egui::Image<'static>>,
) -> ShortcutsOut {
    let mut out = ShortcutsOut { closed: false, columns: 1, shown: Vec::new(), targets: Vec::new() };
    let width = (ctx.content_rect().width() - 32.0).min(WIDTH);
    let frame = Frame::new()
        .fill(look.card)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(60) });
    let shown = egui::Modal::new(egui::Id::unique("starbase_shortcuts")).frame(frame).show(ctx, |ui| {
        ui.set_width(width - 2.0 * space::XL);
        out.columns = if width >= 640.0 { 2 } else { 1 };
        let top = ui.cursor().min;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Keyboard shortcuts").size(text::TITLE).color(look.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (rect, r) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                if let Some(img) = icon("close", look.dim) {
                    img.paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(20.0, 20.0)));
                }
                out.targets.push(("shortcuts:close-x".into(), rect));
                if r.clicked() {
                    out.closed = true;
                }
            });
        });
        ui.add_space(space::M);
        let r = super::search_field_icon(ui, look, "shortcuts", search, "Search shortcuts", icon("search", look.dim));
        out.targets.push(("shortcuts:search".into(), r.rect));
        ui.add_space(space::M);
        let list = filter_shortcuts(groups, search);
        out.shown = list.iter().flat_map(|g| g.rows.iter().map(|r| r.name.clone())).collect();
        let height = (ctx.content_rect().height() - 300.0).clamp(160.0, 520.0);
        let mut list_rect = egui::Rect::NOTHING;
        egui::ScrollArea::vertical().id_salt("shortcuts_list").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            let cols = split_columns(list, out.columns);
            let full = ui.available_width();
            let gap = space::XL * 2.0;
            let col_w = (full - gap * (out.columns as f32 - 1.0)) / out.columns as f32;
            let top = ui.cursor().min;
            let mut tallest: f32 = 0.0;
            for (c, col) in cols.iter().enumerate() {
                let rect = egui::Rect::from_min_size(top + vec2(c as f32 * (col_w + gap), 0.0), vec2(col_w, 10_000.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
                for g in col {
                    group_ui(&mut child, look, g);
                }
                tallest = tallest.max(child.min_rect().height());
            }
            ui.allocate_space(vec2(full, tallest));
            list_rect = ui.min_rect();
        });
        out.targets.push(("shortcuts:list".into(), list_rect));
        if out.shown.is_empty() {
            ui.add_space(space::M);
            ui.label(RichText::new("No shortcut matches.").size(text::BODY).color(look.dim));
        }
        ui.add_space(space::M);
        ui.separator();
        ui.add_space(space::S);
        ui.horizontal(|ui| {
            ui.label(RichText::new(hint).size(text::NOTE).color(look.dim));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close = ui.add(secondary_button(look, "Close"));
                out.targets.push(("shortcuts:close".into(), close.rect));
                if close.clicked() {
                    out.closed = true;
                }
            });
        });
        out.targets.push(("shortcuts:dialog".into(), egui::Rect::from_min_max(top, ui.min_rect().max)));
    });
    if shown.should_close() {
        out.closed = true;
    }
    out
}

fn group_ui(ui: &mut Ui, look: &Look, g: &ShortcutGroup) {
    ui.add_space(space::S);
    ui.label(RichText::new(&g.title).size(text::BODY).strong().color(look.text));
    ui.add_space(space::XS);
    for r in &g.rows {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
        let p = ui.painter_at(rect);
        p.text(rect.left_center(), Align2::LEFT_CENTER, &r.name, FontId::proportional(text::BODY), look.text);
        let font = FontId::proportional(text::BODY);
        let mut x = rect.right();
        for k in r.keys.iter().rev() {
            let w = (p.layout_no_wrap(k.clone(), font.clone(), look.text).size().x + space::L).max(CAP_H);
            let cap = egui::Rect::from_min_size(egui::pos2(x - w, rect.center().y - CAP_H / 2.0), vec2(w, CAP_H));
            p.rect(cap, CornerRadius::same(6), look.hover, Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
            p.text(cap.center(), Align2::CENTER_CENTER, k, font.clone(), look.text);
            x -= w + space::XS;
        }
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, look.edge.gamma_multiply(0.6)));
    }
    ui.add_space(space::M);
}
