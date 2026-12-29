//! Choosing pictures the Google Photos way: the round checkbox on a square, Shift and Ctrl
//! clicks, Esc; the bar that replaces the top bar while pictures are selected; the right-click
//! menu; the "Add to album…" dialog (with New album); "Add photos" inside an album; and the
//! note at the bottom ("Added 3 to Summer", Open album). The albums live on the server, per
//! person (`crates/server/src/photos/albums.rs`).

use std::collections::HashSet;

use egui::{Color32, Rect, RichText, Sense, Ui, vec2};
use serde_json::{Value as Json, json};

use super::albums::{Card, Inbox, Tab, get_or};
use super::{Got, PhotoMode, Pic, SMALL};
use crate::house;
use crate::store::{Backend, Method};
use crate::theme;
use starbase_design::browser_file::FOREIGN;

/// How long the note at the bottom stays (s).
/// A square in the "Add photos" picker.
const PICK_TILE: f32 = 104.0;

/// What a left click on a grid square came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Click {
    /// Nothing is selected and it was a plain click: open the viewer.
    Open,
    /// The selection changed.
    Picked,
}

/// The selection logic, without any UI: `ids` in grid order, square `i` clicked, `on_box` when
/// on its round checkbox. Like Google Photos: Shift adds the range from the last picked square;
/// Ctrl (⌘), the checkbox, or any click while something is selected toggles; else it opens.
pub(super) fn click(
    sel: &mut HashSet<String>,
    anchor: &mut Option<String>,
    ids: &[String],
    i: usize,
    on_box: bool,
    shift: bool,
    ctrl: bool,
) -> Click {
    let Some(id) = ids.get(i) else { return Click::Picked };
    if shift && let Some(a) = anchor.as_ref().and_then(|a| ids.iter().position(|x| x == a)) {
        let (lo, hi) = if a <= i { (a, i) } else { (i, a) };
        sel.extend(ids[lo..=hi].iter().cloned());
        return Click::Picked;
    }
    if !(shift || ctrl || on_box || !sel.is_empty()) {
        return Click::Open;
    }
    if !sel.remove(id) {
        sel.insert(id.clone());
    }
    *anchor = Some(id.clone());
    Click::Picked
}

/// The pictures a right-click on square `i` acts on: the whole selection (in grid order) when
/// the square is in it, else just that square (which becomes the selection, like Google Photos).
pub(super) fn targets(sel: &mut HashSet<String>, anchor: &mut Option<String>, ids: &[String], i: usize) -> Vec<String> {
    let Some(id) = ids.get(i) else { return Vec::new() };
    if !sel.contains(id) {
        sel.clear();
        sel.insert(id.clone());
        *anchor = Some(id.clone());
    }
    ids.iter().filter(|x| sel.contains(*x)).cloned().collect()
}

/// A command on the selected pictures (the right-click menu, the selection bar, the viewer's ⋮).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Act {
    Open,
    AddTo,
    Favourite,
    Download,
    /// Onto Starbase's own clipboard (Drive's), for Paste in a folder.
    Copy,
    /// Copies of others' pictures into a folder of mine (card 586).
    CopyToMine,
    Info,
    Delete,
    /// Into the Locked folder, and back out of it (locked.rs).
    Lock,
    Unlock,
    /// Out of the open album only; the picture stays.
    Remove,
    /// Every picture listed (the bar's Select all, Ctrl/⌘-A).
    SelectAll,
    /// A quarter turn, saved as an edit (R and Shift-R in the viewer).
    RotateLeft,
    RotateRight,
    /// Share (card 127 step 10): one picture as a Drive file share (link or people), several as
    /// a new album shared with people (album sharing has no link).
    Share,
    /// The picture's folder, with it selected (the viewer's ⋮ "Show in folder").
    ShowInFolder,
}

/// The right-click menu's rows: (command, icon, label). "Remove from album" only in an album.
pub(super) fn menu_rows(in_album: bool, in_locked: bool) -> Vec<(Act, &'static str, &'static str)> {
    // Inside Locked only what the Locked folder allows (no bin, no albums, no downloads).
    if in_locked {
        return vec![(Act::Open, "open_in_new", "Open"), (Act::Unlock, "lock", "Move out of Locked folder")];
    }
    let mut v = vec![
        (Act::Open, "open_in_new", "Open"),
        (Act::CopyToMine, "content_copy", "Copy to my files\u{2026}"),
        (Act::AddTo, "photo_library", "Add to album…"),
        (Act::Favourite, "star", "Favourite"),
        (Act::Download, "download", "Download"),
        (Act::Copy, "content_copy", "Copy"),
        (Act::RotateLeft, "rotate_left", "Rotate left"),
        (Act::RotateRight, "rotate_right", "Rotate right"),
        (Act::Info, "info", "Info"),
    ];
    if in_album {
        v.push((Act::Remove, "remove", "Remove from album"));
    }
    if crate::home::LOCKED_PHOTOS_VISIBLE {
        v.push((Act::Lock, "lock", "Move to Locked folder…"));
    }
    v.push((Act::Delete, "delete", "Move to bin"));
    v
}

/// In an album shared with me, only what the album pass allows: open and look (Info), and
/// Remove from album for Editors and Managers. The rest (stars, downloads, the bin) is PR 3.
pub(super) fn guest_may(act: Act, edit: bool) -> bool {
    matches!(act, Act::Open | Act::Info | Act::SelectAll) || (edit && act == Act::Remove)
}

/// What may be done with a file I may view but not change.
fn viewer_may(act: Act) -> bool {
    !matches!(act, Act::Delete | Act::RotateLeft | Act::RotateRight)
}

/// The selection bar: (command, icon, label, shown on the bar). The first four stay on the bar;
/// the rest sit in its More menu. "Remove from album" only in an album.
pub(super) fn sel_rows(in_album: bool) -> Vec<(Act, &'static str, &'static str, bool)> {
    let mut v = vec![
        (Act::AddTo, "photo_library", "Add to album", true),
        (Act::Favourite, "star", "Favourite", true),
        (Act::Download, "download", "Download", true),
        (Act::Share, "share", "Share", false),
        (Act::Delete, "delete", "Move to bin", true),
    ];
    if in_album {
        v.push((Act::Remove, "remove", "Remove from album", false));
    }
    v.push((Act::Info, "info", "Info", false));
    v
}

/// What the Drive around Photos does for it (it knows stars, the bin and Details).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::home) enum Out {
    /// A star on or off; the words for the ones this leaves out, if any.
    Star(Vec<String>, String),
    /// Move to the Bin: the files (a stack is both), and for the note how many pictures that is and how many it
    /// leaves out.
    Delete(Vec<String>, usize, usize),
    Info(String),
    /// Onto Starbase's clipboard (the same one Drive's Copy fills).
    Copy(Vec<String>),
    CopyToMine(crate::home::photo_copy::Wanted),
    /// Others' pictures to their owners' Bins: Home asks first (card 586).
    AskBin(crate::home::photo_bin::Wanted),
    /// Right-click in the folder: New folder, Paste (Starbase's copy, else pictures on the computer's clipboard).
    NewFolder,
    /// Paste (true: Ctrl+V, whose paste event carries the computer's pictures; false: the menu).
    Paste(bool),
    /// The computer's clipboard had no picture: paste Starbase's own Copy, else say why not
    /// (the folder Paste was asked in, and the status from `store::Pasted`).
    PasteOwn(String, String),
    /// An action was sent, under Photos' own number: Undo waits for its [`Out::Ended`] (card 539).
    Begins(u64),
    /// The answer to (part of) it was lost, so it may have been carried out: where to look. Comes before its `Ended`.
    Lost(u64, &'static str),
    /// It is answered (label, steps; no steps: it did nothing).
    Ended(u64, String, Vec<crate::home::undo::Step>),
    /// The Undo button of the note about this action, or Ctrl+Z (None: the last action).
    Undo(Option<u64>),
    /// Ctrl+Z in the viewer, with its `turn` then.
    ViewerUndo(u64),
    /// The library's folder filter: show this folder, with every picture in the library when
    /// `true` (the "All folders" choice), else just that folder.
    Folder(String, bool),
}

/// "Add to album…": the pictures, and the New album name while typing one.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct Dialog {
    pub ids: Vec<String>,
    pub naming: bool,
    pub text: String,
    /// The search box's text, and the highlighted row (↑/↓, Enter).
    pub search: String,
    pub cursor: usize,
    focused: bool,
}

/// How many albums the picker lists under "Recent".
const RECENT: usize = 5;
/// The setting that remembers them (most recent first, ids joined by commas).
const RECENT_KEY: &str = "starsheets_home_photos_recent_albums";

/// The picker's list: albums whose name holds `search` (any case); with no search, the
/// recently used ones first (up to RECENT, most recent first), then the rest A–Z.
/// Returns (album, under "Recent").
pub(super) fn picker_rows(albums: &[Card], recent: &[String], search: &str) -> Vec<(Card, bool)> {
    let q = search.trim().to_lowercase();
    let mut rest: Vec<Card> = albums.iter().filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q)).cloned().collect();
    rest.sort_by_key(|c| c.name.to_lowercase());
    if !q.is_empty() {
        return rest.into_iter().map(|c| (c, false)).collect();
    }
    let mut out: Vec<(Card, bool)> =
        recent.iter().filter_map(|id| albums.iter().find(|c| &c.id == id)).take(RECENT).map(|c| (c.clone(), true)).collect();
    rest.retain(|c| !out.iter().any(|(r, _)| r.id == c.id));
    out.extend(rest.into_iter().map(|c| (c, false)));
    out
}

