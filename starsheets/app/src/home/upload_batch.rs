//! One overall upload progress for everything that is sent from this device (card 193, slice 3):
//! Photos > Upload, Drive > Upload and Drive > Upload folder all fill ONE [`UploadBatch`] and draw
//! it with the same bar ([`UploadBatch::show`]). The model is plain data (no egui, no network), so
//! it is tested without a screen. Two at a time, a failed file is tried again a few times and then
//! waits for "Retry".
//!
//! Slice 4 (resume): a file bigger than one piece ([`CHUNK`]) goes in pieces through the server's
//! resumable uploads (`POST api/files/uploads` -> `{upload, offset, size}`, `PUT
//! api/files/uploads/ID?offset=N`, crates/server/src/store/uploads.rs), named by a key made from its
//! folder, name and size. After a dropped connection the file asks the server again how far it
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

const AT_ONCE: usize = 2;
const TRIES: u32 = 3;
/// Most failed files listed by name; the rest are counted ("and 40 more").
const FAILED_SHOWN: usize = 20;
/// One piece of a big file (the server takes up to 200 MB per request; small pieces keep each
/// write short and a break costs little).
pub(in crate::home) const CHUNK: usize = 8 * 1024 * 1024;
/// The largest file (James, card 193 Q5: every type; the server's `MAX_UPLOAD_BYTES`).
pub(in crate::home) const MAX_FILE: u64 = 20 * 1000 * 1000 * 1000;
/// How often a file starts again from 0 after the server's part did not match, before it fails.
const RESTARTS: u32 = 2;
/// A big file whose tries ran out waits this long, then carries on by itself.
const PARKED_RETRY: f64 = 30.0;
/// Answer ids of the calls that are not one file's: the list of unfinished uploads, a Cancel's delete.
const LIST: usize = usize::MAX;
const DROPPED: usize = usize::MAX - 1;

/// The next request for a file.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    /// The old single POST (a file of one piece or less).
    Whole,
    /// Ask the server for this key's upload and how far it got.
    Start,
    /// Send the piece at this offset of this upload.
    Piece(String, u64),
    /// Delete the server's part (it did not match), then start again from 0.
    Drop(String),
}

/// The key the server finds a file's upload by again (also after a reload): folder, name, size.
pub(in crate::home) fn key_of(folder: &str, name: &str, size: u64) -> String {
    format!("{folder}/{name}:{size}")
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) enum Status {
    Waiting,
    Sending,
    Done,
    /// Not sent: the same file is already there.
    Skipped,
    Failed(String),
    /// Did not finish when the page was closed; "pick the same files again" carries on (slice 4).
    WaitingToResume,
}

#[derive(Debug)]
pub(in crate::home) struct Item {
    /// Stays the same when other files are removed (answers come back by it).
    pub id: usize,
    pub name: String,
    pub folder: String,
    pub size: u64,
    /// Bytes of this file already at the server (grows chunk by chunk from slice 4).
    sent: u64,
    /// Kept until it is saved, for a retry.
    bytes: Option<Rc<Vec<u8>>>,
    skip_dup: bool,
    pub status: Status,
    pub tries: u32,
    retry_at: f64,
    key: String,
    /// The server's upload, once it named one.
    upload: Option<String>,
    step: Step,
    restarts: u32,
}

/// What the caller must now send (`id` comes back with the answer).
pub(in crate::home) struct Send {
    pub id: usize,
    pub method: Method,
    pub url: String,
    pub body: Option<Vec<u8>>,
}

#[derive(Default)]
pub(in crate::home) struct UploadBatch {
    pub items: Vec<Item>,
    next_id: usize,
    /// Something was saved since the caller last looked at the folder.
    dirty: bool,
    /// The server's list of unfinished uploads was asked for (once, after the page opened).
    listed: bool,
    /// Server parts a Cancel gave up, still to be deleted.
    drops: Vec<String>,
    /// Files left out because they are over [`MAX_FILE`].
    pub refused: Vec<String>,
    /// Resume was pressed for files this page no longer has: the caller opens the picker.
    want_pick: bool,
    /// Piece size (tests use a small one).
    chunk: usize,
}

