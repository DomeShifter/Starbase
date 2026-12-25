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
//! Changes go to the account one at a time, in order (`starbase_spell::word_sync`, as in Docs).
//! The words of an account that is signed out (401) stay in memory and in this browser's
//! `localStorage` (`starsheets_words`); the old browser-only list is uploaded once and deleted
//! only after the server answered 200.

use std::cell::RefCell;

use starbase_spell::web::WordsError;
use starbase_spell::word_sync::{self, Op, Sync};
use starbase_spell::{Language, Options, Speller};

use crate::spellprefs::{self, SpellPrefs};

/// Where the words come from (the desktop app never loads them from a server).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Not asked for yet.
    Unasked,
    Loading,
    /// The account's list on the server.
    Server,
    /// Signed out (401) or unreachable: this browser's list only.
    Local,
}

pub struct State {
    pub prefs: SpellPrefs,
    speller: Option<Speller>,
    dict_asked: Option<Language>,
    /// The account's own words (lower case, sorted).
    pub words: Vec<String>,
    pub source: Source,
    /// The last words-list problem, in words for the Settings tab.
    pub error: Option<String>,
    /// What the server holds and the one request that is out: changes go one after the other.
    sync: Sync,
    /// Why the account's list couldn't be read, while this browser keeps the words.
    pub unread: Option<String>,
    /// A change that didn't reach the account, for the message bar ([`tell`]).
    news: Option<String>,
    /// To draw again when an answer comes ([`tell`]).
    ctx: Option<egui::Context>,
    /// The old browser list is on its way to the account.
    moving: bool,
    /// The words of that list that are among `words` already.
    old_seen: std::collections::BTreeSet<String>,
    /// The old browser list went up and was deleted.
    pub migrated: bool,
    /// Words skipped with "Ignore All" until the page is reloaded.
    ignored: Vec<String>,
    /// Counts every change that can alter what is marked (checker loaded, words, language, on/off),
    /// so callers can keep their results per text version.
    generation: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::new());
}

