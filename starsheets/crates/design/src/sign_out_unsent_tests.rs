//! Card 542: signing out while a document has changes in this browser that weren't sent. The question, what a yes
//! deletes, and what another open page may keep after it.
#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]
use super::half_written::{
    Draft, Here, Refused, SignOutQuestion, SignedIn, ThisDocument, agreed_to, asks_on_leaving, could_not, deletes, signed_out,
};
use crate::save::{Unsent, unsent_key};
use crate::ui::{Look, message_bar};
use crate::unsent::{Keeping, Kept, Left, Made, Me, Owner, Sends, Store, Whose, delete, left, listed};
use egui::{Key, TextBuffer as _};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// `localStorage`, with room for so many characters.
struct Fake(RefCell<BTreeMap<String, String>>, Cell<usize>);

impl Store for Rc<Fake> {
    fn keys(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }
    fn get(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, text: &str) -> bool {
        let others: usize = self.0.borrow().iter().filter(|(k, _)| *k != key).map(|(k, v)| k.len() + v.len()).sum();
        let fits = others + key.len() + text.len() <= self.1.get();
        if fits {
            self.0.borrow_mut().insert(key.into(), text.into());
        }
        fits
    }
    fn remove(&self, key: &str) {
        self.0.borrow_mut().remove(key);
    }
}

fn store() -> Rc<Fake> {
    Rc::new(Fake(RefCell::default(), Cell::new(1_000_000)))
}

fn me(name: &str) -> Me {
    Me { account: Some(format!("id-{name}")), name: Some(name.into()) }
}

fn whose(name: &str, file: &str) -> Whose {
    Whose { app: "docs", owner: Some(Owner::Account(format!("id-{name}"))), name: Some(name.into()), file: file.into() }
}

fn copy(name: &str, text: &str, at: f64) -> Unsent {
    Unsent { at, version: "v1".into(), name: name.into(), bytes: text.as_bytes().to_vec(), comments_only: false }
}

/// A page of `who` on `file` that can't reach the server and holds `text`.
struct Tab(Kept, Whose);

impl Tab {
    fn new(store: &Rc<Fake>, who: &str, file: &str) -> Self {
        Tab(Kept::opened(store), whose(who, file))
    }
    fn types(&mut self, store: &Rc<Fake>, text: &str, at: f64) -> (Made, bool) {
        let made = self.0.made(at * 1000.0);
        self.0.answered(true);
        (made, self.0.keep(store, Some(&self.1), &copy(&format!("{}.docx", self.1.file), text, at), made))
    }
    fn keys(&self) -> Vec<String> {
        self.0.keys(Some(&self.1))
    }
    fn sends(&self, unsent: bool) -> Sends {
        self.0.stay_sends(Some(&self.1), unsent, true)
    }
    fn this(&self, unsent: bool) -> ThisDocument {
        ThisDocument { name: format!("{}.docx", self.1.file), keys: self.keys(), sends: self.sends(unsent), unsent, lost: None }
    }
}

fn texts(store: &Rc<Fake>) -> Vec<String> {
    store.0.borrow().values().filter_map(|t| Unsent::parse(t)).map(|u| String::from_utf8(u.bytes).unwrap()).collect()
}

struct Page {
    q: SignOutQuestion,
    store: Rc<Fake>,
    me: Me,
    /// What a reply said about somebody else.
    heard: Option<String>,
    refused: Refused,
    /// The questions to the server who is signed in.
    asked: Vec<u64>,
    unsaved: bool,
    this: ThisDocument,
    yes: usize,
    stayed: usize,
    /// An earlier copy was to be sent too.
    earlier: usize,
}

fn page(store: &Rc<Fake>, this: ThisDocument, width: f32) -> Harness<'static, Page> {
    let page = Page {
        q: SignOutQuestion::default(),
        store: store.clone(),
        me: me("ann"),
        heard: None,
        refused: Refused::No,
        asked: Vec::new(),
        unsaved: false,
        this,
        yes: 0,
        stayed: 0,
        earlier: 0,
    };
    let mut h = Harness::builder().with_size(egui::vec2(width, 600.0)).build_ui_state(
        |ui, p: &mut Page| {
            let signed_in = if p.q.is_open() { p.refused.signed_in(p.heard.take(), |n| p.asked.push(n)) } else { SignedIn::Own };
            let here = Here { store: &p.store, me: p.me.clone(), signed_in };
            if let Some(agreed) = p.q.ui_in(ui.ctx(), &Look::LIGHT, None, p.unsaved, &p.this, &here, |_, _, _| {}) {
                p.yes += 1;
                agreed_to(agreed);
            }
            let stayed = p.q.stayed();
            p.stayed += usize::from(stayed.is_some());
            p.earlier += usize::from(stayed == Some(true));
        },
        page,
    );
    choose(&mut h);
    h
}

