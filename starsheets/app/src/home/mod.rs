//! The home screen (StarSheets opened without a file), like Google Sheets' and Drive's: a folder
//! tree on the left (My files, Shared with me, Recent, Starred, Bin, and for the server's owner
//! Everyone's files), and the folders and spreadsheets of the chosen place on the right, as cards
//! with a preview picture or as a list. Everything is organised here: new spreadsheets and
//! folders, uploading (the New button, or dropping files on the page), opening, renaming, starring,
//! sharing (files and folders), copying, moving (drag onto a folder, the tree or the path; or cut
//! and paste) and the bin. Moving something into another person's folder makes it theirs, so the
//! app asks first.
//!
//! Server: crates/server (GET /api/files lists what you may see, with owner, role, stars and when
//! you opened each file; /api/files/ID/thumb is the preview picture).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use egui::{Align2, Color32, FontId, Key, Rect, RichText, Sense, Stroke, Ui, vec2};
use serde_json::Value as Json;

use crate::house;
use crate::store::{Backend, Method, enc};
use crate::theme;
use starbase_design::browser_file::{FOREIGN, no_answer, ours};
use starbase_design::page_dark;
use starbase_design::ui::new_dialog::NewKind;

mod actions;
mod activity;
mod appurl;
mod audioface;
pub(crate) mod backup_notice;
#[cfg(test)]
mod backup_notice_tests;
mod batch;
#[cfg(test)]
mod batch_tests;
mod bigmove;
#[cfg(test)]
mod bigmove_tests;
mod bin;
#[cfg(test)]
mod bin_tests;
#[cfg(test)]
mod binned_tests;
mod chosen_folder;
#[cfg(test)]
mod chosen_folder_tests;
#[cfg(test)]
mod clip_mark_tests;
#[cfg(test)]
mod copy_left_tests;
#[cfg(test)]
mod disk_full_tests;
mod drive_move;
#[cfg(test)]
mod drive_move_tests;
#[cfg(test)]
mod drive_windows_tests;
mod drives;
#[cfg(test)]
mod drives_tests;
#[cfg(test)]
mod error_line_tests;
mod filepreview;
mod filters;
mod folder_upload;
mod folderwatch;
#[cfg(test)]
mod foreign_answer_tests;
#[cfg(test)]
mod grid_order_tests;
#[cfg(test)]
mod group_tests;
mod grouping;
mod header;
mod history;
#[cfg(test)]
mod holds_work_tests;
#[cfg(test)]
mod hookgate_tests;
mod input;
mod items;
#[cfg(target_arch = "wasm32")]
mod kanban;
mod kanban_bar;
#[cfg(test)]
mod kanban_bar_tests;
mod kanban_bin;
#[cfg(test)]
mod kanban_columns_tests;
#[cfg(test)]
mod kanban_fields_tests;
mod kanban_fields_window;
#[cfg(test)]
mod kanban_fields_window_tests;
mod kanban_model;
#[cfg(test)]
mod kanban_new_card_tests;
mod kanban_open;
#[cfg(test)]
mod kanban_open_tests;
#[cfg(test)]
mod kanban_other_person_tests;
#[cfg(test)]
mod kanban_random_tests;
mod kanban_save;
mod kanban_spell;
#[cfg(test)]
mod kanban_tags_tests;
mod kanban_tags_ui;
#[cfg(test)]
mod kanban_undo_tests;
mod photo_bin;
mod photo_copy;
pub(crate) use kanban_tags_ui::TAG_LIST;
#[cfg(test)]
mod kinds_tests;
mod leave;
#[cfg(test)]
mod legacy_docs_tests;
mod listing;
#[cfg(test)]
mod listing_index_tests;
#[cfg(test)]
mod listing_tests;
mod musicbar;
mod newfile;
mod notes;
#[cfg(test)]
mod page_dark_tests;
#[cfg(test)]
mod page_keys_tests;
mod photo_edit;
#[cfg(test)]
mod photo_tree_tests;
mod photos;
#[cfg(test)]
mod photos_drive_tests;
#[cfg(test)]
mod photos_first_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod pointer_tests;
mod share_notices;
#[cfg(test)]
mod sharedpage_tests;
#[cfg(test)]
mod sharedpath_tests;
pub(in crate::home) mod upload_batch;
#[cfg(target_arch = "wasm32")]
pub(crate) use photos::decode_web;
#[cfg(target_arch = "wasm32")]
pub(crate) use photos::said;
/// "Scan for new photos now", run by Settings > Photos (account.rs).
#[cfg(target_arch = "wasm32")]
pub(crate) use photos::scan::ScanNow as PhotosScan;
mod dropped;
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use dropped::DropTo;
mod animated;
mod commands;
#[cfg(test)]
mod cut_menu_tests;
#[cfg(test)]
pub(crate) mod driver;
#[cfg(test)]
mod folder_date_tests;
#[cfg(test)]
mod folderwatch_tests;
#[cfg(test)]
mod frame_for_test;
#[cfg(test)]
mod frame_for_test_tests;
#[cfg(test)]
mod new_folder_tests;
mod panel;
#[cfg(test)]
mod panel_question_tests;
#[cfg(test)]
mod panel_tests;
#[cfg(test)]
mod reconnect_tests;
#[cfg(test)]
mod refresh_coalesce_tests;
#[cfg(test)]
mod role_fail_closed_tests;
mod search;
#[cfg(test)]
mod search_tests;
mod sharing;
mod sidebar;
#[cfg(test)]
mod sidebar_lazy_tests;
#[cfg(test)]
mod sort_pages_tests;
mod stars;
#[cfg(test)]
mod stars_tests;
#[cfg(test)]
mod state_keys_tests;
#[cfg(test)]
mod storage_words_tests;
#[cfg(any(test, target_arch = "wasm32"))]
mod test;
pub(crate) mod textpreview;
#[cfg(test)]
mod today_tests;
#[cfg(test)]
mod typed_list_tests;
mod undo;
#[cfg(test)]
mod undo_jobs_tests;
#[cfg(test)]
mod upload_arrives_tests;
#[cfg(test)]
mod upload_leave_tests;
#[cfg(test)]
mod upload_pause_tests;
mod video;
mod viewer;
mod viewopts;

const LEFT: f32 = 256.0;
const TOP: f32 = 64.0;
const CARD_W: f32 = 216.0;
const CARD_H: f32 = 196.0;
const PIC_H: f32 = 144.0;
/// Height of a card's second text line (date / owner), dropped when dates are off.
const SUB_H: f32 = 16.0;
const CHIP_H: f32 = 48.0;
const ROW: f32 = 40.0;
/// Starbase Drive's accent: Google Drive's blue (drop targets, dialog buttons), not Sheets' green.
/// Keep the Locked implementation and stored data while its browser controls are retired.
pub(crate) const LOCKED_PHOTOS_VISIBLE: bool = !cfg!(target_arch = "wasm32");

const ACCENT: Color32 = house::BLUE;
/// Preview pictures fetched at once.
const THUMBS_AT_ONCE: usize = 4;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Item {
    File(String),
    Folder(chosen_folder::Dir),
}

#[derive(Clone, Debug, Default)]
struct FileRow {
    id: String,
    name: String,
    folder: String,
    modified: i64,
    size: u64,
    version: String,
    owner: String,
    role: String,
    starred: bool,
    shared: bool,
    /// My own active share of it (None: not mine, or not shared), for the "Sharing" view.
    sharing: Option<sharing::MyShare>,
    opened: Option<i64>,
    /// Who saved the last change (username), when known.
    changed_by: String,
    /// Who mentioned you in a comment here (username), until you open the file.
    mentioned_by: String,
    /// A notebook's active notes, counted by the server (card 125; Notes is web-only).
    #[allow(dead_code)] // the server still sends it; Notes counts through api/notes now (card 311)
    notes: Option<usize>,
}

