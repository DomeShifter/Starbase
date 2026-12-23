//! What the Backups tab of the Settings window remembers (card 348, slice A2a: a pure move of
//! the 17 `backup_*` slots out of `Account`, nothing else changed). Declared from main.rs
//! (`account_backups`), like `account/pure.rs`, so its tests run on the build box too.

use serde_json::Value as Json;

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

#[cfg(test)]
#[path = "backups_tests.rs"]
mod tests;
