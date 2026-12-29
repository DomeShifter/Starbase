//! The one message bar ("Moved to the bin   Undo") every app uses for something that already
//! happened. Bottom-centre, house snackbar colours (light and dark), an optional action button (Undo,
//! Open album…), a close ×, and an auto-hide timer (4 s, 8 s with an action, kept while hovered).
//! The text wraps on a narrow window so the button always stays on screen.
//!
//! Two ways to use it:
//! - an app-wide message: [`say`] from anywhere, [`show`] once a frame, [`take_action`] by whoever
//!   said it (`owner`) to learn its button was clicked;
//! - a screen that keeps its own state (Drive's undo note, Photos' note…): hold a [`Message`] and
//!   call [`message_bar`] once a frame.
//!
//! The design-blocks check (`raw-toast`) fails new hand-made toasts in app code.

use super::Look;
use crate::current::{radius, space, text};
use crate::deep_space;
use egui::{Align2, Color32, CornerRadius, Frame, Rect, RichText, Ui, vec2};

/// The widest the bar gets.
pub const MESSAGE_BAR_MAX_WIDTH: f32 = 480.0;
/// The bar's gap from the window's bottom edge (and the least gap at its sides).
pub const MESSAGE_BAR_MARGIN: f32 = space::XL;
const ROW: f32 = 48.0;

/// A message on the bar: its words, its button (if any) and when it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub text: String,
    pub action: Option<String>,
    /// A second button after `action` ("Open   Dismiss", card 303): drawn without the ×, and the
    /// click comes through [`take_second`].
    pub second: Option<String>,
    /// Who said it (for [`take_action`]); free text such as "drive".
    pub owner: String,
    /// `ctx.input(|i| i.time)` when it hides.
    pub until: f64,
}

impl Message {
    /// A message said at `now` (seconds): shows 4 s, 8 s with an action.
    pub fn new(now: f64, owner: &str, text: &str, action: Option<&str>) -> Message {
        let ms = if action.is_some() { deep_space::motion::SNACKBAR_ACTION } else { deep_space::motion::SNACKBAR };
        Message {
            text: text.to_string(),
            action: action.map(str::to_string),
            second: None,
            owner: owner.to_string(),
            until: now + f64::from(ms) / 1000.0,
        }
    }

    pub fn expired(&self, now: f64) -> bool {
        now >= self.until
    }
}

/// What [`message_bar`] drew this frame (rects for test targets).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MessageBarOut {
    /// The whole bar (`message-bar`).
    pub bar: Option<Rect>,
    /// The words (for checks that the actions sit on the same line).
    pub words: Option<Rect>,
    /// The action button (`message-bar:action`).
    pub action: Option<Rect>,
    /// The close × (`message-bar:close`).
    pub close: Option<Rect>,
    pub action_clicked: bool,
    /// The action button reads "Undo" (the test hook also names it `message:undo`, card 181).
    pub undo: bool,
    pub closed: bool,
    /// A [`choice_bar`]'s second button (`message-bar:second`).
    pub second: Option<Rect>,
    pub second_clicked: bool,
}

/// How wide the bar is in a window `screen_width` wide.
pub fn message_bar_width(screen_width: f32) -> f32 {
    (screen_width - 2.0 * MESSAGE_BAR_MARGIN).clamp(0.0, MESSAGE_BAR_MAX_WIDTH)
}

fn colours(look: &Look) -> (Color32, Color32, Color32) {
    let p = if *look == Look::DARK { &deep_space::DARK } else { &deep_space::LIGHT };
    (super::rgb(p.toast_bg), super::rgb(p.toast_text), super::rgb(p.toast_action))
}

/// Draws `msg` (if it hasn't run out; `None` once it has, and the caller drops it). Hovering keeps
/// it up. The caller acts on `action_clicked` / `closed` and drops its message then.
pub fn message_bar(ctx: &egui::Context, look: &Look, msg: &mut Option<Message>) -> MessageBarOut {
    let out = message_bar_at(ctx, look, msg, None);
    if out.bar.is_some() {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(own_id(), pass));
    }
    out
}

fn own_id() -> egui::Id {
    egui::Id::unique("starbase_message_bar_own")
}

/// Whether a page draws a message of its own ([`message_bar`]) in this frame or the last one. The app-wide message
/// ([`say`]) has the same place: one that can wait, waits.
pub fn own_showing(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(own_id())).is_some_and(|p| p + 1 >= pass)
}

/// Like [`message_bar`], but with `inside` set it sits centred on that rect's bottom edge (a dialog
/// such as Settings, card 116) instead of the window's. Without it, a job bar or a question
/// ([`choice_bar`]) on the page is never covered: the message sits above it.
pub fn message_bar_at(ctx: &egui::Context, look: &Look, msg: &mut Option<Message>, inside: Option<Rect>) -> MessageBarOut {
    let now = ctx.input(|i| i.time);
    let Some(m) = msg.as_ref() else { return MessageBarOut::default() };
    if m.expired(now) {
        *msg = None;
        return MessageBarOut::default();
    }
    let screen = ctx.content_rect();
    let inside = inside.or_else(|| {
        let tops = [super::job_bar::job_bar_top(ctx), choice_top(ctx)];
        tops.into_iter().flatten().reduce(f32::min).map(|top| screen.with_max_y(top))
    });
    let width = message_bar_width(screen.width());
    let mut out = MessageBarOut::default();
    let (words, action, second) = (m.text.clone(), m.action.clone(), m.second.clone());
    let area = egui::Area::new(egui::Id::unique("starbase_message_bar")).order(egui::Order::Tooltip);
    let area = match inside {
        Some(r) => area.pivot(Align2::CENTER_BOTTOM).fixed_pos(r.center_bottom() + vec2(0.0, -MESSAGE_BAR_MARGIN)),
        None => area.anchor(Align2::CENTER_BOTTOM, vec2(0.0, -MESSAGE_BAR_MARGIN)),
    };
    // What stays until it is closed says what went wrong: those words can be copied.
    let stays = m.until.is_infinite();
    let area = area.show(ctx, |ui| {
        ui.style_mut().interaction.selectable_labels = stays;
        out = bar_body(ui, look, width, &words, action.as_deref(), second.as_deref(), second.is_none());
    });
    out.bar = Some(area.response.rect);
    // Whoever is writing goes on writing after a click here. Words that can be marked need the keyboard for Ctrl+C.
    let beside = if stays { [out.action, out.second] } else { [out.bar, None] };
    beside.into_iter().flatten().for_each(|r| super::beside_text::leaves_the_keyboard(ctx, r));
    if area.response.contains_pointer()
        && let Some(m) = msg.as_mut()
    {
        m.until = m.until.max(now + 1.0);
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(200));
    out
}

