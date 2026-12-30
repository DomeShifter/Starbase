//! Card 401 S2a: the queue of waiting changes as it behaved in the browser-only live.rs, before
//! and after its move here, slice S1's rules for a refused change included. Ada is the tab; the server is a session that takes her messages after
//! a trip through JSON.
use super::*;
use crate::{LATE, LATE_OTHERS, fingerprint, workbook_from_json, workbook_json};
use gridcraft_engine::core::CellRef;
use serde_json::{Value as Json, json};

#[path = "queue_undo_tests.rs"]
mod undo;

fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.sync_log = Some(Vec::new());
    s
}

fn wb(s: &Session) -> Arc<Workbook> {
    s.active().unwrap().wb.clone()
}

fn cell(s: &Session, at: &str) -> String {
    wb(s).sheets[0].value(CellRef::parse(at).unwrap()).to_text().unwrap()
}

fn typed(at: &str, text: &str) -> Json {
    json!({"cell": at, "input": text})
}

/// Runs a command that logs exactly one step.
fn step(s: &mut Session, id: &str, p: Json) -> SyncStep {
    s.execute(id, p).unwrap();
    let mut steps = s.sync_log.replace(Vec::new()).unwrap();
    assert_eq!(steps.len(), 1, "{id} is one step");
    steps.remove(0)
}

/// Runs a command that is not a change to send (copying).
fn quietly(s: &mut Session, id: &str, p: Json) {
    s.sync_log = None;
    s.execute(id, p).unwrap();
    s.sync_log = Some(Vec::new());
}

struct Server {
    s: Session,
    seq: u64,
}

impl Server {
    /// At revision 10, with "x" in A1.
    fn new() -> Server {
        let mut s = session();
        step(&mut s, "cell.set", typed("A1", "x"));
        Server { s, seq: 10 }
    }

    /// The workbook as Welcome and Reset bring it.
    fn copy(&self) -> Arc<Workbook> {
        Arc::new(workbook_from_json(&workbook_json(&wb(&self.s)), None).unwrap())
    }

    /// Ben's change: done on the server; what everyone hears of it.
    fn ben(&mut self, id: &str, p: Json) -> Change {
        let change = make_change(&step(&mut self.s, id, p));
        self.seq += 1;
        change
    }

    /// Takes Ada's change, made on the newest revision; its number and what everyone hears of it.
    fn take(&mut self, m: &ToServer) -> (u64, Change) {
        let ToServer::Change { cseq, base, change, .. } = serde_json::from_str(&serde_json::to_string(m).unwrap()).unwrap() else {
            panic!("not a change: {m:?}")
        };
        assert_eq!(base, self.seq, "made on the newest revision");
        let before = wb(&self.s);
        crate::apply(&mut self.s, &change).unwrap();
        if let Change::Cmd { fp, .. } = &change {
            assert_eq!(*fp, crate::change_fingerprint(&before, &wb(&self.s)), "the replay gives what she saw");
        }
        self.seq += 1;
        (cseq, change)
    }
}

struct Ada {
    s: Session,
    q: Queue,
}

impl Ada {
    fn join(server: &Server) -> Ada {
        let mut a = Ada { s: session(), q: Queue::default() };
        assert!(a.q.welcome(&mut a.s, server.seq, server.copy(), &Done::default()).send.is_empty());
        a
    }

    fn run(&mut self, id: &str, p: Json, online: bool) -> Vec<ToServer> {
        let st = step(&mut self.s, id, p);
        let base = self.q.seq;
        self.q.step(&mut self.s, (st, base), online).send
    }

    /// Copies A1 and pastes it on D4: whole sheets.
    fn paste(&mut self, online: bool) -> Vec<ToServer> {
        quietly(&mut self.s, "edit.copy", json!({"range": "A1"}));
        self.run("edit.paste", json!({"at": "D4"}), online)
    }

    /// The server's answer to her change, as `Server::take` gave it.
    fn confirmed(&mut self, seq: u64, (cseq, change): (u64, Change)) -> Heard {
        self.q.applied(&mut self.s, seq, true, cseq, &change)
    }

    /// The server refuses her change `cseq` for `why`: the box she sees.
    fn refused(&mut self, cseq: u64, why: &str) -> Option<String> {
        let (h, undone) = self.q.rejected(&mut self.s, cseq).expect("it waits");
        assert!(h.changed && h.rebuilt && h.send.is_empty() && h.problem.is_none());
        undone.text(why, false)
    }

    /// The numbers of what waits.
    fn waits(&self) -> Vec<u64> {
        self.q.pending.iter().map(|p| p.cseq).collect()
    }

    fn hears(&mut self, seq: u64, change: &Change) -> Heard {
        self.q.applied(&mut self.s, seq, false, 1, change)
    }
}

/// Each message as (number, made on revision, whole sheets).
fn sent(ms: &[ToServer]) -> Vec<(u64, u64, bool)> {
    ms.iter()
        .map(|m| match m {
            ToServer::Change { cseq, base, change, .. } => (*cseq, *base, matches!(change, Change::State { .. })),
            m => panic!("not a change: {m:?}"),
        })
        .collect()
}

#[test]
fn queue_sends_each_change_at_once_and_in_order() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    assert!(a.q.is_empty() && !a.q.unsaved());
    let mut out = a.run("cell.set", typed("B1", "one"), true);
    out.extend(a.paste(true));
    out.extend(a.run("cell.set", typed("B3", "three"), true));
    assert_eq!(sent(&out), [(1, 10, false), (2, 10, true), (3, 10, false)]);
    assert!(!a.q.is_empty() && a.q.unsaved());
    // The first is confirmed; an answer that is not the next one's confirms nothing.
    let one = server.take(&out[0]);
    let h = a.confirmed(11, (3, one.1.clone()));
    assert!(h.changed && h.rebuilt && h.send.is_empty(), "it comes as news");
    assert_eq!(a.q.pending.len(), 3);
    a.confirmed(11, one);
    assert!(!a.q.is_empty());
    // The next change is made on the revision she has heard of by then.
    assert_eq!(sent(&a.run("cell.set", typed("B4", "four"), true)), [(4, 11, false)]);
}

#[test]
fn queue_sends_what_waited_again_after_a_reconnect() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    // One went out and was never answered; two were made with no connection.
    assert_eq!(sent(&a.run("cell.set", typed("B1", "=C1*2"), true)), [(1, 10, false)]);
    assert!(a.run("cell.set", typed("B2", "two"), false).is_empty());
    assert!(a.run("edit.fillDown", json!({"range": "A1:A3"}), false).is_empty());
    server.ben("cell.set", typed("C1", "5"));
    server.ben("cell.set", typed("A1", "y"));
    let h = a.q.welcome(&mut a.s, server.seq, server.copy(), &Done::default());
    assert!(h.changed && h.rebuilt && h.problem.is_none());
    assert_eq!(["C1", "B1", "B2", "A3"].map(|c| cell(&a.s, c)), ["5", "10", "two", "y"], "the fill copies his value");
    // Sent once more, in order, on the server's revision; `take` checks each fingerprint. What
    // never went out has a new number.
    assert_eq!(sent(&h.send), [(1, 12, false), (4, 12, false), (5, 12, false)]);
    assert!(!a.q.is_empty(), "sent is not confirmed");
    for (m, base) in h.send.iter().zip(12..) {
        let ToServer::Change { cseq, change, .. } = m.clone() else { unreachable!() };
        let answer = server.take(&ToServer::Change { cseq, base, made: Some(base), change });
        a.confirmed(base + 1, answer);
    }
    assert!(a.q.is_empty() && !a.q.unsaved());
    assert_eq!(fingerprint(&wb(&a.s)), fingerprint(&wb(&server.s)));
}

#[test]
fn queue_puts_waiting_changes_on_a_replaced_file() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let out = a.run("cell.set", typed("B1", "one"), true);
    server.ben("cell.set", typed("C1", "replaced"));
    let h = a.q.reset(&mut a.s, server.seq, server.copy());
    // Already sent on this connection, so not sent again.
    assert!(h.changed && h.rebuilt && h.send.is_empty());
    assert_eq!(["B1", "C1"].map(|c| cell(&a.s, c)), ["one", "replaced"]);
    assert!(!a.q.is_empty());
    let ToServer::Change { cseq, change, .. } = out[0].clone() else { unreachable!() };
    let answer = server.take(&ToServer::Change { cseq, base: 11, made: Some(11), change });
    a.confirmed(12, answer);
    assert!(a.q.is_empty());
    assert_eq!(sent(&a.run("cell.set", typed("B2", "two"), true)), [(2, 12, false)]);
}

