//! The one-time question (card 142 slice 4, mockup v1 screen 4): the first time a person signs in
//! on a computer whose own choices (kept in this browser from before the settings engine) differ
//! from their account's, they are asked once which to use. A value an account wrote here (marked
//! with whose account it was) is never this computer's choice, for anyone (review r1 M1).
//!
//! James's rules (card 142): "Keep the ones here" makes this computer's choices the account's;
//! "Use my account's" replaces this computer's choices; nothing is asked when nothing differs.
//! A person whose account has NO saved choices starts from the defaults (James, 11 Dec): what this
//! browser holds is never copied into their account and they are not asked, so person B signing
//! in after person A never gets A's choices. Asked once per person per computer (the answer is
//! remembered in this browser, keyed by the person).
//!
//! [`plan`] and [`apply`] are plain data over the settings engine's [`Local`] copy, so they are
//! tested natively; the browser glue below only reads and writes this computer's own keys.
//! Anything not known for certain (nobody signed in, the server not read yet) waits: nothing is
//! decided, nothing is written, and the account's choices are not taken over this computer's.

use crate::settings_sync::Local;
use serde_json::{Map, Value};

/// One choice this computer may hold on its own, as the question's table shows it.
pub struct Row {
    /// The setting's name in the engine.
    pub name: &'static str,
    /// The table's first column.
    pub label: &'static str,
    /// The value in use when nothing is chosen (also what a reset on the account means).
    pub default: fn() -> Value,
    /// The value in plain words for the table.
    pub words: fn(&Value) -> String,
}

fn scheme_words(v: &Value) -> String {
    crate::scheme::Scheme::parse(v.as_str()).unwrap_or_default().label().to_string()
}

fn view_words(v: &Value) -> String {
    if v.as_str() == Some("list") { "List" } else { "Grid" }.into()
}

const COL_WORDS: [(&str, &str); 4] = [("owner", "Owner"), ("modified", "Date modified"), ("type", "Type"), ("size", "Size")];

fn sort_words(v: &Value) -> String {
    let b = v.as_str().unwrap_or("000").as_bytes();
    let by = ["Name", "Date modified", "Size"].get(usize::from(b.first().map_or(0, |d| d.saturating_sub(b'0')))).copied().unwrap_or("Name");
    let order = if b.get(1) == Some(&b'1') { "reversed" } else { "in order" };
    let folders = if b.get(2) == Some(&b'1') { ", folders mixed in" } else { "" };
    format!("{by}, {order}{folders}")
}

/// "Folders by type, Starred by owner".
fn group_words(v: &Value) -> String {
    let place = |p: &str| match p {
        "folders" => "Folders",
        "sheet" => "Sheets",
        "doc" => "Docs",
        "slides" => "Slides",
        "board" => "Kanban",
        "starred" => "Starred",
        "search" => "Search",
        "shared" => "Shared with me",
        "recent" => "Recent",
        "bin" => "Bin",
        _ => "",
    };
    let part = |part: &str| {
        let (p, by) = part.split_once('=')?;
        Some(format!("{} by {}", place(p), crate::group::GroupBy::from_word(by)?.label().to_lowercase()))
    };
    let parts: Vec<String> = v.as_str().unwrap_or("").split(',').filter_map(part).collect();
    if parts.is_empty() { "None".into() } else { parts.join(", ") }
}

fn columns_words(v: &Value) -> String {
    let hidden: Vec<&str> =
        COL_WORDS.iter().filter(|(k, _)| v.as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(k)))).map(|(_, w)| *w).collect();
    if hidden.is_empty() { "All shown".into() } else { format!("Hidden: {}", hidden.join(", ")) }
}

fn cards_words(v: &Value) -> String {
    let b = v.as_str().unwrap_or("111").as_bytes();
    let on = |i: usize| if b.get(i) == Some(&b'0') { "off" } else { "on" };
    let size = ["Compact", "Medium", "Large"].get(usize::from(b.get(2).map_or(1, |d| d.saturating_sub(b'0')))).copied().unwrap_or("Medium");
    format!("{size}, pictures {}, dates {}", on(0), on(1))
}

fn tree_words(v: &Value) -> String {
    if v.as_str() == Some("all") { "Include subfolders" } else { "This folder" }.into()
}

fn compact_words(v: &Value) -> String {
    if v.as_bool() == Some(true) { "Menus hidden" } else { "Menus shown" }.into()
}

