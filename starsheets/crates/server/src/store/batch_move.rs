//! Card 189 slice 4: many files moved as one job. `POST api/files/batch {"op": "move",
//! "folder": "ann/Box", "ids": […]}`, or per item `"items": [{"id", "folder", "from", "as"}, …]`
//! (an Undo: each file back to its own old folder under its exact old name, if it is still where
//! the move left it, as one Move with `?from=&as=` does).
//!
//! Each item follows the single Move rule: the same folder changes nothing, a taken name gets the
//! next numbered one (or, with `as`, fails alone), a file being moved or a folder being moved into
//! refuses. Same-disk items are renames, chunked like the batch Bin: per chunk every target name
//! is claimed first and written to the job record (`pending`), then the renames, then index.json
//! once. Items going to another disk are handed to the existing transfer jobs, never more than
//! [`MAX_RUNNING`] of this job's at once (the job waits between chunks for a place).
//!
//! Every result carries `from`, `path` and an `undo` item ready to send back in a move batch.

use super::*;
use crate::store::transfer::MAX_RUNNING;

/// How long the job waits for one of its transfers to finish before it tries again.
pub(super) const WAIT_FOR_TRANSFER: std::time::Duration = std::time::Duration::from_millis(200);

/// Why a file of a move that a later start ended was not moved.
const NOT_FINISHED: &str = "The server stopped during this move and could not finish it. This file was left where it is.";

/// The files of the chunk in hand: (id, from, to).
fn pending_of(rec: &Value) -> Vec<(String, String, String)> {
    let all = rec["pending"].as_object().into_iter().flatten();
    all.filter_map(|(id, p)| Some((id.clone(), p[0].as_str()?.to_string(), p[1].as_str()?.to_string()))).collect()
}

fn result(fid: &str, from: &str, to: &str) -> Value {
    json!({"from": from, "path": to, "name": base_of(to),
        "undo": {"id": fid, "folder": parent_of(from), "from": to, "as": base_of(from)}})
}

impl Store {
    /// Records a move job: `moves` = id -> {"folder", "from"?, "as"?}; `refused` as for Bin.
    pub(crate) fn create_move(&self, who: &str, ids: &[String], moves: Map<String, Value>, refused: &Map<String, Value>) -> io::Result<String> {
        self.new_batch(who, "move", ids, refused, json!({"moves": moves}))
    }

    /// This job's transfers that are still running.
    pub(super) fn job_open_transfers(&self, results: &Map<String, Value>) -> usize {
        let all = self.load_transfers();
        results.values().filter_map(|r| r["transfer"].as_str()).filter(|t| all.get(*t).is_some_and(|r| s(r, "state") != "closed")).count()
    }

    /// How the transfer of result `r` of file `fid` ended; None while it is still going. `all` =
    /// the transfers' records, `index` = where the files are.
    fn transfer_end(&self, fid: &str, r: &Value, all: &Map<String, Value>, index: &Index) -> Option<Result<Value, String>> {
        const STAYED: &str = "It wasn't moved. Nothing was changed.";
        let id = s(r, "transfer");
        let from = s(r, "from");
        let Some(t) = all.get(id) else {
            // Its record is gone (they are kept for a day): the place of the file tells.
            let stayed = index.get(fid).is_some_and(|p| p == from) && self.full(from).symlink_metadata().is_ok();
            return Some(if stayed { Err(STAYED.to_string()) } else { Ok(r.clone()) });
        };
        let landed = match s(t, "state") {
            "closed" => s(t, "result") == "done",
            _ if transfer::runs(id) => return None,
            // Its end was cut off by a fault; the next start finishes it. It is at its new place from here on.
            state => matches!(state, "swapped" | "aside"),
        };
        if !landed {
            return Some(Err(Some(s(t, "message")).filter(|m| !m.is_empty()).unwrap_or(STAYED).to_string()));
        }
        // The name it was to have can have been taken meanwhile: Undo needs the one it got.
        let mut done = result(fid, from, s(t, "target"));
        done["transfer"] = json!(id);
        Some(Ok(done))
    }

