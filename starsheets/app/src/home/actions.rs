//! What can be done to files and folders on the home screen: the right-click menus, folder colours,
//! deleting, copying and moving (with "Move to" and the warning before giving something away), Details.

use super::*;
use starbase_clipboard::PasteRoute;

impl Home {
    /// Stars (`on`) or unstars files and folders: the card menu and the folder tree's menu (card 229).
    pub(super) fn star(&self, ctx: &egui::Context, targets: &[Item], on: bool) {
        for t in targets {
            let url = match t {
                Item::File(id) => format!("api/files/{id}/star"),
                Item::Folder(p) => format!("api/folders/star?path={}", enc(p)),
            };
            call(&self.store, &self.inbox, ctx, Method::Post, url, Some(format!("{{\"on\":{on}}}").into_bytes()), refresh_after);
        }
    }

    /// Photos' folder-tree row menu (card 229): Star / Remove star and Rename, the same rows
    /// and calls as Drive's folder menu; Rename edits the name in the row itself.
    pub(super) fn photo_tree_menu(&mut self, ui: &mut Ui, id: &str) {
        let root = self.photos.ftree.node(id).is_none_or(|n| n.parent.is_none() && n.kind == crate::foldertree::Kind::MyFiles);
        let path = id.strip_prefix("e:").unwrap_or(id).to_string();
        if root || path.is_empty() {
            ui.close();
            return;
        }
        house::menu(ui, 240.0);
        // Each row's rect, for the test hook (as in the card menu).
        let mut rects = Vec::new();
        let mut row = |ui: &mut Ui, icon: &str, label: &str, keys: &str, enabled: bool| {
            let top = ui.cursor().top();
            let clicked = house::menu_row(ui, Some(icon), label, keys, enabled);
            rects.push((label.to_string(), egui::Rect::from_x_y_ranges(ui.min_rect().x_range(), top..=top + 32.0)));
            clicked
        };
        let starred = self.folder(&path).is_some_and(|f| f.starred);
        if self.accounts && row(ui, if starred { "star_fill" } else { "star" }, if starred { "Remove star" } else { "Star" }, "", true) {
            self.star(ui.ctx(), &[Item::Folder(path.clone())], !starred);
            ui.close();
        }
        let can_edit = all_editable([self.role_of(&Item::Folder(path.clone()))].into_iter());
        let space = self.accounts && !path.contains('/');
        if row(ui, "edit", "Rename", "F2", can_edit && !space) {
            self.photos.ftree.renaming = Some((id.to_string(), name_of(&path).to_string(), true));
            ui.close();
        }
        self.menu_rects = rects;
    }

