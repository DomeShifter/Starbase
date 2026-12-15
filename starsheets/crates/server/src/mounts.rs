//! Resolve My Files and Photos settings against administrator-provisioned bind mounts.
//!
//! The deployment administrator mounts a directory under `Store::root`, inside the
//! target user's space in a dedicated subdirectory without nested mounts, and records it in `.starsheets/mounts.json`. For example:
//! `{"<account key>": {"library": "ann/starbase-mounts/Photo Library"}}`. The account key is stored in
//! the user's preferences and changes if the account is removed and recreated.
//!
//! The client selects an assigned ID or a folder inside My Files. These functions
//! resolve settings. File, folder and background-worker access must enforce the
//! resulting boundaries before a route exposes the settings.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStringExt as _;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::auth::{self, User};
use crate::spaces;
use crate::store::{self, Store};

/// This namespace stays private even if an assignment is removed or its mount disappears.
pub(crate) const DIRECTORY: &str = "starbase-mounts";

pub fn private_path(path: &str) -> bool {
    path.split('/').nth(1) == Some(DIRECTORY)
}

pub fn account_mount_dir(username: &str) -> String {
    store::join(username, DIRECTORY)
}

pub fn within(path: &str, root: &str) -> bool {
    path == root || path.strip_prefix(root).is_some_and(|tail| tail.starts_with('/'))
}

/// The server folders `path`'s own account holds right now (card 246): a share of something in
/// a linked folder works only while its owner still has that folder, so an unassigned or
/// vanished mount stops every share of it cleanly.
pub fn owner_roots(store: &Store, path: &str) -> Vec<String> {
    let owner = store::space_of(path);
    auth::users(store).into_iter().find(|u| u.username == owner).map(|u| choices(store, &u).into_values().collect()).unwrap_or_default()
}

/// Whether `path` sits in a linked folder its owner holds right now (see [`owner_roots`]).
pub fn live_for_owner(store: &Store, path: &str) -> bool {
    owner_roots(store, path).iter().any(|root| within(path, root))
}

const KEY: &str = "mount_account";
const SELECTION: &str = "library_roots";
const PATHS: &str = "library_paths";
const MAX_PATHS: usize = 32;

/// A Photos source can be an assigned bind mount or an existing folder relative to My Files.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotosChoice {
    Mount(String),
    Folder(String),
}

/// A missing or revoked selected root stays unavailable until the account changes its selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Root {
    Available(String),
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roots {
    pub my_files: Root,
    pub photos: Root,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    id: String,
    path: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum SavedPhotos {
    Mount(Assignment),
    Folder(String),
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SavedRoots {
    my_files: Option<Assignment>,
    photos: Option<SavedPhotos>,
}

#[derive(Debug, Clone)]
struct Mount {
    // Read before card 116 step 3 (overlap refusal); kept in the parsed table.
    #[allow(dead_code)]
    device: Vec<u8>,
    #[allow(dead_code)]
    source: PathBuf,
    /// The filesystem type (after the ` - ` in mountinfo), e.g. `ext4` or `cifs`.
    fstype: Vec<u8>,
}

/// The same container path may have stacked mounts. Refuse ambiguous locations.
type MountTable = HashMap<PathBuf, Option<Mount>>;

/// Generate and persist a provisioning key for the test fixture.
#[cfg(test)]
pub fn account_key(store: &Store, user: &User) -> io::Result<String> {
    check_account(store, user)?;
    spaces::update_prefs(store, &user.username, |prefs| {
        if let Some(key) = prefs.get(KEY).and_then(Value::as_str).filter(|key| valid_key(key)) {
            return key.to_string();
        }
        let key = store::random_hex(16);
        prefs.insert(KEY.to_string(), json!(key));
        key
    })
}

/// The verified IDs and container-relative targets assigned to this account.
pub fn choices(store: &Store, user: &User) -> BTreeMap<String, String> {
    if !valid_account_name(store, user) {
        return BTreeMap::new();
    }
    let prefs = spaces::prefs_for_display(store, &user.username);
    prefs.get(KEY).map_or_else(BTreeMap::new, |key| choices_with(store, user, Some(key), &mount_table()))
}

/// Report the caller's choices and effective paths, including an unavailable saved selection.
pub fn settings(store: &Store, user: &User) -> Value {
    let prefs = spaces::prefs_for_display(store, &user.username);
    let selected = prefs.get(SELECTION).and_then(|v| serde_json::from_value::<SavedRoots>(v.clone()).ok()).unwrap_or_default();
    let photos = selected.photos.map(|choice| match choice {
        SavedPhotos::Folder(path) => PhotosChoice::Folder(path),
        SavedPhotos::Mount(assignment) => PhotosChoice::Mount(assignment.id),
    });
    let path = |root| match root {
        Root::Available(path) => Some(path),
        Root::Unavailable => None,
    };
    let current = roots(store, user);
    json!({
        "mounts": choices(store, user),
        "selected": {"my_files": selected.my_files.map(|a| a.id), "photos": photos},
        "roots": {"my_files": path(current.my_files), "photos": path(current.photos)},
    })
}

/// Read current roots. With no preference, keep the legacy My Files space and use it for Photos.
pub fn roots(store: &Store, user: &User) -> Roots {
    if !store.spaces {
        return Roots { my_files: Root::Available(String::new()), photos: Root::Available(String::new()) };
    }
    if !valid_account_name(store, user) {
        return Roots { my_files: Root::Unavailable, photos: Root::Unavailable };
    }
    configured_roots(store, user).unwrap_or_else(|| resolve(store, user, &SavedRoots::default(), &BTreeMap::new()))
}

/// The single-root view for clients: My files is ALWAYS the account's own space (card 170: it is
/// never listed; added Drive folders, including a mount the old form chose for My files, are
/// extra folders and never replace it). Photos: the first folder it covers. None until anything
/// was saved, so existing accounts keep their default views.
pub fn configured_roots(store: &Store, user: &User) -> Option<Roots> {
    if !store.spaces || !valid_account_name(store, user) {
        return None;
    }
    let my_files = Root::Available(user.username.clone());
    if saved_paths(store, user).is_some() {
        let photos = photo_scope(store, user).and_then(|roots| roots.into_iter().next()).unwrap_or(Root::Available(user.username.clone()));
        return Some(Roots { my_files, photos });
    }
    legacy_roots(store, user).map(|legacy| Roots { my_files, photos: legacy.photos })
}

/// The roots the old single-root form saved (before the lists existed), as it resolved them:
/// My files may be a mount here. Only the upgrade to lists reads this.
fn legacy_roots(store: &Store, user: &User) -> Option<Roots> {
    legacy_roots_in(store, user, &spaces::prefs_for_display(store, &user.username))
}

/// [`legacy_roots`] from a map already read (the locked one, for a write).
fn legacy_roots_in(store: &Store, user: &User, prefs: &Map<String, Value>) -> Option<Roots> {
    let selection = prefs.get(SELECTION)?;
    let choices = prefs.get(KEY).map_or_else(BTreeMap::new, |key| choices_with(store, user, Some(key), &mount_table()));
    Some(resolve_saved(store, user, selection, &choices))
}

/// The folders Photos covers for this account. None means nothing was chosen: everything
/// outside the private mount space. An empty list covers nothing.
pub fn photo_scope(store: &Store, user: &User) -> Option<Vec<Root>> {
    if !store.spaces || !valid_account_name(store, user) {
        return None;
    }
    let table = mount_table();
    let saved = current_paths(store, user, &table);
    let added = paths_with(store, user, Kind::Photos, &saved, &table).into_iter().map(|(_, root)| root);
    match saved.photos_mode {
        // All of My files and nothing added: as never choosing, so shared-with-me pictures stay visible.
        PhotosMode::All if saved.photos.is_empty() => None,
        PhotosMode::All => Some(std::iter::once(Root::Available(user.username.clone())).chain(added).collect()),
        PhotosMode::Only => Some(paths_with(store, user, Kind::PhotosOnly, &saved, &table).into_iter().map(|(_, root)| root).chain(added).collect()),
    }
}

/// The Photos folders the account listed itself (Settings > Folders) that can be reached now.
/// Empty when it never listed any, or listed only its whole space: Photos then stays as the
/// per-folder switches set it.
pub fn listed_photo_folders(store: &Store, user: &User) -> Vec<String> {
    if !store.spaces || !valid_account_name(store, user) {
        return Vec::new();
    }
    photo_scope(store, user)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|root| match root {
            Root::Available(path) => Some(path),
            Root::Unavailable => None,
        })
        .collect()
}

/// Whether Photos covers `path`. A folder in the account's own space reaches into the private
/// mount space only when that folder is itself inside it.
pub fn photo_allows(scope: Option<&[Root]>, path: &str) -> bool {
    match scope {
        None => !private_path(path),
        Some(roots) => roots.iter().any(|root| match root {
            Root::Available(root) => within(path, root) && (!private_path(path) || private_path(root)),
            Root::Unavailable => false,
        }),
    }
}

/// List only immediate, selectable folders inside the proposed My Files root.
pub fn browse(store: &Store, user: &User, mount: Option<&str>, folder: &str) -> io::Result<Vec<String>> {
    check_account(store, user)?;
    let unavailable = || io::Error::new(io::ErrorKind::InvalidInput, "Choose an existing folder inside My files.");
    let root = match mount {
        None => user.username.clone(),
        Some(id) => choices(store, user).remove(id).ok_or_else(unavailable)?,
    };
    if !folder.is_empty() && !is_relative(folder) {
        return Err(unavailable());
    }
    let path = if folder.is_empty() { root.clone() } else { store::join(&root, folder) };
    let mine = choices(store, user);
    let allowed = |path: &str| (!private_path(path) || private_path(&root) || in_own_mount(path, &mine)) && safe_folder(store, path);
    if !allowed(&path) {
        return Err(unavailable());
    }
    let mut folders: Vec<_> = fs::read_dir(store.full(&path))?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| is_relative(name) && allowed(&store::join(&path, name)))
        // Card 303: a shared drive's `+<id>` is for its members only, never offered here.
        .filter(|name| !crate::sharing::drive_top(&store::join(&path, name)))
        .collect();
    folders.sort_by_cached_key(|name| (name.to_lowercase(), name.clone()));
    Ok(folders)
}

/// Face metadata has its own identity even when rendered thumbnail bytes are shared. The scope
/// depends on the account only, never on which folders the account lists, so adding or removing
/// a path keeps every face and name. An account that never chose a library keeps the plain model.
pub fn face_model(store: &Store, user: Option<&User>, model: &str) -> String {
    let Some(user) = user else { return model.to_string() };
    let scope = match saved_paths(store, user) {
        Some(saved) => saved.face_scope,
        None => legacy_face_scope(store, user),
    };
    match scope {
        Some(scope) => format!("{model}:{scope}"),
        None => model.to_string(),
    }
}

/// What `face_model` used before accounts listed several folders: unchanged, so faces already
/// stored under it stay findable (it is saved as the account's scope on the first list change).
fn legacy_face_scope(store: &Store, user: &User) -> Option<String> {
    legacy_face_scope_in(store, user, &spaces::prefs_for_display(store, &user.username))
}

/// [`legacy_face_scope`] from a map already read (the locked one, for a write).
fn legacy_face_scope_in(store: &Store, user: &User, prefs: &Map<String, Value>) -> Option<String> {
    use sha2::{Digest as _, Sha256};

    // From the stored selection, whether or not its mount is up right now: the scope must not change when a mount is down.
    let (_, root) = stored_roots_in(store, user, prefs)?;
    let Some(key) = prefs.get(KEY).and_then(Value::as_str).filter(|key| valid_key(key)) else { return Some("unavailable".into()) };
    Some(hex::encode(Sha256::digest(format!("{key}\0{}\0{root}", user.username))))
}

/// The My Files and Photos paths of the saved single-root selection, available or not.
/// From a map already read (the locked one, for a write).
fn stored_roots_in(store: &Store, user: &User, prefs: &Map<String, Value>) -> Option<(String, String)> {
    if !store.spaces || !valid_account_name(store, user) {
        return None;
    }
    let saved = serde_json::from_value::<SavedRoots>(prefs.get(SELECTION)?.clone()).ok()?;
    let files = saved.my_files.as_ref().map_or_else(|| user.username.clone(), |a| a.path.clone());
    let photos = match &saved.photos {
        None => files.clone(),
        Some(SavedPhotos::Mount(a)) => a.path.clone(),
        Some(SavedPhotos::Folder(f)) => store::join(&files, f),
    };
    Some((files, photos))
}

fn resolve_saved(store: &Store, user: &User, selection: &Value, choices: &BTreeMap<String, String>) -> Roots {
    let Ok(saved) = serde_json::from_value::<SavedRoots>(selection.clone()) else {
        return Roots { my_files: Root::Unavailable, photos: Root::Unavailable };
    };
    resolve(store, user, &saved, choices)
}

/// Replace both settings atomically under the server's store lock. None means the legacy
/// space for My Files and the effective My Files root for Photos.
pub fn set_roots(store: &Store, user: &User, my_files: Option<&str>, photos: Option<PhotosChoice>) -> io::Result<Roots> {
    check_account(store, user)?;
    set_with(store, user, my_files, photos, &mount_table())
}

fn set_with(store: &Store, user: &User, my_files: Option<&str>, photos: Option<PhotosChoice>, table: &MountTable) -> io::Result<Roots> {
    spaces::try_update_prefs(store, &user.username, |prefs| set_in(store, user, my_files, photos, table, prefs))
}

/// [`set_with`] under the person's lock ([`spaces::try_update_prefs`]).
fn set_in(
    store: &Store,
    user: &User,
    my_files: Option<&str>,
    photos: Option<PhotosChoice>,
    table: &MountTable,
    prefs: &mut Map<String, Value>,
) -> io::Result<Roots> {
    // Everything written back comes from the locked `prefs`, never a fresh lossy read (review round 2).
    let first_scope = saved_paths_in(user, prefs).is_none().then(|| legacy_face_scope_in(store, user, prefs));
    let choices = choices_with(store, user, prefs.get(KEY), table);
    let assigned = |id: &str| -> io::Result<Assignment> {
        choices
            .get(id)
            .map(|path| Assignment { id: id.to_string(), path: path.clone() })
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "That mount is not assigned or is unavailable."))
    };
    let my_files = my_files.map(assigned).transpose()?;
    let photos = match photos {
        Some(PhotosChoice::Mount(id)) => Some(SavedPhotos::Mount(assigned(&id)?)),
        Some(PhotosChoice::Folder(path)) => Some(SavedPhotos::Folder(path.strip_prefix('/').unwrap_or(&path).to_string())),
        None => None,
    };
    let saved = SavedRoots { my_files, photos };
    let resolved = resolve(store, user, &saved, &choices);
    if resolved.my_files == Root::Unavailable || resolved.photos == Root::Unavailable {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Choose an existing Photos folder inside My files or an assigned mount."));
    }
    if saved.my_files.is_none() && saved.photos.is_none() {
        prefs.remove(SELECTION);
    } else {
        if !prefs.get(KEY).and_then(Value::as_str).is_some_and(valid_key) {
            prefs.insert(KEY.to_string(), json!(store::random_hex(16)));
        }
        prefs.insert(SELECTION.to_string(), json!(saved));
    }
    if let Some(mut list) = saved_paths_in(user, prefs) {
        // The older single-folder form replaces the lists with one folder each.
        let one = |root: &Root, old: &[LibraryPath]| match root {
            Root::Available(path) => {
                vec![LibraryPath { id: store::random_hex(4), path: path.clone(), label: old.first().map(|p| p.label.clone()).unwrap_or_default() }]
            }
            Root::Unavailable => Vec::new(),
        };
        // Written in the version-1 form, so the next read sorts it into version 2 (spec "Migration").
        list.drive = one(&resolved.my_files, &list.drive);
        list.photos = one(&resolved.photos, &list.photos);
        list.photos_only.clear();
        list.version = 0;
        prefs.insert(PATHS.to_string(), json!(list));
    } else if let Some(face_scope) = first_scope {
        // First change through the old form: write the lists now, keeping the face scope it had before this change.
        let one = |root: &Root| match root {
            Root::Available(path) => vec![LibraryPath { id: store::random_hex(4), path: path.clone(), label: String::new() }],
            Root::Unavailable => Vec::new(),
        };
        prefs.insert(
            PATHS.to_string(),
            json!(SavedPaths { drive: one(&resolved.my_files), photos: one(&resolved.photos), face_scope, ..SavedPaths::default() }),
        );
    }
    Ok(resolved)
}

