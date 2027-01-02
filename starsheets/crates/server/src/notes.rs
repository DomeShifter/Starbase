//! Notes' own store (card 311, slice A): notebooks live in `<account>/.starbase-notes/`, never in
//! Drive. Drive's walkers skip dot names, so nothing here is listed, searched, zipped or shown in
//! Recent; the uploads sweep and the change watcher skip this folder by name as well.
//!
//! ```text
//! <account>/.starbase-notes/
//!     notebooks.json                  {"notebooks": {id: {file, name, created}}, "requests": {request id: id}}
//!     <name> – <id>.notes             the notebook ({"format":1,...}); file name fixed at creation
//!     .incoming/<random>.copying      a write in progress (temp + fsync + rename); never listed
//!     .bin/<id>.notes                 the Notes Bin (30 days), records in .bin/bin.json
//! ```
//! Truth = the files: a `.notes` file without an entry is listed as "Recovered notebook"; an entry
//! without its file is listed as `cant_find` and kept. Anything that can't be read (the account
//! folder missing, a link where a folder should be, a corrupt index) is "unavailable" (503), never
//! "no notebooks", and nothing is written over it. Every path is built here from the signed-in
//! account and a server-made id. Only the owner reaches their notebooks in this slice (sharing is
//! slice B); anyone else gets the same 404 as for a notebook that doesn't exist.
//! Callers hold the store lock (notebooks are small: at most 25 MB, like `api/files`).

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::sharing::{self, Item, Role};
use crate::store::{BIN_DAYS, Store, clean_name, random_hex};

/// The notebook folder inside each account's own space (a dot name: Drive never shows it).
pub const DIR: &str = ".starbase-notes";
const INDEX: &str = "notebooks.json";
const BIN: &str = ".bin";
const BIN_INDEX: &str = "bin.json";
const INCOMING: &str = ".incoming";
/// The biggest notebook (as `api/files`).
pub const MAX: u64 = 25 * 1024 * 1024;
const NOT_YOURS: &str = "That notebook isn't available to you";
const UNAVAILABLE: &str = "Your notebooks can't be reached right now. Nothing has been changed; try again in a moment.";
/// A clock that jumped forward more than this since the last look pauses the purge once.
const CLOCK_JUMP: i64 = 2 * 86400;
/// An item restored or touched this recently is never purged in the same pass.
const GRACE: i64 = 60;

/// What a route answers: JSON, or a notebook's bytes with its version.
#[derive(Debug)]
pub struct Answer {
    pub code: u16,
    pub json: Value,
    pub bytes: Option<Vec<u8>>,
    pub etag: Option<String>,
}

fn ok(v: Value) -> Answer {
    Answer { code: 200, json: v, bytes: None, etag: None }
}

fn bad(code: u16, msg: &str) -> Answer {
    Answer { code, json: json!({ "error": msg }), bytes: None, etag: None }
}

/// The notebook is there, the note isn't: the one 404 after which the page may let go of the note (card 680).
fn note_gone() -> Answer {
    Answer { code: 404, json: json!({ "error": "That note was deleted for good.", "gone": "note" }), bytes: None, etag: None }
}

fn unavailable() -> Answer {
    Answer { code: 503, json: json!({ "error": UNAVAILABLE, "state": "unavailable" }), bytes: None, etag: None }
}

/// Test hooks, per notebook folder (tests run side by side): seconds added to the clock, and
/// folders whose atomic writes fail after the temp file is flushed, before the rename.
#[cfg(test)]
pub static CLOCK_SHIFT: std::sync::Mutex<Vec<(PathBuf, i64)>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
pub static CRASH_BEFORE_RENAME: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
/// Folders where a delete stops after the file moved into the Bin, before the index is saved.
#[cfg(test)]
pub static CRASH_AFTER_BIN_MOVE: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
/// Hand-overs out of these notebook folders fail at the Nth copy (1 = the first).
#[cfg(test)]
pub static FAIL_HAND_OVER_AT: std::sync::Mutex<Vec<(PathBuf, usize)>> = std::sync::Mutex::new(Vec::new());

/// Server time in seconds (tests can move it for one notebook folder).
#[allow(unused_variables)]
fn now_s(dir: &Path) -> i64 {
    let t = crate::store::now() as i64;
    #[cfg(test)]
    let t = t + CLOCK_SHIFT.lock().unwrap().iter().filter(|(d, _)| d == dir).map(|(_, s)| *s).sum::<i64>();
    t
}

/// A notebook's version: the sha256 of its bytes, as the server reads them (never the client's).
pub fn version(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn valid_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// A folder that must be a plain folder (never a link, never a file).
fn plain_dir(p: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(p) {
        Ok(m) => Ok(m.file_type().is_dir()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(e),
        Err(e) => Err(e),
    }
}

/// The account's notebook folder, its Bin and its write area, each a plain folder (made when the
/// account folder is there and they aren't yet). None = unavailable.
struct Place {
    dir: PathBuf,
    bin: PathBuf,
    incoming: PathBuf,
}

fn place(store: &Store, space: &str) -> Option<Place> {
    if !plain_dir(&store.root).unwrap_or(false) && !fs::metadata(&store.root).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let home = if store.spaces {
        if space.is_empty() || space.contains('/') || space.starts_with('.') {
            return None;
        }
        let home = store.root.join(space);
        // The account folder must already be there (an unmounted or missing space is never
        // replaced by a new empty one here) and must not be a link.
        if !plain_dir(&home).ok()? {
            return None;
        }
        home
    } else {
        store.root.clone()
    };
    let dir = home.join(DIR);
    let made = |p: &Path| -> Option<()> {
        match plain_dir(p) {
            Ok(true) => Some(()),
            Ok(false) => None,
            Err(e) if e.kind() == io::ErrorKind::NotFound => fs::create_dir(p).ok(),
            Err(_) => None,
        }
    };
    made(&dir)?;
    let (bin, incoming) = (dir.join(BIN), dir.join(INCOMING));
    made(&bin)?;
    made(&incoming)?;
    Some(Place { dir, bin, incoming })
}

/// Writes `bytes` to `target` whole or not at all: a temp file in `.incoming`, flushed to disk,
/// renamed over, then the folder flushed.
fn write_atomic(incoming: &Path, target: &Path, bytes: &[u8]) -> io::Result<()> {
    write_if(incoming, target, bytes, || Ok(true)).map(|_| ())
}

/// The version of a file as it lies there now, without reading it.
fn seen_at(path: &Path) -> io::Result<String> {
    fs::metadata(path).map(|m| Store::file_version(&m))
}

/// The version each notebook had when it was read last, and how its file lay there then ([`seen_at`]): a page that asks
/// whether its notebook changed (`?since=`) needs no reading and hashing as long as it lies there the same (card 700).
static READ: std::sync::Mutex<std::collections::BTreeMap<PathBuf, (String, String)>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn read_before(path: &Path, seen: &str) -> Option<String> {
    READ.lock().unwrap().get(path).filter(|r| r.0 == seen).map(|r| r.1.clone())
}

fn has_read(path: &Path, seen: String, version: &str) {
    // Written just now: the next write could carry the same time, and would never be noticed.
    let settled = fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() >= 2));
    let mut read = READ.lock().unwrap();
    if !settled {
        read.remove(path);
        return;
    }
    if read.len() >= 1000 {
        read.clear();
    }
    read.insert(path.to_path_buf(), (seen, version.to_string()));
}

/// [`write_atomic`] over a notebook that was at `seen` ([`seen_at`]) before it was read: looked at
/// once more right before the new bytes become the file, as [`Store::write_over`] does for files (a
/// sync tool may have written it meanwhile). `false`: it changed, and is left as it is.
fn write_over(incoming: &Path, target: &Path, bytes: &[u8], seen: &str) -> io::Result<bool> {
    write_if(incoming, target, bytes, || match seen_at(target) {
        Ok(now) => Ok(now == seen),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    })
}

