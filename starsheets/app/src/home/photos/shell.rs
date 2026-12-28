//! Photo Mode's own room: while it is open the window is dark, the left Drive list and the
//! Drive's New/list/grid controls are gone, and the top bar holds only photo things: back to the
//! Drive, "Search photos", the folder tree with its This folder / Include subfolders switch, the
//! Type filter. It is always dark, whatever the Drive's look. Leaving puts the Drive back as it was (theme::sync_dark).

use egui::{RichText, Ui, vec2};

use super::super::{Home, name_of, under};
use super::albums::{Tab, view_rows};
use super::search::{Chip, parse_date, text_part, year_month};
use super::sharedpage::{self, Page};
use super::{PhotoMode, Pic};
use crate::foldertree::{self, Access, Kind, Node};
use crate::house;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Which pictures every Photo Mode view works on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(in crate::home) enum Scope {
    /// The folder Photo Mode was opened from.
    #[default]
    Folder,
    /// That folder and every folder inside it.
    Sub,
    /// Every picture the person can see in the Drive.
    All,
}

impl Scope {
    /// For the test hook (web only).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn label(self) -> &'static str {
        match self {
            Scope::Folder => "This folder",
            Scope::Sub => "This folder and subfolders",
            Scope::All => "Everything",
        }
    }
}

/// The Type filter's choices, in the order shown.
pub(in crate::home) const KINDS: [&str; 7] = ["JPEG", "PNG", "HEIC", "RAW", "GIF", "WebP", "Video"];

/// Which of `KINDS` a picture is (by its media type, then its file extension).
pub(in crate::home) fn kind_of(p: &Pic) -> Option<usize> {
    let m = p.media.to_lowercase();
    let ext = p.name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    Some(if m.starts_with("video/") {
        6
    } else if m == "image/x-raw" || matches!(ext.as_str(), "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf" | "rw2" | "raf" | "pef" | "srw") {
        3
    } else if m.contains("jpeg") || matches!(ext.as_str(), "jpg" | "jpeg") {
        0
    } else if m.contains("png") || ext == "png" {
        1
    } else if m.contains("heic") || m.contains("heif") || matches!(ext.as_str(), "heic" | "heif") {
        2
    } else if m.contains("gif") || ext == "gif" {
        4
    } else if m.contains("webp") || ext == "webp" {
        5
    } else {
        return None;
    })
}

#[derive(Default)]
pub(in crate::home) struct Navigation {
    pub photos_folder: Option<String>,
    pub tree_open: bool,
    /// The narrow-window "Menu" drawer (pages, then folders) is open.
    pub drawer_open: bool,
    /// A page or folder was picked in the drawer: close it after this frame (card 278).
    pub drawer_pick: bool,
    /// Back / forward history of the Photos tab's places, as (folder, whole library) (card 250).
    pub back: Vec<(String, bool)>,
    pub forward: Vec<(String, bool)>,
    pub last: Option<(String, bool)>,
    /// The next place change came from ← or → (so it is not a new step).
    pub jumping: bool,
}

/// Photos' ← → ↑ enabled state (card 250): back/forward when there is history, up inside a
/// folder below the top of its path (`depth` = path parts); the whole library has nothing above.
pub(in crate::home) fn photo_nav_state(back: usize, forward: usize, library: bool, depth: usize) -> [bool; 3] {
    [back > 0, forward > 0, !library && depth >= 2]
}

/// The Type pill's word: "All types", the one type ticked, or "N types".
pub(in crate::home) fn type_word(types: &[bool; 7]) -> String {
    let on: Vec<&str> = KINDS.iter().zip(types).filter(|(_, t)| **t).map(|(k, _)| *k).collect();
    match on.len() {
        0 => "All types".into(),
        1 => on[0].into(),
        n => format!("{n} types"),
    }
}

pub(in crate::home) struct Shell {
    pub scope: Scope,
    pub scope_root: Option<String>,
    /// The Type filter: which of `KINDS` are shown (none ticked = all).
    pub types: [bool; 7],
    /// The "Search photos" text.
    pub query: String,
    /// The Favourites view: only the pictures I starred.
    pub starred_only: bool,
    /// Everything the server listed; `PhotoMode::pics` is this, filtered.
    pub full: Vec<Pic>,
    /// The search's filter chips (card 127 step 5): a picture must pass every one.
    pub chips: Vec<Chip>,
    /// A person's picture ids, asked for when their chip is added.
    pub people_files: HashMap<String, HashSet<String>>,
    /// Descriptive search (card 144): offered when the server says it is usable; a phrase's
    /// matching picture ids with their scores once the server answered (missing = not yet).
    pub describe_on: bool,
    pub describe_asked: bool,
    pub described: HashMap<String, HashMap<String, f32>>,
    /// An album's picture ids (from the album list).
    pub album_files: HashMap<String, HashSet<String>>,
    /// The set shown before a search widened it to Everything (put back when it is cleared).
    pub before_search: Option<Scope>,
}

impl Default for Shell {
    fn default() -> Shell {
        Shell {
            // Photos opens on the Library: every picture (card 181: it used to open on the top
            // folder alone, which is empty when the pictures sit in subfolders).
            scope: Scope::All,
            scope_root: None,
            types: [false; 7],
            query: String::new(),
            starred_only: false,
            full: Vec::new(),
            chips: Vec::new(),
            people_files: HashMap::new(),
            describe_on: false,
            describe_asked: false,
            described: HashMap::new(),
            album_files: HashMap::new(),
            before_search: None,
        }
    }
}

impl Shell {
    /// Whether `p` passes the Type filter and the search (see [`search_rank`]).
    pub fn matches(&self, p: &Pic) -> bool {
        self.rank(p).is_some()
    }

    /// None when `p` is filtered out; else where it goes in the results (0 first).
    fn rank(&self, p: &Pic) -> Option<u8> {
        if self.types.iter().any(|t| *t) && !kind_of(p).is_some_and(|k| self.types[k]) {
            return None;
        }
        if self.starred_only && !p.starred {
            return None;
        }
        if !self.chips.iter().all(|c| c.passes(p, &self.people_files, &self.album_files)) {
            return None;
        }
        if !self.chips.iter().all(|c| !matches!(c, Chip::Described(q) if !self.described.get(q).is_some_and(|s| s.contains_key(&p.id)))) {
            return None;
        }
        if let Some(d) = parse_date(&self.query)
            && !year_month(p).is_some_and(|ym| d.holds(ym))
        {
            return None;
        }
        search_rank(p, text_part(&self.query))
    }

    /// Whether a search is on (words typed or a chip): the results then come from the whole
    /// library.
    pub fn searching(&self) -> bool {
        !self.query.trim().is_empty() || !self.chips.is_empty()
    }

    /// The pictures that pass, ranked: found through their own words first, then those found
    /// only through an AI tag (each group keeps the list's order).
    /// Takes a descriptive search's answer: the ids of the listed pictures whose `v` it found.
    pub fn take_described(&mut self, q: &str, v: &serde_json::Value) {
        let vs: HashMap<&str, f32> =
            v["found"].as_array().into_iter().flatten().filter_map(|f| Some((f["v"].as_str()?, f["score"].as_f64().unwrap_or(0.0) as f32))).collect();
        let ids = self.full.iter().filter_map(|p| Some((p.id.clone(), *vs.get(p.v.as_deref()?)?))).collect();
        self.described.insert(q.to_string(), ids);
    }

    /// A picture's descriptive-search score: the sum over the description chips (0 without any).
    fn described_score(&self, p: &Pic) -> f32 {
        self.chips
            .iter()
            .filter_map(|c| match c {
                Chip::Described(q) => self.described.get(q).and_then(|s| s.get(&p.id)).copied(),
                _ => None,
            })
            .sum()
    }

    /// The hits: by rank, then (with a description chip) best description score first.
    pub fn filtered(&self) -> Vec<Pic> {
        let mut hits: Vec<(u8, f32, &Pic)> = self.full.iter().filter_map(|p| self.rank(p).map(|r| (r, self.described_score(p), p))).collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.total_cmp(&a.1)));
        hits.into_iter().map(|h| h.2.clone()).collect()
    }

    pub fn filtering(&self) -> bool {
        self.types.iter().any(|t| *t) || self.searching()
    }
}

/// Where a picture goes for the search `query`: None = not a hit; 0 = every word is in its own
/// words (name, place, camera, date, the labels people typed; any part of them, any case);
/// 1 = some word is found only in an AI tag. An AI tag matches a word when one of the tag's
/// words starts with it ("boat" and "boa" find "boat", "oat" does not). The list's `ai` holds
/// only tags that are on and not removed, so removed tags and AI tags turned off find nothing.
pub(in crate::home) fn search_rank(p: &Pic, query: &str) -> Option<u8> {
    if query.trim().is_empty() {
        return Some(0);
    }
    let own = format!(
        "{} {} {} {} {} {}",
        p.name,
        p.place.as_deref().unwrap_or(""),
        p.camera.as_deref().unwrap_or(""),
        p.taken.as_deref().unwrap_or(""),
        super::date_label(p.taken.as_deref(), p.modified),
        p.labels.join(" ")
    )
    .to_lowercase();
    starbase_design::photo_search::rank(&own, &p.ai, query)
}

impl PhotoMode {
    /// `pics` again from the full list, after the filter or the search changed.
    pub(in crate::home) fn refilter(&mut self) {
        // The viewer over Drive has Drive's pictures in `pics`, not a listing: rebuilding them from
        // the (empty) listing emptied the viewer and closed it after an Info save (#380).
        if self.drive_viewer {
            return;
        }
        self.pics = self.shell.filtered().into();
        let ids: std::collections::HashSet<&str> = self.pics.iter().map(|p| p.id.as_str()).collect();
        // By months a selection may hold pictures whose month isn't here yet (Select all): only the ones taken out go.
        let (by_months, gone) = (self.months.on, &self.months.gone);
        self.alb.selected.retain(|id| ids.contains(id.as_str()) || (by_months && !gone.contains(id)));
        if let Some(id) = self.reveal.take_if(|id| ids.contains(id.as_str())) {
            self.alb.selected = std::iter::once(id).collect();
            self.cancel_select_all();
        }
        if let Some(vw) = &mut self.viewer {
            vw.fit_list(self.pics.len());
        }
    }

