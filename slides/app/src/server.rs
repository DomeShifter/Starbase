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
//!   new file beside it, "<name> (conflicted copy).pptx" (or in the person's own files, when they
//!   can't add any there), and the page carries on with that copy.
//! - Read again (Version history, Restore): never over unsaved work, and a save still waiting goes
//!   with the version it was made on (card 417: the rules are in `savequeue.rs`).
//! - Not signed in (401): the page goes to the home screen's sign-in, which comes back to this link.
//! - Exports (PDF, pictures, outlines) still download in the browser.
//!
//! The page saves by itself ([`Link::tick`]) a couple of seconds after the last change, and the
//! title row shows "Saving…" / "Saved to Starbase". A failed save is tried again by itself
//! ([`saves`]); leaving the page asks first while anything is not yet on the server.

use crate::make_copy::{self, MakeCopy};
use crate::savequeue::{
    Answer, Copied, Go, Next, Page, Save, Saves, Step, back_to_file, copied, may_save, may_show, next, next_step, saves, typed_too_early,
};
use starbase_design::browser_file::{
    FOREIGN, MadeCopy, enc, go_home, header, home_address, keep_copy, new_file, no_answer, now, ours, put_kept, query_param, read_answer, reason,
    restored_words, said, set_title, sign_in_and_return, tells_role, tells_who,
};
pub(crate) use starbase_design::browser_file::{api, fetch};
use starbase_design::save::Reply;
use starbase_design::save_rules::{conflicted_copy, restored_place, split_or, take_place};
use starbase_design::saved::{Facts, LastSave};
use starbase_design::to_bin;
use starbase_design::ui::not_open::{SOMEBODY_ELSE, Why};
use std::cell::RefCell;
use std::rc::Rc;

use deckcraft_ui_egui::{Services, SlideApp};
use serde_json::json;
use starbase_design::own_doc::{NOT_THIS_FILE, ONE_HERE, Own, READ_AGAIN, Turn};

use crate::shell::{Drive as _, Saved};
use crate::waiting::{NOT_OPEN, NoFile, SIGN_AFTER_MS};

/// How long a message stays in the title row (milliseconds).
const NOTICE_MS: f64 = 20_000.0;
/// How long the presentation must sit unchanged before it saves by itself (milliseconds).
const QUIET_MS: f64 = 2000.0;
/// How long after a failed read of the current file (back from an older version) it is read again.
const REREAD_MS: f64 = 5_000.0;
/// How long the way back may take before the person is told.
const SLOW_MS: f64 = 8_000.0;
const TRYING: &str = "Trying again by itself; keep this tab open.";
const VIEW_ONLY: &str = "You can view this presentation but not change it, so nothing is saved.";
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
        send_held_state(&state, &id, true);
    }
}

