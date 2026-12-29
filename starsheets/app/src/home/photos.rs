//! "View as photos": a folder of the Drive as a grid of pictures (Photos job 2), over the
//! server's photo index (crates/server/src/photos, docs/photos-api.md).
//!
//! - The switch is remembered per person (`starsheets_home_photos`). A folder where Photos isn't
//!   on yet asks first; turning it on (`POST api/photos/enable`) lets the server make thumbnails.
//! - The grid is virtualised: only the rows on screen are laid out, thumbnails are asked for in
//!   the order they're shown (plus one screen ahead), a few at a time.
//! - Textures have a budget ([`Textures`]): least recently drawn go first, never one drawn this
//!   frame. 96 MB in the browser, 256 MB on the desktop.
//! - Pictures are decoded by the browser on the web (`createImageBitmap`, off the main thread,
//!   EXIF orientation applied), by the `image` crate on the desktop.
//! - The full-screen viewer and slideshow are in viewer.rs; the editor (Edit, or E) in photo_edit.rs.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use egui::{Color32, Rect, RichText, Sense, Ui, pos2, vec2};
use serde_json::Value as Json;

mod adding;
#[cfg(test)]
mod album_own_tests;
pub(super) mod albums;
mod compare_exact;
mod compare_model;
mod compare_ui;
#[cfg(test)]
mod default_tests;
mod dispatch;
mod dupcard;
mod dups;
mod empty;
#[cfg(test)]
mod fetch_tests;
mod finemap;
#[cfg(test)]
mod finemap_tests;
mod grid_keys;
mod hashtile;
#[cfg(test)]
mod hashtile_tests;
mod justify;
mod keepdetails;
mod keepui;
mod locked;
/// Info's "+ Added from <folder>" note (viewer.rs), from Duplicates > Keep (keepdetails.rs).
pub(super) fn keep_added_note(details_added: &serde_json::Value, field: &str) -> Option<String> {
    keepdetails::added_note(details_added, field)
}
mod lookalike_v3;
mod lookalikes;
mod map;
mod months;
pub(super) use map::mini_map_shown;
#[cfg(test)]
mod months_tests;
mod people;
#[cfg(test)]
mod person_actions_tests;
mod pick;
pub(crate) mod scan;
mod scrub;
pub(super) mod search;
mod share;
#[cfg(test)]
mod shared_pages_tests;
mod sharedpage;
pub(super) mod shell;
#[cfg(test)]
mod smooth_tests;
pub(super) mod stats;
mod timeline;
pub(in crate::home) use timeline::FolderChip;
mod upload;

pub(super) use pick::{Act, Out, left_words};

use super::viewer::Viewer;
use crate::house;
use crate::store::{Backend, Method, enc};
use crate::theme;
use starbase_design::browser_file::{FOREIGN, no_answer};

/// Thumbnail sizes the server makes; 0 = the original file.
pub(super) const SMALL: u32 = 256;
pub(super) const LARGE: u32 = 1024;
/// The viewer's screen copy (the server's 2560 px one): what a big picture is shown from; the
/// original is only downloaded, never fetched just to look at it.
pub(super) const SCREEN: u32 = 2560;
pub(super) const ORIGINAL: u32 = 0;
/// Pictures asked for at once (card 312 S2: 6 -> 12 so the browser's own queue never runs dry).
const AT_ONCE: usize = 12;
/// Requests kept waiting for a free slot: the pictures on screen and a screen ahead.
const QUEUE_MAX: usize = 32;
/// How long a decoded picture nobody asks for any more (and not on screen) waits for its upload (s).
const UNWANTED_FOR: f64 = 2.0;
/// The gap between pictures (the rows' target height: justify.rs).
const GAP: f32 = 4.0;
/// How long to wait before asking again for a thumbnail the server is still making (s).
const RETRY: f64 = 2.0;
/// How often the listing is asked for again while pictures are still being read (s).
const RELIST: f64 = 3.0;
/// How long after a paste or an upload the open folder keeps being listed again (see `relist_until`).
pub(super) const PASTE_RELIST_FOR: f64 = 12.0;

/// Whether the open folder should be listed again: pictures still being prepared, a paste just
/// landed (its copy reaches the index a moment later), or a listed picture is still pending.
fn wants_relist(waiting: u64, now: f64, relist_until: f64, pending: bool) -> bool {
    waiting > 0 || now < relist_until || pending
}

#[cfg(test)]
mod relist_tests {
    #[test]
    fn a_paste_keeps_the_folder_listing_fresh_for_a_while() {
        use super::{PASTE_RELIST_FOR, wants_relist};
        // Ctrl+V at t=100: the server said 0 waiting and nothing pending, yet the copy is coming.
        assert!(wants_relist(0, 101.0, 100.0 + PASTE_RELIST_FOR, false));
        assert!(!wants_relist(0, 100.0 + PASTE_RELIST_FOR + 0.1, 100.0 + PASTE_RELIST_FOR, false));
        assert!(wants_relist(2, 500.0, 0.0, false) && wants_relist(0, 500.0, 0.0, true));
    }
}

#[cfg(target_arch = "wasm32")]
const BUDGET: usize = 96 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const BUDGET: usize = 256 * 1024 * 1024;

/// A picture's texture: (file id, size).
pub(super) type Key = (String, u32);

/// Card 191 (C1): the pictures shown, behind a wrapper whose every change bumps a counter, so
/// the date order and the grid layouts are worked out again only when the list changed (they
/// used to be checked or rebuilt every frame). Reading is free; any `&mut` access (a change to
/// one picture's date, a delete, a sort, a new list) gets a new number. Nothing can forget it.
#[derive(Clone, Debug)]
pub(super) struct PicList {
    pics: Vec<Pic>,
    version: u64,
}

/// The next list number: unique across every list, so a list put in place of another never
/// looks unchanged.
fn next_gen() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl PicList {
    /// The list's number: changes whenever the list or any picture in it may have changed.
    pub fn version(&self) -> u64 {
        self.version
    }
}

impl Default for PicList {
    fn default() -> Self {
        Self { pics: Vec::new(), version: next_gen() }
    }
}

impl std::ops::Deref for PicList {
    type Target = Vec<Pic>;
    fn deref(&self) -> &Vec<Pic> {
        &self.pics
    }
}

impl std::ops::DerefMut for PicList {
    fn deref_mut(&mut self) -> &mut Vec<Pic> {
        self.version = next_gen();
        &mut self.pics
    }
}

impl From<Vec<Pic>> for PicList {
    fn from(pics: Vec<Pic>) -> Self {
        Self { pics, version: next_gen() }
    }
}

impl FromIterator<Pic> for PicList {
    fn from_iter<I: IntoIterator<Item = Pic>>(iter: I) -> Self {
        Self::from(iter.into_iter().collect::<Vec<_>>())
    }
}

impl<'a> IntoIterator for &'a PicList {
    type Item = &'a Pic;
    type IntoIter = std::slice::Iter<'a, Pic>;
    fn into_iter(self) -> Self::IntoIter {
        self.pics.iter()
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Pic {
    pub id: String,
    pub name: String,
    /// The folder it lives in (the server's `folder`), for "Show in folder".
    pub folder: String,
    /// The content tag (thumbnail address), when the server has read it.
    pub v: Option<String>,
    pub state: String,
    pub taken: Option<String>,
    pub modified: i64,
    pub width: u32,
    pub height: u32,
    /// Starred by me (the server marks every listed picture, wherever it lives).
    pub starred: bool,
    pub size: u64,
    pub camera: Option<String>,
    /// Where it was taken, only when the server says this person may see it.
    pub gps: Option<(f64, f64)>,
    /// The town (or rounded position) of `gps`, named by the server.
    pub place: Option<String>,
    /// The media type ("image/jpeg", "video/mp4"...).
    pub media: String,
    /// A video's length, seconds.
    pub duration: Option<f64>,
    /// Camera RAW files stacked under this JPEG (same base name, same folder).
    pub stack: Vec<StackFile>,
    /// The labels people typed (Info panel), as the listing carries them.
    pub labels: Vec<String>,
    /// Its AI tags, best first: only while AI tags are on, never a removed one (the listing's `ai`).
    pub ai: Vec<String>,
    /// Card 312 P3.2: its ThumbHash (the listing's `th`, base64), drawn as a colour tile until the
    /// preview arrives; None: the grey tile (not made since the server learnt it).
    pub th: Option<String>,
    /// Shown to me only because it is in this album (OWNER/ID, the listing's `album`): only to look at.
    pub album: Option<String>,
    /// Mine to open, but outside the folders my Photos show: its preview is asked by this album (the listing's `ask`).
    pub ask: Option<String>,
    /// I may open the file but not change it (the listing's `role`).
    pub view_only: bool,
}

/// A JSON list of words (`labels`, `ai`), blanks dropped.
fn words(v: &Json) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|w| w.as_str()).map(str::trim).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// A file stacked under a picture: its RAW twin.
#[derive(Clone, Debug, Default)]
pub(super) struct StackFile {
    pub id: String,
    pub name: String,
    pub v: Option<String>,
    pub size: u64,
}

impl Pic {
    /// This picture's id and its stacked files' ids (what Download and Delete act on).
    pub fn with_stack(&self) -> Vec<String> {
        std::iter::once(self.id.clone()).chain(self.stack.iter().map(|f| f.id.clone())).collect()
    }

    pub fn is_video(&self) -> bool {
        self.media.starts_with("video/")
    }
}

/// What to show for a failed request: the server's own words, except "no such file" (a picture
/// moved or deleted since the list was drawn), which read like a leaked internal message at the
/// top of Photos (To-do 3 row 43).
pub(crate) fn said(v: &Json, status: u16) -> String {
    said_in(v, status, "")
}

/// Like [`said`], with a prefix for the fallback ("Not saved: the server said 500.").
pub(crate) fn said_in(v: &Json, status: u16, what: &str) -> String {
    match v["error"].as_str() {
        Some(e) if e.trim().eq_ignore_ascii_case("no such file") => "That picture isn't there any more. It was moved or deleted.".to_string(),
        Some(e) => e.to_string(),
        None if what.is_empty() => format!("The server said {status}."),
        None => format!("{what}: the server said {status}."),
    }
}

#[cfg(test)]
mod said_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_such_file_is_never_shown_raw() {
        let t = said(&json!({"error": "no such file"}), 404);
        assert!(!t.contains("no such file") && t.contains("isn't there"), "{t}");
        assert_eq!(said_in(&json!({"error": "no such file"}), 404, "Not saved"), t);
    }

    #[test]
    fn other_messages_pass_through() {
        assert_eq!(said(&json!({"error": "You don't have access to that."}), 403), "You don't have access to that.");
        assert_eq!(said(&json!({}), 500), "The server said 500.");
        assert_eq!(said_in(&json!({}), 500, "No copy made"), "No copy made: the server said 500.");
    }
}

