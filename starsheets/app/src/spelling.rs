//! Spell check while typing in a cell (Google underlines unknown words in red, and only while you
//! edit). Capitalised words count as names and are never marked. The words come from the shared
//! checker (crate starbase-spell): the UK or US Hunspell files from `/spell/<lang>/`, fetched the
//! first time they are needed; until they arrive nothing is underlined. Your own words ("Add to
//! dictionary") live on your account (`/api/words`), so every app and browser sees them.
//!
//! Clicking on an underlined word while editing opens suggestions under the click (`Suggest`).
//! Browser checkers such as Harper can't work inside cells: StarSheets draws its cells itself (on
//! a canvas), so there is no text box for them to read.
//!
//! The words are the one shared book (`starbase_spell::word_sync::Book`, as in Docs and Slides).
//! Words of older versions (`starsheets_words`) have no owner: Settings lists them to pick from.

use std::cell::RefCell;

use starbase_design::ui::word_menu::{WORD_MENU_WIDTH, WordAct, WordHere, WordParts, WordSays, word_rows};
use starbase_design::ui::{DictionaryParts, DictionaryWindow, dictionary_is_open};
#[cfg(target_arch = "wasm32")]
pub use starbase_spell::web::Browser;
#[cfg(not(target_arch = "wasm32"))]
pub use starbase_spell::word_sync::Nowhere as Browser;
use starbase_spell::word_sync::{Book, Kept};
use starbase_spell::{Language, Options, Speller};

use crate::spellprefs::SpellPrefs;

pub struct State {
    pub prefs: SpellPrefs,
    speller: Option<Speller>,
    dict_asked: Option<Language>,
    /// The person's own words.
    pub book: Book,
    /// The version of the book the checker has.
    seen: u64,
    /// Why there is no dictionary, in words for the Settings tab.
    pub error: Option<String>,
    /// To draw again when an answer comes ([`tell`]).
    ctx: Option<egui::Context>,
    /// The page had the focus last frame.
    focused: bool,
    /// Words skipped with "Ignore All" until the page is reloaded.
    ignored: Vec<String>,
    /// Counts every change that can alter what is marked (checker loaded, words, language, on/off),
    /// so callers can keep their results per text version.
    generation: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::new());
    static DICTIONARY: RefCell<DictionaryWindow> = RefCell::default();
    static SAYS: RefCell<WordSays> = RefCell::default();
    /// The pass "My dictionary" was drawn in: over the page, or over Settings.
    static DRAWN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

impl State {
    fn new() -> Self {
        State {
            prefs: SpellPrefs::load(),
            speller: None,
            dict_asked: None,
            book: if cfg!(target_arch = "wasm32") { Book::default() } else { Book::no_account() },
            seen: 0,
            error: None,
            ctx: None,
            focused: true,
            ignored: Vec::new(),
            generation: 0,
        }
    }
}

/// Runs `f` on the spelling state.
pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

impl State {
    /// Installs a loaded language (with the account's words) unless the language changed meanwhile.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn install(&mut self, sp: Speller) {
        if sp.language() == self.prefs.lang {
            self.speller = Some(sp);
            self.give_words();
        }
    }

    fn give_words(&mut self) {
        self.seen = self.book.version();
        self.generation += 1;
        let Some(sp) = self.speller.as_mut() else { return };
        sp.set_user_words(self.book.texts());
        for w in &self.ignored {
            sp.add_user_word(w);
        }
    }
}

/// Runs `f` on the person's words; the checker has them at once, and the account is told.
pub fn book<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    let r = here(f);
    net::pump();
    r
}

fn here<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    with(|s| {
        let r = f(&mut s.book);
        if s.book.version() != s.seen {
            s.give_words();
        }
        r
    })
}

