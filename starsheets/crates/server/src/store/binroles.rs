//! Card 148 step 1: who may see, put back and delete forever in a Bin, and the Bin's listing API.
//!
//! - A Bin belongs to its space (its owner). The owner sees, restores and deletes forever
//!   everything in it. Someone who deleted something there as an editor of a shared place sees
//!   (with `shared=1` from their own Bin), and may put back, only THEIR OWN deletes
//!   (`deleted_by` is stamped by the server from the session), and only while they still have
//!   Edit on that file (its own share counts, card 586) or on the folder a folder came from, checked
//!   now from the stored original place. They never delete forever. Everything else in that Bin is answered as "not in the Bin".
//! - Paths shown to such a person start at the shared folder's own name (`shown_folder`), as the
//!   Drive does: the folders above it are never shown.
//! - The list keeps its old shape (an array); every new field is additive and the new
//!   parameters (`limit`, `after`, `search`, `shared`) change nothing when they are not sent.
use super::*;
use crate::sharing::{Access, Role};

/// Most names one batch call takes.
pub const BATCH_NAMES: usize = 200;
/// Most rows one listing call returns when `limit` is sent.
pub const MAX_PAGE: usize = 500;

/// What [`Mine::Lost`] is told.
pub(crate) const LOST: &str = "You can't put that back any more: you no longer have edit access to where it was.";

/// What a person may do with one Bin record.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Mine {
    /// Theirs to put back.
    Yes,
    /// Their own delete, but they no longer have Edit on the place it came from.
    Lost,
    /// Not theirs: never shown, never named (answered like "not in the bin").
    No,
}

/// One item of a Bin as listed to one person.
pub(crate) struct Row {
    pub name: String,
    pub space: String,
    pub dir: PathBuf,
    pub info: Value,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub deleted: i64,
}

impl Row {
    fn cursor(&self) -> String {
        format!("{}:{}:{}", self.deleted, self.space, self.name)
    }
}

/// What a summary call picked (made under the store lock, measured after it).
pub(crate) struct Pick {
    pub paths: Vec<PathBuf>,
    pub count: usize,
}

/// Whole days left before the hourly clean-up may delete it (0 = today).
pub(crate) fn days_left(deleted: i64, now_s: i64) -> i64 {
    let left = deleted + BIN_DAYS * 86400 - now_s;
    if left <= 0 { 0 } else { (left + 86399) / 86400 }
}

/// A whole number the page sent; one that doesn't read is refused, never ignored.
fn sent_number(q: &HashMap<String, String>, key: &str) -> R<Option<i64>> {
    let Some(s) = qs(q, key) else { return Ok(None) };
    s.parse().ok().map(Some).ok_or_else(|| Bad::new(400, "bad request"))
}

/// Card 446: what `DELETE /api/bin` deletes for good, or why nothing is. `present` = the items in
/// the Bin now, `busy` = one being put back, `record` = an item's Bin record.
///
/// - `name`: that item. `expect` (where it was) and `deleted` (when it was deleted), as the page
///   showed them: another item under the same name is a 409.
/// - no `name`: the whole Bin. `newest` (the newest delete the page showed): later ones stay.
///   `shown` (the mark of its rows, `starbase_api::bin_mark`): the rest must be exactly those.
///
/// A page from before them can stand on the wrong Bin, so in a shared drive (`drive`) they are
/// required; in a person's own Bin it works as it did.
pub(crate) fn to_forget<'a>(
    q: &HashMap<String, String>,
    drive: bool,
    present: &'a [String],
    busy: impl Fn(&str) -> bool,
    record: impl Fn(&str) -> Option<&'a Value>,
) -> R<Vec<String>> {
    let (deleted, newest) = (sent_number(q, "deleted")?, sent_number(q, "newest")?);
    let (expect, mark) = (qs(q, "expect"), qs(q, "shown"));
    let told = if qs(q, "name").is_some() { expect.is_some() && deleted.is_some() } else { newest.is_some() && mark.is_some() };
    if drive && !told {
        return Err(Bad::new(409, "This page is out of date, so nothing was deleted. Reload this page and try again."));
    }
    // As the listing tells them ([`Store::row_of`], [`Store::bin_row_json`]).
    let at = |n: &str| record(n).and_then(|r| r.get("deleted")).and_then(Value::as_i64).unwrap_or(0);
    let from = |n: &'a str| record(n).and_then(|r| r.get("original")).and_then(Value::as_str).unwrap_or(n);
    if let Some(name) = qs(q, "name") {
        let Some(name) = present.iter().find(|n| *n == name && !n.contains('/')) else {
            return Err(Bad::new(404, "That isn't in the Bin any more."));
        };
        if expect.is_some_and(|e| e != from(name)) || deleted.is_some_and(|d| d != at(name)) {
            return Err(Bad::new(409, "Something else is in the Bin under that name now, so nothing was deleted."));
        }
        if busy(name) {
            return Err(Bad::new(409, "That is being put back."));
        }
        return Ok(vec![name.clone()]);
    }
    let rows: Vec<&String> = present.iter().filter(|n| !n.contains('/') && newest.is_none_or(|t| at(n) <= t)).collect();
    if mark.is_some_and(|m| m != starbase_api::bin_mark(rows.iter().map(|n| (n.as_str(), from(n), at(n))))) {
        return Err(Bad::new(409, "The Bin has changed since you opened it, so nothing was deleted."));
    }
    let names: Vec<String> = rows.iter().filter(|n| !busy(n)).map(|n| n.to_string()).collect();
    if names.is_empty() && !rows.is_empty() {
        return Err(Bad::new(409, "Everything in the Bin is being put back."));
    }
    Ok(names)
}

