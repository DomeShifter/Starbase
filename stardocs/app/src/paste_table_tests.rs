//! Card 366 (S1b): what a pasted table does in the Docs window: the note when a table was cut to
//! 63 columns (title row, `Link::news`), and the paste keys (Ctrl+V formatted, Ctrl+Shift+V plain,
//! Shift+Insert formatted). The formatted copy comes through the engine's own `clipboard_html`
//! service here, as on the desktop; the browser's copy event is S1a's part.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;
use wordcraft_doc::{Block, StoryRef};
use wordcraft_ui_egui::{Services, WordApp};

use crate::localfile::{Folders, Link, LocalFile, temp_dir};

const NOTE: &str = "Only the first 63 columns were pasted";

struct Win {
    app: WordApp,
    shell: crate::shell::Shell,
    link: Option<Link>,
}

/// The html the "system clipboard" holds, for the window's `clipboard_html` service.
type Clip = Rc<RefCell<Option<String>>>;

fn table_html(rows: usize, cols: usize) -> String {
    let mut h = String::from("<table>");
    for r in 0..rows {
        h.push_str("<tr>");
        for c in 0..cols {
            h.push_str(&format!("<td><b>r{r}c{c}</b></td>"));
        }
        h.push_str("</tr>");
    }
    h.push_str("</table>");
    h
}

fn table_text(rows: usize, cols: usize) -> String {
    (0..rows).map(|r| (0..cols).map(|c| format!("r{r}c{c}")).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n")
}

/// A Docs window with the formatted copy `clip` holds, over a local file when `with_link`.
fn window(tag: &str, with_link: bool, clip: &Clip) -> Harness<'static, Win> {
    let c = clip.clone();
    let services = Services { clipboard_html: Some(Box::new(move || c.borrow().clone())), ..Services::default() };
    let (mut app, link) = if with_link {
        let dir = temp_dir(tag);
        let folders = Folders { documents: dir.join("home/Documents/Starbase"), data: dir.join("home/data") };
        let link = Link::new(Box::new(LocalFile::new_in(folders.documents.clone())), folders);
        let mut app = crate::native::make_app(&link, services, None);
        app.ui.language = "en".into();
        (app, Some(link))
    } else {
        let mut doc = wordcraft_engine::blank_document(&Default::default());
        crate::shell::docs_defaults(&mut doc);
        let mut app = WordApp::new(wordcraft_engine::Session::new(doc), services).with_chrome(wordcraft_ui_egui::HostChrome {
            title_bar: false,
            ribbon: false,
            status_bar: false,
        });
        app.ui.language = "en".into();
        crate::looks::apply(&mut app);
        (app, None)
    };
    app.autosave = false;
    let win = Win { app, shell: crate::shell::Shell::default(), link };
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, w: &mut Win| {
            starbase_design::header::note_root(ui);
            egui_extras::install_image_loaders(ui.ctx());
            w.app.logic(ui.ctx());
            if let Some(link) = &w.link {
                link.tick(&mut w.app, ui.ctx());
            }
            w.shell.ui(&mut w.app, ui, w.link.as_ref());
            w.app.ui(ui);
        },
        win,
    );
    steps(&mut h, 6);
    h
}

fn steps(h: &mut Harness<'static, Win>, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        let ctx = h.ctx.clone();
        h.state_mut().app.raw_input_hook(&ctx, &mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

/// Press `key` with `mods` and the browser's paste event with `text` in the same frame, as a
/// Ctrl+V does (the key first, then the paste), then let go.
fn press_paste(h: &mut Harness<'static, Win>, key: Key, mods: Modifiers, text: &str) {
    h.input_mut().events.push(Event::ModifiersChanged(mods));
    h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: mods });
    h.input_mut().events.push(Event::Paste(text.into()));
    steps(h, 1);
    h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: mods });
    h.input_mut().events.push(Event::ModifiersChanged(Modifiers::NONE));
    steps(h, 4);
    steps(h, 2);
}

fn tables(h: &Harness<'static, Win>) -> Vec<wordcraft_doc::Table> {
    h.state().app.session.doc.body.iter().filter_map(|b| if let Block::Table(t) = &**b { Some(t.clone()) } else { None }).collect()
}

fn body_text(h: &Harness<'static, Win>) -> String {
    h.state().app.session.doc.plain_text(StoryRef::Body)
}

const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };
const CTRL_SHIFT: Modifiers = Modifiers { alt: false, ctrl: true, shift: true, mac_cmd: false, command: true };
const SHIFT: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: false };