#[derive(Clone, Debug, Default)]
struct FolderRow {
    path: String,
    /// The server's id for the folder (card 252: links name a folder by it, never by its path).
    id: String,
    owner: String,
    role: String,
    starred: bool,
    shared: bool,
    sharing: Option<sharing::MyShare>,
    /// The colour you gave it (house::FOLDER_COLOURS), if any.
    colour: Option<Color32>,
    /// The folder's own date (seconds), when the server knows it. What is shown and sorted by is
    /// [`Home::folder_stats`]: the newest file below, else this.
    own_date: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct BinRow {
    name: String,
    original: String,
    deleted: i64,
    folder: bool,
    /// Who put it there (their sign-in name); "" when the server doesn't say.
    by: String,
}

#[derive(Clone, Debug, Default)]
struct Person {
    name: String,
}

/// Where the right-hand side is.
#[derive(Clone, PartialEq, Debug)]
enum View {
    /// A folder in my own space (the path includes the space).
    Mine(String),
    /// Shared with me: the tops (None) or inside a shared folder.
    Shared(Option<String>),
    /// What I'm sharing right now: my files and folders that other people or a link can open.
    Sharing,
    Recent,
    Starred,
    Bin,
    /// Storage used, and my files biggest first.
    Storage,
    /// The server owner's view of every folder ("" = everyone's folders).
    Everyone(String),
    /// A file-type page of the app selector (card 68): every spreadsheet, document or presentation
    /// I can open ("sheet", "doc", "slides", as in the Type chip), newest first, with a New button.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Kind(&'static str),
    /// Card 303: the Shared drives page (every drive I'm in).
    Drives,
    /// Card 303: a folder in a shared drive: (drive id, path `+<id>/…`).
    Drive(String, String),
    /// Card 303: a shared drive's own Bin.
    DriveBin(String),
}

/// From api/usage, in bytes: used by my files, in my bin, free on the disk, the disk's size. None: the server could not read it.
type StorageSizes = (Option<u64>, Option<u64>, Option<u64>, Option<u64>);

enum Reply {
    /// `api/files` (the whole list): the number of the read it answers, how many stars had been
    /// answered when it was asked for (stars.rs), and the list.
    Listed(u64, u64, Json),
    /// The answer to a star: the item's key, what was asked, and how it went (stars.rs).
    Starred(String, bool, Result<(), (u16, String)>),
    /// That read failed (status 0 = no answer, or the server's words; empty = please sign in).
    ListFailed(u64, String),
    /// Card 312 S5b: `api/home-start` (a Photos start: the list's start fields, no tree); Null when
    /// it did not come (the start then waits for the list, as before).
    Started(Json),
    /// An answer about shared drives (card 348 H1c; drives.rs owns its eight kinds).
    Drive(drives::Reply),
    /// `api/share-notices`; None = the GET failed.
    ShareNotices(Option<Vec<starbase_design::ui::share_notice::Notice>>),
    /// `api/backup/notice`; None = the GET failed.
    BackupNotice(Option<Json>),
    /// A notice's DELETE was answered (true = it worked).
    ShareNoticeCleared(starbase_design::ui::share_notice::Notice, bool),
    /// Settings > Folders (`api/library-paths`).
    PhotoPaths(Json),
    /// A Bin's rows, with the read (and so the Bin) they answer; or why it could not be read.
    Bin(bin::BinAsk, Result<Vec<BinRow>, String>),
    /// A Restore or a delete for good in a Bin was refused (the server's words).
    BinRefused(String),
    /// Storage figures: used, in the bin, free on the disk (None: unknown).
    Storage(StorageSizes),
    Refresh,
    /// One answer for a Drive upload file (its id in the batch, saved / already there / failed).
    Uploaded(usize, crate::store::Answer),
    /// Files just picked, and where they go.
    Picked(DropTo, Vec<crate::store::PickedFile>),
    /// The files of a folder just picked, and the folder they go into.
    PickedFolder(String, Vec<crate::store::PickedFile>),
    /// Files picked after Resume.
    Resumed(Vec<crate::store::PickedFile>),
    /// A file on the upload bar was read: its id there, and its bytes.
    Read(usize, crate::store::FileRead),
    /// Upload folder: the answer about a folder to make (which picked folder, its path there).
    FolderMade(usize, String, crate::store::Answer),
    /// A copy was made or runs as a job (the server's answer); `photos`: pasted into the Photos
    /// folder shown, list it again.
    Copied {
        start: bigmove::BigStart,
        answer: Json,
        photos: bool,
    },
    NewFolder(chosen_folder::Dir),
    /// A folder made from the Move to… window's "+ New folder" (its path).
    MoveNewFolder(String),
    /// `api/new` answered (card 293): the new file's (id, name), or the words for the popup.
    /// The answer to `api/new`, with the token of the ask it answers (a late answer to a popup that
    /// was cancelled, or to an older ask, is ignored).
    Made(String, Result<(String, String), String>),
    Thumb(String, String, Option<egui::ColorImage>),
    /// The two pictures of this version aren't both there to repaint one: the nearest as it is (id, key, dark).
    ThumbAsIs(String, String, bool),
    Download(String, Vec<u8>),
    /// Who has access to the item in Details.
    /// Who has the item: the question's number, the item, the answer.
    Access(u64, Item, Json),
    /// A file's Activity list (file id, answer).
    Activity(String, Json),
    /// A file's version history (file id, answer).
    Versions(String, Json),
    /// One request of an undoable action answered: what it did (None: nothing), or why not.
    Did(u64, Result<Option<undo::Step>, String>),
    /// As `Did`, but nothing here can undo it, or its answer was lost: what Ctrl+Z says, the error to show.
    DidForGood(u64, String, Option<String>),
    /// One item of a move answered: (group, its name, result); a refusal is kept to say which stayed.
    DidMove(u64, String, Result<Option<undo::Step>, String>),
    /// The answer for one item of a move was lost: (group, its name, the error).
    MoveLost(u64, String, String),
    /// A many-file job answer (batch.rs).
    Batch(batch::BatchAsk, Result<Json, String>),
    /// A big move between server folders (bigmove.rs): its status, or the answer that started it.
    Big(bigmove::BigAsk, Result<Json, String>),
    /// Which of others' pictures may go to whose Bin (card 586).
    AskBin(Result<Json, String>),
    /// Copies of others' pictures into my own files (photo_copy.rs).
    Copies(photo_copy::CopyAsk, Result<Json, (u16, String)>),
    Moving(bigmove::BigStart, Json),
    /// One request of an undo answered.
    Undone(Result<Option<(String, Option<String>)>, String>),
    /// One part of the look inside the files, or why it failed (search.rs).
    Found(search::Part, Result<Json, String>),
    /// A page before the server answered one request of an undo: that step can be asked for again.
    NotUndone(undo::Step),
    /// One folder inside an extra folder (or a search in it), read when opened.
    Lazy(u64, Json),
    Error(String),
    /// The server refused a copy (its words): the list on screen is not what is there.
    Refused(String),
}

enum Thumb {
    Loading,
    Ready(egui::TextureHandle),
    None,
}

/// The Move to… / Copy to… picker (card #71): what's being moved or copied, and the shared
/// Move to… flow (design `ui::move_file`, card 310), which the editors' folder icon uses too.
struct MoveTo {
    items: Vec<Item>,
    flow: starbase_design::ui::move_file::MoveFlow,
}

/// A move that hands things to someone else, waiting for "Move" in the question.
struct PendingMove {
    items: Vec<Item>,
    to: String,
    owner: String,
}

#[derive(Default)]
pub struct Home {
    #[cfg(target_arch = "wasm32")]
    kanban: Option<kanban::Kanban>,
    /// The board to open: named in the address bar (opened when the file list arrives), or clicked
    /// on the Kanban home (kanban.rs). Only the browser build reads it now that a click on the Kanban
    /// home selects instead of opening (card 354); native builds keep it for the test harness.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pending_board: Option<String>,
    /// Starbase Notes, when a notebook is open or being chosen (notes/).
    #[cfg(target_arch = "wasm32")]
    notes: Option<notes::Notes>,
    /// The notebook named in the address bar, opened when the file list arrives (notes/app.rs).
    #[cfg(target_arch = "wasm32")]
    pending_notes: Option<String>,
    /// Where the files are: the server, or a folder on disk in the desktop app (store.rs).
    store: Backend,
    /// Shown instead of a spreadsheet (the page was opened without ?file=, ?new or ?folder=).
    #[cfg(target_arch = "wasm32")]
    pub active: bool,
    booted: bool,
    /// What Drive's view choices were last read under (`settings_view::stamp`, card 142 S5).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    view_stamp: String,
    inbox: Rc<RefCell<Vec<Reply>>>,
    loading: bool,
    files: Vec<FileRow>,
    folders: Vec<FolderRow>,
    /// The Bin shown, its rows and how its read went (card 446, bin.rs).
    bin: bin::BinList,
    storage: Option<StorageSizes>,
    /// What the owner is told about the backups (card 704, backup_notice.rs).
    backup_notice: backup_notice::BackupNotice,
    /// My own folder ("" without accounts), whether I'm the server's owner, the tops of "Shared
    /// with me", and everyone's names.
    space: String,
    /// Absent before configuration; a configured but missing library has no path.
    photo_library: Option<Option<String>>,
    my_files_library: Option<Option<String>>,
    /// The other folders picked for Photos (Settings > Folders), besides the main one.
    photo_extras: Vec<String>,
    /// The extra folders, read one at a time, and the subfolders switch (card 348 H4, sidebar.rs).
    lazy: sidebar::LazyTree,
    admin: bool,
    accounts: bool,
    shared_folders: Vec<String>,
    /// What each folder in `shared_folders` was given to me as ("view", "edit"), from the share.
    shared_roles: HashMap<String, String>,
    /// Shared drives: the list, the New-drive dialog, Members, Activity and the Leave / Delete question (card 348 H1a).
    drv: drives::DriveState,
    shared_files: Vec<String>,
    people: HashMap<String, Person>,
    /// What the folder title block showed last frame (test hook `tree.head` / `photos.head`).
    head_shown: serde_json::Value,
    view: Option<View>,
    /// Where you were before (Back) and where Back came from (Forward).
    back: Vec<View>,
    forward: Vec<View>,
    expanded: HashSet<String>,
    /// Card 296: the socket that says which open folders changed (see folderwatch.rs).
    folderwatch: folderwatch::FolderWatch,
    /// The left-bar folder tree (card tree, PR 2): expanded rows, "Find a folder", focus.
    ftree: crate::foldertree::Tree,
    list: bool,
    /// List columns and grid cards (viewopts.rs).
    vo: viewopts::ViewOpts,
    /// The sort order (card 348 H6a, listing.rs).
    sort: listing::Sort,
    /// Details: the item shown, and who has access to it (from the server) once known.
    details: Option<(Item, Option<Json>)>,
    /// The panel's tab, its lists and its questions (card 348 H7, panel.rs).
    panel: panel::DetailsPanel,
    /// The search box and the quick finder (card 348 H5, search.rs).
    finder: search::SearchState,
    /// How the grid was last laid out and drawn (card 348 H6b, items.rs).
    grid: items::GridLayout,
    /// The search last sent to the server for text matches.
    asked: String,
    /// The search typed, and when it last changed (ms): the server is asked once it has been
    /// still for `TEXT_ASK_MS` (card 184: not once per key).
    typed: (String, f64),
    /// Bumped whenever the listing (files, folders) or the server's text matches change: the
    /// memo below is keyed on it (card 184).
    listing_gen: u64,
    /// Search results and folder dates/sizes, worked out once and kept until what they are made
    /// from changes (card 184: they were redone for every item drawn, on every frame).
    memo: RefCell<Memo>,
    /// The chips under the search box (filters.rs).
    filters: filters::Filters,
    selected: Vec<Item>,
    anchor: Option<Item>,
    clipboard: Option<(Vec<Item>, bool)>,
    /// Folders chosen in the side menu and the right-click menu (card 535, chosen_folder.rs).
    held: chosen_folder::Held,
    /// The last selection bar action and the names it acted on (test hook, card 250).
    sel_log: Option<(String, Vec<String>)>,
    /// The last Photos paste (test hook): what went where, or why nothing did.
    photo_paste_log: Option<String>,
    /// The Photos paste in progress came from the menu (a refused read then shows the Ctrl+V card).
    photo_paste_menu: bool,
    /// Starbase's own Copy as it was when Paste was asked for in Photos.
    photo_paste_from: Option<(Vec<Item>, bool)>,
    renaming: Option<(Item, String, bool)>,
    /// A folder just made with New folder: shown first until it has been named (then the list
    /// sorts it), as in Drive.
    just_made: Option<String>,
    /// The "+ New" menu (Drive's or Photos') was open in the last frame (test hook).
    new_open: bool,
    /// The shared top bar as last drawn (card 200, test hook `home.top`).
    top_shown: Option<header::TopShown>,
    dragging: Option<Vec<Item>>,
    /// The "Delete forever?" question and which empty page was drawn (card 348 H3c, bin.rs).
    purge: bin::Purge,
    /// Moving files between drives and folders (card 348 H2, drive_move.rs).
    moves: drive_move::MoveState,
    /// The shared New popup (card 293), open from New, a home pill or `?new=`.
    new_popup: Option<newfile::NewPopup>,
    /// A New popup asked for on the command line (`--home --new sheet`), opened on the first frame.
    want_new: Option<String>,
    thumbs: HashMap<String, (String, Thumb)>,
    fetching: usize,
    /// "View as photos" (photos.rs, viewer.rs).
    photos: photos::PhotoMode,
    /// Drive's Upload and Upload folder: one overall progress (upload_batch.rs, shared with Photos).
    uploads: upload_batch::UploadBatch,
    /// The desktop window was asked to close while files were not uploaded yet.
    #[cfg(not(target_arch = "wasm32"))]
    closing: leave::Closing,
    /// Folders picked with "Upload folder" whose files are not all sent off yet.
    folder_jobs: folder_upload::Jobs,
    photo_nav: photos::shell::Navigation,
    /// The file preview over the Drive (filepreview.rs), when open.
    file_preview: Option<filepreview::FilePreview>,
    /// The music bar at the bottom (musicbar.rs): there only once a sound file was opened.
    music: Option<musicbar::MusicBar>,
    /// The rows of the last right-click menu drawn (label, screen rect), for the test hook's real clicks.
    menu_rects: Vec<(String, egui::Rect)>,
    /// What Ctrl+Z undoes, and the "Moved to … Undo" note (undo.rs).
    undo: undo::Undo,
    /// The many-file job on the job bar (card 348 H3b, batch.rs).
    batch: batch::Batches,
    /// The big moves on the job bar and their failure note (card 348 H3a, bigmove.rs).
    big: bigmove::BigMoves,
    /// "Copy to my files" in Photos: its window, its question and the copies' bars.
    copies: photo_copy::Copies,
    bin_asking: photo_bin::Asking,
    /// Card 177 B2: big moves running now (server `moving`): what is moving -> the folder it goes to.
    /// Those items (and all inside) show greyed, "Moving to ...", read-only for everyone.
    moving: HashMap<String, String>,
    error: Option<String>,
    /// Why the file list could not be read (the error page, until it loads or Try again).
    load_failed: Option<String>,
    /// A folder to open once the list arrives (?dir= in the address).
    open_dir: Option<String>,
    /// What Sheets or Docs just moved to the bin, until the first list is here (card 639).
    binned: Option<starbase_design::drive::Binned>,
    /// An app page to open once the list arrives (?app= in the address, card #51).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    open_app: Option<String>,
    /// The desktop app's "Connect to a server…" (remote.rs).
    #[cfg(not(target_arch = "wasm32"))]
    connect: crate::remote::Connect,
    /// When the list was last asked for (the desktop asks again now and then: files are saved by
    /// the spreadsheet windows, other programs and other people).
    #[cfg(not(target_arch = "wasm32"))]
    listed_at: f64,
    /// The whole-list reads in flight and waiting (card 346: at most one asked, one queued).
    list_flight: ListFlight,
    /// The stars given here (stars.rs).
    stars: stars::Stars,
}

/// Card 346: the whole file list is asked for once at a time. While one read is out, a new wish
/// for a fresh list only sets a flag; one more read runs when the answer lands, so the list is
/// still fresh after the last change, but fifty replies make two reads, not fifty.
#[derive(Default)]
struct ListFlight {
    /// A `api/files` read is out.
    out: bool,
    /// A refresh (list, drives) was wanted meanwhile.
    full: bool,
    /// The next refresh asks for the storage total too: all but the one after a rename do.
    storage: bool,
    /// The actions being answered that only rename: they change no size.
    renames: HashSet<u64>,
    /// A quiet list read (another person's change in a folder I look at) was wanted meanwhile.
    quiet: bool,
    /// The number of the newest read sent; an answer to an older one never clears `out`.
    seq: u64,
    /// The newest read whose answer was shown; older answers are dropped, so a late one can't
    /// overwrite a newer list.
    applied: u64,
    /// The list on screen was read (and no read ended on the error page since): while the next
    /// read is out, an empty page keeps its words instead of "Loading".
    known: bool,
    /// When the read out was sent (ms), for [`LIST_TIMEOUT_MS`].
    since: f64,
}

/// A list read that has not answered after this long is given up on (a hung request would
/// otherwise keep every later refresh waiting for ever): the next read goes out and the late
/// answer, if it ever comes, is dropped.
const LIST_TIMEOUT_MS: f64 = 30_000.0;

/// How often the desktop's Drive lists the files again (ms).
#[cfg(not(target_arch = "wasm32"))]
const RELIST_MS: f64 = 10_000.0;

/// Whether a path is inside someone's extra folders (`<account>/starbase-mounts/…`).
fn in_extra(path: &str) -> bool {
    path.split('/').nth(1) == Some("starbase-mounts")
}

/// What a file list reply that does not read says (card 347): the last good list stays on screen.
const BAD_LIST: &str = "Couldn\u{2019}t read the server\u{2019}s file list.";

/// The file and folder rows of a files listing (the whole Drive, or one extra folder), read
/// through the shared reply types (card 347): a reply without the list's shape is an error
/// (`BAD_LIST`), never an empty list. A missing role word is your own item (owner); a word this
/// build does not know is a viewer.
fn parse_rows(v: &Json) -> Result<(Vec<FileRow>, Vec<FolderRow>), String> {
    let listing = <starbase_api::FilesListing as serde::Deserialize>::deserialize(v).map_err(|e| {
        log::warn!("file list reply did not read: {e}");
        BAD_LIST.to_string()
    })?;
    let role = |r: Option<starbase_design::Role>| r.unwrap_or(starbase_design::Role::Owner).word().to_string();
    let share = |s: &Option<Json>| s.as_ref().and_then(sharing::MyShare::parse);
    let files: Vec<FileRow> = listing
        .files
        .into_iter()
        .map(|f| FileRow {
            sharing: share(&f.sharing),
            role: role(f.role),
            id: f.id,
            name: f.name,
            folder: f.folder,
            modified: f.modified,
            size: f.size,
            version: f.version,
            owner: f.owner.unwrap_or_default(),
            starred: f.starred.unwrap_or(false),
            shared: f.shared.unwrap_or(false),
            opened: f.opened,
            changed_by: f.changed_by.unwrap_or_default(),
            mentioned_by: f.mentioned_by.unwrap_or_default(),
            notes: f.notes.map(|n| n as usize),
        })
        .collect();
    let info = listing.folder_info;
    let folders: Vec<FolderRow> = listing
        .folders
        .into_iter()
        .map(|p| {
            let i = info.get(&p).cloned().unwrap_or_default();
            FolderRow {
                id: i.id.unwrap_or_default(),
                owner: i.owner.unwrap_or_default(),
                role: role(i.role),
                starred: i.starred.unwrap_or(false),
                shared: i.shared.unwrap_or(false),
                sharing: share(&i.sharing),
                colour: house::folder_colour(i.colour.as_deref().unwrap_or("")),
                own_date: i.modified,
                path: p,
            }
        })
        .collect();
    Ok((files, folders))
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}

fn space_of(path: &str) -> &str {
    path.split('/').next().unwrap_or("")
}

/// `path` is `top` or inside it; the empty top ("" = everything) holds every path.
pub(super) fn in_scope(path: &str, top: &str) -> bool {
    top.is_empty() || under(path, top)
}

fn under(path: &str, top: &str) -> bool {
    // No allocation: this runs for every file on every frame of a search (card 184).
    path.strip_prefix(top).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What the listing-wide sums and the search results were last worked out from (card 184).
#[derive(Clone, PartialEq, Default)]
struct ListingKey {
    generation: u64,
    files: (usize, usize),
    folders: (usize, usize),
    /// Which folders count as Drive's (`drive_path`): signed-in space, own root, extra tops.
    place: String,
}

/// What `contents()` was worked out for: the search key, scope_all, mixed (card 191), Group by (card 616).
type ShownKey = (SearchKey, bool, bool, Option<grouping::GroupKey>);

#[derive(Clone, PartialEq, Default)]
struct SearchKey {
    listing: ListingKey,
    q: String,
    view: Option<View>,
    sort: (u8, bool),
    filters: filters::Filters,
    found_for: String,
}

/// Each folder path's date and total size ([`Home::folder_stats`]).
type FolderSums = Rc<HashMap<String, (i64, u64)>>;

#[derive(Default)]
struct Memo {
    stats: Option<(ListingKey, FolderSums)>,
    search: Option<(SearchKey, Vec<FolderRow>, Vec<FileRow>)>,
    /// How many times a search really went through the listing (test hook: an idle frame adds none).
    search_runs: usize,
    /// `contents()` for the folder shown: ([`ShownKey`]) → folders, files.
    /// Shared (Rc), so a frame borrows the rows instead of copying them (card 337).
    shown: Option<(ShownKey, ShownRows)>,
    /// Lookups into the listing (card 337), built once per listing change.
    index: Option<(ListingKey, Rc<ListingIndex>)>,
    /// How many times the index was built (test hook: an idle frame builds none).
    index_builds: usize,
    /// The order shown (`shown()`), kept with the rows it was made from (card 337 step 2): the
    /// same rows give the same order, so a frame does not rebuild a key per row. With the headings
    /// it stands under (card 616; none = not grouped).
    order: Option<(ShownRows, Rc<[Item]>, grouping::Groups)>,
    /// How many times that order was really built (test hook: an idle frame builds none).
    order_builds: usize,
    /// What Photos' folder tree rows were built from (card 337 step 3), and how often they were
    /// built (test hook: an idle frame builds none).
    photo_tree: Option<PhotoTreeKey>,
    photo_tree_builds: usize,
}

/// The inputs of Photos' tree rows besides the open page: the listing, the roots, shares,
/// drives and the picture counts.
struct PhotoTreeKey {
    listing: ListingKey,
    root: String,
    lib: Option<String>,
    admin: bool,
    extras: Vec<String>,
    shared_folders: Vec<String>,
    shared_roles: HashMap<String, String>,
    drives: Option<Vec<drives::DriveInfo>>,
    counts: Option<std::collections::BTreeMap<String, u64>>,
    shared_counts: std::collections::BTreeMap<String, u64>,
    drive_counts: Option<std::collections::BTreeMap<String, u64>>,
}

/// What `contents()` gives: the folders and files shown, shared with the memo (card 337: they
/// were copied out of it on every call, several times a frame).
type ShownRows = (Rc<[FolderRow]>, Rc<[FileRow]>);

/// Card 337 (code review R6): where each folder and file sits in the listing, each folder's
/// subfolders and the counts the tree and the header read, worked out in one pass when the
/// listing changes. Each was a scan of the whole listing per folder or file looked up, many
/// times a frame (the tree did one per folder: 10,000 files and 200 folders made frames slow).
#[derive(Default)]
struct ListingIndex {
    /// Folder path → its row (the first, as the scans found it).
    by_path: HashMap<String, usize>,
    /// File id → its row (the first).
    by_id: HashMap<String, usize>,
    /// Folder path → its subfolders' paths, sorted by name (ignoring case).
    children: HashMap<String, Vec<String>>,
    /// `subtree_counts` (card 170): every file and subfolder below each folder, Drive's only.
    subtree: Rc<HashMap<String, u64>>,
    /// Folder path → Drive files right in it.
    drive_files_in: HashMap<String, u64>,
    /// Folder path → Drive subfolders right in it.
    drive_kids: HashMap<String, u64>,
}

/// At most this many folders and this many files are shown for a search (card 184: typing one
/// letter in an account with 33,000 files froze the page drawing and sorting every match).
/// Typing more narrows it; the line under the results says how many there were.
pub(super) const SEARCH_SHOWN: usize = 300;

/// How long the search box must be still (ms) before the server is asked which files hold the words.
const TEXT_ASK_MS: f64 = 250.0;

/// Whether this page should be the home screen: no file, new spreadsheet or folder asked for.
#[cfg(target_arch = "wasm32")]
pub fn wanted() -> bool {
    web_sys::window().and_then(|w| w.location().search().ok()).is_none_or(|s| wanted_for(&s))
}

/// `wanted` for an address: `?new=doc|sheet|slides` is the Drive's New popup (card 293), so still home;
/// any other `new=` (the old `?new=1`) is a new spreadsheet.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn wanted_for(search: &str) -> bool {
    use crate::store::param;
    param(search, "file").is_none() && param(search, "folder").is_none() && param(search, "new").is_none_or(|k| newfile::kind_of(&k).is_some())
}

fn call(
    store: &Backend,
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: Method,
    url: String,
    body: Option<Vec<u8>>,
    then: impl FnOnce(Vec<u8>) -> Reply + 'static,
) {
    call_any(store, inbox, ctx, method, url, body, move |r| match r {
        Ok(bytes) => then(bytes),
        Err((_, e)) => Reply::Error(e),
    });
}

/// As [`call`], but `then` also gets a refusal: (status, the server's words). 401 asks to sign
/// in and comes back with empty words.
fn call_any(
    store: &Backend,
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: Method,
    url: String,
    body: Option<Vec<u8>>,
    then: impl FnOnce(Result<Vec<u8>, (u16, String)>) -> Reply + 'static,
) {
    call_any_if(store, inbox, ctx, method, url, body, None, then);
}

/// As [`call_any`], with an `If-Match` header (`*` = replace the file on purpose).
#[allow(clippy::too_many_arguments)]
fn call_any_if(
    store: &Backend,
    inbox: &Rc<RefCell<Vec<Reply>>>,
    ctx: &egui::Context,
    method: Method,
    url: String,
    body: Option<Vec<u8>>,
    if_match: Option<String>,
    then: impl FnOnce(Result<Vec<u8>, (u16, String)>) -> Reply + 'static,
) {
    let (inbox2, ctx2) = (inbox.clone(), ctx.clone());
    // Kept for the console line below, so an error on screen can be traced to its request.
    let (what, path) = (format!("{method:?}"), url.split('?').next().unwrap_or("").to_string());
    store.call_if(
        ctx,
        method,
        &url,
        body,
        if_match,
        Box::new(move |answer| {
            match &answer {
                Ok((s, _)) if *s >= 400 => log::warn!("request {what} /{path} failed: {s}"),
                Err(e) => log::warn!("request {what} /{path} failed: {e}"),
                _ => {}
            }
            let reply = match ours(answer, &[]) {
                Ok((s, bytes)) if s < 400 => then(Ok(bytes)),
                Ok((401, _)) => {
                    #[cfg(target_arch = "wasm32")]
                    crate::account::ask_sign_in();
                    then(Err((401, String::new())))
                }
                Ok((s, bytes)) => {
                    let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
                    then(Err((s, crate::home::photos::said(&v, s))))
                }
                // A page before the server: nothing was done, and that is known.
                Err(e) if e == FOREIGN => then(Err((undo::NOT_OURS, no_answer("That didn't work", &e)))),
                Err(e) => then(Err((0, e))),
            };
            inbox2.borrow_mut().push(reply);
            ctx2.request_repaint();
        }),
    );
}

impl Reply {
    /// The answer to one request of action `group`. A lost one may have been carried out all the same: `look` says where to see.
    fn did(group: u64, r: Result<Option<undo::Step>, (u16, String)>, look: &str) -> Reply {
        match r {
            Err((s, e)) if undo::lost(s) => Reply::DidForGood(group, format!("It isn't known how that ended: look {look}."), Some(e)),
            r => Reply::Did(group, r.map_err(|e| e.1)),
        }
    }
}

fn refresh_after(_: Vec<u8>) -> Reply {
    Reply::Refresh
}

/// How Drive shows a file's preview picture in the current theme (card 258: a picture inside a file
/// is never recoloured, only the page and its text follow dark mode).
#[derive(Clone, Copy, Debug, PartialEq)]
enum PreviewLook {
    /// As the server sends it: light mode; photos, videos and PDFs; and slides, whose look
    /// (background and pictures) is the slide's own design.
    AsIs,
    /// A document in dark: StarDocs draws a dark copy of its page (dark paper, light text, its
    /// pictures untouched) and the server sends that one (`?dark=1`). An older document without
    /// one shows its light page until it is next saved, never a recoloured one.
    DarkCopy,
    /// A document whose pages this person has in a colour of their own (card 638): the light and the
    /// dark picture of this version, repainted as Docs draws the page. Without both, the nearer one.
    Paper(page_dark::Rgb),
    /// A spreadsheet or board in dark: the server draws only cells, text and column colours on
    /// white (never a picture), so the picture is recoloured here.
    Recolour,
}

fn preview_look(name: &str, dark: bool) -> PreviewLook {
    match items::file_kind(name) {
        _ if !dark => PreviewLook::AsIs,
        "doc" if crate::store::is_slides(name) => PreviewLook::AsIs,
        // This person's documents have pages of this colour, or white ones (card 638): so have their previews.
        "doc" => match page_dark::paper(dark) {
            Some(c) => PreviewLook::Paper(c),
            None if page_dark::dark_pages(dark) => PreviewLook::DarkCopy,
            None => PreviewLook::AsIs,
        },
        "sheet" => PreviewLook::Recolour,
        _ if items::is_board(name) => PreviewLook::Recolour,
        _ => PreviewLook::AsIs,
    }
}

/// The light and the dark picture of one version of a document, repainted for the paper `to`.
/// `None`: they aren't two pictures of the same page.
fn on_paper(light: &egui::ColorImage, dark: &egui::ColorImage, to: page_dark::Rgb) -> Option<egui::ColorImage> {
    let rgb = |c: &egui::Color32| [c.r(), c.g(), c.b()];
    let repaint = page_dark::repainter(to);
    let one = |(l, d): (&egui::Color32, &egui::Color32)| repaint(rgb(l), rgb(d));
    (light.size == dark.size)
        .then(|| egui::ColorImage::from_rgb(light.size, &light.pixels.iter().zip(&dark.pixels).flat_map(one).collect::<Vec<u8>>()))
}

fn shown_picture(look: PreviewLook, img: egui::ColorImage) -> egui::ColorImage {
    if look == PreviewLook::Recolour { dark_page_picture(img) } else { img }
}

/// A white sheet or board picture recoloured for the dark look: white becomes the dark card colour
/// and dark ink the dark text colour (lightness flipped), both from the shared design crate;
/// coloured pixels (cell fills, column colours) keep their colours.
fn dark_page_picture(mut img: egui::ColorImage) -> egui::ColorImage {
    let (bg, ink) = (theme::card(), theme::text());
    for px in img.pixels.iter_mut() {
        *px = dark_pixel(*px, bg, ink);
    }
    img
}

/// One page pixel for the dark look: the flipped neutral colour, blended back to the original as the
/// pixel gets more colourful (full original from a spread of about a quarter of the range).
fn dark_pixel(own: egui::Color32, bg: egui::Color32, ink: egui::Color32) -> egui::Color32 {
    let [r, g, b, a] = own.to_srgba_unmultiplied();
    let light = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
    let flipped = bg.lerp_to_gamma(ink, 1.0 - light);
    let spread = (r.max(g).max(b) - r.min(g).min(b)) as f32 / 255.0;
    let keep = (spread * 4.0).clamp(0.0, 1.0);
    flipped.lerp_to_gamma(own, keep).gamma_multiply(a as f32 / 255.0)
}

fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let px = &buf[..info.buffer_size()];
    let size = [info.width as usize, info.height as usize];
    match info.color_type {
        png::ColorType::Rgb => Some(egui::ColorImage::from_rgb(size, px)),
        png::ColorType::Rgba => Some(egui::ColorImage::from_rgba_unmultiplied(size, px)),
        _ => None,
    }
}

fn ago(unix: i64) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        crate::files::date_text(unix)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::localstore::date_text(unix)
    }
}

impl Home {
    #[cfg(target_arch = "wasm32")]
    pub fn new() -> Home {
        Home { active: wanted(), ..Default::default() }
    }