fn resolve(store: &Store, user: &User, saved: &SavedRoots, choices: &BTreeMap<String, String>) -> Roots {
    let mounted = |a: &Assignment| {
        if choices.get(&a.id) == Some(&a.path) { Root::Available(a.path.clone()) } else { Root::Unavailable }
    };
    let my_files = saved.my_files.as_ref().map_or_else(|| Root::Available(user.username.clone()), mounted);
    let photos = match &saved.photos {
        None => my_files.clone(),
        Some(SavedPhotos::Mount(assignment)) => mounted(assignment),
        Some(SavedPhotos::Folder(folder)) => {
            if let Root::Available(base) = &my_files
                && is_relative(folder)
            {
                let path = store::join(base, folder);
                let allowed = !private_path(&path) || private_path(base) || in_own_mount(&path, choices);
                if allowed && safe_folder(store, &path) { Root::Available(path) } else { Root::Unavailable }
            } else {
                Root::Unavailable
            }
        }
    };
    Roots { my_files, photos }
}

/// One folder an account lists for Drive or Photos: a logical path inside the store.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct LibraryPath {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drive,
    /// Photos' added folders: outside My files (mounts, server folders given to the account).
    Photos,
    /// Photos "only these folders": folders inside My files, used when `photos_mode` is `only`.
    PhotosOnly,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Kind> {
        match name {
            "drive" => Some(Kind::Drive),
            "photos" => Some(Kind::Photos),
            "photos-only" => Some(Kind::PhotosOnly),
            _ => None,
        }
    }

    pub fn photos(self) -> bool {
        matches!(self, Kind::Photos | Kind::PhotosOnly)
    }
}

/// Where Photos looks inside My files: all of it, or only the `photos_only` folders.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotosMode {
    #[default]
    All,
    Only,
}

impl PhotosMode {
    pub fn parse(name: &str) -> Option<PhotosMode> {
        match name {
            "all" => Some(PhotosMode::All),
            "only" => Some(PhotosMode::Only),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            PhotosMode::All => "all",
            PhotosMode::Only => "only",
        }
    }
}

/// The stored lists' format. Version 2 (card 170): My files is always there and never listed;
/// the lists hold only added folders, and Photos has its own mode and "only" list.
const VERSION: u32 = 2;

/// The account's own lists. Each account keeps its own, in its preferences. Removing a folder
/// only edits this list: files, index rows, faces and names stay, so adding it again restores them.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct SavedPaths {
    #[serde(default)]
    version: u32,
    drive: Vec<LibraryPath>,
    photos: Vec<LibraryPath>,
    #[serde(default)]
    photos_mode: PhotosMode,
    #[serde(default)]
    photos_only: Vec<LibraryPath>,
    /// The suffix of `face_model`, fixed when the lists are first written.
    face_scope: Option<String>,
}

impl SavedPaths {
    fn list(&mut self, kind: Kind) -> &mut Vec<LibraryPath> {
        match kind {
            Kind::Drive => &mut self.drive,
            Kind::Photos => &mut self.photos,
            Kind::PhotosOnly => &mut self.photos_only,
        }
    }

    fn get(&self, kind: Kind) -> &[LibraryPath] {
        match kind {
            Kind::Drive => &self.drive,
            Kind::Photos => &self.photos,
            Kind::PhotosOnly => &self.photos_only,
        }
    }
}

/// A folder in the account's own space, outside its private mount space: inside My files (A13).
fn in_my_files(user: &User, path: &str) -> bool {
    within(path, &user.username) && !private_path(path)
}

/// Bring lists saved before version 2 to version 2 (spec "Migration"). Returns the Drive
/// entries dropped because My files already holds them.
fn upgrade(user: &User, mut saved: SavedPaths) -> (SavedPaths, Vec<String>) {
    if saved.version >= VERSION {
        return (saved, Vec::new());
    }
    let (inside, drive): (Vec<_>, Vec<_>) = std::mem::take(&mut saved.drive).into_iter().partition(|e| in_my_files(user, &e.path));
    let (mine, photos): (Vec<_>, Vec<_>) = std::mem::take(&mut saved.photos).into_iter().partition(|e| in_my_files(user, &e.path));
    // The whole space listed = "all of My files". Otherwise Photos keeps exactly what it covered:
    // the folders inside My files become "only these folders" (none listed covers none of it).
    let whole = mine.iter().any(|e| e.path == user.username);
    saved.photos_mode = if whole { PhotosMode::All } else { PhotosMode::Only };
    saved.photos_only = if whole { Vec::new() } else { mine };
    saved.drive = drive;
    saved.photos = photos;
    saved.version = VERSION;
    (saved, inside.into_iter().map(|e| e.path).filter(|p| !p.is_empty()).collect())
}

/// The stored lists, upgraded, and whether they were stored as version 2 already.
fn stored_paths(store: &Store, user: &User) -> Option<(SavedPaths, Vec<String>, bool)> {
    stored_paths_in(user, &spaces::prefs_for_display(store, &user.username))
}

/// [`stored_paths`] from a map already read (the locked one, for a write).
fn stored_paths_in(user: &User, prefs: &Map<String, Value>) -> Option<(SavedPaths, Vec<String>, bool)> {
    // A damaged list fails closed (nothing listed), never back to everything.
    prefs.get(PATHS).map(|v| {
        let saved: SavedPaths = serde_json::from_value(v.clone()).unwrap_or_default();
        let current = saved.version >= VERSION;
        let (saved, dropped) = upgrade(user, saved);
        (saved, dropped, current)
    })
}

fn saved_paths(store: &Store, user: &User) -> Option<SavedPaths> {
    stored_paths(store, user).map(|(saved, _, _)| saved)
}

fn saved_paths_in(user: &User, prefs: &Map<String, Value>) -> Option<SavedPaths> {
    stored_paths_in(user, prefs).map(|(saved, _, _)| saved)
}

/// The lists in force: the stored ones, or (never saved) the ones the old single-root settings imply.
fn current_paths(store: &Store, user: &User, table: &MountTable) -> SavedPaths {
    let prefs = spaces::prefs_for_display(store, &user.username);
    let _ = table;
    saved_paths_in(user, &prefs).unwrap_or_else(|| upgrade(user, legacy_paths(store, user, &prefs)).0)
}

/// A folder the account can already reach: its own part of the store, or a mount the
/// administrator assigned to it. Never another account's files or mounts.
fn reachable(store: &Store, user: &User, path: &str, choices: &BTreeMap<String, String>) -> bool {
    // A server folder given to this account counts even when it sits in another account's space
    // (one folder can be given to several accounts, card 116 step 3).
    is_relative(path) && safe_folder(store, path) && (in_own_mount(path, choices) || (store::space_of(path) == user.username && !private_path(path)))
}

fn paths_with(store: &Store, user: &User, kind: Kind, saved: &SavedPaths, table: &MountTable) -> Vec<(LibraryPath, Root)> {
    let prefs = spaces::prefs_for_display(store, &user.username);
    let choices = choices_with(store, user, prefs.get(KEY), table);
    saved
        .get(kind)
        .iter()
        .map(|entry| {
            let ok = reachable(store, user, &entry.path, &choices) && (kind != Kind::PhotosOnly || in_my_files(user, &entry.path));
            let root = if ok { Root::Available(entry.path.clone()) } else { Root::Unavailable };
            (entry.clone(), root)
        })
        .collect()
}

/// The account's added folders for one list (My files itself is never listed), with whether
/// each can be reached now.
pub fn library_paths(store: &Store, user: &User, kind: Kind) -> io::Result<Vec<(LibraryPath, Root)>> {
    check_account(store, user)?;
    Ok(library_paths_with(store, user, kind, &mount_table()))
}

fn library_paths_with(store: &Store, user: &User, kind: Kind, table: &MountTable) -> Vec<(LibraryPath, Root)> {
    paths_with(store, user, kind, &current_paths(store, user, table), table)
}

/// Whether `folder` is inside My files while the account's Photos setting is "all of My files"
/// (card 170): Photos then shows its pictures straight away, never "Show this folder as photos?".
pub fn photos_whole_space(store: &Store, user: &User, folder: &str) -> bool {
    store.spaces
        && valid_account_name(store, user)
        && photos_mode(store, user) == PhotosMode::All
        && (folder == user.username || folder.starts_with(&format!("{}/", user.username)))
}

/// Where Photos looks inside My files ("all" or "only"), for Settings.
pub fn photos_mode(store: &Store, user: &User) -> PhotosMode {
    current_paths(store, user, &mount_table()).photos_mode
}

/// The version-1 lists an account that never saved any had: one folder per list, from the old
/// single-root settings.
fn legacy_paths(store: &Store, user: &User, prefs: &Map<String, Value>) -> SavedPaths {
    let legacy = legacy_roots_in(store, user, prefs)
        .unwrap_or(Roots { my_files: Root::Available(user.username.clone()), photos: Root::Available(user.username.clone()) });
    let one = |kind: Kind| {
        let root = if kind == Kind::Drive { &legacy.my_files } else { &legacy.photos };
        let path = match (root, stored_roots_in(store, user, prefs)) {
            (Root::Available(path), _) => path.clone(),
            (_, Some((files, photos))) => {
                if kind == Kind::Drive {
                    files
                } else {
                    photos
                }
            }
            _ => String::new(),
        };
        vec![LibraryPath { id: "main".into(), path, label: String::new() }]
    };
    SavedPaths { drive: one(Kind::Drive), photos: one(Kind::Photos), face_scope: legacy_face_scope_in(store, user, prefs), ..SavedPaths::default() }
}

/// The lists to write on a change, upgraded; logs (once, on the write that upgrades them) each
/// Drive entry dropped because My files holds it (A12).
fn materialise(store: &Store, user: &User, prefs: &Map<String, Value>) -> SavedPaths {
    let (saved, dropped) = match stored_paths_in(user, prefs) {
        Some((saved, dropped, current)) => (saved, if current { Vec::new() } else { dropped }),
        None => upgrade(user, legacy_paths(store, user, prefs)),
    };
    for path in dropped {
        eprintln!("Folders: {}: Drive entry {path:?} dropped, it is inside My files.", user.username);
    }
    saved
}

fn clean_label(label: &str) -> io::Result<String> {
    let label = label.trim();
    if label.chars().count() > 80 || label.chars().any(char::is_control) {
        return Err(invalid("Use a name of at most 80 characters."));
    }
    Ok(label.to_string())
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.to_string())
}

fn not_found() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "That folder is not in your list.")
}

/// Why a folder can't go in a list as asked. `inside`: the list entry id holding it, `"me"`
/// (My files) or `"everyone"` (another account's space). `would_remove`: entries a containing
/// folder replaces (sent as a 409 until the client confirms with `remove_inside`).
#[derive(Debug)]
pub struct Refusal {
    message: String,
    pub inside: Option<String>,
    pub would_remove: Vec<LibraryPath>,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refusal {}

/// The structured refusal inside an error from `add_path`/`update_path`, if any.
pub fn refusal(error: &io::Error) -> Option<&Refusal> {
    error.get_ref().and_then(|e| e.downcast_ref::<Refusal>())
}

fn refuse(message: String, inside: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, Refusal { message, inside: Some(inside.to_string()), would_remove: Vec::new() })
}

fn entry_name(entry: &LibraryPath) -> &str {
    if entry.label.is_empty() { entry.path.rsplit('/').next().unwrap_or(&entry.path) } else { &entry.label }
}

/// Check a folder for one list. Returns the cleaned path and the ids of the entries inside it
/// (only with `remove_inside`; without it they are a 409 refusal).
#[allow(clippy::too_many_arguments)]
fn check_path(
    store: &Store,
    user: &User,
    kind: Kind,
    list: &[LibraryPath],
    skip: Option<&str>,
    path: &str,
    remove_inside: bool,
    table: &MountTable,
    prefs: &Map<String, Value>,
) -> io::Result<(String, Vec<String>)> {
    let path = path.strip_prefix('/').unwrap_or(path).trim_end_matches('/').to_string();
    let choices = choices_with(store, user, prefs.get(KEY), table);
    let anywhere = || invalid("Choose an existing folder in your own space or in a mount assigned to you.");
    if !is_relative(&path) || !safe_folder(store, &path) {
        return Err(anywhere());
    }
    let given = in_own_mount(&path, &choices);
    if kind == Kind::PhotosOnly {
        if !in_my_files(user, &path) || path == user.username {
            return Err(invalid("Choose a folder inside My files."));
        }
    } else if in_my_files(user, &path) && !given {
        return Err(refuse("This is already in Folders, inside My files.".into(), "me"));
    } else if user.owner && !given && !private_path(&path) && auth::users(store).iter().any(|u| u.username == store::space_of(&path)) {
        return Err(refuse("This is already in Folders, inside Everyone's files.".into(), "everyone"));
    }
    if !reachable(store, user, &path, &choices) {
        return Err(anywhere());
    }
    let others = || list.iter().filter(|other| Some(other.id.as_str()) != skip && private_path(&other.path) == private_path(&path));
    if let Some(other) = others().find(|other| within(&path, &other.path)) {
        let message = if other.path == path {
            "This folder is already in Folders.".to_string()
        } else {
            format!("This is already in Folders, inside {}.", entry_name(other))
        };
        return Err(refuse(message, &other.id));
    }
    let contained: Vec<LibraryPath> = others().filter(|other| within(&other.path, &path)).cloned().collect();
    if !contained.is_empty() && !remove_inside {
        let message = format!("Saving will remove {} folder(s) from the list, because they are inside this one.", contained.len());
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, Refusal { message, inside: None, would_remove: contained }));
    }
    Ok((path, contained.into_iter().map(|e| e.id).collect()))
}

/// Read, edit and write the account's lists in one go (stored as version 2 from then on).
fn change<T>(
    store: &Store,
    user: &User,
    table: &MountTable,
    edit: impl FnOnce(&mut SavedPaths, &Map<String, Value>) -> io::Result<T>,
) -> io::Result<T> {
    let _ = table;
    check_account(store, user)?;
    // The lists are read from the locked map, inside the one read-change-write (card 142 slice 0
    // review round 2): before, they came from a lossy read outside the lock, so a read error
    // gave the default lists, which were then saved over the person's real ones.
    spaces::try_update_prefs(store, &user.username, |prefs| {
        let mut saved = materialise(store, user, prefs);
        let done = edit(&mut saved, prefs)?;
        saved.version = VERSION;
        if !prefs.get(KEY).and_then(Value::as_str).is_some_and(valid_key) {
            prefs.insert(KEY.to_string(), json!(store::random_hex(16)));
        }
        prefs.insert(PATHS.to_string(), json!(saved));
        Ok(done)
    })
}

/// A folder the Drive renamed or moved (card 275): every account's Photos picks at or inside
/// `from` (its own, or one shared with it) now point at `to`, so Photos keeps showing it.
/// Only stored lists change; one that can't be written is reported and left as it was.
pub(crate) fn folder_moved(store: &Store, from: &str, to: &str) {
    if !store.spaces || from == to {
        return;
    }
    for user in crate::auth::users(store) {
        // Nothing is written when no path changed (try_update_prefs compares).
        let moved = spaces::update_prefs(store, &user.username, |prefs| {
            let Some(Value::Object(lists)) = prefs.get_mut(PATHS) else { return };
            for key in ["photos", "photos_only"] {
                let Some(Value::Array(entries)) = lists.get_mut(key) else { continue };
                for entry in entries.iter_mut() {
                    let Some(Value::String(path)) = entry.get_mut("path") else { continue };
                    if path == from {
                        *path = to.to_string();
                    } else if let Some(tail) = path.strip_prefix(&format!("{from}/")) {
                        *path = format!("{to}/{tail}");
                    }
                }
            }
        });
        if let Err(e) = moved {
            eprintln!("Photos: couldn't move {}'s Photos folders: {e}", user.username);
        }
    }
}