#[test]
fn queue_keeps_the_first_of_several_when_it_is_confirmed() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let first = a.run("cell.set", typed("B1", "one"), true);
    let second = a.run("cell.set", typed("B2", "=C1&B1"), true);
    let answer = server.take(&first[0]);
    let h = a.confirmed(11, answer);
    assert!(!h.changed && !h.rebuilt, "the screen already has it");
    // Ben's change comes before the answer to her second: all three are there.
    let ben = server.ben("cell.set", typed("C1", "ben "));
    let h = a.hears(12, &ben);
    assert!(h.changed && h.rebuilt && h.send.is_empty() && h.problem.is_none());
    assert_eq!(["B1", "B2", "C1"].map(|c| cell(&a.s, c)), ["one", "ben one", "ben "]);
    let ToServer::Change { cseq, .. } = second[0] else { unreachable!() };
    // As the server answers: on its copy, with Ben's change in it.
    let change = a.q.pending[0].change.clone();
    let answer = server.take(&ToServer::Change { cseq, base: 12, made: Some(12), change });
    a.confirmed(13, answer);
    assert!(a.q.is_empty());
    // Nothing waits: Ben's next one goes straight on, and again on a later rebuild.
    let ben = server.ben("cell.set", typed("C2", "more"));
    let h = a.hears(14, &ben);
    assert!(h.changed && !h.rebuilt && h.send.is_empty());
    let out = a.run("cell.set", typed("B5", "too big"), true);
    a.q.too_big(&out[0]);
    a.q.drop_too_big(&mut a.s);
    assert_eq!(fingerprint(&wb(&a.s)), fingerprint(&wb(&server.s)));
}

#[test]
fn queue_undoes_only_the_refused_change() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let paste = a.paste(true);
    assert_eq!(sent(&paste), [(1, 10, true)]);
    // She types on while the paste waits, in a cell that is empty in the file.
    let typing = a.run("cell.set", typed("D5", "typed"), true);
    assert_eq!(["D4", "D5"].map(|c| cell(&a.s, c)), ["x", "typed"]);
    assert_eq!(a.refused(1, LATE_OTHERS).as_deref(), Some(LATE_OTHERS));
    assert_eq!(["D4", "D5"].map(|c| cell(&a.s, c)), ["", "typed"]);
    let answer = server.take(&typing[0]);
    a.confirmed(11, answer);
    assert!(a.q.is_empty(), "the typing is saved");
    // A refusal of something not waiting here (any more) says and does nothing.
    assert!(a.q.rejected(&mut a.s, 1).is_none());
    assert_eq!(cell(&a.s, "D5"), "typed");
    // A late Calculate now is dropped without a word; any other reason is said.
    for (why, said) in [(LATE_OTHERS, None), (LATE, None), ("broken", Some("broken"))] {
        let out = a.run("formulas.calculateNow", json!({}), true);
        let (cseq, _, whole) = sent(&out)[0];
        assert!(whole);
        assert_eq!(a.refused(cseq, why).as_deref(), said, "{why}");
        assert!(a.q.is_empty());
    }
}

/// Card 401 S1, review of 47ebec53: cut rows, paste, delete the emptied rows, then the refusal.
#[test]
fn queue_gives_up_what_was_done_on_top_of_a_refused_change() {
    let mut server = Server::new();
    server.ben("cell.set", typed("A2", "y"));
    let mut a = Ada::join(&server);
    a.paste(true);
    a.run("cell.set", typed("A1", "over x"), true);
    a.run("cell.set", typed("B1", "kept"), true);
    a.run("home.deleteRows", json!({"rows": "2:2"}), true);
    a.run("cell.set", typed("B2", "row 2 was row 3"), true);
    let (_, undone) = a.q.rejected(&mut a.s, 1).unwrap();
    // Only typing into an empty cell stays, and none made after the rows had moved.
    assert_eq!(["A1", "A2", "B1", "B2", "D4"].map(|c| cell(&a.s, c)), ["x", "y", "kept", "", ""]);
    assert_eq!(a.waits(), [3]);
    assert_eq!(undone.draft, Some(true), "rows moved: a cell being typed in can't stay open");
    let text = undone.text(LATE_OTHERS, false).unwrap();
    assert!(text.starts_with(LATE_OTHERS) && text.contains(" Some of what you did right after it"), "{text}");
    // The refusals of those come too: nothing more is said or done.
    for cseq in [2, 4, 5] {
        assert!(a.q.rejected(&mut a.s, cseq).is_none());
    }
    // Given up is not sent again after a reconnect.
    assert_eq!(sent(&a.q.welcome(&mut a.s, server.seq, server.copy(), &Done::default()).send), [(3, 11, false)]);
}

#[test]
fn queue_gives_up_typing_when_the_refused_change_could_move_cells() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("home.insertRows", json!({"rows": "1:1"}), true);
    a.run("cell.set", typed("B5", "typed"), true);
    let (_, undone) = a.q.rejected(&mut a.s, 1).unwrap();
    assert!(a.q.is_empty());
    assert_eq!(["A1", "B5"].map(|c| cell(&a.s, c)), ["x", ""]);
    assert_eq!(undone.draft, Some(true));
    let text = undone.text(LATE_OTHERS, false).unwrap();
    assert!(text.ends_with(" What you did right after it was not done either.\nNot put in: B5 (\u{201c}typed\u{201d})"), "{text}");
}

/// Card 529: what was done on top of a refused typed value was done on a screen that never was.
#[test]
fn queue_gives_up_what_was_done_on_top_of_a_refused_typed_value() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    a.run("home.deleteRows", json!({"rows": "3:3"}), true);
    a.run("cell.set", typed("A1", "over x"), true);
    // An undo in between is no reason to say more either.
    a.run("edit.undo", json!({}), true);
    let (_, undone) = a.q.rejected(&mut a.s, 1).unwrap();
    assert!(a.waits().is_empty());
    assert_eq!(["A1", "B1"].map(|c| cell(&a.s, c)), ["x", ""]);
    assert_eq!(undone.draft, Some(true), "her rows went back");
    let text =
        "broken What you did right after it was not done either.\nNot put in: B1 (\u{201c}one\u{201d})\nNot put in: A1 (\u{201c}over x\u{201d})";
    assert_eq!(undone.text("broken", false).as_deref(), Some(text));
}

/// Her own row is refused while she types in a cell, which can't stay open: the text is in the message.
/// So is the text of a text box, which has no cell.
#[test]
fn queue_a_refusal_names_what_was_in_the_open_cell() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("home.insertRows", json!({"rows": "1:1"}), true);
    let (_, undone) = a.q.rejected(&mut a.s, 1).unwrap();
    assert_eq!(undone.draft, Some(true), "the cell is closed");
    let text = undone.says("moved", Some(("B5", "half a sentence"))).unwrap();
    assert!(text.starts_with("moved") && text.contains("B5 (\u{201c}half a sentence\u{201d})"), "{text}");
    assert_eq!(undone.says("moved", None).as_deref(), Some("moved"));
    a.s.sync_log = None;
    let id = a.s.execute("insert.textBox", json!({})).unwrap()["shape"].clone();
    a.s.sync_log = Some(Vec::new());
    a.run("shape.setText", json!({"id": id, "text": "a long note"}), true);
    let cseq = a.q.cseq;
    let (_, undone) = a.q.rejected(&mut a.s, cseq).unwrap();
    let text = undone.says("moved", None).unwrap();
    assert!(text.ends_with("\nNot put in: a text box (\u{201c}a long note\u{201d})"), "{text}");
}

/// Values in empty cells only add: they go on their own way. The cell being typed in stays open.
#[test]
fn queue_a_refused_typed_value_leaves_typing_in_empty_cells() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    a.run("cell.set", typed("B2", "two"), true);
    a.run("range.fill", json!({"input": "all"}), true);
    let (_, undone) = a.q.rejected(&mut a.s, 1).unwrap();
    assert_eq!((a.waits(), undone.draft), (vec![2], None));
    let text = undone.text("broken", false).unwrap();
    assert!(text.contains(" Some of what you did right after it") && text.ends_with("(\u{201c}all\u{201d})"), "{text}");
}

/// Card 529: an undo pressed before the refusal was heard was meant for the refused value.
#[test]
fn queue_says_that_an_undo_after_a_refused_typed_value_was_not_done() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    a.run("edit.undo", json!({}), true);
    let (_, undone) = a.q.rejected(&mut a.s, 1).unwrap();
    assert!(undone.text("broken", false).unwrap().contains("What you did right after it was not done either."));
}

/// What each message says it was made on.
fn made(ms: &[ToServer]) -> Vec<Option<u64>> {
    ms.iter()
        .map(|m| match m {
            ToServer::Change { made, .. } => *made,
            m => panic!("not a change: {m:?}"),
        })
        .collect()
}

