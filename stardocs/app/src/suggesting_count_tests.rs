//! Card 497: the Comments panel tells the truth about what is still open. Changes that are not words
//! in the text (formatting, a header, a move) are counted in its last line, which leads to them, and
//! Accept all and Reject all are there as long as they have something to do. A folder move keeps the
//! mode of the person and of the file, and the mode box has a colour while Suggesting. The count
//! itself, over all kinds and places, is tested in the engine (`open_changes_tests`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;
use wordcraft_doc::StoryRef;

use crate::shell::{Mode, MoveHold, history_mode, set_mode};
use crate::shell_tests::{Win, body_text, run, steps, type_text, window};

const EMPTY: &str = "No comments or suggestions yet";
const ONE: &str = "1 other change";

fn select(h: &mut Harness<'static, Win>, from: usize, to: usize) {
    run(h, "select.range", json!({"anchor": {"block": 0, "off": from}, "focus": {"block": 0, "off": to}}));
}

/// "Keep these words", tracked from here on.
fn tracked() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep these words");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    h
}

fn bold_change() -> Harness<'static, Win> {
    let mut h = tracked();
    select(&mut h, 5, 10);
    run(&mut h, "format.bold", json!({}));
    h
}

fn header_change() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep these words");
    run(&mut h, "insert.header", json!({"text": "Draft"}));
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "text.insert", json!({"text": " two"}));
    run(&mut h, "insert.closeHeader", json!({}));
    select(&mut h, 0, 0);
    h
}

/// The second paragraph moved to the front.
fn moved() -> Harness<'static, Win> {
    let mut h = window(1400.0);
    let s = &mut h.state_mut().app.session;
    s.run("document.setText", &json!({"text": "First one.\nSecond one.\nThird one."})).unwrap();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    s.run("select.range", &json!({"anchor": {"block": 1, "off": 0}, "focus": {"block": 2, "off": 0}})).unwrap();
    s.run("edit.cut", &json!({})).unwrap();
    s.run("caret.set", &json!({"pos": {"block": 0, "off": 0}})).unwrap();
    s.run("edit.paste", &json!({})).unwrap();
    steps(&mut h, 3);
    h
}

fn open_panel(h: &mut Harness<'static, Win>) {
    run(h, "view.commentsPane", json!({"value": true}));
    steps(h, 4);
}

fn shows(h: &Harness<'static, Win>, label: &str) -> bool {
    h.query_all(By::new().label(label)).next().is_some()
}

