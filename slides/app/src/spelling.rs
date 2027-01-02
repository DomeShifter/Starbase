//! Spell check in the browser build. DeckCraft's checker reads its dictionaries from disk, so the
//! page fetches the site's shared files of the chosen language (`/spell/<lang>/spelling.{aff,dic}`, the same ones
//! Sheets uses), hands them to the engine, and keeps the user's words in the account (`/api/words`).
//! Language and on/off are the one Starbase-wide choice Sheets' Settings writes (`starsheets.spell`
//! in this browser): default British English, on. Off = no underlines.

// The desktop program has its own dictionaries folder: only the pure parts are built there.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use deckcraft_engine::spell::{self, Dictionary};
use starbase_design::ui::word_menu::{self, WordHere, WordParts, WordSays, word_rows};
use starbase_design::ui::{DictionaryParts, DictionaryWindow, Look, message_bar};
use starbase_spell::Language;
use starbase_spell::own_words::{Entry, both_apostrophes};
#[cfg(target_arch = "wasm32")]
use starbase_spell::web::Browser;
use starbase_spell::word_sync::Book;
#[cfg(not(target_arch = "wasm32"))]
use starbase_spell::word_sync::Nowhere as Browser;
use std::cell::RefCell;

thread_local! {
    /// The person's own words: the one shared book, as in Sheets, Kanban and Docs.
    /// The desktop program has no account: its words stay in it.
    static BOOK: RefCell<Book> = RefCell::new(if cfg!(any(target_arch = "wasm32", test)) { Book::default() } else { Book::no_account() });
    static DICTIONARY: RefCell<DictionaryWindow> = RefCell::default();
    static SAYS: RefCell<WordSays> = RefCell::default();
    /// What the checker was last started with on this page.
    static STARTED: std::cell::Cell<Option<(bool, Language)>> = const { std::cell::Cell::new(None) };
    /// A word DeckCraft added itself, to be said.
    static ADDED: RefCell<Option<(u64, String)>> = const { RefCell::new(None) };
}

/// Runs `f` on the person's words and gives the checker what changed. DeckCraft's list compares
/// letter by letter, so it gets small letters and both kinds of apostrophe.
fn book<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    BOOK.with_borrow_mut(|b| {
        let before = b.version();
        let r = f(b);
        if b.version() != before {
            give(b);
        }
        r
    })
}

fn give(b: &Book) {
    spell::set_user_words(b.words().keys().flat_map(|k| both_apostrophes(k)));
}

/// "Add to Dictionary" in DeckCraft's menu: the word as it is written in the deck.
fn added(word: &str) {
    if let Some(id) = book(|b| b.add(&[Entry::new(word)], &Browser)) {
        ADDED.set(Some((id, word.to_string())));
    }
}

/// "Ignore all" there, as in every app.
pub fn ignore_row(ui: &mut egui::Ui) -> bool {
    let look = Look::pick(ui.visuals().dark_mode);
    word_menu::ignore_row(ui, look, crate::icons::icon_px("close", 18.0, look.text))
}

/// The dictionary's rows in DeckCraft's right-click menus on a word (`SlideApp::set_word_rows`), the same in
/// every app. `tag` = the language of the word. Says whether one was chosen.
pub fn menu_rows(ui: &mut egui::Ui, word: &str, tag: &str, marked: bool) -> bool {
    let look = Look::pick(ui.visuals().dark_mode);
    let parts = WordParts {
        look,
        icon: &|name| crate::icons::icon_px(name, 18.0, look.text),
        target: &|ctx, name, rect| crate::shell::target(ctx, &format!("word:{name}"), rect),
    };
    let lang = spell::dictionary(tag).and_then(|_| Language::for_tag(tag));
    let here = WordHere { word: word.into(), marked };
    let Some(act) = BOOK.with_borrow(|b| word_rows(ui, &parts, b, &here, lang, true)) else { return false };
    let ctx = ui.ctx().clone();
    says(|s, b| s.act(&ctx, b, &Browser, &act));
    true
}

fn says(f: impl FnOnce(&mut WordSays, &mut Book) -> bool) {
    if SAYS.with_borrow_mut(|s| book(|b| f(s, b))) {
        // With the words as they are now on the account.
        book(Book::ask_read);
        DICTIONARY.with_borrow_mut(DictionaryWindow::open);
    }
    send();
}

/// Sends what waits, if nothing is on its way.
fn send() {
    #[cfg(target_arch = "wasm32")]
    web::pump();
}