/// Card 529: put on newer copies again and again, a change still says on which one the person made
/// it; also one undone while offline and redone later.
#[test]
fn queue_made_is_never_raised() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    assert_eq!(made(&a.run("cell.set", typed("B1", "one"), false)), [None; 0]);
    a.run("cell.set", typed("B2", "two"), false);
    a.run("edit.undo", json!({}), false);
    server.ben("home.insertRows", json!({"rows": "1:1"}));
    let h = rejoin(&mut a, &server, &Done::default());
    assert_eq!((sent(&h.send), made(&h.send)), (vec![(3, 11, false)], vec![Some(10)]));
    let redone = a.run("edit.redo", json!({}), true);
    assert_eq!(made(&redone), [Some(10)], "redone");
    let ben = server.ben("cell.set", typed("C1", "ben"));
    a.hears(12, &ben);
    a.q.closed(0);
    let h = rejoin(&mut a, &server, &Done::default());
    assert_eq!(made(&h.send), [Some(10), Some(10)]);
    assert_eq!(made(&a.run("cell.set", typed("B3", "now"), true)), [Some(12)]);
}

/// Card 529: her cells put in by whole sheets are off the screen but may still go into the file:
/// what she types then can't be placed. A paste moves nothing.
#[test]
fn queue_made_is_unknown_while_moved_cells_are_off_the_screen() {
    for (id, want) in [("home.insertCopiedCells", 0), ("edit.paste", 11)] {
        let mut server = Server::new();
        let mut a = Ada::join(&server);
        quietly(&mut a.s, "edit.copy", json!({"range": "A1"}));
        a.run(id, json!({}), true);
        let ben = server.ben("cell.set", typed("C1", "ben"));
        a.hears(11, &ben);
        assert_eq!(made(&a.run("cell.set", typed("B5", "where"), true)), [Some(want)], "{id}");
    }
}

/// Card 529: thirty values typed offline, one of them long, and all refused: every one is named
/// whole, however the refusal reaches her.
#[test]
fn queue_names_every_refused_value_whole() {
    let long = "0123456789".repeat(20);
    let text = |n: usize| if n == 7 { long.clone() } else { format!("value {n}") };
    let line = |n: usize| format!("\nNot put in: B{n} (\u{201c}{}\u{201d})", text(n));
    let start = || {
        let mut a = Ada::join(&Server::new());
        for n in 1..=30 {
            a.run("cell.set", typed(&format!("B{n}"), &text(n)), true);
        }
        a
    };
    // One by one.
    let mut a = start();
    for n in 1..=30 {
        assert_eq!(a.refused(n as u64, "why"), Some(format!("why{}", line(n))));
    }
    // The answers were lost; the last ones never got there.
    let mut a = start();
    let refused = (1..=30).map(|n| (n, "why".to_string())).collect();
    let h = rejoin(&mut a, &Server::new(), &Done { upto: 30, unsure_to: 0, refused });
    let (title, said) = h.says(None).unwrap();
    assert_eq!(title, "Change not saved");
    assert!((1..=30).all(|n| said.contains(&line(n))), "{said}");
    // The server can't tell: every one too.
    let mut a = start();
    let said = rejoin(&mut a, &Server::new(), &forgot(30)).says(None).unwrap().1;
    assert!((1..=30).all(|n| said.contains(&format!("B{n} (\u{201c}{}\u{201d})", text(n)))), "{said}");
}

/// A comment is text too, and not the cell's content.
#[test]
fn queue_names_a_refused_comment() {
    let mut a = Ada::join(&Server::new());
    a.run("review.newComment", json!({"cell": "B1", "text": "why so?", "author": "Ada"}), true);
    a.run("cell.set", typed("A1", "over"), true);
    a.run("review.newComment", json!({"cell": "A1", "text": "mine", "author": "Ada"}), true);
    let said = a.refused(1, "why").unwrap();
    let want =
        ["B1 (\u{201c}why so?\u{201d})", "A1 (\u{201c}over\u{201d})", "A1 (\u{201c}mine\u{201d})"].map(|t| format!("\nNot put in: {t}")).concat();
    assert!(said.ends_with(&want), "{said}");
}

/// Card 529: for the cell being typed in, `welcome` tells what others did apart from a value of hers
/// that turned out not to be in the file.
#[test]
fn queue_joined_again_it_knows_the_servers_copies() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let mine = a.run("cell.set", typed("B1", "in"), true);
    a.run("cell.set", typed("B2", "not in"), true);
    let answer = server.take(&mine[0]);
    a.confirmed(11, answer);
    let refused = vec![(2, "why".to_string())];
    let h = rejoin(&mut a, &server, &Done { upto: 2, unsure_to: 0, refused });
    let (was, is) = h.server.expect("both");
    let at = |wb: &Workbook, c: &str| wb.sheets[0].value(CellRef::parse(c).unwrap()).to_text().unwrap();
    for wb in [&was, &is] {
        assert_eq!([at(wb, "B1"), at(wb, "B2")], ["in", ""]);
    }
    // Rows of her own that wait: the screen and the server's copy name other cells.
    a.run("home.insertRows", json!({"rows": "1:1"}), false);
    assert!(rejoin(&mut a, &server, &Done { upto: 2, ..Done::default() }).server.is_none());
}

#[test]
fn queue_says_nothing_of_a_second_calculate_now_given_up() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("formulas.calculateNow", json!({}), true);
    a.run("formulas.calculateNow", json!({}), true);
    let (_, undone) = a.q.rejected(&mut a.s, 1).unwrap();
    assert!(a.q.is_empty(), "the second went with it");
    assert_eq!(undone.draft, Some(false));
    assert_eq!(undone.text(LATE_OTHERS, false), None);
    // Unless the cell she was typing in had to be closed.
    assert!(undone.text(LATE_OTHERS, true).unwrap().contains("What you did right after it"));
}

/// The server took a change the tab had given up (someone emptied the cell meanwhile).
#[test]
fn queue_takes_a_change_it_gave_up_as_news() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    a.paste(true);
    let typing = a.run("cell.set", typed("A1", "ada"), true);
    let ben = server.ben("edit.clearContents", json!({"range": "A1"}));
    a.refused(1, LATE_OTHERS);
    assert_eq!((cell(&a.s, "A1"), a.waits()), ("x".into(), vec![]));
    a.hears(11, &ben);
    let ToServer::Change { cseq, change, .. } = typing[0].clone() else { unreachable!() };
    crate::apply(&mut server.s, &change).unwrap();
    let h = a.confirmed(12, (cseq, change.clone()));
    assert!(h.changed && h.problem.is_none());
    assert_eq!(cell(&a.s, "A1"), "ada");
    assert_eq!(fingerprint(&wb(&a.s)), fingerprint(&wb(&server.s)));
    // The same while another change of hers waits.
    a.run("cell.set", typed("B1", "next"), true);
    let h = a.confirmed(13, (cseq, change));
    assert!(h.changed && h.rebuilt);
    assert_eq!(a.waits(), [3]);
}

#[test]
fn queue_says_that_an_undo_after_a_refused_change_was_not_done() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    // Asked for before the paste: it has nothing to do with it.
    a.run("edit.undo", json!({}), true);
    a.paste(true);
    assert_eq!(a.refused(3, LATE_OTHERS).as_deref(), Some(LATE_OTHERS), "the undo is number 2");
    // Asked for after it: the server refuses that undo, by the revision it names.
    a.paste(true);
    assert!(matches!(a.run("edit.undo", json!({}), true)[..], [ToServer::Undo { heard: Some(10), .. }]));
    let text = a.refused(4, LATE_OTHERS).unwrap();
    assert!(text.ends_with(" What you did right after it was not done either."), "{text}");
    assert_eq!(a.waits(), [1]);
}

#[test]
fn queue_drops_what_was_done_after_a_change_too_big_to_send() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    assert!(!a.q.any_too_big() && a.q.drop_too_big(&mut a.s).is_none());
    let why = "too big";
    // Alone: only it goes, and typing into an empty cell is still sent.
    let paste = a.paste(true);
    assert!(!a.q.goes_with_too_big(&paste[0]), "nothing was too big yet");
    a.q.too_big(&paste[0]);
    let typing = a.run("cell.set", typed("B1", "one"), true);
    assert!(!a.q.goes_with_too_big(&typing[0]));
    let (h, undone) = a.q.drop_too_big(&mut a.s).unwrap();
    assert!(h.changed && h.rebuilt && h.send.is_empty());
    assert_eq!((undone.text(why, false).as_deref(), undone.draft), (Some(why), Some(false)));
    assert_eq!(["B1", "D4"].map(|c| cell(&a.s, c)), ["one", ""]);
    assert!(!a.q.any_too_big() && a.q.drop_too_big(&mut a.s).is_none(), "said once");
    let answer = server.take(&typing[0]);
    a.confirmed(11, answer);
    // Followed: typing over something goes too, then a row delete, and all typing after that.
    let paste = a.paste(true);
    a.q.too_big(&paste[0]);
    for (id, p, goes) in [
        ("cell.set", typed("B2", "two"), false),
        ("cell.set", typed("A1", "over x"), true),
        ("home.deleteRows", json!({"rows": "9:9"}), true),
        ("cell.set", typed("B9", "nine"), true),
    ] {
        let m = a.run(id, p, true);
        assert_eq!(a.q.goes_with_too_big(&m[0]), goes, "{m:?}");
    }
    assert!(!a.q.goes_with_too_big(&ToServer::Resync), "only changes");
    let (_, undone) = a.q.drop_too_big(&mut a.s).unwrap();
    assert_eq!(undone.draft, Some(true));
    let text = undone.text(why, false).unwrap();
    let named = "\nNot put in: A1 (\u{201c}over x\u{201d})\nNot put in: B9 (\u{201c}nine\u{201d})";
    assert_eq!(text, format!("too big Some of what you did right after it was not done either.{named}"));
    assert_eq!(["A1", "B2", "B9", "D4"].map(|c| cell(&a.s, c)), ["x", "two", "", ""]);
    assert_eq!(a.waits(), [4]);
    // What moved does not count for the next one.
    let paste = a.paste(true);
    a.q.too_big(&paste[0]);
    assert_eq!(a.q.drop_too_big(&mut a.s).unwrap().1.draft, Some(false));
}

