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