/// A video's length as the tile shows it: `0:07`, `12:30`, `1:02:03`.
pub(super) fn duration_label(secs: f64) -> String {
    let t = secs.max(0.0).round() as u64;
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A video's tile: a play triangle in a dark disc in the middle, its length at the bottom right.
/// A stack's tile: a small dark chip with the number of files, bottom left.
fn stack_badge(painter: &egui::Painter, rect: Rect, n: usize) {
    let chip = Rect::from_min_size(rect.left_bottom() + vec2(6.0, -26.0), vec2(34.0, 20.0));
    painter.rect_filled(chip, 10, Color32::from_black_alpha(170));
    painter.text(chip.center(), egui::Align2::CENTER_CENTER, n.to_string(), egui::FontId::proportional(12.0), Color32::WHITE);
}

fn video_badge(painter: &egui::Painter, rect: Rect, duration: Option<f64>) {
    let c = rect.center();
    let r = (rect.width() * 0.16).clamp(14.0, 30.0);
    painter.circle_filled(c, r, Color32::from_black_alpha(150));
    painter.add(egui::Shape::convex_polygon(
        vec![c + vec2(-r * 0.3, -r * 0.45), c + vec2(-r * 0.3, r * 0.45), c + vec2(r * 0.5, 0.0)],
        Color32::WHITE,
        egui::Stroke::NONE,
    ));
    if let Some(d) = duration {
        let font = egui::FontId::proportional(house::NOTE);
        let g = painter.layout_no_wrap(duration_label(d), font, Color32::WHITE);
        let pos = rect.right_bottom() - vec2(6.0, 6.0) - g.size();
        painter.rect_filled(Rect::from_min_size(pos, g.size()).expand2(vec2(4.0, 2.0)), 4, Color32::from_black_alpha(170));
        painter.galley(pos, g, Color32::WHITE);
    }
}

/// Whether a Favourite click turns stars on: like Google Photos, any not yet a favourite → all
/// become one, else all stop. `photos` is Photos' own listing, which holds pictures in subfolders
/// and albums; `drive` (the open folder's files) is only a fallback for a picture not listed there.
pub(super) fn stars_on(ids: &[String], photos: &[Pic], drive: impl Fn(&str) -> Option<bool>) -> bool {
    !ids.iter().all(|id| photos.iter().find(|p| &p.id == id).map(|p| p.starred).or_else(|| drive(id)).unwrap_or(false))
}

/// Answers, from the network or a decoder (possibly another thread on the desktop).
#[allow(clippy::large_enum_variant)] // a Card grew by the people count (card 111); answers are few
pub(super) enum Got {
    Listed(u64, Result<Json, String>),
    /// Card 312 P3: the library's months (for this listing request), one month's pictures, the side menu's numbers.
    Months(u64, Result<Json, String>),
    Month(u64, String, Option<Json>),
    /// The request it was asked under, and the answer: a reply of an older request is dropped.
    MonthCounts(u64, Json),
    /// Select all in months: the ids of every picture (listing number, reply).
    SelectIds(u64, String, Option<Json>),
    /// How many pictures the subfolders of an empty folder hold.
    Below(String, usize),
    Switched,
    /// The background work answer (`api/photos/background`, card 194).
    Background(Json),
    /// The whole-library listing, asked only for the tree's per-folder counts.
    Counted(Json),
    /// The cheap stamp poll's answer while pictures are prepared (card 312).
    Polled(Json),
    Image(Key, Option<egui::ColorImage>),
    /// The server is still making it: ask again later.
    NotYet(Key),
    Error(String),
    /// The album or place list (albums.rs), and one opened.
    Cards(albums::Tab, Json),
    /// The Shared with me page's answer (sharedpage.rs): the reply or why it failed.
    Shared(Result<Json, String>),
    /// A People read tagged with the change count when it was sent (people_instant.rs): dropped
    /// if a change came after it.
    PeopleRead(u32, Box<Got>),
    /// The open person's page read again after files were binned or put back (people_pictures.rs):
    /// the person, whether it was one of the follow-up reads, and the answer.
    PersonAgain(String, bool, Result<Json, String>),
    /// Every picture with a position, for the Places map (map.rs).
    Map(Json),
    /// The detailed world map (finemap.rs): which one the server has (None: no answer), the names on
    /// a piece of it, and that a piece was asked of a map that is no longer there.
    MapState(Option<Json>),
    MapNames(Key, Vec<u8>),
    MapOld(Key),
    /// A person's pictures, for their search chip (search.rs).
    PersonPics(String, Json),
    /// A page of a person's faces (person, generation, page, answer; None = failed).
    FacePage(String, u64, usize, Option<Json>),
    /// The AI tags settings, for whether descriptive search is offered (card 144).
    DescribeState(Json),
    /// A descriptive search's matches: the phrase and `{"found": [{"v", "score"}]}`.
    Described(String, Json),
    /// The Duplicates list for a folder (dups.rs).
    Dups(String, Json),
    /// The Look-alikes list for a folder (lookalikes.rs).
    Looks(String, Json),
    /// The Duplicates / Look-alikes list could not be loaded (card 331 B11): the tab (0, 1) and why.
    ListFailed(usize, String),
    /// What Keep would do for a look-alike group (card 260): its key, the body asked with, the reply.
    DupPreview(String, String, Json),
    /// Keep's reply (the kept copy's id first) and Undo's reply.
    DupKept(String, Json),
    DupUndone(Json),
    /// Look-alikes "Keep all" (card 319 S6b) and its Undo: group key, `on`, HTTP status (0 = no
    /// answer) and the reply.
    LookKeepAll(String, bool, u16, Json),
    /// Clear many's reply (card 302 B2).
    DupsKeptMany(Json),
    Opened(albums::Tab, String, Json),
    /// An album's Share dialog (share.rs): its members (which opening of it, the album),
    /// and the accounts on this server.
    AlbumMembers(u64, Json),
    AlbumUsers(u64, Json),
    /// The album's sharing was saved (which opening of the window, the server's answer).
    AlbumShared(u64, Json),
    /// A request of the album's Share window failed: which opening of it, and why.
    AlbumShareFailed(u64, String),
    /// The album made to share several pictures (card 127 step 10).
    ShareNew(Json),
    /// An album changed: ask again.
    Changed,
    /// A person changed (people.rs): what the opened one is called now.
    PersonIs(Option<String>),
    /// The same, and how many faces were left alone because another account named them.
    OthersLeft(Option<String>, usize),
    /// A change shown at once was refused: the screen goes back, with this message (card 257).
    PeopleFailed(String, Option<(String, Json, &'static str)>),
    /// A fix of faces on a person's page answered, or its Undo did (people_fix.rs): which press.
    Fixed(u64, people::fix::Answer),
    FixUndone(u64, Result<people::fix::Undone, String>),
    /// A "Same person?" answer was refused (people.rs): the face asked about, the server's words,
    /// and whether the question itself changed (the list is read again).
    SameRefused(i64, String, bool),
    /// The window with all faces of a question (people_same.rs), by its opening: the faces, a
    /// batch saved (and the person's name), a batch undone; or the status and why not.
    SheetOpened(u64, Result<Json, (u16, String)>),
    SheetSaved(u64, String, Result<Json, (u16, String)>),
    SheetUndone(u64, Result<Json, (u16, String)>),
    /// "This is also…" (people_merge.rs): the entries most like one (its id), a merge's answer
    /// (with the Undo bar's words and the kept one's name), an undo done.
    Alike(String, Json),
    Merged(Json, String, String),
    Unmerged(String),
    /// Pictures went into an album (pick.rs): the album, how many were new, how many were asked, the new
    /// ones, and what the server says about them.
    Added(albums::Card, u64, u64, Vec<String>, Option<String>),
    /// The answer to adding (an `Added` or an `Error`), with the action's number (pick.rs `begins`) and
    /// whether the answer was lost.
    AddEnded(u64, bool, Box<Got>),
    /// "Remove from album" (action number, its words) was answered: what undoes it, or why not, and whether the answer was lost.
    Removed(u64, String, Result<super::undo::Step, String>, bool),
    /// The "Add photos" picker's months, newest first (pick.rs), then one month's pictures at a time.
    PickerMonths(Json),
    PickerMonth(String, Json),
    /// A picker request failed: its month (None = the months list) and the error.
    PickerFailed(Option<String>, String),
    /// Locked (locked.rs): its state, a password accepted or refused, pictures moved in (true) or out.
    LockedState(Json),
    Unlocked,
    Wrong(String),
    Moved(Vec<String>, bool),
    /// A picture was turned (id, left, the new thumbnail version) or couldn't be; and whether the answer was lost.
    Rotated(String, bool, Result<Option<String>, String>, bool),
    /// The faces in a picture (the viewer's Info panel): its id and the answer (Null: none).
    InPhoto(String, Json),
    /// The Info panel's details of a picture (GET /api/photos/info), Null when they couldn't be read.
    InfoDetail(String, Json),
    /// A save of the Info panel's fields: the picture, then the new etag and fields, or what went wrong.
    InfoSaved(String, Result<(String, Json), String>),
    /// An AI tag kept or removed in the Info panel: the picture, then nothing or what went wrong.
    AiTagDone(String, Result<(), String>),
    Nothing,
    /// A file on the upload bar was read: its id there, and its bytes.
    Read(usize, crate::store::FileRead),
    /// What a Paste found on the computer's clipboard (pictures, or why none), and the folder it was asked in.
    OsPaste(String, crate::store::Pasted),
    Uploaded(usize, crate::store::Answer),
}

/// Textures within a budget of bytes, least recently drawn going first.
pub(super) struct Textures {
    map: HashMap<Key, (egui::TextureHandle, usize, u64)>,
    pub total: usize,
    pub budget: usize,
}

impl Default for Textures {
    fn default() -> Textures {
        Textures { map: HashMap::new(), total: 0, budget: BUDGET }
    }
}

impl Textures {
    pub fn get(&mut self, k: &Key, frame: u64) -> Option<egui::TextureHandle> {
        let e = self.map.get_mut(k)?;
        e.2 = frame;
        Some(e.0.clone())
    }
    pub fn has(&self, k: &Key) -> bool {
        self.map.contains_key(k)
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn len(&self) -> usize {
        self.map.len()
    }
    /// Forgets every size of picture `id` (its edits changed).
    pub fn forget(&mut self, id: &str) {
        let gone: Vec<Key> = self.map.keys().filter(|k| k.0 == id).cloned().collect();
        for k in gone {
            if let Some(v) = self.map.remove(&k) {
                self.total -= v.1;
            }
        }
    }
    /// Forgets every size of every picture in `ids` (one pass over the textures).
    pub fn forget_many(&mut self, ids: &HashSet<String>) -> usize {
        let gone: Vec<Key> = self.map.keys().filter(|k| ids.contains(&k.0)).cloned().collect();
        for k in &gone {
            if let Some(v) = self.map.remove(k) {
                self.total -= v.1;
            }
        }
        gone.len()
    }
    pub fn insert(&mut self, k: Key, t: egui::TextureHandle, frame: u64) {
        let bytes = t.size()[0] * t.size()[1] * 4;
        if let Some(old) = self.map.insert(k, (t, bytes, frame)) {
            self.total -= old.1;
        }
        self.total += bytes;
    }
    /// Frees textures, least recently drawn first, until within the budget; never one drawn in
    /// `frame` or later (it is on screen). `others`: bytes the world map holds of the same budget.
    pub fn evict(&mut self, frame: u64, others: usize) {
        while self.total + others > self.budget {
            let Some(k) = self.map.iter().filter(|(_, v)| v.2 < frame).min_by_key(|(_, v)| v.2).map(|(k, _)| k.clone()) else { return };
            if let Some(v) = self.map.remove(&k) {
                self.total -= v.1;
            }
        }
    }
}

/// The part of a picture `w` × `h` that fills a square (the middle of it), as texture coordinates.
pub(super) fn cover_uv(w: f32, h: f32) -> Rect {
    if w <= 0.0 || h <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let a = w / h;
    if a > 1.0 {
        let cut = (1.0 - 1.0 / a) / 2.0;
        Rect::from_min_max(pos2(cut, 0.0), pos2(1.0 - cut, 1.0))
    } else {
        let cut = (1.0 - a) / 2.0;
        Rect::from_min_max(pos2(0.0, cut), pos2(1.0, 1.0 - cut))
    }
}

/// "14 July 2024" from an EXIF date (`2024-07-14T18:30:05+01:00`), or the modified time.
pub(super) fn date_label(taken: Option<&str>, modified: i64) -> String {
    use starbase_design::days::MONTHS;
    if let Some(t) = taken
        && t.len() >= 10
        && let (Ok(y), Ok(m), Ok(d)) = (t[0..4].parse::<u32>(), t[5..7].parse::<usize>(), t[8..10].parse::<u32>())
        && (1..=12).contains(&m)
    {
        return format!("{d} {} {y}", MONTHS[m - 1]);
    }
    super::ago(modified)
}

/// The setting that remembers the Locked folder note was dismissed ("1").
pub const LOCKED_HINT_KEY: &str = "starsheets_home_photos_hint_locked";
/// The one-time note shown above the pictures in Photo Mode.
pub const LOCKED_HINT: &str = "Hide private pictures: right-click a picture and choose Move to Locked folder. Find them under Locked on the left.";

/// What the flat grid's layout was built for: width, the list's number, the shapes' number.
type FlatKey = (u32, u64, u64);
/// The flat grid's layout: each picture's ratio, the rows, each row's top, the height.
type FlatLayout = (Vec<f32>, Vec<justify::Row>, Vec<f32>, f32);

/// A switch that starts on.
pub(super) struct StartsOn(pub bool);

impl Default for StartsOn {
    fn default() -> StartsOn {
        StartsOn(true)
    }
}

/// When something was last done (egui seconds); starts long ago, so the first time is due at once.
pub(super) struct LongAgo(pub f64);

impl Default for LongAgo {
    fn default() -> LongAgo {
        LongAgo(-1e9)
    }
}

/// How many grid pictures become textures in one frame.
struct UploadsPerFrame(usize);

impl Default for UploadsPerFrame {
    fn default() -> UploadsPerFrame {
        UploadsPerFrame(stats::UPLOADS_PER_FRAME)
    }
}

#[derive(Default)]
pub(super) struct PhotoMode {
    /// The switch: show folders as photos.
    pub on: bool,
    /// The view the search text was typed in: leaving it clears the search (review #11).
    pub search_tab: albums::Tab,
    /// The shared viewer opened from Drive, independently of the photo library.
    pub drive_viewer: bool,
    /// "Copy to my files" is offered: the pictures here are others' (Home says so each frame).
    pub copy_offer: bool,
    /// What is shown here is others': "Move to bin" asks first, and offers it on the shared pages (card 586).
    pub bin_asks: bool,
    /// Files of others I may only look at, from Home's list.
    pub view_files: std::collections::HashSet<String>,
    booted: bool,
    /// The one-time "how to hide pictures" note: Got it was pressed (a setting, kept).
    hint_dismissed: bool,
    /// The note was drawn this frame (for the test hook).
    hint_shown: bool,
    /// The folder listed, and whether with its subfolders.
    pub folder: Option<String>,
    /// What the subfolders of the (empty) folder hold, for the empty state's offers.
    below: empty::Below,
    /// Card 261: the account's own space and the folders it picked for Photos ("Only these
    /// folders"). None = no pick: Photos may read anywhere in its space.
    pub picks: Option<(String, Vec<String>)>,
    /// With its subfolders: on, like the Library (`Shell::default`'s scope).
    pub sub: StartsOn,
    pub newest_first: StartsOn,
    pub pics: PicList,
    /// A copy just made in the editor: the viewer opens it as soon as the listing has it.
    pub open_when_listed: Option<String>,
    pub enabled: Option<bool>,
    pub can_enable: bool,
    pub can_disable: bool,
    /// I may add files to the open folder (card 292: a folder shared as "Can view" offers no Upload).
    pub can_add: StartsOn,
    pub loading: bool,
    pub error: Option<String>,
    /// A refused change whose reason is temporary: what Retry sends again (card 257).
    pub people_retry: Option<(String, Json, &'static str)>,
    /// The last listing's own failure, taken back from `error` by the next one that works.
    list_error: Option<String>,
    pub waiting: u64,
    /// The server is still looking through a shared drive opened for the first time (card 585):
    /// "No photos yet" is not known, so the loading tiles stay up.
    pub reading: bool,
    /// The server's note after it repaired the photo index from a copy (card 196).
    pub repaired: Option<String>,
    /// Until this time the open folder is listed again every RELIST seconds: a copy pasted in
    /// reaches the server's Photos index a moment after the copy itself (Ctrl+V showed nothing).
    pub relist_until: f64,
    listed_at: LongAgo,
    list_request: u64,
    /// The change stamp of the whole-library list on screen (card 312), and a stamp poll in flight.
    list_gen: Option<String>,
    /// Card 312 P3: All photos by months.
    pub(in crate::home) months: months::Months,
    poll_out: bool,
    inbox: Arc<Mutex<Vec<Got>>>,
    /// Responses for the current Photos library; replaced when its root changes.
    library_inbox: Arc<Mutex<Vec<Got>>>,
    pub tex: Textures,
    asking: HashSet<Key>,
    /// Picture requests: queued, sent when a slot is free (card 312 S2).
    disp: std::rc::Rc<dispatch::Dispatch>,
    /// Decoded grid pictures waiting for their texture upload, at most `uploads_per_frame` a frame.
    ready: std::collections::VecDeque<(Key, egui::ColorImage, f64)>,
    /// Grid tiles drawn this frame / last frame (the ones on screen upload first).
    drawn_now: HashSet<Key>,
    drawn_prev: HashSet<Key>,
    /// Card 312 P3.2: colour tiles (ThumbHash textures) and what each tile drawn this frame showed.
    hashtiles: hashtile::HashTiles,
    looks: HashMap<String, (hashtile::Look, Rect)>,
    /// The last whole frame's `looks` (the browser hook may read between `logic` and the grid).
    looks_shown: HashMap<String, (hashtile::Look, Rect)>,
    /// When each picture was last asked for (the upload queue drops pictures nobody wants).
    last_wanted: HashMap<Key, f64>,
    uploads_per_frame: UploadsPerFrame,
    retry_at: HashMap<Key, f64>,
    /// The real width / height of pictures whose thumbnail has loaded and differs from the
    /// listing's (turned by EXIF or by an edit): the grid lays out with it.
    ratios: HashMap<String, f32>,
    /// Bumped whenever `ratios` changes (card 191: the flat grid's layout is kept until then).
    ratios_gen: u64,
    /// The flat grid's layout and what it was built for (card 191: it was rebuilt for every
    /// picture every frame).
    flat: Option<(FlatKey, std::rc::Rc<FlatLayout>)>,
    /// How many times the flat layout was built (test hook: an idle frame adds none).
    pub flat_builds: u64,
    /// Rotations asked for and not yet answered, and the ones that worked (one Undo for all).
    turning: (usize, Vec<super::undo::Step>),
    /// The number of that turn (pick.rs `begins`), and the last number given out.
    turn: u64,
    acts: u64,
    failed: HashSet<Key>,
    pub frame: u64,
    pub viewer: Option<Viewer>,
    /// "Show in folder": the picture to select once its folder is listed.
    pub reveal: Option<String>,
    /// The viewer's Info panel "People": the picture asked about, and the server's answer
    /// (`GET api/photos/faces/ID`; Null while asking or when it failed).
    pub info_faces: Option<(String, Json)>,
    /// The viewer's Info panel details (EXIF, typed fields, keywords): the picture and the answer
    /// (Null while asking).
    pub info_detail: Option<(String, Json)>,
    /// The Info panel field being typed in: (field, text).
    pub info_edit: Option<(String, starbase_design::half_written::Draft)>,
    /// How many pictures were asked of the server (the test hook: one open = one request).
    pub image_requests: u64,
    /// Test-hook counters (card 312): uploads per frame, request gaps.
    pub stats: stats::Stats,
    /// Test hook: the last drawn height of each picture tile by index (card 181 spec row 9: rows ~180 px at 1280).
    tile_heights: std::collections::BTreeMap<usize, f32>,
    /// The photo editor, over the viewer (photo_edit.rs).
    pub editor: Option<super::photo_edit::Editor>,
    /// Albums and Places beside the grid (albums.rs).
    pub alb: albums::Albums,
    /// The Shared with me page (sharedpage.rs).
    pub(super) shared: sharedpage::Shared,
    /// Places as a world map (map.rs).
    pub(super) map: map::PlacesMap,
    /// The Duplicates tab (dups.rs).
    pub dups: dups::Dups,
    /// Selecting, the right-click menu, Add to album (pick.rs).
    pub pick: pick::Pick,
    /// The Locked tab (locked.rs).
    pub lk: locked::Locked,
    /// The library's day headings and date slider (timeline.rs).
    pub dated: timeline::Dated,
    /// The folder filter in the library's title row, filled by the shell each frame (None: not shown).
    pub folder_chip: Option<FolderChip>,
    /// The folder tree (shared tree, card tree PR 3): rows, open folders, Find, focus.
    pub ftree: crate::foldertree::Tree,
    /// Pictures directly in each folder, from the last whole-library listing (None: not yet).
    pub counts: Option<std::collections::BTreeMap<String, u64>>,
    /// The side-menu counts of folders shared with me (card 292): their rows only, never All photos.
    pub shared_counts: std::collections::BTreeMap<String, u64>,
    /// The same for the shared drives I'm in (card 585). None: not known yet, so no number, never 0.
    pub drive_counts: Option<std::collections::BTreeMap<String, u64>>,
    /// The counts request is out (or answered): ask once, not every listing.
    counts_asked: bool,
    /// The count line the folder header drew this frame (the grid bar then leaves its own out).
    pub header_count: Option<String>,
    /// The header had no room for Slideshow last frame: it is the ⋮ menu's last row instead
    /// (card 170 mockup frame 06).
    pub slideshow_in_menu: bool,
    /// The last `api/photos/background` answer and when it was asked (egui seconds; negative: never).
    pub bg: Json,
    pub bg_asked: LongAgo,
    /// The count the grid bar drew this frame (test hook: the count must show once).
    bar_count: Option<String>,
    /// The tree's switch side, remembered (None: not read from the settings yet).
    pub tree_side: Option<crate::foldertree::Scope>,
    /// Upload from this device (upload.rs).
    pub up: upload::Uploads,
    /// Photo Mode's room: dark look, set of pictures, type filter, search (shell.rs).
    pub shell: shell::Shell,
    /// What the Drive around Photos is asked to do (stars, the bin, Details).
    pub out: Vec<Out>,
    /// The folder's empty-space right-click menu is open (test hook).
    bg_open: bool,
    /// Last frame the grid took keys (nothing focused, no viewer or dialog): test hook.
    keys_free: bool,
    /// The keys in the order pressed (grid_keys.rs).
    grid_keys: grid_keys::GridKeys,
    /// The grid's ⋮ menu (View options, Slideshow) is open (card 127).
    pub(super) more_open: bool,
    /// The search suggestions under "Search photos" are showing (card 127 step 5).
    pub(super) suggest_open: bool,
    /// Ctrl/⌘-V presses the grid acted on (test hook: tells a lost key from a lost paste).
    paste_keys: u32,
    /// The folder menu's Paste has something to take (Starbase's own Copy, or an https page that may
    /// read the computer's clipboard); set by the Drive around Photos every frame. Greyed otherwise.
    pub can_paste: bool,
}

/// True when the search text should be cleared: the user moved to another view (Places,
/// People, ...) since typing it, so it must not silently filter that view (review #11, #12).
pub(super) fn search_left(typed_in: albums::Tab, now: albums::Tab, query: &str) -> bool {
    typed_in != now && !query.trim().is_empty()
}

impl PhotoMode {
    pub fn open_from_drive(&mut self, pictures: Vec<Pic>, index: usize) {
        self.drive_viewer = true;
        self.viewer = Some(Viewer::new(index, pictures.len()));
        self.pics = pictures.into();
        self.info_detail = None;
        self.info_edit = None;
        self.info_faces = None;
    }

    pub fn finish_drive_viewer(&mut self) {
        self.drive_viewer = false;
        self.pics.clear();
        self.failed.clear();
        self.retry_at.clear();
    }

    pub fn boot(&mut self, store: &Backend) {
        if !self.booted {
            self.booted = true;
            self.on = store.setting("starsheets_home_photos") == Some("1".into());
            self.newest_first.0 = store.setting("starsheets_home_photos_order") != Some("old".into());
            self.hint_dismissed = store.setting(LOCKED_HINT_KEY).as_deref() == Some("1");
        }
    }

    /// Reads the order again after the account's changed (signed in, another computer's choice,
    /// Reset, Undo; card 142 slice 6a) and lists the open folder again in it. Photo mode itself
    /// (`starsheets_home_photos`) stays this tab's: it is where the tab is, not a choice.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn reread(&mut self, ctx: &egui::Context, store: &Backend) {
        if !self.booted {
            return;
        }
        let newest = store.setting("starsheets_home_photos_order") != Some("old".into());
        if newest != self.newest_first.0 {
            self.newest_first.0 = newest;
            if let Some(f) = self.folder.clone() {
                self.list(ctx, store, &f);
            }
        }
    }

    /// "Got it" on the Locked folder note: never shown again for this person.
    pub fn dismiss_locked_hint(&mut self, store: &Backend) {
        self.hint_dismissed = true;
        store.set_setting(LOCKED_HINT_KEY, "1");
    }

    /// Drive's "Locked" entry: Photo Mode on, at the Locked tab (which asks for the password).
    pub(in crate::home) fn open_locked(&mut self, store: &Backend) {
        self.boot(store);
        self.set_on(store, true);
        self.go(albums::Tab::Locked);
    }

    /// The one-time note above the grid on how to hide pictures and where to find them.
    fn locked_hint_ui(&mut self, ui: &mut Ui, store: &Backend) {
        if self.hint_dismissed {
            return;
        }
        self.hint_shown = true;
        ui.add_space(house::S);
        let card = house::card_frame().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(img) = crate::icons::icon("lock") {
                    ui.add(img.fit_to_exact_size(vec2(18.0, 18.0)));
                }
                ui.label(RichText::new(LOCKED_HINT).size(house::BODY).color(theme::text()));
                let ok = ui.add(house::link("Got it"));
                crate::house::target(ui.ctx(), "photos:hint-locked:ok", ok.rect);
                if ok.clicked() {
                    self.dismiss_locked_hint(store);
                }
            });
        });
        crate::house::target(ui.ctx(), "photos:hint-locked", card.response.rect);
    }

    pub fn set_on(&mut self, store: &Backend, on: bool) {
        self.on = on;
        store.set_setting("starsheets_home_photos", if on { "1" } else { "0" });
        if !on {
            self.reset_folder();
        }
    }

    fn push(inbox: &Arc<Mutex<Vec<Got>>>, ctx: &egui::Context, g: Got) {
        inbox.lock().unwrap_or_else(|e| e.into_inner()).push(g);
        ctx.request_repaint();
    }

    /// Back to the Library (every picture, no folder): how Photos opens. Only the web app switcher opens
    /// Photos (card 214 removed Drive's Photos mode button), so desktop builds call it from tests only.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(in crate::home) fn open_library(&mut self) {
        self.shell.scope = shell::Scope::All;
        self.sub.0 = true;
        self.reset_folder();
    }

    pub(super) fn reset_folder(&mut self) {
        self.list_gen = None;
        // Opened again: every month here is asked again and may bring back what was restored meanwhile.
        self.months.fresh = true;
        self.folder = None;
        self.below = empty::Below::default();
        self.list_request += 1;
        self.pics.clear();
        self.shell.full.clear();
        self.clear_selection();
        self.enabled = None;
        self.loading = false;
        self.waiting = 0;
        self.reading = false;
        self.error = None;
        self.list_error = None;
        self.shared.incomplete = false;
        self.viewer = None;
        self.editor = None;
        self.retry_at.clear();
        self.failed.clear();
        // Pictures of the old folder still waiting for an upload or a free slot are forgotten.
        for k in self.disp.clear().into_iter().chain(self.ready.drain(..).map(|r| r.0)) {
            self.asking.remove(&k);
        }
    }

    pub(super) fn reset_library(&mut self) {
        self.library_inbox = Arc::default();
        let tab = self.alb.tab;
        self.alb = Default::default();
        self.alb.tab = tab;
        self.shared = Default::default();
        self.map = Default::default();
        self.dups.reset();
        self.pick = Default::default();
        self.info_faces = None;
        self.reset_folder();
        self.asking.retain(|(id, _)| !id.starts_with("face/"));
        let total = &mut self.tex.total;
        self.tex.map.retain(|(id, _), (_, bytes, _)| {
            if id.starts_with("face/") {
                *total -= *bytes;
                false
            } else {
                true
            }
        });
    }

    pub(super) fn in_library(&self) -> bool {
        !self.drive_viewer
    }

    /// Whether the open listing is the whole library with a change stamp: then "still preparing"
    /// asks only for the stamp (card 312), not the whole library every few seconds.
    fn polls_instead(&self, _folder: &str) -> bool {
        self.list_gen.is_some() && self.shell.scope == shell::Scope::All && self.alb.tab != albums::Tab::Favourites
    }

    /// The cheap question: the library's change stamp and the preparing number (a few bytes).
    fn poll(&mut self, ctx: &egui::Context, store: &Backend, now: f64) {
        self.listed_at.0 = now;
        if self.poll_out {
            return;
        }
        self.poll_out = true;
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            "api/photos?counts=1",
            None,
            Box::new(move |a| match a {
                Ok((200, b)) => Self::push(&inbox, &ctx2, Got::Polled(serde_json::from_slice(&b).unwrap_or_default())),
                // Unanswered: ask again next time, and list in full if the stamp can't be read.
                _ => Self::push(&inbox, &ctx2, Got::Polled(Json::Null)),
            }),
        );
    }

    /// Asks for the numbers of the side menu and the heads, not for any list.
    pub(super) fn recount(&mut self, ctx: &egui::Context, store: &Backend) {
        self.counts_asked = true;
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Get,
            "api/photos?counts=1",
            None,
            Box::new(move |a| {
                if let Ok((200, b)) = a {
                    Self::push(&inbox, &ctx2, Got::Counted(serde_json::from_slice(&b).unwrap_or_default()));
                }
            }),
        );
    }

    /// Asks for the listing of `folder`.
    pub fn list(&mut self, ctx: &egui::Context, store: &Backend, folder: &str) {
        self.listed_at.0 = ctx.input(|i| i.time);
        self.loading = true;
        self.list_request += 1;
        // Card 312 P3: the library's own timeline asks its months first, each month as it comes into view.
        if self.by_months() {
            self.list_months(ctx, store, self.list_request);
            return;
        }
        if self.months.on {
            self.months = months::Months { version: self.months.version + 1, ..Default::default() };
        }
        let order = if self.newest_first.0 { "&desc=1" } else { "" };
        // Card 312 P3.4: the Favourites tab asks the server for the pictures I starred, not the whole library.
        let fav = if self.alb.tab == albums::Tab::Favourites { "&fav=1" } else { "" };
        let page = self.shared_page();
        let url = if let Some(p) = page {
            self.page_url(store, p, order).unwrap_or_default()
        } else if self.shell.scope == shell::Scope::All || self.alb.tab == albums::Tab::Favourites {
            format!("api/photos?all=1&sort=taken{order}{fav}")
        } else {
            format!("api/photos?folder={}&sort=taken{order}{}", enc(folder), if self.sub.0 { "&sub=1" } else { "" })
        };
        // The tree shows counts on every row: when this listing is not the whole library, ask for it once.
        if self.counts.is_none() && !self.counts_asked && url != format!("api/photos?all=1&sort=taken{order}") {
            self.recount(ctx, store);
        }
        // The Shared drives page's overview has no pictures of its own.
        if url.is_empty() {
            (self.loading, self.enabled) = (false, Some(true));
            return;
        }
        let (inbox, ctx2, request) = (self.inbox.clone(), ctx.clone(), self.list_request);
        // Card 261: with a Photos pick, the server refuses the rest of the own space (by design),
        // so a folder above the picked ones asks for each picked folder below it and merges them.
        let only = (page.is_none() && self.shell.scope != shell::Scope::All && self.alb.tab != albums::Tab::Favourites)
            .then(|| picked_below(folder, self.picks.as_ref()))
            .flatten();
        if let Some(folders) = only {
            self.list_picked(ctx, store, request, folders, order);
            return;
        }
        store.call(
            ctx,
            Method::Get,
            &url,
            None,
            Box::new(move |a| {
                let result = match a {
                    Ok((200, b)) => Ok(serde_json::from_slice(&b).unwrap_or_default()),
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        Err(crate::home::photos::said(&v, s))
                    }
                    Err(e) => Err(e),
                };
                Self::push(&inbox, &ctx2, Got::Listed(request, result));
            }),
        );
    }

    /// Lists the picked folders below a folder the pick doesn't cover, as one listing (card 261).
    /// A folder that can't be read counts as empty: the own library never shows "no access".
    fn list_picked(&mut self, ctx: &egui::Context, store: &Backend, request: u64, folders: Vec<String>, order: &str) {
        if folders.is_empty() {
            let empty = serde_json::json!({"photos": [], "enabled": true});
            Self::push(&self.inbox, ctx, Got::Listed(request, Ok(empty)));
            return;
        }
        let parts: Arc<Mutex<Vec<Option<Json>>>> = Arc::new(Mutex::new(vec![None; folders.len()]));
        let (newest_first, n) = (self.newest_first.0, folders.len());
        for (i, f) in folders.iter().enumerate() {
            let (inbox, ctx2, parts) = (self.inbox.clone(), ctx.clone(), parts.clone());
            store.call(
                ctx,
                Method::Get,
                &format!("api/photos?folder={}&sort=taken{order}&sub=1", enc(f)),
                None,
                Box::new(move |a| {
                    let v = match a {
                        Ok((200, b)) => serde_json::from_slice(&b).unwrap_or_default(),
                        _ => serde_json::json!({"photos": []}),
                    };
                    let mut parts = parts.lock().unwrap_or_else(|e| e.into_inner());
                    parts[i] = Some(v);
                    if parts.iter().filter(|p| p.is_some()).count() == n {
                        let all: Vec<Json> = parts.iter_mut().filter_map(Option::take).collect();
                        Self::push(&inbox, &ctx2, Got::Listed(request, Ok(merge_listings(all, newest_first))));
                    }
                }),
            );
        }
    }

    /// Turns Photos on (or off) for `folder` on the server.
    pub fn switch(&mut self, ctx: &egui::Context, store: &Backend, folder: &str, on: bool) {
        let url = format!("api/photos/{}?folder={}", if on { "enable" } else { "disable" }, enc(folder));
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        store.call(
            ctx,
            Method::Post,
            &url,
            None,
            Box::new(move |a| {
                let g = match a {
                    Ok((200, _)) => Got::Switched,
                    Ok((s, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        Got::Error(crate::home::photos::said(&v, s))
                    }
                    Err(e) => Got::Error(e),
                };
                Self::push(&inbox, &ctx2, g);
            }),
        );
    }

    fn take_list(&mut self, v: &Json) {
        self.loading = false;
        self.enabled = v["enabled"].as_bool();
        self.can_enable = v["can_enable"].as_bool().unwrap_or(false);
        self.can_disable = v["can_disable"].as_bool().unwrap_or(false);
        self.can_add.0 = v["role"].as_str().is_none_or(|r| starbase_design::Role::parse(r).is_some_and(|x| x.can_edit()));
        self.waiting = v["waiting"].as_u64().unwrap_or(0);
        self.reading = v["reading"].as_bool().unwrap_or(false);
        self.list_gen = v["gen"].as_str().map(str::to_string);
        self.repaired = v["repaired"].as_str().map(str::to_string);
        if self.shell.scope == shell::Scope::All && self.alb.tab == albums::Tab::Photos {
            self.counts = Some(folder_counts(v));
            self.shared_counts = shared_folder_counts(v);
            self.drive_counts = drive_folder_counts(v);
        }
        let pics = Self::parse_pics(v);
        // The whole library (same test as `list`): the side menu's Favourites count comes from it.
        // Never from a shared page: what is shared isn't mine (card 586).
        if self.shared_page().is_none() && (self.shell.scope == shell::Scope::All || self.alb.tab == albums::Tab::Favourites) {
            self.alb.take_library(pics.clone(), self.newest_first.0);
        }
        let pics = self.take_shared_list(v, pics);
        self.set_pics(pics);
    }

    /// The side menu's numbers from `api/photos?counts=1`: folders (shared ones kept apart: All photos never
    /// counts them) and the Favourites count.
    fn take_counts(&mut self, v: &Json) {
        self.shared_counts = shared_folder_counts(v);
        self.drive_counts = drive_folder_counts(v);
        let own = v["folders"].as_object().into_iter().flatten().filter(|(f, _)| !self.shared_counts.contains_key(*f));
        self.counts = Some(own.map(|(f, n)| (f.clone(), n.as_u64().unwrap_or(0))).collect());
        self.alb.fav_hint = v["favourites"].as_u64();
    }

    /// The tree switch's side (Include subfolders until changed; remembered per app).
    pub(super) fn tree_scope(&mut self, store: &Backend) -> crate::foldertree::Scope {
        *self.tree_side.get_or_insert_with(|| super::viewopts::load_tree_scope(store, "tree_scope_photos", crate::foldertree::Scope::WithSubfolders))
    }

    pub(super) fn set_tree_scope(&mut self, store: &Backend, side: crate::foldertree::Scope) {
        self.tree_side = Some(side);
        super::viewopts::save_tree_scope(store, "tree_scope_photos", side);
    }

    fn parse_pics(v: &Json) -> Vec<Pic> {
        let s = |x: &Json, k: &str| x[k].as_str().unwrap_or("").to_string();
        v["photos"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| Pic {
                id: s(p, "id"),
                name: s(p, "name"),
                folder: s(p, "folder"),
                v: p["v"].as_str().map(str::to_string),
                state: s(p, "state"),
                taken: p["taken"].as_str().map(str::to_string),
                modified: p["modified"].as_i64().unwrap_or(0),
                width: p["width"].as_u64().unwrap_or(0) as u32,
                height: p["height"].as_u64().unwrap_or(0) as u32,
                starred: p["starred"].as_bool().unwrap_or(false),
                size: p["size"].as_u64().unwrap_or(0),
                camera: p["camera"].as_str().map(str::to_string),
                gps: p["gps"]["lat"].as_f64().zip(p["gps"]["lon"].as_f64()),
                place: p["gps"]["place"].as_str().map(str::to_string),
                media: s(p, "media"),
                duration: p["duration"].as_f64(),
                stack: p["stack"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| StackFile {
                        id: s(f, "id"),
                        name: s(f, "name"),
                        v: f["v"].as_str().map(str::to_string),
                        size: f["size"].as_u64().unwrap_or(0),
                    })
                    .collect(),
                labels: words(&p["labels"]),
                ai: words(&p["ai"]),
                th: p["th"].as_str().map(str::to_string),
                album: p["album"].as_str().map(str::to_string),
                ask: p["ask"].as_str().map(str::to_string),
                view_only: p["role"].as_str().is_some_and(|r| !starbase_design::Role::parse(r).is_some_and(|r| r.can_edit())),
            })
            .collect()
    }

    /// The picture with id `id` in the full list and the shown one (search hits change with its
    /// labels or AI tags), changed by `f`; the search runs again.
    pub(super) fn edit_pic(&mut self, id: &str, f: impl Fn(&mut Pic)) {
        for p in self.shell.full.iter_mut().chain(self.pics.iter_mut()).filter(|p| p.id == id) {
            f(p);
        }
        self.refilter();
    }

    /// Shows the new star state at once (the listing isn't fetched again for it).
    pub(super) fn set_starred(&mut self, ids: &[String], on: bool) {
        for p in self.pics.iter_mut().chain(self.shell.full.iter_mut()).filter(|p| ids.contains(&p.id)) {
            p.starred = on;
        }
        self.alb.starred(ids, on);
    }

    fn set_pics(&mut self, pics: Vec<Pic>) {
        self.tile_heights.clear();
        // A picture read since: its thumbnail may be asked for again (it was "not yet").
        for p in &pics {
            if p.v.is_some() {
                self.retry_at.remove(&(p.id.clone(), SMALL));
            }
        }
        self.shell.full = pics;
        self.refilter();
        self.show_listed_copy();
    }

    /// Moves the viewer to the copy made in the editor, once the listing has it.
    pub(super) fn show_listed_copy(&mut self) {
        let Some(id) = self.open_when_listed.as_deref() else { return };
        if let Some(i) = self.pics.iter().position(|p| p.id == id) {
            self.open_when_listed = None;
            self.viewer = Some(Viewer::unasked(i, self.pics.len()));
        }
    }

    /// The server had no picture `id` at `size` to give.
    #[cfg(test)]
    pub(super) fn image_failed(&mut self, id: &str, size: u32) {
        self.failed.insert((id.to_string(), size));
    }

    /// Undo of action `serial` is asked for while a picture is open: by Ctrl+Z there (`turn`: what the viewer said with
    /// it), or by the button beside a message (None). In the editor it is not about the picture behind it.
    pub(super) fn undo_asked(&mut self, serial: u64, turn: Option<u64>) {
        if let Some(v) = self.viewer.as_mut().filter(|_| self.editor.is_none()) {
            v.undo_asked(serial, turn.unwrap_or(v.turn));
        }
    }

    /// The server has undone action `serial`: `pics` are back.
    pub(super) fn undone(&mut self, serial: u64, pics: &[String]) {
        if let Some(v) = &mut self.viewer {
            v.undone(serial, pics);
        }
    }

    /// Something of picture `i` can be shown at once: a preview of any size.
    pub(super) fn has_picture(&self, i: usize) -> bool {
        self.pics.get(i).is_some_and(|p| [SMALL, LARGE, SCREEN, ORIGINAL].iter().any(|s| self.tex.has(&(p.id.clone(), *s))))
    }

    /// No picture will come for picture `i` (or for its stacked file `raw`): the server can't draw it, or gave none.
    pub(super) fn no_picture(&self, i: usize, raw: Option<&str>) -> bool {
        let gave_none = |id: &str| self.failed.contains(&(id.to_string(), LARGE));
        match raw {
            Some(id) => gave_none(id),
            None => self.pics.get(i).is_some_and(|p| matches!(p.state.as_str(), "failed" | "unsupported") || gave_none(&p.id)),
        }
    }

    /// Whether the grid had the keyboard last frame (no viewer, dialog or text box in the way).
    pub(super) fn keys_free(&self) -> bool {
        self.keys_free
    }

    /// Each frame: answers, and the listing again while pictures are still being read.
    pub fn logic(&mut self, ctx: &egui::Context, store: &Backend, folder: Option<String>) {
        self.frame += 1;
        self.upload_pump(ctx, store, folder.as_deref(), ctx.input(|i| i.time));
        let now = ctx.input(|i| i.time);
        // Settings runs "Scan for new photos now" (scan.rs) and flags it here when it finishes.
        if ctx.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(scan::SCAN_DONE))).unwrap_or(false) {
            // "Scan now" finished: new pictures and faces show without a reload.
            self.alb.ppl.asked = false;
            if let Some(f) = self.folder.clone() {
                self.list(ctx, store, &f);
            }
        }
        let mut got = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()));
        got.append(&mut self.library_inbox.lock().unwrap_or_else(|e| e.into_inner()));
        self.stats.begin(self.disp.inflight(), self.disp.limit(), self.disp.queued());
        self.stats.add_gaps(self.disp.take_gaps());
        self.image_requests = self.disp.sent();
        // Requests not sent yet are asked for again by this frame's drawing (the ones still on
        // screen); the ones for pictures scrolled past are gone.
        for k in self.disp.clear() {
            self.asking.remove(&k);
        }
        self.map.fine.begin(now);
        self.drawn_prev = std::mem::take(&mut self.drawn_now);
        self.hashtiles.begin();
        self.looks_shown = std::mem::take(&mut self.looks);
        for g in got {
            let g = match g {
                Got::PeopleRead(sent, _) if self.alb.ppl.instant.is_stale(sent) => continue,
                Got::PeopleRead(_, inner) => *inner,
                g => g,
            };
            match g {
                Got::Background(v) => self.bg = v,
                Got::PeopleRead(..) => {} // unwrapped above
                Got::PersonAgain(key, poll, r) => self.take_person_again(&key, poll, r),
                Got::Cards(albums::Tab::People, _) if self.alb.ppl.instant.busy() => {}
                Got::Cards(t, v) => {
                    self.alb.take_cards(t, &v);
                    if t == albums::Tab::Albums {
                        self.open_linked(ctx, store);
                    }
                }
                Got::Shared(r) => self.take_shared(r),
                Got::Map(v) => self.map.take(&v),
                Got::MapState(v) => self.map.take_fine(v, now),
                Got::MapNames(k, b) => self.map.fine.take_names(ctx, &k, &b, now),
                Got::MapOld(k) => self.map.fine.replaced(ctx, k, now),
                Got::Image(k, img) if k.0.starts_with("map/") => self.map.fine.image(&k, img, now),
                Got::NotYet(k) if k.0.starts_with("map/") => self.map.fine.not_yet(ctx, k, now),
                Got::FacePage(p, g, n, v) => self.take_face_page(&p, g, n, v.as_ref()),
                Got::PersonPics(id, v) => {
                    let ids = Self::parse_pics(&v).into_iter().map(|p| p.id).collect();
                    self.shell.people_files.insert(id, ids);
                    self.refilter();
                }
                Got::DescribeState(v) => self.shell.describe_on = v["describe"]["usable"].as_bool() == Some(true),
                Got::Described(q, v) => {
                    self.shell.take_described(&q, &v);
                    self.refilter();
                }
                Got::Opened(albums::Tab::People, ..) if self.alb.ppl.instant.busy() => {}
                Got::Opened(t, key, v) => self.take_opened(t, &key, &v),
                Got::AlbumMembers(opening, v) => self.alb.share.take_members(opening, &v),
                Got::AlbumUsers(opening, v) => self.alb.share.take_users(opening, &v),
                Got::AlbumShareFailed(opening, e) => {
                    if !self.alb.share.failed(opening, &e) {
                        self.error = Some(e);
                    }
                }
                Got::AlbumShared(opening, v) => {
                    if let Some(words) = self.alb.share.saved(ctx, opening, &v) {
                        self.say_long(ctx, words, None);
                    }
                    self.alb.changed(ctx, store, &self.library_inbox);
                }
                Got::ShareNew(v) => self.share_new(ctx, store, &v),
                Got::Dups(f, v) => self.dups.take(&f, &v),
                Got::Looks(f, v) => self.dups.look.take(&f, &v),
                Got::LookKeepAll(key, on, status, v) => self.dups.look.keep_all_done(&key, on, status, &v, now),
                Got::ListFailed(tab, e) => self.dups.failed_to_load(tab, e),
                Got::DupPreview(k, sig, v) => self.dups.take_preview(&k, &sig, &v),
                Got::DupKept(keep, v) => self.dup_kept(ctx, store, keep, v),
                Got::DupUndone(v) => self.dup_undone(ctx, store, v),
                Got::DupsKeptMany(v) => self.dups_kept_many(ctx, store, v),
                Got::Changed => self.alb.changed(ctx, store, &self.library_inbox),
                Got::PersonIs(id) => self.people_settled(ctx, store, None, id, None),
                Got::OthersLeft(id, n) => {
                    self.people_settled(ctx, store, None, id, None);
                    self.others_left(ctx, n);
                }
                Got::PeopleFailed(m, r) => self.people_settled(ctx, store, Some(m), None, r),
                Got::Fixed(press, a) => self.fix_answered(ctx, store, press, a),
                Got::FixUndone(press, r) => self.fix_undone(ctx, store, press, r),
                Got::SameRefused(face, e, changed) => {
                    self.alb.ppl.answer_refused(face);
                    if changed {
                        self.people_changed(ctx, store, None);
                    }
                    self.error = Some(e);
                }
                Got::SheetOpened(n, r) => self.sheet_opened(ctx, store, n, r),
                Got::SheetSaved(n, name, r) => self.sheet_saved(ctx, store, n, name, r),
                Got::SheetUndone(n, r) => self.sheet_undone(ctx, store, n, r),
                Got::Alike(id, v) => self.take_alike(&id, &v),
                Got::Merged(v, words, name) => self.merged(ctx, store, &v, words, name),
                Got::Unmerged(words) => self.unmerged(ctx, store, &words),
                Got::AddEnded(act, gone, inner) => match *inner {
                    Got::Added(c, n, there, ids, note) => self.added(ctx, store, act, c, n, there, ids, note),
                    other => {
                        if gone {
                            self.out.push(Out::Lost(act, "in the album"));
                        }
                        self.out.push(Out::Ended(act, String::new(), Vec::new()));
                        Self::push(&self.library_inbox, ctx, other);
                    }
                },
                Got::Added(..) => {}
                Got::Removed(act, label, r, gone) => {
                    if gone {
                        self.out.push(Out::Lost(act, "in the album"));
                    }
                    let (steps, then) = match r {
                        Ok(step) => (vec![step], Got::Changed),
                        Err(e) => (Vec::new(), Got::Error(e)),
                    };
                    self.out.push(Out::Ended(act, label, steps));
                    Self::push(&self.library_inbox, ctx, then);
                }
                Got::PickerMonths(v) => self.take_picker_months(ctx, store, &v),
                Got::PickerMonth(m, v) => self.take_picker_month(&m, &v),
                Got::PickerFailed(m, e) => self.picker_failed(ctx, m.as_deref(), e),
                Got::LockedState(v) => self.take_locked(ctx, &v),
                Got::Unlocked => self.unlocked(ctx, store),
                Got::Wrong(e) => {
                    self.lk.busy = false;
                    self.lk.error = Some(e);
                }
                Got::Moved(ids, into) => self.moved(ctx, store, &ids, into),
                Got::Rotated(id, left, r, gone) => {
                    if gone {
                        self.out.push(Out::Lost(self.turn, "at the pictures"));
                    }
                    self.rotated(ctx, id, left, r)
                }
                Got::InfoDetail(id, v) => {
                    if self.info_detail.as_ref().is_some_and(|f| f.0 == id) {
                        self.info_detail = Some((id, v));
                    }
                }
                Got::InfoSaved(id, r) => match r {
                    Ok((etag, info)) => {
                        let labels = words(&info["labels"]);
                        self.edit_pic(&id, |p| p.labels = labels.clone());
                        if let Some((_, d)) = self.info_detail.as_mut().filter(|f| f.0 == id) {
                            d["etag"] = serde_json::json!(etag);
                            d["info"] = info;
                        }
                    }
                    Err(e) => {
                        crate::house::toast(ctx, &e);
                        // Read again: someone else may have saved first.
                        if self.info_detail.as_ref().is_some_and(|f| f.0 == id) {
                            self.info_detail = None;
                        }
                    }
                },
                Got::AiTagDone(id, r) => {
                    if let Err(e) = r {
                        crate::house::toast(ctx, &e);
                    }
                    // Read again: a kept tag changed the picture's tags (and so the details' etag);
                    // after a failure this puts the row right.
                    self.refresh_info(ctx, store, &id);
                }
                Got::InPhoto(id, v) => {
                    if self.info_faces.as_ref().is_some_and(|f| f.0 == id) {
                        self.info_faces = Some((id, v));
                    }
                }
                Got::Nothing => {}
                Got::Read(id, bytes) => self.up.batch.read(id, bytes, None),
                Got::OsPaste(f, got) => {
                    if got.files.is_empty() {
                        self.out.push(Out::PasteOwn(f, got.status));
                    } else {
                        let n = got.files.len();
                        // A pasted picture has no date of its own (0): it never resumes.
                        for (name, bytes) in got.files {
                            self.upload_add(&f, name, bytes, 0);
                        }
                        self.say(ctx, if n == 1 { "Pasting 1 picture".into() } else { format!("Pasting {n} pictures") }, None);
                    }
                }
                Got::Uploaded(i, r) => self.upload_answer(i, r, now),
                Got::Listed(request, result) => {
                    if request == self.list_request && self.lists_pictures() {
                        match result {
                            Ok(v) => {
                                // A failed look that worked on the next try: its message goes.
                                if let Some(old) = self.list_error.take()
                                    && self.error.as_ref() == Some(&old)
                                {
                                    self.error = None;
                                }
                                self.take_list(&v);
                                self.look_below(ctx, store);
                            }
                            Err(e) => {
                                self.loading = false;
                                self.list_error = Some(e.clone());
                                self.error = Some(e);
                            }
                        }
                    }
                }
                Got::Months(request, result) => {
                    if request == self.list_request && self.alb.tab.folder_grid() {
                        match result {
                            Ok(v) => self.take_months(ctx, store, &v),
                            Err(e) => {
                                self.loading = false;
                                self.error = Some(e);
                            }
                        }
                    }
                }
                Got::Month(request, m, v) => {
                    self.take_month(request, m, v);
                }
                Got::MonthCounts(request, v) => {
                    if self.months.on && request == self.list_request {
                        self.take_counts(&v);
                    }
                }
                Got::SelectIds(request, q, v) => self.take_select_ids(request, q, v),
                Got::Polled(v) => {
                    self.poll_out = false;
                    // Something moved (a picture prepared, added, removed) or the work ended: list again.
                    let moved = v["gen"].as_str().map(str::to_string) != self.list_gen || v["waiting"].as_u64().unwrap_or(0) != self.waiting;
                    if moved
                        && !self.loading
                        && let Some(f) = self.folder.clone()
                    {
                        self.list(ctx, store, &f);
                    }
                }
                // Card 312 P3.4: the folder numbers and the Favourites count, without the whole list.
                Got::Counted(v) => self.take_counts(&v),
                Got::Below(f, n) => self.take_below(&f, n),
                Got::Switched => {
                    self.counts = None;
                    self.counts_asked = false;
                    if let Some(f) = self.folder.clone() {
                        self.list(ctx, store, &f);
                    }
                }
                Got::Image(k, img) => match img {
                    // Grid pictures wait for their upload (a few a frame); they stay "asked" until then.
                    Some(img) if k.1 == SMALL => self.ready.push_back((k, img, now)),
                    Some(img) => {
                        self.asking.remove(&k);
                        self.upload(ctx, k, img);
                    }
                    None => {
                        self.asking.remove(&k);
                        self.failed.insert(k);
                    }
                },
                Got::NotYet(k) => {
                    self.asking.remove(&k);
                    self.retry_at.insert(k, now + RETRY);
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(RETRY));
                }
                Got::Error(e) => {
                    self.loading = false;
                    self.error = Some(if e == FOREIGN { no_answer("That didn't work", &e) } else { e });
                }
            }
        }
        self.upload_ready(ctx, now);
        if !self.on {
            return;
        }
        // Another folder (or none): start again.
        if folder != self.folder {
            self.reset_folder();
            self.folder = folder.clone();
            if let Some(f) = &folder
                && self.lists_pictures()
            {
                self.list(ctx, store, f);
            }
        }
        if let Some(f) = &folder
            && !self.loading
            && self.enabled == Some(true)
            && self.lists_pictures()
            && wants_relist(self.waiting, now, self.relist_until, self.pics.iter().any(|p| p.state == "pending"))
            && now - self.listed_at.0 > RELIST
        {
            if self.polls_instead(f) {
                self.poll(ctx, store, now);
            } else {
                self.list(ctx, store, f);
            }
        }
        self.person_poll(ctx, store, now);
        // Card 312 P3: the Type filter or a chip needs every picture (the whole list); a typed search asks its own months.
        if self.months.on
            && !self.loading
            && (!self.by_months() || self.search_settled(ctx, now))
            && let Some(f) = self.folder.clone()
        {
            self.list(ctx, store, &f);
        }
        self.ask_select_ids(ctx, store);
        if self.viewer.is_some() {
            self.months_near_viewer(ctx, store);
        }
        // Favourites: a picture un-starred (and no picture open) leaves the grid.
        if self.shell.starred_only && self.viewer.is_none() && self.pics.iter().any(|p| !p.starred) {
            self.refilter();
        }
        if self.waiting > 0 || now < self.relist_until {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(RELIST));
        }
        self.locked_logic(ctx, store);
        // Drawing comes after this, so what was drawn last frame is still on screen: keep it
        // (else a picture bigger than the budget is freed and asked for again every frame).
        self.tex.evict(self.frame.saturating_sub(1), self.map.fine.bytes);
    }

    /// Asks for picture `i` at `size` if it isn't here or on its way (in the order called: the
    /// first calls of a frame are the ones on screen).
    pub fn want(&mut self, ctx: &egui::Context, store: &Backend, i: usize, size: u32) {
        let Some(p) = self.pics.get(i) else { return };
        if matches!(p.state.as_str(), "failed" | "unsupported") && size != ORIGINAL && !(p.is_video() && size == SMALL) {
            return;
        }
        let (id, v) = (p.id.clone(), p.v.clone());
        self.want_id(ctx, store, &id, v.as_deref(), size);
    }

    /// Whether picture `id` (outside the library: opened from Drive) is one the browser decodes
    /// itself because the server can't draw it ([`super::items::browser_drawn`]).
    fn browser_drawn(&self, id: &str) -> bool {
        !self.in_library() && self.pics.iter().any(|p| p.id == id && super::items::browser_drawn(&p.name))
    }

    /// The same for a picture by its id and content tag (an album's cover).
    pub fn want_id(&mut self, ctx: &egui::Context, store: &Backend, id: &str, v: Option<&str>, size: u32) {
        let k: Key = (id.to_string(), size);
        let now = ctx.input(|inp| inp.time);
        self.last_wanted.insert(k.clone(), now);
        if self.tex.has(&k) || self.asking.contains(&k) || self.failed.contains(&k) || self.retry_at.get(&k).is_some_and(|t| *t > now) {
            return;
        }
        if self.disp.queued() >= QUEUE_MAX {
            return;
        }
        let url = if let Some(t) = id.strip_prefix("tile/") {
            format!("api/photos/tiles/{t}.png")
        } else if id.starts_with("face/") {
            // People's sharp face pictures: "face/FACE/FILE".
            format!("api/photos/people/{id}?v={}", v.unwrap_or(""))
        } else if size == ORIGINAL && self.alb.pass.get(id).is_some_and(|p| !p.mine) {
            // Shared with me through an album: the album pass gives the screen size, not the file.
            format!("api/photos/thumb/{id}/{SCREEN}?v={}", v.unwrap_or(""))
        } else if size == ORIGINAL || self.browser_drawn(id) {
            // AVIF from Drive: the server has no copy of it, the browser decodes the file (at `size`).
            format!("api/files/{id}/raw")
        } else if !self.in_library() {
            format!("api/files/{id}/picture?v={}", v.unwrap_or(""))
        } else if size == SCREEN {
            // The best format this browser shows (JPEG XL), else JPEG; asked once it is known.
            let fmt = match best_format() {
                None => return ctx.request_repaint_after(std::time::Duration::from_millis(50)),
                Some(true) => "best",
                Some(false) => "jpeg",
            };
            format!("api/photos/thumb/{id}/{size}?v={}&fmt={fmt}", v.unwrap_or(""))
        } else {
            match v {
                Some(v) => format!("api/photos/thumb/{id}/{size}?v={v}"),
                None => format!("api/photos/thumb/{id}/{size}"),
            }
        };
        let url = if url.starts_with("api/photos/thumb/") {
            format!("{url}{}", self.album_pass(id, if url.contains('?') { '&' } else { '?' }))
        } else {
            url
        };
        self.asking.insert(k.clone());
        let max = ctx.input(|inp| inp.max_texture_side).min(8192) as u32;
        let max = if size != ORIGINAL && self.browser_drawn(id) { max.min(size) } else { max };
        let inbox = if id.starts_with("face/") { self.library_inbox.clone() } else { self.inbox.clone() };
        self.disp.push(dispatch::Req { k, url, max, inbox, ctx: ctx.clone() }, size != SMALL);
        self.disp.pump(&store.0);
        self.image_requests = self.disp.sent();
    }

    /// Makes `img` picture `k`'s texture.
    fn upload(&mut self, ctx: &egui::Context, k: Key, img: egui::ColorImage) {
        let t = ctx.load_texture(format!("photo-{}-{}", k.0, k.1), img, egui::TextureOptions::LINEAR);
        self.stats.uploaded(t.size()[0] * t.size()[1] * 4);
        self.tex.insert(k, t, self.frame);
    }

    /// Uploads at most `uploads_per_frame` waiting grid pictures: the ones that were on screen last
    /// frame first, then the rest in the order they arrived. One nobody has asked for in
    /// `UNWANTED_FOR` seconds and that is not on screen is dropped (its bytes are in the HTTP cache).
    fn upload_ready(&mut self, ctx: &egui::Context, now: f64) {
        if self.ready.is_empty() {
            return;
        }
        let (last, prev) = (&self.last_wanted, &self.drawn_prev);
        let mut dropped = Vec::new();
        self.ready.retain(|(k, _, arrived)| {
            let keep = prev.contains(k) || now - last.get(k).copied().unwrap_or(*arrived) <= UNWANTED_FOR;
            if !keep {
                dropped.push(k.clone());
            }
            keep
        });
        for k in dropped {
            self.asking.remove(&k);
        }
        let mut n = 0;
        let mut i = 0;
        while n < self.uploads_per_frame.0 && i < self.ready.len() {
            if self.drawn_prev.contains(&self.ready[i].0) {
                let Some((k, img, _)) = self.ready.remove(i) else { break };
                self.asking.remove(&k);
                self.upload(ctx, k, img);
                n += 1;
            } else {
                i += 1;
            }
        }
        while n < self.uploads_per_frame.0 {
            let Some((k, img, _)) = self.ready.pop_front() else { break };
            self.asking.remove(&k);
            self.upload(ctx, k, img);
            n += 1;
        }
        if !self.ready.is_empty() {
            ctx.request_repaint();
        }
        // Old "last asked" times are not needed once they are past the drop time.
        if self.last_wanted.len() > 4096 {
            self.last_wanted.retain(|_, t| now - *t <= 2.0 * UNWANTED_FOR);
        }
    }

    /// The test call `home:photos:set_limits`: uploads per frame and requests in flight.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn set_limits(&mut self, uploads: Option<usize>, at_once: Option<usize>) {
        if let Some(n) = uploads {
            self.uploads_per_frame.0 = n.max(1);
        }
        if let Some(n) = at_once {
            self.disp.set_limit(n);
        }
    }

    /// Asks which faces are in picture `id` (the viewer's Info panel), once per picture.
    pub(super) fn ask_faces_in(&mut self, ctx: &egui::Context, store: &Backend, id: &str) {
        if self.info_faces.as_ref().is_some_and(|f| f.0 == id) {
            return;
        }
        self.info_faces = Some((id.to_string(), Json::Null));
        let (inbox, ctx2, id2) = (self.library_inbox.clone(), ctx.clone(), id.to_string());
        store.call(
            ctx,
            Method::Get,
            &format!("api/photos/faces/{}{}", enc(id), self.album_pass(id, '?')),
            None,
            Box::new(move |a| {
                let v = match a {
                    Ok((200, b)) => serde_json::from_slice(&b).unwrap_or_else(|_| serde_json::json!({"people": [], "unnamed": 0})),
                    _ => serde_json::json!({"people": [], "unnamed": 0}),
                };
                Self::push(&inbox, &ctx2, Got::InPhoto(id2, v));
            }),
        );
    }

    /// `?album=OWNER/ID` (after `sep`) for a picture the server shows me only by that album
    /// (the server's album pass); nothing for the others.
    pub(super) fn album_pass(&self, id: &str, sep: char) -> String {
        self.alb.pass.get(id).map_or_else(String::new, |p| format!("{sep}album={}", enc(&p.album)))
    }

    /// Asks for picture `id`'s details for the Info panel, once per picture.
    pub(super) fn ask_info(&mut self, ctx: &egui::Context, store: &Backend, id: &str) {
        if self.info_detail.as_ref().is_some_and(|f| f.0 == id) {
            return;
        }
        self.info_detail = Some((id.to_string(), Json::Null));
        self.info_edit = None;
        self.refresh_info(ctx, store, id);
    }

    /// Reads picture `id`'s details again, keeping the ones shown until the answer comes.
    fn refresh_info(&mut self, ctx: &egui::Context, store: &Backend, id: &str) {
        if !self.info_detail.as_ref().is_some_and(|f| f.0 == id) {
            return;
        }
        let (inbox, ctx2, id2) = (self.inbox.clone(), ctx.clone(), id.to_string());
        store.call(
            ctx,
            Method::Get,
            &format!("api/photos/info/{}{}", enc(id), self.album_pass(id, '?')),
            None,
            Box::new(move |a| {
                let v = match a {
                    Ok((200, b)) => serde_json::from_slice(&b).unwrap_or_else(|_| serde_json::json!({})),
                    _ => serde_json::json!({}),
                };
                Self::push(&inbox, &ctx2, Got::InfoDetail(id2, v));
            }),
        );
    }

    /// Keeps (`keep`: it becomes one of the picture's tags) or removes (wrong, for everyone) the AI
    /// tag `word` of picture `id`. Shown at once; read again when the server answers.
    pub(super) fn ai_tag(&mut self, ctx: &egui::Context, store: &Backend, id: &str, word: &str, keep: bool) {
        let Some((_, d)) = self.info_detail.as_mut().filter(|f| f.0 == id) else { return };
        *d = super::viewer::ai_tag_applied(d, word, keep);
        // Search sees it at once: a removed tag no longer finds the picture, a kept one is a label.
        self.edit_pic(id, |p| {
            p.ai.retain(|w| !w.eq_ignore_ascii_case(word));
            if keep && !p.labels.iter().any(|l| l.eq_ignore_ascii_case(word)) {
                p.labels.push(word.to_string());
            }
        });
        let (inbox, ctx2, id2) = (self.inbox.clone(), ctx.clone(), id.to_string());
        let body = serde_json::to_vec(&serde_json::json!({ "word": word })).unwrap_or_default();
        let what = if keep { "keep" } else { "remove" };
        store.call(
            ctx,
            Method::Post,
            &format!("api/photos/tags/{}/{what}", enc(id)),
            Some(body),
            Box::new(move |a| {
                let r = match a {
                    Ok((200, _)) => Ok(()),
                    Ok((_, b)) => Err(serde_json::from_slice::<Json>(&b)
                        .ok()
                        .and_then(|v| v["error"].as_str().map(str::to_string))
                        .unwrap_or_else(|| "The AI tag couldn't be changed.".into())),
                    Err(e) => Err(format!("The AI tag couldn't be changed: {e}")),
                };
                Self::push(&inbox, &ctx2, Got::AiTagDone(id2, r));
            }),
        );
    }

    /// Saves the Info panel's typed fields of picture `id` (all of them, as the server keeps them).
    pub(super) fn save_info(&mut self, ctx: &egui::Context, store: &Backend, id: &str, info: Json) {
        let Some((_, d)) = self.info_detail.as_mut().filter(|f| f.0 == id) else { return };
        let etag = d["etag"].as_str().unwrap_or("none").to_string();
        d["info"] = info.clone(); // shown at once; put right if the save fails
        let (inbox, ctx2, id2) = (self.inbox.clone(), ctx.clone(), id.to_string());
        let body = serde_json::to_vec(&info).unwrap_or_default();
        store.call_if(
            ctx,
            Method::Put,
            &format!("api/photos/info/{}", enc(id)),
            Some(body),
            Some(etag),
            Box::new(move |a| {
                let r = match starbase_design::browser_file::ours(a, &["etag"]) {
                    Ok((200, b)) => {
                        let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                        Ok((v["etag"].as_str().unwrap_or("none").to_string(), info))
                    }
                    Ok((_, b)) => Err(serde_json::from_slice::<Json>(&b)
                        .ok()
                        .and_then(|v| v["error"].as_str().map(str::to_string))
                        .unwrap_or_else(|| "The details couldn't be saved.".into())),
                    Err(e) => Err(format!("The details couldn't be saved: {e}")),
                };
                Self::push(&inbox, &ctx2, Got::InfoSaved(id2, r));
            }),
        );
    }

    /// Turns pictures a quarter (not videos or ones that can't be shown), as a saved edit.
    pub(super) fn rotate(&mut self, ctx: &egui::Context, store: &Backend, ids: Vec<String>, left: bool) {
        let ok = |p: &Pic| !p.is_video() && !matches!(p.state.as_str(), "failed" | "unsupported");
        let ids: Vec<String> = ids.into_iter().filter(|id| self.pics.iter().any(|p| &p.id == id && ok(p))).collect();
        if ids.is_empty() || self.turning.0 > 0 {
            return;
        }
        self.turning = (ids.len(), Vec::new());
        self.turn = self.begins();
        for id in ids {
            let (inbox, ctx2, id2) = (self.inbox.clone(), ctx.clone(), id.clone());
            store.call(
                ctx,
                Method::Post,
                &format!("api/photos/rotate/{}", enc(&id)),
                Some(super::undo::rotate_body(left)),
                Box::new(move |a| {
                    let gone = pick::lost(&a);
                    let r = match starbase_design::browser_file::ours(a, &["etag"]) {
                        Ok((200, b)) => Ok(serde_json::from_slice::<Json>(&b).ok().and_then(|v| v["thumb_v"].as_str().map(str::to_string))),
                        Ok((s, b)) => {
                            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                            Err(crate::home::photos::said(&v, s))
                        }
                        Err(e) => Err(e),
                    };
                    Self::push(&inbox, &ctx2, Got::Rotated(id2, left, r, gone));
                }),
            );
        }
    }

    /// One picture's turn answered: its thumbnail is asked for again, and when all are, Undo is offered.
    fn rotated(&mut self, ctx: &egui::Context, id: String, left: bool, r: Result<Option<String>, String>) {
        self.turning.0 = self.turning.0.saturating_sub(1);
        match r {
            Ok(v) => {
                // The grid already lays it out turned; the new thumbnail confirms it.
                let was = self.pics.iter().find(|p| p.id == id).map_or(4.0 / 3.0, |p| self.ratio_of(p));
                self.edited(&id, v);
                self.ratios.insert(id.clone(), 1.0 / was);
                self.ratios_gen += 1;
                self.turning.1.push(super::undo::Step::Rotate { id, left });
            }
            Err(e) => self.error = Some(format!("Couldn't turn the picture: {e}")),
        }
        if self.turning.0 == 0 {
            let steps = std::mem::take(&mut self.turning.1);
            let label = format!("Rotated {}", if left { "left" } else { "right" });
            if !steps.is_empty() {
                self.say_undo(ctx, label.clone(), self.turn);
            }
            self.out.push(Out::Ended(self.turn, label, steps));
        }
    }

    /// Picture `id`'s edits were saved: its thumbnails are asked for again at version `v`
    /// (the server's thumbnails show the edited picture).
    pub fn edited(&mut self, id: &str, v: Option<String>) {
        self.tex.forget(id);
        self.ratios.remove(id);
        self.ratios_gen += 1;
        for p in self.pics.iter_mut().filter(|p| p.id == id) {
            if v.is_some() {
                p.v = v.clone();
            }
        }
        self.failed.retain(|k| k.0 != id);
        self.retry_at.retain(|k, _| k.0 != id);
    }

    /// The best texture there is of picture `i`, preferring `size`: (texture, its size key).
    pub fn best(&mut self, i: usize, prefer: u32) -> Option<(egui::TextureHandle, u32)> {
        let id = self.pics.get(i)?.id.clone();
        self.best_id(&id, prefer)
    }

    /// The same for a file by its id (a stacked RAW).
    pub fn best_id(&mut self, id: &str, prefer: u32) -> Option<(egui::TextureHandle, u32)> {
        let id = id.to_string();
        let order: &[u32] = match prefer {
            ORIGINAL => &[ORIGINAL, SCREEN, LARGE, SMALL],
            SCREEN => &[SCREEN, ORIGINAL, LARGE, SMALL],
            LARGE => &[LARGE, SCREEN, ORIGINAL, SMALL],
            _ => &[SMALL, LARGE, SCREEN, ORIGINAL],
        };
        let frame = self.frame;
        order.iter().find_map(|&s| self.tex.get(&(id.clone(), s), frame).map(|t| (t, s)))
    }

    // ------------------------------------------------------------ drawing

    pub(super) fn tab_ui(&mut self, ui: &mut Ui, store: &Backend, folder: &str) {
        let _ = best_format();
        self.hint_shown = false;
        if self.in_library() {
            self.alb.boot_cards(ui.ctx(), store, &self.library_inbox);
            // The side menu's People count, as Albums': known from the start, "0" when there are
            // none (mockup frame 15), not only once People was opened.
            self.people_boot(ui.ctx(), store);
        }
        match self.alb.tab {
            albums::Tab::Photos | albums::Tab::Favourites => self.folder_ui(ui, store, folder),
            albums::Tab::People => self.people_ui(ui, store),
            albums::Tab::Duplicates => self.dups_ui(ui, store, folder),
            albums::Tab::Locked => self.locked_ui(ui, store),
            albums::Tab::Shared | albums::Tab::Drives => self.shared_ui(ui, store),
            _ => self.cards_ui(ui, store),
        }
    }

    /// Card 170 frame 9: while the pictures are still coming, grey tiles (rows as tall as the
    /// grid's) stand in for them instead of a spinner. Target `photos:loading-tiles`.
    fn skeleton_ui(&mut self, ui: &mut Ui) {
        let row_h = justify::target_for(ui.available_width()) * 0.92;
        let rows = ((ui.available_height() / (row_h + 4.0)).ceil() as usize).clamp(2, 6);
        for (_, r) in starbase_design::ui::loading_tiles(ui, crate::theme::look(), rows, row_h) {
            house::target(ui.ctx(), "photos:loading-tiles", r);
        }
    }

    /// Card 312 P3.2 (test hook): what picture `id`'s grid tile showed this frame and where,
    /// None: not drawn.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(in crate::home) fn tile_look(&self, id: &str) -> Option<(hashtile::Look, Rect)> {
        self.looks.get(id).copied()
    }

    /// Whether the grey loading tiles are up (test hook "skeleton").
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn skeleton_shown(&self) -> bool {
        (self.loading || self.reading) && self.pics.is_empty() && self.enabled != Some(false)
    }

    /// The grid (or the question whether to turn Photos on) for `folder`.
    fn folder_ui(&mut self, ui: &mut Ui, store: &Backend, folder: &str) {
        if let Some(e) = self.error.clone()
            && house::status_line(ui, house::Status::Error, &e)
        {
            self.error = None;
            self.people_retry = None;
        }
        if self.error.is_some()
            && self.people_retry.is_some()
            && {
                let r = ui.add(house::quiet_with(Some("refresh"), "Retry", false));
                house::target(ui.ctx(), "people:retry", r.rect);
                r.clicked()
            }
            && let Some((url, body, what)) = self.people_retry.take()
        {
            self.error = None;
            self.people_send(ui.ctx(), store, &url, body, Some(what));
        }
        match self.enabled {
            None => {
                if self.loading {
                    self.skeleton_ui(ui);
                }
                return;
            }
            Some(false) => {
                self.ask_ui(ui, store, folder);
                return;
            }
            Some(true) => {}
        }
        // In a folder the head's row 2 is the selection bar (card 250); elsewhere Photos' own.
        if self.alb.selected.is_empty() || self.header_count.is_some() {
            self.bar_ui(ui);
            if super::LOCKED_PHOTOS_VISIBLE && self.in_library() {
                self.locked_hint_ui(ui, store);
            }
        } else {
            self.sel_bar_ui(ui, store);
        }
        self.pick_ui(ui, store);
        self.alb.share.ui(ui.ctx(), store, &self.library_inbox);
        self.upload_ui(ui);
        ui.add_space(house::S);
        self.search_chips_ui(ui, store);
        // Card 312 P3: by months the grid shows before any month is here (it asks them as they come into view).
        if self.pics.is_empty() && !self.months_laid() {
            if self.loading || self.reading {
                self.skeleton_ui(ui);
            } else if self.shell.starred_only && !self.shell.filtering() {
                house::empty_state(
                    ui,
                    Some("star"),
                    "No favourites yet",
                    "Click the star on a picture, or in the open picture, to find it here.",
                    None,
                );
            } else if self.shell.filtering() && !self.shell.full.is_empty() {
                house::empty_view(ui, "no-matches", "search", "No matches", "No pictures match the search or the type.", None, None);
            } else if self.shell.scope == shell::Scope::All {
                house::empty_state(ui, Some("photo_library"), "No photos yet", "Turn on Photos in a folder to see its pictures here.", None);
            } else if !self.can_add.0 {
                // Card 292: shared with me as "Can view": nothing I could upload or paste here.
                house::empty_state(
                    ui,
                    Some("photo_library"),
                    "No photos in this folder yet",
                    "It was shared with you to view, so you can't add pictures.",
                    None,
                );
                self.empty_offers_ui(ui, store);
            } else {
                let empty_rect = ui.available_rect_before_wrap();
                self.bg_menu(ui, empty_rect);
                if house::empty_state(ui, Some("photo_library"), "No photos yet", "Upload some to this folder.", Some("Upload")) {
                    self.upload_pick(&ui.ctx().clone(), store, self.folder.clone());
                }
                self.empty_offers_ui(ui, store);
            }
            return;
        }
        self.grid(ui, store);
    }

    /// The right-click menu on the folder's empty space: New folder, Paste. The area is laid under
    /// everything else, so a picture's own menu still wins on a picture.
    fn bg_menu(&mut self, ui: &mut Ui, rect: Rect) {
        house::target(ui.ctx(), "photos:bg", rect);
        let resp = ui.interact(rect, ui.auto_id_with("photos_bg"), Sense::click());
        if resp.clicked() {
            self.clear_selection();
        }
        // Shared with me and Shared drives are no folder (card 586).
        if self.shared_page().is_some() {
            return;
        }
        let mut chosen = None;
        crate::house::context_menu(&resp, |ui| {
            house::menu(ui, 240.0);
            if house::menu_row(ui, Some("create_new_folder"), "New folder", "", true) {
                chosen = Some(Out::NewFolder);
                ui.close();
            }
            house::menu_sep(ui);
            if house::menu_row(ui, Some("content_paste"), "Paste", "Ctrl+V", self.can_paste) {
                chosen = Some(Out::Paste(false));
                ui.close();
            }
        });
        self.bg_open = resp.context_menu_opened();
        self.out.extend(chosen);
    }

    /// The ratio (width / height) picture `i` is laid out with.
    fn ratio_of(&self, p: &Pic) -> f32 {
        self.ratios.get(&p.id).copied().unwrap_or_else(|| justify::ratio(p.width, p.height))
    }

    /// The scrolling grid of `pics`: justified rows, every picture in its own aspect ratio.
    pub(super) fn grid(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let hit = if self.dated_view() { self.dated_ui(ui, &ctx, store) } else { self.flat_ui(ui, &ctx, store) };
        self.grid_hit(&ctx, store, hit);
    }

    /// The library groups its pictures by day, search results too (card 181 mockup F5: the hits
    /// in date order under the same day headings); albums, people and My Files don't.
    pub(super) fn dated_view(&self) -> bool {
        self.alb.tab == albums::Tab::Photos && self.in_library() && self.open_album().is_none() && !self.locked_tab()
    }

    /// The flat grid's layout for `width`: kept until the width, the list (any change, through
    /// `PicList`) or a picture's shape changes (card 191: it was rebuilt every frame).
    fn flat_layout(&mut self, width: f32) -> std::rc::Rc<FlatLayout> {
        let key = (width.to_bits(), self.pics.version(), self.ratios_gen);
        if let Some(f) = self.flat.as_ref().filter(|f| f.0 == key) {
            return f.1.clone();
        }
        let ratios: Vec<f32> = self.pics.iter().map(|p| self.ratio_of(p)).collect();
        let rows = justify::rows(&ratios, width, justify::target_for(width), GAP);
        let (tops, total) = justify::offsets(&rows, GAP);
        let l = std::rc::Rc::new((ratios, rows, tops, total));
        self.flat = Some((key, l.clone()));
        self.flat_builds += 1;
        l
    }

    /// The plain justified grid (no headings).
    fn flat_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend) -> Option<(usize, Hit)> {
        let width = (ui.available_width() - house::SCROLL_ROOM).max(80.0);
        let layout = self.flat_layout(width);
        let (ratios, rows, tops, total) = (&layout.0, &layout.1, &layout.2, layout.3);
        let mut hit = None;
        let mut seen = 0..0;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_viewport(ui, |ui, view| {
            let (_, area) = ui.allocate_space(vec2(width, total));
            // Behind the pictures: a right-click on the gaps (or below the last row) offers New folder and Paste.
            let seen_rect = view.translate(area.min.to_vec2()).intersect(ui.clip_rect());
            self.bg_menu(ui, seen_rect);
            // One screen above and below what is shown.
            let (lo, hi) = (view.min.y - view.height(), view.max.y + view.height());
            let first = tops.partition_point(|t| *t < lo).saturating_sub(1);
            let last = tops.partition_point(|t| *t < hi).min(rows.len());
            seen = first..last;
            for (row, top) in rows[first..last].iter().zip(&tops[first..last]) {
                let mut x = 0.0;
                for (i, r) in ratios.iter().enumerate().take(row.end).skip(row.start) {
                    let w = r * row.height;
                    let rect = Rect::from_min_size(area.min + vec2(x, *top), vec2(w, row.height));
                    x += w + GAP;
                    // Only what is on screen is asked for first; the rest below.
                    if rect.max.y < area.min.y + view.min.y || rect.min.y > area.min.y + view.max.y {
                        continue;
                    }
                    if let Some(h) = self.tile_ui(ui, ctx, store, i, rect) {
                        hit = Some((i, h));
                    }
                }
            }
        });
        // A screen ahead, after everything on screen was asked for.
        let n = self.pics.len();
        let ahead = rows.get(seen.end..).unwrap_or(&[]).iter().take(seen.len().max(1));
        for i in ahead.flat_map(|r| r.start..r.end.min(n)) {
            self.want(ctx, store, i, SMALL);
        }
        hit
    }

    /// What a click, double-click or menu on a tile does; the keys pressed after it wait (grid_keys.rs).
    fn grid_hit(&mut self, ctx: &egui::Context, store: &Backend, hit: Option<(usize, Hit)>) {
        let ctx = ctx.clone();
        let viewing = self.viewer.is_some();
        match hit {
            Some((i, Hit::Click(on_box))) => {
                let m = ctx.input(|i| i.modifiers);
                self.clicked(i, on_box, m.shift, m.command);
            }
            // While selecting, a double-click still opens the picture.
            Some((i, Hit::Double)) => self.viewer = Some(Viewer::new(i, self.pics.len())),
            Some((i, Hit::Menu(act, ids))) => self.act(&ctx, store, act, ids, Some(i)),
            None => {}
        }
        if !viewing && self.viewer.is_some() {
            grid_keys::drop_keys_before_opening(&ctx);
        }
        self.keys_after(&ctx);
    }

    /// One square of the grid: a click (on its checkbox or not), or a right-click menu command.
    fn tile_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, store: &Backend, i: usize, rect: Rect) -> Option<Hit> {
        // Card 570: a click belongs to the picture, not to its place: pictures move up when one goes to the Bin,
        // also between the button going down and coming up.
        let resp = ui.interact(rect, ui.scope_id().with(("photo_tile", &self.pics[i].id)), Sense::click());
        // Where the person saw it when the button went down: is that on its tick circle, on its star?
        let mut seen = self.looks_shown.get(&self.pics[i].id).map_or(rect, |l| l.1);
        if resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            self.grid_keys.down = Some((self.pics[i].id.clone(), seen));
        }
        if resp.clicked()
            && let Some((id, at)) = self.grid_keys.down.take()
            && id == self.pics[i].id
        {
            seen = at;
        }
        self.want(ctx, store, i, SMALL);
        self.drawn_now.insert((self.pics[i].id.clone(), SMALL));
        let p = &self.pics[i];
        let (name, date, state) = (p.name.clone(), date_label(p.taken.as_deref(), p.modified), p.state.clone());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0, crate::theme::rgb(starbase_design::current::photos::LOADING));
        let mut look = hashtile::Look::Grey;
        // Card 312 P3.2: its colours (ThumbHash) until the preview arrives, in the same rect.
        let best = self.best(i, SMALL);
        let colour = match self.pics[i].th.clone() {
            Some(th) if best.is_none() && state != "failed" && state != "unsupported" => self.hashtiles.get(ctx, &th),
            _ => None,
        };
        if let Some((t, _)) = best {
            look = hashtile::Look::Preview;
            let [w, h] = t.size();
            painter.image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            if self.tex.has(&(self.pics[i].id.clone(), SMALL)) {
                self.stats.drew_small();
            }
            // The picture's real shape (turned by EXIF or an edit) replaces the listing's.
            let real = justify::ratio(w as u32, h as u32);
            let id = self.pics[i].id.clone();
            let listed = justify::ratio(self.pics[i].width, self.pics[i].height);
            if self.ratios.get(&id).map_or((real / listed - 1.0).abs() > 0.02, |r| (real / r - 1.0).abs() > 0.02) {
                self.ratios.insert(id, real);
                self.ratios_gen += 1;
            }
        } else if let Some(tex) = colour {
            look = hashtile::Look::Colour;
            painter.image(tex, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else if self.pics[i].is_video() {
            painter.rect_filled(rect, 0, crate::theme::rgb(starbase_design::current::photos::VIDEO_BOX));
        } else if state == "failed" || state == "unsupported" {
            if let Some(img) = crate::icons::icon("image") {
                img.paint_at(ui, Rect::from_center_size(rect.center() - vec2(0.0, 10.0), vec2(40.0, 40.0)));
            }
            let short: String = if name.chars().count() > 22 { name.chars().take(20).chain("…".chars()).collect() } else { name.clone() };
            painter.text(
                pos2(rect.center().x, rect.center().y + 18.0),
                egui::Align2::CENTER_TOP,
                short,
                egui::FontId::proportional(house::NOTE),
                theme::text_dim(),
            );
        }
        self.looks.insert(self.pics[i].id.clone(), (look, rect));
        if self.pics[i].is_video() {
            video_badge(&painter, rect, self.pics[i].duration);
        }
        if !self.pics[i].stack.is_empty() {
            stack_badge(&painter, rect, 1 + self.pics[i].stack.len());
        }
        if resp.hovered() {
            painter.rect_filled(rect, 0, Color32::from_black_alpha(40));
        }
        let starred = self.pics[i].starred;
        let star = star_rect(rect);
        let can_star = self.shared_page().is_none() && self.pic_may(&self.pics[i], Act::Favourite);
        let may_star = starred || can_star;
        let over_star = may_star && resp.hovered() && ui.input(|inp| inp.pointer.hover_pos()).is_some_and(|p| star.expand(2.0).contains(p));
        if (resp.hovered() && may_star) || starred {
            star_paint(ui, &painter, star, starred, over_star);
        }
        house::target(ui.ctx(), &format!("photos:tile-star:{i}"), star);
        let on = self.alb.selected.contains(&self.pics[i].id);
        pick::check(&painter, rect, on, resp.hovered() || !self.alb.selected.is_empty());
        // Right-click: the picture joins (or becomes) the selection, and the menu acts on it all.
        if resp.secondary_clicked() {
            let ids: Vec<String> = self.pics.iter().map(|p| p.id.clone()).collect();
            pick::targets(&mut self.alb.selected, &mut self.pick.anchor, &ids, i);
            self.cancel_select_all();
        }
        let in_album = self.open_album().is_some();
        house::target(ui.ctx(), &format!("photos:tile:{i}"), rect);
        self.tile_heights.insert(i, rect.height());
        let mut chosen = None;
        crate::house::context_menu(&resp, |ui| {
            house::menu(ui, 240.0);
            for (act, icon, label) in pick::menu_rows(in_album, self.locked_tab()) {
                if !self.in_library() && matches!(act, Act::AddTo | Act::Lock) {
                    continue;
                }
                if !self.offers(act) {
                    continue;
                }
                if house::menu_row(ui, Some(icon), label, "", true) {
                    chosen = Some(act);
                    ui.close();
                }
            }
        });
        if let Some(act) = chosen {
            return Some(Hit::Menu(act, self.selection()));
        }
        // Never under the open photo: the label would sit on top of it (card 127 step 3).
        let resp = if self.viewer.is_none() { resp.on_hover_text(format!("{name}\n{date}")) } else { resp };
        if resp.double_clicked() && !self.alb.selected.is_empty() {
            return Some(Hit::Double);
        }
        if resp.clicked() && can_star && resp.interact_pointer_pos().is_some_and(|p| star_rect(seen).expand(2.0).contains(p)) {
            return Some(Hit::Menu(Act::Favourite, vec![self.pics[i].id.clone()]));
        }
        if resp.clicked() {
            let on_box = resp.interact_pointer_pos().is_some_and(|p| pick::box_rect(seen).contains(p));
            return Some(Hit::Click(on_box));
        }
        None
    }

    /// Above the grid: how many, subfolders, order, slideshow, turning off.
    /// Lists `folder` again newest first (or oldest first), and remembers the choice.
    pub(super) fn set_newest(&mut self, ctx: &egui::Context, store: &Backend, folder: &str, newest: bool) {
        self.newest_first.0 = newest;
        store.set_setting("starsheets_home_photos_order", if newest { "new" } else { "old" });
        self.list(ctx, store, folder);
    }

    /// Plays the listed pictures from the first.
    pub(super) fn slideshow(&mut self, ctx: &egui::Context) {
        if self.pics.is_empty() {
            return;
        }
        let mut v = Viewer::new(0, self.pics.len());
        // `play` alone left the strip hidden (`show` false): the header's Slideshow opened the
        // viewer with no slideshow showing (card 170 verify, fault A).
        v.start_show(ctx.input(|i| i.time));
        self.viewer = Some(v);
        grid_keys::drop_keys_before_opening(ctx);
    }

    /// The grid bar: how many pictures (the toolbar above holds Upload, View and Slideshow).
    fn bar_ui(&mut self, ui: &mut Ui) {
        // `horizontal` centres each widget on the row height known when it is placed, so the row
        // takes the folder filter's height first: the count then sits on the chip's centre line.
        ui.horizontal(|ui| {
            if self.folder_chip.is_some() {
                ui.set_min_height(house::BUTTON_HEIGHT);
            }
            let n = self.pics.len();
            // In a folder the header's count line is the one count; the grid bar only adds "preparing".
            let mut text = if self.header_count.is_some() { String::new() } else { format!("{n} {}", if n == 1 { "picture" } else { "pictures" }) };
            if self.waiting > 0 {
                text.push_str(&format!("{}preparing {}", if text.is_empty() { "" } else { " · " }, self.waiting));
            }
            if let Some(note) = &self.repaired {
                text.push_str(&format!("{}{note}", if text.is_empty() { "" } else { " · " }));
            }
            self.bar_count = Some(text.clone()).filter(|t| !t.is_empty());
            if !text.is_empty() {
                let r =
                    ui.add(egui::Label::new(RichText::new(text).size(house::NOTE).color(theme::text_dim())).wrap_mode(egui::TextWrapMode::Extend));
                house::target(ui.ctx(), "photos:bar-count", r.rect);
            }
            self.folder_chip_ui(ui);
        });
    }

    /// A folder where Photos isn't on yet: what it does, and the button (for people who may).
    fn ask_ui(&mut self, ui: &mut Ui, store: &Backend, folder: &str) {
        let line = if self.can_enable {
            "Starbase makes small previews of the pictures in this folder and the folders inside it. The pictures themselves don't change."
        } else {
            "Only someone who can change this folder can turn on Photos here. Ask them to."
        };
        let main = self.can_enable.then_some("Turn on");
        match house::empty_view(ui, "ask", "photo_library", "Show this folder as photos?", line, main, Some("Show as files")) {
            Some(house::EmptyClick::Main) => {
                let ctx = ui.ctx().clone();
                self.switch(&ctx, store, folder, true);
            }
            Some(house::EmptyClick::Second) => self.set_on(store, false),
            None => {}
        }
    }
}

