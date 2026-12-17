//! `same_text`: the check that a formatted copy belongs to the pasted text (card 366).
use super::same_text;

#[test]
fn line_ends_and_outer_blanks_are_ignored() {
    assert!(same_text("a\tb\r\nc\r\n", "a\tb\nc"));
    assert!(same_text("  x\n", "x"));
}

#[test]
fn different_text_does_not_match() {
    assert!(!same_text("a", "b"));
    assert!(!same_text("a\nb", "a b"));
}

#[test]
fn empty_matches_only_empty() {
    assert!(same_text("", " \r\n"));
    assert!(!same_text("", "x"));
}

#[test]
fn size_cap_is_exact() {
    assert!(!super::html_fits(0));
    assert!(super::html_fits(super::MAX_PASTE_HTML));
    assert!(!super::html_fits(super::MAX_PASTE_HTML + 1));
}