impl UploadBatch {
    /// Lines a file up. `skip_dup`: the server reports (and does not save) a copy already in the
    /// folder (single-POST files only). A file over [`MAX_FILE`] is left out with a message; the
    /// same file as one waiting to resume (picked again after a reload) carries that one on.
    pub fn add(&mut self, folder: &str, name: String, bytes: Vec<u8>, skip_dup: bool) {
        let size = bytes.len() as u64;
        self.add_item(folder, name, size, Some(Rc::new(bytes)), skip_dup);
    }

    fn piece(&self) -> usize {
        if self.chunk == 0 { CHUNK } else { self.chunk }
    }

    fn add_item(&mut self, folder: &str, name: String, size: u64, bytes: Option<Rc<Vec<u8>>>, skip_dup: bool) {
        if size > MAX_FILE {
            self.refused.push(name);
            return;
        }
        let key = key_of(folder, &name, size);
        if let Some(u) = self
            .items
            .iter_mut()
            .find(|u| u.status == Status::WaitingToResume && u.bytes.is_none() && (u.key == key || (u.name == name && u.size == size)))
        {
            u.bytes = bytes;
            u.status = Status::Waiting;
            u.step = Step::Start;
            (u.tries, u.retry_at, u.restarts) = (0, 0.0, 0);
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let step = if size <= self.piece() as u64 { Step::Whole } else { Step::Start };
        self.items.push(Item {
            id,
            name,
            folder: folder.to_string(),
            size,
            sent: 0,
            bytes,
            skip_dup,
            status: Status::Waiting,
            tries: 0,
            retry_at: 0.0,
            key,
            upload: None,
            step,
            restarts: 0,
        });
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
    /// Still to be sent or being sent now.
    pub fn busy(&self) -> bool {
        self.count(|s| matches!(s, Status::Waiting | Status::Sending)) > 0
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
        if !self.listed {
            self.listed = true;
            out.push(Send { id: LIST, method: Method::Get, url: "api/files/uploads".into(), body: None });
        }
        for up in self.drops.drain(..) {
            out.push(Send { id: DROPPED, method: Method::Delete, url: format!("api/files/uploads/{}", enc(&up)), body: None });
        }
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
            u.status = Status::Sending;
            u.tries += 1;
            sending += 1;
            let (method, url, body) = match &u.step {
                Step::Whole => {
                    let mut url = format!("api/files?name={}&folder={}&as_is=1", enc(&u.name), enc(&u.folder));
                    if u.skip_dup {
                        url.push_str("&skip_dup=1");
                    }
                    (Method::Post, url, Some((*bytes).clone()))
                }
                Step::Start => (
                    Method::Post,
                    format!("api/files/uploads?folder={}&name={}&size={}&key={}&as_is=1", enc(&u.folder), enc(&u.name), u.size, enc(&u.key)),
                    Some(Vec::new()),
                ),
                Step::Piece(up, off) => {
                    let from = (*off as usize).min(bytes.len());
                    let to = (from + piece).min(bytes.len());
                    (Method::Put, format!("api/files/uploads/{}?offset={off}", enc(up)), Some(bytes[from..to].to_vec()))
                }
                Step::Drop(up) => (Method::Delete, format!("api/files/uploads/{}", enc(up)), None),
            };
            out.push(Send { id: u.id, method, url, body });
        }
        out
    }

    /// A file waits for its next try (so the caller keeps asking).
    pub fn retry_pending(&self, now: f64) -> bool {
        self.items.iter().any(|u| matches!(u.status, Status::Waiting | Status::WaitingToResume) && u.retry_at > now)
    }

    /// The server's answer to request `id` (see [`UploadBatch::next_to_send`]).
    pub fn answer(&mut self, id: usize, a: Answer, now: f64) {
        if id == LIST {
            self.listed_answer(a);
            return;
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
            Fail(String),
        }
        let json = |b: &[u8]| serde_json::from_slice::<Json>(b).unwrap_or(Json::Null);
        let said = |c: u16, b: &[u8]| json(b)["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("the server said {c}"));
        let size = u.size;
        let next = match (&u.step, a) {
            (Step::Whole, Ok((200, b))) if json(&b)["duplicate"] == true => Next::Finished(true),
            (Step::Whole, Ok((200 | 201, _))) => Next::Finished(false),
            (Step::Start, Ok((200, b))) => {
                let v = json(&b);
                match (v["upload"].as_str(), v["offset"].as_u64(), v["size"].as_u64()) {
                    // The server's part must be this file's size so far, never more.
                    (Some(up), Some(off), Some(s)) if s == size && off <= size => {
                        u.upload = Some(up.to_string());
                        Next::Go(Step::Piece(up.to_string(), off))
                    }
                    (Some(up), ..) => {
                        u.upload = Some(up.to_string());
                        Next::Restart
                    }
                    _ => Next::Error("the server's answer was not understood".into()),
                }
            }
            (Step::Piece(..), Ok((200 | 201, b))) => {
                let v = json(&b);
                match v["offset"].as_u64() {
                    _ if v["id"].is_string() => Next::Finished(false),
                    Some(off) if off <= size => Next::Go(Step::Piece(u.upload.clone().unwrap_or_default(), off)),
                    Some(_) => Next::Restart,
                    None => Next::Error("the server's answer was not understood".into()),
                }
            }
            (Step::Piece(up, sent), Ok((409, b))) => {
                let v = json(&b);
                match v["offset"].as_u64() {
                    // A piece before this one is missing there: send from where the server is.
                    Some(off) if off < *sent => Next::Go(Step::Piece(up.clone(), off)),
                    // The bytes there differ from this file: start this file again.
                    Some(_) => Next::Restart,
                    None => Next::Error(said(409, &b)),
                }
            }
            // The server's upload is gone (cleared after 24 h): a fresh one from 0.
            (Step::Piece(..), Ok((404 | 410, _))) => {
                u.upload = None;
                Next::Go(Step::Start)
            }
            (_, Ok((413, _))) => Next::Fail("over 20 GB".into()),
            (Step::Drop(_), Ok((200 | 404, _))) => {
                u.upload = None;
                Next::Go(Step::Start)
            }
            (_, Ok((c, b))) => Next::Error(said(c, &b)),
            (_, Err(e)) => Next::Error(e),
        };
        match next {
            Next::Finished(dup) => {
                u.status = if dup { Status::Skipped } else { Status::Done };
                u.sent = u.size;
                u.bytes = None;
                u.upload = None;
                self.dirty |= !dup;
            }
            Next::Go(step) => {
                let off = if let Step::Piece(_, off) = &step { *off } else { 0 };
                if off > u.sent {
                    // It got further: the tries count again from here.
                    u.tries = 0;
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
                if matches!(u.step, Step::Piece(..)) {
                    u.step = Step::Start;
                }
                if u.tries < TRIES {
                    u.status = Status::Waiting;
                    u.retry_at = now + 2.0 * u.tries as f64;
                } else if u.step != Step::Whole && u.bytes.is_some() {
                    u.status = Status::WaitingToResume;
                    u.tries = 0;
                    u.retry_at = now + PARKED_RETRY;
                } else {
                    u.status = Status::Failed(e);
                }
            }
            Next::Fail(e) => u.status = Status::Failed(e),
        }
    }

    /// The server's unfinished uploads (after a reload): each waits to resume, unless it is here.
    fn listed_answer(&mut self, a: Answer) {
        let Ok((200, b)) = a else { return };
        let Ok(v) = serde_json::from_slice::<Json>(&b) else { return };
        for x in v["uploads"].as_array().into_iter().flatten() {
            let (Some(up), Some(size)) = (x["upload"].as_str(), x["size"].as_u64()) else { continue };
            let key = x["key"].as_str().unwrap_or("").to_string();
            if self.items.iter().any(|u| u.upload.as_deref() == Some(up) || (!key.is_empty() && u.key == key)) {
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            self.items.push(Item {
                id,
                name: x["name"].as_str().unwrap_or("").to_string(),
                folder: x["folder"].as_str().unwrap_or("").to_string(),
                size,
                sent: x["offset"].as_u64().unwrap_or(0).min(size),
                bytes: None,
                skip_dup: false,
                status: Status::WaitingToResume,
                tries: 0,
                retry_at: 0.0,
                key,
                upload: Some(up.to_string()),
                step: Step::Start,
                restarts: 0,
            });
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
                if u.bytes.is_some() {
                    u.status = Status::Waiting;
                    (u.tries, u.retry_at) = (0, 0.0);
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
            u.tries = 0;
            u.retry_at = 0.0;
            u.restarts = 0;
        }
    }

    /// Drops the files `gone` picks; their parts on the server are deleted.
    fn drop_where(&mut self, gone: impl Fn(&Status) -> bool) {
        let mut drops = Vec::new();
        self.items.retain(|u| {
            let go = gone(&u.status);
            if go && let Some(up) = &u.upload {
                drops.push(up.clone());
            }
            !go
        });
        self.drops.extend(drops);
    }

    /// Cancel: files not started and files waiting to resume are dropped (with their server
    /// parts); a file being sent finishes.
    pub fn cancel(&mut self) {
        self.drop_where(|s| matches!(s, Status::Waiting | Status::WaitingToResume));
    }

    /// The Cancel on the "waiting to resume" line: only those (their server parts are deleted).
    pub fn cancel_waiting_to_resume(&mut self) {
        self.drop_where(|s| *s == Status::WaitingToResume);
    }

    /// Clear: the finished lines and the left-out message go, failed files and unfinished uploads stay.
    pub fn clear(&mut self) {
        self.items.retain(|u| matches!(u.status, Status::Failed(_) | Status::WaitingToResume));
        self.refused.clear();
    }

    /// True once after files were saved and nothing is left going: the caller lists the folder again.
    pub fn take_saved(&mut self) -> bool {
        if self.dirty && !self.busy() {
            self.dirty = false;
            return true;
        }
        false
    }

    /// Starts what can start. `answer` is called (later, from the network's callback) with the
    /// request's id and the server's answer, and must hand both to [`UploadBatch::answer`].
    pub fn pump(&mut self, ctx: &egui::Context, store: &Backend, now: f64, answer: impl Fn(usize, Answer) + Clone + 'static) {
        for s in self.next_to_send(now) {
            let (answer, id) = (answer.clone(), s.id);
            store.call(ctx, s.method, &s.url, s.body, Box::new(move |a| answer(id, a)));
        }
        if self.retry_pending(now) {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// The one progress bar, used by Photos and Drive alike: "Uploading 4,210 of 15,000", the bar by
    /// bytes, only the files being sent and the failed ones by name (never 15,000 rows).
    pub fn show(&mut self, ui: &mut Ui) {
        if self.items.is_empty() && self.refused.is_empty() {
            return;
        }
        let (total, resumable) = (self.total(), self.resumable());
        let (done, skipped, failed) = (self.done(), self.skipped(), self.failed());
        let busy = self.busy();
        let (mut retry, mut clear, mut cancel) = (None, false, false);
        let (mut resume, mut cancel_resume) = (false, false);
        ui.add_space(house::S);
        house::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut head = if busy {
                format!("Uploading {} of {}", commas(done + skipped + failed), commas(total))
            } else {
                format!("Uploaded {} of {}", commas(done), commas(total))
            };
            if skipped > 0 {
                head.push_str(&format!(" · {} already here", commas(skipped)));
            }
            if failed > 0 {
                head.push_str(&format!(" · {} failed", commas(failed)));
            }
            ui.label(RichText::new(head).size(house::BODY).color(theme::text()));
            ui.add(egui::ProgressBar::new(self.fraction()).desired_height(8.0).fill(super::ACCENT));
            if self.bytes_total() > 0 {
                let words = format!("{} of {}", bytes_words(self.bytes_done()), bytes_words(self.bytes_total()));
                ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
            }
            ui.add_space(house::S);
            for u in self.items.iter().filter(|u| u.status == Status::Sending) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&u.name).size(house::NOTE).color(theme::text()));
                    ui.label(RichText::new("uploading…").size(house::NOTE).color(theme::text_dim()));
                });
            }
            for u in self.items.iter().filter(|u| matches!(u.status, Status::Failed(_))).take(FAILED_SHOWN) {
                let Status::Failed(e) = &u.status else { continue };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&u.name).size(house::NOTE).color(theme::text()));
                    ui.label(RichText::new(format!("failed ({e})")).size(house::NOTE).color(house::ERROR));
                    if ui.add(house::link("Retry")).clicked() {
                        retry = Some(u.id);
                    }
                });
            }
            if failed > FAILED_SHOWN {
                ui.label(RichText::new(format!("and {} more failed", commas(failed - FAILED_SHOWN))).size(house::NOTE).color(house::ERROR));
            }
            if !self.refused.is_empty() {
                let words = format!("Left out (over 20 GB, the largest file that can be uploaded): {}", self.refused.join(", "));
                ui.label(RichText::new(words).size(house::NOTE).color(house::ERROR));
            }
            if resumable > 0 {
                let words = if resumable == 1 {
                    "1 upload waiting to resume".to_string()
                } else {
                    format!("{} uploads waiting to resume", commas(resumable))
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(words).size(house::NOTE).color(theme::text_dim()));
                    if ui.add(house::link("Resume")).clicked() {
                        resume = true;
                    }
                    if ui.add(house::link("Cancel")).clicked() {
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
        if cancel {
            self.cancel();
        }
        if clear {
            self.clear();
        }
    }

    /// The test hook's view of the batch (web test scripts read it).
    #[cfg(target_arch = "wasm32")]
    pub fn test_state(&self) -> Json {
        let name = |s: &Status| match s {
            Status::Waiting => "waiting".to_string(),
            Status::Sending => "sending".to_string(),
            Status::Done => "done".to_string(),
            Status::Skipped => "duplicate".to_string(),
            Status::WaitingToResume => "waiting to resume".to_string(),
            Status::Failed(e) => format!("failed: {e}"),
        };
        serde_json::json!({
            "total": self.total(), "busy": self.busy(), "done": self.done(), "skipped": self.skipped(), "failed": self.failed(),
            "bytes_done": self.bytes_done(), "bytes_total": self.bytes_total(),
            "files": self.items.iter().map(|u| serde_json::json!({"name": u.name, "state": name(&u.status), "tries": u.tries})).collect::<Vec<_>>(),
        })
    }
}

