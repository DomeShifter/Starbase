//! How a NEW file made from the "New" popup is named (card 340 slice 1): one copy of the rules
//! for the server's `POST api/new`, this computer's own files and the popup itself.
//! Existing files are never checked here: a long name that is already on disk still opens,
//! lists and renames away. Only a name somebody is about to type is.

/// The longest name (before the ending), in characters.
pub const MAX_NAME: usize = 200;
/// A file name on disk holds at most 255 bytes: leave room for the ending and a " (2)" number,
/// so 200 accented letters (2 bytes each) are refused with the same words, not a failed write.
pub const MAX_BYTES: usize = 240;

/// The ending (with its dot) a kind of `api/new` gets; `None` for a kind that does not exist.
pub fn ending(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "doc" => ".docx",
        "sheet" => ".xlsx",
        "slides" => ".pptx",
        "board" => ".kanban",
        "notes" => ".notes",
        _ => return None,
    })
}

/// The ending of a document saved as a template (card 629): Word's own.
pub const TEMPLATE_ENDING: &str = ".dotx";

/// What a name with nothing usable in it ("." or "..") becomes.
pub fn default_stem(kind: &str) -> &'static str {
    match kind {
        "doc" => "Untitled document",
        "sheet" => "Untitled spreadsheet",
        "slides" => "Untitled presentation",
        "board" => "Untitled board",
        _ => "Untitled notebook",
    }
}

/// The name the file is made under (before its ending): the store trims leading dots and spaces
/// off a file name, so "." or ".." (which would leave a file called just "docx") get the kind's
/// default name instead.
pub fn stem_for(kind: &str, name: &str) -> String {
    let s = name.trim().trim_start_matches(['.', ' ']);
    if s.is_empty() { default_stem(kind).to_string() } else { name.trim().to_string() }
}

/// The popup's words for a name it would not send; `None` = the name is fine.
pub fn problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        Some("Type a name")
    } else if name.contains(['/', '\\']) || name.chars().any(char::is_control) {
        Some("A name can't contain / or \\")
    } else if name.chars().count() > MAX_NAME || name.len() > MAX_BYTES {
        Some("That name is too long (200 characters at most)")
    } else {
        None
    }
}
