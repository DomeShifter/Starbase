//! Drive's view choices follow the account (card 142 slice 5): list or grid, sort, the list's
//! hidden columns, the grid's cards and the folder tree's "how much to show"; slice 6a adds
//! Photos' order (newest or oldest first); slice 6b adds spelling (on/off, UK or US English,
//! grammar) for Sheets, Docs and Slides; slice 7a adds Sheets' default formats for new sheets.
//! Drive keeps asking
//! for its old browser keys (`starsheets_home_*`, `tree_scope_drive`); this module answers them
//! from the settings engine while a person is signed in, and sends their changes there.
//!
//! Rules (card 142, James): a person whose account has no saved choices gets the defaults (what
//! this browser held is never copied, never asked about); this browser's old choices are offered
//! once through the one-time question ([`crate::settings_ask`]) and then cleared, so they are never
//! anyone else's later; Reset resets these too (they are names in the engine). Column widths stay
//! on this computer (screens differ): only the hidden/shown part of the columns key follows.
//! Nobody known to be signed in yet, the question still waiting, or no browser (desktop, tests of
//! the app): the old keys are read and written as before.

use crate::settings_sync::Local;
use serde_json::{Map, Value};
use std::cell::RefCell;

/// Compact mode's old browser keys, one per app (`browser::compact_key`). The account holds one
/// value for every app (James: compact mode is one setting for all apps, like Google's).
pub const COMPACT_KEYS: [&str; 3] = ["starbase.compact.sheets", "starbase.compact.docs", "starbase.compact.slides"];

/// This computer's own compact mode from its old per-app keys (read with `get`): on when any
/// app had it on, off when every stored one is off, `None` when none is stored (junk = none).
pub fn compact_here_with(get: impl Fn(&str) -> Option<String>) -> Option<bool> {
    let all: Vec<bool> = COMPACT_KEYS.iter().filter_map(|k| crate::browser::parse_compact(get(k).as_deref())).collect();
    (!all.is_empty()).then(|| all.contains(&true))
}

/// Compact mode when the engine answers (see [`follows`]): the account's, off when never chosen
/// or reset. `None` = read this browser's own key as before.
pub fn compact_read_with(l: &Local, held: bool) -> Option<bool> {
    follows(l, held).then(|| l.get("compact").and_then(|v| v.as_bool()).unwrap_or(false))
}

/// Chooses compact mode on the account when the engine answers. False = keep it in this
/// browser as before (not answered by the engine, or refused).
pub fn compact_write_with(l: &mut Local, held: bool, on: bool, now: u64) -> bool {
    if !follows(l, held) {
        return false;
    }
    let v = Value::Bool(on);
    l.get("compact").as_ref() == Some(&v) || l.set("compact", v, now).is_ok()
}

/// Choices made while the engine did not answer yet: the page still loading, or the one-time
/// question waiting (review of #896, LOW: they were wiped). They are kept for this page and
/// chosen on the account as soon as it answers, so they win over the account's value and are
/// never left out by the question. Each is tagged with who was known to be signed in when it was
/// made (`""` = nobody yet: the page's own person); another person's are dropped, never sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Early(Vec<(String, Value, String)>);

impl Early {
    /// Remembers `v` for `name` (a later choice replaces an earlier one).
    pub fn note(&mut self, name: &str, v: Value, who: &str) {
        self.0.retain(|(n, _, _)| n != name);
        self.0.push((name.to_string(), v, who.to_string()));
    }

    /// Takes the names made early out of `here` (this computer's old choices for the question):
    /// they are chosen anyway, so they are never asked about.
    pub fn keep_out(&self, here: &mut Map<String, Value>) {
        for (n, _, _) in &self.0 {
            here.remove(n);
        }
    }

    /// Chooses them on `l`'s owner's account once the engine answers (else keeps them). True =
    /// something was chosen.
    pub fn flush(&mut self, l: &mut Local, held: bool, now: u64) -> bool {
        if self.0.is_empty() || !follows(l, held) {
            return false;
        }
        let mut chosen = false;
        for (n, v, who) in std::mem::take(&mut self.0) {
            if (who.is_empty() || who == l.owner()) && l.get(&n).as_ref() != Some(&v) {
                chosen |= l.set(&n, v, now).is_ok();
            }
        }
        chosen
    }
}

thread_local! {
    static EARLY: RefCell<Early> = RefCell::default();
}

/// Signing out: choices made early on this page are never the next person's.
pub fn forget_early() {
    EARLY.with(|e| *e.borrow_mut() = Early::default());
}

