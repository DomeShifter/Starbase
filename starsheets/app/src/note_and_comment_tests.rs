//! Card 580: a note or comment never takes the place of what somebody else wrote, and one that is
//! refused keeps its text. The boxes, clicks and keys of `own_sheet_tests.rs`.
use super::*;
use starbase_design::ui::message_bar;

fn note_on_d3(text: &str) -> H {
    let mut h = app();
    run(&mut h, "review.newNote", json!({"cell": "D3", "text": text, "author": "Ann"}));
    h
}
fn said(h: &H) -> String {
    message_bar::current(&h.ctx).map(|m| m.text).unwrap_or_default()
}
/// The note's box, with the text it opened with taken out.
fn emptied(h: &mut H) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    h.key_press(Key::Backspace);
    h.run_steps(2);
}
fn theirs(h: &mut H, text: &str) {
    other(h, "review.newNote", json!({"sheet": "One", "cell": "D3", "text": text}));
}

#[test]
fn note_and_comment_a_comment_keeps_the_note() {
    let mut h = note_on_d3("Ann's note");
    let before = comment(&h, "One", "D3").cloned();
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "is that so?");
    button(&mut h, "Comment");
    let c = comment(&h, "One", "D3").unwrap();
    assert_eq!((c.threaded, c.author.as_str(), c.text.as_str()), (true, "Ann", "Ann's note"));
    assert_eq!(replies(&h, "D3"), ["is that so?"]);
    assert!(said(&h).contains("note"), "it says what became of the note: {:?}", said(&h));
    for words in ["Ann's note", "is that so?"] {
        assert!(h.query_all_by_label_contains(words).next().is_some(), "the card shows {words:?}");
    }
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(comment(&h, "One", "D3").cloned(), before, "Undo brings the note back");
    two_is_untouched(&h);
}

/// The note being written on the cell when the comment is asked for is not lost either.
#[test]
fn note_and_comment_the_own_open_note_is_kept() {
    let mut h = note("my note");
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "my comment");
    button(&mut h, "Comment");
    assert_eq!((text(&h, "One", "D3").as_deref(), replies(&h, "D3")), (Some("my note"), vec!["my comment".to_string()]));
}

#[test]
fn note_and_comment_a_note_changed_meanwhile() {
    let mut h = note_on_d3("one");
    ask(&mut h, REQUEST);
    typing(&mut h, " mine");
    theirs(&mut h, "Ben's");
    cell(&mut h, "A9");
    let both = text(&h, "One", "D3").unwrap();
    assert!(both.starts_with("Ben's\n\n") && both.contains("mine") && both.contains("one"), "{both:?}");
    assert!(said(&h).contains("Both texts"), "{:?}", said(&h));
}

/// Both write the first note of a cell at the same time.
#[test]
fn note_and_comment_two_first_notes() {
    let mut h = note("mine");
    theirs(&mut h, "Ben's");
    cell(&mut h, "A9");
    assert_eq!(text(&h, "One", "D3").as_deref(), Some("Ben's\n\nmine"));
}

/// Looked at and closed again: theirs stays, also when it is gone.
#[test]
fn note_and_comment_a_note_only_looked_at() {
    for gone in [false, true] {
        let mut h = note_on_d3("one");
        ask(&mut h, REQUEST);
        if gone {
            other(&mut h, "review.deleteComment", json!({"cell": "D3"}));
        } else {
            theirs(&mut h, "Ben's");
        }
        cell(&mut h, "A9");
        assert_eq!(text(&h, "One", "D3").as_deref(), (!gone).then_some("Ben's"));
    }
}

#[test]
fn note_and_comment_an_emptied_note() {
    for changed in [false, true] {
        let mut h = note_on_d3("one");
        ask(&mut h, REQUEST);
        emptied(&mut h);
        if changed {
            theirs(&mut h, "Ben's");
        }
        cell(&mut h, "A9");
        assert_eq!(text(&h, "One", "D3").as_deref(), changed.then_some("Ben's"));
        assert_eq!(said(&h).contains("kept"), changed, "{:?}", said(&h));
    }
}

/// Nobody was there meanwhile: the note is what was typed, and nothing is said.
#[test]
fn note_and_comment_an_ordinary_edit() {
    let mut h = note_on_d3("one");
    ask(&mut h, REQUEST);
    emptied(&mut h);
    typing(&mut h, "two");
    cell(&mut h, "A9");
    assert_eq!((text(&h, "One", "D3").as_deref(), said(&h).as_str()), (Some("two"), ""));
}

