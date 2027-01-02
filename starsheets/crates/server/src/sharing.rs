//! Who may open which file or folder, as in Google Drive. Everyone has their own folder at the
//! top (`<username>/`, see store.rs); what's in it is theirs. A file or a folder can be shared
//! with people (can view, can comment or can edit) and have a general setting ("anyone with the link", meaning
//! anyone signed in to this server who has the link). Sharing a folder shares everything in it,
//! also what's added later. Kept in STORE/.starsheets/sharing.json by file id ("files") and
//! folder id ("folders").
//!
//! The server's owner (the first account, who runs the server) can open and manage everything.
//! With sign-in off everyone may do everything, as before.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::auth::{self, User};
use crate::store::{Store, now, whole_change::twice};

static ACCESS_GEN: LazyLock<Mutex<HashMap<std::path::PathBuf, u64>>> = LazyLock::new(Default::default);

/// Moves on whenever anything that decides who may see what is saved (shares, Locked, extra
/// folders, accounts, the id maps: every `Store::save_json`). Cached views ([`Access::cached`],
/// card 188's photo lists) are keyed on it, so none outlives a change.
///
/// One count per server folder: a save in one folder never moves another folder's count (a server
/// has one; tests each have their own, so they cannot make each other's kept lists stale).
pub fn access_gen(root: &std::path::Path) -> u64 {
    ACCESS_GEN.lock().unwrap_or_else(|e| e.into_inner()).get(root).copied().unwrap_or(0)
}

pub(crate) fn bump_access_gen(root: &std::path::Path) {
    *ACCESS_GEN.lock().unwrap_or_else(|e| e.into_inner()).entry(root.to_path_buf()).or_insert(0) += 1;
}

/// Card 303: ids added by one journal line (`Store::add_index_entry`) since [`access_gen`] last
/// moved, in order, per server folder: (the count they belong to, [(id, path)]). A new id does
/// not move the count (card 276: an upload keeps the views), so [`Access::cached`] adds these to
/// a kept view instead, by the same rule a fresh build uses ([`Access::admit_new`]).
type NewIds = HashMap<std::path::PathBuf, (u64, Vec<(String, String)>)>;
static NEW_IDS: LazyLock<Mutex<NewIds>> = LazyLock::new(Default::default);
/// Past this many new ids under one count the count moves once instead (the list stays small).
const NEW_IDS_MAX: usize = 4096;

/// Records `id` (at `path`), just written to the id list as one journal line.
pub(crate) fn note_new_id(root: &std::path::Path, id: &str, path: &str) {
    let mut all = NEW_IDS.lock().unwrap_or_else(|e| e.into_inner());
    let generation = access_gen(root);
    let list = all.entry(root.to_path_buf()).or_default();
    if list.0 != generation {
        *list = (generation, Vec::new());
    }
    if list.1.len() >= NEW_IDS_MAX {
        // Every view is rebuilt from the id list, which already holds this id.
        list.1.clear();
        bump_access_gen(root);
        list.0 = access_gen(root);
        return;
    }
    list.1.push((id.to_string(), path.to_string()));
}

/// The ids noted under count `generation` from position `from` on. `None` once the list was
/// started again under a later count: ids noted under `generation` may have been dropped with it,
/// so a view kept under that count can no longer be completed and must be built again.
fn new_ids(root: &std::path::Path, generation: u64, from: usize) -> Option<(usize, Vec<(String, String)>)> {
    let all = NEW_IDS.lock().unwrap_or_else(|e| e.into_inner());
    match all.get(root) {
        Some((g, list)) if *g == generation => Some((list.len(), list.get(from..).map(<[_]>::to_vec).unwrap_or_default())),
        Some((g, _)) if *g > generation => None,
        _ => Some((0, Vec::new())),
    }
}

/// For a list kept beside the views (Photos, card 687): the ids added by uploads under count
/// `generation` from position `from` on, and the position after them. `None`: make the list again.
pub(crate) fn ids_added(root: &std::path::Path, generation: u64, from: usize) -> Option<(usize, Vec<(String, String)>)> {
    new_ids(root, generation, from)
}

/// The position [`ids_added`] goes on from, for a list about to be made under count `generation`: read
/// BEFORE its view is, which then holds every id up to here.
pub(crate) fn ids_position(root: &std::path::Path, generation: u64) -> usize {
    new_ids(root, generation, usize::MAX).map_or(0, |(len, _)| len)
}

