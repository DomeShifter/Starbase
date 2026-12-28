//! Everything the server keeps under a person's username (card 512): the ONE list of it. When an
//! account is removed each kind goes ([`forget`]); a new account gets the name only when none of
//! them is left ([`no_left_overs`]). A new file or table that holds usernames belongs in
//! [`KINDS`]; `kept_by_name_tests.rs` goes red for one that is neither here nor said to be harmless.

use std::io;
use std::path::Path;

use serde_json::{Map, Value};

use crate::store::{Store, whole_change::twice};
use crate::{auth, avatar, commenting, devices, imports, photolink, sharing, spaces, words};

/// One kind of data kept by username.
pub(crate) struct Kind {
    /// Its short name (the log, and the list in the tests).
    pub name: &'static str,
    /// What is there under the name, in words for whoever asked for the account (`None`: nothing).
    /// What can't be read is an error, never "nothing".
    pub left: fn(&Store, &str) -> io::Result<Option<String>>,
    /// Takes it away. The caller holds the store lock and the account is gone already.
    pub forget: fn(&Store, &str) -> io::Result<()>,
}

/// The sign-ins come first: they end even when something after them fails.
pub(crate) const KINDS: &[Kind] = &[
    Kind {
        name: "sign-ins",
        left: |s, u| entries(s, "sessions.json", u, |all| all.values().any(|v| v["user"] == *u)),
        forget: auth::end_all_sessions,
    },
    Kind { name: "desktop apps", left: devices_left, forget: devices::remove_all },
    Kind { name: "shares", left: |s, u| entries(s, "sharing.json", u, |all| sharing::names(s, all, u)), forget: sharing::forget_person },
    Kind { name: "comments", left: |s, u| entries(s, "commenting.json", u, |all| commenting::names(all, u)), forget: commenting::forget_person },
    // These two go to the owner, before the shares here: `spaces::retire_to`.
    Kind { name: "albums", left: |s, u| Ok(at(s, &photolink::albums_file(s, u))), forget: |_, _| Ok(()) },
    Kind { name: "others' albums", left: others_albums, forget: |_, _| Ok(()) },
    Kind { name: "settings", left: |s, u| Ok(if shared_settings(s, u)? { None } else { spaces::settings_left(s, u) }), forget: forget_settings },
    Kind { name: "own words", left: |s, u| Ok(if shared_words(s, u)? { None } else { words::left(s, u)? }), forget: forget_words },
    Kind { name: "picture", left: |s, u| Ok(at(s, &avatar::path(s, u))), forget: |s, u| gone(&avatar::path(s, u)) },
    Kind { name: "names in Photos", left: photolink::names_left, forget: photolink::forget_names },
    Kind { name: "Locked", left: |s, u| entries(s, "locked.json", u, |all| in_map(all, "files", |v| *v == *u)), forget: photolink::release_locked },
    Kind { name: "Keep's Undo", left: |s, u| Ok(at(s, &photolink::undo_file(s, u))), forget: |s, u| gone(&photolink::undo_file(s, u)) },
    Kind { name: "moves", left: |s, u| entries(s, "transfers.json", u, |all| all.values().any(|v| v["who"] == *u)), forget: Store::forget_transfers },
    Kind { name: "batches", left: |s, u| entries(s, "batches.json", u, |all| all.values().any(|v| v["who"] == *u)), forget: Store::forget_batches },
    // Its bytes lie in a folder and the daily clean-up takes them; nobody can go on with it.
    Kind { name: "uploads", left: Store::uploads_left, forget: |_, _| Ok(()) },
    Kind { name: "imports", left: |s, u| entries(s, "imports.json", u, |all| imports::names(all, u)), forget: imports::forget_person },
    // Their folder is moved to the server's owner, with these three lists: `spaces::retire_to`.
    Kind { name: "folder", left: folder_left, forget: |_, _| Ok(()) },
    Kind { name: "file ids", left: |s, u| paths_left(s, "index.json", u), forget: |_, _| Ok(()) },
    Kind { name: "folder ids", left: |s, u| paths_left(s, "folders.json", u), forget: |_, _| Ok(()) },
    Kind { name: "Bin", left: |s, u| entries(s, "bin.json", u, |all| all.keys().any(|k| within(k, u))), forget: |_, _| Ok(()) },
];

