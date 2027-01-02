//! Card 680: "Save my text as a copy". The page against a stand-in server that holds the old notebook and the copies, where
//! each call is done, refused, or loses its answer.

use std::collections::{BTreeMap, VecDeque};

use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::book::{BIN_FIELDS, Notebook, State};
use super::clicks_tests::{draw, drawn, press};
use super::keep_copy::{Ask, Call, KEEP, KEEPING, may_keep};
use super::state::{Closing, Editor, Leave, Notes, Response, ShelfRow, Todo};
use super::unsaved_tests::{NOT_YOURS, Server, answer, delete, page, type_in, undo};

/// What becomes of a call about the copy.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Fine,
    /// It never arrives.
    Away,
    /// It is done, and the answer is lost.
    Lost,
    Says(u16),
}

struct Host {
    old: Server,
    /// Every save of the old notebook is refused with this.
    refuses: Option<u16>,
    made: BTreeMap<String, Server>,
    /// The id a create's `request` was answered with last.
    asked: BTreeMap<String, String>,
    rows: Vec<Value>,
    /// For the next calls about the copy; then all go well.
    ways: VecDeque<Way>,
    /// What else is answered after each of these calls: "New notebook", a Restore in the Notebook Bin, the list.
    meanwhile: VecDeque<&'static str>,
    /// The calls that were sent.
    calls: Vec<&'static str>,
    count: usize,
}

fn blank() -> Server {
    let (_, mut s) = page();
    s.book = json!({ "format": 1, "notes": [] }).to_string();
    s
}

fn row(id: &str, role: &str, state: &str) -> Value {
    json!({ "id": id, "name": "Work", "role": role, "owner": "", "state": state, "notes": 2 })
}

/// Notes "a" and "b", opened as `role`, in a notebook whose saves are refused with `refuses`.
fn start(role: &str, refuses: u16) -> (Notes, Host) {
    let (mut n, old) = page();
    let book = n.book.clone().unwrap();
    n.reply("list", 200, &json!({ "state": "ok", "rows": [row("f1", role, "ok")] }));
    let as_listed = ShelfRow { role: role.into(), ..n.shelf.rows[0].clone() };
    let mut n = n.next_book(&as_listed);
    answer(&mut n, Response::Opened(book, old.book.clone()));
    let host = Host {
        old,
        refuses: Some(refuses),
        made: BTreeMap::new(),
        asked: BTreeMap::new(),
        rows: vec![row("f1", role, "ok")],
        ways: VecDeque::new(),
        meanwhile: VecDeque::new(),
        calls: vec![],
        count: 0,
    };
    (n, host)
}

impl Host {
    fn serve(&mut self, call: &Call) -> (u16, String, Value) {
        let missing = (404, String::new(), json!({ "error": NOT_YOURS }));
        match call {
            Call::List => (200, String::new(), json!({ "state": "ok", "rows": self.rows })),
            Call::Create { name, request } => {
                let there = self.asked.get(request).filter(|id| self.made.contains_key(*id)).cloned();
                let id = there.unwrap_or_else(|| {
                    self.count += 1;
                    format!("c{}", self.count)
                });
                self.made.entry(id.clone()).or_insert_with(blank);
                self.asked.insert(request.clone(), id.clone());
                (201, String::new(), json!({ "id": id, "name": name }))
            }
            Call::Read(id) => match self.made.get(id) {
                Some(s) => (200, s.book.clone(), serde_json::from_str(&s.book).unwrap()),
                None => missing,
            },
            Call::Save { id, version, bytes } => match self.made.get_mut(id).map(|s| s.put(version, bytes.clone())) {
                Some(Response::Saved(etag)) => (200, String::new(), json!({ "etag": etag })),
                Some(_) => (409, String::new(), json!({ "error": "A newer version was saved" })),
                None => missing,
            },
        }
    }

    /// The copy's notes that aren't in its Bin.
    fn texts(&self) -> Vec<String> {
        let all = self.made.values().flat_map(Server::notes);
        let mut texts: Vec<String> = all.filter(|n| n["state"] != "binned").map(|n| n["text"].as_str().unwrap().to_string()).collect();
        texts.sort();
        texts
    }

    fn binned(&self) -> Vec<Value> {
        self.made.values().flat_map(Server::notes).filter(|n| n["state"] == "binned").collect()
    }
}

