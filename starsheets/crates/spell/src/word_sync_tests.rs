//! The book against a stand-in server that uses the real rules (`own_words::apply`): every way an
//! answer can fail or come late, and not one word lost.
#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::*;

#[derive(Default)]
struct Mem(RefCell<BTreeMap<String, String>>);
impl Shelf for Mem {
    fn get(&self, name: &str) -> Option<String> {
        self.0.borrow().get(name).cloned()
    }
    fn set(&self, name: &str, value: Option<&str>) -> bool {
        match value {
            Some(v) => self.0.borrow_mut().insert(name.into(), v.into()),
            None => self.0.borrow_mut().remove(name),
        };
        true
    }
}

/// The id of an account: `ann` has `ann-1`.
fn id(who: &str) -> String {
    format!("{who}-1")
}

/// The account's list and this browser.
struct World {
    who: &'static str,
    /// The account's id as the server says it; `None` = an older server, which doesn't.
    id: Option<String>,
    server: Words,
    mem: Mem,
}
impl World {
    fn new(words: &[&str]) -> World {
        World { who: "ann", id: Some(id("ann")), server: words.iter().map(|w| (key(w), Entry::new(w))).collect(), mem: Mem::default() }
    }
    fn answer(&mut self, op: &Op) -> Answer {
        let did = match op {
            Op::Read => Did::default(),
            Op::Change { who, .. } if who != self.who => return self.no(409),
            Op::New { .. } => {
                self.server.clear();
                Did::default()
            }
            Op::Change { change, .. } => apply(&mut self.server, change, Some("2026-12-25")),
        };
        Ok(List { who: Some(self.who.into()), words: self.server.clone(), did })
    }
    fn no(&self, status: u16) -> Answer {
        Err(WordsError { status, message: format!("no {status}"), who: (status > 401).then(|| self.who.to_string()), damaged: false })
    }
    /// Sends everything that is waiting; gives how many requests that took.
    fn run(&mut self, b: &mut Book) -> usize {
        let mut n = 0;
        while let Some(op) = b.next(&self.mem) {
            let a = self.answer(&op);
            self.tell(b);
            b.answered(a, &self.mem);
            n += 1;
            assert!(n < 20, "it never ends");
        }
        n
    }
    /// The next request fails with `status`, before or (`done`) after the server did it.
    fn fail(&mut self, b: &mut Book, status: u16, done: bool) {
        let op = b.next(&self.mem).unwrap();
        if done {
            self.answer(&op).unwrap();
        }
        let a = self.no(status);
        if status > 401 {
            self.tell(b);
        }
        b.answered(a, &self.mem);
    }
    /// What the page learns from an answer's headers before it takes the answer.
    fn tell(&self, b: &mut Book) {
        b.opened_by(self.who, self.id.as_deref(), &self.mem);
    }
    fn is(&mut self, who: &'static str, words: &[&str]) {
        (self.who, self.id, self.server) = (who, Some(id(who)), World::new(words).server);
    }
    fn page(&mut self) -> Book {
        let mut b = Book::default();
        b.ask_read();
        assert_eq!(b.kept(), Kept::Loading);
        self.run(&mut b);
        b
    }
    fn texts(&self) -> Vec<&str> {
        self.server.values().map(|e| e.text.as_str()).collect()
    }
    fn waits(&self, who: &str) -> usize {
        waiting(&self.mem, &id(who)).unwrap().len()
    }
}
fn one(w: &str) -> [Entry; 1] {
    [Entry::new(w)]
}

#[test]
fn s634_an_edit_into_a_word_that_is_there_then_undo() {
    let mut w = World::new(&["Fenwick", "Fenwik"]);
    let mut b = w.page();
    let id = b.edit("fenwik", "FENWICK", &w.mem).unwrap();
    assert_eq!(b.texts(), ["Fenwick"], "at once");
    assert_eq!((w.run(&mut b), w.texts()), (1, vec!["Fenwick"]));
    assert!(b.undo(id, &w.mem));
    w.run(&mut b);
    assert_eq!((b.texts(), w.texts()), (vec!["Fenwick".to_string(), "Fenwik".into()], vec!["Fenwick", "Fenwik"]));
}

