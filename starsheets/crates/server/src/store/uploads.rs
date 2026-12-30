//! Card 193 S1: uploads in pieces that carry on after a break.
//!
//! `POST api/files/uploads?folder&name&size&key[&as_is=1]` starts one (or, with a `key` the same
//! person used before, finds it again) and answers `{upload, offset, size}`.
//! `PUT api/files/uploads/ID?offset=N` adds the next piece; a piece at the wrong place is refused
//! with 409 and the right `offset`, a piece sent twice changes nothing. The last piece puts the
//! file in place and gives it its id (one journal line, card 276), answering like `POST api/files`.
//! With `once=<token>` a start whose file is already in place (the last answer was lost) answers
//! as that last piece did, with the file's `id` (card 701, once.rs).
//! A piece's bytes are written before the store lock is taken (card 693, ahead.rs); all else is judged
//! and written down under it.
//! `GET` tells how far it got; `DELETE` gives it up. `GET api/files/uploads` lists the person's
//! own unfinished ones (card 193 S4: "n uploads waiting to resume" after a page reload).
//!
//! Safety of the person's data:
//! - The bytes so far live in a hidden `.<upload>.part.tmp` beside the target (listings skip
//!   dot-names, backups skip `*.tmp`); a record in `.starsheets/uploads/<upload>.json` says whose
//!   it is, where it goes and how many bytes are safely on disk (written after each fsync).
//! - The finished file appears under its real name in one step (a hard link, which never replaces
//!   an existing file), so a crash leaves either nothing under that name or the whole file.
//! - Only the person who started an upload can see, add to or give it up (others get 404, the
//!   same answer as for an upload that doesn't exist).
//! - Uploads untouched for [`STALE_AFTER`] are deleted ([`Store::sweep_upload_records`], at start
//!   and daily), only by the names this module made; part files no upload points at any more (a
//!   folder moved mid-upload) go a day later ([`Store::sweep_orphan_parts`]).

use super::*;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::os::unix::fs::MetadataExt as _;

/// The largest file one upload may be. NOT DECIDED YET (card 193 Q5: hard refusal above 20 GB?
/// every file type?): 20 GB as approved on the card, one constant to change.
pub const MAX_UPLOAD_BYTES: u64 = 20 * 1000 * 1000 * 1000;
/// Whether unfinished uploads count in "Storage used". NOT DECIDED YET (card 193 Q6): off = as
/// today (hidden files were never counted).
pub const PARTS_COUNT_IN_STORAGE: bool = false;
/// An upload nobody added to for this long is deleted with its bytes.
pub const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
/// Unfinished uploads one person may have at once.
pub const MAX_OPEN_PER_PERSON: usize = 50;
/// Longest key a client may name an upload by (it holds the folder and the name: a deep folder
/// with long names, and a letter can be four bytes).
const MAX_KEY: usize = 5000;
/// Card 193 S4 review: how much of the bytes already received a new sender must send again (the
/// first, the middle and the last piece before the offset) before it may add to a part.
pub const CHECK_LEN: u64 = 1024 * 1024;
/// A part a tab is writing is that tab's while it wrote within this long: another tab waits (423).
pub const TAB_LEASE_SECS: u64 = 120;

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The ranges (offset, length) of `have` received bytes a new sender must match: the first, the
/// middle and the last [`CHECK_LEN`] (chosen here, never by the client).
fn check_ranges(have: u64) -> Vec<[u64; 2]> {
    if have == 0 {
        return Vec::new();
    }
    let len = CHECK_LEN.min(have);
    let mid = (have / 2).saturating_sub(len / 2).min(have - len);
    let mut out = vec![[0, len], [mid, len], [have - len, len]];
    out.dedup();
    out
}

#[cfg(test)]
thread_local! {
    /// Tests: the step at which a simulated crash stops the finish ("placed", "journal").
    pub(super) static CRASH_AT: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
    /// Tests: act as a disk without hard links (the rename way of putting a file in place).
    pub(super) static NO_HARD_LINKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Tests: the part file goes missing just before the hard link (review 2 R4).
    pub(super) static PART_GONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Tests: the free bytes the disk reports.
    pub(super) static FREE_BYTES: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

fn hard_link(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(test)]
    if PART_GONE.with(|c| c.get()) {
        let _ = fs::remove_file(from);
    }
    #[cfg(test)]
    if NO_HARD_LINKS.with(|c| c.get()) {
        return Err(io::Error::other("no hard links here (test)"));
    }
    fs::hard_link(from, to)
}