    pub(super) fn item_menu(&mut self, ui: &mut Ui, item: &Item) {
        house::menu(ui, 280.0);
        let targets = if self.selected.contains(item) { self.selected.clone() } else { vec![item.clone()] };
        let single = targets.len() == 1;
        // Every chosen item must allow changes, not just the one right-clicked.
        let can_edit = all_editable(targets.iter().map(|t| self.role_of(t)));
        let is_space = matches!(item, Item::Folder(f) if !f.contains('/') && self.accounts);
        // Each row's rect, for the test hook: tests click the row the app drew, never a guess.
        let rects = std::cell::RefCell::new(Vec::new());
        let row = |ui: &mut Ui, icon: &str, label: &str, keys: &str, enabled: bool| {
            let top = ui.cursor().top();
            let clicked = house::menu_row(ui, Some(icon), label, keys, enabled);
            let r = egui::Rect::from_x_y_ranges(ui.min_rect().x_range(), top..=top + 32.0);
            rects.borrow_mut().push((label.to_string(), r));
            clicked
        };
        if row(ui, "", "Open", "Enter", single) {
            self.activate(ui.ctx(), item);
            ui.close();
        }
        if let Item::File(id) = item
            && self.file(id).is_some_and(|f| super::items::opens_as(&f.name) != super::items::Opens::Editor)
            && row(ui, "visibility", "Preview", "", single)
        {
            let id = id.clone();
            self.preview(ui.ctx(), &id);
            ui.close();
        }
        // Music rows: only on a sound file's own menu (never on a folder or other file), so Drive shows no music anywhere else.
        let file_song = matches!(item, Item::File(id) if self.file(id).is_some_and(|f| super::items::file_kind(&f.name) == "audio"));
        if file_song {
            let files: Vec<Item> = targets.iter().filter(|t| matches!(t, Item::File(_))).cloned().collect();
            let songs = self.songs_of(&files);
            house::menu_sep(ui);
            if row(ui, "play_arrow", "Play", "", true) {
                self.play_songs(ui.ctx(), songs.clone());
                ui.close();
            }
            if let Item::File(id) = item
                && single
                && row(ui, "music_note", "Play folder", "", true)
            {
                self.play_music(ui.ctx(), id);
                ui.close();
            }
            if row(ui, "", "Play next", "", true) {
                self.queue_songs(ui.ctx(), songs.clone(), true);
                ui.close();
            }
            if row(ui, "", "Add to queue", "", true) {
                self.queue_songs(ui.ctx(), songs, false);
                ui.close();
            }
        }
        house::menu_sep(ui);
        // One Share rule (starbase_design::share_rule, James 2026-11-30): editors and owners
        // share; viewers and commenters see it greyed, with the note on hover and on click/tap.
        let may_share = drive_share_allowed(self.role_of(item));
        let share_row = self.accounts && row(ui, "person_add", "Share…", "", single && !is_space && may_share);
        if self.accounts && single && !is_space && !may_share {
            let r = rects.borrow().last().map(|(_, r)| *r);
            if let Some(r) = r
                && starbase_design::share_rule::note(ui, r, ui.scope_id().with("drive_share_note"))
            {
                house::target(ui.ctx(), "share:note", r);
            }
        }
        if share_row {
            let (folder, key) = match item {
                Item::Folder(p) => (true, p.clone()),
                Item::File(id) => (false, id.clone()),
            };
            #[cfg(target_arch = "wasm32")]
            crate::share::share_item(ui.ctx(), folder, &key, &self.label_of(item));
            #[cfg(not(target_arch = "wasm32"))]
            let _ = (folder, key);
            ui.close();
        }
        let starred = match item {
            Item::Folder(f) => self.folder(f).is_some_and(|f| f.starred),
            Item::File(id) => self.file(id).is_some_and(|f| f.starred),
        };
        if self.accounts && row(ui, if starred { "star_fill" } else { "star" }, if starred { "Remove star" } else { "Star" }, "", true) {
            self.star(ui.ctx(), &targets, !starred);
            ui.close();
        }
        if let Item::Folder(path) = item
            && self.accounts
        {
            self.colour_menu(ui, path, &targets);
        }
        if row(ui, "edit", "Rename", "F2", single && can_edit && !is_space) {
            self.start_rename(item);
            ui.close();
        }
        if let Item::File(id) = item
            && row(ui, "content_copy", "Make a copy", "", single)
        {
            call(&self.store, &self.inbox, ui.ctx(), Method::Post, format!("api/files/{id}/copy"), None, refresh_after);
            ui.close();
        }
        // One file downloads as itself; several items, or a folder, as one .zip.
        if row(ui, "download", "Download", "", !is_space || !single) {
            self.download_items(ui.ctx(), &targets);
            ui.close();
        }
        if row(ui, "info", "Details", "", single) {
            self.show_details(ui.ctx(), item.clone());
            ui.close();
        }
        if let Item::File(_) = item
            && row(ui, "history", "Version history", "", single)
        {
            self.show_details(ui.ctx(), item.clone());
            self.details_tab = 2;
            ui.close();
        }
        house::menu_sep(ui);
        if row(ui, "content_copy", "Copy", "Ctrl+C", !is_space) {
            self.set_clipboard(targets.clone(), false);
            ui.close();
        }
        if row(ui, "drive_file_move", "Move to…", "", can_edit && !is_space) {
            self.open_move_to(ui.ctx(), item, targets.clone(), true);
            ui.close();
        }
        if row(ui, "content_copy", "Copy to…", "", !is_space) {
            self.open_move_to(ui.ctx(), item, targets.clone(), false);
            ui.close();
        }
        if row(ui, "content_cut", "Cut", "Ctrl+X", can_edit && !is_space) {
            self.set_clipboard(targets.clone(), true);
            ui.close();
        }
        if let Item::Folder(f) = item
            && row(ui, "content_paste", "Paste into folder", "Ctrl+V", self.clipboard.is_some() && single && can_edit)
        {
            self.paste_into(ui.ctx(), f.clone());
            ui.close();
        }
        house::menu_sep(ui);
        if row(ui, "delete", "Move to bin", "Delete", can_edit && !is_space) {
            self.delete(ui.ctx(), targets);
            ui.close();
        }
        if !can_edit {
            // Why Rename, Move and Move to bin are greyed out.
            // Indented like the row labels, with a little air under the last row.
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(17.0);
                house::note(ui, VIEW_ONLY);
            });
        }
        self.menu_rects = rects.into_inner();
    }

    /// Folder colour ▸ : the house's folder colours as swatches (name on hover), and No colour.
    /// Personal: only you see the colours you pick.
    pub(super) fn colour_menu(&mut self, ui: &mut Ui, path: &str, targets: &[Item]) {
        let current = self.folder(path).and_then(|f| f.colour);
        let text = RichText::new("Folder colour").size(house::BODY).color(theme::text());
        let b = match crate::icons::icon("palette") {
            Some(img) => egui::Button::image_and_text(img.fit_to_exact_size(vec2(20.0, 20.0)), text),
            None => egui::Button::new(text),
        };
        let b = b.min_size(vec2(ui.available_width(), 32.0)).right_text(egui::containers::menu::SubMenuButton::arrow_atom(Some(theme::text_dim())));
        let mut pick: Option<Option<Color32>> = None;
        egui::containers::menu::SubMenuButton::from_button(b).ui(ui, |ui| {
            house::menu(ui, 7.0 * 32.0 + 2.0 * f32::from(house::MENU_INSET));
            house::menu_inset(ui, |ui| {
                house::note(ui, "Only you see the colours you pick.");
                ui.add_space(house::S);
                for chunk in house::FOLDER_COLOURS.chunks(7) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (name, c) in chunk {
                            let (r, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                            let p = ui.painter();
                            p.circle_filled(r.center(), 11.0, *c);
                            if current == Some(*c) {
                                p.circle_stroke(r.center(), 14.0, Stroke::new(2.0, theme::text()));
                            } else if resp.hovered() {
                                p.circle_stroke(r.center(), 14.0, Stroke::new(2.0, theme::DIVIDER));
                            }
                            if resp.on_hover_text(*name).clicked() {
                                pick = Some(Some(*c));
                            }
                        }
                    });
                }
                ui.add_space(house::S);
            });
            if house::menu_row(ui, Some(""), "No colour", "", current.is_some()) {
                pick = Some(None);
            }
        });
        if let Some(choice) = pick {
            let colour = choice.map(house::hex).unwrap_or_default();
            for t in targets {
                if let Item::Folder(p) = t {
                    call(
                        &self.store,
                        &self.inbox,
                        ui.ctx(),
                        Method::Post,
                        format!("api/folders/colour?path={}", enc(p)),
                        Some(format!("{{\"colour\":\"{colour}\"}}").into_bytes()),
                        refresh_after,
                    );
                }
            }
            ui.close();
        }
    }

    /// Moves items to the bin; Ctrl+Z or the note's Undo puts them back (undo.rs). Something of
    /// someone else's goes to their bin, which only they can restore from: no Undo for that.
    pub(super) fn delete(&mut self, ctx: &egui::Context, items: Vec<Item>) {
        let label = bin_note(items.len(), "items", "bin");
        self.delete_saying(ctx, items, label);
    }

    /// [`Self::delete`] with the caller's words for the note (Photos: "12 pictures moved to the Bin").
    pub(super) fn delete_saying(&mut self, ctx: &egui::Context, items: Vec<Item>, label: String) {
        let group = self.undo.start(label, items.len(), true);
        let mine = if self.accounts { self.space.clone() } else { String::new() };
        for item in items {
            let (url, original) = match &item {
                Item::File(id) => (format!("api/files/{id}"), self.file(id).map(|f| join(&f.folder, &f.name)).unwrap_or_default()),
                Item::Folder(p) => (format!("api/folders?path={}", enc(p)), p.clone()),
            };
            let mine = mine.clone();
            call_any(&self.store, &self.inbox, ctx, Method::Delete, url, None, move |r| {
                Reply::Did(
                    group,
                    r.map(|b| {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        // Pictures Photos lists from subfolders or albums aren't in the Drive's list: the server says where it was.
                        let original = if original.is_empty() { v["original"].as_str().unwrap_or("").to_string() } else { original };
                        let bin = v["bin"].as_str().filter(|_| v["space"].as_str() == Some(mine.as_str()) && !original.is_empty())?;
                        Some(undo::Step::Binned { bin: bin.to_string(), original })
                    })
                    .map_err(|e| e.1),
                )
            });
        }
        self.selected.clear();
    }

    /// Starbase's own Copy/Cut; a short text also goes on the computer's clipboard, so a picture
    /// copied there earlier is not what Ctrl+V pastes next.
    pub(super) fn set_clipboard(&mut self, items: Vec<Item>, cut: bool) {
        let n = items.len();
        self.store.clip_mark(&format!("Starbase: {n} item{} {}", if n == 1 { "" } else { "s" }, if cut { "cut" } else { "copied" }));
        self.clipboard = Some((items, cut));
    }

    /// Paste in a Photos folder. Ctrl+V (`key`): the pictures in its paste event (a screenshot,
    /// "Copy image" elsewhere) when there are any, else Starbase's own Copy. The menu: Starbase's own
    /// Copy when there is one (no permission question), else the computer's clipboard (https only).
    fn photo_paste(&mut self, ctx: &egui::Context, key: bool) {
        if self.photo_folder().is_none() {
            self.photo_paste_log = Some("no folder".into());
            return;
        }
        self.photo_paste_menu = !key;
        if key {
            // The Ctrl+V the "Press Ctrl+V now" card waited for (its paste carries no text, so
            // the card's own check doesn't see it).
            starbase_clipboard::close_prompt();
            self.photo_paste_log = Some("computer clipboard (Ctrl+V)".into());
            return self.photos.paste_os_pictures(ctx, &self.store, true);
        }
        match photo_menu_route(self.clipboard.is_some(), self.store.can_read_clipboard(), false) {
            PasteRoute::Own(_) => self.photo_paste_own(ctx, "mine"),
            PasteRoute::Read => {
                self.photo_paste_log = Some("computer clipboard (menu)".into());
                self.photos.paste_os_pictures(ctx, &self.store, false);
            }
            PasteRoute::Prompt => {
                self.photo_paste_log = Some("prompt".into());
                starbase_clipboard::show_prompt();
            }
        }
    }

    /// No picture came from the computer's clipboard (`status`, see `store::Pasted`): paste
    /// Starbase's own Copy into the open Photos folder, or say why nothing was pasted.
    fn photo_paste_own(&mut self, ctx: &egui::Context, status: &str) {
        let Some(folder) = self.photo_folder() else { return };
        let Some((items, cut)) = self.clipboard.clone() else {
            // A menu Paste whose read the browser refused: the card, then Ctrl+V (Paste standard).
            if self.photo_paste_menu && photo_menu_route(false, true, status == "denied") == PasteRoute::Prompt {
                self.photo_paste_log = Some(format!("prompt ({status})"));
                starbase_clipboard::show_prompt();
                return;
            }
            let why = paste_message(status);
            self.photo_paste_log = Some(format!("nothing ({status})"));
            self.photos.say(ctx, why.into(), None);
            return;
        };
        self.photo_paste_log = Some(format!("{} {} -> {folder}", if cut { "move" } else { "copy" }, items.len()));
        if cut {
            return self.paste_into(ctx, folder);
        }
        for item in items {
            let url = match &item {
                Item::File(id) => format!("api/files/{id}/copy?folder={}", enc(&folder)),
                Item::Folder(p) => format!("api/folders/copy?path={}&to={}", enc(p), enc(&folder)),
            };
            call(&self.store, &self.inbox, ctx, Method::Post, url, None, |_| Reply::PhotosPasted);
        }
    }

    pub(super) fn paste_into(&mut self, ctx: &egui::Context, folder: String) {
        if let Some((items, cut)) = self.clipboard.clone() {
            if cut {
                self.clipboard = None;
            }
            self.send_to(ctx, items, folder, cut);
        }
    }

    /// Copies or moves items into a folder; a move into someone else's folder asks first.
    pub(super) fn send_to(&mut self, ctx: &egui::Context, items: Vec<Item>, folder: String, cut: bool) {
        let items: Vec<Item> = items.into_iter().filter(|i| !matches!(i, Item::Folder(p) if under(&folder, p))).collect();
        if items.is_empty() {
            return;
        }
        if cut && self.accounts {
            let to_owner = space_of(&folder).to_string();
            let owner_of = |i: &Item| match i {
                Item::File(id) => self.file(id).map(|f| f.owner.clone()).unwrap_or_default(),
                Item::Folder(p) => space_of(p).to_string(),
            };
            if items.iter().any(|i| owner_of(i) != to_owner) {
                self.pending_move = Some(PendingMove { items, to: folder, owner: to_owner });
                return;
            }
        }
        self.really_send(ctx, items, &folder, cut);
    }

    pub(super) fn really_send(&mut self, ctx: &egui::Context, items: Vec<Item>, folder: &str, cut: bool) {
        if cut {
            return self.move_items(ctx, items, folder);
        }
        for item in items {
            let url = match (&item, cut) {
                (Item::File(id), true) => format!("api/files/{id}/move?folder={}", enc(folder)),
                (Item::File(id), false) => format!("api/files/{id}/copy?folder={}", enc(folder)),
                (Item::Folder(p), true) => format!("api/folders/move?path={}&to={}", enc(p), enc(folder)),
                (Item::Folder(p), false) => format!("api/folders/copy?path={}&to={}", enc(p), enc(folder)),
            };
            call(&self.store, &self.inbox, ctx, Method::Post, url, None, refresh_after);
        }
    }

    /// Moves items into `folder` as one action that Ctrl+Z or the note's Undo can undo (undo.rs).
    fn move_items(&mut self, ctx: &egui::Context, items: Vec<Item>, folder: &str) {
        let place = self.folder_label(folder);
        let label = if items.len() == 1 { format!("Moved to {place}") } else { format!("{} items moved to {place}", items.len()) };
        let group = self.undo.start(label, items.len(), true);
        for item in items {
            let to = folder.to_string();
            let (url, then): (String, undo::Then) = match item {
                Item::File(id) => {
                    let was = self.file(&id).map(|f| join(&f.folder, &f.name)).unwrap_or_default();
                    let url = format!("api/files/{id}/move?folder={}", enc(folder));
                    (
                        url,
                        Box::new(move |v: &Json| {
                            let now = join(&to, v["name"].as_str()?);
                            let id = v["id"].as_str().map_or(id, str::to_string);
                            (!was.is_empty() && now != was).then_some(undo::Step::File { id, was, now })
                        }),
                    )
                }
                Item::Folder(p) => {
                    let url = format!("api/folders/move?path={}&to={}", enc(&p), enc(folder));
                    (
                        url,
                        Box::new(move |v: &Json| {
                            let now = v["path"].as_str()?.to_string();
                            let id = v["id"].as_str().unwrap_or_default().to_string();
                            (now != p).then_some(undo::Step::Folder { id, was: p, now })
                        }),
                    )
                }
            };
            call_any(&self.store, &self.inbox, ctx, Method::Post, url, None, move |r| {
                Reply::Did(group, r.map(|b| then(&serde_json::from_slice(&b).unwrap_or_default())).map_err(|e| e.1))
            });
        }
    }

    /// Opens the shared folder picker (card #71) for Move to… (`cut`) or Copy to…, looking at
    /// the folder `item` is in now.
    fn open_move_to(&mut self, ctx: &egui::Context, item: &Item, items: Vec<Item>, cut: bool) {
        use crate::folderpick::{FolderPick, Place};
        let here = match item {
            Item::File(id) => self.file(id).map(|f| f.folder.clone()).unwrap_or_default(),
            Item::Folder(p) => parent_of(p).to_string(),
        };
        let places: Vec<Place> = self.move_places().into_iter().map(|(id, label)| Place { id, label }).collect();
        // Start in the place holding `here` (the longest one it is under), at `here` inside it.
        let (place, at) = places
            .iter()
            .filter(|p| p.id.is_empty() || under(&here, &p.id))
            .max_by_key(|p| p.id.len())
            .map(|p| (p.id.clone(), here.strip_prefix(&p.id).unwrap_or("").trim_start_matches('/').to_string()))
            .unwrap_or_default();
        let label = if items.len() == 1 {
            match &items[0] {
                Item::Folder(f) => format!("\u{201c}{}\u{201d}", name_of(f)),
                Item::File(id) => format!("\u{201c}{}\u{201d}", self.file(id).map_or("", |f| f.name.as_str())),
            }
        } else {
            format!("{} items", items.len())
        };
        let (title, verb, prefix) =
            if cut { (format!("Move {label}"), "Move to", "drive:move") } else { (format!("Copy {label}"), "Copy to", "drive:copy") };
        let mut pick = FolderPick::new(&title, verb, prefix, places, &place, &at);
        let current = here.clone();
        let now_in = pick.crumbs().join(" \u{203a} ");
        let mut mv = MoveTo { items, cut, pick: FolderPick::new("", "", "", Vec::new(), "", ""), now_in, current, search: String::new() };
        let ask = pick.browse();
        self.answer_move_browse(&mut pick, &mv, ask);
        mv.pick = pick;
        self.move_to = Some(mv);
        ctx.request_repaint();
    }

    /// The top places of Move to… / Copy to…: (folder path, label). Your files, folders shared
    /// with you that you can edit, and for the server's owner everyone's.
    fn move_places(&self) -> Vec<(String, String)> {
        let mut tops: Vec<(String, String)> = self.mine_root().map(|root| (root.to_string(), "My files".into())).into_iter().collect();
        for t in &self.shared_folders {
            if self.folder(t).is_some_and(|f| may_edit(&f.role)) {
                tops.push((t.clone(), format!("{} (shared by {})", name_of(t), self.person(space_of(t)))));
            }
        }
        if self.accounts && self.admin {
            for f in self.folders.iter().filter(|f| !f.path.contains('/') && f.path != self.space && !f.path.is_empty()) {
                tops.push((f.path.clone(), format!("{}'s files", self.person(&f.path))));
            }
        }
        tops
    }

    /// The folder an item is in now (from Drive's latest list).
    fn parent_now(&self, item: &Item) -> Option<String> {
        match item {
            Item::File(id) => self.file(id).map(|f| f.folder.clone()),
            Item::Folder(p) => Some(parent_of(p).to_string()),
        }
    }

    /// Answers the picker's "what's inside" from the folders Drive already has loaded.
    fn answer_move_browse(&self, pick: &mut crate::folderpick::FolderPick, mv: &MoveTo, ask: crate::folderpick::Ask) {
        let crate::folderpick::Ask::Browse { place, at } = ask else { return };
        let full = join_path(&place, &at);
        let moving: Vec<&str> = mv.items.iter().filter_map(|i| if let Item::Folder(p) = i { Some(p.as_str()) } else { None }).collect();
        let (folders, mut here) = move_folders(&self.folders, &full, &moving, mv.cut, |p| self.drive_path(p));
        // Moving into the folder the items are in now does nothing: Move here is off there.
        // Their parent is read from Drive's list now, not from when the picker opened.
        if mv.cut && here.is_none() && !mv.items.is_empty() && mv.items.iter().all(|i| self.parent_now(i).as_deref() == Some(full.as_str())) {
            here = Some("Already in this folder".into());
        }
        pick.set_folders(&place, &at, folders);
        pick.block_here(&place, &at, here);
    }

    /// The open Move to… / Copy to… picker.
    pub(super) fn move_to_ui(&mut self, ctx: &egui::Context) {
        use crate::folderpick::{Ask, FolderPick};
        let Some(mut mv) = self.move_to.take() else { return };
        let mut pick = std::mem::replace(&mut mv.pick, FolderPick::new("", "", "", Vec::new(), "", ""));
        let now_in = std::mem::take(&mut mv.now_in);
        let current = mv.current.clone();
        let mut search = std::mem::take(&mut mv.search);
        let asked = pick.show_move(ctx, &now_in, &current, &mut search, false);
        (mv.now_in, mv.search) = (now_in, search);
        match asked {
            Some(ask @ Ask::Browse { .. }) => {
                self.answer_move_browse(&mut pick, &mv, ask);
                ctx.request_repaint();
            }
            Some(Ask::Cancel) => return,
            Some(Ask::Use { place, at }) => return self.send_to(ctx, mv.items, join_path(&place, &at), mv.cut),
            None => {}
        }
        mv.pick = pick;
        self.move_to = Some(mv);
    }

    /// What Photos asked for (its menu and selection bar): stars, the bin (with Undo), Details.
    pub(super) fn photo_outs(&mut self, ctx: &egui::Context) {
        for o in std::mem::take(&mut self.photos.out) {
            match o {
                photos::Out::Star(ids) => {
                    // Like Google Photos: any not yet a favourite → all become one; else all stop.
                    // Photos' own listing first: pictures in subfolders/albums aren't in `self.files`.
                    let on = photos::stars_on(&ids, &self.photos.pics, |id| self.file(id).map(|f| f.starred));
                    self.photos.set_starred(&ids, on);
                    self.undo.record("Favourite".into(), ids.iter().map(|id| undo::Step::Star { id: id.clone(), on }).collect());
                    for id in &ids {
                        call(
                            &self.store,
                            &self.inbox,
                            ctx,
                            Method::Post,
                            format!("api/files/{id}/star"),
                            Some(format!("{{\"on\":{on}}}").into_bytes()),
                            refresh_after,
                        );
                    }
                    let n = ids.len();
                    let what = if n == 1 { "1 picture".to_string() } else { format!("{n} pictures") };
                    let text = if on { format!("{what} added to Starred") } else { format!("{what} taken out of Starred") };
                    self.photos.say_undo(ctx, text);
                }
                photos::Out::Did(label, steps) => self.undo.record(label, steps),
                photos::Out::Undo => self.undo(ctx),
                photos::Out::Folder(path, all) => self.photo_filter_folder(ctx, &path, all),
                photos::Out::Delete(ids, n) => self.delete_saying(ctx, ids.into_iter().map(Item::File).collect(), bin_note(n, "pictures", "the Bin")),
                photos::Out::Info(id) => self.show_details(ctx, Item::File(id)),
                photos::Out::Copy(ids) => self.set_clipboard(ids.into_iter().map(Item::File).collect(), false),
                photos::Out::NewFolder => {
                    if let Some(folder) = self.photo_folder() {
                        let url = format!("api/folders?path={}&name=New%20folder", enc(&folder));
                        call(&self.store, &self.inbox, ctx, Method::Post, url, None, |b| {
                            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                            Reply::NewFolder(v["path"].as_str().unwrap_or("").to_string())
                        });
                    }
                }
                photos::Out::Paste(key) => self.photo_paste(ctx, key),
                photos::Out::PasteOwn(status) => self.photo_paste_own(ctx, &status),
            }
        }
    }

    pub(super) fn show_details(&mut self, ctx: &egui::Context, item: Item) {
        self.details = Some((item.clone(), None));
        self.details_tab = 0;
        self.activity = None;
        self.versions = None;
        self.version_st = Some(history::new_state());
        // Everyone who can see the file sees its versions (card 151); the server says who may restore.
        if let Item::File(id) = &item {
            reload_history(&self.store, &self.inbox, ctx, id, None);
        }
        if let (Item::File(id), true) = (&item, self.accounts) {
            let id = id.clone();
            call(&self.store, &self.inbox, ctx, Method::Get, format!("api/files/{id}/activity"), None, move |b| {
                Reply::Activity(id, serde_json::from_slice(&b).unwrap_or_default())
            });
        }
        if self.accounts && !matches!(&item, Item::Folder(p) if !p.contains('/')) {
            let url = match &item {
                Item::File(id) => format!("api/files/{id}/sharing"),
                Item::Folder(p) => format!("api/folders/sharing?path={}", enc(p)),
            };
            call(&self.store, &self.inbox, ctx, Method::Get, url, None, move |b| Reply::Access(item, serde_json::from_slice(&b).unwrap_or_default()));
        }
    }

    /// A click in Details › Versions: download an earlier version, restore it (a new version;
    /// the list is asked for again), or put a picked file over this one as its newest version.
    fn version_act(&mut self, ctx: &egui::Context, id: &str, act: history::Act) {
        let name = self.label_of(&Item::File(id.to_string()));
        match act {
            history::Act::Download(v) => {
                call(&self.store, &self.inbox, ctx, Method::Get, format!("api/files/{id}/versions/{}", enc(&v)), None, move |b| {
                    Reply::Download(name, b)
                });
            }
            history::Act::Restore(v) => {
                let (store, inbox, ctx2, id2) = (self.store.clone(), self.inbox.clone(), ctx.clone(), id.to_string());
                call(&self.store, &self.inbox, ctx, Method::Post, format!("api/files/{id}/versions/{}/restore", enc(&v)), None, move |_| {
                    reload_history(&store, &inbox, &ctx2, &id2, None);
                    refresh_after(Vec::new())
                });
            }
            history::Act::Name(v, n) => {
                let (store, inbox, ctx2, id2) = (self.store.clone(), self.inbox.clone(), ctx.clone(), id.to_string());
                let url = format!("api/files/{id}/versions/{}/name?name={}", enc(&v), enc(&n));
                call(&self.store, &self.inbox, ctx, Method::Post, url, None, move |_| {
                    reload_history(&store, &inbox, &ctx2, &id2, None);
                    refresh_after(Vec::new())
                });
            }
            history::Act::LoadMore(last) => reload_history(&self.store, &self.inbox, ctx, id, Some(&last)),
            history::Act::Retry => {
                self.versions = None;
                reload_history(&self.store, &self.inbox, ctx, id, None);
            }
            history::Act::Upload => {
                let (store, inbox, ctx2, id2) = (self.store.clone(), self.inbox.clone(), ctx.clone(), id.to_string());
                self.store.pick_files(Box::new(move |_, bytes| {
                    let (s, i, c, d) = (store.clone(), inbox.clone(), ctx2.clone(), id2.clone());
                    // Uploading a new version is a deliberate replace: `*` says so to the server.
                    call_any_if(&store, &inbox, &ctx2, Method::Put, format!("api/files/{id2}"), Some(bytes), Some("*".into()), move |r| match r {
                        Ok(_) => {
                            reload_history(&s, &i, &c, &d, None);
                            refresh_after(Vec::new())
                        }
                        Err((_, e)) => Reply::Error(e),
                    });
                }));
            }
        }
    }

    /// Where a path is, in words: "My files › Budgets", "Ada's files › Team".
    pub(super) fn place(&self, folder: &str) -> String {
        let top = space_of(folder);
        let mut parts = vec![if !self.accounts || top == self.space { "My files".into() } else { format!("{}'s files", self.person(top)) }];
        parts.extend(folder.split('/').skip(usize::from(self.accounts)).filter(|p| !p.is_empty()).map(str::to_string));
        parts.join(" › ")
    }

    /// Details: what it is, where, whose, how big, when it changed and by whom, who can open it.
    pub(super) fn details_ui(&mut self, ctx: &egui::Context) {
        let Some((item, access)) = self.details.clone() else { return };
        let mut rows: Vec<(&str, String)> = Vec::new();
        let title;
        match &item {
            Item::File(id) => {
                let Some(f) = self.file(id).cloned() else {
                    self.details = None;
                    return;
                };
                title = f.name.clone();
                let ext = f.name.rsplit_once('.').map_or("xlsx".to_string(), |(_, e)| e.to_lowercase());
                rows.push(("Type", format!("Spreadsheet (.{ext})")));
                rows.push(("Location", self.place(&f.folder)));
                if self.accounts {
                    rows.push(("Owner", if f.owner == self.space { "You".into() } else { self.person(&f.owner) }));
                }
                rows.push(("Size", size_text(f.size)));
                let by = if f.changed_by.is_empty() {
                    String::new()
                } else if f.changed_by == self.space {
                    " by you".into()
                } else {
                    format!(" by {}", self.person(&f.changed_by))
                };
                rows.push(("Modified", format!("{}{by}", ago(f.modified))));
                if let Some(t) = f.opened {
                    rows.push(("Opened by you", ago(t)));
                }
                if self.accounts {
                    rows.push((
                        "Your access",
                        match starbase_design::Role::of_item(&f.role) {
                            starbase_design::Role::Owner => "Owner",
                            starbase_design::Role::Editor => "Can edit",
                            starbase_design::Role::Commenter => "Can comment",
                            starbase_design::Role::Viewer => "Can view",
                        }
                        .into(),
                    ));
                }
            }
            Item::Folder(p) => {
                let Some(f) = self.folder(p).cloned() else {
                    self.details = None;
                    return;
                };
                title = self.folder_label(p);
                rows.push(("Type", "Folder".into()));
                if p.contains('/') || !self.accounts {
                    rows.push(("Location", self.place(parent_of(p))));
                }
                if self.accounts {
                    rows.push(("Owner", if f.owner == self.space { "You".into() } else { self.person(&f.owner) }));
                }
                let files = self.files.iter().filter(|x| under(&x.folder, p)).count();
                let folders = self.folders.iter().filter(|x| x.path != *p && under(&x.path, p)).count();
                let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
                rows.push(("Contains", format!("{}, {}", plural(files, "spreadsheet"), plural(folders, "folder"))));
                let (newest, size) = self.folder_stats(p);
                rows.push(("Size", size_text(size)));
                if newest > 0 {
                    rows.push(("Last change inside", ago(newest)));
                }
                if let Some(c) = f.colour {
                    let name = house::FOLDER_COLOURS.iter().find(|(_, x)| *x == c).map_or("", |(n, _)| *n);
                    rows.push(("Colour (only you see it)", name.to_string()));
                }
            }
        }
        // Who has access: the owner, the people it's shared with, and the link setting.
        let mut access_lines: Vec<String> = Vec::new();
        if let Some(a) = &access {
            for person in a["people"].as_array().into_iter().flatten() {
                let role = match starbase_design::Role::or_viewer(person["role"].as_str()) {
                    starbase_design::Role::Owner => "owner",
                    starbase_design::Role::Editor => "can edit",
                    starbase_design::Role::Commenter => "can comment",
                    starbase_design::Role::Viewer => "can view",
                };
                access_lines.push(format!("{} ({role})", person["name"].as_str().unwrap_or("")));
            }
            match a["link"].as_str().unwrap_or("none") {
                "view" => access_lines.push("Anyone signed in with the link can view".into()),
                "comment" => access_lines.push("Anyone signed in with the link can comment".into()),
                "edit" => access_lines.push("Anyone signed in with the link can edit".into()),
                _ => {}
            }
        }
        let mut close = false;
        let mut done = false;
        let mut share = false;
        let mut version_act = None;
        house::dialog(ctx, "home_details", 480.0, &title, Some(&mut close), |ui| {
            let is_file = matches!(&item, Item::File(_));
            if is_file && self.accounts {
                let at = ui.cursor().min;
                house::tabs(ui, &mut self.details_tab, &["Details", "Activity", "Versions"]);
                for (i, l) in ["Details", "Activity", "Versions"].iter().enumerate() {
                    let c = egui::pos2(at.x + 44.0 + 88.0 * i as f32, at.y + 16.0);
                    house::target(ui.ctx(), &format!("details tab {l}"), egui::Rect::from_center_size(c, vec2(80.0, 28.0)));
                }
            }
            if self.details_tab == 2 && is_file {
                let list = self.versions.as_ref().map(|(_, j)| j);
                let st = self.version_st.get_or_insert_with(history::new_state);
                version_act = history::ui(ui, list, st);
            } else if self.details_tab == 1 && is_file {
                let list = self.activity.as_ref().map(|(_, j)| j);
                activity::ui(ui, list);
            } else {
                egui::Grid::new("home_details_grid").num_columns(2).spacing(vec2(house::L, house::S)).show(ui, |ui| {
                    for (k, v) in &rows {
                        ui.label(RichText::new(*k).size(house::BODY).color(theme::text_dim()));
                        ui.label(RichText::new(v).size(house::BODY).color(theme::text()));
                        ui.end_row();
                    }
                    if self.accounts && !matches!(&item, Item::Folder(p) if !p.contains('/')) {
                        ui.label(RichText::new("Who has access").size(house::BODY).color(theme::text_dim()));
                        ui.vertical(|ui| {
                            if access.is_none() {
                                ui.label(RichText::new("Loading…").size(house::BODY).color(theme::text_dim()));
                            }
                            for l in &access_lines {
                                ui.label(RichText::new(l).size(house::BODY).color(theme::text()));
                            }
                        });
                        ui.end_row();
                    }
                });
            }
            // One Share rule: shown to everyone who can open the item, greyed with the note for
            // viewers and commenters (share_rule, James 2026-11-30). Top-level spaces have none.
            let shown = self.accounts && !matches!(&item, Item::Folder(p) if !p.contains('/'));
            match details_footer(ui, shown, drive_share_allowed(self.role_of(&item))) {
                Footer::Share => share = true,
                Footer::Close => done = true,
                Footer::None => {}
            }
        });
        if let (Some(act), Item::File(id)) = (version_act, &item) {
            self.version_act(ctx, id, act);
        }
        if share {
            let (folder, key) = match &item {
                Item::Folder(p) => (true, p.clone()),
                Item::File(id) => (false, id.clone()),
            };
            #[cfg(target_arch = "wasm32")]
            crate::share::share_item(ctx, folder, &key, &title);
            #[cfg(not(target_arch = "wasm32"))]
            let _ = (folder, key, title);
            self.details = None;
        } else if close || done || starbase_design::typing::escape_pressed(ctx) {
            self.details = None;
        }
    }

    pub(super) fn pending_move_ui(&mut self, ctx: &egui::Context) {
        let Some(pm) = &self.pending_move else { return };
        let who = self.person(&pm.owner);
        let what = if pm.items.len() == 1 { format!("\u{201c}{}\u{201d}", self.label_of(&pm.items[0])) } else { format!("{} items", pm.items.len()) };
        let text = if who == "me" {
            format!("Move {what} into your own folder? You'll own it, and the people it was shared with through its old folder lose access.")
        } else {
            format!("Move {what} into {who}'s folder? {who} will own it and decide who else can open it.")
        };
        let mut close = false;
        let mut choice = None;
        house::dialog(ctx, "home_move_ask", 420.0, "Change who owns it?", Some(&mut close), |ui| {
            house::text(ui, &text);
            choice = house::actions_in(ui, &["Cancel", "Move"], ACCENT);
        });
        if close || choice == Some(0) {
            self.pending_move = None;
        } else if choice == Some(1)
            && let Some(pm) = self.pending_move.take()
        {
            self.really_send(ctx, pm.items, &pm.to, true);
        }
    }
}