/// Writes `bytes` beside `target` and, if `still` says so then, makes it the file.
fn write_if(incoming: &Path, target: &Path, bytes: &[u8], still: impl FnOnce() -> io::Result<bool>) -> io::Result<bool> {
    let tmp = incoming.join(format!("{}.copying", random_hex(8)));
    let res = (|| {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        #[cfg(test)]
        if incoming.parent().is_some_and(|d| CRASH_BEFORE_RENAME.lock().unwrap().iter().any(|x| x == d)) {
            return Err(io::Error::other("test: crashed before the rename"));
        }
        #[cfg(test)]
        crate::nothing_lost_tests::about_to_replace(target);
        if !still()? {
            return Ok(false);
        }
        fs::rename(&tmp, target)?;
        if let Some(parent) = target.parent()
            && let Ok(d) = fs::File::open(parent)
        {
            let _ = d.sync_all();
        }
        Ok(true)
    })();
    if !matches!(res, Ok(true)) {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Reads a JSON object; a missing file is an empty one, anything unreadable or not an object is None.
fn read_obj(path: &Path) -> Option<Map<String, Value>> {
    match fs::read(path) {
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(Value::Object(m)) => Some(m),
            _ => None,
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Map::new()),
        Err(_) => None,
    }
}

fn save_obj(pl: &Place, path: &Path, m: &Map<String, Value>) -> io::Result<()> {
    write_atomic(&pl.incoming, path, &serde_json::to_vec_pretty(&Value::Object(m.clone())).unwrap_or_default())
}

/// The index: notebooks and the create requests already answered.
#[derive(Clone)]
struct Index {
    notebooks: Map<String, Value>,
    requests: Map<String, Value>,
}

fn load_index(pl: &Place) -> Option<Index> {
    let m = read_obj(&pl.dir.join(INDEX))?;
    let get = |k: &str| -> Option<Map<String, Value>> {
        match m.get(k) {
            None => Some(Map::new()),
            Some(Value::Object(o)) => Some(o.clone()),
            Some(_) => None,
        }
    };
    let notebooks = get("notebooks")?;
    // Every entry must name a file of this folder (a plain name): anything else = unreadable.
    for (id, e) in &notebooks {
        let f = e.get("file").and_then(Value::as_str).unwrap_or("");
        if !valid_id(id) || f.is_empty() || f.contains('/') || f.starts_with('.') || !f.ends_with(".notes") {
            return None;
        }
    }
    Some(Index { notebooks, requests: get("requests")? })
}

fn save_index(pl: &Place, ix: &Index) -> io::Result<()> {
    let mut m = Map::new();
    m.insert("notebooks".into(), Value::Object(ix.notebooks.clone()));
    m.insert("requests".into(), Value::Object(ix.requests.clone()));
    save_obj(pl, &pl.dir.join(INDEX), &m)
}

/// The Bin's records: {"items": {id: {name, file, deleted, first_seen?}}, "clock": last look}.
fn load_bin(pl: &Place) -> Option<Map<String, Value>> {
    let mut m = read_obj(&pl.bin.join(BIN_INDEX))?;
    match m.get("items") {
        None => {
            m.insert("items".into(), json!({}));
        }
        Some(Value::Object(_)) => {}
        Some(_) => return None,
    }
    Some(m)
}

/// What a person names to delete a Bin item for good: its key plus the id of this binning, so a notebook
/// restored and binned again is a different ticket (an old click never deletes the newer copy).
fn ticket(key: &str, rec: &Value) -> String {
    match rec.get("bid").and_then(Value::as_str) {
        Some(b) if !b.is_empty() => format!("{key}.{b}"),
        _ => key.to_string(),
    }
}

fn items(bin: &mut Map<String, Value>) -> &mut Map<String, Value> {
    bin.get_mut("items").and_then(Value::as_object_mut).expect("checked on load")
}

/// The `.notes` files in the folder (plain files only, never links or dot names).
fn files_in(dir: &Path) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).ok()? {
        let e = e.ok()?;
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with('.') || !n.ends_with(".notes") {
            continue;
        }
        if e.file_type().ok()?.is_file() {
            out.push(n);
        }
    }
    out.sort();
    Some(out)
}

fn names(ix: &Index, except: &str) -> Vec<String> {
    ix.notebooks.iter().filter(|(id, _)| *id != except).filter_map(|(_, e)| e.get("name").and_then(Value::as_str)).map(str::to_lowercase).collect()
}

/// "Notes", then "Notes (2)", "Notes (3)"…: the first display name no other notebook has.
fn unique(base: &str, taken: &[String]) -> String {
    if !taken.contains(&base.to_lowercase()) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base} ({n})")).find(|c| !taken.contains(&c.to_lowercase())).unwrap_or_default()
}

fn display_name(raw: Option<&str>) -> String {
    let raw = raw.unwrap_or("").trim();
    if raw.is_empty() { "Notes".into() } else { clean_name(Some(raw)) }
}

fn file_name(name: &str, id: &str) -> String {
    // Cut by characters AND bytes (a disk name holds 255 bytes; the " – <id>.notes" ending needs ~25).
    let mut stem = String::new();
    for c in name.chars().take(100) {
        if stem.len() + c.len_utf8() > 200 {
            break;
        }
        stem.push(c);
    }
    let stem = stem.trim_end_matches(['.', ' ']);
    format!("{stem} – {id}.notes")
}

/// The index joined with the files: files without an entry are adopted as "Recovered notebook"
/// (saved, so the id stays the same next time). None = unavailable.
fn joined(pl: &Place) -> Option<(Index, Vec<String>)> {
    let mut ix = load_index(pl)?;
    let files = files_in(&pl.dir)?;
    let known: Vec<String> = ix.notebooks.values().filter_map(|e| e.get("file").and_then(Value::as_str)).map(str::to_string).collect();
    let mut changed = false;
    for f in files.iter().filter(|f| !known.contains(f)) {
        let from_name = f.strip_suffix(".notes").and_then(|s| s.rsplit_once(" – ")).map(|(_, id)| id.to_string()).filter(|id| valid_id(id));
        let id = from_name.filter(|id| !ix.notebooks.contains_key(id)).unwrap_or_else(|| random_hex(6));
        let name = unique("Recovered notebook", &names(&ix, ""));
        ix.notebooks.insert(id, json!({ "file": f, "name": name, "created": now_s(&pl.dir), "recovered": true }));
        changed = true;
    }
    if changed {
        save_index(pl, &ix).ok()?;
    }
    Some((ix, files))
}

