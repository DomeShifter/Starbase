//! Card 667: a .csv or .tsv holds one sheet. In the page nothing adds a second one: what does is taken back at
//! once, whatever command it was, and a message offers an .xlsx copy. And when the page saves such a file itself,
//! a workbook that has more sheets all the same goes into an .xlsx copy, never into the file.

use gridcraft_engine::{DocState, Session};
use serde_json::{Value as Json, json};
use starbase_templates::kinds::holds_one_sheet;

use crate::store::page_bytes;

/// Who says the message (its button is asked for by this name), and its button.
pub(crate) const BAR: &str = "one-sheet";
pub(crate) const COPY: &str = "Make an .xlsx copy";

fn ending(file: &str) -> String {
    file.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase())
}

pub(crate) fn words(file: &str) -> String {
    format!("A .{} file holds one sheet. To add more, continue in an .xlsx copy.", ending(file))
}

/// Watches the open file's number of sheets from frame to frame.
#[derive(Default)]
pub(crate) struct OneSheet {
    seen: Option<(u64, usize)>,
}

impl OneSheet {
    /// Before anything of the last frame's commands is saved or sent: takes back a sheet they added to `file`
    /// (its document and name). True when it did.
    pub fn take_back(&mut self, s: &mut Session, file: Option<(u64, &str)>) -> bool {
        let (Some((doc, name)), Some((seen, had))) = (file, self.seen) else { return false };
        let had = had.max(1);
        let more = |s: &Session| s.active().is_some_and(|d| d.uid == doc && d.wb.sheets.len() > had);
        if seen != doc || !holds_one_sheet(name) || !more(s) {
            return false;
        }
        // A sheet that an undo or a redo brought back is no new one. The server is asked for it like for any other, and
        // the net under this keeps all sheets. Nor is anything undone when that can't take the sheet away.
        let grew = s.sync_log.iter().flatten().find(|st| st.doc == doc && st.after.sheets.len() > had);
        let brought_back = grew.is_some_and(|st| matches!(st.id.as_str(), "edit.undo" | "edit.redo"));
        if brought_back || !s.active().is_some_and(|d| d.undo.iter().any(|e| e.wb.sheets.len() <= had)) {
            return false;
        }
        // Undone as the person would, so that the cells, the selection and the calculation are as before. Nobody else
        // hears of it: the steps that made the sheet, and what came after them in this frame, are not sent.
        let log = s.sync_log.take();
        while more(s) && s.active().is_some_and(|d| !d.undo.is_empty()) {
            if s.execute("edit.undo", json!({})).is_err() {
                break;
            }
        }
        if let Some(d) = s.active_mut() {
            d.redo.clear();
        }
        s.sync_log = log.map(|mut steps| {
            if let Some(at) = steps.iter().position(|st| st.doc == doc && st.after.sheets.len() > had) {
                let mut n = 0;
                steps.retain(|st| {
                    n += 1;
                    n <= at || st.doc != doc
                });
            }
            steps
        });
        !more(s)
    }

    /// After what others did came in: theirs is not taken back here.
    pub fn note(&mut self, s: &Session) {
        self.seen = s.active().map(|d| (d.uid, d.wb.sheets.len()));
    }
}

/// What the page's own save does.
#[derive(Debug, PartialEq)]
pub(crate) enum Save {
    /// These bytes go into the file.
    File(Vec<u8>),
    /// The file can't hold what is open: all of it goes into an .xlsx copy, and the file stays as it is.
    Copy,
}

/// `file`: the server's name for it (`None`: not there yet). `Err`: in words, why it can't be written.
pub(crate) fn save_as(d: &DocState, file: Option<&str>) -> Result<Save, String> {
    let one = file.is_some_and(holds_one_sheet);
    if one && d.wb.sheets.len() > 1 {
        return Ok(Save::Copy);
    }
    let bytes = page_bytes(&d.wb, file)?;
    // Nothing goes over something only when a person emptied the sheet that was read, not when a blank one took its place.
    let same = d.saved.sheets.len() == 1 && d.undo.iter().all(|e| e.wb.sheets.len() == 1);
    Ok(if one && bytes.is_empty() && crate::store::has_data(&d.saved) && !same { Save::Copy } else { Save::File(bytes) })
}

/// The copy's name ("Budget (all sheets)"), and what is said once it is there.
pub(crate) fn copy_name(file: &str) -> String {
    format!("{} (all sheets)", crate::filename::stem(file))
}

pub(crate) fn copied(file: &str, name: &str, beside: bool) -> String {
    let place = if beside { "next to it" } else { "in your own files" };
    format!(
        "A .{} file holds one sheet, so this couldn't be saved in it. Nothing is lost: all sheets are in \"{name}\", {place}, and that is what you see now. \"{file}\" stays as it was last saved.",
        ending(file)
    )
}

/// Whether the server made the new file it was asked for: any other answer is a failure, in words (409: no free
/// name, or the folder is being moved).
pub(crate) fn made(status: u16, answer: &Json) -> Result<(), String> {
    if status < 400 && answer["id"].as_str().is_some_and(|id| !id.is_empty()) {
        return Ok(());
    }
    Err(answer["error"].as_str().map_or(format!("server said {status}"), str::to_string))
}
