//! The common window (cards 260, 645): a title with a close X, a dim line, any body, and buttons.
//!
//! [`pick_dialog`] is the plain one: the body draws its own buttons and the caller reads the keys.
//! [`PickForm`] is the whole form: it draws the buttons, keeps them in view, reads Enter and Escape and
//! hands the keyboard back. New windows use that one.
//!
//! The choice row and card in this file are for "pick one value per field" in any app.

use super::*;
use egui::{Context, Event, Id, Key, Modifiers, PointerButton};

/// What [`pick_dialog`] drew and whether it should close (X, Escape, a click on the dim page).
pub struct PickDialogOut<R> {
    pub inner: R,
    pub rect: Rect,
    pub dismiss: bool,
}

/// What stands above the body, and the card itself.
struct Card<'a> {
    id: Id,
    width: f32,
    title: &'a str,
    line: &'a str,
    cross: bool,
    fill: Color32,
}

/// The card with its title row over the dimmed page: egui's answer, and the cross.
fn card<R>(ctx: &Context, look: &Look, c: &Card<'_>, body: impl FnOnce(&mut Ui) -> R) -> (egui::ModalResponse<R>, Option<Response>) {
    let frame = Frame::new()
        .fill(c.fill)
        .inner_margin(Margin::same(space::XL as i8))
        .corner_radius(CornerRadius::same(DIALOG_RADIUS))
        .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: Color32::from_black_alpha(60) });
    let w = c.width.min(ctx.content_rect().width() - 2.0 * space::XL);
    let mut cross = None;
    let shown = egui::Modal::new(c.id).frame(frame).backdrop_color(scrim()).show(ctx, |ui| {
        ui.set_width(w);
        ui.horizontal(|ui| {
            let room = if c.cross { w - ROUND_BUTTON - space::S } else { w };
            title_line(ui, look, c.title, room);
            if c.cross {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cross = Some(close_button(ui, look, "dialog"));
                });
            }
        });
        if !c.line.is_empty() {
            super::dim_sentence(ui, look, c.line);
        }
        ui.add_space(space::M);
        body(ui)
    });
    (shown, cross)
}