/// Deletes for good what has been in the Bin for BIN_DAYS (by the server's own record), the same
/// rules as the Drive Bin: unrecorded items count from when first seen, a `.purging-` name first
/// so a crash can't leave a half-deleted item listed, never anything touched in the last minute,
/// and a clock that jumped forward pauses one pass. Returns whether the clock paused it and the
/// ids deleted for good (their shares end with them), and how many binned notes went (step 2b:
/// [`purge_notes`] on every notebook, live or in this Bin, in the same unpaused pass).
fn purge(pl: &Place, bin: &mut Map<String, Value>) -> io::Result<(bool, Vec<String>, usize)> {
    let now = now_s(&pl.dir);
    let mut changed = false;
    let mut gone = Vec::new();
    let mut notes_gone = 0;
    let mut present = Vec::new();
    for e in fs::read_dir(&pl.bin)?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Ok(t) = e.file_type() else { continue };
        if n.starts_with(".purging-") && t.is_file() {
            let _ = fs::remove_file(e.path());
        } else if let Some(id) = n.strip_suffix(".notes").filter(|id| valid_id(id))
            && t.is_file()
        {
            present.push(id.to_string());
        }
    }
    for id in &present {
        if !items(bin).contains_key(id) {
            items(bin).insert(id.clone(), json!({ "name": "Recovered notebook", "file": "", "deleted": now, "first_seen": true }));
            changed = true;
        }
    }
    // A record whose file never arrived (a crash between record and move): dropped after a few minutes.
    let stale: Vec<String> = items(bin)
        .iter()
        .filter(|(id, i)| !present.contains(id) && i.get("deleted").and_then(Value::as_i64).is_some_and(|d| d < now - 300))
        .map(|(id, _)| id.clone())
        .collect();
    for id in stale {
        items(bin).remove(&id);
        changed = true;
    }
    let last = bin.get("clock").and_then(Value::as_i64);
    let jumped = last.is_some_and(|l| now - l > CLOCK_JUMP);
    bin.insert("clock".into(), json!(now));
    if jumped {
        bin.insert("paused".into(), json!(now));
        eprintln!("notes bin: the clock moved forward more than 2 days; nothing deleted this time");
    } else {
        let too_old = now - BIN_DAYS * 86400;
        let old: Vec<String> = items(bin)
            .iter()
            .filter(|(id, i)| {
                present.contains(id)
                    && i.get("deleted").and_then(Value::as_i64).is_some_and(|d| d < too_old)
                    && !i.get("touched").and_then(Value::as_i64).is_some_and(|t| t > now - GRACE)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in old {
            match forget(pl, bin, &id) {
                Ok(()) => gone.push(id),
                Err(e) => eprintln!("notes bin: couldn't delete {id}: {e}"),
            }
        }
        // Card 148 step 2b: binned notes inside every notebook (live ones, and ones in this Bin).
        let mut books: Vec<PathBuf> = files_in(&pl.dir).unwrap_or_default().iter().map(|f| pl.dir.join(f)).collect();
        books.extend(present.iter().filter(|id| !gone.contains(id)).map(|id| pl.bin.join(format!("{id}.notes"))));
        for f in books {
            match purge_notes(pl, &f, now) {
                Ok(n) => notes_gone += n,
                Err(e) => eprintln!("notes bin: couldn't clear old notes from a notebook: {e}"),
            }
        }
    }
    let _ = changed;
    save_obj(pl, &pl.bin.join(BIN_INDEX), bin)?;
    Ok((jumped, gone, notes_gone))
}

/// The server's own Bin stamp (`YYYY-MM-DDTHH:MM:SSZ`, as [`own_bin_fields`] and the item ops
/// write it) in seconds. Anything else (a browser's date, a made-up day) is None: unknown.
pub(crate) fn stamp_secs(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z).filter(|t| t.bytes().all(|c| c.is_ascii_digit())).and_then(|t| t.parse::<i64>().ok());
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let secs_of_day = n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    // Days since 1970 from a civil date (Howard Hinnant's algorithm, the inverse of `iso`).
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let secs = (era * 146_097 + doe - 719_468) * 86_400 + secs_of_day;
    // Round trip: a day or time that doesn't exist (30 February, 25:00) is unknown, not guessed.
    (format!("{}Z", crate::clock::iso(secs)) == s).then_some(secs)
}

/// Card 148 step 2b: one notebook loses the notes that have been binned for BIN_DAYS by the
/// server's own `binned` stamp (never the file's date or the browser's). A binned note with no
/// stamp, one that can't be read, or one in the future (a clock that was wrong when it was
/// binned) is stamped now: a full 30 days, never guessed shorter. A notebook written in the last
/// minute, that changes while this looks at it, or that isn't a plain readable notebook, is left as it is this pass. One atomic write
/// (temp + fsync + rename): a crash leaves the old notebook whole and the next pass tries again.
/// Returns how many notes went.
fn purge_notes(pl: &Place, path: &Path, now: i64) -> io::Result<usize> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Ok(0);
    }
    let written = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
    if written.is_none_or(|w| w > now - GRACE) {
        return Ok(0);
    }
    let seen = seen_at(path)?;
    let bytes = fs::read(path)?;
    let Ok(mut book @ Value::Object(_)) = serde_json::from_slice::<Value>(&bytes) else { return Ok(0) };
    let Some(list) = book.get_mut("notes").and_then(Value::as_array_mut) else { return Ok(0) };
    let too_old = now - BIN_DAYS * 86400;
    let stamp = format!("{}Z", crate::clock::iso(now));
    let before = list.len();
    let mut restamped = false;
    // Card 148 M2: repair duplicate ids first (as every other writer does), so removing a note never
    // shifts another's fixed-N id: a stale tab's Delete forever then hits the note it showed, or 404s.
    let repaired = repair_ids(&mut book);
    let Some(list) = book.get_mut("notes").and_then(Value::as_array_mut) else { return Ok(0) };
    list.retain_mut(|n| {
        if n["state"].as_str() != Some("binned") {
            return true;
        }
        match n["binned"].as_str().and_then(stamp_secs) {
            Some(t) if t <= now + GRACE => t >= too_old,
            _ => {
                n["binned"] = json!(stamp);
                restamped = true;
                true
            }
        }
    });
    let gone = before - list.len();
    if gone > 0 || restamped || repaired {
        let out = serde_json::to_vec(&book).map_err(io::Error::other)?;
        if !write_over(&pl.incoming, path, &out, &seen)? {
            return Ok(0);
        }
    }
    Ok(gone)
}

/// Deletes one Bin item for good: renamed to `.purging-<id>` first, then removed, then its record.
fn forget(pl: &Place, bin: &mut Map<String, Value>, id: &str) -> io::Result<()> {
    let item = pl.bin.join(format!("{id}.notes"));
    let tomb = pl.bin.join(format!(".purging-{id}"));
    fs::rename(&item, &tomb)?;
    fs::remove_file(&tomb)?;
    items(bin).remove(id);
    Ok(())
}

fn row(pl: &Place, id: &str, e: &Value, files: &[String]) -> Value {
    let file = e.get("file").and_then(Value::as_str).unwrap_or("");
    let mut r = json!({ "id": id, "name": e.get("name").cloned().unwrap_or(json!("Notebook")), "role": "owner" });
    if files.iter().any(|f| f == file)
        && let Ok(m) = fs::metadata(pl.dir.join(file))
    {
        r["state"] = json!(if m.len() > MAX { "too_big" } else { "ok" });
        r["size"] = json!(m.len());
        r["changed"] = json!(m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()));
        if m.len() <= MAX
            && let Some(n) = fs::read(pl.dir.join(file)).ok().and_then(|b| crate::store::count_active_notes(&b))
        {
            r["notes"] = json!(n);
        }
    } else {
        r["state"] = json!("cant_find");
    }
    r
}

fn create(pl: &Place, ix: &mut Index, name: &str) -> io::Result<String> {
    let id = random_hex(6);
    let name = unique(name, &names(ix, ""));
    let file = file_name(&name, &id);
    let target = pl.dir.join(&file);
    if fs::symlink_metadata(&target).is_ok() {
        return Err(io::Error::other("that file is already there"));
    }
    write_atomic(&pl.incoming, &target, starbase_templates::BLANK_NOTEBOOK.as_bytes())?;
    ix.notebooks.insert(id.clone(), json!({ "file": file, "name": name, "created": now_s(&pl.dir) }));
    Ok(id)
}

/// The notebook `id` for `who`: in their own store (Owner), or given to them by name (View/Edit,
/// read from the OWNER's store, where it lives). Anything else, including a notebook that is in
/// the owner's Bin (shares are paused there) or whose owner's store is gone, is the one 404.
/// Returns the store it lives in, its index, its files, the caller's role and the owner's account.
fn reach(store: &Store, who: &str, mine: &Place, id: &str) -> Result<(Place, Index, Vec<String>, Role, String), Answer> {
    let Some((ix, files)) = joined(mine) else { return Err(unavailable()) };
    if ix.notebooks.contains_key(id) {
        return Ok((place(store, who).ok_or_else(unavailable)?, ix, files, Role::Owner, who.to_string()));
    }
    let Some((_, owner, role)) = sharing::notebooks_for(store, who).into_iter().find(|(n, _, _)| n == id) else { return Err(bad(404, NOT_YOURS)) };
    let Some(opl) = place(store, &owner) else { return Err(unavailable()) };
    let Some((oix, ofiles)) = joined(&opl) else { return Err(unavailable()) };
    if !oix.notebooks.contains_key(id) {
        return Err(bad(404, NOT_YOURS));
    }
    Ok((opl, oix, ofiles, role, owner))
}

