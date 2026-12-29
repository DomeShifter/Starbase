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
        assert_eq!(said(&h).contains("Someone changed this note just now"), changed, "{:?}", said(&h));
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

/// The server writes the date otherwise after it read the file again: still the same thread. One
/// that only looks the same is not.
#[test]
fn note_and_comment_the_same_thread_is_told_by_its_id() {
    for other_thread in [false, true] {
        let mut h = reply();
        let d = h.state_mut().app.session.active_mut().unwrap();
        let i = d.wb.active_sheet();
        let c = std::sync::Arc::make_mut(&mut d.wb).sheet_mut(i).unwrap().comments.get_mut(&CellRef::parse("D3").unwrap()).unwrap();
        c.dates = vec!["2026-12-20T09:12:00.00".into()];
        if other_thread {
            c.id = "{00000000-0000-4000-9000-000000000001}".into();
        }
        h.run_steps(4);
        assert_eq!(h.query_by_label("Not entered").is_some(), other_thread);
        if !other_thread {
            button(&mut h, "Reply");
            assert_eq!(replies(&h, "D3"), ["a long thought"]);
        }
    }
}

/// Somebody else's change arrives as live.rs hands it over.
fn arrives(h: &mut H, id: &str, p: serde_json::Value) {
    let a = h.state_mut();
    let shown = a.app.session.active().unwrap().wb.clone();
    a.app.session.active_mut().unwrap().edits = Some(Vec::new());
    a.app.session.execute(id, p.clone()).unwrap_or_else(|e| panic!("{id}: {e}"));
    let edits = a.app.session.active_mut().unwrap().edits.take().unwrap();
    let sel = a.app.session.active().unwrap().selection.clone();
    let locale = starsheets_sync::InputLocale::current();
    let change = starsheets_sync::Change::Cmd { sheet: 0, sel, id: id.into(), params: p, locale, fp: String::new() };
    a.notes.arrived(&mut a.app, Some(&shown), Some(&change), &starsheets_sync::queue::Heard { edits, ..Default::default() });
    h.run_steps(4);
}

/// Two notes nobody signed became threads on D3 and D4; a reply is being typed to the first.
fn reply_to_one_of_two_alike() -> H {
    let mut h = app();
    for cell in ["D3", "D4"] {
        run(&mut h, "review.newNote", json!({"cell": cell, "text": "check this"}));
        run(&mut h, "review.newComment", json!({"cell": cell, "text": "why?", "author": "Ben"}));
    }
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "a long thought");
    h
}

/// Its row is deleted: the reply is not the next thread's, and what was typed is shown.
#[test]
fn note_and_comment_a_reply_is_never_for_the_next_thread() {
    let mut h = reply_to_one_of_two_alike();
    arrives(&mut h, "home.deleteRows", json!({"rows": "3:3"}));
    assert_eq!(replies(&h, "D3"), ["why?"], "control: the other thread is on D3 now");
    says(&h, &["your reply on D3", "a long thought"]);
    assert_eq!(replies(&h, "D3"), ["why?"]);
}

/// Its thread moved: the box goes along, with the caret in it, and the reply lands there.
#[test]
fn note_and_comment_a_reply_goes_where_its_thread_went() {
    type Do = (&'static str, serde_json::Value, &'static str);
    let moves: [Do; 3] = [
        ("home.insertRows", json!({"rows": "1:2"}), "D5"),
        ("home.deleteRows", json!({"rows": "1:1"}), "D2"),
        ("edit.paste", json!({"at": "F8"}), "F8"),
    ];
    for (id, p, to) in moves {
        let mut h = reply_to_one_of_two_alike();
        h.state_mut().app.session.execute("edit.cut", json!({"range": "D3"})).unwrap();
        arrives(&mut h, id, p);
        assert!(h.query_by_label("Not entered").is_none(), "{id}");
        typing(&mut h, " more");
        button(&mut h, "Reply");
        assert_eq!(replies(&h, to), ["why?", "a long thought more"], "{id}");
    }
}