/// Who is asking in a Bin, from [`Store::bin_who`].
pub(crate) struct BinWho {
    /// Someone else's Bin: only their own deletes are seen and put back.
    pub foreign: bool,
    pub access: Option<Access>,
    /// May delete for good / empty (the space's owner; a drive's Manager).
    pub may_forget: bool,
    pub drive: bool,
}

impl Store {
    /// Card 303 S3, THE place for a Bin's rights: a shared drive's Bin by the caller's drive role
    /// (from the drive record, never the request): non-member = the drive's one 404, Viewer 403,
    /// Editor sees and restores everything, only a Manager deletes for good. Any other space as
    /// before (its owner does anything, others only their own deletes).
    pub(crate) fn bin_who(&self, space: &str, who: &str) -> R<BinWho> {
        if self.spaces && crate::drives::is_drive_space(space) {
            let role = if who.is_empty() { Role::None } else { self.bin_access(who).folder_role(space) };
            return match role {
                Role::Owner => Ok(BinWho { foreign: false, access: None, may_forget: true, drive: true }),
                Role::Edit => Ok(BinWho { foreign: false, access: None, may_forget: false, drive: true }),
                Role::View | Role::Comment => Err(Bad::new(403, "Only the drive's Editors and Managers can use its Bin.")),
                Role::None => Err(Bad::new(404, crate::drives::NOT_AVAILABLE)),
            };
        }
        let foreign = self.spaces && !who.is_empty() && space != who;
        Ok(BinWho { foreign, access: foreign.then(|| self.bin_access(who)), may_forget: !foreign, drive: false })
    }

    /// The person's rights right now (nobody known = no rights).
    pub(crate) fn bin_access(&self, who: &str) -> Access {
        let user = crate::auth::users(self).into_iter().find(|u| u.username == who);
        Access::new(self, true, user.as_ref())
    }

    /// Whether `who` may see and put back this record of someone else's Bin.
    pub(crate) fn deleter_may(&self, access: &Access, who: &str, info: &Value) -> Mine {
        if who.is_empty() || info.get("deleted_by").and_then(Value::as_str) != Some(who) {
            return Mine::No;
        }
        // The name alone isn't enough: a removed account's name can go to a new person, who
        // must not get the old account's deletes. The stable account id has to match too.
        let id = crate::auth::account_id(self, who);
        if id.is_empty() || info.get("deleted_by_id").and_then(Value::as_str) != Some(id.as_str()) {
            return Mine::No;
        }
        let Some(original) = info.get("original").and_then(Value::as_str) else { return Mine::No };
        let role = match info["files"][""].as_str() {
            Some(file) => access.role_if_back(self, file, original),
            None => access.folder_role(&parent_of(original)),
        };
        if role >= Role::Edit { Mine::Yes } else { Mine::Lost }
    }