#[test]
fn queue_keeps_her_typing_over_an_arriving_change() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "ada"), true);
    a.run("cell.set", typed("B2", "ada 2"), true);
    let ben = server.ben("cell.set", typed("B1", "ben"));
    a.hears(11, &ben);
    assert_eq!(["B1", "B2"].map(|c| cell(&a.s, c)), ["ada", "ada 2"]);
    // His value is below hers: it shows when hers is dropped.
    a.refused(1, LATE_OTHERS);
    assert_eq!(["B1", "B2"].map(|c| cell(&a.s, c)), ["ben", "ada 2"]);
}

#[test]
fn queue_leaves_undo_and_redo_to_the_server() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    a.run("cell.set", typed("B2", "two"), true);
    let st = step(&mut a.s, "edit.undo", json!({}));
    assert_eq!(cell(&a.s, "B2"), "", "her own undo ran");
    let h = a.q.step(&mut a.s, (st, 10), true);
    assert!(h.changed && !h.rebuilt);
    assert!(matches!(h.send[..], [ToServer::Undo { heard: Some(10), .. }]));
    assert_eq!(cell(&a.s, "B2"), "two", "back until the server answers");
    // Redo is asked for too, and what arrived meanwhile stays on screen.
    let ben = server.ben("cell.set", typed("C1", "ben"));
    a.hears(11, &ben);
    let st = step(&mut a.s, "edit.redo", json!({}));
    let h = a.q.step(&mut a.s, (st, 11), true);
    assert!(h.changed && matches!(h.send[..], [ToServer::Redo { heard: Some(11), .. }]));
    assert_eq!(["B2", "C1"].map(|c| cell(&a.s, c)), ["two", "ben"]);
    assert_eq!(a.q.pending.len(), 2, "neither is a waiting change");
    // In a document that is not on screen, only the asking.
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "one"), true);
    let mut st = step(&mut a.s, "edit.undo", json!({}));
    st.doc += 1;
    let h = a.q.step(&mut a.s, (st, 11), true);
    assert!(!h.changed && matches!(h.send[..], [ToServer::Undo { heard: Some(11), .. }]));
}

#[test]
fn queue_sends_the_finished_state_when_asked_then_the_rest_again() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let first = a.run("cell.set", typed("B1", "one"), true);
    a.run("cell.set", typed("B2", "two"), true);
    a.run("cell.set", typed("B3", "three"), true);
    let answer = server.take(&first[0]);
    a.confirmed(11, answer);
    let h = a.q.need_state(2);
    assert!(!h.changed && !h.rebuilt);
    assert_eq!(sent(&h.send), [(2, 10, true), (3, 10, false)], "made before her first was confirmed, which only she changed");
    let ToServer::Change { cseq, change, .. } = h.send[0].clone() else { unreachable!() };
    let (_, state) = server.take(&ToServer::Change { cseq, base: 11, made: Some(11), change });
    assert!(matches!(state, Change::State { patch } if patch.by == "cell.set"), "it names its command");
    assert_eq!(["B1", "B2", "B3"].map(|c| cell(&server.s, c)), ["one", "two", ""], "its own finished state, no later one's");
    assert!(matches!(a.q.need_state(9).send[..], [ToServer::Dropped { cseq: 9 }]), "not waiting here: nothing");
}

#[test]
fn queue_asks_for_the_file_when_a_change_does_not_apply() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    let mut bad = make_change(&step(&mut session(), "cell.set", typed("C1", "ben")));
    let Change::Cmd { id, .. } = &mut bad else { panic!("a command") };
    *id = "no.such.command".into();
    let h = a.hears(11, &bad);
    assert!(h.changed && !h.rebuilt && h.problem.is_some());
    assert!(matches!(h.send[..], [ToServer::Resync]));
    a.run("cell.set", typed("B1", "one"), true);
    let h = a.hears(12, &bad);
    assert!(h.changed && h.rebuilt && h.problem.is_some());
    assert!(matches!(h.send[..], [ToServer::Resync]));
    assert_eq!(cell(&a.s, "B1"), "one", "hers still waits");
}

/// Card 706: which copy of the server's a tab has (Hello `last`). Not said before the first.
#[test]
fn queue_says_which_copy_it_has() {
    let mut server = Server::new();
    assert_eq!(Queue::default().last(), None, "not joined yet");
    let mut a = Ada::join(&server);
    let theirs = server.ben("cell.set", typed("B1", "ben"));
    a.hears(server.seq, &theirs);
    assert_eq!(a.q.last(), Some(11));
    a.run("cell.set", typed("C1", "hers"), true);
    a.q.closed(1006);
    assert_eq!(a.q.last(), Some(11), "what waits is on top of it");
}

/// Nor once it may have missed something, however well the changes after that apply: each way in which a tab
/// misses one, then a good change, then the whole file.
#[test]
fn queue_never_says_which_copy_it_has_after_it_missed_something() {
    let bad = || {
        let mut bad = make_change(&step(&mut session(), "cell.set", typed("C1", "ben")));
        let Change::Cmd { id, .. } = &mut bad else { panic!("a command") };
        *id = "no.such.command".into();
        bad
    };
    type Miss = fn(&mut Ada, &Change);
    let ways: [(&str, Miss); 4] = [
        ("a message, a Reset or a Welcome that can't be read", |a, _| a.q.doubt()),
        ("a change that fails", |a, bad| drop(a.hears(11, bad))),
        ("a change that fails under one of hers", |a, bad| {
            a.run("cell.set", typed("D1", "hers"), true);
            a.hears(11, bad);
        }),
        ("a fingerprint that differs", |a, _| assert!(a.q.differs(&a.s, 10, "another"))),
    ];
    for (what, miss) in ways {
        let mut server = Server::new();
        let mut a = Ada::join(&server);
        assert_eq!(a.q.last(), Some(10), "control");
        miss(&mut a, &bad());
        assert_eq!(a.q.last(), None, "{what}");
        let theirs = server.ben("cell.set", typed("B1", "ben"));
        assert!(a.hears(12, &theirs).problem.is_none(), "control: this one applies");
        assert_eq!(a.q.last(), None, "{what}, then a good change");
        a.q.reset(&mut a.s, 14, server.copy());
        assert_eq!(a.q.last(), Some(14), "{what}, then the whole file");
        a.q.doubt();
        a.q.welcome(&mut a.s, 15, server.copy(), &Done::default());
        assert_eq!(a.q.last(), Some(15), "{what}, then a Welcome");
    }
}

/// That nothing moved is said of the server's rows: not used while a row change of hers waits.
#[test]
fn queue_takes_that_nothing_moved_only_without_a_row_of_its_own() {
    let server = Server::new();
    for (id, p, stays) in [("cell.set", typed("B1", "hers"), true), ("home.insertRows", json!({"rows": "1:1"}), false)] {
        for said in [Some(Since::NothingMoved), None] {
            let mut a = Ada::join(&server);
            a.q.closed(1006);
            a.run(id, p.clone(), false);
            let heard = a.q.welcome(&mut a.s, server.seq, server.copy(), &Done::default()).since(said);
            assert_eq!(heard.stays, stays && said.is_some(), "{id} {said:?}");
        }
    }
}

#[test]
fn queue_keeps_a_change_whose_sheet_went_for_the_server_to_refuse() {
    let mut server = Server::new();
    let one_sheet = server.copy();
    server.ben("home.insertSheet", json!({}));
    let mut a = Ada::join(&server);
    a.paste(false);
    a.run("cell.set", typed("B1", "after"), false);
    let h = a.q.welcome(&mut a.s, 12, one_sheet, &Done::default());
    assert_eq!(sent(&h.send), [(3, 11, true), (4, 11, false)]);
    assert_eq!(["D4", "B1"].map(|c| cell(&a.s, c)), ["", "after"], "the paste no longer fits, the typing does");
}

