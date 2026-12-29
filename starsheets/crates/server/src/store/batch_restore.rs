//! Card 189 slice 3: many Bin items put back as one job (the module text of batch.rs says how). Card 586: the
//! items may lie in several Bins, for whoever deleted things in other people's folders:
//!
//! - All in one's own Bin: the record is as it always was, keyed by the name in the Bin.
//! - Otherwise it has `home` (the person's own space) and is keyed "space/name", grouped by Bin. A chunk is about
//!   one Bin: `space` names it and `pending` is keyed by the plain name, so a server from before this finishes a
//!   chunk that was cut off, and refuses the rest (it asks nobody's rights).
//! - Who may put an item back is asked again in every chunk, under the lock ([`Store::bin_who`]).
//! - `jobs` says which job deleted each item, as far as the page knows it: only what is in the Bin by that job's
//!   delete goes back, not what was deleted again since under the same name ([`Store::binned_by`]).
//! - `moving` says beside `pending` which file each item is. After a stop an item counts as back only when that very
//!   file is at its target: meanwhile somebody may have renamed it, or put another one there.
use super::*;
use crate::starter::{No, Starter};
use crate::store::binroles::{self, BinWho, Mine};
use std::os::unix::fs::MetadataExt;

const NOT_IN_BIN: &str = "It is no longer in the Bin.";
const DELETED_AGAIN: &str = "It was deleted again after that.";
const BIN_UNREAD: &str = "Starbase couldn't look into that Bin. Try again.";
const NOT_FOUND_AGAIN: &str =
    "Starbase stopped while this went back, and it was moved or changed since. Look for it in its folder, and check who it is shared with.";

/// One thing to put back. `original` (where it was), `id` and the `job` that deleted it as far as the page knows them.
#[derive(Clone, Default)]
pub(crate) struct BackItem {
    pub space: String,
    pub name: String,
    pub original: String,
    pub id: String,
    pub job: String,
}

/// An item that is at its target again. `known`: what is known of it when the Bin has no record of it any more.
struct Landed {
    key: String,
    name: String,
    target: String,
    known: Option<Value>,
}

/// What became of a chunk.
enum Chunk {
    /// Tests: stopped dead inside it.
    #[cfg(test)]
    Stopped,
    /// The job ends here: nothing of this chunk moved.
    Over(String),
    /// Done; what could not be saved after items had moved.
    Done(io::Result<()>),
}

#[cfg(test)]
thread_local! {
    /// Tests: a chunk stops dead before the moves (0), after them (1), after the records (2), after Activity (3).
    pub(crate) static STOP_BACK_AT: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn stops_at(step: u8) -> bool {
    STOP_BACK_AT.get() == Some(step)
}

/// It couldn't be read or moved just now, which isn't a no: asked again, it may go.
fn for_the_moment(b: &Bad) -> bool {
    b.code >= 500
}

/// The Bin and the name there of the item with this key.
fn place_of<'a>(rec: &'a Value, key: &'a str) -> (&'a str, &'a str) {
    match key.split_once('/') {
        Some(place) if rec["home"].is_string() => place,
        _ => (s(rec, "space"), key),
    }
}

/// The key of the item `name` in the Bin of `space`.
fn key_of(rec: &Value, space: &str, name: &str) -> String {
    if rec["home"].is_string() { format!("{space}/{name}") } else { name.to_string() }
}

/// How many of `keys` the next chunk takes: those of one Bin (what is refused already counts for any).
fn one_bin(rec: &Value, keys: &[String]) -> usize {
    let mut bin = None;
    keys.iter()
        .take(BIN_CHUNK)
        .take_while(|k| rec["failed"].get(k.as_str()).is_some() || *bin.get_or_insert(place_of(rec, k).0) == place_of(rec, k).0)
        .count()
}

/// The file's own id in a Bin record, or the folder's.
pub(crate) fn id_in_record(info: &Value) -> &str {
    info["files"][""].as_str().or(info["folders"][""].as_str()).unwrap_or("")
}

/// The item as a job's answer names it.
pub(super) fn name_row(rec: &Value, key: &str, row: &mut Value) {
    let (space, name) = place_of(rec, key);
    row["bin"] = json!(name);
    if rec["home"].is_string() {
        row["space"] = json!(space);
    }
}