#[test]
fn s634_undo_after_another_device_added_it_again() {
    let mut w = World::new(&["kita"]);
    let mut b = w.page();
    let id = b.remove("kita", &w.mem).unwrap();
    w.run(&mut b);
    w.server.insert("kita".into(), Entry::new("KITA"));
    b.undo(id, &w.mem);
    w.run(&mut b);
    assert_eq!((w.texts(), b.texts()), (vec!["KITA"], vec!["KITA".to_string()]), "theirs stays, and shows");
    // Added here, taken out and added again there: Undo leaves theirs.
    let id = b.add(&one("zed"), &w.mem).unwrap();
    w.run(&mut b);
    w.server.insert("zed".into(), Entry::new("Zed"));
    b.undo(id, &w.mem);
    w.run(&mut b);
    assert_eq!(w.texts(), ["KITA", "Zed"]);
}

#[test]
fn s634_an_answer_that_was_lost_is_asked_again() {
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    b.add(&one("Wrld"), &w.mem);
    w.fail(&mut b, 0, true);
    assert!(b.take_news().is_some_and(|n| n.contains("kept in this browser")) && w.waits("ann") == 1);
    assert_eq!((b.next(&w.mem), b.texts()), (None, vec!["kept".to_string(), "Wrld".into()]), "not again and again");
    b.ask_read();
    w.run(&mut b);
    assert_eq!((w.texts(), w.waits("ann"), b.error()), (vec!["kept", "Wrld"], 0, None));
    // An edit: it goes back to what the server has, whatever that is.
    b.edit("wrld", "World", &w.mem);
    w.fail(&mut b, 0, true);
    assert!(b.take_news().is_some());
    w.run(&mut b);
    assert_eq!(b.texts(), ["kept", "World"]);
    b.edit("world", "Welt", &w.mem);
    w.fail(&mut b, 500, false);
    assert_eq!(b.texts(), ["kept", "World"], "never without the word");
    w.run(&mut b);
    assert_eq!(w.texts(), ["kept", "World"]);
}

#[test]
fn s634_a_word_that_waits_survives_a_reload() {
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    b.add(&one("Wrld"), &w.mem);
    w.fail(&mut b, 503, false);
    drop(b);
    // Closed while the request was out: also still there.
    let mut b = w.page();
    assert_eq!((w.texts(), b.texts().len(), w.waits("ann")), (vec!["kept", "Wrld"], 2, 0));
    b.add(&one("Zed"), &w.mem);
    b.next(&w.mem).unwrap();
    drop(b);
    w.page();
    assert_eq!(w.texts(), ["kept", "Wrld", "Zed"]);
    // Two tabs hold the same waiting word; one sends it and takes it out again.
    let (mut one_tab, mut other) = (w.page(), w.page());
    one_tab.add(&one("both"), &w.mem);
    w.fail(&mut one_tab, 0, false);
    other.ask_read();
    w.run(&mut other);
    other.remove("both", &w.mem);
    w.run(&mut other);
    one_tab.ask_read();
    w.run(&mut one_tab);
    assert_eq!((w.server.contains_key("both"), one_tab.words().contains_key("both")), (false, false), "gone stays gone");
}