fn answer_to(h: &mut Host, ask: &Ask) -> Response {
    h.calls.push(match ask.call {
        Call::List => "list",
        Call::Create { .. } => "create",
        Call::Read(_) => "read",
        Call::Save { .. } => "save",
    });
    let way = h.ways.pop_front().unwrap_or(Way::Fine);
    let (status, version, v) = match way {
        Way::Away => (0, String::new(), Value::Null),
        Way::Says(status) => (status, String::new(), json!({ "error": format!("no ({status})") })),
        Way::Fine => h.serve(&ask.call),
        Way::Lost => {
            h.serve(&ask.call);
            (0, String::new(), Value::Null)
        }
    };
    ask.answer(status, version, v.to_string().into_bytes())
}

/// One frame for the old notebook. What was sent.
fn frame(n: &mut Notes, h: &mut Host, now: f64) -> &'static str {
    let version = n.version.clone();
    let (what, a) = match n.sends_now(now) {
        (Some(op), _) => (op.what, h.old.op(&op)),
        (_, Some(bytes)) => match h.refuses {
            Some(status) => ("save", Response::refused(status, "That notebook is too big.".into(), true)),
            None => ("save", h.old.put(&version, bytes)),
        },
        _ => return "",
    };
    answer(n, a);
    what
}

/// Everything the page sends for the old notebook in a minute.
fn settle(n: &mut Notes, h: &mut Host) -> Vec<&'static str> {
    (1000..1060).map(|now| frame(n, h, now.into())).filter(|w| !w.is_empty()).collect()
}

/// An answer about another notebook, "r1", and what `app.rs` does with what it asks for.
fn other_answer(n: &mut Notes, h: &mut Host, what: &'static str) {
    let v = match what {
        "list" => json!({ "state": "ok", "rows": h.rows }),
        "" => return,
        _ => {
            if !h.rows.iter().any(|r| r["id"] == "r1") {
                h.rows.push(row("r1", "owner", "ok"));
            }
            json!({ "id": "r1" })
        }
    };
    answer(n, Response::Reply(what, 200, v));
    for todo in std::mem::take(&mut n.todo) {
        if let Todo::Open(id) = todo {
            n.pending_open = n.shelf.row(&id).cloned();
        }
    }
}

/// The button, until the run ends: the copy's row if the page opens it.
fn run(n: &mut Notes, h: &mut Host) -> Option<ShelfRow> {
    assert!(n.can_keep(), "the button is there: {:?}", n.problem());
    n.copy_press();
    for _ in 0..20 {
        let Some(ask) = n.copy_goes() else { break };
        assert!(n.opens_another() && !n.can_keep(), "nothing can be typed, and no second press");
        assert_eq!((n.sends_now(5000.0), n.looks_now(5000.0)), ((None, None), false), "the old notebook is silent");
        let a = answer_to(h, &ask);
        answer(n, a);
        let what = h.meanwhile.pop_front().unwrap_or_default();
        other_answer(n, h, what);
    }
    let row = n.next_open(false);
    assert!(row.as_ref().is_none_or(|r| h.made.contains_key(&r.id)), "the copy, and no other: {row:?}");
    row
}

/// After a run that made no copy: the page is free again, whatever else was asked for.
fn comes_free(n: &mut Notes, h: &mut Host, now: &mut f64) {
    for _ in 0..12 {
        if n.finding {
            other_answer(n, h, "list");
        }
        frame(n, h, *now);
        *now += 1.0;
        assert_eq!(n.next_open(false), None, "the words aren't saved yet");
    }
    assert!(!n.opens_another() && n.unsaved_work() && n.problem().is_some());
}

/// A run that ends without a copy: said, all stays, and nothing goes by itself.
fn fails(n: &mut Notes, h: &mut Host, why: &str) {
    assert_eq!(run(n, h), None);
    assert!(n.problem().is_some_and(|p| p.contains(why)), "{why}: {:?}", n.problem());
    assert!(n.can_keep() && n.unsaved_work() && !n.opens_another(), "both buttons, and leaving asks");
    let sent = h.calls.len();
    assert!(n.copy_goes().is_none() && n.next_open(false).is_none());
    assert_eq!(h.calls.len(), sent);
}

/// The page goes to the copy, as `app.rs` does it.
fn opens(n: &mut Notes, h: &Host, row: &ShelfRow) -> Notes {
    let mut next = n.next_book(row);
    assert!(!next.todo.iter().any(|t| matches!(t, Todo::Open(_))) && next.next_open(false).is_none(), "it stays open");
    let s = &h.made[&row.id];
    next.take_answers(vec![(row.id.clone(), Response::Opened(Notebook::parse(s.book.as_bytes()).unwrap(), s.book.clone()))]);
    next
}