#[test]
fn a_change_without_a_card_is_counted_and_can_be_settled() {
    let cases: [(&str, fn() -> Harness<'static, Win>); 3] = [("bold", bold_change), ("a header", header_change), ("a move", moved)];
    for (what, make) in cases {
        for all in ["Accept all", "Reject all"] {
            let mut h = make();
            open_panel(&mut h);
            assert!(shows(&h, ONE), "{what}: the last line counts it");
            assert!(shows(&h, "Accept all") && shows(&h, "Reject all"), "{what}: both buttons");
            assert!(!shows(&h, EMPTY), "{what}: the panel is not empty");
            h.get_by_label(all).click();
            steps(&mut h, 4);
            assert!(shows(&h, EMPTY), "{what}: {all} leaves nothing open");
            assert!(!shows(&h, ONE) && !shows(&h, "Accept all") && !shows(&h, "Reject all"), "{what}: {all}");
            run(&mut h, "edit.undo", json!({}));
            steps(&mut h, 3);
            assert!(shows(&h, ONE) && shows(&h, "Accept all"), "{what}: one Undo brings it back after {all}");
        }
    }
}

#[test]
fn the_line_comes_after_the_cards_and_counts_only_what_has_none() {
    let mut h = header_change();
    select(&mut h, 5, 10);
    run(&mut h, "format.bold", json!({}));
    select(&mut h, 0, 0);
    type_text(&mut h, "So ");
    open_panel(&mut h);
    let rows = h.state().app.canvas.pane_suggestion_rows.clone();
    assert_eq!(rows.len(), 1, "the typed words have a card");
    let line = h.get_by_label("2 other changes").rect();
    assert!(line.top() >= rows[0].rect.bottom(), "the line is last: {line:?} after {:?}", rows[0].rect);
    h.get_by_label("Resolved").click();
    steps(&mut h, 3);
    assert!(!shows(&h, "2 other changes"), "open changes are not listed under Resolved");
}

#[test]
fn go_to_leads_into_the_header() {
    let mut h = header_change();
    open_panel(&mut h);
    assert_eq!(h.state().app.session.sel.focus.story, StoryRef::Body, "control: the caret is in the text");
    let before = body_text(&mut h);
    h.get_by_label("Go to").click();
    steps(&mut h, 4);
    let at = h.state().app.session.sel.focus.story;
    assert!(at != StoryRef::Body && h.state().app.session.doc.plain_text(at).contains("Draft"), "the caret is in {at:?}");
    assert_eq!(body_text(&mut h), before, "going there changes nothing");
    assert!(shows(&h, ONE));
}

/// Somebody's bold and somebody else's deletion on the same word: Accept and Reject after "Go to"
/// settle the bold and leave the card.
#[test]
fn after_go_to_only_the_change_shown_is_settled() {
    for (command, bold) in [("review.accept", true), ("review.reject", false)] {
        let mut h = bold_change();
        h.state_mut().app.session.author = "Somebody Else".into();
        select(&mut h, 5, 10);
        run(&mut h, "text.delete", json!({}));
        select(&mut h, 0, 0);
        open_panel(&mut h);
        assert!(shows(&h, ONE), "control: the bold");
        assert_eq!(h.state().app.canvas.pane_suggestion_rows.len(), 1, "control: the deletion has a card");
        h.get_by_label("Go to").click();
        steps(&mut h, 4);
        // What "Accept suggestion" and "Reject suggestion" in the menu run.
        run(&mut h, command, json!({"group": true}));
        steps(&mut h, 4);
        assert!(!shows(&h, ONE), "{command}: the bold is settled");
        assert_eq!(h.state().app.canvas.pane_suggestion_rows.len(), 1, "{command}: the deletion is still open");
        let doc = &h.state().app.session.doc;
        let p = doc.para(StoryRef::Body, &wordcraft_doc::Path(vec![0])).unwrap();
        let word: Vec<_> = p.run_ranges().filter(|(r, _)| r.start < 10 && r.end > 5).collect();
        assert!(!word.is_empty() && word.iter().all(|(_, c)| c.del.is_some() && c.bold.unwrap_or(false) == bold), "{command}: {word:?}");
    }
}

#[test]
fn who_may_not_settle_sees_the_line_without_the_buttons() {
    for role in ["view.viewing", "view.commenting"] {
        let mut h = bold_change();
        run(&mut h, role, json!({"value": true}));
        open_panel(&mut h);
        assert!(shows(&h, ONE) && shows(&h, "Go to"), "{role}");
        assert!(!shows(&h, "Accept all") && !shows(&h, "Reject all"), "{role}");
    }
}

/// A file Word itself wrote (from Apache POI's test files, see NOTICE), without names or dates: a
/// deleted letter, and a move with a deletion at its new place and, at its old one, an added letter
/// whose colour changed. Settled one by one it comes to the same as all at once.
#[test]
fn a_file_from_word_is_counted_and_settled_one_by_one() {
    use wordcraft_engine::cmd::review::{go_to_next_other, open_changes};
    use wordcraft_engine::{Selection, Session, io};
    let read = || Session::new(io::open_bytes("word-tracked.docx", include_bytes!("testdata/word-tracked.docx")).unwrap());
    let open = open_changes(&read());
    assert_eq!((open.cards.len(), open.others.len()), (1, 2), "the deleted letter; the move and the colour: {open:?}");
    for (one, all, text) in [("review.accept", "review.acceptAll", ""), ("review.reject", "review.rejectAll", "s")] {
        let mut whole = read();
        whole.run(all, &json!({})).unwrap();
        let mut s = read();
        for _ in 0..10 {
            let open = open_changes(&s);
            if !go_to_next_other(&mut s, &open) {
                let Some(card) = open.cards.first() else { break };
                s.sel = Selection::caret(card.start.clone());
            }
            s.run(one, &json!({"group": true})).unwrap();
        }
        assert!(open_changes(&s).is_empty(), "{one}: nothing is left");
        assert_eq!(s.doc.plain_text(StoryRef::Body), whole.doc.plain_text(StoryRef::Body), "{one}");
        assert_eq!(whole.doc.plain_text(StoryRef::Body).trim(), text, "{all}");
    }
}

/// Finding the changes reads the whole document: once per revision, not on every frame.
#[test]
fn the_count_is_kept_until_the_document_changes() {
    let mut h = bold_change();
    open_panel(&mut h);
    let first = h.state().app.open_changes();
    steps(&mut h, 5);
    assert!(Arc::ptr_eq(&first, &h.state().app.open_changes()), "the same answer frame after frame");
    select(&mut h, 0, 0);
    run(&mut h, "text.insert", json!({"text": "Do "}));
    let second = h.state().app.open_changes();
    assert_eq!((first.total(), second.total()), (1, 2), "an edit is seen");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(h.state().app.open_changes().total(), 1, "and its undo");
    h.state_mut().app.session.set_document(wordcraft_engine::blank_document(&Default::default()));
    assert!(h.state().app.open_changes().is_empty(), "another document has its own");
}

/// The frames of a folder move over the mode on screen, as `server.rs` runs them.
struct Moving {
    hold: MoveHold,
    now: Mode,
    tracking: bool,
}

impl Moving {
    fn new(now: Mode, tracking: bool) -> Self {
        Self { hold: MoveHold::default(), now, tracking }
    }

    fn frame(&mut self, moving: bool, was_held: bool) -> Mode {
        if let Some(mode) = self.hold.frame(moving, was_held, self.now, self.tracking) {
            self.now = mode;
            // As `set_mode`: Viewing leaves the file's own switch alone, the other two set it.
            if mode != Mode::Viewing {
                self.tracking = mode == Mode::Suggesting;
            }
        }
        self.now
    }
}

#[test]
fn a_folder_move_gives_back_the_mode_and_leaves_the_files_switch_alone() {
    for (own, tracking) in [(Mode::Editing, false), (Mode::Suggesting, true), (Mode::Viewing, false), (Mode::Viewing, true)] {
        let mut m = Moving::new(own, tracking);
        assert_eq!(m.frame(false, false), own, "no move: nothing happens");
        for _ in 0..3 {
            assert_eq!(m.frame(true, false), Mode::Viewing, "read-only during the move");
        }
        assert_eq!(m.frame(false, false), own, "{own:?} again, tracking {tracking}");
        assert_eq!(m.tracking, tracking, "{own:?}: the file's switch");
        assert_eq!(m.frame(false, false), own);
    }
}

#[test]
fn a_page_held_around_a_move_opens_in_the_files_own_mode() {
    for (tracking, own) in [(false, Mode::Editing), (true, Mode::Suggesting)] {
        // Held only: as before.
        let mut m = Moving::new(Mode::Viewing, tracking);
        assert_eq!(m.frame(false, true), own);
        // The file arrives during a move: its Viewing was the held page's, not the person's.
        let mut m = Moving::new(Mode::Viewing, tracking);
        assert_eq!(m.frame(true, true), Mode::Viewing);
        assert_eq!(m.frame(true, false), Mode::Viewing);
        assert_eq!((m.frame(false, false), m.tracking), (own, tracking), "file read during the move");
        // An older version looked at during the move, and closed again.
        let mut m = Moving::new(own, tracking);
        m.frame(true, false);
        m.frame(true, true);
        assert_eq!((m.frame(false, false), m.tracking), (own, tracking), "version shown during the move");
    }
}

/// The history keeps the person's own mode, not the Viewing of a move.
#[test]
fn the_history_and_a_move_together_give_back_the_mode() {
    // When (frame number) the history is open, and when the folder moves.
    let orders = [("inside", 2..4, 1..6), ("around", 1..6, 2..4), ("history first", 1..4, 2..6), ("move first", 2..6, 1..4)];
    for own in [Mode::Editing, Mode::Suggesting] {
        for (what, history, moves) in orders.clone() {
            let (mut m, mut kept) = (Moving::new(own, own == Mode::Suggesting), None);
            for i in 0..9 {
                let moving = moves.contains(&i);
                m.frame(moving, false);
                let (k, mode) = history_mode(history.contains(&i), kept, m.now, moving);
                kept = k;
                if let Some(mode) = mode {
                    m.now = mode;
                }
                assert!(!history.contains(&i) || m.now == Mode::Viewing, "{what}: the history is read-only");
            }
            assert_eq!((m.now, m.tracking), (own, own == Mode::Suggesting), "history {what}, {own:?}");
        }
    }
}

/// The fill drawn behind the mode box.
fn mode_fill(h: &Harness<'static, Win>) -> Option<egui::Color32> {
    let at = crate::shell::targets(&h.ctx)["mode:dropdown"].clone();
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    let box_of = |s: &egui::Shape| match s {
        egui::Shape::Rect(r) if r.rect.contains(at) && (r.rect.height() - 28.0).abs() < 1.0 && r.fill.a() > 0 => Some(r.fill),
        _ => None,
    };
    h.output().shapes.iter().filter_map(|c| box_of(&c.shape)).next_back()
}

#[test]
fn the_mode_box_has_a_colour_only_while_suggesting() {
    for dark in [false, true] {
        let mut h = window(1400.0);
        crate::theme::set_browser_dark(&mut h.state_mut().app, dark);
        let look = starbase_design::ui::Look::pick(dark);
        for (mode, fill) in [(Mode::Editing, look.card), (Mode::Suggesting, look.selected), (Mode::Viewing, look.card)] {
            set_mode(&mut h.state_mut().app, mode);
            steps(&mut h, 3);
            assert_eq!(mode_fill(&h), Some(fill), "{mode:?}, dark {dark}");
        }
        // A commenter's box is not a mode of theirs, whatever the file's switch says.
        set_mode(&mut h.state_mut().app, Mode::Suggesting);
        run(&mut h, "view.commenting", json!({"value": true}));
        steps(&mut h, 3);
        assert_ne!(mode_fill(&h), Some(look.selected), "a commenter, dark {dark}");
    }
    crate::theme::set_browser_dark(&mut window(1400.0).state_mut().app, false);
}