/// Tests (card 303): a number per [`Access::build`], kept by clones, so a test can tell a kept
/// view from a fresh one.
#[cfg(test)]
static BUILDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Tests (card 312 S2): how many views were built for one server folder (tests run many folders
/// at once, so [`BUILDS`] alone can't say how many builds one test's requests made).
#[cfg(test)]
static BUILDS_AT: LazyLock<Mutex<HashMap<std::path::PathBuf, u64>>> = LazyLock::new(Default::default);

#[cfg(test)]
pub(crate) fn builds_at(root: &std::path::Path) -> u64 {
    BUILDS_AT.lock().unwrap_or_else(|e| e.into_inner()).get(root).copied().unwrap_or(0)
}

#[cfg(test)]
thread_local! {
    /// Tests (card 586): this thread is making a view for [`Access::cached`] to keep.
    pub(crate) static MAKING_KEPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    #[default]
    None,
    View,
    /// Can view, and add, reply to and resolve comments in a document, not change its text
    /// (commenting.rs checks their saves). Spreadsheets treat a commenter as a viewer.
    Comment,
    Edit,
    Owner,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::None => "none",
            Role::View => "view",
            Role::Comment => "comment",
            Role::Edit => "edit",
            Role::Owner => "owner",
        }
    }
    /// The same access in the apps' words, for the shared sharing rules
    /// (`starbase_design::share_rule`); `None` for no access.
    pub fn shared(self) -> Option<starbase_design::Role> {
        use starbase_design::Role as R;
        Some(match self {
            Role::None => return None,
            Role::View => R::Viewer,
            Role::Comment => R::Commenter,
            Role::Edit => R::Editor,
            Role::Owner => R::Owner,
        })
    }
    fn parse(s: &str) -> Role {
        match s {
            "view" => Role::View,
            "comment" => Role::Comment,
            "edit" => Role::Edit,
            _ => Role::None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Share {
    /// username → View or Edit, in the order they were added.
    pub people: Vec<(String, Role)>,
    /// What anyone signed in with the link may do (None = restricted).
    pub link: Role,
    /// When each person was given access (seconds since 1970). Missing for shares made before
    /// this was recorded: those show no date, never a guessed one (card 237).
    pub since: std::collections::BTreeMap<String, f64>,
    /// When the "anyone signed in with the link" setting was turned on (None: not recorded).
    pub link_since: Option<f64>,
}

impl Share {
    pub fn is_shared(&self) -> bool {
        !self.people.is_empty() || self.link != Role::None
    }
}

/// A file or a folder, by id.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item<'a> {
    File(&'a str),
    Folder(&'a str),
    /// A notebook in Notes' own store (card 311): named people only, never a link.
    Notebook(&'a str),
}

impl Item<'_> {
    fn group(self) -> &'static str {
        match self {
            Item::File(_) => "files",
            Item::Folder(_) => "folders",
            Item::Notebook(_) => "notebooks",
        }
    }
    fn id(self) -> String {
        match self {
            Item::File(id) | Item::Folder(id) | Item::Notebook(id) => id.to_string(),
        }
    }
}

fn path(store: &Store) -> std::path::PathBuf {
    store.meta().join("sharing.json")
}

fn load(store: &Store) -> Map<String, Value> {
    store.load_json(&path(store))
}

/// When `username` was given access (seconds), if it was recorded.
fn s_since(share: Option<&Share>, username: &str) -> Option<f64> {
    share?.since.get(username).copied()
}

fn parse(v: &Value) -> Share {
    let people = v.get("people").and_then(Value::as_array).cloned().unwrap_or_default();
    Share {
        people: people
            .iter()
            .filter_map(|p| Some((p.get("username")?.as_str()?.to_string(), Role::parse(p.get("role")?.as_str()?))))
            .filter(|(_, r)| *r != Role::None)
            .collect(),
        link: Role::parse(v.get("link").and_then(Value::as_str).unwrap_or("none")),
        since: people.iter().filter_map(|p| Some((p.get("username")?.as_str()?.to_string(), p.get("since")?.as_f64()?))).collect(),
        link_since: v.get("link_since").and_then(Value::as_f64),
    }
}

pub fn get(store: &Store, item: Item) -> Share {
    load(store).get(item.group()).and_then(|g| g.get(item.id())).map(parse).unwrap_or_default()
}

pub fn set(store: &Store, item: Item, share: &Share) -> std::io::Result<()> {
    let mut all = load(store);
    let mut group = all.get(item.group()).and_then(Value::as_object).cloned().unwrap_or_default();
    if share.is_shared() {
        // Dates (card 237): kept for people already on the list, today for anyone new, and none
        // for people shared before dates were recorded.
        let prior = get(store, item);
        let t = now();
        let people: Vec<Value> = share
            .people
            .iter()
            .map(|(u, r)| {
                let since = if prior.people.iter().any(|(p, _)| p == u) { share.since.get(u).copied() } else { Some(t) };
                match since {
                    Some(d) => json!({ "username": u, "role": r.name(), "since": d }),
                    None => json!({ "username": u, "role": r.name() }),
                }
            })
            .collect();
        let mut rec = json!({ "people": people, "link": share.link.name() });
        if share.link != Role::None
            && let Some(d) = if prior.link == Role::None { Some(t) } else { share.link_since }
        {
            rec["link_since"] = json!(d);
        }
        group.insert(item.id(), rec);
    } else {
        group.remove(&item.id());
    }
    all.insert(item.group().to_string(), Value::Object(group));
    let saved = store.save_json(&path(store), &Value::Object(all));
    // Who can see what has changed: every caller (router or not) drops the cached lists.
    crate::listcache::changed();
    saved
}

/// Takes `username` off every file and folder share (their account was removed), so a new
/// account with the same name gets nothing of theirs.
pub fn forget_person(store: &Store, username: &str) -> std::io::Result<()> {
    // Card 514: unreadable is an error, never "nothing to end".
    let mut all = store.try_load_json(&path(store))?;
    let mut changed = false;
    for group in ["files", "folders", "notebooks"] {
        let Some(Value::Object(items)) = all.get_mut(group) else { continue };
        for item in items.values_mut() {
            if let Some(Value::Array(people)) = item.get_mut("people") {
                let before = people.len();
                people.retain(|p| p.get("username").and_then(Value::as_str) != Some(username));
                changed |= people.len() != before;
            }
        }
    }
    // Their notebooks were handed over before; a record still theirs is for one that isn't there.
    if store.spaces
        && let Some(Value::Object(notebooks)) = all.get_mut("notebooks")
    {
        let before = notebooks.len();
        notebooks.retain(|_, r| r.get("owner").and_then(Value::as_str) != Some(username));
        changed |= notebooks.len() != before;
    }
    if !changed {
        return Ok(());
    }
    let saved = store.save_json(&path(store), &Value::Object(all));
    crate::listcache::changed();
    saved
}

/// Whether a share in `all` (sharing.json) names `username` ([`forget_person`]).
pub fn names(store: &Store, all: &Map<String, Value>, username: &str) -> bool {
    let is = |v: Option<&Value>| v.and_then(Value::as_str) == Some(username);
    ["files", "folders", "notebooks"].iter().filter_map(|group| all.get(*group)?.as_object()).flat_map(|items| items.values()).any(|item| {
        store.spaces && is(item.get("owner")) || item.get("people").and_then(Value::as_array).is_some_and(|l| l.iter().any(|p| is(p.get("username"))))
    })
}

/// Notebook shares (card 311). The record is {people, link, owner}: `owner` = the account whose
/// Notes store holds the notebook, written by the server when the notebook is shared.
pub fn notebook_owner(store: &Store, id: &str) -> Option<String> {
    load(store).get("notebooks")?.get(id)?.get("owner")?.as_str().map(str::to_string)
}

/// Records whose store holds the notebook (after `set`, which does not know the owner).
pub fn set_notebook_owner(store: &Store, id: &str, owner: &str) -> std::io::Result<()> {
    let mut all = load(store);
    let Some(Value::Object(group)) = all.get_mut("notebooks") else { return Ok(()) };
    let Some(rec) = group.get_mut(id) else { return Ok(()) };
    if rec.get("owner").and_then(Value::as_str) == Some(owner) {
        return Ok(());
    }
    rec["owner"] = json!(owner);
    let saved = store.save_json(&path(store), &Value::Object(all));
    crate::listcache::changed();
    saved
}

/// Every notebook `username` is given by name: (notebook id, its owner's account, role).
pub fn notebooks_for(store: &Store, username: &str) -> Vec<(String, String, Role)> {
    let all = load(store);
    let Some(Value::Object(group)) = all.get("notebooks") else { return Vec::new() };
    let mut out = Vec::new();
    for (id, rec) in group {
        let Some(owner) = rec.get("owner").and_then(Value::as_str) else { continue };
        let role = parse(rec).people.iter().find(|(u, _)| u == username).map(|(_, r)| *r).unwrap_or(Role::None);
        if matches!(role, Role::View | Role::Edit) && owner != username {
            out.push((id.clone(), owner.to_string(), role));
        }
    }
    out.sort();
    out
}

/// Drops the share records of `owner`'s notebooks that are gone for good. Records are keyed by
/// id only, so a record another account owns (the same id in someone else's store) is kept.
pub fn forget_notebooks(store: &Store, owner: &str, ids: &[String]) -> std::io::Result<()> {
    let mut all = load(store);
    let Some(Value::Object(group)) = all.get_mut("notebooks") else { return Ok(()) };
    let before = group.len();
    group.retain(|id, r| !ids.contains(id) || r.get("owner").and_then(Value::as_str).is_some_and(|o| o != owner));
    if group.len() == before {
        return Ok(());
    }
    let saved = store.save_json(&path(store), &Value::Object(all));
    crate::listcache::changed();
    saved
}

/// A removed account's notebooks now belong to `to`: each record owned by `from` is re-owned (and
/// re-keyed when the notebook got a new id, `moved` old -> new); `to` is never listed as a sharer;
/// a record for a notebook that wasn't handed over is dropped. Nobody else gains or loses access.
pub fn hand_over_notebooks(store: &Store, from: &str, to: &str, moved: &HashMap<String, String>) -> std::io::Result<()> {
    let mut all = store.try_load_json(&path(store))?;
    let Some(Value::Object(group)) = all.get_mut("notebooks") else { return Ok(()) };
    let mine: Vec<String> = group.iter().filter(|(_, r)| r.get("owner").and_then(Value::as_str) == Some(from)).map(|(id, _)| id.clone()).collect();
    for id in mine {
        let Some(mut rec) = group.remove(&id) else { continue };
        let Some(new_id) = moved.get(&id) else { continue };
        rec["owner"] = json!(to);
        if let Some(Value::Array(people)) = rec.get_mut("people") {
            people.retain(|p| p.get("username").and_then(Value::as_str) != Some(to));
        }
        group.insert(new_id.clone(), rec);
    }
    let saved = store.save_json(&path(store), &Value::Object(all));
    crate::listcache::changed();
    saved
}

/// Ends every share of a file or folder inside `root` (card 246: a linked folder taken from its
/// owner), so nothing reaches it through an old share again.
pub fn forget_within(store: &Store, root: &str) -> std::io::Result<()> {
    let (files, folders) = ids_within(store, root);
    // Card 514: ids or shares that could not be read are an error, never "nothing to end".
    store.records_read()?;
    forget_ids(store, &files, &folders)
}

/// [`forget_within`] for these files and folders.
fn forget_ids(store: &Store, files: &HashSet<String>, folders: &HashSet<String>) -> std::io::Result<()> {
    let mut all = store.try_load_json(&path(store))?;
    let mut changed = false;
    for (group, ids) in [("files", files), ("folders", folders)] {
        let Some(Value::Object(items)) = all.get_mut(group) else { continue };
        let before = items.len();
        items.retain(|id, _| !ids.contains(id));
        changed |= items.len() != before;
    }
    if !changed {
        return Ok(());
    }
    let saved = store.save_json(&path(store), &Value::Object(all));
    bump_access_gen(&store.root);
    crate::listcache::changed();
    saved
}

/// The ids of every file and folder at or under `root`: what `forget_within` clears the sharing
/// of, and so what `move_preview` reads (card 303 S6: the warning shows what the move ends, from
/// the same lists).
fn ids_within(store: &Store, root: &str) -> (std::collections::HashSet<String>, std::collections::HashSet<String>) {
    let inside = |p: &String| crate::mounts::within(p, root);
    let files = store.index().iter().filter(|(_, p)| inside(p)).map(|(id, _)| id.clone()).collect();
    let folders = store.folder_index().iter().filter(|(_, p)| inside(p)).map(|(id, _)| id.clone()).collect();
    (files, folders)
}

/// What a move ending in `after_move_landed` takes away from people outside a drive (card 303
/// S6): read-only, no change made. For every file or folder at or under any of `roots`: the
/// people it is named-shared with (not its owner, not `members` of the drive it goes into, who
/// keep access through the drive) and any link (signed-in or public). `(loses, kept)`:
/// `loses` rows are `{person, name, path, folder}` or `{link: "signed-in"|"public", path, folder}`;
/// `kept` the names of members who had it shared and keep access.
///
/// Also (S6 review) the people who see a moved item only through a share of a folder ABOVE it
/// (that share stays, but the item leaves the folder): rows carry `via: <that folder>`; and
/// `leaving[root]`, the members of the drive a root comes out of (drive to drive): rows carry
/// `drive: true`. Their `path` is the moved item itself.
pub fn move_preview(store: &Store, roots: &[String], members: &[String], leaving: &HashMap<String, Vec<String>>) -> (Vec<Value>, Vec<String>) {
    let all = load(store);
    let names: HashMap<String, String> = auth::users(store).into_iter().map(|u| (u.username, u.name)).collect();
    let name_of = |u: &str| names.get(u).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| u.to_string());
    let (mut loses, mut kept) = (Vec::new(), Vec::new());
    let links = crate::publiclink::file_ids_with_link(store, roots);
    let mut seen = std::collections::HashSet::new();
    let (index, findex) = (store.index(), store.folder_index());
    let folder_id: HashMap<&str, &str> = findex.iter().map(|(id, p)| (p.as_str(), id.as_str())).collect();
    // Server folders and the accounts they are given to (read once; a missing table names nobody extra).
    let given: HashMap<String, Vec<String>> =
        crate::mounts::server_folders(store).into_iter().filter(|f| f.given).map(|f| (f.path, f.accounts)).collect();
    for root in roots {
        let root_folder = folder_id.contains_key(root.as_str());
        let mut through = std::collections::HashSet::new();
        // Members of the drive it comes out of (not the mover, not the target's members).
        for u in leaving.get(root).into_iter().flatten().filter(|u| !members.contains(u)) {
            if through.insert(u.clone()) {
                loses.push(json!({ "person": u, "name": name_of(u), "path": root, "folder": root_folder, "drive": true }));
            }
        }
        // Shares of the folders above it, nearest first.
        let mut up = root.as_str();
        while let Some((parent, _)) = up.rsplit_once('/') {
            up = parent;
            // A server folder above it given to people (7a review): they reach it through that
            // folder, not through a share, and lose it the same way.
            for u in given.get(parent).into_iter().flatten().filter(|u| !members.contains(*u)) {
                if through.insert(u.clone()) {
                    loses.push(json!({ "person": u, "name": name_of(u), "path": root, "folder": root_folder, "via": parent }));
                }
            }
            let Some(id) = folder_id.get(parent) else { continue };
            let share = all.get("folders").and_then(|g| g.get(*id)).map(parse).unwrap_or_default();
            let owner = owner_of(store, parent);
            for (u, _) in share.people.iter().filter(|(u, _)| *u != owner && !members.contains(u)) {
                if through.insert(u.clone()) {
                    loses.push(json!({ "person": u, "name": name_of(u), "path": root, "folder": root_folder, "via": parent }));
                }
            }
            if share.link != Role::None && through.insert(String::new()) {
                loses.push(json!({ "link": "signed-in", "path": root, "folder": root_folder, "via": parent }));
            }
        }
        let (files, folders) = ids_within(store, root);
        for (group, ids, paths, folder) in [("files", &files, &index, false), ("folders", &folders, &findex, true)] {
            for id in ids {
                let Some(path) = paths.get(id) else { continue };
                if !seen.insert((folder, id.clone())) {
                    continue;
                }
                let share = all.get(group).and_then(|g| g.get(id)).map(parse).unwrap_or_default();
                let owner = owner_of(store, path);
                for (u, _) in share.people.iter().filter(|(u, _)| *u != owner) {
                    if members.contains(u) {
                        if !kept.contains(&name_of(u)) {
                            kept.push(name_of(u));
                        }
                    } else {
                        loses.push(json!({ "person": u, "name": name_of(u), "path": path, "folder": folder }));
                    }
                }
                if share.link != Role::None {
                    loses.push(json!({ "link": "signed-in", "path": path, "folder": folder }));
                }
                if !folder && links.contains(id) {
                    loses.push(json!({ "link": "public", "path": path, "folder": false }));
                }
            }
        }
    }
    (loses, kept)
}

/// The old per-file owner (from before everyone had a folder), for moving files home once.
pub fn old_owner(store: &Store, file: &str) -> Option<String> {
    load(store).get("files")?.get(file)?.get("owner")?.as_str().map(str::to_string)
}

pub fn server_owner(store: &Store) -> String {
    auth::users(store).into_iter().find(|u| u.owner).map(|u| u.username).unwrap_or_default()
}

/// Every folder shared by name with someone other than the account it belongs to (card 292).
/// Photos reads these for the people they are shared with, whatever the sharer's own Photos
/// folder picks: those shape only the sharer's own Library.
pub fn folders_shared_by_name(store: &Store) -> Vec<String> {
    let all = load(store);
    let Some(by_id) = all.get("folders").and_then(Value::as_object) else { return Vec::new() };
    let index = store.folder_index();
    index
        .iter()
        .filter(|(id, p)| {
            let owner = owner_of(store, p);
            by_id.get(id.as_str()).map(parse).is_some_and(|s| s.people.iter().any(|(u, r)| *u != owner && *r > Role::None))
        })
        .map(|(_, p)| p.clone())
        .collect()
}

/// Who owns a path: the person whose folder it's in (or the server's owner without spaces).
pub fn owner_of(store: &Store, relpath: &str) -> String {
    if store.spaces { crate::store::space_of(relpath).to_string() } else { server_owner(store) }
}

/// The picture whose edits are in the file at `path` (`photo.jpg.xmp`: `photo.jpg`), the one form
/// Starbase writes and reads (photos/sidecar.rs). Upper or lower case: a network share may give
/// either. None: `path` is no such file.
pub(crate) fn picture_of_edits(path: &str) -> Option<&str> {
    let (picture, end) = path.split_at_checked(path.len().checked_sub(4)?)?;
    (end.eq_ignore_ascii_case(".xmp") && crate::photolink::lockable(picture)).then_some(picture)
}

/// Where the locked pictures are that stay out of a view, so that the edits beside them stay out
/// too: the one rule for `photo.jpg.xmp`. It goes by the picture's place now, so it holds for edits
/// made, renamed or moved later. A file costs a look at its name, never one at the disk.
#[derive(Clone, Default, PartialEq)]
struct LockedPlaces {
    /// The list couldn't be read: any picture may be one.
    unknown: bool,
    exact: std::collections::HashSet<String>,
    /// The same in lower case.
    lower: std::collections::HashSet<String>,
}

impl LockedPlaces {
    /// `ids`: the locked pictures (None: not known). One that is away for a moment counts too.
    fn of(store: &Store, ids: Option<&std::collections::HashSet<String>>) -> LockedPlaces {
        let exact = ids.map(|ids| store.places_of(ids)).unwrap_or_default();
        LockedPlaces { unknown: ids.is_none(), lower: exact.iter().map(|p| p.to_lowercase()).collect(), exact }
    }

    /// Whether `path` holds the edits of a locked picture. `is_there`: whether there is a file of
    /// exactly this name; edits whose own picture is there belong to no other one.
    fn edits(&self, path: &str, is_there: impl FnOnce(&str) -> bool) -> bool {
        let Some(picture) = picture_of_edits(path) else { return false };
        self.unknown || self.exact.contains(picture) || (!self.lower.is_empty() && self.lower.contains(&picture.to_lowercase()) && !is_there(picture))
    }
}

/// Whether the file `id`, at `path`, is in anyone's Locked or belongs to a picture that is, or may
/// be (the list can't be read): for what is judged without a person, a public link.
pub(crate) fn may_be_locked(store: &Store, id: &str, path: &str) -> bool {
    crate::photolink::may_be_locked(store, id, path)
        || (picture_of_edits(path).is_some() && {
            let ids = crate::photolink::hidden_for(store, None, false);
            LockedPlaces::of(store, ids.as_ref()).edits(path, |p| store.index().values().any(|q| q == p))
        })
}

/// What one person may do, worked out once per request: their own folder, the server owner's
/// rights, and every share that names them or has a link.
#[derive(Clone)]
pub struct Access {
    auth: bool,
    pub user: Option<User>,
    files: HashMap<String, Share>,
    /// Folder path → its share.
    folders: HashMap<String, Share>,
    /// Folder path → id, and file id → path.
    pub folder_ids: HashMap<String, String>,
    pub file_paths: HashMap<String, String>,
    hidden: std::collections::HashSet<String>,
    /// The list of locked pictures couldn't be read: every picture and video is left out, and no id
    /// without a file here has a role. (A failed read, so this view is used once: [`Access::cached`].)
    pub locks_unknown: bool,
    /// Where the pictures are that are left out as locked.
    locked: LockedPlaces,
    private_roots: Vec<String>,
    /// Server folders given to me as "Can view" (card 116): I may look, never change.
    view_roots: Vec<String>,
    photo_root: std::sync::OnceLock<Option<Vec<crate::mounts::Root>>>,
    /// The other accounts (card 265): inside their spaces, where they shared something with the
    /// server's owner, the owner gets that share's role, so a view-only share stays view-only.
    others: std::collections::HashSet<String>,
    /// Shared drives I'm a member of (card 303): space `+<id>` → my access there. Inside a drive
    /// only this counts: no server-owner rights, no shares (D7, D11).
    drives: HashMap<String, Role>,
    /// Whether this server has accounts' spaces (only then is a `+` top folder a drive).
    spaces: bool,
    /// Whose spaces there are, removed accounts' too (card 407): a folder named `+202612` in one
    /// is that person's, not a shared drive ([`Access::unseen_drive`]).
    homes: std::collections::HashSet<String>,
    /// Every name in `homes` could be read (card 548): only then is a top folder that isn't
    /// there known to be no account's.
    homes_known: bool,
    /// Other people's folders shared with me (by name or link) whose owner still holds them.
    shared_folders: Vec<String>,
    /// How many of [`new_ids`] (under the cache key's count) this view already holds (card 303).
    ids_seen: usize,
    /// Tests (card 303): which build this view came from ([`BUILDS`]).
    #[cfg(test)]
    pub(crate) build_no: u64,
}

impl Access {
    pub fn new(store: &Store, auth: bool, user: Option<&User>) -> Access {
        Self::build(store, auth, user, false)
    }

    /// Like `new`, but `user`'s own locked pictures show too while their Locked is open.
    pub fn with_locked(store: &Store, auth: bool, user: Option<&User>) -> Access {
        Self::build(store, auth, user, true)
    }

    /// `with_locked`, from a short-lived cache (card 187): a screenful of thumbnails builds the
    /// view once, not once per picture. The key holds the server folder, the person and whether they
    /// own the server (an owner's view shows everything), the Locked choice and [`access_gen`],
    /// which every saved setting and id change moves on, so nobody is ever given another person's
    /// view, and a share removed counts on the very next request.
    pub fn cached(store: &Store, auth: bool, user: Option<&User>, with_locked: bool) -> Arc<Access> {
        Self::kept(store, auth, user, with_locked, crate::mounts::table_stamp(store))
    }

    /// [`Self::cached`] for a save (card 364): the settings files are looked at now, so a record
    /// changed by hand counts at once too, as it does for a view made anew.
    pub fn cached_now(store: &Store, auth: bool, user: Option<&User>) -> Arc<Access> {
        Self::kept(store, auth, user, false, crate::mounts::table_stamp_now(store))
    }

    /// The kept view under `stamp` ([`crate::mounts::table_stamp`]), or a new one.
    fn kept(store: &Store, auth: bool, user: Option<&User>, with_locked: bool, stamp: u64) -> Arc<Access> {
        // Card 312 S2: the last part is `mounts::table_stamp`: what is mounted right now and the
        // size/times/inode of every settings file the build reads (mounts.json, mount-access.json,
        // sharing.json, users.json, locked.json, retired.json, missing.json, index.json,
        // folders.json, each drive's record), none of which a hand edit or a mount moves
        // `access_gen` for: any such change builds the view again, as a fresh build would see it.
        type Key = (std::path::PathBuf, Option<(String, bool)>, bool, bool, u64, u64);
        type Cache = Mutex<HashMap<Key, (Instant, Arc<Access>)>>;
        static CACHE: LazyLock<Cache> = LazyLock::new(Default::default);
        const KEEP: Duration = Duration::from_secs(120);
        const MAX: usize = 64;
        // The count is read BEFORE the view is built: a change racing the build leaves the
        // result under the old count, never used again.
        // Locked is open for a while in memory only (not a saved setting), so its state right
        // now is part of the key; the view is built with that same state, so a Locked closing
        // mid-build can only hide more, never show a closed Locked's pictures.
        let open = with_locked && user.is_some_and(|u| crate::photolink::is_open(store, &u.username, true));
        // Tests: a view made with the hiding switched off is never given once it is on again.
        #[cfg(test)]
        let stamp = stamp ^ u64::from(crate::hidepath::shown_whole::sources_off(&store.root));
        let key = (store.root.clone(), user.map(|u| (u.username.clone(), u.owner)), auth, open, access_gen(&store.root), stamp);
        let hit = {
            let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
            cache.get_mut(&key).and_then(|(at, acc)| {
                // Card 303: ids added since this view was built join it by the build's own rule, so
                // a file made a moment ago opens at once without rebuilding every view per upload.
                // If the list was already started again under a newer count, build instead.
                // A hard limit from when the view was BUILT (review 1): a hit never extends it,
                // so anything the key could miss lasts at most KEEP, however busy the person is.
                if at.elapsed() >= KEEP {
                    return None;
                }
                let (len, added) = new_ids(&store.root, key.4, acc.ids_seen)?;
                if !added.is_empty() {
                    let view = Arc::make_mut(acc);
                    for (id, path) in &added {
                        view.admit_new(store, id, path);
                    }
                    view.ids_seen = len;
                }
                Some(acc.clone())
            })
        };
        if let Some(acc) = hit {
            return acc;
        }
        // Read before the build: every id noted up to here is already in the id list it reads.
        let seen = new_ids(&store.root, key.4, usize::MAX).map_or(0, |(len, _)| len);
        let failed = crate::store::failed_reads::count();
        #[cfg(test)]
        MAKING_KEPT.set(true);
        let mut built = Self::build(store, auth, user, open);
        #[cfg(test)]
        MAKING_KEPT.set(false);
        built.ids_seen = seen;
        let acc = Arc::new(built);
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let now = access_gen(&store.root);
        // Only this server folder's count decides what is stale here (tests run many folders at
        // once; a server has one), and the size cap counts this folder's views only.
        cache.retain(|k, (at, _)| (k.0 != store.root || k.4 == now) && at.elapsed() < KEEP);
        if cache.keys().filter(|k| k.0 == store.root).count() >= MAX {
            cache.retain(|k, _| k.0 != store.root);
        }
        // Card 514: a view built while a read failed may lack files or rules: used once, not kept.
        if key.4 == now && failed == crate::store::failed_reads::count() {
            cache.insert(key, (Instant::now(), acc.clone()));
        }
        acc
    }

    fn build(store: &Store, auth: bool, user: Option<&User>, with_mine: bool) -> Access {
        #[cfg(test)]
        {
            *BUILDS_AT.lock().unwrap_or_else(|e| e.into_inner()).entry(store.root.clone()).or_insert(0) += 1;
        }
        let all = load(store);
        let group = |g: &str| -> HashMap<String, Share> {
            all.get(g).and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), parse(v))).collect()).unwrap_or_default()
        };
        let private_roots: Vec<_> =
            user.filter(|_| auth && store.spaces).map(|user| crate::mounts::choices(store, user).into_values().collect()).unwrap_or_default();
        let view_roots: Vec<String> = user
            .filter(|_| auth && store.spaces)
            .map(|u| crate::mounts::view_only_roots(store, &u.username).into_iter().filter(|r| private_roots.contains(r)).collect())
            .unwrap_or_default();
        // Someone else's linked folder (card 246): only what is shared with me (by name or by
        // link) shows, and only while its owner still holds the folder; nothing beside it.
        let me = user.filter(|_| auth).map_or("", |u| u.username.as_str());
        let files = group("files");
        let by_id = group("folders");
        let gives_me = |s: &Share| s.link != Role::None || (!me.is_empty() && s.people.iter().any(|(p, r)| p == me && *r > Role::None));
        let mut owners: HashMap<String, Vec<String>> = HashMap::new();
        let mut live = |path: &str| {
            let roots = owners.entry(crate::store::space_of(path).to_string()).or_insert_with(|| crate::mounts::owner_roots(store, path));
            roots.iter().any(|root| crate::mounts::within(path, root))
        };
        let shared_folders: Vec<String> = if store.spaces {
            store
                .folder_index()
                .iter()
                .filter(|(id, p)| crate::mounts::private_path(p) && by_id.get(*id).is_some_and(gives_me) && live(p))
                .map(|(_, p)| p.clone())
                .collect()
        } else {
            Vec::new()
        };
        let index = store.index();
        let shared_files: std::collections::HashSet<String> = if store.spaces {
            files
                .iter()
                .filter(|(id, s)| gives_me(s) && index.get(*id).is_some_and(|p| crate::mounts::private_path(p) && live(p)))
                .map(|(id, _)| id.clone())
                .collect()
        } else {
            Default::default()
        };
        let allowed = |path: &str| {
            !crate::mounts::private_path(path)
                || private_roots.iter().any(|root| crate::mounts::within(path, root))
                || shared_folders.iter().any(|root| crate::mounts::within(path, root))
        };
        let folder_ids: HashMap<String, String> =
            store.folder_index().iter().filter(|(_, p)| allowed(p)).map(|(id, p)| (p.clone(), id.clone())).collect();
        let folders = folder_ids.iter().filter_map(|(p, id)| Some((p.clone(), by_id.get(id)?.clone()))).collect();
        let locked = crate::photolink::hidden_for(store, user.map(|u| u.username.as_str()), with_mine);
        let locks_unknown = locked.is_none();
        let locked_places = LockedPlaces::of(store, locked.as_ref());
        // Every name there is, made only when edits are named like a locked picture but for the case.
        let every = std::cell::OnceCell::new();
        let is_there = |p: &str| every.get_or_init(|| index.values().map(String::as_str).collect::<std::collections::HashSet<_>>()).contains(p);
        let mut hidden = locked.unwrap_or_default();
        let drives: HashMap<String, Role> = if auth && store.spaces { crate::drives::access_roles(store, me) } else { Default::default() };
        // Card 303, THE id rule (review 5): a file in a shared drive I'm not in is left out of this
        // view altogether, not hidden, so `file_role` and every path lookup through `file_paths`
        // answer for it exactly as for an id with no file (the server owner too: Owner, then "no
        // such file"). Every route judges ids through an Access, whatever the id came in.
        let homes = if auth && store.spaces { crate::driveview::homes(store) } else { Default::default() };
        let homes_known = homes.contains(me) && crate::drives::retired(store).is_some();
        let file_paths = index
            .iter()
            .filter(|(_, p)| !(auth && store.spaces && unseen_drive(&drives, &homes, p).is_some()))
            .map(|(id, p)| (id.clone(), p.clone()))
            .filter(|(id, p)| {
                if (!allowed(p) && !shared_files.contains(id)) || (locks_unknown && crate::photolink::lockable(p)) || locked_places.edits(p, is_there)
                {
                    hidden.insert(id.clone());
                }
                !hidden.contains(id)
            })
            .collect();
        Access {
            auth,
            user: user.cloned(),
            files,
            folders,
            folder_ids,
            file_paths,
            hidden,
            locks_unknown,
            locked: locked_places,
            private_roots,
            view_roots,
            photo_root: std::sync::OnceLock::new(),
            drives,
            spaces: store.spaces,
            homes,
            homes_known,
            shared_folders,
            ids_seen: 0,
            #[cfg(test)]
            build_no: BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1,
            others: if auth && store.spaces && user.is_some_and(|u| u.owner) {
                auth::users(store).into_iter().map(|u| u.username).filter(|u| u.as_str() != me).collect()
            } else {
                Default::default()
            },
        }
    }

    /// Card 303: adds the file `id` at `path` (one new id-list line since this view was built)
    /// exactly as [`Access::build`] would have: left out inside a drive I'm not in, hidden
    /// outside what I may see unless shared with me and as the edits of a locked picture, else listed. Never more than a fresh build.
    pub(crate) fn admit_new(&mut self, store: &Store, id: &str, path: &str) {
        if self.auth && self.unseen_drive(path).is_some() {
            return;
        }
        let private = crate::mounts::private_path(path);
        let allowed = !private
            || self.private_roots.iter().any(|root| crate::mounts::within(path, root))
            || self.shared_folders.iter().any(|root| crate::mounts::within(path, root));
        let me = if self.auth { self.me() } else { "" };
        let gives_me = |s: &Share| s.link != Role::None || (!me.is_empty() && s.people.iter().any(|(p, r)| p == me && *r > Role::None));
        let shared = self.spaces
            && private
            && self.files.get(id).is_some_and(gives_me)
            && crate::mounts::owner_roots(store, path).iter().any(|root| crate::mounts::within(path, root));
        if (!allowed && !shared) || self.locked.edits(path, |p| self.file_paths.values().any(|q| q == p)) {
            self.hidden.insert(id.to_string());
        }
        if !self.hidden.contains(id) {
            self.file_paths.insert(id.to_string(), path.to_string());
        }
    }

    /// Tests (card 312 S2): whether two views decide everything the same way: every field a build
    /// fills in (not the lazily read Photos scope, the build number or the new-id position).
    #[cfg(test)]
    pub(crate) fn same_view(&self, other: &Access) -> Result<(), String> {
        let who = |a: &Access| a.user.as_ref().map(|u| (u.username.clone(), u.owner));
        let checks: [(&str, bool); 16] = [
            ("auth", self.auth == other.auth),
            ("user", who(self) == who(other)),
            ("files", self.files == other.files),
            ("folders", self.folders == other.folders),
            ("folder_ids", self.folder_ids == other.folder_ids),
            ("file_paths", self.file_paths == other.file_paths),
            ("hidden", self.hidden == other.hidden),
            ("locked", self.locked == other.locked),
            ("private_roots", self.private_roots == other.private_roots),
            ("view_roots", self.view_roots == other.view_roots),
            ("others", self.others == other.others),
            ("drives", self.drives == other.drives),
            ("spaces", self.spaces == other.spaces),
            ("homes", self.homes == other.homes),
            ("homes_known", self.homes_known == other.homes_known),
            ("shared_folders", self.shared_folders == other.shared_folders),
        ];
        let differ: Vec<&str> = checks.iter().filter(|(_, same)| !same).map(|(name, _)| *name).collect();
        if differ.is_empty() { Ok(()) } else { Err(format!("differs in {differ:?}")) }
    }

    /// Tests (card 303): whether two views list and hide the same files.
    #[cfg(test)]
    pub(crate) fn same_files(&self, other: &Access) -> bool {
        self.file_paths == other.file_paths && self.hidden == other.hidden
    }

    pub fn photo_root(&self, store: &Store) -> Option<&[crate::mounts::Root]> {
        self.photo_root.get_or_init(|| self.user.as_ref().and_then(|u| crate::mounts::photo_scope(store, u))).as_deref()
    }

    /// Whether Photos may show `path` to me: inside the folders my Photos covers, or in someone
    /// else's folder shared with me by name (card 261: choosing my own Photos folders must not
    /// hide what other people shared with me, as the Drive shows it), or in a shared drive I'm in
    /// (card 585: the same picks hid the drive). `unseen_drive` comes first: `in_drive` alone is
    /// also true for a drive I'm not in.
    pub fn photo_allowed(&self, store: &Store, path: &str) -> bool {
        self.unseen_drive(path).is_none()
            && (self.in_drive(path) || crate::mounts::photo_allows(self.photo_root(store), path) || self.shared_with_me_by_name(path))
    }

    /// Whether `path` belongs in my Photos library (All photos and its total, People, Places,
    /// Moments): my own Photos folders, never what someone shared with me by name (James, card
    /// 316 decision 4 / card 69 answer 4), and never another account's pictures, the server
    /// owner's included (card 548, James 24 Dec: "Just show my photos."). Those show only in the
    /// shared folder itself, its side-menu row and Shared with me, or under Everyone's files;
    /// [`Access::photo_allowed`] still lets me open them.
    pub fn photo_in_library(&self, store: &Store, path: &str) -> bool {
        // Card 303 1b (James 8 Dec): drive pictures never join anyone's library, the owner's too.
        !self.in_drive(path)
            && self.unseen_drive(path).is_none()
            && !self.anothers(path)
            && crate::mounts::photo_allows(self.photo_root(store), path)
            && !self.shared_with_me_by_name(path)
    }

    /// `path` lies in another account's space (a removed account's that still lies at the top
    /// too), and not in a server folder given to me (either role; it may sit in someone else's
    /// space). A top folder that is no account's is nobody else's; while the accounts can't all
    /// be read that is not known, and only what is surely mine counts as mine.
    fn anothers(&self, path: &str) -> bool {
        let space = crate::store::space_of(path);
        self.auth && self.spaces && space != self.me() && (self.homes.contains(space) || !self.homes_known) && self.given_root(path).is_none()
    }

    /// [`Access::photo_in_library`] for the picture `id` at `path`: also never a file shared with
    /// me by name on its own (card 345 slice 2b, James 18 Dec: pictures shared with you by name
    /// appear only in Shared with me, never in All photos, Moments, Places, People, Duplicates
    /// or Look-alikes). Opening it stays allowed ([`Access::photo_allowed`], `file_role`).
    pub fn photo_file_in_library(&self, store: &Store, id: &str, path: &str) -> bool {
        self.photo_in_library(store, path) && !self.file_shared_with_me_by_name(id, path)
    }

    /// The file `id` (at `path`, outside my own space) carries a share naming me.
    pub(crate) fn file_shared_with_me_by_name(&self, id: &str, path: &str) -> bool {
        let me = self.me();
        !me.is_empty() && crate::store::space_of(path) != me && self.role_from(self.files.get(id).cloned().into_iter(), true) > Role::None
    }

    /// A folder (or file) outside my own space that a share naming me covers.
    pub(crate) fn shared_with_me_by_name(&self, path: &str) -> bool {
        let me = self.me();
        !me.is_empty() && crate::store::space_of(path) != me && self.role_from(self.shares_above(path).cloned(), true) > Role::None
    }

    pub(crate) fn me(&self) -> &str {
        self.user.as_ref().map_or("", |u| u.username.as_str())
    }

    /// Whether this is someone who can do everything (sign-in off, or the server's owner).
    /// For files and folders use [`Access::admin_at`]: where another account shared something
    /// with the server's owner, the owner gets that share's role (card 265).
    pub fn admin(&self) -> bool {
        !self.auth || self.user.as_ref().is_some_and(|u| u.owner)
    }

    /// The server owner's full rights at the folder `path`: everywhere, except inside another
    /// account's space where a share naming the owner reaches it; there the owner gets exactly
    /// that share's role, like anyone (card 265). Unshared places keep full rights, so
    /// "Everyone's files" still opens.
    pub fn admin_at(&self, path: &str) -> bool {
        if !self.admin() || self.in_drive(path) || self.unseen_drive(path).is_some() {
            return false;
        }
        !self.others.contains(crate::store::space_of(path)) || self.role_from(self.shares_above(path).cloned(), true) == Role::None
    }

    /// [`Access::admin_at`] for a file: its own share counts as well as its folders'.
    fn admin_at_file(&self, file: &str, path: &str) -> bool {
        if !self.admin() || self.in_drive(path) {
            return false;
        }
        if !self.others.contains(crate::store::space_of(path)) {
            return true;
        }
        let own = self.files.get(file).cloned().into_iter();
        self.role_from(own.chain(self.shares_above(&crate::store::parent_of(path)).cloned()), true) == Role::None
    }

    /// The shares that apply at `relpath` (a folder or a file's folder) and above.
    fn shares_above<'a>(&'a self, relpath: &str) -> impl Iterator<Item = &'a Share> + 'a {
        let mut paths = Vec::new();
        let mut p = relpath.to_string();
        while !p.is_empty() {
            paths.push(p.clone());
            p = crate::store::parent_of(&p);
        }
        paths.into_iter().filter_map(move |p| self.folders.get(&p))
    }

    fn role_from(&self, shares: impl Iterator<Item = Share>, named_only: bool) -> Role {
        let me = self.me().to_string();
        shares
            .map(|s| {
                let mine = s.people.iter().find(|(p, _)| *p == me).map_or(Role::None, |p| p.1);
                if named_only { mine } else { mine.max(s.link) }
            })
            .max()
            .unwrap_or(Role::None)
    }

    /// Whether `path` is inside a shared drive (card 303): `+<id>` at the top of a spaces server.
    pub fn in_drive(&self, path: &str) -> bool {
        self.spaces && crate::drives::is_drive_space(crate::store::space_of(path))
    }

    /// I am a Manager of some shared drive.
    pub fn manages_a_drive(&self) -> bool {
        self.drives.values().any(|r| *r == Role::Owner)
    }

    /// Card 407: the shared drive I'm not in that `path` lies in, if any (`+<id>`): THE rule for who
    /// may see a drive's things, wherever they lie. Also inside a second copy of the files kept among
    /// the ones in use (`Elsewhere/+<id>/Plans`), but never in an account's own space, where a
    /// folder with such a name is that person's. What it names is nobody's: not listed, no role, no
    /// name, for the server's owner too. An unknown drive, or one whose record can't be read, has
    /// nobody in it.
    pub fn unseen_drive<'p>(&self, path: &'p str) -> Option<&'p str> {
        if self.spaces { unseen_drive(&self.drives, &self.homes, path) } else { None }
    }

    /// Card 407: the folder `from` lies outside every space and is not in the list of folders exactly
    /// so: what is in it is not known (put there a moment ago, or another spelling of a drive's part
    /// on a disk that ignores case or has short names). `Some(why)` refuses. Only for folders: a file
    /// is asked for by its id, and its path comes from the list itself.
    pub fn not_listed(&self, from: &str) -> Option<&'static str> {
        if !self.auth || !self.spaces || self.in_drive(from) || self.homes.contains(crate::store::space_of(from)) {
            return None;
        }
        let listed = self.folder_ids.contains_key(from);
        (!listed).then_some(NOT_LISTED)
    }

    /// Card 407: the folder `from` lies outside every space and holds part of a drive I'm not in (a
    /// second copy of the files). Taken into someone's space, the drive's part would become an
    /// ordinary folder. `Some(why)` refuses, also a `from` that is [`Self::not_listed`].
    pub fn takes_unseen_drive(&self, from: &str, to: &str) -> Option<&'static str> {
        if let Some(why) = self.not_listed(from) {
            return Some(why);
        }
        let space = crate::store::space_of(from);
        if !self.auth || !self.spaces || self.in_drive(from) || self.homes.contains(space) || space == crate::store::space_of(to) {
            return None;
        }
        self.folder_ids.keys().any(|p| crate::mounts::within(p, from) && self.unseen_drive(p).is_some()).then_some(HOLDS_A_DRIVE)
    }

    /// Card 356 S1b: the ONE check for a folder named in a request, by path or by id. Someone
    /// below `need` there gets [`NotFound`] with [`NOT_SHARED`], the same words as for a folder
    /// that was never made, so a refusal never tells them the folder exists. People who may see
    /// the place keep the specific "no such folder". Callers pass the least role that may see
    /// the folder (View) and check anything higher themselves, as before.
    pub fn folder_for(&self, by: FolderBy, need: Role) -> Result<Folder, NotFound> {
        let (path, id) = match by {
            FolderBy::Path(p) => (p.to_string(), self.folder_ids.get(p).cloned()),
            FolderBy::Id(id) => match self.folder_ids.iter().find(|(_, v)| *v == id) {
                Some((p, v)) => (p.clone(), Some(v.clone())),
                None => return Err(NotFound(NOT_SHARED)),
            },
        };
        let role = self.folder_role(&path);
        if role < need {
            return Err(NotFound(NOT_SHARED));
        }
        match id {
            Some(id) => Ok(Folder { path, id, role }),
            None => Err(NotFound("no such folder")),
        }
    }

    /// My access inside a shared drive: exactly my member role, or nothing (D7, D11).
    fn drive_role(&self, path: &str) -> Role {
        self.drives.get(crate::store::space_of(path)).copied().unwrap_or(Role::None)
    }

    /// What I may do with the folder at `relpath` ("" = the top).
    pub fn folder_role(&self, relpath: &str) -> Role {
        if self.in_drive(relpath) {
            return self.drive_role(relpath);
        }
        if self.unseen_drive(relpath).is_some() {
            return Role::None;
        }
        if crate::mounts::private_path(relpath) {
            return if self.view_only(relpath) {
                Role::View
            } else if self.private_roots.iter().any(|root| crate::mounts::within(relpath, root)) {
                Role::Owner
            } else if self.user.is_none() {
                Role::None
            } else {
                // Someone else's linked folder: only its shares count, never the server owner's rights.
                self.role_from(self.shares_above(relpath).cloned(), false)
            };
        }
        if self.admin_at(relpath) {
            return Role::Owner;
        }
        if self.user.is_none() || relpath.is_empty() {
            return Role::None;
        }
        if crate::store::space_of(relpath) == self.me() {
            return Role::Owner;
        }
        self.role_from(self.shares_above(relpath).cloned(), false)
    }

    /// Card 586: whether copies of what others shared may go to `folder`: only into my own files, not a
    /// server folder (it may be others' too), a shared drive or a folder somebody shared with me.
    pub(crate) fn copies_go_to(&self, folder: &str) -> bool {
        let own = crate::store::space_of(folder) == self.me() && !crate::mounts::private_path(folder);
        self.spaces && !self.me().is_empty() && own && self.folder_role(folder) >= Role::Edit
    }

    /// Card 586: the file at `path` is in my own files, or in a server folder given to me.
    pub(crate) fn is_mine(&self, path: &str) -> bool {
        crate::store::space_of(path) == self.me() && !crate::mounts::private_path(path) || self.in_given_folder(path)
    }

    /// Card 586: the picture or video `id` reached me by name (shared with me, or in a drive I'm in), so I
    /// may have a copy of it. Not by a link or an album alone, and not because I own the server.
    pub(crate) fn may_copy(&self, id: &str) -> bool {
        self.file_paths.get(id).is_some_and(|p| {
            (self.in_drive(p) || self.shared_with_me_by_name(p) || self.file_shared_with_me_by_name(id, p))
                && self.file_role(id) >= Role::View
                && crate::photolink::lockable(p)
        })
    }

    /// Card 586: this view knows the drive `id` as one of mine.
    pub(crate) fn in_my_drive(&self, id: &str) -> bool {
        self.drive_role(&format!("+{id}")) >= Role::View
    }

    /// Inside a server folder given to me as "Can view": browse, open and download only.
    pub fn view_only(&self, path: &str) -> bool {
        crate::mounts::private_path(path) && self.view_roots.iter().any(|root| crate::mounts::within(path, root))
    }

    /// Inside a server folder given to me, even one that sits in another account's space
    /// (one server folder can go to several accounts, card 116 step 3).
    pub fn in_given_folder(&self, path: &str) -> bool {
        crate::mounts::private_path(path) && self.private_roots.iter().any(|root| crate::mounts::within(path, root))
    }

    /// Card 310: the server folder given to me (either role) that holds `path`, the deepest one
    /// (None: `path` is not in one).
    pub fn given_root(&self, path: &str) -> Option<String> {
        if !crate::mounts::private_path(path) {
            return None;
        }
        self.private_roots.iter().chain(&self.view_roots).filter(|r| crate::mounts::within(path, r)).max_by_key(|r| r.len()).cloned()
    }

    /// Card 303 (review 7, H1): THE way to turn a file id that came from a request (path, query,
    /// JSON body, formula text, album items, zip lists, import sources) into its path. `None` for
    /// an id that names no file AND for a file in a shared drive `user` is not in (the server
    /// owner included), so the two read alike everywhere. Raw `Store::path_of` is only for ids
    /// the server itself holds (store internals, workers, a live room already joined); the test
    /// `drives_sweep_tests::raw_path_of_only_where_allowed` lists those places.
    pub fn path_for(store: &Store, auth: bool, user: Option<&User>, id: &str) -> Option<String> {
        let path = store.path_of(id).ok().flatten()?;
        // Card 303 S2 (I9): judged on the path `path_of` resolved, never the stored one, so a
        // file moved by hand on the NAS into a drive is refused to a non-member at once.
        if auth && may_be_in_a_drive(store, &path) && Access::cached(store, true, user, false).unseen_drive(&path).is_some() {
            return None;
        }
        Some(path)
    }

    /// Card 303 S2 (I8): the drive's own top folder `+<id>`, its Bin and its record: never moved,
    /// renamed, binned or moved into (only the drive routes act on them).
    pub fn drive_fixed(&self, path: &str) -> bool {
        self.in_drive(path) && (!path.contains('/') || matches!(path.split('/').nth(1), Some(".bin" | ".drive.json")))
    }

    /// Card 303 S2 (I4, I7, I8): the drive rule for moving `from` into the folder `to`, on top of
    /// the usual role gates (Edit on `to`; Owner on `from` across spaces, so Manager to move out).
    /// `Some(why)` refuses. Into a drive: only my own item (my space, a server folder given to me,
    /// or another drive I manage), never someone else's, not even for the server owner. Out of a
    /// drive: only into my own files, a server folder given to me, or another drive.
    pub fn drive_move(&self, from: &str, to: &str) -> Option<&'static str> {
        self.takes_unseen_drive(from, to).or_else(|| self.file_move(from, to))
    }

    /// [`Self::drive_move`] for a file, `from` being its path in the list: it holds no folder, and
    /// "move many" asks this for each file, so nothing here goes through the whole list.
    pub fn file_move(&self, from: &str, to: &str) -> Option<&'static str> {
        if !self.in_drive(from) && !self.in_drive(to) {
            return None;
        }
        if self.drive_fixed(from) || (to.contains('/') && self.drive_fixed(to)) {
            return Some(DRIVE_FIXED);
        }
        let (sf, st) = (crate::store::space_of(from), crate::store::space_of(to));
        if sf == st {
            return None;
        }
        let me = self.me();
        let mine = |p: &str| (!me.is_empty() && crate::store::space_of(p) == me && !crate::mounts::private_path(p)) || self.in_given_folder(p);
        if self.in_drive(from) {
            if self.drive_role(from) < Role::Owner {
                return Some(DRIVE_OUT_MANAGER);
            }
            if !self.in_drive(to) && !mine(to) {
                return Some(DRIVE_OUT_ONLY_MINE);
            }
            return None;
        }
        if !mine(from) {
            return Some(DRIVE_IN_ONLY_OWNER);
        }
        None
    }

    /// Whether the file at `path` is a picture left out as locked, or its edits: for files listed
    /// from the disk, which may have no id. `is_there` as in [`LockedPlaces::edits`].
    pub(crate) fn locked_at(&self, path: &str, is_there: impl FnOnce(&str) -> bool) -> bool {
        self.locked.exact.contains(path) || self.locked.edits(path, is_there)
    }

    /// The list of locked pictures couldn't be read, and this view has no such file: it may be one
    /// that was left out for that, so [`Self::file_role`] says None without knowing.
    pub(crate) fn cannot_tell(&self, file: &str) -> bool {
        self.locks_unknown && !self.hidden.contains(file) && !self.file_paths.contains_key(file)
    }

    /// What I may do with a file.
    pub fn file_role(&self, file: &str) -> Role {
        if self.hidden.contains(file) || self.cannot_tell(file) {
            return Role::None;
        }
        self.role_at(file, self.file_paths.get(file).map(String::as_str))
    }

    /// What I may do with `file`, which is in the Bin, if it were back at `path`: by the shares as they are
    /// now. As [`Self::file_role`] for a file in its place. Card 586.
    pub(crate) fn role_if_back(&self, store: &Store, file: &str, path: &str) -> Role {
        // A share in a linked folder ends with its owner's hold of that folder ([`crate::mounts::owner_roots`]).
        let ended = crate::mounts::private_path(path) && !self.in_given_folder(path) && !crate::mounts::live_for_owner(store, path);
        if self.hidden.contains(file) || self.unseen_drive(path).is_some() || ended {
            return Role::None;
        }
        self.role_at(file, Some(path))
    }

    fn role_at(&self, file: &str, path: Option<&str>) -> Role {
        if let Some(path) = path.filter(|p| self.in_drive(p)) {
            return self.drive_role(path);
        }
        if let Some(path) = path.filter(|p| crate::mounts::private_path(p) && !self.in_given_folder(p)) {
            // Someone else's linked folder (card 246): only its shares count.
            if self.user.is_none() {
                return Role::None;
            }
            let own = self.files.get(file).cloned().into_iter();
            return self.role_from(own.chain(self.shares_above(&crate::store::parent_of(path)).cloned()), false);
        }
        if self.admin() && path.is_none_or(|p| self.admin_at_file(file, p)) {
            return Role::Owner;
        }
        let Some(path) = path else { return Role::None };
        if self.user.is_none() {
            return Role::None;
        }
        if self.view_only(path) {
            return Role::View;
        }
        if crate::store::space_of(path) == self.me() || self.in_given_folder(path) {
            return Role::Owner;
        }
        let own = self.files.get(file).cloned().into_iter();
        self.role_from(own.chain(self.shares_above(&crate::store::parent_of(path)).cloned()), false)
    }

    /// Whether an album may show `file` to other people through me: only one I may change. One I may
    /// only view shows to whoever may open it anyway. In another account's space the server's owner is a
    /// person like the others here: what is shared with them counts (by name or link, or a server folder
    /// given to them). Folders of no account, a removed one's too, are theirs as everywhere.
    pub fn may_pass_on(&self, file: &str) -> bool {
        // A server folder given as "Can view" is that for the server's owner too.
        if self.file_role(file) < Role::Edit || self.file_paths.get(file).is_some_and(|p| self.view_only(p)) {
            return false;
        }
        // `others` is filled for the server's owner only.
        let anothers = |p: &&String| self.others.contains(crate::store::space_of(p)) && !self.in_given_folder(p);
        let Some(path) = self.file_paths.get(file).filter(anothers) else { return true };
        let own = self.files.get(file).cloned().into_iter();
        self.role_from(own.chain(self.shares_above(&crate::store::parent_of(path)).cloned()), false) >= Role::Edit
    }

    /// What I may do with `file` by where it was last seen (`path`), for a file that is not there now, so in no
    /// list (card 640): by its folder's shares as they are now, or its own.
    pub fn role_where_it_was(&self, file: &str, path: &str) -> Role {
        if self.hidden.contains(file) {
            return Role::None;
        }
        let there = self.folder_role(&crate::store::parent_of(path));
        if self.user.is_none() || self.in_drive(path) || self.unseen_drive(path).is_some() {
            return there;
        }
        there.max(self.role_from(self.files.get(file).cloned().into_iter(), false))
    }

    /// Whether a file shows in my lists: mine, or shared with me by name (itself or a folder it's
    /// in). A file opened only through its link isn't listed, as in Drive.
    pub fn file_listed(&self, file: &str) -> bool {
        let Some(path) = self.file_paths.get(file) else { return false };
        // Card 303 D7: inside a shared drive only its members list anything, the server owner too.
        if self.in_drive(path) {
            return self.drive_role(path) > Role::None;
        }
        let elsewhere = crate::mounts::private_path(path) && !self.in_given_folder(path);
        if !elsewhere && (self.admin() || crate::store::space_of(path) == self.me() || self.in_given_folder(path)) {
            return true;
        }
        let own = self.files.get(file).cloned().into_iter();
        self.role_from(own.chain(self.shares_above(&crate::store::parent_of(path)).cloned()), true) > Role::None
    }

    pub fn folder_listed(&self, relpath: &str) -> bool {
        // Card 303 D7: inside a shared drive only its members list anything, the server owner too.
        if self.in_drive(relpath) {
            return self.drive_role(relpath) > Role::None;
        }
        if self.unseen_drive(relpath).is_some() {
            return false;
        }
        if crate::mounts::private_path(relpath) {
            // The owner and anyone it was given to (Can view too) list its subfolders; anyone
            // else only what is shared with them by name (card 246).
            return self.in_given_folder(relpath) || self.role_from(self.shares_above(relpath).cloned(), true) > Role::None;
        }
        // The server owner still lists every folder ("Everyone's files", card 265 keeps it);
        // what they may DO there is the share's role (folder_role / file_role).
        if self.admin() || crate::store::space_of(relpath) == self.me() {
            return true;
        }
        self.role_from(self.shares_above(relpath).cloned(), true) > Role::None
    }

    /// A folder as the Drive shows it to me (card 218): my own (and, for the owner, every folder)
    /// as it is; a folder shared with me starts at the shared folder's own name, so the path above
    /// it (whose space, which folders) is never shown.
    pub fn shown_folder(&self, relpath: &str) -> String {
        // Card 303 1b: a drive I'm not in has no name at all for me (not even its `+<id>`); the
        // server owner gets no "see everything" view of one either (D7).
        if self.unseen_drive(relpath).is_some() {
            return String::new();
        }
        // Card 303: a drive folder shows as it is to its members.
        if self.in_drive(relpath) {
            return relpath.to_string();
        }
        let elsewhere = crate::mounts::private_path(relpath) && !self.in_given_folder(relpath);
        if !elsewhere && ((self.admin() && !self.in_drive(relpath)) || crate::store::space_of(relpath) == self.me()) {
            return relpath.to_string();
        }
        let top = self.shown_from(relpath).unwrap_or_else(|| relpath.to_string());
        let base = top.rsplit('/').next().unwrap_or(&top);
        format!("{base}{}", &relpath[top.len()..])
    }

    /// The topmost folder on the way to `relpath` that reaches me: shared with me, by its link, or a
    /// server folder given to me. None: no folder does (a file shared by itself).
    fn shown_from(&self, relpath: &str) -> Option<String> {
        let me = self.me();
        let (mut top, mut p) = (None, relpath.to_string());
        while !p.is_empty() {
            // Card 252: a folder reached by its link counts too, so nothing above it shows.
            let named =
                self.folders.get(&p).is_some_and(|s| s.link != Role::None || s.people.iter().any(|(u, r)| u.as_str() == me && *r > Role::None))
                    || self.view_roots.contains(&p)
                    || self.private_roots.contains(&p);
            if named {
                top = Some(p.clone());
            }
            p = crate::store::parent_of(&p);
        }
        top
    }

    /// The folder names a picture in `relpath` may be found by: those from the shared folder downwards,
    /// as this person sees them (none for a picture shared by itself; in their own files all of them).
    pub fn folder_words(&self, relpath: &str) -> String {
        let shown = self.shown_folder(relpath);
        if shown == relpath {
            // The first part is the person's own space, or the drive: not a name to find it by.
            return relpath.split_once('/').map(|(_, rest)| rest.to_string()).unwrap_or_default();
        }
        if self.shown_from(relpath).is_some() { shown } else { String::new() }
    }

    /// Whether this item has its own share (shown as a "shared" mark).
    pub fn file_shared(&self, file: &str) -> bool {
        self.files.get(file).is_some_and(Share::is_shared)
    }
    pub fn folder_shared(&self, relpath: &str) -> bool {
        self.folders.get(relpath).is_some_and(Share::is_shared)
    }

    /// My own share of one of my files, for the Drive's "Sharing" view: who it's shared with and
    /// what the link allows. None when it isn't in my folder, or isn't shared right now; so the
    /// server's owner, who sees everyone's files, still gets only their own shares here.
    /// `public`: the file has a public link that hasn't run out.
    pub fn my_file_share(&self, file: &str, public: bool) -> Option<Value> {
        let path = self.file_paths.get(file)?;
        self.my_share(path, self.files.get(file), public)
    }

    /// As `my_file_share`, for one of my folders.
    pub fn my_folder_share(&self, relpath: &str) -> Option<Value> {
        self.my_share(relpath, self.folders.get(relpath), false)
    }

    fn my_share(&self, path: &str, share: Option<&Share>, public: bool) -> Option<Value> {
        let me = self.me();
        if me.is_empty() || crate::store::space_of(path) != me || (crate::mounts::private_path(path) && !self.in_given_folder(path)) {
            return None;
        }
        let people: Vec<Value> = share
            .iter()
            .flat_map(|s| &s.people)
            .filter(|(u, _)| u != me)
            .map(|(u, r)| {
                let mut v = json!({ "username": u, "role": r.name() });
                if let Some(d) = s_since(share, u) {
                    v["since"] = json!(d);
                }
                v
            })
            .collect();
        let link = share.map_or(Role::None, |s| s.link);
        if people.is_empty() && link == Role::None && !public {
            return None;
        }
        let mut v = json!({ "people": people, "link": link.name(), "public": public });
        if let Some(d) = share.and_then(|s| s.link_since).filter(|_| link != Role::None) {
            v["link_since"] = json!(d);
        }
        Some(v)
    }

    /// Shared with me by name and not inside something else shared with me: the tops of "Shared
    /// with me". Folders as paths, files as ids.
    pub fn shared_roots(&self) -> (Vec<String>, Vec<String>) {
        let me = self.me().to_string();
        let named = |s: &Share| s.people.iter().any(|(p, _)| *p == me);
        // Card 303 S2 (I3): nothing in a shared drive is ever "shared with me" (members reach it
        // through the drive itself), so an old share can never surface it.
        // Card 407: nor is a drive's part of a second copy of the files, for someone outside the drive.
        let not_mine = |p: &str| crate::store::space_of(p) != me && !self.in_drive(p) && self.unseen_drive(p).is_none();
        let folder_named = |p: &str| self.folders.get(p).is_some_and(named);
        let above_named = |p: &str| {
            let mut q = crate::store::parent_of(p);
            while !q.is_empty() {
                if folder_named(&q) {
                    return true;
                }
                q = crate::store::parent_of(&q);
            }
            false
        };
        let mut folders: Vec<String> =
            self.folders.iter().filter(|(p, s)| named(s) && not_mine(p) && !above_named(p)).map(|(p, _)| p.clone()).collect();
        let mut files: Vec<String> = self
            .files
            .iter()
            .filter(|(id, s)| {
                named(s) && self.file_paths.get(*id).is_some_and(|p| not_mine(p) && !folder_named(&crate::store::parent_of(p)) && !above_named(p))
            })
            .map(|(id, _)| id.clone())
            .collect();
        folders.sort();
        files.sort();
        (folders, files)
    }

    /// Card 252: every top shared item that reaches me by name OR by its "anyone signed in with
    /// the link" setting, outside my own folder: the places whose real path is swapped for a
    /// stand-in in what I am sent (hidepath.rs). Folders, then the ids of files shared on their own.
    pub fn reachable_roots(&self) -> (Vec<String>, Vec<String>) {
        let me = self.me().to_string();
        let gives = |s: &Share| s.link != Role::None || s.people.iter().any(|(p, r)| *p == me && *r > Role::None);
        let not_mine = |p: &str| crate::store::space_of(p) != me && !self.in_drive(p) && self.unseen_drive(p).is_none();
        let folder_gives = |p: &str| self.folders.get(p).is_some_and(gives);
        let above_gives = |p: &str| {
            let mut q = crate::store::parent_of(p);
            while !q.is_empty() {
                if folder_gives(&q) {
                    return true;
                }
                q = crate::store::parent_of(&q);
            }
            false
        };
        let mut folders: Vec<String> =
            self.folders.iter().filter(|(p, s)| gives(s) && not_mine(p) && !above_gives(p)).map(|(p, _)| p.clone()).collect();
        let mut files: Vec<String> = self
            .files
            .iter()
            .filter(|(id, s)| gives(s) && self.file_paths.get(*id).is_some_and(|p| not_mine(p) && !above_gives(p)))
            .map(|(id, _)| id.clone())
            .collect();
        folders.sort();
        files.sort();
        (folders, files)
    }

    /// What the share on the single file `id` gives me, whatever more I may do as the server's
    /// owner (card 316 slice 3: the share's role for everyone, as [`Access::given_folder_role`]).
    pub fn given_file_role(&self, id: &str) -> Role {
        let me = self.me();
        self.files.get(id).and_then(|s| s.people.iter().find(|(p, _)| p == me).map(|(_, r)| *r)).unwrap_or(Role::None)
    }

    /// When the share on a folder (`folder` true) or file id was given to me (None: not recorded).
    pub fn given_since(&self, folder: bool, key: &str) -> Option<f64> {
        let me = self.me();
        if folder { self.folders.get(key) } else { self.files.get(key) }.and_then(|s| s.since.get(me).copied())
    }

    /// What the share on `folder` gives me ("From Bob · Can view"), whatever more I may do as
    /// the server's owner (card 170: a folder shared with me reads and acts as it was given).
    pub fn given_folder_role(&self, folder: &str) -> Role {
        let me = self.me();
        self.folders.get(folder).and_then(|s| s.people.iter().find(|(p, _)| p == me).map(|(_, r)| *r)).unwrap_or(Role::None)
    }
}

