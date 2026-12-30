//! The home screen's left side: My files, Shared with me, Sharing, Recent, Starred, Bin and the folder tree.

use super::*;
use crate::foldertree;

/// Home's state for the folder tree's extra folders, read one at a time (card 348 H4).
#[derive(Default)]
pub(super) struct LazyTree {
    /// The extra folders granted to me (card 133): Drive lists them on the left. Their contents
    /// come one folder at a time when opened (`api/files?folder=`), never with the whole list.
    pub(super) extra_folders: Vec<String>,
    /// Extra-folder listings asked for ("folder\nsearch").
    pub(super) asked: HashSet<String>,
    /// The searches whose answer was cut short (each answer says so, replies can arrive in any order).
    pub(super) capped: HashSet<String>,
    /// Extra folders whose first listing came back, or failed (the tree's Loading / Failed rows).
    pub(super) done: HashSet<String>,
    pub(super) failed: HashSet<String>,
    /// The whole list left files out because the server's disk is full (card 547).
    pub(super) disk_full: bool,
    /// The extra folders' folders whose last answer did.
    pub(super) disk_full_in: HashSet<String>,
    /// Drive's "how much to show" switch: true = Include subfolders (remembered, `tree_scope_drive`).
    pub(super) scope_all: bool,
}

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
    /// Picks files from this computer and uploads them into `folder` (as they are), on the shared
    /// upload bar (card 193: one bar, big files in pieces that resume after a break).
    pub(super) fn upload_files_to(&self, ctx: &egui::Context, folder: &str) {
        let (inbox, ctx, to) = (self.inbox.clone(), ctx.clone(), super::DropTo::Drive(folder.to_string()));
        self.store.pick_files(Box::new(move |files| {
            inbox.borrow_mut().push(Reply::Picked(to.clone(), files));
            ctx.request_repaint();
        }));
    }

    /// Picks a folder from this computer and uploads it into `folder`, its sub-folders too.
    #[cfg_attr(not(any(test, target_arch = "wasm32")), allow(dead_code))]
    pub(super) fn upload_folder_to(&self, ctx: &egui::Context, folder: &str) {
        let (inbox, ctx, folder) = (self.inbox.clone(), ctx.clone(), folder.to_string());
        self.store.pick_folder(Box::new(move |files| {
            inbox.borrow_mut().push(Reply::PickedFolder(folder.clone(), files));
            ctx.request_repaint();
        }));
    }

    /// Makes "New folder" in `folder`; `go` opens `folder` first (when no folder is shown).
    pub(super) fn new_folder_in(&mut self, ctx: &egui::Context, folder: &str, go: bool) {
        call(&self.store, &self.inbox, ctx, Method::Post, format!("api/folders?path={}&name=New%20folder", enc(folder)), None, |b| {
            Reply::NewFolder(super::chosen_folder::Dir::made(&b))
        });
        if go {
            self.navigate(View::Mine(folder.to_string()));
        }
    }

    /// The "+ New" button at the top of the side menu (card 170 step 7, was in the top bar) and
    /// its menu: a spreadsheet, a document, a folder, or files from this computer, made in the
    /// folder shown (or in My files). Targets `drive:menu:new` and the old `New`.
    pub(super) fn new_ui(&mut self, ui: &mut Ui) {
        let here = self.here();
        if new_greyed(self.view_only(), self.view_only_here()) {
            // A folder I can only view (shared with me, or a "Can view" server folder): New is
            // greyed with the reason on hover (card 170 mockup frame 11).
            let r = ui.add_enabled_ui(false, drive_new_button).inner;
            if self.shown_drive().is_some() {
                let n = ui.label(RichText::new(super::drives::DRIVE_VIEW_ONLY).color(theme::text_dim()).size(12.0));
                house::target(ui.ctx(), "drive:menu:new:reason", n.rect);
            }
            r.on_disabled_hover_text(super::VIEW_ONLY);
            return;
        }
        let new = drive_new_button(ui);
        let open = egui::Popup::menu(&new).show(|ui| {
            house::menu(ui, 260.0);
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
                self.upload_folder_to(ui.ctx(), &folder);
            }
            house::menu_sep(ui);
            if house::menu_row(ui, Some("create_new_folder"), "New folder", "", true) {
                self.new_folder_in(ui.ctx(), &folder, here.is_none());
            }
            if self.drv.drives.is_some() && house::menu_row(ui, Some("folder_shared"), super::drives::NEW_DRIVE, "", true) {
                self.drv.new_drive = Some(String::new());
            }
            house::menu_sep(ui);
            // Card 293: each opens the shared New popup, saving in the folder shown.
            if house::menu_row(ui, Some("starsheets"), "New spreadsheet", "", true) {
                self.open_new(ui.ctx(), NewKind::Spreadsheet, &folder);
            }
            if house::menu_row(ui, Some("stardocs"), "New document", "", true) {
                self.open_new(ui.ctx(), NewKind::Document, &folder);
            }
            if self.store.has_slides() && house::menu_row(ui, Some("starslides"), "New presentation", "", true) {
                self.open_new(ui.ctx(), NewKind::Presentation, &folder);
            }
            #[cfg(target_arch = "wasm32")]
            if house::menu_row(ui, Some("starkanban"), "New Kanban board", "", true) {
                self.open_new(ui.ctx(), NewKind::Board, &folder);
            }
        });
        self.new_open = open.is_some();
    }

    /// Photos' "Upload" button, in the same place as Drive's New (the top of the side menu,
    /// card 170 step 7), with the same menu style: a new folder in the folder shown, or pictures
    /// from this computer (`grid`: a picture grid that takes uploads is shown). Targets
    /// `photos:menu:upload` and the old `photos:new`, `photos:upload`.
    /// `view_only`: the folder shown is one I can only view: Upload is greyed with the reason.
    pub(super) fn photo_new_ui(&mut self, ui: &mut Ui, folder: Option<&str>, grid: bool, view_only: bool) {
        if view_only {
            let r = ui.add_enabled_ui(false, |ui| house::side_top_button(ui, "photos:menu:upload", "upload", "Upload")).inner;
            house::target(ui.ctx(), "photos:new", r.rect);
            if self.shown_drive().is_some() {
                let n = ui.label(RichText::new(super::drives::DRIVE_VIEW_ONLY).color(theme::text_dim()).size(12.0));
                house::target(ui.ctx(), "drive:menu:new:reason", n.rect);
            }
            r.on_disabled_hover_text(super::VIEW_ONLY);
            return;
        }
        let new = house::side_top_button(ui, "photos:menu:upload", "upload", "Upload");
        house::target(ui.ctx(), "photos:new", new.rect);
        house::target(ui.ctx(), "photos:upload", new.rect);
        self.photos.up.btn = Some([new.rect.center().x, new.rect.center().y]);
        let open = egui::Popup::menu(&new).show(|ui| {
            house::menu(ui, 260.0);
            for row in PHOTO_NEW {
                let enabled = match row {
                    PhotoNew::Folder => folder.is_some(),
                    PhotoNew::Upload => grid,
                };
                let clicked = house::menu_row(ui, Some(row.icon()), row.label(), "", enabled);
                // Card 181: `photos:upload:files` (pictures from this computer), `photos:upload:folder`.
                if let Some(r) = house::target_rect(ui.ctx(), row.label()) {
                    let name = match row {
                        PhotoNew::Folder => "photos:upload:folder",
                        PhotoNew::Upload => "photos:upload:files",
                    };
                    house::target(ui.ctx(), name, r);
                }
                if !clicked {
                    continue;
                }
                match (row, folder) {
                    (PhotoNew::Folder, Some(folder)) => {
                        let url = format!("api/folders?path={}&name=New%20folder", enc(folder));
                        call(&self.store, &self.inbox, ui.ctx(), Method::Post, url, None, |b| Reply::NewFolder(super::chosen_folder::Dir::made(&b)));
                    }
                    (PhotoNew::Upload, _) => self.photos.upload_pick(ui.ctx(), &self.store, folder.map(str::to_string)),
                    (PhotoNew::Folder, None) => {}
                }
            }
        });
        self.new_open = open.is_some();
    }

    /// Drive's left column (and the narrow window's drawer), drawn only through the shared
    /// side menu (card 170 D1): My files, added folders, folders shared with me, a gap,
    /// Everyone's files (owner), a line, the views, Storage. Targets: `drive:tree:*`,
    /// `drive:menu:*`, plus the old names ("Recent", "drive:sharing", "Storage", ...).
    pub(super) fn left_ui(&mut self, ui: &mut Ui, height: f32) {
        self.ftree.nodes = self.tree_nodes();
        self.ftree.apply_defaults();
        let extra = self.extra_tops();
        let selected = self.view.as_ref().and_then(view_id).map(|id| match id.strip_prefix("m:") {
            Some(p) if extra.iter().any(|t| under(p, t)) => format!("x:{p}"),
            _ => id,
        });
        // A folder opened from anywhere (crumbs, a double click, a link) opens the tree down to it.
        if let Some(id) = selected.as_deref()
            && self.ftree.selected.as_deref() != Some(id)
        {
            self.ftree.reveal(id);
        }
        self.ftree.selected = selected;
        let views = self.drive_views();
        let rows: Vec<foldertree::ViewRow<'_>> =
            views.iter().map(|(key, label, icon, count)| foldertree::ViewRow { key, label, icon, count: *count }).collect();
        let open = self.view.as_ref().and_then(drive_view_key);
        let storage = self.storage_words();
        let drawer = ui.ctx().content_rect().width() < foldertree::DRAWER_BELOW;
        let menu = foldertree::Menu { views: &rows, view: open, storage: Some(storage.as_deref()), height, drawer, folders: true };
        // The tree is lent to the menu while New (which needs all of `self`) draws in its slot.
        // Files being dragged may land on a tree row, never the folder they are in (card 230).
        self.ftree.drag_refuse = self.dragging.as_ref().map(|items| self.drag_refused(items));
        let mut tree = std::mem::take(&mut self.ftree);
        let event = foldertree::side_menu(ui, "drive", &mut tree, menu, |ui| self.new_ui(ui));
        self.ftree = tree;
        if let Some(to) = self.ftree.drop_on.take().as_deref().and_then(tree_path) {
            ui.ctx().data_mut(|m| m.insert_temp(egui::Id::unique("home_drop"), to));
        }
        // Right-click on a folder row: the folder card's own menu (card 229).
        let seen = std::mem::take(&mut self.ftree.row_seen);
        foldertree::row_menus(seen, |ui, id| self.tree_row_menu(ui, id));
        // The old target names, so older scripts still find the rows.
        let ctx = ui.ctx().clone();
        for (key, label, _, _) in &views {
            if let Some(r) = house::target_rect(&ctx, &format!("drive:menu:view:{key}")) {
                house::target(&ctx, label, r);
                house::target(&ctx, &format!("drive:{key}"), r);
            }
        }
        // The old "Shared with me" view row's names now find the heading row (card 316).
        if let Some(r) = house::target_rect(&ctx, "drive:tree:row:h:shared") {
            for name in ["Shared with me", "drive:shared", "drive:menu:view:shared"] {
                house::target(&ctx, name, r);
            }
        }
        if let Some(r) = house::target_rect(&ctx, "drive:menu:storage") {
            house::target(&ctx, "Storage", r);
        }
        match event {
            Some(foldertree::MenuEvent::Folder(foldertree::Event::Open(id))) => {
                // A server folder that could not be read: opening it tries again.
                if let Some(p) = id.strip_prefix("x:") {
                    self.retry_folder(p);
                }
                if let Some(v) = id_view(&id) {
                    self.navigate(v);
                }
            }
            Some(foldertree::MenuEvent::Folder(foldertree::Event::Rename(id, name))) => {
                if let Some(p) = tree_path(&id) {
                    let item = self.tree_named(&p);
                    self.commit_rename(&ctx, &item, &name, false);
                }
            }
            Some(foldertree::MenuEvent::Folder(foldertree::Event::Expand(id))) => {
                if let Some(p) = id.strip_prefix("x:") {
                    self.ask_lazy(&ctx, p, "");
                }
            }
            Some(foldertree::MenuEvent::View(key)) if key == "locked" => self.open_locked(),
            Some(foldertree::MenuEvent::View(key)) => {
                if let Some(v) = key_drive_view(&key) {
                    self.navigate(v);
                }
                if self.view == Some(View::Bin) {
                    self.load_bin(&ctx);
                }
            }
            Some(foldertree::MenuEvent::Storage) => self.navigate(View::Storage),
            None => {}
        }
        // Extra folders read their first level straight away, so their arrow shows.
        for top in extra {
            self.ask_lazy(&ctx, &top, "");
        }
    }

    /// The tree rows dragged `items` must not land on: the folders they are in, and a dragged
    /// folder itself (card 230).
    pub(super) fn drag_refused(&self, items: &[Item]) -> std::collections::BTreeSet<String> {
        let mut no = std::collections::BTreeSet::new();
        for it in items {
            let mut paths = vec![];
            match it {
                Item::File(id) => paths.extend(self.file(id).map(|f| f.folder.clone())),
                Item::Folder(p) => paths.extend([p.to_string(), parent_of(p).to_string()]),
            }
            for p in paths {
                no.extend(["m", "x", "s", "e"].map(|pre| format!("{pre}:{p}")));
            }
        }
        // The headings are not folders: nothing is dropped on them (card 316).
        no.extend(["h:shared", "h:drives", "e:"].map(String::from));
        no
    }

    /// A folder row's right-click menu (card 229): the folder card's menu; its Rename edits
    /// the name in the row itself.
    pub(super) fn tree_row_menu(&mut self, ui: &mut Ui, id: &str) {
        let Some(path) = tree_path(id).filter(|p| !p.is_empty()) else {
            ui.close();
            return;
        };
        let item = Item::Folder(self.dir(&path));
        self.item_menu(ui, &item);
        if let Some((Item::Folder(r), text, _)) = &self.renaming
            && **r == path
        {
            self.held.tree = Some(r.clone());
            self.ftree.renaming = Some((id.to_string(), text.clone(), true));
            self.renaming = None;
        }
    }

    /// Drive's view rows in menu order (card 170 D2, A2): key, label, icon, count when known.
    pub(super) fn drive_views(&self) -> Vec<(&'static str, &'static str, &'static str, Option<u64>)> {
        let starred = (self.files.iter().filter(|f| f.starred).count() + self.folders.iter().filter(|f| f.starred).count()) as u64;
        let mut v = vec![("recent", "Recent", "schedule", None), ("starred", "Starred", "star", (starred > 0).then_some(starred))];
        if self.accounts {
            // Shared with me is the heading in the tree above (card 316), not a view row.
            let sharing =
                (self.folders.iter().filter(|f| f.sharing.is_some()).count() + self.files.iter().filter(|f| f.sharing.is_some()).count()) as u64;
            v.push(("sharing", "Sharing", "group", (sharing > 0).then_some(sharing)));
        }
        v.push(("bin", "Bin", "delete", self.my_bin_count()));
        // Photos' Locked folder, findable from the Drive too (desktop only, A2).
        if LOCKED_PHOTOS_VISIBLE && self.photos_available() {
            v.push(("locked", "Locked", "lock", None));
        }
        v
    }

    /// The words under Storage: "412 GB used of 2 TB" (the disk size the server sends; used + free from an older server), or just what is used. A size the server could not read is said to be not known.
    pub(super) fn storage_words(&self) -> Option<String> {
        let (used, _, free, total) = self.storage?;
        let Some(used) = used else { return Some("Used space not known".into()) };
        Some(match (total, free) {
            (Some(t), _) => format!("{} used of {}", size_text(used), size_text(t)),
            (None, Some(f)) => format!("{} used of {}", size_text(used), size_text(used + f)),
            (None, None) => format!("{} used", size_text(used)),
        })
    }

    /// Loading / Failed for server (extra) folders, read one level at a time; others are Ready.
    pub(super) fn load_of(&self, pre: &str, path: &str) -> foldertree::Load {
        if pre != "x" {
            foldertree::Load::Ready
        } else if self.lazy.failed.contains(path) {
            foldertree::Load::Failed
        } else if self.lazy.asked.contains(&format!("{path}\n")) && !self.lazy.done.contains(path) {
            foldertree::Load::Loading
        } else {
            foldertree::Load::Ready
        }
    }

    /// Read a server folder that could not be read again (its menu row, or the page's Try again).
    pub(super) fn retry_folder(&mut self, p: &str) {
        // The folder itself, or the server folder above it whose read failed.
        let failed: Vec<String> = self.lazy.failed.iter().filter(|f| under(p, f)).cloned().collect();
        for f in failed {
            self.lazy.failed.remove(&f);
            self.lazy.asked.remove(&format!("{f}\n"));
        }
    }

    /// The shown folder, when it is a server folder that could not be read (card 170 frame 7).
    pub(super) fn unreachable_shown(&self) -> Option<String> {
        match self.view.as_ref() {
            Some(View::Mine(p) | View::Shared(Some(p)) | View::Everyone(p) | View::Drive(_, p))
                if self.shown_state().1 == foldertree::Load::Failed =>
            {
                Some(p.clone())
            }
            _ => None,
        }
    }

    /// The shown folder's access and load, for Share and the switch.
    pub(super) fn shown_state(&self) -> (foldertree::Access, foldertree::Load) {
        let p = match self.view.as_ref() {
            Some(View::Mine(p) | View::Shared(Some(p)) | View::Everyone(p) | View::Drive(_, p)) => p.as_str(),
            _ => return (foldertree::Access::OnlyYou, foldertree::Load::Ready),
        };
        // The same words as the folder's row: a share given to me as "Can view" turns Share off.
        let access = self.access_of(p);
        let extra = self.extra_tops().iter().any(|t| under(p, t));
        // A folder inside a server folder that could not be read can't be reached either (not "missing").
        let load = if !extra {
            foldertree::Load::Ready
        } else if self.lazy.failed.iter().any(|f| under(p, f)) {
            foldertree::Load::Failed
        } else {
            self.load_of("x", p)
        };
        (access, load)
    }

    /// The "Menu" drawer of a narrow window (below 760 px): a close button, then the folder
    /// tree. Opening a folder closes it. Targets: `drive:menu:drawer`, the tree's `drive:tree:*`.
    fn extra_tops(&self) -> Vec<String> {
        if !self.accounts {
            return Vec::new();
        }
        self.lazy.extra_folders.iter().filter(|p| self.mine_root() != Some(p.as_str())).cloned().collect()
    }

    /// Every row the tree may show (it only lists the expanded ones).
    /// Who can see or change the folder at `p`: the chip under a folder's title and the tree
    /// rows' words, for Drive and Photos alike.
    pub(super) fn access_of(&self, p: &str) -> foldertree::Access {
        // A folder shared with me reads as it was given, even to the server's owner (card 170).
        if let Some(role) = self.shared_folders.iter().find(|t| under(p, t)).and_then(|t| self.shared_roles.get(t)) {
            return if may_edit(role) { foldertree::Access::CanEdit } else { foldertree::Access::CanView };
        }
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
                let owner = (kind == foldertree::Kind::Shared && parent.is_none()).then(|| self.person(&self.owner_of(&path)));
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
                    colour: self.folder(&path).and_then(|f| f.colour),
                });
                for k in kids {
                    stack.push((k.clone(), name_of(&k).to_string(), Some(id.clone())));
                }
            }
        };
        use foldertree::Kind::{Added, MyFiles};
        if let Some(root) = self.mine_root() {
            walk(&mut out, "m", root, "My files".to_string(), MyFiles, None);
        }
        for top in self.extra_tops() {
            walk(&mut out, "x", &top, name_of(&top).to_string(), Added, None);
        }
        // Shared with me, Shared drives and Everyone's files: one builder for Drive and Photos.
        let added = self.extra_tops();
        // A shared folder that is also an added folder shows once, as the added one (A7).
        let shared = self
            .shared_folders
            .iter()
            .filter(|t| !added.contains(t))
            .map(|t| foldertree::sources::SharedTop {
                path: t.clone(),
                name: name_of(t).to_string(),
                owner_name: self.person(&self.owner_of(t)),
                access: access(t),
                count: count(t),
                load: self.load_of("s", t),
            })
            .collect::<Vec<_>>();
        let shared_len = shared.len();
        let mut spaces: Vec<(String, String)> = self
            .folders
            .iter()
            .map(|f| f.path.as_str())
            .filter(|p| !p.is_empty() && !p.contains('/'))
            .map(|p| (p.to_string(), self.person(p)))
            .collect();
        spaces.sort();
        let children = |p: &str| self.folder_children(p);
        let folder_node = |pre: &str, path: &str, kind: foldertree::Kind| foldertree::Node {
            id: format!("{pre}:{path}"),
            parent: None,
            name: name_of(path).to_string(),
            kind,
            owner: None,
            access: access(path),
            count: count(path),
            load: self.load_of(pre, path),
            has_children: !self.folder_children(path).is_empty(),
            colour: self.folder(path).and_then(|f| f.colour),
        };
        out.extend(foldertree::sources::source_nodes(&foldertree::sources::Sources {
            shared,
            // The heading counts what its page lists: shared folders (added ones too) and single files.
            shared_extra: (self.shared_folders.len() - shared_len) as u64 + self.shared_files.len() as u64,
            drives: self.drive_nodes(&folder_node),
            spaces,
            me: &self.space,
            admin: self.admin,
            accounts: self.accounts,
            children: &children,
            folder_node: &folder_node,
        }));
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

    /// A folder's subfolders, sorted by name: from the listing's index (card 337: a scan of
    /// every folder, for each folder in the tree, every frame).
    pub(super) fn folder_children(&self, path: &str) -> Vec<String> {
        self.index().children.get(path).cloned().unwrap_or_default()
    }
}

