//! Format › Paragraph styles › Options, as in Google Docs: save the document's paragraph styles
//! as my default styles (kept in the browser), use them in this document, or reset this
//! document's styles to Docs' own. New documents start with my default styles once saved
//! ([`crate::shell::docs_defaults`]).
//!
//! The styles are Docs' set only: Normal text, Title, Subtitle and Headings 1 to 6. Using or
//! resetting them is one undo step.

use starbase_design::ui::message_bar;
use wordcraft_doc::Document;
use wordcraft_doc::styles::{Style, StyleSheet};
use wordcraft_ui_egui::WordApp;

use crate::shell::store;
use crate::style_match::{HEADINGS, count_all, style_called};

/// Where my default styles are kept (the browser's `localStorage`), as JSON.
/// Since card 142 slice 7b they follow the account (engine name `docs.my_styles`).
const KEY: &str = starbase_design::settings_view::DOCS_STYLES_KEY;
/// Docs' paragraph styles, by WordCraft's style ids (the account takes only these).
const DOCS_STYLES: &[&str] = starbase_design::settings::DOCS_STYLES;
/// The most stored text read back.
const MAX_STORED: usize = 256 << 10;

/// Who said the message, for its button.
const OWNER: &str = "my-styles";

/// Docs' styles as `doc` has them, under our own ids: a Word file in another language has the same names
/// ("heading 1") with ids of its own ("berschrift1"), and what a style is based on goes by id too.
pub(crate) fn docs_styles(doc: &Document) -> Vec<Style> {
    let ours = |id: &'static str| {
        let name = HEADINGS.iter().find(|h| h.0 == id).map_or(id, |h| h.1);
        style_called(&doc.styles, id, name).map(|s| (id, s))
    };
    let found: Vec<(&'static str, &Style)> = DOCS_STYLES.iter().filter_map(|id| ours(id)).collect();
    let builtin = StyleSheet::builtin();
    let renamed = |id: &mut Option<String>| {
        if let Some((ours, _)) = found.iter().find(|(_, s)| id.as_deref() == Some(s.id.as_str())) {
            *id = Some((*ours).to_string());
        }
    };
    let own = |(id, s): &(&'static str, &Style)| {
        let mut s = (*s).clone();
        renamed(&mut s.based_on);
        renamed(&mut s.next);
        if s.id != *id {
            s.id = (*id).to_string();
            s.linked = builtin.get(id).and_then(|b| b.linked.clone());
        }
        s
    };
    found.iter().map(own).collect()
}

/// My default styles, if saved: the account's once it answers (card 142 slice 7b), else this
/// browser's. Read only when a new document is made or at Use my default styles, so a document
/// already open never changes when they arrive or change (James: new documents only).
fn saved() -> Option<Vec<Style>> {
    let text = starbase_design::settings_view::read(KEY).unwrap_or_else(|| store::get(KEY)).filter(|t| t.len() <= MAX_STORED)?;
    serde_json::from_str::<Vec<Style>>(&text).ok().filter(|v| !v.is_empty())
}

/// Puts `styles` in place of `doc`'s styles of the same ids (adding any it lacks).
fn put(doc: &mut Document, styles: Vec<Style>) {
    let sheet = std::sync::Arc::make_mut(&mut doc.styles);
    for st in styles.into_iter().filter(|st| DOCS_STYLES.contains(&st.id.as_str())) {
        match sheet.get_mut(&st.id) {
            Some(old) => *old = st,
            None => sheet.styles.push(st),
        }
    }
}

/// A new document's styles: my default styles, when saved.
pub fn apply_saved(doc: &mut Document) {
    if let Some(styles) = saved() {
        put(doc, styles);
    }
}

/// Whether my default styles are saved (Use my default styles is greyed until they are).
pub fn have_saved() -> bool {
    saved().is_some()
}

/// In the bar at the bottom: Docs has no status line.
fn say(ctx: &egui::Context, words: &str) {
    message_bar::say(ctx, OWNER, words, None);
}

/// "Show" was pressed on the message: the panel with the headings that weren't used.
pub fn wants_panel(ctx: &egui::Context) -> bool {
    message_bar::take_action(ctx, OWNER)
}

/// Save as my default styles: this document's Docs styles, for new documents and Use my
/// default styles.
pub fn save(app: &mut WordApp, ctx: &egui::Context) {
    match serde_json::to_string(&docs_styles(&app.session.doc)) {
        // Signed in but too big for the account: kept nowhere (this browser's copy would be
        // hidden by the account's answer), and it says so.
        Ok(json) if starbase_design::settings_sync::owner().is_some() && starbase_design::settings_view::to_account(KEY, &json).is_none() => {
            say(ctx, "Couldn't save your default styles: they are too big to keep with your account")
        }
        Ok(json) => {
            // To the account when it answers, else this browser (and for the account as soon
            // as it answers, card 142 slice 7b).
            if !starbase_design::settings_view::write(KEY, &json) {
                store::set(KEY, &json);
            }
            let (words, some) = crate::styles_panel::saved_words(&count_all(&app.session.doc));
            message_bar::say(ctx, OWNER, &words, some.then_some("Show"));
        }
        Err(e) => say(ctx, &format!("Couldn't save your default styles: {e}")),
    }
}

/// Use my default styles in this document.
pub fn use_saved(app: &mut WordApp, ctx: &egui::Context) {
    match saved() {
        Some(styles) => replace(app, "Use my default styles", styles),
        None => say(ctx, "No default styles saved yet: Format › Paragraph styles › Options › Save as my default styles"),
    }
}

/// Reset styles: Docs' own look (Roboto 12, as a new blank document), not my default styles.
pub fn reset(app: &mut WordApp) {
    let mut blank = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_look(&mut blank);
    replace(app, "Reset styles", docs_styles(&blank));
}

/// Puts `styles` into the open document as one undo step.
fn replace(app: &mut WordApp, label: &str, styles: Vec<Style>) {
    let s = &mut app.session;
    s.checkpoint(label);
    put(&mut s.doc, styles);
    s.touch();
}
