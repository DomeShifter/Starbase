//! The Keyboard shortcuts window (shared parts F, card 639), the same in every app: a title with ✕, a
//! search box, the shortcuts in titled groups (two columns when the window is 640 wide or more, else one)
//! with each key as a keycap, then a hint and Close. The app hands over its own groups.
//!
//! While it is open the keyboard is the window's: what is typed goes in the search box and nothing drawn
//! after it sees a key, so an app draws it before its page. Test-hook names: `shortcuts:search`,
//! `shortcuts:list`, `shortcuts:close`, `shortcuts:close-x`, `shortcuts:dialog`.

use super::{DIALOG_RADIUS, Look, secondary_button};
use crate::current::{space, text};
use egui::{Align2, Context, CornerRadius, Event, Frame, Id, Key, Margin, Modifiers, RichText, Sense, Stroke, Ui, vec2};

/// One shortcut: what it does and its keys in order ("Ctrl", "Z").
#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub name: String,
    pub keys: Vec<String>,
}

impl Shortcut {
    /// `keys` as a menu shows them ("Ctrl+Z").
    pub fn new(name: impl Into<String>, keys: &str) -> Self {
        Self { name: name.into(), keys: keys_of(keys).into_iter().map(str::to_string).collect() }
    }
}

/// A titled run of shortcuts ("Common", "Format").
#[derive(Clone, Debug, PartialEq)]
pub struct ShortcutGroup {
    pub title: String,
    pub rows: Vec<Shortcut>,
}

/// What the window drew this frame.
#[derive(Default)]
pub struct ShortcutsOut {
    /// 1 or 2; 0 while the window is shut.
    pub columns: usize,
    /// The shortcut names showing after the search.
    pub shown: Vec<String>,
    pub targets: Vec<(String, egui::Rect)>,
}

const WIDTH: f32 = 760.0;
const ROW: f32 = 40.0;
const CAP_H: f32 = 28.0;
/// The window without its list: margins, title, search box, line and footer.
const AROUND_LIST: f32 = 230.0;
/// Passes the given-back focus is asked for again, and passes a window that is just closing may still be
/// on top when this one is asked for (the menu search, when the row is chosen there).
const GIVE_BACK_FRAMES: u8 = 3;

fn window_id() -> Id {
    Id::unique("starbase_shortcuts")
}

/// "Ctrl+Shift+V" as its keys; a "+" key itself ("Ctrl++") stays one key.
pub fn keys_of(keys: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = keys;
    while !rest.is_empty() {
        // A '+' at the start of what's left is the key, not a separator.
        let cut = rest.char_indices().skip(1).find(|&(_, c)| c == '+').map_or(rest.len(), |(i, _)| i);
        out.push(&rest[..cut]);
        rest = rest.get(cut + 1..).unwrap_or("");
    }
    out
}

/// Keys without spaces and "+", so "ctrl+b", "ctrl b" and "ctrlb" are the same.
fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '+').collect::<String>().to_lowercase()
}

/// The groups left after `search` (in a name, or in the keys); empty groups drop out.
fn filter_shortcuts(groups: Vec<ShortcutGroup>, search: &str) -> Vec<ShortcutGroup> {
    let q = search.trim().to_lowercase();
    let keys = squash(&q);
    let fits = |r: &Shortcut| q.is_empty() || r.name.to_lowercase().contains(&q) || (!keys.is_empty() && squash(&r.keys.concat()).contains(&keys));
    groups
        .into_iter()
        .filter_map(|mut g| {
            g.rows.retain(fits);
            (!g.rows.is_empty()).then_some(g)
        })
        .collect()
}

/// Splits groups into `n` columns in order, so the columns end up about as tall as each other.
fn split_columns(groups: Vec<ShortcutGroup>, n: usize) -> Vec<Vec<ShortcutGroup>> {
    let total: usize = groups.iter().map(|g| g.rows.len() + 2).sum();
    let mut cols: Vec<Vec<ShortcutGroup>> = (0..n).map(|_| Vec::new()).collect();
    let mut used = 0;
    for g in groups {
        let col = ((used * n) / total.max(1)).min(n - 1);
        used += g.rows.len() + 2;
        cols[col].push(g);
    }
    cols
}

