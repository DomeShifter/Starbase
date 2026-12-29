//! Photos' two pages of what isn't mine: "Shared with me" (`Tab::Shared`, card 316) and "Shared
//! drives" (`Tab::Drives`, card 586), each opened by its heading in the side menu. The bar above them is
//! My files' own (shell.rs `photo_place_ui`). Its Include subfolders off: the overview (the folders, albums
//! and single pictures shared with me from `GET api/photos/shared`; the drives I'm in). On: every picture in
//! one grid, each once (`GET api/photos?shared=with_me|drives`). The choice is remembered per page.
//! Nothing here touches All photos, People, Places, Moments or Duplicates.
//! Targets: `shared:folder:<name>`, `shared:photo:<i>`, `shared:retry`; the states use the Drive page's parts.

use super::albums::{Card, Pass, Tab, cards};
use super::{Got, Hit, PhotoMode, Pic, justify};
use crate::foldertree::{Scope, sources};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;
use egui::{Rect, Sense, Ui, vec2};
use serde_json::Value as Json;
use std::collections::HashSet;

/// The folders and albums shared with me. Its own single pictures aren't used (one of them at least comes
/// along): those come from the listing, which has them all, in the order asked for.
pub(super) const ROUTE: &str = "api/photos/shared?limit=1";

/// Why a picture from a shared album isn't downloaded.
pub(in crate::home) const LOOK_ONLY: &str = "These come from a shared album: you can only look at them";
/// Something couldn't be read on the server. Whether it was for me can't be known, so: "may".
const MISSING: &str = "Some shared pictures may be missing right now.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Page {
    WithMe,
    Drives,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::WithMe => "Shared with me",
            Page::Drives => "Shared drives",
        }
    }

    pub fn tab(self) -> Tab {
        match self {
            Page::WithMe => Tab::Shared,
            Page::Drives => Tab::Drives,
        }
    }

    /// The side-menu heading that opens it.
    pub fn heading(self) -> &'static str {
        match self {
            Page::WithMe => sources::HEAD_SHARED,
            Page::Drives => sources::HEAD_DRIVES,
        }
    }

    pub fn of_heading(id: &str) -> Option<Page> {
        [Page::WithMe, Page::Drives].into_iter().find(|p| p.heading() == id)
    }

    /// Where the switch's side is remembered.
    fn key(self) -> &'static str {
        match self {
            Page::WithMe => "tree_scope_photos_shared",
            Page::Drives => "tree_scope_photos_drives",
        }
    }
}

/// Where the page is in reading the route.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::home) enum Load {
    /// Not asked yet (also: asked again, "Try again" or every time the page is opened).
    #[default]
    Idle,
    Loading,
    Failed(String),
    Ready,
}

/// One folder shared with me, or a drive I'm in.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::home) struct SharedFolder {
    pub path: String,
    pub name: String,
    /// The line under its name: "Sam \u{b7} Can view", "Manager".
    pub who: String,
    /// Pictures in it, when the server has indexed it (`None` shows "\u{2026}").
    pub count: Option<u64>,
}

#[derive(Default)]
pub(in crate::home) struct Shared {
    pub load: Load,
    pub folders: Vec<SharedFolder>,
    pub albums: Vec<Card>,
    /// The drives I'm in, from Home (shell.rs `photo_shared_from_home`); None: not known yet.
    pub drives: Option<Vec<SharedFolder>>,
    /// Include subfolders is on, for each page, once read from the settings.
    all: [Option<bool>; 2],
    /// Listed pictures I reach only through a shared album: to look at only.
    pub look_only: HashSet<String>,
    /// Listed pictures I may not change (these too).
    pub view: HashSet<String>,
    /// The listing left out what the server couldn't read.
    pub incomplete: bool,
    /// The same of the folders and albums, and of the drives (Home's).
    cards_lost: bool,
    pub drives_lost: bool,
    /// Retry was clicked: Home asks for the drives again.
    pub ask_drives: bool,
    /// The folders and albums couldn't be read again: the ones from before stay.
    late: bool,
    /// What Home knew was shared (a hash) when this page last asked.
    pub known: Option<(Page, u64)>,
    /// A folder row was clicked: the screen opens it in the Library under the heading.
    pub open_folder: Option<String>,
}

