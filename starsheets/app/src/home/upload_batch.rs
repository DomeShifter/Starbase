//! One overall upload progress for everything that is sent from this device (card 193, slice 3):
//! Photos > Upload, Drive > Upload and Drive > Upload folder all fill ONE [`UploadBatch`] and draw
//! it with the same bar ([`UploadBatch::show`]). The model is plain data (no egui, no network), so
//! it is tested without a screen. Two at a time, a failed file is tried again a few times and then
//! waits for "Retry".
//!
//! Slice 4 (resume): a file bigger than one piece ([`CHUNK`]) goes in pieces through the server's
//! resumable uploads (`POST api/files/uploads` -> `{upload, offset, size}`, `PUT
//! api/files/uploads/ID?offset=N`, crates/server/src/store/uploads.rs), named by a key made from its
//! folder, name + size + modified date (the date comes with the file's bytes from the picker or
//! the drop, never from a shared list). After a dropped connection the file asks the server again how far it
//! got and carries on from there (never from what this device thinks it sent). Before adding to a
//! part the server's size must match the file's; a 409 that says the bytes there differ, or any
//! other mismatch, drops the server's part and starts that file again from 0. After a page reload
//! the server's list of unfinished uploads shows as "n uploads waiting to resume" with Resume
//! (pick the same files again) and Cancel (the server's parts are deleted). Files over
//! [`MAX_FILE`] are left out before anything is sent, with a plain message. Smaller files keep
//! the single POST (with the duplicate check). Slice 5 marks duplicates [`Status::Skipped`].

use std::rc::Rc;

use egui::{RichText, Ui};
use serde_json::Value as Json;

use crate::house;
use crate::store::{Answer, Backend, Method, enc};
use crate::theme;
use pause::{Halt, NOT_UNDERSTOOD, said};

const AT_ONCE: usize = 2;
pub(super) const TRIES: u32 = 3;
/// One piece of a big file (the server takes up to 200 MB per request; small pieces keep each
/// write short and a break costs little).
pub(in crate::home) const CHUNK: usize = 8 * 1024 * 1024;
/// The largest file (James, card 193 Q5: every type; the server's `MAX_UPLOAD_BYTES`).
pub(in crate::home) const MAX_FILE: u64 = 20 * 1000 * 1000 * 1000;
/// Why a file over [`MAX_FILE`] is left out.
const TOO_BIG: &str = "over 20 GB, the largest file that can be uploaded";
/// Why a file failed that was refused as too large without words of the server's own.
const TOO_LARGE: &str = "too large for the server, or for a proxy in front of it";
/// Why a file is left out that the browser could not read (a dropped folder is one too).
pub(in crate::home) const UNREAD: &str = "couldn't be read by your browser: in use by another program, moved, too big, or a folder";
/// Why a file is left out whose read was still going on when Cancel was clicked.
const STOPPED: &str = "you cancelled before it was read";
/// Why a file picked at Resume is left out: no upload waits for it, or it is not clear which one.
const NOT_WAITED_FOR: &str = "not one of the files waiting to resume; use Upload for another file";
const WHICH_ONE: &str = "it changed since, and several uploads waiting to resume have this name";
/// Why a file is left out whose upload was going to a drive the person was taken out of.
const NOT_OPEN: &str = "the folder it was going to is no longer open to you";
/// How often a file starts again from 0 after the server's part did not match, before it fails.
const RESTARTS: u32 = 2;
/// A big file whose tries ran out waits this long, then carries on by itself.
const PARKED_RETRY: f64 = 30.0;
/// Answer ids of the calls that are not one file's: the list of unfinished uploads, a Cancel's delete.
const LIST: usize = usize::MAX;

/// The next request for a file.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    /// The old single POST (a file of one piece or less).
    Whole,
    /// Ask the server for this key's upload and how far it got.
    Start,
    /// Send the piece at this offset of this upload.
    Piece(String, u64),
    /// Before adding at this offset, send these ranges of the bytes the server already holds
    /// again (the server named them and compares them with its part; card 193 S4 review).
    Check(String, u64, Vec<[u64; 2]>),
    /// Delete the server's part (it did not match), then start again from 0.
    Drop(String),
}

/// The key the server finds a file's upload by again (also after a reload): folder, name, size
/// and the file's last-modified time (James, card 193 Q2: "the same file" = all of these; 0 where
/// the browser or system did not give one). A key is only ever resumed in its own folder.
pub(in crate::home) fn key_of(folder: &str, name: &str, size: u64, modified: u64) -> String {
    format!("{folder}/{name}:{size}:{modified}")
}

/// The key a file's upload is kept under on the server: its [`key_of`] plus this item's own
/// mark, so two files with the same key in one page never share a part (card 193 S4 data review
/// 2, blocker 1). After a reload the listed upload is matched on the [`base_key`] part.
fn server_key_of(key: &str, tab: &str, id: usize) -> String {
    format!("{key}~{tab}.{id}")
}

/// The [`key_of`] part of a server key (the item mark after the date taken off).
fn base_key(k: &str) -> &str {
    match k.rfind(':') {
        Some(c) => k[c..].find('~').map_or(k, |t| &k[..c + t]),
        None => k,
    }
}

/// This page's own name for itself: the server lets only the tab that claimed a part add to it.
fn new_tab() -> String {
    #[cfg(target_arch = "wasm32")]
    let n = (js_sys::Math::random() * 2f64.powi(52)) as u64 ^ (js_sys::Date::now() as u64).rotate_left(40);
    #[cfg(not(target_arch = "wasm32"))]
    let n = {
        use std::hash::{BuildHasher, Hasher};
        std::collections::hash_map::RandomState::new().build_hasher().finish()
    };
    format!("{n:016x}")
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) enum Status {
    /// Picked or dropped, its bytes are not here yet (or its new folder isn't): it counts, and
    /// nothing is sent (card 675).
    Reading,
    Waiting,
    Sending,
    Done,
    /// Not sent: the same file is already there.
    Skipped,
    Failed(String),
    /// Did not finish when the page was closed; "pick the same files again" carries on (slice 4).
    WaitingToResume,
    /// Slice 5: being fingerprinted and asked about (nothing is sent yet).
    Checking,
    /// Slice 5: already one of my files; waits for the person's answer on the card (neither sent
    /// nor skipped until they choose).
    Duplicate,
}

#[derive(Debug)]
pub(in crate::home) struct Item {
    /// Stays the same when other files are removed (answers come back by it).
    pub id: usize,
    pub name: String,
    pub folder: String,
    /// What the person knows it by: its name, or its path in the folder they picked.
    shown: String,
    pub size: u64,
    /// Bytes of this file already at the server (grows chunk by chunk from slice 4).
    sent: u64,
    /// Kept until it is saved, for a retry.
    bytes: Option<Rc<Vec<u8>>>,
    /// From an earlier page: the server's list named it, and this page has no file for it until the same
    /// one is picked again. Never told from `bytes` (card 556).
    earlier: bool,
    skip_dup: bool,
    pub status: Status,
    /// Why its last try didn't work, in plain words (gone once it gets further).
    error: Option<String>,
    pub tries: u32,
    /// How often its answer was lost since it last got further (pause.rs).
    breaks: u32,
    /// How often the server refused it since it last got further.
    refusals: u32,
    /// The answer to the request that finishes it was lost: it can be on the server already. The upload
    /// that request was for ("" for a file sent whole).
    maybe_there: Option<String>,
    retry_at: f64,
    key: String,
    /// The key sent to the server: `key` + this item's mark ([`server_key_of`]).
    server_key: String,
    /// The file's last-modified time (ms; 0 = unknown), carried with the file.
    pub modified: u64,
    /// The server's upload, once it named one.
    upload: Option<String>,
    step: Step,
    restarts: u32,
    /// Slice 5: SHA-256 of the bytes (lowercase hex), once worked out.
    hash: Option<String>,
    /// The question about this file went out.
    asked: bool,
    /// Slice 5: the copy I already have: (its name, its folder as Drive shows it).
    have_at: Option<(String, String)>,
    /// Slice 5: skipped because another file of this same batch has the same bytes (that one is sent).
    twin: Option<usize>,
}

/// A file that was not uploaded.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) struct LeftOut {
    pub name: String,
    /// In plain words.
    pub why: String,
    /// Where it was to go ("folder/name"): once a file is saved there, this line goes.
    to: String,
}

/// What the caller must now send (`id` comes back with the answer).
pub(in crate::home) struct Send {
    pub id: usize,
    pub method: Method,
    pub url: String,
    pub body: Option<Vec<u8>>,
}

impl Item {
    /// The server lists it without its key: it doesn't name the folder any more, the person was
    /// taken out of that drive (the top folder "" without accounts does have a key).
    fn folder_hidden(&self) -> bool {
        self.upload.is_some() && self.key.is_empty()
    }

    fn new(id: usize, folder: &str, name: String, size: u64) -> Self {
        Self {
            id,
            shown: name.clone(),
            name,
            folder: folder.to_string(),
            size,
            sent: 0,
            bytes: None,
            earlier: false,
            skip_dup: false,
            status: Status::Waiting,
            error: None,
            tries: 0,
            breaks: 0,
            refusals: 0,
            maybe_there: None,
            retry_at: 0.0,
            key: String::new(),
            server_key: String::new(),
            modified: 0,
            upload: None,
            step: Step::Whole,
            restarts: 0,
            hash: None,
            asked: false,
            have_at: None,
            twin: None,
        }
    }

    /// The folder and name its upload was started with (the key has them as they were sent).
    fn started_as(&self) -> (&str, &str) {
        let path = self.key.rsplitn(3, ':').nth(2).and_then(|p| p.rsplit_once('/'));
        path.unwrap_or((&self.folder, &self.name))
    }
}

/// A server part to delete. After a reload the old page's lease (120 s on the server) still
/// holds it, and the server answers 423: the delete is tried again later (card 193 S4 data
/// review 3, item 2), never silently left behind.
#[derive(Debug, Clone)]
struct PartDrop {
    up: String,
    at: f64,
    tries: u32,
}

/// Said when a cancelled upload's part could not be deleted yet.
pub(in crate::home) const DROP_FAILED: &str =
    "Some cancelled uploads could not be removed yet (another page was still sending them). They are removed by themselves within a day.";
/// Seconds between tries of a refused delete, and how many tries (together past the lease).
const DROP_WAIT: f64 = 45.0;
const DROP_TRIES: u32 = 5;

