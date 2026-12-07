//! The large centred dialog (card 171): a window about 80% of the browser wide (at most
//! [`BIG_DIALOG_MAX_WIDTH`]) and 85% high over a dimmed page, with a header (the caller's title
//! field, a "⋮" menu and a close X), a main area on the left, a [`BIG_DIALOG_SIDE`]-wide column on
//! the right and a bottom row pinned to the bottom edge. Below [`BIG_DIALOG_NARROW`] it fills the
//! window and the right column moves under the main area (one scroll). First used by the Kanban
//! card; any app's "open a record in a big window" uses this one.

use super::{DIALOG_RADIUS, Look, primary_button, scrim, secondary_button, with_pinned_footer};
use crate::current::{size, space};
use egui::{CornerRadius, Frame, Margin, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

/// The widest the big dialog gets.
pub const BIG_DIALOG_MAX_WIDTH: f32 = 1000.0;
/// The right-hand column's width.
pub const BIG_DIALOG_SIDE: f32 = 280.0;
/// Below this window width the dialog fills the window and the right column goes under the main area.
pub const BIG_DIALOG_NARROW: f32 = 700.0;
/// The header row's height (title field, menu, close).
pub const BIG_DIALOG_HEADER: f32 = 64.0;
/// The close X and "⋮" buttons' size.
pub const ROUND_BUTTON: f32 = 36.0;

/// Where the big dialog sits in a `screen`, and whether it is the narrow (full window) form.
pub fn big_dialog_rect(screen: Rect) -> (Rect, bool) {
    if screen.width() < BIG_DIALOG_NARROW {
        return (screen, true);
    }
    let w = (screen.width() * 0.8).min(BIG_DIALOG_MAX_WIDTH).round();
    let h = (screen.height() * 0.85).round();
    (Rect::from_center_size(screen.center(), vec2(w, h)), false)
}

/// What [`big_dialog`] drew and what the user did.
pub struct BigDialogOut {
    /// The whole dialog.
    pub rect: Rect,
    /// The main (left) area and the right column, as laid out this frame.
    pub main: Rect,
    pub side: Rect,
    /// Full window form (narrow browser).
    pub narrow: bool,
    pub close: Response,
    pub more: Response,
    /// Close X, Escape (not while typing in a box: Escape there only leaves the box), or a click
    /// on the dimmed page. The caller decides (ask "Save changes?" or just close).
    pub dismiss: bool,
}

/// A round close X ([`ROUND_BUTTON`] square, a soft circle under the pointer), `what` names it for
/// screen readers and the hover tip ("Close card").
pub fn close_button(ui: &mut Ui, look: &Look, what: &str) -> Response {
    round_button(ui, look, ROUND_BUTTON, what, |p, c, s| {
        let d = 6.0;
        p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], s);
        p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], s);
    })
}

/// A small X for removing one item of a list (a checklist row): [`size::BUTTON_HEIGHT`] square.
pub fn remove_button(ui: &mut Ui, look: &Look, what: &str) -> Response {
    round_button(ui, look, size::BUTTON_HEIGHT.min(32.0), what, |p, c, s| {
        let d = 5.0;
        p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], s);
        p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], s);
    })
}

/// Size of [`search_clear`]'s round X: the height of the text row inside a 48 px search bar.
pub const SEARCH_CLEAR: f32 = 24.0;

/// The clear X at the end of a search box (card 181 mockup F5), only while there is text: a
/// click empties `value`, the same as deleting every letter. Every app's search bar uses it.
pub fn search_clear(ui: &mut Ui, look: &Look, value: &mut String) -> Option<Response> {
    if value.is_empty() {
        return None;
    }
    let r = round_button(ui, look, SEARCH_CLEAR, "Clear search", |p, c, s| {
        let d = 5.0;
        p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], s);
        p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], s);
    });
    if r.clicked() {
        value.clear();
    }
    Some(r)
}

/// The "⋮" (more) button: three dots, opens the caller's menu.
pub fn more_button(ui: &mut Ui, look: &Look, what: &str) -> Response {
    round_button(ui, look, ROUND_BUTTON, what, |p, c, s| {
        for dy in [-6.0, 0.0, 6.0] {
            p.circle_filled(c + vec2(0.0, dy), 2.0, s.color);
        }
    })
}

