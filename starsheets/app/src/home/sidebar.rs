//! The home screen's left side: My files, Shared with me, Sharing, Recent, Starred, Bin and the folder tree.

use super::*;

/// A row of Photos' "+ New" menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PhotoNew {
    Folder,
    Upload,
}

/// Photos' "+ New" menu, top to bottom.
pub(super) const PHOTO_NEW: [PhotoNew; 2] = [PhotoNew::Upload, PhotoNew::Folder];

impl PhotoNew {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Folder => "New folder",
            Self::Upload => "Upload photos",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Folder => "create_new_folder",
            Self::Upload => "upload",
        }
    }
}

impl Home {
    /// Picks files from this computer and uploads them into `folder` (as they are).
    pub(super) fn upload_files_to(&self, ctx: &egui::Context, folder: &str) {
        let (store, inbox, ctx, folder) = (self.store.clone(), self.inbox.clone(), ctx.clone(), folder.to_string());
        self.store.pick_files(Box::new(move |name, bytes| {
            let url = format!("api/files?name={}&folder={}&as_is=1", enc(&name), enc(&folder));
            call(&store, &inbox, &ctx, Method::Post, url, Some(bytes), refresh_after);
        }));
    }

    /// Makes "New folder" in `folder`; `go` opens `folder` first (when no folder is shown).
    pub(super) fn new_folder_in(&mut self, ctx: &egui::Context, folder: &str, go: bool) {
        call(&self.store, &self.inbox, ctx, Method::Post, format!("api/folders?path={}&name=New%20folder", enc(folder)), None, |b| {
            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
            Reply::NewFolder(v["path"].as_str().unwrap_or("").to_string())
        });
        if go {
            self.navigate(View::Mine(folder.to_string()));
        }
    }

    /// The top bar's "+ New" button and its menu: a spreadsheet, a document, a folder, or files
    /// from this computer, made in the folder shown (or in My files).
    pub(super) fn new_ui(&mut self, ui: &mut Ui) {
        let here = self.here();
        let new = header::new_button(ui, "New");
        let open = egui::Popup::menu(&new).show(|ui| {
            house::menu(ui, 260.0);
            if self.view_only_here() {
                // Card 116: shown, but greyed, with the reason.
                house::menu_row(ui, Some("upload"), "Upload file", "", false);
                house::menu_row(ui, Some("drive_folder_upload"), "Upload folder", "", false);
                house::menu_row(ui, Some("create_new_folder"), "New folder", "", false);
                ui.label(super::VIEW_ONLY);
                return;
            }
            let Some(folder) = here.clone().or_else(|| self.mine_root().map(str::to_string)) else {
                ui.label("Starbase Drive is unavailable.");
                return;
            };
            // Top to bottom: uploads, a folder, then the apps, each with its own icon.
            if house::menu_row(ui, Some("upload"), "Upload file", "", true) {
                self.upload_files_to(ui.ctx(), &folder);
            }
            #[cfg(target_arch = "wasm32")]
            if house::menu_row(ui, Some("drive_folder_upload"), "Upload folder", "", true) {
                let (store, inbox, ctx, folder) = (self.store.clone(), self.inbox.clone(), ui.ctx().clone(), folder.clone());
                self.store.pick_folder(Box::new(move |files| folder_upload::start(store.clone(), inbox.clone(), ctx.clone(), folder.clone(), files)));
            }
            house::menu_sep(ui);
            if house::menu_row(ui, Some("create_new_folder"), "New folder", "", true) {
                self.new_folder_in(ui.ctx(), &folder, here.is_none());
            }
            house::menu_sep(ui);
            if house::menu_row(ui, Some("starsheets"), "New spreadsheet", "", true) {
                self.new_file(&folder, false);
            }
            if house::menu_row(ui, Some("stardocs"), "New document", "", true) {
                self.new_file(&folder, true);
            }
            if self.store.has_slides()
                && house::menu_row(ui, Some("starslides"), "New presentation", "", true)
                && let Err(e) = self.store.new_presentation(&folder)
            {
                self.error = Some(e);
            }
            #[cfg(target_arch = "wasm32")]
            if house::menu_row(ui, Some("starkanban"), "New Kanban board", "", true) {
                self.new_kanban(&folder);
            }
            #[cfg(target_arch = "wasm32")]
            if house::menu_row(ui, Some("starnotes"), "New notebook", "", true) {
                self.new_notebook(&folder);
            }
            if house::menu_row(ui, Some("description"), "From a template…", "", true) {
                templates::open(ui.ctx(), &folder);
            }
        });
        self.new_open = open.is_some();
    }

