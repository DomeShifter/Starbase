//! Card 583: words somebody typed and that are saved nowhere yet, and what a text field does with its words.
//!
//! Every shared field ([`crate::ui::text_field`] and the others, not the search boxes) takes a [`Kept`]: a new
//! field doesn't compile until its maker chose one of these:
//! - [`Draft`]: words somebody would miss. It is on this tab's list as long as they are half written, so leaving
//!   the page and signing out ask first ([`half_written`]).
//! - [`Search`]: nothing to lose.
//! - [`SavedAsTyped`]: each letter goes into the document or the page's own save at once, and that one asks.
//! - [`WindowField`]: a short value (a name, a range, a number, a password) in a window with its own button. Those
//!   words go with the page, without a question. Not for a sentence somebody thought about.
//!
//! An app that dresses a box itself starts from [`edit_line`] or [`edit_lines`], with the same choice.
//! A helper that draws a field for others takes `&mut dyn Kept` and passes the choice on: it never makes it.
//!
//! What this does not do:
//! - A draft knows no document and no person: the words are this tab's, whoever is signed in and whatever is open.
//! - They are kept in memory only. Leaving asks; it doesn't bring them back.
//! - The editors' own boxes (a cell, a text box, a section's name) take a plain text and aren't on the list. A
//!   page names those itself (`engine` in [`SignOutQuestion::ui`]).

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::ops::Range;
use std::rc::Rc;

use egui::text::CharIndex;
use egui::{Event, TextBuffer};

use crate::ui::{Confirm, Look, confirm_dialog_at};

thread_local! {
    /// The half-written ones, the last one changed at the end.
    static LIST: RefCell<Vec<Words>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
    /// When the person last typed or pressed something anywhere in the page, as [`SignOutQuestion::ui`] sees it.
    static TOUCHED: Cell<u64> = const { Cell::new(0) };
    /// The last press of the pointer: what [`TOUCHED`] was before it and became by it.
    static PRESS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
    static GIVEN_UP: Cell<Option<Agreed>> = const { Cell::new(None) };
    /// The browser asked again after Sign out's yes, for what came after it.
    static ASKED_AGAIN: Cell<bool> = const { Cell::new(false) };
}

struct Words {
    id: u64,
    what: &'static str,
    /// Counts up over the whole tab: when they changed last.
    changed: u64,
}

fn next() -> u64 {
    NEXT.with(|n| n.replace(n.get() + 1))
}

/// Words being written. The text is private, so it can't change without the list knowing. Move the draft itself:
/// one made anew from its text would take that text for the saved one.
#[derive(Debug)]
pub struct Draft {
    what: &'static str,
    text: String,
    was: String,
    id: u64,
    /// The list belongs to one thread.
    here: PhantomData<Rc<()>>,
}

impl Draft {
    /// New words. `what`: their name in a question ("a comment").
    pub fn empty(what: &'static str) -> Self {
        Self::from_saved(what, String::new())
    }

    /// Begins with words that ARE saved: only a change of them counts. Never words that somebody just typed.
    pub fn from_saved(what: &'static str, saved: impl Into<String>) -> Self {
        let was = saved.into();
        Self { what, text: was.clone(), was, id: next(), here: PhantomData }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The words it began with.
    pub fn saved(&self) -> &str {
        &self.was
    }

    /// Something would be lost with it: not blank, and not what was saved.
    pub fn typed(&self) -> bool {
        !self.text.trim().is_empty() && self.text != self.was
    }

    fn list(&self) {
        // `try_with`: a draft can go while its thread ends.
        let _ = LIST.try_with(|l| {
            let mut l = l.borrow_mut();
            l.retain(|w| w.id != self.id);
            if self.typed() {
                l.push(Words { id: self.id, what: self.what, changed: next() });
            }
        });
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        self.text.clear();
        self.list();
    }
}

impl TextBuffer for Draft {
    fn is_mutable(&self) -> bool {
        true
    }
    fn as_str(&self) -> &str {
        &self.text
    }
    fn insert_text(&mut self, text: &str, at: CharIndex) -> usize {
        let n = self.text.insert_text(text, at);
        self.list();
        n
    }
    fn delete_char_range(&mut self, range: Range<CharIndex>) {
        self.text.delete_char_range(range);
        self.list();
    }
    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Self>()
    }
}

/// The name of what is half written anywhere in this tab, the last one changed: "a comment".
pub fn half_written() -> Option<&'static str> {
    LIST.with(|l| l.borrow().last().map(|w| w.what))
}

/// For the page's own question before it is left. `unsaved`: anything else the page would lose. What the person
/// just gave up in [`SignOutQuestion`] doesn't count, once; what they did after that does.
pub fn asks_on_leaving(unsaved: bool) -> bool {
    let given_up = GIVEN_UP.take();
    let (before, rest) = given_up.as_ref().map_or((0, false), |a| (a.before, a.rest && TOUCHED.get() < a.before));
    let asks = LIST.with(|l| l.borrow().iter().any(|w| w.changed >= before)) || (unsaved && !rest);
    if given_up.is_some() {
        ASKED_AGAIN.set(asks);
    }
    asks
}