/// "Can edit" / "Can view" for a share's role.
pub(super) fn role_words(role: &str) -> &'static str {
    if starbase_design::Role::parse(role).is_some_and(|r| r.can_edit()) { "Can edit" } else { "Can view" }
}

impl PhotoMode {
    /// The shared page that is open.
    pub(in crate::home) fn shared_page(&self) -> Option<Page> {
        [Page::WithMe, Page::Drives].into_iter().find(|p| p.tab() == self.alb.tab)
    }

    /// Whether the open page's pictures come from `list` (the picture grids and the shared pages).
    pub(super) fn lists_pictures(&self) -> bool {
        self.alb.tab.folder_grid() || self.shared_page().is_some()
    }

    /// Whether `page` shows all its pictures in one grid (Include subfolders). The overview until chosen.
    pub(super) fn page_all(&mut self, store: &Backend, page: Page) -> bool {
        *self.shared.all[page as usize]
            .get_or_insert_with(|| crate::home::viewopts::load_tree_scope(store, page.key(), Scope::ThisFolder) == Scope::WithSubfolders)
    }

    pub(super) fn set_page_all(&mut self, store: &Backend, page: Page, all: bool) {
        self.shared.all[page as usize] = Some(all);
        crate::home::viewopts::save_tree_scope(store, page.key(), if all { Scope::WithSubfolders } else { Scope::ThisFolder });
        self.shared.load = Load::Idle;
        // `logic` lists again for what is shown now.
        self.reset_folder();
    }

    /// The listing `page` shows: every picture, or for the overview the ones shared on their own (a drive has none).
    pub(super) fn page_url(&mut self, store: &Backend, page: Page, order: &str) -> Option<String> {
        match (page, self.page_all(store, page)) {
            (Page::WithMe, true) => Some(format!("api/photos?shared=with_me&sort=taken{order}")),
            (Page::WithMe, false) => Some(format!("api/photos?shared=with_me&sort=taken{order}&single=1")),
            (Page::Drives, true) => Some(format!("api/photos?shared=drives&sort=taken{order}")),
            (Page::Drives, false) => None,
        }
    }

    /// Which album each listed picture is asked with (`?album=`): the one the server names for it (mine to
    /// open all the same when that is `ask`), else the `opened` one of somebody else. A picture I reach by itself is asked without, also after it was in an album.
    pub(super) fn note_pass(&mut self, pics: &[Pic], opened: Option<&str>) {
        for p in pics {
            let by = p.album.as_deref().map(|a| (a, false)).or(p.ask.as_deref().map(|a| (a, true))).or(opened.map(|a| (a, false)));
            match by {
                Some((album, mine)) => self.alb.pass.insert(p.id.clone(), Pass { album: album.to_string(), mine }),
                None => self.alb.pass.remove(&p.id),
            };
        }
    }

    /// What a shared page's listing says beside its pictures; any other listing says nothing of it.
    /// Pictures that are ticked stay when the answer left something out: they may be among that.
    pub(super) fn take_shared_list(&mut self, v: &Json, mut pics: Vec<Pic>) -> Vec<Pic> {
        self.shared.look_only.clear();
        let viewed = std::mem::take(&mut self.shared.view);
        self.shared.incomplete = false;
        self.note_pass(&pics, None);
        if self.shared_page().is_none() {
            return pics;
        }
        for p in v["photos"].as_array().into_iter().flatten() {
            let Some(id) = p["id"].as_str() else { continue };
            if p["role"].as_str().is_some_and(|r| !starbase_design::Role::parse(r).is_some_and(|r| r.can_edit())) {
                self.shared.view.insert(id.to_string());
            }
            if p["album"].is_string() {
                self.shared.look_only.insert(id.to_string());
            }
        }
        self.shared.incomplete = v["incomplete"].as_bool() == Some(true);
        if self.shared.incomplete && !self.alb.selected.is_empty() {
            let here: HashSet<String> = pics.iter().map(|p| p.id.clone()).collect();
            for p in self.shell.full.iter().filter(|p| self.alb.selected.contains(&p.id) && !here.contains(&p.id)) {
                if self.alb.pass.get(&p.id).is_some_and(|p| !p.mine) {
                    self.shared.look_only.insert(p.id.clone());
                }
                if viewed.contains(&p.id) {
                    self.shared.view.insert(p.id.clone());
                }
                pics.push(p.clone());
            }
        }
        pics
    }