    /// The search text, from the top bar (empty outside Photo Mode).
    pub(in crate::home) fn shell_query(&mut self, ctx: &egui::Context, store: &crate::store::Backend, q: &str) {
        if self.shell.query != q {
            self.shell.query = q.to_string();
            // r1012: by months a selection belongs to the words it was made under; once they change it goes at
            // once (not after the typing pause), so no bulk action in the pause acts on the old search's pictures.
            if self.months.on && self.months.q != self.months_q() {
                self.alb.selected.clear();
                self.months.ids_asked = None;
            }
            self.search_scope(ctx, store);
            self.refilter();
        }
    }

    /// Switches the set of pictures and lists again.
    pub(in crate::home) fn set_scope(&mut self, ctx: &egui::Context, store: &crate::store::Backend, scope: Scope) {
        if self.shell.scope == scope {
            return;
        }
        self.shell.scope = scope;
        self.sub.0 = scope != Scope::Folder;
        self.pics.clear();
        self.shell.full.clear();
        if let Some(f) = self.folder.clone() {
            self.list(ctx, store, &f);
        }
    }
}

/// One part of the View menu (and, in a narrow window, of the one overflow menu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ViewItem {
    /// A small-caps section heading.
    Head(&'static str),
    Sep,
    /// The Type rows (All types, then each kind).
    Types,
    /// Newest first / Oldest first.
    Sort,
    /// Starts the slideshow.
    Slideshow,
}

/// The View menu, top to bottom: Type, Sort (which pictures show is the folder tree's switch). In a narrow window the toolbar's
/// Slideshow and Scan now join it (when they apply), as one overflow menu. Upload is in the
/// top bar's "+ New" menu at every width.
pub(super) fn view_items(grid: bool, slideshow: bool) -> Vec<ViewItem> {
    use ViewItem::*;
    let mut v = vec![Head("Type"), Types];
    if grid {
        v.extend([Sep, Head("Sort"), Sort]);
    }
    if slideshow {
        v.extend([Sep, Slideshow]);
    }
    v
}

/// The grid's set for the tree's switch: Library is everything; a folder is that folder alone
/// or with its subfolders.
pub(in crate::home) fn grid_scope(library: bool, side: foldertree::Scope) -> Scope {
    match (library, side) {
        (true, _) => Scope::All,
        (false, foldertree::Scope::ThisFolder) => Scope::Folder,
        (false, foldertree::Scope::WithSubfolders) => Scope::Sub,
    }
}

/// Photos' tree rows: `folders` (path, section, access) with their pictures counted including
/// subfolders from `counts` (pictures directly in each folder). Once counts are known, a folder
/// shows only when it or a folder inside it holds pictures; before that every folder shows,
/// without a count.
pub(in crate::home) fn picture_nodes(folders: &[(String, Kind, Access)], counts: Option<&BTreeMap<String, u64>>) -> Vec<Node> {
    let total = |p: &str| counts.map(|c| c.iter().filter(|(k, _)| under(k, p)).map(|(_, n)| *n).sum::<u64>());
    // The first row (My files) always shows (D3); the others only once they hold pictures (A6).
    let kept: Vec<&(String, Kind, Access)> =
        folders.iter().enumerate().filter(|(i, (p, ..))| *i == 0 || total(p).is_none_or(|n| n > 0)).map(|(_, f)| f).collect();
    kept.iter()
        .map(|(p, section, access)| {
            let parent = kept.iter().map(|(q, ..)| q).filter(|q| q.as_str() != p && under(p, q)).max_by_key(|q| q.len()).cloned();
            Node {
                id: p.clone(),
                parent,
                name: name_of(p).to_string(),
                kind: *section,
                owner: None,
                access: *access,
                count: total(p),
                load: foldertree::Load::Ready,
                has_children: kept.iter().any(|(q, ..)| q != p && under(q, p)),
                colour: None,
            }
        })
        .collect()
}

/// A folder is shared from Photos' head, except a shared drive's, which is shared through its members.
fn shows_share_chip(current: &str) -> bool {
    !current.starts_with('+')
}

impl Home {
    /// The top bar in Photo Mode (card 127): the app logos and name, search, then only the account
    /// picture (Upload moved to the top of the side menu, card 170 step 7). View options and Slideshow are in the page's ⋮ menu
    /// ([`Home::photo_more_ui`]), Scan now is in Settings > Photos, and the Drive logo at the top
    /// left goes back to Drive.
    pub(in crate::home) fn photo_top_ui(&mut self, ui: &mut Ui) {
        // The same bar as Drive's (card 200): only the search words, suggestions and desktop's way back differ.
        let bar = super::super::TopBar { photos: true, search_id: "photo_search", hint: "Search photos", target: "photo-search" };
        self.app_top_ui(
            ui,
            bar,
            |home, ui, input| home.photo_suggest_ui(ui, input),
            |_home, _ui| {
                // Desktop has no Drive logo to click: it keeps a way back.
                #[cfg(not(target_arch = "wasm32"))]
                if super::super::header::switch(_ui, "Return to Drive", "photo-exit", true) {
                    _home.photos.set_on(&_home.store, false);
                    _home.finder.search.clear();
                }
            },
        );
    }

    /// Where Upload puts new pictures: the open folder, and whether a picture grid that takes
    /// uploads is shown (uploading, sorting and Slideshow belong to the picture grid).
    fn photo_upload_where(&self) -> (Option<String>, bool) {
        let folder = self.photo_folder();
        let pm = &self.photos;
        let grid = folder.is_some() && pm.enabled == Some(true) && pm.alb.tab.folder_grid();
        (folder, grid)
    }

