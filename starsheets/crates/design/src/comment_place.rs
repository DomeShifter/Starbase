//! Where a comment goes when the text it was put on has changed since (card 495): the one rule for
//! the page and the server. Plain text in, a place out; formatting plays no part. Never on other
//! text: what can't be told for certain is [`Found::Unsure`].
//!
//! A paragraph is found again by its text: the only one with it, else the one between the same
//! neighbours, else by its count when both versions have equally many. A changed paragraph lies
//! between two found ones: its unchanged beginning and end stay, and what is left of the comment's
//! text carries it.

/// A place in a text: the paragraph, and the whole letters (`char`s, never bytes) before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    pub para: usize,
    pub at: usize,
}

/// What a comment is on: from `start` up to `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: Spot,
    pub end: Spot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    At(Span),
    /// Its text was deleted.
    Gone,
    Unsure,
}

/// Where `span` of the paragraphs `old` is in the paragraphs `new`.
pub fn find(_old: &[&str], _new: &[&str], _span: Span) -> Found {
    Found::Unsure
}
