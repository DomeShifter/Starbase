use super::{Mode, Next, Told, Who, first_save_path, not_taken, refused, renamed_meanwhile, restoring, told};
use starbase_design::save_rules::CHANGED;

const MOVING: &str = "\u{201c}Work\u{201d} is being moved. Try again when it has finished.";

/// Whether the text is still held by the page after this answer (or safely on the server).
fn kept(n: &Next) -> bool {
    matches!(n, Next::Saved | Next::KeepCopy | Next::KeepHere | Next::TryAgain(_) | Next::SignedOut | Next::Offline(_))
}

/// Card 340 S2d: a `.doc`/`.rtf`'s first save makes a new file, so no answer is an edit conflict
/// and none drops the text: whoever saves, whatever the server says.
#[test]
fn a_first_save_is_never_a_conflict_and_never_drops_the_text() {
    let mut seen = 0;
    for commenter in [false, true] {
        for code in [400, 401, 403, 404, 409, 413, 422, 428, 500, 502, 503, 504] {
            for why in [MOVING, CHANGED, "no free name"] {
                let n = next(Ok(code), why, true, commenter);
                assert!(kept(&n), "{code} {why:?} commenter {commenter}: {n:?}");
                assert_ne!(n, Next::KeepCopy, "{code} {why:?} commenter {commenter}");
                seen += 1;
            }
        }
        assert_eq!(next(Ok(201), "", true, commenter), Next::Saved);
        assert_eq!(next(Err("no answer".into()), "", true, commenter), Next::Offline("no answer".into()));
    }
    assert_eq!(seen, 72);
}

/// The server's own reason is what the person reads, once, without a doubled full stop.
#[test]
fn a_moving_folder_is_an_ordinary_failed_save_with_the_server_s_reason() {
    let want = Next::TryAgain("Not saved: \u{201c}Work\u{201d} is being moved. Try again when it has finished".into());
    for (importing, commenter) in [(true, false), (true, true), (false, false), (false, true)] {
        assert_eq!(next(Ok(409), MOVING, importing, commenter), want, "importing {importing}, commenter {commenter}");
    }
}

/// A file of its own: only the server's "changed elsewhere" is a conflict; the other rules stay.
#[test]
fn a_later_save_keeps_todays_rules() {
    let own = |code, why, commenter| next(Ok(code), why, false, commenter);
    assert_eq!(own(200, "", false), Next::Saved);
    assert_eq!(own(409, CHANGED, false), Next::KeepCopy);
    assert_eq!(own(409, CHANGED, true), Next::KeepHere);
    assert_eq!(own(401, "", false), Next::SignedOut);
    assert_eq!(own(403, "no", false), Next::NotAllowed);
    assert_eq!(own(502, "gone", false), Next::Offline("gone".into()));
    assert_eq!(own(413, "too big", false), Next::TryAgain("Not saved (too big)".into()));
    assert_eq!(own(500, "server error", true), Next::TryAgain("Not saved (server error)".into()));
}

/// A refused pick says how to go on (the page then sends the save again to the new pick).
#[test]
fn a_refused_folder_offers_another() {
    for code in [403, 404] {
        let Next::TryAgain(why) = next(Ok(code), "no such folder", true, false) else { panic!("{code} is not kept") };
        assert_eq!(why, "Not saved (no such folder). Another folder can be picked with the folder icon");
    }
}

#[test]
fn the_first_save_names_the_picked_folder() {
    let enc = |s: &str| s.replace(' ', "%20");
    assert_eq!(first_save_path("f1", "My plan.docx", None, enc), "api/files/f1/docx?name=My%20plan.docx");
    assert_eq!(first_save_path("f1", "Plan.docx", Some("ada/My work"), enc), "api/files/f1/docx?name=Plan.docx&folder=ada/My%20work");
}

#[test]
fn a_name_typed_during_the_first_save_is_kept() {
    assert_eq!(renamed_meanwhile("Letter.docx", "Letter.docx"), None);
    assert_eq!(renamed_meanwhile("Letter.docx", "Plan v1.2.docx"), Some("Plan v1.2".into()));
}