    /// The home screen over another store (the desktop app's local folder).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn with_store(store: Backend) -> Home {
        Home { store, ..Default::default() }
    }

    /// Asks for a fresh list, drives and storage. One read at a time: while one is out the wish is
    /// queued (once) and runs when the answer lands.
    fn refresh(&mut self, ctx: &egui::Context) {
        self.list_flight.storage = true;
        self.refresh_rows(ctx);
    }

    /// [`Home::refresh`], but asks for the storage total only where somebody else wished for it.
    fn refresh_rows(&mut self, ctx: &egui::Context) {
        if self.list_flight.out {
            self.list_flight.full = true;
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.listed_at = gridcraft_ui_egui::monotonic_ms();
        }
        self.loading = true;
        self.send_list_read(ctx);
        if self.bin_view() {
            self.load_bin(ctx);
        }
        self.load_drives(ctx);
        if std::mem::take(&mut self.list_flight.storage) {
            self.load_storage(ctx);
        }
    }

    /// A request failed: the list itself, or anything else (a star, a copy). Never asks for the
    /// list again (card 346: a burst of failures used to ask for the whole list each time).
    fn take_error(&mut self, e: String) {
        // The list itself could not be read: the error page says so (with Try again),
        // so no second message above it and no asking again by itself in a loop.
        let list_failed = self.loading && self.files.is_empty() && !e.is_empty();
        if list_failed {
            self.load_failed = Some(e.clone());
            self.list_flight.known = false;
        }
        self.loading = false;
        // An empty error is "please sign in" (the sign-in box or a renewal follows).
        if !e.is_empty() && !list_failed {
            self.error = Some(e);
        }
    }

    /// Sends one `api/files` read and marks it as the one out (the caller checked none is).
    pub(super) fn send_list_read(&mut self, ctx: &egui::Context) {
        let fl = &mut self.list_flight;
        fl.out = true;
        fl.seq += 1;
        fl.since = gridcraft_ui_egui::monotonic_ms();
        let (seq, stars) = (fl.seq, self.stars.answers);
        // Wake up in time to give up on a read that never answers.
        ctx.request_repaint_after(std::time::Duration::from_millis(LIST_TIMEOUT_MS as u64 + 100));
        call_any(&self.store, &self.inbox, ctx, Method::Get, "api/files".into(), None, move |r| match r {
            Ok(b) => Reply::Listed(seq, stars, serde_json::from_slice(&b).unwrap_or_default()),
            Err((_, e)) => Reply::ListFailed(seq, e),
        });
    }

    /// Gives up on a list read that has had [`LIST_TIMEOUT_MS`] and sends the next one at once.
    fn list_flight_watchdog(&mut self, ctx: &egui::Context) {
        let fl = &self.list_flight;
        if fl.out && gridcraft_ui_egui::monotonic_ms() - fl.since > LIST_TIMEOUT_MS {
            log::warn!("api/files did not answer in {} s: asking again", LIST_TIMEOUT_MS / 1000.0);
            self.list_flight.out = false;
            self.list_flight.full = false;
            self.refresh(ctx);
        }
    }

    /// The list read is over (answered or failed): runs the one queued read, if any.
    fn list_flight_done(&mut self, ctx: &egui::Context) {
        self.list_flight.out = false;
        if std::mem::take(&mut self.list_flight.full) {
            self.refresh_rows(ctx);
        }
    }

    /// Takes the Photos folder list: every available folder besides the main one. With more than
    /// one folder, the library starts on all of them.
    fn take_photo_paths(&mut self, v: &Json) {
        let root = self.photos_root().unwrap_or("").to_string();
        // Card 261: "Only these folders" in Settings > Photos: the library asks only for them.
        let available = |key: &str| -> Vec<String> {
            v[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| e["available"].as_bool() != Some(false))
                .filter_map(|e| e["path"].as_str().map(str::to_string))
                .filter(|p| !p.is_empty())
                .collect()
        };
        self.photos.picks = (v["photos_mode"].as_str() == Some("only") && !self.space.is_empty()).then(|| {
            let mut picks = available("photos_only");
            picks.extend(available("photos"));
            (self.space.clone(), picks)
        });
        let extras: Vec<String> = v["photos"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["available"].as_bool() != Some(false))
            .filter_map(|e| e["path"].as_str().map(str::to_string))
            .filter(|p| !p.is_empty() && !(under(p, &root) && in_extra(p) == in_extra(&root)))
            .collect();
        if extras != self.photo_extras {
            let first = self.photo_extras.is_empty();
            self.photo_extras = extras;
            if first && !self.photo_extras.is_empty() && self.photo_nav.photos_folder.is_none() {
                self.photos.shell.scope = photos::shell::Scope::All;
                self.photos.sub.0 = true;
                self.photos.reset_folder();
            }
        }
    }

    /// Reads one folder of an extra folder (or searches below it), once per folder and search.
    /// Card 177 B2: the big moves running now, from a list reply.
    fn take_moving(&mut self, v: &Json) {
        if let Some(m) = v["moving"].as_object() {
            self.moving = m.iter().map(|(k, to)| (k.clone(), to.as_str().unwrap_or("").to_string())).collect();
        }
    }

    /// Card 177 B2: the folder `path` is being moved to, if it (or a folder around it) is moving.
    pub(super) fn moving_to(&self, path: &str) -> Option<&str> {
        self.moving.iter().find(|(src, _)| path == src.as_str() || path.starts_with(&format!("{src}/"))).map(|(_, to)| to.as_str())
    }

    /// Card 177 B2: what clicking an item inside a big move explains.
    pub(super) fn moving_why(&self, path: &str) -> Option<String> {
        let to = self.moving_to(path)?;
        let (top, _) = self.moving.iter().find(|(src, _)| path == src.as_str() || path.starts_with(&format!("{src}/")))?;
        // Card 252: no destination = it is leaving a folder shared with me (never shown where).
        let where_to = if to.is_empty() { "out of the shared folder".to_string() } else { format!("to {}", self.folder_label(to)) };
        Some(format!(
            "\u{201c}{}\u{201d} is being moved {where_to}. You can open it and read what is in it, but nothing in it can be changed, renamed or deleted until the move ends.",
            name_of(top),
        ))
    }

    fn ask_lazy(&mut self, ctx: &egui::Context, folder: &str, q: &str) {
        if !self.lazy.asked.insert(format!("{folder}\n{q}")) {
            return;
        }
        let search = if q.is_empty() { String::new() } else { format!("&q={}", enc(q)) };
        let url = format!("api/files?folder={}{search}", enc(folder));
        let failed = serde_json::json!({ "lazy_failed": folder });
        let stars = self.stars.answers;
        call_any(&self.store, &self.inbox, ctx, Method::Get, url, None, move |r| match r {
            Ok(b) => Reply::Lazy(stars, serde_json::from_slice(&b).unwrap_or(failed)),
            Err(_) => Reply::Lazy(stars, failed),
        });
    }

    /// The folder shown, when it is inside an extra folder, is read when it is opened; a search
    /// there looks below the folder (the server stops at a few hundred matches).
    fn lazy_tick(&mut self, ctx: &egui::Context) {
        let Some(View::Mine(p)) = self.view.clone() else { return };
        if !self.accounts || !in_extra(&p) {
            return;
        }
        let q = self.finder.search.trim().to_string();
        if q.chars().count() == 1 {
            return;
        }
        self.ask_lazy(ctx, &p, &q);
    }

    #[cfg(test)]
    fn take_lazy(&mut self, v: Json) {
        self.take_lazy_read(self.stars.answers, v);
    }

    /// `stars`: see [`Reply::Listed`].
    fn take_lazy_read(&mut self, stars: u64, v: Json) {
        if let Some(f) = v["lazy_failed"].as_str() {
            self.take_moving(&v);
            self.lazy.failed.insert(f.to_string());
            return;
        }
        let Some(folder) = v["lazy"].as_str().map(str::to_string) else {
            self.take_moving(&v);
            return;
        };
        // A part that does not read (card 347) is a failed read of that folder (Try again), with
        // the reason in the message line; the rows already shown stay, and nothing of it is
        // taken (not its `moving` either).
        let (mut files, mut folders) = match parse_rows(&v) {
            Ok(rows) => rows,
            Err(e) => {
                self.lazy.failed.insert(folder);
                self.error = Some(e);
                return;
            }
        };
        self.take_moving(&v);
        self.stars_over(stars, &mut files, &mut folders);
        self.lazy.failed.remove(&folder);
        self.lazy.done.insert(folder.clone());
        if v["disk_full"] == true {
            self.lazy.disk_full_in.insert(folder.clone());
        } else {
            self.lazy.disk_full_in.remove(&folder);
        }
        let searched = !v["q"].as_str().unwrap_or("").is_empty();
        if v["capped"].as_bool().unwrap_or(false) {
            self.lazy.capped.insert(v["q"].as_str().unwrap_or("").to_string());
        }
        self.listing_gen += 1;
        if !searched {
            self.files.retain(|f| f.folder != folder);
            self.folders.retain(|f| f.path != folder && parent_of(&f.path) != folder);
        }
        let ids: HashSet<String> = self.files.iter().map(|f| f.id.clone()).collect();
        let paths: HashSet<String> = self.folders.iter().map(|f| f.path.clone()).collect();
        self.files.extend(files.into_iter().filter(|f| !ids.contains(&f.id)));
        self.folders.extend(folders.into_iter().filter(|f| !paths.contains(&f.path)));
    }

    /// Where a search looks: inside the extra folder shown (only there), else everywhere but
    /// the extra folders (their rows are only the parts opened so far).
    fn search_scope(&self) -> Option<&str> {
        match &self.view {
            Some(View::Mine(p)) if in_extra(p) => Some(p.as_str()),
            _ => None,
        }
    }

    fn load_storage(&mut self, ctx: &egui::Context) {
        call(&self.store, &self.inbox, ctx, Method::Get, "api/usage".into(), None, |b| {
            let v: Json = serde_json::from_slice(&b).unwrap_or_default();
            Reply::Storage((v["used"].as_u64(), v["bin"].as_u64(), v["free"].as_u64(), v["total"].as_u64()))
        });
    }

    /// The start fields of a list (or of `api/home-start`): whose space, owner or not, where My files
    /// and Photos are. Another Photos library starts Photos' own state again.
    fn take_start_fields(&mut self, v: &Json) {
        self.accounts = v.get("space").is_some();
        self.space = v["space"].as_str().unwrap_or("").to_string();
        let library = |key| v.get(key).map(|path| path.as_str().map(str::to_string));
        let photos = library("photo_library");
        if self.photo_library != photos {
            self.photo_library = photos;
            self.photos.reset_library();
        }
        self.my_files_library = library("my_files_library");
        self.admin = v["admin"].as_bool().unwrap_or(!self.accounts);
    }

    /// The page shown when none is yet (or the open one is no longer in Drive): My files, else Shared.
    fn first_view(&mut self) {
        if self.view.is_none() || matches!(&self.view, Some(View::Mine(path)) if !self.drive_path(path)) {
            if let Some(root) = self.mine_root().map(str::to_string) {
                self.expanded.insert(format!("mine:{root}"));
                self.view = Some(View::Mine(root));
            } else {
                self.view = Some(View::Shared(None));
            }
        }
    }

    /// Card 312 S5b: a Photos start opens Photos from `api/home-start`, without waiting for the
    /// whole file list (which still comes, for Drive, and changes nothing Photos has unless the
    /// fields themselves changed). Taken only while nothing else has: once a list has come (or
    /// failed, or a page is open) the list's fields count. An answer naming no space (no sign-in,
    /// an older server, an error) changes nothing: the start waits for the list as before.
    fn take_start(&mut self, ctx: &egui::Context, v: Json) {
        let first = self.listing_gen == 0 && self.loading && self.view.is_none() && self.open_app.as_deref() == Some("photos");
        if !first || !v["space"].is_string() {
            return;
        }
        self.take_start_fields(&v);
        self.first_view();
        self.apply_start_app(ctx);
    }

    #[cfg(test)]
    fn take_list(&mut self, v: Json) {
        self.take_list_read(self.stars.answers, v);
    }

    /// `stars`: see [`Reply::Listed`].
    fn take_list_read(&mut self, stars: u64, v: Json) {
        // A list that does not read (card 347) is a failed read: the error page when nothing is
        // shown yet, else the message line over the last good list; nothing of it is taken (not
        // its rows, not whose space or admin).
        let (mut files, mut folders) = match parse_rows(&v) {
            Ok(rows) => rows,
            Err(e) => return self.take_error(e),
        };
        self.stars_over(stars, &mut files, &mut folders);
        self.take_moving(&v);
        self.load_failed = None;
        self.loading = false;
        self.list_flight.known = true;
        let s = |x: &Json, k: &str| x[k].as_str().unwrap_or("").to_string();
        self.take_start_fields(&v);
        // Rows read from extra folders aren't in the whole list: keep them; the folder shown is
        // read again (below).
        let kept_files: Vec<FileRow> = std::mem::take(&mut self.files).into_iter().filter(|f| in_extra(&f.folder)).collect();
        let kept_folders: Vec<FolderRow> = std::mem::take(&mut self.folders).into_iter().filter(|f| in_extra(&f.path)).collect();
        self.listing_gen += 1;
        self.files = files.into_iter().filter(|f| !in_extra(&f.folder)).chain(kept_files).collect();
        self.folders = folders.into_iter().filter(|f| !in_extra(&f.path)).chain(kept_folders).collect();
        self.lazy.extra_folders = v["extra_folders"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
        self.lazy.asked.clear();
        self.lazy.disk_full = v["disk_full"] == true;
        let list = |k: &str| v["shared"][k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>();
        self.shared_folders = list("folders");
        self.shared_roles =
            v["shared"]["roles"].as_object().into_iter().flatten().filter_map(|(k, r)| Some((k.clone(), r.as_str()?.to_string()))).collect();
        self.shared_files = list("files");
        self.photos.view_files =
            self.files.iter().filter(|f| starbase_design::Role::parse(&f.role).is_some_and(|r| !r.can_edit())).map(|f| f.id.clone()).collect();
        self.people = v["people"].as_array().into_iter().flatten().map(|p| (s(p, "username"), Person { name: s(p, "name") })).collect();
        self.first_view();
        // Without an address of its own: the folder the file just binned was in, when it is one of mine.
        let binned_in = self.binned.as_ref().filter(|b| b.space.is_empty() || b.space == self.space).map(|b| parent_of(&b.original).to_string());
        if let Some(dir) = self.open_dir.take().or(binned_in.filter(|d| !d.is_empty())) {
            self.go_folder(&dir);
        }
        // Forget pictures of files that went away. A document's picture is sent by StarDocs just
        // after it saves, so one not there yet is asked for again at the next listing.
        let ids: HashSet<&String> = self.files.iter().map(|f| &f.id).collect();
        let docs: HashSet<&String> = self.files.iter().filter(|f| crate::store::is_doc(&f.name)).map(|f| &f.id).collect();
        self.thumbs.retain(|k, (_, t)| ids.contains(k) && !(docs.contains(k) && matches!(t, Thumb::None)));
        // An open Move to… window shows the new list (a folder just made shows up and is picked).
        if let Some(mut mv) = self.moves.move_to.take() {
            self.answer_move_browse(&mut mv.flow, &mv.items);
            self.moves.move_to = Some(mv);
        }
        self.copy_window_listed();
    }

    fn person(&self, username: &str) -> String {
        if username == self.space && self.accounts {
            return "me".into();
        }
        // Card 252: a shared folder's stand-in (`~<id>`) is never a person's name on screen.
        if username.is_empty() || username.starts_with('~') {
            return "someone".into();
        }
        self.people.get(username).map_or_else(|| username.to_string(), |p| p.name.clone())
    }

    /// Whose account a path is in. A folder shared with me comes as a stand-in
    /// (`~<id>/Holiday 2026/…`, card 252) that names nobody: its owner is the one the list gives
    /// for the folder (or for a file in it); empty when the list doesn't say.
    pub(super) fn owner_of(&self, path: &str) -> String {
        if !path.starts_with('~') {
            return space_of(path).to_string();
        }
        let by_folder =
            self.folders.iter().filter(|f| !f.owner.is_empty() && under(path, &f.path)).max_by_key(|f| f.path.len()).map(|f| f.owner.clone());
        by_folder
            .or_else(|| {
                let top = space_of(path);
                self.files.iter().find(|f| !f.owner.is_empty() && under(&f.folder, top)).map(|f| f.owner.clone())
            })
            .unwrap_or_default()
    }

    /// The `?dir=` a folder's link carries (card 252): the folder's id and its own name
    /// (`~<id>/Holiday 2026`), the same stand-in the server gives the people it is shared with,
    /// so the link never shows the folders above it. A stand-in already is one.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn folder_link(&self, path: &str) -> String {
        if path.starts_with('~') {
            return path.to_string();
        }
        match self.folder(path).filter(|f| !f.id.is_empty() && !f.id.contains('/')) {
            Some(f) => format!("~{}/{}", f.id, name_of(path)),
            None => path.to_string(),
        }
    }

    /// A stand-in (`~<id>/<name>/…`) for one of my own folders, back to its real path (the
    /// owner opening their own folder's link); None when it isn't one of mine.
    fn own_folder_of_link(&self, path: &str) -> Option<String> {
        let id = path.strip_prefix('~')?.split('/').next()?;
        let rest: Vec<&str> = path.split('/').skip(2).collect();
        let f = self.folders.iter().find(|f| !f.id.is_empty() && f.id == id && !f.path.starts_with('~'))?;
        Some(if rest.is_empty() { f.path.clone() } else { format!("{}/{}", f.path, rest.join("/")) })
    }

    fn folder(&self, path: &str) -> Option<&FolderRow> {
        let i = self.index().by_path.get(path).copied();
        // The row must still be the one indexed (a listing changed without a new generation is
        // read the slow way rather than wrongly).
        match i.and_then(|i| self.folders.get(i)) {
            Some(f) if f.path == path => Some(f),
            Some(_) => self.folders.iter().find(|f| f.path == path),
            None => None,
        }
    }

    fn file(&self, id: &str) -> Option<&FileRow> {
        let i = self.index().by_id.get(id).copied();
        match i.and_then(|i| self.files.get(i)) {
            Some(f) if f.id == id => Some(f),
            Some(_) => self.files.iter().find(|f| f.id == id),
            None => None,
        }
    }

    /// The listing's lookups (card 337), built again only when the listing changed.
    fn index(&self) -> Rc<ListingIndex> {
        let key = self.listing_key();
        if let Some((k, ix)) = self.memo.borrow().index.as_ref()
            && *k == key
        {
            return ix.clone();
        }
        let ix = Rc::new(self.build_index());
        let mut memo = self.memo.borrow_mut();
        memo.index_builds += 1;
        memo.index = Some((key, ix.clone()));
        ix
    }

    fn build_index(&self) -> ListingIndex {
        let mut ix = ListingIndex::default();
        for (i, f) in self.folders.iter().enumerate() {
            ix.by_path.entry(f.path.clone()).or_insert(i);
            let parent = parent_of(&f.path);
            if !f.path.is_empty() && parent != f.path {
                ix.children.entry(parent.to_string()).or_default().push(f.path.clone());
                if self.drive_path(&f.path) {
                    *ix.drive_kids.entry(parent.to_string()).or_default() += 1;
                }
            }
        }
        for kids in ix.children.values_mut() {
            kids.sort_by_key(|p| name_of(p).to_lowercase());
        }
        for (i, f) in self.files.iter().enumerate() {
            ix.by_id.entry(f.id.clone()).or_insert(i);
            if self.drive_path(&f.folder) {
                *ix.drive_files_in.entry(f.folder.clone()).or_default() += 1;
            }
        }
        ix.subtree = Rc::new(self.subtree_counts_now());
        ix
    }

    /// The address of file `id`'s preview page (crates/server/src/preview.rs), relative to the page.
    #[cfg(target_arch = "wasm32")]
    fn preview_url(id: &str) -> String {
        format!("api/files/{id}/preview")
    }

    /// The files the preview's arrows go through: those of the view shown that don't open in an
    /// editor, in the order shown.
    fn previewable(&self) -> Vec<String> {
        self.contents().1.iter().filter(|f| items::opens_as(&f.name) != items::Opens::Editor).map(|f| f.id.clone()).collect()
    }

    /// Plays sound file `id` in the music bar; the folder's other sound files become its queue.
    fn play_music(&mut self, ctx: &egui::Context, id: &str) {
        let Some(f) = self.file(id) else { return };
        let name = f.name.clone();
        let queue = self.folder_songs(&f.folder.clone());
        self.start_songs(ctx, queue, id, &name);
    }

    /// Replaces the queue with `queue` and plays `id` in it (opens the bar when it is not there).
    fn start_songs(&mut self, ctx: &egui::Context, queue: Vec<(String, String)>, id: &str, name: &str) {
        match self.music.as_mut() {
            Some(m) => m.play_list(ctx, queue, id, name),
            None => self.music = Some(musicbar::MusicBar::open(ctx, id, name, queue)),
        }
    }

    /// The sound files of folder `path` in the order shown (name order).
    fn folder_songs(&self, path: &str) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> =
            self.files.iter().filter(|f| f.folder == path && items::file_kind(&f.name) == "audio").map(|f| (f.id.clone(), f.name.clone())).collect();
        v.sort_by_key(|(_, n)| n.to_lowercase());
        v
    }

    /// The sound files among `targets`: a file as itself, a folder as its sound files. Empty when
    /// there are none: then the music rows are not in the right-click menu at all.
    fn songs_of(&self, targets: &[Item]) -> Vec<(String, String)> {
        let mut v = Vec::new();
        for t in targets {
            match t {
                Item::File(id) => {
                    if let Some(f) = self.file(id).filter(|f| items::file_kind(&f.name) == "audio") {
                        v.push((f.id.clone(), f.name.clone()));
                    }
                }
                Item::Folder(p) => v.extend(self.folder_songs(p)),
            }
        }
        v
    }

    /// "Play": these songs replace the queue and the first one starts.
    fn play_songs(&mut self, ctx: &egui::Context, songs: Vec<(String, String)>) {
        if let Some((id, name)) = songs.first().cloned() {
            self.start_songs(ctx, songs, &id, &name);
        }
    }

    /// "Play next" (`next`) or "Add to queue". With no bar yet the songs just start playing.
    fn queue_songs(&mut self, ctx: &egui::Context, songs: Vec<(String, String)>, next: bool) {
        match self.music.as_mut() {
            Some(m) if next => m.play_next(songs),
            Some(m) => m.add(songs),
            None => self.play_songs(ctx, songs),
        }
    }

    /// Opens Drive's preview of file `id` over the file list (filepreview.rs). A picture opens in
    /// the Photos viewer instead, the only picture viewer (card 126): the arrows go through the
    /// pictures of the view shown, or just this one when it isn't in that view (a test hook, a
    /// link). With the Photos library on screen nothing opens (Photos has the same viewer); with
    /// no Photos (the desktop app) a picture gets the plain "No preview available" card.
    fn preview(&mut self, ctx: &egui::Context, id: &str) {
        let Some(f) = self.file(id) else { return };
        if items::photo_preview(&f.name) && self.photos.on {
            return;
        }
        if items::photo_preview(&f.name) && self.photos_from_drive() {
            let pic = |id: String, name: String, modified: i64, starred: bool, size: u64| photos::Pic {
                id,
                name,
                modified,
                starred,
                size,
                ..Default::default()
            };
            let mut pictures: Vec<photos::Pic> = self
                .contents()
                .1
                .iter()
                .filter(|row| items::photo_preview(&row.name))
                .map(|row| pic(row.id.clone(), row.name.clone(), row.modified, row.starred, row.size))
                .collect();
            let index = match pictures.iter().position(|p| p.id == id) {
                Some(i) => i,
                None => {
                    pictures = vec![pic(f.id.clone(), f.name.clone(), f.modified, f.starred, f.size)];
                    0
                }
            };
            self.file_preview = None;
            self.photos.open_from_drive(pictures, index);
            return;
        }
        let (name, size, modified, owner) = (f.name.clone(), f.size, f.modified, f.owner.clone());
        let owner = self.person(&owner);
        let list = self.previewable();
        let at = (list.iter().position(|x| x == id).unwrap_or(0), list.len().max(1));
        self.file_preview = Some(filepreview::FilePreview::open(ctx, &self.store, id, &name, size, modified, owner, at));
    }

    /// Whether a picture opened in Drive can go to the Photos viewer: in the browser, with Photos
    /// on the server.
    fn photos_from_drive(&self) -> bool {
        cfg!(target_arch = "wasm32") && self.store.has_photos()
    }

    /// One frame of the preview, if open; whether it was (it takes the keys then).
    fn file_preview_ui(&mut self, ctx: &egui::Context) -> bool {
        let Some(p) = self.file_preview.as_mut() else { return false };
        match p.ui(ctx) {
            Some(filepreview::Act::Close) => self.file_preview = None,
            Some(filepreview::Act::Step(by)) => {
                let (cur, info) = (p.id.clone(), p.info);
                let list = self.previewable();
                if !list.is_empty() {
                    let at = list.iter().position(|x| *x == cur).map_or(0, |i| i as i64);
                    let next = list[(at + i64::from(by)).rem_euclid(list.len() as i64) as usize].clone();
                    self.preview(ctx, &next);
                    if let Some(p) = self.file_preview.as_mut() {
                        p.info = info;
                    }
                }
            }
            Some(filepreview::Act::Download(id, name)) => self.download(ctx, &id, &name),
            Some(filepreview::Act::NewTab(id)) => {
                #[cfg(target_arch = "wasm32")]
                if let Some(w) = web_sys::window() {
                    let _ = w.open_with_url_and_target(&Self::preview_url(&id), "_blank");
                }
                #[cfg(not(target_arch = "wasm32"))]
                let _ = id;
            }
            None => {}
        }
        true
    }

    /// Downloads file `id`. In the browser the server sends it as an attachment (streamed, so a
    /// big film doesn't sit in the page's memory); the desktop app saves it with a file dialog.
    fn download(&mut self, ctx: &egui::Context, id: &str, name: &str) {
        // Other files in the browser: the server names the download itself.
        #[cfg(target_arch = "wasm32")]
        if items::opens_as(name) != items::Opens::Editor {
            if let Some(w) = web_sys::window() {
                let _ = w.location().set_href(&format!("api/files/{id}"));
            }
            return;
        }
        let name = name.to_string();
        call(&self.store, &self.inbox, ctx, Method::Get, format!("api/files/{id}"), None, move |b| Reply::Download(name, b));
    }

    /// Downloads what is selected: a single file as itself, anything else (several items, or a
    /// folder) as ONE .zip made by the server (`api/zip`), folders with everything below them.
    pub(crate) fn download_items(&mut self, ctx: &egui::Context, items: &[Item]) {
        if let [Item::File(id)] = items {
            let name = self.label_of(&items[0]);
            return self.download(ctx, id, &name);
        }
        #[cfg(any(target_arch = "wasm32", test))]
        {
            // The browser saves it as it arrives; the server names it.
            let files: Vec<String> = items.iter().filter_map(|i| if let Item::File(id) = i { Some(id.clone()) } else { None }).collect();
            let folders: Vec<String> = items.iter().filter_map(|i| if let Item::Folder(p) = i { Some(p.to_string()) } else { None }).collect();
            let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
            ask_download(&self.store, ctx, files, folders, move |why| {
                inbox.borrow_mut().push(Reply::Error(why));
                ctx2.request_repaint();
            });
        }
        #[cfg(not(any(target_arch = "wasm32", test)))]
        {
            let url = Self::zip_url(items);
            let name = match items {
                [Item::Folder(p)] => format!("{}.zip", name_of(p)),
                _ => "Starbase.zip".to_string(),
            };
            call(&self.store, &self.inbox, ctx, Method::Get, url, None, move |b| Reply::Download(name, b));
        }
    }

    /// The address of the zip of `items` (files by id, folders by path, one per line).
    pub(crate) fn zip_url(items: &[Item]) -> String {
        let files: Vec<&str> = items.iter().filter_map(|i| if let Item::File(id) = i { Some(id.as_str()) } else { None }).collect();
        let folders: Vec<&str> = items.iter().filter_map(|i| if let Item::Folder(p) = i { Some(p.as_str()) } else { None }).collect();
        format!("api/zip?files={}&folders={}", enc(&files.join(",")), enc(&folders.join("\n")))
    }

    /// Goes somewhere, remembering where you were for Back.
    fn navigate(&mut self, v: View) {
        if self.view.as_ref() == Some(&v) {
            return;
        }
        if let Some(old) = self.view.take() {
            self.back.push(old);
        }
        self.forward.clear();
        self.purge.confirm = None;
        self.view = Some(v);
        self.selected.clear();
        self.finder.search.clear();
        self.filters = Default::default();
        self.renaming = None;
        self.just_made = None;
    }

    fn go_back(&mut self) {
        if let Some(v) = self.back.pop() {
            if let Some(old) = self.view.take() {
                self.forward.push(old);
            }
            self.view = Some(v);
            self.selected.clear();
        }
    }

    fn go_forward(&mut self) {
        if let Some(v) = self.forward.pop() {
            if let Some(old) = self.view.take() {
                self.back.push(old);
            }
            self.view = Some(v);
            self.selected.clear();
        }
    }

    fn mine_root(&self) -> Option<&str> {
        self.my_files_library.as_ref().map_or(Some(self.space.as_str()), |root| root.as_deref())
    }

    fn drive_path(&self, path: &str) -> bool {
        if !self.accounts || space_of(path) != self.space || self.lazy.extra_folders.iter().any(|top| under(path, top)) {
            return true;
        }
        self.mine_root().is_some_and(|root| {
            under(path, root) && (path.split('/').nth(1) != Some("starbase-mounts") || root.split('/').nth(1) == Some("starbase-mounts"))
        })
    }

    /// The folder above this one, if there is one to go up to.
    fn up_view(&self) -> Option<View> {
        match self.view.clone()? {
            View::Mine(p) if self.mine_root() != Some(p.as_str()) && !self.lazy.extra_folders.contains(&p) => {
                Some(View::Mine(parent_of(&p).to_string()))
            }
            View::Shared(Some(p)) if self.shared_folders.contains(&p) => Some(View::Shared(None)),
            View::Shared(Some(p)) => Some(View::Shared(Some(parent_of(&p).to_string()))),
            View::Everyone(p) if !p.is_empty() => Some(View::Everyone(parent_of(&p).to_string())),
            View::Drive(_, p) if !p.contains('/') => Some(View::Drives),
            View::Drive(id, p) => Some(View::Drive(id, parent_of(&p).to_string())),
            View::DriveBin(id) => Some(View::Drive(id.clone(), format!("+{id}"))),
            _ => None,
        }
    }

    fn go_up(&mut self) {
        if let Some(v) = self.up_view() {
            self.navigate(v);
        }
    }

    /// Shows a folder in the right place: mine, shared with me, or (the server's owner) anyone's.
    fn go_folder(&mut self, path: &str) {
        // Card 252: a folder link names the folder by its id; my own folder opens where it is.
        let real =
            if path.starts_with('~') && !self.shared_folders.iter().any(|top| under(path, top)) { self.own_folder_of_link(path) } else { None };
        let path = real.as_deref().unwrap_or(path);
        let v = if !self.accounts || (self.mine_root().is_some_and(|root| under(path, root)) && self.drive_path(path)) {
            View::Mine(path.to_string())
        } else if self.shared_folders.iter().any(|top| under(path, top)) {
            View::Shared(Some(path.to_string()))
        } else if self.admin {
            View::Everyone(path.to_string())
        } else {
            View::Shared(None)
        };
        self.navigate(v);
    }

    /// Photo Mode is showing (the browser tab then shows the Starbase Photos name and logo).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn in_photo_mode(&self) -> bool {
        self.photo_folder().is_some()
    }

    /// A Kanban board is open (the browser tab then shows the Starbase Kanban logo).
    #[cfg(target_arch = "wasm32")]
    pub fn in_kanban(&self) -> bool {
        self.kanban.is_some()
    }

    /// Card 424: starting the page again would lose picture edits not saved, or files not sent yet.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn holds_work(&self) -> bool {
        self.photos.editor.as_ref().is_some_and(photo_edit::Editor::dirty)
            || self.photos.up.holds_files()
            || self.uploads.holds_files()
            || self.just_picked()
    }

    /// Something typed on the home screen is not saved yet (an open Kanban card or board, card 94; a note, card 424):
    /// the browser then asks "Leave page?" before the tab closes.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    fn unsaved_work(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return self.kanban.as_ref().is_some_and(kanban::Kanban::unsaved_work) || self.notes.as_ref().is_some_and(notes::Notes::unsaved_work);
        #[cfg(not(target_arch = "wasm32"))]
        false
    }

    /// Starbase Notes is showing (the browser tab then shows the Starbase Notes logo).
    #[cfg(target_arch = "wasm32")]
    pub fn in_notes(&self) -> bool {
        self.notes.is_some()
    }

    fn photos_available(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        if !crate::account::photos_available() {
            return false;
        }
        self.store.has_photos()
    }

    /// The effective Photos library. With no saved settings, it follows My Files.
    fn photos_root(&self) -> Option<&str> {
        self.photo_library.as_ref().map_or_else(|| self.mine_root(), |root| root.as_deref())
    }

    /// Whether the window wears Photo Mode's dark look: inside Photo Mode, with Drive set to dark, or
    /// while the photo editor is open, whichever app opened it (card 178: the editor is always dark,
    /// so from a light Drive its labels were dark-on-dark). Closing it puts the host's look back.
    fn wants_dark(&self, photo_folder: bool) -> bool {
        // Photos asked for in the address but not open yet (the list is still loading): already dark, so a
        // dark loading screen does not flash light on the way into Photos (card 256).
        photo_folder || theme::drive_dark() || self.photos.editor.is_some() || self.open_app.as_deref() == Some("photos")
    }

    fn photo_folder(&self) -> Option<String> {
        if !self.photos.on || !self.store.has_photos() || self.view.is_none() {
            return None;
        }
        let tab = self.photos.alb.tab;
        let root = self.photos_root()?;
        if tab == photos::albums::Tab::Photos {
            if let Some(path) = &self.photo_nav.photos_folder {
                return Some(if self.photo_folder_listed(root, path) { path.clone() } else { root.to_string() });
            }
            let drive_folder = match self.view.as_ref() {
                Some(View::Mine(p) | View::Shared(Some(p))) => Some(p),
                Some(View::Everyone(p)) if !p.is_empty() => Some(p),
                _ => None,
            };
            if self.photo_library.is_none() && !self.photo_nav.tree_open {
                return drive_folder.cloned();
            }
            if let Some(path) = drive_folder.filter(|p| self.photo_folder_listed(root, p)) {
                return Some(path.clone());
            }
        }
        Some(root.to_string())
    }

    fn photo_folder_listed(&self, root: &str, path: &str) -> bool {
        let known = |r: &str| r == path || self.folder(path).is_some();
        (self.photo_nav_path(root, path) && known(root))
            || (root == self.photos_root().unwrap_or_default() && self.photo_extras.iter().any(|e| under(path, e) && known(e)))
            || self.photo_tree_row(path)
    }

    /// `path` is (inside) a row the Photos side menu shows besides My files: a folder shared
    /// with me ("From Bob · Can view"), a shared drive (card 585) or an account under Everyone's
    /// files. Without this, a click on such a row fell back to My files (card 170 verify, 2026-12-02).
    fn photo_tree_row(&self, path: &str) -> bool {
        self.photos.ftree.nodes.iter().any(|n| {
            let id = crate::foldertree::sources::row_path(&n.id);
            !id.is_empty()
                && !crate::foldertree::sources::is_heading(&n.id)
                && n.kind != crate::foldertree::Kind::MyFiles
                && (path == id || under(path, id))
        })
    }

    /// The side-menu row (path, shown name) holding `path` outside My files, deepest first.
    pub(in crate::home) fn photo_row_of(&self, path: &str) -> Option<(String, String)> {
        self.photos
            .ftree
            .nodes
            .iter()
            .filter(|n| n.kind != crate::foldertree::Kind::MyFiles)
            .filter(|n| !crate::foldertree::sources::is_heading(&n.id))
            .map(|n| (crate::foldertree::sources::row_path(&n.id), n))
            .filter(|(id, _)| !id.is_empty() && (path == *id || under(path, id)))
            .max_by_key(|(id, _)| id.len())
            .map(|(id, n)| (id.to_string(), n.name.clone()))
    }

    /// Only folders from the selected tree. The account's mount registry is a
    /// container for granted roots, not a folder in either library.
    fn photo_nav_path(&self, root: &str, path: &str) -> bool {
        (root.is_empty() || under(path, root))
            && (!self.accounts || path.split('/').nth(1) != Some("starbase-mounts") || root.split('/').nth(1) == Some("starbase-mounts"))
    }

    /// Inside a folder I can only view (a server folder given as "Can view", card 116).
    /// Covers every way in (my Drive, Shared with me, a server folder added to my Drive), and a
    /// folder missing from the list takes the role of the nearest listed folder above it.
    pub(super) fn view_only_here(&self) -> bool {
        let path = match self.view.as_ref() {
            Some(View::Mine(p)) | Some(View::Shared(Some(p))) | Some(View::Everyone(p)) | Some(View::Drive(_, p)) => p,
            _ => return false,
        };
        let folders: Vec<(&str, &str)> = self.folders.iter().map(|f| (f.path.as_str(), f.role.as_str())).collect();
        let files: Vec<(&str, &str)> = self.files.iter().map(|f| (f.folder.as_str(), f.role.as_str())).collect();
        view_only_at(&folders, &files, path)
    }

    /// The scope switch as the shared tree's word.
    pub(super) fn scope(&self) -> crate::foldertree::Scope {
        if self.lazy.scope_all { crate::foldertree::Scope::WithSubfolders } else { crate::foldertree::Scope::ThisFolder }
    }

    /// Files in the shown folder, and in it with its subfolders (the count line).
    /// The folder has at least one subfolder I can see (the header switch is greyed without one).
    /// Include subfolders is on for the open folder (and it has subfolders to include).
    pub(super) fn subfolders_on(&self) -> bool {
        match self.view.as_ref() {
            Some(View::Mine(p) | View::Shared(Some(p)) | View::Everyone(p) | View::Drive(_, p)) => {
                self.scope() == crate::foldertree::Scope::WithSubfolders && self.has_subfolders(p)
            }
            _ => false,
        }
    }

    pub(super) fn has_subfolders(&self, p: &str) -> bool {
        self.index().drive_kids.get(p).is_some_and(|n| *n > 0)
    }

    pub(super) fn scope_counts(&self, p: &str) -> (u64, u64) {
        let ix = self.index();
        let here = ix.drive_files_in.get(p).copied().unwrap_or(0);
        let kids = ix.drive_kids.get(p).copied().unwrap_or(0);
        let all = ix.subtree.get(p).copied().unwrap_or(0);
        (here + kids, all)
    }

    /// Card 170 (one counter, E5): what a folder holds with its subfolders, for every folder at
    /// once: each file and each subfolder below it, once. The tree's numbers and the header's
    /// "N with subfolders" both read this, so they can never disagree (they did: 64 against 65,
    /// the tree counted files only). Kept in the listing's index (card 337: it was a pass over
    /// every file on every frame).
    pub(super) fn subtree_counts(&self) -> Rc<HashMap<String, u64>> {
        self.index().subtree.clone()
    }

    fn subtree_counts_now(&self) -> HashMap<String, u64> {
        let mut counts: HashMap<String, u64> = HashMap::new();
        let mut bump = |path: &str, include_self: bool| {
            let mut at = path;
            let mut first = true;
            loop {
                if include_self || !first {
                    *counts.entry(at.to_string()).or_default() += 1;
                }
                first = false;
                match at.rfind('/') {
                    Some(i) => at = &at[..i],
                    None => break,
                }
            }
            // The whole drive ("" = everything, as in_scope reads it).
            if !path.is_empty() {
                *counts.entry(String::new()).or_default() += 1;
            }
        };
        for f in self.files.iter().filter(|f| self.drive_path(&f.folder)) {
            bump(&f.folder, true);
        }
        for f in self.folders.iter().filter(|f| !f.path.is_empty() && self.drive_path(&f.path)) {
            bump(&f.path, false);
        }
        counts
    }

    /// Who owns a folder, by name, for the view-only count line and note; none when the account
    /// is gone (an empty owner, or one not among the server's people).
    pub(super) fn folder_owner(&self, p: &str) -> Option<String> {
        let owner = self.folder(p).map(|f| f.owner.as_str()).unwrap_or_default();
        let gone = owner.is_empty() || (!self.people.is_empty() && !self.people.contains_key(owner));
        (!gone).then(|| self.person(owner))
    }

    /// The shown folder is one I can only look at (shared with me as a viewer).
    pub(super) fn view_only(&self) -> bool {
        matches!(self.view.as_ref(), Some(View::Shared(Some(p))) if self.folder(p).is_some_and(|f| !may_edit(&f.role)))
            || self.shown_drive().is_some_and(|d| !d.editor_or_more())
    }

    /// The folder new things go into from here (None: nowhere here, e.g. Recent).
    fn here(&self) -> Option<String> {
        match self.view.as_ref()? {
            // Card 116: a server folder given as "Can view" takes nothing new.
            View::Mine(p) => (!self.view_only_here()).then(|| p.clone()),
            View::Shared(Some(p)) => self.folder(p).filter(|f| may_edit(&f.role)).map(|_| p.clone()),
            View::Drive(id, p) => self.drive_info(id).filter(|d| d.editor_or_more()).map(|_| p.clone()),
            View::Everyone(p) if !p.is_empty() && !self.view_only_here() => Some(p.clone()),
            _ => None,
        }
    }

    // ------------------------------------------------------------ what's shown

    /// The folders and files of the current place (or the search results).
    /// What the folder shown holds (or the search found), sorted. Kept until the listing, view,
    /// sort or search changes (card 191: a folder of 5,000 files was filtered and sorted every frame).
    /// Shared with the memo (card 337): callers borrow the rows, nothing is copied per frame.
    /// The files are in their groups already (card 616), so that everything that reads them, such as
    /// the next picture in the viewer, has the order on the page.
    fn contents(&self) -> ShownRows {
        let key = (
            SearchKey {
                listing: self.listing_key(),
                q: self.finder.search.trim().to_lowercase(),
                view: self.view.clone(),
                sort: (self.sort.sort_by, self.sort.descending),
                filters: self.filters.clone(),
                found_for: self.finder.found_for.clone(),
            },
            self.lazy.scope_all,
            self.sort.mixed,
            self.group_key(),
        );
        if let Some((k, rows)) = self.memo.borrow().shown.as_ref()
            && *k == key
        {
            return rows.clone();
        }
        let (folders, mut files) = self.contents_now();
        if let Some(group) = &key.3 {
            files = self.group_files(group, files);
        }
        let rows: ShownRows = (folders.into(), files.into());
        self.memo.borrow_mut().shown = Some((key, rows.clone()));
        rows
    }

    fn contents_now(&self) -> (Vec<FolderRow>, Vec<FileRow>) {
        let drive_folders = || self.folders.iter().filter(|f| self.drive_path(&f.path));
        let drive_files = || self.files.iter().filter(|f| self.drive_path(&f.folder));
        let q = self.finder.search.trim().to_lowercase();
        if !q.is_empty() {
            let key = SearchKey {
                listing: self.listing_key(),
                q: q.clone(),
                view: self.view.clone(),
                sort: (self.sort.sort_by, self.sort.descending),
                filters: self.filters.clone(),
                found_for: self.finder.found_for.clone(),
            };
            if let Some((k, folders, files)) = self.memo.borrow().search.as_ref()
                && *k == key
            {
                return (folders.clone(), files.clone());
            }
            self.memo.borrow_mut().search_runs += 1;
            let fl = &self.filters;
            let now = filters::Now::get();
            let scope = self.search_scope();
            let root_extra = self.mine_root().is_some_and(in_extra);
            let in_scope = |path: &str| match scope {
                Some(top) => under(path, top),
                None => root_extra || !in_extra(path),
            };
            let drive_folders = || drive_folders().filter(|f| in_scope(&f.path) && Some(f.path.as_str()) != scope);
            let drive_files = || drive_files().filter(|f| in_scope(&f.folder));
            let folders = drive_folders()
                .filter(|f| name_of(&f.path).to_lowercase().contains(&q) && Some(f.path.as_str()) != self.mine_root() && f.path.contains('/'))
                .collect::<Vec<_>>();
            let stats = (fl.any() && !folders.is_empty()).then(|| self.all_folder_stats());
            let newest = |p: &str| stats.as_ref().and_then(|m| m.get(p)).map_or(0, |s| s.0);
            let folders = folders.into_iter().filter(|f| !fl.any() || fl.folder_ok(f, &self.space, newest(&f.path), now)).cloned().collect();
            let text = self.finder.found_for.to_lowercase() == q;
            let files = drive_files()
                .filter(|f| {
                    (f.name.to_lowercase().contains(&q) || (text && self.finder.found.contains_key(&f.id))) && fl.file_ok(f, &self.space, now)
                })
                .cloned()
                .collect();
            let (mut folders, mut files) = self.sorted(folders, files);
            self.finder.search_matches.set((folders.len(), files.len()));
            folders.truncate(SEARCH_SHOWN);
            files.truncate(SEARCH_SHOWN);
            self.memo.borrow_mut().search = Some((key, folders.clone(), files.clone()));
            return (folders, files);
        }
        let (folders, files): (Vec<FolderRow>, Vec<FileRow>) = match self.view.clone() {
            Some(View::Mine(p) | View::Shared(Some(p)) | View::Everyone(p) | View::Drive(_, p)) if self.lazy.scope_all => {
                (Vec::new(), drive_files().filter(|f| in_scope(&f.folder, &p)).cloned().collect())
            }
            Some(View::Mine(p) | View::Shared(Some(p)) | View::Everyone(p) | View::Drive(_, p)) => (
                drive_folders().filter(|f| parent_of(&f.path) == p && !f.path.is_empty() && f.path != p).cloned().collect(),
                drive_files().filter(|f| f.folder == p).cloned().collect(),
            ),
            Some(View::Shared(None)) => (
                drive_folders().filter(|f| self.shared_folders.contains(&f.path)).cloned().collect(),
                drive_files().filter(|f| self.shared_files.contains(&f.id)).cloned().collect(),
            ),
            Some(View::Sharing) => {
                (drive_folders().filter(|f| f.sharing.is_some()).cloned().collect(), drive_files().filter(|f| f.sharing.is_some()).cloned().collect())
            }
            Some(View::Starred) => (drive_folders().filter(|f| f.starred).cloned().collect(), drive_files().filter(|f| f.starred).cloned().collect()),
            Some(View::Recent) => {
                let mut files: Vec<FileRow> = drive_files().filter(|f| f.opened.is_some()).cloned().collect();
                files.sort_by_key(|f| std::cmp::Reverse(f.opened));
                files.truncate(60);
                return (Vec::new(), files);
            }
            // An app's home (Sheets, Docs, Slides, Kanban) follows the Sort menu like any folder
            // (card 249: it was always newest first, whatever Sort said).
            Some(View::Kind(kind)) => (Vec::new(), drive_files().filter(|f| filters::kind_of(&f.name) == kind).cloned().collect()),
            Some(View::Storage) => {
                let mut files: Vec<FileRow> = drive_files().filter(|f| !self.accounts || f.owner == self.space).cloned().collect();
                files.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
                files.truncate(200);
                return (Vec::new(), files);
            }
            Some(View::Bin | View::Drives | View::DriveBin(_)) | None => (Vec::new(), Vec::new()),
        };
        self.sorted(folders, files)
    }

    /// A folder's date and total size, wherever they are shown, sorted or filtered by: the newest
    /// change of everything in it, else (no file in it that we know of) the folder's own date, else 0.
    /// From the sums kept for the whole listing (card 184: this was a pass over every file for
    /// each folder drawn, on every frame).
    fn folder_stats(&self, path: &str) -> (i64, u64) {
        self.all_folder_stats().get(path).copied().unwrap_or_default()
    }

    fn listing_key(&self) -> ListingKey {
        ListingKey {
            generation: self.listing_gen,
            files: (self.files.len(), self.files.as_ptr() as usize),
            folders: (self.folders.len(), self.folders.as_ptr() as usize),
            place: format!("{}|{}|{:?}|{:?}", self.accounts, self.space, self.my_files_library, self.lazy.extra_folders),
        }
    }

    /// `folder_stats` of every folder that holds files or has a date of its own, in one pass over the files
    /// (card 184: `folder_stats` per folder was a pass over every file for each folder).
    /// Kept until the listing changes.
    fn all_folder_stats(&self) -> FolderSums {
        let key = self.listing_key();
        if let Some((k, m)) = self.memo.borrow().stats.as_ref()
            && *k == key
        {
            return m.clone();
        }
        let mut m: HashMap<&str, (i64, u64)> = HashMap::new();
        for f in self.files.iter().filter(|f| self.drive_path(&f.folder)) {
            let mut p = f.folder.as_str();
            loop {
                let e = m.entry(p).or_default();
                *e = (e.0.max(f.modified), e.1 + f.size);
                match p.rsplit_once('/') {
                    Some((up, _)) => p = up,
                    None => break,
                }
            }
        }
        // No file below (or one in a linked server folder that nobody opened yet): its own date (card 616).
        for f in &self.folders {
            if let Some(own) = f.own_date {
                let e = m.entry(&f.path).or_default();
                if e.0 <= 0 {
                    e.0 = own;
                }
            }
        }
        let m: FolderSums = Rc::new(m.into_iter().map(|(p, v)| (p.to_string(), v)).collect());
        self.memo.borrow_mut().stats = Some((key, m.clone()));
        m
    }

    /// What an item sorts by (name, date or size), as a comparable key.
    fn sort_key(&self, name: &str, date: i64, size: u64) -> (i64, u64, String) {
        match self.sort.sort_by {
            1 => (date, 0, name.to_lowercase()),
            2 => (0, size, name.to_lowercase()),
            _ => (0, 0, name.to_lowercase()),
        }
    }

    /// Sorts `items` by the chosen sort. Each file and folder is looked up once through a map
    /// (card 184: a look-up through every file per item made a search of 33,000 files freeze).
    fn sort_items(&self, items: &mut [Item]) {
        let stats = (self.sort.sort_by != 0 && items.iter().any(|i| matches!(i, Item::Folder(_)))).then(|| self.all_folder_stats());
        let ids: HashSet<&str> = items.iter().filter_map(|i| if let Item::File(id) = i { Some(id.as_str()) } else { None }).collect();
        let files: HashMap<&str, &FileRow> = self.files.iter().filter(|f| ids.contains(f.id.as_str())).map(|f| (f.id.as_str(), f)).collect();
        // Reversed before and after, equal ones keep the order they came in both ways: the files are
        // sorted alone and once more among the folders, and must stand in one order (card 616).
        if self.sort.descending {
            items.reverse();
        }
        items.sort_by_cached_key(|i| match i {
            Item::Folder(p) => {
                let (d, s) = stats.as_ref().and_then(|m| m.get(p.as_str()).copied()).unwrap_or_default();
                self.sort_key(&self.folder_label(p), d, s)
            }
            Item::File(id) => files.get(id.as_str()).map_or_else(|| self.sort_key("", 0, 0), |f| self.sort_key(&f.name, f.modified, f.size)),
        });
        if self.sort.descending {
            items.reverse();
        }
        // A folder just made stays first until it is named (to-do 3 row 15).
        if let Some(p) = &self.just_made
            && let Some(k) = items.iter().position(|i| matches!(i, Item::Folder(f) if **f == *p))
        {
            items[..=k].rotate_right(1);
        }
    }

    fn sorted(&self, folders: Vec<FolderRow>, files: Vec<FileRow>) -> (Vec<FolderRow>, Vec<FileRow>) {
        let mut fo: Vec<Item> = folders.iter().map(|f| Item::Folder(f.into())).collect();
        let mut fi: Vec<Item> = files.iter().map(|f| Item::File(f.id.clone())).collect();
        self.sort_items(&mut fo);
        self.sort_items(&mut fi);
        // Back from items to rows through maps (card 184: a find per item was 33,000² steps).
        let mut by_path: HashMap<String, FolderRow> = folders.into_iter().map(|f| (f.path.clone(), f)).collect();
        let mut by_id: HashMap<String, FileRow> = files.into_iter().map(|f| (f.id.clone(), f)).collect();
        let fo = fo.iter().filter_map(|i| if let Item::Folder(p) = i { by_path.remove(p.as_str()) } else { None }).collect();
        let fi = fi.iter().filter_map(|i| if let Item::File(id) = i { by_id.remove(id) } else { None }).collect();
        (fo, fi)
    }

    /// Everything shown, in the order shown: folders first (the default) or mixed in by the sort.
    /// Kept per set of rows from `contents()` (card 337 step 2): a frame shares it, copying no keys.
    fn shown_order(&self) -> Rc<[Item]> {
        let rows = self.contents();
        if let Some((r, order, _)) = self.memo.borrow().order.as_ref()
            && Rc::ptr_eq(&r.0, &rows.0)
            && Rc::ptr_eq(&r.1, &rows.1)
        {
            return order.clone();
        }
        let (order, groups) = self.shown(&rows.0, &rows.1);
        let order: Rc<[Item]> = order.into();
        let mut m = self.memo.borrow_mut();
        m.order_builds += 1;
        m.order = Some((rows, order.clone(), groups.into()));
        order
    }

    /// The headings [`Home::shown_order`] stands under, with how many items each has; none = not grouped.
    fn shown_groups(&self) -> grouping::Groups {
        self.shown_order();
        self.memo.borrow().order.as_ref().map(|(_, _, groups)| groups.clone()).unwrap_or_default()
    }

    fn shown(&self, folders: &[FolderRow], files: &[FileRow]) -> (Vec<Item>, Vec<grouping::Group>) {
        let mut items: Vec<Item> = folders.iter().map(|f| Item::Folder(f.into())).chain(files.iter().map(|f| Item::File(f.id.clone()))).collect();
        if self.sort.mixed && !matches!(self.view, Some(View::Recent | View::Storage)) {
            self.sort_items(&mut items);
        }
        match self.group_key() {
            Some(group) => self.group_items(&group, (folders, files), items, self.sort.mixed),
            None => (items, Vec::new()),
        }
    }

    /// Whether Sort changes the page shown (card 616). Recent, Storage, the Bins and the page of all
    /// shared drives have an order of their own, so they show no Sort button and no Sort commands. What
    /// a search finds does follow Sort, on every page.
    fn sort_works(&self) -> bool {
        self.searching() || !matches!(self.view, Some(View::Recent | View::Storage | View::Bin | View::DriveBin(_) | View::Drives))
    }

    fn save_sort(&self) {
        self.store
            .set_setting("starsheets_home_sort", &format!("{}{}{}", self.sort.sort_by, u8::from(self.sort.descending), u8::from(self.sort.mixed)));
    }

    /// The Sort pill's menu (the pill is the design crate's `sort_pill`, card 250): Sort by,
    /// Sort direction, Group by (where the page has it), Folders at top.
    fn sort_menu_body(&mut self, ui: &mut Ui) {
        {
            house::menu(ui, 240.0);
            let tick = |on: bool| Some(if on { "check" } else { "" });
            house::menu_inset(ui, |ui| house::caps(ui, "Sort by"));
            self.sort_by_rows(ui);
            house::menu_sep(ui);
            house::menu_inset(ui, |ui| house::caps(ui, "Sort direction"));
            let (up, down) = match self.sort.sort_by {
                1 => ("Oldest first", "Newest first"),
                2 => ("Smallest first", "Largest first"),
                _ => ("A–Z", "Z–A"),
            };
            if house::menu_row(ui, tick(!self.sort.descending), up, "", true) {
                self.sort.descending = false;
                self.save_sort();
            }
            if house::menu_row(ui, tick(self.sort.descending), down, "", true) {
                self.sort.descending = true;
                self.save_sort();
            }
            let offers = self.group_offers();
            if !offers.is_empty() {
                house::menu_sep(ui);
                if let Some(by) = grouping::group_rows(ui, &offers, self.grouped_by()) {
                    self.set_group(by);
                }
            }
            if self.has_folders() {
                house::menu_sep(ui);
                let box_icon = if self.sort.mixed { "check_box_outline_blank" } else { "check_box" };
                if house::menu_row(ui, Some(box_icon), "Folders at top", "", true) {
                    self.sort.mixed = !self.sort.mixed;
                    self.save_sort();
                }
            }
        }
    }

    /// What the Sort button says when the pointer is on it: "Sorted by name, grouped by type".
    fn sort_words(&self) -> String {
        let by = ["name", "date modified", "size"].get(self.sort.sort_by as usize).unwrap_or(&"name");
        let group = self.grouped_by().map(|g| format!(", grouped by {}", g.label().to_lowercase()));
        format!("Sorted by {by}{}", group.unwrap_or_default())
    }

    /// Whether the page has folders that Folders at top can move: an app's home has none, but what is
    /// found from there can be folders.
    fn has_folders(&self) -> bool {
        self.searching() || !matches!(self.view, Some(View::Kind(_)))
    }

    /// Whether the page shows what a search found.
    fn searching(&self) -> bool {
        !self.finder.search.trim().is_empty()
    }

    /// The Sort by rows (Sort menu and the Grid ▾ menu).
    fn sort_by_rows(&mut self, ui: &mut Ui) {
        let tick = |on: bool| Some(if on { "check" } else { "" });
        for (i, l) in ["Name", "Date modified", "Size"].iter().enumerate() {
            if house::menu_row(ui, tick(self.sort.sort_by == i as u8), l, "", true) {
                // Dates and sizes read best newest / largest first.
                if self.sort.sort_by != i as u8 {
                    self.sort.descending = i != 0;
                }
                self.sort.sort_by = i as u8;
                self.save_sort();
            }
        }
    }

    fn title(&self) -> Vec<(String, Option<View>)> {
        type Parts = Vec<(String, Option<View>)>;
        let mut parts: Parts = Vec::new();
        fn walk(parts: &mut Parts, top: &str, label: String, path: &str, make: &dyn Fn(String) -> View) {
            parts.push((label, Some(make(top.to_string()))));
            let mut acc = top.to_string();
            for p in path.strip_prefix(top).unwrap_or("").split('/').filter(|p| !p.is_empty()) {
                acc = format!("{acc}/{p}");
                parts.push((p.to_string(), Some(make(acc.clone()))));
            }
        }
        let extra = match &self.view {
            Some(View::Mine(p)) if self.mine_root().is_none_or(|root| !under(p, root) || !in_extra(root)) => {
                self.lazy.extra_folders.iter().find(|top| under(p, top)).cloned()
            }
            _ => None,
        };
        match self.view.clone() {
            // Inside an extra folder: "My files" (the menu lists it under My files, card 170
            // frames 1 and 7), its own name, then the folders below it.
            Some(View::Mine(p)) if let Some(top) = extra => {
                parts.push(("My files".into(), Some(View::Mine(self.mine_root().unwrap_or(&self.space).to_string()))));
                walk(&mut parts, &top, name_of(&top).to_string(), &p, &View::Mine)
            }
            Some(View::Mine(p)) => walk(&mut parts, self.mine_root().unwrap_or(&self.space), "My files".into(), &p, &View::Mine),
            Some(View::Shared(None)) => parts.push(("Shared with me".into(), Some(View::Shared(None)))),
            Some(View::Shared(Some(p))) => {
                parts.push(("Shared with me".into(), Some(View::Shared(None))));
                if let Some(top) = self.shared_folders.iter().find(|t| under(&p, t)).cloned() {
                    walk(&mut parts, &top, name_of(&top).to_string(), &p, &|x| View::Shared(Some(x)));
                }
            }
            Some(View::Everyone(p)) => {
                parts.push(("Everyone's files".into(), Some(View::Everyone(String::new()))));
                if !p.is_empty() {
                    let top = space_of(&p).to_string();
                    let label = self.person(&top);
                    walk(&mut parts, &top, if label == "me" { "My files".into() } else { label }, &p, &View::Everyone);
                }
            }
            Some(View::Drives) => parts.push(("Shared drives".into(), Some(View::Drives))),
            Some(View::Drive(id, p)) => {
                parts.push(("Shared drives".into(), Some(View::Drives)));
                let name = self.drive_info(&id).map_or_else(|| "Shared drive".to_string(), |d| d.name.clone());
                walk(&mut parts, &format!("+{id}"), name, &p, &|x| View::Drive(id.clone(), x));
            }
            Some(View::DriveBin(id)) => {
                parts.push(("Shared drives".into(), Some(View::Drives)));
                let name = self.drive_info(&id).map_or_else(|| "Shared drive".to_string(), |d| d.name.clone());
                parts.push((name, Some(View::Drive(id.clone(), format!("+{id}")))));
                parts.push(("Bin".into(), None));
            }
            Some(View::Sharing) => parts.push(("Sharing".into(), None)),
            Some(View::Recent) => parts.push(("Recent".into(), None)),
            Some(View::Starred) => parts.push(("Starred".into(), None)),
            Some(View::Bin) => parts.push(("Bin".into(), None)),
            Some(View::Storage) => parts.push(("Storage".into(), None)),
            Some(View::Kind(kind)) => parts.push((filters::kind_label(kind).into(), None)),
            None => {}
        }
        parts
    }

    // ------------------------------------------------------------ each frame

    /// Reads Drive's view choices (list/grid, sort, columns, cards, tree): at start, and again
    /// whenever the account's change (signed in, another computer's choice, Reset; card 142 S5).
    fn load_view(&mut self) {
        self.list = self.store.setting("starsheets_home_list") == Some("1".into());
        self.lazy.scope_all = self.store.setting("tree_scope_drive") == Some("all".into());
        self.vo = viewopts::ViewOpts::load(&self.store);
        let s = self.store.setting("starsheets_home_sort").filter(|s| s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()));
        let b = s.as_deref().unwrap_or("000").as_bytes();
        self.sort.sort_by = (b[0] - b'0').min(2);
        self.sort.descending = b[1] == b'1';
        self.sort.mixed = b[2] == b'1';
        self.load_groups();
    }

    pub fn logic(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        {
            let stamp = starbase_design::settings_view::stamp();
            if stamp != self.view_stamp {
                self.view_stamp = stamp;
                if self.booted {
                    self.load_view();
                    self.photos.reread(ctx, &self.store);
                    ctx.request_repaint();
                }
            }
        }
        if !self.booted {
            self.booted = true;
            #[cfg(target_arch = "wasm32")]
            self.boot_board(ctx);
            #[cfg(target_arch = "wasm32")]
            self.boot_notes(ctx);
            self.load_view();
            self.open_dir = self.store.start_dir();
            self.binned = self.store.take_binned();
            self.open_app = self.store.start_app();
            // Card 295: an old link naming only a board or notebook means that app too.
            #[cfg(target_arch = "wasm32")]
            if self.open_app.is_none() {
                self.open_app = appurl::app_for_query(&appurl::current_search());
            }
            #[cfg(target_arch = "wasm32")]
            appurl::listen_for_history(ctx);
            self.start_new(ctx);
            self.photos.boot(&self.store);
            // Card 312 S5b: Photos asks what it needs to start first, before the whole file list.
            if self.open_app.as_deref() == Some("photos") {
                call_any(&self.store, &self.inbox, ctx, Method::Get, "api/home-start".into(), None, |r| {
                    Reply::Started(r.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
                });
            }
            self.refresh(ctx);
        }
        #[cfg(target_arch = "wasm32")]
        if ctx.data_mut(|data| data.remove_temp::<bool>(egui::Id::unique(crate::account::LIBRARY_SETTINGS_CHANGED))).unwrap_or(false) {
            self.refresh(ctx);
        }
        #[cfg(target_arch = "wasm32")]
        if ctx.data_mut(|data| data.remove_temp::<bool>(egui::Id::unique(crate::share::SAVED))).unwrap_or(false) {
            self.refresh(ctx);
        }
        self.store.poll();
        // The desktop: the list again every little while (a save in a spreadsheet window, a
        // conflicted copy, someone else's change on the server).
        #[cfg(not(target_arch = "wasm32"))]
        if !self.loading && gridcraft_ui_egui::monotonic_ms() - self.listed_at > RELIST_MS {
            self.refresh(ctx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        ctx.request_repaint_after(std::time::Duration::from_millis(RELIST_MS as u64));
        if self.photos.on && !self.store.has_photos() {
            self.photos.set_on(&self.store, false);
        }
        // Card 295: the list failed and nothing is coming: stop holding the first frame for an app.
        if !self.loading && self.view.is_none() {
            self.open_app = None;
        }
        #[cfg(target_arch = "wasm32")]
        if !self.notes_hold_address() {
            self.follow_address(ctx);
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(notes) = self.notes.as_mut().filter(|_| kanban::tab_hidden()) {
            notes.unseen_step(ctx);
        }
        self.ask_text_matches(ctx);
        self.lazy_tick(ctx);
        self.folder_watch_tick(ctx);
        self.sync_bin(ctx);
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            match r {
                Reply::PhotoPaths(v) => self.take_photo_paths(&v),
                Reply::Started(v) => self.take_start(ctx, v),
                Reply::ListFailed(seq, e) => {
                    // Only the read that is out can end it; an answer to one given up on is dropped.
                    if seq == self.list_flight.seq && self.list_flight.out {
                        #[cfg(target_arch = "wasm32")]
                        let why = e.clone();
                        self.take_error(self.with_unknown_stars(e));
                        self.list_flight_done(ctx);
                        #[cfg(target_arch = "wasm32")]
                        self.open_pending_board(ctx, Some(&why));
                    }
                }
                Reply::Listed(seq, ..) if seq < self.list_flight.applied => {}
                Reply::Listed(seq, stars, v) => {
                    self.list_flight.applied = seq;
                    self.take_list_read(stars, v);
                    if self.load_failed.is_none() {
                        self.say_binned(ctx);
                    }
                    self.let_go_of_replaced(ctx);
                    if seq == self.list_flight.seq {
                        self.list_flight_done(ctx);
                    }
                    if self.accounts {
                        // The first refresh() asked before `accounts` was known and load_drives skipped it.
                        self.load_drives(ctx);
                        call(&self.store, &self.inbox, ctx, Method::Get, "api/library-paths".into(), None, |b| {
                            Reply::PhotoPaths(serde_json::from_slice(&b).unwrap_or_default())
                        });
                    }
                    self.apply_start_app(ctx);
                    #[cfg(target_arch = "wasm32")]
                    self.open_pending_board(ctx, None);
                    #[cfg(target_arch = "wasm32")]
                    self.notes_listed(ctx);
                }
                Reply::Drive(r) => self.take_drive_reply(ctx, r),
                Reply::ShareNotices(l) => self.share_notices_arrived(ctx, l),
                Reply::BackupNotice(v) => self.backup_notice_arrived(v),
                Reply::ShareNoticeCleared(n, ok) => self.drv.share_notices.deleted(ctx, &n, ok),
                Reply::Bin(ask, r) => self.take_bin(ctx, &ask, r),
                Reply::BinRefused(e) => self.bin_refused(ctx, e),
                Reply::Storage(sizes) => self.storage = Some(sizes),
                Reply::Refresh => self.refresh(ctx),
                Reply::Starred(key, on, r) => self.star_answered(ctx, key, on, r),
                Reply::Uploaded(id, r) => self.uploads.answer(id, r, ctx.input(|i| i.time)),
                Reply::Picked(to, files) => self.take_files(ctx, to, files),
                Reply::PickedFolder(base, files) => self.take_folder(ctx, &base, files),
                Reply::Resumed(files) => self.take_resumed(ctx, files),
                Reply::Read(id, bytes) => self.file_read(ctx, id, bytes),
                Reply::FolderMade(key, dir, answer) => self.folder_made(ctx, key, dir, answer),
                Reply::Copied { start, answer, photos } => {
                    self.copy_answered(ctx, start, &answer);
                    self.refresh(ctx);
                    if !photos {
                        continue;
                    }
                    self.photos.relist_until = ctx.input(|i| i.time) + photos::PASTE_RELIST_FOR;
                    if let Some(f) = self.photos.folder.clone() {
                        self.photos.list(ctx, &self.store, &f);
                    }
                }
                Reply::Made(token, made) => self.new_made(ctx, &token, made),
                Reply::MoveNewFolder(path) => {
                    self.refresh(ctx);
                    if !path.is_empty() {
                        self.undo.made(path.clone());
                        self.copies.made_folder(&path);
                        if let Some(mv) = self.moves.move_to.as_mut() {
                            mv.flow.select_when_listed(path);
                        }
                    }
                }
                Reply::NewFolder(made) => {
                    self.refresh(ctx);
                    let path = made.to_string();
                    self.undo.made(path.clone());
                    // Made from Photos' "+ New": Photos has no rename box, the folder keeps its name.
                    if self.photos.on {
                        // Show it: open Photos' folder list with the new folder's parent expanded.
                        let tab = self.photos.alb.tab;
                        if tab == photos::albums::Tab::Photos {
                            let parent = path.rsplit_once('/').map_or("", |(p, _)| p).to_string();
                            self.photo_nav.tree_open = true;
                            self.photos.ftree.reveal(&parent);
                            self.photos.ftree.expanded.insert(parent);
                        }
                        continue;
                    }
                    self.selected = vec![Item::Folder(made.clone())];
                    self.renaming = Some((Item::Folder(made), name_of(&path).to_string(), true));
                    self.just_made = Some(path);
                }
                Reply::Thumb(id, version, img) => {
                    self.fetching = self.fetching.saturating_sub(1);
                    // Asked for before the look or the version changed: the picture that is wanted now
                    // comes by itself, and may have come first.
                    if self.thumbs.get(&id).is_none_or(|(wanted, _)| *wanted != version) {
                        continue;
                    }
                    #[cfg(test)]
                    page_dark_tests::note(img.as_ref());
                    let t = match img {
                        Some(img) => Thumb::Ready(ctx.load_texture(format!("thumb-{id}"), img, egui::TextureOptions::LINEAR)),
                        None => Thumb::None,
                    };
                    self.thumbs.insert(id, (version, t));
                }
                Reply::ThumbAsIs(id, version, dark) => {
                    if self.thumbs.get(&id).is_none_or(|(wanted, _)| *wanted != version) {
                        self.fetching = self.fetching.saturating_sub(1);
                        continue;
                    }
                    self.ask_thumb(ctx, id, version, if dark { PreviewLook::DarkCopy } else { PreviewLook::AsIs });
                }
                Reply::Activity(id, v) => {
                    if matches!(&self.details, Some((Item::File(i), _)) if *i == id) {
                        self.panel.activity = Some((id, v));
                    }
                }
                Reply::Versions(id, v) => {
                    if matches!(&self.details, Some((Item::File(i), _)) if *i == id) {
                        // The shared client reads the page and adds a further one under the ones shown.
                        let page = match v["error"].as_str() {
                            Some(e) => Err(e.to_string()),
                            None if v.get("error").is_some() => Err("history failed".to_string()),
                            None => Ok(starbase_design::ui::version_client::Listing::parse(&v)),
                        };
                        let c = match &mut self.panel.versions {
                            Some((have, c)) if *have == id => c,
                            slot => &mut slot.insert((id, history::new_client())).1,
                        };
                        c.loaded(page, v["append"].as_bool() == Some(true));
                        c.panel.restoring = false;
                        // Drive shows no preview of a version: nothing to fetch for a pick.
                        c.take_reqs();
                    }
                }
                Reply::Access(n, item, v) => {
                    if n == self.panel.access_asked.get()
                        && let Some((i, a)) = self.details.as_mut()
                        && *i == item
                    {
                        *a = Some(v);
                    }
                }
                Reply::Did(group, r) => self.did(ctx, group, r, false),
                Reply::DidForGood(group, why, error) => {
                    self.undo.cannot(group, why);
                    self.did(ctx, group, error.map_or(Ok(None), Err), false);
                }
                Reply::DidMove(group, name, r) => self.did_move(ctx, group, &name, r),
                Reply::MoveLost(group, name, e) => {
                    self.undo.cannot(group, "It isn't known how that ended: look in both folders.".into());
                    self.did_move(ctx, group, &name, Err(e));
                }
                Reply::Batch(ask, r) => self.batch_reply(ctx, ask, r),
                Reply::Big(ask, r) => self.big_reply(ctx, ask, r),
                Reply::AskBin(r) => self.ask_bin_reply(ctx, r),
                Reply::Copies(ask, r) => self.copies_reply(ctx, ask, r),
                Reply::Moving(start, v) => {
                    // The move is done when its job is (big_ui); an Undo is on its way.
                    if let Some(g) = start.group {
                        self.undo.runs_as_job(g);
                    } else {
                        self.undo_part(ctx, None, true);
                    }
                    self.big_started(ctx, start, &v);
                }
                Reply::NotUndone(step) => self.not_undone(ctx, step),
                Reply::Undone(r) => {
                    self.undone(ctx, r);
                    self.reload_access(ctx);
                }
                Reply::Download(name, bytes) => {
                    if let Err(e) = self.store.download(&name, &bytes) {
                        self.error = Some(e);
                    }
                }
                Reply::Lazy(stars, v) => {
                    self.take_lazy_read(stars, v);
                    self.let_go_of_replaced(ctx);
                }
                Reply::Found(part, answer) => self.take_found(ctx, part, answer),
                Reply::Error(e) => self.take_error(e),
                Reply::Refused(e) => {
                    // Not `take_error`: the list is well, also while it is being read again.
                    self.error = Some(e);
                    self.refresh(ctx);
                }
            }
        }
        self.stars_shown();
        self.list_flight_watchdog(ctx);
        self.flush_quiet_relist(ctx);
        let folder = self.photo_folder();
        let scope_root = self.photo_library.as_ref().and_then(|root| root.as_deref());
        if self.photos.shell.scope_root.as_deref() != scope_root {
            self.photos.shell.scope_root = scope_root.map(str::to_string);
            self.photos.reset_folder();
        }
        theme::sync_dark(ctx, self.wants_dark(folder.is_some()));
        let tab = self.photos.alb.tab;
        if photos::search_left(self.photos.search_tab, tab, &self.finder.search) {
            self.finder.search.clear();
        }
        self.photos.search_tab = tab;
        let query = if folder.is_some() { self.finder.search.as_str() } else { "" };
        self.photos.shell_query(ctx, &self.store, query);
        // Paste is never greyed (card 108): Starbase's own Copy, an https read, or else the shared
        // "Press Ctrl+V now" card (starbase-clipboard's Paste standard).
        self.photos.can_paste = true;
        // Ctrl+V in the grid: make the browser fire its paste event (Firefox fires none on the canvas).
        self.store.paste_catch(folder.is_some() && self.photos.keys_free());
        self.photos.logic(ctx, &self.store, folder);
        self.photo_ends(ctx);
        self.uploads_pump(ctx);
    }

    /// Drive's uploads: two at a time; one refresh when the batch is through.
    fn uploads_pump(&mut self, ctx: &egui::Context) {
        self.uploads.leave_to(&self.photos.up.batch);
        self.photos.up.batch.leave_to(&self.uploads);
        let (inbox, c2) = (self.inbox.clone(), ctx.clone());
        self.uploads.pump(ctx, &self.store, ctx.input(|i| i.time), move |id, r| {
            inbox.borrow_mut().push(Reply::Uploaded(id, r));
            c2.request_repaint();
        });
        self.make_folders(ctx);
        if self.uploads.take_saved() {
            self.refresh(ctx);
        }
        // Resume after a reload: the same files picked again carry on from the server's offset
        // (same name + size + modified date; card 193 Q2), each in its own folder, whatever folder
        // is open now.
        if self.uploads.take_want_pick() {
            let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
            self.store.pick_files(Box::new(move |files| {
                inbox.borrow_mut().push(Reply::Resumed(files));
                ctx.request_repaint();
            }));
        }
    }

    fn want_thumb(&mut self, ctx: &egui::Context, f: &FileRow) {
        // Spreadsheets, documents, photos, videos and PDFs have a picture: other files show their type's
        // icon (so does any file the server has no picture of).
        if items::opens_as(&f.name) != items::Opens::Editor && !matches!(items::file_kind(&f.name), "image" | "video" | "pdf") {
            return;
        }
        // In dark the light and dark pictures are kept apart, so a theme switch fetches again.
        let look = preview_look(&f.name, theme::photo_dark());
        let key = match look {
            PreviewLook::AsIs => f.version.clone(),
            PreviewLook::Paper([r, g, b]) => format!("{}#{r:02X}{g:02X}{b:02X}", f.version),
            PreviewLook::DarkCopy | PreviewLook::Recolour => format!("{}#dark", f.version),
        };
        if self.thumbs.get(&f.id).is_some_and(|(v, _)| *v == key) || self.fetching >= THUMBS_AT_ONCE {
            return;
        }
        // Keep showing the old picture while the new one comes.
        if let Some((v, _)) = self.thumbs.get_mut(&f.id) {
            *v = key.clone();
        } else {
            self.thumbs.insert(f.id.clone(), (key.clone(), Thumb::Loading));
        }
        self.fetching += 1;
        match look {
            PreviewLook::Paper(to) => self.ask_both_thumbs(ctx, f, key, to),
            _ => self.ask_thumb(ctx, f.id.clone(), key, look),
        }
    }

    /// Asks for the light and the dark picture of exactly this version of a document, and repaints them
    /// for the paper `to` when both are there. Two versions are never mixed: each answer is for this one.
    fn ask_both_thumbs(&mut self, ctx: &egui::Context, f: &FileRow, key: String, to: page_dark::Rgb) {
        /// Each picture's answer: `None` = still on its way.
        type Both = [Option<Option<egui::ColorImage>>; 2];
        let both: std::rc::Rc<std::cell::RefCell<Both>> = Default::default();
        for dark in [false, true] {
            let (id, key, both) = (f.id.clone(), key.clone(), both.clone());
            let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
            let url = format!("api/files/{id}/thumb?exact=1&version={}{}", enc(&f.version), if dark { "&dark=1" } else { "" });
            self.store.call(
                ctx,
                Method::Get,
                &url,
                None,
                Box::new(move |answer| {
                    let img = match answer {
                        Ok((200, bytes)) => decode_png(&bytes),
                        _ => None,
                    };
                    let mut b = both.borrow_mut();
                    b[usize::from(dark)] = Some(img);
                    let [Some(light), Some(dark)] = &mut *b else { return };
                    let painted = light.as_ref().zip(dark.as_ref()).and_then(|(l, d)| on_paper(l, d, to));
                    let turned = page_dark::is_dark(to);
                    let near = if turned { dark.take() } else { light.take() };
                    inbox.borrow_mut().push(match painted.or(near) {
                        Some(img) => Reply::Thumb(id, key, Some(img)),
                        None => Reply::ThumbAsIs(id, key, turned),
                    });
                    ctx2.request_repaint();
                }),
            );
        }
    }

    fn ask_thumb(&mut self, ctx: &egui::Context, id: String, version: String, look: PreviewLook) {
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        let url = if look == PreviewLook::DarkCopy { format!("api/files/{id}/thumb?dark=1") } else { format!("api/files/{id}/thumb") };
        self.store.call(
            ctx,
            Method::Get,
            &url,
            None,
            Box::new(move |answer| {
                let img = match answer {
                    Ok((200, bytes)) => decode_png(&bytes).map(|img| shown_picture(look, img)),
                    _ => None,
                };
                inbox.borrow_mut().push(Reply::Thumb(id, version, img));
                ctx2.request_repaint();
            }),
        );
    }

    // ------------------------------------------------------------ drawing

    /// Card 289: one quiet "Reconnecting…" while loads wait for the server (crate::retrying), and
    /// "Starbase was updated   Reload" once the server runs a newer build than this page.
    fn connection_bars(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::message_bar::{reconnecting_bar, updated_bar};
        let look = crate::theme::look();
        if self.store.reconnecting() {
            reconnecting_bar(ctx, look, true);
            return;
        }
        let out = updated_bar(ctx, look, self.store.updated());
        if out.closed {
            self.store.dismiss_update();
        }
        if out.action_clicked {
            #[cfg(target_arch = "wasm32")]
            if let Some(w) = web_sys::window() {
                let _ = w.location().reload();
            }
        }
    }

    /// The file list has arrived: open the app the address named at start-up (card 295). An open
    /// board or notebook in the address opens itself afterwards, so it is not switched here.
    fn apply_start_app(&mut self, ctx: &egui::Context) {
        if self.view.is_none() {
            return;
        }
        let Some(slug) = self.open_app.take() else { return };
        #[cfg(target_arch = "wasm32")]
        if let Some(next) = header::Workspace::of_slug(&slug) {
            if self.pending_board.is_some() || self.pending_notes.is_some() {
                appurl::write(next.slug(), false);
            } else {
                self.switch_workspace_url(ctx, next, false);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (slug, ctx);
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // Photos' folder grid switches the paste catcher on again below; everywhere else it is off.
        self.store.paste_catch(false);
        self.connection_bars(&ctx);
        // Card 295: the address names an app and its page is not ready: draw that app's own plain
        // background (Photos dark), never a frame of Drive first.
        if self.open_app.is_some() {
            theme::sync_dark(&ctx, self.wants_dark(false));
            ui.painter().rect_filled(ui.max_rect(), 0, theme::page());
            return;
        }
        #[cfg(target_arch = "wasm32")]
        if self.kanban.is_some() {
            self.kanban_ui(ui);
            return;
        }
        #[cfg(target_arch = "wasm32")]
        if self.notes.is_some() {
            self.notes_ui(ui);
            return;
        }
        crate::prefetch::tick(&ctx, self.loading, ui.input(|i| i.time));
        starbase_design::browser::install_lost_key_up();
        // Card 570: the photo grid's keys pressed before this frame's click act before it, on the page as it was.
        if self.photo_folder().is_some() && self.photos.keys_first(&ctx, &self.store) {
            self.photo_outs(&ctx);
        }
        self.commands_ui(&ctx);
        self.new_popup_ui(&ctx);
        self.new_drive_ui(&ctx);
        self.drive_members_ui(&ctx);
        self.drive_activity_ui(&ctx);
        self.drive_ask_ui(&ctx);
        let photo_mode = self.photo_folder().is_some();
        ui.painter().rect_filled(ui.max_rect(), 0, theme::page());
        egui::Panel::top("home_top")
            .show_separator_line(false)
            .exact_size(TOP)
            .frame(egui::Frame::NONE.fill(theme::page()).inner_margin(egui::Margin::symmetric(16, 0)))
            .show(ui, |ui| if photo_mode { self.photo_top_ui(ui) } else { self.top_ui(ui) });
        let separate_sidebar = ui.available_width() >= crate::foldertree::DRAWER_BELOW;
        if separate_sidebar {
            // Pages, a rule, then the folder tree (card tree, mockup A); narrower, all of it is in the "Menu" drawer.
            egui::Panel::left("home_left")
                .show_separator_line(false)
                .exact_size(crate::foldertree::left_width(ui.available_width()))
                .resizable(false)
                .frame(egui::Frame::NONE.fill(theme::page()).inner_margin(egui::Margin { left: 12, right: 8, top: 8, bottom: 8 }))
                .show(ui, |ui| {
                    let h = ui.available_height();
                    if photo_mode { self.photo_left_ui(ui, h) } else { self.left_ui(ui, h) }
                });
        }
        // Drive's panel (card 236): beside the list on a wide page, a bottom sheet on a narrow one.
        let panel_area = ui.available_rect_before_wrap();
        let sheet = ui.max_rect().width() <= panel::SHEET_BELOW;
        starbase_design::ui::reserve_side_room(ui, panel::PANEL_ID, self.details.is_some() && !sheet);
        if let Some(m) = self.music.as_mut()
            && m.ui(ui)
        {
            self.music = None;
        }
        self.newest_message();
        self.set_copy_offer();
        let page =
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(theme::card())
                        .corner_radius(egui::CornerRadius { nw: 16, ..Default::default() })
                        .inner_margin(egui::Margin { left: 24, right: 16, top: 16, bottom: 0 }),
                )
                .show(ui, |ui| self.main_ui(ui));
        let page = page.response.rect;
        self.drag_ui(&ctx);
        self.move_to_ui(&ctx);
        self.panel_ui(&ctx, panel_area, sheet);
        self.pending_move_ui(&ctx);
        self.drive_move_ui(&ctx);
        self.drive_notice_ui(&ctx);
        self.share_notice_ui(&ctx);
        self.note_ui(&ctx);
        // Card 271: an Undo asked while the last change was still out runs now it's done.
        self.undo_due(&ctx);
        self.job_ui(&ctx, page);
        self.big_ui(&ctx, page);
        // The photo viewer covers everything and takes the keys while it's open.
        let dialog = self.photos.pick_busy() || self.copies.window_open() || matches!(self.bin_asking, photo_bin::Asking::Person(..));
        let editing = self.photos.editor.is_some();
        let viewer_open = viewer::ui(&mut self.photos, &ctx, &self.store);
        // The photo editor opened or closed this frame (from Drive too): its dark look follows at once (card 178).
        if self.photos.editor.is_some() != editing {
            let folder = self.photo_folder().is_some();
            theme::sync_dark(&ctx, self.wants_dark(folder));
        }
        if self.photos.drive_viewer {
            self.photo_outs(&ctx);
            if !viewer_open {
                self.photos.finish_drive_viewer();
            }
        }
        if !viewer_open && !dialog && !self.file_preview_ui(&ctx) {
            self.keys(&ctx);
        }
        // Photos' Add to album, Add photos and its note: over the grid and the viewer.
        self.photos.overlays(&ctx, &self.store);
        self.copies_ui(&ctx, page);
        self.bin_question_ui(&ctx);
        // Connected to a server, or disconnected: the Drive starts again over the new files.
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = self.connect.ui(&ctx) {
            *self = Home { store, connect: std::mem::take(&mut self.connect), ..Default::default() };
            ctx.request_repaint();
        }
    }

    /// Drive's top bar: the shared app top bar (card 200) with Drive's search. No "Photos" switch
    /// beside the picture any more (card 214): the app switcher behind the logo opens Photos.
    fn top_ui(&mut self, ui: &mut Ui) {
        let bar = TopBar { photos: false, search_id: "home_search", hint: "Search in Drive", target: "drive:search" };
        self.app_top_ui(ui, bar, |_, _, _| {}, |_, _| {});
    }

    /// Drive's and Photos' parts of the ONE app top bar ([`header::app_bar`], card 200; Kanban
    /// draws the same bar, card 213): the app logo and name, the search box starting at the content
    /// panel's left edge, then at the right the account picture and the app's own buttons
    /// (`right`). "+ New" and Upload are at the top of the side menu, not here. `after_search`
    /// runs straight after the box (Photos hangs its suggestions under it).
    pub(in crate::home) fn app_top_ui(
        &mut self,
        ui: &mut Ui,
        bar: TopBar,
        after_search: impl FnOnce(&mut Self, &mut Ui, &egui::Response),
        right: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let app = if bar.photos { "photos" } else { "drive" };
        let shown = header::app_bar(
            ui,
            self,
            app,
            |home, ui| {
                #[cfg(target_arch = "wasm32")]
                {
                    let current = match home.view {
                        _ if bar.photos => header::Workspace::Photos,
                        Some(View::Kind(kind)) => header::Workspace::of_kind(kind).unwrap_or(header::Workspace::Drive),
                        _ => header::Workspace::Drive,
                    };
                    home.workspace_menu(ui, current);
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let _ = home;
                    if bar.photos {
                        header::brand(ui, crate::icons::photos_logo(36.0), "Photos", Some("photo-logo"));
                    } else {
                        header::brand(ui, crate::icons::drive_logo(36.0), "Starbase Drive", None);
                    }
                }
            },
            |home, ui| {
                let input = header::search(ui, &mut home.finder.search, bar.search_id, bar.hint, bar.target);
                after_search(home, ui, &input);
            },
            |home, ui| {
                home.header_account(ui);
                right(home, ui);
            },
        );
        self.top_shown = Some(shown);
    }

    #[cfg(target_arch = "wasm32")]
    fn can_open_photos(&self) -> bool {
        self.store.has_photos() && self.photos_root().is_some() && self.view.is_some()
    }

    #[cfg(target_arch = "wasm32")]
    fn workspace_menu(&mut self, ui: &mut Ui, current: header::Workspace) {
        header::set_slides(self.store.has_slides());
        if let Some(next) = header::workspace(ui, current, self.can_open_photos(), true) {
            self.switch_workspace(ui.ctx(), next);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn switch_workspace(&mut self, ctx: &egui::Context, next: header::Workspace) {
        self.switch_workspace_url(ctx, next, true);
    }

    /// Opens an app and writes its address (card 295): `push` for a real switch (Back returns),
    /// otherwise the entry is replaced (start-up, Back/Forward).
    #[cfg(target_arch = "wasm32")]
    fn switch_workspace_url(&mut self, ctx: &egui::Context, next: header::Workspace, push: bool) {
        use header::Workspace;
        // Photos without a reachable library cannot open: write no address for a page not shown.
        let root = if next == Workspace::Photos {
            let Some(root) = self.photos_root() else { return };
            Some(root.to_string())
        } else {
            None
        };
        appurl::write(next.slug(), push);
        self.finder.search.clear();
        self.photos.set_on(&self.store, root.is_some());
        if let Some(root) = root {
            self.photo_nav = Default::default();
            self.photo_nav.photos_folder = Some(root);
            self.photos.go(photos::albums::Tab::Photos);
            self.photos.open_library();
            self.photos.take_album_link();
        }
        if next == Workspace::Kanban {
            self.refresh(ctx);
        }
        if next == Workspace::Notes {
            self.show_notes();
            self.refresh(ctx);
        }
        if let Some(kind) = next.kind() {
            self.navigate(View::Kind(kind));
        } else if next == Workspace::Drive
            && matches!(self.view, None | Some(View::Kind(_)))
            && let Some(root) = self.mine_root().map(str::to_string)
        {
            self.navigate(View::Mine(root));
        }
        // Each app starts its own Back/Forward through folders: going back to the app before is the
        // browser's entry (one per switch). Left over, index.html saw "not at the top" and pushed a
        // second entry for the same switch, and its Back then went to a folder view of the old app.
        self.back.clear();
        self.forward.clear();
        // Said at once, not next frame: index.html's 300 ms timer must not push a guard in between.
        if let Some(w) = web_sys::window() {
            let _ = js_sys::Reflect::set(&w, &"__ssAtTop".into(), &true.into());
        }
        ctx.request_repaint();
    }

    /// Back/Forward: the app, the board and the notebook the address now names.
    #[cfg(target_arch = "wasm32")]
    fn follow_address(&mut self, ctx: &egui::Context) {
        self.follow_app_history(ctx);
        self.follow_history(ctx);
        self.follow_notes_history(ctx);
    }

    /// Back/Forward: show the app the address now names (card 295). Compared with the app whose
    /// address was written last, not with the page's view: a folder opened inside an app is still
    /// that app, and Back through its folders (index.html's guard) must not switch app.
    #[cfg(target_arch = "wasm32")]
    fn follow_app_history(&mut self, ctx: &egui::Context) {
        if !appurl::take_popped() || self.view.is_none() {
            return;
        }
        let shown = appurl::shown();
        let Some(slug) = appurl::app_after_pop(&shown, &appurl::current_search()) else { return };
        if let Some(next) = header::Workspace::of_slug(&slug) {
            self.switch_workspace_url(ctx, next, false);
        }
        // The app could not open (Photos with its library unavailable): the address goes back to the
        // app still on screen, so it never names a page that is not shown.
        if appurl::shown() != slug {
            let on_screen = if shown.is_empty() { "drive" } else { shown.as_str() };
            appurl::write(on_screen, false);
        }
    }

    fn header_account(&mut self, ui: &mut Ui) {
        #[cfg(target_arch = "wasm32")]
        crate::account::me_ui(ui);
        #[cfg(not(target_arch = "wasm32"))]
        self.connect.menu_ui(ui, &self.store);
    }
}

/// One app's own parts of the shared top bar ([`Home::app_top_ui`], card 200).
pub(in crate::home) struct TopBar {
    /// Photos (logo, workspace) rather than Drive.
    pub(in crate::home) photos: bool,
    pub(in crate::home) search_id: &'static str,
    pub(in crate::home) hint: &'static str,
    pub(in crate::home) target: &'static str,
}

/// A folder's icon: filled in its colour if it has one, else the grey outline (with people on it
/// when it's shared).
fn folder_icon(ui: &Ui, f: &FolderRow, rect: Rect) {
    let img = match f.colour {
        Some(c) => crate::icons::icon("folder_fill").map(|i| i.tint(c)),
        None => crate::icons::icon(if f.shared { "folder_shared" } else { "folder" }),
    };
    if let Some(img) = img {
        img.paint_at(ui, rect);
    }
}

impl Home {
    /// How a folder is called on screen: someone's own folder by their name.
    fn folder_label(&self, path: &str) -> String {
        if self.accounts && !path.contains('/') {
            let p = self.person(&self.owner_of(path));
            return if p == "me" { "My files".into() } else { p };
        }
        name_of(path).to_string()
    }
}

fn size_text(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.0} KB", n as f64 / 1024.0),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", n as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", n as f64 / 1_073_741_824.0),
    }
}

/// Whether a role from the server may change a file or add to a folder: "comment" (documents
/// only) and "view" may not.
/// Why nothing can be added, renamed, moved or deleted in a "Can view" folder (card 116).
/// The greyed menus' reason line (card 116): left-aligned, muted 14 px, with the menu rows' inset.
pub(crate) fn view_only_note(ui: &mut egui::Ui) {
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(crate::house::MENU_INSET, 8)).show(ui, |ui| {
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.add(
                egui::Label::new(egui::RichText::new(VIEW_ONLY).size(crate::house::BODY).color(crate::theme::text_dim()))
                    .wrap()
                    .halign(egui::Align::Min),
            );
        });
    });
}