    /// Card 356: "moved" is what landed. Each result whose transfer has ended is marked `landed`, or
    /// goes to `failed` with the transfer's words. Returns how many are still going, and whether
    /// `rec` changed. A list that can't be read now says nothing: all are still going.
    pub(super) fn settle_moves(&self, rec: &mut Value) -> (usize, bool) {
        let unsettled = |r: &Value| r["transfer"].is_string() && r["landed"] != json!(true);
        let ids: Vec<String> = rec["results"].as_object().into_iter().flatten().filter(|(_, r)| unsettled(r)).map(|(f, _)| f.clone()).collect();
        if ids.is_empty() {
            return (0, false);
        }
        let Ok(all) = self.try_load_json(&self.transfers_path()) else { return (ids.len(), false) };
        let index = self.raw_index();
        if self.records_read().is_err() {
            return (ids.len(), false);
        }
        let mut open = 0;
        for fid in &ids {
            match self.transfer_end(fid, &rec["results"][fid], &all, &index) {
                None => open += 1,
                Some(Ok(mut r)) => {
                    r["landed"] = json!(true);
                    rec["results"][fid] = r;
                }
                Some(Err(why)) => {
                    rec["results"].as_object_mut().map(|o| o.remove(fid));
                    rec["failed"][fid] = json!(why);
                }
            }
        }
        (open, open < ids.len())
    }

    /// Move job `id` has nothing to do but wait for transfers that are all still going.
    pub(super) fn only_waits(&self, id: &str) -> bool {
        let Some(mut rec) = self.batch_rec(id).filter(|r| s(r, "op") == "move" && s(r, "state") == "running") else { return false };
        let over = rec["cancel"] == json!(true) || rec["next"].as_u64().unwrap_or(0) as usize >= ids_of(&rec, "ids").len();
        over && rec["waiting"] == json!(true) && matches!(self.settle_moves(&mut rec), (1.., false))
    }