/// Card 424: somebody else signed in on this browser. This proves the choice of the refusal's status:
/// one that Docs already reads as an ordinary failed save, so `server.rs` needed no change for it. An ordinary failed save: the text is
/// kept and tried again, never a conflict, "no access" or signed out, whoever saves.
#[test]
fn another_persons_sign_in_keeps_the_text_and_tries_again() {
    let said = "You're signed in as Ben now. This page belongs to Ann: sign in as Ann to save it.";
    for importing in [false, true] {
        for commenter in [false, true] {
            let n = next(Ok(starbase_design::page_person::STATUS), said, importing, commenter);
            assert_eq!(n, Next::TryAgain(format!("Not saved ({said})")), "importing {importing} commenter {commenter}");
        }
    }
}

/// What Docs does with an answer to a save by `who`: (a first save, a commenter, a Restore on its way).
fn does(answer: Result<u16, String>, why: &str, (first_save, commenter, restoring): (bool, bool, bool)) -> Next {
    super::next(answer, why, Who { first_save, commenter, restoring })
}

fn next(answer: Result<u16, String>, why: &str, first: bool, commenter: bool) -> Next {
    does(answer, why, (first, commenter, false))
}

/// Card 349 slice 3: every answer the server can give, for everyone who can save, in Docs' own words.
#[test]
fn next_step_after_every_answer_for_everyone_who_saves() {
    let again = |t: &str| Next::TryAgain(t.to_string());
    let pick = |t: &str| again(&format!("Not saved ({t}). Another folder can be picked with the folder icon"));
    let person = "You're signed in as Ben now. This page belongs to Ann: sign in as Ann to save it.";
    let mut seen = 0;
    for who in [false, true].into_iter().flat_map(|f| [false, true].into_iter().flat_map(move |c| [false, true].map(|r| (f, c, r)))) {
        let (first, commenter, _) = who;
        let changed = match who {
            (true, ..) => again("Not saved: changed elsewhere"),
            (_, true, _) => Next::KeepHere,
            // Its own Restore may be what changed the file: no copy until that is known.
            (_, _, true) => Next::AwaitRestore,
            _ => Next::KeepCopy,
        };
        for (answer, why, want) in [
            (Ok(200), "", Next::Saved),
            (Ok(201), "", Next::Saved),
            (Ok(401), "sign in", Next::SignedOut),
            (Ok(403), "view only", if first { pick("view only") } else { Next::NotAllowed }),
            (Ok(404), "not found", if first { pick("not found") } else { again("Not saved (not found)") }),
            (Ok(409), CHANGED, changed),
            (Ok(409), MOVING, again("Not saved: \u{201c}Work\u{201d} is being moved. Try again when it has finished")),
            // Without the server's own words nobody can tell a conflict: tried again, never a copy.
            (Ok(409), "error 409", again("Not saved: error 409")),
            (Ok(428), "If-Match required", again("Not saved (If-Match required)")),
            (Ok(0), "error 0", Next::Offline("error 0".into())),
            (Ok(413), "too big", again("Not saved (too big)")),
            // Card 424: decided by the status alone, before anything is read as a conflict.
            (Ok(422), person, again(&format!("Not saved ({person})"))),
            (Ok(422), CHANGED, again("Not saved (changed elsewhere)")),
            (Ok(422), "not a document", again("Not saved (not a document)")),
            (Ok(429), "too many requests", again("Not saved (too many requests)")),
            (Ok(500), "disk full", again("Not saved (disk full)")),
            (Ok(502), "bad gateway", Next::Offline("bad gateway".into())),
            (Ok(503), "unavailable", Next::Offline("unavailable".into())),
            (Ok(504), "timed out", Next::Offline("timed out".into())),
            (Err("cut".to_string()), "", Next::Offline("cut".into())),
        ] {
            assert_eq!(does(answer.clone(), why, who), want, "{answer:?} {why:?}, first {first}, commenter {commenter}: {who:?}");
            seen += 1;
        }
    }
    assert_eq!(seen, 20 * 8);
}

