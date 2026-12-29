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

const RADIUS: u8 = starbase_design::guide::radius::LARGE;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::home) enum Tab {
    #[default]
    Photos,
    /// Every picture I starred, in the normal grid (the left list's "Favourites").
    Favourites,
    Albums,
    Places,
    People,
    Events,
    Duplicates,
    Locked,
    /// The Shared with me page (the side-menu heading; sharedpage.rs).
    Shared,
    /// The Shared drives page (its side-menu heading; sharedpage.rs, card 586).
    Drives,
}

impl Tab {
    pub fn folder_grid(self) -> bool {
        matches!(self, Self::Photos | Self::Favourites)
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    fn name(self) -> &'static str {
        match self {
            Tab::Photos => "photos",
            Tab::Favourites => "favourites",
            Tab::Albums => "albums",
            Tab::Places => "places",
            Tab::People => "people",
            Tab::Events => "events",
            Tab::Duplicates => "duplicates",
            Tab::Locked => "locked",
            Tab::Shared => "shared",
            Tab::Drives => "drives",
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
    /// My album has members (the server's `shared`): the card says "· shared".
    pub shared: bool,
    /// How many other people the album is shared with (card 111): the cover's people badge.
    pub people: u64,
    /// Where my own album is read (ME/ID, the server's `at`): everything in it, also what others added.
    /// Empty: by its id.
    pub at: String,
    /// The album (OWNER/ID) the cover is asked with, when I see that picture only through it.
    pub cover_album: Option<String>,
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

/// The album a picture's preview is asked by.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pass {
    /// OWNER/ID.
    pub album: String,
    /// The picture is mine to open as well, only outside the folders my Photos show: its original is asked as ever.
    pub mine: bool,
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
    match starbase_design::Role::or_viewer(Some(role)) {
        starbase_design::Role::Owner => "You can manage it",
        starbase_design::Role::Editor => "You can add pictures",
        _ => "You can view",
    }
}

/// What my role in an album lets me do: (add and remove pictures, share and rename).
pub(super) fn may(role: &str) -> (bool, bool) {
    let r = starbase_design::Role::or_viewer(Some(role));
    (r.can_edit(), r.can_share())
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
    /// The album list / Favourites have arrived at least once: their side-menu counts show only
    /// then, never a "0" while still loading (card 170 frame 14).
    got_albums: bool,
    got_favs: bool,
    /// Card 312 P3: Favourites' number from the side menu's counts, until its list is here.
    pub(super) fav_hint: Option<u64>,
    asked_places: bool,
    asked_events: bool,
    /// The Albums page asked for the library once, to count and cover its Favourites card.
    asked_favs: bool,
    /// Favourites card: how many pictures I starred, and the newest one (its cover).
    pub(super) fav: Card,
    /// The library listing behind that card, kept so a star click updates it without asking again.
    fav_lib: Vec<super::Pic>,
    /// `fav_lib` holds only the starred pictures (the `&fav=1` answer), not the whole library.
    fav_only: bool,
    /// The album or place opened.
    pub open: Option<Card>,
    pub selected: HashSet<String>,
    text: String,
    ask: Ask,
    pub ppl: super::people::People,
    /// Albums other people shared with me ("Shared with me").
    pub(super) shared: Vec<Card>,
    /// My hidden albums, made to share a few pictures ("Shared by me", card 127 step 10).
    pub(super) by_me: Vec<Card>,
    /// An album to open once the Albums page loads, from the link `?album=OWNER/ID`.
    pub(super) link_album: Option<String>,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    link_read: bool,
    /// Pictures the server shows me only by an album: picture id → that album, sent as `?album=` with its
    /// thumbnail, info and faces (the server's album pass).
    pub(super) pass: HashMap<String, Pass>,
    /// The opened album's member list (the owner first) and my role in it ("manager" for my own).
    pub(super) members: Vec<Member>,
    pub(super) role: String,
    /// What the server says about my pictures in the opened album that not everyone in it sees.
    pub(super) note: Option<String>,
    /// The album's Share dialog (share.rs).
    pub(super) share: super::share::AlbumShare,
    /// The opened album's ⋮ menu (Rename, Download all, Delete album) is open.
    more: bool,
}

/// An album card's size (card 127 step 7): a 4:3 cover with the name and a count line under it.
/// The smallest card width; card 231: cards widen from this to fill the row.
pub(super) const CARD_W: f32 = 200.0;
/// The cover's width to height (4:3), at every card width.
const COVER_RATIO: f32 = 4.0 / 3.0;

/// The line under an album card: "4 pictures", "4 pictures · shared with 2 people" (mine, with
/// members), or "4 pictures · shared by Ann" (someone else's).
pub(super) fn card_line(c: &Card) -> String {
    let n = format!("{} {}", c.count, if c.count == 1 { "picture" } else { "pictures" });
    if !c.owner.is_empty() {
        format!("{n} · shared by {}", c.owner_name)
    } else if c.people > 0 {
        format!("{n} · shared with {}", people_words(c.people))
    } else if c.shared {
        format!("{n} · shared")
    } else {
        n
    }
}

/// "1 person", "3 people".
fn people_words(n: u64) -> String {
    format!("{n} {}", if n == 1 { "person" } else { "people" })
}

/// The people badge on a shared album's cover (card 111): the number of other people in it, and
/// its hover note ("Shared with 2 people"). None for an album nobody else is in.
pub(super) fn people_badge(c: &Card) -> Option<(String, String)> {
    (c.people > 0).then(|| (c.people.to_string(), format!("Shared with {}", people_words(c.people))))
}

/// The part of a `w` × `h` picture that fills a box of `aspect` (width / height), its middle, as
/// texture coordinates.
pub(super) fn fill_uv(w: f32, h: f32, aspect: f32) -> egui::Rect {
    let full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    if w <= 0.0 || h <= 0.0 || aspect <= 0.0 {
        return full;
    }
    let a = w / h;
    if a > aspect {
        let cut = (1.0 - aspect / a) / 2.0;
        egui::Rect::from_min_max(egui::pos2(cut, 0.0), egui::pos2(1.0 - cut, 1.0))
    } else {
        let cut = (1.0 - a / aspect) / 2.0;
        egui::Rect::from_min_max(egui::pos2(0.0, cut), egui::pos2(1.0, 1.0 - cut))
    }
}

/// A button at the right of an opened album's title row, in screen order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Head {
    Share,
    Slideshow,
    AddPhotos,
}

/// The width left in the row that is actually on screen (a parent area can run past the window).
fn visible_room(ui: &egui::Ui) -> f32 {
    ui.available_width().min(ui.clip_rect().right() - ui.cursor().min.x).max(0.0)
}

/// Where the drawn width of one set of title-row buttons is remembered.
fn buttons_key(head: &[Head], more: &[More]) -> egui::Id {
    egui::Id::NULL.with(("album_buttons_w", format!("{head:?}{more:?}")))
}

/// The house button for one of an album's title-row buttons.
fn head_pill(h: Head) -> starbase_design::ui::Pill {
    match h {
        Head::Share => house::primary(starbase_design::ui::SHARE_WORD),
        Head::Slideshow => house::secondary("Slideshow"),
        Head::AddPhotos => house::secondary("Add photos"),
    }
}

/// A row of an opened album's ⋮ menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum More {
    Rename,
    DownloadAll,
    Delete,
}

