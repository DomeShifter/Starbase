//! What the page does with the server's answer to a save: pure, so it is tested natively (the
//! page's own code, `server.rs`, only runs in a browser).

pub use starbase_design::save_rules::{Next, Who, copy_in_own_files, next};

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

/// Today's behaviour, until the fix.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Unknown,
    Comment,
    Edit,
}

#[cfg(test)]
impl Mode {
    pub fn seen(self, commenter: bool, _edited: bool) -> Mode {
        if commenter { Mode::Comment } else { Mode::Edit }
    }

    pub fn word(self) -> &'static str {
        if self == Mode::Comment { "comment" } else { "edit" }
    }
}

#[cfg(test)]
pub fn refused(said: &str) -> String {
    format!("Not saved ({said}).")
}

#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub not_saved: Option<String>,
    pub note: Option<String>,
}

#[cfg(test)]
pub fn told(_answer: &serde_json::Value) -> Told {
    Told::default()
}

#[cfg(test)]
#[path = "save_answer_tests.rs"]
mod tests;
