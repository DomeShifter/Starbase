//! The character picker (card 626): one panel beside the text to find a character and put it in,
//! while one can go on typing. It takes its list ([`Library`]), the recent ones, the look and a
//! painter for one tile from the app, and answers what to do ([`Answer`]); it knows nothing of the
//! app's document. It has two halves, emoji (card 625) and special characters: each opens by
//! itself, and the search looks in both.
//!
//! The keyboard is either the search box's or the page's. The page gets it with a click on a
//! character, and what was typed after that click in the same frame goes to the page too: the
//! picker runs before the page reads its keys, and takes out of the frame's events what is not
//! the page's. In the list the search box keeps egui's focus (so letters go on into the search)
//! and the arrow keys are taken here.
#[cfg(test)]
mod emoji_tests;
mod halves;
mod library;
mod place;
#[cfg(test)]
mod tests;

use egui::{Color32, Context, CornerRadius, Event, Id, Key, Rect, Sense, Stroke, Ui, pos2, vec2};

pub use halves::Pictures;
pub use library::{Entry, Half, Library, RECENT, Tab, code, emoji, special_characters, typed_code};
pub use place::{HEIGHT, LEAST_HEIGHT, WIDTH, covers, inside, place};

use super::{Look, close_button, focus_ring, search_field_painted, set_scroll_bars, shared_style, ui_font, view_bar};
use crate::current::{radius, size, space, text};

/// Characters in one row, and the side of a tile.
pub const PER_ROW: usize = 9;
pub const TILE: f32 = 40.0;
/// The size a character and an emoji are drawn at in their tiles.
pub const GLYPH: f32 = 21.0;
pub const EMOJI_GLYPH: f32 = 26.0;
const HEADING: f32 = 28.0;
const UNSEEN: f32 = 44.0;
const TABS: f32 = 36.0;
const PREVIEW: f32 = 48.0;
const TOP: f32 = 56.0;
const SALT: &str = "character_picker";
/// A character typed by its code that is not in the list.
const TYPED: u32 = u32::MAX;
/// Added to an emoji's place in its library, so that one number names anything in the list.
const EMOJI: u32 = 1 << 24;
/// Rows drawn before they come into view.
const AHEAD: usize = 3;

fn item(half: Half, place: u32) -> u32 {
    if half == Half::Emoji { place + EMOJI } else { place }
}

fn half_of(item: u32) -> Half {
    if item != TYPED && item >= EMOJI { Half::Emoji } else { Half::Characters }
}

/// What the app must do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Put this in at the caret. The panel closed itself when it was picked with Enter.
    Insert(String, Half),
    /// The skin tone that was chosen (0 = yellow, then 1 to 5, light to dark): keep it.
    Tone(u8),
    /// Fetch the pictures of the emoji again.
    Retry,
    /// The page's own Undo and Redo, asked for with the keyboard in the search box.
    Undo,
    Redo,
}

/// Draws one character: where, of which half, the text, its size and colour.
pub type Paint<'a> = dyn FnMut(&Ui, Rect, Half, &str, f32, Color32) + 'a;

/// Everything the picker needs from the app for one frame.
pub struct Host<'a> {
    pub look: &'a Look,
    /// Nothing found, and a typed code the fonts have nothing for.
    pub nothing: &'a str,
    pub no_font: &'a str,
    /// Last used first: the emoji, then the characters.
    pub recent: [&'a [String]; 2],
    /// The skin tone of all emoji that have one, as in [`Answer::Tone`].
    pub tone: u8,
    pub pictures: Pictures,
    /// Another number whenever `can_draw` may answer differently (a font arrived, the text's font changed).
    pub epoch: u64,
    /// Whether the page can draw this character. What it can't is never offered. Not asked for emoji.
    pub can_draw: &'a dyn Fn(&str) -> bool,
    /// Draws a character in the middle of the rect, at this size and colour (an emoji has its own colours).
    /// `Rect::NOTHING`: nothing to draw now, but it comes into view soon.
    pub paint: &'a mut Paint<'a>,
    /// The keys that put an unseen character in without the panel.
    pub shortcut: &'a dyn Fn(&str) -> Option<&'static str>,
    /// The caret on the screen (`None` = scrolled out of view), and the page's part of the window.
    pub caret: Option<Rect>,
    pub page: Rect,
    /// Whether Escape typed in the page is the picker's (no menu or dialog is open over it).
    pub escape: bool,
    /// There is no place to put a character now, and what the bar says when one is picked.
    pub no_place: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Keyboard {
    #[default]
    Page,
    Box,
    /// The box still has egui's focus; the arrows walk through the list.
    List,
}

/// What goes into the text, and the half it is from.
type Pick = (String, Half);

/// One place in the list: the same character can be in Recent and in its tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cell {
    part: usize,
    item: u32,
}

