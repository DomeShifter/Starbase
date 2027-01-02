//! Shared drives (card 303, slice 1a): folders owned by a drive, not a person, with named members
//! as Manager / Editor / Viewer (`members::Role`).
//!
//! - Each drive is a top folder `+<id>` in the store, next to the account folders. `+` can never
//!   be in a username, so a drive never collides with an account (spec D9). The drive's name is a
//!   label in its record, never a path.
//! - The record is `+<id>/.drive.json` (D10): name, created, by, members with role and `since`
//!   (milliseconds), version. An unreadable or odd record, or a `+<id>` that is a link, makes the
//!   drive unavailable to everyone; nothing is rewritten.
//! - `.starsheets/retired.json` (D13) maps a removed account's name to when it was removed. A
//!   member entry added before that time is ignored, also in a record restored from a snapshot, so
//!   a later account with the same name inherits nothing. An unreadable `retired.json` makes every
//!   drive unavailable (never "nobody was retired").
//! - Roles come from the record on every request (D11 in `sharing::Access`); the server owner has
//!   exactly their member role or nothing (D7).
//! - A drive that doesn't exist, is unavailable, or that the caller isn't in gets one answer:
//!   [`NOT_AVAILABLE`], 404, byte for byte the same.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::PathBuf;

use axum::body::Body;
use axum::response::Response;
use serde_json::{Map, Value, json};

pub use crate::members::Role;
use crate::store::{Store, purge, read_file};
use crate::{auth, error, send_json};

pub(crate) const NOT_AVAILABLE: &str = "That shared drive isn't available to you";
const MAX_MEMBERS: usize = 200;
const MAX_NAME: usize = 200;
pub(crate) const RECORD: &str = ".drive.json";

/// A top folder name that belongs to a shared drive (never an account: `+` isn't allowed there).
pub fn is_drive_space(space: &str) -> bool {
    space.starts_with('+')
}

/// A drive id as this server makes them: lowercase hex, 6 to 32 characters.
pub(crate) fn id_ok(id: &str) -> bool {
    (6..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `piece` of a path reads like a drive's folder, `+<id>`, its id in any case: on a disk that ignores
/// upper and lower case both spellings are the one folder.
pub(crate) fn looks_like_a_drive(piece: &str) -> bool {
    piece.strip_prefix('+').is_some_and(|id| id_ok(&id.to_ascii_lowercase()))
}

pub(crate) fn now_ms() -> i64 {
    (crate::store::now() * 1000.0) as i64
}

fn record_path(store: &Store, id: &str) -> PathBuf {
    store.full(&format!("+{id}")).join(RECORD)
}

fn retired_path(store: &Store) -> PathBuf {
    store.meta().join("retired.json")
}

/// Removed account names → when (ms). `None` when the file is there but can't be read cleanly.
pub(crate) fn retired(store: &Store) -> Option<HashMap<String, i64>> {
    let bytes = match read_file(&retired_path(store)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(HashMap::new()),
        Err(_) => return None,
    };
    let map: Map<String, Value> = serde_json::from_slice(&bytes).ok()?;
    map.into_iter().map(|(k, v)| Some((k, v.as_i64()?))).collect()
}

/// Account removal, first step (D13): `username` is retired now. A record that can't be read is
/// never overwritten (its names would be lost): the error stops the removal's later steps.
/// `owner` = the server owner. Returns how many drives fall to them now.
pub(crate) fn retire_name(store: &Store, username: &str, owner: &str) -> io::Result<usize> {
    if username.is_empty() {
        return Ok(0);
    }
    let mut all = retired(store).ok_or_else(|| io::Error::other("retired.json can't be read"))?;
    let (.., unread) = without(store, username)?;
    // Never earlier than a time already there (a clock that went back must not shorten it).
    let at = now_ms().max(all.get(username).copied().unwrap_or(0));
    // Q1: the drives this removal leaves with nobody in them fall to the server owner, who is told.
    let before = all.clone();
    all.insert(username.to_string(), at);
    let map: Map<String, Value> = all.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    store.save_json(&retired_path(store), &Value::Object(map))?;
    // Slice 7b-B: each drive they were in says they left (account removed), after the retirement saved.
    for (id, rec) in all_records(store) {
        if members(&rec, &before, "").iter().any(|(u, _, _)| u == username) {
            crate::drive_activity::note_at(store, &id, at, json!({ "by": username, "kind": "left", "reason": "account" }));
        }
    }
    for folder in unread {
        crate::log::note(
            store,
            &format!("removing account {username:?}: the shared drive in the folder {folder} can't be read, so nothing is known about its members"),
        );
        crate::drive_activity::note_at(store, &folder[1..], at, json!({ "by": username, "kind": "left", "reason": "account" }));
    }
    if owner.is_empty() || owner == username {
        return Ok(0);
    }
    let mut told = Vec::new();
    for (id, rec) in all_records(store) {
        let was_in = members(&rec, &before, "").iter().any(|(u, _, _)| u == username);
        if was_in && members(&rec, &all, "").is_empty() {
            told.push(json!({ "drive": id, "name": rec["name"], "at": at }));
        }
    }
    let left = told.len();
    if left > 0 {
        // The handover itself needs no write (it is worked out from the record on every read),
        // so a failed notice never leaves a drive half handed over: it is logged and skipped.
        let told_owner = crate::spaces::try_update_prefs(store, owner, |prefs| {
            let list = prefs.entry(NOTICES).or_insert_with(|| json!([]));
            if let Some(a) = list.as_array_mut() {
                a.extend(told);
            }
            Ok(())
        });
        if let Err(e) = told_owner {
            eprintln!("shared drive: couldn't tell the server owner about drives handed to them: {e}");
        }
    }
    Ok(left)
}

/// For the question before an account is removed (card 694): how many drives they are in, and the
/// names of those that would be left with nobody ([`retire_name`] gives them to the first owner).
/// Changes nothing. Last the folders of the drives whose record can't be read: one of those stops
/// nobody's removal, it is named.
pub(crate) fn without(store: &Store, username: &str) -> io::Result<(usize, Vec<String>, Vec<String>)> {
    let before = retired(store).ok_or_else(|| io::Error::other("retired.json can't be read"))?;
    let mut after = before.clone();
    after.insert(username.to_string(), i64::MAX);
    let (mut ends, mut left, mut unread) = (0, Vec::new(), Vec::new());
    for e in fs::read_dir(&store.root)? {
        let name = e?.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_prefix('+')) else { continue };
        let rec = match try_load(store, id) {
            Ok(Some(rec)) => rec,
            Ok(None) if !damaged(store, id) => continue,
            _ => {
                unread.push(format!("+{id}"));
                continue;
            }
        };
        if members(&rec, &before, "").iter().any(|(u, _, _)| u == username) {
            ends += 1;
            if members(&rec, &after, "").is_empty() {
                left.push(rec["name"].as_str().unwrap_or_default().to_string());
            }
        }
    }
    left.sort();
    unread.sort();
    Ok((ends, left, unread))
}

/// The server owner's notes "this drive is yours now" (Q1) and "you were added" notes (slice 7,
/// `kind: "added"`), in the drives list until cleared.
const NOTICES: &str = "drive_notices";

fn notices(store: &Store, me: &str) -> Value {
    // Only drives I'm still in: a drive I've since left or that was deleted is never named.
    let ids: std::collections::HashSet<String> = mine(store, me).into_iter().map(|(id, _, _)| id).collect();
    let list: Vec<Value> = crate::spaces::prefs_for_display(store, me)
        .get(NOTICES)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|n| n["drive"].as_str().is_some_and(|i| ids.contains(i)))
        .cloned()
        .collect();
    Value::Array(list)
}

