//! Card 349: the save rules Docs and Slides share, one table per rule (the two apps' own tables of
//! cards 417 and 418 in one).

use crate::save_rules::{
    CHANGED, Copied, Next, Page, Step, Who, conflicted_copy, copied, copy_in_own_files, copy_words, next, next_step, restored_place, split_or,
    take_place, typed_too_early,
};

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

/// Card 349 slice 2: Docs' and Slides' names, in the browser and on this computer (the same table as
/// the apps' copy_name_tests.rs).
#[test]
fn save_rules_copy_name_is_the_same_as_ever() {
    for (name, want) in [
        ("Plan.docx", "Plan (conflicted copy).docx"),
        ("Plan", "Plan (conflicted copy).pptx"),
        (".hidden", ".hidden (conflicted copy).pptx"),
        ("Plan.old.docx", "Plan.old (conflicted copy).docx"),
        ("Plan v1.2 final", "Plan v1 (conflicted copy).2 final"),
        ("Plan.verylongending", "Plan (conflicted copy).verylongending"),
        ("Plan.a b", "Plan (conflicted copy).a b"),
        ("Plan (conflicted copy).docx", "Plan (conflicted copy) (conflicted copy).docx"),
        ("", " (conflicted copy).pptx"),
    ] {
        let (stem, ending) = split_or(name, ".pptx");
        assert_eq!(conflicted_copy(&stem, &ending), want, "{name}");
    }
}

/// Only a folder that is closed or gone sends the copy to the person's own files; anything else is
/// tried again for the same folder, and own files that refuse are not asked twice.
#[test]
fn save_rules_copy_goes_to_own_files_only_when_the_folder_is_closed_or_gone() {
    for code in [200, 201, 400, 401, 403, 404, 409, 413, 422, 500, 502, 503, 504] {
        assert_eq!(copy_in_own_files(code, "~f1/Team"), matches!(code, 403 | 404), "{code}");
        assert!(!copy_in_own_files(code, ""), "{code}: her own files were asked already");
    }
}

/// The folders are the server's own answers (its copy_place_is_what_the_server_says_after_every_save).
#[test]
fn save_rules_place_of_a_copy_is_said_when_it_is_in_ones_own_files() {
    let (beside, own) = ("\"Plan (conflicted copy).docx\"", "\"Plan (conflicted copy).docx\" in your own files");
    for (refused, asked, answered, want, why) in [
        (false, "~f1/Team", Some("~f1/Team"), beside, "beside the file"),
        (true, "~f1/Team", Some("bob"), own, "the folder refused it"),
        (true, "~f1/Team", None, own, "the folder refused it, and the answer names none"),
        (false, "", Some("bob"), own, "no folder was known to ask for"),
        (false, "", Some(""), beside, "the file is in the top folder, and so is the copy"),
        (false, "", None, beside, "not known: nothing is claimed"),
    ] {
        assert_eq!(copy_words("Plan (conflicted copy).docx", refused, asked, answered), want, "{why}");
    }
}

/// A later copy goes to the folder the file is in now, whoever moved it.
#[test]
fn save_rules_place_of_the_file_is_what_the_last_save_said() {
    for (answered_id, answered, want_id, want_folder, other, why) in [
        (None, Some("~f1/Team/Later"), "a1", "~f1/Team/Later", false, "a save: ada moved the file meanwhile"),
        (Some("a1"), Some("~f1/Team/Later"), "a1", "~f1/Team/Later", false, "the same, and the answer names the file"),
        (None, Some("~f1/Team"), "a1", "~f1/Team", false, "a save: nothing moved"),
        (None, Some(""), "a1", "", false, "its folder is hidden from her now: a copy goes to her own files"),
        (None, None, "a1", "~f1/Team", false, "an answer that names no folder changes nothing"),
        (Some("b2"), Some("bob"), "b2", "bob", true, "a copy, now open"),
        (Some("b2"), None, "b2", "~f1/Team", true, "a copy, and no folder named"),
    ] {
        let (mut id, mut folder) = (Some("a1".to_string()), "~f1/Team".to_string());
        assert_eq!(take_place(answered_id, answered, &mut id, &mut folder), other, "{why}");
        assert_eq!((id.as_deref(), folder.as_str()), (Some(want_id), want_folder), "{why}");
    }
    let (mut id, mut folder) = (None, "ada".to_string());
    assert!(take_place(Some("a1"), Some("ada/Work"), &mut id, &mut folder), "a new file's first save");
    assert_eq!((id.as_deref(), folder.as_str()), (Some("a1"), "ada/Work"));
}

/// Every status for everyone who saves: only "changed elsewhere" depends on who it is, and only a first
/// save may be tried in another folder. (The words, whole, are in the two apps' own tables.)
#[test]
fn save_rules_next_for_every_status_and_everyone() {
    let mut seen = 0;
    for n in 0..8 {
        let who = Who { first_save: n & 1 != 0, commenter: n & 2 != 0, restoring: n & 4 != 0 };
        for why in [CHANGED, "being moved."] {
            for code in [200, 201, 400, 401, 403, 404, 409, 413, 422, 428, 429, 500, 502, 503, 504] {
                let got = next(Ok(code), why, who);
                let right = match code {
                    200 | 201 => got == Next::Saved,
                    401 => got == Next::SignedOut,
                    403 if !who.first_save => got == Next::NotAllowed,
                    409 if why == CHANGED && !who.first_save => {
                        got == if who.commenter {
                            Next::OpenAgain
                        } else if who.restoring {
                            Next::AwaitRestore
                        } else {
                            Next::KeepCopy
                        }
                    }
                    502..=504 => got == Next::Offline(why.into()),
                    _ => matches!(got, Next::TryAgain(_)),
                };
                assert!(right, "{code} {why:?} {who:?}: {got:?}");
                seen += 1;
            }
            assert_eq!(next(Err("cut".into()), why, who), Next::Offline("cut".into()), "{who:?}");
        }
    }
    assert_eq!(seen, 8 * 2 * 15);
}

/// The answers that name the folder a copy of this save goes to, now or once the Restore is known.
#[test]
fn save_rules_place_is_taken_from_every_conflict_that_can_become_a_copy() {
    for (step, want) in [
        (Next::KeepCopy, true),
        (Next::AwaitRestore, true),
        // `took` reads a stored save's place, with its id; the others name none.
        (Next::Saved, false),
        (Next::OpenAgain, false),
        (Next::SignedOut, false),
        (Next::NotAllowed, false),
        (Next::TryAgain("x".into()), false),
        (Next::Offline("x".into()), false),
    ] {
        assert_eq!(step.says_place(), want, "{step:?}");
    }
}

/// A save fails, the file is moved, and an older version restored: the copy goes where the file is now.
#[test]
fn save_rules_place_after_a_restore_is_where_the_file_is_now() {
    for (now, answered, want_folder, ours, why) in [
        (Some("a1"), Some("ada/Later"), "ada/Later", true, "moved meanwhile"),
        (Some("a1"), Some(""), "", true, "its folder is hidden from her now: a copy goes to her own files"),
        (Some("a1"), None, "ada/Work", true, "an answer that names no folder changes nothing"),
        (Some("b2"), Some("ada/Later"), "ada/Work", false, "the page is on a copy, which is somewhere else"),
        (None, Some("ada/Later"), "ada/Work", false, "the page has no file"),
    ] {
        let mut folder = "ada/Work".to_string();
        assert_eq!(restored_place("a1", answered, now, &mut folder), ours, "{why}");
        assert_eq!(folder, want_folder, "{why}");
    }
}