    /// Photos' "+ New" button, in the same place as Drive's, with the same menu style: a new
    /// folder in the folder shown, or pictures from this computer (`grid`: a picture grid that
    /// takes uploads is shown).
    pub(super) fn photo_new_ui(&mut self, ui: &mut Ui, folder: Option<&str>, grid: bool) {
        // Card 127: "Upload" at the right of the top bar, next to the account picture.
        let new = header::pill_button(ui, "photos:new", "upload", "Upload");
        house::target(ui.ctx(), "photos:upload", new.rect);
        self.photos.up.btn = Some([new.rect.center().x, new.rect.center().y]);
        let open = egui::Popup::menu(&new).show(|ui| {
            house::menu(ui, 260.0);
            for row in PHOTO_NEW {
                let enabled = match row {
                    PhotoNew::Folder => folder.is_some(),
                    PhotoNew::Upload => grid,
                };
                if !house::menu_row(ui, Some(row.icon()), row.label(), "", enabled) {
                    continue;
                }
                match (row, folder) {
                    (PhotoNew::Folder, Some(folder)) => {
                        let url = format!("api/folders?path={}&name=New%20folder", enc(folder));
                        call(&self.store, &self.inbox, ui.ctx(), Method::Post, url, None, |b| {
                            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                            Reply::NewFolder(v["path"].as_str().unwrap_or("").to_string())
                        });
                    }
                    (PhotoNew::Upload, _) => self.photos.upload_pick(ui.ctx(), &self.store),
                    (PhotoNew::Folder, None) => {}
                }
            }
        });
        self.new_open = open.is_some();
    }