/// "2 left out: …": pictures an action passed over. `album`: all of them are seen through an album alone.
pub(in crate::home) fn left_words(n: usize, album: bool) -> String {
    format!("{n} left out: {}only to look at", if album { "from a shared album, " } else { "" })
}

/// The note after adding: "Added 3 to Trip", or "1 added to Trip, 2 were already there".
pub(super) fn added_text(name: &str, added: u64, there: u64) -> String {
    match (added, there) {
        (0, 0) => format!("Nothing was added to {name}"),
        (_, 0) => format!("Added {added} to {name}"),
        (0, 1) => format!("That picture was already in {name}"),
        (0, n) => format!("All {n} were already in {name}"),
        (a, 1) => format!("{a} added to {name}, 1 was already there"),
        (a, n) => format!("{a} added to {name}, {n} were already there"),
    }
}

/// The picker's main button: "Add" while nothing is chosen (greyed out), then "Add N".
pub(super) fn add_label(n: usize) -> String {
    if n == 0 { "Add".to_string() } else { format!("Add {n}") }
}

/// The picker footer's count line.
pub(super) fn chosen_text(n: usize) -> String {
    match n {
        0 => "Click pictures to choose them".to_string(),
        1 => "1 picture chosen".to_string(),
        _ => format!("{n} pictures chosen"),
    }
}

/// "Add photos" inside an album: the folder's pictures to choose from.
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct Picker {
    pub album: Card,
    pub pics: Vec<Pic>,
    pub chosen: Vec<String>,
    pub loading: bool,
    /// The timeline months (newest first) and how many were asked; the pictures come a month at a time.
    pub months: Vec<String>,
    pub next: usize,
    pub asking: Option<String>,
    pub tz: i64,
    /// The months list is here / on its way.
    pub listed: bool,
    pub listing: bool,
    /// After a failed request: not asked again before this time (s), so a down server is not hammered.
    pub retry_at: f64,
    /// Failed requests in a row: each doubles the pause (3, 6, 12 .. 60 s); a request that works resets it.
    pub fails: u32,
}

/// The pause after the `fails`th failed picker request in a row: 3 s, doubled each time, at most 60 s.
fn retry_pause(fails: u32) -> f64 {
    (3.0 * f64::from(1u32 << fails.min(5))).min(60.0)
}

/// How much longer (seconds) a note stays that also tells what the server said about the pictures.
const LONG_NOTE: f64 = 8.0;

/// The note at the bottom; `album` gives it an "Open album" button.
#[derive(Clone, Debug)]
pub(in crate::home) struct Note {
    pub text: String,
    pub album: Option<Card>,
    /// Shows an Undo button, for this action ([`PhotoMode::new_act`]).
    pub undo: Option<u64>,
    until: f64,
}

#[cfg(test)]
impl Note {
    /// How long (seconds) it still shows.
    pub fn left(&self, ctx: &egui::Context) -> f64 {
        self.until - ctx.input(|i| i.time)
    }
}

#[derive(Default)]
pub(in crate::home) struct Pick {
    /// The last square picked (Shift-click ranges start here).
    pub anchor: Option<String>,
    pub dialog: Option<Dialog>,
    pub picker: Option<Picker>,
    pub note: Option<Note>,
    /// A message of Photos (this note, or a fix of faces) was said since the last look.
    pub fresh: bool,
    /// Home's own message ("Moved to the Bin", "Undone") has the spot: a fix's one waits.
    pub wait: bool,
    /// Albums added to lately, most recent first (RECENT_KEY).
    pub recent: Option<Vec<String>>,
}

impl PhotoMode {
    fn ids(&self) -> Vec<String> {
        self.pics.iter().map(|p| p.id.clone()).collect()
    }

    /// The open album, when an album is open.
    pub(in crate::home) fn open_album(&self) -> Option<Card> {
        self.alb.open.clone().filter(|_| self.alb.tab == Tab::Albums)
    }

    /// A left click on square `i`: the selection logic, or the viewer.
    pub(super) fn clicked(&mut self, i: usize, on_box: bool, shift: bool, ctrl: bool) {
        // Another choice than the Select all still waiting for the server (card 570).
        self.cancel_select_all();
        let ids = self.ids();
        if click(&mut self.alb.selected, &mut self.pick.anchor, &ids, i, on_box, shift, ctrl) == Click::Open {
            self.viewer = Some(super::Viewer::new(i, self.pics.len()));
        }
    }

    pub(super) fn select_all(&mut self) {
        // Card 312 P3.4: by months most pictures aren't here yet: the server sends the ids (no rows).
        if self.months.on {
            self.months.ids_wanted = true;
            return;
        }
        self.alb.selected = self.pics.iter().map(|p| p.id.clone()).collect();
    }

    pub(in crate::home) fn clear_selection(&mut self) {
        self.alb.selected.clear();
        self.pick.anchor = None;
        self.cancel_select_all();
    }

    /// r1012 r2: clearing the selection cancels a Select all that is still waiting (typing pause, months not
    /// here yet) and drops the ids reply that is on its way.
    pub(super) fn cancel_select_all(&mut self) {
        self.months.ids_wanted = false;
        self.months.ids_asked = None;
    }

    /// A Select all waits for the server.
    pub(super) fn selecting_all(&self) -> bool {
        self.months.ids_wanted || self.months.ids_asked.is_some()
    }

    /// The selected pictures in grid order.
    pub(super) fn selection(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.pics.iter().filter(|p| self.alb.selected.contains(&p.id)).map(|p| p.id.clone()).collect();
        if self.months.on && ids.len() < self.alb.selected.len() {
            // Select all by months: the pictures whose month isn't here follow, in a steady order.
            let here: std::collections::HashSet<&String> = ids.iter().collect();
            let mut rest: Vec<String> = self.alb.selected.iter().filter(|i| !here.contains(i)).cloned().collect();
            rest.sort();
            ids.extend(rest);
        }
        ids
    }

    pub(in crate::home) fn say(&mut self, ctx: &egui::Context, text: String, album: Option<Card>) {
        let until = starbase_design::ui::Message::new(ctx.input(|i| i.time), "photos", "", album.as_ref().map(|_| "Open album")).until;
        self.pick.note = Some(Note { text, album, undo: None, until });
        self.pick.fresh = true;
        ctx.request_repaint();
    }

    /// [`Self::say`] with what the server said about the pictures in it: more to read, so it stays longer.
    pub(in crate::home) fn say_long(&mut self, ctx: &egui::Context, text: String, album: Option<Card>) {
        self.say(ctx, text, album);
        if let Some(note) = &mut self.pick.note {
            note.until += LONG_NOTE;
        }
    }

    /// A note with Undo for action `act`.
    pub(in crate::home) fn say_undo(&mut self, ctx: &egui::Context, text: String, act: u64) {
        self.say(ctx, text, None);
        if let Some(n) = &mut self.pick.note {
            n.undo = Some(act);
            n.until = starbase_design::ui::Message::new(ctx.input(|i| i.time), "photos", "", Some("Undo")).until;
        }
    }

    /// In an album shared with me: Some(whether I may add and remove pictures). None elsewhere.
    pub(in crate::home) fn guest(&self) -> Option<bool> {
        // Shared with me and Shared drives: nothing there changes a picture (cards 316, 586).
        if self.shared_page().is_some() {
            return Some(false);
        }
        self.open_album().filter(|c| !c.owner.is_empty()).map(|_| super::albums::may(&self.alb.role).0)
    }

    /// In a shared drive where I may only look (card 585; the listing's role says so).
    pub(in crate::home) fn drive_view_only(&self) -> bool {
        self.alb.tab == super::albums::Tab::Photos && !self.can_add.0 && self.folder.as_deref().is_some_and(|f| f.starts_with('+'))
    }

    /// Whether `act` is offered here: what an album shared with me allows, and in a drive I can
    /// only view nothing that changes or shares its pictures (the server refuses those).
    pub(in crate::home) fn may(&self, act: Act) -> bool {
        if act == Act::CopyToMine {
            return self.copy_offer;
        }
        self.guest().is_none_or(|edit| {
            guest_may(act, edit) || (self.shared_page().is_some() && (act == Act::Download || (act == Act::Delete && self.bin_asks)))
        }) && !(self.drive_view_only() && matches!(act, Act::Delete | Act::Share | Act::RotateLeft | Act::RotateRight))
    }

    /// An album of my own is open.
    fn in_my_album(&self) -> bool {
        self.alb.tab == Tab::Albums && self.alb.open.as_ref().is_some_and(|c| c.owner.is_empty())
    }