/// The test hook's view (TESTING.md): what Photos shows, in the order shown.
#[cfg(any(test, target_arch = "wasm32"))]
impl PhotoMode {
    pub(super) fn test_state(&self, shown: bool) -> Json {
        use serde_json::json;
        let has = |id: &str, s: u32| self.tex.has(&(id.to_string(), s));
        let count_lines: Vec<String> = [self.header_count.clone(), self.bar_count.clone()].into_iter().flatten().collect();
        // Card 312 P3: the months laid out, how many are here, the pictures they hold, the last ids (the bottom of the timeline).
        let months_state = json!({"on": self.months.on, "laid": self.months.list.len(), "here": self.months.rows.len(), "asked": self.months.asked.len(), "q": self.months.q, "total": self.months.list.iter().map(|m| m.1).sum::<u64>(), "tail_ids": self.pics.iter().rev().take(50).map(|p| p.id.as_str()).collect::<Vec<_>>()});
        let mut s = json!({
            "on": self.on,
            "bgMenuOpen": self.bg_open,
            "keysFree": self.keys_free,
            "moreOpen": self.more_open,
            // The page title row's title (card 127; None on the picture grids and inside an album).
            "pageTitle": match self.alb.tab {
                // Card 201: All photos' title is a page title too (foldertree `Head::page`).
                albums::Tab::Photos if self.shell.scope == shell::Scope::All => Some("All photos"),
                albums::Tab::Albums if self.alb.open.is_none() => Some("Albums"),
                albums::Tab::Places if self.alb.open.is_none() => Some("Places"),
                albums::Tab::Events if self.alb.open.is_none() => Some("Moments"),
                albums::Tab::People => Some("People"),
                albums::Tab::Duplicates => Some("Duplicates"),
                albums::Tab::Shared => Some("Shared with me"),
                albums::Tab::Drives => Some("Shared drives"),
                _ => None,
            },
            "pasteKeys": self.paste_keys,
            "canPaste": self.can_paste,
            "shown": shown,
            "folder": self.folder,
            "enabled": self.enabled,
            "canEnable": self.can_enable,
            "canDisable": self.can_disable,
            "sub": self.sub.0,
            "scope": self.shell.scope.label(),
            "types": self.shell.types.iter().enumerate().filter(|(_, t)| **t).map(|(i, _)| shell::KINDS[i]).collect::<Vec<_>>(),
            "dark": crate::theme::photo_dark(),
            "query": self.shell.query,
            // The search results' names in order (own-word hits first), at most 50.
            // Card 127 step 5: the suggestions under the search box (group + label + key, in order)
            // and the filter chips on the results.
            "suggestOpen": self.suggest_open,
            "suggestions": self.suggestions().iter().map(|c| json!({ "group": c.group(), "label": c.label(), "key": c.key() })).collect::<Vec<_>>(),
            "describeOn": self.shell.describe_on,
            "described": self.shell.described.iter().map(|(q, s)| (q.clone(), json!(s.len()))).collect::<serde_json::Map<_, _>>(),
            "chips": self.shell.chips.iter().map(|c| json!({ "label": c.label(), "key": c.key() })).collect::<Vec<_>>(),
            "searching": self.shell.searching(),
            "searchHits": self.pics.iter().take(50).map(|p| p.name.as_str()).collect::<Vec<_>>(),
            "total": self.shell.full.len(),
            "newestFirst": self.newest_first.0,
            "loading": self.loading,
            // Card 170 frame 9: grey placeholder tiles shown in place of the grid.
            "skeleton": self.skeleton_shown(),
            "waiting": self.waiting,
            "repaired": self.repaired,
            "error": self.error,
            "count": self.pics.len(),
            // The side menu's row counts (card 292: a shared folder's row keeps its number).
            "side_counts": self.counts.iter().flatten().chain(&self.shared_counts).chain(self.drive_counts.iter().flatten()).collect::<std::collections::BTreeMap<_, _>>(),
            // All photos' number as the side menu shows it (card 292: shared pictures never in it).
            "tileHeights": self.tile_heights.iter().take(16).map(|(i, h)| json!([i, (h * 10.0).round() / 10.0])).collect::<Vec<_>>(),
            "countLines": count_lines,
            "library": self.dated_state(),
            "flat_builds": self.flat_builds,
            "tree": {
                "tree": self.ftree.snapshot(),
                "side": self.tree_side.map(|s| s.word()),
                "libraryView": self.shell.scope == shell::Scope::All,
                "counted": self.counts.as_ref().map(|c| c.len()),
            },
            "favourites": { "count": self.shell.full.iter().filter(|p| p.starred).count(), "view": if self.shell.starred_only { "favourites" } else { "library" }, "shown": self.pics.iter().filter(|p| p.starred).count() },
            "empty": self.empty_test_state(),
            "albums": self.alb.test_state(),
            "people": self.alb.ppl.test_state(),
            "map": self.map.test_state(),
            "dups": self.dups.test_state(),
            "pick": self.pick.test_state(),
            "locked": self.locked_state(),
            "lockedHint": { "shown": self.hint_shown, "dismissed": self.hint_dismissed },
            "upload": self.up.test_state(),
            "bestFormat": match best_format() { Some(true) => "jxl", Some(false) => "jpeg", None => "unknown" },
            "textures": { "count": self.tex.len(), "bytes": self.tex.total, "budget": self.tex.budget, "asking": self.asking.len(), "waiting": self.ready.len(), "queued": self.disp.queued(), "inflight": self.disp.inflight(), "requests": self.image_requests, "onscreen": self.stats.onscreen(), "max_uploads_frame": self.stats.max_uploads_frame, "frames_over_budget": self.stats.frames_over_budget },
            "requests": { "total": self.image_requests, "gap_ms_max": self.stats.gap_max(), "gap_ms_p95": self.stats.gap_p95(), "underfilled_frames": self.stats.underfilled_frames },
            "items": self.pics.iter().take(60).map(|p| json!({
                "id": p.id, "name": p.name, "starred": p.starred, "taken": p.taken, "place": p.place, "state": p.state, "v": p.v, "media": p.media, "width": p.width, "height": p.height, "duration": p.duration, "stack": p.stack.iter().map(|f| &f.name).collect::<Vec<_>>(),
                "thumb": has(&p.id, SMALL), "large": has(&p.id, LARGE), "screen": has(&p.id, SCREEN), "original": has(&p.id, ORIGINAL),
            })).collect::<Vec<_>>(),
            "photo_edit": self.editor.as_ref().map_or_else(|| json!({ "open": false }), |e| e.test_state()),
            "viewer": self.viewer.as_ref().map(|v| {
                let p = self.pics.get(v.index());
                json!({
                    "index": v.index(), "pos": v.pos, "id": p.map(|p| &p.id), "name": p.map(|p| &p.name),
                    "info": v.info, "info_width": v.info_width, "info_pushed": v.info_pushed, "info_sheet": v.info_sheet, "info_sections": p.map(|p| super::viewer::info_heads(&super::viewer::info_sections(p, &self.alb.albums_of(&p.id), &self.info_detail.as_ref().filter(|f| f.0 == p.id && !f.1.is_null()).map_or(json!({}), |f| f.1.clone()), &[]))), "menu": v.menu, "with": v.with, "slideshow": v.show, "toast": crate::house::toast_text(), "people": self.info_faces.as_ref().filter(|f| p.is_some_and(|p| p.id == f.0)).map(|f| f.1.clone()), "info_edit": self.info_edit.as_ref().map(|(field, d)| (field, d.text())), "info_detail": self.info_detail.as_ref().map(|f| f.1.clone()), "info_rows": p.map(|p| super::viewer::info_lines(p, &self.alb.albums_of(&p.id), &self.info_detail.as_ref().filter(|f| f.0 == p.id && !f.1.is_null()).map_or(json!({}), |f| f.1.clone())).iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()), "zoom": v.zoom, "scale": v.scale, "playing": v.playing, "shuffle": v.shuffle, "every": v.every, "showing": v.showing, "cant_play": v.cant_play.is_some(), "moving": p.and_then(|p| super::animated::known(&p.id)), "moving_img": super::animated::present(), "playable": v.prep.as_ref().filter(|p| v.cant_play.as_deref() == Some(p.id.as_str())).map(|p| p.snapshot()), "raw": v.raw, "zoom_label": super::viewer::zoom_label(v.scale),
                })
            }),
        });
        s["months"] = months_state;
        // Kept outside the json! above: one more key there passes the macro's recursion limit.
        s["all_photos_count"] = json!(shell::library_total(self.counts.as_ref()));
        // Card 142 slice 6a: the order in use (follows the account).
        s["newestFirst"] = json!(self.newest_first.0);
        s["shared"] = self.shared_state();
        s["reading"] = json!(self.reading);
        // Card 312 P3.2: what each grid tile drawn showed (Grey/Colour/Preview) and its rect: the last
        // whole frame, overlaid by this frame's tiles drawn so far.
        s["looks"] = self
            .looks_shown
            .iter()
            .chain(&self.looks)
            .map(|(id, (l, r))| (id.clone(), json!({ "look": format!("{l:?}"), "rect": [r.min.x, r.min.y, r.width(), r.height()] })))
            .collect::<serde_json::Map<_, _>>()
            .into();
        s
    }
}

