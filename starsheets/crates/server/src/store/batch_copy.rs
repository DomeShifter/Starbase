//! Card 586: pictures other people shared, copied into a folder of one's own as one job.
//! `POST api/files/batch {"op": "copy", "folder": "bob/Pictures", "ids": […]}`.
//!
//! What may be copied is decided here, picture by picture: when a chunk is planned, and once more with
//! a new look at who may see what, under the store lock, right before the copy gets its name. In
//! between the bytes go, without the lock, into a hidden name (its stage). Nothing is ever written,
//! renamed or removed where a picture comes from.
//!
//! A picture whose bytes are in that folder already (in a file this person sees there) isn't copied:
//! it is in the job's `there` until the person answers what to do with those
//! ([`Store::answer_there`]). Another picture of the same name gets the next numbered one.
//!
//! While it runs the record's state is [`COPYING`], a word of its own: a version of Starbase from before
//! this job takes every "running" record it doesn't know for one that puts files in the Bin.

use super::*;
use crate::sharing::Access;
use crate::store::transfer::{self, Place};

/// The state of a copy job that isn't over.
pub(super) const COPYING: &str = "copying";
/// A chunk ends at this many bytes (or at [`BIN_CHUNK`] pictures).
const CHUNK_BYTES: u64 = 64 << 20;
/// How often a picture that changes while it is copied is copied again.
const TRIES: u8 = 3;
/// The longest name a disk takes.
const NAME_MAX: usize = 255;

const NOT_FOR_YOU: &str = "You can't copy this one: you can only look at it, or it is no longer shared with you.";
const YOURS: &str = "This one is already yours.";
const UNREADABLE: &str = "It couldn't be read, so it wasn't copied. Try again.";
const EDITS_UNREADABLE: &str = "What was changed about it (its .xmp file) couldn't be read, so it wasn't copied. Try again.";
const CHANGING: &str = "It kept changing while it was being copied. Try again.";
const LONG_NAME: &str = "Its name is too long for that folder.";
const NOT_PUT: &str = "It couldn't be put in that folder. Try again.";
const FOLDER_GONE: &str = "The folder for the copies is gone.";
const ACCOUNT_GONE: &str = "The account this was copied for is gone.";
const UNREAD: &str = "Starbase couldn't read who shares what a moment ago, so the rest wasn't copied. Try again.";
const FULL: &str = "The disk is full, so the rest wasn't copied.";
/// Shown while a job is open and has no thread.
pub(super) const DEAD: &str = "It stopped, and Starbase couldn't save that. The rest is copied the next time Starbase starts.";
const NO_WRITE: &str = "The copies couldn't be written, so the rest wasn't copied. Try again.";

/// The job stops, and this is what the person reads.
#[derive(Debug)]
struct Told {
    why: String,
    /// Not enough space: the bytes needed, and the bytes free for it.
    space: Option<(u64, u64)>,
}
impl std::fmt::Display for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}
impl std::error::Error for Told {}
fn told(why: impl Into<String>) -> io::Error {
    io::Error::other(Told { why: why.into(), space: None })
}
fn told_of(e: &io::Error) -> Option<&Told> {
    e.get_ref().and_then(|e| e.downcast_ref())
}

/// The same as an answer to a request.
fn refused(e: io::Error) -> Bad {
    match told_of(&e) {
        Some(t) => Bad::new(if t.why == UNREAD { 503 } else { 409 }, t.why.clone()),
        None => e.into(),
    }
}

/// What a job that stopped with `e` says; how much space was missing goes into its record.
pub(super) fn words(e: &io::Error, rec: &mut Value) -> String {
    if let Some((needed, free)) = told_of(e).and_then(|t| t.space) {
        rec["needed"] = json!(needed);
        rec["free"] = json!(free);
    }
    if told_of(e).is_some() || failed_reads::is_not_saved(e) {
        return e.to_string();
    }
    format!("Something went wrong: {}.", e.to_string().trim_end_matches('.'))
}

/// What the status of a copy job says besides what every job's does. It put nothing in the Bin and moved
/// nothing, so nobody can take it for a job with an Undo.
pub(super) fn status(rec: &Value, v: &mut Value) {
    let there = rec["there"].as_object().into_iter().flatten().map(|(id, n)| json!({"id": id, "name": n[0], "there_name": n[1]}));
    v["copied"] = v["moved"].clone();
    for k in ["binned", "restored", "moved"] {
        v[k] = json!(0);
    }
    v["there"] = there.collect();
    v["there_n"] = json!(count(rec, "there"));
    v["locked_left"] = json!(count(rec, "locked"));
    for k in ["waiting", "in_photos"] {
        v[k] = json!(rec[k] == json!(true));
    }
    for k in ["needed", "free"].iter().filter(|k| rec[**k].is_u64()) {
        v[*k] = rec[*k].clone();
    }
    let any = |k: &str| v[k].as_array().is_some_and(|a| !a.is_empty());
    let ended = ["done", "failed"].contains(&s(rec, "state"));
    v["to_show"] = json!(ended && rec["seen"] != json!(true) && (any("there") || any("failed") || !s(rec, "message").is_empty()));
}