    /// Whether `act` is for picture `p` of my own album. What others added and I see only through the album is there
    /// to look at, and to take out of it; a file I may only view is not turned or binned. True everywhere else.
    pub(in crate::home) fn pic_may(&self, p: &Pic, act: Act) -> bool {
        !self.in_my_album() || (p.album.is_none() || guest_may(act, true)) && (!p.view_only || viewer_may(act))
    }

    /// Whether the open picture `id` may be downloaded from here.
    pub(in crate::home) fn may_download(&self, id: &str) -> bool {
        let p = self.pics.iter().find(|p| p.id == id);
        self.may(Act::Download) && !self.shared.look_only.contains(id) && p.is_none_or(|p| self.pic_may(p, Act::Download))
    }

    /// Whether the open picture may go to the editor: one I may not change may not be turned either.
    pub(in crate::home) fn may_edit(&self, id: &str) -> bool {
        self.pics.iter().find(|p| p.id == id).is_none_or(|p| self.pic_may(p, Act::RotateRight))
    }

    /// The ones of `ids` that `act` is not for, in my own album; and whether I see them all through the album alone.
    fn passed_over(&self, act: Act, ids: &[String]) -> (HashSet<String>, bool) {
        if !self.in_my_album() {
            return (HashSet::new(), false);
        }
        let asked: HashSet<&String> = ids.iter().collect();
        let over: Vec<&Pic> = self.pics.iter().filter(|p| asked.contains(&p.id) && !self.pic_may(p, act)).collect();
        (over.iter().map(|p| p.id.clone()).collect(), over.iter().all(|p| p.album.is_some()))
    }

    /// Whether `act` can do something with the ticked pictures: nothing of a shared album is downloaded or copied (card 586).
    pub(in crate::home) fn offers(&self, act: Act) -> bool {
        self.offers_to(self.ticked_marks(), act)
    }

    /// [`Self::offers`] for ticked pictures already counted ([`Self::ticked_marks`]).
    fn offers_to(&self, (through_album, view): (usize, usize), act: Act) -> bool {
        let ids = &self.alb.selected;
        self.may(act)
            && !(matches!(act, Act::Download | Act::CopyToMine) && !ids.is_empty() && ids.iter().all(|id| self.shared.look_only.contains(id)))
            && !(act == Act::Delete && self.bin_asks && !ids.is_empty() && ids.iter().all(|id| self.only_look(id)))
            && (ids.is_empty() || ids.len() > through_album + view || (through_album > 0 && guest_may(act, true)) || (view > 0 && viewer_may(act)))
    }

    /// In my own album: how many of the ticked pictures I see only through it, and how many others I may view but
    /// not change. The bar counts them once each time it is drawn.
    fn ticked_marks(&self) -> (usize, usize) {
        let ids = &self.alb.selected;
        if ids.is_empty() || !self.in_my_album() {
            return (0, 0);
        }
        let marked = self.pics.iter().filter(|p| (p.album.is_some() || p.view_only) && ids.contains(&p.id));
        marked.fold((0, 0), |(a, v), p| if p.album.is_some() { (a + 1, v) } else { (a, v + 1) })
    }

    /// Whether I may only look at this picture of somebody else, as far as the page knows.
    pub(in crate::home) fn only_look(&self, id: &str) -> bool {
        self.shared.look_only.contains(id) || self.shared.view.contains(id) || self.view_files.contains(id)
    }

    /// Runs `act` on `ids` (square `at` for Open).
    pub(in crate::home) fn act(&mut self, ctx: &egui::Context, store: &Backend, act: Act, ids: Vec<String>, at: Option<usize>) {
        if !self.may(act) {
            return;
        }
        if ids.is_empty() && act != Act::SelectAll {
            return;
        }
        let (over, through_album) = self.passed_over(act, &ids);
        let ids: Vec<String> = ids.into_iter().filter(|id| !over.contains(id)).collect();
        if !over.is_empty() && ids.is_empty() {
            self.say(ctx, if through_album { super::sharedpage::LOOK_ONLY } else { crate::home::photo_bin::ONLY_LOOK }.into(), None);
            return;
        }
        let passed = if over.is_empty() { String::new() } else { left_words(over.len(), through_album) };
        // The others say it with their own words, below; a star and the Bin have Home's.
        if !passed.is_empty() && !matches!(act, Act::Download | Act::Copy | Act::Favourite | Act::Delete) {
            self.say(ctx, passed.clone(), None);
        }
        match act {
            Act::Open => {
                let i = at.or_else(|| self.pics.iter().position(|p| p.id == ids[0])).unwrap_or(0);
                self.viewer = Some(super::Viewer::new(i, self.pics.len()));
            }
            Act::AddTo if !self.in_library() => {}
            Act::ShowInFolder => {
                if let Some(p) = self.pics.iter().find(|p| p.id == ids[0])
                    && !p.folder.is_empty()
                {
                    self.out.push(Out::Folder(p.folder.clone(), false)); // as Info's folder link
                    self.reveal = Some(p.id.clone());
                    self.viewer = None;
                }
            }
            Act::AddTo => {
                self.alb.boot_cards(ctx, store, &self.library_inbox);
                self.pick.dialog = Some(Dialog { ids, ..Default::default() });
            }
            Act::Favourite => self.out.push(Out::Star(ids, passed)),
            Act::Download => {
                // What I see only through a shared album stays there (card 586).
                let all = ids.len();
                let ids: Vec<String> = ids.into_iter().filter(|id| !self.shared.look_only.contains(id)).collect();
                if ids.is_empty() {
                    self.say(ctx, super::sharedpage::LOOK_ONLY.into(), None);
                    return;
                }
                let left = all - ids.len();
                // A stacked picture downloads with its RAW twin.
                let ids: Vec<String> =
                    ids.iter().flat_map(|id| self.pics.iter().find(|p| &p.id == id).map_or_else(|| vec![id.clone()], |p| p.with_stack())).collect();
                download_all(ctx, store, &self.library_inbox, &ids);
                let n = ids.len();
                let mut said = if n == 1 { "Downloading 1 picture".to_string() } else { format!("Downloading {n} pictures") };
                if left > 0 {
                    said.push_str(&format!(". {}", left_words(left, true)));
                }
                if !passed.is_empty() {
                    said.push_str(&format!(". {passed}"));
                }
                self.say(ctx, said, None);
            }
            Act::CopyToMine => {
                let all = ids.len();
                let ids: Vec<String> = ids.into_iter().filter(|id| !self.shared.look_only.contains(id)).collect();
                if ids.is_empty() {
                    self.say(ctx, super::sharedpage::LOOK_ONLY.into(), None);
                    return;
                }
                let mut want = crate::home::photo_copy::Wanted { pictures: ids.len(), left_out: all - ids.len(), ..Default::default() };
                for id in &ids {
                    let Some(p) = self.pics.iter().find(|p| &p.id == id) else {
                        want.ids.push(id.clone());
                        continue;
                    };
                    want.ids.extend(p.with_stack());
                    want.names.insert(p.id.clone(), p.name.clone());
                    want.names.extend(p.stack.iter().map(|f| (f.id.clone(), f.name.clone())));
                }
                self.out.push(Out::CopyToMine(want));
                ctx.request_repaint();
            }
            // The viewer's own Info panel; Drive's Details only for a picture not listed here.
            Act::Copy => {
                let n = ids.len();
                self.out.push(Out::Copy(ids));
                let mut said = if n == 1 { "Copied 1 picture".to_string() } else { format!("Copied {n} pictures") };
                if !passed.is_empty() {
                    said.push_str(&format!(". {passed}"));
                }
                self.say(ctx, said, None);
            }
            Act::Info => match self.pics.iter().position(|p| p.id == ids[0]) {
                Some(i) => {
                    let mut v = super::Viewer::new(i, self.pics.len());
                    v.info = true;
                    self.viewer = Some(v);
                }
                None => self.out.push(Out::Info(ids[0].clone())),
            },
            Act::Lock => self.lk.ask = Some(ids),
            Act::Unlock => self.move_locked(ctx, store, ids, false),
            Act::Delete if self.locked_tab() => self.say(ctx, "Move pictures out of the Locked folder first".into(), None),
            // Others' pictures: the server says first which may go and whose Bin that is (card 586).
            Act::Delete if self.bin_asks => {
                let mut want = crate::home::photo_bin::Wanted::default();
                for id in ids {
                    if self.only_look(&id) {
                        want.left_out += 1;
                        continue;
                    }
                    let p = self.pics.iter().find(|p| p.id == id);
                    if let Some(p) = p {
                        want.names.insert(p.id.clone(), p.name.clone());
                        want.names.extend(p.stack.iter().map(|f| (f.id.clone(), f.name.clone())));
                    }
                    want.pictures.push(p.map_or_else(|| vec![id.clone()], |p| p.with_stack()));
                }
                self.out.push(Out::AskBin(want));
                ctx.request_repaint();
            }
            Act::Delete => {
                // Deleting a stack moves both files (JPEG and RAW) to the bin, which Undo restores.
                let ids: Vec<String> =
                    ids.iter().flat_map(|id| self.pics.iter().find(|p| &p.id == id).map_or_else(|| vec![id.clone()], |p| p.with_stack())).collect();
                let n = self.take_out(&ids);
                self.out.push(Out::Delete(ids, n, over.len()));
            }
            Act::SelectAll => self.select_all(),
            Act::Share => self.share_photos(ctx, store, ids),
            Act::RotateLeft | Act::RotateRight => self.rotate(ctx, store, ids, act == Act::RotateLeft),
            Act::Remove => {
                let Some(c) = self.open_album() else { return };
                let act = self.begins();
                let (inbox, ctx2, label) = (self.library_inbox.clone(), ctx.clone(), format!("Removed from {}", c.name));
                let (album, asked) = (c.key(), ids.clone());
                store.call(
                    ctx,
                    Method::Post,
                    &format!("{}/remove", c.api()),
                    Some(json!({ "files": ids }).to_string().into_bytes()),
                    Box::new(move |a| {
                        let gone = lost(&a);
                        let r = match a {
                            Ok((200, b)) => {
                                // Undo is for the ones that were still there.
                                let v: Json = serde_json::from_slice(&b).unwrap_or_default();
                                let ids = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
                                Ok(crate::home::undo::Step::AlbumRemove { album, ids: ids.unwrap_or(asked) })
                            }
                            Ok((s, b)) => Err(super::said(&serde_json::from_slice(&b).unwrap_or_default(), s)),
                            Err(e) => Err(e),
                        };
                        PhotoMode::push(&inbox, &ctx2, Got::Removed(act, label, r, gone));
                    }),
                );
                let n = ids.len();
                self.pics.retain(|p| !ids.contains(&p.id));
                self.shell.full.retain(|p| !ids.contains(&p.id));
                self.months.forget(&ids);
                self.clear_selection();
                self.say_undo(ctx, format!("Removed {n} from {}", c.name), act);
            }
        }
    }

