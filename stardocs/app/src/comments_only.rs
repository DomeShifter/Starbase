//! Do two versions of a .docx differ only in their comments (card 495)? If so the page may take
//! the comments in and save over the newer file; a wrong "yes" overwrites somebody's work, so
//! everything here answers "different" when in doubt.
//!
//! The files' PARTS are compared, not the opened documents: WordCraft's reader skips what it can't
//! read and drops names it doesn't know. Every part must be the same byte for byte, except the ones
//! named in [`same`].

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL_CORE: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
/// The parts that hold comments: relationship kind, end of the content type.
const COMMENT_PARTS: [(&str, &str); 5] = [
    ("http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments", "comments+xml"),
    ("http://schemas.microsoft.com/office/2011/relationships/commentsExtended", "commentsExtended+xml"),
    ("http://schemas.microsoft.com/office/2016/09/relationships/commentsIds", "commentsIds+xml"),
    ("http://schemas.microsoft.com/office/2018/08/relationships/commentsExtensible", "commentsExtensible+xml"),
    ("http://schemas.microsoft.com/office/2011/relationships/people", "people+xml"),
];
/// A comment as a file has it. The same comment in two files has the same number, date AND author:
/// a number is used again after a delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    pub number: u32,
    pub date: String,
    pub author: String,
    /// The text, paragraph by paragraph (tabs as '\t', line breaks as '\n').
    pub words: Vec<String>,
    pub resolved: bool,
    /// The number of the comment this one replies to.
    pub parent: Option<u32>,
}

/// Whether `newer` is `start` with other comments and nothing else.
pub fn only_comments_differ(_start: &[u8], _newer: &[u8]) -> bool {
    false
}

/// The comments in a .docx, by number. `Err` when any of it can't be read.
pub fn comments_in(_bytes: &[u8]) -> Result<Vec<Comment>, String> {
    Err("not built yet".into())
}

#[cfg(test)]
#[path = "comments_only_tests.rs"]
mod tests;
