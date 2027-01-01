//! Many files at once as one job (card 189, slice 2): `POST api/files/batch {"op": "bin", "ids": […]}`
//! answers at once with a job id; the job's own thread works through the ids in chunks of
//! [`BIN_CHUNK`], taking the store lock once per chunk and letting other requests in between.
//! Each chunk is one [`Store::to_bin_many`] call (bin.json, index.json and folders.json saved once
//! each), and each file still gets its own Bin record, so one can be restored on its own.
//!
//! The job is recorded in `.starsheets/batches.json` (ids, how far it got, the result or the
//! reason per id, state). `chunk: true` is written BEFORE a chunk's work and cleared with its
//! results, so a restart knows which chunk was cut off ([`Store::recover_batches`]): Bin records
//! of items still in their place are dropped, items it had put in the Bin count as done, and the
//! job carries on from that chunk. So every item ends in exactly one place, never two.
//!
//! An id the person may not change, or one that is gone, fails alone with its reason (checked up
//! front in main.rs with one `Access`); the rest go on. Cancel stops before the next chunk: what is
//! done stays in the Bin, and the job's `results` are what an Undo sends back.
//!
//! Slice 3: `{"op": "restore", "items": [{"bin": name, "original": path}, …]}` puts many Bin
//! items back the same way (the Undo of a batch Bin): each to its own folder under its own name,
//! or the next numbered name when that is taken now (as one restore does). One that is gone from
//! the Bin, whose folder is gone, or that is not where the caller says fails alone with a reason.
//! Per chunk every target name is reserved first and written to the job record (`pending`),
//! then the moves, then bin.json, index.json and folders.json once each; a restart finishes a
//! cut-off chunk from `pending` ([`Store::recover_batches`]). See `batch_restore.rs`.
//!
//! Slice 4: `{"op": "move", …}` moves many files (see `batch_move.rs`).
//!
//! Card 586: `"bins"` beside a Bin job's ids: only what the person can bring back, and only into those Bins; `{"op": "ask_bin", …}`
//! asks that first (see `batch_theirs.rs`). `{"op": "copy", …}` copies pictures others shared (see `batch_copy.rs`).

use super::*;
use std::collections::HashSet;

#[path = "batch_copy.rs"]
pub(super) mod copies;
#[path = "batch_move.rs"]
pub(crate) mod moves;
#[path = "batch_restore.rs"]
pub(crate) mod restore;
#[path = "batch_theirs.rs"]
mod theirs;