fn choose(h: &mut Harness<'_, Page>) {
    let ctx = h.ctx.clone();
    h.state_mut().q.chosen(&ctx, "");
    h.run();
}

/// The server's answer to the last question who is signed in.
fn answer(h: &mut Harness<'_, Page>, who: SignedIn) {
    let number = *h.state().asked.last().unwrap();
    h.state_mut().refused.answered(number, who);
    h.run();
}

fn press(h: &mut Harness<'_, Page>, button: &str) {
    h.get_by_label(button).click();
    h.run();
}

fn said(h: &Harness<'_, Page>) -> String {
    message_bar::current(&h.ctx).map(|m| m.text).unwrap_or_default()
}

/// What the window says, all of it.
fn window(h: &Harness<'_, Page>) -> String {
    h.query_all_by(|n| n.value().is_some() || n.label().is_some())
        .filter_map(|n| n.accesskit_node().value().or_else(|| n.accesskit_node().label()))
        .collect::<Vec<_>>()
        .join("\n")
}

const TITLE: &str = "Some changes aren't sent yet";
const DELETE: &str = "Sign out and delete it here";
const STAY: &str = "Stay and send it";
/// The same when this page can send nothing.
const ONLY_STAY: &str = "Stay";
/// The same with more documents than one.
const DELETE_ALL: &str = "Sign out and delete them here";

#[test]
fn nothing_unsent_signs_out_at_once() {
    let h = page(&store(), ThisDocument::default(), 800.0);
    assert_eq!((h.state().yes, h.query_by_label(TITLE).is_none(), deletes()), (1, true, false));
}

/// MUST 12 and 5: any app's page finds the copies; only what was shown and is unchanged goes, and the page stays for
/// the rest.
#[test]
fn a_yes_deletes_what_was_shown_and_stays_for_what_came_after() {
    let s = store();
    let (mut a, mut b) = (Tab::new(&s, "ann", "Plan"), Tab::new(&s, "ann", "Budget"));
    a.types(&s, "one", 1.0);
    b.types(&s, "two", 2.0);
    let mut h = page(&s, ThisDocument::default(), 800.0);
    assert!(window(&h).contains("Your last changes to \"Budget.docx\" and \"Plan.docx\" may not be on the server."), "{}", window(&h));
    // Changed at the press: shown again.
    b.types(&s, "two and more", 3.0);
    press(&mut h, DELETE_ALL);
    assert_eq!((h.state().yes, h.query_by_label(TITLE).is_some()), (0, true));
    press(&mut h, DELETE_ALL);
    assert_eq!((h.state().yes, deletes()), (1, true));
    b.types(&s, "two and still more", 4.0);
    let why = signed_out(&s, &me("ann"), false, "m1").unwrap_err();
    assert_eq!(
        (why.as_str(), texts(&s)),
        ("You are signed out, but changes to \"Budget.docx\" are still in this browser.", vec!["two and still more".into()])
    );
    choose(&mut h);
    press(&mut h, DELETE);
    assert!(signed_out(&s, &me("ann"), false, "m2").is_ok() && texts(&s).is_empty());
}

/// MUST 2: a page that was open writes nothing here again, until a save made after that has reached the server; one
/// sent before doesn't count.
#[test]
fn an_open_page_keeps_nothing_after_the_deletion_until_a_newer_save_arrived() {
    for full in [false, true] {
        let s = store();
        let (mut t, mut other) = (Tab::new(&s, "ann", "Plan"), Tab::new(&s, "ben", "Plan"));
        let before = t.types(&s, "old", 1.0).0;
        if full {
            s.1.set(s.0.borrow().iter().map(|(k, v)| k.len() + v.len()).sum::<usize>() + 5);
        }
        let shown = left(&s, &me("ann"), &[]);
        assert_eq!(delete(&s, &me("ann"), &shown, &[], "m1"), Left::default(), "full: {full}");
        s.1.set(1_000_000);
        for n in 2..4 {
            t.types(&s, "again", f64::from(n));
            assert!(texts(&s).is_empty() && t.0.keeping(false, false) == Keeping::Nothing, "full: {full}");
        }
        assert!(t.0.bar(9_000.0, false, false, 0).unwrap().contains("only in this tab"));
        t.0.confirmed(&s, before.turn);
        assert!(!t.types(&s, "that save was made before the sign-out", 5.0).1, "full: {full}");
        let made = t.0.made(6_000.0);
        t.0.confirmed(&s, made.turn);
        assert!(t.types(&s, "new", 7.0).1);
        assert!(other.types(&s, "ben's", 8.0).1, "another account's page isn't meant");
        assert!(Tab::new(&s, "ann", "Plan").types(&s, "signed in again", 9.0).1);
    }
}