#[test]
fn queue_compares_copies_only_when_nothing_waits() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let right = fingerprint(&wb(&server.s));
    assert!(!a.q.differs(&a.s, 10, &right));
    assert!(a.q.differs(&a.s, 10, "other"));
    assert!(!a.q.differs(&a.s, 9, "other"), "about another revision");
    let first = a.run("cell.set", typed("B1", "one"), true);
    a.run("cell.set", typed("B2", "two"), true);
    assert!(!a.q.differs(&a.s, 10, "other"), "hers waits");
    let answer = server.take(&first[0]);
    a.confirmed(11, answer);
    // The second is refused, and with it gone the copies compare again.
    a.refused(2, LATE_OTHERS);
    assert!(!a.q.differs(&a.s, 11, &fingerprint(&wb(&server.s))));
    assert!(a.q.differs(&a.s, 11, "other"));
    a.run("cell.set", typed("B3", "three"), true);
    a.q.clear();
    assert!(a.q.is_empty());
}

/// Card 580: access ends while changes wait: what was typed can be told before they are dropped.
#[test]
fn note_and_comment_typed_waiting_is_told() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    assert_eq!(a.q.typed_waiting(), "");
    a.run("home.bold", json!({"range": "A1"}), false);
    assert_eq!(a.q.typed_waiting(), "", "nothing typed");
    a.run("review.newComment", json!({"cell": "B2", "text": "a long thought", "new": true}), false);
    a.run("review.newNote", json!({"cell": "C3", "text": "a note", "was": ""}), true);
    let said = a.q.typed_waiting();
    for words in ["B2 (\u{201c}a long thought\u{201d})", "C3 (\u{201c}a note\u{201d})"] {
        assert!(said.contains(words), "{said:?}");
    }
}

/// Which cells a delete left, and how many went, as told once it is in the file.
fn left(h: &Heard) -> Vec<(String, bool, usize)> {
    h.kept.iter().flat_map(|k| k.cells.iter().map(|(at, note)| (at.a1(), *note, k.gone))).collect()
}

fn notes(s: &Session) -> Vec<String> {
    wb(s).sheets[0].comments.keys().map(CellRef::a1).collect()
}

/// Ada deletes notes while Ben changes one of them: at the same moment, while she is not connected, and
/// when the connection breaks before the answer. The changed one stays, and she hears it once.
#[test]
fn note_and_comment_a_delete_leaves_what_ben_changed() {
    for id in ["review.deleteComment", "edit.clearAll", "edit.clearComments"] {
        for how in ["same moment", "not connected", "answer lost"] {
            let mut server = Server::new();
            for at in ["B2", "B3"] {
                server.ben("review.newNote", json!({"cell": at, "text": "old"}));
            }
            let mut a = Ada::join(&server);
            let mut out = a.run(id, json!({"range": "B2:B3"}), how != "not connected");
            assert!(notes(&a.s).is_empty());
            let theirs = server.ben("review.newNote", json!({"cell": "B3", "text": "Ben's", "was": "old"}));
            if how == "same moment" {
                let h = a.q.applied(&mut a.s, server.seq, false, 0, &theirs);
                assert!(h.kept.is_empty(), "not told before the server has it");
            } else if how == "not connected" {
                out = rejoin(&mut a, &server, &Done::default()).send;
            }
            let ToServer::Change { cseq, change, .. } = out.remove(0) else { panic!("a change") };
            crate::apply(&mut server.s, &change).unwrap();
            server.seq += 1;
            let told =
                if how == "answer lost" { rejoin(&mut a, &server, &took(cseq)) } else { a.q.applied(&mut a.s, server.seq, true, cseq, &change) };
            assert_eq!(left(&told), [("B3".to_string(), true, 1)], "{id}, {how}");
            assert_eq!((notes(&server.s), notes(&a.s)), (vec!["B3".into()], vec!["B3".to_string()]), "{id}, {how}");
            // Ben's own delete tells Ada nothing.
            let gone = server.ben("review.deleteComment", json!({"cell": "B3"}));
            assert!(a.q.applied(&mut a.s, server.seq, false, 0, &gone).kept.is_empty() && notes(&a.s).is_empty());
        }
    }
}

/// A page that doesn't say what the person saw deletes nothing.
#[test]
fn note_and_comment_a_delete_that_says_nothing_is_refused() {
    let mut server = Server::new();
    for id in gridcraft_engine::COMMENT_DELETES {
        server.ben("review.newNote", json!({"cell": "B2", "text": "Ben's", "was": "Ben's"}));
        let mut change = Ada::join(&server).run(id, json!({"range": "B2"}), true);
        let ToServer::Change { change: Change::Cmd { ref mut params, .. }, .. } = change[0] else { panic!("a command") };
        params.as_object_mut().unwrap().remove("seen").expect("it says it");
        let ToServer::Change { change, .. } = change.remove(0) else { panic!("a change") };
        assert_eq!(crate::apply(&mut server.s, &change), Err(crate::NOT_SEEN.into()));
        assert_eq!(notes(&server.s), ["B2"], "{id}");
    }
}

/// `cols` as the grid's drag names them.
fn drag(s: &mut Session, id: &str, lines: &str, size: u32) -> SyncStep {
    let mut st = step(s, "home.columnWidth", json!({"range": "B1", "width": size}));
    st.id = id.into();
    st.params = json!({ "cols": lines, "width": size });
    st
}

#[test]
fn queue_sends_a_drag_as_one_change_when_the_button_is_up() {
    let mut s = session();
    let mut q = Queue::default();
    let doc = s.active().unwrap().uid;
    let start = wb(&s);
    for w in [20, 21] {
        let st = drag(&mut s, "home.columnWidth", "B", w);
        assert!(q.merge_resizes(vec![st], doc, true).is_empty(), "held while the button is down");
    }
    assert!(q.is_empty() && q.unsaved());
    let out = q.merge_resizes(Vec::new(), doc, false);
    assert_eq!(out.len(), 1);
    let (st, base) = &out[0];
    assert!(Arc::ptr_eq(&st.before, &start) && Arc::ptr_eq(&st.after, &wb(&s)));
    assert_eq!((st.params["width"].as_u64(), *base), (Some(21), 0));
    assert!(!q.unsaved());
    // Another column, a row, or anything else done ends the one before it, in order.
    let steps = vec![
        drag(&mut s, "home.columnWidth", "B", 30),
        drag(&mut s, "home.columnWidth", "C", 31),
        drag(&mut s, "home.rowHeight", "C", 32),
        step(&mut s, "cell.set", typed("B1", "one")),
        drag(&mut s, "home.columnWidth", "B", 33),
    ];
    let out = q.merge_resizes(steps, doc, true);
    let ids: Vec<_> = out.iter().map(|(st, _)| (st.id.as_str(), st.params["width"].as_u64())).collect();
    assert_eq!(ids, [("home.columnWidth", Some(30)), ("home.columnWidth", Some(31)), ("home.rowHeight", Some(32)), ("cell.set", None)]);
    assert!(q.unsaved(), "the last drag still goes");
}

#[test]
fn queue_an_old_paste_is_not_put_over_a_newer_copy() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    a.paste(false);
    a.run("cell.set", typed("B1", "typed"), false);
    server.ben("cell.set", typed("C1", "ben"));
    let h = a.q.welcome(&mut a.s, server.seq, server.copy(), &Done::default());
    assert_eq!(cell(&a.s, "B1"), "typed", "typing still goes on top");
    assert_eq!(cell(&a.s, "C1"), "ben", "his work stays on her screen");
    assert!(sent(&h.send).iter().all(|(_, base, whole)| !whole || *base == 10), "sent, if at all, with the revision it was made on");
}

// ---------------------------------------------------------------- card 401 S2b: once only

/// The server took everything up to this number.
fn took(upto: u64) -> Done {
    Done { upto, ..Done::default() }
}

fn rejoin(a: &mut Ada, server: &Server, done: &Done) -> Heard {
    a.q.welcome(&mut a.s, server.seq, server.copy(), done)
}

#[test]
fn queue_once_a_change_whose_answer_was_lost_is_not_sent_again() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    let row = a.run("home.insertRows", json!({"rows": "1:1"}), true);
    server.take(&row[0]);
    // Offline: a second one, never sent.
    assert!(a.run("cell.set", typed("B1", "later"), false).is_empty());
    let h = rejoin(&mut a, &server, &took(1));
    assert_eq!(sent(&h.send), [(3, 11, false)], "only what the server never got");
    assert!(h.unsure.is_none() && h.refused.is_none());
    assert_eq!(["A1", "A2", "A3", "B1"].map(|c| cell(&a.s, c)), ["", "x", "", "later"], "one row put in");
    let answer = server.take(&h.send[0]);
    a.confirmed(12, answer);
    assert!(a.q.is_empty() && !a.q.differs(&a.s, 12, &fingerprint(&wb(&server.s))));
}

