//! The book against a stand-in server that uses the real rules (`own_words::apply`): every way an
//! answer can fail, come late or come from somebody else, and not one word lost.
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

/// The account's list and this browser.
struct World {
    who: &'static str,
    server: Words,
    mem: Mem,
}
impl World {
    fn new(words: &[&str]) -> World {
        World { who: "ann", server: words.iter().map(|w| (key(w), Entry::new(w))).collect(), mem: Mem::default() }
    }
    fn answer(&mut self, op: &Op) -> Answer {
        let did = match op {
            Op::Read => Did::default(),
            Op::Change { who, .. } if who != self.who => return self.no(409),
            Op::Change { change, .. } => apply(&mut self.server, change, Some("2026-12-25")),
        };
        Ok(List { who: Some(self.who.into()), words: self.server.clone(), did })
    }
    fn no(&self, status: u16) -> Answer {
        Err(WordsError { status, message: format!("no {status}"), who: (status > 401).then(|| self.who.to_string()) })
    }
    /// Sends everything that is waiting; gives how many requests that took.
    fn run(&mut self, b: &mut Book) -> usize {
        let mut n = 0;
        while let Some(op) = b.next(&self.mem) {
            let a = self.answer(&op);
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
        b.answered(a, &self.mem);
    }
    fn page(&mut self) -> Book {
        let mut b = Book::new(true);
        b.ask_read();
        assert_eq!(b.kept(), Kept::Loading);
        self.run(&mut b);
        b
    }
    fn texts(&self) -> Vec<&str> {
        self.server.values().map(|e| e.text.as_str()).collect()
    }
    fn waits(&self, who: &str) -> usize {
        waiting(&self.mem, who).len()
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
fn s634_another_account_signed_in_meanwhile() {
    let mut w = World::new(&["kept"]);
    let mut b = w.page();
    b.add(&one("Mine"), &w.mem);
    let op = b.next(&w.mem).unwrap();
    (w.who, w.server) = ("bob", World::new(&["Bobs"]).server);
    let a = w.answer(&op);
    b.answered(a, &w.mem);
    assert_eq!((b.kept(), w.texts()), (Kept::SomeoneElse, vec!["Bobs"]));
    assert!(b.take_news().is_some());
    // Reading again shows nothing of the other person, and sends nothing.
    b.remove("kept", &w.mem);
    w.run(&mut b);
    b.ask_read();
    w.run(&mut b);
    assert_eq!((b.texts(), w.texts()), (vec!["kept".to_string(), "Mine".into()], vec!["Bobs"]));
    // Bob's own page never sees the word; Ann's next one sends it.
    assert_eq!(w.page().texts(), ["Bobs"]);
    (w.who, w.server) = ("ann", World::new(&["kept"]).server);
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
    let mut b = Book::new(false);
    b.ask_read();
    w.fail(&mut b, 503, false);
    assert_eq!((b.kept(), b.error(), b.next(&w.mem)), (Kept::Unread, Some("no 503"), None));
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

#[test]
fn s634_signed_out_the_words_stay_in_this_browser_and_go_up_once() {
    let mut w = World::new(&["kept"]);
    w.mem.set(OLD_LIST, Some("kept\nOld"));
    let mut b = Book::new(true);
    b.ask_read();
    w.fail(&mut b, 401, false);
    b.add(&one("New"), &w.mem);
    assert_eq!((b.kept(), b.next(&w.mem), w.mem.get(OLD_LIST).unwrap()), (Kept::SignedOut, None, "kept\nNew\nOld".into()));
    // Signed in: not let go before all of it is there.
    let mut b = Book::new(true);
    b.ask_read();
    let op = b.next(&w.mem).unwrap();
    let a = w.answer(&op);
    b.answered(a, &w.mem);
    w.fail(&mut b, 503, false);
    assert!(w.mem.get(OLD_LIST).is_some() && !b.moved());
    let b = w.page();
    assert_eq!((w.texts(), w.mem.get(OLD_LIST), b.moved()), (vec!["kept", "New", "Old"], None, true));
    // Signed out later: the word waits under the account's name, not in the nameless list.
    let mut b = w.page();
    b.add(&one("Late"), &w.mem);
    w.fail(&mut b, 401, false);
    assert_eq!((b.kept(), w.waits("ann"), w.mem.get(OLD_LIST)), (Kept::SignedOut, 1, None));
}
