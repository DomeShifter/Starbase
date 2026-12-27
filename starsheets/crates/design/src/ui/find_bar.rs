//! The Find bar (card 645): one strip under the toolbar, the same in every app. Row 1: the box, the count and
//! the arrows (`find_step_row`), Replace, Options and the cross; with Replace open also its box and two
//! buttons, then what the last Replace did. Row 2: the options, which the app draws. Parts that don't fit in a narrow
//! window go to the next line.
//!
//! The app calls [`FindBar::keys`] and [`FindBar::show`] before it draws its page. `keys` deals the
//! keys of the frame out, in the order they were pressed: each belongs to the box that has the keyboard
//! at that moment or to the page, never to both. The strip keeps Enter, Escape and Tab for itself, so a
//! box never lets go of the keyboard by one of them. Tab goes round the boxes and the buttons, also those of
//! the options row; Enter and Space press the button that has the keyboard. After the page it calls
//! [`FindBar::after_page`].

use super::*;
use egui::{Event, Id, Key};

/// The "Find" box.
pub const FIND: usize = 0;
/// The "Replace with" box.
pub const WITH: usize = 1;
/// The app's own box in the options (Sheets: the range).
pub const OWN: usize = 2;

const BOX_NAMES: [&str; 3] = ["find", "with", "own"];
const BOX_WIDTH: f32 = 200.0;
/// Room for "1234 of 5678", so that nothing moves while the count changes.
const COUNT_WIDTH: f32 = 84.0;

/// The id of one of the strip's boxes.
pub fn find_box_id(n: usize) -> Id {
    Id::unique("starbase_find_bar").with(BOX_NAMES[n])
}

/// What has the keyboard: a box by its number, or a button.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Box(usize),
    Button(Id),
}

/// What stands in the strip and stays between frames. Words and options live until the tab closes.
#[derive(Default)]
pub struct FindBar {
    pub open: bool,
    /// The Replace part is open (drawn only for somebody who may change the file).
    pub replace: bool,
    /// The options row is open.
    pub options: bool,
    pub find: String,
    pub with: String,
    /// Nothing was typed in the strip since the last Replace: Ctrl+Z and Ctrl+Y are the page's Undo and
    /// Redo. The app ends it when the page is edited.
    pub page_undo: bool,
    /// The box or button that had the keyboard as the last frame ended.
    holds: Option<Place>,
    /// The box that last had it: a click on the strip gives it back.
    last: usize,
    /// The box that gets the keyboard in this frame.
    wants: Option<usize>,
    /// ... and the one that gets it once the page has had its own keys of this frame.
    later: Option<usize>,
    /// The words are selected when the Find box gets the keyboard.
    select_all: bool,
    /// What Tab goes to, in its order, as last drawn; and whether the Replace part was open then.
    tabs: (Vec<Place>, bool),
    /// Enter or Space for the button that has the keyboard.
    press: Vec<Event>,
    /// Where the keyboard is after this frame's keys.
    goes_to: Option<Place>,
    /// A menu was open as the frame began.
    menu: bool,
    /// The mouse button went down on the strip.
    pressed: bool,
    /// The app's own box is in the options.
    own: bool,
    /// A dialog has the keyboard.
    covered: bool,
    /// This frame's keys of each box; the page's own stay in the input.
    lanes: [Vec<Event>; 3],
    /// Keys that wait for the next frame, because what came before them has to be done first: letters for
    /// the page before a Ctrl+F, words and steps before an Escape.
    held: Vec<Event>,
    /// Escape closed the strip and is still down: its repeats are nobody's.
    escape_down: bool,
}

/// What the app says about this frame's keys.
#[derive(Clone, Copy, Default)]
pub struct FindKeys {
    /// A dialog over the page has the keyboard.
    pub covered: bool,
    /// Somebody who may change the file: Ctrl+H opens the Replace part.
    pub can_replace: bool,
    /// F3 means something else to the page just now (a formula is being typed).
    pub page_f3: bool,
    /// Ctrl+H was taken out of the input before, at this place among its events (`emacs_keys`).
    pub ctrl_h: Option<usize>,
}

