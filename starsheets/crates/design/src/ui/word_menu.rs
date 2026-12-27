//! A person's own dictionary from the text itself (card 634), the same in every app that checks spelling:
//! the rows of a right-click menu on a word ([`word_rows`]), what they do, and the message afterwards with
//! its Undo ([`WordSays`]). An app says which word it is and draws its own menu around these rows.
//!
//! Only the dictionary changes here, never the text: the message's Undo reverses that one change of the
//! dictionary, and the document's Undo knows nothing about it.

use egui::{Context, Image, Rect, Ui};
use starbase_spell::Language;
use starbase_spell::own_words::{Entry, key, own_word};
use starbase_spell::word_sync::{Book, Shelf};

use super::dictionary::locked;
use super::{Look, menu_row_button, menu_style, message_bar};

/// Who says the messages ([`message_bar::take_action`]).
pub const OWNER: &str = "dictionary";
/// The menu's width: as wide as Sheets' cell menu.
pub const WORD_MENU_WIDTH: f32 = 320.0;
/// What of that isn't the words of a row: the room at both sides, its icon (18), the gap after it, and the two
/// gaps before its (empty) shortcut. With less the row takes two lines.
const NOT_WORDS: f32 = 2.0 * super::MENU_INSET + 18.0 + 14.0;
const WINDOW: &str = "My dictionary";

/// The word a menu is about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WordHere {
    /// As the text writes it.
    pub word: String,
    /// It is marked as misspelt, so it can be added.
    pub marked: bool,
}

/// What somebody chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WordAct {
    /// The word, as the text writes it.
    Add(String),
    /// The word, as it is kept.
    Remove(String),
    /// The window "My dictionary".
    Open,
}

/// What an app brings along.
pub struct WordParts<'a> {
    pub look: &'a Look,
    /// The app's "add", "delete" and "spellcheck" icons.
    pub icon: &'a dyn Fn(&str) -> Option<Image<'static>>,
    /// Told where each row is: `add`, `remove`, `dictionary`.
    pub target: &'a dyn Fn(&Context, &str, Rect),
}

/// A word in a sentence, not longer than `most` letters.
fn quoted_to(word: &str, most: usize) -> String {
    let cut: String = word.chars().take(most).collect();
    let more = if cut.len() < word.len() { "\u{2026}" } else { "" };
    format!("\u{201c}{cut}{more}\u{201d}")
}

/// A word in a sentence, not longer than a line.
pub(super) fn quoted(word: &str) -> String {
    quoted_to(word, 40)
}

/// `Remove “Fenwick” from dictionary` in a row with `room` for its words: a long word is cut, not the rest.
fn remove_label(ui: &Ui, word: &str, room: f32) -> String {
    let label = |most| format!("Remove {} from dictionary", quoted_to(word, most));
    let fits = |most: &usize| super::menu_words_width(ui, &label(*most), crate::current::text::BODY) <= room;
    label((4..=word.chars().count().max(4)).rev().find(fits).unwrap_or(4))
}

/// "Ignore all", where the app's own menu has no row like it (Slides). Says whether it was chosen.
pub fn ignore_row(ui: &mut Ui, look: &Look, icon: Option<egui::Image<'static>>) -> bool {
    ui.scope(|ui| {
        menu_style(ui, look, WORD_MENU_WIDTH);
        ui.add(menu_row_button(icon, "Ignore all", "", look.text)).clicked()
    })
    .inner
}

/// The rows about `here`, in this order: Add to dictionary (`add`: on a marked word, where the app hasn't got
/// that row already), Remove “Fenwick” from dictionary (on one of the person's own words, named as it is
/// kept), My dictionary…. `lang` = the language of the text, if there is a dictionary for it.
pub fn word_rows(ui: &mut Ui, parts: &WordParts, book: &Book, here: &WordHere, lang: Option<Language>, add: bool) -> Option<WordAct> {
    let own = (!here.marked && !locked(book)).then(|| own_word(book.words(), lang, &here.word)).flatten().map(|e| e.text.clone());
    let mut act = None;
    ui.scope(|ui| {
        menu_style(ui, parts.look, WORD_MENU_WIDTH);
        let mut row = |ui: &mut Ui, name: &str, icon: &str, label: &str, hint: &str, does: WordAct| {
            let r = ui.add(menu_row_button((parts.icon)(icon), label, "", parts.look.text));
            (parts.target)(ui.ctx(), name, r.rect);
            super::beside_text::leaves_the_keyboard(ui.ctx(), r.rect);
            if r.on_hover_text(hint).clicked() {
                act = Some(does);
            }
        };
        if here.marked && add {
            let hint = format!("Never mark {} again, in any app", quoted(&here.word));
            row(ui, "add", "add", "Add to dictionary", &hint, WordAct::Add(here.word.clone()));
        }
        if let Some(own) = own {
            let label = remove_label(ui, &own, WORD_MENU_WIDTH - NOT_WORDS);
            row(ui, "remove", "delete", &label, &format!("Mark {} as misspelt again, in every app", quoted(&own)), WordAct::Remove(own.clone()));
        }
        row(ui, "dictionary", "spellcheck", "My dictionary\u{2026}", "Look through, change or remove the words you added", WordAct::Open);
    });
    act
}

/// Does what was chosen, says it, and answers the message's buttons.
#[derive(Debug, Default)]
pub struct WordSays {
    first: Option<First>,
}

/// What the message's first button does, once.
#[derive(Debug)]
enum First {
    /// Undo: reverses this change of the book.
    Undo(u64),
    Open,
}

impl WordSays {
    /// Does `act`. `true` = open the window "My dictionary".
    #[must_use]
    pub fn act(&mut self, ctx: &Context, book: &mut Book, shelf: &dyn Shelf, act: &WordAct) -> bool {
        match act {
            WordAct::Open => return true,
            WordAct::Add(word) => match book.add(&[Entry::new(word)], shelf) {
                Some(id) => self.added(ctx, id, word),
                None if book.words().contains_key(&key(word)) => {
                    self.first = Some(First::Open);
                    message_bar::say(ctx, OWNER, &format!("{} is in your dictionary already", quoted(word)), Some(WINDOW));
                }
                // The book says why.
                None => {}
            },
            WordAct::Remove(word) => match book.remove(word, shelf) {
                Some(id) => {
                    self.first = Some(First::Undo(id));
                    message_bar::say(ctx, OWNER, &format!("Removed {}", quoted(word)), Some("Undo"));
                }
                None => {
                    self.first = Some(First::Open);
                    message_bar::say(ctx, OWNER, &format!("{} is not in your dictionary any more", quoted(word)), Some(WINDOW));
                }
            },
        }
        false
    }

    /// Says that change `id` of the book added `word`.
    pub fn added(&mut self, ctx: &Context, id: u64, word: &str) {
        self.first = Some(First::Undo(id));
        message_bar::say_two(ctx, OWNER, &format!("{} added", quoted(word)), "Undo", WINDOW);
    }

    /// Once a frame, before the page is drawn: does what a button of the message asks. `true` = open the
    /// window "My dictionary".
    #[must_use]
    pub fn follow(&mut self, ctx: &Context, book: &mut Book, shelf: &dyn Shelf) -> bool {
        if message_bar::take_action(ctx, OWNER) {
            match self.first.take() {
                Some(First::Undo(id)) => drop(book.undo(id, shelf)),
                Some(First::Open) => return true,
                None => {}
            }
        }
        message_bar::take_second(ctx, OWNER)
    }
}

#[cfg(test)]
#[path = "word_menu_tests.rs"]
mod tests;