    /// The ⋮ menu at the right of a picture grid's first row (card 127): View options (Show,
    /// Type, Sort) and Slideshow. Targeted `photos:more`.
    pub(in crate::home) fn photo_more_ui(&mut self, ui: &mut Ui) {
        let folder = self.photo_folder();
        let pm = &self.photos;
        // The Photos tab's Sort, Type and Slideshow are on its section head (card 250).
        if !(folder.is_some() && pm.enabled == Some(true) && pm.alb.tab.folder_grid()) || pm.alb.tab == Tab::Photos {
            return;
        }
        let ctx = ui.ctx().clone();
        // The Photos tab's folder header has "▶ Slideshow" (mockup frame 00): not twice.
        let items = view_items(true, !pm.pics.is_empty() && (pm.alb.tab != Tab::Photos || pm.slideshow_in_menu));
        // Lit only while a View option (Type) narrows the grid: a search shows in its own box (mockup F5).
        let lit = pm.shell.types.iter().any(|t| *t);
        let top = ui.max_rect().right_top();
        let rect = egui::Rect::from_min_max(top - vec2(house::BUTTON_HEIGHT, 0.0), top + vec2(0.0, house::BUTTON_HEIGHT));
        let mut row =
            ui.new_child(egui::UiBuilder::new().id_salt("photos_more").max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let b = house::icon_button(&mut row, "more_vert", "View options and more", lit);
        house::target(&ctx, "photos:more", b.rect);
        let open = egui::Popup::menu(&b).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            house::menu(ui, 280.0);
            self.view_menu_ui(ui, &ctx, &items, folder.as_deref());
        });
        self.photos.more_open = open.is_some();
    }

    /// The rows of the View menu (see [`view_items`]).
    fn view_menu_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, items: &[ViewItem], folder: Option<&str>) {
        for it in items {
            match *it {
                ViewItem::Head(h) => {
                    let r = ui.horizontal(|ui| house::caps(ui, h)).response;
                    house::target(ctx, &format!("photos:view:{}", h.to_lowercase()), r.rect);
                }
                ViewItem::Sep => house::menu_sep(ui),
                ViewItem::Types => self.type_rows(ui),
                ViewItem::Sort => {
                    for (newest, label) in [(true, "Newest first"), (false, "Oldest first")] {
                        let on = self.photos.newest_first.0 == newest;
                        if house::menu_row(ui, Some(if on { "check" } else { "" }), label, "", true)
                            && !on
                            && let Some(f) = folder
                        {
                            self.photos.set_newest(ctx, &self.store, f, newest);
                        }
                    }
                }
                ViewItem::Slideshow => {
                    if house::menu_row(ui, Some("slideshow"), "Slideshow", "", true) {
                        self.photos.slideshow(ctx);
                    }
                }
            }
        }
    }

    fn type_rows(&mut self, ui: &mut Ui) {
        if house::menu_row(ui, Some(if self.photos.shell.filtering_types() { "" } else { "check" }), "All types", "", true) {
            self.photos.shell.types = [false; 7];
            self.photos.refilter();
        }
        for (i, k) in KINDS.iter().enumerate() {
            let on = self.photos.shell.types[i];
            if house::menu_row(ui, Some(if on { "check" } else { "" }), k, "", true) {
                self.photos.shell.types[i] = !on;
                self.photos.refilter();
            }
        }
    }

    /// The middle of the window in Photo Mode: only the pictures.
    pub(in crate::home) fn photo_main_ui(&mut self, ui: &mut Ui, _folder: &str) {
        if let Some(e) = self.error.clone()
            && house::error_line(ui, &e)
        {
            self.error = None;
        }
        if ui.ctx().content_rect().width() < crate::foldertree::DRAWER_BELOW {
            // Pages, then folders, in one drawer behind a "Menu" button (shared with Drive).
            let mut open = self.photo_nav.drawer_open;
            crate::foldertree::drawer_ui(ui, "photos", &mut open, |ui, room| self.photo_left_ui(ui, room));
            self.photo_nav.drawer_open = open && !std::mem::take(&mut self.photo_nav.drawer_pick);
        }
        // The pages and the folder tree are in the left list (mockup A), not beside the pictures.
        if let Some(path) = self.photo_folder() {
            self.photo_shared_from_home(ui.ctx());
            self.photo_place_ui(ui);
            self.photo_more_ui(ui);
            self.photos.tab_ui(ui, &self.store, &path);
            if let Some(p) = self.photos.shared.open_folder.take() {
                self.photo_open_tree_folder(ui.ctx(), &p);
            }
        }
        self.photo_outs(ui.ctx());
    }

    /// What Home knows of the open shared page (card 586): the drives with their numbers, and whether
    /// something was shared or taken back since the page was read, which asks for it again.
    fn photo_shared_from_home(&mut self, ctx: &egui::Context) {
        use std::hash::{Hash, Hasher};
        let Some(page) = self.photos.shared_page() else {
            self.photos.shared.known = None;
            return;
        };
        let mut h = std::hash::DefaultHasher::new();
        if page == Page::Drives {
            let counts = self.photos.drive_counts.as_ref();
            let cards = |d: &crate::home::drives::DriveInfo| {
                let path = format!("+{}", d.id);
                let count = counts.map(|c| c.iter().filter(|(k, _)| under(k, &path)).map(|(_, n)| *n).sum());
                sharedpage::SharedFolder { path, name: d.name.clone(), who: crate::home::drives::role_label(&d.role).into(), count }
            };
            self.photos.shared.drives = self.drv.drives.as_ref().map(|v| v.iter().map(cards).collect());
            self.photos.shared.drives_lost = self.drv.drives_lost;
            if std::mem::take(&mut self.photos.shared.ask_drives) {
                self.load_drives(ctx);
            }
            for d in self.drv.drives.iter().flatten() {
                (&d.id, &d.role).hash(&mut h);
            }
        } else {
            let mut roles: Vec<_> = self.shared_roles.iter().collect();
            roles.sort();
            (&self.shared_folders, &self.shared_files, roles).hash(&mut h);
        }
        let now = Some((page, h.finish()));
        let was = std::mem::replace(&mut self.photos.shared.known, now);
        if was.is_some_and(|w| w.0 == page) && was != now {
            self.photos.page_again(ctx, &self.store);
        }
    }

    /// Opens one of the shared pages, as its heading in the side menu does.
    fn photo_open_shared_page(&mut self, ctx: &egui::Context, page: Page) {
        self.photos.go(page.tab());
        self.photos.ftree.selected = Some(page.heading().to_string());
        if page == Page::Drives {
            self.load_drives(ctx);
        }
    }

    /// Photos' left column (and the narrow window's drawer), drawn only through the shared side
    /// menu, the same one as Drive (card 170 D1, D2, E5): My files and the added folders, a
    /// line, the views (All photos … Locked), Storage. A folder open highlights its row; a view
    /// open (All photos too) highlights the view and no folder. Targets: `photos:tree:*`,
    /// `photos:menu:*`, plus the old row names ("Favourites", "Albums", …).
    pub(in crate::home) fn photo_left_ui(&mut self, ui: &mut Ui, height: f32) {
        let ctx = ui.ctx().clone();
        let tree = self.photo_tree_root();
        if let Some(root) = tree.clone() {
            self.fill_photo_tree(&root);
            if self.accounts {
                // Server folders' insides are read when shown (once each): the added folders and the open rows.
                let open: Vec<String> =
                    self.photo_extras.iter().chain(self.photos.ftree.expanded.iter()).filter(|p| crate::home::in_extra(p)).cloned().collect();
                for p in open {
                    self.ask_lazy(&ctx, &p, "");
                }
            }
        } else {
            self.photos.ftree.nodes.clear();
            self.memo.borrow_mut().photo_tree = None;
        }
        let views = view_rows();
        let counts = self.photo_view_counts();
        let mut rows: Vec<foldertree::ViewRow<'_>> =
            views.iter().zip(&counts).map(|((_, key, label, icon), count)| foldertree::ViewRow { key, label, icon, count: *count }).collect();
        // Bin, above Storage (card 316): Photos bins through Drive's delete, so it is Drive's Bin.
        rows.push(foldertree::ViewRow { key: "bin", label: "Bin", icon: "delete", count: self.my_bin_count() });
        let open = self.photo_open_view();
        let storage = self.storage_words();
        let drawer = ctx.content_rect().width() < foldertree::DRAWER_BELOW;
        let menu =
            foldertree::Menu { views: &rows, view: open, storage: Some(storage.as_deref()), height, drawer, folders: !self.photos.shell.searching() };
        // Upload sits at the top of the menu (card 170 step 7); the tree is lent to the menu
        // while it draws, as Upload needs all of `self`.
        let (folder, grid) = self.photo_upload_where();
        let view_only = folder.as_deref().is_some_and(|p| self.access_of(p) == foldertree::Access::CanView);
        let mut ftree = std::mem::take(&mut self.photos.ftree);
        let event = foldertree::side_menu(ui, "photos", &mut ftree, menu, |ui| self.photo_new_ui(ui, folder.as_deref(), grid, view_only));
        self.photos.ftree = ftree;
        // Right-click on a folder row: Star and Rename (card 229).
        let seen = std::mem::take(&mut self.photos.ftree.row_seen);
        foldertree::row_menus(seen, |ui, id| self.photo_tree_menu(ui, id));
        // The old target names, so older scripts still find the rows.
        for (_, key, label, _) in &views {
            if let Some(r) = house::target_rect(&ctx, &format!("photos:menu:view:{key}")) {
                house::target(&ctx, label, r);
                if *key == "all" {
                    house::target(&ctx, "Library", r);
                    house::target(&ctx, "Photos", r);
                }
            }
        }
        // Picking where to go (a page, a folder, Storage) closes the narrow window's drawer.
        if drawer
            && matches!(
                event,
                Some(foldertree::MenuEvent::View(_) | foldertree::MenuEvent::Storage | foldertree::MenuEvent::Folder(foldertree::Event::Open(_)))
            )
        {
            self.photo_nav.drawer_pick = true;
        }
        match event {
            Some(foldertree::MenuEvent::Folder(foldertree::Event::Open(path))) => {
                // Pictures only in some folders (D3): My files itself opens the picture folders.
                let path = match (tree.as_deref(), self.photos_root()) {
                    (Some(mine), Some(lib)) if path == mine && lib != mine => lib.to_string(),
                    _ => path,
                };
                // Shared with me and Shared drives open their pages; Everyone's files only opens and closes. Shared
                // rows are `s:<path>`, Everyone's `e:<path>`.
                if let Some(page) = Page::of_heading(&path) {
                    // Cards 316 and 586: the heading's name opens its page.
                    self.photo_open_shared_page(&ctx, page);
                } else if foldertree::sources::is_heading(&path) {
                    self.photos.ftree.toggle(&path);
                } else {
                    self.photo_nav.tree_open = true;
                    self.photo_open_tree_folder(&ctx, foldertree::sources::row_path(&path));
                }
                ctx.request_repaint();
            }
            Some(foldertree::MenuEvent::Folder(foldertree::Event::Rename(id, name))) => {
                let path = id.strip_prefix("e:").or_else(|| id.strip_prefix("s:")).unwrap_or(&id).to_string();
                let item = self.tree_named(&path);
                self.commit_rename(&ctx, &item, &name, false);
            }
            Some(foldertree::MenuEvent::Folder(foldertree::Event::Expand(_))) | None => {}
            Some(foldertree::MenuEvent::View(key)) if key == "bin" => {
                // Drive's Bin page, the way Storage opens Drive's page (A3); Back returns to Photos.
                self.photos.set_on(&self.store, false);
                self.finder.search.clear();
                self.navigate(super::super::View::Bin);
                self.load_bin(&ctx);
            }
            Some(foldertree::MenuEvent::View(key)) => {
                if let Some((tab, ..)) = views.iter().find(|v| v.1 == key) {
                    self.photo_go_view(&ctx, *tab);
                }
            }
            Some(foldertree::MenuEvent::Storage) => {
                // Photos has no Storage page of its own: Drive's opens (A3).
                self.photos.set_on(&self.store, false);
                self.finder.search.clear();
                self.navigate(super::super::View::Storage);
            }
        }
    }

    /// The view row that is open, by its key: every view but a folder of the library. "All
    /// photos" is the library with no folder (scope All).
    pub(in crate::home) fn photo_open_view(&self) -> Option<&'static str> {
        let tab = self.photos.alb.tab;
        if tab == Tab::Photos && self.photos.shell.scope != Scope::All {
            return None;
        }
        view_rows().into_iter().find(|v| v.0 == tab).map(|v| v.1)
    }

    /// Counts beside the views when known (card 170 D2): All photos, Favourites, Albums, People.
    fn photo_view_counts(&self) -> Vec<Option<u64>> {
        let total = library_total(self.photos.counts.as_ref());
        let alb = &self.photos.alb;
        view_rows()
            .iter()
            .map(|(tab, ..)| match tab {
                Tab::Photos => total,
                _ => alb.view_count(*tab),
            })
            .collect()
    }

    /// The side-menu counts for the test hook: row key -> number (null while not loaded).
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(in crate::home) fn photo_menu_counts_json(&self) -> serde_json::Value {
        let m: serde_json::Map<String, serde_json::Value> =
            view_rows().iter().zip(self.photo_view_counts()).map(|((_, key, ..), n)| (key.to_string(), serde_json::json!(n))).collect();
        serde_json::Value::Object(m)
    }

    /// A view row was clicked: All photos is the whole library, the others their own page.
    fn photo_go_view(&mut self, ctx: &egui::Context, tab: Tab) {
        self.photos.go(tab);
        if tab == Tab::Photos
            && let Some(root) = self.photos_root().map(str::to_string)
        {
            self.photo_filter_folder(ctx, &root, true);
        }
        ctx.request_repaint();
    }

    /// The tree's top: always My files (D3), also when pictures are looked for only in some
    /// folders inside it; without My files (accounts off with no root) the library's own root.
    pub(in crate::home) fn photo_tree_root(&self) -> Option<String> {
        self.mine_root().or_else(|| self.photos_root()).map(str::to_string)
    }

    /// The tree's rows for this frame: the folders under the library (My files) and the server
    /// folders added to Photos, only those holding pictures once the library's
    /// counts are known.
    fn fill_photo_tree(&mut self, root: &str) {
        // Card 337 step 3: the rows are a function of the listing and the few inputs in the key;
        // they are worked out again only when one of those changed, never on an idle frame.
        if !self.photo_tree_stale(root) {
            self.photo_tree_selection();
            return;
        }
        let key = self.photo_tree_key(root);
        self.build_photo_tree(root);
        let mut memo = self.memo.borrow_mut();
        memo.photo_tree_builds += 1;
        memo.photo_tree = Some(key);
        drop(memo);
        self.photo_tree_selection();
    }

    /// What the tree rows were last built from (compared with the live values, not copied, each frame).
    fn photo_tree_key(&self, root: &str) -> crate::home::PhotoTreeKey {
        crate::home::PhotoTreeKey {
            listing: self.listing_key(),
            root: root.to_string(),
            lib: self.photos_root().map(str::to_string),
            admin: self.admin,
            extras: self.photo_extras.clone(),
            shared_folders: self.shared_folders.clone(),
            shared_roles: self.shared_roles.clone(),
            drives: self.drv.drives.clone(),
            counts: self.photos.counts.clone(),
            shared_counts: self.photos.shared_counts.clone(),
            drive_counts: self.photos.drive_counts.clone(),
        }
    }

    fn photo_tree_stale(&self, root: &str) -> bool {
        let memo = self.memo.borrow();
        let Some(k) = memo.photo_tree.as_ref() else { return true };
        !(k.listing == self.listing_key()
            && k.root == root
            && k.lib.as_deref() == self.photos_root()
            && k.admin == self.admin
            && k.extras == self.photo_extras
            && k.shared_folders == self.shared_folders
            && k.shared_roles == self.shared_roles
            && k.drives == self.drv.drives
            && k.counts == self.photos.counts
            && k.shared_counts == self.photos.shared_counts
            && k.drive_counts == self.photos.drive_counts)
    }

    fn build_photo_tree(&mut self, root: &str) {
        let extras = self.photo_extras.clone();
        // "My files" first, its folders under it (card 170 D1, D3); pictures only in some
        // folders: those folders under My files.
        let mut folders: Vec<(String, Kind, Access)> = vec![(root.to_string(), Kind::MyFiles, Access::OnlyYou)];
        let lib = self.photos_root().map(str::to_string);
        if let Some(lib) = lib.as_deref().filter(|l| *l != root && under(l, root)) {
            folders.push((lib.to_string(), Kind::MyFiles, Access::OnlyYou));
        }
        let root_owned = root.to_string();
        let root = lib.as_deref().filter(|l| under(l, &root_owned)).unwrap_or(&root_owned);
        for e in &extras {
            if !under(e, root) && self.folder(e).is_none() {
                folders.push((e.clone(), Kind::Added, Access::OnlyYou));
            }
        }
        for f in &self.folders {
            let yours = f.path != root && under(&f.path, root) && self.photo_nav_path(root, &f.path);
            let server = !yours && extras.iter().any(|e| under(&f.path, e));
            if !(yours || server) {
                continue;
            }
            // Same badges as Drive's tree (#371): exceptions only.
            let access = self.access_of(&f.path);
            folders.push((f.path.clone(), if yours { Kind::MyFiles } else { Kind::Added }, access));
        }
        // Counts on every row, My files too (mockup A); the note "Counts include subfolders" follows.
        let counts = self.photos.counts.as_ref();
        self.photos.ftree.nodes = picture_nodes(&folders, counts);
        let mut nodes = std::mem::take(&mut self.photos.ftree.nodes);
        for n in &mut nodes {
            n.colour = self.folder(&n.id).and_then(|f| f.colour);
        }
        self.photos.ftree.nodes = nodes;
        let others = self.photo_other_nodes();
        self.photos.ftree.nodes.extend(others);
        if let Some(top) = self.photos.ftree.nodes.iter_mut().find(|n| n.id == root_owned) {
            top.name = "My files".to_string();
        }
        self.photos.ftree.apply_defaults();
    }

    /// Which row is open: follows the page and the open folder, so it is read every frame (cheap).
    fn photo_tree_selection(&mut self) {
        let selected = if let Some(page) = self.photos.shared_page() {
            Some(page.heading().to_string())
        } else if self.photo_open_view().is_some() {
            None
        } else {
            self.photo_folder()
        };
        let selected = selected.map(|p| self.photo_row_id(&p));
        // A folder opened from anywhere (crumbs, a link) opens the tree down to it (D5).
        if let Some(id) = selected.as_deref()
            && self.photos.ftree.selected.as_deref() != Some(id)
        {
            self.photos.ftree.reveal(id);
        }
        self.photos.ftree.selected = selected;
    }

    /// The menu row that stands for the folder `path`: its own (My files, an added folder), else the
    /// one with a part's mark: `s:` shared with me (card 316), `d:` a shared drive, `e:` Everyone's.
    fn photo_row_id(&self, path: &str) -> String {
        let row = |id: &String| self.photos.ftree.node(id).is_some();
        let marked = ["", "s:", "d:", "e:"].iter().map(|mark| format!("{mark}{path}")).find(row);
        marked.filter(|_| !path.is_empty()).unwrap_or_else(|| path.to_string())
    }

    /// The rows after My files and the added folders, built by the same module as Drive's
    /// (card 316): the Shared with me heading with the folders shared with me under it (ids
    /// `s:<path>`), then for the owner Everyone's files (`e:<path>`, never my own space).
    fn photo_other_nodes(&self) -> Vec<Node> {
        let counts = self.photos.counts.as_ref();
        // Folders shared with me count from their own map (card 292); All photos never sees it.
        let shared = &self.photos.shared_counts;
        let total = |p: &str| counts.map(|c| c.iter().chain(shared).filter(|(k, _)| under(k, p)).map(|(_, n)| *n).sum::<u64>());
        // A drive's row has its own number (card 585), and no number while that isn't known. My library
        // holds nobody else's pictures (card 548), so an account's row has none rather than 0.
        let drives = self.photos.drive_counts.as_ref();
        let in_drive = |p: &str| drives.map(|c| c.iter().filter(|(k, _)| under(k, p)).map(|(_, n)| *n).sum::<u64>());
        let shared = self
            .shared_folders
            .iter()
            // A shared folder that is also an added folder shows once, as the added one (A7).
            .filter(|t| !self.photo_extras.contains(t))
            .map(|t| foldertree::sources::SharedTop {
                path: t.clone(),
                name: name_of(t).to_string(),
                owner_name: self.person(&self.owner_of(t)),
                access: self.access_of(t),
                count: total(t),
                load: foldertree::Load::Ready,
            })
            .collect();
        let mut spaces: Vec<(String, String)> = self
            .folders
            .iter()
            .map(|f| f.path.as_str())
            // A drive has its row under Shared drives, not here too (as in Drive's tree).
            .filter(|p| !p.is_empty() && !p.contains('/') && crate::home::drives::drive_id_of(p).is_none())
            .map(|p| (p.to_string(), self.person(p)))
            .collect();
        spaces.sort();
        let children = |p: &str| self.folder_children(p);
        let folder_node = |pre: &str, path: &str, kind: Kind| Node {
            id: format!("{pre}:{path}"),
            parent: None,
            name: name_of(path).to_string(),
            kind,
            owner: None,
            access: self.access_of(path),
            count: match kind {
                Kind::Drives => in_drive(path),
                Kind::Everyone => total(path).filter(|n| *n > 0),
                _ => total(path),
            },
            load: foldertree::Load::Ready,
            has_children: !self.folder_children(path).is_empty(),
            colour: self.folder(path).and_then(|f| f.colour),
        };
        foldertree::sources::source_nodes(&foldertree::sources::Sources {
            shared,
            shared_extra: 0,
            drives: self.drive_nodes(&folder_node),
            spaces,
            me: &self.space,
            admin: self.admin,
            accounts: self.accounts,
            children: &children,
            folder_node: &folder_node,
        })
    }

    /// Opens a folder from the tree or the crumbs, with the remembered switch side.
    pub(in crate::home) fn photo_open_tree_folder(&mut self, ctx: &egui::Context, path: &str) {
        // From Albums, People, …: the tree's folders open in the Library.
        if self.photos.alb.tab != Tab::Photos {
            self.photos.go(Tab::Photos);
        }
        self.photo_pick_folder(ctx, path);
        let scope = grid_scope(false, self.photos.tree_scope(&self.store));
        self.photos.shell.scope = scope;
        self.photos.sub.0 = scope == Scope::Sub;
        let id = self.photo_row_id(path);
        self.photos.ftree.reveal(&id);
        self.photos.ftree.selected = Some(id);
    }

    /// Above the grid: the crumbs ("My files › …"), the This folder / Include subfolders switch and
    /// the count line. Library (everything) has no folder, so the switch is off there.
    /// The selection bar's actions in a Photos folder: Share takes several pictures here; Move
    /// and Move to bin follow the guest and Locked rules of Photos' own menu.
    fn photo_sel_rules(&self) -> Vec<(crate::home::items::SelAct, bool, Option<&'static str>)> {
        use super::pick::Act;
        use crate::home::items::SelAct;
        // On Shared with me and Shared drives only what may be done there (card 586).
        let may_copy = self.photos.may(Act::CopyToMine);
        if self.photos.shared_page().is_some() {
            let some = self.photos.alb.selected.len() > self.photo_sel_look_only();
            let why = (!some).then_some(sharedpage::LOOK_ONLY);
            let mut v = vec![(SelAct::Download, some, why)];
            if may_copy {
                v.insert(0, (SelAct::CopyToMine, some, why));
            }
            if self.photos.may(Act::Delete) {
                let some = self.photos.offers(Act::Delete);
                v.push((SelAct::Bin, some, (!some).then_some(crate::home::photo_bin::ONLY_LOOK)));
            }
            return v;
        }
        let may = |act: Act| self.photos.may(act);
        let edit = may(Act::Delete);
        let why = (!edit).then_some(crate::home::actions::VIEW_ONLY);
        let mut v = vec![
            (SelAct::Share, may(Act::Share), (!may(Act::Share)).then_some("You can't share these")),
            (SelAct::Move, edit, why),
            (SelAct::Download, true, None),
            (SelAct::Bin, edit, why),
        ];
        // Inside a folder shared with me or a drive.
        if may_copy {
            v.insert(0, (SelAct::CopyToMine, true, None));
        }
        v
    }

    /// How many of the ticked pictures I reach only through a shared album: to look at only.
    fn photo_sel_look_only(&self) -> usize {
        self.photos.alb.selected.iter().filter(|id| self.photos.shared.look_only.contains(*id)).count()
    }

    /// The number beside the switch on a shared page.
    fn shared_page_count(&self, page: Page, all: bool) -> Option<String> {
        use starbase_design::ui::plural;
        let n = self.photos.pics.len() as u64;
        // Not known yet: no number, never 0.
        let here = self.photos.enabled.is_some() && !(n == 0 && (self.photos.reading || self.photos.loading));
        match page {
            // None listed and one couldn't be read: that isn't 0.
            Page::Drives if !all => {
                let known = self.photos.shared.drives.as_ref().filter(|d| !d.is_empty() || !self.photos.shared.drives_lost);
                known.map(|d| plural(d.len() as u64, "drive", "drives"))
            }
            Page::WithMe if !all => (n > 0).then(|| plural(n, "single photo", "single photos")),
            _ => here.then(|| library_count(n)),
        }
    }

    /// Runs a Photos selection bar action on exactly the ticked pictures (Move to bin keeps
    /// Photos' own note with Undo).
    fn run_photo_sel(&mut self, ctx: &egui::Context, a: crate::home::items::SelAct) {
        use super::pick::Act;
        use crate::home::items::SelAct;
        let ids = self.photos.selection();
        if ids.is_empty() {
            return;
        }
        let names: Vec<String> = self.photos.pics.iter().filter(|p| ids.contains(&p.id)).map(|p| p.name.clone()).collect();
        self.sel_log = Some((a.name().to_string(), names));
        match a {
            SelAct::CopyToMine => self.photos.act(ctx, &self.store, Act::CopyToMine, ids, None),
            SelAct::Share => self.photos.act(ctx, &self.store, Act::Share, ids, None),
            SelAct::Download => self.photos.act(ctx, &self.store, Act::Download, ids, None),
            SelAct::Bin => self.photos.act(ctx, &self.store, Act::Delete, ids, None),
            SelAct::Move => {
                let items: Vec<crate::home::Item> = ids.into_iter().map(crate::home::Item::File).collect();
                let first = items[0].clone();
                self.open_move_to(ctx, &first, items, true);
            }
        }
    }

    /// Where the pictures shown are, as the head says it ("Shared drives \u{203a} Garden club").
    pub(in crate::home) fn photo_place_words(&self) -> String {
        let path: Vec<&str> = self.head_shown["path"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).collect();
        if path.is_empty() { self.photo_folder().map(|f| self.folder_label(&f)).unwrap_or_default() } else { path.join(" \u{203a} ") }
    }

    /// The name of the shared drive whose top folder `base` is (`+id`), once the drives are loaded.
    fn drive_top_name(&self, base: &str) -> Option<String> {
        self.drv.drives.as_ref()?.iter().find(|d| format!("+{}", d.id) == base).map(|d| d.name.clone())
    }

    /// The crumb for a place's top folder: My files, a shared drive's NAME (never the "+id" the
    /// server knows it by; it comes before the row arm because a drive with Photos on has a row
    /// whose name IS that "+id", browser run 9), a menu row's name, else the folder's own name.
    fn place_top_title(&self, base: &str, root: &str, row: Option<&(String, String)>) -> String {
        match row {
            _ if base == root => "My files".to_string(),
            _ if self.drive_top_name(base).is_some() => self.drive_top_name(base).unwrap_or_default(),
            Some((id, name)) if id == base => name.clone(),
            _ => name_of(base).to_string(),
        }
    }

    fn photo_place_ui(&mut self, ui: &mut Ui) {
        self.photos.header_count = None;
        // No header row drawn: Slideshow stays reachable from the ⋮ menu.
        self.photos.slideshow_in_menu = true;
        self.head_shown = serde_json::Value::Null;
        let page = self.photos.shared_page();
        if self.photos.alb.tab != Tab::Photos && page.is_none() {
            return;
        }
        let (Some(root), Some(current)) = (self.photos_root().map(str::to_string), self.photo_folder()) else { return };
        // My files itself is a folder view (Library › My files), not the whole library.
        let library = page.is_none() && self.photos.shell.scope == Scope::All;
        // A shared page (card 586) is a place of its own, by its heading, with the same bar.
        let current = page.map_or(current, |p| p.heading().to_string());
        // Crumbs start at My files (or the server folder) as in Drive (card 170 full mockup); the
        // whole library is titled "All photos", its menu row's name.
        let mut parts = if library { vec!["All photos".to_string()] } else { Vec::new() };
        let mut paths = if library { vec![root.clone()] } else { Vec::new() };
        let mut row = None;
        if let Some(p) = page {
            parts.push(p.title().to_string());
            paths.push(current.clone());
        } else if !library {
            // A folder outside My files: its added server folder, or the menu row holding it (a
            // folder shared with me, an Everyone's account), else the crumbs said "My files".
            row = (!under(&current, &root)).then(|| self.photo_row_of(&current)).flatten();
            let base = self
                .photo_extras
                .iter()
                .find(|e| under(&current, e) && !under(e, &root))
                .cloned()
                .or_else(|| row.as_ref().map(|r| r.0.clone()))
                .unwrap_or_else(|| root.clone());
            let mut at = base.clone();
            // Library › My files › … (mockup A); a server folder: Library › its name › ….
            parts.push(self.place_top_title(&base, &root, row.as_ref()));
            paths.push(base.clone());
            for seg in current.strip_prefix(&base).unwrap_or("").split('/').filter(|s| !s.is_empty()) {
                at = format!("{at}/{seg}");
                parts.push(seg.to_string());
                paths.push(at.clone());
            }
        }
        let ctx = ui.ctx().clone();
        let side = match page {
            Some(p) if self.photos.page_all(&self.store, p) => foldertree::Scope::WithSubfolders,
            Some(_) => foldertree::Scope::ThisFolder,
            None => self.photos.tree_scope(&self.store),
        };
        // Both numbers, the switch's side first; one when there are no subfolders. Counts not
        // loaded yet (opened straight into a folder): the grid's own number, "counting subfolders…".
        let in_drive = self.accounts && crate::home::drives::drive_id_of(&current).is_some();
        let counts = if in_drive { self.photos.drive_counts.as_ref() } else { self.photos.counts.as_ref() };
        let here = counts.map_or(self.photos.pics.len() as u64, |c| c.get(&current).copied().unwrap_or(0));
        let all = counts.map(|c| c.iter().filter(|(k, _)| under(k, &current)).map(|(_, n)| *n).sum::<u64>());
        // A shared/Everyone's row's folder is not in my library's counts: no number rather than a
        // wrong "Empty" (its pictures are there, just not counted for me).
        let counted = row.is_none() || counts.is_some_and(|c| in_drive || c.keys().any(|k| under(k, &current)));
        // A folder I can only view names its owner (count line and note), as in Drive.
        let owner = (!library && page.is_none() && self.access_of(&current) == foldertree::Access::CanView).then(|| self.folder_owner(&current));
        let who = owner.as_ref().map_or(foldertree::Who::Me, |o| foldertree::Who::Owner(o.as_deref()));
        // Without a number of its own (someone else's folder), the folder list says whether it has any.
        let subfolders = page.is_some()
            || counts.is_none_or(|c| c.keys().any(|k| k != &current && under(k, &current)))
            || (!counted && !self.folder_children(&current).is_empty());
        // Card 312 P3: by months, the tiles shown are every month's rows (most not here yet).
        let shown = if self.photos.months.on { self.photos.months.list.iter().map(|m| m.1).sum::<u64>() as usize } else { self.photos.pics.len() };
        let count = if let Some(p) = page {
            self.shared_page_count(p, side == foldertree::Scope::WithSubfolders)
        } else if self.photos.shell.filtering() {
            // A search or a Type filter: the pictures it found, the tiles on screen (card 181 row 1).
            Some(library_count(shown as u64))
        } else if library {
            // The whole library, every added folder too (not only My files): the same number as
            // the All photos row in the side menu (card 170 frame 15); once listed, the tiles shown.
            Some(library_count(shown_count(library_total(counts), shown, self.photos.loading)))
        } else {
            counted.then(|| foldertree::count_line(side, here, all, subfolders, ("picture", "pictures"), who))
        };
        let empty = page.is_none() && !library && counted && foldertree::is_empty(here, all);
        let access = (!library && page.is_none()).then(|| self.access_of(&current));
        let why = access.and_then(|a| foldertree::share_blocked(a, foldertree::Load::Ready));
        self.photos.background_poll(ui.ctx(), &self.store);
        // Back / forward history: a new place is a new step unless ← or → made it.
        let key = (current.clone(), library);
        if self.photo_nav.last.as_ref() != Some(&key) {
            if let Some(prev) = self.photo_nav.last.take()
                && !self.photo_nav.jumping
            {
                self.photo_nav.back.push(prev);
                self.photo_nav.forward.clear();
            }
            self.photo_nav.jumping = false;
            self.photo_nav.last = Some(key.clone());
        }
        let nav = photo_nav_state(self.photo_nav.back.len(), self.photo_nav.forward.len(), library, parts.len());
        use starbase_design::ui::{HeadIcons, HeadItem, SectionHead};
        let icon = crate::icons::icon;
        let mut left = Vec::new();
        // A shared drive is shared through its members, not from Photos.
        if let Some(a) = access.filter(|_| shows_share_chip(&current)) {
            left.push(HeadItem::Share { access: a.chip_word(), access_icon: icon(a.icon()), can: why.is_none() });
        }
        // All photos is a view, not a folder: no switch (mockup frame 15).
        let on = side == foldertree::Scope::WithSubfolders && subfolders;
        if !library {
            left.push(HeadItem::Switch { on, enabled: subfolders, tip: (!subfolders).then(|| "This folder has no subfolders".to_string()) });
        }
        // "▶ Slideshow" before the count, so it never moves when the count changes (v2).
        left.push(HeadItem::Slideshow { enabled: !self.photos.pics.is_empty() });
        let count = if empty { Some("Empty folder".to_string()) } else { count };
        if let Some(c) = count.clone() {
            // Room for the longer of the two switch sides, so flipping it moves nothing.
            let longest = if library || page.is_some() || self.photos.shell.filtering() {
                c.clone()
            } else {
                [foldertree::Scope::ThisFolder, foldertree::Scope::WithSubfolders]
                    .map(|s| foldertree::count_line(s, here, all, subfolders, ("picture", "pictures"), who))
                    .into_iter()
                    .chain([c.clone()])
                    .max_by_key(|t| t.chars().count())
                    .unwrap_or_default()
            };
            left.push(HeadItem::Count { full: c.clone(), short: c, longest });
        }
        let sort = if self.photos.newest_first.0 { "Newest first" } else { "Oldest first" };
        let types = type_word(&self.photos.shell.types);
        let head = SectionHead {
            id: "photos".into(),
            path: parts.clone(),
            nav,
            clear: false,
            left,
            sort: None,
            view: None,
            menus: vec![("sort".into(), sort.into()), ("type".into(), types.clone())],
            selection: None,
        };
        // Ticked pictures (card 250): row 2 becomes the shared selection bar (Esc clears, photos.rs).
        let sel_rules = self.photo_sel_rules();
        let mut head = head;
        let picked = self.photos.alb.selected.len();
        if picked > 0 {
            let actions = sel_rules
                .iter()
                .map(|&(a, enabled, tip)| {
                    let r = starbase_design::ui::RowAction { icon: icon(a.icon()), label: a.label().into(), enabled, tip: tip.map(str::to_string) };
                    (a.name().to_string(), r)
                })
                .collect();
            let mut count = format!("{picked} selected");
            // Pictures from a shared album are to look at only: said, not left out silently.
            let look = if page.is_some() { self.photo_sel_look_only() } else { 0 };
            if look == picked {
                count.push_str(" \u{b7} only to look at");
            } else if look > 0 {
                count.push_str(&format!(" \u{b7} {look} only to look at"));
            }
            head.selection = Some(starbase_design::ui::HeadSelection { count, actions });
        }
        let icons = HeadIcons {
            back: icon("arrow_back"),
            forward: icon("arrow_forward"),
            up: icon("arrow_upward"),
            share: icon("share"),
            folder: icon("folder"),
            play: icon("slideshow"),
            menus: vec![icon("sort"), icon("filter_list")],
            ..Default::default()
        };
        let out = starbase_design::ui::section_head(ui, crate::theme::look(), icons, head, |_| {});
        for (name, r) in &out.targets {
            house::target(&ctx, &format!("photos:head:{name}"), *r);
        }
        // The work on my own library isn't these pages' matter.
        let progress = self.photos.progress_line().filter(|_| page.is_none());
        let note = owner.as_ref().map(|o| foldertree::view_note(o.as_deref()));
        for line in [progress.clone(), note.clone()].into_iter().flatten() {
            ui.label(RichText::new(line).size(house::NOTE).color(crate::theme::look().dim));
        }
        self.head_shown = serde_json::json!({
            "title": parts.last(),
            "path": parts,
            "page": library || page.is_some(),
            "chip": access.map(Access::chip_word),
            "count": count,
            "reason": why,
            "note": note,
            "slideshow": !self.photos.pics.is_empty(),
            "slideshow_in_menu": false,
            "progress": progress,
            "switch": (!library).then(|| serde_json::json!({"side": side.word(), "on": on, "enabled": subfolders, "subfolders": subfolders})),
            "nav": nav,
            "sort": sort,
            "type": types,
            "level": out.level,
            "wrapped": out.wrapped,
            "fold": out.fold.word(),
        });
        if let Some(o) = self.head_shown.as_object_mut() {
            let acts: Vec<_> = sel_rules.iter().map(|(a, on, _)| serde_json::json!({ "name": a.name(), "enabled": on })).collect();
            let sel = if picked == 0 { serde_json::Value::Null } else { serde_json::json!({ "count": picked, "actions": acts }) };
            o.insert("selection".into(), sel);
            o.insert("selection_log".into(), serde_json::json!(self.sel_log));
        }
        if out.sel_clear {
            self.photos.clear_selection();
        }
        if let Some((a, true, _)) = out.sel_action.and_then(|i| sel_rules.get(i).copied()) {
            self.run_photo_sel(&ctx, a);
        }
        self.photos.slideshow_in_menu = false;
        self.photos.header_count = count;
        let mut go = out.crumb;
        if out.up {
            go = parts.len().checked_sub(2);
        }
        if let Some(i) = go.filter(|_| page.is_none()) {
            if i == 0 {
                self.photo_filter_folder(&ctx, &root, true);
            } else if let Some(p) = paths.get(i) {
                self.photo_open_tree_folder(&ctx, &p.clone());
            }
        }
        let step = if out.back {
            self.photo_nav.back.pop().inspect(|_| self.photo_nav.forward.push(key.clone()))
        } else if out.forward {
            self.photo_nav.forward.pop().inspect(|_| self.photo_nav.back.push(key.clone()))
        } else {
            None
        };
        if let Some((path, lib)) = step {
            self.photo_nav.jumping = true;
            if let Some(p) = Page::of_heading(&path) {
                self.photo_open_shared_page(&ctx, p);
            } else if lib {
                self.photos.go(Tab::Photos);
                self.photo_filter_folder(&ctx, &root, true);
            } else {
                self.photo_open_tree_folder(&ctx, &path);
            }
        }
        if let Some(p) = page.filter(|_| out.switch) {
            self.photos.set_page_all(&self.store, p, !on);
        } else if out.switch {
            let side = if on { foldertree::Scope::ThisFolder } else { foldertree::Scope::WithSubfolders };
            self.photos.set_tree_scope(&self.store, side);
            self.photos.set_scope(&ctx, &self.store, grid_scope(library, side));
        }
        if out.share {
            self.open_share(&ctx, &super::super::Item::Folder(self.dir(&current)), name_of(&current));
        }
        if out.slideshow {
            self.photos.slideshow(&ctx);
        }
        // Sort and Type, out of the ⋮ menu (card 250).
        if let Some(r) = out.menus.first() {
            egui::Popup::menu(r).show(|ui| {
                house::menu(ui, 220.0);
                self.view_menu_ui(ui, &ctx, &[ViewItem::Sort], Some(&current));
            });
        }
        if let Some(r) = out.menus.get(1) {
            egui::Popup::menu(r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                house::menu(ui, 220.0);
                self.type_rows(ui);
            });
        }
    }

    /// Shows `path` in Photos (the folder list on the left, and the library's folder filter).
    pub(in crate::home) fn photo_pick_folder(&mut self, ctx: &egui::Context, path: &str) {
        if self.photos.shell.scope == Scope::All {
            self.photos.shell.scope = Scope::Folder;
            self.photos.sub.0 = false;
        }
        self.photo_nav.photos_folder = Some(path.to_string());
        self.photos.reset_folder();
        ctx.request_repaint();
    }

    /// The library's folder filter chose `path`: every picture in the library when `all` ("All
    /// folders", also when the top folder itself holds none), else just that folder.
    pub(in crate::home) fn photo_filter_folder(&mut self, ctx: &egui::Context, path: &str, all: bool) {
        self.photo_pick_folder(ctx, path);
        if all {
            self.photos.shell.scope = Scope::All;
            self.photos.sub.0 = true;
        }
    }
}

