//! Card 682: reading the file of a room. What is on the disk is read and opened first; only when that worked it takes
//! the place of what the room has. A file that can't be opened is never written over by the older one on screen: the
//! typing goes into a copy, and the room is there to view only until a version that opens is on the disk.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gridcraft_engine::Session;
use starsheets_sync::{self as sync, ToClient};

use super::replaced::{How, Now};
use super::{DISK_CHECK, Made, Moves, Room, points, taken, text};

/// Why a change that was already on its way is refused. The page names the cells and what was typed below it.
pub(super) const NOT_NOW: &str = "The file on the server can't be opened now, so nothing can be changed here.";

/// A file that can't be read, or is another one that doesn't open at each look, gets this long: a share that comes
/// back, a program still writing.
#[cfg(not(test))]
const PATIENCE: Duration = Duration::from_secs(30);
#[cfg(test)]
const PATIENCE: Duration = Duration::from_secs(3);

/// The file as it was read, opened.
pub(super) struct Fresh {
    session: Session,
    version: String,
    written: Option<std::time::SystemTime>,
    sha: String,
    marks: taken::Marks,
}

/// Why there is none.
pub(super) enum NotRead {
    /// It couldn't be read, which says nothing about what is in it.
    Away(String),
    /// This version can't be opened.
    Unreadable { version: String, why: String },
}

impl NotRead {
    pub fn why(self) -> String {
        match self {
            NotRead::Away(why) | NotRead::Unreadable { why, .. } => why,
        }
    }
}

/// The file on the disk is another one than the room has, and could not be opened. Nothing is written into it.
pub(super) struct Unread {
    /// The version that doesn't open; None: it couldn't be read.
    version: Option<String>,
    /// Since when this version is there, and since when no look worked.
    seen: Instant,
    since: Instant,
    /// What everybody was told: from then on the room is there to view only.
    told: Option<(How, Now)>,
    /// The tabs that joined since and read it too.
    joined: Vec<String>,
}

impl Unread {
    /// Whether to wait no longer for a better one. What came through Starbase is whole; another program may still be writing.
    fn sure(&self, how: How, now: Instant) -> bool {
        let same = now.saturating_duration_since(self.seen) >= DISK_CHECK;
        (self.version.is_some() && (how != How::Outside || same)) || now.saturating_duration_since(self.since) >= PATIENCE
    }
}

/// Test hook: files whose contents can't be read, though they are there (a share that dropped; the tests run as root).
#[cfg(test)]
pub(crate) static READ_FAILS: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

fn read(full: &std::path::Path) -> std::io::Result<Vec<u8>> {
    #[cfg(test)]
    if READ_FAILS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p == full) {
        return Err(std::io::Error::other("test: no answer from the share"));
    }
    std::fs::read(full)
}

impl Room {
    pub(super) fn open(&mut self) -> Result<(), String> {
        let fresh = self.read_disk().map_err(NotRead::why)?;
        self.take_over(fresh);
        Ok(())
    }

    /// Reads and opens what is on the disk. Nothing the room has changes.
    fn read_disk(&mut self) -> Result<Fresh, NotRead> {
        let (path, bytes, version, written) = {
            let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut hold = super::counted::Hold::new(&self.app);
            let found = self.app.store.path_of(&self.file).map_err(|e| NotRead::Away(format!("Can't read the file list: {e}")))?;
            let path = found.ok_or_else(|| NotRead::Away("This file isn't on the server any more.".into()))?;
            let full = self.app.store.full(&path);
            if self.path.as_ref() != Some(&path) {
                hold.changed();
            }
            self.path = Some(path.clone());
            self.seen_at(&path);
            // Excel doesn't know our lock: the version is that of the bytes, or an older one.
            let (bytes, version) = crate::store::read_steady(|| Ok(self.app.store.version_of(&full)?), || Ok(read(&full)?))
                .map_err(|e| NotRead::Away(format!("Can't read the file: {}", e.msg)))?;
            self.on_disk(Some(&version), &mut hold);
            // After the bytes: replaced in between, it is too new rather than too old.
            let written = std::fs::metadata(&full).and_then(|m| m.modified()).ok();
            (path, bytes, version, written)
        };
        let region = crate::text_region::of_file(&self.app.store, &self.file, &path)
            .map_err(|e| NotRead::Away(format!("Can't read how the dates in this file are written: {e}")))?;
        let mut session = match crate::text_region::open(&crate::store::base_of(&path), &bytes, &region) {
            Ok(session) => session,
            Err(e) => return Err(NotRead::Unreadable { version, why: format!("Can't open the file: {e}") }),
        };
        // StarSheets' section of the file: Google Sheets' Clip back onto the cells, and the
        // imports the file last showed (the room may have closed since; nothing is fetched).
        let taken = session.active_mut().and_then(|d| sync::taken::take(Arc::make_mut(&mut d.wb)));
        sync::from_host_recalc(&mut session);
        Ok(Fresh { session, version, written, sha: points::hash(&bytes), marks: taken::Marks::of(taken, written) })
    }

