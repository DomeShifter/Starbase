//! Card 546: what a page keeps in the browser, on a store that can be full, with several tabs, visits
//! and people. Each history that lost words before is one test.
#![allow(clippy::unwrap_used, reason = "tests")]

use super::{Keeping, Kept, Made, Owner, Store, Whose, owner, person};
use crate::save::{Unsent, unsent_key};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// Tue 2026-12-01 14:05 UTC, in milliseconds.
const T: f64 = 1_796_133_900_000.0;
const MINUTE: f64 = 60_000.0;
const DAY: f64 = 86_400_000.0;

/// `localStorage`: refuses what goes over `room` characters, and then keeps what was there.
struct Fake {
    map: RefCell<BTreeMap<String, String>>,
    room: usize,
}

impl Store for Fake {
    fn keys(&self) -> Vec<String> {
        self.map.borrow().keys().cloned().collect()
    }
    fn get(&self, key: &str) -> Option<String> {
        self.map.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, text: &str) -> bool {
        let mut map = self.map.borrow_mut();
        let others: usize = map.iter().filter(|(k, _)| *k != key).map(|(k, v)| k.len() + v.len()).sum();
        let fits = others + key.len() + text.len() <= self.room;
        if fits {
            map.insert(key.into(), text.into());
        }
        fits
    }
    fn remove(&self, key: &str) {
        self.map.borrow_mut().remove(key);
    }
}

impl Fake {
    fn new() -> Self {
        Fake { map: RefCell::default(), room: 100_000 }
    }

    /// The words of every copy, sorted.
    fn words(&self) -> Vec<String> {
        let mut all: Vec<String> = self.map.borrow().values().map(|t| words(&Unsent::parse(t).unwrap())).collect();
        all.sort();
        all
    }
}

fn whose(user: &str) -> Whose {
    Whose { app: "docs", owner: owner(Some(format!("id-{user}")), true, false), name: Some(user.into()), file: "f1".into() }
}

fn copy(text: &str, at_ms: f64) -> Unsent {
    Unsent { at: at_ms / 1000.0, version: "v1".into(), name: "Plan.docx".into(), bytes: text.as_bytes().to_vec(), comments_only: false }
}

fn words(u: &Unsent) -> String {
    String::from_utf8(u.bytes.clone()).unwrap()
}

/// What the question on the page is about.
fn offered(p: &Kept) -> Option<String> {
    p.offered.as_ref().map(|o| words(&o.1))
}

/// `text` is saved, and the server can't be reached.
fn fails(p: &mut Kept, store: &Fake, text: &str, at_ms: f64) -> Made {
    let made = p.made(at_ms);
    p.answered(true);
    p.keep(store, Some(&whose("ann")), &copy(text, at_ms), made);
    made
}

/// `ann` opens the file at `now` (ms).
fn opens(store: &Fake, now: f64) -> Kept {
    let mut p = Kept::default();
    p.look(store, &whose("ann"));
    p.bar(now, false, false, 0);
    p
}

/// Two tabs on one file: what one saves never takes the other's kept words.
#[test]
fn s546_a_save_in_one_tab_leaves_the_other_tabs_copy() {
    let store = Fake::new();
    let mut b = opens(&store, T);
    let mut a = opens(&store, T);
    fails(&mut a, &store, "from a", T);
    drop(a);
    let made = b.made(T + MINUTE);
    b.confirmed(&store, made.turn);
    assert_eq!(store.words(), ["from a"]);
    assert_eq!(offered(&opens(&store, T + MINUTE)).as_deref(), Some("from a"));
}