pub(crate) const VIEW_ONLY: &str = "You can only view this folder. Ask the owner for \"Can change\" to add or change things here.";

/// Whether the folder at `path` is "Can view" for me, from (path, role) of the listed folders
/// and (folder, role) of the listed files. Card 116: a server folder bob added to his Drive is
/// not always in the folder list itself, so the nearest listed folder above decides; with none
/// listed, a file inside that only allows viewing does.
pub(crate) fn view_only_at(folders: &[(&str, &str)], files: &[(&str, &str)], path: &str) -> bool {
    let mut at = path.trim_end_matches('/');
    loop {
        if let Some((_, role)) = folders.iter().find(|(p, _)| p.trim_end_matches('/') == at) {
            return !may_edit(role);
        }
        match at.rfind('/') {
            Some(i) if i > 0 => at = &at[..i],
            _ => break,
        }
    }
    files.iter().any(|(folder, role)| folder.trim_end_matches('/') == path.trim_end_matches('/') && !may_edit(role))
}

pub(crate) fn may_edit(role: &str) -> bool {
    starbase_design::Role::from_you(Some(role)).can_edit()
}

#[cfg(test)]
mod view_only_tests {
    use super::view_only_at;

    /// Card 116: bob opened a "Can view" server folder he added to his Drive. The folder he is in
    /// is not itself in his folder list (only the server folder above it is), and he may reach it
    /// from Shared too: New, right-click and paste must still see it as view-only.
    #[test]
    fn a_can_view_server_folder_is_view_only_however_it_was_reached() {
        let folders = [("bob", "owner"), ("ada/starbase-mounts/NAS", "view")];
        assert!(view_only_at(&folders, &[], "ada/starbase-mounts/NAS"));
        assert!(view_only_at(&folders, &[], "ada/starbase-mounts/NAS/Holiday"));
        // Not listed at all: a view-only file inside decides.
        assert!(view_only_at(&[], &[("x/starbase-mounts/S", "view")], "x/starbase-mounts/S"));
        // My own folders stay writable.
        assert!(!view_only_at(&folders, &[], "bob/Work"));
        assert!(!view_only_at(&[("ada/starbase-mounts/NAS", "edit")], &[], "ada/starbase-mounts/NAS/a"));
    }
}