/// What this frame's keys ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FindAsked {
    /// The strip opened: by Ctrl+F or Ctrl+H (true: start with the selected words), or by F3 (false).
    pub opened: Option<bool>,
    /// So many matches on (minus: back).
    pub step: i32,
    /// The page's Undo, so many times, then its Redo.
    pub undo: usize,
    pub redo: usize,
    /// Escape closed the strip: keys typed after it in this frame are the page's.
    pub handed_over: bool,
}

pub struct FindBarIcons {
    pub up: Option<egui::Image<'static>>,
    pub down: Option<egui::Image<'static>>,
    pub replace: Option<egui::Image<'static>>,
    pub options: Option<egui::Image<'static>>,
    pub close: Option<egui::Image<'static>>,
}

/// What the app gives the strip to show.
pub struct FindBarParts<'a> {
    pub look: &'a Look,
    pub icons: FindBarIcons,
    /// "2 of 6", "Not a valid pattern".
    pub count: &'a str,
    pub can_step: bool,
    pub can_replace: bool,
    /// An option is on: its button is lit, also with the options closed.
    pub option_on: bool,
    /// What the last Replace did, always in full.
    pub said: &'a str,
    /// A quiet second sentence.
    pub note: &'a str,
}

/// What was clicked and typed in the strip.
#[derive(Default)]
pub struct FindBarOut {
    /// Another text in the Find box.
    pub words: bool,
    pub step: i32,
    pub replace: bool,
    pub replace_all: bool,
    /// The parts by name, for the app's targets.
    pub parts: Vec<(&'static str, Rect)>,
}

/// Draws a box of the strip in the options row, with its own keys of this frame.
pub struct FindBoxes<'a> {
    lanes: &'a mut [Vec<Event>; 3],
    wants: Option<usize>,
    changed: [bool; 3],
    drawn: [bool; 3],
}

impl FindBoxes<'_> {
    /// Box `n`, `width` wide; `hint` is its name too.
    pub fn text(&mut self, ui: &mut Ui, look: &Look, n: usize, width: f32, value: &mut String, hint: &str) -> Response {
        let id = find_box_id(n);
        let keys = std::mem::take(&mut self.lanes[n]);
        let mine = self.wants == Some(n);
        if mine || !keys.is_empty() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        // Only its own keys while it is drawn.
        let all = ui.input_mut(|i| {
            let others = i.events.iter().filter(|e| !is_key(e)).cloned().chain(keys).collect();
            std::mem::replace(&mut i.events, others)
        });
        let r = ui
            .allocate_ui(vec2(width, size::FIELD_HEIGHT), |ui| {
                ui.set_width(width);
                framed_field(ui, look, egui::TextEdit::singleline(value), id, text::BODY, hint, radius::FIELD)
            })
            .inner;
        ui.input_mut(|i| i.events = all);
        self.changed[n] |= r.changed();
        self.drawn[n] = true;
        r
    }
}

/// What a keyboard sends (as the grid of Sheets reads it).
fn is_key(e: &Event) -> bool {
    matches!(e, Event::Key { .. } | Event::Text(_) | Event::Paste(_) | Event::Copy | Event::Cut | Event::Ime(_))
}

/// Ctrl+A, for a box.
fn select_all() -> Event {
    Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND | egui::Modifiers::CTRL }
}

fn types(e: &Event) -> bool {
    matches!(e, Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) | Event::Key { key: Key::Backspace | Key::Delete, pressed: true, .. })
}

fn command(m: &egui::Modifiers) -> bool {
    m.ctrl || m.command || m.mac_cmd
}

fn boxed(id: Option<Id>) -> Option<usize> {
    (0..BOX_NAMES.len()).find(|n| id == Some(find_box_id(*n)))
}

impl FindBar {
    /// Opens the strip, or brings the keyboard back to its Find box with the words selected.
    pub fn open(&mut self, replace: bool) {
        if !self.open {
            self.page_undo = false;
        }
        self.open = true;
        self.replace |= replace;
        self.wants = Some(FIND);
        self.select_all = true;
    }

    /// One of the strip's boxes has the keyboard.
    pub fn has_keyboard(&self) -> bool {
        self.open && self.holds.is_some()
    }