fn note_early(name: &str, v: Value) {
    let who = crate::settings_sync::owner().unwrap_or_default();
    EARLY.with(|e| e.borrow_mut().note(name, v, &who));
}

/// Runs `f` on the engine's copy (with whether the question holds), after sending any early
/// choices it now answers for.
fn with_engine<R>(f: impl FnOnce(&mut Local, bool) -> R) -> Option<R> {
    let held = crate::settings_ask::hold();
    let now = now();
    let (chosen, r) = crate::settings_sync::with_local(|l| (EARLY.with(|e| e.borrow_mut().flush(l, held, now)), f(l, held)))?;
    if chosen {
        crate::settings_sync::keep_now();
    }
    Some(r)
}

/// Compact mode for every app (see [`compact_read_with`]); call once a frame.
pub fn compact_read() -> Option<bool> {
    with_engine(|l, held| compact_read_with(l, held)).flatten()
}

/// An app's compact mode change: true = taken by the account (this browser's old keys are
/// cleared), false = keep it in this browser (also kept for the account, see [`Early`]).
pub fn compact_write(on: bool) -> bool {
    let now = now();
    if with_engine(|l, held| compact_write_with(l, held, on, now)) != Some(true) {
        note_early("compact", Value::Bool(on));
        return false;
    }
    crate::settings_sync::keep_now();
    for k in COMPACT_KEYS {
        crate::scheme::unstore(k);
    }
    true
}

/// Each old browser key and the account setting it now lives in.
pub const KEYS: &[(&str, &str)] = &[
    ("starsheets_home_list", "drive.view"),
    ("starsheets_home_sort", "drive.sort"),
    ("starsheets_home_group", "drive.group"),
    ("starsheets_home_cols", "drive.hidden_columns"),
    ("starsheets_home_grid", "drive.grid"),
    ("tree_scope_drive", "drive.tree_scope"),
    // Slice 6b: spelling on/off, UK or US English and Docs' grammar switch, one for Sheets, Docs
    // and Slides (the JSON Sheets' Spelling tab has always written).
    (SPELL_KEY, "spell"),
    // Slice 6a: Photos newest or oldest first. `starsheets_home_photos` (engine name `photos.on`)
    // stays in this browser: it is written by every switch between Drive and Photos, so it is
    // where this tab last was, not a choice (following it would move other computers' open tabs).
    ("starsheets_home_photos_order", "photos.order"),
    // Slice 7b: Docs' default styles (for NEW documents only: Docs reads them only when it makes
    // one, or at Use my default styles; an open document never changes), Synonyms on
    // double-click ("on"/"off") and the View switches (`stardocs.flags` words).
    (DOCS_STYLES_KEY, "docs.my_styles"),
    ("stardocs.synonyms", "docs.synonyms_off"),
    (DOCS_FLAGS_KEY, "docs.flags"),
    // Card 626: Docs' last used special characters.
    ("stardocs.recentCharacters", "docs.recent_characters"),
    // Card 625: its last used emoji, and the skin tone chosen for them ("0" to "5").
    ("stardocs.recentEmoji", "docs.recent_emoji"),
    ("stardocs.emojiTone", "docs.emoji_tone"),
    // Slice 7a: Sheets' default formats (the JSON Settings > This spreadsheet has always written);
    // James (10 Dec): the account's apply to new sheets only, see `formats_read`.
    (FORMATS_KEY, "sheets.formats"),
    // Card 392: Sheets' Smart Fill suggestions on or off ("1" = off), one switch for the Tools
    // menu and File > Settings.
    (SMART_OFF_KEY, "sheets.smart_suggestions_off"),
    // Card 392 slice 2: completing a typed value from the column, and the function and name
    // list in formulas, each on or off ("1" = off), each in File > Settings > Suggestions.
    (VALUE_OFF_KEY, "sheets.value_complete_off"),
    (FORMULA_OFF_KEY, "sheets.formula_suggest_off"),
    // Card 642: the answer so far under a formula being typed ("1" = off, File > Settings >
    // Suggestions), and the help box left open ("1" = open; remembered, no row of its own).
    (ANSWER_OFF_KEY, "sheets.answer_preview_off"),
    (HELP_OPEN_KEY, "sheets.formula_help_open"),
];