/// What happened on a grid square.
enum Hit {
    /// A left click; true when on its checkbox.
    Click(bool),
    Double,
    /// A right-click menu command, on these pictures.
    Menu(pick::Act, Vec<String>),
}

/// The hover star at a square's bottom left (the checkbox is at the top left).
fn star_rect(rect: Rect) -> Rect {
    Rect::from_center_size(rect.left_bottom() + vec2(18.0, -18.0), vec2(28.0, 28.0))
}

/// The star: outline on a dark dot while hovering, filled when the picture is a favourite.
fn star_paint(ui: &Ui, painter: &egui::Painter, rect: Rect, on: bool, hot: bool) {
    if hot {
        painter.circle_filled(rect.center(), 14.0, Color32::from_black_alpha(90));
    }
    if let Some(img) = crate::icons::icon(if on { "white_star_fill" } else { "white_star" }) {
        img.paint_at(ui, Rect::from_center_size(rect.center(), vec2(20.0, 20.0)));
    }
}

/// Decodes a picture and hands the result to the inbox (the browser on the web, a thread on
/// the desktop), no bigger than `max` pixels a side.
fn decode(bytes: Vec<u8>, max: u32, k: Key, inbox: Arc<Mutex<Vec<Got>>>, ctx: egui::Context) {
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let map = k.0.starts_with("map/");
        let img = decode_web_as(bytes, max, map).await;
        PhotoMode::push(&inbox, &ctx, Got::Image(k, img));
    });
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || {
        let img = decode_native(&bytes, max);
        PhotoMode::push(&inbox, &ctx, Got::Image(k, img));
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn decode_native(bytes: &[u8], max: u32) -> Option<egui::ColorImage> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let o = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(o);
    if img.width().max(img.height()) > max {
        img = img.resize(max, max, image::imageops::FilterType::Triangle);
    }
    let rgba = img.into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// A 1 × 1 JPEG XL picture (made with libjxl's cjxl): whether the browser decodes it says
/// whether it can show the best screen-copy format.
#[cfg(target_arch = "wasm32")]
const JXL_SAMPLE: [u8; 40] = [
    0xff, 0x0a, 0x00, 0x10, 0x90, 0x50, 0x5c, 0x08, 0x00, 0x13, 0x88, 0x02, 0x00, 0x64, 0x00, 0xb5, 0x9f, 0xe0, 0x25, 0x8c, 0xcd, 0xf6, 0xc2, 0x20,
    0x21, 0xe1, 0x08, 0x36, 0x2e, 0xda, 0x76, 0x73, 0x9a, 0x43, 0xf6, 0x0d, 0x48, 0x48, 0x25, 0x09,
];

/// Whether this browser shows the best screen-copy format (JPEG XL): None until known. Found
/// once, at the first call, by decoding [`JXL_SAMPLE`]; native builds decode JPEG only.
pub(super) fn best_format() -> Option<bool> {
    use std::sync::atomic::{AtomicU8, Ordering};
    // 0 = not asked, 1 = finding out, 2 = no, 3 = yes.
    static STATE: AtomicU8 = AtomicU8::new(0);
    #[cfg(target_arch = "wasm32")]
    if STATE.compare_exchange(0, 1, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
        wasm_bindgen_futures::spawn_local(async {
            let ok = decode_web(JXL_SAMPLE.to_vec(), 8).await.is_some_and(|i| i.size == [1, 1]);
            STATE.store(if ok { 3 } else { 2 }, Ordering::Relaxed);
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = STATE.compare_exchange(0, 2, Ordering::Relaxed, Ordering::Relaxed);
    match STATE.load(Ordering::Relaxed) {
        2 => Some(false),
        3 => Some(true),
        _ => None,
    }
}

/// The browser decodes (createImageBitmap: off the main thread, EXIF orientation applied), then
/// the pixels come back through a canvas.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn decode_web(bytes: Vec<u8>, max: u32) -> Option<egui::ColorImage> {
    decode_web_as(bytes, max, false).await
}

/// `in_memory`: the canvas is not on the graphics card. Reading pixels back from there makes the page
/// wait for everything being drawn: 28 ms for each picture of the world map while zooming, against 2.
#[cfg(target_arch = "wasm32")]
async fn decode_web_as(bytes: Vec<u8>, max: u32, in_memory: bool) -> Option<egui::ColorImage> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let w = web_sys::window()?;
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(&bytes[..]));
    drop(bytes);
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).ok()?;
    let mut bmp: web_sys::ImageBitmap = JsFuture::from(w.create_image_bitmap_with_blob(&blob).ok()?).await.ok()?.dyn_into().ok()?;
    let (mut bw, mut bh) = (bmp.width(), bmp.height());
    if bw.max(bh) > max {
        let s = max as f64 / bw.max(bh) as f64;
        let (nw, nh) = (((bw as f64 * s).round() as u32).max(1), ((bh as f64 * s).round() as u32).max(1));
        let opts = web_sys::ImageBitmapOptions::new();
        opts.set_resize_width(nw);
        opts.set_resize_height(nh);
        opts.set_resize_quality(web_sys::ResizeQuality::High);
        let smaller: web_sys::ImageBitmap =
            JsFuture::from(w.create_image_bitmap_with_image_bitmap_and_image_bitmap_options(&bmp, &opts).ok()?).await.ok()?.dyn_into().ok()?;
        bmp.close();
        bmp = smaller;
        (bw, bh) = (nw, nh);
    }
    let canvas = web_sys::OffscreenCanvas::new(bw, bh).ok()?;
    let how = js_sys::Object::new();
    js_sys::Reflect::set(&how, &"willReadFrequently".into(), &in_memory.into()).ok()?;
    let cx: web_sys::OffscreenCanvasRenderingContext2d = canvas.get_context_with_context_options("2d", &how).ok()??.dyn_into().ok()?;
    cx.draw_image_with_image_bitmap(&bmp, 0.0, 0.0).ok()?;
    bmp.close();
    let data = cx.get_image_data(0.0, 0.0, bw as f64, bh as f64).ok()?;
    Some(egui::ColorImage::from_rgba_unmultiplied([bw as usize, bh as usize], &data.data()))
}

