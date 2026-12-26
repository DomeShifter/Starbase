//! Card 638: the control of "Page colour in dark mode", one for every app that shows Docs' settings.

use super::{Look, Swatch, custom_colour, secondary_button, swatch_row};
use crate::current::{size, space, text};
use crate::page_dark::{COLOURS, PageDark, Rgb, choose, chosen};
use egui::{Color32, Id, Rect, RichText, Stroke, Ui};

pub const PAGE_DARK_PARTS: [&str; 3] = ["Dark", "White", "Colour"];
/// Room for one swatch in its row.
const CELL: f32 = 40.0;
/// How far below the top of a [`swatch_row`] its circles have their middle.
const CIRCLE_AT: f32 = 16.0;

/// Dark, White or a colour; a click keeps it at once. In light mode a note says why nothing changes
/// now. Returns where each part is, by a name for the test hook.
pub fn page_dark_choice(ui: &mut Ui, look: &Look, dark_mode: bool) -> Vec<(String, Rect)> {
    let now = chosen();
    let part = match now {
        PageDark::Dark => 0,
        PageDark::White => 1,
        PageDark::Colour(_) => 2,
    };
    let (picked, parts) = super::segmented(ui, look, &PAGE_DARK_PARTS, part, &[90.0; 3]);
    let mut at: Vec<(String, Rect)> = ["dark", "white", "colour"].iter().zip(&parts).map(|(n, r)| (n.to_string(), r.rect)).collect();
    let mut to = match picked {
        Some(0) => Some(PageDark::Dark),
        Some(1) => Some(PageDark::White),
        Some(2) if part != 2 => Some(PageDark::Colour(COLOURS[0].1)),
        _ => None,
    };
    if let PageDark::Colour(c) = now {
        ui.add_space(space::S);
        to = colours(ui, look, c, &mut at).map(PageDark::Colour).or(to);
    }
    if let Some(to) = to {
        choose(to);
        ui.ctx().request_repaint();
    }
    if !dark_mode {
        ui.add_space(space::XS);
        ui.label(RichText::new("You are using light mode now, where pages are white.").size(text::NOTE).color(look.dim));
    }
    at
}

/// The colours in a row, the one in use ringed (a mixed one stands at the end), and "Other colour...".
fn colours(ui: &mut Ui, look: &Look, now: Rgb, at: &mut Vec<(String, Rect)>) -> Option<Rgb> {
    let c32 = |[r, g, b]: Rgb| Color32::from_rgb(r, g, b);
    let mut all: Vec<(&str, Rgb)> = COLOURS.to_vec();
    if !all.iter().any(|(_, c)| *c == now) {
        all.push(("Your own colour", now));
    }
    let mut picked = None;
    // The colour being mixed, while its window is open; forgotten when Settings closes under it.
    let mixing = Id::unique("starbase_page_colour_mix");
    let frame = ui.ctx().cumulative_frame_nr();
    let mut mix = ui.data(|d| d.get_temp::<(u64, Color32)>(mixing)).filter(|(f, _)| frame.saturating_sub(*f) <= 1).map(|(_, c)| c);
    ui.horizontal_top(|ui| {
        let row = ui.vertical(|ui| {
            // The circles' middle at the button's middle.
            ui.add_space(size::BUTTON_HEIGHT / 2.0 - CIRCLE_AT);
            ui.set_width(CELL * all.len() as f32);
            let items: Vec<Swatch> = all.iter().map(|(n, c)| Swatch { colour: c32(*c), name: n.to_string(), changed: false }).collect();
            swatch_row(ui, look, &items, all.iter().position(|(_, c)| *c == now))
        });
        for ((name, c), r) in all.iter().zip(&row.inner.responses) {
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *c == now, *name));
            // An edge, or Black and Midnight would be lost on a dark window and Cream on a light one.
            ui.painter().circle_stroke(r.rect.center(), r.rect.width() / 2.0 - 3.0, Stroke::new(1.0, look.edge));
            at.push((name.to_lowercase().replace(' ', "-"), r.rect));
        }
        picked = row.inner.clicked.map(|i| all[i].1);
        ui.add_space(space::S);
        let other = ui.add(secondary_button(look, "Other colour..."));
        at.push(("other".into(), other.rect));
        if other.clicked() {
            mix = Some(c32(now));
        }
    });
    if let Some(mut c) = mix {
        let out = custom_colour(ui.ctx(), look, "page_colour", &mut c);
        at.push(("mix-cancel".into(), out.cancel));
        at.push(("mix-choose".into(), out.choose));
        mix = out.done.is_none().then_some(c);
        if out.done == Some(true) {
            picked = Some([c.r(), c.g(), c.b()]);
        }
    }
    ui.data_mut(|d| match mix {
        Some(c) => {
            d.insert_temp(mixing, (frame, c));
        }
        None => d.remove::<(u64, Color32)>(mixing),
    });
    picked
}
