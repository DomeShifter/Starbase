//! The Backups tab of the Settings window (owner): what each answer from the server changes (card 348,
//! slice A2b: a pure move out of `account/mod.rs`). These stay methods on `Account`: they also set its
//! done and error lines. Browser only, like `account/mod.rs`; what needs no browser is in `backups.rs`.

use serde_json::{Value as Json, json};

use super::{Account, CHANGED_ELSEWHERE, call, call_with};
use crate::account_backups::Reply;
use crate::account_pure::backup_list_failed;
use crate::files::Method;
use crate::house;

/// How the server's message for a backup folder whose opening files were deleted starts (card 212).
const BACKUP_FOLDER_DAMAGED: &str = "The backup folder is damaged";

impl From<Reply> for super::Reply {
    fn from(r: Reply) -> Self {
        super::Reply::Backups(r)
    }
}

impl Account {
    /// One answer for the Backups tab arrived (each arm is what `logic` did before the move).
    pub(super) fn take_backups_reply(&mut self, ctx: &egui::Context, r: Reply) {
        match r {
            Reply::Settings(v) => {
                let was_running = self.backups.settings.as_ref().is_some_and(|b| b["running"].as_bool().unwrap_or(false));
                let first = self.backups.settings.is_none();
                let mine = std::mem::take(&mut self.backups.mine);
                let changed = !first && v["version"] != self.backups.settings.as_ref().map_or(Json::Null, |b| b["version"].clone());
                if changed && !mine {
                    house::toast(ctx, CHANGED_ELSEWHERE);
                }
                if first || changed {
                    self.backups.fill_backup_form(&v);
                }
                let set_up = v["set_up"].as_bool().unwrap_or(false);
                let finished = was_running && !v["running"].as_bool().unwrap_or(false);
                // Switched on or off: ask again (while off the list is asked quietly, card 211).
                let enabled = v["enabled"].as_bool().unwrap_or(true);
                let switched = !first && self.backups.settings.as_ref().is_some_and(|b| b["enabled"].as_bool().unwrap_or(true) != enabled);
                self.backups.settings = Some(v);
                if finished {
                    // The line at the top now says how it went.
                    self.done = None;
                }
                if set_up && (first || finished || switched) {
                    self.ask_backup_list(ctx);
                }
            }
            Reply::Enabled(enabled) => {
                if let Some(v) = &mut self.backups.settings {
                    v["enabled"] = json!(enabled);
                }
                self.backups.mine = true;
                call(&self.inbox, ctx, Method::Get, "api/backup", None, |v| Reply::Settings(v).into());
                self.done = Some(if enabled { "Backups enabled." } else { "Backups turned off." }.into());
            }
            Reply::List(l) => {
                self.backups.folder_damaged = false;
                self.backups.list = Some(l);
            }
            Reply::Frees(id, size) => self.backups.frees = Some((id, size)),
            Reply::ListFailed(e) => {
                self.backups.folder_damaged = e.starts_with(BACKUP_FOLDER_DAMAGED);
                let enabled = self.backups.settings.as_ref().is_none_or(|b| b["enabled"].as_bool().unwrap_or(true));
                match backup_list_failed(enabled, e) {
                    Ok(none) => self.backups.list = Some(none),
                    Err(e) => self.error = Some(e),
                }
            }
            Reply::PeopleFailed(e) => {
                let enabled = self.backups.settings.as_ref().is_none_or(|b| b["enabled"].as_bool().unwrap_or(true));
                if let Err(e) = backup_list_failed(enabled, e) {
                    self.error = Some(e);
                }
            }
            Reply::People(p) => self.backups.people = p,
            Reply::Key(k) => self.backups.key = Some(k),
            Reply::Done(msg) => {
                self.backups.mine = true;
                self.done = Some(msg);
                self.error = None;
                self.backups.old_key.clear();
                self.backups.has_old = false;
                call(&self.inbox, ctx, Method::Get, "api/backup", None, |v| Reply::Settings(v).into());
                self.ask_backup_list(ctx);
            }
        }
    }

    /// Asks for the backups kept (and, for the owner, whose folders are in them). While backups are
    /// off a failure is quiet: the panel just says they're off (card 211).
    fn ask_backup_list(&self, ctx: &egui::Context) {
        call_with(
            &self.inbox,
            ctx,
            Method::Get,
            "api/backup/list",
            None,
            None,
            |v| Reply::List(v.as_array().cloned().unwrap_or_default()).into(),
            |e| Reply::ListFailed(e).into(),
        );
        if self.auth {
            call_with(
                &self.inbox,
                ctx,
                Method::Get,
                "api/backup/people",
                None,
                None,
                |v| Reply::People(v.as_array().cloned().unwrap_or_default()).into(),
                |e| Reply::PeopleFailed(e).into(),
            );
        }
    }
}
