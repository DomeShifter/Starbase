//! The Backups tab of the Settings window (owner): the drawing of the tab and what each answer from the server changes (card 348,
//! slice A2b: a pure move out of `account/mod.rs`). These stay methods on `Account`: they also set its
//! done and error lines. Browser only, like `account/mod.rs`; what needs no browser is in `backups.rs`.

use serde_json::{Value as Json, json};

use super::{
    Account, BACKUP_FOLDERS_STATE, BACKUP_LIST_STATE, BACKUP_NOTE_STATE, CHANGED_ELSEWHERE, Dialog, SETTINGS_SAVE, call, call_if, call_timed,
    call_with, me, settings_dialog,
};
use crate::account_backups::{self as backups, Act, Reply, View, run_unanswered, saved_words};
use crate::files::Method;
use crate::house;

/// How long an answer may take: a question about the settings, and one that opens the backup folder
/// (on a NAS that sleeps, that takes a while). A save has no limit: the server may still be at it, so
/// a second one must not go out.
const READ_MS: i32 = 30_000;
const LIST_MS: i32 = 120_000;

impl From<Reply> for super::Reply {
    fn from(r: Reply) -> Self {
        super::Reply::Backups(r)
    }
}

impl Account {
    /// One answer for the Backups tab arrived (each arm is what `logic` did before the move).
    pub(super) fn take_backups_reply(&mut self, ctx: &egui::Context, r: Reply) {
        match r {
            Reply::Settings(asked, v) => {
                let Some(took) = self.backups.take_answer(asked, v) else { return };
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
                self.backups.changed_here();
                self.ask_backup_settings(ctx);
                self.done = Some(if enabled { "Backups enabled." } else { "Backups turned off." }.into());
            }
            Reply::List(l) => self.backups.list = Some(l),
            Reply::Frees(id, size) => self.backups.frees = Some((id, size)),
            Reply::SettingsFailed(e) => self.backups.settings_error = Some(e),
            Reply::Saved(result) => {
                self.backups.saved();
                let (words, stays) = saved_words(result.as_deref());
                self.error = None;
                let others = self.draft.waiting().len() + starbase_design::settings_catalogue::with_state(ctx, |s| s.unsaved());
                if self.dialog == Dialog::Settings && self.backups.closes(stays, others) {
                    self.settings_ended(ctx, false);
                }
                if self.dialog == Dialog::Settings {
                    self.done = Some(words.into());
                } else {
                    house::toast(ctx, words);
                }
                self.ask_backup_settings(ctx);
                self.ask_backup_list(ctx);
            }
            Reply::SaveFailed(e) => {
                self.backups.sent = None;
                // Closed meanwhile: it is still said.
                if self.dialog == Dialog::Settings {
                    self.error = Some(e);
                } else {
                    house::toast(ctx, &e);
                }
                self.ask_backup_settings(ctx);
            }
            Reply::ListFailed(e) => self.backups.list_failed(e),
            Reply::PeopleFailed(e) => self.backups.people_failed(e),
            Reply::People(p) => self.backups.people = p,
            Reply::Key(k) => self.backups.key = Some(k),
            Reply::Restoring(n, v) => match self.backups.restore_over(n, &v) {
                Some(Ok(())) => self.take_backups_reply(ctx, Reply::Done(crate::restore_words::ENDED_UNHEARD.into())),
                Some(Err(e)) => {
                    self.done = None;
                    self.error = Some(e);
                    self.ask_backup_settings(ctx);
                }
                None => {
                    if let Some(words) = self.backups.restore_said(n, &v) {
                        self.done = Some(words);
                    }
                }
            },
            // Shown once it is known that the restore doesn't go on.
            Reply::RestoreFailed(e) => self.backups.restore_failed(e),
            Reply::Restored(msg) => {
                self.backups.restoring = None;
                self.take_backups_reply(ctx, Reply::Done(msg));
            }
            Reply::Done(msg) => {
                self.backups.changed_here();
                self.done = Some(msg);
                self.error = None;
                self.ask_backup_settings(ctx);
                self.ask_backup_list(ctx);
            }
        }
    }

    /// Asks for the backups kept (and, for the owner, whose folders are in them). While backups are
    /// off a failure is quiet: the panel just says they're off (card 211).
    fn ask_backup_list(&mut self, ctx: &egui::Context) {
        self.backups.list_asked();
        call_timed(
            &self.inbox,
            ctx,
            Method::Get,
            "api/backup/list",
            None,
            None,
            Some(LIST_MS),
            |v| Reply::List(v.as_array().cloned().unwrap_or_default()).into(),
            |e| Reply::ListFailed(e).into(),
        );
        if self.auth {
            call_timed(
                &self.inbox,
                ctx,
                Method::Get,
                "api/backup/people",
                None,
                None,
                Some(LIST_MS),
                |v| Reply::People(v.as_array().cloned().unwrap_or_default()).into(),
                |e| Reply::PeopleFailed(e).into(),
            );
        }
    }

    /// Asks for the backup settings and how the last backup went.
    pub(super) fn ask_backup_settings(&self, ctx: &egui::Context) {
        let asked = self.backups.changes;
        let (then, failed) = (move |v| Reply::Settings(asked, v).into(), |e| Reply::SettingsFailed(e).into());
        call_timed(&self.inbox, ctx, Method::Get, "api/backup", None, None, Some(READ_MS), then, failed);
    }

    /// Sends what the window's Save or "Set up backups" has (`Backups::window_save`, `first_set_up`).
    pub(super) fn send_backup_settings(&mut self, ctx: &egui::Context, body: Json) {
        self.busy = true;
        let version = self.backups.settings.as_ref().and_then(|b| b["version"].as_str()).map(str::to_string);
        let (then, failed) = (|v: Json| Reply::Saved(v["result"].as_str().map(str::to_string)).into(), |e| Reply::SaveFailed(e).into());
        call_with(&self.inbox, ctx, Method::Post, "api/backup", Some(body), version, then, failed);
    }