/// Sends the kept picture (the version it was drawn for is in the address).
fn send_held_state(state: &Rc<RefCell<State>>, id: &str, leaving: bool) {
    let Some((version, png)) = state.borrow().thumb_hold.clone() else { return };
    let url = api(&format!("api/files/{id}/thumb?version={}", enc(&version)));
    wasm_bindgen_futures::spawn_local(async move {
        // 409: a newer save got there first; its own picture follows.
        match put_kept(&url, &png, leaving).await {
            Ok(200 | 409) => {}
            Ok(code) => log::warn!("preview picture not kept: status {code}"),
            Err(e) => log::warn!("preview picture not sent: {e}"),
        }
    });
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

/// A file read from the server, waiting for the next frame.
struct Opened {
    name: String,
    folder: String,
    version: String,
    last: Option<LastSave>,
    bytes: Vec<u8>,
    /// [`State::cycle`] and [`State::version`] when the read began.
    cycle: u64,
    base: String,
}

/// The way back to the file, while [`Page::Returning`] (times in ms); `since` also counts the first read.
#[derive(Default)]
struct Return {
    since: f64,
    /// The file was asked for: never again before that read has failed, and no sooner than `next`.
    reading: bool,
    next: f64,
    /// The person was told that it takes long, or that a read failed.
    told: bool,
    /// The newest message about the way back: gone once the file is there.
    said: Option<String>,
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
    /// The server said that it has no accounts (sign-in switched off).
    no_accounts: bool,
    /// The saves: on its way, the newest waiting, one failed (card 329: [`Saves`]).
    saves: Saves,
    saved: Saved,
    /// When the file was last saved and by whom, and why a save was not taken.
    facts: Facts,
    /// Why the file could not be opened, while it never was (card 647).
    absent: Option<Why>,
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
    opened: Vec<Opened>,
    /// What is on the page (card 417); `cycle` counts its changes, so a read begun before one is
    /// not shown after it.
    page: Page,
    cycle: u64,
    back: Return,
    /// Card 458: which of the engine's presentations is the file's.
    own: Own,
    /// Move to bin (card 679), and how often what was typed went into a copy beside the file.
    to_bin: to_bin::ToBin,
    copies: u32,
    /// Make a copy (card 639), and a copy waiting to be offered on the bar: id, name, newer than the page.
    copy: MakeCopy,
    copied: Option<(String, String, bool)>,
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
        let state =
            Rc::new(RefCell::new(State { id, folder, saves: saves(), back: Return { since: now(), ..Return::default() }, ..Default::default() }));
        CURRENT.with(|c| *c.borrow_mut() = Some(state.clone()));
        let link = Self { state, ctx, dialogs: Rc::default() };
        link.ask_who();
        Some(link)
    }

    fn ask_who(&self) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let ask = || async {
                let (_, _, body) = fetch("GET", &api("api/info"), None, None).await.ok().filter(|r| r.0 == 200)?;
                serde_json::from_slice(&body).ok().filter(tells_who)
            };
            let v: serde_json::Value = starbase_design::reconnect::until_answered(ask).await;
            let mut st = link.state.borrow_mut();
            st.no_accounts = v["auth"] == false;
            if let Some(me) = crate::who::from_info(&v) {
                st.author = Some(me.author);
                st.me = Some((me.name, me.username, me.colour));
            }
            drop(st);
            link.ctx.request_repaint();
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
            let got = got.and_then(|r| match () {
                () if starbase_design::page_person::answered_other(&r.1) => Err("answered to somebody else".into()),
                () if !tells_role(r.0, &r.2) => Err(FOREIGN.into()),
                () => Ok(r),
            });
            let ok = matches!(got, Ok((200 | 403 | 404, ..)));
            {
                let mut s = link.state.borrow_mut();
                s.watch.answered(now(), ok);
                if ok {
                    let could_change = !s.view_only;
                    s.facts.asked(matches!(got, Ok((200, ..))), could_change);
                }
            }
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
            if !s.thumb.pending() || s.view_only || s.page != Page::Live || !s.own.may_save() {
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
            send_held_state(&self.state, &id, false);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    /// Saves go to the server as .pptx; exports still download (`download` stays the browser's).
    pub fn connect(&self, services: &mut Services) {
        let link = self.clone();
        services.host_save = Some(Box::new(move |name: &str, bytes: &[u8], _save_as: bool| {
            // Card 458: another presentation is never saved into this file, whoever asks.
            if !link.state.borrow().own.may_save() {
                return Err(NOT_THIS_FILE.into());
            }
            if is_presentation(name) {
                return link.save(bytes.to_vec());
            }
            if name.to_lowercase().ends_with(".deckcraft") {
                return Err(
                    "Starbase keeps presentations as PowerPoint files (.pptx), so this one is saved as .pptx. Other formats: File › Download.".into(),
                );
            }
            Err(format!("{name} isn't a presentation file"))
        }));
        // The engine's own Open would put the picked presentation beside this one: Open is Drive's.
        if let Some(mut pick) = services.open_async.take() {
            let link = self.clone();
            services.open_async =
                Some(Box::new(move |purpose: &str, request: u64| if purpose == "open" { link.home() } else { pick(purpose, request) }));
        }
    }

    /// The empty presentation the page starts with: it stays until the file is there, and is never
    /// saved over it.
    pub fn stands_in(&self, app: &SlideApp) {
        if let Some(uid) = crate::own::shown(app) {
            self.state.borrow_mut().own.stand_in(uid);
        }
    }

    /// Card 458: the presentation on the page is the file's own, before anything is saved and after
    /// every frame.
    pub fn keep_own(&self, app: &mut SlideApp) {
        let mut own = self.state.borrow().own;
        let turn = crate::own::keep(app, &mut own);
        let page = {
            let mut s = self.state.borrow_mut();
            s.own = own;
            s.page
        };
        match (turn, page) {
            (Turn::Ours, _) | (Turn::Gone, Page::Returning { .. } | Page::NotOpened) => {}
            (Turn::Back(_), _) => self.news(ONE_HERE.into()),
            (Turn::Gone, Page::Live | Page::Older { .. }) => {
                self.set_page(Page::Returning { restored: page.restored() });
                self.news(READ_AGAIN.into());
            }
        }
    }

    /// Reads the presentation from the server and queues it to open.
    pub fn open(&self, _app: &mut SlideApp) {
        let link = self.clone();
        let Some(id) = self.id() else { return };
        wasm_bindgen_futures::spawn_local(async move { link.read(&id).await });
    }

    async fn read(&self, id: &str) {
        let (cycle, base) = {
            let s = self.state.borrow();
            (s.cycle, s.version.clone())
        };
        match read_answer(fetch("GET", &api(&format!("api/files/{id}")), None, None).await, |h| header(h, "X-File-Name").is_some()) {
            Ok((200, headers, bytes)) => {
                let name = header(&headers, "X-File-Name")
                    .map(|n| serde_json::from_str::<String>(&n).unwrap_or(n))
                    .unwrap_or_else(|| "Presentation.pptx".into());
                let folder = header(&headers, "X-Folder").map(|n| serde_json::from_str::<String>(&n).unwrap_or(n)).unwrap_or_default();
                set_title(&name, "Slides");
                let version = header(&headers, "ETag").unwrap_or_default();
                let last = LastSave::from_header(header(&headers, starbase_design::saved::HEADER).as_deref());
                self.state.borrow_mut().opened.push(Opened { name, folder, version, last, bytes, cycle, base });
            }
            Ok((401, ..)) => self.signed_out(cycle),
            // Card 424: not this page's person was refused, but somebody else signed in meanwhile.
            Ok((403 | 404, headers, _)) if starbase_design::page_person::answered_other(&headers) => {
                let why = SOMEBODY_ELSE.trim_end_matches('.');
                if base.is_empty() {
                    self.state.borrow_mut().absent = Some(Why::SomebodyElse);
                    self.fail(why);
                } else {
                    self.not_read(cycle, why);
                }
            }
            Ok((code, _, body)) => {
                let why = format!("Couldn't open the presentation ({})", reason(code, &body));
                // Nothing opened yet, or it was taken away: read-only. Else (a server error) the
                // page keeps what it has.
                if base.is_empty() || matches!(code, 403 | 404) {
                    let mut s = self.state.borrow_mut();
                    s.view_only = true;
                    s.back.next = f64::INFINITY;
                    s.back.told = true;
                    s.absent = Some(Why::refused(code, &reason(code, &body)));
                    drop(s);
                    self.fail(&why);
                } else {
                    self.not_read(cycle, &why);
                }
            }
            Err(e) => {
                let why = no_answer("Couldn't open the presentation", &e);
                if base.is_empty() {
                    self.state.borrow_mut().absent = Some(Why::Away);
                    self.fail(&why);
                } else {
                    self.not_read(cycle, why.trim_end_matches('.'));
                }
            }
        }
        self.ctx.request_repaint();
    }

    /// Signed out while the file was read: to the sign-in page and back. Not while something is
    /// unsaved, which leaving would lose: then it is said, and read again after signing in elsewhere.
    fn signed_out(&self, cycle: u64) {
        if unsaved() {
            return self.not_read(cycle, "Couldn't open the presentation: you're signed out. Sign in on the home screen in another tab");
        }
        sign_in_and_return();
    }

    /// The current file could not be read: said, and on the way back from an older version read
    /// again soon.
    fn not_read(&self, cycle: u64, why: &str) {
        let mut s = self.state.borrow_mut();
        if s.cycle != cycle {
            return;
        }
        let again = matches!(s.page, Page::Returning { .. });
        if again {
            s.back.reading = false;
            s.back.next = now() + REREAD_MS;
            s.back.told = true;
        }
        drop(s);
        if again { self.way_back_news(format!("{why}. {TRYING}")) } else { self.news(why.to_string()) }
    }

    fn set_page(&self, page: Page) {
        let mut s = self.state.borrow_mut();
        if page == Page::Live && s.back.said.is_some() && s.notice.as_ref().map(|n| &n.0) == s.back.said.as_ref() {
            s.notice = None;
        }
        s.page = page;
        s.cycle += 1;
        s.back = Return { since: now(), ..Return::default() };
    }

    /// What is typed goes nowhere: the page is on its way back to the file ([`typed_too_early`]).
    pub fn holds_keys(&self) -> bool {
        let in_a_box = crate::waiting::in_own_box(&self.ctx);
        let s = self.state.borrow();
        typed_too_early(s.page, s.view_only, in_a_box)
    }

    /// Something was typed then: said, as it would otherwise look like lost typing.
    pub fn say_not_open(&self) {
        self.way_back_news(NOT_OPEN.to_string());
    }

    fn way_back_news(&self, msg: String) {
        self.state.borrow_mut().back.said = Some(msg.clone());
        self.news(msg);
    }

    /// Opens `bytes` in place of what is on the page, which is closed unless it has edits of its own
    /// that are not saved. False: they could not be opened, and the page is as it was.
    fn swap(&self, app: &mut SlideApp, name: &str, bytes: &[u8]) -> bool {
        let old = app.session.active().map(|d| (d.uid, d.is_dirty()));
        let mut own = self.state.borrow().own;
        if !crate::own::open(app, &mut own, name, bytes) {
            return false;
        }
        self.state.borrow_mut().own = own;
        crate::waiting::let_go(&self.ctx);
        let new = crate::own::shown(app);
        let at = |app: &SlideApp, uid| app.session.documents().iter().position(|d| Some(d.uid) == uid);
        if let Some((uid, dirty)) = old
            && (!dirty || self.state.borrow().page != Page::Live)
            && let Some(i) = at(app, Some(uid))
        {
            app.session.close_document(i);
            if let Some(i) = at(app, new) {
                app.session.set_active(i);
            }
        }
        true
    }

    /// Typing not handed over yet is saved before something else goes on the page. False: it could
    /// not be, so it must stay there (what a viewer types is never saved: nothing to wait for).
    fn save_typing(&self, app: &mut SlideApp) -> bool {
        let ours = {
            let s = self.state.borrow();
            s.page == Page::Live && !s.view_only && s.own.may_save()
        };
        if ours
            && app.session.active().is_some_and(|d| d.is_dirty())
            && let Err(e) = app.run("file.save", json!({}))
        {
            self.news(format!("Not saved: {e}"));
            return false;
        }
        true
    }

    /// What Version history asks for: an older version shown read only, or the file as it is now.
    fn show(&self, app: &mut SlideApp, show: crate::history_web::Show) {
        use crate::history_web::Show;
        match show {
            Show::Version(bytes) => {
                let name = self.name();
                if self.save_typing(app) && self.swap(app, &name, &bytes) {
                    let older = self.state.borrow().page.look();
                    self.set_page(older);
                } else {
                    self.dialogs.borrow_mut().1.not_shown();
                }
            }
            Show::Restored(file, folder) if self.restored(&file, folder.as_deref()) => {
                if self.save_typing(app) {
                    self.set_page(Page::Returning { restored: true });
                }
            }
            // Or the page has moved on to a copy, which that Restore did not change.
            Show::Current | Show::Restored(..) => {
                let go = {
                    let s = self.state.borrow();
                    back_to_file(s.page, s.dirty || s.saves.unsaved())
                };
                match go {
                    Go::Nothing => {}
                    // Shown only if nothing here is unsaved by then.
                    Go::ReadQuietly => self.open(app),
                    Go::Back(page) => self.set_page(page),
                }
            }
        }
    }

    /// The next step of the way back to the file.
    fn come_back(&self, app: &mut SlideApp, ctx: &egui::Context) {
        let t = now();
        let step = {
            let s = self.state.borrow();
            next_step(s.page, s.saves.busy(), s.saves.kept().is_some())
        };
        match step {
            Step::Nothing => return,
            Step::Wait => {}
            Step::PutAside => self.state.borrow_mut().saves.put_aside(true),
            Step::ShowKept => {
                let kept = self.state.borrow().saves.kept().cloned();
                let name = self.name();
                if let Some(save) = kept {
                    if self.swap(app, &name, &save.bytes) {
                        self.state.borrow_mut().version = save.base;
                        self.set_page(Page::Live);
                    } else {
                        self.state.borrow_mut().saves.put_aside(false);
                    }
                }
            }
            Step::Read => {
                let start = {
                    let mut s = self.state.borrow_mut();
                    let start = !s.back.reading && t >= s.back.next;
                    s.back.reading |= start;
                    start
                };
                if start {
                    self.open(app);
                }
            }
        }
        let slow = {
            let mut s = self.state.borrow_mut();
            let slow = matches!(s.page, Page::Returning { .. }) && !s.back.told && t - s.back.since >= SLOW_MS;
            s.back.told |= slow;
            slow
        };
        if slow {
            self.way_back_news(starbase_design::ui::new_dialog::SLOW.to_string());
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }

    /// A file the server sent goes on the page, unless that would lose something ([`may_show`]).
    fn show_opened(&self, app: &mut SlideApp, o: &Opened) {
        let dirty = app.session.active().is_some_and(|d| d.is_dirty());
        let first = {
            let s = self.state.borrow();
            let first = s.version.is_empty();
            let same = s.version == o.base;
            if s.cycle != o.cycle
                || !may_show(s.page, first, same, dirty || s.saves.unsaved())
                || (s.page == Page::Live && !first && o.version == s.version)
            {
                return;
            }
            first
        };
        if !self.swap(app, &o.name, &o.bytes) {
            if first && self.state.borrow().page == Page::Live {
                return self.not_opened(o);
            }
            return self.not_read(o.cycle, "Couldn't open the presentation");
        }
        {
            let mut s = self.state.borrow_mut();
            s.version = o.version.clone();
            if first {
                // An earlier read may have failed; nothing was saved before the file was here.
                s.saved = Saved::Nothing;
            }
            s.name = o.name.clone();
            s.folder = o.folder.clone();
            s.facts.opened(o.last.clone());
        }
        self.set_page(Page::Live);
        if let Some(id) = self.id() {
            self.ask_role(&id);
            self.ask_thumb(&id);
        }
    }

    /// The file is there but could not be opened: the empty page stands there and is not the file, so
    /// no version is known and nothing is saved ([`Self::stands_in`]). Said until it opens.
    fn not_opened(&self, o: &Opened) {
        {
            let mut s = self.state.borrow_mut();
            s.name = o.name.clone();
            s.folder = o.folder.clone();
            s.absent = Some(Why::Damaged);
        }
        self.fail("Couldn't open the presentation (the file is damaged, or isn't really a presentation)");
        if let Some(id) = self.id() {
            self.ask_role(&id);
        }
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
        self.keep_own(app);
        // Version history: an older version shown read only, or back to the file as it is now.
        let shows = self.dialogs.borrow_mut().1.take_show();
        for show in shows {
            self.show(app, show);
        }
        let failed = self.dialogs.borrow_mut().1.take_news();
        if let Some(e) = failed {
            self.news(e);
        }
        let opened = std::mem::take(&mut self.state.borrow_mut().opened);
        for o in opened {
            self.show_opened(app, &o);
        }
        let ctx = self.ctx.clone();
        self.come_back(app, &ctx);
        if let Some(id) = self.id() {
            self.dialogs.borrow_mut().1.follow(&id, &ctx);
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
        self.keep_own(app);
        // Card 661: who else has it open, and to them whether somebody is typing here.
        let (no_accounts, unsaved) = {
            let s = self.state.borrow();
            let dirty = app.session.documents().iter().any(|d| d.is_dirty());
            (s.no_accounts, !s.view_only && s.page == Page::Live && s.saves.editing(dirty))
        };
        starbase_design::here_line::tick(ctx, self.id().as_deref(), no_accounts, unsaved);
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
        let (again, aside) = {
            let mut s = self.state.borrow_mut();
            // A kept save waits for the end of a folder move, and for the way back to the file.
            let blocked = s.view_only || s.moving || matches!(s.page, Page::Returning { .. });
            // The network is back: a kept save doesn't wait out its pause.
            let woken = ctx.clone();
            let back = s.facts.back_online(starbase_design::saved::times_back_online(move || woken.request_repaint()));
            let due = s.saves.due(if back { f64::INFINITY } else { t / 1000.0 }, blocked);
            let aside = s.saves.take_aside(t / 1000.0);
            if due.is_some() {
                s.saved = Saved::Saving;
            }
            // Also with a refused save: a message in the title row still goes in time.
            if s.saves.retrying() || s.saves.refused() {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            (due, aside)
        };
        if let Some(save) = again {
            self.send_all(save);
        }
        if let Some((bytes, restored)) = aside {
            self.copy_aside(bytes, restored);
        }
        let dirty = app.session.documents().iter().any(|d| d.is_dirty());
        {
            let mut s = self.state.borrow_mut();
            // Card 303: turned read-only with typing on screen the server never kept: said once.
            if s.view_only && !s.lost_checked {
                s.lost_checked = true;
                if dirty || s.saves.unsaved() {
                    s.lost = Some(starbase_design::role_watch::NOT_SAVED.to_string());
                }
            }
            s.dirty = dirty && !s.view_only && s.page == Page::Live;
        }
        self.maybe_thumb(app, ctx, t);
        let mut s = self.state.borrow_mut();
        if !dirty || !may_save(s.page, s.view_only, s.moving) || !s.own.may_save() || s.id.is_none() || app.show.is_some() {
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

    /// Something to tell the person, in the title row.
    pub fn news(&self, msg: String) {
        self.state.borrow_mut().news.push(msg);
        self.ctx.request_repaint();
    }

    fn fail(&self, msg: &str) {
        let mut s = self.state.borrow_mut();
        s.saved = Saved::Failed(msg.to_string());
        s.news.push(msg.to_string());
    }

    /// Takes the page's content to save. An error: nothing was taken, so DeckCraft keeps the
    /// presentation unsaved.
    fn save(&self, bytes: Vec<u8>) -> Result<(), String> {
        let send = {
            let mut s = self.state.borrow_mut();
            if !may_save(s.page, s.view_only, s.moving) {
                let why = match s.page {
                    Page::Returning { .. } if !s.view_only => NOT_OPEN,
                    Page::Live if !s.view_only => starbase_design::ui::message_bar::MOVING_BAR,
                    _ => VIEW_ONLY,
                };
                s.notice = Some((why.to_string(), now()));
                return Err(why.to_string());
            }
            s.saved = Saved::Saving;
            let save = Save { bytes, base: s.version.clone(), made: Default::default() };
            s.saves.queue(save)
        };
        if let Some(save) = send {
            self.send_all(save);
        }
        Ok(())
    }

    /// Sends `save`, then whatever waited for it.
    fn send_all(&self, save: Save) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let mut next = Some(save);
            while let Some(save) = next.take() {
                let answer = link.send(&save).await;
                next = link.state.borrow_mut().saves.answered(save, answer, now() / 1000.0);
            }
            link.settle();
        });
    }

    /// "Saved" is shown only once nothing is left to save.
    fn settle(&self) {
        let mut s = self.state.borrow_mut();
        if s.saved == Saved::Saving && !s.saves.unsaved() {
            s.saved = Saved::Done;
        }
        drop(s);
        self.ctx.request_repaint();
    }

    /// Unsaved content that can't go on the page again (older than a Restore) becomes a copy.
    fn copy_aside(&self, bytes: Vec<u8>, restored: bool) {
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let name = link.name();
            let made = match link.keep_copy(&bytes).await {
                Ok(MadeCopy { words: copy, .. }) => {
                    link.news(if restored { restored_words(&name, &copy) } else { format!("Made {copy}") });
                    link.kept();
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
    async fn keep_copy(&self, bytes: &[u8]) -> Result<MadeCopy, String> {
        let (folder, (stem, ext)) = {
            let s = self.state.borrow();
            (s.folder.clone(), split_or(&s.name, ".pptx"))
        };
        keep_copy(&folder, &conflicted_copy(&stem, &ext), bytes).await?
    }

    /// Something was kept on the server: an earlier "Not saved" no longer stands.
    fn kept(&self) {
        let mut s = self.state.borrow_mut();
        if let Saved::Failed(_) = s.saved {
            s.saved = Saved::Saving;
        }
    }

    /// One save, over the version it was made on: the file itself, or (changed elsewhere) a kept copy.
    async fn send(&self, save: &Save) -> Answer {
        let (bytes, version) = (&save.bytes, &save.base);
        let (id, name) = {
            let s = self.state.borrow();
            (s.id.clone(), s.name.clone())
        };
        let Some(id) = id else {
            let why = "Not saved: the presentation isn't on the server yet";
            self.fail(why);
            return Answer::TryAgain(Reply::Failed(why.to_string()));
        };
        // Saving over a server file must name the version it was opened at (the server refuses
        // otherwise, and a retry cannot help): say so instead of sending it without.
        if version.is_empty() {
            self.fail("Not saved: this presentation's version is unknown, so saving could overwrite someone else's changes. Open it again from the home screen.");
            return Answer::Refused;
        }
        let put = fetch("PUT", &api(&format!("api/files/{id}")), Some(version), Some(bytes)).await;
        let (answer, body) = match ours(put.map(|(code, _, body)| (code, body)), &["version"]) {
            Ok((code, body)) => (Ok(code), body),
            Err(e) => (Err(e), Vec::new()),
        };
        let said = said(&answer, &body);
        if answer == Ok(409) {
            // Perhaps a folder move: asked at once, so the page says so.
            self.state.borrow_mut().watch.now();
        }
        let step = next(answer.clone(), &said, self.restoring());
        self.state.borrow_mut().facts.answered(&answer, &step, &said, false);
        if step.says_place() {
            let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            let State { id, folder, .. } = &mut *self.state.borrow_mut();
            take_place(None, v["folder"].as_str(), id, folder);
        }
        let why = match step {
            Next::Saved => return Answer::Stored(self.took(&body)),
            Next::AwaitRestore => return Answer::TryAgain(Reply::Changed),
            Next::KeepCopy => match self.keep_copy(bytes).await {
                Ok(MadeCopy { body, words: copy, .. }) => {
                    let kept = format!("Someone else changed \"{name}\" while you were editing. Their version is untouched; yours is kept as {copy}");
                    let how = copied(self.state.borrow().page, self.restoring());
                    // The page goes on with the copy only if that content is what is on it.
                    if how == Copied::Open {
                        let version = self.took(&body);
                        self.news(format!("{kept}, which is open now."));
                        return Answer::Stored(version);
                    }
                    self.kept();
                    self.state.borrow_mut().copies += 1;
                    self.news(if how == (Copied::Beside { restored: true }) { restored_words(&name, &copy) } else { format!("{kept}.") });
                    return Answer::Copied;
                }
                Err(why) => format!("Not saved: the file changed elsewhere and a copy couldn't be made ({why})"),
            },
            Next::SignedOut => "Not saved: you're signed out. Sign in on the home screen in another tab".to_string(),
            // Card 303: the role may have changed: it is asked at once, and a demotion or removal
            // turns the presentation read-only.
            Next::NotAllowed => {
                self.fail(&format!("Not saved ({said})."));
                self.state.borrow_mut().watch.now();
                self.ctx.request_repaint();
                return Answer::Refused;
            }
            // `savequeue::next` says it is offline in the words of a failed save, and nobody only comments.
            Next::TryAgain(why) | Next::Offline(why) => why,
            Next::KeepHere => said,
        };
        self.fail(&format!("{why}. {TRYING}"));
        Answer::TryAgain(Reply::Failed(why))
    }

    /// `file` was restored, and is in `folder` now. False: the page has moved on to another file.
    fn restored(&self, file: &str, folder: Option<&str>) -> bool {
        let State { id, folder: ours, .. } = &mut *self.state.borrow_mut();
        restored_place(file, folder, id.as_deref(), ours)
    }

    /// A Restore was asked for, and the file is not on its way back yet.
    fn restoring(&self) -> bool {
        self.id().is_some_and(|id| self.dialogs.borrow().1.restoring(&id))
    }

    /// A save's reply: the new version (returned), and the id and name for a new file.
    fn took(&self, body: &[u8]) -> String {
        let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
        let mut s = self.state.borrow_mut();
        if let Some(ver) = v.get("version").and_then(|x| x.as_str()) {
            s.version = ver.to_string();
        }
        s.facts.last = LastSave::from_answer(&v);
        if let Some(name) = v.get("name").and_then(|x| x.as_str()) {
            s.name = name.to_string();
        }
        // Where the file is now: the folder icon and a later copy follow.
        let State { id, folder, .. } = &mut *s;
        if take_place(v["id"].as_str(), v["folder"].as_str(), id, folder)
            && let Some(id) = &s.id
            && let Some(h) = web_sys::window().and_then(|w| w.history().ok())
        {
            let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&format!("?file={id}")));
        }
        s.thumb.after_save(now());
        if let Saved::Failed(_) = s.saved {
            s.saved = Saved::Saving;
        }
        let (name, version) = (s.name.clone(), s.version.clone());
        drop(s);
        set_title(&name, "Slides");
        version
    }
}

/// Move to bin (card 679): the steps are to_bin.rs in the design crate, the same as in Docs and Sheets.
impl Link {
    fn start_bin(&self, app: &mut SlideApp) {
        if self.state.borrow().version.is_empty() {
            return to_bin::say(&self.ctx, "This presentation isn't open yet, so it can't be moved to the bin here");
        }
        if !self.save_typing(app) {
            return; // it said why
        }
        let id = self.id().unwrap_or_default();
        let page = self.bin_page(app, &id);
        let s = self.state.borrow();
        let me = s.me.as_ref().map(|m| m.1.as_str());
        s.to_bin.begin(&self.ctx, page, to_bin::FILE_LIMIT_S, &s.folder, me, &api("api/files"));
    }

    fn bin_page<'a>(&self, app: &SlideApp, id: &'a str) -> to_bin::Page<'a> {
        let s = self.state.borrow();
        let saves = match &s.saved {
            Saved::Failed(why) if why.contains("couldn't reach the server") => to_bin::Saves::Offline,
            Saved::Failed(_) => to_bin::Saves::Failed,
            _ if s.saves.kept().is_some() => to_bin::Saves::Failed,
            _ if s.saves.unsaved() || app.session.documents().iter().any(|d| d.is_dirty()) => to_bin::Saves::Coming,
            _ => to_bin::Saves::Done,
        };
        to_bin::Page { id, saves, copies: s.copies, refused: 0 }
    }

    /// Every frame: the window over the slides while Move to bin runs, and what comes of it.
    fn step_bin(&self, app: &SlideApp, ctx: &egui::Context) {
        let steps = self.state.borrow().to_bin.clone();
        let id = self.id().unwrap_or_default();
        let home = home_address(&self.state.borrow().folder);
        let say = {
            let ctx = ctx.clone();
            move |words: String| to_bin::say(&ctx, &words)
        };
        let draw = |window| crate::shell::to_bin_window(ctx, window);
        steps.frame(ctx, self.bin_page(app, &id), draw, (&api("api/files"), &home), say, || {});
    }
}

/// Make a copy (card 639): the steps are `make_copy.rs`.
impl Link {
    fn start_copy(&self, app: &mut SlideApp) {
        let viewer = self.state.borrow().view_only;
        if !viewer && !self.save_typing(app) {
            return make_copy::say(&self.ctx, make_copy::FAILED);
        }
        let id = self.id().unwrap_or_default();
        let page = self.bin_page(app, &id);
        self.state.borrow().copy.start(self.ctx.input(|i| i.time), page, viewer);
        self.ctx.request_repaint();
    }

    /// Every frame: the window while it runs, and the request once everything typed is saved.
    fn step_copy(&self, app: &SlideApp, ctx: &egui::Context) {
        let steps = self.state.borrow().copy.clone();
        let id = self.id().unwrap_or_default();
        let Some((id, number)) = steps.frame(ctx, self.bin_page(app, &id), |w| crate::shell::copy_window(ctx, w)) else { return };
        // The version this page shows: the server says whether the copy has a newer one.
        let shown = self.state.borrow().version.clone();
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let got = fetch("POST", &api(&format!("api/files/{id}/copy")), Some(&shown), None).await;
            let heard = steps.answered(number, make_copy::answer(got.map(|(code, _, body)| (code, body))));
            if let Some(copied) = make_copy::show(&link.ctx, heard, open_tab) {
                link.state.borrow_mut().copied = Some(copied);
            }
            link.ctx.request_repaint();
        });
    }
}