/// "a" + "b/c" → "a/b/c" (either may be empty).
fn join_path(place: &str, at: &str) -> String {
    match (place.is_empty(), at.is_empty()) {
        (true, _) => at.to_string(),
        (_, true) => place.to_string(),
        _ => format!("{place}/{at}"),
    }
}

/// The folders inside `full` for the Move to… / Copy to… picker, and why `full` itself can't be
/// used (if it can't). A folder you can only view, or one being moved/copied (or inside it), is
/// greyed out with the reason; you can still go inside it.
fn move_folders(
    folders: &[FolderRow],
    full: &str,
    moving: &[&str],
    cut: bool,
    shown: impl Fn(&str) -> bool,
) -> (Vec<crate::folderpick::Folder>, Option<String>) {
    let why = |path: &str| {
        let role = folders.iter().find(|f| f.path == path).map_or("owner", |f| f.role.as_str());
        if !may_edit(role) {
            Some("You can only view this folder".to_string())
        } else if moving.iter().any(|m| under(path, m)) {
            Some(format!("You can't {} a folder into itself", if cut { "move" } else { "copy" }))
        } else {
            None
        }
    };
    let mut kids: Vec<crate::folderpick::Folder> = folders
        .iter()
        .filter(|f| !full.is_empty() || !f.path.is_empty())
        .filter(|f| f.path != full && parent_of(&f.path) == full && shown(&f.path))
        .map(|f| crate::folderpick::Folder {
            name: name_of(&f.path).to_string(),
            note: if f.shared { "shared".into() } else { String::new() },
            inside: folders.iter().any(|g| parent_of(&g.path) == f.path && g.path != f.path),
            blocked: why(&f.path),
        })
        .collect();
    kids.sort_by_key(|f| f.name.to_lowercase());
    (kids, why(full))
}

