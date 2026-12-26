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
    s.took(&Ok(list(words)), Some(&[]));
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
    s.took(&Ok(list(&["kept", "wrld"])), Some(&[]));
    assert_eq!(s.words, ["kept"], "its answer doesn't bring the removed word back");
    assert_eq!(s.next_op(), Some(Op::Remove("wrld".into())));
    s.took(&Ok(list(&["kept"])), Some(&[]));
    assert_eq!((s.next_op(), &s.words), (None, &list(&["kept"])));
}

#[test]
fn s632_a_change_the_server_could_not_make_is_said_and_kept_and_sent_later() {
    let mut s = read(&["kept"]);
    have(&mut s, &["kept", "wrld"]);
    s.next_op();
    s.took(&err(503), Some(&[]));
    assert_eq!((&s.words, s.news.take().is_some(), s.error.is_some()), (&list(&["kept", "wrld"]), true, true));
    assert_eq!(s.next_op(), None, "not again and again");
    have(&mut s, &["kept", "more", "wrld"]);
    assert_eq!(s.next_op(), Some(Op::Import(list(&["more", "wrld"]))), "with the next change");
    s.took(&Ok(list(&["kept", "more", "wrld"])), Some(&[]));
    assert_eq!((s.error.clone(), s.news.clone(), s.next_op()), (None, None, None));
    // The server says no to the word itself: gone here too, and said.
    have(&mut s, &["kept", "long", "more", "wrld"]);
    s.next_op();
    s.took(&err(400), Some(&[]));
    assert_eq!((&s.words.clone(), s.news.is_some(), s.next_op()), (&list(&["kept", "more", "wrld"]), true, None));
}

/// The browser's storage for one account, as the page uses it after every answer and change.
fn answer(s: &mut State, a: &Result<Vec<String>, WordsError>, kept: &mut Vec<String>) {
    s.took(a, Some(kept.as_slice()));
    *kept = s.keep(kept);
}
fn change(s: &mut State, words: &[&str], kept: &mut Vec<String>) {
    have(s, words);
    *kept = s.keep(kept);
}

#[test]
fn s632_a_list_that_cannot_be_read_waits_in_this_browser_and_nothing_is_sent() {
    let mut kept = list(&["old", "wrld"]);
    let mut s = asked();
    have(&mut s, &["wrld"]);
    assert!(s.unsent(), "the first read is still out");
    answer(&mut s, &err(503), &mut kept);
    assert_eq!((s.source, &s.words.clone(), s.next_op()), (Source::Local, &list(&["old", "wrld"]), None));
    assert!(s.news.is_some() && s.unread.is_some(), "the word added meanwhile is not on the account: said");
    assert_eq!((&kept, s.unsent()), (&list(&["old", "wrld"]), false), "they are safe here");
    change(&mut s, &["old", "new"], &mut kept);
    assert_eq!(kept, list(&["new", "old"]));
    // Signed out is no fault: nothing is said.
    let mut s = asked();
    have(&mut s, &["wrld"]);
    s.took(&err(401), Some(&[]));
    assert_eq!((s.source, s.news.as_ref(), s.unread.as_ref()), (Source::Local, None, None));
}

#[test]
fn s632_kept_words_go_up_and_are_let_go_only_when_they_are_there() {
    let sent = |kept: &mut Vec<String>| {
        let mut s = asked();
        answer(&mut s, &Ok(list(&["there"])), kept);
        assert_eq!((&*kept, s.next_op()), (&list(&["mine"]), Some(Op::Add("mine".into()))), "not on the account yet");
        s
    };
    let mut kept = list(&["mine", "there"]);
    let mut s = sent(&mut kept);
    answer(&mut s, &Ok(list(&["mine", "there"])), &mut kept);
    assert_eq!((kept, s.next_op()), (vec![], None));
    let mut kept = list(&["mine", "there"]);
    let mut s = sent(&mut kept);
    answer(&mut s, &err(503), &mut kept);
    assert_eq!(kept, ["mine"], "the server failed: this browser keeps it");
    // Another tab put a word there meanwhile: it is nowhere else, so it stays.
    kept.push("othertab".into());
    s.sync.due(0.0, true);
    s.sync.due(2.0, true);
    s.next_op();
    answer(&mut s, &Ok(list(&["mine", "there"])), &mut kept);
    assert_eq!(kept, ["othertab"]);
}

/// A kept word whose sending failed is taken away here: the next page does not bring it back.
#[test]
fn s632_a_kept_word_taken_away_does_not_come_back_with_the_next_page() {
    let mut kept = list(&["oldword"]);
    let mut s = asked();
    answer(&mut s, &Ok(vec![]), &mut kept);
    s.next_op();
    answer(&mut s, &err(0), &mut kept);
    change(&mut s, &[], &mut kept);
    assert_eq!((s.next_op(), s.unsent()), (Some(Op::Remove("oldword".into())), true));
    let mut next = asked();
    answer(&mut next, &Ok(vec![]), &mut kept);
    assert_eq!((next.next_op(), next.words.len()), (None, 0));
}