/// The side-menu key of a Drive view (none for a folder: a folder is highlighted in the tree).
pub(super) fn drive_view_key(v: &View) -> Option<&'static str> {
    Some(match v {
        View::Recent => "recent",
        View::Starred => "starred",
        View::Sharing => "sharing",
        View::Bin => "bin",
        View::Storage => "storage",
        _ => return None,
    })
}

/// The view a side-menu key opens.
pub(super) fn key_drive_view(key: &str) -> Option<View> {
    Some(match key {
        "recent" => View::Recent,
        "starred" => View::Starred,
        "shared" => View::Shared(None),
        "sharing" => View::Sharing,
        "bin" => View::Bin,
        "storage" => View::Storage,
        _ => return None,
    })
}

/// The tree row id of a view (`m:`/`x:` My files and extra folders, `s:` shared, `e:` everyone).
pub(super) fn view_id(v: &View) -> Option<String> {
    match v {
        View::Mine(p) => Some(format!("m:{p}")),
        View::Shared(Some(p)) => Some(format!("s:{p}")),
        View::Shared(None) => Some(foldertree::sources::HEAD_SHARED.into()),
        View::Drives => Some(foldertree::sources::HEAD_DRIVES.into()),
        View::Drive(_, p) => Some(format!("d:{p}")),
        View::Everyone(p) if p.is_empty() => Some("e:".into()),
        View::Everyone(p) => Some(format!("e:{p}")),
        _ => None,
    }
}