/// Asks again for a file's version list (after a restore or a new version), or with `before`
/// for the next page of older ones (appended). A failed request answers `{"error": …}`.
fn reload_history(store: &Backend, inbox: &Rc<RefCell<Vec<Reply>>>, ctx: &egui::Context, id: &str, before: Option<&str>) {
    let id = id.to_string();
    let more = before.is_some();
    let url = match before {
        Some(v) => format!("api/files/{id}/history?before={}&limit=100", enc(v)),
        None => format!("api/files/{id}/history"),
    };
    call_any_if(store, inbox, ctx, Method::Get, url, None, None, move |r| {
        let mut j: Json = match r {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| serde_json::json!({ "error": "bad answer" })),
            Err((_, e)) => serde_json::json!({ "error": e }),
        };
        if more {
            j["append"] = Json::Bool(true);
        }
        Reply::Versions(id, j)
    });
}

/// What a Photos folder's menu Paste does, by the shared Paste standard: Starbase's own Copy
/// (`own`), else read the computer's clipboard (https), else the "Press Ctrl+V now" card.
pub(super) fn photo_menu_route(own: bool, can_read: bool, read_failed: bool) -> PasteRoute {
    starbase_clipboard::decide(own.then_some("Starbase copy"), can_read, read_failed)
}