/// Something typed or a key pressed. A key let go is left alone.
pub fn is_typing(e: &Event) -> bool {
    matches!(e, Event::Key { pressed: true, .. } | Event::Text(_) | Event::Ime(_) | Event::Paste(_) | Event::PasteImage(_) | Event::Copy | Event::Cut)
}

/// The window, kept by the app. Set `open`, and call [`Self::ui`] every frame, also while it is shut.
#[derive(Default)]
pub struct ShortcutsWindow {
    pub open: bool,
    search: String,
    /// It was drawn last frame.
    shown: bool,
    /// Its search box, once drawn.
    field: Option<Id>,
    /// What had the keyboard when it opened.
    before: Option<Id>,
    give_back: Option<(Id, u8)>,
    waited: u8,
}

impl ShortcutsWindow {
    /// Draws the window when it is open. `icon` gives the "search" and "close" icons.
    pub fn ui(
        &mut self,
        ctx: &Context,
        look: &Look,
        groups: impl FnOnce() -> Vec<ShortcutGroup>,
        icon: &dyn Fn(&str, egui::Color32) -> Option<egui::Image<'static>>,
    ) -> ShortcutsOut {
        if !self.open {
            if self.shown {
                self.close(ctx);
            }
            self.settle(ctx);
            return ShortcutsOut::default();
        }
        let opening = !self.shown;
        if opening && !self.may_open(ctx) {
            self.settle(ctx);
            return ShortcutsOut::default();
        }
        if opening {
            self.shown = true;
            self.search.clear();
            self.before = self.give_back.take().map(|(id, _)| id).or_else(|| ctx.memory(|m| m.focused()));
        }
        // What comes after an Esc in the same frame is no longer meant for this window.
        let after = split_at_escape(ctx);
        // What is typed while another part of the window (or of the page) has the keyboard.
        let late = self.take_typed(ctx);
        let (out, closed) = self.draw(ctx, look, groups(), icon, opening || late);
        ctx.input_mut(|i| i.events.retain(|e| !is_typing(e)));
        if closed {
            self.close(ctx);
        }
        ctx.input_mut(|i| i.events.extend(after));
        out
    }

    /// Never on top of another window: then the wish is forgotten.
    fn may_open(&mut self, ctx: &Context) -> bool {
        if ctx.memory(|m| m.top_modal_layer()).is_none_or(|l| l.id == window_id()) {
            self.waited = 0;
            return true;
        }
        if self.waited == GIVE_BACK_FRAMES {
            self.waited = 0;
            self.open = false;
        } else {
            self.waited += 1;
            ctx.request_repaint();
        }
        false
    }

