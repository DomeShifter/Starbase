//! The shapes of the server's replies (card 347). The app reads a reply into one of these types
//! instead of picking fields by hand with a default for each: a reply missing a field both
//! producers always send (the server and the desktop's local store), or with a field of the wrong
//! kind, fails to read, and the app shows an error instead of an empty screen.
//!
//! Rules for every type here: fields every producer always sends are required; the rest are
//! `Option` (missing is not the same as empty), and an optional field of the wrong kind (an odd
//! value in someone's stored marks) is dropped on its own (`lenient`), never the whole list; unknown fields are ignored (an older app against a
//! newer server still reads the reply).

use std::collections::HashMap;

use serde::de::DeserializeOwned;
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
    #[serde(default, deserialize_with = "lenient")]
    pub owner: Option<String>,
    /// Missing = the caller's own item; a word this build does not know = viewer (`Role::from_you`).
    #[serde(default, deserialize_with = "role_word")]
    pub role: Option<Role>,
    #[serde(default, deserialize_with = "lenient")]
    pub starred: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub shared: Option<bool>,
    /// The caller's own sharing of it (people, link, public link); read by the app's sharing model.
    #[serde(default)]
    pub sharing: Option<Value>,
    /// When the caller last opened it (seconds).
    #[serde(default, deserialize_with = "lenient")]
    pub opened: Option<i64>,
    #[serde(default, deserialize_with = "lenient")]
    pub changed_by: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub mentioned_by: Option<String>,
    /// How many card notes a notebook file holds.
    #[serde(default, deserialize_with = "lenient")]
    pub notes: Option<u64>,
}

/// One folder's facts in `folder_info`.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct FolderInfo {
    #[serde(default, deserialize_with = "lenient")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub owner: Option<String>,
    /// Missing = the caller's own folder; an unknown word = viewer.
    #[serde(default, deserialize_with = "role_word")]
    pub role: Option<Role>,
    #[serde(default, deserialize_with = "lenient")]
    pub starred: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub shared: Option<bool>,
    #[serde(default)]
    pub sharing: Option<Value>,
    #[serde(default, deserialize_with = "lenient")]
    pub colour: Option<String>,
}

/// A role word as `Role::from_you` reads it: no word (or null) = None (own item); any word, known
/// or not, = Some (an unknown one is a viewer, never more). A role that is not a word is a viewer.
fn role_word<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Role>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Null => None,
        Value::String(w) => Some(Role::from_you(Some(&w))),
        other => {
            log::debug!("file list: role {other} is not a word: viewer");
            Some(Role::Viewer)
        }
    })
}

/// An optional field read on its own: missing, null or of the wrong kind = None (with a dev-log
/// line), so one odd stored value (a colour saved as a number) drops only that mark, not the row
/// or the list.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
    let v = Value::deserialize(d)?;
    if v.is_null() {
        return Ok(None);
    }
    Ok(serde_json::from_value(v).map_err(|e| log::debug!("file list: an optional field dropped: {e}")).ok())
}
