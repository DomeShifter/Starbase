//! Card 424: the server refused a save because somebody else signed in on this browser (422).

use super::kanban_save::Failure;

/// The board keeps the typing, says whose page it is, and does not try again as the other person.
#[test]
fn another_persons_sign_in_says_so_and_waits() {
    let said = "You're signed in as Ben now. This page belongs to Ann: sign in as Ann to save it.";
    let (kind, words) = Failure::of(Ok(422), said);
    assert_eq!(words, said);
    assert!(!kind.recovers(), "a later read as Ben must not start the save again");
    // Positive control: a server error does go away by itself.
    assert!(Failure::of(Ok(500), "").0.recovers());
}

/// Both ways a sign-in stops a save are sent again when the page's person is back; nothing else is.
#[test]
fn only_a_missing_sign_in_waits_for_one() {
    for (status, waits) in [(401, true), (422, true), (403, false), (500, false)] {
        assert_eq!(Failure::of(Ok(status), "words").0.waits_for_sign_in(), waits, "{status}");
    }
    assert!(!Failure::of(Err("no answer".into()), "").0.waits_for_sign_in());
}
