//! The window "My dictionary" (card 634): look through, add, change and remove the words a person added,
//! the same in every app. It works on the one shared book of those words
//! ([`starbase_spell::word_sync::Book`]), which keeps them on the account; nothing here waits for a Save.
//!
//! While it is open the keyboard is the window's: an app calls [`DictionaryWindow::ui`] before it draws its
//! page or the window behind, and no key of that frame is left for them. What belongs to a word (a tick,
//! the mark, the line somebody types in) hangs on the word, never on its place in the list: an answer
//! from the server may bring or take words at any moment.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use egui::{Align, Color32, Context, CornerRadius, Event, Frame, Id, Key, Layout, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use starbase_spell::own_words::{Entry, MAX_WORDS, key};
use starbase_spell::word_lists::{self, Found, fold};
use starbase_spell::word_sync::{Book, Kept, Shelf};

use super::fold_row::{plural, thousands};
use super::word_menu::quoted;
use super::{Confirm, DIALOG_RADIUS, Dropdown, Look, MenuChoice, Message, SELECTION_BAR_H, SelectionAction, secondary_button, text_button};
use crate::current::{radius, size, space, text};

const WIDTH: f32 = 560.0;
const HEIGHT: f32 = 520.0;
/// From the window's edge to the words, and to the fill of a row.
const PAD: f32 = 24.0;
const ROW_PAD: f32 = 16.0;
/// One word.
const ROW: f32 = 36.0;
/// From the top of the window: the two fields, the line with the number of words, the list.
const FIELDS: f32 = 82.0;
const COUNT: f32 = 124.0;
const LIST: f32 = 177.0;
/// The box of the tick, and the words after it.
const TICKED: f32 = 28.0;
/// The bar at the bottom with one line of words.
const BAR: f32 = 48.0;
const FULL: &str = "Your dictionary is full (5,000 words). Remove some first.";

/// A file: its name and what is in it, or why it could not be taken.
type Picked = Result<(String, Vec<u8>), &'static str>;

/// Files somebody picked, for the window that asked for them.
#[derive(Clone, Default)]
pub struct Inbox(Rc<RefCell<Vec<Picked>>>);

impl Inbox {
    /// Hands over a file: its name and what is in it.
    pub fn put(&self, name: &str, bytes: Vec<u8>) {
        self.0.borrow_mut().push(Ok((name.to_string(), bytes)));
    }

    /// The picked file could not be taken: `why`, as a sentence.
    pub fn failed(&self, why: &'static str) {
        self.0.borrow_mut().push(Err(why));
    }
}

/// How the window gets at files.
#[derive(Clone, Copy)]
pub struct Files {
    /// Lets the person pick a file and puts it in the inbox.
    pub pick: fn(Inbox, Context),
    /// Gives the person a file to keep.
    pub save: fn(&str, &[u8]) -> Result<(), String>,
}

impl Default for Files {
    fn default() -> Self {
        Files {
            pick: |inbox, ctx| {
                crate::browser::pick_file(".txt,.dic,text/plain", word_lists::MAX_FILE, move |file| {
                    match file {
                        Ok((name, bytes)) => inbox.put(&name, bytes),
                        Err(why) => inbox.failed(why),
                    }
                    ctx.request_repaint();
                });
            },
            save: crate::browser::save_file,
        }
    }
}

/// What an app brings along.
pub struct DictionaryParts<'a> {
    pub look: &'a Look,
    /// The app's "edit" and "delete" icons.
    pub icon: &'a dyn Fn(&str, Color32) -> Option<egui::Image<'static>>,
    pub target: fn(&Context, &str, Rect),
}

/// Where the keyboard is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum At {
    #[default]
    Find,
    /// The line of a word that is added or changed.
    Line,
    List,
    Button,
}

/// The word somebody types in a line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
enum LineOf {
    Add,
    /// The word (its key) that is changed, as it was.
    Edit(String, String),
    /// It was to be changed, but another device removed it meanwhile.
    Gone(String, String),
}

#[derive(Clone, Debug)]
struct Line {
    of: LineOf,
    text: String,
    /// Why it was not taken.
    why: Option<String>,
    id: Id,
}

impl Line {
    /// Closing it would lose something typed.
    fn typed(&self) -> bool {
        match &self.of {
            LineOf::Add => !self.text.trim().is_empty(),
            LineOf::Edit(_, was) | LineOf::Gone(_, was) => self.text.trim() != was,
        }
    }

    /// The word of the list it stands in the place of.
    fn word(&self) -> Option<(&str, &str)> {
        match &self.of {
            LineOf::Add => None,
            LineOf::Edit(k, was) | LineOf::Gone(k, was) => Some((k, was)),
        }
    }
}

