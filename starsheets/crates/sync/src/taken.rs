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

/// The most tabs remembered in a file, and the length of a tab's name there.
pub const MAX_TABS: usize = 200;
const MAX_NAME: usize = 16;

/// The highest change number there can be (a JSON number is exact up to here).
pub const MAX_NUMBER: u64 = 1 << 53;

/// The highest number believed at `now` (milliseconds). Numbers go on from the time a file was
/// written, so one more than a day ahead was made up, and would leave no room for real ones.
pub fn limit(now: u64) -> u64 {
    (now + 24 * 60 * 60 * 1000).min(MAX_NUMBER)
}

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

impl Taken {
    /// The highest number in it.
    pub fn highest(&self) -> u64 {
        self.tabs.iter().map(|(_, n)| *n).fold(self.forgot, u64::max)
    }
}

type Section = serde_json::Map<String, Json>;

/// Puts `taken` in the section of a workbook about to be saved. A section that can't be read is
/// left as it is: the file then can't tell (`take` gives None).
pub fn put(wb: &mut Workbook, taken: &Taken) {
    let mut host = match wb.host_data.as_deref().map(serde_json::from_str::<Section>) {
        None => Section::new(),
        Some(Ok(host)) => host,
        Some(Err(_)) => return,
    };
    host.insert(KEY.into(), serde_json::json!({ "v": FORMAT, "forgot": taken.forgot, "tabs": taken.tabs }));
    host.entry("v").or_insert(Json::from(1));
    wb.host_data = serde_json::to_string(&host).ok();
}

/// Takes it out again after opening. None: the file has none, or one not understood as a whole
/// (another format, edited): nothing is known then, never "nothing was taken".
pub fn take(wb: &mut Workbook) -> Option<Taken> {
    let mut host = serde_json::from_str::<Section>(wb.host_data.as_deref()?).ok()?;
    let found = host.remove(KEY)?;
    let only_version = host.keys().all(|k| k == "v");
    wb.host_data = if only_version { None } else { serde_json::to_string(&host).ok() };
    read(&found)
}

fn read(v: &Json) -> Option<Taken> {
    let number = |v: &Json| v.as_u64().filter(|n| *n <= MAX_NUMBER);
    if v.get("v").and_then(Json::as_u64) != Some(FORMAT) {
        return None;
    }
    let list = v.get("tabs")?.as_array().filter(|l| l.len() <= MAX_TABS)?;
    let tab = |t: &Json| match t.as_array()?.as_slice() {
        [name, n] => Some((name.as_str().filter(|s| s.len() <= MAX_NAME)?.to_string(), number(n)?)),
        _ => None,
    };
    Some(Taken { forgot: number(v.get("forgot")?)?, tabs: list.iter().map(tab).collect::<Option<_>>()? })
}