    /// One chunk of a move job (under the store lock). Returns where the next step starts (less
    /// than the chunk's end when it waits for a transfer place) and what could not be saved after files
    /// had moved, or None (tests: stopped dead). An error = nothing moved.
    pub(super) fn move_chunk(&self, id: &str, rec: &mut Value, ids: &[String], next: usize) -> io::Result<Option<(usize, io::Result<()>)>> {
        // Card 277: the names this step claims are filled or handed on by its end.
        let _claims = super::claims::Scope::enter();
        let who = s(rec, "who").to_string();
        let moves = rec["moves"].as_object().cloned().unwrap_or_default();
        let mut failed = rec["failed"].as_object().cloned().unwrap_or_default();
        let mut results = rec["results"].as_object().cloned().unwrap_or_default();
        let mut index = self.load_index();
        self.records_read()?;
        // Card 356: what the starter may do now, not when the job began.
        let starter = crate::starter::Starter::of(self, rec);
        let mut running = self.job_open_transfers(&results);
        let mut across: HashMap<(PathBuf, String), bool> = HashMap::new();
        let mut planned: Vec<(String, String, String)> = Vec::new();
        let mut stop = None;
        for (k, fid) in ids.iter().enumerate() {
            if failed.contains_key(fid) || results.contains_key(fid) {
                continue;
            }
            let item = &moves[fid.as_str()];
            let r = (|| -> R<Option<(String, String)>> {
                let path = index
                    .get(fid)
                    .filter(|p| !self.held('f', fid) && self.full(p).is_file())
                    .cloned()
                    .ok_or_else(|| Bad::new(404, "It is no longer there."))?;
                let q: HashMap<String, String> = item["from"].as_str().map(|f| ("from".to_string(), f.to_string())).into_iter().collect();
                still_at(&path, &q)?;
                let folder = rel(item["folder"].as_str())?;
                self.need_folder(&folder)?;
                if folder == parent_of(&path) {
                    return Ok(Some((path.clone(), path)));
                }
                let fpath = self.full(&path);
                let parent = fpath.parent().map(Path::to_path_buf).unwrap_or_default();
                let mut crossing = || *across.entry((parent.clone(), folder.clone())).or_insert_with(|| crosses(&fpath, &self.full(&folder)));
                // Before the look at rights, which costs time under the store lock at every try.
                if running >= MAX_RUNNING && crossing() {
                    return Ok(None); // waits for a place; nothing claimed yet
                }
                starter.may_move(fid, &path, &folder).map_err(|no| Bad::new(403, no.why))?;
                self.not_busy(&path)?;
                self.not_busy_into(&folder)?;
                let cross = crossing();
                let name = match item["as"].as_str() {
                    Some(want) => {
                        let (stem, ext) = renamed(&base_of(&path), &clean_name(Some(want)));
                        self.reserve_exact(&folder, &stem, &ext, None)?
                    }
                    None => {
                        let (stem, ext) = split_existing(&base_of(&path));
                        self.reserve_name(&folder, &stem, &ext, None)?
                    }
                };
                let target = join(&folder, &name);
                if cross {
                    // Across disks: a transfer job (card 179); the id follows when it lands.
                    let Reply::Json(v, _) = self.job_on_claim(&mut index, false, &path, &target, &who)? else {
                        return Err(Bad::new(500, "no transfer job"));
                    };
                    running += 1;
                    let mut r = result(fid, &path, &target);
                    r["transfer"] = v["job"].clone();
                    results.insert(fid.clone(), r);
                    return Ok(Some((String::new(), String::new())));
                }
                planned.push((fid.clone(), path.clone(), target.clone()));
                Ok(Some((String::new(), String::new())))
            })();
            match r {
                Ok(None) => {
                    stop = Some(next + k);
                    break;
                }
                Ok(Some((from, to))) if !from.is_empty() => {
                    results.insert(fid.clone(), result(fid, &from, &to));
                }
                Ok(Some(_)) => {}
                Err(b) => {
                    // Card 318: worded for the starter now; a hidden name is never stored.
                    failed.insert(fid.clone(), json!(crate::place::worded_for_starter(self, &who, b)));
                }
            }
        }
        #[cfg(test)]
        super::after_planning(self);
        rec["pending"] = Value::Object(planned.iter().map(|(f, from, to)| (f.clone(), json!([from, to]))).collect());
        rec["failed"] = Value::Object(failed.clone());
        rec["results"] = Value::Object(results.clone());
        rec["chunk"] = json!(true);
        // Card 514: checked again right before the first move: planning looks at the records too.
        // Card 535: and none of the ids earlier files left at the names just claimed.
        let places: Vec<&str> = planned.iter().map(|(_, _, to)| to.as_str()).collect();
        let free = || planned.iter().for_each(|(_, _, to)| self.free_reserved(to));
        let left = self.forget_left_at(&mut index, &places).inspect_err(|_| free())?;
        if let Err(e) = self.save_batch(id, rec) {
            free();
            if let Some(before) = left {
                self.give_back(before, &mut index, &places.join(", "))?;
            }
            return Err(e);
        }
        #[cfg(test)]
        crate::store::tests::meanwhile();
        let mut empty: Vec<String> = Vec::new();
        let mut landed: Vec<(String, String, String)> = Vec::new();
        for (fid, from, to) in planned {
            let src = self.full(&from);
            match with_sidecar(&src, &sidecar_of(&src), &self.full(&to), false) {
                Ok(()) => {
                    index.insert(fid.clone(), to.clone());
                    results.insert(fid.clone(), result(&fid, &from, &to));
                    // Photos follows under the store lock, as a single Move (card 275).
                    crate::photolink::file_moved(self, &from, &to);
                    landed.push((fid, from, to));
                }
                Err(b) => {
                    if !free_place::went(self.lstat(&from), self.lstat(&to)) {
                        empty.push(to);
                    }
                    failed.insert(fid, json!(b.msg));
                }
            }
        }
        #[cfg(test)]
        if CRASH_AFTER_RECORD.with(std::cell::Cell::get) {
            return Ok(None);
        }
        // Card 514: from here on nothing returns early.
        let given = match &left {
            Some(before) if !empty.is_empty() => {
                let mut folders = self.load_folders();
                let empty: Vec<&str> = empty.iter().map(String::as_str).collect();
                self.records_read().and_then(|()| self.give_back_some(before, &mut index, &mut folders, &empty))
            }
            _ => Ok(()),
        };
        let saved = if landed.is_empty() { Ok(()) } else { self.save_whole(&self.index_path(), || self.save_index(&index)) };
        // Card 303 S2 (I2, M1): only items that LANDED end their sharing (a failed item keeps
        // it), once the ids are saved there.
        let ended = crate::sharing::after_files_landed(self, &landed);
        self.note_landed(&who, &landed);
        rec["failed"] = Value::Object(failed);
        rec["results"] = Value::Object(results);
        rec["waiting"] = json!(stop.is_some());
        Ok(Some((stop.unwrap_or(next + ids.len()), saved.and(ended).and(given))))
    }