#[test]
fn a_table_cut_to_63_columns_says_so_in_the_title_row() {
    let clip: Clip = Rc::new(RefCell::new(Some(table_html(2, 64))));
    let mut h = window("s366-cut", true, &clip);
    assert!(h.query_by_label(NOTE).is_none(), "no note before a paste");
    press_paste(&mut h, Key::V, CTRL, &table_text(2, 64));
    let t = tables(&h);
    assert_eq!(t.len(), 1, "the paste is a table");
    assert_eq!(t[0].grid.len(), 63, "cut at 63 columns");
    assert!(h.query_by_label(NOTE).is_some(), "the notice is in the title row");
    assert_eq!(h.state().link.as_ref().unwrap().notice().as_deref(), Some(NOTE));
    let state = {
        let w = h.state_mut();
        w.shell.test_state(&mut w.app, w.link.as_ref())
    };
    assert_eq!(state["notice"], NOTE);
}

#[test]
fn a_table_that_fits_gives_no_note() {
    let clip: Clip = Rc::new(RefCell::new(Some(table_html(2, 63))));
    let mut h = window("s366-fits", true, &clip);
    press_paste(&mut h, Key::V, CTRL, &table_text(2, 63));
    assert_eq!(tables(&h)[0].grid.len(), 63);
    assert!(h.query_by_label(NOTE).is_none());
    assert!(h.state().link.as_ref().unwrap().notice().is_none());
}

#[test]
fn with_no_link_the_cut_still_pastes_and_nothing_panics() {
    // No title row notice exists without a link (a page opened with neither ?file nor ?new):
    // the table is still pasted, and nothing panics. The note stays on the status line Docs hides.
    let clip: Clip = Rc::new(RefCell::new(Some(table_html(2, 64))));
    let mut h = window("s366-nolink", false, &clip);
    press_paste(&mut h, Key::V, CTRL, &table_text(2, 64));
    assert_eq!(tables(&h)[0].grid.len(), 63);
    assert!(h.query_by_label(NOTE).is_none(), "no title row notice without a link");
}

#[test]
fn only_the_columns_note_is_taken_from_the_status_line() {
    let clip: Clip = Rc::new(RefCell::new(None));
    let mut h = window("s366-other", true, &clip);
    h.state_mut().app.status("Something else happened");
    steps(&mut h, 3);
    assert!(h.state().link.as_ref().unwrap().notice().is_none(), "other status lines stay where they are");
    assert!(h.state().app.status_msg.is_some());
}

#[test]
fn ctrl_v_keeps_the_table_ctrl_shift_v_pastes_text_and_shift_insert_keeps_the_table() {
    let html = table_html(2, 2);
    let text = table_text(2, 2);
    // Ctrl+V: the formatted copy.
    let clip: Clip = Rc::new(RefCell::new(Some(html.clone())));
    let mut h = window("s366-keys-a", true, &clip);
    press_paste(&mut h, Key::V, CTRL, &text);
    assert_eq!(tables(&h).len(), 1, "Ctrl+V: a table");
    // Ctrl+Shift+V: plain text only, even though the clipboard holds a formatted copy.
    let mut h = window("s366-keys-b", true, &clip);
    press_paste(&mut h, Key::V, CTRL_SHIFT, &text);
    assert!(tables(&h).is_empty(), "Ctrl+Shift+V: no table");
    assert!(body_text(&h).contains("r1c1"), "Ctrl+Shift+V: the text came: {:?}", body_text(&h));
    // Shift+Insert: still the formatted copy.
    let mut h = window("s366-keys-c", true, &clip);
    press_paste(&mut h, Key::Insert, SHIFT, &text);
    assert_eq!(tables(&h).len(), 1, "Shift+Insert: a table");
}

/// A viewer and a commenter cannot change the document: an html paste does nothing.
#[test]
fn a_viewer_and_a_commenter_paste_html_and_the_document_is_unchanged() {
    for (tag, setup) in [("view", ("view.viewing", json!({"value": true}))), ("comm", ("review.restrict", json!({"mode": "comments"})))] {
        let clip: Clip = Rc::new(RefCell::new(Some(table_html(2, 2))));
        let mut h = window(&format!("s366-{tag}"), true, &clip);
        h.state_mut().app.run("text.insert", json!({"text": "keep"})).unwrap();
        steps(&mut h, 3);
        h.state_mut().app.run(setup.0, setup.1).unwrap();
        steps(&mut h, 3);
        let before = body_text(&h);
        let blocks = h.state().app.session.doc.body.len();
        assert_eq!(before.trim(), "keep");
        press_paste(&mut h, Key::V, CTRL, &table_text(2, 2));
        assert!(tables(&h).is_empty(), "{tag}: no table");
        assert_eq!(body_text(&h), before, "{tag}: text unchanged");
        assert_eq!(h.state().app.session.doc.body.len(), blocks, "{tag}: same blocks");
    }
}