/// The bar's box `width` wide, drawn in place (no timer, not floating): for style galleries and
/// previews. `bar` is the box's rect.
pub fn message_bar_in(ui: &mut Ui, look: &Look, width: f32, words: &str, action: Option<&str>) -> MessageBarOut {
    let top = ui.cursor().min;
    let mut out = bar_body(ui, look, width, words, action, None, true);
    out.bar = Some(Rect::from_min_size(top, vec2(width, ui.min_rect().max.y - top.y)));
    out
}

fn bar_body(ui: &mut Ui, look: &Look, width: f32, words: &str, action: Option<&str>, second: Option<&str>, close: bool) -> MessageBarOut {
    let (bg, fg, act) = colours(look);
    let pad = space::L + space::XS; // 20 px, the mockup (card 174)
    // With actions and no ×, the last action's words end `pad + ACTION_PAD` from the edge (mockup 174: 20 px).
    let right = if close || action.is_none() { space::S } else { pad - ACTION_PAD };
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(radius::PANEL))
        .shadow(super::shadow_of(deep_space::shadow::MENU))
        .inner_margin(egui::Margin { left: pad as i8, right: right as i8, top: space::S as i8, bottom: space::S as i8 })
        .show(ui, |ui| {
            let inner = (width - pad - right).max(0.0);
            ui.set_width(inner);
            ui.set_min_height(ROW - 2.0 * space::S);
            bar_row(ui, words, [action, second], close, inner, fg, act)
        })
        .inner
}

/// Padding either side of an action's words (its click area).
const ACTION_PAD: f32 = space::XS;
/// Gap between the words and the first action, and between two actions (mockup 174: ~24 px between
/// "Discard" and "Send" once both pads are added).
const ACTION_GAP: f32 = space::L;

/// One action of the bar ("Undo", "Discard", "Send"): bold house face in the bar's accent colour, no frame.
fn action_button(ui: &mut Ui, label: &str, act: Color32) -> egui::Response {
    let font = crate::header::bold(ui.ctx(), text::BODY);
    ui.add(egui::Button::new(RichText::new(label).font(font).color(act)).frame(false))
}

/// The × (or Close) of every bar here: whoever is writing goes on writing after it.
fn closing_button(ui: &mut Ui, button: egui::Button<'_>) -> egui::Response {
    let r = ui.add(button);
    super::beside_text::leaves_the_keyboard_where_free(ui.ctx(), ui.layer_id(), r.rect);
    r
}

fn bar_row(ui: &mut Ui, words: &str, [action, second]: [Option<&str>; 2], close: bool, inner: f32, fg: Color32, act: Color32) -> MessageBarOut {
    let mut out = MessageBarOut::default();
    let ctx = ui.ctx().clone();
    let width_of = |s: &str, font: egui::FontId| ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font, fg).size().x) + 2.0 * ACTION_PAD;
    let bold = crate::header::bold(&ctx, text::BODY);
    let close_w = if close { width_of("\u{00D7}", egui::FontId::proportional(text::BODY)) + ACTION_GAP } else { 0.0 };
    let actions = [action, second].into_iter().flatten().map(|a| width_of(a, bold.clone()) + ACTION_GAP).sum::<f32>();
    let text_w = (inner - close_w - actions).max(40.0);
    let row_h = ROW - 2.0 * space::S;
    let centred = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(vec2(inner, row_h), centred, |ui| {
        ui.spacing_mut().item_spacing.x = ACTION_GAP;
        ui.spacing_mut().button_padding = vec2(ACTION_PAD, space::XS);
        let w = ui.allocate_ui_with_layout(vec2(text_w, row_h), centred, |ui| {
            ui.set_width(text_w);
            ui.add(egui::Label::new(RichText::new(words).size(text::BODY).color(fg)).wrap()).rect
        });
        out.words = Some(w.inner);
        if let Some(a) = action {
            let r = action_button(ui, a, act);
            out.action = Some(r.rect);
            out.action_clicked = r.clicked();
            out.undo = a == "Undo";
        }
        if let Some(a) = second {
            let r = action_button(ui, a, act);
            out.second = Some(r.rect);
            out.second_clicked = r.clicked();
        }
        if close {
            let x = closing_button(ui, egui::Button::new(RichText::new("\u{00D7}").size(text::BODY).color(fg)).frame(false)).on_hover_text("Close");
            out.close = Some(x.rect);
            out.closed = x.clicked();
        }
    });
    out
}

/// True for the layers the shared bars draw on (message, choice and offline bar). Apps that restyle
/// the tooltip layer (Docs paints tooltip text white) must leave these alone, or the accent actions
/// lose their colour (card 174 verify).
pub fn is_bar_layer(id: egui::Id) -> bool {
    [
        "starbase_message_bar",
        "starbase_choice_bar",
        "starbase_offline_bar",
        "starbase_reconnecting_bar",
        "starbase_updated_bar",
        "starbase_moving_bar",
        "starbase_editing_bar",
        "starbase_notice_bar",
    ]
    .into_iter()
    .any(|n| egui::Id::unique(n) == id)
}