#[cfg(test)]
mod tests {
    /// Card 191 (C1): five pictures a day apart, newest first, each its own id.
    fn five() -> super::PhotoMode {
        let mut pm = super::PhotoMode { newest_first: super::StartsOn(true), ..Default::default() };
        pm.pics = (0..5)
            .map(|i| super::Pic { id: format!("p{i}"), modified: 1_000_000_000 - i * 86_400, width: 300, height: 200, ..Default::default() })
            .collect();
        pm
    }

    fn ids(pm: &super::PhotoMode) -> Vec<String> {
        pm.pics.iter().map(|p| p.id.clone()).collect()
    }

    /// Card 191 (C1): the middle picture's date changes, deep in a list whose length, first and
    /// last picture stay the same: the order and the layout are worked out again.
    #[test]
    fn a_changed_date_in_the_middle_rebuilds_the_order_and_layout() {
        let mut pm = five();
        pm.keep_in_order(0);
        assert_eq!(ids(&pm), ["p0", "p1", "p2", "p3", "p4"]);
        let n = pm.pics.version();
        pm.keep_in_order(0);
        assert_eq!(pm.pics.version(), n, "an unchanged list is only read, not touched");
        let builds = pm.flat_builds;
        pm.flat_layout(800.0);
        pm.flat_layout(800.0);
        assert_eq!(pm.flat_builds, builds + 1, "an idle frame keeps the layout");
        // The middle picture becomes the newest; same count, same first and last picture.
        pm.pics[2].modified = 1_000_000_000 + 86_400;
        pm.keep_in_order(0);
        assert_eq!(ids(&pm), ["p2", "p0", "p1", "p3", "p4"], "put in order again");
        pm.flat_layout(800.0);
        assert_eq!(pm.flat_builds, builds + 2, "the layout is rebuilt");
        // A changed shape in the middle (same count again): rebuilt too.
        pm.pics[3].width = 100;
        pm.flat_layout(800.0);
        assert_eq!(pm.flat_builds, builds + 3);
        assert!((pm.flat_layout(800.0).0[3] - 0.5).abs() < 1e-3, "the new shape is used");
    }