#[test]
fn notes_save_copy_a_refused_save_goes_into_a_new_notebook() {
    for status in [400, 413, 404] {
        let (mut n, mut h) = start("owner", status);
        assert!(!n.can_keep(), "nothing is wrong");
        type_in(&mut n, "a", "milk and bread");
        assert_eq!(settle(&mut n, &mut h), ["save"]);
        let row = run(&mut n, &mut h).expect("the copy");
        assert_eq!(h.calls, ["create", "read", "save", "read"], "proved by a read");
        assert_eq!(h.texts(), ["milk and bread"], "the note that is in the old notebook isn't copied");
        assert_eq!((row.name.as_str(), row.role.as_str(), row.shared_with), ("Work (conflicted copy)", "owner", 0));
        // It isn't in the list this page holds, and the page opens it.
        let n = opens(&mut n, &h, &row);
        assert!(n.can_edit() && n.is_owner() && n.shelf.row(&row.id).is_some());
        assert_eq!(n.said.as_deref(), Some("What you typed is saved as “Work (conflicted copy)”, open now."));
        assert!(!n.unsaved_work() && n.problem().is_none());
    }
}

#[test]
fn notes_save_copy_a_lost_answer_never_makes_two() {
    for lost in 0..4 {
        for way in [Way::Lost, Way::Away, Way::Says(500)] {
            let (mut n, mut h) = start("owner", 413);
            type_in(&mut n, "a", "one");
            type_in(&mut n, "b", "two");
            settle(&mut n, &mut h);
            h.ways = std::iter::repeat_n(Way::Fine, lost).chain([way]).collect();
            fails(&mut n, &mut h, "A copy couldn't be made");
            assert!(run(&mut n, &mut h).is_some());
            assert_eq!((h.made.len(), h.texts()), (1, vec!["one".to_string(), "two".into()]), "call {lost}, {way:?}");
        }
    }
}

#[test]
fn notes_save_copy_typing_on_after_a_lost_save_is_one_note_with_the_last_words() {
    let (mut n, mut h) = start("owner", 413);
    for words in ["one", "one two", "one two three"] {
        type_in(&mut n, "a", words);
        settle(&mut n, &mut h);
        let known = !h.made.is_empty();
        h.ways = [Way::Fine].into_iter().chain((!known).then_some(Way::Fine)).chain([Way::Lost]).collect();
        fails(&mut n, &mut h, "can't be reached");
        assert_eq!(h.texts(), [words], "it arrived, and there is no older one beside it");
    }
    type_in(&mut n, "a", "the last");
    settle(&mut n, &mut h);
    assert!(run(&mut n, &mut h).is_some());
    assert_eq!((h.made.len(), h.texts()), (1, vec!["the last".to_string()]));
}

/// The server keeps a note in the Bin as it is, whatever a save says, and answers 200 all the same.
#[test]
fn notes_save_copy_words_for_a_note_in_the_copys_bin_get_in_as_a_new_note() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    delete(&mut n, "a");
    settle(&mut n, &mut h);
    h.ways = [Way::Fine, Way::Fine, Way::Lost].into();
    fails(&mut n, &mut h, "can't be reached");
    assert_eq!((h.texts().len(), h.binned().len()), (0, 1));
    undo(&mut n, "a");
    type_in(&mut n, "a", "one two");
    settle(&mut n, &mut h);
    assert!(run(&mut n, &mut h).is_some());
    assert_eq!(h.texts(), ["one two"]);
}

#[test]
fn notes_save_copy_two_notes_that_say_the_same_are_both_there() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "same");
    type_in(&mut n, "b", "same");
    for x in &mut n.book.as_mut().unwrap().notes {
        x.title.clear();
    }
    settle(&mut n, &mut h);
    assert!(run(&mut n, &mut h).is_some());
    assert_eq!(h.texts(), ["same", "same"]);
}

/// Puts the cursor in note `id` and types `more` at its end.
fn type_open(n: &mut Notes, id: &str, more: &str) {
    let note = n.book.as_ref().unwrap().get(id).cloned().unwrap();
    n.editor.get_or_insert_with(|| Editor::of(&note)).text.push_str(more);
}