fn round_button(ui: &mut Ui, look: &Look, d: f32, what: &str, draw: impl FnOnce(&egui::Painter, egui::Pos2, Stroke)) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(d, d), Sense::click());
    let what_owned = what.to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &what_owned));
    if resp.hovered() || resp.has_focus() {
        ui.painter().circle_filled(r.center(), d / 2.0, look.hover);
    }
    draw(ui.painter(), r.center(), Stroke::new(1.5, look.text));
    resp.on_hover_text(what).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A bottom row with an optional secondary button at the LEFT ("Archive card") and the main
/// button at the RIGHT ("Save"), [`space::M`] above and below. Returns (left, right).
pub fn split_footer(ui: &mut Ui, look: &Look, left: Option<&str>, right: &str, right_enabled: bool) -> (Option<Response>, Response) {
    ui.add_space(space::M);
    let mut l = None;
    let mut r = None;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        if let Some(label) = left {
            l = Some(ui.add(secondary_button(look, label)));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            r = Some(ui.add_enabled(right_enabled, primary_button(look, right)));
        });
    });
    ui.add_space(space::M);
    (l, r.expect("drawn"))
}

/// A bottom row for someone who cannot change what the dialog shows: a plain sentence saying why at
/// the LEFT (dim, cut short with "…" when the row is narrow) and one main button ("Close") at the
/// RIGHT, spaced like [`split_footer`]. Returns the button.
pub fn sentence_footer(ui: &mut Ui, look: &Look, sentence: &str, button: &str) -> Response {
    ui.add_space(space::M);
    let mut r = None;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        r = Some(ui.add(primary_button(look, button)));
        ui.add_space(space::M);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(egui::RichText::new(sentence).color(look.dim)).truncate());
        });
    });
    ui.add_space(space::M);
    r.expect("drawn")
}