    /// These files are on their way to a Bin: the page drops them at once. How many pictures that was.
    pub(in crate::home) fn take_out(&mut self, ids: &[String]) -> usize {
        // The side menu's numbers and a later search drop them too (card 181 row 1).
        for c in [&mut self.counts, &mut self.drive_counts].into_iter().flatten() {
            for p in self.pics.iter().filter(|p| ids.contains(&p.id)) {
                if let Some(n) = c.get_mut(&p.folder) {
                    *n = n.saturating_sub(1);
                }
            }
        }
        let n = self.pics.iter().filter(|p| ids.contains(&p.id)).count().max(1);
        self.pics.retain(|p| !ids.contains(&p.id));
        self.shell.full.retain(|p| !ids.contains(&p.id));
        self.months.forget(ids);
        self.person_lost(ids, n);
        if let Some(v) = &mut self.viewer {
            v.fit_list(self.pics.len());
        }
        self.clear_selection();
        n
    }

    /// Adds `ids` to album `c`; the server's answer brings the note.
    pub(in crate::home) fn add_to(&mut self, ctx: &egui::Context, store: &Backend, c: &Card, ids: Vec<String>) {
        let (album, asked) = (c.clone(), ids.len() as u64);
        self.used(store, &c.id);
        let (inbox, ctx2) = (self.library_inbox.clone(), ctx.clone());
        let act = self.begins();
        super::adding::send(ctx, store, &format!("{}/add", c.api()), json!({}), ids, move |a| {
            PhotoMode::push(&inbox, &ctx2, Got::AddEnded(act, lost(&a), Box::new(answer(a, album, asked))));
        });
        self.clear_selection();
    }

    /// Share pictures (the selection bar; the open photo's Share can call this too). One picture:
    /// the Drive Share dialog on its file (a link, or named people). Several: a new album holding
    /// them, then that album's Share dialog (named people).
    pub(in crate::home) fn share_photos(&mut self, ctx: &egui::Context, store: &Backend, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        // The Drive Share dialog lives in the web app only (the desktop build is for tests).
        if ids.len() == 1 {
            #[cfg(target_arch = "wasm32")]
            {
                let name = self.pics.iter().find(|p| p.id == ids[0]).map(|p| p.name.clone()).unwrap_or_default();
                crate::share::share_item(ctx, crate::home::panel::share_addresses(&crate::home::Item::File(ids[0].clone()), ""), &name);
            }
        } else {
            let name = share_album_name(ids.len());
            let (inbox, ctx2) = (self.library_inbox.clone(), ctx.clone());
            super::adding::send(ctx, store, "api/photos/albums", json!({ "name": name, "hidden": true }), ids, move |a| {
                let got = match a {
                    Ok((200, b)) => Got::ShareNew(serde_json::from_slice(&b).unwrap_or_default()),
                    a => answer(a, Card::default(), 0),
                };
                PhotoMode::push(&inbox, &ctx2, got);
            });
        }
        self.clear_selection();
    }

    /// The album made for a shared selection is back: open its Share dialog.
    pub(super) fn share_new(&mut self, ctx: &egui::Context, store: &Backend, v: &Json) {
        let Some(id) = v["id"].as_str() else { return };
        let c = Card { id: id.to_string(), name: v["name"].as_str().unwrap_or("").to_string(), ..Card::default() };
        self.alb.share.open(ctx, store, &self.library_inbox, &c);
        if let Some(left) = v["left"].as_str() {
            self.say_long(ctx, left.to_string(), None);
        }
        self.alb.changed(ctx, store, &self.library_inbox);
    }

    /// A new album named `name`, with `ids` in it.
    pub(super) fn new_album(&mut self, ctx: &egui::Context, store: &Backend, name: &str, ids: Vec<String>) {
        let (inbox, ctx2, asked) = (self.library_inbox.clone(), ctx.clone(), ids.len() as u64);
        let act = self.begins();
        super::adding::send(ctx, store, "api/photos/albums", json!({ "name": name }), ids, move |a| {
            PhotoMode::push(&inbox, &ctx2, Got::AddEnded(act, lost(&a), Box::new(answer(a, Card::default(), asked))));
        });
        self.clear_selection();
    }

    /// An action is on its way: from now on Undo is for it. Returns its number, for [`Out::Ended`].
    pub(super) fn begins(&mut self) -> u64 {
        let act = self.new_act();
        self.out.push(Out::Begins(act));
        act
    }

    /// The next action's number in Photos.
    pub(in crate::home) fn new_act(&mut self) -> u64 {
        self.acts += 1;
        self.acts
    }