#[test]
fn notes_save_copy_the_open_note_and_the_box_go_along() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    h.ways = [Way::Away].into();
    fails(&mut n, &mut h, "can't be reached");
    type_open(&mut n, "b", " eggs");
    assert!(run(&mut n, &mut h).is_some());
    assert_eq!(h.texts(), ["one", "six eggs"]);

    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    super::box_tests::type_box(&mut n, "from the box");
    assert!(run(&mut n, &mut h).is_some());
    assert_eq!(h.texts(), ["from the box", "one"]);
}

#[test]
fn notes_save_copy_a_letter_during_the_run_stays_on_the_page() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    assert!(n.can_keep());
    n.copy_press();
    while let Some(ask) = n.copy_goes() {
        let a = answer_to(&mut h, &ask);
        answer(&mut n, a);
    }
    type_open(&mut n, "a", "!");
    assert_eq!(n.take_copy(), None, "the page doesn't leave it behind");
    assert!(n.problem().is_some_and(|p| p.starts_with("Your last words aren't in the copy yet")), "{:?}", n.problem());
    assert!(n.can_keep() && n.unsaved_work());
    assert!(run(&mut n, &mut h).is_some());
    assert_eq!((h.made.len(), h.texts()), (1, vec!["one!".to_string()]));
}

#[test]
fn notes_save_copy_a_refused_copy_says_why_and_waits_for_the_next_press() {
    for (before, status) in [(0, 413), (0, 500), (1, 500), (2, 413), (2, 409), (3, 502)] {
        let (mut n, mut h) = start("owner", 413);
        type_in(&mut n, "a", "one");
        settle(&mut n, &mut h);
        h.ways = std::iter::repeat_n(Way::Fine, before).chain([Way::Says(status)]).collect();
        fails(&mut n, &mut h, &format!("A copy couldn't be made: no ({status})"));
        assert!(run(&mut n, &mut h).is_some());
        assert_eq!(h.texts(), ["one"]);
    }
}

#[test]
fn notes_save_copy_who_gets_the_button() {
    let (owner, edit) = ([400, 404, 409, 413], [400, 409, 413]);
    for status in [0, 400, 401, 403, 404, 409, 413, 422, 428, 500, 502, 503] {
        assert_eq!(may_keep(status, "owner"), owner.contains(&status), "own, {status}");
        assert_eq!(may_keep(status, "edit"), edit.contains(&status), "somebody else's, {status}");
        for role in ["view", "comment", "", "?"] {
            assert!(!may_keep(status, role), "{role:?}, {status}");
        }
        for role in ["owner", "edit", "view", ""] {
            for listed in [true, false] {
                let (mut n, _) = start(role, status);
                n.writable = true;
                type_in(&mut n, "a", "one");
                assert!(n.sends_now(1.0).1.is_some());
                answer(&mut n, Response::refused(status, "no".into(), true));
                if !listed {
                    n.reply("list", 200, &json!({ "state": "ok", "rows": [] }));
                }
                let there = may_keep(status, role) && (listed || may_keep(404, role));
                assert_eq!(n.can_keep(), there, "{role:?}, {status}, in the list: {listed}");
            }
        }
    }
}

#[test]
fn notes_save_copy_the_button_is_on_the_page_only_where_it_is_offered() {
    for (role, status, there) in [("owner", 413, true), ("edit", 413, true), ("edit", 404, false), ("owner", 500, false)] {
        let (mut n, mut h) = start(role, status);
        type_in(&mut n, "a", "one");
        settle(&mut n, &mut h);
        let mut page = draw(n);
        assert_eq!((drawn(&page, "notes:keep"), drawn(&page, "notes:retry")), (there, true), "{role} {status}");
        if there {
            let middle = |words: &str| page.get_by_label_contains(words).rect().center().y;
            assert!((middle("too big") - middle(KEEP)).abs() < 2.0, "one line: {} and {}", middle("too big"), middle(KEEP));
            press(&mut page, "notes:keep");
            // By its words: `drawn` knows the last frame that had a control, and now there is none.
            let on = |words: &str| page.query_by_label(words).is_some();
            assert!(on(KEEPING) && !on(KEEP) && !on("Try again"), "closed meanwhile");
            assert!(page.state_mut().copy_goes().is_some());
        }
    }
}

const ONLY_HERE: &str = "What you typed isn't saved: it is only on this page. Copy it before you leave.";