/// The folder a tree row stands for, if it is one that can be renamed, starred or dropped on
/// (not Everyone's files itself).
pub(super) fn tree_path(id: &str) -> Option<String> {
    match id_view(id)? {
        View::Mine(p) => Some(p),
        View::Shared(Some(p)) | View::Everyone(p) if !p.is_empty() => Some(p),
        View::Drive(_, p) if p.contains('/') => Some(p),
        _ => None,
    }
}

/// The view a tree row opens.
pub(super) fn id_view(id: &str) -> Option<View> {
    let (pre, p) = id.split_once(':')?;
    let p = p.to_string();
    match pre {
        // The Shared with me heading opens the page of everything shared with me.
        "h" if p == "shared" => Some(View::Shared(None)),
        "h" if p == "drives" => Some(View::Drives),
        "d" => Some(View::Drive(drives::drive_id_of(&p)?.to_string(), p)),
        "m" | "x" => Some(View::Mine(p)),
        "s" => Some(View::Shared(Some(p))),
        "e" => Some(View::Everyone(p)),
        _ => None,
    }
}

/// Where Drive's "Locked" entry goes first: nowhere when a folder is shown (Photo Mode opens
/// over it), else My files.
/// Drive's "+ New" at the top of the side menu (card 170 step 7): `drive:menu:new`, and the old
/// target `New` that scripts click.
/// Whether Drive's New is greyed: in a folder shared with me as a viewer, or any "Can view"
/// folder (card 170 mockup frame 11).
fn new_greyed(view_only: bool, view_only_here: bool) -> bool {
    view_only || view_only_here
}

