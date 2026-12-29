//! What the page does with the server's answer to a save: pure, so it is tested natively (the
//! page's own code, `server.rs`, only runs in a browser).

pub use starbase_design::save_rules::{Next, Who, next};

/// [`Who::restoring`]. `asked`: a Restore has no answer yet; `done`: it was done, and the page has not
/// started on its way back to the file.
pub fn restoring(asked: bool, done: bool) -> bool {
    asked || done
}

/// The request that makes a `.doc`/`.rtf`'s first save: `folder` is the one picked with the folder
/// icon (`None`: the server chooses). `enc` writes a value for an address.
pub fn first_save_path(original: &str, name: &str, folder: Option<&str>, enc: impl Fn(&str) -> String) -> String {
    let there = folder.map(|f| format!("&folder={}", enc(f))).unwrap_or_default();
    format!("api/files/{original}/docx?name={}{there}", enc(name))
}

/// The name typed in the title row while the first save (sent as `sent`) was on its way, without
/// its ending: the new file is then renamed to it. `None`: the name is still the one sent.
pub fn renamed_meanwhile(sent: &str, now: &str) -> Option<String> {
    (now != sent).then(|| now.rsplit_once('.').map_or(now, |(stem, _)| stem).to_string())
}

/// How the page was opened, as every save of the document says it (`X-Docs-Mode`, card 495). What a page
/// opened for changing holds is never sent as `comment`, whatever its person may do now: the server would
/// take the comments and leave the rest out, and pictures, blank paragraphs and formatting without a word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Just opened: what its person may do is not known yet.
    #[default]
    Unknown,
    /// They could only comment since it was opened.
    Comment,
    Edit,
}

impl Mode {
    /// Looked at in every frame and before a save. Once known it stays until the document is opened again
    /// (a new [`Mode::Unknown`]). `commenter`: they may only comment now. `edited`: it was changed, or its
    /// person had the right to.
    pub fn seen(self, commenter: bool, edited: bool) -> Mode {
        match self {
            Mode::Unknown if edited => Mode::Edit,
            Mode::Unknown if commenter => Mode::Comment,
            known => known,
        }
    }

    pub fn word(self) -> &'static str {
        if self == Mode::Comment { "comment" } else { "edit" }
    }
}

/// What to do with words the page keeps and can't save.
const COPY_THEM: &str = "Copy what you typed, then load the page again.";

/// What the person reads when a save was not allowed. `said`: the server's words.
pub fn refused(said: &str) -> String {
    let said = said.trim_end_matches('.');
    if said.contains("load the page again") { format!("Not saved. {said}.") } else { format!("Not saved. {said}. {COPY_THEM}") }
}

/// A commenter's save was refused because the file is newer ([`Next::KeepHere`]): what they read, and what
/// becomes of the save. `sent`: it came from an earlier visit's kept copy. `kept`: this browser has it.
pub fn not_taken(sent: bool, kept: bool) -> (String, crate::saves::Answer) {
    let what = if sent {
        "Not sent: this document has changed since these comments were written."
    } else {
        "Not saved: this document was changed while you were commenting."
    };
    // A reply still being typed is in no save, so only what was posted is called kept.
    let kept = if kept {
        "Your posted comments are also kept in this browser."
    } else {
        "Not all of it could be kept in this browser, so copy it before you close this tab."
    };
    (format!("{what} Copy what you wrote, load the page again and add it there. {kept}"), crate::saves::Answer::Refused)
}

/// What a commenter reads after a save that was taken ([`told`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// Something was not taken, so the page never says "Saved".
    pub not_saved: Option<String>,
    /// All of it is saved, but there is something to know.
    pub note: Option<String>,
}

/// Reads the answer to a commenter's save (starsheets' commenting.rs): `left_out` and `no_place`. What can't
/// be read there counts as not taken.
pub fn told(answer: &serde_json::Value) -> Told {
    use serde_json::Value;
    // Absent or an empty list: nothing. Anything else, also what no server sends: something.
    let some = |v: &Value| !v.is_null() && !v.as_array().is_some_and(Vec::is_empty);
    let left = &answer["left_out"];
    let mut lines = Vec::new();
    if some(&left["text"]) && left["text"] != false {
        lines.push(format!("Not saved: what you changed in the text. You can only comment on this document. {COPY_THEM}"));
    }
    let may: Vec<&str> = [
        ("deleted", "delete your own comments that nobody else answered"),
        ("changed", "change your own comments"),
        ("resolved", "resolve your own comments"),
    ]
    .iter()
    .filter(|(what, _)| some(&left[*what]))
    .map(|(_, may)| *may)
    .collect();
    if !may.is_empty() {
        lines.push(format!("Not saved: a change to a comment. You can only {}. Load the page again to go on.", may.join(", and ")));
    }
    let read = left.is_null() || (left["text"].is_boolean() && ["deleted", "changed", "resolved"].iter().all(|what| left[*what].is_array()));
    if lines.is_empty() && !(answer.is_object() && read) {
        lines.push(format!("Not saved: perhaps not all of it, the server's answer can't be read. {COPY_THEM}"));
    }
    let note = match answer["no_place"].as_array().map_or(usize::from(some(&answer["no_place"])), Vec::len) {
        0 => None,
        1 => Some("Your comment is saved, but its place in the text couldn't be found. It stays in the Comments panel.".to_string()),
        n => Some(format!("{n} of your comments are saved, but their places in the text couldn't be found. They stay in the Comments panel.")),
    };
    Told { not_saved: (!lines.is_empty()).then(|| lines.join("\n")), note }
}

#[cfg(test)]
#[path = "save_answer_tests.rs"]
mod tests;
