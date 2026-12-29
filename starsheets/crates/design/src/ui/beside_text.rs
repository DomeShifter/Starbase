//! What lies beside the text and is only clicked (the message bar, the dictionary's rows in the menu on a
//! word) leaves the keyboard with the text: egui takes it from a text box at any press elsewhere, and what
//! somebody types after "Undo" would go nowhere (card 634).

use egui::{Context, Event, Id, LayerId, Pos2, Rect, SurrenderFocusOn};

/// egui drops a focus that is asked for while a window still lies over the widget: so often it is asked again.
const ASK_AGAIN: u8 = 3;

/// Put in place by the first [`leaves_the_keyboard`].
#[derive(Default)]
struct Beside {
    now: Vec<(Option<LayerId>, Rect)>,
    /// What the pass before drew: a press comes before anything is drawn.
    last: Vec<(Option<LayerId>, Rect)>,
    /// egui's own setting, while the pointer is at work on one of them.
    was: Option<SurrenderFocusOn>,
    /// Gets the keyboard back, and how often that is asked for yet.
    back: Option<(Id, u8)>,
}

impl egui::Plugin for Beside {
    fn debug_name(&self) -> &'static str {
        "starbase beside the text"
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        self.last = std::mem::take(&mut self.now);
        let at: Vec<Pos2> = ui.input(|i| {
            // A tap brings its place along with the press, so the events count too.
            let events = i.events.iter().filter_map(|e| if let Event::PointerButton { pos, .. } = e { Some(*pos) } else { None });
            let busy = i.pointer.any_down() || i.pointer.any_released();
            events.chain(i.pointer.press_origin().or(i.pointer.interact_pos()).filter(|_| busy)).collect()
        });
        // Not where a window lies over it: a click there is the window's.
        let free = |layer: Option<LayerId>, p| layer.is_none_or(|l| ui.ctx().layer_id_at(p).is_none_or(|top| top == l));
        if at.into_iter().any(|p| self.last.iter().any(|(layer, r)| r.contains(p) && free(*layer, p))) {
            self.was = Some(ui.ctx().options_mut(|o| std::mem::replace(&mut o.input_options.surrender_focus_on, SurrenderFocusOn::Never)));
        }
        if let Some((id, left)) = self.back.take() {
            // Somebody may have gone on elsewhere meanwhile.
            ui.ctx().memory_mut(|m| {
                if m.focused().is_none() {
                    m.request_focus(id)
                }
            });
            if left > 1 {
                self.back = Some((id, left - 1));
                ui.ctx().request_repaint();
            }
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
    ctx.plugin_or_default::<Beside>().lock().now.push((None, rect));
}

/// The same for what windows may lie over: only where nothing covers `layer`.
pub(super) fn leaves_the_keyboard_where_free(ctx: &Context, layer: LayerId, rect: Rect) {
    ctx.plugin_or_default::<Beside>().lock().now.push((Some(layer), rect));
}

/// The pointer is at work on such a part in this pass.
pub(super) fn at_work(ctx: &Context) -> bool {
    ctx.plugin_or_default::<Beside>().lock().was.is_some()
}

/// A window is closing: `had` had the keyboard when it opened, and gets it back when it is still there.
pub(super) fn gives_back(ctx: &Context, had: Option<Id>) {
    if let Some(id) = had.filter(|id| ctx.read_response(*id).is_some()) {
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.plugin_or_default::<Beside>().lock().back = Some((id, ASK_AGAIN));
        ctx.request_repaint();
    }
}

#[cfg(test)]
#[path = "beside_text_tests.rs"]
mod tests;
