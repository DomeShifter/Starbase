//! What the page does with the server's answer to a save: pure, so it is tested natively (the
//! page's own code, `server.rs`, only runs in a browser).

pub use starbase_design::save_rules::{Next, Who, next};

/// Who is saving, at the time of the answer. `restoring`: a Restore was asked for; `restored`: it was
/// done, and the page has not started on its way back to the file.
pub fn who(first_save: bool, commenter: bool, _restoring: bool, _restored: bool) -> Who {
    Who { first_save, commenter, restoring: false }
}

/// Where "Copy of" an older version goes when the folder does not take it.
pub fn copy_in_own_files(code: u16, _folder: &str) -> bool {
    code == 403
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