    /// The answer of `api/photos/shared` (or why it failed).
    pub(super) fn take_shared(&mut self, r: Result<Json, String>) {
        let v = match r {
            Ok(v) => v,
            // Asked again behind what is shown: that stays.
            Err(_) if self.shared.load == Load::Ready => {
                self.shared.late = true;
                return;
            }
            Err(e) => {
                self.shared.load = Load::Failed(e);
                return;
            }
        };
        let s = |x: &Json, k: &str| x[k].as_str().unwrap_or("").to_string();
        self.shared.folders = v["folders"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| SharedFolder {
                path: s(f, "folder"),
                name: s(f, "name"),
                who: format!("{} \u{b7} {}", s(f, "owner_name"), role_words(&s(f, "role"))),
                count: f["count"].as_u64(),
            })
            .collect();
        self.shared.albums = cards(&v, "albums");
        self.shared.cards_lost = v["incomplete"].as_bool() == Some(true);
        self.shared.late = false;
        self.shared.load = Load::Ready;
    }

    /// Asks the server for the folders and albums (once per opening). What is shown stays until the answer.
    fn ask_shared(&mut self, ctx: &egui::Context, store: &Backend) {
        if self.shared.load != Load::Ready {
            self.shared.load = Load::Loading;
        }
        let (inbox, ctx2) = (self.library_inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            ROUTE,
            None,
            Box::new(move |a| {
                let r = match a {
                    Ok((200, b)) => Ok(serde_json::from_slice(&b).unwrap_or_default()),
                    Ok((s, b)) => Err(super::said(&serde_json::from_slice(&b).unwrap_or_default(), s)),
                    Err(e) => Err(e),
                };
                PhotoMode::push(&inbox, &ctx2, Got::Shared(r));
            }),
        );
    }

    /// Asks for the open page again: Retry, and when something was shared or taken back meanwhile.
    pub(super) fn page_again(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(page) = self.shared_page() else { return };
        if page == Page::WithMe && !self.page_all(store, page) {
            self.ask_shared(ctx, store);
        }
        if let Some(f) = self.folder.clone() {
            self.list(ctx, store, &f);
        }
    }

    /// Lists what is open again: a shared page with its folders and albums, else the folder.
    pub(in crate::home) fn list_here(&mut self, ctx: &egui::Context, store: &Backend) {
        if self.shared_page().is_some() {
            self.page_again(ctx, store);
        } else if let Some(f) = self.folder.clone() {
            self.list(ctx, store, &f);
        }
    }

    /// Retry was clicked.
    fn retry(&mut self, ctx: &egui::Context, store: &Backend) {
        self.shared.ask_drives = self.shared_page() == Some(Page::Drives);
        self.page_again(ctx, store);
        ctx.request_repaint();
    }

    /// The folders and albums on the screen are from before: they couldn't be read again.
    fn cards_late(&self, page: Page, all: bool) -> bool {
        self.shared.late && page == Page::WithMe && !all
    }

    /// Whether what the page shows (all pictures, or its overview) may be short of something the server couldn't read.
    fn short_of(&self, page: Page, all: bool) -> bool {
        let cards = match page {
            Page::WithMe => self.shared.cards_lost,
            Page::Drives => self.shared.drives_lost,
        };
        self.shared.incomplete || (cards && !all)
    }