/// What Photos says when a Paste found nothing to paste (`status` from `store::Pasted`).
pub(super) fn paste_message(status: &str) -> &'static str {
    match status {
        "denied" => "The browser did not let Starbase read the clipboard. Allow clipboard access for this site, or press Ctrl+V.",
        "insecure" => "On this address the browser only hands pictures over with Ctrl+V. Press Ctrl+V to paste.",
        _ => "Nothing to paste. Copy a photo or a picture first.",
    }
}

/// What was clicked in the details dialog's footer.
#[derive(Debug, PartialEq, Eq)]
enum Footer {
    None,
    Share,
    Close,
}

/// The details dialog's footer: Share (when `shown`; greyed with the note unless `may`) and Close.
fn details_footer(ui: &mut egui::Ui, shown: bool, may: bool) -> Footer {
    let labels: &[&str] = if shown { &["Share…", "Close"] } else { &["Close"] };
    let (hit, rects) = house::actions_each(ui, labels, ACCENT, &[!shown || may, true]);
    if shown && !may && starbase_design::share_rule::note(ui, rects[0], ui.scope_id().with("details_share_note")) {
        house::target(ui.ctx(), "share:note", rects[0]);
    }
    match hit {
        Some(0) if shown && may => Footer::Share,
        Some(i) if i + 1 == labels.len() => Footer::Close,
        _ => Footer::None,
    }
}