/// Clears ONLY the "added" notice for `drive` (the one the app showed). Every other notice, and
/// any kind the app does not show yet, stays until it is shown.
fn clear_notice(store: &Store, me: &str, drive: &str) -> io::Result<()> {
    crate::spaces::try_update_prefs(store, me, |prefs| {
        if let Some(a) = prefs.get_mut(NOTICES).and_then(Value::as_array_mut) {
            a.retain(|n| !(n["kind"] == "added" && n["drive"] == drive));
        }
        Ok(())
    })
}

/// Every available drive record (id, record), whoever is in it.
fn all_records(store: &Store) -> Vec<(String, Value)> {
    let Ok(dir) = fs::read_dir(&store.root) else { return Vec::new() };
    dir.flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.strip_prefix('+')?.to_string();
            Some((id.clone(), load(store, &id)?))
        })
        .collect()
}

/// The drive's own name (card 303 S2, the place route), None for a drive that isn't there.
pub(crate) fn name_of(store: &Store, id: &str) -> Option<String> {
    load(store, id)?["name"].as_str().map(str::to_string)
}

/// The drive's record when the drive is available: a plain folder (no link) holding a plain,
/// well-formed `.drive.json` for this id.
fn load(store: &Store, id: &str) -> Option<Value> {
    try_load(store, id).ok().flatten()
}

/// [`load`], or the error when the record could not be read (card 518).
fn try_load(store: &Store, id: &str) -> io::Result<Option<Value>> {
    if !id_ok(id) {
        return Ok(None);
    }
    let path = record_path(store, id);
    let read = || if fs::symlink_metadata(&path)?.is_file() { read_file(&path) } else { Err(io::ErrorKind::NotFound.into()) };
    let bytes = match read() {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let rec = serde_json::from_slice::<Value>(&bytes).ok().filter(|_| store.plain_space(&format!("+{id}")));
    Ok(rec.filter(|rec| rec["format"] == 1 && rec["id"] == id && rec["name"].is_string() && rec["members"].is_array() && rec["version"].is_u64()))
}

/// Whether "no such drive" from [`try_load`] is a drive whose record is there but damaged.
fn damaged(store: &Store, id: &str) -> bool {
    id_ok(id) && store.plain_space(&format!("+{id}")) && fs::symlink_metadata(record_path(store, id)).is_ok()
}

/// Whether `me` is in the drive `space` (`+<id>`, in any case) by its record as it is now; an error
/// when that can't be told (card 518).
pub(crate) fn has_member(store: &Store, space: &str, me: &str) -> io::Result<bool> {
    let rec = try_load(store, &space.trim_start_matches('+').to_ascii_lowercase())?;
    // Unreadable: counted as nobody removed, so at worst "in it", never a wrong "not in it".
    let retired = retired(store).unwrap_or_default();
    Ok(rec.is_some_and(|rec| role_in(&rec, &retired, &crate::sharing::server_owner(store), me).is_some()))
}

/// The members that count: a known role, and added after any retirement of their name.
///
/// A drive is never left without a Manager (D4): when no counted member is a Manager (every
/// Manager's account was removed), the member who joined first (ties by name) counts as Manager;
/// when nobody counts at all, the server owner (`owner`) counts as its Manager. Nothing is
/// written: the next members change saves it.
fn members(rec: &Value, retired: &HashMap<String, i64>, owner: &str) -> Vec<(String, Role, i64)> {
    let mut list: Vec<(String, Role, i64)> = rec["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| Some((m["u"].as_str()?.to_string(), Role::parse(m["role"].as_str()?)?, m["since"].as_i64()?)))
        .filter(|(u, _, since)| !u.is_empty() && retired.get(u).is_none_or(|at| since > at))
        .collect();
    if !list.iter().any(|(_, r, _)| *r == Role::Manager) {
        match list.iter_mut().min_by(|a, b| (a.2, &a.0).cmp(&(b.2, &b.0))) {
            Some(first) => first.1 = Role::Manager,
            None if !owner.is_empty() => list.push((owner.to_string(), Role::Manager, now_ms())),
            None => {}
        }
    }
    list
}

/// My role in an available drive record.
fn role_in(rec: &Value, retired: &HashMap<String, i64>, owner: &str, me: &str) -> Option<Role> {
    if me.is_empty() {
        return None;
    }
    members(rec, retired, owner).into_iter().find(|(u, _, _)| u == me).map(|(_, r, _)| r)
}

/// A drive I am in: its id, its record, my role.
pub(crate) type Mine = (String, Value, Role);

/// Every available drive I'm a member of: (id, record, my role). Empty while `retired.json`
/// can't be read.
pub(crate) fn mine(store: &Store, me: &str) -> Vec<Mine> {
    let Some(retired) = retired(store) else { return Vec::new() };
    if me.is_empty() {
        return Vec::new();
    }
    let Ok(dir) = fs::read_dir(&store.root) else { return Vec::new() };
    let owner = crate::sharing::server_owner(store);
    dir.flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.strip_prefix('+')?.to_string();
            let rec = load(store, &id)?;
            let role = role_in(&rec, &retired, &owner, me)?;
            Some((id, rec, role))
        })
        .collect()
}

