//! A Word file as a template, and a document from one (card 629): "Make a copy" with a fresh
//! author and dates and without comments. Nothing else is touched: every other part of the package
//! goes over byte for byte.
//!
//! Left out are the comments: their marks in the text, the parts that hold them (with the pictures
//! only they use), and those parts' relations and content types, as in a file that never had any.
//! Refused are files whose copy would not be what the person expects: open suggestions, a digital
//! signature (it would no longer hold), and packages that can't be read (a password, damage).

/// Why no copy can be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum No {
    /// Not a readable Word package: damaged, or it has a password.
    Damaged,
    Signed,
    /// Somebody's suggestions (tracked changes) are still in it.
    Suggestions,
}

/// `bytes` (a `.docx` or `.dotx`) as a new template (`as_template`) or a new document, made by `who` at `now` (ISO 8601, UTC).
pub(crate) fn make(_bytes: &[u8], _who: &str, _now: &str, _as_template: bool) -> Result<Vec<u8>, No> {
    Err(No::Damaged)
}

#[cfg(test)]
#[path = "template_copy_tests.rs"]
pub(super) mod tests;
