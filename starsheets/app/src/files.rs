//! Files on the StarSheets file server (crates/server, under /api/ on the same site), the way
//! Google Drive and Sheets work: a spreadsheet saves itself a moment after each change (a new one
//! as soon as any cell has something in it, as "Untitled spreadsheet"), the address bar keeps its
//! file (`?file=<id>`) so a reload reopens it, and File › Open lists the files in the folder.
//! The server picks free names; a save based on an older copy (the same file changed in another
//! tab) never overwrites: it becomes "<name> (conflicted copy <date>)".

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::copyjob::{CopyJob, CopyOf};
use crate::filename::{copy_name, display_name, rename_to, stem};
use crate::notopen::{Absent, NOT_OPEN};
use crate::shell::{SaveState, SaveStatus};
use crate::unload_guard;
use crate::versions::{CURRENT, Req};
use egui::{RichText, Ui, vec2};
use gridcraft_engine::model::Workbook;
use gridcraft_ui_egui::SheetApp;
use serde_json::{Value as Json, json};
use starbase_design::browser_file::{FOREIGN, checked, is_a_file, is_ours, new_file, no_answer, ours, read_answer};
use starbase_design::saved::{By, LastSave};
use starbase_design::to_bin::{LIVE_LIMIT_S, Page};
use starbase_design::ui::not_open::{Act, Why};
use starbase_design::ui::version_client::{self as vc, Listing};
use wasm_bindgen::JsCast as _;

use crate::onesheet::{self, OneSheet, Save};
use crate::savepause::SavePause;
pub(crate) use crate::store::{has_data, xlsx};

/// Asks for the Open dialog, the version list, or another file action (menus set it in egui memory).
pub const REQUEST: &str = "starsheets_files_request";
/// The hover text for the status line: where and when the file was saved.
/// "Last edit was 5 minutes ago (14:05) by Ada", for the save symbol's hover text (to-do 3 row 8).
const API: &str = "api/files";
/// Quiet time after the last change before saving (ms).
const SAVE_AFTER: f64 = starbase_savestate::SAVE_QUIET_MS;

#[derive(Clone)]
struct Link {
    doc: u64,
    id: String,
    name: String,
    version: String,
    /// Its folder on the server ("" = the top) and when it was last saved (Unix seconds).
    folder: String,
    saved: i64,
    /// Who made that change.
    by: By,
}

enum Reply {
    Saved {
        doc: u64,
        sent: Arc<Workbook>,
        link: Link,
        /// It is a copy of the file that was open: which one, and why there is one.
        copy: Option<CopyOf>,
    },
    Conflict {
        doc: u64,
        sent: Arc<Workbook>,
        /// Where the file is now (`None`: the server didn't say).
        folder: Option<String>,
    },
    /// What the save of this workbook as the whole of its file was answered.
    Put(Arc<Workbook>, Box<Reply>),
    /// An .xlsx copy of what is open was made (its id), to open in this tab; or why not.
    Copied(Arc<Workbook>, Result<String, String>),
    Failed(String),
    /// The copy was not made, as it is bigger than the server takes.
    CopyTooBig(String),
    /// The file of the address could not be read.
    NotOpened(Why),
    /// Nor this time: nobody is signed in any more.
    SignedOut,
    /// `api/new` answered (the popup's File › New): the file's (id, name), or the words.
    NewMade(Result<(String, String), String>),
    Listed(Vec<crate::filebrowser::FileInfo>, Vec<String>),
    Bin(Vec<crate::filebrowser::BinInfo>),
    /// A file or folder changed: list again.
    Refresh,
    /// A folder was made: list again and start renaming it.
    NewFolder(String),
    /// A file was renamed from the file window.
    RenamedId(String, String),
    Download(String, Vec<u8>),
    /// Version history's list, or why it couldn't be had.
    /// A page of version history; `true` = an older page (`history?before=`).
    History(Result<Listing, String>, bool),
    /// A restore of this version went through.
    Restored(String),
    /// A version's content (its id, the .xlsx bytes), to show read-only.
    VersionBytes(String, Result<Vec<u8>, String>),
    /// A version was named: list again.
    HistoryReload,
    /// Restoring, naming or copying a version went wrong: said in the history panel.
    HistoryError(String),
    Opened {
        id: String,
        name: String,
        version: String,
        bytes: Vec<u8>,
        folder: String,
        last: Option<LastSave>,
    },
    /// How the server describes where files are kept, whether sign-in is needed, and who is
    /// signed in ("" with sign-in off).
    Info(String, bool, String),
    Renamed(String),
    Navigate(String),
    /// An import saved to the server, to open in a new tab.
    OpenTab(String),
}

#[derive(Default)]
pub struct Files {
    pub one_sheet: OneSheet,
    link: Option<Link>,
    inbox: Rc<RefCell<Vec<Reply>>>,
    busy: bool,
    booted: bool,
    seen: Option<(u64, usize)>,
    changed_at: f64,
    status: String,
    error: Option<String>,
    /// The file the address names, while it is not on the page.
    absent: Option<Absent>,
    /// File › Open, and the keys it took from the grid this frame.
    browser: crate::filebrowser::Browser,
    browser_keys: Vec<egui::Event>,
    /// Open the file window in the open file's folder once the list arrives.
    browser_to_file: bool,
    /// Where the server keeps files, for the status line's hover text (GET /api/info).
    location: String,
    /// The folder a new spreadsheet is saved in (`?folder=` from "New spreadsheet" in a folder).
    new_folder: String,
    /// File › Version history: the full-window history view (versions.rs).
    pub history: crate::versions::History,
    /// A rename sent to the server and not answered yet.
    renaming: bool,
    /// The name asked for last, and until when (egui's seconds) it isn't asked for again: a refused one isn't sent
    /// over and over.
    renamed_to: Option<(String, f64)>,
    /// File › Details is showing.
    details: bool,
    /// File › Move to bin (card 679), how far the page is with what was typed, and how often that went into a copy.
    to_bin: starbase_design::to_bin::ToBin,
    saves: starbase_design::to_bin::Saves,
    copies: u32,
    /// A big file that arrived and is opened next frame, after "Opening …" has been drawn once:
    /// reading it keeps the page busy for a few seconds (two million cells: about three).
    opening: Option<(Reply, bool)>,
    /// Save the open workbook now even with nothing in it (Share on a new, empty spreadsheet:
    /// sharing needs the file on the server, as in Sheets, where it exists from the start).
    save_now: bool,
    /// The wait after a save that failed, and what ends it early: how often the browser was back online
    /// and the person signed in again.
    pause: SavePause,
    back: (u32, u32),
    /// The workbook last sent as the whole of an open file.
    pub(crate) whole: crate::liveline::WholeSave,
    /// The document whose changes can't go into its file any more: they go into a copy beside it. Until the copy is there
    /// live editing rests, and a copy that failed is tried again.
    copy: CopyJob,
    /// Who is signed in ("" with sign-in off), once /api/info has answered: the sheet each
    /// person was last on is remembered per file and person.
    user: Option<String>,
    /// A file just opened: switch to the sheet this person was last on (document uid).
    restore: Option<u64>,
    /// The sheet last remembered: (document uid, sheet name, the file's sheet id).
    remembered: Option<(u64, String, u32)>,
    /// File › New spreadsheet: the shared New popup (card 293 S8), and the tab it will open in.
    new_popup: Option<starbase_design::ui::editor_new::EditorNew>,
    new_tab: Option<web_sys::Window>,
    /// The file the "Made … Open" bar offers (the browser blocked its tab).
    made_id: Option<String>,
}

/// Asks [`Files`] to save the open workbook at once, empty or not (`ctx.data`, unit value).
pub const SAVE_NOW: &str = "starsheets_files_save_now";

impl Files {
    /// The open file's folder on the server, if it is on the server.
    pub fn folder(&self) -> Option<String> {
        self.link.as_ref().map(|l| l.folder.clone())
    }

    /// The open file on the server: (document uid, file id).
    pub fn linked(&self) -> Option<(u64, String)> {
        self.link.as_ref().map(|l| (l.doc, l.id.clone()))
    }

    /// The file's name on the server.
    pub fn linked_name(&self) -> Option<&str> {
        self.link.as_ref().map(|l| l.name.as_str())
    }

    /// The version (ETag) of the file as it was opened, for live editing's Hello.
    pub fn linked_version(&self) -> Option<String> {
        self.link.as_ref().map(|l| l.version.clone()).filter(|v| !v.is_empty())
    }

    /// Whether what was done to `doc` is on its way into a copy of its file (live.rs leaves it alone meanwhile).
    pub fn copying(&self, doc: u64) -> bool {
        self.copy.wanted(doc)
    }

    /// Card 667: nothing adds a sheet to a .csv or .tsv; a message offers an .xlsx copy instead. Before anything
    /// is saved or sent.
    pub fn keep_one_sheet(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        let file = self.link.as_ref().map(|l| (l.doc, l.name.as_str()));
        if self.one_sheet.take_back(&mut app.session, file) {
            app.after_engine();
            let words = onesheet::words(file.map_or("", |(_, name)| name));
            starbase_design::ui::message_bar::say(ctx, onesheet::BAR, &words, Some(onesheet::COPY));
        }
        if starbase_design::ui::message_bar::take_action(ctx, onesheet::BAR) {
            let folder = self.link.as_ref().map(|l| l.folder.clone());
            self.make_copy(app, ctx, folder);
        }
    }