/// What `user` may do with `file` (one-off check, e.g. joining a live file).
pub fn file_role(store: &Store, auth: bool, user: Option<&User>, file: &str) -> Role {
    Access::new(store, auth, user).file_role(file)
}

/// The sharing settings as the Share dialog shows them; `relpath` says whose it is.
pub fn describe(store: &Store, item: Item, relpath: &str, you: Role) -> Value {
    let share = get(store, item);
    let users = auth::users(store);
    let person = |username: &str, role: &str| {
        let u = users.iter().find(|u| u.username == username);
        let mut v = json!({ "username": username, "name": u.map_or(username, |u| u.name.as_str()), "colour": u.map_or("#5F6368", |u| u.colour.as_str()), "role": role });
        if let Some(d) = share.since.get(username) {
            v["since"] = json!(*d);
        }
        v
    };
    let owner = owner_of(store, relpath);
    let mut people = vec![person(&owner, "owner")];
    people.extend(share.people.iter().filter(|(u, _)| *u != owner).map(|(u, r)| person(u, r.name())));
    // Card 355 S1 (lead, 14 Dec): the public link's address (its token), expiry, password state
    // and View-only flag go to the people who may share the item: the same rule `update` uses
    // (`share_rule::may_share`: owner and Can change). Viewers and commenters get whether it is
    // on. Fails closed: no role, or a role that may not share, gets `on` only.
    let shares = you.shared().is_some_and(starbase_design::share_rule::may_share);
    let public = match item {
        Item::File(id) if shares => crate::publiclink::describe(store, id),
        Item::File(id) => json!({ "on": crate::publiclink::describe(store, id)["on"].as_bool().unwrap_or(false) }),
        Item::Folder(_) | Item::Notebook(_) => json!({ "on": false }),
    };
    json!({ "people": people, "link": share.link.name(), "link_since": share.link_since, "you": you.name(), "folder": matches!(item, Item::Folder(_)), "public": public })
}