/// The save that was on its way at the sign-out is confirmed later: the mark still holds.
#[test]
fn a_late_answer_to_an_older_save_does_not_open_the_store_again() {
    let s = store();
    let mut t = Tab::new(&s, "ann", "Plan");
    let made = t.0.made(1_000.0);
    delete(&s, &me("ann"), &Left::default(), &[], "m1");
    t.0.confirmed(&s, made.turn);
    assert!(!t.types(&s, "words", 2.0).1 && texts(&s).is_empty());
}

/// MUST 3: Stay, Escape and asking anew take the yes back; a late answer deletes nothing.
#[test]
fn staying_takes_the_yes_back() {
    let s = store();
    Tab::new(&s, "ann", "Plan").types(&s, "one", 1.0);
    for how in [ONLY_STAY, "Escape", "asked anew"] {
        let mut h = page(&s, ThisDocument::default(), 800.0);
        press(&mut h, DELETE);
        assert!(deletes());
        choose(&mut h);
        match how {
            "Escape" => h.key_press(Key::Escape),
            "asked anew" => {}
            stay => h.get_by_label(stay).click(),
        }
        h.run();
        assert_eq!((deletes(), h.state().yes, h.state().stayed), (false, 1, usize::from(how == ONLY_STAY)), "{how}");
        let why = signed_out(&s, &me("ann"), false, "m").unwrap_err();
        assert_eq!((why.as_str(), texts(&s).len()), ("You are signed out. Your unsent changes are still in this browser.", 1), "{how}");
    }
}

/// MUST 4: no answer. "Still signed in" would be a guess; "still in this browser" is looked up.
#[test]
fn a_failed_sign_out_says_what_is_still_here() {
    let s = store();
    assert_eq!(could_not(&s, &me("ann")), "Could not sign out. Check the connection and try again.");
    Tab::new(&s, "ben", "Plan").types(&s, "ben's", 1.0);
    assert_eq!(could_not(&s, &me("ann")), "Could not sign out. Check the connection and try again.");
    Tab::new(&s, "ann", "Plan").types(&s, "one", 1.0);
    assert_eq!(could_not(&s, &me("ann")), "Could not sign out. Check the connection and try again. Your unsent changes are still in this browser.");
}

/// The page gave up waiting and said that the changes are still here: a yes of the server after that deletes nothing.
#[test]
fn a_yes_after_the_page_said_they_are_kept_deletes_nothing() {
    let s = store();
    Tab::new(&s, "ann", "Plan").types(&s, "one", 1.0);
    let mut mine = Tab::new(&s, "ann", "Budget");
    let this = ThisDocument { name: "Budget.docx".into(), keys: mine.keys(), unsent: true, ..Default::default() };
    let mut h = page(&s, this, 800.0);
    press(&mut h, DELETE_ALL);
    assert!(deletes());
    assert!(could_not(&s, &me("ann")).ends_with("Your unsent changes are still in this browser."));
    assert!(!deletes());
    mine.types(&s, "two", 2.0);
    let why = signed_out(&s, &me("ann"), false, "m").unwrap_err();
    assert_eq!((why.as_str(), texts(&s).len()), ("You are signed out. Your unsent changes are still in this browser.", 2));
    // The browser's store took nothing: the words are only on the page, which stays.
    let s = store();
    let mut h = page(&s, Tab::new(&s, "ann", "Plan").this(true), 800.0);
    press(&mut h, DELETE);
    assert!(could_not(&s, &me("ann")).ends_with("try again."));
    assert_eq!(signed_out(&s, &me("ann"), false, "m").unwrap_err(), "You are signed out. What you typed is only on this page.");
    // Nothing of a document was unsent: the page goes, late as it is.
    let s = store();
    page(&s, ThisDocument::default(), 800.0);
    could_not(&s, &me("ann"));
    assert!(signed_out(&s, &me("ann"), false, "m").is_ok());
}

/// The open document has a copy of an earlier visit. Stay sends it, so it isn't one to open; one that this page can't
/// send is said to be still here.
#[test]
fn stay_never_says_to_open_the_document_that_is_open() {
    for (unsent, sends) in [(false, true), (true, true), (false, false), (true, false)] {
        let s = store();
        let mut before = Tab::new(&s, "ann", "Plan");
        before.types(&s, "earlier", 1.0);
        Tab::new(&s, "ann", "Trip").types(&s, "two", 2.0);
        let mut mine = Tab::new(&s, "ann", "Plan");
        if unsent {
            mine.types(&s, "newer", 3.0);
        }
        mine.0.look(&s, &mine.1);
        // Offline the bar offers nothing to send either.
        mine.0.answered(!sends);
        let mut h = page(&s, mine.this(unsent), 800.0);
        press(&mut h, if sends || unsent { STAY } else { ONLY_STAY });
        let kept = match (sends, unsent) {
            (true, _) => "",
            (_, true) => " Other unsent changes to \"Plan.docx\" are still in this browser.",
            _ => " Unsent changes to \"Plan.docx\" are still in this browser.",
        };
        assert_eq!(said(&h), format!("Open \"Trip.docx\" to send its changes.{kept}"), "unsent: {unsent}, sends: {sends}");
        assert_eq!((h.state().stayed, h.state().earlier), (1, usize::from(sends)));
    }
}

