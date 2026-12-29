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

use crate::ui::{Confirm, Look, confirm_dialog_at, message_bar, question_dialog_later};
use crate::unsent::{Browser, Copy, Left, Me, Sends, Store, delete, left, listed};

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
    /// The last yes, until it is used or taken back ([`withdraw`]): the server's answer can come late.
    static AGREED: RefCell<Option<Agreed>> = const { RefCell::new(None) };
    /// The page holds something that isn't saved, as [`SignOutQuestion::ui`] last saw it.
    static UNSAVED: Cell<bool> = const { Cell::new(false) };
    static REFUSED: RefCell<Refused> = const { RefCell::new(Refused::No) };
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
#[cfg_attr(not(feature = "history-client"), allow(dead_code, reason = "`browser_file` uses it"))]
pub struct Agreed {
    /// Words changed after the answer weren't asked about.
    before: u64,
    /// The question was also about something that isn't on the list.
    rest: bool,
    /// What was shown and may be deleted from this browser; `None`: nothing was.
    shown: Option<Left>,
    me: Me,
    /// This page's own keys ([`crate::unsent::Kept::keys`]).
    own: Vec<String>,
}

/// The owner of the message bar's words about signing out.
pub(crate) const BAR: &str = "sign out";

/// Signing out was asked for anew, or they chose to stay: a yes given before counts no more.
pub(crate) fn withdraw() {
    AGREED.take();
}

/// Who is signed in now, as far as this page knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SignedIn {
    /// The page's own person, or nobody.
    Own,
    /// Somebody else, in the words of [`crate::page_person::refused`].
    Other(String),
    /// The server is being asked.
    Asked,
    /// It gave no answer.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
    Unknown,
}

/// Signing out belongs to the person whose page it is. Once it was refused because somebody else was signed in, the
/// next press asks the server who is now, before any window opens.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    No,
    Yes,
    /// The number of the question that is on its way.
    Asked(u64),
    Answered(SignedIn),
}

impl Refused {
    /// Every frame while signing out is chosen. `heard`: what a reply said about somebody else.
    pub(crate) fn signed_in(&mut self, heard: Option<String>, ask: impl FnOnce(u64)) -> SignedIn {
        if let Some(words) = heard {
            *self = Self::Yes;
            return SignedIn::Other(words);
        }
        match std::mem::replace(self, Self::No) {
            Self::No | Self::Answered(SignedIn::Own) => return SignedIn::Own,
            Self::Answered(who) => {
                *self = Self::Yes;
                return who;
            }
            Self::Asked(number) => *self = Self::Asked(number),
            Self::Yes => {
                let number = next();
                *self = Self::Asked(number);
                ask(number);
            }
        }
        SignedIn::Asked
    }

    /// The answer to question `number`; one to an older question counts no more.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
    pub(crate) fn answered(&mut self, number: u64, who: SignedIn) {
        if *self == Self::Asked(number) {
            *self = Self::Answered(who);
        }
    }
}

/// The server refused to sign out: somebody else is signed in.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub(crate) fn refused() {
    withdraw();
    REFUSED.set(Refused::Yes);
}

/// [`Refused::answered`] for this page.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub(crate) fn answered(number: u64, who: SignedIn) {
    REFUSED.with(|r| r.borrow_mut().answered(number, who));
}

/// `home`: as in [`SignOutQuestion::chosen`].
#[cfg_attr(not(all(target_arch = "wasm32", feature = "history-client")), allow(unused_variables, reason = "only the browser asks"))]
fn signed_in(ctx: &egui::Context, home: &str) -> SignedIn {
    let ask = |number: u64| {
        #[cfg(all(target_arch = "wasm32", feature = "history-client"))]
        crate::browser_file::ask_who(ctx, home, number);
    };
    REFUSED.with(|r| r.borrow_mut().signed_in(crate::page_person::somebody_else_once(), ask))
}

/// The yes that counts now, for an answer of the server that may come late.
#[cfg_attr(not(feature = "history-client"), allow(dead_code, reason = "`browser_file` uses it"))]
pub(crate) fn agreed_to(agreed: Agreed) {
    AGREED.set(Some(agreed));
}