/// Opens the file in a tab of its own; false when the browser blocks it.
fn open_tab(id: &str) -> bool {
    let Some(w) = web_sys::window() else { return false };
    let path = w.location().pathname().unwrap_or_default();
    w.open_with_url_and_target(&format!("{path}?file={id}"), "_blank").is_ok_and(|tab| tab.is_some())
}

impl crate::shell::Drive for Link {
    fn follow_place(&self, ctx: &egui::Context) {
        self.place_sync(ctx, "slides");
    }
    fn file_id(&self) -> Option<String> {
        self.id()
    }

    fn move_to_bin(&self, app: &mut SlideApp) {
        self.start_bin(app);
    }

    fn bin_ui(&self, app: &SlideApp, ctx: &egui::Context) {
        self.step_bin(app, ctx);
    }

    fn may_copy(&self) -> bool {
        let s = self.state.borrow();
        s.id.is_some() && make_copy::may(s.page, self.dialogs.borrow().1.previewing(), s.moving, &s.version)
    }

    fn make_copy(&self, app: &mut SlideApp) {
        self.start_copy(app);
    }

    fn copy_ui(&self, app: &SlideApp, ctx: &egui::Context) {
        self.step_copy(app, ctx);
    }

    fn take_copied(&self) -> Option<(String, String, bool)> {
        self.state.borrow_mut().copied.take()
    }