/// Stay sends one earlier copy, the one the bar offers, and never one that is kept only under a username: that may be
/// somebody else's.
#[test]
fn stay_sends_only_the_offered_copy_of_this_account() {
    for other in [false, true] {
        let s = store();
        s.set("starbase.unsent.docs/ann/Plan/v1", &copy("Plan.docx", "whose?", 9.0).to_text());
        if other {
            Tab::new(&s, "ann", "Trip").types(&s, "two", 2.0);
        }
        let mut mine = Tab::new(&s, "ann", "Plan");
        mine.0.look(&s, &mine.1);
        let mut h = page(&s, mine.this(false), 800.0);
        press(&mut h, ONLY_STAY);
        assert_eq!((h.state().stayed, h.state().earlier), (1, 0), "other: {other}");
        assert!(mine.0.question(10.0, 0).is_some(), "the bar still offers it");
    }
    let s = store();
    for at in [1.0, 2.0] {
        Tab::new(&s, "ann", "Plan").types(&s, "earlier", at);
    }
    let still = "ther unsent changes to \"Plan.docx\" are still in this browser.";
    let mut mine = Tab::new(&s, "ann", "Plan");
    mine.0.look(&s, &mine.1);
    assert_eq!(mine.0.stay_sends(Some(&mine.1), true, false), Sends::default(), "it may not save");
    let mut h = page(&s, mine.this(false), 800.0);
    press(&mut h, STAY);
    assert_eq!((h.state().earlier, said(&h)), (1, format!("O{still}")), "the older one stays");
    // The one the button was about goes while it asks: the next one was never asked about.
    choose(&mut h);
    mine.0.discard(&s);
    h.state_mut().this = mine.this(false);
    h.run();
    press(&mut h, STAY);
    assert_eq!((h.state().stayed, h.state().earlier), (2, 1));
    assert_eq!(said(&h), "Unsent changes to \"Plan.docx\" are still in this browser.");
}

/// Send was pressed for an earlier copy: until its save is confirmed it is still in the store, but nobody has to do
/// anything for it.
#[test]
fn a_copy_that_is_being_sent_is_not_said_to_be_still_here() {
    for on_page in [false, true] {
        let s = store();
        for at in [1.0, 2.0] {
            Tab::new(&s, "ann", "Plan").types(&s, "earlier", at);
        }
        let mut mine = Tab::new(&s, "ann", "Plan");
        mine.0.look(&s, &mine.1);
        assert!(mine.0.take(&s).is_some());
        if on_page {
            mine.0.on_page();
        }
        assert_eq!(mine.0.stay_sends(Some(&mine.1), true, false), Sends::default(), "it may not save");
        let mut h = page(&s, mine.this(on_page), 800.0);
        press(&mut h, STAY);
        assert_eq!((said(&h).as_str(), texts(&s).len()), ("", 2), "on the page: {on_page}");
        // The older one is not among them.
        choose(&mut h);
        mine.0.discard(&s);
        h.state_mut().this = mine.this(on_page);
        Tab::new(&s, "ann", "Plan").types(&s, "of another tab", 3.0);
        press(&mut h, STAY);
        assert_eq!(said(&h), "Other unsent changes to \"Plan.docx\" are still in this browser.", "on the page: {on_page}");
    }
}

/// Send was pressed for an earlier copy, and its own tab, still open, has kept newer words there since: those stay.
#[test]
fn newer_words_of_a_copy_that_is_being_sent_are_said_to_be_still_here() {
    for on_page in [false, true] {
        let s = store();
        let mut theirs = Tab::new(&s, "ann", "Plan");
        theirs.types(&s, "earlier", 1.0);
        let mut mine = Tab::new(&s, "ann", "Plan");
        mine.0.look(&s, &mine.1);
        assert!(mine.0.take(&s).is_some());
        if on_page {
            mine.0.on_page();
        }
        let mut h = page(&s, mine.this(on_page), 800.0);
        press(&mut h, STAY);
        assert_eq!(said(&h), "", "on the page: {on_page}");
        theirs.types(&s, "newer", 2.0);
        choose(&mut h);
        press(&mut h, STAY);
        assert_eq!(said(&h), "Other unsent changes to \"Plan.docx\" are still in this browser.", "on the page: {on_page}");
    }
}

