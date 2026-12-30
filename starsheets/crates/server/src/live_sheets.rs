//! Card 667: a .csv or .tsv holds one sheet, and the room has more. All of it goes into an .xlsx copy.

use std::sync::Arc;

use gridcraft_engine::model::Workbook;
use starsheets_sync::ToClient;

use super::Room;
use super::away::{Account, Kept, Own};
use crate::sharing::{Access, Role};
use crate::store::{failed_reads, join, parent_of};

const SECOND: &str = "This kind of file holds one sheet, so a second one can't be saved in it";
const MORE: &str = "This kind of file holds one sheet, and this one has more";

impl Room {
    /// The file holds one sheet and there are more here, so nothing can be written into it. Everything goes into one
    /// .xlsx copy, and every tab is shown the file as it is on disk. Is the file itself such a workbook, then what is
    /// typed next has no place in it either: the page stays as it is, and the copy follows. While no copy can be made
    /// nothing is dropped: it is told once, and tried again with the next save.
    pub(super) fn keep_sheets(&mut self) {
        let Some(wb) = self.wb() else { return };
        let followed = self.file_several && self.kept_follows(&wb);
        if !followed {
            let kept = match self.keep_copy(&wb) {
                Ok(kept) => kept,
                Err(why) => return self.save_failed_because(why),
            };
            let from = self.path.clone().unwrap_or_default();
            crate::log::note(&self.app.store, &format!("{from} holds one sheet; all sheets are kept in {}", join(&kept.folder, &kept.name)));
            self.kept = Some(kept);
        }
        self.dirty_since = None; // kept: no second copy if reading fails below
        self.save_failed_at = None;
        self.sheets_kept = true;
        let Some(kept) = self.kept.take() else { return };
        self.owe(if self.file_several { MORE } else { SECOND }, &kept);
        self.kept = Some(kept);
        if self.file_several {
            // Not "Saved": it isn't in this file. Said once, and again after another reason.
            if (self.told.take().is_some() || !followed)
                && let Some(kept) = &self.kept
            {
                self.all_each(|c| ToClient::NotSaved { why: self.kept_for(kept, c.user.as_ref()) });
            }
            return;
        }
        let Some(kept) = self.kept.take() else { return };
        let before = self.disk.clone();
        if self.reload().is_err() {
            // The page stays as it is, so from here on it is as with a workbook under such a name: the copy follows.
            self.file_several = true;
            self.all_each(|c| ToClient::NotSaved { why: self.kept_for(&kept, c.user.as_ref()) });
            self.kept = Some(kept);
            return;
        }
        // Restored or uploaded while the save ran (card 682): `check_disk` has nothing to tell any more.
        let how = (self.disk != before).then(|| self.app.rooms.replacements.how(&self.file, self.disk.as_deref()));
        self.all_each(|c| {
            let kept = kept.said_to(c.user.as_ref());
            let text = match how {
                None => format!(
                    "{SECOND}. All sheets, with everything typed here, are {kept}. You're now seeing the file as it was last saved: go on in the copy."
                ),
                Some(how) => format!(
                    "{}. You're now seeing that version. All sheets that were here, with everything typed, are {kept}: this kind of file holds one sheet, so go on in the copy.",
                    how.said()
                ),
            };
            ToClient::Message { text: crate::hidepath::shown_text(&self.app.store, c.user.as_ref(), &text) }
        });
    }

    /// Why a file that is itself a workbook isn't saved, and where everything is, as `user` may read it.
    pub(super) fn kept_for(&self, kept: &Kept, user: Option<&crate::auth::User>) -> String {
        let kept = kept.said_to(user);
        self.not_saved_for(
            user,
            &format!("this kind of file holds one sheet, and this one has more. Everything typed here is {kept}. Go on in the copy."),
        )
    }

    /// Brings the copies made before up to date. False, and nothing beside the file is written, when that can't be: one
    /// was changed or is gone, the file is in another folder now, or somebody typed who needs one of their own.
    fn kept_follows(&mut self, wb: &Arc<Workbook>) -> bool {
        let Some(mut kept) = self.kept.take() else { return false };
        let Ok(bytes) = gridcraft_engine::io::save_bytes(wb, &kept.name) else { return false };
        // Hashed before the lock: a big file takes a while.
        let sha = super::points::hash(&bytes);
        let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut hold = super::counted::Hold::new(&self.app);
        hold.changed();
        let store = &self.app.store;
        if store.known_place(&self.file).is_none_or(|p| parent_of(&p) != kept.folder) {
            return false;
        }
        let typed = self.last_editor.clone().filter(|who| self.needs_own(who, &kept.folder));
        if typed.is_some() && typed.as_ref() != kept.own.as_ref().map(|own| &own.who) {
            return false;
        }
        // Whoever may not open the file any more gets nothing more of it.
        kept.own = kept.own.take().filter(|own| self.needs_own(&own.who, &kept.folder));
        let write = |path: &str, version: &mut Option<String>| {
            let full = store.full(path);
            // What it held stays in its Version history, as at any other save.
            let id = store.load_index().iter().find(|(_, p)| *p == path).map(|(id, _)| id.clone());
            let held = id.as_ref().is_none_or(|id| store.keep_version_before(id, &full, crate::store::Writer::App).is_ok());
            let done = held && version.is_some() && store.write_over(&full, &bytes, version.as_deref()).unwrap_or(false);
            if let Some(id) = id.filter(|_| done) {
                store.note_wrote_as(&id, &full, &bytes, Some(&sha));
            }
            *version = store.version_of(&full).ok().filter(|_| done);
            done
        };
        if let Some(Own { who, copy: Some((name, version)) }) = &mut kept.own
            && !write(&join(&who.name, name), version)
        {
            return false;
        }
        let done = write(&join(&kept.folder, &kept.name), &mut kept.version);
        if done {
            self.kept = Some(kept);
        }
        done
    }

    /// Whether `who` may open the file but not its folder `folder`, so not a copy there. When that can't be read: no.
    fn needs_own(&self, who: &Account, folder: &str) -> bool {
        let store = &self.app.store;
        if !(self.app.auth && store.spaces && who.still_there(store)) {
            return false;
        }
        let failed = failed_reads::count_here_but_locks();
        let users = crate::auth::users(store);
        let Some(user) = users.iter().find(|u| u.username == who.name) else { return false };
        let access = Access::new(store, true, Some(user));
        access.file_role(&self.file) > Role::None && access.folder_role(folder) == Role::None && failed == failed_reads::count_here_but_locks()
    }

    /// Under the store lock, after a copy was written in the file's `folder`: another one, in their own files, for who
    /// typed last and may not open that folder. Without it nothing is lost: the first one is there.
    pub(super) fn own_copy(&self, wb: &Workbook, folder: &str, wanted: &str) -> Option<Own> {
        let who = self.last_editor.clone().filter(|who| self.needs_own(who, folder))?;
        let copy = self.app.store.own_top(&who.name).and_then(|top| self.write_copy(wb, &top, wanted).ok());
        if copy.is_none() {
            crate::log::note(&self.app.store, &format!("no copy could be made in the own files of {}", who.name));
        }
        Some(Own { who, copy })
    }
}