#[cfg(test)]
mod photo_folder_tests {
    use super::*;

    /// A second Photos folder inside a server folder (starbase-mounts) is part of the library:
    /// it can be picked in Photos > Photos, and the library starts on every folder.
    #[test]
    fn a_picked_server_folder_is_listed_in_photos() {
        let extra = "ada/starbase-mounts/Media/Images/Avatars & Profile Pics";
        let mut home = Home { accounts: true, photo_library: Some(Some("ada/Photos".into())), ..Default::default() };
        assert!(!home.photo_folder_listed("ada/Photos", extra));
        home.take_photo_paths(&serde_json::json!({"photos": [
            {"id": "1", "path": "ada/Photos"},
            {"id": "2", "path": extra},
            {"id": "3", "path": "ada/gone", "available": false},
        ]}));
        assert_eq!(home.photo_extras, [extra]);
        assert!(home.photo_folder_listed("ada/Photos", extra));
        assert_eq!(home.photos.shell.scope, photos::shell::Scope::All);
    }

    /// Card 261: "Only these folders" is kept as the picks Photos asks for; "all" keeps none.
    #[test]
    fn only_these_folders_become_the_photos_picks() {
        let mut home = Home { accounts: true, space: "ada".into(), photo_library: Some(Some("ada/Pics".into())), ..Default::default() };
        home.take_photo_paths(&serde_json::json!({"photos_mode": "only", "photos": [], "photos_only": [
            {"id": "1", "path": "ada/Pics"}, {"id": "2", "path": "ada/Gone", "available": false},
        ]}));
        assert_eq!(home.photos.picks, Some(("ada".to_string(), vec!["ada/Pics".to_string()])));
        assert_eq!(photos::picked_below("ada", home.photos.picks.as_ref()), Some(vec!["ada/Pics".to_string()]));
        home.take_photo_paths(&serde_json::json!({"photos_mode": "all", "photos": [], "photos_only": []}));
        assert_eq!(home.photos.picks, None);
    }