/// A bar that asks: words and two buttons ("Unsent changes found, up to today 14:05.   Discard   Send",
/// card 174), no × and no timer: it stays until one is clicked. Same place and colours as
/// [`message_bar`]. `first` is `action`/`action_clicked`, `second` is `second`/`second_clicked`.
/// `about`: which thing is asked about. When it is answered the next question can come at the same place,
/// so a press counts only when it was pressed and released on the buttons of the same thing, and the second
/// press of a double one counts for nothing (card 647). A [`message_bar`] that is up sits above the question.
pub fn choice_bar(ctx: &egui::Context, look: &Look, about: u64, words: &str, first: &str, second: &str) -> MessageBarOut {
    let width = message_bar_width(ctx.content_rect().width());
    let mut out = MessageBarOut::default();
    let area = egui::Area::new(egui::Id::unique("starbase_choice_bar"))
        .order(egui::Order::Tooltip)
        .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -MESSAGE_BAR_MARGIN))
        .show(ctx, |ui| {
            out = ui.push_id(about, |ui| bar_body(ui, look, width, words, Some(first), Some(second), false)).inner;
        });
    if ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary) || i.pointer.button_triple_clicked(egui::PointerButton::Primary)) {
        (out.action_clicked, out.second_clicked) = (false, false);
    }
    out.bar = Some(area.response.rect);
    let (pass, top) = (ctx.cumulative_pass_nr(), area.response.rect.top());
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(CHOICE_TOP), (pass, top)));
    out
}

/// Where [`choice_bar`] says how high it is.
const CHOICE_TOP: &str = "starbase_choice_bar_top";

/// The top of the question on the page now (drawn in this pass or the one before), if there is one.
fn choice_top(ctx: &egui::Context) -> Option<f32> {
    let (pass, top) = ctx.data(|d| d.get_temp::<(u64, f32)>(egui::Id::unique(CHOICE_TOP)))?;
    (pass + 1 >= ctx.cumulative_pass_nr()).then_some(top)
}

/// The layer [`notice_bar`] draws on: cards and dialogs are above it.
pub fn notice_layer() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Middle, egui::Id::unique("starbase_notice_bar"))
}

/// Whether the pointer is on [`notice_bar`], with nothing over it. The bar comes by itself while the
/// person is in the middle of something, so a press on it is no "press elsewhere" for anything else:
/// what a press elsewhere ends or opens asks this first. Known here, not where the bar is shown,
/// because builds without the bar have those places too.
pub fn on_notice_bar(ctx: &egui::Context) -> bool {
    ctx.pointer_interact_pos().is_some_and(|at| ctx.layer_id_at(at) == Some(notice_layer()))
}

/// A message that waits to be read, for something that arrived by itself while the person works
/// (card 516): its title, its words, and a line with where, when and which of how many, with Close.
/// It never takes a key or the keyboard, has no timer, and goes only when the caller drops it
/// (`closed`). It sits inside `inside` (a sheet's cells), on its bottom edge or, with `top`, on its
/// top one, and takes at most half of its height: longer words scroll, so Close is always on screen.
/// `action`: a button before Close ("Copy text"), for the mouse as Close is; it leaves the message.
/// Menus and dialogs are drawn over it.
pub fn notice_bar(ctx: &egui::Context, look: &Look, [title, words, foot]: [&str; 3], action: Option<&str>, inside: Rect, top: bool) -> MessageBarOut {
    let (bg, fg, act) = colours(look);
    let width = message_bar_width(inside.width());
    let gap = if top { space::S } else { MESSAGE_BAR_MARGIN };
    let (pivot, at) = if top {
        (Align2::CENTER_TOP, inside.center_top() + vec2(0.0, gap))
    } else {
        (Align2::CENTER_BOTTOM, inside.center_bottom() - vec2(0.0, gap))
    };
    let mut out = MessageBarOut::default();
    let area = egui::Area::new(notice_layer().id).order(notice_layer().order).pivot(pivot).fixed_pos(at).show(ctx, |ui| {
        let pad = space::L + space::XS;
        let frame = Frame::new().fill(bg).corner_radius(CornerRadius::same(radius::PANEL)).shadow(super::shadow_of(deep_space::shadow::MENU));
        frame.inner_margin(egui::Margin::symmetric(pad as i8, space::M as i8)).show(ui, |ui| {
            ui.set_width((width - 2.0 * pad).max(0.0));
            ui.spacing_mut().item_spacing.y = space::XS;
            // Not selectable: a drag or Ctrl+C is always for the page behind.
            let line = |t: RichText| egui::Label::new(t.color(fg)).wrap().selectable(false);
            ui.add(line(RichText::new(title).font(crate::header::bold(ui.ctx(), text::BODY))));
            // Half of `inside`, less the title, Close's row, the gaps, and half a row of the sheet: the
            // cell in the middle.
            let rest = gap + ui.min_rect().height() + 2.0 * (space::M + space::XS) + ROW / 2.0;
            let room = (inside.height() / 2.0 - rest - ROW / 2.0).max(ROW);
            let scroll = ui.allocate_ui(vec2(ui.available_width(), room), |ui| {
                // A plain bar that shows whenever the words don't fit, in the bar's own colours.
                ui.spacing_mut().scroll = super::scroll_style();
                let v = ui.visuals_mut();
                v.extreme_bg_color = bg;
                (v.widgets.inactive.bg_fill, v.widgets.hovered.bg_fill, v.widgets.active.bg_fill) =
                    (fg.gamma_multiply(0.6), fg.gamma_multiply(0.8), fg);
                let area = egui::ScrollArea::vertical().id_salt((title, words)).max_height(room).min_scrolled_height(0.0).auto_shrink([false, true]);
                area.show(ui, |ui| ui.add(line(RichText::new(words).size(text::BODY))))
            });
            let scroll = scroll.inner;
            out.words = Some(scroll.inner_rect);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), ROW / 2.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().button_padding = vec2(ACTION_PAD, space::XS);
                // Clicks only: with the keyboard on it, Enter or the space bar would press it.
                let button = |ui: &Ui, label: &str| {
                    let label = RichText::new(label).font(crate::header::bold(ui.ctx(), text::BODY)).color(act);
                    egui::Button::new(label).frame(false).sense(egui::Sense::CLICK)
                };
                let close = button(ui, "Close");
                let close = closing_button(ui, close);
                out.close = Some(close.rect);
                // The second click of a double-click would close the next message unread.
                out.closed = close.clicked() && !close.double_clicked() && !close.triple_clicked();
                if out.closed {
                    // The next message may have the same words: it is read from its first line.
                    egui::scroll_area::State::default().store(ui.ctx(), scroll.id);
                }
                if let Some(label) = action {
                    ui.add_space(ACTION_GAP);
                    let r = button(ui, label);
                    let r = ui.add(r);
                    (out.action, out.action_clicked) = (Some(r.rect), r.clicked());
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(line(RichText::new(foot).size(text::NOTE))));
            });
        });
    });
    out.bar = Some(area.response.rect);
    out
}

