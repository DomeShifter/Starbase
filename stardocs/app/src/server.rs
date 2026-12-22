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
//!   server's file is never overwritten. This version is kept as a new file beside it,
//!   "<name> (conflicted copy)" (as in Starbase Sheets), and the page carries on with that copy, saying so.
//! - A new document is made on its first save: `POST api/files?folder=…&name=…`.
//! - A commenter's new comments get the server's ids: the save reply's `ids` are kept and sent
//!   with every later save (`X-Comment-Ids`, comment_ids.rs), so the editor's ids never change
//!   and a save already waiting goes out right. The document is opened again only when the ids
//!   can't be kept or it changed elsewhere ([`Link::reopen`]: waiting saves are dropped first).
//! - Not signed in (401): the page goes to the sign-in page (the home screen's), which comes back
//!   to this document afterwards (`?next=`, a path on this server only).
//! - Exports (PDF, pictures, other formats) still download in the browser.
//!
//! The page saves by itself ([`Link::tick`]) a couple of seconds after the last change, like
//! Google Docs, and the title row shows "Saving…" / "Saved". The saving itself is the house save
//! loop (`starbase_design::save`, card 174 step 2a): one save at a time, a failed one tried again
//! after 2, 4, 8, 16, then every 30 s until it goes through or a newer save replaces it, and leaving
//! the page asks first while anything is not yet on the server ([`unsaved`]).
//! - Server not reachable: "Offline" and the bar "Offline: kept here, sent when you're back"; the
//!   change is also kept in this browser for this person and file, so a closed tab loses nothing:
//!   next time "Unsent changes from Tuesday found · Discard / Send". Send saves it over the version
//!   it was made on (changed since: the conflicted-copy rule above).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::JsFuture;
use wordcraft_ui_egui::{Inbox, Services, WordApp};

/// The browser download WordCraft was given (`Services::download`).
type DownloadFn = Box<dyn Fn(&str, &[u8]) -> Result<(), String>>;

/// How long a message stays in the title row (milliseconds).
const NOTICE_MS: f64 = 20_000.0;

/// How long the document must sit unchanged before it saves by itself (milliseconds).
const QUIET_MS: f64 = 2000.0;

use crate::versions::Req;
use starbase_design::save::{After, Reply, SaveLoop, Unsent};
use starbase_design::ui::version_client as vc;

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
        send_held_state(&state, &id);
    }
}