fn drive_new_button(ui: &mut Ui) -> egui::Response {
    let r = house::side_top_button(ui, "drive:menu:new", "add", "New");
    house::target(ui.ctx(), "New", r.rect);
    r
}

fn locked_view(view: Option<&View>, space: &str) -> Option<View> {
    match view {
        Some(View::Mine(_) | View::Shared(Some(_))) => None,
        Some(View::Everyone(p)) if !p.is_empty() => None,
        _ => Some(View::Mine(space.to_string())),
    }
}

#[cfg(test)]
pub(in crate::home) mod tests {
    #[test]
    fn card170_new_is_greyed_in_any_view_only_folder() {
        assert!(super::new_greyed(true, false), "shared with me as viewer");
        assert!(super::new_greyed(false, true), "a Can view server folder");
        assert!(!super::new_greyed(false, false), "my own folder");
    }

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

    /// A family Drive: my space "me" with Docs/Tax 2026, an added server folder, a folder Sam
    /// shared with me, and Sam's own space (owner sees it under Everyone's files).
    fn family(admin: bool) -> Home {
        let mut h = Home { accounts: true, admin, space: "me".into(), ..Default::default() };
        for (p, role) in [("me", "owner"), ("me/Docs", "owner"), ("me/Docs/Tax 2026", "owner"), ("sam", "viewer"), ("sam/Holiday 2024", "viewer")] {
            h.folders.push(FolderRow { path: p.into(), role: role.into(), ..Default::default() });
        }
        h.lazy.extra_folders = vec!["nas".into()];
        h.shared_folders = vec!["sam/Holiday 2024".into()];
        h
    }