#[test]
fn s634_waiting_words_belong_to_one_account() {
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    b.add(&one("Mine"), &w.mem);
    let op = b.next(&w.mem).unwrap();
    w.is("bob", &["Bobs"]);
    let a = w.answer(&op);
    b.answered(a, &w.mem);
    assert_eq!((b.kept(), w.texts()), (Kept::SomeoneElse, vec!["Bobs"]));
    assert!(b.take_news().is_some());
    // Read again: nothing changes.
    b.remove("kept", &w.mem);
    w.run(&mut b);
    b.ask_read();
    w.run(&mut b);
    assert_eq!((b.texts(), w.texts()), (vec!["kept".to_string(), "Mine".into()], vec!["Bobs"]));
    // Each account has its own; Ann's next page sends hers.
    assert_eq!(w.page().texts(), ["Bobs"]);
    w.is("ann", &["kept"]);
    assert_eq!(w.page().texts(), ["kept", "Mine"]);
    assert_eq!((w.texts(), w.waits("ann")), (vec!["kept", "Mine"], 0));
}

#[test]
fn s634_either_apostrophe_and_capitals_only() {
    let mut w = World::new(&[]);
    let mut b = w.page();
    b.add(&one("O'Brien"), &w.mem);
    assert_eq!(b.add(&one("O’Brien"), &w.mem), None, "one word");
    w.run(&mut b);
    let id = b.edit("O’BRIEN", "O’Brien", &w.mem).unwrap();
    w.run(&mut b);
    assert_eq!((w.texts(), w.server["o'brien"].extra["added"].as_str()), (vec!["O’Brien"], Some("2026-12-25")));
    assert_eq!(b.edit("o'brien", "O’Brien", &w.mem), None, "nothing to change");
    b.undo(id, &w.mem);
    w.run(&mut b);
    assert_eq!(w.texts(), ["O'Brien"]);
    b.remove("o’brien", &w.mem);
    w.run(&mut b);
    assert!(w.server.is_empty());
}

#[test]
fn s634_undo_at_any_moment() {
    for status in [200, 0, 500, 400] {
        for done in [true, false] {
            let mut w = World::new(&["Kept"]);
            let mut b = w.page();
            // Pressed while the removal is out.
            let id = b.remove("kept", &w.mem).unwrap();
            let op = b.next(&w.mem).unwrap();
            assert!(b.undo(id, &w.mem) && !b.undo(id, &w.mem), "once");
            assert_eq!(b.texts(), ["Kept"]);
            let good = if status == 200 || done && status == 0 { Some(w.answer(&op)) } else { None };
            b.answered(if status == 200 { good.unwrap() } else { w.no(status) }, &w.mem);
            w.run(&mut b);
            assert_eq!((w.texts(), b.texts(), w.waits("ann")), (vec!["Kept"], vec!["Kept".to_string()], 0), "{status} {done}");
        }
    }
    let mut w = World::new(&[]);
    let mut b = w.page();
    // Not sent yet: it never goes.
    let first = b.add(&one("one"), &w.mem).unwrap();
    b.next(&w.mem);
    let second = b.add(&one("two"), &w.mem).unwrap();
    b.undo(second, &w.mem);
    b.undo(first, &w.mem);
    let a = w.answer(&b.out().cloned().unwrap());
    b.answered(a, &w.mem);
    w.run(&mut b);
    assert!(w.server.is_empty() && b.words().is_empty() && w.waits("ann") == 0);
    // Somebody else had already taken it out.
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    let id = b.remove("kept", &w.mem).unwrap();
    w.server.clear();
    w.run(&mut b);
    assert!(!b.undo(id, &w.mem) && b.take_news().is_some() && w.server.is_empty());
}

#[test]
fn s634_a_word_added_and_removed_at_once() {
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    b.add(&one("wrld"), &w.mem);
    let op = b.next(&w.mem).unwrap();
    b.remove("wrld", &w.mem);
    assert_eq!((b.next(&w.mem), b.texts()), (None, vec!["kept".to_string()]), "one request at a time");
    let a = w.answer(&op);
    b.answered(a, &w.mem);
    assert_eq!(b.texts(), ["kept"], "its answer doesn't bring the removed word back");
    w.run(&mut b);
    assert_eq!((w.texts(), w.waits("ann")), (vec!["kept"], 0));
}