/// A Restore counts from the click until the page is on its way back to the file.
#[test]
fn a_restore_is_waited_for_until_the_page_goes_back() {
    for (asked, done, want) in [(false, false, false), (true, false, true), (false, true, true), (true, true, true)] {
        assert_eq!(restoring(asked, done), want, "asked {asked}, done {done}");
    }
}

/// Card 495: a page says how it was opened, not what its person may do now. The most important case: a writer
/// made commenter while typing. Sent as `comment`, the server would leave out what they typed.
#[test]
fn a_page_opened_for_changing_never_becomes_a_commenters() {
    // Frames: (may only comment now, changed or had the right to change).
    let after = |frames: &[(bool, bool)]| frames.iter().fold(Mode::default(), |m, (commenter, edited)| m.seen(*commenter, *edited));
    for (frames, want, what) in [
        (&[][..], "edit", "nothing known yet"),
        (&[(false, false)], "edit", "still nothing"),
        (&[(true, false)], "comment", "a reader"),
        (&[(false, false), (true, false), (true, true), (true, false)], "comment", "a reader who comments"),
        (&[(true, false), (false, true), (false, false)], "comment", "a reader given more, on the same page"),
        (&[(false, true), (true, false), (true, true), (true, false)], "edit", "a writer made commenter"),
        (&[(false, false), (true, true), (true, false)], "edit", "typed before the role was known"),
    ] {
        assert_eq!(after(frames).word(), want, "{what}");
    }
    // Opened again: the server's file is on the page, so nothing typed is left on it.
    assert_eq!(Mode::default().seen(true, false), Mode::Comment);
}

/// Card 495: refused: the person hears why and what to do, once.
#[test]
fn a_refused_save_says_why_and_what_to_do() {
    let now = "You can only comment on this document now, so changes to it can't be saved.";
    let old = "This page is from before an update, or you can only comment now. Copy what you typed, then load the page again.";
    for (said, want) in [
        (now, format!("Not saved. {now} Copy what you typed, then load the page again.")),
        (old, format!("Not saved. {old}")),
        ("You can only view that.", "Not saved. You can only view that. Copy what you typed, then load the page again.".into()),
        ("error 403", "Not saved. error 403. Copy what you typed, then load the page again.".into()),
    ] {
        assert_eq!(refused(said), want);
    }
}

/// Card 495: the server's answers to a commenter's save, as its own tests give them (commenting_tests.rs).
#[test]
fn what_a_commenters_answer_says_is_told() {
    use serde_json::json;
    let answer = |more: serde_json::Value| {
        let mut v = json!({"version": "\"2\"", "name": "Plan.docx", "folder": "ada/Work"});
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        v
    };
    let left = |text: bool, deleted: &[u32], changed: &[u32], resolved: &[u32]| {
        answer(json!({"left_out": {"text": text, "deleted": deleted, "changed": changed, "resolved": resolved}}))
    };
    let text = "Not saved: what you changed in the text. You can only comment on this document. Copy what you typed, then load the page again.";
    let unread = "Not saved: perhaps not all of it, the server's answer can't be read. Copy what you typed, then load the page again.";
    let comment = |may: &str| format!("Not saved: a change to a comment. You can only {may}. Load the page again to go on.");
    let one = "Your comment is saved, but its place in the text couldn't be found. It stays in the Comments panel.";
    let two = "2 of your comments are saved, but their places in the text couldn't be found. They stay in the Comments panel.";
    for (v, not_saved, note) in [
        // An ordinary save says nothing new.
        (answer(json!({})), None, None),
        (answer(json!({"ids": {"5": 0}})), None, None),
        (left(false, &[], &[], &[]), None, None),
        (left(true, &[], &[], &[]), Some(text.to_string()), None),
        (left(false, &[1], &[], &[]), Some(comment("delete your own comments that nobody else answered")), None),
        (left(false, &[], &[0], &[]), Some(comment("change your own comments")), None),
        (left(false, &[], &[], &[2]), Some(comment("resolve your own comments")), None),
        (left(true, &[], &[0], &[2]), Some(format!("{text}\n{}", comment("change your own comments, and resolve your own comments"))), None),
        (answer(json!({"no_place": []})), None, None),
        (answer(json!({"no_place": [5]})), None, Some(one)),
        (answer(json!({"no_place": [5, 6]})), None, Some(two)),
        (
            answer(json!({"left_out": {"text": true, "deleted": [], "changed": [], "resolved": []}, "no_place": [5]})),
            Some(text.to_string()),
            Some(one),
        ),
        // Not readable: never "Saved".
        (serde_json::Value::Null, Some(unread.to_string()), None),
        (answer(json!({"left_out": true})), Some(unread.to_string()), None),
        (answer(json!({"left_out": {"text": "yes"}})), Some(text.to_string()), None),
        (answer(json!({"no_place": 5})), None, Some(one)),
    ] {
        assert_eq!(told(&v), Told { not_saved, note: note.map(str::to_string) }, "{v}");
    }
}