/// Applies a sharing request from someone with access `you`, as a PER-PERSON DIFF (card 159):
/// `people` maps username → "view", "comment", "edit" or "remove", and only the people named
/// change (everyone else keeps their place and role); `everyone`: "remove" takes off all who are
/// on the list when the request arrives (`people` is not read then, card 471); `link` (General access: "none", "view",
/// "comment" or "edit") and `public` change only when sent. The rules are the
/// apps' own (`starbase_design::share_rule`): anyone who can change the item may share it, up to
/// their own role; only the owner changes the owner and the public link.
///
/// The old whole-record request (every person, `link` and `public`, what the
/// apps' Share dialogs send until card 159 step C) keeps working: a person sent back unchanged,
/// and an owner-only field sent back with the value it already has, change nothing and are never
/// refused. A deleted account still on the list never blocks a save: it is left out and named in
/// the returned list (the reply's `skipped`). The route runs this inside `gate`'s `blocking()` closure, which holds `app.lock`, so requests run
/// one at a time and
/// two people saving at once both land, person by person; the last write for one person wins.
/// Errors are (HTTP status, message): 403 for a rule, 400 for a bad request.
pub fn update(store: &Store, item: Item, relpath: &str, body: &Value, you: Role) -> Result<Vec<String>, (u16, String)> {
    use starbase_design::share_rule::{self, OwnerOnly};
    let me = you.shared().unwrap_or_default();
    let owner_side = you == Role::Owner;
    let refuse = |m: &str| (403u16, m.to_string());
    if !share_rule::may_share(me) {
        return Err(refuse(share_rule::NOT_YOURS));
    }
    // Card 303 1b (T5): a drive has named members only, no per-item shares and no links.
    // Card 407: nor on a drive's part of a second copy, where a share would start to work without a
    // word once the item is moved out. One from before can still be taken away there.
    if in_a_drive(store, relpath) || (adds_a_share(body) && drive_only(store, relpath)) {
        return Err(refuse(DRIVE_NO_SHARES));
    }
    let mut share = get(store, item);
    let owner = owner_of(store, relpath);
    let known: std::collections::HashSet<String> = auth::users(store).into_iter().map(|u| u.username).collect();
    let mut skipped = Vec::new();
    // Card 471: everyone who is on the list now, whoever the page knew of.
    let people: Vec<(String, String)> = match body.get("everyone") {
        None => {
            let named = body.get("people").and_then(Value::as_object);
            named.into_iter().flatten().map(|(u, r)| (u.clone(), r.as_str().unwrap_or("").to_string())).collect()
        }
        Some(v) if v == "remove" => share.people.iter().filter(|(u, _)| *u != owner).map(|(u, _)| (u.clone(), "remove".to_string())).collect(),
        Some(_) => return Err((400, "Everyone can only be removed.".into())),
    };
    for (username, role) in &people {
        if *username == owner {
            if owner_side {
                continue;
            }
            return Err(refuse(OwnerOnly::Owner.refusal()));
        }
        let from = share.people.iter().find(|(u, _)| u == username).map(|(_, r)| *r);
        let to = match role.as_str() {
            "remove" => None,
            _ => match Role::parse(role) {
                Role::None => return Err((400, "A person can view, comment or edit.".into())),
                r => Some(r),
            },
        };
        if to.is_some() && !known.contains(username) {
            if from.is_some() {
                skipped.push(username.clone());
                continue;
            }
            return Err((400, format!("There's no account called {username}.")));
        }
        share_rule::may_set_person(me, from.and_then(Role::shared), to.and_then(Role::shared)).map_err(refuse)?;
        match (from, to) {
            (Some(a), Some(b)) if a == b => {}
            (Some(_), Some(r)) => share.people.iter_mut().filter(|(u, _)| u == username).for_each(|p| p.1 = r),
            (None, Some(r)) => share.people.push((username.clone(), r)),
            (_, None) => share.people.retain(|(u, _)| u != username),
        }
    }
    if let Some(link) = body.get("link").and_then(Value::as_str) {
        let to = Role::parse(link);
        share_rule::may_set_general(me, share.link.shared(), to.shared()).map_err(refuse)?;
        share.link = to;
    }
    if let Item::File(id) = item {
        if owner_side {
            crate::publiclink::update(store, id, body).map_err(|e| (400, e))?;
        } else if crate::publiclink::would_change(store, id, body) {
            return Err(refuse(OwnerOnly::PublicLink.refusal()));
        }
    } else if body.get("public").and_then(|p| p.get("on")).and_then(Value::as_bool) == Some(true) {
        // Card 355 S1 (James: "folders no public link"): before any write, so nothing of this
        // request is saved; a sharer still gets the owner-only refusal it always got. (Notebooks
        // never get here with it: notes.rs refuses `public` first.)
        return Err(if owner_side { (400, NO_PUBLIC_LINK.to_string()) } else { refuse(OwnerOnly::PublicLink.refusal()) });
    }
    set(store, item, &share).map_err(|e| (500, e.to_string()))?;
    Ok(skipped)
}

