//! What Settings remembers about folders: the lists of Settings > Folders and > Photos, the
//! owner's server folders, and their Undo and waiting calls (card 348, slice A3: a pure move of 18
//! slots out of `Account`, nothing else changed; the methods stay there). Declared from main.rs
//! (`account_paths`), like `account/pure.rs`, so its tests run on the build box too.

use serde_json::Value as Json;

use crate::store::Method;

/// The folder picker under Settings > Folders: which list, which entry (none = adding), and the
/// shared picker (card #71) whose places are "" = your own My files, otherwise the id of an
/// assigned folder.
pub(crate) struct PathEditor {
    pub(crate) kind: &'static str,
    pub(crate) id: Option<String>,
    pub(crate) pick: crate::folderpick::FolderPick,
}

/// What the snackbar's Undo puts back after a Settings > Folders change: an added folder comes off
/// the list again (`id` None: found by `path`), a changed one gets its old `path` back.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PathUndo {
    pub(crate) kind: &'static str,
    pub(crate) id: Option<String>,
    pub(crate) path: String,
    /// Card 170: folders the change took off the list (`{id, path, label, at}`); Undo puts them back.
    pub(crate) removed: Vec<Json>,
}

#[derive(Default)]
pub(crate) struct Folders {
    /// Settings > Folders: the lists, the assigned folders you may pick from, the open picker.
    pub(crate) paths: Option<Json>,
    /// The Folders lists were asked for since Settings opened (so "Loading folders…" can ask again if nothing was sent).
    pub(crate) paths_asked: std::cell::Cell<bool>,
    pub(crate) mounts: std::collections::BTreeMap<String, String>,
    pub(crate) path_editor: Option<PathEditor>,
    /// The row of Settings > Folders asking "Take … off this list?": (list, folder id).
    pub(crate) remove_ask: Option<(&'static str, String)>,
    /// Settings > Folders scrolling (card 116): where a jump link asked to go, each section's top
    /// (inside the scroll area, last frame), how far it is scrolled, and "scroll the open editor in".
    pub(crate) folders_jump: Option<f32>,
    pub(crate) folder_tops: [f32; 3],
    pub(crate) folders_offset: f32,
    pub(crate) folders_reveal: bool,
    /// Undo for the folder change on its way to the server, then for the snackbar showing it.
    pub(crate) undo_next: Option<PathUndo>,
    /// Card 170: further folder calls of one Undo, sent one after another.
    pub(crate) path_queue: std::collections::VecDeque<(Method, String, Option<Json>)>,
    /// Card 170: the number of the latest check of the inline "Add folder" card's folder.
    pub(crate) check_seq: u64,
    pub(crate) path_undo: Option<PathUndo>,
    /// Card 116: `GET api/server-folders` (owner).
    pub(crate) server_folders: Option<Json>,
    /// Card 118: the calls Undo makes (give a removed folder back to each person), the calls
    /// still to send (one change per request, in order), and the open people picker (folder path).
    pub(crate) server_undo: Option<Vec<crate::server_folders::Call>>,
    pub(crate) server_undo_next: Option<Vec<crate::server_folders::Call>>,
    pub(crate) server_queue: std::collections::VecDeque<crate::server_folders::Call>,
    /// Card 447: the missing server folder whose row asks "Remove … from everyone?" (its path).
    pub(crate) server_remove_ask: Option<String>,
    pub(crate) server_picker: Option<(String, starbase_design::ui::people_picker::PeoplePicker)>,
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;