/// Most ids in one batch (a bigger selection is split by the client).
pub(crate) const BATCH_MAX: usize = 20_000;
/// Why an item of a Bin job isn't the job's work: it is gone, or was in the Bin before the job got to it.
const NO_LONGER: &str = "It is no longer there.";
const ALREADY: &str = "It was already in the Bin.";
/// What a job's record keeps in `marks` about an item that failed, for the page to go by (never by the words):
/// it was in the Bin already; it failed for the moment only and can be asked for again.
const MARK_ALREADY: &str = "already";
const MARK_AGAIN: &str = "again";
/// How long a finished job's record is kept (a page reloaded later still reads its result).
const KEEP_CLOSED: i64 = 86_400;
/// How long a closed job keeps its full detail (every id and result) after the watching tab has
/// READ its closed status: from that read on the tab holds its own copy (the bar's refused list,
/// and the Undo step, which sends the items back itself and never reads this record again).
/// After that only a summary and the refused items stay (card 271: ten 6,000-file records held
/// ~60 MB for a day).
pub(crate) const KEEP_DETAIL: i64 = 120;
/// A closed job nobody has read yet (its tab was in the background, or closed) keeps its detail
/// this long, so a tab that comes back still gets its Undo.
pub(crate) const KEEP_UNREAD: i64 = 3_600;
/// A job of at least this many items gives freed memory back to the system when it ends.
const BIG_JOB: usize = 1_000;
/// When each closed job's status was first read (job id → time). In memory only: after a
/// restart a closed job counts as unread (it keeps its detail up to [`KEEP_UNREAD`]).
static READ_AT: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, i64>>> = std::sync::LazyLock::new(Default::default);
/// Notes that the tab watching `id` has read its closed status (the first read counts).
pub(crate) fn mark_read(id: &str, at: i64) {
    READ_AT.lock().unwrap_or_else(|e| e.into_inner()).entry(id.to_string()).or_insert(at);
}
fn read_at(id: &str) -> Option<i64> {
    READ_AT.lock().unwrap_or_else(|e| e.into_inner()).get(id).copied()
}
/// Drops closed job records that ended more than [`KEEP_CLOSED`] ago (running ones always stay:
/// a restart carries them on) and slims those that ended more than [`KEEP_DETAIL`] ago to a
/// summary ([`slim`]). Returns whether any changed.
pub(crate) fn prune_closed(all: &mut Map<String, Value>) -> bool {
    let now = now() as i64;
    let before = all.len();
    all.retain(|_, r| open(r) || r["ended"].as_i64().unwrap_or(0) > now - KEEP_CLOSED);
    let mut changed = all.len() != before;
    for (id, r) in all.iter_mut() {
        let read = read_at(id).is_some_and(|t| t <= now - KEEP_DETAIL);
        if !open(r) && (read || r["ended"].as_i64().unwrap_or(0) <= now - KEEP_UNREAD) {
            changed |= slim(r);
            // Slimmed: its read time is no longer needed (READ_AT stays as small as the open jobs).
            READ_AT.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        }
    }
    changed
}
/// A closed job's record without its per-item detail: the counts its status needs stay
/// (`total`, `ok`, `failed_n`) and so do the refused items (`failed`, reason per item: the bar's
/// "show which" list) and a copy job's open question (`there`). Returns whether anything went.
pub(crate) fn slim(rec: &mut Value) -> bool {
    let Some(o) = rec.as_object_mut() else { return false };
    let len = |v: Option<&Value>| v.map_or(0, |v| v.as_array().map(Vec::len).or(v.as_object().map(Map::len)).unwrap_or(0));
    if !o.contains_key("total") {
        let (total, ok, failed) = (len(o.get("ids")), len(o.get("results")), len(o.get("failed")));
        o.insert("total".into(), json!(total));
        o.insert("ok".into(), json!(ok));
        o.insert("failed_n".into(), json!(failed));
        if o.contains_key("locked") {
            let locked = len(o.get("locked"));
            o.insert("locked_n".into(), json!(locked));
        }
    }
    let bulky: Vec<String> =
        o.iter().filter(|(k, v)| !["failed", "there"].contains(&k.as_str()) && (v.is_array() || v.is_object())).map(|(k, _)| k.clone()).collect();
    for k in &bulky {
        o.remove(k);
    }
    !bulky.is_empty()
}
/// Gives memory the server freed back to the system (glibc keeps freed blocks of every thread's
/// arena otherwise: after five 6,000-file jobs ~150 MB of the RSS was free space, card 271).
pub(crate) fn give_back_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim only releases free heap pages; it takes no pointers.
    unsafe {
        libc::malloc_trim(0);
    }
}
/// Pause between chunks, without the lock: other people's saves get in.
const BETWEEN_CHUNKS: std::time::Duration = std::time::Duration::from_millis(10);

#[cfg(test)]
thread_local! {
    /// Tests: chunks a job's thread does before it stops dead (as a killed server would).
    pub(crate) static STOP_AFTER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

// Tests: a Bin chunk stops dead after its renames, before the job's own record.
#[cfg(test)]
thread_local! {
    pub(crate) static STOP_AFTER_RENAMES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// Tests (card 514): run by a chunk of this thread once its moves are planned, before the first.
#[cfg(test)]
thread_local! {
    pub(crate) static AFTER_PLANNING: std::cell::Cell<Option<fn(&Store)>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn after_planning(store: &Store) {
    if let Some(run) = AFTER_PLANNING.take() {
        run(store);
    }
}

/// Test only: stores (by root) whose job parks after each chunk, lock let go, until released.
#[cfg(test)]
static PAUSE_AFTER_CHUNK: std::sync::LazyLock<std::sync::Mutex<HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);
/// Test only: stores (by root) whose job is parked right now (the event a test waits for).
#[cfg(test)]
static PARKED: std::sync::LazyLock<std::sync::Mutex<HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);

/// Test only: park the store's jobs after a chunk (without the store lock) until `release_jobs`.
#[cfg(test)]
pub(crate) fn pause_jobs_after_chunk(store: &Store) {
    PAUSE_AFTER_CHUNK.lock().unwrap_or_else(|e| e.into_inner()).insert(store.root.clone());
}

/// Test only: whether a job of this store is parked after a chunk.
#[cfg(test)]
pub(crate) fn job_is_parked(store: &Store) -> bool {
    PARKED.lock().unwrap_or_else(|e| e.into_inner()).contains(&store.root)
}

/// Test only: let the parked job (and any later chunk) carry on.
#[cfg(test)]
pub(crate) fn release_jobs(store: &Store) {
    PAUSE_AFTER_CHUNK.lock().unwrap_or_else(|e| e.into_inner()).remove(&store.root);
}

fn s<'a>(rec: &'a Value, k: &str) -> &'a str {
    rec[k].as_str().unwrap_or("")
}

/// Whether the job isn't over yet.
fn open(rec: &Value) -> bool {
    ["running", copies::COPYING].contains(&s(rec, "state"))
}

/// What bin.json says of a file in a Bin.
struct BinnedAs {
    key: String,
    original: String,
    /// The job that put it there ("" = none).
    job: String,
}

