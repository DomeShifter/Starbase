//! Card 356: what a long job may still do. A job that runs in parts (many files to the Bin, many
//! files moved) and a long copy or move are checked when they start (gate.rs). [`Starter`] asks the
//! same questions again before each part, for whoever started it, by the rights they have then. A
//! no leaves the files where they are, with a reason in plain words.
//!
//! Nothing is asked where nothing can have changed: with sign-in off, and for files that go from
//! one's own files to one's own files (server folders are not that: they are given and taken back).

use std::cell::OnceCell;
use std::sync::Arc;

use serde_json::Value;

use crate::sharing::{Access, Role};
use crate::store::{Store, failed_reads, parent_of, space_of};

pub(crate) const NO_FILE: &str = "There is no such file, or you don't have access to it.";
pub(crate) const ONLY_VIEW: &str = "You can only view that.";
const UNREAD: &str = "Starbase couldn't read who shares what a moment ago, so this was left as it was. Try again.";
const ACCOUNT_GONE: &str = "The account that started this is gone.";

/// Why a job's part is not done now. `sure`: false when it could not be told (a list that couldn't
/// be read), so it is no answer about the person's rights.
#[derive(Clone, Debug)]
pub(crate) struct No {
    pub(crate) why: String,
    pub(crate) sure: bool,
}

impl No {
    fn sure(why: impl Into<String>) -> No {
        No { why: why.into(), sure: true }
    }
    pub(crate) fn unread() -> No {
        No { why: UNREAD.into(), sure: false }
    }
}

impl Access {
    /// Many files at once: why someone with this `role` on a file can't move it or put it in the Bin.
    pub(crate) fn no_change(role: Role) -> Option<&'static str> {
        match role {
            Role::None => Some(NO_FILE),
            r if r < Role::Edit => Some(ONLY_VIEW),
            _ => None,
        }
    }

    /// Many files at once: why the file at `path`, on which I have `role`, can't go to `folder`.
    pub(crate) fn no_move(&self, role: Role, path: &str, folder: &str) -> Option<&'static str> {
        if self.folder_role(folder) < Role::Edit {
            return Some("You can't add files to that folder.");
        }
        // Into someone else's folder: it becomes theirs, so only its owner may.
        if space_of(folder) != space_of(path) && role < Role::Owner {
            return Some("Only its owner can move it into someone else's folder.");
        }
        // Card 303 S2: shared drive rules (the refusal only). Shares end when the
        // move lands, in the store (sharing::after_move_landed, I2).
        self.file_move(path, folder)
    }

    /// Whether this view knows every shared drive I'm in: only then is "not in that drive" sure.
    pub(crate) fn knows_my_drives(&self, store: &Store) -> bool {
        matches!(crate::drives::try_mine(store, self.me()), Ok((mine, false)) if mine.iter().all(|(id, ..)| self.in_my_drive(id)))
    }
}

/// Whoever started a job, and what they may do now. Made for one part of it, under the store lock;
/// their rights are looked up at the first question that needs them, once.
pub(crate) struct Starter<'a> {
    store: &'a Store,
    who: String,
    /// The account's id. None in a record from before it was kept: the name decides alone.
    account: Option<String>,
    view: OnceCell<Result<Arc<Access>, No>>,
    drives: OnceCell<bool>,
    /// The account that started it is there, by its id.
    here: OnceCell<bool>,
}

