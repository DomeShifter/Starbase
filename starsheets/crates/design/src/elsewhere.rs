//! A file the desktop programs write where the person chooses (Save As, File › Download, an export):
//! the system's Save window is on its way, and what became of it is said in the title row. The file
//! that is open in the window is never replaced this way.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};

/// Writes a file whole, or not at all.
pub type Write = fn(&Path, &[u8]) -> std::io::Result<()>;

/// The file that is open in the window: where it is (`None`: not on this computer, or not made yet)
/// and its name.
#[derive(Clone, Copy, Debug)]
pub struct Open<'a> {
    pub path: Option<&'a Path>,
    pub name: &'a str,
}

struct Waiting {
    picked: Receiver<Option<PathBuf>>,
    bytes: Vec<u8>,
    copy: bool,
}

/// The Save windows not answered yet.
#[derive(Default)]
pub struct Elsewhere(Vec<Waiting>);

impl Elsewhere {
    /// `bytes` go where `picked` says (`None`: cancelled). `copy`: they are a copy of the open file,
    /// and it is said which of the two the window goes on with.
    pub fn ask(&mut self, picked: Receiver<Option<PathBuf>>, bytes: Vec<u8>, copy: bool) {
        self.0.push(Waiting { picked, bytes, copy });
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Writes what has an answer. The sentences for the title row.
    pub fn settle(&mut self, open: Open<'_>, write: Write) -> Vec<String> {
        let mut said = Vec::new();
        self.0.retain(|w| match w.picked.try_recv() {
            Err(TryRecvError::Empty) => true,
            Ok(None) | Err(TryRecvError::Disconnected) => false,
            Ok(Some(to)) => {
                said.extend(put(&to, &w.bytes, w.copy, open, write).unwrap_or_else(Some));
                false
            }
        });
        said
    }
}

/// Writes `bytes` to the chosen place. `Ok`: done, and what to say about a copy. `Err`: nothing was
/// written, and why.
pub fn put(to: &Path, bytes: &[u8], copy: bool, open: Open<'_>, write: Write) -> Result<Option<String>, String> {
    let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    not_open(to, open.path)?;
    write(to, bytes).map_err(|e| format!("Couldn't save \"{name}\": {e}"))?;
    Ok(copy.then(|| match open.name {
        "" => format!("Saved a copy as \"{name}\". This window goes on with your own file."),
        own => format!("Saved a copy as \"{name}\". \"{own}\" is still the file open here."),
    }))
}

/// `Err`: the chosen place is the open file itself (or that can't be told), in words.
pub fn not_open(to: &Path, open: Option<&Path>) -> Result<(), String> {
    let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match is_open(to, open) {
        Ok(false) => Ok(()),
        Ok(true) => Err(format!("\"{name}\" is the file open in this window, so it wasn't replaced. Choose another name.")),
        Err(e) => Err(format!("Couldn't save \"{name}\": {e}")),
    }
}

/// Whether `to` is the open file, by whatever way it is named. Not known is an error.
fn is_open(to: &Path, open: Option<&Path>) -> std::io::Result<bool> {
    let Some(open) = open else { return Ok(false) };
    if to == open {
        return Ok(true);
    }
    let real = |p: &Path| match std::fs::canonicalize(p) {
        Ok(p) => Ok(Some(p)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    Ok(real(to)?.is_some_and(|to| real(open).is_ok_and(|open| open == Some(to))))
}

#[cfg(test)]
#[path = "elsewhere_tests.rs"]
mod tests;