/// Which file it was that was opened: its disk and number there, size and modified time.
type Seen = (u64, u64, u64, i64, i64);
fn seen(m: &fs::Metadata) -> Seen {
    use std::os::unix::fs::MetadataExt;
    (m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec())
}

/// Why a picture isn't copied.
enum Left {
    /// The person's own, in Locked: only counted.
    Locked,
    Why(&'static str),
}

struct Item {
    id: String,
    path: String,
    stage: String,
}

/// What a planned chunk needs while the store lock is let go.
struct Chunk {
    user: crate::auth::User,
    acc: std::sync::Arc<Access>,
    target: String,
    again: bool,
    items: Vec<Item>,
    /// Every picture not dealt with yet: the first chunk checks that there is room for them.
    rest: Vec<String>,
}

enum Plan {
    Over,
    /// Nothing to copy now, but more to do (or to wait for).
    Later,
    Copy(Box<Chunk>, Place),
}

/// What the copying made of one picture.
enum Got {
    /// In its stage; `twin`: an earlier one of the chunk with the same bytes.
    Staged {
        seen: Seen,
        side: Option<Seen>,
        twin: Option<usize>,
    },
    /// The same bytes are in the folder already, in this file.
    There {
        seen: Seen,
        path: String,
    },
    Why(&'static str),
    Changed,
}

/// What the job's thread remembers from one chunk to the next.
#[derive(Default)]
pub(super) struct Round {
    /// The files of the target folder and their sizes: each is looked at once.
    sizes: HashMap<String, u64>,
    tries: HashMap<String, u8>,
    room_checked: bool,
}

/// The copy jobs of this process that have a thread, or are about to get one. A record that is still open
/// without one can't go on before a restart: nobody waits for it.
static LIVE: std::sync::Mutex<BTreeMap<(PathBuf, String), usize>> = std::sync::Mutex::new(BTreeMap::new());

/// Its job has a thread for as long as this is there, however the thread ends.
pub(super) struct Alive((PathBuf, String));

impl Alive {
    pub(super) fn new(store: &Store, id: &str) -> Alive {
        let key = (store.root.clone(), id.to_string());
        *LIVE.lock().unwrap_or_else(|e| e.into_inner()).entry(key.clone()).or_default() += 1;
        Alive(key)
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = live.get_mut(&self.0) {
            *n -= 1;
            if *n == 0 {
                live.remove(&self.0);
            }
        }
    }
}

/// Also true while a new copy is being recorded ([`STARTING`]): its record is there before its thread.
pub(super) fn alive(store: &Store, id: &str) -> bool {
    let live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    [id, STARTING].iter().any(|k| live.contains_key(&(store.root.clone(), k.to_string())))
}

/// Stands in [`LIVE`] for a copy that has no id yet.
const STARTING: &str = "";

/// Whether the job has dealt with this picture.
fn dealt(rec: &Value, id: &str) -> bool {
    ["results", "failed", "there", "locked"].iter().any(|k| rec[*k].get(id).is_some())
}

fn note(rec: &mut Value, what: &str, id: &str, v: Value) {
    if !rec[what].is_object() {
        rec[what] = json!({});
    }
    rec[what][id] = v;
}

/// How many are in `what`, also once the record was slimmed or the question answered.
pub(super) fn count(rec: &Value, what: &str) -> usize {
    rec[format!("{what}_n")].as_u64().map_or_else(|| rec[what].as_object().map_or(0, Map::len), |n| n as usize)
}

/// The file at `f` from its start and the one at `with`, read in pieces. `stop` (Cancel) ends it: not known to
/// be the same.
fn same_bytes(f: &mut fs::File, with: &mut fs::File, stop: &dyn Fn() -> bool) -> io::Result<bool> {
    use std::io::{Read, Seek};
    f.rewind()?;
    let (mut a, mut b) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        if stop() {
            return Ok(false);
        }
        let n = f.read(&mut a)?;
        if n == 0 {
            return Ok(with.read(&mut b[..1])? == 0);
        }
        match with.read_exact(&mut b[..n]) {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
            r => r?,
        }
        if a[..n] != b[..n] {
            return Ok(false);
        }
    }
}

impl Store {
    /// POST files/batch with `{"op": "copy", …}`; gate.rs has checked that the folder is theirs.
    pub(super) fn start_copy(&self, by: &Caller, v: &Value) -> R<Reply> {
        by.checked()?;
        if by.who.is_empty() {
            return Err(Bad::new(400, "Nothing is shared here: this Starbase has no accounts."));
        }
        let folder = rel(v["folder"].as_str())?;
        let ids = ids_of(v, "ids");
        if ids.is_empty() {
            return Err(Bad::new(400, "no ids"));
        }
        if ids.len() > BATCH_MAX {
            return Err(Bad::new(413, format!("at most {BATCH_MAX} at once")));
        }
        self.need_folder(&folder)?;
        let mut index: Vec<(String, String)> =
            self.folder_index().iter().filter(|(_, p)| **p == folder).map(|(i, p)| (i.clone(), p.clone())).collect();
        if index.is_empty() && folder != by.who {
            index = self.synced_folders()?.into_iter().filter(|(_, p)| *p == folder).collect();
        }
        let to = json!({"folder": folder, "folder_id": index.pop().map(|(id, _)| id)});
        self.create_copy(&by.who, &ids, &to, false)
    }