fn inode(path: &Path) -> Option<u64> {
    fs::symlink_metadata(path).ok().map(|m| m.ino())
}

impl Store {
    /// Tests: [`Self::create_restore_of`] for things all in `space`'s Bin; `items` = (name there, where it was).
    #[cfg(test)]
    pub(crate) fn create_restore(&self, who: &str, space: &str, items: &[(String, String)]) -> io::Result<String> {
        let item = |(name, original): &(String, String)| BackItem {
            space: space.into(),
            name: name.clone(),
            original: original.clone(),
            ..Default::default()
        };
        self.create_restore_of(who, space, &items.iter().map(item).collect::<Vec<_>>())
    }

    /// Records a job that puts `items` back, from any Bins; `home` = the person's own space. Returns its id;
    /// [`Self::spawn_batch`] runs it.
    pub(crate) fn create_restore_of(&self, who: &str, home: &str, items: &[BackItem]) -> io::Result<String> {
        let mut extra = json!({"space": home});
        if items.iter().any(|i| i.space != home) {
            extra["home"] = json!(home);
        }
        let mut first: HashMap<&str, usize> = HashMap::new();
        for i in items {
            let n = first.len();
            first.entry(&i.space).or_insert(n);
        }
        let mut items: Vec<&BackItem> = items.iter().collect();
        items.sort_by_key(|i| first[i.space.as_str()]);
        let there: HashMap<&str, bool> =
            first.keys().map(|sp| (*sp, *sp == home || (self.spaces && !who.is_empty() && self.plain_space(sp)))).collect();
        let (mut keys, mut refused, mut expect, mut want, mut jobs) = (Vec::new(), Map::new(), Map::new(), Map::new(), Map::new());
        for i in items {
            let key = key_of(&extra, &i.space, &i.name);
            if !there[i.space.as_str()] || i.name.contains('/') {
                refused.insert(key.clone(), json!(NOT_IN_BIN));
            }
            if !i.original.is_empty() {
                expect.insert(key.clone(), json!(i.original));
            }
            if !i.id.is_empty() {
                want.insert(key.clone(), json!(i.id));
            }
            if !i.job.is_empty() {
                jobs.insert(key.clone(), json!(i.job));
            }
            keys.push(key);
        }
        extra["expect"] = Value::Object(expect);
        if !want.is_empty() {
            extra["want"] = Value::Object(want);
        }
        if !jobs.is_empty() {
            extra["jobs"] = Value::Object(jobs);
        }
        self.new_batch(who, "restore", &keys, &refused, extra)
    }

    /// POST files/batch with `{"op": "restore", "items": [{"bin": name, "original": path, "space": whose Bin, "id": file id,
    /// "job": the job that deleted it} or name, …]}`; without `space` in the caller's own Bin (`by.space`, set by gate.rs from the sign-in).
    pub(super) fn start_restore(&self, by: &Caller, v: &Value) -> R<Reply> {
        let home = if self.spaces { by.space.as_str() } else { "" };
        let items: Vec<BackItem> = v["items"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| {
                let (name, space) = (i.as_str().or(i["bin"].as_str())?.to_string(), s(i, "space"));
                let space = if self.spaces && !space.is_empty() { space } else { home };
                let f = |k: &str| s(i, k).to_string();
                Some(BackItem { space: space.to_string(), name, original: f("original"), id: f("id"), job: f("job") })
            })
            .collect();
        if items.is_empty() {
            return Err(Bad::new(400, "no items"));
        }
        if items.len() > BATCH_MAX {
            return Err(Bad::new(413, format!("at most {BATCH_MAX} at once")));
        }
        if self.spaces && (home.is_empty() || home.contains('/')) {
            return Err(Bad::new(400, "which bin?"));
        }
        let id = self.create_restore_of(&by.who, home, &items)?;
        self.spawn_batch(&id);
        Ok(Reply::Json(json!({"job": id, "total": items.len()}), 202))
    }

