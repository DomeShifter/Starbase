//! The Starbase server link: when StarDocs is opened from the Starbase home screen
//! (`docs/?file=<id>`, or `docs/?new=1&folder=<folder>` for a new document) it reads and saves
//! the document through the server's files API (`api/files`, one folder up from this page)
//! instead of the browser's downloads.
//!
//! - Open: `GET api/files/<id>`; the reply's `ETag` is the file's version on disk.
//! - Save: `PUT api/files/<id>` with `If-Match: <version>`. Saves go one at a time; a save made
//!   while one is on its way waits, and only the newest waiting one is sent.
//! - What an answer means is decided in `save_answer.rs` (pure, tested natively).
//! - Changed elsewhere (409 "changed elsewhere", someone edited the file outside StarDocs or in another tab): the
//!   server's file is never overwritten. Did somebody only comment meanwhile, the comments go into the open
//!   document at a pause in typing and it is saved over the newer file (`joining.rs`, card 495). Else this
//!   version is kept as a new file beside it, "<name> (conflicted copy)" (as in Starbase Sheets), and the
//!   page carries on with that copy, saying so.
//! - A new document is made on its first save: `POST api/files?folder=…&name=…`.
//! - A commenter's new comments get the server's ids: the save reply's `ids` are kept and sent
//!   with every later save (`X-Comment-Ids`, comment_ids.rs), so the editor's ids never change
//!   and a save already waiting goes out right. The document is opened again only when the ids
//!   can't be kept, and then not before all they wrote is saved ([`Link::reopen_when_free`]).
//! - Changed elsewhere while a commenter wrote: their words stay on the page, unsaved, and are kept in
//!   this browser; they are told to copy them and add only what the file
//!   doesn't have, as it may be their own save whose answer was lost (`save_answer::not_taken`, card 683).
//! - A save goes over the version its content was made on, whatever was read since, and only the file
//!   itself is ever saved, never an older version or the blank page of a file that did not open
//!   (card 418: the rules are in `saves.rs`).
//! - Every save says how the page was opened (`X-Docs-Mode`: `save_answer::Mode`, card 495). A writer made
//!   commenter keeps what they typed on the screen, unsaved, and is told; what the server left out of a
//!   commenter's save is told too, never "Saved".
//! - Not signed in (401): the page goes to the sign-in page (the home screen's), which comes back
//!   to this document afterwards (`?next=`, a path on this server only).
//! - Exports (PDF, pictures, other formats) still download in the browser.
//!
//! The page saves by itself ([`Link::tick`]) a couple of seconds after the last change, like
//! Google Docs, and the title row shows "Saving…" / "Saved". The saving itself is the house save
//! loop (`starbase_design::save`, card 174 step 2a): one save at a time, a failed one tried again
//! after 2, 4, 8, 16, then every 30 s until it goes through or a newer save replaces it, and leaving
//! the page asks first while anything is not yet on the server ([`unsaved`]).
//! - Server not reachable: "Offline", and the bar says what of it is kept in this browser for this
//!   person and file (`starbase_design::unsent`: one copy per visit, card 546). Next time: "Unsent
//!   changes found, up to today 14:05. Discard / Send". Send saves it over the version it was made on
//!   (changed since: the conflicted-copy rule above).

use std::cell::RefCell;
use std::rc::Rc;

use wordcraft_ui_egui::{Services, WordApp};

/// The browser download WordCraft was given (`Services::download`).
type DownloadFn = Box<dyn Fn(&str, &[u8]) -> Result<(), String>>;

/// How long a message stays in the title row (milliseconds).
const NOTICE_MS: f64 = 20_000.0;

/// How long the document must sit unchanged before it saves by itself (milliseconds).
const QUIET_MS: f64 = 2000.0;

use crate::joining::{Hands, Joins, Newer, Refused, Turn as Join, joined, may_wait, page_bytes, version_of, words};
use crate::opening::{self, Got};
use crate::own_format;
use crate::save_answer::{Mode, Told, not_taken, refused, told};
use crate::saves::{
    Absent, Answer, Copied, Page, Save, Saves, SendStep, Step, copied, half_typed, may_send_unsent, next_step, no_download, send_step,
    typed_too_early,
};
use crate::template::Want;
use crate::versions::Req;
use starbase_design::browser_file::{
    FOREIGN, MadeCopy, checked, enc, go_home, header, home_address, is_a_file, keep_copy, names, new_file, no_answer, now, ours, put_kept,
    query_param, read_answer, reason, restored_words, said, set_title, sign_in_and_return, tells_role, tells_who,
};
pub(crate) use starbase_design::browser_file::{api, fetch, fetch_with};
use starbase_design::half_written::ThisDocument;
use starbase_design::own_doc::{NO_MERGE, NOT_THIS_FILE, Own, READ_AGAIN, Turn};
use starbase_design::save::{Reply, Unsent};
use starbase_design::save_rules::{conflicted_copy, restored_place, split_or, take_place};
use starbase_design::saved::{Facts, LastSave};
use starbase_design::to_bin;
use starbase_design::ui::new_dialog::NewAsk;
use starbase_design::ui::not_open::{KeptHere, SOMEBODY_ELSE, Why};
use starbase_design::ui::version_client as vc;
use starbase_design::unsent::{Browser, GONE, Keeping, Kept, Whose, owner, person};

/// How long after a failed read of the file it is read again (milliseconds).
const REREAD_MS: f64 = 5_000.0;
const TRYING: &str = "Trying again by itself; keep this tab open.";
/// Who says on the message bar that something is not saved (card 495).
const SAVE_BAR: &str = "docs-save";
/// And that something saved needs a word: the next save doesn't take that down.
const NOTE_BAR: &str = "docs-save-note";

/// The server's files API, under which a document's history and versions live.
const API: &str = "api/files";

/// The home screen's preview picture: the top of page 1, the size of a spreadsheet's (the
/// server's `thumbs::WIDTH`/`HEIGHT`), drawn here because the server can't lay out documents.
const THUMB_W: u32 = 720;
const THUMB_H: u32 = 480;