    /// Records a copy job into the folder `to` = {"folder", "folder_id"} and starts it. `again`: also what
    /// is there already.
    fn create_copy(&self, who: &str, ids: &[String], to: &Value, again: bool) -> R<Reply> {
        crate::photolink::locked_owners(self).map_err(|_| failed_reads::locked_unknown())?;
        let account = crate::auth::account_id(self, who);
        let (_, acc) = self.copier(&json!({"who": who, "account": account}), false).map_err(refused)?;
        let folder = self.copy_target(&json!({"folder": to["folder"], "folder_id": to["folder_id"]}), &acc).map_err(refused)?;
        let turn =
            self.batches().values().filter(|r| s(r, "op") == "copy" && s(r, "who") == who).filter_map(|r| r["turn"].as_u64()).max().unwrap_or(0) + 1;
        let in_photos = acc.photo_in_library(self, &join(&folder, "x.jpg"));
        let extra = json!({
            "state": COPYING, "account": account, "folder": to["folder"], "folder_id": to["folder_id"], "again": again, "turn": turn,
            "there": {}, "locked": {}, "in_photos": in_photos,
        });
        let _starting = Alive::new(self, STARTING);
        let id = self.new_batch(who, "copy", ids, &Map::new(), extra)?;
        let total = self.batch_rec(&id).map_or(0, |r| ids_of(&r, "ids").len());
        self.spawn_batch(&id);
        Ok(Reply::Json(json!({"job": id, "total": total, "in_photos": in_photos}), 202))
    }

    /// POST files/batch/<id>/there `{"again": true or false}`: the answer about the pictures that were in
    /// the folder already. Yes: a job of its own copies exactly those. The question is gone after it, and the
    /// job is seen: a no also says that somebody read what was refused. It is answered once.
    pub(super) fn answer_there(&self, id: &str, mut rec: Value, body: &[u8]) -> R<Reply> {
        let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let again = v["again"].as_bool().ok_or_else(|| Bad::new(400, "send {\"again\": true or false}"))?;
        if s(&rec, "state") == COPYING {
            return Err(Bad::new(409, "It is still copying."));
        }
        let ids: Vec<String> = rec["there"].as_object().into_iter().flatten().map(|(id, _)| id.clone()).collect();
        // Also a no: said twice, or after a yes in another tab, nothing was skipped by it.
        if rec["seen"] == json!(true) || again && ids.is_empty() {
            return Err(Bad::new(409, "That was answered already."));
        }
        // The new job first: a stop in between asks once more, instead of losing the answer.
        let reply =
            if again { self.create_copy(s(&rec, "who"), &ids, &rec, true)? } else { Reply::Json(json!({"ok": true, "skipped": ids.len()}), 200) };
        answered(&mut rec);
        self.save_batch(id, &rec)?;
        Ok(reply)
    }

    /// Cancel for a job that has no thread to see it: closed here.
    pub(super) fn cancel_dead(&self, id: &str, mut rec: Value) -> io::Result<()> {
        if rec["pending"].is_object() {
            self.recover_copy_chunk(&mut rec)?;
        }
        self.close_cancelled(id, rec)
    }

    /// Cancelled: what is copied stays, and nothing is asked any more.
    fn close_cancelled(&self, id: &str, mut rec: Value) -> io::Result<()> {
        answered(&mut rec);
        rec.as_object_mut().map(|o| o.remove("pending"));
        self.close_batch(id, rec, "cancelled", "")
    }

    /// Who the job copies for, and what they may see now: the kept view, or (`fresh`) one made now.
    fn copier(&self, rec: &Value, fresh: bool) -> io::Result<(crate::auth::User, std::sync::Arc<Access>)> {
        let before = failed_reads::count_here();
        let who = s(rec, "who");
        let user = crate::auth::users(self).into_iter().find(|u| u.username == who && crate::auth::account_id(self, who) == s(rec, "account"));
        let view = user.map(|u| {
            let acc = if fresh { std::sync::Arc::new(Access::new(self, true, Some(&u))) } else { Access::cached(self, true, Some(&u), false) };
            (u, acc)
        });
        if failed_reads::count_here() != before {
            return Err(told(UNREAD));
        }
        view.ok_or_else(|| told(ACCOUNT_GONE))
    }

