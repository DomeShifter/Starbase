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
    device: Vec<u8>,
    /// The folder of that disk or share that is mounted here.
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

/// The same, with the disk and the folder of it that are mounted there.
#[cfg(test)]
pub fn fake_mount_of(path: &std::path::Path, device: &str, source: &str, fstype: &str) {
    let mount = Mount { device: device.as_bytes().to_vec(), source: PathBuf::from(source), fstype: fstype.as_bytes().to_vec() };
    FAKE_MOUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(path.to_path_buf(), Some(mount));
}

fn mount_table() -> MountTable {
    read_mounts(parse_mount_table)
}

/// Card 702: where disks and folders from outside are connected below `root`, relative to it. Empty
/// when the server can't tell.
pub(crate) fn below(root: &std::path::Path) -> std::collections::BTreeSet<String> {
    let Ok(root) = fs::canonicalize(root) else { return Default::default() };
    let rel = |at: PathBuf| at.strip_prefix(&root).ok().map(|p| p.to_string_lossy().into_owned()).filter(|p| !p.is_empty());
    mount_table().into_keys().filter_map(rel).collect()
}

/// Card 702: in a container, the place where the folder from outside is connected that `real` lies
/// in. None without a container, and for its own disk.
pub(crate) fn container_place(real: &std::path::Path) -> Option<PathBuf> {
    let table = mount_table();
    let overlay = table.get(std::path::Path::new("/")).is_some_and(|m| m.as_ref().is_some_and(|m| m.fstype == b"overlay"));
    if overlay || marked() { crate::chown::nearest(real, table.keys()) } else { None }
}

/// Card 692: why what is written in a folder doesn't last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fleeting {
    /// On the container's own disk: gone when the container is made again.
    Container,
    /// In a volume nobody named (the image's VOLUME line makes one): a new container gets another.
    Unnamed,
    /// In the machine's memory: gone at a restart.
    Memory,
}

/// Card 692: whether what is written in `dir` (or the folder it would be made in) is lost with the
/// container. None: it lasts, there is no container, or it can't be told.
pub(crate) fn fleeting(dir: &std::path::Path) -> Option<Fleeting> {
    let there = dir.ancestors().find(|a| !matches!(fs::symlink_metadata(a), Err(e) if e.kind() == io::ErrorKind::NotFound))?;
    // A link that leads nowhere, or a folder that can't be looked into: it can't be told.
    let real = fs::canonicalize(there).ok()?;
    let table = mount_table();
    #[cfg(not(test))]
    let inside = is_container(marked(), &table);
    #[cfg(test)]
    let inside = FAKE_CONTAINERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().any(|c| real.starts_with(c));
    if inside { fleeting_in(&real, &table) } else { None }
}

/// The file Docker or Podman puts in every container.
fn marked() -> bool {
    ["/.dockerenv", "/run/.containerenv"].iter().any(|f| std::path::Path::new(f).exists())
}

/// `table` is the one of a Docker or Podman container; `marked`: their marker file is there. The
/// file alone isn't enough: it comes along when an image is made into a Proxmox container, whose
/// disk lasts. Docker and Podman also connect their own name files, whatever kind of disk they use.
fn is_container(marked: bool, table: &MountTable) -> bool {
    marked && ["/etc/hosts", "/etc/resolv.conf"].iter().any(|f| table.contains_key(std::path::Path::new(f)))
}

/// The same for a real path in a container with these mounts.
fn fleeting_in(real: &std::path::Path, table: &MountTable) -> Option<Fleeting> {
    let (at, mount) = real.ancestors().find_map(|a| Some((a, table.get(a)?)))?;
    // Two on one place: which of them is seen isn't known here.
    let mount = mount.as_ref()?;
    if at.parent().is_none() {
        return Some(Fleeting::Container);
    }
    if matches!(mount.fstype.as_slice(), b"tmpfs" | b"ramfs" | b"rootfs") {
        return Some(Fleeting::Memory);
    }
    // `.../volumes/<64 letters and digits>/_data`: Docker and Podman name such a volume themselves.
    let volume = mount.source.parent().filter(|_| mount.source.ends_with("_data"))?.file_name()?.to_str()?;
    (volume.len() == 64 && volume.bytes().all(|b| b.is_ascii_hexdigit())).then_some(Fleeting::Unnamed)
}