/// The choices that follow the account so far (slice 5: Drive's view choices; their old browser
/// keys are in [`crate::settings_view::KEYS`]; slice 5b: compact mode, old keys in
/// [`crate::settings_view::COMPACT_KEYS`]). A row added later is asked about once, by itself,
/// and only when this computer holds its own value that differs ([`plan_rows`]).
pub const ROWS: &[Row] = &[
    Row { name: "scheme", label: "Colour scheme", default: || Value::from("system"), words: scheme_words },
    Row { name: "drive.view", label: "Drive: list or grid", default: || Value::from("grid"), words: view_words },
    Row { name: "drive.sort", label: "Drive: sort", default: || Value::from("000"), words: sort_words },
    Row { name: "drive.group", label: "Drive: groups", default: || Value::from(""), words: group_words },
    Row { name: "drive.hidden_columns", label: "Drive: list columns", default: || Value::Array(Vec::new()), words: columns_words },
    Row { name: "drive.grid", label: "Drive: grid cards", default: || Value::from("111"), words: cards_words },
    Row { name: "drive.tree_scope", label: "Drive: folder tree", default: || Value::from("this"), words: tree_words },
    Row { name: "compact", label: "Compact mode", default: || Value::Bool(false), words: compact_words },
    // Slice 6a: Photos' order (old key in `settings_view::KEYS` too).
    Row { name: "photos.order", label: "Photos: order", default: || Value::from("new"), words: photos_order_words },
    // Slice 7a: Sheets' formats for new sheets (old key `settings_view::FORMATS_KEY`).
    Row { name: "sheets.formats", label: "Sheets: number and date formats", default: crate::settings_view::formats_default, words: formats_words },
    // Slice 6b: spelling in Sheets, Docs and Slides (old key `settings_view::SPELL_KEY`).
    Row { name: "spell", label: "Spelling", default: crate::settings_view::spell_default, words: spell_words },
    // Slice 7b: Docs' default styles for new documents, Synonyms on double-click and the View
    // switches (old keys in `settings_view::KEYS`).
    Row { name: "docs.my_styles", label: "Docs: my default styles", default: || Value::Array(Vec::new()), words: styles_words },
    // Card 392: Sheets' Smart Fill suggestions (old key `settings_view::SMART_OFF_KEY`).
    Row { name: "sheets.smart_suggestions_off", label: "Sheets: Smart Fill suggestions", default: || Value::Bool(false), words: synonyms_words },
    // Card 392 slice 2 (old keys `settings_view::VALUE_OFF_KEY` and `FORMULA_OFF_KEY`).
    Row {
        name: "sheets.value_complete_off",
        label: "Sheets: complete what I type from the column",
        default: || Value::Bool(false),
        words: synonyms_words,
    },
    Row {
        name: "sheets.formula_suggest_off",
        label: "Sheets: functions and names in formulas",
        default: || Value::Bool(false),
        words: synonyms_words,
    },
    // Card 642 (old key `settings_view::ANSWER_OFF_KEY`).
    Row { name: "sheets.answer_preview_off", label: "Sheets: show the answer while typing", default: || Value::Bool(false), words: synonyms_words },
    Row { name: "docs.synonyms_off", label: "Docs: synonyms on double-click", default: || Value::Bool(false), words: synonyms_words },
    Row { name: "docs.flags", label: "Docs: details bar, pages and comments", default: || Value::from("words"), words: docs_flags_words },
];

/// My default styles in words: their Normal text's font and size, so two saves can be told apart.
fn styles_words(v: &Value) -> String {
    let Some(a) = v.as_array().filter(|a| !a.is_empty()) else { return "None saved".into() };
    let normal = a.iter().find(|s| s["id"] == "Normal").map(|s| &s["chr"]);
    let font = normal.and_then(|c| c["font"].as_str()).map(str::to_string);
    let size = normal.and_then(|c| c["size"].as_f64()).map(|s| format!("{s} pt"));
    match [font, size].into_iter().flatten().collect::<Vec<_>>().join(" ") {
        n if n.is_empty() => format!("Saved ({} styles)", a.len()),
        n => format!("Saved: normal text {n}"),
    }
}

fn synonyms_words(v: &Value) -> String {
    if v.as_bool() == Some(true) { "Off" } else { "On" }.into()
}