/// What an opened album offers (card 127 step 7): Share (the main button) for an editor or manager,
/// Slideshow when it has pictures, Add photos for an editor; the ⋮ menu holds Rename (manager),
/// Download all (my own album, with pictures) and Delete album (only the owner).
/// Who may share an album: the same rule as everywhere (share_rule): Editors ("Can add photos")
/// and Managers. The server (photos/shared_albums.rs) agrees: an Editor shares up to Editor,
/// never a Manager. Viewers see Share greyed with the note.
pub(super) fn album_share_allowed(role: &str) -> bool {
    starbase_design::share_rule::can_share(role)
}

/// The album's Share pill: enabled for Editors and Managers; greyed for everyone else, with the note on
/// hover and after a click or tap (starbase_design::share_rule). A greyed pill never reports a click.
/// It is the two-part pill [Share | Shared with 2] (card 232): `others` is how many other people
/// are in the album. Either half opens the share window; the result covers both halves.
pub(super) fn share_pill(ui: &mut egui::Ui, role: &str, others: usize) -> egui::Response {
    let may = album_share_allowed(role);
    let (icon, words) = album_access(others);
    let (s, a) = house::share_pill(ui, "album:share", "album:shared_with", icon, &words, may);
    house::target(ui.ctx(), "pill-Share", s.rect);
    if !may && starbase_design::share_rule::note(ui, s.rect, ui.scope_id().with("album_share_note")) {
        house::target(ui.ctx(), "share:note", s.rect);
    }
    s | a
}

/// The access half of an album's share pill: its icon and words ("Only you", "Shared with 2").
fn album_access(others: usize) -> (&'static str, String) {
    if others == 0 { ("lock", "Only you".to_string()) } else { ("group", format!("Shared with {others}")) }
}

pub(super) fn album_head(role: &str, mine: bool, has_pics: bool) -> (Vec<Head>, Vec<More>) {
    let (edit, manage) = may(role);
    // Share is always shown, greyed for viewers (starbase_design::share_rule, James 2026-11-30).
    let head = [(Head::Share, true), (Head::Slideshow, has_pics), (Head::AddPhotos, edit)];
    let more = [(More::Rename, manage), (More::DownloadAll, mine && has_pics), (More::Delete, mine)];
    (head.into_iter().filter(|x| x.1).map(|x| x.0).collect(), more.into_iter().filter(|x| x.1).map(|x| x.0).collect())
}

impl Albums {
    /// The count beside a view row once its list has arrived (card 170 D2): Favourites, Albums,
    /// People; the others show none.
    pub(super) fn view_count(&self, tab: Tab) -> Option<u64> {
        match tab {
            Tab::Favourites => self.got_favs.then_some(self.fav.count).or(self.fav_hint),
            Tab::Albums => self.got_albums.then_some(self.albums.len() as u64),
            Tab::People => self.ppl.got.then_some((self.ppl.named.len() + self.ppl.groups_total) as u64),
            _ => None,
        }
    }
}

/// Photos' view rows in side-menu order (card 170 D2, A1): tab, key, label, icon. "All photos"
/// is the whole library (was "Library"); Duplicates is back as a row (its ⋮ entry went);
/// Locked stays last and keeps its flag.
pub(super) fn view_rows() -> Vec<(Tab, &'static str, &'static str, &'static str)> {
    let mut v = vec![
        (Tab::Photos, "all", "All photos", "photo_library"),
        (Tab::Favourites, "favourites", "Favourites", "star"),
        (Tab::Albums, "albums", "Albums", "photo_album"),
        (Tab::People, "people", "People", "group"),
        (Tab::Places, "places", "Places", "location_on"),
        (Tab::Events, "moments", "Moments", "event"),
        (Tab::Duplicates, "duplicates", "Duplicates", "content_copy"),
    ];
    if crate::home::LOCKED_PHOTOS_VISIBLE {
        v.push((Tab::Locked, "locked", "Locked", "lock"));
    }
    v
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
            shared: c["shared"].as_bool().unwrap_or(false),
            people: c["people"].as_u64().unwrap_or(0),
            at: c["at"].as_str().unwrap_or("").to_string(),
            cover_album: c["cover_album"].as_str().map(str::to_string),
        })
        .collect()
}

pub(super) type Inbox = Arc<Mutex<Vec<Got>>>;

pub(super) fn get(ctx: &egui::Context, store: &Backend, inbox: &Inbox, url: &str, wrap: impl FnOnce(Json) -> Got + 'static) {
    get_or(ctx, store, inbox, url, wrap, Got::Error);
}

