//! What the Backups tab of Settings shows (cards 348 and 510): drawn from what [`Backups`] holds, it says in
//! [`Act`] what the person clicked and sends nothing itself, so its tests run on the build box too.

use egui::{Color32, RichText, Sense, Ui, vec2};
use serde_json::{Value as Json, json};
use starbase_design::half_written::WindowField;

use super::Backups;
use crate::account_pure::{backup_lacks_line, backups_damaged_line, settings_scroll};
use crate::{house, theme};

/// What Settings > Backups > Backups kept shows while backups are off and none can be listed.
const BACKUPS_OFF: &str = "Backups are off.";
/// Under the backups list (card 212).
const BACKUP_DELETE_NOTE: &str =
    "To remove a backup, use Delete here, not a file browser: backups share pieces, so deleting files by hand can damage other backups.";

/// The line above the list while backups are off (restore keeps working).
const BACKUPS_OFF_RESTORE: &str = "Existing backups can still be restored.";

/// Beside "Back up now" while a change on the tab isn't saved yet.
const SAVE_FIRST: &str = "You changed something here. Press Save first, then back up.";
/// Above the folder, when Drive has nothing to tell yet.
const CUT_OFF: &str = "The last backup was cut off: the server stopped during it.";
/// Above the folder, before the first set-up.
const NOT_SET_UP: &str = "Backups are not set up yet. Check the folder below, then press Set up backups.";
const BACKING_UP: &str = "Backing up now\u{2026}";
/// While the server hasn't answered a save.
const SAVING: &str = "Saving\u{2026}";

/// What the tab needs to know from the account part.
pub(crate) struct View<'a> {
    /// A request is on its way: one at a time.
    pub(crate) busy: bool,
    /// Sign-in is on, and who is signed in.
    pub(crate) auth: bool,
    pub(crate) me: &'a str,
    pub(crate) error: Option<&'a str>,
    pub(crate) done: Option<&'a str>,
}

/// What the person clicked on the tab this frame.
#[derive(Debug, Default)]
pub(crate) struct Act {
    pub(crate) set_up: bool,
    pub(crate) now: bool,
    /// Ask again for the settings / the backups kept, after they couldn't be read.
    pub(crate) again: bool,
    pub(crate) list_again: bool,
    /// The backup to restore, whose files (None: your own, "": everyone's), and who gets them where
    /// that was asked (a username).
    pub(crate) restore: Option<(String, Option<String>, Option<String>)>,
    pub(crate) ask_delete: Option<String>,
    pub(crate) delete: Option<String>,
    pub(crate) cancel_delete: bool,
    pub(crate) fresh_now: bool,
    /// The switch at the top: backups on or off.
    pub(crate) master: Option<bool>,
    pub(crate) show_key: bool,
    /// The browser's answer to copying the recovery key / the text to download.
    pub(crate) copied: Option<bool>,
    pub(crate) download: Option<String>,
    /// An extra folder's switch: its path, and whether it is in the backups now.
    pub(crate) folder_switch: Option<(String, bool)>,
}