/// Both tabs offline: both copies stay, and both are offered, the newest first.
#[test]
fn s546_two_tabs_keep_two_copies() {
    let store = Fake::new();
    let (mut a, mut b) = (opens(&store, T), opens(&store, T));
    fails(&mut a, &store, "from a", T + MINUTE);
    fails(&mut b, &store, "from b", T);
    assert_eq!(store.words(), ["from a", "from b"]);
    let mut c = opens(&store, T + DAY);
    assert_eq!(offered(&c).as_deref(), Some("from a"));
    c.discard(&store);
    assert_eq!(offered(&c).as_deref(), Some("from b"), "the next one");
    assert_eq!(store.words(), ["from b"], "only the one shown");
}

/// An earlier copy still waits for its answer when the page goes offline: neither replaces the other.
#[test]
fn s546_an_earlier_copy_waits_while_the_page_goes_offline() {
    let store = Fake::new();
    fails(&mut opens(&store, T), &store, "earlier", T);
    let mut p = opens(&store, T + DAY);
    fails(&mut p, &store, "today", T + DAY);
    assert_eq!(store.words(), ["earlier", "today"]);
    assert_eq!(offered(&p).as_deref(), Some("earlier"));
    // Discard is about the copy shown: this visit's stays, and the bar may go on saying so.
    p.discard(&store);
    assert_eq!(store.words(), ["today"]);
    assert_eq!(p.keeping(false, false), Keeping::All);
    assert_eq!(offered(&p), None);
}

/// A request that hung for five minutes: the time is when the words were typed.
#[test]
fn s546_the_time_is_when_the_words_were_typed() {
    use crate::{
        save::Reply,
        save_queue::{Answer, Saves},
        save_rules::Save,
    };
    let store = Fake::new();
    let mut p = opens(&store, T);
    let mut saves = Saves::default();
    let first = saves.queue(Save { bytes: b"typed at five past".to_vec(), base: "v1".into(), made: p.made(T) }).unwrap();
    let ten_past = T + 5.0 * MINUTE;
    let made = first.made;
    assert_eq!(saves.answered(first, Answer::TryAgain(Reply::Offline("no answer".into())), ten_past / 1000.0), None);
    let again = saves.due(ten_past / 1000.0 + 2.0, false).unwrap();
    assert_eq!(again.made, made, "however often it is tried");
    p.answered(true);
    p.keep(&store, Some(&whose("ann")), &copy("typed at five past", again.made.at() * 1000.0), again.made);
    assert!(p.bar(ten_past, true, false, 0).unwrap().contains("Changes up to 14:05 are kept"));
    assert_eq!(opens(&store, ten_past).question(ten_past / 1000.0, 0).unwrap(), "Unsent changes found, up to today 14:05.");
    // What becomes a copy beside the file keeps its time and turn too.
    saves.answered(again, Answer::Refused, 0.0);
    saves.put_aside(false);
    assert_eq!(saves.aside_made(), Some(made));
}

/// While the page is offline the bar says so; the question about an earlier copy comes back afterwards.
#[test]
fn s546_a_waiting_question_does_not_hide_that_the_page_is_offline() {
    let store = Fake::new();
    fails(&mut opens(&store, T), &store, "earlier", T);
    let mut p = opens(&store, T + DAY);
    let now = (T + DAY) / 1000.0;
    assert!(p.question(now, 0).is_some());
    let made = fails(&mut p, &store, "today", T + DAY);
    assert_eq!(p.question(now, 0), None);
    assert!(p.bar(T + DAY, false, false, 0).unwrap().starts_with("Offline."));
    p.answered(false);
    p.confirmed(&store, made.turn);
    assert!(p.question(now, 0).is_some(), "asked again");
    assert_eq!(p.bar(T + DAY, false, false, 0), None);
}

/// Somebody else signed in before `api/info` answered: the copies are the page's person's.
#[test]
fn s546_the_page_is_the_person_it_was_loaded_for() {
    let some = |s: &str| Some(s.to_string());
    assert_eq!(person(some("ann"), some("bob")), some("ann"));
    assert_eq!(person(some("ann"), None), some("ann"), "api/info failed");
    assert_eq!(person(None, some("ann")), some("ann"), "sign-in switched off");
    assert_eq!(person(None, None), None);
}