/// A sharing request that does more than take away.
fn adds_a_share(body: &Value) -> bool {
    let people = body.get("people").and_then(Value::as_object);
    people.is_some_and(|p| p.values().any(|r| r != "remove"))
        || body.get("link").is_some_and(|l| l != "none")
        || body.get("public").is_some_and(|p| p["on"] != false)
}

/// The reply to a sharing save: the fresh settings ([`describe`]) plus `skipped`, the deleted
/// accounts left out, and a `note` about them for the message bar.
/// Card 303 1b: why a share or link inside a shared drive is refused.
pub const DRIVE_NO_SHARES: &str = "Files in a shared drive are shared through the drive's members";
/// Card 355 S1: why a public link on a folder is refused.
const NO_PUBLIC_LINK: &str = "Folders have no public link.";

/// Whether `relpath` is inside a shared drive (`+<id>` at the top of a spaces server).
/// Card 303 sweep: `file` is inside a shared drive that `user` is not in, so every item route must
/// answer as for an id with no file at all (the server owner included: his rights stop at drives).
pub fn unseen_drive_file(store: &Store, user: Option<&User>, file: &str) -> bool {
    // Review 3: the cached view (as for a made-up id, no full build per request).
    // Relay 2: the stored index only, never `path_of`: that re-syncs the index when the file is
    // odd (gone, a folder in its place) and so changed what later routes answer for files that
    // are in no drive at all (404 became 403). A drive file always has its id in the index.
    // Review 4 (L3): the shared snapshot, never a clone of the whole index per id.
    // Review 5: the view leaves such a file out (see `Access::build`), so not being in it is the test.
    // Card 407: a drive's part of a second copy of the files too, by the view's own rule.
    store.index().get(file).is_some_and(|p| {
        may_be_in_a_drive(store, p) && {
            let view = Access::cached(store, true, user, false);
            view.unseen_drive(p).is_some() || (in_a_drive(store, p) && !view.file_paths.contains_key(file))
        }
    })
}

