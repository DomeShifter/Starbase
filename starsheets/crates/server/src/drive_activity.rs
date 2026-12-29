//! A shared drive's Activity (card 303 slice 7b-B): who joined, left or changed role, and what was
//! moved in or out, renamed, binned or restored. One feed per drive,
//! `.starsheets/drive-activity/<id>.jsonl`, newest last. James 10 Dec: no edits, ever.
//!
//! Every write happens under the store lock, as the last step of an action that has already
//! succeeded: a failed action writes nothing, and a feed that can't be written is logged and never
//! fails the action. Lines hold usernames and item names in fields, never in sentences, and never
//! a path or another drive's name.

use std::fs;
use std::io::{self, Write as _};
use std::path::PathBuf;

use serde_json::{Map, Value, json};

use crate::activity::{Line, bytes_of, lines};
use crate::store::Store;

/// The most lines kept per drive.
const KEEP: usize = 500;
/// Lines older than this go on the next write (and are never shown).
pub(crate) const MAX_AGE_MS: i64 = 365 * 86_400_000;
/// The longest item name kept, in characters.
const MAX_ITEM: usize = 120;

fn dir(store: &Store) -> PathBuf {
    store.meta().join("drive-activity")
}

fn path(store: &Store, id: &str) -> Option<PathBuf> {
    crate::drives::id_ok(id).then(|| dir(store).join(format!("{id}.jsonl")))
}

/// The drive a path is in (`+<id>/...`), if any.
pub(crate) fn drive_of(relpath: &str) -> Option<&str> {
    let id = crate::store::space_of(relpath).strip_prefix('+')?;
    crate::drives::id_ok(id).then_some(id)
}

/// An item's name as a line keeps it: no direction or zero-width marks, no control characters,
/// at most 120 characters (cut on a character, never a byte).
pub(crate) fn clean_item(name: &str) -> String {
    let hidden = |c: char| {
        c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{061C}' | '\u{FEFF}')
    };
    name.chars().filter(|c| !hidden(*c)).take(MAX_ITEM).collect()
}

/// Every line of drive `id`'s feed, oldest first. A damaged line is skipped; a feed that can't be
/// read shows none (only [`write`] adds to it, and that writes nothing then).
pub(crate) fn read(store: &Store, id: &str) -> Vec<Value> {
    let Some(p) = path(store, id) else { return Vec::new() };
    lines(&p).unwrap_or_default().into_iter().filter_map(|l| l.says).collect()
}

/// Lines per page of `GET api/drives/<id>/activity`.
pub(crate) const PAGE: usize = 50;
/// What a line may say: anything else in a feed is never shown.
const KINDS: [&str; 10] = ["created", "added", "removed", "role", "left", "moved_in", "moved_out", "renamed", "binned", "restored"];

/// One page of drive `id`'s feed for a member who joined at `since`: lines from `since` on and
/// under a year old, with `n` below `before` (when given), newest first, at most [`PAGE`]; and
/// whether older ones are left. Each line is rebuilt from known fields only (`n`, `at` in ms,
/// `kind`, `by`, `who`, `role`, `item`, `item2`, `count`, `reason`); a line missing its `n`,
/// time, kind or `by`, or of an unknown kind, is left out, never guessed at.
pub(crate) fn page(store: &Store, id: &str, since: i64, before: Option<u64>, now: i64) -> (Vec<Value>, bool) {
    let mut lines: Vec<Value> = read(store, id)
        .into_iter()
        .filter_map(|l| {
            let n = l["n"].as_u64()?;
            let at = l["at_ms"].as_i64()?;
            let kind = l["kind"].as_str().filter(|k| KINDS.contains(k))?;
            let by = l["by"].as_str()?;
            if at < since || at < now - MAX_AGE_MS || before.is_some_and(|b| n >= b) {
                return None;
            }
            let mut out = Map::new();
            out.insert("n".into(), json!(n));
            out.insert("at".into(), json!(at));
            out.insert("kind".into(), json!(kind));
            out.insert("by".into(), json!(by));
            for k in ["who", "role", "reason"] {
                if let Some(v) = l[k].as_str() {
                    out.insert(k.into(), json!(v));
                }
            }
            for k in ["item", "item2"] {
                if let Some(v) = l[k].as_str() {
                    out.insert(k.into(), json!(clean_item(&crate::store::base_of(v))));
                }
            }
            if let Some(c) = l["count"].as_u64() {
                out.insert("count".into(), json!(c));
            }
            Some(Value::Object(out))
        })
        .collect();
    lines.sort_by_key(|l| std::cmp::Reverse(l["n"].as_u64().unwrap_or(0)));
    let more = lines.len() > PAGE;
    lines.truncate(PAGE);
    (lines, more)
}