    pub fn close(&mut self, ctx: &egui::Context) {
        self.open = false;
        self.let_go(ctx);
        // Words that waited for a box are nobody's now.
        self.held.clear();
        (self.holds, self.wants, self.later) = (None, None, None);
        (self.tabs, self.press) = Default::default();
    }

    fn let_go(&self, ctx: &egui::Context) {
        ctx.memory_mut(|m| {
            (0..BOX_NAMES.len()).for_each(|n| m.surrender_focus(find_box_id(n)));
            if let Some(Place::Button(id)) = self.place(m.focused()) {
                m.surrender_focus(id);
            }
        });
    }

    /// Which part of the strip `id` is.
    fn place(&self, id: Option<Id>) -> Option<Place> {
        let button = |id: Id| self.tabs.0.contains(&Place::Button(id)).then_some(Place::Button(id));
        boxed(id).map(Place::Box).or_else(|| id.and_then(button))
    }

    /// Deals out the keys of this frame. Before [`FindBar::show`], and before the page reads any.
    pub fn keys(&mut self, ui: &Ui, with: FindKeys) -> FindAsked {
        let ctx = ui.ctx();
        let mut asked = FindAsked::default();
        self.lanes = Default::default();
        self.press.clear();
        let held = std::mem::take(&mut self.held);
        self.covered = with.covered || !ctx.memory(|m| m.is_above_modal_layer(ui.layer_id()));
        if self.covered {
            self.holds = None;
            // Not for the dialog's boxes, and not for the page once the dialog is gone.
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    !matches!(e, Event::Key { key: Key::F | Key::H, modifiers: m, .. } if (m.ctrl || m.command || m.mac_cmd) && !m.shift && !m.alt)
                })
            });
            return asked;
        }
        if self.open && std::mem::take(&mut self.select_all) {
            self.lanes[FIND].push(select_all());
        }
        // Right after a box got the keyboard egui still takes Escape and Tab as its own and moves
        // the focus before anybody has seen the key: then the box had it.
        let focused = ctx.memory(|m| m.focused());
        let moved = ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { key: Key::Escape | Key::Tab, pressed: true, .. })));
        let menu = egui::Popup::is_any_open(ctx);
        // A button also had it when an arrow became grey, and when its menu closed: by then the page may have
        // taken the keyboard.
        let closed = std::mem::replace(&mut self.menu, menu) && !menu;
        let lost = self.holds.filter(|h| match h {
            // Escape and Tab in one frame: egui went on to something on the page.
            Place::Box(_) => moved && self.place(focused).is_none(),
            Place::Button(_) => focused.is_none() || closed,
        });
        let mut at = self.place(focused).or(lost).or(self.wants.map(Place::Box)).filter(|_| self.open);
        // The arrows, Tab and Enter in an open menu are egui's; after an Escape the button has the keyboard.
        if menu && focused.is_some() && matches!(at, Some(Place::Button(_))) {
            at = None;
        }
        if let Some(id) = focused.filter(|_| lost.is_some() && moved && self.place(focused).is_none()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        if at.is_some() {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        let replaces = with.can_replace;
        let mut page: Vec<Event> = vec![];
        let mut keyed_page = false;
        let ctrl_h = with.ctrl_h.map(|n| n + held.len());
        let mut events = held;
        events.append(&mut ctx.input_mut(|i| std::mem::take(&mut i.events)));
        let count = events.len();
        let marked = events.into_iter().map(Some).enumerate().flat_map(|(n, e)| {
            let h = (ctrl_h == Some(n)).then_some(None);
            h.into_iter().chain([e])
        });
        // Taken out behind the last event that is left.
        let late = ctrl_h.filter(|n| *n >= count).map(|_| None);
        let ctrl_h_key = Event::Key { key: Key::H, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::CTRL };
        for e in marked.chain(late) {
            if !self.held.is_empty() || !self.press.is_empty() {
                match e {
                    Some(e) if !is_key(&e) => page.push(e),
                    e => self.held.push(e.unwrap_or_else(|| ctrl_h_key.clone())),
                }
                continue;
            }
            let Some(e) = e else {
                if keyed_page {
                    self.held.push(ctrl_h_key.clone());
                    continue;
                }
                self.opened(&mut asked, &mut at, replaces);
                continue;
            };
            if let Event::Key { key, pressed, repeat, modifiers: m, .. } = &e {
                let shifted = command(m) && m.shift && !m.alt;
                let plain = !command(m) && !m.alt;
                let command = command(m) && !m.shift && !m.alt;
                if *key == Key::Escape {
                    if *pressed && *repeat && self.escape_down {
                        continue;
                    }
                    self.escape_down = false;
                }
                match key {
                    // The page has its letters first.
                    Key::F | Key::H | Key::F3 if keyed_page && *pressed && (*key == Key::F3 || command) => {
                        self.held.push(e);
                        continue;
                    }
                    Key::F | Key::H if command => {
                        if *pressed && !*repeat {
                            self.opened(&mut asked, &mut at, *key == Key::H && replaces);
                        }
                        continue;
                    }
                    Key::F3 if plain && !(with.page_f3 && at.is_none()) => {
                        if *pressed {
                            if !self.open {
                                self.opened(&mut asked, &mut at, false);
                                asked.opened = Some(false);
                            }
                            asked.step += if m.shift { -1 } else { 1 };
                        }
                        continue;
                    }
                    _ => {}
                }
                if let (Some(place), true) = (at, *pressed) {
                    // What came before it in this frame is done first.
                    let after = asked != FindAsked::default() || self.lanes.iter().any(|l| !l.is_empty());
                    match key {
                        Key::Enter | Key::Space if matches!(place, Place::Button(_)) => {
                            if after {
                                self.held.push(e);
                            } else if !*repeat {
                                self.press.push(e);
                            }
                            continue;
                        }
                        Key::Enter => {
                            if !menu {
                                asked.step += if m.shift { -1 } else { 1 };
                            }
                            continue;
                        }
                        Key::Tab => {
                            match self.next(place, m.shift, replaces) {
                                Some(next) => at = Some(next),
                                // Not drawn yet.
                                None => self.held.push(e),
                            }
                            continue;
                        }
                        // An open menu closes first.
                        Key::Escape if menu => {
                            page.push(e);
                            continue;
                        }
                        Key::Escape if after => {
                            self.held.push(e);
                            continue;
                        }
                        Key::Escape => {
                            (self.open, self.escape_down, asked.handed_over) = (false, true, true);
                            at = None;
                            continue;
                        }
                        Key::Z if command && self.page_undo => {
                            if asked.redo > 0 {
                                self.held.push(e)
                            } else {
                                asked.undo += 1
                            }
                            continue;
                        }
                        Key::Y | Key::Z if self.page_undo && (if *key == Key::Y { command } else { shifted }) => {
                            asked.redo += 1;
                            continue;
                        }
                        _ => {}
                    }
                }
            }
            match at {
                Some(Place::Box(n)) if is_key(&e) => {
                    if types(&e) {
                        // The step first: typing goes on from where that went.
                        if n != WITH && asked.step != 0 {
                            self.held.push(e);
                            continue;
                        }
                        self.page_undo = false;
                    }
                    self.lanes[n].push(e);
                }
                // Letters on a button are nobody's.
                Some(Place::Button(_)) if is_key(&e) => {}
                _ => {
                    keyed_page |= is_key(&e) && !matches!(e, Event::Key { pressed: false, .. });
                    page.push(e);
                }
            }
        }
        ctx.input_mut(|i| i.events = page);
        self.later = None;
        if !self.held.is_empty() {
            ctx.request_repaint();
        }
        if !self.open {
            self.lanes = Default::default();
            if asked.handed_over {
                // What waits was typed after the Escape.
                let held = std::mem::take(&mut self.held);
                self.close(ctx);
                self.held = held;
            }
            return asked;
        }
        asked.handed_over = false;
        match at {
            Some(Place::Box(n)) => self.wants = Some(n),
            Some(Place::Button(id)) => {
                self.wants = None;
                ctx.memory_mut(|m| m.request_focus(id));
            }
            None => {}
        }
        self.goes_to = at;
        asked
    }

    fn opened(&mut self, asked: &mut FindAsked, at: &mut Option<Place>, replace: bool) {
        if !self.open {
            asked.opened = Some(true);
        }
        self.open(replace);
        // Among the letters typed before and after it.
        self.select_all = false;
        self.lanes[FIND].push(select_all());
        *at = Some(Place::Box(FIND));
    }

    /// Tab: the next box or button, round and round. None: that isn't known before the strip is drawn.
    fn next(&self, from: Place, back: bool, can_replace: bool) -> Option<Place> {
        let replace = self.replace && can_replace;
        match (from, back) {
            (Place::Box(FIND), false) if replace => return Some(Place::Box(WITH)),
            (Place::Box(WITH), true) => return Some(Place::Box(FIND)),
            _ => {}
        }
        let (tabs, with) = &self.tabs;
        if tabs.is_empty() || *with != replace {
            return None;
        }
        let i = tabs.iter().position(|p| *p == from).unwrap_or(0);
        let step = if back { tabs.len() - 1 } else { 1 };
        tabs.get((i + step) % tabs.len()).copied()
    }

    /// Everything in the strip that can have the keyboard, in the order it was drawn, but "Replace with" and
    /// its two buttons right after Find: a word, Tab, the other word.
    fn note_tabs(&mut self, ctx: &egui::Context, layer: egui::LayerId, strip: Rect, replace: bool) {
        let mut tabs: Vec<Place> = ctx.viewport(|v| {
            let there = v.this_pass.widgets.get_layer(layer);
            let there = there.filter(|w| w.enabled && w.sense.is_focusable() && strip.contains(w.rect.center()));
            there.map(|w| boxed(Some(w.id)).map_or(Place::Button(w.id), Place::Box)).collect()
        });
        if let Some(i) = tabs.iter().position(|p| *p == Place::Box(WITH)) {
            let to = (i + 3).min(tabs.len());
            tabs[1..to].rotate_left(i - 1);
        }
        self.tabs = (tabs, replace);
    }

    /// Draws the strip. `options` draws the second row: the app's own, with [`FindBoxes::text`] for a box in it.
    pub fn show(&mut self, ui: &mut Ui, parts: FindBarParts<'_>, options: impl FnOnce(&mut Ui, &mut FindBoxes<'_>)) -> FindBarOut {
        let ctx = ui.ctx().clone();
        let look = parts.look;
        let mut out = FindBarOut::default();
        let covered = self.covered;
        let (down, up, pos) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_released(), i.pointer.interact_pos()));
        // A click may be on another box: the one that has the keyboard doesn't ask for it again.
        let focused = ctx.memory(|m| m.focused());
        let has = boxed(focused);
        let had = self.goes_to.or(self.place(focused));
        let wants = self.wants.take().filter(|n| !covered && !((down || up) && has == Some(*n)));
        let mut lanes = std::mem::take(&mut self.lanes);
        let mut boxes = FindBoxes { lanes: &mut lanes, wants, changed: [false; 3], drawn: [false; 3] };
        let mut close = false;
        // For the button that has the keyboard; the page never sees it.
        let press = std::mem::take(&mut self.press);
        ctx.input_mut(|i| i.events.extend(press.iter().cloned()));
        let replace = self.replace && parts.can_replace;
        let frame = Frame::NONE.fill(look.card).inner_margin(Margin::symmetric(space::L as i8, 6));
        let panel = egui::Panel::top(Id::unique("starbase_find_bar_panel")).show_separator_line(true).frame(frame).show(ui, |ui| {
            // Only its typeface: with its spacing the round buttons are oval.
            let spacing = ui.spacing().clone();
            shared_style(ui);
            *ui.spacing_mut() = spacing;
            ui.spacing_mut().item_spacing = vec2(space::S, space::S);
            let whole = ui.available_width();
            ui.horizontal_top(|ui| {
                let room = whole - size::BUTTON_HEIGHT - space::S;
                ui.allocate_ui(vec2(room, size::BUTTON_HEIGHT), |ui| {
                    ui.set_width(room);
                    ui.vertical(|ui| self.first_row(ui, &parts, &mut boxes, &mut out));
                });
                // Level with the first row, also when that has wrapped.
                let (_, r) = ui.allocate_space(vec2(size::BUTTON_HEIGHT, size::BUTTON_HEIGHT));
                let level = out.parts.iter().find(|(n, _)| *n == "find:next").map_or(r.center().y, |(_, b)| b.center().y);
                let at = egui::Rect::from_center_size(egui::pos2(r.center().x, level), r.size());
                let r = icon_toggle(&mut ui.new_child(egui::UiBuilder::new().max_rect(at)), look, parts.icons.close.clone(), "Close (Esc)", false);
                out.parts.push(("find:close", r.rect));
                close = r.clicked();
            });
            if self.options {
                ui.horizontal_wrapped(|ui| {
                    ui.set_min_height(size::BUTTON_HEIGHT);
                    ui.spacing_mut().item_spacing.x = space::L;
                    options(ui, &mut boxes);
                });
            }
        });
        if !press.is_empty() {
            ctx.input_mut(|i| i.events.retain(|e| !press.contains(e)));
        }
        self.note_tabs(&ctx, ui.layer_id(), panel.response.rect, replace);
        out.words = boxes.changed[FIND];
        self.own = boxes.drawn[OWN];
        if boxes.changed.contains(&true) {
            self.page_undo = false;
        }
        // Another box may have had keys of this frame too, and a box lets go when a click comes up beside it (the
        // menu row that opened the strip): the wanted one keeps the keyboard.
        if let Some(n) = wants {
            ctx.memory_mut(|m| m.request_focus(find_box_id(n)));
        }
        if let Some(Place::Button(id)) = self.goes_to.take().filter(|p| !covered && self.tabs.0.contains(p)) {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        // A click on the strip beside a box, or in its menu, is no click on the page: the keyboard goes
        // back to the box. egui takes it away as the button comes up.
        if down {
            let in_menu = self.holds.is_some() && egui::Popup::is_any_open(&ctx);
            self.pressed = !covered && (in_menu || pos.is_some_and(|p| panel.response.rect.contains(p)));
            // The message bar leaves the keyboard where it is: Undo or "My dictionary" there, and typing goes on here.
            if !self.pressed && !beside_text::at_work(&ctx) {
                self.let_go(&ctx);
                self.holds = None;
            }
        }
        if (down || up) && self.pressed && boxed(ctx.memory(|m| m.focused())).is_none() {
            self.wants = Some(self.last_box(parts.can_replace));
        }
        // The button that had it has turned grey or is gone (an arrow, when there is nothing to step to).
        if !covered && !(down && !self.pressed) && had.is_some_and(|p| matches!(p, Place::Button(_)) && !self.tabs.0.contains(&p)) {
            self.wants = Some(FIND);
        }
        if let Some(n) = self.wants.take() {
            let typed_on_page = ctx.input(|i| i.events.iter().any(is_key));
            if typed_on_page {
                self.later = Some(n);
            } else {
                ctx.memory_mut(|m| m.request_focus(find_box_id(n)));
            }
        }
        if close {
            self.close(&ctx);
        }
        self.note_holder(&ctx);
        out
    }

    /// After the page was drawn: the keyboard for a box that waited for the page's own keys.
    pub fn after_page(&mut self, ctx: &egui::Context) {
        if let Some(n) = self.later.take()
            && self.open
        {
            ctx.memory_mut(|m| m.request_focus(find_box_id(n)));
            self.note_holder(ctx);
        }
    }

    fn note_holder(&mut self, ctx: &egui::Context) {
        // Something in a menu that was opened from the strip: the strip has it back once the menu is closed.
        let menu = self.menu || egui::Popup::is_any_open(ctx);
        self.holds = self.place(ctx.memory(|m| m.focused())).or(self.holds.filter(|h| menu && matches!(h, Place::Button(_))));
        if let Some(Place::Box(n)) = self.holds {
            self.last = n;
        }
    }

    fn last_box(&self, can_replace: bool) -> usize {
        match self.last {
            WITH if !(self.replace && can_replace) => FIND,
            OWN if !(self.options && self.own) => FIND,
            n => n,
        }
    }

    fn first_row(&mut self, ui: &mut Ui, parts: &FindBarParts<'_>, boxes: &mut FindBoxes<'_>, out: &mut FindBarOut) {
        let mut below = false;
        let look = parts.look;
        ui.horizontal_wrapped(|ui| {
            let r = boxes.text(ui, look, FIND, BOX_WIDTH, &mut self.find, "Find");
            out.parts.push(("find:box", r.rect));
            let width = ui.painter().layout_no_wrap(parts.count.to_string(), ui_font(ui.style(), text::BODY), look.dim).size().x;
            // A longer count takes a whole step more, for the same reason.
            let room = COUNT_WIDTH.max((width / 40.0).ceil() * 40.0);
            ui.add_space(room - width);
            let style = FindStepLook {
                button: vec2(size::BUTTON_HEIGHT, size::BUTTON_HEIGHT),
                icon: size::ICON,
                radius: radius::BUTTON,
                text_size: text::BODY,
                spread: false,
            };
            ui.spacing_mut().item_spacing.x = space::XS;
            let step = find_step_row(ui, look, style, parts.count, parts.can_step, [parts.icons.up.clone(), parts.icons.down.clone()], MATCH_TIPS);
            out.parts.extend([("find:prev", step.prev.rect), ("find:next", step.next.rect)]);
            out.step = step.step.unwrap_or(0) as i32;
            if parts.can_replace {
                let r = icon_toggle(ui, look, parts.icons.replace.clone(), "Replace (Ctrl+H)", self.replace);
                out.parts.push(("find:open-replace", r.rect));
                self.replace ^= r.clicked();
            }
            let r = icon_toggle(ui, look, parts.icons.options.clone(), "Options", self.options || parts.option_on);
            out.parts.push(("find:options", r.rect));
            self.options ^= r.clicked();
            ui.spacing_mut().item_spacing.x = space::S;
            if self.replace && parts.can_replace {
                let (one, all) = (secondary_button(look, "Replace"), secondary_button(look, "Replace all"));
                let need = space::S + BOX_WIDTH + one.width(ui) + all.width(ui) + 3.0 * space::S;
                if ui.available_size_before_wrap().x < need {
                    ui.end_row();
                } else {
                    ui.add_space(space::S);
                }
                let r = boxes.text(ui, look, WITH, BOX_WIDTH, &mut self.with, "Replace with");
                out.parts.push(("find:with", r.rect));
                let r = ui.add(one);
                out.parts.push(("find:replace", r.rect));
                out.replace = r.clicked();
                let r = ui.add(all);
                out.parts.push(("find:all", r.rect));
                // The second press of a double click would do it all again: "a" to "aa" to "aaaa".
                out.replace_all = r.clicked() && !r.double_clicked() && !r.triple_clicked();
            }
            let texts = [(parts.said, look.text), (parts.note, look.dim)];
            let texts: Vec<_> = texts.into_iter().filter(|(t, _)| !t.is_empty()).collect();
            let font = ui_font(ui.style(), text::BODY);
            let wide: f32 = texts.iter().map(|(t, _)| ui.painter().layout_no_wrap(t.to_string(), font.clone(), look.text).size().x + space::L).sum();
            let here = wide <= ui.available_size_before_wrap().x;
            if here && wide > 0.0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = space::L;
                    for (t, colour) in texts.iter().rev() {
                        ui.add(egui::Label::new(RichText::new(*t).size(text::BODY).color(*colour)).extend());
                    }
                });
            } else if wide > 0.0 {
                below = true;
            }
        });
        // What doesn't fit beside the buttons stands under them, in full.
        if below {
            for (t, colour) in [(parts.said, look.text), (parts.note, look.dim)] {
                if !t.is_empty() {
                    ui.add(egui::Label::new(RichText::new(t).size(text::BODY).color(colour)).wrap());
                }
            }
        }
    }
}

/// A square icon button, lit while `on`.
fn icon_toggle(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'static>>, tip: &str, on: bool) -> Response {
    let b = match icon {
        Some(img) => egui::Button::image(img.fit_to_exact_size(vec2(size::ICON, size::ICON))),
        None => egui::Button::new(RichText::new(tip).size(text::BODY)),
    };
    let fill = if on { look.selected } else { Color32::TRANSPARENT };
    let b = b.frame_when_inactive(on).corner_radius(CornerRadius::same(radius::BUTTON));
    let b = if on { b.fill(fill) } else { b };
    let r = ui.add(b.min_size(vec2(size::BUTTON_HEIGHT, size::BUTTON_HEIGHT))).on_hover_text(tip);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    r
}

#[cfg(test)]
#[path = "find_bar_tests.rs"]
mod tests;
