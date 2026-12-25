#![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]
use super::*;

fn set(a: &[&str]) -> BTreeSet<String> {
    a.iter().map(|s| s.to_string()).collect()
}
fn list(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}
fn err(status: u16) -> Result<Vec<String>, WordsError> {
    Err(WordsError { status, message: format!("error {status}") })
}
/// Read once: the server holds `words` and so does the page.
fn read(words: &[&str]) -> Sync {
    let mut s = Sync::default();
    assert_eq!(s.next(true, 1, || set(&[])), Some(Op::Read));
    assert_eq!(s.answered(&Ok(list(words)), 1, &set(&[])), Change { add: list(words), remove: vec![] });
    assert_eq!(s.next(false, 2, || set(words)), None, "the read itself is never sent back");
    s
}

#[test]
fn s574_a_failed_read_changes_nothing_and_sends_nothing() {
    for status in [0, 400, 401, 500] {
        let mut s = Sync::default();
        assert_eq!(s.next(false, 1, || set(&["typed"])), None, "nothing before a read");
        s.next(true, 1, || set(&["typed"]));
        assert_eq!(s.answered(&err(status), 1, &set(&["typed"])), Change::default(), "{status}");
        assert_eq!(s.next(false, 2, || set(&[])), None, "{status}: still nothing is sent");
        // A later read that fails keeps the words already known.
        let mut s = read(&["kanban", "zed"]);
        s.next(true, 2, || set(&["kanban", "zed"]));
        assert_eq!(s.answered(&err(status), 2, &set(&["kanban", "zed"])), Change::default(), "{status}");
        assert_eq!(s.next(false, 2, || set(&["kanban", "zed"])), None);
    }
}

#[test]
fn s574_changes_are_sent_one_at_a_time_and_once() {
    let mut s = read(&["kanban", "zed"]);
    assert_eq!(s.next(false, 3, || set(&["kanban", "wrld"])), Some(Op::Remove("zed".into())));
    assert_eq!(s.next(false, 4, || set(&["kanban"])), None, "one request at a time");
    assert_eq!(s.answered(&Ok(list(&["kanban"])), 3, &set(&["kanban", "wrld"])), Change::default());
    assert_eq!(s.next(false, 3, || set(&["kanban", "wrld"])), Some(Op::Add("wrld".into())));
    assert_eq!(s.answered(&Ok(list(&["kanban", "wrld"])), 3, &set(&["kanban", "wrld"])), Change::default());
    assert_eq!(s.next(false, 3, || set(&["kanban", "wrld"])), None);
    assert_eq!(s.next(false, 5, || set(&["a", "b", "kanban", "wrld"])), Some(Op::Import(list(&["a", "b"]))));
}

/// Undo while the removal is still on its way, and a word removed while its adding is.
#[test]
fn s574_undo_before_the_answer_is_kept() {
    let mut s = read(&["zed"]);
    assert_eq!(s.next(false, 3, || set(&[])), Some(Op::Remove("zed".into())));
    assert_eq!(s.answered(&Ok(vec![]), 4, &set(&["zed"])), Change::default(), "the word put back stays");
    assert_eq!(s.next(false, 4, || set(&["zed"])), Some(Op::Add("zed".into())), "and is sent again");
    assert_eq!(s.answered(&Ok(list(&["zed"])), 5, &set(&[])), Change::default(), "removed meanwhile: stays removed");
    assert_eq!(s.next(false, 5, || set(&[])), Some(Op::Remove("zed".into())));
}

/// Another tab removed one word and added another: this page follows and brings neither back.
#[test]
fn s574_another_tabs_changes_are_taken_over_and_not_undone() {
    let mut s = read(&["kanban", "zed"]);
    s.next(true, 2, || set(&["kanban", "mine", "zed"]));
    let c = s.answered(&Ok(list(&["kanban", "other"])), 3, &set(&["kanban", "mine", "zed"]));
    assert_eq!(c, Change { add: list(&["other"]), remove: list(&["zed"]) });
    let now = || set(&["kanban", "mine", "other"]);
    assert_eq!(s.next(false, 4, now), Some(Op::Add("mine".into())), "only this page's own word is sent");
    assert_eq!(s.answered(&Ok(list(&["kanban", "mine", "other"])), 4, &now()), Change::default());
    assert_eq!(s.next(false, 4, now), None);
}

