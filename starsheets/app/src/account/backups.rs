//! What the Backups tab of the Settings window remembers (card 348, slice A2a: a pure move of
//! the 17 `backup_*` slots out of `Account`, nothing else changed). Declared from main.rs
//! (`account_backups`), like `account/pure.rs`, so its tests run on the build box too.

use serde_json::Value as Json;

use crate::account_pure::backup_list_failed;
use crate::busyrule::Answer as A;

#[derive(Default)]
pub(crate) struct Backups {
    /// The backup settings as the server last told them (None: not read yet).
    pub(crate) settings: Option<Json>,
    pub(crate) list: Option<Vec<Json>>,
    pub(crate) to: String,
    pub(crate) on: bool,
    pub(crate) hour: usize,
    pub(crate) key: Option<String>,
    pub(crate) old_key: String,
    pub(crate) has_old: bool,
    pub(crate) armed: Option<String>,
    /// Card 212: the backup whose Delete was clicked (it asks first), and what deleting it frees
    /// (its id and size, from POST api/backup/frees).
    pub(crate) delete_ask: Option<String>,
    pub(crate) frees: Option<(String, String)>,
    /// The files that open the backup folder were deleted outside Starbase: offer to start again.
    pub(crate) folder_damaged: bool,
    pub(crate) fresh_ask: bool,
    pub(crate) polled: f64,
    /// The next Reply::Settings is the answer to our own save: no "Changed on another device".
    pub(crate) mine: bool,
    /// Whose files a restore brings back (owner, sign-in on): the people the backups hold
    /// ({name, account}), and the choice (0 = your own, then each other person, then everyone).
    pub(crate) people: Vec<Json>,
    pub(crate) whose: usize,
}

impl Backups {
    /// Puts what the server holds (GET api/backup) into the Backups form.
    pub(crate) fn fill_backup_form(&mut self, v: &Json) {
        self.to = v["to"].as_str().filter(|t| !t.is_empty()).or(v["suggest"].as_str()).unwrap_or("").to_string();
        self.on = v["on"].as_bool().unwrap_or(true) || !v["set_up"].as_bool().unwrap_or(false);
        self.hour = v["hour"].as_u64().unwrap_or(3).min(23) as usize;
    }
}

/// How the server's message for a backup folder whose opening files were deleted starts (card 212).
const BACKUP_FOLDER_DAMAGED: &str = "The backup folder is damaged";

/// What one answer of `GET api/backup` asks of the account part.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Took {
    /// The settings were changed on another device: say so.
    pub(crate) elsewhere: bool,
    /// The backup that was running is done.
    pub(crate) finished: bool,
    /// Ask for the backups kept (again).
    pub(crate) ask_list: bool,
}

impl Backups {
    /// The settings as the server has them now.
    pub(crate) fn take_settings(&mut self, v: Json) -> Took {
        let was_running = self.settings.as_ref().is_some_and(|b| b["running"].as_bool().unwrap_or(false));
        let first = self.settings.is_none();
        let mine = std::mem::take(&mut self.mine);
        let changed = !first && v["version"] != self.settings.as_ref().map_or(Json::Null, |b| b["version"].clone());
        if first || changed {
            self.fill_backup_form(&v);
        }
        let finished = was_running && !v["running"].as_bool().unwrap_or(false);
        // Switched on or off: ask again (while off the list is asked quietly, card 211).
        let enabled = v["enabled"].as_bool().unwrap_or(true);
        let switched = !first && self.settings.as_ref().is_some_and(|b| b["enabled"].as_bool().unwrap_or(true) != enabled);
        let set_up = v["set_up"].as_bool().unwrap_or(false);
        self.settings = Some(v);
        Took { elsewhere: changed && !mine, finished, ask_list: set_up && (first || finished || switched) }
    }

    /// The list of backups couldn't be read; the error to show, if any (none while backups are off, card 211).
    pub(crate) fn list_failed(&mut self, e: String) -> Option<String> {
        self.folder_damaged = e.starts_with(BACKUP_FOLDER_DAMAGED);
        let enabled = self.settings.as_ref().is_none_or(|b| b["enabled"].as_bool().unwrap_or(true));
        match backup_list_failed(enabled, e) {
            Ok(none) => {
                self.list = Some(none);
                None
            }
            Err(e) => Some(e),
        }
    }

    /// Today the window's Save sends nothing (replaced by the fix in the next commit).
    #[cfg(test)]
    pub(crate) fn window_save(&mut self, _on_tab: bool) -> Option<Json> {
        None
    }
}

/// The answers the Backups tab waits for (card 348 A2b; were nine loose `Account` reply kinds). Inside this
/// file and `backups_ui.rs` `Reply` is this enum; Account's own is `account::Reply`.
pub(crate) enum Reply {
    /// Backup settings and how the last one went (GET /api/backup).
    Settings(Json),
    Enabled(bool),
    /// The backups kept (GET /api/backup/list).
    List(Vec<Json>),
    /// The backups list (or the people in it) couldn't be read: an error while backups are on,
    /// nothing at all while they are off (card 211).
    ListFailed(String),
    PeopleFailed(String),
    /// Whose folders the backups hold (GET /api/backup/people).
    People(Vec<Json>),
    Key(String),
    /// What deleting a backup frees: its id and the size in words (card 212).
    Frees(String, String),
    /// Settings saved, a backup started or a restore done: say so and look again.
    Done(String),
}

impl Reply {
    /// Which answer this is, for the busy rule (`busyrule`): a match with no `_`, so a new Reply must be classified.
    pub(crate) fn answer(&self) -> A {
        match self {
            Reply::Settings(..) => A::Backup,
            Reply::Enabled(..) => A::BackupEnabled,
            Reply::List(..) => A::BackupList,
            Reply::ListFailed(..) => A::BackupListFailed,
            Reply::PeopleFailed(..) => A::BackupPeopleFailed,
            Reply::People(..) => A::BackupPeople,
            Reply::Key(..) => A::BackupKey,
            Reply::Frees(..) => A::BackupFrees,
            Reply::Done(..) => A::BackupDone,
        }
    }
}

#[path = "backups_tab.rs"]
mod tab;
pub(crate) use tab::{Act, View};

#[cfg(test)]
#[path = "backups_tests.rs"]
mod tests;