impl Backups {
    /// The tab under the tab row, `room` px tall. It has no Save of its own: that is the window's (card 510);
    /// only the first set-up has its button here.
    pub(crate) fn tab_ui(&mut self, ui: &mut Ui, room: f32, view: &View) -> Act {
        let ctx = &ui.ctx().clone();
        let mut act = Act::default();
        let Some(v) = self.settings.clone() else {
            match self.settings_error.as_deref() {
                Some(e) => {
                    ui.add(starbase_design::ui::copyable(RichText::new(e).size(house::NOTE).color(house::ERROR)));
                    act.again = try_again(ui);
                }
                None => {
                    ui.label(RichText::new("Loading…").color(theme::text_dim()));
                }
            }
            return act;
        };
        let set_up = v["set_up"].as_bool().unwrap_or(false);
        let running = v["running"].as_bool().unwrap_or(false);
        let (list, key) = (self.list.clone(), self.key.clone());
        // "Whose files" (sign-in on): your own, each other person the backups hold, everyone's.
        let mine = view.me;
        let mut whose: Vec<(String, Option<String>)> = vec![("Your own files".into(), None)];
        if view.auth && !self.people.is_empty() {
            for p in &self.people {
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
        if self.whose >= whose.len() {
            self.whose = 0;
        }
        let when = |iso: &str| format!("{} UTC", iso.replace('T', " ").chars().take(16).collect::<String>());
        let enabled = v["enabled"].as_bool().unwrap_or(true);
        let waiting = self.waiting();
        let error = view.error.or(self.settings_error.as_deref()).or(self.list_error.as_deref()).map(str::to_string);
        // One scroll area for the whole tab (card 205); the error or done line stays below it.
        let said = [(error.as_deref(), house::ERROR), (if self.sent.is_some() { Some(SAVING) } else { view.done }, house::green_ink())];
        let room = room - said_height(ui, &said);
        let area = egui::ScrollArea::vertical().id_salt("settings-backups").max_height(room).auto_shrink([false, true]);
        settings_scroll(ui, area, |ui| {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!view.busy, |ui| {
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
                        act.master = Some(!enabled);
                    }
                });
                house::plain_words(ui, if enabled { "Backups on" } else { "Backups off" });
            });
            if !enabled {
                house::note(ui, "Scheduled and manual backups are off.");
            }
            house::note(
                ui,
                "Starbase can back up files, versions, the bin and accounts daily to a folder you choose: best a disk or NAS share that isn't the one your files are on. Backups are locked with a recovery key.",
            );
            house::gap(ui);
            // How the last backup went, and beside it what can be done now.
            let name = if set_up { "Back up now" } else { "Set up backups" };
            let button = (enabled || !set_up).then(|| house::secondary(name));
            let width = ui.available_width() - button.as_ref().map_or(0.0, |b| b.width(ui) + house::L);
            let last = &v["last"];
            let warning = warning(&v);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    if let Some(words) = &warning {
                        starbase_design::ui::notice_strip(ui, theme::look(), crate::icons::icon("warning"), words);
                        // Drive's words have the day in them.
                        let good = v["last_ok"].as_str().filter(|_| v["notice"].is_null());
                        if let Some(day) = good.and_then(crate::home::backup_notice::day_of) {
                            ui.add_space(house::S);
                            house::note(ui, &format!("Last good backup: {day}"));
                        }
                        if running {
                            ui.add_space(house::S);
                            house::text(ui, BACKING_UP);
                        }
                    } else if !set_up {
                        house::text(ui, NOT_SET_UP);
                    } else if running {
                        house::text(ui, BACKING_UP);
                    } else if let Some(w) = last["when"].as_str() {
                        let ok = last["ok"].as_bool().unwrap_or(false);
                        let msg = last["message"].as_str().unwrap_or("");
                        let line =
                            if ok { format!("Last backup: {} · {msg}", when(w)) } else { format!("The last backup failed ({}): {msg}", when(w)) };
                        ui.add(starbase_design::ui::copyable(RichText::new(line).size(house::BODY).color(if ok {
                            house::green_ink()
                        } else {
                            house::ERROR
                        })));
                    } else {
                        house::text(ui, "No backup made yet.");
                    }
                });
                if let Some(button) = button {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Never a backup to the old folder without a word: changes are saved first.
                        let free = !view.busy && (!set_up || (!running && !waiting));
                        let r = ui.add_enabled(free, button);
                        house::target(ctx, name, r.rect);
                        (act.now, act.set_up) = (set_up && r.clicked(), !set_up && r.clicked());
                    });
                }
            });
            if set_up && enabled && waiting {
                let r = ui.scope(|ui| house::note(ui, SAVE_FIRST)).response.rect;
                house::target(ctx, "settings:backups:save-first", r);
            }
            house::gap(ui);
            house::section(ui, "Backup folder");
            house::note(
                ui,
                "The whole path, as the server sees it (with Docker: a disk or share mounted into the container, such as /backups). Empty the first time.",
            );
            ui.add_space(house::S);
            house::text_box(ui, "/backups", &mut WindowField(&mut self.to), "/backups");
            ui.add_space(house::S);
            let lines = [crate::restore_words::backups_among_files_line(&v), crate::restore_words::wont_last_line(&v)];
            for line in lines.into_iter().flatten() {
                ui.add(starbase_design::ui::copyable(RichText::new(line).size(house::BODY).color(house::ERROR)));
                ui.add_space(house::S);
            }
            house::gap(ui);
            house::switch_row(ui, "settings:backup-daily", "Back up every day", "Runs once a day at the time below.", &mut self.on, true);
            house::gap(ui);
            let hours: Vec<String> = (0..24).map(|h| format!("{h:02}:00")).collect();
            let labels: Vec<&str> = hours.iter().map(String::as_str).collect();
            let zone = format!("Server time ({}).", v["timezone"].as_str().unwrap_or("UTC"));
            let hour = &mut self.hour;
            house::setting_row(ui, "Time of day", &zone, |ui| house::select(ui, "backup_hour", 96.0, hour, &labels, &[]));
            if !set_up || self.has_old {
                house::gap(ui);
                house::switch_row(
                    ui,
                    "settings:backup-old",
                    "That folder has backups from before",
                    "Use my recovery key to open them.",
                    &mut self.has_old,
                    true,
                );
                if self.has_old {
                    ui.add_space(house::S);
                    house::text_box(ui, "Recovery key (xxxx-xxxx-…)", &mut WindowField(&mut self.old_key), "Recovery key (xxxx-xxxx-…)");
                }
            }
            if let Some(folders) = v["folders"].as_array().filter(|f| !f.is_empty()) {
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
                    if house::switch_row(ui, &format!("backups:folder:{path}"), &label, hint, &mut on, !view.busy).changed() {
                        act.folder_switch = Some((path.to_string(), on));
                        if let Some(b) = &mut self.settings {
                            b["folders"][i]["included"] = json!(on);
                        }
                    }
                }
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
                            ui.add(starbase_design::ui::copyable(RichText::new(k).monospace().size(house::BODY).color(theme::text())));
                            if ui.add(house::link("Copy")).clicked() {
                                starbase_design::copy_out::button(ui.ctx(), "recovery key", k);
                            }
                            act.copied = starbase_design::copy_out::answered(ui.ctx(), "recovery key");
                            if ui.add(house::link("Download")).clicked() {
                                let text = format!(
                                    "Starbase backup recovery key\n\n{k}\n\nBackup folder: {}\nThe backups are a restic repository: restic or rustic can open them with this key as the password.\n",
                                    v["to"].as_str().unwrap_or("")
                                );
                                act.download = Some(text);
                            }
                        });
                    }
                    None => {
                        if ui.add(house::link("Show recovery key")).clicked() {
                            act.show_key = true;
                        }
                    }
                }
                house::gap(ui);
                house::section(ui, "Backups kept");
                house::note(ui, "The last 7 days, 4 weeks and 12 months. Restore copies files from then into a new folder; nothing is overwritten.");
                ui.add_space(house::S);
                if whose.len() > 1 {
                    ui.horizontal(|ui| {
                        house::plain_words(ui, "Whose files");
                        let labels: Vec<&str> = whose.iter().map(|(l, _)| l.as_str()).collect();
                        house::select(ui, "backup_whose", 260.0, &mut self.whose, &labels, &[0, labels.len() - 2]);
                    });
                    house::note(ui, "Someone else's come back beside their own folder, or into yours, named after them. Starbase says which.");
                }
                let shown = self.list_shown(enabled);
                let hurt = list.as_ref().map_or(0, |l| l.iter().filter(|b| b["damaged"].is_object()).count());
                if shown == "off-list" {
                    house::note(ui, BACKUPS_OFF_RESTORE);
                }
                match &list {
                    _ if shown == "off" => house::note(ui, BACKUPS_OFF),
                    // The error is said below; a damaged folder has its own way out under it.
                    None if shown == "failed" => act.list_again = !self.folder_damaged && try_again(ui),
                    None => house::note(ui, "Loading…"),
                    Some(l) if l.is_empty() => {
                        house::note(ui, &format!("There are no backups in {} yet.", v["to"].as_str().unwrap_or("that folder")))
                    }
                    Some(l) => {
                        if let Some(line) = backups_damaged_line(hurt) {
                            let r = ui.scope(|ui| house::note(ui, &line)).response.rect;
                            house::target(ctx, "settings:backups:damaged-line", r);
                        }
                        let picked = whose.get(self.whose).and_then(|(_, w)| w.clone());
                        for b in l {
                            let id = b["id"].as_str().unwrap_or("").to_string();
                            let short = b["short"].as_str().unwrap_or("").to_string();
                            let when = format!("{} UTC", b["label"].as_str().unwrap_or("").replace('.', ":"));
                            let damaged = b["damaged"].is_object();
                            let unreadable = b["damaged"]["unreadable"] == true;
                            let armed = self.armed.as_deref() == Some(id.as_str());
                            // An account made after this backup: who gets the files is chosen first.
                            let choose = |w: &&str| b["choose"].as_array().is_some_and(|names| names.iter().any(|n| n.as_str() == Some(*w)));
                            let asks = picked.as_deref().filter(choose);
                            let given = self.give.as_ref().filter(|(i, w, _)| *i == id && Some(w.as_str()) == asks).map(|g| g.2);
                            let waits = armed && asks.is_some() && given.is_none();
                            ui.horizontal(|ui| {
                                house::text(ui, &when);
                                house::note(ui, &format!("{} files · {}", b["files"].as_u64().unwrap_or(0), b["size"].as_str().unwrap_or("")));
                                if damaged {
                                    let mark = if unreadable { "can't be restored" } else { "can't be fully restored" };
                                    let r = ui.scope(|ui| house::note(ui, mark)).response.rect;
                                    house::target(ui.ctx(), &format!("settings:backups:damaged:{short}"), r);
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let del = ui.add_enabled(!view.busy, house::link("Delete"));
                                    house::target(ui.ctx(), &format!("settings:backups:delete:{short}"), del.rect);
                                    if del.clicked() {
                                        act.ask_delete = Some(id.clone());
                                        self.armed = None;
                                    }
                                    let words = if armed && !waits { "Click again to restore" } else { "Restore" };
                                    let r = ui.add_enabled(!unreadable && !waits, house::link(words));
                                    house::target(ui.ctx(), &format!("settings:backups:restore:{short}"), r.rect);
                                    if r.clicked() {
                                        if armed {
                                            let give = asks.zip(given).map(|(them, n)| if n == 0 { them.to_string() } else { mine.to_string() });
                                            act.restore = Some((id.clone(), picked.clone(), give));
                                        } else {
                                            self.armed = Some(id.clone());
                                            self.give = None;
                                            // One open question at a time.
                                            self.delete_ask = None;
                                            self.ask_height = 0.0;
                                        }
                                    }
                                });
                            });
                            if let Some(line) = backup_lacks_line(&b["damaged"]) {
                                house::note(ui, &line);
                            }
                            if armed && let Some(w) = asks {
                                let t = format!("settings:backups:give:{short}");
                                let mut to = given.unwrap_or(usize::MAX);
                                let r = ui.scope(|ui| {
                                    house::note(ui, &format!("The account {w} was made after this backup. Give the files to:"));
                                    house::radio_row(ui, &format!("{t}:them"), &mut to, 0, w, "");
                                    house::radio_row(ui, &format!("{t}:me"), &mut to, 1, "Me", "");
                                    house::note(ui, "If that is somebody else, choose Me.");
                                });
                                house::target(ui.ctx(), &t, r.response.rect);
                                if to != usize::MAX {
                                    self.give = Some((id.clone(), w.to_string(), to));
                                }
                                self.show_whole(ui, &t);
                            }
                            if self.delete_ask.as_deref() == Some(id.as_str()) {
                                let size = self.frees.as_ref().filter(|(i, _)| *i == id).map(|(_, s)| s.clone());
                                let mut safe = match size {
                                    Some(s) => format!(
                                        "About {s} (files only this backup holds) becomes free in a later clean-up, usually about a week from now. Your other backups are not affected. This can't be undone."
                                    ),
                                    None => "Working out the size\u{2026} Your other backups are not affected. This can't be undone.".to_string(),
                                };
                                if l.len() == 1 {
                                    safe = format!("This is your only backup. {safe}");
                                }
                                let t = format!("settings:backups:delete-ask:{short}");
                                let question = format!("Delete the backup from {when}?");
                                match ui.add_enabled_ui(!view.busy, |ui| house::confirm_inline(ui, &t, &question, &safe, "Delete")).inner {
                                    Some(true) => act.delete = Some(id.clone()),
                                    Some(false) => act.cancel_delete = true,
                                    None => {}
                                }
                                self.show_whole(ui, &t);
                            }
                        }
                        let r = ui.scope(|ui| house::note(ui, BACKUP_DELETE_NOTE)).response.rect;
                        house::target(ctx, "settings:backups:note", r);
                    }
                }
                if self.folder_damaged {
                    if self.fresh_ask {
                        let answer = ui
                            .add_enabled_ui(!view.busy && !waiting, |ui| {
                                house::confirm_inline(
                                    ui,
                                    "settings:backups:fresh-ask",
                                    "Start new backups in this folder?",
                                    "The unreadable backup files there are removed. The same recovery key opens the new backups.",
                                    "Start new backups",
                                )
                            })
                            .inner;
                        self.show_whole(ui, "settings:backups:fresh-ask");
                        match answer {
                            Some(true) => act.fresh_now = true,
                            Some(false) => self.fresh_ask = false,
                            None => {}
                        }
                    } else {
                        // It empties the saved folder, which is not the one shown while a change waits.
                        let r = ui.add_enabled(!view.busy && !waiting, house::link("Start new backups here"));
                        house::target(ctx, "settings:backups:fresh", r.rect);
                        if r.clicked() {
                            self.fresh_ask = true;
                            self.ask_height = 0.0;
                        }
                    }
                }
            }
        });
        for (line, colour) in said {
            if let Some(line) = line {
                ui.add(starbase_design::ui::copyable(RichText::new(line).size(house::NOTE).color(colour)));
            }
        }
        act
    }

    /// Scrolls the question just drawn as `target` into view when it opens, or grows with its words.
    fn show_whole(&mut self, ui: &Ui, target: &str) {
        if let Some(r) = house::target_rect(ui.ctx(), target)
            && (r.height() - self.ask_height).abs() > 0.5
        {
            self.ask_height = r.height();
            ui.scroll_to_rect(r, None);
        }
    }

    /// What "Backups kept" shows, for the test hook (`account.backupList`).
    pub(crate) fn hook_state(&self) -> Json {
        let enabled = self.settings.as_ref().is_none_or(|v| v["enabled"].as_bool().unwrap_or(true));
        json!({
            "shown": self.list_shown(enabled), "waiting": self.waiting(), "count": self.list.as_ref().map_or(0, Vec::len),
            "damaged": self.list.as_ref().map_or(0, |l| l.iter().filter(|b| b["damaged"].is_object()).count()),
            "deleteAsk": self.delete_ask.as_deref().map(|i| i.chars().take(8).collect::<String>()),
            "frees": self.frees.as_ref().map(|f| f.1.clone()), "folderDamaged": self.folder_damaged, "freshAsk": self.fresh_ask,
        })
    }
}

/// The room the lines under the scroll area take, so a long error is never cut off.
fn said_height(ui: &Ui, said: &[(Option<&str>, Color32)]) -> f32 {
    let font = egui::FontId::proportional(house::NOTE);
    let tall = |l: &str| ui.painter().layout(l.to_string(), font.clone(), Color32::WHITE, ui.available_width()).size().y;
    said.iter().filter_map(|(l, _)| *l).map(|l| tall(l) + ui.spacing().item_spacing.y).sum()
}

/// What Drive says when backups have stopped, or that the last one was cut off, until the next one runs.
fn warning(settings: &Json) -> Option<String> {
    let cut = settings["cut_off"] == true && settings["running"] != true;
    crate::home::backup_notice::sentence(settings).or_else(|| cut.then(|| CUT_OFF.to_string()))
}

/// "Try again", where something couldn't be read.
fn try_again(ui: &mut Ui) -> bool {
    let r = ui.add(house::link("Try again"));
    house::target(ui.ctx(), "settings:backups:again", r.rect);
    r.clicked()
}

#[cfg(test)]
#[path = "backups_tab_tests.rs"]
mod tests;
