//! Everyone's own folder (sign-in on): `STORE/<username>/`, made when the account is, and the
//! one-time move of a server from before (everything at the top) into those folders. Also each
//! person's starred and recently opened items (`.starsheets/people/<username>.json`).
//!
//! The move, once, when the server's owner exists and `.starsheets/layout.json` doesn't say
//! "spaces" yet: a file at the top goes to the folder of whoever it belonged to (its old sharing
//! owner, if that account still exists), anything else to the server owner's folder. A file deeper
//! in a folder that someone else had made keeps that person as an editor, so nobody loses access.
//! Ids, versions and sharing stay as they are; only paths change.

use std::fs;
use std::io;

use serde_json::{Map, Value, json};

use crate::auth::User;
use crate::sharing::{self, Item, Role};
use crate::store::{Store, join, now};

fn layout_path(store: &Store) -> std::path::PathBuf {
    store.meta().join("layout.json")
}

pub fn migrated(store: &Store) -> bool {
    store.load_json(&layout_path(store)).get("layout").and_then(Value::as_str) == Some("spaces")
}

/// Makes `username`'s own folder if it isn't there.
pub fn ensure_space(store: &Store, username: &str) -> io::Result<()> {
    if store.spaces && !username.is_empty() {
        fs::create_dir_all(store.full(username))?;
    }
    Ok(())
}

/// Moves a server from before into people's own folders (see the top of this file). Returns how
/// many things were moved. Safe to call at every start: it does nothing once done.
pub fn migrate(store: &Store) -> io::Result<usize> {
    if !store.spaces || migrated(store) {
        return Ok(0);
    }
    let users = crate::auth::users(store);
    let Some(owner) = users.iter().find(|u| u.owner).map(|u| u.username.clone()) else { return Ok(0) };
    let index = store.synced_index()?;
    store.synced_folders()?;
    let names: Vec<String> = users.iter().map(|u| u.username.clone()).collect();
    // Old per-file owners, before paths change.
    let old_owner: Vec<(String, String, String)> = index
        .iter()
        .filter_map(|(id, path)| sharing::old_owner(store, id).filter(|o| names.contains(o)).map(|o| (id.clone(), path.clone(), o)))
        .collect();
    // A top-level folder already named after a person would be taken for their own folder:
    // those are moved too (into the owner's folder), so first get them out of the way.
    let mut tops: Vec<String> =
        fs::read_dir(&store.root)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    tops.sort();
    let staging = format!(".moving-{}", crate::store::random_hex(4));
    fs::create_dir_all(store.full(&staging))?;
    for name in &tops {
        fs::rename(store.full(name), store.full(&staging).join(name))?;
    }
    for u in &names {
        ensure_space(store, u)?;
    }
    let mut moves: Vec<(String, String)> = Vec::new();
    for name in &tops {
        let from = format!("{staging}/{name}");
        // A file at the top goes home to whoever it belonged to.
        let who = old_owner.iter().find(|(_, p, _)| p == name).map_or(owner.clone(), |(_, _, o)| o.clone());
        let is_dir = store.full(&from).is_dir();
        let target = free_name(store, &who, name, is_dir)?;
        fs::rename(store.full(&from), store.full(&join(&who, &target)))?;
        moves.push((name.clone(), join(&who, &target)));
    }
    // All at once: a later move must not catch a path an earlier one produced.
    rewrite_paths(store, &moves)?;
    let moved = moves.len();
    let _ = fs::remove_dir(store.full(&staging));
    // Bin: the old shared bin goes into the owner's bin.
    let old_bin = store.root.join(".bin");
    if old_bin.is_dir() {
        let new_bin = store.full(&owner).join(".bin");
        fs::create_dir_all(&new_bin)?;
        let mut bins = store.load_json(&store.meta().join("bin.json"));
        for e in fs::read_dir(&old_bin)?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            fs::rename(e.path(), new_bin.join(&name))?;
            if let Some(mut info) = bins.remove(&name) {
                if let Some(o) = info.get("original").and_then(Value::as_str) {
                    info["original"] = json!(join(&owner, o));
                }
                bins.insert(format!("{owner}/{name}"), info);
            }
        }
        store.save_json(&store.meta().join("bin.json"), &Value::Object(bins))?;
        let _ = fs::remove_dir(&old_bin);
    }
    // Files someone else made inside the owner's folders: they keep editing them.
    let index = store.synced_index()?;
    for (id, _, o) in &old_owner {
        if let Some(path) = index.get(id)
            && crate::store::space_of(path) != o
        {
            let mut share = sharing::get(store, Item::File(id));
            if !share.people.iter().any(|(p, _)| p == o) {
                share.people.push((o.clone(), Role::Edit));
                sharing::set(store, Item::File(id), &share)?;
            }
        }
    }
    store.save_json(&layout_path(store), &json!({ "layout": "spaces", "since": now() as i64, "moved": moved }))?;
    Ok(moved)
}

/// After `username`'s account is removed: their folder goes into the server owner's folder as
/// "Removed – <username>" (nothing is lost, and the owner decides what to keep), they are taken
/// off every share, and their stars and recent list go. A new account with the same name then
/// starts empty. Returns where the folder went.
pub fn retire(store: &Store, username: &str) -> io::Result<Option<String>> {
    // Their notebooks come to the server owner first (card 311); if that can't be done, nothing
    // else here happens (the route has already handed them over before removing the account, so
    // this is a second, harmless pass).
    // Shared drives first (card 303 D13): from now on no drive counts a member entry for this
    // name made before now, so a later account with the same name inherits nothing.
    crate::drives::retire_name(store, username)?;
    notes_to_owner(store, username)?;
    sharing::forget_person(store, username)?;
    crate::commenting::forget_person(store, username);
    crate::photos::shared_albums::forget_person(store, username);
    {
        // Under the person's lock, so a save already under way can't bring the file back.
        let path = prefs_path(store, username);
        let lock = person_lock(&path);
        let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = fs::remove_file(&path);
        RETIRED.lock().unwrap_or_else(|e| e.into_inner()).insert(path);
    }
    crate::words::forget(store, username);
    let owner = sharing::server_owner(store);
    if !store.spaces || username.is_empty() || owner.is_empty() || owner == username || !store.full(username).is_dir() {
        return Ok(None);
    }
    // Ids first, so the files and folders keep theirs (versions, and shares they gave, stay).
    store.synced_index()?;
    store.synced_folders()?;
    let name = free_name(store, &owner, &format!("Removed – {username}"), true)?;
    let to = join(&owner, &name);
    fs::rename(store.full(username), store.full(&to))?;
    rewrite_paths(store, &[(username.to_string(), to.clone())])?;
    // Their bin went along inside the folder; the bin list forgets it.
    let bin_index = store.meta().join("bin.json");
    let mut bins = store.load_json(&bin_index);
    let before = bins.len();
    bins.retain(|k, _| !k.starts_with(&format!("{username}/")));
    if bins.len() != before {
        store.save_json(&bin_index, &Value::Object(bins))?;
    }
    Ok(Some(to))
}

/// Hands `username`'s notebooks to the server owner ([`crate::notes::hand_over`]).
pub fn notes_to_owner(store: &Store, username: &str) -> io::Result<()> {
    crate::notes::hand_over(store, username, &sharing::server_owner(store)).map_err(io::Error::other)
}

fn free_name(store: &Store, space: &str, name: &str, is_dir: bool) -> io::Result<String> {
    let (stem, ext) = if is_dir { (name.to_string(), String::new()) } else { split_ext(name) };
    for n in 1..10000 {
        let candidate = if n == 1 { name.to_string() } else { format!("{stem} ({n}){ext}") };
        if !store.full(space).join(&candidate).exists() {
            return Ok(candidate);
        }
    }
    Err(io::Error::other("no free name"))
}