/// The title on one line, cut with "…" at `room`; the whole of it on hover then.
fn title_line(ui: &mut Ui, look: &Look, title: &str, room: f32) {
    let words = || RichText::new(title).size(text::TITLE).color(look.text);
    let whole = egui::WidgetText::from(words()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    if whole.size().x <= room {
        ui.label(words());
        return;
    }
    let cut = egui::WidgetText::from(words()).into_galley(ui, Some(egui::TextWrapMode::Truncate), room, egui::TextStyle::Body);
    ui.label(cut).on_hover_text(title);
}

/// The dialog, `width` wide: title + close X on the top row, `line` under it (dim), then `body`.
pub fn pick_dialog<R>(
    ctx: &egui::Context,
    look: &Look,
    id: &str,
    width: f32,
    title: &str,
    line: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> PickDialogOut<R> {
    let (shown, cross) = card(ctx, look, &Card { id: window_id(id), width, title, line, cross: true, fill: look.dialog }, body);
    let closed = cross.is_some_and(|r| r.clicked());
    PickDialogOut { rect: shown.response.rect, dismiss: closed || shown.should_close(), inner: shown.inner }
}

fn window_id(id: &str) -> Id {
    Id::unique(("starbase_pick_dialog", id))
}

/// How a [`PickForm`] behaves.
///
/// `enter`: Enter presses the main button. Off unless the window asks for it, and only for what the person
/// came for and can see: Insert, Save, Create, Find next. **Never** to delete, leave, overwrite, replace all,
/// share, "Edit anyway", or open an outside address.
pub struct FormOptions<'a> {
    pub id: &'a str,
    pub width: f32,
    pub title: &'a str,
    /// A dim sentence under the title; empty = none.
    pub line: &'a str,
    pub cross: bool,
    pub outside_closes: bool,
    pub enter: bool,
    /// The card's own colour (a note's); none = the look's dialog colour.
    pub fill: Option<Color32>,
}

/// The buttons, each with whether it can be pressed. `others` stand left of the main one, `left` at the far
/// left as quiet text.
#[derive(Default)]
pub struct FormButtons<'a> {
    pub main: Option<(&'a str, bool)>,
    pub others: Vec<(&'a str, bool)>,
    /// Text at the left end, or why it is grey (said when the pointer is on it, unless empty).
    pub left: Option<(&'a str, Result<(), &'a str>)>,
}

/// What the person did to end the window. The caller decides what comes of it, also to stay open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormEnd {
    Main,
    /// Which of [`FormButtons::others`].
    Other(usize),
    Left,
    Cross,
    Esc,
    Outside,
}

pub struct FormOut<R> {
    pub inner: R,
    pub rect: Rect,
    /// At most one a frame: the first of what came.
    pub end: Option<FormEnd>,
    /// Where the cross and the buttons are.
    pub places: Vec<(FormEnd, Rect)>,
}

/// Frames in which the keyboard is offered to what had it before: egui drops a wish made while the window
/// still lies over the widget.
const GIVE_BACK_FRAMES: u8 = 3;
/// egui draws a new window unseen to measure it, and takes the keyboard from its boxes then.
const OPENING_FRAMES: u8 = 2;

/// The common window with its buttons, kept by the caller. Call [`Self::show`] every frame while it is open,
/// [`Self::close`] in the frame it closes and [`Self::settle`] every frame while it is shut. While it is open
/// no key reaches anything drawn after it, so draw it before the page.
///
/// What is typed after the key or click that ended the window belongs to what comes next: it waits, and goes
/// to the page when the window closes, else to the window in the next frame. Clicks after typing wait too
/// ([`super::in_order`]), so that each letter goes into the box that was clicked before it.
#[derive(Default)]
pub struct PickForm {
    drawn: u8,
    /// Typed after a key or click that may end the window.
    later: Vec<Event>,
    /// What had the keyboard when the window opened, and in the window's last frame.
    before: Option<Id>,
    focus: Option<Id>,
    give_back: Option<(Id, u8)>,
}

fn is_enter(e: &Event) -> bool {
    matches!(e, Event::Key { key: Key::Enter, pressed: true, modifiers: Modifiers::NONE, .. })
}

fn is_esc(e: &Event) -> bool {
    matches!(e, Event::Key { key: Key::Escape, pressed: true, modifiers: Modifiers::NONE, .. })
}

/// Takes the typing after `at` out of `events`; the pointer isn't cut off by a key.
pub fn split_typing(events: &mut Vec<Event>, at: usize) -> Vec<Event> {
    let (typed, mut kept): (Vec<Event>, Vec<Event>) = events.split_off(at.min(events.len())).into_iter().partition(is_typing);
    events.append(&mut kept);
    typed
}

impl PickForm {
    /// Nobody has seen the window yet: the body asks for the keyboard where typing should go, in each of these
    /// frames. What is typed meanwhile waits for it.
    pub fn is_opening(&self) -> bool {
        self.drawn < OPENING_FRAMES
    }

    /// Hands over what was typed before the window could be drawn.
    pub fn typed_before(&mut self, events: Vec<Event>) {
        self.later.extend(events);
    }

    /// The keys of this frame that are the window's: where the first Enter or Escape and the first click stand.
    fn take_keys(&mut self, ctx: &Context, enter: bool) -> (Option<usize>, Option<usize>) {
        let opening = self.is_opening();
        // A held Enter types lines, and does nothing else.
        let in_text = ctx.text_edit_focused();
        let waited = std::mem::take(&mut self.later);
        ctx.input_mut(|i| {
            i.events.splice(0..0, waited);
            i.events.retain(|e| !(is_enter(e) && (opening || (!in_text && matches!(e, Event::Key { repeat: true, .. })))));
            if opening {
                self.later = split_typing(&mut i.events, 0);
                return (None, None);
            }
            let click = |e: &Event| matches!(e, Event::PointerButton { button: PointerButton::Primary, pressed: false, .. });
            let first = i.events.iter().position(|e| is_esc(e) || (enter && is_enter(e)) || click(e));
            if let Some(at) = first {
                self.later = split_typing(&mut i.events, at + 1);
            }
            (i.events.iter().position(|e| is_esc(e) || is_enter(e)), i.events.iter().position(click))
        })
    }

    /// The keyboard back in the window, where it was last, if nothing has it.
    fn refocus(&self, ctx: &Context) {
        if ctx.memory(|m| m.focused()).is_none()
            && !egui::Popup::is_any_open(ctx)
            && let Some(last) = self.focus.filter(|id| ctx.read_response(*id).is_some())
        {
            ctx.memory_mut(|m| m.request_focus(last));
        }
    }

    /// Draws the window. `buttons` is asked after `body`, so it knows what was typed in this frame.
    pub fn show<'b, S, R>(
        &mut self,
        ctx: &Context,
        look: &Look,
        o: &FormOptions<'_>,
        state: &mut S,
        body: impl FnOnce(&mut Ui, &mut S) -> R,
        buttons: impl FnOnce(&S) -> FormButtons<'b>,
    ) -> FormOut<R> {
        let id = window_id(o.id);
        let opening = self.is_opening();
        if self.drawn == 0 {
            // Opened again before the keyboard was back: then it goes where it was going.
            self.before = self.give_back.take().map(|(id, _)| id).or_else(|| ctx.memory(|m| m.focused()));
            ctx.memory_mut(|m| self.before.iter().for_each(|id| m.surrender_focus(*id)));
        }
        // Another window above this one has the keys.
        let on_top = opening || ctx.memory(|m| m.top_modal_layer()).is_none_or(|l| l.id == id);
        // Before the body: a list that this frame's key closes is still open here.
        let list_open = egui::Popup::is_any_open(ctx);
        // egui took the keyboard away for an Escape already; what was typed before it still belongs in the box.
        if on_top && !opening {
            self.refocus(ctx);
        }
        let (key, click) = if on_top { self.take_keys(ctx, o.enter) } else { (None, None) };
        let esc = key.is_some_and(|at| ctx.input(|i| i.events.get(at).is_some_and(is_esc)));
        // A held key's repeats are no presses.
        let pressed = o.enter && !esc && key.is_some_and(|at| ctx.input(|i| matches!(i.events.get(at), Some(Event::Key { repeat: false, .. }))));

        let head = Card { id, width: o.width, title: o.title, line: o.line, cross: o.cross, fill: o.fill.unwrap_or(look.dialog) };
        let (shown, cross) = card(ctx, look, &head, |ui| {
            let above = ui.min_rect().height();
            let room = ui.ctx().content_rect().height() - 4.0 * space::XL - above - (space::XL - space::S) - size::BUTTON_HEIGHT;
            let inner = dialog_scroll(ui, window_scroll(o.id, room.max(LEAST_BODY)), |ui| body(ui, state)).inner;
            let (main_on, drawn) = form_buttons(ui, look, &buttons(state));
            (inner, main_on, drawn)
        });
        let (inner, main_on, drawn) = shown.inner;
        let mut places: Vec<(FormEnd, Response)> = cross.map(|r| (FormEnd::Cross, r)).into_iter().chain(drawn).collect();

        let focused = ctx.memory(|m| m.focused());
        let by_key = if list_open || !shown.is_top_modal {
            None
        } else if esc {
            Some(FormEnd::Esc)
        } else {
            // A one-line box lets go of the keyboard at Enter. A button, a row or a box of several lines that
            // still has it answers Enter itself.
            (pressed && main_on && focused.is_none()).then_some(FormEnd::Main)
        };
        let outside = o.outside_closes && !opening && !list_open && shown.backdrop_response.clicked();
        let by_click = places.iter().find(|(_, r)| r.clicked()).map(|(end, _)| *end).or(outside.then_some(FormEnd::Outside));
        // The first of the two, when both came in one frame.
        let end = match (by_key, by_click) {
            (Some(k), Some(c)) => Some(if key < click { k } else { c }),
            (k, c) => k.or(c),
        };

        if on_top {
            ctx.input_mut(|i| i.events.retain(|e| !is_typing(e)));
        }
        // Escape, Enter and a click beside a box take the keyboard out of it; while the window is open it stays.
        self.refocus(ctx);
        self.focus = ctx.memory(|m| m.focused()).or(self.focus);
        self.drawn = self.drawn.saturating_add(1);
        if opening || !self.later.is_empty() {
            ctx.request_repaint();
        }
        super::in_order::keep(ctx, !self.later.is_empty());
        let places = places.drain(..).map(|(end, r)| (end, r.rect)).collect();
        FormOut { inner, rect: shown.response.rect, end, places }
    }

    /// In the frame in which the window closes: what was typed after that goes to the page, and the keyboard
    /// back to where it was.
    pub fn close(&mut self, ctx: &Context) {
        let mut after = std::mem::take(&mut self.later);
        after.append(&mut super::in_order::end(ctx));
        ctx.input_mut(|i| i.events.extend(after));
        // A widget that is gone (a menu's row) can't take it.
        match self.before.take().filter(|id| ctx.read_response(*id).is_some()) {
            Some(id) => self.give_back = Some((id, GIVE_BACK_FRAMES)),
            None => ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            }),
        }
        (self.drawn, self.focus) = (0, None);
        self.settle(ctx);
        ctx.request_repaint();
    }

    /// While the window is shut: the keyboard is offered again until it has arrived.
    pub fn settle(&mut self, ctx: &Context) {
        if let Some((id, left)) = self.give_back.take() {
            ctx.memory_mut(|m| m.request_focus(id));
            if left > 0 {
                self.give_back = Some((id, left - 1));
                ctx.request_repaint();
            }
        }
    }
}