thread_local! {
    /// This page's link, for the unsaved-changes guard ([`unsaved`]), which is set up before it.
    static CURRENT: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

/// The page is being left (tab closed or hidden, back to Drive): a preview picture still waiting
/// for its 30 s is sent now (card 266). Nothing waiting, or its picture not drawn: nothing sent.
pub fn flush_thumb() {
    let state = CURRENT.with(|c| c.borrow().clone());
    let Some(state) = state else { return };
    let (link_id, ready) = {
        let s = state.borrow();
        let ok = !s.view_only && !s.saves.unsaved() && s.thumb_hold.as_ref().is_some_and(|h| h.0 == s.version);
        (s.id.clone(), ok)
    };
    if let (Some(id), true) = (link_id, ready)
        && state.borrow_mut().thumb.take(now(), true)
    {
        send_held_state(&state, &id, true);
    }
}

/// Whether something is not on the server yet: a save on its way or waiting, or one that failed.
/// The page's `beforeunload` guard asks the browser to confirm leaving while this is true (the
/// editor's own unsaved flag clears as soon as a save is handed over, before the server has it).
pub fn unsaved() -> bool {
    CURRENT.with(|c| {
        c.borrow().as_ref().is_some_and(|s| {
            let s = s.borrow();
            s.saves.unsaved() || s.left
        })
    })
}

/// What the title row says about saving.
#[derive(Clone, Default, PartialEq)]
pub enum Saved {
    #[default]
    Nothing,
    Saving,
    Done,
    /// The server can't be reached: kept, tried again by itself.
    Offline,
    Failed(String),
}

/// Bytes to put on the page, in the next frame ([`Link::place`]).
struct Arrived {
    /// [`State::cycle`] when they were asked for: a late answer is not shown over something newer.
    cycle: u64,
    name: String,
    bytes: Vec<u8>,
    what: What,
}

enum What {
    /// The file as it is now.
    File { version: String, folder: String, last: Option<LastSave> },
    /// An earlier version, from version history.
    Version,
    /// This person's own unsaved content, back on its own version.
    Kept(Save),
    /// Unsent changes of an earlier visit, after Send.
    Unsent(Unsent),
}

#[derive(Default)]
struct State {
    /// File › New (card 293 S8): the folders and files the popup's Save in / name check use, the
    /// tab opened on Create, and the server's answer waiting for the popup.
    new_listing: Option<(Vec<String>, Vec<(String, String)>)>,
    /// The answer to the request with this token.
    new_result: Option<(String, Result<(String, String, bool), String>)>,
    /// The Word templates in that listing (id, folder, name), once the popup now open has it.
    own_templates: Option<Vec<(String, String, String)>>,
    /// The server's id for the file; `None` until a new document's first save.
    id: Option<String>,
    /// The folder a new document goes into (and the home screen returns to).
    folder: String,
    /// The file's version on disk, as the server last told us.
    version: String,
    /// The file's name on the server.
    name: String,
    /// Card 340 slice 2c: the name of the `.doc`/`.rtf` this window opened. While set, Save never
    /// writes to that file: it creates `Name.docx` beside it (`name` is already that), and the
    /// first reply clears this.
    import_from: Option<String>,
    /// Card 340 S2d: the folder picked with the folder icon before that first save (`None`: the
    /// server puts it beside the original, or in the person's own folder when they can't add
    /// files there).
    first_folder: Option<String>,
    /// The save on its way, the newest waiting one, one that failed, and copies still to make.
    saves: Saves,
    /// The file as this page knows it, and somebody's comments that wait for a pause in typing.
    joins: Joins,
    /// When this person last did something with the page (seconds).
    last_work: f64,
    /// What this page keeps in the browser while the server can't be reached, and what it found there.
    kept: Kept,
    /// Send was pressed: they go once nothing else is unsaved ([`send_step`]).
    unsent_send: bool,
    saved: Saved,
    /// When the file was last saved and by whom, and why a save was not taken.
    facts: Facts,
    /// Messages for the status line.
    news: Vec<String>,
    /// The newest message, shown in the title row for a while (StarDocs has no status bar).
    notice: Option<(String, f64)>,
    /// When the document was first seen changed since the last save (ms), for [`Link::tick`].
    dirty_since: Option<f64>,
    /// The next save also downloads (File › Download › Word).
    download_next: bool,
    /// The signed-in person's name from the server, until the page signs comments with it.
    author: Option<String>,
    /// Who is signed in, for the avatar button: (name, username, colour).
    me: Option<(String, String, String)>,
    /// The server said that it has no accounts (sign-in switched off).
    no_accounts: bool,
    /// When the next preview picture is due (after a save), and when the last one was sent (ms).
    thumb: starbase_design::thumb::ThumbPlan,
    /// The pictures drawn for the saved version (light, dark), kept so leaving the page can send
    /// them without a frame (card 266).
    thumb_hold: Option<(String, Vec<u8>, Vec<u8>)>,
    /// Someone who may change this document opened it: whether both its pictures are of this version is
    /// asked once.
    thumb_check: bool,
    /// The signed-in person may only view this document: nothing is saved, and the editor is put
    /// in read-only mode once (`view_applied`).
    view_only: bool,
    /// Inside a shared drive, why this document is read-only ("You are a Viewer in Team").
    view_reason: Option<String>,
    view_applied: bool,
    /// Card 177 B4: the folder this document is in is being moved: read-only until it ends.
    moving: bool,
    moving_applied: bool,
    /// Card 303: the role is asked again every 10 s while the tab is shown, and at once when a
    /// save is refused, so a demotion or removal turns the open document read-only.
    watch: starbase_design::role_watch::RoleWatch,
    /// Typing on screen the server never kept (the role changed first): said until the page is left.
    lost: Option<String>,
    /// The signed-in person may comment on this document but not change it (a commenter): the
    /// editor is kept in WordCraft's Commenting state (`view.commenting`, fork change StarDocs
    /// 0010), and the server keeps a save only if its text is unchanged.
    comment_only: bool,
    /// How the page was opened: every save says it (card 495). It does not follow `comment_only`.
    mode: Mode,
    /// A commenter's comment ids the server gave other ids (ours → the server's, comment_ids.rs),
    /// sent with every save; emptied when the document is read again.
    alias: std::collections::BTreeMap<u32, u32>,
    /// They can't be kept: [`Link::reopen_when_free`].
    reopen: bool,
    /// Counts the times the document was (or is being) read again: a save reply whose comment ids
    /// are for an earlier one is not taken.
    generation: u64,
    /// Move to bin (card 679), and how often what was typed went into a copy beside the file.
    to_bin: to_bin::ToBin,
    copies: u32,
    /// What waits for the save on its way: it is made from the server's file.
    after_save: crate::template::AfterSave<web_sys::Window>,
    /// Nothing on screen has to be saved, as of the last frame or the save made since.
    clean: bool,
    /// What is on the page; `cycle` counts its changes. `held`: it was not the file in the last
    /// frame, so Viewing is on.
    page: Page,
    cycle: u64,
    held: bool,
    /// Card 458: which of the engine's documents is the file's. `left`: another one stood in front
    /// of typing that is not saved yet (asked about on leaving).
    own: Own,
    left: bool,
    /// The older version picked is on the page (not while it is read, nor when it did not open).
    version_shown: bool,
    /// The file is being read; after a failed read it is read again at `read_next` (ms).
    reading: bool,
    read_next: f64,
    /// A Restore was asked for (`restoring`); the server put the older version back, so the file is
    /// read again (`restored`).
    restoring: bool,
    restored: bool,
    arrived: Vec<Arrived>,
    /// Comments came in ([`Link::take_came`]): the ones there were before.
    came: Option<std::collections::BTreeSet<u32>>,
    /// Being opened, while a question (its password) is asked over the document with this id.
    placing: Option<(Arrived, u64)>,
    /// Why the file could not be opened ([`Page::NotOpened`]).
    not_opened: Option<String>,
    /// The page that says so (card 647), and what this browser kept of the document, read once.
    absent: Absent,
    left_here: Option<Vec<Unsent>>,
    /// The server's version history reply, for the panel ([`Link::take_history`]).
    history: Option<(Result<crate::versions::Listing, String>, bool)>,
    /// A Restore was not done: "Restored … Undo" goes from the page ([`Link::take_not_restored`]).
    not_restored: bool,
}

#[derive(Clone)]
pub struct Link {
    state: Rc<RefCell<State>>,
    ctx: egui::Context,
}

impl Link {
    /// What the title row says once saved.
    pub const SAVED: &str = "Saved to Starbase";

    /// What the title row says once saved (as the desktop's link, which also has local files).
    pub fn saved_text(&self) -> String {
        Self::SAVED.to_string()
    }

    /// Documents on the server can be shared (the desktop's local files can't).
    pub fn can_share(&self) -> bool {
        true
    }

    /// The link for this page, or `None` when it wasn't opened from the home screen (no `?file=`
    /// and no `?new=`): then StarDocs is the plain app with downloads.
    pub fn detect(ctx: egui::Context) -> Option<Self> {
        let id = query_param("file").filter(|s| !s.is_empty());
        if id.is_none() && query_param("new").is_none() {
            return None;
        }
        // An old `?new=1[&folder=F]` link or bookmark: Drive's New popup for a document.
        let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
        if id.is_none()
            && let Some(q) = starbase_design::ui::editor_new::old_new_redirect(&search, "doc")
        {
            if let Some(w) = web_sys::window() {
                let _ = w.location().replace(&format!("../{q}"));
            }
            return None;
        }
        let folder = query_param("folder").unwrap_or_default();
        // Until the file is on the page there is nothing to edit or save.
        let page = if id.is_some() { Page::Returning { restored: false } } else { Page::Live };
        let state = Rc::new(RefCell::new(State { absent: Absent::new(id.is_some()), id, folder, page, ..Default::default() }));
        CURRENT.with(|c| *c.borrow_mut() = Some(state.clone()));
        let link = Self { state, ctx };
        link.ask_who();
        link.watch_store();
        link.watch_hidden();
        Some(link)
    }

    /// Asks the server who is signed in, so comments and tracked changes carry their name.
    fn ask_who(&self) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let ask = || async {
                let (_, _, body) = fetch("GET", &api("api/info"), None, None).await.ok().filter(|r| r.0 == 200)?;
                serde_json::from_slice(&body).ok().filter(tells_who)
            };
            let v: serde_json::Value = starbase_design::reconnect::until_answered(ask).await;
            link.state.borrow_mut().no_accounts = v["auth"] == false;
            if let Some(me) = crate::who::from_info(&v) {
                let mut s = link.state.borrow_mut();
                s.author = Some(me.author);
                s.me = Some((me.name, me.username, me.colour));
            }
            link.ctx.request_repaint();
        });
    }

    /// Asks the server what the signed-in person may do with this document (its sharing reply's
    /// `you`: owner, edit or view).
    fn ask_role(&self, id: &str) {
        let link = self.clone();
        let url = api(&format!("api/files/{id}/sharing"));
        link.state.borrow_mut().watch.begin();
        wasm_bindgen_futures::spawn_local(async move {
            let got = fetch("GET", &url, None, None).await;
            // Card 424: somebody else is signed in on this browser now. What they may do with the
            // document is not this page's: a failed ask, asked again.
            let got = got.and_then(|r| match () {
                () if starbase_design::page_person::answered_other(&r.1) => Err("answered to somebody else".into()),
                () if !tells_role(r.0, &r.2) => Err(FOREIGN.into()),
                () => Ok(r),
            });
            let ok = matches!(got, Ok((200 | 403 | 404, ..)));
            if ok {
                let mut s = link.state.borrow_mut();
                let there = matches!(got, Ok((200, ..))) || s.page == Page::NotOpened;
                let could_change = !s.view_only;
                s.facts.asked(there, could_change);
            }
            let first = link.state.borrow_mut().watch.answered(now(), ok);
            // Card 303: taken away from this document while it is open: read-only, and said so.
            if let Ok((code @ (403 | 404), _, body)) = &got
                && !link.view_only()
            {
                link.state.borrow_mut().view_only = true;
                link.fail(&format!("You can't open this document any more ({})", reason(*code, body)));
                link.ctx.request_repaint();
            }
            if let Ok((200, _, body)) = got {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                // A missing role word keeps the document editable (the server checks saves).
                link.state.borrow_mut().moving = v["moving"].as_bool().unwrap_or(false);
                // An unknown role word is a viewer, never more (card 303 8c).
                let role = starbase_design::drive_reason::role_of(&v);
                match role {
                    // Already read-only: a repeat ask changes nothing (and asks for no drive names).
                    starbase_design::Role::Viewer if link.view_only() => {}
                    starbase_design::Role::Viewer => {
                        link.state.borrow_mut().view_only = true;
                        // In a shared drive, say which one (a failed read keeps plain "View only").
                        if starbase_design::drive_reason::drive_id(&v).is_some() {
                            let drives = match fetch("GET", &api("api/drives"), None, None).await {
                                Ok((200, _, b)) => serde_json::from_slice::<serde_json::Value>(&b).ok(),
                                _ => None,
                            };
                            let text = starbase_design::drive_reason::reason(&v, drives.as_ref());
                            link.state.borrow_mut().view_reason = starbase_design::drive_reason::why_line(&text);
                            link.ctx.request_repaint();
                        }
                    }
                    starbase_design::Role::Commenter => link.state.borrow_mut().comment_only = true,
                    _ => {
                        let mut s = link.state.borrow_mut();
                        s.mode = s.mode.seen(false, true);
                    }
                }
                if !role.can_edit() || !first {
                    link.ctx.request_repaint();
                    return;
                }
            }
            if !first {
                return;
            }
            // Its pictures in Drive are looked at once it is quiet ([`Link::check_pictures`]).
            {
                let mut s = link.state.borrow_mut();
                s.thumb_check = true;
                s.thumb.busy(now());
            }
            link.ctx.request_repaint();
        });
    }

    /// Why this document is read-only, when it is in a shared drive.
    pub fn view_reason(&self) -> Option<String> {
        self.state.borrow().view_reason.clone()
    }

    /// Whether the signed-in person may only view this document.
    pub fn view_only(&self) -> bool {
        self.state.borrow().view_only
    }

    /// Card 177 B4: the document's folder is being moved (the band shows, nothing can change).
    pub fn moving(&self) -> bool {
        self.state.borrow().moving
    }

    /// Whether the signed-in person may only comment on this document.
    pub fn comment_only(&self) -> bool {
        self.state.borrow().comment_only
    }

    /// File › Make a copy: once what is on screen is saved, the server copies the file ("Copy of
    /// <name>", beside it, or in your own folder when you can't add files to its folder) and
    /// the copy opens in a new tab.
    pub fn make_copy(&self, app: &mut WordApp) {
        self.state.borrow_mut().after_save.copy();
        self.save_first(app);
    }

    /// Saves what is on screen, for what is made of the file on the server.
    fn save_first(&self, app: &mut WordApp) {
        let busy = self.state.borrow().saves.busy();
        if crate::template::save_at_click(app.session.dirty, self.id().is_some(), busy) && !self.view_only() && !self.previewing() {
            self.state.borrow_mut().dirty_since = None;
            crate::shell::run(app, "file.save", serde_json::json!({}));
        }
        self.state.borrow_mut().clean = !app.session.dirty;
        self.ctx.request_repaint();
    }

    /// What waits for the document's save, once it is there (see [`crate::template::AfterSave`]).
    fn after_save(&self, clean: bool) {
        let on_server = self.id().is_some();
        loop {
            let next = {
                let mut s = self.state.borrow_mut();
                let now = crate::template::Now {
                    busy: s.saves.busy(),
                    failing: s.saves.kept().is_some(),
                    on_server,
                    clean: clean || s.view_only || s.page != Page::Live,
                };
                s.after_save.next(now)
            };
            match next {
                None => return,
                Some((Want::Copy, true)) => self.copy_file(),
                Some((Want::Copy, false)) => self.news("Couldn't make a copy: the document isn't saved yet".to_string()),
                Some((Want::Make(ask, tab), true)) => self.send_new(crate::template::of_open_file(ask, &self.id().unwrap_or_default()), tab),
                Some((Want::Make(ask, tab), false)) => {
                    if let Some(t) = tab {
                        let _ = t.close();
                    }
                    let words = crate::template::not_saved(ask.as_template).to_string();
                    self.state.borrow_mut().new_result = Some((ask.token, Err(words)));
                    self.ctx.request_repaint();
                }
            }
        }
    }

    /// The server's copy of the file, in a new tab.
    fn copy_file(&self) {
        let Some(id) = self.id() else { return };
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match fetch("POST", &api(&format!("api/files/{id}/copy")), None, None).await {
                // A large file's copy is still being made: the answer names the job, not the file.
                Ok((200 | 201, _, body)) if !names(&body, &["id"]) && !names(&body, &["job"]) => link.news(format!("No copy made: {FOREIGN}.")),
                Ok((200 | 201, _, body)) => {
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    link.news(format!("Made \"{}\"", v["name"].as_str().unwrap_or("a copy")));
                    if let (Some(new), Some(w)) = (v["id"].as_str(), web_sys::window()) {
                        let _ = w.open_with_url_and_target(&format!("?file={}", enc(new)), "_blank");
                    }
                }
                Ok((code, _, body)) => link.news(format!("Couldn't make a copy ({})", reason(code, &body))),
                Err(e) => link.news(format!("Couldn't reach the server: {e}")),
            }
            link.ctx.request_repaint();
        });
    }

    /// The signed-in person (name, username, colour), once the server has said.
    pub fn me(&self) -> Option<(String, String, String)> {
        self.state.borrow().me.clone()
    }

    /// The plain app (no `?file=`/`?new=`) on a Starbase server: who is signed in, so a comment is
    /// still signed with the account, not "WordCraft User". `None` in the cell until known.
    pub fn ask_who_plain(ctx: egui::Context) -> Rc<RefCell<Option<String>>> {
        let cell = Rc::new(RefCell::new(None));
        let out = cell.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok((200, _, body)) = fetch("GET", &api("api/info"), None, None).await {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                if let Some(me) = crate::who::from_info(&v) {
                    *out.borrow_mut() = Some(me.author);
                    ctx.request_repaint();
                }
            }
        });
        cell
    }

    /// The signed-in person's name, once, when the server has said it (see [`Self::ask_who`]).
    pub fn take_author(&self) -> Option<String> {
        self.state.borrow_mut().author.take()
    }

    /// A colleague's comments were just put into the document: the numbers of those it had before, once.
    pub fn take_came(&self) -> Option<std::collections::BTreeSet<u32>> {
        self.state.borrow_mut().came.take()
    }

    /// Saves go to the server; exports still download (`download` is the browser's).
    pub fn connect(&self, services: &mut Services) {
        // WordCraft takes its web save path only while `download` is set; `host_save` then gets
        // every file, and exports are handed back to the browser download here.
        let browser: Option<DownloadFn> = services.download.take();
        let link = self.clone();
        // Every download goes through here: what is on the page, never a blank one under the file's name.
        let download = Rc::new(move |name: &str, bytes: &[u8]| match (link.no_download(), &browser) {
            (Some(why), _) => {
                link.news(why.to_string());
                Err(why.to_string())
            }
            (None, Some(d)) => d(name, bytes),
            (None, None) => Err("downloads are unavailable".into()),
        });
        let keep = download.clone();
        services.download = Some(Box::new(move |name: &str, bytes: &[u8]| keep(name, bytes)));
        services.async_saves = None;
        // The engine's own Open would put the picked document beside this one: Open is Drive's.
        if let Some(pick) = services.open_async.take() {
            let link = self.clone();
            services.open_async = Some(Box::new(move |purpose: &str| if purpose == "document" { link.home() } else { pick(purpose) }));
        }
        let link = self.clone();
        services.host_save = Some(Box::new(move |name: &str, bytes: &[u8], save_as: bool| {
            // Card 540: nor another format than the open file's.
            if let Some(why) = own_format::refused(&link.name(), name, bytes, save_as) {
                link.news(why.clone());
                link.ctx.request_repaint();
                return Err(why);
            }
            if !own_format::is_document(name) {
                return download(name, bytes);
            }
            // Card 458: another document is never saved into this file, whoever asks (Ctrl+S goes
            // straight from the engine to here).
            if !link.state.borrow().own.may_save() {
                return Err(NOT_THIS_FILE.into());
            }
            let asked = std::mem::take(&mut link.state.borrow_mut().download_next);
            if asked {
                let shown = link.state.borrow().name.clone();
                let _ = download(if shown.is_empty() { name } else { &shown }, bytes);
            }
            // An earlier version on show (version history) is never saved over the document.
            if !link.previewing() {
                link.save(name, bytes.to_vec(), now());
            }
            Ok(())
        }));
    }

    /// The page put document `id` there itself: it is the file's.
    pub fn owns(&self, id: u64) {
        self.state.borrow_mut().own.placed(id);
    }

    /// Card 458: the document on the page is the file's own, before anything is saved and after every
    /// frame. While a password is asked, [`Self::come_back`] places the document it opens.
    pub fn keep_own(&self, app: &mut WordApp) {
        let (mut own, asking) = {
            let s = self.state.borrow();
            (s.own, s.placing.is_some())
        };
        // The engine is not run while `state` is borrowed: it calls back into this link.
        let turn = if asking { own.look(Some(app.session.document_id()), |id| app.session.is_open(id)) } else { opening::keep(app, &mut own) };
        {
            let mut s = self.state.borrow_mut();
            s.own = own;
            s.left = !asking && matches!(turn, Turn::Back(_)) && app.session.dirty && s.page == Page::Live && !s.view_only;
        }
        if asking {
            return;
        }
        if turn == Turn::Ours {
            return;
        }
        if turn == Turn::Gone {
            // Not said when nothing is read again: the page was blank, or the file never opened.
            let (page, again) = {
                let s = self.state.borrow();
                (s.page, s.id.is_some() || s.saves.unsaved())
            };
            match page {
                Page::Live if again => self.set_page(Page::Returning { restored: false }),
                Page::Older { .. } => self.set_page(page.back()),
                _ => return,
            }
        }
        self.news(if turn == Turn::Gone { READ_AGAIN } else { NO_MERGE }.into());
        self.ctx.request_repaint();
    }

    /// Reads the document from the server; it goes on the page in the next frame.
    pub fn open(&self) {
        let (id, cycle) = {
            let mut s = self.state.borrow_mut();
            let Some(id) = s.id.clone() else { return };
            s.reading = true;
            (id, s.cycle)
        };
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match read_answer(fetch("GET", &api(&format!("api/files/{id}")), None, None).await, |h| header(h, "X-File-Name").is_some()) {
                Ok((200, headers, bytes)) => {
                    let name = header(&headers, "X-File-Name")
                        .map(|n| serde_json::from_str::<String>(&n).unwrap_or(n))
                        .unwrap_or_else(|| "Document.docx".into());
                    let folder = header(&headers, "X-Folder").map(|n| serde_json::from_str::<String>(&n).unwrap_or(n)).unwrap_or_default();
                    let version = header(&headers, "ETag").unwrap_or_default();
                    let last = LastSave::from_header(header(&headers, starbase_design::saved::HEADER).as_deref());
                    let mut s = link.state.borrow_mut();
                    s.absent.came();
                    s.arrived.push(Arrived { cycle, name, bytes, what: What::File { version, folder, last } });
                }
                Ok((401, ..)) => link.signed_out(cycle),
                // Card 424: not this page's person was refused, but somebody else signed in meanwhile.
                Ok((403 | 404, headers, _)) if starbase_design::page_person::answered_other(&headers) => {
                    link.absent(cycle, Why::SomebodyElse);
                    link.not_read(cycle, SOMEBODY_ELSE.trim_end_matches('.'));
                }
                // Gone, or taken away: nothing to edit.
                Ok((code @ (403 | 404), _, body)) => {
                    link.state.borrow_mut().view_only = true;
                    let why = reason(code, &body);
                    link.absent(cycle, Why::refused(code, &why));
                    link.no_document(cycle, format!("Couldn't open the document ({why})"));
                }
                Ok((code, _, body)) => {
                    let why = reason(code, &body);
                    link.absent(cycle, Why::refused(code, &why));
                    link.not_read(cycle, &format!("Couldn't open the document ({why})"));
                }
                Err(e) => {
                    link.absent(cycle, Why::Away);
                    link.not_read(cycle, no_answer("Couldn't open the document", &e).trim_end_matches('.'));
                }
            }
            link.ctx.request_repaint();
        });
    }

    /// Why the document isn't there, for the page in its place. Not from a read of an earlier page.
    fn absent(&self, cycle: u64, why: Why) {
        let mut s = self.state.borrow_mut();
        if s.cycle == cycle {
            s.absent.failed(why);
            // The question about the role may have come back first: a file that never was on the page isn't
            // "gone" from it.
            if s.absent.never_opened() {
                s.facts.asked(true, false);
            }
        }
    }

    /// A page stands in the document's place ([`Self::stands_there`]).
    pub fn not_open(&self) -> bool {
        let s = self.state.borrow();
        s.absent.shown(s.page, s.placing.is_some()).is_some()
    }

    /// What stands in place of a document that isn't open: why, whether it is asked for again by itself,
    /// and what this browser kept of it.
    pub fn stands_there(&self) -> Option<(Why, bool, Vec<KeptHere>)> {
        let mut s = self.state.borrow_mut();
        let (why, again) = s.absent.shown(s.page, s.placing.is_some()).map(|(w, a)| (w.clone(), a))?;
        if s.left_here.is_none()
            && let Some(whose) = s.whose()
        {
            s.left_here = Some(Kept::all(&Browser, &whose));
        }
        // Somebody else sits here now: they are not shown the first person's words.
        let kept = if why == Why::SomebodyElse { &[][..] } else { s.left_here.as_deref().unwrap_or_default() };
        let t = now();
        let words = |u: &Unsent| KeptHere::Copy(starbase_design::save::kept_words(&u.name, u.at, t / 1000.0, offset_min(t)));
        let kept = kept.iter().map(words).collect();
        Some((why, again, kept))
    }

    /// "Try again" on that page: the document is read as at the start.
    pub fn read_again(&self) {
        {
            let mut s = self.state.borrow_mut();
            if s.page != Page::NotOpened || s.saves.unsaved() {
                return;
            }
            s.absent.came();
            s.view_only = false;
            s.view_applied = false;
            s.saved = Saved::Nothing;
        }
        self.set_page(Page::Returning { restored: false });
        self.ctx.request_repaint();
    }

    /// Copy `i` of [`Self::stands_there`]: its name and bytes. It stays in the browser.
    pub fn left_here(&self, i: usize) -> Option<(String, Vec<u8>)> {
        let s = self.state.borrow();
        s.left_here.as_ref()?.get(i).map(|u| (u.name.clone(), u.bytes.clone()))
    }

    /// The file could not be read: said, and read again soon.
    fn not_read(&self, cycle: u64, why: &str) {
        let mut s = self.state.borrow_mut();
        if s.cycle == cycle {
            s.reading = false;
            s.read_next = now() + REREAD_MS;
            s.news.push(format!("{why}. {TRYING}"));
        }
    }

    /// Signed out while the file was read: to the sign-in page and back. Not while something is
    /// unsaved, which leaving would lose: then it is said, and read again after signing in elsewhere.
    fn signed_out(&self, cycle: u64) {
        if self.state.borrow().saves.unsaved() {
            return self.not_read(cycle, "You're signed out: sign in on the home screen in another tab");
        }
        {
            let mut s = self.state.borrow_mut();
            s.reading = false;
            s.read_next = now() + REREAD_MS;
        }
        sign_in_and_return();
    }

    /// The file is not on the page and won't be: it stays blank, says why, and is never saved.
    fn no_document(&self, cycle: u64, why: String) {
        if self.state.borrow().cycle == cycle {
            self.set_page(Page::NotOpened);
            self.fail(&why);
            self.state.borrow_mut().not_opened = Some(why);
        }
    }

    fn set_page(&self, page: Page) {
        let mut s = self.state.borrow_mut();
        s.page = page;
        s.version_shown = false;
        s.cycle += 1;
        s.reading = false;
        s.read_next = 0.0;
        s.not_opened = None;
    }

    /// What is on the page, for the test hook.
    pub fn page_word(&self) -> &'static str {
        match self.state.borrow().page {
            Page::Live => "live",
            Page::Older { .. } => "older",
            Page::Returning { .. } => "returning",
            Page::NotOpened => "not opened",
        }
    }

    /// Opens what arrived in place of what is on the page (whose own changes were handed over, or
    /// are an older version's).
    fn place(&self, app: &mut WordApp, a: Arrived) {
        app.session.dirty = false;
        match opening::open(app, &a.name, &a.bytes) {
            Got::Asking(over) => self.state.borrow_mut().placing = Some((a, over)),
            got => self.placed(app, a, &got),
        }
    }

    /// `a` is on the page, or could not be opened.
    fn placed(&self, app: &mut WordApp, a: Arrived, got: &Got) {
        let failed = match got {
            Got::Failed(why) => Some(*why),
            _ => None,
        };
        if failed.is_none() {
            self.owns(app.session.document_id());
        }
        match (a.what, failed) {
            (What::File { version, folder, last }, failed) => {
                {
                    let mut s = self.state.borrow_mut();
                    s.joins.read(&version, a.bytes);
                    s.version = version;
                    s.folder = folder;
                    if s.saves.unsaved() {
                        s.facts.last = last;
                    } else {
                        s.facts.opened(last);
                    }
                    s.first_folder = None;
                    // A `.doc`/`.rtf` is read, never written back: its Save makes a .docx. One that
                    // did not open gets no such save: the page is about the file itself.
                    let copy = starbase_templates::kinds::docx_copy_name(&a.name).filter(|_| failed.is_none());
                    s.import_from = copy.as_ref().map(|_| a.name.clone());
                    s.name = copy.unwrap_or(a.name);
                    // The document as the server has it: its ids are the server's.
                    s.alias.clear();
                    s.reopen = false;
                    s.mode = Mode::Unknown;
                    s.generation += 1;
                    if matches!(s.saved, Saved::Failed(_)) && !s.saves.unsaved() {
                        s.saved = Saved::Nothing;
                    }
                    starbase_design::ui::message_bar::clear(&self.ctx, SAVE_BAR);
                }
                set_title(&self.name(), "Docs");
                match failed {
                    None => {
                        self.set_page(Page::Live);
                        self.state.borrow_mut().absent.opened();
                    }
                    Some(why) => {
                        self.absent(a.cycle, crate::saves::not_opened(why));
                        self.owns(opening::blank(app));
                        self.no_document(a.cycle, format!("Couldn't open the document ({why})"));
                    }
                }
                let id = self.state.borrow().id.clone();
                if let Some(id) = id {
                    self.ask_role(&id);
                }
            }
            (What::Version, None) => self.state.borrow_mut().version_shown = true,
            (What::Version, Some(why)) => self.news(format!("Couldn't show that version ({why})")),
            (What::Kept(save), None) => {
                self.set_page(Page::Live);
                self.state.borrow_mut().version = save.base;
            }
            // Not on the page, so it can't be edited on: it becomes a copy.
            (What::Kept(_), Some(_)) => self.state.borrow_mut().put_aside(false),
            (What::Unsent(u), None) => {
                {
                    let mut s = self.state.borrow_mut();
                    s.version = u.version;
                    if !u.comments_only {
                        s.mode = Mode::Edit;
                    }
                }
                self.state.borrow_mut().kept.on_page();
                self.save(&u.name, u.bytes, (u.at * 1000.0).min(now()));
            }
            (What::Unsent(_), Some(why)) => {
                self.state.borrow_mut().kept.give_back();
                self.news(format!("Couldn't open the document ({why})"));
            }
        }
        self.ctx.request_repaint();
    }

    /// Every frame: what arrived goes on the page, and the next step of the way to the file.
    fn come_back(&self, app: &mut WordApp) {
        let asked = self.state.borrow_mut().placing.take();
        if let Some((a, over)) = asked {
            match opening::settled(app, over) {
                Some(got) => self.placed(app, a, &got),
                None => {
                    self.state.borrow_mut().placing = Some((a, over));
                    return;
                }
            }
        }
        // Restored: typing not handed over yet is saved first (over its own version: a copy).
        if std::mem::take(&mut self.state.borrow_mut().restored) {
            if self.page() == Page::Live && app.session.dirty && !self.view_only() {
                crate::shell::run(app, "file.save", serde_json::json!({}));
            }
            self.set_page(Page::Returning { restored: true });
        }
        let arrived = std::mem::take(&mut self.state.borrow_mut().arrived);
        for a in arrived {
            // One question at a time; an answer to an earlier page is dropped.
            let s = self.state.borrow();
            let show = a.cycle == s.cycle && s.placing.is_none();
            drop(s);
            if show {
                self.place(app, a);
            }
        }
        let (step, cycle) = {
            let s = self.state.borrow();
            if s.placing.is_some() {
                return;
            }
            (next_step(s.page, s.saves.busy(), s.saves.kept().is_some()), s.cycle)
        };
        match step {
            Step::Nothing => return,
            Step::Wait => {}
            Step::PutAside => self.state.borrow_mut().put_aside(true),
            Step::ShowKept => {
                let kept = self.state.borrow().saves.kept().cloned();
                if let Some(save) = kept {
                    self.place(app, Arrived { cycle, name: self.name(), bytes: save.bytes.clone(), what: What::Kept(save) });
                }
            }
            Step::Read => {
                let start = {
                    let s = self.state.borrow();
                    !s.reading && now() >= s.read_next
                };
                if start {
                    self.open();
                }
            }
        }
        self.ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }

    /// The unsent changes take the page once nothing else is unsaved.
    fn send_when_free(&self, app: &mut WordApp) {
        let half = crate::shell::half_written(app);
        let (u, cycle) = {
            let mut s = self.state.borrow_mut();
            if !s.unsent_send {
                return;
            }
            if s.view_only {
                s.unsent_send = false;
                return;
            }
            if s.moving || s.placing.is_some() {
                return;
            }
            match send_step(s.page, app.session.dirty, half.is_some(), &s.saves) {
                SendStep::Wait => return,
                SendStep::HalfTyped => {
                    s.unsent_send = false;
                    s.news.push(half_typed(half.unwrap_or_default()));
                    return;
                }
                SendStep::OfferAgain => {
                    s.unsent_send = false;
                    s.news.push("Not sent: your newest changes aren't saved yet".into());
                    return;
                }
                SendStep::Now => {
                    s.unsent_send = false;
                    let u = s.kept.take(&Browser);
                    if u.is_none() {
                        s.news.push(GONE.into());
                    }
                    (u, s.cycle)
                }
            }
        };
        if let Some(u) = u {
            self.place(app, Arrived { cycle, name: u.name.clone(), bytes: u.bytes.clone(), what: What::Unsent(u) });
        }
    }

    fn no_download(&self) -> Option<&'static str> {
        let s = self.state.borrow();
        no_download(s.page, s.version_shown)
    }

    fn page(&self) -> Page {
        self.state.borrow().page
    }

    /// A commenter's document is read again when their comment ids can't be kept: once all they wrote is
    /// saved and no reply is half typed. Until then saves go on with the ids there are.
    fn reopen_when_free(&self, app: &WordApp) {
        {
            let mut s = self.state.borrow_mut();
            let typing = app.session.dirty || crate::shell::half_written(app).is_some();
            if !s.reopen || !may_send_unsent(s.page, typing, s.saves.unsaved()) {
                return;
            }
            s.reopen = false;
            s.generation += 1;
        }
        self.set_page(Page::Returning { restored: false });
    }

    /// The home screen, at this document's folder.
    pub fn home(&self) {
        let folder = self.state.borrow().folder.clone();
        go_home(&folder);
    }

    /// File › New document (card 293 S8): the popup's place, (this document's folder, the signed-in
    /// person's own folder), and the folder listing it needs, fetched now.
    pub fn new_place(&self) -> Option<(String, String)> {
        let (folder, root) = {
            let s = self.state.borrow();
            (s.folder.clone(), s.me.as_ref().map(|m| m.1.clone()).unwrap_or_default())
        };
        self.state.borrow_mut().own_templates = None;
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok((200, _, body)) = fetch("GET", &api("api/files"), None, None).await {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                let s = |x: &serde_json::Value, k: &str| x[k].as_str().unwrap_or("").to_string();
                let folders = v["folders"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                let files = v["files"].as_array().into_iter().flatten().map(|f| (s(f, "folder"), s(f, "name"))).collect();
                let templates = v["files"].as_array().into_iter().flatten().map(|f| (s(f, "id"), s(f, "folder"), s(f, "name")));
                let templates = templates.filter(|(_, _, n)| crate::template::strip_words(n, false, false).is_some()).collect();
                let mut st = link.state.borrow_mut();
                st.new_listing = Some((folders, files));
                st.own_templates = Some(templates);
                drop(st);
                link.ctx.request_repaint();
            }
        });
        Some((folder, root))
    }

    /// The folder and file lists for the popup (empty until they arrive).
    pub fn new_listing(&self) -> (Vec<String>, Vec<(String, String)>) {
        self.state.borrow().new_listing.clone().unwrap_or_default()
    }

    /// The Word templates this person can see (id, folder, name), once listed for the popup now open.
    pub fn own_templates(&self) -> Option<Vec<(String, String, String)>> {
        self.state.borrow().own_templates.clone()
    }

    /// Create pressed: open the blank tab on the click itself (so the browser allows it), make the
    /// file on the server, then point that tab at it (see [`Self::take_new_result`]).
    /// A template, or a document from the open template, is made of this file: it is saved first (`from_page`: see
    /// [`crate::template::is_of_open_file`]).
    pub fn create_new(&self, app: &mut WordApp, ask: NewAsk, from_page: bool) {
        // The tab belongs to this request alone (a later Create can never take it over).
        let blank = || web_sys::window().and_then(|w| w.open_with_url_and_target("about:blank", "_blank").ok().flatten());
        let tab = if ask.as_template { None } else { blank() };
        if crate::template::is_of_open_file(&ask, from_page, self.id().as_deref()) {
            self.state.borrow_mut().after_save.make(ask, tab);
            self.save_first(app);
            // Already saved: now, for with the new tab in front there may be no next frame.
            self.after_save(!app.session.dirty);
        } else {
            self.send_new(ask, tab);
        }
    }

    /// The popup gave up or was closed: a request still waiting for the save is not sent. True when there was one.
    pub fn forget_make(&self) -> bool {
        let Some((_, tab)) = self.state.borrow_mut().after_save.forget_make() else { return false };
        if let Some(t) = tab {
            let _ = t.close();
        }
        true
    }

    fn send_new(&self, ask: NewAsk, tab: Option<web_sys::Window>) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            use starbase_design::ui::new_dialog::{OFFLINE, OFFLINE_SAVE};
            let made = new_file(fetch("POST", &api(&ask.query()), None, None).await, if ask.as_template { OFFLINE_SAVE } else { OFFLINE });
            let made = match (made, tab) {
                (Ok((id, name)), Some(t)) => {
                    let path = web_sys::window().and_then(|w| w.location().pathname().ok()).unwrap_or_default();
                    let _ = t.location().set_href(&format!("{path}?file={id}"));
                    Ok((id, name, true))
                }
                // The browser blocked the tab: the file is made all the same.
                (Ok((id, name)), None) => Ok((id, name, false)),
                (Err(e), t) => {
                    if let Some(t) = t {
                        let _ = t.close();
                    }
                    Err(e)
                }
            };
            link.state.borrow_mut().new_result = Some((ask.token, made));
            link.ctx.request_repaint();
        });
    }

    /// The server's answer to [`Self::create_new`], once: the request's token, and (id, name, a tab was opened) or the words.
    pub fn take_new_result(&self) -> Option<(String, Result<(String, String, bool), String>)> {
        self.state.borrow_mut().new_result.take()
    }

    /// The "Made … Open" bar's Open: the new file in a tab (a fresh click, so it is allowed).
    pub fn open_file_tab(&self, id: &str) {
        if let Some(w) = web_sys::window() {
            let path = w.location().pathname().unwrap_or_default();
            let _ = w.open_with_url_and_target(&format!("{path}?file={id}"), "_blank");
        }
    }

    /// The server's id for the file (`None` until a new document's first save).
    pub fn id(&self) -> Option<String> {
        // A `.doc`/`.rtf` is not this window's file until its first save makes the `.docx`: no
        // rename, bin, share or version action reaches the original (card 340 slice 2c).
        if self.state.borrow().import_from.is_some() {
            return None;
        }
        self.state.borrow().id.clone()
    }

    /// Card 310: the folder icon follows the open file (the shared driver sends its own calls on
    /// the web); a move the server made comes back here, so the next save is a PUT to the same id
    /// with the new version, never a copy.
    pub fn place_sync(&self, _ctx: &egui::Context, app: &str) {
        use starbase_design::ui::place_move as pm;
        let (file, me, importing) = {
            let s = self.state.borrow();
            let me = s.me.as_ref().map(|m| m.1.clone()).unwrap_or_default();
            let folder = if s.import_from.is_some() { s.first_folder.clone().unwrap_or_else(|| s.folder.clone()) } else { s.folder.clone() };
            (s.id.clone().map(|id| (id, s.name.clone(), folder)), me, s.import_from.is_some())
        };
        // Card 340 S2d: before a `.doc`/`.rtf`'s first save, Move only picks where that save goes
        // (the original is never moved, and its name never comes back).
        if importing {
            if let Some((i, n, f)) = &file {
                // Someone who may only view makes no first save, so there is no folder to pick.
                pm::sync_first_save(app, &me, (i, n, f), !self.view_only());
            }
            return;
        }
        pm::sync(app, &me, file.as_ref().map(|(i, n, f)| (i.as_str(), n.as_str(), f.as_str())));
        if let Some(m) = pm::take_moved() {
            let mut s = self.state.borrow_mut();
            s.folder = m.folder;
            if !m.name.is_empty() {
                s.name = m.name;
            }
            if let Some(v) = m.version.filter(|v| !v.is_empty()) {
                s.version = v;
            }
        }
    }

    /// Before a `.doc`/`.rtf`'s first save, with none on its way: its folder can be picked.
    pub fn first_pick_open(&self) -> bool {
        let s = self.state.borrow();
        s.import_from.is_some() && !s.view_only && !s.saves.busy()
    }

    /// The folder just picked for that first save (read in the frame it is picked, so no save goes
    /// out without it). A save the server refused goes again at once, to the new folder.
    pub fn take_first_pick(&self) {
        if !self.first_pick_open() {
            return;
        }
        let Some(m) = starbase_design::ui::place_move::take_moved() else { return };
        let again = {
            let mut s = self.state.borrow_mut();
            s.first_folder = Some(m.folder);
            s.saves.due(f64::INFINITY, false)
        };
        if let Some(bytes) = again {
            self.run(bytes);
        }
    }

    /// The document has been read from the server. Before that (or when it couldn't be) the page
    /// doesn't know what it has open, perhaps a `.doc`/`.rtf`, so nothing may act on the file.
    fn was_read(&self) -> bool {
        !self.state.borrow().version.is_empty()
    }

    /// Saves now, without waiting for the quiet moment (Share on a document not saved yet).
    pub fn save_now(&self, app: &mut WordApp) {
        let busy = {
            let mut s = self.state.borrow_mut();
            s.dirty_since = None;
            s.saves.busy()
        };
        if !busy {
            crate::shell::run(app, "file.save", serde_json::json!({}));
        }
    }

    /// The file's name on the server (empty before it is known).
    pub fn name(&self) -> String {
        self.state.borrow().name.clone()
    }

    /// A message from the last little while (about 20 s) for the title row.
    pub fn notice(&self) -> Option<String> {
        let s = self.state.borrow();
        if let Some(words) = s.lost.as_ref().or(s.not_opened.as_ref()) {
            return Some(words.clone());
        }
        s.notice.as_ref().filter(|(_, at)| now() - at < NOTICE_MS).map(|(m, _)| m.clone())
    }

    /// The offline bar's words, while the server can't be reached. `typing`: the page holds changes no
    /// save was made of yet.
    pub fn offline_words(&self, typing: bool) -> Option<String> {
        let mut s = self.state.borrow_mut();
        // The title row says that something else answers: "Offline" beside it would be a second reason.
        let reason_shown = s.facts.foreign() && !s.facts.gone && !s.view_only && matches!(s.saved, Saved::Failed(_) | Saved::Saving);
        let aside = s.saves.aside_made().is_some();
        let words = s.kept.bar(now(), typing, aside, offset_min(now()))?;
        self.ctx.request_repaint_after(std::time::Duration::from_secs(1));
        if reason_shown { starbase_design::save::beside_reason(&words) } else { Some(words) }
    }

    pub fn saved(&self) -> Saved {
        self.state.borrow().saved.clone()
    }

    /// When the file was last saved and by whom, and what stands in the way of saving.
    pub fn facts(&self) -> Facts {
        self.state.borrow().facts.clone()
    }

    /// Offline: what this browser keeps of what is not saved.
    pub fn keeping(&self, typing: bool) -> Option<Keeping> {
        let s = self.state.borrow();
        Some(s.kept.keeping(typing, s.saves.aside_made().is_some()))
    }

    /// A failed save is kept and can be sent now ([`Self::retry_save`]).
    pub fn can_retry(&self) -> bool {
        let s = self.state.borrow();
        s.saves.kept().is_some() && s.may_send()
    }

    /// For Sign out's question. `unsent`: something in the document may not be on the server.
    pub fn for_sign_out(&self, unsent: bool) -> ThisDocument {
        let s = self.state.borrow();
        let whose = s.whose();
        let sends = s.kept.stay_sends(whose.as_ref(), unsent, s.may_send());
        ThisDocument { name: s.name.clone(), keys: s.kept.keys(whose.as_ref()), sends, unsent, lost: s.lost.clone() }
    }

    /// They stay: what failed is sent now, and with `earlier` the copy that the bar offers after it, as with its own
    /// Send. What can't be sent says why again: its message may be closed.
    pub fn send_or_say_why(&self, earlier: bool) {
        if earlier {
            self.send_unsent();
        }
        if self.can_retry() {
            return self.retry_save();
        }
        if let Saved::Failed(why) = self.saved() {
            starbase_design::ui::message_bar::say_until_closed(&self.ctx, SAVE_BAR, &why);
        }
    }

    /// Retry beside "Can't save": the kept save is sent now.
    pub fn retry_save(&self) {
        let save = {
            let mut s = self.state.borrow_mut();
            let blocked = s.view_only || matches!(s.page, Page::Returning { .. });
            s.saves.due(f64::INFINITY, blocked)
        };
        if let Some(save) = save {
            self.run(save);
        }
    }

    /// File › Download › Word: save, and download what was saved.
    pub fn download_next(&self) {
        self.state.borrow_mut().download_next = true;
    }

    /// Every frame: news for the status line, and the save made by itself once the document has
    /// been left alone for a moment.
    pub fn tick(&self, app: &mut WordApp, ctx: &egui::Context) {
        self.keep_own(app);
        // Card 661: who else has it open, and to them whether somebody is typing here.
        let (no_accounts, unsaved) = {
            let s = self.state.borrow();
            let unsaved = !s.view_only && s.page == Page::Live && s.saves.editing(app.session.dirty);
            (s.no_accounts, unsaved)
        };
        starbase_design::here_line::tick(ctx, self.id().as_deref(), no_accounts, unsaved);
        // Card 366: a pasted table cut to 63 columns says so in the title row, like other news.
        if let Some(note) = crate::shell::take_paste_note(app) {
            self.news(note);
        }
        // Taken first: a `for` over `take(&mut self.state.borrow_mut().news)` keeps that borrow for
        // the whole loop, and the body's own borrow then panicked (froze the page on any message).
        let news = std::mem::take(&mut self.state.borrow_mut().news);
        for msg in news {
            let mut s = self.state.borrow_mut();
            // A failed save already says so in red beside the name; no second copy in amber.
            if s.saved != Saved::Failed(msg.clone()) {
                s.notice = Some((msg.clone(), now()));
            }
            drop(s);
            app.status(msg);
        }
        let t = now();
        app.session.random_comment_ids = true;
        self.join(app, ctx, t / 1000.0);
        self.reopen_when_free(app);
        self.come_back(app);
        let (again, aside) = {
            let mut s = self.state.borrow_mut();
            // A kept save waits for the way back to the file.
            let blocked = s.view_only || matches!(s.page, Page::Returning { .. });
            // The network is back: a kept save doesn't wait out its pause.
            let woken = ctx.clone();
            let back = s.facts.back_online(starbase_design::saved::times_back_online(move || woken.request_repaint()));
            let again = s.saves.due(if back { f64::INFINITY } else { t / 1000.0 }, blocked);
            let aside = s.saves.take_aside(t / 1000.0);
            if s.saves.retrying() {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            (again, aside)
        };
        if let Some(save) = again {
            self.run(save);
        }
        if let Some((bytes, restored)) = aside {
            self.copy_aside(bytes, restored);
        }
        self.look_for_unsent();
        self.send_when_free(app);
        let clean = !app.session.dirty;
        self.state.borrow_mut().clean = clean;
        self.after_save(clean);
        self.rename_import(app);
        {
            let mut s = self.state.borrow_mut();
            let edited = app.session.dirty || s.saves.unsaved();
            s.mode = s.mode.seen(s.comment_only, edited);
        }
        // A commenter: only comments can change (WordCraft refuses the rest), every frame in case
        // the document was opened again (opening ends it).
        if self.comment_only() && !app.session.view.commenting {
            crate::shell::run(app, "view.commenting", serde_json::json!({ "value": true }));
        }
        // The page is not the file (an earlier version, on the way back, or it did not open):
        // read-only, and nothing of it is saved. Once the file itself is back, editing is too.
        let (held, was_held) = {
            let mut s = self.state.borrow_mut();
            let was = s.held;
            s.held = s.page != Page::Live;
            (s.held, was)
        };
        if held {
            self.hold_page(app, ctx);
            return;
        }
        // Card 177 B4: the folder is being moved: read-only (typing refused) until it ends. Card
        // 303: the role is asked again every 10 s while the tab is shown (a move's end included).
        let (moving, moving_was, ask, wait) = {
            let mut s = self.state.borrow_mut();
            let was = s.moving_applied;
            s.moving_applied = s.moving;
            // Before a `.doc`/`.rtf`'s first save only the end of a move is asked for (opened during
            // one, it stayed read-only); a refused first save says the rest.
            let asks = s.import_from.is_none() || s.moving;
            let ask = s.id.clone().filter(|_| asks && s.watch.due(t, hidden()));
            (s.moving, was, ask, s.watch.wait(t).filter(|_| asks))
        };
        if let Some(id) = ask {
            self.ask_role(&id);
        }
        if let Some(ms) = wait {
            ctx.request_repaint_after(std::time::Duration::from_millis(ms as u64 + 50));
        }
        if moving {
            if !app.session.view.viewing {
                crate::shell::set_mode(app, crate::shell::Mode::Viewing);
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(10));
        } else if moving_was && !self.view_only() {
            crate::shell::set_mode(app, crate::shell::Mode::Editing);
        }
        if was_held && !self.view_only() {
            // A document that tracks its changes goes on tracking them.
            let tracking = app.session.doc.settings.track_changes;
            crate::shell::set_mode(app, if tracking { crate::shell::Mode::Suggesting } else { crate::shell::Mode::Editing });
        }
        let apply_view = {
            let mut s = self.state.borrow_mut();
            let apply = s.view_only && !s.view_applied;
            if apply {
                s.view_applied = true;
                // Card 303: the role changed with typing on screen the server never kept.
                if app.session.dirty || s.saves.unsaved() || matches!(s.saved, Saved::Failed(_)) {
                    s.lost = Some(starbase_design::role_watch::NOT_SAVED.to_string());
                }
            }
            s.view_only.then_some(apply)
        };
        if let Some(apply) = apply_view {
            // Also after a look at an earlier version, which came back as a new session.
            if apply || !app.session.view.viewing {
                // Viewing (WordCraft's session-only read-only state, fork change StarDocs
                // 0005): typing and formatting are refused, and nothing of it is saved in the
                // document, so a downloaded copy isn't protected.
                crate::shell::set_mode(app, crate::shell::Mode::Viewing);
            }
            // Nothing a viewer does is saved (the server would refuse it).
            app.session.dirty = false;
            self.state.borrow_mut().dirty_since = None;
            return;
        }
        self.maybe_thumb(app, ctx, t);
        let since = {
            let mut s = self.state.borrow_mut();
            if !app.session.dirty {
                s.dirty_since = None;
                return;
            }
            *s.dirty_since.get_or_insert(t)
        };
        if t - since >= QUIET_MS && !ctx.input(|i| i.pointer.any_down()) {
            self.state.borrow_mut().dirty_since = None;
            // An autosave is not a click on our toolbar: `shell::run` hands the keyboard to the
            // page afterwards, which took it from a comment being typed (the third letter).
            let want_focus = app.canvas.want_focus;
            crate::shell::run(app, "file.save", serde_json::json!({}));
            app.canvas.want_focus = want_focus;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// The comments somebody made meanwhile go into the document, at a pause in typing, and it is saved
    /// over the file that has them. The save that was refused has been on its way until now.
    fn join(&self, app: &mut WordApp, ctx: &egui::Context, t: f64) {
        let (turn, newer) = {
            let mut s = self.state.borrow_mut();
            let (worked, down) = ctx.input(|i| (i.events.iter().any(is_work), i.pointer.any_down()));
            if worked || down {
                s.last_work = t;
            }
            let hands = Hands { last_work: s.last_work, busy: down || !app.canvas.ime_preedit.is_empty() };
            let may = !(s.view_only || s.comment_only || s.restoring || s.restored || s.placing.is_some());
            let turn = s.joins.turn(s.page, may, hands, t);
            (turn, if matches!(turn, Join::GiveBack | Join::PutIn) { s.joins.take() } else { None })
        };
        if turn == Join::Wait {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        let Some(newer) = newer else { return };
        if turn == Join::GiveBack {
            let next = self.state.borrow_mut().saves.answered(newer.save, Answer::TryAgain(Reply::Changed), t);
            if let Some(next) = next {
                self.run(next);
            }
            return;
        }
        let replying = app.replies_typed();
        let before = app.session.doc.comments.keys().copied().collect();
        let taken = self.state.borrow_mut().joins.put_in(&mut app.session, &newer, &replying);
        match taken {
            Ok(taken) => {
                let name = self.name();
                // Not `file.save`: that would post a reply that is still being typed.
                let bytes = page_bytes(&mut app.session, &name);
                let next = {
                    let mut s = self.state.borrow_mut();
                    s.came = Some(before);
                    s.version = newer.version;
                    s.folder = newer.folder;
                    s.saves.answered(newer.save, joined(&bytes), t)
                };
                if let Some(next) = next {
                    self.run(next);
                }
                match bytes {
                    Ok(bytes) => self.save(&name, bytes, now()),
                    Err(why) => {
                        app.session.dirty = true;
                        self.fail(&format!("Not saved: {why}"));
                    }
                }
                if let Some(words) = words(&taken, &app.session.doc) {
                    self.news(words);
                }
            }
            Err(why) => {
                log::info!("not only comments: {why}");
                self.copy_refused(newer.save);
            }
        }
    }

    /// `save` was refused and has been on its way since: it becomes a "(conflicted copy)" now.
    fn copy_refused(&self, save: Save) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let answer = link.conflicted(&save).await;
            link.send_on(save, Some(answer)).await;
        });
    }

    fn watch_hidden(&self) {
        let link = self.clone();
        let changed = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            if hidden() {
                link.out_of_sight();
            }
        });
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            let _ = doc.add_event_listener_with_callback("visibilitychange", wasm_bindgen::JsCast::unchecked_ref(changed.as_ref()));
        }
        // It lives as long as the page.
        changed.forget();
    }

    /// The tab was hidden: no frame comes in which the newer file could go into the document, so a save
    /// whose words this browser couldn't keep doesn't wait for one.
    fn out_of_sight(&self) {
        let refused = self.state.borrow().joins.refused_save().cloned();
        if let Some(save) = refused.filter(|save| !self.waits(save))
            && self.state.borrow_mut().joins.take().is_some()
        {
            self.copy_refused(save);
        }
    }

    /// The page is not the file: it refuses typing, and nothing of it counts as a change.
    fn hold_page(&self, app: &mut WordApp, ctx: &egui::Context) {
        // Refused, so said: it would otherwise look like lost typing.
        let typed = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_))));
        let asking = self.state.borrow().placing.is_some();
        if typed && typed_too_early(self.page(), asking, starbase_design::typing::is_typing(ctx)) {
            self.news("This document isn't open yet, so nothing can be typed".into());
        }
        // Every frame, not only the first: what arrives is a new session (not viewing).
        if !app.session.view.viewing {
            crate::shell::set_mode(app, crate::shell::Mode::Viewing);
        }
        app.session.dirty = false;
        self.state.borrow_mut().dirty_since = None;
    }

    /// Draws the preview picture once everything is saved (from what is on screen, which then
    /// matches the version the server has; unsaved edits wait for their save) and sends it once
    /// it is due. A picture still waiting when the page is left goes at once ([`flush_thumb`]).
    fn maybe_thumb(&self, app: &WordApp, ctx: &egui::Context, t: f64) {
        if ctx.input(|i| i.pointer.any_down() || i.events.iter().any(is_work)) {
            self.state.borrow_mut().thumb.busy(t);
        }
        let (check, waits, quiet_in) = {
            let s = self.state.borrow();
            // A save's own pictures come first, without waiting: whoever leaves at once has them drawn.
            let saved = s.thumb.pending() && !s.thumb.waits_for_quiet();
            (s.thumb_check && !saved, s.thumb.waits_for_quiet(), s.thumb.quiet_in(t))
        };
        if check || waits {
            // Not while the document is still being read or its fonts are on their way: the picture
            // would show another font, and drawing it holds up the page for a moment.
            if quiet_in > 0.0 || !crate::bundled_fonts::settled() {
                ctx.request_repaint_after(std::time::Duration::from_millis(quiet_in.max(500.0) as u64));
                return;
            }
            if check {
                self.check_pictures();
            }
        }
        let (id, version) = {
            let s = self.state.borrow();
            if !s.thumb.pending() {
                return;
            }
            if s.saves.unsaved() || app.session.dirty {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
                return;
            }
            match &s.id {
                Some(id) if !s.version.is_empty() => (id.clone(), s.version.clone()),
                _ => return,
            }
        };
        if self.state.borrow().thumb_hold.as_ref().is_none_or(|h| h.0 != version) {
            let layout = app.session.export_layout();
            let Some(page) = layout.pages.first() else { return };
            let scale = f64::from(THUMB_W) / f64::from(page.w.max(1.0));
            // Two pictures: the light page, and the dark-mode page Drive shows in dark mode (dark paper,
            // light text, the document's own pictures in their real colours: card 258).
            let view = kurbo::Affine::scale(scale);
            let light = wordcraft_render::render_region(&app.session.doc, page, THUMB_W, THUMB_H, view, &Default::default()).to_png();
            // A page colour or picture of its own shows in both.
            let dark = if wordcraft_render::has_own_page(&app.session.doc) {
                light.clone()
            } else {
                let dark_opts = wordcraft_render::RenderOptions { dark: true, ..Default::default() };
                wordcraft_render::render_region(&app.session.doc, page, THUMB_W, THUMB_H, view, &dark_opts).to_png()
            };
            if light.is_empty() {
                return;
            }
            self.state.borrow_mut().thumb_hold = Some((version.clone(), light, dark));
        }
        if self.state.borrow_mut().thumb.take(t, false) {
            send_held_state(&self.state, &id, false);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// Asks the server whether it has both pictures of this version; if not, they are drawn and sent. That
    /// writes only to the previews: the file, its version and its date stay as they are.
    fn check_pictures(&self) {
        let (id, version) = {
            let mut s = self.state.borrow_mut();
            match &s.id {
                Some(id) if !s.version.is_empty() => {
                    let of = (id.clone(), s.version.clone());
                    s.thumb_check = false;
                    of
                }
                _ => return,
            }
        };
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            for (look, dark) in [("", false), ("?dark=1", true)] {
                let url = api(&format!("api/files/{id}/thumb{look}"));
                let tag = starbase_design::thumb::etag(&version, dark);
                match fetch_with("GET", &url, None, [("If-None-Match", tag.as_str())], None).await {
                    Ok((304, ..)) => {}
                    // The picture itself: another version's, or the light one in the place of the dark one.
                    Ok((200 | 404, ..)) => {
                        let mut s = link.state.borrow_mut();
                        if s.version == version {
                            s.thumb.repair(now());
                        }
                        drop(s);
                        link.ctx.request_repaint();
                        return;
                    }
                    _ => return,
                }
            }
        });
    }

    /// A `.doc`/`.rtf` just read: the engine names it after the file (an .rtf would be saved as
    /// RTF and downloaded), so its path becomes the `.docx` Save will write (card 340 slice 2c).
    fn rename_import(&self, app: &mut WordApp) {
        let (from, to) = {
            let s = self.state.borrow();
            match &s.import_from {
                Some(from) => (from.clone(), s.name.clone()),
                None => return,
            }
        };
        // The opened file's name, or an earlier first-save name (renamed in the title row, S2d).
        let opened = app.session.path.as_ref().and_then(|p| p.file_name()).is_some_and(|n| {
            let n = n.to_string_lossy();
            n != to && (n == from || n.to_ascii_lowercase().ends_with(".docx"))
        });
        if opened {
            app.session.path = Some(std::path::PathBuf::from(to));
        }
    }

    /// Renames the file on the server (the title row).
    pub fn rename(&self, stem: &str) {
        if !self.was_read() && self.state.borrow().id.is_some() {
            self.news("This document isn't open yet, so it can't be renamed".into());
            self.ctx.request_repaint();
            return;
        }
        // No first save is coming for someone who may only view.
        if self.state.borrow().import_from.is_some() && self.view_only() {
            self.news("You can view this document but not change it".into());
            self.ctx.request_repaint();
            return;
        }
        // Card 340 S2d: before a `.doc`/`.rtf`'s first save there is no file to rename (the
        // original is never touched): the typed name is the name that save makes.
        let first = {
            let mut s = self.state.borrow_mut();
            s.import_from.is_some().then(|| {
                s.name = starbase_templates::kinds::first_save_name(stem);
                s.name.clone()
            })
        };
        if let Some(name) = first {
            set_title(&name, "Docs");
            self.news(format!("Its first save will be called \u{201c}{name}\u{201d}; the original keeps its name"));
            self.ctx.request_repaint();
            return;
        }
        let Some(id) = self.id() else { return };
        let link = self.clone();
        let url = api(&format!("api/files/{id}/rename?name={}", enc(stem)));
        wasm_bindgen_futures::spawn_local(async move {
            match fetch("POST", &url, None, None).await {
                Ok((200, _, body)) => {
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    if let Some(name) = v.get("name").and_then(|n| n.as_str()) {
                        link.state.borrow_mut().name = name.to_string();
                        set_title(name, "Docs");
                    }
                }
                Ok((code, _, body)) => link.news(format!("Couldn't rename: {}", reason(code, &body))),
                Err(e) => link.news(format!("Couldn't rename: {e}")),
            }
            link.ctx.request_repaint();
        });
    }

    /// File › Move to bin: what was typed is saved first, then the document goes to the Bin and the page to Drive
    /// (its folder). The steps are to_bin.rs in the design crate; [`Self::bin_ui`] takes them every frame.
    pub fn move_to_bin(&self, app: &mut WordApp) {
        let why = if self.id().is_none() {
            "This document hasn't been saved yet".to_string()
        } else if !self.was_read() {
            "This document isn't open yet, so it can't be moved to the bin here".to_string()
        } else if let Some(what) = crate::shell::half_written(app) {
            to_bin::half_written(what)
        } else {
            if app.session.dirty {
                self.save_now(app);
            }
            let id = self.id().unwrap_or_default();
            let page = self.bin_page(app, &id);
            let s = self.state.borrow();
            let me = s.me.as_ref().map(|m| m.1.as_str());
            return s.to_bin.begin(&self.ctx, page, to_bin::FILE_LIMIT_S, &s.folder, me, &api("api/files"));
        };
        to_bin::say(&self.ctx, &why);
    }

    fn bin_page<'a>(&self, app: &WordApp, id: &'a str) -> to_bin::Page<'a> {
        let s = self.state.borrow();
        let saves = match s.saved {
            Saved::Offline => to_bin::Saves::Offline,
            Saved::Failed(_) => to_bin::Saves::Failed,
            // Typing in another document stood in front of this one, or a save is kept: neither goes by itself.
            _ if s.left || s.saves.kept().is_some() => to_bin::Saves::Failed,
            _ if app.session.dirty || s.saves.unsaved() => to_bin::Saves::Coming,
            _ => to_bin::Saves::Done,
        };
        to_bin::Page { id, saves, copies: s.copies, refused: 0 }
    }

    /// Every frame: the window over the page while Move to bin runs, and what comes of it. Whether it is open.
    pub fn bin_ui(&self, app: &WordApp, ctx: &egui::Context, draw: impl FnOnce(to_bin::Window) -> starbase_design::ui::Confirm) -> bool {
        let steps = self.state.borrow().to_bin.clone();
        let id = self.id().unwrap_or_default();
        let home = home_address(&self.state.borrow().folder);
        let say = {
            let ctx = ctx.clone();
            move |words: String| to_bin::say(&ctx, &words)
        };
        steps.frame(ctx, self.bin_page(app, &id), draw, (&api("api/files"), &home), say, || {});
        steps.running()
    }

    /// Documents on the server have a version history (the desktop's local files don't).
    pub fn has_history(&self) -> bool {
        true
    }

    /// Asks the server for the version history; the answer comes through [`Self::take_history`].
    /// `before`: after "Load more", the versions older than this one (the shared client's paging).
    pub fn load_history(&self, before: Option<String>) {
        let more = before.is_some();
        let Some(id) = self.id() else {
            self.state.borrow_mut().history = Some((Ok(crate::versions::Listing::default()), more));
            return;
        };
        let req = before.map_or(Req::Load, Req::More);
        let Some((_, url)) = vc::request(API, &id, &req) else { return };
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let r = match checked(fetch("GET", &api(&url), None, None).await, vc::needs(&req)) {
                Ok((200, _, body)) => Ok(crate::versions::Listing::parse_bytes(&body)),
                Ok((403, ..)) => Err("Only people who can edit this document can see its version history.".to_string()),
                Ok((code, _, body)) => Err(format!("Couldn't load the version history ({}).", reason(code, &body))),
                Err(e) => Err(no_answer("Couldn't load the version history", &e)),
            };
            link.state.borrow_mut().history = Some((r, more));
            link.ctx.request_repaint();
        });
    }

    /// Whether a Restore failed since this was last asked. The panel said it was done at the click.
    pub fn take_not_restored(&self) -> bool {
        std::mem::take(&mut self.state.borrow_mut().not_restored)
    }

    pub fn take_history(&self) -> Option<(Result<crate::versions::Listing, String>, bool)> {
        self.state.borrow_mut().history.take()
    }

    /// The page is not the file: nothing on it is edited or saved.
    pub fn previewing(&self) -> bool {
        self.page() != Page::Live
    }

    /// Shows an earlier version, read-only: nothing is saved while it is shown.
    pub fn show_version(&self, v: &str) {
        let Some(id) = self.id() else { return };
        let Some((_, url)) = vc::request(API, &id, &Req::Show(v.to_string())) else { return };
        // Another version picked meanwhile moves `cycle` on, so this answer is not shown over it.
        let older = self.page().look();
        self.set_page(older);
        let cycle = self.state.borrow().cycle;
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match fetch("GET", &api(&url), None, None).await {
                Ok((200, _, bytes)) => {
                    let name = link.name();
                    link.state.borrow_mut().arrived.push(Arrived { cycle, name, bytes, what: What::Version });
                }
                Ok((code, _, body)) => link.news(format!("Couldn't show that version ({})", reason(code, &body))),
                Err(e) => link.news(format!("Couldn't reach the server: {e}")),
            }
            link.ctx.request_repaint();
        });
    }

    /// Back from an earlier version to the document as it is now ([`Self::come_back`]).
    pub fn end_preview(&self) {
        let page = self.page();
        if matches!(page, Page::Older { .. }) {
            self.set_page(page.back());
            self.ctx.request_repaint();
        }
    }

    /// Puts version `v` back. The server keeps the document as it was as a version first, so the
    /// restore makes a new version and deletes nothing.
    pub fn restore_version(&self, v: &str) {
        let Some(id) = self.id() else { return };
        let req = Req::Restore(v.to_string());
        let Some((_, url)) = vc::request(API, &id, &req) else { return };
        self.state.borrow_mut().restoring = true;
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let answer = checked(fetch("POST", &api(&url), None, None).await, vc::needs(&req));
            {
                let mut s = link.state.borrow_mut();
                s.restoring = false;
                s.not_restored = !matches!(answer, Ok((200, ..)));
            }
            match answer {
                Ok((200, _, body)) => {
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    {
                        let State { id: now, folder, restored, .. } = &mut *link.state.borrow_mut();
                        // Unless the page has moved on to a copy, which this did not change.
                        if restored_place(&id, v["folder"].as_str(), now.as_deref(), folder) {
                            *restored = true;
                        }
                    }
                    link.load_history(None);
                }
                // The history is already closed: the document comes back as it is now.
                Ok((code, _, body)) => {
                    link.end_preview();
                    link.news(format!("Couldn't restore that version ({})", reason(code, &body)));
                }
                Err(e) => {
                    link.end_preview();
                    link.news(no_answer("Couldn't restore that version", &e));
                }
            }
            link.ctx.request_repaint();
        });
    }

    /// Makes a new document from version `v` ("Copy of <name>", beside this one, or in the
    /// person's own folder when they can't add files here) and opens it in a new tab.
    pub fn copy_version(&self, v: &str) {
        let Some(id) = self.id() else { return };
        let link = self.clone();
        let v = v.to_string();
        wasm_bindgen_futures::spawn_local(async move {
            let url = vc::request(API, &id, &Req::Copy(v)).map_or_else(|| format!("{API}/{id}"), |(_, url)| url);
            let bytes = match fetch("GET", &api(&url), None, None).await {
                Ok((200, h, bytes)) if is_a_file(header(&h, "X-File-Name").is_some(), &bytes) => bytes,
                Ok((200, ..)) => return link.news(format!("No copy made: {FOREIGN}.")),
                Ok((code, _, body)) => return link.news(format!("Couldn't copy that version ({})", reason(code, &body))),
                Err(e) => return link.news(format!("Couldn't reach the server: {e}")),
            };
            let (name, folder) = (link.name(), link.state.borrow().folder.clone());
            let copy = format!("Copy of {name}");
            match keep_copy(&folder, &copy, &bytes).await {
                Ok(Ok(made)) => {
                    link.news(format!("Made \"{}\"", made.name));
                    if let Some(w) = web_sys::window() {
                        let _ = w.open_with_url_and_target(&format!("?file={}", enc(&made.id)), "_blank");
                    }
                }
                Ok(Err(why)) => link.news(format!("Couldn't make a copy ({why})")),
                Err(e) => link.news(format!("Couldn't reach the server: {e}")),
            }
            link.ctx.request_repaint();
        });
    }

    /// Names version `v` (`current`: the document as it is now); an empty name removes it.
    pub fn name_version(&self, v: &str, name: &str) {
        let Some(id) = self.id() else { return };
        let link = self.clone();
        let Some((_, url)) = vc::request(API, &id, &Req::Name(v.to_string(), name.to_string())) else { return };
        let url = api(&url);
        wasm_bindgen_futures::spawn_local(async move {
            match fetch("POST", &url, None, None).await {
                Ok((200, ..)) => link.load_history(None),
                Ok((code, _, body)) => link.news(format!("Couldn't name the version ({})", reason(code, &body))),
                Err(e) => link.news(format!("Couldn't reach the server: {e}")),
            }
            link.ctx.request_repaint();
        });
    }

    /// Something to tell the person, in the title row.
    pub fn news(&self, msg: String) {
        self.state.borrow_mut().news.push(msg);
    }

    fn fail(&self, msg: &str) {
        let mut s = self.state.borrow_mut();
        s.saved = Saved::Failed(msg.to_string());
        s.news.push(msg.to_string());
    }

    /// Not saved, and trying again can't help: also said on the message bar, until its × or a save that works.
    fn say_not_saved(&self, msg: &str) {
        self.fail(msg);
        starbase_design::ui::message_bar::say_until_closed(&self.ctx, SAVE_BAR, msg);
    }

    /// `at_ms`: when `bytes` were made of what was typed.
    fn save(&self, name: &str, bytes: Vec<u8>, at_ms: f64) {
        if self.view_only() {
            self.news("You can view this document but not change it, so nothing is saved.".to_string());
            return;
        }
        let (first, unkept) = {
            let mut s = self.state.borrow_mut();
            if s.page != Page::Live {
                return;
            }
            s.saved = Saved::Saving;
            s.mode = s.mode.seen(s.comment_only, true);
            if s.name.is_empty() {
                s.name = name.to_string();
            }
            // A newer save replaces one that failed; one on its way makes it wait.
            let save = Save { bytes, base: s.version.clone(), made: s.kept.made(at_ms) };
            // The next try may hang, and behind a newer file it waits: kept before it is sent.
            // After a refusal the page says what is kept: also when that stops being so.
            let first = s.kept.keep_first();
            let unkept = (first || s.joins.waiting()) && !s.keep(&save) && s.kept.was_refused();
            (s.saves.queue(save), unkept)
        };
        if unkept {
            self.say_not_saved(&not_taken(false).0);
        }
        if let Some(save) = first {
            self.run(save);
        }
    }

    /// Sends `save` (the queue is busy), then whatever waited meanwhile.
    fn run(&self, save: Save) {
        self.state.borrow_mut().saved = Saved::Saving;
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move { link.send_on(save, None).await });
    }

    /// `answer`: what became of `save`, when that is known already.
    async fn send_on(&self, save: Save, mut answer: Option<Answer>) {
        let mut next = Some(save);
        while let Some(save) = next.take() {
            let answer = match answer.take() {
                Some(answer) => answer,
                None => match self.send(&save).await {
                    Some(answer) => answer,
                    // On its way still: [`Self::join`] goes on with it.
                    None => return self.ctx.request_repaint(),
                },
            };
            let mut s = self.state.borrow_mut();
            next = s.saves.answered(save, answer, now() / 1000.0);
            // It may hang as well: kept before it is sent.
            if let Some(next) = next.as_ref().filter(|_| s.kept.keep_first()) {
                s.keep(next);
            }
        }
        self.settle();
    }

    /// "Saved" shows only once nothing is left to save.
    fn settle(&self) {
        let mut s = self.state.borrow_mut();
        if s.saved == Saved::Saving && !s.saves.unsaved() {
            s.saved = Saved::Done;
        }
        let clean = s.clean;
        drop(s);
        // The new document's tab is in front: this page gets no frames (and no typing) until it is looked at again.
        if web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden()) {
            self.after_save(clean);
        }
        self.ctx.request_repaint();
    }

    /// Another tab sent or discarded a copy: the question about it goes too.
    fn watch_store(&self) {
        let link = self.clone();
        let changed = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            let mut s = link.state.borrow_mut();
            if s.kept.changed(&Browser) && std::mem::take(&mut s.unsent_send) {
                s.news.push(GONE.into());
            }
            drop(s);
            link.ctx.request_repaint();
        });
        if let Some(w) = web_sys::window() {
            let _ = w.add_event_listener_with_callback("storage", wasm_bindgen::JsCast::unchecked_ref(changed.as_ref()));
        }
        // It lives as long as the page.
        changed.forget();
    }

    /// Unsaved content that can't go on the page again (older than a Restore) becomes a copy
    /// beside the file.
    fn copy_aside(&self, bytes: Vec<u8>, restored: bool) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let name = link.name();
            let made = match link.keep_copy(&name, &bytes).await {
                Ok(MadeCopy { words: copy, .. }) => {
                    link.news(if restored { restored_words(&name, &copy) } else { format!("Made {copy}") });
                    let made = link.state.borrow().saves.aside_made().unwrap_or_default();
                    link.kept_beside(made.turn);
                    true
                }
                Err(why) => {
                    link.fail(&format!("Not saved: a copy couldn't be made ({why}). {TRYING}"));
                    false
                }
            };
            link.state.borrow_mut().saves.aside_done(made, now() / 1000.0);
            link.settle();
        });
    }

    /// Makes "<name> (conflicted copy)" ([`keep_copy`]) where the file is now.
    async fn keep_copy(&self, name: &str, bytes: &[u8]) -> Result<MadeCopy, String> {
        let folder = self.state.borrow().folder.clone();
        let (stem, ext) = split_or(name, ".docx");
        keep_copy(&folder, &conflicted_copy(&stem, &ext), bytes).await?
    }

    /// A copy beside the file was made: an earlier "Not saved" no longer stands, and what this
    /// browser kept of the save of `turn` is not offered again (newer unsent changes are).
    fn kept_beside(&self, turn: u64) {
        let mut s = self.state.borrow_mut();
        if matches!(s.saved, Saved::Failed(_) | Saved::Offline) {
            s.saved = Saved::Saving;
        }
        s.kept.confirmed(&Browser, turn);
        s.copies += 1;
    }

    /// The file as it is now, which `save` was refused for. `None`: it goes into the document at a pause.
    async fn read_newer(&self, id: &str, save: &Save) -> Option<Answer> {
        let answer = fetch("GET", &api(&format!("{API}/{id}")), None, None).await;
        let why = match read_answer(answer, |h| header(h, "X-File-Name").is_some()) {
            Ok((200, headers, bytes)) => match version_of(header(&headers, "ETag"), starbase_design::page_person::other(&headers)) {
                Err(why) => why,
                Ok(version) if bytes == save.bytes => {
                    // It was stored, only the answer to it was lost.
                    let stored = self.took(serde_json::json!({ "version": version }).to_string().as_bytes(), save.made.turn);
                    self.state.borrow_mut().joins.stored(&stored, bytes);
                    return Some(Answer::Stored(stored));
                }
                Ok(version) => {
                    if !self.waits(save) {
                        return Some(self.conflicted(save).await);
                    }
                    let mut s = self.state.borrow_mut();
                    let folder =
                        header(&headers, "X-Folder").map(|n| serde_json::from_str::<String>(&n).unwrap_or(n)).unwrap_or_else(|| s.folder.clone());
                    s.joins.came(Newer { save: save.clone(), version, folder, bytes }, now() / 1000.0);
                    return None;
                }
            },
            Ok((401, ..)) => return Some(self.save_signed_out()),
            Ok((code, _, body)) => reason(code, &body),
            Err(e) => {
                self.state.borrow_mut().kept.answered(true);
                self.went_offline(save);
                return Some(Answer::TryAgain(Reply::Offline(e)));
            }
        };
        self.fail(&format!("Not saved ({why}). {TRYING}"));
        Some(Answer::TryAgain(Reply::Failed(why)))
    }

    /// Whether `save`, which was refused, may wait until the page can go on with it. The newest words are
    /// kept in this browser first: the page may be gone before that.
    fn waits(&self, save: &Save) -> bool {
        let mut s = self.state.borrow_mut();
        let newest = s.saves.waiting().cloned();
        let kept = s.keep(newest.as_ref().unwrap_or(save));
        may_wait(kept, hidden())
    }

    fn save_signed_out(&self) -> Answer {
        self.fail("Not saved: you're signed out. Sign in on the home screen in another tab. Trying again by itself; keep this tab open.");
        Answer::TryAgain(Reply::SignedOut)
    }

    /// `save` was refused because someone else changed the file, and not only by commenting: it is kept
    /// as a "(conflicted copy)".
    async fn conflicted(&self, save: &Save) -> Answer {
        let name = self.name();
        match self.keep_copy(&name, &save.bytes).await {
            Ok(MadeCopy { body, words: copy, .. }) => {
                let sent = self.state.borrow().kept.sending();
                let kept = format!("Someone else changed \"{name}\" while you were editing. Their version is untouched; yours is kept as {copy}");
                let how = {
                    let s = self.state.borrow();
                    copied(s.page, s.restoring || s.restored)
                };
                if how == Copied::Open {
                    let stored = self.took(&body, save.made.turn);
                    self.state.borrow_mut().joins.stored(&stored, save.bytes.clone());
                    self.news(if sent { sent_beside(&copy) } else { format!("{kept}, which is open now.") });
                    // An open version history was the other file's.
                    self.load_history(None);
                    return Answer::Stored(stored);
                }
                self.kept_beside(save.made.turn);
                let ours = how == Copied::Beside { restored: true };
                self.news(match (ours, sent) {
                    (true, _) => restored_words(&name, &copy),
                    (_, true) => sent_beside(&copy),
                    _ => format!("{kept}."),
                });
                Answer::Copied
            }
            Err(why) => {
                let why = format!("Not saved: the file changed elsewhere and a copy couldn't be made ({why})");
                self.fail(&format!("{why}. {TRYING}"));
                Answer::TryAgain(Reply::Failed(why))
            }
        }
    }

    /// One save, over the version it was made on: the file itself, a new file, or (changed
    /// elsewhere) a kept copy. `None`: not answered yet ([`Self::join`]).
    async fn send(&self, save: &Save) -> Option<Answer> {
        let (bytes, version) = (&save.bytes, &save.base);
        let (id, name, folder, generation, ids, importing, first_folder, mode) = {
            let s = self.state.borrow();
            // The comment ids the server gave ours, as they are now (a save that waited for the
            // last reply is sent with that reply's ids).
            let ids = if s.comment_only { crate::comment_ids::header(&s.alias) } else { String::new() };
            (s.id.clone(), s.name.clone(), s.folder.clone(), s.generation, ids, s.import_from.clone(), s.first_folder.clone(), s.mode)
        };
        let r = match &id {
            // A `.doc`/`.rtf` is never written over: the first save asks the server for a new
            // `.docx` from it (`POST files/<id>/docx`: one ending, a free name, beside it or in the
            // person's own folder, or the folder picked with the icon), and later saves go to that
            // file (card 340 S2d).
            Some(original) if importing.is_some() => {
                let url = api(&crate::save_answer::first_save_path(original, &name, first_folder.as_deref(), enc));
                fetch("POST", &url, None, Some(bytes)).await
            }
            // Saving over a server file must name the version it was opened at; without one the
            // server would (rightly) refuse, and a retry cannot help. Say so instead of dropping it.
            Some(_) if version.is_empty() => {
                self.fail("Not saved: this file's version is unknown, so saving could overwrite someone else's changes. Open it again from the home screen.");
                return Some(Answer::Refused);
            }
            Some(id) => {
                let ids = (!ids.is_empty()).then_some(("X-Comment-Ids", ids.as_str()));
                let extra = ids.into_iter().chain([("X-Docs-Mode", mode.word())]);
                fetch_with("PUT", &api(&format!("api/files/{id}")), Some(version), extra, Some(bytes)).await
            }
            None => self.create(&folder, &name, bytes).await,
        };
        use crate::save_answer::{Next, Who, next, renamed_meanwhile, restoring};
        let needs: &[&str] = if id.is_some() && importing.is_none() { &["version"] } else { &["id", "version"] };
        let (answer, body) = match ours(r.map(|(code, _, body)| (code, body)), needs) {
            Ok((code, body)) => (Ok(code), body),
            Err(e) => (Err(e), Vec::new()),
        };
        let said = said(&answer, &body);
        let step = {
            let mut s = self.state.borrow_mut();
            s.joins.heard(save, &answer);
            let who = Who { first_save: importing.is_some(), commenter: mode == Mode::Comment, restoring: restoring(s.restoring, s.restored) };
            let step = next(answer.clone(), &said, who);
            s.facts.answered(&answer, &step, &said, who.first_save);
            s.kept.answered(matches!(step, Next::Offline(_)));
            if step.says_place() {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                let State { id, folder, .. } = &mut *s;
                take_place(None, v["folder"].as_str(), id, folder);
            }
            step
        };
        let why = match step {
            Next::Saved => {
                let typed = importing.as_ref().and_then(|_| renamed_meanwhile(&name, &self.name()));
                let stored = self.took(&body, save.made.turn);
                if let Some(original) = importing {
                    use starbase_templates::kinds as k;
                    let shown = self.name();
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    let at = v["folder"].as_str().unwrap_or_default();
                    // Where the server put it (its reply says), not where it was asked to.
                    let note = if v["beside"] == true {
                        k::saved_beside_note(&shown, &original)
                    } else if first_folder.as_deref() == Some(at) {
                        k::saved_elsewhere_note(&shown, &original, &format!("\u{201c}{}\u{201d}", at.rsplit('/').next().unwrap_or(at)))
                    } else {
                        k::saved_elsewhere_note(&shown, &original, "your own folder, as you can't add files beside it")
                    };
                    self.news(note);
                    // Renamed while that save was on its way: the new file gets the typed name.
                    if let Some(stem) = typed {
                        self.rename(&stem);
                    }
                }
                // A commenter's new comments got other ids on the server (commenting.rs): kept
                // and sent with later saves. Only when they can't be (the reply unreadable, too
                // many) is the document opened again. A reply for a document since read again
                // is left: its ids are the server's already.
                if self.comment_only() {
                    let v = serde_json::from_slice::<serde_json::Value>(&body).unwrap_or_default();
                    let kept = {
                        let mut s = self.state.borrow_mut();
                        s.generation != generation || (crate::comment_ids::apply(&mut s.alias, &v["ids"]) && v["reopen"] != true)
                    };
                    if mode == Mode::Comment {
                        let Told { not_saved, note } = told(&v);
                        if let Some(why) = &not_saved {
                            self.fail(why);
                        }
                        let owner = if not_saved.is_some() { SAVE_BAR } else { NOTE_BAR };
                        let lines: Vec<String> = not_saved.into_iter().chain(note).collect();
                        if !lines.is_empty() {
                            starbase_design::ui::message_bar::say_until_closed(&self.ctx, owner, &lines.join("\n"));
                        }
                    }
                    if !kept {
                        self.state.borrow_mut().reopen = true;
                        self.ctx.request_repaint();
                    }
                }
                {
                    let mut s = self.state.borrow_mut();
                    // The server puts a commenter's comments into its own file: that isn't these bytes.
                    if s.comment_only || mode == Mode::Comment { s.joins.forget() } else { s.joins.stored(&stored, bytes.clone()) }
                }
                return Some(Answer::Stored(stored));
            }
            // A commenter can't keep a copy beside it (it isn't their folder), and their comments
            // are matched to the version they were made on: they stay here (card 683).
            Next::KeepHere => {
                let (words, answer) = {
                    let mut s = self.state.borrow_mut();
                    let newest = s.saves.waiting().cloned();
                    s.kept.refused();
                    not_taken(s.keep(newest.as_ref().unwrap_or(save)))
                };
                self.say_not_saved(&words);
                return Some(answer);
            }
            // Kept until the Restore has its answer ([`Self::come_back`]): then it becomes a copy, or
            // is sent again.
            Next::AwaitRestore => return Some(Answer::TryAgain(Reply::Changed)),
            Next::KeepCopy => {
                let refused = {
                    let s = self.state.borrow();
                    s.joins.refused(save, s.page)
                };
                return match (refused, &id) {
                    (Refused::Read, Some(id)) => self.read_newer(id, save).await,
                    // The document comes back on the page first, with this save on it.
                    (Refused::Later, _) if self.waits(save) => Some(Answer::TryAgain(Reply::Changed)),
                    _ => Some(self.conflicted(save).await),
                };
            }
            Next::SignedOut => return Some(self.save_signed_out()),
            // Not allowed: trying again can't help, so it isn't retried (it is kept, and unsaved).
            // Card 303: the role may have changed: it is asked at once, and a demotion or removal
            // turns the document read-only.
            Next::NotAllowed => {
                self.say_not_saved(&refused(&said));
                self.state.borrow_mut().watch.now();
                self.ctx.request_repaint();
                return Some(Answer::Refused);
            }
            Next::Offline(why) => {
                self.went_offline(save);
                if why != FOREIGN {
                    return Some(Answer::TryAgain(Reply::Offline(why)));
                }
                format!("Not saved: {why}")
            }
            Next::TryAgain(why) => why,
        };
        self.fail(&format!("{why}. {TRYING}"));
        Some(Answer::TryAgain(Reply::Failed(why)))
    }

    /// The server can't be reached: "Offline" (the bar says the rest), and the change is kept in
    /// this browser for this person and file, if there is room.
    fn went_offline(&self, save: &Save) {
        let mut s = self.state.borrow_mut();
        s.saved = Saved::Offline;
        s.keep(save);
    }

    /// Once person and file are known: unsent changes this browser kept for them (Discard / Send).
    fn look_for_unsent(&self) {
        let mut s = self.state.borrow_mut();
        if s.page != Page::Live || s.version.is_empty() || s.view_only {
            return;
        }
        if let Some(whose) = s.whose() {
            s.kept.look(&Browser, &whose);
        }
    }

    /// The unsent-changes bar's words, while there are some to offer.
    pub fn unsent_words(&self) -> Option<String> {
        let s = self.state.borrow();
        if s.unsent_send { None } else { s.kept.question(now() / 1000.0, offset_min(now())) }
    }

    /// Which kept changes [`Self::unsent_words`] are about.
    pub fn unsent_about(&self) -> u64 {
        self.state.borrow().kept.about()
    }

    /// Discard: the kept changes offered are forgotten.
    pub fn discard_unsent(&self) {
        self.state.borrow_mut().kept.discard(&Browser);
    }

    /// Send: once nothing else is unsaved, the kept document is shown and saved over the version it
    /// was made on ([`Self::send_when_free`]); if the file changed since, the usual rule keeps it
    /// as a "(conflicted copy)" instead.
    pub fn send_unsent(&self) {
        if self.view_only() {
            self.news("You can view this document but not change it, so nothing is saved.".to_string());
            return;
        }
        self.state.borrow_mut().unsent_send = true;
        self.ctx.request_repaint();
    }

    async fn create(&self, folder: &str, name: &str, bytes: &[u8]) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
        fetch("POST", &api(&format!("api/files?folder={}&name={}", enc(folder), enc(name))), None, Some(bytes)).await
    }

    /// The reply to the save of `turn`: the new version (returned), and the id and name for a new file.
    fn took(&self, body: &[u8], turn: u64) -> String {
        let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
        let mut s = self.state.borrow_mut();
        // On the server now.
        s.kept.confirmed(&Browser, turn);
        if let Some(ver) = v.get("version").and_then(|x| x.as_str()) {
            s.version = ver.to_string();
        }
        s.facts.last = LastSave::from_answer(&v);
        if let Some(name) = v.get("name").and_then(|x| x.as_str()) {
            s.name = name.to_string();
        }
        // Where the server put it (a `.docx` from a `.doc`/`.rtf` may be in the person's own
        // folder, card 340 S2d): the folder icon and a later "keep a copy" follow.
        let State { id, folder, .. } = &mut *s;
        if take_place(v["id"].as_str(), v["folder"].as_str(), id, folder) {
            // Changes of an earlier visit belong to the file this came from: offered there again.
            s.kept.other_file();
            s.import_from = None;
            s.first_folder = None;
            if let Some(id) = &s.id
                && let Some(h) = web_sys::window().and_then(|w| w.history().ok())
            {
                let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&format!("?file={id}")));
            }
        }
        if matches!(s.saved, Saved::Failed(_) | Saved::Offline) {
            s.saved = Saved::Saving;
        }
        starbase_design::ui::message_bar::clear(&self.ctx, SAVE_BAR);
        s.thumb.after_save(now());
        let (name, version) = (s.name.clone(), s.version.clone());
        drop(s);
        set_title(&name, "Docs");
        version
    }
}