/// Card 170 dry run: the same checks as an add (or a change of entry `skip`), without writing.
/// Ok = it can be saved as it is; errors are the same 400/409 refusals the real save gives.
pub fn check_only(store: &Store, user: &User, kind: Kind, skip: Option<&str>, path: &str) -> io::Result<()> {
    check_account(store, user)?;
    let table = mount_table();
    let prefs = spaces::try_prefs(store, &user.username)?;
    let mut saved = materialise(store, user, &prefs);
    check_path(store, user, kind, saved.list(kind), skip, path, false, &table, &prefs).map(|_| ())
}

/// The result of an add or change: the entry, and the entries it replaced with their old
/// positions (for Undo: delete `entry`, then add each removed one back with its id and `at`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub entry: LibraryPath,
    pub removed: Vec<(usize, LibraryPath)>,
}

fn take_inside(list: &mut Vec<LibraryPath>, ids: &[String]) -> Vec<(usize, LibraryPath)> {
    let removed = list.iter().enumerate().filter(|(_, e)| ids.contains(&e.id)).map(|(at, e)| (at, e.clone())).collect();
    list.retain(|e| !ids.contains(&e.id));
    removed
}

#[cfg(test)]
pub fn add_path(store: &Store, user: &User, kind: Kind, path: &str, label: &str) -> io::Result<LibraryPath> {
    add_path_with(store, user, kind, path, label, &mount_table())
}

#[cfg(test)]
fn add_path_with(store: &Store, user: &User, kind: Kind, path: &str, label: &str, table: &MountTable) -> io::Result<LibraryPath> {
    add_path_full(store, user, kind, Add { path, label, ..Add::default() }, table).map(|c| c.entry)
}

/// One add request. `id`/`at` put back an entry Undo restores (a taken or bad id gets a new one).
#[derive(Default)]
pub struct Add<'a> {
    pub path: &'a str,
    pub label: &'a str,
    pub remove_inside: bool,
    pub id: Option<&'a str>,
    pub at: Option<usize>,
}

pub fn add_path_with_options(store: &Store, user: &User, kind: Kind, add: Add) -> io::Result<Changed> {
    add_path_full(store, user, kind, add, &mount_table())
}

fn add_path_full(store: &Store, user: &User, kind: Kind, add: Add, table: &MountTable) -> io::Result<Changed> {
    let label = clean_label(add.label)?;
    change(store, user, table, |saved, prefs| {
        let list = saved.list(kind);
        let (path, inside) = check_path(store, user, kind, list, None, add.path, add.remove_inside, table, prefs)?;
        if list.len() - inside.len() >= MAX_PATHS {
            return Err(invalid("That is too many folders."));
        }
        let removed = take_inside(list, &inside);
        let id = match add.id {
            Some(id) if valid_id(id) && !list.iter().any(|e| e.id == id) => id.to_string(),
            _ => store::random_hex(4),
        };
        let entry = LibraryPath { id, path, label };
        list.insert(add.at.unwrap_or(list.len()).min(list.len()), entry.clone());
        Ok(Changed { entry, removed })
    })
}

/// Change the name and/or the folder of one entry.
#[cfg(test)]
pub fn update_path(store: &Store, user: &User, kind: Kind, id: &str, path: Option<&str>, label: Option<&str>) -> io::Result<LibraryPath> {
    update_path_with_options(store, user, kind, id, path, label, false).map(|c| c.entry)
}

pub fn update_path_with_options(
    store: &Store,
    user: &User,
    kind: Kind,
    id: &str,
    path: Option<&str>,
    label: Option<&str>,
    remove_inside: bool,
) -> io::Result<Changed> {
    let table = mount_table();
    let label = label.map(clean_label).transpose()?;
    change(store, user, &table, |saved, prefs| {
        let list = saved.list(kind);
        list.iter().position(|entry| entry.id == id).ok_or_else(not_found)?;
        let mut removed = Vec::new();
        if let Some(path) = path {
            let (path, inside) = check_path(store, user, kind, list, Some(id), path, remove_inside, &table, prefs)?;
            removed = take_inside(list, &inside);
            let at = list.iter().position(|entry| entry.id == id).ok_or_else(not_found)?;
            list[at].path = path;
        }
        let at = list.iter().position(|entry| entry.id == id).ok_or_else(not_found)?;
        if let Some(label) = label {
            list[at].label = label;
        }
        Ok(Changed { entry: list[at].clone(), removed })
    })
}

/// Take a folder out of the list. Nothing on disk or in the index changes.
pub fn remove_path(store: &Store, user: &User, kind: Kind, id: &str) -> io::Result<LibraryPath> {
    change(store, user, &mount_table(), |saved, _| {
        let list = saved.list(kind);
        let at = list.iter().position(|entry| entry.id == id).ok_or_else(not_found)?;
        Ok(list.remove(at))
    })
}

/// Photos: look for pictures in all of My files, or only in the "only these folders" list.
pub fn set_photos_mode(store: &Store, user: &User, mode: PhotosMode) -> io::Result<PhotosMode> {
    change(store, user, &mount_table(), |saved, _| {
        saved.photos_mode = mode;
        Ok(mode)
    })
}

fn valid_account_name(store: &Store, user: &User) -> bool {
    store.spaces && auth::clean_username(&user.username).is_ok_and(|name| name == user.username)
}

fn check_account(store: &Store, user: &User) -> io::Result<()> {
    if valid_account_name(store, user) && auth::users(store).iter().any(|active| active.username == user.username) {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "This account cannot configure mounts."))
    }
}

fn valid_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether `path` lies inside one of the mounts assigned to this account (`choices`). Other
/// accounts' mounts and unassigned folders under `starbase-mounts` never count.
fn in_own_mount(path: &str, choices: &BTreeMap<String, String>) -> bool {
    choices.values().any(|mount| within(path, mount))
}

fn is_relative(path: &str) -> bool {
    !path.is_empty() && !path.chars().any(char::is_control) && store::rel(Some(path)).is_ok_and(|rel| rel == path)
}

fn safe_folder(store: &Store, path: &str) -> bool {
    store.no_links(path) && fs::symlink_metadata(store.full(path)).is_ok_and(|m| m.is_dir())
}

fn choices_with(store: &Store, _user: &User, key: Option<&Value>, table: &MountTable) -> BTreeMap<String, String> {
    let Some(key) = key.and_then(Value::as_str).filter(|key| valid_key(key)) else { return BTreeMap::new() };
    let grants = store.load_json(&store.meta().join("mounts.json"));
    let Some(mine) = grants.get(key).and_then(Value::as_object) else { return BTreeMap::new() };
    let Ok(root) = fs::canonicalize(&store.root) else { return BTreeMap::new() };
    mine.iter()
        .filter_map(|(id, path)| {
            let path = path.as_str()?;
            if !valid_id(id)
                || !is_relative(path)
                || !private_path(path)
                || path.split('/').count() != 3
                || !auth::users(store).iter().any(|u| u.username == store::space_of(path))
                || !safe_folder(store, path)
            {
                return None;
            }
            let target = root.join(path);
            table.get(&target)?.as_ref()?;
            if table.keys().any(|other| other != &target && other.starts_with(&target)) {
                return None;
            }
            Some((id.clone(), path.to_string()))
        })
        .collect()
}

// ---------------------------------------------------------------- extra folders in backups

/// Per extra folder: is it in Starbase's own backup? `.starsheets/mount-backup.json`, `{"<path>": bool}`
/// (path as in mounts.json). A folder without an entry follows `default_included`. Kept apart from
/// mounts.json, whose entries stay plain strings.
const BACKUP_CHOICES: &str = "mount-backup.json";
/// Filesystems that live on another machine (a NAS keeps its own snapshots of these).
const NETWORK_FS: &[&[u8]] = &[b"cifs", b"smb3", b"smbfs", b"nfs", b"nfs4"];

/// An extra folder (a bind mount from mounts.json) and whether Starbase's backup includes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ExtraFolder {
    /// `<account>/starbase-mounts/<name>`, relative to the files folder.
    pub path: String,
    pub account: String,
    pub name: String,
    /// The folder is a network share (cifs/smb3/nfs).
    pub network: bool,
    pub included: bool,
    /// "owner" when the owner chose; "network" / "local" when it follows the default.
    pub why: &'static str,
}

/// Every extra folder given out in mounts.json (any account), with its backup setting.
pub fn extra_folders(store: &Store) -> Vec<ExtraFolder> {
    extra_folders_with(store, &mount_table())
}

fn extra_folders_with(store: &Store, table: &MountTable) -> Vec<ExtraFolder> {
    let grants = store.load_json(&store.meta().join("mounts.json"));
    let chosen = store.load_json(&store.meta().join(BACKUP_CHOICES));
    let root = fs::canonicalize(&store.root).unwrap_or_else(|_| store.root.clone());
    let mut paths: Vec<&str> = grants
        .values()
        .filter_map(Value::as_object)
        .flat_map(|entries| entries.values().filter_map(Value::as_str))
        .filter(|path| is_relative(path) && private_path(path) && path.split('/').count() == 3)
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths
        .into_iter()
        .map(|path| {
            let mut parts = path.split('/');
            let (account, name) = (parts.next().unwrap_or("").to_string(), parts.nth(1).unwrap_or("").to_string());
            let network = table.get(&root.join(path)).and_then(Option::as_ref).is_some_and(|m| NETWORK_FS.contains(&m.fstype.as_slice()));
            let (included, why) = match chosen.get(path).and_then(Value::as_bool) {
                Some(on) => (on, "owner"),
                None if network => (false, "network"),
                None => (true, "local"),
            };
            ExtraFolder { path: path.to_string(), account, name, network, included, why }
        })
        .collect()
}

/// The owner includes an extra folder in Starbase's backup, or leaves it out.
pub fn set_backup(store: &Store, path: &str, included: bool) -> io::Result<ExtraFolder> {
    set_backup_with(store, path, included, &mount_table())
}

fn set_backup_with(store: &Store, path: &str, included: bool, table: &MountTable) -> io::Result<ExtraFolder> {
    if !extra_folders_with(store, table).iter().any(|f| f.path == path) {
        return Err(not_found());
    }
    let file = store.meta().join(BACKUP_CHOICES);
    let mut chosen = store.load_json(&file);
    chosen.insert(path.to_string(), json!(included));
    store.save_json(&file, &Value::Object(chosen))?;
    extra_folders_with(store, table).into_iter().find(|f| f.path == path).ok_or_else(not_found)
}

/// Exclude globs (rustic, gitignore syntax) for the extra folders left out of the backup. `**/`
/// because rustic matches globs against the full path on disk, wherever the files folder is.
pub fn backup_excludes(folders: &[ExtraFolder]) -> Vec<String> {
    let glob_of = |path: &str| {
        let mut glob = String::from("!**/");
        for c in path.chars() {
            if matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | '\\' | '!') {
                glob.push('\\');
            }
            glob.push(c);
        }
        glob
    };
    folders
        .iter()
        .filter_map(|f| {
            if !f.included {
                Some(glob_of(&f.path))
            } else if f.network {
                // An included network share: its hidden Bin stays out (the NAS's snapshots cover it).
                Some(format!("{}/{}", glob_of(&f.path), store::SHARE_BIN))
            } else {
                None
            }
        })
        .collect()
}

/// For the folder change source (changesource.rs): whether `path` (already canonical) is itself a
/// mount point, and the filesystem type of the mount it lives on (the longest mount above it).
pub(crate) fn mount_facts(path: &std::path::Path) -> (bool, Option<Vec<u8>>) {
    let table = mount_table();
    let here = table.contains_key(path);
    let fstype = path.ancestors().find_map(|a| table.get(a).map(|m| m.as_ref().map(|m| m.fstype.clone()))).flatten();
    (here, fstype)
}

/// Pretend a mount of type `fstype` sits at the full path `path` (changesource tests).
#[cfg(test)]
pub fn fake_mount_at(path: &std::path::Path, fstype: &str) {
    let mount = Mount { device: b"0:99".to_vec(), source: PathBuf::from("/sources/fixture"), fstype: fstype.as_bytes().to_vec() };
    FAKE_MOUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(path.to_path_buf(), Some(mount));
}

fn mount_table() -> MountTable {
    #[allow(unused_mut)]
    let mut table = fs::read("/proc/self/mountinfo").map_or_else(|_| HashMap::new(), |info| parse_mount_table(&info));
    #[cfg(test)]
    table.extend(FAKE_MOUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().map(|(k, v)| (k.clone(), v.clone())));
    table
}

/// Every settings file under `.starsheets` that `sharing::Access::build` reads (card 312 S2
/// review 1). An administrator may edit any of them by hand (mounts.json is meant to be), which
/// moves no `access_gen`, so the kept views key on their size, time and inode too.
const ACCESS_FILES: &[&str] = &[
    "mounts.json",       // linked folders given out: `choices`, `owner_roots`
    "mount-access.json", // view-only server folders: `view_only_roots`
    "sharing.json",      // file and folder shares
    "users.json",        // accounts, the owner flag
    "locked.json",       // Locked pictures
    "retired.json",      // removed accounts (shared drives)
    "missing.json",      // held ids
    "index.json",        // file ids
    "folders.json",      // folder ids
];

/// Size, modified time (s, ns) and inode of a file, or why it could not be read.
fn file_stamp(path: &std::path::Path) -> Result<(u64, i64, i64, u64), io::ErrorKind> {
    use std::os::unix::fs::MetadataExt as _;
    #[cfg(test)]
    if FAIL_STATS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().any(|r| path.starts_with(r)) {
        return Err(io::ErrorKind::Other);
    }
    fs::metadata(path).map(|m| (m.len(), m.mtime(), m.mtime_nsec(), m.ino())).map_err(|e| e.kind())
}

/// Card 312 S2: a stamp of everything a kept permission view (`sharing::Access::cached`) is
/// built from that no saved setting moves: what is mounted right now ([`choices`] reads the
/// mount table), the settings files in [`ACCESS_FILES`] as they are on disk (a hand edit), and
/// the shared drives' records (`+<id>/.drive.json`, `drives::mine`).
///
/// Review 2: the settings files sit on the NAS share in production, where each `stat` after a
/// quiet second is a network round trip (11 stats measured at 1.9-6.4 ms). So they are stat'ed
/// at most once per [`STAMP_EVERY`] per server folder ([`files_stamp`]), shared by every request;
/// the mount table (`/proc`, local) is still read per request. Starbase's own saves move
/// `access_gen` at once, so only a HAND edit waits for the next refresh (about 1 s).
pub(crate) fn table_stamp(store: &Store) -> u64 {
    use std::hash::{Hash, Hasher};
    // Tests: held whole, the machine's mount table too, which other jobs on the box move at any
    // moment (see `hold_files_stamp`).
    #[cfg(test)]
    if let Some(held) = HELD_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&store.root).copied() {
        return held;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fs::read("/proc/self/mountinfo").unwrap_or_default().hash(&mut h);
    files_stamp(store).hash(&mut h);
    #[cfg(test)]
    {
        // Only this test's own fake mounts: another test's never moves this one's stamp.
        let root = fs::canonicalize(&store.root).unwrap_or_else(|_| store.root.clone());
        let fakes = FAKE_MOUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut mine: Vec<_> = fakes.keys().filter(|k| k.starts_with(&root)).collect();
        mine.sort();
        mine.hash(&mut h);
    }
    h.finish()
}

/// Tests (card 312 S2 review 2): how many times the settings files of one server folder were
/// stat'ed (a "stat round": on a real server they sit on the NAS share, so each is a round trip).
#[cfg(test)]
static STAT_ROUNDS: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, u64>>> = std::sync::LazyLock::new(Default::default);

#[cfg(test)]
fn note_stat_round(root: &std::path::Path) {
    *STAT_ROUNDS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(root.to_path_buf()).or_insert(0) += 1;
}

/// Tests: server folders whose settings-file stats fail (a NAS read error), see [`file_stamp`].
#[cfg(test)]
static FAIL_STATS: std::sync::LazyLock<std::sync::Mutex<Vec<PathBuf>>> = std::sync::LazyLock::new(Default::default);

