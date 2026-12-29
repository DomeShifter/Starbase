//! Cards 631 (0b) and 623: a menu row that is not grey does something. For whoever may only view or
//! comment, no row opens a window whose OK is refused; and a row sent without settings changes
//! something, opens something or is grey.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui_kittest::Harness;
use serde_json::json;

use crate::shell::greyed;
use crate::shell_tests::{Win, is_greyed, menu, run, type_text, window};

/// Every command a menu holds, as (path, id, parameters).
fn all(h: &Harness<'static, Win>) -> Vec<(String, &'static str, &'static str)> {
    crate::shell::menu_rows(&h.state().app)
}

/// Rows that may open a window for somebody who can't change the document: it changes nothing there.
/// AutoCorrect opens Settings, which sets the person's own choices, which are not in the document.
const READING: &[&str] = &["ui.dialog:wordCount", "tools.search", "tools.autocorrect"];
/// The modes themselves: a mode is not a change to the text.
const MODES: &[&str] = &["stardocs.editing", "stardocs.suggesting", "stardocs.viewing"];

#[test]
fn a_viewer_and_a_commenter_get_no_window_that_would_fail() {
    for role in ["view.viewing", "view.commenting"] {
        let mut bad = Vec::new();
        let mut h = window(1400.0);
        type_text(&mut h, "Shared words");
        run(&mut h, role, json!({"value": true}));
        for (path, id, p) in all(&h) {
            // A row before this one may have changed the mode.
            run(&mut h, role, json!({"value": true}));
            if crate::shell::for_editors(id) || greyed(&h.state().app, id) || READING.contains(&id) || MODES.contains(&id) || id == "file.print" {
                continue;
            }
            let rev = h.state().app.session.rev();
            let p = serde_json::from_str(if p.is_empty() { "{}" } else { p }).unwrap();
            let w = h.state_mut();
            w.shell.row(&mut w.app, id, p);
            if w.app.dialog.take().is_some() {
                bad.push(format!("{path} ({id}) opens a window"));
            }
            if w.app.session.rev() != rev {
                bad.push(format!("{path} ({id}) changes the document"));
            }
        }
        assert!(bad.is_empty(), "{role}: {}", bad.join("; "));
    }
}

#[test]
fn the_menu_shows_them_grey_and_word_count_not() {
    let mut h = window(1400.0);
    type_text(&mut h, "Shared words");
    run(&mut h, "view.viewing", json!({"value": true}));
    menu(&mut h, &["File"]);
    assert!(is_greyed(&h, "Page setup") && !is_greyed(&h, "Print"));
    crate::shell_tests::close_menus(&mut h);
    menu(&mut h, &["Insert"]);
    assert!(is_greyed(&h, "Link") && is_greyed(&h, "Emoji") && is_greyed(&h, "Bookmark"));
    crate::shell_tests::close_menus(&mut h);
    menu(&mut h, &["Tools"]);
    assert!(!is_greyed(&h, "Word count"));
}

/// Who may only view or comment can't rename, bin or name a version; an editor who chose Viewing can.
#[test]
fn rows_about_the_file_go_by_the_persons_rights() {
    use crate::shell::for_editors;
    for id in ["stardocs.rename", "stardocs.bin", "stardocs.nameVersion"] {
        assert!(for_editors(id), "{id}");
    }
    for id in ["stardocs.makeCopy", "stardocs.versionHistory", "stardocs.download", "stardocs.settings", "ui.dialog:wordCount"] {
        assert!(!for_editors(id), "{id}");
    }
}

/// Card 623's fault, looked for everywhere: a row without settings that runs and nothing happens.
#[test]
fn a_row_without_settings_does_something_or_is_grey() {
    // Rows whose work is outside this window: another tab, the server, the clipboard, the browser,
    // the computer's voice (on a busy machine its answer comes later than these frames).
    const OUTSIDE: &[&str] = &[
        "file.open",
        "file.print",
        "file.exportPdf",
        "stardocs.bin",
        "stardocs.rename",
        "stardocs.share",
        "stardocs.download",
        "stardocs.makeCopy",
        "stardocs.saveTemplate",
        "edit.copy",
        "edit.paste",
        "edit.pasteText",
        "view.fullScreen",
        "insert.picture",
        "ui.changePicture",
        "review.readAloud",
    ];
    // Already so in a new document, or nothing there to act on.
    const NOTHING_YET: &[&str] = &[
        "stardocs.editing",
        "para.alignLeft",
        "stardocs.resetStyles",
        "stardocs.columns1",
        "view.printLayout",
        "edit.redo",
        "insert.removeHeader",
        "insert.removeFooter",
        "references.updateToc",
        "references.removeToc",
        "review.nextChange",
        "review.previousChange",
        "review.acceptAll",
        "review.rejectAll",
    ];
    // They keep a choice for the account, not for this window.
    const FOR_THE_ACCOUNT: &[&str] = &["stardocs.saveMyStyles", "stardocs.synonyms"];
    let mut bad = Vec::new();
    let rows = all(&window(1400.0));
    for (path, id, p) in rows {
        if !matches!(p, "" | "{}") || OUTSIDE.contains(&id) || NOTHING_YET.contains(&id) || FOR_THE_ACCOUNT.contains(&id) {
            continue;
        }
        let mut h = window(1400.0);
        type_text(&mut h, "Some words here");
        if greyed(&h.state().app, id) {
            continue;
        }
        let state = |h: &mut Harness<'static, Win>| {
            let view = h.state_mut().app.run("view.state", json!({})).unwrap();
            let shell = h.state_mut().state();
            let format = h.state_mut().app.run("format.state", json!({})).unwrap();
            let s = &h.state().app.session;
            let characters = h.state().shell.characters.picker.is_open();
            format!("{} {:?} {} {characters} {view} {format} {shell}", s.rev(), s.sel, h.state().app.dialog.is_some())
        };
        let before = state(&mut h);
        let w = h.state_mut();
        w.shell.row(&mut w.app, id, json!({}));
        crate::shell_tests::steps(&mut h, 2);
        if state(&mut h) == before {
            bad.push(format!("{path} ({id})"));
        }
    }
    assert!(bad.is_empty(), "rows that do nothing: {}", bad.join("; "));
}