    /// The room has this file from here on.
    fn take_over(&mut self, fresh: Fresh) {
        self.disk = Some(fresh.version);
        self.disk_checked = Instant::now();
        self.unread = None;
        // Not "now": a file nobody has changed since last week was saved last week (card 640). Whoever
        // changed it here before that is named only if the file is still as they left it.
        let written = fresh.written.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        self.saved_at = written.map_or_else(|| super::now() as i64, |d| d.as_secs() as i64);
        self.last_edit = None;
        self.read_sha = fresh.sha;
        self.marks = fresh.marks;
        self.session = fresh.session;
        self.file_several = self.wb().is_some_and(|wb| wb.sheets.len() > 1);
        self.several = self.file_several;
        self.kept = None;
        self.pristine_seq = Some(self.seq);
    }

    /// Reads the file again and gives every tab the new state (history starts again). On an error
    /// everything is as it was.
    pub(super) fn reload(&mut self) -> Result<(), NotRead> {
        let fresh = self.read_disk()?;
        self.show(fresh);
        Ok(())
    }

    fn show(&mut self, fresh: Fresh) {
        let (was_cut, was_unread) = (self.is_cut(), self.cannot_open());
        self.take_over(fresh);
        self.history.clear();
        self.undone.clear();
        self.dirty_since = None;
        self.told = None;
        self.save_failed_at = None;
        self.revision(String::new(), String::new(), Made::Server, Moves::Cells);
        self.pristine_seq = Some(self.seq);
        self.note_opened();
        let (workbook, spills) = self.snapshot();
        self.all(&ToClient::Reset { seq: self.seq, workbook, spills });
        // Nothing is unsaved now: neither "Saving" nor an earlier "Not saved" may stay.
        self.all(&ToClient::Saved { at: self.saved_at });
        // Who may type depends on the file as well (card 668): looked at again at once.
        if was_cut != self.is_cut() {
            self.recheck();
        }
        if was_unread {
            self.refresh_imports(None); // none were taken meanwhile
        }
    }

    /// Whether the room is there to view only because the file on the disk can't be opened.
    pub(super) fn cannot_open(&self) -> bool {
        self.unread.as_ref().is_some_and(|u| u.told.is_some())
    }

    /// Someone may have changed the file outside this room (in Excel, over a file share, or by restoring or
    /// uploading a version: `replaced::How`). If so, their version wins the file: changes made here that
    /// weren't saved yet go into a copy next to it, and every tab is shown the file as it is on disk now.
    /// Nothing is written over.
    pub(super) fn check_disk(&mut self) {
        self.disk_checked = Instant::now();
        self.look_now = false;
        self.check_place();
        // Not there: `check_place` looked, and looking again would list the whole folder tree.
        let Some(on_disk) = self.path.is_some().then(|| self.disk_now()).flatten() else { return };
        let same = self.disk.as_ref() == Some(&on_disk);
        match &self.unread {
            None if same => return,
            // Whole again before anybody was told.
            Some(u) if same && u.told.is_none() => {
                self.unread = None;
                return;
            }
            // Nothing new to try.
            Some(u) if u.told.is_some() && u.version.as_ref() == Some(&on_disk) => return,
            _ => {}
        }
        // While the copy keeps failing, don't serialise the whole workbook under the global lock
        // at every check: wait longer after each failure.
        if self.dirty_since.is_some() && self.copy_failed_at.is_some_and(|t| !super::copy_retry_due(self.copy_fails, t.elapsed())) {
            return;
        }
        let fresh = match self.read_disk() {
            Ok(fresh) => fresh,
            Err(NotRead::Away(_)) => return self.not_read(None, &on_disk),
            Err(NotRead::Unreadable { version, .. }) => return self.not_read(Some(version.clone()), &version),
        };
        // Of the file that was read: another one may have come since the look above.
        let how = self.app.rooms.replacements.how(&self.file, Some(&fresh.version));
        let Ok(kept) = self.keep_typing(how) else { return };
        let kept = kept.or(self.kept.take());
        self.show(fresh);
        self.tell(how, Now::Opened, kept.as_ref());
    }