    /// Letters that come while the search box hasn't got the keyboard (yet) go in it all the same.
    fn take_typed(&mut self, ctx: &Context) -> bool {
        if self.field.is_some() && ctx.memory(|m| m.focused()) == self.field {
            return false;
        }
        let mut typed = String::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                Event::Text(t) => {
                    typed.push_str(t);
                    false
                }
                _ => true,
            });
        });
        self.search.push_str(&typed);
        !typed.is_empty()
    }

    fn close(&mut self, ctx: &Context) {
        self.open = false;
        self.shown = false;
        // A widget that is gone (a menu's row) can't take it: asking for it would keep it from the page.
        match self.before.take().filter(|id| ctx.read_response(*id).is_some()) {
            Some(id) => self.give_back = Some((id, GIVE_BACK_FRAMES)),
            // Nothing (left) had it: then the page reads the keys itself.
            None => ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            }),
        }
        self.settle(ctx);
        ctx.request_repaint();
    }

    /// Gives the keyboard back to the widget that had it. egui drops a focus asked for while the window
    /// still lies over the widget, so it is asked for again in the next passes (as cmdsearch's `settle`).
    fn settle(&mut self, ctx: &Context) {
        if let Some((id, left)) = self.give_back.take() {
            if ctx.memory(|m| m.focused()) != Some(id) {
                ctx.memory_mut(|m| m.request_focus(id));
            }
            if left > 0 {
                self.give_back = Some((id, left - 1));
                ctx.request_repaint();
            }
        }
    }

    /// Draws it; also says whether it was closed: by Close, ✕, Esc or a click outside.
    fn draw(
        &mut self,
        ctx: &Context,
        look: &Look,
        groups: Vec<ShortcutGroup>,
        icon: &dyn Fn(&str, egui::Color32) -> Option<egui::Image<'static>>,
        to_end: bool,
    ) -> (ShortcutsOut, bool) {
        let mut out = ShortcutsOut::default();
        let mut closed = false;
        let width = (ctx.content_rect().width() - 32.0).min(WIDTH);
        out.columns = if width >= 640.0 { 2 } else { 1 };
        let frame = Frame::new()
            .fill(look.dialog)
            .inner_margin(Margin::same(space::XL as i8))
            .corner_radius(CornerRadius::same(DIALOG_RADIUS))
            .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(60) });
        let shown = egui::Modal::new(window_id()).frame(frame).backdrop_color(super::scrim()).show(ctx, |ui| {
            ui.set_width(width - 2.0 * space::XL);
            ui.style_mut().override_font_id = Some(crate::header::font(ui.ctx(), text::BODY));
            let mut own = Vec::new();
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::menus::SHORTCUTS.name).font(crate::header::font(ui.ctx(), text::TITLE)).color(look.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = cross(ui, look, icon("close", look.dim));
                    out.targets.push(("shortcuts:close-x".into(), r.rect));
                    closed |= r.clicked();
                    own.push(r.id);
                });
            });
            ui.add_space(space::M);
            let was = self.search.clone();
            let field = super::search_field_icon(ui, look, "shortcuts", &mut self.search, "Search shortcuts", icon("search", look.dim));
            self.field = Some(field.id);
            own.push(field.id);
            out.targets.push(("shortcuts:search".into(), field.rect));
            if to_end {
                let mut state = egui::TextEdit::load_state(ui.ctx(), field.id).unwrap_or_default();
                let end = egui::text::CCursor::new(self.search.chars().count());
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                state.store(ui.ctx(), field.id);
            }
            ui.add_space(space::M);
            let list = filter_shortcuts(groups, &self.search);
            out.shown = list.iter().flat_map(|g| g.rows.iter().map(|r| r.name.clone())).collect();
            // The same height whatever is found, so the window stands still while someone types.
            let height = (ctx.content_rect().height() * 0.8 - AROUND_LIST).max(160.0);
            let mut scroll =
                egui::ScrollArea::vertical().id_salt("shortcuts_list").max_height(height).min_scrolled_height(height).auto_shrink([false, false]);
            if to_end || was != self.search {
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            let scroll = scroll.show(ui, |ui| list_ui(ui, look, list, out.columns));
            out.targets.push(("shortcuts:list".into(), scroll.inner_rect));
            ui.add_space(space::M);
            ui.separator();
            ui.add_space(space::S);
            ui.horizontal(|ui| {
                let hint = format!("{} opens this list", crate::menus::SHORTCUTS.keys);
                ui.label(RichText::new(hint).font(crate::header::font(ui.ctx(), text::NOTE)).color(look.dim));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add(secondary_button(look, "Close"));
                    out.targets.push(("shortcuts:close".into(), r.rect));
                    closed |= r.clicked();
                    own.push(r.id);
                });
            });
            // The keyboard stays in the window: without this the page behind it would get what is typed.
            if !ui.ctx().memory(|m| m.focused()).is_some_and(|id| own.contains(&id)) {
                field.request_focus();
            }
        });
        out.targets.push(("shortcuts:dialog".into(), shown.response.rect));
        closed |= shown.should_close();
        (out, closed)
    }
}

/// Takes an Esc's followers out of this frame's events, and gives them back.
fn split_at_escape(ctx: &Context) -> Vec<Event> {
    ctx.input_mut(|i| {
        let esc = |e: &Event| matches!(e, Event::Key { key: Key::Escape, pressed: true, modifiers, .. } if *modifiers == Modifiers::NONE);
        let at = i.events.iter().position(esc).map_or(i.events.len(), |at| at + 1);
        let (rest, mut kept): (Vec<Event>, Vec<Event>) = i.events.split_off(at).into_iter().partition(is_typing);
        // The mouse isn't cut off by a key.
        i.events.append(&mut kept);
        rest
    })
}