/// The bar while a file can't be saved because the server can't be reached (card 174): shown,
/// bottom-centre and only as wide as its words ([`crate::save::offline_words`]), for as long as there
/// are some. No × and no timer (the mockup): it goes when the connection is back.
pub fn offline_bar(ctx: &egui::Context, look: &Look, words: Option<&str>) -> MessageBarOut {
    let Some(words) = words else { return MessageBarOut::default() };
    words_bar(ctx, look, "starbase_offline_bar", words, None)
}

/// The bar while loads wait for the server ("Reconnecting…", card 289): like [`offline_bar`], one
/// for the whole page however many loads failed, gone once the server answers.
pub fn reconnecting_bar(ctx: &egui::Context, look: &Look, on: bool) -> MessageBarOut {
    if !on {
        return MessageBarOut::default();
    }
    words_bar(ctx, look, "starbase_reconnecting_bar", crate::reconnect::RECONNECTING, None)
}

/// "Starbase was updated   Reload   ×" once the server runs a newer build than the page (card
/// 289). It doesn't block anything: × hides it, Reload is `action_clicked`.
pub fn updated_bar(ctx: &egui::Context, look: &Look, on: bool) -> MessageBarOut {
    if !on {
        return MessageBarOut::default();
    }
    words_bar(ctx, look, "starbase_updated_bar", crate::reconnect::UPDATED, Some(crate::reconnect::RELOAD))
}

/// A bar only as wide as its words (and its button and ×, with `action`), bottom-centre, no timer.
fn words_bar(ctx: &egui::Context, look: &Look, id: &str, words: &str, action: Option<&str>) -> MessageBarOut {
    let font = egui::FontId::proportional(text::BODY);
    let text_w = ctx.fonts_mut(|f| f.layout_no_wrap(words.to_string(), font, Color32::WHITE).size().x);
    let extra = if action.is_some() { 2.0 * ROW + space::L } else { 0.0 };
    let width = (text_w + 2.0 * space::L + space::S + extra).min(message_bar_width(ctx.content_rect().width()));
    let mut out = MessageBarOut::default();
    let area = egui::Area::new(egui::Id::unique(id)).order(egui::Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -MESSAGE_BAR_MARGIN)).show(
        ctx,
        |ui| {
            out = bar_body(ui, look, width, words, action, None, action.is_some());
        },
    );
    out.bar = Some(area.response.rect);
    out
}

/// What the band under an editor's toolbar says while the file's folder is being moved (card 177).
pub const MOVING_BAR: &str = "This file is being moved. Changes are paused until the move ends.";

/// The band under the toolbar while the open file is inside a folder that is being moved (card 177
/// B4): centred, `top` px from the window's top (the toolbar's bottom edge), as wide as its words,
/// no × and no timer: it goes when the move ends (`moving` false). The editor is read-only meanwhile.
/// Menus and windows are drawn over it.
pub fn moving_bar(ctx: &egui::Context, look: &Look, moving: bool, top: f32) -> MessageBarOut {
    if moving { band(ctx, look, "starbase_moving_bar", MOVING_BAR, top, false) } else { MessageBarOut::default() }
}

/// The band at the same place while somebody else is editing the open file too (card 661): with a × and no timer.
pub fn editing_bar(ctx: &egui::Context, look: &Look, words: &str, top: f32) -> MessageBarOut {
    band(ctx, look, "starbase_editing_bar", words, top, true)
}

fn band(ctx: &egui::Context, look: &Look, id: &str, words: &str, top: f32, close: bool) -> MessageBarOut {
    let font = egui::FontId::proportional(text::BODY);
    let wide = |s: &str| ctx.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x);
    let close_w = if close { wide("\u{00D7}") + 2.0 * ACTION_PAD + ACTION_GAP + space::XS } else { 0.0 };
    let width = (wide(words) + close_w + 2.0 * space::L + space::S).min(message_bar_width(ctx.content_rect().width()));
    let mut out = MessageBarOut::default();
    let area =
        egui::Area::new(egui::Id::unique(id)).order(egui::Order::Middle).anchor(Align2::CENTER_TOP, vec2(0.0, top + space::S)).show(ctx, |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            out = bar_body(ui, look, width, words, None, None, close);
        });
    under_windows(ctx, area.response.layer_id);
    // A press on its words doesn't take the keyboard from whoever is writing either.
    super::beside_text::leaves_the_keyboard_where_free(ctx, area.response.layer_id, area.response.rect);
    out.bar = Some(area.response.rect);
    out
}

/// Keeps `bar` below every window on its own layer (Docs' Paper size): egui puts what is new or pressed on top.
fn under_windows(ctx: &egui::Context, bar: egui::LayerId) {
    ctx.memory_mut(|m| {
        let shown: Vec<_> = m.layer_ids().filter(|l| l.order == bar.order && m.areas().is_visible(l)).collect();
        // Only then: a layer that is moved counts as shown, so one that has just closed would never go.
        if shown.first() != Some(&bar) {
            shown.into_iter().filter(|l| *l != bar).for_each(|l| m.areas_mut().move_to_top(l));
        }
    });
}

