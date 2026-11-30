//! Albums and Places beside the photo grid: the left nav (Photos, Albums, Places), the album and
//! place cards, an opened album or place (the same grid), and picking pictures to add to an
//! album (selecting itself, the menu and the album picker are pick.rs). The server side is `crates/server/src/photos/albums.rs`.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use egui::{Color32, RichText, Sense, Ui, vec2};
use serde_json::{Value as Json, json};

use super::{Got, PhotoMode, SMALL};
use crate::house;
use crate::store::{Backend, Method, enc};
use crate::theme;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::home) enum Tab {
    #[default]
    Photos,
    MyFiles,
    /// Every picture I starred, in the normal grid (the left list's "Favourites").
    Favourites,
    Albums,
    Places,
    People,
    Events,
    Duplicates,
    Locked,
}

impl Tab {
    pub fn folder_grid(self) -> bool {
        matches!(self, Self::MyFiles | Self::Photos | Self::Favourites)
    }

    #[cfg(target_arch = "wasm32")]
    fn name(self) -> &'static str {
        match self {
            Tab::Photos => "photos",
            Tab::MyFiles => "my-files",
            Tab::Favourites => "favourites",
            Tab::Albums => "albums",
            Tab::Places => "places",
            Tab::People => "people",
            Tab::Events => "events",
            Tab::Duplicates => "duplicates",
            Tab::Locked => "locked",
        }
    }
}

/// An album or a place on its card.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct Card {
    /// The album's id; a place's name.
    pub id: String,
    pub name: String,
    pub count: u64,
    /// The cover picture's id and content tag.
    pub cover: Option<(String, String)>,
    /// People: the face on the cover (x, y, w, h, 0..1).
    pub bx: Option<[f32; 4]>,
    /// People: the cover face's id (its sharp picture comes from the server).
    pub face: Option<i64>,
    /// An album's pictures (ids), so the Info panel can say which albums a picture is in.
    pub files: Vec<String>,
    /// An album shared with me: its owner's username and name, and my role (manager, editor,
    /// viewer). Empty for my own albums.
    pub owner: String,
    pub owner_name: String,
    pub role: String,
}

impl Card {
    /// How the server knows the album: its id, or OWNER/ID for one shared with me.
    pub fn key(&self) -> String {
        if self.owner.is_empty() { self.id.clone() } else { format!("{}/{}", self.owner, self.id) }
    }

    /// The album's address on the server (`api/photos/albums/ID` or `…/OWNER/ID`).
    pub fn api(&self) -> String {
        format!("api/photos/albums/{}", album_path(&self.key()))
    }
}

/// The id of the fixed Favourites card on the Albums page (no real album has it).
pub(in crate::home) const FAVOURITES: &str = "favourites";

/// The Favourites card for a library listing (newest first): how many are starred, and the
/// newest starred picture as the cover.
pub(super) fn favourites_card(pics: &[super::Pic]) -> Card {
    let mut starred = pics.iter().filter(|p| p.starred);
    let cover = starred.clone().next().map(|p| (p.id.clone(), p.v.clone().unwrap_or_default()));
    Card { id: FAVOURITES.into(), name: "Favourites".into(), count: starred.by_ref().count() as u64, cover, ..Card::default() }
}

/// An album key (ID or OWNER/ID) as a path, each part encoded.
pub(in crate::home) fn album_path(key: &str) -> String {
    key.split('/').map(enc).collect::<Vec<_>>().join("/")
}

/// One person in an album's member list (the owner first).
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::home) struct Member {
    pub username: String,
    pub name: String,
    pub role: String,
}

pub(super) fn members(v: &Json) -> Vec<Member> {
    v["members"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| Member {
            username: m["username"].as_str().unwrap_or("").into(),
            name: m["name"].as_str().unwrap_or("").into(),
            role: m["role"].as_str().unwrap_or("viewer").into(),
        })
        .collect()
}

/// A role as the album page says it.
pub(super) fn role_words(role: &str) -> &'static str {
    match role {
        "manager" => "You can manage it",
        "editor" => "You can add pictures",
        _ => "You can view",
    }
}

