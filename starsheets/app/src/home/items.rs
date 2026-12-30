//! The home screen's main area: folders and spreadsheets as cards or a list, selecting, renaming.

use super::grouping::Group;
use super::*;
use starbase_design::virt::{Blocks, Line};

/// The line above Drive's files when the list leaves some out (card 547).
pub(super) const DISK_FULL: &str = "The server\u{2019}s disk is full, so new files don\u{2019}t show yet. Delete something or empty the Bin.";

/// Home's memory of the grid as last laid out and drawn (card 348 H6b).
#[derive(Default)]
pub(super) struct GridLayout {
    /// Whether grid cards carry a second line (date on, or an owner/snippet line somewhere): sets the card height.
    pub(super) card_sub: bool,
    /// Card 231: the grid's card width, height and picture height as last laid out (the size's
    /// range fitted to the width), so every card, the on-screen rows and the test hook agree.
    pub(super) card: Option<(f32, f32, f32)>,
    /// Card 234 test hook: every grid fit this frame, (width fitted, columns, card width).
    #[cfg(test)]
    pub(super) fit_log: Vec<(f32, usize, f32)>,
    /// Rows or tiles of the folder drawn in the last frame (card 191 test hook: only those on screen).
    pub(super) rows_drawn: usize,
    /// Where each file was last drawn (id → screen rect), for the test hook's real clicks.
    pub(super) tile_rects: HashMap<String, egui::Rect>,
    /// The narrow-window "Menu" drawer (folders; Drive's pages join it later) is open.
    pub(super) menu_open: bool,
}

impl Home {
    /// Drive's one empty page (folder, Recent, Starred, a search, Shared, a kind): the shared
    /// empty state, with Upload files and New folder where files can be added.
    pub(super) fn empty_page(&mut self, ui: &mut Ui, a_folder: bool) {
        if let Some(why) = self.load_failed.clone() {
            self.purge.empty_kind = Some("error");
            let icon = crate::icons::icon_in("cloud_off", theme::look().dim);
            let title = if self.view == Some(View::Shared(None)) {
                "Couldn\u{2019}t load what\u{2019}s shared with you"
            } else {
                "Couldn\u{2019}t load your files"
            };
            let page = starbase_design::ui::error_page(
                ui,
                theme::look(),
                icon,
                title,
                &format!("{} Check your connection, then try again.", sentence(&why)),
                None,
            );
            for (n, r) in &page.targets {
                house::target(ui.ctx(), n, *r);
            }
            if page.buttons[0].clicked() {
                self.load_failed = None;
                self.refresh(&ui.ctx().clone());
            }
            return;
        }
        // Read again with a list already here: an empty page stays as it is. Only a folder that list
        // does not have (just made, opened by a link, a drive just joined: its top is listed too)
        // waits for the answer. A read wished for while a quiet one is out counts as being read.
        let not_listed = match &self.view {
            Some(View::Drive(_, p) | View::Shared(Some(p))) => self.folder(p).is_none(),
            v => a_folder && folder_missing(v, |p| self.folder(p).is_some()),
        };
        let reading = self.loading || self.list_flight.full;
        if reading && (!self.list_flight.known || not_listed) {
            self.purge.empty_kind = None;
            loading_page(ui, if self.view == Some(View::Shared(None)) { "what\u{2019}s shared with you" } else { "your files" });
            return;
        }
        // Card 170 frame 7: a server folder that doesn't answer (not a missing one) says so, with
        // Try again that reads it again. Targets: `drive:unreachable`, `drive:unreachable:retry`.
        if a_folder && let Some(p) = self.unreachable_shown() {
            self.purge.empty_kind = Some("unreachable");
            let icon = crate::icons::icon_in("cloud_off", theme::look().dim);
            let page = starbase_design::ui::error_page(
                ui,
                theme::look(),
                icon,
                "Can\u{2019}t reach this folder",
                &unreachable_line(&self.folder_label(&p)),
                None,
            );
            let whole = page.targets.iter().fold(egui::Rect::NOTHING, |a, (_, r)| a.union(*r));
            house::target(ui.ctx(), "drive:unreachable", whole);
            if let Some((_, r)) = page.targets.first() {
                house::target(ui.ctx(), "drive:unreachable:retry", *r);
            }
            if page.buttons[0].clicked() {
                self.retry_folder(&p);
                ui.ctx().request_repaint();
            }
            return;
        }
        if self.search_unfinished_page(ui) {
            return;
        }
        let here = self.here();
        let (kind, icon, title, hint): (&'static str, &str, &str, &str) = if !self.finder.search.trim().is_empty() {
            ("search", "search", "Nothing matches", "Try other words, or clear the filters.")
        } else {
            match &self.view {
                // A server folder still being read (after Try again, or on first open) is not
                // missing: it says Loading until the read answers (then the folder, or "Can't reach").
                _ if a_folder && self.shown_state().1 == crate::foldertree::Load::Loading => {
                    self.purge.empty_kind = Some("loading");
                    loading_page(ui, "your files");
                    return;
                }
                _ if a_folder && folder_missing(&self.view, |p| self.folder(p).is_some()) => (
                    "missing",
                    "folder_open",
                    "This folder doesn't exist or was moved",
                    "It may have been renamed, moved, deleted, or you may no longer have access. Go back to My files.",
                ),
                Some(View::Recent) => ("recent", "history", "No recent files", "Files you open show here."),
                Some(View::Starred) => ("starred", "star", "Nothing starred yet", "Right-click a file or folder and choose Star to keep it here."),
                Some(View::Shared(None)) => (
                    "shared",
                    "folder_shared",
                    "Nothing is shared with you yet",
                    "When someone shares a folder, file or album with you, it shows here.",
                ),
                Some(View::Kind(_)) => ("kind", "description", "None yet", "Use the New button above to make one."),
                // Include subfolders on and nothing below either (card 250: the count says 0 items too).
                _ if a_folder && self.subfolders_on() => ("folder", "folder_open", SUBFOLDERS_EMPTY, ""),
                _ if a_folder && here.is_some() => ("folder", "folder_open", "This folder is empty", "Drop files here, or upload them."),
                _ if a_folder => ("folder", "folder_open", "This folder is empty", "Files and folders added here will show up here."),
                _ => ("other", "folder_open", "Nothing here yet", ""),
            }
        };
        self.purge.empty_kind = Some(kind);
        let can_add = kind == "folder" && here.is_some();
        match house::empty_page(ui, icon, title, hint, can_add, can_add) {
            Some(house::EmptyPick::Upload) => {
                if let Some(folder) = here {
                    self.upload_files_to(ui.ctx(), &folder);
                }
            }
            Some(house::EmptyPick::NewFolder) => {
                if let Some(folder) = here {
                    self.new_folder_in(ui.ctx(), &folder, false);
                }
            }
            None => {}
        }
    }