fn disk_free(path: &Path) -> Option<u64> {
    #[cfg(test)]
    if let Some(f) = FREE_BYTES.with(|c| c.get()) {
        return Some(f);
    }
    free_bytes(path)
}

fn crash_point(_step: &'static str) -> io::Result<()> {
    #[cfg(test)]
    if CRASH_AT.with(|c| c.get()) == _step {
        return Err(io::Error::other(format!("simulated crash at {_step}")));
    }
    Ok(())
}

/// An upload's record ([`Store::upload_record`]).
#[derive(Clone, Debug)]
pub(super) struct Upload {
    pub id: String,
    who: String,
    key: String,
    pub folder: String,
    name: String,
    as_is: bool,
    size: u64,
    /// Bytes fsynced into the part file.
    done: u64,
    /// The file's place once it was put there (a retry after a crash finds it again).
    placed: Option<String>,
    /// How it was put there: "link" or "rename" (a disk without hard links).
    how: String,
    /// The tab (page) sending it: only that tab adds pieces (card 193 S4 review, two tabs).
    tab: String,
    /// When that tab last started or added to it (unix seconds; the lease, [`TAB_LEASE_SECS`]).
    seen: u64,
    /// Ranges of the bytes received that the tab must send again and match before adding more.
    checks: Vec<[u64; 2]>,
    /// Card 701: the `once` token of the start that is sending it now (store/once.rs).
    once: String,
}

impl Upload {
    fn json(&self) -> Value {
        json!({"who": self.who, "key": self.key, "folder": self.folder, "name": self.name, "as_is": self.as_is,
               "size": self.size, "done": self.done, "placed": self.placed, "how": self.how,
               "tab": self.tab, "seen": self.seen, "checks": self.checks, "once": self.once})
    }
    /// What its start asked for, as store/once.rs keeps it.
    fn asked(&self) -> once::Asked {
        once::Asked { token: self.once.clone(), route: "uploads", folder: self.folder.clone(), name: self.name.clone(), size: self.size }
    }
    fn parse(id: &str, v: &Value) -> Option<Upload> {
        Some(Upload {
            id: id.to_string(),
            who: v["who"].as_str()?.to_string(),
            key: v["key"].as_str().unwrap_or("").to_string(),
            folder: v["folder"].as_str()?.to_string(),
            name: v["name"].as_str()?.to_string(),
            as_is: v["as_is"].as_bool().unwrap_or(false),
            size: v["size"].as_u64()?,
            done: v["done"].as_u64().unwrap_or(0),
            placed: v["placed"].as_str().map(str::to_string),
            how: v["how"].as_str().unwrap_or("").to_string(),
            tab: v["tab"].as_str().unwrap_or("").to_string(),
            seen: v["seen"].as_u64().unwrap_or(0),
            checks: serde_json::from_value(v["checks"].clone()).unwrap_or_default(),
            once: v["once"].as_str().unwrap_or("").to_string(),
        })
    }
}

/// Another tab has written to this part within [`TAB_LEASE_SECS`].
fn held_by_other(u: &Upload, tab: &str) -> bool {
    u.tab != tab && now_secs() < u.seen.saturating_add(TAB_LEASE_SECS)
}

fn busy_tab() -> Bad {
    Bad::new(423, "this file is being sent from another tab")
}

/// An upload id: 32 hex digits, nothing else (never a path).
fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::symlink_metadata(a), fs::symlink_metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

fn gone() -> Bad {
    Bad::new(404, "no such upload")
}

impl Store {
    fn uploads_dir(&self) -> PathBuf {
        self.meta().join("uploads")
    }

    fn upload_path(&self, id: &str) -> PathBuf {
        self.uploads_dir().join(format!("{id}.json"))
    }

    /// The hidden file holding an upload's bytes so far, beside where it will go.
    fn part_path(&self, u: &Upload) -> PathBuf {
        self.full(&u.folder).join(format!(".{}.part.tmp", u.id))
    }

    pub(super) fn upload_record(&self, id: &str) -> Option<Upload> {
        if !valid_id(id) {
            return None;
        }
        let v: Value = serde_json::from_slice(&fs::read(self.upload_path(id)).ok()?).ok()?;
        Upload::parse(id, &v)
    }

    /// The folder an upload goes into (the access check before adding to it), None if there is
    /// no such upload.
    pub fn upload_folder(&self, id: &str) -> Option<String> {
        self.upload_record(id).map(|u| u.folder)
    }