/// After `username`'s account is removed: every kind goes, whatever becomes of the others; the
/// first error is returned. `albums_wait`: their albums couldn't be handed over yet. Then what was
/// shared with them, and the server folders they were given (in the settings), stays for the next try:
/// it says which pictures may stay in the albums. The name stays closed until then.
pub(crate) fn forget(store: &Store, username: &str, albums_wait: bool) -> io::Result<()> {
    let mut first = Ok(());
    for kind in KINDS.iter().filter(|k| !(albums_wait && ["shares", "settings"].contains(&k.name))) {
        // Then it is looked at the strict way: `forget` takes a damaged list for an empty one.
        let done = twice(|| (kind.forget)(store, username).and_then(|()| (kind.left)(store, username).map(drop)));
        if let Err(e) = &done {
            eprintln!("account {username:?} removed, but not its {}: {e}", kind.name);
        }
        first = first.and(done);
    }
    first
}

/// What an earlier account of that name left. An error: something couldn't be read.
pub(crate) fn left_overs(store: &Store, username: &str) -> Result<Vec<String>, String> {
    let mut left = Vec::new();
    for kind in KINDS {
        left.extend((kind.left)(store, username).map_err(|e| format!("Nobody can be added now: {}.", e.to_string().trim_end_matches('.')))?);
    }
    Ok(left)
}

/// A new account must not get what an earlier one of that name left behind when its removal
/// couldn't finish. `Err` says what is still there.
pub(crate) fn no_left_overs(store: &Store, username: &str) -> Result<(), String> {
    let left = left_overs(store, username)?;
    if left.is_empty() {
        return Ok(());
    }
    Err(format!(
        "The username {username} can't be used: something with that name is already on the server. Choose another username, or have this moved away first (move it, don't delete it: it may hold somebody's files): {}.",
        left.join(", ")
    ))
}

// ---------------------------------------------------------------- two names, one file

/// What a file in `people/` puts between the username and `.json`: `people/ann.words.json` is
/// ann's dictionary and would be the settings of an account called "ann.words".
pub(crate) const PARTS: &[&str] = &[".words"];

/// A new account's name (existing ones keep working): not one whose files would be another's.
pub(crate) fn new_name(store: &Store, username: &str) -> Result<(), String> {
    if let Some(part) = PARTS.iter().find(|p| username.ends_with(**p)) {
        return Err(format!("A username can't end in \"{part}\". Choose another one."));
    }
    // A damaged dictionary is kept as `ann.words.json.damaged-<day>` (words.rs).
    if username.contains(".words.json") {
        return Err("A username can't have \".words.json\" in it. Choose another one.".into());
    }
    if has_account(store, |u| PARTS.iter().any(|p| u.strip_suffix(p) == Some(username))).map_err(|e| e.to_string())? {
        return Err(format!("The username {username} can't be used on this server. Choose another one."));
    }
    Ok(())
}

pub(crate) fn has_account(store: &Store, is: impl Fn(&str) -> bool) -> io::Result<bool> {
    let all = store.try_load_json(&store.meta().join("users.json"))?;
    Ok(auth::accounts(&all).iter().any(|u| u.get("username").and_then(Value::as_str).is_some_and(&is)))
}

/// `username`'s settings are an existing account's dictionary (both are from before [`new_name`]).
fn shared_settings(store: &Store, username: &str) -> io::Result<bool> {
    let Some(other) = PARTS.iter().find_map(|p| username.strip_suffix(p)) else { return Ok(false) };
    has_account(store, |u| u == other)
}

/// `username`'s dictionary is an existing account's settings.
fn shared_words(store: &Store, username: &str) -> io::Result<bool> {
    has_account(store, |u| u.strip_suffix(".words") == Some(username))
}