impl<'a> Starter<'a> {
    /// From the job's record: "who", and "account" if it has one.
    pub(crate) fn of(store: &'a Store, rec: &Value) -> Starter<'a> {
        let text = |k: &str| rec.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        Starter {
            store,
            who: text("who"),
            account: Some(text("account")).filter(|a| !a.is_empty()),
            view: OnceCell::new(),
            drives: OnceCell::new(),
            here: OnceCell::new(),
        }
    }

    fn everything_is_theirs(&self) -> bool {
        !self.store.spaces || self.who.is_empty()
    }

    /// In the starter's own files, while their account is there: otherwise [`Self::rights`] says why not.
    fn own(&self, path: &str) -> bool {
        let here = || {
            let id = crate::auth::account_id(self.store, &self.who);
            !id.is_empty() && self.account.as_ref().is_none_or(|a| *a == id)
        };
        space_of(path) == self.who && !crate::mounts::private_path(path) && *self.here.get_or_init(here)
    }

    /// The account that started this is still there (a record from before it was kept can't say).
    pub(crate) fn same_account(&self) -> Result<(), No> {
        let Some(account) = &self.account else { return Ok(()) };
        let before = failed_reads::count_here_but_locks();
        let same = *account == crate::auth::account_id(self.store, &self.who);
        match failed_reads::count_here_but_locks() == before {
            true if same => Ok(()),
            true => Err(No::sure(ACCOUNT_GONE)),
            false => Err(No::unread()),
        }
    }

    /// The starter's rights now.
    fn rights(&self) -> Result<&Access, No> {
        self.view.get_or_init(|| self.look()).as_ref().map(Arc::as_ref).map_err(No::clone)
    }

    fn look(&self) -> Result<Arc<Access>, No> {
        // The list of locked pictures is not counted: it says nothing about other files, and a
        // picture it may be about is asked for by itself (`cannot_tell`).
        let before = failed_reads::count_here_but_locks();
        let user = crate::auth::users(self.store)
            .into_iter()
            .find(|u| u.username == self.who)
            .filter(|_| self.account.as_ref().is_none_or(|a| *a == crate::auth::account_id(self.store, &self.who)));
        let view = user.map(|u| Access::cached(self.store, true, Some(&u), false));
        if failed_reads::count_here_but_locks() != before {
            return Err(No::unread());
        }
        view.ok_or_else(|| No::sure(ACCOUNT_GONE))
    }

    /// A no about `paths`, unless one of them is in a shared drive and not every drive could be read.
    fn no(&self, acc: &Access, paths: &[&str], why: impl Into<String>) -> No {
        if self.drive_unread(acc, paths) { No::unread() } else { No::sure(why) }
    }

    fn drive_unread(&self, acc: &Access, paths: &[&str]) -> bool {
        let drive = paths.iter().any(|p| acc.in_drive(p) || acc.unseen_drive(p).is_some());
        drive && !*self.drives.get_or_init(|| acc.knows_my_drives(self.store))
    }

    /// What they may do with the file `id`. A file their view doesn't have is none of theirs, also
    /// for whoever runs the server.
    fn file_role(&self, acc: &Access, id: &str) -> Result<Role, No> {
        if acc.cannot_tell(id) {
            return Err(No::unread());
        }
        Ok(if acc.file_paths.contains_key(id) { acc.file_role(id) } else { Role::None })
    }

    /// The file `id`, which lies at `path`, may go to the Bin.
    pub(crate) fn may_bin(&self, id: &str, path: &str) -> Result<(), No> {
        if self.everything_is_theirs() || self.own(path) {
            return Ok(());
        }
        let acc = self.rights()?;
        Access::no_change(self.file_role(acc, id)?).map_or(Ok(()), |why| Err(self.no(acc, &[path], why)))
    }

    /// The file `id`, which lies at `path`: whoever bins it now could bring it back from that Bin.
    pub(crate) fn may_bring_back(&self, id: &str, path: &str) -> Result<bool, No> {
        if self.everything_is_theirs() {
            return Ok(true);
        }
        let acc = self.rights()?;
        if acc.cannot_tell(id) {
            return Err(No::unread());
        }
        let may = acc.role_if_back(self.store, id, path) >= Role::Edit;
        if !may && self.drive_unread(acc, &[path]) { Err(No::unread()) } else { Ok(may) }
    }

    /// The file `id`, which lies at `path`, may move into `folder`.
    pub(crate) fn may_move(&self, id: &str, path: &str, folder: &str) -> Result<(), No> {
        if self.everything_is_theirs() || (self.own(path) && self.own(folder)) {
            return Ok(());
        }
        let acc = self.rights()?;
        let role = self.file_role(acc, id)?;
        let why = Access::no_change(role).or_else(|| acc.no_move(role, path, folder));
        why.map_or(Ok(()), |why| Err(self.no(acc, &[path, folder], why)))
    }

    /// The copy or move of `src` (a folder if `dir`) to `target` may land. The words are whole: they
    /// name what it was about and say that nothing was changed.
    pub(crate) fn may_land(&self, copy: bool, dir: bool, src: &str, target: &str) -> Result<(), No> {
        let folder = parent_of(target);
        if self.everything_is_theirs() || (self.own(src) && self.own(&folder)) {
            return Ok(());
        }
        let name = format!("\u{201c}{}\u{201d}", crate::store::base_of(src));
        let done = if copy { "copied" } else { "moved" };
        let acc = self.rights().map_err(|n| No { why: format!("{name} wasn't {done}. {}", n.why), ..n })?;
        let id = || self.store.index().iter().find(|(id, p)| *p == src && !self.store.held('f', id)).map(|(id, _)| id.clone());
        let role = match if dir { None } else { id() } {
            Some(id) => self.file_role(acc, &id).map_err(|n| No { why: format!("{name} wasn't {done}. {}", n.why), ..n })?,
            // A folder, or a file with no id (put there by hand meanwhile): by its folder.
            None => acc.folder_role(&if dir { src.to_string() } else { parent_of(src) }),
        };
        let need = match (copy, space_of(src) == space_of(&folder)) {
            (true, _) => Role::View,
            (false, true) => Role::Edit,
            (false, false) => Role::Owner,
        };
        let rule = || match (copy, dir) {
            (true, true) => acc.takes_unseen_drive(src, &folder),
            (true, false) => None,
            (false, true) => acc.drive_move(src, &folder),
            (false, false) => acc.file_move(src, &folder),
        };
        let why = if role < need && copy {
            format!("You can no longer open {name}, so it wasn't copied. Nothing was changed.")
        } else if role < need {
            format!("You can no longer move {name}, so it stayed where it is. Nothing was changed.")
        } else if acc.folder_role(&folder) < Role::Edit {
            format!("You can no longer add files to the folder {name} was going to, so it wasn't {done}. Nothing was changed.")
        } else if let Some(why) = rule() {
            format!("{name} wasn't {done}. {why} Nothing was changed.")
        } else {
            return Ok(());
        };
        Err(self.no(acc, &[src, &folder], why))
    }
}
