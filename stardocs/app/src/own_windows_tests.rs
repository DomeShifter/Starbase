//! Card 631: which windows of WordCraft's a person can still meet in Docs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use std::collections::BTreeSet;

use egui_kittest::Harness;
use serde_json::{Value, json};
use wordcraft_engine::cmd::objects::selected;

use crate::shell_tests::{PNG, Win, run, steps, type_text, window};

/// Those a menu row, a button or a key leads to. The list may only get shorter: a window of Docs' own takes the
/// place of each (`OwnWindow::takes`).
const STILL_WORDCRAFT: &[&str] = &[
    "bookmark",
    "caption",
    "createSource",
    "font",
    "insertTable",
    "pageNumbers",
    "pasteSpecial",
    "pictureSize",
    "replace",
    "sourceManager",
    "splitCells",
    "tableCellMargins",
    "tableProperties",
    "tabs",
];

/// Names `ui.dialog` knows; what a picture or a table needs says so where there is none.
const NAMES: &[&str] = &[
    "font",
    "paragraph",
    "tabs",
    "borders",
    "insertTable",
    "pageSetup",
    "link",
    "bookmark",
    "wordCount",
    "zoom",
    "watermark",
    "phonetic",
    "newStyle",
    "modifyStyle",
    "manageStyles",
    "newTableStyle",
    "commands",
    "macros",
    "icons",
    "pasteSpecial",
    "replace",
    "about",
    "insertMergeField",
    "tableProperties",
    "tableCellMargins",
    "defineList",
    "trackChangesOptions",
    "customizeKeyboard",
    "customizeRibbon",
    "noteOptions",
    "templates",
    "organizer",
    "customProperties",
    "dateTime",
    "columns",
    "symbol",
    "field",
    "dropCap",
    "pageNumbers",
    "caption",
    "createSource",
    "sourceManager",
    "splitCells",
    "lineNumbers",
    "hyphenation",
];

/// Words alone, the caret in a table, an image and a shape chosen.
fn places() -> Vec<(&'static str, Harness<'static, Win>)> {
    let place = |id: &str, p: Value| {
        let mut h = window(1400.0);
        if id.is_empty() {
            type_text(&mut h, "Text");
            return h;
        }
        run(&mut h, id, p);
        if id != "insert.table" && selected(&h.state().app.session).is_none() {
            let sel = &mut h.state_mut().app.session.sel;
            sel.anchor.off = sel.focus.off - 3;
        }
        h
    };
    vec![
        ("words", place("", Value::Null)),
        ("table", place("insert.table", json!({"rows": 2, "cols": 2}))),
        ("image", place("insert.picture", json!({"data": PNG, "width": 100}))),
        ("shape", place("insert.shape", json!({"kind": "ellipse"}))),
    ]
}

fn shown(h: &mut Harness<'static, Win>) -> Option<&'static str> {
    steps(h, 2);
    let name = h.state().app.dialog.as_ref().map(|d| d.name());
    h.state_mut().app.dialog = None;
    name
}

#[test]
fn only_these_windows_are_still_wordcrafts() {
    let mut still = BTreeSet::new();
    for (place, mut h) in places() {
        for name in NAMES {
            h.state_mut().app.run("ui.dialog", json!({"name": name})).ok();
            still.extend(shown(&mut h));
        }
        h.state_mut().app.run("picture.size", json!({})).ok();
        let size = shown(&mut h);
        assert_eq!(size, (place == "shape").then_some("pictureSize"), "{place}: an image has a window of Docs' own");
        still.extend(size);
    }
    assert_eq!(still.into_iter().collect::<Vec<_>>(), STILL_WORDCRAFT);
}

/// What each menu row opens where it isn't grey: no window that the list above leaves out.
#[test]
fn the_menus_lead_to_no_other_window_of_wordcrafts() {
    let (mut met, mut others) = (BTreeSet::new(), BTreeSet::new());
    for (place, mut h) in places() {
        let app = &mut h.state_mut().app;
        let (doc, sel) = (app.session.doc.clone(), app.session.sel.clone());
        for (row, id, params) in crate::shell::menu_rows(app) {
            // Files, printing and Docs' own.
            if ["file.", "stardocs."].iter().any(|x| id.starts_with(x)) || crate::own_windows::of(id).is_some() {
                continue;
            }
            app.session.set_document(doc.clone());
            app.session.sel = sel.clone();
            app.dialog = None;
            if crate::shell::greyed(app, id) {
                continue;
            }
            let (id, p) = match id.split_once(':') {
                Some((id, name)) => (id, json!({"name": name})),
                None => (id, serde_json::from_str(params).unwrap_or(json!({}))),
            };
            app.run(id, p).ok();
            crate::own_windows::take(app);
            if let Some(d) = &app.dialog {
                met.insert(d.name());
                if !STILL_WORDCRAFT.contains(&d.name()) {
                    others.insert(format!("{row} opens {} ({place})", d.name()));
                }
            }
        }
    }
    assert!(others.is_empty(), "{others:?}");
    assert!(met.contains("tableProperties") && met.contains("insertTable"), "the rows do open windows: {met:?}");
}

/// Whatever asks for one of these, it doesn't show.
#[test]
fn windows_docs_never_has_do_not_open() {
    for name in crate::own_windows::NEVER {
        let mut h = window(1400.0);
        // A drop cap needs a letter.
        type_text(&mut h, "Text");
        h.state_mut().app.run("ui.dialog", json!({"name": name})).unwrap();
        assert_eq!(h.state().app.dialog.as_ref().map(|d| d.name()), Some(name), "asked for");
        steps(&mut h, 1);
        assert!(h.state().app.dialog.is_none(), "{name}");
    }
}
