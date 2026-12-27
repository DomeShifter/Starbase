//! The person's own spelling words in Docs: the one shared book (`starbase_spell::word_sync::Book`, as
//! in Sheets, Kanban and Slides), read from the account at start-up and again when the page gets the
//! focus back or Settings opens.
//!
//! WordCraft's checker keeps its own process-wide list (`wordcraft_engine::proof`), in small letters.
//! Once a frame [`step`] takes over what "Add to Dictionary" and the Proofing tab changed there, and
//! gives it what the book holds. The network side is in `web.rs`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use starbase_design::ui::word_menu::{WordAct, WordHere, WordParts, WordSays, word_rows};
use starbase_design::ui::{DictionaryParts, DictionaryWindow, Look, dictionary_is_open, dictionary_words};
use starbase_spell::Language;
use starbase_spell::own_words::{Entry, both_apostrophes, key};
#[cfg(target_arch = "wasm32")]
pub use starbase_spell::web::Browser;
#[cfg(not(target_arch = "wasm32"))]
pub use starbase_spell::word_sync::Nowhere as Browser;
use starbase_spell::word_sync::{self, Answer, Book, Kept, Op};
use wordcraft_engine::proof;

#[derive(Default)]
struct Desk {
    book: Book,
    /// The words (by key) WordCraft's list was given.
    given: BTreeSet<String>,
    /// WordCraft's list when it was last looked at.
    seen: Option<u64>,
    sent_add: u32,
    sent_remove: u32,
    failed: u32,
    /// A word that came by Add to Dictionary (the menu or the Spelling panel), to be said.
    added: Option<(u64, String)>,
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::new(Desk::default());
    static DICTIONARY: RefCell<DictionaryWindow> = RefCell::default();
    static SAYS: RefCell<WordSays> = RefCell::default();
    /// The pass "My dictionary" was drawn in: over the page, or over Settings.
    static DRAWN: Cell<Option<u64>> = const { Cell::new(None) };
}

/// What the page has done so far: for Settings and for the test hook's snapshot.
#[derive(Clone, Debug)]
pub struct Info {
    /// As typed, sorted.
    pub words: Vec<String>,
    pub kept: Kept,
    pub sent_add: u32,
    pub sent_remove: u32,
    pub failed: u32,
}

pub fn info() -> Info {
    DESK.with_borrow(|d| Info { words: d.book.texts(), kept: d.book.kept(), sent_add: d.sent_add, sent_remove: d.sent_remove, failed: d.failed })
}

/// Read the account's list again (and send what could not be sent before).
pub fn ask_read() {
    DESK.with_borrow_mut(|d| d.book.ask_read());
}

/// [`Book::due`] and [`Book::unsent`] of the person's words.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn due(now: f64, back: bool) -> Option<f64> {
    DESK.with_borrow_mut(|d| d.book.due(now, back))
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn unsent() -> bool {
    DESK.with_borrow(|d| d.book.unsent())
}

/// The dictionary's rows in the right-click menu on a word.
pub fn menu_rows(ui: &mut egui::Ui, parts: &WordParts, here: &WordHere, lang: Option<Language>) -> Option<WordAct> {
    DESK.with_borrow(|d| word_rows(ui, parts, &d.book, here, lang, false))
}

fn says(f: impl FnOnce(&mut WordSays, &mut Book) -> bool) {
    let open = DESK.with_borrow_mut(|d| {
        let open = SAYS.with_borrow_mut(|s| f(s, &mut d.book));
        d.give();
        open
    });
    if open {
        open_dictionary();
    }
}

/// Does what somebody chose there.
pub fn word_act(ctx: &egui::Context, act: &WordAct) {
    says(|s, b| s.act(ctx, b, &Browser, act));
}

/// Once a frame, before the page is drawn: says what Add to Dictionary added, does what the buttons of that
/// message ask, and draws the window "My dictionary" over the page.
pub fn from_text(ctx: &egui::Context) {
    if let Some((id, word)) = DESK.with_borrow_mut(|d| d.added.take()) {
        SAYS.with_borrow_mut(|s| s.added(ctx, id, &word));
    }
    says(|s, b| s.follow(ctx, b, &Browser));
    dictionary(ctx);
}

/// The window "My dictionary" is open.
pub fn dictionary_open() -> bool {
    DICTIONARY.with_borrow(DictionaryWindow::is_open)
}

/// Once a frame: a word that didn't reach the account is said on the message bar.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn tell(ctx: &egui::Context) {
    // While "My dictionary" is open it says that itself.
    if dictionary_is_open(ctx) {
        return;
    }
    if let Some(news) = take_news() {
        starbase_design::ui::message_bar::say(ctx, "words", &news, None);
    }
}

/// Whose page this is, and that account's id.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn opened_by(who: &str, account: Option<&str>) {
    DESK.with_borrow_mut(|d| d.book.opened_by(who, account, &Browser));
}

/// Why a word added or removed here didn't reach the account, once.
pub fn take_news() -> Option<String> {
    DESK.with_borrow_mut(|d| d.book.take_news())
}

/// The line about these words in Settings.
pub fn about() -> String {
    DESK.with_borrow(|d| dictionary_words(&d.book))
}

/// Opens the window "My dictionary", with the words as they are now on the account.
pub fn open_dictionary() {
    ask_read();
    DICTIONARY.with_borrow_mut(DictionaryWindow::open);
}