/// A username may hold a dot: `ann` never finds `ann.b`'s copies, nor one file another's.
#[test]
fn s546_a_name_with_a_dot_is_another_person() {
    let store = Fake::new();
    let mut p = Kept::default();
    let made = p.made(T);
    let mut other = |w: Whose| p.keep(&store, Some(&w), &copy("not ann's f1", T), made);
    other(whose("ann.b"));
    assert_eq!(offered(&opens(&store, T)), None);
    let mut dotted = Kept::default();
    dotted.look(&store, &whose("ann.b"));
    assert!(dotted.offered.is_some());
    // Nor anything else that begins the same.
    for (user, file) in [("ann", "f12"), ("ann2", "f1"), ("an", "f1")] {
        let store = Fake::new();
        let mut p = Kept::default();
        let made = p.made(T);
        p.keep(&store, Some(&Whose { file: file.into(), ..whose(user) }), &copy("x", T), made);
        assert_eq!(offered(&opens(&store, T)), None, "{user} {file}");
    }
    store.set(&unsent_key("docs", "ann.b", "f1"), &copy("old", T).to_text());
    assert_eq!(offered(&opens(&store, T)), None, "nor under the old key");
}

/// A copy a version before this one kept: found, offered, and gone only once it is answered.
#[test]
fn s546_copies_of_earlier_versions_are_offered_once() {
    let store = Fake::new();
    let old = unsent_key("docs", "ann", "f1");
    assert_eq!(old, "starbase.unsent.docs.ann.f1");
    store.set(&old, &copy("old version", T).to_text());
    let mut p = opens(&store, T + DAY);
    assert_eq!(offered(&p).as_deref(), Some("old version"));
    let made = p.made(T + DAY);
    p.confirmed(&store, made.turn);
    fails(&mut p, &store, "today", T + DAY);
    assert_eq!(store.words(), ["old version", "today"], "never deleted unasked");
    p.discard(&store);
    assert_eq!(store.words(), ["today"]);
    assert_eq!(store.get(&old), None);
}

/// What can't be read is left; what can is offered, however old: only Discard and Send clear it.
#[test]
fn s546_looking_deletes_nothing() {
    for (text, shown) in [
        ("v9\nfrom a newer version".to_string(), false),
        (copy("a year old", T - 365.0 * DAY).to_text(), true),
        (copy("the clock ran ahead", T + 40.0 * DAY).to_text(), true),
    ] {
        for key in [unsent_key("docs", "ann", "f1"), "starbase.unsent.docs/ann/f1/abc".to_string()] {
            let store = Fake::new();
            store.set(&key, &text);
            let mut p = opens(&store, T);
            assert_eq!(p.offered.is_some(), shown, "{key}: {text}");
            let made = p.made(T);
            p.confirmed(&store, made.turn);
            assert_eq!(store.get(&key).as_ref(), Some(&text), "{key}");
            p.discard(&store);
            assert_eq!(store.get(&key).is_none(), shown, "{key}: {text}");
        }
    }
}

/// No room: never "kept". With an older copy it says up to when, and that copy stays.
#[test]
fn s546_refused_is_never_called_kept() {
    let store = Fake { room: 0, ..Fake::new() };
    let mut p = opens(&store, T);
    fails(&mut p, &store, "too much", T);
    assert_eq!(p.keeping(false, false), Keeping::Nothing);
    assert_eq!(p.bar(T, false, false, 0).unwrap(), "Offline. Your changes are only in this tab. Keep it open until they're sent.");

    let store = Fake { room: 200, ..Fake::new() };
    let mut p = opens(&store, T);
    fails(&mut p, &store, "a little", T);
    assert_eq!(p.keeping(false, false), Keeping::All);
    fails(&mut p, &store, &"x".repeat(500), T + 9.0 * MINUTE);
    assert_eq!(p.keeping(false, false), Keeping::UpTo(T / 1000.0));
    assert!(p.bar(T + 9.0 * MINUTE, false, false, 0).unwrap().contains("up to 14:05 are kept in this browser, newer ones only in this tab"));
    assert_eq!(store.words(), ["a little"]);
    // Room again: all of it.
    fails(&mut p, &store, "b", T + 10.0 * MINUTE);
    assert_eq!(p.keeping(false, false), Keeping::All);
}