    /// Where the folder for the copies is now, if it still is this person's to add to. `rec`: "folder_id"
    /// (a folder may have moved, and another one be at its old path), or for the top of a space, "folder".
    fn copy_target(&self, rec: &Value, acc: &Access) -> io::Result<String> {
        let folder = match rec["folder_id"].as_str() {
            Some(id) => {
                let at = self.folder_index().get(id).cloned();
                self.records_read()?;
                at
            }
            None => Some(s(rec, "folder").to_string()),
        };
        folder.filter(|f| acc.copies_go_to(f) && self.need_folder(f).is_ok()).ok_or_else(|| {
            told(match count(rec, "results") {
                0 => FOLDER_GONE.to_string(),
                1 => format!("{FOLDER_GONE} 1 copy was already in it."),
                n => format!("{FOLDER_GONE} {n} copies were already in it."),
            })
        })
    }

    /// The path of the job's folder as it is now, for the person to open; where it was if it is gone or no
    /// longer in their own files.
    pub(super) fn copy_folder_now(&self, rec: &Value) -> String {
        let now = rec["folder_id"].as_str().and_then(|id| self.folder_index().get(id).cloned());
        now.filter(|f| space_of(f) == s(rec, "who")).unwrap_or_else(|| s(rec, "folder").to_string())
    }

    /// The path of the picture `id` if this person may copy it.
    fn copy_source(&self, acc: &Access, locked: &HashMap<String, String>, id: &str) -> Result<String, Left> {
        if locked.get(id).is_some_and(|owner| owner == acc.me()) {
            return Err(Left::Locked);
        }
        let Some(path) = acc.file_paths.get(id) else { return Err(Left::Why(NOT_FOR_YOU)) };
        if acc.is_mine(path) && !locked.contains_key(id) {
            return Err(Left::Why(YOURS));
        }
        if !acc.may_copy(id) {
            return Err(Left::Why(NOT_FOR_YOU));
        }
        if self.not_busy(path).is_err() { Err(Left::Why(crate::place::SOMETHING_MOVING)) } else { Ok(path.clone()) }
    }

    /// "Not for you" about a picture in a shared drive is only sure when that drive's record could be read,
    /// and `acc` knows it if I'm in it. Another drive's damaged record says nothing about this picture.
    fn copy_refusals_sure(&self, acc: &Access, refused: &[String]) -> io::Result<()> {
        if refused.is_empty() {
            return Ok(());
        }
        // Not from `acc`: a drive it couldn't read has no pictures there.
        let index = self.raw_index();
        let mut drives: Vec<&str> = refused.iter().filter_map(|id| space_of(index.get(id)?).strip_prefix('+')).collect();
        drives.sort_unstable();
        drives.dedup();
        for id in drives {
            match crate::drives::am_in(self, id, acc.me()) {
                Ok(mine) if !mine || acc.in_my_drive(id) => {}
                _ => return Err(told(UNREAD)),
            }
        }
        Ok(())
    }

    /// Where the hidden files of a job into `target` go: as high above it in the space as a rename from there into
    /// it works ([`crosses`]: tried, as two mounts of one disk look the same), so that giving a copy its name is
    /// a rename, and the folder may move meanwhile.
    fn stage_home(&self, target: &str) -> String {
        let ups = target.match_indices('/').map(|(at, _)| at).filter(|at| *at >= space_of(target).len());
        for at in ups {
            let inside = target[at + 1..].split('/').next().unwrap_or_default();
            if !crosses(&self.full(&join(&target[..at], inside)), &self.full(target)) {
                return target[..at].to_string();
            }
        }
        target.to_string()
    }

    /// One chunk of the copy job `id`. Takes the store lock itself, twice, and copies in between.
    /// Ok(true) = more to do.
    pub(super) fn copy_step(&self, id: &str, round: &mut Round) -> io::Result<bool> {
        let plan = {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            self.copy_plan(id)?
        };
        let (chunk, mut place) = match plan {
            Plan::Over => return Ok(false),
            Plan::Later => return Ok(true),
            Plan::Copy(chunk, place) => (chunk, place),
        };
        crate::photolink::pictures_go_to(self, &chunk.user, &chunk.target);
        let got = self.copy_out(&chunk, &mut place, round);
        #[cfg(test)]
        if place.killed() {
            return Ok(false);
        }
        drop(place);
        let out = got.and_then(|got| {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let out = self.copy_land(id, &chunk, got, round);
            crate::listcache::changed();
            out
        });
        #[cfg(test)]
        if CRASH_AFTER_RECORD.with(std::cell::Cell::get) {
            return out;
        }
        chunk.items.iter().for_each(|i| self.drop_stage(&i.stage));
        out
    }

    fn drop_stage(&self, stage: &str) {
        let f = self.full(stage);
        remove_any(&sidecar_of(&f));
        remove_any(&f);
    }

