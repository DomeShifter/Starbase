//! Card 583: words somebody typed and that are saved nowhere yet, and what a text field does with its words.
//!
//! Every shared field ([`crate::ui::text_field`] and the others, not the search boxes) takes a [`Kept`]: a new
//! field doesn't compile until its maker chose one of these:
//! - [`Draft`]: words somebody would miss. It is on this tab's list as long as they are half written, so leaving
//!   the page and signing out ask first ([`half_written`]).
//! - [`SavedAsTyped`]: every letter goes to the document or to something that saves it and asks by itself.
//! - [`Search`]: nothing to lose.
//! - [`WindowField`]: a short value (a name, a range, a number, a password) in a window with its own button. Those
//!   words go with the page, without a question. Not for a sentence somebody thought about.
//!
//! A helper that draws a field for others takes `&mut dyn Kept` and passes the choice on: it never makes it.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::ops::Range;
use std::rc::Rc;

use egui::TextBuffer;
use egui::text::CharIndex;

use crate::ui::{Confirm, Look, confirm_dialog_at};

thread_local! {
    /// The half-written ones, the last one changed at the end.
    static LIST: RefCell<Vec<(u64, &'static str)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
    static LET_THROUGH: Cell<bool> = const { Cell::new(false) };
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
    /// `what`: its name in a question ("a comment"). `was`: the saved words it begins with, empty for new ones.
    pub fn new(what: &'static str, was: impl Into<String>) -> Self {
        let was = was.into();
        let id = NEXT.with(|n| n.replace(n.get() + 1));
        Self { what, text: was.clone(), was, id, here: PhantomData }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The saved words it began with.
    pub fn was(&self) -> &str {
        &self.was
    }

    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.list();
    }

    /// Something would be lost with it: not blank, and not what was saved.
    pub fn typed(&self) -> bool {
        !self.text.trim().is_empty() && self.text != self.was
    }

    fn list(&self) {
        // `try_with`: a draft can go while its thread ends.
        let _ = LIST.try_with(|l| {
            let mut l = l.borrow_mut();
            l.retain(|(id, _)| *id != self.id);
            if self.typed() {
                l.push((self.id, self.what));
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
    LIST.with(|l| l.borrow().last().map(|(_, what)| *what))
}

/// For the page's own question before it is left. Ask it first, whatever else is unsaved: it also uses up
/// [`let_through_once`].
pub fn asks_on_leaving() -> bool {
    !LET_THROUGH.take() && half_written().is_some()
}

/// The person chose to lose the words and is signed out: the browser needn't ask about them again. Only just
/// before the page goes to another address.
pub fn let_through_once() {
    LET_THROUGH.set(true);
}

pub(crate) mod sealed {
    pub trait Sealed {
        fn buffer(&mut self) -> &mut dyn egui::TextBuffer;
    }
}

/// What a shared text field takes: the text, and what becomes of it (see the top of this file).
pub trait Kept: sealed::Sealed {}

/// See the top of this file.
pub struct SavedAsTyped<'a>(pub &'a mut dyn TextBuffer);
/// See the top of this file.
pub struct Search<'a>(pub &'a mut dyn TextBuffer);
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
    SavedAsTyped<'_>, self => &mut *self.0;
    Search<'_>, self => &mut *self.0;
    WindowField<'_>, self => &mut *self.0;
}
// Sheets' fields haven't all chosen yet.
#[cfg(feature = "unsorted-fields")]
kept! { String, self => self; }

/// Sign out, chosen in the account menu: asks first when something is half written.
#[derive(Default)]
pub struct SignOutQuestion(Option<&'static str>);

impl SignOutQuestion {
    /// True: nothing is half written, sign out now. Else [`Self::ui`] asks.
    pub fn chosen(&mut self) -> bool {
        self.0 = half_written();
        self.0.is_none()
    }

    /// Every frame. True once: sign out, and the words may go.
    pub fn ui(&mut self, ctx: &egui::Context, look: &Look, target: impl Fn(&egui::Context, &str, egui::Rect)) -> bool {
        let Some(what) = self.0 else { return false };
        let line = format!("You are still writing {what}. Sign out and lose it?");
        let (answer, buttons) = confirm_dialog_at(ctx, look, "sign out", "Sign out?", &line, "Sign out");
        for (name, r) in ["signout:Cancel", "signout:Sign out"].into_iter().zip(buttons) {
            target(ctx, name, r);
        }
        if answer != Confirm::Open {
            self.0 = None;
            ctx.request_repaint();
        }
        answer == Confirm::Yes
    }
}