    /// File › Make a copy: what is open, with everything typed, as a new .xlsx that then opens here. `folder`:
    /// beside the file.
    fn make_copy(&self, app: &SheetApp, ctx: &egui::Context, folder: Option<String>) {
        let Some(d) = app.session.active() else { return };
        let sent = d.wb.clone();
        let Ok(bytes) = xlsx(&sent, "copy.xlsx") else { return };
        // Named with its ending: a title like "Sales.csv" would make it a .csv.
        let name = format!("Copy of {}.xlsx", d.title);
        // A copy of a spreadsheet whose web content is blocked stays blocked (external.rs).
        let outside = if crate::external::allowed() { "" } else { "&imported=1" };
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let made = post_beside(&name, bytes, folder.as_deref(), "", outside).await;
            inbox.borrow_mut().push(Reply::Copied(sent, made.map(|v| v["id"].as_str().unwrap_or("").to_string()).map_err(|(_, why)| why)));
            ctx.request_repaint();
        });
    }

    pub fn logic(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        // A new workbook is "Untitled spreadsheet", as in Sheets (GridCraft calls it Book1). The
        // workbook appears after the first frames, so this is checked every frame.
        if self.link.is_none()
            && let Some(d) = app.session.active_mut()
            && d.path.is_none()
            && d.title.strip_prefix("Book").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        {
            d.title = "Untitled spreadsheet".into();
        }
        if !self.booted {
            self.booted = true;
            self.new_folder = query_param("folder").unwrap_or_default();
            // An old `?new=1[&folder=F]` link or bookmark: Drive's New popup for a spreadsheet.
            let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
            if let Some(q) = starbase_design::ui::editor_new::old_new_redirect(&search, "sheet")
                && let Some(w) = web_sys::window()
            {
                let _ = w.location().replace(&format!("{}{q}", page_url("")));
            }
            let (inbox, woken) = (self.inbox.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let v = starbase_design::reconnect::until_answered(server_info).await;
                let locked = v["auth"].as_bool().unwrap_or(false) && !v["signed_in"].as_bool().unwrap_or(true);
                let user = v["user"]["username"].as_str().unwrap_or("").to_string();
                inbox.borrow_mut().push(Reply::Info(v["location"].as_str().unwrap_or("the server").to_string(), locked, user));
                woken.request_repaint();
            });
            if let Some(id) = query_file() {
                self.absent = Some(Absent::opening());
                self.read_file(id, ctx);
            }
        }
        if self.absent.as_mut().is_some_and(|a| !a.holds(app)) {
            self.absent = None;
        }
        if self.absent.as_mut().is_some_and(|a| a.signed_in(crate::account::came_back()))
            && let Some(id) = query_file()
        {
            self.read_file(id, ctx);
        }
        if let Some((r, shown)) = self.opening.take() {
            if shown {
                self.handle(app, ctx, r);
            } else {
                self.opening = Some((r, false));
            }
        }
        let replies: Vec<Reply> = std::mem::take(&mut *self.inbox.borrow_mut());
        for r in replies {
            if let Reply::Opened { bytes, .. } = &r
                && bytes.len() >= OPENING_NOTICE_FROM
            {
                self.opening = Some((r, false));
                ctx.request_repaint();
                continue;
            }
            self.handle(app, ctx, r);
        }
        if let (Some((name, folder)), Some(l)) = (crate::live::take_moved(), self.link.as_mut()) {
            l.name = name;
            l.folder = folder;
        }
        // Card 310: the folder icon follows the open file (and its folder, after any move).
        crate::placemove::sync(self.link.as_ref().map(|l| (l.id.as_str(), l.name.as_str(), l.folder.as_str())));
        // While the file window is open it takes its keys before the grid sees them.
        if self.browser.open
            && !self.browser.typing()
            && !ctx.memory(|m| m.focused()).is_some_and(|f| f == egui::Id::unique("starsheets_files_search"))
        {
            ctx.input_mut(|i| {
                let mut keep = Vec::new();
                for ev in std::mem::take(&mut i.events) {
                    let ours = matches!(&ev, egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_))
                        || matches!(&ev, egui::Event::Key { key, modifiers, .. } if matches!(key, egui::Key::Enter | egui::Key::F2 | egui::Key::Delete | egui::Key::Backspace) || (*key == egui::Key::A && modifiers.command));
                    if ours { self.browser_keys.push(ev) } else { keep.push(ev) }
                }
                i.events = keep;
            });
        }
        // There is nothing to share: the empty spreadsheet that stands there must not be made a file for it.
        if self.absent.is_some() && ctx.data_mut(|m| m.remove_temp::<()>(egui::Id::unique(crate::share::REQUEST))).is_some() {
            crate::arrived::say(app, "Not open", NOT_OPEN.into(), None);
        }
        if let Some(req) = ctx.data_mut(|m| m.remove_temp::<String>(egui::Id::unique(REQUEST))) {
            self.request(app, ctx, &req);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O))) {
            self.request(app, ctx, "open");
        }
        if ctx.data_mut(|m| m.remove_temp::<()>(egui::Id::unique(SAVE_NOW))).is_some() {
            self.save_now = true;
            self.pause.typed();
        }
        self.autosave(app, ctx);
        self.rename_if_needed(app, ctx);
        self.last_sheet(app);
        let live = app.session.active().and_then(|d| crate::live::status_for(d.uid));
        // Busy opening the file is not a save on its way ("Opening…" until the reply is handled).
        let opening = !self.status.is_empty();
        let unsaved = match &live {
            Some(l) => l.unsaved,
            None => (self.busy && !opening) || app.session.active().is_some_and(|d| self.needs_save(d)),
        };
        unload_guard::set_saving(unsaved);
        if let (Some(l), Some(link)) = (&live, &mut self.link)
            && let Some(at) = l.saved_at
        {
            link.saved = at;
            link.by = match l.saved_by.as_ref().map(|e| e.by.as_str()) {
                Some("you") => By::You,
                None | Some("" | "someone") => By::Unknown,
                Some(name) => By::Name(name.into()),
            };
        }
        let last =
            self.link.as_ref().filter(|l| app.session.active().is_some_and(|d| d.uid == l.doc)).and_then(|l| LastSave::new(l.saved, l.by.clone()));
        let status = match live {
            Some(l) => Some(l.status),
            None if self.absent.is_none() && unsaved && crate::account::signed_out() => {
                Some(SaveStatus::new(SaveState::SignedOut, "Not saved: signed out"))
            }
            None if self.absent.is_none() && unsaved && self.error.as_deref().is_some_and(|e| e == NO_SERVER || e == TIMED_OUT) => {
                Some(SaveStatus::new(SaveState::Offline, "Not saved: offline"))
            }
            None => self.absent.as_ref().and_then(Absent::status).or_else(|| {
                let own = crate::shell::file_status(
                    !self.status.is_empty(),
                    self.error.as_deref(),
                    unsaved,
                    self.link.as_ref().is_some_and(|l| app.session.active().is_some_and(|d| d.uid == l.doc)),
                );
                crate::liveline::own_line(crate::liveline::cut_on_opening(&app.session, self.linked_name()), own)
            }),
        };
        let waiting = app.editor.is_some()
            || self.renaming
            || app.session.active().is_some_and(|d| app.session.sync_log.as_ref().is_some_and(|steps| steps.iter().any(|s| s.doc == d.uid)));
        self.saves = crate::liveline::saves(status.as_ref().map(|s| s.state), waiting);
        crate::shell::set_save_status(ctx, status);
        ctx.data_mut(|m| {
            m.insert_temp(egui::Id::unique(crate::shell::LAST_SAVE), last);
        });
    }

    /// Reads the file the address names.
    fn read_file(&mut self, id: String, ctx: &egui::Context) {
        self.status = "Opening…".into();
        self.busy = true;
        get_file(id, self.inbox.clone(), ctx.clone());
    }

    /// The file of the address could not be opened: said in its place. False when another spreadsheet
    /// came on the page meanwhile, which must not be covered.
    fn not_opened(&mut self, why: Why) -> bool {
        let Some(absent) = self.absent.as_mut() else { return false };
        absent.failed(why);
        true
    }

    /// Before the engine's messages show: what they say of the file that isn't open.
    pub fn reword(&self, app: &mut SheetApp) {
        if self.absent.is_some() {
            Absent::reword(app);
        }
    }

    /// What stands in place of the cells while the address's file is not open. True when drawn.
    pub fn absent_ui(&mut self, app: &mut SheetApp, ui: &mut Ui) -> bool {
        let Some(absent) = self.absent.as_mut() else { return false };
        if absent.looks_for_kept()
            && let (Some(id), Some(owner)) = (query_file(), crate::live::draft_owner())
        {
            absent.found(crate::draft::words(&crate::live::TabStore, &owner, &id));
        }
        match absent.ui(ui) {
            Some(Act::Home) => self.request(app, &ui.ctx().clone(), "home"),
            Some(Act::New) => self.request(app, &ui.ctx().clone(), "new"),
            Some(Act::Again) => {
                if let (Some(id), Some(absent)) = (query_file(), self.absent.as_mut()) {
                    absent.again();
                    self.read_file(id, ui.ctx());
                }
            }
            Some(Act::Download(_)) | None => {}
        }
        true
    }

    /// Reopens a file on the sheet this person was last on in it (as Sheets does), and
    /// remembers in the browser which sheet that is whenever it changes. The file itself opens
    /// on the sheet of whoever changed it last.
    fn last_sheet(&mut self, app: &mut SheetApp) {
        let (Some(user), Some(link)) = (&self.user, &self.link) else { return };
        let Some(d) = app.session.active().filter(|d| d.uid == link.doc) else { return };
        let key = format!("starsheets_sheet_{}_{user}", link.id);
        let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
        if self.restore.take() == Some(link.doc)
            && let Some(v) = storage.as_ref().and_then(|s| s.get_item(&key).ok().flatten()).and_then(|t| serde_json::from_str::<Json>(&t).ok())
        {
            let file_id = v["id"].as_u64().and_then(|i| u32::try_from(i).ok()).unwrap_or(0);
            let at = starsheets_sync::pick_sheet(&d.wb, file_id, v["name"].as_str().unwrap_or(""));
            if at != d.wb.active_sheet() {
                let _ = app.run_beside("sheet.activate", json!({ "sheet": at }));
                app.after_engine();
            }
        }
        let Some(d) = app.session.active().filter(|d| d.uid == link.doc) else { return };
        let Some(sh) = d.wb.sheet(d.wb.active_sheet()) else { return };
        let now = (d.uid, sh.name.clone(), sh.file_id);
        if self.remembered.as_ref() != Some(&now) {
            if let Some(s) = &storage {
                let _ = s.set_item(&key, &json!({ "id": now.2, "name": now.1 }).to_string());
            }
            self.remembered = Some(now);
        }
    }

    fn request(&mut self, app: &mut SheetApp, ctx: &egui::Context, req: &str) {
        // Of the file that isn't there, not of the empty spreadsheet that stands for it.
        if self.absent.is_some() && matches!(req, "versions" | "copy" | "details" | "bin") {
            crate::arrived::say(app, "Not open", NOT_OPEN.into(), None);
            return;
        }
        match req {
            "open" => {
                // With accounts, everyone starts in their own folder (`<username>/`).
                let home = crate::account::me().map(|m| m.username).unwrap_or_default();
                self.browser.show_in(&home);
                self.browser_to_file = true;
                list_files(self.inbox.clone(), ctx.clone());
            }
            // File › New spreadsheet: the New popup, saving in this file's folder (card 293 S8).
            "new" => {
                let folder = self.link.as_ref().map(|l| l.folder.clone()).unwrap_or_else(|| self.new_folder.clone());
                let root = crate::account::me().map(|m| m.username).unwrap_or_default();
                self.new_popup = Some(starbase_design::ui::editor_new::EditorNew::open(
                    starbase_design::ui::new_dialog::NewKind::Spreadsheet,
                    &folder,
                    &root,
                    &new_token(),
                ));
                list_files(self.inbox.clone(), ctx.clone());
            }
            // The home screen, in this file's folder.
            // The Files button: the home screen in a new tab, at this file's folder.
            "home_tab" => {
                let url = match self.link.as_ref().filter(|l| !l.folder.is_empty()) {
                    Some(l) => format!("{}?dir={}", page_url(""), enc(&l.folder)),
                    None => page_url(""),
                };
                open_url(&url);
            }
            "home" => match self.link.as_ref().filter(|l| !l.folder.is_empty()) {
                Some(l) => {
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().set_href(&format!("{}?dir={}", page_url(""), enc(&l.folder)));
                    }
                }
                None => go_to(""),
            },
            // The app switcher (card #51): Drive's home at that app's page.
            app if app.starts_with("app:") => {
                let url = starbase_design::topbar::switch_url(&page_url(""), &app[4..]);
                if let Some(w) = web_sys::window() {
                    let _ = w.location().set_href(&url);
                }
            }
            "versions" => {
                if self.link.is_some() {
                    self.history.show(ctx);
                } else {
                    app.message = Some(("Version history".into(), "This spreadsheet has no saved versions yet.".into()));
                }
            }
            "copy" => {
                self.make_copy(app, ctx, None);
            }
            "details" => self.details = true,
            "bin" => {
                let Some(l) = self.link.clone() else {
                    app.message = Some(("Move to bin".into(), "This spreadsheet hasn't been saved yet.".into()));
                    return;
                };
                if crate::shell::settle_for_bin(app) {
                    self.start_bin(ctx, &l);
                }
            }
            _ => {}
        }
    }

    fn handle(&mut self, app: &mut SheetApp, ctx: &egui::Context, r: Reply) {
        match r {
            Reply::Copied(sent, made) => match made {
                Ok(id) => {
                    // What was typed since is not in the copy: then the browser asks before the page goes.
                    if app.session.active().is_some_and(|d| Arc::ptr_eq(&d.wb, &sent)) {
                        unload_guard::set_saving(false);
                    }
                    go_to(&id);
                }
                Err(why) => crate::arrived::say(app, "No copy was made", format!("The copy couldn't be made: {why}"), None),
            },
            Reply::Saved { doc, sent, link, copy } => {
                self.busy = false;
                self.error = None;
                self.pause.over();
                if let Some(d) = app.session.active_mut().filter(|d| d.uid == doc) {
                    d.saved = sent;
                    d.title = stem(&link.name);
                    // An imported file keeps its own name only until it is on the server.
                    d.path = None;
                }
                if let Some(of) = copy {
                    self.copy.made();
                    self.whole = Default::default();
                    // Said once it is there, by the name and place it got.
                    let beside = link.folder == of.folder;
                    let text = if of.sheets {
                        onesheet::copied(&of.name, &link.name, beside)
                    } else {
                        let place = if beside { "next to it" } else { "in your own files" };
                        format!(
                            "Your latest changes couldn't be added to the file, because it was saved by someone else (or by Starbase after it restarted) since this tab last had it. Nothing is lost: your changes were saved as \"{}\", {place}.",
                            link.name
                        )
                    };
                    app.message = Some(("Saved as a copy".into(), text));
                }
                set_query_file(&link.id);
                self.link = Some(link);
            }
            // Someone saved this file elsewhere since we opened it: keep both.
            Reply::Conflict { doc, sent, folder } => {
                self.copy.want(doc, false);
                self.save_copy(app, ctx, doc, sent, folder);
            }
            Reply::CopyTooBig(why) => {
                self.copy.too_big();
                self.handle(app, ctx, Reply::Failed(why));
            }
            Reply::Put(sent, reply) => {
                let version = if let Reply::Saved { link, .. } = &*reply { Some(link.version.clone()) } else { None };
                self.whole.heard(&sent, version);
                self.handle(app, ctx, *reply);
            }
            Reply::Failed(e) if e == "please sign in" => {
                self.save_failed();
                self.status.clear();
                crate::account::ask_sign_in();
            }
            Reply::NewMade(r) => self.new_made(ctx, r),
            Reply::SignedOut => {
                self.busy = false;
                self.status.clear();
                if let Some(absent) = self.absent.as_mut() {
                    absent.signed_out(crate::account::came_back());
                }
                crate::account::ask_sign_in();
            }
            Reply::NotOpened(why) => {
                self.busy = false;
                self.status.clear();
                self.not_opened(why);
            }
            Reply::Failed(e) => {
                self.save_failed();
                self.status.clear();
                self.renaming = false;
                if self.browser.open && !e.is_empty() {
                    self.browser.error = Some(e);
                    self.refresh(ctx);
                } else if !e.is_empty() {
                    self.error = Some(e);
                }
            }
            Reply::Listed(files, folders) => {
                if self.browser_to_file {
                    self.browser_to_file = false;
                    if let Some(f) = self.link.as_ref().and_then(|l| files.iter().find(|f| f.id == l.id)) {
                        self.browser.show_in(&f.folder.clone());
                    }
                }
                self.browser.files = files;
                self.browser.folders = folders;
                self.browser.loading = false;
            }
            Reply::Bin(items) => {
                self.browser.bin = items;
                self.browser.loading = false;
            }
            Reply::Refresh => self.refresh(ctx),
            Reply::Info(location, locked, user) => {
                self.location = location;
                self.user = Some(user);
                // Signing in is account.rs's (it asks /api/info itself).
                let _ = locked;
            }
            Reply::NewFolder(path) => {
                self.refresh(ctx);
                self.browser.rename_new_folder(&path);
            }
            Reply::RenamedId(id, name) => {
                if let Some(l) = self.link.as_mut().filter(|l| l.id == id) {
                    l.name = name.clone();
                    if let Some(d) = app.session.active_mut() {
                        d.title = stem(&name);
                    }
                }
                self.refresh(ctx);
            }
            Reply::Download(name, bytes) => {
                if let Err(e) = crate::web::download_file(&name, &bytes) {
                    self.browser.error = Some(e);
                }
            }
            Reply::History(page, more) => self.history.loaded(page, more),
            Reply::Restored(v) => self.history.restored(&v),
            Reply::HistoryReload => self.history_ask(app, ctx, Req::Load),
            Reply::HistoryError(e) => {
                self.history.panel.restoring = false;
                self.history.error = Some(e);
            }
            Reply::VersionBytes(id, bytes) => {
                if self.history.open && self.history.selected == id {
                    let name = self.link.as_ref().map(|l| l.name.clone()).unwrap_or_else(|| "version.xlsx".into());
                    match bytes.and_then(|b| version_preview(app, &name, &b)) {
                        Ok(p) => self.history.preview = Some(p),
                        Err(e) => self.history.error = Some(format!("This version can't be shown: {e}")),
                    }
                }
            }
            Reply::Opened { id, name, version, bytes, folder, last } => {
                self.busy = false;
                self.status.clear();
                let old = app.session.active().filter(|d| !d.is_dirty()).map(|d| d.uid);
                let b64 = gridcraft_engine::io::base64_encode(starbase_templates::kinds::whole_letters(&name, &bytes));
                let opened = starbase_templates::kinds::not_text(&name, &bytes)
                    .map_or_else(|| app.run("file.open", json!({ "name": name, "base64": b64 })), |why| Err(why.into()));
                match opened {
                    Ok(_) => {
                        if let Some(i) = old.and_then(|u| app.session.document_index(u)) {
                            app.session.close_document(i);
                        }
                        let doc = app.session.active().map_or(0, |d| d.uid);
                        // As the server does on opening (Google Sheets' Clip and the imports,
                        // kept in StarSheets' section of the file), so both have the same
                        // workbook and the server needn't send it again (live.rs Hello `have`).
                        starsheets_sync::from_host_recalc(&mut app.session);
                        if let Some(d) = app.session.active_mut() {
                            d.title = stem(&name);
                            d.path = None;
                            d.saved = d.wb.clone();
                        }
                        let (saved, by) = last_save(last);
                        self.link = Some(Link { doc, id, name, version, folder, saved, by });
                        self.absent = None;
                        app.session.read_only = crate::liveline::cut_on_opening(&app.session, self.linked_name());
                        self.restore = Some(doc);
                        app.after_engine();
                    }
                    Err(e) => {
                        let e = gridcraft_ui_egui::clean_error(&e);
                        if !self.not_opened(Why::Said(format!("The file came, but it can't be read ({e})."))) {
                            self.error = Some(e);
                        }
                    }
                }
            }
            Reply::Renamed(name) => {
                self.renaming = false;
                if let Some(l) = &mut self.link {
                    l.name = name.clone();
                }
                if let Some(d) = app.session.active_mut() {
                    d.title = stem(&name);
                }
            }
            Reply::OpenTab(id) => {
                if !open_tab(&id) {
                    let text =
                        "The browser blocked the new tab. The imported file is saved: open it from File › Open, or allow pop-ups for this site.";
                    crate::arrived::say(app, "Opened in File › Open", text.into(), None);
                }
            }
            Reply::Navigate(id) => {
                unload_guard::set_saving(false);
                go_to(&id);
            }
        }
    }

    /// Imported or dropped files: when the open spreadsheet already has something in it, each one
    /// is converted to .xlsx, saved to the server and opened in a new tab (as Sheets does)
    /// instead of in this tab. Call before GridCraft takes its inbox.
    pub fn take_imports(&mut self, app: &mut SheetApp, inbox: &gridcraft_ui_egui::Inbox, ctx: &egui::Context) {
        if !app.session.active().is_some_and(|d| has_data(&d.wb)) {
            return;
        }
        let arrived: Vec<(String, Vec<u8>)> = std::mem::take(&mut *inbox.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        for (name, bytes) in arrived {
            match gridcraft_engine::io::open_bytes(&name, &bytes).and_then(|(wb, _)| gridcraft_engine::io::save_bytes(&wb, "import.xlsx")) {
                Ok(xlsx) => send(
                    Method::Post,
                    format!("{API}?name={}.xlsx&imported=1", enc(&stem(&name))),
                    Some(xlsx),
                    None,
                    self.inbox.clone(),
                    ctx.clone(),
                    |status, _, body| {
                        let v: Json = serde_json::from_slice(&body).unwrap_or_default();
                        match onesheet::made(status, &v) {
                            Ok(()) => Reply::OpenTab(v["id"].as_str().unwrap_or("").to_string()),
                            Err(why) => Reply::Failed(why),
                        }
                    },
                ),
                // A file that needs a password (or can't be read here): GridCraft's own open asks.
                Err(_) => inbox.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((name, bytes)),
            }
        }
    }

    /// What is open goes into a new .xlsx beside its file (`folder`: where the server says that is now), and is
    /// that file's from then on. An .xlsx also of a .csv, so that everything in it is kept, as the server's own
    /// copies are. Until it is there the page stays with the file it has, unsaved, and tries again (copyjob.rs).
    fn save_copy(&mut self, app: &mut SheetApp, ctx: &egui::Context, doc: u64, sent: Arc<Workbook>, folder: Option<String>) {
        self.busy = true; // so that a copy that can't even be made waits before the next try
        let begun = self.copy.begun(doc);
        let of = self.link.as_ref().filter(|l| l.doc == doc);
        let new_folder = &self.new_folder;
        let place = |sheets: bool| {
            // No date in the name: the server adds " (2)" if this name is taken too.
            let name = match of {
                Some(l) if sheets => onesheet::copy_name(&l.name),
                _ => copy_name(of.map(|l| l.name.as_str())),
            };
            let folder = folder.or(of.map(|l| l.folder.clone())).unwrap_or_else(|| new_folder.clone());
            (name, CopyOf { name: of.map_or(String::new(), |l| l.name.clone()), folder, own: new_folder.clone(), sheets })
        };
        let job = self.copy.next(&mut app.session, (doc, sent), place, new_token);
        // For Move to bin (to_bin.rs): what was typed goes into another file.
        if !begun && !job.as_ref().is_ok_and(|j| j.of.sheets) {
            self.copies += 1;
        }
        match job {
            Ok(j) => {
                let (folder, own) = (j.of.folder.clone(), j.of.own.clone());
                post_new(doc, j.sent, j.bytes, j.name, &folder, &own, Some(j.of), j.once, self.inbox.clone(), ctx.clone());
            }
            Err(e) => {
                self.save_failed();
                self.error = Some(e);
            }
        }
    }

    /// A request failed. If it was a save, the next one waits.
    fn save_failed(&mut self) {
        if std::mem::take(&mut self.busy) {
            self.pause.failed(gridcraft_ui_egui::monotonic_ms());
        }
    }

    /// Saves the active spreadsheet once it has data and nothing changed for a moment.
    fn autosave(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        let now = gridcraft_ui_egui::monotonic_ms();
        // The empty spreadsheet that stands for a file is nobody's: it is never saved.
        if self.absent.is_some() {
            self.save_now = false;
            return;
        }
        if let Some(doc) = crate::live::take_copy_wanted() {
            self.copy.want(doc, false);
        }
        let Some(d) = app.session.active() else { return };
        let copying = self.copying(d.uid);
        // A new spreadsheet that has just arrived on the server as it was before its first edits:
        // those edits are live editing's to send (as changes the server can undo), in a moment.
        // Saving here too put them in the file first, and the first edit could not be undone.
        // Only a tab that is closing or hidden before live editing connected saves them itself.
        let waiting = self.link.as_ref().is_some_and(|l| l.doc == d.uid)
            && app.session.sync_log.as_ref().is_some_and(|steps| steps.iter().any(|s| s.doc == d.uid));
        let leaving_new = (waiting || crate::live::new_file_unsent(d.uid)) && unload_guard::wants_save_now();
        if waiting && !leaving_new && !copying {
            ctx.request_repaint();
            return;
        }
        // A file open for live editing is saved by the server.
        if crate::live::handles(d.uid) && !leaving_new && !copying {
            return;
        }
        let key = (d.uid, Arc::as_ptr(&d.wb) as usize);
        if self.seen != Some(key) {
            self.seen = Some(key);
            self.changed_at = now;
            self.pause.typed();
        }
        let linked = self.link.as_ref().is_some_and(|l| l.doc == d.uid);
        let now_wanted = self.save_now && !linked;
        if linked {
            self.save_now = false;
        }
        if self.busy || self.whole.out() || self.renaming || !(now_wanted || copying || self.needs_save(d)) || app.editor.is_some() {
            return;
        }
        // The tab is closing or being hidden (unload_guard.rs): save now, don't wait.
        let closing = unload_guard::take_save_now();
        let flush = closing || now_wanted;
        if now - self.changed_at < SAVE_AFTER && !flush {
            ctx.request_repaint_after(std::time::Duration::from_millis(400));
            return;
        }
        // The last save failed: not again at once (card 667), unless the tab closes or what stood in its way is gone.
        let woken = ctx.clone();
        let back = (starbase_design::saved::times_back_online(move || woken.request_repaint()), crate::account::came_back());
        if std::mem::replace(&mut self.back, back) != back {
            self.pause.over();
        }
        let left = self.pause.left(now);
        if left > 0.0 && !closing {
            if crate::account::signed_out() {
                crate::account::wait_for_sign_in();
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(left as u64 + 1));
            return;
        }
        let sent = d.wb.clone();
        let doc = d.uid;
        if copying {
            self.save_copy(app, ctx, doc, sent, None);
            return;
        }
        let title = display_name(d);
        let file = self.link.as_ref().filter(|l| l.doc == doc).map(|l| l.name.clone());
        let bytes = match onesheet::save_as(d, file.as_deref()) {
            Ok(Save::File(b)) => b,
            // More sheets than the file can hold, whatever made them: never as text into it.
            Ok(Save::Copy) => {
                self.copy.want(doc, true);
                self.save_copy(app, ctx, doc, sent, None);
                return;
            }
            // Its format can't be written: nothing is sent, the changes stay here, and the page says so.
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        self.busy = true;
        match self.link.clone().filter(|l| l.doc == doc) {
            // A file whose version is unknown cannot be saved over: the server would refuse, and
            // sending it without could overwrite someone else's changes.
            Some(l) if l.version.is_empty() => {
                self.busy = false;
                self.error = Some("Not saved: this file's version is unknown, so saving could overwrite someone else's changes. Open it again from the home screen.".into());
            }
            Some(l) => {
                self.whole.send(doc, sent.clone());
                let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
                let sent2 = sent.clone();
                let (url, version) = (format!("{API}/{}", l.id), l.version.clone());
                let then = move |status: u16, _: web_sys::Headers, body: Vec<u8>| {
                    let (status, body) = match ours(Ok((status, body)), &["version"]) {
                        Ok(answer) => answer,
                        Err(why) => return Reply::Failed(format!("Not saved: {why}.")),
                    };
                    let v: Json = serde_json::from_slice(&body).unwrap_or_default();
                    if status == 409 {
                        return Reply::Conflict { doc, sent: sent2, folder: v["folder"].as_str().map(str::to_string) };
                    }
                    let name = v["name"].as_str().map_or(l.name.clone(), str::to_string);
                    let folder = v["folder"].as_str().map_or(l.folder.clone(), str::to_string);
                    let (saved, by) = last_save(LastSave::from_answer(&v));
                    Reply::Saved {
                        doc,
                        sent: sent2,
                        link: Link { version: v["version"].as_str().unwrap_or("").to_string(), name, folder, saved, by, ..l },
                        copy: None,
                    }
                };
                wasm_bindgen_futures::spawn_local(async move {
                    let reply = ask(Method::Put, url, Some(bytes), Some(version), then).await;
                    inbox.borrow_mut().push(Reply::Put(sent, Box::new(reply)));
                    ctx.request_repaint();
                });
            }
            None => {
                // A new spreadsheet goes up as it was before its first edits, which then follow as
                // live changes, so the server can undo them (live.rs). Not while the tab closes:
                // then everything goes now.
                let base = if closing { None } else { crate::live::new_file_base(app, doc) };
                let (sent, bytes) = match base.map(|b| xlsx(&b, "book.xlsx").map(|x| (b, x))) {
                    Some(Ok(pair)) => pair,
                    Some(Err(_)) | None => {
                        app.session.sync_log = None;
                        (sent, bytes)
                    }
                };
                post_new(doc, sent, bytes, title, &self.new_folder, &self.new_folder, None, String::new(), self.inbox.clone(), ctx.clone());
            }
        }
    }

    /// A title changed in the app (click the title to rename) renames the file on the server.
    fn rename_if_needed(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        if self.busy || self.renaming {
            return;
        }
        let Some(l) = self.link.clone() else { return };
        let Some(d) = app.session.active().filter(|d| d.uid == l.doc) else { return };
        let Some(want) = rename_to(d, &l.name) else { return };
        let now = ctx.input(|i| i.time);
        if self.renamed_to.as_ref().is_some_and(|(name, until)| *name == want && now < *until) {
            return;
        }
        self.renamed_to = Some((want.clone(), now + 30.0));
        self.renaming = true;
        send(Method::Post, format!("{API}/{}/rename?name={}", l.id, enc(&want)), None, None, self.inbox.clone(), ctx.clone(), |_, _, body| {
            let v: Json = serde_json::from_slice(&body).unwrap_or_default();
            match v["name"].as_str() {
                Some(n) => Reply::Renamed(n.to_string()),
                None => Reply::Failed("rename failed".into()),
            }
        });
    }

    /// The file window and the version list.
    pub fn ui(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        if let Some((Reply::Opened { name, .. }, shown)) = &mut self.opening {
            egui::Area::new(egui::Id::unique("starsheets_opening"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    crate::house::card_frame().show(ui, |ui| {
                        ui.label(egui::RichText::new(format!("Opening {}…", stem(name))).size(crate::house::BODY).color(crate::theme::text()))
                    });
                });
            *shown = true;
            ui.ctx().request_repaint();
        }
        let keys = std::mem::take(&mut self.browser_keys);
        for action in self.browser.ui(ui.ctx(), &keys) {
            self.act(app, ui.ctx(), action);
        }
        if self.details {
            self.details_ui(app, ui.ctx());
        }
        self.bin_ui(ui.ctx());
        self.new_popup_ui(ui.ctx());
    }

    /// Move to bin was chosen for `l`: to_bin.rs in the design crate has the steps, the same as in Docs and Slides.
    fn start_bin(&mut self, ctx: &egui::Context, l: &Link) {
        let me = crate::account::me().map(|me| me.username);
        self.to_bin.begin(ctx, self.bin_page(&l.id), LIVE_LIMIT_S, &l.folder, me.as_deref(), API);
    }

    fn bin_page<'a>(&self, id: &'a str) -> Page<'a> {
        Page { id, saves: self.saves, copies: self.copies, refused: crate::arrived::refusals() }
    }

    /// Every frame: the window over the page while Move to bin runs, and what comes of it.
    fn bin_ui(&mut self, ctx: &egui::Context) {
        let page = self.bin_page(self.link.as_ref().map_or("", |l| l.id.as_str()));
        let bar = ctx.clone();
        // On the bar, not in a box: the last words can come when the person is typing again.
        let say = move |words: String| match words.as_str() {
            starbase_design::drive::SIGN_IN => crate::account::ask_sign_in(),
            words => starbase_design::to_bin::say(&bar, words),
        };
        let draw = |window| crate::house::to_bin(ctx, window);
        self.to_bin.frame(ctx, page, draw, (API, &page_url("")), say, || unload_guard::set_saving(false));
    }

    /// The New popup, each frame while it is open. Create opens the blank tab on the click itself
    /// (so the browser allows it), then asks the server; the answer sets that tab's address.
    fn new_popup_ui(&mut self, ctx: &egui::Context) {
        use starbase_design::ui::editor_new::{EditorListing, EditorOut};
        if starbase_design::ui::editor_new::made_open_clicked(ctx)
            && let Some(id) = self.made_id.take()
        {
            open_url(&page_url(&id));
        }
        let Some(mut n) = self.new_popup.take() else { return };
        let files: Vec<(String, String)> = self.browser.files.iter().map(|f| (f.folder.clone(), f.name.clone())).collect();
        let l = EditorListing { folders: &self.browser.folders, files: &files };
        let out = n.show(ctx, crate::theme::look(), &|name, c| crate::icons::icon_in(name, c), &l);
        for (name, rect) in &n.targets {
            crate::house::target(ctx, name, *rect);
        }
        match out {
            EditorOut::Cancel => return,
            EditorOut::Create(ask) => {
                self.new_tab = web_sys::window().and_then(|w| w.open_with_url_and_target("about:blank", "_blank").ok().flatten());
                // Its own request, so only ITS failure shows in the popup (not a stray save error).
                let (inbox, repaint, url) = (self.inbox.clone(), ctx.clone(), ask.query());
                wasm_bindgen_futures::spawn_local(async move {
                    let made = new_file(fetch(Method::Post, &url, None, None).await, starbase_design::ui::new_dialog::OFFLINE);
                    inbox.borrow_mut().push(Reply::NewMade(made));
                    repaint.request_repaint();
                });
            }
            EditorOut::Nothing => {}
        }
        self.new_popup = Some(n);
    }

    /// `api/new` answered: the tab opened on Create goes to the new file; a failure closes it and
    /// shows the words in the popup (name, place and template kept).
    fn new_made(&mut self, ctx: &egui::Context, made: Result<(String, String), String>) {
        let tab = self.new_tab.take();
        match made {
            Ok((id, name)) => {
                self.new_popup = None;
                match tab {
                    Some(t) => {
                        let _ = t.location().set_href(&page_url(&id));
                    }
                    // The browser blocked the tab: the file is made; the bar offers it (card 293, test 30).
                    None => {
                        self.made_id = Some(id);
                        starbase_design::ui::editor_new::say_made(ctx, &name);
                    }
                }
            }
            Err(words) => {
                if let Some(t) = tab {
                    let _ = t.close();
                }
                if let Some(n) = self.new_popup.as_mut() {
                    n.failed(&words);
                }
            }
        }
    }
}