/// [`mine`], in the order of their ids, and whether a drive's record (of any drive, mine or not) couldn't
/// be read or is damaged, so that it isn't among them: for an answer that must not leave a drive out
/// without saying so (card 586). The error when nothing can be told at all.
pub(crate) fn try_mine(store: &Store, me: &str) -> io::Result<(Vec<Mine>, bool)> {
    let retired = retired(store).ok_or_else(|| io::Error::other("the list of removed accounts can't be read"))?;
    let owner = crate::sharing::server_owner(store);
    let (mut out, mut lost) = (Vec::new(), false);
    for e in fs::read_dir(&store.root)? {
        let name = e?.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_prefix('+')) else { continue };
        let rec = match try_load(store, id) {
            Err(_) => {
                lost = true;
                None
            }
            Ok(None) => {
                lost |= damaged(store, id);
                None
            }
            Ok(rec) => rec,
        };
        if let Some(rec) = rec
            && let Some(role) = role_in(&rec, &retired, &owner, me)
        {
            out.push((id.to_string(), rec, role));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((out, lost))
}

/// Whether I'm in the drive `id`. The error: its record is there but can't be read or is damaged (card 586).
pub(crate) fn am_in(store: &Store, id: &str, me: &str) -> io::Result<bool> {
    let retired = retired(store).ok_or_else(|| io::Error::other("the list of removed accounts can't be read"))?;
    match try_load(store, id)? {
        Some(rec) => Ok(role_in(&rec, &retired, &crate::sharing::server_owner(store), me).is_some()),
        None if fs::symlink_metadata(record_path(store, id)).is_ok() => Err(io::Error::other("a drive's record is damaged")),
        None => Ok(false),
    }
}

/// Space (`+<id>`) → my access there, for `sharing::Access` (D11).
pub(crate) fn access_roles(store: &Store, me: &str) -> HashMap<String, crate::sharing::Role> {
    mine(store, me).into_iter().map(|(id, _, r)| (format!("+{id}"), r.access())).collect()
}

fn not_available() -> Response<Body> {
    error(404, NOT_AVAILABLE)
}

/// When the drive last changed, in seconds: the newest modification time of what sits directly
/// in it (the Bin included, the drive's own record left out so a member change isn't a file
/// change). `null` when nothing is there or it can't be read; the app then shows "-", never a guess.
fn last_changed(store: &Store, id: &str) -> Value {
    let space = format!("+{id}");
    if !store.plain_space(&space) {
        return Value::Null;
    }
    let dir = store.full(&space);
    let secs = |m: &fs::Metadata| m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
    let Ok(rd) = fs::read_dir(&dir) else { return Value::Null };
    let mut newest: Option<i64> = None;
    for e in rd.flatten() {
        if e.file_name() == RECORD {
            continue;
        }
        if let Some(t) = e.metadata().ok().and_then(|m| secs(&m)) {
            newest = newest.max(Some(t));
        }
    }
    json!(newest)
}

/// The ONE place that builds a drive's entry in `GET api/drives`.
fn summary(store: &Store, id: &str, rec: &Value, role: Role, retired: &HashMap<String, i64>, owner: &str) -> Value {
    json!({ "id": id, "name": rec["name"], "role": role.name(), "members": members(rec, retired, owner).len(), "changed": last_changed(store, id) })
}

fn detail(store: &Store, id: &str, rec: &Value, role: Role, retired: &HashMap<String, i64>) -> Value {
    let names: HashMap<String, String> = auth::users(store).into_iter().map(|u| (u.username, u.name)).collect();
    let list: Vec<Value> = members(rec, retired, &crate::sharing::server_owner(store))
        .into_iter()
        .map(|(u, r, _)| json!({ "username": u, "name": names.get(&u).cloned().unwrap_or_else(|| u.clone()), "role": r.name() }))
        .collect();
    json!({ "id": id, "name": rec["name"], "role": role.name(), "members": list, "version": rec["version"] })
}

/// The most paths one move-preview call may ask about (S6 review: the cost is paths × index).
pub(crate) const MAX_PREVIEW_PATHS: usize = 500;

/// `GET api/drives/<id>/move-preview?from=<path>[%0A<path>…]` (card 303 S6): who would lose
/// access if these items moved into the drive. Read-only; the lead's rule is that the words
/// come from the one place that ends the shares, so this reads the very lists
/// `sharing::after_move_landed` clears (`sharing::move_preview`). Only a member who may write
/// in the drive and may move each item in (`Access::drive_move`, the same gate the move has):
/// a non-member gets the drive's one "not available" answer, anyone else a 403, and no name
/// or path is ever in a refusal. `{loses: [{person, name, path, folder} | {link, path, folder}],
/// count, kept: [name]}`.
fn move_preview(store: &Store, me: &str, id: &str, q: &HashMap<String, String>, retired: &HashMap<String, i64>) -> Response<Body> {
    let owner = crate::sharing::server_owner(store);
    let Some((role, rec)) = load(store, id).and_then(|rec| Some((role_in(&rec, retired, &owner, me)?, rec))) else { return not_available() };
    let Some(user) = auth::users(store).into_iter().find(|u| u.username == me) else { return not_available() };
    let access = crate::sharing::Access::cached(store, true, Some(&user), false);
    let to = format!("+{id}");
    let mut roots = Vec::new();
    let raws: Vec<&str> = q.get("from").map(String::as_str).unwrap_or("").split('\n').filter(|s| !s.is_empty()).collect();
    if raws.is_empty() {
        return error(400, "Say which items to move.");
    }
    // The preview walks the index once per item under the store lock: a bounded list (S6 review).
    if raws.len() > MAX_PREVIEW_PATHS {
        return error(400, "Too many items to check at once. Move fewer at a time.");
    }
    let mut leaving: HashMap<String, Vec<String>> = HashMap::new();
    let mut sources: HashMap<String, Vec<String>> = HashMap::new();
    for raw in raws {
        let Ok(from) = crate::store::rel(Some(raw)) else { return error(403, "You can't move that into this drive.") };
        // `drive_move` is the move's own gate: only my own item (my files, a server folder given
        // to me, a drive I manage) may go into a drive, never anyone else's.
        if role < Role::Editor || from.is_empty() || access.drive_move(&from, &to).is_some() {
            return error(403, "You can't move that into this drive.");
        }
        // Already in this drive: the move ends nothing.
        let space = crate::store::space_of(&from);
        if space == to {
            continue;
        }
        // Drive to drive (S6 review): the source drive's members lose it too. A source drive whose
        // record can't be read can't be checked, so nothing is previewed (fail closed).
        if let Some(src) = space.strip_prefix('+') {
            if !sources.contains_key(src) {
                let Some(src_rec) = load(store, src) else { return error(409, "Couldn't check who has access right now. Try again.") };
                sources.insert(src.to_string(), members(&src_rec, retired, &owner).into_iter().map(|(u, _, _)| u).collect());
            }
            leaving.insert(from.clone(), sources[src].iter().filter(|u| *u != me).cloned().collect());
        }
        roots.push(from);
    }
    let members: Vec<String> = members(&rec, retired, &owner).into_iter().map(|(u, _, _)| u).collect();
    let (mut loses, kept) = crate::sharing::move_preview(store, &roots, &members, &leaving);
    // The mover keeps what they move (a server folder given to them shares it with them too).
    loses.retain(|l| l["person"] != me);
    send_json(&json!({ "loses": loses, "count": loses.len(), "kept": kept }), 200)
}

/// `GET api/drives/<id>/activity[?before=<n>]` (card 303 slice 7b-B): the drive's Activity for
/// every member, Viewers too; anyone else (a removed member, the server owner who isn't one, an
/// unknown drive) gets the drive's one "not available" answer. I see only what happened from my
/// own `since` on (re-added = history restarts), newest first, [`crate::drive_activity::PAGE`] at a time.
/// A name is the account's display name only for someone who is a member now and whose account
/// already existed at that line; anyone else stays their username.
fn activity(store: &Store, me: &str, id: &str, q: &HashMap<String, String>, retired: &HashMap<String, i64>) -> Response<Body> {
    let owner = crate::sharing::server_owner(store);
    let Some(rec) = load(store, id) else { return not_available() };
    let list = members(&rec, retired, &owner);
    let Some(my_since) = list.iter().find(|(u, _, _)| u == me).map(|(_, _, s)| *s) else { return not_available() };
    let before = match q.get("before").map(|b| b.parse::<u64>()) {
        None => None,
        Some(Ok(n)) => Some(n),
        Some(Err(_)) => return error(400, "That isn't a place in the Activity."),
    };
    // Display names: members only, and only for an account made before the line (a reused
    // username never lends the new person's name to the old one's lines).
    let accounts: HashMap<String, (String, Option<i64>)> = auth::load(store)
        .iter()
        .filter_map(|u| {
            let name = u.get("username")?.as_str()?;
            let shown = u.get("name").and_then(Value::as_str).unwrap_or(name);
            Some((name.to_string(), (shown.to_string(), u.get("created").and_then(Value::as_i64).map(|s| s * 1000))))
        })
        .collect();
    let name_of = |u: &str, at: i64| -> Option<String> {
        if !list.iter().any(|(m, _, _)| m == u) {
            return None;
        }
        let (shown, made) = accounts.get(u)?;
        (made.is_some_and(|m| m <= at) && retired.get(u).is_none_or(|r| *r < at)).then(|| shown.clone())
    };
    let (lines, more) = crate::drive_activity::page(store, id, my_since, before, now_ms());
    let out: Vec<Value> = lines
        .into_iter()
        .map(|mut l| {
            let at = l["at"].as_i64().unwrap_or(0);
            for (field, shown) in [("by", "name"), ("who", "who_name")] {
                if let Some(u) = l[field].as_str().map(str::to_string) {
                    l[shown] = json!(name_of(&u, at).unwrap_or(u));
                }
            }
            l
        })
        .collect();
    send_json(&json!({ "activity": out, "more": more }), 200)
}

/// `api/drives…` for a signed-in person `me`. Runs under the store lock (`blocking`).
pub(crate) fn route(store: &Store, me: &str, m: &str, p: &[String], q: &HashMap<String, String>, body: &[u8]) -> Response<Body> {
    if !store.spaces || me.is_empty() {
        return not_available();
    }
    let Some(retired) = retired(store) else { return not_available() };
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    match (m, p.len()) {
        ("GET", 1) => {
            let owner = crate::sharing::server_owner(store);
            // `incomplete` (card 586): some drive's record can't be read, mine or not, and is left out.
            let (mine, incomplete) = try_mine(store, me).unwrap_or((Vec::new(), true));
            let mut all: Vec<Value> = mine.iter().map(|(id, rec, r)| summary(store, id, rec, *r, &retired, &owner)).collect();
            let key = |v: &Value| (v["name"].as_str().unwrap_or("").to_lowercase(), v["id"].as_str().unwrap_or("").to_string());
            all.sort_by_key(key);
            send_json(&json!({ "drives": all, "notices": notices(store, me), "incomplete": incomplete }), 200)
        }
        ("POST", 1) => create(store, me, &b, &retired),
        ("GET", 2) => {
            let id = p[1].as_str();
            let owner = crate::sharing::server_owner(store);
            match load(store, id).and_then(|rec| Some((role_in(&rec, &retired, &owner, me)?, rec))) {
                Some((role, rec)) => send_json(&detail(store, id, &rec, role, &retired), 200),
                None => not_available(),
            }
        }
        ("GET", 3) if p[2] == "activity" => activity(store, me, &p[1], q, &retired),
        ("GET", 3) if p[2] == "move-preview" => move_preview(store, me, &p[1], q, &retired),
        ("PUT", 3) if p[2] == "members" => set_members(store, me, &p[1], &b, &retired),
        ("POST", 3) if p[2] == "leave" => leave(store, me, &p[1], &b, &retired),
        ("DELETE", 2) if p[1] == "notices" => match b["drive"].as_str().filter(|d| !d.is_empty()).map(|d| clear_notice(store, me, d)) {
            None => error(400, "Say which notice to clear."),
            Some(Ok(())) => send_json(&json!({ "ok": true }), 200),
            Some(Err(e)) => error(500, &e.to_string()),
        },
        ("DELETE", 2) => delete_drive(store, me, &p[1], &b, &retired),
        _ => not_available(),
    }
}

fn create(store: &Store, me: &str, b: &Value, retired: &HashMap<String, i64>) -> Response<Body> {
    let name = b["name"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() {
        return error(400, "Give the shared drive a name.");
    }
    if name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return error(400, "That name is too long or has characters a name can't have.");
    }
    let request = b["request_id"].as_str().filter(|r| !r.is_empty() && r.len() <= 64).map(str::to_string);
    let have = mine(store, me);
    // The same request again (a lost reply): the drive it made, not a second one.
    if let Some(r) = &request
        && let Some((id, rec, role)) = have.iter().find(|(_, rec, _)| rec["by"] == me && rec["request"] == r.as_str())
    {
        return send_json(&detail(store, id, rec, *role, retired), 200);
    }
    let taken = |n: &str| have.iter().any(|(_, rec, _)| rec["name"] == n);
    let mut label = name.clone();
    let mut n = 2;
    while taken(&label) {
        label = format!("{name} ({n})");
        n += 1;
    }
    let (id, dir) = loop {
        let id = crate::store::random_hex(4);
        let dir = store.full(&format!("+{id}"));
        if fs::symlink_metadata(&dir).is_err() {
            break (id, dir);
        }
    };
    if let Err(e) = fs::create_dir(&dir) {
        eprintln!("shared drive: can't make {dir:?}: {e}");
        return error(500, "The shared drive couldn't be made. Please try again.");
    }
    let now = now_ms();
    let since = now.max(retired.get(me).map_or(0, |t| t + 1));
    let rec = json!({
        "format": 1, "id": id, "name": label, "created": now, "by": me, "request": request,
        "members": [{ "u": me, "role": Role::Manager.name(), "since": since }], "version": 1,
    });
    if let Err(e) = store.save_json(&record_path(store, &id), &rec) {
        eprintln!("shared drive: can't write the record for {id}: {e}");
        let _ = fs::remove_dir(&dir);
        return error(500, "The shared drive couldn't be made. Please try again.");
    }
    crate::drive_activity::note_at(store, &id, since, json!({ "by": me, "kind": "created" }));
    send_json(&detail(store, &id, &rec, Role::Manager, retired), 200)
}

/// `PUT api/drives/<id>/members` `{members: [[username, role]], version}`: the whole list. Manager
/// only; accounts on this server; at least one Manager stays (D4).
fn set_members(store: &Store, me: &str, id: &str, b: &Value, retired: &HashMap<String, i64>) -> Response<Body> {
    let Some(mut rec) = load(store, id) else { return not_available() };
    let owner = crate::sharing::server_owner(store);
    match role_in(&rec, retired, &owner, me) {
        None => return not_available(),
        Some(Role::Manager) => {}
        Some(_) => return error(403, "Only a Manager can change who is in this shared drive."),
    }
    if b["version"].as_u64() != rec["version"].as_u64() {
        return error(409, "Someone else changed the members just now. Reload and try again.");
    }
    let Some(asked) = b["members"].as_array() else { return error(400, "No member list was sent.") };
    if asked.len() > MAX_MEMBERS {
        return error(400, "A shared drive can have up to 200 members.");
    }
    let accounts: std::collections::HashSet<String> = auth::users(store).into_iter().map(|u| u.username).collect();
    let was: Vec<(String, Role, i64)> = members(&rec, retired, &owner);
    let old: HashMap<String, i64> = was.iter().map(|(u, _, s)| (u.clone(), *s)).collect();
    let now = now_ms();
    let mut list: Vec<(String, Role, i64)> = Vec::new();
    for m in asked {
        let (Some(u), Some(r)) = (m[0].as_str(), m[1].as_str()) else { return error(400, "Each member needs a name and a role.") };
        let Some(role) = Role::parse(r) else { return error(400, "A member's role must be Manager, Editor or Viewer.") };
        if !accounts.contains(u) {
            return error(400, "Members must have an account on this server.");
        }
        if list.iter().any(|(x, _, _)| x == u) {
            return error(400, "Someone is in the list twice.");
        }
        // Kept members keep when they joined; new ones join now, never before their name's retirement.
        let since = old.get(u).copied().unwrap_or_else(|| now.max(retired.get(u).map_or(0, |t| t + 1)));
        list.push((u.to_string(), role, since));
    }
    if !list.iter().any(|(_, r, _)| *r == Role::Manager) {
        return error(409, "A shared drive needs at least one Manager.");
    }
    rec["members"] = list.iter().map(|(u, r, s)| json!({ "u": u, "role": r.name(), "since": s })).collect();
    rec["version"] = json!(rec["version"].as_u64().unwrap_or(0) + 1);
    if let Err(e) = store.save_json(&record_path(store, id), &rec) {
        eprintln!("shared drive: can't write the record for {id}: {e}");
        return error(500, "The members couldn't be saved. Please try again.");
    }
    // Slice 7b-B: one line per person changed, a newcomer's at their own `since`.
    for (u, role, since) in &list {
        match was.iter().find(|(x, _, _)| x == u) {
            None => crate::drive_activity::note_at(store, id, *since, json!({ "by": me, "kind": "added", "who": u, "role": role.name() })),
            Some((_, r, _)) if r != role => {
                crate::drive_activity::note_at(store, id, now, json!({ "by": me, "kind": "role", "who": u, "role": role.name() }))
            }
            Some(_) => {}
        }
    }
    for (u, _, _) in was.iter().filter(|(u, _, _)| !list.iter().any(|(x, _, _)| x == u)) {
        crate::drive_activity::note_at(store, id, now, json!({ "by": me, "kind": "removed", "who": u }));
    }
    // "You were added" (spec: notices): told only after the record is saved; a notice that can't
    // be written is logged and skipped, it never changes who is in the drive.
    let at = now_ms();
    for (u, _, _) in list.iter().filter(|(u, _, _)| u != me && !old.contains_key(u)) {
        let told = crate::spaces::try_update_prefs(store, u, |prefs| {
            let list = prefs.entry(NOTICES).or_insert_with(|| json!([]));
            if let Some(a) = list.as_array_mut() {
                a.retain(|n| n["drive"] != id);
                a.push(json!({ "kind": "added", "drive": id, "name": rec["name"], "by": me, "at": at }));
            }
            Ok(())
        });
        if let Err(e) = told {
            eprintln!("shared drive: couldn't tell {u} they were added to {id}: {e}");
        }
    }
    match role_in(&rec, retired, &owner, me) {
        Some(role) => send_json(&detail(store, id, &rec, role, retired), 200),
        // I took myself off: the drive is no longer mine to see.
        None => send_json(&json!({ "ok": true }), 200),
    }
}

// ------------------------------------------------------------ slice 3: leave, delete, tombstones

/// Prefix of a deleted drive's folder: `.deleted-drive-<id>-<seconds>` (v2), kept 30 days.
pub(crate) const DELETED_PREFIX: &str = ".deleted-drive-";
const UNREACHABLE: &str = "That shared drive's folder can't be reached right now, so nothing was changed. Try again later.";
const BUSY: &str = "Something is being uploaded or moved into this shared drive. Try again when it has finished.";

/// Whether a drive holds anything (D4, T9). The ONE place that decides "empty".
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Emptiness {
    Empty,
    /// Any entry besides `.drive.json` and an empty `.bin`, hidden ones included. What was deleted
    /// for good but isn't off the disk yet (a tombstone in `.bin`) is no entry.
    HasFiles,
    /// An unfinished upload or an open transfer names the drive.
    Busy,
    /// `+<id>` or its `.bin` couldn't be read (or isn't a plain folder): never "empty".
    Unreachable,
}

pub(crate) fn emptiness(store: &Store, id: &str) -> Emptiness {
    let space = format!("+{id}");
    if !store.plain_space(&space) {
        return Emptiness::Unreachable;
    }
    let dir = store.full(&space);
    let Ok(rd) = fs::read_dir(&dir) else { return Emptiness::Unreachable };
    let mut files = false;
    for e in rd {
        let Ok(e) = e else { return Emptiness::Unreachable };
        let name = e.file_name();
        if name == RECORD {
            continue;
        }
        if name == ".bin" {
            let bin = dir.join(".bin");
            if !fs::symlink_metadata(&bin).is_ok_and(|m| m.is_dir()) {
                return Emptiness::Unreachable;
            }
            let Ok(items) = fs::read_dir(&bin) else { return Emptiness::Unreachable };
            for item in items {
                let Ok(item) = item else { return Emptiness::Unreachable };
                // The folder for the .xmp files of binned pictures: only what is in it can count.
                if item.file_name() == ".sidecars" {
                    match crate::store::sidecars_count(&bin) {
                        Ok(true) => {
                            files = true;
                            break;
                        }
                        Ok(false) => continue,
                        Err(_) => return Emptiness::Unreachable,
                    }
                }
                // "Empty Bin" has answered, its deleting goes on for a moment (longer for a big folder).
                // The first entry that counts settles it: only a Bin of set-aside items is read to its end.
                if !purge::is_tombstone(&item.file_name()) {
                    files = true;
                    break;
                }
            }
            continue;
        }
        files = true;
    }
    if store.uploads_into(&space) || store.transfers_touch(&space) {
        return Emptiness::Busy;
    }
    if files { Emptiness::HasFiles } else { Emptiness::Empty }
}

fn confirm_delete(msg: &str) -> Response<Body> {
    send_json(&json!({ "error": msg, "confirm": "delete" }), 409)
}

/// `POST api/drives/<id>/leave` `{confirm?: "delete"}` (D4). Any member may leave; the last
/// Manager only once the drive is empty, and then leaving deletes it (after the confirm).
fn leave(store: &Store, me: &str, id: &str, b: &Value, retired: &HashMap<String, i64>) -> Response<Body> {
    let Some(mut rec) = load(store, id) else { return not_available() };
    let owner = crate::sharing::server_owner(store);
    let list = members(&rec, retired, &owner);
    let Some(my_role) = list.iter().find(|(u, _, _)| u == me).map(|(_, r, _)| *r) else { return not_available() };
    let last_manager = my_role == Role::Manager && !list.iter().any(|(u, r, _)| u != me && *r == Role::Manager);
    match emptiness(store, id) {
        Emptiness::Unreachable => return error(503, UNREACHABLE),
        Emptiness::Busy => return error(409, BUSY),
        Emptiness::HasFiles if last_manager => {
            return error(409, "You're the only Manager and the drive still holds files. Make someone else a Manager first.");
        }
        Emptiness::Empty if last_manager => {
            if b["confirm"] != "delete" {
                return confirm_delete("You're the last Manager. Leaving deletes this empty shared drive.");
            }
            return delete_now(store, id);
        }
        _ => {}
    }
    rec["members"] = list.iter().filter(|(u, _, _)| u != me).map(|(u, r, s)| json!({ "u": u, "role": r.name(), "since": s })).collect();
    rec["version"] = json!(rec["version"].as_u64().unwrap_or(0) + 1);
    if let Err(e) = store.save_json(&record_path(store, id), &rec) {
        eprintln!("shared drive: can't write the record for {id}: {e}");
        return error(500, "You couldn't be taken out of the drive. Please try again.");
    }
    crate::sharing::bump_access_gen(&store.root);
    crate::drive_activity::note_at(store, id, now_ms(), json!({ "by": me, "kind": "left" }));
    send_json(&json!({ "ok": true, "left": true }), 200)
}

/// `DELETE api/drives/<id>` `{confirm: "delete"}`: Manager only, empty drives only (Q2).
fn delete_drive(store: &Store, me: &str, id: &str, b: &Value, retired: &HashMap<String, i64>) -> Response<Body> {
    let Some(rec) = load(store, id) else { return not_available() };
    match role_in(&rec, retired, &crate::sharing::server_owner(store), me) {
        None => return not_available(),
        Some(Role::Manager) => {}
        Some(_) => return error(403, "Only a Manager can delete this shared drive."),
    }
    match emptiness(store, id) {
        Emptiness::Unreachable => error(503, UNREACHABLE),
        Emptiness::Busy => error(409, BUSY),
        Emptiness::HasFiles => error(409, "Only an empty shared drive can be deleted. Move or bin its files and empty its Bin first."),
        Emptiness::Empty if b["confirm"] != "delete" => confirm_delete("Delete this empty shared drive? Its members lose it."),
        Emptiness::Empty => delete_now(store, id),
    }
}

/// The delete itself, under the store lock: one rename to a hidden tombstone (kept 30 days, then
/// purged), then the drive's Bin records are dropped. A crash between is finished by
/// [`finish_deletes`] on the next start or purge run.
fn delete_now(store: &Store, id: &str) -> Response<Body> {
    let secs = crate::store::now() as i64;
    let from = store.full(&format!("+{id}"));
    let to = store.root.join(format!("{DELETED_PREFIX}{id}-{secs}"));
    if let Err(e) = fs::rename(&from, &to) {
        eprintln!("shared drive: can't set {id} aside: {e}");
        return error(500, "The shared drive couldn't be deleted. Please try again.");
    }
    crate::store::sync_dir(&store.root);
    crate::sharing::bump_access_gen(&store.root);
    // Deleted for good before the drive was: its deleting may have lost its place by the rename, and
    // is finished here, never kept for the drive's 30 days.
    let bin = to.join(".bin");
    std::thread::spawn(move || {
        for e in fs::read_dir(bin).into_iter().flatten().flatten().filter(|e| purge::is_tombstone(&e.file_name())) {
            purge::remove_aside(e.path());
        }
    });
    #[cfg(test)]
    if CRASH_AFTER_RENAME.lock().unwrap_or_else(|e| e.into_inner()).contains(&store.root) {
        return error(500, "test crash");
    }
    finish_deletes(store);
    send_json(&json!({ "ok": true, "deleted": true }), 200)
}

/// Tests: stores whose next delete stops right after its rename, as a crash would.
#[cfg(test)]
pub(crate) static CRASH_AFTER_RENAME: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Deleted drives' ids (from their tombstone names) with the time in the name.
fn tombstones(store: &Store) -> Vec<(String, i64, PathBuf)> {
    #[cfg(test)]
    crate::store::purge_lock_tests::disk("tombstones");
    let Ok(dir) = fs::read_dir(&store.root) else { return Vec::new() };
    dir.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_string();
            let (id, secs) = name.strip_prefix(DELETED_PREFIX)?.rsplit_once('-')?;
            (id_ok(id)).then_some(())?;
            Some((id.to_string(), secs.parse().ok()?, e.path()))
        })
        .collect()
}