fn ids_of(rec: &Value, key: &str) -> Vec<String> {
    rec[key].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

impl Store {
    fn batches_path(&self) -> PathBuf {
        self.meta().join("batches.json")
    }
    fn read_batches(&self) -> Map<String, Value> {
        #[cfg(test)]
        snap::DOC_READS.with(|c| c.set(c.get() + 1));
        self.load_json(&self.batches_path())
    }
    /// Every job, from memory (the file is parsed again only when something else wrote it).
    fn batches(&self) -> std::sync::Arc<Map<String, Value>> {
        snap::DOCS.get(&self.batches_path(), || self.read_batches())
    }
    /// One job's record.
    fn batch_rec(&self, id: &str) -> Option<Value> {
        self.batches().get(id).cloned()
    }
    pub(crate) fn load_batches(&self) -> Map<String, Value> {
        (*self.batches()).clone()
    }
    /// The job record decides nobody's view: the permission count stays put. Written through
    /// to the file at once; the copy in memory is changed in place, not parsed again.
    fn save_batch(&self, id: &str, rec: &Value) -> io::Result<()> {
        let path = self.batches_path();
        let mut all = snap::DOCS.take(&path, || self.read_batches());
        if !all.contains_key(id) {
            // A new job: drop old closed ones, so the file (and every parse of it) stays small on a
            // server that runs for weeks (it was only pruned at start: 3.8 MB on a test server).
            prune_closed(&mut all);
        }
        all.insert(id.to_string(), rec.clone());
        let all = Value::Object(all);
        self.save_json_unrelated(&path, &all)?;
        if let Value::Object(all) = all {
            snap::DOCS.put(&path, std::sync::Arc::new(all));
        }
        Ok(())
    }

    /// `who`'s account was removed: their finished jobs go; one still running keeps its record.
    pub(crate) fn forget_batches(&self, who: &str) -> io::Result<()> {
        let path = self.batches_path();
        let mut all = self.try_load_json(&path)?;
        let before = all.len();
        all.retain(|_, r| s(r, "who") != who || open(r));
        if all.len() == before { Ok(()) } else { self.save_json_unrelated(&path, &Value::Object(all)) }
    }

    /// Records a new Bin job for `ids` (under the store lock); `refused` = {id: why} for the ids
    /// main.rs found the person may not change. Returns the job id; [`Self::spawn_batch`] runs it.
    #[cfg(test)]
    pub(crate) fn create_batch(&self, who: &str, ids: &[String], refused: &Map<String, Value>) -> io::Result<String> {
        self.new_batch(who, "bin", ids, refused, json!({}))
    }

    fn new_batch(&self, who: &str, op: &str, ids: &[String], refused: &Map<String, Value>, extra: Value) -> io::Result<String> {
        let mut seen = BTreeSet::new();
        let ids: Vec<&String> = ids.iter().filter(|i| seen.insert(i.as_str())).collect();
        let failed: Map<String, Value> = ids.iter().filter_map(|i| Some(((*i).clone(), refused.get(i.as_str())?.clone()))).collect();
        let id = random_hex(8);
        let mut rec = json!({
            "who": who, "op": op, "state": "running", "ids": ids, "next": 0, "chunk": false, "cancel": false,
            "failed": failed, "results": {}, "started": now() as i64,
        });
        self.note_account(&mut rec);
        for (k, v) in extra.as_object().into_iter().flatten() {
            rec[k] = v.clone();
        }
        // Card 547: a delete may use the room kept for it.
        let _room = (op == "bin").then(|| self.making_room());
        self.save_batch(&id, &rec)?;
        Ok(id)
    }

    /// Card 356: the account of a job's starter, beside the name: a name can be given to somebody new.
    pub(super) fn note_account(&self, rec: &mut Value) {
        let account = crate::auth::account_id(self, s(rec, "who"));
        if !account.is_empty() {
            rec["account"] = json!(account);
        }
    }

    /// One chunk of job `id`, under the store lock. Ok(true) = more to do.
    pub(crate) fn batch_step(&self, id: &str) -> io::Result<bool> {
        let Some(mut rec) = self.batch_rec(id) else {
            // Card 514: unreadable is not "no such job".
            return if failed_reads::refuses(&self.batches_path()) { Err(failed_reads::not_saved()) } else { Ok(false) };
        };
        if s(&rec, "state") != "running" {
            return Ok(false);
        }
        let _room = (s(&rec, "op") == "bin").then(|| self.making_room());
        let ids = ids_of(&rec, "ids");
        let next = rec["next"].as_u64().unwrap_or(0) as usize;
        // Card 356: a move's items on their way to another disk count, and end the job, once they landed.
        let (going, settled) = if s(&rec, "op") == "move" { self.settle_moves(&mut rec) } else { (0, false) };
        if rec["cancel"] == json!(true) || next >= ids.len() {
            if going > 0 {
                if settled || rec["waiting"] != json!(true) {
                    rec["waiting"] = json!(true);
                    self.save_batch(id, &rec)?;
                }
                return Ok(true);
            }
            if let Some(why) = rec["stopped"].as_str().map(str::to_string) {
                self.close_batch(id, rec, "failed", &why)?;
                return Ok(false);
            }
            let state = if next >= ids.len() { "done" } else { "cancelled" };
            self.close_batch(id, rec, state, "")?;
            return Ok(false);
        }
        let end = (next + BIN_CHUNK).min(ids.len());
        if s(&rec, "op") == "move" {
            let Some((to, late)) = self.move_chunk(id, &mut rec, &ids[next..end], next)? else {
                return Ok(false); // tests: stopped dead inside the chunk
            };
            rec["next"] = json!(to);
            rec["chunk"] = json!(false);
            rec.as_object_mut().map(|o| o.remove("pending"));
            late.and(self.save_batch(id, &rec)).map_err(|e| failed_reads::landed(&e))?;
            return Ok(true);
        }
        if s(&rec, "op") == "restore" {
            return self.restore_step(id, rec, &ids, next);
        }
        if s(&rec, "op") != "bin" {
            // Never anything else than what was asked: a job this version doesn't know does nothing.
            self.close_batch(id, rec, "failed", "This version of Starbase doesn't know this job. Nothing was changed.")?;
            return Ok(false);
        }
        rec["chunk"] = json!(true);
        self.save_batch(id, &rec)?;
        let mut failed = rec["failed"].as_object().cloned().unwrap_or_default();
        let mut results = rec["results"].as_object().cloned().unwrap_or_default();
        let mut index = self.load_index();
        self.records_read()?;
        let who_ = rec["who"].as_str().unwrap_or("").to_string();
        let who_ = who_.as_str();
        let view = std::cell::OnceCell::new();
        // Card 356: what the starter may do now, not when the job began.
        let starter = crate::starter::Starter::of(self, &rec);
        let mut in_bin = None;
        let mut marks = rec["marks"].as_object().cloned().unwrap_or_default();
        let (mut paths, mut which, mut dropped) = (Vec::new(), Vec::new(), false);
        let mut trashed: Vec<String> = Vec::new();
        for fid in &ids[next..end] {
            if failed.contains_key(fid) || results.contains_key(fid) {
                continue;
            }
            let at = index.get(fid).filter(|_| !self.held('f', fid)).cloned();
            if let Some(p) = at.as_ref().filter(|p| self.full(p).symlink_metadata().is_ok()) {
                match self.job_may_bin(&starter, &rec, fid, p).and_then(|()| self.not_busy(p)) {
                    Ok(()) => {
                        paths.push(p.clone());
                        which.push(fid.clone());
                    }
                    Err(b) => {
                        // Card 318: worded for the starter now; a hidden name is never stored.
                        failed.insert(fid.clone(), json!(crate::place::worded_for_starter(self, who_, b)));
                    }
                }
                continue;
            }
            // Not in its place. In a Bin with this job's id in the record: a stop cut this chunk off after its
            // renames, so it is this job's work, and its Activity entry was not written yet (that comes after
            // the chunk's record). In a Bin without it: somebody else's work, or the same person's in another
            // tab, which this job neither counts nor undoes. Otherwise it is gone.
            let bins = in_bin.get_or_insert_with(|| self.bin_records_by_file(id));
            let Some(BinnedAs { key, original, job }) = bins.get(fid.as_str()) else {
                failed.insert(fid.clone(), json!(NO_LONGER));
                continue;
            };
            dropped |= index.remove(fid).is_some();
            if job == id {
                let space = if self.spaces { space_of(original) } else { "" };
                let name = key.strip_prefix(&format!("{space}/")).filter(|_| !space.is_empty()).unwrap_or(key).to_string();
                results.insert(fid.clone(), self.binned_for(original, name, who_, &view));
                trashed.push(fid.clone());
                continue;
            }
            let why = match starter.may_bring_back(fid, original) {
                Ok(true) => {
                    marks.insert(fid.clone(), json!(MARK_ALREADY));
                    ALREADY.to_string()
                }
                // Who can't reach it there isn't told that it is there.
                Ok(false) => NO_LONGER.to_string(),
                // Not known just now, which is neither.
                Err(no) => no.why,
            };
            failed.insert(fid.clone(), json!(why));
        }
        if dropped {
            self.save_index(&index)?;
        }
        let out = self.to_bin_many_by(&paths, &mut index, who_, id);
        #[cfg(test)]
        if CRASH_AFTER_RECORD.with(std::cell::Cell::get) || STOP_AFTER_RENAMES.get() {
            return Ok(false);
        }
        for ((fid, path), r) in which.into_iter().zip(&paths).zip(out) {
            match r {
                Ok(name) => {
                    trashed.push(fid.clone());
                    results.insert(fid, self.binned_for(path, name, who_, &view))
                }
                Err(e) => failed.insert(fid, json!(e.to_string())),
            };
        }
        rec["failed"] = Value::Object(failed);
        rec["results"] = Value::Object(results);
        rec["marks"] = Value::Object(marks);
        rec["next"] = json!(end);
        rec["chunk"] = json!(false);
        self.save_batch(id, &rec)?;
        // Activity (Details): "moved it to the bin" per file, as a single DELETE writes it.
        crate::activity::note_many(self, &trashed, s(&rec, "who"), "trashed", "");
        Ok(true)
    }

    /// Every item in `space`'s Bins (its own and its server folders'): name -> that Bin folder.
    /// Card 514: a Bin folder that can't be listed is an error, never empty.
    fn bin_items(&self, space: &str) -> io::Result<HashMap<String, PathBuf>> {
        let mut out = HashMap::new();
        for dir in self.bins_of(space) {
            for e in Self::list_bin(&dir)?.into_iter().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if !n.starts_with('.') {
                    out.entry(n).or_insert_with(|| dir.clone());
                }
            }
        }
        Ok(out)
    }

    /// File id -> its own Bin record; of several, the one of job `id`.
    fn bin_records_by_file(&self, id: &str) -> HashMap<String, BinnedAs> {
        let mut out: HashMap<String, BinnedAs> = HashMap::new();
        for (key, v) in self.load_json(&self.bin_index_path()) {
            let Some(file) = v["files"][""].as_str() else { continue };
            let row = BinnedAs { key, original: s(&v, "original").to_string(), job: s(&v, "job").to_string() };
            if row.job == id || out.get(file).is_none_or(|other| other.job != id) {
                out.insert(file.to_string(), row);
            }
        }
        out
    }

    /// Job `id` can't go on (`why`): closed as failed. A move that still has transfers going begins
    /// nothing new and closes after them. Whether it still has that to do.
    fn stop_batch(&self, id: &str, mut rec: Value, why: &str) -> bool {
        if s(&rec, "op") == "move" && self.settle_moves(&mut rec).0 > 0 {
            for (k, v) in [("cancel", json!(true)), ("stopped", json!(why)), ("message", json!(why)), ("chunk", json!(false))] {
                rec[k] = v;
            }
            return self.save_batch(id, &rec).is_ok();
        }
        // Card 547: or it would stay "running" on a disk that is still full.
        let _room = (s(&rec, "op") == "bin").then(|| self.making_room());
        let _ = self.close_batch(id, rec, "failed", why);
        false
    }

    fn close_batch(&self, id: &str, mut rec: Value, state: &str, message: &str) -> io::Result<()> {
        rec["state"] = json!(state);
        rec["chunk"] = json!(false);
        rec["message"] = json!(message);
        rec["ended"] = json!(now() as i64);
        // Things had moved and that couldn't be saved here: the counts are too low, and nobody knows by how much.
        if state == "failed" && rec["pending"].as_object().is_some_and(|p| !p.is_empty()) {
            rec["unsure"] = json!(true);
        }
        self.save_batch(id, &rec)
    }

    /// Runs job `id` on its own thread: one chunk per lock hold, a pause without it in between.
    pub(crate) fn spawn_batch(&self, id: &str) {
        let store = Store { root: self.root.clone(), keep: self.keep, spaces: self.spaces };
        let id = id.to_string();
        #[cfg(test)]
        let stop_after = STOP_AFTER.with(std::cell::Cell::get);
        let copy = self.batches().get(&id).is_some_and(|r| s(r, "state") == copies::COPYING);
        let alive = copy.then(|| copies::Alive::new(self, &id));
        std::thread::spawn(move || {
            let alive = alive;
            let copies = store.batches().get(&id).is_some_and(|r| s(r, "state") == copies::COPYING);
            let mut round = copies::Round::default();
            #[cfg(test)]
            let mut left = stop_after;
            loop {
                #[cfg(test)]
                {
                    if left == Some(0) {
                        return; // a test's "kill -9"
                    }
                    left = left.map(|n| n - 1);
                }
                let mut more = false;
                let step = if copies {
                    store.copy_step(&id, &mut round)
                } else {
                    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    if store.only_waits(&id) {
                        Ok(true)
                    } else {
                        let step = store.batch_step(&id);
                        // Card 177: the job runs after its request is answered, so the kept file lists
                        // (everyone's) are dropped after every chunk and at its end (done, cancelled
                        // or failed), still under the lock, as the HTTP routes do (listcache.rs).
                        crate::listcache::changed();
                        step
                    }
                };
                if let Err(e) = &step {
                    eprintln!("batch {id}: stopped: {e}");
                    // Card 514: in a hold of its own: the step's still refuses a list that couldn't be read in it.
                    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(mut rec) = store.batch_rec(&id) {
                        let why = copies::words(e, &mut rec);
                        more = store.stop_batch(&id, rec, &why);
                    }
                }
                if !more && !matches!(step, Ok(true)) {
                    break;
                }
                #[cfg(test)]
                if PAUSE_AFTER_CHUNK.lock().unwrap_or_else(|e| e.into_inner()).contains(&store.root) {
                    PARKED.lock().unwrap_or_else(|e| e.into_inner()).insert(store.root.clone());
                    while PAUSE_AFTER_CHUNK.lock().unwrap_or_else(|e| e.into_inner()).contains(&store.root) {
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }
                    PARKED.lock().unwrap_or_else(|e| e.into_inner()).remove(&store.root);
                }
                let waiting = store.batches().get(&id).is_some_and(|r| r["waiting"] == json!(true));
                std::thread::sleep(if waiting { moves::WAIT_FOR_TRANSFER } else { BETWEEN_CHUNKS });
            }
            drop(alive);
            let big = store.batches().get(&id).is_some_and(|r| ids_of(r, "ids").len() >= BIG_JOB);
            if big {
                give_back_memory();
            }
            // Tests run the sweep themselves (a sleeping thread would outlive their folder).
            #[cfg(not(test))]
            {
                // Until this job is slimmed (its tab read it and KEEP_DETAIL passed, or KEEP_UNREAD).
                let start = std::time::Instant::now();
                while start.elapsed().as_secs() <= KEEP_UNREAD as u64 + 60 {
                    std::thread::sleep(std::time::Duration::from_secs(15));
                    let changed = store.sweep_closed();
                    if big && changed {
                        give_back_memory();
                    }
                    if store.batches().get(&id).is_none_or(|r| !r.get("ids").is_some_and(Value::is_array)) {
                        break;
                    }
                }
            }
        });
    }

    /// Slims (and drops) closed job records that are past their time: a finished job's thread
    /// calls it until its own detail is no longer needed. Returns whether any changed.
    pub(crate) fn sweep_closed(&self) -> bool {
        let changed;
        {
            let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let path = self.batches_path();
            let mut all = snap::DOCS.take(&path, || self.read_batches());
            changed = prune_closed(&mut all);
            if changed {
                let all = Value::Object(all);
                if self.save_json_unrelated(&path, &all).is_ok()
                    && let Value::Object(all) = all
                {
                    snap::DOCS.put(&path, std::sync::Arc::new(all));
                }
            } else {
                snap::DOCS.put(&path, std::sync::Arc::new(all));
            }
        }
        changed
    }

    /// At start (under the store lock): a job a restart cut off carries on from the chunk it was
    /// in. Bin records that chunk wrote for items still in their place are dropped (they would
    /// otherwise be binned twice); items it had put in the Bin count as done at its next step.
    /// Old closed records are dropped.
    pub fn recover_batches(&self) {
        let mut all = self.load_batches();
        if prune_closed(&mut all) {
            let _ = self.save_json_unrelated(&self.batches_path(), &Value::Object(all.clone()));
        }
        // Every copy that goes on is known before the first one starts: one person's go in turn.
        let copying = all.iter().filter(|(_, r)| s(r, "state") == copies::COPYING);
        let mut alive: HashMap<String, copies::Alive> = copying.map(|(id, _)| (id.clone(), copies::Alive::new(self, id))).collect();
        for (id, mut rec) in all {
            if !open(&rec) {
                continue;
            }
            if s(&rec, "state") == copies::COPYING {
                if rec["pending"].is_object()
                    && let Err(e) = self.recover_copy_chunk(&mut rec).and_then(|()| self.save_batch(&id, &rec))
                {
                    eprintln!("batch {id}: what was copied can't be told, left as it is: {e}");
                    alive.remove(&id);
                    continue;
                }
            } else if rec["chunk"] == json!(true) && s(&rec, "op") == "move" {
                if let Err(e) = self.recover_move_chunk(&mut rec) {
                    // Going on would take what was moved for gone: left for the next start.
                    rec["waited"] = json!(true);
                    let _ = self.save_batch(&id, &rec);
                    eprintln!("batch {id}: couldn't finish a cut-off chunk, left as it is: {e}");
                    continue;
                }
                let _ = self.save_batch(&id, &rec);
            } else if rec["chunk"] == json!(true) && s(&rec, "op") == "restore" {
                if let Err(e) = self.recover_restore_chunk(&id, &mut rec) {
                    // Card 514: which items are back is not known: left for the next start.
                    eprintln!("batch {id}: couldn't finish a cut-off chunk, left as it is: {e}");
                    continue;
                }
            } else if rec["chunk"] == json!(true) && s(&rec, "op") == "bin" {
                let ids = ids_of(&rec, "ids");
                let next = rec["next"].as_u64().unwrap_or(0) as usize;
                let chunk: BTreeSet<&str> = ids.iter().skip(next).take(BIN_CHUNK).map(String::as_str).collect();
                let index = self.load_index();
                let mut bins = self.load_json(&self.bin_index_path());
                let n = bins.len();
                bins.retain(|_, v| {
                    let fid = v["files"][""].as_str().unwrap_or("");
                    let still_there =
                        chunk.contains(fid) && index.get(fid).is_some_and(|p| p == s(v, "original") && self.full(p).symlink_metadata().is_ok());
                    !still_there
                });
                if bins.len() != n {
                    let _ = self.save_json(&self.bin_index_path(), &Value::Object(bins));
                }
                rec["chunk"] = json!(false);
                let _ = self.save_batch(&id, &rec);
            }
            self.spawn_batch(&id);
        }
    }

    fn batch_status(&self, id: &str, rec: &Value) -> Value {
        // A copy without a thread may have ended after `rec` was read. Its end is saved before the thread goes,
        // so read again now, an open one really has none.
        let copying = |r: &Value| s(r, "state") == copies::COPYING;
        let again = (copying(rec) && !copies::alive(self, id)).then(|| self.batch_rec(id)).flatten();
        let dead = again.as_ref().is_some_and(copying);
        let rec = again.as_ref().unwrap_or(rec);
        let ids = ids_of(rec, "ids");
        let none = Map::new();
        let failed = rec["failed"].as_object().unwrap_or(&none);
        let results = rec["results"].as_object().unwrap_or(&none);
        let marks = rec["marks"].as_object().unwrap_or(&none);
        // A bin job's items are file ids; a restore job's are names in a Bin.
        let named = |f: &str, mut row: Value| {
            if s(rec, "op") == "restore" {
                restore::name_row(rec, f, &mut row)
            } else {
                row["id"] = json!(f)
            }
            row
        };
        let no = |f: &str, why: &Value| {
            let mut row = named(f, json!({"why": why}));
            if let Some(mark) = marks.get(f).and_then(Value::as_str) {
                row[mark] = json!(true);
            }
            row
        };
        // A slimmed record (closed a while ago) has only its counts.
        let n = |k: &str, live: usize| rec[k].as_u64().map_or(live, |v| v as usize);
        let mut done_results = Vec::new();
        for fid in &ids {
            if let Some(r) = results.get(fid) {
                done_results.push(named(fid, r.clone()));
            }
        }
        let state = if open(rec) { "running" } else { s(rec, "state") };
        let besides = copies::count(rec, "there") + copies::count(rec, "locked");
        let mut v = json!({
            "job": id, "op": rec["op"], "state": state, "total": n("total", ids.len()),
            "done": n("ok", results.len()) + n("failed_n", failed.len()) + besides, "binned": n("ok", results.len()),
            "restored": n("ok", results.len()), "moved": n("ok", results.len()),
            "failed": if ids.is_empty() {
                failed.iter().map(|(f, why)| no(f, why)).collect::<Vec<_>>()
            } else {
                ids.iter().filter_map(|f| Some(no(f, failed.get(f)?))).collect::<Vec<_>>()
            },
            "results": done_results, "message": rec.get("message").cloned().unwrap_or(json!("")), "started": rec["started"],
        });
        if rec["mark"].is_string() {
            v["mark"] = rec["mark"].clone();
        }
        if rec["unsure"] == json!(true) {
            v["unsure"] = json!(true);
        }
        if rec["total"].is_u64() {
            // Slimmed: the refused items have lost their marks, so none there doesn't mean that there was none.
            v["summary"] = json!(true);
        }
        if s(rec, "op") == "copy" {
            copies::status(rec, &mut v);
            // Its record doesn't know this: big moves and copies between disks may hold the places for hours.
            if open(rec) && super::transfer::queued(id) {
                v["waiting"] = json!(true);
            }
            v["folder"] = json!(self.copy_folder_now(rec));
            if dead {
                v["state"] = json!("failed");
                v["message"] = json!(copies::DEAD);
                // Cancel still works, and until then a restart goes on with it: a page shows it, also after a reload.
                v["can_cancel"] = json!(true);
                v["to_show"] = json!(true);
            }
        }
        v
    }

    /// [`Self::batch_status`] for the person whose job it is: an item that lies in, came from or
    /// was to go to a shared drive they are not in now (taken out since) is not named.
    fn batch_shown(&self, view: &crate::driveview::DriveView, id: &str, rec: &Value) -> Value {
        let mut v = self.batch_status(id, rec);
        for rows in ["results", "there"] {
            v.get_mut(rows).and_then(Value::as_array_mut).into_iter().flatten().for_each(|r| view.job_row(r));
        }
        let failed = v["failed"].as_array_mut().filter(|f| !f.is_empty());
        if let Some(failed) = failed {
            let index = self.raw_index();
            let op = s(rec, "op");
            for f in failed {
                let fid = f["id"].as_str().unwrap_or("").to_string();
                let to = &rec["moves"][&fid];
                let at = index.get(&fid).map(String::as_str);
                let space = f["space"].as_str().or(rec["space"].as_str());
                let places: Vec<&str> = [at, to["folder"].as_str(), to["from"].as_str(), space].into_iter().flatten().collect();
                let all_known = op == "restore" || (at.is_some() && (op != "move" || to["folder"].is_string()));
                f["why"] = view.why(&f["why"], &places, all_known);
            }
        }
        v
    }

    /// POST files/batch (start), GET files/batch (the caller's jobs), GET files/batch/<id>,
    /// POST files/batch/<id>/cancel, POST files/batch/<id>/there (a copy job's question). `who` and `refused` are set by gate.rs from the sign-in and
    /// its one permission check (never from the caller's own query).
    pub(crate) fn route_batch(&self, method: &str, p: &[String], by: &Caller, body: &[u8]) -> R<Reply> {
        let who = by.who.as_str();
        let view = crate::driveview::DriveView::of(self, who);
        match (&p[2..], method) {
            ([], "POST") => {
                let v: Value = serde_json::from_slice(body).map_err(|_| Bad::new(400, "send {\"op\": \"bin\", \"ids\": [...]}"))?;
                if s(&v, "op") == "restore" {
                    return self.start_restore(by, &v);
                }
                if s(&v, "op") == "move" {
                    return self.start_move(by, &v);
                }
                if s(&v, "op") == "copy" {
                    return self.start_copy(by, &v);
                }
                let ask = s(&v, "op") == "ask_bin";
                if !ask && s(&v, "op") != "bin" {
                    return Err(Bad::new(400, "\"op\" is \"bin\", \"copy\", \"move\" or \"restore\""));
                }
                let ids = ids_of(&v, "ids");
                if ids.is_empty() {
                    return Err(Bad::new(400, "no ids"));
                }
                if ids.len() > BATCH_MAX {
                    return Err(Bad::new(413, format!("at most {BATCH_MAX} at once")));
                }
                if ask {
                    return self.ask_bin(by, &ids);
                }
                let mut extra = if v["bins"].is_array() { json!({"bins": ids_of(&v, "bins")}) } else { json!({}) };
                // The page's own word for this start: it finds the job by it when the answer got lost.
                if let Some(mark) = v["mark"].as_str().filter(|m| m.len() <= 64) {
                    extra["mark"] = json!(mark);
                }
                let id = self.new_batch(who, "bin", &ids, by.checked()?, extra)?;
                self.spawn_batch(&id);
                Ok(Reply::Json(json!({"job": id, "total": ids.len()}), 202))
            }
            ([], "GET") => {
                let all = self.batches();
                ok(Value::Array(all.iter().filter(|(_, r)| s(r, "who") == who).map(|(id, r)| self.batch_shown(&view, id, r)).collect()))
            }
            ([id], "GET") => {
                let all = self.batches();
                let r = all.get(id.as_str()).filter(|r| s(r, "who") == who).ok_or_else(|| Bad::new(404, "no such job"))?;
                if !open(r) {
                    // The watching tab now holds what it needs (refused list, Undo items).
                    mark_read(id, now() as i64);
                }
                ok(self.batch_shown(&view, id, r))
            }
            ([id, c], "POST") if c == "cancel" => {
                let mut r = self.batch_rec(id.as_str()).filter(|r| s(r, "who") == who).ok_or_else(|| Bad::new(404, "no such job"))?;
                if !open(&r) {
                    return Err(Bad::new(409, "It has already finished."));
                }
                r["cancel"] = json!(true);
                if s(&r, "state") == copies::COPYING && !copies::alive(self, id) {
                    self.cancel_dead(id, r)?;
                    return ok(json!({"ok": true}));
                }
                self.save_batch(id, &r)?;
                super::transfer::cancel_run(id);
                ok(json!({"ok": true}))
            }
            ([id, c], "POST") if c == "there" => {
                let r = self.batch_rec(id.as_str()).filter(|r| s(r, "who") == who && s(r, "op") == "copy");
                self.answer_there(id, r.ok_or_else(|| Bad::new(404, "no such job"))?, body)
            }
            _ => Err(Bad::new(404, "not found")),
        }
    }
}

#[cfg(test)]
#[path = "batch_tests.rs"]
pub(crate) mod tests;