#[test]
fn queue_once_a_refusal_that_was_lost_is_said_on_joining() {
    let mut server = Server::new();
    let mut a = Ada::join(&server);
    a.paste(true);
    a.run("cell.set", typed("A1", "over x"), true);
    a.run("cell.set", typed("B1", "adds"), false);
    a.run("cell.set", typed("B2", "hers"), false);
    // Empty when she typed; Ben's by now. Judged on the copy that is there now.
    server.ben("cell.set", typed("B2", "ben's"));
    let done = Done { upto: 2, unsure_to: 0, refused: vec![(1, LATE.into()), (2, LATE.into())] };
    let h = rejoin(&mut a, &server, &done);
    let (undone, why) = h.refused.expect("said");
    let named = "\nNot put in: A1 (\u{201c}over x\u{201d})\nNot put in: B2 (\u{201c}hers\u{201d})";
    assert_eq!(undone.text(&why, false).unwrap(), format!("{LATE} Some of what you did right after it was not done either.{named}"));
    assert_eq!(sent(&h.send), [(5, 11, false)]);
    assert_eq!(["A1", "B1", "B2", "D4"].map(|c| cell(&a.s, c)), ["x", "adds", "ben's", ""]);
}

#[test]
fn queue_once_a_refused_typed_value_that_was_lost_takes_along_what_followed() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "no"), true);
    a.run("cell.set", typed("A1", "over x"), false);
    a.run("cell.set", typed("B2", "adds"), false);
    let h = rejoin(&mut a, &server, &Done { upto: 1, unsure_to: 0, refused: vec![(1, "why".into())] });
    let (undone, why) = h.refused.expect("said");
    let named = "\nNot put in: B1 (\u{201c}no\u{201d})\nNot put in: A1 (\u{201c}over x\u{201d})";
    let text = format!("why Some of what you did right after it was not done either.{named}");
    assert_eq!((undone.text(&why, false), undone.draft), (Some(text), None));
    assert_eq!(sent(&h.send), [(5, 10, false)]);
    assert_eq!(["A1", "B1", "B2"].map(|c| cell(&a.s, c)), ["x", "", "adds"]);
}

/// The server can't tell about this tab up to this number.
fn forgot(upto: u64) -> Done {
    Done { upto, unsure_to: upto, refused: Vec::new() }
}

/// The server forgot this tab: what went out may be in the file, so it is not sent again and that
/// is said. What was typed offline never left: it always goes, with a number above what the server
/// can't tell about, so that a second lost connection does not make it unsure either.
#[test]
fn queue_once_only_what_was_sent_can_be_unsure() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "offline"), false);
    let h = rejoin(&mut a, &server, &forgot(1000));
    assert!(h.unsure.is_none());
    assert_eq!(sent(&h.send), [(1001, 10, false)]);
    // Now it has gone out, and the connection ends before the answer. The file is as it was.
    a.q.closed(1006);
    a.run("cell.set", typed("B2", "offline too"), false);
    let h = rejoin(&mut a, &server, &forgot(1000));
    assert!(h.unsure.is_none(), "{:?}", h.unsure);
    assert_eq!(sent(&h.send), [(1001, 10, false), (1003, 10, false)]);
    // The file was written since, and can't tell: both went out.
    a.q.closed(1006);
    a.run("cell.set", typed("B3", "offline still"), false);
    let h = rejoin(&mut a, &server, &forgot(5000));
    assert_eq!(
        h.says(None),
        Some((
            "Please check your last changes",
            "The connection was lost, and we can't tell whether these arrived. Look at them and type again what is missing: B1 (\u{201c}offline\u{201d}), B2 (\u{201c}offline too\u{201d}).".to_string()
        ))
    );
    assert!(h.refused.is_none() && h.draft.is_none());
    assert_eq!(sent(&h.send), [(5001, 10, false)]);
    assert_eq!(["B1", "B2", "B3"].map(|c| cell(&a.s, c)), ["", "", "offline still"]);
}

/// Whether a row was put in isn't known: what was typed after it may mean another row.
#[test]
fn queue_once_typing_after_an_unsure_move_is_given_up() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("home.insertRows", json!({"rows": "1:1"}), true);
    a.run("cell.set", typed("B5", "where"), false);
    a.run("cell.set", typed("B5", "where now"), false);
    a.run("cell.set", typed("C6", "and here"), false);
    a.run("home.deleteRows", json!({"rows": "9:9"}), false);
    let h = rejoin(&mut a, &server, &forgot(1));
    assert!(h.send.is_empty() && a.q.is_empty());
    assert_eq!(h.draft, Some(true), "the cell being typed in may be another one too");
    let first = "The connection was lost, and we can't tell whether your last change arrived. This is the file as it is now: look at it and do the change again if it is missing.";
    let after = " What you typed after that was not put in, because it could have landed in the wrong cell. Please type it again: B5 (\u{201c}where now\u{201d}), C6 (\u{201c}and here\u{201d}). One other change you made after that was not done either.";
    assert_eq!(h.unsure.as_deref(), Some(format!("{first}{after}").as_str()));
    // The cell she was typing in had to be closed: never without a word.
    let (_, text) = h.says(Some(("D7", "half"))).unwrap();
    assert_eq!(
        text,
        format!(
            "{first}{after}\n\nThe cell you were typing in was closed, and this was not put in: D7 (\u{201c}half\u{201d}). Please type it again."
        )
    );
    assert_eq!(cell(&a.s, "B5"), "");
}

#[test]
fn queue_once_every_unsure_cell_is_named_and_the_rest_counted() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    let long = "0123456789".repeat(7);
    a.run("cell.set", typed("A1", ""), true);
    a.run("cell.set", typed("B1", &long), true);
    a.paste(true);
    for row in 2..=20 {
        a.run("cell.set", typed(&format!("C{row}"), &row.to_string()), true);
    }
    let text = |a: &mut Ada, upto| rejoin(a, &server, &forgot(upto)).says(None).unwrap().1;
    let said = text(&mut a, 22);
    assert!(said.contains(&format!("missing: A1 (emptied), B1 (\u{201c}{long}\u{201d}), C2 (\u{201c}2\u{201d}), ")), "{said}");
    assert!(said.contains(" C20 (\u{201c}20\u{201d}). We can't tell about one other change you made then either."), "{said}");
    // Only changes that can't be named.
    a.paste(true);
    a.run("home.insertRows", json!({"rows": "1:1"}), true);
    assert!(text(&mut a, 100).contains("whether your last 2 changes arrived."));
    // A late Calculate now is nobody's loss.
    a.run("formulas.calculateNow", json!({}), true);
    let h = rejoin(&mut a, &server, &forgot(200));
    assert!(h.says(None).is_none() && a.q.is_empty());
    assert!(h.says(Some(("B2", "x"))).unwrap().1.starts_with("The cell you were typing in was closed"));
}

/// The server stopped in good order: every answer was sent, so what waits was not taken, even if
/// the server then can't tell.
#[test]
fn queue_once_after_a_goodbye_what_waits_goes_again() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "typed at the stop"), true);
    a.q.closed(crate::ALL_ANSWERED);
    let h = rejoin(&mut a, &server, &forgot(1000));
    assert!(h.unsure.is_none());
    assert_eq!(sent(&h.send), [(1001, 10, false)]);
}

/// The server ends a connection the same way before its Welcome (it is stopping, or can't read the
/// file). That says nothing about what went out on the connection before.
#[test]
fn queue_once_a_goodbye_without_a_welcome_says_nothing() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("home.insertRows", json!({"rows": "1:1"}), true);
    a.q.closed(1006);
    a.q.closed(crate::ALL_ANSWERED);
    let h = rejoin(&mut a, &server, &forgot(1000));
    assert!(h.send.is_empty(), "it may be in the file: {:?}", h.send);
    assert!(h.unsure.is_some());
}

/// The numbers go on from what the server knows, never from this tab's clock: also those of a
/// fresh queue (the next file, or this one opened again).
#[test]
fn queue_once_numbers_go_on_from_the_servers() {
    let server = Server::new();
    let mut a = Ada { s: session(), q: Queue::default() };
    a.run("cell.set", typed("B1", "1"), false);
    assert_eq!(sent(&rejoin(&mut a, &server, &forgot(5000)).send), [(5001, 10, false)]);
    assert_eq!(sent(&a.run("cell.set", typed("B1", "2"), true))[0].0, 5002);
    // Never one that was used, whatever the server knows.
    a.q.closed(1006);
    a.run("cell.set", typed("B1", "3"), false);
    assert_eq!(sent(&rejoin(&mut a, &server, &took(5001)).send), [(5002, 10, false), (5004, 10, false)]);
}

