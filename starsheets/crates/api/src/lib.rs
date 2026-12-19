//! The shapes of the server's replies (card 347). The app reads a reply into one of these types
//! instead of picking fields by hand with a default for each: a reply missing a field both
//! producers always send (the server and the desktop's local store), or with a field of the wrong
//! kind, fails to read, and the app shows an error instead of an empty screen.
//!
//! Rules for every type here: fields every producer always sends are required; the rest are
//! `Option` (missing is not the same as empty); unknown fields are ignored (an older app against a
//! newer server still reads the reply).

use std::collections::HashMap;

use serde::{Deserialize, Deserializer};
use serde_json::Value;
pub use starbase_design::Role;

/// `GET api/files` (the whole list) and its lazy part (`?folder=`, a folder's files and folders).
/// Only `files` and `folders` are required at the top: a lazy part has no `folder_info`, and the
/// desktop's local store (no accounts) sends no `space`, `admin` or roles.
#[derive(Clone, Debug, Deserialize)]
pub struct FilesListing {
    pub files: Vec<FileRow>,
    pub folders: Vec<String>,
    /// Per folder path: its id, owner, role, star, sharing and colour (the whole list only).
    #[serde(default)]
    pub folder_info: HashMap<String, FolderInfo>,
    /// The server's admin flag. Read here only so that a wrong kind (not true/false) fails the
    /// read; what is missing means is decided where the space is known (no space = local mode).
    #[serde(default)]
    pub admin: Option<bool>,
}

/// One file of a listing.
#[derive(Clone, Debug, Deserialize)]
pub struct FileRow {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// Seconds since 1970.
    pub modified: i64,
    pub size: u64,
    pub version: String,
    #[serde(default)]
    pub owner: Option<String>,
    /// Missing = the caller's own item; a word this build does not know = viewer (`Role::from_you`).
    #[serde(default, deserialize_with = "role_word")]
    pub role: Option<Role>,
    #[serde(default)]
    pub starred: Option<bool>,
    #[serde(default)]
    pub shared: Option<bool>,
    /// The caller's own sharing of it (people, link, public link); read by the app's sharing model.
    #[serde(default)]
    pub sharing: Option<Value>,
    /// When the caller last opened it (seconds).
    #[serde(default)]
    pub opened: Option<i64>,
    #[serde(default)]
    pub changed_by: Option<String>,
    #[serde(default)]
    pub mentioned_by: Option<String>,
    /// How many card notes a notebook file holds.
    #[serde(default)]
    pub notes: Option<u64>,
}

/// One folder's facts in `folder_info`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct FolderInfo {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub owner: Option<String>,
    /// Missing = the caller's own folder; an unknown word = viewer.
    #[serde(default, deserialize_with = "role_word")]
    pub role: Option<Role>,
    #[serde(default)]
    pub starred: Option<bool>,
    #[serde(default)]
    pub shared: Option<bool>,
    #[serde(default)]
    pub sharing: Option<Value>,
    #[serde(default)]
    pub colour: Option<String>,
}

/// A role word as `Role::from_you` reads it: no word (or null) = None (own item); any word, known
/// or not, = Some (an unknown one is a viewer, never more). A role that is not a word fails.
fn role_word<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Role>, D::Error> {
    let word: Option<String> = Option::deserialize(d)?;
    Ok(word.map(|w| Role::from_you(Some(&w))))
}