    /// The other file on the disk could not be opened (`version`), or not be read at all (None; `on_disk` is there).
    fn not_read(&mut self, version: Option<String>, on_disk: &str) {
        let how = self.app.rooms.replacements.how(&self.file, Some(on_disk));
        let now = if version.is_some() { Now::Unreadable } else { Now::Away };
        let at = self.disk_checked;
        // Told already, and now this version can't even be read: nothing new for anybody.
        if version.is_none() && self.cannot_open() {
            return;
        }
        let mut unread = self.unread.take().unwrap_or(Unread { version: version.clone(), seen: at, since: at, told: None, joined: Vec::new() });
        if unread.version != version {
            (unread.version, unread.seen) = (version, at);
        }
        let sure = unread.sure(how, at);
        let told = unread.told;
        self.unread = Some(unread);
        // Told already: again only for another reason, or to whoever puts another such file there.
        let news = told.is_none_or(|(_, was)| was != now || how != How::Outside);
        if !news || (told.is_none() && !sure) {
            return;
        }
        let Ok(kept) = self.keep_typing(how) else { return };
        if let Some(unread) = &mut self.unread {
            unread.told = Some((how, now));
        }
        // "Saved", below, takes the note away that names a copy that followed.
        self.tell(how, now, kept.as_ref().or(self.kept.as_ref()));
        if told.is_none() {
            // What was unsaved is in the copy, and nobody types from here on.
            self.all(&ToClient::Saved { at: self.saved_at });
            self.recheck();
        }
    }

    /// Puts changes made here that weren't saved yet into a copy, if there are any. The copy couldn't be written: the
    /// changes are NOT dropped. Nothing is reloaded, every tab keeps what it shows, and the copy is tried again on the
    /// next check (the folder may be writable again). Told once per reason, not at every check.
    fn keep_typing(&mut self, how: How) -> Result<Option<super::away::Kept>, ()> {
        let kept = match self.wb().filter(|_| self.dirty_since.is_some()).map(|wb| self.keep_copy(&wb)).transpose() {
            Ok(kept) => kept,
            Err(super::Why { said, detail }) => {
                let what = how.said();
                self.save_failed_at = Some(Instant::now());
                self.copy_fails = self.copy_fails.saturating_add(1);
                self.copy_failed_at = Some(Instant::now());
                if self.copy_told.as_ref() != Some(&said) {
                    crate::log::note(
                        &self.app.store,
                        &format!(
                            "{}: {what}; unsaved changes could NOT be kept ({detail}) and are still open",
                            self.path.clone().unwrap_or_default()
                        ),
                    );
                    self.all_each(|c| ToClient::Message {
                        text: format!(
                            "{what}. Your changes couldn't be saved as a copy: {}. They're still here; use File > Download to keep them.",
                            self.not_saved_for(c.user.as_ref(), &said)
                        ),
                    });
                    self.copy_told = Some(said);
                }
                return Err(());
            }
        };
        self.copy_told = None;
        self.copy_fails = 0;
        self.copy_failed_at = None;
        self.dirty_since = None;
        if let Some(kept) = &kept {
            self.owe(how.said(), kept);
        }
        Ok(kept)
    }

    fn tell(&self, how: How, now: Now, kept: Option<&super::away::Kept>) {
        let kept_in =
            kept.map_or("nothing was unsaved".into(), |kept| format!("unsaved changes kept in {}", crate::store::join(&kept.folder, &kept.name)));
        let opened = match now {
            Now::Opened => "",
            Now::Unreadable => " and can't be opened",
            Now::Away => " and can't be read",
        };
        crate::log::note(&self.app.store, &format!("{}: {}{opened}; {kept_in}", self.path.clone().unwrap_or_default(), how.said()));
        for c in self.clients.values() {
            let user = c.user.as_ref();
            if let Some(said) = how.told(now, kept.map(|kept| kept.said_to(user)).as_deref()) {
                c.out.send(text(&ToClient::Message { text: crate::hidepath::shown_text(&self.app.store, user, &said) }));
            }
        }
    }

    /// `client` joined while the file can't be opened: told why it may only view, once in each tab.
    pub(super) fn tell_unread(&mut self, client: &str) {
        let Some(unread) = &mut self.unread else { return };
        let (Some((how, now)), Some(c)) = (unread.told, self.clients.get(client)) else { return };
        if let Some(mark) = &c.mark {
            if unread.joined.contains(mark) {
                return;
            }
            unread.joined.push(mark.clone());
        }
        if let Some(said) = how.told(now, None) {
            c.out.send(text(&ToClient::Message { text: said }));
        }
    }
}

#[cfg(test)]
#[path = "live_disk_tests.rs"]
mod tests;
