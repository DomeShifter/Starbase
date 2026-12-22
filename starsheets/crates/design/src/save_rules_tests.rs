//! Card 349: the save rules Docs and Slides share, one table per rule (the two apps' own tables of
//! cards 417 and 418 in one).

use crate::save_rules::{Copied, Page, Step, copied, next_step, typed_too_early};

const OLDER: Page = Page::Older { restored: false };
const BACK: Page = Page::Returning { restored: false };
const RESTORED: Page = Page::Returning { restored: true };
/// A Restore, and then another older version looked at before the restored file was back.
const OLDER_RESTORED: Page = Page::Older { restored: true };
const ALL: [Page; 6] = [Page::Live, OLDER, OLDER_RESTORED, BACK, RESTORED, Page::NotOpened];

/// Whatever is looked at on the way, a Restore is remembered until the file itself is back.
#[test]
fn save_rules_a_restore_is_remembered_on_the_way_back() {
    for (page, restored) in [(Page::Live, false), (OLDER, false), (OLDER_RESTORED, true), (BACK, false), (RESTORED, true), (Page::NotOpened, false)] {
        assert_eq!(page.restored(), restored, "{page:?}");
        assert_eq!(page.look(), Page::Older { restored }, "{page:?}: an older version is picked");
        assert_eq!(page.back(), Page::Returning { restored }, "{page:?}: back to the file");
        assert_eq!(page.look().look().back(), Page::Returning { restored }, "{page:?}: two of them");
    }
}

/// Every state: unsaved work comes back on the page, except after a Restore, which it must not undo;
/// the file is read only when nothing of ours is left.
#[test]
fn save_rules_way_back_never_drops_or_misplaces_unsaved_work() {
    let mut seen = 0;
    for (page, busy, kept, want, why) in [
        (BACK, true, false, Step::Wait, "a read now could miss the save on its way"),
        (BACK, true, true, Step::Wait, "the same"),
        (BACK, false, true, Step::ShowKept, "unsaved work comes back, it is not replaced by a read"),
        (BACK, false, false, Step::Read, "nothing unsaved: the file as it is now"),
        (RESTORED, true, false, Step::Wait, "its answer decides"),
        (RESTORED, true, true, Step::Wait, "its answer decides"),
        (RESTORED, false, true, Step::PutAside, "an older save never undoes a Restore"),
        (RESTORED, false, false, Step::Read, "the restored file"),
    ] {
        assert_eq!(next_step(page, busy, kept), want, "{page:?} busy={busy} kept={kept}: {why}");
        seen += 1;
    }
    for page in ALL.into_iter().filter(|p| !matches!(p, Page::Returning { .. })) {
        for (busy, kept) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(next_step(page, busy, kept), Step::Nothing, "{page:?} busy={busy} kept={kept}: not on its way");
            seen += 1;
        }
    }
    assert_eq!(seen, ALL.len() * 4, "every state is in the table");
}

/// A copy takes the page only when its content is on it, and a save overtaken by our own Restore is
/// not blamed on someone else.
#[test]
fn save_rules_copy_takes_the_page_only_when_its_content_is_on_it() {
    let beside = |restored| Copied::Beside { restored };
    for (page, want) in [
        (Page::Live, Copied::Open),
        (OLDER, beside(false)),
        (OLDER_RESTORED, beside(true)),
        (BACK, beside(false)),
        (RESTORED, beside(true)),
        (Page::NotOpened, beside(false)),
    ] {
        assert_eq!(copied(page, false), want, "{page:?}");
        assert_eq!(copied(page, true), beside(true), "{page:?}, a Restore is on its way");
    }
}

/// Typing in another box, or while the page is not simply on its way, is not typing on the page.
#[test]
fn save_rules_only_typing_meant_for_the_page_is_too_early() {
    for page in ALL {
        let on_its_way = page == BACK || page == RESTORED;
        assert_eq!(typed_too_early(page, false, false), on_its_way, "{page:?}");
        for (not_coming, in_a_box) in [(true, false), (false, true), (true, true)] {
            assert!(!typed_too_early(page, not_coming, in_a_box), "{page:?} not_coming={not_coming} in_a_box={in_a_box}");
        }
    }
}