/// The rows for notebooks other people gave `who` by name: read-only looks at the owner's store
/// (nothing written there), the owner shown by display name only, never a path.
fn shared_rows(store: &Store, who: &str) -> Vec<Value> {
    let users = crate::auth::users(store);
    let mut out = Vec::new();
    for (id, owner, role) in sharing::notebooks_for(store, who) {
        let owner_name = users.iter().find(|u| u.username == owner).map_or(owner.clone(), |u| u.name.clone());
        let found = place(store, &owner).and_then(|opl| load_index(&opl).zip(files_in(&opl.dir)).map(|(ix, files)| (opl, ix, files)));
        let Some((opl, ix, files)) = found else {
            out.push(json!({ "id": id, "name": "A shared notebook", "role": role.name(), "owner": owner_name, "state": "unavailable" }));
            continue;
        };
        // In the owner's Bin (or gone for good): paused, not listed.
        let Some(e) = ix.notebooks.get(&id) else { continue };
        let mut r = row(&opl, &id, e, &files);
        r["role"] = json!(role.name());
        r["owner"] = json!(owner_name);
        r["shared"] = json!(true);
        out.push(r);
    }
    out
}

/// Card 355 S2: the name of notebook `id` as `who` sees it in their own list of notebooks shared
/// with them (the same read as that list), or None when it is not listed there or its owner's
/// store can't be read now (a share notice is then left out, never named on a guess).
pub(crate) fn shared_notebook_name(store: &Store, who: &str, id: &str) -> Option<String> {
    shared_rows(store, who).into_iter().find(|r| r["id"] == id && r["state"] != "unavailable")?["name"].as_str().map(str::to_string)
}

/// A notebook is shared with named people only: roles view/edit (or remove), no link, no public link.
fn named_people_only(body: &Value) -> Result<(), &'static str> {
    if body.get("link").and_then(Value::as_str).is_some_and(|l| l != "none") {
        return Err("Notebooks are shared with named people only, not by link.");
    }
    if body.get("public").is_some_and(|p| p.get("on").and_then(Value::as_bool) != Some(false) && !p.is_null()) {
        return Err("Notebooks can't have public links.");
    }
    match body.get("people") {
        None => Ok(()),
        Some(Value::Object(m)) if m.values().all(|r| matches!(r.as_str(), Some("view" | "edit" | "remove"))) => Ok(()),
        Some(_) => Err("A person can view or edit a notebook."),
    }
}

/// The Bin fields of a note, owned by the server (card 148 step 2a).
const BIN_FIELDS: [&str; 4] = ["binned", "deleted_by", "deleted_by_id", "from_state"];

/// Card 148 step 2a: the server owns each note's Bin fields; the browser's clock and names are
/// never believed. Matched by note id against the file on disk (`old`): a note that becomes binned
/// gets `binned` = server time `now`, `deleted_by`(+`_id`) = the signed-in caller and `from_state` =
/// its state on disk (active or archived); a note already binned on disk keeps the server's fields
/// whatever is sent (one binned before this change, with no `binned`, is counted from now: a full
/// 30 days, nobody named); a note that isn't binned carries none. Returns whether `new` changed.
/// Card 148 L6: notes in a stored notebook that share an id (or have none) are all kept: the first
/// keeps its id, each later one gets the next free `fixed-N`, by the same rule the app uses when it
/// reads the file (shared), so a Bin op or save names the same note on both sides. Never drops one.
fn repair_ids(book: &mut Value) -> bool {
    let Some(list) = book.get_mut("notes").and_then(Value::as_array_mut) else { return false };
    let ids: Vec<String> = list.iter().map(|n| n["id"].as_str().unwrap_or("").to_string()).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut changed = false;
    for (n, new) in list.iter_mut().zip(starbase_design::note_ids::repair(&refs)) {
        if let (Some(id), Some(obj)) = (new, n.as_object_mut()) {
            obj.insert("id".into(), json!(id));
            changed = true;
        }
    }
    changed
}

/// Step 2c (review L1/L2): a binned note that the save still shows binned is kept exactly as on
/// disk (its text, id and Bin fields can't be changed by a save). A note on disk that the save
/// leaves OUT is never removed by it: it moves to the Bin, stamped as deleted by the caller now.
/// The one exception is the notebook's OWNER leaving out a note that is already binned: that is
/// the owner deleting it for good (the app's Delete forever / Empty bin is still a save until it
/// uses the `forget` item op), which only the owner may do. Step 2d: a save can't un-bin a note
/// (only the `restore` item op can), so restoring always goes back to `from_state`.
fn own_bin_fields(old: &[u8], new: &mut Value, now: &str, who: &str, who_id: &str, owner: bool) -> bool {
    let mut old: Value = serde_json::from_slice(old).unwrap_or(Value::Null);
    repair_ids(&mut old);
    let mut changed = repair_ids(new);
    let mut before: HashMap<&str, &Value> = HashMap::new();
    for n in old["notes"].as_array().into_iter().flatten() {
        if let Some(id) = n["id"].as_str() {
            before.entry(id).or_insert(n);
        }
    }
    let state = |n: &Value| n["state"].as_str().unwrap_or("active").to_string();
    // L1: notes on disk that this save leaves out.
    let sent: std::collections::HashSet<String> =
        new["notes"].as_array().into_iter().flatten().filter_map(|n| n["id"].as_str().map(str::to_string)).collect();
    let mut kept: Vec<Value> = Vec::new();
    for o in old["notes"].as_array().into_iter().flatten() {
        let Some(id) = o["id"].as_str() else { continue };
        if sent.contains(id) || kept.iter().any(|k| k["id"].as_str() == Some(id)) {
            continue;
        }
        if state(o) == "binned" {
            if !owner {
                kept.push(o.clone());
            }
        } else {
            let mut b = o.clone();
            let from = if state(o) == "archived" { "archived" } else { "active" };
            b["state"] = json!("binned");
            b["binned"] = json!(now);
            b["deleted_by"] = json!(who);
            b["deleted_by_id"] = json!(who_id);
            b["from_state"] = json!(from);
            kept.push(b);
        }
    }
    if !kept.is_empty() {
        changed = true;
        if !new.get("notes").is_some_and(Value::is_array) {
            new["notes"] = json!([]);
        }
        if let Some(a) = new["notes"].as_array_mut() {
            a.extend(kept);
        }
    }
    for n in new.get_mut("notes").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(obj) = n.as_object() else { continue };
        let was = obj.get("id").and_then(Value::as_str).and_then(|id| before.get(id).copied());
        // L2: a binned note stays exactly as stored while the save still shows it binned.
        // (A note binned before 2a, with no `binned`, is then stamped below as before.)
        // Step 2d (review L5): the app restores through the `restore` item op, so a save can't
        // un-bin a note either: one binned on disk stays exactly as stored whatever the save shows.
        if let Some(o) = was.filter(|o| state(o) == "binned")
            && *n != *o
        {
            *n = o.clone();
            changed = true;
        }
        let mut want: Map<String, Value> = Map::new();
        if state(n) == "binned" {
            match was {
                Some(o) if state(o) == "binned" => {
                    for k in BIN_FIELDS {
                        if let Some(v) = o.get(k) {
                            want.insert(k.into(), v.clone());
                        }
                    }
                    if !want.get("binned").is_some_and(Value::is_string) {
                        want.insert("binned".into(), json!(now));
                    }
                    if !want.get("from_state").is_some_and(Value::is_string) {
                        want.insert("from_state".into(), json!("active"));
                    }
                }
                _ => {
                    let from = if was.is_some_and(|o| state(o) == "archived") { "archived" } else { "active" };
                    want.insert("binned".into(), json!(now));
                    want.insert("deleted_by".into(), json!(who));
                    want.insert("deleted_by_id".into(), json!(who_id));
                    want.insert("from_state".into(), json!(from));
                }
            }
        }
        let Some(obj) = n.as_object_mut() else { continue };
        for k in BIN_FIELDS {
            if obj.get(k) != want.get(k) {
                changed = true;
                match want.remove(k) {
                    Some(v) => obj.insert(k.into(), v),
                    None => obj.remove(k),
                };
            }
        }
    }
    changed
}