#[derive(Clone, Debug)]
struct Row {
    y: f32,
    h: f32,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    /// `true`: with "Show all" at the right.
    Heading(&'static str, bool),
    /// Cells from .. to, side by side.
    Tiles(usize, usize),
    /// One cell with its name and use.
    Unseen(usize),
}

/// The list as it is laid out now.
#[derive(Default)]
struct List {
    /// What it was made from: the query, the epoch, the open half and whether all of the other half is shown.
    of: Option<(String, u64, Half, bool)>,
    cells: Vec<Cell>,
    rows: Vec<Row>,
    /// Where each part (Recent, then the tabs) begins.
    parts: Vec<f32>,
    height: f32,
}

/// The first event of a frame that ends the panel's say over the keyboard.
enum Cut {
    Enter { stay: bool },
    Click(u32),
    Escape,
}

#[derive(Default)]
pub struct Picker {
    open: bool,
    half: Half,
    /// The search shows everything it found in the other half.
    all: bool,
    /// The six skins are shown.
    tones: bool,
    /// What was asked for with the pointer while this frame was drawn.
    asked: Vec<Answer>,
    /// Just opened: egui draws a new area once without showing it, to measure it, and gives nothing
    /// in it the keyboard. What is typed in that pass waits for the next one.
    unmeasured: bool,
    /// [`Self::hold`] already dropped the key that opened it.
    held: bool,
    fresh: bool,
    keyboard: Keyboard,
    query: String,
    /// Something was typed in the box since the last pick: Ctrl+Z is the box's.
    typed: bool,
    /// Picks made with the keyboard staying in the box, and how many of them were taken back:
    /// only those are the box's to undo and redo.
    picks: usize,
    undone: usize,
    /// Shown in the bar: the last pick had no place to go. Until the next key or press.
    refused: Option<&'static str>,
    /// Recent as it was when the panel opened, so that nothing moves under the pointer.
    recent: [Vec<u32>; 2],
    often: bool,
    list: List,
    mark: Option<Cell>,
    /// What the pointer is on, while it was moved later than the keys.
    over: Option<u32>,
    /// Kept in the bar after the pointer has left.
    shown: Option<u32>,
    extra: Option<Entry>,
    rect: Option<Rect>,
    offset: f32,
    /// The words about the pictures stood under the list since it opened: when they go, their room stays at its end.
    told: bool,
    jump: Option<f32>,
    reveal: bool,
    /// The tab that was clicked, at the place the list then had.
    chosen_tab: Option<(usize, f32)>,
    tiles: Vec<(Id, u32, Rect)>,
    /// Typed after a pick, for the box: read in the next frame.
    carry: Vec<Event>,
    /// A click on a character with letters typed before it in the same frame: those go in first.
    waiting: Option<(Pick, Vec<Event>)>,
    /// Enter is still down from the pick: its repeats are nobody's.
    enter_down: bool,
}

/// An arrow key; `enter`: it came from the box, so it goes onto the first character.
#[derive(Clone, Copy)]
struct Step {
    key: Key,
    enter: bool,
}

/// What a frame's events say: is this one typing into the box?
fn edits(e: &Event) -> bool {
    match e {
        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) => true,
        Event::Key { key: Key::Backspace | Key::Delete, pressed, .. } => *pressed,
        _ => false,
    }
}

fn arrow(e: &Event) -> Option<Key> {
    match e {
        Event::Key { key: k @ (Key::ArrowDown | Key::ArrowUp | Key::ArrowLeft | Key::ArrowRight), pressed: true, modifiers, .. }
            if modifiers.is_none() =>
        {
            Some(*k)
        }
        _ => None,
    }
}

/// Whether the pointer is on the panel, with nothing over it.
pub fn on_panel(ctx: &Context) -> bool {
    let panel = egui::LayerId::new(egui::Order::Foreground, Id::unique("starbase_character_picker_area"));
    ctx.pointer_interact_pos().is_some_and(|at| ctx.layer_id_at(at) == Some(panel))
}

/// Whether the pointer is on the panel beside its search box. A press there is part of the typing in
/// another text box, so that box must not end or let go of the keyboard.
pub fn beside_search(ctx: &Context) -> bool {
    let in_search = |at| ctx.read_response(Picker::box_id()).is_some_and(|r| r.rect.contains(at));
    on_panel(ctx) && !ctx.pointer_interact_pos().is_some_and(in_search)
}

impl Picker {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Where it is on the screen, while open.
    pub fn rect(&self) -> Option<Rect> {
        self.rect.filter(|_| self.open)
    }

    /// Whether the search box has the keyboard (the page must not read keys then).
    pub fn has_keyboard(&self) -> bool {
        self.open && self.keyboard != Keyboard::Page
    }

    /// Opens this half with the keyboard in the search box; open already: goes there again.
    pub fn open(&mut self, half: Half) {
        let rect = self.rect();
        *self = Picker {
            open: true,
            half,
            unmeasured: true,
            fresh: true,
            keyboard: Keyboard::Box,
            rect,
            enter_down: self.enter_down,
            ..Picker::default()
        };
    }

    /// After [`Self::open`] in a frame that is already past [`Self::show`]: what is typed from here
    /// on is the search's.
    pub fn hold(&mut self, ctx: &Context) {
        self.drop_opening_key(ctx);
        self.held = true;
        self.carry = ctx.input_mut(|i| std::mem::take(&mut i.events));
        ctx.request_repaint();
    }

    /// The app gave the keyboard to another text box for this frame, to put a character in there:
    /// the search box has it again from the next frame on.
    pub fn take_back(&mut self, ctx: &Context) {
        self.fresh = true;
        ctx.request_repaint();
    }

    pub fn close(&mut self) {
        *self = Picker { enter_down: self.enter_down, ..Picker::default() };
    }