/// The copies have changed at the press and the window is shown again: its button is about what Stay sends now.
#[test]
fn shown_again_the_button_says_what_stay_sends_now() {
    let s = store();
    Tab::new(&s, "ann", "Plan").types(&s, "earlier", 1.0);
    let mut mine = Tab::new(&s, "ann", "Plan");
    mine.0.look(&s, &mine.1);
    let mut h = page(&s, mine.this(false), 800.0);
    assert!(h.query_by_label(STAY).is_some());
    mine.0.discard(&s);
    Tab::new(&s, "ann", "Trip").types(&s, "two", 2.0);
    h.state_mut().this = mine.this(false);
    press(&mut h, DELETE);
    assert!(h.state().yes == 0 && window(&h).contains("\"Trip.docx\""), "{}", window(&h));
    assert!(h.query_by_label(STAY).is_none() && h.query_by_label(ONLY_STAY).is_some());
    // The same after the small window, when a copy came while it asked.
    let s = store();
    let mut mine = Tab::new(&s, "ann", "Plan");
    let mut h = page(&s, mine.this(false), 800.0);
    h.state_mut().unsaved = true;
    choose(&mut h);
    Tab::new(&s, "ann", "Plan").types(&s, "earlier", 1.0);
    mine.0.look(&s, &mine.1);
    h.state_mut().this = mine.this(false);
    let yes = h.state().yes;
    press(&mut h, "Sign out");
    assert!(h.state().yes == yes && h.query_by_label(TITLE).is_some() && h.query_by_label(STAY).is_some(), "{}", window(&h));
}

/// Signed out after all, though they had taken it back: words that are only on the page are spoken of when there are any.
#[test]
fn only_what_was_typed_is_said_to_be_only_here() {
    for typed in [false, true] {
        let mut h = page(&store(), ThisDocument::default(), 800.0);
        h.state_mut().this.unsent = typed;
        choose(&mut h);
        if typed {
            press(&mut h, ONLY_STAY);
        }
        // Another page of theirs took the yes, or they stayed.
        let _ = signed_out(&store(), &me("ann"), true, "m");
        let words = signed_out(&store(), &me("ann"), false, "m").unwrap_err();
        assert_eq!(words, if typed { "You are signed out. What you typed is only on this page." } else { "You are signed out." });
    }
}

/// MUST 6: copies under a username are counted and stay; the open page's own one counts as its own.
#[test]
fn copies_under_a_username_are_counted_and_never_deleted() {
    let s = store();
    let mut unknown = Tab(Kept::opened(&s), Whose { owner: None, ..whose("ann", "Mine") });
    unknown.types(&s, "mine", 1.0);
    let old = copy("Secret plan.docx", "old", 1.0).to_text();
    s.set(&unsent_key("docs", "ann", "f7"), &old);
    s.set("starbase.unsent.docs/ann/f8/v1", &old);
    s.set("starbase.unsent.docs/ben/f9/v1", &old);
    let this = ThisDocument { name: "Mine.docx".into(), keys: unknown.keys(), unsent: true, ..Default::default() };
    let mut h = page(&s, this, 800.0);
    let words = window(&h);
    assert!(words.contains("\"Mine.docx\"") && words.contains("2 unsent copies in this browser are kept only under your username."), "{words}");
    assert!(!words.contains("Secret"), "{words}");
    press(&mut h, DELETE);
    assert!(signed_out(&s, &me("ann"), false, "m").is_ok());
    assert_eq!(texts(&s), ["old", "old", "old"]);
    assert!(!unknown.types(&s, "again", 2.0).1, "a page that knows only the name is told too");
    // Only such copies: nothing is promised to be deleted or sent.
    let mut h = page(&s, ThisDocument::default(), 800.0);
    assert!(h.query_by_label(DELETE).is_none() && h.query_by_label(STAY).is_none());
    press(&mut h, "Sign out");
    assert!(!deletes() && signed_out(&s, &me("ann"), false, "m").is_ok() && texts(&s).len() == 3);
}

/// The open document's own copy under a username is offered already: nobody is told to open it.
#[test]
fn a_copy_under_a_username_of_the_open_document_needs_no_opening() {
    let old = copy("Plan.docx", "old", 1.0).to_text();
    for (key, open) in [
        ("starbase.unsent.docs/ann/Plan/v1".to_string(), true),
        (unsent_key("docs", "ann", "Plan"), true),
        ("starbase.unsent.docs/ann/f8/v1".to_string(), false),
        (unsent_key("docs", "ann", "f8"), false),
    ] {
        let s = store();
        s.set(&key, &old);
        let h = page(&s, Tab::new(&s, "ann", "Plan").this(false), 800.0);
        let stays = if open { "It stays here when you sign out." } else { "It stays here until you open the document." };
        assert!(window(&h).contains(stays), "{key}: {}", window(&h));
    }
}

