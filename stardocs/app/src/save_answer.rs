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
    let _ = importing;
    match answer {
        Ok(200 | 201) => Next::Saved,
        Ok(409) if commenter => Next::OpenAgain,
        Ok(409) => Next::KeepCopy,
        Ok(401) => Next::SignedOut,
        Ok(403) => Next::NotAllowed,
        other => match classify(other, why) {
            Reply::Offline(why) => Next::Offline(why),
            _ => Next::TryAgain(format!("Not saved ({why})")),
        },
    }
}

#[cfg(test)]
#[path = "save_answer_tests.rs"]
mod tests;
