//! The one comment box (card 113) for Sheets, Docs and Slides: a new comment, a reply or an
//! edit, with the "@" list of the people the file is shared with, as in Google Sheets. Typing
//! "@" at a word start lists them, narrowed as you type; Enter, Tab or a click picks one and
//! writes "@Name ". Ctrl+Enter or the main button sends; Escape or Cancel drops the draft only
//! (the card or panel around it stays, #167).
//!
//! Data in, actions out, like `comment_thread.rs`: the app hands in the text, the people and the
//! words, and gets back [`ComposerEvent::Sent`] with the usernames the text names. Loading the
//! people and recording the mentions on the server stay in each app.

use super::Look;
use egui::{Id, Rect, Ui};

/// Most names the list shows.
pub const SHOWN: usize = 6;
/// Longest "@…" being typed that still counts as a name (display names can have spaces).
pub const LONGEST: usize = 30;

/// Someone who can be mentioned: the username the server records, the name the text shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub username: String,
    pub name: String,
}

/// The "@…" being typed at the end of `text`: (where the "@" is, what follows it). The "@" must
/// start the text or follow a space or newline.
pub fn typing(text: &str) -> Option<(usize, &str)> {
    let at = text.rfind('@')?;
    if text[..at].chars().next_back().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let query = &text[at + 1..];
    (query.chars().count() <= LONGEST && !query.contains('\n')).then_some((at, query))
}

/// People whose display name or username starts with `query` (or has a word that does).
pub fn matching<'a>(people: &'a [Person], query: &str) -> Vec<&'a Person> {
    let q = query.to_lowercase();
    people
        .iter()
        .filter(|p| {
            let (u, n) = (p.username.to_lowercase(), p.name.to_lowercase());
            u.starts_with(&q) || n.starts_with(&q) || n.split_whitespace().any(|w| w.starts_with(&q))
        })
        .take(SHOWN)
        .collect()
}

/// `text` with the "@…" being typed (from `at`) replaced by "@Name ".
pub fn insert(text: &str, at: usize, name: &str) -> String {
    format!("{}@{name} ", &text[..at])
}

/// Usernames of the people named in `text` as "@Name" (the name, then a space, punctuation or the end).
pub fn named(text: &str, people: &[Person]) -> Vec<String> {
    people
        .iter()
        .filter(|p| {
            let tag = format!("@{}", p.name);
            text.match_indices(&tag).any(|(i, _)| {
                let before = text[..i].chars().next_back();
                let after = text[i + tag.len()..].chars().next();
                before.is_none_or(char::is_whitespace) && after.is_none_or(|c| !c.is_alphanumeric())
            })
        })
        .map(|p| p.username.clone())
        .collect()
}

/// What the box is for and its words.
#[derive(Clone, Debug)]
pub struct ComposerView<'a> {
    /// The grey words in an empty box ("Reply or add others with @").
    pub hint: &'a str,
    /// The main button ("Comment", "Reply", "Save").
    pub send: &'a str,
    /// A draft is open: two lines and the Cancel / send buttons. Off: the one-line resting box.
    pub open: bool,
    /// Take the keyboard focus this frame.
    pub focus: bool,
    pub width: f32,
    /// Who the "@" list offers (not the signed-in person).
    pub people: &'a [Person],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposerEvent {
    /// Ctrl+Enter or the main button: the trimmed text and the usernames it names.
    Sent { text: String, named: Vec<String> },
    /// Escape or Cancel: drop the draft (only the draft).
    Cancelled,
}

#[derive(Debug, Default)]
pub struct ComposerOut {
    pub event: Option<ComposerEvent>,
    /// The text changed this frame (typed, or a name picked).
    pub changed: bool,
    pub has_focus: bool,
    /// What the "@" list shows now: (what is typed after "@", the names), for test hooks.
    pub list: Option<(String, Vec<String>)>,
    /// `comment:box`, `comment:send`, `comment:cancel`, `comment:mention-row`, for test targets.
    pub targets: Vec<(&'static str, Rect)>,
}

/// Draws the box (and its buttons when `view.open`) for `text`; `id` keeps the list's state.
pub fn comment_composer(ui: &mut Ui, look: &Look, id: Id, text: &mut String, view: &ComposerView) -> ComposerOut {
    // Tests-first stub: the box is not drawn yet.
    let _ = (ui, look, id, text, view);
    ComposerOut::default()
}