/// Whether any path segment after the first or any query value (comma lists too) is the id of a
/// file in a shared drive: only then does [`hide_unseen_ids`] need a view (review 5: the router
/// entry reads the index snapshot alone for every other request, no store lock, no blocking hop).
pub fn names_a_drive_file(store: &Store, p: &[String], q: &HashMap<String, String>) -> bool {
    if !store.spaces {
        return false;
    }
    let index = store.index();
    let drive = |s: &str| index.get(s).is_some_and(|path| may_be_in_a_drive(store, path));
    p.iter().skip(1).any(|s| drive(s)) || q.values().any(|v| v.split(',').any(drive))
}

/// Card 303, the ONE place every id from a request is judged (review 4: route-by-route patching
/// missed /api/photos/<x>/<id> and the batch body). Every URL path segment after the first and
/// every query value (comma lists too) that names a drive file `user` is not in becomes
/// [`no_file_id`] before any route reads it, so every route, today's and new ones, answers as
/// for a made-up id. Ids are random hex, so a word or name never matches. Only with accounts.
pub fn hide_unseen_ids(store: &Store, user: Option<&User>, p: &mut [String], q: &mut HashMap<String, String>) {
    let index = store.index();
    let unseen = |s: &str| index.contains_key(s) && unseen_drive_file(store, user, s);
    for seg in p.iter_mut().skip(1) {
        if unseen(seg) {
            *seg = no_file_id(store, seg);
        }
    }
    for v in q.values_mut() {
        if v.split(',').any(&unseen) {
            *v = v.split(',').map(|x| if unseen(x) { no_file_id(store, x) } else { x.to_string() }).collect::<Vec<_>>().join(",");
        }
    }
}

