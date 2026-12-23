//! What the Backups tab of the Settings window remembers (card 348, slice A2a: a pure move of
//! the 18 `backup_*` slots out of `Account`, nothing else changed). Declared from main.rs
//! (`account_backups`), like `account/pure.rs`, so its tests run on the build box too.

use serde_json::Value as Json;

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
    /// The next Reply::Backup is the answer to our own save: no "Changed on another device".
    pub(crate) mine: bool,
    /// Whose files a restore brings back (owner, sign-in on): the people the backups hold
    /// ({name, account}), and the choice (0 = your own, then each other person, then everyone).
    pub(crate) people: Vec<Json>,
    pub(crate) whose: usize,
}

#[cfg(test)]
#[path = "backups_tests.rs"]
mod tests;
