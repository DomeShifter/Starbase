//! The home screen's left side: My files, Shared with me, Sharing, Recent, Starred, Bin and the folder tree.

use super::*;
use crate::foldertree;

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
        if self.view_only() {
            // A folder I can only view: New is greyed; the reason is the line under the title.
            ui.add_enabled_ui(false, |ui| header::new_button(ui, "New"));
            return;
        }
        let new = header::new_button(ui, "New");
        let open = egui::Popup::menu(&new).show(|ui| {
            house::menu(ui, 260.0);
            if self.view_only_here() {
                // Card 116: shown, but greyed, with the reason.
                house::menu_row(ui, Some("upload"), "Upload file", "", false);
                house::menu_row(ui, Some("drive_folder_upload"), "Upload folder", "", false);
                house::menu_row(ui, Some("create_new_folder"), "New folder", "", false);
                super::view_only_note(ui);
                return;
            }
            let Some(folder) = here.clone().or_else(|| self.mine_root().map(str::to_string)) else {
                ui.label("My files is unavailable.");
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

    /// The left list (and the narrow window's drawer): Drive's pages, a rule, then the folder
    /// tree filling the `height` left (card tree, mockup A).
    pub(super) fn left_ui(&mut self, ui: &mut Ui, height: f32) {
        let top = ui.cursor().top();
        ui.vertical(|ui| {
            if self.accounts {
                self.node(ui, "Shared with me", "folder_shared", Some(View::Shared(None)), None, "sharedlist");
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
        });
        foldertree::list_divider(ui);
        let used = ui.cursor().top() - top;
        self.folder_tree_ui(ui, (height - used).max(foldertree::ROW_H * 3.0));
    }

    /// The shared folder tree (card tree, PR 2): My files (and what is in it),
    /// then the extra folders of Settings > Folders, folders shared with me,
    /// and Everyone's files for admins). Targets: `drive:tree:*` (foldertree.rs).
    pub(super) fn folder_tree_ui(&mut self, ui: &mut Ui, height: f32) {
        self.ftree.nodes = self.tree_nodes();
        let extra = self.extra_tops();
        self.ftree.selected = self.view.as_ref().and_then(view_id).map(|id| match id.strip_prefix("m:") {
            Some(p) if extra.iter().any(|t| under(p, t)) => format!("x:{p}"),
            _ => id,
        });
        if let Some(e) = foldertree::tree_list_ui(ui, "drive", &mut self.ftree, height) {
            match e {
                foldertree::Event::Open(id) => {
                    // A server folder that could not be read: opening it tries again.
                    if let Some(p) = id.strip_prefix("x:")
                        && self.lazy_failed.remove(p)
                    {
                        self.lazy_asked.remove(&format!("{p}\n"));
                    }
                    if let Some(v) = id_view(&id) {
                        self.navigate(v);
                    }
                }
                foldertree::Event::Expand(id) => {
                    if let Some(p) = id.strip_prefix("x:") {
                        self.ask_lazy(ui.ctx(), p, "");
                    }
                }
            }
        }
        // Extra folders read their first level straight away, so their arrow shows.
        for top in extra {
            self.ask_lazy(ui.ctx(), &top, "");
        }
    }

    /// Loading / Failed for server (extra) folders, read one level at a time; others are Ready.
    pub(super) fn load_of(&self, pre: &str, path: &str) -> foldertree::Load {
        if pre != "x" {
            foldertree::Load::Ready
        } else if self.lazy_failed.contains(path) {
            foldertree::Load::Failed
        } else if self.lazy_asked.contains(&format!("{path}\n")) && !self.lazy_done.contains(path) {
            foldertree::Load::Loading
        } else {
            foldertree::Load::Ready
        }
    }

    /// The shown folder's access and load, for Share and the switch.
    pub(super) fn shown_state(&self) -> (foldertree::Access, foldertree::Load) {
        let p = match self.view.as_ref() {
            Some(View::Mine(p) | View::Shared(Some(p)) | View::Everyone(p)) => p.as_str(),
            _ => return (foldertree::Access::OnlyYou, foldertree::Load::Ready),
        };
        let access = if self.view_only() { foldertree::Access::CanView } else { foldertree::Access::OnlyYou };
        let extra = self.extra_tops().iter().any(|t| under(p, t));
        (access, if extra { self.load_of("x", p) } else { foldertree::Load::Ready })
    }

    /// The "Menu" drawer of a narrow window (below 760 px): a close button, then the folder
    /// tree. Opening a folder closes it. Targets: `drive:menu:close`, the tree's `drive:tree:*`.
    fn extra_tops(&self) -> Vec<String> {
        if !self.accounts {
            return Vec::new();
        }
        self.extra_folders.iter().filter(|p| self.mine_root() != Some(p.as_str())).cloned().collect()
    }

    /// Every row the tree may show (it only lists the expanded ones).
    /// Who can see or change the folder at `p`: the chip under a folder's title and the tree
    /// rows' words, for Drive and Photos alike.
    pub(super) fn access_of(&self, p: &str) -> foldertree::Access {
        match self.folder(p) {
            Some(f) if !may_edit(&f.role) => foldertree::Access::CanView,
            Some(f) => match &f.sharing {
                Some(s) if !s.people.is_empty() => foldertree::Access::Shared(s.people.len() as u32),
                _ if f.shared => foldertree::Access::Shared(1),
                _ => foldertree::Access::OnlyYou,
            },
            // A folder shared with me is often not in my folder list: its files' roles say it (card 170).
            None => {
                let folders: Vec<(&str, &str)> = self.folders.iter().map(|f| (f.path.as_str(), f.role.as_str())).collect();
                let files: Vec<(&str, &str)> = self.files.iter().map(|f| (f.folder.as_str(), f.role.as_str())).collect();
                if super::view_only_at(&folders, &files, p) { foldertree::Access::CanView } else { foldertree::Access::OnlyYou }
            }
        }
    }

    pub(super) fn tree_nodes(&self) -> Vec<foldertree::Node> {
        let counts = self.subtree_counts();
        let count = |p: &str| Some(counts.get(p).copied().unwrap_or(0));
        let access = |p: &str| self.access_of(p);
        let mut out = Vec::new();
        let walk = |out: &mut Vec<foldertree::Node>, pre: &str, top: &str, name: String, kind: foldertree::Kind, parent: Option<String>| {
            let mut stack = vec![(top.to_string(), name, parent)];
            while let Some((path, name, parent)) = stack.pop() {
                let id = format!("{pre}:{path}");
                let kids = self.folder_children(&path);
                let load = self.load_of(pre, &path);
                let owner = (kind == foldertree::Kind::Shared && parent.is_none()).then(|| self.person(path.split('/').next().unwrap_or("")));
                out.push(foldertree::Node {
                    id: id.clone(),
                    parent,
                    name,
                    kind,
                    owner,
                    access: access(&path),
                    count: count(&path),
                    load,
                    has_children: !kids.is_empty(),
                });
                for k in kids {
                    stack.push((k.clone(), name_of(&k).to_string(), Some(id.clone())));
                }
            }
        };
        use foldertree::Kind::{Added, Everyone, MyFiles, Shared};
        if let Some(root) = self.mine_root() {
            walk(&mut out, "m", root, "My files".to_string(), MyFiles, None);
        }
        for top in self.extra_tops() {
            walk(&mut out, "x", &top, name_of(&top).to_string(), Added, None);
        }
        if self.accounts {
            for top in &self.shared_folders {
                walk(&mut out, "s", top, name_of(top).to_string(), Shared, None);
            }
            if self.admin {
                out.push(foldertree::Node {
                    id: "e:".into(),
                    parent: None,
                    name: "Everyone's files".into(),
                    kind: Everyone,
                    owner: None,
                    access: foldertree::Access::Shared(self.people.len() as u32),
                    count: None,
                    load: foldertree::Load::Ready,
                    has_children: self.folders.iter().any(|f| !f.path.is_empty() && !f.path.contains('/')),
                });
                let mut tops: Vec<&str> = self.folders.iter().map(|f| f.path.as_str()).filter(|p| !p.is_empty() && !p.contains('/')).collect();
                tops.sort();
                for t in tops {
                    let name = match self.person(t) {
                        p if p == "me" => "My files".to_string(),
                        p => p,
                    };
                    walk(&mut out, "e", t, name, Everyone, Some("e:".into()));
                }
            }
        }
        out
    }

    /// Drive's "Locked" entry: into Photo Mode at its Locked tab, from a folder (My files when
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
            if p == "me" { "My files".to_string() } else { p }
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

/// The tree row id of a view (`m:`/`x:` My files and extra folders, `s:` shared, `e:` everyone).
pub(super) fn view_id(v: &View) -> Option<String> {
    match v {
        View::Mine(p) => Some(format!("m:{p}")),
        View::Shared(Some(p)) => Some(format!("s:{p}")),
        View::Everyone(p) if p.is_empty() => Some("e:".into()),
        View::Everyone(p) => Some(format!("e:{p}")),
        _ => None,
    }
}

/// The view a tree row opens.
pub(super) fn id_view(id: &str) -> Option<View> {
    let (pre, p) = id.split_once(':')?;
    let p = p.to_string();
    match pre {
        "m" | "x" => Some(View::Mine(p)),
        "s" => Some(View::Shared(Some(p))),
        "e" => Some(View::Everyone(p)),
        _ => None,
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

    fn seeded() -> Home {
        let mut h = Home::default();
        for p in ["a", "a/b", "a/b/c"] {
            h.folders.push(FolderRow { path: p.into(), role: "owner".into(), ..Default::default() });
        }
        for (id, folder) in [("1", "a"), ("2", "a/b"), ("3", "a/b/c")] {
            h.files.push(FileRow { id: id.into(), name: format!("f{id}.txt"), folder: folder.into(), ..Default::default() });
        }
        h
    }

    /// The tree lists My files' folders with counts that include subfolders.
    #[test]
    fn tree_rows_for_a_folder_set() {
        let h = seeded();
        let nodes = h.tree_nodes();
        let a = nodes.iter().find(|n| n.id == "m:a").expect("row a");
        assert_eq!(a.count, Some(h.scope_counts("a").1));
        assert!(a.has_children);
        assert_eq!(a.kind, foldertree::Kind::MyFiles);
        let c = nodes.iter().find(|n| n.id == "m:a/b/c").expect("row c");
        assert!(!c.has_children);
        assert_eq!(c.parent.as_deref(), Some("m:a/b"));
    }

    /// Card 170: the tree's number for a folder and the header's "with subfolders" number come
    /// from one counter, and both count the subfolders as items (the mockup's 214 = 214).
    #[test]
    fn tree_count_matches_header_with_subfolders() {
        let h = seeded();
        let nodes = h.tree_nodes();
        for n in nodes.iter().filter(|n| n.id.starts_with("m:")) {
            let path = &n.id[2..];
            assert_eq!(n.count, Some(h.scope_counts(path).1), "{path}");
        }
        let (here, all) = h.scope_counts("a");
        assert!(all > here, "a has subfolders, so the two numbers differ");
    }

    /// The switch flips the count line and what the list holds.
    #[test]
    fn switch_flips_count_line() {
        let mut h = seeded();
        h.view = Some(View::Mine("a".into()));
        let (here, all) = h.scope_counts("a");
        assert_eq!((here, all), (2, 5));
        let line = |h: &Home| foldertree::count_line(h.scope(), here, Some(all), ("item", "items"), foldertree::Who::Me);
        assert_eq!(line(&h), "2 items in this folder · 5 with subfolders");
        assert_eq!(h.contents().1.len(), 1);
        h.scope_all = true;
        assert_eq!(line(&h), "5 items with subfolders · 2 in this folder");
        assert_eq!(h.contents().1.len(), 3);
        let f3 = h.files[2].clone();
        assert_eq!(h.in_folder_line(&f3).as_deref(), Some("In b \u{203a} c"));
    }

    use egui_kittest::kittest::Queryable;

    fn row_ui(home: Home) -> egui_kittest::Harness<'static, Home> {
        let mut h =
            egui_kittest::Harness::builder().with_accessibility_check(false).build_ui_state(|ui, h: &mut Home| h.scope_row(ui, "a", false), home);
        h.run();
        h
    }

    /// kittest: the switch flips the count line on screen.
    #[test]
    fn kittest_switch_flips_count_line() {
        let mut home = seeded();
        home.view = Some(View::Mine("a".into()));
        let mut h = row_ui(home);
        assert!(h.query_by_label("2 items in this folder · 5 with subfolders").is_some());
        assert_eq!(h.state().head_shown["chip"], "Only you");
        h.get_by_label("Include subfolders").click();
        h.run();
        assert!(h.state().scope_all);
        assert!(h.query_by_label("5 items with subfolders · 2 in this folder").is_some());
    }

    /// kittest: a view-only folder greys Share and says why.
    #[test]
    fn kittest_viewer_reason_shown() {
        let mut home = seeded();
        home.accounts = true;
        home.folders.push(FolderRow { path: "bob/x".into(), owner: "bob".into(), role: "view".into(), ..Default::default() });
        home.files.push(FileRow { id: "9".into(), name: "a.txt".into(), folder: "bob/x".into(), ..Default::default() });
        home.people.insert("bob".into(), Person { name: "Sam".into() });
        home.view = Some(View::Shared(Some("bob/x".into())));
        let h = row_ui(home);
        assert!(h.query_by_label("Only people who can change this folder can share it").is_some());
        assert!(h.query_by_label("Share").is_some());
        // Card 170: the owner in the count line, and the note under the chip row.
        assert!(h.query_by_label("1 item · owner Sam").is_some());
        assert!(h.query_by_label("You can view this folder. To add or change files, ask Sam, who owns it.").is_some());
        let head = &h.state().head_shown;
        assert_eq!(head["chip"], "Can view");
        assert_eq!(head["reason"], "Only people who can change this folder can share it");
    }

    /// Card 170: a folder with nothing in it says "Empty" on the chip row and has no count line;
    /// the owner of a view-only folder whose account was removed is said so, never blank.
    #[test]
    fn kittest_empty_folder_and_removed_owner() {
        let mut home = seeded();
        home.folders.push(FolderRow { path: "a/empty".into(), ..Default::default() });
        home.view = Some(View::Mine("a/empty".into()));
        let h = row_ui(home);
        assert!(h.query_by_label("Empty").is_some());
        assert!(h.query_by_label("0 items").is_none());
        assert_eq!(h.state().head_shown["chip"], "Empty");
        assert!(h.state().head_shown["count"].is_null());
        let mut home = seeded();
        home.accounts = true;
        home.folders.push(FolderRow { path: "gone/x".into(), owner: "gone".into(), role: "view".into(), ..Default::default() });
        home.people.insert("bob".into(), Person { name: "Sam".into() });
        home.files.push(FileRow { id: "9".into(), name: "a.txt".into(), folder: "gone/x".into(), ..Default::default() });
        home.view = Some(View::Shared(Some("gone/x".into())));
        let h = row_ui(home);
        assert!(h.query_by_label("1 item · owner (removed account)").is_some());
    }

    /// A server folder that can't be read: Failed row, greyed switch and Share with the reason;
    /// while it is being read: Loading.
    #[test]
    fn failed_and_loading_server_folder() {
        let mut home = seeded();
        home.accounts = true;
        home.extra_folders = vec!["nas".into()];
        home.lazy_asked.insert("nas\n".into());
        let row = |h: &Home| h.tree_nodes().into_iter().find(|n| n.id == "x:nas").expect("nas row").load;
        assert_eq!(row(&home), foldertree::Load::Loading);
        home.lazy_failed.insert("nas".into());
        assert_eq!(row(&home), foldertree::Load::Failed);
        home.view = Some(View::Mine("nas".into()));
        let mut h = row_ui(home);
        assert!(h.query_by_label("Can't share while the folder can't be reached").is_some());
        // The switch is greyed: clicking it changes nothing.
        h.get_by_label("Include subfolders").click();
        h.run();
        assert!(!h.state().scope_all);
    }

    /// kittest: at 640 px a deep path's crumbs (and the "… ▾" fold) stop before Sort / Grid / List.
    #[test]
    fn kittest_crumbs_clear_of_view_buttons_640() {
        let mut home = seeded();
        for p in ["a/b/c/d", "a/b/c/d/A folder with a really very long name indeed"] {
            home.folders.push(FolderRow { path: p.into(), role: "owner".into(), ..Default::default() });
        }
        home.view = Some(View::Mine("a/b/c/d/A folder with a really very long name indeed".into()));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(640.0, 480.0)).with_accessibility_check(false).build_ui_state(
            |ui, h: &mut Home| {
                // "▾" is in the app's fonts but not the harness's defaults.
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                h.main_ui(ui)
            },
            home,
        );
        h.run();
        h.run();
        let (c, s) = (house::targets(&h.ctx), house::target_sizes(&h.ctx));
        let span = |k: &str| {
            let (x, w) = (c[k][0].as_f64().unwrap(), s[k][0].as_f64().unwrap());
            (x - w / 2.0, x + w / 2.0)
        };
        let more = span("drive:crumb:more");
        let crumbs = span("drive:crumbs");
        let sort = span("Sort");
        assert!(more.1 <= sort.0, "fold {more:?} under Sort {sort:?}");
        assert!(crumbs.1 <= sort.0 + 0.5, "crumb area {crumbs:?} reaches Sort {sort:?}");
    }

    /// kittest: in the "… ▾" crumb menu a 150-character folder name is ONE line high (cut with "...").
    fn crumb_menu_row_height(width: f32) {
        let long = "L".repeat(150);
        let mut home = seeded();
        let deep = format!("a/{long}/b/c/d/e/f/g");
        for p in [
            "a",
            &format!("a/{long}"),
            &format!("a/{long}/b"),
            &format!("a/{long}/b/c"),
            &format!("a/{long}/b/c/d"),
            &format!("a/{long}/b/c/d/e"),
            &format!("a/{long}/b/c/d/e/f"),
            deep.as_str(),
        ] {
            home.folders.push(FolderRow { path: p.into(), role: "owner".into(), ..Default::default() });
        }
        home.view = Some(View::Mine(deep));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(width, 600.0)).with_accessibility_check(false).build_ui_state(
            |ui, h: &mut Home| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                h.main_ui(ui)
            },
            home,
        );
        h.run();
        h.run();
        let c = house::targets(&h.ctx);
        let pos = egui::pos2(c["drive:crumb:more"][0].as_f64().unwrap() as f32, c["drive:crumb:more"][1].as_f64().unwrap() as f32);
        h.event(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        }
        h.run();
        h.run();
        let s = house::target_sizes(&h.ctx);
        let (k, size) = s.as_object().unwrap().iter().find(|(k, _)| k.starts_with("LLLL")).expect("the long folder's menu row");
        let high = size[1].as_f64().unwrap();
        assert!(high <= 40.0, "menu row {:.10} is {high} px high (width {width})", k);
    }

    #[test]
    fn kittest_crumb_menu_row_one_line_1280() {
        crumb_menu_row_height(1280.0);
    }

    #[test]
    fn kittest_crumb_menu_row_one_line_640() {
        crumb_menu_row_height(640.0);
    }

    /// A deep path folds its middle into "… ▾".
    #[test]
    fn deep_crumbs_fold() {
        assert_eq!(foldertree::crumbs(7, 5)[1], foldertree::Crumb::More(vec![1, 2, 3]));
    }

    /// A folder shared with me to view only: New and Share are blocked, with the reason.
    #[test]
    fn viewer_reason_shown() {
        let mut h = seeded();
        h.folders.push(FolderRow { path: "bob/x".into(), role: "view".into(), ..Default::default() });
        h.view = Some(View::Shared(Some("bob/x".into())));
        assert!(h.view_only());
        h.view = Some(View::Mine("a".into()));
        assert!(!h.view_only());
        assert_eq!(id_view("s:bob/x"), Some(View::Shared(Some("bob/x".into()))));
        assert_eq!(view_id(&View::Everyone(String::new())).as_deref(), Some("e:"));
    }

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

    /// Card 170: the folder root reads "My files" in the crumbs and place words, accounts on or off;
    /// "Starbase Drive" is only the product name.
    #[test]
    fn folder_root_is_called_my_files() {
        for accounts in [false, true] {
            let mut h = seeded();
            h.accounts = accounts;
            h.space = if accounts { "ada".into() } else { String::new() };
            let inner = if accounts { "ada/a/b" } else { "a/b" };
            h.view = Some(View::Mine(inner.into()));
            let words: Vec<String> = h.title().into_iter().map(|(l, _)| l).collect();
            assert_eq!(words.first().map(String::as_str), Some("My files"), "accounts {accounts}: {words:?}");
            assert!(h.place(inner).starts_with("My files"), "accounts {accounts}: {}", h.place(inner));
            assert!(!words.iter().any(|w| w.contains("Starbase Drive") || w == "All files"), "{words:?}");
        }
    }
}
