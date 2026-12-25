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