/// Whether something is not on the server yet: a save on its way or waiting, or one that failed.
/// The page's `beforeunload` guard asks the browser to confirm leaving while this is true (the
/// editor's own unsaved flag clears as soon as a save is handed over, before the server has it).
pub fn unsaved() -> bool {
    CURRENT.with(|c| {
        c.borrow().as_ref().is_some_and(|s| {
            let s = s.borrow();
            s.saves.unsaved()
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

#[derive(Default)]
struct State {
    /// File › New (card 293 S8): the folders and files the popup's Save in / name check use, the
    /// tab opened on Create, and the server's answer waiting for the popup.
    new_listing: Option<(Vec<String>, Vec<(String, String)>)>,
    new_result: Option<Result<(String, String, bool), String>>,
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
    /// The house save loop: the save on its way, the newest waiting one, one that failed.
    saves: SaveLoop<Vec<u8>>,
    /// Unsent changes found in this browser for this person and file, until Discard or Send.
    unsent: Option<Unsent>,
    /// The browser was looked in for them (once, when person and file are known).
    unsent_checked: bool,
    saved: Saved,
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
    /// When the next preview picture is due (after a save), and when the last one was sent (ms).
    thumb: starbase_design::thumb::ThumbPlan,
    /// The pictures drawn for the saved version (light, dark), kept so leaving the page can send
    /// them without a frame (card 266).
    thumb_hold: Option<(String, Vec<u8>, Vec<u8>)>,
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
    /// A commenter's comment ids the server gave other ids (ours → the server's, comment_ids.rs),
    /// sent with every save; emptied when the document is read again.
    alias: std::collections::BTreeMap<u32, u32>,
    /// Counts the times the document was (or is being) read again: a save reply whose comment ids
    /// are for an earlier one is not taken.
    generation: u64,
    /// A commenter's document is being read again ([`Link::reopen`]): what is on screen is about
    /// to be replaced, so nothing of it is saved.
    reopening: bool,
    /// File › Make a copy waits for the save on its way (the copy is made from the server's file).
    copy_pending: bool,
    /// Where opened documents go (the app's inbox), kept from [`Link::open`] for version history.
    inbox: Option<Inbox>,
    /// An earlier version shown from version history (read-only, nothing saved), or the way back
    /// to the document under way; `preview_applied`: Viewing has been switched on for it.
    preview: Preview,
    preview_applied: bool,
    /// The server's version history reply, for the panel ([`Link::take_history`]).
    history: Option<(Result<crate::versions::Listing, String>, bool)>,
}

#[derive(Default, Clone, PartialEq)]
enum Preview {
    #[default]
    None,
    Showing(String),
    /// The document itself is being read again; nothing is saved until it is.
    Returning,
}

#[derive(Clone)]
pub struct Link {
    state: Rc<RefCell<State>>,
    ctx: egui::Context,
}

fn query_param(key: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(key)
}

/// The server's address for `path` (`api/…`): StarDocs sits in `docs/` beside the home page.
pub(crate) fn api(path: &str) -> String {
    format!("../{path}")
}

fn enc(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
}

fn now() -> f64 {
    js_sys::Date::now()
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
        let state = Rc::new(RefCell::new(State { id, folder, ..Default::default() }));
        CURRENT.with(|c| *c.borrow_mut() = Some(state.clone()));
        let link = Self { state, ctx };
        link.ask_who();
        Some(link)
    }

    /// Asks the server who is signed in, so comments and tracked changes carry their name.
    fn ask_who(&self) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok((200, _, body)) = fetch("GET", &api("api/info"), None, None).await {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                if let Some(me) = crate::who::from_info(&v) {
                    let mut s = link.state.borrow_mut();
                    s.author = Some(me.author);
                    s.me = Some((me.name, me.username, me.colour));
                    drop(s);
                    link.ctx.request_repaint();
                }
            }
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
            let got =
                got.and_then(|r| if starbase_design::page_person::answered_other(&r.1) { Err("answered to somebody else".into()) } else { Ok(r) });
            let ok = matches!(got, Ok((200 | 403 | 404, ..)));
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
                    _ => {}
                }
                if !role.can_edit() || !first {
                    link.ctx.request_repaint();
                    return;
                }
            }
            if !first {
                return;
            }
            // A document without a preview picture (made elsewhere, or never pictured) gets one now.
            let thumb = api(&format!("api/files/{}/thumb", link.id().unwrap_or_default()));
            if let Ok((404, ..)) = fetch("GET", &thumb, None, None).await {
                let mut s = link.state.borrow_mut();
                s.thumb.ask_now(now());
                drop(s);
                link.ctx.request_repaint();
            }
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
        self.state.borrow_mut().copy_pending = true;
        if (app.session.dirty || self.id().is_none()) && !self.view_only() && !self.previewing() {
            self.save_now(app);
        }
        self.ctx.request_repaint();
    }

    /// The copy, once nothing is left to save (see [`Self::make_copy`]).
    fn copy_when_saved(&self, app: &WordApp) {
        let go = {
            let s = self.state.borrow();
            if !s.copy_pending || s.saves.busy() {
                return;
            }
            s.saves.retry_at().is_none() && s.id.is_some() && (!app.session.dirty || s.view_only || s.preview != Preview::None)
        };
        if !go {
            // Not saved (a save that failed, or a new document never saved): say so, no copy.
            let failing = self.state.borrow().saves.retry_at().is_some();
            if failing || !app.session.dirty {
                self.state.borrow_mut().copy_pending = false;
                self.news("Couldn't make a copy: the document isn't saved yet".to_string());
            }
            return;
        }
        self.state.borrow_mut().copy_pending = false;
        let Some(id) = self.id() else { return };
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match fetch("POST", &api(&format!("api/files/{id}/copy")), None, None).await {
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

    /// Saves go to the server; exports still download (`download` is the browser's).
    pub fn connect(&self, services: &mut Services) {
        // WordCraft takes its web save path only while `download` is set; `host_save` then gets
        // every file, and exports are handed back to the browser download here.
        let download: Rc<Option<DownloadFn>> = Rc::new(services.download.take());
        let keep = download.clone();
        services.download = Some(Box::new(move |name: &str, bytes: &[u8]| match keep.as_ref() {
            Some(d) => d(name, bytes),
            None => Err("downloads are unavailable".into()),
        }));
        services.async_saves = None;
        let link = self.clone();
        services.host_save = Some(Box::new(move |name: &str, bytes: &[u8], _save_as: bool| {
            if !is_document(name) {
                return match download.as_ref() {
                    Some(d) => d(name, bytes),
                    None => Err("downloads are unavailable".into()),
                };
            }
            if std::mem::take(&mut link.state.borrow_mut().download_next)
                && let Some(d) = download.as_ref()
            {
                let shown = link.state.borrow().name.clone();
                let _ = d(if shown.is_empty() { name } else { &shown }, bytes);
            }
            // An earlier version on show (version history) is never saved over the document.
            if !link.previewing() {
                link.save(name, bytes.to_vec());
            }
            Ok(())
        }));
    }

    /// Reads the document from the server into the app (as a dropped file).
    pub fn open(&self, inbox: Inbox) {
        self.state.borrow_mut().inbox = Some(inbox.clone());
        let Some(id) = self.state.borrow().id.clone() else { return };
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match fetch("GET", &api(&format!("api/files/{id}")), None, None).await {
                Ok((200, headers, bytes)) => {
                    // Back from an earlier version: the document is editable again from here.
                    if link.state.borrow().preview == Preview::Returning {
                        link.state.borrow_mut().preview = Preview::None;
                    }
                    let name = header(&headers, "X-File-Name")
                        .map(|n| serde_json::from_str::<String>(&n).unwrap_or(n))
                        .unwrap_or_else(|| "Document.docx".into());
                    let folder = header(&headers, "X-Folder").map(|n| serde_json::from_str::<String>(&n).unwrap_or(n)).unwrap_or_default();
                    {
                        let mut s = link.state.borrow_mut();
                        s.version = header(&headers, "ETag").unwrap_or_default();
                        // A `.doc`/`.rtf` is read, never written back: its Save makes a .docx.
                        s.import_from = starbase_templates::kinds::docx_copy_name(&name).map(|_| name.clone());
                        s.name = starbase_templates::kinds::docx_copy_name(&name).unwrap_or_else(|| name.clone());
                        s.folder = folder;
                        s.first_folder = None;
                        // The document as the server has it: its ids are the server's.
                        s.alias.clear();
                        s.generation += 1;
                        s.reopening = false;
                    }
                    set_title(&link.name());
                    inbox.lock().unwrap_or_else(|e| e.into_inner()).push((name, bytes));
                    link.ask_role(&id);
                }
                Ok((401, ..)) => sign_in_and_return(),
                Ok((code, _, body)) => {
                    link.state.borrow_mut().reopening = false;
                    // Nothing to edit: the blank page is read-only, so typing can't look like work.
                    link.state.borrow_mut().view_only = true;
                    link.fail(&format!("Couldn't open the document ({})", reason(code, &body)));
                }
                Err(e) => {
                    link.state.borrow_mut().reopening = false;
                    link.fail(&format!("Couldn't reach the server: {e}"));
                }
            }
            link.ctx.request_repaint();
        });
    }

    /// A commenter's document read again (changed elsewhere, or comment ids that can't be kept):
    /// the saves waiting or failed are of the document on screen, which is replaced, so they are
    /// dropped (sent, they would name comments by ids the new copy doesn't use), and nothing more
    /// is saved until it is read. Called with no save of ours on its way (from its reply).
    fn reopen(&self) {
        let inbox = {
            let mut s = self.state.borrow_mut();
            s.saves.drop_pending();
            if s.id.is_some() && s.inbox.is_some() {
                s.reopening = true;
                s.generation += 1;
            }
            s.inbox.clone()
        };
        if let Some(inbox) = inbox {
            self.open(inbox);
        }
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
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok((200, _, body)) = fetch("GET", &api("api/files"), None, None).await {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                let s = |x: &serde_json::Value, k: &str| x[k].as_str().unwrap_or("").to_string();
                let folders = v["folders"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                let files = v["files"].as_array().into_iter().flatten().map(|f| (s(f, "folder"), s(f, "name"))).collect();
                link.state.borrow_mut().new_listing = Some((folders, files));
                link.ctx.request_repaint();
            }
        });
        Some((folder, root))
    }

    /// The folder and file lists for the popup (empty until they arrive).
    pub fn new_listing(&self) -> (Vec<String>, Vec<(String, String)>) {
        self.state.borrow().new_listing.clone().unwrap_or_default()
    }

    /// Create pressed: open the blank tab on the click itself (so the browser allows it), make the
    /// file on the server, then point that tab at it (see [`Self::take_new_result`]).
    pub fn create_in_new_tab(&self, ask: starbase_design::ui::new_dialog::NewAsk) {
        // The tab belongs to this request alone (a later Create can never take it over).
        let tab = web_sys::window().and_then(|w| w.open_with_url_and_target("about:blank", "_blank").ok().flatten());
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let made = match fetch("POST", &api(&ask.query()), None, None).await {
                Ok((status, _, body)) if status < 300 => {
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    Ok((v["id"].as_str().unwrap_or("").to_string(), v["name"].as_str().unwrap_or("").to_string()))
                }
                Ok((status, _, body)) => {
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    Err(v["error"].as_str().map_or(format!("server said {status}"), str::to_string))
                }
                Err(_) => Err(starbase_design::ui::new_dialog::OFFLINE.to_string()),
            };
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
            link.state.borrow_mut().new_result = Some(made);
            link.ctx.request_repaint();
        });
    }

    /// The server's answer to [`Self::create_in_new_tab`], once: (id, name, a tab was opened) or the words.
    pub fn take_new_result(&self) -> Option<Result<(String, String, bool), String>> {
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
            s.saves.due(f64::INFINITY)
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
        if let Some(lost) = &s.lost {
            return Some(lost.clone());
        }
        s.notice.as_ref().filter(|(_, at)| now() - at < NOTICE_MS).map(|(m, _)| m.clone())
    }

    /// The server can't be reached (the offline bar shows).
    pub fn offline(&self) -> bool {
        self.state.borrow().saved == Saved::Offline
    }

    pub fn saved(&self) -> Saved {
        self.state.borrow().saved.clone()
    }

    /// File › Download › Word: save, and download what was saved.
    pub fn download_next(&self) {
        self.state.borrow_mut().download_next = true;
    }

    /// Every frame: news for the status line, and the save made by itself once the document has
    /// been left alone for a moment.
    pub fn tick(&self, app: &mut WordApp, ctx: &egui::Context) {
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
        let again = {
            let mut s = self.state.borrow_mut();
            let again = s.saves.due(t / 1000.0);
            if again.is_none() && s.saves.retry_at().is_some() {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            again
        };
        if let Some(bytes) = again {
            self.run(bytes);
        }
        self.look_for_unsent();
        self.copy_when_saved(app);
        self.rename_import(app);
        // A commenter: only comments can change (WordCraft refuses the rest), every frame in case
        // the document was opened again (opening ends it).
        if self.comment_only() && !app.session.view.commenting {
            crate::shell::run(app, "view.commenting", serde_json::json!({ "value": true }));
        }
        // Version history shows an earlier version: read-only, and nothing of it is saved. Once
        // the document itself is back, editing is too.
        let (previewing, was_applied) = {
            let mut s = self.state.borrow_mut();
            let was = s.preview_applied;
            s.preview_applied = s.preview != Preview::None;
            (s.preview_applied, was)
        };
        if previewing {
            // Every frame, not only the first: the earlier version arrives as a new session (not
            // viewing), after this first ran in Chromium.
            if !app.session.view.viewing {
                crate::shell::set_mode(app, crate::shell::Mode::Viewing);
            }
            app.session.dirty = false;
            self.state.borrow_mut().dirty_since = None;
            return;
        }
        // Card 177 B4: the folder is being moved: read-only (typing refused) until it ends. Card
        // 303: the role is asked again every 10 s while the tab is shown (a move's end included).
        let (moving, moving_was, ask, wait) = {
            let mut s = self.state.borrow_mut();
            let was = s.moving_applied;
            s.moving_applied = s.moving;
            let hidden = web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden());
            // Before a `.doc`/`.rtf`'s first save only the end of a move is asked for (opened during
            // one, it stayed read-only); a refused first save says the rest.
            let asks = s.import_from.is_none() || s.moving;
            let ask = s.id.clone().filter(|_| asks && s.watch.due(t, hidden));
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
        if was_applied && !self.view_only() {
            crate::shell::set_mode(app, crate::shell::Mode::Editing);
        }
        let apply_view = {
            let mut s = self.state.borrow_mut();
            let apply = s.view_only && !s.view_applied;
            if apply {
                s.view_applied = true;
                // Card 303: the role changed with typing on screen the server never kept.
                if app.session.dirty || matches!(s.saved, Saved::Failed(_)) {
                    s.lost = Some(starbase_design::role_watch::NOT_SAVED.to_string());
                }
            }
            s.view_only.then_some(apply)
        };
        if let Some(apply) = apply_view {
            if apply {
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

    /// Draws the preview picture once everything is saved (from what is on screen, which then
    /// matches the version the server has; unsaved edits wait for their save) and sends it once
    /// it is due. A picture still waiting when the page is left goes at once ([`flush_thumb`]).
    fn maybe_thumb(&self, app: &WordApp, ctx: &egui::Context, t: f64) {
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
            let dark_opts = wordcraft_render::RenderOptions { dark: true, ..Default::default() };
            let dark = wordcraft_render::render_region(&app.session.doc, page, THUMB_W, THUMB_H, view, &dark_opts).to_png();
            if light.is_empty() {
                return;
            }
            self.state.borrow_mut().thumb_hold = Some((version.clone(), light, dark));
        }
        if self.state.borrow_mut().thumb.take(t, false) {
            self.send_held(&id);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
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

    /// Sends the kept pictures (the version they were drawn for is in the address).
    fn send_held(&self, id: &str) {
        send_held_state(&self.state, id);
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
            set_title(&name);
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
                        set_title(name);
                    }
                }
                Ok((code, _, body)) => link.news(format!("Couldn't rename: {}", reason(code, &body))),
                Err(e) => link.news(format!("Couldn't rename: {e}")),
            }
            link.ctx.request_repaint();
        });
    }

    /// File › Move to bin: the document goes to the Bin, then the page goes to Drive (its folder).
    /// A refusal is said in the status line and the document stays open.
    pub fn move_to_bin(&self) {
        let Some(id) = self.id() else {
            self.news("This document hasn't been saved yet".into());
            self.ctx.request_repaint();
            return;
        };
        if !self.was_read() {
            self.news("This document isn't open yet, so it can't be moved to the bin here".into());
            self.ctx.request_repaint();
            return;
        }
        let folder = self.state.borrow().folder.clone();
        let home = if folder.is_empty() { "../".to_string() } else { format!("../?dir={}", enc(&folder)) };
        let link = self.clone();
        starbase_design::drive::move_to_bin_then_go(&api(&format!("api/files/{id}")), &home, move |r| {
            if let Err(e) = r {
                link.news(format!("Couldn't move to bin: {e}"));
                link.ctx.request_repaint();
            }
        });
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
            let r = match fetch("GET", &api(&url), None, None).await {
                Ok((200, _, body)) => Ok(crate::versions::Listing::parse_bytes(&body)),
                Ok((403, ..)) => Err("Only people who can edit this document can see its version history.".to_string()),
                Ok((code, _, body)) => Err(format!("Couldn't load the version history ({}).", reason(code, &body))),
                Err(e) => Err(format!("Couldn't reach the server: {e}")),
            };
            link.state.borrow_mut().history = Some((r, more));
            link.ctx.request_repaint();
        });
    }

    pub fn take_history(&self) -> Option<(Result<crate::versions::Listing, String>, bool)> {
        self.state.borrow_mut().history.take()
    }

    /// The earlier version shown, if any.
    pub fn previewing(&self) -> bool {
        self.state.borrow().preview != Preview::None
    }

    /// Shows an earlier version, read-only: nothing is saved while it is shown.
    pub fn show_version(&self, v: &str) {
        let (Some(id), Some(inbox)) = (self.id(), self.state.borrow().inbox.clone()) else { return };
        let Some((_, url)) = vc::request(API, &id, &Req::Show(v.to_string())) else { return };
        self.state.borrow_mut().preview = Preview::Showing(v.to_string());
        let link = self.clone();
        let v = v.to_string();
        wasm_bindgen_futures::spawn_local(async move {
            match fetch("GET", &api(&url), None, None).await {
                // Only if it is still the one asked for (another may have been picked since).
                Ok((200, _, bytes)) if link.state.borrow().preview == Preview::Showing(v.clone()) => {
                    let name = link.name();
                    inbox.lock().unwrap_or_else(|e| e.into_inner()).push((name, bytes));
                }
                Ok((200, ..)) => {}
                Ok((code, _, body)) => link.news(format!("Couldn't show that version ({})", reason(code, &body))),
                Err(e) => link.news(format!("Couldn't reach the server: {e}")),
            }
            link.ctx.request_repaint();
        });
    }

    /// Back from an earlier version to the document as it is now.
    pub fn end_preview(&self) {
        if !matches!(self.state.borrow().preview, Preview::Showing(_)) {
            return;
        }
        self.state.borrow_mut().preview = Preview::Returning;
        // Bound first: a borrow held in the `if let` line would still be live inside `open`, which
        // borrows the state again, and the app panicked (the history's back arrow did nothing).
        let inbox = self.state.borrow().inbox.clone();
        if let Some(inbox) = inbox {
            self.open(inbox);
        }
    }

    /// Puts version `v` back. The server keeps the document as it was as a version first, so the
    /// restore makes a new version and deletes nothing.
    pub fn restore_version(&self, v: &str) {
        let Some(id) = self.id() else { return };
        let Some((_, url)) = vc::request(API, &id, &Req::Restore(v.to_string())) else { return };
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match fetch("POST", &api(&url), None, None).await {
                Ok((200, ..)) => {
                    link.state.borrow_mut().preview = Preview::Returning;
                    let inbox = link.state.borrow().inbox.clone();
                    if let Some(inbox) = inbox {
                        link.open(inbox);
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
                    link.news(format!("Couldn't reach the server: {e}"));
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
                Ok((200, _, bytes)) => bytes,
                Ok((code, _, body)) => return link.news(format!("Couldn't copy that version ({})", reason(code, &body))),
                Err(e) => return link.news(format!("Couldn't reach the server: {e}")),
            };
            let (name, folder) = (link.name(), link.state.borrow().folder.clone());
            let copy = format!("Copy of {name}");
            let mut r = link.create(&folder, &copy, &bytes).await;
            if matches!(r, Ok((403, ..))) {
                r = link.create("", &copy, &bytes).await;
            }
            match r {
                Ok((200 | 201, _, body)) => {
                    let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                    let made = v["name"].as_str().unwrap_or(&copy).to_string();
                    link.news(format!("Made \"{made}\""));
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

    fn news(&self, msg: String) {
        self.state.borrow_mut().news.push(msg);
    }

    fn fail(&self, msg: &str) {
        let mut s = self.state.borrow_mut();
        s.saved = Saved::Failed(msg.to_string());
        s.news.push(msg.to_string());
    }

    fn save(&self, name: &str, bytes: Vec<u8>) {
        if self.view_only() {
            self.news("You can view this document but not change it, so nothing is saved.".to_string());
            return;
        }
        if self.state.borrow().reopening {
            return;
        }
        let first = {
            let mut s = self.state.borrow_mut();
            s.saved = Saved::Saving;
            if s.name.is_empty() {
                s.name = name.to_string();
            }
            // A newer save replaces one that failed; one on its way makes it wait.
            s.saves.queue(bytes)
        };
        if let Some(bytes) = first {
            self.run(bytes);
        }
    }

    /// Sends `bytes` (the loop is busy), then whatever waited meanwhile.
    fn run(&self, bytes: Vec<u8>) {
        self.state.borrow_mut().saved = Saved::Saving;
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let mut next = Some(bytes);
            while let Some(bytes) = next.take() {
                let r = link.send(bytes).await;
                if let After::Send(b) = link.state.borrow_mut().saves.answered(r, now() / 1000.0) {
                    next = Some(b);
                }
            }
            let mut s = link.state.borrow_mut();
            if s.saved == Saved::Saving {
                s.saved = Saved::Done;
            }
            drop(s);
            link.ctx.request_repaint();
        });
    }

    /// One save: the file itself, a new file, or (changed elsewhere) a kept copy. A failed save
    /// hands its bytes back, to try again.
    async fn send(&self, bytes: Vec<u8>) -> Result<(), (Vec<u8>, Reply)> {
        let (id, version, name, folder, generation, ids, importing, first_folder) = {
            let s = self.state.borrow();
            // The comment ids the server gave ours, as they are now (a save that waited for the
            // last reply is sent with that reply's ids).
            let ids = if s.comment_only { crate::comment_ids::header(&s.alias) } else { String::new() };
            (s.id.clone(), s.version.clone(), s.name.clone(), s.folder.clone(), s.generation, ids, s.import_from.clone(), s.first_folder.clone())
        };
        let r = match &id {
            // A `.doc`/`.rtf` is never written over: the first save asks the server for a new
            // `.docx` from it (`POST files/<id>/docx`: one ending, a free name, beside it or in the
            // person's own folder, or the folder picked with the icon), and later saves go to that
            // file (card 340 S2d).
            Some(original) if importing.is_some() => {
                let url = api(&crate::save_answer::first_save_path(original, &name, first_folder.as_deref(), enc));
                fetch("POST", &url, None, Some(&bytes)).await
            }
            // Saving over a server file must name the version it was opened at; without one the
            // server would (rightly) refuse, and a retry cannot help. Say so instead of dropping it.
            Some(_) if version.is_empty() => {
                self.fail("Not saved: this file's version is unknown, so saving could overwrite someone else's changes. Open it again from the home screen.");
                return Ok(());
            }
            Some(id) => {
                let extra = (!ids.is_empty()).then_some(("X-Comment-Ids", ids.as_str()));
                fetch_with("PUT", &api(&format!("api/files/{id}")), Some(&version), extra, Some(&bytes)).await
            }
            None => self.create(&folder, &name, &bytes).await,
        };
        use crate::save_answer::{Next, next, renamed_meanwhile};
        let (answer, body) = match r {
            Ok((code, _, body)) => (Ok(code), body),
            Err(e) => (Err(e), Vec::new()),
        };
        let said = reason(answer.as_ref().copied().unwrap_or(0), &body);
        let why = match next(answer, &said, importing.is_some(), self.comment_only()) {
            Next::Saved => {
                let typed = importing.as_ref().and_then(|_| renamed_meanwhile(&name, &self.name()));
                self.took(&body);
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
                    if !kept {
                        self.reopen();
                    }
                }
                return Ok(());
            }
            // A commenter can't keep a copy beside it (it isn't their folder), and their comments
            // are matched to the version they were made on: the document is opened again.
            Next::OpenAgain => {
                self.news(
                    "Someone changed this document while you were commenting, so it was opened again. Add any comment that is missing once more."
                        .to_string(),
                );
                self.reopen();
                return Ok(());
            }
            Next::KeepCopy => {
                let (stem, ext) = split(&name);
                // The same name Starbase Sheets uses; the server makes it free.
                let copy = format!("{stem} (conflicted copy){ext}");
                match self.create(&folder, &copy, &bytes).await {
                    Ok((201 | 200, _, body)) => {
                        self.took(&body);
                        let shown = self.name();
                        self.news(format!("Someone else changed \"{name}\" while you were editing. Their version is untouched; yours is kept as \"{shown}\", which is open now."));
                        return Ok(());
                    }
                    Ok((code, _, body)) => format!("Not saved: the file changed elsewhere and a copy couldn't be made ({})", reason(code, &body)),
                    Err(e) => format!("Not saved: {e}"),
                }
            }
            Next::SignedOut => {
                self.fail("Not saved: you're signed out. Sign in on the home screen in another tab. Trying again by itself; keep this tab open.");
                return Err((bytes, Reply::SignedOut));
            }
            // Not allowed: trying again can't help, so it isn't retried.
            // Card 303: the role may have changed: it is asked at once, and a demotion or removal
            // turns the document read-only.
            Next::NotAllowed => {
                self.fail(&format!("Not saved ({said})."));
                self.state.borrow_mut().watch.now();
                self.ctx.request_repaint();
                return Ok(());
            }
            Next::Offline(why) => return Err(self.went_offline(bytes, why)),
            Next::TryAgain(why) => why,
        };
        self.fail(&format!("{why}. Trying again by itself; keep this tab open."));
        let reply = Reply::Failed(why);
        Err((bytes, reply))
    }

    /// The server can't be reached: "Offline" (the bar says the rest), and the change is kept in
    /// this browser for this person and file so a closed tab loses nothing.
    fn went_offline(&self, bytes: Vec<u8>, why: String) -> (Vec<u8>, Reply) {
        let mut s = self.state.borrow_mut();
        s.saved = Saved::Offline;
        if let (Some(id), Some((_, user, _))) = (s.id.clone(), s.me.clone()) {
            let u = Unsent { at: now() / 1000.0, version: s.version.clone(), name: s.name.clone(), bytes: bytes.clone() };
            starbase_design::browser::keep_unsent(&starbase_design::save::unsent_key("docs", &user, &id), &u.to_text());
        }
        (bytes, Reply::Offline(why))
    }

    /// Once person and file are known: unsent changes this browser kept for them (Discard / Send).
    fn look_for_unsent(&self) {
        let mut s = self.state.borrow_mut();
        if s.unsent_checked || s.version.is_empty() || s.view_only {
            return;
        }
        let (Some(id), Some((_, user, _))) = (s.id.clone(), s.me.clone()) else { return };
        s.unsent_checked = true;
        let key = starbase_design::save::unsent_key("docs", &user, &id);
        let found = starbase_design::browser::load_unsent(&key).and_then(|t| Unsent::from_text(&t, now() / 1000.0));
        if found.is_none() {
            // Unreadable or older than 14 days.
            starbase_design::browser::forget_unsent(&key);
        }
        s.unsent = found;
    }

    /// The unsent-changes bar's words, while there are some.
    pub fn unsent_words(&self) -> Option<String> {
        let s = self.state.borrow();
        let u = s.unsent.as_ref()?;
        let offset = -(js_sys::Date::new_0().get_timezone_offset() as i32);
        Some(starbase_design::save::unsent_words(u.at, now() / 1000.0, offset))
    }

    fn unsent_key(&self) -> Option<String> {
        let s = self.state.borrow();
        Some(starbase_design::save::unsent_key("docs", &s.me.as_ref()?.1, s.id.as_ref()?))
    }

    /// Discard: the kept changes are forgotten.
    pub fn discard_unsent(&self) {
        self.state.borrow_mut().unsent = None;
        if let Some(k) = self.unsent_key() {
            starbase_design::browser::forget_unsent(&k);
        }
    }

    /// Send: the kept document is shown and saved over the version it was made on; if the file
    /// changed since, the usual rule keeps it as a "(conflicted copy)" instead.
    pub fn send_unsent(&self) {
        let (u, inbox) = {
            let mut s = self.state.borrow_mut();
            let Some(u) = s.unsent.take() else { return };
            s.version = u.version.clone();
            (u, s.inbox.clone())
        };
        if let Some(inbox) = inbox {
            inbox.lock().unwrap_or_else(|e| e.into_inner()).push((u.name.clone(), u.bytes.clone()));
        }
        self.save(&u.name, u.bytes);
    }

    async fn create(&self, folder: &str, name: &str, bytes: &[u8]) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
        fetch("POST", &api(&format!("api/files?folder={}&name={}", enc(folder), enc(name))), None, Some(bytes)).await
    }

    /// A save's reply: the new version, and the id and name for a new file.
    fn took(&self, body: &[u8]) {
        let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
        let mut s = self.state.borrow_mut();
        if let Some(ver) = v.get("version").and_then(|x| x.as_str()) {
            s.version = ver.to_string();
        }
        if let Some(name) = v.get("name").and_then(|x| x.as_str()) {
            s.name = name.to_string();
        }
        // Where the server put it (a `.docx` from a `.doc`/`.rtf` may be in the person's own
        // folder, card 340 S2d): the folder icon and a later "keep a copy" follow.
        if let Some(folder) = v.get("folder").and_then(|x| x.as_str()) {
            s.folder = folder.to_string();
        }
        if let Some(id) = v.get("id").and_then(|x| x.as_str())
            && s.id.as_deref() != Some(id)
        {
            // What was kept in this browser for the file it came from is in the new file now (but
            // not changes from an earlier visit still waiting for Discard or Send).
            if s.unsent.is_none()
                && let (Some(old), Some((_, user, _))) = (s.id.as_ref(), s.me.as_ref())
            {
                starbase_design::browser::forget_unsent(&starbase_design::save::unsent_key("docs", user, old));
            }
            s.id = Some(id.to_string());
            s.import_from = None;
            s.first_folder = None;
            if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
                let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&format!("?file={id}")));
            }
        }
        if matches!(s.saved, Saved::Failed(_) | Saved::Offline) {
            s.saved = Saved::Saving;
        }
        // On the server now: nothing is left unsent in this browser.
        if let (Some(id), Some((_, user, _))) = (s.id.as_ref(), s.me.as_ref()) {
            starbase_design::browser::forget_unsent(&starbase_design::save::unsent_key("docs", user, id));
        }
        s.thumb.after_save(now());
        let name = s.name.clone();
        drop(s);
        set_title(&name);
    }
}

