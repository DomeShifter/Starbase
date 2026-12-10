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
use crate::store::Store;
use crate::{auth, error, send_json};

pub(crate) const NOT_AVAILABLE: &str = "That shared drive isn't available to you";
const MAX_MEMBERS: usize = 200;
const MAX_NAME: usize = 200;
const RECORD: &str = ".drive.json";

/// A top folder name that belongs to a shared drive (never an account: `+` isn't allowed there).
pub fn is_drive_space(space: &str) -> bool {
    space.starts_with('+')
}

/// A drive id as this server makes them: lowercase hex, 6 to 32 characters.
fn id_ok(id: &str) -> bool {
    (6..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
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
    let bytes = match fs::read(retired_path(store)) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(HashMap::new()),
        Err(_) => return None,
    };
    let map: Map<String, Value> = serde_json::from_slice(&bytes).ok()?;
    map.into_iter().map(|(k, v)| Some((k, v.as_i64()?))).collect()
}

/// Account removal, first step (D13): `username` is retired now. A record that can't be read is
/// never overwritten (its names would be lost): the error stops the removal's later steps.
pub(crate) fn retire_name(store: &Store, username: &str) -> io::Result<()> {
    if username.is_empty() {
        return Ok(());
    }
    let mut all = retired(store).ok_or_else(|| io::Error::other("retired.json can't be read"))?;
    // Never earlier than a time already there (a clock that went back must not shorten it).
    let at = now_ms().max(all.get(username).copied().unwrap_or(0));
    all.insert(username.to_string(), at);
    let map: Map<String, Value> = all.into_iter().map(|(k, v)| (k, json!(v))).collect();
    store.save_json(&retired_path(store), &Value::Object(map))
}

/// The drive's own name (card 303 S2, the place route), None for a drive that isn't there.
pub(crate) fn name_of(store: &Store, id: &str) -> Option<String> {
    load(store, id)?["name"].as_str().map(str::to_string)
}

/// The drive's record when the drive is available: a plain folder (no link) holding a plain,
/// well-formed `.drive.json` for this id.
fn load(store: &Store, id: &str) -> Option<Value> {
    if !id_ok(id) || !store.plain_space(&format!("+{id}")) {
        return None;
    }
    let path = record_path(store, id);
    if !fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let rec: Value = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    (rec["format"] == 1 && rec["id"] == id && rec["name"].is_string() && rec["members"].is_array() && rec["version"].is_u64()).then_some(rec)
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

/// Every available drive I'm a member of: (id, record, my role). Empty while `retired.json`
/// can't be read.
pub(crate) fn mine(store: &Store, me: &str) -> Vec<(String, Value, Role)> {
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

/// Space (`+<id>`) → my access there, for `sharing::Access` (D11).
pub(crate) fn access_roles(store: &Store, me: &str) -> HashMap<String, crate::sharing::Role> {
    mine(store, me).into_iter().map(|(id, _, r)| (format!("+{id}"), r.access())).collect()
}

fn not_available() -> Response<Body> {
    error(404, NOT_AVAILABLE)
}

fn summary(id: &str, rec: &Value, role: Role, retired: &HashMap<String, i64>, owner: &str) -> Value {
    json!({ "id": id, "name": rec["name"], "role": role.name(), "members": members(rec, retired, owner).len() })
}

fn detail(store: &Store, id: &str, rec: &Value, role: Role, retired: &HashMap<String, i64>) -> Value {
    let names: HashMap<String, String> = auth::users(store).into_iter().map(|u| (u.username, u.name)).collect();
    let list: Vec<Value> = members(rec, retired, &crate::sharing::server_owner(store))
        .into_iter()
        .map(|(u, r, _)| json!({ "username": u, "name": names.get(&u).cloned().unwrap_or_else(|| u.clone()), "role": r.name() }))
        .collect();
    json!({ "id": id, "name": rec["name"], "role": role.name(), "members": list, "version": rec["version"] })
}

/// `api/drives…` for a signed-in person `me`. Runs under the store lock (`blocking`).
pub(crate) fn route(store: &Store, me: &str, m: &str, p: &[String], body: &[u8]) -> Response<Body> {
    if !store.spaces || me.is_empty() {
        return not_available();
    }
    let Some(retired) = retired(store) else { return not_available() };
    let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    match (m, p.len()) {
        ("GET", 1) => {
            let owner = crate::sharing::server_owner(store);
            let mut all: Vec<Value> = mine(store, me).iter().map(|(id, rec, r)| summary(id, rec, *r, &retired, &owner)).collect();
            let key = |v: &Value| (v["name"].as_str().unwrap_or("").to_lowercase(), v["id"].as_str().unwrap_or("").to_string());
            all.sort_by_key(key);
            send_json(&json!({ "drives": all }), 200)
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
        ("PUT", 3) if p[2] == "members" => set_members(store, me, &p[1], &b, &retired),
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
    let old: HashMap<String, i64> = members(&rec, retired, &owner).into_iter().map(|(u, _, s)| (u, s)).collect();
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
    match role_in(&rec, retired, &owner, me) {
        Some(role) => send_json(&detail(store, id, &rec, role, retired), 200),
        // I took myself off: the drive is no longer mine to see.
        None => send_json(&json!({ "ok": true }), 200),
    }
}
