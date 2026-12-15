//! Card 355 S3c (design approved 2026-12-14): the header of the public-link viewer, one for Sheets,
//! Docs and Slides.
//!
//! ```text
//! [logo] File name (middle-truncated) [(eye) View only]      Shared with a public link  [Download]
//! ```
//!
//! Exactly one of the badge and the Download button shows: View only on = badge, no Download; View
//! only off = Download, no badge. Nothing else: no menus, toolbar, Share, account or switcher.
//!
//! Test-hook names: `public:logo`, `public:name`, `public:badge`, `public:note`, `public:download`.

use egui::{Align, Color32, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, vec2};

use crate::header::{self, HEIGHT, SIDE};
use crate::topbar;
use crate::ui::{Look, rgb, secondary_button};

/// The bar is always the light look (Docs, Sheets and Slides are light apps), colours from the one
/// source: background = the house page colour, line / pill / muted text / button outline = the
/// light palette (design mockup viewer-v1, section 4 of the S3 spec).
pub const BAR_FILL: crate::Hex = crate::current::sheets::PAGE;
pub const BAR_LINE: crate::Hex = crate::deep_space::LIGHT.line;
pub const BADGE_FILL: crate::Hex = crate::deep_space::LIGHT.pill;
pub const MUTED: crate::Hex = crate::deep_space::LIGHT.muted;
pub const OUTLINE: crate::Hex = crate::deep_space::LIGHT.outline;
/// Text sizes: the badge 13, the note 12 (the house minimum).
pub const BADGE_TEXT: f32 = 13.0;
pub const NOTE_TEXT: f32 = 12.0;
/// The note on the right.
pub const NOTE: &str = "Shared with a public link";
pub const DOWNLOAD: &str = "Download";
pub const VIEW_ONLY: &str = "View only";

/// What the bar shows.
pub struct Bar<'a> {
    /// "sheets", "docs" or "slides": which logo.
    pub app: &'a str,
    pub name: &'a str,
    /// The link allows download (`Meta::download`). False shows the badge instead.
    pub download: bool,
}

/// What the bar did this frame.
#[derive(Default)]
pub struct Out {
    /// The Download button was clicked (the app then fetches `/api/public/T/download`).
    pub download: bool,
    /// Named rectangles for the test hook.
    pub targets: Vec<(&'static str, Rect)>,
}

/// Draws the bar across the full width of `ui` at [`HEIGHT`].
pub fn show(ui: &mut Ui, bar: &Bar<'_>) -> Out {
    // The Download outline is the palette's outline grey; text and fill come from the light look.
    let look = &Look::LIGHT.with_edge(rgb(OUTLINE));
    let mut out = Out::default();
    let width = ui.available_width();
    let (full, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    let (fill, line) = (rgb(BAR_FILL), rgb(BAR_LINE));
    let muted = rgb(MUTED);
    ui.painter().rect_filled(full, 0.0, fill);
    ui.painter().line_segment([Pos2::new(full.min.x, full.max.y - 0.5), Pos2::new(full.max.x, full.max.y - 0.5)], Stroke::new(1.0, line));
    let inner = full.shrink2(vec2(f32::from(SIDE), 0.0));

    // Right block first, so the left block takes what is left.
    let right_w = {
        let mut w = 0.0;
        let note = ui.painter().layout_no_wrap(NOTE.to_string(), header::font(ui.ctx(), NOTE_TEXT), muted).size().x;
        w += note;
        if bar.download {
            w += 16.0 + secondary_button(look, DOWNLOAD).painted_icon(crate::ui::view_bar::download_icon).width(ui);
        }
        w
    };
    let right = Rect::from_min_max(Pos2::new((inner.max.x - right_w).max(inner.min.x), inner.min.y), inner.max);
    ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
        if bar.download {
            let r = ui.add(secondary_button(look, DOWNLOAD).painted_icon(crate::ui::view_bar::download_icon));
            out.download = r.clicked();
            out.targets.push(("public:download", r.rect));
            ui.add_space(16.0);
        }
        let n = ui.label(RichText::new(NOTE).size(NOTE_TEXT).color(muted));
        out.targets.push(("public:note", n.rect));
    });

    // Left: logo, name, badge.
    let left = Rect::from_min_max(inner.min, Pos2::new((right.min.x - 16.0).max(inner.min.x), inner.max.y));
    ui.scope_builder(UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)), |ui| {
        let logo = ui.add(topbar::app_logo_or_drive(bar.app, topbar::LOGO));
        out.targets.push(("public:logo", logo.rect));
        ui.add_space(8.0);
        let badge_w = if bar.download { 0.0 } else { 8.0 + badge_width(ui) };
        let room = (ui.available_width() - badge_w).max(0.0);
        let name = header::fit_name(ui, bar.name, room);
        let n = ui.label(RichText::new(name).size(header::NAME_TEXT).color(rgb(crate::current::sheets::TEXT)));
        out.targets.push(("public:name", n.rect));
        if !bar.download {
            ui.add_space(8.0);
            let b = badge(ui);
            out.targets.push(("public:badge", b));
        }
    });
    out
}

fn badge_width(ui: &Ui) -> f32 {
    let w = ui.painter().layout_no_wrap(VIEW_ONLY.to_string(), header::font(ui.ctx(), BADGE_TEXT), Color32::WHITE).size().x;
    10.0 + 16.0 + 6.0 + w + 10.0
}

/// The pill: eye icon + "View only".
fn badge(ui: &mut Ui) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(badge_width(ui), 24.0), Sense::hover());
    let (fill, ink) = (rgb(BADGE_FILL), rgb(MUTED));
    ui.painter().rect_filled(rect, 12.0, fill);
    let icon = Rect::from_center_size(Pos2::new(rect.min.x + 10.0 + 8.0, rect.center().y), vec2(16.0, 16.0));
    header::eye(ui.painter(), icon, ink);
    // A label (not painted text) so the accessibility tree and the kittest find "View only".
    let at = Rect::from_min_max(Pos2::new(icon.max.x + 6.0, rect.min.y), rect.max);
    ui.scope_builder(UiBuilder::new().max_rect(at).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.label(RichText::new(VIEW_ONLY).size(BADGE_TEXT).color(ink));
    });
    rect
}

#[cfg(test)]
#[path = "public_bar_tests.rs"]
mod tests;