#[cfg(test)]
pub(crate) fn fail_stats(root: &std::path::Path, fail: bool) {
    let mut roots = FAIL_STATS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    roots.retain(|r| r != root);
    if fail {
        roots.push(root.to_path_buf());
    }
}

#[cfg(test)]
pub(crate) fn stat_rounds(root: &std::path::Path) -> u64 {
    STAT_ROUNDS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(root).copied().unwrap_or(0)
}

/// How long one stat round of the settings files stands for every request (review 2).
const STAMP_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// The last stat round of one server folder's settings files.
struct FilesStamp {
    at: std::time::Instant,
    stamp: u64,
    /// A request is stat'ing them now: the others use `stamp` meanwhile (one round at a time).
    refreshing: bool,
}

type FilesStamps = std::sync::Mutex<HashMap<PathBuf, FilesStamp>>;
static FILES_STAMPS: std::sync::LazyLock<FilesStamps> = std::sync::LazyLock::new(Default::default);

/// Clears `refreshing` however the stat round ends, so a stamp can never stay stuck.
struct Refreshing<'a>(&'a std::path::Path);

impl Drop for Refreshing<'_> {
    fn drop(&mut self) {
        if let Some(s) = FILES_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_mut(self.0) {
            s.refreshing = false;
        }
    }
}

/// Tests (card 319 r6): server folders whose settings-file stamp is held at its value when held.
/// A test about something else (card 303's kept views take in new ids) then isn't rebuilt by the
/// [`STAMP_EVERY`] stat round seeing its own new file in index.json when the full suite makes the
/// box slow (it failed 2 of 2 full runs with card 319's extra tests, passed alone).
/// Held, [`table_stamp`] returns it whole: the real mount table is the whole machine's, so a
/// mount made anywhere on a CI or shared build box moved the key mid-test (the gate test built
/// a view within 10 ms on GitHub CI with nothing in its server folder changed).
#[cfg(test)]
static HELD_STAMPS: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, u64>>> = std::sync::LazyLock::new(Default::default);

#[cfg(test)]
pub(crate) fn hold_files_stamp(store: &Store, hold: bool) {
    let stamp = hold.then(|| stat_files(store));
    let mut held = HELD_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match stamp {
        Some(s) => held.insert(store.root.clone(), s),
        None => held.remove(&store.root),
    };
}

/// Tests (diagnostic): what the last stat round of each server folder saw, file by file.
#[cfg(test)]
type Rounds = HashMap<PathBuf, Vec<(String, String)>>;
#[cfg(test)]
static LAST_ROUND: std::sync::LazyLock<std::sync::Mutex<Rounds>> = std::sync::LazyLock::new(Default::default);

/// Tests: the files whose stamp moved since the last stat round of `store` (name, then, now).
#[cfg(test)]
pub(crate) fn moved_since_last_round(store: &Store) -> Vec<String> {
    let last = LAST_ROUND.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&store.root).cloned().unwrap_or_default();
    let meta = store.meta();
    last.into_iter()
        .filter_map(|(name, then)| {
            let path = if name == "<root>" { store.root.clone() } else { meta.join(&name) };
            let now = format!("{:?}", file_stamp(&path));
            (now != then).then(|| format!("{name}: {then} -> {now}"))
        })
        .collect()
}

/// Tests: the next request stats the settings files again at once (as the 1 s refresh would, or
/// another test's server folder clearing the map), instead of waiting up to a second.
#[cfg(test)]
pub(crate) fn expire_files_stamp(store: &Store) {
    FILES_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&store.root);
}

/// The settings files' stamp, stat'ed again at most once per [`STAMP_EVERY`] per server folder.
/// The lock is held only to read or store the stamp, never across the stats (no request waits on
/// the NAS behind another), and only one request at a time refreshes it; the rest use the last.
fn files_stamp(store: &Store) -> u64 {
    #[cfg(test)]
    if let Some(s) = HELD_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&store.root) {
        return *s;
    }
    {
        let mut stamps = FILES_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(s) = stamps.get_mut(&store.root) {
            if s.refreshing || s.at.elapsed() < STAMP_EVERY {
                return s.stamp;
            }
            s.refreshing = true;
        }
    }
    let stamp = {
        let _done = Refreshing(&store.root);
        stat_files(store)
    };
    let mut stamps = FILES_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Tests make many server folders; a server has one. Keep the map small either way.
    if stamps.len() >= 64 && !stamps.contains_key(&store.root) {
        stamps.clear();
    }
    stamps.insert(store.root.clone(), FilesStamp { at: std::time::Instant::now(), stamp, refreshing: false });
    stamp
}

/// One stat round: every file in [`ACCESS_FILES`], the server folder and each drive's record.
/// A stat that fails for any reason but "missing" (or a drive listing that fails) fails CLOSED:
/// the stamp then never repeats, so every refresh builds the kept views again from what can be
/// read, never keeping an old view granting while the files can't be checked.
fn stat_files(store: &Store) -> u64 {
    use std::hash::{Hash, Hasher};
    static FAILED_ROUNDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    #[cfg(test)]
    note_stat_round(&store.root);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut failed = false;
    let mut add = |stamp: &Result<(u64, i64, i64, u64), io::ErrorKind>| {
        failed |= matches!(stamp, Err(kind) if *kind != io::ErrorKind::NotFound);
        stamp.hash(&mut h);
    };
    let meta = store.meta();
    #[cfg(test)]
    let mut seen: Vec<(String, String)> = Vec::new();
    for name in ACCESS_FILES {
        let st = file_stamp(&meta.join(name));
        #[cfg(test)]
        seen.push((name.to_string(), format!("{st:?}")));
        add(&st);
    }
    let root = file_stamp(&store.root);
    #[cfg(test)]
    seen.push(("<root>".into(), format!("{root:?}")));
    add(&root);
    match drive_records(store, &root) {
        Some(records) => records.iter().for_each(|r| add(&file_stamp(r))),
        None => add(&Err(io::ErrorKind::Other)),
    }
    #[cfg(test)]
    LAST_ROUND.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(store.root.clone(), seen);
    if failed {
        FAILED_ROUNDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed).hash(&mut h);
    }
    h.finish()
}

/// The shared drives' record files (`+<id>/.drive.json`), from a list read again only when the
/// server folder itself changed (a `+<id>` folder made or removed, by hand too). `None` when the
/// folder can't be listed; a failed listing (or a failed stat of the folder) is never kept, and
/// the listing is read outside the lock.
fn drive_records(store: &Store, seen: &Result<(u64, i64, i64, u64), io::ErrorKind>) -> Option<Vec<PathBuf>> {
    type Lists = HashMap<PathBuf, (Result<(u64, i64, i64, u64), io::ErrorKind>, Vec<PathBuf>)>;
    static LISTS: std::sync::LazyLock<std::sync::Mutex<Lists>> = std::sync::LazyLock::new(Default::default);
    if let Some((at, list)) = LISTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&store.root)
        && seen.is_ok()
        && at == seen
    {
        return Some(list.clone());
    }
    let mut list: Vec<PathBuf> = fs::read_dir(&store.root)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with('+')))
        .map(|e| e.path().join(crate::drives::RECORD))
        .collect();
    list.sort();
    if seen.is_ok() {
        let mut lists = LISTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if lists.len() >= 64 {
            lists.clear();
        }
        lists.insert(store.root.clone(), (*seen, list.clone()));
    }
    Some(list)
}

/// Mounts that tests in other modules pretend exist. Keyed by full path, so parallel tests
/// with their own temporary stores never see each other's entries.
#[cfg(test)]
static FAKE_MOUNTS: std::sync::LazyLock<std::sync::Mutex<MountTable>> = std::sync::LazyLock::new(Default::default);

/// Pretend a real mount sits at `path` (store-relative), the way `choices` checks a grant.
#[cfg(test)]
pub fn fake_mount(store: &Store, path: &str) {
    let full = fs::canonicalize(&store.root).unwrap().join(path);
    let mount = Mount { device: b"8:1".to_vec(), source: PathBuf::from("/sources/fixture"), fstype: b"ext4".to_vec() };
    FAKE_MOUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(full, Some(mount));
}

fn parse_mount_table(info: &[u8]) -> MountTable {
    let mut mounts = HashMap::new();
    for line in info.split(|b| *b == b'\n') {
        let mut fields = line.split(|b| *b == b' ').skip(2);
        let (Some(device), Some(source), Some(target)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let (Some(source), Some(target)) = (mount_path(source), mount_path(target)) else { continue };
        let fstype = fields.skip_while(|f| *f != b"-").nth(1).unwrap_or_default().to_vec();
        mounts.entry(target).and_modify(|stack| *stack = None).or_insert_with(|| Some(Mount { device: device.to_vec(), source, fstype }));
    }
    mounts
}

fn mount_path(path: &[u8]) -> Option<PathBuf> {
    let mut rest = path;
    let mut bytes = Vec::with_capacity(path.len());
    while let Some((&first, tail)) = rest.split_first() {
        if first == b'\\' {
            let [a @ b'0'..=b'3', b @ b'0'..=b'7', c @ b'0'..=b'7', tail @ ..] = tail else { return None };
            bytes.push((a - b'0') * 64 + (b - b'0') * 8 + (c - b'0'));
            rest = tail;
        } else {
            bytes.push(first);
            rest = tail;
        }
    }
    let path = PathBuf::from(OsString::from_vec(bytes));
    path.is_absolute().then_some(path)
}

// ---------------------------------------------------------------- server folders (Settings > Folders)

/// Per server folder and account: "view" or "change" (card 116). `.starsheets/mount-access.json`,
/// `{"<account>/starbase-mounts/<name>": {"bob": "view"}}`; no entry is "change". An older
/// plain `"view"` string means every account it is given to.
/// Kept apart from mounts.json, whose entries stay plain strings.
const ACCESS_CHOICES: &str = "mount-access.json";
/// Per account: names of server folders given to it that it hasn't seen the note for yet.
const NOTICE: &str = "shared_notice";

/// A folder the server was given (a bind mount at `<account>/starbase-mounts/<name>`) and
/// whether that account can use it yet (listed in mounts.json).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ServerFolder {
    pub path: String,
    pub account: String,
    pub name: String,
    /// The folder is a network share (cifs/smb3/nfs).
    pub network: bool,
    /// The mount is there now (a given folder whose mount went away is `false`: "Missing").
    pub mounted: bool,
    /// Listed in mounts.json for at least one account.
    pub given: bool,
    /// The accounts it is given to (one folder can go to several, each "Can change").
    pub accounts: Vec<String>,
    /// "change" (default) or "view": "view" only when every account it is given to has "Can view".
    pub access: &'static str,
    /// The accounts that may only look ("Can view"): no upload, rename, move, delete or edit.
    pub viewers: Vec<String>,
}

/// Whether `account` has the server folder at `path` as "Can view" only.
fn view_in(access: &serde_json::Map<String, Value>, path: &str, account: &str) -> bool {
    match access.get(path) {
        Some(Value::String(s)) => s == "view",
        Some(Value::Object(m)) => m.get(account).and_then(Value::as_str) == Some("view"),
        _ => false,
    }
}

/// The server folders (paths) `account` may only look at: every write route refuses them.
pub fn view_only_roots(store: &Store, account: &str) -> Vec<String> {
    let access = store.load_json(&store.meta().join(ACCESS_CHOICES));
    access.keys().filter(|p| view_in(&access, p, account)).cloned().collect()
}

fn server_path(path: &str) -> bool {
    is_relative(path) && private_path(path) && path.split('/').count() == 3
}

/// Mount key -> account name, for every account that has a key.
fn key_owners(store: &Store) -> BTreeMap<String, String> {
    auth::users(store)
        .into_iter()
        .filter_map(|u| Some((spaces::prefs_for_display(store, &u.username).get(KEY)?.as_str()?.to_string(), u.username)))
        .collect()
}

fn given_paths(store: &Store) -> BTreeMap<String, Vec<String>> {
    // path -> accounts it is given to (a key without an account still counts as given)
    let grants = store.load_json(&store.meta().join("mounts.json"));
    let owners = key_owners(store);
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (key, entries) in &grants {
        for path in entries.as_object().into_iter().flat_map(|e| e.values().filter_map(Value::as_str)) {
            if server_path(path) {
                let list = out.entry(path.to_string()).or_default();
                if let Some(name) = owners.get(key)
                    && !list.contains(name)
                {
                    list.push(name.clone());
                }
            }
        }
    }
    out.values_mut().for_each(|list| list.sort_unstable());
    out
}

/// Every server folder: mounts found under `<account>/starbase-mounts/`, plus given ones now missing.
pub fn server_folders(store: &Store) -> Vec<ServerFolder> {
    server_folders_with(store, &mount_table())
}

fn server_folders_with(store: &Store, table: &MountTable) -> Vec<ServerFolder> {
    let root = fs::canonicalize(&store.root).unwrap_or_else(|_| store.root.clone());
    let given = given_paths(store);
    let access = store.load_json(&store.meta().join(ACCESS_CHOICES));
    let mut paths: Vec<String> = table
        .iter()
        .filter(|(_, m)| m.is_some())
        .filter_map(|(full, _)| full.strip_prefix(&root).ok()?.to_str().map(str::to_string))
        .filter(|p| server_path(p))
        .chain(given.keys().cloned())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths
        .into_iter()
        .map(|path| {
            let mut parts = path.split('/');
            let (account, name) = (parts.next().unwrap_or("").to_string(), parts.nth(1).unwrap_or("").to_string());
            let mount = table.get(&root.join(&path)).and_then(Option::as_ref);
            let accounts = given.get(&path).cloned().unwrap_or_default();
            let viewers: Vec<String> = accounts.iter().filter(|a| view_in(&access, &path, a)).cloned().collect();
            ServerFolder {
                network: mount.is_some_and(|m| NETWORK_FS.contains(&m.fstype.as_slice())),
                mounted: mount.is_some(),
                given: given.contains_key(&path),
                access: if !accounts.is_empty() && viewers.len() == accounts.len() { "view" } else { "change" },
                accounts,
                viewers,
                account,
                name,
                path,
            }
        })
        .collect()
}

fn free_id(name: &str, taken: &serde_json::Map<String, Value>) -> String {
    let base: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).take(48).collect();
    let base = if base.is_empty() { "folder".to_string() } else { base };
    (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") }).find(|id| !taken.contains_key(id)).unwrap_or(base)
}

/// The owner gives a mounted server folder to the account it sits in (`access`: "view" or
/// "change"). Makes the account's mount key if it has none, and leaves a one-time note for it
/// unless `by` is that account.
pub fn give_folder(store: &Store, path: &str, access: &str, by: &str, to: Option<&str>) -> io::Result<ServerFolder> {
    give_with(store, path, access, by, to, &mount_table())
}

fn give_with(store: &Store, path: &str, access: &str, by: &str, to: Option<&str>, table: &MountTable) -> io::Result<ServerFolder> {
    if !matches!(access, "view" | "change") {
        return Err(invalid("Access is \"view\" or \"change\"."));
    }
    // A folder whose mount is gone still has its (empty) mount point: Undo of "Remove" on a Missing folder gives it back.
    let folder = match server_folders_with(store, table).into_iter().find(|f| f.path == path && f.mounted) {
        Some(f) => f,
        None if server_path(path) && safe_folder(store, path) => {
            let mut parts = path.split('/');
            ServerFolder {
                account: parts.next().unwrap_or("").to_string(),
                name: parts.nth(1).unwrap_or("").to_string(),
                path: path.to_string(),
                network: false,
                mounted: false,
                given: false,
                accounts: Vec::new(),
                access: "change",
                viewers: Vec::new(),
            }
        }
        None => return Err(not_found()),
    };
    let to = to.unwrap_or(&folder.account).to_string();
    if !auth::users(store).iter().any(|u| u.username == to) || !safe_folder(store, path) {
        return Err(not_found());
    }
    let key = spaces::update_prefs(store, &to, |prefs| {
        let key = match prefs.get(KEY).and_then(Value::as_str).filter(|k| valid_key(k)) {
            Some(key) => key.to_string(),
            None => store::random_hex(16),
        };
        prefs.insert(KEY.to_string(), json!(key));
        if !folder.accounts.contains(&to) && to != by {
            let mut notes: Vec<Value> = prefs.get(NOTICE).and_then(Value::as_array).cloned().unwrap_or_default();
            if !notes.iter().any(|n| n.as_str() == Some(&folder.name)) {
                notes.push(json!(folder.name));
            }
            prefs.insert(NOTICE.to_string(), Value::Array(notes));
        }
        key
    })?;
    let file = store.meta().join("mounts.json");
    let mut grants = store.load_json(&file);
    let mine = grants.entry(key).or_insert_with(|| json!({}));
    if !mine.is_object() {
        *mine = json!({});
    }
    if let Some(mine) = mine.as_object_mut()
        && !mine.values().any(|v| v.as_str() == Some(path))
    {
        let id = free_id(&folder.name, mine);
        mine.insert(id, json!(path));
    }
    store.save_json(&file, &Value::Object(grants))?;
    set_access(store, path, &to, access == "view")?;
    server_folders_with(store, table).into_iter().find(|f| f.path == path).ok_or_else(not_found)
}

