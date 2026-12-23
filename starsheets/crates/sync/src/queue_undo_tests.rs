//! Card 401 S2b-2: undo and redo wait for their answer like a change, and are never kept while
//! offline. And a paste says which copy it was really made on.
use super::*;

fn undo(a: &mut Ada, online: bool) -> Vec<ToServer> {
    a.run("edit.undo", json!({}), online)
}

fn redo(a: &mut Ada, online: bool) -> Vec<ToServer> {
    a.run("edit.redo", json!({}), online)
}

/// Offline, Ctrl+Z takes back what the server never got, and never waits to be done later.
#[test]
fn queue_undo_offline_takes_back_only_what_never_went_out() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    a.run("cell.set", typed("B2", "two"), false);
    assert!(undo(&mut a, false).is_empty());
    assert_eq!(["B1", "B2"].map(|c| cell(&a.s, c)), ["one", ""]);
    assert_eq!(a.waits(), [1]);
    assert!(undo(&mut a, false).is_empty(), "the server may have the first");
    assert_eq!(cell(&a.s, "B1"), "one");
    assert_eq!(rejoin(&mut a, &server, &took(1)).send.len(), 0, "and nothing is asked for later");
}

/// Ctrl+Y right after Ctrl+Z, before the server answered.
#[test]
fn queue_undo_then_redo_before_the_answer_asks_for_both() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    assert!(matches!(undo(&mut a, true)[..], [ToServer::Undo { cseq: 2, .. }]));
    assert!(matches!(redo(&mut a, true)[..], [ToServer::Redo { cseq: 3, .. }]));
    assert_eq!(cell(&a.s, "B1"), "one");
}

fn why(text: &str) -> Option<String> {
    Some(text.to_string())
}

/// The server stopped before it took a change and the undo of it. Pressed once more offline: the
/// undo that waits is still for that change, not for the step before it.
#[test]
fn queue_undo_offline_leaves_the_change_an_undo_waits_for() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    a.run("cell.set", typed("B2", "two"), true);
    undo(&mut a, true);
    a.q.closed(crate::ALL_ANSWERED);
    undo(&mut a, false);
    assert_eq!(a.waits(), [1, 2]);
    // What she types now is hers to take back.
    a.run("cell.set", typed("B3", "three"), false);
    undo(&mut a, false);
    assert_eq!(cell(&a.s, "B3"), "");
    let h = rejoin(&mut a, &server, &Done::default());
    assert!(matches!(h.send[..], [ToServer::Change { .. }, ToServer::Change { cseq: two, .. }, ToServer::Undo { cseq, .. }] if cseq == two + 1));
}

/// What an undo says while there is no connection; later presses go on where they were.
#[test]
fn queue_undo_offline_says_it_cannot_be_done_now() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    a.run("cell.set", typed("B2", "two"), true);
    for _ in 0..3 {
        let st = step(&mut a.s, "edit.undo", json!({}));
        let h = a.q.step(&mut a.s, (st, 10), false);
        assert_eq!(h.says(None).unwrap(), ("Starbase Sheets", NO_UNDO_NOW.to_string()));
        assert!(h.send.is_empty() && !h.rebuilt);
        assert_eq!(["B1", "B2"].map(|c| cell(&a.s, c)), ["one", "two"]);
    }
    assert!(a.q.asked.is_empty());
    // Connected again, all of them can still be undone (`step` finds one in the engine's list).
    rejoin(&mut a, &server, &took(2));
    assert_eq!([undo(&mut a, true).len(), undo(&mut a, true).len()], [1, 1]);
}