// ------------------------------------------------------------------ the app-wide message

fn said_id() -> egui::Id {
    egui::Id::unique("starbase_message_bar_said")
}

fn fired_id() -> egui::Id {
    egui::Id::unique("starbase_message_bar_fired")
}

/// Shows `text` (with an `action` button such as "Undo") on the app-wide bar; replaces the one
/// before. `owner` gets the click through [`take_action`].
pub fn say(ctx: &egui::Context, owner: &str, text: &str, action: Option<&str>) {
    let m = Message::new(ctx.input(|i| i.time), owner, text, action);
    ctx.data_mut(|d| d.insert_temp(said_id(), Some(m)));
    ctx.request_repaint();
}

/// Like [`say`], but without a timer: for words that say what to do about something not saved (card
/// 495). It goes with its ×, with [`clear`], or when another message takes the bar.
pub fn say_until_closed(ctx: &egui::Context, owner: &str, text: &str) {
    let m = Message { until: f64::INFINITY, ..Message::new(0.0, owner, text, None) };
    ctx.data_mut(|d| d.insert_temp(said_id(), Some(m)));
    ctx.request_repaint();
}

/// Like [`say_until_closed`], with a button: for words that are the only answer to what somebody did (a print
/// whose tab was blocked, card 648).
pub fn say_until_closed_with(ctx: &egui::Context, owner: &str, text: &str, action: &str) {
    let m = Message { until: f64::INFINITY, ..Message::new(0.0, owner, text, Some(action)) };
    ctx.data_mut(|d| d.insert_temp(said_id(), Some(m)));
    ctx.request_repaint();
}

/// The message said with [`say_firm`], as said (its `until` is the hard end).
fn firm_id() -> egui::Id {
    egui::Id::unique("starbase_message_bar_firm")
}

/// Like [`say`], but the message goes on time even while the pointer is over it, because its
/// button stops working then (card 142: the Reset's Undo lasts 8 s).
pub fn say_firm(ctx: &egui::Context, owner: &str, text: &str, action: Option<&str>) {
    say(ctx, owner, text, action);
    let m = current(ctx);
    ctx.data_mut(|d| d.insert_temp(firm_id(), m));
}

/// `m`'s hard end when it is the message said with [`say_firm`] (another message never is).
fn firm_end(ctx: &egui::Context, m: &Message) -> Option<f64> {
    let f = ctx.data(|d| d.get_temp::<Option<Message>>(firm_id()).flatten())?;
    (f.owner == m.owner && f.text == m.text && f.action == m.action && f.second == m.second).then_some(f.until)
}

/// Like [`say`] with two buttons ("Open", "Dismiss"; card 303 "You were added"): no ×, the second
/// button closes it too. `owner` gets the clicks through [`take_action`] and [`take_second`].
pub fn say_two(ctx: &egui::Context, owner: &str, text: &str, first: &str, second: &str) {
    let mut m = Message::new(ctx.input(|i| i.time), owner, text, Some(first));
    m.second = Some(second.to_string());
    ctx.data_mut(|d| d.insert_temp(said_id(), Some(m)));
    ctx.request_repaint();
}

/// The app-wide message showing now (for test hooks).
pub fn current(ctx: &egui::Context) -> Option<Message> {
    ctx.data(|d| d.get_temp::<Option<Message>>(said_id()).flatten())
}

/// Takes the app-wide message down if `owner` said it.
pub fn clear(ctx: &egui::Context, owner: &str) {
    if current(ctx).is_some_and(|m| m.owner == owner) {
        ctx.data_mut(|d| d.insert_temp(said_id(), None::<Message>));
    }
}

/// Draws the app-wide message. Call once a frame, after the screens that may [`say`] something; a
/// second call in the same frame draws nothing more and returns the first one's result.
pub fn show(ctx: &egui::Context, look: &Look) -> MessageBarOut {
    show_in(ctx, look, None)
}

/// [`show`] for Docs, Sheets and Slides: the same bar colours (the dark panel one) whatever the
/// app's own colour scheme is, so every app's "Made … Open" / "Undo" bar looks the same (card 293 S7, S8).
pub fn show_editor(ctx: &egui::Context) -> MessageBarOut {
    show_editor_in(ctx, None)
}

/// The fill every app's [`show_editor`] bar has, in both light and dark mode (for the apps' tests).
pub fn editor_fill() -> Color32 {
    colours(&Look::LIGHT).0
}

/// [`show_editor`], anchored to `inside` like [`show_in`].
pub fn show_editor_in(ctx: &egui::Context, inside: Option<Rect>) -> MessageBarOut {
    show_in(ctx, &Look::LIGHT, inside)
}

/// Like [`show`], anchored to `inside` (see [`message_bar_at`]).
pub fn show_in(ctx: &egui::Context, look: &Look, inside: Option<Rect>) -> MessageBarOut {
    let pass = ctx.cumulative_pass_nr();
    let drawn = egui::Id::unique("starbase_message_bar_pass");
    if let Some((p, out)) = ctx.data(|d| d.get_temp::<(u64, MessageBarOut)>(drawn))
        && p == pass
    {
        return MessageBarOut { action_clicked: false, second_clicked: false, closed: false, ..out };
    }
    let out = show_now(ctx, look, inside);
    ctx.data_mut(|d| d.insert_temp(drawn, (pass, out)));
    out
}