/// The owner takes a server folder back (Undo = give it again). Files are never touched.
/// `from`: only that account's copy (the folder stays with everyone else); `None`: from everyone.
pub fn take_folder(store: &Store, path: &str, from: Option<&str>) -> io::Result<()> {
    let file = store.meta().join("mounts.json");
    let mut grants = store.load_json(&file);
    let key = match from {
        Some(name) => Some(spaces::try_prefs(store, name)?.get(KEY).and_then(Value::as_str).unwrap_or("").to_string()),
        None => None,
    };
    let mut found = false;
    for (_, entries) in grants.iter_mut().filter(|(k, _)| key.as_ref().is_none_or(|key| key == *k)) {
        let Some(entries) = entries.as_object_mut() else { continue };
        let before = entries.len();
        entries.retain(|_, v| v.as_str() != Some(path));
        found |= entries.len() != before;
    }
    if !found {
        return Err(not_found());
    }
    store.save_json(&file, &Value::Object(grants))?;
    // Taken from the account whose space it sits in: its shares end for good (card 246), so a
    // different folder put at the same place later is never opened through an old share.
    if from.is_none_or(|name| name == store::space_of(path)) {
        crate::sharing::forget_within(store, path)?;
        crate::publiclink::forget_within(store, path)?;
    }
    // Taken back: a later "Add" starts as "Can change" again.
    match from {
        Some(name) => set_access(store, path, name, false),
        None => {
            let file = store.meta().join(ACCESS_CHOICES);
            let mut chosen = store.load_json(&file);
            chosen.remove(path);
            store.save_json(&file, &Value::Object(chosen))
        }
    }
}

/// Records whether `account` has `path` as "Can view" (true) or "Can change" (false).
fn set_access(store: &Store, path: &str, account: &str, view: bool) -> io::Result<()> {
    let file = store.meta().join(ACCESS_CHOICES);
    let mut chosen = store.load_json(&file);
    let given = given_paths(store).get(path).cloned().unwrap_or_default();
    // An older folder-wide "view" becomes one entry per account it was given to.
    let mut per: serde_json::Map<String, Value> = match chosen.remove(path) {
        Some(Value::Object(m)) => m,
        Some(Value::String(s)) if s == "view" => given.iter().map(|a| (a.clone(), json!("view"))).collect(),
        _ => serde_json::Map::new(),
    };
    if view {
        per.insert(account.to_string(), json!("view"));
    } else {
        per.remove(account);
    }
    if !per.is_empty() {
        chosen.insert(path.to_string(), Value::Object(per));
    }
    store.save_json(&file, &Value::Object(chosen))
}