    /// Card 170 verify: a folder shared with me, shown in Photos' side menu, opens (it fell back
    /// to My files), and so do its subfolders and Everyone's account rows; others still don't.
    #[test]
    fn a_shared_row_in_the_photos_menu_opens() {
        use crate::foldertree::{Kind, Node};
        let mut home = Home { accounts: true, photo_library: Some(Some("ada".into())), ..Default::default() };
        assert!(!home.photo_folder_listed("ada", "bob/Bob trip"));
        home.photos.ftree.nodes = vec![
            Node { id: "ada".into(), name: "My files".into(), kind: Kind::MyFiles, ..Default::default() },
            Node { id: "bob/Bob trip".into(), name: "Bob trip".into(), kind: Kind::Shared, ..Default::default() },
            Node { id: "e:".into(), name: "Everyone's files".into(), kind: Kind::Everyone, ..Default::default() },
            Node { id: "e:cara".into(), name: "Cara".into(), parent: Some("e:".into()), kind: Kind::Everyone, ..Default::default() },
        ];
        assert!(home.photo_folder_listed("ada", "bob/Bob trip"));
        assert!(home.photo_folder_listed("ada", "bob/Bob trip/Day 1"));
        assert!(home.photo_folder_listed("ada", "cara/Holidays"));
        assert!(!home.photo_folder_listed("ada", "bob/Other"));
        // The header names the row, not "My files" (card 170 verify c170h, 2026-12-02).
        assert_eq!(home.photo_row_of("bob/Bob trip/Day 1"), Some(("bob/Bob trip".into(), "Bob trip".into())));
        assert_eq!(home.photo_row_of("cara/Holidays"), Some(("cara".into(), "Cara".into())));
        assert_eq!(home.photo_row_of("bob/Other"), None);
    }
}

