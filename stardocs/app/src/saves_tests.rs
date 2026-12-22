//! Card 418: which version each save goes over, and what may take the page.
use super::{Answer, Copied, Page, Save, Saves, Step, copied, may_send_unsent, next_step};
use starbase_design::save::Reply;

fn save(text: &str, base: &str) -> Save {
    Save { bytes: text.as_bytes().to_vec(), base: base.into() }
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