/// Card 683: what a commenter wrote while somebody else saved stays on the page and unsaved, with what was
/// written since; every try goes over the version it was written on, so it never replaces the newer file.
#[test]
fn a_commenter_s_words_stay_when_the_file_is_newer() {
    use crate::saves::{Save, Saves};
    let save = |text: &str| Save { bytes: text.into(), base: "v1".into(), made: Default::default() };
    for sent in [false, true] {
        for kept in [false, true] {
            let mut s = Saves::default();
            let first = s.queue(save("one")).expect("sent at once");
            assert_eq!(s.queue(save("one, two")), None, "it waits");
            let next = s.answered(first, not_taken(sent, kept).1, 1.0);
            assert_eq!(next, Some(save("one, two")), "over its own version, never the newer one");
            assert_eq!(s.answered(save("one, two"), not_taken(sent, kept).1, 2.0), None);
            assert_eq!(s.kept(), Some(&save("one, two")), "both comments are still there");
            assert!(s.unsaved() && s.refused(), "unsaved, so leaving the page asks");
            assert_eq!(s.due(f64::INFINITY, false), None, "asking again can't help");
            assert_eq!(s.queue(save("one, two, three")), Some(save("one, two, three")), "a third comment is tried");
        }
    }
}

/// Each sentence is true for its case: it says "kept" only when it is, and what to do.
#[test]
fn a_commenter_is_told_what_to_do_with_the_words() {
    let copy = "Copy what you wrote, load the page again and add it there.";
    let here = "Your posted comments are also kept in this browser.";
    let only = "Not all of it could be kept in this browser, so copy it before you close this tab.";
    let now = "Not saved: this document was changed while you were commenting.";
    let sent = "Not sent: this document has changed since these comments were written.";
    for (was_sent, kept, want) in [
        (false, true, format!("{now} {copy} {here}")),
        (false, false, format!("{now} {copy} {only}")),
        (true, true, format!("{sent} {copy} {here}")),
        (true, false, format!("{sent} {copy} {only}")),
    ] {
        assert_eq!(not_taken(was_sent, kept).0, want);
    }
}

/// A copy as the version before kept it: Send tries it over its own version and it stays a commenter's.
#[test]
fn a_copy_kept_by_the_version_before_is_not_lost_by_send() {
    use crate::saves::{Save, Saves};
    use starbase_design::save::Unsent;
    let text = "v1 comments\n1764500000\n\"v7\"\nPlan.docx\nQSBjb21tZW50";
    let u = Unsent::parse(text).expect("still read");
    assert_eq!((u.bytes.as_slice(), u.version.as_str(), u.comments_only), (&b"A comment"[..], "\"v7\"", true));
    let mut s = Saves::default();
    let save = s.queue(Save { bytes: u.bytes.clone(), base: u.version.clone(), made: Default::default() }).expect("sent");
    assert_eq!(s.answered(save, not_taken(true, true).1, 1.0), None);
    let left = s.kept().expect("still here");
    assert_eq!(Unsent { bytes: left.bytes.clone(), version: left.base.clone(), ..u }.to_text(), text);
}
