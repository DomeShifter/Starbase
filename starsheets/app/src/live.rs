//! Live editing in the tab (docs/live-editing.md). While a file from the server is open, this
//! tab keeps a WebSocket to the server's room for it: each change made here is shown at once and
//! sent; changes from other tabs and people arrive in the server's order. What waits for the
//! server's answer, and what an arriving change does to it, is the queue's (sync/src/queue.rs).
//! The server saves the file, so the tab's own autosave is off.
//! A server without live editing (an older one) is noticed and the tab saves as before.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gridcraft_engine::model::Workbook;
use gridcraft_ui_egui::SheetApp;
use starbase_design::ui::Here;
use starsheets_sync::queue::{Heard, Queue, Refusal};
use starsheets_sync::{self as sync, ToClient, ToServer};
use wasm_bindgen::JsCast as _;
use wasm_bindgen::prelude::Closure;

use crate::arrived;
use crate::draft::{self, Owner};
use crate::shell::{SaveState, SaveStatus};

/// What the title bar shows for a live file, and whether closing the tab would lose changes.
#[derive(Clone)]
pub struct LiveStatus {
    pub doc: u64,
    pub status: SaveStatus,
    pub unsaved: bool,
    pub saved_at: Option<i64>,
    /// Who made the change that was saved then (the save symbol's hover text).
    pub saved_by: Option<sync::LastEdit>,
}