/// Something may be deleted when the server's answer comes: until then the browser asks before the page is left.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub(crate) fn deletes() -> bool {
    AGREED.with(|a| a.borrow().as_ref().is_some_and(|a| a.shown.is_some()))
}

/// Said when signing out didn't work. An answer can be lost too, so it doesn't say "still signed in". A yes to losing
/// a document's changes counts no more: a late answer of the server deletes nothing, and the page stays.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub(crate) fn could_not(store: &dyn Store, me: &Me) -> String {
    AGREED.with(|a| a.borrow_mut().take_if(|a| a.shown.is_some()));
    format!("Could not sign out. Check the connection and try again.{}", still_here(store, me))
}

/// The end of a sentence that says why nobody was signed out.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "the browser's"))]
pub(crate) fn still_here(store: &dyn Store, me: &Me) -> &'static str {
    if left(store, me, &[]) == Left::default() { "" } else { " Your unsent changes are still in this browser." }
}

/// The server ended the session of `me`: deletes what was agreed to, unless that was taken back or somebody else is
/// signed in (`other`), and looks what is left. The page may go (`Ok`), or stays and says why.
#[cfg_attr(not(feature = "history-client"), allow(dead_code, reason = "`browser_file` uses it"))]
pub(crate) fn signed_out(store: &dyn Store, me: &Me, other: bool, mark: &str) -> Result<Agreed, String> {
    let agreed = AGREED.take().filter(|_| !other);
    let left = match &agreed {
        Some(Agreed { before, shown: Some(shown), me, own, .. }) => {
            // Words typed after the yes weren't asked about.
            let own = if TOUCHED.get() < *before { &own[..] } else { &[] };
            delete(store, me, shown, own, mark)
        }
        _ => left(store, me, &[]),
    };
    let names = listed(&left.names(None, &[]));
    match agreed {
        Some(agreed) if names.is_empty() => Ok(agreed),
        Some(Agreed { shown: Some(_), .. }) => Err(format!("You are signed out, but changes to {names} are still in this browser.")),
        _ if left != Left::default() => Err("You are signed out. Your unsent changes are still in this browser.".into()),
        _ if UNSAVED.get() || half_written().is_some() => Err(ONLY_HERE.into()),
        _ => Err("You are signed out.".into()),
    }
}

/// They are signed out and still on the page.
#[cfg_attr(not(feature = "history-client"), allow(dead_code, reason = "`browser_file` uses it"))]
pub(crate) const ONLY_HERE: &str = "You are signed out. What you typed is only on this page.";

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
    /// What this browser keeps, as the window shows it. Read when it opens and at the press: it can be megabytes.
    shown: Option<Left>,
    /// The page's document had something unsent when that was read.
    unsent: bool,
    /// What Stay sends, as the window's button says it.
    sends: Sends,
    stayed: Option<bool>,
    home: &'static str,
    /// "Checking who is signed in" was said.
    checking: bool,
}

/// The page's own document, for [`SignOutQuestion::ui_with`].
#[derive(Clone, Debug, Default)]
pub struct ThisDocument {
    pub name: String,
    /// [`crate::unsent::Kept::keys`].
    pub keys: Vec<String>,
    /// [`crate::unsent::Kept::stay_sends`], as it is now.
    pub sends: Sends,
    /// Something in it may not be on the server.
    pub unsent: bool,
    /// Words that can't be saved any more, in the page's own sentence.
    pub lost: Option<String>,
}

/// Where the question looks, and for whom.
pub(crate) struct Here<'a> {
    pub store: &'a dyn Store,
    pub me: Me,
    pub signed_in: SignedIn,
}

/// Whose page this is.
pub(crate) fn me() -> Me {
    #[cfg(target_arch = "wasm32")]
    return Me { account: crate::page_person::account(), name: crate::page_person::current() };
    #[cfg(not(target_arch = "wasm32"))]
    Me::default()
}

impl SignOutQuestion {
    /// The row in the account menu. [`Self::ui`] does the rest. `home`: the way from this page to the home page ("" is
    /// the home page itself).
    pub fn chosen(&mut self, ctx: &egui::Context, home: &'static str) {
        withdraw();
        (self.open, self.shown, self.stayed, self.home) = (true, None, None, home);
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
        self.ui_with(ctx, look, engine, unsaved, &ThisDocument::default(), target)
    }