/// What my role in an album lets me do: (add and remove pictures, share and rename).
pub(super) fn may(role: &str) -> (bool, bool) {
    (matches!(role, "editor" | "manager"), role == "manager")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Ask {
    #[default]
    None,
    New,
    Rename,
    Delete,
}

#[derive(Default)]
pub(in crate::home) struct Albums {
    pub tab: Tab,
    pub(super) albums: Vec<Card>,
    places: Vec<Card>,
    events: Vec<Card>,
    asked: bool,
    asked_places: bool,
    asked_events: bool,
    /// The Albums page asked for the library once, to count and cover its Favourites card.
    asked_favs: bool,
    /// Favourites card: how many pictures I starred, and the newest one (its cover).
    pub(super) fav: Card,
    /// The library listing behind that card, kept so a star click updates it without asking again.
    fav_lib: Vec<super::Pic>,
    /// The album or place opened.
    pub open: Option<Card>,
    pub selected: HashSet<String>,
    text: String,
    ask: Ask,
    pub ppl: super::people::People,
    /// Albums other people shared with me ("Shared with me").
    pub(super) shared: Vec<Card>,
    /// Pictures I see only through a shared album: picture id → the album (OWNER/ID), sent as
    /// `?album=` with its thumbnail, info and faces (the server's album pass).
    pub(super) pass: HashMap<String, String>,
    /// The opened album's member list (the owner first) and my role in it ("manager" for my own).
    pub(super) members: Vec<Member>,
    pub(super) role: String,
    /// The album's Share dialog (share.rs).
    pub(super) share: super::share::AlbumShare,
}

/// One row of the left list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NavRow {
    Go(Tab, &'static str, &'static str),
    Divider,
}

/// The left list. THE RULE: above the divider are VIEWS (ways of looking at the pictures:
/// Photos, Albums, People, Places, Events); below it are TOOLS AND SETTINGS (things
/// that manage the library: Duplicates, Locked). A new item goes in the half that fits it; there
/// is no "More" menu. Every row is a plain row with an icon.
pub(super) fn nav_rows(my_files: bool) -> Vec<NavRow> {
    use NavRow::*;
    let mut rows = vec![
        Go(Tab::Photos, "Photos", "photo_library"),
        Go(Tab::Favourites, "Favourites", "star"),
        Go(Tab::Albums, "Albums", "folder"),
        Go(Tab::People, "People", "group"),
        Go(Tab::Places, "Places", "location_on"),
        Go(Tab::Events, "Moments", "event"),
        Divider,
        Go(Tab::Duplicates, "Duplicates", "content_copy"),
    ];
    if my_files {
        rows.insert(0, Go(Tab::MyFiles, "My Files", "home_storage"));
    }
    if crate::home::LOCKED_PHOTOS_VISIBLE {
        rows.push(Go(Tab::Locked, "Locked", "lock"));
    }
    rows
}