    pub(super) fn main_ui(&mut self, ui: &mut Ui) {
        if let Some(folder) = self.photo_folder() {
            self.photo_main_ui(ui, &folder);
            return;
        }
        // Path (each part clickable and a drop target), view switch.
        // Anywhere empty in this area: right-click for New (items drawn later sit on top of it).
        let bg = ui.interact(ui.max_rect(), egui::Id::unique("home_bg"), Sense::click());
        let searching = !self.finder.search.trim().is_empty();
        let crumbs = if searching { vec![("Search results".to_string(), None)] } else { self.title() };
        self.section_head_ui(ui, &crumbs, searching);
        if let Some(e) = self.error.clone()
            && house::error_line(ui, &e)
        {
            self.error = None;
        }
        self.uploads.show(ui);
        if !self.finder.search.trim().is_empty() {
            self.filter_chips(ui);
        }
        ui.add_space(house::M);
        if self.bin_view() && self.finder.search.trim().is_empty() {
            self.bin_ui(ui);
            return;
        }
        if self.view == Some(View::Drives) && self.finder.search.trim().is_empty() {
            self.drives_page_ui(ui);
            return;
        }
        if matches!(self.view, Some(View::Drive(..))) && self.finder.search.trim().is_empty() {
            self.drive_bar_ui(ui);
        }
        if self.view == Some(View::Sharing) && self.finder.search.trim().is_empty() {
            self.sharing_ui(ui);
            return;
        }
        if self.view == Some(View::Storage) {
            self.storage_header(ui);
        }
        let (folders, files) = self.contents();
        let ctx = ui.ctx().clone();
        let mut clicked_item = false;
        self.grid.card_sub = files.iter().any(|f| !self.card_sub_text(f).is_empty());
        // Card 234: the grid is fitted ONCE a frame, before the scroll area, to its width less the
        // scroll bar's, whether the bar shows or not. Fitted inside, the width changed with the bar;
        // wider cards are taller, which brought the bar back, so the cards jumped every frame.
        let fit = self.fit_grid(house::grid_width(ui));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let a_folder = matches!(self.view, Some(View::Mine(_) | View::Everyone(_) | View::Shared(Some(_)) | View::Drive(..)));
            if (folders.is_empty() && files.is_empty()) || (a_folder && self.unreachable_shown().is_some()) {
                self.empty_page(ui, a_folder);
            } else {
                self.purge.empty_kind = None;
            }
            let order = self.shown_order();
            let groups = self.shown_groups();
            // Shared with me (card 316): always FOLDERS then FILES, whatever the list/card choice.
            let sections = self.view == Some(View::Shared(None)) && !searching;
            if sections {
                if !folders.is_empty() {
                    house::section_caps(ui, "FOLDERS");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(house::M, house::M);
                        for f in folders.iter() {
                            self.folder_chip(ui, f, &mut clicked_item);
                        }
                    });
                    ui.add_space(house::XL);
                }
                if !files.is_empty() {
                    house::section_caps(ui, "FILES");
                    let typing = self.typing_in_files(&files);
                    self.tile_grid(ui, fit, files.len(), &[], typing, |h, ui, i| h.file_card(ui, &ctx, &files[i], &mut clicked_item));
                }
            } else if (self.list || self.view == Some(View::Storage)) && !order.is_empty() {
                self.list_ui(ui, &order, &groups, &mut clicked_item);
            } else if self.sort.mixed && !matches!(self.view, Some(View::Recent | View::Storage)) {
                // Folders mixed in with files: everything as cards, in the sort's order.
                let fo: HashMap<&str, &FolderRow> = folders.iter().map(|f| (f.path.as_str(), f)).collect();
                let fi: HashMap<&str, &FileRow> = files.iter().map(|f| (f.id.as_str(), f)).collect();
                let typing = self.typing_at(&order);
                self.tile_grid(ui, fit, order.len(), &groups, typing, |h, ui, i| match &order[i] {
                    Item::Folder(p) => {
                        if let Some(f) = fo.get(p.as_str()) {
                            h.folder_card(ui, f, &mut clicked_item);
                        }
                    }
                    Item::File(id) => {
                        if let Some(f) = fi.get(id.as_str()) {
                            h.file_card(ui, &ctx, f, &mut clicked_item);
                        }
                    }
                });
            } else {
                // Grouped: the folders are the first group. Their chips have a height of their own, so the
                // groups of cards start under them.
                let chips = usize::from(!groups.is_empty() && !folders.is_empty());
                if !folders.is_empty() {
                    match groups.first() {
                        Some(g) => self.group_heading(ui, g),
                        None => {
                            house::label(ui, "Folders", "");
                            ui.add_space(house::S);
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(house::M, house::M);
                        for f in folders.iter() {
                            self.folder_chip(ui, f, &mut clicked_item);
                        }
                    });
                    ui.add_space(if groups.is_empty() { house::XL } else { house::M });
                }
                if !files.is_empty() {
                    if groups.is_empty() {
                        house::label(ui, "Files", "");
                        ui.add_space(house::S);
                    }
                    let typing = self.typing_in_files(&files);
                    self.tile_grid(ui, fit, files.len(), &groups[chips..], typing, |h, ui, i| h.file_card(ui, &ctx, &files[i], &mut clicked_item));
                }
            }
            self.search_cut_note(ui);
            self.search_inside_note(ui);
        });
        // Empty space: a click clears the selection; a right-click offers New and Paste (into the
        // folder shown, or your own folder where nothing can be made, e.g. Recent).
        if bg.clicked() && !clicked_item {
            self.selected.clear();
        }
        if !clicked_item {
            crate::house::context_menu(&bg, |ui| {
                house::menu(ui, 260.0);
                if self.view_only_here() {
                    // Card 116: greyed, with the reason (never into my own folder instead).
                    house::menu_row(ui, Some("note_add"), "New spreadsheet", "", false);
                    house::menu_row(ui, Some("description"), "New document", "", false);
                    house::menu_row(ui, Some("create_new_folder"), "New folder", "", false);
                    house::menu_row(ui, Some("content_paste"), "Paste", "", false);
                    super::view_only_note(ui);
                    return;
                }
                let here = self.here();
                let Some(into) = here.clone().or_else(|| self.mine_root().map(str::to_string)) else { return };
                if house::menu_row(ui, Some("note_add"), "New spreadsheet", "", true) {
                    self.open_new(ui.ctx(), NewKind::Spreadsheet, &into);
                }
                if house::menu_row(ui, Some("description"), "New document", "", true) {
                    self.open_new(ui.ctx(), NewKind::Document, &into);
                }
                if self.store.has_slides() && house::menu_row(ui, Some("slideshow"), "New presentation", "", true) {
                    self.open_new(ui.ctx(), NewKind::Presentation, &into);
                }
                if house::menu_row(ui, Some("create_new_folder"), "New folder", "", true) {
                    if here.is_none() {
                        self.navigate(View::Mine(into.clone()));
                    }
                    call(&self.store, &self.inbox, ui.ctx(), Method::Post, format!("api/folders?path={}&name=New%20folder", enc(&into)), None, |b| {
                        Reply::NewFolder(super::chosen_folder::Dir::made(&b))
                    });
                    ui.close();
                }
                house::menu_sep(ui);
                if house::menu_row(ui, Some("content_paste"), "Paste", "Ctrl+V", self.clipboard.is_some() && here.is_some()) {
                    self.paste_into(ui.ctx(), into.clone());
                    ui.close();
                }
            });
        }
    }

    pub(super) fn select_click(&mut self, ui: &Ui, item: &Item, resp: &egui::Response, order: &[Item]) {
        if !(resp.clicked() || resp.secondary_clicked()) {
            return;
        }
        let selected = self.selected.contains(item);
        let m = ui.input(|i| i.modifiers);
        if resp.secondary_clicked() && selected {
        } else if m.command {
            if selected {
                self.selected.retain(|x| x != item);
            } else {
                self.selected.push(item.clone());
            }
            self.anchor = Some(item.clone());
        } else if m.shift
            && let (Some(a), Some(b)) = (self.anchor.as_ref().and_then(|a| order.iter().position(|x| x == a)), order.iter().position(|x| x == item))
        {
            let (lo, hi) = (a.min(b), a.max(b));
            self.selected = order[lo..=hi].to_vec();
        } else {
            self.selected = vec![item.clone()];
            self.anchor = Some(item.clone());
        }
    }

    pub(super) fn order(&self) -> Rc<[Item]> {
        self.shown_order()
    }

    /// Common handling of a folder or file shown anywhere: select, open, drag, menu, drop.
    pub(super) fn interact(&mut self, ui: &mut Ui, item: &Item, resp: &egui::Response, clicked_item: &mut bool) {
        if resp.clicked() || resp.secondary_clicked() || resp.double_clicked() {
            *clicked_item = true;
        }
        house::target(ui.ctx(), &format!("item:{}", self.label_of(item)), resp.rect);
        self.moving_mark(ui, item, resp);
        // Card 177 B2: a click on anything inside a big move says why it can't be changed.
        if resp.clicked()
            && let Some(why) = self.item_path(item).and_then(|p| self.moving_why(&p))
        {
            self.error = Some(why);
        }
        if let Item::File(id) = item {
            // Kanban's old board list named its rows this way; browser tests still find boards by it.
            if self.view == Some(View::Kind("board")) {
                house::target(ui.ctx(), &format!("kanban:open:{id}"), resp.rect);
            }
            self.grid.tile_rects.insert(id.clone(), resp.rect);
        }
        // Only on a click: worked out for every item drawn, this was the whole listing's search
        // and sort once per item per frame (card 184).
        if resp.clicked() || resp.secondary_clicked() {
            let order = self.order();
            self.select_click(ui, item, resp, &order);
        }
        // Every page, app homes included, selects on a click and opens on a double click (card 354;
        // the one-click open of card 149/235 is gone: it left no way to reach Share).
        if resp.double_clicked() {
            self.activate(ui.ctx(), item);
        }
        if resp.drag_started() {
            let set = if self.selected.contains(item) { self.selected.clone() } else { vec![item.clone()] };
            self.selected = set.clone();
            self.dragging = Some(set);
        }
        if let Item::Folder(f) = item
            && self.dragging.as_ref().is_some_and(|d| !d.contains(item))
            && resp.contains_pointer()
        {
            ui.painter().rect_stroke(resp.rect, 8, Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("home_drop"), f.to_string()));
        }
        crate::house::context_menu(resp, |ui| {
            *clicked_item = true;
            self.item_menu(ui, item);
        });
    }

    pub(super) fn folder_chip(&mut self, ui: &mut Ui, f: &FolderRow, clicked_item: &mut bool) {
        let item = Item::Folder(f.into());
        let (cw, _, _) = self.card_dims();
        let (r, resp) = item_slot(ui, vec2(cw, CHIP_H), &item);
        let sel = self.selected.contains(&item);
        let p = ui.painter().clone();
        p.rect_filled(
            r,
            12,
            if sel {
                theme::drive_selection()
            } else if resp.hovered() {
                theme::hover()
            } else {
                theme::drive_surface()
            },
        );
        folder_icon(ui, f, Rect::from_center_size(r.left_center() + vec2(24.0, 0.0), vec2(22.0, 22.0)));
        if f.shared
            && f.colour.is_some()
            && let Some(img) = crate::icons::icon("group")
        {
            img.paint_at(ui, Rect::from_center_size(r.right_center() - vec2(if f.starred { 40.0 } else { 18.0 }, 0.0), vec2(16.0, 16.0)));
        }
        if !self.renaming_ui(ui, &item, Rect::from_min_max(r.min + vec2(44.0, 8.0), r.max - vec2(8.0, 8.0))) {
            let galley = p.layout(self.folder_label(&f.path), FontId::proportional(14.0), theme::text(), cw - 76.0);
            p.galley(egui::pos2(r.left() + 44.0, r.center().y - galley.size().y.min(20.0) / 2.0), galley, theme::text());
        }
        if f.starred
            && let Some(img) = crate::icons::icon("star_fill")
        {
            img.paint_at(ui, Rect::from_center_size(r.right_center() - vec2(18.0, 0.0), vec2(16.0, 16.0)));
        }
        let hover = if self.accounts && f.owner != self.space {
            format!("{} · {}", name_of(&f.path), self.person(&f.owner))
        } else {
            name_of(&f.path).to_string()
        };
        let resp = resp.on_hover_text(hover);
        self.interact(ui, &item, &resp, clicked_item);
    }

    /// A folder the size of a file card (when folders are mixed in with files).
    pub(super) fn folder_card(&mut self, ui: &mut Ui, f: &FolderRow, clicked_item: &mut bool) {
        let item = Item::Folder(f.into());
        let (cw, ch, ph) = self.card_dims();
        let (r, resp) = item_slot(ui, vec2(cw, ch), &item);
        let sel = self.selected.contains(&item);
        let p = ui.painter().clone();
        p.rect_filled(
            r,
            12,
            if sel {
                theme::drive_selection()
            } else if resp.hovered() {
                theme::hover()
            } else {
                theme::drive_surface()
            },
        );
        let pic = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(cw - 16.0, ph - 8.0));
        p.rect_filled(pic, 6, theme::card());
        folder_icon(ui, f, Rect::from_center_size(pic.center(), vec2(64.0, 64.0)));
        let line = Rect::from_min_max(egui::pos2(r.left() + 8.0, r.top() + ph), r.max - vec2(8.0, 4.0));
        folder_icon(ui, f, Rect::from_center_size(egui::pos2(line.left() + 10.0, line.top() + 16.0), vec2(18.0, 18.0)));
        if !self.renaming_ui(ui, &item, Rect::from_min_size(egui::pos2(line.left() + 26.0, line.top() + 4.0), vec2(line.width() - 30.0, 26.0))) {
            let name = one_line(&p, self.folder_label(&f.path), 14.0, theme::text(), line.width() - 52.0);
            p.galley(egui::pos2(line.left() + 28.0, line.top() + 6.0), name, theme::text());
        }
        let (newest, _) = self.folder_stats(&f.path);
        if self.vo.dates {
            let sub = if newest > 0 { format!("Folder · {}", ago(newest)) } else { "Folder".into() };
            p.text(egui::pos2(line.left() + 28.0, line.top() + 36.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.0), theme::text_dim());
        }
        let resp = if pointer_on(ui, r) { resp.on_hover_text(self.folder_label(&f.path)) } else { resp };
        self.interact(ui, &item, &resp, clicked_item);
    }

    pub(super) fn file_card(&mut self, ui: &mut Ui, ctx: &egui::Context, f: &FileRow, clicked_item: &mut bool) {
        let item = Item::File(f.id.clone());
        let kind = kind_icon(&f.name);
        let (cw, ch, ph) = self.card_dims();
        let (r, resp) = item_slot(ui, vec2(cw, ch), &item);
        if ui.is_rect_visible(r) {
            self.want_thumb(ctx, f);
        }
        let sel = self.selected.contains(&item);
        let p = ui.painter().clone();
        p.rect_filled(
            r,
            12,
            if sel {
                theme::drive_selection()
            } else if resp.hovered() {
                theme::hover()
            } else {
                theme::drive_surface()
            },
        );
        // The picture, on the card colour (white in light), in the top part.
        let pic = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(cw - 16.0, ph - 8.0));
        p.rect_filled(pic, 6, theme::card());
        match self.thumbs.get(&f.id).map(|(_, t)| t) {
            Some(Thumb::Ready(tex)) if self.vo.previews && file_kind(&f.name) == "video" => {
                let size = tex.size_vec2();
                let scale = (pic.width() / size.x).max(pic.height() / size.y);
                let visible = vec2(pic.width() / (size.x * scale), pic.height() / (size.y * scale));
                let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), visible);
                rounded_image(&p, tex.id(), pic, uv, 6);
            }
            Some(Thumb::Ready(tex)) if self.vo.previews => {
                // The picture's full width (columns A to L, as Drive shows), cut off at the bottom.
                let tw = tex.size_vec2();
                let scale = pic.width() / tw.x;
                let uv = Rect::from_min_max(
                    egui::pos2(0.0, 0.0),
                    egui::pos2((pic.width() / (tw.x * scale)).min(1.0), (pic.height() / (tw.y * scale)).min(1.0)),
                );
                rounded_image(&p, tex.id(), pic, uv, 6);
            }
            _ => {
                if let Some(img) = crate::icons::icon(kind) {
                    img.paint_at(ui, Rect::from_center_size(pic.center(), vec2(48.0, 48.0)));
                }
            }
        }
        p.rect_stroke(pic, 6, Stroke::new(1.0, theme::divider()), egui::StrokeKind::Inside);
        let line = Rect::from_min_max(egui::pos2(r.left() + 8.0, r.top() + ph), r.max - vec2(8.0, 4.0));
        if let Some(img) = crate::icons::icon(kind) {
            img.paint_at(ui, Rect::from_center_size(egui::pos2(line.left() + 10.0, line.top() + 16.0), vec2(18.0, 18.0)));
        }
        if !self.renaming_ui(ui, &item, Rect::from_min_size(egui::pos2(line.left() + 26.0, line.top() + 4.0), vec2(line.width() - 30.0, 26.0))) {
            let name = one_line(&p, shown_name(&f.name).to_string(), 14.0, theme::text(), line.width() - 52.0 - mark_room(&p, &f.name));
            let end = line.left() + 28.0 + name.size().x;
            p.galley(egui::pos2(line.left() + 28.0, line.top() + 6.0), name, theme::text());
            template_mark(ui, &f.name, end, line.top() + 16.0, theme::text_dim());
        }
        if f.starred
            && let Some(img) = crate::icons::icon("star_fill")
        {
            img.paint_at(ui, Rect::from_center_size(egui::pos2(line.right() - 10.0, line.top() + 16.0), vec2(16.0, 16.0)));
        }
        let sub = self.card_sub_text(f);
        let has_sub = !sub.is_empty();
        if has_sub {
            // Cut to the card's width: a long snippet must not run past the card.
            let g = one_line(&p, sub, 12.0, theme::text_dim(), line.width() - 52.0);
            p.galley(egui::pos2(line.left() + 28.0, line.top() + 36.0 - g.size().y / 2.0), g, theme::text_dim());
        }
        if f.shared
            && let Some(img) = crate::icons::icon("group")
        {
            // Without a second line the shared mark sits on the name line, left of the star.
            let (x, y) = if has_sub { (line.right() - 10.0, line.top() + 36.0) } else { (line.right() - 30.0, line.top() + 16.0) };
            img.paint_at(ui, Rect::from_center_size(egui::pos2(x, y), vec2(14.0, 14.0)));
        }
        let resp = if pointer_on(ui, r) { resp.on_hover_text(&f.name) } else { resp };
        self.interact(ui, &item, &resp, clicked_item);
    }

    /// A file card's second line: the date line (when shown), a search snippet, or the owner's name; empty when none applies.
    pub(super) fn card_sub_text(&self, f: &FileRow) -> String {
        if let Some(line) = self.drive_row_line(f).or_else(|| self.in_folder_line(f)) {
            return line;
        }
        match (&self.view, f.opened) {
            (Some(View::Recent), Some(t)) if self.vo.dates => format!("You opened {}", ago(t)),
            _ if self.found_snippet(&f.id).is_some() => self.found_snippet(&f.id).unwrap_or_default().to_string(),
            _ if self.accounts && f.owner != self.space && !self.vo.dates => self.person(&f.owner),
            _ if self.accounts && f.owner != self.space => format!("{} · {}", self.person(&f.owner), ago(f.modified)),
            _ if !self.vo.dates => String::new(),
            _ => format!("Modified {}", ago(f.modified)),
        }
    }

    /// One-part head for tests and pages without a path: `title` as the page name.
    #[cfg(test)]
    pub(super) fn scope_row(&mut self, ui: &mut Ui, title: &str, searching: bool) {
        self.section_head_ui(ui, &[(title.to_string(), None)], searching);
    }

    /// The top section (card 250, shared part `starbase_design::ui::section_head`): row 1 is
    /// back, forward, up (× for search results) and the path; row 2 is the page's own things
    /// (a folder: [Share │ access], Include subfolders, the count) with Sort and the view pill on
    /// the right. A view-only folder gets the note, a blocked Share its reason, under the rows.
    /// Targets `drive:head:<part>` plus the older names (`drive:nav:arrow_back`, `drive:share`,
    /// `drive:head:chip`, `drive:head:title`, `drive:scope:count`, `Sort`, `List`, `Grid`, `drive:viewbar`).
    pub(super) fn section_head_ui(&mut self, ui: &mut Ui, crumbs: &[(String, Option<View>)], searching: bool) {
        use crate::foldertree::{Access, Load};
        use starbase_design::ui::{HeadIcons, HeadItem, HeadSelection, RowAction, SectionHead};
        let icon = crate::icons::icon;
        let top = match self.view.as_ref() {
            Some(View::Mine(p) | View::Shared(Some(p)) | View::Everyone(p) | View::Drive(_, p)) if !searching => Some(p.clone()),
            _ => None,
        };
        let mut left = Vec::new();
        // Card 339: the test snapshot is built only while a test or kit is attached.
        let snapping = crate::hookgate::on();
        let mut snap = serde_json::json!({});
        let (mut note, mut reason, mut share_top) = (None, None, None);
        // A shared drive is not a personal folder: no owner line and no Share (card 303).
        let in_drive = matches!(self.view, Some(View::Drive(..)));
        if let Some(top) = top.as_ref() {
            let (access, load) = self.shown_state();
            if load != Load::Failed {
                let (here, all) = self.scope_counts(top);
                let why = crate::foldertree::share_blocked(access, load);
                let owner = (access == Access::CanView && !in_drive).then(|| self.folder_owner(top));
                let subfolders = self.has_subfolders(top);
                let on = subfolders && self.scope() == crate::foldertree::Scope::WithSubfolders;
                if self.accounts && !in_drive {
                    left.push(HeadItem::Share { access: access.chip_word(), access_icon: icon(access.icon()), can: why.is_none() });
                    share_top = Some(top.clone());
                }
                left.push(HeadItem::Switch { on, enabled: subfolders, tip: (!subfolders).then(|| "This folder has no subfolders".to_string()) });
                let extra = all.saturating_sub(here);
                let noun = ("item", "items");
                // Count what is shown (card 250): with the switch on, the list's own rows.
                let (fo, fi) = self.contents();
                let in_top = fo.iter().filter(|f| parent_of(&f.path) == top.as_str()).count() + fi.iter().filter(|f| f.folder == *top).count();
                let (n, from_sub) = head_count(on, here, (fo.len() + fi.len()) as u64, in_top as u64);
                let (full, short, longest) = if !on && crate::foldertree::is_empty(here, Some(all)) {
                    let e = "Empty folder".to_string();
                    (e.clone(), e.clone(), e)
                } else {
                    let (f, s) = starbase_design::ui::section_head::count_words(n, from_sub, noun);
                    let (l, _) = starbase_design::ui::section_head::count_words(all.max(here).max(n), Some(extra.max(from_sub.unwrap_or(0))), noun);
                    // A folder I can only view names its owner on the count (a removed account is said so).
                    let who = owner.as_ref().map(|o| format!(" · owner {}", o.as_deref().filter(|o| !o.is_empty()).unwrap_or("(removed account)")));
                    let who = who.unwrap_or_default();
                    (format!("{f}{who}"), format!("{s}{who}"), format!("{l}{who}"))
                };
                if snapping {
                    snap = serde_json::json!({
                        "chip": access.chip_word(),
                        "count": full,
                        "switch": {"on": on, "enabled": subfolders, "subfolders": subfolders},
                        "share": (self.accounts && !in_drive).then_some(why.is_none()),
                    });
                }
                left.push(HeadItem::Count { full, short, longest });
                note = owner.as_ref().map(|o| crate::foldertree::view_note(o.as_deref()));
                // No Share on a drive page, so no "why Share is off" line either.
                reason = if in_drive { None } else { why };
            }
        } else if let Some(View::Kind(kind)) = self.view
            && !searching
        {
            // An app home (card 250): card 248's New pill, then the count, on row 2's left.
            let (slug, label, enabled) = kind_new_parts(kind, self.store.has_slides());
            if self.mine_root().is_some() {
                left.push(HeadItem::New { slug: slug.into(), label: label.into(), enabled });
            }
            let (fo, fi) = self.contents();
            let (full, short) = starbase_design::ui::section_head::count_words((fo.len() + fi.len()) as u64, None, kind_noun(kind));
            if snapping {
                snap = serde_json::json!({ "count": full, "new": label });
            }
            left.push(HeadItem::Count { longest: full.clone(), full, short });
        } else if self.bin_view() && !searching {
            // Bin's own page items (card 250): its count line and Empty bin.
            let meta = if self.bin_ready() { house::bin_meta(self.bin_rows().len()) } else { house::bin_kept() };
            if snapping {
                snap = serde_json::json!({ "count": meta });
            }
            left.push(HeadItem::Count { full: meta.clone(), short: meta.clone(), longest: meta });
            let may = self.bin_purge_allowed();
            let tip = (!may).then(|| drives::DRIVE_BIN_MANAGER_ONLY.to_string());
            if snapping {
                snap["action_reason"] = serde_json::json!(tip);
            }
            left.push(HeadItem::Action { label: "Empty bin".into(), enabled: !self.bin_rows().is_empty() && may, tip });
        } else if !matches!(self.view, Some(View::Kind(_) | View::Bin | View::DriveBin(_) | View::Drives | View::Sharing | View::Storage)) {
            // Starred, Recent, Shared with me, search results: the count of what the page lists.
            let (fo, fi) = self.contents();
            let n = (fo.len() + fi.len()) as u64;
            let noun = match (&self.view, searching) {
                (_, true) => ("result", "results"),
                (Some(View::Starred), _) => ("starred", "starred"),
                _ => ("item", "items"),
            };
            let (full, short) = starbase_design::ui::section_head::count_words(n, None, noun);
            if snapping {
                snap = serde_json::json!({ "count": full });
            }
            left.push(HeadItem::Count { longest: full.clone(), full, short });
        }
        let sort = self.sort_works().then(|| ["Name", "Date modified", "Size"].get(self.sort.sort_by as usize).unwrap_or(&"Name").to_string());
        let view = (self.view != Some(View::Storage)).then_some(if self.list { 0 } else { 1 });
        let path: Vec<String> = crumbs.iter().map(|c| c.0.clone()).collect();
        let nav = [!self.back.is_empty(), !self.forward.is_empty(), self.up_view().is_some()];
        let head = SectionHead {
            id: "drive".into(),
            path: path.clone(),
            nav,
            clear: searching,
            left,
            sort: sort.clone(),
            view,
            menus: Vec::new(),
            selection: None,
        };
        // Ticked items (card 250): Esc clears them; row 2 becomes the selection bar.
        let ctx0 = ui.ctx().clone();
        // Not while a name is being typed: that Esc cancels the rename (card 286; it cleared the
        // selection first and left the name box open, unfocused).
        if !self.selected.is_empty()
            && self.renaming.is_none()
            && ctx0.memory(|m| m.focused().is_none())
            && !egui::Popup::is_any_open(&ctx0)
            && ctx0.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.selected.clear();
        }
        let sel_rules = self.sel_rules();
        let sel_in_drive = !self.selected.is_empty()
            && self.selected.iter().any(|i| !self.may_share_item(i) && self.item_path(i).is_some_and(|p| super::drives::drive_id_of(&p).is_some()));
        let mut head = head;
        if !self.selected.is_empty() {
            // A drive file is shared through the drive's members: the bar has no Share for it at all
            // (hidden like the right-click menu, not greyed).
            let actions = sel_rules
                .iter()
                .filter(|(a, _, _)| !(sel_in_drive && matches!(a, SelAct::Share)))
                .map(|&(a, enabled, tip)| {
                    (a.name().to_string(), RowAction { icon: icon(a.icon()), label: a.label().into(), enabled, tip: tip.map(str::to_string) })
                })
                .collect();
            head.selection = Some(HeadSelection { count: format!("{} selected", self.selected.len()), actions });
        }
        let icons = HeadIcons {
            back: icon("arrow_back"),
            forward: icon("arrow_forward"),
            up: icon("arrow_upward"),
            clear: icon("close"),
            share: icon("share"),
            sort: icon("sort"),
            list: icon("view_list"),
            grid: icon("grid_view"),
            folder: icon("folder"),
            play: None,
            menus: Vec::new(),
        };
        let narrow = ui.ctx().content_rect().width() < crate::foldertree::DRAWER_BELOW;
        let out = starbase_design::ui::section_head(ui, theme::look(), icons, head, |ui| {
            // Narrow window: the folders live in the "Menu" drawer (shared with Photos).
            if narrow {
                let before = self.view.clone();
                let mut open = self.grid.menu_open;
                crate::foldertree::drawer_ui(ui, "drive", &mut open, |ui, room| self.left_ui(ui, room));
                self.grid.menu_open = open && self.view == before;
            }
        });
        let ctx = ui.ctx().clone();
        for (name, r) in &out.targets {
            house::target(&ctx, &format!("drive:head:{name}"), *r);
            let old = match name.as_str() {
                "action" if self.bin_view() => "bin:empty".to_string(),
                "count" if self.bin_view() => "bin:meta".to_string(),
                "back" => "drive:nav:arrow_back".to_string(),
                "forward" => "drive:nav:arrow_forward".to_string(),
                "up" => "drive:nav:arrow_upward".to_string(),
                "share" => "drive:share".to_string(),
                "access" => "drive:head:chip".to_string(),
                "count" => "drive:scope:count".to_string(),
                "more" => "drive:crumb:more".to_string(),
                "path" => "drive:crumbs".to_string(),
                "toolbar" => "drive:viewbar".to_string(),
                "new" if self.view == Some(View::Kind("board")) => {
                    house::target(&ctx, "kanban:new-board", *r);
                    "kind:new".to_string()
                }
                "new" => "kind:new".to_string(),
                "sort" => "Sort".to_string(),
                "view:list" => "List".to_string(),
                "view:grid" => "Grid".to_string(),
                n if n.starts_with("menu:") => n["menu:".len()..].to_string(),
                "view:more" => format!("{} options", if self.list { "List" } else { "Grid" }),
                _ => continue,
            };
            house::target(&ctx, &old, *r);
        }
        for (i, r) in &out.crumb_rects {
            house::target(&ctx, &format!("drive:crumb:{i}"), *r);
            let folder = match &crumbs[*i].1 {
                Some(View::Mine(p) | View::Everyone(p)) if !p.is_empty() => Some(p.clone()),
                Some(View::Shared(Some(p))) => Some(p.clone()),
                _ => None,
            };
            if self.dragging.is_some()
                && ctx.pointer_hover_pos().is_some_and(|p| r.contains(p))
                && let Some(f) = folder
            {
                ui.painter().rect_stroke(*r, 6, Stroke::new(2.0, ACCENT), egui::StrokeKind::Outside);
                ctx.data_mut(|m| m.insert_temp(egui::Id::unique("home_drop"), f));
            }
        }
        if out.sel_clear {
            self.selected.clear();
        }
        if let Some((a, true, _)) = out.sel_action.and_then(|i| sel_rules.get(i).copied()) {
            self.run_sel(&ctx, a);
        }
        if out.new
            && let Some(View::Kind(kind)) = self.view
        {
            self.kind_new(&ctx, kind);
        }
        if out.back {
            self.go_back();
        }
        if out.forward {
            self.go_forward();
        }
        if out.up {
            self.go_up();
        }
        if out.clear {
            self.finder.search.clear();
            self.filters = Default::default();
        }
        if let Some(v) = out.crumb.and_then(|i| crumbs.get(i)).and_then(|c| c.1.clone()) {
            self.navigate(v);
        }
        if out.action && self.bin_view() && self.bin_purge_allowed() {
            self.open_purge(None);
        }
        if out.switch {
            self.lazy.scope_all = !self.lazy.scope_all;
            self.store.set_setting("tree_scope_drive", if self.lazy.scope_all { "all" } else { "this" });
        }
        if let Some(r) = out.sort {
            let r = r.on_hover_text(self.sort_words());
            egui::Popup::menu(&r).show(|ui| self.sort_menu_body(ui));
        }
        match out.view {
            Some(0) => {
                self.list = true;
                self.store.set_setting("starsheets_home_list", "1");
                self.photos.set_on(&self.store, false);
            }
            Some(_) => {
                self.list = false;
                self.store.set_setting("starsheets_home_list", "0");
                self.photos.set_on(&self.store, false);
            }
            None => {}
        }
        if let Some(m) = out.view_more.as_ref() {
            if self.list { self.list_menu(m) } else { self.grid_menu(m) }
        }
        if out.share
            && let Some(top) = share_top.as_ref()
        {
            self.open_share(ui.ctx(), &Item::Folder(self.dir(top)), &self.folder_label(top));
        }
        if let Some(n) = note.as_ref() {
            ui.add_space(house::S);
            let r = starbase_design::ui::notice_strip(ui, theme::look(), icon("visibility"), n);
            house::target(&ctx, "drive:head:note", r.rect);
        }
        let disk_full = self.disk_full_shown();
        if disk_full {
            ui.add_space(house::S);
            let r = starbase_design::ui::notice_strip(ui, theme::look(), icon("warning"), DISK_FULL);
            house::target(&ctx, "drive:head:full", r.rect);
        }
        let backups = self.backup_notice_ui(ui);
        if let Some(why) = reason {
            let t = if note.is_some() { format!("Share is off: {}.", why.to_lowercase()) } else { why.to_string() };
            let r = ui.label(RichText::new(t).size(house::NOTE).color(theme::text_dim()));
            house::target(&ctx, "drive:share:why", r.rect);
        }
        if snapping && let Some(o) = snap.as_object_mut() {
            o.insert("title".into(), serde_json::json!(path.last()));
            o.insert("path".into(), serde_json::json!(path));
            o.insert("nav".into(), serde_json::json!(nav));
            o.insert("sort".into(), serde_json::json!(sort));
            o.insert("view".into(), serde_json::json!(view.map(|v| if v == 0 { "list" } else { "grid" })));
            o.insert("level".into(), serde_json::json!(out.level));
            o.insert("wrapped".into(), serde_json::json!(out.wrapped));
            o.insert("fold".into(), serde_json::json!(out.fold.word()));
            o.insert("note".into(), serde_json::json!(note));
            o.insert("reason".into(), serde_json::json!(reason));
            o.insert("disk_full".into(), serde_json::json!(disk_full));
            o.insert("backups".into(), serde_json::json!(backups));
            let acts: Vec<_> = sel_rules
                .iter()
                .filter(|(a, _, _)| !(sel_in_drive && matches!(a, SelAct::Share)))
                .map(|(a, on, _)| serde_json::json!({ "name": a.name(), "enabled": on }))
                .collect();
            o.insert(
                "selection".into(),
                if self.selected.is_empty() { serde_json::Value::Null } else { serde_json::json!({ "count": self.selected.len(), "actions": acts }) },
            );
            o.insert("selection_log".into(), serde_json::json!(self.sel_log));
        }
        if snapping {
            crate::hookgate::built();
            self.head_shown = snap;
        }
    }

    /// Whether the page shown may miss files because the server's disk is full. Not in the Bin,
    /// which is complete, and where room is made.
    fn disk_full_shown(&self) -> bool {
        match &self.view {
            _ if self.bin_view() => false,
            Some(View::Drives | View::Sharing | View::Storage) => false,
            Some(View::Mine(p)) if super::in_extra(p) => self.lazy.disk_full_in.contains(p),
            _ => self.lazy.disk_full,
        }
    }

    /// With "Include subfolders" on, a file from a subfolder says where it is: "In Raw › 2024".
    pub(super) fn in_folder_line(&self, f: &FileRow) -> Option<String> {
        if !self.lazy.scope_all || !self.finder.search.trim().is_empty() {
            return None;
        }
        let top = match self.view.as_ref()? {
            View::Mine(p) | View::Shared(Some(p)) | View::Everyone(p) | View::Drive(_, p) => p,
            _ => return None,
        };
        sub_folder_line(top, &f.folder)
    }

    /// Under search results cut short at `SEARCH_SHOWN`: how many matched, and to type more
    /// (card 184). Target `home:search_more`.
    fn search_cut_note(&self, ui: &mut Ui) {
        let (fo, fi) = self.finder.search_matches.get();
        if self.finder.search.trim().is_empty() || (fo <= super::SEARCH_SHOWN && fi <= super::SEARCH_SHOWN) {
            return;
        }
        ui.add_space(house::L);
        // With more files to look inside, how many match in all isn't known.
        let least = if self.inside() == super::search::Inside::Enough { "at least " } else { "" };
        let r = ui
            .label(
                RichText::new(format!("Showing the first {} of {least}{} matches. Type more to narrow it down.", super::SEARCH_SHOWN, fo.max(fi)))
                    .size(house::NOTE)
                    .color(theme::text_dim()),
            )
            .rect;
        house::target(ui.ctx(), "home:search_more", r);
    }

    /// The words around the match inside this file, while a search that found text in it is shown.
    pub(super) fn found_snippet(&self, id: &str) -> Option<&str> {
        let q = self.finder.search.trim();
        if q.is_empty() || self.finder.found_for != q {
            return None;
        }
        self.finder.found.get(id).map(String::as_str).filter(|s| !s.is_empty())
    }

    /// `typing_at` for a list of files only, without building a key per file (card 337).
    fn typing_in_files(&self, files: &[FileRow]) -> Option<usize> {
        let Item::File(id) = &self.renaming.as_ref().filter(|r| r.2)?.0 else { return None };
        files.iter().position(|f| f.id == *id)
    }

    /// Where in `order` a name is waiting to be typed (a new folder): it is always drawn.
    fn typing_at(&self, order: &[Item]) -> Option<usize> {
        self.renaming.as_ref().filter(|r| r.2).and_then(|r| order.iter().position(|x| *x == r.0))
    }

    /// Card 231: fit the chosen size's range of card widths to a grid `avail` wide and remember
    /// it for the cards drawn next: (columns, card width, card height). Called once a frame, before
    /// the scroll area (card 234), so the folder chips and the files share one size.
    fn fit_grid(&mut self, avail: f32) -> (usize, f32, f32) {
        let (per, w, h, pic) = self.vo.card_fit(self.vo.dates || self.grid.card_sub, avail);
        self.grid.card = Some((w, h, pic));
        #[cfg(test)]
        self.grid.fit_log.push((avail, per, w));
        (per, w, h)
    }

    /// The card width, height and picture height in use (as last fitted; the size's smallest
    /// before any grid is laid out).
    pub(super) fn card_dims(&self) -> (f32, f32, f32) {
        let (w, _, pic) = self.grid.card.unwrap_or_else(|| self.vo.card_with(true));
        // The height follows whether cards carry a second line now.
        let (_, h0, pic0) = self.vo.card_with(self.vo.dates || self.grid.card_sub);
        (w, pic + h0 - pic0, pic)
    }

    /// Card 191: `n` cards of one size in rows that wrap, as `horizontal_wrapped` lays them out,
    /// but only the rows on screen are drawn (the rest is empty space of the same height), so a
    /// folder of 5,000 files scrolls smoothly. `typing`: a card that must be drawn (scrolled to).
    /// `fit`: the frame's [`Self::fit_grid`] (columns, card width, card height). `groups`: the headings
    /// the cards stand under, in order (card 616); none = one plain grid.
    fn tile_grid(
        &mut self,
        ui: &mut Ui,
        fit: (usize, f32, f32),
        n: usize,
        groups: &[Group],
        typing: Option<usize>,
        mut draw: impl FnMut(&mut Self, &mut Ui, usize),
    ) {
        let gap = house::M;
        let (per, cw, ch) = fit;
        debug_assert!(per as f32 * cw + gap * (per as f32 - 1.0) <= ui.available_width() + 0.5, "a row fits inside the scroll bar");
        let blocks = blocks(groups, n, per, ch + gap);
        let seen = lines_on_screen(ui, &blocks, 2, typing, vec2(cw, ch));
        self.grid.rows_drawn = seen.len();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            ui.add_space(blocks.y(seen.start));
            for line in seen.clone() {
                match blocks.line(line) {
                    Line::Heading(g) => self.group_heading(ui, &groups[g]),
                    Line::Row(items) => {
                        ui.horizontal(|ui| {
                            for i in items {
                                draw(self, ui, i);
                            }
                        });
                    }
                }
            }
            ui.add_space(blocks.height() - blocks.y(seen.end));
        });
    }

    /// One heading of a grouped page, exactly [`LIST_HEADING_H`] high: the cards or rows follow at once.
    fn group_heading(&self, ui: &mut Ui, group: &Group) {
        let r = starbase_design::ui::list_heading(ui, theme::look(), &group.words, Some(group.n));
        ui.add_space(-ui.spacing().item_spacing.y);
        house::target(ui.ctx(), &format!("group:{}", group.words), r);
    }

    /// The rows of the list, under their headings when `groups` has any (in the order of `order`).
    pub(super) fn list_ui(&mut self, ui: &mut Ui, order: &[Item], groups: &[Group], clicked_item: &mut bool) {
        let w = ui.available_width() - 8.0;
        let (h, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
        let storage = self.view == Some(View::Storage);
        // The columns chosen in List ▾ (viewopts.rs); drag the left edge of one to resize it.
        let cols = self.vo.layout(&self.list_have(), w);
        let name_w = cols[0].2;
        for &(key, x, cw) in &cols {
            ui.painter().text(
                h.left_center() + vec2(x + if key == "name" { 44.0 } else { 0.0 }, 0.0),
                Align2::LEFT_CENTER,
                super::viewopts::col_label(key, storage),
                FontId::proportional(13.0),
                theme::text_dim(),
            );
            if key == "name" {
                continue;
            }
            let edge = Rect::from_center_size(egui::pos2(h.left() + x - 6.0, h.center().y), vec2(10.0, h.height()));
            let r = ui.interact(edge, egui::Id::unique(("home_col_edge", key)), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            house::target(ui.ctx(), &format!("List column edge {}", super::viewopts::col_label(key, storage)), edge);
            if r.hovered() || r.dragged() {
                ui.painter().vline(edge.center().x, h.y_range(), Stroke::new(2.0, theme::divider()));
            }
            if r.dragged() {
                // Left makes this column wider (and Name narrower), never past either's minimum.
                let most = cw + (name_w - super::viewopts::NAME_MIN).max(0.0);
                self.vo.set_width(key, (cw - r.drag_delta().x).clamp(super::viewopts::COL_MIN, most.max(super::viewopts::COL_MIN)));
            }
            if r.drag_stopped() {
                self.vo.save(&self.store);
            }
        }
        ui.painter().hline(h.x_range(), h.bottom(), Stroke::new(1.0, theme::divider()));
        // Card 191: only the rows on screen (and a few either side) are built and drawn; the
        // others are empty space of the same height, so a folder of 5,000 files scrolls smoothly.
        let step = ROW + ui.spacing().item_spacing.y;
        let blocks = blocks(groups, order.len(), 1, step);
        // A name being typed (a new folder) is always on screen: scroll to it if it is not.
        let seen = lines_on_screen(ui, &blocks, 4, self.typing_at(order), vec2(w, ROW));
        self.grid.rows_drawn = seen.len();
        ui.add_space(blocks.y(seen.start));
        for line in seen.clone() {
            match blocks.line(line) {
                Line::Heading(g) => self.group_heading(ui, &groups[g]),
                Line::Row(items) => self.list_rows(ui, &order[items], &cols, w, clicked_item),
            }
        }
        ui.add_space(blocks.height() - blocks.y(seen.end));
    }

    /// These rows of the list, `w` wide, with the columns `cols` (key, x, width).
    fn list_rows(&mut self, ui: &mut Ui, items: &[Item], cols: &[(&'static str, f32, f32)], w: f32, clicked_item: &mut bool) {
        let storage = self.view == Some(View::Storage);
        let name_w = cols[0].2;
        let x_of = |key: &str| cols.iter().find(|c| c.0 == key).map(|c| (c.1, c.2));
        let rows: Vec<ListRow> = items
            .iter()
            .filter_map(|item| match item {
                Item::Folder(p) => self.folder(p).map(|f| {
                    let (newest, size) = self.folder_stats(&f.path);
                    ListRow {
                        item: item.clone(),
                        name: self.folder_label(&f.path),
                        icon: if f.shared { "folder_shared" } else { "folder" },
                        owner: f.owner.clone(),
                        modified: newest,
                        size: Some(size),
                        starred: f.starred,
                    }
                }),
                Item::File(id) => self.file(id).map(|f| ListRow {
                    item: item.clone(),
                    name: f.name.clone(),
                    icon: kind_icon(&f.name),
                    owner: f.owner.clone(),
                    modified: f.modified,
                    size: Some(f.size),
                    starred: f.starred,
                }),
            })
            .collect();
        for ListRow { item, name, icon, owner, modified, size, starred } in rows {
            let drive_line = match &item {
                Item::File(id) => self.file(id).and_then(|f| self.drive_row_line(f)),
                Item::Folder(_) => None,
            };
            let snippet = match &item {
                Item::File(id) => drive_line
                    .clone()
                    .or_else(|| self.found_snippet(id).map(str::to_string))
                    .or_else(|| self.file(id).and_then(|f| self.in_folder_line(f))),
                Item::Folder(_) => None,
            };
            let (r, resp) = item_slot(ui, vec2(w, ROW), &item);
            let p = ui.painter().clone();
            let is_selected = self.selected.contains(&item);
            let dim = list_row_dim(is_selected);
            if let Some(fill) = list_row_fill(is_selected, resp.hovered()) {
                p.rect_filled(r, 6, fill);
            }
            let icon_rect = Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), vec2(20.0, 20.0));
            match &item {
                Item::Folder(p) if let Some(f) = self.folder(p).cloned() => folder_icon(ui, &f, icon_rect),
                _ => {
                    if let Some(img) = crate::icons::icon(icon) {
                        img.paint_at(ui, icon_rect);
                    }
                }
            }
            let mut resp = resp;
            if !self.renaming_ui(ui, &item, Rect::from_min_size(r.min + vec2(40.0, 5.0), vec2(name_w - 48.0, ROW - 10.0))) {
                // Cut short with "…" before the next column (the full name on hover), ★ after it.
                let room = name_w - 44.0 - house::L - if starred { 24.0 } else { 0.0 };
                let shown = if matches!(item, Item::File(_)) { shown_name(&name) } else { &name };
                let marked = if matches!(item, Item::File(_)) { name.as_str() } else { "" };
                let galley = one_line(&p, shown.to_string(), 14.0, theme::text(), room - mark_room(&p, marked));
                let at = r.left_center() + vec2(44.0, -galley.size().y / 2.0);
                let end = template_mark(ui, marked, at.x + galley.size().x, r.center().y, dim);
                if galley.elided {
                    resp = resp.on_hover_text(&name);
                }
                p.galley(at, galley, theme::text());
                let star_room = if starred { 24.0 } else { 0.0 };
                if starred {
                    p.text(egui::pos2(end + 8.0, r.center().y), Align2::LEFT_CENTER, "★", FontId::proportional(14.0), theme::text());
                }
                // "@ name": that person mentioned you in a comment (gone once you open the file).
                if let Item::File(id) = &item
                    && let Some(f) = self.file(id).filter(|f| !f.mentioned_by.is_empty())
                {
                    let text = format!("@ {} mentioned you", self.person(&f.mentioned_by));
                    p.text(egui::pos2(end + 8.0 + star_room, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(12.0), house::BLUE);
                } else if let Some(s) = snippet {
                    // A match inside the file: the words around it, dim, after the name.
                    let mut x = end + if starred { 30.0 } else { 14.0 };
                    if drive_line.is_some()
                        && let Some(img) = crate::icons::icon("folder_shared")
                    {
                        // The drive icon before "in <drive>" (card 303 7b).
                        img.paint_at(ui, Rect::from_center_size(egui::pos2(x + 7.0, r.center().y), vec2(14.0, 14.0)));
                        x += 20.0;
                    }
                    let left = r.left() + room + 44.0 - x;
                    if left > 40.0 {
                        let g = one_line(&p, s, 12.0, dim, left);
                        p.galley(egui::pos2(x, r.center().y - g.size().y / 2.0), g, dim);
                    }
                }
            }
            let owner_col = x_of("owner");
            if storage && let Some((ox, ow)) = owner_col {
                let place = match &item {
                    Item::File(id) => self.file(id).map(|f| f.folder.clone()).unwrap_or_default(),
                    Item::Folder(_) => String::new(),
                };
                let place =
                    if self.accounts { place.strip_prefix(self.space.as_str()).unwrap_or(&place).trim_start_matches('/').to_string() } else { place };
                let place = if place.is_empty() { "My files".to_string() } else { place };
                let place = one_line(&p, place, 13.0, dim, ow - house::M);
                p.galley(r.left_center() + vec2(ox, -7.0), place, dim);
            } else if let Some((ox, ow)) = owner_col {
                let who = one_line(&p, self.person(&owner), 13.0, dim, ow - house::M);
                p.galley(r.left_center() + vec2(ox, -who.size().y / 2.0), who, dim);
            }
            // Each column cut short before the next one.
            let cell = |key: &str, text: String| {
                if let Some((x, cw)) = x_of(key) {
                    let g = one_line(&p, text, 13.0, dim, cw - house::M);
                    p.galley(r.left_center() + vec2(x, -g.size().y / 2.0), g, dim);
                }
            };
            if modified > 0 {
                cell("modified", ago(modified));
            }
            cell("type", super::viewopts::type_label(&item, &name).to_string());
            if let Some(s) = size {
                cell("size", size_text(s));
            }
            self.interact(ui, &item, &resp, clicked_item);
        }
    }

    /// The rename box over `rect` if `item` is being renamed; true when it is.
    pub(super) fn renaming_ui(&mut self, ui: &mut Ui, item: &Item, rect: Rect) -> bool {
        let Some((ritem, text, focus)) = self.renaming.as_mut().filter(|(r, ..)| r == item) else { return false };
        // A child Ui, not scope_builder: drawn over the card or row at an offset, it must not move
        // the parent's layout cursor (that lifted a new folder a few pixels above the others on
        // its row, to-do 3 row 15).
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        house::form_style(&mut child);
        let te = child.add_sized(rect.size(), house::field(&mut starbase_design::half_written::WindowField(text), house::BODY));
        if *focus {
            te.request_focus();
            // The whole name is selected, so typing replaces it (as in Drive).
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), te.id) {
                let n = text.chars().count();
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
                st.store(ui.ctx(), te.id);
            } else {
                // The state exists from the box's first frame on: select on the next one.
                ui.ctx().request_repaint();
                return true;
            }
            *focus = false;
        }
        if te.lost_focus() {
            let (ritem, text) = (ritem.clone(), text.trim().to_string());
            let commit = !ui.input(|i| i.key_pressed(Key::Escape));
            // The Enter that names it must not also open the folder (the home screen's keys run
            // after this and would see it with nothing focused).
            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
            self.renaming = None;
            let naming = matches!(&ritem, Item::Folder(p) if self.just_made.as_ref() == Some(&**p));
            self.just_made = None;
            if commit && !text.is_empty() {
                self.commit_rename(ui.ctx(), &ritem, &text, naming);
            }
        }
        true
    }

    /// Renames a file or folder (undoable, undo.rs): the card's name box and the folder tree's
    /// in-place rename (card 229) both end here. `naming` joins a just-made folder's undo.
    pub(super) fn commit_rename(&mut self, ctx: &egui::Context, ritem: &Item, text: &str, naming: bool) {
        // Undoable (undo.rs); naming a folder just made joins its New folder's undo.
        let group = if naming { self.undo.start_naming() } else { self.undo.start("Renamed".into(), 1, false) };
        self.list_flight.renames.insert(group);
        let (url, then): (String, super::undo::Then) = match ritem {
            Item::File(id) => {
                let (id, was) = (id.clone(), self.file(id).map(|f| join(&f.folder, &f.name)).unwrap_or_default());
                (
                    format!("api/files/{id}/rename?name={}", enc(text)),
                    Box::new(move |v: &Json| {
                        let now = join(parent_of(&was), v["name"].as_str()?);
                        let id = v["id"].as_str().map_or(id, str::to_string);
                        (!was.is_empty() && now != was).then_some(super::undo::Step::File { id, was, now })
                    }),
                )
            }
            Item::Folder(p) => {
                let was = p.to_string();
                (
                    format!("api/folders/rename?{}&name={}", p.query(), enc(text)),
                    Box::new(move |v: &Json| {
                        let now = v["path"].as_str()?.to_string();
                        let id = v["id"].as_str().unwrap_or_default().to_string();
                        (now != was).then_some(super::undo::Step::Folder { id, was, now })
                    }),
                )
            }
        };
        call_any(&self.store, &self.inbox, ctx, Method::Post, url, None, move |r| {
            Reply::did(group, r.map(|b| then(&serde_json::from_slice(&b).unwrap_or_default())), "at the name")
        });
    }

    pub(super) fn label_of(&self, item: &Item) -> String {
        match item {
            Item::Folder(f) => name_of(f).to_string(),
            Item::File(id) => self.file(id).map_or_else(String::new, |f| f.name.clone()),
        }
    }

    pub(super) fn role_of(&self, item: &Item) -> &str {
        // Card 177 B2: nothing inside a big move can change until it ends (the server refuses too).
        if self.item_path(item).is_some_and(|p| self.moving_to(&p).is_some()) {
            return "view";
        }
        match item {
            Item::Folder(f) => self.folder(f).map_or("owner", |f| f.role.as_str()),
            Item::File(id) => self.file(id).map_or("owner", |f| f.role.as_str()),
        }
    }

    /// The one place that decides "may this item be shared one by one": the Share rule for the
    /// role, and never for anything in a shared drive (James: drive files are shared through the
    /// drive's members; the server refuses too).
    pub(super) fn may_share_item(&self, item: &Item) -> bool {
        let in_drive = self.item_path(item).is_some_and(|p| super::drives::drive_id_of(&p).is_some());
        !in_drive && actions::drive_share_allowed(self.role_of(item))
    }

    /// Where an item is: a folder's path, or a file's folder/name.
    pub(super) fn item_path(&self, item: &Item) -> Option<String> {
        match item {
            Item::Folder(f) => Some(f.to_string()),
            Item::File(id) => self.file(id).map(|f| join(&f.folder, &f.name)),
        }
    }

    /// Card 177 B2: the item that is itself being moved shows greyed with "Moving to <folder>"
    /// (where it was, until the move ends), and says so to screen readers and tests.
    fn moving_mark(&self, ui: &Ui, item: &Item, resp: &egui::Response) {
        let Some(path) = self.item_path(item) else { return };
        if !self.moving.contains_key(&path) {
            return;
        }
        let Some(to) = self.moving_to(&path) else { return };
        // Card 252: a move out of a folder shared with me arrives with no destination (the
        // server never shows a folder I can't reach), so say only that it is leaving.
        let where_to = if to.is_empty() { "out of the shared folder".to_string() } else { format!("to {}", self.folder_label(to)) };
        let words = format!("Moving {where_to}");
        let r = resp.rect;
        let p = ui.painter();
        p.rect_filled(r, 12, theme::drive_surface().gamma_multiply(0.55));
        let g = one_line(p, words.clone(), 12.0, theme::text_dim(), (r.width() / 2.0).max(60.0));
        p.galley(egui::pos2(r.right() - 12.0 - g.size().x, r.bottom() - 6.0 - g.size().y), g, theme::text_dim());
        let label = format!("{}, moving {where_to}", name_of(&path));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    }

    pub(super) fn activate(&mut self, ctx: &egui::Context, item: &Item) {
        match item {
            Item::Folder(f) => {
                let f = f.clone();
                self.go_folder(&f);
            }
            // Files always open in a new tab, as from Google Drive, so the file browser stays
            // where it was (to-do 2 row 5; the separate "Open in new tab" entry went with it).
            // Other files: Drive's preview over the list (pictures, PDFs, sound, films, text; else
            // "No preview available" with Download).
            Item::File(id) => {
                let name = self.file(id).map(|f| f.name.clone()).unwrap_or_default();
                self.activate_file(ctx, id, &name);
            }
        }
    }

    /// Opens file `id` called `name`, as a double-click on it does (also the share notice's Open).
    pub(super) fn activate_file(&mut self, ctx: &egui::Context, id: &str, name: &str) {
        {
            // A board opens in a new tab from every page, the Kanban home included (card 354).
            if is_board(name) {
                #[cfg(target_arch = "wasm32")]
                open_in_new_tab("board", id);
                #[cfg(not(target_arch = "wasm32"))]
                if let Err(e) = self.store.open(id, name) {
                    self.error = Some(e);
                }
                return;
            }
            // This computer's own files open where they belong: Sheets, Docs, else the
            // system's default app (localstore.rs).
            let editor = opens_as(name) == Opens::Editor || self.store.opens_any_file();
            match if editor { Opens::Editor } else { opens_as(name) } {
                Opens::Editor => {
                    if let Err(e) = self.store.open(id, name) {
                        self.error = Some(e);
                    }
                }
                // Anything else: Drive's preview ("No preview available" for unknown types).
                // A sound file plays in the music bar; Preview in the right-click menu still opens the player.
                Opens::Preview if file_kind(name) == "audio" => self.play_music(ctx, id),
                Opens::Preview | Opens::Download => self.preview(ctx, id),
            }
        }
    }

    pub(super) fn start_rename(&mut self, item: &Item) {
        let name = self.label_of(item);
        let shown = match item {
            Item::File(_) => name.rsplit_once('.').map_or(name.clone(), |(s, _)| s.to_string()),
            Item::Folder(_) => name,
        };
        self.renaming = Some((item.clone(), shown, true));
    }
}