#[test]
fn s574_a_lost_connection_keeps_the_word_and_a_refusal_drops_it() {
    let mut s = read(&[]);
    s.next(false, 3, || set(&["wrld"]));
    assert_eq!(s.answered(&err(0), 3, &set(&["wrld"])), Change::default());
    assert_eq!(s.next(false, 3, || set(&["wrld"])), None, "not again and again");
    s.next(true, 3, || set(&["wrld"]));
    assert_eq!(s.answered(&Ok(vec![]), 3, &set(&["wrld"])), Change::default(), "a fresh read keeps it");
    assert_eq!(s.next(false, 3, || set(&["wrld"])), Some(Op::Add("wrld".into())), "and it is sent");
    assert_eq!(s.answered(&err(400), 3, &set(&["wrld"])), Change { add: vec![], remove: list(&["wrld"]) });
}

/// Card 632: what is sent is a whole entry, so a word can carry more than its letters later.
#[test]
fn s632_an_entry_travels_whole() {
    #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Entry(&'static str, &'static str);
    let (kept, new) = (Entry("kept", "nl"), Entry("New", "en"));
    let mut s = Sync::<Entry>::default();
    s.next(true, 1, BTreeSet::new);
    let c = s.answered(&Ok(vec![kept.clone()]), 1, &BTreeSet::new());
    assert_eq!(c, Change { add: vec![kept.clone()], remove: vec![] });
    assert_eq!(s.next(false, 2, || BTreeSet::from([new.clone()])), Some(Op::Remove(kept)));
    s.answered(&Ok(vec![]), 2, &BTreeSet::from([new.clone()]));
    assert_eq!(s.next(false, 2, || BTreeSet::from([new.clone()])), Some(Op::Add(new)));
}

/// Review: the removal reached the server but its answer was lost; the person puts the word back (Undo).
#[test]
fn r632_a_word_put_back_after_a_lost_answer_is_not_lost() {
    let mut s = read(&["kept"]);
    assert_eq!(s.next(false, 3, || set(&[])), Some(Op::Remove("kept".into())));
    s.answered(&err(0), 3, &set(&[]));
    let sent = s.next(false, 4, || set(&["kept"]));
    // The next change, answered with what the server really holds.
    s.next(false, 5, || set(&["kept", "new"]));
    let c = s.answered(&Ok(list(&["new"])), 5, &set(&["kept", "new"]));
    assert_eq!((sent, c.remove), (Some(Op::Add("kept".into())), vec![]), "sent again, and not taken from the page");
}

/// Review: the adding reached the server but its answer was lost; the person takes the word away.
#[test]
fn r632_a_word_removed_after_a_lost_answer_does_not_come_back() {
    let mut s = read(&["kept"]);
    assert_eq!(s.next(false, 3, || set(&["kept", "wrld"])), Some(Op::Add("wrld".into())));
    s.answered(&err(0), 3, &set(&["kept", "wrld"]));
    let sent = s.next(false, 4, || set(&["kept"]));
    s.next(false, 5, || set(&["kept", "new"]));
    // The answer to the removal: without the word (one that still holds it: `s632_a_removal_without_effect_is_taken_back_and_said`).
    let c = s.answered(&Ok(list(&["kept"])), 5, &set(&["kept", "new"]));
    assert_eq!((sent, c), (Some(Op::Remove("wrld".into())), Change::default()), "removed on the server, and not back on the page");
    assert_eq!(s.next(false, 5, || set(&["kept", "new"])), Some(Op::Add("new".into())));
}

/// The answers to all requests get lost, whatever the server did: once one arrives, page and server
/// both hold what the person wanted last.
#[test]
fn s632_the_last_wish_wins_whatever_got_lost() {
    for (had, first, done, wish) in [(true, false, true, true), (true, false, false, true), (false, true, true, false), (false, true, false, false)] {
        let words = |on: bool| if on { set(&["w"]) } else { set(&[]) };
        let mut server = words(had);
        let mut s = read(if had { &["w"] } else { &[] });
        assert!(s.next(false, 3, || words(first)).is_some());
        if done {
            server = words(first);
        }
        s.answered(&err(0), 3, &words(first));
        let mut n = 0;
        // Also when a fresh read comes first.
        let mut read = true;
        while let Some(op) = s.next(std::mem::take(&mut read), 4, || words(wish)) {
            match op {
                Op::Add(w) => drop(server.insert(w)),
                Op::Remove(w) => drop(server.remove(&w)),
                _ => {}
            }
            assert_eq!(s.answered(&Ok(server.iter().cloned().collect()), 4, &words(wish)), Change::default());
            n += 1;
            assert!(n < 5);
        }
        assert_eq!((server, s.unsent(&words(wish))), (words(wish), false), "{had} {first} {done}");
    }
}