    /// Remembers every API call (cards 229/230 tests); answers nothing.
    #[derive(Default)]
    pub(in crate::home) struct Rec(pub std::cell::RefCell<Vec<String>>);

    impl crate::store::Store for Rec {
        fn call(&self, _: &egui::Context, _: Method, url: &str, _: Option<Vec<u8>>, _: crate::store::Done) {
            self.0.borrow_mut().push(url.to_string());
        }
        fn open(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn pick_files(&self, _: crate::store::GotFile) {}
        fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn setting(&self, _: &str) -> Option<String> {
            None
        }
        fn set_setting(&self, _: &str, _: &str) {}
    }

    /// Gives `h` a recording store; the returned handle reads what it was asked.
    pub(in crate::home) fn recording(h: &mut Home) -> std::rc::Rc<Rec> {
        let rec = std::rc::Rc::new(Rec::default());
        h.store = crate::store::Backend(rec.clone());
        rec
    }

    fn press(h: &mut egui_kittest::Harness<'_, Home>, at: egui::Pos2, button: egui::PointerButton) {
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(2);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(3);
        }
    }

    /// Right-clicks a tree row and clicks `label` in its menu (row rects from the test hook).
    pub(in crate::home) fn row_menu_pick(h: &mut egui_kittest::Harness<'_, Home>, row: &str, label: &str) {
        let c = house::targets(&h.ctx)[row].clone();
        let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
        press(h, at, egui::PointerButton::Secondary);
        let r = h.state().menu_rects.iter().find(|(l, _)| l == label).map(|(_, r)| *r).unwrap_or_else(|| panic!("no {label} in the row menu"));
        press(h, r.center(), egui::PointerButton::Primary);
    }

