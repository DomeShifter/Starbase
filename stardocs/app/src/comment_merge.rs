//! Takes the comments of a newer file into the open document (card 495). Not built yet.

use wordcraft_engine::Session;
use wordcraft_engine::doc::para::OBJ;
use wordcraft_engine::doc::{InlineObject, Paragraph};

/// What was taken in.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// Comments now in the document whose place in the text couldn't be told.
    pub no_place: Vec<u32>,
}

pub fn take_in(_: &mut Session, _: &[u8], _: &[u8]) -> Result<Taken, String> {
    Err("not built yet".into())
}

fn mark(o: &InlineObject) -> Option<(u32, bool)> {
    match o {
        InlineObject::CommentStart { id } => Some((*id, true)),
        InlineObject::CommentEnd { id } => Some((*id, false)),
        _ => None,
    }
}

/// A mark that comes and goes without the text changing.
fn is_no_letter(o: &InlineObject) -> bool {
    use InlineObject::{BookmarkEnd, BookmarkStart, PermEnd, PermStart};
    mark(o).is_some() || matches!(o, BookmarkStart { .. } | BookmarkEnd { .. } | PermStart { .. } | PermEnd { .. })
}

/// What counts as a letter in a paragraph, with its place: pictures and other objects too.
fn letters(p: &Paragraph) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut objects = p.objects.iter();
    p.text.char_indices().filter(move |(_, c)| *c != OBJ || !objects.next().is_some_and(is_no_letter))
}

#[cfg(test)]
#[path = "comment_merge_tests.rs"]
mod tests;