/// Sheets' browser key of "Smart Fill suggestions off" (`"1"` = off).
pub const SMART_OFF_KEY: &str = "starsheets.smartFillOff";
/// Sheets' browser key of "complete what I type from the column off" (`"1"` = off).
pub const VALUE_OFF_KEY: &str = "starsheets.valueCompleteOff";
/// Sheets' browser key of "suggest functions and names in formulas off" (`"1"` = off).
pub const FORMULA_OFF_KEY: &str = "starsheets.formulaSuggestOff";
/// Sheets' browser key of "show the answer while typing off" (`"1"` = off).
pub const ANSWER_OFF_KEY: &str = "starsheets.answerPreviewOff";
/// Sheets' browser key of the formula help box left open (`"1"` = open).
pub const HELP_OPEN_KEY: &str = "starsheets.formulaHelpOpen";
/// Sheets' switches: true/false on the account, `"1"`/`"0"` in the browser.
const OFF_KEYS: [&str; 5] = [SMART_OFF_KEY, VALUE_OFF_KEY, FORMULA_OFF_KEY, ANSWER_OFF_KEY, HELP_OPEN_KEY];

/// The account's Smart Fill switch once the engine answers (`Some(None)` = never chosen or
/// reset: suggestions on); `None` = not answered (read this browser's own key). Cheap enough
/// for once a frame: no browser storage is read.
pub fn smart_off_read() -> Option<Option<String>> {
    off_read(SMART_OFF_KEY)
}

/// Sheets' Smart Fill switch: to the account when it answers (this browser's key is cleared),
/// else kept here as before (and for the account, see [`Early`]).
pub fn smart_off_save(off: bool) {
    off_save(SMART_OFF_KEY, off);
}

/// One of Sheets' suggestion switches ([`SMART_OFF_KEY`], [`VALUE_OFF_KEY`], [`FORMULA_OFF_KEY`])
/// on the account, as [`smart_off_read`].
pub fn off_read(key: &str) -> Option<Option<String>> {
    with_engine(|l, held| read_with(l, held, key, None)).flatten()
}

/// Saves one of Sheets' suggestion switches, as [`smart_off_save`].
pub fn off_save(key: &str, off: bool) {
    let word = if off { "1" } else { "0" };
    if !write(key, word) {
        crate::scheme::store(key, word);
    }
}

/// Whether one of Sheets' suggestion switches is off: the account's answer when it has one (never
/// chosen = on), else this browser's own key.
pub fn is_off(key: &str) -> bool {
    match off_read(key) {
        Some(account) => account.as_deref() == Some("1"),
        None => crate::scheme::stored(key).is_some_and(|v| v == "1"),
    }
}

/// Docs' browser key of my default styles (JSON, `mystyles.rs`).
pub const DOCS_STYLES_KEY: &str = "stardocs.myStyles";
/// Docs' browser key of its View switches (`shell.rs` `FLAGS_KEY`).
pub const DOCS_FLAGS_KEY: &str = "stardocs.flags";

/// Docs' View switches in their stored words, as Docs reads them (`Flags::sync`): the details bar
/// when "words" is there, the first pages and comments choice found; other words (the old
/// "compact", now its own setting) are dropped. Written in one order, defaults left out.
pub fn docs_flags_words(word: &str) -> String {
    let parts: Vec<&str> = word.split(',').collect();
    let words = word.contains("words").then_some("words");
    let pages = ["pages1", "pages2"].into_iter().find(|p| word.contains(p));
    // In Docs' `Comments::ALL` order; Expanded (the default) is written as nothing.
    let comments = ["commentsHide", "commentsMinimise", "commentsExpand", "commentsSideBar"].into_iter().find(|c| parts.contains(c));
    let comments = comments.filter(|c| *c != "commentsExpand");
    [words, pages, comments].into_iter().flatten().collect::<Vec<_>>().join(",")
}

/// The browser key of Sheets' formats (`settings::Prefs` in the Sheets app).
pub const FORMATS_KEY: &str = "starsheets_settings";

/// Sheets' formats when nothing is chosen: exactly what the app's `Prefs::default()` writes.
pub fn formats_default() -> Value {
    serde_json::json!({"locale": 0, "date": "dd/mm/yyyy", "time": "hh:mm:ss", "number": "", "separators": 0, "toolbar": null})
}