/// A save or a step that is refused because access is gone: the bar says what that means for the words.
#[test]
fn notes_save_copy_after_access_is_gone_the_bar_says_that_the_words_are_only_here() {
    let cases = [
        ("edit", 404, NOT_YOURS, true, format!("{NOT_YOURS}. {ONLY_HERE}")),
        ("edit", 403, "You can only view this notebook.", true, format!("You can only view this notebook now. {ONLY_HERE}")),
        // Nothing typed is at stake, or a copy can be made, or it passes.
        ("edit", 404, NOT_YOURS, false, NOT_YOURS.into()),
        ("edit", 413, "Too big.", true, "Too big.".into()),
        ("owner", 404, NOT_YOURS, true, NOT_YOURS.into()),
        ("edit", 500, "The disk is full.", true, "The disk is full.".into()),
    ];
    for (role, status, says, typed, bar) in cases {
        let (mut n, mut h) = start(role, status);
        if typed {
            type_in(&mut n, "a", "one");
            assert!(n.sends_now(1.0).1.is_some());
            answer(&mut n, Response::refused(status, says.into(), true));
        } else {
            delete(&mut n, "b");
            h.old.hidden = true;
            assert_eq!(frame(&mut n, &mut h, 1.0), "bin");
        }
        let page = draw(n);
        assert!(page.query_by_label(&bar).is_some(), "{role} {status}, typed: {typed}: {bar}");
    }
}

/// "New notebook", or a Restore in the Notebook Bin, answered during the run: the copy has the words, so it opens; the other
/// one is in the list.
#[test]
fn notes_save_copy_opens_also_when_another_notebook_was_asked_for() {
    for what in ["create", "restore"] {
        for before in 0..4 {
            for listed in [true, false] {
                let all = || std::iter::repeat_n("", before).chain([what]).chain(listed.then_some("list")).collect::<VecDeque<_>>();
                let (mut n, mut h) = start("owner", 413);
                type_in(&mut n, "a", "one");
                settle(&mut n, &mut h);
                h.meanwhile = all();
                let row = run(&mut n, &mut h);
                assert!(row.is_some(), "{what} after call {before}, listed: {listed}");
                let n = opens(&mut n, &h, &row.unwrap());
                assert!(n.said.as_deref().is_some_and(|s| s.starts_with("What you typed is saved as")) && h.texts() == ["one"]);

                let (mut n, mut h) = start("owner", 413);
                type_in(&mut n, "a", "one");
                settle(&mut n, &mut h);
                h.meanwhile = all();
                h.ways = [Way::Fine, Way::Fine, Way::Fine, Way::Away].into();
                assert_eq!(run(&mut n, &mut h), None);
                comes_free(&mut n, &mut h, &mut 5000.0);
                assert!(run(&mut n, &mut h).is_some(), "the next press");
            }
        }
    }
}

/// Said, because the page that opens doesn't show it.
#[test]
fn notes_save_copy_says_what_the_archive_has_to_do_with_it() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    assert!(n.book.as_mut().unwrap().archive("b", "t2"));
    settle(&mut n, &mut h);
    assert!(run(&mut n, &mut h).is_some());
    let said = "What you typed is saved as “Work (conflicted copy)”, open now. Notes you only moved to or from the Archive aren't copied.";
    assert_eq!((n.said.as_deref(), h.texts()), (Some(said), vec!["one".to_string()]));

    for (binned, place) in [(false, "the Archive"), (true, "the Archive and the Bin")] {
        let (mut n, mut h) = start("owner", 413);
        type_in(&mut n, "a", "one");
        assert!(n.book.as_mut().unwrap().archive("a", "t2"));
        if binned {
            type_in(&mut n, "b", "two");
            delete(&mut n, "b");
        }
        settle(&mut n, &mut h);
        assert!(run(&mut n, &mut h).is_some());
        let said = format!("What you typed is in {place} of “Work (conflicted copy)”, open now.");
        assert!(n.said.as_deref().is_some_and(|s| s.starts_with(&said)), "{:?}", n.said);
    }
}