/// A username may hold a dot: Ann's count has nothing of "ann.b", and his has it all.
#[test]
fn a_username_with_a_dot_is_another_person() {
    let s = store();
    let old = copy("Plan.docx", "old", 1.0).to_text();
    s.set(&unsent_key("docs", "ann.b", "f7"), &old);
    s.set("starbase.unsent.docs/ann.b/f8/v1", &old);
    assert_eq!(["ann", "ann.b", "ann.b.f7", "b"].map(|n| left(&s, &me(n), &[]).others), [0, 2, 0, 0]);
}

/// MUST 7: a copy that can't be read is said, and goes with the yes.
#[test]
fn an_unreadable_copy_is_named_as_such_and_deleted() {
    let s = store();
    s.set("starbase.unsent.docs//account/id-ann/f1/v1", "rubbish");
    let mut h = page(&s, ThisDocument::default(), 800.0);
    assert!(window(&h).contains("Your last changes to a document that can't be read may"), "{}", window(&h));
    assert!(h.query_by_label(STAY).is_none(), "it can't be sent");
    press(&mut h, DELETE);
    assert!(signed_out(&s, &me("ann"), false, "m").is_ok() && left(&s, &me("ann"), &[]) == Left::default());
}

/// MUST 8: other unsaved work alone keeps the window it had; beside a document it is a sentence in the one window.
#[test]
fn only_a_document_gets_the_new_window_and_there_is_one() {
    let mut words = Draft::empty("a comment");
    words.replace_with("half");
    let mut h = page(&store(), ThisDocument::default(), 800.0);
    h.state_mut().unsaved = true;
    h.run();
    assert!(h.query_by_label(TITLE).is_none() && window(&h).contains("Sign out and lose both?"));
    h.state_mut().this = ThisDocument { unsent: true, ..Default::default() };
    h.run();
    let all = window(&h);
    assert!(h.query_by_label("Sign out?").is_none() && all.contains("Your last changes to this document may"), "{all}");
    assert!(all.contains("You are still writing a comment, and other changes on this page aren't saved yet: both would be lost."), "{all}");
    press(&mut h, DELETE);
    assert!(signed_out(&store(), &me("ann"), false, "m").is_ok_and(|a| {
        a.let_through_once();
        !asks_on_leaving(true)
    }));
}

/// Words that a changed role left only on the page are said, though nothing here can send or delete them.
#[test]
fn words_that_cannot_be_saved_any_more_are_said() {
    let lost = Some(crate::role_watch::NOT_SAVED.to_string());
    let mut h = page(&store(), ThisDocument { lost, ..Default::default() }, 800.0);
    assert!(window(&h).contains("you can no longer edit this file") && h.query_by_label(DELETE).is_none());
    press(&mut h, ONLY_STAY);
    assert_eq!(h.state().yes, 0);
}

/// MUST 9: somebody else is signed in: no window, no request, nothing deleted.
#[test]
fn a_page_of_somebody_else_neither_asks_nor_signs_out() {
    let s = store();
    Tab::new(&s, "ann", "Plan").types(&s, "one", 1.0);
    let mut h = page(&s, ThisDocument::default(), 800.0);
    press(&mut h, ONLY_STAY);
    h.state_mut().heard = Some("This page belongs to ann".into());
    choose(&mut h);
    assert_eq!((h.query_by_label(TITLE).is_none(), h.state().yes, said(&h).as_str()), (true, 0, "This page belongs to ann"));
    // They signed in while the answer was on its way.
    choose(&mut h);
    answer(&mut h, SignedIn::Own);
    press(&mut h, DELETE);
    assert!(signed_out(&s, &me("ann"), true, "m").is_err());
    assert_eq!(texts(&s), ["one"]);
}