pub(super) fn cards(v: &Json, key: &str) -> Vec<Card> {
    v[key]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| Card {
            id: c["id"].as_str().or(c["name"].as_str()).unwrap_or("").to_string(),
            name: c["name"].as_str().unwrap_or("").to_string(),
            count: c["count"].as_u64().unwrap_or(0),
            cover: c["cover"]["id"].as_str().zip(c["cover"]["v"].as_str()).map(|(a, b)| (a.to_string(), b.to_string())),
            bx: c["cover"]["box"].as_array().filter(|b| b.len() == 4).map(|b| {
                let n = |i: usize| b[i].as_f64().unwrap_or(0.0) as f32;
                [n(0), n(1), n(2), n(3)]
            }),
            face: c["cover"]["face"].as_i64(),
            files: c["files"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect(),
            owner: c["owner"].as_str().unwrap_or("").to_string(),
            owner_name: c["owner_name"].as_str().or(c["owner"].as_str()).unwrap_or("").to_string(),
            role: c["role"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

pub(super) type Inbox = Arc<Mutex<Vec<Got>>>;

pub(super) fn get(ctx: &egui::Context, store: &Backend, inbox: &Inbox, url: &str, wrap: impl FnOnce(Json) -> Got + 'static) {
    let (inbox, ctx2) = (inbox.clone(), ctx.clone());
    store.call(
        ctx,
        Method::Get,
        url,
        None,
        Box::new(move |a| {
            let g = match a {
                Ok((200, b)) => wrap(serde_json::from_slice(&b).unwrap_or_default()),
                Ok((s, b)) => {
                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                    Got::Error(crate::home::photos::said(&v, s))
                }
                Err(e) => Got::Error(e),
            };
            PhotoMode::push(&inbox, &ctx2, g);
        }),
    );
}

/// Like [`get`], a POST whose JSON answer is wanted (descriptive search, card 144).
pub(super) fn post_get(ctx: &egui::Context, store: &Backend, inbox: &Inbox, url: &str, body: Json, wrap: impl FnOnce(Json) -> Got + 'static) {
    let (inbox, ctx2) = (inbox.clone(), ctx.clone());
    store.call(
        ctx,
        Method::Post,
        url,
        Some(body.to_string().into_bytes()),
        Box::new(move |a| {
            let g = match a {
                Ok((200, b)) => wrap(serde_json::from_slice(&b).unwrap_or_default()),
                Ok((s, b)) => {
                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                    Got::Error(crate::home::photos::said(&v, s))
                }
                Err(e) => Got::Error(e),
            };
            PhotoMode::push(&inbox, &ctx2, g);
        }),
    );
}

pub(super) fn post(ctx: &egui::Context, store: &Backend, inbox: &Inbox, url: &str, body: Json) {
    let (inbox, ctx2) = (inbox.clone(), ctx.clone());
    store.call(
        ctx,
        Method::Post,
        url,
        Some(body.to_string().into_bytes()),
        Box::new(move |a| {
            let g = match a {
                Ok((200, _)) => Got::Changed,
                Ok((s, b)) => {
                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                    Got::Error(crate::home::photos::said(&v, s))
                }
                Err(e) => Got::Error(e),
            };
            PhotoMode::push(&inbox, &ctx2, g);
        }),
    );
}

impl Albums {
    /// A star click: the Favourites card follows at once (no new library request).
    pub(super) fn starred(&mut self, ids: &[String], on: bool) {
        for p in self.fav_lib.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.starred = on;
        }
        if self.asked_favs {
            self.fav = favourites_card(&self.fav_lib);
        }
    }

    /// The albums holding a picture (from the list asked for at start and after every change).
    pub(in crate::home) fn albums_of(&self, id: &str) -> Vec<&Card> {
        self.albums.iter().filter(|c| c.files.iter().any(|f| f == id)).collect()
    }

    /// Asks for the album list once (the "Add to album" choices need it).
    pub fn boot_cards(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox) {
        if !self.asked {
            self.asked = true;
            get(ctx, store, inbox, "api/photos/albums", |v| Got::Cards(Tab::Albums, v));
        }
        if self.tab == Tab::Albums && !self.asked_favs {
            self.asked_favs = true;
            get(ctx, store, inbox, "api/photos?all=1&sort=taken&desc=1", |v| Got::Cards(Tab::Favourites, v));
        }
        if self.tab == Tab::Places && !self.asked_places {
            self.asked_places = true;
            get(ctx, store, inbox, "api/photos/places", |v| Got::Cards(Tab::Places, v));
        }
        if self.tab == Tab::Events && !self.asked_events {
            self.asked_events = true;
            get(ctx, store, inbox, "api/photos/events", |v| Got::Cards(Tab::Events, v));
        }
    }

    pub fn take_cards(&mut self, t: Tab, v: &Json) {
        match t {
            Tab::Albums => {
                self.albums = cards(v, "albums");
                self.shared = cards(v, "shared").into_iter().filter(|c| !c.owner.is_empty()).collect();
                for c in &self.shared {
                    if let Some((id, _)) = &c.cover {
                        self.pass.insert(id.clone(), c.key());
                    }
                }
            }
            Tab::Places => self.places = cards(v, "places"),
            Tab::People => self.ppl.take(v),
            Tab::Events => self.events = cards(v, "events"),
            Tab::Favourites => {
                self.fav_lib = PhotoMode::parse_pics(v);
                self.fav = favourites_card(&self.fav_lib);
            }
            Tab::Photos | Tab::MyFiles | Tab::Duplicates | Tab::Locked => {}
        }
    }

    /// An album changed on the server: its list (and the opened album) are asked for again.
    pub fn changed(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox) {
        get(ctx, store, inbox, "api/photos/albums", |v| Got::Cards(Tab::Albums, v));
        if let Some(c) = self.open.clone()
            && self.tab == Tab::Albums
        {
            let (url, key) = (c.api(), c.key());
            get(ctx, store, inbox, &url, move |v| Got::Opened(Tab::Albums, key, v));
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn test_state(&self) -> Json {
        let c = |v: &Vec<Card>| {
            v.iter().map(|c| json!({"id": c.id, "name": c.name, "count": c.count, "cover": c.cover.as_ref().map(|c| &c.0)})).collect::<Vec<_>>()
        };
        let mut sel: Vec<&String> = self.selected.iter().collect();
        sel.sort();
        json!({
            "tab": self.tab.name(), "favourites": {"count": self.fav.count, "cover": self.fav.cover.as_ref().map(|c| &c.0)}, "albums": c(&self.albums), "places": c(&self.places), "events": c(&self.events),
            "open": self.open.as_ref().map(|c| json!({"id": c.id, "name": c.name, "owner": c.owner, "role": self.role,
                "members": self.members.iter().map(|m| json!([m.username, m.role])).collect::<Vec<_>>()})),
            "shared": self.shared.iter().map(|c| json!({"id": c.id, "name": c.name, "owner": c.owner, "owner_name": c.owner_name,
                "role": c.role, "count": c.count})).collect::<Vec<_>>(),
            "share": self.share.test_state(),
            "selecting": !self.selected.is_empty(), "selected": sel,
        })
    }
}

impl PhotoMode {
    pub(in crate::home) fn go(&mut self, t: Tab) {
        if self.alb.tab != t {
            self.alb.tab = t;
            self.alb.open = None;
            self.clear_selection();
            self.alb.ask = Ask::None;
            self.alb.share.close();
            self.dups.reset();
            self.lk.reset();
            self.shell.starred_only = t == Tab::Favourites;
            self.reset_folder();
        }
    }

    pub(super) fn take_opened(&mut self, t: Tab, key: &str, v: &Json) {
        if self.alb.tab != t || self.alb.open.as_ref().map(Card::key).as_deref() != Some(key) {
            return;
        }
        if t == Tab::Albums {
            self.alb.members = members(v);
            self.alb.role = v["role"].as_str().unwrap_or("manager").to_string();
        }
        self.loading = false;
        self.waiting = v["waiting"].as_u64().unwrap_or(0);
        if t == Tab::People {
            self.alb.ppl.take_faces(v);
            if let (Some(o), Some(n)) = (self.alb.open.as_mut(), v["name"].as_str()) {
                o.name = n.to_string();
            }
        }
        let pics = Self::parse_pics(v);
        if t == Tab::Albums && key.contains('/') {
            for p in &pics {
                self.alb.pass.insert(p.id.clone(), key.to_string());
            }
        }
        self.alb.selected.retain(|id| pics.iter().any(|p| &p.id == id));
        self.set_pics(pics);
    }

    pub(in crate::home) fn open_card(&mut self, ctx: &egui::Context, store: &Backend, c: Card) {
        self.pics.clear();
        self.viewer = None;
        self.clear_selection();
        self.alb.ask = Ask::None;
        self.loading = true;
        let t = self.alb.tab;
        self.alb.members.clear();
        self.alb.role = if c.owner.is_empty() { "manager".into() } else { c.role.clone() };
        let url = match t {
            Tab::Albums => c.api(),
            Tab::Events => format!("api/photos/events?event={}", enc(&c.id)),
            _ => format!("api/photos/places?place={}", enc(&c.id)),
        };
        let key = c.key();
        self.alb.open = Some(c);
        get(ctx, store, &self.library_inbox, &url, move |v| Got::Opened(t, key, v));
    }

    /// The album and place cards, or the opened one.
    pub(super) fn cards_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        self.alb.share.ui(&ctx, store, &self.library_inbox);
        if let Some(e) = self.error.clone()
            && house::status_line(ui, house::Status::Error, &e)
        {
            self.error = None;
        }
        let t = self.alb.tab;
        if let Some(c) = self.alb.open.clone() {
            if !self.alb.selected.is_empty() {
                self.sel_bar_ui(ui, store);
            } else {
                let back = ui.add(house::quiet_with(
                    Some("chevron_left"),
                    match t {
                        Tab::Albums => "Albums",
                        Tab::Events => "Moments",
                        _ => "Places",
                    },
                    false,
                ));
                house::target(&ctx, "album:back", back.rect);
                if back.clicked() {
                    self.alb.open = None;
                    self.clear_selection();
                    self.alb.ask = Ask::None;
                    self.pics.clear();
                    self.viewer = None;
                }
                ui.add_space(house::S);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&c.name).size(house::TITLE).color(theme::text()));
                    let n = self.pics.len();
                    ui.label(
                        RichText::new(format!("{n} {}", if n == 1 { "picture" } else { "pictures" })).size(house::BODY).color(theme::text_dim()),
                    );
                    if t == Tab::Events && !self.pics.is_empty() && self.pill(ui, "Save as album", false) {
                        self.create(ui.ctx(), store, &c.name, true);
                    }
                    if t == Tab::Albums {
                        let (edit, manage) = may(&self.alb.role);
                        if edit && self.pill(ui, "Add photos", false) {
                            self.open_picker(ui.ctx(), store);
                        }
                        if manage && self.pill(ui, "Share", false) {
                            self.alb.share.open(ui.ctx(), store, &self.library_inbox, &c);
                        }
                        if manage && self.pill(ui, "Rename", false) {
                            self.alb.text = c.name.clone();
                            self.alb.ask = Ask::Rename;
                        }
                        // Only the owner deletes an album (it never deletes the pictures).
                        if c.owner.is_empty() && self.pill(ui, "Delete album", false) {
                            self.alb.ask = Ask::Delete;
                        }
                        if !c.owner.is_empty() {
                            let r = ui.label(
                                RichText::new(format!("Shared by {} · {}", c.owner_name, role_words(&self.alb.role)))
                                    .size(house::NOTE)
                                    .color(theme::text_dim()),
                            );
                            house::target(ui.ctx(), "album:shared_by", r.rect);
                        } else if self.alb.members.len() > 1 {
                            let n = self.alb.members.len() - 1;
                            let r = ui.label(
                                RichText::new(format!("Shared with {n} {}", if n == 1 { "person" } else { "people" }))
                                    .size(house::NOTE)
                                    .color(theme::text_dim()),
                            );
                            house::target(ui.ctx(), "album:shared_with", r.rect);
                        }
                    }
                });
            }
            self.pick_ui(ui, store);
            ui.add_space(house::S);
            if self.pics.is_empty() {
                if self.loading {
                    ui.add_space(house::XL);
                    house::status_line(ui, house::Status::Loading, "Loading…");
                } else if t == Tab::Albums && may(&self.alb.role).0 {
                    if house::empty_state(
                        ui,
                        Some("photo_library"),
                        "No pictures here yet",
                        "Add some, or right-click pictures in Photos and choose Add to album.",
                        Some("Add photos"),
                    ) {
                        self.open_picker(ui.ctx(), store);
                    }
                } else {
                    house::empty_state(ui, Some("photo_library"), "No pictures", "", None);
                }
            } else {
                self.grid(ui, store);
            }
            return;
        }
        // Places opens on the world map (map.rs); "List" there shows these cards.
        if t == Tab::Places && !self.map.list {
            self.map_ui(ui, store);
            return;
        }
        if t == Tab::Places {
            let row = house::page_title_row(ui, "places", "Places", |_| {});
            let top = row.rect.top();
            let sw = egui::Rect::from_min_size(egui::pos2(ui.max_rect().right() - 2.0 * 64.0, top), egui::vec2(2.0 * 64.0, 32.0));
            if let Some(list) = super::map::places_switch(ui, sw, true) {
                self.map.list = list;
            }
            self.alb.boot_cards(&ctx, store, &self.library_inbox);
        } else if t == Tab::Albums {
            house::page_title_row(ui, "albums", "Albums", |ui| {
                if self.pill(ui, "New album", false) {
                    self.alb.text.clear();
                    self.alb.ask = Ask::New;
                }
            });
            self.pick_ui(ui, store);
        } else {
            // Only Moments gets here (Places returned above); the title is the side-menu word.
            house::page_title_row(ui, "moments", "Moments", |_| {});
            self.alb.boot_cards(&ctx, store, &self.library_inbox);
        }
        ui.add_space(house::S);
        let list = match t {
            // Favourites is always the first card of Albums: fixed, never renamed or deleted.
            Tab::Albums => std::iter::once(Card { id: FAVOURITES.into(), name: "Favourites".into(), ..self.alb.fav.clone() })
                .chain(self.alb.albums.iter().cloned())
                .collect(),
            Tab::Events => self.alb.events.clone(),
            _ => self.alb.places.clone(),
        };
        let shared = if t == Tab::Albums { self.alb.shared.clone() } else { Vec::new() };
        if list.is_empty() && shared.is_empty() {
            let (icon, title, hint) = if t == Tab::Albums {
                ("collections", "No albums yet", "Make one, or right-click pictures in Photos and choose Add to album.")
            } else if t == Tab::Events {
                ("event", "No events yet", "Five or more pictures taken close together in time show up here.")
            } else {
                ("location_on", "No places yet", "Pictures with a position (GPS) from folders you can edit show up here.")
            };
            let button = (t == Tab::Albums).then_some("New album");
            if house::empty_view(ui, "albums", icon, title, hint, button, None).is_some() {
                self.alb.text.clear();
                self.alb.ask = Ask::New;
            }
            return;
        }
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Albums: mine, then the ones other people shared with me (as Google Photos).
            for (part, cards) in [("My albums", &list), ("Shared with me", &shared)] {
                if !shared.is_empty() {
                    let r = ui.label(RichText::new(part).size(house::BODY).strong().color(theme::text()));
                    house::target(&ctx, &format!("albums:{part}"), r.rect);
                    ui.add_space(house::S);
                    if cards.is_empty() {
                        house::note(ui, "You haven't made an album yet.");
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(house::L, house::L);
                    for c in cards.iter() {
                        if self.card_ui(ui, &ctx, store, c) {
                            open = Some(c.clone());
                        }
                    }
                });
                if shared.is_empty() {
                    if t == Tab::Albums && self.alb.albums.is_empty() {
                        ui.add_space(house::S);
                        house::note(ui, "No albums yet. Click New album, or right-click pictures in Photos and choose Add to album.");
                    }
                    break;
                }
                ui.add_space(house::XL);
            }
        });
        if let Some(c) = open {
            if t == Tab::Albums && c.id == FAVOURITES {
                self.go(Tab::Favourites);
            } else {
                self.open_card(&ctx, store, c);
            }
        }
    }

    pub(super) fn pill(&self, ui: &mut Ui, label: &str, on: bool) -> bool {
        let b = house::secondary_in(label, theme::BLUE);
        let r = ui.add(if on { b.fill(theme::share()) } else { b });
        house::target(ui.ctx(), &format!("pill-{label}"), r.rect);
        r.clicked()
    }

    fn card_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, c: &Card) -> bool {
        let side = 176.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(side, side + 40.0), Sense::click());
        let img = egui::Rect::from_min_size(rect.min, vec2(side, side));
        let p = ui.painter_at(rect);
        p.rect_filled(img, 8, Color32::from_rgb(0xE8, 0xEA, 0xED));
        if let Some((id, v)) = &c.cover {
            self.want_id(ctx, store, id, Some(v), SMALL);
            let frame = self.frame;
            if let Some(t) = self.tex.get(&(id.clone(), SMALL), frame) {
                let [w, h] = t.size();
                p.image(t.id(), img, super::cover_uv(w as f32, h as f32), Color32::WHITE);
            }
        }
        if resp.hovered() {
            p.rect_filled(img, 8, Color32::from_black_alpha(30));
        }
        let name: String = if c.name.chars().count() > 24 { c.name.chars().take(22).chain("…".chars()).collect() } else { c.name.clone() };
        p.text(rect.min + vec2(2.0, side + 6.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(house::BODY), theme::text());
        house::target(ctx, &format!("album-card:{}", c.name), rect);
        let mut n = format!("{} {}", c.count, if c.count == 1 { "picture" } else { "pictures" });
        if !c.owner.is_empty() {
            n = format!("{} · {n}", c.owner_name);
        }
        p.text(rect.min + vec2(2.0, side + 24.0), egui::Align2::LEFT_TOP, n, egui::FontId::proportional(house::NOTE), theme::text_dim());
        resp.clicked()
    }

    /// Under the bar: the name box, the delete question, and what to do with the selection.
    pub(super) fn pick_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let open = self.alb.open.clone().filter(|_| self.alb.tab == Tab::Albums);
        match self.alb.ask {
            Ask::New | Ask::Rename => {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if self.alb.ask == Ask::New { "Album name" } else { "New name" }).size(house::BODY).color(theme::text_dim()),
                    );
                    let r = ui.add(egui::TextEdit::singleline(&mut self.alb.text).desired_width(220.0));
                    let go = self.pill(ui, "OK", false) || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if go && !self.alb.text.trim().is_empty() {
                        let name = self.alb.text.trim().to_string();
                        if self.alb.ask == Ask::Rename {
                            if let Some(c) = &open {
                                self.rename(&ctx, store, &c.key(), &name);
                            }
                        } else {
                            self.create(&ctx, store, &name, false);
                        }
                        self.alb.ask = Ask::None;
                    }
                    if self.pill(ui, "Cancel", false) {
                        self.alb.ask = Ask::None;
                    }
                });
            }
            Ask::Delete => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Delete this album? The pictures stay where they are.").size(house::BODY).color(theme::text()));
                    if self.pill(ui, "Delete", false) {
                        if let Some(c) = &open {
                            self.delete(&ctx, store, &c.id);
                        }
                        self.alb.ask = Ask::None;
                    }
                    if self.pill(ui, "Cancel", false) {
                        self.alb.ask = Ask::None;
                    }
                });
            }
            Ask::None => {}
        }
    }

    fn create(&mut self, ctx: &egui::Context, store: &Backend, name: &str, all: bool) {
        let files = if all { self.pics.iter().map(|p| p.id.clone()).collect() } else { self.selection() };
        post(ctx, store, &self.library_inbox, "api/photos/albums", json!({"name": name, "files": files}));
        self.clear_selection();
    }

    fn rename(&mut self, ctx: &egui::Context, store: &Backend, id: &str, name: &str) {
        post(ctx, store, &self.library_inbox, &format!("api/photos/albums/{}/rename", album_path(id)), json!({"name": name}));
        if let Some(c) = &mut self.alb.open {
            c.name = name.to_string();
        }
    }

    fn delete(&mut self, ctx: &egui::Context, store: &Backend, id: &str) {
        post(ctx, store, &self.library_inbox, &format!("api/photos/albums/{id}/delete"), json!({}));
        self.alb.open = None;
        self.clear_selection();
        self.pics.clear();
        self.viewer = None;
    }

    /// The test hook (TESTING.md): `home:photos:tab`, `:select`, `:album:new|open|back|add|remove|rename|delete`, `:place:open`.
    #[cfg(target_arch = "wasm32")]
    pub(in crate::home) fn alb_test(&mut self, ctx: &egui::Context, store: &Backend, id: &str, p: &Json) -> Result<(), String> {
        let s = |k: &str| p.get(k).and_then(Json::as_str).unwrap_or("").to_string();
        let find = |v: &[Card], k: &str| v.iter().find(|c| c.id == k || c.name == k).cloned();
        match id {
            "home:photos:tab" => {
                let t = match s("tab").as_str() {
                    // The Timeline page is folded into Photos (card 127): its old name opens Photos.
                    "photos" | "timeline" => Tab::Photos,
                    "favourites" => Tab::Favourites,
                    "albums" => Tab::Albums,
                    "people" => Tab::People,
                    "places" => Tab::Places,
                    "events" => Tab::Events,
                    "duplicates" => Tab::Duplicates,
                    "locked" => Tab::Locked,
                    _ => return Err("tab is photos, favourites, albums, people, places, events, duplicates or locked".into()),
                };
                self.go(t);
            }
            "home:photos:select" => {
                self.clear_selection();
                if p.get("on").and_then(Json::as_bool).unwrap_or(true) {
                    if p.get("all").and_then(Json::as_bool) == Some(true) {
                        self.alb.selected = self.pics.iter().map(|x| x.id.clone()).collect();
                    }
                    for i in p.get("indexes").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_u64) {
                        let x = self.pics.get(i as usize).ok_or("no such picture")?;
                        self.alb.selected.insert(x.id.clone());
                    }
                }
            }
            "home:photos:dups:keep" => {
                let g = p.get("group").and_then(Json::as_u64).unwrap_or(0) as usize;
                let i = p.get("index").and_then(Json::as_u64).unwrap_or(0) as usize;
                if self.dups.groups.get(g).and_then(|x| x.pics.get(i)).is_none() {
                    return Err("no such duplicate".into());
                }
                self.keep_dup(g, i);
            }
            "home:photos:album:new" => {
                let n = s("name");
                self.create(ctx, store, &n, false);
            }
            "home:photos:album:open" => {
                let c = find(&self.alb.albums, &s("album")).or_else(|| find(&self.alb.shared, &s("album"))).ok_or("no such album")?;
                self.alb.tab = Tab::Albums;
                self.open_card(ctx, store, c);
            }
            "home:photos:place:open" => {
                self.alb.tab = Tab::Places;
                self.alb.boot_cards(ctx, store, &self.library_inbox);
                let c = find(&self.alb.places, &s("place")).ok_or("no such place (yet)")?;
                self.open_card(ctx, store, c);
            }
            "home:photos:event:open" => {
                self.alb.tab = Tab::Events;
                self.alb.boot_cards(ctx, store, &self.library_inbox);
                let c = find(&self.alb.events, &s("event")).ok_or("no such event (yet)")?;
                self.open_card(ctx, store, c);
            }
            "home:photos:event:save" => {
                let c = self.alb.open.clone().filter(|_| self.alb.tab == Tab::Events).ok_or("no event is open")?;
                self.create(ctx, store, &c.name, true);
            }
            "home:photos:album:back" => {
                self.alb.open = None;
                self.pics.clear();
            }
            "home:photos:album:add" => {
                let c = find(&self.alb.albums, &s("album")).ok_or("no such album")?;
                let ids = self.selection();
                self.add_to(ctx, store, &c, ids);
            }
            _ => {
                let c = self.alb.open.clone().filter(|_| self.alb.tab == Tab::Albums).ok_or("no album is open")?;
                match id {
                    "home:photos:album:remove" => {
                        let ids = self.selection();
                        self.act(ctx, store, super::pick::Act::Remove, ids, None);
                    }
                    "home:photos:album:rename" => self.rename(ctx, store, &c.key(), &s("name")),
                    "home:photos:album:delete" => self.delete(ctx, store, &c.id),
                    "home:photos:album:share" => self.alb.share.open(ctx, store, &self.library_inbox, &c),
                    _ => return Err(format!("unknown command `{id}`")),
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The left list: views above the divider, tools and settings below, no More menu.
    #[test]
    fn the_left_list_has_views_then_tools() {
        let rows = nav_rows(false);
        let split = rows.iter().position(|r| *r == NavRow::Divider).unwrap();
        let names = |s: &[NavRow]| s.iter().filter_map(|r| if let NavRow::Go(_, l, _) = r { Some(*l) } else { None }).collect::<Vec<_>>();
        assert_eq!(names(&rows[..split]), ["Photos", "Favourites", "Albums", "People", "Places", "Moments"]);
        assert_eq!(names(&rows[split..]), ["Duplicates", "Locked"]);
        assert_eq!(rows.iter().filter(|r| **r == NavRow::Divider).count(), 1);
    }
}