    fn say_not_binned(&self, words: &str) {
        to_bin::say(&self.ctx, words);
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
        // `page`: the file itself, an older version, or on the way back (card 417).
        let panel = self.dialogs.borrow().1.snapshot();
        let page = match self.state.borrow().page {
            Page::Live => "live",
            Page::Older { .. } => "older",
            Page::Returning { .. } => "returning",
            Page::NotOpened => "not opened",
        };
        format!("{},\"page\":\"{page}\"}}", panel.strip_suffix('}').unwrap_or("{"))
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

    fn facts(&self) -> Facts {
        self.state.borrow().facts.clone()
    }

    fn can_retry(&self) -> bool {
        let s = self.state.borrow();
        s.saves.kept().is_some() && !s.saves.refused() && may_save(s.page, s.view_only, s.moving)
    }

    fn retry_save(&self) {
        let save = {
            let mut s = self.state.borrow_mut();
            let blocked = !may_save(s.page, s.view_only, s.moving);
            let save = s.saves.due(f64::INFINITY, blocked);
            if save.is_some() {
                s.saved = Saved::Saving;
            }
            save
        };
        if let Some(save) = save {
            self.send_all(save);
        }
    }

    fn notice(&self) -> Option<String> {
        let s = self.state.borrow();
        if let Some(lost) = &s.lost {
            return Some(lost.clone());
        }
        // The file is not on the page, and why: the save state beside it only says "Can't save".
        if s.own.is_empty()
            && let Saved::Failed(why) = &s.saved
        {
            return Some(why.clone());
        }
        s.notice.as_ref().filter(|(_, at)| now() - at < NOTICE_MS).map(|(m, _)| m.clone())
    }

    fn no_file(&self) -> Option<NoFile> {
        let s = self.state.borrow();
        if !s.own.is_empty() {
            return None;
        }
        Some(match &s.saved {
            Saved::Failed(why) => NoFile::Failed(s.absent.clone().unwrap_or_else(|| Why::Said(why.clone()))),
            _ => NoFile::Opening { slow: now() - s.back.since >= SIGN_AFTER_MS },
        })
    }

    fn read_again(&self) {
        let Some(id) = self.id() else { return };
        {
            let mut s = self.state.borrow_mut();
            s.saved = Saved::Nothing;
            s.absent = None;
            s.view_only = false;
            s.back = Return { since: now(), ..Return::default() };
        }
        let link = self.clone();
        wasm_bindgen_futures::spawn_local(async move { link.read(&id).await });
    }

    fn say_not_open(&self) {
        Self::say_not_open(self);
    }

    fn view_only(&self) -> bool {
        // An older version on screen is read only (card 151), and so is a file being moved (card 177).
        let s = self.state.borrow();
        s.view_only || s.moving || s.page != Page::Live || self.dialogs.borrow().1.previewing()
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
            let made = new_file(fetch("POST", &api(&ask.query()), None, None).await, starbase_design::ui::new_dialog::OFFLINE);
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
        open_tab(id);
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
                        set_title(name, "Slides");
                    }
                }
                Ok((code, _, body)) => link.news(format!("Couldn't rename: {}", reason(code, &body))),
                Err(e) => link.news(format!("Couldn't rename: {e}")),
            }
            link.ctx.request_repaint();
        });
    }
}