/// Signing out belongs to the person whose page it is: after a refusal the server is asked who is signed in before
/// any window opens. Without an answer nothing opens and nothing is deleted.
#[test]
fn after_a_refusal_the_server_is_asked_before_the_window_opens() {
    const BEN: &str = "You're signed in as Ben now.";
    for heard in [false, true] {
        let s = store();
        Tab::new(&s, "ann", "Plan").types(&s, "one", 1.0);
        let mut h = page(&s, ThisDocument::default(), 800.0);
        press(&mut h, ONLY_STAY);
        if heard {
            h.state_mut().heard = Some(BEN.into());
            choose(&mut h);
            assert_eq!((said(&h).as_str(), h.state().asked.len()), (BEN, 0));
        } else {
            h.state_mut().refused = Refused::Yes;
        }
        let could_not = "Could not sign out. Check the connection and try again. Your unsent changes are still in this browser.";
        for (n, (who, says)) in
            [(SignedIn::Other(BEN.into()), BEN), (SignedIn::Unknown, could_not), (SignedIn::Unknown, could_not)].into_iter().enumerate()
        {
            choose(&mut h);
            assert_eq!((said(&h).as_str(), h.state().asked.len()), ("Checking who is signed in…", n + 1), "heard: {heard}, {n}");
            assert!(h.query_by_label(TITLE).is_none(), "heard: {heard}, {n}");
            answer(&mut h, who);
            assert_eq!((said(&h).as_str(), h.state().q.is_open(), h.query_by_label(TITLE).is_none()), (says, false, true), "heard: {heard}, {n}");
            assert_eq!((h.state().yes, deletes(), texts(&s)), (0, false, vec!["one".into()]), "heard: {heard}, {n}");
        }
        // They have left.
        choose(&mut h);
        answer(&mut h, SignedIn::Own);
        assert_eq!((said(&h).as_str(), h.query_by_label(TITLE).is_some()), ("", true), "heard: {heard}");
        press(&mut h, DELETE);
        assert_eq!((h.state().yes, h.state().asked.len()), (1, 4), "heard: {heard}");
        choose(&mut h);
        assert_eq!((h.query_by_label(TITLE).is_some(), h.state().asked.len()), (true, 4), "nobody refused it since");
    }
}

/// While the server is asked, another reply names somebody else: the answer that comes after it opens nothing later.
#[test]
fn an_answer_to_an_older_question_who_is_signed_in_does_not_count() {
    let s = store();
    Tab::new(&s, "ann", "Plan").types(&s, "one", 1.0);
    let mut h = page(&s, ThisDocument::default(), 800.0);
    press(&mut h, ONLY_STAY);
    h.state_mut().refused = Refused::Yes;
    choose(&mut h);
    h.state_mut().heard = Some("This page belongs to ann".into());
    h.run();
    assert_eq!((said(&h).as_str(), h.state().q.is_open()), ("This page belongs to ann", false));
    answer(&mut h, SignedIn::Own);
    choose(&mut h);
    assert_eq!((h.query_by_label(TITLE).is_none(), h.state().asked.len()), (true, 2));
}

/// MUST 10 and the buttons on a phone: Stay sends this document and says which others to open.
#[test]
fn stay_says_which_other_document_to_open() {
    for (more, says) in [
        (vec!["Budget"], "Open \"Budget.docx\" to send its changes."),
        (vec!["Budget", "Trip"], "Open \"Trip.docx\" and \"Budget.docx\" to send their changes."),
    ] {
        let s = store();
        let mut mine = Tab::new(&s, "ann", "Plan");
        mine.types(&s, "one", 9.0);
        for (n, f) in more.iter().enumerate() {
            Tab::new(&s, "ann", f).types(&s, "two", 1.0 + f64::from(u8::try_from(n).unwrap()));
        }
        s.set("starbase.unsent.docs//account/id-ann/f1/v1", "rubbish");
        let mut h = page(&s, mine.this(true), 360.0);
        for b in [STAY, DELETE_ALL] {
            let r = h.get_by_label(b).rect();
            assert!(r.min.x >= 0.0 && r.max.x <= 360.0, "{b}: {r:?}");
        }
        assert!(window(&h).contains("Your last changes to \"Plan.docx\","), "this one first: {}", window(&h));
        press(&mut h, STAY);
        assert_eq!((said(&h).as_str(), h.state().stayed, h.state().yes), (says, 1, 0));
        assert_eq!(texts(&s).len(), 1 + more.len());
    }
}

/// The last save arrives while it asks: nothing is left to ask about.
#[test]
fn sent_while_it_asks_is_the_answer() {
    let s = store();
    let mut mine = Tab::new(&s, "ann", "Plan");
    let (made, _) = mine.types(&s, "one", 1.0);
    let mut h = page(&s, ThisDocument { name: "Plan.docx".into(), keys: mine.keys(), unsent: true, ..Default::default() }, 800.0);
    assert!(h.query_by_label(TITLE).is_some() && h.state().yes == 0);
    mine.0.confirmed(&s, made.turn);
    h.state_mut().this.unsent = false;
    h.run();
    assert_eq!((h.query_by_label(TITLE).is_none(), h.state().yes), (true, 1));
}