    /// Card 191: a wider or narrower window lays the grid out again.
    #[test]
    fn a_window_resize_rebuilds_the_layout() {
        let mut pm = five();
        let builds = pm.flat_builds;
        let narrow = pm.flat_layout(400.0).1.len();
        let wide = pm.flat_layout(2400.0).1.len();
        assert_eq!(pm.flat_builds, builds + 2, "one build per width");
        assert!(wide < narrow, "fewer rows when wider ({wide} vs {narrow})");
        pm.flat_layout(2400.0);
        assert_eq!(pm.flat_builds, builds + 2, "the same width keeps it");
    }

    /// Card 191: deleting one picture lays the grid out again without it.
    #[test]
    fn deleting_a_picture_rebuilds_the_layout() {
        let mut pm = five();
        pm.keep_in_order(0);
        assert_eq!(pm.flat_layout(800.0).0.len(), 5);
        let builds = pm.flat_builds;
        pm.pics.retain(|p| p.id != "p2");
        assert_eq!(pm.flat_layout(800.0).0.len(), 4, "the deleted picture is gone from the layout");
        assert_eq!(pm.flat_builds, builds + 1);
        pm.keep_in_order(0);
        assert_eq!(ids(&pm), ["p0", "p1", "p3", "p4"]);
    }

