//! Card 364 slice 3: the full file list (`/api/files`) as plain rows, not a JSON value per file.
//! A 100k-file library used to build one `serde_json::Value` map per file (~2.5 KB at peak each,
//! +187 MB per call); a [`FileRow`] is one small struct, written straight into the reply bytes.
//!
//! The bytes are the ones the old `json!` rows gave: serde_json's maps keep their keys sorted, so
//! the fields below are declared in that order, and [`FileList`] puts "files" among its other keys
//! where a sorted map would (file_list_tests.rs compares old and new on a seeded tree).

use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::{Map, Value};

/// One file of the full list. Fields in sorted key order (the order a `Value` map writes them);
/// the per-person marks (`owner` ... `starred`) are set by the server's `after_files`.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct FileRow {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_by: Option<Value>,
    pub folder: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentioned_by: Option<Value>,
    pub modified: i64,
    pub name: String,
    /// A notebook's active-note count (card 125).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sharing: Option<Value>,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starred: Option<bool>,
    pub version: String,
}

/// The full list: its rows, plus every other key of the reply (`folders`, `folder_ids`, and after
/// `after_files` the person's own fields). `rest` never holds "files".
pub struct FileList {
    pub files: Vec<FileRow>,
    pub rest: Map<String, Value>,
}

impl Serialize for FileList {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.rest.len() + 1))?;
        let mut files_done = false;
        for (k, v) in self.rest.iter().filter(|(k, _)| k.as_str() != "files") {
            if !files_done && k.as_str() > "files" {
                m.serialize_entry("files", &self.files)?;
                files_done = true;
            }
            m.serialize_entry(k, v)?;
        }
        if !files_done {
            m.serialize_entry("files", &self.files)?;
        }
        m.end()
    }
}

impl FileList {
    /// The reply's bytes, written once (no `Value` tree in between).
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// The list as one JSON value (the store's own route and tests; not the server's reply).
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}
