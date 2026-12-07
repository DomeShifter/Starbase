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
    sharing::forget_person(store, username)?;
    crate::commenting::forget_person(store, username);
    crate::photos::shared_albums::forget_person(store, username);
    let _ = fs::remove_file(prefs_path(store, username));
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

pub(crate) fn prefs(store: &Store, username: &str) -> Map<String, Value> {
    store.load_json(&prefs_path(store, username))
}

pub(crate) fn save_prefs(store: &Store, username: &str, p: &Map<String, Value>) -> io::Result<()> {
    fs::create_dir_all(store.meta().join("people"))?;
    store.save_json(&prefs_path(store, username), &Value::Object(p.clone()))
}

/// Starred items as "f:<file id>" / "d:<folder id>".
pub fn starred(store: &Store, user: &User) -> Vec<String> {
    prefs(store, &user.username)
        .get("starred")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

pub fn set_star(store: &Store, user: &User, item: &str, on: bool) -> io::Result<()> {
    let mut p = prefs(store, &user.username);
    let mut list = starred(store, user);
    list.retain(|i| i != item);
    if on {
        list.insert(0, item.to_string());
    }
    p.insert("starred".into(), json!(list));
    save_prefs(store, &user.username, &p)
}

/// The colour scheme `user` picked in Settings > Appearance ("system", "light" or "dark"; card 121).
/// Saved to the account so every browser they sign in to looks the same.
pub fn appearance(store: &Store, user: &User) -> Option<String> {
    prefs(store, &user.username).get("appearance").and_then(Value::as_str).map(str::to_string)
}

/// Saves the colour scheme choice. Only the three known words are kept.
pub fn set_appearance(store: &Store, user: &User, scheme: &str) -> Result<(), String> {
    if !matches!(scheme, "system" | "light" | "dark") {
        return Err("Pick system, light or dark.".into());
    }
    let mut p = prefs(store, &user.username);
    p.insert("appearance".into(), json!(scheme));
    save_prefs(store, &user.username, &p).map_err(|e| e.to_string())
}

/// Folder colours `user` picked (folder id → "#RRGGBB"). Personal, as in Drive: they only change
/// how the folders look to that person.
pub fn colours(store: &Store, user: &User) -> Map<String, Value> {
    prefs(store, &user.username).get("colours").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Sets (or with "" clears) a folder's colour for `user`. Only "#RRGGBB" is kept.
pub fn set_colour(store: &Store, user: &User, folder: &str, colour: &str) -> io::Result<()> {
    let mut p = prefs(store, &user.username);
    let mut all = colours(store, user);
    let ok = colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| c.is_ascii_hexdigit());
    if ok {
        all.insert(folder.to_string(), json!(colour.to_uppercase()));
    } else {
        all.remove(folder);
    }
    p.insert("colours".into(), Value::Object(all));
    save_prefs(store, &user.username, &p)
}

/// When `user` last opened each file (file id → Unix seconds), newest kept to 100.
pub fn opened(store: &Store, user: &User) -> Map<String, Value> {
    prefs(store, &user.username).get("opened").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Who has opened each file since the server started (see [`opened_by_others`]).
static OPENERS: std::sync::Mutex<Option<std::collections::HashMap<String, std::collections::HashSet<String>>>> = std::sync::Mutex::new(None);

/// Whether anyone but `me` has opened the file since the server started: a new file somebody
/// else has seen is kept even if its creator closes it untouched.
pub fn opened_by_others(file: &str, me: &str) -> bool {
    let g = OPENERS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().and_then(|m| m.get(file)).is_some_and(|s| s.iter().any(|u| u != me))
}

pub fn note_opened(store: &Store, user: &User, file: &str) -> io::Result<()> {
    OPENERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default)
        .entry(file.to_string())
        .or_default()
        .insert(user.username.clone());
    let mut p = prefs(store, &user.username);
    // Opening a file clears its "mentioned you" marker.
    if let Some(m) = p.get_mut("mentions").and_then(Value::as_object_mut)
        && m.remove(file).is_some()
    {
        let _ = save_prefs(store, &user.username, &p);
    }
    let mut list: Vec<(String, i64)> =
        opened(store, user).into_iter().filter_map(|(k, v)| Some((k, v.as_i64()?))).filter(|(k, _)| k != file).collect();
    list.push((file.to_string(), now() as i64));
    list.sort_by_key(|(_, t)| -t);
    list.truncate(100);
    p.insert("opened".into(), Value::Object(list.into_iter().map(|(k, t)| (k, json!(t))).collect()));
    save_prefs(store, &user.username, &p)
}

/// Files where someone mentioned `user` in a comment and they haven't opened it since
/// (file id -> `{by, at}`): the "mentioned you" marker in the file list.
pub fn mentions(store: &Store, user: &User) -> Map<String, Value> {
    prefs(store, &user.username).get("mentions").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// The most mentions kept per person (oldest dropped first).
const MAX_MENTIONS: usize = 200;

/// Records that `by` mentioned `username` in a comment on `file`.
pub fn note_mention(store: &Store, username: &str, file: &str, by: &str) -> io::Result<()> {
    let mut p = prefs(store, username);
    let mut m = p.get("mentions").and_then(Value::as_object).cloned().unwrap_or_default();
    m.insert(file.to_string(), json!({ "by": by, "at": now() as i64 }));
    while m.len() > MAX_MENTIONS {
        let Some(oldest) = m.iter().min_by_key(|(_, v)| v["at"].as_i64().unwrap_or(0)).map(|(k, _)| k.clone()) else { break };
        m.remove(&oldest);
    }
    p.insert("mentions".into(), Value::Object(m));
    save_prefs(store, username, &p)
}

// ---------------------------------------------------------------- external content

/// The most files whose external-content choice is kept per person (oldest dropped first).
const MAX_EXTERNAL: usize = 2000;

/// Whether `user` lets formulas in `file` fetch from the web (IMAGE pictures), as in Excel and
/// Google Sheets: a choice they made ("Allow" in the bar, or a file marked blocked when it came
/// from outside) wins; otherwise only their own files are allowed (`own`: in their own folder
/// and last changed by them). docs/privacy.md, "External content".
pub fn external_allowed(store: &Store, user: &User, file: &str, own: bool) -> bool {
    match prefs(store, &user.username).get("external").and_then(|m| m.get(file)).and_then(Value::as_bool) {
        Some(choice) => choice,
        None => own,
    }
}

/// Remembers `user`'s choice for `file` (true: allowed; false: blocked until they allow it).
pub fn set_external(store: &Store, user: &User, file: &str, allowed: bool) -> io::Result<()> {
    let mut p = prefs(store, &user.username);
    let mut all = p.get("external").and_then(Value::as_object).cloned().unwrap_or_default();
    all.remove(file);
    while all.len() >= MAX_EXTERNAL {
        let Some(first) = all.keys().next().cloned() else { break };
        all.remove(&first);
    }
    all.insert(file.to_string(), json!(allowed));
    p.insert("external".into(), Value::Object(all));
    save_prefs(store, &user.username, &p)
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
}
