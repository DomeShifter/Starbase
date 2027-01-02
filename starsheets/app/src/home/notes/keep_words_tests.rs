//! Card 680: orders of delete, undo and restore after which words that were typed are on no page and not on the server.
//! "Not here" can be about the whole notebook (in the Notebook Bin, not shared any more) or about one note.

use super::book::State;
use super::state::{ItemOp, Notes, Words};
use super::unsaved_tests::{Line, NOT_YOURS, Server, answer, delete, frame, page, settle, type_in, undo};

/// Note "b" is in the Bin with its words, and brought back here; that hasn't been sent.
fn undone() -> (Notes, Server) {
    let (mut n, mut s) = page();
    type_in(&mut n, "b", "a dozen");
    settle(&mut n, &mut s);
    delete(&mut n, "b");
    settle(&mut n, &mut s);
    assert!(s.binned("b"));
    undo(&mut n, "b");
    (n, s)
}

/// The notebook is brought back in the other tab: "Try again" here, and typing goes on.
fn back_again(n: &mut Notes, s: &mut Server) {
    s.hidden = false;
    n.retry = true;
    settle(n, s);
    type_in(n, "a", "typed after");
    settle(n, s);
    assert_eq!(s.text("a").as_deref(), Some("typed after"));
}

fn forget(n: &mut Notes, id: &str) {
    n.queue_op(id, "forget");
    assert!(n.book.as_mut().unwrap().delete_forever(id));
    n.dirty = true;
}

fn binned_here(n: &Notes, id: &str) -> Option<bool> {
    n.book.as_ref().unwrap().get(id).map(|x| x.state == State::Binned)
}

/// A note is restored while its notebook is in the Bin: "not here" is about the notebook, not about the note.
#[test]
fn notes_keep_words_of_a_note_restored_while_its_notebook_is_deleted() {
    let (mut n, mut s) = undone();
    s.hidden = true;
    assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "restore");
    assert_eq!((n.problem(), n.unsaved_work()), (Some(NOT_YOURS), true), "said, and leaving asks");
    back_again(&mut n, &mut s);
    assert_eq!(s.text("b").as_deref(), Some("a dozen"), "out of the Bin: {:?}", s.notes());
}

/// The same, with words typed in the note before the answer came.
#[test]
fn notes_keep_words_typed_in_a_note_restored_while_its_notebook_is_deleted() {
    let (mut n, mut s) = undone();
    type_in(&mut n, "b", "a dozen, brown");
    s.hidden = true;
    assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "restore");
    back_again(&mut n, &mut s);
    assert_eq!(s.text("b").as_deref(), Some("a dozen, brown"), "{:?}", s.notes());
}

/// A delete, a restore and a delete for good, each while the notebook is away: it waits, the same one is sent again, and
/// it is done once the notebook is back.
#[test]
fn notes_keep_words_every_bin_step_waits_while_the_notebook_is_away() {
    for what in ["bin", "restore", "forget"] {
        let (mut n, mut s) = page();
        if what != "bin" {
            delete(&mut n, "b");
            settle(&mut n, &mut s);
        }
        match what {
            "bin" => delete(&mut n, "b"),
            "restore" => undo(&mut n, "b"),
            _ => forget(&mut n, "b"),
        }
        let asked = n.ops.clone();
        s.hidden = true;
        assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), what);
        assert_eq!((&n.ops, n.problem(), n.said.as_deref()), (&asked, Some(NOT_YOURS), None), "{what}");
        back_again(&mut n, &mut s);
        assert_eq!((s.binned("b"), s.text("b").is_some()), (what == "bin", what == "restore"), "{what}: {:?}", s.notes());
        assert!(n.ops.is_empty() && !n.unsaved_work(), "{what}");
    }
}

/// Nothing was typed while the notebook was away: what is typed once it is back is saved without a click, as ever.
#[test]
fn notes_keep_words_typed_once_the_notebook_is_back_are_saved_without_a_click() {
    let (mut n, mut s) = page();
    delete(&mut n, "b");
    s.hidden = true;
    assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "bin");
    s.hidden = false;
    type_in(&mut n, "a", "typed after");
    settle(&mut n, &mut s);
    assert_eq!(s.text("a").as_deref(), Some("typed after"));
    assert!(s.binned("b"), "and the delete is done: {:?}", s.notes());
}