#[test]
fn notes_save_copy_a_shared_notebook_is_asked_for_first() {
    let gone: [(&str, Vec<Value>); 3] =
        [("withdrawn", vec![]), ("view only", vec![row("f1", "view", "ok")]), ("view, file away", vec![row("f1", "view", "unavailable")])];
    for (what, rows) in gone {
        let (mut n, mut h) = start("edit", 413);
        type_in(&mut n, "a", "one");
        settle(&mut n, &mut h);
        h.rows = rows;
        assert_eq!(run(&mut n, &mut h), None);
        assert_eq!((&h.calls[..], h.made.len()), (&["list"][..], 0), "{what}: no notebook is made");
        let first = if what == "withdrawn" { "This notebook isn't available to you any more." } else { "You can only view this notebook now." };
        assert_eq!(n.problem(), Some(first), "{what}");
        assert!(!n.can_keep() && n.unsaved_work() && !n.opens_another(), "{what}");
        let page = draw(n);
        assert!(page.query_by_label(&format!("{first} {ONLY_HERE}")).is_some() && !drawn(&page, "notes:keep"), "{what}");
    }
    // Not known: nothing is decided.
    for (way, rows) in [(Way::Away, vec![]), (Way::Says(500), vec![]), (Way::Fine, vec![row("f1", "edit", "unavailable")])] {
        let (mut n, mut h) = start("edit", 413);
        type_in(&mut n, "a", "one");
        settle(&mut n, &mut h);
        let good = std::mem::replace(&mut h.rows, rows);
        h.ways = [way].into();
        fails(&mut n, &mut h, "A copy couldn't be made");
        assert!(h.made.is_empty());
        h.rows = good;
        assert!(run(&mut n, &mut h).is_some());
        assert_eq!(h.texts(), ["one"]);
    }
}

#[test]
fn notes_save_copy_a_copy_that_was_binned_or_written_in_meanwhile() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    h.ways = [Way::Fine, Way::Fine, Way::Fine, Way::Away].into();
    fails(&mut n, &mut h, "can't be reached");
    h.made.get_mut("c1").unwrap().other(|b| b.notes[0].text = "one, and theirs".into());
    type_in(&mut n, "a", "one two");
    settle(&mut n, &mut h);
    h.ways = [Way::Fine, Way::Fine, Way::Away].into();
    fails(&mut n, &mut h, "can't be reached");
    assert_eq!(h.texts(), ["one two", "one, and theirs"]);
    h.made.clear();
    assert!(run(&mut n, &mut h).is_some_and(|r| r.id == "c2"));
    assert_eq!(h.texts(), ["one two"]);
}

#[test]
fn notes_save_copy_nothing_of_the_old_notebook_goes_to_the_copy() {
    let (mut n, mut h) = start("owner", 413);
    delete(&mut n, "b");
    h.old.hidden = true;
    h.refuses = Some(404);
    assert_eq!(frame(&mut n, &mut h, 1.0), "bin");
    type_in(&mut n, "a", "one");
    let row = run(&mut n, &mut h).expect("the copy");
    let mut n = opens(&mut n, &h, &row);
    assert!(n.said.as_deref().is_some_and(|s| s.ends_with(" Notes you deleted are still in “Work”.")), "{:?}", n.said);
    assert!(n.ops.is_empty() && !n.op_held && !n.unsaved_work() && n.problem().is_none());
    for now in 2000..2100 {
        assert_eq!(n.sends_now(now.into()), (None, None));
    }
    assert!(h.binned().is_empty(), "deleted with the words the old notebook has: not copied");
}

#[test]
fn notes_save_copy_a_waiting_step_of_the_old_notebook_still_goes_after_a_failed_run() {
    let (mut n, mut h) = start("owner", 404);
    delete(&mut n, "b");
    h.old.hidden = true;
    assert_eq!(frame(&mut n, &mut h, 1.0), "bin");
    type_in(&mut n, "a", "one");
    h.ways = [Way::Fine, Way::Away].into();
    assert_eq!(run(&mut n, &mut h), None);
    (h.old.hidden, h.refuses) = (false, None);
    assert_eq!(settle(&mut n, &mut h), ["bin", "save"]);
    assert!(h.old.binned("b") && h.old.text("a").as_deref() == Some("one") && n.problem().is_none());
}

#[test]
fn notes_save_copy_typed_in_and_deleted_is_in_the_copys_bin() {
    let (mut n, mut h) = start("owner", 413);
    let b = &mut n.book.as_mut().unwrap().notes[0];
    b.extra.insert("deleted_by".into(), "Somebody".into());
    type_in(&mut n, "b", "the last words");
    delete(&mut n, "b");
    settle(&mut n, &mut h);
    assert!(run(&mut n, &mut h).is_some());
    let bin = h.binned();
    assert_eq!((h.texts().len(), bin.len(), bin[0]["text"].as_str()), (0, 1, Some("the last words")));
    assert!(bin[0].get("deleted_by").is_none() && BIN_FIELDS.contains(&"deleted_by"));
    assert!(n.said.as_deref().is_some_and(|s| s.starts_with("What you typed is in the Bin of “Work (conflicted copy)”")), "{:?}", n.said);
}

