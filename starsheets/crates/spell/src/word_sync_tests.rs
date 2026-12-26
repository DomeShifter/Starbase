//! The book against a stand-in server that uses the real rules (`own_words::apply`): every way an
//! answer can fail or come late, and not one word lost.
#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use super::*;

thread_local! {
    /// How often a list in the browser's storage was read out.
    pub(super) static PARSED: Cell<usize> = const { Cell::new(0) };
}

/// The browser's storage. `.1` = it is full: what is written now isn't kept, and only sometimes said so.
#[derive(Default)]
pub(super) struct Mem(RefCell<BTreeMap<String, String>>, Cell<Option<bool>>);
impl Shelf for Mem {
    fn get(&self, name: &str) -> Option<String> {
        self.0.borrow().get(name).cloned()
    }
    fn set(&self, name: &str, value: Option<&str>) -> bool {
        if let (Some(says), Some(_)) = (self.1.get(), value) {
            return says;
        }
        match value {
            Some(v) => self.0.borrow_mut().insert(name.into(), v.into()),
            None => self.0.borrow_mut().remove(name),
        };
        true
    }
}

/// The id of an account: `ann` has `ann-1`.
pub(super) fn id(who: &str) -> String {
    format!("{who}-1")
}

/// The account's list and this browser.
struct World {
    who: &'static str,
    /// The account's id as the server says it; `None` = an older server, which doesn't.
    id: Option<String>,
    server: Words,
    /// The file is damaged: [`Op::New`] begins an empty one.
    damaged: bool,
    mem: Mem,
}
impl World {
    fn new(words: &[&str]) -> World {
        World { who: "ann", id: Some(id("ann")), server: words.iter().map(|w| (key(w), Entry::new(w))).collect(), damaged: true, mem: Mem::default() }
    }
    fn answer(&mut self, op: &Op) -> Answer {
        let mut made = false;
        let did = match op {
            Op::Read => Did::default(),
            Op::Change { who, .. } if who != self.who => return self.no(409),
            Op::New { .. } => {
                made = self.damaged;
                if made {
                    self.server.clear();
                }
                Did::default()
            }
            Op::Change { change, .. } => apply(&mut self.server, change, Some("2026-12-25")),
        };
        Ok(List { who: Some(self.who.into()), words: self.server.clone(), did, made })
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
    /// Time passes, and what failed is sent again.
    fn later(&mut self, b: &mut Book) {
        b.due(0.0, false);
        b.due(99.0, false);
        self.run(b);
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
    /// A page that has read the list, and sent nothing yet.
    fn just_read(&mut self) -> Book {
        let mut b = Book::default();
        self.tell(&mut b);
        b.ask_read();
        let read = b.next(&self.mem).unwrap();
        let a = self.answer(&read);
        b.answered(a, &self.mem);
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
    // An edit and a removal are tried again too, whether they were done or not, while the page is open.
    for (done, from, to) in [(true, "wrld", "World"), (false, "world", "Welt")] {
        b.edit(from, to, &w.mem);
        w.fail(&mut b, 0, done);
        assert!(b.take_news().is_some_and(|n| n.contains("Keep this page open")) && b.unsent());
        assert_eq!((b.next(&w.mem), b.texts()), (None, vec!["kept".to_string(), to.into()]), "never without the word");
        w.later(&mut b);
        assert_eq!((w.texts(), b.texts(), b.unsent()), (vec!["kept", to], vec!["kept".to_string(), to.into()], false));
    }
    b.remove("welt", &w.mem);
    w.fail(&mut b, 500, false);
    w.later(&mut b);
    assert_eq!((w.texts(), b.texts()), (vec!["kept"], vec!["kept".to_string()]));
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
    // Read again: nothing changes there. A removal waits on the page, so closing asks.
    b.remove("kept", &w.mem);
    w.run(&mut b);
    b.ask_read();
    w.run(&mut b);
    assert_eq!((b.texts(), w.texts(), b.unsent()), (vec!["Mine".to_string()], vec!["Bobs"], true));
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
            w.later(&mut b);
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
    // It could be read again meanwhile: nothing was made, so nothing is said about a new one.
    b.ask_read();
    b.next(&w.mem);
    b.answered(damaged(), &w.mem);
    b.take_news();
    b.start_new();
    w.damaged = false;
    w.run(&mut b);
    assert_eq!((b.texts(), b.take_news()), (vec!["Wrld".to_string()], None));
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
    for status in [400, 403, 413] {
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
    // These pass: the word waits. 404 and 405 come from an older server, which doesn't know this call.
    for status in [404, 405, 408, 425, 429] {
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
    assert_eq!(w.mem.get(OLD_LIST), None, "a list belongs to the account that made it");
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
    b.answered(Ok(List { who: Some("ann".into()), words: w.server.clone(), ..List::default() }), &w.mem);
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
    assert_eq!(w.mem.get(OLD_LIST).as_deref(), Some("alpha"), "a list belongs to the account that made it");
    assert_eq!((w.texts(), b.texts().len()), (vec!["Kept", "Mine"], 2), "none by itself");
    // Forgotten is forgotten: the next page has nothing to compare.
    forget_old(&words(&["alpha", "stranger", "other"]), &w.mem);
    b.ask_read();
    w.run(&mut b);
    assert!(old_words(&w.mem).is_empty());
}

/// A word that never reached the account (or nobody knows), taken out again, and Undo: it is there, on
/// the page, on the server and after a reload, whenever Undo is pressed and whatever got lost.
#[test]
fn r634_a_waiting_word_taken_out_and_put_back_is_not_lost() {
    let answers = [(200, true), (0, true), (0, false), (502, true), (502, false), (403, false), (401, false)];
    let moments = answers.iter().flat_map(|a| [("out", *a), ("after", *a)]).chain([("before", (200, true))]);
    for (when, (status, done)) in moments {
        for (had, earlier, closes) in (0..8).map(|n| (n & 1 > 0, n & 2 > 0, n & 4 > 0)) {
            let case = format!("{when} {status} {done}, there: {had}, of an earlier page: {earlier}, closed: {closes}");
            let mut w = World::new(&["Kept"]);
            let mut b = w.page();
            b.add(&one("Wrld"), &w.mem);
            w.fail(&mut b, 0, had);
            if earlier {
                b = Book::default();
                b.ask_read();
                let read = b.next(&w.mem).unwrap();
                w.tell(&mut b);
                b.answered(w.answer(&read), &w.mem);
            }
            let id = b.remove("wrld", &w.mem).unwrap();
            assert_eq!(b.texts(), ["Kept"], "{case}");
            let mut undone = when == "before" && b.undo(id, &w.mem);
            if when != "before" {
                let op = b.next(&w.mem).unwrap();
                assert!(matches!(op, Op::Change { .. }), "{case}");
                undone = when == "out" && b.undo(id, &w.mem);
                let good = done.then(|| w.answer(&op));
                if !(closes && undone) {
                    b.answered(good.filter(|_| status == 200).unwrap_or_else(|| w.no(status)), &w.mem);
                }
                undone |= when == "after" && b.undo(id, &w.mem);
            }
            assert!(undone || status == 403 || (had && earlier && status == 401), "{case}: Undo did nothing");
            assert_eq!(b.texts(), ["Kept", "Wrld"], "{case}: at once");
            if closes {
                // Only while the removal itself is on its way: it may arrive after the next page added the word.
                assert_eq!(b.unsent(), when == "out", "{case}: closing asks");
                b = w.page();
            }
            b.ask_read();
            w.run(&mut b);
            assert_eq!((w.texts(), b.texts()), (vec!["Kept", "Wrld"], vec!["Kept".to_string(), "Wrld".into()]), "{case}");
            assert_eq!((w.waits("ann"), b.unsent()), (0, false), "{case}");
        }
    }
}

/// Taken out and put back while the word itself is on its way up, and that answer is lost.
#[test]
fn r634_removed_and_put_back_while_the_word_is_on_its_way() {
    for (status, done) in [(200, true), (0, true), (0, false), (502, false), (401, false)] {
        for (late, closes) in [(false, false), (false, true), (true, false), (true, true)] {
            let case = format!("{status} {done}, Undo after the answer: {late}, closed: {closes}");
            let mut w = World::new(&["Kept"]);
            let mut b = w.page();
            b.add(&one("Wrld"), &w.mem);
            let op = b.next(&w.mem).unwrap();
            let id = b.remove("wrld", &w.mem).unwrap();
            if !late {
                assert!(b.undo(id, &w.mem), "{case}");
                assert_eq!((w.waits("ann"), b.unsent()), (1, false), "{case}: kept here again");
            }
            let good = done.then(|| w.answer(&op));
            b.answered(good.filter(|_| status == 200).unwrap_or_else(|| w.no(status)), &w.mem);
            if late {
                assert!(b.undo(id, &w.mem), "{case}");
            }
            assert_eq!(b.texts(), ["Kept", "Wrld"], "{case}");
            assert!(!b.unsent(), "{case}");
            if closes {
                b = w.page();
            }
            b.ask_read();
            w.run(&mut b);
            assert_eq!((w.texts(), b.texts().len(), w.waits("ann")), (vec!["Kept", "Wrld"], 2, 0), "{case}");
        }
    }
}

/// Card 632's guard: someone changes their mind up to four times and every answer but the last is lost,
/// whether the server did it or not. Page and server end with the last wish.
#[test]
fn r634_the_last_wish_wins_whatever_got_lost() {
    for (n, done, had, by_undo) in (0..128).map(|i| (1 + i % 4, i / 4 % 8, i & 32 > 0, i & 64 > 0)) {
        let case = format!("{n} wishes, done {done:03b}, there: {had}, with Undo: {by_undo}");
        let mut w = World::new(if had { &["Wrld"] } else { &[] });
        let mut b = w.page();
        let (mut wish, mut removal) = (had, None);
        for step in 0..n {
            wish = !wish;
            if !wish {
                removal = b.remove("wrld", &w.mem);
            } else if !by_undo || !removal.take().is_some_and(|id| b.undo(id, &w.mem)) {
                b.add(&one("Wrld"), &w.mem);
            }
            assert_eq!(b.words().contains_key("wrld"), wish, "{case}: step {step} shows at once");
            if step + 1 < n
                && let Some(op) = b.next(&w.mem)
            {
                if done >> step & 1 > 0 {
                    w.answer(&op).unwrap();
                }
                b.answered(w.no(0), &w.mem);
            }
        }
        w.run(&mut b);
        assert_eq!((w.server.contains_key("wrld"), b.words().contains_key("wrld"), b.unsent()), (wish, wish, false), "{case}");
    }
}

/// Several words refused for good: one message says how many, not only the last one's name.
#[test]
fn r634_several_words_given_up_are_counted() {
    let mut w = World::new(&[]);
    let mut b = w.page();
    b.add(&["Bad1", "Good", "Bad2", "Bad3"].map(Entry::new), &w.mem);
    let mut said = vec![];
    while let Some(op) = b.next(&w.mem) {
        let Op::Change { change, .. } = &op else { panic!("{op:?}") };
        let a = if change.add.iter().any(|e| e.text.starts_with("Bad")) { w.no(400) } else { w.answer(&op) };
        b.answered(a, &w.mem);
        said.extend(b.take_news());
    }
    assert_eq!((w.texts(), said), (vec!["Good"], vec!["3 words were not added to your dictionary. no 400".to_string()]));
}

/// The browser's storage is full: a list is let go only when its words are really kept elsewhere.
#[test]
fn r634_a_full_browser_loses_no_words_without_an_owner() {
    let words = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for says in [true, false] {
        let mut w = World::new(&["Kept"]);
        w.mem.1.set(Some(says));
        assert!(!set_aside(&words(&["stranger"]), &w.mem), "it isn't kept, whatever the browser says");
        w.mem.1.set(None);
        assert!(set_aside(&words(&["kept", "stranger"]), &w.mem));
        w.mem.1.set(Some(says));
        w.page();
        assert_eq!(w.mem.get(COPY).as_deref(), Some("kept\nstranger"), "{says}: still there");
        w.mem.1.set(None);
        w.page();
        assert_eq!((old_words(&w.mem), w.mem.get(COPY)), (words(&["stranger"]), None), "{says}");
    }
}

/// A removal that can't be sent never takes the same word with it that was added after it.
#[test]
fn m634_a_word_added_again_after_a_removal_that_failed() {
    for how in [503, 401, 409] {
        let mut w = World::new(&["Kept"]);
        let mut b = w.page();
        b.add(&one("Wrld"), &w.mem);
        w.fail(&mut b, 0, false);
        b.ask_read();
        b.next(&w.mem).unwrap();
        b.remove("wrld", &w.mem).unwrap();
        b.add(&one("Wrld"), &w.mem).unwrap();
        b.answered(w.no(how), &w.mem);
        assert_eq!((b.texts(), w.waits("ann")), (vec!["Kept".to_string(), "Wrld".into()], 1), "{how}");
        b.ask_read();
        w.run(&mut b);
        assert_eq!(w.texts(), ["Kept", "Wrld"], "{how}");
    }
}

/// The answer to a removal was lost, though it was done. Removed again and put back while the list is
/// read again: the word goes up.
#[test]
fn m634_undo_of_a_second_removal_after_a_lost_answer() {
    let mut w = World::new(&["Kept"]);
    let mut b = w.page();
    let first = b.remove("kept", &w.mem).unwrap();
    w.fail(&mut b, 0, true);
    b.ask_read();
    let read = b.next(&w.mem).unwrap();
    b.undo(first, &w.mem);
    let second = b.remove("kept", &w.mem).unwrap();
    assert!(b.undo(second, &w.mem));
    let a = w.answer(&read);
    b.answered(a, &w.mem);
    w.run(&mut b);
    assert_eq!((w.texts(), b.texts()), (vec!["Kept"], vec!["Kept".to_string()]));
}

/// What the model test found, each in as few steps as it takes. Page and server end with the last wish.
fn same(w: &World, b: &Book, words: &[&str], case: &str) {
    assert_eq!((w.texts(), b.texts()), (words.to_vec(), words.iter().map(|s| s.to_string()).collect()), "{case}");
    assert_eq!((w.waits("ann"), b.unsent()), (0, false), "{case}");
}

/// Before the list is read nobody knows what is there: a removal is sent, a word that was there stays.
#[test]
fn m634_changes_before_the_list_is_read() {
    for undo in [false, true] {
        let mut w = World::new(&["Kept"]);
        let mut b = Book::default();
        b.ask_read();
        let id = b.add(&one("Kept"), &w.mem).unwrap();
        if undo {
            b.undo(id, &w.mem);
        } else {
            b.remove("kept", &w.mem);
        }
        w.run(&mut b);
        same(&w, &b, if undo { &["Kept"] } else { &[] }, &format!("Undo: {undo}"));
    }
}

#[test]
fn m634_undo_of_an_edit_into_another_word() {
    // Into a word that is there, undone while it waits: that one stays.
    let mut w = World::new(&["Fen", "Kita"]);
    let mut b = w.page();
    let id = b.edit("fen", "Kita", &w.mem).unwrap();
    b.undo(id, &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Fen", "Kita"], "undone");
    // Into one that was just taken out: Undo takes it out again.
    b.remove("kita", &w.mem);
    let id = b.edit("fen", "Kita", &w.mem).unwrap();
    b.undo(id, &w.mem);
    assert_eq!(b.texts(), ["Fen"]);
    w.run(&mut b);
    same(&w, &b, &["Fen"], "taken out before");
}

/// The word is on its way in one spelling, and wished in another: Undo brings back what was seen.
#[test]
fn m634_undo_brings_back_the_spelling_that_showed() {
    let mut w = World::new(&[]);
    let mut b = w.page();
    b.add(&one("WRLD"), &w.mem);
    let op = b.next(&w.mem).unwrap();
    b.remove("wrld", &w.mem);
    b.add(&one("Wrld"), &w.mem);
    let id = b.remove("wrld", &w.mem).unwrap();
    let a = w.answer(&op);
    b.answered(a, &w.mem);
    w.run(&mut b);
    same(&w, &b, &[], "removed");
    b.undo(id, &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Wrld"], "undone");
}

/// Several words refused together, one of which is there in another spelling: the other still gets in.
#[test]
fn m634_a_new_spelling_among_refused_words() {
    let mut w = World::new(&["Bad"]);
    let mut b = w.page();
    b.remove("bad", &w.mem);
    b.add(&[Entry::new("BAD"), Entry::new("Good")], &w.mem);
    let mut said = vec![];
    while let Some(op) = b.next(&w.mem) {
        let Op::Change { change, .. } = &op else { panic!("{op:?}") };
        let a = if change.add.iter().any(|e| e.text == "BAD") { w.no(400) } else { w.answer(&op) };
        b.answered(a, &w.mem);
        said.extend(b.take_news());
    }
    assert!(w.server.contains_key("good") && said.iter().any(|n| n.contains("BAD")), "{:?} {said:?}", w.texts());
}

/// A removal was refused, but the word's adding may have been done before that. Removed again: it goes.
#[test]
fn m634_after_a_refusal_the_list_is_not_known() {
    let mut w = World::new(&["Fen"]);
    let mut b = w.page();
    b.add(&one("Zed"), &w.mem);
    w.fail(&mut b, 0, true);
    b.remove("zed", &w.mem);
    w.fail(&mut b, 400, false);
    assert_eq!(b.take_news().as_deref(), Some("\u{201c}Zed\u{201d} was not removed from your dictionary. no 400"));
    assert_eq!(b.texts(), ["Fen", "Zed"]);
    b.remove("zed", &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Fen"], "removed");
    // The same with an edit into a word that is gone by a lost answer.
    let id = b.edit("fen", "Zed", &w.mem).unwrap();
    w.run(&mut b);
    b.remove("zed", &w.mem);
    w.fail(&mut b, 0, true);
    b.undo(id, &w.mem);
    w.later(&mut b);
    same(&w, &b, &["Fen"], "undone");
}

/// An edit that is refused names both words, and the first one stays.
#[test]
fn m634_a_refused_edit_is_said_with_its_words() {
    let mut w = World::new(&["Fen"]);
    let mut b = w.page();
    b.edit("fen", "Zed", &w.mem);
    w.fail(&mut b, 400, false);
    assert_eq!(b.take_news().as_deref(), Some("\u{201c}Fen\u{201d} was not changed to \u{201c}Zed\u{201d}. no 400"));
    w.run(&mut b);
    same(&w, &b, &["Fen"], "refused");
}

/// A refusal that wasn't said yet: closing the page asks first.
#[test]
fn m634_a_refusal_is_said_before_the_page_closes() {
    let w = World::new(&[]);
    let mut b = Book::default();
    b.opened_by("ann", Some("ann-1"), &w.mem);
    let mut w = w;
    b.ask_read();
    w.run(&mut b);
    b.add(&one("Bad"), &w.mem);
    b.add(&one("Good"), &w.mem);
    w.fail(&mut b, 400, false);
    assert_eq!((b.take_news(), b.unsent()), (None, true));
    w.run(&mut b);
    assert!(b.take_news().is_some_and(|n| n.contains("Bad")) && !b.unsent());
}

/// Two tabs share the words that wait: the other one has sent a word this one never did. Removed or
/// undone here, it goes from the account too.
#[test]
fn m634_a_word_that_another_tab_sent() {
    for undo in [false, true] {
        for out in [false, true] {
            let mut w = World::new(&["Kept"]);
            let (mut b, mut other) = (w.page(), w.page());
            let id = b.add(&one("Wrld"), &w.mem).unwrap();
            let op = if out { b.next(&w.mem) } else { None };
            other.ask_read();
            w.run(&mut other);
            assert_eq!(w.texts(), ["Kept", "Wrld"]);
            if undo {
                b.undo(id, &w.mem);
            } else {
                b.remove("wrld", &w.mem);
            }
            if op.is_some() {
                b.answered(w.no(400), &w.mem);
            }
            w.run(&mut b);
            same(&w, &b, &["Kept"], &format!("Undo: {undo}, on its way: {out}"));
        }
    }
}

/// Another tab sees the word on the account and takes it off the shelf, while this one has taken it out
/// and put it back: it waits here again.
#[test]
fn m634_another_tab_reads_while_a_word_is_put_back() {
    let mut w = World::new(&["Kept"]);
    let (mut b, mut other) = (w.page(), w.page());
    let id = b.remove("kept", &w.mem).unwrap();
    let op = b.next(&w.mem).unwrap();
    b.undo(id, &w.mem);
    other.ask_read();
    w.run(&mut other);
    assert_eq!(w.waits("ann"), 0);
    b.next(&w.mem);
    assert_eq!((w.waits("ann"), b.unsent()), (1, true), "it waits, and closing asks while the removal is on its way");
    w.answer(&op).unwrap();
    drop(b);
    let b = w.page();
    same(&w, &b, &["Kept"], "closed before the answer");
}

/// Another tab takes up a word from the shelf that this one is still changing its mind about.
#[test]
fn m634_a_word_with_a_new_spelling_that_another_tab_sent() {
    let mut w = World::new(&["Kept"]);
    let (mut b, mut other) = (w.page(), w.page());
    b.add(&one("WRLD"), &w.mem);
    b.next(&w.mem).unwrap();
    b.remove("wrld", &w.mem);
    b.add(&one("Wrld"), &w.mem);
    other.ask_read();
    w.run(&mut other);
    assert_eq!(w.texts(), ["Kept", "Wrld"]);
    b.answered(w.no(400), &w.mem);
    b.remove("wrld", &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Kept"], "removed");
}

/// This tab took the word over from another one, which has it on its way: a list from before that is no
/// proof that it isn't there.
#[test]
fn m634_a_word_that_another_tab_is_sending() {
    let mut w = World::new(&["Kept"]);
    let (mut b, mut other) = (w.page(), w.page());
    other.add(&one("Wrld"), &w.mem);
    let op = other.next(&w.mem).unwrap();
    b.ask_read();
    let read = b.next(&w.mem).unwrap();
    b.add(&one("Fen"), &w.mem);
    let a = w.answer(&read);
    b.answered(a, &w.mem);
    // Fen goes first.
    let fen = b.next(&w.mem).unwrap();
    let a = w.answer(&fen);
    b.answered(a, &w.mem);
    let a = w.answer(&op);
    other.answered(a, &w.mem);
    b.remove("wrld", &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Fen", "Kept"], "removed");
}

/// A new spelling fails twice: the old one on the account is no sign that another tab changed its mind.
#[test]
fn m634_a_new_spelling_that_failed_goes_on() {
    let mut w = World::new(&["Wrld"]);
    let mut b = w.page();
    b.remove("wrld", &w.mem);
    b.add(&one("WRLD"), &w.mem);
    w.fail(&mut b, 502, false);
    b.ask_read();
    w.later(&mut b);
    same(&w, &b, &["WRLD"], "sent again");
}

/// A removal was done but its answer lost, and then refused. The word shows again until the list is read; an
/// edit into it must not count on that.
#[test]
fn m634_an_edit_into_a_word_that_only_seems_there() {
    let mut w = World::new(&["Fen", "Zed"]);
    let mut b = w.page();
    b.remove("zed", &w.mem);
    w.fail(&mut b, 0, true);
    b.due(0.0, false);
    b.due(99.0, false);
    w.fail(&mut b, 400, false);
    assert_eq!((w.texts(), b.texts()), (vec!["Fen"], vec!["Fen".to_string(), "Zed".into()]));
    b.edit("fen", "Zed", &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Zed"], "edited");
}

/// Another device added the word just before: Undo here leaves it.
#[test]
fn m634_undo_leaves_what_another_device_added_first() {
    let mut w = World::new(&["Kept"]);
    let mut b = w.page();
    w.server.insert(key("Zed"), Entry::new("Zed"));
    let id = b.add(&one("Zed"), &w.mem).unwrap();
    w.run(&mut b);
    b.undo(id, &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Kept", "Zed"], "undone");
}

/// Another device took a word out that still shows here. An edit into it asks for it too.
#[test]
fn m634_an_edit_into_a_word_that_another_device_removed() {
    let mut w = World::new(&["Fen", "Kita"]);
    let mut b = w.page();
    w.server.remove("kita");
    b.edit("fen", "Kita", &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Kita"], "edited");
}

/// Another tab has a word on its way that this one removes: it is taken out on the account too.
#[test]
fn m634_a_word_removed_while_another_tab_sends_it() {
    let mut w = World::new(&["Kept"]);
    let mut b = w.page();
    b.add(&one("Wrld"), &w.mem);
    let mut other = w.just_read();
    let op = other.next(&w.mem).unwrap();
    assert!(matches!(op, Op::Change { .. }), "{op:?}");
    b.remove("wrld", &w.mem);
    assert!(b.unsent());
    let a = w.answer(&op);
    other.answered(a, &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Kept"], "removed");
}

/// The word an edit makes waits here from another tab, which has taken it back meanwhile: the edit still counts.
#[test]
fn m634_an_edit_into_a_word_that_another_tab_took_back() {
    let mut w = World::new(&["Wrld"]);
    let mut other = w.page();
    other.add(&one("Fen"), &w.mem);
    let mut b = w.just_read();
    assert_eq!(b.texts(), ["Fen", "Wrld"], "taken over");
    other.remove("fen", &w.mem);
    w.run(&mut other);
    b.edit("wrld", "Fen", &w.mem);
    w.run(&mut b);
    same(&w, &b, &["Fen"], "edited");
}

#[test]
fn s634_several_words_go_and_come_back_in_one_change() {
    let (mut w, mut b) = (World::new(&["Fenwick", "Kita", "NHS"]), Book::default());
    b.ask_read();
    w.run(&mut b);
    assert_eq!(b.remove_all(&["gone".into()], &w.mem), None, "nothing to remove");
    let id = b.remove_all(&["fenwick".into(), "NHS".into(), "gone".into()], &w.mem).unwrap();
    assert_eq!(b.texts(), ["Kita"], "at once");
    assert!(b.pending());
    assert_eq!(w.run(&mut b), 1, "one request");
    assert!(!b.pending());
    assert_eq!(w.server.len(), 1);
    assert!(b.undo(id, &w.mem));
    w.run(&mut b);
    assert_eq!(b.texts(), ["Fenwick", "Kita", "NHS"]);
    assert_eq!(w.server.len(), 3);
}

#[test]
fn s634_a_word_is_new_until_its_day_is_known() {
    let (mut w, mut b) = (World::new(&["old"]), Book::default());
    b.ask_read();
    w.run(&mut b);
    b.add(&[Entry::new("Fenwick")], &w.mem);
    assert!(b.is_new("fenwick") && !b.is_new("old"));
    let old = b.remove("old", &w.mem).unwrap();
    b.undo(old, &w.mem);
    assert!(!b.is_new("old"), "put back: it has no day, but it isn't new");
    w.run(&mut b);
    assert!(!b.is_new("fenwick"));
}

#[test]
fn s634_without_an_account_undo_says_what_no_longer_fits() {
    let mut b = Book::no_account();
    b.add(&(0..MAX_WORDS).map(|i| Entry::new(&format!("w{i}"))).collect::<Vec<_>>(), &Nowhere);
    let id = b.remove_all(&["w1".into(), "w2".into()], &Nowhere).unwrap();
    b.add(&[Entry::new("new")], &Nowhere);
    assert_eq!(b.take_news(), None);
    b.undo(id, &Nowhere);
    assert_eq!(b.words().len(), MAX_WORDS);
    assert!(b.take_news().unwrap().contains("One word was left out"));
}

/// Signed out with many words waiting: [`Book::next`] is asked in every frame.
#[test]
fn s634_what_waits_is_read_again_only_when_it_changed() {
    let mut w = World::new(&[]);
    let mut b = w.page();
    b.add(&one("first"), &w.mem);
    w.fail(&mut b, 401, false);
    b.next(&w.mem);
    PARSED.set(0);
    for _ in 0..50 {
        assert_eq!(b.next(&w.mem), None);
    }
    assert_eq!(PARSED.get(), 0);
    // Another tab takes words off, each time back to what was there before: they are put there again.
    let shelf = shelf_name(&id("ann"));
    let before = w.mem.get(&shelf);
    b.add(&one("second"), &w.mem);
    let both = w.mem.get(&shelf);
    for there in [before, None, None] {
        w.mem.set(&shelf, there.as_deref());
        b.next(&w.mem);
        assert_eq!(w.mem.get(&shelf), both);
        b.next(&w.mem);
    }
}