/// Answers `api/notes/...` for `space` (the signed-in account; "" with sign-in off).
pub fn route(store: &Store, space: &str, m: &str, p: &[String], q: &HashMap<String, String>, if_match: Option<&str>, body: &[u8]) -> Answer {
    let Some(pl) = place(store, space) else { return unavailable() };
    let sub: Vec<&str> = p.iter().skip(1).map(String::as_str).collect();
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let io_err = |e: io::Error| {
        eprintln!("notes: {e}");
        bad(500, "That couldn't be saved. Nothing has been changed; try again.")
    };
    match (sub.as_slice(), m) {
        ([], "GET") => {
            let Some((mut ix, mut files)) = joined(&pl) else { return unavailable() };
            let Some(mut bin) = load_bin(&pl) else { return unavailable() };
            match purge(&pl, &mut bin) {
                Ok((_, gone, _)) => {
                    let _ = sharing::forget_notebooks(store, space, &gone);
                }
                Err(_) => return unavailable(),
            }
            // A first visit: the store answered, with no notebook and nothing in the Bin.
            if ix.notebooks.is_empty() && files.is_empty() && items(&mut bin).is_empty() {
                match create(&pl, &mut ix, "Notes").and_then(|id| save_index(&pl, &ix).map(|_| id)) {
                    Ok(_) => files = files_in(&pl.dir).unwrap_or_default(),
                    Err(e) => return io_err(e),
                }
            }
            let mut rows: Vec<Value> = ix
                .notebooks
                .iter()
                .map(|(id, e)| {
                    let mut r = row(&pl, id, e, &files);
                    r["shared_with"] = json!(sharing::get(store, Item::Notebook(id)).people.len());
                    r
                })
                .collect();
            rows.extend(shared_rows(store, space));
            rows.sort_by(|a, b| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()));
            ok(json!({ "state": "ok", "rows": rows }))
        }
        ([], "POST") => {
            let Some((mut ix, _)) = joined(&pl) else { return unavailable() };
            let request = json.get("request").and_then(Value::as_str).filter(|r| !r.is_empty() && r.len() <= 64).map(str::to_string);
            if let Some(r) = &request
                && let Some(id) = ix.requests.get(r).and_then(Value::as_str)
                && ix.notebooks.contains_key(id)
            {
                return ok(json!({ "id": id, "name": ix.notebooks[id]["name"] }));
            }
            let name = display_name(json.get("name").and_then(Value::as_str));
            let id = match create(&pl, &mut ix, &name) {
                Ok(id) => id,
                Err(e) => return io_err(e),
            };
            if let Some(r) = request {
                // The newest 200 requests are remembered: enough for any retry.
                if ix.requests.len() >= 200
                    && let Some(k) = ix.requests.keys().next().cloned()
                {
                    ix.requests.remove(&k);
                }
                ix.requests.insert(r, json!(id));
            }
            if let Err(e) = save_index(&pl, &ix) {
                return io_err(e);
            }
            ok(json!({ "id": id, "name": ix.notebooks[&id]["name"] }))
        }
        (["bin"], "GET") => {
            let Some(mut bin) = load_bin(&pl) else { return unavailable() };
            let paused = match purge(&pl, &mut bin) {
                Ok((p, gone, _)) => {
                    let _ = sharing::forget_notebooks(store, space, &gone);
                    p
                }
                Err(_) => return unavailable(),
            };
            let now = now_s(&pl.dir);
            let mut out: Vec<Value> = items(&mut bin)
                .iter()
                .map(|(id, i)| {
                    let deleted = i.get("deleted").and_then(Value::as_i64).unwrap_or(now);
                    let left = (deleted + BIN_DAYS * 86400 - now).max(0);
                    json!({ "key": id, "ticket": ticket(id, i), "name": i.get("name").cloned().unwrap_or(json!("Notebook")), "deleted": deleted, "days_left": (left + 86399) / 86400 })
                })
                .collect();
            out.sort_by_key(|v| -v["deleted"].as_i64().unwrap_or(0));
            let size: u64 = out
                .iter()
                .filter_map(|v| fs::metadata(pl.bin.join(format!("{}.notes", v["key"].as_str().unwrap_or("")))).ok())
                .map(|m| m.len())
                .sum();
            ok(json!({ "state": "ok", "items": out, "count": out.len(), "size": size, "paused": paused }))
        }
        (["bin"], "DELETE") => {
            let Some(mut bin) = load_bin(&pl) else { return unavailable() };
            // Only the tickets the person was shown (`?ids=key.bid,...`): anything binned since then stays,
            // and so does a newer copy of a notebook that was restored and binned again (new bid).
            let Some(shown) = q.get("ids") else { return bad(400, "Say which items to delete (ids=...).") };
            let shown: Vec<&str> = shown.split(',').filter(|s| !s.is_empty()).collect();
            if shown.iter().any(|s| s.split('.').count() > 2 || s.split('.').any(|p| !valid_id(p))) {
                return bad(400, "Which item? Use its key from the Bin list.");
            }
            let ids: Vec<String> =
                items(&mut bin).iter().filter(|(id, i)| shown.contains(&ticket(id, i).as_str())).map(|(id, _)| id.clone()).collect();
            for id in &ids {
                if pl.bin.join(format!("{id}.notes")).is_file()
                    && let Err(e) = forget(&pl, &mut bin, id)
                {
                    return io_err(e);
                }
            }
            if let Err(e) = save_obj(&pl, &pl.bin.join(BIN_INDEX), &bin) {
                return io_err(e);
            }
            let _ = sharing::forget_notebooks(store, space, &ids);
            ok(json!({ "ok": true, "deleted": ids.len() }))
        }
        (["bin", key, rest @ ..], _) => {
            if !valid_id(key) {
                return bad(400, "Which item? Use its key from the Bin list.");
            }
            let Some(mut bin) = load_bin(&pl) else { return unavailable() };
            let item = pl.bin.join(format!("{key}.notes"));
            if !items(&mut bin).contains_key(*key) || !fs::symlink_metadata(&item).is_ok_and(|m| m.is_file()) {
                return bad(404, "That isn't in the Bin.");
            }
            match (rest, m) {
                (["restore"], "POST") => {
                    let Some((mut ix, files)) = joined(&pl) else { return unavailable() };
                    // An index entry whose file is gone (a delete that stopped after the move) is
                    // replaced; one whose file is there means it is already back.
                    if let Some(e) = ix.notebooks.get(*key)
                        && files.iter().any(|f| Some(f.as_str()) == e.get("file").and_then(Value::as_str))
                    {
                        return bad(409, "That notebook is already back.");
                    }
                    let rec = items(&mut bin)[*key].clone();
                    let name = unique(&display_name(rec.get("name").and_then(Value::as_str)), &names(&ix, key));
                    let old = rec.get("file").and_then(Value::as_str).unwrap_or("");
                    let free = |f: &str| !f.is_empty() && !f.contains('/') && !f.starts_with('.') && fs::symlink_metadata(pl.dir.join(f)).is_err();
                    let file = if free(old) { old.to_string() } else { file_name(&name, key) };
                    if !free(&file) {
                        return bad(409, "A file with that name is in the way. Nothing has been changed.");
                    }
                    if let Err(e) = fs::rename(&item, pl.dir.join(&file)) {
                        return io_err(e);
                    }
                    ix.notebooks.insert(
                        key.to_string(),
                        json!({ "file": file, "name": name, "created": rec.get("created").cloned().unwrap_or(json!(now_s(&pl.dir))) }),
                    );
                    if let Err(e) = save_index(&pl, &ix) {
                        // Put it back in the Bin: never a notebook listed nowhere.
                        let _ = fs::rename(pl.dir.join(&file), &item);
                        return io_err(e);
                    }
                    items(&mut bin).remove(*key);
                    let _ = save_obj(&pl, &pl.bin.join(BIN_INDEX), &bin);
                    ok(json!({ "id": key, "name": name }))
                }
                ([], "DELETE") => {
                    if let Some(bid) = q.get("bid")
                        && items(&mut bin)[*key].get("bid").and_then(Value::as_str).unwrap_or("") != bid.as_str()
                    {
                        return bad(409, "That item was binned again since you saw it. Nothing has been deleted.");
                    }
                    if let Err(e) = forget(&pl, &mut bin, key).and_then(|_| save_obj(&pl, &pl.bin.join(BIN_INDEX), &bin)) {
                        return io_err(e);
                    }
                    let _ = sharing::forget_notebooks(store, space, &[key.to_string()]);
                    ok(json!({ "ok": true }))
                }
                _ => bad(404, "not found"),
            }
        }
        ([id, rest @ ..], _) => {
            // The access check every notebook route goes through: mine, or given to me by name.
            // Not mine and not given, or not there: the same answer (never tells whether it
            // exists elsewhere). The server owner has no automatic access (James, decision 5).
            let (pl, mut ix, files, role, owner) = match reach(store, space, &pl, id) {
                Ok(r) => r,
                Err(a) => return a,
            };
            let Some(entry) = ix.notebooks.get(*id).cloned() else { return bad(404, NOT_YOURS) };
            let only_owner = || bad(403, "Only the owner of this notebook can do that.");
            // Share records are keyed by id: one recorded for another account's store belongs to
            // that notebook, never to a same-id copy here (it is neither shown nor moved).
            let not_this_share = || {
                sharing::notebook_owner(store, id)
                    .is_some_and(|o| o != owner)
                    .then(|| bad(409, "This notebook's sharing can't be shown or changed here. Nothing has been changed."))
            };
            let file = entry.get("file").and_then(Value::as_str).unwrap_or("").to_string();
            let full = pl.dir.join(&file);
            let present = files.contains(&file);
            match (rest, m) {
                ([], "GET") => {
                    if !present {
                        return bad(404, "That notebook can't be found in its folder.");
                    }
                    // Not changed since that version: an empty answer.
                    let since = q.get("since");
                    let answer = |v: String, b: Vec<u8>| Answer { code: 200, json: Value::Null, etag: Some(v), bytes: Some(b) };
                    let seen = seen_at(&full).ok();
                    if let Some(v) = seen.as_deref().and_then(|s| read_before(&full, s)).filter(|v| Some(v) == since) {
                        return answer(v, vec![]);
                    }
                    match fs::read(&full) {
                        Ok(b) => {
                            let v = version(&b);
                            if let Some(seen) = seen {
                                has_read(&full, seen, &v);
                            }
                            let same = since == Some(&v);
                            answer(v, if same { vec![] } else { b })
                        }
                        Err(_) => unavailable(),
                    }
                }
                ([], "PUT") => {
                    if role < Role::Edit {
                        return bad(403, "You can only view this notebook.");
                    }
                    if !present {
                        return bad(404, "That notebook can't be found in its folder.");
                    }
                    if body.len() as u64 > MAX {
                        return bad(413, "That notebook is too big to save (25 MB at most).");
                    }
                    let (Ok(seen), Ok(now)) = (seen_at(&full), fs::read(&full)) else { return unavailable() };
                    let current = version(&now);
                    let changed = |current: Option<String>| Answer {
                        code: 409,
                        json: json!({ "error": "This notebook was changed somewhere else.", "etag": current }),
                        bytes: None,
                        etag: current,
                    };
                    let Some(want) = if_match.map(|s| s.trim().trim_matches('"').to_string()) else {
                        return bad(428, "A save needs the version it started from (If-Match).");
                    };
                    if want != current {
                        return changed(Some(current));
                    }
                    // The version check comes first: a stale tab is told "changed elsewhere" whatever it sent.
                    let Ok(mut sent @ Value::Object(_)) = serde_json::from_slice::<Value>(body) else {
                        return bad(400, "That isn't a notebook.");
                    };
                    // The Bin fields are the server's (card 148): stamped here, never taken from
                    // the tab. A save that changes none of them is stored byte for byte.
                    let stamp = format!("{}Z", crate::clock::iso(now_s(&pl.dir)));
                    let stamped;
                    let body: &[u8] = if own_bin_fields(&now, &mut sent, &stamp, space, &crate::auth::account_id(store, space), role == Role::Owner) {
                        stamped = serde_json::to_vec(&sent).unwrap_or_default();
                        &stamped
                    } else {
                        body
                    };
                    if body.len() as u64 > MAX {
                        return bad(413, "That notebook is too big to save (25 MB at most).");
                    }
                    match write_over(&pl.incoming, &full, body, &seen) {
                        Ok(true) => {}
                        Ok(false) => return changed(fs::read(&full).ok().map(|b| version(&b))),
                        Err(e) => return io_err(e),
                    }
                    let v = version(body);
                    Answer { code: 200, json: json!({ "ok": true, "etag": v }), bytes: None, etag: Some(v) }
                }
                (["items", nid, what @ ("bin" | "restore" | "forget")], "POST") => {
                    // Card 148 step 2c: one note's Bin op. Changes only that note, stamps server
                    // time + caller, and bumps the file version, in one write under the store lock.
                    if role < Role::Edit {
                        return bad(403, "You can only view this notebook.");
                    }
                    if *what == "forget" && role != Role::Owner {
                        return bad(403, "Only the owner of this notebook can delete it forever.");
                    }
                    if !present {
                        return bad(404, "That notebook can't be found in its folder.");
                    }
                    let (Ok(seen), Ok(now)) = (seen_at(&full), fs::read(&full)) else { return unavailable() };
                    let Ok(mut book @ Value::Object(_)) = serde_json::from_slice::<Value>(&now) else { return unavailable() };
                    // L6: the same ids the app gave duplicate notes; a write below stores them.
                    repair_ids(&mut book);
                    let Some(list) = book.get_mut("notes").and_then(Value::as_array_mut) else {
                        return note_gone();
                    };
                    let Some(i) = list.iter().position(|n| n["id"].as_str() == Some(*nid)) else {
                        return note_gone();
                    };
                    let state = list[i]["state"].as_str().unwrap_or("active").to_string();
                    // The version this op started from: the app takes the new one only when it held this.
                    let was = version(&now);
                    let mut out = Value::Null;
                    match *what {
                        "bin" => {
                            if state == "binned" {
                                // Already in the Bin (another tab, or a queued delete): nothing to do.
                                return ok(json!({ "ok": true, "etag": was, "was": was, "note": list[i] }));
                            }
                            let n = &mut list[i];
                            n["from_state"] = json!(if state == "archived" { "archived" } else { "active" });
                            n["state"] = json!("binned");
                            n["binned"] = json!(format!("{}Z", crate::clock::iso(now_s(&pl.dir))));
                            n["deleted_by"] = json!(space);
                            n["deleted_by_id"] = json!(crate::auth::account_id(store, space));
                            out = n.clone();
                        }
                        _ if state != "binned" => return bad(409, "That isn't in the Bin any more."),
                        // A restore, or a delete for good, names the binned time it saw: binned again since (another
                        // tab) is a different delete, so this one must not reach it. The answer carries the note
                        // so the app shows it binned again.
                        "restore" | "forget" if q.get("binned").is_some_and(|b| list[i]["binned"].as_str() != Some(b.as_str())) => {
                            return Answer {
                                code: 409,
                                json: json!({ "error": "That note was deleted again since. Nothing has been changed.", "note": list[i] }),
                                bytes: None,
                                etag: None,
                            };
                        }
                        "restore" => {
                            let n = &mut list[i];
                            let back = if n["from_state"].as_str() == Some("archived") { "archived" } else { "active" };
                            if let Some(o) = n.as_object_mut() {
                                for k in BIN_FIELDS {
                                    o.remove(k);
                                }
                            }
                            n["state"] = json!(back);
                            out = n.clone();
                        }
                        _ => {
                            list.remove(i);
                        }
                    }
                    let bytes = serde_json::to_vec(&book).unwrap_or_default();
                    if bytes.len() as u64 > MAX {
                        return bad(413, "That notebook is too big to save (25 MB at most).");
                    }
                    match write_over(&pl.incoming, &full, &bytes, &seen) {
                        Ok(true) => {}
                        // Not 409: the page would let go of what was clicked. This way it is kept for "Try again".
                        Ok(false) => return bad(500, "This notebook was changed somewhere else just now. Nothing has been changed; try again."),
                        Err(e) => return io_err(e),
                    }
                    let v = version(&bytes);
                    Answer { code: 200, json: json!({ "ok": true, "etag": v, "was": was, "note": out }), bytes: None, etag: Some(v) }
                }
                (["share"], "GET") => {
                    if role < Role::Edit {
                        return bad(403, starbase_design::share_rule::NOT_YOURS);
                    }
                    if let Some(a) = not_this_share() {
                        return a;
                    }
                    ok(sharing::describe(store, Item::Notebook(id), &format!("{owner}/{file}"), role))
                }
                (["share"], "PUT") => {
                    if role < Role::Edit {
                        return bad(403, starbase_design::share_rule::NOT_YOURS);
                    }
                    if let Some(a) = not_this_share() {
                        return a;
                    }
                    if let Err(why) = named_people_only(&json) {
                        return bad(400, why);
                    }
                    let rel = format!("{owner}/{file}");
                    let skipped = match crate::sharenotices::update_and_tell(store, Item::Notebook(id), &rel, &json, role, space) {
                        Ok(s) => s,
                        Err((code, why)) => return bad(code, &why),
                    };
                    if let Err(e) = sharing::set_notebook_owner(store, id, &owner) {
                        return io_err(e);
                    }
                    ok(sharing::saved(store, Item::Notebook(id), &rel, role, skipped))
                }
                (["rename"], "POST") => {
                    if role != Role::Owner {
                        return only_owner();
                    }
                    let name = display_name(json.get("name").and_then(Value::as_str));
                    if names(&ix, id).contains(&name.to_lowercase()) {
                        return bad(409, &format!("There's already a notebook called {name}"));
                    }
                    // Only the index changes: the file keeps its first name (one write, no half-renames).
                    if let Some(e) = ix.notebooks.get_mut(*id) {
                        e["name"] = json!(name);
                    }
                    if let Err(e) = save_index(&pl, &ix) {
                        return io_err(e);
                    }
                    ok(json!({ "id": id, "name": name }))
                }
                ([], "DELETE") => {
                    if role != Role::Owner {
                        return only_owner();
                    }
                    if !present {
                        return bad(404, "That notebook can't be found in its folder.");
                    }
                    let Some(mut bin) = load_bin(&pl) else { return unavailable() };
                    let item = pl.bin.join(format!("{id}.notes"));
                    if fs::symlink_metadata(&item).is_ok() {
                        return bad(409, "Something with that key is already in the Bin. Nothing has been changed.");
                    }
                    // The record first (server time), then the move, then the index.
                    let rec = json!({ "bid": random_hex(6), "name": entry["name"], "file": file, "created": entry.get("created").cloned().unwrap_or(Value::Null), "deleted": now_s(&pl.dir) });
                    items(&mut bin).insert(id.to_string(), rec);
                    if let Err(e) = save_obj(&pl, &pl.bin.join(BIN_INDEX), &bin) {
                        return io_err(e);
                    }
                    if let Err(e) = fs::rename(&full, &item) {
                        return io_err(e);
                    }
                    #[cfg(test)]
                    if CRASH_AFTER_BIN_MOVE.lock().unwrap().contains(&pl.dir) {
                        return bad(500, "crash after the move (test)");
                    }
                    ix.notebooks.remove(*id);
                    if let Err(e) = save_index(&pl, &ix) {
                        let _ = fs::rename(&item, &full);
                        return io_err(e);
                    }
                    ok(json!({ "ok": true, "bin": id }))
                }
                _ => bad(404, "not found"),
            }
        }
        _ => bad(404, "not found"),
    }
}

