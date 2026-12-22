//! The Starbase server link: when Starbase Slides is opened from the Starbase home screen
//! (`slides/?file=<id>`; an old `slides/?new=1&folder=<folder>` link goes to Drive's New popup) it reads and
//! saves the presentation through the server's files API (`api/files`, one folder up from this
//! page) instead of the browser's downloads. The same design as StarDocs' `server.rs`, and the
//! same DeckCraft hook as the host bridge (`Services::host_save`).
//!
//! - Open: `GET api/files/<id>`; the reply's `ETag` is the file's version on disk. The bytes open
//!   with their name (`SlideApp::open_from_host`), so the presentation's file is that .pptx and
//!   every Save hands back a .pptx under the same name.
//! - New (card 293 S9): File › New presentation opens the shared New popup (name, Save in,
//!   template); Create makes the file on the server (`POST api/new`) and opens it in a new tab.
//!   Starbase files stay .pptx, so a `.deckcraft` save is refused.
//! - Save: `PUT api/files/<id>` with `If-Match: <version>`, one at a time; a save made while one
//!   is on its way waits, and only the newest waiting one is sent.
//! - Changed elsewhere (409): the server's file is never overwritten. This version is kept as a
//!   new file beside it, "<name> (conflicted copy).pptx", and the page carries on with that copy.
//! - Not signed in (401): the page goes to the home screen's sign-in, which comes back to this link.
//! - Exports (PDF, pictures, outlines) still download in the browser.
//!
//! The page saves by itself ([`Link::tick`]) a couple of seconds after the last change, and the
//! title row shows "Saving…" / "Saved to Starbase". A failed save is tried again every
//! [`RETRY_MS`]; leaving the page asks first while anything is not yet on the server.

use crate::savequeue::SaveQueue;
use std::cell::RefCell;
use std::rc::Rc;

use deckcraft_ui_egui::{Services, SlideApp};
use serde_json::json;
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::JsFuture;

use crate::shell::{Drive as _, Saved};

/// How long a message stays in the title row (milliseconds).
const NOTICE_MS: f64 = 20_000.0;
/// How long the presentation must sit unchanged before it saves by itself (milliseconds).
const QUIET_MS: f64 = 2000.0;
/// How long after a failed save it is tried again (milliseconds).
const RETRY_MS: f64 = 15_000.0;
/// The home screen's preview picture: the first slide, this wide (the server takes up to 1440 x 960).
const THUMB_W: f64 = 720.0;

thread_local! {
    static CURRENT: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

/// The page is being left (tab closed or hidden, back to Drive): a preview picture still waiting
/// for its 30 s is sent now (card 266). Nothing waiting, or its picture not drawn: nothing sent.
pub fn flush_thumb() {
    let state = CURRENT.with(|c| c.borrow().clone());
    let Some(state) = state else { return };
    let id = {
        let s = state.borrow();
        let saved = !(s.saves.unsaved() || s.dirty);
        if s.view_only || !saved || !s.thumb_hold.as_ref().is_some_and(|h| h.0 == s.version) {
            return;
        }
        s.id.clone()
    };
    if let Some(id) = id
        && state.borrow_mut().thumb.take(now(), true)
    {
        send_held_state(&state, &id);
    }
}

/// Sends the kept picture (the version it was drawn for is in the address).
fn send_held_state(state: &Rc<RefCell<State>>, id: &str) {
    let Some((version, png)) = state.borrow().thumb_hold.clone() else { return };
    let url = api(&format!("api/files/{id}/thumb?version={}", enc(&version)));
    wasm_bindgen_futures::spawn_local(async move {
        // 409: a newer save got there first; its own picture follows.
        match put_kept(&url, &png).await {
            Ok(200 | 409) => {}
            Ok(code) => log::warn!("preview picture not kept: status {code}"),
            Err(e) => log::warn!("preview picture not sent: {e}"),
        }
    });
}

/// A preview picture's PUT; `keepalive` lets the browser finish it while the page is being left.
async fn put_kept(url: &str, png: &[u8]) -> Result<u16, String> {
    let init = web_sys::RequestInit::new();
    init.set_method("PUT");
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let _ = js_sys::Reflect::set(&init, &"keepalive".into(), &true.into());
    init.set_body(&js_sys::Uint8Array::from(png).into());
    let req = web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{e:?}"))?;
    let window = web_sys::window().ok_or("no window")?;
    let resp: web_sys::Response = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|_| "the network request failed".to_string())?
        .dyn_into()
        .map_err(|_| "bad reply")?;
    Ok(resp.status())
}