fn docs_flags_words(v: &Value) -> String {
    let s = v.as_str().unwrap_or("words");
    let has = |w: &str| s.split(',').any(|x| x == w);
    let pages = if has("pages1") {
        "1 page"
    } else if has("pages2") {
        "2 pages"
    } else {
        "pages as many as fit"
    };
    let comments = if has("commentsHide") {
        "comments hidden"
    } else if has("commentsMinimise") {
        "comments minimised"
    } else if has("commentsSideBar") {
        "comments in the side-bar"
    } else {
        "comments expanded"
    };
    format!("Details bar {}, {pages}, {comments}", if has("words") { "shown" } else { "hidden" })
}

fn formats_words(v: &Value) -> String {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let number = Some(s("number")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Automatic".into());
    let sep = ["1,234.56", "1.234,56", "1 234,56", "1'234.56"].get(v["separators"].as_u64().unwrap_or(0) as usize).copied().unwrap_or("1,234.56");
    format!("Dates {}, times {}, numbers {number}, written {sep}", s("date"), s("time"))
}

fn photos_order_words(v: &Value) -> String {
    if v.as_str() == Some("old") { "Oldest first" } else { "Newest first" }.into()
}

fn spell_words(v: &Value) -> String {
    let (on, lang, grammar) = crate::settings_view::spell_parts(Some(&v.to_string()));
    let lang = starbase_spell::Language::from_code(&lang).unwrap_or_default().row().short;
    format!("{}, {lang}{}", if on { "On" } else { "Off" }, if grammar { "" } else { ", grammar off" })
}

/// The browser key that remembers `who` has been asked (or had nothing to be asked) here.
pub fn asked_key(who: &str) -> String {
    format!("starbase.settings.asked.{who}")
}

/// The rows `who` was asked about here, from the stored marker (review r1 M1: the marker is
/// versioned by the rows it covered, so rows added later are asked about once, by themselves).
/// Step 4 stored `"1"` and then only had the colour scheme row; since slice 5 the marker is the
/// list of row names. Anything else (a marker this version cannot read) covers nothing: the
/// person is asked again rather than having this computer's choices dropped unasked.
pub fn asked_rows(stored: Option<&str>) -> Vec<String> {
    match stored {
        None => Vec::new(),
        Some("1") => vec!["scheme".to_string()],
        Some(s) => serde_json::from_str::<Vec<String>>(s).unwrap_or_default(),
    }
}

/// The marker to store once `before` and every row in [`ROWS`] have been asked about.
pub fn asked_value(before: &[String]) -> String {
    let mut all: Vec<String> = before.to_vec();
    for r in ROWS {
        if !all.iter().any(|a| a == r.name) {
            all.push(r.name.to_string());
        }
    }
    Value::from(all).to_string()
}

/// One row of the table: this computer's value and the account's.
#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    pub name: &'static str,
    pub label: &'static str,
    pub here: Value,
    pub account: Value,
}

impl Diff {
    pub fn here_words(&self) -> String {
        row(self.name).map_or_else(String::new, |r| (r.words)(&self.here))
    }
    pub fn account_words(&self) -> String {
        row(self.name).map_or_else(String::new, |r| (r.words)(&self.account))
    }
}

fn row(name: &str) -> Option<&'static Row> {
    ROWS.iter().find(|r| r.name == name)
}

/// What to do for the person this copy belongs to.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Not known yet (nobody signed in, or the server has not answered a read): decide nothing.
    Wait,
    /// Nothing to ask (already asked here, nothing kept here, or nothing differs).
    Settled,
    /// The account has no saved choices: this computer's are ignored (nothing copied, nothing
    /// asked) and this browser starts from the defaults (`{name: default}` to write here).
    Defaults(Map<String, Value>),
    /// Ask which to use.
    Ask(Vec<Diff>),
}

/// The answer to the question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// "Keep the ones here": this computer's choices become the account's.
    KeepHere,
    /// "Use my account's": this computer takes the account's choices.
    UseAccount,
}

/// Decides for `l`'s owner, given whether they were already asked on this computer and this
/// computer's own values (`{name: value}`, only names in [`ROWS`]; a value that is not a valid
/// setting is ignored).
/// `asked` = asked about every row already (see [`plan_rows`]).
pub fn plan(l: &Local, asked: bool, here: &Map<String, Value>) -> Step {
    let asked: Vec<String> = if asked { ROWS.iter().map(|r| r.name.to_string()).collect() } else { Vec::new() };
    plan_rows(l, &asked, here)
}