#[cfg(test)]
mod info_save_keeps_viewer_tests {
    //! #380: typing a Title in the Photos viewer's Info panel (opened from Drive) and leaving the
    //! box must save it and keep the viewer open, with the whole home screen running (no browser).
    use super::*;
    use crate::store::{Done, Store};
    use std::cell::RefCell;

    #[derive(Default)]
    struct Fake {
        calls: RefCell<Vec<(Method, String)>>,
    }

    impl Store for Fake {
        fn call(&self, ctx: &egui::Context, method: Method, url: &str, body: Option<Vec<u8>>, done: Done) {
            self.call_if(ctx, method, url, body, None, done);
        }
        fn call_if(&self, _: &egui::Context, method: Method, url: &str, _: Option<Vec<u8>>, _: Option<String>, done: Done) {
            self.calls.borrow_mut().push((method, url.to_string()));
            let a = match method {
                Method::Get if url.starts_with("api/photos/info/") => {
                    br#"{"writable":true,"folder":"ann/Trip","etag":"e1","info":{"title":"","caption":""}}"#.to_vec()
                }
                Method::Put if url.starts_with("api/photos/info/") => br#"{"etag":"e2"}"#.to_vec(),
                _ => b"{}".to_vec(),
            };
            done(Ok((200, a)));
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

    /// The home screen, and where the Info panel's parts were drawn in the latest frame.
    struct St(Home, HashMap<String, Rect>);

    fn click_at(h: &mut egui_kittest::Harness<'static, St>, at: egui::Pos2) {
        h.event(egui::Event::PointerMoved(at));
        h.run();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run();
        }
    }

    /// Drive open on a folder, the picture open in the viewer, Info open, "Bay" typed in Title.
    fn typed_title(fake: &Rc<Fake>) -> egui_kittest::Harness<'static, St> {
        let mut home = Home::with_store(Backend(fake.clone()));
        home.photos.open_from_drive(vec![photos::Pic { id: "p1".into(), name: "IMG_1.jpg".into(), ..Default::default() }], 0);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
            |ui, st: &mut St| {
                // As web.rs runs it: the answers (here the save's) are applied in logic, before the frame.
                st.0.logic(ui.ctx());
                st.0.ui(ui);
                for t in [
                    "viewer:info:field:title",
                    "viewer:info-panel",
                    "viewer:info:edit:title",
                    "viewer:bar",
                    "viewer:info:folder",
                    "viewer:info:field:caption",
                ] {
                    if let Some(r) = house::target_rect(ui.ctx(), t) {
                        st.1.insert(t.into(), r);
                    }
                }
            },
            St(home, HashMap::new()),
        );
        h.run();
        if !h.state().0.photos.viewer.as_ref().is_some_and(|v| v.info) {
            h.key_press(egui::Key::I);
            h.run();
        }
        for _ in 0..5 {
            h.run();
        }
        // The details as the server sends them for a picture the user may change.
        h.state_mut().0.photos.info_detail =
            Some(("p1".into(), serde_json::json!({"writable": true, "folder": "ann/Trip", "etag": "e1", "info": {"title": "", "caption": ""}})));
        h.run();
        h.run();
        let r = *h.state().1.get("viewer:info:edit:title").expect("the Title's edit button is shown");
        click_at(&mut h, r.center());
        h.run();
        h.event(egui::Event::Text("Bay".into()));
        h.run();
        assert_eq!(
            h.state().0.photos.info_edit.as_ref().map(|e| (e.0.as_str(), e.1.text())),
            Some(("title", "Bay")),
            "typing goes into the Title box"
        );
        h
    }

    fn still_open(h: &mut egui_kittest::Harness<'static, St>, fake: &Fake, how: &str) {
        // A few frames: the save's answer lands and is applied (it once emptied the viewer's pictures).
        for _ in 0..4 {
            h.run();
        }
        assert_eq!(h.state().0.photos.pics.len(), 1, "{how}: the viewer's picture is still there after the save");
        assert!(h.state().0.photos.viewer.is_some(), "{how}: the viewer is still open");
        assert!(h.state().0.photos.drive_viewer, "{how}: still the viewer over Drive");
        assert!(fake.calls.borrow().iter().any(|(m, u)| *m == Method::Put && u.starts_with("api/photos/info/")), "{how}: the Title was saved");
    }

    #[test]
    fn leaving_the_title_box_saves_and_keeps_the_viewer_open() {
        let fake = Rc::new(Fake::default());
        let mut h = typed_title(&fake);
        h.key_press(egui::Key::Tab);
        h.run();
        h.run();
        still_open(&mut h, &fake, "Tab");

        let fake = Rc::new(Fake::default());
        let mut h = typed_title(&fake);
        let r = *h.state().1.get("viewer:info-panel").expect("the Info panel");
        click_at(&mut h, egui::pos2(r.center().x, r.bottom() - 10.0));
        h.run();
        still_open(&mut h, &fake, "click elsewhere in the panel");
    }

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

    /// Card 178: Drive in its light look, a picture opened from Drive, then Edit. The editor is the
    /// one Photos uses (same labels), wears the dark look with readable labels, and closing it
    /// puts Drive's light look back.
    #[test]
    fn the_editor_opened_from_a_light_drive_is_dark_and_drive_is_light_again_after() {
        use egui_kittest::kittest::Queryable as _;
        crate::theme::set_photo_dark(false);
        let fake = Rc::new(Fake::default());
        let mut home = Home::with_store(Backend(fake.clone()));
        home.photos.open_from_drive(vec![photos::Pic { id: "p1".into(), name: "IMG_1.jpg".into(), ..Default::default() }], 0);
        // The picture arrives on another thread, and on a busy machine that wakes the page a few times more than four.
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).with_max_steps(30).build_ui_state(
            |ui, st: &mut St| {
                st.0.logic(ui.ctx());
                st.0.ui(ui);
            },
            St(home, HashMap::new()),
        );
        // As the app starts: the house theme in its light look (egui's own default may be dark).
        // The app's faces first, as native.rs/web.rs do: the house theme draws in the "ui" family.
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        crate::theme::install(&h.ctx);
        h.run();
        assert!(!crate::theme::photo_dark() && !h.ctx.global_style().visuals.dark_mode, "Drive starts light");
        // Edit, as the viewer's Edit button does it.
        let ctx = h.ctx.clone();
        let store = h.state().0.store.clone();
        h.state_mut().0.photos.editor = Some(photo_edit::Editor::open(&ctx, &store, "p1", "IMG_1.jpg"));
        for _ in 0..3 {
            h.run();
        }
        assert!(crate::theme::photo_dark(), "the editor wears Photo Mode's dark look over a light Drive");
        assert!(h.ctx.global_style().visuals.dark_mode, "dark egui visuals while editing");
        // The same panel as in Photos: the Adjust tab's slider names are there.
        for label in ["Brightness", "Contrast"] {
            assert!(h.query_all_by_label(label).next().is_some(), "no {label} slider in the editor");
        }
        let v = h.ctx.global_style().visuals.clone();
        let text = v.override_text_color.unwrap_or(v.widgets.noninteractive.fg_stroke.color);
        for (what, bg) in [("panel", crate::theme::card()), ("page", crate::theme::page()), ("egui panel", v.panel_fill)] {
            let r = contrast(text, bg);
            assert!(r >= 4.5, "label text on the {what} contrasts only {r:.2}:1");
        }
        let r = contrast(crate::theme::text(), crate::theme::card());
        assert!(r >= 4.5, "house text on the editor panel contrasts only {r:.2}:1");
        // Close the editor: Drive is light again.
        h.state_mut().0.photos.editor = None;
        for _ in 0..3 {
            h.run();
        }
        assert!(!crate::theme::photo_dark() && !h.ctx.global_style().visuals.dark_mode, "Drive is light again after the editor");
    }
}

#[cfg(test)]
mod search_speed_tests {
    use super::*;

    /// 33,000 files over 3,300 folders, named like the account that froze (card 184).
    fn big() -> Home {
        let mut home = Home::default();
        home.view = Some(View::Mine(String::new()));
        home.folders = (0..3_300).map(|d| FolderRow { path: format!("ada/d{d:04}"), ..Default::default() }).collect();
        home.files = (0..33_000)
            .map(|i| FileRow {
                id: format!("id{i}"),
                name: format!("f{i:05}.txt"),
                folder: format!("ada/d{:04}", i % 3_300),
                modified: i64::from(i),
                size: 10,
                ..Default::default()
            })
            .collect();
        home
    }

    /// Card 184: typing "f", "f0", "f07" in an account with 33,000 files froze the page: sorting
    /// looked each match up through every file (33,000² steps), and every match was drawn. Now each
    /// keystroke's results come back quickly, sorted, and cut at SEARCH_SHOWN with the full count kept.
    #[test]
    fn a_search_of_33k_files_answers_quickly() {
        let mut home = big();
        for sort_by in [0, 1, 2] {
            home.sort.sort_by = sort_by;
            for q in ["f", "f0", "f07"] {
                home.finder.search = q.into();
                let t = std::time::Instant::now();
                let (_, files) = home.contents();
                let order = home.order();
                let took = t.elapsed();
                // Debug build, shared CI box: generous, but the old code took minutes here.
                assert!(took < std::time::Duration::from_secs(3), "{q} sort {sort_by}: {took:?}");
                assert!(files.len() <= SEARCH_SHOWN && order.len() <= 2 * SEARCH_SHOWN);
                assert!(files.iter().all(|f| f.name.contains(q)));
            }
        }
        home.sort.sort_by = 0;
        home.finder.search = "f".into();
        let (_, files) = home.contents();
        assert_eq!(home.finder.search_matches.get().1, 33_000, "the full count is kept for the note");
        assert_eq!(files.len(), SEARCH_SHOWN);
        assert_eq!(files[0].name, "f00000.txt", "the first of the sorted matches are the ones shown");
        home.finder.search = "f07".into();
        let (_, files) = home.contents();
        assert_eq!(home.finder.search_matches.get().1, 1_000);
        home.sort.sort_by = 1;
        home.sort.descending = true;
        let (_, newest) = home.contents();
        assert_eq!(newest[0].name, "f07999.txt", "newest first still sorts the whole match set");
        assert_eq!(files.len(), SEARCH_SHOWN);
    }