/// Whether something is not on the server yet: a save on its way, waiting, or one that failed.
pub fn unsaved() -> bool {
    CURRENT.with(|c| {
        c.borrow().as_ref().is_some_and(|s| {
            let s = s.borrow();
            s.saves.unsaved() || s.dirty
        })
    })
}

#[derive(Default)]
struct State {
    /// The server's id for the file; `None` until a new presentation is made.
    id: Option<String>,
    /// File › New (card 293 S9): the folders and files the popup's Save in / name check use, and
    /// the server's answer waiting for the popup: (id, name, a tab was opened) or the words.
    new_listing: Option<(Vec<String>, Vec<(String, String)>)>,
    new_result: Option<Result<(String, String, bool), String>>,
    folder: String,
    /// The file's version on disk, as the server last told us.
    version: String,
    /// The file's name on the server.
    name: String,
    /// The saves: on its way, the newest waiting, one failed (card 329: [`SaveQueue`]).
    saves: SaveQueue,
    saved: Saved,
    /// Messages for the status line, and the newest one for the title row.
    news: Vec<String>,
    notice: Option<(String, f64)>,
    /// When the presentation was first seen changed since the last save (ms).
    dirty_since: Option<f64>,
    /// The presentation has unsaved changes (for the leave-page guard).
    dirty: bool,
    /// The signed-in person's name, until the page signs comments with it.
    author: Option<String>,
    /// Who is signed in: name, username, avatar colour (for the account button).
    me: Option<(String, String, String)>,
    view_only: bool,
    /// Card 177 B4: the folder is being moved (read-only, band shown); asked again every 10 s only meanwhile.
    moving: bool,
    /// Card 303: the role is asked again every 10 s while the tab is shown, and at once when a
    /// save is refused, so a demotion or removal turns the open presentation read-only.
    watch: starbase_design::role_watch::RoleWatch,
    /// Inside a shared drive, why it is read-only ("You are a Viewer in Team").
    view_reason: Option<String>,
    /// Typing on screen the server never kept (the role changed first): said until the page is
    /// left; `lost_checked`: looked for once, when it turned read-only.
    lost: Option<String>,
    lost_checked: bool,
    /// The server says this person may only comment (or view): Share is greyed for them.
    cannot_change: bool,
    /// Files read from the server, waiting to open in the app on the next frame.
    opened: Vec<(String, Vec<u8>)>,
    /// When the first-slide preview picture is due (ms), and when the last one went.
    thumb: starbase_design::thumb::ThumbPlan,
    /// The picture drawn for the saved version, kept so leaving the page can send it without a
    /// frame (card 266).
    thumb_hold: Option<(String, Vec<u8>)>,
}

#[derive(Clone)]
pub struct Link {
    state: Rc<RefCell<State>>,
    ctx: egui::Context,
    /// The Share and Version history dialogs.
    dialogs: Rc<RefCell<(crate::share::Share, crate::history_web::Panel, crate::dialogs::Pick)>>,
}

fn query_param(key: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(key)
}

/// The server's address for `path` (`api/…`): Starbase Slides sits in `slides/` beside the home page.
pub(crate) fn api(path: &str) -> String {
    format!("../{path}")
}

pub(crate) fn enc(s: &str) -> String {
    js_sys::encode_uri_component(s).as_string().unwrap_or_default()
}

fn now() -> f64 {
    js_sys::Date::now()
}

/// Whether a saved file is the presentation itself (a PowerPoint package) rather than an export.
pub fn is_presentation(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".pptx", ".potx", ".ppsx"].iter().any(|e| lower.ends_with(e))
}