/// Draws "My dictionary" while it is open, once a pass. Call it before the window or page it lies on.
pub fn dictionary(ctx: &egui::Context) {
    let pass = Some(ctx.cumulative_pass_nr());
    if !dictionary_open() || DRAWN.replace(pass) == pass {
        return;
    }
    let look = Look::pick(crate::theme::is_dark());
    let parts = DictionaryParts { look, icon: &|name, colour| crate::icons::icon(name).map(|i| i.tint(colour)), target: crate::shell::target };
    DESK.with_borrow_mut(|d| {
        DICTIONARY.with_borrow_mut(|w| w.ui(ctx, &parts, &mut d.book, &Browser));
        d.give();
    });
}

/// What the window shows, for the test hook.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn dictionary_state() -> serde_json::Value {
    DICTIONARY.with_borrow(DictionaryWindow::test_state)
}

/// Words of an older version, in this browser without an owner ([`word_sync::old_words`]).
pub fn old() -> Vec<String> {
    word_sync::old_words(&Browser)
}

/// Adds words picked from [`old`]; each leaves that list when the account has it.
pub fn add_old(words: &[String]) {
    DESK.with_borrow_mut(|d| {
        d.book.add_old(words, &Browser);
        d.give();
    });
}

pub fn forget_old(words: &[String]) {
    word_sync::forget_old(words, &Browser);
}

pub fn put_back_old(words: &[String]) {
    word_sync::put_back_old(words, &Browser);
}

/// Changes the words as another part of the page would.
#[cfg(test)]
pub fn change(f: impl FnOnce(&mut Book)) {
    DESK.with_borrow_mut(|d| {
        f(&mut d.book);
        d.give();
    });
}

#[cfg(test)]
pub fn start_again() {
    DESK.set(Desk::default());
    DICTIONARY.set(DictionaryWindow::default());
    SAYS.set(WordSays::default());
}

/// WordCraft's list is one for all tests at once, and a word another test puts there looks like one added on
/// this page: a test that changes the list holds this meanwhile. The list is empty then.
#[cfg(test)]
pub fn alone_with_the_list() -> std::sync::MutexGuard<'static, ()> {
    static LIST: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let alone = LIST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for word in proof::user_dictionary() {
        proof::remove_word(&word);
    }
    alone
}

/// How `word` (WordCraft gives it in small letters) is written in `text`: with capitals only when it
/// never stands there without them.
fn as_typed(word: &str, text: &str) -> String {
    let k = key(word);
    let mut found = None;
    for w in text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '\'' | '’' | '-' | '\u{300}'..='\u{36f}')) {
        let w = w.trim_matches(['\'', '’', '-']);
        if key(w) == k {
            if !w.chars().any(char::is_uppercase) {
                return w.to_string();
            }
            found.get_or_insert(w);
        }
    }
    found.unwrap_or(word).to_string()
}

impl Desk {
    /// Takes over what was changed in WordCraft's list since it was last given ours.
    fn take_over(&mut self, text: impl Fn() -> String) {
        let now = proof::dictionary_generation();
        if self.seen == Some(now) {
            return;
        }
        self.seen = Some(now);
        let theirs: BTreeSet<String> = proof::user_dictionary().into_iter().collect();
        let gone: Vec<String> = self.given.iter().filter(|k| !both_apostrophes(k).iter().all(|w| theirs.contains(w))).cloned().collect();
        for k in gone {
            self.book.remove(&k, &Browser);
        }
        let new: Vec<&String> = theirs.iter().filter(|w| !self.given.contains(&key(w)) && !self.book.words().contains_key(&key(w))).collect();
        if !new.is_empty() {
            let text = text();
            let new: Vec<Entry> = new.into_iter().map(|w| Entry::new(&as_typed(w, &text))).collect();
            let id = self.book.add(&new, &Browser);
            if let (Some(id), [one]) = (id, new.as_slice()) {
                self.added = Some((id, one.text.clone()));
            }
        }
    }

    /// Gives WordCraft's list what the book holds.
    fn give(&mut self) {
        let ours: BTreeSet<String> = self.book.words().keys().cloned().collect();
        if ours == self.given {
            return;
        }
        for w in self.given.difference(&ours).flat_map(|k| both_apostrophes(k)) {
            proof::remove_word(&w);
        }
        for w in ours.difference(&self.given).flat_map(|k| both_apostrophes(k)) {
            proof::add_word(&w);
        }
        self.given = ours;
    }
}

/// One round, the same in the browser and in the tests: takes the answer that came in, if any, and
/// gives the request to send now. `text` = the open document's, for how a new word is written.
pub fn step(answer: Option<Answer>, text: impl Fn() -> String) -> Option<Op> {
    DESK.with_borrow_mut(|d| {
        d.take_over(text);
        if let Some(answer) = answer {
            match &answer {
                Ok(l) => {
                    d.sent_add += l.did.added.len() as u32;
                    d.sent_remove += l.did.removed.len() as u32;
                }
                Err(_) => d.failed += 1,
            }
            d.book.answered(answer, &Browser);
        }
        let op = d.book.next(&Browser);
        d.give();
        op
    })
}

#[cfg(test)]
#[test]
fn s634_a_word_from_the_right_click_menu_is_kept_as_the_document_writes_it() {
    let text = "Wrld peace. The NHS and O’Brien’s Wrld; Kita, kita.";
    for (word, want) in [("wrld", "Wrld"), ("nhs", "NHS"), ("o’brien's", "O’Brien’s"), ("kita", "kita"), ("gone", "gone")] {
        assert_eq!(as_typed(word, text), want);
    }
}
