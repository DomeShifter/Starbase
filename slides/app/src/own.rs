//! Card 458: the page saves one file, and DeckCraft can hold several presentations. The rule is the
//! shared `own_doc`; this is DeckCraft's side of it, without the browser, so it is tested natively.

use deckcraft_ui_egui::SlideApp;
use starbase_design::own_doc::{Own, Turn};

fn at(app: &SlideApp, uid: u64) -> Option<usize> {
    app.session.documents().iter().position(|d| d.uid == uid)
}

pub fn shown(app: &SlideApp) -> Option<u64> {
    app.session.active().map(|d| d.uid)
}

/// Keeps the file's own presentation on the page: another one that became active is closed and the
/// file's is back, with its unsaved changes. [`Turn::Gone`]: that one is closed, and the caller
/// reads the file again.
pub fn keep(app: &mut SlideApp, own: &mut Own) -> Turn {
    let now = shown(app);
    let turn = own.look(now, |uid| at(app, uid).is_some());
    if let Turn::Back(uid) = turn {
        if let Some(i) = now.and_then(|other| at(app, other)) {
            app.session.close_document(i);
        }
        if let Some(i) = at(app, uid) {
            app.session.set_active(i);
        }
        own.look(shown(app), |uid| at(app, uid).is_some());
    }
    turn
}

/// Opens the file's `bytes` on the page, which is then the file's own. False: they could not be
/// opened, and whose the page is has not changed. An empty page that stood there goes, also with
/// something on it: it was never the file, and left open behind it would count as unsaved for ever.
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code, reason = "the browser's and tests'"))]
pub fn open(app: &mut SlideApp, own: &mut Own, name: &str, bytes: &[u8]) -> bool {
    let before = shown(app);
    app.open_from_host(Some(name), bytes);
    match shown(app) {
        Some(now) if Some(now) != before => {
            if own.is_empty()
                && let Some(i) = before.and_then(|empty| at(app, empty))
            {
                app.session.close_document(i);
                if let Some(i) = at(app, now) {
                    app.session.set_active(i);
                }
            }
            own.placed(now);
            true
        }
        _ => false,
    }
}

/// Whether a file dropped on the page goes into the presentation (a picture, a sound, an outline):
/// not another presentation, which would open beside it, nor a file DeckCraft can only refuse.
pub fn drop_belongs(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !DOCUMENTS.iter().any(|e| lower.ends_with(e))
}

const DOCUMENTS: [&str; 10] = [".pptx", ".potx", ".ppsx", ".deckcraft", ".slidecraft", ".ppt", ".odp", ".pptm", ".docx", ".pdf"];

#[cfg(test)]
#[path = "own_tests.rs"]
mod tests;