    /// Under the store lock: what the next chunk copies, written to the record before a byte is.
    fn copy_plan(&self, id: &str) -> io::Result<Plan> {
        let Some(mut rec) = self.batch_rec(id) else {
            return if failed_reads::refuses(&self.batches_path()) { Err(failed_reads::not_saved()) } else { Ok(Plan::Over) };
        };
        if s(&rec, "state") != COPYING {
            return Ok(Plan::Over);
        }
        let ids = ids_of(&rec, "ids");
        let next = (rec["next"].as_u64().unwrap_or(0) as usize).min(ids.len());
        if rec["cancel"] == json!(true) || next == ids.len() {
            if next == ids.len() {
                self.close_batch(id, rec, "done", "")?
            } else {
                self.close_cancelled(id, rec)?
            }
            return Ok(Plan::Over);
        }
        // One person's jobs in turn: the same pictures asked for twice are then there already for the second.
        let turn = rec["turn"].as_u64();
        let earlier =
            |r: &Value| s(r, "state") == COPYING && s(r, "who") == s(&rec, "who") && r["turn"].as_u64() < turn && r["cancel"] != json!(true);
        let mut wait = self.batches().iter().any(|(other, r)| earlier(r) && alive(self, other));
        if !wait {
            let before = failed_reads::count_here();
            let locked = crate::photolink::locked_owners(self).map_err(|_| failed_reads::locked_unknown())?;
            let (user, acc) = self.copier(&rec, false)?;
            let target = self.copy_target(&rec, &acc)?;
            wait = self.not_busy_into(&target).is_err();
            if !wait {
                let (mut items, mut bytes, mut to, mut refused) = (Vec::new(), 0u64, next, Vec::new());
                let home = self.stage_home(&target);
                for (k, fid) in ids.iter().enumerate().skip(next) {
                    if !dealt(&rec, fid) {
                        match self.copy_source(&acc, &locked, fid) {
                            Err(Left::Locked) => note(&mut rec, "locked", fid, json!(true)),
                            Err(Left::Why(why)) => {
                                if why == NOT_FOR_YOU {
                                    refused.push(fid.clone());
                                }
                                note(&mut rec, "failed", fid, json!(why));
                            }
                            Ok(path) => {
                                let size = self.lstat(&path).map_or(0, |m| m.len());
                                if items.len() == BIN_CHUNK || !items.is_empty() && bytes + size > CHUNK_BYTES {
                                    break;
                                }
                                bytes += size;
                                items.push(Item { id: fid.clone(), path, stage: join(&home, &format!(".starbase-moving-{id}-{k}")) });
                            }
                        }
                    }
                    if items.is_empty() {
                        to = k + 1;
                    }
                }
                self.copy_refusals_sure(&acc, &refused)?;
                if failed_reads::count_here() != before {
                    return Err(told(UNREAD));
                }
                rec["next"] = json!(to);
                rec["waiting"] = json!(false);
                if items.is_empty() {
                    self.save_batch(id, &rec)?;
                    return Ok(Plan::Later);
                }
                rec["pending"] = Value::Object(items.iter().map(|i| (i.id.clone(), json!({"stage": i.stage}))).collect());
                rec["chunk"] = json!(true);
                self.save_batch(id, &rec)?;
                let rest = ids[to..].iter().filter(|i| !dealt(&rec, i)).cloned().collect();
                let chunk = Chunk { user, acc, target, again: rec["again"] == json!(true), items, rest };
                return Ok(Plan::Copy(Box::new(chunk), Place::new(self, id)));
            }
        }
        if rec["waiting"] != json!(true) {
            rec["waiting"] = json!(true);
            self.save_batch(id, &rec)?;
        }
        Ok(Plan::Later)
    }

    /// Without the store lock: every picture of the chunk is looked for in the folder, else copied to
    /// its stage. Fewer than asked: cancelled. An error stops the job.
    fn copy_out(&self, chunk: &Chunk, place: &mut Place, round: &mut Round) -> io::Result<Vec<Got>> {
        let mut out: Vec<Got> = Vec::new();
        if !place.wait() {
            return Ok(out);
        }
        if !chunk.again {
            // One that can't be looked at now is no twin.
            let look = |p: &str| self.lstat(p).map_or(u64::MAX, |m| m.len());
            round.sizes =
                in_folder(&chunk.acc, &chunk.target).map(|p| (p.to_string(), round.sizes.get(p).copied().unwrap_or_else(|| look(p)))).collect();
        }
        let size = |p: &str| self.lstat(p).map_or(0, |m| m.len());
        // With the edits file, which is copied too.
        let whole = |p: &str| size(p) + size(&format!("{p}.xmp"));
        let needed: u64 = if round.room_checked {
            chunk.items.iter().map(|i| whole(&i.path)).sum()
        } else {
            let known: HashSet<u64> = round.sizes.values().copied().collect();
            // Only what will be copied counts.
            let copied = chunk.rest.iter().filter(|i| chunk.acc.may_copy(i)).filter_map(|i| chunk.acc.file_paths.get(i));
            copied.filter(|p| !chunk.acc.is_mine(p) && !known.contains(&size(p))).map(|p| whole(p)).sum()
        };
        if let Err(free) = place.room(&self.full(&chunk.target), needed) {
            let why = format!("There isn't enough space: it needs {} and {} is free.", transfer::gb(needed), transfer::gb(free));
            return Err(io::Error::other(Told { why, space: Some((needed, free)) }));
        }
        round.room_checked = true;
        for i in &chunk.items {
            if place.cancelled() {
                break;
            }
            let got = self.copy_one(chunk, i, place, round, &out)?;
            if !matches!(got, Got::Staged { .. }) {
                self.drop_stage(&i.stage);
            }
            out.push(got);
        }
        Ok(out)
    }

