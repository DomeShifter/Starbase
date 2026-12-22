//! What the page does with the server's answer to a save: pure, so it is tested natively (the
//! page's own code, `server.rs`, only runs in a browser).

/// The server's word (`{"error": …}`) for a save made from an older version of the file. It also
/// answers 409 while a folder is being moved, or when no name is free: nobody changed anything then.
pub const CHANGED: &str = "changed elsewhere";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// On the server.
    Saved,
    /// Someone else saved first: this version is kept as a "(conflicted copy)".
    KeepCopy,
    /// Someone else saved first and this person may only comment: the document is read again.
    OpenAgain,
    /// Kept and tried again by itself; the words say why.
    TryAgain(String),
    /// Signed out: kept and tried again.
    SignedOut,
    /// Not allowed: trying again can't help.
    NotAllowed,
    /// The server can't be reached: kept, "Offline", tried again.
    Offline(String),
}

/// `answer`: the HTTP status, or a network error. `why`: the server's words for a refusal.
/// `importing`: a `.doc`/`.rtf`'s first save, which makes a new file (card 340 S2d).
/// `commenter`: the person may only comment.
pub fn next(answer: Result<u16, String>, why: &str, importing: bool, commenter: bool) -> Next {
    use starbase_design::save::{Reply, classify};
    match answer {
        Ok(200 | 201) => Next::Saved,
        // Only the server's own "changed elsewhere" is a conflict, and never for a first save:
        // that makes a new file, so there is nothing to conflict with.
        Ok(409) if !importing && why == CHANGED => {
            if commenter {
                Next::OpenAgain
            } else {
                Next::KeepCopy
            }
        }
        // Its folder is being moved, or no name is free: an ordinary failed save.
        Ok(409) => Next::TryAgain(format!("Not saved: {}", why.trim_end_matches('.'))),
        Ok(401) => Next::SignedOut,
        // The new file can go somewhere else, so the text is kept for another folder.
        Ok(403 | 404) if importing => Next::TryAgain(format!("Not saved ({why}). Another folder can be picked with the folder icon")),
        Ok(403) => Next::NotAllowed,
        other => match classify(other, why) {
            Reply::Offline(why) => Next::Offline(why),
            _ => Next::TryAgain(format!("Not saved ({why})")),
        },
    }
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

#[cfg(test)]
#[path = "save_answer_tests.rs"]
mod tests;