/// 16 random hex digits: one New popup's token (kept across retries, so a retry makes no second file).
fn new_token() -> String {
    format!("{:08x}{:08x}", (js_sys::Math::random() * 4_294_967_296.0) as u32, (js_sys::Math::random() * 4_294_967_296.0) as u32)
}

impl Files {
    /// Whether version history is showing (it takes the place of the spreadsheet, web.rs).
    pub fn history_open(&self) -> bool {
        self.history.open
    }

    /// Version history as the test hook reports it: `{selected, versions, shown}`, or null.
    pub fn history_state(&self) -> Json {
        // The shared panel's own snapshot (open, selected place, can_restore, toast, …), plus
        // what Sheets knows: history mode, the version ids, the rows' two lines.
        let mut snap: Json = serde_json::from_str(&self.history.panel.snapshot()).unwrap_or_default();
        if !self.history.open && self.history.panel.toast.is_none() {
            return Json::Null;
        }
        if let Some(m) = snap.as_object_mut() {
            let ids: Vec<&str> = self.history.list.iter().flatten().map(|v| v.id.as_str()).collect();
            let lines: Vec<String> = self.history.rows().iter().map(|r| format!("{} | {}", r.first_line(), r.second_line())).collect();
            m.insert("open".into(), json!(self.history.open));
            m.insert("panel_open".into(), json!(self.history.panel.open));
            m.insert("selected_id".into(), json!(self.history.selected));
            m.insert("versions".into(), json!(ids));
            m.insert("rows".into(), json!(lines));
            m.insert("shown".into(), json!(self.history.preview.is_some()));
            // The shown version's own active cell and where it sits on screen: clicks and the wheel
            // move these (the open file underneath, reported at the top level, stays put).
            let shown = self.history.preview.as_ref().and_then(|p| p.session.active().map(|d| (p, d.selection.active)));
            m.insert(
                "preview".into(),
                shown.map_or(
                    Json::Null,
                    |(p, a)| json!({"active": a.a1(), "activeXY": crate::linkcard::cell_rect(p, a).map(|r| json!([r.center().x, r.center().y]))}),
                ),
            );
            m.insert("error_text".into(), json!(self.history.error));
        }
        snap
    }