#[test]
fn s634_a_list_that_cannot_be_read_is_not_an_empty_one() {
    let mut w = World::new(&["kept"]);
    let mut b = Book::default();
    b.ask_read();
    w.fail(&mut b, 503, false);
    assert_eq!((b.kept(), b.error()), (Kept::Unread, Some("no 503")));
    assert_eq!(b.next(&w.mem), None);
    b.add(&one("Wrld"), &w.mem);
    w.fail(&mut b, 503, false);
    assert!(b.take_news().is_some() && w.waits("ann") == 1);
    b.ask_read();
    w.run(&mut b);
    assert_eq!((w.texts(), b.kept()), (vec!["kept", "Wrld"], Kept::Server));
    // The server says no to the word itself: gone here too, and said.
    b.add(&one("bad"), &w.mem);
    w.fail(&mut b, 400, false);
    assert!(b.take_news().is_some() && !b.words().contains_key("bad") && w.waits("ann") == 0);
}

/// Card 632's review, in the book: the change reached the server or not, its answer was lost, and the
/// person changes their mind. Page and server both end with the last wish.
#[test]
fn r632_undo_after_a_lost_answer() {
    for done in [true, false] {
        for status in [0, 502] {
            let mut w = World::new(&["Kept"]);
            let mut b = w.page();
            let id = b.remove("kept", &w.mem).unwrap();
            w.fail(&mut b, status, done);
            assert!(b.take_news().is_some());
            assert!(b.undo(id, &w.mem));
            w.run(&mut b);
            assert_eq!((w.texts(), b.texts(), w.waits("ann")), (vec!["Kept"], vec!["Kept".to_string()], 0), "{status} {done}");
            // The same after the list was read again.
            let id = b.remove("kept", &w.mem).unwrap();
            w.fail(&mut b, status, done);
            w.run(&mut b);
            b.undo(id, &w.mem);
            w.run(&mut b);
            assert_eq!((w.texts(), b.texts()), (vec!["Kept"], vec!["Kept".to_string()]), "{status} {done}");
            // An edit.
            let id = b.edit("kept", "Keep", &w.mem).unwrap();
            w.fail(&mut b, status, done);
            b.undo(id, &w.mem);
            w.run(&mut b);
            assert_eq!((w.texts(), b.texts()), (vec!["Kept"], vec!["Kept".to_string()]), "edit {status} {done}");
            // An adding whose answer was lost, taken out again.
            b.add(&one("wrld"), &w.mem);
            w.fail(&mut b, status, done);
            b.remove("wrld", &w.mem);
            w.run(&mut b);
            assert_eq!((w.texts(), b.texts(), w.waits("ann")), (vec!["Kept"], vec!["Kept".to_string()], 0), "add {status} {done}");
        }
    }
}

#[test]
fn s632_what_failed_is_tried_again_by_itself() {
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    assert_eq!(b.due(0.0, true), None, "nothing failed");
    b.add(&one("wrld"), &w.mem);
    w.fail(&mut b, 0, false);
    assert!(b.take_news().is_some());
    b.add(&one("more"), &w.mem);
    w.fail(&mut b, 503, false);
    b.take_news();
    let mut now = 100.0;
    for gap in [4.0, 8.0, 16.0, 32.0, 60.0, 60.0] {
        assert_eq!((b.due(now, false), b.next(&w.mem)), (Some(gap), None));
        now += gap;
        assert_eq!(b.due(now, false), Some(0.0));
        w.fail(&mut b, 503, false);
        assert_eq!(b.take_news(), None, "said once, not every time");
    }
    b.due(now, false);
    assert_eq!(b.due(now + 1.0, true), Some(0.0), "at once when the connection is back");
    w.run(&mut b);
    assert_eq!((w.texts(), b.due(now + 900.0, true)), (vec!["kept", "more", "wrld"], None), "also the one that waited behind it");
    // A read that failed is asked again too; signed out is no failure.
    for (status, again) in [(503, true), (401, false)] {
        for first in [true, false] {
            let mut b = if first { Book::default() } else { w.page() };
            b.ask_read();
            w.fail(&mut b, status, false);
            b.due(0.0, false);
            b.due(2.0, false);
            assert_eq!(b.next(&w.mem), again.then_some(Op::Read), "{status} {first}");
        }
    }
}