#[derive(Default)]
pub(in crate::home) struct UploadBatch {
    pub items: Vec<Item>,
    next_id: usize,
    /// Something was saved since the caller last looked at the folder.
    dirty: bool,
    /// The server's list of unfinished uploads was asked for (once, after the page opened).
    listed: bool,
    /// The list was asked for, and its answer is not here yet.
    list_out: bool,
    /// When it is to be asked for once more.
    list_at: Option<f64>,
    link: pause::Link,
    /// The sign-ins (`account::came_back`) already acted on.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code, reason = "signing in again is the web page's"))]
    came_back: u32,
    /// Uploads (their ids and keys) that ended here: a list made before that may still have them.
    through: Vec<String>,
    /// Keys cancelled here before the server had named the upload.
    cancelled: Vec<String>,
    /// Server parts a Cancel gave up, still to be deleted.
    drops: Vec<PartDrop>,
    /// Deletes sent and not answered yet, by request id.
    dropping: Vec<(usize, PartDrop)>,
    /// A Cancel's delete was still refused after [`DROP_TRIES`] (another page held the part).
    pub drop_failed: bool,
    /// Files left out: over [`MAX_FILE`], unreadable, no folder for it, cancelled while it was read.
    pub refused: Vec<LeftOut>,
    /// Resume was pressed for files this page no longer has: the caller opens the picker.
    want_pick: bool,
    /// Piece size (tests use a small one).
    chunk: usize,
    /// The store takes a file only whole, whatever its size ([`crate::store::Store::takes_pieces`]).
    whole_only: bool,
    /// This page's name for the server ([`new_tab`]; empty in tests that send by hand).
    tab: String,
    /// Slice 5: new files are fingerprinted and checked against my own library before anything is
    /// sent (set by the first [`UploadBatch::pump`], i.e. in the real app; tests opt in).
    check: bool,
    /// The file being fingerprinted (it may take several frames).
    hashing: Option<dups::Hashing>,
    /// Questions sent and not answered yet, by request id: the files each one is about.
    asking: Vec<(usize, Vec<usize>)>,
}

impl UploadBatch {
    /// Lines a file up. `skip_dup`: the server reports (and does not save) a copy already in the
    /// folder (single-POST files only). A file over [`MAX_FILE`] is left out with a message; the
    /// same file as one waiting to resume (picked again after a reload) carries that one on.
    /// `modified` is the file's own last-modified time (ms; 0 = unknown), handed over with its
    /// bytes by the picker or the drop (card 193 S4 data review 3).
    pub fn add(&mut self, folder: &str, name: String, bytes: Vec<u8>, modified: u64, skip_dup: bool) {
        let size = bytes.len() as u64;
        self.add_item(folder, name, size, modified, Some(Rc::new(bytes)), skip_dup);
    }

    fn piece(&self) -> usize {
        if self.chunk == 0 { CHUNK } else { self.chunk }
    }

    fn add_item(&mut self, folder: &str, name: String, size: u64, modified: u64, bytes: Option<Rc<Vec<u8>>>, skip_dup: bool) {
        if size > MAX_FILE {
            self.leave_out(folder, &name, name.clone(), TOO_BIG.into());
            return;
        }
        let key = key_of(folder, &name, size, modified);
        // Only the same key (same folder, name, size and date) carries a waiting upload on. A
        // file whose date is unknown never resumes: the byte check alone cannot tell a same-size
        // file edited in place (card 193 S4 data review 2, question 3).
        if modified != 0
            && let Some(u) = self.items.iter_mut().find(|u| u.left_behind() && u.key == key)
        {
            u.modified = modified;
            u.bytes = bytes;
            u.earlier = false;
            u.status = Status::Waiting;
            u.step = Step::Start;
            u.fresh();
            return;
        }
        // The same name and size in that folder with another date: the file changed, so it quietly
        // starts again from 0 and the old part goes (James, card 193 Q2). A file whose date is
        // unknown proves nothing about a dated one: it leaves that part alone and starts fresh
        // under its own key (card 193 S4 data review 3, item 3).
        if modified != 0 {
            let same_but_date = format!("{folder}/{name}:{size}:");
            self.drop_where(|u| u.left_behind() && u.key.starts_with(&same_but_date) && u.key != key);
        }
        let id = self.next_id;
        self.next_id += 1;
        let step = if size <= self.piece() as u64 { Step::Whole } else { Step::Start };
        let checking = self.check && bytes.is_some();
        self.items.push(Item {
            bytes,
            skip_dup,
            server_key: server_key_of(&key, &self.tab, id),
            key,
            modified,
            step,
            ..Item::new(id, folder, name, size)
        });
        if checking && let Some(u) = self.items.last_mut() {
            u.status = Status::Checking;
        }
    }

    /// A file was picked or dropped for `folder` and is being read: it counts from now on (card
    /// 675). Its bytes come later, with the id given back ([`UploadBatch::read`]). No id: it is
    /// over [`MAX_FILE`], so it is left out and need not be read. `shown`: what the person knows
    /// it by.
    pub fn expect(&mut self, folder: &str, name: &str, shown: &str, size: u64, modified: u64, skip_dup: bool) -> Option<usize> {
        if size > MAX_FILE {
            self.leave_out(folder, name, shown.to_string(), TOO_BIG.into());
            return None;
        }
        // The upload that waits for this very file is the one being read: it is not a file more.
        let key = key_of(folder, name, size, modified);
        if modified != 0
            && let Some(u) = self.items.iter_mut().find(|u| u.left_behind() && u.key == key)
        {
            u.status = Status::Reading;
            u.modified = modified;
            return Some(u.id);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Item {
            shown: shown.to_string(),
            status: Status::Reading,
            modified,
            skip_dup,
            ..Item::new(id, folder, name.to_string(), size)
        });
        Some(id)
    }

    /// The same for a file picked at Resume: it goes to the folder of the upload that waits for it,
    /// whatever folder is open now. A file that changed since (another size or date) starts again
    /// there. One that no upload waits for goes nowhere and is named; so does one whose upload was
    /// going to a folder the server doesn't name any more.
    pub fn expect_resumed(&mut self, name: &str, size: u64, modified: u64, skip_dup: bool) -> Option<usize> {
        let (mut same, mut folders, mut hidden) = (None, Vec::new(), None);
        for u in self.items.iter().filter(|u| u.left_behind()) {
            if u.folder_hidden() {
                if u.name == name {
                    // Of the same size: this file is (most likely) that one's.
                    hidden = Some(hidden.unwrap_or(false) || u.size == size);
                }
                continue;
            }
            let (folder, started) = u.started_as();
            if started != name {
                continue;
            }
            if modified != 0 && u.key == key_of(folder, name, size, modified) {
                same.get_or_insert_with(|| folder.to_string());
            }
            if !folders.iter().any(|f| f == folder) {
                folders.push(folder.to_string());
            }
        }
        let why = match (hidden, folders.len()) {
            (Some(true), _) | (Some(false), 0) => NOT_OPEN,
            (None, 0) => NOT_WAITED_FOR,
            _ => WHICH_ONE,
        };
        let folder = match (same, hidden, folders.len()) {
            (Some(folder), ..) => folder,
            (None, None, 1) => folders.remove(0),
            _ => {
                self.leave_out("", name, name.to_string(), why.into());
                return None;
            }
        };
        self.expect(&folder, name, name, size, modified, skip_dup)
    }

    /// File `id` was read (`None`: it can't be). `folder`: where it goes, if that is another folder
    /// than was expected (the server named it). A read that was cancelled changes nothing.
    pub fn read(&mut self, id: usize, bytes: crate::store::FileRead, folder: Option<&str>) {
        let Some(bytes) = bytes else { return self.give_up(id, UNREAD.into()) };
        let Some(u) = self.items.iter_mut().find(|u| u.id == id && u.status == Status::Reading) else { return };
        let (folder, name, modified, skip_dup) = (folder.unwrap_or(&u.folder).to_string(), u.name.clone(), u.modified, u.skip_dup);
        let (resumed, shown) = (u.upload.is_some(), u.shown.clone());
        if resumed && u.size == bytes.len() as u64 {
            // The upload it was picked for goes on, as it is: the server may have cleaned its name,
            // so its key can't be made again from that name (card 701).
            u.bytes = Some(Rc::new(bytes));
            u.earlier = false;
            (u.status, u.step, u.error) = (Status::Waiting, Step::Start, None);
            u.fresh();
            return;
        }
        if resumed {
            // Another size than the file it was picked as: the upload that waits is left alone.
            u.status = Status::WaitingToResume;
        }
        let new = self.next_id;
        self.add(&folder, name, bytes, modified, skip_dup);
        if let Some(u) = self.items.last_mut().filter(|u| u.id == new) {
            u.shown = shown;
        }
        if !resumed && let Some(i) = self.items.iter().position(|u| u.id == id) {
            if self.items.last().is_some_and(|u| u.id == new) {
                self.items.swap_remove(i); // the file itself takes the place it had in the list
            } else {
                self.items.remove(i); // it carried a waiting upload on
            }
        }
    }

    /// File `id`, still being read, will not be sent: it is named with the reason.
    pub fn give_up(&mut self, id: usize, why: String) {
        let Some(i) = self.items.iter().position(|u| u.id == id && u.status == Status::Reading) else { return };
        let u = &mut self.items[i];
        let (folder, name, shown) = (u.folder.clone(), u.name.clone(), u.shown.clone());
        if u.upload.is_some() {
            u.status = Status::WaitingToResume;
        } else {
            self.items.remove(i);
        }
        self.leave_out(&folder, &name, shown, why);
    }

    /// File `id` is still being read (not cancelled).
    pub fn is_reading(&self, id: usize) -> bool {
        self.items.iter().any(|u| u.id == id && u.status == Status::Reading)
    }

    /// A file that is not uploaded: it is named on the bar, with the reason.
    fn leave_out(&mut self, folder: &str, name: &str, shown: String, why: String) {
        self.refused.push(LeftOut { name: shown, why, to: format!("{folder}/{name}") });
    }