/// Whether drive `id`'s folder is plainly not there. A folder that can't be read (a NAS hiccup)
/// is NOT gone: nothing of it is dropped on that answer.
pub(crate) fn drive_gone(store: &Store, id: &str) -> bool {
    let r = fs::symlink_metadata(store.full(&format!("+{id}")));
    #[cfg(test)]
    let r = if crate::store::purge_lock_tests::disk(&format!("stat {id}")) { Err(io::Error::other("injected: unreadable (NAS hiccup)")) } else { r };
    matches!(r, Err(e) if e.kind() == io::ErrorKind::NotFound)
}

/// What [`finish_deletes`] has to tidy, as read from the disk: deleted drives that are gone
/// (tombstone there, `+<id>` plainly not), and Activity feeds of drives that are not there.
struct Leftovers {
    gone: Vec<String>,
    feeds: Vec<(String, PathBuf)>,
}

/// Card 381 A: lists the tombstones and the feeds and checks each drive folder. Needs no store
/// lock (the hourly run calls it without; a slow NAS held the lock 11.4 s here on 18 Dec).
/// Data review r1 (#1254): a deleted drive stays a tombstone for 30 days, so only a drive with
/// something left to tidy (its feed, or "+<id>/" Bin records) is listed; a drive already tidied
/// never makes the hourly run take the store lock.
fn leftovers(store: &Store) -> Leftovers {
    let stones = tombstones(store);
    let mut gone: Vec<String> = stones.iter().filter(|(id, _, _)| drive_gone(store, id)).map(|(id, _, _)| id.clone()).collect();
    if !gone.is_empty() {
        // Read WITHOUT the store lock, only to decide whether the lock is needed: [`tidy`] reads
        // bin.json again under it. Unreadable = no record work (tidy could not do it either).
        let path = store.meta().join("bin.json");
        let bins = store.try_load_json(&path).unwrap_or_else(|e| {
            eprintln!("shared drive: can't read the Bin records to tidy deleted drives ({e}); tried again next run");
            Map::new()
        });
        gone.retain(|id| {
            let pre = format!("+{id}/");
            crate::drive_activity::has_feed(store, id) || bins.keys().any(|k| k.starts_with(&pre))
        });
    }
    let feeds = crate::drive_activity::orphans(store, &|id| stones.iter().any(|(t, _, _)| t == id));
    Leftovers { gone, feeds }
}