    /// The server added pictures to an album (action `act`): the note, and the album list again.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn added(
        &mut self,
        ctx: &egui::Context,
        store: &Backend,
        act: u64,
        c: Card,
        n: u64,
        there: u64,
        ids: Vec<String>,
        more: Option<String>,
    ) {
        let text = added_text(&c.name, n, there);
        self.used(store, &c.id);
        let undo = !ids.is_empty();
        let steps = if undo { vec![crate::home::undo::Step::AlbumAdd { album: c.key(), ids }] } else { Vec::new() };
        self.out.push(Out::Ended(act, format!("Added to {}", c.name), steps));
        match more {
            Some(m) => self.say_long(ctx, super::share::with_note(&text, &m), Some(c)),
            None => self.say(ctx, text, Some(c)),
        }
        if let Some(note) = &mut self.pick.note {
            note.undo = undo.then_some(act);
        }
        self.alb.changed(ctx, store, &self.library_inbox);
    }

    fn recent(&mut self, store: &Backend) -> &mut Vec<String> {
        self.pick
            .recent
            .get_or_insert_with(|| store.setting(RECENT_KEY).unwrap_or_default().split(',').filter(|x| !x.is_empty()).map(str::to_string).collect())
    }

    /// Album `id` was just used: first under Recent.
    fn used(&mut self, store: &Backend, id: &str) {
        let r = self.recent(store);
        r.retain(|x| x != id);
        r.insert(0, id.to_string());
        r.truncate(RECENT * 2);
        let v = r.join(",");
        store.set_setting(RECENT_KEY, &v);
    }

    /// The bar that replaces the top bar while pictures are selected.
    pub(super) fn sel_bar_ui(&mut self, ui: &mut Ui, store: &Backend) {
        let ctx = ui.ctx().clone();
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            if house::close_button(ui) {
                chosen = Some(None);
            }
            let n = self.alb.selected.len();
            // What nearly every action leaves out. The Bin leaves out the ones I may only view too, and says so.
            let marks = self.ticked_marks();
            let look = match marks.0 {
                0 => String::new(),
                look if look == n => " \u{b7} only to look at".to_string(),
                look => format!(" \u{b7} {look} only to look at"),
            };
            ui.label(RichText::new(format!("{n} selected{look}")).size(house::BODY).strong().color(theme::text()));
            ui.add_space(house::L);
            let all = ui.add(house::quiet("Select all"));
            house::target(&ctx, "photos:sel:select-all", all.rect);
            if all.clicked() {
                chosen = Some(Some(Act::SelectAll));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = house::S;
                let mut rows = sel_rows(self.open_album().is_some());
                if !self.in_library() {
                    rows.retain(|(act, _, _, _)| *act != Act::AddTo);
                }
                rows.retain(|(act, _, _, _)| self.offers_to(marks, *act));
                let more = house::icon_button(ui, "more_vert", "More", false);
                house::target(&ctx, "photos:sel:more", more.rect);
                // Card 607: on a person's page also "Sam isn't in these…".
                let not_in = self.not_in_these();
                egui::Popup::menu(&more).show(|ui| {
                    house::menu(ui, house::fit_width(ui, not_in.as_deref(), true).max(220.0));
                    for &(act, icon, label, _) in rows.iter().filter(|r| !r.3) {
                        if house::menu_row(ui, Some(icon), label, "", true) {
                            chosen = Some(Some(act));
                        }
                    }
                    if let Some(label) = &not_in {
                        house::menu_sep(ui);
                        if super::people::menu_row_at(ui, &ctx, "close", label, "people:photos-not") {
                            self.ask_not_in_these();
                        }
                    }
                });
                for &(act, icon, label, _) in rows.iter().filter(|r| r.3).rev() {
                    let r = ui.add(house::quiet_with(Some(icon), label, false));
                    house::target(&ctx, &format!("photos:sel:{}", label.to_lowercase().replace(' ', "-")), r.rect);
                    if r.clicked() {
                        chosen = Some(Some(act));
                    }
                }
            });
        });
        match chosen {
            Some(None) => self.clear_selection(),
            Some(Some(act)) => {
                let ids = self.selection();
                self.act(&ctx, store, act, ids, None);
            }
            None => {}
        }
    }

    /// "Add photos" in the open album: lists the whole library to choose from.
    pub(super) fn open_picker(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(album) = self.open_album() else { return };
        // The whole library the person may see: an album gathers pictures from any folder, and an
        // Editor's Drive home has Photos switched off, so `folder=<home>` would come back empty.
        // Card 346: the months first (a few bytes), then a month at a time as the grid is scrolled.
        let (tz, _) = super::timeline::here_now();
        self.pick.picker = Some(Picker { album, loading: true, tz, ..Default::default() });
        if let Some(mut p) = self.pick.picker.take() {
            self.picker_more(ctx, store, &mut p);
            self.pick.picker = Some(p);
        }
    }

    /// The dialog, the picker and the note: over everything (the viewer too).
    pub(in crate::home) fn overlays(&mut self, ctx: &egui::Context, store: &Backend) {
        self.dialog_ui(ctx, store);
        self.locked_dialog(ctx, store);
        self.picker_ui(ctx, store);
        self.note_ui(ctx, store);
    }

    fn dialog_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(mut d) = self.pick.dialog.take() else { return };
        let skip = self.open_album().map(|c| c.id);
        let albums: Vec<Card> = self.alb.albums.iter().filter(|c| Some(&c.id) != skip.as_ref()).cloned().collect();
        let recent = self.recent(store).clone();
        // ↑/↓ move over "New album" (row 0) and the albums; Enter picks. The arrows act on the
        // list as it stood, but the list Enter picks from is rebuilt below after the search box
        // takes this frame's typing: fast type + Enter in one frame used to pick from the old list.
        let last = picker_rows(&albums, &recent, &d.search).len();
        let (up, down, enter) =
            ctx.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter)));
        if !d.naming {
            if down {
                d.cursor = (d.cursor + 1).min(last);
            }
            if up {
                d.cursor = d.cursor.saturating_sub(1);
            }
            d.cursor = d.cursor.min(last);
        }
        let mut close = false;
        let (mut into, mut create) = (None, None);
        house::dialog(ctx, "photos_add_to_album", 360.0, "Add to album", Some(&mut close), |ui| {
            if d.naming {
                let r = ui.add(
                    house::field(&mut starbase_design::half_written::WindowField(&mut d.text), house::BODY)
                        .hint_text("Album name")
                        .desired_width(f32::INFINITY),
                );
                if !d.focused {
                    r.request_focus();
                    d.focused = true;
                }
                let enter = r.lost_focus() && enter;
                ui.add_space(house::L);
                ui.horizontal(|ui| {
                    let ok = !d.text.trim().is_empty();
                    let b = if ok { house::primary("Create") } else { house::primary_off("Create") };
                    if (ui.add(b).clicked() || enter) && ok {
                        create = Some(d.text.trim().to_string());
                    }
                    if ui.add(house::secondary("Back")).clicked() {
                        d.naming = false;
                        d.focused = false;
                    }
                });
                return;
            }
            let before = d.search.clone();
            let r = ui.add(
                house::field(&mut starbase_design::half_written::Search(&mut d.search), house::BODY)
                    .hint_text("Search albums")
                    .desired_width(f32::INFINITY),
            );
            if !d.focused {
                r.request_focus();
                d.focused = true;
            }
            let rows = picker_rows(&albums, &recent, &d.search);
            // Typing: the first match is the one Enter takes.
            if d.search != before {
                d.cursor = usize::from(!d.search.trim().is_empty() && !rows.is_empty());
            }
            d.cursor = d.cursor.min(rows.len());
            ui.add_space(house::S);
            ui.vertical(|ui| {
                house::menu(ui, 336.0);
                let hl = |ui: &mut Ui, on: bool| {
                    if on {
                        let r = ui.available_rect_before_wrap();
                        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width(), house::ROW_HEIGHT)), 0, theme::menu_hover());
                    }
                };
                hl(ui, d.cursor == 0);
                if house::menu_row(ui, Some("add"), "New album", "", true) || (enter && d.cursor == 0) {
                    d.naming = true;
                    d.focused = false;
                    d.text = d.search.trim().to_string();
                }
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    let mut heading = None;
                    for (k, (c, rec)) in rows.iter().enumerate() {
                        if heading != Some(*rec) {
                            heading = Some(*rec);
                            ui.add_space(house::XS);
                            house::caps(
                                ui,
                                if *rec {
                                    "Recent"
                                } else if d.search.trim().is_empty() {
                                    "All albums"
                                } else {
                                    "Albums"
                                },
                            );
                        }
                        hl(ui, d.cursor == k + 1);
                        let n = format!("{}", c.count);
                        if house::menu_row(ui, Some("photo_library"), &c.name, &n, true) || (enter && d.cursor == k + 1) {
                            into = Some(c.clone());
                        }
                    }
                    if rows.is_empty() {
                        house::note(ui, if albums.is_empty() { "No albums yet." } else { "No album has that name." });
                    }
                });
            });
        });
        if starbase_design::typing::escape_pressed(ctx) {
            close = true;
        }
        if let Some(c) = into {
            self.add_to(ctx, store, &c, d.ids);
        } else if let Some(name) = create {
            self.new_album(ctx, store, &name, d.ids);
        } else if !close {
            self.pick.dialog = Some(d);
        }
    }

    fn picker_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(mut p) = self.pick.picker.take() else { return };
        let have: HashSet<String> = self.pics.iter().map(|x| x.id.clone()).collect();
        let mut close = false;
        let mut add = false;
        let title = format!("Add photos to {}", p.album.name);
        let frame = self.frame;
        let mut cancel = false;
        let mut near_end = false;
        house::dialog(ctx, "photos_add_photos", 4.0 * (PICK_TILE + 4.0) + 24.0, &title, Some(&mut close), |ui| {
            if p.loading {
                house::note(ui, "Loading…");
            } else if p.listed && p.next >= p.months.len() && p.asking.is_none() && p.pics.iter().all(|x| have.contains(&x.id)) {
                house::note(ui, "Every picture here is in the album already.");
            }
            let scrolled = egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let n = p.pics.len();
                    if n == 0 {
                        return;
                    }
                    // Card 350: only the tiles on screen (and a row or two either side) are drawn,
                    // in a grid as tall as with all of them.
                    let (gap, step) = (4.0, PICK_TILE + 4.0);
                    let per = starbase_design::virt::per_row(ui.available_width(), PICK_TILE, gap);
                    let rows = n.div_ceil(per);
                    let size = vec2(n.min(per) as f32 * step - gap, rows as f32 * step - gap);
                    let (grid, _) = ui.allocate_exact_size(size, Sense::hover());
                    let clip = ui.clip_rect();
                    let seen = starbase_design::virt::rows_in(clip.top() - grid.top(), clip.bottom() - grid.top(), step, rows, 2);
                    for i in seen.start * per..(seen.end * per).min(n) {
                        let x = &p.pics[i];
                        // Asked for while on show: a picture let go while it was off screen comes back.
                        self.want_id(ctx, store, &x.id, x.v.as_deref(), SMALL);
                        let t = self.tex.get(&(x.id.clone(), SMALL), frame);
                        // Already in the album: ticked, and can't be taken off here.
                        let locked = have.contains(&x.id);
                        let at = grid.min + vec2((i % per) as f32 * step, (i / per) as f32 * step);
                        let rect = Rect::from_min_size(at, vec2(PICK_TILE, PICK_TILE));
                        let resp = ui.interact(rect, ui.scope_id().with(("picker_tile", i)), Sense::click());
                        house::target(ctx, &format!("picker:tile:{i}"), rect);
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 0, Color32::from_rgb(0xE8, 0xEA, 0xED));
                        if let Some(t) = t {
                            let [w, h] = t.size();
                            painter.image(t.id(), rect, super::cover_uv(w as f32, h as f32), Color32::WHITE);
                        }
                        let on = locked || p.chosen.contains(&x.id);
                        check(&painter, rect, on, true);
                        if locked {
                            painter.rect_filled(rect, 0, Color32::from_white_alpha(110));
                        }
                        let tip = if locked { format!("{}\nAlready in the album", x.name) } else { x.name.clone() };
                        if resp.on_hover_text(tip).clicked() && !locked {
                            if on {
                                p.chosen.retain(|c| c != &x.id);
                            } else {
                                p.chosen.push(x.id.clone());
                            }
                        }
                    }
                });
            });
            // Near the end of what is here (or all of it fits): the next month is asked for.
            near_end = scrolled.state.clamped_offset().y + scrolled.inner_rect.height() + 300.0 >= scrolled.content_size.y;
            // Footer: "N chosen" on the left; Cancel and the main "Add N" at the bottom right.
            let n = p.chosen.len();
            let label = add_label(n);
            house::note(ui, &chosen_text(n));
            match house::actions_gated(ui, &["Cancel", &label], n > 0) {
                Some(0) => cancel = true,
                Some(_) => add = true,
                None => {}
            }
        });
        // The first ones are asked for, and kept, wherever the grid is.
        for x in p.pics.iter().take(120) {
            self.want_id(ctx, store, &x.id, x.v.as_deref(), SMALL);
            self.tex.get(&(x.id.clone(), SMALL), frame);
        }
        if starbase_design::typing::escape_pressed(ctx) {
            close = true;
        }
        close |= cancel;
        if near_end && !close {
            self.picker_more(ctx, store, &mut p);
        }
        if add {
            let ids = std::mem::take(&mut p.chosen);
            self.add_to(ctx, store, &p.album, ids);
        } else if !close {
            self.pick.picker = Some(p);
        }
    }

    /// Asks for the picker's next month, when none is on its way and one is left.
    pub(super) fn picker_more(&self, ctx: &egui::Context, store: &Backend, p: &mut Picker) {
        if p.asking.is_some() || p.listing || ctx.input(|i| i.time) < p.retry_at {
            return;
        }
        if !p.listed {
            p.listing = true;
            let url = format!("api/photos?all=1&months=1&tz={}", p.tz);
            get_or(ctx, store, &self.library_inbox, &url, Got::PickerMonths, |e| Got::PickerFailed(None, e));
            return;
        }
        let Some(m) = p.months.get(p.next).cloned() else { return };
        p.next += 1;
        p.asking = Some(m.clone());
        let url = format!("api/photos?all=1&month={m}&tz={}&sort=taken&desc=1", p.tz);
        let m2 = m.clone();
        get_or(ctx, store, &self.library_inbox, &url, move |v| Got::PickerMonth(m, v), move |e| Got::PickerFailed(Some(m2), e));
    }

    /// A request of the picker failed: the error is shown as before, the grid stays as it is, and
    /// the same request is asked again after a pause (nothing skipped, "Loading…" goes).
    pub(super) fn picker_failed(&mut self, ctx: &egui::Context, m: Option<&str>, e: String) {
        let Some(p) = &mut self.pick.picker else { return };
        match m {
            None => p.listing = false,
            Some(m) if p.asking.as_deref() == Some(m) => {
                p.asking.take();
                p.next = p.next.saturating_sub(1);
            }
            Some(_) => return,
        }
        p.loading = false;
        let pause = retry_pause(p.fails);
        p.fails = p.fails.saturating_add(1);
        p.retry_at = ctx.input(|i| i.time) + pause;
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(pause));
        self.loading = false;
        self.error = Some(e);
    }

    /// The months arrived: the newest one's pictures are asked for at once.
    pub(super) fn take_picker_months(&mut self, ctx: &egui::Context, store: &Backend, v: &Json) {
        let Some(mut p) = self.pick.picker.take() else { return };
        if p.listing {
            p.months = v["months"].as_array().into_iter().flatten().map(|m| m["m"].as_str().unwrap_or("").to_string()).collect();
            p.listing = false;
            p.listed = true;
            p.fails = 0;
            p.loading = !p.months.is_empty();
            self.picker_more(ctx, store, &mut p);
        }
        self.pick.picker = Some(p);
    }

    /// One month's pictures arrived: they join the grid (an answer nobody asked for is dropped).
    pub(super) fn take_picker_month(&mut self, m: &str, v: &Json) {
        if let Some(p) = &mut self.pick.picker
            && p.asking.as_deref() == Some(m)
        {
            p.asking = None;
            p.loading = false;
            p.fails = 0;
            p.pics.extend(Self::parse_pics(v));
        }
    }

    fn note_ui(&mut self, ctx: &egui::Context, store: &Backend) {
        let Some(note) = self.pick.note.clone() else { return };
        let action = if note.undo.is_some() { Some("Undo") } else { note.album.as_ref().map(|_| "Open album") };
        let mut msg = Some(starbase_design::ui::Message {
            second: None,
            text: note.text.clone(),
            action: action.map(str::to_string),
            owner: "photos".into(),
            until: note.until,
        });
        let out = starbase_design::ui::message_bar(ctx, crate::theme::look(), &mut msg);
        house::name_message_targets(ctx, &out);
        let open = out.action_clicked && note.undo.is_none();
        let closed = out.closed || msg.is_none();
        if out.action_clicked && note.undo.is_some() {
            self.pick.note = None;
            self.out.push(Out::Undo(note.undo));
            return;
        }
        if let (Some(n), Some(m)) = (self.pick.note.as_mut(), msg) {
            n.until = m.until;
        }
        if open && let Some(c) = note.album {
            self.pick.note = None;
            self.open_album_card(ctx, store, c);
        } else if closed {
            self.pick.note = None;
        }
    }

    /// Goes to Albums and opens `c` (the note's "Open album").
    pub(super) fn open_album_card(&mut self, ctx: &egui::Context, store: &Backend, c: Card) {
        self.viewer = None;
        self.editor = None;
        self.go(Tab::Albums);
        let c = self.alb.albums.iter().find(|x| x.id == c.id).cloned().unwrap_or(c);
        self.open_card(ctx, store, c);
    }
}