/// Tests: everything in here counts as inside a container. The machine the tests run on never does:
/// the checks themselves run in one.
#[cfg(test)]
static FAKE_CONTAINERS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub(crate) fn fake_container(path: &std::path::Path) {
    FAKE_CONTAINERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(fs::canonicalize(path).unwrap());
}

fn read_mounts(parse: fn(&[u8]) -> MountTable) -> MountTable {
    #[allow(unused_mut)]
    let mut table = fs::read("/proc/self/mountinfo").map_or_else(|_| HashMap::new(), |info| parse(&info));
    #[cfg(test)]
    table.extend(FAKE_MOUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().map(|(k, v)| (k.clone(), v.clone())));
    table
}

/// Card 407: `dir` (it, or the folder it would be made in, must exist) lies in one of `tops`, links
/// and `..` followed; also when it is part of a disk or share that is linked in there from elsewhere
/// (NFS: only when a folder mounted there is the very one it lies in). Err: it can't be told.
pub fn shown_by_the_app(dir: &std::path::Path, tops: &[&std::path::Path]) -> io::Result<bool> {
    shown_with(dir, tops, &read_mounts(top_mounts))
}

fn shown_with(dir: &std::path::Path, tops: &[&std::path::Path], table: &MountTable) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt as _;
    let real = match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else { return Err(e) };
            fs::canonicalize(parent)?.join(name)
        }
        Err(e) => return Err(e),
        // A link that leads nowhere is an error here.
        Ok(_) => fs::canonicalize(dir)?,
    };
    let unknown = || io::Error::other("the mounts of this server can't be read");
    let on = |path: &std::path::Path| path.ancestors().find_map(|a| table.get(a).map(|m| (a.to_path_buf(), m.as_ref())));
    // Where on its disk or share a path is.
    let place = |path: &std::path::Path, at: &std::path::Path, m: &Mount| path.strip_prefix(at).map(|below| m.source.join(below)).ok();
    let (at, disk) = on(&real).and_then(|(at, m)| Some((at, m?))).ok_or_else(unknown)?;
    // NFS gives `/` as the folder of every mount, so two folders of one server look like one place.
    let places_tell = !matches!(disk.fstype.as_slice(), b"nfs" | b"nfs4");
    let real_place = place(&real, &at, disk).ok_or_else(unknown)?;
    // The folders themselves, whatever they are called: another spelling (a disk that ignores upper
    // and lower case), or a second mount of the same folder.
    let above: Vec<(u64, u64)> = real.ancestors().filter_map(|a| fs::metadata(a).ok()).map(|m| (m.dev(), m.ino())).collect();
    let holds = |folder: &std::path::Path| fs::metadata(folder).map(|m| above.contains(&(m.dev(), m.ino())));
    for top in tops {
        let top = fs::canonicalize(top)?;
        let (top_at, top_disk) = on(&top).and_then(|(at, m)| Some((at, m?))).ok_or_else(unknown)?;
        let one_disk = |m: &Mount| m.device == disk.device;
        let top_holds = places_tell && one_disk(top_disk) && place(&top, &top_at, top_disk).is_some_and(|p| real_place.starts_with(p));
        // Only mounts of the backup folder's own disk are looked at: another one may not answer.
        let mut linked =
            table.iter().filter(|(at, _)| at.starts_with(&top)).filter_map(|(at, m)| Some((at, m.as_ref()?))).filter(|(_, m)| one_disk(m));
        if real.starts_with(&top)
            || holds(&top)?
            || top_holds
            || linked.any(|(at, m)| (places_tell && real_place.starts_with(&m.source)) || holds(at).unwrap_or(false))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Every settings file under `.starsheets` that `sharing::Access::build` reads (card 312 S2
/// review 1). An administrator may edit any of them by hand (mounts.json is meant to be), which
/// moves no `access_gen`, so the kept views key on their size, times and inode too.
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

/// Size, modified time (s, ns), inode and time of the last change to the inode (s, ns: the one time no program can
/// put back) of a file, or why it could not be read.
type FileStamp = Result<(u64, i64, i64, u64, i64, i64), io::ErrorKind>;

fn file_stamp(path: &std::path::Path) -> FileStamp {
    use std::os::unix::fs::MetadataExt as _;
    #[cfg(test)]
    if FAIL_STATS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().any(|r| path.starts_with(r)) {
        return Err(io::ErrorKind::Other);
    }
    fs::metadata(path).map(|m| (m.len(), m.mtime(), m.mtime_nsec(), m.ino(), m.ctime(), m.ctime_nsec())).map_err(|e| e.kind())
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
    stamp_with(store, files_stamp)
}

/// [`table_stamp`] with the settings files stat'ed now, whenever that was last done (card 364): for a
/// save, where a hand edit may not wait for the next refresh.
pub(crate) fn table_stamp_now(store: &Store) -> u64 {
    stamp_with(store, files_stamp_now)
}

fn stamp_with(store: &Store, files: fn(&Store) -> u64) -> u64 {
    use std::hash::{Hash, Hasher};
    // Tests: held whole, the machine's mount table too, which other jobs on the box move at any
    // moment (see `hold_files_stamp`).
    #[cfg(test)]
    if let Some(held) = HELD_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&store.root).copied() {
        return held;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    fs::read("/proc/self/mountinfo").unwrap_or_default().hash(&mut h);
    files(store).hash(&mut h);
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
    let _done = Refreshing(&store.root);
    files_stamp_now(store)
}

/// A stat round now, kept for the requests after it.
fn files_stamp_now(store: &Store) -> u64 {
    let at = std::time::Instant::now();
    let stamp = stat_files(store);
    let mut stamps = FILES_STAMPS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Tests make many server folders; a server has one. Keep the map small either way.
    if stamps.len() >= 64 && !stamps.contains_key(&store.root) {
        stamps.clear();
    }
    // Two rounds can be under way at once: the one that began last has seen the most.
    match stamps.get_mut(&store.root) {
        Some(kept) if kept.at > at => {}
        Some(kept) => (kept.at, kept.stamp) = (at, stamp),
        None => drop(stamps.insert(store.root.clone(), FilesStamp { at, stamp, refreshing: false })),
    }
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
    let mut add = |stamp: &FileStamp| {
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
fn drive_records(store: &Store, seen: &FileStamp) -> Option<Vec<PathBuf>> {
    type Lists = HashMap<PathBuf, (FileStamp, Vec<PathBuf>)>;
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

/// Tests: what [`fake_mount`] put at `path` is not mounted any more.
#[cfg(test)]
pub fn fake_unmount(store: &Store, path: &str) {
    let full = fs::canonicalize(&store.root).unwrap().join(path);
    FAKE_MOUNTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&full);
}

fn parse_mount_table(info: &[u8]) -> MountTable {
    let mut mounts = HashMap::new();
    for (target, mount) in mount_lines(info) {
        mounts.entry(target).and_modify(|stack| *stack = None).or_insert(Some(mount));
    }
    mounts
}

/// Each mount and where it is, in the order they were made.
fn mount_lines(info: &[u8]) -> impl Iterator<Item = (PathBuf, Mount)> {
    info.split(|b| *b == b'\n').filter_map(|line| {
        let mut fields = line.split(|b| *b == b' ').skip(2);
        let (device, source, target) = (fields.next()?.to_vec(), mount_path(fields.next()?)?, mount_path(fields.next()?)?);
        let fstype = fields.skip_while(|f| *f != b"-").nth(1).unwrap_or_default().to_vec();
        Some((target, Mount { device, source, fstype }))
    })
}

/// As [`parse_mount_table`], but where mounts are stacked the last one: what is seen there.
fn top_mounts(info: &[u8]) -> MountTable {
    mount_lines(info).map(|(target, mount)| (target, Some(mount))).collect()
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
    let ended = if from.is_none_or(|name| name == store::space_of(path)) { crate::sharing::end_all_within(store, path) } else { Ok(()) };
    // Taken back: a later "Add" starts as "Can change" again.
    let access = match from {
        Some(name) => set_access(store, path, name, false),
        None => {
            let file = store.meta().join(ACCESS_CHOICES);
            let mut chosen = store.load_json(&file);
            chosen.remove(path);
            store.save_json(&file, &Value::Object(chosen))
        }
    };
    ended.and(access).map_err(|e| {
        store::failed_reads::but(&e, "The folder is taken back, but not everything it was shared with could be ended. Check who it is shared with.")
    })
}

/// [`take_folder`] for a folder the page showed as Missing (card 447): refused when it is back,
/// because its shares and links would end for good.
pub fn take_missing_folder(store: &Store, path: &str, from: Option<&str>) -> io::Result<()> {
    if server_folders(store).iter().any(|f| f.path == path && f.mounted) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "That folder is back, so it wasn't removed."));
    }
    take_folder(store, path, from)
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
#[path = "mounts_tests.rs"]
mod tests;
