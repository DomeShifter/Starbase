//! What the Backups tab of the Settings window remembers (card 348, slice A2a: a pure move of
//! the 17 `backup_*` slots out of `Account`, nothing else changed). Declared from main.rs
//! (`account_backups`), like `account/pure.rs`, so its tests run on the build box too.

use serde_json::{Value as Json, json};

use crate::account_pure::{backup_list_failed, backup_list_shown};
use crate::busyrule::Answer as A;

/// The choices on the tab that wait for the window's Save (card 510).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Form {
    /// The folder, as the server keeps it: no spaces around it, no / at the end.
    to: String,
    on: bool,
    hour: usize,
}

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
    /// Who gets the files, for a backup from before the person's account: its id, their username, and
    /// the choice (0 = them, 1 = whoever restores). None: not chosen yet.
    pub(crate) give: Option<(String, String, usize)>,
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
    /// How often this page changed the settings (or was handed newer ones): an answer to a question
    /// asked before the last time is old and not looked at.
    pub(crate) changes: u64,
    /// Whose files a restore brings back (owner, sign-in on): the people the backups hold
    /// ({name, account}), and the choice (0 = your own, then each other person, then everyone).
    pub(crate) people: Vec<Json>,
    pub(crate) whose: usize,
    /// What the form was filled with: it waits for Save while it differs (card 510).
    pub(crate) base: Option<Form>,
    /// A save on its way: what it sent.
    pub(crate) sent: Option<Form>,
    /// The settings / the backups kept couldn't be read; gone when they are asked for again.
    pub(crate) settings_error: Option<String>,
    pub(crate) list_error: Option<String>,
    /// How tall the open question was last drawn: it scrolls into view when it opens or grows.
    pub(crate) ask_height: f32,
    /// Card 704: the restore this page waits for (they are numbered), and when it last asked how far it is.
    pub(crate) restoring: Option<u64>,
    pub(crate) restores: u64,
    pub(crate) restore_polled: f64,
    /// Its request failed with this, and whether it turned out to go on all the same.
    pub(crate) restore_cut: Option<(String, bool)>,
}

impl Backups {
    /// Puts what the server holds (GET api/backup) into the Backups form.
    pub(crate) fn fill_backup_form(&mut self, v: &Json) {
        self.to = v["to"].as_str().filter(|t| !t.is_empty()).or(v["suggest"].as_str()).unwrap_or("").to_string();
        self.on = v["on"].as_bool().unwrap_or(true) || !v["set_up"].as_bool().unwrap_or(false);
        self.hour = v["hour"].as_u64().unwrap_or(3).min(23) as usize;
        self.base = Some(self.form());
    }

    fn form(&self) -> Form {
        Form { to: self.to.trim().trim_end_matches('/').to_string(), on: self.on, hour: self.hour }
    }

    /// The recovery key typed for a folder with backups from before.
    fn typed_key(&self) -> Option<&str> {
        Some(self.old_key.trim()).filter(|k| self.has_old && !k.is_empty())
    }

    /// Whether backups are set up; None while the settings aren't read.
    fn set_up(&self) -> Option<bool> {
        self.settings.as_ref().map(|v| v["set_up"].as_bool().unwrap_or(false))
    }

    /// Something on the tab was changed and not saved yet.
    pub(crate) fn waiting(&self) -> bool {
        self.base.as_ref().is_some_and(|b| *b != self.form()) || self.typed_key().is_some()
    }

    /// The window's Save can be pressed: not while a save is on its way, nor before the settings
    /// it would change have been read (again).
    pub(crate) fn can_save(&self) -> bool {
        self.sent.is_none() && !(self.waiting() && self.settings.is_none())
    }

    /// The window's Save (card 510), whichever tab is open: the changed choices of backups that are
    /// set up. It never sets them up: that has its own button.
    pub(crate) fn window_save(&mut self) -> Option<Json> {
        if self.set_up() == Some(true) && self.waiting() { self.send() } else { None }
    }

    /// "Set up backups" on the tab: the folder shown, for the first time.
    pub(crate) fn first_set_up(&mut self) -> Option<Json> {
        if self.set_up() == Some(false) { self.send() } else { None }
    }

    /// Something was chosen for backups that were never set up: Save doesn't keep that.
    pub(crate) fn not_kept(&self) -> bool {
        self.set_up() == Some(false) && self.waiting()
    }

    /// What to send, one at a time: nothing while the server hasn't answered the last one.
    fn send(&mut self) -> Option<Json> {
        if self.sent.is_some() {
            return None;
        }
        let form = self.form();
        let mut body = json!({ "to": form.to, "on": form.on, "hour": form.hour });
        if let Some(k) = self.typed_key() {
            body["key"] = json!(k);
        }
        self.sent = Some(form);
        Some(body)
    }

