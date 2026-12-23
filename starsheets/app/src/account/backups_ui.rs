//! The Backups tab of the Settings window (owner): the drawing of the tab and what each answer from the server changes (card 348,
//! slice A2b: a pure move out of `account/mod.rs`). These stay methods on `Account`: they also set its
//! done and error lines. Browser only, like `account/mod.rs`; what needs no browser is in `backups.rs`.

use egui::{Color32, RichText, Sense, vec2};
use serde_json::{Value as Json, json};

use super::{
    Account, BACKUP_DELETE_NOTE, BACKUP_FOLDERS_STATE, BACKUP_LIST_STATE, BACKUP_NOTE_STATE, BACKUPS_OFF, BACKUPS_OFF_RESTORE, CHANGED_ELSEWHERE,
    Dialog, call, call_if, call_with, me, settings_dialog, settings_room, settings_scroll,
};
use crate::account_backups::{self as backups, Reply};
use crate::account_pure::{backup_list_failed, backup_list_shown, backups_damaged_line};
use crate::files::Method;
use crate::house;
use crate::theme;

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

    pub(super) fn backups_ui(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut cancel = false;
        let mut save = false;
        let mut now = false;
        let mut restore = None;
        let (mut ask_delete, mut delete, mut cancel_delete, mut fresh_now): (Option<String>, Option<String>, bool, bool) = (None, None, false, false);
        let mut master = None;
        let mut show_key = false;
        let mut folder_switch: Option<(String, bool)> = None;
        let Some(v) = self.backups.settings.clone() else {
            settings_dialog(ctx, &mut close, |ui| {
                if self.settings_tabs(ui) {
                    return;
                }
                ui.label(RichText::new("Loading…").color(theme::text_dim()));
                self.messages(ui);
            });
            if close || starbase_design::typing::escape_pressed(ctx) {
                self.dialog = Dialog::None;
            }
            return;
        };
        let set_up = v["set_up"].as_bool().unwrap_or(false);
        let running = v["running"].as_bool().unwrap_or(false);
        // While one runs, look again every two seconds.
        let t = ctx.input(|i| i.time);
        if running {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            if t - self.backups.polled > 2.0 {
                self.backups.polled = t;
                call(&self.inbox, ctx, Method::Get, "api/backup", None, |v| backups::Reply::Settings(v).into());
            }
        }
        let (list, key) = (self.backups.list.clone(), self.backups.key.clone());
        // "Whose files" (sign-in on): your own, each other person the backups hold, everyone's.
        let mine = me().map(|m| m.username).unwrap_or_default();
        let mut whose: Vec<(String, Option<String>)> = vec![("Your own files".into(), None)];
        if self.auth && !self.backups.people.is_empty() {
            for p in &self.backups.people {
                let name = p["name"].as_str().unwrap_or("");
                if name != mine && !name.is_empty() {
                    let label = if let Some(drive) = p["drive"].as_str() {
                        format!("{drive} (shared drive)")
                    } else if p["account"].as_bool().unwrap_or(false) {
                        name.to_string()
                    } else {
                        format!("{name} (no account now)")
                    };
                    whose.push((label, Some(name.to_string())));
                }
            }
            whose.push(("Everyone's files".into(), Some(String::new())));
        }
        if self.backups.whose >= whose.len() {
            self.backups.whose = 0;
        }
        let when = |iso: &str| format!("{} UTC", iso.replace('T', " ").chars().take(16).collect::<String>());
        settings_dialog(ctx, &mut close, |ui| {
            if self.settings_tabs(ui) {
                return;
            }
            let enabled = v["enabled"].as_bool().unwrap_or(true);
            // One scroll area for the whole tab (card 205); the buttons stay below it.
            let area = egui::ScrollArea::vertical().id_salt("settings-backups").max_height(settings_room(ctx) - 56.0).auto_shrink([false, true]);
            settings_scroll(ui, area, |ui| {
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!self.busy, |ui| {
                        let (track, response) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
                        let fill = if enabled { house::house_look().accent } else { theme::text_dim() };
                        ui.painter().rect_filled(track, 12.0, fill);
                        let x = if enabled { track.right() - 12.0 } else { track.left() + 12.0 };
                        ui.painter().circle_filled(egui::pos2(x, track.center().y), 8.0, Color32::WHITE);
                        if response.has_focus() || response.hovered() {
                            ui.painter().rect_stroke(track.expand(2.0), 14.0, egui::Stroke::new(1.0, fill), egui::StrokeKind::Outside);
                        }
                        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), enabled, "Enable backups"));
                        house::target(ctx, "settings:backups-enabled", track);
                        if response.clicked() {
                            master = Some(!enabled);
                        }
                    });
                    house::text(ui, if enabled { "Backups on" } else { "Backups off" });
                });
                if !enabled {
                    house::note(ui, "Scheduled and manual backups are off.");
                }
                house::note(
                    ui,
                    "Starbase can back up files, versions, the bin and accounts daily to a folder you choose: best a disk or NAS share that isn't the one your files are on. Backups are locked with a recovery key.",
                );
                house::gap(ui);
                if set_up {
                    let last = &v["last"];
                    if running {
                        house::text(ui, "Backing up now…");
                    } else if let Some(w) = last["when"].as_str() {
                        let ok = last["ok"].as_bool().unwrap_or(false);
                        let msg = last["message"].as_str().unwrap_or("");
                        let line =
                            if ok { format!("Last backup: {} · {msg}", when(w)) } else { format!("The last backup failed ({}): {msg}", when(w)) };
                        ui.label(RichText::new(line).size(house::BODY).color(if ok { house::GREEN } else { house::ERROR }));
                    } else {
                        house::text(ui, "No backup made yet.");
                    }
                    house::gap(ui);
                }
                house::section(ui, "Backup folder");
                house::note(
                    ui,
                    "The whole path, as the server sees it (with Docker: a disk or share mounted into the container, such as /backups). Empty the first time.",
                );
                ui.add_space(house::S);
                Self::field(ui, &mut self.backups.to, "/backups", false);
                ui.add_space(house::S);
                if let Some(line) = crate::restore_words::backups_among_files_line(&v) {
                    ui.label(RichText::new(line).size(house::BODY).color(house::ERROR));
                    ui.add_space(house::S);
                }
                house::gap(ui);
                house::switch_row(ui, "settings:backup-daily", "Back up every day", "Runs once a day at the time below.", &mut self.backups.on, true);
                house::gap(ui);
                let hours: Vec<String> = (0..24).map(|h| format!("{h:02}:00")).collect();
                let labels: Vec<&str> = hours.iter().map(String::as_str).collect();
                let zone = format!("Server time ({}).", v["timezone"].as_str().unwrap_or("UTC"));
                let hour = &mut self.backups.hour;
                house::setting_row(ui, "Time of day", &zone, |ui| house::select(ui, "backup_hour", 96.0, hour, &labels, &[]));
                if !set_up || self.backups.has_old {
                    house::gap(ui);
                    house::switch_row(
                        ui,
                        "settings:backup-old",
                        "That folder has backups from before",
                        "Use my recovery key to open them.",
                        &mut self.backups.has_old,
                        true,
                    );
                    if self.backups.has_old {
                        ui.add_space(house::S);
                        Self::field(ui, &mut self.backups.old_key, "Recovery key (xxxx-xxxx-…)", false);
                    }
                }
                if let Some(folders) = v["folders"].as_array().filter(|f| !f.is_empty()) {
                    BACKUP_FOLDERS_STATE.with(|s| *s.borrow_mut() = json!(folders));
                    BACKUP_NOTE_STATE.with(|s| *s.borrow_mut() = json!({ "done": self.done, "error": self.error }));
                    house::gap(ui);
                    house::section(ui, "Extra folders");
                    house::note(
                        ui,
                        "Folders the server's administrator connected to an account. Big folders on a NAS are usually better left to the NAS's own snapshots.",
                    );
                    ui.add_space(house::S);
                    for (i, f) in folders.iter().enumerate() {
                        let path = f["path"].as_str().unwrap_or("");
                        let mut on = f["included"].as_bool().unwrap_or(true);
                        let hint = match (on, f["network"].as_bool().unwrap_or(false)) {
                            (true, _) => "Included in Starbase's backup",
                            (false, true) => "Not included: on a network share, which keeps its own snapshots",
                            (false, false) => "Not included in Starbase's backup",
                        };
                        let label = format!("{} › {}", f["account"].as_str().unwrap_or(""), f["name"].as_str().unwrap_or(""));
                        if house::switch_row(ui, &format!("backups:folder:{path}"), &label, hint, &mut on, !self.busy).changed() {
                            folder_switch = Some((path.to_string(), on));
                            if let Some(b) = &mut self.backups.settings {
                                b["folders"][i]["included"] = json!(on);
                            }
                        }
                    }
                } else {
                    BACKUP_FOLDERS_STATE.with(|s| *s.borrow_mut() = json!([]));
                }
                if set_up {
                    house::gap(ui);
                    house::section(ui, "Recovery key");
                    house::note(
                        ui,
                        "Backups can't be opened without it, and it is kept on this server: if the server is lost, so is the key. Keep a copy somewhere else (a password manager, or printed).",
                    );
                    ui.add_space(house::S);
                    match &key {
                        Some(k) => {
                            ui.horizontal(|ui| {
                            ui.label(RichText::new(k).monospace().size(house::BODY).color(theme::text()));
                            if ui.add(house::link("Copy")).clicked() {
                                starbase_design::copy_out::button(ui.ctx(), "recovery key", k);
                            }
                            if let Some(ok) = starbase_design::copy_out::answered(ui.ctx(), "recovery key") {
                                self.done = Some(if ok { "Recovery key copied." } else { starbase_design::copy_out::AGAIN }.into());
                            }
                            if ui.add(house::link("Download")).clicked() {
                                let text = format!(
                                    "Starbase backup recovery key\n\n{k}\n\nBackup folder: {}\nThe backups are a restic repository: restic or rustic can open them with this key as the password.\n",
                                    self.backups.to
                                );
                                if let Err(e) = crate::web::download_file("Starbase backup recovery key.txt", text.as_bytes()) {
                                    self.error = Some(e);
                                }
                            }
                        });
                        }
                        None => {
                            if ui.add(house::link("Show recovery key")).clicked() {
                                show_key = true;
                            }
                        }
                    }
                    house::gap(ui);
                    house::section(ui, "Backups kept");
                    house::note(
                        ui,
                        "The last 7 days, 4 weeks and 12 months. Restore copies files from then into a new folder; nothing is overwritten.",
                    );
                    ui.add_space(house::S);
                    if whose.len() > 1 {
                        ui.horizontal(|ui| {
                            house::text(ui, "Whose files");
                            let labels: Vec<&str> = whose.iter().map(|(l, _)| l.as_str()).collect();
                            house::select(ui, "backup_whose", 260.0, &mut self.backups.whose, &labels, &[0, labels.len() - 2]);
                        });
                        house::note(
                            ui,
                            "Someone else's come back beside their own folder; if they have no account here, into yours, named after them.",
                        );
                    }
                    let shown = backup_list_shown(enabled, list.as_deref());
                    let hurt = list.as_ref().map_or(0, |l| l.iter().filter(|b| b["damaged"].is_object()).count());
                    let asked = self.backups.delete_ask.as_deref().map(|i| i.chars().take(8).collect::<String>());
                    BACKUP_LIST_STATE.with(|s| {
                        *s.borrow_mut() = json!({
                            "shown": shown, "count": list.as_ref().map_or(0, Vec::len), "damaged": hurt, "deleteAsk": asked,
                            "frees": self.backups.frees.as_ref().map(|f| f.1.clone()), "folderDamaged": self.backups.folder_damaged,
                            "freshAsk": self.backups.fresh_ask,
                        })
                    });
                    if shown == "off-list" {
                        house::note(ui, BACKUPS_OFF_RESTORE);
                    }
                    match &list {
                        _ if shown == "off" => house::note(ui, BACKUPS_OFF),
                        None => house::note(ui, "Loading…"),
                        Some(l) if l.is_empty() => {
                            house::note(ui, &format!("There are no backups in {} yet.", v["to"].as_str().unwrap_or("that folder")))
                        }
                        Some(l) => {
                            if let Some(line) = backups_damaged_line(hurt) {
                                let r = ui.scope(|ui| house::note(ui, &line)).response.rect;
                                house::target(ctx, "settings:backups:damaged-line", r);
                            }
                            for b in l {
                                let id = b["id"].as_str().unwrap_or("").to_string();
                                let short = b["short"].as_str().unwrap_or("").to_string();
                                let when = format!("{} UTC", b["label"].as_str().unwrap_or("").replace('.', ":"));
                                let damaged = b["damaged"].is_object();
                                let unreadable = b["damaged"]["unreadable"] == true;
                                ui.horizontal(|ui| {
                                    house::text(ui, &when);
                                    house::note(ui, &format!("{} files · {}", b["files"].as_u64().unwrap_or(0), b["size"].as_str().unwrap_or("")));
                                    if damaged {
                                        let mark = if unreadable { "can't be restored" } else { "can't be fully restored" };
                                        let r = ui.scope(|ui| house::note(ui, mark)).response.rect;
                                        house::target(ui.ctx(), &format!("settings:backups:damaged:{short}"), r);
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let del = ui.add_enabled(!self.busy, house::link("Delete"));
                                        house::target(ui.ctx(), &format!("settings:backups:delete:{short}"), del.rect);
                                        if del.clicked() {
                                            ask_delete = Some(id.clone());
                                        }
                                        let armed = self.backups.armed.as_deref() == Some(id.as_str());
                                        let r = ui.add_enabled(!unreadable, house::link(if armed { "Click again to restore" } else { "Restore" }));
                                        house::target(ui.ctx(), &format!("settings:backups:restore:{short}"), r.rect);
                                        if r.clicked() {
                                            if armed {
                                                restore = Some(id.clone());
                                            } else {
                                                self.backups.armed = Some(id.clone());
                                            }
                                        }
                                    });
                                });
                                if self.backups.delete_ask.as_deref() == Some(id.as_str()) {
                                    let size = self.backups.frees.as_ref().filter(|(i, _)| *i == id).map(|(_, s)| s.clone());
                                    let mut safe = match size {
                                        Some(s) => format!(
                                            "Frees about {s} (files only this backup holds). Your other backups are not affected. This can't be undone."
                                        ),
                                        None => "Working out the size\u{2026} Your other backups are not affected. This can't be undone.".to_string(),
                                    };
                                    if l.len() == 1 {
                                        safe = format!("This is your only backup. {safe}");
                                    }
                                    let t = format!("settings:backups:delete-ask:{short}");
                                    let question = format!("Delete the backup from {when}?");
                                    match ui.add_enabled_ui(!self.busy, |ui| house::confirm_inline(ui, &t, &question, &safe, "Delete")).inner {
                                        Some(true) => delete = Some(id.clone()),
                                        Some(false) => cancel_delete = true,
                                        None => {}
                                    }
                                }
                            }
                            let r = ui.scope(|ui| house::note(ui, BACKUP_DELETE_NOTE)).response.rect;
                            house::target(ctx, "settings:backups:note", r);
                        }
                    }
                    if self.backups.folder_damaged {
                        if self.backups.fresh_ask {
                            let answer = ui
                                .add_enabled_ui(!self.busy, |ui| {
                                    house::confirm_inline(
                                        ui,
                                        "settings:backups:fresh-ask",
                                        "Start new backups in this folder?",
                                        "The unreadable backup files there are removed. The same recovery key opens the new backups.",
                                        "Start new backups",
                                    )
                                })
                                .inner;
                            match answer {
                                Some(true) => fresh_now = true,
                                Some(false) => self.backups.fresh_ask = false,
                                None => {}
                            }
                        } else {
                            let r = ui.add_enabled(!self.busy, house::link("Start new backups here"));
                            house::target(ctx, "settings:backups:fresh", r.rect);
                            if r.clicked() {
                                self.backups.fresh_ask = true;
                            }
                        }
                    }
                }
            });
            self.messages(ui);
            let can_run = set_up && enabled;
            let labels: &[&str] = if can_run {
                &["Close", "Back up now", "Save"]
            } else if set_up {
                &["Close", "Save"]
            } else {
                &["Cancel", "Set up backups"]
            };
            match house::actions(ui, labels) {
                Some(0) => cancel = true,
                Some(1) if can_run => now = true,
                Some(_) => save = true,
                None => {}
            }
        });
        if close || cancel || starbase_design::typing::escape_pressed(ctx) {
            self.dialog = Dialog::None;
            self.backups.key = None;
        } else if self.busy {
            // One request at a time.
        } else if let Some(enabled) = master {
            self.busy = true;
            self.error = None;
            let version = self.backups.settings.as_ref().and_then(|b| b["version"].as_str()).map(str::to_string);
            call_if(&self.inbox, ctx, Method::Post, "api/backup", Some(json!({"enabled": enabled})), version, |v| {
                backups::Reply::Enabled(v["enabled"].as_bool() == Some(true)).into()
            });
        } else if save {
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
        } else if now {
            self.busy = true;
            self.error = None;
            self.backups.polled = 0.0;
            call(&self.inbox, ctx, Method::Post, "api/backup/run", None, |_| backups::Reply::Done("Backup started.".into()).into());
        } else if let Some(id) = restore {
            self.busy = true;
            self.error = None;
            self.backups.armed = None;
            self.done = Some("Restoring…".into());
            let mut body = json!({ "id": id });
            if let Some((_, Some(w))) = whose.get(self.backups.whose) {
                body["whose"] = json!(w);
            }
            call(&self.inbox, ctx, Method::Post, "api/backup/restore", Some(body), |v| {
                backups::Reply::Done(crate::restore_words::restored_words(&v)).into()
            });
        } else if let Some(id) = ask_delete {
            self.backups.delete_ask = Some(id.clone());
            self.backups.frees = None;
            call(&self.inbox, ctx, Method::Post, "api/backup/frees", Some(json!({ "id": id })), move |v| {
                backups::Reply::Frees(id, v["size"].as_str().unwrap_or("").to_string()).into()
            });
        } else if cancel_delete {
            self.backups.delete_ask = None;
        } else if let Some(id) = delete {
            self.busy = true;
            self.error = None;
            self.backups.delete_ask = None;
            call(&self.inbox, ctx, Method::Delete, &format!("api/backup/{id}"), None, |v| {
                backups::Reply::Done(format!("Backup deleted: {} freed.", v["size"].as_str().unwrap_or(""))).into()
            });
        } else if fresh_now {
            self.busy = true;
            self.error = None;
            self.backups.fresh_ask = false;
            self.backups.folder_damaged = false;
            call(&self.inbox, ctx, Method::Post, "api/backup/fresh", None, |_| {
                backups::Reply::Done("New backups were started in that folder; the next backup fills it.".into()).into()
            });
        } else if let Some((path, included)) = folder_switch {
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
        } else if show_key {
            call(&self.inbox, ctx, Method::Get, "api/backup/key", None, |v| backups::Reply::Key(v["key"].as_str().unwrap_or("").to_string()).into());
        }
    }
}
