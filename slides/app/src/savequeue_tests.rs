//! The save rules of a server presentation (cards 329 and 417), as tables and short histories.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use crate::savequeue::{
    Answer, Copied, Go, Next, Page, Save, SaveQueue, Step, back_to_file, copied, copy_in_own_files, may_save, may_show, next, next_step,
    typed_too_early,
};

const WAIT: f64 = 15_000.0;
const BACK: Page = Page::Returning { restored: false };
const RESTORED: Page = Page::Returning { restored: true };

fn save(bytes: &str, base: &str) -> Save {
    Save { bytes: bytes.as_bytes().to_vec(), base: base.to_string() }
}

fn stored(version: &str) -> Answer {
    Answer::Stored(version.to_string())
}

/// A queue whose save `bytes`, made on `base`, failed at 1 s.
fn failed(bytes: &str, base: &str) -> SaveQueue {
    let mut q = SaveQueue::default();
    let sent = q.queue(save(bytes, base)).unwrap();
    assert_eq!(q.answered(sent, Answer::TryAgain, 1_000.0), None);
    q
}

#[test]
fn s417_way_back_table() {
    for (page, busy, kept, want, why) in [
        (Page::Live, true, true, Step::Nothing, "the file is on the page"),
        (Page::Live.look(), false, true, Step::Nothing, "still looking at an older version"),
        (BACK, true, false, Step::Wait, "a read now could miss the save on its way"),
        (BACK, true, true, Step::Wait, "the same"),
        (BACK, false, true, Step::ShowKept, "unsaved work comes back, it is not replaced by a read"),
        (BACK, false, false, Step::Read, "nothing unsaved: the file as it is now"),
        (RESTORED, true, true, Step::Wait, "its answer decides"),
        (RESTORED, false, true, Step::PutAside, "an older save never undoes a Restore"),
        (RESTORED, false, false, Step::Read, "the restored file"),
    ] {
        assert_eq!(next_step(page, busy, kept), want, "{page:?} busy={busy} kept={kept}: {why}");
    }
}

#[test]
fn s417_read_file_goes_on_the_page_only_when_nothing_is_lost() {
    for (page, first, same_base, unsaved, want, why) in [
        (Page::Live, true, true, false, true, "opening the presentation"),
        (Page::Live, false, true, false, true, "opening Version history shows the newest file"),
        (Page::Live, false, true, true, false, "typing is not on the server yet"),
        (Page::Live, false, false, false, false, "a save landed since: the read is older than the page"),
        (Page::Live.look(), false, true, false, false, "an older version was picked meanwhile"),
        (BACK, false, false, true, true, "the way back ends only with the file itself"),
        (RESTORED, false, true, false, true, "the restored file"),
    ] {
        assert_eq!(may_show(page, first, same_base, unsaved), want, "{page:?} first={first} same_base={same_base} unsaved={unsaved}: {why}");
    }
}

/// Fault 1: however late it is tried again, a failed save goes with the version it was made on, so
/// the server refuses it (409) when someone saved a newer one.
#[test]
fn s417_failed_save_keeps_its_own_version() {
    let mut q = failed("ADATWO", "v1");
    assert_eq!(q.kept(), Some(&save("ADATWO", "v1")));
    assert_eq!(q.take_due_unless(1_000.0 + WAIT, WAIT, false), Some(save("ADATWO", "v1")));
}

/// After a Restore the failed save is never sent as a save: only as a copy, and it counts as
/// unsaved until that copy is made.
#[test]
fn s417_restore_turns_the_kept_save_into_a_copy() {
    let mut q = failed("ADATWO", "v1");
    q.put_aside(true);
    assert_eq!(q.take_due_unless(1_000.0 + 9.0 * WAIT, WAIT, false), None, "never sent over the restored file");
    assert!(q.unsaved() && q.retrying(), "still to be kept");
    assert_eq!(q.take_aside(2_000.0, WAIT), Some((b"ADATWO".to_vec(), true)), "copied at once");
    assert_eq!(q.take_aside(2_000.0 + 2.0 * WAIT, WAIT), None, "one try at a time");
    q.aside_done(false, 3_000.0);
    assert!(q.unsaved(), "the copy failed: still unsaved");
    assert_eq!(q.take_aside(3_000.0 + WAIT - 1.0, WAIT), None, "not yet");
    assert!(q.take_aside(3_000.0 + WAIT, WAIT).is_some(), "tried again");
    q.aside_done(true, 4_000.0 + WAIT);
    assert!(!q.unsaved(), "kept as a copy");
}

