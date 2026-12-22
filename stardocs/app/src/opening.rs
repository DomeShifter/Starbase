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

/// The document arrives by itself: the keyboard stays where it is. (WordCraft gives it to the page of
/// every document it opens, and the letters being typed in the title box went into the document.)
pub fn open(app: &mut WordApp, name: &str, bytes: &[u8]) -> Got {
    let want_focus = app.canvas.want_focus;
    let got = open_file(app, name, bytes);
    app.canvas.want_focus = want_focus;
    got
}

fn open_file(app: &mut WordApp, name: &str, bytes: &[u8]) -> Got {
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

/// Opening a file is not a change to it. The document takes over how the held page was shown
/// (Viewing, without comments and suggestions) when it takes its place, and part of it when it opens
/// beside it: both ways it starts editable, with them shown.
fn shown(app: &mut WordApp) -> Got {
    for (id, value) in [("view.viewing", false.into()), ("review.markup", "all".into())] as [(&str, serde_json::Value); 2] {
        if let Err(e) = app.run(id, serde_json::json!({ "value": value })) {
            log::warn!("{id}: {e}");
        }
    }
    app.ui.backstage = false;
    app.session.dirty = false;
    Got::Shown
}

#[cfg(test)]
#[path = "opening_tests.rs"]
mod tests;
