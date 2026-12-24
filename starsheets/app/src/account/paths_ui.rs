//! Settings > Folders and the folder lists of Settings > Photos: the drawing of the lists, the folder
//! picker, the inline "Add folder" card, the owner's server folders and their Share… dialog (card 348,
//! slice A3b: a pure move out of `account/mod.rs`). These stay methods on `Account`: they also use its
//! storage choice, its done and error lines and its calls. Browser only, like `account/mod.rs`; what
//! Settings remembers about folders is in `paths.rs`.

use egui::{RichText, Ui};
use serde_json::{Value as Json, json};

use super::{Account, FOLDERS_STATE, LOADING_FOLDERS, PendingAdd, Reply, SETTINGS_RECT, call, me, settings_room};
use crate::account_pure::{FolderRow, PathAnswer, list_key, settings_scroll};
use crate::files::Method;
use crate::house;

impl Account {
    /// Settings > Folders (card 139): one settings section per list, each a list card of folder
    /// rows (pencil = change folder, ✕ = take off the list after an in-row "Are you sure?"), with
    /// "+ Add folder" under it. Done messages are a bottom-left snackbar with Undo.
    pub(super) fn folders_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(paths) = self.folders.paths.clone() else {
            // Never wait forever: if no request went out (sign-in details not there yet when the tab opened), ask now.
            if !self.folders.paths_asked.get() {
                self.load_paths(ctx);
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            house::note(ui, LOADING_FOLDERS);
            return;
        };
        let username = me().map(|m| m.username).unwrap_or_default();
        let lists = [(
            "drive",
            "Drive folders",
            "These folders show in Drive's menu under My files, in this order. Remove only takes a folder off this list; it never deletes it.",
        )];
        let mut state = json!({"editor": null, "confirm": null});
        let owner = me().is_some_and(|m| m.owner);
        let sections: &[&str] = if owner { &["Your folders", "Server folders", "Storage used"] } else { &["Your folders"] };
        // The jump bar (card 118): always shown for the owner (three sections), pinned under the tabs,
        // the current section highlighted, Back to top once scrolled. As wide as the list (not the
        // scroll bar), with its own opaque background so nothing scrolls into view behind it.
        let strip_h = if owner { 44.0 } else { 0.0 };
        let current = (0..sections.len()).rev().find(|&i| self.folders.folder_tops[i] <= self.folders.folders_offset + 4.0).unwrap_or(0);
        let strip_w = (ui.available_width() - ui.spacing().scroll.allocated_width()).max(0.0);
        // Room for the strip; it is drawn after the list (below), so its background covers whatever scrolls under it.
        let strip_rect = ui.allocate_space(egui::vec2(strip_w, strip_h)).1;
        state["strip"] = json!({"shown": owner, "section": sections[current], "back_to_top": owner && self.folders.folders_offset > 1.0});
        let pending = owner && self.storage_pending();
        let bar_h = if pending { 44.0 } else { 0.0 };
        // One scroll area under the fixed title and tabs; it leaves room for the sticky Save bar.
        let room = settings_room(ctx) - strip_h - bar_h;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("settings-folders")
            .max_height(room)
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
        if let Some(y) = self.folders.folders_jump.take() {
            area = area.vertical_scroll_offset(y);
        }
        let mut tops = [0.0f32; 3];
        let mut own_bar = None;
        let out = settings_scroll(ui, area, |ui| {
            let origin = ui.min_rect().top();
            self.shared_notes_ui(ui, ctx);
            tops[0] = ui.cursor().top() - origin;
            // The owner's jump bar already names "Your folders"; a heading under it said it twice.
            if owner {
                let at = ui.cursor().left_top();
                house::target(ctx, "settings:folders:section:0", egui::Rect::from_min_size(at, egui::vec2(ui.available_width(), 1.0)));
            } else {
                let heading = house::section(ui, sections[0]);
                house::target(ctx, "settings:folders:section:0", heading.rect);
                house::gap(ui);
            }
            for (n, (kind, title, help)) in lists.into_iter().enumerate() {
                if n > 0 {
                    house::divider(ui);
                }
                let top = ui.cursor().top();
                house::settings_section(ui, title, help, |ui| {
                    self.path_list_ui(ui, ctx, kind, &paths, &username, &mut state);
                });
                let heading = egui::Rect::from_min_max(egui::pos2(ui.min_rect().left(), top), egui::pos2(ui.min_rect().right(), top + 20.0));
                house::target(ctx, &format!("settings:folders:{kind}"), heading);
            }
            if !owner {
                // Card 118: a person who cannot add server folders is told who can.
                house::gap(ui);
                let r = ui.label(RichText::new("Need a folder that isn't listed? Ask the owner of this server.").weak());
                house::target(ctx, "settings:folders:ask-owner", r.rect);
            }
            if owner {
                house::divider(ui);
                tops[1] = ui.cursor().top() - origin;
                self.server_folders_ui(ui, ctx);
                house::gap(ui);
                self.joining_ui(ui, ctx);
                house::divider(ui);
                tops[2] = ui.cursor().top() - origin;
                let heading = house::section(ui, sections[2]);
                house::target(ctx, "settings:folders:section:2", heading.rect);
                house::gap(ui);
                if self.storage.is_none() {
                    house::note(ui, "Loading…");
                }
                own_bar = self.storage_body(ui, ctx);
            }
            ui.add_space(24.0);
        });
        self.folders.folder_tops = tops;
        house::target(ctx, "settings:folders:list", out.inner_rect);
        if owner {
            // Card 118: the jump bar is always there, pinned under the tabs; opaque down to the list
            // edge so a heading scrolling up never peeks out above the list.
            let fill = ui.visuals().window_fill();
            let cover = egui::Rect::from_min_max(strip_rect.min, egui::pos2(strip_rect.max.x, out.inner_rect.top().max(strip_rect.bottom())));
            ui.painter().rect_filled(cover, 0.0, fill);
            match crate::server_folders::jump_bar(ui, strip_rect, sections, current, self.folders.folders_offset > 1.0) {
                Some(Some(i)) => self.folders.folders_jump = Some(self.folders.folder_tops[i]),
                Some(None) => self.folders.folders_jump = Some(0.0),
                None => {}
            }
        }
        self.folders.folders_offset = out.state.clamped_offset().y;
        // Sticky Save bar: while the storage choice is open and its own bar is out of view.
        let bar_seen = own_bar.is_some_and(|r| out.inner_rect.contains_rect(r));
        let mut sticky = false;
        if pending && !bar_seen {
            sticky = true;
            let r = ui.horizontal(|ui| house::actions(ui, &["Cancel", "Use this folder"]));
            house::target(ctx, "settings:folders:sticky-save", r.response.rect);
            self.storage_act(ctx, r.inner);
        } else if pending {
            ui.add_space(bar_h);
        }
        state["sticky_save"] = json!(sticky);
        state["storage_pending"] = json!(pending);
        state["scroll"] = json!(self.folders.folders_offset);
        if owner {
            self.storage_picker_ui(ctx);
        }
        // The reset's message has its own name, so its Undo never fires here (review r1 S1).
        if house::show_snackbar_in(ctx, SETTINGS_RECT.with(|c| c.get())) {
            if let Some(calls) = self.folders.server_undo.take() {
                self.server_run(ctx, calls, "Folder given back.", None);
            } else {
                self.undo_path(ctx);
            }
        }
        // Card 339: the folders snapshot is built only while a test or kit is attached.
        let snapping = crate::hookgate::on();
        if snapping {
            state["server"] = self.folders.server_folders.as_ref().map_or(Json::Null, |v| v["folders"].clone());
            state["notes"] = json!(self.shared_notes);
            state["server_undo"] = json!(self.folders.server_undo.as_ref().and_then(|c| c.first()).map(|c| &c.path));
            state["server_undo_from"] = json!(self.folders.server_undo.as_ref().map(|c| c.iter().map(|c| &c.who).collect::<Vec<_>>()));
            state["server_rows"] = json!(self.folders.server_folders.as_ref().map_or(0, |v| crate::server_folders::rows(v).len()));
            state["picker"] = self.folders.server_picker.as_ref().map_or(Json::Null, |(path, p)| {
                let order: Vec<&str> = p.order().iter().map(|&i| p.people[i].username.as_str()).collect();
                json!({"path": path, "count": p.count_line(), "search": p.search, "order": order,
                       "chosen": p.chosen.iter().map(|(u, a)| (u.clone(), a.word())).collect::<std::collections::BTreeMap<_, _>>()})
            });
        }
        self.picker_ui(ctx, &username);
        if snapping {
            if let Some(e) = &self.folders.path_editor {
                let mut editor = e.pick.snapshot();
                editor["kind"] = json!(e.kind);
                editor["editing"] = json!(e.id.is_some());
                editor["root"] = editor["place"].clone();
                state["editor"] = editor;
            }
            state["undo"] = json!(
                self.folders
                    .path_undo
                    .as_ref()
                    .map(|u| json!({"kind": u.kind, "path": u.path, "change": u.id.is_some(), "removed": u.removed.len()}))
            );
            crate::hookgate::built();
            FOLDERS_STATE.with(|s| *s.borrow_mut() = state);
        }
    }

