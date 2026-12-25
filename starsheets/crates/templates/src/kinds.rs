//! Which app opens a file, from its name (card 340 slice 2): the one table for the server, Drive
//! and the desktop. James 19 Dec: `.docm` is a Docs file and `.potx` a Slides file (both save
//! back in place). `.doc` and `.rtf` (slice 2c, James 19 Dec) open in Docs but are never
//! edited in place: Save writes `Name.docx` beside the original ([`Legacy`]).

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
    /// A Word 97-2003 or Rich Text file: Docs reads it, but Save writes a `.docx` beside it and
    /// never overwrites it, so it is not [`is_editable`] and not [`is_doc`].
    Legacy,
}

use FileKind::{Board, Doc, Legacy, Sheet, Slides};

/// Every ending (lower case, with its dot) the apps open, and what it is. Any other file is
/// stored, listed, shared, moved, binned and versioned the same way but never opened in an app.
pub const TABLE: [(&str, FileKind); 16] = [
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
    (".doc", Legacy),
    (".rtf", Legacy),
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
        Some(Doc | Legacy) => "stardocs",
        _ => "starsheets",
    }
}

/// A Word 97-2003 or Rich Text file (`.doc`, `.rtf`).
pub fn is_legacy(name: &str) -> bool {
    kind_of(name) == Some(Legacy)
}

/// Whether Starbase Docs opens the file: a document, or a legacy one it only reads.
pub fn opens_in_docs(name: &str) -> bool {
    matches!(kind_of(name), Some(Doc | Legacy))
}

/// Where Save puts an opened legacy file: its name with `.docx` for the ending (`Letter.doc` ->
/// `Letter.docx`). `None` for any other file: those save in place.
pub fn docx_copy_name(name: &str) -> Option<String> {
    if !is_legacy(name) {
        return None;
    }
    Some(first_save_name(name))
}

/// The name a legacy file's first Save gets from `typed` (the original's name, or one typed in
/// the title row before that save; card 340 S2d): every `.doc`, `.rtf` or `.docx` ending comes
/// off and one `.docx` goes on, so the copy never gets a double ending (`Letter.rtf` ->
/// `Letter.docx`, `Plan` -> `Plan.docx`, `Letter.rtf.docx` -> `Letter.docx`). The server makes
/// the copy with this name; the page shows it.
pub fn first_save_name(typed: &str) -> String {
    let mut stem = typed.trim();
    while let Some((s, ext)) = stem.rsplit_once('.') {
        let ext = ext.to_ascii_lowercase();
        if matches!(ext.as_str(), "doc" | "rtf" | "docx") {
            stem = s.trim_end();
        } else {
            break;
        }
    }
    let stem = if stem.is_empty() { "Document" } else { stem };
    format!("{stem}.docx")
}

/// Whether `bytes` are an OpenDocument package (.odt, .ods, …), which by the standard starts with an
/// uncompressed `mimetype` entry. Whatever the file is called.
pub fn is_open_document(bytes: &[u8]) -> bool {
    let extra = match bytes.get(28..30) {
        Some(&[a, b]) => usize::from(u16::from_le_bytes([a, b])),
        _ => return false,
    };
    bytes.starts_with(b"PK\x03\x04")
        && bytes.get(26..28) == Some(&[8, 0])
        && bytes.get(30..38) == Some(b"mimetype")
        && bytes.get(38 + extra..).is_some_and(|b| b.starts_with(b"application/vnd.oasis.opendocument"))
}

/// Whether `bytes` can't be what a file called `path` is: OpenDocument in a Word file, which then
/// no longer opens (card 540).
pub fn not_what_it_says(path: &str, bytes: &[u8]) -> bool {
    let ext = path.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
    matches!(ext.as_str(), "docx" | "docm" | "dotx" | "dotm") && is_open_document(bytes)
}

/// The line after a legacy file's first Save when the copy is NOT beside the original: put where
/// the person chose with the folder icon, or in their own folder because they can't add files to
/// the original's folder (card 340 S2d).
pub fn saved_elsewhere_note(saved: &str, original: &str, place: &str) -> String {
    format!("Saved as \"{saved}\" in {place}; \"{original}\" is unchanged.")
}

/// The one line shown after a legacy file's first Save: where the copy went, and that the
/// original is untouched. `saved` is the name the server gave the copy (it may differ from
/// [`docx_copy_name`] when that name was taken).
pub fn saved_beside_note(saved: &str, original: &str) -> String {
    format!("Saved as \"{saved}\" beside \"{original}\", which is unchanged.")
}
