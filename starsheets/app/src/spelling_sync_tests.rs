//! The account's own words in Sheets and Kanban: one change at a time, in order, and a dictionary that
//! can't be read is never taken for an empty one.
#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]
use super::*;

fn list(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}
fn err(status: u16) -> Result<Vec<String>, WordsError> {
    Err(WordsError { status, message: "Your dictionary can't be read".into() })
}
/// What the page does when somebody adds or removes words.
fn have(s: &mut State, words: &[&str]) {
    s.set_words(list(words));
}
/// A page whose first read is out.
fn asked() -> State {
    let mut s = State::new();
    assert_eq!(s.next_op(), None, "nothing before it is asked for");
    s.source = Source::Loading;
    assert_eq!(s.next_op(), Some(Op::Read));
    s
}
/// Read once: the account holds `words`.
fn read(words: &[&str]) -> State {
    let mut s = asked();
    assert_eq!(s.took(&Ok(list(words)), &[]), Old::Keep);
    assert_eq!((s.source, &s.words.clone(), s.next_op()), (Source::Server, &list(words), None));
    s
}

#[test]
fn s632_a_word_added_and_removed_at_once_goes_one_after_the_other() {
    let mut s = read(&["kept"]);
    have(&mut s, &["kept", "wrld"]);
    assert_eq!(s.next_op(), Some(Op::Add("wrld".into())));
    have(&mut s, &["kept"]);
    assert_eq!(s.next_op(), None, "the adding is still on its way");
    s.took(&Ok(list(&["kept", "wrld"])), &[]);
    assert_eq!(s.words, ["kept"], "its answer doesn't bring the removed word back");
    assert_eq!(s.next_op(), Some(Op::Remove("wrld".into())));
    s.took(&Ok(list(&["kept"])), &[]);
    assert_eq!((s.next_op(), &s.words), (None, &list(&["kept"])));
}

#[test]
fn s632_a_change_the_server_could_not_make_is_said_and_kept_and_sent_later() {
    let mut s = read(&["kept"]);
    have(&mut s, &["kept", "wrld"]);
    s.next_op();
    assert_eq!(s.took(&err(503), &[]), Old::Keep);
    assert_eq!((&s.words, s.news.take().is_some(), s.error.is_some()), (&list(&["kept", "wrld"]), true, true));
    assert_eq!(s.next_op(), None, "not again and again");
    have(&mut s, &["kept", "more", "wrld"]);
    assert_eq!(s.next_op(), Some(Op::Import(list(&["more", "wrld"]))), "with the next change");
    s.took(&Ok(list(&["kept", "more", "wrld"])), &[]);
    assert_eq!((s.error.clone(), s.news.clone(), s.next_op()), (None, None, None));
    // The server says no to the word itself: gone here too, and said.
    have(&mut s, &["kept", "long", "more", "wrld"]);
    s.next_op();
    s.took(&err(400), &[]);
    assert_eq!((&s.words.clone(), s.news.is_some(), s.next_op()), (&list(&["kept", "more", "wrld"]), true, None));
}

#[test]
fn s632_a_list_that_cannot_be_read_is_kept_in_this_browser_and_nothing_is_sent() {
    let mut s = asked();
    have(&mut s, &["wrld"]);
    assert_eq!(s.took(&err(503), &list(&["old", "wrld"])), Old::Keep, "the browser's list stays");
    assert_eq!((s.source, &s.words.clone(), s.next_op()), (Source::Local, &list(&["old", "wrld"]), None));
    assert!(s.news.is_some() && s.unread.is_some(), "the word added meanwhile is not on the account: said");
    // Signed out is no fault: nothing is said.
    let mut s = asked();
    have(&mut s, &["wrld"]);
    s.took(&err(401), &[]);
    assert_eq!((s.source, s.news.as_ref(), s.unread.as_ref()), (Source::Local, None, None));
}

#[test]
fn s632_the_browsers_old_words_go_up_once_and_are_let_go_only_when_they_are_there() {
    let old = list(&["old", "kept"]);
    let sent = || {
        let mut s = asked();
        assert_eq!(s.took(&Ok(list(&["kept"])), &old), Old::Keep, "not on the account yet");
        assert_eq!(s.next_op(), Some(Op::Add("old".into())));
        s
    };
    let mut s = sent();
    assert_eq!(s.took(&Ok(list(&["kept", "old"])), &old), Old::Drop);
    assert!(s.migrated);
    let mut s = sent();
    assert_eq!(s.took(&err(503), &old), Old::Keep, "the server failed: this browser keeps them");
    assert!(!s.migrated);
    // Everything was there already.
    let mut s = asked();
    assert_eq!((s.took(&Ok(list(&["kept", "old"])), &old), s.next_op()), (Old::Drop, None));
}

#[test]
fn s632_signed_out_meanwhile_the_words_stay_in_this_browser() {
    let mut s = read(&["kept"]);
    have(&mut s, &["kept", "wrld"]);
    s.next_op();
    assert_eq!(s.took(&err(401), &[]), Old::Store);
    assert_eq!((s.source, &s.words.clone(), s.next_op()), (Source::Local, &list(&["kept", "wrld"]), None));
}

#[test]
fn s632_the_message_bar_says_it_once() {
    let ctx = egui::Context::default();
    let said = || starbase_design::ui::message_bar::current(&ctx).map(|m| m.text);
    tell(&ctx);
    assert_eq!(said(), None);
    with(|s| s.news = Some("Your dictionary can't be read".into()));
    tell(&ctx);
    assert_eq!(said().as_deref(), Some("Your dictionary can't be read"));
    assert!(with(|s| s.news.is_none()));
}