/// Whether a path (relative to a store root) is inside a notebook folder: for walkers that
/// enter dot folders (the uploads sweep, the change watcher).
pub fn is_notes_dir(name: &std::ffi::OsStr) -> bool {
    name == DIR
}

/// The hourly job: every account's Notes Bin loses what has been there 30 days (the same rules as
/// the routes' purge). A store that isn't there or can't be read is skipped, never made or
/// emptied; every folder is checked to be a plain one by `place` before anything is deleted.
/// Callers hold the store lock. Returns how many notebooks and how many binned notes (step 2b:
/// inside every notebook, live, in the Bin or shared with others) were deleted for good.
pub fn purge_all(store: &Store) -> (usize, usize) {
    let accounts: Vec<String> = if store.spaces { crate::auth::users(store).into_iter().map(|u| u.username).collect() } else { vec![String::new()] };
    let (mut total, mut notes) = (0, 0);
    for who in accounts {
        let home = if store.spaces { store.root.join(&who) } else { store.root.clone() };
        if !fs::symlink_metadata(home.join(DIR)).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let Some(pl) = place(store, &who) else { continue };
        let Some(mut bin) = load_bin(&pl) else {
            eprintln!("notes bin: {who:?}'s Bin list can't be read; left alone");
            continue;
        };
        match purge(&pl, &mut bin) {
            Ok((_, gone, n)) => {
                total += gone.len();
                notes += n;
                let _ = sharing::forget_notebooks(store, &who, &gone);
            }
            Err(e) => eprintln!("notes bin: {who:?}: {e}"),
        }
    }
    (total, notes)
}

