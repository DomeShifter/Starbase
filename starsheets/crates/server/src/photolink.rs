//! The one door from the rest of the server into Photos (card 379 slice B2).
//!
//! The file store, sharing, accounts' clean-up, public links, backup and the preview makers call
//! Photos only through these functions; `photolink_tests.rs` fails when such a file names the
//! Photos module itself. Each door is one plain call: it takes no lock of its own and runs where
//! the old call ran, so a caller that holds the store lock holds it here too. No function is
//! registered at start-up: a door that is missing does not compile.
//!
//! The request path (main.rs), the access check (gate.rs), start-up (start.rs), Drive's pictures (media.rs) and the accounts
//! pages are above Photos and may name it.

use std::collections::HashSet;
use std::fs::File;
use std::path::PathBuf;

use crate::members::Role;
use crate::photos;
use crate::store::Store;

/// A file moved or got another name: its row in the photo index follows. Called under the store lock.
pub(crate) fn file_moved(store: &Store, from: &str, to: &str) {
    photos::file_moved(store, from, to);
}

/// A new picture or video lies at `path`: it gets its row in the photo index, so that it is listed at
/// once. Called under the store lock.
pub(crate) fn picture_came(store: &Store, path: &str) {
    photos::picture_came(store, path);
}

/// The folders of the server's own that may be kept in the data folder: nobody's files.
pub(crate) fn own_folders(store: &Store) -> Vec<PathBuf> {
    let set = ["STARBASE_PHOTOS_CACHE", "STARBASE_ML_MODELS", "STARBASE_MAP_DIR", "STARBASE_MAP_TILES_CACHE", "STARBASE_LINK_PREVIEW_CACHE"];
    let set = set.into_iter().filter_map(crate::setting).filter(|v| !v.trim().is_empty()).map(PathBuf::from);
    set.chain([photos::cache_root(store)]).collect()
}

/// Pictures are about to go to `folder` in My files: under "all of My files" (card 170) Photos is
/// switched on for it, as opening it would, so that they show in the Library straight away (card 181 V1).
pub(crate) fn pictures_go_to(store: &Store, user: &crate::auth::User, folder: &str) {
    if crate::mounts::photos_whole_space(store, user, folder)
        && let Some(svc) = photos::service(store)
        && !svc.covers_own(folder)
    {
        // A switch made only for a share is not hers: hers takes it over (card 292).
        let _ = svc.enable(folder, &user.username);
    }
}

/// A folder moved or got another name: the rows inside it, and everyone's Photos folders in it,
/// follow. Called under the store lock.
pub(crate) fn folder_moved(store: &Store, from: &str, to: &str) {
    photos::folder_moved(store, from, to);
}

/// Whether `user` has Locked open right now; `touch` restarts the idle time.
pub(crate) fn is_open(store: &Store, user: &str, touch: bool) -> bool {
    photos::locked::is_open(store, user, touch)
}

/// The locked ids that stay out of `user`'s view. None: the list can't be read, so every file that
/// is [`lockable`] stays out.
pub(crate) fn hidden_for(store: &Store, user: Option<&str>, with_mine: bool) -> Option<HashSet<String>> {
    photos::locked::hidden_for(store, user, with_mine)
}

/// Whether the file at `path` can be in Locked at all.
pub(crate) fn lockable(path: &str) -> bool {
    photos::locked::lockable(path)
}

/// Locked file id -> its owner. An error: not known now, so everything [`lockable`] counts as locked.
pub(crate) fn locked_owners(store: &Store) -> std::io::Result<std::collections::HashMap<String, String>> {
    photos::locked::all(store)
}

/// What the person is told then.
pub(crate) const LOCKED_UNKNOWN: &str = photos::locked::UNKNOWN_NOW;

/// Where that list is kept.
pub(crate) fn locked_file(store: &Store) -> PathBuf {
    photos::locked::file(store)
}

/// Whether the file `id`, at `path`, is in anyone's Locked, or may be (the list can't be read).
pub(crate) fn may_be_locked(store: &Store, id: &str, path: &str) -> bool {
    photos::locked::may_be_locked(store, id, path)
}

/// Album files as they are to be saved: (file, its whole content).
pub(crate) type AlbumLists = Vec<(PathBuf, serde_json::Map<String, serde_json::Value>)>;

/// The album files of `people` that change when `username` is on no member list any more, read
/// but not saved: for [`save_album_lists`]. One that can't be read is an error.
pub(crate) fn album_lists_without(store: &Store, people: &[String], username: &str) -> std::io::Result<AlbumLists> {
    photos::shared_albums::lists_without(store, people, username)
}