    /// Nothing to show, and it isn't known that there is nothing.
    fn nothing_now_ui(&mut self, ui: &mut Ui, store: &Backend) {
        if house::empty_state(ui, Some("cloud_off"), "Nothing to show right now", MISSING, Some("Retry")) {
            self.retry(&ui.ctx().clone(), store);
        }
    }

    /// The open page, under the bar.
    pub(super) fn shared_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let Some(page) = self.shared_page() else { return };
        if let Some(e) = self.error.clone().filter(|e| self.list_error.as_ref() != Some(e))
            && house::status_line(ui, house::Status::Error, &e)
        {
            self.error = None;
        }
        self.pick_ui(ui, store);
        ui.add_space(house::S);
        self.search_chips_ui(ui, store);
        if self.page_all(store, page) {
            self.page_grid_ui(ui, store, page);
        } else if page == Page::WithMe {
            self.shared_overview_ui(ui, store);
        } else {
            self.drives_overview_ui(ui, store);
        }
    }

    /// One quiet line with Retry, when the page doesn't show all it should.
    fn missing_line(&mut self, ui: &mut Ui, store: &Backend, page: Page) {
        let all = self.page_all(store, page);
        let line = if self.list_error.is_some() || self.cards_late(page, all) {
            "This page couldn\u{2019}t be refreshed just now."
        } else if self.short_of(page, all) {
            MISSING
        } else {
            return;
        };
        let again = ui
            .horizontal(|ui| {
                house::note(ui, line);
                let r = ui.add_enabled(!self.loading, house::quiet_with(Some("refresh"), "Retry", false));
                house::target(ui.ctx(), "shared:retry", r.rect);
                r.clicked()
            })
            .inner;
        if again {
            self.retry(&ui.ctx().clone(), store);
        }
        ui.add_space(house::S);
    }

    /// The whole page couldn't be read.
    fn page_failed_ui(&mut self, ui: &mut Ui, store: &Backend, why: &str) {
        let ctx = ui.ctx().clone();
        let icon = crate::icons::icon_in("cloud_off", theme::look().dim);
        let line = format!("{} Check your connection, then try again.", crate::home::items::sentence(why));
        let page = starbase_design::ui::error_page(ui, theme::look(), icon, "Couldn\u{2019}t load what\u{2019}s shared with you", &line, None);
        for (n, r) in &page.targets {
            house::target(&ctx, n, *r);
        }
        if page.buttons[0].clicked() {
            self.page_again(&ctx, store);
            ctx.request_repaint();
        }
    }

    /// Include subfolders on: every picture in the ordinary grid.
    fn page_grid_ui(&mut self, ui: &mut Ui, store: &Backend, page: Page) {
        let none = self.shell.full.is_empty();
        if let Some(e) = self.list_error.clone().filter(|_| none && !self.loading) {
            self.page_failed_ui(ui, store, &e);
            return;
        }
        if none && (self.enabled.is_none() || self.loading || self.reading) {
            self.skeleton_ui(ui);
            return;
        }
        if none && self.short_of(page, true) {
            self.nothing_now_ui(ui, store);
            return;
        }
        self.missing_line(ui, store, page);
        if none {
            let (title, hint) = match page {
                Page::WithMe => {
                    ("No pictures are shared with you yet", "When someone shares a picture, a folder or an album with you, it shows here.")
                }
                Page::Drives => ("No pictures in your shared drives yet", "Pictures in the shared drives you are in show here."),
            };
            house::empty_state(ui, Some("photo_library"), title, hint, None);
            return;
        }
        if self.waiting > 0 || self.repaired.is_some() {
            self.bar_ui(ui);
            ui.add_space(house::S);
        }
        if self.pics.is_empty() {
            no_matches(ui);
            return;
        }
        self.grid(ui, store);
    }

    /// Include subfolders off: what is shared with me, folder by folder and album by album.
    fn shared_overview_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        if self.shared.load == Load::Idle {
            self.ask_shared(&ctx, store);
        }
        let loading = |ui: &mut Ui| crate::home::items::loading_page(ui, "what\u{2019}s shared with you");
        match self.shared.load.clone() {
            Load::Idle | Load::Loading => return loading(ui),
            Load::Failed(why) => {
                self.page_failed_ui(ui, store, &why);
                return;
            }
            Load::Ready => {}
        }
        if self.shared.folders.is_empty() && self.shared.albums.is_empty() && self.shell.full.is_empty() {
            if let Some(e) = self.list_error.clone().filter(|_| !self.loading) {
                self.page_failed_ui(ui, store, &e);
            } else if self.enabled.is_none() || self.loading {
                loading(ui);
            } else if self.short_of(Page::WithMe, false) || self.cards_late(Page::WithMe, false) {
                self.nothing_now_ui(ui, store);
            } else {
                house::empty_page(
                    ui,
                    "folder_shared",
                    "Nothing is shared with you yet",
                    "When someone shares a folder, file or album with you, it shows here.",
                    false,
                    false,
                );
                house::target(&ctx, "shared:empty", ui.min_rect());
            }
            return;
        }
        self.missing_line(ui, store, Page::WithMe);
        self.shared_sections(ui, store);
    }

    /// Include subfolders off on Shared drives: the drives I'm in.
    fn drives_overview_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let lost = self.short_of(Page::Drives, false);
        let drives = match self.shared.drives.clone() {
            Some(d) => d,
            None if lost => Vec::new(),
            None => return crate::home::items::loading_page(ui, "your shared drives"),
        };
        if drives.is_empty() && lost {
            self.nothing_now_ui(ui, store);
            return;
        }
        self.missing_line(ui, store, Page::Drives);
        if drives.is_empty() {
            house::empty_state(ui, Some("folder_shared"), "No shared drives yet", "The shared drives you are in show here.", None);
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            house::section_caps(ui, "DRIVES");
            self.folder_cards(ui, &ctx, &drives);
        });
    }

    fn folder_cards(&mut self, ui: &mut Ui, ctx: &egui::Context, folders: &[SharedFolder]) {
        let width = (ui.available_width() - house::SCROLL_ROOM).max(80.0);
        let (_, cw) = starbase_design::virt::fill_row(width, 260.0, house::M);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(house::M, house::M);
            for f in folders {
                if folder_row(ui, ctx, f, cw) {
                    self.shared.open_folder = Some(f.path.clone());
                }
            }
        });
    }

    fn shared_sections(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let width = (ui.available_width() - house::SCROLL_ROOM).max(80.0);
        let (folders, albums) = (self.shared.folders.clone(), self.shared.albums.clone());
        let mut open_album = None;
        let mut hit = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if !folders.is_empty() {
                house::section_caps(ui, "FOLDERS");
                self.folder_cards(ui, &ctx, &folders);
                ui.add_space(house::XL);
            }
            if !albums.is_empty() {
                house::section_caps(ui, "ALBUMS");
                let (_, aw) = starbase_design::virt::fill_row(width, super::albums::CARD_W, house::L);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(house::L, house::L);
                    for c in &albums {
                        if self.card_ui(ui, &ctx, store, c, aw) {
                            open_album = Some(c.clone());
                        }
                    }
                });
                ui.add_space(house::XL);
            }
            if !self.shell.full.is_empty() {
                house::section_caps(ui, "PHOTOS");
                if self.pics.is_empty() {
                    no_matches(ui);
                } else {
                    hit = self.shared_grid(ui, &ctx, store, width);
                }
            }
        });
        if let Some(c) = open_album {
            self.open_card(&ctx, store, c);
            return;
        }
        self.grid_hit(&ctx, store, hit);
    }

    /// The single pictures as justified rows with lazy thumbnails.
    fn shared_grid(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, width: f32) -> Option<(usize, Hit)> {
        let ratios: Vec<f32> = self.pics.iter().map(|p| self.ratio_of(p)).collect();
        let rows = justify::rows(&ratios, width, justify::target_for(width), super::GAP);
        let (tops, total) = justify::offsets(&rows, super::GAP);
        let (_, area) = ui.allocate_space(vec2(width, total));
        let mut hit = None;
        for (row, top) in rows.iter().zip(&tops) {
            let mut x = 0.0;
            for (i, r) in ratios.iter().enumerate().take(row.end).skip(row.start) {
                let w = r * row.height;
                let rect = Rect::from_min_size(area.min + vec2(x, *top), vec2(w, row.height));
                x += w + super::GAP;
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                if let Some(h) = self.tile_ui(ui, ctx, store, i, rect) {
                    hit = Some((i, h));
                }
                house::target(ctx, &format!("shared:photo:{i}"), rect);
            }
        }
        hit
    }

    /// For the test hook and tests: the page's state in words.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn shared_state(&self) -> Json {
        let state = match &self.shared.load {
            Load::Idle => "idle",
            Load::Loading => "loading",
            Load::Failed(_) => "failed",
            Load::Ready => "ready",
        };
        serde_json::json!({
            "state": state,
            "folders": self.shared.folders.iter().map(|f| &f.name).collect::<Vec<_>>(),
            "albums": self.shared.albums.iter().map(|c| &c.name).collect::<Vec<_>>(),
            "photos": self.pics.iter().map(|p| &p.name).collect::<Vec<_>>(),
            "drives": self.shared.drives.iter().flatten().map(|d| &d.name).collect::<Vec<_>>(),
            "all": self.shared_page().and_then(|p| self.shared.all[p as usize]),
            "look_only": self.pics.iter().filter(|p| self.shared.look_only.contains(&p.id)).map(|p| &p.name).collect::<Vec<_>>(),
            "incomplete": self.shared_page().is_some_and(|p| self.short_of(p, self.shared.all[p as usize] == Some(true))),
        })
    }
}

