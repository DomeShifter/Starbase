//! Card 418: which version each save goes over, and what may take the page.
use super::{
    Absent, Answer, Copied, Page, Save, Saves, SendStep, Step, copied, half_typed, may_send_unsent, next_step, no_download, not_opened, send_step,
    typed_too_early,
};
use starbase_design::save::Reply;
use starbase_design::ui::not_open::Why;

fn save(text: &str, base: &str) -> Save {
    Save { bytes: text.as_bytes().to_vec(), base: base.into(), made: Default::default() }
}

fn failed() -> Answer {
    Answer::TryAgain(Reply::Failed("disk full".into()))
}

const RETURNING: Page = Page::Returning { restored: false };
const RESTORED: Page = Page::Returning { restored: true };
const OLDER: Page = Page::Older { restored: false };

/// Looking at yet another version before the restored file is back does not make the older unsaved
/// work something to go on with.
#[test]
fn a_restore_is_remembered_while_other_versions_are_looked_at() {
    assert_eq!(Page::Live.look().back(), RETURNING);
    assert_eq!(RESTORED.look().look().back(), RESTORED);
    assert_eq!(next_step(RESTORED.look().back(), false, true), Step::PutAside);
}

/// A save overtaken by our own Restore is not blamed on someone else, and never takes the page.
#[test]
fn a_copy_takes_the_page_only_when_its_content_is_on_it() {
    assert_eq!(copied(Page::Live, false), Copied::Open);
    for page in [OLDER, RETURNING, Page::NotOpened] {
        assert_eq!(copied(page, false), Copied::Beside { restored: false }, "{page:?}");
    }
    for page in [RESTORED, RESTORED.look()] {
        assert_eq!(copied(page, false), Copied::Beside { restored: true }, "{page:?}");
    }
    for page in [Page::Live, OLDER, RETURNING, RESTORED, Page::NotOpened] {
        assert_eq!(copied(page, true), Copied::Beside { restored: true }, "{page:?}");
    }
}

/// Typing on while a save is on its way: the next one goes over the version that save made, so it
/// is never taken for a conflict.
#[test]
fn a_waiting_save_goes_over_the_version_our_own_save_made() {
    let mut s = Saves::default();
    let a = s.queue(save("a", "v1")).expect("sent at once");
    assert_eq!(s.queue(save("b", "v1")), None);
    assert_eq!(s.queue(save("c", "v1")), None);
    assert_eq!(s.answered(a, Answer::Stored("v2".into()), 1.0), Some(save("c", "v2")));
    assert!(s.unsaved() && s.busy());
    assert_eq!(s.answered(save("c", "v2"), Answer::Stored("v3".into()), 2.0), None);
    assert!(!s.unsaved());
}

/// Only our own saves move the version: after a failure or a copy beside the file it stays.
#[test]
fn a_waiting_save_keeps_its_version_when_ours_was_not_stored() {
    for answer in [failed(), Answer::Refused, Answer::Copied] {
        let mut s = Saves::default();
        let a = s.queue(save("a", "v1")).expect("sent at once");
        s.queue(save("b", "v1"));
        assert_eq!(s.answered(a, answer.clone(), 1.0), Some(save("b", "v1")), "{answer:?}");
        assert_eq!(s.kept(), None, "{answer:?}: the older one is never sent after the newer one");
    }
}

/// A failed save is sent again with the version it was typed on, whatever was read meanwhile.
#[test]
fn a_failed_save_is_tried_again_over_its_own_version() {
    let mut s = Saves::default();
    let a = s.queue(save("a", "v1")).expect("sent at once");
    assert_eq!(s.answered(a, failed(), 10.0), None);
    assert_eq!(s.kept(), Some(&save("a", "v1")));
    assert!(s.unsaved() && s.retrying());
    assert_eq!(s.due(11.0, false), None, "not before its time");
    assert_eq!(s.due(1000.0, true), None, "not while the page cannot save");
    assert_eq!(s.due(1000.0, false), Some(save("a", "v1")));
}

/// Refused for good: not tried again, but still kept and still unsaved, until newer content.
#[test]
fn a_refused_save_still_counts_as_unsaved() {
    let mut s = Saves::default();
    let a = s.queue(save("a", "v1")).expect("sent at once");
    assert_eq!(s.answered(a, Answer::Refused, 1.0), None);
    assert!(s.unsaved() && !s.busy() && !s.retrying());
    assert_eq!(s.kept(), Some(&save("a", "v1")));
    assert_eq!(s.due(f64::INFINITY, false), None);
    assert_eq!(s.queue(save("b", "v1")), Some(save("b", "v1")));
    assert_eq!(s.answered(save("b", "v1"), Answer::Stored("v2".into()), 2.0), None);
    assert!(!s.unsaved() && s.kept().is_none());
}