/// Saves what [`album_lists_without`] worked out.
pub(crate) fn save_album_lists(store: &Store, lists: AlbumLists) -> std::io::Result<()> {
    photos::shared_albums::save_lists(store, lists)
}

/// What is handed over, or would be: how many albums, and how many pictures are left out of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Handed {
    pub albums: usize,
    pub left_out: usize,
    /// In how many of them the names on faces were on, and are off now.
    pub names_off: usize,
    /// Their list is damaged, so nothing of it came along: what it is called now.
    pub aside: Option<String>,
}

impl Handed {
    /// What the owner has to know about it.
    pub(crate) fn message(&self) -> Option<String> {
        let name = self.aside.as_ref()?;
        Some(format!("Their list of albums is damaged, so no album came along. It is kept in the server's settings folder as {name}."))
    }
}

/// After `from`'s account is removed (`users`: everybody else): their albums go to `to`, and nothing in other people's albums
/// names them.
pub(crate) fn hand_over_albums(store: &Store, users: &[crate::auth::User], from: &str, to: &str) -> std::io::Result<Handed> {
    photos::album_handover::hand_over(store, users, from, to)
}

/// What [`hand_over_albums`] would do now.
pub(crate) fn albums_preview(store: &Store, from: &str, to: &str) -> std::io::Result<Handed> {
    photos::album_handover::preview(store, from, to)
}

/// Where `username`'s own albums are kept.
pub(crate) fn albums_file(store: &Store, username: &str) -> PathBuf {
    photos::shared_albums::own_file(store, username)
}

/// The people among `people` who have an album that names `username`.
pub(crate) fn albums_naming(store: &Store, people: &[String], username: &str) -> std::io::Result<Vec<String>> {
    photos::shared_albums::owners_naming(store, people, username)
}

/// What `username` said in Photos by name (people's names, "not alike"), if any of it is there.
pub(crate) fn names_left(store: &Store, username: &str) -> std::io::Result<Option<String>> {
    photos::removed::names_left(store, username)
}

/// After `username`'s account is removed: all of that goes.
pub(crate) fn forget_names(store: &Store, username: &str) -> std::io::Result<()> {
    photos::removed::forget_names(store, username)
}

/// After `username`'s account is removed: their Locked pictures stay hidden, and are nobody's.
pub(crate) fn release_locked(store: &Store, username: &str) -> std::io::Result<()> {
    photos::locked::release(store, username)
}

/// Where `username`'s Undo of Keep is kept.
pub(crate) fn undo_file(store: &Store, username: &str) -> PathBuf {
    photos::keep_merge::undo_file(store, username)
}

/// The name of album `key` ("owner/id") and `me`'s role in it, through the member list only.
pub(crate) fn album_member_view(store: &Store, me: &str, key: &str) -> Option<(String, Role)> {
    photos::shared_albums::member_view(store, me, key)
}

/// A fresh copy of the photo index in the settings folder, if Photos runs (for the backup).
pub(crate) fn copy_index_of(store: &Store) {
    photos::copy_index_of(store);
}

/// A PNG of a picture from an open video file.
pub(crate) fn extract_poster(file: File) -> Result<Vec<u8>, String> {
    photos::video::extract_poster(file)
}

/// The picture stored inside an open sound file.
pub(crate) fn extract_cover(file: File) -> Result<Vec<u8>, String> {
    photos::video::extract_cover(file)
}

/// The tile of an open PDF file, drawn in a child process as a photo is (the outer error: not tried).
pub(crate) fn pdf_tile(store: &Store, file: File) -> Result<Result<Vec<u8>, String>, String> {
    photos::pdf_tile(store, file)
}

/// The folder Photos keeps its index and thumbnails in (a local disk).
pub(crate) fn cache_root(store: &Store) -> PathBuf {
    photos::cache_root(store)
}

/// A short name for an address, the same in every run and build (names files in a cache folder).
pub(crate) fn address_hash(s: &str) -> u64 {
    photos::tiles::hash(s)
}

/// The most of each that [`odd_xml`] lets through.
pub(crate) type XmlLimits = photos::sidecar::Limits;

/// Whether an XML text holds more than `max`: it is not to be parsed then.
pub(crate) fn odd_xml(b: &[u8], max: &XmlLimits) -> bool {
    photos::sidecar::prescan(b, max).is_some()
}

#[cfg(test)]
#[path = "photolink_tests.rs"]
pub(crate) mod tests;