/// The big dialog. `state` is handed to each part in turn so they can share what they edit:
/// `title` (the header field, given the width left of the menu and close), `menu` (the "⋮"
/// popup's rows), `main` (left; in the wide form it gets the full body height to fill), `side`
/// (the right column) and `footer` (pinned to the bottom). `what` names the close button ("card").
#[allow(clippy::too_many_arguments)]
pub fn big_dialog<S>(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    what: &str,
    state: &mut S,
    title: impl FnOnce(&mut Ui, &mut S),
    menu: impl FnOnce(&mut Ui, &mut S),
    main: impl FnOnce(&mut Ui, &mut S),
    side: impl FnOnce(&mut Ui, &mut S),
    footer: impl FnOnce(&mut Ui, &mut S),
) -> BigDialogOut {
    // Escape in a text box only leaves the box (the shared check, card 167; was card 171, PR #412).
    let typing = crate::typing::is_typing(ctx);
    let (rect, narrow) = big_dialog_rect(ctx.content_rect());
    let radius = if narrow { 0 } else { DIALOG_RADIUS };
    let frame = Frame::new().fill(look.dialog).inner_margin(Margin::ZERO).corner_radius(CornerRadius::same(radius)).shadow(egui::epaint::Shadow {
        offset: [0, 4],
        blur: 24,
        spread: 0,
        color: egui::Color32::from_black_alpha(60),
    });
    let mut parts = (Rect::NOTHING, Rect::NOTHING);
    let shown = egui::Modal::new(egui::Id::unique(("starbase_big_dialog", id))).frame(frame).backdrop_color(scrim()).show(ctx, |ui| {
        ui.set_min_size(rect.size());
        ui.set_max_size(rect.size());
        let rect = ui.max_rect();
        let line = Stroke::new(1.0, look.edge);
        // Header: title field | ⋮ | X.
        let head = Rect::from_min_size(rect.min, vec2(rect.width(), BIG_DIALOG_HEADER));
        let mut h = ui.new_child(
            egui::UiBuilder::new().max_rect(head.shrink2(vec2(space::L, space::S))).layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        h.spacing_mut().item_spacing.x = space::S;
        let close = close_button(&mut h, look, &format!("Close {what}"));
        let more = more_button(&mut h, look, "More");
        h.add_space(space::S);
        h.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| title(ui, state));
        egui::Popup::menu(&more).show(|ui| menu(ui, state));
        ui.painter().hline(rect.x_range(), head.bottom(), line);
        // Body + pinned bottom row.
        let below = Rect::from_min_max(pos2(rect.left(), head.bottom() + 1.0), rect.max);
        let mut b = ui.new_child(egui::UiBuilder::new().max_rect(below).layout(egui::Layout::top_down(egui::Align::Min)));
        with_pinned_footer(
            &mut b,
            state,
            |ui, s| {
                let area = ui.max_rect();
                let inner = Rect::from_min_max(area.min + vec2(space::XL, space::L), area.max - vec2(space::XL, space::L));
                if narrow {
                    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(area.left(), inner.top()), area.max)));
                    egui::ScrollArea::vertical().id_salt("big_dialog_scroll").auto_shrink([false, false]).show(&mut c, |ui| {
                        ui.set_width(inner.width());
                        ui.horizontal(|ui| {
                            ui.add_space(space::XL);
                            ui.vertical(|ui| {
                                ui.set_width(inner.width());
                                let h = (inner.height() * 0.75).max(200.0);
                                let (m, _) = ui.allocate_exact_size(vec2(inner.width(), h), Sense::hover());
                                let mut mu = ui.new_child(egui::UiBuilder::new().max_rect(m).layout(egui::Layout::top_down(egui::Align::Min)));
                                main(&mut mu, s);
                                ui.add_space(space::L);
                                let top = ui.cursor().min;
                                side(ui, s);
                                parts = (m, Rect::from_min_max(top, pos2(top.x + inner.width(), ui.min_rect().bottom())));
                            });
                        });
                    });
                } else {
                    let m = Rect::from_min_max(inner.min, pos2(inner.right() - BIG_DIALOG_SIDE - space::XL, inner.bottom()));
                    let sd = Rect::from_min_max(pos2(inner.right() - BIG_DIALOG_SIDE, inner.top()), inner.max);
                    let x = (m.right() + sd.left()) / 2.0;
                    ui.painter().vline(x, egui::Rangef::new(inner.top(), inner.bottom()), line);
                    let mut mu = ui.new_child(egui::UiBuilder::new().max_rect(m).layout(egui::Layout::top_down(egui::Align::Min)));
                    main(&mut mu, s);
                    let mut su = ui.new_child(egui::UiBuilder::new().max_rect(sd).layout(egui::Layout::top_down(egui::Align::Min)));
                    egui::ScrollArea::vertical().id_salt("big_dialog_side").auto_shrink([false, false]).show(&mut su, |ui| side(ui, s));
                    parts = (m, sd);
                }
            },
            |ui, s| {
                let r = ui.max_rect();
                ui.painter().hline(r.x_range(), r.top(), line);
                let mut f =
                    ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(space::XL, 0.0))).layout(egui::Layout::top_down(egui::Align::Min)));
                footer(&mut f, s);
                ui.allocate_rect(Rect::from_min_size(r.min, vec2(r.width(), f.min_rect().height())), Sense::hover());
            },
        );
        (close, more)
    });
    let (close, more) = shown.inner;
    let escape = !typing && !shown.any_popup_open && shown.is_top_modal && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let dismiss = close.clicked() || shown.backdrop_response.clicked() || escape;
    BigDialogOut { rect: shown.response.rect, main: parts.0, side: parts.1, narrow, close, more, dismiss }
}

/// A question with a choice of answers ("Save changes?": Discard, Save): a title, one line, then
/// the `labels` at the bottom right, the last one the main button. Returns (the picked label's
/// index, whether it was dismissed with Escape or a click outside, every button's rect for test hooks).
pub fn choice_dialog(ctx: &egui::Context, look: &Look, id: &str, title: &str, line: &str, labels: &[&str]) -> (Option<usize>, bool, Vec<Rect>) {
    let frame = Frame::new()
        .fill(look.dialog)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(60) });
    let shown = egui::Modal::new(egui::Id::unique(("starbase_question", id))).frame(frame).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.label(egui::RichText::new(title).size(crate::current::text::TITLE).color(look.text));
        ui.add_space(space::M);
        ui.label(egui::RichText::new(line).size(crate::current::text::BODY).color(look.dim));
        super::dialog_footer(ui, look, labels, true)
    });
    let picked = shown.inner.iter().position(Response::clicked);
    let rects = shown.inner.iter().map(|r| r.rect).collect();
    let dismissed = picked.is_none() && shown.should_close();
    (picked, dismissed, rects)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Card 181 F5: the clear X shows only with text, and a click empties the box.
    #[test]
    fn search_clear_empties_the_box() {
        use egui_kittest::{Harness, kittest::Queryable};
        let mut h = Harness::builder().with_size(vec2(200.0, 60.0)).build_ui_state(
            |ui, text: &mut String| {
                let _ = search_clear(ui, &Look::LIGHT, text);
            },
            "aldrin".to_string(),
        );
        h.run();
        h.get_by_label("Clear search").click();
        h.run();
        assert_eq!(h.state(), "");
        assert!(h.query_by_label("Clear search").is_none(), "no X without text");
    }

    #[test]
    fn big_dialog_sizes() {
        let (r, n) = big_dialog_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0)));
        assert!(!n);
        assert_eq!((r.left(), r.top(), r.width(), r.height()), (140.0, 60.0, 1000.0, 680.0));
        let (r, n) = big_dialog_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0)));
        assert!(!n && r.width() == 720.0);
        let s = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 480.0));
        assert_eq!(big_dialog_rect(s), (s, true), "narrow: the whole window");
    }
}