    pub(super) fn left_ui(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if let Some(root) = self.mine_root().map(str::to_string) {
                let mine_label = if self.accounts { "Starbase Drive" } else { "All files" };
                self.node(ui, mine_label, "home_storage", Some(View::Mine(root.clone())), Some(&root), "mine");
            }
            self.extra_folders_ui(ui);
            if self.accounts {
                self.node(ui, "Shared with me", "folder_shared", Some(View::Shared(None)), None, "shared");
                if self.expanded.contains("shared:") {
                    for top in self.shared_folders.clone() {
                        self.tree(ui, &top, 1, "shared", &|p| View::Shared(Some(p)));
                    }
                }
            }
            if self.accounts {
                let top = ui.cursor().min;
                self.node(ui, "Sharing", "group", Some(View::Sharing), None, "sharing");
                house::target(ui.ctx(), "drive:sharing", Rect::from_min_size(top, vec2(ui.available_width(), 34.0)));
            }
            self.node(ui, "Recent", "schedule", Some(View::Recent), None, "recent");
            self.node(ui, "Starred", "star", Some(View::Starred), None, "starred");
            self.node(ui, "Bin", "delete", Some(View::Bin), None, "bin");
            // Photos' Locked folder, findable from the Drive too (it lives in Photo Mode).
            if LOCKED_PHOTOS_VISIBLE && self.photos_available() {
                let top = ui.cursor().min;
                if self.row(ui, "Locked", "lock", None, 0, false, false, "locked:", None) {
                    self.open_locked();
                }
                house::target(ui.ctx(), "drive:locked", Rect::from_min_size(top, vec2(ui.available_width(), 34.0)));
            }
            let top = ui.cursor().min;
            self.node(ui, "Storage", "sort", Some(View::Storage), None, "storage");
            house::target(ui.ctx(), "Storage", Rect::from_min_size(top, vec2(ui.available_width(), 34.0)));
            if let Some((used, _, free)) = self.storage {
                let text = match free {
                    Some(f) => format!("{} used of {} free", size_text(used), size_text(f)),
                    None => format!("{} used", size_text(used)),
                };
                ui.horizontal(|ui| {
                    ui.add_space(56.0);
                    ui.label(RichText::new(text).size(12.0).color(theme::text_dim()));
                });
            }
            if self.accounts && self.admin {
                ui.add_space(house::S);
                ui.separator();
                self.node(ui, "Everyone's files", "groups", Some(View::Everyone(String::new())), Some(""), "every");
            }
        });
    }

    /// The other Drive folders of Settings > Folders (card 140): each one a top-level entry under
    /// its own name, right after My files, read only when opened. Mounted folders that were not
    /// added there are not shown. Target: `drive:extra:<name>` (each folder).
    fn extra_folders_ui(&mut self, ui: &mut Ui) {
        // An extra folder chosen as My files is already the top of the tree.
        let tops: Vec<String> = self.extra_folders.iter().filter(|p| self.mine_root() != Some(p.as_str())).cloned().collect();
        if !self.accounts || tops.is_empty() {
            return;
        }
        for top in tops {
            // Its first level is read straight away, so its arrow shows when it has folders.
            self.ask_lazy(ui.ctx(), &top, "");
            let start = ui.cursor().min;
            self.tree(ui, &top, 0, "extra", &View::Mine);
            let name = top.rsplit('/').next().unwrap_or(&top).to_string();
            house::target(ui.ctx(), &format!("drive:extra:{name}"), Rect::from_min_size(start, vec2(ui.available_width(), 34.0)));
        }
    }

    /// Drive's "Locked" entry: into Photo Mode at its Locked tab, from a folder (Starbase Drive when
    /// the Drive shows no folder now, e.g. Recent or the bin).
    pub(super) fn open_locked(&mut self) {
        if let Some(v) = locked_view(self.view.as_ref(), &self.space) {
            self.navigate(v);
        }
        self.photos.open_locked(&self.store);
    }

    /// A row of the tree. `folder`: the folder it stands for (it can be opened up and dropped on).
    pub(super) fn node(&mut self, ui: &mut Ui, label: &str, icon: &str, view: Option<View>, folder: Option<&str>, kind: &str) {
        let key = format!("{kind}:{}", folder.unwrap_or(""));
        let has_children = match (kind, folder) {
            ("shared", _) => !self.shared_folders.is_empty(),
            ("every", _) => self.folders.iter().any(|f| !f.path.contains('/')),
            (_, Some(f)) => self.folders.iter().any(|x| parent_of(&x.path) == f && x.path != f),
            _ => false,
        };
        let current = view.is_some() && self.view == view;
        if self.row(ui, label, icon, None, 0, current, has_children, &key, folder.map(str::to_string)) {
            if let Some(v) = view {
                self.navigate(v);
            }
            if self.view == Some(View::Bin) {
                self.loading = true;
                self.load_bin(ui.ctx());
            }
        }
        if self.expanded.contains(&key) {
            match (kind, folder) {
                ("every", _) => {
                    let mut tops: Vec<String> =
                        self.folders.iter().filter(|f| !f.path.contains('/') && !f.path.is_empty()).map(|f| f.path.clone()).collect();
                    tops.sort();
                    for t in tops {
                        self.tree(ui, &t, 1, "every", &View::Everyone);
                    }
                }
                (_, Some(f)) if kind == "mine" => {
                    for c in self.children(f) {
                        self.tree(ui, &c, 1, "mine", &View::Mine);
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn children(&self, path: &str) -> Vec<String> {
        self.folder_children(path).into_iter().filter(|p| self.drive_path(p)).collect()
    }

    pub(super) fn folder_children(&self, path: &str) -> Vec<String> {
        let mut c: Vec<String> =
            self.folders.iter().filter(|f| parent_of(&f.path) == path && f.path != path && !f.path.is_empty()).map(|f| f.path.clone()).collect();
        c.sort_by_key(|p| name_of(p).to_lowercase());
        c
    }

    pub(super) fn tree(&mut self, ui: &mut Ui, path: &str, depth: usize, kind: &str, make: &dyn Fn(String) -> View) {
        let key = format!("{kind}:{path}");
        let view = make(path.to_string());
        let kids = self.children(path);
        let label = if kind == "every" && depth == 1 {
            let p = self.person(path);
            if p == "me" { "Starbase Drive".to_string() } else { p }
        } else {
            name_of(path).to_string()
        };
        let current = self.view.as_ref() == Some(&view);
        let colour = self.folder(path).and_then(|f| f.colour);
        let icon = if colour.is_some() { "folder_fill" } else { "folder" };
        if self.row(ui, &label, icon, colour, depth, current, !kids.is_empty(), &key, Some(path.to_string())) {
            self.navigate(view);
        }
        if self.expanded.contains(&key) {
            for k in kids {
                self.tree(ui, &k, depth + 1, kind, make);
            }
        }
    }

    /// Draws one tree row; returns true when it was clicked (not on its arrow).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn row(
        &mut self,
        ui: &mut Ui,
        label: &str,
        icon: &str,
        tint: Option<Color32>,
        depth: usize,
        current: bool,
        has_children: bool,
        key: &str,
        folder: Option<String>,
    ) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
        house::target(ui.ctx(), if key.starts_with("photos:") { key } else { label }, r);
        let p = ui.painter().clone();
        let dropping = self.dragging.is_some() && folder.is_some() && resp.contains_pointer();
        if current {
            p.rect_filled(r, 17, theme::drive_selection());
        } else if dropping || resp.hovered() {
            p.rect_filled(r, 17, theme::hover());
        }
        if dropping {
            p.rect_stroke(r, 17, Stroke::new(2.0, ACCENT), egui::StrokeKind::Inside);
            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("home_drop"), folder.clone().unwrap_or_default()));
        }
        let x = r.left() + (4.0 + depth as f32 * 16.0).min((r.width() - 76.0).max(4.0));
        let arrow = Rect::from_center_size(egui::pos2(x + 10.0, r.center().y), vec2(20.0, 20.0));
        let mut toggled = false;
        if has_children {
            house::target(ui.ctx(), &format!("{key}:toggle"), arrow);
            let open = self.expanded.contains(key);
            if let Some(img) = crate::icons::icon(if open { "expand_more" } else { "chevron_right" }) {
                img.paint_at(ui, arrow);
            }
            if ui.input(|i| {
                i.pointer.primary_clicked()
                    && i.pointer.interact_pos().is_some_and(|pos| ui.clip_rect().contains(pos) && arrow.expand(4.0).contains(pos))
            }) {
                toggled = true;
                if open {
                    self.expanded.remove(key);
                } else {
                    self.expanded.insert(key.to_string());
                }
            }
        }
        if let Some(img) = crate::icons::icon(icon) {
            let img = match tint {
                Some(c) => img.tint(c),
                None => img,
            };
            img.paint_at(ui, Rect::from_center_size(egui::pos2(x + 34.0, r.center().y), vec2(20.0, 20.0)));
        }
        let font = FontId::proportional(14.0);
        let galley = p.layout(label.to_string(), font, theme::text(), (r.right() - x - 56.0).max(0.0));
        p.galley(egui::pos2(x + 52.0, r.center().y - galley.size().y / 2.0), galley, theme::text());
        resp.clicked() && !toggled
    }
}