    /// The Activity of files a job moved, each (id, from, to), once everything else about them is saved.
    fn note_landed(&self, who: &str, landed: &[(String, String, String)]) {
        // Card 303 slice 7b-B: one line per drive per chunk.
        let moves: Vec<(String, String)> = landed.iter().map(|(_, from, to)| (from.clone(), to.clone())).collect();
        crate::drive_activity::note_moves(self, who, &moves);
        // Details: "moved it" per file, with its folder, as a single Move writes it.
        let mut by_folder: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (fid, _, to) in landed {
            by_folder.entry(parent_of(to)).or_default().push(fid.clone());
        }
        for (folder, fids) in by_folder {
            crate::activity::note_many(self, &fids, who, "moved", &folder);
        }
    }

    /// At start: a move chunk cut off by a restart. Moved before the stop: its id follows it now, and
    /// so does all that follows a move (Photos isn't running yet; its scan sees the move). Not moved:
    /// the claimed name is freed and the next step tries it again. An error: `rec` says what to finish at a
    /// later start ([`Self::wait_for_start`]). People have used the files by then, so that start only finishes
    /// what surely landed; it moves nothing more, and the job ends.
    pub(super) fn recover_move_chunk(&self, rec: &mut Value) -> io::Result<()> {
        let mut index = self.load_index();
        let mut results = rec["results"].as_object().cloned().unwrap_or_default();
        let pending = pending_of(rec);
        // An id at a third place: somebody moved it since, so this is a later start, also when `waited` could not be saved.
        let gone_on = pending.iter().any(|(id, from, to)| index.get(id).is_some_and(|p| p != from && p != to));
        let waited = rec["waited"].is_object() || gone_on;
        let mut landed: Vec<(String, String, String)> = Vec::new();
        for (fid, from, to) in pending {
            let left = self.full(&from).symlink_metadata().is_err();
            // The file at `to` is the one that was moved there, not another one put there since.
            let same = if waited { !rec["waited"][&fid].is_null() && rec["waited"][&fid] == self.stamp(&to) } else { left };
            let here = match index.get(&fid) {
                Some(p) if *p == to => true,
                Some(p) => *p == from && left && same,
                None => same,
            };
            if here && self.full(&to).symlink_metadata().is_ok() {
                results.insert(fid.clone(), result(&fid, &from, &to));
                landed.push((fid, from, to));
            } else if !waited && !left {
                self.free_reserved(&to);
            }
        }
        if !landed.is_empty() {
            // Whatever id the file was given there meanwhile goes, as after "Put back".
            let places: HashSet<&str> = landed.iter().map(|(_, _, to)| to.as_str()).collect();
            index.retain(|_, p| !places.contains(p.as_str()));
            index.extend(landed.iter().map(|(id, _, to)| (id.clone(), to.clone())));
            self.save_index(&index)?; // refused when the list could not be read
            crate::sharing::after_files_landed(self, &landed)?;
            self.note_landed(s(rec, "who"), &landed);
        }
        if waited {
            let ids = ids_of(rec, "ids");
            let mut failed = rec["failed"].as_object().cloned().unwrap_or_default();
            for id in ids.iter().filter(|id| !results.contains_key(*id)) {
                failed.entry(id.clone()).or_insert_with(|| json!(NOT_FINISHED));
            }
            rec["failed"] = Value::Object(failed);
            rec["next"] = json!(ids.len());
        }
        rec["results"] = Value::Object(results);
        for k in ["pending", "waited"] {
            rec.as_object_mut().map(|o| o.remove(k));
        }
        rec["chunk"] = json!(false);
        Ok(())
    }

