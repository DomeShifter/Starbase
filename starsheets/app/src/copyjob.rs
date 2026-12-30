//! What a spreadsheet's own file can't take goes into an .xlsx copy beside it: somebody else changed the file, or it
//! holds one sheet and there are more. Until the server says that the copy is there the page tries again, and every try is
//! the very same request: the server makes the file of one token once (card 518). What is done meanwhile is in none of
//! them; it follows as live changes in the copy. Apart from `files.rs` (browser only) so the tests can run it.

use std::sync::Arc;

use gridcraft_engine::Session;
use gridcraft_engine::model::Workbook;

/// Why what was open went into a copy, and of which file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CopyOf {
    pub name: String,
    pub folder: String,
    /// The folder for when that one can't be written in: the same at every try, or the token is for another file.
    pub own: String,
    /// The file holds one sheet, and there were more.
    pub sheets: bool,
}

/// One copy, as every try sends it.
#[derive(Clone)]
pub(crate) struct Job {
    pub doc: u64,
    pub sent: Arc<Workbook>,
    pub bytes: Vec<u8>,
    pub name: String,
    pub of: CopyOf,
    /// The rest of the address, with the token.
    pub once: String,
}

#[derive(Default)]
pub(crate) struct CopyJob {
    /// The document that must go into a copy, and whether for its sheets.
    wanted: Option<(u64, bool)>,
    job: Option<Job>,
}

impl CopyJob {
    /// `doc` can't be saved in its file any more. `sheets`: as that holds one sheet. The first reason stays.
    pub fn want(&mut self, doc: u64, sheets: bool) {
        if !self.wanted(doc) {
            *self = CopyJob { wanted: Some((doc, sheets)), job: None };
        }
    }

    pub fn wanted(&self, doc: u64) -> bool {
        self.wanted.is_some_and(|(d, _)| d == doc)
    }

    /// Whether a copy of `doc` was sent, and may be there.
    pub fn begun(&self, doc: u64) -> bool {
        self.job.as_ref().is_some_and(|j| j.doc == doc)
    }

    /// What to send for `doc`: the copy that was sent before, or else one of what is on the screen by now (`sent` when it
    /// is not open). What was done up to here is in that, so it is not sent once more as changes. `place`, for a new one:
    /// its name and what it is a copy of.
    pub fn next(
        &mut self,
        s: &mut Session,
        (doc, sent): (u64, Arc<Workbook>),
        place: impl FnOnce(bool) -> (String, CopyOf),
        token: impl FnOnce() -> String,
    ) -> Result<Job, String> {
        if let Some(job) = self.job.as_ref().filter(|j| j.doc == doc) {
            return Ok(job.clone());
        }
        self.want(doc, false);
        let sent = s.active().filter(|d| d.uid == doc).map_or(sent, |d| d.wb.clone());
        let bytes = crate::store::xlsx(&sent, "copy.xlsx")?;
        if let Some(log) = &mut s.sync_log {
            log.retain(|step| step.doc != doc);
        }
        let (name, of) = place(self.wanted.is_some_and(|(_, sheets)| sheets));
        // `copy.`: unlike an upload it is sent on when the tab closes (store.rs).
        Ok(self.job.insert(Job { doc, sent, bytes, name, of, once: format!("&once=copy.{}", token()) }).clone())
    }

    /// The server takes nothing as big as this: no file was made of it, and what is made smaller now can go.
    pub fn too_big(&mut self) {
        self.job = None;
    }

    /// The copy is there.
    pub fn made(&mut self) {
        *self = CopyJob::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn typed(s: &mut Session, cell: &str, text: &str) {
        s.execute("cell.set", json!({"cell": cell, "input": text})).unwrap();
    }

    fn page() -> (Session, u64, Arc<Workbook>) {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.sync_log = Some(Vec::new());
        typed(&mut s, "A1", "first");
        let (doc, wb) = s.active().map(|d| (d.uid, d.wb.clone())).unwrap();
        (s, doc, wb)
    }

    fn place(sheets: bool) -> (String, CopyOf) {
        ("Budget (copy)".into(), CopyOf { name: "Budget.xlsx".into(), folder: "Home".into(), own: "Mine".into(), sheets })
    }

    fn waiting(s: &Session) -> usize {
        s.sync_log.as_ref().unwrap().len()
    }

    #[test]
    fn every_try_sends_the_same_copy_and_what_was_typed_since_waits() {
        for sheets in [false, true] {
            let (mut s, doc, old) = page();
            let mut c = CopyJob::default();
            c.want(doc, sheets);
            typed(&mut s, "A2", "second");
            let first = c.next(&mut s, (doc, old.clone()), place, || "t1".into()).unwrap();
            assert!(Arc::ptr_eq(&first.sent, &s.active().unwrap().wb), "what is on the screen, not what was sent before");
            assert_eq!((first.of.sheets, waiting(&s)), (sheets, 0), "all of it is in the copy");
            // Two answers are lost, with typing in between.
            for (n, cell) in [(1, "A3"), (2, "A4")] {
                typed(&mut s, cell, "later");
                assert!(c.wanted(doc) && c.begun(doc));
                let again = c.next(&mut s, (doc, old.clone()), |_| panic!("its place was chosen"), || panic!("its token was made")).unwrap();
                assert!(Arc::ptr_eq(&again.sent, &first.sent));
                assert_eq!((&again.bytes, &again.name, &again.of, &again.once), (&first.bytes, &first.name, &first.of, &first.once));
                assert_eq!(waiting(&s), n, "it follows in the copy");
            }
            c.made();
            assert!(!c.wanted(doc) && !c.begun(doc) && waiting(&s) == 2);
            let next = c.next(&mut s, (doc, old), place, || "t2".into()).unwrap();
            assert_ne!(next.once, first.once, "another copy is another file");
        }
    }

    #[test]
    fn a_copy_that_was_too_big_is_made_anew_and_still_wanted() {
        let (mut s, doc, old) = page();
        let mut c = CopyJob::default();
        c.want(doc, true);
        c.next(&mut s, (doc, old.clone()), place, || "t1".into()).unwrap();
        typed(&mut s, "A1", "");
        c.too_big();
        assert!(c.wanted(doc) && !c.begun(doc));
        let next = c.next(&mut s, (doc, old), place, || "t2".into()).unwrap();
        assert!(Arc::ptr_eq(&next.sent, &s.active().unwrap().wb) && next.of.sheets);
        assert_eq!((next.once.as_str(), waiting(&s)), ("&once=copy.t2", 0));
    }

    #[test]
    fn another_document_is_not_the_one_that_is_copied() {
        let (mut s, doc, old) = page();
        let mut c = CopyJob::default();
        c.next(&mut s, (doc, old), place, || "t1".into()).unwrap();
        c.want(doc, true);
        assert!(c.begun(doc), "wanting it again changes nothing");
        assert!(!c.wanted(doc + 1) && !c.begun(doc + 1));
        c.want(doc + 1, false);
        assert!(!c.begun(doc) && !c.begun(doc + 1));
    }
}