/// Opens a board (`board`) or notebook (`notes`) in a new browser tab, like Sheets and Docs: the same
/// page with `?<param>=<id>`, keeping other parameters (the test hook's `test`) and dropping the other app's.
#[cfg(target_arch = "wasm32")]
pub(super) fn open_in_new_tab(param: &str, id: &str) {
    let Some(w) = web_sys::window() else { return };
    let path = w.location().pathname().unwrap_or_else(|_| "/".into());
    let search = w.location().search().unwrap_or_default();
    let Ok(q) = web_sys::UrlSearchParams::new_with_str(&search) else { return };
    q.delete("board");
    q.delete("notes");
    q.set(param, id);
    let _ = w.open_with_url_and_target(&format!("{path}?{}", String::from(q.to_string())), "_blank");
}

/// What a file is, from its name: "sheet", "doc", or for other files (the server's own list is
/// crates/server/src/preview.rs) "image", "audio", "video", "pdf", "text" or "other" (HTML, SVG
/// and anything unknown: download only, never shown).
pub(super) fn file_kind(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if crate::store::is_doc(&lower) || crate::store::opens_in_docs(&lower) {
        return "doc";
    }
    if [".xlsx", ".xlsm", ".xls", ".csv", ".ods"].iter().any(|x| lower.ends_with(x)) {
        return "sheet";
    }
    let ext = lower.rsplit_once('.').map_or("", |(_, e)| e);
    match ext {
        "png" | "jpg" | "jpeg" | "jfif" | "gif" | "webp" | "avif" | "bmp" | "ico" | "tif" | "tiff" => "image",
        "mp3" | "wav" | "ogg" | "oga" | "opus" | "flac" | "m4a" | "aac" => "audio",
        _ if starsheets_sync::is_video_name(&lower) => "video",
        "pdf" => "pdf",
        "txt" | "text" | "md" | "markdown" | "log" | "json" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "env" | "tsv" | "rs" | "py"
        | "js" | "mjs" | "ts" | "tsx" | "jsx" | "c" | "h" | "cc" | "cpp" | "hpp" | "java" | "kt" | "go" | "rb" | "php" | "sh" | "bash" | "zsh"
        | "fish" | "ps1" | "bat" | "css" | "scss" | "sql" | "lua" | "pl" | "r" | "swift" | "cs" | "diff" | "patch" | "tex" | "srt" | "vtt"
        | "nfo" => "text",
        _ => "other",
    }
}

