//! What can be done to files and folders on the home screen: the right-click menus, folder colours,
//! deleting, copying and moving (with "Move to" and the warning before giving something away), Details.

use super::*;
use starbase_clipboard::PasteRoute;
use starbase_design::browser_file::names;
use starbase_design::ui::version_client as vc;

/// What the Details tab shows: (title, the label/value rows, the who-has-access lines).
pub(super) type DetailRows = (String, Vec<(&'static str, String)>, Vec<String>);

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
        // A shared drive's rows have no menu here (browsing only, card 303).
        if id.starts_with("d:") {
            ui.close();
            return;
        }
        let path = id.strip_prefix("e:").or_else(|| id.strip_prefix("s:")).unwrap_or(id).to_string();
        // The headings are not folders: no menu (card 316).
        if root || path.is_empty() || crate::foldertree::sources::is_heading(id) {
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
        let dir = self.dir(&path);
        self.held.menu = Some(dir.clone());
        let starred = self.folder(&path).is_some_and(|f| f.starred);
        if self.accounts && row(ui, if starred { "star_fill" } else { "star" }, if starred { "Remove star" } else { "Star" }, "", true) {
            self.star(ui.ctx(), &[Item::Folder(dir.clone())], !starred);
            ui.close();
        }
        let can_edit = all_editable([self.role_of(&Item::Folder(dir.clone()))].into_iter());
        let space = self.accounts && !path.contains('/');
        if row(ui, "edit", "Rename", "F2", can_edit && !space) {
            self.held.tree = Some(dir);
            self.photos.ftree.renaming = Some((id.to_string(), name_of(&path).to_string(), true));
            ui.close();
        }
        self.menu_rects = rects;
    }

    pub(super) fn item_menu(&mut self, ui: &mut Ui, item: &Item) {
        self.held.menu = if let Item::Folder(d) = item { Some(d.clone()) } else { None };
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
        if let Item::File(id) = item
            && self.file(id).is_some_and(|f| super::items::is_template(&f.name))
            && row(ui, "stardocs", "New document from it", "", single)
        {
            self.open_from_template(ui.ctx(), id);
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
        let may_share = self.may_share_item(item);
        let in_drive = self.item_path(item).is_some_and(|p| super::drives::drive_id_of(&p).is_some());
        let share_row = self.accounts && !in_drive && row(ui, "person_add", "Share…", "", single && !is_space && may_share);
        if self.accounts && single && !is_space && !may_share && !in_drive {
            let r = rects.borrow().last().map(|(_, r)| *r);
            if let Some(r) = r
                && starbase_design::share_rule::note(ui, r, ui.scope_id().with("drive_share_note"))
            {
                house::target(ui.ctx(), "share:note", r);
            }
        }
        if share_row {
            self.open_share(ui.ctx(), item, &self.label_of(item));
            ui.close();
        }
        // A drive file found in Search, Recent or Starred: open the drive folder that holds it.
        if let Some((drive, folder)) = self.show_in_drive_target(item)
            && single
            && row(ui, "folder_shared", &format!("Show in {}", self.drive_name_or_generic(&drive)), "", true)
        {
            self.navigate(View::Drive(drive, folder));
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
            self.undo.for_good("Delete the copy instead.");
            call(&self.store, &self.inbox, ui.ctx(), Method::Post, format!("api/files/{id}/copy"), None, |b| match copy_made(&b) {
                Ok(()) => refresh_after(b),
                Err(why) => Reply::Error(why),
            });
            ui.close();
        }
        if let Item::File(id) = item
            && self.file(id).is_some_and(|f| super::newfile::can_be_template(&f.name))
            && row(ui, "", "Save as template", "", single)
        {
            self.open_save_template(ui.ctx(), id);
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
            self.panel.tab = super::panel::TAB_VERSIONS;
            ui.close();
        }
        house::menu_sep(ui);
        if row(ui, "content_copy", "Copy", "Ctrl+C", !is_space) {
            self.set_clipboard(ui.ctx(), targets.clone(), false);
            ui.close();
        }
        if row(ui, "drive_file_move", "Move to…", "", can_edit && !is_space) {
            self.open_move_to(ui.ctx(), item, targets.clone(), true);
            ui.close();
        }
        // An Editor or Viewer of a drive can't move things out of it (D8): greyed, with the reason.
        if let Some(why) = self.move_out_reason(&targets) {
            row(ui, "drive_file_move", "Move out of the drive", "", false);
            ui.horizontal(|ui| {
                ui.add_space(17.0);
                house::note(ui, why);
            });
        }
        if row(ui, "content_copy", "Copy to…", "", !is_space) {
            self.open_move_to(ui.ctx(), item, targets.clone(), false);
            ui.close();
        }
        if row(ui, "content_cut", "Cut", "Ctrl+X", can_edit && !is_space) {
            self.set_clipboard(ui.ctx(), targets.clone(), true);
            ui.close();
        }
        if let Item::Folder(f) = item
            && row(ui, "content_paste", "Paste into folder", "Ctrl+V", self.clipboard.is_some() && single && can_edit)
        {
            self.paste_into(ui.ctx(), f.to_string());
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
                                p.circle_stroke(r.center(), 14.0, Stroke::new(2.0, theme::divider()));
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
    /// someone else's goes to their bin; the server says whether an Undo may still bring it back.
    pub(super) fn delete(&mut self, ctx: &egui::Context, items: Vec<Item>) {
        let label = bin_note(items.len(), "items", "bin");
        self.delete_saying(ctx, items, label, 0);
    }

    /// [`Self::delete`] with the caller's words for the note (Photos: "12 pictures moved to the Bin"). `left`: how
    /// many of the choice stay where they are, for the job bar's own words.
    pub(super) fn delete_saying(&mut self, ctx: &egui::Context, items: Vec<Item>, label: String, left: usize) {
        // Many files: one job on the server, followed on the job bar (card 189, batch.rs).
        let files: Vec<String> = items.iter().filter_map(|i| if let Item::File(id) = i { Some(id.clone()) } else { None }).collect();
        if files.len() > batch::BATCH_FROM && files.len() == items.len() && self.batch.job.as_ref().is_none_or(|j| j.settled) {
            return self.bin_as_job(ctx, files, left);
        }
        let group = self.undo.start(label, items.len(), true);
        let mine = if self.accounts { self.space.clone() } else { String::new() };
        for item in items {
            let (url, original) = match &item {
                Item::File(id) => (format!("api/files/{id}"), self.file(id).map(|f| join(&f.folder, &f.name)).unwrap_or_default()),
                Item::Folder(p) => (format!("api/folders?{}", p.query()), p.to_string()),
            };
            let mine = mine.clone();
            let id = if let Item::File(id) = item { id } else { String::new() };
            call_any(&self.store, &self.inbox, ctx, Method::Delete, url, None, move |r| {
                let r = r.map(|b| {
                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                    // Pictures Photos lists from subfolders or albums aren't in the Drive's list: the server says where it was.
                    let original = if original.is_empty() { v["original"].as_str().unwrap_or("").to_string() } else { original };
                    let bin = v["bin"].as_str().filter(|_| !original.is_empty())?;
                    let space = v["space"].as_str().unwrap_or("");
                    let space = if space == mine { String::new() } else { space.to_string() };
                    // A folder in another person's Bin has nothing the server could tell it by.
                    (space.is_empty() || !id.is_empty()).then(|| undo::Step::Binned { bin: bin.to_string(), original, id, space })
                });
                match r {
                    Ok(None) => Reply::DidForGood(group, batch::ONLY_THEY.into(), None),
                    r => Reply::did(group, r, "in the Bin"),
                }
            });
        }
        self.selected.clear();
    }

    /// Starbase's own Copy/Cut; a short text also goes on the computer's clipboard, so a picture
    /// copied there earlier is not what Ctrl+V pastes next.
    pub(super) fn set_clipboard(&mut self, ctx: &egui::Context, items: Vec<Item>, cut: bool) {
        use starbase_design::copy_out::Taken;
        let n = items.len();
        let text = format!("Starbase: {n} item{} {}", if n == 1 { "" } else { "s" }, if cut { "cut" } else { "copied" });
        // Drive's Ctrl+V pastes these items whatever that clipboard holds; a Photos folder's takes a picture there first.
        let refused = self.photo_folder().is_some().then_some(if cut { Taken::CutLater } else { Taken::Copy });
        self.store.clip_mark(ctx, &text, refused);
        self.clipboard = Some((items, cut));
    }

    /// Paste in a Photos folder. Ctrl+V (`key`): the pictures in its paste event (a screenshot,
    /// "Copy image" elsewhere) when there are any, else Starbase's own Copy. The menu: Starbase's own
    /// Copy when there is one (no permission question), else the computer's clipboard (https only).
    fn photo_paste(&mut self, ctx: &egui::Context, key: bool) {
        let Some(folder) = self.photo_folder() else {
            self.photo_paste_log = Some("no folder".into());
            return;
        };
        self.photo_paste_menu = !key;
        // The answer comes later: what a Ctrl+C after this copies is not for this Paste (card 570).
        self.photo_paste_from = self.clipboard.clone();
        if key {
            // The Ctrl+V the "Press Ctrl+V now" card waited for (its paste carries no text, so
            // the card's own check doesn't see it).
            starbase_clipboard::close_prompt();
            self.photo_paste_log = Some("computer clipboard (Ctrl+V)".into());
            return self.photos.paste_os_pictures(ctx, &self.store, true, folder);
        }
        match photo_menu_route(self.clipboard.is_some(), self.store.can_read_clipboard(), false) {
            PasteRoute::Own(_) => self.photo_paste_own(ctx, folder, "mine"),
            PasteRoute::Read => {
                self.photo_paste_log = Some("computer clipboard (menu)".into());
                self.photos.paste_os_pictures(ctx, &self.store, false, folder);
            }
            PasteRoute::Prompt => {
                self.photo_paste_log = Some("prompt".into());
                starbase_clipboard::show_prompt();
            }
        }
    }

    /// No picture came from the computer's clipboard (`status`, see `store::Pasted`): paste
    /// Starbase's own Copy into `folder` (the one Paste was asked in), or say why nothing was pasted.
    pub(super) fn photo_paste_own(&mut self, ctx: &egui::Context, folder: String, status: &str) {
        let Some((items, cut)) = self.photo_paste_from.clone() else {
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
            // Cut items move once.
            if self.clipboard == self.photo_paste_from {
                self.clipboard = None;
            }
            self.photo_paste_from = None;
            return self.send_to(ctx, items, folder, true);
        }
        self.undo.for_good("Delete the copy instead.");
        self.copy_items(ctx, items, &folder, true);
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
        // Drive items and other files never move together (card 303 D8): the drive's warning and
        // the personal owner question (card 310) are different questions.
        if cut && self.mixed_drive_selection(&items) {
            self.error = Some(super::drive_move::MIXED_DRIVE_MOVE.into());
            return;
        }
        if cut && self.leaves_drive_unallowed(&items, &folder) {
            // Only a Manager moves things out of a drive (D8); the server refuses too.
            self.error = self.move_out_reason(&items).map(str::to_string);
            return;
        }
        let from_drive = items.iter().any(|i| self.item_in_drive(i));
        if cut && self.accounts && !from_drive && super::drives::drive_id_of(&folder).is_none() {
            let to_owner = self.owner_of(&folder);
            let owner_of = |i: &Item| match i {
                Item::File(id) => self.file(id).map(|f| f.owner.clone()).unwrap_or_default(),
                Item::Folder(p) => self.owner_of(p),
            };
            if items.iter().any(|i| owner_of(i) != to_owner) {
                self.moves.pending_move = Some(PendingMove { items, to: folder, owner: to_owner });
                return;
            }
        }
        self.really_send(ctx, items, &folder, cut);
    }

    pub(super) fn really_send(&mut self, ctx: &egui::Context, items: Vec<Item>, folder: &str, cut: bool) {
        // Into a drive: the question about who gains and who loses access comes first (D8).
        if cut && self.start_drive_move(ctx, &items, folder) {
            return;
        }
        self.send_unchecked(ctx, items, folder, cut);
    }

    /// The move or copy itself, after every question has been answered.
    pub(super) fn send_unchecked(&mut self, ctx: &egui::Context, items: Vec<Item>, folder: &str, cut: bool) {
        if cut {
            return self.move_items(ctx, items, folder);
        }
        self.undo.for_good("Delete the copy instead.");
        self.copy_items(ctx, items, folder, false);
    }

    /// Asks for a copy of each item in `folder`; `photos`: pasted in a Photos folder.
    fn copy_items(&self, ctx: &egui::Context, items: Vec<Item>, folder: &str, photos: bool) {
        for item in items {
            // For a copy that runs as a job.
            let start = bigmove::BigStart {
                kind: starbase_design::ui::BigKind::Copy,
                name: self.label_of(&item),
                to: self.folder_label(folder),
                ..Default::default()
            };
            call_any(&self.store, &self.inbox, ctx, Method::Post, copy_url(&item, folder), None, move |r| copied(r, start, photos));
        }
    }

    /// A copy was made, or runs as a job from here on (the bar follows it, bigmove.rs).
    pub(super) fn copy_answered(&mut self, ctx: &egui::Context, start: bigmove::BigStart, v: &Json) {
        if v["moving"] == true {
            self.big_started(ctx, start, v);
        } else {
            self.undo.say_left_out(v["locked_left"].as_u64().unwrap_or(0));
        }
    }

    /// Moves items into `folder` as one action that Ctrl+Z or the note's Undo can undo (undo.rs).
    fn move_items(&mut self, ctx: &egui::Context, items: Vec<Item>, folder: &str) {
        let files: Vec<String> = items.iter().filter_map(|i| if let Item::File(id) = i { Some(id.clone()) } else { None }).collect();
        if files.len() > batch::BATCH_FROM && files.len() == items.len() && self.batch.job.as_ref().is_none_or(|j| j.settled) {
            return self.move_as_job(ctx, files, folder);
        }
        let place = self.folder_label(folder);
        let label = if items.len() == 1 { format!("Moved to {place}") } else { format!("{} items moved to {place}", items.len()) };
        let group = self.undo.start(label, items.len(), true);
        for item in items {
            let to = folder.to_string();
            let (name, is_dir, file_id) = match &item {
                Item::File(id) => (self.file(id).map(|f| f.name.clone()).unwrap_or_default(), false, id.clone()),
                Item::Folder(p) => (name_of(p).to_string(), true, p.id().to_string()),
            };
            let was_path = match &item {
                Item::File(id) => self.file(id).map(|f| join(&f.folder, &f.name)).unwrap_or_default(),
                Item::Folder(p) => p.to_string(),
            };
            let now_path = join(folder, &name);
            let to_label = place.clone();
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
                    let url = format!("api/folders/move?{}&to={}", p.query(), enc(folder));
                    let p = p.to_string();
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
            // A big move between server folders comes back as a job (bigmove.rs).
            let start = bigmove::BigStart {
                kind: starbase_design::ui::BigKind::Move,
                name: name.clone(),
                to: to_label.clone(),
                was: was_path,
                now: now_path,
                is_dir,
                file_id,
                url: url.clone(),
                group: Some(group),
            };
            call_any(&self.store, &self.inbox, ctx, Method::Post, url, None, move |r| {
                let v: Json = r.as_ref().ok().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
                if v["moving"] == true {
                    return Reply::Moving(start, v);
                }
                match r {
                    Err((s, e)) if undo::lost(s) => Reply::MoveLost(group, name.clone(), e),
                    r => Reply::DidMove(group, name.clone(), r.map(|b| then(&serde_json::from_slice(&b).unwrap_or_default())).map_err(|e| e.1)),
                }
            });
        }
    }

    /// Opens the shared Move to… flow (card #71, design `ui::move_file` since card 310) for Move
    /// to… (`cut`) or Copy to…, looking at the folder `item` is in now.
    pub(super) fn open_move_to(&mut self, ctx: &egui::Context, item: &Item, items: Vec<Item>, cut: bool) {
        use crate::folderpick::Place;
        use starbase_design::ui::move_file::MoveFlow;
        let here = match item {
            Item::File(id) => self.file(id).map(|f| f.folder.clone()).unwrap_or_default(),
            Item::Folder(p) => parent_of(p).to_string(),
        };
        let places: Vec<Place> = self.move_places_for(&items).into_iter().map(|(id, label)| Place { id, label }).collect();
        let label = if items.len() == 1 {
            match &items[0] {
                Item::Folder(f) => format!("\u{201c}{}\u{201d}", name_of(f)),
                Item::File(id) => format!("\u{201c}{}\u{201d}", self.file(id).map_or("", |f| f.name.as_str())),
            }
        } else {
            format!("{} items", items.len())
        };
        let prefix = if cut { "drive:move" } else { "drive:copy" };
        let mut flow = MoveFlow::new(&label, cut, prefix, places, &here);
        flow.moving = items.iter().filter_map(|i| if let Item::Folder(p) = i { Some(p.to_string()) } else { None }).collect();
        // The shared flow asks "Change who owns it?" itself (card 310), naming people as Drive does.
        // Never for things in a drive: moving out of a drive goes through the drive move-out
        // warning (card 303 D8), and a drive item has no personal owner to change.
        let in_drive = items.iter().any(|i| self.item_in_drive(i));
        if cut && self.mixed_drive_selection(&items) {
            self.error = Some(super::drive_move::MIXED_DRIVE_MOVE.into());
            return;
        }
        if cut && self.accounts && !in_drive {
            flow.owners = items
                .iter()
                .map(|i| match i {
                    Item::File(id) => self.file(id).map(|f| f.owner.clone()).unwrap_or_default(),
                    Item::Folder(p) => self.owner_of(p),
                })
                .collect();
            let (space, names): (String, HashMap<String, String>) =
                (self.space.clone(), self.people.iter().map(|(u, p)| (u.clone(), p.name.clone())).collect());
            flow.person = starbase_design::ui::move_file::person_namer(space, names);
        }
        self.answer_move_browse(&mut flow, &items);
        self.moves.move_to = Some(MoveTo { items, flow });
        ctx.request_repaint();
    }

    /// The top places of Move to… / Copy to…: (folder path, label). Your files, folders shared
    /// with you that you can edit, and for the server's owner everyone's.
    // pub(crate): the shared-path kittests read the list the dialog shows.
    pub(crate) fn move_places(&self) -> Vec<(String, String)> {
        let shared = self
            .shared_folders
            .iter()
            .filter(|t| self.folder(t).is_some_and(|f| may_edit(&f.role)))
            .map(|t| (t.clone(), format!("{} (shared by {})", name_of(t), self.person(&self.owner_of(t)))));
        let everyone = self.folders.iter().filter(|f| {
            self.accounts
                && self.admin
                && !f.path.contains('/')
                && f.path != self.space
                && !f.path.is_empty()
                && super::drives::drive_id_of(&f.path).is_none()
        });
        starbase_design::ui::move_file::places_from(
            self.mine_root(),
            shared,
            everyone.map(|f| (f.path.clone(), format!("{}'s files", self.person(&f.path)))),
        )
    }

    /// The places Move to… offers for these items: the drives I can add to as well, but for
    /// things in a drive I am not a Manager of, only that drive (no way out, D8).
    pub(super) fn move_places_for(&self, items: &[Item]) -> Vec<(String, String)> {
        let drives = || self.drv.drives.iter().flatten().filter(|d| d.editor_or_more());
        if let Some(id) = items.iter().find(|i| self.item_in_drive_without_manager(i)).and_then(|i| self.item_drive_id(i)) {
            return vec![(format!("+{id}"), self.drive_name_or_generic(&id))];
        }
        let mut v = self.move_places();
        v.extend(drives().map(|d| (format!("+{}", d.id), d.name.clone())));
        v
    }

    /// The folders inside `full` for the New popup's Save in picker (card 293), and why `full`
    /// itself can't be used (a folder I can only view).
    pub(super) fn new_folders(&self, full: &str) -> (Vec<crate::folderpick::Folder>, Option<String>) {
        move_folders(&self.folders, full, &[], false, |p| self.drive_path(p))
    }

    /// The folder an item is in now (from Drive's latest list).
    fn parent_now(&self, item: &Item) -> Option<String> {
        match item {
            Item::File(id) => self.file(id).map(|f| f.folder.clone()),
            Item::Folder(p) => Some(parent_of(p).to_string()),
        }
    }

    /// Drive's loaded folders as the shared flow's rows.
    fn move_rows(&self) -> Vec<starbase_design::ui::move_file::MoveFolder> {
        move_rows(&self.folders)
    }

    /// Answers the flow's "what's inside" from the folders Drive already has loaded.
    pub(super) fn answer_move_browse(&self, flow: &mut starbase_design::ui::move_file::MoveFlow, items: &[Item]) {
        let rows = self.move_rows();
        // Moving into the folder the items are in now does nothing: Move here is off there.
        // Their parent is read from Drive's list now, not from when the picker opened.
        let already = |full: &str| !items.is_empty() && items.iter().all(|i| self.parent_now(i).as_deref() == Some(full));
        flow.answer(Ok(&rows), |p| self.drive_path(p), already);
    }

    /// The open Move to… / Copy to… flow.
    pub(super) fn move_to_ui(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::move_file::MoveEvent;
        let Some(mut mv) = self.moves.move_to.take() else { return };
        crate::input::note_modal(ctx);
        let (asked, targets) = mv.flow.ui(ctx, theme::look(), true, &|n, c| crate::icons::icon_in(n, c));
        for (n, r) in targets {
            house::target(ctx, &n, r);
        }
        match asked {
            Some(MoveEvent::Browse) => {
                self.answer_move_browse(&mut mv.flow, &mv.items);
                ctx.request_repaint();
            }
            Some(MoveEvent::Cancel) => return,
            // "+ New folder": make it inside the folder shown; the reply picks it in the list.
            Some(MoveEvent::NewFolder { parent }) => {
                let url = format!("api/folders?path={}&name=New%20folder", enc(&parent));
                call(&self.store, &self.inbox, ctx, Method::Post, url, None, |b| {
                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                    Reply::MoveNewFolder(v["path"].as_str().unwrap_or("").to_string())
                });
            }
            // The flow already asked "Change who owns it?" and the person said Move.
            Some(MoveEvent::Use { to, owner: Some(_) }) => {
                let items: Vec<Item> = mv.items.into_iter().filter(|i| !matches!(i, Item::Folder(p) if under(&to, p))).collect();
                return self.really_send(ctx, items, &to, mv.flow.cut);
            }
            // No owner change by the flow's list: Drive's own check (send_to, as paste and drag)
            // still asks if its account view disagrees.
            Some(MoveEvent::Use { to, owner: None }) => return self.send_to(ctx, mv.items, to, mv.flow.cut),
            None => {}
        }
        self.moves.move_to = Some(mv);
    }

    /// The answers to what was begun in Photos, when the person has gone on to Drive meanwhile.
    pub(super) fn photo_ends(&mut self, ctx: &egui::Context) {
        if self.photos.on {
            return;
        }
        for o in std::mem::take(&mut self.photos.out) {
            match o {
                photos::Out::Begins(token) => self.undo.begins(token),
                photos::Out::Lost(token, look) => self.undo.lost_answer(token, look),
                photos::Out::Ended(token, label, steps) => self.undo.ended(token, label, steps, ctx.input(|i| i.time)),
                o => self.photos.out.push(o),
            }
        }
    }

    /// What Photos asked for (its menu and selection bar): stars, the bin (with Undo), Details.
    pub(super) fn photo_outs(&mut self, ctx: &egui::Context) {
        for o in std::mem::take(&mut self.photos.out) {
            match o {
                photos::Out::Star(ids, left) => {
                    // Like Google Photos: any not yet a favourite → all become one; else all stop.
                    // Photos' own listing first: pictures in subfolders/albums aren't in `self.files`.
                    let on = photos::stars_on(&ids, &self.photos.pics, |id| self.file(id).map(|f| f.starred));
                    // Undo is for what this changes: a picture that was a favourite already stays one.
                    let was: Vec<bool> = ids
                        .iter()
                        .map(|id| !photos::stars_on(std::slice::from_ref(id), &self.photos.pics, |id| self.file(id).map(|f| f.starred)))
                        .collect();
                    self.photos.set_starred(&ids, on);
                    let group = self.undo.start("Favourite".into(), ids.len(), false);
                    for (id, was) in ids.iter().zip(was) {
                        let step = (was != on).then(|| undo::Step::Star { id: id.clone(), on });
                        call_any(
                            &self.store,
                            &self.inbox,
                            ctx,
                            Method::Post,
                            format!("api/files/{id}/star"),
                            Some(format!("{{\"on\":{on}}}").into_bytes()),
                            move |r| Reply::did(group, r.map(|_| step), "at the stars"),
                        );
                    }
                    let n = ids.len();
                    let what = if n == 1 { "1 picture".to_string() } else { format!("{n} pictures") };
                    let text = if on { format!("{what} added to Starred") } else { format!("{what} taken out of Starred") };
                    let text = if left.is_empty() { text } else { format!("{text}. {left}") };
                    let act = self.photos.new_act();
                    self.undo.known_as(act, group);
                    self.photos.say_undo(ctx, text, act);
                }
                photos::Out::Begins(token) => self.undo.begins(token),
                photos::Out::Lost(token, look) => self.undo.lost_answer(token, look),
                photos::Out::Ended(token, label, steps) => self.undo.ended(token, label, steps, ctx.input(|i| i.time)),
                photos::Out::Undo(None) => self.undo(ctx),
                // The note's own action, whatever was done since (0: that one is gone, so there is nothing to undo).
                photos::Out::Undo(Some(act)) => {
                    let which = self.undo.of(act).unwrap_or(0);
                    self.photos.undo_asked(which, None);
                    self.undo_one(ctx, Some(which));
                }
                photos::Out::ViewerUndo(turn) => {
                    if let Some(which) = self.undo.newest() {
                        self.photos.undo_asked(which, Some(turn));
                    }
                    self.undo(ctx);
                }
                photos::Out::Folder(path, all) => self.photo_filter_folder(ctx, &path, all),
                photos::Out::Delete(ids, n, left) => {
                    // An older note's Undo is not for this delete.
                    self.photos.pick.note = None;
                    let mut said = bin_note(n, "pictures", "the Bin");
                    if left > 0 {
                        said.push_str(&format!(". {}", photos::left_words(left, false)));
                    }
                    self.delete_saying(ctx, ids.into_iter().map(Item::File).collect(), said, left);
                }
                photos::Out::Info(id) => self.show_details(ctx, Item::File(id)),
                photos::Out::AskBin(want) => self.ask_bin(ctx, want),
                photos::Out::CopyToMine(want) => self.open_copy_window(ctx, want),
                photos::Out::Copy(ids) => self.set_clipboard(ctx, ids.into_iter().map(Item::File).collect(), false),
                photos::Out::NewFolder => {
                    if let Some(folder) = self.photo_folder() {
                        let url = format!("api/folders?path={}&name=New%20folder", enc(&folder));
                        call(&self.store, &self.inbox, ctx, Method::Post, url, None, |b| Reply::NewFolder(super::chosen_folder::Dir::made(&b)));
                    }
                }
                photos::Out::Paste(key) => self.photo_paste(ctx, key),
                photos::Out::PasteOwn(folder, status) => self.photo_paste_own(ctx, folder, &status),
            }
        }
    }

    pub(super) fn show_details(&mut self, ctx: &egui::Context, item: Item) {
        self.details = Some((item.clone(), None));
        self.panel.tab = super::panel::TAB_DETAILS;
        self.panel.activity = None;
        self.panel.versions = None;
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
        self.reload_access(ctx);
    }

    /// A click in Details › Versions: download an earlier version, restore it (a new version;
    /// the list is asked for again), or put a picked file over this one as its newest version.
    pub(super) fn version_act(&mut self, ctx: &egui::Context, id: &str, act: history::Act) {
        let name = self.label_of(&Item::File(id.to_string()));
        match act {
            history::Act::Download(v) => {
                if let Some((_, url)) = vc::request("api/files", id, &vc::Req::Show(v)) {
                    call(&self.store, &self.inbox, ctx, Method::Get, url, None, move |b| Reply::Download(name, b));
                }
            }
            // Restore and Name: a new version / a name, then the list is asked for again.
            history::Act::Ask(req @ (vc::Req::Restore(_) | vc::Req::Name(..))) => {
                let Some((_, url)) = vc::request("api/files", id, &req) else { return };
                let (store, inbox, ctx2, id2) = (self.store.clone(), self.inbox.clone(), ctx.clone(), id.to_string());
                call(&self.store, &self.inbox, ctx, Method::Post, url, None, move |b| {
                    if !names(&b, vc::needs(&req)) {
                        return Reply::Error(no_answer("Not restored", FOREIGN));
                    }
                    reload_history(&store, &inbox, &ctx2, &id2, None);
                    refresh_after(Vec::new())
                });
            }
            history::Act::Ask(vc::Req::More(last)) => reload_history(&self.store, &self.inbox, ctx, id, Some(&last)),
            history::Act::Ask(_) => {
                // Retry (Load) or Undo: the list again from the top.
                reload_history(&self.store, &self.inbox, ctx, id, None);
            }
            history::Act::Upload => {
                // A new version is not a resumable upload: the date is not used (and kept nowhere).
                let (store, inbox, ctx2, id2) = (self.store.clone(), self.inbox.clone(), ctx.clone(), id.to_string());
                self.store.pick_one(Box::new(move |mut files| match files.pop() {
                    Some(file) if files.is_empty() => send_version(&store, &inbox, &ctx2, &id2, file),
                    Some(_) => {
                        let words = "Pick one file: a new version is one file. Nothing was uploaded, the file here is unchanged.";
                        inbox.borrow_mut().push(Reply::Error(words.into()));
                        ctx2.request_repaint();
                    }
                    None => {}
                }));
            }
        }
    }

    /// Where a path is, in words: "My files › Budgets", "Ada's files › Team".
    pub(super) fn place(&self, folder: &str) -> String {
        let top = self.owner_of(folder);
        let mut parts = vec![if !self.accounts || top == self.space { "My files".into() } else { format!("{}'s files", self.person(&top)) }];
        parts.extend(folder.split('/').skip(usize::from(self.accounts)).filter(|p| !p.is_empty()).map(str::to_string));
        parts.join(" › ")
    }

    /// Details: what it is, where, whose, how big, when it changed and by whom, who can open it:
    /// (title, the rows, the who-has-access lines). None when the item is gone.
    pub(super) fn detail_rows(&self, item: &Item, access: Option<&Json>) -> Option<DetailRows> {
        let mut rows: Vec<(&'static str, String)> = Vec::new();
        let title;
        match item {
            Item::File(id) => {
                let f = self.file(id).cloned()?;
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
                        match starbase_design::Role::from_you(Some(&f.role)) {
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
                let f = self.folder(p).cloned()?;
                title = self.folder_label(p);
                rows.push(("Type", "Folder".into()));
                if p.contains('/') || !self.accounts {
                    rows.push(("Location", self.place(parent_of(p))));
                }
                if self.accounts {
                    rows.push(("Owner", if f.owner == self.space { "You".into() } else { self.person(&f.owner) }));
                }
                let files = self.files.iter().filter(|x| under(&x.folder, p)).count();
                let folders = self.folders.iter().filter(|x| x.path != **p && under(&x.path, p)).count();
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
        if let Some(a) = access {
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
        Some((title, rows, access_lines))
    }

    /// The question shown by "Change who owns it?" (None when no move is waiting); also read by the test hook.
    pub(super) fn move_ask_text(&self) -> Option<String> {
        if let Some(q) = self.moves.move_to.as_ref().and_then(|m| m.flow.owner_asked()) {
            return Some(q);
        }
        let pm = self.moves.pending_move.as_ref()?;
        let who = self.person(&pm.owner);
        let what = if pm.items.len() == 1 { format!("\u{201c}{}\u{201d}", self.label_of(&pm.items[0])) } else { format!("{} items", pm.items.len()) };
        Some(starbase_design::ui::move_file::owner_question(&what, &who))
    }

    pub(super) fn pending_move_ui(&mut self, ctx: &egui::Context) {
        let Some(text) = self.move_ask_text() else { return };
        // The shared "Change who owns it?" dialog (the same one Move to… asks inside its flow).
        crate::input::note_modal(ctx);
        let (answer, targets) = starbase_design::ui::move_file::owner_dialog(ctx, theme::look(), "drive:move", &text);
        for (n, r) in targets {
            house::target(ctx, &n, r);
        }
        match answer {
            starbase_design::ui::Confirm::Cancel => self.moves.pending_move = None,
            starbase_design::ui::Confirm::Yes => {
                if let Some(pm) = self.moves.pending_move.take() {
                    self.really_send(ctx, pm.items, &pm.to, true);
                }
            }
            starbase_design::ui::Confirm::Open => {}
        }
    }
}

/// The answer to a copy, or why not. A refusal by the server means that this page shows
/// something that is not so any more: the list is read again (card 535).
fn copied(r: Result<Vec<u8>, (u16, String)>, start: bigmove::BigStart, photos: bool) -> Reply {
    let r = r.map_err(|(s, e)| if s == undo::NOT_OURS { (s, no_answer("No copy made", FOREIGN)) } else { (s, e) });
    match r.and_then(|b| copy_made(&b).map(|()| b).map_err(|why| (0, why))) {
        Ok(b) => Reply::Copied { start, answer: serde_json::from_slice(&b).unwrap_or_default(), photos },
        Err((s, e)) if s >= 400 && s != 401 => Reply::Refused(e),
        Err((_, e)) => Reply::Error(e),
    }
}

/// Whether the server says that it copied: it always names the copy (a file's `id`, else its `path`).
fn copy_made(answer: &[u8]) -> Result<(), String> {
    if names(answer, &["id"]) || names(answer, &["path"]) { Ok(()) } else { Err(no_answer("No copy made", FOREIGN)) }
}

/// The request that copies `item` into `folder`.
fn copy_url(item: &Item, folder: &str) -> String {
    match item {
        Item::File(id) => format!("api/files/{id}/copy?folder={}", enc(folder)),
        Item::Folder(p) => format!("api/folders/copy?{}&to={}", p.query(), enc(folder)),
    }
}

// Drive's move_folders tests still read it from here.
#[cfg(test)]
use starbase_design::ui::move_file::join_path;

/// Drive's folder rows as the shared Move to… flow's rows.
pub(super) fn move_rows(folders: &[FolderRow]) -> Vec<starbase_design::ui::move_file::MoveFolder> {
    folders
        .iter()
        .map(|f| starbase_design::ui::move_file::MoveFolder { path: f.path.clone(), owner: f.owner.clone(), role: f.role.clone(), shared: f.shared })
        .collect()
}

/// The folders inside `full` for the Move to… / Copy to… picker and the New popup (shared
/// `move_file::move_folders`), and why `full` itself can't be used (if it can't).
fn move_folders(
    folders: &[FolderRow],
    full: &str,
    moving: &[&str],
    cut: bool,
    shown: impl Fn(&str) -> bool,
) -> (Vec<crate::folderpick::Folder>, Option<String>) {
    starbase_design::ui::move_file::move_folders(&move_rows(folders), full, moving, cut, shown)
}

/// Puts a picked file over file `id`, as its newest version.
fn send_version(store: &Backend, inbox: &Rc<RefCell<Vec<Reply>>>, ctx: &egui::Context, id: &str, file: crate::store::PickedFile) {
    let (store, inbox, ctx, id, name) = (store.clone(), inbox.clone(), ctx.clone(), id.to_string(), file.name.clone());
    file.read(Box::new(move |bytes| {
        let Some(bytes) = bytes else {
            let words = format!("{name} was not uploaded: it {}. The file here is unchanged.", super::upload_batch::UNREAD);
            inbox.borrow_mut().push(Reply::Error(words));
            ctx.request_repaint();
            return;
        };
        let (s, i, c, d) = (store.clone(), inbox.clone(), ctx.clone(), id.clone());
        // Uploading a new version is a deliberate replace: `*` says so to the server.
        call_any_if(&store, &inbox, &ctx, Method::Put, format!("api/files/{id}"), Some(bytes), Some("*".into()), move |r| match r {
            Ok(body) => match ours(Ok((200, body)), &["version"]) {
                Ok(_) => {
                    reload_history(&s, &i, &c, &d, None);
                    refresh_after(Vec::new())
                }
                Err(why) => Reply::Error(format!("Not saved: {why}.")),
            },
            Err((_, e)) => Reply::Error(e),
        });
    }));
}

/// Asks again for a file's version list (after a restore or a new version), or with `before`
/// for the next page of older ones (appended). A failed request answers `{"error": …}`.
fn reload_history(store: &Backend, inbox: &Rc<RefCell<Vec<Reply>>>, ctx: &egui::Context, id: &str, before: Option<&str>) {
    let id = id.to_string();
    let more = before.is_some();
    let url = match before {
        Some(v) => vc::request("api/files", &id, &vc::Req::More(v.to_string())),
        None => vc::request("api/files", &id, &vc::Req::Load),
    }
    .map(|(_, url)| url)
    .unwrap_or_default();
    call_any_if(store, inbox, ctx, Method::Get, url, None, None, move |r| {
        let mut j: Json = match r {
            Ok(b) if names(&b, &["versions"]) => serde_json::from_slice(&b).unwrap_or_default(),
            Ok(_) => serde_json::json!({ "error": FOREIGN }),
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

/// The panel's Share… button (opens the card 159 Share window): greyed with the share rule's
/// note unless `may`. True when it was clicked and may share.
pub(super) fn share_button(ui: &mut egui::Ui, may: bool) -> (bool, egui::Rect) {
    let (hit, rects) = house::actions_each(ui, &["Share…"], ACCENT, &[may]);
    if !may && starbase_design::share_rule::note(ui, rects[0], ui.scope_id().with("details_share_note")) {
        house::target(ui.ctx(), "share:note", rects[0]);
    }
    (hit == Some(0) && may, rects[0])
}

/// The one Share rule for Drive items (starbase_design::share_rule): editors and owners.
pub(super) fn drive_share_allowed(role: &str) -> bool {
    starbase_design::share_rule::can_share(role)
}

#[cfg(test)]
mod details_share_tests {
    use super::{drive_share_allowed, share_button};
    use egui_kittest::{Harness, kittest::Queryable};

    /// Runs the details footer for `role` and clicks Share; (what the click did, note shows).
    fn click_share(role: &str) -> (bool, bool) {
        let may = drive_share_allowed(role);
        let got = std::rc::Rc::new(std::cell::RefCell::new(false));
        let g = got.clone();
        let mut h = Harness::builder().with_size(egui::vec2(500.0, 200.0)).build_ui(move |ui| {
            if share_button(ui, may).0 {
                *g.borrow_mut() = true;
            }
        });
        h.run();
        h.get_by_label("Share…").click();
        h.run();
        let note = h.query_by_label(starbase_design::share_rule::NOTE).is_some();
        let f = *got.borrow();
        (f, note)
    }

    #[test]
    fn viewer_and_commenter_greyed_with_note_editor_enabled() {
        assert_eq!(click_share("view"), (false, true), "viewer");
        assert_eq!(click_share("comment"), (false, true), "commenter");
        assert_eq!(click_share("edit"), (true, false), "editor");
        assert_eq!(click_share("owner"), (true, false), "owner");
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

    /// Card 159 E: Drive's whole (role x owner) table, pinned on main. A missing word means owner
    /// (`role_of`); an unknown word on a share reply means viewer.
    #[test]
    fn greying_table_by_role() {
        for (role, owner, enabled) in [
            ("view", false, false),
            ("viewer", false, false),
            ("comment", false, false),
            ("commenter", false, false),
            ("edit", false, true),
            ("editor", false, true),
            ("owner", true, true),
            ("manager", false, true),
            ("", false, false),
            ("bogus", false, false),
        ] {
            assert_eq!(super::drive_share_allowed(role), enabled, "Drive {role:?} owner={owner}");
        }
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
