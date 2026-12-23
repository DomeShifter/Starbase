use crate::signin_again::{Asked, Next, TYPING_PAUSE_MS, box_may_open, next, says_other_person};

const ANN: Option<(&str, &str)> = Some(("ann", "Ann Lee"));
const BEN: Option<(&str, &str)> = Some(("ben", "Ben Hur"));
const BOX: Asked = Asked::Box { kept: false };

#[test]
fn signin_again_goes_on_only_as_the_same_person_and_never_reloads_over_unsaved_text() {
    assert_eq!(next(ANN, ANN, true, BOX), Next::GoOn);
    let Next::Say(words) = next(ANN, BEN, true, BOX) else { panic!("somebody else goes on") };
    assert_eq!(
        words,
        "You're signed in as Ben Hur now. This page belongs to Ann Lee: sign in as Ann Lee to save it, or reload the page to go on as Ben Hur without it."
    );
    // Two people may share a name: the username decides.
    assert!(matches!(next(ANN, Some(("ann2", "Ann Lee")), true, BOX), Next::Say(_)));
    // Nobody yet, or no answer from the server: the page waits.
    for (page, unsaved) in [(ANN, true), (ANN, false), (None, false)] {
        for asked in [BOX, Asked::Save, Asked::Refusal] {
            assert_eq!(next(page, None, unsaved, asked), Next::Wait);
        }
    }
    // Signed in in the box with nothing to lose, or on a page nobody was signed in on: started again, as before.
    for (page, now) in [(ANN, ANN), (ANN, BEN), (None, BEN)] {
        assert_eq!(next(page, now, false, BOX), Next::Reload);
    }
}

/// The box said the page is kept, and a sheet sent its change before the box looked: the page still
/// just goes on for its own person. For somebody else nothing is left to keep.
#[test]
fn signin_again_a_page_said_to_be_kept_is_not_loaded_again() {
    assert_eq!(next(ANN, ANN, false, Asked::Box { kept: true }), Next::GoOn);
    assert_eq!(next(ANN, BEN, false, Asked::Box { kept: true }), Next::Reload);
}

/// A refusal while the page's own person is signed in: the page stays as it is, with the server's message.
/// Only somebody else's sign-in starts it again, and never over unsaved work.
#[test]
fn signin_again_a_refusal_never_reloads_the_right_persons_page() {
    for unsaved in [false, true] {
        assert_eq!(next(ANN, ANN, unsaved, Asked::Refusal), Next::Wait, "unsaved {unsaved}");
    }
    assert_eq!(next(ANN, BEN, false, Asked::Refusal), Next::Reload);
    assert!(matches!(next(ANN, BEN, true, Asked::Refusal), Next::Say(_)));
    // A save that waited goes on once she is back.
    assert_eq!(next(ANN, ANN, true, Asked::Save), Next::GoOn);
}

/// The server answers 422 for other reasons too: those say nothing about who is signed in.
#[test]
fn signin_again_only_the_servers_word_means_another_person() {
    let refused = br#"{"error": "You're signed in as Ben now.", "other_person": true}"#;
    assert!(says_other_person(422, refused));
    for body in [&br#"{"error": "This sound file can't be read."}"#[..], br#"{"error": "x", "other_person": false}"#, b"", b"<html>"] {
        assert!(!says_other_person(422, body), "{}", String::from_utf8_lossy(body));
    }
    assert!(!says_other_person(200, refused), "a file that holds these words");
}

#[test]
fn signin_again_the_box_waits_for_a_pause_in_typing() {
    assert!(box_may_open(TYPING_PAUSE_MS, 0.0), "nothing typed lately");
    assert!(!box_may_open(10_100.0, 10_000.0), "in the middle of a word");
    assert!(box_may_open(10_000.0 + TYPING_PAUSE_MS, 10_000.0));
}