/// The tidy itself, under the store lock: every drive is checked AGAIN (one may be back since the
/// listing): only a drive still plainly gone loses its Activity and its Bin records. bin.json
/// that can't be read is left as it is.
fn tidy(store: &Store, l: Leftovers) -> usize {
    let gone: Vec<String> = l.gone.into_iter().filter(|id| drive_gone(store, id)).collect();
    // Slice 7b-B: a deleted drive's Activity goes with it; a feed with no drive and no tombstone too.
    for id in &gone {
        crate::drive_activity::remove(store, id);
    }
    crate::drive_activity::remove_orphans(store, l.feeds);
    let gone: Vec<String> = gone.iter().map(|id| format!("+{id}/")).collect();
    if gone.is_empty() {
        return 0;
    }
    let path = store.meta().join("bin.json");
    let mut bins = match store.try_load_json(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("shared drive: can't read the Bin records to tidy deleted drives ({e}); tried again next run");
            return 0;
        }
    };
    let before = bins.len();
    bins.retain(|k, _| !gone.iter().any(|g| k.starts_with(g.as_str())));
    let n = before - bins.len();
    if n > 0
        && let Err(e) = store.save_json(&path, &Value::Object(bins))
    {
        eprintln!("shared drive: can't tidy the Bin records of deleted drives: {e}");
        return 0;
    }
    n
}