fn split_ext(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

/// For every (top name, new path): points the ids at that name (and below) to the new path (and
/// below), in the file and folder indexes, in one pass.
fn rewrite_paths(store: &Store, moves: &[(String, String)]) -> io::Result<()> {
    for file in ["index.json", "folders.json"] {
        let path = store.meta().join(file);
        let mut ids = store.load_json(&path);
        for v in ids.values_mut() {
            let Some(p) = v.as_str() else { continue };
            let (top, tail) = p.split_once('/').map_or((p, None), |(t, r)| (t, Some(r)));
            if let Some((_, new)) = moves.iter().find(|(old, _)| old == top) {
                *v = json!(tail.map_or(new.clone(), |t| format!("{new}/{t}")));
            }
        }
        store.save_json(&path, &Value::Object(ids))?;
    }
    Ok(())
}

// ---------------------------------------------------------------- who changed what last

fn changed_path(store: &Store) -> std::path::PathBuf {
    store.meta().join("changed.json")
}

/// Notes that `username` saved a change to `file` just now (for Details: "Modified … by …").
/// One journal line per change (card 276: it read, parsed and rewrote the whole file, 3 MB in a
/// big library, on every upload); the whole file is written only when the journal has grown.
/// Who changed a file decides nobody's access, so the kept permission views stay valid.
/// Held by every write of changed.json (lines and whole) and by [`Store::fold_journals`].
pub(crate) static CHANGED_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn note_changed(store: &Store, file: &str, username: &str) -> io::Result<()> {
    // Callers need not hold the store lock: a whole write must not drop a line added meanwhile.
    let _g = CHANGED_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = changed_path(store);
    if store.append_json(&path, file, &json!({ "by": username, "at": now() as i64 }))? {
        store.save_json_unrelated(&path, &Value::Object(store.load_json(&path)))?;
    }
    Ok(())
}

/// Who last changed `file` (username) and when (Unix seconds), where known.
pub fn last_change(store: &Store, file: &str) -> Option<(String, i64)> {
    let all = store.load_json(&changed_path(store));
    let v = all.get(file)?;
    Some((v.get("by")?.as_str()?.to_string(), v.get("at").and_then(Value::as_i64).unwrap_or(0)))
}

/// Who last changed each file (file id → username), where known.
pub fn changed_by(store: &Store) -> Map<String, Value> {
    store.load_json(&changed_path(store)).into_iter().filter_map(|(k, v)| Some((k, v.get("by")?.clone()))).collect()
}

// ---------------------------------------------------------------- starred and recent

fn prefs_path(store: &Store, username: &str) -> std::path::PathBuf {
    store.meta().join("people").join(format!("{username}.json"))
}

/// The person's map FOR SHOWING ONLY: a read error gives an empty map. Never let its result
/// reach a write (card 142 slice 0 review round 2: a blip here once fed the Folders lists that
/// were then saved); a change reads inside [`update_prefs`], a check that must not guess uses
/// [`try_prefs`].
pub(crate) fn prefs_for_display(store: &Store, username: &str) -> Map<String, Value> {
    store.load_json(&prefs_path(store, username))
}

/// The person's map, or the read error (only "missing" is empty).
pub(crate) fn try_prefs(store: &Store, username: &str) -> io::Result<Map<String, Value>> {
    store.try_load_json(&prefs_path(store, username))
}

/// The person's map for a read whose answer a browser acts on (settings, card 142 slice 1): as
/// [`try_prefs`], and also an error when the file reads back empty (a save never leaves it so) or
/// is not a JSON object, after one more try. Never an empty map for a file that has content.
pub(crate) fn try_prefs_strict(store: &Store, username: &str) -> io::Result<Map<String, Value>> {
    // Named on its own line: the allow-list test below matches this exact read-only line.
    let read_only = prefs_path(store, username);
    try_json_strict(store, &read_only)
}

/// Any map file read as [`try_prefs_strict`] reads the person's map (card 177 tri-state): Ok(map),
/// Ok(empty) only when the file is missing, Err for a read error, an empty read or damage.
pub(crate) fn try_json_strict(store: &Store, read_only: &std::path::Path) -> io::Result<Map<String, Value>> {
    let (mut p, mut bytes) = store.try_load_json_with_bytes(read_only)?;
    if empty_read(read_only, &bytes) || damaged(&bytes) {
        (p, bytes) = store.try_load_json_with_bytes(read_only)?;
    }
    if empty_read(read_only, &bytes) || damaged(&bytes) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the settings file is empty or damaged"));
    }
    Ok(p)
}

/// [`starred`] for a check that must not guess (card 319 v3 S4, review r885 M1): a read error is
/// Err, never "no stars".
pub(crate) fn try_starred(store: &Store, user: &User) -> io::Result<Vec<String>> {
    let p = try_prefs_strict(store, &user.username)?;
    match p.get("starred") {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => Ok(a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()),
        Some(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "the starred list is damaged")),
    }
}

/// An existing file read as 0 bytes: a save never leaves it so, so the READ went wrong.
fn empty_read(path: &std::path::Path, bytes: &[u8]) -> bool {
    bytes.is_empty() && fs::symlink_metadata(path).is_ok()
}

/// Content that is not one JSON object (damaged by hand or a disk fault).
fn damaged(bytes: &[u8]) -> bool {
    !bytes.is_empty() && !matches!(serde_json::from_slice::<Value>(bytes), Ok(Value::Object(_)))
}

/// Person files whose account was removed ([`retire`]): no late save may bring one back.
static RETIRED: std::sync::Mutex<std::collections::BTreeSet<std::path::PathBuf>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// One lock per person's file (keyed by its path, so separate stores never share one).
fn person_lock(path: &std::path::Path) -> std::sync::Arc<std::sync::Mutex<()>> {
    static LOCKS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, std::sync::Arc<std::sync::Mutex<()>>>>> =
        std::sync::LazyLock::new(Default::default);
    LOCKS.lock().unwrap_or_else(|e| e.into_inner()).entry(path.to_path_buf()).or_default().clone()
}

/// THE one place a person's file (`people/<username>.json`: stars, folder colours, recent,
/// mentions, the colour scheme, external-content choices) is changed (card 142 slice 0). It takes
/// that person's lock, reads the file fresh, lets `change` edit it, and writes it back whole
/// through [`Store::save_json`] (temp file, flushed, then renamed over). Two saves at once (a star
/// and a folder colour) therefore both survive; before, each read the file, changed its part and
/// wrote everything back, so the slower one silently undid the other. Nothing else may write the
/// file (`only_update_prefs_writes_the_persons_file` checks the source).
pub(crate) fn update_prefs<R>(store: &Store, username: &str, change: impl FnOnce(&mut Map<String, Value>) -> R) -> io::Result<R> {
    try_update_prefs(store, username, |p| Ok(change(p)))
}

/// [`update_prefs`] for a change that may fail: on `Err` nothing is written. A change that
/// leaves the map as it was writes nothing either.
pub(crate) fn try_update_prefs<R>(store: &Store, username: &str, change: impl FnOnce(&mut Map<String, Value>) -> io::Result<R>) -> io::Result<R> {
    let path = prefs_path(store, username);
    let lock = person_lock(&path);
    let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
    // A late save for an account removed since (a file opened just before): nothing comes back.
    if RETIRED.lock().unwrap_or_else(|e| e.into_inner()).contains(&path) {
        if !crate::auth::users(store).iter().any(|u| u.username == username) {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("{username}'s account was removed; nothing saved")));
        }
        // A new account with the same name: it starts from an empty file.
        RETIRED.lock().unwrap_or_else(|e| e.into_inner()).remove(&path);
    }
    // Only "missing" means empty. Any other read error (a network share blip, EIO) stops here,
    // before `change` runs, so the change is never applied to an empty map and saved over the
    // stars and colours (card 142 slice 0 review, blocker 1). The map `change` edits comes from
    // the SAME read that is checked below (review round 3: a separate later read that came back
    // short was turned into an empty map by the store and saved over everything). It goes
    // through the store, so its generation, journal replay and `.tmp` recovery all still apply.
    let load = || store.try_load_json_with_bytes(&path);
    let empty_read = |bytes: &[u8]| empty_read(&path, bytes);
    let (mut p, mut bytes) = load()?;
    if empty_read(&bytes) || damaged(&bytes) {
        // A short or empty read with no error (a share hiccup) looks damaged too: read once more.
        (p, bytes) = load()?;
    }
    if empty_read(&bytes) {
        return Err(io::Error::other(format!("Couldn't read {username}'s settings just now; nothing changed. Try again.")));
    }
    let set_aside = damaged(&bytes);
    if set_aside {
        // Damaged (by hand or a disk fault; a save never leaves it so): kept aside, never lost.
        // Each damaged copy gets its own name, so an earlier one is never overwritten.
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let mut bad = std::path::PathBuf::from(format!("{}.bad-{stamp}", path.display()));
        let mut n = 1;
        while fs::symlink_metadata(&bad).is_ok() {
            n += 1;
            bad = std::path::PathBuf::from(format!("{}.bad-{stamp}-{n}", path.display()));
        }
        eprintln!("{} is damaged: kept as {} and started again.", path.display(), bad.display());
        fs::rename(&path, &bad)?;
        // The store reads a damaged file with nothing beside it as empty: start from that.
        p = Map::new();
    }
    let before = p.clone();
    let out = change(&mut p)?;
    if p != before {
        fs::create_dir_all(store.meta().join("people"))?;
        // A damaged file set aside may have held mount/library keys: that save always counts.
        if !set_aside && only_view_keys_changed(&before, &p) {
            // Card 334: opening a file, a star, a colour... decide nobody's view, so every
            // person's kept permission view stays (before, each one was thrown away).
            store.save_json_unrelated(&path, &Value::Object(p))?;
        } else {
            store.save_json(&path, &Value::Object(p))?;
        }
    }
    Ok(out)
}