thread_local! {
    /// Other people (tabs) in the open file, for the avatars in the title row.
    static OTHERS: RefCell<Vec<Here>> = const { RefCell::new(Vec::new()) };
    static STATUS: RefCell<Option<LiveStatus>> = const { RefCell::new(None) };
    /// The document live editing looks after (the tab's own autosave leaves it alone).
    static HANDLED: RefCell<Option<u64>> = const { RefCell::new(None) };
    /// A new spreadsheet whose first edits are not with the server yet (see `new_file_unsent`).
    static NEW_UNSENT: RefCell<Option<u64>> = const { RefCell::new(None) };
    /// The document whose changes were not made on the file the server has (see `take_copy_wanted`).
    static COPY_WANTED: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// The document of which a copy must be saved (files.rs), once: somebody else changed its file before this tab ever got in,
/// so the server can't put what was done here in it.
pub fn take_copy_wanted() -> Option<u64> {
    COPY_WANTED.take()
}

/// Whether `doc` is a new spreadsheet that is on the server as it was before its first edits,
/// with those edits still waiting for live editing to connect. A tab that closes now must save
/// them itself (files.rs), or they are lost.
pub fn new_file_unsent(doc: u64) -> bool {
    NEW_UNSENT.with(|n| *n.borrow() == Some(doc))
}

/// The live status of `doc`, if live editing looks after it.
pub fn status_for(doc: u64) -> Option<LiveStatus> {
    STATUS.with(|s| s.borrow().clone()).filter(|s| s.doc == doc)
}

/// The other people with the open file, one per person (a person's other tabs count once).
pub fn others() -> Vec<Here> {
    OTHERS.with(|o| o.borrow().clone())
}

/// The most steps kept for a spreadsheet that isn't on the server yet; past that it is uploaded
/// as it is (as before), and saved the usual way.
const NEW_FILE_STEPS: usize = 200;

/// For the first upload of new spreadsheet `doc`: the workbook as it was before anything was done
/// to it, when what was done since is kept to be sent as changes (`sync::new_file_plan`). The
/// tab uploads that, and the changes follow once the file is open for live editing, so each one
/// (the first edit too) can be undone. None: upload the workbook as it is.
pub fn new_file_base(app: &mut SheetApp, doc: u64) -> Option<Arc<gridcraft_engine::model::Workbook>> {
    let (base, steps) = sync::new_file_plan(app.session.sync_log.as_ref()?, doc)?;
    app.session.sync_log = Some(steps);
    Some(base)
}

/// Whether live editing saves `doc` (so the tab must not).
pub fn handles(doc: u64) -> bool {
    HANDLED.with(|h| *h.borrow() == Some(doc))
}

enum Event {
    Open,
    Msg(ToClient),
    /// A message that can't be read.
    Unreadable,
    /// With the code the connection was closed with.
    Closed(u16),
    /// After a connection that failed: whether the server answers at all.
    Answers(bool),
}

pub struct Live {
    /// The open file is a new spreadsheet whose first edits were kept to be sent as changes, and
    /// live editing has not connected since.
    new_file: bool,
    /// Too much was done to a spreadsheet that isn't on the server yet to keep it as steps.
    new_file_full: bool,
    /// How often the active cell became another one by what others did or the server refused (`opencell::arrived`, `refused`).
    pub places_lost: u32,
    /// Whether the file is there, in the Bin (saving waits until it is restored) or taken away from this
    /// person: then the page stops connecting, keeps showing what's here and changes nothing.
    place: crate::liveline::Place,
    /// The open file: (document uid, file id on the server).
    file: Option<(u64, String)>,
    /// The version of the file this tab opened, offered in the first Hello so the server needn't
    /// send the workbook again and says whether what was done here meanwhile was made on the file as
    /// it is; dropped after the first Welcome (a reconnect gets it whole).
    have: Option<String>,
    ws: Option<web_sys::WebSocket>,
    inbox: Rc<RefCell<Vec<Event>>>,
    _handlers: Vec<Closure<dyn FnMut(web_sys::Event)>>,
    /// This tab's own id, sent in Hello: only so the server lets it undo its earlier changes
    /// after reconnecting. The server's name for the connection is `you`.
    client: String,
    open: bool,
    joined: bool,
    /// Our changes the server has not confirmed, and the server's copy they go on top of.
    queue: Queue,
    retry_at: f64,
    failures: u32,
    /// This server has no live editing (or runs another build): the tab saves as before.
    unsupported: bool,
    /// Before this tab ever got in: whether the server has live editing.
    first: crate::liveline::FirstJoin,
    /// The version of the file this tab has, as files.rs last said.
    version: Option<String>,
    /// The server's revision and fingerprint of the version this tab opened, when this tab reads that file a little differently.
    opened: Option<(u64, String)>,
    server_dirty: bool,
    /// Why the server couldn't save the file, until it could.
    save_problem: Option<String>,
    saved_at: Option<i64>,
    /// Everyone in the file, which entry is this tab, and where the others are (sheet,
    /// selection, when it last moved).
    people: Vec<sync::Person>,
    you: String,
    /// The file's last change: from the server on joining, then every change seen here.
    last_edit: Option<sync::LastEdit>,
    /// `last_edit` as it was at `saved_at`: what is typed since then is not saved yet.
    saved_by: Option<sync::LastEdit>,
    /// How often the browser said the network is back (`starbase_design::saved`).
    back: u32,
    places: std::collections::HashMap<String, (usize, gridcraft_engine::selection::Selection, f64)>,
    sent_place: Option<(usize, gridcraft_engine::selection::Selection)>,
    sent_place_at: f64,
    /// False for someone who may only view this file.
    can_edit: bool,
    /// When a refused page asks next whether its file is back, and the answer (`None`: not known).
    watch: starbase_design::role_watch::RoleWatch,
    there: Rc<RefCell<Option<Option<bool>>>>,
    /// Card 424: the server's words when somebody else is signed in now, said once until it lets us in.
    said_other: Option<String>,
    /// Card 177 B4: the file's folder is being moved (band, read-only).
    moving: crate::moving::Watch,
    /// The file is on the page: what was being typed in it before the reload is to be given back.
    draft_due: bool,
}

impl Default for Live {
    fn default() -> Self {
        Live {
            new_file: false,
            new_file_full: false,
            places_lost: 0,
            place: Default::default(),
            file: None,
            have: None,
            ws: None,
            inbox: Rc::default(),
            _handlers: Vec::new(),
            client: format!("{:012x}", (js_sys::Math::random() * 2f64.powi(48)) as u64),
            open: false,
            joined: false,
            queue: Queue::default(),
            retry_at: 0.0,
            failures: 0,
            unsupported: false,
            first: Default::default(),
            version: None,
            opened: None,
            server_dirty: false,
            save_problem: None,
            saved_at: None,
            people: Vec::new(),
            you: String::new(),
            last_edit: None,
            saved_by: None,
            back: 0,
            places: std::collections::HashMap::new(),
            sent_place: None,
            sent_place_at: 0.0,
            can_edit: true,
            watch: Default::default(),
            there: Rc::default(),
            said_other: None,
            moving: Default::default(),
            draft_due: false,
        }
    }
}

fn now_ms() -> f64 {
    gridcraft_ui_egui::monotonic_ms()
}

impl Live {
    pub fn logic(&mut self, app: &mut SheetApp, notes: &mut crate::notes::Notes, ctx: &egui::Context, files: &crate::files::Files) {
        let target = files.linked().filter(|(doc, _)| app.session.document_index(*doc).is_some());
        if target != self.file {
            self.disconnect();
            app.session.read_only = crate::liveline::cut_on_opening(&app.session, files.linked_name());
            *self = Live { client: self.client.clone(), unsupported: self.unsupported, ..Live::default() };
            self.file = target.clone();
            self.have = files.linked_version();
            self.version = self.have.clone();
            // Steps from before the file was on the server: an undo among them (pressed while
            // the upload was on its way) makes them one change.
            if let Some((doc, _)) = &target
                && let Some((_, steps)) = app.session.sync_log.as_ref().and_then(|l| sync::new_file_plan(l, *doc))
            {
                self.new_file = !steps.is_empty();
                app.session.sync_log = Some(steps);
            }
        }
        NEW_UNSENT.with(|n| *n.borrow_mut() = None);
        let Some((doc, _)) = self.file.clone() else {
            // Not on the server yet (a new spreadsheet): what is done meanwhile is kept, and sent
            // as changes once the file is there (`new_file_base`), so the server can undo it.
            self.new_file_full |= app.session.sync_log.as_ref().is_some_and(|l| l.len() > NEW_FILE_STEPS);
            if self.unsupported || self.new_file_full {
                app.session.sync_log = None;
            } else {
                app.session.sync_log.get_or_insert_with(Vec::new);
            }
            STATUS.with(|s| *s.borrow_mut() = None);
            HANDLED.with(|h| *h.borrow_mut() = None);
            return;
        };
        if !self.joined && self.ws.is_none() && self.first.none_here() && !self.unsupported {
            // An older server, or a plain web host. Save as before.
            log::warn!("live editing: the server has none; saving the usual way");
            self.unsupported = true;
        }
        if self.unsupported {
            app.session.sync_log = None;
            STATUS.with(|s| *s.borrow_mut() = None);
            HANDLED.with(|h| *h.borrow_mut() = None);
            return;
        }
        HANDLED.with(|h| *h.borrow_mut() = Some(doc));
        if self.place.refused() {
            // No access (any more): nothing is sent or saved; the file stays on screen to read.
            app.session.sync_log = None;
            app.session.read_only = true;
            self.ask_whether_back(ctx);
            let (state, text) = self.place.line((SaveState::Gone, String::new()));
            let status =
                LiveStatus { doc, status: SaveStatus::new(state, text), unsaved: false, saved_at: self.saved_at, saved_by: self.saved_by.clone() };
            STATUS.with(|s| *s.borrow_mut() = Some(status));
            return;
        }
        if files.copying(doc) {
            // What was done here goes into a copy of the file (files.rs), and live editing goes on there. What is done
            // meanwhile is kept for it, as for a new spreadsheet.
            self.disconnect();
            self.inbox = Default::default();
            app.session.sync_log.get_or_insert_with(Vec::new);
            STATUS.with(|s| *s.borrow_mut() = None);
            HANDLED.with(|h| *h.borrow_mut() = None);
            return;
        }
        // The network is back: no waiting out the pause.
        let woken = ctx.clone();
        let back = starbase_design::saved::times_back_online(move || woken.request_repaint());
        if std::mem::replace(&mut self.back, back) != back {
            self.retry_at = 0.0;
        }
        // A new spreadsheet whose page was being left before it got in is on its way whole (files.rs): not in before that is
        // over, or what is in the file by then would be sent to it once more.
        let on_its_way = files.whole.out() && !self.joined;
        if on_its_way && self.ws.is_some() {
            self.disconnect();
            (self.inbox, self.first, self.retry_at) = Default::default();
        }
        if self.ws.is_none() && now_ms() >= self.retry_at && !on_its_way && !self.first.asking() {
            self.connect(ctx);
        }
        let views = sheet_views(app);
        let log = app.session.sync_log.get_or_insert_with(Vec::new);
        let steps = self.queue.merge_resizes(std::mem::take(log), doc, ctx.input(|i| i.pointer.primary_down()));
        let mut changed = false;
        self.queue.clock(now_ms() / 1000.0);
        for st in steps.into_iter().filter(|(s, _)| s.doc == doc) {
            let heard = self.queue.step(&mut app.session, st, self.joined && self.open);
            changed |= self.act(app, None, &heard);
            if let Some((title, text)) = heard.says(None) {
                arrived::say(app, title, text, None);
            }
        }
        // It was taken: this tab has the version it made, and only what was done since still waits.
        if !self.joined && files.linked_version() != self.version {
            self.version = files.linked_version();
            self.have = self.version.clone();
            if let Some(sent) = self.version.as_deref().and_then(|v| files.whole.made(doc, v)) {
                self.queue.saved_whole(&app.session, sent);
            }
        }
        let events: Vec<Event> = std::mem::take(&mut *self.inbox.borrow_mut());
        for ev in events {
            changed |= self.handle(app, notes, files, ev);
        }
        if self.first.ask() {
            self.ask_whether_it_answers(ctx);
        }
        // At once as a rule; whose page it is may come a moment later.
        // A box that is open comes first.
        if self.draft_due
            && app.message.is_none()
            && let Some(owner) = draft_owner()
        {
            self.draft_due = false;
            restore_draft(app, &owner, self.file.as_ref().map_or("", |(_, id)| id.as_str()));
        }
        if self.queue.any_too_big()
            && let (typing_on, shown) = (typing_sheet(app), on_screen(app))
            && let Some((heard, undone)) = self.queue.drop_too_big(&mut app.session)
        {
            self.act(app, typing_on, &heard);
            self.places_lost += u32::from(crate::opencell::refused(&undone));
            let why = "That change is too big to send to the server in one go, so it was undone here. Try it in smaller parts.";
            say_undone(app, shown, &undone, why);
            changed = true;
        }
        if changed {
            keep_sheet_views(app, views);
            app.after_engine();
            ctx.request_repaint();
        }
        // Card 177 B4: the folder being moved: read-only until it ends (asked again only meanwhile).
        if self.open
            && self.joined
            && let Some((_, id)) = self.file.clone()
        {
            self.moving.tick(ctx, &id);
            app.session.read_only = crate::moving::read_only(self.can_edit, self.moving.on());
        }
        // Where this tab is, for the others (a few times a second at most).
        if self.open
            && self.joined
            && let Some(d) = app.session.active().filter(|d| d.uid == doc)
        {
            let place = (d.wb.active_sheet(), d.selection.clone());
            if self.sent_place.as_ref() != Some(&place) && now_ms() - self.sent_place_at > 120.0 {
                self.send(&ToServer::Presence { sheet: place.0, sel: place.1.clone() });
                self.sent_place = Some(place);
                self.sent_place_at = now_ms();
            } else if self.sent_place.as_ref() != Some(&place) {
                ctx.request_repaint_after(std::time::Duration::from_millis(130));
            }
        }
        let mine = crate::account::me().map(|m| m.username).unwrap_or_default();
        let tabs = self.people.iter().cloned().map(|p| (p.client, Here { username: p.username, name: p.name, colour: p.colour, can: p.can }));
        OTHERS.with(|o| *o.borrow_mut() = starbase_design::ui::others_here(tabs, &self.you, &mine));
        let unsaved = self.queue.unsaved();
        // A connection can look open long after the network went: the browser knows sooner.
        let open = self.open && web_sys::window().is_none_or(|w| w.navigator().on_line());
        let line = crate::liveline::save_line(
            self.joined,
            self.can_edit,
            open,
            unsaved || self.server_dirty,
            unsaved,
            self.moving.reason(),
            self.save_problem.as_deref(),
        );
        let (state, text) = self.place.line(line);
        let state = if state == SaveState::Offline && crate::account::signed_out() { SaveState::SignedOut } else { state };
        let status = LiveStatus { doc, status: SaveStatus::new(state, text), unsaved, saved_at: self.saved_at, saved_by: self.saved_by.clone() };
        STATUS.with(|s| *s.borrow_mut() = Some(status));
        // Once connected the edits have been sent (Welcome sends everything pending).
        self.new_file &= !self.joined && !self.queue.is_empty();
        NEW_UNSENT.with(|n| *n.borrow_mut() = self.new_file.then_some(doc));
        if !open || unsaved {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    fn handle(&mut self, app: &mut SheetApp, notes: &mut crate::notes::Notes, files: &crate::files::Files, ev: Event) -> bool {
        match ev {
            // Of a connection this tab has just ended itself.
            Event::Open | Event::Msg(_) | Event::Unreadable if self.ws.is_none() => false,
            Event::Open => {
                self.open = true;
                if let Some((_, id)) = &self.file {
                    self.send(&ToServer::Hello {
                        file: id.clone(),
                        build: sync::BUILD.to_string(),
                        client: self.client.clone(),
                        protocol: sync::PROTOCOL,
                        have: self.have.clone(),
                        page: starbase_design::page_person::current(),
                        last: self.queue.last(),
                    });
                }
                // Card 419: only Hello goes out before the Welcome is in. A change sent earlier
                // was sent again with everything pending then; the server took it twice, asked
                // for it as a finished state (whole sheets), and that state wrote over what
                // others had typed since.
                self.open = false;
                false
            }
            Event::Closed(code) => {
                self.queue.closed(code);
                self.ws = None;
                self.open = false;
                self.failures += 1;
                // Reconnecting keeps failing: the sign-in may have ended (a WebSocket can't say
                // why it was refused), so the account checks, and renews a single sign-on
                // session at a quiet moment (account.rs).
                if self.failures >= 2 {
                    crate::account::check_session();
                }
                if !self.joined {
                    self.first.failed();
                }
                let wait = (500.0 * f64::from(self.failures.min(20))).min(10_000.0);
                // Every wait up to half shorter, at random: the tabs that lost the same server don't all come back at one
                // moment. Only the first two of a tab that never got in are whole: they decide with `first` whether the
                // server has live editing, and one that has just started gets the time it always had.
                let whole = !self.joined && self.failures <= 2;
                self.retry_at = now_ms() + if whole { wait } else { starbase_design::reconnect::spread(wait) };
                false
            }
            Event::Answers(yes) => {
                self.first.heard(yes);
                false
            }
            Event::Msg(m) => self.message(app, notes, files, m),
            Event::Unreadable => {
                self.queue.doubt();
                false
            }
        }
    }

    /// Card 177 B4: whether the band shows (this file's folder is being moved).
    pub fn moving(&self) -> bool {
        self.moving.on()
    }

    fn message(&mut self, app: &mut SheetApp, notes: &mut crate::notes::Notes, files: &crate::files::Files, m: ToClient) -> bool {
        match m {
            ToClient::Welcome { seq, workbook, spills, hash, can_edit, last_edit, you, done, dirty, save_problem, saved_at, binned, since } => {
                self.queue.doubt(); // until it is taken
                self.place.joined(binned);
                self.have = None;
                self.said_other = None;
                // The server's name for this connection: Applied with it is our own change.
                self.you = you;
                let current = app.session.active().map(|d| d.wb.clone());
                let wb = match workbook {
                    Some(w) => sync::workbook_from_parts(&w, &spills, current.as_deref()).map(Arc::new),
                    // The server's copy is the version this tab opened: check, and use ours, as it
                    // was before anything was done here.
                    None => {
                        let opened = self.queue.before_ours().or(current);
                        match opened.filter(|c| hash.as_deref() == Some(sync::fingerprint(c).as_str())) {
                            Some(c) => {
                                self.queue.opened_at(seq);
                                Ok(c)
                            }
                            None => {
                                log::warn!("live editing: this tab's copy isn't the server's; getting it whole");
                                self.opened = hash.map(|hash| (seq, hash));
                                self.disconnect();
                                self.retry_at = 0.0;
                                return false;
                            }
                        }
                    }
                };
                // With something unsaved the last edit is newer than the last save.
                self.saved_by = last_edit.clone().filter(|_| !dirty);
                self.saved_at = saved_at.or(self.saved_at);
                self.last_edit = last_edit;
                // A viewer's tab can't change the file (GridCraft refuses edits, patch 0042).
                self.can_edit = can_edit;
                self.moving.access(can_edit);
                app.session.read_only = crate::moving::read_only(can_edit, self.moving.on());
                match wb {
                    Ok(wb) => {
                        // Before this tab ever got in: what waits must have been made on the file as the server has it.
                        // Otherwise it goes into a copy, so that nothing typed is only on the screen.
                        if let Some(doc) = self.file.as_ref().map(|(doc, _)| *doc)
                            && !self.queue.made_on(
                                &app.session,
                                seq,
                                &wb,
                                self.opened.as_ref().map(|(at, hash)| (*at, hash.as_str())),
                                files.whole.sent(doc),
                            )
                            && can_edit
                        {
                            COPY_WANTED.set(Some(doc));
                            self.disconnect();
                            return true;
                        }
                        self.joined = true;
                        self.open = true;
                        self.failures = 0;
                        self.sent_place = None;
                        self.server_dirty = dirty;
                        self.save_problem = save_problem;
                        if self.save_problem.is_none() {
                            arrived::save_works(app);
                        }
                        let (typing_on, shown) = (typing_sheet(app), on_screen(app));
                        // Everything the server did not get goes (again) on top of what it has.
                        let heard = self.queue.welcome(&mut app.session, seq, wb, &done).since(since);
                        self.act(app, typing_on, &heard);
                        self.places_lost += u32::from(crate::opencell::arrived(app, shown.as_deref(), None, &heard));
                        notes.arrived(app, shown.as_deref(), None, &heard);
                        if heard.draft == Some(true) {
                            notes.cells_moved();
                        }
                        let closed = heard.draft.and_then(|moved| close_draft(app, shown, moved));
                        if let Some((title, text)) = heard.says(closed.as_ref().map(|(cell, text)| (cell.as_str(), text.as_str()))) {
                            arrived::say(app, title, text, None);
                        }
                        if !can_edit {
                            crate::opencell::view_only(app);
                        }
                        self.draft_due = true;
                    }
                    Err(e) => log::error!("live editing: {e}"),
                }
                true
            }
            ToClient::Applied { seq, client, cseq, change, undo } => {
                self.server_dirty = true;
                // Who made it, for "Last edit … by …": you, someone here, or the server's own work.
                let by = if client == self.you {
                    "you".to_string()
                } else {
                    self.people.iter().find(|p| p.client == client).map(|p| p.name.clone()).unwrap_or_else(|| "someone".into())
                };
                self.last_edit = Some(sync::LastEdit { by, at: (js_sys::Date::now() / 1000.0) as i64 });
                let (typing_on, shown) = (typing_sheet(app), on_screen(app));
                let heard = self.queue.applied(&mut app.session, seq, client == self.you, cseq, &change).undid(undo.as_ref(), &self.you);
                let changed = self.act(app, typing_on, &heard);
                self.places_lost += u32::from(crate::opencell::arrived(app, shown.as_deref(), Some(&change), &heard));
                notes.arrived(app, shown.as_deref(), Some(&change), &heard);
                changed
            }
            ToClient::Rejected { cseq, why } => {
                let (typing_on, shown) = (typing_sheet(app), on_screen(app));
                let Some((heard, undone)) = self.queue.rejected(&mut app.session, cseq) else { return false };
                let changed = self.act(app, typing_on, &heard);
                if crate::opencell::refused(&undone) {
                    self.places_lost += 1;
                    notes.cells_moved(); // back, and nobody says how
                }
                say_undone(app, shown, &undone, &why);
                changed
            }
            ToClient::Undone { cseq, why } => {
                if let Some(text) = self.queue.undone(cseq, why) {
                    arrived::say(app, "Starbase Sheets", text, None);
                }
                false
            }
            ToClient::NeedState { cseq } => {
                let heard = self.queue.need_state(cseq);
                self.act(app, None, &heard)
            }
            ToClient::Reset { seq, workbook, spills } => {
                self.queue.doubt(); // until it is taken
                let current = app.session.active().map(|d| d.wb.clone());
                if let Ok(wb) = sync::workbook_from_parts(&workbook, &spills, current.as_deref()) {
                    self.server_dirty = true;
                    // Perhaps changed outside Starbase, by nobody we know.
                    self.last_edit = None;
                    let typing_on = typing_sheet(app);
                    let heard = self.queue.reset(&mut app.session, seq, Arc::new(wb));
                    self.act(app, typing_on, &heard);
                    self.places_lost += u32::from(crate::opencell::arrived(app, current.as_deref(), None, &heard));
                    notes.arrived(app, current.as_deref(), None, &heard);
                }
                true
            }
            ToClient::Check { seq, hash } => {
                if self.queue.differs(&app.session, seq, &hash) {
                    log::warn!("live editing: this tab's copy differs from the server's; getting it again");
                    self.send(&ToServer::Resync);
                }
                false
            }
            ToClient::Saved { at } => {
                self.server_dirty = false;
                self.save_problem = None;
                self.saved_at = Some(at);
                self.saved_by = self.last_edit.clone();
                arrived::save_works(app);
                false
            }
            ToClient::NotSaved { why } => {
                self.server_dirty = true;
                arrived::not_saved(app, &why);
                self.save_problem = Some(why);
                false
            }
            ToClient::SaveWorks => {
                self.save_problem = None;
                arrived::save_works(app);
                false
            }
            // Answered instead of a Welcome (somebody else is signed in now): what is typed stays, and
            // the reconnects that go on asking don't open the same window again.
            ToClient::OtherPerson { text } if self.said_other.as_ref() == Some(&text) => false,
            ToClient::OtherPerson { text } => {
                // With nothing unsaved, the account starts the page again as that person.
                crate::account::somebody_else();
                self.said_other = Some(text.clone());
                arrived::say(app, "Starbase Sheets", text, None);
                false
            }
            ToClient::Message { text } => {
                arrived::say(app, "Starbase Sheets", text, None);
                false
            }
            // Renamed or moved (here, in another tab, or by someone else): show the new name and
            // place (files.rs keeps them for the status line and the Files button). The bin is
            // said plainly: nothing saves until it's restored, then saving carries on.
            ToClient::Moved { name, folder, binned, away } => {
                if let Some(d) = app.session.active_mut() {
                    d.title = name.rsplit_once('.').map_or(name.clone(), |(s, _)| s.to_string());
                }
                ctx_moved(&name, &folder);
                let back = self.place.told(binned);
                if away {
                    let text = "This spreadsheet can't be found where it was. It may have been moved or deleted outside Starbase. What you change now is saved when it is back. To be sure, download a copy (File menu).";
                    app.message = Some(("Can't find this file".into(), text.into()));
                } else if binned {
                    app.message = Some(("Moved to the bin".into(), "This spreadsheet was moved to the bin. What you change now isn't saved. To keep working on it, restore it from the Bin on your home screen (the Files button); saving then carries on by itself.".into()));
                } else if back {
                    arrived::say(app, "Your file is back", crate::liveline::back_again(self.can_edit).into(), None);
                }
                false
            }
            ToClient::People { people, you } => {
                self.places.retain(|c, _| people.iter().any(|p| &p.client == c));
                self.people = people;
                self.you = you;
                false
            }
            ToClient::Presence { client, sheet, sel } => {
                self.places.insert(client, (sheet, sel, now_ms()));
                false
            }
            // Not shared with this person (any more): say so once and stop connecting; what's
            // on screen stays, read only.
            ToClient::NoAccess { text } => {
                self.place.refuse(self.joined && self.can_edit);
                // The first question goes out in ten seconds.
                self.watch.answered(now_ms(), true);
                self.disconnect();
                // What was typed and may never have arrived (card 580).
                let typed = self.queue.typed_waiting();
                self.queue.clear();
                self.people.clear();
                app.session.read_only = true;
                // No longer "being moved": a comment being written would wait for that for ever.
                self.moving = Default::default();
                app.message = Some(("No access".into(), text.clone()));
                if !typed.is_empty() {
                    let not = "What you typed last may not be in the file";
                    app.message = Some((crate::messages::NOT_ENTERED.into(), format!("{text}\n\n{not}: {typed}")));
                }
                true
            }
            ToClient::Reload => {
                // The server runs a newer build: reload once to get it; if that didn't help (the
                // site isn't updated yet), carry on saving the usual way.
                let key = format!("starsheets_reload_{}", sync::BUILD);
                let storage = web_sys::window().and_then(|w| w.session_storage().ok().flatten());
                let tried = storage.as_ref().and_then(|s| s.get_item(&key).ok().flatten()).is_some();
                // A cell being typed in comes back after the reload with its text. Where that can't be
                // kept, the page stays as it is, and also for words anywhere else.
                let mut stays = tried || !self.queue.is_empty();
                if !stays && arrived::unread_changes() {
                    // What was typed is only in that message any more.
                    stays = true;
                    arrived::say(app, NOT_RELOADED, NOT_RELOADED_UNREAD.into(), None);
                }
                let half = crate::shell::half_written(app).is_some();
                let keeps = || draft::keep_cell(&TabStore, draft_owner().as_ref(), self.file.as_ref().map_or("", |(_, id)| id.as_str()), app);
                if !stays && (half || !keeps()) {
                    stays = true;
                    arrived::say(app, NOT_RELOADED, NOT_RELOADED_WHY.into(), None);
                }
                if !stays {
                    if let Some(s) = &storage {
                        let _ = s.set_item(&key, "1");
                    }
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().reload();
                    }
                } else {
                    self.unsupported = true;
                    self.disconnect();
                }
                false
            }
        }
    }

    /// Does what the queue asks for after a step or a message; whether the workbook changed.
    /// `typing_on`: the sheet being typed on before it (`typing_sheet`).
    fn act(&mut self, app: &mut SheetApp, typing_on: Option<String>, heard: &Heard) -> bool {
        if let Some(e) = &heard.problem {
            log::warn!("live editing: couldn't apply a change ({e}); asking for the file again");
        }
        for m in &heard.send {
            if !self.queue.goes_with_too_big(m)
                && !self.send(m)
                && let Some(instead) = self.queue.too_big(m)
            {
                self.send(&instead);
            }
        }
        if heard.rebuilt
            && let (Some(name), Some(d)) = (typing_on, app.session.active())
            && let Some(e) = app.editor.as_mut()
            && e.doc == d.uid
            && e.sheet_in(&d.wb).is_none()
            && let Some(i) = d.wb.sheets.iter().position(|sh| sh.name == name)
        {
            e.sheet = i;
            e.sheet_uid = d.wb.sheets[i].uid.get();
            e.sheet_order = gridcraft_ui_egui::editor::sheet_order(&d.wb);
        }
        heard.changed
    }

    /// Other people's selections on this sheet, in their colours; their name shows for a few
    /// seconds after they move, and while the pointer is over their cell.
    pub fn draw(&self, app: &SheetApp, ctx: &egui::Context) {
        let (Some(cells), Some(d)) = (app.grid.cells_rect, app.session.active()) else { return };
        if self.file.as_ref().map(|f| f.0) != Some(d.uid) || !self.joined {
            return;
        }
        let sheet = d.wb.active_sheet();
        let painter = ctx.layer_painter(crate::linkcard::over_cells()).with_clip_rect(cells);
        let hover = ctx.pointer_hover_pos();
        let now = now_ms();
        let mut fading = false;
        for p in self.people.iter().filter(|p| p.client != self.you) {
            let Some((s, sel, moved)) = self.places.get(&p.client) else { continue };
            if *s != sheet {
                continue;
            }
            starbase_design::ui::know_person(&p.username, &p.colour);
            let colour = starbase_design::ui::person_colour(&p.colour, if p.username.is_empty() { &p.name } else { &p.username });
            for r in &sel.ranges {
                if let (Some(a), Some(b)) = (crate::linkcard::cell_rect(app, r.start), crate::linkcard::cell_rect(app, r.end)) {
                    let rect = a.union(b);
                    painter.rect_filled(rect, 0.0, colour.gamma_multiply(0.10));
                    painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, colour), egui::StrokeKind::Inside);
                }
            }
            let Some(at) = crate::linkcard::cell_rect(app, sel.active) else { continue };
            painter.rect_stroke(at, 0.0, egui::Stroke::new(2.0, colour), egui::StrokeKind::Inside);
            let recent = now - moved < 5000.0;
            fading |= recent;
            if recent || hover.is_some_and(|h| at.contains(h)) {
                let galley = painter.layout_no_wrap(p.name.clone(), egui::FontId::proportional(11.0), egui::Color32::WHITE);
                let size = galley.size() + egui::vec2(8.0, 4.0);
                let tag = egui::Rect::from_min_size(egui::pos2(at.left(), at.top() - size.y), size);
                painter.rect_filled(tag, 2.0, colour);
                painter.galley(tag.min + egui::vec2(4.0, 2.0), galley, egui::Color32::WHITE);
            }
        }
        if fading {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// False when it is too big for the server, and not sent.
    fn send(&self, m: &ToServer) -> bool {
        if let (Some(ws), true) = (&self.ws, self.open)
            && let Ok(t) = serde_json::to_string(m)
        {
            let packed = sync::pack(&t);
            // Too big for the server (it would end the connection, and the change would be sent
            // again on reconnecting, over and over): dropped and said instead.
            if !sync::fits(&t, packed.as_deref()) {
                log::warn!("live editing: a message of {} bytes is too big to send", t.len());
                return false;
            }
            let _ = match packed {
                Some(packed) => ws.send_with_u8_array(&packed),
                None => ws.send_with_str(&t),
            };
        }
        true
    }

    /// A page that lost its file asks every ten seconds (while it is shown) whether it is back, as Docs and
    /// Slides do: only for the words in the title row.
    fn ask_whether_back(&mut self, ctx: &egui::Context) {
        if let Some(answer) = self.there.borrow_mut().take() {
            self.watch.answered(now_ms(), answer.is_some());
            if let Some(there) = answer {
                self.place.asked(there);
            }
        }
        let hidden = web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden());
        if let Some((_, id)) = &self.file
            && self.watch.due(now_ms(), hidden)
        {
            crate::moving::ask_whether_there(ctx, id, self.there.clone());
        }
        if let Some(ms) = self.watch.wait(now_ms()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(ms.max(500.0) as u64));
        }
    }

    /// After a connection that failed: does the server answer anything? Another file on the page has another inbox.
    fn ask_whether_it_answers(&self, ctx: &egui::Context) {
        let (inbox, ctx) = (self.inbox.clone(), ctx.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let answers = crate::files::server_info().await.is_some();
            inbox.borrow_mut().push(Event::Answers(answers));
            ctx.request_repaint();
        });
    }

    fn disconnect(&mut self) {
        if let Some(ws) = self.ws.take() {
            ws.set_onopen(None);
            ws.set_onmessage(None);
            ws.set_onclose(None);
            ws.set_onerror(None);
            let _ = ws.close();
        }
        self._handlers.clear();
        self.open = false;
        self.queue.closed(0);
    }

    fn connect(&mut self, ctx: &egui::Context) {
        let Some(url) = live_url() else {
            self.unsupported = true;
            return;
        };
        let Ok(ws) = web_sys::WebSocket::new(&url) else {
            self.unsupported = true;
            return;
        };
        let mut handlers: Vec<Closure<dyn FnMut(web_sys::Event)>> = Vec::new();
        let on = |inbox: Rc<RefCell<Vec<Event>>>, ctx: egui::Context, f: fn(web_sys::Event) -> Option<Event>| {
            Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
                if let Some(ev) = f(e) {
                    inbox.borrow_mut().push(ev);
                    ctx.request_repaint();
                }
            })
        };
        let open = on(self.inbox.clone(), ctx.clone(), |_| Some(Event::Open));
        let close =
            on(self.inbox.clone(), ctx.clone(), |e| Some(Event::Closed(e.dyn_ref::<web_sys::CloseEvent>().map_or(0, web_sys::CloseEvent::code))));
        let message = on(self.inbox.clone(), ctx.clone(), |e| {
            let data = e.dyn_into::<web_sys::MessageEvent>().ok()?.data();
            // Big messages come compressed, as binary frames (sync::pack).
            let text = match data.as_string() {
                Some(t) => t,
                None => match sync::unpack(&js_sys::Uint8Array::new(&data).to_vec()) {
                    Ok(t) => t,
                    Err(err) => {
                        log::warn!("live editing: {err}");
                        return Some(Event::Unreadable);
                    }
                },
            };
            match serde_json::from_str::<ToClient>(&text) {
                Ok(m) => Some(Event::Msg(m)),
                Err(err) => {
                    log::warn!("live editing: unreadable message: {err}");
                    Some(Event::Unreadable)
                }
            }
        });
        ws.set_binary_type(web_sys::BinaryType::Arraybuffer);
        ws.set_onopen(Some(open.as_ref().unchecked_ref()));
        ws.set_onclose(Some(close.as_ref().unchecked_ref()));
        ws.set_onmessage(Some(message.as_ref().unchecked_ref()));
        handlers.extend([open, close, message]);
        self._handlers = handlers;
        self.ws = Some(ws);
    }
}