    /// Version history in place of the spreadsheet: the view, then what it asked for. The shown
    /// version is a spreadsheet of its own (read-only), so live editing and saving go on with
    /// the open file underneath, untouched.
    pub fn history_ui(&mut self, app: &mut SheetApp, ui: &mut Ui) {
        if let Some(p) = self.history.preview.as_mut() {
            p.logic(ui.ctx());
        }
        self.history.over(app, ui);
        for ask in self.history.take_reqs() {
            self.history_ask(app, ui.ctx(), ask);
        }
    }

    /// The page is back in history's place: before anything reads the keys.
    pub fn history_paste(&self, ctx: &egui::Context) {
        self.history.page_paste(ctx);
    }

    /// The page is back in history's place: before the cells read the keys.
    pub fn history_keys(&mut self, ctx: &egui::Context) {
        self.history.page_keys(ctx);
    }

    /// "Restored … Undo" on the page after a restore, and what its Undo asks for.
    pub fn history_toast(&mut self, app: &mut SheetApp, ctx: &egui::Context) {
        self.history.toast(ctx);
        for ask in self.history.take_reqs() {
            self.history_ask(app, ctx, ask);
        }
    }

    /// Carry out one thing the history view asked for. The URLs and the undo rule come from the
    /// shared client; this only fetches and says what to do with the answer.
    fn history_ask(&mut self, app: &mut SheetApp, ctx: &egui::Context, ask: Req) {
        let Some(l) = self.link.clone() else { return };
        let (inbox, ctx2) = (self.inbox.clone(), ctx.clone());
        let (method, url) = match vc::request(API, &l.id, &ask) {
            Some(call) => call,
            // A copy of the file as it is now is made from the open workbook: nothing to fetch.
            None if matches!(ask, Req::Copy(_)) => (vc::Method::Get, String::new()),
            None => {
                // The file as it is now is the open workbook: no need to fetch it.
                if matches!(ask, Req::Show(_)) {
                    let doc = app
                        .session
                        .active()
                        .map(|d| gridcraft_engine::DocState::from_saved((*d.wb).clone(), None, d.title.clone(), gridcraft_engine::Trust::FromFile));
                    if let Some(doc) = doc {
                        self.history.preview = Some(version_app(app, doc));
                    }
                }
                return;
            }
        };
        let method = match method {
            vc::Method::Get => Method::Get,
            vc::Method::Post => Method::Post,
        };
        let (failed, needs) = (vc::failure_word(&ask), vc::needs(&ask));
        match ask {
            Req::Load => get_then(url, needs, inbox, ctx2, |r| Reply::History(r.map(|b| Listing::parse_bytes(&b)), false)),
            Req::More(_) => get_then(url, needs, inbox, ctx2, |r| Reply::History(r.map(|b| Listing::parse_bytes(&b)), true)),
            // Undo a restore: the newest "Before restore" version the server kept goes back.
            Req::Undo => wasm_bindgen_futures::spawn_local(async move {
                let undone = async {
                    let list = asked(method, &url, None, needs, failed).await?;
                    let back = Listing::parse_bytes(&list).undo_target().map(|v| Req::Restore(v.id.clone())).ok_or("Nothing to undo.")?;
                    let (_, url) = vc::request(API, &l.id, &back).ok_or("Nothing to undo.")?;
                    asked(Method::Post, &url, None, vc::needs(&back), failed).await
                };
                let reply = undone.await.map_or_else(Reply::HistoryError, |_| Reply::Navigate(l.id));
                inbox.borrow_mut().push(reply);
                ctx2.request_repaint();
            }),
            Req::Show(id) => get_then(url, needs, inbox, ctx2, move |r| Reply::VersionBytes(id, r)),
            // The server keeps the current content as a version first, so a restore loses nothing;
            // the page then opens the file again.
            Req::Restore(v) => wasm_bindgen_futures::spawn_local(async move {
                let reply = match asked(method, &url, None, needs, failed).await {
                    Ok(_) => {
                        inbox.borrow_mut().push(Reply::Restored(v));
                        Reply::Navigate(l.id)
                    }
                    Err(e) => Reply::HistoryError(e),
                };
                inbox.borrow_mut().push(reply);
                ctx2.request_repaint();
            }),
            Req::Name(..) => wasm_bindgen_futures::spawn_local(async move {
                let named = asked(method, &url, None, needs, failed).await;
                inbox.borrow_mut().push(named.map_or_else(Reply::HistoryError, |_| Reply::HistoryReload));
                ctx2.request_repaint();
            }),
            // A copy of that version as a new file beside this one, opened in a new tab.
            Req::Copy(v) => {
                let when = self.history.list.iter().flatten().find(|x| x.id == v).map(|x| vc::when(x.saved)).unwrap_or_default();
                let name = format!("Copy of {} ({when})", stem(&l.name));
                let current = if v == CURRENT { app.session.active().and_then(|d| xlsx(&d.wb, "copy.xlsx").ok()) } else { None };
                let post = format!("{API}?name={}&folder={}", enc(&format!("{name}.xlsx")), enc(&l.folder));
                wasm_bindgen_futures::spawn_local(async move {
                    let made = async {
                        let bytes = match current {
                            Some(b) => b,
                            None => match checked(fetch(method, &url, None, None).await, needs) {
                                Ok((200..=299, h, b)) if !is_a_file(h.get("X-File-Name").ok().flatten().is_some(), &b) => {
                                    return Err(no_answer(failed, FOREIGN));
                                }
                                got => answered(got, failed)?,
                            },
                        };
                        asked(Method::Post, &post, Some(bytes), &["id"], failed).await
                    };
                    let reply = made.await.map_or_else(Reply::HistoryError, |body| {
                        let v: Json = serde_json::from_slice(&body).unwrap_or_default();
                        Reply::OpenTab(v["id"].as_str().unwrap_or("").to_string())
                    });
                    inbox.borrow_mut().push(reply);
                    ctx2.request_repaint();
                });
            }
            Req::Close => {}
        }
    }