/// Where Drive's "Locked" entry goes first: nowhere when a folder is shown (Photo Mode opens
/// over it), else My files.
fn locked_view(view: Option<&View>, space: &str) -> Option<View> {
    match view {
        Some(View::Mine(_) | View::Shared(Some(_))) => None,
        Some(View::Everyone(p)) if !p.is_empty() => None,
        _ => Some(View::Mine(space.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Photos' "+ New" menu: New folder, then Upload photos (spelt right), each with an icon.
    #[test]
    fn photos_new_menu_rows() {
        assert_eq!(PHOTO_NEW.map(PhotoNew::label), ["Upload photos", "New folder"]);
        for row in PHOTO_NEW {
            assert!(!row.icon().is_empty(), "{row:?}");
        }
    }

    #[test]
    fn locked_entry_opens_over_a_folder() {
        let mine = |p: &str| View::Mine(p.into());
        for (view, want) in [
            (None, Some(mine("ada"))),
            (Some(View::Recent), Some(mine("ada"))),
            (Some(View::Sharing), Some(mine("ada"))),
            (Some(View::Starred), Some(mine("ada"))),
            (Some(View::Bin), Some(mine("ada"))),
            (Some(View::Storage), Some(mine("ada"))),
            (Some(View::Shared(None)), Some(mine("ada"))),
            (Some(View::Everyone(String::new())), Some(mine("ada"))),
            (Some(mine("ada/Pics")), None),
            (Some(View::Shared(Some("bob/Trip".into()))), None),
            (Some(View::Everyone("bob".into())), None),
        ] {
            assert_eq!(locked_view(view.as_ref(), "ada"), want, "{view:?}");
        }
    }
}