impl State {
    fn new() -> Self {
        State {
            prefs: SpellPrefs::load(),
            speller: None,
            dict_asked: None,
            words: Vec::new(),
            source: Source::Unasked,
            error: None,
            sync: Sync::default(),
            unread: None,
            news: None,
            ctx: None,
            moving: false,
            old_seen: Default::default(),
            migrated: false,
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
    fn install(&mut self, mut sp: Speller) {
        if sp.language() == self.prefs.lang {
            sp.set_user_words(&self.words);
            for w in &self.ignored {
                sp.add_user_word(w);
            }
            self.speller = Some(sp);
            self.generation += 1;
        }
    }

    fn set_words(&mut self, mut list: Vec<String>) {
        list.sort();
        list.dedup();
        if let Some(sp) = self.speller.as_mut() {
            sp.set_user_words(&list);
            for w in &self.ignored {
                sp.add_user_word(w);
            }
        }
        self.words = list;
        self.generation += 1;
    }
}

/// What the browser's own (old) list must do after an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
enum Old {
    Keep,
    /// All of it is on the account now.
    Drop,
    /// Signed out meanwhile: the words are kept there again.
    Store,
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl State {
    /// The next request for the words API, if any: the first read, then one change at a time.
    fn next_op(&mut self) -> Option<Op> {
        let read = self.source == Source::Loading;
        if !read && !self.sync.wants_read() && self.source != Source::Server {
            return None;
        }
        let words = &self.words;
        self.sync.next(read, self.generation, || words.iter().cloned().collect())
    }

    /// The request that was out is answered; `old` = the list this browser kept.
    fn took(&mut self, answer: &Result<Vec<String>, WordsError>, old: &[String]) -> Old {
        let op = self.sync.out().cloned().unwrap_or(Op::Read);
        let read = op == Op::Read;
        let mut words: std::collections::BTreeSet<String> = self.words.iter().cloned().collect();
        let change = self.sync.answered(answer, self.generation, &words);
        words.extend(change.add);
        words.retain(|w| !change.remove.contains(w));
        match answer {
            Ok(list) => {
                (self.error, self.unread) = (None, None);
                if read {
                    // One time: the old browser list moves to the account.
                    self.source = Source::Server;
                    self.moving |= !old.is_empty();
                }
                // Another tab may have kept a word there since: that one goes along.
                let new: Vec<String> = old.iter().filter(|w| self.moving && !self.old_seen.contains(*w)).cloned().collect();
                words.extend(spellprefs::import_words(&new.join("\n"), words.len()));
                self.old_seen.extend(new);
                let all_there = self.moving && spellprefs::import_words(&old.join("\n"), 0).iter().all(|w| list.contains(w));
                self.use_words(words);
                if all_there {
                    (self.moving, self.migrated) = (false, true);
                    return Old::Drop;
                }
                Old::Keep
            }
            Err(e) if read || e.signed_out() => {
                // Signed out or unreachable: keep to this browser (its old list included).
                self.moving = false;
                self.source = Source::Local;
                self.unread = (!e.signed_out()).then(|| e.message.clone());
                self.error = self.unread.clone();
                if read && !words.is_empty() && !self.sync.auto() {
                    self.news = self.unread.clone();
                }
                words.extend(old.iter().cloned());
                self.use_words(words);
                if read { Old::Keep } else { Old::Store }
            }
            Err(e) => {
                self.error = Some(e.message.clone());
                if !self.sync.auto() || e.status == 400 {
                    self.news = Some(word_sync::said(&op, e));
                }
                self.use_words(words);
                Old::Keep
            }
        }
    }

    /// Only a real change counts as one: a failed request is sent again after the next change.
    fn use_words(&mut self, words: std::collections::BTreeSet<String>) {
        if !self.words.iter().eq(words.iter()) {
            self.set_words(words.into_iter().collect());
        }
    }
}

/// Once a frame: a word that didn't reach the account's dictionary is said on the message bar.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn tell(ctx: &egui::Context) {
    with(|s| {
        s.ctx.get_or_insert_with(|| ctx.clone());
        if let Some(news) = s.news.take() {
            crate::house::toast(ctx, &news);
        }
    });
}

/// Once a frame: what failed is tried again by itself, at once when the connection is back.
#[cfg(target_arch = "wasm32")]
pub fn try_again(ctx: &egui::Context) {
    let wake = ctx.clone();
    let back = starbase_spell::web::came_back(move || wake.request_repaint());
    let now = ctx.input(|i| i.time);
    match with(|s| s.sync.due(now, back)) {
        Some(0.0) => net::send_next(),
        Some(left) => ctx.request_repaint_after(std::time::Duration::from_secs_f64(left)),
        None => {}
    }
}

/// Closing the page asks first while `unsaved`, and while a word is not on the account yet (words
/// this browser keeps itself are safe).
#[cfg(target_arch = "wasm32")]
pub fn guard_unload(unsaved: bool) {
    let unsent = || with(|s| s.source == Source::Server && s.sync.unsent(&s.words.iter().cloned().collect()));
    crate::unload_guard::set(unsaved || unsent());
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
            "source": format!("{:?}", s.source),
            "words": s.words,
            "error": s.error,
            "migrated": s.migrated,
            "marked": marked,
        })
    })
}

/// Add to dictionary: now in the checker, then on the server (or this browser when signed out).
pub fn add_word(word: &str) {
    let w = word.trim().to_lowercase();
    if w.is_empty() {
        return;
    }
    let before = with(|s| {
        let before = s.words.clone();
        s.set_words(before.iter().cloned().chain([w]).collect());
        before
    });
    net::changed(&before);
}

/// Removes a word from the account's list.
pub fn remove_word(word: &str) {
    let before = with(|s| {
        let before = s.words.clone();
        s.set_words(before.iter().filter(|x| x.as_str() != word).cloned().collect());
        before
    });
    net::changed(&before);
}