fn on_screen(app: &SheetApp) -> Option<Arc<Workbook>> {
    app.session.active().map(|d| d.wb.clone())
}

/// The message about changes undone here (`why`), after closing the cell being typed in if it can't
/// stay open. `shown`: the workbook on screen before.
fn say_undone(app: &mut SheetApp, shown: Option<Arc<Workbook>>, undone: &Refusal, why: &str) {
    // Which cells: not when rows or columns moved too, then every cell below differs.
    let place = shown.as_ref().zip(on_screen(app)).filter(|_| undone.draft != Some(true));
    let place = place.and_then(|(shown, now)| arrived::cells_changed(shown, &now));
    let closed = undone.draft.and_then(|moved| close_draft(app, shown, moved));
    if let Some(text) = undone.says(why, closed.as_ref().map(|(cell, text)| (cell.as_str(), text.as_str()))) {
        arrived::refused(app, why, text, place);
    }
}

/// The sheet of a cell being typed in, by name: a sheet that arrives from the server as a whole
/// (on reconnecting, or changed by another tab) is a new sheet to GridCraft, which would then
/// throw the typing away as "the sheet was deleted". `act` puts the cell back on it.
fn typing_sheet(app: &SheetApp) -> Option<String> {
    let e = app.editor.as_ref()?;
    app.session.active().filter(|d| d.uid == e.doc).and_then(|d| d.wb.sheet(e.sheet_in(&d.wb)?)).map(|sh| sh.name.clone())
}