impl State {
    /// Whose copies in this browser are this page's.
    fn whose(&self) -> Option<Whose> {
        use starbase_design::page_person::{account, current};
        let owner = owner(account(), current().is_some(), self.no_accounts);
        let name = person(current(), self.me.as_ref().map(|m| m.1.clone()));
        (owner.is_some() || name.is_some()).then_some(Whose { app: "docs", owner, name, file: self.id.clone()? })
    }

    /// A save can go to the server: for those who may change the document, unless it was refused for good.
    fn may_send(&self) -> bool {
        !self.saves.refused() && !self.view_only && !matches!(self.page, Page::Returning { .. })
    }

    /// The kept save is to become a copy beside the file.
    fn put_aside(&mut self, restored: bool) {
        if let Some(turn) = self.saves.kept().map(|k| k.made.turn) {
            self.kept.put_aside(turn);
        }
        self.saves.put_aside(restored);
    }

    /// Keeps `save` in this browser. False: it isn't there (no room, or nobody known).
    fn keep(&mut self, save: &Save) -> bool {
        let u = Unsent {
            at: save.made.at(),
            version: save.base.clone(),
            name: self.name.clone(),
            bytes: save.bytes.clone(),
            comments_only: self.mode == Mode::Comment,
        };
        let whose = self.whose();
        self.kept.keep(&Browser, whose.as_ref(), &u, save.made)
    }
}