/// Whoever waits with a save asks whether its words are in this browser (card 495).
#[test]
fn s495_keep_says_whether_the_words_are_here() {
    let store = Fake { room: 200, ..Fake::new() };
    let ann = whose("ann");
    let mut p = opens(&store, T);
    let (first, second) = (p.made(T), p.made(T + MINUTE));
    assert!(!p.keep(&store, None, &copy("one", T), first), "nobody known");
    assert!(p.keep(&store, Some(&ann), &copy("one", T), first));
    assert!(!p.keep(&store, Some(&ann), &copy(&"x".repeat(500), T), second), "no room, and the copy there is older");
    assert_eq!(store.words(), ["one"]);
    assert!(p.keep(&store, Some(&ann), &copy("one two", T), second));
    assert!(p.keep(&store, Some(&ann), &copy("one", T), first), "a newer copy has them too");
    assert_eq!(store.words(), ["one two"]);
}

/// Nobody known, or no file yet: nothing is kept, and the bar says so.
#[test]
fn s546_without_a_person_nothing_is_kept() {
    let store = Fake::new();
    let mut p = Kept::default();
    let made = p.made(T);
    p.answered(true);
    p.keep(&store, None, &copy("whose?", T), made);
    assert_eq!((store.keys().len(), p.keeping(false, false)), (0, Keeping::Nothing));
}

/// Words typed a moment ago are in no copy yet, and the bar never says they are; it says "kept" again
/// only after a second, not at every pause.
#[test]
fn s546_words_just_typed_are_not_called_kept() {
    let store = Fake::new();
    let mut p = opens(&store, T);
    fails(&mut p, &store, "one", T);
    let all = |p: &mut Kept, at: f64, typing| p.bar(at, typing, false, 0).unwrap().starts_with("Offline. Your changes are kept in this browser.");
    assert!(all(&mut p, T, false));
    assert!(!all(&mut p, T + 1.0, true), "at once");
    assert!(!all(&mut p, T + 1990.0, true), "the bar is drawn all along");
    fails(&mut p, &store, "one two", T + 2000.0);
    assert!(!all(&mut p, T + 2000.0, false));
    assert!(!all(&mut p, T + 2900.0, true), "typing goes on: no blink in between");
    assert!(!all(&mut p, T + 3800.0, false));
    assert!(all(&mut p, T + 3900.0, false));
    // A save handed over but not kept yet counts as typing.
    p.made(T + 5000.0);
    assert!(!all(&mut p, T + 5000.0, false));
    // An older save waits to become a copy beside the file: this visit's copy doesn't hold it.
    assert_eq!(p.keeping(false, true), Keeping::Nothing);
}

/// Saves answered out of step with what was typed since: the newest kept words stay.
#[test]
fn s546_an_older_saves_answer_leaves_the_newer_copy() {
    let store = Fake::new();
    let mut p = opens(&store, T);
    let first = fails(&mut p, &store, "one", T);
    let second = fails(&mut p, &store, "one two", T + MINUTE);
    // The first one's try fails again.
    p.keep(&store, Some(&whose("ann")), &copy("one", T), first);
    assert_eq!(store.words(), ["one two"]);
    p.confirmed(&store, first.turn);
    assert_eq!(store.words(), ["one two"], "not on the server yet");
    p.confirmed(&store, second.turn);
    assert!(store.words().is_empty());
}