    /// Whether the workbook should be (re)saved: it has data and either changed or isn't on the
    /// server yet (an imported file opens unchanged but still needs its first upload).
    fn needs_save(&self, d: &gridcraft_engine::DocState) -> bool {
        let linked = self.link.as_ref().is_some_and(|l| l.doc == d.uid);
        has_data(&d.wb) && (d.is_dirty() || !linked)
    }
}

impl Files {
    /// File › Details, after Google Sheets: where the file is and when it was saved, and what it
    /// holds.
    fn details_ui(&mut self, app: &SheetApp, ctx: &egui::Context) {
        let Some(d) = app.session.active() else {
            self.details = false;
            return;
        };
        let place = if self.location.is_empty() { "the server".to_string() } else { self.location.clone() };
        let linked = self.link.as_ref().filter(|l| l.doc == d.uid);
        let (location, saved) = match linked {
            Some(l) => {
                let mut parts = vec![place];
                parts.extend(l.folder.split('/').filter(|p| !p.is_empty()).map(str::to_string));
                (parts.join(" › "), saved_text(l.saved))
            }
            None => ("Not saved yet".to_string(), "Not saved yet".to_string()),
        };
        let (mut cells, mut formulas, mut charts, mut notes) = (0usize, 0usize, 0usize, 0usize);
        for sh in &d.wb.sheets {
            for (_, c) in sh.cells.iter() {
                if c.formula.is_some() {
                    formulas += 1;
                }
                if c.formula.is_some() || !c.value.is_empty() {
                    cells += 1;
                }
            }
            charts += sh.charts.len();
            notes += sh.comments.len();
        }
        let rows = [
            ("Name", display_name(d)),
            ("Location", location),
            ("Last saved", saved),
            ("Sheets", d.wb.sheets.len().to_string()),
            ("Cells with data", cells.to_string()),
            ("Formulas", formulas.to_string()),
            ("Charts", charts.to_string()),
            ("Notes", notes.to_string()),
            ("Starbase Sheets", env!("CARGO_PKG_VERSION").to_string()),
        ];
        let mut close = false;
        let mut done = false;
        crate::house::dialog(ctx, "starsheets_details", 440.0, "Document details", Some(&mut close), |ui| {
            egui::Grid::new("starsheets_details_grid").num_columns(2).spacing(vec2(crate::house::L, crate::house::S)).show(ui, |ui| {
                for (k, v) in &rows {
                    ui.label(RichText::new(*k).size(crate::house::BODY).color(crate::theme::text_dim()));
                    ui.add(starbase_design::ui::copyable(RichText::new(v).size(crate::house::BODY).color(crate::theme::text())));
                    ui.end_row();
                }
            });
            if crate::house::actions(ui, &["Close"]).is_some() || starbase_design::typing::escape_pressed(ui.ctx()) {
                done = true;
            }
        });
        if close || done {
            self.details = false;
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        if !self.browser.open {
            return;
        }
        list_files(self.inbox.clone(), ctx.clone());
        if self.browser.in_bin {
            list_bin(self.inbox.clone(), ctx.clone());
        }
    }

    /// Carries out what the file window asked for, on the server; each answer lists again.
    fn act(&mut self, app: &mut SheetApp, ctx: &egui::Context, action: crate::filebrowser::Action) {
        use crate::filebrowser::{Action, Item};
        self.browser.error = None;
        let inbox = self.inbox.clone();
        let refresh = |_: u16, _: web_sys::Headers, _: Vec<u8>| Reply::Refresh;
        match action {
            Action::Open(id, _) if self.browser.name_of(&id).is_some_and(|n| is_doc(&n) || crate::store::opens_in_docs(&n)) => {
                // A document opens in StarDocs (a presentation in Starbase Slides), in a new tab
                // (this tab keeps its spreadsheet).
                open_url(&file_url(&id, &self.browser.name_of(&id).unwrap_or_default()));
            }
            Action::Open(id, new_tab) => {
                // This tab only when the sheet here is completely blank; else a new tab.
                let keep = app.session.active().is_some_and(|d| has_data(&d.wb)) || self.busy;
                if new_tab || keep {
                    open_tab(&id);
                } else {
                    self.browser.open = false;
                    go_to(&id);
                }
            }
            Action::NewSheet(folder) => {
                open_url(&format!("{}?folder={}", page_url(""), enc(&folder)));
            }
            Action::NewFolder(parent) => {
                send(Method::Post, format!("api/folders?path={}&name=New%20folder", enc(&parent)), None, None, inbox, ctx.clone(), |_, _, body| {
                    let v: Json = serde_json::from_slice(&body).unwrap_or_default();
                    Reply::NewFolder(v["path"].as_str().unwrap_or("").to_string())
                });
            }
            Action::Rename(Item::File(id), name) => {
                let id2 = id.clone();
                send(Method::Post, format!("{API}/{id}/rename?name={}", enc(&name)), None, None, inbox, ctx.clone(), move |_, _, body| {
                    let v: Json = serde_json::from_slice(&body).unwrap_or_default();
                    Reply::RenamedId(id2, v["name"].as_str().unwrap_or("").to_string())
                });
            }
            Action::Rename(Item::Folder(path), name) => {
                send(Method::Post, format!("api/folders/rename?path={}&name={}", enc(&path), enc(&name)), None, None, inbox, ctx.clone(), refresh);
            }
            Action::Paste(items, folder, cut) => {
                for item in items {
                    let url = match (&item, cut) {
                        (Item::File(id), true) => format!("{API}/{id}/move?folder={}", enc(&folder)),
                        (Item::File(id), false) => format!("{API}/{id}/copy?folder={}", enc(&folder)),
                        (Item::Folder(p), true) => format!("api/folders/move?path={}&to={}", enc(p), enc(&folder)),
                        (Item::Folder(p), false) => format!("api/folders/copy?path={}&to={}", enc(p), enc(&folder)),
                    };
                    send(Method::Post, url, None, None, inbox.clone(), ctx.clone(), refresh);
                }
            }
            Action::Duplicate(id) => send(Method::Post, format!("{API}/{id}/copy"), None, None, inbox, ctx.clone(), refresh),
            Action::Delete(items) => {
                let open_one = self.link.as_ref().map(|l| l.id.clone());
                for item in items {
                    match item {
                        // The open spreadsheet going to the bin: this tab starts a new one.
                        Item::File(id) if Some(&id) == open_one.as_ref() => {
                            send(Method::Delete, format!("{API}/{id}"), None, None, inbox.clone(), ctx.clone(), |_, _, _| {
                                Reply::Navigate(String::new())
                            });
                        }
                        Item::File(id) => send(Method::Delete, format!("{API}/{id}"), None, None, inbox.clone(), ctx.clone(), refresh),
                        Item::Folder(p) => {
                            send(Method::Delete, format!("api/folders?path={}", enc(&p)), None, None, inbox.clone(), ctx.clone(), refresh)
                        }
                    }
                }
            }
            Action::Download(id, name) => {
                send(Method::Get, format!("{API}/{id}"), None, None, inbox, ctx.clone(), move |_, _, bytes| Reply::Download(name, bytes));
            }
            Action::Restore(name) => send(Method::Post, format!("api/bin/restore?name={}", enc(&name)), None, None, inbox, ctx.clone(), refresh),
            Action::Purge(name) => {
                let url = name.map_or_else(|| "api/bin".to_string(), |n| format!("api/bin?name={}", enc(&n)));
                send(Method::Delete, url, None, None, inbox, ctx.clone(), refresh);
            }
            Action::ShowBin => {
                self.browser.loading = true;
                list_bin(inbox, ctx.clone());
            }
        }
    }
}

/// Files from this size on show "Opening …" before they are read (smaller ones open at once).
const OPENING_NOTICE_FROM: usize = 512 * 1024;

pub(crate) fn enc(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
}

fn now_unix() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}