impl PhotoMode {
    /// A dialog of Photos' has the keys (the Drive's own keys wait).
    pub(in crate::home) fn pick_busy(&self) -> bool {
        self.pick.dialog.is_some() || self.pick.picker.is_some()
    }
}

/// The test hook (TESTING.md): the same paths as the mouse.
#[cfg(any(test, target_arch = "wasm32"))]
impl Pick {
    pub(super) fn test_state(&self) -> Json {
        json!({
            "anchor": self.anchor,
            "dialog": self.dialog.as_ref().map(|d| json!({"ids": d.ids, "naming": d.naming, "text": d.text, "search": d.search, "cursor": d.cursor})),
            "picker": self.picker.as_ref().map(|p| json!({"album": p.album.id, "loading": p.loading, "count": p.pics.len(), "chosen": p.chosen, "ids": p.pics.iter().map(|x| &x.id).collect::<Vec<_>>(), "add": add_label(p.chosen.len())})),
            "note": self.note.as_ref().map(|n| json!({"text": n.text, "album": n.album.as_ref().map(|c| &c.id)})),
            "recent": self.recent,
        })
    }
}

#[cfg(target_arch = "wasm32")]
impl PhotoMode {
    /// `home:photos:click` {index, box, shift, ctrl}, `home:photos:menu` {index, act: open, addto,
    /// favourite, download, info, delete, remove}, `home:photos:bar` {act (+ selectall)},
    /// `home:photos:addto` {album} or {new: name}, `home:photos:picker` {open | choose: [index] | add},
    /// `home:photos:note:open`.
    pub(in crate::home) fn pick_test(&mut self, ctx: &egui::Context, store: &Backend, id: &str, p: &Json) -> Result<(), String> {
        let flag = |k: &str| p.get(k).and_then(Json::as_bool).unwrap_or(false);
        let index = || p.get("index").and_then(Json::as_u64).map(|i| i as usize).ok_or("index is missing");
        let act = || -> Result<Act, String> {
            Ok(match p.get("act").and_then(Json::as_str).unwrap_or("") {
                "open" => Act::Open,
                "addto" => Act::AddTo,
                "favourite" => Act::Favourite,
                "download" => Act::Download,
                "copy" => Act::Copy,
                "copytomine" => Act::CopyToMine,
                "info" => Act::Info,
                "delete" => Act::Delete,
                "lock" => Act::Lock,
                "unlock" => Act::Unlock,
                "remove" => Act::Remove,
                "selectall" => Act::SelectAll,
                a => return Err(format!("unknown act `{a}`")),
            })
        };
        match id {
            "home:photos:click" => {
                let i = index()?;
                if i >= self.pics.len() {
                    return Err("no such picture".into());
                }
                self.clicked(i, flag("box"), flag("shift"), flag("ctrl"));
            }
            "home:photos:menu" => {
                let i = index()?;
                let ids: Vec<String> = self.pics.iter().map(|x| x.id.clone()).collect();
                let t = targets(&mut self.alb.selected, &mut self.pick.anchor, &ids, i);
                let a = act()?;
                if a == Act::Remove && self.open_album().is_none() {
                    return Err("Remove from album is only in an album".into());
                }
                self.act(ctx, store, a, t, Some(i));
            }
            "home:photos:bar" => {
                let ids = self.selection();
                self.act(ctx, store, act()?, ids, None);
            }
            "home:photos:addto" => {
                let d = self.pick.dialog.take().ok_or("Add to album isn't open")?;
                if let Some(n) = p.get("new").and_then(Json::as_str) {
                    self.new_album(ctx, store, n, d.ids);
                } else {
                    let k = p.get("album").and_then(Json::as_str).unwrap_or("");
                    let c = self.alb.albums.iter().find(|c| c.id == k || c.name == k).cloned().ok_or("no such album")?;
                    self.add_to(ctx, store, &c, d.ids);
                }
            }
            "home:photos:picker" => {
                if flag("open") {
                    self.open_picker(ctx, store);
                } else if flag("add") {
                    let mut pk = self.pick.picker.take().ok_or("the picker isn't open")?;
                    let ids = std::mem::take(&mut pk.chosen);
                    self.add_to(ctx, store, &pk.album, ids);
                } else {
                    let have: HashSet<String> = self.pics.iter().map(|x| x.id.clone()).collect();
                    let pk = self.pick.picker.as_mut().ok_or("the picker isn't open")?;
                    for i in p.get("choose").and_then(Json::as_array).into_iter().flatten().filter_map(Json::as_u64) {
                        let x = pk.pics.get(i as usize).ok_or("no such picture")?;
                        if !have.contains(&x.id) && !pk.chosen.contains(&x.id) {
                            pk.chosen.push(x.id.clone());
                        }
                    }
                }
            }
            "home:photos:note:open" => {
                let c = self.pick.note.take().and_then(|n| n.album).ok_or("no note with an album")?;
                self.open_album_card(ctx, store, c);
            }
            _ => return Err(format!("unknown command `{id}`")),
        }
        Ok(())
    }
}