/// The least height a body keeps in a very low window.
const LEAST_BODY: f32 = 80.0;

/// Draws the buttons: whether the main one can be pressed, and all of them.
fn form_buttons(ui: &mut Ui, look: &Look, b: &FormButtons<'_>) -> (bool, Vec<(FormEnd, Response)>) {
    let all: Vec<(&str, bool)> = b.others.iter().chain(&b.main).copied().collect();
    let labels: Vec<&str> = all.iter().map(|(l, _)| *l).collect();
    let main = if b.main.is_some() { all.len() - 1 } else { usize::MAX };
    if all.is_empty() && b.left.is_none() {
        return (false, Vec::new());
    }
    let pick = |i: usize, l: &str| (if i == main { primary_button(look, l) } else { secondary_button(look, l) }, all.get(i).is_some_and(|x| x.1));
    let (left, drawn) = super::footer_left(ui, &labels, pick, |ui| {
        b.left.map(|(l, on)| {
            let r = ui.add_enabled(on.is_ok(), text_button(look, l));
            match on.err().filter(|why| !why.is_empty()) {
                Some(why) => r.on_disabled_hover_text(why),
                None => r,
            }
        })
    });
    let ends = drawn.into_iter().enumerate().map(|(i, r)| (if i == main { FormEnd::Main } else { FormEnd::Other(i) }, r));
    (b.main.is_some_and(|(_, on)| on), ends.chain(left.map(|r| (FormEnd::Left, r))).collect())
}