/// A key that does something here, besides typing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Do {
    Nothing,
    Enter,
    Escape,
    ToList,
    Move(isize),
    First,
    Last,
    Edit,
    Tick,
    Remove,
    All,
    Undo,
}

/// What was typed and clicked, in the order it came.
#[derive(Debug)]
enum Input {
    Typing(Event),
    /// The mouse button came up in this frame; what that asks for is known when the window is drawn.
    Click,
    /// What an earlier click asked for.
    Acts(Vec<Act>),
}

/// The one thing of a frame's input that is done after drawing it.
#[derive(Debug)]
enum Step {
    Key(Do),
    Click,
    Acts(Vec<Act>),
}

/// What somebody asked for in this frame.
#[derive(Clone, Debug)]
enum Act {
    /// The key, and where the keyboard was when it was pressed.
    Key(Do, At),
    Close,
    Add,
    AddFound,
    Save,
    Cancel,
    Click(String, egui::Modifiers),
    Tick(String),
    Edit(String),
    Remove(BTreeSet<String>),
    /// The words that are chosen when it is done: a key before the click may still change them.
    RemoveChosen,
    Choose,
    EndChoice,
    Newest(bool),
    /// The change the bar tells of, not a newer one.
    Undo(u64),
    TryAgain,
    StartNew,
    Import,
    Export,
}

#[derive(Default)]
pub struct DictionaryWindow {
    open: bool,
    /// It was asked for, and not drawn yet.
    opening: bool,
    /// What had the keyboard before it was drawn, once it is: a text gets it back.
    before: Option<Option<Id>>,
    find: String,
    find_id: Option<Id>,
    newest: bool,
    list: List,
    line: Option<Line>,
    /// How many lines were opened: each has its own text box.
    lines: u64,
    /// The word a click or the arrow keys chose, and whether that was a person (not a word just added).
    mark: Option<String>,
    marked: bool,
    /// Tick boxes are shown.
    choosing: bool,
    picked: BTreeSet<String>,
    /// "Remove 40 words?" is asked about these.
    ask: Option<BTreeSet<String>>,
    bar: Option<Message>,
    /// The change its Undo reverses.
    bar_undo: Option<u64>,
    /// The changes made here that Undo can reverse, each with its words.
    undos: Vec<(u64, Vec<String>)>,
    /// Where the list ends, from the top of the window: the bar with Undo is above that.
    floor: f32,
    /// To be scrolled into view.
    show: Option<String>,
    /// The words that could be seen in the last frame.
    seen: BTreeSet<String>,
    at: At,
    /// What was typed and clicked after something that is done first, in the same frame: for the next one.
    later: Vec<Input>,
    /// When a word's bin was clicked last.
    binned: Option<f64>,
    inbox: Inbox,
    pub files: Files,
}

/// While the window is open it says itself what the book has to say ([`Book::take_news`]).
pub fn dictionary_is_open(ctx: &Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(open_id())).is_some_and(|p| p + 1 >= pass)
}

fn open_id() -> Id {
    Id::unique("starbase_dictionary_open")
}

fn list_id() -> Id {
    Id::unique("starbase_dictionary_list")
}

/// "1 word", "3,000 words".
fn count(n: usize) -> String {
    plural(n as u64, "word", "words")
}

/// What the server said, as a sentence.
fn sentence(says: &str) -> String {
    let mut rest = says.trim().trim_end_matches('.').chars();
    rest.next().map(|c| c.to_uppercase().chain(rest).chain(['.']).collect()).unwrap_or_default()
}

fn quoted_or_count(words: &[String]) -> String {
    if let [w] = words { quoted(w) } else { count(words.len()) }
}

/// The look of the window: the same in every app, whatever an app chose for its own lists. `app` says light or dark.
fn same_look(app: &Look) -> Look {
    let dark = app.dialog == Look::DARK.dialog;
    let ds = if dark { crate::deep_space::DARK } else { crate::deep_space::LIGHT };
    let rgb = crate::ui::rgb;
    let look = *Look::pick(dark);
    let hover = rgb(if dark { ds.pill } else { ds.chrome });
    Look { card: look.dialog, hover, edge: rgb(ds.outline), selected: rgb(ds.sel), danger: rgb(ds.error), ..look }
}

/// The words can't be shown or changed now.
pub(super) fn locked(book: &Book) -> bool {
    !matches!(book.kept(), Kept::Server | Kept::SignedOut)
}