/// While the notebook stays away the same is sent again with longer and longer pauses, never in a row.
#[test]
fn notes_keep_words_the_pauses_grow_while_the_notebook_is_away() {
    let (mut n, mut s) = undone();
    s.hidden = true;
    let mut now = 0.0;
    assert_eq!(frame(&mut n, &mut s, Line::Fine, now), "restore");
    for wait in [2.0, 4.0, 8.0, 16.0, 30.0, 30.0] {
        for t in [now, now + wait - 0.1] {
            assert_eq!(frame(&mut n, &mut s, Line::Fine, t), "", "not before {wait} s");
        }
        now += wait;
        assert_eq!(frame(&mut n, &mut s, Line::Fine, now), "restore", "after {wait} s");
    }
}

/// Restored while the notebook is away, typed in, and deleted again: the restore isn't forgotten, or the words would never
/// reach the note in the Bin.
#[test]
fn notes_keep_words_of_a_note_deleted_again_while_its_notebook_is_away() {
    let (mut n, mut s) = undone();
    assert_eq!(n.sends_now(0.0).0.map(|op| op.what), Some("restore"));
    type_in(&mut n, "b", "a dozen, brown");
    delete(&mut n, "b");
    assert_eq!(n.ops.last().map(|o| o.words), Some(Words::Unsaved));
    s.hidden = true;
    let restore = n.ops[0].clone();
    let away = s.op(&restore);
    answer(&mut n, away);
    assert!(n.ops.iter().map(|o| o.what).eq(["restore", "bin"]), "{:?}", n.ops);
    back_again(&mut n, &mut s);
    let b = s.notes().into_iter().find(|x| x["id"] == "b").unwrap();
    assert_eq!((b["state"].as_str(), b["text"].as_str()), (Some("binned"), Some("a dozen, brown")));
}

/// Restored while the notebook is away, then typed in. When the notebook is back the note itself is gone for good, or was
/// deleted again there: the words are still known as typed since the restore, and stay.
#[test]
fn notes_keep_words_typed_while_away_when_the_note_is_gone_afterwards() {
    for gone in [true, false] {
        let (mut n, mut s) = undone();
        s.hidden = true;
        assert_eq!(frame(&mut n, &mut s, Line::Fine, 0.0), "restore");
        type_in(&mut n, "b", "a dozen, brown");
        s.hidden = false;
        let there = |what| ItemOp { note: "b".into(), what, binned: None, words: Words::Saved };
        if gone {
            s.op(&there("forget"));
        } else {
            s.op(&there("restore"));
            s.op(&there("bin"));
        }
        back_again(&mut n, &mut s);
        let kept = s.notes().iter().any(|x| x["text"] == "a dozen, brown" && x["state"] != "binned");
        assert!(kept, "gone: {gone}: {:?}", s.notes());
    }
}

/// An Undo before the delete is answered: the answer mustn't put the note among those that "Empty bin" deletes.
#[test]
fn notes_keep_words_of_an_undone_note_when_the_bin_is_emptied() {
    let (mut n, mut s) = page();
    delete(&mut n, "b");
    let op = n.sends_now(0.0).0.unwrap();
    undo(&mut n, "b");
    type_in(&mut n, "b", "a dozen");
    let done = s.op(&op);
    answer(&mut n, done);
    // What "Empty bin" and its question do with the notes that the Bin shows now.
    let shown: Vec<String> = n.book.as_ref().unwrap().notes.iter().filter(|x| x.state == State::Binned).map(|x| x.id.clone()).collect();
    for id in shown {
        forget(&mut n, &id);
    }
    settle(&mut n, &mut s);
    type_in(&mut n, "a", "typed after");
    settle(&mut n, &mut s);
    assert_eq!(s.text("b").as_deref(), Some("a dozen"), "{:?}", s.notes());
}