/// A stored formats choice's words as the account's value: every part filled in (a part missing
/// from an older save, or not a choice, is the default's, as the app reads it); `None` = not a
/// JSON object at all (junk: never offered, never sent).
fn formats_value(word: &str) -> Option<Value> {
    let stored: Map<String, Value> = serde_json::from_str(word).ok()?;
    let mut v = formats_default();
    for (k, x) in stored {
        let one = Value::Object(Map::from_iter([(k.clone(), x.clone())]));
        if v.get(&k).is_some() && crate::settings::check("sheets.formats", &one).is_ok() {
            v[k.as_str()] = x;
        }
    }
    Some(v)
}

/// The browser key of the spelling choice (`{"on", "lang", "grammar"}`, spellprefs.rs).
pub const SPELL_KEY: &str = "starsheets.spell";

/// Spelling when nothing is chosen: on, the table's first language (British English), grammar on.
pub fn spell_default() -> Value {
    serde_json::json!({"on": true, "lang": starbase_spell::Language::default().code(), "grammar": true})
}

/// A stored spelling choice's words as the account's value: every part filled in (a part that is
/// missing or not a choice is the default's, as the apps always read it); `None` = not a JSON
/// object at all (junk: never offered, never sent).
fn spell_value(word: &str) -> Option<Value> {
    let stored: Map<String, Value> = serde_json::from_str(word).ok()?;
    let mut v = spell_default();
    for (k, x) in stored {
        let one = Value::Object(Map::from_iter([(k.clone(), x.clone())]));
        if v.get(&k).is_some() && crate::settings::check("spell", &one).is_ok() {
            v[k.as_str()] = x;
        }
    }
    Some(v)
}

/// The formats a spreadsheet opens with, in their stored words (`Some(None)` = the defaults)
/// when the engine answers; `None` = not answered (read this browser's key, [`formats_text`]).
/// James (10 Dec): the account's formats apply to NEW sheets only, so Sheets takes them when a
/// spreadsheet opens (and at its own Save) and never changes the formats of one already open;
/// formats already given to cells are kept in the file and never change.
pub fn formats_read() -> Option<Option<String>> {
    with_engine(|l, held| read_with(l, held, FORMATS_KEY, None)).flatten()
}

/// See [`formats_read`]: the account's answer, else this browser's key as before.
pub fn formats_text() -> Option<String> {
    formats_read().unwrap_or_else(|| crate::scheme::stored(FORMATS_KEY))
}

/// Sheets' Settings Save: to the account when it answers (this browser's key is cleared), else
/// kept here as before (and for the account, see [`Early`]).
pub fn formats_save(text: &str) {
    if !write(FORMATS_KEY, text) {
        crate::scheme::store(FORMATS_KEY, text);
    }
}

/// The spelling choice's parts from its stored words (`None` = nothing stored): on, the
/// language code and grammar. Anything unreadable gives the default, as before.
pub fn spell_parts(text: Option<&str>) -> (bool, String, bool) {
    let v = text.and_then(spell_value).unwrap_or_else(spell_default);
    (
        v["on"].as_bool().unwrap_or(true),
        v["lang"].as_str().unwrap_or(starbase_spell::Language::default().code()).to_string(),
        v["grammar"].as_bool().unwrap_or(true),
    )
}

/// The account's spelling choice when the engine answers (`Some(None)` = never chosen or reset:
/// the default); `None` = not answered (read this browser's key, [`spell_text`]). Cheap enough
/// for once a frame: no browser storage is read.
pub fn spell_read() -> Option<Option<String>> {
    with_engine(|l, held| read_with(l, held, SPELL_KEY, None)).flatten()
}

/// The spelling choice in use, in its stored words (`None` = the default): the account's when it
/// answers, else this browser's own key as before.
pub fn spell_text() -> Option<String> {
    spell_read().unwrap_or_else(|| crate::scheme::stored(SPELL_KEY))
}

/// Sheets' Spelling tab's save: to the account when it answers (this browser's key is cleared),
/// else kept here as before (and for the account, see [`Early`]).
pub fn spell_save(text: &str) {
    if !write(SPELL_KEY, text) {
        crate::scheme::store(SPELL_KEY, text);
    }
}

/// The list's columns in order (Drive's `viewopts::COLS`).
const COLS: [&str; 4] = ["owner", "modified", "type", "size"];

/// The account setting behind an old key (`None` = a key that stays in the browser).
pub fn name_for(key: &str) -> Option<&'static str> {
    KEYS.iter().find(|(k, _)| *k == key).map(|(_, n)| *n)
}