/// Adds one line to drive `id`'s feed at `at_ms` (caller holds the store lock). `fields` holds
/// `by`, `kind` and any of `who`, `role`, `item`, `count`, `item2`, `reason`.
pub(crate) fn note_at(store: &Store, id: &str, at_ms: i64, fields: Value) {
    if let Err(e) = write(store, id, at_ms, fields) {
        eprintln!("shared drive: couldn't add to the Activity of {id}: {e}");
    }
}

fn write(store: &Store, id: &str, at_ms: i64, fields: Value) -> io::Result<()> {
    let p = path(store, id).ok_or_else(|| io::Error::other("not a drive id"))?;
    fs::create_dir_all(dir(store))?;
    let mut all = lines(&p)?;
    // A wrong clock must never empty the feed: age is measured from the newest line already
    // stored or from this line, whichever is OLDER. Only the 500-line cap removes lines otherwise.
    let newest = all.iter().filter_map(at_of).max();
    let reference = newest.map_or(at_ms, |t| t.min(at_ms));
    let n = all.iter().filter_map(|l| l.says.as_ref()?["n"].as_u64()).max().unwrap_or(0) + 1;
    let mut line = Map::new();
    line.insert("n".into(), json!(n));
    line.insert("at_ms".into(), json!(at_ms));
    if let Value::Object(f) = fields {
        line.extend(f.into_iter().filter(|(_, v)| !v.is_null()));
    }
    all.push(Line::new(Value::Object(line)));
    // Only a line that says it is too old goes; a damaged one stays until the cap.
    all.retain(|l| at_of(l).is_none_or(|t| t >= reference - MAX_AGE_MS));
    // Synced, then renamed, like `Store::write_file`; but the name of the new copy says whose it is, so that one
    // left by a stop goes with its drive. Only one is ever written at a time: the caller holds the store lock.
    let tmp = p.with_extension("jsonl.tmp");
    let mut out = fs::File::create(&tmp)?;
    let written = out.write_all(&bytes_of(&all, KEEP)).and_then(|()| out.sync_all());
    drop(out);
    #[cfg(test)]
    crate::nothing_lost_tests::about_to_replace(&p);
    written.and_then(|()| fs::rename(&tmp, &p)).inspect_err(|_| _ = fs::remove_file(&tmp))
}

fn at_of(l: &Line) -> Option<i64> {
    l.says.as_ref()?["at_ms"].as_i64()
}

/// One line per drive for `kind` (binned, restored) done to `paths` by `by`: the item's name when
/// it is one item, else the count (and the first name). Paths outside any drive are skipped.
pub(crate) fn note_items(store: &Store, by: &str, kind: &str, paths: &[String]) {
    let mut per: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    for p in paths {
        if let Some(id) = drive_of(p) {
            per.entry(id).or_default().push(p);
        }
    }
    let now = crate::drives::now_ms();
    for (id, items) in per {
        note_at(store, id, now, item_fields(by, kind, &items));
    }
}

/// [`note_items`] for a part of job `job`, once: after a stop it may be asked for again.
pub(crate) fn note_items_once(store: &Store, by: &str, kind: &str, paths: &[String], job: &str) {
    let Some(id) = paths.first().and_then(|p| drive_of(p)) else { return };
    let items: Vec<&str> = paths.iter().filter(|p| drive_of(p) == Some(id)).map(String::as_str).collect();
    let mut line = item_fields(by, kind, &items);
    // A feed that can't be read may say it already: nothing is written then, so that nothing is there twice.
    let Some(all) = path(store, id).and_then(|p| lines(&p).inspect_err(|e| eprintln!("shared drive: couldn't read the Activity of {id}: {e}")).ok())
    else {
        return;
    };
    if !all.iter().filter_map(|l| l.says.as_ref()).any(|l| l["job"] == job && l["kind"] == kind && l["item"] == line["item"]) {
        line["job"] = json!(job);
        note_at(store, id, crate::drives::now_ms(), line);
    }
}