/// The one Share rule for Drive items (starbase_design::share_rule): editors and owners.
fn drive_share_allowed(role: &str) -> bool {
    starbase_design::share_rule::can_share(role)
}

#[cfg(test)]
mod details_share_tests {
    use super::{Footer, details_footer, drive_share_allowed};
    use egui_kittest::{Harness, kittest::Queryable};

    /// Runs the details footer for `role` and clicks Share; (what the click did, note shows).
    fn click_share(role: &str) -> (Footer, bool) {
        let may = drive_share_allowed(role);
        let got = std::rc::Rc::new(std::cell::RefCell::new(Footer::None));
        let g = got.clone();
        let mut h = Harness::builder().with_size(egui::vec2(500.0, 200.0)).build_ui(move |ui| {
            let f = details_footer(ui, true, may);
            if f != Footer::None {
                *g.borrow_mut() = f;
            }
        });
        h.run();
        h.get_by_label("Share…").click();
        h.run();
        let note = h.query_by_label(starbase_design::share_rule::NOTE).is_some();
        let f = std::mem::replace(&mut *got.borrow_mut(), Footer::None);
        (f, note)
    }

    #[test]
    fn viewer_and_commenter_greyed_with_note_editor_enabled() {
        assert_eq!(click_share("view"), (Footer::None, true), "viewer");
        assert_eq!(click_share("comment"), (Footer::None, true), "commenter");
        assert_eq!(click_share("edit"), (Footer::Share, false), "editor");
        assert_eq!(click_share("owner"), (Footer::Share, false), "owner");
    }
}