/// Pictures Drive opens in the Photos viewer: the one picture list ([`file_kind`] "image"), the
/// same one the Drive preview draws, so no picture opens in the older Drive preview (card 126).
pub(super) fn photo_preview(name: &str) -> bool {
    file_kind(name) == "image"
}

/// Pictures the server can't draw a 1024-pixel copy of yet (AVIF needs the native dav1d library):
/// the Photos viewer opened from Drive asks for the file itself and the browser decodes it.
pub(super) fn browser_drawn(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("avif"))
}

/// A Kanban board file (`.kanban`).
pub(super) fn is_board(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("kanban"))
}

/// The icon of a file's type.
pub(super) fn kind_icon(name: &str) -> &'static str {
    if is_board(name) {
        return "starkanban";
    }
    match file_kind(name) {
        "sheet" | "doc" => crate::store::app_icon(name),
        "image" => "image",
        "audio" => "music_note",
        "video" => "movie",
        "pdf" => "picture_as_pdf",
        "text" => "description",
        _ => "draft",
    }
}

/// What opening a file does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Opens {
    /// Starbase Sheets or Docs.
    Editor,
    /// Drive's preview over the file list (filepreview.rs).
    Preview,
    Download,
}

pub(super) fn opens_as(name: &str) -> Opens {
    match file_kind(name) {
        "sheet" | "doc" => Opens::Editor,
        "other" => Opens::Download,
        _ => Opens::Preview,
    }
}