    /// Writes the record whole (beside it, fsynced, renamed over), which also marks it as touched.
    fn save_upload(&self, u: &Upload) -> io::Result<()> {
        let dir = self.uploads_dir();
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!(".{}.{}.tmp", u.id, random_hex(4)));
        let written = (|| {
            let mut f = fs::File::options().write(true).create_new(true).open(&tmp)?;
            f.write_all(&serde_json::to_vec(&u.json()).unwrap_or_default())?;
            f.sync_all()?;
            fs::rename(&tmp, self.upload_path(&u.id))
        })();
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        sync_dir(&dir);
        written
    }

    /// Removes an upload: its bytes first, then its record (a crash between leaves a record the
    /// sweep removes; never bytes without a record).
    fn drop_upload(&self, u: &Upload) {
        if self.no_links(&u.folder) {
            let _ = fs::remove_file(self.part_path(u));
        }
        let _ = fs::remove_file(self.upload_path(&u.id));
    }

    /// Whether an unfinished upload is `who`'s (kept_by_name.rs). A record that can't be read is an
    /// error, never "nobody's".
    pub(crate) fn uploads_left(&self, who: &str) -> io::Result<Option<String>> {
        let unread = |e: String| io::Error::other(format!("an unfinished upload in .starsheets/uploads can't be read ({e})"));
        let rd = match fs::read_dir(self.uploads_dir()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            rd => rd.map_err(|e| unread(e.to_string()))?,
        };
        for e in rd {
            let path = e.map_err(|e| unread(e.to_string()))?.path();
            if path.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let bytes = match fs::read(&path) {
                // It ended just now.
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                r => r.map_err(|e| unread(e.to_string()))?,
            };
            let rec: Value = serde_json::from_slice(&bytes).map_err(|e| unread(e.to_string()))?;
            if rec["who"] == *who {
                return Ok(Some(format!("an unfinished upload of {who} in .starsheets/uploads (it is cleaned up after a day)")));
            }
        }
        Ok(None)
    }

    fn all_uploads(&self) -> Vec<(Upload, std::time::SystemTime)> {
        let Ok(rd) = fs::read_dir(self.uploads_dir()) else { return Vec::new() };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(id) = name.strip_suffix(".json") else { continue };
            let (Some(u), Ok(m)) = (self.upload_record(id), e.metadata()) else { continue };
            out.push((u, m.modified().unwrap_or(std::time::UNIX_EPOCH)));
        }
        out
    }

    /// Both sweeps below (tests; the server runs the record sweep under the store lock and the
    /// walk without it).
    #[cfg(test)]
    pub fn sweep_uploads(&self) -> usize {
        let n = self.sweep_upload_records();
        self.sweep_orphan_parts();
        n
    }

    /// Deletes uploads untouched for [`STALE_AFTER`] (their part files, then their records), and
    /// record copies a crash left half-written. Only names this module made are touched.
    pub fn sweep_upload_records(&self) -> usize {
        let now = std::time::SystemTime::now();
        let old = |t: std::time::SystemTime| now.duration_since(t).is_ok_and(|d| d > STALE_AFTER);
        let mut n = 0;
        for (u, touched) in self.all_uploads() {
            if old(touched) {
                self.drop_upload(&u);
                n += 1;
            }
        }
        // Left-over record copies (".<id>.<hex>.tmp") and records that no longer read.
        if let Ok(rd) = fs::read_dir(self.uploads_dir()) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let unreadable = name.strip_suffix(".json").is_some_and(|id| valid_id(id) && self.upload_record(id).is_none());
                let stray = name.starts_with('.') && name.ends_with(".tmp");
                if (unreadable || stray) && e.metadata().and_then(|m| m.modified()).is_ok_and(old) {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        n
    }

    /// Review 1 L6: part files no record points at any more (their folder was moved or put in the
    /// Bin mid-upload), untouched for [`STALE_AFTER`]. Walks the whole store (daily, without the
    /// store lock: it only ever removes `.<32 hex>.part.tmp` files no upload uses). Answers how
    /// many went.
    pub fn sweep_orphan_parts(&self) -> usize {
        let now = std::time::SystemTime::now();
        let mut n = 0;
        let mut todo = vec![(self.root.clone(), 0usize)];
        let meta = self.meta();
        while let Some((dir, depth)) = todo.pop() {
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let Ok(t) = e.file_type() else { continue };
                let path = e.path();
                if t.is_dir() {
                    // Other shares (mounted at <account>/starbase-mounts) are not walked daily:
                    // parts there are swept through their records.
                    let share = depth == 1 && e.file_name() == crate::mounts::DIRECTORY;
                    // Notes' own store (card 311) is never walked: it holds no upload parts.
                    let notes = crate::notes::is_notes_dir(&e.file_name());
                    if depth < 64 && path != meta && !share && !notes {
                        todo.push((path, depth + 1));
                    }
                    continue;
                }
                let name = e.file_name().to_string_lossy().to_string();
                let Some(id) = name.strip_prefix('.').and_then(|x| x.strip_suffix(".part.tmp")).filter(|id| valid_id(id)) else { continue };
                if !t.is_file() || self.upload_record(id).is_some_and(|u| same_file(&self.part_path(&u), &path)) {
                    continue;
                }
                let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).is_ok_and(|d| d > STALE_AFTER));
                if old && fs::remove_file(&path).is_ok() {
                    n += 1;
                }
            }
        }
        n
    }

    /// Review 1 M3: bytes the unfinished uploads on the same disk as `dir` still need, leaving
    /// out `except`.
    fn bytes_still_coming(&self, dir: &Path, except: &str) -> u64 {
        let Ok(dev) = fs::metadata(dir).map(|m| m.dev()) else { return 0 };
        self.all_uploads()
            .into_iter()
            .map(|(u, _)| u)
            .filter(|u| u.id != except && u.placed.is_none())
            .filter(|u| fs::metadata(self.full(&u.folder)).is_ok_and(|m| m.dev() == dev))
            .map(|u| u.size.saturating_sub(u.done))
            .sum()
    }

    /// 507 unless the disk holding `dir` has room for `more` bytes beside what the other open
    /// uploads still need.
    fn room_for(&self, dir: &Path, more: u64, except: &str) -> R<()> {
        if disk_free(dir).is_some_and(|free| free < more.saturating_add(self.bytes_still_coming(dir, except))) {
            return Err(Bad::new(507, "not enough space on the server"));
        }
        Ok(())
    }

    /// Card 303 S3: an unfinished upload goes into `space` (a shared drive being left or deleted).
    pub(crate) fn uploads_into(&self, space: &str) -> bool {
        self.all_uploads().iter().any(|(u, _)| space_of(&u.folder) == space)
    }

    /// Bytes held by unfinished uploads into `space` (all of them with spaces off).
    pub fn open_upload_bytes(&self, space: &str) -> u64 {
        self.all_uploads()
            .into_iter()
            .filter(|(u, _)| !self.spaces || space_of(&u.folder) == space)
            .filter_map(|(u, _)| fs::metadata(self.part_path(&u)).ok())
            .map(|m| m.len())
            .sum()
    }

    /// `api/files/uploads[/ID]` (see the module notes). `by.who` comes from the sign-in
    /// ([`Caller`]), never from the request.
    pub(super) fn route_uploads(&self, asked: Asked, index: &mut Index) -> R<Reply> {
        let Asked { method, p, q, by, body, ahead } = asked;
        let who = by.who.as_str();
        let tab = qs(q, "tab").unwrap_or("");
        match (p.len(), method) {
            (2, "POST") => self.start_upload(who, tab, q),
            // Card 193 S4: this person's unfinished uploads (after a page reload the app shows
            // "n uploads waiting to resume" and can cancel them). Only their own.
            (2, "GET") => {
                let mut list: Vec<Value> = Vec::new();
                let view = crate::driveview::DriveView::of(self, who);
                for (u, _) in self.all_uploads() {
                    // Card 314: a part another open tab sent to within the lease is that tab's live
                    // upload, not one waiting to resume: leave it out (the same rule as `busy_tab`;
                    // it shows once the lease has lapsed).
                    if held_by_other(&u, tab) {
                        continue;
                    }
                    if u.who != who || u.placed.is_some() {
                        continue;
                    }
                    // The fsynced count (read only: nothing is made or cut here).
                    // Card 407: the person was taken out of the drive it goes to: still listed (it is
                    // theirs and holds space), but its folder (the key starts with it) is not named.
                    let (key, folder) = if view.hides(&u.folder) { ("", "") } else { (u.key.as_str(), u.folder.as_str()) };
                    list.push(json!({"upload": u.id, "key": key, "folder": folder, "name": u.name, "size": u.size, "offset": u.done}));
                }
                ok(json!({ "uploads": list }))
            }
            (3, m) => {
                let u = self.upload_record(&p[2]).filter(|u| u.who == who).ok_or_else(gone)?;
                match m {
                    "GET" => {
                        let (_, have) = self.open_part(&u)?;
                        ok(json!({"upload": u.id, "offset": have, "size": u.size}))
                    }
                    "PUT" => self.add_piece(u, tab, q, (body, ahead), index),
                    "DELETE" if held_by_other(&u, tab) => Err(busy_tab()),
                    "DELETE" => {
                        self.drop_upload(&u);
                        ok(json!({"upload": u.id, "deleted": true}))
                    }
                    _ => Err(Bad::new(405, "not allowed")),
                }
            }
            _ => Err(Bad::new(404, "not found")),
        }
    }

    fn start_upload(&self, who: &str, tab: &str, q: &HashMap<String, String>) -> R<Reply> {
        self.sweep_upload_records();
        let folder = rel(qs(q, "folder"))?;
        self.need_folder(&folder)?;
        self.not_busy_into(&folder)?;
        let size: u64 = qs(q, "size").and_then(|s| s.parse().ok()).ok_or_else(|| Bad::new(400, "size needed"))?;
        if size > MAX_UPLOAD_BYTES {
            return Err(Bad::new(413, "file too large"));
        }
        let key = qs(q, "key").unwrap_or("").to_string();
        if key.len() > MAX_KEY {
            return Err(Bad::new(400, "key too long"));
        }
        let name = clean_name(qs(q, "name"));
        let as_is = qs(q, "as_is") == Some("1");
        let once = once::token(q)?;
        // Card 701: that very upload is finished already, only its last answer got lost: here is
        // the file, and nothing is sent again.
        let asked = once::Asked { token: once.clone(), route: "uploads", folder: folder.clone(), name: name.clone(), size };
        if let Some(done) = self.answered_before(who, &asked) {
            return Ok(done);
        }
        let mine: Vec<Upload> = self.all_uploads().into_iter().map(|(u, _)| u).filter(|u| u.who == who).collect();
        let mut open = mine.len();
        // The same person's same key: carry on where it got to (a different file under that key
        // starts again).
        if !key.is_empty()
            && let Some(found) = mine.iter().find(|u| u.key == key)
        {
            let mut u = found.clone();
            // Card 193 S4 review: a part another tab is still writing is never added to (or
            // dropped) from here: this tab waits.
            if u.placed.is_none() && held_by_other(&u, tab) {
                return Err(busy_tab());
            }
            let same = u.folder == folder && u.size == size && u.name == name;
            // Review 2 R2: its finish already put the file in place; the last piece sent again
            // completes it (never a second upload, never "film (2)").
            if same && u.placed.is_some() {
                if self.placement_holds(&u) {
                    (u.tab, u.seen, u.once) = (tab.to_string(), now_secs(), once);
                    self.save_upload(&u)?;
                    return ok(json!({"upload": u.id, "offset": size, "size": size}));
                }
                // The placement never happened (a crash between "claimed" and the link): the
                // name is forgotten (as `already_placed` does) and the bytes received are carried
                // on from below, instead of dropping a complete part and the client resending it
                // all (card 193 S1 review follow-up a, S4).
                u.placed = None;
                u.how.clear();
                self.save_upload(&u)?;
            }
            if same && u.placed.is_none() {
                match self.open_part(&u) {
                    Ok((_, have)) => {
                        // Every resume first proves the bytes there are this file's: it sends
                        // the ranges named here again, from another tab AND from the same one
                        // (two same-key files in one page; card 193 S4 data review 2, blocker 1).
                        // Nothing is ever appended to held bytes without this comparison.
                        u.checks = check_ranges(have);
                        (u.tab, u.seen, u.once) = (tab.to_string(), now_secs(), once);
                        self.save_upload(&u)?;
                        return ok(json!({"upload": u.id, "offset": have, "size": size, "check": u.checks}));
                    }
                    // Its bytes went missing: it starts again as a new upload.
                    Err(b) if b.code == 410 => {}
                    Err(b) => return Err(b),
                }
            }
            if u.placed.is_none() {
                self.drop_upload(&u);
                // Follow-up b: a dropped record no longer counts towards the limit.
                open -= 1;
            }
        }
        if open >= MAX_OPEN_PER_PERSON {
            return Err(Bad::new(429, "too many unfinished uploads"));
        }
        // Room on the disk for the whole file and what the other open uploads still need,
        // before anything is written.
        self.room_for(&self.full(&folder), size, "")?;
        let u = Upload {
            id: random_hex(16),
            who: who.to_string(),
            key,
            folder,
            name,
            as_is,
            size,
            done: 0,
            placed: None,
            how: String::new(),
            tab: tab.to_string(),
            seen: now_secs(),
            checks: Vec::new(),
            once,
        };
        // The record before the bytes: a part file always has a record the sweep can find.
        self.save_upload(&u)?;
        fs::File::options().write(true).create_new(true).open(self.part_path(&u))?;
        ok(json!({"upload": u.id, "offset": 0, "size": u.size, "check": []}))
    }

    /// The part file and how many of its bytes are safe (bytes past the last fsynced count are
    /// cut off: a crash mid-piece may have left anything there).
    fn open_part(&self, u: &Upload) -> R<(fs::File, u64)> {
        self.need_folder(&u.folder)?;
        let f = match fs::File::options().read(true).write(true).open(self.part_path(u)) {
            Ok(f) => f,
            // Made again only while nothing was received (a crash between record and part file);
            // bytes that went missing mid-upload are never carried on from an empty file.
            Err(e) if e.kind() == io::ErrorKind::NotFound && u.done == 0 => {
                fs::File::options().read(true).write(true).create_new(true).open(self.part_path(u))?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Bad::new(410, "the bytes received so far are gone: start the upload again")),
            Err(e) => return Err(e.into()),
        };
        let meta = f.metadata()?;
        // Card 193 S4 data review 3, item 1: a part with a second name may be a placed file under
        // that name (a crash between the hard link and the journal line, then the file moved or
        // renamed). It is never cut or written: this upload starts again under a new part (the
        // start drops only the `.part.tmp` name; the other name keeps its bytes).
        if meta.nlink() > 1 {
            return Err(Bad::new(410, "the bytes received so far are also a placed file: start the upload again"));
        }
        let len = meta.len();
        let have = u.done.min(len);
        if len != have {
            f.set_len(have)?;
        }
        Ok((f, have))
    }

    /// Writes a piece that goes right after the bytes counted, without the store lock (ahead.rs).
    /// Anything else (a range to check, a piece sent twice, an upload in doubt) is [`Self::add_piece`]'s.
    pub(super) fn piece_ahead(&self, id: &str, who: &str, q: &HashMap<String, String>, body: &[u8]) -> Option<ahead::Ahead> {
        let u = self.upload_record(id).filter(|u| u.who == who && u.tab == qs(q, "tab").unwrap_or(""))?;
        let end = u.done + body.len() as u64;
        let next = qs(q, "check") != Some("1") && qs(q, "offset")?.parse::<u64>() == Ok(u.done);
        if !next || end > u.size || u.placed.is_some() || !u.checks.is_empty() {
            return None;
        }
        self.not_busy_into(&u.folder).ok()?;
        let (mut f, have) = self.open_part(&u).ok()?;
        if have != u.done {
            return None;
        }
        self.room_for(&self.full(&u.folder), u.size - have, &u.id).ok()?;
        f.seek(SeekFrom::Start(have)).ok()?;
        f.write_all(body).and_then(|()| f.sync_data()).ok()?;
        Some(ahead::Ahead::piece(self.part_path(&u), f, have, end))
    }

    /// `ahead`: these very bytes, if they are in the part file already.
    fn add_piece(
        &self,
        mut u: Upload,
        tab: &str,
        q: &HashMap<String, String>,
        (body, ahead): (&[u8], Option<&ahead::Ahead>),
        index: &mut Index,
    ) -> R<Reply> {
        // Only the tab that started (claimed) it adds to it; another one starts again (and waits).
        if u.tab != tab {
            return Err(busy_tab());
        }
        self.not_busy_into(&u.folder)?;
        if let Some(r) = self.already_placed(&mut u, index)? {
            return Ok(r);
        }
        let offset: u64 = qs(q, "offset").and_then(|s| s.parse().ok()).ok_or_else(|| Bad::new(400, "offset needed"))?;
        let next = offset == u.done && u.checks.is_empty() && qs(q, "check") != Some("1");
        let written = next && ahead.is_some_and(|a| a.holds(&self.part_path(&u), offset, offset + body.len() as u64));
        let (mut f, have) = if written {
            self.need_folder(&u.folder)?;
            (fs::File::open(self.part_path(&u))?, u.done)
        } else {
            self.open_part(&u)?
        };
        if qs(q, "check") == Some("1") {
            return self.check_piece(u, offset, have, &mut f, body);
        }
        let wrong =
            |have: u64, why: &str| -> R<Reply> { Ok(Reply::Json(json!({"error": why, "upload": u.id, "offset": have, "size": u.size}), 409)) };
        // The ranges asked for come first: nothing is added to bytes not proved to be this file's.
        if !u.checks.is_empty() {
            return Ok(Reply::Json(
                json!({"error": "send the bytes asked for again first", "upload": u.id, "offset": have, "size": u.size, "check": u.checks}),
                409,
            ));
        }
        if offset > have {
            return wrong(have, "a piece is missing before this one");
        }
        let end = offset + body.len() as u64;
        if end > u.size {
            return Err(Bad::new(413, "more bytes than the size given"));
        }
        // A piece (or part of one) sent again must be what is already there.
        let overlap = (have - offset).min(body.len() as u64) as usize;
        if overlap > 0 {
            let mut there = vec![0; overlap];
            f.seek(SeekFrom::Start(offset))?;
            f.read_exact(&mut there)?;
            if there != body[..overlap] {
                return wrong(have, "this piece differs from the bytes already received");
            }
        }
        if overlap < body.len() {
            if !written {
                // Room for the rest of this file beside what the other open uploads still need.
                self.room_for(&self.full(&u.folder), u.size - have, &u.id)?;
                f.seek(SeekFrom::Start(have))?;
                f.write_all(&body[overlap..])?;
                f.sync_data()?;
            }
            u.done = end;
            u.seen = now_secs();
            self.save_upload(&u)?;
        } else if have < u.size {
            return ok(json!({"upload": u.id, "offset": have, "size": u.size}));
        } else {
            u.done = have;
        }
        drop(f);
        if u.done < u.size {
            return ok(json!({"upload": u.id, "offset": u.done, "size": u.size}));
        }
        self.finish_upload(u, index)
    }

    /// A range of the bytes already received, sent again by a new sender: it must be exactly the
    /// next range this server asked for, and match the part byte for byte. Any difference: the
    /// part is another file's, so it is deleted here and the file starts again from 0.
    fn check_piece(&self, mut u: Upload, offset: u64, have: u64, f: &mut fs::File, body: &[u8]) -> R<Reply> {
        let Some(&[at, len]) = u.checks.first() else { return Err(Bad::new(400, "nothing to check")) };
        if offset != at || body.len() as u64 != len || at + len > have {
            return Err(Bad::new(400, "not the range asked for"));
        }
        let mut there = vec![0; body.len()];
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut there)?;
        if there != body {
            self.drop_upload(&u);
            return Ok(Reply::Json(
                json!({"error": "the bytes received so far are from a different file", "upload": u.id, "offset": 0, "size": u.size, "restart": true}),
                409,
            ));
        }
        u.checks.remove(0);
        u.seen = now_secs();
        self.save_upload(&u)?;
        ok(json!({"upload": u.id, "offset": have, "size": u.size, "check": u.checks}))
    }

    /// Does the placement the record wrote down still hold (or, for a rename, can it still be
    /// finished)? Changes nothing.
    fn placement_holds(&self, u: &Upload) -> bool {
        let Some(path) = u.placed.as_ref() else { return false };
        let (full, part) = (self.full(path), self.part_path(u));
        match fs::symlink_metadata(&part) {
            Ok(pm) => match u.how.as_str() {
                // The link was made iff the name is the part file itself.
                "link" => same_file(&full, &part),
                // The claimed name is still the empty file it made and the bytes are all there.
                "rename" => {
                    let empty = fs::symlink_metadata(&full).is_ok_and(|m| m.is_file() && m.len() == 0);
                    empty && pm.is_file() && pm.len() == u.size && u.done == u.size
                }
                _ => false,
            },
            // The bytes already moved (rename) or the part was let go after the link.
            Err(_) => fs::symlink_metadata(&full).is_ok_and(|m| m.is_file() && m.len() == u.size),
        }
    }

    /// A retry after a crash in the finish: the file it already put in place, if any. If the
    /// name it wrote down doesn't hold its bytes, that name is forgotten and the finish runs
    /// again under a free name (never over what is there).
    fn already_placed(&self, u: &mut Upload, index: &mut Index) -> R<Option<Reply>> {
        let Some(path) = u.placed.clone() else { return Ok(None) };
        let placed = self.placement_holds(u);
        if placed && u.how == "rename" && fs::symlink_metadata(self.part_path(u)).is_ok() {
            fs::rename(self.part_path(u), self.full(&path))?;
            sync_dir(&self.full(&u.folder));
        }
        if !placed {
            u.placed = None;
            u.how.clear();
            // Saved: a later start with the same key must not see the dead placement.
            self.save_upload(u)?;
            return Ok(None);
        }
        self.register_upload(u, path, index).map(Some)
    }

    /// The last piece is in: the file goes in place under a free name, never over another file.
    /// Where it goes is written down before it goes there (a retry after a crash finds it).
    fn finish_upload(&self, mut u: Upload, index: &mut Index) -> R<Reply> {
        let part = self.part_path(&u);
        self.need_folder(&u.folder)?;
        crash_point("finish")?;
        let cleaned = Some(u.name.as_str());
        let (stem, ext) = if u.as_is { split_existing(&clean_name(cleaned)) } else { split_name(&clean_name(cleaned)) };
        let dir = self.full(&u.folder);
        let mut linked = None;
        for n in 1..10000 {
            let name = numbered(&stem, n, &ext);
            let target = dir.join(&name);
            // A left-over sidecar would be taken for this picture's edits (as claim_name).
            if fs::symlink_metadata(sidecar_of(&target)).is_ok() {
                continue;
            }
            let path = join(&u.folder, &name);
            match probe(self.lstat(&path)) {
                Probe::Absent => {}
                Probe::Present(_) => continue,
                Probe::Unknown(e) => return Err(e.into()),
            }
            u.placed = Some(path.clone());
            u.how = "link".to_string();
            self.save_upload(&u)?;
            crash_point("claimed")?;
            // Card 535: none of the ids an earlier file left there.
            let left = self.forget_left(index, &path)?;
            #[cfg(test)]
            super::tests::meanwhile();
            // An error for a link that is there all the same is none.
            let done = hard_link(&part, &target).or_else(|e| if same_file(&part, &target) { Ok(()) } else { Err(e) });
            if let (Err(_), Some(before)) = (&done, left) {
                self.give_back(before, index, &path)?;
            }
            match done {
                Ok(()) => {
                    crash_point("linked")?;
                    linked = Some(name);
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                // Review 2 R4: the part (or folder) is gone: not "a disk without hard links".
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    u.placed = None;
                    u.how.clear();
                    self.save_upload(&u)?;
                    return Err(Bad::new(410, "the bytes received so far are gone: start the upload again"));
                }
                // A disk without hard links (some network shares): claim the name, then rename.
                Err(_) => break,
            }
        }
        let name = match linked {
            Some(name) => name,
            None => {
                let name = self.reserve_name(&u.folder, &stem, &ext, None)?;
                let path = join(&u.folder, &name);
                let left = self.forget_left(index, &path).inspect_err(|_| self.free_reserved(&path))?;
                u.placed = Some(path.clone());
                u.how = "rename".to_string();
                let saved = self.save_upload(&u);
                if saved.is_ok() {
                    crash_point("claimed")?;
                }
                #[cfg(test)]
                super::tests::meanwhile();
                if let Err(e) = saved.and_then(|()| fs::rename(&part, dir.join(&name))) {
                    // It is there all the same: the next try finds it. Else that starts at a free name.
                    let whole = self.lstat(&path).is_ok_and(|m| m.len() == u.size); // more than the empty claim
                    if !whole || !free_place::went(fs::symlink_metadata(&part), self.lstat(&path)) {
                        self.free_reserved(&path);
                        if let Some(before) = left {
                            self.give_back(before, index, &path)?;
                        }
                    }
                    return Err(e.into());
                }
                name
            }
        };
        sync_dir(&dir);
        crash_point("placed")?;
        self.register_upload(&u, join(&u.folder, &name), index)
    }

    /// Gives the placed file its id (one journal line; the same id again if a crash came after
    /// that line), then removes the upload.
    fn register_upload(&self, u: &Upload, path: String, index: &mut Index) -> R<Reply> {
        let fid = match index.iter().find(|(id, p)| **p == path && !self.held('f', id)) {
            Some((id, _)) => id.clone(),
            None => {
                let fid = random_hex(8);
                index.insert(fid.clone(), path.clone());
                self.add_index_entry(index, &fid, &path)?;
                fid
            }
        };
        crash_point("journal")?;
        let version = self.version_of(&self.full(&path))?;
        self.drop_upload(u);
        let answer = Ok(Reply::Json(
            json!({"id": fid, "name": base_of(&path), "folder": u.folder, "version": version, "upload": u.id, "offset": u.size, "size": u.size}),
            201,
        ));
        self.keep_answer(&u.who, u.asked(), &answer);
        answer
    }
}