/// The same after a lost connection, when the server says that no cell moved: a reply goes with its thread,
/// also when that was cut away meanwhile, never to the cell it was cut from.
#[test]
fn note_and_comment_a_reply_after_a_lost_connection_is_for_its_thread() {
    use starsheets_sync::{Since, queue::Heard};
    for cut in [false, true] {
        let mut h = reply_to_one_of_two_alike();
        let a = h.state_mut();
        let was = a.app.session.active().unwrap().wb.clone();
        if cut {
            a.app.session.execute("edit.cut", json!({"range": "D3"})).unwrap();
            a.app.session.execute("edit.paste", json!({"at": "F8"})).unwrap();
        } else {
            a.app.session.execute("cell.set", json!({"cell": "D2", "input": "ben"})).unwrap();
        }
        let now = a.app.session.active().unwrap().wb.clone();
        let heard = Heard { changed: true, server: Some((was.clone(), now)), ..Default::default() }.since(Some(Since::NothingMoved));
        assert!(heard.stays, "control");
        a.notes.arrived(&mut a.app, Some(&was), None, &heard);
        h.run_steps(4);
        let at = if cut { "F8" } else { "D3" };
        typing(&mut h, " more");
        button(&mut h, "Reply");
        assert_eq!((replies(&h, at), replies(&h, "D4")), (vec!["why?".to_string(), "a long thought more".into()], vec!["why?".to_string()]));
    }
}

/// A note or a new comment being typed goes with its cell; when that is gone, the words are shown.
#[test]
fn note_and_comment_an_open_box_goes_with_its_cell() {
    for (what, to_note) in [("note", true), ("comment", false)] {
        let open = || {
            let mut h = app();
            run(&mut h, "review.newNote", json!({"cell": "D2", "text": "the neighbour's"}));
            ask(&mut h, if to_note { REQUEST } else { COMMENT_REQUEST });
            typing(&mut h, "mine");
            h
        };
        let mut h = open();
        arrives(&mut h, "home.insertRows", json!({"rows": "1:1"}));
        assert_eq!(text(&h, "One", "D3").as_deref(), Some("the neighbour's"), "control");
        typing(&mut h, " too");
        if to_note {
            cell(&mut h, "A9")
        } else {
            button(&mut h, "Comment")
        }
        assert_eq!(text(&h, "One", "D4").as_deref(), Some("mine too"), "{what}");
        assert_eq!(text(&h, "One", "D3").as_deref(), Some("the neighbour's"), "{what}");
        for (id, p) in
            [("home.deleteRows", json!({"rows": "3:3"})), ("data.sort", json!({"range": "A1:F9", "keys": [{"column": "A", "order": "desc"}]}))]
        {
            let mut h = open();
            for (c, v) in [("A3", "1"), ("A4", "2"), ("A8", "3")] {
                run(&mut h, "cell.set", json!({"cell": c, "input": v}));
            }
            arrives(&mut h, id, p);
            says(&h, &["changed the rows or columns", &format!("your {what} on D3"), "mine"]);
            assert_eq!(sheet(&h, "One").comments.len(), 1, "{what} {id}: only the neighbour's");
        }
    }
}

/// Back after a break the whole file comes, without what was done meanwhile. On a sheet with only
/// notes these tell that the rows moved; a note that came, went or changed tells nothing.
#[test]
fn note_and_comment_an_open_box_after_a_break() {
    for (id, p, moved) in [
        ("home.insertRows", json!({"rows": "1:1"}), true),
        ("home.deleteColumns", json!({"cols": "B:B"}), true),
        ("review.newNote", json!({"cell": "D7", "text": "another"}), false),
        ("review.newNote", json!({"cell": "F9", "text": "changed"}), false),
        ("review.deleteComment", json!({"cell": "F9"}), false),
    ] {
        for request in [REQUEST, COMMENT_REQUEST] {
            let mut h = app();
            run(&mut h, "review.newNote", json!({"cell": "F9", "text": "the neighbour's"}));
            ask(&mut h, request);
            typing(&mut h, "mine");
            let shown = h.state().app.session.active().unwrap().wb.clone();
            run(&mut h, id, p.clone());
            let a = h.state_mut();
            a.notes.arrived(&mut a.app, Some(&shown), None, &Default::default());
            h.run_steps(4);
            if moved {
                says(&h, &["changed the rows or columns", "mine"]);
                assert_eq!(text(&h, "One", "D3"), None, "{id}");
            } else {
                assert!(h.query_by_label("Not entered").is_none(), "{id}");
            }
        }
    }
}