/// An undo between two pastes, none of them taken before the server stopped: which of them it came after is still known when
/// they have new numbers.
#[test]
fn queue_once_new_numbers_keep_the_place_of_an_undo() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.paste(true);
    a.run("edit.undo", json!({}), true);
    quietly(&mut a.s, "edit.copy", json!({"range": "A1"}));
    a.run("edit.paste", json!({"at": "D6"}), true);
    a.q.closed(crate::ALL_ANSWERED);
    let h = rejoin(&mut a, &server, &took(50));
    assert!(matches!(h.send[..], [ToServer::Change { cseq: 51, .. }, ToServer::Undo { cseq: 52, .. }, ToServer::Change { cseq: 53, .. }]));
    assert_eq!(a.refused(53, LATE).as_deref(), Some(LATE), "made after the undo");
    assert!(a.refused(51, LATE).unwrap().ends_with(" What you did right after it was not done either."));
}

/// The server waits for a change as a finished state; the tab must say when none will come.
#[test]
fn queue_once_a_change_given_up_is_said_to_the_server() {
    let server = Server::new();
    let mut a = Ada::join(&server);
    a.run("cell.set", typed("B1", "big"), true);
    let h = a.q.need_state(1);
    assert!(matches!(a.q.too_big(&h.send[0]), Some(ToServer::Dropped { cseq: 1 })), "too big as whole sheets");
    a.q.drop_too_big(&mut a.s).unwrap();
    assert!(matches!(a.q.need_state(1).send[..], [ToServer::Dropped { cseq: 1 }]), "not here any more");
    assert!(a.q.too_big(&ToServer::Resync).is_none());
}

/// Card 518: a new spreadsheet, not joined yet, with a row put in above "x"; then it is saved whole, as its page is left.
fn saved_before_joining() -> (Ada, Arc<Workbook>) {
    let mut a = Ada { s: session(), q: Queue::default() };
    a.run("cell.set", typed("A1", "x"), false);
    a.run("home.insertRows", json!({"rows": "1:1"}), false);
    let sent = wb(&a.s);
    (a, sent)
}

/// The tab joins the file that was saved as `file`: it has that version, and what waits goes out.
fn joins_saved(a: &mut Ada, file: &Arc<Workbook>) -> Server {
    let mut server = Server { s: session(), seq: 10 };
    crate::restore_workbook(&mut server.s, file);
    a.q.opened_at(10);
    let h = a.q.welcome(&mut a.s, 10, file.clone(), &Done::default());
    for m in &h.send {
        let ToServer::Change { change, .. } = m else { panic!("not a change: {m:?}") };
        crate::apply(&mut server.s, change).unwrap();
    }
    server
}

#[test]
fn queue_saved_whole_is_not_sent_again() {
    let (mut a, sent) = saved_before_joining();
    a.q.saved_whole(&a.s, &sent);
    assert!(!a.q.unsaved(), "all of it is in the file");
    let server = joins_saved(&mut a, &sent);
    assert_eq!([cell(&server.s, "A2"), cell(&server.s, "A3")], ["x", ""], "one row, not two");
    assert_eq!([cell(&a.s, "A2"), cell(&a.s, "A3")], ["x", ""]);
}

#[test]
fn queue_saved_whole_keeps_what_was_done_after_it() {
    let (mut a, sent) = saved_before_joining();
    a.run("cell.set", typed("B1", "later"), false);
    a.run("cell.set", typed("B2", "and later"), false);
    a.q.saved_whole(&a.s, &sent);
    assert_eq!(a.waits(), [3, 4]);
    let server = joins_saved(&mut a, &sent);
    for s in [&server.s, &a.s] {
        assert_eq!([cell(s, "A2"), cell(s, "A3"), cell(s, "B1"), cell(s, "B2")], ["x", "", "later", "and later"]);
    }
}

/// The spreadsheet as this tab opened it, with "x" in A1, and "mine" typed in B1 before it ever joined.
fn typed_before_joining() -> (Ada, Arc<Workbook>) {
    let mut a = Ada { s: session(), q: Queue::default() };
    step(&mut a.s, "cell.set", typed("A1", "x"));
    let opened = wb(&a.s);
    a.run("cell.set", typed("B1", "mine"), false);
    (a, opened)
}

/// `file` after somebody else typed in it.
fn changed_by_ben(file: &Arc<Workbook>) -> Arc<Workbook> {
    let mut ben = session();
    crate::restore_workbook(&mut ben, file);
    step(&mut ben, "cell.set", typed("C1", "ben"));
    wb(&ben)
}

#[test]
fn queue_made_on_the_file_as_it_was_opened() {
    let (mut a, opened) = typed_before_joining();
    assert!(a.q.made_on(&a.s, 10, &opened, None, None), "saved again, with the same in it");
    let h = a.q.welcome(&mut a.s, 10, opened, &Done::default());
    assert!(matches!(h.send[..], [ToServer::Change { base: 10, .. }]), "{:?}", h.send);
    // This tab reads the file a little differently than the server, which gave its fingerprint for the version opened here.
    let (mut a, opened) = typed_before_joining();
    let theirs = changed_by_ben(&opened);
    assert!(a.q.made_on(&a.s, 10, &theirs, Some((10, &fingerprint(&theirs))), None));
    let (mut a, _) = typed_before_joining();
    assert!(!a.q.made_on(&a.s, 11, &theirs, Some((10, &fingerprint(&theirs))), None), "somebody did something since, perhaps a comment");
}

/// Before this the server refused what was typed, and it was only in a message on the screen.
#[test]
fn queue_made_on_another_version_than_the_servers() {
    let (mut a, opened) = typed_before_joining();
    let theirs = changed_by_ben(&opened);
    assert!(!a.q.made_on(&a.s, 10, &theirs, None, None));
    assert!(!a.q.made_on(&a.s, 10, &theirs, Some((10, &fingerprint(&opened))), None), "changed since its fingerprint was given");
    assert!(a.q.unsaved(), "nothing is dropped here");
    assert_eq!([cell(&a.s, "A1"), cell(&a.s, "B1")], ["x", "mine"]);
    // Nothing waits: whatever the server has is taken.
    let mut idle = Ada { s: session(), q: Queue::default() };
    assert!(idle.q.made_on(&idle.s, 10, &theirs, None, None));
}

#[test]
fn queue_made_on_what_was_saved_whole_though_the_answer_was_lost() {
    let (mut a, sent) = saved_before_joining();
    a.run("cell.set", typed("B1", "later"), false);
    assert!(a.q.made_on(&a.s, 10, &sent, None, Some(&sent)));
    let server = joins_saved(&mut a, &sent);
    for s in [&server.s, &a.s] {
        assert_eq!([cell(s, "A2"), cell(s, "A3"), cell(s, "B1")], ["x", "", "later"], "one row, not two");
    }
}

/// The answer was lost, somebody else changed the file after that save, and more was typed here.
#[test]
fn queue_made_on_a_lost_save_that_somebody_else_changed() {
    let (mut a, sent) = saved_before_joining();
    let theirs = changed_by_ben(&sent);
    a.run("cell.set", typed("B1", "later"), false);
    assert!(!a.q.made_on(&a.s, 10, &theirs, None, Some(&sent)));
    assert_eq!([cell(&a.s, "A2"), cell(&a.s, "B1")], ["x", "later"], "all of it goes into the copy");
}

fn comments(s: &Session) -> usize {
    wb(s).sheets.iter().map(|sh| sh.comments.len()).sum()
}

fn comment(at: &str) -> Json {
    json!({"cell": at, "text": "look", "author": "Ada"})
}

/// A comment is not in the fingerprint. The save with it never arrived: the file is still as it was opened, and the comment goes out.
#[test]
fn queue_made_on_a_save_that_never_arrived_keeps_the_comment() {
    let (mut a, opened) = (Ada { s: session(), q: Queue::default() }, wb(&session()));
    a.run("review.newComment", comment("B2"), false);
    let sent = wb(&a.s);
    assert_eq!(fingerprint(&sent), fingerprint(&opened), "or this proves nothing");
    assert!(a.q.made_on(&a.s, 10, &opened, None, Some(&sent)));
    let server = joins_saved(&mut a, &opened);
    assert_eq!([comments(&server.s), comments(&a.s)], [1, 1]);
}

/// The words arrived with a save whose answer was lost, the comment after them was in a save that did not: a copy with both.
#[test]
fn queue_made_on_an_earlier_save_than_the_last_goes_into_a_copy() {
    let (mut a, words) = saved_before_joining();
    a.run("review.newComment", comment("B2"), false);
    let sent = wb(&a.s);
    assert!(!a.q.made_on(&a.s, 10, &words, None, Some(&sent)));
    assert!(a.q.unsaved() && comments(&a.s) == 1, "nothing is dropped here");
}

