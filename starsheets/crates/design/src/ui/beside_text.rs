//! What lies beside the text and is only clicked (the message bar, the dictionary's rows in the menu on a
//! word) leaves the keyboard with the text: egui takes it from a text box at any press elsewhere, and what
//! somebody types after "Undo" would go nowhere (card 634).

use egui::{Context, Event, Rect, SurrenderFocusOn};

/// Put in place by the first [`leaves_the_keyboard`].
#[derive(Default)]
struct Beside {
    now: Vec<Rect>,
    /// What the pass before drew: a press comes before anything is drawn.
    last: Vec<Rect>,
    /// egui's own setting, while the pointer is at work on one of them.
    was: Option<SurrenderFocusOn>,
}

impl egui::Plugin for Beside {
    fn debug_name(&self) -> &'static str {
        "starbase beside the text"
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        self.last = std::mem::take(&mut self.now);
        let on = |p| self.last.iter().any(|r| r.contains(p));
        let at_work = ui.input(|i| {
            // A tap brings its place along with the press, so the events count too.
            let event = i.events.iter().any(|e| matches!(e, Event::PointerButton { pos, .. } if on(*pos)));
            let busy = i.pointer.any_down() || i.pointer.any_released();
            event || (busy && i.pointer.press_origin().or(i.pointer.interact_pos()).is_some_and(on))
        });
        if at_work {
            self.was = Some(ui.ctx().options_mut(|o| std::mem::replace(&mut o.input_options.surrender_focus_on, SurrenderFocusOn::Never)));
        }
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        if let Some(was) = self.was.take() {
            ui.ctx().options_mut(|o| o.input_options.surrender_focus_on = was);
        }
    }
}

/// `rect` was drawn in this pass, and a click on it leaves the keyboard where it is. Call it every pass.
pub(super) fn leaves_the_keyboard(ctx: &Context, rect: Rect) {
    ctx.plugin_or_default::<Beside>().lock().now.push(rect);
}

#[cfg(test)]
#[path = "beside_text_tests.rs"]
mod tests;