/// One choice: a radio, `main` (strong when chosen), a dim `note` after it and a dim `right` label
/// at the right edge, in a full-width rounded box (filled `look.selected` when `on`).
pub fn choice_row(ui: &mut Ui, look: &Look, on: bool, main: &str, note: &str, right: &str) -> Response {
    let h = 40.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let p = ui.painter_at(rect.expand(1.0));
    let r = CornerRadius::same(8);
    if on {
        p.rect_filled(rect, r, look.selected);
    } else {
        let fill = if resp.hovered() { look.hover } else { Color32::TRANSPARENT };
        p.rect(rect, r, fill, Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
    }
    let c = egui::pos2(rect.left() + 20.0, rect.center().y);
    p.circle_stroke(c, 8.0, Stroke::new(1.5, if on { look.accent } else { look.dim }));
    if on {
        p.circle_filled(c, 4.5, look.accent);
    }
    let font = egui::FontId::proportional(text::BODY);
    let g = p.layout_no_wrap(main.to_string(), font.clone(), look.text);
    let x = rect.left() + 44.0;
    let main_w = g.size().x;
    p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, look.text);
    let small = egui::FontId::proportional(text::NOTE);
    if !note.is_empty() {
        p.text(egui::pos2(x + main_w + space::L, rect.center().y), egui::Align2::LEFT_CENTER, note, small.clone(), look.dim);
    }
    if !right.is_empty() {
        p.text(egui::pos2(rect.right() - space::L, rect.center().y), egui::Align2::RIGHT_CENTER, right, small, look.dim);
    }
    resp
}