    fn count(&self, f: impl Fn(&Status) -> bool) -> usize {
        self.items.iter().filter(|u| f(&u.status)).count()
    }
    pub fn total(&self) -> usize {
        self.items.len()
    }
    pub fn done(&self) -> usize {
        self.count(|s| *s == Status::Done)
    }
    pub fn skipped(&self) -> usize {
        self.count(|s| *s == Status::Skipped)
    }
    pub fn failed(&self) -> usize {
        self.count(|s| matches!(s, Status::Failed(_)))
    }
    pub fn resumable(&self) -> usize {
        self.count(|s| *s == Status::WaitingToResume)
    }
    /// Files not on the server yet that only this page holds: starting it again would lose them.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn holds_files(&self) -> bool {
        self.held() > 0
    }
    /// How many those are.
    pub fn held(&self) -> usize {
        self.items.iter().filter(|u| u.status == Status::Reading || (!u.earlier && !matches!(u.status, Status::Done | Status::Skipped))).count()
    }
    pub fn reading(&self) -> usize {
        self.count(|s| *s == Status::Reading)
    }
    /// Still to be sent or being sent now.
    fn sending(&self) -> bool {
        self.count(|s| matches!(s, Status::Waiting | Status::Sending | Status::Checking)) > 0
    }
    /// Not through yet: being read, still to be sent or being sent now.
    pub fn busy(&self) -> bool {
        self.sending() || self.reading() > 0
    }
    pub fn bytes_total(&self) -> u64 {
        self.items.iter().map(|u| u.size).sum()
    }
    /// Bytes at the server: finished and skipped files whole, the one being sent as far as known.
    pub fn bytes_done(&self) -> u64 {
        self.items
            .iter()
            .map(|u| match u.status {
                Status::Done | Status::Skipped => u.size,
                _ => u.sent.min(u.size),
            })
            .sum()
    }
    /// 0..=1 for the bar: by bytes, and by files when every file is empty.
    pub fn fraction(&self) -> f32 {
        let total = self.bytes_total();
        if total == 0 {
            let settled = self.count(|s| matches!(s, Status::Done | Status::Skipped | Status::Failed(_)));
            return if self.items.is_empty() { 0.0 } else { settled as f32 / self.items.len() as f32 };
        }
        (self.bytes_done() as f64 / total as f64) as f32
    }

    /// Takes the requests that may start now (two files at a time), marking those files as
    /// sending; also a Cancel's deletes and, once, the list of unfinished uploads.
    pub fn next_to_send(&mut self, now: f64) -> Vec<Send> {
        let mut out = Vec::new();
        let tab = if self.tab.is_empty() { String::new() } else { format!("&tab={}", enc(&self.tab)) };
        self.hash_some(dups::HASH_BUDGET);
        self.free_twins();
        if self.ask_list(now) {
            out.push(Send { id: LIST, method: Method::Get, url: format!("api/files/uploads{}", tab.replacen('&', "?", 1)), body: None });
        }
        if self.paused() {
            return out;
        }
        out.extend(self.questions());
        let (due, later): (Vec<PartDrop>, Vec<PartDrop>) = std::mem::take(&mut self.drops).into_iter().partition(|d| d.at <= now);
        self.drops = later;
        for d in due {
            let id = self.next_id;
            self.next_id += 1;
            out.push(Send { id, method: Method::Delete, url: format!("api/files/uploads/{}{}", enc(&d.up), tab.replacen('&', "?", 1)), body: None });
            self.dropping.push((id, d));
        }
        // Sent again after a lost answer it is one file, not two ("f": never a folder's token).
        let once = |id: usize| if self.tab.is_empty() { String::new() } else { format!("&once=f{id}.{}", self.tab) };
        let piece = self.piece();
        let mut sending = self.count(|s| *s == Status::Sending);
        for u in &mut self.items {
            if sending >= AT_ONCE {
                break;
            }
            let ready = match u.status {
                Status::Waiting => true,
                // A big file whose tries ran out carries on by itself after a while.
                Status::WaitingToResume => u.retry_at > 0.0,
                _ => false,
            };
            if !ready || u.retry_at > now {
                continue;
            }
            let Some(bytes) = u.bytes.clone() else { continue };
            if self.whole_only && u.step == Step::Start {
                u.step = Step::Whole;
            }
            u.status = Status::Sending;
            u.tries += 1;
            sending += 1;
            let (method, url, body) = match &u.step {
                Step::Whole => {
                    let mut url = format!("api/files?name={}&folder={}&as_is=1", enc(&u.name), enc(&u.folder));
                    if u.skip_dup {
                        url.push_str("&skip_dup=1");
                    }
                    url.push_str(&once(u.id));
                    (Method::Post, url, Some((*bytes).clone()))
                }
                Step::Start => (
                    Method::Post,
                    format!(
                        "api/files/uploads?folder={}&name={}&size={}&key={}{}&as_is=1{tab}",
                        enc(&u.folder),
                        enc(&u.name),
                        u.size,
                        enc(&u.server_key),
                        once(u.id)
                    ),
                    Some(Vec::new()),
                ),
                Step::Piece(up, off) => {
                    let from = (*off as usize).min(bytes.len());
                    let to = (from + piece).min(bytes.len());
                    (Method::Put, format!("api/files/uploads/{}?offset={off}{tab}", enc(up)), Some(bytes[from..to].to_vec()))
                }
                Step::Check(up, _, ranges) => {
                    let [at, len] = ranges.first().copied().unwrap_or([0, 0]);
                    let from = (at as usize).min(bytes.len());
                    let to = (from + len as usize).min(bytes.len());
                    (Method::Put, format!("api/files/uploads/{}?offset={at}&check=1{tab}", enc(up)), Some(bytes[from..to].to_vec()))
                }
                Step::Drop(up) => (Method::Delete, format!("api/files/uploads/{}{}", enc(up), tab.replacen('&', "?", 1)), None),
            };
            out.push(Send { id: u.id, method, url, body });
        }
        out
    }

    /// A file waits for its next try (so the caller keeps asking).
    pub fn retry_pending(&self, now: f64) -> bool {
        self.items.iter().any(|u| matches!(u.status, Status::Waiting | Status::WaitingToResume) && u.retry_at > now)
            || (!self.paused() && self.drops.iter().any(|d| d.at > now))
    }

    /// The server's answer to request `id` (see [`UploadBatch::next_to_send`]).
    pub fn answer(&mut self, id: usize, a: Answer, now: f64) {
        if id == LIST {
            self.listed_answer(a, now);
            return;
        }
        // "Photos is not set up" is an answer to the question about copies, in the server's own words.
        let own = |b: &[u8]| serde_json::from_slice::<Json>(b).is_ok_and(|v| v["error"].is_string());
        let no_photos = matches!(&a, Ok((503, b)) if own(b)) && self.asking.iter().any(|(q, _)| *q == id);
        let halt = if no_photos { None } else { self.held_up(&a, now) };
        if self.asked_answer(id, &a, halt.as_ref()) {
            return;
        }
        if let Some(i) = self.dropping.iter().position(|(d, _)| *d == id) {
            let (_, mut d) = self.dropping.remove(i);
            // 423: another page still holds the part (its lease runs out by itself); no answer or
            // a server error: try again later. Anything else (deleted, or already gone) is done.
            if matches!(halt, Some(Halt::SignedOut)) {
                self.drops.push(d); // goes as soon as somebody is signed in again
            } else if halt.is_some() || matches!(a, Err(_) | Ok((423 | 500.., _))) {
                d.tries += 1;
                if d.tries < DROP_TRIES {
                    d.at = now + DROP_WAIT;
                    self.drops.push(d);
                } else {
                    self.drop_failed = true;
                }
            }
            return;
        }
        if let Some(why) = halt {
            return self.broke(id, why, now);
        }
        let Some(u) = self.items.iter_mut().find(|u| u.id == id) else { return };
        if u.status != Status::Sending {
            return;
        }
        enum Next {
            Finished(bool),
            Go(Step),
            Restart,
            Error(String),
            /// No to a piece (the start before it always passes), for this moment, or not in the server's
            /// words; the third time it stays no.
            Refused(String),
            Fail(String),
        }
        let json = |b: &[u8]| serde_json::from_slice::<Json>(b).unwrap_or(Json::Null);
        let size = u.size;
        let next = match (&u.step, a) {
            (Step::Whole, Ok((200, b))) if json(&b)["duplicate"] == true => Next::Finished(true),
            // Only an answer that names the file: a hotel's sign-in page answers 200 too.
            (Step::Whole, Ok((200 | 201, b))) if json(&b)["id"].is_string() => Next::Finished(false),
            (Step::Whole, Ok((200 | 201, _))) => Next::Error(NOT_UNDERSTOOD.into()),
            // Its last piece had arrived and only the answer was lost.
            (Step::Start, Ok((200 | 201, b))) if json(&b)["id"].is_string() => Next::Finished(false),
            (Step::Start, Ok((200, b))) => {
                let v = json(&b);
                match (v["upload"].as_str(), v["offset"].as_u64(), v["size"].as_u64()) {
                    // The server's part must be this file's size so far, never more.
                    (Some(up), Some(off), Some(s)) if s == size && off <= size => {
                        u.upload = Some(up.to_string());
                        match ranges(&v, off) {
                            // The server holds bytes from another page or tab: they are proved to
                            // be this file's (the ranges it names, sent again) before anything is added.
                            Some(r) if !r.is_empty() => Next::Go(Step::Check(up.to_string(), off, r)),
                            Some(_) => Next::Go(Step::Piece(up.to_string(), off)),
                            None => Next::Restart,
                        }
                    }
                    (Some(up), ..) => {
                        u.upload = Some(up.to_string());
                        Next::Restart
                    }
                    _ => Next::Error(NOT_UNDERSTOOD.into()),
                }
            }
            (Step::Piece(..), Ok((200 | 201, b))) => {
                let v = json(&b);
                match v["offset"].as_u64() {
                    _ if v["id"].is_string() => Next::Finished(false),
                    Some(off) if off <= size => Next::Go(Step::Piece(u.upload.clone().unwrap_or_default(), off)),
                    Some(_) => Next::Restart,
                    None => Next::Error(NOT_UNDERSTOOD.into()),
                }
            }
            (Step::Check(up, off, _), Ok((200, b))) => match ranges(&json(&b), *off) {
                Some(r) if r.is_empty() => Next::Go(Step::Piece(up.clone(), *off)),
                Some(r) => Next::Go(Step::Check(up.clone(), *off, r)),
                None => Next::Restart,
            },
            // The bytes there are another file's (the server deleted that part): from 0.
            (Step::Check(..), Ok((409, _))) => Next::Restart,
            (Step::Piece(up, sent), Ok((409, b))) => {
                let v = json(&b);
                match v["offset"].as_u64() {
                    // A piece before this one is missing there: send from where the server is.
                    Some(off) if off < *sent => Next::Go(Step::Piece(up.clone(), off)),
                    // The bytes there differ from this file: start this file again.
                    Some(_) => Next::Restart,
                    None => Next::Refused(said(409, &b)),
                }
            }
            // The server's upload is gone (cleared after 24 h): a fresh one from 0.
            (Step::Piece(..), Ok((404 | 410, b))) if pause::own_words(&b) => {
                u.upload = None;
                Next::Go(Step::Start)
            }
            (_, Ok((413, b))) => Next::Fail(json(&b)["error"].as_str().unwrap_or(TOO_LARGE).to_string()),
            (Step::Drop(_), Ok((200 | 404, _))) => {
                u.upload = None;
                Next::Go(Step::Start)
            }
            // Not allowed there (any more), no room: the server's words show at once instead of "waiting to
            // resume" (card 675). The same for every other last word about a whole file or a start.
            (_, Ok((c @ (403 | 507), b))) if pause::last_word(c, &b) => Next::Fail(said(c, &b)),
            (Step::Whole | Step::Start, Ok((c, b))) if pause::last_word(c, &b) => Next::Fail(said(c, &b)),
            (_, Ok((c @ 400..=499, b))) if !matches!(c, 423 | 425 | 429) => Next::Refused(said(c, &b)),
            (_, Ok((c, b))) => Next::Error(said(c, &b)),
            (_, Err(e)) if pause::cut_off(&e) => Next::Fail(e),
            (_, Err(e)) => Next::Error(e),
        };
        match next {
            Next::Finished(dup) => {
                if u.step != Step::Whole {
                    self.through.push(u.server_key.clone());
                    self.through.extend(u.upload.clone());
                }
                u.status = if dup { Status::Skipped } else { Status::Done };
                u.sent = u.size;
                u.bytes = None;
                u.upload = None;
                u.error = None;
                self.dirty |= !dup;
                // Left out before, there now.
                let at = format!("{}/{}", u.folder, u.name);
                self.refused.retain(|l| l.to != at);
            }
            Next::Go(step) => {
                let off = match &step {
                    Step::Piece(_, off) | Step::Check(_, off, _) => *off,
                    _ => 0,
                };
                if off > u.sent {
                    // It got further: the tries count again from here.
                    (u.tries, u.breaks, u.refusals) = (0, 0, 0);
                    u.error = None;
                }
                // That upload is unfinished. (Another one says nothing: a restarted server begins anew.)
                if matches!(step, Step::Piece(..) | Step::Check(..)) && u.maybe_there == u.upload {
                    u.maybe_there = None;
                }
                u.sent = off;
                u.step = step;
                u.status = Status::Waiting;
                u.retry_at = 0.0;
            }
            Next::Restart if u.restarts >= RESTARTS => {
                u.status = Status::Failed("the server's copy did not match this file".into());
            }
            Next::Restart => {
                u.restarts += 1;
                u.sent = 0;
                u.step = match u.upload.clone() {
                    Some(up) => Step::Drop(up),
                    None => Step::Start,
                };
                u.status = Status::Waiting;
                u.retry_at = 0.0;
            }
            Next::Error(e) => {
                // A big file asks the server again how far it got (a dropped connection may have
                // lost the answer, not the bytes).
                if matches!(u.step, Step::Piece(..) | Step::Check(..)) {
                    u.step = Step::Start;
                }
                if u.tries < TRIES {
                    u.status = Status::Waiting;
                    u.retry_at = now + 2.0 * u.tries as f64;
                } else if u.step != Step::Whole {
                    u.status = Status::WaitingToResume;
                    u.tries = 0;
                    u.retry_at = now + PARKED_RETRY;
                    u.error = Some(e);
                } else {
                    u.status = Status::Failed(e);
                }
            }
            Next::Refused(e) => {
                if matches!(u.step, Step::Piece(..) | Step::Check(..)) {
                    u.step = Step::Start;
                }
                u.refusals += 1;
                u.status = if u.refusals < TRIES { Status::Waiting } else { Status::Failed(e) };
                u.retry_at = now + 2.0 * f64::from(u.refusals);
            }
            Next::Fail(e) => u.status = Status::Failed(e),
        }
    }

    /// Bytes of file `id` that reached the server so far.
    #[allow(dead_code)]
    pub fn set_sent(&mut self, id: usize, sent: u64) {
        if let Some(u) = self.items.iter_mut().find(|u| u.id == id) {
            u.sent = sent;
        }
    }

    /// What did not finish waits for Resume (or carries on when the same files are picked again).
    #[allow(dead_code)]
    pub fn park_unfinished(&mut self) {
        for u in &mut self.items {
            if matches!(u.status, Status::Waiting | Status::Sending) {
                u.status = Status::WaitingToResume;
                u.retry_at = 0.0;
            }
        }
    }

    /// Resume: files this page still holds carry on now; for the others the picker opens (the
    /// same files picked again carry on from where the server got to).
    pub fn resume(&mut self) {
        for u in &mut self.items {
            if u.status == Status::WaitingToResume {
                if !u.earlier {
                    u.status = Status::Waiting;
                    u.fresh();
                } else {
                    self.want_pick = true;
                }
            }
        }
    }

    /// True once after Resume found files the page no longer has.
    pub fn take_want_pick(&mut self) -> bool {
        std::mem::take(&mut self.want_pick)
    }

    /// Back to waiting for a failed file.
    pub fn retry(&mut self, id: usize) {
        if let Some(u) = self.items.iter_mut().find(|u| u.id == id && matches!(u.status, Status::Failed(_))) {
            u.status = Status::Waiting;
            u.fresh();
        }
    }

    /// Drops the files `gone` picks; their parts on the server are deleted.
    fn drop_where(&mut self, gone: impl Fn(&Item) -> bool) {
        let (mut drops, mut unnamed) = (Vec::new(), Vec::new());
        self.items.retain(|u| {
            let go = gone(u);
            if go && let Some(up) = &u.upload {
                drops.push(PartDrop { up: up.clone(), at: 0.0, tries: 0 });
            } else if go && !matches!(u.status, Status::Done | Status::Skipped) && u.step != Step::Whole {
                unnamed.push(u.server_key.clone());
            }
            !go
        });
        self.through.extend(drops.iter().map(|d| d.up.clone()));
        self.drops.extend(drops);
        self.cancelled.extend(unnamed);
    }

    /// True once after files were saved and nothing is left to send: the caller lists the folder
    /// again (a read that takes long doesn't keep the saved files off the screen).
    pub fn take_saved(&mut self) -> bool {
        if self.dirty && !self.sending() {
            self.dirty = false;
            return true;
        }
        false
    }

    /// Starts what can start. `answer` is called (later, from the network's callback) with the
    /// request's id and the server's answer, and must hand both to [`UploadBatch::answer`].
    pub fn pump(&mut self, ctx: &egui::Context, store: &Backend, now: f64, answer: impl Fn(usize, Answer) + Clone + 'static) {
        if self.tab.is_empty() {
            self.tab = new_tab();
        }
        self.check = true;
        self.whole_only = !store.takes_pieces();
        #[cfg(target_arch = "wasm32")]
        {
            if self.waits_for_sign_in() {
                crate::account::wait_for_sign_in();
            }
            self.signed_in(crate::account::came_back());
        }
        for s in self.next_to_send(now) {
            let (answer, id) = (answer.clone(), s.id);
            store.call(ctx, s.method, &s.url, s.body, Box::new(move |a| answer(id, a)));
        }
        if let Some(wait) = self.list_wait(now) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
        if self.retry_pending(now) {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if self.checking_pending() {
            ctx.request_repaint();
        }
    }

    /// The one progress bar, used by Photos and Drive alike: "Uploading 4,210 of 15,000", the bar by
    /// bytes, only the files being sent and the failed ones by name (never 15,000 rows).
    pub fn show(&mut self, ui: &mut Ui) {
        if self.items.is_empty() && self.refused.is_empty() && !self.drop_failed {
            return;
        }
        // The files left out count too: "Uploaded 97 of 99 · 2 left out" (card 675).
        let left = self.refused.len();
        let (total, resumable) = (self.total() + left, self.resumable());
        let (done, skipped, failed) = (self.done(), self.skipped(), self.failed());
        let busy = self.busy();
        let (mut retry, mut retry_all, mut clear, mut cancel) = (None, false, false, false);
        let (mut resume, mut cancel_resume) = (false, false);
        ui.add_space(house::S);
        house::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut head = if busy {
                format!("Uploading {} of {}", commas(done + skipped + failed + left), commas(total))
            } else {
                format!("Uploaded {} of {}", commas(done), commas(total))
            };
            let reading = self.reading();
            if busy && self.paused() {
                head.push_str(self.pause_words());
            } else if reading > 0 {
                head.push_str(&format!(" · {} still being read", commas(reading)));
            }
            if skipped > 0 {
                head.push_str(&format!(" · {} already here", commas(skipped)));
            }
            if failed > 0 {
                head.push_str(&format!(" · {} failed", commas(failed)));
            }
            if left > 0 {
                head.push_str(&format!(" · {} left out", commas(left)));
            }
            ui.label(RichText::new(head).size(house::BODY).color(theme::text()));
            // (nothing was sent when every file was left out)
            if !self.items.is_empty() {
                ui.add(egui::ProgressBar::new(self.fraction()).desired_height(8.0).fill(super::ACCENT));
            }
            if self.bytes_total() > 0 {
                let words = format!("{} of {}", bytes_words(self.bytes_done()), bytes_words(self.bytes_total()));
                ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
            }
            ui.add_space(house::S);
            self.show_dups(ui);
            for u in self.items.iter().filter(|u| u.status == Status::Sending) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(u.path()).size(house::NOTE).color(theme::text()));
                    ui.label(RichText::new("uploading…").size(house::NOTE).color(theme::text_dim()));
                });
            }
            for u in self.items.iter().filter(|u| u.status == Status::Reading).take(AT_ONCE) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(u.path()).size(house::NOTE).color(theme::text()));
                    ui.label(RichText::new("being read…").size(house::NOTE).color(theme::text_dim()));
                });
            }
            retry = self.show_missing(ui);
            self.show_left_out(ui);
            if self.drop_failed {
                ui.add(starbase_design::ui::copyable(RichText::new(DROP_FAILED).size(house::NOTE).color(house::ERROR)));
            }
            if resumable > 0 {
                let words = if resumable == 1 {
                    "1 upload waiting to resume".to_string()
                } else {
                    format!("{} uploads waiting to resume", commas(resumable))
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
                    let r = ui.add(house::link("Resume"));
                    house::target(ui.ctx(), "Resume", r.rect);
                    if r.clicked() {
                        resume = true;
                    }
                    let r = ui.add(house::link("Cancel"));
                    house::target(ui.ctx(), "Cancel", r.rect);
                    if r.clicked() {
                        cancel_resume = true;
                    }
                });
            }
            ui.horizontal(|ui| {
                if busy && ui.add(house::link("Cancel")).clicked() {
                    cancel = true;
                }
                if !busy && ui.add(house::link("Clear")).clicked() {
                    clear = true;
                }
                if failed > 1 && ui.add(house::link("Retry all")).clicked() {
                    retry_all = true;
                }
            });
        });
        if resume {
            self.resume();
        }
        if cancel_resume {
            self.cancel_waiting_to_resume();
        }
        if let Some(id) = retry {
            self.retry(id);
        }
        if retry_all {
            self.retry_all();
        }
        if cancel {
            self.cancel();
        }
        if clear {
            self.clear();
        }
    }

    /// The test hook's view of the batch (web test scripts read it).
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let name = |s: &Status| match s {
            Status::Reading => "reading".to_string(),
            Status::Waiting => "waiting".to_string(),
            Status::Sending => "sending".to_string(),
            Status::Done => "done".to_string(),
            Status::Skipped => "duplicate".to_string(),
            Status::WaitingToResume => "waiting to resume".to_string(),
            Status::Checking => "checking".to_string(),
            Status::Duplicate => "already have".to_string(),
            Status::Failed(e) => format!("failed: {e}"),
        };
        serde_json::json!({
            "total": self.total(), "busy": self.busy(), "waits_for": self.pause_words().trim_start_matches(" · "), "done": self.done(), "skipped": self.skipped(), "failed": self.failed(),
            "bytes_done": self.bytes_done(), "bytes_total": self.bytes_total(),
            "left_out": self.refused.iter().map(|l| serde_json::json!({"name": l.name, "why": l.why})).collect::<Vec<_>>(),
            "files": self.items.iter().map(|u| serde_json::json!({"name": u.name, "state": name(&u.status), "tries": u.tries})).collect::<Vec<_>>(),
        })
    }
}

