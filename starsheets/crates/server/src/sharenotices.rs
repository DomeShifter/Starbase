//! Card 355 S2: "Ada shared Budget.xlsx with you" notices (James 14 Dec: when someone is GIVEN
//! access they get a Starbase notice; no email; nothing for a role change, a removal or the owner).
//!
//! - **Stored** in the recipient's own settings file (`spaces::try_update_prefs`: one lock per
//!   person, temp file + rename), key [`KEY`], never in the rebuildable index. One entry per item
//!   per person (adding again replaces it), at most [`CAP`], the oldest dropped.
//! - **Written** by [`update_and_tell`], the one wrapper every sharing route saves through: after
//!   `sharing::update` succeeded, for each person whose role went from nothing to something. A
//!   notice that can't be written is logged and skipped; the share stays saved (as drive notices).
//!   A save with `"quiet": true` (the apps' Undo) writes none.
//! - **Read** ([`list`]): filtered against the reader's access NOW, through that very share, with
//!   the item's current name. Anything the reader can't open through it (removed, Undo, binned,
//!   moved into a shared drive, the notebook gone) is simply left out. When the reader's access or
//!   the item can't be worked out, the notice is left out too (fail closed: never named on a guess).
//! - **Cleared** ([`clear`]): only the named entry, only in the caller's own file.

use axum::body::Body;
use axum::response::Response;
use serde_json::{Value, json};

use crate::auth::{self, User};
use crate::sharing::{self, Access, Item, Role};
use crate::store::Store;
use crate::{error, send_json};

/// The settings key the notices live under.
pub(crate) const KEY: &str = "share_notices";
/// At most this many notices are kept per person; the oldest go first.
pub(crate) const CAP: usize = 50;

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn kind_of(item: Item) -> (&'static str, String) {
    match item {
        Item::File(id) => ("file", id.to_string()),
        Item::Folder(id) => ("folder", id.to_string()),
        Item::Notebook(id) => ("notebook", id.to_string()),
    }
}

/// `sharing::update` plus the notices: the ONE place a share save tells people (file, folder and
/// notebook routes all call this). `by` is the signed-in person saving. Runs under the store lock
/// like `update`, so the before/after reads see no other save in between.
pub fn update_and_tell(store: &Store, item: Item, relpath: &str, body: &Value, you: Role, by: &str) -> Result<Vec<String>, (u16, String)> {
    let before = sharing::get(store, item);
    let skipped = sharing::update(store, item, relpath, body, you)?;
    if body.get("quiet").and_then(Value::as_bool) == Some(true) {
        return Ok(skipped);
    }
    let after = sharing::get(store, item);
    let owner = sharing::owner_of(store, relpath);
    let added: Vec<(String, Role)> = after
        .people
        .iter()
        .filter(|(u, r)| *r > Role::None && *u != owner && *u != by && !u.is_empty())
        .filter(|(u, _)| !before.people.iter().any(|(b, r)| b == u && *r > Role::None))
        .cloned()
        .collect();
    let (kind, key) = kind_of(item);
    for (person, role) in added {
        if let Err(e) = told(store, &person, kind, &key, by, role.name()) {
            eprintln!("share notice: couldn't tell {person} about a share: {e}");
        }
    }
    Ok(skipped)
}

/// Adds one notice to `person`'s own file (replacing an older one for the same item).
pub(crate) fn told(store: &Store, person: &str, kind: &str, key: &str, by: &str, role: &str) -> std::io::Result<()> {
    let entry = json!({ "kind": "shared", "item": kind, "key": key, "by": by, "role": role, "at": now_ms() });
    crate::spaces::try_update_prefs(store, person, |prefs| {
        let list = prefs.entry(KEY).or_insert_with(|| json!([]));
        if !list.is_array() {
            *list = json!([]);
        }
        let a = list.as_array_mut().expect("an array: set just above");
        a.retain(|n| !(n["item"] == kind && n["key"] == key));
        a.push(entry);
        if a.len() > CAP {
            let extra = a.len() - CAP;
            a.drain(..extra);
        }
        Ok(())
    })
}