/// Closing the page asks first only for what is nowhere else.
#[test]
fn s634_what_waits_in_this_browser_is_safe() {
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    assert!(!b.unsent());
    b.add(&one("wrld"), &w.mem);
    assert!(!b.unsent(), "on the shelf");
    w.run(&mut b);
    b.remove("wrld", &w.mem);
    assert!(b.unsent());
    w.run(&mut b);
    assert!(!b.unsent());
    b.add(&one("wrld"), &Nowhere);
    assert!(b.unsent(), "this browser keeps nothing");
}

/// The server says no to one word of several: the others get in, and it is said which one it was.
#[test]
fn s632_a_word_left_out_is_asked_about_alone() {
    let mut w = World::new(&[]);
    let mut b = w.page();
    b.add(&[Entry::new("Good"), Entry::new("Bad"), Entry::new("Other")], &w.mem);
    w.fail(&mut b, 400, false);
    while let Some(op) = b.next(&w.mem) {
        let Op::Change { change, .. } = &op else { panic!("{op:?}") };
        assert_eq!(change.add.len(), 1);
        let a = if change.add[0].text == "Bad" { w.no(400) } else { w.answer(&op) };
        b.answered(a, &w.mem);
    }
    assert_eq!((w.texts(), b.texts(), w.waits("ann")), (vec!["Good", "Other"], vec!["Good".to_string(), "Other".into()], 0));
    assert_eq!(b.take_news().as_deref(), Some("\u{201c}Bad\u{201d} was not added to your dictionary. no 400"));
}

/// A damaged file: nothing is sent until the person asks for a new dictionary; what waits goes in it.
#[test]
fn s634_a_new_dictionary_only_when_asked_for() {
    let mut w = World::new(&["lost"]);
    let mut b = Book::default();
    let damaged = || Err(WordsError { status: 503, message: "damaged".into(), who: Some("ann".into()), damaged: true });
    b.start_new();
    assert_eq!(b.next(&w.mem), None, "nothing is known to be damaged");
    b.ask_read();
    b.next(&w.mem);
    b.answered(damaged(), &w.mem);
    b.add(&one("Wrld"), &w.mem);
    assert_eq!(b.next(&w.mem), Some(Op::Read));
    b.answered(damaged(), &w.mem);
    assert_eq!((b.damaged(), b.kept(), b.next(&w.mem)), (true, Kept::Unread, None));
    b.start_new();
    b.start_new();
    assert_eq!(b.next(&w.mem), Some(Op::New { who: "ann".into() }));
    b.answered(w.no(500), &w.mem);
    assert_eq!((b.damaged(), b.next(&w.mem), w.texts()), (false, None, vec!["lost"]), "it failed: not again by itself");
    b.due(0.0, false);
    b.due(9.0, true);
    assert_eq!(b.next(&w.mem), Some(Op::Read), "what comes by itself is only a look");
    b.answered(damaged(), &w.mem);
    b.start_new();
    w.run(&mut b);
    assert_eq!((w.texts(), b.kept(), b.damaged(), w.waits("ann")), (vec!["Wrld"], Kept::Server, false, 0));
    assert_eq!(b.take_news().as_deref(), Some(STARTED), "the person is told where the damaged one is");
}

