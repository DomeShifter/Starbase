//! A list to choose one value from (a font size, a zoom, a typeface): rows of one word, the present one
//! filled and ticked. A long list scrolls, and opens with the present value in sight.

use super::{Look, MENU_INSET, menu_row_button, menu_style, menu_words};
use crate::current::text;
use egui::{Align, Ui, pos2};

/// The tallest a list gets before it scrolls.
const TALLEST: f32 = 360.0;

/// Draws `rows` (value, word, whether it is the present one) in an open menu, `width` wide; the chosen value.
/// A choice closes the menu.
pub fn tick_list<T>(ui: &mut Ui, look: &Look, width: f32, rows: impl Iterator<Item = (T, String, bool)>) -> Option<T> {
    // Only when it opens: afterwards the list stays where it was scrolled to.
    let (id, pass) = (ui.scope_id().with("tick_list"), ui.ctx().cumulative_pass_nr());
    let opens = ui.data(|d| d.get_temp::<u64>(id)).is_none_or(|last| last + 1 < pass);
    ui.data_mut(|d| d.insert_temp(id, pass));
    let mut chosen = None;
    egui::ScrollArea::vertical().max_height(TALLEST).show(ui, |ui| {
        menu_style(ui, look, width);
        for (value, word, on) in rows {
            let b = menu_row_button(None, menu_words(ui, &word, text::BODY, look.text), "", look.text);
            let b = b.wrap_mode(egui::TextWrapMode::Truncate).min_size(egui::vec2(width, super::MENU_ROW_HEIGHT));
            let r = ui.add(if on { b.fill(look.selected).frame_when_inactive(true) } else { b });
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &word));
            if on {
                super::menu_choices::paint_tick(ui.painter(), pos2(r.rect.right() - MENU_INSET, r.rect.center().y), look.accent);
                if opens {
                    r.scroll_to_me(Some(Align::Center));
                }
            }
            if r.clicked() {
                chosen = Some(value);
                ui.close();
            }
        }
    });
    chosen
}