#[test]
fn queue_undo_offline_and_redo_bring_it_back_as_it_was() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), false);
    a.run("cell.set", typed("B2", "two"), false);
    undo(&mut a, false);
    undo(&mut a, false);
    assert!(a.q.is_empty() && !a.q.unsaved());
    assert!(redo(&mut a, false).is_empty());
    assert_eq!((["B1", "B2"].map(|c| cell(&a.s, c)), a.waits().len()), (["one".into(), String::new()], 1));
    // The other one comes back once she is connected again, on top of what Ben did.
    server.ben("cell.set", typed("C1", "ben"));
    let h = rejoin(&mut a, &server, &Done::default());
    let answer = server.take(&h.send[0]);
    a.confirmed(12, answer);
    let again = redo(&mut a, true);
    let answer = server.take(&again[0]);
    a.confirmed(13, answer);
    assert_eq!(["B1", "B2", "C1"].map(|c| cell(&a.s, c)), ["one", "two", "ben"]);
    assert!(a.q.is_empty() && !a.q.differs(&a.s, 13, &fingerprint(&wb(&server.s))));
    // Something else done: there is nothing of ours to bring back, so the server is asked.
    a.run("cell.set", typed("B3", "three"), false);
    undo(&mut a, false);
    a.run("cell.set", typed("B4", "four"), false);
    assert!(a.q.taken_back.is_empty());
}

/// Before the file is on the server (or this tab has joined) it works the same.
#[test]
fn queue_undo_before_joining_takes_the_last_change_back() {
    let mut a = Ada { s: session(), q: Queue::default() };
    a.run("cell.set", typed("B1", "one"), false);
    a.run("cell.set", typed("B2", "two"), false);
    undo(&mut a, false);
    assert_eq!(["B1", "B2"].map(|c| cell(&a.s, c)), ["one", ""]);
    redo(&mut a, false);
    assert_eq!(["B1", "B2"].map(|c| cell(&a.s, c)), ["one", "two"]);
    assert_eq!(a.waits().len(), 2);
}

/// The connection is cut with an undo on its way.
#[test]
fn queue_undo_whose_answer_was_lost_is_asked_for_again_unless_it_was_done() {
    let server = Server::new();
    for (done, asks) in [(took(1), 1), (took(2), 0)] {
        let mut a = Ada::join(&server);
        a.run("cell.set", typed("B1", "one"), true);
        undo(&mut a, true);
        assert!(a.q.unsaved(), "it is not with the server yet");
        a.q.closed(1006);
        let h = rejoin(&mut a, &server, &done);
        assert_eq!(h.send.len(), asks);
        assert!(h.says(None).is_none());
        if asks == 1 {
            assert!(matches!(h.send[0], ToServer::Undo { cseq: 2, heard: Some(10) }), "as it was asked: {:?}", h.send);
            // The server started again meanwhile: it has nothing to undo any more. That is said.
            assert_eq!(a.q.undone(2, why(crate::NOTHING_TO_UNDO)), why(UNDO_LOST));
        }
        assert!(!a.q.unsaved());
    }
}

#[test]
fn queue_undo_answers_are_said_when_it_was_not_done() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    for n in 1..=4 {
        a.run("cell.set", typed(&format!("B{n}"), "x"), true);
    }
    for _ in 0..4 {
        undo(&mut a, true);
    }
    assert_eq!(a.q.undone(5, None), None);
    assert_eq!(a.q.undone(6, why(crate::NOTHING_TO_UNDO)), None, "as in Google Sheets");
    assert_eq!(a.q.undone(7, why(crate::UNDO_CHANGED)), why(crate::UNDO_CHANGED));
    assert_eq!(a.q.undone(7, why(crate::UNDO_CHANGED)), None, "said once");
    assert!(a.q.unsaved());
    a.q.clear();
    assert!(!a.q.unsaved());
}

/// The answer that was lost said why not; or the server can't tell.
#[test]
fn queue_undo_whose_answer_was_lost_is_said_on_joining() {
    let server = Server::new();
    let refused = Done { upto: 2, unsure_to: 0, refused: vec![(2, crate::UNDO_CHANGED.into())] };
    for (done, says) in [(refused, crate::UNDO_CHANGED), (Done { upto: 2, unsure_to: 2, refused: vec![] }, UNDO_UNSURE)] {
        let mut a = Ada::join(&server);
        a.run("cell.set", typed("B1", "one"), true);
        a.q.pending.clear(); // answered
        undo(&mut a, true);
        let h = rejoin(&mut a, &server, &done);
        assert_eq!(h.says(None).unwrap(), ("Starbase Sheets", says.to_string()));
        assert!(h.send.is_empty() && a.q.asked.is_empty());
    }
}