#[test]
fn s632_what_failed_is_tried_again_by_itself() {
    let mut s = read(&[]);
    let mine = || set(&["wrld"]);
    assert_eq!(s.due(0.0, true), None, "nothing failed");
    s.next(false, 3, mine);
    s.answered(&err(0), 3, &mine());
    assert!(s.unsent(&mine()) && !s.auto());
    let mut now = 100.0;
    for gap in [2.0, 4.0, 8.0, 16.0, 32.0, 60.0, 60.0] {
        assert_eq!((s.due(now, false), s.next(false, 3, mine)), (Some(gap), None));
        now += gap;
        assert_eq!(s.due(now, false), Some(0.0));
        assert_eq!(s.next(false, 3, mine), Some(Op::Add("wrld".into())));
        s.answered(&err(503), 3, &mine());
        assert!(s.auto(), "said once, not every time");
    }
    s.due(now, false);
    assert_eq!(s.due(now + 1.0, true), Some(0.0), "at once when the connection is back");
    s.next(false, 3, mine);
    s.answered(&Ok(list(&["wrld"])), 3, &mine());
    assert_eq!((s.next(false, 3, mine), s.due(now + 900.0, true), s.unsent(&mine())), (None, None, false));
    // A first read that failed is asked again too; signed out is no failure.
    for (status, again) in [(503, Some(Op::Read)), (401, None)] {
        let mut s = Sync::default();
        s.next(true, 1, mine);
        s.answered(&err(status), 1, &mine());
        s.due(0.0, false);
        s.due(2.0, false);
        assert_eq!(s.next(false, 1, mine), again, "{status}");
    }
}

/// The server leaves a word out of a list: it is asked about that one alone, and says why.
#[test]
fn s632_a_word_left_out_is_asked_about_alone() {
    let mut s = read(&[]);
    let mine = || set(&["good", "toolong"]);
    assert_eq!(s.next(false, 3, mine), Some(Op::Import(list(&["good", "toolong"]))));
    assert_eq!(s.answered(&Ok(list(&["good"])), 3, &mine()), Change::default());
    let op = s.next(false, 3, mine).unwrap();
    assert_eq!(op, Op::Add("toolong".into()));
    let no = WordsError { status: 400, message: "Too long.".into() };
    assert_eq!(said(&op, &no, true).unwrap(), "\u{201c}toolong\u{201d} was not added to your dictionary. Too long.");
    assert_eq!(s.answered(&Err(no), 3, &mine()), Change { add: vec![], remove: list(&["toolong"]) });
    assert_eq!(s.next(false, 4, || set(&["good"])), None);
}

/// A change the server refuses for good is taken back here and said once; the others still go up.
#[test]
fn s632_a_change_refused_for_good_does_not_stop_the_others() {
    for status in [400, 403, 405, 413] {
        let (mut mine, mut server) = (set(&[]), set(&["kept"]));
        let mut s = read(&["kept"]);
        mine.insert("later".into());
        let (mut g, mut told) = (3, vec![]);
        while let Some(op) = s.next(false, g, || mine.clone()) {
            let answer = match &op {
                Op::Remove(_) => err(status),
                Op::Add(w) => {
                    server.insert(w.clone());
                    Ok(server.iter().cloned().collect())
                }
                _ => panic!("{op:?}"),
            };
            told.extend(answer.as_ref().err().and_then(|e| said(&op, e, s.auto())));
            let change = s.answered(&answer, g, &mine);
            mine.extend(change.add);
            g += 1;
            assert!(g < 9, "{status}: asked again and again");
        }
        assert_eq!((&server, &mine), (&set(&["kept", "later"]), &set(&["kept", "later"])), "{status}");
        assert_eq!(told, [format!("\u{201c}kept\u{201d} was not removed from your dictionary. error {status}")]);
        assert!(!s.unsent(&mine) && s.due(900.0, true).is_none(), "{status}: nothing waits");
    }
}

/// A whole list refused: each word is asked about alone, so only the one it is about goes.
#[test]
fn s632_a_refused_list_is_asked_word_by_word() {
    let mut s = read(&[]);
    let mut mine = set(&["bad", "good"]);
    let op = s.next(false, 3, || mine.clone()).unwrap();
    assert_eq!((&op, said(&op, &err(413).unwrap_err(), false)), (&Op::Import(list(&["bad", "good"])), None));
    assert_eq!(s.answered(&err(413), 3, &mine), Change::default());
    assert_eq!(s.next(false, 3, || mine.clone()), Some(Op::Add("bad".into())));
    assert_eq!(s.answered(&err(400), 3, &mine), Change { add: vec![], remove: list(&["bad"]) });
    mine.remove("bad");
    assert_eq!(s.next(false, 4, || mine.clone()), Some(Op::Add("good".into())));
}

