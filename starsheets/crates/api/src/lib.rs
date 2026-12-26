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
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
pub use starbase_design::Role;

/// `GET api/files` (the whole list) and its lazy part (`?folder=`, a folder's files and folders).
/// Only `files` and `folders` are required at the top: a lazy part has no `folder_info`, and the
/// desktop's local store (no accounts) sends no `space`, `admin` or roles.
/// Read-only on purpose (no `Serialize`): the server writes the rows and folder facts itself, and a
/// derived write of this whole type would put `null` and empty values on the wire.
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

/// One file of a listing. Fields are declared in sorted key order: the server writes this type
/// straight into the reply, and the bytes are the ones the old `json!` rows gave (sorted keys).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct FileRow {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub changed_by: Option<String>,
    pub folder: String,
    pub id: String,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub mentioned_by: Option<String>,
    /// Seconds since 1970.
    pub modified: i64,
    pub name: String,
    /// How many card notes a notebook file holds.
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub notes: Option<u64>,
    /// When the caller last opened it (seconds).
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub opened: Option<i64>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Missing = the caller's own item; a word this build does not know = viewer (`Role::from_you`).
    #[serde(default, deserialize_with = "role_word", serialize_with = "role_out", skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub shared: Option<bool>,
    /// The caller's own sharing of it (people, link, public link); read by the app's sharing model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sharing: Option<Value>,
    pub size: u64,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub starred: Option<bool>,
    pub version: String,
}

/// One folder's facts in `folder_info` (keys in sorted order; all but `modified` always written).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct FolderInfo {
    #[serde(default, deserialize_with = "lenient")]
    pub colour: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub id: Option<String>,
    /// The folder's own date, seconds since 1970; left out when the server doesn't know it.
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub modified: Option<i64>,
    #[serde(default, deserialize_with = "lenient")]
    pub owner: Option<String>,
    /// Missing = the caller's own folder; an unknown word = viewer.
    #[serde(default, deserialize_with = "role_word", serialize_with = "role_out")]
    pub role: Option<Role>,
    #[serde(default, deserialize_with = "lenient")]
    pub shared: Option<bool>,
    #[serde(default)]
    pub sharing: Option<Value>,
    #[serde(default, deserialize_with = "lenient")]
    pub starred: Option<bool>,
}

/// The word the server writes for a role (the files' spelling the app reads back with
/// `Role::from_you`): owner, edit, comment, view.
pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Editor => "edit",
        Role::Commenter => "comment",
        Role::Viewer => "view",
    }
}

fn role_out<S: Serializer>(role: &Option<Role>, s: S) -> Result<S::Ok, S::Error> {
    match role {
        Some(r) => s.serialize_str(role_name(*r)),
        None => s.serialize_none(),
    }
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

#[cfg(test)]
mod wire_tests;

/// Card 446: a mark of the rows (name, original place, delete time) a Bin page shows. The page
/// sends it with Empty bin and the server works it out from its own Bin: another mark, another
/// Bin. The order of the rows doesn't count.
pub fn bin_mark<'a>(rows: impl IntoIterator<Item = (&'a str, &'a str, i64)>) -> String {
    let mut rows: Vec<_> = rows.into_iter().collect();
    rows.sort_unstable();
    starbase_design::save_sure::Fingerprint::of(serde_json::json!(rows).to_string().as_bytes()).to_text()
}