impl Shell {
    fn filtering_types(&self) -> bool {
        self.types.iter().any(|t| *t)
    }
}

/// Pictures in the whole library (All photos): every folder the listing holds, including folders
/// added to the library from outside My files. None until the library listing has loaded.
pub(in crate::home) fn library_total(counts: Option<&BTreeMap<String, u64>>) -> Option<u64> {
    counts.map(|c| c.values().sum())
}

/// All photos' number: the tiles on screen once the listing is in (after a move to the Bin too,
/// card 181 row 1); while it loads, the library total from the folder counts.
pub(in crate::home) fn shown_count(total: Option<u64>, shown: usize, loading: bool) -> u64 {
    if loading { total.unwrap_or(shown as u64) } else { shown as u64 }
}

/// All photos' count, on the header row beside the rest (card 170 mockup frame 15).
fn library_count(n: u64) -> String {
    starbase_design::ui::plural(n, "picture", "pictures")
}

#[cfg(test)]
mod card181_count_tests {
    use super::{library_count, shown_count};

    /// Row 1: the line equals the tiles: a search's 3, 45 after 12 went to the Bin, "1 picture".
    #[test]
    fn count_line_is_what_is_on_screen() {
        assert_eq!(shown_count(Some(57), 45, false), 45, "after a move to the Bin");
        assert_eq!(shown_count(Some(57), 0, true), 57, "while the listing loads: the library total");
        assert_eq!(shown_count(None, 3, true), 3);
        assert_eq!(library_count(shown_count(Some(57), 1, false)), "1 picture");
        let mut sh = super::Shell::default();
        assert!(!sh.filtering());
        sh.query = "aldrin".into();
        assert!(sh.filtering() && sh.searching(), "a search counts the pictures it found");
    }
}