    /// For the test hook and the tests: the search text, the marked character and the finds.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// What the bar says when there is no place for the character.
    pub fn refusal(&self) -> Option<&'static str> {
        self.refused
    }

    pub fn half(&self) -> Half {
        self.half
    }

    /// Whether there are emoji in the list, so that their pictures are needed: also in the other half's search.
    pub fn shows_emoji(&self) -> bool {
        self.open && (self.half == Half::Emoji || self.list.cells.iter().any(|c| half_of(c.item) == Half::Emoji))
    }

    pub fn marked(&self) -> Option<&'static str> {
        self.mark.and_then(|m| self.entry(m.item)).map(|e| e.text)
    }

    pub fn listed(&self) -> Vec<&'static str> {
        self.list.cells.iter().filter_map(|c| self.entry(c.item)).map(|e| e.text).collect()
    }

    /// The characters on the screen and where they were drawn.
    pub fn tiles(&self) -> Vec<(&'static str, Rect)> {
        self.tiles.iter().filter_map(|(_, i, r)| Some((self.entry(*i)?.text, *r))).collect()
    }

    fn entry(&self, item: u32) -> Option<Entry> {
        if item == TYPED { self.extra } else { half_of(item).library().entries.get((item % EMOJI) as usize).copied() }
    }

    /// What goes into the text for `item`, and its half.
    fn picked(&self, item: u32, h: &Host<'_>) -> Option<Pick> {
        Some((self.entry(item)?.toned(h.tone).into_owned(), half_of(item)))
    }

    /// Every frame, also while closed, before anything reads keys: a held Enter picks once and
    /// then types nothing into the page.
    pub fn before(&mut self, ctx: &Context) {
        if !self.enter_down {
            return;
        }
        ctx.input_mut(|i| {
            let mut held = true;
            i.events.retain(|e| match e {
                Event::Key { key: Key::Enter, pressed, repeat, .. } => {
                    let echo = held && *pressed && *repeat;
                    held &= *pressed && *repeat;
                    !echo
                }
                _ => true,
            });
            self.enter_down = held && i.keys_down.contains(&Key::Enter);
        });
    }

    /// Draws the panel and reads its keys. Call it before the page reads its own; afterwards
    /// [`Self::has_keyboard`] says whose the rest of the keys are.
    pub fn show(&mut self, ctx: &Context, h: Host<'_>) -> Vec<Answer> {
        if !self.open {
            return Vec::new();
        }
        let mut out = self.run(ctx, h);
        out.append(&mut self.asked);
        out
    }

    fn run(&mut self, ctx: &Context, mut h: Host<'_>) -> Vec<Answer> {
        let mut out = Vec::new();
        let tab = |e: &Event| matches!(e, Event::Key { key: Key::Tab, pressed: true, .. });
        if self.keyboard != Keyboard::Page && ctx.input(|i| i.events.iter().any(tab)) {
            // Tab is the panel's here ([`Self::take_arrows`]): egui moves the keyboard nowhere.
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        if let Some((t, late)) = self.waiting.take() {
            ctx.input_mut(|i| i.events.splice(0..0, late).for_each(drop));
            self.leave_to_page(ctx);
            self.answer(&h, Some(t), &mut out);
        } else if ctx.input(|i| i.pointer.any_pressed() || i.events.iter().any(|e| edits(e) || matches!(e, Event::Key { pressed: true, .. }))) {
            self.refused = None;
        }
        if std::mem::take(&mut self.unmeasured) {
            self.recent_now(&h);
            if !std::mem::take(&mut self.held) {
                self.drop_opening_key(ctx);
            }
            self.carry.extend(ctx.input_mut(|i| std::mem::take(&mut i.events)));
            self.draw(ctx, &mut h, Vec::new());
            ctx.request_repaint();
            return out;
        }
        if !self.carry.is_empty() {
            let late = std::mem::take(&mut self.carry);
            ctx.input_mut(|i| i.events.splice(0..0, late).for_each(drop));
        }
        // egui refuses the keyboard while a window over everything is closing (the search of the menus
        // that chose this panel): asked for again until the box has it, or somebody clicks.
        let fresh = self.fresh;
        self.fresh &= ctx.memory(|m| m.focused()) != Some(Self::box_id()) && !ctx.input(|i| i.pointer.any_pressed());
        self.whose_keyboard(ctx, fresh);
        let cut = self.cut(ctx, h.escape);
        let (cut, late) = match cut {
            Some((at, cut)) => {
                let late = ctx.input_mut(|i| i.events.split_off(at + 1));
                (Some(cut), late)
            }
            None => (None, Vec::new()),
        };
        // Letters typed in the page before the click belong before the character.
        if let Some(Cut::Click(item)) = cut
            && self.keyboard == Keyboard::Page
            && ctx.input(|i| i.events.iter().any(|e| edits(e) || matches!(e, Event::Key { pressed: true, .. })))
        {
            self.waiting = self.picked(item, &h).map(|p| (p, late));
            ctx.request_repaint();
            self.draw(ctx, &mut h, Vec::new());
            return out;
        }
        if matches!(cut, Some(Cut::Escape)) && std::mem::take(&mut self.tones) {
            // The first Escape is the skin tones'; it is used up, the rest of the keys are not.
            ctx.input_mut(|i| {
                i.events.pop();
                i.events.extend(late);
            });
            ctx.request_repaint();
            self.draw(ctx, &mut h, Vec::new());
            return out;
        }
        if matches!(cut, Some(Cut::Escape)) {
            if self.keyboard == Keyboard::Page || self.query.is_empty() {
                let from_page = self.keyboard == Keyboard::Page;
                ctx.input_mut(|i| {
                    // What was typed in the page before Escape stays the page's; the Escape itself is used up.
                    i.events.pop();
                    i.events.truncate(if from_page { usize::MAX } else { 0 });
                    i.events.extend(late);
                });
                self.close();
                self.leave_to_page(ctx);
                return out;
            }
            // The first Escape empties the search; what follows it is typed into the empty box.
            self.query.clear();
            self.keyboard = Keyboard::Box;
            ctx.input_mut(|i| i.events = late);
            self.draw(ctx, &mut h, Vec::new());
            return out;
        }
        let mut steps = Vec::new();
        if self.keyboard != Keyboard::Page {
            self.page_undo(ctx, &mut out);
            steps = self.take_arrows(ctx);
            if matches!(cut, Some(Cut::Enter { .. })) {
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { key: Key::Enter, .. })));
            }
        }
        self.draw(ctx, &mut h, steps);
        match cut {
            Some(Cut::Click(item)) => {
                let text = self.picked(item, &h);
                if self.answer(&h, text, &mut out) {
                    self.leave_to_page(ctx);
                }
                ctx.input_mut(|i| i.events = late);
            }
            Some(Cut::Enter { stay }) => {
                self.enter_down = true;
                let picked = self.mark.and_then(|m| self.picked(m.item, &h));
                if picked.is_some() && self.answer(&h, picked, &mut out) {
                    if stay {
                        self.picks += 1;
                        self.undone = 0;
                        self.keyboard = Keyboard::Box;
                        self.select_query(ctx);
                        self.carry = late;
                        // The search has read its keys: nobody else gets them.
                        ctx.input_mut(|i| i.events.clear());
                    } else {
                        self.close();
                        self.leave_to_page(ctx);
                        ctx.input_mut(|i| i.events = late);
                    }
                } else {
                    self.carry = late;
                }
                if !self.carry.is_empty() {
                    ctx.request_repaint();
                }
            }
            _ => {}
        }
        out
    }

    /// A character was picked: answers it, or says in the bar that there is no place for it.
    fn answer(&mut self, h: &Host<'_>, text: Option<Pick>, out: &mut Vec<Answer>) -> bool {
        self.refused = h.no_place.filter(|_| text.is_some());
        if self.refused.is_some() {
            return false;
        }
        self.typed = false;
        out.extend(text.map(|(t, half)| Answer::Insert(t, half)));
        true
    }

    /// The search box, for an app that asks which text box has the keyboard.
    pub fn box_id() -> Id {
        Id::unique("starbase_character_picker").with(("starbase_search", SALT))
    }

    /// The page has the keyboard from here on (the app gives its page the focus).
    fn leave_to_page(&mut self, ctx: &Context) {
        self.keyboard = Keyboard::Page;
        self.mark = None;
        (self.picks, self.undone) = (0, 0);
        ctx.memory_mut(|m| m.surrender_focus(Self::box_id()));
    }

    fn select_query(&self, ctx: &Context) {
        if let Some(mut st) = egui::TextEdit::load_state(ctx, Self::box_id()) {
            st.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(&self.query)));
            st.store(ctx, Self::box_id());
        }
    }

    fn recent_now(&mut self, h: &Host<'_>) {
        self.recent = Half::ALL.map(|half| {
            let mut found: Vec<u32> = Vec::new();
            for i in h.recent[half as usize].iter().filter_map(|t| half.library().find(t)) {
                if !found.contains(&i) && found.len() < RECENT {
                    found.push(i);
                }
            }
            found
        });
        self.often = self.recent[self.half as usize].is_empty();
    }

    /// The Enter or Space that chose the menu row is not typed into the search.
    fn drop_opening_key(&mut self, ctx: &Context) {
        ctx.input_mut(|i| {
            if let Some(at) = i.events.iter().position(|e| matches!(e, Event::Key { key: Key::Enter | Key::Space, pressed: true, .. })) {
                i.events.drain(..=at);
                if i.events.first().is_some_and(|e| matches!(e, Event::Text(t) if t.trim().is_empty())) {
                    i.events.remove(0);
                }
            }
            self.enter_down |= i.keys_down.contains(&Key::Enter);
        });
    }

    fn whose_keyboard(&mut self, ctx: &Context, fresh: bool) {
        if self.keyboard == Keyboard::Page {
            return;
        }
        // egui lets go of the box at Escape; anything else that has the focus was clicked.
        let escaped = ctx.input(|i| i.key_pressed(Key::Escape));
        if !fresh && !escaped && ctx.memory(|m| m.focused()) != Some(Self::box_id()) {
            self.keyboard = Keyboard::Page;
            self.mark = None;
            (self.picks, self.undone) = (0, 0);
            return;
        }
        ctx.memory_mut(|m| m.request_focus(Self::box_id()));
    }

    /// The first pick or Escape among this frame's events. A repeat of a held Enter is no pick.
    fn cut(&mut self, ctx: &Context, escape: bool) -> Option<(usize, Cut)> {
        let clicked = self.tiles.iter().find(|t| ctx.read_response(t.0).is_some_and(|r| r.clicked())).map(|t| t.1);
        let in_box = self.keyboard != Keyboard::Page;
        ctx.input_mut(|i| {
            if in_box {
                i.events.retain(|e| !matches!(e, Event::Key { key: Key::Enter, pressed: true, repeat: true, .. }));
            }
            i.events.iter().enumerate().find_map(|(at, e)| {
                let cut = match e {
                    Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if in_box && !modifiers.command && !modifiers.alt => {
                        Cut::Enter { stay: modifiers.shift }
                    }
                    Event::Key { key: Key::Escape, pressed: true, modifiers, .. } if escape && modifiers.is_none() => Cut::Escape,
                    Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. } => Cut::Click(clicked?),
                    _ => return None,
                };
                Some((at, cut))
            })
        })
    }

    /// Ctrl+Z with nothing typed in the box since the last pick takes that pick back, and Ctrl+Y puts
    /// it in again. What was typed in the page before is never the box's to undo.
    fn page_undo(&mut self, ctx: &Context, out: &mut Vec<Answer>) {
        if self.typed || ctx.input(|i| i.events.iter().any(edits)) {
            return;
        }
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                let Event::Key { key: key @ (Key::Z | Key::Y), pressed: true, modifiers, .. } = e else { return true };
                if !modifiers.command || modifiers.alt {
                    return true;
                }
                if *key == Key::Y || modifiers.shift {
                    if self.undone > 0 {
                        (self.picks, self.undone) = (self.picks + 1, self.undone - 1);
                        out.push(Answer::Redo);
                    }
                } else if self.picks > 0 {
                    (self.picks, self.undone) = (self.picks - 1, self.undone + 1);
                    out.push(Answer::Undo);
                }
                false
            });
        });
    }

    /// Takes the arrow keys that walk through the list out of the frame, in order. Left and right
    /// move the text cursor while one is in the box; typing goes back to the box. Tab goes from the
    /// box into the list and back.
    fn take_arrows(&mut self, ctx: &Context) -> Vec<Step> {
        let mut steps = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                if edits(e) {
                    self.keyboard = Keyboard::Box;
                    steps.clear();
                }
                if matches!(e, Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if !modifiers.command && !modifiers.alt) {
                    if self.keyboard == Keyboard::List {
                        self.keyboard = Keyboard::Box;
                        self.mark = self.first_find();
                        steps.clear();
                    } else {
                        self.keyboard = Keyboard::List;
                        steps.push(Step { key: Key::ArrowDown, enter: true });
                    }
                    return false;
                }
                match arrow(e) {
                    Some(k) if k == Key::ArrowDown || self.keyboard == Keyboard::List => {
                        steps.push(Step { key: k, enter: self.keyboard == Keyboard::Box });
                        self.keyboard = Keyboard::List;
                        false
                    }
                    Some(Key::ArrowUp) => false,
                    _ => true,
                }
            });
        });
        steps
    }

    /// One step through the list; up from the first row goes back to the box.
    fn step(&mut self, Step { key, enter }: Step) {
        let rows: Vec<(usize, usize)> = self
            .list
            .rows
            .iter()
            .filter_map(|r| match r.kind {
                Kind::Tiles(a, b) => Some((a, b)),
                Kind::Unseen(a) => Some((a, a + 1)),
                Kind::Heading(..) => None,
            })
            .collect();
        self.reveal = true;
        self.over = None;
        let at = self.mark.filter(|_| !enter).and_then(|m| self.list.cells.iter().position(|c| *c == m));
        let Some((at, row)) = at.and_then(|at| rows.iter().position(|(a, b)| (*a..*b).contains(&at)).map(|r| (at, r))) else {
            self.mark = self.list.cells.first().copied();
            return;
        };
        let column = at - rows[row].0;
        let in_row = |r: usize| rows.get(r).map(|(a, b)| (a + column).min(b - 1));
        let to = match key {
            Key::ArrowLeft => at.checked_sub(1),
            Key::ArrowRight => Some(at + 1),
            Key::ArrowDown => in_row(row + 1),
            _ if row == 0 => {
                self.keyboard = Keyboard::Box;
                self.mark = self.first_find();
                return;
            }
            _ => in_row(row - 1),
        };
        if let Some(c) = to.and_then(|t| self.list.cells.get(t)) {
            self.mark = Some(*c);
        }
    }

    /// In the box Enter takes the first find; with an empty box nothing.
    fn first_find(&self) -> Option<Cell> {
        if self.query.trim().is_empty() { None } else { self.list.cells.first().copied() }
    }

    /// Makes the list again if the search, the fonts or the text's font changed.
    fn make_list(&mut self, h: &Host<'_>) {
        let query = self.query.trim().to_string();
        let new_query = self.list.of.as_ref().is_none_or(|(q, _, half, _)| *q != query || *half != self.half);
        self.all &= !new_query;
        let of = Some((query.clone(), h.epoch, self.half, self.all));
        if self.list.of == of {
            return;
        }
        let mut list = List { of, ..List::default() };
        self.extra = None;
        let can = |half: Half, i: u32| {
            half == Half::Emoji || half.library().entries.get(i as usize).is_some_and(|e| e.about.is_some() || (h.can_draw)(e.text))
        };
        if query.is_empty() {
            let half = self.half;
            let often = if self.often { half.often_used() } else { Vec::new() };
            let first = if self.often { ("Often used", &often) } else { ("Recent", &self.recent[half as usize]) };
            let parts = std::iter::once(first).chain(half.library().tabs.iter().map(|t| (t.name, &t.items)));
            for (part, (name, items)) in parts.enumerate() {
                list.parts.push(list.height);
                list.row(HEADING, Kind::Heading(name, false));
                list.add(part, items.iter().filter(|i| can(half, **i)).map(|i| item(half, *i)));
            }
        } else {
            for (part, half) in [self.half, self.half.other()].into_iter().enumerate() {
                let recent = &self.recent[half as usize];
                let mut found: Vec<u32> =
                    half.library().search(&query, recent).into_iter().filter(|i| can(half, *i)).map(|i| item(half, i)).collect();
                if half == Half::Characters
                    && let Some(c) = typed_code(&query)
                    && offered_by_code(c)
                    && !Half::ALL.iter().any(|x| x.library().entries.iter().any(|e| e.text.chars().eq([c])))
                    && (h.can_draw)(c.encode_utf8(&mut [0; 4]))
                {
                    self.extra = Some(Entry { text: leaked(c), name: "character by its code", also: "", words: "", about: None, tones: "" });
                    found.insert(0, TYPED);
                }
                if found.is_empty() {
                    continue;
                }
                // Of the other half one row, or it would fill the panel.
                let more = part > 0 && !self.all && found.len() > PER_ROW;
                if more {
                    found.truncate(PER_ROW);
                }
                list.row(HEADING, Kind::Heading(half.name(), more));
                list.add(part, found.into_iter());
            }
        }
        self.list = list;
        // A font that arrives late leaves the marked character marked; a new search marks its first find.
        if new_query {
            self.offset = 0.0;
            self.jump = Some(0.0);
            self.chosen_tab = None;
            self.over = None;
            self.mark = self.first_find();
        } else if self.mark.is_some_and(|m| !self.list.cells.contains(&m)) {
            self.mark = self.first_find();
        }
    }

    fn draw(&mut self, ctx: &Context, h: &mut Host<'_>, steps: Vec<Step>) {
        let look = h.look;
        let window = ctx.content_rect();
        let dragging = ctx.read_response(Id::unique("starbase_character_picker_top")).filter(|r| r.dragged());
        let mut rect = match (self.rect, &dragging) {
            (Some(r), Some(d)) => inside(window, r.translate(d.drag_delta())),
            (Some(r), None) if r.height() <= window.height() - 2.0 * space::S && !h.caret.is_some_and(|c| covers(inside(window, r), c)) => {
                inside(window, r)
            }
            _ => place(window, h.page, h.caret),
        };
        rect.min = rect.min.round();
        rect.max = rect.max.round();
        self.rect = Some(rect);
        self.tiles.clear();
        egui::Area::new(Id::unique("starbase_character_picker_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .constrain(false)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                shared_style(ui);
                super::raised_box(look.card, look.edge).inner_margin(0).show(ui, |ui| {
                    // The outline is outside this.
                    ui.set_min_size(rect.size() - vec2(2.0, 2.0));
                    ui.set_max_size(rect.size() - vec2(2.0, 2.0));
                    self.body(ui, rect, h, steps);
                });
            });
        // A click beside the characters leaves the keyboard where it was.
        let touched = ctx.input(|i| i.pointer.any_pressed() || i.pointer.any_released());
        if self.keyboard != Keyboard::Page && touched && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| rect.contains(p)) && self.open {
            ctx.memory_mut(|m| m.request_focus(Self::box_id()));
            // Also in the next frame: what is under the panel may take the keyboard at the same press.
            self.fresh = true;
        }
    }

    fn body(&mut self, ui: &mut Ui, rect: Rect, h: &mut Host<'_>, steps: Vec<Step>) {
        let look = h.look;
        let inner = Rect::from_min_max(rect.min + vec2(space::L, space::S), rect.max - vec2(space::L, 0.0));
        let part = |ui: &mut Ui, r: Rect, salt: &str| {
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.new_child(egui::UiBuilder::new().id_salt(salt).max_rect(r).layout(layout))
        };
        // The top row: the switch, the X, and between them the place to drag it by. That is under neither: a drag begins
        // at the press, so a click that slipped by a pixel would move the panel and be lost.
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), TOP));
        let mut t = part(ui, Rect::from_min_max(inner.min, pos2(inner.right(), top.bottom())), "top");
        self.switch(&mut t, h);
        let left = t.min_rect().right();
        let x = t.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| close_button(ui, look, "Close")).inner;
        let free = Rect::from_x_y_ranges(left..=x.rect.left(), top.y_range());
        ui.interact(free, Id::unique("starbase_character_picker_top"), Sense::DRAG);
        let closed = x.clicked();
        if x.has_focus() {
            self.focus_box(ui.ctx());
        }
        // The search box, always with the same name, so that it can be given the keyboard before it is drawn.
        let search = Rect::from_min_size(pos2(inner.left(), top.bottom()), vec2(inner.width(), size::FIELD_HEIGHT));
        let (search, tone) = if self.half == Half::Emoji { halves::button_beside(search) } else { (search, Rect::NOTHING) };
        let id = Id::unique("starbase_character_picker");
        let layout = egui::Layout::top_down(egui::Align::Min);
        let mut b = ui.new_child(egui::UiBuilder::new().scope_id(id).max_rect(search).layout(layout));
        // The words stand in the middle of the box whatever the app's own spacing is.
        b.spacing_mut().interact_size.y = size::FIELD_HEIGHT - 2.0 * space::XS;
        let hint = if self.half == Half::Emoji { "Search emoji" } else { "Search by name" };
        let r = search_field_painted(&mut b, look, SALT, &mut self.query, hint, view_bar::search_icon);
        if r.has_focus() && self.keyboard == Keyboard::Page {
            self.keyboard = Keyboard::Box;
        }
        if r.changed() {
            self.typed = true;
        }
        self.make_list(h);
        for k in steps {
            self.step(k);
        }
        if self.keyboard == Keyboard::Box && self.mark.is_none() {
            self.mark = self.first_find();
        }
        let mut y = search.bottom() + space::S;
        if self.query.trim().is_empty() {
            self.tabs(ui, Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), TABS)), h);
            y += TABS;
        }
        if self.half == Half::Emoji {
            self.tone_button(ui, tone, h);
        }
        let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - PREVIEW), rect.max);
        ui.painter().hline(rect.x_range(), bar.top(), Stroke::new(1.0, look.edge));
        let mut list = Rect::from_min_max(pos2(inner.left(), y), pos2(rect.right() - space::S, bar.top()));
        // Under the list, which so stays where it is when they come and go: the fetch is tried again by itself,
        // and a click must not land on the row above.
        let words = self.shows_emoji() && matches!(h.pictures, Pictures::Missing | Pictures::Again);
        if words {
            self.told = true;
            list.max.y -= halves::BANNER;
            let r = Rect::from_min_size(pos2(inner.left(), list.bottom()), vec2(inner.width(), halves::BANNER));
            self.banner(ui, r, look, h.pictures == Pictures::Again);
        }
        if self.list.cells.is_empty() && !self.query.trim().is_empty() {
            let coded = typed_code(&self.query).is_some();
            let words = if coded { h.no_font } else { h.nothing };
            let mut m = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink2(vec2(0.0, space::M))).layout(layout));
            m.label(egui::RichText::new(words).size(text::BODY).color(look.dim));
        } else {
            let room = if self.told && !words { halves::BANNER } else { 0.0 };
            self.draw_list(ui, list, room, h);
        }
        self.preview(ui, bar.shrink2(vec2(space::L, 0.0)), h);
        self.tone_list(ui, tone, h);
        if closed {
            self.close();
            self.leave_to_page(ui.ctx());
        }
    }

    fn tabs(&mut self, ui: &mut Ui, strip: Rect, h: &mut Host<'_>) {
        let look = h.look;
        let (half, tabs) = (self.half, &self.half.library().tabs);
        let offset = self.offset;
        let on = match self.chosen_tab {
            Some((t, at)) if (at - offset).abs() < 1.0 => t,
            _ => self.list.parts.iter().rposition(|y| *y <= offset + HEADING / 2.0).unwrap_or(0),
        };
        ui.painter().hline(strip.x_range(), strip.bottom() - 0.5, Stroke::new(1.0, look.edge));
        let names = std::iter::once((if self.often { "Often used" } else { "Recent" }, "")).chain(tabs.iter().map(|t| (t.name, t.icon)));
        let w = strip.width() / (tabs.len() + 1) as f32;
        for (i, (name, icon)) in names.enumerate() {
            let r = Rect::from_min_size(strip.min + vec2(w * i as f32, 0.0), vec2(w, strip.height()));
            let resp = ui.interact(r, ui.scope_id().with(("picker_tab", half, i)), Sense::CLICK);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, i == on, name));
            if resp.hovered() {
                ui.painter().rect_filled(r.shrink2(vec2(2.0, 3.0)), radius::PANEL, look.hover);
            }
            let colour = if i == on { look.accent } else { look.text };
            if icon.is_empty() {
                clock(ui, r.center(), colour);
            } else {
                (h.paint)(ui, r, half, icon, if half == Half::Emoji { 19.0 } else { 17.0 }, colour);
            }
            if i == on {
                ui.painter().hline(r.shrink2(vec2(4.0, 0.0)).x_range(), r.bottom() - 1.0, Stroke::new(2.0, look.accent));
            }
            if resp.clicked()
                && let Some(y) = self.list.parts.get(i)
            {
                self.jump = Some(*y);
                self.chosen_tab = Some((i, f32::NAN));
            }
            resp.on_hover_text(name);
        }
    }

    fn draw_list(&mut self, ui: &mut Ui, area: Rect, room: f32, h: &mut Host<'_>) {
        let look = h.look;
        let height = self.list.height + space::S + room;
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("list").max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        set_scroll_bars(ui.style_mut());
        let jumped = self.jump.take();
        let mut scroll = egui::ScrollArea::vertical().id_salt("characters").auto_shrink(false);
        let mut target = jumped;
        if std::mem::take(&mut self.reveal)
            && let Some(row) = self.mark.and_then(|m| self.row_of(m))
        {
            let (a, b) = (row.0, row.0 + row.1);
            // The first row shows its heading too.
            let a = if a <= HEADING { 0.0 } else { a };
            if a < self.offset {
                target = Some(a);
            } else if b > self.offset + area.height() {
                target = Some(b - area.height());
            }
        }
        if let Some(y) = target {
            scroll = scroll.vertical_scroll_offset(y.clamp(0.0, (height - area.height()).max(0.0)));
        }
        let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        let out = scroll.show_viewport(&mut ui, |ui, view| {
            ui.set_width(PER_ROW as f32 * TILE);
            ui.set_height(height);
            let origin = ui.min_rect().min;
            let from = self.list.rows.partition_point(|r| r.y + r.h < view.top());
            let rows: Vec<Row> = self.list.rows[from..].iter().take_while(|r| r.y <= view.bottom()).cloned().collect();
            let to = from + rows.len();
            for row in rows {
                let at = origin + vec2(0.0, row.y);
                match row.kind {
                    Kind::Heading(name, more) => {
                        let r = Rect::from_min_size(at, vec2(PER_ROW as f32 * TILE, row.h));
                        let mut head = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
                        head.label(egui::RichText::new(name).font(crate::header::bold(ui.ctx(), text::NOTE)).color(look.dim));
                        if more && halves::link(ui, look, pos2(r.right(), r.center().y), egui::Align2::RIGHT_CENTER, "Show all") {
                            self.all = true;
                            ui.ctx().request_repaint();
                        }
                    }
                    Kind::Tiles(a, b) => {
                        for (column, c) in (a..b).enumerate() {
                            let r = Rect::from_min_size(at + vec2(column as f32 * TILE, 0.0), vec2(TILE, TILE));
                            self.tile(ui, r, c, moved, h);
                        }
                    }
                    Kind::Unseen(c) => {
                        self.tile(ui, Rect::from_min_size(at, vec2(PER_ROW as f32 * TILE, row.h)), c, moved, h);
                    }
                }
            }
            for row in self.list.rows.iter().skip(to).take(AHEAD).chain(self.list.rows.iter().take(from).rev().take(AHEAD)) {
                if let Kind::Tiles(a, b) = row.kind {
                    for c in &self.list.cells[a..b] {
                        if let Some(e) = self.entry(c.item) {
                            self.paint(ui, Rect::NOTHING, c.item, &e, h);
                        }
                    }
                }
            }
        });
        self.offset = out.state.clamped_offset().y;
        if let Some((_, at)) = &mut self.chosen_tab
            && at.is_nan()
            && jumped.is_some()
        {
            *at = self.offset;
        }
        if self.jump.is_some() {
            ui.ctx().request_repaint();
        }
    }

    /// Top and height of the row `cell` is in.
    fn row_of(&self, cell: Cell) -> Option<(f32, f32)> {
        let at = self.list.cells.iter().position(|c| *c == cell)?;
        self.list
            .rows
            .iter()
            .find(|r| match r.kind {
                Kind::Tiles(a, b) => (a..b).contains(&at),
                Kind::Unseen(a) => a == at,
                Kind::Heading(..) => false,
            })
            .map(|r| (r.y, r.h))
    }

    fn tile(&mut self, ui: &Ui, r: Rect, cell: usize, moved: bool, h: &mut Host<'_>) {
        let look = h.look;
        let Some(cell) = self.list.cells.get(cell).copied() else { return };
        let Some(e) = self.entry(cell.item) else { return };
        // The keyboard stays the box's or goes to the page: a tile itself never takes it.
        let id = Id::unique("starbase_character").with((cell.part, cell.item));
        let resp = ui.interact(r, id, Sense::CLICK);
        let marked = self.mark == Some(cell);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, marked, e.name));
        self.tiles.push((id, cell.item, r.intersect(ui.clip_rect())));
        if resp.hovered() && (moved || resp.clicked()) {
            self.over = Some(cell.item);
        }
        let corner = CornerRadius::same(radius::PANEL);
        let at = r.shrink(1.0);
        if marked {
            ui.painter().rect_filled(at, corner, look.selected);
        } else if resp.hovered() {
            ui.painter().rect_filled(at, corner, look.hover);
        }
        if marked {
            focus_ring(ui.painter(), look, at, corner);
        }
        match e.about {
            None => self.paint(ui, r, cell.item, &e, h),
            Some(about) => {
                let body = ui_font(ui.style(), text::BODY);
                let note = ui_font(ui.style(), text::NOTE);
                let left = r.left() + space::S;
                ui.painter().text(pos2(left, r.top() + 5.0), egui::Align2::LEFT_TOP, e.name, body, look.text);
                ui.painter().text(pos2(left, r.bottom() - 5.0), egui::Align2::LEFT_BOTTOM, about, note.clone(), look.dim);
                if let Some(keys) = (h.shortcut)(e.text) {
                    ui.painter().text(pos2(r.right() - space::S, r.top() + 6.0), egui::Align2::RIGHT_TOP, keys, note, look.dim);
                }
            }
        }
    }

    fn paint(&self, ui: &Ui, r: Rect, item: u32, e: &Entry, h: &mut Host<'_>) {
        let half = half_of(item);
        let size = if half == Half::Emoji { EMOJI_GLYPH } else { GLYPH };
        (h.paint)(ui, r, half, &e.toned(h.tone), size, h.look.text);
    }

    /// The bar below: the character the pointer or the keys are on, its name and (not of an emoji) its code.
    fn preview(&mut self, ui: &mut Ui, bar: Rect, h: &mut Host<'_>) {
        let look = h.look;
        if let Some(words) = self.refused {
            let mut ui =
                ui.new_child(egui::UiBuilder::new().id_salt("preview").max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
            ui.add(egui::Label::new(egui::RichText::new(words).size(text::BODY).color(look.text)).truncate().selectable(false));
            return;
        }
        if let Some(i) = self.over.or(self.mark.map(|m| m.item)) {
            self.shown = Some(i);
        }
        // Nothing found: no character of an earlier search stands under it.
        if self.list.cells.is_empty() {
            self.shown = None;
        }
        let Some((item, e)) = self.shown.and_then(|i| Some((i, self.entry(i)?))) else { return };
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("preview").max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
        ui.spacing_mut().item_spacing.x = space::M;
        if e.about.is_none() {
            let (r, _) = ui.allocate_exact_size(vec2(TILE, TILE), Sense::hover());
            self.paint(&ui, r, item, &e, h);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if half_of(item) == Half::Characters {
                ui.label(egui::RichText::new(code(e.text)).size(text::NOTE).color(look.dim));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(e.name).size(text::BODY).color(look.text)).truncate().selectable(false));
            });
        });
    }
}