/// Once a frame: a word that didn't reach the account's dictionary is said on the message bar, and
/// a page that gets the focus back reads the words again (another tab may have changed them).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn tell(ctx: &egui::Context) {
    let focused = ctx.input(|i| i.focused);
    let (news, again) = with(|s| {
        s.ctx.get_or_insert_with(|| ctx.clone());
        let back = !std::mem::replace(&mut s.focused, focused) && focused;
        // While "My dictionary" is open it says that itself.
        (if dictionary_is_open(ctx) { None } else { s.book.take_news() }, back && s.book.kept() != Kept::Unasked)
    });
    if let Some(news) = news {
        crate::house::toast(ctx, &news);
    }
    if again {
        book(Book::ask_read);
    }
}

/// Once a frame: what failed is tried again by itself, at once when the connection is back.
#[cfg(target_arch = "wasm32")]
pub fn try_again(ctx: &egui::Context) {
    let wake = ctx.clone();
    let back = starbase_spell::web::came_back(move || wake.request_repaint());
    let now = ctx.input(|i| i.time);
    match with(|s| s.book.due(now, back)) {
        Some(0.0) => net::pump(),
        Some(left) => ctx.request_repaint_after(std::time::Duration::from_secs_f64(left)),
        None => {}
    }
}

/// Closing the page asks first while something is typed in the spreadsheet (`engine`) or `unsaved`, and while a word
/// is nowhere but on this page.
#[cfg(target_arch = "wasm32")]
pub fn guard_unload(engine: Option<&'static str>, unsaved: bool) {
    crate::unload_guard::set(engine, unsaved || with(|s| s.book.unsent()));
}

/// Whether `word` is a word (true while the list hasn't loaded or spelling is off, so nothing is marked).
pub fn known(word: &str) -> bool {
    with(|s| match (&s.speller, s.prefs.on) {
        (Some(sp), true) => sp.is_correct(word, &Options::sheets_cell()),
        _ => true,
    })
}

/// Up to five suggestions for a misspelt word.
pub fn suggestions(word: &str) -> Vec<String> {
    with(|s| s.speller.as_ref().map(|sp| sp.suggest(word, 5)).unwrap_or_default())
}

/// The misspelt words of `text` as the grid would underline them.
pub fn marked(text: &str) -> Vec<String> {
    with(|s| match (&s.speller, s.prefs.on) {
        (Some(sp), true) => sp.check(text, &Options::sheets_cell()).into_iter().map(|r| text[r].to_string()).collect(),
        _ => Vec::new(),
    })
}

/// The misspelt words of `text` as byte ranges, checking every word (Capitalised ones too), as
/// Docs and Kanban do.
pub fn check_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    with(|s| match (&s.speller, s.prefs.on) {
        (Some(sp), true) => sp.check(text, &Options::default()),
        _ => Vec::new(),
    })
}

/// Changes whenever what is marked could change (see `State::generation`).
pub fn generation() -> u64 {
    with(|s| s.generation)
}

/// "Ignore All": `word` counts as right until the page is reloaded (not saved anywhere).
pub fn ignore_word(word: &str) {
    with(|s| {
        let w = word.trim().to_lowercase();
        if w.is_empty() {
            return;
        }
        if let Some(sp) = s.speller.as_mut() {
            sp.add_user_word(&w);
        }
        s.ignored.push(w);
        s.generation += 1;
    });
}

/// Call while a text box that is spell checked is open: fetches the dictionary and the account's
/// words, once each (no-op while spelling is off).
pub fn ensure_loaded() {
    net::load_words();
    net::load_dictionary();
}

/// Turns spelling on or off and picks the language; saved at once.
pub fn set_prefs(p: SpellPrefs) {
    with(|s| {
        s.use_prefs(p);
        p.save();
    });
}

/// Card 142 slice 6b: the account's choice once it answers (signed in, another computer's choice,
/// Reset, Undo) replaces the one in use; `account` = `settings_view::spell_read()`. Once a frame.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn follow_account(account: Option<Option<String>>) {
    if let Some(p) = SpellPrefs::from_account(account) {
        with(|s| {
            if s.prefs != p {
                s.use_prefs(p);
            }
        });
    }
}

impl State {
    fn use_prefs(&mut self, p: SpellPrefs) {
        if self.prefs.lang != p.lang {
            self.speller = None;
            self.dict_asked = None;
        }
        self.prefs = p;
        self.generation += 1;
    }
}