/// The clock is set back an hour while offline: the order of the saves still counts, not the time.
#[test]
fn s546_a_clock_set_back_changes_nothing() {
    let store = Fake::new();
    let mut p = opens(&store, T);
    let first = fails(&mut p, &store, "one", T);
    fails(&mut p, &store, "one two", T - 60.0 * MINUTE);
    assert_eq!((store.words(), p.keeping(false, false)), (vec!["one two".to_string()], Keeping::All));
    p.confirmed(&store, first.turn);
    assert_eq!(store.words(), ["one two"]);
    p.answered(true);
    p.bar(T, true, false, 0);
    assert!(p.bar(T - 60.0 * MINUTE, false, false, 0).unwrap().contains("Your changes are kept"), "not for an hour");
}

/// What this visit kept is not an earlier visit's, however late the page looks; it looks once.
#[test]
fn s546_a_page_is_not_asked_about_its_own_copy() {
    let store = Fake::new();
    let mut p = Kept::default();
    let made = fails(&mut p, &store, "mine", T);
    p.look(&store, &whose("ann"));
    assert_eq!(offered(&p), None);
    fails(&mut opens(&store, T), &store, "from b", T);
    p.look(&store, &whose("ann"));
    assert_eq!(offered(&p), None);
    p.confirmed(&store, made.turn);
    assert_eq!(store.words(), ["from b"]);
}

/// A newer version of Starbase wrote over the copy shown: Discard leaves what it can't read.
#[test]
fn s546_discard_leaves_what_it_did_not_show() {
    let store = Fake::new();
    fails(&mut opens(&store, T), &store, "earlier", T);
    let mut p = opens(&store, T);
    let key = store.keys().remove(0);
    store.set(&key, "v9\nfrom a newer version");
    p.discard(&store);
    assert_eq!((store.get(&key).unwrap().as_str(), offered(&p)), ("v9\nfrom a newer version", None));
}

/// Send: the copy goes only once the server has it. Could not be opened: offered again.
#[test]
fn s546_a_sent_copy_goes_once_it_is_on_the_server() {
    let store = Fake::new();
    fails(&mut opens(&store, T), &store, "first", T);
    fails(&mut opens(&store, T), &store, "second", T + MINUTE);
    let mut p = opens(&store, T + DAY);
    assert_eq!(p.take(&store).as_ref().map(words).as_deref(), Some("second"));
    p.give_back();
    assert_eq!(offered(&p).as_deref(), Some("second"), "could not be opened");
    p.take(&store);
    // The page's own save, on its way while the copy asked for its password.
    let own = p.made(T + DAY);
    p.confirmed(&store, own.turn);
    assert_eq!(store.words(), ["first", "second"]);
    assert!(!p.sending());
    p.on_page();
    assert!(p.sending());
    let made = fails(&mut p, &store, "second and more", T + DAY);
    assert_eq!(store.words(), ["first", "second and more"], "still kept, and once");
    assert!(p.sending());
    p.confirmed(&store, made.turn);
    assert_eq!(store.words(), ["first"]);
    assert_eq!(offered(&p).as_deref(), Some("first"));
}

/// Another tab, still open, kept newer words in its copy after it was shown or sent here: they stay.
#[test]
fn s546_newer_words_in_another_tabs_copy_are_never_deleted() {
    let store = Fake::new();
    let mut a = opens(&store, T);
    fails(&mut a, &store, "one", T);
    let mut p = opens(&store, T);
    fails(&mut a, &store, "one two", T + MINUTE);
    p.discard(&store);
    assert_eq!((store.words(), offered(&p).as_deref()), (vec!["one two".to_string()], Some("one two")));
    assert_eq!(p.take(&store).as_ref().map(words).as_deref(), Some("one two"), "as it is now");
    p.on_page();
    let made = p.made(T + MINUTE);
    fails(&mut a, &store, "one two three", T + 2.0 * MINUTE);
    p.confirmed(&store, made.turn);
    assert_eq!(store.words(), ["one two three"]);
}