    /// `path` as `who` is told it: in someone else's Bin (`foreign`) from the shared folder's name on.
    pub(crate) fn bin_place(&self, foreign: bool, who: &str, path: &str) -> String {
        if foreign { crate::hidepath::shown_for_bin(self, who, path) } else { path.to_string() }
    }

    /// `expect` = where the caller says an item was, as they were told it: the record's own `original` if it is that.
    pub(crate) fn place_meant<'a>(&self, foreign: bool, who: &str, expect: Option<&'a str>, original: &'a str) -> Option<&'a str> {
        expect.map(|e| if foreign && e == self.bin_place(true, who, original) { original } else { e })
    }

    /// The rows `who` may see of `space`'s Bin (and, with `shared=1` in their own Bin, of the
    /// deletes they made in other people's), newest first, each with what the listing shows.
    /// `where_` = the items found on disk by the caller's listing. Nothing here fails on one item.
    pub(crate) fn bin_rows(
        &self,
        space: &str,
        who: &str,
        q: &HashMap<String, String>,
        bins: &Map<String, Value>,
        where_: &BTreeMap<String, PathBuf>,
        access: Option<&Access>,
    ) -> Vec<Row> {
        let mut out = Vec::new();
        // A shared drive's Bin is never "someone else's" here: Store::bin_who let only its
        // Editors and Managers this far, and they see every item (card 303 S3).
        let foreign = self.spaces && !who.is_empty() && space != who && !crate::drives::is_drive_space(space);
        for (name, dir) in where_ {
            let info = bins.get(&self.bin_key(space, name)).cloned().unwrap_or(json!({}));
            if foreign && !access.is_some_and(|a| self.deleter_may(a, who, &info) == Mine::Yes) {
                continue;
            }
            out.push(self.row_of(space, name, dir.clone(), info));
        }
        // My own deletes in other people's Bins (only where asked: the old call never had them).
        if !foreign && self.spaces && !who.is_empty() && qs(q, "shared") == Some("1") {
            let mine_access = self.bin_access(who);
            for (key, info) in bins {
                let Some((sp, name)) = key.split_once('/') else { continue };
                if sp == space || name.contains('/') || !self.plain_space(sp) || self.deleter_may(&mine_access, who, info) != Mine::Yes {
                    continue;
                }
                // Only Bins on this server's own disk are looked at here (a server folder's Bin may
                // be a slow share, and this runs under the store lock).
                let dir = self.record_bin(sp, info);
                if info.get("bin").and_then(Value::as_str).is_some_and(|b| share_of(b).is_some() || crate::mounts::private_path(b)) {
                    continue;
                }
                if !self.plain_dir(&dir) {
                    continue;
                }
                out.push(self.row_of(sp, name, dir, info.clone()));
            }
        }
        out.sort_by(|a, b| b.deleted.cmp(&a.deleted).then_with(|| a.space.cmp(&b.space)).then_with(|| a.name.cmp(&b.name)));
        if let Some(s) = qs(q, "search").map(str::trim).filter(|s| !s.is_empty()) {
            let s = s.to_lowercase();
            out.retain(|r| {
                r.name.to_lowercase().contains(&s) || {
                    let shown = r.info.get("original").and_then(Value::as_str).map(base_of).unwrap_or_default();
                    shown.to_lowercase().contains(&s)
                }
            });
        }
        out
    }

    fn row_of(&self, space: &str, name: &str, dir: PathBuf, info: Value) -> Row {
        let m = fs::symlink_metadata(dir.join(name)).ok();
        Row {
            name: name.to_string(),
            space: space.to_string(),
            deleted: info.get("deleted").and_then(Value::as_i64).unwrap_or(0),
            is_dir: m.as_ref().is_some_and(|m| m.is_dir()),
            size: m.as_ref().filter(|m| m.is_file()).map(|m| m.len()),
            dir,
            info,
        }
    }