fn show_now(ctx: &egui::Context, look: &Look, inside: Option<Rect>) -> MessageBarOut {
    let mut m = current(ctx);
    let owner = m.as_ref().map(|m| m.owner.clone());
    let out = message_bar_at(ctx, look, &mut m, inside);
    // A firm message keeps its end even while hovered (see [`say_firm`]).
    if let Some(m) = m.as_mut()
        && let Some(end) = firm_end(ctx, m)
    {
        m.until = m.until.min(end);
    }
    if out.closed {
        crate::half_written::press_closed_a_message();
    }
    if out.action_clicked || out.second_clicked || out.closed {
        m = None;
    }
    if out.action_clicked {
        ctx.data_mut(|d| d.insert_temp(fired_id(), owner.clone()));
    }
    if out.second_clicked {
        ctx.data_mut(|d| d.insert_temp(fired_second_id(), owner));
    }
    ctx.data_mut(|d| d.insert_temp(said_id(), m));
    out
}

fn fired_second_id() -> egui::Id {
    egui::Id::unique("starbase_message_bar_fired_second")
}

/// True once after the app-wide message said by `owner` (with [`say_two`]) had its second button clicked.
pub fn take_second(ctx: &egui::Context, owner: &str) -> bool {
    let fired = ctx.data(|d| d.get_temp::<Option<String>>(fired_second_id()).flatten());
    if fired.as_deref() == Some(owner) {
        ctx.data_mut(|d| d.insert_temp(fired_second_id(), None::<String>));
        return true;
    }
    false
}

/// True once after the app-wide message said by `owner` had its button clicked.
pub fn take_action(ctx: &egui::Context, owner: &str) -> bool {
    let fired = ctx.data(|d| d.get_temp::<Option<String>>(fired_id()).flatten());
    if fired.as_deref() == Some(owner) {
        ctx.data_mut(|d| d.insert_temp(fired_id(), None::<String>));
        return true;
    }
    false
}

#[cfg(test)]
#[path = "message_bar_stay_tests.rs"]
mod stay_tests;