    fn copy_one(&self, chunk: &Chunk, i: &Item, place: &Place, round: &Round, before: &[Got]) -> io::Result<Got> {
        use std::io::Seek;
        let Some(mut f) = self.open_safe(&i.path) else { return Ok(Got::Why(UNREADABLE)) };
        let Ok(m) = f.metadata() else { return Ok(Got::Why(UNREADABLE)) };
        let seen_ = seen(&m);
        let mut twin = None;
        if !chunk.again {
            // The first by name, so that the same question names the same file.
            let mut same: Vec<&String> = round.sizes.iter().filter(|(_, n)| **n == m.len()).map(|(p, _)| p).collect();
            same.sort();
            for p in same {
                if self.open_safe(p).is_some_and(|mut w| same_bytes(&mut f, &mut w, &|| place.cancelled()).unwrap_or(false)) {
                    return Ok(Got::There { seen: seen_, path: p.clone() });
                }
            }
            twin = before.iter().zip(&chunk.items).position(|(g, j)| {
                matches!(g, Got::Staged { seen, twin: None, .. } if seen.2 == m.len())
                    && fs::File::open(self.full(&j.stage)).is_ok_and(|mut w| same_bytes(&mut f, &mut w, &|| place.cancelled()).unwrap_or(false))
            });
        }
        let stage = self.full(&i.stage);
        // Ok(Err): the picture itself can't be read, which is its own affair.
        let copy = |f: &mut fs::File, m: &fs::Metadata, to: &Path| -> io::Result<Result<(), ()>> {
            if f.rewind().is_err() {
                return Ok(Err(()));
            }
            match place.copy(f, m, to) {
                Ok(()) => Ok(Ok(())),
                Err((true, _)) => Ok(Err(())),
                Err((false, _)) if place.cancelled() => Ok(Err(())),
                Err((false, e)) => {
                    eprintln!("copy job: {e}");
                    Err(told(if e.raw_os_error() == Some(libc::ENOSPC) { FULL } else { NO_WRITE }))
                }
            }
        };
        if copy(&mut f, &m, &stage)?.is_err() {
            return Ok(Got::Why(UNREADABLE));
        }
        if !f.metadata().is_ok_and(|m| seen(&m) == seen_) {
            return Ok(Got::Changed);
        }
        let side_at = format!("{}.xmp", i.path);
        let side = match self.edits_at(&side_at) {
            Err(()) => return Ok(Got::Why(EDITS_UNREADABLE)),
            Ok(None) => None,
            Ok(Some(_)) => {
                let Some((mut f, m)) = self.open_safe(&side_at).and_then(|f| f.metadata().ok().map(|m| (f, m))) else {
                    return Ok(Got::Why(EDITS_UNREADABLE));
                };
                if copy(&mut f, &m, &sidecar_of(&stage))?.is_err() {
                    return Ok(Got::Why(EDITS_UNREADABLE));
                }
                Some(seen(&m))
            }
        };
        Ok(Got::Staged { seen: seen_, side, twin })
    }

    /// The edits file at `side`: None = there is none (a link or a folder of that name isn't one). Err: the
    /// disk can't say.
    fn edits_at(&self, side: &str) -> Result<Option<Seen>, ()> {
        match self.lstat(side) {
            Ok(m) => Ok(m.is_file().then(|| seen(&m))),
            Err(e) if e.kind() == io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ENAMETOOLONG) => Ok(None),
            Err(_) => Err(()),
        }
    }