    /// One Settings list of folders (Drive folders, Photos' "only these" and "Other folders"):
    /// rows with change/remove, "No folders yet", and "+ Add folder" (card 139, card 170).
    pub(super) fn path_list_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, kind: &'static str, paths: &Json, username: &str, state: &mut Json) {
        let entries: Vec<Json> = paths[list_key(kind)].as_array().cloned().unwrap_or_default();
        let mut shown = Vec::new();
        house::list(ui, &format!("settings:folders:{kind}:list"), |ui| {
            for entry in &entries {
                let id = entry["id"].as_str().unwrap_or_default().to_string();
                let path = entry["path"].as_str().unwrap_or_default().to_string();
                let label = entry["label"].as_str().unwrap_or_default();
                let available = entry["available"].as_bool() != Some(false);
                let row = FolderRow::new(username, &path, label, available);
                shown.push(json!({"path": path, "label": label, "available": entry["available"], "name": row.name, "detail": row.detail}));
                let t = format!("settings:folders:{kind}:row:{path}");
                if self.folders.remove_ask.as_ref().is_some_and(|(k, i)| *k == kind && *i == id) {
                    state["confirm"] = json!({"kind": kind, "path": path, "name": row.name});
                    let question = format!("Take \u{201c}{}\u{201d} off this list?", row.name);
                    let answer = ui
                        .add_enabled_ui(!self.busy, |ui| house::confirm_inline(ui, &t, &question, "Your files stay where they are.", "Remove"))
                        .inner;
                    // The old names stay for scripts: `…:remove-ok`, `…:remove-cancel`.
                    for (from, to) in [("confirm", "remove-ok"), ("cancel", "remove-cancel")] {
                        if let Some(r) = house::target_rect(ctx, &format!("{t}:{from}")) {
                            house::target(ctx, &format!("settings:folders:{kind}:{to}:{path}"), r);
                        }
                    }
                    match answer {
                        Some(true) => self.path_call(ctx, Method::Delete, format!("api/library-paths/{kind}/{id}"), None, "Folder removed.", None),
                        Some(false) => self.folders.remove_ask = None,
                        None => {}
                    }
                    continue;
                }
                let actions = [(house::Action::Edit, "Change folder"), (house::Action::Remove, "Remove from list")];
                let clicked = ui
                    .add_enabled_ui(!self.busy, |ui| {
                        house::list_row(
                            ui,
                            &t,
                            &house::Row { icon: Some("folder"), name: &row.name, detail: &row.detail, problem: !available, actions: &actions },
                        )
                    })
                    .inner;
                // Same names as before card 139, so older scripts keep working.
                for (action, name) in [("edit", "edit"), ("remove", "remove")] {
                    if let Some(r) = house::target_rect(ctx, &format!("{t}:{action}")) {
                        house::target(ctx, &format!("settings:folders:{kind}:{name}:{path}"), r);
                    }
                }
                match clicked {
                    Some(house::Action::Edit) => {
                        let (root, at) = crate::folderlist::split_root(username, &self.folders.mounts, &path);
                        self.open_picker(ctx, kind, Some(id.clone()), &root, &at);
                    }
                    Some(house::Action::Remove) => self.folders.remove_ask = Some((kind, id.clone())),
                    _ => {}
                }
            }
            if entries.is_empty() {
                house::list_empty(ui, "No folders yet");
            }
        });
        ui.add_space(house::S);
        if self.pending.as_ref().is_some_and(|p| p.kind == kind) {
            self.pending_card_ui(ui, ctx, kind);
            if let Some(p) = &self.pending {
                let (tone, text, n) = match &p.answer {
                    Some(PathAnswer::Refused(t)) => ("refused", t.clone(), 0),
                    Some(PathAnswer::Warn(t, n)) => ("warning", t.clone(), *n),
                    Some(PathAnswer::Fine) => ("fine", String::new(), 0),
                    None => ("checking", String::new(), 0),
                };
                state["card"] = json!({"list": kind, "shown": p.shown, "tone": tone, "text": text, "removes": n});
            }
            state[list_key(kind)] = json!(shown);
            return;
        }
        let add = ui.add_enabled(!self.busy && self.folders.path_editor.is_none(), house::add_button("Add folder"));
        house::target(ctx, &format!("settings:folders:{kind}:add"), add.rect);
        if add.clicked() {
            self.folders.remove_ask = None;
            self.open_picker(ctx, kind, None, "", "");
        }
        state[list_key(kind)] = json!(shown);
    }

    /// One-time notes: "The owner shared “Media” with you." with "Got it" (card 116, James answer b).
    fn shared_notes_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if self.shared_notes.is_empty() {
            return;
        }
        let names = self.shared_notes.iter().map(|n| format!("\u{201c}{n}\u{201d}")).collect::<Vec<_>>().join(", ");
        let text = format!("The owner shared {names} with you.");
        let r = house::button_row(ui, "settings:folders:notice:ok", &text, "Choose it with Add folder below, under Drive or Photos.", "Got it", true);
        if r.clicked() {
            self.shared_notes.clear();
            call(&self.inbox, ctx, Method::Delete, "api/server-folders/notice", None, |v| Reply::ServerFolders(v, None, true));
        }
        house::divider(ui);
    }

    /// Server folders (owner, card 118): one row per folder the server was given, the faces of
    /// who has it and Share… (the people picker), or Remove for a missing one (off everyone, Undo).
    fn server_folders_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        use crate::server_folders as sf;
        let help = "Folders the server was given to share (set up in the server's setup file). Share\u{2026} picks who sees each one. Taking someone off never deletes the folder.";
        let rows = self.folders.server_folders.as_ref().map(sf::rows).unwrap_or_default();
        let all = self.everyone();
        let who = |u: &str| {
            all.iter()
                .find(|a| a.0 == u)
                .map_or((u.to_string(), String::new()), |a| (if a.1.is_empty() { a.0.clone() } else { a.1.clone() }, a.2.clone()))
        };
        let act = house::settings_section(ui, "Server folders", help, |ui| sf::list_ui(ui, &rows, &who, !self.busy));
        match act {
            Some(sf::RowAct::Share(path)) => {
                if let Some(row) = rows.iter().find(|r| r.path == path) {
                    let me = me().map(|m| m.username).unwrap_or_default();
                    let has = row.people.iter().cloned().collect();
                    let picker = starbase_design::ui::people_picker::PeoplePicker::new(
                        &format!("Share \u{201c}{}\u{201d}", row.name),
                        "People you tick see this server folder under Drive folders.",
                        sf::pick_people(&all, &me),
                        has,
                    );
                    self.folders.server_picker = Some((path, picker));
                }
            }
            Some(sf::RowAct::RemoveAll(path)) => {
                if let Some(row) = rows.iter().find(|r| r.path == path) {
                    let (off, back) = sf::remove_all(row);
                    let said = if off.len() > 1 { "Folder removed from everyone." } else { "Folder removed." };
                    self.server_run(ctx, off, said, Some(back));
                }
            }
            None => {}
        }
        self.server_picker_ui(ctx);
    }

    /// The open Share… dialog; Done sends what changed.
    fn server_picker_ui(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::people_picker::Answer;
        let Some((path, picker)) = self.folders.server_picker.as_mut() else { return };
        let out = picker.show(ctx, &house::look_in(house::BLUE), "settings:folders:share");
        if let Some(r) = out.dialog {
            house::target(ctx, "settings:folders:share:dialog", r);
        }
        if let Some(r) = out.search {
            house::target(ctx, "settings:folders:share:search", r);
        }
        for (u, tick, menu) in &out.rows {
            house::target(ctx, &format!("settings:folders:share:tick:{u}"), *tick);
            house::target(ctx, &format!("settings:folders:share:access:{u}"), *menu);
        }
        for (u, word, r) in &out.options {
            house::target(ctx, &format!("settings:folders:share:option:{u}:{word}"), *r);
        }
        for (r, name) in out.buttons.iter().zip(["cancel", "done"]) {
            house::target(ctx, &format!("settings:folders:share:{name}"), *r);
        }
        match out.answer {
            Answer::Open => {}
            Answer::Cancel => self.folders.server_picker = None,
            Answer::Done => {
                let calls = crate::server_folders::share_calls(path, &picker.changes());
                self.folders.server_picker = None;
                if !calls.is_empty() {
                    self.server_run(ctx, calls, "Sharing saved.", None);
                }
            }
        }
    }

    /// The open folder picker: browse, cancel, or save the chosen folder to the list.
    pub(super) fn picker_ui(&mut self, ctx: &egui::Context, username: &str) {
        use crate::folderpick::Ask;
        let Some(editor) = self.folders.path_editor.as_mut() else { return };
        match editor.pick.show(ctx) {
            None => {}
            Some(Ask::Browse { place, at }) => Self::browse_path(&self.inbox, ctx, &place, &at),
            Some(Ask::Cancel) => self.folders.path_editor = None,
            Some(Ask::Use { place, at }) => {
                // Card 170 (frames S1, S2): the picker only chooses; back in Settings an inline
                // card shows the folder, the server's answer, and Cancel / Save.
                let (kind, id) = (editor.kind, editor.id.clone());
                let place_label = editor.pick.crumbs().first().cloned().unwrap_or_default();
                let Some(path) = crate::folderlist::join_root(username, &self.folders.mounts, &place, &at) else { return };
                let shown = std::iter::once(place_label)
                    .chain(at.split('/').filter(|p| !p.is_empty()).map(str::to_string))
                    .collect::<Vec<_>>()
                    .join(" \u{203a} ");
                self.folders.path_editor = None;
                self.folders.check_seq += 1;
                self.pending = Some(PendingAdd { kind, id, path, shown, seq: self.folders.check_seq, answer: None });
                self.send_check(ctx);
            }
        }
    }

    /// The inline "Add folder" card under list `kind` (frames S1, S2): the chosen folder, the
    /// server's answer, Cancel and Save ("Save and remove N" when smaller folders come off).
    fn pending_card_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, kind: &'static str) {
        let Some(p) = self.pending.as_ref().filter(|p| p.kind == kind) else { return };
        let t = format!("settings:folders:{kind}:card");
        let (title, shown) = (if p.id.is_some() { "Change folder" } else { "Add folder" }, p.shown.clone());
        let answer = p.answer.clone();
        let mut act = None;
        let r = house::card_outlined_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(title).small().weak());
            let path = ui.label(RichText::new(&shown).strong());
            house::target(ctx, &format!("{t}:path"), path.rect);
            let tone = match &answer {
                Some(PathAnswer::Refused(why)) => Some((starbase_design::ui::MessageTone::Problem, why.clone())),
                Some(PathAnswer::Warn(text, _)) => Some((starbase_design::ui::MessageTone::Warning, text.clone())),
                _ => None,
            };
            if let Some((tone, text)) = tone {
                ui.add_space(4.0);
                if let Some(r) = starbase_design::ui::inline_message(ui, crate::theme::look(), tone, &text) {
                    house::target(ctx, &format!("{t}:message"), r.rect);
                }
            }
            let save = match &answer {
                Some(PathAnswer::Warn(_, n)) => Some(format!("Save and remove {n}")),
                Some(PathAnswer::Fine) => Some("Save".to_string()),
                _ => None,
            };
            ui.add_space(4.0);
            let label = save.clone().unwrap_or_else(|| "Save".into());
            let look = crate::theme::look();
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 32.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = house::S;
                let s = ui.add_enabled(save.is_some() && !self.busy, starbase_design::ui::primary_button(look, &label));
                let c = ui.add(starbase_design::ui::secondary_button(look, "Cancel"));
                house::target(ctx, &format!("{t}:save"), s.rect);
                house::target(ctx, &format!("{t}:cancel"), c.rect);
                house::target(ctx, &label, s.rect);
                house::target(ctx, "Cancel", c.rect);
                act = if c.clicked() {
                    Some(0)
                } else if s.clicked() {
                    Some(1)
                } else {
                    None
                };
            });
        });
        house::target(ctx, &t, r.response.rect);
        if matches!(answer, Some(PathAnswer::Refused(_))) {
            // The mockup's tip under a refusal (frame S1).
            house::note(
                ui,
                "Other refusals use the same sentence: \u{201c}\u{2026}inside My files.\u{201d} for any folder in your own space, and \u{201c}\u{2026}inside Everyone's files.\u{201d} (owner) for another person's space.",
            );
        }
        match act {
            Some(0) => self.pending = None,
            Some(1) => self.save_pending(ctx),
            _ => {}
        }
    }
}