    /// Card 249: an app's home (here Docs) follows the Sort menu like a folder does; it was always
    /// newest first whatever Sort said.
    #[test]
    fn an_app_home_follows_the_sort_menu() {
        let mut home = Home::default();
        home.view = Some(View::Kind("doc"));
        home.files = [("b.docx", 3), ("a.docx", 1), ("c.docx", 2), ("x.xlsx", 9)]
            .into_iter()
            .map(|(n, m)| FileRow { id: n.into(), name: n.into(), folder: "ada".into(), modified: m, size: m as u64, ..Default::default() })
            .collect();
        let names = |h: &Home| h.contents().1.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        home.sort.sort_by = 0;
        home.sort.descending = false;
        assert_eq!(names(&home), ["a.docx", "b.docx", "c.docx"], "by name, A to Z; other kinds left out");
        home.sort.descending = true;
        assert_eq!(names(&home), ["c.docx", "b.docx", "a.docx"], "by name, Z to A");
        home.sort.sort_by = 1;
        assert_eq!(names(&home), ["b.docx", "c.docx", "a.docx"], "newest first");
        home.sort.descending = false;
        assert_eq!(names(&home), ["a.docx", "c.docx", "b.docx"], "oldest first");
    }

    /// Folder dates/sizes for sorting come from one pass and match the per-folder sum.
    #[test]
    fn folder_contents_are_kept_until_the_listing_or_sort_changes() {
        let mut home = big();
        home.view = Some(View::Mine("ada".into()));
        let (fo, fi) = home.contents();
        assert!(home.memo.borrow().shown.is_some(), "card 191: kept");
        assert_eq!(home.contents().0.len(), fo.len());
        // A new file arrives (a new listing): the kept list is not used.
        let mut f = fi.first().cloned().unwrap_or_default();
        f.id = "new-191".into();
        f.name = "aaa-191.txt".into();
        f.folder = "ada".into();
        home.files.push(f);
        home.listing_gen += 1;
        assert!(home.contents().1.iter().any(|f| f.id == "new-191"), "a new listing is shown");
        // Another sort: sorted again.
        home.sort.descending = !home.sort.descending;
        let again = home.contents().1;
        assert_eq!(again.first().map(|f| f.id.clone()), home.contents_now().1.first().map(|f| f.id.clone()));
    }

    #[test]
    fn folder_stats_in_one_pass_match_the_slow_way() {
        let home = big();
        let all = home.all_folder_stats();
        for p in ["ada", "ada/d0000", "ada/d0123", "ada/d3299"] {
            let slow = home.files.iter().filter(|f| under(&f.folder, p)).fold((0, 0), |(t, s), f| (t.max(f.modified), s + f.size));
            assert_eq!(all.get(p).copied().unwrap_or_default(), slow, "{p}");
            assert_eq!(home.folder_stats(p), slow, "{p}");
        }
        assert!(under("ada/d1/x", "ada/d1") && under("ada", "ada") && !under("ada/d10", "ada/d1") && !under("ad", "ada"));
    }

    /// The processor time this thread has had: waiting for a busy machine is not in it. The real
    /// clock where the system doesn't say (no such file, or a kernel that keeps it at 0: a thread
    /// that can ask has worked).
    fn worked() -> std::time::Duration {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let start = START.get_or_init(std::time::Instant::now);
        std::fs::read_to_string("/proc/thread-self/schedstat")
            .ok()
            .and_then(|s| s.split(' ').next()?.parse().ok())
            .filter(|&ns: &u64| ns > 0)
            .map_or_else(|| start.elapsed(), std::time::Duration::from_nanos)
    }

    /// Card 184 bench: the 33,000-file account drawn in a real egui frame. Prints (a) one key
    /// typed, (b) a frame while results show, (c) an idle frame after; `--nocapture` to read them.
    /// The pause in the typing is given by the test, not by the clock: on a busy machine the frames
    /// took longer than `TEXT_ASK_MS`, and the question then sent made one more search (card 604).
    fn frames(q: &str) -> [std::time::Duration; 3] {
        let mut home = big();
        home.view = Some(View::Mine("ada".into()));
        let mut h =
            egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 720.0)).build_ui_state(|ui, home: &mut Home| home.frame_for_test(ui), home);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        crate::theme::install(&h.ctx);
        h.step();
        h.step();
        let time = |h: &mut egui_kittest::Harness<'_, Home>| {
            let t = worked();
            h.step();
            worked().saturating_sub(t)
        };
        // Words in the box, the typing going on until the test says it stopped.
        let still_typing = |h: &mut egui_kittest::Harness<'_, Home>, q: &str| {
            h.state_mut().finder.search = q.into();
            h.state_mut().typed = (q.into(), 1e12);
        };
        let searches = |h: &egui_kittest::Harness<'_, Home>| h.state().memo.borrow().search_runs;
        still_typing(&mut h, &q[..q.len() - 1]);
        h.step();
        let before = searches(&h);
        still_typing(&mut h, q);
        let key = time(&mut h);
        assert_eq!(searches(&h), before + 1, "{q}: one key = one search");
        let results = time(&mut h);
        let idle = (0..5).map(|_| time(&mut h)).min().unwrap_or_default();
        assert_eq!(searches(&h), before + 1, "{q}: frames with nothing new do not search again");
        let more = format!("{q}0");
        still_typing(&mut h, &more);
        h.step();
        assert_eq!(searches(&h), before + 2, "{q}: one more key = one more search");
        // The typing stopped: the server is asked, and that is one more search, not one per frame.
        h.state_mut().typed.1 = -1e9;
        for _ in 0..4 {
            h.step();
        }
        assert_eq!(h.state().asked, more, "the pause asks the server");
        assert_eq!(searches(&h), before + 3, "{q}: a pause = one more search");
        println!("card184 bench {q:?}: key {key:?}, results frame {results:?}, idle frame {idle:?}");
        [key, results, idle]
    }

    /// Card 184: a frame drawn while results show does no search work again (it was the whole
    /// search and sort once per item drawn, so 9 s a frame for "f" in a debug build). Generous
    /// bounds of processor time: debug build on a shared box.
    #[test]
    fn frames_with_33k_files_stay_quick() {
        for q in ["f", "f07", "d00"] {
            let [key, results, idle] = frames(q);
            assert!(key < std::time::Duration::from_secs(3) && results < std::time::Duration::from_secs(2), "{q}: key {key:?}, results {results:?}");
            assert!(idle < std::time::Duration::from_millis(500), "{q}: idle frame {idle:?}");
        }
    }

    /// A changed listing (a folder loaded) or a new server text match is searched again, not served
    /// from the kept results.
    #[test]
    fn kept_results_follow_the_listing() {
        let mut home = big();
        home.finder.search = "f07".into();
        assert_eq!(home.contents().1.len(), SEARCH_SHOWN);
        let runs = home.memo.borrow().search_runs;
        assert_eq!(home.contents().1[0].name, "f07000.txt");
        assert_eq!(home.memo.borrow().search_runs, runs, "nothing changed: the kept results");
        home.take_lazy(serde_json::json!({ "lazy": "ada/new", "folders": [], "files": [{ "id": "n1", "name": "f07-new.txt", "folder": "ada/new", "modified": 1, "size": 1, "version": "1-1" }] }));
        assert_eq!(home.contents().1[0].name, "f07-new.txt", "the newly loaded file is found (sorts first by name)");
        assert_eq!(home.finder.search_matches.get().1, 1_001);
    }
}

#[cfg(test)]
mod kanban_home_tests {
    use super::*;
    use std::rc::Rc;

    /// Card 235: Kanban's home is Drive's file-type page for boards, as for Sheets and Docs: boards
    /// only, newest first, drawn as cards with the board icon; one click opens the board.
    #[test]
    fn kanban_home_shows_boards_as_cards_and_one_click_selects() {
        let f = |id: &str, name: &str, modified| FileRow { id: id.into(), name: name.into(), folder: "ada".into(), modified, ..Default::default() };
        let mut home = Home::with_store(Backend(Rc::new(crate::store::Silent)));
        home.files = vec![f("b1", "Old.kanban", 1), f("s1", "Plan.xlsx", 2), f("b2", "New.kanban", 3)];
        home.view = Some(View::Kind("board"));
        let names: Vec<String> = home.contents().1.iter().map(|r| r.name.clone()).collect();
        assert_eq!(names, ["New.kanban", "Old.kanban"], "boards only, newest first");
        assert_eq!(home.title()[0].0, "Kanban boards");
        assert_eq!(items::kind_icon("New.kanban"), "starkanban");
        let mut h =
            egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 720.0)).build_ui_state(|ui, home: &mut Home| home.frame_for_test(ui), home);
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        crate::theme::install(&h.ctx);
        h.step();
        h.step();
        assert!(!h.state().list, "cards, not the list view");
        let rects = h.state().grid.tile_rects.clone();
        assert!(rects.contains_key("b1") && rects.contains_key("b2") && !rects.contains_key("s1"), "board cards drawn: {rects:?}");
        assert!(rects["b2"].top() <= rects["b1"].top() && rects["b2"].left() < rects["b1"].left(), "newest board first");
        let at = rects["b2"].center();
        h.event(egui::Event::PointerMoved(at));
        h.run();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run();
        }
        assert_eq!(h.state().pending_board, None, "one click no longer opens the board (card 354)");
        assert_eq!(h.state().selected, [Item::File("b2".into())], "it selects it");
    }
}

/// Card 200: Drive and Photos draw ONE top bar ([`Home::app_top_ui`]), so the search box sits in the
/// same place, at the same size, starting at the content panel's left edge, in both apps.
#[cfg(test)]
mod card200_top_bar_tests {
    use super::{Home, house};

    fn top(photos: bool, width: f32) -> (super::header::TopShown, serde_json::Value) {
        let size = egui::vec2(width, super::TOP);
        let mut h = egui_kittest::Harness::builder().with_size(size).build_ui_state(
            move |ui, home: &mut Home| {
                home.frame_for_test_with(ui, |home, ui| {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(16, 0))
                        .show(ui, |ui| if photos { home.photo_top_ui(ui) } else { home.top_ui(ui) });
                });
            },
            Home::default(),
        );
        h.run_steps(3);
        let shown = h.state().top_shown.expect("the shared top bar was drawn");
        (shown, house::targets(&h.ctx))
    }

    #[test]
    fn drive_and_photos_share_the_top_bar() {
        for w in [1280.0, 960.0] {
            let (drive, dt) = top(false, w);
            let (photos, pt) = top(true, w);
            assert!(drive.app == "drive" && photos.app == "photos", "each app went through app_top_ui");
            let (d, p) = (drive.search.expect("drive search box"), photos.search.expect("photos search box"));
            assert_eq!(d, p, "at {w}: same search box in Drive and Photos");
            assert_eq!(d.height(), 48.0, "at {w}");
            let edge = drive.panel_edge.expect("side column at this width");
            assert_eq!(d.min.x, edge, "at {w}: the search box starts at the content panel's left edge");
            assert!(dt.get("workspace:search").is_some() && pt.get("workspace:search").is_some());
        }
    }

    /// Neither app draws its own search box any more: both go through the shared bar.
    #[test]
    fn only_the_shared_bar_draws_the_top_search() {
        let mod_rs = include_str!("mod.rs");
        let body = |src: &'static str, sig: &str| {
            let at = src.find(sig).unwrap_or_else(|| panic!("{sig} missing"));
            let rest = &src[at..];
            &rest[..rest.find("\n    }\n").expect("end of fn")]
        };
        let drive = body(mod_rs, "fn top_ui(&mut self, ui: &mut Ui)");
        let photos = body(include_str!("photos/shell.rs"), "fn photo_top_ui(&mut self, ui: &mut Ui)");
        for (app, f) in [("Drive", drive), ("Photos", photos)] {
            assert!(f.contains("self.app_top_ui("), "{app} uses the shared top bar");
            assert!(!f.contains("header::search(") && !f.contains("header::brand("), "{app} draws no top-bar parts of its own");
        }
        // Card 213: Kanban draws the same bar; its only search box sits inside it.
        let kanban_rs = include_str!("kanban.rs");
        let kanban = body(kanban_rs, "fn ui(&mut self, ui: &mut Ui, photos: bool");
        let bar = kanban.find("header::app_bar(").expect("Kanban uses the shared top bar");
        assert_eq!(kanban_rs.matches("header::search(").count(), 1, "Kanban has one search box");
        assert!(kanban.find("header::search(").is_some_and(|at| at > bar), "Kanban's search box is in the shared bar");
        assert!(kanban.contains("account::me_ui(") || kanban.contains(".header_account("), "Kanban still shows the picture");
        // Card 125: Notes draws the same bar too; its only search box sits inside it, and it no
        // longer has its own notebook drop-down or save icon in the bar.
        let notes_rs = include_str!("notes/app.rs");
        let notes = body(notes_rs, "fn ui(&mut self, ui: &mut Ui, photos: bool");
        let bar = notes.find("header::app_bar(").expect("Notes uses the shared top bar");
        let wall_rs = include_str!("notes/wall.rs");
        assert_eq!(notes_rs.matches("header::search(").count() + wall_rs.matches("header::search(").count(), 1, "Notes has one search box");
        assert!(!wall_rs.contains("\"notes_search\""), "no search box inside the page");
        assert!(notes.find("header::search(").is_some_and(|at| at > bar), "Notes' search box is in the shared bar");
        assert!(!notes_rs.contains("fn chooser(") && !notes_rs.contains("fn save_indicator("), "no notebook drop-down or save icon in the bar");
    }

    /// Card 214: Drive has no "Photos" mode button beside the picture any more.
    #[test]
    fn drive_has_no_photos_mode_button() {
        let gone = concat!("drive:", "photo_mode");
        for (file, src) in
            [("mod.rs", include_str!("mod.rs")), ("kanban.rs", include_str!("kanban.rs")), ("photos/shell.rs", include_str!("photos/shell.rs"))]
        {
            assert!(!src.contains(gone), "{file} still draws the Photos mode button");
        }
    }
}

#[cfg(test)]
mod dark_picture_tests {
    use super::{PreviewLook, dark_page_picture, preview_look, shown_picture};

    /// Card 258: a document's or slide's picture is never recoloured in dark: a grey photo inside it
    /// (black and white, a screenshot) keeps its real look. Documents ask for StarDocs' dark copy.
    #[test]
    fn pictures_inside_files_are_never_flipped() {
        let grey_photo = egui::ColorImage::from_rgb([4, 1], &[30, 30, 30, 90, 90, 90, 160, 160, 160, 240, 240, 240]);
        for (name, look) in [
            ("Letter.docx", PreviewLook::DarkCopy),
            ("Notes.odt", PreviewLook::DarkCopy),
            ("Deck.pptx", PreviewLook::AsIs),
            ("Cat.jpg", PreviewLook::AsIs),
            ("Scan.pdf", PreviewLook::AsIs),
        ] {
            assert_eq!(preview_look(name, true), look, "{name}");
            assert_eq!(shown_picture(look, grey_photo.clone()).pixels, grey_photo.pixels, "{name}: the grey photo kept");
        }
        for name in ["Letter.docx", "Deck.pptx", "a.xlsx", "Plan.kanban"] {
            assert_eq!(preview_look(name, false), PreviewLook::AsIs, "{name}: light mode unchanged");
        }
    }

    /// Spreadsheets and boards (cells and text only) are recoloured: white paper becomes the card
    /// colour, coloured fills keep their colours.
    #[test]
    fn sheet_pictures_follow_dark_mode() {
        assert_eq!(preview_look("a.xlsx", true), PreviewLook::Recolour);
        assert_eq!(preview_look("Plan.kanban", true), PreviewLook::Recolour);
        let rgb = [255, 255, 255, 230, 190, 40, 60, 140, 50];
        let before = egui::ColorImage::from_rgb([3, 1], &rgb);
        let img = dark_page_picture(before.clone());
        assert_eq!(img.pixels[0], crate::theme::card(), "white paper becomes the card colour");
        assert_eq!(img.pixels[1], before.pixels[1], "yellow stays yellow");
        assert_eq!(img.pixels[2], before.pixels[2], "green stays green");
    }
}

/// [`post_download`], once the server has said yes. The zip is saved from a hidden frame, which can't
/// show an error page, so the server is asked first (`check=1`, same checks, no zip made): `no` gets
/// what it says when it refuses.
pub(crate) fn ask_download(store: &Backend, ctx: &egui::Context, files: Vec<String>, folders: Vec<String>, no: impl FnOnce(String) + 'static) {
    let body = format!("files={}&folders={}&check=1", enc(&files.join(",")), enc(&folders.join("\n")));
    store.call(
        ctx,
        Method::Post,
        "api/zip",
        Some(body.into_bytes()),
        Box::new(move |a| match a {
            Ok((200, _)) => post_download(&files, &folders),
            Ok((401, _)) => no("Your sign-in has expired. Sign in again, then download.".to_string()),
            Ok((s, b)) => no(photos::said_in(&serde_json::from_slice(&b).unwrap_or_default(), s, "Couldn't make the download. Try again")),
            Err(e) => no(e),
        }),
    );
}

/// Card 331 B10: asks the server for ONE zip of `files` (ids) and `folders` (paths) with a form
/// POST to `api/zip` into a hidden frame. The browser saves the answer as a download while it
/// arrives (streamed to disk, never held whole in the page, which a fetch + blob would do), and a
/// long list is no longer cut off by the length of an address. Only works in the browser.
pub(crate) fn post_download(files: &[String], folders: &[String]) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
        let Some(body) = doc.body() else { return };
        let frame = "sb-download-frame";
        if doc.get_element_by_id(frame).is_none()
            && let Ok(f) = doc.create_element("iframe")
        {
            let _ = f.set_attribute("id", frame);
            let _ = f.set_attribute("name", frame);
            let _ = f.set_attribute("style", "display:none");
            let _ = body.append_child(&f);
        }
        let Ok(form) = doc.create_element("form") else { return };
        let _ = form.set_attribute("method", "post");
        let _ = form.set_attribute("action", "api/zip");
        let _ = form.set_attribute("target", frame);
        let _ = form.set_attribute("style", "display:none");
        for (name, value) in [("files", files.join(",")), ("folders", folders.join("\n"))] {
            if let Ok(i) = doc.create_element("input") {
                let _ = i.set_attribute("type", "hidden");
                let _ = i.set_attribute("name", name);
                let _ = i.set_attribute("value", &value);
                let _ = form.append_child(&i);
            }
        }
        let _ = body.append_child(&form);
        if let Ok(f) = form.clone().dyn_into::<web_sys::HtmlFormElement>() {
            let _ = f.submit();
        }
        form.remove();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (files, folders);
}

#[cfg(test)]
mod start_in_the_asked_app_tests {
    //! Card 295: the address names the app; the first frame is that app's own background, never Drive.
    use super::*;
    use crate::store::{Done, Store};
    use std::rc::Rc;

    struct Fake(&'static str);

    impl Store for Fake {
        fn call(&self, _: &egui::Context, _: Method, _: &str, _: Option<Vec<u8>>, _: Done) {}
        fn call_if(&self, _: &egui::Context, _: Method, _: &str, _: Option<Vec<u8>>, _: Option<String>, _: Done) {}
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
        fn start_app(&self) -> Option<String> {
            (!self.0.is_empty()).then(|| self.0.to_string())
        }
    }

    fn harness(app: &'static str) -> egui_kittest::Harness<'static, Home> {
        let home = Home::with_store(Backend(Rc::new(Fake(app))));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1000.0, 700.0)).build_ui_state(
            |ui, home: &mut Home| {
                home.frame_for_test(ui);
            },
            home,
        );
        crate::fonts::install();
        h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
        crate::theme::install(&h.ctx);
        h
    }

    #[test]
    fn photos_in_the_address_never_draws_a_drive_frame_and_starts_dark() {
        crate::theme::set_photo_dark(false);
        let mut h = harness("photos");
        for _ in 0..3 {
            h.step();
            assert!(h.state().top_shown.is_none(), "a Drive bar was drawn before Photos was ready");
        }
        assert_eq!(h.state().open_app.as_deref(), Some("photos"), "still waiting for the list");
        assert!(crate::theme::photo_dark(), "the first frames wear Photos' dark background");
    }

    #[test]
    fn every_app_holds_the_first_frame_and_no_address_draws_drive_at_once() {
        for app in ["slides", "sheets", "docs", "kanban", "notes", "people", "drive"] {
            let mut h = harness(app);
            h.step();
            assert!(h.state().top_shown.is_none(), "{app}: Drive drawn first");
            assert_eq!(h.state().open_app.as_deref(), Some(app));
        }
        let mut h = harness("");
        h.step();
        assert!(h.state().top_shown.is_some(), "no ?app=: Drive as before");
    }

    #[test]
    fn a_failed_list_does_not_leave_the_page_blank() {
        let mut h = harness("slides");
        h.step();
        h.state_mut().loading = false;
        h.step();
        assert!(h.state().open_app.is_none());
        h.step();
        assert!(h.state().top_shown.is_some(), "Drive shows when the list is not coming");
    }

    #[test]
    fn once_the_list_is_there_the_asked_app_is_applied_once() {
        let mut h = harness("slides");
        h.step();
        let ctx = h.ctx.clone();
        let home = h.state_mut();
        home.view = Some(View::Mine("ada".into()));
        home.apply_start_app(&ctx);
        assert!(home.open_app.is_none(), "applied and cleared");
    }
}