/// The change it was meant for is lost: it must not undo the step before that.
#[test]
fn queue_undo_goes_with_the_lost_change_before_it() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    undo(&mut a, true);
    let done = Done { upto: 1, unsure_to: 0, refused: vec![(1, "no".into())] };
    let h = rejoin(&mut a, &server, &done);
    assert!(h.send.is_empty() && a.q.asked.is_empty(), "{:?}", h.send);
    assert_eq!(h.says(None).unwrap().1, "no What you did right after it was not done either.");
}

/// The server waits for the finished state: the undo after that change is asked for again after
/// it, or goes with it when it is too big.
#[test]
fn queue_undo_waits_for_the_finished_state_before_it() {
    let server = Server::new();
    for big in [false, true] {
        let mut a = Ada::join(&server);
        a.run("cell.set", typed("B1", "one"), true);
        undo(&mut a, true);
        let h = a.q.need_state(1);
        assert!(matches!(h.send[..], [ToServer::Change { cseq: 1, .. }, ToServer::Undo { cseq: 2, .. }]), "{:?}", h.send);
        assert!(!a.q.goes_with_too_big(&h.send[1]));
        if big {
            a.q.too_big(&h.send[0]);
            assert!(a.q.goes_with_too_big(&h.send[1]) && a.q.asked.is_empty());
            let text = a.q.drop_too_big(&mut a.s).unwrap().1.text("big", false);
            assert_eq!(text, why("big What you did right after it was not done either."));
        }
    }
    // The change was given up here meanwhile: the server took nothing after it, so that goes again.
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    a.run("cell.set", typed("B2", "two"), true);
    a.q.pending.pop_front();
    assert!(matches!(a.q.need_state(1).send[..], [ToServer::Dropped { cseq: 1 }, ToServer::Change { cseq: 2, .. }]));
}

// ---------------------------------------------------------------- what a paste was made on

/// Offline: two pastes and typing. Ben changed something: the server refuses the pastes, and the
/// one box names what to paste and type again.
#[test]
fn queue_paste_made_offline_is_named_when_it_is_refused() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    a.paste(false);
    a.run("edit.paste", json!({"at": "F1"}), false);
    a.run("cell.set", typed("A1", "over x"), false);
    a.run("cell.set", typed("B1", "typed"), false);
    server.ben("cell.set", typed("D4", "ben"));
    let h = rejoin(&mut a, &server, &Done::default());
    assert_eq!(sent(&h.send).iter().map(|m| (m.1, m.2)).collect::<Vec<_>>(), [(10, true), (10, true), (10, false), (10, false)]);
    assert_eq!(["D4", "F1", "B1"].map(|c| cell(&a.s, c)), ["ben", "", "typed"], "not over his, before the server has judged");
    let text = a.refused(sent(&h.send)[0].0, LATE_OTHERS).unwrap();
    assert_eq!(
        text,
        format!(
            "{LATE_OTHERS} Some of what you did right after it was not done either. To paste again: D4, F1. What you typed after that was not put in, \
             because it could have landed in the wrong cell. Please type it again: A1 (\u{201c}over x\u{201d})."
        )
    );
    assert!(a.q.rejected(&mut a.s, sent(&h.send)[1].0).is_none(), "one box");
    assert_eq!(["A1", "D4", "F1", "B1"].map(|c| cell(&a.s, c)), ["x", "ben", "", "typed"]);
}

/// Only an import came between, or her own change: the server takes the paste, and then it shows.
#[test]
fn queue_paste_the_server_takes_after_all_comes_on_screen() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let m = a.paste(true);
    let ben = server.ben("cell.set", typed("C1", "import"));
    a.hears(11, &ben);
    assert_eq!(["C1", "D4"].map(|c| cell(&a.s, c)), ["import", ""], "off the screen until the server has judged");
    let ToServer::Change { cseq, base: 10, change } = m[0].clone() else { panic!("{m:?}") };
    let h = a.confirmed(12, (cseq, change));
    assert!(h.changed && h.rebuilt && a.q.is_empty());
    assert_eq!(cell(&a.s, "D4"), "x");
}

/// Nobody did anything while she was away: the paste stays where it is.
#[test]
fn queue_paste_made_offline_stays_on_an_unchanged_file() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.paste(false);
    let h = rejoin(&mut a, &server, &Done::default());
    assert_eq!(sent(&h.send), [(2, 10, true)]);
    assert_eq!(cell(&a.s, "D4"), "x");
}