/// Going back, or a Restore, while the save is still on its way: its answer is waited for, and only
/// then does the queue say which way it goes.
#[test]
fn s417_way_back_waits_for_the_save_on_its_way() {
    let step = |q: &SaveQueue, page| next_step(page, q.busy(), q.kept().is_some());
    for (answer, back, restored) in [
        (stored("v2"), Step::Read, Step::Read),
        (Answer::Copied, Step::Read, Step::Read),
        (Answer::TryAgain, Step::ShowKept, Step::PutAside),
        (Answer::Refused, Step::ShowKept, Step::PutAside),
    ] {
        let mut q = SaveQueue::default();
        let sent = q.queue(save("A", "v1")).unwrap();
        assert_eq!((step(&q, BACK), step(&q, RESTORED)), (Step::Wait, Step::Wait));
        q.answered(sent, answer.clone(), 1_000.0);
        assert_eq!((step(&q, BACK), step(&q, RESTORED)), (back, restored), "{answer:?}");
    }
}

/// Content that could not go on the page again is a copy too, but no Restore is named for it.
#[test]
fn s417b_copy_knows_whether_a_restore_made_it() {
    for restored in [false, true] {
        let mut q = failed("ADATWO", "v1");
        q.put_aside(restored);
        assert_eq!(q.take_aside(2_000.0, WAIT), Some((b"ADATWO".to_vec(), restored)));
    }
}

/// Editing the restored file while the copy is still to be made loses neither.
#[test]
fn s417_new_save_does_not_drop_what_was_put_aside() {
    let mut q = failed("ADATWO", "v1");
    q.put_aside(true);
    let sent = q.queue(save("MORE", "v2")).unwrap();
    assert_eq!(q.answered(sent, stored("v3"), 2_000.0), None);
    assert!(q.unsaved());
    assert_eq!(q.take_aside(2_000.0, WAIT), Some((b"ADATWO".to_vec(), true)));
}

/// Fast typing: B is typed while A is on its way, and goes over the version A made. With A's old
/// version it would be refused and leave a needless conflicted copy.
#[test]
fn s417_waiting_save_follows_our_own_save() {
    let mut q = SaveQueue::default();
    let a = q.queue(save("A", "v1")).unwrap();
    assert_eq!(q.queue(save("AB", "v1")), None);
    assert_eq!(q.answered(a, stored("v2"), 1_000.0), Some(save("AB", "v2")));
}

/// A was not stored (or is a copy the page did not move to): B keeps the version both were made on.
#[test]
fn s417_waiting_save_keeps_its_version_when_ours_was_not_stored() {
    for answer in [Answer::TryAgain, Answer::Refused, Answer::Copied] {
        let mut q = SaveQueue::default();
        let a = q.queue(save("A", "v1")).unwrap();
        q.queue(save("AB", "v1"));
        assert_eq!(q.answered(a, answer.clone(), 1_000.0), Some(save("AB", "v1")), "{answer:?}");
    }
}

/// A refused save (403) is not sent again by itself, but its content is kept and still unsaved.
#[test]
fn s417_refused_save_is_kept_and_unsaved() {
    let mut q = SaveQueue::default();
    let sent = q.queue(save("A", "v1")).unwrap();
    q.answered(sent, Answer::Refused, 1_000.0);
    assert!(q.unsaved(), "closing the tab still asks");
    assert_eq!(q.kept(), Some(&save("A", "v1")));
    assert_eq!(q.take_due_unless(1e12, WAIT, false), None, "not tried again by itself");
}

/// Card 329: A is on its way, B waits, A fails, B is saved. Nothing may be sent again after that.
#[test]
fn failed_older_save_is_never_resent_after_a_newer_one_saved() {
    let mut q = SaveQueue::default();
    let a = q.queue(save("A", "v1")).unwrap();
    assert_eq!(q.queue(save("B", "v1")), None, "B waits for A");
    let b = q.answered(a, Answer::TryAgain, 1_000.0).unwrap();
    assert_eq!(b.bytes, b"B", "B goes next");
    assert_eq!(q.answered(b, stored("v2"), 2_000.0), None, "B saved");
    assert_eq!(q.take_due_unless(2_000.0 + 2.0 * WAIT, WAIT, false), None, "A is never sent again");
    assert!(!q.unsaved(), "everything is on the server");
}