/// After a refusal: closes the cell being typed in when Enter would now type over something the
/// person never saw, or in another place (`sync::draft_stays`). `shown`: the workbook on screen
/// before. The cell and what was typed in it, if it was closed.
fn close_draft(app: &mut SheetApp, shown: Option<Arc<Workbook>>, moved: bool) -> Option<(String, String)> {
    let (Some(e), Some(d), Some(shown)) = (app.editor.as_ref(), app.session.active(), shown) else { return None };
    if e.doc != d.uid {
        return None;
    }
    let sheet = e.sheet_in(&d.wb).and_then(|i| d.wb.sheet(i));
    let was = sheet.and_then(|sh| shown.sheets.iter().find(|s| s.name == sh.name));
    if sync::draft_stays(was.and_then(|s| s.cell(e.cell)), sheet.and_then(|s| s.cell(e.cell)), moved) {
        return None;
    }
    let closed = (e.cell.to_string(), e.text.clone());
    app.cancel_edit();
    Some(closed)
}

/// ws(s)://<this site>/api/live, next to the page (the app may live in a sub-folder).
fn live_url() -> Option<String> {
    let href = web_sys::window()?.location().href().ok()?;
    let url = web_sys::Url::new_with_base("api/live", &href).ok()?;
    url.set_protocol(if url.protocol() == "https:" { "wss:" } else { "ws:" });
    url.set_search("");
    Some(url.href())
}