/// The line under "My dictionary" in Settings.
pub fn dictionary_words(book: &Book) -> String {
    let n = book.words().len();
    match book.kept() {
        Kept::Unasked | Kept::Loading => "Reading your words\u{2026}".into(),
        Kept::Unread => "Your dictionary could not be read".into(),
        Kept::SomeoneElse => "Someone else is signed in now".into(),
        Kept::SignedOut if book.keeps() => format!("{}. You are not signed in any more", count(n)),
        Kept::SignedOut if n == 0 => "No words yet. You are not signed in".into(),
        Kept::SignedOut => {
            format!("{}. You are not signed in, so {} lost when you close this page", count(n), if n == 1 { "it is" } else { "they are" })
        }
        Kept::Server if n == 0 => "No words yet. Words you add are never marked, in any app".into(),
        Kept::Server if n == 1 => "1 word that is never marked, in any app".into(),
        Kept::Server => format!("{} that are never marked, in any app", count(n)),
    }
}

impl DictionaryWindow {
    pub fn open(&mut self) {
        if !self.open {
            *self = DictionaryWindow { open: true, opening: true, files: self.files, newest: self.newest, lines: self.lines, ..Default::default() };
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// What it shows, for the test hook.
    pub fn test_state(&self) -> serde_json::Value {
        let first: Vec<&str> = (0..self.list.items.len().min(12)).filter_map(|i| self.list.at(i)).map(|r| r.text.as_str()).collect();
        serde_json::json!({
            "open": self.open,
            "find": self.find,
            "shown": self.list.shown,
            "first": first,
            "mark": self.mark,
            "choosing": self.choosing,
            "picked": self.picked.iter().take(20).collect::<Vec<_>>(),
            "pickedCount": self.picked.len(),
            "line": self.line.as_ref().map(|l| &l.text),
            "why": self.line.as_ref().and_then(|l| l.why.as_ref()),
            "asking": self.ask.as_ref().map(BTreeSet::len),
            "bar": self.bar.as_ref().map(|b| &b.text),
            "at": format!("{:?}", self.at),
        })
    }

    /// Draws the window when it is open.
    pub fn ui(&mut self, ctx: &Context, parts: &DictionaryParts, book: &mut Book, shelf: &dyn Shelf) {
        if !self.open {
            return;
        }
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(open_id(), pass));
        let before = *self.before.get_or_insert_with(|| ctx.memory(|m| m.focused()));
        let look = same_look(parts.look);
        let parts = &DictionaryParts { look: &look, ..*parts };
        let now = ctx.input(|i| i.time);
        self.take_files(now, book, shelf);
        if let Some(news) = book.take_other_news() {
            self.say_news(now, news);
        }
        self.keep_up(book);
        // A menu or the question on top has the keys first.
        let covered = self.ask.is_some() || egui::Popup::is_any_open(ctx);
        let at = self.at;
        let step = if covered { self.give_back(ctx) } else { self.take_step(ctx, locked(book)) };
        let mut acts = self.draw(ctx, parts, book, covered);
        // The click came after something that is not done yet.
        if let Some(click) = self.later.iter_mut().find(|i| matches!(i, Input::Click)) {
            *click = Input::Acts(std::mem::take(&mut acts));
        }
        match step {
            Some(Step::Key(does)) => acts.push(Act::Key(does, at)),
            Some(Step::Acts(earlier)) => acts.extend(earlier),
            Some(Step::Click) | None => {}
        }
        self.question(ctx, parts, book, shelf);
        ctx.input_mut(|i| i.events.retain(|e| !super::is_typing(e)));
        self.keyboard(ctx, covered);
        if !acts.is_empty() || !self.later.is_empty() {
            ctx.request_repaint();
        }
        for act in acts {
            // Closed, or a question on top: what comes after it was for a window that isn't there any more.
            if self.open && self.ask.is_none() {
                self.act(ctx, act, book, shelf);
            }
        }
        if !self.open {
            super::beside_text::gives_back(ctx, before);
        }
    }

    /// The words may have changed since the last frame, here or on another device.
    fn keep_up(&mut self, book: &Book) {
        let line = self.line.as_ref().and_then(Line::word).map(|(k, t)| (k.to_string(), t.to_string()));
        if self.list.update(book, &self.find, self.newest, line.as_ref().map(|(k, t)| (k.as_str(), t.as_str()))) {
            self.picked.retain(|k| book.words().contains_key(k));
            if self.mark.as_ref().is_some_and(|m| self.list.find(m).is_none()) {
                self.mark = None;
            }
        }
        if let Some(ask) = &mut self.ask {
            ask.retain(|k| book.words().contains_key(k));
            if ask.is_empty() || locked(book) {
                self.ask = None;
            }
        }
    }

    // ------------------------------------------------------------ the keyboard

    /// Takes the first key or click that does something out of this frame's events. What was typed before it
    /// goes where the keyboard is; what comes after it waits for the next frame, when its work is done.
    fn take_step(&mut self, ctx: &Context, locked: bool) -> Option<Step> {
        let (at, choosing) = (self.at, self.choosing);
        let mut queue = std::mem::take(&mut self.later);
        let (mut step, mut rest) = (None, Vec::new());
        ctx.input_mut(|i| {
            let up = |e: &Event| matches!(e, Event::PointerButton { button: egui::PointerButton::Primary, pressed: false, .. });
            let clicks = i.events.iter().filter(|e| up(e)).count();
            let mut clicked = 0;
            for e in std::mem::take(&mut i.events) {
                if super::is_typing(&e) {
                    // egui tells only the last click of a frame. A key after an earlier one was for a word nobody knows.
                    let lost = clicked > 0 && clicked < clicks && matches!(at, At::List | At::Button);
                    queue.extend((!lost).then_some(Input::Typing(e)));
                    continue;
                }
                if up(&e) {
                    clicked += 1;
                    queue.extend((clicked == clicks).then_some(Input::Click));
                }
                i.events.push(e);
            }
            for input in queue {
                match input {
                    _ if step.is_some() => rest.push(input),
                    Input::Typing(e) => match what_it_does(&e, at, choosing, locked) {
                        Some(does) => step = Some(Step::Key(does)),
                        None => i.events.push(e),
                    },
                    Input::Click => step = Some(Step::Click),
                    Input::Acts(acts) => step = Some(Step::Acts(acts)),
                }
            }
        });
        self.later = rest;
        // egui takes the keyboard away at an Escape; what was typed before it is still for the box.
        if matches!(step, Some(Step::Key(_))) && ctx.memory(|m| m.focused()).is_none() {
            self.give_keyboard(ctx, at);
        }
        step
    }

    /// A menu that opened meanwhile gets the keys that waited. A question doesn't: nobody has read it yet.
    fn give_back(&mut self, ctx: &Context) -> Option<Step> {
        let waited = std::mem::take(&mut self.later);
        if self.ask.is_none() {
            let typed = waited.into_iter().filter_map(|i| if let Input::Typing(e) = i { Some(e) } else { None });
            ctx.input_mut(|i| drop(i.events.splice(0..0, typed)));
        }
        None
    }

    fn give_keyboard(&mut self, ctx: &Context, at: At) {
        let id = match at {
            At::Find => self.find_id,
            At::Line => self.line.as_ref().map(|l| l.id),
            At::List | At::Button => Some(list_id()),
        };
        self.at = at;
        if let Some(id) = id {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// Looks where the keyboard is after this frame. Nowhere is the list: its keys work after a click.
    fn keyboard(&mut self, ctx: &Context, covered: bool) {
        let on = ctx.memory(|m| m.focused());
        self.at = match on {
            Some(id) if Some(id) == self.find_id => At::Find,
            Some(id) if self.line.as_ref().is_some_and(|l| l.id == id) => At::Line,
            Some(id) if id == list_id() => At::List,
            Some(_) => At::Button,
            None if covered => return,
            None => return self.give_keyboard(ctx, At::List),
        };
        if let (Some(id), true) = (on, self.at != At::Button) {
            // Otherwise egui itself would act on an Escape, before anybody could look at it.
            let filter = egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true };
            ctx.memory_mut(|m| m.set_focus_lock_filter(id, filter));
        }
    }

    // ------------------------------------------------------------ what is asked for

    fn act(&mut self, ctx: &Context, act: Act, book: &mut Book, shelf: &dyn Shelf) {
        let now = ctx.input(|i| i.time);
        if locked(book) && !matches!(act, Act::Key(Do::Escape, _) | Act::Close | Act::TryAgain | Act::StartNew) {
            return;
        }
        match act {
            Act::Key(does, at) => self.key(ctx, does, at, book, shelf),
            Act::Close => self.open = false,
            Act::Add => {
                if self.open_line(ctx, LineOf::Add) {
                    self.find.clear();
                    self.end_choice();
                }
            }
            Act::AddFound => {
                let found = word_lists::split(&self.find);
                if let [word] = found.words.as_slice() {
                    if let Err(why) = self.add_one(word, book, shelf) {
                        self.say(now, &why, None);
                    }
                } else if let Some(left) = self.add_many(now, &found, book, shelf) {
                    self.find = left.join(" ");
                }
            }
            Act::Save => self.save(ctx, book, shelf),
            Act::Cancel => self.close_line(ctx),
            Act::Click(k, with) => {
                self.click(k, with);
                self.give_keyboard(ctx, At::List);
            }
            Act::Tick(k) => {
                self.tick(k);
                self.give_keyboard(ctx, At::List);
            }
            Act::Edit(k) => self.edit(ctx, &k, book),
            Act::Remove(keys) => self.remove(now, keys, book, shelf),
            Act::RemoveChosen => self.remove(now, self.picked.clone(), book, shelf),
            Act::Choose => {
                self.choosing = true;
                self.give_keyboard(ctx, At::List);
            }
            Act::EndChoice => {
                self.end_choice();
                self.give_keyboard(ctx, At::List);
            }
            Act::Newest(on) => self.newest = on,
            Act::Undo(id) => self.undo(now, Some(id), book, shelf),
            Act::TryAgain => book.ask_read(),
            Act::StartNew => book.start_new(),
            Act::Import => (self.files.pick)(self.inbox.clone(), ctx.clone()),
            Act::Export => {
                if let Err(e) = (self.files.save)("my-dictionary.txt", &word_lists::to_file(&book.texts())) {
                    self.say(now, &format!("Your words were not exported: {e}"), None);
                }
            }
        }
    }

    fn key(&mut self, ctx: &Context, does: Do, at: At, book: &mut Book, shelf: &dyn Shelf) {
        let now = ctx.input(|i| i.time);
        let mark = self.mark.as_ref().and_then(|m| self.list.find(m));
        match does {
            Do::Nothing => {}
            Do::Enter => self.save(ctx, book, shelf),
            Do::Escape if at == At::Find => self.give_keyboard(ctx, At::List),
            Do::Escape if self.line.is_some() => self.close_line(ctx),
            Do::Escape if self.choosing => self.end_choice(),
            Do::Escape => self.open = false,
            Do::ToList => {
                if mark.is_none() {
                    self.go_to(0, 1);
                }
                self.give_keyboard(ctx, At::List);
            }
            Do::Move(by) => match mark {
                Some(at) => self.go_to(at as isize + by, by),
                None => self.go_to(0, 1),
            },
            Do::First => self.go_to(0, 1),
            Do::Last => self.go_to(self.list.items.len() as isize - 1, -1),
            Do::Edit => {
                if let Some(k) = self.mark.clone() {
                    self.edit(ctx, &k, book);
                }
            }
            Do::Tick => self.mark.clone().into_iter().for_each(|k| self.tick(k)),
            Do::Remove if self.choosing => self.remove(now, self.picked.clone(), book, shelf),
            Do::Remove => self.remove(now, self.mark.clone().into_iter().collect(), book, shelf),
            Do::All => {
                self.choosing = true;
                self.picked = self.list.keys(0..self.list.items.len());
            }
            Do::Undo => self.undo(now, None, book, shelf),
        }
    }

    /// Marks the word on line `at`, or the next one in the direction of `by` when that is a heading.
    fn go_to(&mut self, at: isize, by: isize) {
        let last = self.list.items.len() as isize - 1;
        let at = at.clamp(0, last.max(0));
        let step = if by < 0 { -1 } else { 1 };
        let word = [at, at + step, at - step].into_iter().filter(|i| *i >= 0).find_map(|i| self.list.at(i as usize));
        if let Some(k) = word.map(|r| r.key.clone()) {
            (self.mark, self.marked, self.show) = (Some(k.clone()), true, Some(k));
        }
    }

    fn end_choice(&mut self) {
        self.choosing = false;
        self.picked.clear();
    }

    fn tick(&mut self, k: String) {
        if !self.picked.remove(&k) {
            self.picked.insert(k.clone());
        }
        (self.mark, self.marked) = (Some(k), true);
    }

    fn click(&mut self, k: String, with: egui::Modifiers) {
        let from = self.mark.clone().filter(|_| self.marked);
        if with.shift {
            let ends = (from.as_ref().and_then(|m| self.list.find(m)), self.list.find(&k));
            let lines = match ends {
                (Some(a), Some(b)) => a.min(b)..a.max(b) + 1,
                (None, Some(b)) => b..b + 1,
                _ => return,
            };
            self.choosing = true;
            self.picked.extend(self.list.keys(lines));
        } else if with.command || self.choosing {
            if !std::mem::replace(&mut self.choosing, true) {
                // The word clicked before this one is chosen too.
                self.picked = from.filter(|m| *m != k).into_iter().collect();
            }
            return self.tick(k);
        }
        // Shift keeps its first end: the next Shift+click chooses from there again.
        if !with.shift || !self.marked {
            (self.mark, self.marked) = (Some(k), true);
        }
    }

    // ------------------------------------------------------------ the line of a word

    /// Opens a line to type in. `false`: another one has something typed in it, and that isn't thrown away.
    fn open_line(&mut self, ctx: &Context, of: LineOf) -> bool {
        if let Some(line) = &mut self.line
            && (line.typed() || line.of == of)
        {
            if line.of != of {
                line.why = Some("Save or cancel this word first.".into());
            }
            self.show = line.word().map(|(k, _)| k.to_string());
            self.give_keyboard(ctx, At::Line);
            return false;
        }
        self.lines += 1;
        let text = if let LineOf::Edit(_, was) = &of { was.clone() } else { String::new() };
        self.line = Some(Line { of, text, why: None, id: Id::unique(("starbase_dictionary_line", self.lines)) });
        self.give_keyboard(ctx, At::Line);
        true
    }

    fn close_line(&mut self, ctx: &Context) {
        self.line = None;
        self.give_keyboard(ctx, At::List);
    }

    fn edit(&mut self, ctx: &Context, k: &str, book: &Book) {
        let Some(e) = book.words().get(k) else { return };
        if self.open_line(ctx, LineOf::Edit(k.to_string(), e.text.clone())) {
            self.end_choice();
            (self.mark, self.marked, self.show) = (Some(k.to_string()), true, Some(k.to_string()));
        }
    }

    fn save(&mut self, ctx: &Context, book: &mut Book, shelf: &dyn Shelf) {
        let now = ctx.input(|i| i.time);
        let Some(line) = self.line.clone() else { return };
        let text = line.text.trim();
        let found = word_lists::split(text);
        let refused = match (&line.of, found.words.as_slice()) {
            _ if text.is_empty() => Some("Type a word first.".to_string()),
            (LineOf::Edit(_, was), _) if text == was => {
                return self.close_line(ctx);
            }
            (LineOf::Add, [word]) if found.unfit == 0 => {
                let there = book.words().get(&key(word)).map(|e| e.text.clone());
                if let Some(there) = there {
                    self.show_word(&key(&there));
                    Some(format!("{} is in your dictionary already.", quoted(&there)))
                } else {
                    self.add_one(word, book, shelf).err()
                }
            }
            (LineOf::Add, []) => Some(Entry::new(text).check().err().unwrap_or("That isn't a word.").to_string()),
            (LineOf::Add, _) => {
                let Some(left) = self.add_many(now, &found, book, shelf) else {
                    return self.give_keyboard(ctx, At::Line);
                };
                if let (Some(line), false) = (&mut self.line, left.is_empty()) {
                    let these = if left.len() == 1 { "This word was".into() } else { format!("These {} were", count(left.len())) };
                    line.text = left.join(" ");
                    line.why = Some(format!("Your dictionary is full ({}). {these} not added.", count(MAX_WORDS)));
                    return self.give_keyboard(ctx, At::Line);
                }
                None
            }
            (LineOf::Edit(..) | LineOf::Gone(..), _) if text.contains(word_lists::separates) => {
                Some("One word at a time: a space or a comma ends a word.".into())
            }
            (LineOf::Edit(..) | LineOf::Gone(..), []) => Some(Entry::new(text).check().err().unwrap_or("That isn't a word.").to_string()),
            (LineOf::Edit(k, was), _) => match self.change(now, k, was, text, book, shelf) {
                Ok(()) => return self.close_line(ctx),
                Err(why) => Some(why),
            },
            (LineOf::Gone(..), _) if book.words().contains_key(&key(text)) => {
                self.show_word(&key(text));
                return self.close_line(ctx);
            }
            (LineOf::Gone(..), _) => match self.add_one(text, book, shelf) {
                Ok(()) => return self.close_line(ctx),
                Err(why) => Some(why),
            },
        };
        if let Some(line) = &mut self.line {
            if refused.is_none() {
                line.text.clear();
            }
            line.why = refused;
        }
        self.give_keyboard(ctx, At::Line);
    }

    /// Spells a word differently.
    fn change(&mut self, now: f64, k: &str, was: &str, text: &str, book: &mut Book, shelf: &dyn Shelf) -> Result<(), String> {
        let Some(there) = book.words().get(k).map(|e| e.text.clone()) else {
            if let Some(line) = &mut self.line {
                line.of = LineOf::Gone(k.to_string(), was.to_string());
            }
            return Err(format!("{} is not in your dictionary any more. Add this as a new word?", quoted(was)));
        };
        let new = key(text);
        let other = book.words().get(&new).filter(|_| new != k).map(|e| e.text.clone());
        if there != text {
            let Some(id) = book.edit(&there, text, shelf) else {
                return Err(book.take_news().unwrap_or_else(|| "That word can't be kept.".into()));
            };
            self.undos.push((id, vec![there.clone()]));
            let says = match other {
                Some(other) => format!("{} was in your dictionary already, so {} was removed", quoted(&other), quoted(&there)),
                None => format!("Changed {} to {}", quoted(&there), quoted(text)),
            };
            self.say(now, &says, Some(id));
        }
        self.show_word(&new);
        Ok(())
    }

    fn add_one(&mut self, word: &str, book: &mut Book, shelf: &dyn Shelf) -> Result<(), String> {
        if book.words().len() >= MAX_WORDS {
            return Err(FULL.into());
        }
        let Some(id) = book.add(&[Entry::new(word)], shelf) else {
            return Err(book.take_news().unwrap_or_else(|| "That word can't be kept.".into()));
        };
        self.undos.push((id, vec![word.to_string()]));
        // The bar would offer to undo something else.
        self.bar = None;
        self.show_word(&key(word));
        Ok(())
    }

    /// Adds what fits of a text or a file, the first words first, and says what became of the rest. Gives the
    /// words that did not fit; `None`: nothing was added.
    fn add_many(&mut self, now: f64, found: &Found, book: &mut Book, shelf: &dyn Shelf) -> Option<Vec<String>> {
        let mut new: Vec<Entry> = found.words.iter().filter(|w| !book.words().contains_key(&key(w))).map(|w| Entry::new(w)).collect();
        let had = found.words.len() - new.len();
        let added = new.len().min(MAX_WORDS.saturating_sub(book.words().len()));
        let full: Vec<String> = new.split_off(added).into_iter().map(|e| e.text).collect();
        let left = found.unfit + full.len();
        let id = book.add(&new, shelf);
        // What the book says about it is in the words below.
        book.take_news();
        let were = |n: usize| if n == 1 { "1 was".to_string() } else { format!("{} were", thousands(n as u64)) };
        let mut says = if added == 0 { "No words were added.".into() } else { format!("Added {}.", count(added)) };
        if had > 0 {
            says += &format!(" {} already there.", were(had));
        }
        if left > 0 {
            says += &format!(" {} left out.", were(left));
        }
        if !full.is_empty() {
            says += &format!(" Your dictionary is full ({} words).", thousands(MAX_WORDS as u64));
        }
        if let Some(id) = id {
            self.undos.push((id, new.iter().map(|e| e.text.clone()).collect()));
        }
        self.say(now, &says, id);
        id.map(|_| full)
    }

    /// Scrolls to a word and marks it; nobody clicked it, so it is no start for Shift+click.
    fn show_word(&mut self, k: &str) {
        if !fold(k).contains(&fold(&self.find)) {
            self.find.clear();
        }
        (self.mark, self.marked, self.show) = (Some(k.to_string()), false, Some(k.to_string()));
    }

    fn take_files(&mut self, now: f64, book: &mut Book, shelf: &dyn Shelf) {
        let files = std::mem::take(&mut *self.inbox.0.borrow_mut());
        for file in files {
            if locked(book) {
                self.say(now, "Nothing was imported: your dictionary can't be changed now.", None);
                continue;
            }
            match file.and_then(|(name, bytes)| word_lists::from_file(&name, &bytes)) {
                Ok(found) => {
                    self.add_many(now, &found, book, shelf);
                }
                Err(why) => self.say(now, &format!("Nothing was imported. {why}"), None),
            }
        }
    }

    // ------------------------------------------------------------ removing and undoing

    /// Removes words at once; asks first when some of them can't be seen.
    fn remove(&mut self, now: f64, keys: BTreeSet<String>, book: &mut Book, shelf: &dyn Shelf) {
        let keys: BTreeSet<String> = keys.into_iter().filter(|k| book.words().contains_key(k)).collect();
        if keys.is_subset(&self.seen) {
            self.remove_now(now, &keys, book, shelf);
        } else {
            self.ask = Some(keys);
        }
    }

    fn remove_now(&mut self, now: f64, keys: &BTreeSet<String>, book: &mut Book, shelf: &dyn Shelf) {
        let words: Vec<String> = keys.iter().filter_map(|k| book.words().get(k)).map(|e| e.text.clone()).collect();
        let Some(id) = book.remove_all(&words, shelf) else { return };
        // The next word is marked, for the next Delete.
        let next = self.mark.clone().filter(|m| keys.contains(m)).and_then(|m| self.list.find(&m)).and_then(|at| {
            let stays = |i: &usize| self.list.at(*i).is_some_and(|r| !keys.contains(&r.key));
            (at..self.list.items.len()).find(stays).or_else(|| (0..at).rev().find(stays))
        });
        if let Some(k) = next.and_then(|i| self.list.at(i)).map(|r| r.key.clone()) {
            (self.mark, self.show) = (Some(k.clone()), Some(k));
        }
        self.end_choice();
        self.say(now, &format!("Removed {}", quoted_or_count(&words)), Some(id));
        self.undos.push((id, words));
    }

    /// Reverses this change, or the last one made here.
    fn undo(&mut self, now: f64, which: Option<u64>, book: &mut Book, shelf: &dyn Shelf) {
        self.bar = None;
        let last = self.undos.len().checked_sub(1);
        let at = which.map_or(last, |id| self.undos.iter().position(|(i, _)| *i == id));
        let Some((id, words)) = at.map(|at| self.undos.remove(at)) else { return };
        if !book.undo(id, shelf) {
            let says = book.take_news().unwrap_or_else(|| "There was nothing left to undo.".into());
            return self.say(now, &says, None);
        }
        if let Some(k) = words.iter().map(|w| key(w)).find(|k| book.words().contains_key(k)) {
            self.show_word(&k);
        }
    }

    fn question(&mut self, ctx: &Context, parts: &DictionaryParts, book: &mut Book, shelf: &dyn Shelf) {
        let Some(keys) = self.ask.clone() else { return };
        let words: Vec<String> = keys.iter().filter_map(|k| book.words().get(k)).map(|e| e.text.clone()).collect();
        let hidden = keys.difference(&self.seen).count();
        let line = match (words.len(), hidden) {
            (1, _) => "You can't see it in the list now.".to_string(),
            (n, h) if n == h => "You can't see them in the list now.".into(),
            (_, 1) => "One of them can't be seen in the list now.".into(),
            (_, h) => format!("{} of them can't be seen in the list now.", thousands(h as u64)),
        };
        let title = format!("Remove {}?", quoted_or_count(&words));
        let (answer, rects) = super::question_dialog(ctx, parts.look, "dictionary_remove", &title, &line, "Cancel", "Remove");
        for (name, r) in ["dict:ask-cancel", "dict:ask-remove"].into_iter().zip(rects) {
            (parts.target)(ctx, name, r);
        }
        match answer {
            Confirm::Open => {}
            Confirm::Cancel => self.ask = None,
            Confirm::Yes => {
                self.ask = None;
                self.remove_now(ctx.input(|i| i.time), &keys, book, shelf);
            }
        }
    }

    /// `undo` = the change that the bar's Undo reverses.
    fn say(&mut self, now: f64, words: &str, undo: Option<u64>) {
        self.bar = Some(Message::new(now, "dictionary", words, undo.map(|_| "Undo")));
        self.bar_undo = undo;
    }

    /// Something the book has to say. It doesn't take the Undo of the last change away.
    fn say_news(&mut self, now: f64, news: String) {
        match self.bar.take().filter(|b| b.action.is_some() && now < b.until) {
            Some(b) => {
                let end = if b.text.ends_with('.') { "" } else { "." };
                self.say(now, &format!("{}{end} {news}", b.text), self.bar_undo);
            }
            None => self.say(now, &news, None),
        }
    }
}

/// What a key does where the keyboard is; `None` = it is typed there, or a button's own.
fn what_it_does(e: &Event, at: At, choosing: bool, locked: bool) -> Option<Do> {
    let Event::Key { key, pressed: true, repeat, modifiers: m, .. } = e else { return None };
    let plain = !m.any();
    let command = m.command && !m.shift && !m.alt;
    // Holding a key down moves through the list; it does nothing else twice.
    let once = |does: Do| Some(if *repeat { Do::Nothing } else { does });
    match (at, *key) {
        (_, Key::Escape) if plain => once(Do::Escape),
        _ if locked => None,
        (At::Line, Key::Enter) if !m.command && !m.alt => once(Do::Enter),
        (At::Find, Key::Enter) => Some(Do::Nothing),
        (At::Find, Key::ArrowDown) if plain => Some(Do::ToList),
        (At::List | At::Button, Key::A) if command => once(Do::All),
        (At::List | At::Button, Key::Z) if command => once(Do::Undo),
        (At::List, _) if !plain => None,
        (At::List, Key::ArrowDown) => Some(Do::Move(1)),
        (At::List, Key::ArrowUp) => Some(Do::Move(-1)),
        (At::List, Key::PageDown) => Some(Do::Move(8)),
        (At::List, Key::PageUp) => Some(Do::Move(-8)),
        (At::List, Key::Home) => Some(Do::First),
        (At::List, Key::End) => Some(Do::Last),
        (At::List, Key::Enter | Key::F2) if !choosing => once(Do::Edit),
        (At::List, Key::Space | Key::Enter) if choosing => once(Do::Tick),
        (At::List, Key::Delete) => once(Do::Remove),
        _ => None,
    }
}

mod draw;
mod list;

use list::{List, day_words};

#[cfg(test)]
#[path = "dictionary_tests.rs"]
mod tests;