/// Sends the kept pictures (the version they were drawn for is in the address).
fn send_held_state(state: &Rc<RefCell<State>>, id: &str) {
    let Some((version, light, dark)) = state.borrow().thumb_hold.clone() else { return };
    let url = api(&format!("api/files/{id}/thumb?version={}", enc(&version)));
    wasm_bindgen_futures::spawn_local(async move {
        for (url, png) in [(url.clone(), light), (format!("{url}&dark=1"), dark)] {
            if png.is_empty() {
                continue;
            }
            // 409: a newer save got there first; its own pictures follow.
            match put_kept(&url, &png).await {
                Ok((200, ..)) => {}
                Ok((409, ..)) => return,
                Ok((code, _, body)) => log::warn!("preview picture not kept: {}", reason(code, &body)),
                Err(e) => log::warn!("preview picture not sent: {e}"),
            }
        }
    });
}

/// Whether a saved file is the document itself (a Word or OpenDocument package) rather than an
/// export.
fn is_document(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".docx", ".docm", ".dotx", ".dotm", ".odt"].iter().any(|e| lower.ends_with(e))
}

fn split(name: &str) -> (String, String) {
    match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), ".docx".to_string()),
    }
}

fn set_title(name: &str) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        doc.set_title(&format!("{stem} - Starbase Docs"));
    }
}