    /// Types after the in-place name and presses Enter.
    pub(in crate::home) fn type_enter(h: &mut egui_kittest::Harness<'_, Home>, more: &str) {
        h.event(egui::Event::Key { key: egui::Key::End, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
        h.event(egui::Event::Text(more.into()));
        h.run_steps(2);
        h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
        h.run_steps(3);
    }

    /// kittest, card 229: right-click a Drive tree row → Star stars that folder; Rename edits
    /// the name in the row and Enter renames it.
    #[test]
    fn kittest_tree_row_menu_star_and_rename() {
        let mut home = family(true);
        let rec = recording(&mut home);
        home.ftree.expanded.insert("m:me".into());
        let mut h = menu_ui(home, vec2(1280.0, 800.0));
        row_menu_pick(&mut h, "drive:tree:row:m:me/Docs", "Star");
        assert!(rec.0.borrow().iter().any(|u| u == "api/folders/star?path=me%2FDocs"), "{:?}", rec.0.borrow());
        row_menu_pick(&mut h, "drive:tree:row:m:me/Docs", "Rename");
        assert_eq!(h.state().ftree.renaming.as_ref().map(|r| r.0.as_str()), Some("m:me/Docs"), "renames in the row");
        assert!(house::targets(&h.ctx).get("drive:tree:rename").is_some(), "the name box shows");
        type_enter(&mut h, " old");
        assert!(h.state().ftree.renaming.is_none());
        assert!(rec.0.borrow().iter().any(|u| u == "api/folders/rename?path=me%2FDocs&name=Docs%20old"), "{:?}", rec.0.borrow());
    }

    /// kittest, card 230: dragged files let go over a tree row move there (the row is the drop
    /// target); over the folder they are already in, nothing moves.
    #[test]
    fn kittest_drop_files_on_tree_row_moves_them() {
        let mut home = family(true);
        home.files.push(FileRow { id: "9".into(), name: "a.txt".into(), folder: "me/Docs".into(), owner: "me".into(), ..Default::default() });
        let rec = recording(&mut home);
        home.ftree.expanded.insert("m:me".into());
        home.ftree.expanded.insert("m:me/Docs".into());
        let size = vec2(1280.0, 800.0);
        let mut h = egui_kittest::Harness::builder().with_size(size).build_ui_state(
            move |ui, h: &mut Home| {
                h.left_ui(ui, size.y - 80.0);
                h.drag_ui(&ui.ctx().clone());
            },
            home,
        );
        h.run_steps(3);
        let at = |h: &egui_kittest::Harness<'_, Home>, k: &str| {
            let c = house::targets(&h.ctx)[k].clone();
            egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32)
        };
        let drop = |h: &mut egui_kittest::Harness<'_, Home>, p: egui::Pos2| {
            h.state_mut().dragging = Some(vec![Item::File("9".into())]);
            h.event(egui::Event::PointerMoved(p));
            h.run_steps(2);
            let over = h.state().dragging.is_some();
            h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
            h.run_steps(2);
            assert!(over && h.state().dragging.is_none(), "letting go ends the drag");
        };
        // Its own folder refuses it.
        let own = at(&h, "drive:tree:row:m:me/Docs");
        drop(&mut h, own);
        assert!(!rec.0.borrow().iter().any(|u| u.contains("/move")), "{:?}", rec.0.borrow());
        let tax = at(&h, "drive:tree:row:m:me/Docs/Tax 2026");
        drop(&mut h, tax);
        assert!(rec.0.borrow().iter().any(|u| u == "api/files/9/move?folder=me%2FDocs%2FTax%202026"), "{:?}", rec.0.borrow());
    }

    fn menu_ui(home: Home, size: egui::Vec2) -> egui_kittest::Harness<'static, Home> {
        let mut h = egui_kittest::Harness::builder().with_size(size).build_ui_state(move |ui, h: &mut Home| h.left_ui(ui, size.y - 80.0), home);
        h.run_steps(3);
        h
    }

    fn tops(h: &egui_kittest::Harness<'_, Home>) -> Vec<String> {
        let t = &h.state().ftree;
        rows(h).iter().filter_map(|id| t.node(id)).filter(|n| n.parent.is_none()).map(|n| n.name.clone()).collect()
    }

    fn rows(h: &egui_kittest::Harness<'_, Home>) -> Vec<String> {
        serde_json::from_value(h.state().ftree.snapshot()["rows"].clone()).unwrap_or_default()
    }

    /// kittest, card 170 step 7: "+ New" is the first thing in the side menu, above My files,
    /// under both its names, and a click opens its menu.
    #[test]
    fn kittest_new_tops_the_side_menu() {
        let mut h = menu_ui(family(true), vec2(1280.0, 800.0));
        let t = house::targets(&h.ctx);
        let y = |k: &str| t.get(k).and_then(|c| c[1].as_f64()).unwrap_or_else(|| panic!("missing target {k}"));
        assert_eq!(y("New"), y("drive:menu:new"));
        assert!(y("drive:menu:new") < y("drive:tree:row:m:me"), "New sits above My files");
        let size = house::target_sizes(&h.ctx)["drive:menu:new"].clone();
        let (w, ht) = (size[0].as_f64().expect("w"), size[1].as_f64().expect("h"));
        assert_eq!(ht as f32, starbase_design::ui::SIDE_TOP_H);
        let left = t["drive:menu:new"][0].as_f64().expect("x") - w / 2.0;
        assert!(left < 12.0, "New starts at the column's left: {left}");
        click(&mut h, "drive:menu:new");
        assert!(h.state().new_open, "a click opens New's menu");
    }

    fn click(h: &mut egui_kittest::Harness<'_, Home>, target: &str) {
        let c = house::targets(&h.ctx)[target].clone();
        let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(3);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(3);
        }
    }

    /// kittest, card 170 D1: the owner's menu order, then the views, then Storage.
    #[test]
    fn kittest_menu_order_owner() {
        let h = menu_ui(family(true), vec2(1280.0, 800.0));
        assert_eq!(tops(&h), ["My files", "nas", "Shared with me", "Everyone's files"]);
        let t = &h.state().ftree;
        let notes = t.snapshot()["notes"].clone();
        assert!(notes.as_array().is_some_and(|n| n.iter().any(|w| w == "sam · Can view")), "{notes}");
        assert!(notes.as_array().is_some_and(|n| n.iter().any(|w| w == "All accounts")), "{notes}");
        assert!(t.lines().contains(&foldertree::Line::Gap));
        assert_eq!(t.menu.views, ["recent", "starred", "sharing", "bin"]);
        assert!(t.menu.storage);
        assert!(t.menu.views_in_sight, "views and Storage fit at 1280x800");
        for target in [
            "drive:menu:view:recent",
            "drive:menu:view:bin",
            "drive:menu:storage",
            "drive:menu:line",
            "drive:tree:row:m:me",
            "Recent",
            "drive:sharing",
            "Storage",
        ] {
            assert!(house::targets(&h.ctx).get(target).is_some(), "missing target {target}");
        }
        let views = h.state().drive_views();
        assert!(views.iter().any(|v| v.0 == "sharing" && v.3.is_none()), "{views:?}");
        let every = h.state().tree_nodes().into_iter().find(|n| n.id == "e:").expect("everyone");
        // Other accounts only: sam (Holiday 2024 = 1); my own space is not repeated (card 316).
        assert_eq!(every.count, Some(1));
        assert!(h.state().tree_nodes().iter().all(|n| n.id != "e:me"), "no second My files");
    }

    /// kittest, D1: a family member sees no gap and no Everyone's files.
    #[test]
    fn kittest_menu_order_family_member() {
        let h = menu_ui(family(false), vec2(1280.0, 800.0));
        assert_eq!(tops(&h), ["My files", "nas", "Shared with me"]);
        assert!(!h.state().ftree.lines().contains(&foldertree::Line::Gap));
    }

    /// kittest, card 316 step 1: the folders shared with me sit under a "Shared with me"
    /// heading, one level in, drawn after My files; they are no longer rows at My files' level.
    #[test]
    fn kittest_card316_shared_folders_sit_under_the_heading() {
        let h = menu_ui(family(true), vec2(1280.0, 800.0));
        let t = &h.state().ftree;
        assert_eq!(tops(&h), ["My files", "nas", "Shared with me", "Everyone's files"]);
        let heading = t.node("h:shared").expect("the Shared with me heading");
        assert_eq!(heading.name, "Shared with me");
        let shared = t.node("s:sam/Holiday 2024").expect("the shared folder");
        assert_eq!(shared.parent.as_deref(), Some("h:shared"), "under the heading, not at My files' level");
        assert_eq!(t.note(shared).as_deref(), Some("sam \u{b7} Can view"));
        let depth = |id: &str| {
            t.lines().into_iter().find_map(|l| if let foldertree::Line::Row { id: i, depth, .. } = l { (i == id).then_some(depth) } else { None })
        };
        assert_eq!(depth("h:shared"), Some(0));
        assert_eq!(depth("s:sam/Holiday 2024"), Some(1), "open by default with one share");
        // Drawn in that order: My files, the heading, its folder, Everyone's files.
        let y = |id: &str| house::targets(&h.ctx)[&format!("drive:tree:row:{id}")][1].as_f64().unwrap();
        assert!(y("m:me") < y("h:shared") && y("h:shared") < y("s:sam/Holiday 2024") && y("s:sam/Holiday 2024") < y("e:"));
    }

    /// kittest, card 316 step 1: Everyone's files is collapsed, lists the other accounts and
    /// never my own space as a second "My files"; the owner alone has no such row.
    #[test]
    fn kittest_card316_everyones_files_skip_my_own_space() {
        let mut home = family(true);
        home.ftree.expanded.insert("e:".into());
        let h = menu_ui(home, vec2(1280.0, 800.0));
        let t = &h.state().ftree;
        assert!(t.node("e:me").is_none(), "my own space is not repeated");
        assert_eq!(t.nodes.iter().filter(|n| n.name == "My files").count(), 1);
        assert!(t.node("e:sam").is_some());
        let mut alone = family(true);
        alone.folders.retain(|f| f.path != "sam" && !f.path.starts_with("sam/"));
        alone.shared_folders.clear();
        let h = menu_ui(alone, vec2(1280.0, 800.0));
        assert!(h.state().ftree.node("e:").is_none(), "no other account: no Everyone's files");
        assert!(!rows(&h).contains(&"e:".to_string()));
        // Collapsed by default: its accounts are not drawn.
        let h = menu_ui(family(true), vec2(1280.0, 800.0));
        assert!(!rows(&h).contains(&"e:sam".to_string()));
    }

    /// kittest, card 316 step 1: the heading is not a folder: nothing is dropped on it and it
    /// has no folder menu.
    #[test]
    fn kittest_card316_heading_takes_no_drop_and_no_menu() {
        let h = family(true);
        let no = h.drag_refused(&[]);
        assert!(no.contains("h:shared") && no.contains("e:"));
        assert_eq!(tree_path("h:shared"), None);
        assert_eq!(id_view("h:shared"), Some(View::Shared(None)), "its click opens the Shared with me view");
    }

    /// kittest, A4: accounts off: only My files, and no Shared with me or Sharing views.
    #[test]
    fn kittest_menu_order_accounts_off() {
        let mut home = family(true);
        home.accounts = false;
        let h = menu_ui(home, vec2(1280.0, 800.0));
        assert_eq!(tops(&h), ["My files"]);
        assert_eq!(h.state().ftree.menu.views, ["recent", "starred", "bin"]);
    }

    /// kittest, Acceptance 3: a folder opened 3 levels deep opens its parents and is highlighted.
    #[test]
    fn kittest_highlight_follows_folder() {
        let mut home = family(true);
        home.view = Some(View::Mine("me/Docs/Tax 2026".into()));
        let h = menu_ui(home, vec2(1280.0, 800.0));
        let t = &h.state().ftree;
        assert_eq!(t.selected.as_deref(), Some("m:me/Docs/Tax 2026"));
        assert!(t.expanded.contains("m:me") && t.expanded.contains("m:me/Docs"), "{:?}", t.expanded);
        assert!(rows(&h).contains(&"m:me/Docs/Tax 2026".to_string()));
        assert_eq!(t.menu.view, None);
    }

    /// kittest, Acceptance 4: a view open (Bin) highlights the view, no folder; a click on a
    /// view row opens that view.
    #[test]
    fn kittest_view_selected_no_folder() {
        let mut home = family(true);
        home.view = Some(View::Bin);
        let mut h = menu_ui(home, vec2(1280.0, 800.0));
        assert_eq!(h.state().ftree.selected, None);
        assert_eq!(h.state().ftree.menu.view.as_deref(), Some("bin"));
        let c = house::targets(&h.ctx)["drive:menu:view:starred"].clone();
        let at = egui::pos2(c[0].as_f64().expect("starred row x") as f32, c[1].as_f64().expect("starred row y") as f32);
        let r = egui::Rect::from_center_size(at, vec2(2.0, 2.0));
        h.event(egui::Event::PointerMoved(r.center()));
        h.run_steps(3);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: r.center(), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(3);
        }
        assert_eq!(h.state().view, Some(View::Starred));
        assert_eq!(h.state().ftree.menu.view.as_deref(), Some("starred"));
    }

    /// kittest, Acceptance 12: at 640 the column scrolls as one piece (the drawer).
    #[test]
    fn kittest_menu_drawer_640() {
        let h = menu_ui(family(true), vec2(640.0, 480.0));
        assert!(h.state().ftree.menu.one_scroll);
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

    /// Card 251: a folder's colour reaches its tree row, nested ones too; plain folders stay plain.
    #[test]
    fn tree_rows_wear_the_folder_colour() {
        let mut h = seeded();
        let red = crate::house::FOLDER_COLOURS[0].1;
        for f in &mut h.folders {
            if f.path == "a" || f.path == "a/b" {
                f.colour = Some(red);
            }
        }
        let nodes = h.tree_nodes();
        let colour = |id: &str| nodes.iter().find(|n| n.id == id).expect("row").colour;
        assert_eq!(colour("m:a"), Some(red));
        assert_eq!(colour("m:a/b"), Some(red));
        assert_eq!(colour("m:a/b/c"), None);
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
        let line = |h: &Home| foldertree::count_line(h.scope(), here, Some(all), true, ("item", "items"), foldertree::Who::Me);
        assert_eq!(line(&h), "2 items in this folder · 5 with subfolders");
        assert_eq!(h.contents().1.len(), 1);
        h.lazy.scope_all = true;
        assert_eq!(line(&h), "5 items with subfolders · 2 in this folder");
        assert_eq!(h.contents().1.len(), 3);
        let f3 = h.files[2].clone();
        assert_eq!(h.in_folder_line(&f3).as_deref(), Some("In b \u{203a} c"));
    }

    use egui_kittest::kittest::Queryable;

    fn row_ui(home: Home) -> egui_kittest::Harness<'static, Home> {
        let mut h = egui_kittest::Harness::builder().build_ui_state(|ui, h: &mut Home| h.scope_row(ui, "a", false), home);
        h.run();
        h
    }

    /// kittest: the switch flips the count line on screen.
    #[test]
    fn kittest_switch_flips_count_line() {
        let mut home = seeded();
        home.view = Some(View::Mine("a".into()));
        let mut h = row_ui(home);
        // Card 250 wording: "N items", and with subfolders on "N items, M from subfolders", counting
        // what is shown (slice 2): the switch lists the 3 files, 2 of them from subfolders.
        assert!(h.query_by_label("2 items").is_some());
        assert_eq!(h.state().head_shown["chip"], "Only you");
        h.get_by_label("Include subfolders").click();
        h.run();
        assert!(h.state().lazy.scope_all);
        assert!(h.query_by_label("3 items, 2 from subfolders").is_some());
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
        assert!(h.query_by_label("Share is off: only people who can change this folder can share it.").is_some());
        assert!(h.query_by_label("Share").is_some());
        // Card 170: the owner in the count line, and the note under the chip row.
        assert!(h.query_by_label("1 item · owner Sam").is_some());
        assert!(h.query_by_label("You can view this folder. To add or change files, ask Sam, who owns it.").is_some());
        let head = &h.state().head_shown;
        assert_eq!(head["chip"], "Can view");
        assert_eq!(head["reason"], "Only people who can change this folder can share it");
    }

    /// Card 170: a folder with nothing in it keeps its access chip and says "Empty folder" on the count line;
    /// the owner of a view-only folder whose account was removed is said so, never blank.
    #[test]
    fn kittest_empty_folder_and_removed_owner() {
        let mut home = seeded();
        home.folders.push(FolderRow { path: "a/empty".into(), ..Default::default() });
        home.view = Some(View::Mine("a/empty".into()));
        let h = row_ui(home);
        assert!(h.query_by_label("Empty folder").is_some());
        assert!(h.query_by_label("0 items").is_none());
        assert_eq!(h.state().head_shown["chip"], "Only you");
        assert_eq!(h.state().head_shown["count"], "Empty folder");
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
        home.lazy.extra_folders = vec!["nas".into()];
        home.lazy.asked.insert("nas\n".into());
        let row = |h: &Home| h.tree_nodes().into_iter().find(|n| n.id == "x:nas").expect("nas row").load;
        assert_eq!(row(&home), foldertree::Load::Loading);
        home.lazy.failed.insert("nas".into());
        assert_eq!(row(&home), foldertree::Load::Failed);
        home.view = Some(View::Mine("nas".into()));
        assert_eq!(home.unreachable_shown().as_deref(), Some("nas"));
        // Card 170 frame 7: the header is the title alone (no count, switch or Share).
        let h = row_ui(home);
        assert!(h.query_by_label("Include subfolders").is_none());
        assert!(h.state().head_shown["count"].is_null());
    }

    /// Card 170 frame 7: an unreachable server folder shows "Can't reach this folder" (not
    /// "doesn't exist"), and Try again reads it again; a missing folder is not unreachable.
    #[test]
    fn unreachable_folder_page_and_try_again() {
        let mut home = seeded();
        home.accounts = true;
        home.lazy.extra_folders = vec!["nas".into()];
        home.lazy.asked.insert("nas\n".into());
        home.lazy.failed.insert("nas".into());
        home.view = Some(View::Mine("nas".into()));
        let mut h = egui_kittest::Harness::builder().build_ui_state(|ui, h: &mut Home| h.empty_page(ui, true), home);
        h.run();
        assert_eq!(h.state().purge.empty_kind, Some("unreachable"));
        assert!(h.query_by_label("Can\u{2019}t reach this folder").is_some());
        let line = super::super::items::unreachable_line(&h.state().folder_label("nas"));
        assert!(h.query_by_label(&line).is_some());
        h.get_by_label("Try again").click();
        h.run();
        assert!(!h.state().lazy.failed.contains("nas"));
        assert!(!h.state().lazy.asked.contains("nas\n"));
        let mut other = seeded();
        other.view = Some(View::Mine("a/gone".into()));
        assert_eq!(other.unreachable_shown(), None);
    }

    /// Card 170 frame 7 (gate row 12): the "Can't reach this folder" page sits under the
    /// "My files ›" crumb, the hook says empty = unreachable, and while Try again reads the
    /// folder again the page says Loading, never "doesn't exist".
    #[test]
    fn unreachable_page_has_my_files_crumb_and_hook_says_unreachable() {
        let mut home = seeded();
        home.accounts = true;
        home.space = "ada".into();
        home.lazy.extra_folders = vec!["nas".into()];
        home.lazy.asked.insert("nas\n".into());
        home.lazy.failed.insert("nas".into());
        home.view = Some(View::Mine("nas/sub".into()));
        let words: Vec<String> = home.title().into_iter().map(|(l, _)| l).collect();
        assert_eq!(words, ["My files", "nas", "sub"]);
        assert_eq!(home.title()[0].1, Some(View::Mine("ada".into())), "My files opens My files");
        let mut h = egui_kittest::Harness::builder().build_ui_state(|ui, h: &mut Home| h.empty_page(ui, true), home);
        h.run();
        assert_eq!(h.state().purge.empty_kind, Some("unreachable"));
        assert!(h.state().unreachable_shown().is_some(), "the hook reports unreachable while this page shows");
        h.get_by_label("Try again").click();
        h.run();
        h.state_mut().lazy.asked.insert("nas/sub\n".into());
        h.run();
        assert_eq!(h.state().purge.empty_kind, Some("loading"), "a folder being read again is not missing");
        assert!(h.query_by_label("This folder doesn\u{2019}t exist or was moved").is_none());
    }

    /// Card 170 frame 16 (gate row 16): web Drive's Bin uses the shared header: "<N> items ·
    /// Items in the Bin are deleted for good after 30 days." and a house Empty bin beside it.
    #[test]
    fn web_bin_header_is_the_shared_one() {
        assert_eq!(house::bin_meta(23), "23 items · Items in the Bin are deleted for good after 30 days.");
        assert!(house::bin_meta(1).starts_with("1 item ·"));
        let mut home = seeded();
        // Card 250: the count and Empty bin sit in the page's top section (main_ui).
        home.view = Some(View::Bin);
        home.seed_bin(
            ["x", "y"].map(|n| BinRow { name: n.into(), original: format!("a/{n}.txt"), deleted: 0, folder: false, ..Default::default() }).into(),
        );
        let mut h = egui_kittest::Harness::builder().build_ui_state(
            |ui, h: &mut Home| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                h.main_ui(ui)
            },
            home,
        );
        h.run();
        assert!(h.query_by_label(&house::bin_meta(2)).is_some());
        assert!(h.query_by_label("Things in the bin are deleted for good after 30 days.").is_none());
        h.get_by_label("Empty bin").click();
        h.run();
        assert_eq!(h.state().purge_state(), Some("all"));
    }

    /// kittest: at 640 px a deep path's crumbs (and the "…" fold) stay inside the window, Sort under them.
    #[test]
    fn kittest_crumbs_clear_of_view_buttons_640() {
        let mut home = seeded();
        for p in ["a/b/c/d", "a/b/c/d/A folder with a really very long name indeed"] {
            home.folders.push(FolderRow { path: p.into(), role: "owner".into(), ..Default::default() });
        }
        home.view = Some(View::Mine("a/b/c/d/A folder with a really very long name indeed".into()));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(640.0, 480.0)).build_ui_state(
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
        // Card 250: the path has row 1 to itself; Sort is on the toolbar under it.
        let more = span("drive:crumb:more");
        let crumbs = span("drive:crumbs");
        let title = span("drive:head:title");
        assert!(more.1 <= 640.5 && title.1 <= 640.5, "fold {more:?} / title {title:?} past the window");
        assert!(crumbs.1 <= 640.5, "crumb area {crumbs:?} past the window");
        assert!(c["Sort"][1].as_f64().unwrap() > c["drive:crumbs"][1].as_f64().unwrap() + 20.0, "Sort is not under the path");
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
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(width, 600.0)).build_ui_state(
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