/// [`plan`] for a person asked here before about the rows named in `asked` ([`asked_rows`]): only
/// the other rows are looked at, so a row added later is asked about (or set to the default for
/// an empty account) once, and a row already answered is never asked about again.
pub fn plan_rows(l: &Local, asked: &[String], here: &Map<String, Value>) -> Step {
    if l.owner().is_empty() || !l.is_fresh() {
        return Step::Wait;
    }
    let here: Map<String, Value> = here
        .iter()
        .filter(|(n, _)| !asked.iter().any(|a| a == *n))
        .filter(|(n, v)| row(n).is_some() && !v.is_null() && crate::settings::check(n, v).is_ok())
        .map(|(n, v)| (n.clone(), v.clone()))
        .collect();
    if here.is_empty() {
        return Step::Settled;
    }
    // No saved choice of any kind on the account (a reset counts as a choice: it is dated).
    // James (11 Dec): they may be someone else's, so start from the defaults instead.
    if crate::settings::NAMES.iter().all(|(n, _)| l.raw(n).is_none()) {
        return Step::Defaults(here.keys().filter_map(|n| row(n)).map(|r| (r.name.to_string(), (r.default)())).collect());
    }
    let diffs: Vec<Diff> = ROWS
        .iter()
        .filter_map(|r| {
            let h = here.get(r.name)?;
            let a = l.get(r.name).unwrap_or_else(r.default);
            (*h != a).then(|| Diff { name: r.name, label: r.label, here: h.clone(), account: a })
        })
        .collect();
    if diffs.is_empty() { Step::Settled } else { Step::Ask(diffs) }
}

/// This computer's own colour scheme for the question, from this browser's stored words: the
/// new key, the old Dark switch's, whose account the stored one came from ([`scheme::FROM_KEY`])
/// and "Only on this computer". `None` (left out of the question) when the switch is on (kept
/// here on purpose), when the stored value came from any account (review r1 M1: after a sign-out
/// it is the last person's account choice, never this computer's; for its owner it equals the
/// account anyway), when nothing was chosen here, and when the stored words are not a choice
/// (review r1 S1: junk is ignored, never turned into Match system). An old Dark switch left off
/// (`"0"`) is the default, so there is nothing to carry.
///
/// [`scheme::FROM_KEY`]: crate::scheme::FROM_KEY
pub fn scheme_here(new: Option<&str>, old_dark: Option<&str>, from: Option<&str>, only_here: bool) -> Option<crate::scheme::Scheme> {
    if only_here || from.is_some() {
        return None;
    }
    match new {
        Some(_) => crate::scheme::Scheme::parse(new),
        None => (old_dark == Some("1")).then_some(crate::scheme::Scheme::Dark),
    }
}

/// This computer's own values (`{name: value}`) as stored in this browser now (see [`scheme_here`]).
pub fn here() -> Map<String, Value> {
    use crate::scheme;
    let mut m = Map::new();
    let (new, old, from) = (scheme::stored(scheme::KEY), scheme::stored(scheme::OLD_DARK_KEY), scheme::stored(scheme::FROM_KEY));
    // Review r3 M1: a scheme left under the old browser-wide switch (slice 3b) is nobody's own:
    // never offered, never uploaded (it stays stored, unused).
    let kept = scheme::only_here() || scheme::stored(scheme::HERE_KEY).is_some();
    if let Some(s) = scheme_here(new.as_deref(), old.as_deref(), from.as_deref(), kept) {
        m.insert("scheme".into(), Value::from(s.word()));
    }
    // Drive's old view choices (slice 5) and compact mode (5b): cleared once the question is
    // settled, so only ever this computer's own from before.
    m.extend(crate::settings_view::here());
    m
}

/// Carries out `answer` for `owner` (the person who was asked). KeepHere: each value here is
/// chosen on the account (sent like any other change). UseAccount: returns the account's values
/// for this computer to write into its own keys; nothing is sent. `Err` (nothing changed) when the
/// copy is no longer `owner`'s, or a value would be refused.
pub fn apply(l: &mut Local, owner: &str, answer: Answer, diffs: &[Diff], now: u64) -> Result<Map<String, Value>, String> {
    if owner.is_empty() || l.owner() != owner {
        return Err("Someone else is signed in now, so nothing was changed.".into());
    }
    match answer {
        Answer::KeepHere => {
            for d in diffs {
                crate::settings::check(d.name, &d.here)?;
            }
            for d in diffs {
                l.set(d.name, d.here.clone(), now)?;
            }
            Ok(Map::new())
        }
        Answer::UseAccount => Ok(diffs.iter().map(|d| (d.name.to_string(), d.account.clone())).collect()),
    }
}

