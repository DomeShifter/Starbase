//! Card 424: the server refused a save because somebody else signed in on this browser (422).

use super::kanban_save::Failure;

/// The board keeps the typing, says whose page it is, and never tries again by itself: only the
/// person's own Retry sends it.
#[test]
fn another_persons_sign_in_says_so_and_waits_for_retry() {
    let said = "You're signed in as Ben now. This page belongs to Ann: sign in as Ann to save it.";
    let (kind, words) = Failure::of(Ok(422), said);
    assert_eq!(words, said);
    assert!(!kind.recovers(), "a later read as Ben must not start the save again");
    // Positive control: a server error does go away by itself.
    assert!(Failure::of(Ok(500), "").0.recovers());
}