/// Nobody signed in: there is no account to keep words for, so they are only on this page and are never
/// sent, also not when somebody signs in later. Closing the page asks first.
#[test]
fn s634_with_nobody_signed_in_words_stay_on_the_page() {
    let mut w = World::new(&["kept"]);
    for before in [true, false] {
        let mut b = Book::default();
        b.ask_read();
        if before {
            b.add(&one("New"), &w.mem);
        }
        w.fail(&mut b, 401, false);
        assert_eq!(b.unsent(), before, "nothing to lose yet");
        if !before {
            b.add(&one("New"), &w.mem);
        }
        assert_eq!((b.kept(), b.texts(), b.unsent()), (Kept::SignedOut, vec!["New".to_string()], true));
        b.ask_read();
        b.opened_by("ann", Some("ann-1"), &w.mem);
        assert_eq!((b.next(&w.mem), b.due(900.0, true), w.mem.0.borrow().len()), (None, None, 0));
        b.remove("new", &w.mem);
        assert!(!b.unsent());
    }
    // A program without accounts has no such question.
    let mut b = Book::no_account();
    b.add(&one("New"), &w.mem);
    assert!(!b.unsent());
    // The sign-in ends while the page's account is known: the word waits for that account.
    let mut b = w.page();
    b.add(&one("Late"), &w.mem);
    w.fail(&mut b, 401, false);
    assert_eq!((b.kept(), w.waits("ann"), w.waits("bob"), b.unsent()), (Kept::SignedOut, 1, 0, false));
    assert_eq!(w.page().texts(), ["kept", "Late"]);
}

/// The answer is for another account: said, and the words wait for theirs.
#[test]
fn s634_an_answer_for_another_account_changes_nothing_here() {
    let mut w = World::new(&["kept"]);
    let other = || Err(WordsError { status: crate::web::OTHER_PERSON, message: "Not yours".into(), who: None, damaged: false });
    let mut b = w.page();
    b.add(&one("Mine"), &w.mem);
    b.next(&w.mem).unwrap();
    b.answered(other(), &w.mem);
    assert!(b.take_news().is_some_and(|n| n.contains("Not yours")));
    assert_eq!((b.next(&w.mem), b.due(900.0, true)), (None, None));
    assert_eq!((b.kept(), b.error()), (Kept::SomeoneElse, Some("Not yours")));
    assert_eq!((b.texts(), b.who(), w.waits("ann"), b.unsent()), (vec!["kept".to_string(), "Mine".into()], Some("ann"), 1, false));
    // The earlier sign-in is back.
    b.ask_read();
    w.run(&mut b);
    assert_eq!((w.texts(), w.waits("ann")), (vec!["kept", "Mine"], 0));
    // A page that doesn't know yet whose it is learns nothing from such an answer.
    let mut b = Book::default();
    b.ask_read();
    b.next(&w.mem).unwrap();
    b.answered(other(), &w.mem);
    assert_eq!((b.kept(), b.who(), b.words().len()), (Kept::SomeoneElse, None, 0));
}

/// Refused for good: given up and said once, and what waits behind it still goes.
#[test]
fn s634_a_change_refused_for_good_never_blocks_the_others() {
    for status in [400, 403, 404, 405, 413] {
        let mut w = World::new(&["import", "kept"]);
        let mut b = w.page();
        b.remove("import", &w.mem);
        b.add(&one("Next"), &w.mem);
        w.fail(&mut b, status, false);
        assert!(b.take_news().is_some_and(|n| n.starts_with("\u{201c}import\u{201d} was not removed")), "{status}");
        w.run(&mut b);
        assert_eq!((w.texts(), b.take_news(), b.texts().len()), (vec!["import", "kept", "Next"], None, 3), "{status}");
        b.add(&one("Bad"), &w.mem);
        w.fail(&mut b, status, false);
        assert!(b.take_news().is_some() && b.next(&w.mem).is_none() && w.waits("ann") == 0, "{status}");
    }
    // These pass: the word waits.
    for status in [408, 425, 429] {
        let mut w = World::new(&[]);
        let mut b = w.page();
        b.add(&one("Later"), &w.mem);
        w.fail(&mut b, status, false);
        assert_eq!(w.waits("ann"), 1, "{status}");
        b.due(0.0, false);
        b.due(9.0, false);
        w.run(&mut b);
        assert_eq!(w.texts(), ["Later"], "{status}");
    }
}