#[cfg(test)]
#[path = "message_band_tests.rs"]
mod band_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    type State = (Option<Message>, MessageBarOut, &'static Look);

    /// A real kittest window (fonts loaded) `width` wide showing `msg`.
    fn harness(width: f32, look: &'static Look, msg: Option<Message>) -> Harness<'static, State> {
        Harness::builder().with_size(vec2(width, 800.0)).build_ui_state(
            |ui, st: &mut State| {
                let look = st.2;
                st.1 = message_bar(&ui.ctx().clone(), look, &mut st.0);
            },
            (msg, MessageBarOut::default(), look),
        )
    }

    #[test]
    fn button_stays_inside_the_window_wide_and_narrow() {
        let long = "Moved 14 files and 3 folders to the bin, including Quarterly report final v2 (copy).xlsx";
        for look in [&Look::LIGHT, &Look::DARK] {
            for width in [1280.0, 400.0] {
                let mut h = harness(width, look, Some(Message::new(0.0, "t", long, Some("Undo"))));
                h.run();
                let out = h.state().1;
                let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 800.0));
                let (bar, action, close) = (out.bar.unwrap(), out.action.unwrap(), out.close.unwrap());
                assert!(window.contains_rect(bar), "bar {bar:?} in {width}");
                assert!(bar.contains_rect(action) && window.contains_rect(action), "Undo {action:?} in {width}");
                assert!(window.contains_rect(close), "× {close:?} in {width}");
                assert!(bar.width() <= MESSAGE_BAR_MAX_WIDTH + 1.0);
            }
        }
    }

    #[test]
    fn choice_bar_has_both_buttons_in_order_and_no_close() {
        for look in [&Look::LIGHT, &Look::DARK] {
            for width in [1280.0, 640.0] {
                let mut h = Harness::builder().with_size(vec2(width, 800.0)).build_ui_state(
                    |ui, st: &mut (MessageBarOut, &'static Look)| {
                        st.0 = choice_bar(&ui.ctx().clone(), st.1, 1, "Unsent changes from Tuesday found", "Discard", "Send");
                    },
                    (MessageBarOut::default(), look),
                );
                h.run();
                let out = h.state().0;
                let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 800.0));
                let (bar, first, second) = (out.bar.unwrap(), out.action.unwrap(), out.second.unwrap());
                assert!(window.contains_rect(bar) && bar.contains_rect(first) && bar.contains_rect(second), "{width}");
                assert!(first.right() <= second.left(), "Discard before Send");
                assert!(second.left() - first.right() >= ACTION_GAP, "a clear gap between Discard and Send: {first:?} {second:?}");
                let words = out.words.unwrap();
                for r in [first, second] {
                    assert!((r.center().y - words.center().y).abs() < 1.5, "actions on the words' line: {r:?} {words:?}");
                }
                assert!(out.close.is_none(), "no × on a question");
                let mid = (bar.left() + bar.right()) / 2.0;
                assert!((mid - width / 2.0).abs() < 1.0, "bottom-centre (E13): {width}");
            }
        }
    }

    /// Card 293 S7: the editors' bar ("Made … Open") has the house bar colours of Sheets and Drive,
    /// never the light one the dark palette would give.
    #[test]
    fn editor_bar_always_has_the_house_bar_fill() {
        let want = colours(&Look::LIGHT).0;
        assert_ne!(want, colours(&Look::DARK).0, "the two palettes differ, so this test can tell");
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
            |ui, st: &mut Option<Rect>| {
                let ctx = ui.ctx().clone();
                if current(&ctx).is_none() {
                    say(&ctx, "t", "Made \u{201c}Deck\u{201d}.", Some("Open"));
                }
                if let Some(b) = show_editor(&ctx).bar {
                    *st = Some(b);
                }
            },
            None,
        );
        // The area fades in, and the message times out and is said again, so look at every frame for
        // the one that shows the finished bar.
        fn rects(s: &egui::Shape, out: &mut Vec<(Color32, f32)>) {
            match s {
                egui::Shape::Rect(r) => out.push((r.fill, r.rect.width())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| rects(s, out)),
                _ => {}
            }
        }
        let mut seen = Vec::new();
        let mut filled = false;
        for _ in 0..40 {
            h.step();
            let Some(bar) = *h.state() else { continue };
            let mut now = Vec::new();
            for cs in &h.output().shapes {
                rects(&cs.shape, &mut now);
            }
            filled |= now.iter().any(|(f, w)| *f == want && *w >= bar.width() - 2.0);
            seen = now;
        }
        assert!(filled, "a rect the bar's width with fill {want:?}; rects seen in the last bar frame: {seen:?}");
    }

    /// Card 293 S8: Docs, Sheets and Slides all draw this bar; with the egui dark visuals on it still
    /// has the dark panel fill (not the light one the dark palette would give).
    #[test]
    fn editor_bar_in_dark_mode_is_the_dark_panel_colour() {
        let want = editor_fill();
        assert_ne!(want, colours(&Look::DARK).0, "the dark palette's bar is the light one, so this can tell");
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
            |ui, st: &mut Option<Rect>| {
                let ctx = ui.ctx().clone();
                ctx.set_visuals(egui::Visuals::dark());
                if current(&ctx).is_none() {
                    say(&ctx, "t", "Made \u{201c}Doc\u{201d}.", Some("Open"));
                }
                if let Some(b) = show_editor(&ctx).bar {
                    *st = Some(b);
                }
            },
            None,
        );
        fn rects(s: &egui::Shape, out: &mut Vec<(Color32, f32)>) {
            match s {
                egui::Shape::Rect(r) => out.push((r.fill, r.rect.width())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| rects(s, out)),
                _ => {}
            }
        }
        let mut filled = false;
        for _ in 0..40 {
            h.step();
            let Some(bar) = *h.state() else { continue };
            let mut now = Vec::new();
            for cs in &h.output().shapes {
                rects(&cs.shape, &mut now);
            }
            filled |= now.iter().any(|(f, w)| *f == want && *w >= bar.width() - 2.0);
        }
        assert!(filled, "a bar-wide rect filled {want:?}");
    }

    /// The things asked about, the first one in the bar; a message that is up; how often the bar was pressed.
    type Asked = (Vec<u64>, Option<Message>, MessageBarOut, MessageBarOut);

    /// As an editor: Discard takes the first one away, and the next is asked about at once.
    fn asks(things: &[u64], message: Option<Message>) -> Harness<'static, Asked> {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_step_dt(1.0 / 60.0).build_ui_state(
            |ui, st: &mut Asked| {
                let ctx = ui.ctx().clone();
                st.3 = message_bar(&ctx, &Look::LIGHT, &mut st.1);
                if st.3.closed || st.3.action_clicked {
                    st.1 = None;
                }
                st.2 = MessageBarOut::default();
                if let Some(about) = st.0.first() {
                    st.2 = choice_bar(&ctx, &Look::LIGHT, *about, "Unsent changes found", "Discard", "Send");
                    if st.2.action_clicked {
                        st.0.remove(0);
                    }
                }
            },
            (things.to_vec(), message, MessageBarOut::default(), MessageBarOut::default()),
        );
        h.run_steps(30);
        h
    }

    fn button(h: &mut Harness<'static, Asked>, pressed: bool) {
        let pos = h.state().2.action.expect("Discard").center();
        h.input_mut().events.push(egui::Event::PointerMoved(pos));
        h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }

    /// Card 647: another copy came into the bar between the press and the release.
    #[test]
    fn a_press_counts_only_for_what_it_was_pressed_on() {
        let mut h = asks(&[1, 2], None);
        button(&mut h, true);
        h.state_mut().0 = vec![3, 2];
        h.run_steps(2);
        button(&mut h, false);
        h.run_steps(2);
        assert_eq!(h.state().0, [3, 2], "pressed on 1, released on 3");
        h.run_steps(60);
        button(&mut h, true);
        h.run_steps(2);
        button(&mut h, false);
        h.run_steps(2);
        assert_eq!(h.state().0, [2], "one press and release takes one away");
    }

    #[test]
    fn a_double_press_takes_one_away() {
        for between in [0, 1, 3, 6] {
            let mut h = asks(&[1, 2, 3], None);
            for _ in 0..3 {
                button(&mut h, true);
                button(&mut h, false);
                h.run_steps(between);
            }
            assert_eq!(h.state().0, [2, 3], "{between} frames between the presses");
            h.run_steps(60);
            button(&mut h, true);
            button(&mut h, false);
            assert_eq!(h.state().0, [3], "a press of its own counts");
        }
    }

    /// A message and a question are up together: each has its own place, so that a press reaches the one
    /// that is seen, also in the moment the message goes.
    #[test]
    fn a_message_never_lies_over_the_question() {
        let mut h = asks(&[1, 2], Some(Message::new(0.0, "t", "Shared with you", Some("Open"))));
        let (question, message) = (h.state().2.bar.unwrap(), h.state().3.bar.expect("the message"));
        assert!(message.bottom() <= question.top(), "{message:?} above {question:?}");
        button(&mut h, true);
        button(&mut h, false);
        assert_eq!(h.state().0, [2], "the first press reaches the question");
        assert!(h.state().1.is_some(), "and not the message");
        h.state_mut().0.clear();
        h.run_steps(4);
        assert_eq!(h.state().3.bar.unwrap().bottom(), question.bottom(), "without a question it is in its usual place");
    }

    #[test]
    fn choice_bar_actions_are_painted_in_the_accent() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
            |ui, st: &mut MessageBarOut| {
                *st = choice_bar(&ui.ctx().clone(), &Look::LIGHT, 1, "Unsent changes", "Discard", "Send");
            },
            MessageBarOut::default(),
        );
        h.run();
        let act = colours(&Look::LIGHT).2;
        let mut seen = Vec::new();
        for cs in &h.output().shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.job.text.contains("Send")
            {
                seen.push((t.galley.job.sections.iter().map(|s| s.format.color).collect::<Vec<_>>(), t.override_text_color, t.fallback_color));
            }
        }
        eprintln!("SEND PAINT {seen:?} act {act:?}");
        assert!(seen.iter().any(|(c, o, _)| o.unwrap_or(c[0]) == act), "Send painted in the accent: {seen:?}");
    }

    #[test]
    fn offline_bar_sits_bottom_centre_fits_its_words_and_has_no_close() {
        use crate::unsent::Keeping::{All, Nothing, UpTo};
        let each = [All, UpTo(1_796_126_400.0), Nothing].map(|k| crate::save::offline_words(k, 1_797_000_000.0, 0));
        for (look, words) in [&Look::LIGHT, &Look::DARK].into_iter().flat_map(|l| each.iter().map(move |w| (l, w))) {
            for width in [1280.0, 640.0] {
                let mut h = Harness::builder().with_size(vec2(width, 800.0)).build_ui_state(
                    |ui, st: &mut (MessageBarOut, &'static Look, Option<String>)| {
                        st.0 = offline_bar(&ui.ctx().clone(), st.1, st.2.as_deref());
                    },
                    (MessageBarOut::default(), look, Some(words.clone())),
                );
                h.run();
                let bar = h.state().0.bar.unwrap();
                assert!((bar.center().x - width / 2.0).abs() < 1.0, "bottom-centre: {bar:?}");
                assert!(bar.bottom() > 700.0 && bar.width() <= MESSAGE_BAR_MAX_WIDTH && bar.height() < 80.0, "two lines at most: {bar:?}");
                assert!(h.state().0.close.is_none(), "no × on the offline bar");
                h.state_mut().2 = None;
                h.run();
                assert!(h.state().0.bar.is_none(), "gone when back online");
            }
        }
    }

    #[test]
    fn moving_bar_sits_under_the_toolbar_and_goes_when_the_move_ends() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(
            |ui, st: &mut (MessageBarOut, bool)| {
                st.0 = moving_bar(&ui.ctx().clone(), &Look::LIGHT, st.1, 96.0);
            },
            (MessageBarOut::default(), true),
        );
        h.run();
        let bar = h.state().0.bar.unwrap();
        assert!(bar.top() >= 96.0 && bar.top() < 130.0 && (bar.center().x - 640.0).abs() < 1.0, "under the toolbar: {bar:?}");
        assert!(h.state().0.close.is_none(), "no ×");
        h.state_mut().1 = false;
        h.run();
        assert!(h.state().0.bar.is_none(), "gone when the move ends");
    }

    #[test]
    fn hides_after_its_time() {
        let mut h = harness(1280.0, &Look::LIGHT, Some(Message::new(0.0, "t", "Saved", None)));
        h.run();
        assert!(h.state().1.bar.is_some());
        if let Some(m) = h.state_mut().0.as_mut() {
            m.until = -1.0;
        }
        h.run();
        assert!(h.state().0.is_none() && h.state().1.bar.is_none());
        assert!(!Message::new(0.0, "t", "x", None).expired(3.9));
        assert!(Message::new(0.0, "t", "x", None).expired(4.0));
        assert_eq!(Message::new(0.0, "t", "x", Some("Undo")).until, 8.0);
    }

    #[test]
    fn app_wide_message_reaches_its_owner() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui(|ui| {
            let ctx = &ui.ctx().clone();
            if current(ctx).is_none() && !ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("said")).unwrap_or(false)) {
                say(ctx, "notes", "Note moved to the bin", Some("Undo"));
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique("said"), true));
            }
            show(ctx, &Look::LIGHT);
        });
        h.run_steps(2);
        let ctx = h.ctx.clone();
        assert_eq!(current(&ctx).map(|m| m.text), Some("Note moved to the bin".into()));
        assert!(!take_action(&ctx, "notes"));
        ctx.data_mut(|d| d.insert_temp(fired_id(), Some("notes".to_string())));
        assert!(!take_action(&ctx, "drive"));
        assert!(take_action(&ctx, "notes"));
        assert!(!take_action(&ctx, "notes"));
        clear(&ctx, "notes");
        assert!(current(&ctx).is_none());
    }

    #[test]
    fn widths() {
        assert_eq!(message_bar_width(1280.0), MESSAGE_BAR_MAX_WIDTH);
        assert_eq!(message_bar_width(400.0), 400.0 - 2.0 * MESSAGE_BAR_MARGIN);
    }

    /// Card 142 (S3b follow-up): the Reset's message closes at 8 s even with the pointer on it,
    /// because its Undo stops working then; an ordinary message still stays while hovered.
    #[test]
    fn s5b_reset_message_closes_at_8_s_even_when_hovered() {
        for firm in [true, false] {
            let ctx = egui::Context::default();
            let frame = |t: f64, events: Vec<egui::Event>| {
                let screen = Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0)));
                let input = egui::RawInput { screen_rect: screen, time: Some(t), events, ..Default::default() };
                let mut out = MessageBarOut::default();
                let mut full = ctx.run_ui(input, |ui| out = show(ui.ctx(), &Look::LIGHT));
                full.textures_delta.clear();
                out
            };
            frame(0.0, vec![]);
            if firm {
                say_firm(&ctx, "settings-reset", "Settings reset to the defaults.", Some("Undo"));
            } else {
                say(&ctx, "drive", "Moved to the bin", Some("Undo"));
            }
            frame(0.1, vec![]);
            // Its place once laid out (an area's first frame only measures it).
            let bar = frame(0.5, vec![]).bar.expect("the message shows");
            let over = || vec![egui::Event::PointerMoved(bar.center())];
            for t in [1.0, 4.0, 7.5, 7.95] {
                assert!(frame(t, over()).bar.is_some(), "firm={firm}: still up at {t} s");
            }
            let at8 = frame(8.05, over()).bar.is_some();
            if firm {
                assert!(!at8 && current(&ctx).is_none(), "the Reset's message is gone at 8 s although hovered");
            } else {
                assert!(at8, "an ordinary message stays while hovered");
            }
        }
    }
}