/// The id every route should act on: `file` itself, or (with accounts, for a drive file `user` is
/// not in) [`no_file_id`], so reads, writes and live joins answer as for a made-up id.
pub fn seen_id(store: &Store, auth: bool, user: Option<&User>, file: &str) -> String {
    if auth && unseen_drive_file(store, user, file) { no_file_id(store, file) } else { file.to_string() }
}

/// Whether `rel` (a path from the server folder) is in a `+<id>` top folder: a shared drive's
/// name, which only its members may see (D7). Listings of folders drop these.
pub fn drive_top(rel: &str) -> bool {
    rel.trim_start_matches('/').split('/').next().is_some_and(|top| top.starts_with('+'))
}

/// An id that names no file, for [`unseen_drive_file`]: `file` backwards (same characters, so
/// every route reads it as it reads a made-up id), longer if that ever names one.
pub fn no_file_id(store: &Store, file: &str) -> String {
    let mut fake: String = file.chars().rev().collect();
    // Review 4 (L3): the stored index only; `path_of` walked the disk for every such request.
    let index = store.index();
    while index.contains_key(&fake) || fake == file {
        fake.push('0');
    }
    fake
}

/// Card 303 S2 (I2, Q4, lead decision 10 Dec): the ONE step that ends sharing when a move LANDS
/// across spaces with a drive on either side (into a drive, out of one, drive to drive). Every
/// move path calls it after the item is at `to` (ids already follow it), under the store lock,
/// only on success: store.rs file and folder move, batch_move.rs, transfer.rs (allow-list test
/// `every_move_path_calls_after_move_landed`). Rule: after landing, no named share, link setting
/// or public link exists on an item that is or was inside a drive. Into a drive this ends them
/// FOR GOOD (Undo moves the item back and restores nothing: "Bob and anyone with the link will
/// lose access"). Out of a drive it ends any left over from a crashed earlier landing. Idempotent:
/// nothing to end changes nothing, so a redo after a crash is safe.
pub fn after_move_landed(store: &Store, from: &str, to: &str) -> std::io::Result<()> {
    if crosses_a_drive(store, from, to) { end_all_within(store, to) } else { Ok(()) }
}