/// Sent, and the server can't be reached: this visit's copy holds the words now. Not when that was
/// refused, nor what the copy's own tab has kept there since.
#[test]
fn s546_a_send_that_was_cut_off_leaves_one_copy() {
    let sent = |room, newer: bool| {
        let store = Fake { room, ..Fake::new() };
        let mut a = opens(&store, T);
        fails(&mut a, &store, "one", T);
        let mut p = opens(&store, T);
        p.take(&store);
        p.on_page();
        if newer {
            fails(&mut a, &store, "one two", T + MINUTE);
        }
        fails(&mut p, &store, "one", T);
        store.words()
    };
    assert_eq!(sent(1000, false), ["one"]);
    assert_eq!(sent(1000, true), ["one", "one two"]);
    assert_eq!(sent(120, false), ["one"], "no room for a second one: the first stays");
}

/// Everything is on the server, though no save was answered: a copy beside the file was made.
#[test]
fn s546_the_offline_bar_goes_when_all_is_saved() {
    let store = Fake::new();
    let mut p = opens(&store, T);
    let made = fails(&mut p, &store, "one", T);
    p.put_aside(made.turn);
    p.confirmed(&store, made.turn);
    assert_eq!(p.bar(T, false, false, 0), None);
    assert!(store.words().is_empty());
}

/// After a Restore the words typed offline are to become a copy beside the file, which fails: they stay
/// kept, whatever is typed, kept and saved meanwhile, until that copy is made.
#[test]
fn s546_words_put_aside_stay_kept_until_their_copy_is_made() {
    let store = Fake::new();
    let mut p = opens(&store, T);
    let old = fails(&mut p, &store, "before the restore", T);
    p.put_aside(old.turn);
    let made = fails(&mut p, &store, "after it", T + MINUTE);
    assert_eq!(store.words(), ["after it", "before the restore"]);
    p.confirmed(&store, made.turn);
    assert_eq!(store.words(), ["before the restore"]);
    p.confirmed(&store, old.turn);
    assert!(store.words().is_empty());
    // The same for a copy of an earlier visit, sent just before.
    fails(&mut opens(&store, T), &store, "earlier", T);
    let mut p = opens(&store, T);
    p.take(&store);
    p.on_page();
    let old = p.made(T);
    p.put_aside(old.turn);
    let made = p.made(T + MINUTE);
    p.confirmed(&store, made.turn);
    assert_eq!(store.words(), ["earlier"]);
}

/// The tab a copy came from has sent it itself: the question goes, and Send finds nothing.
#[test]
fn s546_a_copy_sent_by_its_own_tab_is_not_sent_twice() {
    let store = Fake::new();
    let mut a = opens(&store, T);
    let made = fails(&mut a, &store, "from a", T);
    let mut p = opens(&store, T);
    let mut q = opens(&store, T);
    assert!(!p.changed(&store), "something else changed");
    assert_eq!(offered(&p).as_deref(), Some("from a"));
    a.confirmed(&store, made.turn);
    assert!(p.changed(&store));
    assert_eq!(offered(&p), None);
    assert_eq!(q.take(&store), None);
    assert_eq!(offered(&q), None);
}

/// A visit's own copy discarded from another tab is not called kept any more.
#[test]
fn s546_a_copy_discarded_elsewhere_is_not_called_kept() {
    let store = Fake::new();
    let mut a = opens(&store, T);
    fails(&mut a, &store, "from a", T);
    assert!(!a.changed(&store));
    assert_eq!(a.keeping(false, false), Keeping::All);
    opens(&store, T).discard(&store);
    a.changed(&store);
    assert_eq!(a.keeping(false, false), Keeping::Nothing);
}