/// This page's first copy is written between the yes and the server's answer: it holds what was asked about.
#[test]
fn this_pages_own_copy_goes_too_unless_something_was_typed_after_the_yes() {
    for typed in [false, true] {
        let s = store();
        let mut mine = Tab::new(&s, "ann", "Plan");
        let mut h = page(&s, ThisDocument { name: "Plan.docx".into(), keys: mine.keys(), unsent: true, ..Default::default() }, 800.0);
        press(&mut h, DELETE);
        mine.types(&s, "one", 1.0);
        if typed {
            h.input_mut().events.push(egui::Event::Text("x".into()));
            h.run();
        }
        assert_eq!((signed_out(&s, &me("ann"), false, "m").is_err(), texts(&s).len()), (typed, usize::from(typed)));
    }
}

#[test]
fn names_are_listed_shortly_and_once() {
    let n = |k: usize| (1..=k).map(|i| i.to_string()).collect::<Vec<_>>();
    assert_eq!([1, 2, 3, 5].map(|k| listed(&n(k))), ["1", "1 and 2", "1, 2 and 3", "1, 2, 3 and 2 more"]);
    let s = store();
    for at in [1.0, 2.0] {
        Tab::new(&s, "ann", &"x".repeat(80)).types(&s, "a", at);
    }
    assert_eq!(left(&s, &me("ann"), &[]).names(None, &[]), [format!("\"{}…\"", "x".repeat(60))]);
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n as u64) as usize
    }
}

/// Two people, their tabs, typing, reloads, and sign-outs whose answer comes, comes late or never. Two rules: no copy
/// goes that its person wasn't shown (and it hasn't changed since), and whatever is left at the end is said.
#[test]
fn in_any_order_nothing_goes_unshown_and_nothing_left_is_unsaid() {
    let (mut gone, mut late, mut stays, mut refused, mut gave_up) = (0, 0, 0, 0, 0);
    for seed in 1..=60_u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let s = store();
        let names = ["ann", "ben"];
        let mut tabs: Vec<(usize, Tab)> = Vec::new();
        // Each person's texts that were in a window whose yes counts; a request still without an answer.
        let (mut shown, mut asked): (BTreeSet<String>, Option<usize>) = (BTreeSet::new(), None);
        let mut h = page(&s, ThisDocument::default(), 800.0);
        // The first, empty sign-out's yes isn't part of this.
        let _ = signed_out(&s, &me("ann"), false, "m0");
        for step in 0..40 {
            let now = f64::from(step) + 1.0;
            let before = texts(&s);
            match rng.below(8) {
                0 if !tabs.is_empty() => drop(tabs.swap_remove(rng.below(tabs.len()))),
                0 | 1 => {
                    let who = rng.below(2);
                    tabs.push((who, Tab::new(&s, names[who], ["Plan", "Trip"][rng.below(2)])));
                }
                2..=4 if !tabs.is_empty() => {
                    let i = rng.below(tabs.len());
                    let (who, t) = &mut tabs[i];
                    let kept = t.types(&s, &format!("{} {step}", names[*who]), now).1;
                    refused += usize::from(!kept);
                    assert_eq!(kept, texts(&s).contains(&format!("{} {step}", names[*who])), "seed {seed}, step {step}");
                    assert_eq!(kept, t.0.keeping(false, false) == Keeping::All, "the bar, seed {seed}, step {step}");
                    // Typed over its own older copy: that one isn't lost.
                    continue;
                }
                // A question and its answer: yes, or Stay.
                5 | 6 => {
                    let who = rng.below(2);
                    h.state_mut().me = me(names[who]);
                    choose(&mut h);
                    (shown, asked) = (BTreeSet::new(), Some(who));
                    if h.query_by_label(TITLE).is_some() {
                        let one = h.query_by_label(DELETE).is_some();
                        if rng.below(3) == 0 {
                            press(&mut h, ONLY_STAY);
                        } else {
                            shown = texts(&s).into_iter().filter(|t| t.starts_with(names[who])).collect();
                            press(&mut h, if one { DELETE } else { DELETE_ALL });
                            if rng.below(3) == 0 {
                                // No answer in time: from here on they are said to be kept.
                                could_not(&s, &me(names[who]));
                                shown.clear();
                                gave_up += 1;
                            }
                        }
                    }
                }
                // The server's yes, now or much later.
                _ => {
                    let Some(who) = asked.take() else { continue };
                    late += 1;
                    let result = signed_out(&s, &me(names[who]), false, &format!("m{step}"));
                    let still = left(&s, &me(names[who]), &[]) != Left::default();
                    stays += usize::from(still);
                    assert!(!still || result.is_err_and(|why| why.contains("still in this browser")), "left and unsaid: seed {seed}, step {step}");
                }
            }
            let after = texts(&s);
            for lost in before.iter().filter(|t| !after.contains(t)) {
                gone += 1;
                assert!(shown.contains(lost), "{lost} went unshown: seed {seed}, step {step}");
            }
        }
    }
    let came = [gone, late, stays, refused, gave_up];
    assert!(came.iter().all(|n| *n > 20), "the cases came up: {came:?}");
}