/// For File › Details: "12 Dec 2026, 14:05 (5 min ago)", without the brackets from a day on.
fn saved_text(unix: i64) -> String {
    if unix <= 0 {
        return "at an unknown time".into();
    }
    let now = now_unix();
    let text = date_text(unix);
    if now - unix < 86_400 { format!("{text} ({})", starbase_design::saved::ago(unix, now, 0)) } else { text }
}

pub(crate) fn date_text(unix: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(unix as f64 * 1000.0));
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    format!("{} {} {}, {:02}:{:02}", d.get_date(), M[d.get_month() as usize % 12], d.get_full_year(), d.get_hours(), d.get_minutes())
}

fn query_file() -> Option<String> {
    query_param("file")
}

fn query_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(name).filter(|s| !s.is_empty())
}

fn open_url(url: &str) -> bool {
    web_sys::window().and_then(|w| w.open_with_url_and_target(url, "_blank").ok().flatten()).is_some()
}

/// Puts `?file=<id>` in the address bar without reloading.
fn set_query_file(id: &str) {
    let Some(w) = web_sys::window() else { return };
    if query_file().as_deref() == Some(id) {
        return;
    }
    if let Ok(h) = w.history() {
        let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&format!("?file={id}")));
    }
}

pub(crate) fn page_url(id: &str) -> String {
    let path = web_sys::window().and_then(|w| w.location().pathname().ok()).unwrap_or_else(|| "/".into());
    if id.is_empty() { path } else { format!("{path}?file={id}") }
}