/// One row of the list view: a folder or a file, as it is shown.
/// A list row's background: the selected colour (dark in the dark look, so the grey text stays
/// readable on it), the hover colour, or none. Card 285.
pub(super) fn list_row_fill(selected: bool, hovered: bool) -> Option<egui::Color32> {
    if selected {
        Some(theme::drive_selection())
    } else if hovered {
        Some(theme::menu_hover())
    } else {
        None
    }
}

/// The grey of the owner/date/size columns: on a selected row the full text colour, since the
/// grey is too faint on the dark selection colour.
pub(super) fn list_row_dim(selected: bool) -> egui::Color32 {
    if selected && theme::photo_dark() { theme::text() } else { theme::text_dim() }
}

struct ListRow {
    item: Item,
    name: String,
    icon: &'static str,
    owner: String,
    modified: i64,
    size: Option<u64>,
    starred: bool,
}

/// Whether the file is a template of somebody's own (card 629; Word files for now). Drive marks it.
pub(super) fn is_template(name: &str) -> bool {
    name.len() > 5 && name.to_ascii_lowercase().ends_with(starbase_templates::names::TEMPLATE_ENDING)
}

/// The mark after a template's name.
pub(super) const TEMPLATE_MARK: &str = "Template";
const MARK_PAD: f32 = 7.0;