/// Pasted before the tab had joined (a new spreadsheet, or right after opening one): made on the
/// file as it was opened, if the server still has that; else on nothing the server knows.
#[test]
fn queue_paste_before_joining_was_made_on_the_file_as_opened() {
    let server = Server::new();
    for same in [true, false] {
        let mut a = Ada { s: session(), q: Queue::default() };
        let opened = wb(&a.s);
        assert!(a.q.before_ours().is_none());
        a.run("cell.set", typed("A1", "x"), false);
        a.paste(false);
        assert!(Arc::ptr_eq(&a.q.before_ours().unwrap(), &opened));
        if same {
            a.q.opened_at(10);
        }
        let h = rejoin(&mut a, &server, &Done::default());
        let base = if same { 10 } else { 0 };
        assert_eq!(sent(&h.send), [(3, 10, false), (4, base, true)]);
        assert_eq!(cell(&a.s, "D4"), if same { "x" } else { "" });
    }
}

/// A drag that goes on while something arrives was made on the copy it began on.
#[test]
fn queue_a_drag_was_made_on_the_copy_it_began_on() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let doc = a.s.active().unwrap().uid;
    let st = drag(&mut a.s, "home.columnWidth", "B", 20);
    assert!(a.q.merge_resizes(vec![st], doc, true).is_empty());
    let ben = server.ben("cell.set", typed("C1", "ben"));
    a.hears(11, &ben);
    let st = drag(&mut a.s, "home.columnWidth", "B", 21);
    assert!(a.q.merge_resizes(vec![st], doc, true).is_empty());
    assert_eq!(a.q.merge_resizes(Vec::new(), doc, false)[0].1, 10);
}

/// Copies A1 and pastes it on F1.
fn paste_f1(a: &mut Ada, online: bool) -> Vec<ToServer> {
    quietly(&mut a.s, "edit.copy", json!({"range": "A1"}));
    a.run("edit.paste", json!({"at": "F1"}), online)
}

/// She is back in a new room of the same file, her paste is off the screen, and she pastes again
/// before the answer: that copy hasn't got the first one, so the server may never take it.
#[test]
fn queue_paste_while_another_is_off_the_screen_was_made_on_nothing_the_server_has() {
    for (cut, taken) in [(false, true), (true, true), (false, false)] {
        let mut server = Server::new();
        let mut a = Ada::join(&server);
        a.paste(false);
        server.seq = 20;
        let first = rejoin(&mut a, &server, &Done::default()).send;
        assert_eq!((sent(&first)[0].1, cell(&a.s, "D4")), (10, String::new()));
        let second = if cut {
            a.q.closed(1006);
            assert!(paste_f1(&mut a, false).is_empty());
            rejoin(&mut a, &server, &Done::default()).send.split_off(1)
        } else {
            paste_f1(&mut a, true)
        };
        assert_eq!(sent(&second)[0].1, 0, "cut again: {cut}");
        // Typing is done again on whatever the server has: it goes as always.
        assert_eq!(sent(&a.run("cell.set", typed("B1", "typed"), true))[0].1, 20);
        let ToServer::Change { cseq, change, .. } = first[0].clone() else { panic!() };
        let says = if taken {
            a.confirmed(21, (cseq, change));
            assert_eq!(["D4", "F1"].map(|c| cell(&a.s, c)), ["x", ""]);
            a.refused(sent(&second)[0].0, LATE).unwrap()
        } else {
            a.refused(cseq, LATE).unwrap()
        };
        assert!(says.contains(if taken { "To paste again: F1." } else { "To paste again: D4, F1." }), "{says}");
        // Nothing waits off the screen any more: the next one is like any other.
        assert_eq!(sent(&paste_f1(&mut a, true))[0].1, if taken { 21 } else { 20 });
    }
}

/// The same without a cut: values from another file arrive while a paste waits.
#[test]
fn queue_paste_after_an_import_took_another_off_the_screen() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let first = a.paste(true);
    let import = server.ben("cell.set", typed("C1", "import"));
    a.hears(11, &import);
    let second = paste_f1(&mut a, true);
    assert_eq!([&first, &second].map(|m| sent(m)[0].1), [10, 0]);
}