    /// The next chunk of a restore job. Ok(true) = more to do.
    pub(super) fn restore_step(&self, id: &str, mut rec: Value, ids: &[String], next: usize) -> io::Result<bool> {
        let end = next + one_bin(&rec, &ids[next..]);
        let late = match self.restore_chunk(id, &mut rec, &ids[next..end])? {
            #[cfg(test)]
            Chunk::Stopped => return Ok(false),
            Chunk::Over(why) => {
                self.close_batch(id, rec, "failed", &why)?;
                return Ok(false);
            }
            Chunk::Done(late) => late,
        };
        rec["next"] = json!(end);
        chunk_over(&mut rec);
        late.and(self.save_batch(id, &rec)).map_err(|e| failed_reads::landed(&e))?;
        Ok(true)
    }

    /// One chunk, all in one Bin (under the store lock): the person's rights now, every target name reserved
    /// and written to the record (`pending`, `moving`), then the moves, then the records and ids saved
    /// once each, then Activity. An error = nothing moved.
    fn restore_chunk(&self, id: &str, rec: &mut Value, keys: &[String]) -> io::Result<Chunk> {
        let mut failed = rec["failed"].as_object().cloned().unwrap_or_default();
        let mut results = rec["results"].as_object().cloned().unwrap_or_default();
        let mut marks = rec["marks"].as_object().cloned().unwrap_or_default();
        let open: Vec<&String> = keys.iter().filter(|k| !failed.contains_key(*k) && !results.contains_key(*k)).collect();
        let Some(space) = open.first().map(|k| place_of(rec, k).0.to_string()) else { return Ok(Chunk::Done(Ok(()))) };
        let who = s(rec, "who").to_string();
        // Before anything moves: who is asking, and which of these are theirs to put back now.
        let reads = failed_reads::count_here_but_locks();
        if let Err(no) = Starter::of(self, rec).same_account() {
            return Ok(Chunk::Over(no.why));
        }
        let may = self.bin_who(&space, &who);
        // Card 381 B (data review r2): unreadable = an error, nothing moves (an empty read would
        // miss a leftover "forgetting" mark and the ids would never go back).
        let bins = self.try_load_json(&self.bin_index_path())?;
        let mut theirs = Vec::new();
        for key in open {
            let name = place_of(rec, key).1.to_string();
            let info = bins.get(&self.bin_key(&space, &name)).cloned().unwrap_or(json!({}));
            let want = rec["want"][key].as_str().unwrap_or("");
            let mine = match &may {
                Ok(BinWho { access: Some(a), .. }) => self.deleter_may(a, &who, &info),
                _ => Mine::Yes,
            };
            match (&may, mine) {
                (Err(b), _) => drop(failed.insert(key.clone(), json!(b.msg))),
                (_, Mine::Yes) if want.is_empty() || want == id_in_record(&info) => theirs.push((key.clone(), name, info)),
                (_, Mine::Lost) if want.is_empty() || want == id_in_record(&info) => {
                    failed.insert(key.clone(), json!(binroles::LOST));
                }
                _ => self.not_in_bin(&space, &who, key, want, &mut failed, &mut results),
            }
        }
        let drive_unsure = matches!(&may, Err(b) if b.code == 404) && !self.bin_access(&who).knows_my_drives(self);
        if drive_unsure || failed_reads::count_here_but_locks() != reads {
            return Ok(Chunk::Over(No::unread().why));
        }
        let several = rec["home"].is_string();
        let items = match if theirs.is_empty() { Ok(HashMap::new()) } else { self.bin_items(&space) } {
            // Of several Bins one is away: the others go on.
            Err(_) if several => {
                for (key, ..) in theirs.drain(..) {
                    marks.insert(key.clone(), json!(MARK_AGAIN));
                    failed.insert(key, json!(BIN_UNREAD));
                }
                HashMap::new()
            }
            items => items?,
        };
        // Card 514: the ids are read before anything moves too.
        self.load_index();
        self.load_folders();
        self.records_read()?;
        let foreign = matches!(&may, Ok(b) if b.foreign);
        let shown = |place: &str| self.bin_place(foreign, &who, place);
        let mut planned: Vec<(String, String, PathBuf, String)> = Vec::new();
        let (mut taken, mut moving) = (BTreeSet::new(), Map::new());
        for (key, name, info) in theirs {
            let want = rec["want"][&key].as_str().unwrap_or("");
            let Some(dir) = items.get(&name) else {
                self.not_in_bin(&space, &who, &key, want, &mut failed, &mut results);
                continue;
            };
            if rec["jobs"][&key].as_str().is_some_and(|job| !self.binned_by(job, &info)) {
                failed.insert(key, json!(DELETED_AGAIN));
                continue;
            }
            let original = info["original"].as_str().unwrap_or(&name);
            // The id says which file is meant; the place may read otherwise to them now.
            let expect = rec["expect"][&key].as_str().filter(|_| want.is_empty());
            let expect = self.place_meant(foreign, &who, expect, original);
            let why = match self.back_target(&space, &name, dir, &info, expect, false, true) {
                Ok(Back::To(t)) if matches!(probe(self.lstat(&t)), Probe::Unknown(_)) => {
                    marks.insert(key.clone(), json!(MARK_AGAIN));
                    "Starbase couldn't see whether its place is free. Try again.".to_string()
                }
                Ok(Back::To(t)) if taken.insert(t.clone()) => {
                    moving.insert(
                        name.clone(),
                        json!({
                            "ino": inode(&dir.join(&name)), "id": id_in_record(&info), "folder": dir.join(&name).is_dir(),
                            "original": original, "deleted": info["deleted"], "bin": dir.strip_prefix(&self.root).unwrap_or(dir).to_string_lossy(),
                        }),
                    );
                    planned.push((key, name, dir.clone(), t));
                    continue;
                }
                Ok(Back::To(_)) => "Another item is going back under that name: put this one back on its own.".to_string(),
                Ok(Back::Copy(..)) if foreign => "That can't be put back from here.".to_string(),
                Ok(Back::Copy(..)) => "It was on another disk: put it back on its own from the Bin.".to_string(),
                Err(b) => {
                    if for_the_moment(&b) {
                        marks.insert(key.clone(), json!(MARK_AGAIN));
                    }
                    b.msg
                }
            };
            failed.insert(key, json!(why));
        }
        // Card 381 B (data review MUST 1): leftover "forgetting" marks of the items going back are
        // cleared and saved BEFORE any move (read strictly: unreadable = nothing moves).
        let marked: Vec<String> = planned.iter().map(|(_, n, ..)| self.bin_key(&space, n)).collect();
        if marked.iter().any(|k| bins.get(k).is_some_and(|i| i.get("forgetting").is_some())) {
            let unmarked = self.try_load_json(&self.bin_index_path()).and_then(|mut fresh| self.unmark_put_back(&marked, &mut fresh));
            if let Err(e) = unmarked {
                planned.iter().for_each(|(.., t)| self.free_reserved(t));
                return Err(e);
            }
        }
        #[cfg(test)]
        after_planning(self);
        rec["space"] = json!(space);
        rec["pending"] = Value::Object(planned.iter().map(|(_, n, _, t)| (n.clone(), json!(t))).collect());
        rec["moving"] = Value::Object(moving);
        rec["failed"] = Value::Object(failed.clone());
        rec["marks"] = Value::Object(marks.clone());
        rec["results"] = Value::Object(results.clone());
        rec["chunk"] = json!(true);
        // Card 514: read whole right before the first move: planning looks at the records too.
        // Card 535: and without the ids of what stood at those places later.
        let places: Vec<&str> = planned.iter().map(|(.., t)| t.as_str()).collect();
        let free = || planned.iter().for_each(|(.., t)| self.free_reserved(t));
        let mut index = self.load_index();
        let left = self.forget_left_at(&mut index, &places).inspect_err(|_| free())?;
        let ready = self.before(&index, &["bin.json"]).and_then(|before| self.save_batch(id, rec).map(|()| before));
        let mut before = match ready {
            Ok(before) => before,
            Err(e) => {
                free();
                if let Some(left) = left {
                    self.give_back(left, &mut index, &places.join(", "))?;
                }
                return Err(e);
            }
        };
        #[cfg(test)]
        if stops_at(0) {
            return Ok(Chunk::Stopped);
        }
        #[cfg(test)]
        super::super::tests::meanwhile();
        let mut empty: Vec<String> = Vec::new();
        let mut back = Vec::new();
        for (key, name, dir, target) in planned {
            match self.move_back(&dir, &name, &target) {
                Ok(()) => {
                    crate::spaces::away_binned(self, &dir.join(&name), &self.full(&target));
                    back.push(Landed { key, name, target, known: None });
                }
                Err(b) => {
                    self.free_reserved(&target);
                    if !free_place::went(fs::symlink_metadata(dir.join(&name)), self.lstat(&target)) {
                        empty.push(target);
                        if for_the_moment(&b) {
                            marks.insert(key.clone(), json!(MARK_AGAIN));
                        }
                    }
                    failed.insert(key, json!(b.msg));
                }
            }
        }
        #[cfg(test)]
        if stops_at(1) || CRASH_AFTER_RECORD.with(std::cell::Cell::get) {
            return Ok(Chunk::Stopped);
        }
        let given = match &left {
            Some(left) if !empty.is_empty() => {
                let empty: Vec<&str> = empty.iter().map(String::as_str).collect();
                self.give_back_some(left, &mut before.index, &mut before.folders, &empty)
            }
            _ => Ok(()),
        };
        let mut ids = Vec::new();
        let late = self.finish_restored(&space, &back, &mut results, &mut ids, &shown, before).and(given);
        #[cfg(test)]
        if stops_at(2) {
            return Ok(Chunk::Stopped);
        }
        self.note_put_back(id, &who, &space, &back, &ids);
        #[cfg(test)]
        if stops_at(3) {
            return Ok(Chunk::Stopped);
        }
        rec["failed"] = Value::Object(failed);
        rec["marks"] = Value::Object(marks);
        rec["results"] = Value::Object(results);
        Ok(Chunk::Done(late))
    }