fn mark_text(p: &egui::Painter, colour: Color32) -> std::sync::Arc<egui::Galley> {
    p.layout_no_wrap(TEMPLATE_MARK.to_string(), FontId::proportional(starbase_design::current::text::LIST_META), colour)
}

/// The room the mark needs after the name `name`, with the gap before it: none for other files.
pub(super) fn mark_room(p: &egui::Painter, name: &str) -> f32 {
    if is_template(name) { house::S + 2.0 * MARK_PAD + mark_text(p, theme::text()).size().x } else { 0.0 }
}

/// Draws the mark for `name` with its gap, from `x` on the line `y`; gives the x after it.
pub(super) fn template_mark(ui: &Ui, name: &str, x: f32, y: f32, colour: Color32) -> f32 {
    if !is_template(name) {
        return x;
    }
    let p = ui.painter();
    let g = mark_text(p, colour);
    let r = Rect::from_min_size(egui::pos2(x + house::S, y - 9.0), vec2(g.size().x + 2.0 * MARK_PAD, 18.0));
    p.rect_stroke(r, 9, Stroke::new(1.0, colour), egui::StrokeKind::Inside);
    p.galley(r.center() - g.size() / 2.0, g, colour);
    let stem = shown_name(name);
    house::target(ui.ctx(), &format!("drive:template-mark:{stem}"), r);
    r.right()
}