/// The list without a name on it: never added by itself; a person picks from it, and a picked word
/// leaves it only when the account has it.
#[test]
fn s634_the_old_list_is_only_picked_from() {
    let mut w = World::new(&["kept"]);
    let picked = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    w.mem.set(OLD_LIST, Some("alpha\nBeta\ngamma\nkept"));
    let mut b = w.page();
    b.ask_read();
    w.run(&mut b);
    assert_eq!((w.texts(), b.texts().len()), (vec!["kept"], 1), "not by itself");
    assert_eq!(old_words(&w.mem), ["alpha", "Beta", "gamma", "kept"]);
    b.add_old(&picked(&["alpha", "Beta", "kept"]), &w.mem);
    assert_eq!(old_words(&w.mem), ["alpha", "Beta", "gamma"], "what is there already needs no sending");
    w.fail(&mut b, 503, false);
    assert_eq!(old_words(&w.mem), ["alpha", "Beta", "gamma"], "not on the account yet");
    b.ask_read();
    w.run(&mut b);
    assert_eq!((w.texts(), old_words(&w.mem)), (vec!["alpha", "Beta", "kept"], picked(&["gamma"])));
    forget_old(&picked(&["GAMMA"]), &w.mem);
    assert_eq!(w.mem.get(OLD_LIST), None);
    put_back_old(&picked(&["gamma"]), &w.mem);
    assert_eq!(old_words(&w.mem), ["gamma"], "forgetting can be undone");
    // Undo puts a picked word back where it was.
    let mut w = World::new(&[]);
    w.mem.set(OLD_LIST, Some("alpha"));
    let mut b = w.page();
    let id = b.add_old(&picked(&["alpha"]), &w.mem).unwrap();
    w.run(&mut b);
    assert_eq!((w.texts(), w.mem.get(OLD_LIST)), (vec!["alpha"], None));
    assert!(b.undo(id, &w.mem));
    w.run(&mut b);
    assert_eq!((w.texts().len(), old_words(&w.mem)), (0, picked(&["alpha"])));
}

/// The username is no key: an account made anew under the same name gets nothing of the one before,
/// and what waits for that one stays as it is.
#[test]
fn s634_waiting_words_go_by_the_accounts_id() {
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    b.add(&one("Mine"), &w.mem);
    w.fail(&mut b, 503, false);
    let before = w.mem.0.borrow().clone();
    assert_eq!(before.keys().collect::<Vec<_>>(), ["starbase.words.id/ann-1"]);
    (w.id, w.server) = (Some("ann-2".into()), Words::new());
    let mut b = w.page();
    assert_eq!((b.texts().len(), w.texts().len()), (0, 0), "the new account starts empty");
    b.add(&one("Hers"), &w.mem);
    w.run(&mut b);
    assert_eq!((w.texts(), &*w.mem.0.borrow()), (vec!["Hers"], &before));
}

/// The server doesn't say the account's id: words are sent as always, but nothing is kept in the
/// browser, and closing asks first.
#[test]
fn s634_without_an_id_nothing_is_kept_in_the_browser() {
    let mut w = World::new(&["kept"]);
    w.id = None;
    let mut b = w.page();
    b.add(&one("Mine"), &w.mem);
    assert!(b.unsent() && !b.keeps());
    w.fail(&mut b, 503, false);
    assert!(b.take_news().is_some_and(|n| !n.contains("kept in this browser")), "no promise that isn't kept");
    assert!(b.unsent() && w.mem.0.borrow().is_empty());
    // Said later on after all: from then on they are kept.
    b.opened_by("ann", Some("ann-1"), &w.mem);
    assert!(!b.unsent() && b.keeps() && w.waits("ann") == 1);
    w.id = Some(id("ann"));
    b.ask_read();
    w.run(&mut b);
    assert_eq!((w.texts(), w.waits("ann")), (vec!["kept", "Mine"], 0));
}