/// Tells files.rs the open file's new name and folder (picked up in Files::logic).
fn ctx_moved(name: &str, folder: &str) {
    MOVED.with(|m| *m.borrow_mut() = Some((name.to_string(), folder.to_string())));
}

thread_local! {
    static MOVED: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}

/// The open file's new (name, folder) after a rename or move, once.
pub fn take_moved() -> Option<(String, String)> {
    MOVED.with(|m| m.borrow_mut().take())
}

/// This tab's own store (session storage): it outlives a reload, not the tab.
pub struct TabStore;

impl TabStore {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.session_storage().ok()?
    }
}

impl starbase_design::unsent::Store for TabStore {
    fn keys(&self) -> Vec<String> {
        let Some(s) = Self::storage() else { return Vec::new() };
        (0..s.length().unwrap_or(0)).filter_map(|i| s.key(i).ok().flatten()).collect()
    }
    fn get(&self, key: &str) -> Option<String> {
        Self::storage()?.get_item(key).ok()?
    }
    fn set(&self, key: &str, text: &str) -> bool {
        Self::storage().is_some_and(|s| s.set_item(key, text).is_ok())
    }
    fn remove(&self, key: &str) {
        if let Some(s) = Self::storage() {
            let _ = s.remove_item(key);
        }
    }
}