/// A file's name as Drive shows it: without `.xlsx`, `.docx`, `.pptx` or `.dotx` (the icon says which it
/// is, and a template has its mark; the full name shows on hover). Other extensions (.csv, .odt) stay.
pub(super) fn shown_name(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    if [".xlsx", ".docx", ".pptx", ".dotx"].iter().any(|e| lower.ends_with(e)) && name.len() > 5 { &name[..name.len() - 5] } else { name }
}

/// `text` on one line, at most `width` wide: cut short with "…" when longer (as Drive does).
pub(super) fn one_line(p: &egui::Painter, text: String, size: f32, colour: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::proportional(size), colour);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    p.layout_job(job)
}

/// An empty folder, as in Google Drive: a round picture, "Drop files here" and how else to add
/// something; for a folder you can only view, just that it is empty.
#[cfg(test)]
mod tests {
    use super::{Opens, browser_drawn, kind_icon, opens_as, photo_preview, shown_name};

    /// AVIF opens in Photos' viewer (card 126), which asks for the file itself since the server
    /// can't draw it; pictures the server draws keep its copy.
    #[test]
    fn avif_opens_in_the_photos_viewer() {
        assert!(photo_preview("Holiday.AVIF") && photo_preview("a.avif") && photo_preview("b.tiff"));
        assert!(browser_drawn("Holiday.AVIF") && !browser_drawn("a.jpg") && !browser_drawn("a.tiff") && !browser_drawn("avif"));
        assert!(!photo_preview("a.heic") && !photo_preview("a.pdf") && !photo_preview("avif") && !photo_preview("a.svg"));
    }

    #[test]
    fn every_file_type_has_an_icon_and_a_way_to_open() {
        assert_eq!((kind_icon("a.xlsx"), opens_as("a.xlsx")), ("starsheets", Opens::Editor));
        assert_eq!((kind_icon("a.DOCX"), opens_as("a.DOCX")), ("stardocs", Opens::Editor));
        assert_eq!((kind_icon("Talk.pptx"), opens_as("Talk.pptx")), ("starslides", Opens::Editor));
        assert_eq!(kind_icon("Sprint.kanban"), "starkanban");
        assert_ne!(kind_icon("Shopping.notes"), "starnotes", "an old .notes file is an ordinary file in Drive (card 311)");
        assert_eq!((kind_icon("a.JPG"), opens_as("a.JPG")), ("image", Opens::Preview));
        assert_eq!((kind_icon("a.pdf"), opens_as("a.pdf")), ("picture_as_pdf", Opens::Preview));
        assert_eq!((kind_icon("a.mp4"), opens_as("a.mp4")), ("movie", Opens::Preview));
        assert_eq!((kind_icon("a.mp3"), opens_as("a.mp3")), ("music_note", Opens::Preview));
        assert_eq!((kind_icon("a.md"), opens_as("a.md")), ("description", Opens::Preview));
        // Never shown in the browser: download only.
        for n in ["a.html", "a.svg", "a.exe", "README"] {
            assert_eq!((kind_icon(n), opens_as(n)), ("draft", Opens::Download), "{n}");
        }
        for icon in [
            "starsheets",
            "stardocs",
            "starslides",
            "starphotos",
            "starkanban",
            "starnotes",
            "image",
            "picture_as_pdf",
            "movie",
            "music_note",
            "description",
            "draft",
        ] {
            assert!(crate::icons::has(icon), "{icon}");
        }
    }

    #[test]
    fn drive_hides_only_its_own_file_extensions() {
        assert_eq!(shown_name("Budget.xlsx"), "Budget");
        assert_eq!(shown_name("Letter.DOCX"), "Letter");
        assert_eq!(shown_name("Letter.dotx"), "Letter");
        assert_eq!(shown_name("data.csv"), "data.csv");
        assert_eq!(shown_name("notes.odt"), "notes.odt");
        assert_eq!(shown_name(".xlsx"), ".xlsx");
    }
}

/// A picture clipped to the tile's corner radius (a plain `image` paints square corners that
/// spill over the rounded tile).
fn rounded_image(p: &egui::Painter, id: egui::TextureId, rect: Rect, uv: Rect, radius: u8) {
    p.add(egui::epaint::RectShape::filled(rect, radius, Color32::WHITE).with_texture(id, uv));
}

impl Home {
    /// The top of a file-type page (app selector, card 68): a button that makes a new file of this
    /// type in My files; the list below holds every one I can open, newest first.
    /// An app home's New pill was pressed: make one in My files.
    /// Card 293: every kind through the shared New popup.
    pub(super) fn kind_new(&mut self, ctx: &egui::Context, kind: &'static str) {
        let Some(root) = self.mine_root().map(str::to_string) else { return };
        // Card 293 step 6: boards too (the pill is offered in the browser app only, `kind_pill`).
        if let Some(k) = super::newfile::kind_of(kind) {
            self.open_new(ctx, k, &root);
        }
    }
}

/// The empty page's words with Include subfolders on (card 250).
pub(super) const SUBFOLDERS_EMPTY: &str = "No files here or in subfolders";

/// The head's count (card 250 slice 2): switch off, the folder's own items; on, what the list
/// shows, and how many of those come from subfolders. Returns (number, from subfolders).
pub(super) fn head_count(on: bool, here: u64, shown: u64, shown_here: u64) -> (u64, Option<u64>) {
    if on { (shown, Some(shown.saturating_sub(shown_here)).filter(|n| *n > 0)) } else { (here, None) }
}

/// An app home's New pill: (logo slug, label, can press). Boards are made in the browser app
/// only (Kanban is web-only); slides need the server's presentation support.
pub(super) fn kind_new_parts(kind: &str, has_slides: bool) -> (&'static str, &'static str, bool) {
    match kind {
        "sheet" => ("sheets", "New spreadsheet", true),
        "doc" => ("docs", "New document", true),
        "board" => ("kanban", "New board", cfg!(target_arch = "wasm32")),
        _ => ("slides", "New presentation", has_slides),
    }
}

/// An app home's count noun.
pub(super) fn kind_noun(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "sheet" => ("spreadsheet", "spreadsheets"),
        "doc" => ("document", "documents"),
        "board" => ("board", "boards"),
        _ => ("presentation", "presentations"),
    }
}

/// The line under "Can't reach this folder" (card 170 frame 7).
pub(super) fn unreachable_line(name: &str) -> String {
    format!("The disk or network share that holds {name} isn\u{2019}t answering. Your files are not lost.")
}

/// Whether the open folder view names a folder that isn't there (a typed or old address, a
/// folder that was moved, deleted or unshared): the empty page then says so and offers no
/// Upload or New folder, which would go nowhere. A space's own top ("ada") is never missing.
/// Drive's loading page: the house grey rows while files are read (whole list or one server folder),
/// with one line (Loading <what>…) made only here.
pub(in crate::home) fn loading_page(ui: &mut Ui, what: &str) {
    let text = &format!("Loading {what}\u{2026}");
    for (n, r) in starbase_design::ui::loading_rows(ui, theme::look(), 8, text) {
        house::target(ui.ctx(), &n, r);
    }
}

pub(super) fn folder_missing(view: &Option<View>, known: impl Fn(&str) -> bool) -> bool {
    match view {
        Some(View::Mine(p)) | Some(View::Shared(Some(p))) | Some(View::Everyone(p)) | Some(View::Drive(_, p)) => p.contains('/') && !known(p),
        _ => false,
    }
}

#[cfg(test)]
mod missing_tests {
    use super::*;

    #[test]
    fn a_folder_that_is_not_listed_is_missing_but_a_space_top_never_is() {
        let known = |p: &str| p == "ada/Team";
        assert!(folder_missing(&Some(View::Mine("ada/nope".into())), known));
        assert!(!folder_missing(&Some(View::Mine("ada/Team".into())), known));
        assert!(!folder_missing(&Some(View::Mine("ada".into())), known));
        assert!(folder_missing(&Some(View::Shared(Some("bob/gone".into()))), known));
        assert!(!folder_missing(&Some(View::Recent), known));
        assert!(!folder_missing(&None, known));
    }
}

/// "In a › b" for a file in `folder`, below the shown folder `top`; none when it is `top` itself.
pub(super) fn sub_folder_line(top: &str, folder: &str) -> Option<String> {
    if folder == top {
        return None;
    }
    let rest = if top.is_empty() { folder } else { folder.strip_prefix(top)?.strip_prefix('/')? };
    Some(format!("In {}", rest.split('/').collect::<Vec<_>>().join(" \u{203a} ")))
}

/// The pointer is really over `r` now: the name tooltip must go once the pointer leaves the card
/// (or the page), not stay behind on screen.
fn pointer_on(ui: &Ui, r: Rect) -> bool {
    ui.input(|i| i.pointer.has_pointer() && i.pointer.hover_pos().is_some_and(|p| r.contains(p)))
}

/// "the file server can't be reached" -> "The file server can't be reached." (an error read out as a sentence).
pub(in crate::home) fn sentence(why: &str) -> String {
    let why = why.trim();
    let mut c = why.chars();
    let mut out: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
    if !out.is_empty() && !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

#[cfg(test)]
mod sentence_tests {
    #[test]
    fn errors_read_as_sentences() {
        assert_eq!(super::sentence("the file server can't be reached"), "The file server can't be reached.");
        assert_eq!(super::sentence("Timed out."), "Timed out.");
        assert_eq!(super::sentence(""), "");
    }
}

/// Card 234: Drive's grid must not change from one frame to the next while nothing changes
/// (it flickered side to side at about 2,468 px, Compact).
#[cfg(test)]
mod card234_steady_grid {
    use super::super::{FileRow, FolderRow, Home, View};

    fn drive() -> Home {
        let mut home = Home { view: Some(View::Mine("ada".into())), ..Default::default() };
        home.vo.size = 0;
        home.folders = (0..6).map(|d| FolderRow { path: format!("ada/d{d}"), role: "owner".into(), ..Default::default() }).collect();
        home.folders.push(FolderRow { path: "ada".into(), role: "owner".into(), ..Default::default() });
        home.files = (0..40)
            .map(|i| FileRow {
                id: format!("id{i}"),
                name: format!("f{i:03}.txt"),
                folder: "ada".into(),
                modified: i64::from(i),
                size: 10,
                ..Default::default()
            })
            .collect();
        home
    }

    /// Card 177 B2 (Done when: greyed "Moving to <dest>" row; read-only; a click explains why).
    #[test]
    fn kittest_a_folder_being_moved_is_greyed_read_only_and_a_click_explains_why() {
        use egui_kittest::kittest::Queryable;
        let mut home = drive();
        home.moving.insert("ada/d0".into(), "ada/Games".into());
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1400.0, 900.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, home: &mut Home| home.frame_for_test(ui), home);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        crate::theme::install(&h.ctx);
        h.run();
        assert!(h.query_by_label_contains("d1, moving to").is_none(), "only the moving folder is marked");
        h.get_by_label_contains("d0, moving to").click();
        h.run();
        let why = h.state().error.clone().unwrap_or_default();
        assert!(why.contains("\u{201c}d0\u{201d} is being moved to") && why.contains("nothing in it can be changed"), "{why}");
        assert!(h.query_by_label_contains("is being moved to").is_some(), "the explanation is on screen");
        let st = h.state();
        assert_eq!(st.role_of(&super::super::Item::Folder("ada/d0".into())), "view", "read-only while it moves");
        assert_eq!(st.role_of(&super::super::Item::Folder("ada/d0/inner".into())), "view", "and all inside it");
        assert_eq!(st.role_of(&super::super::Item::Folder("ada/d1".into())), "owner", "other folders as usual");
    }

    /// Several frames at each window size, at three screen scales: every frame fits the folder
    /// chips and the files to the same width, and the fit never changes between frames. Heights
    /// are swept so the content ends near the bottom (where the scroll bar comes and goes).
    #[test]
    fn kittest_grid_is_steady_frame_to_frame() {
        let mut bad = Vec::new();
        for ppp in [1.0_f32, 1.25, 1.5] {
            let mut h = egui_kittest::Harness::builder()
                .with_size(egui::vec2(1800.0 / ppp, 900.0 / ppp))
                .with_pixels_per_point(ppp)
                .build_ui_state(|ui, home: &mut Home| home.frame_for_test(ui), drive());
            crate::fonts::install();
            h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
            crate::theme::install(&h.ctx);
            for px in (1800..=3200).step_by(50).chain([2468]) {
                for py in (500..=1300).step_by(4) {
                    h.set_size(egui::vec2(px as f32 / ppp, py as f32 / ppp));
                    h.step();
                    h.step();
                    let mut seen = Vec::new();
                    for _ in 0..3 {
                        h.state_mut().grid.fit_log.clear();
                        h.step();
                        seen.push(h.state().grid.fit_log.clone());
                    }
                    let first = seen[0].first().copied();
                    let steady = seen.iter().all(|f| f.len() == 1 && f.iter().all(|x| Some(*x) == first));
                    if !steady && bad.len() < 6 {
                        bad.push(format!("{px}x{py} @{ppp}: {seen:?}"));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "the grid changes between frames:\n{}", bad.join("\n"));
    }

    /// Card 234, Photos albums and People: the same check on a grid shaped like the albums grid
    /// (cover height grows with the card width, wrapped rows in a vertical scroll area). Fitted
    /// inside the scroll area (the old way) it flickers at some heights; fitted with
    /// [`house::grid_width`] before it, never. People cards have a fixed height, so the old way
    /// could not loop there, but they now fit the same way too.
    fn album_like_flickers(before: bool) -> Option<String> {
        use crate::house;
        let cards = 23;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1800.0, 900.0)).build_ui_state(
            move |ui, log: &mut Vec<f32>| {
                let fit_w = house::grid_width(ui);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(house::L, house::L);
                        let w = if before { ui.available_width() } else { fit_w };
                        let (_, cw) = starbase_design::virt::fill_row(w, 200.0, house::L);
                        log.push(cw);
                        for _ in 0..cards {
                            ui.allocate_exact_size(egui::vec2(cw, cw / 1.5 + 44.0), egui::Sense::hover());
                        }
                    });
                });
            },
            Vec::new(),
        );
        crate::theme::install(&h.ctx);
        for px in (1200..=2600).step_by(100).chain([2468]) {
            for py in (400..=1400).step_by(3) {
                h.set_size(egui::vec2(px as f32, py as f32));
                h.step();
                h.step();
                h.state_mut().clear();
                h.run_steps(3);
                let seen = h.state().clone();
                if seen.windows(2).any(|p| p[0] != p[1]) {
                    return Some(format!("{px}x{py}: {seen:?}"));
                }
            }
        }
        None
    }

    #[test]
    fn kittest_album_like_grid_is_steady() {
        assert!(album_like_flickers(true).is_some(), "the old way (fitted inside the scroll area) flickers somewhere");
        assert_eq!(album_like_flickers(false), None, "fitted before the scroll area");
    }
}