/// How many notebooks [`hand_over`] would bring, those in the Notes Bin not counted (card 694).
/// Only looks: no folder is made and no list saved. What can't be read is an error, never "none".
pub(crate) fn count(store: &Store, username: &str) -> io::Result<usize> {
    if !store.spaces || username.is_empty() {
        return Ok(0);
    }
    // An unmounted share is not an account without notebooks.
    fs::metadata(&store.root)?;
    let dir = store.root.join(username).join(DIR);
    match plain_dir(&dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Ok(true) => {}
        Ok(false) => return Err(io::Error::other("their notebook folder is not a folder")),
        Err(e) => return Err(e),
    }
    files_in(&dir).map(|f| f.len()).ok_or_else(|| io::Error::other("their notebook folder can't be read"))
}

/// A removed account's notebooks (live ones and its Notes Bin, with the days they have left)
/// come to the owner `to` who removes them, named "<name> (from <person>)". All or nothing: every notebook
/// is copied, flushed and read back byte for byte first; only then are the owner's list and Bin
/// list saved and the shares moved (the owner's record moves with the notebook). If anything
/// fails (a store that can't be read, a copy that doesn't match, a list that can't be saved),
/// every copy this run made is removed and the owner's lists are put back as they were, so the
/// owner never holds a notebook of someone who is still there, and the caller must stop the
/// removal. A store root that isn't there (an unmounted NAS) is "can't hand over", never
/// "nothing to hand over". Their own store is left untouched. Safe to run again.
/// Callers hold the store lock.
/// `who` = the name of `from`, for the notebooks' new names and the messages.
/// Returns how many notebooks came, without those in the Bin.
pub fn hand_over(store: &Store, from: &str, who: &str, to: &str) -> Result<usize, String> {
    if !store.spaces || from.is_empty() || to.is_empty() || from == to {
        return Ok(0);
    }
    let refuse = |why: &str| format!("{who}'s notebooks couldn't be handed over: {why}. Nothing was changed.");
    // The store root first: a root that isn't there (an unmounted share) stops here instead of
    // looking like an account with no notebooks. A root that is there but has no folder yet for
    // the owner or for their Notes is a normal, reachable store, not a failure.
    if !fs::metadata(&store.root).is_ok_and(|m| m.is_dir()) {
        return Err(refuse("the owner's notebook folder can't be read"));
    }
    match fs::symlink_metadata(store.root.join(from)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        _ => {}
    }
    match fs::symlink_metadata(store.root.join(from).join(DIR)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Ok(m) if m.is_dir() => {}
        _ => return Err(refuse("their notebook folder can't be read")),
    }
    // Notebooks to hand over: the owner's folder is made if they have never used the server's
    // space yet (`place` then makes their Notes folder); anything odd there still stops it.
    if to.contains('/') || to.starts_with('.') {
        return Err(refuse("the owner's notebook folder can't be read"));
    }
    match fs::symlink_metadata(store.root.join(to)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(store.root.join(to)).map_err(|_| refuse("the owner's folder couldn't be made"))?;
        }
        _ => {}
    }
    let opl = place(store, to).ok_or_else(|| refuse("the owner's notebook folder can't be read"))?;
    let spl = place(store, from).ok_or_else(|| refuse("their notebook folder can't be read"))?;
    let (six, sfiles) = joined(&spl).ok_or_else(|| refuse("their notebook list can't be read"))?;
    let sbin = load_bin(&spl).ok_or_else(|| refuse("their Bin list can't be read"))?;
    let (oix0, _) = joined(&opl).ok_or_else(|| refuse("the owner's notebook list can't be read"))?;
    let obin0 = load_bin(&opl).ok_or_else(|| refuse("the owner's Bin list can't be read"))?;

    let (mut oix, mut obin) = (oix0.clone(), obin0.clone());
    let mut written: Vec<PathBuf> = Vec::new();
    let mut saved = (false, false);
    let done = copy_all(&spl, &opl, &six, &sfiles, sbin, &mut oix, &mut obin, who, &mut written).map_err(|e| refuse(&e)).and_then(|moved| {
        save_index(&opl, &oix).map_err(|e| refuse(&format!("the owner's list couldn't be saved ({e})")))?;
        saved.0 = true;
        save_obj(&opl, &opl.bin.join(BIN_INDEX), &obin).map_err(|e| refuse(&format!("the owner's Bin couldn't be saved ({e})")))?;
        saved.1 = true;
        sharing::hand_over_notebooks(store, from, to, &moved).map_err(|e| refuse(&format!("the shares couldn't be moved ({e})")))
    });
    if done.is_err() {
        // Back as it was: the lists first (so nothing lists a removed copy), then the copies.
        if saved.0 {
            let _ = save_index(&opl, &oix0);
        }
        if saved.1 {
            let _ = save_obj(&opl, &opl.bin.join(BIN_INDEX), &obin0);
        }
        for p in &written {
            let _ = fs::remove_file(p);
        }
    }
    let live = |e: &Value| sfiles.iter().any(|f| e["file"] == **f);
    done.map(|()| six.notebooks.values().filter(|e| live(e)).count())
}