impl Link {
    /// The link for this page, or `None` when it wasn't opened from the home screen.
    pub fn detect(ctx: egui::Context) -> Option<Self> {
        let id = query_param("file").filter(|s| !s.is_empty());
        if id.is_none() {
            // An old `?new=1[&folder=F]` link or bookmark: Drive's New popup for a presentation.
            let search = web_sys::window().and_then(|w| w.location().search().ok()).unwrap_or_default();
            if let Some(q) = starbase_design::ui::editor_new::old_new_redirect(&search, "slides")
                && let Some(w) = web_sys::window()
            {
                let _ = w.location().replace(&format!("../{q}"));
            }
            return None;
        }
        let folder = query_param("folder").unwrap_or_default();
        let state = Rc::new(RefCell::new(State { id, folder, ..Default::default() }));
        CURRENT.with(|c| *c.borrow_mut() = Some(state.clone()));
        let link = Self { state, ctx, dialogs: Rc::default() };
        link.ask_who();
        Some(link)
    }

    fn ask_who(&self) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok((200, _, body)) = fetch("GET", &api("api/info"), None, None).await {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                if let Some(me) = crate::who::from_info(&v) {
                    let mut st = link.state.borrow_mut();
                    st.author = Some(me.author);
                    st.me = Some((me.name, me.username, me.colour));
                    drop(st);
                    link.ctx.request_repaint();
                }
            }
        });
    }

    fn ask_role(&self, id: &str) {
        let link = self.clone();
        let url = api(&format!("api/files/{id}/sharing"));
        link.state.borrow_mut().watch.begin();
        wasm_bindgen_futures::spawn_local(async move {
            let got = fetch("GET", &url, None, None).await;
            // Card 424: somebody else is signed in on this browser now. What they may do with the
            // presentation is not this page's: a failed ask, asked again.
            let got =
                got.and_then(|r| if starbase_design::page_person::answered_other(&r.1) { Err("answered to somebody else".into()) } else { Ok(r) });
            let ok = matches!(got, Ok((200 | 403 | 404, ..)));
            link.state.borrow_mut().watch.answered(now(), ok);
            // Card 303: taken away from this presentation while it is open: read-only, and said so.
            // The view_only read is its own statement: a borrow inside an `if let` chain lives
            // through the block, and the borrow_mut below would panic (frozen app).
            let was_view_only = link.state.borrow().view_only;
            if let Ok((code @ (403 | 404), _, body)) = &got
                && !was_view_only
            {
                link.state.borrow_mut().view_only = true;
                link.fail(&format!("You can't open this presentation any more ({})", reason(*code, body)));
                link.ctx.request_repaint();
            }
            if let Ok((200, _, body)) = got {
                let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                let you = v["you"].as_str().unwrap_or("view");
                link.state.borrow_mut().moving = v["moving"].as_bool().unwrap_or(false);
                let was = link.state.borrow().view_only;
                if !was && !starbase_design::Role::or_viewer(Some(you)).can_edit() {
                    link.state.borrow_mut().view_only = true;
                    // In a shared drive, say which one, as Docs and Sheets do (a failed read keeps
                    // plain "View only").
                    if starbase_design::drive_reason::drive_id(&v).is_some() {
                        let drives = match fetch("GET", &api("api/drives"), None, None).await {
                            Ok((200, _, b)) => serde_json::from_slice::<serde_json::Value>(&b).ok(),
                            _ => None,
                        };
                        let text = starbase_design::drive_reason::reason(&v, drives.as_ref());
                        link.state.borrow_mut().view_reason = starbase_design::drive_reason::why_line(&text);
                    }
                }
                link.state.borrow_mut().cannot_change = !starbase_design::share_rule::can_share(you);
                link.ctx.request_repaint();
            }
        });
    }

    /// A presentation without a preview picture (made elsewhere, or never pictured) gets one now.
    fn ask_thumb(&self, id: &str) {
        let link = self.clone();
        let url = api(&format!("api/files/{id}/thumb"));
        wasm_bindgen_futures::spawn_local(async move {
            if let Ok((404, ..)) = fetch("GET", &url, None, None).await {
                link.state.borrow_mut().thumb.ask_now(now());
                link.ctx.request_repaint();
            }
        });
    }

    /// Draws the preview picture (the first slide) once everything is saved (from what is open,
    /// which then matches the version the server has) and sends it once it is due. A picture still
    /// waiting when the page is left goes at once ([`flush_thumb`]).
    fn maybe_thumb(&self, app: &SlideApp, ctx: &egui::Context, t: f64) {
        let (id, version) = {
            let s = self.state.borrow();
            if !s.thumb.pending() || s.view_only {
                return;
            }
            if s.saves.unsaved() || s.dirty {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
                return;
            }
            match &s.id {
                Some(id) if !s.version.is_empty() => (id.clone(), s.version.clone()),
                _ => return,
            }
        };
        if self.state.borrow().thumb_hold.as_ref().is_none_or(|h| h.0 != version) {
            let Some(doc) = app.session.active().map(|d| d.doc.clone()) else { return };
            if doc.slides.is_empty() {
                return;
            }
            let scale = THUMB_W / doc.slide_size.width.max(1.0);
            let png = deckcraft_render::render_slide(&doc, 0, &deckcraft_render::RenderOpts { scale, ..Default::default() }).to_png();
            if png.is_empty() {
                return;
            }
            self.state.borrow_mut().thumb_hold = Some((version, png));
        }
        if self.state.borrow_mut().thumb.take(t, false) {
            send_held_state(&self.state, &id);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// Saves go to the server as .pptx; exports still download (`download` stays the browser's).
    pub fn connect(&self, services: &mut Services) {
        let link = self.clone();
        services.host_save = Some(Box::new(move |name: &str, bytes: &[u8], _save_as: bool| {
            if is_presentation(name) {
                link.save(bytes.to_vec());
                return Ok(());
            }
            if name.to_lowercase().ends_with(".deckcraft") {
                return Err(
                    "Starbase keeps presentations as PowerPoint files (.pptx), so this one is saved as .pptx. Other formats: File › Download.".into(),
                );
            }
            Err(format!("{name} isn't a presentation file"))
        }));
    }

    /// Reads the presentation from the server and queues it to open.
    pub fn open(&self, _app: &mut SlideApp) {
        let link = self.clone();
        let Some(id) = self.id() else { return };
        wasm_bindgen_futures::spawn_local(async move { link.read(&id).await });
    }

    async fn read(&self, id: &str) {
        match fetch("GET", &api(&format!("api/files/{id}")), None, None).await {
            Ok((200, headers, bytes)) => {
                let name = header(&headers, "X-File-Name")
                    .map(|n| serde_json::from_str::<String>(&n).unwrap_or(n))
                    .unwrap_or_else(|| "Presentation.pptx".into());
                let folder = header(&headers, "X-Folder").map(|n| serde_json::from_str::<String>(&n).unwrap_or(n)).unwrap_or_default();
                {
                    let mut s = self.state.borrow_mut();
                    s.version = header(&headers, "ETag").unwrap_or_default();
                    s.name = name.clone();
                    s.folder = folder;
                    s.opened.push((name.clone(), bytes));
                }
                set_title(&name);
                self.ask_role(id);
                self.ask_thumb(id);
            }
            Ok((401, ..)) => sign_in_and_return(),
            Ok((code, _, body)) => {
                self.state.borrow_mut().view_only = true;
                self.fail(&format!("Couldn't open the presentation ({})", reason(code, &body)));
            }
            Err(e) => self.fail(&format!("Couldn't reach the server: {e}")),
        }
        self.ctx.request_repaint();
    }

    pub fn id(&self) -> Option<String> {
        self.state.borrow().id.clone()
    }

    /// Card 310: the folder icon follows the open file (the shared driver sends its own calls on
    /// the web); a move the server made comes back here, so the next save is a PUT to the same id
    /// with the new version, never a copy.
    pub fn place_sync(&self, _ctx: &egui::Context, app: &str) {
        use starbase_design::ui::place_move as pm;
        let (file, me) = {
            let s = self.state.borrow();
            let me = s.me.as_ref().map(|m| m.1.clone()).unwrap_or_default();
            (s.id.clone().map(|id| (id, s.name.clone(), s.folder.clone())), me)
        };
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

    /// Every frame, before DeckCraft's: open what the server sent, sign comments with the
    /// signed-in person's name, show news.
    pub fn before(&self, app: &mut SlideApp) {
        // Version history: an older version shown read only, or back to the file as it is now.
        let shows = self.dialogs.borrow_mut().1.take_show();
        for show in shows {
            match show {
                crate::history_web::Show::Version(bytes) => {
                    let name = self.name();
                    app.open_from_host(Some(&name), &bytes);
                }
                crate::history_web::Show::Current => {
                    if let Some(id) = self.id() {
                        let link = self.clone();
                        wasm_bindgen_futures::spawn_local(async move { link.read(&id).await });
                    }
                }
            }
        }
        let opened = std::mem::take(&mut self.state.borrow_mut().opened);
        for (name, bytes) in opened {
            app.open_from_host(Some(&name), &bytes);
        }
        // The signed-in person's name signs new comments, as `?author=` does in host mode.
        let author = self.state.borrow_mut().author.take();
        if let Some(author) = author {
            crate::host::Bridge::set_author(app, &author);
        }
        let news = std::mem::take(&mut self.state.borrow_mut().news);
        for msg in news {
            let mut s = self.state.borrow_mut();
            if s.saved != Saved::Failed(msg.clone()) {
                s.notice = Some((msg.clone(), now()));
            }
            drop(s);
            app.set_status(msg);
        }
    }

    /// Every frame, after DeckCraft's: the save made by itself once the presentation has been
    /// left alone for a moment, and failed saves tried again.
    pub fn tick(&self, app: &mut SlideApp, ctx: &egui::Context) {
        let t = now();
        // Card 177 B4 (a folder move) and card 303 (a role change): the role is asked again every
        // 10 s while the tab is shown, and at once after a refused save.
        let ask = {
            let mut s = self.state.borrow_mut();
            let hidden = web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden());
            let ask = s.id.is_some() && s.watch.due(t, hidden);
            if let Some(ms) = s.watch.wait(t) {
                ctx.request_repaint_after(std::time::Duration::from_millis(ms as u64 + 50));
            }
            ask
        };
        // `self.id()`, not `self.state.borrow()` in the chain: that borrow would last through the
        // block, and ask_role's borrow_mut would panic and freeze the app 10 s after opening.
        if ask && let Some(id) = self.id() {
            self.ask_role(&id);
        }
        let again = {
            // Review M1: while a preview is open or a folder move runs, `save` would drop the bytes;
            // keep the retry queued until the page can save again.
            let blocked = self.view_only_now();
            let mut s = self.state.borrow_mut();
            let due = s.saves.take_due_unless(t, RETRY_MS, blocked);
            if due.is_none() && s.saves.retrying() {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            due
        };
        if let Some(bytes) = again {
            self.save(bytes);
        }
        let dirty = app.session.documents().iter().any(|d| d.is_dirty());
        {
            let mut s = self.state.borrow_mut();
            // Card 303: turned read-only with typing on screen the server never kept: said once.
            if s.view_only && !s.lost_checked {
                s.lost_checked = true;
                if dirty || matches!(s.saved, Saved::Failed(_)) {
                    s.lost = Some(starbase_design::role_watch::NOT_SAVED.to_string());
                }
            }
            s.dirty = dirty && !s.view_only;
        }
        self.maybe_thumb(app, ctx, t);
        let mut s = self.state.borrow_mut();
        if !dirty || s.view_only || s.id.is_none() || self.dialogs.borrow().1.previewing() || app.show.is_some() {
            s.dirty_since = None;
            return;
        }
        let since = *s.dirty_since.get_or_insert(t);
        drop(s);
        if t - since >= QUIET_MS && !ctx.input(|i| i.pointer.any_down()) {
            self.state.borrow_mut().dirty_since = None;
            if let Err(e) = app.run("file.save", json!({})) {
                self.news(format!("Not saved: {e}"));
            }
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn news(&self, msg: String) {
        self.state.borrow_mut().news.push(msg);
        self.ctx.request_repaint();
    }

    fn fail(&self, msg: &str) {
        let mut s = self.state.borrow_mut();
        s.saved = Saved::Failed(msg.to_string());
        s.news.push(msg.to_string());
    }

    fn save(&self, bytes: Vec<u8>) {
        if self.view_only_now() {
            self.news("You can view this presentation but not change it, so nothing is saved.".to_string());
            return;
        }
        let bytes = {
            let mut s = self.state.borrow_mut();
            s.saved = Saved::Saving;
            match s.saves.queue(bytes) {
                Some(b) => b,
                None => return,
            }
        };
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let mut next = Some(bytes);
            while let Some(bytes) = next.take() {
                let r = link.send(bytes).await;
                next = link.state.borrow_mut().saves.answered(r, now());
            }
            let mut s = link.state.borrow_mut();
            if s.saved == Saved::Saving {
                s.saved = Saved::Done;
            }
            drop(s);
            link.ctx.request_repaint();
        });
    }

    fn view_only_now(&self) -> bool {
        let s = self.state.borrow();
        s.view_only || s.moving || self.dialogs.borrow().1.previewing()
    }

    /// One save: the file itself, or (changed elsewhere) a kept copy. A failed save hands its
    /// bytes back, to try again.
    async fn send(&self, bytes: Vec<u8>) -> Result<(), Vec<u8>> {
        let (id, version, name, folder) = {
            let s = self.state.borrow();
            (s.id.clone(), s.version.clone(), s.name.clone(), s.folder.clone())
        };
        let Some(id) = id else {
            self.fail("Not saved: the presentation isn't on the server yet");
            return Err(bytes);
        };
        // Saving over a server file must name the version it was opened at (the server refuses
        // otherwise, and a retry cannot help): say so instead of sending it without.
        if version.is_empty() {
            self.fail("Not saved: this presentation's version is unknown, so saving could overwrite someone else's changes. Open it again from the home screen.");
            return Ok(());
        }
        let why = match fetch("PUT", &api(&format!("api/files/{id}")), Some(&version), Some(&bytes)).await {
            Ok((200 | 201, _, body)) => {
                self.took(&body);
                return Ok(());
            }
            Ok((409, ..)) => {
                let (stem, ext) = split(&name);
                let copy = format!("{stem} (conflicted copy){ext}");
                match self.create(&folder, &copy, &bytes).await {
                    Ok((201 | 200, _, body)) => {
                        self.took(&body);
                        let shown = self.name();
                        self.news(format!(
                            "Someone else changed \"{name}\" while you were editing. Their version is untouched; yours is kept as \"{shown}\", which is open now."
                        ));
                        return Ok(());
                    }
                    Ok((code, _, body)) => format!("Not saved: the file changed elsewhere and a copy couldn't be made ({})", reason(code, &body)),
                    Err(e) => format!("Not saved: {e}"),
                }
            }
            Ok((401, ..)) => "Not saved: you're signed out. Sign in on the home screen in another tab".to_string(),
            // Card 303: the role may have changed: it is asked at once, and a demotion or removal
            // turns the presentation read-only.
            Ok((403, _, body)) => {
                self.fail(&format!("Not saved ({}).", reason(403, &body)));
                self.state.borrow_mut().watch.now();
                self.ctx.request_repaint();
                return Ok(());
            }
            Ok((code, _, body)) => format!("Not saved ({})", reason(code, &body)),
            Err(e) => format!("Not saved: couldn't reach the server ({e})"),
        };
        self.fail(&format!("{why}. Trying again by itself; keep this tab open."));
        Err(bytes)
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
        if let Some(id) = v.get("id").and_then(|x| x.as_str())
            && s.id.as_deref() != Some(id)
        {
            s.id = Some(id.to_string());
            if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
                let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&format!("?file={id}")));
            }
        }
        s.thumb.after_save(now());
        if let Saved::Failed(_) = s.saved {
            s.saved = Saved::Saving;
        }
        let name = s.name.clone();
        drop(s);
        set_title(&name);
    }
}