    /// Stay was pressed: once. Whether the copy of an earlier visit that the bar offers is to be sent too.
    pub fn stayed(&mut self) -> Option<bool> {
        self.stayed.take()
    }

    /// [`Self::ui`] for a page whose document's changes are kept in this browser. `unsaved` is then about anything
    /// but the document.
    pub fn ui_with(
        &mut self,
        ctx: &egui::Context,
        look: &Look,
        engine: Option<&'static str>,
        unsaved: bool,
        this: &ThisDocument,
        target: impl Fn(&egui::Context, &str, egui::Rect),
    ) -> Option<Agreed> {
        let signed_in = if self.open { signed_in(ctx, self.home) } else { SignedIn::Own };
        let here = Here { store: &Browser, me: me(), signed_in };
        self.ui_in(ctx, look, engine, unsaved, this, &here, target)
    }

    #[allow(clippy::too_many_arguments, reason = "`ui_with` and the place to look")]
    pub(crate) fn ui_in(
        &mut self,
        ctx: &egui::Context,
        look: &Look,
        engine: Option<&'static str>,
        unsaved: bool,
        this: &ThisDocument,
        here: &Here<'_>,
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
        let rest = unsaved || engine.is_some() || this.unsent || this.lost.is_some();
        UNSAVED.set(rest);
        if !self.open {
            return None;
        }
        let asked_before = std::mem::replace(&mut self.checking, here.signed_in == SignedIn::Asked);
        let why_not = match &here.signed_in {
            SignedIn::Own => None,
            SignedIn::Asked if asked_before => return None,
            SignedIn::Asked => Some("Checking who is signed in…".to_string()),
            // Signing out now would end the other one's session.
            SignedIn::Other(words) => Some(words.clone()),
            SignedIn::Unknown => Some(could_not(here.store, &here.me)),
        };
        if let Some(words) = why_not {
            self.open = self.checking;
            message_bar::say_until_closed(ctx, BAR, &words);
            return None;
        }
        if asked_before {
            message_bar::clear(ctx, BAR);
        }
        if self.unsent && !this.unsent {
            // Just sent: its copy is gone.
            self.shown = None;
        }
        self.unsent = this.unsent;
        let shown = self.shown.take().unwrap_or_else(|| {
            self.sends = this.sends.clone();
            left(here.store, &here.me, &this.keys)
        });
        let agreed = |shown: Option<Left>| Agreed {
            before: next(),
            rest,
            shown,
            me: here.me.clone(),
            own: if this.unsent { this.keys.clone() } else { Vec::new() },
        };
        if this.unsent || this.lost.is_some() || shown != Left::default() {
            let (picked, closed) = unsent_window(ctx, look, half_written().or(engine), unsaved, this, &shown, &self.sends, target);
            if closed || picked == Some(STAY) {
                self.open = false;
                if picked == Some(STAY) {
                    let mut sends = this.sends.clone();
                    // Another copy than the button was about isn't sent.
                    sends.earlier.take_if(|key| self.sends.earlier.as_ref() != Some(key));
                    self.stayed = Some(sends.earlier.is_some());
                    let words = stay_words(this, &left(here.store, &here.me, &this.keys), &sends);
                    if !words.is_empty() {
                        message_bar::say_until_closed(ctx, BAR, &words);
                    }
                }
                ctx.request_repaint();
                return None;
            }
            if picked.is_none() {
                self.shown = Some(shown);
                return None;
            }
            let now = left(here.store, &here.me, &this.keys);
            // Its own copy may have come or grown since: that is the document the window named.
            let of_others = |l: &Left| l.copies.iter().filter(|c| !this.unsent || !this.keys.contains(&c.key)).cloned().collect::<Vec<_>>();
            if now.others != shown.others || of_others(&now) != of_others(&shown) {
                (self.shown, self.sends) = (Some(now), this.sends.clone());
                ctx.request_repaint();
                return None;
            }
            self.open = false;
            ctx.request_repaint();
            return Some(agreed((this.unsent || !now.copies.is_empty()).then_some(now)));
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
        self.shown = match answer {
            Confirm::Open => Some(shown),
            // Something may have been kept since it asked.
            Confirm::Yes => Some(left(here.store, &here.me, &this.keys)).filter(|now| *now != Left::default()),
            Confirm::Cancel => None,
        };
        if answer == Confirm::Yes && self.shown.is_some() {
            self.sends = this.sends.clone();
            ctx.request_repaint();
            return None;
        }
        if answer != Confirm::Open {
            self.open = false;
            ctx.request_repaint();
        }
        (answer == Confirm::Yes).then(|| agreed(None))
    }
}

/// What Stay doesn't send: other documents, to be opened, and copies of the open one.
fn stay_words(this: &ThisDocument, now: &Left, sends: &Sends) -> String {
    let others = &now.to_be_sent().names(Some(""), &this.keys)[1..];
    let their = if others.len() == 1 { "its" } else { "their" };
    let open = (!others.is_empty()).then(|| format!("Open {} to send {their} changes.", listed(others)));
    let goes = |c: &Copy| (sends.words && this.keys.contains(&c.key)) || sends.earlier.as_ref() == Some(&c.key) || sends.has_on_the_way(c);
    let other = if *sends == Sends::default() { "Unsent" } else { "Other unsent" };
    let own = now.of_file(&this.keys).any(|c| !goes(c));
    let kept = own.then(|| format!("{other} changes to {} are still in this browser.", listed(&Left::default().names(Some(&this.name), &[]))));
    open.into_iter().chain(kept).collect::<Vec<_>>().join(" ")
}

/// Which button of [`unsent_window`] stays.
const STAY: usize = 1;

/// "Some changes aren't sent yet": which button was pressed, and whether it was closed without one.
#[allow(clippy::too_many_arguments, reason = "one window, one caller")]
fn unsent_window(
    ctx: &egui::Context,
    look: &Look,
    writing: Option<&'static str>,
    unsaved: bool,
    this: &ThisDocument,
    shown: &Left,
    sends: &Sends,
    target: impl Fn(&egui::Context, &str, egui::Rect),
) -> (Option<usize>, bool) {
    let names = shown.names(this.unsent.then_some(this.name.as_str()), &this.keys);
    let mut lines = Vec::new();
    if !names.is_empty() {
        lines.push(format!("Your last changes to {} may not be on the server. If you sign out, they are deleted from this browser.", listed(&names)));
    }
    lines.extend(this.lost.as_ref().cloned());
    match (writing, unsaved) {
        (Some(what), true) => {
            lines.push(format!("You are still writing {what}, and other changes on this page aren't saved yet: both would be lost."))
        }
        (Some(what), false) => lines.push(format!("You are still writing {what}: it would be lost.")),
        (None, true) => lines.push("Other changes on this page aren't saved yet: they would be lost.".into()),
        (None, false) => {}
    }
    if shown.others > 0 {
        let (n, are, they) = if shown.others == 1 {
            ("1 unsent copy".into(), "is", "It stays")
        } else {
            (format!("{} unsent copies", shown.others), "are", "They stay")
        };
        // The one that is open offers its copy already.
        let until = if shown.others_here { "when you sign out" } else { "until you open the document" };
        lines.push(format!("{n} in this browser {are} kept only under your username. {they} here {until}."));
    }
    let out = ["Sign out", "Sign out and delete it here", "Sign out and delete them here"][names.len().min(2)];
    let buttons = [out, if *sends == Sends::default() { "Stay" } else { "Stay and send it" }];
    let mut lines = lines.into_iter();
    let first = lines.next().unwrap_or_default();
    let mut says = first.clone();
    let (picked, rects, closed) =
        question_dialog_later(ctx, look, "sign out unsent", "Some changes aren't sent yet", &first, buttons[0], buttons[1], |ui| {
            for line in lines {
                ui.add_space(crate::current::space::M);
                crate::ui::dim_sentence(ui, look, &line);
                says = format!("{says} {line}");
            }
        });
    for (name, r) in ["signout:Sign out", "signout:Cancel", &format!("signout:says:{says}")].into_iter().zip(rects.iter().chain(rects.first())) {
        target(ctx, name, *r);
    }
    (picked, closed)
}