/// Somebody else's comment on the file as it was opened: made on another file all the same.
#[test]
fn queue_made_on_a_file_with_a_comment_since() {
    let (mut a, opened) = typed_before_joining();
    let mut ben = session();
    crate::restore_workbook(&mut ben, &opened);
    step(&mut ben, "review.newComment", comment("C1"));
    assert!(!a.q.made_on(&a.s, 10, &wb(&ben), None, None));
}

/// The file as the server reads it back from what was sent is what was sent.
#[test]
fn queue_made_on_what_was_saved_whole_as_the_server_reads_it() {
    let (mut a, _) = saved_before_joining();
    a.run("cell.set", typed("C3", "=1+2"), false);
    a.run("review.newComment", comment("B2"), false);
    let sent = wb(&a.s);
    a.run("cell.set", typed("B1", "later"), false);
    let bytes = gridcraft_engine::io::save_bytes(&sent, "t.xlsx").unwrap();
    let file = workbook_from_json(&workbook_json(&gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap().0), None).unwrap();
    assert!(a.q.made_on(&a.s, 10, &file, None, Some(&sent)));
    assert_eq!(a.waits(), [5], "only what came after the save");
}

/// `wb` as a tab opens it from the file it was saved in.
fn from_file(wb: &Workbook) -> Workbook {
    let bytes = gridcraft_engine::io::save_bytes(wb, "t.xlsx").unwrap();
    gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap().0
}

/// The server's copy as a tab that has `ours` gets it when it joins.
fn over_the_wire(server: &Workbook, ours: &Workbook) -> Workbook {
    workbook_from_json(&workbook_json(server), Some(ours)).unwrap()
}

/// Ben has the file open, changed it, and all of it is saved. This tab opens that version and types before it joined. The server
/// sends the workbook Ben worked in, which was never read back from the file: its row is a little lower than the saved one.
#[test]
fn queue_made_on_a_file_a_colleague_has_open() {
    let mut ben = session();
    step(&mut ben, "cell.set", typed("A1", "x"));
    step(&mut ben, "cell.set", typed("A3", "=SUM(1, 2)*2"));
    step(&mut ben, "home.bold", json!({"range": "A1:B1"}));
    step(&mut ben, "home.fillColor", json!({"range": "B2:C2", "color": "#FFCC00"}));
    step(&mut ben, "review.newComment", comment("B2"));
    let mut room = (*wb(&ben)).clone();
    let row = room.sheet_mut(0).unwrap().rows.entry(0).or_default();
    (row.size, row.custom) = (Some(33.33), true);
    let opened = Arc::new(from_file(&room));
    let joins = |server: &Workbook| {
        let mut a = Ada { s: session(), q: Queue::default() };
        crate::restore_workbook(&mut a.s, &opened);
        a.run("cell.set", typed("D1", "mine"), false);
        a.q.made_on(&a.s, 10, &over_the_wire(server, &opened), None, None)
    };
    assert!(!crate::same_content(&opened, &over_the_wire(&room, &opened)), "or this doesn't show that reading back counts");
    assert!(joins(&room), "nobody did anything since: no copy");
    // Ben did something after that save.
    for (id, params) in [("cell.set", typed("A1", "y")), ("cell.set", typed("C1", "ben")), ("review.newComment", comment("C1"))] {
        let mut ben = session();
        crate::restore_workbook(&mut ben, &Arc::new(room.clone()));
        step(&mut ben, id, params);
        assert!(!joins(&wb(&ben)), "{id}");
    }
}

/// Reading a big file back takes seconds: not when the two are the same at once, and not when somebody typed something else.
#[test]
fn queue_same_file_reads_back_only_when_it_can_help() {
    let mut s = session();
    step(&mut s, "cell.set", typed("A1", "x"));
    let ours = wb(&s);
    let read_back = |server: &Workbook| {
        let back = Default::default();
        let same = crate::same_file(&ours, &over_the_wire(server, &ours), &back);
        (same, back.get().is_some())
    };
    assert_eq!(read_back(&ours), (true, false), "the same");
    for (at, text) in [("A1", "y"), ("A1", "=1+2"), ("C1", "ben")] {
        let mut ben = session();
        crate::restore_workbook(&mut ben, &ours);
        step(&mut ben, "cell.set", typed(at, text));
        assert_eq!(read_back(&wb(&ben)), (false, false), "{at} {text}");
    }
    let mut room = (*ours).clone();
    let row = room.sheet_mut(0).unwrap().rows.entry(0).or_default();
    (row.size, row.custom) = (Some(33.33), true);
    assert!(read_back(&room).1, "a row's height can be settled by a save");
}

/// What a workbook doesn't have after a trip over the wire (the lookup of its styles, parsed formulas, macros in place) is no
/// difference; another style or macro is.
#[test]
fn queue_same_content_after_a_trip_over_the_wire() {
    let mut s = session();
    step(&mut s, "cell.set", typed("A1", "=SUM(1, 2)*2"));
    step(&mut s, "home.bold", json!({"range": "A1:B1"}));
    let mut ours = (*wb(&s)).clone();
    let named = |name: &str| vec![gridcraft_engine::model::Macro { name: name.into(), ..Default::default() }];
    ours.macros = named("Tidy").into();
    let same = |server: &Workbook| {
        let file = over_the_wire(server, &ours);
        assert_eq!(crate::same_content(&ours, &file), crate::same_content(&file, &ours));
        crate::same_file(&ours, &file, &Default::default())
    };
    assert!(crate::same_content(&ours, &over_the_wire(&ours, &ours)) && same(&ours));
    let mut other = ours.clone();
    other.macros = named("Other").into();
    assert!(!same(&other), "another macro");
    crate::restore_workbook(&mut s, &Arc::new(ours.clone()));
    step(&mut s, "home.fillColor", json!({"range": "A1:B1", "color": "#FFCC00"}));
    assert!(!same(&wb(&s)), "another style");
}

/// The comment was undone while the save with it was on its way: the file must lose it too, though its fingerprint says nothing.
#[test]
fn queue_saved_whole_then_an_undone_comment_leaves_the_file() {
    let mut a = Ada { s: session(), q: Queue::default() };
    a.run("cell.set", typed("A1", "x"), false);
    a.run("review.newComment", comment("B2"), false);
    let sent = wb(&a.s);
    a.run("edit.undo", json!({}), false);
    assert_eq!(comments(&a.s), 0);
    a.q.saved_whole(&a.s, &sent);
    let server = joins_saved(&mut a, &sent);
    assert_eq!([comments(&server.s), comments(&a.s)], [0, 0]);
}

/// What `same_content` tells apart, and what it lets differ.
#[test]
fn queue_same_content_covers_what_the_fingerprint_leaves_out() {
    let mut s = session();
    step(&mut s, "cell.set", typed("A1", "=1+2"));
    let was = wb(&s);
    let with = |f: &dyn Fn(&mut Workbook)| {
        let mut wb = (*was).clone();
        f(&mut wb);
        wb
    };
    let sheet = |f: &dyn Fn(&mut gridcraft_engine::model::Sheet)| with(&|wb| f(wb.sheet_mut(0).unwrap()));
    let differ = [
        ("freeze", sheet(&|sh| sh.freeze = Some((1, 0)))),
        ("gridlines", sheet(&|sh| sh.show_gridlines = !sh.show_gridlines)),
        ("title", with(&|wb| wb.props.title = "other".into())),
    ];
    for (what, other) in &differ {
        assert_eq!(fingerprint(&was), fingerprint(other), "{what}: or this proves nothing");
        assert!(!crate::same_content(&was, other) && !crate::same_content(other, &was), "{what}");
    }
    let mut other = session();
    crate::restore_workbook(&mut other, &was);
    step(&mut other, "cell.set", typed("C3", "y"));
    assert!(!crate::same_content(&was, &wb(&other)));
    let at = CellRef::new(4, 4);
    let selected = sheet(&|sh| (sh.view_active, sh.view_top_left) = (at, at));
    let result = sheet(&|sh| {
        let mut cell = sh.cells.get(CellRef::new(0, 0)).unwrap().clone();
        cell.value = gridcraft_engine::core::Value::Number(9.0);
        sh.cells.set(CellRef::new(0, 0), cell);
    });
    assert!(crate::same_content(&was, &selected) && crate::same_content(&was, &result), "a selection, a formula's result");
}

/// An undo while the save was on its way took back what is in the file by now: the file must lose it too.
#[test]
fn queue_saved_whole_then_an_undo_is_done_in_the_file() {
    let (mut a, sent) = saved_before_joining();
    a.run("edit.undo", json!({}), false);
    a.run("cell.set", typed("B1", "later"), false);
    a.q.saved_whole(&a.s, &sent);
    let server = joins_saved(&mut a, &sent);
    for s in [&server.s, &a.s] {
        assert_eq!([cell(s, "A1"), cell(s, "A2"), cell(s, "B1")], ["x", "", "later"]);
    }
}