/// [`get`] with its own answer for a failure (card 331 B11: Look-alikes and Duplicates say
/// "Couldn't load" instead of waiting for ever).
pub(super) fn get_or(
    ctx: &egui::Context,
    store: &Backend,
    inbox: &Inbox,
    url: &str,
    wrap: impl FnOnce(Json) -> Got + 'static,
    fail: impl FnOnce(String) -> Got + 'static,
) {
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
                    fail(crate::home::photos::said(&v, s))
                }
                Err(e) => fail(e),
            };
            PhotoMode::push(&inbox, &ctx2, g);
        }),
    );
}

/// Like [`get`], a POST whose JSON answer is wanted (descriptive search, card 144).
pub(super) fn post_get(ctx: &egui::Context, store: &Backend, inbox: &Inbox, url: &str, body: Json, wrap: impl FnOnce(Json) -> Got + 'static) {
    post_get_or(ctx, store, inbox, url, body, wrap, Got::Error);
}

/// [`post_get`]; `then` runs when the request is over, however it went, before the page is told.
pub(super) fn post_get_then(
    ctx: &egui::Context,
    store: &Backend,
    inbox: &Inbox,
    url: &str,
    body: Json,
    wrap: impl FnOnce(Json) -> Got + 'static,
    then: impl FnOnce() + 'static,
) {
    post_answered(ctx, store, inbox, url, body, move |r| {
        let g = r.map_or_else(Got::Error, wrap);
        then();
        g
    });
}

/// [`post_get`] with its own answer for a failure.
pub(super) fn post_get_or(
    ctx: &egui::Context,
    store: &Backend,
    inbox: &Inbox,
    url: &str,
    body: Json,
    wrap: impl FnOnce(Json) -> Got + 'static,
    fail: impl FnOnce(String) -> Got + 'static,
) {
    post_answered(ctx, store, inbox, url, body, move |r| r.map_or_else(fail, wrap));
}

