//! Who has the keyboard: the one rule for a text box that takes it by itself when it opens.

use egui::{Id, Rect, Response, Ui};

/// What [`keep_keys`] remembers of a box from one frame to the next.
#[derive(Clone, Copy)]
struct Kept {
    pass: u64,
    /// It opened while something lay over it, and hasn't asked yet.
    opening: bool,
    /// The box is to get the keyboard and doesn't have it yet.
    wants: bool,
}

/// Call it right after drawing a text box that can be typed in as soon as it is there. The box asks
/// for the keyboard once, when it opens. It asks again only after a press inside `own` (its window)
/// and when a window that lay over it closes, and then never while another box has the keyboard.
///
/// Enter ends the typing in a box of one line. A box that should stay after it (nothing to take yet)
/// is drawn with `return_key(None)`.
///
/// `own`: [`Rect::EVERYTHING`] for a box in a modal window, [`Rect::NOTHING`] for a box that a press
/// elsewhere ends. `again`: as if the box had just opened (it stays for the next name, or for one
/// that was refused).
///
/// Not for the header's file name: that one has to take the keyboard back from a page that grabs it.
pub fn keep_keys(ui: &Ui, r: &Response, own: Rect, again: bool) {
    let ctx = ui.ctx();
    let id = Id::unique(("starbase_keep_keys", r.id));
    let pass = ctx.cumulative_pass_nr();
    let was = ctx.data(|d| d.get_temp::<Kept>(id));
    let opened = again || was.is_none_or(|k| k.opening || pass > k.pass + 1);
    let mut wants = opened || was.is_some_and(|k| k.wants);
    // A window over another one counts as covered in its first frame: egui knows the top one from the frame before.
    let covered = super::is_covered(ui);
    if covered {
        wants = true;
        // Nothing says when the window above closes; without a look now and then the first letter after it is lost.
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    } else {
        let pressed =
            ctx.input(|i| (i.pointer.any_pressed() || i.pointer.any_released()) && i.pointer.interact_pos().is_some_and(|p| own.contains(p)));
        let other = ctx.memory(|m| m.focused()).is_some_and(|f| f != r.id);
        if r.has_focus() {
            wants = false;
        } else if opened || ((wants || pressed) && !other) {
            r.request_focus();
            wants = true;
        } else if other {
            wants = false;
        }
        if opened || pressed {
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, Kept { pass, opening: opened && covered, wants }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2, pos2, vec2};

    /// A window with the box that keeps the keyboard and another box, and a window that can lie over it.
    #[derive(Default)]
    struct Page {
        ctx: egui::Context,
        kept: String,
        other: String,
        above: String,
        closed: bool,
        covered: bool,
        page: bool,
        asked: bool,
        again: bool,
        own: Option<Rect>,
        /// The box that keeps the keyboard is drawn before the other one.
        first: bool,
        time: f64,
        spots: [Pos2; 2],
    }

    impl Page {
        fn frame(&mut self, events: Vec<Event>) {
            let ctx = self.ctx.clone();
            self.time += 0.02;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)));
            let input = egui::RawInput { screen_rect, time: Some(self.time), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                super::super::cover_page(ui.ctx(), self.page);
                for kept in [self.first, !self.first] {
                    if !kept {
                        let r = ui.add(egui::TextEdit::singleline(&mut self.other).id(Id::unique("other")));
                        self.spots[1] = r.rect.center();
                    } else if !self.closed {
                        let r = ui.add(egui::TextEdit::singleline(&mut self.kept).id(Id::unique("kept")));
                        self.spots[0] = r.rect.center();
                        keep_keys(ui, &r, self.own.unwrap_or(Rect::EVERYTHING), std::mem::take(&mut self.again));
                    }
                }
                if self.covered {
                    egui::Modal::new(Id::unique("above")).show(ui.ctx(), |ui| {
                        let r = ui.text_edit_singleline(&mut self.above);
                        if !std::mem::replace(&mut self.asked, true) {
                            r.request_focus();
                        }
                    });
                }
            });
            out.textures_delta.clear();
        }

        fn types(&mut self, word: &str) {
            for _ in 0..3 {
                self.frame(Vec::new());
            }
            self.frame(vec![Event::Text(word.into())]);
        }

        fn press(&mut self, at: Pos2) {
            // A second later: sooner it is a double click, which selects the word there, and the next letter replaces it.
            self.time += 1.0;
            self.frame(vec![Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.frame(vec![button(at, pressed)]);
            }
        }
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }
    }

    const EMPTY: Pos2 = pos2(400.0, 500.0);

    #[test]
    fn a_box_asks_when_it_opens_and_leaves_the_keyboard_to_another_box() {
        let mut p = Page::default();
        p.types("a");
        p.press(p.spots[1]);
        p.types("b");
        assert_eq!((p.kept.as_str(), p.other.as_str()), ("a", "b"));
        p.press(p.spots[1]);
        p.types("c");
        assert_eq!((p.kept.as_str(), p.other.as_str()), ("a", "bc"));
        // Opened again, it asks again, also when the other box has the keyboard.
        p.closed = true;
        p.types("d");
        p.closed = false;
        p.types("e");
        assert_eq!((p.kept.as_str(), p.other.as_str()), ("ae", "bcd"));
        p.press(p.spots[1]);
        p.again = true;
        p.types("f");
        assert_eq!((p.kept.as_str(), p.other.as_str()), ("aef", "bcd"));
    }

    #[test]
    fn a_press_in_a_box_gives_it_the_keyboard_at_once_whichever_is_drawn_first() {
        for first in [false, true] {
            // The button goes down and up in two frames, or in one that took long.
            for together in [false, true] {
                let mut p = Page { first, ..Default::default() };
                p.types("a");
                for (to, name) in [(1, "other"), (0, "kept"), (1, "other")] {
                    let at = p.spots[to];
                    p.time += 1.0;
                    p.frame(vec![Event::PointerMoved(at)]);
                    let (down, up) = (button(at, true), button(at, false));
                    for events in if together { vec![vec![down, up]] } else { vec![vec![down], vec![up]] } {
                        p.frame(events);
                        let has = p.ctx.memory(|m| m.focused());
                        assert_eq!(has, Some(Id::unique(name)), "kept first {first}, one frame {together}");
                    }
                    // The very next frame has the letter.
                    p.frame(vec![Event::Text("b".into())]);
                }
                assert_eq!((p.kept.as_str(), p.other.as_str()), ("ab", "bb"), "kept first {first}, one frame {together}");
            }
        }
    }

    /// The new window's box is typed in, whatever has the keyboard under it and whichever is drawn first.
    #[test]
    fn a_box_that_opens_over_another_one_gets_the_keyboard_and_the_other_gets_it_back() {
        for (first, under_keeps) in [(false, false), (false, true), (true, false), (true, true)] {
            let ctx = egui::Context::default();
            let (mut under, mut over) = (String::new(), String::new());
            for i in 0..24 {
                let events = if [5, 12, 13, 22].contains(&i) { vec![Event::Text("x".into())] } else { vec![] };
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    for new in [first, !first] {
                        if new && (8..16).contains(&i) {
                            egui::Modal::new(Id::unique("over")).show(ui.ctx(), |ui| {
                                let r = ui.text_edit_singleline(&mut over);
                                keep_keys(ui, &r, Rect::EVERYTHING, false);
                            });
                        } else if !new {
                            egui::Modal::new(Id::unique("under")).show(ui.ctx(), |ui| {
                                let r = ui.text_edit_singleline(&mut under);
                                if under_keeps {
                                    keep_keys(ui, &r, Rect::EVERYTHING, false);
                                } else if i == 2 {
                                    r.request_focus();
                                }
                            });
                        }
                    }
                });
                out.textures_delta.clear();
            }
            let back = if under_keeps { "xx" } else { "x" };
            assert_eq!((under.as_str(), over.as_str()), (back, "xx"), "new one drawn first {first}, the other keeps the keys {under_keeps}");
        }
    }

    #[test]
    fn a_box_that_goes_away_leaves_the_keyboard_to_the_next_press() {
        let mut p = Page::default();
        p.types("a");
        p.press(p.spots[1]);
        p.types("b");
        p.press(p.spots[0]);
        p.closed = true;
        p.types("c");
        assert_eq!((p.kept.as_str(), p.other.as_str()), ("a", "b"));
        p.press(p.spots[1]);
        p.types("d");
        assert_eq!((p.kept.as_str(), p.other.as_str()), ("a", "bd"));
    }

    #[test]
    fn a_press_in_its_own_window_gives_the_keyboard_back() {
        let mut p = Page::default();
        p.types("a");
        p.press(EMPTY);
        p.types("b");
        assert_eq!(p.kept, "ab");
        // Not a press outside it.
        p.own = Some(Rect::from_min_max(Pos2::ZERO, pos2(800.0, 100.0)));
        p.press(EMPTY);
        p.types("c");
        assert_eq!(p.kept, "ab");
        p.press(pos2(700.0, 90.0));
        p.types("d");
        assert_eq!((p.kept.as_str(), p.other.as_str()), ("abd", ""));
    }

    #[test]
    fn a_window_above_has_the_keyboard_until_it_closes() {
        for page in [false, true] {
            let mut p = Page::default();
            p.types("a");
            (p.covered, p.page) = (!page, page);
            if page {
                // A form in the web page has it: egui has no box to type in.
                p.ctx.memory_mut(|m| m.surrender_focus(Id::unique("kept")));
            }
            p.types("b");
            assert_eq!((p.kept.as_str(), p.above.as_str()), ("a", if page { "" } else { "b" }), "page {page}");
            (p.covered, p.page) = (false, false);
            p.types("c");
            assert_eq!(p.kept, "ac", "page {page}");
        }
    }
}