#[cfg(test)]
mod card170_count_tests {
    #[test]
    fn all_photos_count_is_one_header_line() {
        assert_eq!(super::library_count(1), "1 picture");
        assert!(super::library_count(18730).ends_with(" pictures"));
    }

    /// Frame 15: the header and the side menu's All photos row count the same thing, the whole
    /// library, including a folder added from outside My files (was 126 vs 130).
    #[test]
    fn all_photos_counts_folders_outside_my_files() {
        let c: std::collections::BTreeMap<String, u64> = [("ada/Pictures".to_string(), 126), ("bob/Shared 01".to_string(), 4)].into_iter().collect();
        assert_eq!(super::library_total(Some(&c)), Some(130));
        assert_eq!(super::library_total(None), None, "no number before the library has loaded");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The View menu: Type, Sort in that order (Show moved to the folder tree's switch) (no Theme: Photo Mode is always dark); Sort only with a picture grid; the
    /// narrow overflow menu adds Slideshow and Scan now (Scan now always); Upload is never in it
    /// (it lives in the "+ New" menu).
    #[test]
    fn the_view_menu_has_type_sort() {
        let heads = |v: Vec<ViewItem>| v.into_iter().filter_map(|i| if let ViewItem::Head(h) = i { Some(h) } else { None }).collect::<Vec<_>>();
        assert_eq!(heads(view_items(true, true)), ["Type", "Sort"]);
        assert_eq!(heads(view_items(false, false)), ["Type"]);
        // Card 127: Slideshow is the ⋮ menu's last row when there are pictures; Scan now is gone
        // (Settings > Photos).
        assert!(view_items(true, true).ends_with(&[ViewItem::Sep, ViewItem::Slideshow]));
        assert!(!view_items(true, false).contains(&ViewItem::Slideshow));
    }

    /// The tree keeps folders holding pictures and their parents, counts include subfolders,
    /// server folders sit in their own section; with no counts yet every folder shows.
    #[test]
    fn picture_tree_keeps_folders_with_pictures() {
        let f = |p: &str, s| (p.to_string(), s, Access::OnlyYou);
        let folders = vec![
            f("/me/Holidays", Kind::MyFiles),
            f("/me/Holidays/2024", Kind::MyFiles),
            f("/me/Holidays/2024/Rome", Kind::MyFiles),
            f("/me/Empty", Kind::MyFiles),
            f("/me/Docs", Kind::MyFiles),
            f("/nas/Team", Kind::Added),
            f("/nas/Team/Raw", Kind::Added),
        ];
        let counts: BTreeMap<String, u64> =
            [("/me/Holidays/2024/Rome", 5), ("/me/Holidays", 2), ("/nas/Team/Raw", 40)].into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        let nodes = picture_nodes(&folders, Some(&counts));
        let ids: Vec<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["/me/Holidays", "/me/Holidays/2024", "/me/Holidays/2024/Rome", "/nas/Team", "/nas/Team/Raw"]);
        let get = |id: &str| nodes.iter().find(|n| n.id == id).unwrap();
        assert_eq!(get("/me/Holidays").count, Some(7));
        assert_eq!(get("/me/Holidays/2024").count, Some(5));
        assert_eq!(get("/me/Holidays/2024").parent.as_deref(), Some("/me/Holidays"));
        assert!(get("/me/Holidays/2024").has_children);
        assert!(!get("/me/Holidays/2024/Rome").has_children);
        assert_eq!(get("/me/Holidays").parent, None);
        assert_eq!(get("/nas/Team").kind, Kind::Added);
        assert_eq!(get("/nas/Team").count, Some(40));
        let none = picture_nodes(&folders, None);
        assert_eq!(none.len(), folders.len());
        assert!(none.iter().all(|n| n.count.is_none()));
    }

    /// The switch sets the grid: Library is everything whatever the side; a folder follows it.
    #[test]
    fn the_switch_changes_the_grid_scope() {
        use foldertree::Scope as Side;
        assert_eq!(grid_scope(true, Side::ThisFolder), Scope::All);
        assert_eq!(grid_scope(true, Side::WithSubfolders), Scope::All);
        assert_eq!(grid_scope(false, Side::ThisFolder), Scope::Folder);
        assert_eq!(grid_scope(false, Side::WithSubfolders), Scope::Sub);
    }

    fn pic(id: &str, labels: &[&str], ai: &[&str]) -> Pic {
        Pic {
            id: id.into(),
            name: format!("{id}.jpg"),
            media: "image/jpeg".into(),
            labels: labels.iter().map(|s| s.to_string()).collect(),
            ai: ai.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    /// The search over own labels and AI tags: (labels, AI tags, query) → rank (None = not found).
    #[test]
    fn search_finds_labels_and_ai_tags_whole_word_or_prefix() {
        let cases: &[(&[&str], &[&str], &str, Option<u8>)] = &[
            (&[], &["boat"], "boat", Some(1)),
            (&[], &["Boat"], "BOAT", Some(1)),
            (&[], &["boat"], "boa", Some(1)),
            (&[], &["sailing boat"], "boat", Some(1)),
            (&[], &["boat"], "oat", None),
            (&[], &["boat"], "boats", None),
            (&[], &[], "boat", None),
            (&["Holiday"], &[], "holi", Some(0)),
            (&["Holiday"], &["boat"], "holiday boat", Some(1)),
            (&["Holiday"], &["boat"], "holiday car", None),
            (&["boat trip"], &["boat"], "boat", Some(0)),
            (&[], &["dog"], "", Some(0)),
            (&[], &["dog"], "x1", Some(0)),
        ];
        for (labels, ai, q, want) in cases {
            assert_eq!(search_rank(&pic("x1", labels, ai), q), *want, "labels {labels:?} ai {ai:?} query {q:?}");
        }
    }

    /// Removed tags and AI tags turned off are simply not in the list's `ai`: nothing found; own
    /// labels are found either way. Results: own words first, then AI-only hits, list order kept.
    #[test]
    fn search_ranks_own_words_first() {
        let mut sh = Shell { query: "boat".into(), ..Default::default() };
        sh.full =
            vec![pic("a", &[], &["boat"]), pic("b", &["Boat"], &[]), pic("c", &[], &["dog"]), pic("d", &[], &["boat"]), pic("e", &["boat"], &[])];
        let ids = |sh: &Shell| sh.filtered().into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(&sh), ["b", "e", "a", "d"]);
        // AI tags off (the list carries none) or the tag removed: only own labels still find it.
        for p in sh.full.iter_mut() {
            p.ai.clear();
        }
        assert_eq!(ids(&sh), ["b", "e"]);
        sh.query.clear();
        assert_eq!(ids(&sh).len(), 5);
    }

    /// Card 535: the name typed goes to the folder whose menu was opened, also when the list has
    /// another folder at that path by the time Enter is pressed.
    #[test]
    fn kittest_card535_photos_tree_rename_sends_the_id_it_was_opened_with() {
        use crate::home::sidebar::tests::{recording, row_menu_pick, type_enter};
        let mut home = photos_family(true);
        let rec = recording(&mut home);
        home.photos.ftree.expanded.insert("me".into());
        let give = |home: &mut Home, id: &str| home.folders.iter_mut().find(|f| f.path == "me/Holidays").expect("listed").id = id.into();
        give(&mut home, "old");
        let mut h = photos_menu(home);
        row_menu_pick(&mut h, "photos:tree:row:me/Holidays", "Rename");
        give(h.state_mut(), "new");
        type_enter(&mut h, " 2");
        let want = "api/folders/rename?path=me%2FHolidays&id=old&name=Holidays%202";
        assert!(rec.0.borrow().iter().any(|u| u == want), "{:?}", rec.0.borrow());
    }

    // ---- card 170 step 6: Photos drawn through the shared side menu ----

    use crate::home::FolderRow;

    /// A Photos account: My files "me" with Holidays/2019/Cornwall and an added server folder.
    fn photos_home() -> Home {
        let mut h = Home { accounts: true, space: "me".into(), ..Default::default() };
        for p in ["me", "me/Holidays", "me/Holidays/2019", "me/Holidays/2019/Cornwall", "me/Pictures", "me/Pictures/Rome"] {
            h.folders.push(FolderRow { path: p.into(), role: "owner".into(), ..Default::default() });
        }
        h.photo_extras = vec!["nas".into()];
        h.photos.on = true;
        h
    }

    /// The owner, with Sam's "Holiday 2024" shared with me and Sam's space under Everyone's files.
    fn photos_family(admin: bool) -> Home {
        let mut h = photos_home();
        h.admin = admin;
        for (p, role) in [("sam", "viewer"), ("sam/Holiday 2024", "viewer")] {
            h.folders.push(FolderRow { path: p.into(), role: role.into(), ..Default::default() });
        }
        h.shared_folders = vec!["sam/Holiday 2024".into()];
        h
    }

    /// kittest, D1 in Photos (E5, the same menu as Drive): shared with me with its note, then
    /// for the owner the gap and Everyone's files; a family member sees neither.
    #[test]
    fn kittest_photos_menu_order_shared_and_everyone() {
        let h = photos_menu(photos_family(true));
        assert_eq!(top_names(&h), ["My files", "nas", "Shared with me", "Everyone's files"]);
        let t = &h.state().photos.ftree;
        let notes = t.snapshot()["notes"].clone();
        assert!(notes.as_array().is_some_and(|n| n.iter().any(|w| w == "sam · Can view")), "{notes}");
        assert!(notes.as_array().is_some_and(|n| n.iter().any(|w| w == "All accounts")), "{notes}");
        assert!(t.lines().contains(&foldertree::Line::Gap));
        assert!(t.node("e:me").is_none(), "my own space is not repeated under Everyone's files");
        let h = photos_menu(photos_family(false));
        assert_eq!(top_names(&h), ["My files", "nas", "Shared with me"]);
        assert!(!h.state().photos.ftree.lines().contains(&foldertree::Line::Gap));
    }

    /// kittest, card 292: a folder shared with me comes as a stand-in (`~<id>/Holiday`) that names
    /// nobody; the row still says whose it is, as Drive does ("Ada", never "someone"; under the
    /// Shared with me heading since card 316 S1, so no "From").
    #[test]
    fn kittest_photos_menu_shared_standin_row_names_the_owner() {
        let mut h = photos_home();
        h.people.insert("ada".into(), crate::home::Person { name: "Ada".into(), ..Default::default() });
        h.folders.push(FolderRow { path: "~f1/Holiday".into(), role: "viewer".into(), owner: "ada".into(), ..Default::default() });
        h.shared_folders = vec!["~f1/Holiday".into()];
        let h = photos_menu(h);
        let notes = h.state().photos.ftree.snapshot()["notes"].clone();
        assert!(notes.as_array().is_some_and(|n| n.iter().any(|w| w == "Ada · Can view")), "{notes}");
    }

    /// kittest, card 316 step 1 in Photos (dark): the shared folder sits under the "Shared with
    /// me" heading, one level in and drawn between My files and Everyone's files; a click on
    /// it opens that folder in the Library; the heading is no folder (no menu, no drop).
    #[test]
    fn kittest_card316_photos_shared_folders_under_the_heading() {
        let mut h = photos_menu(photos_family(true));
        let t = &h.state().photos.ftree;
        let shared = t.node("s:sam/Holiday 2024").expect("the shared folder is s:<path>");
        assert_eq!(shared.parent.as_deref(), Some("h:shared"));
        let depth = |id: &str| {
            t.lines().into_iter().find_map(|l| if let foldertree::Line::Row { id: i, depth, .. } = l { (i == id).then_some(depth) } else { None })
        };
        assert_eq!(depth("h:shared"), Some(0));
        assert_eq!(depth("s:sam/Holiday 2024"), Some(1));
        let y = |id: &str| house::targets(&h.ctx)[&format!("photos:tree:row:{id}")][1].as_f64().unwrap();
        assert!(y("me") < y("h:shared") && y("h:shared") < y("s:sam/Holiday 2024") && y("s:sam/Holiday 2024") < y("e:"));
        // Card 316 step 4: the heading's name opens the Shared with me page and leaves the heading open.
        click(&mut h, "photos:tree:row:h:shared");
        assert_eq!(h.state().photos.alb.tab, crate::home::photos::albums::Tab::Shared, "the heading opens its page");
        assert!(h.state().photos.ftree.expanded.contains("h:shared"), "the heading stays open");
        // The folder opens in the Library and its row is the highlighted one.
        click(&mut h, "photos:tree:row:s:sam/Holiday 2024");
        assert_eq!(h.state().photo_nav.photos_folder.as_deref(), Some("sam/Holiday 2024"), "the path, without the s: prefix");
        assert!(h.state().photos.ftree.node("h:shared").is_some_and(|n| n.parent.is_none()));
    }

    fn photos_menu(home: Home) -> egui_kittest::Harness<'static, Home> {
        let mut h =
            egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, h: &mut Home| h.photo_left_ui(ui, 720.0), home);
        h.run_steps(3);
        h
    }