/// The state for the test hook (app/TESTING.md): `editing` is the text being typed in a cell.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn test_state(editing: Option<&str>) -> serde_json::Value {
    let marked = editing.map(marked);
    with(|s| {
        serde_json::json!({
            "on": s.prefs.on,
            "lang": s.prefs.lang.code(),
            "loaded": s.speller.as_ref().map(|sp| sp.language().code()),
            "source": format!("{:?}", s.book.kept()),
            "words": s.book.texts(),
            "error": s.book.error().or(s.error.as_deref()),
            "marked": marked,
            "dictionary": DICTIONARY.with_borrow(DictionaryWindow::test_state),
        })
    })
}

/// Add to dictionary, as it is written: now in the checker, then on the server.
#[cfg(test)]
pub fn add_word(word: &str) {
    book(|b| b.add(&[starbase_spell::own_words::Entry::new(word)], &Browser));
}

/// The dictionary's rows in a menu on a word of the text, the same in every app. `target` = what the rows
/// are called for the tests, with `add`, `remove` or `dictionary` after it.
pub fn menu_rows(ui: &mut egui::Ui, here: &WordHere, target: &str) -> Option<WordAct> {
    let look = crate::house::house_look();
    let parts =
        WordParts { look: &look, icon: &crate::icons::icon, target: &|ctx, name, rect| crate::house::target(ctx, &format!("{target}{name}"), rect) };
    with(|s| word_rows(ui, &parts, &s.book, here, Some(s.prefs.lang), true))
}

/// Does what somebody chose there.
pub fn word_act(ctx: &egui::Context, act: &WordAct) {
    if SAYS.with_borrow_mut(|s| book(|b| s.act(ctx, b, &Browser, act))) {
        open_dictionary();
    }
}

/// Once a frame, before the page is drawn: the buttons of the message after a change of the dictionary, and
/// the window "My dictionary" over the page.
pub fn from_text(ctx: &egui::Context) {
    if SAYS.with_borrow_mut(|s| book(|b| s.follow(ctx, b, &Browser))) {
        open_dictionary();
    }
    dictionary(ctx);
}

/// The window "My dictionary" is open.
#[cfg(test)]
pub fn dictionary_open() -> bool {
    DICTIONARY.with_borrow(DictionaryWindow::is_open)
}

/// What is typed in its search box.
#[cfg(test)]
pub fn dictionary_find() -> String {
    DICTIONARY.with_borrow(|d| d.test_state()["find"].as_str().unwrap_or_default().to_string())
}

/// The checker as it is once the dictionary has come.
#[cfg(test)]
pub fn install_for_tests() {
    with(|s| {
        s.prefs = SpellPrefs { on: true, lang: Language::EnGb, grammar: true };
        s.install(starbase_spell::Speller::embedded(Language::EnGb));
    });
}

/// Opens the window "My dictionary", with the words as they are now on the account.
pub fn open_dictionary() {
    book(Book::ask_read);
    DICTIONARY.with_borrow_mut(DictionaryWindow::open);
}

/// Draws "My dictionary" while it is open, once a pass. Call it before the window or page it lies on.
pub fn dictionary(ctx: &egui::Context) {
    let pass = Some(ctx.cumulative_pass_nr());
    if !DICTIONARY.with_borrow(DictionaryWindow::is_open) || DRAWN.replace(pass) == pass {
        return;
    }
    crate::input::note_modal(ctx);
    let look = crate::house::house_look();
    let parts = DictionaryParts { look: &look, icon: &|name, colour| crate::icons::icon(name).map(|i| i.tint(colour)), target: crate::house::target };
    DICTIONARY.with_borrow_mut(|d| book(|b| d.ui(ctx, &parts, b, &Browser)));
}

/// Starts fetching the words list (once), e.g. when Settings opens.
pub fn request_words() {
    net::load_words();
}

/// Call each frame: when a cell is being edited (the first need) and spelling is on, fetches the
/// language's dictionary and the account's words, once each.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn logic(app: &gridcraft_ui_egui::SheetApp, _ctx: &egui::Context) {
    if app.editor.is_none() {
        return;
    }
    net::load_words();
    net::load_dictionary();
}