/// Keys of a person's file that only change how things LOOK to that person, never who may see
/// what (card 334). Anything else (the mount key, the chosen library folders, any key added later)
/// still moves the permission count, so a new key is safe by default.
const VIEW_ONLY_KEYS: [&str; 6] = ["opened", "mentions", "starred", "colours", "external", "drive_notices"];

/// Whether every key that differs between `a` and `b` is in [`VIEW_ONLY_KEYS`].
fn only_view_keys_changed(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    a.keys().chain(b.keys()).filter(|k| a.get(*k) != b.get(*k)).all(|k| VIEW_ONLY_KEYS.contains(&k.as_str()))
}

/// Tests: puts a whole map in place, through [`update_prefs`].
#[cfg(test)]
pub(crate) fn replace_prefs(store: &Store, username: &str, p: &Map<String, Value>) -> io::Result<()> {
    update_prefs(store, username, |now| *now = p.clone())
}

/// A list inside the person's map, as strings.
fn strings(p: &Map<String, Value>, key: &str) -> Vec<String> {
    p.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// An object inside the person's map (empty when missing).
fn object(p: &Map<String, Value>, key: &str) -> Map<String, Value> {
    p.get(key).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Starred items as "f:<file id>" / "d:<folder id>".
pub fn starred(store: &Store, user: &User) -> Vec<String> {
    strings(&prefs_for_display(store, &user.username), "starred")
}

pub fn set_star(store: &Store, user: &User, item: &str, on: bool) -> io::Result<()> {
    update_prefs(store, &user.username, |p| {
        let mut list = strings(p, "starred");
        list.retain(|i| i != item);
        if on {
            list.insert(0, item.to_string());
        }
        p.insert("starred".into(), json!(list));
    })
}

// ---------------------------------------------------------------- settings that follow you

/// Milliseconds since 1970 on the server's clock: the time a setting is stamped with.
pub(crate) fn now_millis() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Why a settings read or save did not happen, and so which answer the route gives.
#[derive(Debug, PartialEq)]
pub enum SettingsError {
    /// The request was wrong (unknown name, bad value, too large): 400. Nothing saved.
    Refused(String),
    /// What is saved could not be read or is damaged: 503. Nothing saved, nothing guessed.
    Unreadable(String),
}

impl SettingsError {
    pub fn message(&self) -> &str {
        match self {
            SettingsError::Refused(m) | SettingsError::Unreadable(m) => m,
        }
    }
}

/// The `settings` object inside a person's map. Missing = none chosen yet. Anything that is not
/// an object (hand-edited, a disk fault) is an error: it is never treated as empty, which would
/// let a browser think nothing was chosen and fill the account from its own copy.
fn settings_area(p: &Map<String, Value>) -> Result<Map<String, Value>, SettingsError> {
    match p.get("settings") {
        None => Ok(Map::new()),
        Some(Value::Object(o)) => Ok(o.clone()),
        Some(_) => Err(SettingsError::Unreadable("Your saved settings are damaged; nothing changed.".into())),
    }
}

/// The colour scheme chosen before settings had their own area (card 121's `appearance`) is read
/// as `scheme` from the start of time (`t` 0), so any later choice wins. It is never written back.
fn with_legacy(p: &Map<String, Value>, mut shown: Map<String, Value>) -> Map<String, Value> {
    if !shown.contains_key("scheme")
        && let Some(word) = p.get("appearance").and_then(Value::as_str)
        && starbase_design::settings::check("scheme", &json!(word)).is_ok()
    {
        shown.insert("scheme".into(), json!({ "v": word, "t": 0 }));
    }
    shown
}

/// The person's settings, `{name: {"v", "t"}}`, read strictly: a read error, an empty or damaged
/// file, or a damaged entry is an error, never an empty answer (an empty answer means "nothing
/// chosen", and the browser may act on it).
pub fn settings(store: &Store, user: &User) -> Result<Map<String, Value>, SettingsError> {
    let p = try_prefs_strict(store, &user.username)
        .map_err(|e| SettingsError::Unreadable(format!("Couldn't read your settings just now ({e}). Try again.")))?;
    let area = settings_area(&p)?;
    let shown = starbase_design::settings::shown(&area).map_err(SettingsError::Unreadable)?;
    Ok(with_legacy(&p, shown))
}

/// Saves `changes` (`{name: {"v": value, "t": millis?}}`) to the person's own settings at server
/// time `now` and returns them all, merged. All or nothing: one refused change saves none.
pub fn change_settings(store: &Store, user: &User, changes: &Value, now: u64) -> Result<Map<String, Value>, SettingsError> {
    let mut why = None;
    let out = try_update_prefs(store, &user.username, |p| {
        let fail = |e: SettingsError, why: &mut Option<SettingsError>| {
            let m = e.message().to_string();
            *why = Some(e);
            io::Error::other(m)
        };
        let mut area = settings_area(p).map_err(|e| fail(e, &mut why))?;
        // A damaged entry anywhere stops the save: nothing is written over or beside it.
        starbase_design::settings::shown(&area).map_err(|e| fail(SettingsError::Unreadable(e), &mut why))?;
        starbase_design::settings::merge(&mut area, changes, now).map_err(|e| fail(SettingsError::Refused(e), &mut why))?;
        // An empty area is left out, so a save that changes nothing writes nothing.
        if !area.is_empty() || p.contains_key("settings") {
            p.insert("settings".into(), Value::Object(area.clone()));
        }
        Ok(with_legacy(p, starbase_design::settings::shown(&area).map_err(|e| fail(SettingsError::Unreadable(e), &mut why))?))
    });
    match out {
        Ok(m) => Ok(m),
        Err(e) => Err(why.unwrap_or_else(|| SettingsError::Unreadable(format!("Couldn't save your settings just now ({e}). Try again.")))),
    }
}

/// The colour scheme `user` picked in Settings > Appearance ("system", "light" or "dark"; card 121):
/// the account's `scheme` setting (or the older `appearance` choice). `None`: never picked, reset,
/// or unreadable just now.
pub fn appearance(store: &Store, user: &User) -> Option<String> {
    settings(store, user).ok()?.get("scheme")?.get("v")?.as_str().map(str::to_string)
}

/// Saves the colour scheme choice as the account's `scheme` setting. Only the three known words.
pub fn set_appearance(store: &Store, user: &User, scheme: &str) -> Result<(), String> {
    if !matches!(scheme, "system" | "light" | "dark") {
        return Err("Pick system, light or dark.".into());
    }
    change_settings(store, user, &json!({ "scheme": { "v": scheme } }), now_millis()).map(|_| ()).map_err(|e| e.message().to_string())
}

/// Folder colours `user` picked (folder id → "#RRGGBB"). Personal, as in Drive: they only change
/// how the folders look to that person.
pub fn colours(store: &Store, user: &User) -> Map<String, Value> {
    prefs_for_display(store, &user.username).get("colours").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Sets (or with "" clears) a folder's colour for `user`. Only "#RRGGBB" is kept.
pub fn set_colour(store: &Store, user: &User, folder: &str, colour: &str) -> io::Result<()> {
    let ok = colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| c.is_ascii_hexdigit());
    update_prefs(store, &user.username, |p| {
        let mut all = object(p, "colours");
        if ok {
            all.insert(folder.to_string(), json!(colour.to_uppercase()));
        } else {
            all.remove(folder);
        }
        p.insert("colours".into(), Value::Object(all));
    })
}

/// When `user` last opened each file (file id → Unix seconds), newest kept to 100.
pub fn opened(store: &Store, user: &User) -> Map<String, Value> {
    prefs_for_display(store, &user.username).get("opened").and_then(Value::as_object).cloned().unwrap_or_default()
}

pub fn note_opened(store: &Store, user: &User, file: &str) -> io::Result<()> {
    update_prefs(store, &user.username, |p| {
        // Opening a file clears its "mentioned you" marker.
        if let Some(m) = p.get_mut("mentions").and_then(Value::as_object_mut) {
            m.remove(file);
        }
        let mut list: Vec<(String, i64)> =
            object(p, "opened").into_iter().filter_map(|(k, v)| Some((k, v.as_i64()?))).filter(|(k, _)| k != file).collect();
        list.push((file.to_string(), now() as i64));
        list.sort_by_key(|(_, t)| -t);
        list.truncate(100);
        p.insert("opened".into(), Value::Object(list.into_iter().map(|(k, t)| (k, json!(t))).collect()));
    })
}

/// Files where someone mentioned `user` in a comment and they haven't opened it since
/// (file id -> `{by, at}`): the "mentioned you" marker in the file list.
pub fn mentions(store: &Store, user: &User) -> Map<String, Value> {
    prefs_for_display(store, &user.username).get("mentions").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// The most mentions kept per person (oldest dropped first).
const MAX_MENTIONS: usize = 200;

/// Records that `by` mentioned `username` in a comment on `file`.
pub fn note_mention(store: &Store, username: &str, file: &str, by: &str) -> io::Result<()> {
    update_prefs(store, username, |p| {
        let mut m = object(p, "mentions");
        m.insert(file.to_string(), json!({ "by": by, "at": now() as i64 }));
        while m.len() > MAX_MENTIONS {
            let Some(oldest) = m.iter().min_by_key(|(_, v)| v["at"].as_i64().unwrap_or(0)).map(|(k, _)| k.clone()) else { break };
            m.remove(&oldest);
        }
        p.insert("mentions".into(), Value::Object(m));
    })
}

// ---------------------------------------------------------------- external content

/// The most files whose external-content choice is kept per person (oldest dropped first).
const MAX_EXTERNAL: usize = 2000;

/// Whether `user` lets formulas in `file` fetch from the web (IMAGE pictures), as in Excel and
/// Google Sheets: a choice they made ("Allow" in the bar, or a file marked blocked when it came
/// from outside) wins; otherwise only their own files are allowed (`own`: in their own folder
/// and last changed by them). docs/privacy.md, "External content".
pub fn external_allowed(store: &Store, user: &User, file: &str, own: bool) -> bool {
    match prefs_for_display(store, &user.username).get("external").and_then(|m| m.get(file)).and_then(Value::as_bool) {
        Some(choice) => choice,
        None => own,
    }
}

/// Remembers `user`'s choice for `file` (true: allowed; false: blocked until they allow it).
pub fn set_external(store: &Store, user: &User, file: &str, allowed: bool) -> io::Result<()> {
    update_prefs(store, &user.username, |p| {
        let mut all = object(p, "external");
        all.remove(file);
        while all.len() >= MAX_EXTERNAL {
            let Some(first) = all.keys().next().cloned() else { break };
            all.remove(&first);
        }
        all.insert(file.to_string(), json!(allowed));
        p.insert("external".into(), Value::Object(all));
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth;

    fn store() -> Store {
        let dir = std::env::temp_dir().join(format!("starsheets-spaces-{}", crate::store::random_hex(6)));
        fs::create_dir_all(&dir).unwrap();
        Store { root: dir, keep: 2, spaces: true }
    }

    #[test]
    fn a_server_from_before_moves_into_peoples_folders() {
        let s = store();
        let r = &s.root;
        fs::create_dir_all(r.join("Work/Deep")).unwrap();
        fs::create_dir_all(r.join("ann")).unwrap(); // a folder that happens to share a name
        fs::write(r.join("Budget.xlsx"), "b").unwrap();
        fs::write(r.join("Anns.xlsx"), "a").unwrap();
        fs::write(r.join("Work/Deep/Plan.xlsx"), "p").unwrap();
        fs::write(r.join("ann/Thing.xlsx"), "t").unwrap();
        fs::create_dir_all(r.join(".bin")).unwrap();
        fs::write(r.join(".bin/Old.xlsx"), "o").unwrap();
        s.save_json(&s.meta().join("bin.json"), &json!({"Old.xlsx": {"original": "Old.xlsx", "deleted": now() as i64}})).unwrap();
        let index = s.synced_index().unwrap();
        let id = |p: &str| index.iter().find(|(_, v)| *v == p).unwrap().0.clone();
        let (budget, anns, plan) = (id("Budget.xlsx"), id("Anns.xlsx"), id("Work/Deep/Plan.xlsx"));
        auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
        auth::add(&s, "ann", "Ann", "annpassword").unwrap();
        // Before: per-file owners (Ann made two of them).
        s.save_json(
            &s.meta().join("sharing.json"),
            &json!({"files": {
                anns.clone(): {"owner": "ann", "people": [], "link": "none"},
                plan.clone(): {"owner": "ann", "people": [], "link": "none"},
            }}),
        )
        .unwrap();
        assert_eq!(migrate(&s).unwrap(), 4, "Budget, Anns, Work, ann");
        assert_eq!(migrate(&s).unwrap(), 0, "only once");
        let index = s.synced_index().unwrap();
        assert_eq!(index[&budget], "boss/Budget.xlsx");
        assert_eq!(index[&anns], "ann/Anns.xlsx", "a top file goes home to whoever made it");
        assert_eq!(index[&plan], "boss/Work/Deep/Plan.xlsx");
        assert!(r.join("boss/ann/Thing.xlsx").is_file(), "a folder named like a person isn't mistaken for theirs");
        assert!(r.join("boss/.bin/Old.xlsx").is_file());
        assert!(s.load_json(&s.meta().join("bin.json")).contains_key("boss/Old.xlsx"));
        // Ann still edits the file she made inside Boss's folder.
        let ann = auth::users(&s).into_iter().find(|u| u.username == "ann").unwrap();
        assert_eq!(sharing::file_role(&s, true, Some(&ann), &plan), Role::Edit);
        assert_eq!(sharing::file_role(&s, true, Some(&ann), &anns), Role::Owner);
        assert_eq!(sharing::file_role(&s, true, Some(&ann), &budget), Role::None);
        let _ = fs::remove_dir_all(&s.root);
    }

    /// The Drive's "Sharing" view: each person gets only their own active shares, with who has
    /// them; the server's owner (who sees every file) gets no one else's.
    #[test]
    fn my_shares_are_only_mine_and_only_while_shared() {
        let s = store();
        let boss = auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
        let ann = auth::add(&s, "ann", "Ann", "annpassword").unwrap();
        let bob = auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
        migrate(&s).unwrap();
        fs::create_dir_all(s.root.join("ann/Team")).unwrap();
        for f in ["ann/Team/Plan.xlsx", "ann/Linked.xlsx", "ann/Public.xlsx", "ann/Private.xlsx", "boss/Q1.xlsx"] {
            fs::write(s.root.join(f), "x").unwrap();
        }
        let index = s.synced_index().unwrap();
        let id = |p: &str| index.iter().find(|(_, v)| *v == p).unwrap().0.clone();
        let (plan, linked, public, private, q1) =
            (id("ann/Team/Plan.xlsx"), id("ann/Linked.xlsx"), id("ann/Public.xlsx"), id("ann/Private.xlsx"), id("boss/Q1.xlsx"));
        let team = s.synced_folders().unwrap().iter().find(|(_, p)| *p == "ann/Team").unwrap().0.clone();
        sharing::update(&s, Item::File(&plan), "ann/Team/Plan.xlsx", &json!({"people": {"bob": "edit", "boss": "view"}}), sharing::Role::Owner)
            .unwrap();
        sharing::update(&s, Item::File(&linked), "ann/Linked.xlsx", &json!({"link": "comment"}), sharing::Role::Owner).unwrap();
        sharing::update(&s, Item::File(&public), "ann/Public.xlsx", &json!({"public": {"on": true}}), sharing::Role::Owner).unwrap();
        sharing::update(&s, Item::Folder(&team), "ann/Team", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
        sharing::update(&s, Item::File(&q1), "boss/Q1.xlsx", &json!({"people": {"ann": "edit"}}), sharing::Role::Owner).unwrap();
        let live = crate::publiclink::live_files(&s);
        assert_eq!(live.len(), 1, "one public link");
        let of = |u: &auth::User, f: &str| sharing::Access::new(&s, true, Some(u)).my_file_share(f, live.contains(f));

        // Every kind of share, as its owner sees it (new shares carry the day they were made, card 237).
        let d = "T"; // every recorded moment is checked to be recent, then shown as "T"
        let stamped = |v: Option<serde_json::Value>| {
            fn walk(v: &mut serde_json::Value) {
                match v {
                    serde_json::Value::Object(m) => {
                        for (k, x) in m.iter_mut() {
                            if k == "since" || k == "link_since" {
                                assert!((crate::store::now() - x.as_f64().expect("seconds")).abs() < 60.0, "{x}");
                                *x = json!("T");
                            } else {
                                walk(x);
                            }
                        }
                    }
                    serde_json::Value::Array(a) => a.iter_mut().for_each(walk),
                    _ => {}
                }
            }
            v.map(|mut v| {
                walk(&mut v);
                v
            })
        };
        assert_eq!(
            stamped(of(&ann, &plan)),
            Some(
                json!({"people": [{"username": "bob", "role": "edit", "since": d}, {"username": "boss", "role": "view", "since": d}], "link": "none", "public": false})
            )
        );
        assert_eq!(stamped(of(&ann, &linked)), Some(json!({"people": [], "link": "comment", "public": false, "link_since": d})));
        assert_eq!(of(&ann, &public), Some(json!({"people": [], "link": "none", "public": true})));
        assert_eq!(of(&ann, &private), None, "not shared");
        assert_eq!(of(&ann, &q1), None, "shared WITH me is not my share");
        let folder = |u: &auth::User, p: &str| sharing::Access::new(&s, true, Some(u)).my_folder_share(p);
        assert_eq!(
            stamped(folder(&ann, "ann/Team")),
            Some(json!({"people": [{"username": "bob", "role": "view", "since": d}], "link": "none", "public": false}))
        );
        assert_eq!(folder(&ann, "ann"), None);

        // Nobody else gets them: not the person it's shared with, not the server's owner.
        for other in [&bob, &boss] {
            for f in [&plan, &linked, &public, &private] {
                assert_eq!(of(other, f), None, "{} must not see ann's share", other.username);
            }
            assert_eq!(folder(other, "ann/Team"), None);
        }
        assert!(of(&boss, &q1).is_some(), "the owner's own share shows for them");

        // A link that has run out isn't an active share.
        sharing::update(&s, Item::File(&public), "ann/Public.xlsx", &json!({"public": {"on": true, "expires": "2001-01-31"}}), sharing::Role::Owner)
            .unwrap();
        assert!(crate::publiclink::live_files(&s).is_empty());

        // Stop sharing (what the view's "Stop sharing" sends): everything off, the file stays.
        let stop = json!({"people": {"bob": "remove", "boss": "remove"}, "link": "none", "public": {"on": false}});
        sharing::update(&s, Item::File(&plan), "ann/Team/Plan.xlsx", &stop, sharing::Role::Owner).unwrap();
        assert_eq!(of(&ann, &plan), None);
        assert!(s.root.join("ann/Team/Plan.xlsx").is_file());
        assert_eq!(sharing::file_role(&s, true, Some(&bob), &plan), Role::View, "the folder's own share still applies");
        let _ = fs::remove_dir_all(&s.root);
    }

    #[test]
    fn a_removed_account_leaves_nothing_to_a_new_one_of_the_same_name() {
        let s = store();
        auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
        auth::add(&s, "ann", "Ann", "annpassword").unwrap();
        let bob = auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
        migrate(&s).unwrap();
        fs::create_dir_all(s.root.join("ann/Team")).unwrap();
        fs::write(s.root.join("ann/Team/Plan.xlsx"), "p").unwrap();
        fs::create_dir_all(s.root.join("boss/Shared")).unwrap();
        fs::write(s.root.join("boss/Shared/Q1.xlsx"), "q").unwrap();
        fs::create_dir_all(s.root.join("boss/Removed – bob")).unwrap(); // the name is taken
        let index = s.synced_index().unwrap();
        let id = |p: &str| index.iter().find(|(_, v)| *v == p).unwrap().0.clone();
        let (plan, q1) = (id("ann/Team/Plan.xlsx"), id("boss/Shared/Q1.xlsx"));
        let folders = s.synced_folders().unwrap();
        let shared = folders.iter().find(|(_, p)| *p == "boss/Shared").unwrap().0.clone();
        sharing::update(&s, Item::File(&q1), "boss/Shared/Q1.xlsx", &json!({"people": {"bob": "edit", "ann": "view"}}), sharing::Role::Owner)
            .unwrap();
        sharing::update(&s, Item::Folder(&shared), "boss/Shared", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
        set_star(&s, &bob, "f:x", true).unwrap();

        auth::remove(&s, "bob").unwrap();
        assert_eq!(retire(&s, "bob").unwrap().as_deref(), Some("boss/Removed – bob (2)"), "a free name");
        assert!(sharing::get(&s, Item::File(&q1)).people == vec![("ann".to_string(), Role::View)], "taken off shares, others kept");
        assert!(sharing::get(&s, Item::Folder(&shared)).people.is_empty());
        let bob2 = auth::add(&s, "bob", "New Bob", "bobpassword2").unwrap();
        assert_eq!(sharing::file_role(&s, true, Some(&bob2), &q1), Role::None, "a new bob gets nothing of the old one's");
        assert!(starred(&s, &bob2).is_empty());

        auth::remove(&s, "ann").unwrap();
        assert_eq!(retire(&s, "ann").unwrap().as_deref(), Some("boss/Removed – ann"));
        assert!(!s.root.join("ann").exists() && s.root.join("boss/Removed – ann/Team/Plan.xlsx").is_file());
        assert_eq!(s.synced_index().unwrap()[&plan], "boss/Removed – ann/Team/Plan.xlsx", "the id goes with it");
        let ann2 = auth::add(&s, "ann", "New Ann", "annpassword2").unwrap();
        ensure_space(&s, "ann").unwrap();
        assert_eq!(sharing::file_role(&s, true, Some(&ann2), &plan), Role::None);
        // A second removal of the same name gets its own folder.
        fs::write(s.root.join("ann/New.xlsx"), "n").unwrap();
        auth::remove(&s, "ann").unwrap();
        assert_eq!(retire(&s, "ann").unwrap().as_deref(), Some("boss/Removed – ann (2)"));
        let _ = fs::remove_dir_all(&s.root);
    }

    #[test]
    fn folder_sharing_covers_whats_inside() {
        let s = store();
        let boss = auth::add(&s, "boss", "Boss", "bosspassword").unwrap();
        let ann = auth::add(&s, "ann", "Ann", "annpassword").unwrap();
        let bob = auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
        migrate(&s).unwrap();
        fs::create_dir_all(s.root.join("ann/Team/Sub")).unwrap();
        fs::write(s.root.join("ann/Team/Sub/Q1.xlsx"), "q").unwrap();
        fs::write(s.root.join("ann/Private.xlsx"), "p").unwrap();
        let index = s.synced_index().unwrap();
        let id = |p: &str| index.iter().find(|(_, v)| *v == p).unwrap().0.clone();
        let (q1, private) = (id("ann/Team/Sub/Q1.xlsx"), id("ann/Private.xlsx"));
        let team = s.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Team").unwrap().0;
        assert_eq!(sharing::file_role(&s, true, Some(&bob), &q1), Role::None);
        sharing::update(&s, Item::Folder(&team), "ann/Team", &json!({"people": {"bob": "edit"}}), sharing::Role::Owner).unwrap();
        let a = sharing::Access::new(&s, true, Some(&bob));
        assert_eq!(a.file_role(&q1), Role::Edit, "inside a shared folder");
        assert_eq!(a.folder_role("ann/Team/Sub"), Role::Edit);
        assert_eq!(a.file_role(&private), Role::None);
        assert!(a.file_listed(&q1) && !a.file_listed(&private) && !a.folder_listed("ann"));
        assert_eq!(a.shared_roots(), (vec!["ann/Team".to_string()], vec![]));
        assert_eq!(sharing::Access::new(&s, true, Some(&boss)).file_role(&private), Role::Owner, "the server's owner");
        assert_eq!(sharing::Access::new(&s, true, Some(&ann)).folder_role("ann"), Role::Owner);
        // Starred and recent are per person.
        set_star(&s, &bob, "d:x", true).unwrap();
        note_opened(&s, &bob, &q1).unwrap();
        assert_eq!(starred(&s, &bob), vec!["d:x".to_string()]);
        assert!(starred(&s, &ann).is_empty() && opened(&s, &bob).contains_key(&q1));
        let _ = fs::remove_dir_all(&s.root);
    }

    #[test]
    fn external_content_is_own_files_only_until_allowed() {
        let s = store();
        let ann = User { username: "ann".into(), name: "Ann".into(), colour: String::new(), owner: false };
        assert!(external_allowed(&s, &ann, "f1", true), "own file: as before");
        assert!(!external_allowed(&s, &ann, "f2", false), "someone else's: blocked");
        set_external(&s, &ann, "f2", true).unwrap();
        assert!(external_allowed(&s, &ann, "f2", false), "remembered once allowed");
        set_external(&s, &ann, "f1", false).unwrap();
        assert!(!external_allowed(&s, &ann, "f1", true), "an upload marked blocked stays blocked");
    }

    // ------------------------------------------------ card 142 slice 0: one writer per person's file

    fn person(name: &str) -> User {
        User { username: name.into(), name: name.into(), colour: String::new(), owner: false }
    }

    #[test]
    fn a_star_and_a_colour_saved_at_once_both_survive() {
        let s = store();
        let ann = person("ann");
        for i in 0..50 {
            let gate = std::sync::Barrier::new(3);
            std::thread::scope(|t| {
                t.spawn(|| {
                    gate.wait();
                    set_star(&s, &ann, &format!("f:star{i}"), true).unwrap();
                });
                t.spawn(|| {
                    gate.wait();
                    set_colour(&s, &ann, &format!("dir{i}"), "#aa0000").unwrap();
                });
                t.spawn(|| {
                    gate.wait();
                    note_opened(&s, &ann, &format!("open{i}")).unwrap();
                });
            });
            let p = prefs_for_display(&s, "ann");
            assert!(strings(&p, "starred").contains(&format!("f:star{i}")), "round {i}: lost update, the star vanished: {p:?}");
            assert_eq!(object(&p, "colours").get(&format!("dir{i}")), Some(&json!("#AA0000")), "round {i}: lost update, the colour vanished: {p:?}");
            assert!(object(&p, "opened").contains_key(&format!("open{i}")), "round {i}: lost update, the recent entry vanished: {p:?}");
        }
        let p = prefs_for_display(&s, "ann");
        assert_eq!((strings(&p, "starred").len(), object(&p, "colours").len()), (50, 50), "every star and colour kept");
        let _ = fs::remove_dir_all(&s.root);
    }

    #[test]
    fn a_crash_mid_write_never_leaves_the_settings_file_damaged_or_empty() {
        let s = store();
        let ann = person("ann");
        set_star(&s, &ann, "f:a", true).unwrap();
        set_colour(&s, &ann, "d1", "#00ff00").unwrap();
        let path = prefs_path(&s, "ann");
        let tmp = std::path::PathBuf::from(format!("{}.tmp", path.display()));
        // A crash halfway through writing the temp file: the real file was never touched.
        fs::write(&tmp, b"{\"starred\": [\"f:a\", \"f:").unwrap();
        assert_eq!(starred(&s, &ann), vec!["f:a".to_string()], "the half-written temp file is never read");
        set_star(&s, &ann, "f:b", true).unwrap();
        let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).expect("the file still parses");
        assert_eq!(after["starred"], json!(["f:b", "f:a"]));
        assert_eq!(after["colours"], json!({"d1": "#00FF00"}), "the colour survives the crash and the next save");
        assert!(!tmp.exists(), "the next save replaces the leftover temp file");
        // A file damaged some other way (by hand, a disk fault) is kept aside, never silently lost.
        fs::write(&path, b"{\"starred\": [\"f:a\"").unwrap();
        set_star(&s, &ann, "f:c", true).unwrap();
        assert_eq!(starred(&s, &ann), vec!["f:c".to_string()], "saving works again after the damage");
        // Damaged again: the second copy gets its own name; the first is never overwritten.
        fs::write(&path, b"{\"starred\": [\"f:z\"").unwrap();
        set_star(&s, &ann, "f:d", true).unwrap();
        let mut bads: Vec<Vec<u8>> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("ann.json.bad"))
            .map(|e| fs::read(e.path()).unwrap())
            .collect();
        bads.sort();
        assert_eq!(bads, vec![b"{\"starred\": [\"f:a\"".to_vec(), b"{\"starred\": [\"f:z\"".to_vec()], "both damaged copies are kept");
        let _ = fs::remove_dir_all(&s.root);
    }

    /// Review blocker 1: a read that fails (not "missing") saves nothing and says so; before, the
    /// change went onto an empty map and was saved over the stars and colours.
    #[test]
    fn a_read_error_saves_nothing_and_returns_an_error() {
        let s = store();
        let ann = person("ann");
        set_star(&s, &ann, "f:a", true).unwrap();
        set_colour(&s, &ann, "d1", "#00ff00").unwrap();
        let path = prefs_path(&s, "ann");
        let was = fs::read(&path).unwrap();
        crate::store::fail_next_read(&path);
        assert!(set_star(&s, &ann, "f:b", true).is_err(), "a failed read is an error, not an empty file");
        assert_eq!(fs::read(&path).unwrap(), was, "the file is untouched after a failed read");
        // A read that fails outright (here: a folder where the file should be) stops it too.
        let aside = s.root.join("ann.json.aside");
        fs::rename(&path, &aside).unwrap();
        fs::create_dir_all(&path).unwrap();
        assert!(set_star(&s, &ann, "f:b", true).is_err(), "an unreadable file is an error");
        assert!(path.is_dir(), "nothing was written over it");
        fs::remove_dir(&path).unwrap();
        fs::rename(&aside, &path).unwrap();
        assert_eq!(starred(&s, &ann), vec!["f:a".to_string()]);
        let _ = fs::remove_dir_all(&s.root);
    }

    /// Review round 3 blocker: a read that comes back short or empty WITHOUT an error (a share
    /// hiccup) during a star or a folder colour change. Before, the check looked at one read and
    /// the change edited the map of another, which the store turned into an empty map and saved
    /// over every star and colour.
    #[test]
    fn a_short_or_empty_read_during_a_star_or_colour_change_never_loses_them() {
        let s = store();
        let ann = person("ann");
        set_star(&s, &ann, "f:a", true).unwrap();
        set_colour(&s, &ann, "d1", "#00ff00").unwrap();
        let path = prefs_path(&s, "ann");
        let was = fs::read(&path).unwrap();
        // Empty twice: nothing is changed, an error comes back, no .bad copy is made.
        crate::store::short_reads(&path, 2, 0);
        assert!(set_star(&s, &ann, "f:b", true).is_err(), "an empty read of an existing file is an error");
        assert_eq!(fs::read(&path).unwrap(), was, "the file is untouched after empty reads (star)");
        crate::store::short_reads(&path, 2, 0);
        assert!(set_colour(&s, &ann, "d2", "#ff0000").is_err(), "an empty read during a colour change is an error");
        assert_eq!(fs::read(&path).unwrap(), was, "the file is untouched after empty reads (colour)");
        // Short (cut off) once: the re-read is whole, the change lands on the real map.
        crate::store::short_reads(&path, 1, was.len() / 2);
        set_star(&s, &ann, "f:b", true).unwrap();
        crate::store::short_reads(&path, 1, 0);
        set_colour(&s, &ann, "d2", "#ff0000").unwrap();
        let after: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(after["starred"], json!(["f:b", "f:a"]), "the stars survive a short read");
        assert_eq!(after["colours"], json!({"d1": "#00FF00", "d2": "#FF0000"}), "the colours survive a short read");
        let bads =
            fs::read_dir(path.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("ann.json.bad")).count();
        assert_eq!(bads, 0, "a read hiccup is never taken for damage");
        let _ = fs::remove_dir_all(&s.root);
    }

    /// Opening a file (every open writes "opened") during a read error keeps stars and colours.
    #[test]
    fn a_file_opened_during_a_read_error_keeps_stars_and_colours() {
        let s = store();
        let ann = person("ann");
        set_star(&s, &ann, "f:a", true).unwrap();
        set_colour(&s, &ann, "d1", "#00ff00").unwrap();
        note_opened(&s, &ann, "f:a").unwrap();
        crate::store::fail_next_read(&prefs_path(&s, "ann"));
        assert!(note_opened(&s, &ann, "f:b").is_err(), "the open is not recorded over a failed read");
        let after: Value = serde_json::from_slice(&fs::read(prefs_path(&s, "ann")).unwrap()).unwrap();
        assert_eq!(after["starred"], json!(["f:a"]), "the stars survive a read error during an open");
        assert_eq!(after["colours"], json!({"d1": "#00FF00"}), "the colours survive a read error during an open");
        note_opened(&s, &ann, "f:b").unwrap();
        assert_eq!(starred(&s, &ann), vec!["f:a".to_string()], "the next open works and keeps them");
        let _ = fs::remove_dir_all(&s.root);
    }

    /// Review low 4: a late save for a removed account brings nothing back; a new account with
    /// the same name saves normally.
    #[test]
    fn a_late_save_after_the_account_is_removed_writes_nothing() {
        let s = store();
        auth::add_hashed(&s, "boss", "Boss", String::new()).unwrap();
        let ann = auth::add_hashed(&s, "ann", "Ann", String::new()).unwrap();
        set_star(&s, &ann, "f:a", true).unwrap();
        auth::remove(&s, "ann").unwrap();
        retire(&s, "ann").unwrap();
        assert!(note_opened(&s, &ann, "f:a").is_err(), "a late open for a removed account is refused");
        assert!(!prefs_path(&s, "ann").exists(), "no file comes back for a removed account");
        let ann = auth::add_hashed(&s, "ann", "New Ann", String::new()).unwrap();
        assert!(starred(&s, &ann).is_empty(), "the new account starts empty");
        set_star(&s, &ann, "f:n", true).unwrap();
        assert_eq!(starred(&s, &ann), vec!["f:n".to_string()], "the new account saves normally");
        let _ = fs::remove_dir_all(&s.root);
    }

    /// Allow-list: only [`update_prefs`] writes a person's file. A new writer that reads, changes
    /// and saves the file itself (and so can lose another save's change) fails here.
    #[test]
    fn only_update_prefs_writes_the_persons_file() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        assert!(files.len() > 20, "the source walk found the server's files");
        // Built from pieces so this test's own text doesn't match.
        let path_fn = ["prefs", "_path("].concat();
        let old_save = ["save", "_prefs"].concat();
        // The settings file's own name (avatars and word lists sit beside it in `people/`).
        let people = ["{username}", ".json\"))"].concat();
        let mut found = Vec::new();
        for f in &files {
            let text = fs::read_to_string(f).unwrap();
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            let code = if name == "spaces.rs" { text.split("#[cfg(test)]").next().unwrap_or("") } else { &text };
            for (n, line) in code.lines().enumerate() {
                if line.contains(&path_fn) || line.contains(&old_save) || line.contains(&people) {
                    found.push(format!("{name}:{}: {}", n + 1, line.trim()));
                }
            }
        }
        // The path itself, the two readers (display + strict), update_prefs, and the account removal (under the lock).
        let allowed = [
            "fn prefs_path(store: &Store, username: &str) -> std::path::PathBuf {",
            "store.meta().join(\"people\").join(format!(\"{username}.json\"))",
            "store.load_json(&prefs_path(store, username))",
            // The strict reader (round 2): a read error is an Err, never an empty map.
            "store.try_load_json(&prefs_path(store, username))",
            // The strict reader for settings (card 142 slice 1): reads only, through the store.
            "let read_only = prefs_path(store, username);",
            "let path = prefs_path(store, username);",
            "fs::create_dir_all(store.meta().join(\"people\"))?;",
        ];
        let stray: Vec<_> = found.iter().filter(|l| !l.starts_with("spaces.rs:") || !allowed.iter().any(|a| l.ends_with(a))).collect();
        assert!(stray.is_empty(), "the person's file is touched outside update_prefs: {stray:#?}");
        assert_eq!(
            found.iter().filter(|l| l.ends_with("let path = prefs_path(store, username);")).count(),
            2,
            "update_prefs and account removal only: {found:#?}"
        );
    }

    /// Through the real routes: a file star and a folder colour posted at the same moment, 50 times.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn star_and_colour_routes_at_once_keep_both() {
        use crate::tests::{owned, post, send};
        let (app, ip, boss) = owned().await;
        for i in 0..50 {
            let r = send(&app, &ip, "POST", &format!("/api/folders?path=boss&name=F{i}"), &boss, &[], vec![]).await;
            assert!(r.status < 300, "folder: {}", r.json);
            let r = send(&app, &ip, "POST", &format!("/api/files?name=S{i}.csv&as_is=1&folder=boss"), &boss, &[], b"a\n".to_vec()).await;
            let file = r.json["id"].as_str().unwrap_or_else(|| panic!("upload: {}", r.json)).to_string();
            let (a, b) = (app.clone(), app.clone());
            let (ia, ib, ca, cb) = (ip.clone(), ip.clone(), boss.clone(), boss.clone());
            let star = tokio::spawn(async move { post(&a, &ia, &format!("/api/files/{file}/star"), &ca, json!({"on": true})).await.status });
            let colour =
                tokio::spawn(
                    async move { post(&b, &ib, &format!("/api/folders/colour?path=boss/F{i}"), &cb, json!({"colour": "#0000ff"})).await.status },
                );
            assert_eq!((star.await.unwrap(), colour.await.unwrap()), (200, 200), "round {i}");
            let me = person("boss");
            assert_eq!(starred(&app.store, &me).len(), i + 1, "round {i}: a star vanished");
            assert_eq!(colours(&app.store, &me).len(), i + 1, "round {i}: a colour vanished");
        }
    }

    // ------------------------------------------------ settings that follow you (card 142 slice 1)

    fn set(s: &Store, who: &User, changes: Value, now: u64) -> Result<Map<String, Value>, SettingsError> {
        change_settings(s, who, &changes, now)
    }

    fn v(m: &Map<String, Value>, name: &str) -> Value {
        m.get(name).map(|e| e["v"].clone()).unwrap_or(Value::Null)
    }

    #[test]
    fn settings_merge_per_name_later_wins_and_a_reset_is_kept() {
        let s = store();
        let ann = person("ann");
        // Computer A and computer B change different settings: both survive.
        set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 100}}), 1000).unwrap();
        let all = set(&s, &ann, json!({"compact": {"v": true, "t": 110}}), 1000).unwrap();
        assert_eq!((v(&all, "drive.view"), v(&all, "compact")), (json!("grid"), json!(true)), "{all:?}");
        // The same setting: the later choice wins, an older one (B offline) loses.
        set(&s, &ann, json!({"drive.view": {"v": "list", "t": 200}}), 1000).unwrap();
        let all = set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 150}}), 1000).unwrap();
        assert_eq!(v(&all, "drive.view"), json!("list"), "an older change must not undo a newer one");
        // A tie keeps what is stored.
        let all = set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 200}}), 1000).unwrap();
        assert_eq!(v(&all, "drive.view"), json!("list"), "a tie keeps the stored value");
        // A reset is a dated null: an older value from another computer cannot bring it back.
        set(&s, &ann, json!({"drive.view": {"v": null, "t": 300}}), 1000).unwrap();
        let all = set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 250}}), 1000).unwrap();
        assert_eq!(all.get("drive.view"), Some(&json!({"v": null, "t": 300})), "the reset must stay");
        // A browser clock running fast is believed only up to the server's time.
        let all = set(&s, &ann, json!({"compact": {"v": false, "t": 9_999_999}}), 1000).unwrap();
        assert_eq!(all["compact"]["t"], json!(1000), "a future time is clamped to the server's now");
        assert_eq!(settings(&s, &ann).unwrap(), all, "what is read back is what the save answered");
    }

    #[test]
    fn a_stored_value_todays_rule_refuses_counts_as_unset_for_that_setting_only() {
        // Slice 1 review L1: a later build tightens a rule, so an old stored value fails it.
        let s = store();
        let ann = person("ann");
        let area = json!({"scheme": {"v": "purple", "t": 500}, "compact": {"v": true, "t": 400}});
        replace_prefs(&s, "ann", &json!({"starred": ["f:1"], "settings": area}).as_object().unwrap().clone()).unwrap();
        let all = settings(&s, &ann).expect("one old value must not make every read fail");
        assert_eq!((all.get("scheme"), v(&all, "compact")), (None, json!(true)), "only that setting is unset: {all:?}");
        // Saving another setting works, and saving that one replaces it even with an older time.
        let all = set(&s, &ann, json!({"drive.view": {"v": "grid"}}), 1000).expect("other saves still work");
        assert_eq!(v(&all, "drive.view"), json!("grid"));
        let all = set(&s, &ann, json!({"scheme": {"v": "dark", "t": 100}}), 1000).expect("the refused value can be replaced");
        assert_eq!(v(&all, "scheme"), json!("dark"));
        assert_eq!(strings(&prefs_for_display(&s, "ann"), "starred"), vec!["f:1"], "stars kept");
    }

    #[test]
    fn invisible_direction_characters_are_taken_out_of_the_author_name() {
        // Slice 1 review L2.
        let s = store();
        let ann = person("ann");
        let all = set(&s, &ann, json!({"author_name": {"v": "An\u{202E}n\u{200B} B\u{2066}ee\u{FEFF}"}}), 10).unwrap();
        assert_eq!(v(&all, "author_name"), json!("Ann Bee"), "{all:?}");
        // One already stored with them (an older build) counts as unset, never shown as is.
        replace_prefs(&s, "ann", &json!({"settings": {"author_name": {"v": "x\u{202E}y", "t": 5}}}).as_object().unwrap().clone()).unwrap();
        assert_eq!(settings(&s, &ann).unwrap().get("author_name"), None);
    }

    #[test]
    fn the_zero_width_joiner_of_emoji_stays_in_the_author_name() {
        // Slice 2 review L-b: a joiner builds one emoji from several; direction marks still go.
        let s = store();
        let ann = person("ann");
        let all = set(&s, &ann, json!({"author_name": {"v": "Ann \u{1F469}\u{200D}\u{1F4BB}\u{200E}\u{200F}\u{202A}\u{202E}\u{2066}\u{2069}"}}), 10)
            .unwrap();
        assert_eq!(v(&all, "author_name"), json!("Ann \u{1F469}\u{200D}\u{1F4BB}"), "{all:?}");
    }

    #[test]
    fn a_save_without_a_time_in_the_same_millisecond_wins() {
        // Slice 1 review L5: two saves without t, same server millisecond: the second is newer.
        let s = store();
        let ann = person("ann");
        set(&s, &ann, json!({"drive.view": {"v": "grid"}}), 1000).unwrap();
        let all = set(&s, &ann, json!({"drive.view": {"v": "list"}}), 1000).unwrap();
        assert_eq!(v(&all, "drive.view"), json!("list"), "the later save must not be dropped");
        // A sent time that ties still keeps what is stored.
        let all = set(&s, &ann, json!({"drive.view": {"v": "grid", "t": 1000}}), 1000).unwrap();
        assert_eq!(v(&all, "drive.view"), json!("list"));
    }

    #[test]
    fn unknown_or_bad_settings_are_refused_whole_and_nothing_is_saved() {
        let s = store();
        let ann = person("ann");
        set(&s, &ann, json!({"scheme": {"v": "dark", "t": 5}}), 1000).unwrap();
        let before = fs::read(prefs_path(&s, "ann")).unwrap();
        let bad = [
            json!({"Scheme": {"v": "dark"}}),
            json!({"../x": {"v": "dark"}}),
            json!({"secret": {"v": "x"}}),
            json!({("a".repeat(60)): {"v": true}}),
            json!({"scheme": {"v": "purple"}}),
            json!({"scheme": {"v": 1}}),
            json!({"scheme": "dark"}),
            json!({"scheme": {"t": 5}}),
            json!({"scheme": {"v": "dark", "extra": 1}}),
            json!({"scheme": {"v": "dark", "t": -1}}),
            json!({"scheme": {"v": "dark", "t": 1.5}}),
            json!({"drive.sort": {"v": "12a"}}),
            json!({"drive.grid": {"v": "113"}}),
            json!({"drive.hidden_columns": {"v": ["owner", "owner"]}}),
            json!({"drive.hidden_columns": {"v": ["password"]}}),
            json!({"spell": {"v": {"on": true, "lang": "fr"}}}),
            json!({"spell": {"v": {"on": true, "stash": "x"}}}),
            json!({"author_name": {"v": "x".repeat(101)}}),
            json!({"author_name": {"v": "a\u{0}b"}}),
            json!({"sheets.custom_colours": {"v": vec!["#123456"; 33]}}),
            // One good change with one bad one: the good one is not saved either.
            json!({"compact": {"v": true}, "nope": {"v": true}}),
            json!(["scheme"]),
        ];
        for b in bad {
            assert!(matches!(set(&s, &ann, b.clone(), 2000), Err(SettingsError::Refused(_))), "must be refused: {b}");
            assert_eq!(fs::read(prefs_path(&s, "ann")).unwrap(), before, "a refused save changed the file: {b}");
        }
        // The good shapes are taken.
        let ok = json!({"spell": {"v": {"on": true, "lang": "en-GB", "grammar": false}}, "drive.sort": {"v": "102"},
            "drive.grid": {"v": "012"}, "drive.hidden_columns": {"v": ["size", "owner"]}, "author_name": {"v": "Ann B"},
            "sheets.custom_colours": {"v": ["#A1B2C3"]}, "photos.order": {"v": "old"}});
        assert_eq!(set(&s, &ann, ok, 2000).unwrap().len(), 8);
    }

    #[test]
    fn a_settings_area_over_the_limit_is_refused() {
        let s = store();
        let ann = person("ann");
        // Filled past the cap by hand (a name from a later build, kept but never sent).
        replace_prefs(
            &s,
            "ann",
            &json!({"starred": ["f:1"], "settings": {"later.thing": {"v": "x".repeat(17_000), "t": 1}}}).as_object().unwrap().clone(),
        )
        .unwrap();
        let before = fs::read(prefs_path(&s, "ann")).unwrap();
        assert!(matches!(set(&s, &ann, json!({"compact": {"v": true}}), 10), Err(SettingsError::Refused(_))));
        assert_eq!(fs::read(prefs_path(&s, "ann")).unwrap(), before, "nothing saved over the limit");
        assert!(!settings(&s, &ann).unwrap().contains_key("later.thing"), "unknown names are kept but not sent");
    }

    #[test]
    fn damaged_or_unreadable_settings_are_never_read_as_empty_or_written_over() {
        let s = store();
        let ann = person("ann");
        // A damaged entry, and a settings area that is not an object: an error, file untouched.
        // (A well-formed entry whose value today's rule refuses is "unset" instead: see
        // `a_stored_value_todays_rule_refuses_counts_as_unset_for_that_setting_only`.)
        for area in [json!({"scheme": {"v": "dark"}}), json!({"scheme": {"v": "dark", "t": "1"}}), json!("junk")] {
            replace_prefs(&s, "ann", &json!({"starred": ["f:1"], "settings": area}).as_object().unwrap().clone()).unwrap();
            let before = fs::read(prefs_path(&s, "ann")).unwrap();
            assert!(matches!(settings(&s, &ann), Err(SettingsError::Unreadable(_))), "damaged must not read as empty: {area}");
            assert!(matches!(set(&s, &ann, json!({"compact": {"v": true}}), 10), Err(SettingsError::Unreadable(_))), "{area}");
            assert_eq!(fs::read(prefs_path(&s, "ann")).unwrap(), before, "a damaged area was written over: {area}");
        }
        // A whole file that is not JSON: reading is an error (not "nothing chosen").
        fs::write(prefs_path(&s, "ann"), b"{not json").unwrap();
        assert!(matches!(settings(&s, &ann), Err(SettingsError::Unreadable(_))), "a damaged file must not read as empty");
        // A read error while saving: nothing written, stars kept.
        replace_prefs(&s, "ann", &json!({"starred": ["f:1"]}).as_object().unwrap().clone()).unwrap();
        crate::store::fail_reads_after(&prefs_path(&s, "ann"), 0);
        let r = set(&s, &ann, json!({"compact": {"v": true}}), 10);
        crate::store::stop_failing_reads();
        assert!(matches!(r, Err(SettingsError::Unreadable(_))), "{r:?}");
        assert_eq!(strings(&prefs_for_display(&s, "ann"), "starred"), vec!["f:1"]);
        assert!(prefs_for_display(&s, "ann").get("settings").is_none(), "nothing saved after a read error");
        // A read error on GET: an error, never an empty answer.
        crate::store::fail_reads_after(&prefs_path(&s, "ann"), 0);
        let r = settings(&s, &ann);
        crate::store::stop_failing_reads();
        assert!(matches!(r, Err(SettingsError::Unreadable(_))), "{r:?}");
    }

    #[test]
    fn the_older_colour_scheme_is_read_as_the_oldest_choice() {
        let s = store();
        let ann = person("ann");
        replace_prefs(&s, "ann", &json!({"appearance": "dark"}).as_object().unwrap().clone()).unwrap();
        assert_eq!(settings(&s, &ann).unwrap().get("scheme"), Some(&json!({"v": "dark", "t": 0})));
        assert_eq!(appearance(&s, &ann).as_deref(), Some("dark"));
        // Any later choice wins over it, a reset too; the old key is never written back.
        set(&s, &ann, json!({"scheme": {"v": null, "t": 1}}), 10).unwrap();
        assert_eq!(appearance(&s, &ann), None, "a reset beats the older choice");
        set_appearance(&s, &ann, "light").unwrap();
        assert_eq!(appearance(&s, &ann).as_deref(), Some("light"));
        assert_eq!(prefs_for_display(&s, "ann")["appearance"], json!("dark"), "the old key is left alone");
    }

    #[test]
    fn settings_saved_at_once_with_stars_and_colours_all_survive() {
        let s = store();
        let ann = person("ann");
        for i in 0..30u64 {
            std::thread::scope(|t| {
                t.spawn(|| set_star(&s, &ann, &format!("f:{i}"), true).unwrap());
                t.spawn(|| set_colour(&s, &ann, &format!("d{i}"), "#00aa00").unwrap());
                t.spawn(|| set(&s, &ann, json!({"compact": {"v": i % 2 == 0, "t": i + 1}}), 1000).unwrap());
                t.spawn(|| set(&s, &ann, json!({"drive.sort": {"v": format!("{:03}", i), "t": i + 1}}), 1000).unwrap());
            });
            let all = settings(&s, &ann).unwrap();
            assert_eq!(v(&all, "drive.sort"), json!(format!("{:03}", i)), "round {i}: a setting was lost");
            assert_eq!(v(&all, "compact"), json!(i % 2 == 0), "round {i}");
            assert_eq!(strings(&prefs_for_display(&s, "ann"), "starred").len() as u64, i + 1, "round {i}: a star was lost");
        }
    }
}