/// Signing in on the home screen's sign-in page (one folder up), then back to this document:
/// `../?next=<this page's path and query>`.
fn sign_in_and_return() {
    if let Some(w) = web_sys::window() {
        let loc = w.location();
        let here = format!("{}{}", loc.pathname().unwrap_or_default(), loc.search().unwrap_or_default());
        let _ = loc.replace(&format!("../?next={}", enc(&here)));
    }
}

/// The home screen (one folder up), at `folder` when given.
fn go_home(folder: &str) {
    if let Some(w) = web_sys::window() {
        let url = if folder.is_empty() { "../".to_string() } else { format!("../?dir={}", enc(folder)) };
        let _ = w.location().set_href(&url);
    }
}

fn reason(code: u16, body: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    v.get("error").and_then(|e| e.as_str()).map_or_else(|| format!("error {code}"), str::to_string)
}

fn header(h: &web_sys::Headers, name: &str) -> Option<String> {
    h.get(name).ok().flatten().filter(|s| !s.is_empty())
}

/// One request to the server, with the page's sign-in cookie: (status, headers, body).
pub(crate) async fn fetch(method: &str, url: &str, if_match: Option<&str>, body: Option<&[u8]>) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    fetch_with(method, url, if_match, None, body).await
}

/// [`fetch`] with one more header (`extra`: name, value).
/// A preview picture's PUT; `keepalive` lets the browser finish it while the page is being left.
async fn put_kept(url: &str, png: &[u8]) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    let init = web_sys::RequestInit::new();
    init.set_method("PUT");
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let _ = js_sys::Reflect::set(&init, &"keepalive".into(), &true.into());
    init.set_body(&js_sys::Uint8Array::from(png).into());
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|_| "the network request failed".to_string())?
        .dyn_into()
        .map_err(|_| "bad reply")?;
    Ok((resp.status(), resp.headers(), Vec::new()))
}

