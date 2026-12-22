//! A file's bytes on the page, and whether they really opened (card 418): a file that did not open
//! leaves a blank page, which must never be saved over it.

use starbase_design::own_doc::{DROPPED, DROPPED_PICTURE, Own, Turn};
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

/// Card 458: keeps the file's own document on the page. Another one that became active (the engine's
/// Open or New, mail merge) is closed and the file's own is back, with its unsaved typing. When that
/// one is closed, a blank page stands there until the caller has read the file again.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the desktop uses it from card 458 PR 2 on"))]
pub fn keep(app: &mut WordApp, own: &mut Own) -> Turn {
    let shown = app.session.document_id();
    let turn = own.look(Some(shown), |id| app.session.is_open(id));
    match turn {
        Turn::Ours => {}
        Turn::Back(id) => {
            if let Err(e) = app.run("view.switchWindows", serde_json::json!({ "id": id })) {
                log::error!("the file's own document did not come back: {e}");
            }
            let now = app.session.document_id();
            if own.look(Some(now), |id| app.session.is_open(id)) == Turn::Ours
                && let Err(e) = app.session.close_document(shown)
            {
                log::warn!("the other document stays open: {e}");
            }
        }
        Turn::Gone => own.placed(blank(app)),
    }
    turn
}

/// A blank page, not a file. The answer is its document.
pub fn blank(app: &mut WordApp) -> u64 {
    let mut blank = app.session.blank_document();
    crate::shell::docs_defaults(&mut blank);
    app.session.set_document(blank);
    app.session.path = None;
    app.session.dirty = false;
    app.session.document_id()
}

/// Whether a file dropped on the page goes into the document (a picture) or to its fonts. Anything
/// else would open beside it, or silently become a mail merge list.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the desktop uses it from card 458 PR 2 on"))]
pub fn drop_belongs(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    PICTURES.iter().any(|e| lower.ends_with(e)) || wordcraft_fonts::is_font_file_name(&lower)
}

/// What is said about a dropped file that does not go in ([`drop_belongs`]).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the desktop uses it from card 458 PR 2 on"))]
pub fn turned_away(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if OTHER_PICTURES.iter().any(|e| lower.ends_with(e)) { DROPPED_PICTURE } else { DROPPED }
}

/// Pictures the engine can't hold.
const OTHER_PICTURES: [&str; 8] = [".svg", ".heic", ".heif", ".avif", ".tif", ".tiff", ".ico", ".jxl"];

/// The pictures the engine takes from a drop.
const PICTURES: [&str; 8] = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".wmf", ".emf"];

#[cfg(test)]
#[path = "opening_tests.rs"]
mod tests;