/// Somebody else's Undo (or Redo) comes as the finished sheet and doesn't say that rows moved: the
/// notes tell, as after a break. An undone note moves nothing.
#[test]
fn note_and_comment_an_open_box_while_somebody_undoes() {
    for (id, p, moved) in [
        ("home.insertRows", json!({"rows": "1:1"}), true),
        ("home.insertColumns", json!({"cols": "B:B"}), true),
        ("home.deleteRows", json!({"rows": "1:1"}), true),
        ("review.newNote", json!({"cell": "F9", "text": "changed"}), false),
        ("review.newNote", json!({"cell": "D7", "text": "another"}), false),
    ] {
        for request in [REQUEST, COMMENT_REQUEST] {
            let mut h = app();
            run(&mut h, "review.newNote", json!({"cell": "F9", "text": "the neighbour's"}));
            let before = h.state().app.session.active().unwrap().wb.clone();
            run(&mut h, id, p.clone());
            let shown = h.state().app.session.active().unwrap().wb.clone();
            ask(&mut h, request);
            typing(&mut h, "mine");
            let undo = starsheets_sync::state_change("", &shown, &before);
            let a = h.state_mut();
            starsheets_sync::apply(&mut a.app.session, &undo).unwrap();
            a.notes.arrived(&mut a.app, Some(&shown), Some(&undo), &Default::default());
            h.run_steps(4);
            if moved {
                says(&h, &["changed the rows or columns", "mine"]);
                assert_eq!(text(&h, "One", "D3"), None, "{id}");
            } else {
                assert!(h.query_by_label("Not entered").is_none(), "{id}");
            }
        }
    }
}

/// Columns put in or taken out, and its sheet renamed or removed, while a box is open.
#[test]
fn note_and_comment_an_open_box_and_columns_or_its_sheet() {
    // Where the words are afterwards; None: in the message.
    let cases = [
        ("home.insertColumns", json!({"cols": "A:B"}), Some(("One", "F3"))),
        ("home.deleteColumns", json!({"cols": "A:A"}), Some(("One", "C3"))),
        ("home.deleteColumns", json!({"cols": "D:D"}), None),
        ("sheet.rename", json!({"sheet": "One", "name": "Uno"}), Some(("Uno", "D3"))),
        ("home.deleteSheet", json!({"sheet": "One"}), None),
    ];
    for (id, p, to) in cases {
        for request in [REQUEST, COMMENT_REQUEST] {
            let mut h = app();
            run(&mut h, "review.newNote", json!({"cell": "E3", "text": "the neighbour's"}));
            ask(&mut h, request);
            typing(&mut h, "mine");
            arrives(&mut h, id, p.clone());
            let Some((on, at)) = to else {
                says(&h, &["mine"]);
                continue;
            };
            if request == REQUEST {
                cell(&mut h, "A9")
            } else {
                button(&mut h, "Comment")
            }
            assert_eq!(text(&h, on, at).as_deref(), Some("mine"), "{id}");
            assert_eq!(sheet(&h, on).comments.len(), 2, "{id}: the neighbour's is there too");
        }
    }
}

/// Typing in a cell elsewhere moves nothing.
#[test]
fn note_and_comment_an_open_box_stays_when_nothing_moved() {
    for id in [REQUEST, COMMENT_REQUEST] {
        let mut h = app();
        ask(&mut h, id);
        typing(&mut h, "mine");
        arrives(&mut h, "cell.set", json!({"cell": "D9", "input": "5"}));
        assert!(h.query_by_label("Not entered").is_none());
        if id == REQUEST {
            cell(&mut h, "A9")
        } else {
            button(&mut h, "Comment")
        }
        assert_eq!(text(&h, "One", "D3").as_deref(), Some("mine"));
    }
}

/// The sheet is copied or renamed while a reply is typed: it stays with its own thread.
#[test]
fn note_and_comment_a_reply_while_its_sheet_is_copied_or_renamed() {
    for (id, p, name) in
        [("sheet.move", json!({"sheet": "One", "copy": true, "to": 2}), "One"), ("sheet.rename", json!({"sheet": "One", "name": "Uno"}), "Uno")]
    {
        let mut h = reply();
        arrives(&mut h, id, p);
        tab(&mut h, name);
        button(&mut h, "Reply");
        assert_eq!(comment(&h, name, "D3").unwrap().replies.len(), 1, "{id}");
        let all: usize = h.state().app.session.active().unwrap().wb.sheets.iter().flat_map(|s| s.comments.values()).map(|c| c.replies.len()).sum();
        assert_eq!(all, 1, "{id}: nowhere else");
    }
}