/// 15000 -> "15,000".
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    fn saved() -> Answer {
        Ok((201, b"{}".to_vec()))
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
            b.add("ann/Trip", format!("p{i}.jpg"), vec![0; size], true);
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
            b.answer(s[0].id, Err("down".into()), 100.0 * round as f64);
        }
        assert_eq!((b.failed(), b.busy()), (1, false));
        assert!(b.next_to_send(1000.0).is_empty());
        let id = b.items[0].id;
        b.retry(id);
        assert_eq!(b.next_to_send(1000.0).len(), 1);
        // A wait between tries: not before the time.
        let mut c = batch(1, 10);
        let s = c.next_to_send(0.0);
        c.answer(s[0].id, Err("x".into()), 0.0);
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
        h.get_by_label("p1.jpg");
        assert!(h.query_by_label_contains("p2.jpg").is_none(), "only the file being sent has a line");
        assert!(h.query_by_label_contains("p5000.jpg").is_none());
        h.get_by_label("Cancel");
    }

    #[test]
    fn a_failed_file_shows_with_retry_and_cancel_clears_the_waiting_ones() {
        let mut b = batch(2, 10);
        let s = b.next_to_send(0.0);
        b.answer(s[1].id, saved(), 0.0);
        b.answer(s[0].id, Err("the server said 500".into()), 0.0);
        for r in 1..3 {
            let t = 100.0 * r as f64;
            let again = b.next_to_send(t);
            b.answer(again[0].id, Err("the server said 500".into()), t);
        }
        b.add("ann/Trip", "late.jpg".into(), vec![0; 10], true);
        let mut h = harness(b);
        h.run();
        h.get_by_label_contains("1 failed");
        h.get_by_label("p0.jpg");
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

    /// Drive: Upload puts the file on the same bar Photos uses (no POST of its own any more).
    #[test]
    fn drive_shows_the_bar_for_upload_and_upload_folder() {
        let ctx = egui::Context::default();
        let mut home = super::super::Home { view: Some(super::super::View::Mine("ann".into())), ..Default::default() };
        home.upload(&ctx, "a.txt".into(), vec![1; 10]);
        home.upload(&ctx, "b.txt".into(), vec![1; 10]);
        // Upload folder hands its files over the same way (its folder part decides the Drive folder).
        home.inbox.borrow_mut().push(super::super::Reply::UploadFiles(vec![("ann/Pics".into(), "c.jpg".into(), vec![1; 5])]));
        let replies: Vec<_> = std::mem::take(&mut *home.inbox.borrow_mut());
        for r in replies {
            if let super::super::Reply::UploadFiles(files) = r {
                for (folder, name, bytes) in files {
                    home.uploads.add(&folder, name, bytes, false);
                }
            }
        }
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
        b.add("ann/Up", "big.bin".into(), (0..10u8).collect(), false);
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
        assert_eq!(s.url, "api/files/uploads?folder=ann%2FUp&name=big.bin&size=10&key=ann%2FUp%2Fbig.bin%3A10&as_is=1");
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 0, "size": 10})), 0.0);
        let s = one(&mut b, 0.0);
        assert_eq!((s.url.as_str(), s.body.as_deref()), ("api/files/uploads/u1?offset=0", Some(&[0u8, 1, 2, 3][..])));
        b.answer(id, reply(200, serde_json::json!({"upload": "u1", "offset": 4, "size": 10})), 0.0);
        assert_eq!(b.bytes_done(), 4);
        let s = one(&mut b, 0.0);
        assert_eq!(s.url, "api/files/uploads/u1?offset=4");
        // The connection drops: the answer is lost (the piece did arrive at the server).
        b.answer(id, Err("network down".into()), 1.0);
        assert!(b.next_to_send(1.5).is_empty(), "waits a moment");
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
            b.answer(id, Err("offline".into()), 100.0 * round as f64);
        }
        assert_eq!((b.resumable(), b.failed()), (1, 0));
        let t = 100.0 * (TRIES - 1) as f64;
        assert!(b.next_to_send(t + 1.0).is_empty(), "waits");
        assert!(one(&mut b, t + PARKED_RETRY + 1.0).url.starts_with("api/files/uploads?"));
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
            {"upload": "u1", "key": "ann/Up/big.bin:10", "folder": "ann/Up", "name": "big.bin", "size": 10, "offset": 8},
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
        // The same file picked again (another folder shown): it carries on that upload.
        let mut b = std::mem::take(h.state_mut());
        b.add("ann", "big.bin".into(), (0..10u8).collect(), false);
        assert_eq!((b.total(), b.resumable()), (2, 1));
        let s = one(&mut b, 0.0);
        assert_eq!(s.url, "api/files/uploads?folder=ann%2FUp&name=big.bin&size=10&key=ann%2FUp%2Fbig.bin%3A10&as_is=1");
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
        b.add_item("ann", "huge.mkv".into(), MAX_FILE + 1, None, false);
        b.add_item("ann", "exactly.mkv".into(), MAX_FILE, None, false);
        assert_eq!(b.total(), 2, "huge.mkv is not lined up; 20 GB itself is allowed");
        assert_eq!(b.refused, vec!["huge.mkv".to_string()]);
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
}