/// Card 329: a failed save with nothing newer is tried again, once, after the wait.
#[test]
fn newest_failed_save_is_retried_once() {
    let mut q = failed("A", "v1");
    assert!(q.unsaved() && q.retrying());
    assert_eq!(q.take_due_unless(1_000.0 + WAIT - 1.0, WAIT, false), None, "not yet");
    assert!(q.take_due_unless(1_000.0 + WAIT, WAIT, false).is_some());
    assert_eq!(q.take_due_unless(1_000.0 + 2.0 * WAIT, WAIT, false), None, "taken once");
}

/// Card 329: B fails too after A failed: only B (the newest) is kept to try again.
#[test]
fn only_the_newest_failed_save_is_kept() {
    let mut q = SaveQueue::default();
    let a = q.queue(save("A", "v1")).unwrap();
    q.queue(save("B", "v1"));
    let b = q.answered(a, Answer::TryAgain, 1_000.0).unwrap();
    assert_eq!(q.answered(b, Answer::TryAgain, 2_000.0), None);
    assert_eq!(q.take_due_unless(2_000.0 + WAIT, WAIT, false).unwrap().bytes, b"B");
}

/// A new edit replaces the failed save it was typed on top of.
#[test]
fn new_save_replaces_the_kept_one() {
    let mut q = failed("A", "v1");
    let sent = q.queue(save("AB", "v1")).unwrap();
    assert_eq!(q.kept(), None);
    assert_eq!(q.answered(sent, stored("v2"), 2_000.0), None);
    assert_eq!(q.take_due_unless(1e9, WAIT, false), None);
}

/// Typing during a folder move is not taken (so it is never called saved) and goes after it.
#[test]
fn s417b_page_is_saved_only_when_it_is_the_file_and_can_be() {
    let older = Page::Live.look();
    for (page, view_only, moving, want, why) in [
        (Page::Live, false, false, true, "the usual case, and once a move has ended"),
        (Page::Live, false, true, false, "the folder is being moved: kept on the page"),
        (Page::Live, true, false, false, "a viewer"),
        (older, false, false, false, "an older version is on the page"),
        (BACK, false, false, false, "still the older version"),
        (RESTORED, false, false, false, "still what was there before the Restore"),
    ] {
        assert_eq!(may_save(page, view_only, moving), want, "{page:?} view_only={view_only} moving={moving}: {why}");
    }
}

/// Only the server's "changed elsewhere" is a conflict; a folder being moved is a failed save.
#[test]
fn s417b_only_changed_elsewhere_makes_a_copy() {
    let moving = "\u{201c}Team\u{201d} is being moved. Try again when it has finished.";
    let said = |t: &str| Next::TryAgain(t.to_string());
    for (answer, why, want) in [
        (Ok(200), "", Next::Saved),
        (Ok(201), "", Next::Saved),
        (Ok(409), "changed elsewhere", Next::KeepCopy),
        (Ok(409), moving, said("Not saved: \u{201c}Team\u{201d} is being moved. Try again when it has finished")),
        (Ok(401), "sign in", Next::SignedOut),
        (Ok(403), "You can only view that.", Next::NotAllowed),
        (Ok(500), "disk full", said("Not saved (disk full)")),
        (Err("cut".to_string()), "", said("Not saved: couldn't reach the server (cut)")),
    ] {
        assert_eq!(next(answer.clone(), why, false), want, "{answer:?} {why}");
        let restoring = if want == Next::KeepCopy { Next::AwaitRestore } else { want };
        assert_eq!(next(answer.clone(), why, true), restoring, "a Restore is on its way: {answer:?} {why}");
    }
}

/// Someone who may edit the file but not add files to its folder gets the copy in their own files.
#[test]
fn s417b_copy_goes_to_own_files_when_the_folder_is_closed() {
    for (code, folder, want, why) in [
        (403, "ada/Team", true, "she may only view the folder"),
        (404, "ada/Team", true, "the folder is hidden from her, or gone"),
        (403, "", false, "her own files refused it already"),
        (201, "ada/Team", false, "made"),
        (409, "ada/Team", false, "the folder is being moved: tried again there"),
        (500, "ada/Team", false, "the disk is full: tried again there"),
    ] {
        assert_eq!(copy_in_own_files(code, folder), want, "{code} {folder:?}: {why}");
    }
}