/// The question itself (mockup v1 screen 4), from house parts. Returns the answer when a button
/// was clicked and where "Use my account's" and "Keep the ones here" are (test hooks).
#[cfg(feature = "egui")]
pub fn dialog(ctx: &egui::Context, look: &crate::ui::Look, diffs: &[Diff]) -> (Option<Answer>, Vec<egui::Rect>) {
    use egui::RichText;
    let rows: Vec<[String; 3]> = diffs.iter().map(|d| [d.label.to_string(), d.here_words(), d.account_words()]).collect();
    let (picked, rects) = crate::ui::question_dialog_with(
        ctx,
        look,
        "settings_ask",
        "Which settings do you want to use?",
        "This computer has its own settings, and your account has different ones.",
        "Use my account's",
        "Keep the ones here",
        |ui| {
            ui.add_space(crate::current::space::M);
            egui::Grid::new("settings_ask_table").num_columns(3).spacing([24.0, 6.0]).show(ui, |ui| {
                for h in ["", "This computer", "Your account"] {
                    ui.label(RichText::new(h).size(crate::current::text::BODY).strong().color(look.dim));
                }
                ui.end_row();
                for r in &rows {
                    for c in r {
                        ui.label(RichText::new(c).size(crate::current::text::BODY).color(look.text));
                    }
                    ui.end_row();
                }
            });
            ui.add_space(crate::current::space::M);
            ui.add(crate::ui::copyable(
                RichText::new("Keep the ones here makes this computer's choices your account's too, so every computer you sign in to looks the same. Use my account's replaces this computer's choices with your account's.")
                    .size(crate::current::text::BODY)
                    .color(look.dim),
            ));
            ui.add_space(crate::current::space::S);
            ui.label(RichText::new("You are only asked this once.").size(crate::current::text::NOTE).color(look.dim));
        },
    );
    let answer = match picked {
        Some(0) => Some(Answer::UseAccount),
        Some(1) => Some(Answer::KeepHere),
        _ => None,
    };
    (answer, rects)
}

/// Draws the question for `diffs` when it may show now, else nothing (`None`): it waits while
/// `free` is false (a file is open: its own bars, like the external-content Allow, must stay
/// clickable) and while any other dialog is open, so it never covers, stacks above or blocks
/// another dialog's buttons (prod check of card 325, 11 Dec).
#[cfg(feature = "egui")]
pub fn show(ctx: &egui::Context, look: &crate::ui::Look, diffs: &[Diff], free: bool) -> Option<(Option<Answer>, Vec<egui::Rect>)> {
    // The top dialog of the last frame: another one (not this question) means wait. Drawn first in
    // the frame, the question is never above a dialog opened later either: that one is newer, so
    // it is on top, and the question steps aside from the next frame.
    let other = ctx.memory(|m| m.top_modal_layer()).is_some_and(|l| l.id != question_id());
    if !free || other {
        // Look again shortly: closing the other dialog may need no further input to repaint.
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
        return None;
    }
    Some(dialog(ctx, look, diffs))
}

/// The question's own dialog layer (as `crate::ui::question_dialog_with` names it).
#[cfg(feature = "egui")]
fn question_id() -> egui::Id {
    egui::Id::unique(("starbase_question", "settings_ask"))
}

/// Call every frame right after `settings_sync::tick`. True = hold: do not take the account's
/// choices over this computer's yet (not known yet, or the question is waiting for an answer).
pub fn hold() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web::hold();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Draws the question when one is waiting (Drive/Sheets) and it may show now (see [`show`]:
/// `free` = the Drive home is showing, no file open); returns the buttons' places
/// (`[Use my account's, Keep the ones here]`) for test hooks, empty when nothing is drawn.
#[cfg(feature = "egui")]
pub fn ui(ctx: &egui::Context, look: &crate::ui::Look, free: bool) -> Vec<egui::Rect> {
    #[cfg(target_arch = "wasm32")]
    return web::ui(ctx, look, free);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (ctx, look, free);
        Vec::new()
    }
}