/// Whose drafts this page keeps and gives back; None while that isn't known.
pub fn draft_owner() -> Option<Owner> {
    use starbase_design::page_person;
    draft::owner(page_person::account(), page_person::current().is_some(), crate::account::app_shown())
}

const NOT_RELOADED: &str = "Reload when you're ready";
const NOT_RELOADED_UNREAD: &str = "Starbase was updated. Something you typed is not in the file and only stands in a message here, so the page did not reload by itself. Read that message and copy what you need, then reload the page.";
const NOT_RELOADED_WHY: &str = "Starbase was updated. What you're typing could not be kept for after a reload, so the page did not reload by itself. Finish or cancel it, then reload the page.";

/// Opens the kept cell again with its text, after the file has loaded.
fn restore_draft(app: &mut SheetApp, owner: &Owner, file: &str) {
    if let Some(text) = draft::restore(&TabStore, owner, file, app) {
        app.message = Some((crate::messages::NOT_ENTERED.into(), text));
    }
}

/// Each sheet's scroll position in this window, by sheet name. GridCraft keeps scroll positions
/// under the sheet's id, and a workbook that comes back from the server (an undo, another tab's
/// change, a reconnect) has new ids, so without this the view jumped to the top (to-do row 55).
fn sheet_views(app: &SheetApp) -> Vec<(u64, String, gridcraft_ui_egui::SheetView)> {
    let (Some(w), Some(d)) = (app.session.active_window(), app.session.active()) else { return Vec::new() };
    d.wb.sheets.iter().filter_map(|sh| app.views.get(&(w, sh.uid.get())).map(|v| (w, sh.name.clone(), *v))).collect()
}

/// Puts the scroll positions from `sheet_views` back on the sheets of the same name.
fn keep_sheet_views(app: &mut SheetApp, before: Vec<(u64, String, gridcraft_ui_egui::SheetView)>) {
    let Some(d) = app.session.active() else { return };
    let ids: Vec<(String, u64)> = d.wb.sheets.iter().map(|sh| (sh.name.clone(), sh.uid.get())).collect();
    for (w, name, v) in before {
        if let Some((_, uid)) = ids.iter().find(|(n, _)| *n == name) {
            app.views.entry((w, *uid)).or_insert(v);
        }
    }
}