    /// Whether `job` put the item with this Bin record there. A record that names no job (a single delete's, or one
    /// of a server from before) is the job's when it was made while that job ran, both seconds included.
    fn binned_by(&self, job: &str, info: &Value) -> bool {
        if !s(info, "job").is_empty() {
            return s(info, "job") == job;
        }
        let Some(rec) = self.batch_rec(job) else { return false };
        let (Some(at), Some(from)) = (info["deleted"].as_i64(), rec["started"].as_i64()) else { return false };
        from <= at && rec["ended"].as_i64().is_none_or(|to| at <= to)
    }

    /// Activity: `who` put the file `id` back ("" = it was a folder).
    pub(crate) fn noted_back(&self, who: &str, id: &str) {
        if self.index().contains_key(id) {
            crate::activity::note_put_back(self, &[id.to_string()], who, "");
        }
    }

    /// The item `key` isn't in the Bin (for them). The file `want` they mean may be back already: a second
    /// Undo, or one whose answer was lost.
    fn not_in_bin(&self, space: &str, who: &str, key: &str, want: &str, failed: &mut Map<String, Value>, results: &mut Map<String, Value>) {
        match self.already_back(who, want) {
            Some(path) => {
                let name = key.strip_prefix(&format!("{space}/")).unwrap_or(key);
                results.insert(key.to_string(), json!({"bin": name, "path": path, "already": true}));
            }
            None => drop(failed.insert(key.to_string(), json!(NOT_IN_BIN))),
        }
    }