/// The commands carry what the server needs to decide the same when the other change is there first.
#[test]
fn note_and_comment_the_commands_say_what_was_there() {
    let mut h = app();
    h.state_mut().app.session.sync_log = Some(Vec::new());
    let sent = |h: &mut H, id: &str| {
        let log = h.state_mut().app.session.sync_log.replace(Vec::new()).unwrap();
        log.into_iter().find(|s| s.id == id).unwrap_or_else(|| panic!("no {id}")).params
    };
    ask(&mut h, REQUEST);
    typing(&mut h, "one");
    cell(&mut h, "A9");
    assert_eq!(sent(&mut h, "review.newNote")["was"], "");
    cell(&mut h, "D3");
    ask(&mut h, REQUEST);
    emptied(&mut h);
    cell(&mut h, "A9");
    assert_eq!(sent(&mut h, "review.deleteComment")["was"], "one");
    cell(&mut h, "D3");
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "first");
    button(&mut h, "Comment");
    assert_eq!(sent(&mut h, "review.newComment")["new"], true);
    press(&mut h, "comment:more");
    button(&mut h, "Edit");
    typing(&mut h, " more");
    button(&mut h, "Save");
    let p = sent(&mut h, "review.newComment");
    assert_eq!((p["was"].as_str(), p.get("new")), (Some("first"), None));
}

/// The server writes the date otherwise after it read the file again: still the same thread.
#[test]
fn note_and_comment_the_same_moment_written_otherwise() {
    for (date, same) in
        [("2026-12-20T09:12:00.00", true), ("2026-12-20T10:12:00+01:00", true), ("2026-12-20T09:12:00.37", false), ("2026-12-20T09:12:01Z", false)]
    {
        let mut h = reply();
        let c = |h: &mut H| {
            let d = h.state_mut().app.session.active_mut().unwrap();
            let i = d.wb.active_sheet();
            let sh = std::sync::Arc::make_mut(&mut d.wb).sheet_mut(i).unwrap();
            sh.comments.get_mut(&CellRef::parse("D3").unwrap()).unwrap().dates = vec![date.to_string()];
        };
        c(&mut h);
        h.run_steps(4);
        assert_eq!(h.query_by_label("Not entered").is_none(), same, "{date}");
        if same {
            button(&mut h, "Reply");
            assert_eq!(replies(&h, "D3"), ["a long thought"], "{date}");
        }
    }
}

/// The menu is wider than what is left of the card: its right end works like its left end, also
/// when the card only shows because the pointer is on the cell.
#[test]
fn note_and_comment_the_right_end_of_the_menu() {
    for hovering in [false, true] {
        let mut h = app();
        run(&mut h, "review.newComment", json!({"cell": "D3", "text": "old", "author": crate::localstore::os_user_name()}));
        if hovering {
            cell(&mut h, "A9");
            let p = cell_rect(&h.state().app, CellRef::parse("D3").unwrap()).unwrap().center();
            h.input_mut().events.push(Event::PointerMoved(p));
            h.run_steps(4);
        }
        let more = target(&h, "comment:more");
        press(&mut h, "comment:more");
        let row = h.query_all_by_label("Edit").last().expect("the menu").rect();
        let end = row.right_center() - vec2(6.0, 0.0);
        assert!(end.x > more.x + 40.0, "control: the menu goes past the button ({} > {})", end.x, more.x);
        click(&mut h, end);
        assert!(h.query_by_label("Save").is_some(), "Edit opened, hovering={hovering}");
    }
}

/// Escape closes the menu and leaves the card.
#[test]
fn note_and_comment_escape_closes_the_menu_only() {
    let mut h = app();
    run(&mut h, "review.newComment", json!({"cell": "D3", "text": "a remark", "author": crate::localstore::os_user_name()}));
    press(&mut h, "comment:more");
    assert!(egui::Popup::is_any_open(&h.ctx), "control");
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert!(h.query_all_by_label_contains("a remark").next().is_some(), "the card is still there");
    // Off the card (the pointer on it keeps it open), so that Escape is the card's.
    h.input_mut().events.push(Event::PointerMoved(egui::pos2(5.0, 5.0)));
    h.run_steps(4);
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(h.query_all_by_label_contains("a remark").next().is_none(), "the second Escape closes the card");
}