/// The way back to the file, for every state: unsaved work is shown again, except after a Restore,
/// which it must not undo; the file is read only when nothing of ours is left.
#[test]
fn the_way_back_never_drops_or_misplaces_unsaved_work() {
    for (page, busy, kept, want) in [
        (RETURNING, true, false, Step::Wait),
        (RETURNING, true, true, Step::Wait),
        (RETURNING, false, true, Step::ShowKept),
        (RETURNING, false, false, Step::Read),
        (RESTORED, true, false, Step::Wait),
        (RESTORED, true, true, Step::Wait),
        (RESTORED, false, true, Step::PutAside),
        (RESTORED, false, false, Step::Read),
    ] {
        assert_eq!(next_step(page, busy, kept), want, "{page:?} busy {busy} kept {kept}");
    }
    for page in [Page::Live, OLDER, RESTORED.look(), Page::NotOpened] {
        for (busy, kept) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(next_step(page, busy, kept), Step::Nothing, "{page:?}");
        }
    }
}

/// After a Restore the older unsaved work becomes a copy: never a save again, and unsaved until the
/// copy is made.
#[test]
fn work_from_before_a_restore_becomes_a_copy() {
    for refused in [false, true] {
        let mut s = Saves::default();
        let a = s.queue(save("a", "v1")).expect("sent at once");
        s.answered(a, if refused { Answer::Refused } else { failed() }, 10.0);
        s.put_aside(true);
        assert_eq!(s.due(f64::INFINITY, false), None, "it is not sent as a save");
        assert!(s.kept().is_none() && s.unsaved() && s.retrying());
        assert_eq!(s.take_aside(11.0), Some((b"a".to_vec(), true)));
        assert_eq!(s.take_aside(12.0), None, "one copy at a time");
        s.aside_done(false, 12.0);
        assert!(s.unsaved());
        assert_eq!(s.take_aside(13.0), None);
        assert_eq!(s.take_aside(27.0), Some((b"a".to_vec(), true)));
        s.aside_done(true, 28.0);
        assert!(!s.unsaved());
        assert_eq!(s.take_aside(100.0), None);
    }
}

/// Send waits: for a save on its way, one that waits or failed, typing, and the file itself.
#[test]
fn unsent_changes_take_the_page_only_when_nothing_else_is_unsaved() {
    assert!(may_send_unsent(Page::Live, false, false));
    for page in [Page::Live, OLDER, RETURNING, RESTORED, Page::NotOpened] {
        for (typing, unsaved) in [(false, false), (false, true), (true, false), (true, true)] {
            let free = page == Page::Live && !typing && !unsaved;
            assert_eq!(may_send_unsent(page, typing, unsaved), free, "{page:?} typing {typing} unsaved {unsaved}");
        }
    }
}

/// Card 683: Send puts another document on the page, and a reply that is half typed would go with this one.
#[test]
fn send_never_replaces_the_page_under_a_half_typed_reply() {
    let none = Saves::default();
    let mut refused = Saves::default();
    let a = refused.queue(save("a", "v1")).expect("sent at once");
    refused.answered(a, Answer::Refused, 1.0);
    for saves in [&none, &refused] {
        for typing in [false, true] {
            assert_eq!(send_step(Page::Live, typing, true, saves), SendStep::HalfTyped, "typing {typing}");
        }
    }
    assert_eq!(send_step(RETURNING, false, true, &none), SendStep::Wait);
    assert_eq!(
        half_typed("a reply to a comment"),
        "Not sent: you are still writing a reply to a comment. Finish or cancel it, then choose Send again."
    );
}

/// After a refused save nothing is tried again, so Send would wait for ever: the bar comes back.
#[test]
fn send_is_offered_again_when_waiting_cannot_help() {
    let mut s = Saves::default();
    assert_eq!(send_step(Page::Live, false, false, &s), SendStep::Now);
    let a = s.queue(save("a", "v1")).expect("sent at once");
    assert_eq!(send_step(Page::Live, false, false, &s), SendStep::Wait, "its answer is on the way");
    s.answered(a, Answer::Refused, 1.0);
    assert_eq!(send_step(Page::Live, false, false, &s), SendStep::OfferAgain);
    assert_eq!(send_step(Page::Live, true, false, &s), SendStep::Wait, "the typing is saved first");
    assert_eq!(send_step(RETURNING, false, false, &s), SendStep::Wait);
    assert_eq!(send_step(Page::NotOpened, false, false, &Saves::default()), SendStep::OfferAgain);

    let mut s = Saves::default();
    let a = s.queue(save("a", "v1")).expect("sent at once");
    s.answered(a, failed(), 1.0);
    assert_eq!(send_step(Page::Live, false, false, &s), SendStep::Wait, "it is tried again by itself");
}

