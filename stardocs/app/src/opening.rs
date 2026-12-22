//! A file's bytes on the page, and whether they really opened (card 418): a file that did not open
//! leaves a blank page, which must never be saved over it.

use wordcraft_ui_egui::WordApp;

/// Why a file did not open, for "Couldn't open the document (…)".
pub const DAMAGED: &str = "the file is damaged, or isn't really a document";
pub const LOCKED: &str = "it needs its password";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Got {
    /// The document is on the page.
    Shown,
    /// A question is open (the file's password), asked over this document: see [`settled`].
    Asking(u64),
    /// Not opened, and why; the page is as it was.
    Failed(&'static str),
}

pub fn open(app: &mut WordApp, name: &str, bytes: &[u8]) -> Got {
    let before = app.session.document_id();
    let data = wordcraft_engine::cmd::insert::base64_encode(bytes);
    match app.run("file.open", serde_json::json!({ "path": name, "data": data })) {
        Err(e) => {
            log::warn!("{name} did not open: {e}");
            Got::Failed(DAMAGED)
        }
        Ok(_) if app.session.document_id() == before => Got::Asking(before),
        Ok(_) => shown(app),
    }
}

/// What became of the question asked over document `before`; `None` while it is open.
pub fn settled(app: &mut WordApp, before: u64) -> Option<Got> {
    if app.dialog.is_some() {
        return None;
    }
    Some(if app.session.document_id() == before { Got::Failed(LOCKED) } else { shown(app) })
}

/// Opening a file is not a change to it. The new session takes over how the last one was shown, and
/// the held page (Viewing) hid comments and suggestions: they show again, unless Viewing is chosen.
fn shown(app: &mut WordApp) -> Got {
    crate::shell::run(app, "review.markup", serde_json::json!({ "value": "all" }));
    app.ui.backstage = false;
    app.session.dirty = false;
    Got::Shown
}

#[cfg(test)]
#[path = "opening_tests.rs"]
mod tests;