impl crate::shell::Drive for Link {
    fn follow_place(&self, ctx: &egui::Context) {
        self.place_sync(ctx, "slides");
    }
    fn file_id(&self) -> Option<String> {
        self.id()
    }

    fn share(&self) {
        if let Some(id) = self.id() {
            let name = self.name();
            let me = self.state.borrow().me.as_ref().map(|m| m.1.clone()).unwrap_or_default();
            self.dialogs.borrow_mut().0.start(&id, &name, &me, &self.ctx);
        }
    }

    fn history(&self) {
        if let Some(id) = self.id() {
            self.dialogs.borrow_mut().1.start(&id, &self.ctx);
        }
    }

    fn history_open(&self) -> bool {
        self.dialogs.borrow().1.is_open()
    }

    fn history_panel(&self, ctx: &egui::Context, look: &starbase_design::ui::Look, area: egui::Rect) -> Vec<(String, egui::Rect)> {
        self.dialogs.borrow_mut().1.ui(ctx, look, area)
    }

    fn history_room(&self, ui: &mut egui::Ui) -> egui::Rect {
        self.dialogs.borrow().1.reserve(ui)
    }

    fn history_snapshot(&self) -> String {
        self.dialogs.borrow().1.snapshot()
    }

    fn notice_snapshot(&self) -> String {
        self.dialogs.borrow().0.notice_state().to_string()
    }