/// The search or the Type filter hides every picture.
fn no_matches(ui: &mut Ui) {
    house::empty_view(ui, "no-matches", "search", "No matches", "No pictures match the search or the type.", None, None);
}

/// One folder row: name, "person · Can view", and the number of pictures. True when clicked.
fn folder_row(ui: &mut Ui, ctx: &egui::Context, f: &SharedFolder, w: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 52.0), Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 12, if resp.hovered() { theme::hover() } else { theme::card() });
    if let Some(i) = crate::icons::icon_in("folder_shared", theme::text()) {
        i.paint_at(ui, Rect::from_center_size(rect.left_center() + vec2(24.0, 0.0), vec2(22.0, 22.0)));
    }
    let count = f.count.map_or("\u{2026}".to_string(), |n| n.to_string());
    let cr =
        p.text(rect.right_center() - vec2(14.0, 0.0), egui::Align2::RIGHT_CENTER, count, egui::FontId::proportional(house::NOTE), theme::text_dim());
    // A long name ends in "…" before the count instead of running under it.
    let mut job = egui::text::LayoutJob::simple_singleline(f.name.clone(), egui::FontId::proportional(house::BODY), theme::text());
    job.wrap = egui::text::TextWrapping::truncate_at_width((cr.left() - 12.0 - (rect.left() + 48.0)).max(20.0));
    p.galley(rect.left_top() + vec2(48.0, 9.0), p.layout_job(job), theme::text());
    p.text(rect.left_top() + vec2(48.0, 29.0), egui::Align2::LEFT_TOP, &f.who, egui::FontId::proportional(house::NOTE), theme::text_dim());
    house::target(ctx, &format!("shared:folder:{}", f.name), rect);
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::Home;
    use crate::home::photos::albums::Tab;
    use egui_kittest::{Harness, kittest::Queryable};
    use serde_json::json;

    fn page(load: impl FnOnce(&mut PhotoMode)) -> Harness<'static, Home> {
        let mut home = Home { accounts: true, space: "bob".into(), ..Default::default() };
        home.photos.on = true;
        home.photos.go(Tab::Shared);
        load(&mut home.photos);
        let mut h = Harness::builder().with_size(vec2(1100.0, 800.0)).build_ui_state(
            |ui, h: &mut Home| {
                ui.ctx().set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                h.photos.shared_ui(ui, &h.store);
            },
            home,
        );
        h.run_steps(4);
        h
    }

    fn answer() -> Json {
        json!({
            "folders": [{"folder": "sam/Duplicates test", "name": "Duplicates test", "owner": "sam", "owner_name": "Sam", "role": "viewer", "count": 3, "cover": null}],
            "albums": [{"id": "a1", "name": "Christmas 2025", "owner": "sam", "owner_name": "Sam", "count": 2, "role": "viewer"}],
            "photos": [],
            "next": null
        })
    }

    /// The folders and albums, and the single pictures' own listing.
    fn full_page() -> Harness<'static, Home> {
        page(|p| {
            p.take_shared(Ok(answer()));
            p.take_list(
                &json!({"enabled": true, "photos": [{"id": "p1", "name": "Beach.jpg", "folder": "", "size": 1, "modified": 1, "state": "ready",
                "media": "image/jpeg", "width": 400, "height": 300, "v": "t1", "role": "view", "owner": "sam", "owner_name": "Sam"}], "waiting": 0}),
            );
        })
    }

    fn click(h: &mut Harness<'_, Home>, target: &str) {
        let c = crate::house::targets(&h.ctx).get(target).unwrap_or_else(|| panic!("missing target {target}")).clone();
        let at = egui::pos2(c[0].as_f64().expect("x") as f32, c[1].as_f64().expect("y") as f32);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(3);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(3);
        }
    }

    /// Card 316 S4: the list shows FOLDERS, ALBUMS and PHOTOS; the tile opens the viewer, which
    /// looks only (no Edit, no Move to bin); the pictures are not the library's.
    #[test]
    fn kittest_card316_s4_list_sections_and_read_only_viewer() {
        let mut h = full_page();
        let _ = h.get_by_label("FOLDERS");
        let _ = h.get_by_label("ALBUMS");
        let _ = h.get_by_label("PHOTOS");
        let t = crate::house::targets(&h.ctx);
        assert!(t.get("shared:folder:Duplicates test").is_some(), "the folder row");
        assert!(t.get("album-card:Christmas 2025").is_some(), "the album card");
        assert!(t.get("shared:photo:0").is_some(), "the photo tile");
        click(&mut h, "shared:photo:0");
        let pm = &h.state().photos;
        assert!(pm.viewer.is_some(), "the tile opens the viewer");
        assert_eq!(pm.guest(), Some(false), "looking only");
        let keys = crate::home::viewer::bar_keys(pm.guest(), false, false, true);
        assert!(!keys.contains(&"edit") && !keys.contains(&"bin"), "no Edit and no Move to bin: {keys:?}");
        assert!(pm.only_look("p1"), "which I may only look at: the bar adds no Move to bin either");
        assert_eq!(pm.shared_state()["photos"], json!(["Beach.jpg"]));
    }

    /// A click on a folder row asks the screen to open it in the Library.
    #[test]
    fn kittest_card316_s4_folder_row_opens_the_folder() {
        let mut h = full_page();
        click(&mut h, "shared:folder:Duplicates test");
        assert_eq!(h.state().photos.shared.open_folder.as_deref(), Some("sam/Duplicates test"));
    }

    /// Loading, failed (with Try again), empty each say so.
    #[test]
    fn kittest_card316_s4_loading_failed_and_empty_states() {
        let h = page(|p| p.shared.load = Load::Loading);
        let _ = h.get_by_label_contains("what\u{2019}s shared with you\u{2026}");
        let mut h = page(|p| p.take_shared(Err("offline".into())));
        let _ = h.get_by_label("Couldn\u{2019}t load what\u{2019}s shared with you");
        assert_eq!(h.state().photos.shared_state()["state"], "failed");
        click(&mut h, "page:error:retry");
        assert_eq!(h.state().photos.shared.load, Load::Loading, "Try again asks again");
        let h = page(|p| {
            p.take_shared(Ok(json!({"folders": [], "albums": [], "photos": [], "next": null})));
            p.take_list(&json!({"enabled": true, "photos": [], "waiting": 0}));
        });
        let _ = h.get_by_label("Nothing is shared with you yet");
    }
}