/// Adds many words at once (Settings, Import): the cleaned words of `text`.
pub fn import_text(text: &str) {
    let list = with(|s| spellprefs::import_words(text, s.words.len()));
    if list.is_empty() {
        return;
    }
    let before = with(|s| {
        let before = s.words.clone();
        s.set_words(before.iter().cloned().chain(list).collect());
        before
    });
    net::changed(&before);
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
    use starbase_spell::web;

    fn old_list() -> Vec<String> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item(spellprefs::OLD_WORDS_KEY).ok().flatten())
            .map(|t| t.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect())
            .unwrap_or_default()
    }

    fn store_old(list: &[String]) {
        if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = s.set_item(spellprefs::OLD_WORDS_KEY, &list.join("\n"));
        }
    }

    fn drop_old() {
        if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = s.remove_item(spellprefs::OLD_WORDS_KEY);
        }
    }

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
        let go = with(|s| {
            if s.source != Source::Unasked {
                return false;
            }
            s.source = Source::Loading;
            true
        });
        if !go {
            return;
        }
        send_next();
    }

    /// Sends what is waiting, one request at a time: an answer starts the next one.
    pub fn send_next() {
        let Some(op) = with(State::next_op) else { return };
        wasm_bindgen_futures::spawn_local(async move {
            let answer = web::send(&op).await;
            match with(|s| s.took(&answer, &old_list())) {
                Old::Keep => {}
                // Only what the account has now; what can't be a word there stays here.
                Old::Drop => {
                    let list = answer.unwrap_or_default();
                    let left: Vec<String> = old_list().into_iter().filter(|w| !list.contains(w)).collect();
                    if left.is_empty() { drop_old() } else { store_old(&left) }
                }
                Old::Store => local_save(&[]),
            }
            if let Some(ctx) = with(|s| s.ctx.clone()) {
                ctx.request_repaint();
            }
            send_next();
        });
    }

    /// The words were changed here: on to the account, or kept in this browser while there is none.
    pub fn changed(before: &[String]) {
        if with(|s| s.source) == Source::Server {
            return send_next();
        }
        local_save(before);
        with(|s| {
            if s.unread.is_some() {
                s.news = s.unread.clone();
            }
        });
    }

    /// The words kept in this browser while signed out.
    fn local_save(before: &[String]) {
        let list = with(|s| s.words.clone());
        store_old(&word_sync::keep_here(&old_list(), before, &list));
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

    pub fn load_words() {
        with(|s| {
            if s.source == Source::Unasked {
                s.source = Source::Local;
            }
        });
    }

    pub fn changed(_before: &[String]) {}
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
        let mut add = false;
        let mut close = false;
        let shown = egui::Area::new(egui::Id::unique("starsheets_spelling"))
            .fixed_pos(pos + egui::vec2(0.0, 14.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(0, crate::house::S as i8)).show(ui, |ui| {
                    crate::house::menu(ui, 220.0);
                    if list.is_empty() {
                        crate::house::menu_inset(ui, |ui| crate::house::note(ui, "No suggestions"));
                    }
                    for s in &list {
                        if crate::house::menu_row(ui, None, s, "", true) {
                            pick = Some(s.clone());
                        }
                    }
                    crate::house::menu_sep(ui);
                    if crate::house::menu_row(ui, None, &format!("Add \u{201c}{word}\u{201d} to dictionary"), "", true) {
                        add = true;
                    }
                    if crate::house::menu_row(ui, None, "Ignore", "Esc", true) {
                        close = true;
                    }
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
        if add {
            add_word(&word);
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
            s.words.clear();
            s.install(Speller::embedded(Language::EnGb));
        });
        assert!(known("colour") && known("London") && known("NHS") && known("cat's"), "good words and names pass");
        assert!(!known("wrld") && !known("color"), "UK marks wrld and the US spelling");
        assert_eq!(marked("colour wrld London"), vec!["wrld"]);
        assert!(suggestions("wrld").iter().any(|w| w == "world"));
        add_word("Wrld");
        assert!(known("wrld"), "an own word is right at once");
        remove_word("wrld");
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
            s.words.clear();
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
