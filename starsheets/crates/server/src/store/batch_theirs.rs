//! Card 586: "Move to bin" on pictures that aren't mine. They go to the Bin of whoever has the folder, where
//! only Undo reaches them for the one who put them there. So before anything is asked of the person, the page
//! asks here (`{"op": "ask_bin", "ids": […]}`, which changes nothing) which of them they may bin AND would be
//! able to bring back, and into whose Bins these go. The job then gets those Bins with it (`"bins"`), and each
//! chunk judges every file by the same two questions again.

use super::*;

const NOT_BACK: &str = "You couldn't bring it back yourself, so it stayed where it is.";
const OTHER_BIN: &str = "It has moved to another person's folder meanwhile, so it stayed where it is.";

impl Store {
    /// Whether a job of `starter` may bin the file `id` at `path`. One with `bins` puts there only what the
    /// starter can bring back; one without asks only whether it may go.
    pub(super) fn job_may_bin(&self, starter: &crate::starter::Starter, rec: &Value, id: &str, path: &str) -> R<()> {
        let no = |n: crate::starter::No| Bad::new(403, n.why);
        starter.may_bin(id, path).map_err(no)?;
        if !rec["bins"].is_array() {
            return Ok(());
        }
        if !starter.may_bring_back(id, path).map_err(no)? {
            return Err(Bad::new(403, NOT_BACK));
        }
        if ids_of(rec, "bins").iter().any(|b| b == space_of(path)) { Ok(()) } else { Err(Bad::new(409, OTHER_BIN)) }
    }

    /// Which of `ids` may go, and into whose Bins. Of the others only that they are not among them.
    pub(super) fn ask_bin(&self, by: &Caller, ids: &[String]) -> R<Reply> {
        let refused = by.checked()?;
        let mut who = json!({"who": by.who});
        self.note_account(&mut who);
        let starter = crate::starter::Starter::of(self, &who);
        let index = self.load_index();
        self.records_read()?;
        let (mut may, mut bins) = (BTreeSet::new(), BTreeMap::<String, usize>::new());
        for id in ids.iter().filter(|id| !refused.contains_key(*id)) {
            let Some(path) = index.get(id).filter(|p| !self.held('f', id) && self.full(p).symlink_metadata().is_ok()) else { continue };
            match starter.may_bin(id, path).and_then(|()| starter.may_bring_back(id, path)) {
                Ok(true) if may.insert(id) => *bins.entry(space_of(path).to_string()).or_default() += 1,
                // "You may not" would be a guess.
                Err(no) if !no.sure => return Err(Bad::new(503, no.why)),
                _ => {}
            }
        }
        let users = crate::auth::users(self);
        let bins: Vec<Value> = bins
            .into_iter()
            .map(|(space, n)| {
                let name = users.iter().find(|u| u.username == space).map(|u| u.name.as_str());
                json!({"space": space, "name": name, "mine": space == by.who, "n": n})
            })
            .collect();
        ok(json!({"may": may, "bins": bins}))
    }
}