#[cfg(test)]
mod paste_message_tests {
    #[test]
    fn every_empty_paste_says_why() {
        use super::paste_message;
        for s in ["none", "mine", "denied", "insecure", "anything"] {
            assert!(!paste_message(s).is_empty());
        }
        assert!(paste_message("insecure").contains("Ctrl+V"));
        assert_ne!(paste_message("denied"), paste_message("none"));
    }
}

#[cfg(test)]
mod move_folders_tests {
    use super::{FolderRow, join_path, move_folders};

    fn row(path: &str, role: &str) -> FolderRow {
        FolderRow { path: path.into(), role: role.into(), ..FolderRow::default() }
    }

    #[test]
    fn share_rule_viewer_and_commenter_greyed_editor_enabled() {
        assert!(!super::drive_share_allowed("view"), "viewer greyed");
        assert!(!super::drive_share_allowed("comment"), "commenter greyed");
        assert!(super::drive_share_allowed("edit"), "editor enabled");
        assert!(super::drive_share_allowed("owner"), "owner enabled");
    }

    #[test]
    fn lists_children_sorted_with_reasons() {
        let rows = [row("me", "owner"), row("me/b", "owner"), row("me/A", "owner"), row("me/A/x", "owner"), row("me/v", "view")];
        let (kids, here) = move_folders(&rows, "me", &["me/b"], true, |_| true);
        let names: Vec<&str> = kids.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["A", "b", "v"]);
        assert!(kids[0].inside && !kids[1].inside, "only A has folders inside");
        assert_eq!(kids[0].blocked, None);
        assert_eq!(kids[1].blocked.as_deref(), Some("You can't move a folder into itself"));
        assert_eq!(kids[2].blocked.as_deref(), Some("You can only view this folder"));
        assert_eq!(here, None);
        let (_, inside_moved) = move_folders(&rows, "me/b", &["me/b"], false, |_| true);
        assert_eq!(inside_moved.as_deref(), Some("You can't copy a folder into itself"));
    }

    #[test]
    fn hidden_folders_stay_out_and_paths_join() {
        let rows = [row("me", "owner"), row("me/starbase-mounts", "owner")];
        let (kids, _) = move_folders(&rows, "me", &[], true, |p| !p.ends_with("starbase-mounts"));
        assert!(kids.is_empty());
        assert_eq!(join_path("me", ""), "me");
        assert_eq!(join_path("", "a/b"), "a/b");
        assert_eq!(join_path("me", "a/b"), "me/a/b");
    }
}