    /// The listing's JSON: the old fields exactly, plus `space`, `deleted_by`, `days_left`,
    /// `size` (files), `cursor`. `shown` = the person doesn't own this Bin, so the place it was
    /// starts at the shared folder's name.
    pub(crate) fn bin_row_json(&self, r: &Row, now_s: i64, shown: Option<&Access>) -> Value {
        let original = r.info.get("original").and_then(Value::as_str).unwrap_or(&r.name);
        let original = match shown {
            Some(a) => crate::hidepath::shown_for_bin(self, a.me(), original),
            None => original.to_string(),
        };
        let mut item = json!({
            "name": r.name,
            "original": original,
            "deleted": r.deleted,
            "folder": r.is_dir,
            "space": r.space,
            "cursor": r.cursor(),
        });
        if r.deleted > 0 {
            item["days_left"] = json!(days_left(r.deleted, now_s));
        }
        if let Some(by) = r.info.get("deleted_by").and_then(Value::as_str) {
            item["deleted_by"] = json!(by);
        }
        if let Some(n) = r.size {
            item["size"] = json!(n);
        }
        if r.info.get("restoring").is_some() {
            item["restoring"] = json!(true);
        }
        item
    }

    /// Applies `after=<cursor of the last row seen>` and `limit` (only when sent).
    pub(crate) fn bin_page_of(&self, rows: Vec<Row>, q: &HashMap<String, String>) -> Vec<Row> {
        let mut rows = rows;
        if let Some(after) = qs(q, "after").filter(|a| !a.is_empty()) {
            let mut it = after.splitn(3, ':');
            let (d, sp, nm) = (it.next().and_then(|d| d.parse::<i64>().ok()), it.next(), it.next());
            if let (Some(d), Some(sp), Some(nm)) = (d, sp, nm) {
                rows.retain(|r| (std::cmp::Reverse(r.deleted), r.space.as_str(), r.name.as_str()) > (std::cmp::Reverse(d), sp, nm));
            }
        }
        if let Some(n) = qs(q, "limit").and_then(|l| l.parse::<usize>().ok()) {
            rows.truncate(n.clamp(1, MAX_PAGE));
        }
        rows
    }

    /// Phase one of `GET/POST /api/bin/summary` (under the store lock, no sizes): which items the
    /// person's confirm is about: the names in the body `{"names": [...]}`, else every row (after
    /// `search`). Only rows this person may see count.
    pub(crate) fn bin_summary_pick(&self, q: &HashMap<String, String>, by: &Caller, body: &[u8], listing: BinListing) -> R<Pick> {
        let space = if self.spaces { rel(Some(&by.space))? } else { String::new() };
        if self.spaces && (space.is_empty() || space.contains('/')) {
            return Err(Bad::new(400, "which bin?"));
        }
        let who = by.who.as_str();
        let access = self.bin_who(&space, who)?.access;
        let mut bins = self.try_load_json(&self.bin_index_path())?;
        let (where_, _) = self.bin_tidy(&space, &mut bins, now() as i64, &listing);
        let rows = self.bin_rows(&space, who, q, &bins, &where_, access.as_ref());
        let names: Option<Vec<String>> = serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|v| v.get("names").and_then(Value::as_array).map(|a| a.iter().filter_map(|n| n.as_str().map(str::to_string)).collect()));
        let rows: Vec<&Row> = match &names {
            Some(n) => rows.iter().filter(|r| r.space == space && n.contains(&r.name)).collect(),
            None => rows.iter().collect(),
        };
        Ok(Pick { count: rows.len(), paths: rows.iter().map(|r| r.dir.join(&r.name)).collect() })
    }

    /// Phase two, after the lock is let go: the bytes of what was picked, measured with a time
    /// limit (a slow disk answers `complete: false`, never a wrong total as if it were final).
    pub(crate) fn bin_summary_size(&self, pick: Pick) -> Value {
        let count = pick.count;
        let start = std::time::Instant::now();
        let key = pick.paths.first().cloned().unwrap_or_default();
        let sized = timed(&key, move || {
            let mut bytes = 0u64;
            for (i, p) in pick.paths.iter().enumerate() {
                if i % 64 == 0 && start.elapsed() > LIST_TIMEOUT / 2 {
                    return (bytes, false);
                }
                match fs::symlink_metadata(p) {
                    Ok(m) if m.is_file() => bytes += m.len(),
                    Ok(m) if m.is_dir() => bytes += dir_bytes(p, 0),
                    _ => {}
                }
            }
            (bytes, true)
        });
        let (bytes, complete) = sized.unwrap_or((0, false));
        json!({"count": count, "bytes": bytes, "complete": complete})
    }
}