/// The other way round: deleted again before the restore is answered (or sent twice, its first answer lost). The note stays in
/// the Bin, as the person left it.
#[test]
fn notes_keep_words_a_note_deleted_again_does_not_come_back_for_a_moment() {
    for first in [Line::Fine, Line::Lost] {
        let (mut n, mut s) = undone();
        if first == Line::Lost {
            assert_eq!(frame(&mut n, &mut s, Line::Lost, 0.0), "restore");
            n.retry = true;
        }
        let op = n.sends_now(1.0).0.unwrap();
        assert_eq!(op.what, "restore");
        delete(&mut n, "b");
        let done = s.op(&op);
        answer(&mut n, done);
        assert_eq!(binned_here(&n, "b"), Some(true));
        settle(&mut n, &mut s);
        assert!(s.binned("b") && binned_here(&n, "b") == Some(true), "{:?}", s.notes());
    }
}

/// Typing, deletes, undos and "Empty bin" in any order, while answers are lost, the server is away or the notebook is in the
/// Notebook Bin. The page always shows each note where the person last put it, and in the end the server has it there too,
/// with the last words.
#[test]
fn notes_keep_words_at_random_the_last_wish_is_done() {
    let mut met = [0; 4];
    for seed in 0..1_500u64 {
        let mut dice = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) + 1;
        let mut die = |n: usize| {
            dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (dice >> 33) as usize % n
        };
        let (mut n, mut s) = page();
        // Each note: its last words, and whether it is in the Bin. Deleted for good: not in the list any more.
        let mut wish = vec![("a", "words".to_string(), false), ("b", "six".to_string(), false)];
        let (mut now, mut log) = (0.0, vec![]);
        for step in 0..30 {
            now += [0.1, 3.0, 40.0][die(3)];
            let at = die(2);
            match (die(8), wish.get(at).cloned()) {
                (0 | 1, Some((id, _, false))) => {
                    wish[at].1 = format!("w{step}");
                    type_in(&mut n, id, &wish[at].1);
                    log.push(format!("types w{step} in {id}"));
                }
                (2, Some((id, _, false))) => {
                    delete(&mut n, id);
                    wish[at].2 = true;
                    log.push(format!("deletes {id}"));
                }
                (2 | 3, Some((id, _, true))) => {
                    undo(&mut n, id);
                    wish[at].2 = false;
                    log.push(format!("brings {id} back"));
                }
                (4, _) if die(3) == 0 => {
                    for id in ["a", "b"].into_iter().filter(|id| binned_here(&n, id) == Some(true)).collect::<Vec<_>>() {
                        forget(&mut n, id);
                        wish.retain(|w| w.0 != id);
                        log.push(format!("empties the Bin of {id}"));
                        met[0] += 1;
                    }
                }
                (5, _) => {
                    s.hidden = !s.hidden;
                    log.push(format!("the notebook is away: {}", s.hidden));
                }
                _ => {
                    let line = [Line::Fine, Line::Fine, Line::Away, Line::Lost][die(4)];
                    let what = frame(&mut n, &mut s, line, now);
                    met[1] += usize::from(s.hidden && matches!(what, "bin" | "restore" | "forget"));
                    met[2] += usize::from(line == Line::Lost && !what.is_empty());
                    log.push(format!("sends {what:?}"));
                }
            }
            for (id, _, binned) in &wish {
                assert_eq!(binned_here(&n, id), Some(*binned), "seed {seed}: {id} here\n{}", log.join("\n"));
            }
        }
        (s.hidden, n.retry) = (false, true);
        for i in 0..200 {
            let what = frame(&mut n, &mut s, Line::Fine, now + 100.0 + f64::from(i));
            if !what.is_empty() {
                log.push(format!("at last {what}"));
            }
        }
        let log = log.join("\n");
        assert!(!n.unsaved_work() && n.problem().is_none(), "seed {seed}: {:?}\n{log}", n.problem());
        for (id, words, binned) in &wish {
            let there = s.notes().into_iter().find(|x| x["id"] == *id).unwrap_or_else(|| panic!("seed {seed}: {id} is lost\n{log}"));
            assert_eq!((there["text"].as_str(), there["state"] == "binned"), (Some(words.as_str()), *binned), "seed {seed}: {id}\n{log}");
        }
        met[3] += wish.len();
    }
    assert!(met.iter().all(|m| *m > 300), "what was met: {met:?}");
}