/// Another version looked at, or the history closed, before the restored file is back: older unsaved
/// work still becomes a copy, and the file is not read twice.
#[test]
fn s417b_restore_is_remembered_on_the_way_back() {
    for (page, unsaved, want, why) in [
        (Page::Live, false, Go::ReadQuietly, "history was opened: it may show a newer file"),
        (Page::Live, true, Go::Nothing, "what is read could not be shown"),
        (Page::Live.look(), true, Go::Back(BACK), "back from an older version"),
        (BACK, false, Go::Nothing, "on its way already"),
        (RESTORED, true, Go::Nothing, "on its way already, still after a Restore"),
        (RESTORED.look().look(), true, Go::Back(RESTORED), "older versions looked at meanwhile"),
    ] {
        assert_eq!(back_to_file(page, unsaved), want, "{page:?} unsaved={unsaved}: {why}");
    }
}

/// Typing in another box is not typing on the slide: it goes on, and nothing is said.
#[test]
fn s417b_only_typing_on_the_slide_is_too_early() {
    for page in [BACK, RESTORED] {
        assert!(typed_too_early(page, false, false), "{page:?}");
        assert!(!typed_too_early(page, false, true), "{page:?}: a text box has the keyboard");
        assert!(!typed_too_early(page, true, false), "{page:?}: the file was taken away, so it won't open");
    }
    for page in [Page::Live, Page::Live.look(), RESTORED.look()] {
        assert!(!typed_too_early(page, false, false), "{page:?}");
    }
}

/// A save overtaken by our own Restore is not blamed on someone else, and never takes the page.
#[test]
fn s417b_copy_takes_the_page_only_when_its_content_is_on_it() {
    assert_eq!(copied(Page::Live, false), Copied::Open);
    for page in [Page::Live.look(), BACK] {
        assert_eq!(copied(page, false), Copied::Beside { restored: false }, "{page:?}");
    }
    for page in [RESTORED, RESTORED.look()] {
        assert_eq!(copied(page, false), Copied::Beside { restored: true }, "{page:?}");
    }
    for page in [Page::Live, Page::Live.look(), BACK, RESTORED] {
        assert_eq!(copied(page, true), Copied::Beside { restored: true }, "{page:?}, a Restore is on its way");
    }
}

/// What Slides does with an answer to a save; `restoring`: a Restore is on its way.
fn does(answer: Result<u16, String>, why: &str, restoring: bool) -> Next {
    next(answer, why, restoring)
}

/// Card 349 slice 3: every answer the server can give, in Slides' own words. (Slides has no first save
/// of another kind of file, and nobody who may only comment.)
#[test]
fn s349e_next_step_after_every_answer() {
    let again = |t: &str| Next::TryAgain(t.to_string());
    let moving = "\u{201c}Team\u{201d} is being moved. Try again when it has finished.";
    let person = "You're signed in as Ben now. This page belongs to Ann: sign in as Ann to save it.";
    let mut seen = 0;
    for restoring in [false, true] {
        for (answer, why, want) in [
            (Ok(200), "", Next::Saved),
            (Ok(201), "", Next::Saved),
            (Ok(401), "sign in", Next::SignedOut),
            (Ok(403), "view only", Next::NotAllowed),
            (Ok(404), "not found", again("Not saved (not found)")),
            (Ok(409), "changed elsewhere", if restoring { Next::AwaitRestore } else { Next::KeepCopy }),
            (Ok(409), moving, again("Not saved: \u{201c}Team\u{201d} is being moved. Try again when it has finished")),
            // Without the server's own words nobody can tell a conflict: tried again, never a copy.
            (Ok(409), "error 409", again("Not saved: error 409")),
            (Ok(428), "If-Match required", again("Not saved (If-Match required)")),
            (Ok(0), "error 0", again("Not saved (error 0)")),
            (Ok(413), "too big", again("Not saved (too big)")),
            // Card 424: decided by the status alone, before anything is read as a conflict.
            (Ok(422), person, again(&format!("Not saved ({person})"))),
            (Ok(422), "changed elsewhere", again("Not saved (changed elsewhere)")),
            (Ok(422), "not a presentation", again("Not saved (not a presentation)")),
            (Ok(429), "too many requests", again("Not saved (too many requests)")),
            (Ok(500), "disk full", again("Not saved (disk full)")),
            (Ok(502), "bad gateway", again("Not saved (bad gateway)")),
            (Ok(503), "unavailable", again("Not saved (unavailable)")),
            (Ok(504), "timed out", again("Not saved (timed out)")),
            (Err("cut".to_string()), "", again("Not saved: couldn't reach the server (cut)")),
        ] {
            assert_eq!(does(answer.clone(), why, restoring), want, "{answer:?} {why:?}, restoring {restoring}");
            seen += 1;
        }
    }
    assert_eq!(seen, 20 * 2);
}
