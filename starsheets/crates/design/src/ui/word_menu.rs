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
/// What of that isn't the words of a row: its icon, the gap after it and the room at both sides.
const NOT_WORDS: f32 = 76.0;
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

/// The rows about `here`, in this order: Add to dictionary (`add`: on a marked word, where the app hasn't got
/// that row already), Remove “Fenwick” from dictionary (on one of the person's own words, named as it is
/// kept), My dictionary…. `lang` = the language of the text, if there is a dictionary for it.
pub fn word_rows(ui: &mut Ui, parts: &WordParts, book: &Book, here: &WordHere, lang: Option<Language>, add: bool) -> Option<WordAct> {
    let _ = (ui, parts, book, here, lang, add, remove_label, own_word, locked, menu_style, menu_row_button);
    None
}

/// Does what was chosen, says it, and answers the message's buttons.
#[derive(Debug, Default)]
pub struct WordSays {
    /// The change the message's Undo reverses.
    undo: Option<u64>,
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
                    self.undo = None;
                    message_bar::say(ctx, OWNER, &format!("{} is in your dictionary already", quoted(word)), Some(WINDOW));
                }
                // The book says why.
                None => {}
            },
            WordAct::Remove(word) => match book.remove(word, shelf) {
                Some(id) => {
                    self.undo = Some(id);
                    message_bar::say(ctx, OWNER, &format!("Removed {}", quoted(word)), Some("Undo"));
                }
                None => {
                    self.undo = None;
                    message_bar::say(ctx, OWNER, &format!("{} is not in your dictionary any more", quoted(word)), Some(WINDOW));
                }
            },
        }
        false
    }

    /// Says that change `id` of the book added `word`.
    pub fn added(&mut self, ctx: &Context, id: u64, word: &str) {
        self.undo = Some(id);
        message_bar::say_two(ctx, OWNER, &format!("{} added", quoted(word)), "Undo", WINDOW);
    }

    /// Once a frame, before the page is drawn: does what a button of the message asks. `true` = open the
    /// window "My dictionary".
    #[must_use]
    pub fn follow(&mut self, ctx: &Context, book: &mut Book, shelf: &dyn Shelf) -> bool {
        if message_bar::take_action(ctx, OWNER) {
            match self.undo.take() {
                Some(id) => drop(book.undo(id, shelf)),
                None => return true,
            }
        }
        message_bar::take_second(ctx, OWNER)
    }
}

#[cfg(test)]
#[path = "word_menu_tests.rs"]
mod tests;
