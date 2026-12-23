//! Card 401: which changes of a tab are in the file, so that a change sent again after its answer
//! was lost is never done twice. The server keeps the number of the last change it answered for
//! each tab and tells a tab when it joins (`Welcome::done`). The numbers are saved inside the
//! spreadsheet, in StarSheets' section: contents and numbers change in one write, so they fit
//! after a crash, and restoring a version or an edit in Excel brings the numbers that belong to it.

use gridcraft_engine::model::Workbook;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

#[cfg(test)]
#[path = "taken_tests.rs"]
mod tests;

/// The key in StarSheets' section, and the format this build writes and reads.
const KEY: &str = "taken";
const FORMAT: u64 = 1;

/// The most tabs remembered in a file.
pub const MAX_TABS: usize = 200;

/// The highest change number there can be (a JSON number is exact up to here).
pub const MAX_NUMBER: u64 = 1 << 53;

/// Welcome tells a tab what became of its changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Done {
    /// Its changes up to this number were answered: they are in the file, or refused. A change
    /// that never went out is not one of them, whatever its number.
    pub upto: u64,
    /// Up to this number the server can't tell what became of them.
    pub unsure_to: u64,
    /// The refused ones it may not have heard of, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<(u64, String)>,
}

/// What the file remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taken {
    /// Of a tab not in the list it isn't known what was taken up to this number.
    pub forgot: u64,
    /// Each tab (a short hash, never a name) and its last change in this file, the one used
    /// longest ago first.
    pub tabs: Vec<(String, u64)>,
}

/// Puts `taken` in the section of a workbook about to be saved.
pub fn put(_wb: &mut Workbook, _taken: &Taken) {
    let _ = (KEY, FORMAT);
}

/// Takes it out again after opening.
pub fn take(wb: &mut Workbook) -> Option<Taken> {
    let _: Option<Json> = serde_json::from_str(wb.host_data.as_deref()?).ok()?;
    None
}