/// The word around char position `at` in `text`: (start, end) in chars, if `at` is in or just
/// after a word.
pub fn word_at(text: &str, at: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let is_word = |c: char| c.is_alphabetic() || c == '\'' || c == '’';
    let mut start = at.min(chars.len());
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = at.min(chars.len());
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    (end > start).then_some((start, end))
}

/// The calls to the server and the browser (wasm); the desktop app has the dictionaries built in
/// and no account, so its words stay in memory.
#[cfg(target_arch = "wasm32")]
mod net {
    use super::*;
    use starbase_design::page_person;
    use starbase_spell::web;

    pub fn load_dictionary() {
        let lang = with(|s| {
            if !s.prefs.on || s.dict_asked == Some(s.prefs.lang) || s.speller.is_some() {
                return None;
            }
            s.dict_asked = Some(s.prefs.lang);
            Some(s.prefs.lang)
        });
        let Some(lang) = lang else { return };
        wasm_bindgen_futures::spawn_local(async move {
            match web::fetch_dictionary(lang).await {
                Ok(sp) => with(|s| s.install(sp)),
                Err(e) => with(|s| {
                    s.error = Some(e);
                    // Try again only after a change of language or a reload.
                }),
            }
        });
    }

    pub fn load_words() {
        if with(|s| s.book.kept()) == Kept::Unasked {
            book(Book::ask_read);
        }
    }