    /// Card 181 F5: search results in the library sit under day headings like the library.
    #[test]
    fn search_results_keep_the_day_headings() {
        let mut pm = super::PhotoMode::default();
        assert!(pm.dated_view(), "the library");
        pm.shell.query = "aldrin".into();
        assert!(pm.dated_view(), "a search in the library");
        pm.alb.tab = super::albums::Tab::Favourites;
        assert!(!pm.dated_view(), "other views stay flat");
    }

    #[test]
    fn leaving_search_clears_it() {
        use super::albums::Tab;
        assert!(super::search_left(Tab::Photos, Tab::Places, "gpszzzzq"));
        assert!(super::search_left(Tab::Photos, Tab::Favourites, "x"));
        assert!(!super::search_left(Tab::Photos, Tab::Photos, "x"));
        assert!(!super::search_left(Tab::Photos, Tab::Places, "  "));
    }

    use super::*;

    /// Remembers settings like a browser's local storage; nothing else.
    #[derive(Default)]
    struct Settings(std::cell::RefCell<HashMap<String, String>>, std::cell::RefCell<Vec<String>>);

    impl crate::store::Store for Settings {
        fn call(&self, _: &egui::Context, _: crate::store::Method, url: &str, _: Option<Vec<u8>>, _: crate::store::Done) {
            self.1.borrow_mut().push(url.to_string());
        }
        fn open(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn pick_files(&self, _: crate::store::GotFile) {}
        fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn setting(&self, key: &str) -> Option<String> {
            self.0.borrow().get(key).cloned()
        }
        fn set_setting(&self, key: &str, value: &str) {
            self.0.borrow_mut().insert(key.into(), value.into());
        }
        fn has_photos(&self) -> bool {
            true
        }
    }

    /// A server that answers at once: the full library list and the cheap counts poll, both
    /// carrying the current change stamp and the "preparing" number. Records every URL asked.
    struct Preparing {
        urls: std::cell::RefCell<Vec<String>>,
        stamp: std::cell::Cell<u32>,
        waiting: std::cell::Cell<u64>,
    }

    impl crate::store::Store for Preparing {
        fn call(&self, _: &egui::Context, _: crate::store::Method, url: &str, _: Option<Vec<u8>>, done: crate::store::Done) {
            self.urls.borrow_mut().push(url.to_string());
            let (g, w) = (format!("1.0.{}", self.stamp.get()), self.waiting.get());
            let n = self.stamp.get();
            // Card 312 P3: All photos asks its months, then the month in view.
            let pics: Vec<_> = (0..n)
                .map(|i| serde_json::json!({"id": format!("ada/p{i}.jpg"), "name": format!("p{i}.jpg"), "folder": "ada", "state": "ready", "taken": format!("2026-01-0{}T10:00:00", i + 1)}))
                .collect();
            let body = if url.starts_with("api/photos?all=1&months=1") {
                serde_json::json!({"all": true, "gen": g, "months": [{"m": "2026-01", "n": n}], "total": n, "waiting": w})
            } else if url.starts_with("api/photos?all=1&month=") {
                serde_json::json!({"all": true, "gen": g, "month": "2026-01", "photos": pics})
            } else if url.starts_with("api/photos?all=1") {
                serde_json::json!({"enabled": true, "role": "owner", "photos": pics, "waiting": w, "gen": g, "full": true})
            } else {
                serde_json::json!({"folders": {}, "favourites": 0, "total": n, "gen": g, "waiting": w})
            };
            done(Ok((200, serde_json::to_vec(&body).unwrap())));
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
        fn has_photos(&self) -> bool {
            true
        }
    }