/// Test hook support: `{"asking": [names], "settled": owner}`.
pub fn test_state() -> Value {
    #[cfg(target_arch = "wasm32")]
    return web::state();
    #[cfg(not(target_arch = "wasm32"))]
    Value::Null
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::{Answer, Diff, Step, apply, asked_key, asked_rows, asked_value, here, plan_rows};
    use crate::scheme::{self, Scheme};
    use crate::settings_sync;
    use serde_json::{Map, Value, json};
    use std::cell::RefCell;

    thread_local! {
        /// The person everything is settled for on this page.
        static SETTLED: RefCell<String> = const { RefCell::new(String::new()) };
        /// The question waiting for an answer: whose, and its rows.
        static ASK: RefCell<Option<(String, Vec<Diff>)>> = const { RefCell::new(None) };
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    fn write_here(values: &Map<String, Value>, owner: &str) {
        if let Some(v) = values.get("scheme") {
            scheme::save(Scheme::parse(v.as_str()).unwrap_or_default());
            scheme::mark_from_account(owner);
        }
    }

    /// The rows `owner` was asked about on this computer (see [`asked_rows`]).
    fn asked(owner: &str) -> Vec<String> {
        asked_rows(storage().and_then(|s| s.get_item(&asked_key(owner)).ok().flatten()).as_deref())
    }

    fn settle(owner: &str) {
        let now = asked_value(&asked(owner));
        if let Some(s) = storage() {
            let _ = s.set_item(&asked_key(owner), &now);
        }
        // Offered (or ignored for an empty account) once: never anyone else's later. Only the
        // rows this person has now been asked about (review r1 M1).
        crate::settings_view::clear_here(&asked_rows(Some(&now)));
        SETTLED.with(|x| *x.borrow_mut() = owner.to_string());
        ASK.with(|a| *a.borrow_mut() = None);
    }

    pub fn hold() -> bool {
        let Some(owner) = settings_sync::owner() else { return true };
        if SETTLED.with(|x| *x.borrow() == owner) {
            return false;
        }
        if ASK.with(|a| a.borrow().as_ref().is_some_and(|(o, _)| *o == owner)) {
            return true;
        }
        let asked = asked(&owner);
        let here = here();
        match settings_sync::with_local(|l| plan_rows(l, &asked, &here)).unwrap_or(Step::Wait) {
            Step::Wait => true,
            Step::Settled => {
                settle(&owner);
                false
            }
            Step::Defaults(m) => {
                // Nothing is sent: this browser alone goes back to the defaults, marked as this
                // person's account's (an empty account means the defaults).
                write_here(&m, &owner);
                settle(&owner);
                false
            }
            Step::Ask(d) => {
                ASK.with(|a| *a.borrow_mut() = Some((owner, d)));
                true
            }
        }
    }

    pub fn ui(ctx: &egui::Context, look: &crate::ui::Look, free: bool) -> Vec<egui::Rect> {
        let Some((owner, diffs)) = ASK.with(|a| a.borrow().clone()) else { return Vec::new() };
        // Only ever the signed-in person's own question.
        if settings_sync::owner().as_deref() != Some(owner.as_str()) {
            ASK.with(|a| *a.borrow_mut() = None);
            return Vec::new();
        }
        // Waits (drawn later) while a file is open or another dialog is up: never blocks them.
        let Some((answer, rects)) = super::show(ctx, look, &diffs, free) else { return Vec::new() };
        if let Some(answer) = answer {
            let now = js_sys::Date::now() as u64;
            match settings_sync::with_local(|l| apply(l, &owner, answer, &diffs, now)) {
                Some(Ok(to_here)) => {
                    write_here(&to_here, &owner);
                    settings_sync::keep_now();
                    settle(&owner);
                    if answer == Answer::KeepHere {
                        log::info!("settings: kept this computer's choices for the account");
                    }
                }
                // Not this person's copy any more: ask nothing, change nothing, decide again.
                _ => ASK.with(|a| *a.borrow_mut() = None),
            }
        }
        rects
    }

    pub fn state() -> Value {
        let asking: Vec<&str> = ASK.with(|a| a.borrow().as_ref().map(|(_, d)| d.iter().map(|d| d.name).collect()).unwrap_or_default());
        json!({ "asking": asking, "settled": SETTLED.with(|x| x.borrow().clone()) })
    }
}

#[cfg(test)]
#[path = "settings_ask_tests.rs"]
mod tests;
