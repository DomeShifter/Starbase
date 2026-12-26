//! Card 638: the control of "Page colour in dark mode", one for every app that shows Docs' settings.

use super::Look;
use crate::current::{space, text};
use crate::page_dark::{PageDark, choose, chosen};
use egui::{Rect, RichText, Ui};

pub const PAGE_DARK_PARTS: [&str; 2] = ["Dark", "White"];

/// Dark or White; a click keeps it at once. In light mode a note says why nothing changes now.
/// Returns where each part is.
pub fn page_dark_choice(ui: &mut Ui, look: &Look, dark_mode: bool) -> [Rect; 2] {
    let now = usize::from(chosen() == PageDark::White);
    let (picked, parts) = super::segmented(ui, look, &PAGE_DARK_PARTS, now, &[90.0, 90.0]);
    if let Some(i) = picked {
        choose(if i == 1 { PageDark::White } else { PageDark::Dark });
        ui.ctx().request_repaint();
    }
    if !dark_mode {
        ui.add_space(space::XS);
        ui.label(RichText::new("You are using light mode now, where pages are white.").size(text::NOTE).color(look.dim));
    }
    [parts[0].rect, parts[1].rect]
}