    /// A restore starts at `now`: its number. How far it is is asked a while later.
    pub(crate) fn restore_starts(&mut self, now: f64) -> u64 {
        self.restores += 1;
        self.restoring = Some(self.restores);
        self.restore_cut = None;
        self.restore_polled = now;
        self.restores
    }

    /// Time to ask how far the restore is: which one.
    pub(crate) fn restore_to_ask(&mut self, now: f64) -> Option<u64> {
        let n = self.restoring.filter(|_| now - self.restore_polled > 2.0)?;
        self.restore_polled = now;
        Some(n)
    }

    /// The restore's request failed with `e`: the server's own word, or a proxy's while the restore goes
    /// on. The next answer about it says which; those to earlier questions don't count (a new number).
    pub(crate) fn restore_failed(&mut self, e: String) {
        self.restores += 1;
        self.restoring = Some(self.restores);
        self.restore_polled = f64::NEG_INFINITY;
        self.restore_cut = Some((e, false));
    }

    /// After [`Self::restore_failed`]: how restore `n` ended by this answer, if it did: Ok = nobody
    /// knows how, Err = with the error its request got.
    pub(crate) fn restore_over(&mut self, n: u64, v: &Json) -> Option<Result<(), String>> {
        let (e, goes_on) = self.restore_cut.as_mut().filter(|_| self.restoring == Some(n))?;
        if !v.is_null() {
            *goes_on |= crate::restore_words::restoring_words(v).is_some();
            return None;
        }
        let over = if *goes_on { Ok(()) } else { Err(std::mem::take(e)) };
        self.restoring = None;
        self.restore_cut = None;
        Some(over)
    }

    /// What to show for an answer about restore `n`: nothing once it has ended, however late the answer.
    pub(crate) fn restore_said(&self, n: u64, v: &Json) -> Option<String> {
        crate::restore_words::restoring_words(v).filter(|_| self.restoring == Some(n))
    }

    /// The save on its way was kept. What was typed since still waits.
    pub(crate) fn saved(&mut self) {
        let Some(sent) = self.sent.take() else { return };
        // Closed meanwhile (the form was put back): it shows what was saved.
        if self.base.as_ref() == Some(&self.form()) {
            self.to = sent.to.clone();
            self.on = sent.on;
            self.hour = sent.hour;
        }
        self.base = Some(sent);
        self.changed_here();
        self.old_key.clear();
        self.has_old = false;
    }

    /// This page changed the settings: the next answer isn't another device's, and one to a question
    /// asked before now is old.
    pub(crate) fn changed_here(&mut self) {
        self.mine = true;
        self.changes += 1;
    }

    /// Whether the window closes after a save: nothing to look at (`stays`), nothing typed since, and
    /// nothing else in the window that waits for Save (`others`, Sheets' own choices too).
    pub(crate) fn closes(&self, stays: bool, others: usize) -> bool {
        !stays && !self.waiting() && others == 0
    }

    /// The window closed: what was typed and not saved is put back, open questions are gone.
    pub(crate) fn put_away(&mut self) {
        if let Some(b) = self.base.clone() {
            self.to = b.to;
            self.on = b.on;
            self.hour = b.hour;
        }
        self.old_key.clear();
        self.has_old = false;
        self.key = None;
        self.armed = None;
        self.give = None;
        self.delete_ask = None;
        self.fresh_ask = false;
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
    /// An answer about the settings, asked when `changes` stood at `asked`: None when it is too old.
    pub(crate) fn take_answer(&mut self, asked: u64, v: Json) -> Option<Took> {
        (asked == self.changes).then(|| self.take_settings(v))
    }

    /// The settings as the server has them now.
    pub(crate) fn take_settings(&mut self, v: Json) -> Took {
        let was_running = self.settings.as_ref().is_some_and(|b| b["running"].as_bool().unwrap_or(false));
        let first = self.settings.is_none();
        let mine = std::mem::take(&mut self.mine);
        let changed = !first && v["version"] != self.settings.as_ref().map_or(Json::Null, |b| b["version"].clone());
        self.settings_error = None;
        // Typed and not saved: it stays, unless another device changed the same settings meanwhile.
        let elsewhere = if self.base.is_some() && self.waiting() {
            let mut now = Backups::default();
            now.fill_backup_form(&v);
            let other = !mine && now.base != self.base && now.base.as_ref() != Some(&self.form());
            if other {
                self.fill_backup_form(&v);
            } else {
                self.base = now.base;
            }
            other
        } else {
            if first || changed {
                self.fill_backup_form(&v);
            }
            changed && !mine
        };
        let finished = was_running && !v["running"].as_bool().unwrap_or(false);
        // Switched on or off: ask again (while off the list is asked quietly, card 211).
        let enabled = v["enabled"].as_bool().unwrap_or(true);
        let switched = !first && self.settings.as_ref().is_some_and(|b| b["enabled"].as_bool().unwrap_or(true) != enabled);
        let set_up = v["set_up"].as_bool().unwrap_or(false);
        self.settings = Some(v);
        Took { elsewhere, finished, ask_list: set_up && (first || finished || switched) }
    }

    /// The backups kept are asked for (again): what the last answer said is over.
    pub(crate) fn list_asked(&mut self) {
        self.list_error = None;
        self.folder_damaged = false;
    }

    /// The list of backups couldn't be read: the error stands alone, no list and no "Loading" with
    /// it (nothing at all while backups are off, card 211).
    pub(crate) fn list_failed(&mut self, e: String) {
        self.folder_damaged = e.starts_with(BACKUP_FOLDER_DAMAGED);
        let enabled = self.settings.as_ref().is_none_or(|b| b["enabled"].as_bool().unwrap_or(true));
        match backup_list_failed(enabled, e) {
            Ok(none) => self.list = Some(none),
            Err(e) => {
                self.list = None;
                self.list_error = Some(e);
            }
        }
    }

    /// Whose files the backups hold couldn't be read: said like a list that couldn't be.
    pub(crate) fn people_failed(&mut self, e: String) {
        let enabled = self.settings.as_ref().is_none_or(|b| b["enabled"].as_bool().unwrap_or(true));
        if let Err(e) = backup_list_failed(enabled, e) {
            self.list_error.get_or_insert(e);
        }
    }

    /// What "Backups kept" shows: see [`backup_list_shown`], and `failed` when it couldn't be read.
    pub(crate) fn list_shown(&self, enabled: bool) -> &'static str {
        match backup_list_shown(enabled, self.list.as_deref()) {
            "loading" if self.list_error.is_some() => "failed",
            shown => shown,
        }
    }
}