    /// Card 312: while the server prepares pictures, the page asks something small, not the whole
    /// library every 3 s; it lists again when the stamp moves (new pictures appear) and when the
    /// preparing ends. Counted over 90 simulated seconds.
    #[test]
    fn preparing_polls_cheaply_and_lists_only_on_change() {
        let ctx = egui::Context::default();
        let srv = std::rc::Rc::new(Preparing { urls: Default::default(), stamp: std::cell::Cell::new(1), waiting: std::cell::Cell::new(50) });
        let store = Backend(srv.clone());
        let mut pm = PhotoMode::default();
        pm.on = true;
        let mut frame = |pm: &mut PhotoMode, t: f64| {
            let input = egui::RawInput {
                time: Some(t),
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 900.0))),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                pm.logic(ui.ctx(), &store, Some("ada".into()));
                pm.grid(ui, &store);
            })
            .textures_delta
            .clear();
        };
        // The library listings: the whole list or (card 312 P3) its months; a month's own pictures are not a listing.
        let lists = || srv.urls.borrow().iter().filter(|u| u.starts_with("api/photos?all=1") && !u.contains("&month=")).count();
        for t in 0..90 {
            let t = f64::from(t);
            if t == 30.0 {
                srv.stamp.set(2); // a picture was prepared
            }
            if t == 60.0 {
                srv.stamp.set(3);
                srv.waiting.set(0); // done
            }
            frame(&mut pm, t);
            if t == 29.0 {
                assert_eq!(pm.pics.len(), 1);
                assert!(lists() <= 2, "unchanged for 28 s: {} full lists", lists());
            }
            if t == 40.0 {
                assert_eq!(pm.pics.len(), 2, "the new picture appears within seconds");
            }
        }
        assert_eq!(pm.pics.len(), 3, "and the last one when preparing ends");
        let n = lists();
        assert!(n <= 4, "{n} full library lists in 90 s: {:?}", srv.urls.borrow());
    }

    /// Card 181: a fresh Photos (any width) lists the whole Library, not the top folder alone
    /// (which held no pictures of its own, so it said "No photos yet" until "Show all photos").
    #[test]
    fn photos_first_lists_the_whole_library() {
        let ctx = egui::Context::default();
        let settings = std::rc::Rc::new(Settings::default());
        let store = Backend(settings.clone());
        let mut pm = PhotoMode::default();
        assert_eq!(pm.shell.scope, shell::Scope::All);
        pm.list(&ctx, &store, "ada/Photos");
        let calls = settings.1.borrow();
        assert!(calls.iter().any(|u| u.starts_with("api/photos?all=1")), "{calls:?}");
        assert!(!calls.iter().any(|u| u.starts_with("api/photos?folder=")), "{calls:?}");
        drop(calls);
        // Back from a folder: entering Photos again starts on the Library too.
        pm.shell.scope = shell::Scope::Folder;
        pm.sub.0 = false;
        pm.open_library();
        assert_eq!((pm.shell.scope, pm.sub.0, pm.folder.as_deref()), (shell::Scope::All, true, None));
    }

    #[test]
    fn switching_libraries_discards_old_people_responses() {
        let ctx = egui::Context::default();
        let store = Backend(std::rc::Rc::new(Settings::default()));
        let mut pm = PhotoMode::default();
        let old = pm.library_inbox.clone();
        let reply = |id| Got::Cards(albums::Tab::People, serde_json::json!({"people": [{"id": id, "name": id}]}));
        PhotoMode::push(&old, &ctx, reply("first"));
        pm.logic(&ctx, &store, None);
        assert_eq!(pm.alb.ppl.named[0].id, "first");

        pm.reset_library();
        assert!(pm.alb.ppl.named.is_empty());
        PhotoMode::push(&old, &ctx, reply("first"));
        pm.logic(&ctx, &store, None);
        assert!(pm.alb.ppl.named.is_empty());

        PhotoMode::push(&pm.library_inbox, &ctx, reply("second"));
        pm.logic(&ctx, &store, None);
        assert_eq!(pm.alb.ppl.named[0].id, "second");
    }

    #[test]
    fn locked_hint_shows_until_got_it_then_never_again() {
        let store = Backend(std::rc::Rc::new(Settings::default()));
        let mut p = PhotoMode::default();
        p.boot(&store);
        assert!(!p.hint_dismissed, "new person: the note shows");
        p.dismiss_locked_hint(&store);
        assert!(p.hint_dismissed);
        assert_eq!(store.setting(LOCKED_HINT_KEY).as_deref(), Some("1"), "kept as a setting");
        let mut again = PhotoMode::default();
        again.boot(&store);
        assert!(again.hint_dismissed, "next visit: not shown again");
    }

    #[test]
    fn drive_locked_entry_turns_photo_mode_on_at_locked() {
        let store = Backend(std::rc::Rc::new(Settings::default()));
        let mut p = PhotoMode::default();
        assert!(!p.on);
        p.open_locked(&store);
        assert!(p.on, "Photo Mode on");
        assert_eq!(store.setting("starsheets_home_photos").as_deref(), Some("1"), "and remembered");
        assert!(p.alb.tab == albums::Tab::Locked, "at the Locked tab (asks for the password)");
    }

    #[test]
    fn video_lengths_read_like_a_player() {
        assert_eq!([duration_label(7.4), duration_label(750.0), duration_label(3723.0)], ["0:07", "12:30", "1:02:03"]);
    }

    #[test]
    fn favourites_view_shows_only_starred_and_the_card_counts_them() {
        let pic = |id: &str, starred| Pic { id: id.into(), starred, v: Some(format!("v-{id}")), ..Pic::default() };
        let mut sh = shell::Shell { full: vec![pic("new", false), pic("a", true), pic("old", true)], ..Default::default() };
        assert_eq!(sh.filtered().len(), 3);
        sh.starred_only = true;
        assert_eq!(sh.filtered().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["a", "old"]);
        // The Albums card: count, and the newest favourite (the listing is newest first) as the cover.
        let card = albums::favourites_card(&sh.full);
        assert_eq!((card.count, card.cover), (2, Some(("a".to_string(), "v-a".to_string()))));
        let none = albums::favourites_card(&[pic("x", false)]);
        assert_eq!((none.count, none.cover), (0, None));
    }

    #[test]
    fn the_hover_star_sits_bottom_left_clear_of_the_checkbox() {
        let tile = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 150.0));
        let (star, tick) = (star_rect(tile), pick::box_rect(tile));
        assert!(!star.intersects(tick));
        assert!(tile.contains_rect(star));
        assert!(star.center().y > tile.center().y && star.center().x < tile.center().x);
    }

    #[test]
    fn favourite_reads_the_star_of_pictures_in_subfolders() {
        let pic = |id: &str, starred| Pic { id: id.into(), starred, ..Pic::default() };
        // Photos lists a starred picture of a subfolder; the Drive's listing (open folder) lacks it.
        let pics = [pic("top", false), pic("sub", true), pic("top2", true)];
        let drive = |id: &str| (id == "top2" || id == "top").then_some(id == "top2");
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for (sel, on, why) in [
            (ids(&["sub"]), false, "a starred picture in a subfolder is un-starred, not starred again"),
            (ids(&["sub", "top2"]), false, "all starred: all stop"),
            (ids(&["sub", "top"]), true, "one not yet a favourite: all become one"),
            (ids(&["top"]), true, "not starred"),
            (ids(&["gone"]), true, "unknown counts as not starred"),
        ] {
            assert_eq!(stars_on(&sel, &pics, drive), on, "{why}");
        }
        assert!(!stars_on(&ids(&["d"]), &[], |_| Some(true)), "the Drive answers for pictures Photos hasn't listed");
    }

    #[test]
    fn a_square_shows_the_middle() {
        let r = cover_uv(400.0, 200.0);
        assert!((r.min.x - 0.25).abs() < 1e-6 && (r.max.x - 0.75).abs() < 1e-6 && r.min.y == 0.0 && r.max.y == 1.0);
        let r = cover_uv(100.0, 400.0);
        assert!((r.min.y - 0.375).abs() < 1e-6 && r.min.x == 0.0);
        assert_eq!(cover_uv(0.0, 0.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)));
    }

    #[test]
    fn dates_read_like_dates() {
        assert_eq!(date_label(Some("2024-07-14T18:30:05+01:00"), 0), "14 July 2024");
        assert_eq!(date_label(Some("2024-13-01T00:00:00"), 0), super::super::ago(0), "nonsense falls back");
    }

    #[test]
    fn textures_keep_to_their_budget() {
        let ctx = egui::Context::default();
        let mut t = Textures { budget: 3 * 16 * 16 * 4, ..Default::default() };
        let tex = |n: &str| ctx.load_texture(n, egui::ColorImage::new([16, 16], vec![Color32::RED; 256]), egui::TextureOptions::LINEAR);
        for (i, n) in ["a", "b", "c", "d"].iter().enumerate() {
            t.insert((n.to_string(), SMALL), tex(n), i as u64);
        }
        t.get(&("a".into(), SMALL), 10);
        t.evict(10, 0);
        assert_eq!(t.len(), 3);
        assert!(t.has(&("a".into(), SMALL)), "drawn lately: kept");
        assert!(!t.has(&("b".into(), SMALL)), "the least recently drawn goes");
        // Everything drawn this frame stays, even over the budget.
        for n in ["c", "d"] {
            t.get(&(n.into(), SMALL), 11);
        }
        t.get(&("a".into(), SMALL), 11);
        t.budget = 0;
        t.evict(11, 0);
        assert_eq!(t.len(), 3);
    }

    /// The flicker on big pictures (James 2026-11-27): `logic` frees textures before the frame is
    /// drawn, so the picture on screen was last drawn the frame before. One bigger than the whole
    /// budget (a 50 MP phone photo at full size) was freed every frame and asked for again.
    #[test]
    fn a_picture_bigger_than_the_budget_stays_while_shown() {
        let ctx = egui::Context::default();
        let mut pm = PhotoMode::default();
        pm.tex.budget = 16 * 16 * 4;
        let big = ctx.load_texture("big", egui::ColorImage::new([32, 32], vec![Color32::RED; 1024]), egui::TextureOptions::LINEAR);
        let k: Key = ("p".into(), ORIGINAL);
        let small = ctx.load_texture("s", egui::ColorImage::new([8, 8], vec![Color32::RED; 64]), egui::TextureOptions::LINEAR);
        pm.tex.insert(("q".into(), SMALL), small, 0);
        // Arrives during frame 1's logic, then each frame: logic (frees), then the viewer draws.
        pm.frame = 1;
        pm.tex.insert(k.clone(), big, pm.frame);
        for _ in 0..5 {
            pm.frame += 1;
            pm.tex.evict(pm.frame.saturating_sub(1), 0);
            assert!(pm.best_id("p", ORIGINAL).is_some(), "freed while on screen: it would be asked for again");
        }
        assert!(!pm.tex.has(&("q".into(), SMALL)), "what isn't shown still goes");
        // Closed: not drawn any more, so it goes too.
        pm.frame += 2;
        pm.tex.evict(pm.frame.saturating_sub(1), 0);
        assert_eq!(pm.tex.len(), 0);
    }

    #[test]
    fn desktop_decoding_turns_and_shrinks() {
        let img = image::RgbImage::from_fn(40, 20, |x, _| if x < 20 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let c = decode_native(png.get_ref(), 10).unwrap();
        assert_eq!(c.size, [10, 5]);
        assert!(decode_native(b"not a picture", 100).is_none());
    }
}

/// A text box has the keyboard (its own Ctrl+Z, Ctrl+A and Esc win). A focused button or tick
/// box does not count: it keeps focus after a click, and Photos' keys must still work then.
fn typing(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused()).is_some_and(|id| egui::text_edit::TextEditState::load(ctx, id).is_some())
}

/// Pictures directly in each folder, from a listing's `folder` fields.
fn folder_counts(v: &Json) -> std::collections::BTreeMap<String, u64> {
    let mut c = std::collections::BTreeMap::new();
    for p in v["photos"].as_array().into_iter().flatten() {
        if let Some(f) = p["folder"].as_str() {
            *c.entry(f.to_string()).or_insert(0) += 1;
        }
    }
    c
}

/// The side-menu counts of folders shared with me (card 292), sent beside the all=1 list.
/// Kept apart from [`folder_counts`]: All photos' number sums those, and must never count these.
pub(super) fn shared_folder_counts(v: &Json) -> std::collections::BTreeMap<String, u64> {
    counts_in(&v["shared_folders"]).unwrap_or_default()
}

/// The same for the shared drives' folders (card 585); None when the answer doesn't say.
fn drive_folder_counts(v: &Json) -> Option<std::collections::BTreeMap<String, u64>> {
    counts_in(&v["drive_folders"])
}

fn counts_in(v: &Json) -> Option<std::collections::BTreeMap<String, u64>> {
    Some(v.as_object()?.iter().map(|(f, n)| (f.clone(), n.as_u64().unwrap_or(0))).collect())
}

impl PhotoMode {
    /// Ask how far face-finding and AI tags have got: every 30 s while work runs, every 5 min
    /// otherwise (card 194).
    pub(super) fn background_poll(&mut self, ctx: &egui::Context, store: &Backend) {
        let now = ctx.input(|i| i.time);
        let every = if self.bg["phase"].is_string() { 30.0 } else { 300.0 };
        if now - self.bg_asked.0 >= every {
            self.bg_asked.0 = now;
            albums::get(ctx, store, &self.library_inbox, "api/photos/background", Got::Background);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(every));
    }

    /// The line next to the count on Photos home, or none when nothing is running.
    pub(super) fn progress_line(&self) -> Option<String> {
        progress_words(&self.bg)
    }
}

/// "Finding faces: 3,085 left, about 3 h" and its siblings; none when no work runs.
pub(super) fn progress_words(bg: &Json) -> Option<String> {
    let n = |k: &str| starbase_design::ui::thousands(bg[k].as_u64().unwrap_or(0));
    let eta = bg["eta"].as_str();
    let what = match bg["phase"].as_str()? {
        "faces" => "Finding faces",
        "recheck" => "Checking older photos again",
        "tags" => "Adding AI tags",
        "model" => return Some("AI tags: waiting for the picture model to download".to_string()),
        _ => return None,
    };
    if bg["paused"].as_bool() == Some(true) {
        return Some(format!("{what}: paused, {} left", n("left")));
    }
    Some(match eta {
        Some(e) => format!("{what}: {} left, about {e}", n("left")),
        None => format!("{what}: {} left", n("left")),
    })
}

#[cfg(test)]
mod progress_tests {
    use super::progress_words;
    use serde_json::json;

    #[test]
    fn the_line_for_each_phase() {
        let w = |v| progress_words(&v);
        assert_eq!(w(json!({"phase": "faces", "left": 3085, "eta": "3 h"})).unwrap(), "Finding faces: 3,085 left, about 3 h");
        assert_eq!(w(json!({"phase": "faces", "left": 3085, "eta": null})).unwrap(), "Finding faces: 3,085 left");
        assert_eq!(w(json!({"phase": "tags", "left": 12, "eta": "2 h"})).unwrap(), "Adding AI tags: 12 left, about 2 h");
        assert_eq!(w(json!({"phase": "faces", "left": 9, "paused": true, "eta": null})).unwrap(), "Finding faces: paused, 9 left");
        assert_eq!(w(json!({"phase": "model"})).unwrap(), "AI tags: waiting for the picture model to download");
        assert_eq!(w(json!({"phase": null, "left": 0})), None);
        assert_eq!(w(json!(null)), None);
    }
}

/// Card 261: the picked Photos folders to ask for instead of `folder`, when the account picked
/// folders and `folder` is in its own space but not inside any of them (e.g. My files itself).
/// None: ask for `folder` as usual (no pick, inside a pick, or someone else's shared folder).
pub(crate) fn picked_below(folder: &str, picks: Option<&(String, Vec<String>)>) -> Option<Vec<String>> {
    let (space, picks) = picks?;
    let inside = |path: &str, top: &str| path == top || path.strip_prefix(top).is_some_and(|rest| rest.starts_with('/'));
    if space.is_empty() || !inside(folder, space) || picks.iter().any(|p| inside(folder, p)) {
        return None;
    }
    Some(picks.iter().filter(|p| inside(p, folder)).cloned().collect())
}

/// Several folder listings as one: their pictures together (each once), by date taken.
pub(crate) fn merge_listings(parts: Vec<Json>, newest_first: bool) -> Json {
    let mut seen = HashSet::new();
    let mut photos: Vec<Json> = parts
        .iter()
        .flat_map(|v| v["photos"].as_array().cloned().unwrap_or_default())
        .filter(|p| seen.insert(p["id"].as_str().unwrap_or("").to_string()))
        .collect();
    let key = |p: &Json| (p["taken"].as_str().unwrap_or("").to_string(), p["modified"].as_i64().unwrap_or(0));
    photos.sort_by(|a, b| if newest_first { key(b).cmp(&key(a)) } else { key(a).cmp(&key(b)) });
    serde_json::json!({"photos": photos, "enabled": true})
}

#[cfg(test)]
mod picked_tests {
    use super::{folder_counts, merge_listings, picked_below, shared_folder_counts};
    use serde_json::json;

    #[test]
    fn a_picked_account_asks_only_for_its_picked_folders() {
        let picks = ("ann".to_string(), vec!["ann/Pics".to_string(), "ann/Trips/2026".to_string(), "boss/Shared".to_string()]);
        // My files itself: only the picked folders inside it.
        assert_eq!(picked_below("ann", Some(&picks)), Some(vec!["ann/Pics".into(), "ann/Trips/2026".into()]));
        assert_eq!(picked_below("ann/Trips", Some(&picks)), Some(vec!["ann/Trips/2026".into()]));
        // A folder outside every pick, with none below: nothing to ask, an empty page.
        assert_eq!(picked_below("ann/Other", Some(&picks)), Some(vec![]));
        assert_eq!(picked_below("ann/Pics Old", Some(&picks)), Some(vec![]));
        // Inside a pick, someone else's folder, or no pick at all: asked for as before.
        assert_eq!(picked_below("ann/Pics", Some(&picks)), None);
        assert_eq!(picked_below("ann/Pics/Beach", Some(&picks)), None);
        assert_eq!(picked_below("bob/Shared", Some(&picks)), None);
        assert_eq!(picked_below("annie", Some(&picks)), None);
        assert_eq!(picked_below("ann", None), None);
    }

    #[test]
    fn merged_listings_keep_each_picture_once_by_date() {
        let a = json!({"photos": [{"id": "1", "taken": "2026-01-02"}, {"id": "2", "taken": "2025-05-05"}]});
        let b = json!({"photos": [{"id": "3", "taken": "2026-03-01"}, {"id": "1", "taken": "2026-01-02"}]});
        let ids = |v: &serde_json::Value| v["photos"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(ids(&merge_listings(vec![a.clone(), b.clone()], true)), ["3", "1", "2"]);
        assert_eq!(ids(&merge_listings(vec![a, b], false)), ["2", "1", "3"]);
        assert_eq!(merge_listings(vec![], true)["enabled"], json!(true));
    }

    /// Card 292: a folder shared with me is not in the all=1 list, but its side-menu row keeps
    /// its count, sent beside the list in its own map; All photos' number never includes it.
    #[test]
    fn side_menu_counts_include_shared_folders_from_beside_the_list() {
        let v = json!({"photos": [{"folder": "bob/Own"}, {"folder": "bob/Own"}], "shared_folders": {"~ab12/X": 1}});
        let own = folder_counts(&v);
        assert_eq!(super::shell::library_total(Some(&own)), Some(2), "All photos counts my own pictures only: {own:?}");
        assert_eq!(shared_folder_counts(&v).get("~ab12/X"), Some(&1), "the shared row keeps its count");
    }
}