/// Finishes deletes a crash cut short: the Bin records of a deleted drive go. Caller holds the
/// store lock (startup runs before serving).
pub(crate) fn finish_deletes(store: &Store) -> usize {
    tidy(store, leftovers(store))
}

/// [`finish_deletes`] for the hourly run (card 381 A), which does NOT hold the store lock: the
/// listing and the checks run without it; `lock` (the store lock) is taken only when something
/// is to be tidied, and [`tidy`] checks each drive again under it.
pub(crate) fn finish_deletes_with(store: &Store, lock: &crate::lockstat::TimedMutex) -> usize {
    let l = leftovers(store);
    #[cfg(test)]
    crate::store::purge_lock_tests::disk("listed");
    if l.gone.is_empty() && l.feeds.is_empty() {
        return 0;
    }
    let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
    tidy(store, l)
}

/// The hourly clean-up (after its clock guard passed): tombstones older than 30 days by the time
/// in their NAME (never mtime) are removed. A name dated before `EARLIEST` (a clock at 1970) is
/// never removed by this; it is reported instead.
pub(crate) fn purge_deleted(store: &Store, now_s: i64) -> Vec<(String, String)> {
    let mut failed = Vec::new();
    for (id, secs, path) in tombstones(store) {
        if secs < crate::store::purge::EARLIEST {
            failed.push((format!("deleted drive {id}"), "dated before the clock could be right; kept".into()));
            continue;
        }
        if secs > now_s - crate::store::BIN_DAYS * 86400 {
            continue;
        }
        // A link in its place is removed as a link, never followed (remove_dir_all doesn't follow links).
        let r = match fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => fs::remove_dir_all(&path),
            Ok(_) => fs::remove_file(&path),
            Err(e) => Err(e),
        };
        if let Err(e) = r {
            failed.push((format!("deleted drive {id}"), e.to_string()));
        }
    }
    failed
}