    fn dialogs(&self, ctx: &egui::Context) {
        let mut d = self.dialogs.borrow_mut();
        d.0.ui(ctx);
        let on_server = self.state.borrow().me.is_some();
        d.0.notices(ctx, on_server);
        d.2.ui(ctx);
    }

    fn pick_image(&self) {
        self.dialogs.borrow_mut().2.start(&self.ctx);
    }

    fn take_picture(&self) -> Option<(String, Vec<u8>)> {
        self.dialogs.borrow().2.take()
    }

    fn picking(&self) -> bool {
        self.dialogs.borrow().2.is_open()
    }

    fn name(&self) -> String {
        self.state.borrow().name.clone()
    }

    fn saved(&self) -> Saved {
        self.state.borrow().saved.clone()
    }

    fn notice(&self) -> Option<String> {
        let s = self.state.borrow();
        if let Some(lost) = &s.lost {
            return Some(lost.clone());
        }
        s.notice.as_ref().filter(|(_, at)| now() - at < NOTICE_MS).map(|(m, _)| m.clone())
    }

    fn view_only(&self) -> bool {
        // An older version on screen is read only (card 151), and so is a file being moved (card 177).
        let s = self.state.borrow();
        s.view_only || s.moving || self.dialogs.borrow().1.previewing()
    }