/// The page is in the background: it draws nothing.
fn hidden() -> bool {
    web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden())
}

/// Something a person does with the page: a preview of an unchanged document waits for it.
fn is_work(e: &egui::Event) -> bool {
    use egui::Event::{Copy, Cut, Ime, Key, MouseWheel, Paste, PointerButton, Text, Touch, Zoom};
    matches!(e, Key { .. } | Text(_) | Paste(_) | Copy | Cut | Ime(_) | MouseWheel { .. } | PointerButton { .. } | Touch { .. } | Zoom(_))
}

/// The local time zone's minutes east of UTC at `at` (ms).
fn offset_min(at: f64) -> i32 {
    -(js_sys::Date::new(&at.into()).get_timezone_offset() as i32)
}

/// After Send, when the file has changed since those changes were made: often by the same person.
fn sent_beside(copy: &str) -> String {
    format!("The document has changed since, so these changes are in {copy}.")
}

/// Sends the kept pictures (the version they were drawn for is in the address). When the page is
/// being left nothing runs after this, so both start at once, the one this person sees in Drive first.
fn send_held_state(state: &Rc<RefCell<State>>, id: &str, leaving: bool) {
    let Some((version, light, dark)) = state.borrow().thumb_hold.clone() else { return };
    let url = api(&format!("api/files/{id}/thumb?version={}", enc(&version)));
    let mut both = vec![(url.clone(), light), (format!("{url}&dark=1"), dark)];
    if starbase_design::page_dark::dark_pages(crate::theme::is_dark()) {
        both.reverse();
    }
    both.retain(|(_, png)| !png.is_empty());
    if leaving {
        for (url, png) in both {
            wasm_bindgen_futures::spawn_local(async move {
                send_picture(&url, &png, true).await;
            });
        }
    } else {
        wasm_bindgen_futures::spawn_local(async move {
            for (url, png) in both {
                if !send_picture(&url, &png, false).await {
                    return;
                }
            }
        });
    }
}

/// False: a newer save got there first (409); its own pictures follow.
async fn send_picture(url: &str, png: &[u8], leaving: bool) -> bool {
    match put_kept(url, png, leaving).await {
        Ok(200) => {}
        Ok(409) => return false,
        Ok(code) => log::warn!("preview picture not kept: {}", reason(code, &[])),
        Err(e) => log::warn!("preview picture not sent: {e}"),
    }
    true
}