/// The words after a save, from the server's `result`, and whether the window stays open to show
/// them (a folder was set up or found: there is a key to keep, or a list to look at).
pub(crate) fn saved_words(result: Option<&str>) -> (&'static str, bool) {
    match result {
        Some("made") => ("Backups are set up. Now keep a copy of the recovery key somewhere else.", true),
        Some("found") => ("Found the backups in that folder; they'll carry on there.", true),
        _ => ("Saved.", false),
    }
}

/// Said when Save closes the window with choices for backups that were never set up.
pub(crate) const NOT_KEPT: &str =
    "Backups are not set up, so what you chose there was not kept. To set them up: Settings > Backups > Set up backups.";

/// "Back up now" had no answer: (words, it's an error). Out of time is no failure: the server may well
/// be backing up, and refuses a second one meanwhile.
pub(crate) fn run_unanswered(out_of_time: bool, e: String) -> (String, bool) {
    if out_of_time { ("The server hasn't answered yet. The backup may still be running.".into(), false) } else { (e, true) }
}

/// The answers the Backups tab waits for (card 348 A2b; were nine loose `Account` reply kinds). Inside this
/// file and `backups_ui.rs` `Reply` is this enum; Account's own is `account::Reply`.
pub(crate) enum Reply {
    /// Backup settings and how the last one went (GET /api/backup), and `changes` when they were asked for.
    Settings(u64, Json),
    /// They couldn't be read (or no answer came in time).
    SettingsFailed(String),
    /// The window's Save (or "Set up backups") was kept (the server's `result`), or not.
    Saved(Option<String>),
    SaveFailed(String),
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
    /// A backup started, deleted or a restore done: say so and look again.
    Done(String),
    /// How far restore number N is (GET /api/backup/restoring); how it ended, or why it stopped.
    Restoring(u64, Json),
    Restored(String),
    RestoreFailed(String),
}

impl Reply {
    /// Which answer this is, for the busy rule (`busyrule`): a match with no `_`, so a new Reply must be classified.
    pub(crate) fn answer(&self) -> A {
        match self {
            Reply::Settings(..) | Reply::SettingsFailed(..) => A::Backup,
            Reply::Saved(..) => A::BackupDone,
            Reply::SaveFailed(..) => A::Error,
            Reply::Enabled(..) => A::BackupEnabled,
            Reply::List(..) => A::BackupList,
            Reply::ListFailed(..) => A::BackupListFailed,
            Reply::PeopleFailed(..) => A::BackupPeopleFailed,
            Reply::People(..) => A::BackupPeople,
            Reply::Key(..) => A::BackupKey,
            Reply::Frees(..) => A::BackupFrees,
            Reply::Done(..) | Reply::Restored(..) => A::BackupDone,
            Reply::Restoring(..) => A::Backup,
            Reply::RestoreFailed(..) => A::Error,
        }
    }
}

#[path = "backups_tab.rs"]
mod tab;
pub(crate) use tab::{Act, View};

#[cfg(test)]
#[path = "backups_tests.rs"]
mod tests;