    /// The cut-off chunk of `rec` could not be finished at this start: which files lie where they were going,
    /// for a later one. What the first such start saw counts.
    pub(super) fn wait_for_start(&self, rec: &mut Value) {
        if !rec["waited"].is_object() {
            let there = pending_of(rec).into_iter().filter(|(_, from, _)| self.full(from).symlink_metadata().is_err());
            rec["waited"] = Value::Object(there.map(|(id, _, to)| (id, self.stamp(&to))).collect());
        }
    }

    /// The size and time of the file at `path`, which a move leaves as they are. Null: none there.
    fn stamp(&self, path: &str) -> Value {
        let m = self.full(path).symlink_metadata().ok().filter(|m| m.is_file());
        let ns = |m: &fs::Metadata| m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_nanos().to_string());
        m.map_or(Value::Null, |m| json!([m.len(), ns(&m)]))
    }

    /// POST files/batch with `{"op": "move", "folder": f, "ids": […]}` and/or
    /// `"items": [{"id", "folder"?, "from"?, "as"?}, …]`. `refused` comes from gate.rs.
    pub(super) fn start_move(&self, by: &Caller, v: &Value) -> R<Reply> {
        let (ids, moves) = move_items(v);
        if ids.is_empty() {
            return Err(Bad::new(400, "no ids"));
        }
        if ids.len() > BATCH_MAX {
            return Err(Bad::new(413, format!("at most {BATCH_MAX} at once")));
        }
        if moves.values().any(|m| m["folder"].as_str().unwrap_or("").is_empty()) {
            return Err(Bad::new(400, "which folder?"));
        }
        let id = self.create_move(&by.who, &ids, moves, by.checked()?)?;
        self.spawn_batch(&id);
        Ok(Reply::Json(json!({"job": id, "total": ids.len()}), 202))
    }
}

/// A move batch's items: ids in order, and id -> {"folder", "from"?, "as"?} (an item's own
/// folder, else the request's). Used by gate.rs's permission check too.
pub(crate) fn move_items(v: &Value) -> (Vec<String>, Map<String, Value>) {
    let top = v["folder"].as_str().unwrap_or("");
    let (mut ids, mut moves) = (Vec::new(), Map::new());
    let plain = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|i| json!({"id": i}));
    let items = v["items"].as_array().into_iter().flatten().filter(|i| i["id"].is_string()).cloned();
    for mut it in plain.chain(items) {
        let fid = it["id"].as_str().unwrap_or("").to_string();
        if fid.is_empty() || moves.contains_key(&fid) {
            continue;
        }
        if !it["folder"].is_string() {
            it["folder"] = json!(top);
        }
        it.as_object_mut().map(|o| o.remove("id"));
        ids.push(fid.clone());
        moves.insert(fid, it);
    }
    (ids, moves)
}
