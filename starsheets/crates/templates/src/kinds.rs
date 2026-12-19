//! Which app opens a file, from its name (card 340 slice 2): the one table for the server, Drive
//! and the desktop. James 19 Dec: `.docm` is a Docs file and `.potx` a Slides file (both save
//! back in place). `.doc` and `.rtf` are not in the table: Docs opens them but can't save them
//! back, so they stay plain files (previewed or downloaded) until James decides.

/// What a file is to the apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// A spreadsheet: Starbase Sheets.
    Sheet,
    /// A document: Starbase Docs.
    Doc,
    /// A presentation: Starbase Slides.
    Slides,
    /// A Kanban board (the server draws its picture; it opens in Drive's board view).
    Board,
}

use FileKind::{Board, Doc, Sheet, Slides};

/// Every ending (lower case, with its dot) the apps open, and what it is. Any other file is
/// stored, listed, shared, moved, binned and versioned the same way but never opened in an app.
pub const TABLE: [(&str, FileKind); 14] = [
    (".xlsx", Sheet),
    (".xlsm", Sheet),
    (".xls", Sheet),
    (".csv", Sheet),
    (".ods", Sheet),
    (".docx", Doc),
    (".docm", Doc),
    (".dotx", Doc),
    (".dotm", Doc),
    (".odt", Doc),
    (".pptx", Slides),
    (".potx", Slides),
    (".ppsx", Slides),
    (".kanban", Board),
];

/// What `name` (a name, a path or just an ending such as ".PPTX") is; `None` for a plain file.
pub fn kind_of(name: &str) -> Option<FileKind> {
    let lower = name.to_lowercase();
    TABLE.iter().find(|(end, _)| lower.ends_with(end)).map(|&(_, kind)| kind)
}

/// A file Sheets, Docs or Slides edits (a board is not: it has its own save path).
pub fn is_editable(name: &str) -> bool {
    matches!(kind_of(name), Some(Sheet | Doc | Slides))
}

/// A document or a presentation rather than a spreadsheet: never opened in a live sheet room.
pub fn is_doc(name: &str) -> bool {
    matches!(kind_of(name), Some(Doc | Slides))
}

/// A presentation (Starbase Slides).
pub fn is_slides(name: &str) -> bool {
    kind_of(name) == Some(Slides)
}

/// A Kanban board.
pub fn is_board(name: &str) -> bool {
    kind_of(name) == Some(Board)
}

/// The desktop program that opens a file: Starbase Slides, Docs, else Sheets.
pub fn program_for(name: &str) -> &'static str {
    match kind_of(name) {
        Some(Slides) => "starslides",
        Some(Doc) => "stardocs",
        _ => "starsheets",
    }
}