/// The reason shown under a menu whose change rows are greyed out.
pub(super) const VIEW_ONLY: &str = "You can view only: ask the owner to change this.";

/// Whether every one of these roles may change things (rename, move, bin).
pub(super) fn all_editable<'a>(mut roles: impl Iterator<Item = &'a str>) -> bool {
    roles.all(may_edit)
}

#[cfg(test)]
mod view_only_tests {
    use super::*;

    #[test]
    fn a_viewer_gets_no_change_rows() {
        assert!(all_editable(["owner", "edit"].into_iter()));
        assert!(!all_editable(["view"].into_iter()));
        assert!(!all_editable(["comment"].into_iter()));
        // One view-only item among several greys out the rows for all of them.
        assert!(!all_editable(["owner", "view"].into_iter()));
    }
}

/// The note after a move to the bin: "Moved to bin" / "3 items moved to bin" in Drive, "Moved to
/// the Bin" / "12 pictures moved to the Bin" in Photos (card 181 row 1b). `many` and `bin` come
/// from the caller.
pub(super) fn bin_note(n: usize, many: &str, bin: &str) -> String {
    if n == 1 { format!("Moved to {bin}") } else { format!("{n} {many} moved to {bin}") }
}

#[cfg(test)]
mod card181_bin_note_tests {
    #[test]
    fn photos_and_drive_wording() {
        assert_eq!(super::bin_note(1, "pictures", "the Bin"), "Moved to the Bin");
        assert_eq!(super::bin_note(12, "pictures", "the Bin"), "12 pictures moved to the Bin");
        assert_eq!(super::bin_note(1, "items", "bin"), "Moved to bin", "Drive unchanged");
        assert_eq!(super::bin_note(3, "items", "bin"), "3 items moved to bin", "Drive unchanged");
    }
}

#[cfg(test)]
mod photo_paste_tests {
    use super::{PasteRoute, paste_message, photo_menu_route};

    /// Card 108: a Photos folder's menu Paste follows the shared Paste standard; it is never a
    /// dead, greyed row.
    #[test]
    fn menu_paste_routes_like_the_other_apps() {
        // Starbase's own Copy pastes at once, http or https.
        assert!(matches!(photo_menu_route(true, false, false), PasteRoute::Own(_)));
        assert!(matches!(photo_menu_route(true, true, false), PasteRoute::Own(_)));
        // https: read the computer's clipboard first.
        assert_eq!(photo_menu_route(false, true, false), PasteRoute::Read);
        // http, or the browser refused the read: the "Press Ctrl+V now" card.
        assert_eq!(photo_menu_route(false, false, false), PasteRoute::Prompt);
        assert_eq!(photo_menu_route(false, true, true), PasteRoute::Prompt);
    }

    #[test]
    fn nothing_pasted_always_says_why() {
        for status in ["denied", "insecure", "none", "anything"] {
            assert!(!paste_message(status).is_empty());
        }
        assert!(paste_message("insecure").contains("Ctrl+V"));
    }

    /// The card a menu Paste shows closes on the Ctrl+V it asked for.
    #[test]
    fn ctrl_v_closes_the_card() {
        starbase_clipboard::suppress_prompt(false);
        starbase_clipboard::show_prompt();
        assert!(starbase_clipboard::prompt_shown());
        starbase_clipboard::close_prompt();
        assert!(!starbase_clipboard::prompt_shown());
    }
}