    /// Under the store lock again: what was copied gets its name, if the person may still have it and it
    /// still is the picture that was planned.
    fn copy_land(&self, id: &str, chunk: &Chunk, got: Vec<Got>, round: &mut Round) -> io::Result<bool> {
        let _claims = super::claims::Scope::enter();
        // The record as it is now: Cancel may have been pressed since.
        let Some(mut rec) = self.batch_rec(id) else { return Err(failed_reads::not_saved()) };
        let clear = || chunk.items.iter().for_each(|i| self.drop_stage(&i.stage));
        if s(&rec, "state") != COPYING {
            return Ok(false);
        }
        if rec["cancel"] == json!(true) {
            clear();
            self.close_cancelled(id, rec)?;
            return Ok(false);
        }
        let before = failed_reads::count_here();
        let locked = crate::photolink::locked_owners(self).map_err(|_| failed_reads::locked_unknown())?;
        let (_, acc) = self.copier(&rec, true)?;
        let target = self.copy_target(&rec, &acc)?;
        let mut index = self.load_index();
        self.records_read()?;
        if failed_reads::count_here() != before {
            return Err(told(UNREAD));
        }
        let mut tried = |id: &str| {
            let n = round.tries.entry(id.to_string()).or_default();
            *n += 1;
            *n >= TRIES
        };
        // The folder moved, or is moving: the chunk is done again there.
        let here = target == chunk.target && self.not_busy_into(&target).is_ok();
        let listed: HashSet<&str> = in_folder(&acc, &target).collect();
        let (mut refused, mut ready) = (Vec::new(), Vec::new());
        for (k, (i, g)) in chunk.items.iter().zip(got).enumerate().filter(|_| here) {
            let path = match self.copy_source(&acc, &locked, &i.id) {
                Err(Left::Locked) => {
                    note(&mut rec, "locked", &i.id, json!(true));
                    continue;
                }
                Err(Left::Why(why)) => {
                    if why == NOT_FOR_YOU {
                        refused.push(i.id.clone());
                    }
                    note(&mut rec, "failed", &i.id, json!(why));
                    continue;
                }
                Ok(path) => path,
            };
            let still =
                |was: &Seen| path == i.path && self.safe_file(&path).and_then(|f| fs::symlink_metadata(f).ok()).is_some_and(|m| seen(&m) == *was);
            let ok = match &g {
                Got::Why(why) => {
                    note(&mut rec, "failed", &i.id, json!(why));
                    continue;
                }
                Got::Changed => false,
                Got::There { seen, path } => still(seen) && listed.contains(path.as_str()),
                Got::Staged { seen, side, .. } => still(seen) && self.edits_at(&format!("{path}.xmp")) == Ok(*side),
            };
            match g {
                _ if !ok => {
                    if tried(&i.id) {
                        note(&mut rec, "failed", &i.id, json!(CHANGING));
                    }
                }
                Got::There { path, .. } => note(&mut rec, "there", &i.id, json!([base_of(&i.path), base_of(&path)])),
                Got::Staged { seen, side, twin } => ready.push((k, seen.2, side.is_some(), twin)),
                Got::Why(_) | Got::Changed => {}
            }
        }
        self.copy_refusals_sure(&acc, &refused)?;
        // Names, each made on the disk at once so that nobody else takes it.
        let mut planned: Vec<(usize, String, String, u64, bool)> = Vec::new();
        // Of pictures with the same bytes the first one that may go does; the others are there then.
        let (mut twins, mut first) = (Vec::new(), HashMap::new());
        for (k, size, side, twin) in ready {
            let i = &chunk.items[k];
            if let Some(t) = first.get(&twin.unwrap_or(k)) {
                twins.push((k, *t));
                continue;
            }
            let name = base_of(&i.path);
            let (stem, ext) = split_existing(&name);
            let longest = if side { NAME_MAX - ".xmp".len() } else { NAME_MAX };
            let why = match self.reserve_name(&target, &stem, &ext, None) {
                Ok(name) if name.len() <= longest => {
                    planned.push((k, join(&target, &name), random_hex(8), size, side));
                    first.insert(twin.unwrap_or(k), k);
                    continue;
                }
                Ok(name) => {
                    self.free_reserved(&join(&target, &name));
                    LONG_NAME
                }
                Err(_) if name.len() + " (2)".len() > longest => LONG_NAME,
                Err(_) => NOT_PUT,
            };
            note(&mut rec, "failed", &i.id, json!(why));
        }
        // Only what gets a name now keeps its stage: the record forgets the others.
        for (k, i) in chunk.items.iter().enumerate() {
            if !planned.iter().any(|p| p.0 == k) {
                self.drop_stage(&i.stage);
            }
        }
        let pending = planned.iter().map(|(k, to, new, size, side)| {
            let i = &chunk.items[*k];
            (i.id.clone(), json!({"stage": i.stage, "to": to, "new": new, "size": size, "side": side}))
        });
        rec["pending"] = Value::Object(pending.collect());
        let places: Vec<&str> = planned.iter().map(|p| p.1.as_str()).collect();
        let free = || places.iter().for_each(|to| self.free_reserved(to));
        let left = self.forget_left_at(&mut index, &places).inspect_err(|_| free())?;
        if let Err(e) = self.save_batch(id, &rec) {
            free();
            if let Some(before) = left {
                self.give_back(before, &mut index, &places.join(", "))?;
            }
            return Err(e);
        }
        #[cfg(test)]
        crate::store::tests::meanwhile();
        let (mut empty, mut landed): (Vec<&str>, Vec<usize>) = (Vec::new(), Vec::new());
        for (k, to, new, size, _) in &planned {
            let i = &chunk.items[*k];
            let stage = self.full(&i.stage);
            match with_sidecar(&stage, &sidecar_of(&stage), &self.full(to), false) {
                Ok(()) => {
                    index.insert(new.clone(), to.clone());
                    round.sizes.insert(to.clone(), *size);
                    note(&mut rec, "results", &i.id, result(new, to));
                    landed.push(*k);
                }
                Err(b) => {
                    eprintln!("copy job {id}: {}", b.msg);
                    if !free_place::went(self.lstat(&i.stage), self.lstat(to)) {
                        empty.push(to);
                    }
                    note(&mut rec, "failed", &i.id, json!(NOT_PUT));
                }
            }
        }
        #[cfg(test)]
        if CRASH_AFTER_RECORD.with(std::cell::Cell::get) {
            return Ok(false);
        }
        // From here on nothing returns early (card 514).
        let given = match &left {
            Some(before) if !empty.is_empty() => {
                let mut folders = self.load_folders();
                self.records_read().and_then(|()| self.give_back_some(before, &mut index, &mut folders, &empty))
            }
            _ => Ok(()),
        };
        let saved = if landed.is_empty() { Ok(()) } else { self.save_whole(&self.index_path(), || self.save_index(&index)) };
        for (k, to, ..) in &planned {
            if landed.contains(k) {
                crate::photolink::picture_came(self, to);
            }
        }
        for (k, t) in twins {
            let name = rec["results"][&chunk.items[t].id]["name"].clone();
            if name.is_string() {
                note(&mut rec, "there", &chunk.items[k].id, json!([base_of(&chunk.items[k].path), name]));
            }
        }
        rec.as_object_mut().map(|o| o.remove("pending"));
        rec["chunk"] = json!(false);
        self.save_whole(&self.batches_path(), || self.save_batch(id, &rec)).and(saved).and(given).map_err(|e| failed_reads::landed(&e))?;
        Ok(true)
    }