/// An old key's stored words as the account's value (`None` = not a choice: junk, or for the
/// columns key, only widths). Every value is checked by the engine's own rules.
pub fn to_account(key: &str, word: &str) -> Option<Value> {
    let name = name_for(key)?;
    let v = match key {
        "starsheets_home_list" => Value::from(match word {
            "1" => "list",
            "0" => "grid",
            _ => return None,
        }),
        "starsheets_home_cols" => {
            let hidden: Vec<Value> = COLS
                .iter()
                .filter(|c| word.split(',').any(|p| p.strip_prefix('-').is_some_and(|p| p.split('=').next() == Some(**c))))
                .map(|c| Value::from(*c))
                .collect();
            if hidden.is_empty() && widths_only(Some(word)) == word {
                // Only widths (or nothing): no choice about which columns show.
                return None;
            }
            Value::Array(hidden)
        }
        DOCS_STYLES_KEY => serde_json::from_str(word).ok()?,
        "stardocs.synonyms" => Value::Bool(match word {
            "off" => true,
            "on" => false,
            _ => return None,
        }),
        DOCS_FLAGS_KEY => Value::from(docs_flags_words(word)),
        k if OFF_KEYS.contains(&k) => Value::Bool(match word {
            "1" => true,
            "0" => false,
            _ => return None,
        }),
        FORMATS_KEY => formats_value(word)?,
        SPELL_KEY => spell_value(word)?,
        _ => Value::from(word),
    };
    crate::settings::check(name, &v).ok().map(|()| v)
}

/// What Drive reads for `key`: the account's value in the old key's words. `account` = the value
/// in use (`None` = never chosen or reset: the default, read as nothing stored); `local` = what
/// this browser holds under `key` (only its column widths are used).
pub fn to_word(key: &str, account: Option<&Value>, local: Option<&str>) -> Option<String> {
    let account = account.filter(|v| name_for(key).is_some_and(|n| crate::settings::check(n, v).is_ok()));
    match key {
        "starsheets_home_cols" => {
            let hidden = |c: &str| account.and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| x.as_str() == Some(c)));
            let widths = widths_only(local);
            let width =
                |c: &str| widths.split(',').find(|p| p.split('=').next() == Some(c)).and_then(|p| p.split_once('=')).map(|(_, w)| w.to_string());
            let parts: Vec<String> = COLS
                .iter()
                .filter_map(|c| {
                    let w = width(c);
                    (hidden(c) || w.is_some())
                        .then(|| format!("{}{c}{}", if hidden(c) { "-" } else { "" }, w.map(|w| format!("={w}")).unwrap_or_default()))
                })
                .collect();
            (!parts.is_empty()).then(|| parts.join(","))
        }
        "starsheets_home_list" => account?.as_str().map(|v| if v == "list" { "1" } else { "0" }.to_string()),
        DOCS_STYLES_KEY => account.map(Value::to_string),
        "stardocs.synonyms" => account?.as_bool().map(|off| if off { "off" } else { "on" }.to_string()),
        k if OFF_KEYS.contains(&k) => account?.as_bool().map(|off| if off { "1" } else { "0" }.to_string()),
        FORMATS_KEY => account.map(Value::to_string),
        SPELL_KEY => account.map(Value::to_string),
        _ => account?.as_str().map(str::to_string),
    }
}

/// The column widths part of the columns key ("key=width", comma separated, in column order).
pub fn widths_only(local: Option<&str>) -> String {
    let parts: Vec<&str> = local
        .unwrap_or("")
        .split(',')
        .filter_map(|p| {
            let p = p.strip_prefix('-').unwrap_or(p);
            let (k, w) = p.split_once('=')?;
            (COLS.contains(&k) && w.parse::<f32>().is_ok_and(f32::is_finite)).then_some(p)
        })
        .collect();
    parts.join(",")
}

/// Whether the engine answers for `l`'s owner now: someone is known to be signed in, their
/// account was read, and the one-time question is not waiting (`held`).
fn follows(l: &Local, held: bool) -> bool {
    !held && !l.owner().is_empty() && l.is_fresh()
}

/// [`read`]'s work: `Some(answer)` when the engine answers `key` (see [`follows`]), `None` = read
/// this browser's key as before.
pub fn read_with(l: &Local, held: bool, key: &str, local: Option<&str>) -> Option<Option<String>> {
    let name = name_for(key)?;
    follows(l, held).then(|| to_word(key, l.get(name).as_ref(), local))
}