/// What `me` may see of one stored notice right now: its item's current name and the role the
/// share gives, or None when they can't open it through that share (or it can't be told).
fn shown(store: &Store, me: &str, access: &Access, n: &Value) -> Option<Value> {
    let key = n["key"].as_str().filter(|k| !k.is_empty())?;
    let kind = n["item"].as_str()?;
    // The share itself is the test: a removal, an Undo, a move into a shared drive (its shares
    // end) and the Bin (the id leaves the index) all leave no role here, so the notice goes.
    let (name, role): (String, String) = match kind {
        "file" => {
            let role = access.given_file_role(key);
            let path = access.file_paths.get(key)?;
            if role == Role::None {
                return None;
            }
            (path.rsplit('/').next()?.to_string(), role.name().into())
        }
        "folder" => {
            let path = store.folder_index().get(key)?.clone();
            let role = access.given_folder_role(&path);
            // Card 407: a share on a drive's part of a second copy gives someone outside the drive nothing.
            if role == Role::None || access.unseen_drive(&path).is_some() {
                return None;
            }
            (path.rsplit('/').next()?.to_string(), role.name().into())
        }
        "notebook" => {
            let role = sharing::notebooks_for(store, me).into_iter().find(|(id, _, _)| id == key).map(|(_, _, r)| r)?;
            (crate::notes::shared_notebook_name(store, me, key)?, role.name().into())
        }
        // Card 355 S7: an album is the reader's through the member list only (the link setting
        // shows no notice); the owner's file can't be read = no notice.
        "album" => crate::photos::shared_albums::member_view(store, me, key).map(|(name, role)| (name, role.name().into()))?,
        _ => return None,
    };
    let by = n["by"].as_str().unwrap_or("");
    let by_name = auth::users(store).into_iter().find(|u| u.username == by).map_or_else(|| by.to_string(), |u| u.name);
    Some(json!({ "item": kind, "key": key, "name": name, "by": by_name, "role": role, "at": n["at"].clone() }))
}

/// My unread notices, newest first, each still openable through its share.
pub(crate) fn list(store: &Store, me: &User) -> Value {
    // A read error gives an empty map: nothing is shown (never a guess), nothing is written from it.
    let stored = crate::spaces::prefs_for_display(store, &me.username);
    let Some(all) = stored.get(KEY).and_then(Value::as_array) else { return json!([]) };
    if all.is_empty() {
        return json!([]);
    }
    let access = Access::new(store, true, Some(me));
    let mut out: Vec<Value> = all.iter().filter_map(|n| shown(store, &me.username, &access, n)).collect();
    out.reverse();
    Value::Array(out)
}

/// Clears ONLY the named notice, in the caller's own file.
fn clear(store: &Store, me: &str, kind: &str, key: &str) -> std::io::Result<()> {
    crate::spaces::try_update_prefs(store, me, |prefs| {
        if let Some(a) = prefs.get_mut(KEY).and_then(Value::as_array_mut) {
            a.retain(|n| !(n["item"] == kind && n["key"] == key));
        }
        Ok(())
    })
}

/// `api/share-notices` for the signed-in `me` (runs under the store lock, `blocking`).
pub(crate) fn route(store: &Store, me: &User, m: &str, body: &[u8]) -> Response<Body> {
    match m {
        "GET" => send_json(&json!({ "notices": list(store, me) }), 200),
        "DELETE" => {
            let b: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let kind = b["item"].as_str().filter(|k| matches!(*k, "file" | "folder" | "notebook" | "album"));
            let key = b["key"].as_str().filter(|k| !k.is_empty());
            match kind.zip(key) {
                None => error(400, "Say which notice to clear."),
                Some((kind, key)) => match clear(store, &me.username, kind, key) {
                    Ok(()) => send_json(&json!({ "ok": true }), 200),
                    Err(e) => error(500, &e.to_string()),
                },
            }
        }
        _ => error(405, "Not allowed."),
    }
}

#[cfg(test)]
#[path = "sharenotices_tests.rs"]
mod sharenotices_tests;