#[test]
fn notes_save_copy_nothing_new_makes_no_notebook() {
    let (mut n, mut h) = start("owner", 413);
    assert!(n.book.as_mut().unwrap().archive("a", "t2"));
    n.dirty = true;
    settle(&mut n, &mut h);
    assert_eq!(run(&mut n, &mut h), None);
    assert_eq!((n.problem(), h.made.len(), n.unsaved_work()), (Some("There is no new text to copy."), 0, true));
}

#[test]
fn notes_save_copy_leaving_during_the_run_asks() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    assert!(n.can_keep());
    n.copy_press();
    let late = n.copy_goes().unwrap();
    assert!(n.hold_leave(&mut Some(Leave::Drive)).is_none() && n.confirm_close.is_some());
    let a = answer_to(&mut h, &late);
    answer(&mut n, a);
    while let Some(ask) = n.copy_goes() {
        let a = answer_to(&mut h, &ask);
        answer(&mut n, a);
    }
    assert_eq!(n.take_copy(), None, "not under the question");
    n.confirm_close = None;
    assert!(n.take_copy().is_some(), "Keep editing");

    // Left, and the same notebook opened again: an answer that comes now is about nothing here.
    let row = n.shelf.row("f1").cloned().unwrap();
    let mut again = n.next_book(&row);
    let (_, old) = page();
    answer(&mut again, Response::Opened(Notebook::parse(old.book.as_bytes()).unwrap(), old.book));
    let a = answer_to(&mut h, &late);
    answer(&mut again, a);
    assert!(again.copy_goes().is_none() && again.problem().is_none() && !again.opens_another());
}

#[test]
fn notes_save_copy_an_answer_to_an_earlier_press_is_dropped() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    assert!(n.can_keep());
    n.copy_press();
    let first = n.copy_goes().unwrap();
    answer(&mut n, first.answer(0, String::new(), vec![]));
    n.copy_press();
    let second = n.copy_goes().unwrap();
    assert!(first.token == second.token && first.press != second.press);
    answer(&mut n, first.answer(500, String::new(), vec![]));
    assert!(n.opens_another(), "the run goes on");
    let a = answer_to(&mut h, &second);
    answer(&mut n, a);
    assert!(matches!(n.copy_goes().unwrap().call, Call::Read(_)));
}

#[test]
fn notes_save_copy_a_sign_in_during_the_run_crosses_nothing() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    assert!(n.can_keep());
    n.copy_press();
    let ask = n.copy_goes().unwrap();
    n.waits_for_sign_in = true;
    n.signed_in(1);
    assert!(!n.retry && n.sends_now(9000.0) == (None, None));
    answer(&mut n, ask.answer(401, String::new(), json!({ "error": "please sign in" }).to_string().into_bytes()));
    assert!(n.problem().is_some_and(|p| p.ends_with("please sign in")));
    n.signed_in(1);
    h.refuses = None;
    assert_eq!(settle(&mut n, &mut h), ["save"], "the old notebook, once");
    assert!(!n.unsaved_work() && h.old.text("a").as_deref() == Some("one"));
}

#[test]
fn notes_save_copy_waits_for_what_is_on_its_way() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    assert!(n.can_keep());
    n.composing = true;
    n.copy_press();
    assert!(n.copy_goes().is_none() && !n.opens_another(), "the word that is being composed can be ended");
    n.composing = false;
    assert!(n.copy_goes().is_some());

    // The step that was refused goes through after all: no copy is needed.
    let (mut n, mut h) = start("owner", 404);
    delete(&mut n, "b");
    undo(&mut n, "b");
    h.old.hidden = true;
    frame(&mut n, &mut h, 1.0);
    frame(&mut n, &mut h, 2.0);
    let op = (3..99).find_map(|now| n.sends_now(now.into()).0).expect("sent again");
    assert!(n.can_keep());
    n.copy_press();
    assert!(n.copy_goes().is_none());
    h.old.hidden = false;
    let a = h.old.op(&op);
    answer(&mut n, a);
    assert!(n.copy_goes().is_none() && !n.opens_another() && n.problem().is_none());
}

#[test]
fn notes_save_copy_all_notes_if_what_the_page_started_from_is_not_known() {
    let (mut n, mut h) = start("owner", 413);
    type_in(&mut n, "a", "one");
    settle(&mut n, &mut h);
    n.known.clear();
    assert!(run(&mut n, &mut h).is_some());
    assert_eq!(h.texts(), ["one", "six"]);
}