/// Somebody replies under the open menu: Delete then is about what the person saw.
#[test]
fn note_and_comment_delete_never_takes_an_unseen_reply() {
    for replied in [false, true] {
        let mut h = app();
        run(&mut h, "review.newComment", json!({"cell": "D3", "text": "old", "author": crate::localstore::os_user_name()}));
        press(&mut h, "comment:more");
        if replied {
            // As this person's own, so that the menu still has Delete: the rule about others' replies is another one.
            arrives(&mut h, "review.replyComment", json!({"cell": "D3", "text": "wait", "author": crate::localstore::os_user_name()}));
        }
        button(&mut h, "Delete");
        h.run_steps(4);
        assert_eq!(comment(&h, "One", "D3").is_some(), replied);
        assert_eq!(said(&h).contains("Someone changed this comment just now"), replied, "{:?}", said(&h));
    }
}

fn right_click(h: &mut H, at: &str) {
    let pos = cell_rect(&h.state().app, CellRef::parse(at).unwrap()).unwrap().center();
    h.input_mut().events.push(Event::PointerMoved(pos));
    h.run_steps(2);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::default() });
        h.run_steps(2);
    }
}

/// Right-click, and while the menu is open somebody changes that note or comments on it: Delete note
/// leaves it, says so and shows the new words. A second Delete works. A note that became a thread has
/// no Delete note in the menu any more; asked for otherwise, it stays too.
#[test]
fn note_and_comment_delete_note_never_takes_unseen_words() {
    for (id, p) in [
        ("", json!({})),
        ("review.newNote", json!({"cell": "D3", "text": "Ben's words", "was": "one"})),
        ("review.newComment", json!({"cell": "D3", "text": "Ben's words", "author": "Ben", "new": true})),
    ] {
        let mut h = note_on_d3("one");
        right_click(&mut h, "D3");
        assert!(h.query_all_by_label("Delete note").next().is_some(), "{id}: control, the menu is open");
        if !id.is_empty() {
            arrives(&mut h, id, p);
        }
        if id == "review.newComment" {
            assert!(h.query_all_by_label("Delete note").next().is_none(), "not offered for a thread");
            run(&mut h, "review.deleteComment", json!({}));
            h.key_press(Key::Escape);
            h.run_steps(4);
            assert_eq!(replies(&h, "D3"), ["Ben's words"]);
            continue;
        }
        button(&mut h, "Delete note");
        h.run_steps(4);
        assert_eq!(comment(&h, "One", "D3").is_some(), !id.is_empty(), "{id}");
        assert_eq!(said(&h) == "Someone changed this note just now. Delete it again if you still want to.", !id.is_empty(), "{:?}", said(&h));
        if !id.is_empty() {
            assert!(h.query_all_by_label_contains("Ben's words").next().is_some(), "{id}: its card shows the new words");
            run(&mut h, "review.deleteComment", json!({}));
            assert_eq!(comment(&h, "One", "D3"), None, "{id}: a second Delete");
        }
        two_is_untouched(&h);
    }
}

/// Told once the server has the delete: several at once by number; one out of sight or on another
/// sheet by name; not one that is gone since.
#[test]
fn note_and_comment_what_a_delete_left_is_told() {
    let d3 = |note| (CellRef::parse("D3").unwrap(), note);
    let d4 = (CellRef::parse("D4").unwrap(), false);
    let far = (CellRef::parse("D900").unwrap(), true);
    for (sheet, cells, gone, want) in [
        ("One", vec![d3(true)], 0, "Someone changed this note just now. Delete it again if you still want to."),
        ("One", vec![d3(true)], 2, "1 note stayed, because someone changed it just now. Delete it again if you still want to."),
        ("One", vec![d3(true), d4], 1, "2 notes and comments stayed, because someone changed them just now. Delete them again if you still want to."),
        ("Two", vec![d3(true)], 0, "Someone changed the note on D3 of Two just now. Delete it again if you still want to."),
        ("One", vec![far], 0, "Someone changed the note on D900 just now. Delete it again if you still want to."),
        ("One", vec![(CellRef::parse("B8").unwrap(), true)], 0, ""),
    ] {
        let mut h = note_on_d3("Ben's words");
        run(&mut h, "review.newComment", json!({"cell": "D4", "text": "x", "author": "Ben"}));
        run(&mut h, "review.newNote", json!({"cell": "D900", "text": "far"}));
        cell(&mut h, "A9");
        assert!(h.query_all_by_label_contains("Ben's words").next().is_none(), "control: no card shows");
        let a = h.state_mut();
        let kept = vec![gridcraft_engine::KeptComments { sheet: sheet.into(), cells: cells.clone(), gone }];
        a.notes.arrived(&mut a.app, None, None, &starsheets_sync::queue::Heard { kept, ..Default::default() });
        h.run_steps(4);
        assert_eq!(said(&h), want);
        let opens = sheet == "One" && cells[0] == d3(true);
        assert_eq!(h.query_all_by_label_contains("Ben's words").next().is_some(), opens, "{want}: the card");
        cell(&mut h, "A12");
        assert!(h.query_all_by_label_contains("Ben's words").next().is_none(), "a press elsewhere closes it");
        two_is_untouched(&h);
    }
}