impl List {
    fn row(&mut self, h: f32, kind: Kind) {
        self.rows.push(Row { y: self.height, h, kind });
        self.height += h;
    }

    /// Adds `items`: characters side by side, those nobody can see as rows of their own.
    fn add(&mut self, part: usize, items: impl Iterator<Item = u32>) {
        let mut from = self.cells.len();
        for item in items {
            let at = self.cells.len();
            self.cells.push(Cell { part, item });
            let unseen = item < EMOJI && special_characters().entries.get(item as usize).is_some_and(|e| e.about.is_some());
            if unseen {
                if from < at {
                    self.row(TILE, Kind::Tiles(from, at));
                }
                self.row(UNSEEN, Kind::Unseen(at));
                from = at + 1;
            } else if at + 1 - from == PER_ROW {
                self.row(TILE, Kind::Tiles(from, at + 1));
                from = at + 1;
            }
        }
        if from < self.cells.len() {
            self.row(TILE, Kind::Tiles(from, self.cells.len()));
        }
    }
}

/// A character that is asked for by its code may be anything one can see.
fn offered_by_code(c: char) -> bool {
    !c.is_control()
        && !c.is_whitespace()
        && !crate::settings::invisible(c)
        && !matches!(u32::from(c), 0x200D | 0xFE00..=0xFE0F | 0xE000..=0xF8FF | 0xE0000..)
}

/// The text of a character typed by its code. Each is made once.
fn leaked(c: char) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static MADE: OnceLock<Mutex<HashMap<char, &'static str>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Mutex::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    made.entry(c).or_insert_with(|| Box::leak(c.to_string().into_boxed_str()))
}

/// The Recent tab's button.
fn clock(ui: &Ui, c: egui::Pos2, colour: Color32) {
    let s = Stroke::new(1.5, colour);
    ui.painter().circle_stroke(c, 7.5, s);
    ui.painter().add(egui::Shape::line(vec![c + vec2(0.0, -4.5), c, c + vec2(3.2, 2.0)], s));
}