    fn moving(&self) -> bool {
        self.state.borrow().moving
    }

    fn view_reason(&self) -> Option<String> {
        self.state.borrow().view_reason.clone()
    }

    fn can_change(&self) -> bool {
        let s = self.state.borrow();
        !s.view_only && !s.cannot_change
    }

    fn me(&self) -> Option<(String, String, String)> {
        self.state.borrow().me.clone()
    }

    fn home(&self) {
        let folder = self.state.borrow().folder.clone();
        go_home(&folder);
    }

    /// File › New presentation (card 293 S9): the popup's place, (this presentation's folder, the
    /// signed-in person's own folder), and the folder listing it needs, fetched now.
    fn new_place(&self) -> Option<(String, String)> {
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

    fn new_listing(&self) -> (Vec<String>, Vec<(String, String)>) {
        self.state.borrow().new_listing.clone().unwrap_or_default()
    }

    /// Create pressed: open the blank tab on the click itself (so the browser allows it), make the
    /// file on the server, then point that tab at it. The tab belongs to this request alone.
    fn create_in_new_tab(&self, ask: starbase_design::ui::new_dialog::NewAsk) {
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

    fn take_new_result(&self) -> Option<Result<(String, String, bool), String>> {
        self.state.borrow_mut().new_result.take()
    }

    fn open_file_tab(&self, id: &str) {
        if let Some(w) = web_sys::window() {
            let path = w.location().pathname().unwrap_or_default();
            let _ = w.open_with_url_and_target(&format!("{path}?file={id}"), "_blank");
        }
    }

    fn rename(&self, stem: &str) {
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
}

fn split(name: &str) -> (String, String) {
    match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), ".pptx".to_string()),
    }
}

fn set_title(name: &str) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        doc.set_title(&format!("{stem} - Starbase Slides"));
    }
}

/// Not signed in: the home screen's sign-in page, which brings the person back to this link
/// (`?next=`, as Docs does) instead of leaving them on the file list.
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
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
    if let Some(v) = if_match.filter(|v| !v.is_empty()) {
        headers.set("If-Match", v).map_err(|e| format!("{e:?}"))?;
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