/// Whether the browser asked while signing out: only then can somebody have chosen to stay on the page.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub(crate) fn asked_again() -> bool {
    ASKED_AGAIN.get()
}

/// The last press only closed a message: it changed nothing that could be lost.
pub(crate) fn press_closed_a_message() {
    let (before, by_it) = PRESS.get();
    if TOUCHED.get() == by_it {
        TOUCHED.set(before);
    }
}

pub(crate) mod sealed {
    pub trait Sealed {
        fn buffer(&mut self) -> &mut dyn egui::TextBuffer;
    }
}

/// What a shared text field takes: the text, and what becomes of it (see the top of this file).
pub trait Kept: sealed::Sealed {}

/// See the top of this file.
pub struct Search<'a>(pub &'a mut dyn TextBuffer);
/// See the top of this file.
pub struct SavedAsTyped<'a>(pub &'a mut dyn TextBuffer);
/// See the top of this file.
pub struct WindowField<'a>(pub &'a mut dyn TextBuffer);

macro_rules! kept {
    ($($of:ty, $self:ident => $buffer:expr;)*) => {$(
        impl sealed::Sealed for $of {
            fn buffer(&mut $self) -> &mut dyn TextBuffer {
                $buffer
            }
        }
        impl Kept for $of {}
    )*};
}
kept! {
    Draft, self => self;
    Search<'_>, self => &mut *self.0;
    SavedAsTyped<'_>, self => &mut *self.0;
    WindowField<'_>, self => &mut *self.0;
}

/// The one line to type in, for a box an app dresses itself ([`crate::ui::text_field`] is the ready one).
pub fn edit_line<'t>(text: &'t mut (dyn Kept + 't)) -> egui::TextEdit<'t> {
    egui::TextEdit::singleline(text.buffer())
}

/// [`edit_line`] with several lines.
pub fn edit_lines<'t>(text: &'t mut (dyn Kept + 't)) -> egui::TextEdit<'t> {
    egui::TextEdit::multiline(text.buffer())
}

/// Signing out was agreed to: only [`SignOutQuestion`] makes one, so no page can sign out without asking.
#[must_use]
#[derive(Debug)]
pub struct Agreed {
    /// Words changed after the answer weren't asked about.
    before: u64,
    /// The question was also about something that isn't on the list.
    rest: bool,
}

impl Agreed {
    /// The browser needn't ask again about what was given up. Only just before the page goes to another address.
    pub fn let_through_once(self) {
        GIVEN_UP.set(Some(self));
        ASKED_AGAIN.set(false);
    }
}

/// Sign out, chosen in the account menu: asks first when something would be lost.
#[derive(Default)]
pub struct SignOutQuestion {
    open: bool,
}

impl SignOutQuestion {
    /// The row in the account menu. [`Self::ui`] does the rest.
    pub fn chosen(&mut self, ctx: &egui::Context) {
        self.open = true;
        ctx.request_repaint();
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Every frame. Gives the answer once: at once when nothing would be lost, also when the last save arrives while
    /// it asks. `engine`: words half written in a box that can't be a [`Draft`]. `unsaved`: changes not saved yet.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        look: &Look,
        engine: Option<&'static str>,
        unsaved: bool,
        target: impl Fn(&egui::Context, &str, egui::Rect),
    ) -> Option<Agreed> {
        // Before the answer is made: the press that says yes is no change after it.
        let touches = |e: &Event| match e {
            Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) => true,
            Event::Key { pressed, repeat, .. } => *pressed && !repeat,
            Event::PointerButton { pressed, .. } => *pressed,
            _ => false,
        };
        for e in ctx.input(|i| i.events.iter().filter(|e| touches(e)).cloned().collect::<Vec<_>>()) {
            let before = TOUCHED.replace(next());
            if matches!(e, Event::PointerButton { .. }) {
                PRESS.set((before, TOUCHED.get()));
            }
        }
        if !self.open {
            return None;
        }
        let line = match (half_written().or(engine), unsaved) {
            (None, false) => None,
            (Some(what), false) => Some(format!("You are still writing {what}. Sign out and lose it?")),
            (None, true) => Some("Your last changes aren't saved yet. Sign out and lose them?".to_string()),
            (Some(what), true) => Some(format!("You are still writing {what}, and your last changes aren't saved yet. Sign out and lose both?")),
        };
        let answer = line.map_or(Confirm::Yes, |line| {
            let (answer, buttons) = confirm_dialog_at(ctx, look, "sign out", "Sign out?", &line, "Sign out");
            for (name, r) in ["signout:Cancel", "signout:Sign out"].into_iter().zip(buttons) {
                target(ctx, name, r);
            }
            answer
        });
        if answer != Confirm::Open {
            self.open = false;
            ctx.request_repaint();
        }
        (answer == Confirm::Yes).then(|| Agreed { before: next(), rest: unsaved || engine.is_some() })
    }
}