/// A list in the browser that this version can't read is not an empty one: it is left as it is.
#[test]
fn s634_a_kept_list_that_cannot_be_read_is_left_alone() {
    for strange in ["{", "{\"v\":2}", "[7]"] {
        let mut w = World::new(&["kept"]);
        w.mem.set("starbase.words.id/ann-1", Some(strange));
        let mut b = w.page();
        b.add(&one("Mine"), &w.mem);
        assert!(b.unsent(), "it can't be kept there, so closing asks");
        w.fail(&mut b, 503, false);
        b.ask_read();
        w.run(&mut b);
        assert_eq!((w.texts(), w.mem.get("starbase.words.id/ann-1").as_deref()), (vec!["kept", "Mine"], Some(strange)));
    }
    // A page of card 632 keeps plain words.
    let mut w = World::new(&["kept"]);
    w.mem.set("starbase.words.id/ann-1", Some(r#"["wrld"]"#));
    w.page();
    assert_eq!((w.texts(), w.waits("ann")), (vec!["kept", "wrld"], 0));
}

/// The server says yes to a removal and still has the word: it shows again, it is said, and the
/// next change goes up.
#[test]
fn s634_a_removal_without_effect_is_said_and_holds_nothing_up() {
    let mut w = World::new(&["Kept"]);
    let mut b = w.page();
    b.remove("kept", &w.mem);
    b.add(&one("Next"), &w.mem);
    assert!(matches!(b.next(&w.mem), Some(Op::Change { .. })));
    b.answered(Ok(List { who: Some("ann".into()), words: w.server.clone(), did: Did::default() }), &w.mem);
    assert_eq!(b.take_news().as_deref(), Some("\u{201c}Kept\u{201d} was not removed from your dictionary: it is still in the list on the server."));
    assert_eq!((w.run(&mut b), w.texts(), b.texts().len(), b.take_news()), (1, vec!["Kept", "Next"], 2, None));
    // An edit of capitals only also takes out and puts in: nothing went wrong there.
    b.edit("kept", "KEPT", &w.mem);
    w.run(&mut b);
    assert_eq!((w.texts(), b.take_news()), (vec!["KEPT", "Next"], None));
}

/// Docs' preferences held a copy of the list with nobody's name on it: what the account has already
/// is dropped, the rest joins the words to pick from. Nothing goes to the account by itself.
#[test]
fn s634_a_copy_without_an_owner_is_compared_then_listed() {
    let words = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut w = World::new(&["Kept"]);
    w.mem.set(OLD_LIST, Some("alpha"));
    // A word of the own account that waits here is no stranger's either.
    let mut b = w.page();
    b.add(&one("Mine"), &w.mem);
    w.fail(&mut b, 503, false);
    assert!(set_aside(&words(&["kept", "mine", "stranger"]), &w.mem) && set_aside(&words(&["Stranger", "other"]), &w.mem));
    // Without a list to compare with nothing happens to them.
    let mut b = Book::default();
    b.ask_read();
    w.fail(&mut b, 503, false);
    assert_eq!((old_words(&w.mem), w.mem.get(COPY)), (words(&["alpha"]), Some("kept\nmine\nstranger\nother".into())));
    let mut b = w.page();
    assert_eq!((old_words(&w.mem), w.mem.get(COPY)), (words(&["alpha", "stranger", "other"]), None));
    assert_eq!((w.texts(), b.texts().len()), (vec!["Kept", "Mine"], 2), "none by itself");
    // Forgotten is forgotten: the next page has nothing to compare.
    forget_old(&words(&["alpha", "stranger", "other"]), &w.mem);
    b.ask_read();
    w.run(&mut b);
    assert!(old_words(&w.mem).is_empty());
}