    fn top_names(h: &egui_kittest::Harness<'_, Home>) -> Vec<String> {
        let t = &h.state().photos.ftree;
        t.nodes.iter().filter(|n| n.parent.is_none()).map(|n| n.name.clone()).collect()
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

    /// kittest, card 229 in Photos (the same tree code as Drive): right-click a folder row →
    /// Star stars it; Rename edits the name in the row and Enter renames it.
    #[test]
    fn kittest_photos_tree_row_menu_star_and_rename() {
        use crate::home::sidebar::tests::{recording, row_menu_pick, type_enter};
        let mut home = photos_family(true);
        let rec = recording(&mut home);
        home.photos.ftree.expanded.insert("me".into());
        let mut h = photos_menu(home);
        row_menu_pick(&mut h, "photos:tree:row:me/Holidays", "Star");
        assert!(rec.0.borrow().iter().any(|u| u == "api/folders/star?path=me%2FHolidays"), "{:?}", rec.0.borrow());
        row_menu_pick(&mut h, "photos:tree:row:me/Holidays", "Rename");
        assert!(house::targets(&h.ctx).get("photos:tree:rename").is_some(), "the name box shows");
        type_enter(&mut h, " 2");
        assert!(rec.0.borrow().iter().any(|u| u == "api/folders/rename?path=me%2FHolidays&name=Holidays%202"), "{:?}", rec.0.borrow());
    }

    /// kittest, card 170 step 7: Upload is the first thing in Photos' side menu, above My
    /// files, under all three of its names.
    #[test]
    fn kittest_upload_tops_the_side_menu() {
        let h = photos_menu(photos_family(true));
        let t = house::targets(&h.ctx);
        let y = |k: &str| t.get(k).and_then(|c| c[1].as_f64()).unwrap_or_else(|| panic!("missing target {k}"));
        assert_eq!(y("photos:upload"), y("photos:menu:upload"));
        assert_eq!(y("photos:new"), y("photos:menu:upload"));
        let first = h.state().photos.ftree.nodes.iter().find(|n| n.parent.is_none()).map(|n| n.id.clone()).expect("My files");
        assert!(y("photos:menu:upload") < y(&format!("photos:tree:row:{first}")), "Upload sits above My files");
    }

    /// kittest, card 170 D1/D2: My files first, the added folder, then the line, the views in the
    /// mockup's order and Storage; the old row names still find the rows.
    #[test]
    fn kittest_photos_menu_order() {
        let h = photos_menu(photos_home());
        assert_eq!(top_names(&h), ["My files", "nas", "Shared with me"]);
        let t = &h.state().photos.ftree;
        let mut want = vec!["all", "favourites", "albums", "people", "places", "moments", "duplicates"];
        if crate::home::LOCKED_PHOTOS_VISIBLE {
            want.push("locked");
        }
        want.push("bin");
        assert_eq!(t.menu.views, want);
        assert!(t.menu.storage && t.menu.views_in_sight);
        for target in [
            "photos:menu:view:all",
            "photos:menu:view:duplicates",
            "photos:menu:storage",
            "photos:menu:line",
            "photos:tree:row:me",
            "Library",
            "Albums",
        ] {
            assert!(house::targets(&h.ctx).get(target).is_some(), "missing target {target}");
        }
        // "Starbase Drive" is gone from Photos' list: My files is the tree's first row.
        assert!(house::targets(&h.ctx).get("Starbase Drive").is_none());
    }

    /// kittest, card 316 S5: Photos' menu has a Bin row above Storage with Drive's count; a
    /// click lands on Drive's Bin page, with the binned picture listed.
    #[test]
    fn kittest_photos_bin_row_opens_drives_bin() {
        use egui_kittest::kittest::Queryable;
        let mut home = photos_home();
        home.seed_bin(vec![
            crate::home::BinRow {
                name: "IMG_1.jpg".into(),
                original: "me/Pictures/IMG_1.jpg".into(),
                deleted: 1,
                folder: false,
                ..Default::default()
            },
            crate::home::BinRow {
                name: "IMG_2.jpg".into(),
                original: "me/Pictures/IMG_2.jpg".into(),
                deleted: 2,
                folder: false,
                ..Default::default()
            },
        ]);
        let mut h = photos_menu(home);
        let t = house::targets(&h.ctx);
        let y = |k: &str| t.get(k).and_then(|c| c[1].as_f64()).unwrap_or_else(|| panic!("missing target {k}"));
        assert!(y("photos:menu:view:bin") < y("photos:menu:storage"), "Bin sits above Storage");
        let _ = h.get_by_label("Bin");
        assert_eq!(h.state().photos.ftree.menu.counts.last(), Some(&Some(2)), "Bin shows Drive's count");
        click(&mut h, "photos:menu:view:bin");
        assert_eq!(h.state().view, Some(crate::home::View::Bin));
        assert!(!h.state().photos.on, "Photos is left, Drive's Bin page opens");
    }

    /// kittest, card 316 S4: a click on the Shared with me heading opens the page and highlights it.
    #[test]
    fn kittest_card316_s4_heading_click_opens_the_page() {
        let mut h = photos_menu(photos_family(false));
        click(&mut h, "photos:tree:row:h:shared");
        assert_eq!(h.state().photos.alb.tab, Tab::Shared);
        h.run_steps(3);
        assert_eq!(h.state().photos.ftree.selected.as_deref(), Some("h:shared"));
    }

    /// kittest, Acceptance 4: a view open (Albums, or All photos = the library with no folder)
    /// highlights that view and no folder; a click on a view row opens that view.
    #[test]
    fn kittest_photos_view_selected() {
        let mut home = photos_home();
        home.photos.alb.tab = Tab::Albums;
        let mut h = photos_menu(home);
        assert_eq!(h.state().photos.ftree.menu.view.as_deref(), Some("albums"));
        assert_eq!(h.state().photos.ftree.selected, None);
        click(&mut h, "photos:menu:view:people");
        assert_eq!(h.state().photos.alb.tab, Tab::People);
        assert_eq!(h.state().photos.ftree.menu.view.as_deref(), Some("people"));
        click(&mut h, "photos:menu:view:all");
        assert_eq!(h.state().photos.alb.tab, Tab::Photos);
        assert_eq!(h.state().photos.shell.scope, Scope::All);
        assert_eq!(h.state().photos.ftree.menu.view.as_deref(), Some("all"));
    }

    /// kittest, Acceptance 3: a folder row clicked opens it: no view highlighted, the folder is
    /// Photos' open folder and its row is highlighted with its parents open.
    #[test]
    fn kittest_photos_highlight_follows_folder() {
        let mut home = photos_home();
        home.photos.ftree.expanded.extend(["me".to_string(), "me/Holidays".to_string(), "me/Holidays/2019".to_string()]);
        let mut h = photos_menu(home);
        click(&mut h, "photos:tree:row:me/Holidays/2019/Cornwall");
        let s = h.state();
        assert_eq!(s.photo_nav.photos_folder.as_deref(), Some("me/Holidays/2019/Cornwall"));
        assert_ne!(s.photos.shell.scope, Scope::All);
        assert_eq!(s.photo_open_view(), None);
        assert_eq!(s.photos.ftree.menu.view, None);
        let mut t = s.photos.ftree.clone();
        t.reveal("me/Holidays/2019/Cornwall");
        assert!(t.expanded.contains("me/Holidays/2019"));
    }

    /// kittest, D3 / Acceptance 11: pictures looked for only in My files › Pictures: the menu
    /// still starts with My files, Pictures under it; My files opens the picture folders.
    #[test]
    fn kittest_photos_pictures_only() {
        let mut home = photos_home();
        home.photo_library = Some(Some("me/Pictures".into()));
        home.photos.ftree.expanded.insert("me".into());
        let mut h = photos_menu(home);
        assert_eq!(top_names(&h), ["My files", "nas", "Shared with me"]);
        let pics = h.state().photos.ftree.node("me/Pictures").expect("Pictures row").clone();
        assert_eq!(pics.parent.as_deref(), Some("me"));
        assert!(h.state().photos.ftree.node("me/Holidays").is_none(), "only the picture folders show");
        click(&mut h, "photos:tree:row:me");
        assert_eq!(h.state().photo_nav.photos_folder.as_deref(), Some("me/Pictures"));
    }
}

#[cfg(test)]
mod head_nav_tests {
    use super::*;

