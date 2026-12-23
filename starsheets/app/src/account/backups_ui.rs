//! The Backups tab of the Settings window (owner): the drawing of the tab and what each answer from the server changes (card 348,
//! slice A2b: a pure move out of `account/mod.rs`). These stay methods on `Account`: they also set its
//! done and error lines. Browser only, like `account/mod.rs`; what needs no browser is in `backups.rs`.

use serde_json::{Value as Json, json};

use super::{
    Account, BACKUP_FOLDERS_STATE, BACKUP_LIST_STATE, BACKUP_NOTE_STATE, CHANGED_ELSEWHERE, Dialog, call, call_if, call_with, me, settings_dialog,
    settings_room,
};
use crate::account_backups::{self as backups, Act, Reply, View};
use crate::account_pure::backup_list_failed;
use crate::files::Method;
use crate::house;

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
                let took = self.backups.take_settings(v);
                if took.elsewhere {
                    house::toast(ctx, CHANGED_ELSEWHERE);
                }
                if took.finished {
                    // The line at the top now says how it went.
                    self.done = None;
                }
                if took.ask_list {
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
                if let Some(e) = self.backups.list_failed(e) {
                    self.error = Some(e);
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

    pub(super) fn backups_ui(&mut self, ctx: &egui::Context) {
        // While one runs, look again every two seconds.
        if self.backups.settings.as_ref().is_some_and(|v| v["running"].as_bool().unwrap_or(false)) {
            let t = ctx.input(|i| i.time);
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            if t - self.backups.polled > 2.0 {
                self.backups.polled = t;
                call(&self.inbox, ctx, Method::Get, "api/backup", None, |v| backups::Reply::Settings(v).into());
            }
        }
        let mut close = false;
        let act = settings_dialog(ctx, &mut close, |ui| {
            if self.settings_tabs(ui) {
                return Act::default();
            }
            let me = me().map(|m| m.username).unwrap_or_default();
            let view = View { busy: self.busy, auth: self.auth, me: &me, error: self.error.as_deref(), done: self.done.as_deref() };
            self.backups.tab_ui(ui, settings_room(ctx), &view)
        });
        if let Some(v) = &self.backups.settings {
            let folders = v["folders"].as_array().cloned().unwrap_or_default();
            BACKUP_FOLDERS_STATE.with(|s| *s.borrow_mut() = json!(folders));
            BACKUP_NOTE_STATE.with(|s| *s.borrow_mut() = json!({ "done": self.done, "error": self.error }));
            if v["set_up"].as_bool().unwrap_or(false) {
                BACKUP_LIST_STATE.with(|s| *s.borrow_mut() = self.backups.hook_state());
            }
        }
        if act.copied {
            self.done = Some("Recovery key copied.".into());
        }
        if let Some(text) = &act.download
            && let Err(e) = crate::web::download_file("Starbase backup recovery key.txt", text.as_bytes())
        {
            self.error = Some(e);
        }
        if close || act.close || starbase_design::typing::escape_pressed(ctx) {
            self.dialog = Dialog::None;
            self.backups.key = None;
        } else if self.busy {
            // One request at a time.
        } else if let Some(enabled) = act.master {
            self.busy = true;
            self.error = None;
            let version = self.backups.settings.as_ref().and_then(|b| b["version"].as_str()).map(str::to_string);
            call_if(&self.inbox, ctx, Method::Post, "api/backup", Some(json!({"enabled": enabled})), version, |v| {
                backups::Reply::Enabled(v["enabled"].as_bool() == Some(true)).into()
            });
        } else if act.save {
            self.busy = true;
            self.error = None;
            let mut body = json!({ "to": self.backups.to.trim(), "on": self.backups.on, "hour": self.backups.hour });
            if self.backups.has_old && !self.backups.old_key.trim().is_empty() {
                body["key"] = json!(self.backups.old_key.trim());
            }
            let version = self.backups.settings.as_ref().and_then(|b| b["version"].as_str()).map(str::to_string);
            call_if(&self.inbox, ctx, Method::Post, "api/backup", Some(body), version, |v| {
                backups::Reply::Done(match v["result"].as_str() {
                    Some("made") => "Backups are set up. Now keep a copy of the recovery key (below) somewhere else.".into(),
                    Some("found") => "Found the backups in that folder; they'll carry on there.".into(),
                    _ => "Saved.".into(),
                })
                .into()
            });
        } else if act.now {
            self.busy = true;
            self.error = None;
            self.backups.polled = 0.0;
            call(&self.inbox, ctx, Method::Post, "api/backup/run", None, |_| backups::Reply::Done("Backup started.".into()).into());
        } else if let Some((id, whose)) = act.restore {
            self.busy = true;
            self.error = None;
            self.backups.armed = None;
            self.done = Some("Restoring…".into());
            let mut body = json!({ "id": id });
            if let Some(w) = whose {
                body["whose"] = json!(w);
            }
            call(&self.inbox, ctx, Method::Post, "api/backup/restore", Some(body), |v| {
                backups::Reply::Done(crate::restore_words::restored_words(&v)).into()
            });
        } else if let Some(id) = act.ask_delete {
            self.backups.delete_ask = Some(id.clone());
            self.backups.frees = None;
            call(&self.inbox, ctx, Method::Post, "api/backup/frees", Some(json!({ "id": id })), move |v| {
                backups::Reply::Frees(id, v["size"].as_str().unwrap_or("").to_string()).into()
            });
        } else if act.cancel_delete {
            self.backups.delete_ask = None;
        } else if let Some(id) = act.delete {
            self.busy = true;
            self.error = None;
            self.backups.delete_ask = None;
            call(&self.inbox, ctx, Method::Delete, &format!("api/backup/{id}"), None, |v| {
                backups::Reply::Done(format!("Backup deleted: {} freed.", v["size"].as_str().unwrap_or(""))).into()
            });
        } else if act.fresh_now {
            self.busy = true;
            self.error = None;
            self.backups.fresh_ask = false;
            self.backups.folder_damaged = false;
            call(&self.inbox, ctx, Method::Post, "api/backup/fresh", None, |_| {
                backups::Reply::Done("New backups were started in that folder; the next backup fills it.".into()).into()
            });
        } else if let Some((path, included)) = act.folder_switch {
            self.busy = true;
            self.error = None;
            call(&self.inbox, ctx, Method::Post, "api/backup/folder", Some(json!({ "path": path, "included": included })), move |_| {
                backups::Reply::Done(if included {
                    "That folder is now in the backups.".into()
                } else {
                    "That folder is now left out of the backups.".into()
                })
                .into()
            });
        } else if act.show_key {
            call(&self.inbox, ctx, Method::Get, "api/backup/key", None, |v| backups::Reply::Key(v["key"].as_str().unwrap_or("").to_string()).into());
        }
    }
}