/// Typing a password, or in any other box, is not typing into the page.
#[test]
fn only_typing_meant_for_the_page_is_said_to_be_too_early() {
    assert!(typed_too_early(RETURNING, false, false) && typed_too_early(RESTORED, false, false));
    for (asking, in_a_box) in [(true, false), (false, true), (true, true)] {
        assert!(!typed_too_early(RETURNING, asking, in_a_box), "asking {asking} box {in_a_box}");
    }
    for page in [Page::Live, OLDER, Page::NotOpened] {
        assert!(!typed_too_early(page, false, false), "{page:?}");
    }
}

/// A download is what is on the page: the file, or the older version once it is really there.
#[test]
fn only_what_really_opened_is_downloaded() {
    assert_eq!(no_download(Page::Live, false), None);
    for page in [OLDER, RESTORED.look()] {
        assert_eq!(no_download(page, true), None, "{page:?}");
        assert!(no_download(page, false).is_some(), "{page:?} not there yet");
    }
    for page in [RETURNING, RESTORED, Page::NotOpened] {
        for shown in [false, true] {
            assert!(no_download(page, shown).is_some(), "{page:?}");
        }
    }
}

/// Card 349 slice 3: refused while the page's own Restore was on its way. The work is kept, unsaved, over
/// its own version; the Restore's answer decides: done, it becomes a copy; failed, it is sent again.
#[test]
fn a_save_refused_during_a_restore_waits_for_its_answer() {
    for done in [true, false] {
        let mut s = Saves::default();
        let a = s.queue(save("a", "v1")).expect("sent at once");
        assert_eq!(s.answered(a, Answer::TryAgain(Reply::Changed), 10.0), None);
        assert!(s.unsaved(), "leaving the page asks first");
        assert_eq!(s.kept(), Some(&save("a", "v1")));
        assert_eq!(s.take_aside(11.0), None, "no copy yet");
        let back = Page::Returning { restored: done };
        assert_eq!(next_step(back, s.busy(), s.kept().is_some()), if done { Step::PutAside } else { Step::ShowKept });
        if done {
            s.put_aside(true);
            assert_eq!(s.due(1000.0, false), None, "never a save over the restored file");
            assert_eq!(s.take_aside(11.0), Some((b"a".to_vec(), true)));
        } else {
            assert_eq!(s.due(1000.0, false), Some(save("a", "v1")), "over the version it was made on");
        }
        assert!(s.unsaved());
    }
}

/// Card 647: the page stands only for a document that was never here.
#[test]
fn a_page_stands_there_only_while_the_document_was_never_here() {
    let mut a = Absent::default();
    for page in [Page::Live, RETURNING, OLDER, Page::NotOpened] {
        assert_eq!(a.shown(page, false), None, "nothing has gone wrong");
    }
    a.failed(Why::Away);
    assert_eq!(a.shown(RETURNING, false), Some((&Why::Away, true)), "it is asked for again");
    assert_eq!(a.shown(Page::NotOpened, false), Some((&Why::Away, false)));
    assert_eq!(a.shown(Page::NotOpened, true), None, "a question is on the page");
    a.came();
    assert_eq!(a.shown(RETURNING, false), None);
    a.failed(Why::NotHere);
    a.opened();
    assert_eq!(a.shown(Page::NotOpened, false), None);
    // Deleted or taken away while it is open: what is on the page stays in sight.
    a.failed(Why::NotHere);
    for page in [Page::Live, RETURNING, OLDER, Page::NotOpened] {
        assert_eq!(a.shown(page, false), None, "{page:?}");
    }
}

/// Started without an address, saved, and then gone or out of reach: it stays in sight.
#[test]
fn no_page_stands_over_a_document_that_was_started_here() {
    let mut a = Absent::new(false);
    a.failed(Why::NotHere);
    for page in [RETURNING, Page::NotOpened] {
        assert_eq!(a.shown(page, false), None, "{page:?}");
    }
    let mut a = Absent::new(true);
    a.failed(Why::NotHere);
    assert!(a.shown(Page::NotOpened, false).is_some(), "control: the address names it");
}

#[test]
fn a_document_that_needs_its_password_is_not_called_damaged() {
    assert_eq!(not_opened(crate::opening::DAMAGED), Why::Damaged);
    assert!(matches!(not_opened(crate::opening::LOCKED), Why::Said(w) if w.contains("password")));
    assert!(matches!(not_opened("too large"), Why::Said(w) if w.contains("too large")));
}
