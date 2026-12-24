//! Whether words are marked on the screen outside a text box (card 578). The drawing library also calls a
//! plain click on copyable words a selection, though nothing is marked; that must not take Ctrl+C away from
//! the files or pictures behind a window.

use egui::text_selection::LabelSelectionState;
use egui::{PointerButton, Pos2};

/// A press that moves less than this many points marks nothing.
const STILL: f32 = 3.0;

/// How the last press went: it only pointed, or it marked words (a drag, a double or triple click, or a
/// Shift+click). Put in place by [`super::arrow_over_words`].
#[derive(Default)]
pub(super) struct Marks {
    pressed_at: Option<Pos2>,
    marked: bool,
}

impl egui::Plugin for Marks {
    fn debug_name(&self) -> &'static str {
        "starbase marked words"
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        ui.input(|i| {
            let p = &i.pointer;
            let at = p.interact_pos();
            if p.primary_pressed() {
                (self.pressed_at, self.marked) = (at, i.modifiers.shift);
            }
            if (p.primary_down() || p.primary_released())
                && let (Some(from), Some(at)) = (self.pressed_at, at)
            {
                self.marked |= from.distance(at) >= STILL;
            }
            self.marked |= p.button_double_clicked(PointerButton::Primary) || p.button_triple_clicked(PointerButton::Primary);
        });
    }
}

/// Whether words are marked on the screen, outside a text box: then Ctrl+C is theirs, not the files' or
/// pictures' behind them.
pub fn words_selected(ctx: &egui::Context) -> bool {
    let selected = ctx.plugin_opt::<LabelSelectionState>().is_some_and(|p| p.lock().has_selection());
    selected && ctx.plugin_opt::<Marks>().is_none_or(|p| p.lock().marked)
}