/// One of a few choices side by side, `width` wide: a radio, `main` in bold, a dim `note` under it and
/// example tags. The chosen one has the accent frame.
pub fn choice_card(ui: &mut Ui, look: &Look, width: f32, on: bool, main: &str, note: &str, tags: &[&str]) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 102.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, main));
    let p = ui.painter_at(rect);
    let fill = if resp.hovered() && !on { look.hover } else { Color32::TRANSPARENT };
    let frame = if on { Stroke::new(2.0, look.accent) } else { Stroke::new(1.0, look.edge) };
    p.rect(rect, CornerRadius::same(8), fill, frame, egui::StrokeKind::Inside);
    let c = rect.min + vec2(23.0, 22.0);
    p.circle_stroke(c, 9.0, Stroke::new(2.0, if on { look.accent } else { look.dim }));
    if on {
        p.circle_filled(c, 5.0, look.accent);
    }
    let x = rect.left() + 43.0;
    p.text(egui::pos2(x, c.y), egui::Align2::LEFT_CENTER, main, crate::header::bold(ui.ctx(), text::BODY), look.text);
    p.text(egui::pos2(x, rect.top() + 47.0), egui::Align2::LEFT_CENTER, note, egui::FontId::proportional(text::NOTE), look.dim);
    let mut at = egui::pos2(x, rect.top() + 77.0);
    for name in tags {
        let tag = Tag { name: (*name).into(), ..Tag::default() };
        super::chip::paint_tag(ui, look, at, &tag, rect.right() - space::S - at.x);
        at.x += tag_width(ui, look, &tag, false) + space::S;
    }
    resp
}

/// A plain line for a detail that has one value only (nothing to choose): the value, a quieter
/// note after it, and where it came from at the right. `colour` (green for an added value, with
/// the "+" the caller put in front) replaces the text colour.
pub fn detail_line(ui: &mut Ui, look: &Look, main: &str, note: &str, right: &str, colour: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let p = ui.painter_at(rect);
    let colour = colour.unwrap_or(look.text);
    let g = p.layout_no_wrap(main.to_string(), egui::FontId::proportional(text::BODY), colour);
    let x = rect.left() + 24.0;
    let w = g.size().x;
    p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, colour);
    let small = egui::FontId::proportional(text::NOTE);
    if !note.is_empty() {
        p.text(egui::pos2(x + w + space::L, rect.center().y), egui::Align2::LEFT_CENTER, note, small.clone(), look.dim);
    }
    if !right.is_empty() {
        p.text(egui::pos2(rect.right() - space::L, rect.center().y), egui::Align2::RIGHT_CENTER, right, small, look.dim);
    }
    resp
}

#[cfg(test)]
#[path = "pick_dialog_tests.rs"]
mod tests;