/// The save state shown left of the buttons in a [`save_footer`] (card 94). Only `Problem` uses
/// colour; every other state is muted so a normal save never asks for attention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveNote {
    Saved,
    Saving,
    Offline,
    Problem,
    /// The main button was pressed while the changes could not be saved yet.
    NotSavedYet,
    /// A question above must be answered before anything is saved.
    ChooseAbove,
}

impl SaveNote {
    pub fn words(self) -> &'static str {
        match self {
            SaveNote::Saved => "All changes saved",
            SaveNote::Saving => "Saving…",
            SaveNote::Offline => "Not saved yet: you're offline. Keeps trying.",
            SaveNote::Problem => "Couldn't save yet. Your text is kept here.",
            SaveNote::NotSavedYet => "Not saved yet.",
            SaveNote::ChooseAbove => "Not saved: choose above",
        }
    }
}

/// Draws the small icon of a [`SaveNote`] (14 px, drawn, no font glyph).
fn save_note_icon(ui: &mut Ui, note: SaveNote, colour: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = 6.5;
    let stroke = Stroke::new(1.3, colour);
    match note {
        SaveNote::Saving => {
            let t = ui.input(|i| i.time) as f32 * 4.0;
            let points: Vec<_> = (0..=16).map(|k| t + k as f32 * 0.3).map(|a| c + vec2(a.cos(), a.sin()) * r).collect();
            p.add(egui::Shape::line(points, stroke));
            ui.ctx().request_repaint();
        }
        _ => {
            p.circle_stroke(c, r, stroke);
            match note {
                SaveNote::Saved => {
                    p.line(vec![c + vec2(-3.0, 0.0), c + vec2(-0.8, 2.4), c + vec2(3.2, -2.4)], stroke);
                }
                SaveNote::Problem => {
                    p.line_segment([c + vec2(0.0, -3.5), c + vec2(0.0, 1.0)], stroke);
                    p.circle_filled(c + vec2(0.0, 3.2), 0.9, colour);
                }
                _ => {
                    p.line_segment([c + vec2(-3.2, 0.0), c + vec2(3.2, 0.0)], stroke);
                }
            }
        }
    }
}

/// What [`save_footer`] drew.
pub struct SaveFooterOut {
    pub left: Option<Response>,
    /// The save note (icon + words), for test targets.
    pub note: Option<Rect>,
    /// The right-hand buttons in the order given.
    pub buttons: Vec<Response>,
}

/// A bottom row for a window that saves itself (card 94): an optional secondary button at the
/// LEFT ("Archive card"), then at the RIGHT the save `note` and the `buttons` (label, primary),
/// left to right. Same spacing as [`split_footer`]; buttons are never disabled.
pub fn save_footer(ui: &mut Ui, look: &Look, left: Option<&str>, note: Option<SaveNote>, buttons: &[(&str, bool)]) -> SaveFooterOut {
    ui.add_space(space::M);
    let mut out = SaveFooterOut { left: None, note: None, buttons: Vec::new() };
    ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        if let Some(label) = left {
            out.left = Some(ui.add(secondary_button(look, label)));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut drawn: Vec<Response> = buttons
                .iter()
                .rev()
                .map(|(label, primary)| if *primary { ui.add(primary_button(look, label)) } else { ui.add(secondary_button(look, label)) })
                .collect();
            drawn.reverse();
            out.buttons = drawn;
            if let Some(note) = note {
                let colour = if note == SaveNote::Problem { look.danger } else { look.dim };
                let row = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    // Right to left: the words first, then the icon to their left.
                    ui.label(egui::RichText::new(note.words()).size(14.0).color(colour));
                    save_note_icon(ui, note, colour);
                });
                out.note = Some(row.response.rect);
            }
        });
    });
    ui.add_space(space::M);
    out
}