fn forget_settings(store: &Store, username: &str) -> io::Result<()> {
    if shared_settings(store, username)? { Ok(()) } else { spaces::forget_settings(store, username) }
}

fn forget_words(store: &Store, username: &str) -> io::Result<()> {
    if shared_words(store, username)? { Ok(()) } else { words::forget(store, username) }
}

// ---------------------------------------------------------------- how each kind is looked at

/// `path` in the settings folder, if anything is there (what can't be looked at counts as there).
pub(crate) fn at(store: &Store, path: &Path) -> Option<String> {
    let nothing = matches!(path.symlink_metadata(), Err(e) if e.kind() == io::ErrorKind::NotFound);
    (!nothing).then(|| format!(".starsheets/{}", path.strip_prefix(store.meta()).unwrap_or(path).display()))
}

/// Removes a file; none there is fine.
pub(crate) fn gone(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// The settings file `name` read whole: missing is empty; empty, damaged or unreadable is an error
/// that names it.
pub(crate) fn whole(store: &Store, name: &str) -> io::Result<Map<String, Value>> {
    let path = store.meta().join(name);
    spaces::try_json_strict(store, &path).map_err(|e| {
        // One with journals beside it is refused as if it couldn't be read: it reads, it is damaged.
        let damaged = || std::fs::read(&path).is_ok_and(|b| serde_json::from_slice::<Map<String, Value>>(&b).is_err());
        if e.kind() != io::ErrorKind::InvalidData && !damaged() {
            return io::Error::new(e.kind(), format!("{name} in the server's settings folder can't be read ({e})"));
        }
        let help = "Put a good copy of this file back, for example from a backup.";
        io::Error::new(io::ErrorKind::InvalidData, format!("{name} in the server's settings folder is empty or damaged. {help}"))
    })
}

fn entries(store: &Store, name: &str, username: &str, any: impl Fn(&Map<String, Value>) -> bool) -> io::Result<Option<String>> {
    Ok(any(&whole(store, name)?).then(|| format!("the entries of {username} in .starsheets/{name}")))
}

fn in_map(all: &Map<String, Value>, group: &str, is: impl Fn(&Value) -> bool) -> bool {
    all.get(group).and_then(Value::as_object).is_some_and(|m| m.values().any(is))
}

fn devices_left(store: &Store, username: &str) -> io::Result<Option<String>> {
    entries(store, "devices.json", username, |all| in_map(all, "devices", |d| d["user"] == *username))
}

fn others_albums(store: &Store, username: &str) -> io::Result<Option<String>> {
    let people: Vec<String> =
        auth::accounts(&whole(store, "users.json")?).iter().map(|u| auth::to_user(u).username).filter(|u| u != username).collect();
    let owners = photolink::albums_naming(store, &people, username)?;
    Ok((!owners.is_empty()).then(|| format!("{username} in the albums of {}", owners.join(", "))))
}

/// A path inside `username`'s folder.
fn within(path: &str, username: &str) -> bool {
    path.strip_prefix(username).is_some_and(|rest| rest.starts_with('/'))
}

/// Ids given to files or folders of theirs: a new one at the same place would take over its shares.
fn paths_left(store: &Store, name: &str, username: &str) -> io::Result<Option<String>> {
    if !store.spaces {
        return Ok(None);
    }
    entries(store, name, username, |all| all.values().any(|p| p.as_str().is_some_and(|p| within(p, username))))
}

/// Their folder with anything in it (an empty one is only what a late request made again).
fn folder_left(store: &Store, username: &str) -> io::Result<Option<String>> {
    if !store.spaces {
        return Ok(None);
    }
    let empty = match std::fs::read_dir(store.full(username)) {
        Ok(mut inside) => inside.next().is_none(),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    };
    Ok((!empty).then(|| format!("the folder {username}")))
}

#[cfg(test)]
#[path = "kept_by_name_tests.rs"]
mod tests;