/// The sign-in ends while a word goes up: the page's account is still known, so the word waits for it.
#[test]
fn s632_kept_words_carry_the_account_they_belong_to() {
    let mut storage = std::collections::BTreeMap::<String, Vec<String>>::new();
    let mut ann = read(&["annsword"]);
    let anns = word_sync::kept_key("a1");
    change(&mut ann, &["annsnew", "annsword"], storage.entry(anns.clone()).or_default());
    ann.next_op();
    answer(&mut ann, &err(401), storage.get_mut(&anns).unwrap());
    assert_eq!((&storage[&anns], ann.unsent(), ann.next_op()), (&list(&["annsnew"]), false, None));
    // Each account has a list of its own.
    let mut ben = asked();
    answer(&mut ben, &Ok(vec![]), storage.entry(word_sync::kept_key("b2")).or_default());
    assert_eq!((ben.next_op(), ben.words.len()), (None, 0));
    let mut ann = asked();
    answer(&mut ann, &Ok(list(&["annsword"])), storage.get_mut(&anns).unwrap());
    assert_eq!(ann.next_op(), Some(Op::Add("annsnew".into())));
}

/// Another account answers a page: said once; its words stay, wait here, and nothing more is sent.
#[test]
fn s632_an_answer_for_another_account_changes_nothing_here() {
    assert_eq!(starbase_spell::web::OTHER_PERSON, starbase_design::page_person::STATUS);
    let mut kept = vec![];
    let mut s = read(&["kept"]);
    change(&mut s, &["kept", "wrld"], &mut kept);
    s.next_op();
    answer(&mut s, &err(starbase_spell::web::OTHER_PERSON), &mut kept);
    assert!(s.news.take().is_some() && s.unread.is_some());
    change(&mut s, &["kept", "more", "wrld"], &mut kept);
    assert_eq!((&kept, s.next_op(), s.sync.due(900.0, true)), (&list(&["more", "wrld"]), None, None));
    change(&mut s, &["more", "wrld"], &mut kept);
    assert!(s.unsent(), "a removal does not wait in the browser: closing asks first");
}

/// Nobody is signed in: there is no account to keep words for, so they are only on this page.
#[test]
fn s632_with_nobody_signed_in_words_stay_on_the_page() {
    let mut s = asked();
    s.took(&err(401), None);
    s.unkept = true;
    assert!(!s.unsent(), "nothing to lose yet");
    have(&mut s, &["wrld"]);
    assert_eq!((s.source, s.unsent(), s.next_op()), (Source::Local, true, None));
    s.source = Source::Loading;
    assert_eq!(s.next_op(), None, "and nothing is sent");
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

/// Review: "more" was added while "wrld" was on its way; "wrld" fails; "more" was never tried.
#[test]
fn r632_a_word_waiting_behind_a_failed_one_is_still_sent() {
    let mut s = read(&["kept"]);
    have(&mut s, &["kept", "wrld"]);
    s.next_op();
    have(&mut s, &["kept", "more", "wrld"]);
    s.took(&err(503), Some(&[]));
    assert!(s.next_op().is_some(), "the waiting word goes up");
}

/// Review: two words sent together, one is too long: the server skips it and answers 200.
#[test]
fn r632_a_word_the_server_skipped_is_said() {
    let mut s = read(&["kept"]);
    have(&mut s, &["kept", "more", "toolong"]);
    assert!(matches!(s.next_op(), Some(Op::Import(_))));
    s.took(&Ok(list(&["kept", "more"])), Some(&[]));
    assert!(s.words.contains(&"toolong".to_string()) || s.news.is_some(), "gone from the page without a word: {:?}", s.words);
}

/// The account couldn't be read, later it can: the words kept here go up and "not read" is over.
#[test]
fn s632_words_kept_here_go_up_when_the_list_can_be_read_again() {
    let mut kept = vec![];
    let mut s = asked();
    have(&mut s, &["wrld"]);
    answer(&mut s, &err(503), &mut kept);
    s.news = None;
    s.sync.due(0.0, false);
    assert_eq!(s.sync.due(2.0, false), Some(0.0));
    assert_eq!(s.next_op(), Some(Op::Read));
    answer(&mut s, &err(503), &mut kept);
    assert_eq!((s.news.clone(), &kept), (None, &list(&["wrld"])), "said once");
    s.sync.due(2.0, false);
    s.sync.due(9.0, true);
    s.next_op();
    answer(&mut s, &Ok(list(&["kept"])), &mut kept);
    assert_eq!((s.source, s.unread.clone(), s.next_op()), (Source::Server, None, Some(Op::Add("wrld".into()))));
    // Taken out again before it arrives: it does not come back.
    change(&mut s, &["kept"], &mut kept);
    answer(&mut s, &Ok(list(&["kept", "wrld"])), &mut kept);
    assert_eq!((s.words.clone(), s.next_op(), kept), (list(&["kept"]), Some(Op::Remove("wrld".into())), vec![]));
}

/// The server says yes to a removal and still has the word: it is said, it shows again, and the next word goes up.
#[test]
fn s632_a_removal_without_effect_is_said_and_the_next_word_goes_up() {
    let mut kept = vec![];
    let mut s = read(&["kept"]);
    change(&mut s, &[], &mut kept);
    assert_eq!(s.next_op(), Some(Op::Remove("kept".into())));
    answer(&mut s, &Ok(list(&["kept"])), &mut kept);
    assert!(s.news.take().is_some_and(|n| n.contains("was not removed")));
    assert_eq!((s.next_op(), s.words.clone()), (None, list(&["kept"])));
    change(&mut s, &["kept", "wrld"], &mut kept);
    assert_eq!(s.next_op(), Some(Op::Add("wrld".into())));
}