fn item_fields(by: &str, kind: &str, items: &[&str]) -> Value {
    let first = clean_item(&crate::store::base_of(items[0]));
    if items.len() == 1 {
        json!({ "by": by, "kind": kind, "item": first })
    } else {
        json!({ "by": by, "kind": kind, "count": items.len(), "item": first })
    }
}

/// Moves that landed (`from` -> `to`), by `by`: "moved_out" on the drive each left and
/// "moved_in" on the drive each reached, one line per drive. A move inside one drive is none.
pub(crate) fn note_moves(store: &Store, by: &str, moves: &[(String, String)]) {
    let crossed: Vec<&(String, String)> = moves.iter().filter(|(f, t)| drive_of(f) != drive_of(t)).collect();
    let out: Vec<String> = crossed.iter().filter(|(f, _)| drive_of(f).is_some()).map(|(f, _)| f.clone()).collect();
    let into: Vec<String> = crossed.iter().filter(|(_, t)| drive_of(t).is_some()).map(|(_, t)| t.clone()).collect();
    note_items(store, by, "moved_out", &out);
    note_items(store, by, "moved_in", &into);
}

/// A rename inside a drive: "renamed" with the old and new names.
pub(crate) fn note_rename(store: &Store, by: &str, from: &str, to: &str) {
    if from == to {
        return;
    }
    if let Some(id) = drive_of(to) {
        let (a, b) = (clean_item(&crate::store::base_of(from)), clean_item(&crate::store::base_of(to)));
        note_at(store, id, crate::drives::now_ms(), json!({ "by": by, "kind": "renamed", "item": a, "item2": b }));
    }
}

/// The feed goes with its drive ([`crate::drives::finish_deletes`]).
pub(crate) fn remove(store: &Store, id: &str) {
    if let Some(p) = path(store, id) {
        // A `.jsonl.tmp` left by a crash between write and rename goes with it.
        let _ = fs::remove_file(p.with_extension("jsonl.tmp"));
        if let Err(e) = fs::remove_file(&p)
            && e.kind() != io::ErrorKind::NotFound
        {
            eprintln!("shared drive: couldn't remove the Activity of {id}: {e}");
        }
    }
}

/// Whether drive `id` may still have a feed (or a stray tmp) to remove. Only "not found" for both
/// counts as none; a file that can't be checked counts as there (the tidy then re-checks it).
pub(crate) fn has_feed(store: &Store, id: &str) -> bool {
    let Some(p) = path(store, id) else { return false };
    [p.clone(), p.with_extension("jsonl.tmp")].iter().any(|f| !matches!(fs::symlink_metadata(f), Err(e) if e.kind() == io::ErrorKind::NotFound))
}

/// The hourly clean-up: a feed whose drive is neither there (`+<id>`) nor a tombstone (`keep`)
/// goes. Reads the feed folder only; a name that isn't `<drive id>.jsonl` is left alone.
#[cfg(test)]
pub(crate) fn purge_orphans(store: &Store, keep: &dyn Fn(&str) -> bool) -> usize {
    remove_orphans(store, orphans(store, keep))
}

/// Card 381 A: the feeds (and stray tmps) [`purge_orphans`] would remove, as (drive id, file).
/// Needs no store lock; nothing is removed here.
pub(crate) fn orphans(store: &Store, keep: &dyn Fn(&str) -> bool) -> Vec<(String, PathBuf)> {
    #[cfg(test)]
    crate::store::purge_lock_tests::disk("feeds");
    let Ok(rd) = fs::read_dir(dir(store)) else { return Vec::new() };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(id) = name.to_str().and_then(|s| s.strip_suffix(".jsonl.tmp").or_else(|| s.strip_suffix(".jsonl"))) else { continue };
        if !crate::drives::id_ok(id) || !e.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        // Unreadable is not "gone": only a drive folder that plainly isn't there counts.
        if crate::drives::drive_gone(store, id) && !keep(id) {
            out.push((id.to_string(), e.path()));
        }
    }
    out
}

/// Removes the listed feeds, each only if its drive is STILL plainly not there (the hourly run
/// lists without the store lock and calls this under it: a drive back meanwhile keeps its feed).
pub(crate) fn remove_orphans(store: &Store, list: Vec<(String, PathBuf)>) -> usize {
    list.into_iter().filter(|(id, p)| crate::drives::drive_gone(store, id) && fs::remove_file(p).is_ok()).count()
}