/// Typing, deletes, Undo, lost answers, another tab in the copy, another notebook made or restored, and the button, in any
/// order: every word is in the old
/// notebook, in the copy, or on the page, which then says that it isn't saved.
#[test]
fn notes_save_copy_no_word_is_lost_in_any_order() {
    let (mut made, mut opened) = (0, 0);
    for seed in 1..400u64 {
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut dice = |of: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) % of
        };
        let (mut n, mut h) = start(if dice(2) == 0 { "owner" } else { "edit" }, 413);
        let (mut words, mut theirs, mut now) = (vec![], vec![], 10.0);
        let mut steps = vec![];
        for step in 0..30 {
            now += dice(40) as f64;
            let id = ["a", "b"][dice(2) as usize];
            let binned = n.book.as_ref().unwrap().get(id).is_some_and(|x| x.state == State::Binned);
            let does = dice(9);
            steps.push((does, id));
            match does {
                0 | 1 if !binned => {
                    let word = format!(" w{step}.");
                    if does == 0 && n.editor.is_none() {
                        let text = n.book.as_ref().unwrap().get(id).unwrap().text.clone() + &word;
                        type_in(&mut n, id, &text);
                    } else if n.editor.as_ref().is_none_or(|e| e.id == id) {
                        type_open(&mut n, id, &word);
                    } else {
                        continue;
                    }
                    words.push(word);
                }
                2 if n.editor.is_none() && !binned => delete(&mut n, id),
                2 if n.editor.is_none() => undo(&mut n, id),
                3 => drop(n.close_note(Closing::Done)),
                4 if !h.made.is_empty() => {
                    let word = format!(" t{step}.");
                    let s = h.made.values_mut().next().unwrap();
                    s.other(|b| {
                        if let Some(x) = b.notes.iter_mut().find(|x| x.state != State::Binned) {
                            x.text.push_str(&word);
                            theirs.push(word);
                        }
                    });
                }
                5 if !h.made.is_empty() => match dice(3) {
                    0 => {
                        h.made.clear();
                        theirs.clear();
                    }
                    _ => h.made.values_mut().next().unwrap().other(|b| {
                        let id = b.notes.first().map(|x| x.id.clone()).unwrap_or_default();
                        b.bin(&id, "t9");
                    }),
                },
                6 | 7 if n.can_keep() => {
                    h.ways = (0..5).map(|_| [Way::Fine, Way::Fine, Way::Fine, Way::Lost, Way::Away, Way::Says(500)][dice(6) as usize]).collect();
                    h.meanwhile = (0..5).map(|_| ["", "", "", "create", "restore", "list"][dice(6) as usize]).collect();
                    let row = run(&mut n, &mut h);
                    made = made.max(h.made.len());
                    if let Some(row) = row {
                        opened += 1;
                        n = opens(&mut n, &h, &row);
                        break;
                    }
                    comes_free(&mut n, &mut h, &mut now);
                }
                _ => drop(frame(&mut n, &mut h, now)),
            }
        }
        let text = |notes: Vec<Value>| notes.iter().map(|n| n["text"].as_str().unwrap().to_string()).collect::<Vec<_>>().join("|");
        let copy: Vec<Value> = h.made.values().flat_map(Server::notes).collect();
        let stored = text(h.old.notes()) + &text(copy.clone());
        let here =
            n.book.as_ref().unwrap().notes.iter().map(|x| &x.text).chain(n.editor.iter().map(|e| &e.text)).cloned().collect::<Vec<_>>().join("|");
        for w in &words {
            let on_page = here.contains(w) && n.unsaved_work();
            assert!(stored.contains(w) || on_page, "seed {seed}: {w} of {words:?} is lost: {stored}\n{here}\n{steps:?}");
        }
        for w in &theirs {
            assert!(stored.contains(w), "seed {seed}: their {w} is lost: {stored}\n{steps:?}");
        }
        // One that is in the copy's Bin stays there, so the same words can also be outside it.
        let shown = copy.iter().filter(|n| n["state"] != "binned");
        let mut texts: Vec<_> = shown.map(|n| n["text"].as_str().unwrap()).collect();
        let all = texts.len();
        texts.sort_unstable();
        texts.dedup();
        assert_eq!(texts.len(), all, "seed {seed}: a note is there twice: {texts:?}\n{steps:?}");
    }
    assert!(made == 1 && opened > 50, "{made} at once, {opened} opened");
}