/// A POST whose answer, the JSON or why it failed, `answer` turns into what the page is told.
fn post_answered(
    ctx: &egui::Context,
    store: &Backend,
    inbox: &Inbox,
    url: &str,
    body: Json,
    answer: impl FnOnce(Result<Json, String>) -> Got + 'static,
) {
    let (inbox, ctx2) = (inbox.clone(), ctx.clone());
    store.call(
        ctx,
        Method::Post,
        url,
        Some(body.to_string().into_bytes()),
        Box::new(move |a| {
            let r = match a {
                Ok((s, b)) => {
                    let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                    if s == 200 { Ok(v) } else { Err(crate::home::photos::said(&v, s)) }
                }
                Err(e) => Err(e),
            };
            PhotoMode::push(&inbox, &ctx2, answer(r));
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
        // The starred-only list cannot hold a picture it never had: ask for it again (a small answer).
        if on && self.fav_only && ids.iter().any(|i| !self.fav_lib.iter().any(|p| &p.id == i)) {
            self.asked_favs = false;
        }
        if self.got_favs {
            self.fav = favourites_card(&self.fav_lib);
        }
    }

    /// The whole library arrived (All photos, or the listing behind the tree's counts): the
    /// Favourites count and cover come from it, so the side menu shows that number at once,
    /// with no request of its own (card 170 frame 15). `newest_first` is the listing's order.
    pub(super) fn take_library(&mut self, mut pics: Vec<super::Pic>, newest_first: bool) {
        if !newest_first {
            pics.reverse();
        }
        self.fav_lib = pics;
        self.fav_only = false;
        self.fav = favourites_card(&self.fav_lib);
        self.got_favs = true;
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
            get(ctx, store, inbox, "api/photos?all=1&sort=taken&desc=1&fav=1", |v| Got::Cards(Tab::Favourites, v));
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
                self.got_albums = true;
                self.albums = cards(v, "albums");
                self.by_me = cards(v, "shared_by_me");
                self.shared = cards(v, "shared").into_iter().filter(|c| !c.owner.is_empty()).collect();
                for c in &self.shared {
                    if let Some((id, _)) = &c.cover {
                        self.pass.insert(id.clone(), Pass { album: c.key(), mine: false });
                    }
                }
                for c in self.albums.iter().chain(&self.by_me) {
                    if let (Some((id, _)), Some(album)) = (&c.cover, &c.cover_album) {
                        // The open album's page may have said already that it is mine to open.
                        let mine = self.pass.get(id).is_some_and(|p| p.mine);
                        self.pass.insert(id.clone(), Pass { album: album.clone(), mine });
                    }
                }
            }
            Tab::Places => self.places = cards(v, "places"),
            Tab::People => self.ppl.take(v),
            Tab::Events => self.events = cards(v, "events"),
            Tab::Favourites => {
                self.fav_lib = PhotoMode::parse_pics(v);
                self.fav_only = true;
                self.fav = favourites_card(&self.fav_lib);
                self.got_favs = true;
            }
            Tab::Photos | Tab::Duplicates | Tab::Locked | Tab::Shared | Tab::Drives => {}
        }
    }

    /// The address album `c` is read at. My own one, known here without its place (a note's "Open album"), has it
    /// from the list.
    fn reading(&self, c: &Card) -> String {
        let listed = || self.albums.iter().chain(&self.by_me).find(|x| x.id == c.id).map_or("", |x| x.at.as_str());
        let at = if c.at.is_empty() && c.owner.is_empty() { listed() } else { c.at.as_str() };
        if at.is_empty() { c.api() } else { format!("api/photos/albums/{}", album_path(at)) }
    }

    /// An album changed on the server: its list (and the opened album) are asked for again.
    pub fn changed(&mut self, ctx: &egui::Context, store: &Backend, inbox: &Inbox) {
        get(ctx, store, inbox, "api/photos/albums", |v| Got::Cards(Tab::Albums, v));
        if let Some(c) = self.open.clone()
            && self.tab == Tab::Albums
        {
            let (url, key) = (self.reading(&c), c.key());
            get(ctx, store, inbox, &url, move |v| Got::Opened(Tab::Albums, key, v));
        }
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn test_state(&self) -> Json {
        let c = |v: &Vec<Card>| {
            v.iter()
                .map(|c| json!({"id": c.id, "name": c.name, "count": c.count, "cover": c.cover.as_ref().map(|c| &c.0), "line": card_line(c), "people": c.people}))
                .collect::<Vec<_>>()
        };
        let mut sel: Vec<&String> = self.selected.iter().collect();
        sel.sort();
        json!({
            "tab": self.tab.name(), "favourites": {"count": self.fav.count, "cover": self.fav.cover.as_ref().map(|c| &c.0)}, "albums": c(&self.albums), "places": c(&self.places), "events": c(&self.events),
            "open": self.open.as_ref().map(|c| json!({"id": c.id, "name": c.name, "owner": c.owner, "role": self.role, "note": self.note,
                "members": self.members.iter().map(|m| json!([m.username, m.role])).collect::<Vec<_>>()})),
            "shared": self.shared.iter().map(|c| json!({"id": c.id, "name": c.name, "owner": c.owner, "owner_name": c.owner_name,
                "role": c.role, "count": c.count, "people": c.people})).collect::<Vec<_>>(),
            "shared_by_me": c(&self.by_me),
            "share": self.share.test_state(),
            "selecting": !self.selected.is_empty(), "selected": sel,
            "ask": format!("{:?}", self.ask), "more": self.more,
            "head": self.open.as_ref().map(|c| {
                let (h, m) = album_head(&self.role, c.owner.is_empty(), c.count > 0);
                json!({"buttons": h.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>(), "menu": m.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>(), "share_enabled": album_share_allowed(&self.role)})
            }),
        })
    }
}

impl PhotoMode {
    /// Once per page load: the link `?album=OWNER/ID` (Share › Copy link) opens the Albums page,
    /// and the album when its list arrives.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(in crate::home) fn take_album_link(&mut self) {
        if std::mem::replace(&mut self.alb.link_read, true) {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        let key = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .and_then(|s| web_sys::UrlSearchParams::new_with_str(&s).ok())
            .and_then(|p| p.get("album"))
            .filter(|k| k.contains('/'));
        #[cfg(not(target_arch = "wasm32"))]
        let key: Option<String> = None;
        if let Some(k) = key {
            self.go(Tab::Albums);
            self.alb.link_album = Some(k);
        }
    }

    /// Card 355 S7 (an album share notice's Open): the Albums page, and `OWNER/ID` opens when its list arrives.
    pub(in crate::home) fn open_album_when_listed(&mut self, key: &str) {
        self.go(Tab::Albums);
        self.alb.link_album = Some(key.to_string());
    }

    /// The linked album, opened when the Albums list arrives: mine by its id, someone else's by OWNER/ID.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(in crate::home) fn open_linked(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(k) = self.alb.link_album.take() else { return };
        let Some((owner, id)) = k.split_once('/') else { return };
        let mine = super::share::my_username() == owner;
        let c = if mine {
            Card { id: id.into(), name: "Album".into(), at: k.clone(), ..Default::default() }
        } else {
            Card { id: id.into(), name: "Album".into(), owner: owner.into(), owner_name: owner.into(), role: "viewer".into(), ..Default::default() }
        };
        self.open_card(ctx, store, c);
    }

    pub(in crate::home) fn go(&mut self, t: Tab) {
        if self.alb.tab != t {
            self.alb.tab = t;
            self.shared.load = super::sharedpage::Load::Idle;
            if t == Tab::People {
                // Card 224: a skipped "Same person?" comes back when People is next opened.
                self.alb.ppl.skipped.clear();
                self.sheet_drop();
            }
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
            self.alb.note = v["note"].as_str().map(str::to_string);
        }
        self.loading = false;
        self.waiting = v["waiting"].as_u64().unwrap_or(0);
        if t == Tab::People {
            // The page belongs to this person before its counts land: the reply can arrive before the
            // person's page is first drawn (Firefox, card 255), and that first draw's open() would wipe them.
            self.alb.ppl.pages.open(key);
            self.alb.ppl.take_faces(v);
            if let (Some(o), Some(n)) = (self.alb.open.as_mut(), v["name"].as_str()) {
                o.name = n.to_string();
            }
            // After a merge the page is the kept person: its "N pictures" follows the new list.
            if let (Some(o), Some(ph)) = (self.alb.open.as_mut(), v["photos"].as_array()) {
                o.count = ph.len() as u64;
            }
        }
        let pics = Self::parse_pics(v);
        self.note_pass(&pics, Some(key).filter(|k| t == Tab::Albums && k.contains('/')));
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
        self.alb.note = None;
        self.alb.role = if c.owner.is_empty() { "manager".into() } else { c.role.clone() };
        let url = match t {
            Tab::Albums => self.alb.reading(&c),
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
                self.album_head_ui(ui, store, &c);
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
            self.places_title(ui, true, |_| {});
            self.alb.boot_cards(&ctx, store, &self.library_inbox);
        } else if t == Tab::Albums {
            house::page_title_row(ui, "albums", "Albums", |ui| {
                let r = ui.add(house::secondary("New album"));
                house::target(&ctx, "albums:new", r.rect);
                house::target(&ctx, "pill-New album", r.rect);
                if r.clicked() {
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
        let by_me = if t == Tab::Albums { self.alb.by_me.clone() } else { Vec::new() };
        if list.is_empty() && shared.is_empty() && by_me.is_empty() {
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
        // Card 234: fitted before the scroll area, so the scroll bar can't change it frame to frame.
        let (_, cw) = starbase_design::virt::fill_row(house::grid_width(ui), CARD_W, house::L);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Albums: mine, the hidden ones I made to share a few pictures ("Shared by me"), then
            // the ones other people shared with me (as Google Photos).
            let parts = !shared.is_empty() || !by_me.is_empty();
            for (part, cards) in [("My albums", &list), ("Shared by me", &by_me), ("Shared with me", &shared)] {
                if part != "My albums" && cards.is_empty() {
                    continue;
                }
                if parts {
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
                        if self.card_ui(ui, &ctx, store, c, cw) {
                            open = Some(c.clone());
                        }
                    }
                });
                if !parts {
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

    pub(super) fn card_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, c: &Card, cw: f32) -> bool {
        let cover_h = cw / COVER_RATIO;
        let (rect, resp) = ui.allocate_exact_size(vec2(cw, cover_h + 44.0), Sense::click());
        let img = egui::Rect::from_min_size(rect.min, vec2(cw, cover_h));
        let p = ui.painter_at(rect);
        // Photos is dark only: an empty cover is a dark grey rounded box.
        p.rect_filled(img, RADIUS, Color32::from_gray(0x30));
        if let Some((id, v)) = &c.cover {
            self.want_id(ctx, store, id, Some(v), SMALL);
            let frame = self.frame;
            if let Some(t) = self.tex.get(&(id.clone(), SMALL), frame) {
                let [w, h] = t.size();
                egui::Image::from_texture(egui::load::SizedTexture::new(t.id(), img.size()))
                    .uv(fill_uv(w as f32, h as f32, COVER_RATIO))
                    .corner_radius(RADIUS)
                    .paint_at(ui, img);
            }
        }
        if resp.hovered() {
            p.rect_filled(img, RADIUS, Color32::from_black_alpha(40));
        }
        // Shared albums (card 111): a dark badge at the cover's bottom left, the people icon and
        // how many others are in it. Photos is dark only, so it is always light on dark.
        if let Some((n, note)) = people_badge(c) {
            let font = egui::FontId::proportional(house::NOTE);
            let galley = p.layout_no_wrap(n, font, theme::text());
            let icon = 14.0;
            let size = vec2(6.0 + icon + 4.0 + galley.size().x + 8.0, 22.0);
            let badge = egui::Rect::from_min_size(egui::pos2(img.min.x + 8.0, img.max.y - 8.0 - size.y), size);
            p.rect_filled(badge, size.y / 2.0, theme::page().gamma_multiply(0.85));
            let at = egui::Rect::from_center_size(egui::pos2(badge.min.x + 6.0 + icon / 2.0, badge.center().y), vec2(icon, icon));
            if let Some(i) = crate::icons::icon_in("group", theme::text()) {
                i.paint_at(ui, at);
            }
            p.galley(egui::pos2(at.max.x + 4.0, badge.center().y - galley.size().y / 2.0), galley, theme::text());
            house::target(ctx, &format!("album-shared:{}", c.name), badge);
            ui.interact(badge, ui.scope_id().with(("album-shared", &c.name)), Sense::hover()).on_hover_text(note);
        }
        let name: String = if c.name.chars().count() > 26 { c.name.chars().take(24).chain("…".chars()).collect() } else { c.name.clone() };
        p.text(rect.min + vec2(2.0, cover_h + 8.0), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(house::BODY), theme::text());
        house::target(ctx, &format!("album-card:{}", c.name), rect);
        if self.alb.tab == Tab::Places {
            house::target(ctx, &format!("places:card:{}", c.name), rect);
        }
        p.text(
            rect.min + vec2(2.0, cover_h + 26.0),
            egui::Align2::LEFT_TOP,
            card_line(c),
            egui::FontId::proportional(house::NOTE),
            theme::text_dim(),
        );
        resp.clicked()
    }

    /// An opened album's, place's or moment's title row (card 127 step 7): the title (click to
    /// rename an album I manage) and the count at the left; at the right Share (main), Slideshow,
    /// Add photos and ⋮ (Rename, Download all, Delete album). Who shares it goes on a note below.
    fn album_head_ui(&mut self, ui: &mut Ui, store: &Backend, c: &Card) {
        let ctx = ui.ctx().clone();
        let t = self.alb.tab;
        let albums = t == Tab::Albums;
        let manage = albums && may(&self.alb.role).1;
        let (head, more) = if albums { album_head(&self.alb.role, c.owner.is_empty(), !self.pics.is_empty()) } else { (Vec::new(), Vec::new()) };
        let mut wrap = false;
        ui.horizontal(|ui| {
            let title = egui::Label::new(RichText::new(&c.name).size(house::TITLE).color(theme::text()))
                .sense(if manage { Sense::click() } else { Sense::hover() })
                .selectable(false);
            let title = ui.add(title);
            house::target(&ctx, "album:title", title.rect);
            if manage && title.on_hover_cursor(egui::CursorIcon::Text).on_hover_text("Rename").clicked() {
                self.alb.text = c.name.clone();
                self.alb.ask = Ask::Rename;
            }
            let n = self.pics.len();
            let count =
                ui.label(RichText::new(format!("{n} {}", if n == 1 { "picture" } else { "pictures" })).size(house::BODY).color(theme::text_dim()));
            house::target(&ctx, "album:count", count.rect);
            if t == Tab::Events && !self.pics.is_empty() && self.pill(ui, "Save as album", false) {
                self.create(&ctx, store, &c.name, true);
            }
            // Right to left: the first added is the rightmost (⋮), Share ends up leftmost.
            // At narrow widths (e.g. 640) the buttons don't fit beside the title: they get their own row
            // below it instead of being pushed off the window's right edge.
            // The room is what is visible: the page's area can run past the window's right edge
            // (a viewer's album at 640 did), and the buttons are laid out against that edge.
            wrap = self.album_buttons_width(ui, &head, &more) > visible_room(ui);
            if !wrap {
                self.album_buttons_row(ui, store, c, &head, &more);
            }
        });
        if wrap {
            ui.horizontal(|ui| self.album_buttons_row(ui, store, c, &head, &more));
        }
        if albums && !c.owner.is_empty() {
            let r = ui.label(
                RichText::new(format!("Shared by {} · {}", c.owner_name, role_words(&self.alb.role))).size(house::NOTE).color(theme::text_dim()),
            );
            house::target(&ctx, "album:shared_by", r.rect);
        }
        if albums && let Some(note) = &self.alb.note {
            let r = ui.scope(|ui| {
                ui.set_max_width(visible_room(ui));
                house::note(ui, note);
            });
            house::target(&ctx, "album:note", r.response.rect);
        }
    }

    /// How wide the title row's buttons (Share, Slideshow, Add photos, ⋮) are, with their gaps: the
    /// larger of the estimate and what the buttons really took when last drawn (any role's set).
    fn album_buttons_width(&self, ui: &Ui, head: &[Head], more: &[More]) -> f32 {
        let gap = ui.spacing().item_spacing.x;
        let others = self.alb.members.len().saturating_sub(1);
        let pills: f32 = head
            .iter()
            .map(|h| match h {
                Head::Share => starbase_design::ui::share_pill_width(ui, &album_access(others).1),
                _ => head_pill(*h).width(ui),
            } + gap)
            .sum();
        let guess = pills + if more.is_empty() { 0.0 } else { house::BUTTON_HEIGHT + gap };
        let drawn: f32 = ui.ctx().data(|d| d.get_temp(buttons_key(head, more))).unwrap_or(0.0);
        guess.max(drawn)
    }

    /// The buttons, right-aligned inside the visible part of the row, and remembers their real width.
    fn album_buttons_row(&mut self, ui: &mut Ui, store: &Backend, c: &Card, head: &[Head], more: &[More]) {
        let size = egui::vec2(visible_room(ui), ui.spacing().interact_size.y.max(house::BUTTON_HEIGHT));
        let r = ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let right = ui.cursor().min.x;
            self.album_buttons(ui, store, c, head, more);
            right - ui.cursor().min.x
        });
        let w = r.inner;
        ui.ctx().data_mut(|d| d.insert_temp(buttons_key(head, more), w));
    }

    /// The title row's buttons, laid out right to left.
    fn album_buttons(&mut self, ui: &mut Ui, store: &Backend, c: &Card, head: &[Head], more: &[More]) {
        let ctx = ui.ctx().clone();
        if !more.is_empty() {
            let b = house::icon_button(ui, "more_vert", "More", self.alb.more);
            house::target(&ctx, "album:more", b.rect);
            let open = egui::Popup::menu(&b).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                house::menu(ui, 220.0);
                for m in more {
                    match m {
                        More::Rename => {
                            if house::menu_row(ui, Some("edit"), "Rename", "", true) {
                                self.alb.text = c.name.clone();
                                self.alb.ask = Ask::Rename;
                            }
                        }
                        More::DownloadAll => {
                            if house::menu_row(ui, Some("download"), "Download all", "", true) {
                                self.download_album(&ctx, store);
                            }
                        }
                        More::Delete => {
                            house::menu_sep(ui);
                            if house::menu_row_danger(ui, Some("delete"), "Delete album", "", true) {
                                self.alb.ask = Ask::Delete;
                            }
                        }
                    }
                }
            });
            self.alb.more = open.is_some();
        }
        for h in head.iter().rev() {
            let (r, names): (egui::Response, &[&str]) = match h {
                Head::AddPhotos => (ui.add(head_pill(*h)), &["album:add", "pill-Add photos"]),
                Head::Slideshow => (ui.add(head_pill(*h)), &["album:slideshow"]),
                // The pill registers its own halves (album:share, album:shared_with, pill-Share).
                Head::Share => (share_pill(ui, &self.alb.role, self.alb.members.len().saturating_sub(1)), &[]),
            };
            for n in names {
                house::target(&ctx, n, r.rect);
            }
            if r.clicked() {
                match h {
                    Head::AddPhotos => self.open_picker(&ctx, store),
                    Head::Slideshow => self.slideshow(&ctx),
                    Head::Share => self.alb.share.open(&ctx, store, &self.library_inbox, c),
                }
            }
        }
    }

    /// Download all (the album's ⋮): every picture in it, stacked RAW twins too, as one .zip.
    pub(super) fn download_album(&mut self, ctx: &egui::Context, store: &Backend) {
        if self.pics.is_empty() {
            return;
        }
        let mine: Vec<&super::Pic> = self.pics.iter().filter(|p| self.pic_may(p, super::pick::Act::Download)).collect();
        let (n, left) = (mine.len(), self.pics.len() - mine.len());
        let ids: Vec<String> = mine.iter().flat_map(|p| p.with_stack()).collect();
        if ids.is_empty() {
            self.say(ctx, super::sharedpage::LOOK_ONLY.into(), None);
            return;
        }
        super::pick::download_all(ctx, store, &self.library_inbox, &ids);
        let mut said = if n == 1 { "Downloading 1 picture".to_string() } else { format!("Downloading {n} pictures") };
        if left > 0 {
            said.push_str(&format!(". {}", super::pick::left_words(left, true)));
        }
        self.say(ctx, said, None);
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
                    let r = ui.add_sized(
                        [220.0, house::FIELD_HEIGHT],
                        house::field(&mut starbase_design::half_written::WindowField(&mut self.alb.text), house::BODY),
                    );
                    if !r.lost_focus() && ui.memory(|m| m.focused().is_none()) {
                        r.request_focus(); // typing works straight away, without a second click
                    }
                    let verb = if self.alb.ask == Ask::New { "Create album" } else { "Rename album" };
                    let go = self.pill(ui, verb, false) || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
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
                let name = open.as_ref().map_or(String::new(), |c| c.name.clone());
                let line = format!("\u{201c}{name}\u{201d} goes away, also for anyone it is shared with. The pictures stay where they are.");
                match house::confirm(&ctx, "album_delete", "Delete album?", &line, "Delete album") {
                    starbase_design::ui::Confirm::Yes => {
                        if let Some(c) = &open {
                            self.delete(&ctx, store, &c.id);
                        }
                        self.alb.ask = Ask::None;
                    }
                    starbase_design::ui::Confirm::Cancel => self.alb.ask = Ask::None,
                    starbase_design::ui::Confirm::Open => {}
                }
            }
            Ask::None => {}
        }
    }

    fn create(&mut self, ctx: &egui::Context, store: &Backend, name: &str, all: bool) {
        let files = if all { self.pics.iter().map(|p| p.id.clone()).collect() } else { self.selection() };
        if files.is_empty() {
            post(ctx, store, &self.library_inbox, "api/photos/albums", json!({"name": name}));
            self.clear_selection();
        } else {
            self.new_album(ctx, store, name, files);
        }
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
                    "duplicates" | "lookalikes" => Tab::Duplicates,
                    "locked" => Tab::Locked,
                    _ => return Err("tab is photos, favourites, albums, people, places, events, duplicates, lookalikes or locked".into()),
                };
                self.go(t);
                // `lookalikes` opens Duplicates on its Look-alikes tab (card 218); `duplicates` on Exact copies.
                if t == Tab::Duplicates {
                    self.dups.tab = usize::from(s("tab") == "lookalikes");
                }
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
                self.keep_dup(ctx, store, g, i);
            }
            "home:photos:album:new" => {
                let n = s("name");
                self.create(ctx, store, &n, false);
            }
            "home:photos:album:open" => {
                let c = find(&self.alb.albums, &s("album"))
                    .or_else(|| find(&self.alb.by_me, &s("album")))
                    .or_else(|| find(&self.alb.shared, &s("album")))
                    .ok_or("no such album")?;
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

    /// Frame 14: while Photos loads, the side menu shows no Albums / Favourites / People count
    /// (asked is not loaded: never a "0"); once the lists arrive, their real numbers.
    #[test]
    fn menu_counts_wait_for_the_lists() {
        let mut a = Albums { asked: true, asked_favs: true, ..Default::default() };
        a.ppl.asked = true;
        for t in [Tab::Albums, Tab::Favourites, Tab::People] {
            assert_eq!(a.view_count(t), None, "{t:?} counted before it loaded");
        }
        a.take_cards(Tab::Albums, &serde_json::json!({"albums": []}));
        a.take_cards(Tab::Favourites, &serde_json::json!({"photos": []}));
        a.take_cards(Tab::People, &serde_json::json!({"people": []}));
        for t in [Tab::Albums, Tab::Favourites, Tab::People] {
            assert_eq!(a.view_count(t), Some(0), "{t:?} loaded and empty");
        }
    }

    /// Frame 15: the Favourites count shows once the library has loaded, before the Favourites
    /// page is ever opened (no number while loading); the cover is the newest starred picture
    /// whichever order the listing came in, and a star click moves the count.
    #[test]
    fn favourites_count_comes_with_the_library() {
        let pic = |id: &str, starred: bool| super::super::Pic { id: id.into(), starred, ..Default::default() };
        let mut a = Albums::default();
        assert_eq!(a.view_count(Tab::Favourites), None, "no number while loading");
        // Oldest first (the tree's counts listing): b is the newest starred picture.
        a.take_library(vec![pic("a", true), pic("x", false), pic("b", true)], false);
        assert_eq!(a.view_count(Tab::Favourites), Some(2));
        assert_eq!(a.fav.cover.as_ref().map(|c| c.0.as_str()), Some("b"));
        a.starred(&["x".to_string()], true);
        assert_eq!(a.view_count(Tab::Favourites), Some(3), "a star click counts at once");
        let mut n = Albums::default();
        n.take_library(vec![pic("c", true), pic("d", true)], true);
        assert_eq!(n.fav.cover.as_ref().map(|c| c.0.as_str()), Some("c"));
    }

    /// At a 640-wide window an album's title row can't hold its buttons next to a long title: the
    /// buttons move to their own row and stay inside the window, for every role (a viewer's row is
    /// the greyed Share + Slideshow, a manager's has Add photos and the more menu too).
    #[test]
    fn album_buttons_stay_inside_a_640_window() {
        use egui_kittest::Harness;
        for (role, owner, names) in [
            ("manager", "", &["album:slideshow", "album:share", "album:add", "album:more"][..]),
            ("viewer", "bob", &["album:slideshow", "album:share"][..]),
            ("editor", "bob", &["album:slideshow", "album:share", "album:add"][..]),
        ] {
            let store = Backend::default();
            let mut pm = PhotoMode::default();
            pm.alb.tab = Tab::Albums;
            pm.alb.role = role.into();
            pm.pics.push(super::super::Pic::default());
            let card =
                Card { name: "Summer holiday in the Lake District, 2026".into(), owner: owner.into(), owner_name: owner.into(), ..Card::default() };
            let names: Vec<&'static str> = names.to_vec();
            let ns = names.clone();
            // target_rect only answers for the pass that is drawing, so read the spots inside the frame.
            let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let out = seen.clone();
            // The real page's area can run wider than the window (seen for a viewer at 640: the
            // buttons were laid out against a right edge past the window); give the row such a parent.
            let page_right = std::rc::Rc::new(std::cell::Cell::new(0.0f32));
            let pr = page_right.clone();
            let mut h = Harness::builder().with_size(egui::vec2(640.0, 400.0)).build_ui(move |ui| {
                ui.allocate_ui(egui::vec2(720.0, 400.0), |ui| pm.album_head_ui(ui, &store, &card));
                *out.borrow_mut() = ns.iter().map(|t| house::target_rect(ui.ctx(), t)).collect();
                // The real narrow page (24 px left, 16 px right margin): the wrapped nav list with its
                // divider, the rule below it, then the album head. Nothing may widen it past 624.
                let page = egui::Rect::from_min_max(egui::pos2(24.0, 0.0), egui::pos2(624.0, 400.0));
                let mut p = ui.new_child(egui::UiBuilder::new().max_rect(page).layout(egui::Layout::top_down(egui::Align::Min)));
                p.separator();
                pm.album_head_ui(&mut p, &store, &card);
                pr.set(p.min_rect().right().max(p.max_rect().right()));
            });
            h.run();
            let win = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 400.0));
            for (t, r) in names.iter().zip(seen.borrow().iter()) {
                let r = r.unwrap_or_else(|| panic!("{role}: {t} not drawn"));
                assert!(win.contains_rect(r), "{role}: {t} at {r:?} is outside the 640 window");
            }
            assert!(page_right.get() <= 624.0, "{role}: the page reaches {} (past its 16 px right margin)", page_right.get());
        }
    }

    /// Card 127 step 7: every role × mine × pictures gives the right buttons and ⋮ rows.
    #[test]
    fn an_opened_album_offers_what_the_role_allows() {
        use {Head::*, More::*};
        let cases: [(&str, bool, bool, &[Head], &[More]); 8] = [
            ("manager", true, true, &[Share, Slideshow, AddPhotos], &[Rename, DownloadAll, Delete]),
            ("manager", true, false, &[Share, AddPhotos], &[Rename, Delete]),
            ("manager", false, true, &[Share, Slideshow, AddPhotos], &[Rename]),
            ("editor", false, true, &[Share, Slideshow, AddPhotos], &[]),
            ("editor", false, false, &[Share, AddPhotos], &[]),
            ("viewer", false, true, &[Share, Slideshow], &[]),
            ("viewer", false, false, &[Share], &[]),
            ("", false, true, &[Share, Slideshow], &[]),
        ];
        assert!(album_share_allowed("manager"), "manager enabled");
        for (role, opens, note) in [("viewer", false, true), ("editor", true, false), ("manager", true, false)] {
            let opened = std::rc::Rc::new(std::cell::Cell::new(false));
            let o = opened.clone();
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(300.0, 120.0)).build_ui(move |ui| {
                if share_pill(ui, role, 0).clicked() {
                    o.set(true);
                }
            });
            h.run();
            {
                use egui_kittest::kittest::Queryable;
                h.get_by_label("Share").click();
                h.run();
                assert_eq!(opened.get(), opens, "{role}: click opens");
                assert_eq!(h.query_by_label(starbase_design::share_rule::NOTE).is_some(), note, "{role}: note");
            }
        }
        assert!(album_share_allowed("editor") && !album_share_allowed("viewer"), "editor enabled, viewer greyed");
        // Card 159 F: the (role x owner) table. Albums are like files: an Editor ("Can add
        // photos") shares up to Editor, as the server allows (PR 411); a Viewer can't.
        for (role, owner, enabled) in [
            ("viewer", false, false),
            ("commenter", false, false),
            ("editor", false, true),
            ("manager", false, true),
            ("owner", true, true),
            ("", false, false),
        ] {
            assert_eq!(album_share_allowed(role), enabled, "Album {role:?} owner={owner}");
        }
        for (role, mine, pics, h, m) in cases {
            assert_eq!(album_head(role, mine, pics), (h.to_vec(), m.to_vec()), "{role} mine={mine} pics={pics}");
        }
    }

    /// The line under each kind of album card.
    #[test]
    fn album_cards_say_how_many_and_shared() {
        let card = |count, shared, owner: &str| Card {
            count,
            shared,
            owner: owner.into(),
            owner_name: if owner.is_empty() { String::new() } else { "Ann".into() },
            ..Card::default()
        };
        for (c, want) in [
            (card(4, false, ""), "4 pictures"),
            (card(1, false, ""), "1 picture"),
            (card(0, false, ""), "0 pictures"),
            (card(4, true, ""), "4 pictures · shared"),
            (Card { people: 2, ..card(4, true, "") }, "4 pictures · shared with 2 people"),
            (Card { people: 1, ..card(1, true, "") }, "1 picture · shared with 1 person"),
            (card(2, false, "ann"), "2 pictures · shared by Ann"),
        ] {
            assert_eq!(card_line(&c), want);
        }
        let v = json!({"albums": [{"id": "a", "name": "A", "count": 4, "shared": true}, {"id": "b", "name": "B", "count": 1}]});
        let got: Vec<bool> = cards(&v, "albums").iter().map(|c| c.shared).collect();
        assert_eq!(got, [true, false]);
        // Card 111: the server's count of other people becomes the cover badge.
        let v = json!({"albums": [{"id": "a", "name": "A", "people": 3}, {"id": "b", "name": "B"}]});
        let badges: Vec<_> = cards(&v, "albums").iter().map(people_badge).collect();
        assert_eq!(badges, [Some(("3".to_string(), "Shared with 3 people".to_string())), None]);
    }

    /// Album covers are 4:3 and crop the middle of wide, tall and square pictures.
    #[test]
    fn album_covers_crop_to_four_by_three() {
        assert!((COVER_RATIO - 4.0 / 3.0).abs() < 1e-6);
        let a = 4.0 / 3.0;
        for (w, h) in [(400.0, 300.0), (1600.0, 900.0), (300.0, 300.0), (600.0, 1200.0), (0.0, 10.0)] {
            let uv = fill_uv(w, h, a);
            assert!(uv.min.x >= 0.0 && uv.min.y >= 0.0 && uv.max.x <= 1.0 && uv.max.y <= 1.0, "{w}x{h}: {uv:?}");
            // Left/right and top/bottom cuts are equal (the middle), and the shown part is 4:3.
            assert!((uv.min.x - (1.0 - uv.max.x)).abs() < 1e-6 && (uv.min.y - (1.0 - uv.max.y)).abs() < 1e-6);
            if w > 0.0 {
                let shown = (uv.width() * w) / (uv.height() * h);
                assert!((shown - a).abs() < 1e-3, "{w}x{h}: {shown}");
            }
        }
    }

    /// The side menu's Photos views, in the mockup's order (card 170 D2, A1).
    #[test]
    fn the_side_menu_views_are_in_order() {
        let names: Vec<&str> = view_rows().iter().map(|v| v.2).collect();
        let mut want = vec!["All photos", "Favourites", "Albums", "People", "Places", "Moments", "Duplicates"];
        if crate::home::LOCKED_PHOTOS_VISIBLE {
            want.push("Locked");
        }
        assert_eq!(names, want);
    }
}