    /// At start: a chunk a restart cut off. What got its name before that is a copy like any other;
    /// everything else of it goes, and is copied again. An error: the disk can't say; nothing was done.
    pub(super) fn recover_copy_chunk(&self, rec: &mut Value) -> io::Result<()> {
        let is_there = |f: PathBuf| match probe(fs::symlink_metadata(f)) {
            Probe::Present(m) => Ok(Some(m.len())),
            Probe::Absent => Ok(None),
            Probe::Unknown(e) => Err(e),
        };
        let pending = rec["pending"].as_object().cloned().unwrap_or_default();
        let mut looked = Vec::new();
        for (fid, p) in &pending {
            let stage = self.full(s(p, "stage"));
            let to = p["to"].as_str().map(|t| is_there(self.full(t)).map(|n| (t, n))).transpose()?;
            looked.push((fid, p, is_there(stage.clone())?, is_there(sidecar_of(&stage))?, to));
        }
        let mut index = self.load_index();
        self.records_read()?;
        let mut changed = false;
        for (fid, p, stage, side, to) in looked {
            if let Some((to, at)) = to {
                if stage.is_none() && at == p["size"].as_u64() {
                    let known = index.iter().find(|(_, q)| *q == to).map(|(id, _)| id.clone());
                    let new = known.unwrap_or_else(|| {
                        changed = true;
                        index.insert(s(p, "new").to_string(), to.to_string());
                        s(p, "new").to_string()
                    });
                    note(rec, "results", fid, result(&new, to));
                    continue;
                }
                // Its edits went first; without the picture they are nobody's. Still in the stage: what
                // lies there is somebody else's.
                if p["side"] == json!(true) && side.is_none() && stage.is_some() {
                    let _ = fs::remove_file(sidecar_of(&self.full(to)));
                }
                self.free_reserved(to);
            }
            self.drop_stage(s(p, "stage"));
        }
        if changed {
            self.save_index(&index)?;
        }
        rec.as_object_mut().map(|o| o.remove("pending"));
        rec["chunk"] = json!(false);
        Ok(())
    }
}

/// The question about what was there already is over (its number stays), and so is showing the job.
fn answered(rec: &mut Value) {
    rec["there_n"] = json!(count(rec, "there"));
    rec["there"] = json!({});
    rec["seen"] = json!(true);
}

/// The files right in `folder` that this person sees there.
fn in_folder<'a>(acc: &'a Access, folder: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    let inside = format!("{folder}/");
    let right_in = move |p: &str| p.strip_prefix(&inside).is_some_and(|n| !n.contains('/'));
    acc.file_paths.iter().filter(move |(id, p)| right_in(p) && acc.file_role(id) >= crate::sharing::Role::View).map(|(_, p)| p.as_str())
}

fn result(new: &str, to: &str) -> Value {
    json!({"new_id": new, "name": base_of(to), "path": to})
}

#[cfg(test)]
#[path = "batch_copy_tests.rs"]
pub(crate) mod tests;