fn crosses_a_drive(store: &Store, from: &str, to: &str) -> bool {
    crate::store::space_of(from) != crate::store::space_of(to) && (in_a_drive(store, to) || in_a_drive(store, from))
}

/// Every share and public link of what is at or under `root` ends. One that can't doesn't stop the
/// other (card 514): both are tried, twice at most, and the first error is returned.
pub fn end_all_within(store: &Store, root: &str) -> std::io::Result<()> {
    let shares = twice(|| forget_within(store, root));
    let links = twice(|| crate::publiclink::forget_within(store, root));
    shares.and(links)
}

/// [`after_move_landed`] for many files, each (id, from, to): in one go and by id, so no failed
/// look at one of them leaves the others shared (card 514).
pub fn after_files_landed(store: &Store, landed: &[(String, String, String)]) -> std::io::Result<()> {
    let ids: HashSet<String> = landed.iter().filter(|(_, from, to)| crosses_a_drive(store, from, to)).map(|(id, ..)| id.clone()).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let shares = twice(|| forget_ids(store, &ids, &HashSet::new()));
    let links = twice(|| crate::publiclink::forget_files(store, &ids));
    shares.and(links)
}

/// Card 356: the answer (404) for a folder someone can't see, the same as for one that doesn't exist.
pub const NOT_SHARED: &str = "This doesn't exist or isn't shared with you.";

/// How a request names a folder ([`Access::folder_for`]).
pub enum FolderBy<'a> {
    Path(&'a str),
    Id(&'a str),
}

/// A folder the asker may see: where it is, its id and their role there.
pub struct Folder {
    pub path: String,
    pub id: String,
    pub role: Role,
}

/// Not there, or not for this person: always answered 404 with these words.
pub struct NotFound(pub &'static str);

pub const DRIVE_FIXED: &str = "A shared drive's own folder and Bin can't be moved, renamed or changed this way.";
pub const DRIVE_OUT_MANAGER: &str = "Only the drive's Managers can move things out of it.";
pub const DRIVE_OUT_ONLY_MINE: &str = "Things from a shared drive can only move to your own files or another shared drive.";
pub const HOLDS_A_DRIVE: &str = "Part of that folder belongs to a shared drive you are not in, so it can't be put there.";
pub const NOT_LISTED: &str = "That folder isn't in the list of files yet. Reload the page and try again.";
pub const DRIVE_IN_ONLY_OWNER: &str = "Only its owner can move it into a shared drive.";

/// [`Access::unseen_drive`], on the drives and spaces themselves (for a view still being built).
fn unseen_drive<'p>(drives: &HashMap<String, Role>, homes: &std::collections::HashSet<String>, path: &'p str) -> Option<&'p str> {
    let space = crate::store::space_of(path);
    let not_in = |drive: &str| drives.get(drive).copied().unwrap_or(Role::None) == Role::None;
    if crate::drives::is_drive_space(space) {
        return not_in(space).then_some(space);
    }
    // Most paths end here: one short search, for every file in a list.
    if !path.contains("/+") || homes.contains(space) {
        return None;
    }
    path.split('/').skip(1).find(|piece| crate::drives::looks_like_a_drive(piece) && not_in(&piece.to_ascii_lowercase()))
}

/// `relpath` lies in a shared drive, or in what may be a second copy of one: only then is a view
/// needed to say whose it is ([`Access::unseen_drive`]).
pub fn may_be_in_a_drive(store: &Store, relpath: &str) -> bool {
    store.spaces && (relpath.starts_with('+') || relpath.contains("/+"))
}

/// Card 407: closed to someone who is in no drive at all (a visitor with a public link).
pub fn drive_only(store: &Store, relpath: &str) -> bool {
    may_be_in_a_drive(store, relpath) && unseen_drive(&HashMap::new(), &crate::driveview::homes(store), relpath).is_some()
}

pub fn in_a_drive(store: &Store, relpath: &str) -> bool {
    store.spaces && crate::drives::is_drive_space(crate::store::space_of(relpath))
}

pub fn saved(store: &Store, item: Item, relpath: &str, you: Role, skipped: Vec<String>) -> Value {
    let mut v = describe(store, item, relpath, you);
    if !skipped.is_empty() {
        v["note"] = json!(format!(
            "{} no longer {} an account here, so nothing changed for them.",
            skipped.join(", "),
            if skipped.len() == 1 { "has" } else { "have" }
        ));
    }
    v["skipped"] = json!(skipped);
    v
}

// Tests: spaces.rs (folder sharing, migration) and parity.py (the HTTP side).

#[cfg(test)]
#[path = "sharing_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "owner_shares_tests.rs"]
mod owner_shares_tests;

#[cfg(test)]
#[path = "access_cache_tests.rs"]
mod access_cache_tests;

#[cfg(test)]
#[path = "perm_cache_tests.rs"]
mod perm_cache_tests;

#[cfg(test)]
#[path = "share_access_tests.rs"]
mod share_access_tests;

#[cfg(test)]
#[path = "save_view_tests.rs"]
mod save_view_tests;