/// The name of the album made to share several pictures.
pub(super) fn share_album_name(n: usize) -> String {
    format!("Shared {n} photos")
}

/// The server's answer to an add or a new album, as an `Added` (or the error).
/// No word from the server itself: the change may have been made.
pub(super) fn lost(a: &Result<(u16, Vec<u8>), String>) -> bool {
    a.as_ref().map_or_else(|e| e != FOREIGN, |(s, _)| crate::home::undo::lost(*s))
}

/// `c`: the album as it is known here (a new one: nothing yet); its id and name are the answer's.
fn answer(a: Result<(u16, Vec<u8>), String>, c: Card, asked: u64) -> Got {
    match a {
        Ok((200, b)) => {
            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
            let n = v["added"].as_u64().or(v["count"].as_u64()).unwrap_or(0);
            let id = v["id"].as_str().map_or(c.id, str::to_string);
            let name = v["name"].as_str().map_or(c.name, str::to_string);
            let ids = v["ids"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
            let there = v["there"].as_u64().unwrap_or(asked.saturating_sub(n));
            // What was left out and why, then what the album's people see of the rest.
            let note = [&v["left"], &v["note"]].into_iter().filter_map(Json::as_str).map(str::to_string);
            let note = note.reduce(|a, b| super::share::with_note(&a, &b));
            Got::Added(Card { id, name, ..c }, n, there, ids, note)
        }
        Ok((s, b)) => {
            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
            Got::Error(v["error"].as_str().map_or(format!("The server said {s}."), str::to_string))
        }
        Err(e) => Got::Error(e),
    }
}

/// The round checkbox at a square's top left: white ring when off, blue tick when on.
pub(super) fn check(painter: &egui::Painter, rect: Rect, on: bool, show: bool) {
    if on {
        painter.rect_filled(rect, 0, Color32::from_rgba_unmultiplied(0x1A, 0x73, 0xE8, 60));
    }
    if !(on || show) {
        return;
    }
    let c = box_rect(rect).center();
    painter.circle(c, 10.0, if on { super::super::ACCENT } else { Color32::from_black_alpha(60) }, egui::Stroke::new(1.5, Color32::WHITE));
    if on {
        painter.text(c, egui::Align2::CENTER_CENTER, "✔", egui::FontId::proportional(14.0), Color32::WHITE);
    }
}

/// Where a square's checkbox takes clicks.
pub(super) fn box_rect(rect: Rect) -> Rect {
    Rect::from_center_size(rect.left_top() + vec2(16.0, 16.0), vec2(28.0, 28.0))
}

/// Downloads the pictures: one picture as the plain original, several as ONE .zip (the server's
/// `api/zip`, as in Drive).
pub(super) fn download_all(ctx: &egui::Context, store: &Backend, inbox: &Inbox, ids: &[String]) {
    match download_how(ids) {
        Download::Link(href) => download(&href),
        // Card 331 B10: the ids go in a POST body, never in the address (thousands don't fit).
        Download::Post(files) => {
            let (inbox, ctx2) = (inbox.clone(), ctx.clone());
            crate::home::ask_download(store, ctx, files, Vec::new(), move |why| PhotoMode::push(&inbox, &ctx2, Got::Error(why)));
        }
    }
}

/// How a download goes out: one picture as a plain link, several as a form POST to `api/zip`.
#[derive(Debug, PartialEq)]
enum Download {
    Link(String),
    Post(Vec<String>),
}

fn download_how(ids: &[String]) -> Download {
    match ids {
        [one] => Download::Link(format!("api/files/{one}")),
        _ => Download::Post(ids.to_vec()),
    }
}

/// Starts a download of `href` (the server sends it as an attachment): an `<a download>` click.
fn download(href: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        if let Some(doc) = web_sys::window().and_then(|w| w.document())
            && let Ok(a) = doc.create_element("a")
            && let Ok(a) = a.dyn_into::<web_sys::HtmlAnchorElement>()
        {
            a.set_href(href);
            a.set_download("");
            a.click();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = href;
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Card 127 step 10: Share sits in the selection bar's More menu; guests can't share; several pictures
    /// go out as a named album.
    #[test]
    fn the_selection_bar_shares() {
        assert!(sel_rows(false).iter().any(|r| r.0 == Act::Share && !r.3));
        assert!(!guest_may(Act::Share, true));
        assert_eq!(share_album_name(3), "Shared 3 photos");
    }
    /// Rendered: typing an album name and Enter in ONE frame adds to THAT album (the list Enter
    /// picked from used to be last frame's, so "Trip" + Enter took the first album of all).
    #[test]
    fn kittest_typing_and_enter_in_one_frame_picks_the_typed_album() {
        let store = Backend::default();
        let mut p = PhotoMode::default();
        let a = |id: &str, name: &str| Card { id: id.into(), name: name.into(), count: 1, ..Default::default() };
        p.alb.albums = vec![a("a1", "Beach"), a("a2", "Garden"), a("a3", "Trip")];
        p.pick.recent = Some(vec![]);
        p.pick.dialog = Some(Dialog { ids: vec!["x".into()], ..Default::default() });
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .build_ui_state(move |ui, p: &mut PhotoMode| p.dialog_ui(&ui.ctx().clone(), &store), p);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        theme::install(&h.ctx);
        h.run_steps(3);
        assert!(h.state().pick.dialog.is_some());
        h.event(egui::Event::Text("Trip".into()));
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert!(h.state().pick.dialog.is_none(), "Enter closed the picker");
        assert_eq!(h.state().pick.recent.as_ref().and_then(|r| r.first()).map(String::as_str), Some("a3"));
    }
    /// The picker footer: greyed "Add" at 0, then "Add N" and a count line.
    #[test]
    fn the_picker_footer_counts_the_choice() {
        assert_eq!(add_label(0), "Add");
        assert_eq!(add_label(1), "Add 1");
        assert_eq!(add_label(3), "Add 3");
        assert_eq!(chosen_text(1), "1 picture chosen");
        assert_eq!(chosen_text(2), "2 pictures chosen");
    }
    /// The selection bar shows four commands; the rest (Share, Remove from album, Info) are under More.
    #[test]
    fn the_selection_bar_shows_four_then_more() {
        for in_album in [false, true] {
            let rows = sel_rows(in_album);
            let shown: Vec<_> = rows.iter().filter(|r| r.3).map(|r| r.2).collect();
            assert_eq!(shown, ["Add to album", "Favourite", "Download", "Move to bin"]);
            let more: Vec<_> = rows.iter().filter(|r| !r.3).map(|r| r.2).collect();
            assert_eq!(more, if in_album { vec!["Share", "Remove from album", "Info"] } else { vec!["Share", "Info"] });
            for r in rows {
                assert!(crate::icons::icon(r.1).is_some(), "{}", r.1);
            }
        }
    }

    fn ids(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("p{i}")).collect()
    }

    fn set(v: &[&str]) -> HashSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// Every kind of click, from a given selection and anchor: what it does and what's left selected.
    #[test]
    fn several_pictures_download_as_one_zip() {
        assert_eq!(download_how(&ids(1)), Download::Link("api/files/p0".into()));
        assert_eq!(download_how(&ids(3)), Download::Post(vec!["p0".into(), "p1".into(), "p2".into()]));
        // 5,000 pictures: all of them go, none in an address.
        assert!(matches!(download_how(&ids(5000)), Download::Post(v) if v.len() == 5000));
    }

    #[test]
    fn clicks_select_like_google_photos() {
        // (selected before, anchor, square, on_box, shift, ctrl) → (result, selected after, anchor after)
        type Row = (&'static [&'static str], Option<&'static str>, usize, bool, bool, bool, Click, &'static [&'static str], Option<&'static str>);
        let rows: &[Row] = &[
            // Plain click, nothing selected: opens; nothing changes.
            (&[], None, 2, false, false, false, Click::Open, &[], None),
            // The checkbox selects, and starts a range there.
            (&[], None, 2, true, false, false, Click::Picked, &["p2"], Some("p2")),
            // Ctrl-click toggles on, and off.
            (&[], None, 1, false, false, true, Click::Picked, &["p1"], Some("p1")),
            (&["p1", "p3"], Some("p3"), 1, false, false, true, Click::Picked, &["p3"], Some("p1")),
            // While something is selected, a plain click toggles (it never opens).
            (&["p0"], Some("p0"), 4, false, false, false, Click::Picked, &["p0", "p4"], Some("p4")),
            (&["p0", "p4"], Some("p4"), 4, false, false, false, Click::Picked, &["p0"], Some("p4")),
            // The checkbox on a selected square takes it off.
            (&["p2"], Some("p2"), 2, true, false, false, Click::Picked, &[], Some("p2")),
            // Shift adds the range from the anchor, forwards and backwards, keeping the anchor.
            (&["p1"], Some("p1"), 4, false, true, false, Click::Picked, &["p1", "p2", "p3", "p4"], Some("p1")),
            (&["p4"], Some("p4"), 2, false, true, false, Click::Picked, &["p2", "p3", "p4"], Some("p4")),
            (&["p0", "p5"], Some("p5"), 3, false, true, false, Click::Picked, &["p0", "p3", "p4", "p5"], Some("p5")),
            // Shift with no anchor (or one no longer listed) picks just that square.
            (&[], None, 3, false, true, false, Click::Picked, &["p3"], Some("p3")),
            (&[], Some("gone"), 3, false, true, false, Click::Picked, &["p3"], Some("p3")),
            // Past the end: nothing happens.
            (&["p1"], Some("p1"), 99, false, false, false, Click::Picked, &["p1"], Some("p1")),
        ];
        let list = ids(6);
        for (k, (before, anchor, i, on_box, shift, ctrl, want, after, want_anchor)) in rows.iter().enumerate() {
            let mut sel = set(before);
            let mut a = anchor.map(str::to_string);
            let got = click(&mut sel, &mut a, &list, *i, *on_box, *shift, *ctrl);
            assert_eq!(got, *want, "row {k}");
            assert_eq!(sel, set(after), "row {k}");
            assert_eq!(a.as_deref(), *want_anchor, "row {k}");
        }
    }

    #[test]
    fn right_click_acts_on_the_selection_or_just_that_picture() {
        let list = ids(5);
        // In the selection: all of it, in grid order; the selection stays.
        let (mut sel, mut a) = (set(&["p3", "p1"]), Some("p3".to_string()));
        assert_eq!(targets(&mut sel, &mut a, &list, 1), ["p1", "p3"]);
        assert_eq!(sel, set(&["p1", "p3"]));
        // Outside it: that picture alone becomes the selection.
        assert_eq!(targets(&mut sel, &mut a, &list, 4), ["p4"]);
        assert_eq!((sel, a.as_deref()), (set(&["p4"]), Some("p4")));
        // Nothing selected: the same.
        let (mut sel, mut a) = (HashSet::new(), None);
        assert_eq!(targets(&mut sel, &mut a, &list, 0), ["p0"]);
    }

    /// Every menu row, in and out of an album: label, icon that exists, and order.
    #[test]
    fn the_menu_has_every_command() {
        for (in_album, want) in [
            (
                false,
                vec![
                    "Open",
                    "Copy to my files…",
                    "Add to album…",
                    "Favourite",
                    "Download",
                    "Copy",
                    "Rotate left",
                    "Rotate right",
                    "Info",
                    "Move to Locked folder…",
                    "Move to bin",
                ],
            ),
            (
                true,
                vec![
                    "Open",
                    "Copy to my files…",
                    "Add to album…",
                    "Favourite",
                    "Download",
                    "Copy",
                    "Rotate left",
                    "Rotate right",
                    "Info",
                    "Remove from album",
                    "Move to Locked folder…",
                    "Move to bin",
                ],
            ),
        ] {
            let rows = menu_rows(in_album, false);
            assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>(), want);
            for (act, icon, label) in rows {
                assert!(crate::icons::icon(icon).is_some(), "{label}: no icon `{icon}`");
                assert_eq!(act == Act::Remove, label == "Remove from album");
            }
        }
    }

    #[test]
    fn the_server_answer_becomes_the_note() {
        let ok = |b: Json| answer(Ok((200, b.to_string().into_bytes())), Card { id: "a1".into(), name: "Trip".into(), ..Card::default() }, 4);
        // An add: "added" counts only the new ones.
        match ok(json!({"id": "a1", "name": "Trip", "count": 5, "added": 2})) {
            Got::Added(c, n, there, _, None) => assert_eq!((c.id.as_str(), c.name.as_str(), n, there), ("a1", "Trip", 2, 2)),
            _ => panic!("not added"),
        }
        // What the server left out was not "already there"; its sentences come in one note.
        match ok(json!({"id": "a1", "name": "Trip", "added": 2, "there": 1, "left": "One stays out.", "note": "Sam sees less."})) {
            Got::Added(_, 2, 1, _, Some(note)) => assert_eq!(note, "One stays out. Sam sees less."),
            _ => panic!("not added"),
        }
        // A new album: its count is how many went in.
        match answer(Ok((200, json!({"id": "b2", "name": "New", "count": 3}).to_string().into_bytes())), Card::default(), 3) {
            Got::Added(c, n, _, _, None) => assert_eq!((c.id.as_str(), c.name.as_str(), n), ("b2", "New", 3)),
            _ => panic!("not added"),
        }
        match answer(Ok((400, br#"{"error":"Too many"}"#.to_vec())), Card::default(), 1) {
            Got::Error(e) => assert_eq!(e, "Too many"),
            _ => panic!("not an error"),
        }
    }

    /// Guests in a shared album: Viewers only open and look; Editors may also remove.
    #[test]
    fn a_guest_gets_only_what_the_album_pass_allows() {
        let shown = |edit: bool| menu_rows(true, false).into_iter().filter(|r| guest_may(r.0, edit)).map(|r| r.2).collect::<Vec<_>>();
        assert_eq!(shown(false), ["Open", "Info"]);
        assert_eq!(shown(true), ["Open", "Info", "Remove from album"]);
    }

    fn card(id: &str, name: &str) -> Card {
        Card { id: id.into(), name: name.into(), ..Default::default() }
    }

    #[test]
    fn the_picker_lists_recent_then_a_to_z_and_searches() {
        let all = [card("1", "whitby 2026"), card("2", "Beach"), card("3", "Zoo"), card("4", "Cats"), card("5", "Walks")];
        let names = |v: Vec<(Card, bool)>| v.into_iter().map(|(c, r)| format!("{}{}", c.name, if r { "*" } else { "" })).collect::<Vec<_>>();
        // (recent, search) → rows (* = under Recent)
        let rows: &[(&[&str], &str, &[&str])] = &[
            (&[], "", &["Beach", "Cats", "Walks", "whitby 2026", "Zoo"]),
            (&["3", "1"], "", &["Zoo*", "whitby 2026*", "Beach", "Cats", "Walks"]),
            // A forgotten (deleted) album in Recent is skipped.
            (&["gone", "2"], "", &["Beach*", "Cats", "Walks", "whitby 2026", "Zoo"]),
            // Search: any case, anywhere in the name, A–Z, no Recent heading.
            (&["3"], "WH", &["whitby 2026"]),
            (&["3"], "a", &["Beach", "Cats", "Walks"]),
            (&[], "nothing", &[]),
        ];
        for (recent, q, want) in rows {
            let recent: Vec<String> = recent.iter().map(|s| s.to_string()).collect();
            assert_eq!(names(picker_rows(&all, &recent, q)), *want, "recent {recent:?} search {q:?}");
        }
        // At most RECENT under Recent.
        let recent: Vec<String> = ["1", "2", "3", "4", "5"].iter().chain(&["1"]).map(|s| s.to_string()).collect();
        assert_eq!(picker_rows(&all, &recent, "").iter().filter(|r| r.1).count(), RECENT);
    }

    #[test]
    fn the_note_says_what_was_already_there() {
        for (added, there, want) in [
            (3, 0, "Added 3 to Trip"),
            (1, 0, "Added 1 to Trip"),
            (0, 1, "That picture was already in Trip"),
            (0, 4, "All 4 were already in Trip"),
            (2, 1, "2 added to Trip, 1 was already there"),
            (3, 2, "3 added to Trip, 2 were already there"),
            (0, 0, "Nothing was added to Trip"),
        ] {
            assert_eq!(added_text("Trip", added, there), want);
        }
    }
}