/// [`write`]'s work: `Some(local)` when the choice went to the account (`local` = what this
/// browser keeps under `key` now: the widths for the columns key, else nothing), `None` = keep it
/// in this browser as before (not answered by the engine, or refused).
pub fn write_with(l: &mut Local, held: bool, key: &str, word: &str, now: u64) -> Option<Option<String>> {
    let name = name_for(key)?;
    if !follows(l, held) {
        return None;
    }
    let v = choice(key, word)?;
    if l.get(name).as_ref() != Some(&v) {
        l.set(name, v, now).ok()?;
    }
    Some((key == "starsheets_home_cols").then(|| widths_only(Some(word))))
}

/// The account's value for a choice Drive writes under `key` (`None` = not a choice).
fn choice(key: &str, word: &str) -> Option<Value> {
    if key == "starsheets_home_cols" {
        // Every column shown is a choice too (the stored words then hold only widths).
        Some(to_account(key, word).unwrap_or(Value::Array(Vec::new())))
    } else {
        to_account(key, word)
    }
}

/// This browser's own old choices (`{name: value}`) for the one-time question, read with `get`:
/// Drive's views and compact mode.
pub fn here_with(get: impl Fn(&str) -> Option<String>) -> Map<String, Value> {
    let mut m: Map<String, Value> = KEYS.iter().filter_map(|(k, n)| Some((n.to_string(), to_account(k, &get(k)?)?))).collect();
    if let Some(on) = compact_here_with(&get) {
        m.insert("compact".into(), Value::Bool(on));
    }
    m
}

/// What decides Drive's view now (whose account, held or not, the values in use): when it changes
/// (signed in, the question answered, another computer's choice picked up, Reset, Undo), Drive
/// reads its view choices again.
pub fn stamp_with(l: Option<&Local>, held: bool) -> String {
    let Some(l) = l.filter(|l| follows(l, held)) else { return String::new() };
    let values: Vec<Value> = KEYS.iter().map(|(_, n)| l.get(n).unwrap_or(Value::Null)).collect();
    format!("{}\n{}", l.owner(), Value::Array(values))
}

/// Drive's read of an old key (see [`read_with`]).
pub fn read(key: &str) -> Option<Option<String>> {
    name_for(key)?;
    let local = crate::scheme::stored(key);
    with_engine(|l, held| read_with(l, held, key, local.as_deref())).flatten()
}

/// Drive's write of an old key: true = taken by the account (nothing else to do); false = keep
/// it in this browser (also kept for the account, see [`Early`]).
pub fn write(key: &str, word: &str) -> bool {
    let Some(name) = name_for(key) else { return false };
    let now = now();
    let Some(Some(local)) = with_engine(|l, held| write_with(l, held, key, word, now)) else {
        if let Some(v) = choice(key, word) {
            note_early(name, v);
        }
        return false;
    };
    crate::settings_sync::keep_now();
    match local {
        Some(w) if !w.is_empty() => crate::scheme::store(key, &w),
        _ => crate::scheme::unstore(key),
    }
    true
}

/// This browser's old Drive choices and compact mode, for the one-time question (choices made
/// on this page while it waited are left out: they are chosen anyway, see [`Early`]).
pub fn here() -> Map<String, Value> {
    let mut m = here_with(crate::scheme::stored);
    EARLY.with(|e| e.borrow().keep_out(&mut m));
    m
}

/// Called once the one-time question is settled for someone: this browser's old choices have
/// been offered (or ignored for an empty account), so they are cleared and never anyone else's.
/// Column widths stay. Only the keys whose rows are in `asked` (what the person has now been asked
/// about, [`crate::settings_ask::asked_rows`]): a key never offered is never removed (review r1 M1).
pub fn clear_here(asked: &[String]) {
    for (key, _) in KEYS.iter().filter(|(_, n)| asked.iter().any(|a| a == n)) {
        let keep = if *key == "starsheets_home_cols" { widths_only(crate::scheme::stored(key).as_deref()) } else { String::new() };
        if keep.is_empty() {
            crate::scheme::unstore(key);
        } else {
            crate::scheme::store(key, &keep);
        }
    }
    if asked.iter().any(|a| a == "compact") {
        for k in COMPACT_KEYS {
            crate::scheme::unstore(k);
        }
    }
}

/// See [`stamp_with`].
pub fn stamp() -> String {
    with_engine(|l, held| stamp_with(Some(l), held)).unwrap_or_default()
}

fn now() -> u64 {
    #[cfg(target_arch = "wasm32")]
    return js_sys::Date::now() as u64;
    #[cfg(not(target_arch = "wasm32"))]
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
#[path = "settings_view_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "settings_view_docs_tests.rs"]
mod docs_tests;
