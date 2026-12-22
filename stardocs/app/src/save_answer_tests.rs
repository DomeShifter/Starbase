use super::{CHANGED, Next, first_save_path, next, renamed_meanwhile};

const MOVING: &str = "\u{201c}Work\u{201d} is being moved. Try again when it has finished.";

/// Whether the text is still held by the page after this answer (or safely on the server).
fn kept(n: &Next) -> bool {
    matches!(n, Next::Saved | Next::KeepCopy | Next::TryAgain(_) | Next::SignedOut | Next::Offline(_))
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
    assert_eq!(own(409, CHANGED, true), Next::OpenAgain);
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
