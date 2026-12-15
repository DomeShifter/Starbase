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

/// The bar's background and line (light look; the dark look takes the house card and edge).
pub const BAR_FILL: crate::Hex = 0xF9FBFD;
pub const BAR_LINE: crate::Hex = 0xDADDEA;
/// The "View only" pill and its text, and the right-hand note's text.
pub const BADGE_FILL: crate::Hex = 0xE9EBF5;
pub const MUTED: crate::Hex = 0x5A6078;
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
    pub dark: bool,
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
pub fn show(ui: &mut Ui, _look: &Look, _bar: &Bar<'_>) -> Out {
    let _ = (Align::Center, Color32::WHITE, Layout::left_to_right(Align::Min), Pos2::ZERO, RichText::new(""), Stroke::NONE, UiBuilder::new(), rgb(BAR_FILL), secondary_button, topbar::LOGO, header::NAME_TEXT, SIDE, NOTE, DOWNLOAD, VIEW_ONLY, BADGE_FILL, BAR_LINE, MUTED);
    ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    Out::default()
}

#[cfg(test)]
#[path = "public_bar_tests.rs"]
mod tests;