    /// Where the file `id` is, as `who` may see it, when it is in its place and they may open it.
    pub(crate) fn already_back(&self, who: &str, id: &str) -> Option<String> {
        let path = self.index().get(id).filter(|_| !id.is_empty())?.clone();
        self.lstat(&path).ok()?;
        if !self.spaces || who.is_empty() || (space_of(&path) == who && !crate::mounts::private_path(&path)) {
            return Some(path);
        }
        let user = crate::auth::users(self).into_iter().find(|u| u.username == who);
        let access = crate::sharing::Access::cached(self, true, user.as_ref(), false);
        let opens = access.file_paths.contains_key(id) && access.file_role(id) >= crate::sharing::Role::View;
        opens.then(|| self.bin_place(true, who, &path))
    }

    /// A name reserved for a move that did not happen (an empty file) is freed again.
    pub(in crate::store) fn free_reserved(&self, target: &str) {
        let f = self.full(target);
        if f.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() == 0) {
            let _ = fs::remove_file(f);
        }
    }

    /// Items moved back to their targets: their ids go back in index.json and folders.json (one
    /// pass each), then their Bin records go (bin.json last, and only once the ids are saved).
    /// `before` = the ids, and the Bin's records; `ids` gets the files' own ids, `results` a row for each item
    /// with its places as `shown`.
    fn finish_restored(
        &self,
        space: &str,
        back: &[Landed],
        results: &mut Map<String, Value>,
        ids: &mut Vec<String>,
        shown: &dyn Fn(&str) -> String,
        mut before: whole_change::Before,
    ) -> io::Result<()> {
        if back.is_empty() {
            return Ok(());
        }
        let mut bins = before.others.pop().map(|(_, bins)| bins).unwrap_or_default();
        let (mut files, mut folders_back) = (Vec::new(), Vec::new());
        for Landed { key, name, target, known } in back {
            let info = known.clone().or_else(|| bins.remove(&self.bin_key(space, name))).unwrap_or(json!({}));
            ids.extend(info["files"][""].as_str().map(str::to_string));
            let at = |sub: &str| if sub.is_empty() { target.clone() } else { format!("{target}/{sub}") };
            for (kind, out) in [("files", &mut files), ("folders", &mut folders_back)] {
                for (sub, fid) in info[kind].as_object().into_iter().flatten() {
                    if let Some(fid) = fid.as_str() {
                        out.push((fid.to_string(), at(sub)));
                    }
                }
            }
            results.insert(key.clone(), json!({"bin": name, "original": shown(info["original"].as_str().unwrap_or(name)), "path": shown(target)}));
        }
        let put = |map: &mut Index, back: Vec<(String, String)>| {
            let paths: HashSet<String> = back.iter().map(|(_, p)| p.clone()).collect();
            map.retain(|_, p| !paths.contains(p.as_str()));
            map.extend(back);
        };
        put(&mut before.index, files);
        put(&mut before.folders, folders_back);
        let index = self.save_whole(&self.index_path(), || self.save_index(&before.index));
        let folders = self.save_whole(&self.folders_path(), || self.save_folders(&before.folders));
        index.and(folders)?;
        let bins = Value::Object(bins);
        self.save_whole(&self.bin_index_path(), || self.save_json(&self.bin_index_path(), &bins))
    }

    /// Activity of what job `id` put back, once: of each file, and of the drive when it was a drive's Bin.
    fn note_put_back(&self, id: &str, who: &str, space: &str, back: &[Landed], ids: &[String]) {
        crate::activity::note_put_back(self, ids, who, id);
        let mut paths: Vec<String> = back.iter().map(|b| format!("{space}/{}", b.name)).collect();
        paths.sort();
        crate::drive_activity::note_items_once(self, who, "restored", &paths, id);
    }

    /// Before the folder and the Bin of `name` go to somebody else: what was cut off while it went back from or to
    /// them is finished, for its Bin and its places are not where the job says afterwards. An error: it can't be
    /// finished now. Call under the store lock.
    pub(crate) fn finish_half_back(&self, name: &str) -> io::Result<()> {
        for (id, mut rec) in self.try_load_json(&self.batches_path())? {
            if !(open(&rec) && s(&rec, "op") == "restore" && rec["chunk"] == json!(true)) {
                continue;
            }
            let mut to = rec["pending"].as_object().into_iter().flatten().filter_map(|(_, t)| t.as_str());
            let touched = s(&rec, "space") == name || to.any(|t| space_of(t) == name);
            if !touched && s(&rec, "who") != name {
                continue;
            }
            match self.recover_restore_chunk(&id, &mut rec) {
                Ok(()) => self.spawn_batch(&id),
                Err(e) => {
                    eprintln!("batch {id}: a cut-off chunk can't be finished before {name:?} goes: {e}");
                    if touched {
                        return Err(e);
                    }
                }
            }
        }
        Ok(())
    }

    /// At a start: the chunk a stop cut off. What had moved gets its ids and records now; for what had not, the
    /// reserved name is freed and the next step asks for it again. An error: which is which is not known (its
    /// Bin is away, a list can't be read), so nothing is changed and it is left for the next start.
    pub(super) fn recover_restore_chunk(&self, id: &str, rec: &mut Value) -> io::Result<()> {
        let (who, space) = (s(rec, "who").to_string(), s(rec, "space").to_string());
        let pending = rec["pending"].as_object().cloned().unwrap_or_default();
        let items = self.bin_items(&space)?;
        // The Bin a record names may be on a share that is away now.
        let before = self.before(&self.load_index(), &["bin.json"])?;
        let bins = &before.others[0].1;
        for name in pending.keys() {
            if let Some(info) = bins.get(&self.bin_key(&space, name)) {
                fs::metadata(self.record_bin(&space, info))?;
            }
            if let Some(bin) = rec["moving"][name]["bin"].as_str() {
                fs::metadata(self.full(bin))?;
            }
        }
        let mut failed = rec["failed"].as_object().cloned().unwrap_or_default();
        let mut results = rec["results"].as_object().cloned().unwrap_or_default();
        let (mut back, mut followed) = (Vec::new(), Vec::new());
        for (name, target) in pending {
            let Some(target) = target.as_str().map(str::to_string) else { continue };
            let (key, in_bin) = (key_of(rec, &space, &name), items.get(&name));
            let was = &rec["moving"][&name];
            let record = bins.get(&self.bin_key(&space, &name));
            let bin = match was["bin"].as_str() {
                Some(bin) => self.full(bin),
                None => record.map_or_else(|| self.bin(&space), |info| self.record_bin(&space, info)),
            };
            let from = bin.join(&name);
            if !was.is_object() {
                // From a server that didn't note which file it was.
                match in_bin {
                    Some(_) => self.free_reserved(&target),
                    None => {
                        followed.push((from, self.full(&target)));
                        back.push(Landed { key, name, target, known: None });
                    }
                }
                continue;
            }
            let (file, folder) = (s(was, "id"), was["folder"] == json!(true));
            let is_it = |path: &Path| was["ino"].is_u64() && inode(path) == was["ino"].as_u64();
            let record = record.is_some_and(|i| {
                id_in_record(i) == file && i["deleted"] == was["deleted"] && i["original"].as_str().unwrap_or(&name) == s(was, "original")
            });
            if in_bin.is_some_and(|dir| record || is_it(&dir.join(&name))) {
                self.free_reserved(&target);
                continue;
            }
            let now = if folder { before.folders.get(file) } else { before.index.get(file) };
            let elsewhere = now.filter(|p| **p != target);
            // A folder without its record has only its own id left: right only when all were saved.
            if is_it(&self.full(&target)) && elsewhere.is_none() && (record || !folder || now.is_some()) {
                let ids = if file.is_empty() { json!({}) } else { json!({"": file}) };
                let kind = if folder { "folders" } else { "files" };
                let known = (!record).then(|| json!({"original": was["original"], kind: ids}));
                followed.push((from, self.full(&target)));
                back.push(Landed { key, name, target, known });
            } else if elsewhere.is_some_and(|p| is_it(&self.full(p)))
                && let Some(path) = self.already_back(&who, file)
            {
                results.insert(key, json!({"bin": name, "path": path, "already": true}));
            } else {
                failed.insert(key, json!(NOT_FOUND_AGAIN));
            }
        }
        let foreign = self.spaces && !who.is_empty() && space != who && !crate::drives::is_drive_space(&space);
        let shown = |place: &str| self.bin_place(foreign, &who, place);
        let mut ids = Vec::new();
        self.finish_restored(&space, &back, &mut results, &mut ids, &shown, before)?;
        followed.iter().for_each(|(from, to)| crate::spaces::away_binned(self, from, to));
        self.note_put_back(id, &who, &space, &back, &ids);
        rec["failed"] = Value::Object(failed);
        rec["results"] = Value::Object(results);
        chunk_over(rec);
        self.save_batch(id, rec)
    }
}

fn chunk_over(rec: &mut Value) {
    rec["chunk"] = json!(false);
    for k in ["pending", "moving"] {
        rec.as_object_mut().map(|o| o.remove(k));
    }
}