    pub(super) fn backups_ui(&mut self, ctx: &egui::Context) {
        // While one runs, look again every two seconds.
        if self.backups.settings.as_ref().is_some_and(|v| v["running"].as_bool().unwrap_or(false)) {
            let t = ctx.input(|i| i.time);
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            if t - self.backups.polled > 2.0 {
                self.backups.polled = t;
                self.ask_backup_settings(ctx);
            }
        }
        if self.backups.restoring.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            if let Some(n) = self.backups.restore_to_ask(ctx.input(|i| i.time)) {
                // No answer isn't "there is none": the next one says it.
                let (then, failed) = (move |v| Reply::Restoring(n, v).into(), move |_| Reply::Restoring(n, json!({})).into());
                call_timed(&self.inbox, ctx, Method::Get, "api/backup/restoring", None, None, Some(READ_MS), then, failed);
            }
        }
        let mut close = false;
        let busy = self.busy || self.backups.sent.is_some();
        self.note_waiting();
        let act = settings_dialog(ctx, &mut close, self.can_save(), |ui| {
            if self.settings_tabs(ui) {
                return Act::default();
            }
            let me = me().map(|m| m.username).unwrap_or_default();
            let view = View { busy, auth: self.auth, me: &me, error: self.error.as_deref(), done: self.done.as_deref() };
            self.backups.tab_ui(ui, ui.available_height(), &view)
        });
        if let Some(v) = &self.backups.settings {
            let folders = v["folders"].as_array().cloned().unwrap_or_default();
            BACKUP_FOLDERS_STATE.with(|s| *s.borrow_mut() = json!(folders));
            BACKUP_NOTE_STATE.with(|s| *s.borrow_mut() = json!({ "done": self.done, "error": self.error.as_ref().or(self.backups.settings_error.as_ref()).or(self.backups.list_error.as_ref()) }));
            if v["set_up"].as_bool().unwrap_or(false) {
                BACKUP_LIST_STATE.with(|s| *s.borrow_mut() = self.backups.hook_state());
            }
        }
        if let Some(ok) = act.copied {
            self.done = Some(if ok { "Recovery key copied." } else { starbase_design::copy_out::AGAIN }.into());
        }
        if let Some(text) = &act.download
            && let Err(e) = crate::web::download_file("Starbase backup recovery key.txt", text.as_bytes())
        {
            self.error = Some(e);
        }
        let save = SETTINGS_SAVE.with(|c| c.replace(false));
        if act.again {
            self.backups.settings_error = None;
            self.ask_backup_settings(ctx);
        }
        if act.list_again {
            self.ask_backup_list(ctx);
        }
        if close || starbase_design::typing::escape_pressed(ctx) {
            self.settings_ended(ctx, save);
        } else if busy {
            // One request at a time.
        } else if let Some(enabled) = act.master {
            self.busy = true;
            self.error = None;
            let version = self.backups.settings.as_ref().and_then(|b| b["version"].as_str()).map(str::to_string);
            call_if(&self.inbox, ctx, Method::Post, "api/backup", Some(json!({"enabled": enabled})), version, |v| {
                backups::Reply::Enabled(v["enabled"].as_bool() == Some(true)).into()
            });
        } else if act.set_up {
            if let Some(body) = self.backups.first_set_up() {
                self.error = None;
                self.done = None;
                self.send_backup_settings(ctx, body);
            }
        } else if act.now {
            self.busy = true;
            self.error = None;
            self.backups.polled = 0.0;
            let then = |_| Reply::Done("Backup started.".into()).into();
            let failed = |e: String| match run_unanswered(e == crate::files::TIMED_OUT, e) {
                (words, false) => Reply::Done(words).into(),
                (e, true) => super::Reply::Error(e),
            };
            call_timed(&self.inbox, ctx, Method::Post, "api/backup/run", None, None, Some(READ_MS), then, failed);
        } else if let Some((id, whose, give)) = act.restore {
            self.busy = true;
            self.error = None;
            self.backups.armed = None;
            self.backups.give = None;
            self.done = Some("Restoring…".into());
            self.backups.restore_starts(ctx.input(|i| i.time));
            let mut body = json!({ "id": id });
            if let Some(w) = whose {
                body["whose"] = json!(w);
            }
            if let Some(name) = give {
                body["give"] = json!(name);
            }
            let (then, failed) = (|v: Json| Reply::Restored(crate::restore_words::restored_words(&v)).into(), |e| Reply::RestoreFailed(e).into());
            call_with(&self.inbox, ctx, Method::Post, "api/backup/restore", Some(body), None, then, failed);
        } else if let Some(id) = act.ask_delete {
            self.backups.delete_ask = Some(id.clone());
            self.backups.frees = None;
            self.backups.ask_height = 0.0;
            call(&self.inbox, ctx, Method::Post, "api/backup/frees", Some(json!({ "id": id })), move |v| {
                backups::Reply::Frees(id, v["size"].as_str().unwrap_or("").to_string()).into()
            });
        } else if act.cancel_delete {
            self.backups.delete_ask = None;
        } else if let Some(id) = act.delete {
            self.busy = true;
            self.error = None;
            self.backups.delete_ask = None;
            call(&self.inbox, ctx, Method::Delete, &format!("api/backup/{id}"), None, |_| {
                backups::Reply::Done("Backup deleted. Its space becomes free in a later clean-up, usually about a week from now.".into()).into()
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