/// What the selection bar can do (card 250), in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SelAct {
    /// Photos only, for pictures others shared with me (photo_copy.rs).
    CopyToMine,
    Share,
    Move,
    Download,
    Bin,
}

impl SelAct {
    pub(super) fn name(self) -> &'static str {
        match self {
            SelAct::CopyToMine => "copy-to-mine",
            SelAct::Share => "share",
            SelAct::Move => "move",
            SelAct::Download => "download",
            SelAct::Bin => "bin",
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            SelAct::CopyToMine => "Copy to my files",
            SelAct::Share => "Share",
            SelAct::Move => "Move",
            SelAct::Download => "Download",
            SelAct::Bin => "Move to bin",
        }
    }
    pub(super) fn icon(self) -> &'static str {
        match self {
            SelAct::CopyToMine => "content_copy",
            SelAct::Share => "share",
            SelAct::Move => "drive_file_move",
            SelAct::Download => "download",
            SelAct::Bin => "delete",
        }
    }
}

/// The bar's actions and whether each can be pressed, by the same rules as the right-click menu:
/// Share one item you may share; Move and Move to bin need edit rights and no top-level space.
pub(super) fn sel_rules_for(n: usize, accounts: bool, any_space: bool, can_edit: bool, may_share: bool) -> Vec<(SelAct, bool, Option<&'static str>)> {
    let share = accounts && n == 1 && !any_space && may_share;
    let share_tip = if n > 1 { "Share one item at a time" } else { "You can't share this" };
    let edit = can_edit && !any_space;
    vec![
        (SelAct::Share, share, (!share).then_some(share_tip)),
        (SelAct::Move, edit, (!edit).then_some(VIEW_ONLY)),
        (SelAct::Download, n > 0, None),
        (SelAct::Bin, edit, (!edit).then_some(VIEW_ONLY)),
    ]
}

impl Home {
    pub(super) fn sel_rules(&self) -> Vec<(SelAct, bool, Option<&'static str>)> {
        let t = &self.selected;
        let any_space = t.iter().any(|i| matches!(i, Item::Folder(f) if !f.contains('/') && self.accounts));
        let can_edit = actions::all_editable(t.iter().map(|i| self.role_of(i)));
        // Every ticked item must be shareable: one in a drive (even with the drive list not loaded) turns Share off.
        let may_share = t.first().is_some_and(|i| self.may_share_item(i));
        let mut rules = sel_rules_for(t.len(), self.accounts, any_space, can_edit, may_share);
        // Drive files are never shared one by one: no Share button at all when one is ticked.
        let any_in_drive = t.iter().any(|i| self.item_in_drive(i));
        rules.retain(|(a, _, _)| !(any_in_drive && matches!(a, SelAct::Share)));
        rules
    }

    /// Runs a selection bar action on exactly the ticked items (the paths the menu uses).
    pub(super) fn run_sel(&mut self, ctx: &egui::Context, act: SelAct) {
        let items = self.selected.clone();
        let Some(first) = items.first().cloned() else { return };
        self.sel_log = Some((act.name().to_string(), items.iter().map(|i| self.label_of(i)).collect()));
        match act {
            // Never on Drive's own bar.
            SelAct::CopyToMine => {}
            SelAct::Share => self.open_share(ctx, &first, &self.label_of(&first)),
            SelAct::Move => self.open_move_to(ctx, &first, items, true),
            SelAct::Download => self.download_items(ctx, &items),
            SelAct::Bin => self.delete(ctx, items),
        }
    }
}

#[cfg(test)]
mod head_tests {
    use super::*;

    #[test]
    fn count_is_what_is_shown() {
        // Switch off: the folder's own items.
        assert_eq!(head_count(false, 3, 3, 3), (3, None));
        // On, one empty subfolder and nothing below: the list shows nothing, so 0 (was "1 item").
        assert_eq!(head_count(true, 1, 0, 0), (0, None));
        // On: 41 shown, 34 of them here, 7 from subfolders.
        assert_eq!(head_count(true, 34, 41, 34), (41, Some(7)));
        let (full, _) = starbase_design::ui::section_head::count_words(0, None, ("item", "items"));
        assert_eq!(full, "0 items");
        assert_eq!(SUBFOLDERS_EMPTY, "No files here or in subfolders");
    }

    #[test]
    fn app_home_new_pill_and_noun() {
        assert_eq!(kind_new_parts("doc", false), ("docs", "New document", true));
        assert_eq!(kind_new_parts("sheet", false).1, "New spreadsheet");
        assert!(!kind_new_parts("slides", false).2);
        assert_eq!(kind_noun("doc"), ("document", "documents"));
    }
    #[test]
    fn selection_bar_actions_follow_the_menu_rules() {
        let names = |v: Vec<(SelAct, bool, Option<&str>)>| v.iter().map(|a| (a.0.label(), a.1)).collect::<Vec<_>>();
        // Three ticked, editor: Share greyed (one at a time), the rest on, in the bar's order.
        assert_eq!(names(sel_rules_for(3, true, false, true, true)), [("Share", false), ("Move", true), ("Download", true), ("Move to bin", true)]);
        assert_eq!(sel_rules_for(3, true, false, true, true)[0].2, Some("Share one item at a time"));
        // One ticked: Share on.
        assert!(sel_rules_for(1, true, false, true, true)[0].1);
        // Viewer: Move and Move to bin greyed with the reason; Download still on.
        let v = sel_rules_for(2, true, false, false, false);
        assert_eq!(names(v.clone()), [("Share", false), ("Move", false), ("Download", true), ("Move to bin", false)]);
        assert_eq!(v[1].2, Some(VIEW_ONLY));
        // A top-level space can't be moved or binned.
        assert!(!sel_rules_for(1, true, true, true, true)[3].1);
    }
}

/// The layout of `n` rows or cards, `per` in a row and each row `step` high, under `groups`' headings.
fn blocks(groups: &[Group], n: usize, per: usize, step: f32) -> Blocks {
    if groups.is_empty() {
        return Blocks::plain(n, per, step);
    }
    let counts: Vec<usize> = groups.iter().map(|g| g.n).collect();
    debug_assert_eq!(counts.iter().sum::<usize>(), n, "every item stands under one heading");
    Blocks::grouped(&counts, per, starbase_design::ui::LIST_HEADING_H, step)
}

/// The lines of `blocks` to draw (drawn from here down): those on screen and `extra` on either side.
/// `typing`: an item that must be drawn too (a name is typed in it), scrolled to when it is off screen;
/// `size`: how big it is.
fn lines_on_screen(ui: &Ui, blocks: &Blocks, extra: usize, typing: Option<usize>, size: egui::Vec2) -> std::ops::Range<usize> {
    let at = ui.cursor().left_top();
    let clip = ui.clip_rect();
    let seen = blocks.lines_in(clip.top() - at.y, clip.bottom() - at.y, extra);
    match typing.map(|i| blocks.line_of(i)) {
        Some(line) if !seen.contains(&line) => {
            ui.scroll_to_rect(Rect::from_min_size(at + vec2(0.0, blocks.y(line)), size), None);
            seen.start.min(line)..seen.end.max(line + 1)
        }
        _ => seen,
    }
}

/// An item's slot with an id that belongs to the item, not to its place in the layout: the
/// selection bar appears when an item is picked and moves everything below it, and a right-click
/// on an unpicked item must still keep its menu open (found by the Drive history script, card 163).
fn item_slot(ui: &mut Ui, size: egui::Vec2, item: &Item) -> (Rect, egui::Response) {
    let (_, r) = ui.allocate_space(size);
    let key = match item {
        Item::Folder(p) => (true, p.to_string()),
        Item::File(id) => (false, id.clone()),
    };
    (r, ui.interact(r, ui.scope_id().with(("home_item", key)), Sense::click_and_drag()))
}

#[cfg(test)]
mod list_row_contrast_tests {
    use super::*;

    /// WCAG contrast ratio of two colours.
    fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
        let lum = |c: egui::Color32| {
            let ch = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Card 285: every row state, both looks: the name (text) and the owner/date/type/size
    /// columns (dim text) are readable (4.5:1) on the row's own background.
    #[test]
    fn every_list_row_state_keeps_its_text_readable_in_both_looks() {
        for dark in [false, true] {
            crate::theme::set_photo_dark(dark);
            let page = if dark { crate::theme::card() } else { egui::Color32::WHITE };
            // normal, hover, selected, selected + hover (the cursor over a selected row).
            for (selected, hovered) in [(false, false), (false, true), (true, false), (true, true)] {
                let bg = list_row_fill(selected, hovered).unwrap_or(page);
                for (name, text) in [("text", theme::text()), ("dim text", list_row_dim(selected))] {
                    let c = contrast(text, bg);
                    assert!(c >= 4.5, "dark={dark} selected={selected} hovered={hovered}: {name} is {c:.2}:1 on the row");
                }
            }
        }
        crate::theme::set_photo_dark(false);
    }
}