/// A commenter's document is opened again without the words that could not be saved: they stay kept.
#[test]
fn s546_words_dropped_from_the_page_stay_kept() {
    let store = Fake::new();
    let mut p = opens(&store, T);
    fails(&mut p, &store, "a comment", T);
    p.let_go();
    let made = fails(&mut p, &store, "another", T + MINUTE);
    p.confirmed(&store, made.turn);
    assert_eq!(store.words(), ["a comment"]);
    let mut p = opens(&store, T);
    p.take(&store);
    p.on_page();
    p.let_go();
    let made = p.made(T + MINUTE);
    p.confirmed(&store, made.turn);
    assert_eq!(store.words(), ["a comment"], "nor one that was sent");
}

/// The page goes on with another file (a copy, a new `.docx`): one copy still, under that file, and
/// what waited for the first file is offered there.
#[test]
fn s546_the_copy_follows_the_page_to_another_file() {
    let store = Fake::new();
    fails(&mut opens(&store, T), &store, "earlier", T);
    let mut p = opens(&store, T);
    fails(&mut p, &store, "one", T);
    p.other_file();
    let made = p.made(T + MINUTE);
    p.keep(&store, Some(&Whose { file: "f2".into(), ..whose("ann") }), &copy("one two", T + MINUTE), made);
    assert_eq!(store.words(), ["earlier", "one two"]);
    assert_eq!(offered(&p), None);
    assert_eq!(offered(&opens(&store, T)).as_deref(), Some("earlier"));
}

/// Every page load is a visit of its own.
#[test]
fn s546_visits_differ() {
    assert_ne!(Kept::default().visit, Kept::default().visit);
}

/// `whose` with the account's id `id` (`""`: not known) under the username `name`.
fn account(id: &str, name: &str) -> Whose {
    Whose { owner: owner(Some(id.to_string()).filter(|i| !i.is_empty()), true, false), ..whose(name) }
}

/// What the page of a file that can't be opened lists.
fn listed(store: &Fake, whose: &Whose) -> Vec<String> {
    Kept::all(store, whose).iter().map(words).collect()
}

fn keeps(store: &Fake, whose: &Whose, text: &str, at_ms: f64) {
    let mut p = Kept::default();
    let made = p.made(at_ms);
    p.keep(store, Some(whose), &copy(text, at_ms), made);
}

/// Card 647: a file that can't be opened still gives back what this browser kept for the account.
#[test]
fn all_copies_of_a_file_can_be_read_without_touching_them() {
    let store = Fake::new();
    let (ada, bob) = (account("a1", "ada"), account("b2", "bob"));
    keeps(&store, &ada, "older", T);
    keeps(&store, &ada, "newest", T + MINUTE);
    keeps(&store, &bob, "somebody else's", T);
    keeps(&store, &Whose { file: "f2".into(), ..ada.clone() }, "another file's", T);
    let key = store.keys().into_iter().find(|k| k.contains("a1/f1")).unwrap();
    assert!(store.set(&(key + "d"), "not a copy"));
    let before = store.map.borrow().clone();
    assert_eq!(listed(&store, &ada), ["newest", "older"]);
    assert_eq!(listed(&store, &bob), ["somebody else's"]);
    assert_eq!(listed(&store, &account("c3", "cy")), Vec::<String>::new());
    assert_eq!(*store.map.borrow(), before, "only read");
}

/// A kept copy belongs to the account that typed it, whatever that account or another one is called.
#[test]
fn a_kept_copy_belongs_to_the_account_that_typed_it() {
    let store = Fake::new();
    keeps(&store, &account("a1", "ann"), "typed by a1", T);
    let later = account("z9", "ann");
    assert_eq!(listed(&store, &later), Vec::<String>::new(), "another account");
    let mut p = Kept::default();
    p.look(&store, &later);
    assert_eq!(offered(&p), None, "nor when the file is open");
    let renamed = account("a1", "anna");
    assert_eq!(listed(&store, &renamed), ["typed by a1"], "the same account under a new name");
    let mut p = Kept::default();
    p.look(&store, &renamed);
    assert_eq!(offered(&p).as_deref(), Some("typed by a1"));
}