/// Once a frame, before the slides are drawn: the message after a change of the dictionary with its buttons,
/// and the window "My dictionary".
pub fn from_text(ctx: &egui::Context, dark: bool) {
    if let Some((id, word)) = ADDED.take() {
        SAYS.with_borrow_mut(|s| s.added(ctx, id, &word));
    }
    says(|s, b| s.follow(ctx, b, &Browser));
    // Instead of "added", which would no longer be true.
    if let Some(news) = take_news() {
        message_bar::say(ctx, "words", &news, None);
    }
    if dictionary_open() {
        let icon = |name: &str, colour| crate::icons::icon_px(name, 18.0, colour);
        let parts = DictionaryParts { look: Look::pick(dark), icon: &icon, target: crate::shell::target };
        book(|b| DICTIONARY.with_borrow_mut(|w| w.ui(ctx, &parts, b, &Browser)));
        send();
    }
}

/// The checker keeps one list of own words for the whole program, and the tests run side by side in it: one that
/// changes the words holds this to its end. Otherwise another test's words take the place of its own.
#[cfg(test)]
pub struct WordsHeld(#[allow(dead_code, reason = "held, never read")] std::sync::MutexGuard<'static, ()>);

#[cfg(test)]
#[must_use]
pub fn hold_words() -> WordsHeld {
    static HELD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // A test that failed while holding it says so itself; the others go on.
    WordsHeld(HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

#[cfg(test)]
pub fn add_for_tests(_held: &WordsHeld, word: &str) {
    BOOK.set(Book::no_account());
    book(|b| {
        b.add(&[Entry::new(word)], &Browser);
    });
}

/// The person's words.
#[cfg(test)]
pub fn own() -> Vec<String> {
    BOOK.with_borrow(Book::texts)
}

/// The window "My dictionary" is open.
pub fn dictionary_open() -> bool {
    DICTIONARY.with_borrow(DictionaryWindow::is_open)
}

/// Why a word didn't reach the account, once.
pub fn take_news() -> Option<String> {
    // While "My dictionary" is open it says that itself.
    if dictionary_open() {
        return None;
    }
    BOOK.with_borrow_mut(|b| b.take_news())
}

/// A word is nowhere but on this page: closing it would lose the word.
pub fn unsent() -> bool {
    BOOK.with_borrow(|b| b.unsent())
}

/// Card 142 slice 6b: the choice follows the account. A page waits this long (seconds) for the
/// account to answer before starting from this browser's own choice.
pub const WAIT_FOR_ACCOUNT: f64 = 4.0;

/// What to start the checker with now, if anything: `started` = what it last started with,
/// `account` = `settings_view::spell_read()` (`None` = not answered), `waited` = the wait is
/// over, `here` = this browser's own stored choice. The account's answer wins as soon as it
/// comes; a change to it starts again with the new language. Off after on can't unload the
/// dictionary in an open deck (the engine has no unload): it applies from the next opening.
pub fn to_start(
    started: Option<(bool, Language)>,
    account: Option<Option<String>>,
    waited: bool,
    here: impl FnOnce() -> Option<String>,
) -> Option<(bool, Language)> {
    let want = match (account, started) {
        (Some(a), _) => read_prefs(a.as_deref()),
        (None, None) if waited => read_prefs(here().as_deref()),
        _ => return None,
    };
    match started {
        None => Some(want),
        Some(s) if s != want && want.0 && (!s.0 || s.1 != want.1) => Some(want),
        _ => None,
    }
}

/// On/off and language, as Sheets wrote them. Anything unreadable gives the default (on, UK).
pub fn read_prefs(text: Option<&str>) -> (bool, Language) {
    let v: serde_json::Value = text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or(serde_json::Value::Null);
    (v["on"].as_bool().unwrap_or(true), v["lang"].as_str().and_then(Language::from_code).unwrap_or_default())
}

/// The account's choice (`None` = not read). Tests put one in [`ACCOUNT`].
fn account() -> Option<Option<String>> {
    #[cfg(test)]
    return ACCOUNT.with_borrow(Clone::clone);
    #[cfg(not(test))]
    starbase_design::settings_view::spell_read()
}

#[cfg(test)]
thread_local! {
    pub static ACCOUNT: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
}

/// What Settings shows (card 639): on or off and the language, and whether the account has been read.
pub fn chosen() -> (bool, Language, bool) {
    let read = account();
    let known = read.is_some();
    let (on, lang) = read_prefs(read.unwrap_or_else(starbase_design::settings_view::spell_text).as_deref());
    (on, lang, known)
}

/// Puts a choice made in Settings on the account. It is one record for every app, so Docs' grammar check
/// goes back as it was read; not read = nothing is saved.
pub fn choose(on: bool, lang: Language) -> bool {
    let Some(read) = account() else { return false };
    let (_, _, grammar) = starbase_design::settings_view::spell_parts(read.as_deref());
    let text = serde_json::json!({ "on": on, "lang": lang.code(), "grammar": grammar || true }).to_string();
    #[cfg(test)]
    ACCOUNT.set(Some(Some(text)));
    #[cfg(not(test))]
    starbase_design::settings_view::spell_save(&text);
    true
}

/// The checker runs on this page: turning it off doesn't take the underlines away (see [`to_start`]).
pub fn marks_here() -> bool {
    STARTED.get().is_some_and(|(on, _)| on)
}

#[cfg(test)]
pub fn start_for_tests(started: Option<(bool, Language)>) {
    STARTED.set(started);
}

/// A dictionary that took long to come is not put in the place of one chosen since.
pub fn still_wanted(started: Option<(bool, Language)>, lang: Language) -> bool {
    started != Some((false, lang))
}

/// What Settings says about the person's words.
pub fn about_words() -> String {
    BOOK.with_borrow(starbase_design::ui::dictionary_words)
}

/// Another tab or app may have changed the words since this page read them.
pub fn read_words() {
    book(Book::ask_read);
    send();
}

/// The window "My dictionary", with the words as they are now on the account.
pub fn open_dictionary() {
    read_words();
    DICTIONARY.with_borrow_mut(DictionaryWindow::open);
}

/// Words of an older version, without a note of whose they are: only beside the account's own list.
pub fn old() -> Vec<String> {
    let kept = BOOK.with_borrow(Book::kept);
    if kept == starbase_spell::word_sync::Kept::Server { starbase_spell::word_sync::old_words(&Browser) } else { Vec::new() }
}

pub fn add_old(words: &[String]) {
    book(|b| b.add_old(words, &Browser));
    send();
}

pub fn forget_old(words: &[String]) {
    starbase_spell::word_sync::forget_old(words, &Browser);
}

pub fn put_back_old(words: &[String]) {
    starbase_spell::word_sync::put_back_old(words, &Browser);
}

/// Gives the engine the parsed files for every tag the chosen language answers for (the table's
/// `deck_tags`): UK or US is the account's choice, not each deck's. Text in another language isn't marked.
pub fn install_language(lang: Language, aff: &[u8], dic: &[u8]) {
    spell::install_for(lang.row().deck_tags, Dictionary::parse(aff, dic));
}

/// What the test hook reports: the choice, whether a dictionary is installed and the user's words.
pub fn state() -> serde_json::Value {
    #[cfg(target_arch = "wasm32")]
    let text = starbase_design::settings_view::spell_text();
    #[cfg(not(target_arch = "wasm32"))]
    let text: Option<String> = None;
    let (on, lang) = read_prefs(text.as_deref());
    // What the checker was started with on this page (card 142 slice 6b), null = not yet.
    let started = STARTED.get().map(|(on, l)| serde_json::json!({ "on": on, "lang": l.code() }));
    serde_json::json!({ "on": on, "lang": lang.code(), "started": started, "dictionary": spell::dictionary("en-US").is_some(), "words": spell::user_words(), "myWords": BOOK.with_borrow(|b| b.texts()), "window": DICTIONARY.with_borrow(DictionaryWindow::test_state), "kept": BOOK.with_borrow(|b| format!("{:?}", b.kept())) })
}

#[cfg(target_arch = "wasm32")]
pub use web::follow;

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{BOOK, Book, Language, STARTED, WAIT_FOR_ACCOUNT, added, book, give, install_language, spell, still_wanted, to_start};
    use starbase_design::page_person;
    use std::cell::Cell;

    thread_local! {
        /// The page had the focus last frame.
        static FOCUSED: Cell<bool> = const { Cell::new(true) };
        /// To draw again when an answer comes.
        static CTX: std::cell::RefCell<Option<egui::Context>> = const { std::cell::RefCell::new(None) };
    }

    pub(super) fn pump() {
        let page = starbase_spell::web::Page { current: page_person::current, account: page_person::account, other: page_person::other };
        starbase_spell::web::pump(|f| book(f), || CTX.with_borrow(|c| c.iter().for_each(egui::Context::request_repaint)), page);
    }

    /// Once a frame (card 142 slice 6b): starts the checker with the account's choice once it
    /// answers (or this browser's after [`WAIT_FOR_ACCOUNT`]), and again when it changes.
    pub fn follow(ctx: &egui::Context) {
        CTX.with_borrow_mut(|c| {
            c.get_or_insert_with(|| ctx.clone());
        });
        // Another tab may have changed the words meanwhile.
        let focused = ctx.input(|i| i.focused);
        if !FOCUSED.replace(focused) && focused && STARTED.get().is_some_and(|(on, _)| on) {
            book(Book::ask_read);
            pump();
        }
        // What failed is tried again by itself, at once when the connection is back.
        let wake = ctx.clone();
        let back = starbase_spell::web::came_back(move || wake.request_repaint());
        match book(|b| b.due(ctx.input(|i| i.time), back)) {
            Some(0.0) => pump(),
            Some(left) => ctx.request_repaint_after(std::time::Duration::from_secs_f64(left)),
            None => {}
        }
        let started = STARTED.get();
        let waited = ctx.input(|i| i.time) >= WAIT_FOR_ACCOUNT;
        let here = || starbase_design::scheme::stored(starbase_design::settings_view::SPELL_KEY);
        if let Some(p) = to_start(started, starbase_design::settings_view::spell_read(), waited, here) {
            STARTED.set(Some(p));
            start(ctx.clone(), p);
        } else if started.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Loads the dictionary and the account's words when `on`. Fire and forget: until it lands
    /// nothing is underlined; if it fails nothing is, and the log says why.
    fn start(ctx: egui::Context, (on, lang): (bool, Language)) {
        if !on {
            return;
        }
        spell::set_add_hook(|word| {
            added(word);
            pump();
        });
        book(Book::ask_read);
        pump();
        wasm_bindgen_futures::spawn_local(async move {
            match starbase_spell::web::fetch_dictionary_files(lang).await {
                Ok((aff, dic)) if still_wanted(STARTED.get(), lang) => install_language(lang, &aff, &dic),
                Ok(_) => return,
                Err(e) => log::warn!("no spelling dictionary: {e}"),
            }
            // This also bumps the engine's generation, so underlines are worked out again.
            BOOK.with_borrow(give);
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB_AFF: &[u8] = include_bytes!("../../../starsheets/crates/spell/data/en-gb/spelling.aff");
    const GB_DIC: &[u8] = include_bytes!("../../../starsheets/crates/spell/data/en-gb/spelling.dic");
    const US_AFF: &[u8] = include_bytes!("../../../starsheets/crates/spell/data/en-us/spelling.aff");
    const US_DIC: &[u8] = include_bytes!("../../../starsheets/crates/spell/data/en-us/spelling.dic");

    #[test]
    fn s6b_starts_with_the_account_choice_once_it_answers() {
        let off_us = Some(Some(r#"{"on":false,"lang":"en-US","grammar":true}"#.to_string()));
        let us = Some(Some(r#"{"on":true,"lang":"en-US"}"#.to_string()));
        // This browser's choice (off) must not be what starts the checker before the wait is over.
        let never = || -> Option<String> { Some(r#"{"on":false}"#.into()) };
        // Not answered, still waiting: nothing yet. Answered: the account's (default when never chosen).
        assert_eq!(to_start(None, None, false, never), None);
        assert_eq!(to_start(None, Some(None), false, never), Some((true, Language::EnGb)));
        assert_eq!(to_start(None, off_us.clone(), false, never), Some((false, Language::EnUs)));
        // The wait is over with no answer (signed out): this browser's own choice.
        assert_eq!(to_start(None, None, true, || Some(r#"{"on":true,"lang":"en-US"}"#.into())), Some((true, Language::EnUs)));
        // Started: a new language or on again starts again; the same, or off, does nothing.
        let gb = Some((true, Language::EnGb));
        assert_eq!(to_start(gb, us.clone(), false, never), Some((true, Language::EnUs)));
        assert_eq!(to_start(Some((false, Language::EnUs)), us, false, never), Some((true, Language::EnUs)));
        assert_eq!(to_start(gb, Some(None), false, never), None);
        assert_eq!(to_start(gb, off_us, false, never), None);
        assert_eq!(to_start(gb, None, true, never), None);
    }

    #[test]
    fn prefs_default_and_read() {
        assert_eq!(read_prefs(None), (true, Language::EnGb));
        assert_eq!(read_prefs(Some("junk")), (true, Language::EnGb));
        assert_eq!(read_prefs(Some(r#"{"on":false,"lang":"en-US"}"#)), (false, Language::EnUs));
    }

    /// Card 633: another language of the table is read and used for its own text; it never marks English.
    #[test]
    fn s633_a_language_of_the_table_answers_for_its_own_text() {
        starbase_spell::pretend::set(3);
        let (on, lang) = read_prefs(Some(r#"{"lang":"qx-QX"}"#));
        assert_eq!((on, lang.code()), (true, "qx-QX"));
        install_language(lang, starbase_spell::pretend::FILES.0, starbase_spell::pretend::FILES.1);
        let own = |w| spell::dictionary("qx-QX").map(|d| spell::is_correct(&d, w));
        assert_eq!((own("stra\u{df}e"), own("haus"), own("the")), (Some(true), Some(true), Some(false)), "its own dictionary");
        assert!(!lang.row().deck_tags.iter().any(|t| t.starts_with("en")), "English text has no part in it");
    }

    /// A list that can't be read is not an empty one: the word waits, is said, and goes up later.
    #[test]
    fn s634_own_words_go_through_the_shared_book() {
        use starbase_spell::own_words::Change;
        use starbase_spell::web::WordsError;
        use starbase_spell::word_sync::{Kept, List, Op};
        let _words = hold_words();
        install_language(Language::EnGb, GB_AFF, GB_DIC);
        let right = |w: &str| spell::dictionary("en-US").is_some_and(|d| spell::is_correct(&d, w));
        let unread = || Err(WordsError { status: 503, message: "can't be read".into(), who: Some("ann".into()), damaged: false });
        let next = || book(|b| b.next(&Browser));
        let answered = |a| book(|b| b.answered(a, &Browser));
        book(Book::ask_read);
        assert_eq!(next(), Some(Op::Read));
        answered(unread());
        added("O’Qzbrien");
        assert!(right("O’Qzbrien") && right("O'Qzbrien") && right("o'qzbrien"), "not marked, whichever apostrophe");
        assert_eq!(next(), Some(Op::Read), "nothing is sent over a list nobody could read");
        answered(unread());
        assert_eq!((next(), BOOK.with_borrow(|b| b.kept()), take_news().is_some()), (None, Kept::Unread, true));
        book(Book::ask_read);
        next();
        answered(Ok(List { who: Some("ann".into()), ..List::default() }));
        let change = Change { remove: vec![], add: vec![Entry::new("O’Qzbrien")] };
        assert_eq!(next(), Some(Op::Change { who: "ann".into(), change }), "the word goes up");
    }

    // The engine's Hunspell reader is a subset: do the shared SCOWL files survive it?
    const COMMON: &str = "the be to of and a in that have it for not on with he as you do at this but his by from they we say her she or an will my one all would there their what so up out if about who get which go me when make can like time no just him know take people into year your good some could them see other than then now look only come its over think also back after use two how our work first well way even new want because any these give day most us colour colours coloured organised organise organisation running runs runner children children's isn't don't can't travelled travelling aardvark centre theatre favourite behaviour grey programme honour neighbour analyse realise metre licence defence Monday January London English British Slide slides presentation presentations title subtitle bullet paragraph template background transition animation image picture chart table column row layout design theme font text size bold italic underline align left right centre paste copy cut undo redo insert delete select present notes speaker audience meeting project report budget quarter customer market strategy team goal plan result summary introduction conclusion question answer example reason problem solution benefit feature update version release process system service product company business manager director employee training review feedback schedule agenda agreement already between before during without through against another because";

    #[test]
    fn en_gb_false_alarms_on_common_words() {
        let d = Dictionary::parse(GB_AFF, GB_DIC);
        let bad: Vec<&str> = COMMON.split_whitespace().filter(|w| !spell::is_correct(&d, w)).collect();
        let n = COMMON.split_whitespace().count();
        eprintln!("en-GB: {} of {n} common words flagged: {bad:?}", bad.len());
        assert!(bad.is_empty(), "false alarms on {} of {n} common words: {bad:?}", bad.len());
        for w in ["wrld", "teh", "color", "organize"] {
            assert!(!d.check(w), "{w} should be flagged in en-GB");
        }
        assert!(d.check("colour") && d.check("organised"));
        assert!(!d.suggest("teh", 5).is_empty());
    }

    #[test]
    fn en_us_flags_uk_spellings() {
        let d = Dictionary::parse(US_AFF, US_DIC);
        assert!(d.check("color") && d.check("organized"));
        assert!(!d.check("colour"));
    }

    #[test]
    fn install_answers_to_any_english_tag() {
        install_language(Language::EnGb, GB_AFF, GB_DIC);
        assert!(spell::dictionary("en-US").is_some_and(|d| d.check("colour")));
        assert!(spell::dictionary("EN-gb").is_some_and(|d| !d.check("wrld")));
    }
}
