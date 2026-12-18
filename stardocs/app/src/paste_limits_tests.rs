//! Card 366 slice 3 (the #1217 review's carried items): a menu Paste keeps only the latest
//! clipboard answer; the 8 MiB cap on the formatted copy counts the same unit (UTF-16 units, as
//! Ctrl+V's listener does) on both paths; a paste whose formatting was left out for its size says
//! so in the title row's notice. The browser's `clipboard.read()` cannot run here, so each test
//! hands the answer to `pasting::read_done` with the ticket `begin_read` gave, as the read does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::Event;
use egui_kittest::Harness;
use starbase_clipboard as clip;
use wordcraft_doc::{Block, StoryRef};

use crate::localfile::{Folders, Link, temp_dir};
use crate::pasting::{begin_read, read_done};

const NOTE: &str = "Pasted without its formatting: the copy was too big";
const TABLE: &str = "<table><tr><td>Name</td><td>Site</td></tr><tr><td>alpha</td><td>beta</td></tr></table>";
const PLAIN: &str = "Name\tSite\nalpha\tbeta";

struct Win {
    app: wordcraft_ui_egui::WordApp,
    shell: crate::shell::Shell,
    link: Link,
}

/// A Docs window over a local file (the title row's notice needs a link), wired like the page.
fn window(tag: &str) -> Harness<'static, Win> {
    let dir = temp_dir(tag);
    let folders = Folders { documents: dir.join("home/Documents/Starbase"), data: dir.join("home/data") };
    let link = Link::new(Box::new(crate::localfile::LocalFile::new_in(folders.documents.clone())), folders);
    let mut services = wordcraft_ui_egui::Services::default();
    crate::pasting::wire(&mut services);
    let mut app = crate::native::make_app(&link, services, None);
    app.ui.language = "en".into();
    app.autosave = false;
    let win = Win { app, shell: crate::shell::Shell::default(), link };
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_ui_state(
        |ui, w: &mut Win| {
            starbase_design::header::note_root(ui);
            egui_extras::install_image_loaders(ui.ctx());
            w.app.logic(ui.ctx());
            w.link.tick(&mut w.app, ui.ctx());
            w.shell.ui(&mut w.app, ui, Some(&w.link));
            w.app.ui(ui);
            crate::pasting::end_frame();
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

fn tables(h: &Harness<'static, Win>) -> usize {
    h.state().app.session.doc.body.iter().filter(|b| matches!(&***b, Block::Table(_))).count()
}

fn text(h: &Harness<'static, Win>) -> String {
    h.state().app.session.doc.plain_text(StoryRef::Body)
}

fn notice(h: &Harness<'static, Win>) -> Option<String> {
    h.state().link.notice()
}

fn ctrl_v(h: &mut Harness<'static, Win>, plain: &str) {
    h.input_mut().events.push(Event::Paste(plain.to_string()));
    steps(h, 3);
}

/// `n` UTF-16 units of padding of `unit` (a char of 1 unit) inside an HTML comment, which no reader pastes.
fn padded(pad: char, units: usize) -> String {
    format!("<!--{}-->{TABLE}", pad.to_string().repeat(units))
}

#[test]
fn a_late_answer_of_an_older_menu_paste_is_dropped() {
    let mut h = window("s366-late-a");
    let (first, second) = (begin_read(), begin_read());
    assert_ne!(first, second, "each Paste starts its own read");
    // The newest answer comes first and pastes; the older one then arrives late.
    read_done(second, Some(("second".into(), None)));
    steps(&mut h, 3);
    assert!(text(&h).contains("second"), "positive control: the latest answer pastes");
    read_done(first, Some(("first".into(), None)));
    steps(&mut h, 3);
    assert!(!text(&h).contains("first"), "the older answer came late and is dropped: {}", text(&h));
    assert_eq!(text(&h).matches("second").count(), 1, "pasted once");
}

#[test]
fn two_pastes_while_one_waits_paste_once() {
    let mut h = window("s366-late-b");
    let (first, second) = (begin_read(), begin_read());
    // The older answer comes first while the newer read still waits: it is not pasted.
    read_done(first, Some(("first".into(), None)));
    steps(&mut h, 3);
    assert!(!text(&h).contains("first"), "an answer to a replaced Paste is not pasted: {}", text(&h));
    read_done(second, Some(("second".into(), None)));
    steps(&mut h, 3);
    assert_eq!(text(&h).matches("second").count(), 1);
    assert!(!text(&h).contains("first"));
}

#[test]
fn a_read_answered_after_ctrl_v_was_pressed_is_dropped() {
    let mut h = window("s366-late-c");
    let waiting = begin_read();
    ctrl_v(&mut h, "typed");
    assert!(text(&h).contains("typed"), "positive control: Ctrl+V pasted");
    read_done(waiting, Some(("late".into(), None)));
    steps(&mut h, 3);
    assert!(!text(&h).contains("late"), "a newer paste came first: {}", text(&h));
}

#[test]
fn a_replaced_reads_refusal_shows_no_note_but_the_latest_does() {
    let mut h = window("s366-late-d");
    let (first, second) = (begin_read(), begin_read());
    read_done(first, None);
    steps(&mut h, 2);
    assert!(!clip::prompt_shown(), "the replaced read's refusal is ignored");
    read_done(second, None);
    steps(&mut h, 2);
    assert!(clip::prompt_shown(), "positive control: the latest read's refusal shows the Ctrl+V note");
    clip::close_prompt();
}

#[test]
fn the_cap_counts_utf16_units_on_the_menu_path_like_ctrl_v() {
    // 2.9 million euro signs are 8.7 MB as UTF-8 (over 8 MiB) but 2.9 million UTF-16 units: under the cap.
    let mut h = window("s366-cap-a");
    let html = padded('\u{20AC}', 2_900_000);
    assert!(html.len() > 8 * 1024 * 1024 && html.encode_utf16().count() < 8 * 1024 * 1024);
    read_done(begin_read(), Some((PLAIN.into(), Some(html))));
    steps(&mut h, 3);
    assert_eq!(tables(&h), 1, "within the cap by UTF-16 units: the table pastes");
    assert!(notice(&h).is_none(), "no note when the formatting was kept");
}

#[test]
fn over_the_cap_the_text_pastes_and_the_note_says_why_on_both_paths() {
    let over = padded('a', 8 * 1024 * 1024 + 1);
    // The menu.
    let mut m = window("s366-cap-b");
    read_done(begin_read(), Some((PLAIN.into(), Some(over))));
    steps(&mut m, 3);
    assert_eq!(tables(&m), 0, "over the cap: no formatting");
    assert!(text(&m).contains("alpha"), "the plain text pasted: {}", text(&m));
    assert_eq!(notice(&m).as_deref(), Some(NOTE));
    // Ctrl+V: the page's listener left the HTML out and noted its plain text.
    let mut k = window("s366-cap-c");
    clip::offer_paste_html_dropped(PLAIN);
    ctrl_v(&mut k, PLAIN);
    assert_eq!(tables(&k), 0);
    assert!(text(&k).contains("alpha"));
    assert_eq!(notice(&k).as_deref(), Some(NOTE));
}

#[test]
fn the_note_belongs_to_its_own_paste_only() {
    let mut h = window("s366-cap-d");
    // A dropped copy that no paste of this text follows: another paste shows no note.
    clip::offer_paste_html_dropped("some other copy");
    ctrl_v(&mut h, "plain words");
    assert!(text(&h).contains("plain words"));
    assert!(notice(&h).is_none(), "no note for text the dropped copy was not about");
    // And the menu's small copy keeps its formatting without a note.
    read_done(begin_read(), Some((PLAIN.into(), Some(TABLE.into()))));
    steps(&mut h, 3);
    assert_eq!(tables(&h), 1);
    assert!(notice(&h).is_none());
}