/// The note's own box, emptied, while somebody commented on the note.
#[test]
fn note_and_comment_an_emptied_note_with_a_new_comment() {
    let mut h = note_on_d3("one");
    ask(&mut h, REQUEST);
    emptied(&mut h);
    arrives(&mut h, "review.newComment", json!({"cell": "D3", "text": "why?", "author": "Ben", "new": true}));
    cell(&mut h, "A9");
    assert_eq!(replies(&h, "D3"), ["why?"]);
    assert!(said(&h).contains("Someone changed this note just now"), "{:?}", said(&h));
    assert!(h.query_all_by_label_contains("why?").next().is_some(), "its card shows");
}

/// Cut and pasted to another row and column by somebody else, while its box is open: what is typed
/// never becomes a second note where it was.
#[test]
fn note_and_comment_an_open_box_and_a_note_cut_elsewhere() {
    let mut h = note_on_d3("one");
    ask(&mut h, REQUEST);
    typing(&mut h, " mine");
    let shown = h.state().app.session.active().unwrap().wb.clone();
    {
        let s = &mut h.state_mut().app.session;
        s.execute("edit.cut", json!({"range": "D3"})).unwrap();
        s.execute("edit.paste", json!({"at": "F6"})).unwrap();
        s.execute("selection.set", json!({"range": "D3"})).unwrap();
    }
    let a = h.state_mut();
    let now = a.app.session.active().unwrap().wb.clone();
    let change = starsheets_sync::state_change("edit.paste", &shown, &now);
    a.notes.arrived(&mut a.app, Some(&shown), Some(&change), &starsheets_sync::queue::Heard::default());
    h.run_steps(4);
    cell(&mut h, "A9");
    assert_eq!((text(&h, "One", "D3"), text(&h, "One", "F6").as_deref()), (None, Some("one")));
    assert!(h.query_all_by_label_contains("mine").next().is_some(), "what was typed is on screen");
}

/// Words stand under a person's name only when that person wrote exactly those words.
#[test]
fn note_and_comment_changed_words_are_not_anns() {
    let mut h = note_on_d3("Ann's note");
    ask(&mut h, REQUEST);
    emptied(&mut h);
    typing(&mut h, "my own words");
    ask(&mut h, COMMENT_REQUEST);
    typing(&mut h, "is that so?");
    button(&mut h, "Comment");
    let c = comment(&h, "One", "D3").unwrap();
    assert_eq!((c.author.as_str(), c.text.as_str()), ("Note", "my own words"));
    assert!(h.query_all_by_label_contains("Ann").next().is_none(), "her name is nowhere on the card");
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

/// Near the bottom of the window the card goes up as far as it must: its box can be used there.
#[test]
fn note_and_comment_a_card_at_the_bottom_stays_in_the_window() {
    let mut h = app();
    let bottom = |h: &H, row: u32| cell_rect(&h.state().app, CellRef { row, col: 3 }).map(|r| r.bottom());
    let sheet_ends = h.state().app.grid.cells_rect.unwrap().bottom();
    let row = (0..60).take_while(|r| bottom(&h, *r).is_some_and(|b| b < sheet_ends)).last().unwrap();
    let at = CellRef { row, col: 3 }.a1();
    run(&mut h, "review.newComment", json!({"cell": at, "text": "a long remark ".repeat(20)}));
    cell(&mut h, &at);
    assert_eq!(h.state().app.session.active().unwrap().selection.active.a1(), at, "control: it is selected");
    let reply = target(&h, "comment:box");
    assert!(reply.y < 790.0, "{at}: the Reply box is in the window, {reply:?}");
    click(&mut h, reply);
    typing(&mut h, "thanks");
    button(&mut h, "Reply");
    assert_eq!(replies(&h, &at), ["thanks"]);
}