    pub fn pump() {
        let draw = || {
            if let Some(ctx) = with(|s| s.ctx.clone()) {
                ctx.request_repaint();
            }
        };
        web::pump(|f| here(f), draw, web::Page { current: page_person::current, account: page_person::account, other: page_person::other });
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod net {
    use super::*;

    #[allow(dead_code)]
    pub fn load_dictionary() {
        with(|s| {
            if s.prefs.on && s.speller.is_none() {
                let sp = Speller::embedded(s.prefs.lang);
                s.dict_asked = Some(s.prefs.lang);
                s.install(sp);
            }
        });
    }

    pub fn load_words() {}

    pub fn pump() {}
}

/// Suggestions for a misspelt word clicked while editing: where to show them, which letters of
/// the cell's text they replace, and the words.
#[derive(Default)]
pub struct Suggest {
    open: Option<(egui::Pos2, usize, usize, String, Vec<String>)>,
    /// Where the suggestions were drawn last frame (a click there is a pick, not a new word).
    rect: Option<egui::Rect>,
    /// Esc was pressed while the suggestions showed (taken before the grid sees it).
    escape: bool,
}

impl Suggest {
    /// Call before the grid: Esc closes the suggestions only, it must not cancel the cell.
    pub fn before(&mut self, ctx: &egui::Context) {
        if self.open.is_some() && starbase_design::typing::consume_escape(ctx) {
            self.escape = true;
        }
    }

    /// Closes the suggestions (another menu opened).
    #[cfg(target_arch = "wasm32")]
    pub fn close(&mut self) {
        self.open = None;
        self.rect = None;
    }

    /// Call after the grid (it has moved the caret to where you clicked).
    pub fn ui(&mut self, app: &mut gridcraft_ui_egui::SheetApp, ctx: &egui::Context) {
        let Some(e) = app.editor.as_ref() else {
            self.open = None;
            return;
        };
        let clicked = ctx.input(|i| i.pointer.primary_clicked()) && !starbase_design::ui::message_bar::on_notice_bar(ctx);
        // A click in the cell being edited, on an underlined word: offer suggestions.
        let on_box = ctx.input(|i| i.pointer.interact_pos()).zip(self.rect).is_some_and(|(p, r)| r.contains(p));
        if clicked && !on_box && !e.text.trim_start().starts_with('=') {
            self.open = None;
            if let (Some((a, b)), Some(pos)) = (word_at(&e.text, e.caret), ctx.input(|i| i.pointer.interact_pos())) {
                let word: String = e.text.chars().skip(a).take(b - a).collect();
                if word.chars().count() > 1 && !known(&word) {
                    self.open = Some((pos, a, b, word.clone(), suggestions(&word)));
                }
            }
        }
        let Some((pos, a, b, word, list)) = self.open.clone() else { return };
        let mut pick: Option<String> = None;
        let mut act = None;
        let mut close = false;
        let shown = egui::Area::new(egui::Id::unique("starsheets_spelling"))
            .fixed_pos(pos + egui::vec2(0.0, 14.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(0, crate::house::S as i8)).show(ui, |ui| {
                    crate::house::menu(ui, WORD_MENU_WIDTH);
                    if list.is_empty() {
                        crate::house::menu_inset(ui, |ui| crate::house::note(ui, "No suggestions"));
                    }
                    for s in &list {
                        if crate::house::menu_row(ui, None, s, "", true) {
                            pick = Some(s.clone());
                        }
                    }
                    crate::house::menu_sep(ui);
                    if crate::house::menu_row(ui, Some("close"), "Ignore", "Esc", true) {
                        close = true;
                    }
                    act = menu_rows(ui, &WordHere { word: word.clone(), marked: true }, "spell:word:");
                });
            });
        self.rect = Some(shown.response.rect);
        if std::mem::take(&mut self.escape) {
            close = true;
        }
        if let Some(s) = pick
            && let Some(e) = app.editor.as_mut()
        {
            let chars: Vec<char> = e.text.chars().collect();
            if b <= chars.len() {
                let new: String = chars[..a].iter().collect::<String>() + &s + &chars[b..].iter().collect::<String>();
                e.text = new;
                e.caret = a + s.chars().count();
                e.anchor = e.caret;
            }
            close = true;
        }
        if let Some(act) = act {
            word_act(ctx, &act);
            close = true;
        }
        if close {
            self.open = None;
            self.rect = None;
        }
    }
}

#[cfg(test)]
#[path = "spelling_sync_tests.rs"]
mod sync_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uk_and_us_words_names_and_own_words() {
        with(|s| {
            s.prefs = SpellPrefs { on: true, lang: Language::EnGb, grammar: true };
            s.speller = None;
            s.book = Book::no_account();
            s.install(Speller::embedded(Language::EnGb));
        });
        assert!(known("colour") && known("London") && known("NHS") && known("cat's"), "good words and names pass");
        assert!(!known("wrld") && !known("color"), "UK marks wrld and the US spelling");
        assert_eq!(marked("colour wrld London"), vec!["wrld"]);
        assert!(suggestions("wrld").iter().any(|w| w == "world"));
        add_word("Wrld");
        assert!(known("wrld"), "an own word is right at once");
        book(|b| b.remove("wrld", &Browser));
        assert!(!known("wrld"));
        set_prefs(SpellPrefs { on: true, lang: Language::EnUs, grammar: true });
        with(|s| s.install(Speller::embedded(Language::EnUs)));
        assert!(known("color") && !known("colour"), "US switch");
        set_prefs(SpellPrefs { on: false, lang: Language::EnUs, grammar: true });
        assert!(known("wrld") && marked("wrld").is_empty(), "off marks nothing");
        assert_eq!(word_at("a colr here", 5), Some((2, 6)));
    }

    #[test]
    fn kanban_checks_every_word_and_ignore_all() {
        with(|s| {
            s.prefs = SpellPrefs { on: true, lang: Language::EnGb, grammar: true };
            s.speller = None;
            s.book = Book::no_account();
            s.install(Speller::embedded(Language::EnGb));
        });
        let text = "teh wrld colour Wrld";
        let marked: Vec<&str> = check_ranges(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(marked, vec!["teh", "wrld", "Wrld"], "Capitalised words are checked too");
        let g = generation();
        ignore_word("teh");
        assert!(generation() > g && check_ranges(text).len() == 2, "Ignore All removes the marks");
        set_prefs(SpellPrefs { on: false, lang: Language::EnGb, grammar: true });
        assert!(check_ranges(text).is_empty(), "off marks nothing");
    }
}