pub(crate) async fn fetch_with(
    method: &str,
    url: &str,
    if_match: Option<&str>,
    extra: Option<(&str, &str)>,
    body: Option<&[u8]>,
) -> Result<(u16, web_sys::Headers, Vec<u8>), String> {
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
    if let Some(v) = if_match.filter(|v| !v.is_empty()) {
        headers.set("If-Match", v).map_err(|e| format!("{e:?}"))?;
    }
    if let Some((name, value)) = extra {
        headers.set(name, value).map_err(|e| format!("{e:?}"))?;
    }
    init.set_headers(&headers);
    if let Some(b) = body {
        let array = js_sys::Uint8Array::from(b);
        init.set_body(&array.into());
    }
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|_| "the network request failed".to_string())?
        .dyn_into()
        .map_err(|_| "bad reply")?;
    let buf = JsFuture::from(resp.array_buffer().map_err(|e| format!("{e:?}"))?).await.map_err(|e| format!("{e:?}"))?;
    Ok((resp.status(), resp.headers(), js_sys::Uint8Array::new(&buf).to_vec()))
}

/// Account menu › Sign out, in place: the same server call as Drive (`POST api/logout`), then the
/// provider's sign-out page or the sign-in form (card 155).
pub(crate) fn sign_out() {
    // This browser's copy of the account's settings goes first (card 142): a shared computer.
    starbase_design::settings_sync::forget();
    wasm_bindgen_futures::spawn_local(async {
        let url = match fetch("POST", &api("api/logout"), None, None).await {
            Ok((_, _, body)) => serde_json::from_slice::<serde_json::Value>(&body).ok().and_then(|v| v["logout_url"].as_str().map(str::to_string)),
            Err(_) => None,
        };
        if let Some(w) = web_sys::window() {
            let _ = w.location().set_href(&starbase_design::account::signed_out_address(url.as_deref()));
        }
    });
}