/// What passes by itself is not a refusal: kept, and tried again.
#[test]
fn s632_too_often_or_too_early_is_not_a_refusal() {
    for status in [0, 408, 425, 429, 500, 503] {
        let mut s = read(&["kept"]);
        s.next(false, 3, || set(&["kept", "wrld"]));
        assert_eq!(s.answered(&err(status), 3, &set(&["kept", "wrld"])), Change::default(), "{status}");
        s.due(0.0, false);
        assert_eq!((s.due(2.0, false), s.next(false, 3, || set(&["kept", "wrld"]))), (Some(0.0), Some(Op::Add("wrld".into()))), "{status}");
    }
}

/// The page's account is signed out, or another one answers: everything stays, and only a read is
/// sent until that account answers again.
#[test]
fn s632_words_wait_for_the_account_of_the_page() {
    for status in [401, crate::web::OTHER_PERSON] {
        let mine = || set(&["kept", "wrld"]);
        let mut s = read(&["kept"]);
        s.next(false, 3, mine);
        assert_eq!(s.answered(&err(status), 3, &mine()), Change::default(), "{status}");
        assert_eq!((s.next(false, 3, mine), s.due(900.0, true), s.unsent(&mine())), (None, None, true), "{status}");
        let more = || set(&["kept", "more", "wrld"]);
        assert_eq!(s.next(false, 4, more), Some(Op::Read), "{status}: a change here only asks who it is now");
        s.answered(&err(status), 4, &more());
        assert_eq!(s.next(false, 4, more), None);
        s.next(true, 4, more);
        s.answered(&Ok(list(&["kept"])), 4, &more());
        assert_eq!(s.next(false, 4, more), Some(Op::Import(list(&["more", "wrld"]))), "{status}: back again");
    }
}

/// Words made while nobody was signed in belong to no account.
#[test]
fn s632_words_made_while_nobody_was_signed_in_stay_on_the_page() {
    let mine = || set(&["wrld"]);
    let mut s = Sync::default();
    s.next(true, 1, mine);
    s.answered(&err(401), 1, &mine());
    s.nobody();
    assert!(s.unsent(&mine()), "closing the page asks first");
    assert_eq!((s.next(true, 2, mine), s.next(false, 3, mine)), (None, None));
}

#[test]
fn s632_a_kept_list_is_stored_for_one_account() {
    assert_ne!(kept_key("a1"), kept_key("b2"));
    // No username has a "/" in it, so this is never a list filed under one.
    assert_eq!(kept_key("a1"), "starbase.words.id/a1");
    let l = list(&["a", "o'neil", "two words"]);
    assert_eq!(read_kept(write_kept(&l).as_deref()), Some(l));
    assert_eq!((write_kept(&[]), read_kept(None), read_kept(Some("{"))), (None, Some(vec![]), None));
}

/// The server answers a removal, but the word is still in its list: asked once, then the adds go on.
#[test]
fn s632_a_removal_without_effect_does_not_hold_up_an_add() {
    let mut mine = set(&[]);
    let mut s = read(&["kept"]);
    let (mut g, mut asked) = (3, vec![]);
    for word in ["one", "two", "three"] {
        mine.insert(word.to_string());
        g += 1;
        for _ in 0..5 {
            let Some(op) = s.next(false, g, || mine.clone()) else { break };
            asked.push(op.clone());
            if !matches!(op, Op::Remove(_)) {
                assert_eq!(asked, [Op::Remove("kept".into()), Op::Add("one".into())]);
                return;
            }
            s.answered(&Ok(list(&["kept"])), g, &mine);
        }
    }
    panic!("no add was ever sent: {asked:?}");
}

/// It shows here again and is said; taken away again later, it is asked for again.
#[test]
fn s632_a_removal_without_effect_is_taken_back_and_said() {
    let mut s = read(&["kept"]);
    let there = list(&["kept"]);
    let op = s.next(false, 3, || set(&[])).unwrap();
    assert_eq!(
        still_there(&op, &there).unwrap(),
        "\u{201c}kept\u{201d} was not removed from your dictionary: it is still in the list on the server."
    );
    assert_eq!((still_there(&op, &[]), still_there(&Op::Add("kept".into()), &there)), (None, None));
    assert_eq!(s.answered(&Ok(there.clone()), 3, &set(&[])), Change { add: there, remove: vec![] });
    assert_eq!((s.next(false, 4, || set(&["kept"])), s.unsent(&set(&["kept"]))), (None, false));
    assert_eq!(s.next(false, 5, || set(&[])), Some(Op::Remove("kept".into())));
}