/// The connection is dead but the browser hasn't noticed: pressed again and again, all of them
/// would be done later.
#[test]
fn queue_undo_is_not_piled_up_on_a_dead_connection() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    for n in 1..=5 {
        a.run("cell.set", typed(&format!("B{n}"), "typed"), true);
    }
    a.q.clock(100.0);
    assert_eq!([undo(&mut a, true).len(), undo(&mut a, true).len()], [1, 1], "quick presses all go");
    a.q.clock(103.0);
    for id in ["edit.undo", "edit.redo"] {
        let st = step(&mut a.s, id, json!({}));
        let h = a.q.step(&mut a.s, (st, 10), true);
        assert!(h.send.is_empty());
        assert_eq!(h.undo.as_deref(), Some(if id == "edit.undo" { NO_UNDO_NOW } else { NO_REDO_NOW }));
    }
    assert_eq!(["B3", "B4", "B5"].map(|c| cell(&a.s, c)), ["typed"; 3], "only the answer changes the screen");
    // Back again: what was asked is asked again, and she can go on.
    a.q.closed(1006);
    assert_eq!(rejoin(&mut a, &server, &took(5)).send.len(), 2);
    assert_eq!(undo(&mut a, true).len(), 1);
    // Answered: it doesn't matter how long ago.
    let asked: Vec<u64> = a.q.asked.iter().map(|x| x.cseq).collect();
    for n in asked {
        a.q.undone(n, None);
    }
    a.q.clock(200.0);
    assert_eq!(undo(&mut a, true).len(), 1);
}

/// A new spreadsheet as the server makes it.
fn starbase_blank() -> Arc<Workbook> {
    opened(include_bytes!("../../templates/files/blank-spreadsheet.xlsx"))
}

fn opened(bytes: &[u8]) -> Arc<Workbook> {
    let mut s = session();
    quietly(&mut s, "file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(bytes)}));
    wb(&s)
}

fn reopened(wb: &Workbook) -> Arc<Workbook> {
    opened(&gridcraft_engine::io::save_bytes(wb, "t.xlsx").unwrap())
}

fn styles(wb: &Workbook) -> Json {
    serde_json::to_value(wb.styles.iter().map(|(_, s)| s.clone()).collect::<Vec<_>>()).unwrap()
}

/// The file was opened after someone's save, by a room that did not read it from the disk: the
/// whole workbook comes. Her paste fits it when it is what this tab had opened, formats included.
#[test]
fn queue_paste_before_joining_fits_the_same_file_sent_whole() {
    for (hers, theirs, base) in [("home.bold", "home.bold", 20), ("home.bold", "home.italic", 0), ("home.bold", "home.fillColor", 0)] {
        let format = |id: &str| json!({"range": "A1", "color": (id == "home.fillColor").then_some("#FF0000")});
        let mut server = Server::new();
        let mut a = Ada { s: session(), q: Queue::default() };
        quietly(&mut a.s, "cell.set", typed("A1", "x"));
        quietly(&mut a.s, hers, format(hers));
        a.paste(false);
        server.ben(theirs, format(theirs));
        server.seq = 20;
        a.q.opened_like(20, &server.copy());
        let h = rejoin(&mut a, &server, &Done::default());
        assert_eq!(sent(&h.send)[0].1, base, "{hers} here, {theirs} there");
        // Only for what was done before this tab had joined.
        a.q.pending[0].base = 0;
        a.q.opened_like(20, &server.copy());
        a.q.opened_at(20);
        assert_eq!(a.q.pending[0].base, 0);
    }
    // A new spreadsheet as the server makes it: its first save links the font to the theme, so the
    // tab that opens it then has other styles than the room, that look the same.
    let blank = starbase_blank();
    let mut a = Ada { s: session(), q: Queue::default() };
    crate::restore_workbook(&mut a.s, &reopened(&blank));
    assert_ne!(styles(&blank), styles(&wb(&a.s)), "else this shows nothing");
    a.paste(false);
    a.q.opened_like(10, &blank);
    assert_eq!(a.q.pending[0].base, 10);
    // Other contents.
    let mut a = Ada { s: session(), q: Queue::default() };
    a.paste(false);
    a.q.opened_like(10, &Server::new().copy());
    assert_eq!(a.q.pending[0].base, 0);
}