/// The one-time notes for this account ("<name>" folders given to it), and clearing them.
pub fn notices(store: &Store, username: &str) -> Vec<String> {
    spaces::prefs_for_display(store, username)
        .get(NOTICE)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

pub fn clear_notices(store: &Store, username: &str) -> io::Result<()> {
    spaces::update_prefs(store, username, |prefs| {
        prefs.remove(NOTICE);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    struct Fixture {
        store: Store,
        ann: User,
        bob: User,
    }

    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("starbase-mounts-{}", store::random_hex(6)));
            fs::create_dir_all(&root).unwrap();
            let store = Store { root, keep: 2, spaces: true };
            let ann = auth::add_hashed(&store, "ann", "Ann", String::new()).unwrap();
            let bob = auth::add_hashed(&store, "bob", "Bob", String::new()).unwrap();
            Self { store, ann, bob }
        }

        fn directory(&self, path: &str) {
            fs::create_dir_all(self.store.full(path)).unwrap();
        }

        fn provision(&self, grants: Value) {
            self.store.save_json(&self.store.meta().join("mounts.json"), &grants).unwrap();
        }

        fn table(&self, targets: &[(&str, &str)]) -> MountTable {
            let root = fs::canonicalize(&self.store.root).unwrap();
            targets
                .iter()
                .map(|(target, source)| {
                    (root.join(target), Some(Mount { device: b"8:1".to_vec(), source: PathBuf::from(source), fstype: b"ext4".to_vec() }))
                })
                .collect()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.store.root);
        }
    }

    #[test]
    fn private_paths_without_live_grants_stay_hidden_even_from_admin_and_public_links() {
        use crate::sharing::{Access, Role};

        let f = Fixture::new();
        let folder = "bob/starbase-mounts/Library";
        f.directory(folder);
        let path = store::join(folder, "Photo.png");
        fs::write(f.store.full(&path), b"fixture").unwrap();
        // `walk` never enters an extra folder; an id comes from a lazy listing.
        let id = f.store.give_id(&path);
        assert_eq!(f.store.synced_index().unwrap().get(&id), Some(&path), "a private id survives a sync");

        for (auth, user) in [(true, Some(&f.ann)), (true, Some(&f.bob)), (false, None)] {
            let access = Access::new(&f.store, auth, user);
            assert_eq!(access.file_role(&id), Role::None);
            assert_eq!(access.folder_role(folder), Role::None);
            assert!(!access.file_listed(&id));
            assert!(!access.folder_listed(folder));
            assert!(!access.folder_ids.contains_key(folder));
        }

        crate::publiclink::update(&f.store, &id, &json!({"public": {"on": true, "password": "test fixture"}})).unwrap();
        let link = crate::publiclink::describe(&f.store, &id);
        let token = link["token"].as_str().unwrap();
        assert_eq!(crate::publiclink::serve(&f.store, token, "download", "").code, 404);
        assert_eq!(crate::publiclink::unlock(&f.store, token, "test fixture").code, 404);

        let no_auth = Store { root: f.store.root.clone(), keep: 2, spaces: false };
        assert_eq!(no_auth.synced_index().unwrap().get(&id), Some(&path));
        assert!(no_auth.path_of(&id).unwrap().is_none());
        assert!(!no_auth.no_links(folder));
        assert_eq!(crate::publiclink::serve(&no_auth, token, "download", "").code, 404);
    }

    #[test]
    fn explicit_photo_scope_does_not_restrict_drive_and_fails_closed_when_lost() {
        use crate::sharing::{Access, Role};

        let f = Fixture::new();
        f.directory("ann/Library");
        fs::write(f.store.full("ann/Outside.png"), b"fixture").unwrap();
        let id = f.store.synced_index().unwrap().into_iter().find(|(_, p)| p == "ann/Outside.png").unwrap().0;
        let default = Access::new(&f.store, true, Some(&f.ann));
        assert!(default.photo_allowed(&f.store, "ann/Outside.png"));
        assert!(!default.photo_allowed(&f.store, "ann/starbase-mounts/Old Library/Photo.png"));

        set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("Library".into())), &MountTable::new()).unwrap();
        let scoped = Access::new(&f.store, true, Some(&f.ann));
        assert!(scoped.photo_allowed(&f.store, "ann/Library/Inside.png"));
        assert!(!scoped.photo_allowed(&f.store, "ann/Library Other/Outside.png"));
        assert!(!scoped.photo_allowed(&f.store, "ann/Outside.png"));
        assert_eq!(scoped.file_role(&id), Role::Owner);

        fs::remove_dir(f.store.full("ann/Library")).unwrap();
        let lost = Access::new(&f.store, true, Some(&f.ann));
        assert!(!lost.photo_allowed(&f.store, "ann/Outside.png"));
        assert_eq!(lost.file_role(&id), Role::Owner);
    }

    #[test]
    fn no_settings_means_legacy_roots_without_provisioning() {
        let f = Fixture::new();
        assert_eq!(roots(&f.store, &f.ann), Roots { my_files: Root::Available("ann".into()), photos: Root::Available("ann".into()) });
        assert!(choices(&f.store, &f.ann).is_empty());
        assert!(spaces::prefs_for_display(&f.store, "ann").get(KEY).is_none());
    }

    #[test]
    fn only_assigned_live_mounts_in_the_account_space_are_offered() {
        let f = Fixture::new();
        let ann = account_key(&f.store, &f.ann).unwrap();
        let bob = account_key(&f.store, &f.bob).unwrap();
        assert_ne!(ann, bob);
        f.provision(json!({
            (ann): {
                "valid": "ann/starbase-mounts/Media", "wrong-account": "bob/starbase-mounts/BobFiles", "missing": "ann/starbase-mounts/Unplugged",
                "traversal": "ann/../bob", "absolute": "/ann/starbase-mounts/Media", "symbolic": "ann/starbase-mounts/Alias",
                "duplicate": "ann/starbase-mounts/Overlap", "prefix": "ann-other/Files",
                "account-root": "ann", "ordinary": "ann/Ordinary", "nested": "ann/starbase-mounts/Nested"
            },
            (bob): {"files": "bob/starbase-mounts/BobFiles"}
        }));
        for path in [
            "ann/starbase-mounts/Media",
            "ann/starbase-mounts/Unplugged",
            "ann/starbase-mounts/Overlap",
            "bob/starbase-mounts/BobFiles",
            "ann-other/Files",
            "ann/starbase-mounts/Nested",
            "ann/Ordinary",
        ] {
            f.directory(path);
        }
        symlink(f.store.full("ann/starbase-mounts/Media"), f.store.full("ann/starbase-mounts/Alias")).unwrap();
        let table = f.table(&[
            ("ann/starbase-mounts/Media", "/sources/media"),
            ("ann/starbase-mounts/Alias", "/sources/alias"),
            ("ann/starbase-mounts/Overlap", "/sources/bob/sub"),
            ("bob/starbase-mounts/BobFiles", "/sources/bob"),
            ("ann-other/Files", "/sources/other"),
            ("ann", "/sources/account"),
            ("ann/Ordinary", "/sources/ordinary"),
            ("ann/starbase-mounts/Nested", "/sources/nested"),
            ("ann/starbase-mounts/Nested/Child", "/sources/bob"),
        ]);
        let prefs = spaces::prefs_for_display(&f.store, "ann");
        // Card 116 step 3: a folder in another account's space, or one also given to someone else,
        // is fine once it is given to this account (one folder can go to several accounts).
        assert_eq!(
            choices_with(&f.store, &f.ann, prefs.get(KEY), &table),
            BTreeMap::from([
                ("duplicate".into(), "ann/starbase-mounts/Overlap".into()),
                ("valid".into(), "ann/starbase-mounts/Media".into()),
                ("wrong-account".into(), "bob/starbase-mounts/BobFiles".into()),
            ])
        );
        assert!(spaces::prefs_for_display(&f.store, "ann").get(SELECTION).is_none());
    }

    #[test]
    fn a_folder_inside_an_assigned_mount_is_usable_but_not_unassigned_or_other_accounts() {
        let f = Fixture::new();
        let key = account_key(&f.store, &f.ann).unwrap();
        f.provision(json!({(key.as_str()): {"media": "ann/starbase-mounts/Media"}}));
        for path in ["ann/starbase-mounts/Media/Images/Avatars", "ann/starbase-mounts/Loose/Pics", "bob/starbase-mounts/BobFiles/Pics"] {
            f.directory(path);
        }
        let table = f.table(&[("ann/starbase-mounts/Media", "/media"), ("bob/starbase-mounts/BobFiles", "/bob")]);
        // Inside an own mount: Available, for the single-folder form and the lists alike.
        let inside = Some(PhotosChoice::Folder("starbase-mounts/Media/Images/Avatars".into()));
        let roots = set_with(&f.store, &f.ann, None, inside, &table).unwrap();
        assert_eq!(roots.photos, Root::Available("ann/starbase-mounts/Media/Images/Avatars".into()));
        let choices = choices_with(&f.store, &f.ann, spaces::prefs_for_display(&f.store, "ann").get(KEY), &table);
        assert!(reachable(&f.store, &f.ann, "ann/starbase-mounts/Media/Images/Avatars", &choices));
        assert!(photo_allows(Some(std::slice::from_ref(&roots.photos)), "ann/starbase-mounts/Media/Images/Avatars/me.jpg"));
        // An unassigned folder under starbase-mounts, or another account's: refused.
        for folder in ["starbase-mounts/Loose/Pics", "starbase-mounts/Loose", "../bob/starbase-mounts/BobFiles/Pics"] {
            assert!(set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder(folder.into())), &table).is_err(), "{folder}");
        }
        assert!(!reachable(&f.store, &f.ann, "ann/starbase-mounts/Loose/Pics", &choices));
        assert!(!reachable(&f.store, &f.ann, "bob/starbase-mounts/BobFiles/Pics", &choices));
        // Browsing the own space walks into the assigned mount only.
        fake_mount(&f.store, "ann/starbase-mounts/Media");
        assert_eq!(browse(&f.store, &f.ann, None, "starbase-mounts/Media/Images").unwrap(), ["Avatars"]);
        assert!(browse(&f.store, &f.ann, None, "starbase-mounts/Loose").is_err());
        assert!(browse(&f.store, &f.ann, None, "../bob/starbase-mounts/BobFiles").is_err());
    }

    #[test]
    fn roots_are_saved_together_and_a_revoked_choice_never_falls_back() {
        let f = Fixture::new();
        let key = account_key(&f.store, &f.ann).unwrap();
        f.provision(json!({(key.as_str()): {"files": "ann/starbase-mounts/Files", "photos": "ann/starbase-mounts/Separate Photos"}}));
        for path in ["ann/starbase-mounts/Files/Family", "ann/starbase-mounts/Separate Photos", "bob/Family", "ann/starbase-mounts/Different Files"] {
            f.directory(path);
        }
        symlink(f.store.full("bob/Family"), f.store.full("ann/starbase-mounts/Files/Link")).unwrap();
        let table = f.table(&[
            ("ann/starbase-mounts/Files", "/files"),
            ("ann/starbase-mounts/Separate Photos", "/photos"),
            ("ann/starbase-mounts/Different Files", "/different"),
        ]);
        let my_files = Root::Available("ann/starbase-mounts/Files".into());
        assert_eq!(
            set_with(&f.store, &f.ann, Some("files"), Some(PhotosChoice::Folder("Family".into())), &table).unwrap(),
            Roots { my_files: my_files.clone(), photos: Root::Available("ann/starbase-mounts/Files/Family".into()) }
        );
        let before = spaces::prefs_for_display(&f.store, "ann");
        for path in ["../Separate Photos", "/bob/Family", "Link", "Missing"] {
            assert!(set_with(&f.store, &f.ann, Some("files"), Some(PhotosChoice::Folder(path.into())), &table).is_err(), "{path}");
            assert_eq!(spaces::prefs_for_display(&f.store, "ann"), before);
        }
        let separate = Some(PhotosChoice::Mount("photos".into()));
        let expected = Roots { my_files, photos: Root::Available("ann/starbase-mounts/Separate Photos".into()) };
        assert_eq!(set_with(&f.store, &f.ann, Some("files"), separate, &table).unwrap(), expected);

        let prefs = spaces::prefs_for_display(&f.store, "ann");
        let selected = &prefs[SELECTION];
        let available = choices_with(&f.store, &f.ann, prefs.get(KEY), &table);
        assert_eq!(resolve_saved(&f.store, &f.ann, selected, &available), expected);
        // Directories alone are insufficient: the chosen mounts are not real mounts, so Photos
        // fails closed. My files is always the account's own space (the mount is an added folder).
        assert_eq!(
            roots(&f.store, &f.ann),
            Roots { my_files: Root::Available("ann".into()), photos: Root::Unavailable },
            "directories alone are insufficient"
        );
        f.provision(json!({(key): {"files": "ann/starbase-mounts/Different Files", "photos": "ann/starbase-mounts/Separate Photos"}}));
        let changed = choices_with(&f.store, &f.ann, prefs.get(KEY), &table);
        assert_eq!(
            resolve_saved(&f.store, &f.ann, selected, &changed),
            Roots { my_files: Root::Unavailable, photos: Root::Available("ann/starbase-mounts/Separate Photos".into()) }
        );
    }

    #[test]
    fn a_recreated_account_cannot_inherit_an_old_mount_grant() {
        let f = Fixture::new();
        let key = account_key(&f.store, &f.bob).unwrap();
        f.provision(json!({(key): {"files": "bob/starbase-mounts/Files"}}));
        auth::remove(&f.store, "bob").unwrap();
        spaces::retire(&f.store, "bob").unwrap();
        let bob = auth::add_hashed(&f.store, "bob", "New Bob", String::new()).unwrap();
        let key = spaces::prefs_for_display(&f.store, "bob").remove(KEY);
        assert!(key.is_none());
        assert!(choices_with(&f.store, &bob, key.as_ref(), &f.table(&[("bob/starbase-mounts/Files", "/private")])).is_empty());
    }

    #[test]
    fn mountinfo_decodes_names_and_rejects_ambiguous_mountpoints() {
        let table = parse_mount_table(
            b"42 1 8:1 /from\\040here /data/ann/My\\040Files rw - ext4 /dev/root rw\n\
              43 1 8:2 /one /data/bob/Mount rw - ext4 /dev/one rw\n\
              44 1 8:3 /two /data/bob/Mount rw - ext4 /dev/two rw\n",
        );
        assert_eq!(table[Path::new("/data/ann/My Files")].as_ref().unwrap().source, Path::new("/from here"));
        assert!(table[Path::new("/data/bob/Mount")].is_none());
        assert_eq!(table[Path::new("/data/ann/My Files")].as_ref().unwrap().fstype, b"ext4");
        let nas = parse_mount_table(b"45 1 0:60 / /data/ann/starbase-mounts/Docs rw shared:7 - cifs //nas/documents rw\n");
        assert_eq!(nas[Path::new("/data/ann/starbase-mounts/Docs")].as_ref().unwrap().fstype, b"cifs");
    }

    #[test]
    fn extra_folders_on_network_shares_default_out_of_backups_and_the_owner_can_switch() {
        let f = Fixture::new();
        let ann = account_key(&f.store, &f.ann).unwrap();
        let bob = account_key(&f.store, &f.bob).unwrap();
        f.provision(json!({
            (ann.clone()): {"docs": "ann/starbase-mounts/Docs", "media": "ann/starbase-mounts/Media", "plain": "ann/Ordinary"},
            (bob): {"nfs": "bob/starbase-mounts/Archive"}
        }));
        let root = fs::canonicalize(&f.store.root).unwrap();
        let mut table =
            f.table(&[("ann/starbase-mounts/Docs", "/docs"), ("ann/starbase-mounts/Media", "/media"), ("bob/starbase-mounts/Archive", "/a")]);
        table.get_mut(&root.join("ann/starbase-mounts/Docs")).unwrap().as_mut().unwrap().fstype = b"cifs".to_vec();
        table.get_mut(&root.join("bob/starbase-mounts/Archive")).unwrap().as_mut().unwrap().fstype = b"nfs4".to_vec();
        let seen = |table: &MountTable| -> Vec<(String, bool, &'static str)> {
            extra_folders_with(&f.store, table).into_iter().map(|x| (x.path, x.included, x.why)).collect()
        };
        assert_eq!(
            seen(&table),
            vec![
                ("ann/starbase-mounts/Docs".into(), false, "network"),
                ("ann/starbase-mounts/Media".into(), true, "local"),
                ("bob/starbase-mounts/Archive".into(), false, "network"),
            ],
            "ordinary folders are not extra folders"
        );
        let docs = set_backup_with(&f.store, "ann/starbase-mounts/Docs", true, &table).unwrap();
        assert_eq!((docs.account.as_str(), docs.name.as_str(), docs.included, docs.why, docs.network), ("ann", "Docs", true, "owner", true));
        let media = set_backup_with(&f.store, "ann/starbase-mounts/Media", false, &table).unwrap();
        assert_eq!((media.included, media.why), (false, "owner"));
        assert_eq!(set_backup_with(&f.store, "ann/Ordinary", false, &table).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(
            seen(&table),
            vec![
                ("ann/starbase-mounts/Docs".into(), true, "owner"),
                ("ann/starbase-mounts/Media".into(), false, "owner"),
                ("bob/starbase-mounts/Archive".into(), false, "network"),
            ]
        );
        // mounts.json keeps its plain string entries.
        assert_eq!(f.store.load_json(&f.store.meta().join("mounts.json"))[&ann]["docs"], "ann/starbase-mounts/Docs");
        assert_eq!(
            backup_excludes(&extra_folders_with(&f.store, &table)),
            vec![
                "!**/ann/starbase-mounts/Docs/.starbase-bin".to_string(),
                "!**/ann/starbase-mounts/Media".to_string(),
                "!**/bob/starbase-mounts/Archive".to_string()
            ]
        );
        let odd = ExtraFolder {
            path: "ann/starbase-mounts/a*[b]".into(),
            account: "ann".into(),
            name: "a*[b]".into(),
            network: true,
            included: false,
            why: "network",
        };
        assert_eq!(backup_excludes(&[odd]), vec![r"!**/ann/starbase-mounts/a\*\[b\]".to_string()]);
    }

    /// Adds a folder. "Only these folders" (PhotosOnly) switches Photos to that mode first.
    fn add(f: &Fixture, user: &User, kind: Kind, path: &str) -> io::Result<LibraryPath> {
        if kind == Kind::PhotosOnly {
            set_photos_mode(&f.store, user, PhotosMode::Only).unwrap();
        }
        add_path_with(&f.store, user, kind, path, "", &MountTable::new())
    }

    #[test]
    fn existing_single_root_accounts_keep_working_and_migrate_on_first_change() {
        let f = Fixture::new();
        f.directory("ann/Library");
        f.directory("ann/Other");
        // Nothing saved: My files is implicit, nothing is added, Photos looks in all of it; reading writes nothing.
        assert!(library_paths(&f.store, &f.ann, Kind::Photos).unwrap().is_empty());
        assert!(library_paths(&f.store, &f.ann, Kind::Drive).unwrap().is_empty());
        assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::All);
        assert!(spaces::prefs_for_display(&f.store, "ann").get(PATHS).is_none());
        assert_eq!(photo_scope(&f.store, &f.ann), None);
        // A saved single Photos folder (old form) becomes "only these folders".
        set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("Library".into())), &MountTable::new()).unwrap();
        let scope_before = face_model(&f.store, Some(&f.ann), "m");
        // The old PUT form no longer changes the face scope (it was the plain model before).
        assert_eq!(scope_before, "m");
        assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::Only);
        add(&f, &f.ann, Kind::PhotosOnly, "ann/Other").unwrap();
        let photos: Vec<_> = library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap().into_iter().map(|(e, _)| e.path).collect();
        assert_eq!(photos, ["ann/Library", "ann/Other"]);
        assert!(library_paths(&f.store, &f.ann, Kind::Drive).unwrap().is_empty(), "My files is never a Drive entry");
        assert_eq!(spaces::prefs_for_display(&f.store, "ann")[PATHS]["version"], json!(2));
        // The face scope is the one used before the lists existed, and did not change.
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), scope_before);
        assert!(photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Other/x.jpg"));
        assert!(!photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Else/x.jpg"));
        // An account that never chose anything keeps the plain model, before and after adding.
        assert_eq!(face_model(&f.store, Some(&f.bob), "m"), "m");
        f.directory("bob/Pics");
        add(&f, &f.bob, Kind::PhotosOnly, "bob/Pics").unwrap();
        assert_eq!(face_model(&f.store, Some(&f.bob), "m"), "m");
    }

    fn entry(id: &str, path: &str, label: &str) -> Value {
        json!({"id": id, "path": path, "label": label})
    }

    fn paths(f: &Fixture, user: &User, kind: Kind, table: &MountTable) -> Vec<(String, String, bool)> {
        library_paths_with(&f.store, user, kind, table).into_iter().map(|(e, r)| (e.id, e.label, r != Root::Unavailable)).collect()
    }

    /// Card 170 prod bug: upgrading a version-1 Drive list drops the account's own space (My files
    /// holds it); My files must stay the account's own space, never the first added folder.
    #[test]
    fn upgraded_lists_keep_my_files_as_the_own_space_and_keep_added_mounts() {
        let f = Fixture::new();
        let mount = "ann/starbase-mounts/Other Files";
        f.directory(mount);
        let key = account_key(&f.store, &f.ann).unwrap();
        f.provision(json!({ (key.as_str()): {"other": mount} }));
        let table = f.table(&[(mount, "/srv/other")]);
        let mut prefs = spaces::prefs_for_display(&f.store, "ann");
        prefs.insert(
            PATHS.into(),
            json!({"drive": [entry("main", "ann", ""), entry("d1", mount, "Other Files")], "photos": [entry("main", "ann", "")], "face_scope": "k"}),
        );
        spaces::replace_prefs(&f.store, "ann", &prefs).unwrap();
        let current = configured_roots(&f.store, &f.ann).unwrap();
        assert_eq!(current.my_files, Root::Available("ann".into()), "My files is the own space after the upgrade");
        assert_eq!(current.photos, Root::Available("ann".into()));
        assert_eq!(roots(&f.store, &f.ann).my_files, Root::Available("ann".into()));
        assert_eq!(paths(&f, &f.ann, Kind::Drive, &table), [("d1".into(), "Other Files".into(), true)], "the added mount stays");
        // Writing the upgrade (any change) keeps both.
        let _ = materialise(&f.store, &f.ann, &spaces::prefs_for_display(&f.store, "ann"));
        assert_eq!(configured_roots(&f.store, &f.ann).unwrap().my_files, Root::Available("ann".into()));

        // A legacy single-root account whose My files was a mount: the mount becomes an added
        // Drive folder (not lost) and My files is the own space.
        let mut prefs = spaces::prefs_for_display(&f.store, "bob");
        let bob_mount = "bob/starbase-mounts/Media";
        f.directory(bob_mount);
        let bob_key = account_key(&f.store, &f.bob).unwrap();
        f.provision(json!({ (key.as_str()): {"other": mount}, (bob_key.as_str()): {"media": bob_mount} }));
        prefs.insert(SELECTION.into(), json!({"my_files": {"id": "media", "path": bob_mount}}));
        spaces::replace_prefs(&f.store, "bob", &prefs).unwrap();
        let bob_table = f.table(&[(bob_mount, "/srv/media")]);
        assert_eq!(configured_roots(&f.store, &f.bob).unwrap().my_files, Root::Available("bob".into()));
        let drive: Vec<_> = library_paths_with(&f.store, &f.bob, Kind::Drive, &bob_table).into_iter().map(|(e, _)| e.path).collect();
        assert_eq!(drive, [bob_mount], "the old My files mount is kept as an added folder");
    }

    /// Card 170 "Migration": every row of the table, on lists saved before version 2.
    #[test]
    fn version_one_lists_migrate_row_by_row_and_other_accounts_are_untouched() {
        let f = Fixture::new();
        let mount = "ann/starbase-mounts/Media";
        for d in [mount, "ann/Docs", "ann/Pics", "ann/More", "bob/Pics"] {
            f.directory(d);
        }
        let key = account_key(&f.store, &f.ann).unwrap();
        f.provision(json!({ (key.as_str()): {"media": mount} }));
        let table = f.table(&[(mount, "/srv/media")]);
        let save = |user: &str, lists: Value| {
            let mut prefs = spaces::prefs_for_display(&f.store, user);
            prefs.insert(PATHS.into(), lists);
            spaces::replace_prefs(&f.store, user, &prefs).unwrap();
        };
        let bob_lists = json!({"drive": [entry("b1", "bob", "")], "photos": [entry("b2", "bob/Pics", "Mine")], "face_scope": "x"});
        save("bob", bob_lists.clone());
        // Drive [own space, mount, a folder inside My files]; Photos [own space, mount].
        save(
            "ann",
            json!({
                "drive": [entry("d0", "ann", ""), entry("d1", mount, "Media"), entry("d2", "ann/Docs", "")],
                "photos": [entry("p0", "ann", ""), entry("p1", mount, "")],
                "face_scope": "keep",
            }),
        );
        assert_eq!(
            paths(&f, &f.ann, Kind::Drive, &table),
            [("d1".into(), "Media".into(), true)],
            "own space and folders inside it dropped, mount kept"
        );
        assert_eq!(paths(&f, &f.ann, Kind::Photos, &table), [("p1".into(), String::new(), true)]);
        assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::All);
        assert!(library_paths_with(&f.store, &f.ann, Kind::PhotosOnly, &table).is_empty());
        // Pictures-only (folders inside My files): "only", same folders and labels, a vanished one kept as unavailable.
        save(
            "ann",
            json!({
                "drive": [entry("d0", "ann", "")],
                "photos": [entry("p1", mount, ""), entry("p2", "ann/Pics", "Holiday"), entry("p3", "ann/Gone", ""), entry("p4", "ann/More", "")],
                "face_scope": "keep",
            }),
        );
        assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::Only);
        assert_eq!(
            paths(&f, &f.ann, Kind::PhotosOnly, &table),
            [("p2".into(), "Holiday".into(), true), ("p3".into(), String::new(), false), ("p4".into(), String::new(), true)]
        );
        assert_eq!(paths(&f, &f.ann, Kind::Photos, &table), [("p1".into(), String::new(), true)], "mount stays added, order kept");
        assert!(paths(&f, &f.ann, Kind::Drive, &table).is_empty());
        // Reading changed nothing; the first write stores version 2 and keeps the face scope.
        assert!(spaces::prefs_for_display(&f.store, "ann")[PATHS].get("version").is_none());
        set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
        let stored = spaces::prefs_for_display(&f.store, "ann")[PATHS].clone();
        assert_eq!((stored["version"].clone(), stored["face_scope"].clone()), (json!(2), json!("keep")));
        assert_eq!(stored["photos_only"].as_array().map(Vec::len), Some(3));
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), "m:keep");
        // Mount-only Photos (nothing inside My files) keeps covering only the mount.
        save("ann", json!({"drive": [], "photos": [entry("p1", mount, "")]}));
        assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::Only);
        assert!(!photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Pics/a.jpg"));
        // Bob was never touched.
        assert_eq!(spaces::prefs_for_display(&f.store, "bob")[PATHS], bob_lists);
    }

    #[test]
    fn nested_adds_are_refused_with_the_exact_sentence_and_containing_adds_need_confirming() {
        let f = Fixture::new();
        let mount = "ann/starbase-mounts/Media";
        for d in ["ann/starbase-mounts/Media/Tax/2026", "ann/starbase-mounts/Media/Old", "ann/Pics/Holiday", "bob/Secret"] {
            f.directory(d);
        }
        let key = account_key(&f.store, &f.ann).unwrap();
        f.provision(json!({ (key.as_str()): {"media": mount} }));
        let table = f.table(&[(mount, "/srv/media")]);
        let opts = |path, remove_inside| Add { path, label: "", remove_inside, ..Add::default() };
        let tax = add_path_with(&f.store, &f.ann, Kind::Drive, &format!("{mount}/Tax"), "Tax 2026", &table).unwrap();
        let old = add_path_with(&f.store, &f.ann, Kind::Drive, &format!("{mount}/Old"), "", &table).unwrap();
        // Inside a listed one: refused, naming it by label (or folder name), with its id.
        let e = add_path_with(&f.store, &f.ann, Kind::Drive, &format!("{mount}/Tax/2026"), "", &table).unwrap_err();
        assert_eq!((e.kind(), e.to_string()), (io::ErrorKind::InvalidInput, "This is already in Folders, inside Tax 2026.".to_string()));
        assert_eq!(refusal(&e).and_then(|r| r.inside.clone()), Some(tax.id.clone()));
        let e = add_path_with(&f.store, &f.ann, Kind::Drive, &format!("{mount}/Old"), "", &table).unwrap_err();
        assert_eq!(e.to_string(), "This folder is already in Folders.");
        // Containing two listed ones: 409 listing them, the list unchanged.
        let before = paths(&f, &f.ann, Kind::Drive, &table);
        let e = add_path_full(&f.store, &f.ann, Kind::Drive, opts(mount, false), &table).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(refusal(&e).map(|r| r.would_remove.clone()), Some(vec![tax.clone(), old.clone()]));
        assert_eq!(paths(&f, &f.ann, Kind::Drive, &table), before);
        // Confirmed: one write removes both and adds the new one; the reply lists them with their places.
        let done = add_path_full(&f.store, &f.ann, Kind::Drive, opts(mount, true), &table).unwrap();
        assert_eq!(done.removed, vec![(0, tax.clone()), (1, old.clone())]);
        assert_eq!(library_paths_with(&f.store, &f.ann, Kind::Drive, &table).len(), 1);
        // Undo: delete the new one, add each removed one back with its id and place.
        remove_path(&f.store, &f.ann, Kind::Drive, &done.entry.id).unwrap();
        for (at, e) in &done.removed {
            add_path_full(
                &f.store,
                &f.ann,
                Kind::Drive,
                Add { path: &e.path, label: &e.label, id: Some(&e.id), at: Some(*at), ..Add::default() },
                &table,
            )
            .unwrap();
        }
        assert_eq!(paths(&f, &f.ann, Kind::Drive, &table), before, "Undo restores ids, labels and order");
        // Photos "only these folders": the same rules inside My files.
        set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
        let holiday = add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann/Pics/Holiday", "", &table).unwrap();
        let e = add_path_full(&f.store, &f.ann, Kind::PhotosOnly, opts("ann/Pics", false), &table).unwrap_err();
        assert_eq!(refusal(&e).map(|r| r.would_remove.clone()), Some(vec![holiday.clone()]));
        add_path_full(&f.store, &f.ann, Kind::PhotosOnly, opts("ann/Pics", true), &table).unwrap();
        let e = add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann/Pics/Holiday", "", &table).unwrap_err();
        assert_eq!(e.to_string(), "This is already in Folders, inside Pics.");
        assert!(add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann", "", &table).is_err(), "My files itself is the 'all' mode");
        assert!(add_path_with(&f.store, &f.ann, Kind::PhotosOnly, mount, "", &table).is_err(), "only folders inside My files");
        // The owner adding another account's folder: inside Everyone's files. Others: not theirs at all.
        let mut boss = f.ann.clone();
        boss.owner = true;
        let e = add_path_with(&f.store, &boss, Kind::Drive, "bob/Secret", "", &table).unwrap_err();
        assert_eq!(e.to_string(), "This is already in Folders, inside Everyone's files.");
        assert_eq!(refusal(&e).and_then(|r| r.inside.as_deref()), Some("everyone"));
        let mut plain = f.ann.clone();
        plain.owner = false;
        let e = add_path_with(&f.store, &plain, Kind::Drive, "bob/Secret", "", &table).unwrap_err();
        assert!(refusal(&e).is_none() && e.kind() == io::ErrorKind::InvalidInput, "{e}");
        assert!(add_path_with(&f.store, &boss, Kind::Drive, &format!("{mount}/../../../bob/Secret"), "", &table).is_err());
        // Bob's lists were never written.
        assert!(spaces::prefs_for_display(&f.store, "bob").get(PATHS).is_none());
    }

    #[test]
    fn each_list_holds_at_most_max_paths() {
        let f = Fixture::new();
        set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
        for n in 0..=MAX_PATHS {
            f.directory(&format!("ann/F{n}"));
        }
        for n in 0..MAX_PATHS {
            add_path_with(&f.store, &f.ann, Kind::PhotosOnly, &format!("ann/F{n}"), "", &MountTable::new()).unwrap();
        }
        let e = add_path_with(&f.store, &f.ann, Kind::PhotosOnly, &format!("ann/F{MAX_PATHS}"), "", &MountTable::new()).unwrap_err();
        assert_eq!(e.to_string(), "That is too many folders.");
        assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap().len(), MAX_PATHS);
        // Switching back to all of My files keeps the list for later.
        set_photos_mode(&f.store, &f.ann, PhotosMode::All).unwrap();
        assert_eq!(photo_scope(&f.store, &f.ann), None);
        assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap().len(), MAX_PATHS);
    }

    /// Ann's lists (Photos picks A and B, "only these folders", a face scope from the old form),
    /// and the path of her settings file.
    fn lists_with_a_face_scope(f: &Fixture) -> std::path::PathBuf {
        for d in ["ann/A", "ann/B", "ann/C"] {
            f.directory(d);
        }
        set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("A".into())), &MountTable::new()).unwrap();
        let mut prefs = spaces::prefs_for_display(&f.store, "ann");
        prefs.remove(PATHS);
        spaces::replace_prefs(&f.store, "ann", &prefs).unwrap();
        add(f, &f.ann, Kind::PhotosOnly, "ann/B").unwrap();
        let lists = &spaces::prefs_for_display(&f.store, "ann")[PATHS];
        assert!(lists["face_scope"].is_string(), "set-up: a face scope is saved");
        assert_eq!(lists["photos_only"].as_array().map(Vec::len), Some(2), "set-up: two Photos picks");
        f.store.meta().join("people").join("ann.json")
    }

    /// Review round 2 blocker: a read error while adding a Photos folder saves nothing. Before,
    /// the lists came from a lossy read outside the lock, so the default lists replaced hers.
    #[test]
    fn a_read_error_while_adding_a_photos_folder_keeps_the_lists() {
        let f = Fixture::new();
        let file = lists_with_a_face_scope(&f);
        let was = fs::read(&file).unwrap();
        let lists = spaces::prefs_for_display(&f.store, "ann")[PATHS].clone();
        crate::store::fail_next_read(&file);
        let added = add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann/C", "", &MountTable::new());
        crate::store::stop_failing_reads();
        assert_eq!(fs::read(&file).unwrap(), was, "a read error while adding a Photos folder leaves the file untouched");
        assert!(added.is_err(), "a read error while adding a Photos folder is an error");
        assert_eq!(spaces::prefs_for_display(&f.store, "ann")[PATHS], lists, "picks, mode and face scope are intact");
        add(&f, &f.ann, Kind::PhotosOnly, "ann/C").unwrap();
        let now = &spaces::prefs_for_display(&f.store, "ann")[PATHS];
        assert_eq!(now["photos_only"].as_array().map(Vec::len), Some(3), "the next add keeps both picks");
        assert_eq!(now["face_scope"], lists["face_scope"], "and the face scope");
    }

    /// The same for the single-root form (set_in): reads after the locked one fail, and the face
    /// scope and the picks' names are still what the file held.
    #[test]
    fn a_read_error_while_setting_the_old_form_keeps_the_face_scope() {
        let f = Fixture::new();
        let file = lists_with_a_face_scope(&f);
        let scope = spaces::prefs_for_display(&f.store, "ann")[PATHS]["face_scope"].clone();
        crate::store::fail_reads_after(&file, 1);
        let set = set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("C".into())), &MountTable::new());
        crate::store::stop_failing_reads();
        let lists = &spaces::prefs_for_display(&f.store, "ann")[PATHS];
        assert_eq!(lists["face_scope"], scope, "a read error while setting Photos keeps the face scope (named faces stay found)");
        if set.is_ok() {
            assert_eq!(lists["photos"][0]["path"], json!("ann/C"), "the setting saved is the one asked for");
        }
    }

    #[test]
    fn face_scope_ignores_which_paths_are_listed() {
        let f = Fixture::new();
        f.directory("ann/A");
        f.directory("ann/B");
        set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("A".into())), &MountTable::new()).unwrap();
        // An account saved before lists existed: a selection and no list.
        let mut prefs = spaces::prefs_for_display(&f.store, "ann");
        prefs.remove(PATHS);
        spaces::replace_prefs(&f.store, "ann", &prefs).unwrap();
        let first = face_model(&f.store, Some(&f.ann), "m");
        let b = add(&f, &f.ann, Kind::PhotosOnly, "ann/B").unwrap();
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), first);
        remove_path(&f.store, &f.ann, Kind::PhotosOnly, &b.id).unwrap();
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), first);
        add(&f, &f.ann, Kind::PhotosOnly, "ann/B").unwrap();
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), first);
        assert_ne!(face_model(&f.store, Some(&f.bob), "m"), first);
    }

    #[test]
    fn overlapping_traversing_linked_and_foreign_paths_are_refused() {
        let f = Fixture::new();
        for d in ["ann/Pics/Holiday", "ann/Docs", "bob/Secret", "ann/starbase-mounts/Lib"] {
            f.directory(d);
        }
        symlink(f.store.full("bob/Secret"), f.store.full("ann/Link")).unwrap();
        fs::write(f.store.full("ann/file.txt"), b"x").unwrap();
        add(&f, &f.ann, Kind::PhotosOnly, "ann/Pics").unwrap();
        for bad in [
            "ann/Pics",
            "ann/Pics/Holiday",
            "ann",
            "ann/../bob/Secret",
            "../bob",
            "bob/Secret",
            "ann/Link",
            "ann/file.txt",
            "ann/Missing",
            "",
            "/",
            "ann/Docs\n",
            "ann/starbase-mounts",
            "ann/starbase-mounts/Lib",
        ] {
            assert!(add(&f, &f.ann, Kind::PhotosOnly, bad).is_err(), "{bad:?} should be refused");
        }
        // Drive and Photos' added list refuse anything inside My files, with the exact sentence.
        for kind in [Kind::Drive, Kind::Photos] {
            let e = add(&f, &f.ann, kind, "ann/Pics").unwrap_err();
            assert_eq!(e.to_string(), "This is already in Folders, inside My files.");
            assert_eq!(refusal(&e).and_then(|r| r.inside.as_deref()), Some("me"));
            for bad in ["ann", "ann/../bob/Secret", "../bob", "ann/Link", "ann/starbase-mounts/Lib"] {
                assert!(add(&f, &f.ann, kind, bad).is_err(), "{bad:?} should be refused");
            }
        }
        assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap().len(), 1);
    }

    #[test]
    fn a_user_cannot_add_another_accounts_folder_or_mount() {
        let f = Fixture::new();
        let mount = "bob/starbase-mounts/Photos";
        f.directory(mount);
        f.directory("ann/starbase-mounts/Own");
        f.provision(json!({}));
        let (ann_key, bob_key) = (account_key(&f.store, &f.ann).unwrap(), account_key(&f.store, &f.bob).unwrap());
        f.provision(json!({ann_key: {"own": "ann/starbase-mounts/Own"}, bob_key: {"photos": mount}}));
        let table = f.table(&[("ann/starbase-mounts/Own", "/srv/a"), (mount, "/srv/b")]);
        let try_add = |user: &User, path: &str| add_path_with(&f.store, user, Kind::Photos, path, "", &table);
        assert!(try_add(&f.ann, mount).is_err(), "A must not add B's mount");
        assert!(try_add(&f.ann, "bob").is_err(), "A must not add B's space");
        assert!(try_add(&f.ann, &format!("{mount}/..")).is_err());
        // Her own assigned mount works; a private folder that is not assigned does not.
        f.directory("ann/starbase-mounts/Unassigned");
        assert!(try_add(&f.ann, "ann/starbase-mounts/Unassigned").is_err());
        let own = try_add(&f.ann, "ann/starbase-mounts/Own").unwrap();
        let bobs = try_add(&f.bob, mount).unwrap();
        assert_eq!(bobs.path, mount);
        // Ann cannot edit or remove Bob's entry: lists are per account, ids do not cross.
        assert!(remove_path(&f.store, &f.ann, Kind::Photos, &bobs.id).is_err());
        assert!(update_path(&f.store, &f.ann, Kind::Photos, &bobs.id, None, Some("mine")).is_err());
        assert_eq!(library_paths_with(&f.store, &f.bob, Kind::Photos, &table).len(), 1);
        // Private mount content is allowed only through the mount root, not through the space root
        // ("all of My files" + the added mount).
        assert_eq!(photos_mode(&f.store, &f.ann), PhotosMode::All);
        let mut scope = vec![Root::Available("ann".into())];
        scope.extend(paths_with(&f.store, &f.ann, Kind::Photos, &saved_paths(&f.store, &f.ann).unwrap(), &table).into_iter().map(|(_, root)| root));
        assert!(photo_allows(Some(&scope), "ann/Pics/x.jpg"));
        assert!(photo_allows(Some(&scope), "ann/starbase-mounts/Own/x.jpg"));
        assert!(!photo_allows(Some(&scope), "ann/starbase-mounts/Unassigned/x.jpg"));
        let _ = own;
    }

    #[test]
    fn removing_a_path_only_edits_the_list() {
        let f = Fixture::new();
        f.directory("ann/Pics");
        let file = f.store.full("ann/Pics/a.jpg");
        fs::write(&file, b"x").unwrap();
        let entry = add(&f, &f.ann, Kind::PhotosOnly, "ann/Pics").unwrap();
        let scope = photo_scope(&f.store, &f.ann).unwrap_or_default();
        assert!(photo_allows(Some(&scope), "ann/Pics/a.jpg"));
        remove_path(&f.store, &f.ann, Kind::PhotosOnly, &entry.id).unwrap();
        assert!(file.exists());
        assert!(!photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Pics/a.jpg"), "an empty list covers nothing");
        assert!(remove_path(&f.store, &f.ann, Kind::PhotosOnly, &entry.id).is_err());
        add(&f, &f.ann, Kind::PhotosOnly, "ann/Pics").unwrap();
        assert!(photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Pics/a.jpg"));
        // A rename of a folder and a label edit.
        f.directory("ann/Pics2");
        let id = library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap()[0].0.id.clone();
        let e = update_path(&f.store, &f.ann, Kind::PhotosOnly, &id, Some("ann/Pics2"), Some("  Holiday ")).unwrap();
        assert_eq!((e.path.as_str(), e.label.as_str()), ("ann/Pics2", "Holiday"));
        assert!(update_path(&f.store, &f.ann, Kind::PhotosOnly, &id, None, Some(&"x".repeat(81))).is_err());
    }

    #[test]
    fn a_vanished_folder_is_listed_as_unavailable_and_covers_nothing() {
        let f = Fixture::new();
        f.directory("ann/Pics");
        add(&f, &f.ann, Kind::PhotosOnly, "ann/Pics").unwrap();
        fs::remove_dir(f.store.full("ann/Pics")).unwrap();
        assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap()[0].1, Root::Unavailable);
        assert!(!photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "ann/Pics/a.jpg"));
    }

    #[test]
    fn first_change_while_the_old_library_is_unavailable_keeps_its_faces() {
        let f = Fixture::new();
        f.directory("ann/Lib");
        f.directory("ann/Other");
        let ann_key = account_key(&f.store, &f.ann).unwrap();
        set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("Lib".into())), &MountTable::new()).unwrap();
        // Undo the list the PUT wrote, to model an account saved before lists existed.
        let mut prefs = spaces::prefs_for_display(&f.store, "ann");
        prefs.remove(PATHS);
        spaces::replace_prefs(&f.store, "ann", &prefs).unwrap();
        let before = face_model(&f.store, Some(&f.ann), "m");
        assert!(before.starts_with("m:"), "{before} {ann_key}");
        fs::remove_dir(f.store.full("ann/Lib")).unwrap();
        set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), before);
        // Unavailable entries are kept (A11), and come back with their folder.
        let photos = library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap();
        assert_eq!((photos[0].0.path.as_str(), &photos[0].1), ("ann/Lib", &Root::Unavailable));
        f.directory("ann/Lib");
        assert_eq!(library_paths(&f.store, &f.ann, Kind::PhotosOnly).unwrap()[0].1, Root::Available("ann/Lib".into()));
    }

    #[test]
    fn the_old_put_form_keeps_the_face_scope_of_an_account_without_lists() {
        let f = Fixture::new();
        f.directory("ann/Lib");
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), "m");
        set_with(&f.store, &f.ann, None, Some(PhotosChoice::Folder("Lib".into())), &MountTable::new()).unwrap();
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), "m");
        set_with(&f.store, &f.ann, None, None, &MountTable::new()).unwrap();
        assert_eq!(face_model(&f.store, Some(&f.ann), "m"), "m");
    }

    #[test]
    fn a_drive_only_change_leaves_photos_scope_unset() {
        let f = Fixture::new();
        f.directory("ann/Docs");
        assert_eq!(photo_scope(&f.store, &f.ann), None);
        // A first change (it writes the lists) that leaves Photos on all of My files.
        set_photos_mode(&f.store, &f.ann, PhotosMode::All).unwrap();
        assert!(spaces::prefs_for_display(&f.store, "ann").get(PATHS).is_some());
        // None: pictures other people shared with ann (outside ann/) are still covered.
        assert_eq!(photo_scope(&f.store, &f.ann), None);
        assert!(photo_allows(photo_scope(&f.store, &f.ann).as_deref(), "bob/Shared/x.jpg"));
    }
    /// #146 live bug check: on the server every extra folder AND the files folder itself are
    /// bind mounts of one network share, so they all report the same device. A folder picked
    /// inside one of them must still count as the account's own, and be listed and in scope.
    #[test]
    fn same_device_bind_mounts_still_count_as_the_accounts_folders() {
        let f = Fixture::new();
        let picked = "ann/starbase-mounts/Media/Images/Avatars & Profile Pics";
        f.directory("ann/Photos");
        f.directory(picked);
        f.directory("ann/starbase-mounts/Other Files");
        let key = account_key(&f.store, &f.ann).unwrap();
        f.provision(json!({ (key.as_str()): { "Media": "ann/starbase-mounts/Media", "Other-Files": "ann/starbase-mounts/Other Files" } }));
        let root = fs::canonicalize(&f.store.root).unwrap();
        let line = |id: u32, parent: u32, source: &str, target: &Path| {
            format!(
                "{id} {parent} 0:112 {} {} rw,relatime - cifs //nas/documents rw\n",
                source.replace(' ', "\\040"),
                target.display().to_string().replace(' ', "\\040")
            )
        };
        let info = [
            line(10, 1, "/James/Starbase", &root),
            line(11, 10, "/James/Media", &root.join("ann/starbase-mounts/Media")),
            line(12, 10, "/James/Other Files", &root.join("ann/starbase-mounts/Other Files")),
        ]
        .concat();
        let table = parse_mount_table(info.as_bytes());
        let mine = choices_with(&f.store, &f.ann, spaces::prefs_for_display(&f.store, "ann").get(KEY), &table);
        assert_eq!(mine.len(), 2, "both extra folders found: {mine:?}");
        set_photos_mode(&f.store, &f.ann, PhotosMode::Only).unwrap();
        add_path_with(&f.store, &f.ann, Kind::PhotosOnly, "ann/Photos", "", &table).unwrap();
        add_path_with(&f.store, &f.ann, Kind::Photos, picked, "", &table).unwrap();
        let listed = library_paths_with(&f.store, &f.ann, Kind::Photos, &table);
        assert!(listed.iter().any(|(p, r)| p.path == picked && *r == Root::Available(picked.to_string())), "picked folder listed: {listed:?}");
        let scope: Vec<Root> = listed.into_iter().map(|(_, r)| r).collect();
        assert!(photo_allows(Some(&scope), &format!("{picked}/me.jpg")), "library shows its pictures");
    }

    #[test]
    fn a_server_folder_given_to_a_second_account_can_be_browsed_and_used_for_photos() {
        use crate::sharing::{Access, Role};

        let f = Fixture::new();
        let root = "ann/starbase-mounts/Shared";
        f.directory(&store::join(root, "Pics"));
        fake_mount(&f.store, root);
        let picture = store::join(root, "Pics/Photo.png");
        fs::write(f.store.full(&picture), b"fixture").unwrap();
        let id = f.store.give_id(&picture);
        give_folder(&f.store, root, "change", "owner", Some("ann")).unwrap();
        give_folder(&f.store, root, "change", "owner", Some("bob")).unwrap();

        // Drive: bob can open the folder, see inside it and the picture in it.
        let (mount, path) = choices(&f.store, &f.bob).into_iter().find(|(_, p)| p == root).expect("bob's choices list ann's folder");
        assert_eq!(path, root);
        assert_eq!(browse(&f.store, &f.bob, Some(&mount), "").unwrap(), vec!["Pics".to_string()]);
        let access = Access::new(&f.store, true, Some(&f.bob));
        assert_eq!(access.folder_role(root), Role::Owner);
        assert_eq!(access.file_role(&id), Role::Owner);
        assert!(access.file_listed(&id));

        // Settings > Photos: bob picks a folder from it and Photos covers its pictures.
        add_path(&f.store, &f.bob, Kind::Photos, &store::join(root, "Pics"), "").unwrap();
        assert!(photo_allows(photo_scope(&f.store, &f.bob).as_deref(), &picture));

        // Someone it was not given to still sees nothing.
        let carl = auth::add_hashed(&f.store, "carl", "Carl", String::new()).unwrap();
        let access = Access::new(&f.store, true, Some(&carl));
        assert_eq!(access.file_role(&id), Role::None);
        assert!(!access.file_listed(&id));
    }

    #[test]
    fn linked_folder_items_can_be_shared_and_nothing_beside_them_shows() {
        use crate::sharing::{self, Access, Item, Role};

        // ann is the server's owner; bob's linked folder; carl gets the shares.
        let f = Fixture::new();
        let root = "bob/starbase-mounts/Linked";
        f.directory(&store::join(root, "Sub"));
        fake_mount(&f.store, root);
        give_folder(&f.store, root, "change", "owner", Some("bob")).unwrap();
        let carl = auth::add_hashed(&f.store, "carl", "Carl", String::new()).unwrap();
        let dave = auth::add_hashed(&f.store, "dave", "Dave", String::new()).unwrap();
        let file = |name: &str| {
            let path = store::join(root, name);
            fs::write(f.store.full(&path), b"fixture").unwrap();
            (f.store.give_id(&path), path)
        };
        let (board, board_path) = file("Server Tasks.kanban");
        let (doc, _) = file("Sub/Notes.docx");
        let (secret, _) = file("Secret.txt");
        let sub = store::join(root, "Sub");
        let sub_id = f.store.give_folder_id(&sub);
        let root_id = f.store.give_folder_id(root);

        // Before anything is shared, only bob reaches it.
        assert_eq!(Access::new(&f.store, true, Some(&carl)).file_role(&board), Role::None);

        // bob shares the board (view) and the subfolder (edit) with carl, as from My files.
        let bob = Access::new(&f.store, true, Some(&f.bob));
        assert_eq!(bob.file_role(&board), Role::Owner);
        sharing::update(&f.store, Item::File(&board), &board_path, &json!({"people": {"carl": "view"}}), bob.file_role(&board)).unwrap();
        sharing::update(&f.store, Item::Folder(&sub_id), &sub, &json!({"people": {"carl": "edit"}}), bob.folder_role(&sub)).unwrap();
        let bob = Access::new(&f.store, true, Some(&f.bob));
        assert!(bob.my_file_share(&board, false).is_some(), "bob's Sharing view lists it");

        let check = |store: &Store| {
            let c = Access::new(store, true, Some(&carl));
            assert_eq!(c.file_role(&board), Role::View);
            assert!(c.file_listed(&board));
            assert_eq!(c.folder_role(&sub), Role::Edit);
            assert!(c.folder_listed(&sub));
            assert_eq!(c.file_role(&doc), Role::Edit);
            assert!(c.file_listed(&doc));
            // Nothing beside it: not the sibling, not the folder above, not its path.
            assert_eq!(c.file_role(&secret), Role::None);
            assert!(!c.file_listed(&secret));
            assert!(!c.file_paths.contains_key(&secret));
            assert_eq!(c.folder_role(root), Role::None);
            assert!(!c.folder_listed(root));
            assert!(!c.folder_ids.contains_key(root));
            assert_eq!(c.shown_folder(&sub), "Sub");
            assert!(!c.shown_folder(&sub).contains("starbase-mounts"));
            let (folders, files) = c.shared_roots();
            assert_eq!((folders, files), (vec![sub.clone()], vec![board.clone()]));
            // Not given to dave, and the server's owner gets nothing either.
            for other in [&dave, &f.ann] {
                let o = Access::new(store, true, Some(other));
                for id in [&board, &doc, &secret] {
                    assert_eq!(o.file_role(id), Role::None, "{} {id}", other.username);
                    assert!(!o.file_listed(id));
                }
                assert_eq!(o.folder_role(&sub), Role::None);
            }
        };
        check(&f.store);
        // A restart (a fresh store on the same folder) keeps the shares.
        check(&Store { root: f.store.root.clone(), keep: 2, spaces: true });

        // Public link: works while on, stops when turned off.
        crate::publiclink::update(&f.store, &board, &json!({"public": {"on": true}})).unwrap();
        let token = crate::publiclink::describe(&f.store, &board)["token"].as_str().unwrap().to_string();
        assert_eq!(crate::publiclink::serve(&f.store, &token, "download", "").code, 200);
        // The signed-out page names the file only, never the linked folder's path.
        let page = crate::publiclink::serve(&f.store, &token, "", "");
        let html = String::from_utf8_lossy(&page.body).to_string();
        assert_eq!(page.code, 200);
        let name = f.store.path_of(&board).unwrap().unwrap().rsplit('/').next().unwrap().to_string();
        assert!(html.contains(&name) && !html.contains("starbase-mounts"), "{html}");
        crate::publiclink::update(&f.store, &board, &json!({"public": {"on": false}})).unwrap();
        assert_eq!(crate::publiclink::serve(&f.store, &token, "download", "").code, 404);
        crate::publiclink::update(&f.store, &board, &json!({"public": {"on": true}})).unwrap();
        let token = crate::publiclink::describe(&f.store, &board)["token"].as_str().unwrap().to_string();

        // Taken from bob: every share of it stops (and stays stopped), the link too.
        take_folder(&f.store, root, Some("bob")).unwrap();
        let c = Access::new(&f.store, true, Some(&carl));
        for id in [&board, &doc, &secret] {
            assert_eq!(c.file_role(id), Role::None);
            assert!(!c.file_listed(id));
        }
        assert_eq!(c.folder_role(&sub), Role::None);
        assert!(!sharing::get(&f.store, Item::File(&board)).is_shared());
        assert!(!sharing::get(&f.store, Item::Folder(&sub_id)).is_shared());
        assert_eq!(crate::publiclink::serve(&f.store, &token, "download", "").code, 404);
        assert_eq!(crate::publiclink::describe(&f.store, &board)["on"], false, "the link is removed, not paused");

        // Given back (the same folder at the same place): nothing old comes back. No share, no
        // link, carl reaches nothing, and the old address stays dead.
        give_folder(&f.store, root, "change", "owner", Some("bob")).unwrap();
        assert!(live_for_owner(&f.store, &board_path));
        assert_eq!(crate::publiclink::serve(&f.store, &token, "download", "").code, 404);
        assert!(!crate::publiclink::live_files(&f.store).contains(&board));
        assert!(!sharing::get(&f.store, Item::File(&board)).is_shared());
        assert!(!sharing::get(&f.store, Item::Folder(&sub_id)).is_shared());
        let c = Access::new(&f.store, true, Some(&carl));
        for id in [&board, &doc, &secret] {
            assert_eq!(c.file_role(id), Role::None);
        }
        assert_eq!(c.shared_roots(), (vec![], vec![]));
        let bob = Access::new(&f.store, true, Some(&f.bob));
        assert!(bob.my_file_share(&board, crate::publiclink::live_files(&f.store).contains(&board)).is_none(), "bob's Sharing list is empty");
        let _ = root_id;
    }

    #[test]
    fn server_folders_give_and_take() {
        let f = Fixture::new();
        f.directory("ann/starbase-mounts/Media");
        fake_mount(&f.store, "ann/starbase-mounts/Media");
        let list = server_folders(&f.store);
        let media = list.iter().find(|x| x.path == "ann/starbase-mounts/Media").unwrap();
        assert!(media.mounted && !media.given && media.access == "change" && media.account == "ann");
        assert_eq!(give_folder(&f.store, "ann/starbase-mounts/Media", "edit", "owner", None).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(give_folder(&f.store, "ann/starbase-mounts/Nope", "change", "owner", None).unwrap_err().kind(), io::ErrorKind::NotFound);
        let given = give_folder(&f.store, "ann/starbase-mounts/Media", "change", "owner", None).unwrap();
        assert!(given.given);
        assert_eq!(choices(&f.store, &f.ann).get("Media").map(String::as_str), Some("ann/starbase-mounts/Media"));
        assert!(choices(&f.store, &f.bob).is_empty());
        assert_eq!(notices(&f.store, "ann"), vec!["Media".to_string()]);
        // Giving again changes nothing and adds no second note.
        give_folder(&f.store, "ann/starbase-mounts/Media", "change", "owner", None).unwrap();
        assert_eq!(choices(&f.store, &f.ann).len(), 1);
        assert_eq!(notices(&f.store, "ann").len(), 1);
        clear_notices(&f.store, "ann").unwrap();
        assert!(notices(&f.store, "ann").is_empty());
        take_folder(&f.store, "ann/starbase-mounts/Media", None).unwrap();
        assert!(choices(&f.store, &f.ann).is_empty());
        assert_eq!(take_folder(&f.store, "ann/starbase-mounts/Media", None).unwrap_err().kind(), io::ErrorKind::NotFound);
        // Undo = give again, same name; the giver's own folder gets no note.
        give_folder(&f.store, "ann/starbase-mounts/Media", "change", "ann", None).unwrap();
        assert!(choices(&f.store, &f.ann).contains_key("Media"));
        assert!(notices(&f.store, "ann").is_empty());
    }

    #[test]
    fn undo_of_remove_works_for_a_missing_folder() {
        let f = Fixture::new();
        f.directory("ann/starbase-mounts/Gone");
        // Not mounted (the share went away): a plain directory in the mount namespace is still given back by Undo.
        let back = give_folder(&f.store, "ann/starbase-mounts/Gone", "view", "owner", Some("bob")).unwrap();
        assert!(back.given && !back.mounted && back.accounts == vec!["bob".to_string()] && back.viewers == vec!["bob".to_string()]);
        // A directory outside the mount namespace is still refused.
        f.directory("ann/Plain");
        assert_eq!(give_folder(&f.store, "ann/Plain", "change", "owner", None).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn one_server_folder_can_go_to_two_accounts() {
        let f = Fixture::new();
        f.directory("ann/starbase-mounts/Media");
        fake_mount(&f.store, "ann/starbase-mounts/Media");
        let path = "ann/starbase-mounts/Media";
        give_folder(&f.store, path, "change", "owner", None).unwrap();
        let both = give_folder(&f.store, path, "change", "owner", Some("bob")).unwrap();
        assert_eq!(both.accounts, ["ann", "bob"]);
        assert_eq!(both.access, "change");
        assert_eq!(notices(&f.store, "bob"), vec!["Media".to_string()]);
        // Each sees it and can use a folder inside it.
        for user in [&f.ann, &f.bob] {
            let mine = choices(&f.store, user);
            assert_eq!(mine.get("Media").map(String::as_str), Some(path), "{}", user.username);
            assert!(reachable(&f.store, user, path, &mine), "{}", user.username);
        }
        // Removing it from bob leaves ann unchanged.
        take_folder(&f.store, path, Some("bob")).unwrap();
        assert!(choices(&f.store, &f.bob).is_empty());
        assert_eq!(choices(&f.store, &f.ann).get("Media").map(String::as_str), Some(path));
        let left = server_folders(&f.store).into_iter().find(|x| x.path == path).unwrap();
        assert!(left.given && left.accounts == ["ann"]);
        // An unknown account is refused.
        assert_eq!(give_folder(&f.store, path, "change", "owner", Some("nobody")).unwrap_err().kind(), io::ErrorKind::NotFound);
    }
}