/// The ✕ at the title: round and grey under the pointer or with the keyboard on it.
fn cross(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'static>>) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Close the list"));
    if r.hovered() || r.has_focus() {
        ui.painter().circle_filled(rect.center(), 16.0, look.hover);
    }
    if let Some(img) = icon {
        img.paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(20.0, 20.0)));
    }
    r
}

fn list_ui(ui: &mut Ui, look: &Look, list: Vec<ShortcutGroup>, columns: usize) {
    if list.is_empty() {
        ui.add_space(space::M);
        ui.label(RichText::new("No shortcuts match your search.").color(look.dim));
        return;
    }
    let cols = split_columns(list, columns);
    let full = ui.available_width();
    let gap = space::XL * 2.0;
    let col_w = (full - gap * (columns as f32 - 1.0)) / columns as f32;
    let top = ui.cursor().min;
    let mut tallest: f32 = 0.0;
    for (c, col) in cols.iter().enumerate() {
        let rect = egui::Rect::from_min_size(top + vec2(c as f32 * (col_w + gap), 0.0), vec2(col_w, 10_000.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        for g in col {
            group_ui(&mut child, look, g);
        }
        tallest = tallest.max(child.min_rect().height());
    }
    ui.allocate_space(vec2(full, tallest));
}

fn group_ui(ui: &mut Ui, look: &Look, g: &ShortcutGroup) {
    ui.add_space(space::S);
    ui.label(RichText::new(&g.title).font(crate::header::bold(ui.ctx(), text::BODY)).color(look.text));
    ui.add_space(space::XS);
    for r in &g.rows {
        row_ui(ui, look, r);
    }
    ui.add_space(space::M);
}

/// Where an arrow key points. It is painted: the window's font has no arrows.
fn arrow(key: &str) -> Option<egui::Vec2> {
    Some(match key {
        "←" => vec2(-1.0, 0.0),
        "→" => vec2(1.0, 0.0),
        "↑" => vec2(0.0, -1.0),
        "↓" => vec2(0.0, 1.0),
        _ => return None,
    })
}

/// The keycaps' widths and the room left for the name, for a row `width` wide.
fn cap_widths(ui: &Ui, keys: &[String], width: f32) -> (Vec<f32>, f32) {
    let font = crate::header::font(ui.ctx(), text::BODY);
    let caps: Vec<f32> = keys
        .iter()
        .map(|k| match arrow(k) {
            Some(_) => CAP_H,
            None => (ui.painter().layout_no_wrap(k.clone(), font.clone(), egui::Color32::PLACEHOLDER).size().x + space::L).max(CAP_H),
        })
        .collect();
    let taken: f32 = caps.iter().map(|w| w + space::XS).sum();
    (caps, (width - taken - space::S).max(CAP_H))
}

/// One shortcut: the name, on more lines when it is long, and its keys as caps at the right.
fn row_ui(ui: &mut Ui, look: &Look, r: &Shortcut) {
    let font = crate::header::font(ui.ctx(), text::BODY);
    let (caps, room) = cap_widths(ui, &r.keys, ui.available_width());
    let name = ui.painter().layout(r.name.clone(), font.clone(), look.text, room);
    let (rect, seen) = ui.allocate_exact_size(vec2(ui.available_width(), ROW.max(name.size().y + space::M)), Sense::hover());
    seen.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}: {}", r.name, r.keys.join("+"))));
    let p = ui.painter_at(rect);
    p.galley(egui::pos2(rect.left(), rect.center().y - name.size().y / 2.0), name, look.text);
    let mut x = rect.right();
    for (k, w) in r.keys.iter().zip(caps).rev() {
        let cap = egui::Rect::from_min_size(egui::pos2(x - w, rect.center().y - CAP_H / 2.0), vec2(w, CAP_H));
        p.rect(cap, CornerRadius::same(6), look.hover, Stroke::new(1.0, look.edge), egui::StrokeKind::Inside);
        match arrow(k) {
            Some(to) => p.arrow(cap.center() - to * 6.0, to * 12.0, Stroke::new(1.5, look.text)),
            None => {
                p.text(cap.center(), Align2::CENTER_CENTER, k, font.clone(), look.text);
            }
        }
        x -= w + space::XS;
    }
    p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, look.edge.gamma_multiply(0.6)));
}

#[cfg(test)]
#[path = "shortcuts_tests.rs"]
mod tests;