/// 15000 -> "15,000".
/// The ranges (offset, length) the server asks to be sent again (`check`), each within the
/// `off` bytes it holds; `None` when they make no sense (then the file starts again).
fn ranges(v: &Json, off: u64) -> Option<Vec<[u64; 2]>> {
    let mut out = Vec::new();
    for r in v["check"].as_array().into_iter().flatten() {
        let (at, len) = (r[0].as_u64()?, r[1].as_u64()?);
        if len == 0 || at.checked_add(len)? > off {
            return None;
        }
        out.push([at, len]);
    }
    Some(out)
}

fn commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn bytes_words(b: u64) -> String {
    let (mut v, units, mut i) = (b as f64, ["B", "KB", "MB", "GB", "TB"], 0);
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{b} B") } else { format!("{v:.1} {}", units[i]) }
}

mod dups;
#[cfg(test)]
mod dups_tests;
mod missing;
#[cfg(test)]
mod missing_tests;
pub(in crate::home) mod pause;
#[cfg(test)]
mod pause_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn saved() -> Answer {
        Ok((201, br#"{"id":"f1"}"#.to_vec()))
    }
    fn dup() -> Answer {
        Ok((200, br#"{"duplicate":true}"#.to_vec()))
    }
    fn reply(code: u16, v: serde_json::Value) -> Answer {
        Ok((code, v.to_string().into_bytes()))
    }

    fn batch(n: usize, size: usize) -> UploadBatch {
        let mut b = UploadBatch { listed: true, ..Default::default() };
        for i in 0..n {
            b.add("ann/Trip", format!("p{i}.jpg"), vec![0; size], 0, true);
        }
        b
    }

    #[test]
    fn files_are_counted_and_two_go_at_once() {
        let mut b = batch(5, 100);
        assert_eq!((b.total(), b.done(), b.busy()), (5, 0, true));
        let first = b.next_to_send(0.0);
        assert_eq!(first.len(), 2);
        assert!(b.next_to_send(0.0).is_empty(), "never more than two in flight");
        b.answer(first[0].id, saved(), 1.0);
        assert_eq!(b.done(), 1);
        assert_eq!(b.next_to_send(1.0).len(), 1, "a free place is filled at once");
        assert_eq!(commas(15000), "15,000");
        assert_eq!(commas(7), "7");
    }

    #[test]
    fn bytes_progress_counts_finished_skipped_and_partly_sent() {
        let mut b = batch(3, 100);
        let s = b.next_to_send(0.0);
        assert_eq!(b.bytes_total(), 300);
        assert_eq!(b.bytes_done(), 0);
        b.answer(s[0].id, saved(), 0.0);
        b.answer(s[1].id, dup(), 0.0);
        assert_eq!((b.done(), b.skipped(), b.bytes_done()), (1, 1, 200));
        let last = b.next_to_send(0.0);
        b.set_sent(last[0].id, 50);
        assert_eq!(b.bytes_done(), 250);
        assert!((b.fraction() - 250.0 / 300.0).abs() < 1e-6);
        assert!(!b.take_saved(), "still busy: no refresh yet");
        b.answer(last[0].id, saved(), 0.0);
        assert!(b.take_saved() && !b.take_saved(), "one refresh when the batch is through");
    }

    #[test]
    fn a_failed_file_is_tried_three_times_then_waits_for_retry() {
        let mut b = batch(1, 10);
        for round in 0..3 {
            let s = b.next_to_send(100.0 * round as f64);
            assert_eq!(s.len(), 1, "try {}", round + 1);
            b.answer(s[0].id, reply(500, serde_json::json!({})), 100.0 * round as f64);
        }
        assert_eq!((b.failed(), b.busy()), (1, false));
        assert!(b.next_to_send(1000.0).is_empty());
        let id = b.items[0].id;
        b.retry(id);
        assert_eq!(b.next_to_send(1000.0).len(), 1);
        // A wait between tries: not before the time.
        let mut c = batch(1, 10);
        let s = c.next_to_send(0.0);
        c.answer(s[0].id, reply(500, serde_json::json!({})), 0.0);
        assert!(c.next_to_send(1.0).is_empty() && c.retry_pending(1.0));
        assert_eq!(c.next_to_send(2.5).len(), 1);
    }

    #[test]
    fn cancel_drops_what_has_not_started_and_keeps_what_is_sending() {
        let mut b = batch(4, 10);
        let s = b.next_to_send(0.0);
        b.park_unfinished_waiting_only();
        b.cancel();
        assert_eq!(b.total(), 2, "the two being sent stay");
        b.answer(s[0].id, saved(), 0.0);
        b.answer(s[1].id, saved(), 0.0);
        assert_eq!((b.done(), b.busy(), b.resumable()), (2, false, 0));
        b.clear();
        assert_eq!(b.total(), 0);
    }

    impl UploadBatch {
        /// Test helper: only the not-yet-started files wait to resume.
        fn park_unfinished_waiting_only(&mut self) {
            for u in &mut self.items {
                if u.status == Status::Waiting {
                    u.status = Status::WaitingToResume;
                }
            }
        }
    }

    #[test]
    fn unfinished_uploads_are_shown_and_do_not_count_as_done() {
        let mut b = batch(3, 10);
        b.park_unfinished();
        assert_eq!((b.resumable(), b.done(), b.busy(), b.bytes_done()), (3, 0, false, 0));
        b.clear();
        assert_eq!(b.total(), 3, "Clear keeps them");
        b.cancel();
        assert_eq!(b.total(), 0);
    }

    /// Card 424: what a page start would lose: files only this page holds. Not a finished batch, nor a
    /// file left from an earlier visit (its bytes are not here).
    #[test]
    fn signin_again_unfinished_uploads_hold_the_page() {
        let mut b = batch(1, 10);
        assert!(b.holds_files(), "waiting");
        let s = b.next_to_send(0.0);
        assert!(b.holds_files(), "being sent");
        b.answer(s[0].id, saved(), 0.0);
        assert!(!b.holds_files(), "saved");
        let mut b = batch(1, 10);
        b.park_unfinished();
        assert!(b.holds_files(), "waits to go on, its bytes are here");
        b.items[0].earlier = true;
        assert!(!b.holds_files(), "left from an earlier visit");
        assert!(!UploadBatch::default().holds_files());
    }

    fn harness(b: UploadBatch) -> egui_kittest::Harness<'static, UploadBatch> {
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(700.0, 600.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, b: &mut UploadBatch| b.show(ui), b);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h
    }

    #[test]
    fn the_bar_says_how_many_of_how_many_and_lists_no_15000_rows() {
        let mut b = batch(15_000, 1);
        let s = b.next_to_send(0.0);
        b.answer(s[0].id, saved(), 0.0);
        let mut h = harness(b);
        h.run();
        h.get_by_label("Uploading 1 of 15,000");
        h.get_by_label("1 B of 14.6 KB");
        h.get_by_label("Trip/p1.jpg");
        assert!(h.query_by_label_contains("p2.jpg").is_none(), "only the file being sent has a line");
        assert!(h.query_by_label_contains("p5000.jpg").is_none());
        h.get_by_label("Cancel");
    }

    #[test]
    fn a_failed_file_shows_with_retry_and_cancel_clears_the_waiting_ones() {
        let mut b = batch(2, 10);
        let s = b.next_to_send(0.0);
        b.answer(s[1].id, saved(), 0.0);
        b.answer(s[0].id, reply(500, serde_json::json!({})), 0.0);
        for r in 1..3 {
            let t = 100.0 * r as f64;
            let again = b.next_to_send(t);
            b.answer(again[0].id, reply(500, serde_json::json!({})), t);
        }
        b.add("ann/Trip", "late.jpg".into(), vec![0; 10], 0, true);
        let mut h = harness(b);
        h.run();
        h.get_by_label_contains("1 failed");
        h.get_by_label("Trip/p0.jpg");
        h.get_by_label("failed (the server said 500)");
        h.get_by_label("Retry").click();
        h.run();
        assert!(h.query_by_label("Retry").is_none());
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(h.state().total(), 1, "only the finished file is left");
    }

    #[test]
    fn waiting_to_resume_has_its_own_line_and_a_cancel() {
        let mut b = batch(2, 10);
        b.park_unfinished();
        let mut h = harness(b);
        h.run();
        h.get_by_label("2 uploads waiting to resume");
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(h.state().total(), 0);
    }

    /// A file picked for `folder`; its bytes are taken by [`take_reads`].
    fn pick_into(home: &mut super::super::Home, ctx: &egui::Context, folder: &str, file: crate::store::PickedFile) {
        home.take_files(ctx, super::super::DropTo::Drive(folder.into()), vec![file]);
    }
    fn take_reads(home: &mut super::super::Home) {
        let replies: Vec<_> = std::mem::take(&mut *home.inbox.borrow_mut());
        for r in replies {
            if let super::super::Reply::Read(id, bytes) = r {
                home.uploads.read(id, bytes, None);
            }
        }
    }

    /// Drive: Upload puts the file on the same bar Photos uses (no POST of its own any more).
    #[test]
    fn drive_shows_the_bar_for_upload_and_upload_folder() {
        let ctx = egui::Context::default();
        let mut home = super::super::Home { view: Some(super::super::View::Mine("ann".into())), ..Default::default() };
        home.upload(&ctx, "a.txt".into(), vec![1; 10], 0);
        home.upload(&ctx, "b.txt".into(), vec![1; 10], 0);
        pick_into(&mut home, &ctx, "ann/Pics", crate::store::PickedFile::here("c.jpg".into(), Some(vec![1; 5]), 0));
        take_reads(&mut home);
        assert_eq!(home.uploads.total(), 3);
        assert!(home.uploads.items.iter().all(|u| u.status == Status::Waiting), "queued, not fired off");
        assert_eq!(home.uploads.items[2].folder, "ann/Pics");
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, h: &mut super::super::Home| h.main_ui(ui), home);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h.run();
        h.get_by_label("Uploading 0 of 3");
        h.get_by_label("0 B of 25 B");
        h.get_by_label("Cancel");
    }

    /// A batch with 4-byte pieces holding one 10-byte file "big.bin" in "ann/Up".
    fn big() -> (UploadBatch, usize) {
        let mut b = UploadBatch { listed: true, chunk: 4, ..Default::default() };
        b.add("ann/Up", "big.bin".into(), (0..10u8).collect(), 0, false);
        let id = b.items[0].id;
        (b, id)
    }

    fn one(b: &mut UploadBatch, now: f64) -> Send {
        let mut s = b.next_to_send(now);
        assert_eq!(s.len(), 1, "{:?}", s.iter().map(|s| s.url.clone()).collect::<Vec<_>>());
        s.remove(0)
    }

    /// A connection dropped mid-file: the file asks the server how far it got and carries on from
    /// the server's offset (not from what it thinks it sent), then finishes once.
    #[test]
    fn a_drop_mid_file_resumes_from_the_servers_offset() {
        let (mut b, id) = big();
        let s = one(&mut b, 0.0);
        assert!(matches!(s.method, Method::Post));
        assert!(
            s.url.starts_with("api/files/uploads?folder=ann%2FUp&name=big.bin&size=10&key=ann%2FUp%2Fbig.bin%3A10%3A0~")
                && s.url.ends_with("&as_is=1"),
            "{}",
            s.url
        );
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 0, "size": 10})), 0.0);
        let s = one(&mut b, 0.0);
        assert_eq!((s.url.as_str(), s.body.as_deref()), ("api/files/uploads/u1?offset=0", Some(&[0u8, 1, 2, 3][..])));
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 4, "size": 10})), 0.0);
        assert_eq!(b.bytes_done(), 4);
        let s = one(&mut b, 0.0);
        assert_eq!(s.url, "api/files/uploads/u1?offset=4");
        // The connection drops: the answer is lost (the piece did arrive at the server).
        b.answer(id, Err("network down".into()), 1.0);
        assert_eq!(one(&mut b, 1.5).url, "api/files/uploads", "waits, and asks whether the server is there");
        b.answer(LIST, reply(200, serde_json::json!({"uploads": []})), 1.6);
        let s = one(&mut b, 10.0);
        assert!(s.url.starts_with("api/files/uploads?"), "asks again how far it got: {}", s.url);
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10})), 10.0);
        let s = one(&mut b, 10.0);
        assert_eq!((s.url.as_str(), s.body.as_deref()), ("api/files/uploads/u1?offset=8", Some(&[8u8, 9][..])));
        b.answer(id, reply(201, serde_json::json!({"id": "f1", "name": "big.bin", "offset": 10, "size": 10})), 10.0);
        assert_eq!((b.done(), b.busy(), b.bytes_done()), (1, false, 10));
        assert!(b.take_saved());
    }

    /// A dropped connection that does not come back: after the tries the file waits to resume
    /// (not failed) and carries on by itself later.
    #[test]
    fn a_long_break_parks_the_file_and_it_carries_on_by_itself() {
        let (mut b, id) = big();
        for round in 0..TRIES {
            let s = one(&mut b, 100.0 * round as f64);
            assert!(s.url.starts_with("api/files/uploads?"));
            b.answer(id, reply(500, serde_json::json!({})), 100.0 * round as f64);
        }
        assert_eq!((b.resumable(), b.failed()), (1, 0));
        let t = 100.0 * (TRIES - 1) as f64;
        assert!(b.next_to_send(t + 1.0).is_empty(), "waits");
        assert!(one(&mut b, t + PARKED_RETRY + 1.0).url.starts_with("api/files/uploads?"));
    }

    /// Card 675: a big file for a folder that takes nothing from me any more says so, in the
    /// server's words; it does not wait to resume for ever.
    #[test]
    fn a_big_file_that_is_refused_says_why_instead_of_waiting() {
        for (code, words) in [(403, "You can only view that."), (404, "no such folder")] {
            let (mut b, id) = big();
            one(&mut b, 0.0);
            b.answer(id, reply(code, serde_json::json!({"error": words})), 0.0);
            assert_eq!((b.resumable(), b.failed()), (0, 1), "{code}");
            assert_eq!(b.items[0].status, Status::Failed(words.into()));
        }
    }

    /// The server's part does not match (its bytes differ, or another size): that part is deleted
    /// and the file starts again from 0; a piece missing at the server is sent again instead.
    #[test]
    fn a_mismatch_restarts_the_file_and_a_missing_piece_is_sent_again() {
        let (mut b, id) = big();
        one(&mut b, 0.0);
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 4, "size": 10})), 0.0);
        assert_eq!(one(&mut b, 0.0).url, "api/files/uploads/u1?offset=4");
        // The server has fewer bytes than that (a piece went missing): from its offset.
        b.answer(id, reply(409, serde_json::json!({"error": "a piece is missing before this one", "upload": "u1", "offset": 0, "size": 10})), 0.0);
        assert_eq!(one(&mut b, 0.0).url, "api/files/uploads/u1?offset=0");
        // Its bytes differ from this file: never appended to; the part goes, the file starts again.
        b.answer(id, reply(409, serde_json::json!({"error": "this piece differs", "upload": "u1", "offset": 4, "size": 10})), 0.0);
        assert_eq!(b.bytes_done(), 0);
        let s = one(&mut b, 0.0);
        assert!(matches!(s.method, Method::Delete));
        assert_eq!(s.url, "api/files/uploads/u1");
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "deleted": true})), 0.0);
        assert!(one(&mut b, 0.0).url.starts_with("api/files/uploads?"));
        // The server's part is for another size: not resumed either.
        b.answer(id, reply(200, serde_json::json!({"upload": "u2", "offset": 6, "size": 12})), 0.0);
        assert_eq!(one(&mut b, 0.0).url, "api/files/uploads/u2");
        b.answer(id, reply(404, serde_json::json!({})), 0.0);
        one(&mut b, 0.0);
        // A third mismatch: it stops with a plain reason instead of going round for ever.
        b.answer(id, reply(200, serde_json::json!({"upload": "u3", "offset": 11, "size": 10})), 0.0);
        assert_eq!(b.failed(), 1);
    }

    /// After a page reload the server's unfinished uploads show as "2 uploads waiting to resume"
    /// with Resume and Cancel; picking the same file again carries it on from the server's offset.
    #[test]
    fn after_a_reload_the_waiting_line_shows_and_the_same_file_resumes() {
        let mut b = UploadBatch { chunk: 4, ..Default::default() };
        let s = b.next_to_send(0.0);
        assert_eq!((s.len(), s[0].url.as_str()), (1, "api/files/uploads"));
        let list = serde_json::json!({"uploads": [
            {"upload": "u1", "key": "ann/Up/big.bin:10:5~old.1", "folder": "ann/Up", "name": "big.bin", "size": 10, "offset": 8},
            {"upload": "u2", "key": "ann/Up/film.mp4:99", "folder": "ann/Up", "name": "film.mp4", "size": 99, "offset": 40},
        ]});
        b.answer(s[0].id, reply(200, list.clone()), 0.0);
        b.answer(s[0].id, reply(200, list), 0.0);
        assert_eq!((b.total(), b.resumable(), b.busy(), b.done()), (2, 2, false, 0), "listed once, not counted as done");
        assert!(b.next_to_send(0.0).is_empty(), "nothing to send without the file");
        let mut h = harness(b);
        h.run();
        h.get_by_label("2 uploads waiting to resume");
        h.get_by_label("Resume").click();
        h.run();
        assert!(h.state_mut().take_want_pick(), "Resume opens the picker");
        // The same file picked again in its own folder: it carries on that upload.
        let mut b = std::mem::take(h.state_mut());
        b.add("ann/Up", "big.bin".into(), (0..10u8).collect(), 5, false);
        assert_eq!((b.total(), b.resumable()), (2, 1));
        let s = one(&mut b, 0.0);
        assert!(
            s.url.starts_with("api/files/uploads?folder=ann%2FUp&name=big.bin&size=10&key=ann%2FUp%2Fbig.bin%3A10%3A5~")
                && s.url.ends_with("&as_is=1"),
            "{}",
            s.url
        );
        b.answer(s.id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10})), 0.0);
        assert_eq!(one(&mut b, 0.0).url, "api/files/uploads/u1?offset=8");
    }

    /// Cancel on the waiting line removes them here and deletes their parts on the server.
    #[test]
    fn cancel_on_the_waiting_line_removes_the_server_parts() {
        let mut b = UploadBatch::default();
        let s = b.next_to_send(0.0);
        let list = serde_json::json!({"uploads": [
            {"upload": "u1", "key": "k1", "folder": "ann", "name": "a.bin", "size": 10, "offset": 8},
            {"upload": "u2", "key": "k2", "folder": "ann", "name": "b.bin", "size": 10, "offset": 4},
        ]});
        b.answer(s[0].id, reply(200, list), 0.0);
        let mut h = harness(b);
        h.run();
        h.get_by_label("Cancel").click();
        h.run();
        let b = h.state_mut();
        assert_eq!(b.total(), 0);
        let s = b.next_to_send(0.0);
        let urls: Vec<_> = s.iter().filter(|s| matches!(s.method, Method::Delete)).map(|s| s.url.as_str()).collect();
        assert_eq!(urls, vec!["api/files/uploads/u1", "api/files/uploads/u2"]);
        assert!(b.next_to_send(0.0).is_empty(), "deleted once");
    }

    /// A file over 20 GB is left out before anything is sent, with a plain message; the rest go.
    #[test]
    fn a_file_over_20_gb_is_refused_before_sending() {
        let mut b = batch(1, 10);
        b.add_item("ann", "huge.mkv".into(), MAX_FILE + 1, 0, None, false);
        b.add_item("ann", "exactly.mkv".into(), MAX_FILE, 0, None, false);
        assert_eq!(b.total(), 2, "huge.mkv is not lined up; 20 GB itself is allowed");
        assert_eq!(b.refused.iter().map(|l| (l.name.as_str(), l.why.as_str())).collect::<Vec<_>>(), [("huge.mkv", TOO_BIG)]);
        let s = b.next_to_send(0.0);
        assert!(s.iter().all(|s| !s.url.contains("huge")));
        let mut h = harness(b);
        h.run();
        h.get_by_label("Left out (over 20 GB, the largest file that can be uploaded): huge.mkv");
    }

    /// A small file keeps the single POST (with the duplicate check).
    #[test]
    fn a_small_file_keeps_the_single_post() {
        let mut b = batch(1, 10);
        let s = one(&mut b, 0.0);
        assert_eq!(s.url, "api/files?name=p0.jpg&folder=ann%2FTrip&as_is=1&skip_dup=1");
        assert_eq!(s.body.map(|b| b.len()), Some(10));
    }

    // ---- Card 193 S4 data review: never a different file onto another file's bytes.

    /// The server holds bytes from an earlier page: the ranges it names are sent again first
    /// (from this file); when they differ the file starts again from 0, never appended to.
    #[test]
    fn a_different_file_with_the_same_name_and_size_starts_again_from_zero() {
        let (mut b, id) = big();
        one(&mut b, 0.0);
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10, "check": [[0, 2], [6, 2]]})), 0.0);
        assert_eq!(b.bytes_done(), 8);
        let s = one(&mut b, 0.0);
        assert_eq!((s.url.as_str(), s.body.as_deref()), ("api/files/uploads/u1?offset=0&check=1", Some(&[0u8, 1][..])));
        // The server's bytes there are another file's: it deleted that part.
        b.answer(id, reply(409, serde_json::json!({"error": "different file", "upload": "u1", "offset": 0, "size": 10, "restart": true})), 0.0);
        assert_eq!(b.bytes_done(), 0);
        let s = one(&mut b, 0.0);
        assert!(matches!(s.method, Method::Delete));
        b.answer(id, reply(404, serde_json::json!({})), 0.0);
        assert!(one(&mut b, 0.0).url.starts_with("api/files/uploads?"));
        b.answer(id, reply(200, serde_json::json!({"upload": "u2", "offset": 0, "size": 10})), 0.0);
        assert_eq!(one(&mut b, 0.0).url, "api/files/uploads/u2?offset=0", "from 0, nothing carried on");
    }

    /// The same file: each range the server asks for matches, then it carries on from the
    /// server's offset. A range outside what the server holds is not trusted: start again.
    #[test]
    fn the_same_file_proves_the_held_bytes_then_carries_on() {
        let (mut b, id) = big();
        one(&mut b, 0.0);
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10, "check": [[0, 2], [6, 2]]})), 0.0);
        one(&mut b, 0.0);
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10, "check": [[6, 2]]})), 0.0);
        let s = one(&mut b, 0.0);
        assert_eq!((s.url.as_str(), s.body.as_deref()), ("api/files/uploads/u1?offset=6&check=1", Some(&[6u8, 7][..])));
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 8, "size": 10, "check": []})), 0.0);
        let s = one(&mut b, 0.0);
        assert_eq!((s.url.as_str(), s.body.as_deref()), ("api/files/uploads/u1?offset=8", Some(&[8u8, 9][..])));
        // Another file: the server names a range past what it holds.
        let (mut b, id) = big();
        one(&mut b, 0.0);
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 4, "size": 10, "check": [[2, 4]]})), 0.0);
        assert!(matches!(one(&mut b, 0.0).method, Method::Delete));
    }

    /// A file picked in another folder never resumes a waiting upload of the same name and
    /// size: it is a new upload into the folder shown, and the waiting one stays where it was.
    #[test]
    fn a_file_picked_in_another_folder_does_not_resume_a_waiting_one() {
        let mut b = UploadBatch { chunk: 4, ..Default::default() };
        let s = b.next_to_send(0.0);
        let list = serde_json::json!({"uploads": [
            {"upload": "u1", "key": "ann/Trip/big.bin:10:0", "folder": "ann/Trip", "name": "big.bin", "size": 10, "offset": 8},
        ]});
        b.answer(s[0].id, reply(200, list), 0.0);
        b.add("ann/Up", "big.bin".into(), (0..10u8).collect(), 0, false);
        assert_eq!((b.total(), b.resumable()), (2, 1));
        let s = one(&mut b, 0.0);
        assert!(s.url.starts_with("api/files/uploads?folder=ann%2FUp&"), "{}", s.url);
        assert!(s.url.contains("key=ann%2FUp%2Fbig.bin%3A10%3A0"), "{}", s.url);
    }

    /// Card 193 S4 data review 2, question 3: a file whose modified date is unknown (0) never
    /// resumes a waiting upload, even with the same folder, name and size: it starts from 0.
    #[test]
    fn a_file_with_no_date_never_resumes() {
        let mut b = UploadBatch { chunk: 4, ..Default::default() };
        let s = b.next_to_send(0.0);
        let list = serde_json::json!({"uploads": [
            {"upload": "u1", "key": "ann/Up/big.bin:10:0~old.1", "folder": "ann/Up", "name": "big.bin", "size": 10, "offset": 8},
        ]});
        b.answer(s[0].id, reply(200, list), 0.0);
        b.add("ann/Up", "big.bin".into(), (0..10u8).collect(), 0, false);
        assert_eq!((b.total(), b.resumable()), (2, 1), "a new upload, the waiting one untouched");
        let s = one(&mut b, 0.0);
        assert!(s.url.starts_with("api/files/uploads?folder=ann%2FUp&name=big.bin&"), "{}", s.url);
    }

    /// Card 193 S4 data review 2, blockers 1 + 2: one drop with two same-name, same-size files
    /// from different source folders. Each keeps its own date, and they never share a part on the
    /// server (each item has its own server key), even when the dates are the same too. The
    /// noted dates are taken, never left behind for a later file.
    #[test]
    fn two_same_name_same_size_files_in_one_drop_never_share_a_part() {
        for (d1, d2) in [(111, 222), (111, 111)] {
            let mut b = UploadBatch { chunk: 4, tab: "t1".into(), ..Default::default() };
            let s = b.next_to_send(0.0);
            b.answer(s[0].id, reply(200, serde_json::json!({"uploads": []})), 0.0);
            b.add("ann/Trip", "DSC00001.ARW".into(), vec![1; 10], d1, false);
            b.add("ann/Trip", "DSC00001.ARW".into(), vec![2; 10], d2, false);
            let dates: Vec<u64> = b.items.iter().map(|u| u.modified).collect();
            assert_eq!(dates, vec![d1, d2], "each file keeps its own date");
            let urls: Vec<String> = b.next_to_send(0.0).into_iter().map(|s| s.url).filter(|u| u.starts_with("api/files/uploads?folder")).collect();
            assert_eq!(urls.len(), 2, "{urls:?}");
            assert_ne!(urls[0], urls[1], "two parts, never one");
        }
    }

    /// Same folder, name and size but another last-modified date: the file changed, so it starts
    /// again from 0 and the old part is deleted (James, card 193 Q2); the same date resumes.
    #[test]
    fn a_changed_date_starts_again_and_the_same_date_resumes() {
        let mut b = UploadBatch { chunk: 4, ..Default::default() };
        let s = b.next_to_send(0.0);
        let list = serde_json::json!({"uploads": [
            {"upload": "u1", "key": "ann/Up/a.bin:10:111", "folder": "ann/Up", "name": "a.bin", "size": 10, "offset": 8},
            {"upload": "u2", "key": "ann/Up/b.bin:10:222", "folder": "ann/Up", "name": "b.bin", "size": 10, "offset": 8},
        ]});
        b.answer(s[0].id, reply(200, list), 0.0);
        b.add("ann/Up", "a.bin".into(), (0..10u8).collect(), 999, false);
        b.add("ann/Up", "b.bin".into(), (0..10u8).collect(), 222, false);
        assert_eq!((b.total(), b.resumable()), (2, 0));
        let urls: Vec<String> = b.next_to_send(0.0).into_iter().map(|s| s.url).collect();
        assert!(urls.contains(&"api/files/uploads/u1".to_string()), "the changed file's old part goes: {urls:?}");
        assert!(urls.iter().any(|u| u.contains("key=ann%2FUp%2Fa.bin%3A10%3A999")), "{urls:?}");
        assert!(urls.iter().any(|u| u.contains("key=ann%2FUp%2Fb.bin%3A10%3A222")), "{urls:?}");
        assert!(!urls.contains(&"api/files/uploads/u2".to_string()), "{urls:?}");
    }

    /// Two tabs: the server answers 423 while another tab is sending that part; this one waits
    /// and asks again later (never adds to it).
    #[test]
    fn another_tab_sending_the_part_makes_this_one_wait() {
        let (mut b, id) = big();
        b.tab = "t2".into();
        let s = one(&mut b, 0.0);
        assert!(s.url.ends_with("&tab=t2"), "{}", s.url);
        b.answer(id, reply(423, serde_json::json!({"error": "this file is being sent from another tab"})), 0.0);
        assert!(b.next_to_send(0.5).is_empty(), "waits");
        assert_eq!((b.failed(), b.done()), (0, 0));
        assert!(one(&mut b, 10.0).url.starts_with("api/files/uploads?"));
    }

    // ---- Card 193 S4 data review 3: the date goes with the bytes, never through a shared list.

    /// A batch whose server lists one waiting part of "big.bin" (10 bytes, dated 111) in "ann".
    fn waiting_big() -> UploadBatch {
        let mut b = UploadBatch { chunk: 4, tab: "t1".into(), ..Default::default() };
        let s = b.next_to_send(0.0);
        let list = serde_json::json!({"uploads": [
            {"upload": "u1", "key": "ann/big.bin:10:111~old.1", "folder": "ann", "name": "big.bin", "size": 10, "offset": 8},
        ]});
        b.answer(s[0].id, reply(200, list), 0.0);
        b
    }

    /// A refused drop (no folder to put it in) takes its date with it: the next file with the
    /// same name and size, dateless or with its own date, never gets it.
    #[test]
    fn a_refused_drops_date_never_reaches_the_next_same_file() {
        let ctx = egui::Context::default();
        let mut home = super::super::Home::default();
        // No My files folder for this account, and no folder shown: nowhere to put the file.
        home.my_files_library = Some(None);
        home.upload(&ctx, "big.bin".into(), (0..10u8).collect(), 111);
        assert!(home.error.is_some(), "refused: nowhere to put it");
        assert_eq!(home.uploads.total(), 0);
        home.view = Some(super::super::View::Mine("ann".into()));
        home.uploads = waiting_big();
        // A pasted (dateless) file and a file with its own date: neither resumes the waiting part.
        home.upload(&ctx, "big.bin".into(), (0..10u8).collect(), 0);
        home.upload(&ctx, "big.bin".into(), (0..10u8).collect(), 222);
        let dates: Vec<u64> = home.uploads.items.iter().filter(|u| u.status == Status::Waiting).map(|u| u.modified).collect();
        assert_eq!(dates, vec![0, 222], "each its own date, never 111");
        let urls: Vec<String> = home.uploads.next_to_send(0.0).into_iter().map(|s| s.url).collect();
        assert!(urls.iter().all(|u| !u.contains("%3A10%3A111")), "{urls:?}");
    }

    /// Each path hands over its own file's date: Home::upload, a picked or dropped file
    /// (Home::take_files) and the Photos picker; two same-name, same-size files
    /// arriving in one frame by different paths keep their own dates.
    #[test]
    fn each_path_passes_its_own_date_and_one_frame_keeps_them_apart() {
        let ctx = egui::Context::default();
        let mut home = super::super::Home { view: Some(super::super::View::Mine("ann".into())), ..Default::default() };
        pick_into(&mut home, &ctx, "ann", crate::store::PickedFile::here("a.bin".into(), Some(vec![1; 10]), 7));
        home.upload(&ctx, "a.bin".into(), vec![2; 10], 9);
        take_reads(&mut home);
        let dates: Vec<(Vec<u8>, u64)> = home.uploads.items.iter().map(|u| (u.bytes.as_deref().unwrap()[..1].to_vec(), u.modified)).collect();
        assert_eq!(dates, vec![(vec![1], 7), (vec![2], 9)]);
        let mut p = super::super::photos::PhotoMode::default();
        p.upload_add("ann/Trip", "a.jpg".into(), vec![0; 10], 5);
        assert_eq!(p.up.batch.items[0].modified, 5);
    }

    /// Card 675: a file read after the server's list came carries on the upload that waited for it,
    /// and counts once; an unreadable one leaves that upload waiting.
    #[test]
    fn a_waiting_upload_and_the_file_being_read_for_it_are_one() {
        let mut b = waiting_big();
        let id = b.expect_resumed("big.bin", 10, 111, false).expect("the upload waits for it");
        assert_eq!((b.total(), b.reading(), b.resumable()), (1, 1, 0));
        b.read(id, None, None);
        assert_eq!((b.total(), b.reading(), b.resumable(), b.refused.len()), (1, 0, 1, 1));
        let id = b.expect_resumed("big.bin", 10, 111, false).unwrap();
        b.read(id, Some((0..10u8).collect()), None);
        assert_eq!((b.total(), b.items[0].status.clone(), b.items[0].step.clone()), (1, Status::Waiting, Step::Start));
        // Picked before the list came.
        let mut b = UploadBatch::default();
        let id = b.expect("ann", "big.bin", "big.bin", 10, 111, false).unwrap();
        let s = b.next_to_send(0.0);
        let list = serde_json::json!({"uploads": [{"upload": "u1", "key": "ann/big.bin:10:111~old.1", "folder": "ann", "name": "big.bin", "size": 10, "offset": 8}]});
        b.answer(s[0].id, reply(200, list), 0.0);
        b.read(id, Some((0..10u8).collect()), None);
        assert_eq!((b.total(), b.resumable(), b.items[0].upload.as_deref()), (1, 0, Some("u1")));
    }

    /// The same name waits in two folders: the very same file goes to its own, a changed one to neither.
    #[test]
    fn a_resumed_file_never_goes_to_another_uploads_folder() {
        let mut b = waiting_big();
        b.items[0].key = "ann/A/big.bin:10:111".into();
        let other = Item {
            status: Status::WaitingToResume,
            earlier: true,
            key: "ann/B/big.bin:10:222".into(),
            upload: Some("u2".into()),
            ..Item::new(900, "ann/B", "big.bin".into(), 10)
        };
        b.items.push(other);
        assert!(b.expect_resumed("big.bin", 10, 333, false).is_none());
        assert_eq!(b.refused.last().map(|l| l.why.as_str()), Some(WHICH_ONE));
        assert_eq!(b.expect_resumed("big.bin", 10, 222, false), Some(900));
    }

    /// The page after a reload, with these unfinished uploads on the server (key, folder, size).
    fn listed(uploads: &[(&str, &str, u64)]) -> UploadBatch {
        let mut b = UploadBatch::default();
        let ask = b.next_to_send(0.0);
        let up = |(i, (key, folder, size)): (usize, &(&str, &str, u64))| serde_json::json!({"upload": format!("u{i}"), "key": key, "folder": folder, "name": "big.bin", "size": size, "offset": 4});
        let list: Vec<_> = uploads.iter().enumerate().map(up).collect();
        b.answer(ask[0].id, reply(200, serde_json::json!({"uploads": list})), 0.0);
        b
    }

    /// The person was taken out of the shared drive an upload was going to: the server lists it
    /// without its folder and key. Its file goes nowhere, least of all loose into My files, and not
    /// to another upload's folder either.
    #[test]
    fn an_upload_whose_folder_is_not_named_takes_no_file() {
        let hidden = ("", "", 10);
        for (uploads, date) in [(vec![hidden], 111), (vec![hidden], 0), (vec![hidden, ("ann/A/big.bin:10:222~old.1", "ann/A", 10)], 111)] {
            let mut b = listed(&uploads);
            assert_eq!(b.expect_resumed("big.bin", 10, date, false), None, "{uploads:?}");
            assert_eq!(b.refused.last().map(|l| l.why.as_str()), Some("the folder it was going to is no longer open to you"));
            assert_eq!((b.resumable(), b.reading()), (uploads.len(), 0));
        }
        // The very file of the other upload still goes on in that one's folder.
        let mut b = listed(&[hidden, ("ann/A/big.bin:10:222~old.1", "ann/A", 10)]);
        let id = b.expect_resumed("big.bin", 10, 222, false).expect("that upload waits for it");
        assert_eq!(b.items.iter().find(|u| u.id == id).map(|u| u.folder.as_str()), Some("ann/A"));
        // A pick or drop for a folder, before or after the list came, never becomes the hidden one.
        let mut b = listed(&[hidden]);
        let id = b.expect("ann", "big.bin", "big.bin", 10, 111, false).unwrap();
        b.read(id, Some((0..10u8).collect()), None);
        assert_eq!((b.resumable(), b.items.last().map(|u| u.folder.as_str())), (1, Some("ann")));
    }

    /// Without accounts the top folder is "" and the key names it: that upload carries on there.
    #[test]
    fn an_upload_into_the_top_folder_without_accounts_resumes() {
        for (date, same) in [(111, true), (222, false)] {
            let mut b = listed(&[("/big.bin:10:111~old.1", "", 10)]);
            let id = b.expect_resumed("big.bin", 10, date, false).expect("it goes on, or starts again there");
            b.read(id, Some((0..10u8).collect()), None);
            assert!(b.refused.is_empty());
            let u = b.items.iter().find(|u| u.bytes.is_some()).unwrap();
            assert_eq!((u.folder.as_str(), u.upload.is_some()), ("", same));
        }
    }

    #[test]
    fn a_file_left_out_and_uploaded_later_leaves_the_list() {
        let mut b = UploadBatch { listed: true, ..Default::default() };
        for name in ["a.txt", "b.txt"] {
            let id = b.expect("ann", name, name, 5, 7, false).unwrap();
            b.read(id, None, None);
        }
        b.add("ann/Other", "a.txt".into(), vec![1; 5], 7, false);
        b.add("ann", "a.txt".into(), vec![1; 5], 7, false);
        let s = b.next_to_send(0.0);
        b.answer(s[0].id, saved(), 0.0);
        assert_eq!(b.refused.len(), 2, "that was another folder");
        b.answer(s[1].id, saved(), 0.0);
        assert_eq!(b.refused.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["b.txt"]);
    }

    #[test]
    fn a_big_file_with_no_room_on_the_server_says_so() {
        let mut b = UploadBatch { listed: true, chunk: 4, ..Default::default() };
        b.add("ann", "big.bin".into(), vec![1; 10], 7, false);
        let s = b.next_to_send(0.0);
        b.answer(s[0].id, reply(507, serde_json::json!({"error": "not enough space on the server"})), 0.0);
        assert_eq!(b.items[0].status, Status::Failed("not enough space on the server".into()));
    }

    /// Item 3: a dateless file leaves a dated file's waiting part alone and starts fresh.
    #[test]
    fn a_dateless_file_never_deletes_a_dated_waiting_part() {
        let mut b = waiting_big();
        b.add("ann", "big.bin".into(), (0..10u8).collect(), 0, false);
        assert_eq!((b.total(), b.resumable()), (2, 1), "the waiting one stays");
        let s = b.next_to_send(0.0);
        assert!(s.iter().all(|s| !matches!(s.method, Method::Delete)), "nothing deleted");
        assert!(s.iter().any(|s| s.url.contains("key=ann%2Fbig.bin%3A10%3A0~")), "its own key");
    }

    /// Item 2: Cancel right after a reload gets 423 while the old page's lease runs: the delete is
    /// tried again later; if it is still refused, the bar says so (never silently left).
    #[test]
    fn a_refused_cancel_is_tried_again_then_told() {
        let mut b = waiting_big();
        b.cancel_waiting_to_resume();
        let busy = || reply(423, serde_json::json!({"error": "this file is being sent from another tab"}));
        let s = b.next_to_send(0.0);
        assert_eq!((s.len(), s[0].url.as_str()), (1, "api/files/uploads/u1?tab=t1"));
        b.answer(s[0].id, busy(), 0.0);
        assert!(b.next_to_send(1.0).is_empty() && b.retry_pending(1.0), "waits for the lease");
        let s = b.next_to_send(DROP_WAIT);
        assert_eq!(s.len(), 1, "tried again");
        b.answer(s[0].id, reply(200, serde_json::json!({})), DROP_WAIT);
        assert!(!b.retry_pending(DROP_WAIT * 10.0) && !b.drop_failed, "deleted");
        // Refused every time: told.
        let mut b = waiting_big();
        b.cancel_waiting_to_resume();
        let mut now = 0.0;
        for _ in 0..DROP_TRIES {
            // The list of unfinished uploads is asked for once more on the way.
            let s: Vec<Send> = b.next_to_send(now).into_iter().filter(|s| s.method == Method::Delete).collect();
            assert_eq!(s.len(), 1);
            b.answer(s[0].id, busy(), now);
            now += DROP_WAIT;
        }
        assert!(b.drop_failed && b.next_to_send(now * 2.0).is_empty());
        let mut h = harness(b);
        h.run();
        h.get_by_label(DROP_FAILED);
    }

    /// Click-by-label (label_targets.rs): the uploads panel's "Cancel" link registers no test-hook target, yet the hook's `targets`
    /// lists it by its label, at the link's own spot, and clicking there cancels the uploads.
    #[test]
    fn an_unregistered_link_is_clickable_by_its_label() {
        let mut b = UploadBatch::default();
        for i in 0..3 {
            b.add("ann/Trip", format!("p{i}.jpg"), vec![0; 10], 0, true);
        }
        let mut h = harness(b);
        crate::label_targets::install(&h.ctx);
        h.run();
        let t = crate::house::targets(&h.ctx);
        let at = t.get("Cancel").and_then(|v| v.as_array()).expect("Cancel is listed by label");
        let (x, y) = (at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
        let rect = h.get_by_label("Cancel").rect();
        assert!(rect.contains(egui::pos2(x, y)), "the spot {x},{y} is on the link {rect:?}");
        // A real click at that spot, as the browser scripts do.
        h.event(egui::Event::PointerMoved(egui::pos2(x, y)));
        h.run();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: egui::pos2(x, y),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.run();
        }
        assert_eq!(h.state().total(), 0, "Cancel dropped the waiting uploads");
    }
}