/// Copies every notebook of `spl` (live, then its Bin) into `opl`'s folders and checks each copy,
/// adding it to `oix`/`obin` in memory only. Every file it makes is pushed to `written` first.
/// Returns old id -> id in the owner's store.
#[allow(clippy::too_many_arguments)]
fn copy_all(
    spl: &Place,
    opl: &Place,
    six: &Index,
    sfiles: &[String],
    mut sbin: Map<String, Value>,
    oix: &mut Index,
    obin: &mut Map<String, Value>,
    who: &str,
    written: &mut Vec<PathBuf>,
) -> Result<HashMap<String, String>, String> {
    let mut moved: HashMap<String, String> = HashMap::new();
    let read = |p: &Path| fs::read(p).map_err(|e| format!("a notebook couldn't be read ({e})"));
    let same = |p: &Path, bytes: &[u8]| fs::read(p).is_ok_and(|b| b == bytes);
    let fresh = |oix: &Index, obin: &Map<String, Value>, id: &str| {
        !oix.notebooks.contains_key(id) && !obin.get("items").and_then(Value::as_object).is_some_and(|i| i.contains_key(id))
    };
    let new_id = |oix: &Index, obin: &Map<String, Value>, id: &str| {
        if fresh(oix, obin, id) {
            return id.to_string();
        }
        loop {
            let c = random_hex(6);
            if fresh(oix, obin, &c) {
                break c;
            }
        }
    };
    let _copies = std::cell::Cell::new(0usize);
    let copy = |target: PathBuf, bytes: &[u8], written: &mut Vec<PathBuf>| -> Result<(), String> {
        #[cfg(test)]
        {
            _copies.set(_copies.get() + 1);
            if FAIL_HAND_OVER_AT.lock().unwrap().iter().any(|(d, n)| *d == spl.dir && *n == _copies.get()) {
                return Err("a copy failed (test)".into());
            }
        }
        if fs::symlink_metadata(&target).is_ok() {
            return Err("a file with that name is in the way".into());
        }
        written.push(target.clone());
        write_atomic(&opl.incoming, &target, bytes).map_err(|e| format!("a copy failed ({e})"))?;
        if !same(&target, bytes) {
            return Err("a copy didn't match the original".into());
        }
        Ok(())
    };

    for (id, e) in six.notebooks.iter() {
        let file = e.get("file").and_then(Value::as_str).unwrap_or("");
        if !sfiles.iter().any(|f| f == file) {
            continue;
        }
        let bytes = read(&spl.dir.join(file))?;
        let base = e.get("name").and_then(Value::as_str).unwrap_or("Notebook");
        // The same id already there with the same bytes = an earlier run did it.
        if let Some(oe) = oix.notebooks.get(id) {
            let of = oe.get("file").and_then(Value::as_str).unwrap_or("");
            if same(&opl.dir.join(of), &bytes) {
                moved.insert(id.clone(), id.clone());
                continue;
            }
        }
        let nid = new_id(oix, obin, id);
        let name = unique(&format!("{base} (from {who})"), &names(oix, ""));
        copy(opl.dir.join(file_name(&name, &nid)), &bytes, written)?;
        oix.notebooks.insert(
            nid.clone(),
            json!({ "file": file_name(&name, &nid), "name": name, "created": e.get("created").cloned().unwrap_or(json!(now_s(&opl.dir))) }),
        );
        moved.insert(id.clone(), nid);
    }

    // The Notes Bin: every item file, recorded or not (unrecorded ones count from now).
    let now = now_s(&spl.dir);
    let mut keys: Vec<String> = items(&mut sbin).keys().cloned().collect();
    for e in fs::read_dir(&spl.bin).map_err(|e| format!("their Bin can't be read ({e})"))?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if let Some(id) = n.strip_suffix(".notes").filter(|id| valid_id(id))
            && e.file_type().is_ok_and(|t| t.is_file())
            && !keys.iter().any(|k| k == id)
        {
            keys.push(id.to_string());
        }
    }
    for id in keys {
        let item = spl.bin.join(format!("{id}.notes"));
        if !fs::symlink_metadata(&item).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let bytes = read(&item)?;
        let rec = items(&mut sbin).get(&id).cloned().unwrap_or_else(|| json!({ "name": "Recovered notebook", "deleted": now }));
        if items(obin).contains_key(&id) && same(&opl.bin.join(format!("{id}.notes")), &bytes) {
            moved.insert(id.clone(), id);
            continue;
        }
        let nid = new_id(oix, obin, &id);
        let base = rec.get("name").and_then(Value::as_str).unwrap_or("Notebook");
        let name = unique(&format!("{base} (from {who})"), &names(oix, ""));
        copy(opl.bin.join(format!("{nid}.notes")), &bytes, written)?;
        // The deleted date is kept, so it has the same days left.
        let deleted = rec.get("deleted").and_then(Value::as_i64).unwrap_or(now);
        items(obin).insert(nid.clone(), json!({ "name": name, "file": file_name(&name, &nid), "created": rec.get("created").cloned().unwrap_or(Value::Null), "deleted": deleted }));
        moved.insert(id, nid);
    }
    Ok(moved)
}