fn go_to(id: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.location().set_href(&page_url(id));
    }
}

/// Whether a file name is a StarDocs document (.docx, .odt): it opens in StarDocs, not here.
pub use crate::store::is_doc;

/// StarDocs' page, which sits in `docs/` beside this one: `""` for a new document, else the
/// file with that id. Extra query text (`&folder=…`) follows as given.
pub fn docs_url(id: &str, extra: &str) -> String {
    let path = web_sys::window().and_then(|w| w.location().pathname().ok()).unwrap_or_else(|| "/".into());
    let dir = path.rsplit_once('/').map_or("/".to_string(), |(d, _)| format!("{d}/"));
    let q = if id.is_empty() { "new=1".to_string() } else { format!("file={id}") };
    format!("{dir}docs/?{q}{extra}")
}

/// Starbase Slides' page, in `slides/` beside this one, as [`docs_url`].
pub fn slides_url(id: &str, extra: &str) -> String {
    docs_url(id, extra).replacen("docs/?", "slides/?", 1)
}

/// The page a file opens on: Starbase Slides for a presentation, StarDocs for a document, this
/// page for a spreadsheet.
pub fn file_url(id: &str, name: &str) -> String {
    if crate::store::is_slides(name) {
        slides_url(id, "")
    } else if is_doc(name) || crate::store::opens_in_docs(name) {
        docs_url(id, "")
    } else {
        page_url(id)
    }
}

/// Opens a new tab; false when the browser blocked it.
fn open_tab(id: &str) -> bool {
    web_sys::window().and_then(|w| w.open_with_url_and_target(&page_url(id), "_blank").ok().flatten()).is_some()
}

pub(crate) use crate::store::Method;

/// Sends a request and turns the answer into a Reply (network and server errors become Failed).
fn send(
    method: Method,
    url: String,
    body: Option<Vec<u8>>,
    if_match: Option<String>,
    inbox: Rc<RefCell<Vec<Reply>>>,
    ctx: egui::Context,
    then: impl FnOnce(u16, web_sys::Headers, Vec<u8>) -> Reply + 'static,
) {
    wasm_bindgen_futures::spawn_local(async move {
        let reply = ask(method, url, body, if_match, then).await;
        inbox.borrow_mut().push(reply);
        ctx.request_repaint();
    });
}

/// [`send`], with the Reply handed back.
async fn ask(
    method: Method,
    url: String,
    body: Option<Vec<u8>>,
    if_match: Option<String>,
    then: impl FnOnce(u16, web_sys::Headers, Vec<u8>) -> Reply,
) -> Reply {
    let failed = if method == Method::Put { "Not saved" } else { "That didn't work" };
    match fetch(method, &url, body, if_match).await {
        Ok((status, headers, bytes)) if status < 400 || status == 409 => then(status, headers, bytes),
        Ok((status, _, bytes)) if !is_ours(status, &bytes, &[]) => Reply::Failed(no_answer(failed, FOREIGN)),
        Ok((status, _, bytes)) => {
            let v: Json = serde_json::from_slice(&bytes).unwrap_or_default();
            Reply::Failed(v["error"].as_str().map_or(format!("server said {status}"), str::to_string))
        }
        Err(e) if e == FOREIGN => Reply::Failed(no_answer(failed, &e)),
        Err(e) => Reply::Failed(e),
    }
}

/// A plain GET (used for the web fonts).
pub(crate) async fn get_bytes(url: &str) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    fetch(Method::Get, url, None, None).await
}

thread_local! {
    /// Requests that change something (saves, uploads, renames…) still on their way: leaving the
    /// page now (to renew the sign-in) could lose them.
    static WRITES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Whether a request that changes something is still on its way.
pub(crate) fn writes_in_flight() -> bool {
    WRITES.with(|w| w.get() > 0)
}

/// Counts a writing request while it lasts.
struct Writing;

impl Writing {
    fn new() -> Writing {
        WRITES.with(|w| w.set(w.get() + 1));
        Writing
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITES.with(|w| w.set(w.get().saturating_sub(1)));
    }
}

pub(crate) async fn fetch(
    method: Method,
    url: &str,
    body: Option<Vec<u8>>,
    if_match: Option<String>,
) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    fetch_with_timeout(method, url, body, if_match, None).await
}

/// `api/info`, with a time limit: a server that keeps the page waiting this long counts as busy.
pub(crate) async fn ask_info() -> Result<(u16, Vec<u8>), String> {
    fetch_with_timeout(Method::Get, "api/info", None, None, Some(10_000)).await.map(|(status, _, body)| (status, body))
}

/// The server's own answer to `api/info`; `None` when it is starting or busy, or something else answered.
pub(crate) async fn server_info() -> Option<Json> {
    let (status, body) = ask_info().await.ok()?;
    crate::account_start::info(status, &body)
}

/// What [`fetch`] says when nothing answers.
const NO_SERVER: &str = "the file server can't be reached";
/// What a request that ran out of time fails with (see [`fetch_with_timeout`]).
pub(crate) const TIMED_OUT: &str = "the file server did not answer in time";

/// [`fetch`] that gives up after `timeout_ms` (the request is aborted and fails with [`TIMED_OUT`]),
/// so a stalled server can't leave a save "pending" for ever.
pub(crate) async fn fetch_with_timeout(
    method: Method,
    url: &str,
    body: Option<Vec<u8>>,
    if_match: Option<String>,
    timeout_ms: Option<i32>,
) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    fetch_saying(method, url, body, if_match, timeout_ms, None).await
}

/// [`fetch_with_timeout`] with one more header (name, value).
pub(crate) async fn fetch_saying(
    method: Method,
    url: &str,
    body: Option<Vec<u8>>,
    if_match: Option<String>,
    timeout_ms: Option<i32>,
    header: Option<(&str, &str)>,
) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    let _writing = (!matches!(method, Method::Get)).then(Writing::new);
    let (status, headers, bytes) = fetch_inner(method, url, body, if_match, timeout_ms, header).await?;
    // A session made through single sign-on has ended: the server says it can be renewed at the
    // provider without asking, and account.rs does that at a quiet moment instead of showing the
    // sign-in box.
    if status == 401 && serde_json::from_slice::<Json>(&bytes).is_ok_and(|v| v["renew"].as_bool() == Some(true)) {
        crate::account::renewal_needed();
    }
    if crate::signin_again::says_other_person(status, &bytes) {
        crate::account::somebody_else();
    }
    let answer = Ok((status, headers, bytes));
    if method == Method::Get { answer } else { starbase_design::browser_file::changed(answer) }
}

async fn fetch_inner(
    method: Method,
    url: &str,
    body: Option<Vec<u8>>,
    if_match: Option<String>,
    timeout_ms: Option<i32>,
    header: Option<(&str, &str)>,
) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    let init = web_sys::RequestInit::new();
    let w = web_sys::window().ok_or("no window")?;
    // The timer aborts the request (and the body read); `fired` tells that apart from a network error.
    let fired = Rc::new(std::cell::Cell::new(false));
    let timer = match timeout_ms {
        Some(ms) => {
            let controller = web_sys::AbortController::new().map_err(js)?;
            init.set_signal(Some(&controller.signal()));
            let fired = fired.clone();
            let abort = wasm_bindgen::closure::Closure::once_into_js(move || {
                fired.set(true);
                controller.abort();
            });
            Some(w.set_timeout_with_callback_and_timeout_and_arguments_0(abort.unchecked_ref(), ms).map_err(js)?)
        }
        None => None,
    };
    let result = fetch_send(&w, &init, method, url, body, if_match, header).await;
    if let Some(handle) = timer {
        w.clear_timeout_with_handle(handle);
    }
    if fired.get() && result.is_err() {
        return Err(TIMED_OUT.into());
    }
    result
}