    #[test]
    fn kittest_card303_photos_drive_page_is_named_and_has_no_share_chip() {
        let mut h = Home { accounts: true, space: "me".into(), ..Default::default() };
        h.drv.drives =
            Some(vec![crate::home::drives::DriveInfo { id: "tp01".into(), name: "Team plans".into(), role: "owner".into(), members: 4, changed: 0 }]);
        assert_eq!(h.drive_top_name("+tp01").as_deref(), Some("Team plans"), "the title is the drive's name");
        assert_eq!(h.drive_top_name("+zz99"), None, "an unknown drive keeps the old fallback");
        assert!(!shows_share_chip("+tp01") && !shows_share_chip("+tp01/Budgets"), "no Share chip inside a drive");
        assert!(shows_share_chip("me/Holidays"), "My files keeps it");
    }

    /// The real title path: drives as the server answers, the drive's Photos row named "+id".
    #[test]
    fn kittest_card303_photos_drive_title_from_a_server_answer_is_the_name() {
        let answer = serde_json::json!({"drives": [{"id": "tp01", "name": "Team plans", "role": "owner", "members": 4}]});
        let mut h = Home { accounts: true, space: "me".into(), ..Default::default() };
        h.drv.drives = Some(crate::home::drives::parse_drives(&answer));
        assert_eq!(h.drv.drives.as_ref().map(Vec::len), Some(1), "the answer was read");
        let row = ("+tp01".to_string(), "+tp01".to_string());
        assert_eq!(h.place_top_title("+tp01", "me", Some(&row)), "Team plans", "drive with Photos on: name, not +id");
        assert_eq!(h.place_top_title("+tp01", "me", None), "Team plans");
        assert_eq!(h.place_top_title("me", "me", None), "My files");
    }

    #[test]
    fn photos_arrows_enabled_per_place() {
        // A fresh folder two deep: no history, up works.
        assert_eq!(photo_nav_state(0, 0, false, 2), [false, false, true]);
        // My files itself (one part): nothing above.
        assert_eq!(photo_nav_state(1, 0, false, 1), [true, false, false]);
        // The whole library: up greyed, history as usual.
        assert_eq!(photo_nav_state(2, 1, true, 1), [true, true, false]);
    }

    #[test]
    fn type_pill_words() {
        assert_eq!(type_word(&[false; 7]), "All types");
        assert_eq!(type_word(&[false, true, false, false, false, false, false]), "PNG");
        assert_eq!(type_word(&[true, true, false, false, false, false, true]), "3 types");
    }
}