/// Copies of earlier versions name no account: they stay, are not listed for a file that can't be opened,
/// and are offered when it is open. Kept again, they are the account's.
#[test]
fn a_copy_without_an_account_waits_until_the_file_is_open() {
    for old in [unsent_key("docs", "ann", "f1"), "starbase.unsent.docs/ann/f1/abc".to_string()] {
        let store = Fake::new();
        store.set(&old, &copy("old", T).to_text());
        let ann = account("a1", "ann");
        assert_eq!(listed(&store, &ann), Vec::<String>::new(), "{old}");
        assert_eq!(store.words(), ["old"], "and it is still there");
        let mut p = opens_as(&store, &ann);
        assert_eq!(offered(&p).as_deref(), Some("old"), "{old}");
        p.take(&store);
        p.on_page();
        let made = p.made(T + MINUTE);
        p.keep(&store, Some(&ann), &copy("old and more", T + MINUTE), made);
        assert_eq!((store.words(), store.get(&old)), (vec!["old and more".to_string()], None));
        assert_eq!(listed(&store, &ann), ["old and more"], "{old}");
    }
}

fn opens_as(store: &Fake, whose: &Whose) -> Kept {
    let mut p = Kept::default();
    p.look(store, whose);
    p
}

/// The server did not say which account it is: nothing is listed. What is typed is still kept, and offered
/// once the file is open.
#[test]
fn without_an_account_id_nothing_is_listed() {
    let store = Fake::new();
    let unknown = account("", "ann");
    keeps(&store, &account("a1", "ann"), "typed by a1", T);
    keeps(&store, &unknown, "typed by nobody known", T);
    assert_eq!(store.words().len(), 2);
    assert_eq!(listed(&store, &unknown), Vec::<String>::new());
    assert_eq!(listed(&store, &account("a1", "ann")), ["typed by a1"]);
    assert_eq!(offered(&opens_as(&store, &unknown)).as_deref(), Some("typed by nobody known"));
}

/// Sign-in switched off: one fixed place, which no account reads, not even one called "none".
#[test]
fn without_accounts_copies_have_their_own_place() {
    let store = Fake::new();
    assert_eq!(owner(None, true, true), None, "a name alone is no account");
    assert_eq!(owner(None, false, false), None, "nothing heard yet");
    let nobody = Whose { owner: owner(None, false, true), name: None, ..whose("") };
    assert_eq!(nobody.owner, Some(Owner::NoAccounts));
    keeps(&store, &nobody, "no accounts", T);
    keeps(&store, &account("none", "none"), "an account's", T);
    assert_eq!(listed(&store, &nobody), ["no accounts"]);
    assert_eq!(listed(&store, &account("none", "none")), ["an account's"]);
    assert_eq!(offered(&opens_as(&store, &nobody)).as_deref(), Some("no accounts"));
    assert_eq!(offered(&opens_as(&store, &account("", "none"))), None);
}

/// Which copy a press on the bar is for: the next one, and newer words in the same one, are another.
#[test]
fn each_copy_offered_has_its_own_number() {
    let store = Fake::new();
    let ann = account("a1", "ann");
    let mut writer = Kept::default();
    let made = writer.made(T + MINUTE);
    writer.keep(&store, Some(&ann), &copy("newest", T + MINUTE), made);
    keeps(&store, &ann, "older", T);
    let mut page = opens_as(&store, &ann);
    let first = page.about();
    assert_eq!(page.about(), first, "it stays the same while nothing changes");
    let made = writer.made(T + 2.0 * MINUTE);
    writer.keep(&store, Some(&ann), &copy("newest and more", T + 2.0 * MINUTE), made);
    page.changed(&store);
    let newer = page.about();
    assert_eq!(offered(&page).as_deref(), Some("newest and more"));
    page.discard(&store);
    assert_eq!(offered(&page).as_deref(), Some("older"));
    assert!(first != newer && newer != page.about() && first != page.about());
}

#[path = "unsent_random_tests.rs"]
mod random;