async fn fetch_send(
    w: &web_sys::Window,
    init: &web_sys::RequestInit,
    method: Method,
    url: &str,
    body: Option<Vec<u8>>,
    if_match: Option<String>,
    header: Option<(&str, &str)>,
) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    let js = |e: wasm_bindgen::JsValue| format!("{e:?}");
    init.set_method(match method {
        Method::Get => "GET",
        Method::Post => "POST",
        Method::Put => "PUT",
        Method::Delete => "DELETE",
    });
    if url == "api/info" {
        // Chromium lets a second question for the same address wait for the first one's answer, in case it can be kept. The
        // settings ask this too, without a time limit: behind a question that is never answered every new one waited in vain.
        let _ = js_sys::Reflect::set(init, &"cache".into(), &"no-store".into());
    }
    if let Some(b) = body {
        // A small save survives the tab closing straight after (the browser's keepalive limit is 64 KB).
        if crate::store::outlives_page(url, b.len()) {
            let _ = js_sys::Reflect::set(init, &"keepalive".into(), &true.into());
        }
        init.set_body(&js_sys::Uint8Array::from(b.as_slice()));
    }
    let headers = web_sys::Headers::new().map_err(js)?;
    if let Some(v) = if_match {
        headers.set("If-Match", &v).map_err(js)?;
    }
    if let Some((name, value)) = header {
        headers.set(name, value).map_err(js)?;
    }
    init.set_headers(&headers);
    let req = web_sys::Request::new_with_str_and_init(url, init).map_err(js)?;
    let resp: web_sys::Response =
        wasm_bindgen_futures::JsFuture::from(w.fetch_with_request(&req)).await.map_err(|_| NO_SERVER.to_string())?.dyn_into().map_err(js)?;
    let buf = wasm_bindgen_futures::JsFuture::from(resp.array_buffer().map_err(js)?).await.map_err(js)?;
    Ok((resp.status(), resp.headers(), js_sys::Uint8Array::new(&buf).to_vec()))
}

/// Makes a new file called `name` in `folder`; where this person may not add files there (or it is gone), in
/// `own`. The server's answer, or its status (0: none) and in words why there is no file.
async fn post_beside(name: &str, bytes: Vec<u8>, folder: Option<&str>, own: &str, more: &str) -> Result<Json, (u16, String)> {
    let post = async |folder: &str, bytes| {
        let (status, _, body) = fetch(Method::Post, &format!("{API}?name={}&folder={}{more}", enc(name), enc(folder)), Some(bytes), None)
            .await
            .map_err(|why| (0, why))?;
        let (status, body) = ours(Ok((status, body)), &["id", "version"]).map_err(|why| (status, why))?;
        Ok::<_, (u16, String)>((status, serde_json::from_slice::<Json>(&body).unwrap_or_default()))
    };
    let first = folder.unwrap_or(own);
    let (mut status, mut v) = post(first, bytes.clone()).await?;
    if matches!(status, 403 | 404) && first != own {
        (status, v) = post(own, bytes).await?;
    }
    onesheet::made(status, &v).map(|()| v).map_err(|why| (status, why))
}

#[allow(clippy::too_many_arguments)]
fn post_new(
    doc: u64,
    sent: Arc<Workbook>,
    bytes: Vec<u8>,
    name: String,
    folder: &str,
    own: &str,
    copy: Option<CopyOf>,
    more: String,
    inbox: Rc<RefCell<Vec<Reply>>>,
    ctx: egui::Context,
) {
    let (folder, own) = (folder.to_string(), own.to_string());
    wasm_bindgen_futures::spawn_local(async move {
        // With its ending: the server would take that of a name like "Sales.csv" for the file's own.
        let reply = match post_beside(&format!("{name}.xlsx"), bytes, Some(&folder), &own, &more).await {
            Ok(v) => {
                let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
                let (saved, by) = last_save(LastSave::from_answer(&v));
                let link = Link { doc, id: s("id"), name: s("name"), version: s("version"), folder: s("folder"), saved, by };
                Reply::Saved { doc, sent, link, copy }
            }
            Err((413, why)) if copy.is_some() => Reply::CopyTooBig(why),
            Err((_, why)) if why == FOREIGN => Reply::Failed(format!("Not saved: {why}.")),
            Err((_, why)) => Reply::Failed(why),
        };
        inbox.borrow_mut().push(reply);
        ctx.request_repaint();
    });
}

/// A [`Link`]'s two fields (0: the server didn't say).
fn last_save(last: Option<LastSave>) -> (i64, By) {
    last.map_or((0, By::Unknown), |l| (l.at, l.by))
}

/// Reads the file of the address. Only its own answer says anything about it (card 647).
fn get_file(id: String, inbox: Rc<RefCell<Vec<Reply>>>, ctx: egui::Context) {
    wasm_bindgen_futures::spawn_local(async move {
        let answer = read_answer(fetch(Method::Get, &format!("{API}/{id}"), None, None).await, |h| h.get("X-File-Name").ok().flatten().is_some());
        let reply = match answer {
            Ok((200, headers, bytes)) => {
                let words = |key: &str| headers.get(key).ok().flatten().and_then(|n| serde_json::from_str::<String>(&n).ok());
                let name = words("X-File-Name").unwrap_or_else(|| "file.xlsx".into());
                let version = headers.get("ETag").ok().flatten().unwrap_or_default();
                let folder = words("X-Folder").unwrap_or_default();
                let last = LastSave::from_header(headers.get(starbase_design::saved::HEADER).ok().flatten().as_deref());
                Reply::Opened { id, name, version, bytes, folder, last }
            }
            Ok((401, ..)) => Reply::SignedOut,
            // Not this page's person was refused: somebody else signed in meanwhile (card 424).
            Ok((403 | 404, headers, _)) if starbase_design::page_person::answered_other(&headers) => Reply::NotOpened(Why::SomebodyElse),
            Ok((status, _, bytes)) => Reply::NotOpened(Why::refused(status, &starbase_design::browser_file::reason(status, &bytes))),
            Err(_) => Reply::NotOpened(Why::Away),
        };
        inbox.borrow_mut().push(reply);
        ctx.request_repaint();
    });
}

fn list_files(inbox: Rc<RefCell<Vec<Reply>>>, ctx: egui::Context) {
    send(Method::Get, API.to_string(), None, None, inbox, ctx, |_, _, body| {
        let v: Json = serde_json::from_slice(&body).unwrap_or_default();
        let s = |x: &Json, k: &str| x[k].as_str().unwrap_or("").to_string();
        let files = v["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| crate::store::in_open_list(f["name"].as_str().unwrap_or("")))
            .map(|f| crate::filebrowser::FileInfo {
                id: s(f, "id"),
                name: s(f, "name"),
                folder: s(f, "folder"),
                modified: f["modified"].as_i64().unwrap_or(0),
                size: f["size"].as_u64().unwrap_or(0),
            })
            .collect();
        let folders = v["folders"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
        Reply::Listed(files, folders)
    });
}

fn list_bin(inbox: Rc<RefCell<Vec<Reply>>>, ctx: egui::Context) {
    send(Method::Get, "api/bin".to_string(), None, None, inbox, ctx, |_, _, body| {
        let v: Json = serde_json::from_slice(&body).unwrap_or_default();
        let s = |x: &Json, k: &str| x[k].as_str().unwrap_or("").to_string();
        Reply::Bin(
            v.as_array()
                .into_iter()
                .flatten()
                .map(|b| crate::filebrowser::BinInfo {
                    name: s(b, "name"),
                    original: s(b, "original"),
                    deleted: b["deleted"].as_i64().unwrap_or(0),
                    folder: b["folder"].as_bool().unwrap_or(false),
                })
                .collect(),
        )
    });
}

/// A GET whose answer (the body, or why there is none) becomes a Reply. Unlike [`send`], a
/// failure doesn't become the file's save error: version history shows its own.
fn get_then(
    url: String,
    needs: &'static [&'static str],
    inbox: Rc<RefCell<Vec<Reply>>>,
    ctx: egui::Context,
    then: impl FnOnce(Result<Vec<u8>, String>) -> Reply + 'static,
) {
    wasm_bindgen_futures::spawn_local(async move {
        let got = asked(Method::Get, &url, None, needs, "the server couldn't send it").await;
        inbox.borrow_mut().push(then(got));
        ctx.request_repaint();
    });
}

/// One request: the body of the server's own "yes" ([`checked`]), or why there is none.
async fn asked(method: Method, url: &str, body: Option<Vec<u8>>, needs: &[&str], failed: &str) -> Result<Vec<u8>, String> {
    answered(checked(fetch(method, url, body, None).await, needs), failed)
}

fn answered<H>(got: Result<(u16, H, Vec<u8>), String>, failed: &str) -> Result<Vec<u8>, String> {
    match got {
        Ok((s, _, b)) if s < 400 => Ok(b),
        Ok((s, _, b)) => Err(server_error(s, &b, failed)),
        Err(why) if why == FOREIGN => Err(no_answer(failed, &why)),
        Err(why) => Err(why),
    }
}

/// The server's `error` text, or `what` and the status.
fn server_error(status: u16, body: &[u8], what: &str) -> String {
    let v: Json = serde_json::from_slice(body).unwrap_or_default();
    if v["error"].as_str().is_some_and(|e| e.trim().eq_ignore_ascii_case("no such file")) {
        return crate::home::said(&v, status);
    }
    v["error"].as_str().map_or_else(|| format!("{what} ({status})"), str::to_string)
}

/// A spreadsheet of its own for a version from the server (.xlsx bytes), read-only.
fn version_preview(app: &SheetApp, name: &str, bytes: &[u8]) -> Result<SheetApp, String> {
    if let Some(why) = starbase_templates::kinds::not_text(name, bytes) {
        return Err(why.into());
    }
    let (mut wb, _) = gridcraft_engine::io::open_bytes(name, starbase_templates::kinds::whole_letters(name, bytes))
        .map_err(|e| gridcraft_ui_egui::clean_error(&e.to_string()))?;
    // As a file opened for editing gets (Google's Clip, from StarSheets' part of the file).
    let imports = starsheets_sync::from_host(&mut wb);
    let mut doc = gridcraft_engine::DocState::from_saved(wb, None, stem(name), gridcraft_engine::Trust::FromFile);
    if imports {
        doc.calc.recalc_all(Arc::make_mut(&mut doc.wb));
    }
    Ok(version_app(app, doc))
}

/// A read-only spreadsheet showing `doc`, set up like the open one (its language, menus and
/// Sheets keys) but with no formula bar, as Sheets' history view has none.
fn version_app(app: &SheetApp, doc: gridcraft_engine::DocState) -> SheetApp {
    let mut session = gridcraft_engine::Session::new();
    session.add_document(doc);
    session.read_only = true;
    session.prefs.formula_bar = false;
    let mut p = SheetApp::new(session, gridcraft_ui_egui::Services::default());
    p.chrome = app.chrome;
    p.ui = app.ui.clone();
    // The fonts are already set up (by the open spreadsheet): draw from the first frame.
    p.fonts_ready = true;
    p.after_engine();
    p
}
