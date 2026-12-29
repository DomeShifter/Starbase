//! Live editing (docs/live-editing.md): tabs connect to /api/live with a WebSocket and name a
//! file; every open file has a room, a thread that holds the file in a GridCraft session, applies
//! changes in the order they arrive, sends them to every tab and saves the file a moment after
//! things go quiet.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use gridcraft_engine::Session;
use gridcraft_engine::formula::adjust::Edit;
use gridcraft_engine::model::Workbook;
use starsheets_sync::{self as sync, Change, Moves, ToClient, ToServer, Undid};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::Shared;
use crate::lines::{self, Line};
use crate::store::now;

#[path = "live_away.rs"]
mod away;
#[path = "live_points.rs"]
mod points;
#[path = "live_replaced.rs"]
pub mod replaced;
#[path = "live_sheets.rs"]
mod sheets;
#[path = "live_stop.rs"]
pub mod stop;
#[path = "live_taken.rs"]
mod taken;

/// Quiet time before saving, and the longest a change waits to be saved.
const SAVE_IDLE: Duration = Duration::from_secs(2);
const SAVE_MAX: Duration = Duration::from_secs(30);
/// How often an open file is checked for changes made outside StarSheets (Excel, a file share).
#[cfg(not(test))]
const DISK_CHECK: Duration = Duration::from_secs(3);
#[cfg(test)]
const DISK_CHECK: Duration = Duration::from_millis(200);
/// A room with nobody in it closes after this (once saved).
const EMPTY_FOR: Duration = Duration::from_secs(10);
/// How long [`Rooms::live_workbook`] waits for a busy room.
#[cfg(not(test))]
const ROOM_ANSWERS_IN: Duration = Duration::from_secs(5);
/// Tests read the open file through the same question: with thousands of tests at once a room can take
/// longer than 5 s to get its turn, so here only a room that hangs gives no answer.
#[cfg(test)]
const ROOM_ANSWERS_IN: Duration = Duration::from_secs(60);
/// Every this many changes everyone gets a fingerprint of the whole file to check.
const CHECK_EVERY: u64 = 25;
/// Changes kept for undo.
const HISTORY: usize = 200;
/// How often everyone's access to an open file is checked again (also at once after a sharing
/// change, through [`Rooms::recheck_access`], and when the file moves).
#[cfg(not(test))]
const RECHECK: Duration = Duration::from_secs(30);
#[cfg(test)]
const RECHECK: Duration = Duration::from_millis(300);
/// ... and this long after a check that could not be made (`Room::held`).
#[cfg(not(test))]
const RECHECK_AGAIN: Duration = Duration::from_secs(2);
#[cfg(test)]
const RECHECK_AGAIN: Duration = Duration::from_millis(300);
/// A tab gets the whole file again (Resync) at most this often; asks in between are answered
/// together when the time is up.
#[cfg(not(test))]
const RESYNC_GAP: Duration = Duration::from_secs(2);
#[cfg(test)]
const RESYNC_GAP: Duration = Duration::from_millis(500);

/// Names for connections, made here so no tab can take another's (security review #3).
static NEXT_CONNECTION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

enum RoomMsg {
    Join {
        /// The connection's name, made by the server.
        client: String,
        /// The id the tab chose (Hello `client`): with the username, whose undo history is whose.
        tab: String,
        user: Option<crate::auth::User>,
        can_edit: bool,
        out: UnboundedSender<String>,
        have: Option<String>,
        /// Its Hello's.
        last: Option<u64>,
        /// Its sign-in (None: a desktop app, or sign-in off).
        line: Option<Arc<Line>>,
    },
    Leave {
        client: String,
    },
    From {
        client: String,
        msg: ToServer,
    },
    /// The file was replaced through the files API (a version restored): look at it at once (`check_disk`).
    Replaced,
    /// Sharing or accounts changed: check again who may still view or edit.
    Recheck,
    /// Copy every sheet of this spreadsheet file (bytes, name) to the end of the room's file;
    /// answers with the new sheets' names.
    AddSheets {
        name: String,
        bytes: Vec<u8>,
        by: String,
        reply: std::sync::mpsc::Sender<Result<Vec<String>, String>>,
    },
    /// Another file's IMPORTRANGE wants to read this one: the workbook as it is now.
    Workbook {
        reply: std::sync::mpsc::Sender<Option<Arc<Workbook>>>,
    },
    /// What the server read for this file's IMPORTRANGE formulas: (source, range, the rows of
    /// values or the error's name).
    Imports {
        results: Vec<ImportResult>,
        /// The room's read number when the read started (see `Room::import_asked`).
        asked: u64,
        /// The chain of the announcement that started the read (empty: not started by one).
        chain: Vec<String>,
    },
    /// Someone allowed this file to import from `source` (a file id): read its imports again.
    RefreshImports {
        source: String,
    },
    /// `source` (a file id) changed: read again this file's imports from it whose range touches
    /// `change`. `chain`: the files the change has passed through so far, the source last.
    SourceChanged {
        source: String,
        change: crate::imports::SourceChange,
        chain: Vec<String>,
    },
    /// Who may read what may have changed (sharing, an account removed, something moved): read
    /// all this file's imports again, so one the allower can no longer read shows needsAccess.
    RereadImports,
    /// Wakes a room when the server stops (live_stop.rs).
    Stop,
}

/// A source announces its changes once nothing changed for this long ...
const ANNOUNCE_QUIET: Duration = Duration::from_secs(1);
/// ... or at the latest this long after the first change, while someone types non-stop.
const ANNOUNCE_MAX: Duration = Duration::from_secs(3);
/// An announcement passes through at most this many files (imports of imports).
const MAX_HOPS: usize = 10;

/// One import as read for a room: the formula's source and range texts, then the rows of values
/// or the name of the error.
type ImportResult = (String, String, Result<serde_json::Value, String>);

#[derive(Default)]
pub struct Rooms {
    map: Mutex<HashMap<String, Sender<RoomMsg>>>,
    /// Commenter saves being rebuilt right now (see commenting.rs): per server, not per process.
    pub building: std::sync::atomic::AtomicUsize,
    /// How many IMPORTRANGE reads rooms have started (for tests and the log).
    pub import_reads: std::sync::atomic::AtomicUsize,
    /// How many of those reads have handed their results to the room (tests: a read still under
    /// way means the files are not settled yet, however long it takes on a busy machine).
    pub import_reads_done: std::sync::atomic::AtomicUsize,
    /// How many "a source changed" messages were sent to rooms (tests count them: a loop of
    /// imports must not send them for ever).
    pub announcements: std::sync::atomic::AtomicUsize,
    /// What was put over an open file through the files API (card 682).
    pub replacements: replaced::Replacements,
    /// The server stopping (card 419).
    ending: stop::Ending,
    /// Who has which file open in the apps without a room (card 661).
    pub here: crate::here::Files,
}

impl Rooms {
    /// Sends to the room for `file`, starting it if needed.
    fn send(&self, app: &Shared, file: &str, msg: RoomMsg) {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        Self::send_locked(&mut map, app, file, msg);
    }

    fn send_locked(map: &mut HashMap<String, Sender<RoomMsg>>, app: &Shared, file: &str, msg: RoomMsg) {
        // Card 419: no room opens while the server stops (what it took would never be saved).
        if app.rooms.ending.begun() {
            return;
        }
        let msg = match map.get(file) {
            Some(tx) => match tx.send(msg) {
                Ok(()) => return,
                Err(e) => e.0,
            },
            None => msg,
        };
        let (tx, rx) = channel();
        let _ = tx.send(msg);
        map.insert(file.to_string(), tx);
        app.rooms.replacements.opens(file);
        let (app, file) = (app.clone(), file.to_string());
        let _ = std::thread::Builder::new().name(format!("room-{file}")).spawn(move || Room::run(app, file, rx));
    }

    /// Copies sheets into `file` through its room (starting one if needed), so everyone with it
    /// open sees them at once; waits up to 30 s for the answer.
    pub fn add_sheets(&self, app: &Shared, file: &str, name: String, bytes: Vec<u8>, by: String) -> Result<Vec<String>, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(app, file, RoomMsg::AddSheets { name, bytes, by, reply: tx });
        rx.recv_timeout(Duration::from_secs(30)).map_err(|_| "The spreadsheet didn't answer.".to_string())?
    }

    /// The workbook of `file` as its open room has it (changes not saved yet included); `None`
    /// when nobody has it open (never starts a room) or it doesn't answer within 5 s. Not to be
    /// called from a room's own thread: two files importing from each other would wait on
    /// each other.
    pub fn live_workbook(&self, file: &str) -> Option<Arc<Workbook>> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.map.lock().unwrap_or_else(|e| e.into_inner()).get(file)?.send(RoomMsg::Workbook { reply: tx }).ok()?;
        rx.recv_timeout(ROOM_ANSWERS_IN).ok().flatten()
    }

    /// Someone allowed `file` to import from `source`: its open room reads those imports again
    /// (a file nobody has open reads them when it is next opened).
    pub fn refresh_imports(&self, file: &str, source: &str) {
        if let Some(tx) = self.map.lock().unwrap_or_else(|e| e.into_inner()).get(file) {
            let _ = tx.send(RoomMsg::RefreshImports { source: source.to_string() });
        }
    }

    /// `source` changed (`change`; `chain`: the files the change passed through, `source`
    /// last): every open file allowed to import from it reads again the imports that touch the
    /// change. A file nobody has open is left alone (it reads all its imports when opened),
    /// unless it is the middle of a chain: then someone downstream has a file open that imports
    /// from it (directly or through other closed files), and it is opened without tabs, reads,
    /// passes the change on and closes again after EMPTY_FOR. A chain of MAX_HOPS files stops.
    /// Fire and forget: never waits on a room.
    pub fn source_changed(&self, app: &Shared, source: &str, change: &crate::imports::SourceChange, chain: &[String]) {
        if chain.len() >= MAX_HOPS {
            return;
        }
        let importers = app.imports.importers(source);
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        for dest in &importers {
            let open = map.contains_key(dest);
            if !open && !open_downstream(&map, &app.imports, dest, MAX_HOPS - 1 - chain.len()) {
                continue;
            }
            self.announcements.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let msg = RoomMsg::SourceChanged { source: source.to_string(), change: change.clone(), chain: chain.to_vec() };
            Self::send_locked(&mut map, app, dest, msg);
        }
    }

    /// `source` was replaced as a whole (a save or upload through the files API, a version
    /// restored) or binned: the open files importing from it read all their imports from it
    /// again (card #73). A binned source then shows notFound.
    pub fn source_replaced(&self, app: &Shared, source: &str) {
        self.source_changed(app, source, &crate::imports::SourceChange::Everything, &[source.to_string()]);
    }

    /// Access may have changed (sharing, an account removed, a file or folder moved or binned):
    /// every open file reads all its imports again with the allower's rights now, so an import
    /// whose allower lost the source shows needsAccess at once, not at the next open (card #73).
    /// Files without imports read nothing.
    pub fn reread_imports(&self) {
        for tx in self.map.lock().unwrap_or_else(|e| e.into_inner()).values() {
            let _ = tx.send(RoomMsg::RereadImports);
        }
    }

    /// Gives `file`'s open room what was read for its IMPORTRANGE formulas.
    fn deliver_imports(&self, file: &str, results: Vec<ImportResult>, asked: u64, chain: Vec<String>) {
        if let Some(tx) = self.map.lock().unwrap_or_else(|e| e.into_inner()).get(file) {
            let _ = tx.send(RoomMsg::Imports { results, asked, chain });
        }
    }

    /// How many files are open in rooms right now.
    pub fn open_count(&self) -> usize {
        self.map.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn replaced(&self, file: &str) {
        if let Some(tx) = self.map.lock().unwrap_or_else(|e| e.into_inner()).get(file) {
            let _ = tx.send(RoomMsg::Replaced);
        }
    }

    /// Sharing or accounts changed (a share added, changed or removed, an account removed or
    /// made owner or not): every open file checks again who may still have it open. Someone who
    /// lost access is told and disconnected; someone whose role changed gets the file again as
    /// a viewer or an editor. Cheap: one message per open file; the check runs in each room.
    pub fn recheck_access(&self) {
        for tx in self.map.lock().unwrap_or_else(|e| e.into_inner()).values() {
            let _ = tx.send(RoomMsg::Recheck);
        }
        self.here.recheck();
    }
}

/// Card 303 8a (G2): THE role check for a live file, used by joining and by every recheck.
/// The file is judged where it is NOW, never at its stored index path: `path_of` first (it
/// re-syncs the index when the stored path is gone), then the access view read after it. In a
/// shared drive: exactly the member role there (a file moved in by hand takes the drive role).
/// Fails closed: a view that still disagrees with where the file is gives no access rather than a
/// role from the old place. `None`: something could not be read, so nobody can tell (card 518);
/// that is neither a role nor "no access". Call under the store lock.
pub(crate) fn live_role(app: &crate::App, user: Option<&crate::auth::User>, file: &str) -> Option<crate::sharing::Role> {
    let failed = crate::store::failed_reads::count_here_but_locks();
    let role = live_role_at(app, user, file, app.store.path_of(file).ok()?);
    (failed == crate::store::failed_reads::count_here_but_locks()).then_some(role)
}

/// [`live_role`] with the file's place already found (`now`, from `path_of` or [`recheck_place`]):
/// a recheck finds it once for the whole room, not once per person (data review S1).
/// Call under the store lock.
fn live_role_at(app: &crate::App, user: Option<&crate::auth::User>, file: &str, now: Option<String>) -> crate::sharing::Role {
    role_in(app, &crate::sharing::Access::new(&app.store, app.auth, user), user, file, now)
}

/// [`live_role_at`] with `user`'s view already made (here.rs: one view for all their files).
pub(crate) fn role_in(
    app: &crate::App,
    a: &crate::sharing::Access,
    user: Option<&crate::auth::User>,
    file: &str,
    now: Option<String>,
) -> crate::sharing::Role {
    use crate::sharing::Role;
    if a.cannot_tell(file) {
        crate::store::failed_reads::count_one();
        return Role::None;
    }
    let Some(now) = now.filter(|_| app.auth && app.store.spaces) else { return a.file_role(file) };
    // A drive's file, also in a second copy of the files (card 407). The view leaves such a file
    // out, and `file_role` gives the server's owner every id it doesn't know, so it is asked first.
    if let Some(drive) = a.unseen_drive(&now) {
        // Card 518: "not in it", or the view was made while this drive's record could not be read.
        // Only its own drive is asked; unless that says no too, nobody can tell.
        if !matches!(crate::drives::has_member(&app.store, drive, user.map_or("", |u| &u.username)), Ok(false)) {
            crate::store::failed_reads::count_one();
        }
        return Role::None;
    }
    if a.in_drive(&now) {
        return a.folder_role(&now);
    }
    match a.file_paths.get(file) {
        Some(stored) if *stored != now => Role::None,
        _ => a.file_role(file),
    }
}

/// Where an open file is, for a recheck (card 303 8a, data review S1/S2).
enum Place {
    /// Its path now (`None`: the id names no file any more).
    At(Option<String>),
    /// The place could not be read (a network-share hiccup), with the file's last indexed path.
    /// Nobody gains anything on it; a removal, unshare or link revoke still cuts off (review r2 M1).
    Unreadable(Option<String>),
}

/// Test counters per file id: (rechecks with people in the room, places looked up), and whether
/// reading the place fails (a stand-in for a NAS error, data review S2).
#[cfg(test)]
pub(crate) static PLACE_TEST: Mutex<std::collections::BTreeMap<String, (usize, usize, bool)>> = Mutex::new(std::collections::BTreeMap::new());

/// Finds the open file's place ONCE for a whole recheck, and never walks the store while holding
/// the store lock (every request waits on it; card 187 moved walks off it). Still at its indexed
/// path: that path (one cheap check). Path gone: a walk made WITHOUT the lock, merged under it the
/// way the background walk is (`rewalk_merge` drops an id only after a fresh check on disk). A read
/// error other than "not there" gives `Unreadable`, and nobody is walked or cut off for it.
fn recheck_place(app: &crate::App, file: &str) -> Place {
    #[cfg(test)]
    {
        let mut t = PLACE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let e = t.entry(file.to_string()).or_default();
        e.1 += 1;
        if e.2 {
            drop(t);
            let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
            return Place::Unreadable(app.store.load_index().get(file).cloned());
        }
    }
    let stored = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        let stored = app.store.load_index().get(file).cloned();
        match stored {
            Some(p) if app.store.safe_file(&p).is_some() => return Place::At(Some(p)),
            None => return Place::At(None),
            Some(p) => p,
        }
    };
    if let Err(e) = std::fs::symlink_metadata(app.store.full(&stored))
        && !matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory)
    {
        return Place::Unreadable(Some(stored));
    }
    // Card 177 merge with #846: `walk_checked` says whether every folder was read, and that is
    // passed on, so ids drop only after a complete walk (a hand move gives the file a new id, and
    // the old id must drop for the old place's roles to end; live_drives_tests (5)). A partial
    // walk drops nothing and proves nothing about where the file went: treated like an
    // unreadable place (nobody gains, removal still wins), and the next recheck tries again.
    let (files, folders, complete) = app.store.walk_checked();
    let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
    match app.store.rewalk_merge(&files, &folders, complete) {
        Ok(changed) if !complete => {
            if changed {
                crate::listcache::changed();
            }
            Place::Unreadable(Some(stored))
        }
        Ok(changed) => {
            if changed {
                crate::listcache::changed();
            }
            Place::At(app.store.load_index().get(file).filter(|p| app.store.safe_file(p).is_some()).cloned())
        }
        Err(_) => Place::Unreadable(Some(stored)),
    }
}

// ---------------------------------------------------------------- connections

pub async fn ws(State(app): State<Shared>, headers: HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    let lines::Caller { user, device, revoked, line } = match lines::caller(&app, &headers) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    // A tab's biggest message is a change sent whole; packed it stays well under MAX_FRAME (and
    // a frame may unpack to at most sync::MAX_UNPACKED).
    upgrade
        .max_message_size(sync::MAX_FRAME)
        .max_frame_size(sync::MAX_FRAME)
        .on_upgrade(move |socket| connection(app, socket, user, device, revoked, line))
}

/// Whether a file open in a room imports from `file`, directly or through at most `hops` more
/// files (card #73: a closed file in the middle of a chain is woken only for someone).
fn open_downstream(map: &HashMap<String, Sender<RoomMsg>>, index: &crate::imports::ImportIndex, file: &str, hops: usize) -> bool {
    let mut seen = std::collections::HashSet::from([file.to_string()]);
    let mut level = vec![file.to_string()];
    for _ in 0..hops {
        let mut next = Vec::new();
        for f in &level {
            for dest in index.importers(f) {
                if map.contains_key(&dest) {
                    return true;
                }
                if seen.insert(dest.clone()) {
                    next.push(dest);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    false
}

fn text(m: &ToClient) -> String {
    serde_json::to_string(m).unwrap_or_default()
}

/// `sync::Person::can`. A commenter only views a spreadsheet (`Role::Comment`).
fn can_word(can_edit: bool) -> String {
    if can_edit { "edit" } else { "view" }.into()
}

/// A person for the log: their username, or "a guest" with sign-in off.
fn who(user: &Option<crate::auth::User>) -> String {
    user.as_ref().map_or_else(|| "a guest".to_string(), |u| u.username.clone())
}

/// One tab's connection, until it closes or the sign-in it was opened with is over (lines.rs).
async fn connection(
    app: Shared,
    mut socket: WebSocket,
    user: Option<crate::auth::User>,
    device: Option<String>,
    revoked: tokio::sync::watch::Receiver<u64>,
    line: Option<Arc<Line>>,
) {
    let name = who(&user);
    let mut joined = None;
    let over = tokio::select! {
        biased;
        () = lines::over(&app, line.as_ref()) => true,
        () = serve(&app, &mut socket, user, device, revoked, line.clone(), &mut joined) => false,
    };
    if let Some((file, client)) = joined {
        app.rooms.send(&app, &file, RoomMsg::Leave { client });
    }
    if over {
        crate::log::note(&app.store, &format!("a page of {name} was closed off: its sign-in is over"));
        lines::close(&mut socket).await;
    }
}

/// `joined`: the file and the connection's name there, once it is in the file's room.
async fn serve(
    app: &Shared,
    socket: &mut WebSocket,
    user: Option<crate::auth::User>,
    device: Option<String>,
    mut revoked: tokio::sync::watch::Receiver<u64>,
    line: Option<Arc<Line>>,
    joined: &mut Option<(String, String)>,
) {
    // The first message says which file.
    let (file, tab, have, last) = loop {
        match socket.recv().await {
            Some(Ok(Message::Text(t))) => match serde_json::from_str::<ToServer>(&t) {
                Ok(ToServer::Hello { file, build, client, protocol, have, page, last }) => {
                    // Only a different protocol needs the tab to reload (not every new build).
                    if needs_reload(protocol) {
                        crate::log::note(&app.store, &format!("tab of {} on an older Starbase (build {build:?}) asked to reload", who(&user)));
                        let _ = socket.send(Message::Text(text(&ToClient::Reload).into())).await;
                        return;
                    }
                    // Card 424: a tab loaded for somebody else does not join as the person signed in now.
                    // A message, never "no access": the tab keeps its unsent changes and tries again.
                    if let (Some(page), Some(me)) = (&page, &user)
                        && let Some(why) = crate::page_person::why_not(app, page.as_bytes(), me, true)
                    {
                        let _ = socket.send(Message::Text(text(&ToClient::OtherPerson { text: why }).into())).await;
                        return;
                    }
                    // Only for undo after reconnecting (with the username); kept short.
                    let tab: String = client.chars().take(64).collect();
                    break (file, tab, have, last);
                }
                // A tab older than protocol 3 sends `{"t": "hello", …}` without "c": it reads our
                // Reload (`{"t": "reload"}`) the same as before, and gets the new app.
                Err(_) if t.contains("\"hello\"") => {
                    crate::log::note(&app.store, &format!("tab of {} on an older Starbase asked to reload", who(&user)));
                    let _ = socket.send(Message::Text(text(&ToClient::Reload).into())).await;
                    return;
                }
                _ => return,
            },
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            _ => return,
        }
    };
    // Only people the file is shared with get in; viewers can't change it. The role is checked
    // before anything is noted, and the file id (the tab's text) is logged only quoted.
    // Card 518: when a record can't be read the connection just ends. Never "no access": on that the
    // tab throws away what it hasn't sent; now it keeps it and tries again.
    let judged = {
        let (app, user) = (app.clone(), user.clone());
        crate::lockstat::spawn_blocking(move || {
            let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::listcache::changed();
            let mut file = file;
            let mut role = live_role(&app, user.as_ref(), &file)?;
            if role == crate::sharing::Role::None {
                // Card 303: a drive file one is not in (the server owner too) joins as a made-up id would.
                let seen = crate::sharing::seen_id(&app.store, app.auth, user.as_ref(), &file);
                if seen != file {
                    file = seen;
                    role = live_role(&app, user.as_ref(), &file)?;
                }
            }
            if role == crate::sharing::Role::None {
                crate::log::note(&app.store, &format!("{} was refused file {file:?} (no access)", who(&user)));
                return Some((file, role));
            }
            if let Some(u) = &user {
                let _ = crate::spaces::note_opened(&app.store, u, &file);
            }
            let name = app.store.path_of(&file).ok().flatten().unwrap_or_else(|| format!("{file:?}"));
            crate::log::note(&app.store, &format!("{} opened {name}", who(&user)));
            Some((file, role))
        })
        .await
    };
    let Ok(Some((file, role))) = judged else { return };
    if role == crate::sharing::Role::None {
        let _ = socket.send(Message::Text(text(&ToClient::NoAccess { text: NO_ACCESS.into() }).into())).await;
        return;
    }
    // Only spreadsheets have a live room: a document opens in Starbase Docs, and any other file
    // (a photo, a PDF…) is never read or saved as a spreadsheet.
    let path = {
        let (app, file) = (app.clone(), file.clone());
        crate::blocking(&app, move |app| app.store.path_of(&file).ok().flatten()).await.flatten()
    };
    let refuse = match path.as_deref() {
        Some(p) if crate::store::is_doc(p) => Some("That's a document: open it in Starbase Docs."),
        Some(p) if !crate::store::is_editable(p) => Some("That file isn't a spreadsheet: open it from Starbase Drive."),
        _ => None,
    };
    if let Some(why) = refuse {
        let _ = socket.send(Message::Text(text(&ToClient::Message { text: why.into() }).into())).await;
        return;
    }
    let can_edit = role >= crate::sharing::Role::Edit;
    // The connection's name is the server's, never the tab's: a tab can't speak as another.
    let client = format!("c{}", NEXT_CONNECTION.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let (out, mut outbox) = unbounded_channel::<String>();
    let _open = app.rooms.ending.socket();
    let name = who(&user);
    *joined = Some((file.clone(), client.clone()));
    app.rooms.send(app, &file, RoomMsg::Join { client: client.clone(), tab, user, can_edit, out, have, last, line });
    // A ping now and then keeps proxies from closing a quiet connection.
    let mut ping = tokio::time::interval(Duration::from_secs(30));
    ping.tick().await;
    loop {
        tokio::select! {
            // A device was removed: if it was this one, the connection ends now.
            gone = revoked.changed(), if device.is_some() => {
                let token_hash = device.as_deref().unwrap_or_default();
                if gone.is_err() || !crate::devices::is_live(&app.store, token_hash) {
                    crate::log::note(&app.store, &format!("{name}'s desktop app was disconnected (device removed)"));
                    let _ = socket.send(Message::Text(text(&ToClient::NoAccess { text: DEVICE_REMOVED.into() }).into())).await;
                    break;
                }
            },
            _ = ping.tick() => {
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            },
            incoming = socket.recv() => {
                // Big messages come compressed, as binary frames (sync::pack).
                let t = match incoming {
                    Some(Ok(Message::Text(t))) => Ok(t.to_string()),
                    Some(Ok(Message::Binary(b))) => crate::lockstat::spawn_blocking(move || sync::unpack(&b)).await.unwrap_or_else(|e| Err(e.to_string())),
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    _ => break,
                };
                match t.and_then(|t| serde_json::from_str::<ToServer>(&t).map_err(|e| e.to_string())) {
                    Ok(msg) => app.rooms.send(app, &file, RoomMsg::From { client: client.clone(), msg }),
                    Err(e) => {
                        let _ = socket.send(Message::Text(text(&ToClient::Message { text: format!("bad message: {e}") }).into())).await;
                    }
                }
            },
            outgoing = outbox.recv() => match outgoing {
                Some(t) => {
                    let m = if t.len() >= sync::PACK_FROM {
                        match crate::lockstat::spawn_blocking(move || sync::pack(&t).ok_or(t)).await {
                            Ok(Ok(packed)) => Message::Binary(packed.into()),
                            Ok(Err(t)) => Message::Text(t.into()),
                            Err(_) => break,
                        }
                    } else {
                        Message::Text(t.into())
                    };
                    if socket.send(m).await.is_err() {
                        break;
                    }
                }
                // The room let this tab go (or ended with the server).
                None => {
                    stop::goodbye(socket).await;
                    break;
                }
            },
        }
    }
}

// ---------------------------------------------------------------- rooms

const NO_ACCESS: &str = "You don't have access to this file.";
/// A change number the server can't remember (`taken::can_keep`).
const NO_NUMBER: &str = "This change has no number the server can keep. Please reload the page.";
const DEVICE_REMOVED: &str = "This app was disconnected from your account. Connect it again to carry on.";

/// The way to one tab. Once its sign-in is over (lines.rs) nothing more is taken from it or handed to it.
struct Out {
    to: UnboundedSender<String>,
    /// None: a desktop app, or sign-in off.
    line: Option<Arc<Line>>,
    /// While nobody can tell who may still have the file open (`Room::held`): what is to go out then.
    waits: RefCell<Option<Vec<String>>>,
}

impl Out {
    fn is_over(&self) -> bool {
        self.line.as_ref().is_some_and(|l| l.is_over())
    }

    fn send(&self, message: String) {
        if self.is_over() {
            return;
        }
        match self.waits.borrow_mut().as_mut() {
            Some(waits) => waits.push(message),
            None => drop(self.to.send(message)),
        }
    }

    /// From now on nothing goes out ([`Self::go_on`], [`Self::forget_waiting`]).
    fn wait(&self) {
        self.waits.borrow_mut().get_or_insert_default();
    }

    fn go_on(&self) {
        for message in self.waits.take().unwrap_or_default() {
            self.send(message);
        }
    }

    fn forget_waiting(&self) {
        self.waits.take();
    }
}

struct Client {
    out: Out,
    can_edit: bool,
    /// Who it is (None: a guest, with sign-in off), to check their access again.
    user: Option<crate::auth::User>,
    /// The account of that person when this tab joined.
    account: away::Account,
    /// Whose undo history this tab uses: the username and the tab's own id, so the same tab
    /// can undo its earlier changes after reconnecting but nobody can undo as someone else.
    undo_as: String,
    /// Its name in `Room::marks` (None: a tab that sent no id, which nothing can be kept for), and
    /// the number of its last change answered here or before it joined.
    mark: Option<String>,
    answered: u64,
    /// When this tab was last sent the whole file on asking (Resync), and whether it asked again
    /// since (answered once RESYNC_GAP has passed).
    resync_at: Option<Instant>,
    resync_wanted: bool,
    person: sync::Person,
    /// Where the tab is (its last Presence), sent to people who join later.
    presence: Option<(usize, gridcraft_engine::selection::Selection)>,
    /// Waiting for this change as its finished state (after NeedState); other changes from
    /// this tab are dropped until it comes, and the tab sends them again. With the command it was.
    blocked: Option<(u64, String)>,
    /// Card 529, for a tab too old to say when a change was `made`: it sends what waited in it with
    /// the newest revision instead, right after a Welcome, and only then says where it is (Presence).
    /// Until then such a change on a revision up to the second counts as made on the first, the last
    /// one it surely had (0: not known). It stays while a finished state is awaited (NeedState), which that
    /// tab then sends with all that waited behind it.
    waited: Option<(u64, u64)>,
}

#[derive(Clone)]
struct Step {
    /// Whose change it is (`Client::undo_as`).
    by: String,
    before: Arc<Workbook>,
    after: Arc<Workbook>,
    /// Its undo and redo do the same.
    moves: Moves,
    /// What it put in, took out and moved, as far as that is known (`sync::apply_noting`).
    edits: Arc<[(String, Edit)]>,
}

/// One step of `Room::seq`.
struct Revision {
    seq: u64,
    /// The connection that made it or asked for it ("": the server itself).
    conn: String,
    /// Its `Room::tab_key`: whose tab, the same after reconnecting.
    tab: String,
    made: Made,
}

enum Made {
    Edit,
    /// An undo or redo the server did for a tab.
    Undo,
    /// Values from other files (IMPORTRANGE): the server puts them back after any change.
    Imports,
    /// The file replaced, or sheets added from another file.
    Server,
    /// Nothing changed: a change of `tab` was refused (`Room::refused`).
    Refusal,
}

/// Card 529: a revision after which a cell may have another address, or other rows are hidden.
struct Mover {
    seq: u64,
    moves: Moves,
    conn: String,
    tab: String,
    /// An undo or redo: not on the screen of the tab that asked either, until it hears.
    undo: bool,
}

/// The most of them a room keeps; what was made before the forgotten ones is refused.
const MOST_MOVERS: usize = if cfg!(test) { 40 } else { 10_000 };

/// A tab's change was refused (card 401): what the same tab did before it hears of that was done on
/// a screen that never was in the file.
struct Refused {
    /// The revision that says so. A change made on an older one was made before hearing it.
    at: u64,
    /// The revision of the first refusal the tab had not heard of when the later ones came.
    first: u64,
    /// The revision of the last one that could move cells or sheets (`sync::could_move`), 0: none.
    /// Until the tab has heard of it, what it types may mean another place.
    moved_at: u64,
    /// Why its later changes are refused too, and who made the file's last change.
    why: &'static str,
    last: String,
    /// A tab too old to say what it has heard was told once that its undo wasn't done.
    undo_told: bool,
}

/// Who a `Room::tab_key` belongs to: the username, or for a guest that one tab.
fn person(tab: &str) -> &str {
    match tab.split_once('/') {
        Some((name, _)) if !name.is_empty() => name,
        _ => tab,
    }
}

/// Where a room's revisions start: at the clock (microseconds), so a revision number of an earlier
/// room of the same file (closed, or before a restart) is below all of ours, never one of them.
fn first_revision() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros() as u64;
    t - t % CHECK_EVERY
}

struct Room {
    app: Shared,
    file: String,
    session: Session,
    seq: u64,
    clients: HashMap<String, Client>,
    history: VecDeque<Step>,
    /// What was undone, for redo: until its tab changes something else, also after it reconnected.
    undone: VecDeque<Step>,
    /// Who made each recent revision, to tell whether a tab's change was made on exactly what
    /// the server had (then its fingerprint must match, and whole sheets may go in).
    revisions: VecDeque<Revision>,
    /// Those that could move cells, for longer (`strayed`), and the last one forgotten (0: none).
    movers: VecDeque<Mover>,
    movers_forgot: u64,
    /// The last revision each tab (by `tab_key`) surely had, for `Client::waited`.
    knew: HashMap<String, u64>,
    /// Each tab's last refused change (by `tab_key`), kept while the room is open.
    refused: HashMap<String, Refused>,
    /// Which changes of each tab were taken, as far as the open file knows.
    marks: taken::Marks,
    /// When the file was last saved here (Unix seconds; before that, when it was opened).
    saved_at: i64,
    dirty_since: Option<Instant>,
    last_change: Instant,
    save_failed_at: Option<Instant>,
    empty_since: Option<Instant>,
    guests: u32,
    /// The file's version on disk when we last read or wrote it, and when we last looked.
    disk: Option<String>,
    disk_checked: Instant,
    /// It was replaced through the files API: looked at again as soon as no save runs (card 682).
    look_now: bool,
    /// When the preview picture was last drawn (at most once a minute while people edit).
    thumb_at: Option<Instant>,
    /// Where the file is (its path in the store), to notice it being moved or binned.
    path: Option<String>,
    /// Where it was last seen, also while it can't be found (card 640); None once it is in the Bin.
    last_place: Option<String>,
    /// The account in whose space that is, as it was when the file was first seen there.
    space: Option<away::Account>,
    /// How often it was looked for since it went, and when last.
    looks: away::Looks,
    /// Who made the last change not yet saved (for "Last changed by" in Details).
    last_editor: Option<away::Account>,
    /// The last change made here (username, Unix seconds): kept after saving, for newcomers.
    last_edit: Option<(String, i64)>,
    /// The last "couldn't save" told to everyone, so it isn't repeated every 10 s.
    told: Option<String>,
    /// The reason the last safety copy couldn't be written (told once, until a copy works).
    copy_told: Option<String>,
    /// Failed safety-copy attempts in a row, and when the last one was (back-off, card 315).
    copy_fails: u32,
    copy_failed_at: Option<Instant>,
    /// `seq` right after the file was read: while it's still that, the room's workbook is
    /// exactly what opening the file gives, so a tab that opened that version needn't get it.
    pristine_seq: Option<u64>,
    /// The hash of the file as it was read, the revisions of earlier rooms that showed exactly
    /// that, and the one it is here (`points::opened`).
    read_sha: String,
    same: (Vec<u64>, u64),
    /// The whole-file fingerprint and the `seq` it is for (worked out once per revision).
    hash: Option<(u64, String)>,
    /// A save running in the background: the `seq` it saves and where its result comes.
    saving: Option<(u64, std::sync::mpsc::Receiver<Saved>)>,
    /// When everyone's access was last checked again.
    access_checked: Instant,
    /// Some: at the last check nobody could tell who may still have the file open. Everybody stays,
    /// and what came since waits here, in order, until the check can be made.
    held: Option<VecDeque<RoomMsg>>,
    /// The tab that made the last change and the sheet it is on: the file is saved open on that
    /// sheet, so a download or another device opens where the work was (each tab itself reopens
    /// where its person last was, remembered in the browser).
    last_sheet: Option<(String, usize)>,
    /// There was more than one sheet here since the file was read or saved (card 667).
    several: bool,
    /// The file itself holds more than one sheet: a .csv that is really a workbook, as an older Starbase left some.
    file_several: bool,
    /// Where everything typed in such a file goes ([`Room::keep_sheets`]).
    kept: Option<away::Kept>,
    /// All sheets went into a copy, because the file holds only one ([`Room::keep_sheets`]).
    sheets_kept: bool,
    /// The workbook as this file last told the files importing from it (None while nobody
    /// imports from it), and changes not announced yet: (first seen, last seen, at `seq`).
    announced: Option<Arc<Workbook>>,
    pending: Option<(Instant, Instant, u64)>,
    /// The files the announcements behind the changes not announced yet passed through (passed
    /// on when this file announces in turn). Each read carries its own announcement's chain,
    /// added here only when its result changed something: one slot overwritten by the next
    /// announcement, or cleared by another read, lost a loop on a busy machine (card #73).
    chain_in: Vec<String>,
    /// Counts the reads started and the circular marks made. Per import (source, range): the
    /// number of the latest one. A read that comes back after a later read or mark of the same
    /// import is out of date and dropped: an old read finishing late must not overwrite
    /// circular (card #73, a loop of imports flaked on a busy CI runner).
    import_seq: u64,
    import_asked: HashMap<(String, String), u64>,
}

/// What a background save reports.
struct Saved {
    result: Result<Option<String>, SaveError>,
    /// It had more than one sheet.
    several: bool,
    /// The editor it noted (given back on failure, for the next try).
    editor: Option<away::Account>,
}

/// Why a save didn't happen.
enum SaveError {
    /// The file changed on disk since we read it: never write over that.
    Outside,
    /// The file holds one sheet, and there are more here (card 667): nothing was written.
    Sheets,
    Failed(Why),
}

/// Why something could not be saved.
struct Why {
    /// What people read.
    said: String,
    /// What the log gets: the system's own words.
    detail: String,
}

impl<T: Into<String>> From<T> for Why {
    fn from(why: T) -> Why {
        let said = why.into();
        Why { detail: said.clone(), said }
    }
}

const CANT_WRITE: &str = "the server couldn't write the file";
const NOT_FOUND: &str = "the file can't be found right now";

/// The usual reasons in plain words.
fn plain(e: &std::io::Error) -> Why {
    use std::io::ErrorKind as Kind;
    let said = match e.kind() {
        Kind::StorageFull | Kind::QuotaExceeded => "there is no space left on the server",
        Kind::NotFound | Kind::NotADirectory => "a folder it needs is gone on the server",
        Kind::PermissionDenied | Kind::ReadOnlyFilesystem => "Starbase isn't allowed to write in its folder on the server",
        _ => CANT_WRITE,
    };
    Why { said: said.into(), detail: e.to_string() }
}

impl Room {
    fn run(app: Shared, file: String, rx: Receiver<RoomMsg>) {
        let mut room = Room {
            app,
            file,
            session: Session::new(),
            seq: first_revision(),
            clients: HashMap::new(),
            history: VecDeque::new(),
            undone: VecDeque::new(),
            revisions: VecDeque::new(),
            movers: VecDeque::new(),
            movers_forgot: 0,
            knew: HashMap::new(),
            refused: HashMap::new(),
            marks: taken::Marks::of(None, None),
            saved_at: now() as i64,
            dirty_since: None,
            last_change: Instant::now(),
            save_failed_at: None,
            empty_since: Some(Instant::now()), // until someone joins (a room opened only to add sheets closes too)
            guests: 0,
            disk: None,
            disk_checked: Instant::now(),
            look_now: false,
            thumb_at: None,
            path: None,
            last_place: None,
            space: None,
            looks: away::Looks::default(),
            last_editor: None,
            last_edit: None,
            told: None,
            copy_told: None,
            copy_fails: 0,
            copy_failed_at: None,
            pristine_seq: None,
            read_sha: String::new(),
            same: (Vec::new(), 0),
            hash: None,
            saving: None,
            access_checked: Instant::now(),
            held: None,
            last_sheet: None,
            several: false,
            file_several: false,
            kept: None,
            sheets_kept: false,
            announced: None,
            pending: None,
            chain_in: Vec::new(),
            import_seq: 0,
            import_asked: HashMap::new(),
        };
        let opened = room.open();
        if opened.is_ok() {
            room.note_opened();
            room.refresh_imports(None);
        }
        loop {
            let got = rx.recv_timeout(Duration::from_millis(250));
            // Card 419: a message still waiting is not taken (its tab sends the change again).
            if room.app.rooms.ending.begun() {
                room.finish();
                return;
            }
            match got {
                Ok(msg) => {
                    if let Err(why) = &opened {
                        // The file couldn't be read: say so to whoever joins, and close.
                        if let RoomMsg::Join { out, user, .. } = msg {
                            // Card 252: the server's words name the file's real folder.
                            let why = crate::hidepath::shown_text(&room.app.store, user.as_ref(), why);
                            let _ = out.send(text(&ToClient::Message { text: why }));
                        }
                        room.close(&rx);
                        return;
                    }
                    room.handle(msg);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            room.save_finished();
            // Not while our own save writes the file: that would look like a change from outside.
            if room.saving.is_none() && (room.look_now || room.disk_checked.elapsed() >= DISK_CHECK) {
                room.check_disk();
            }
            if room.access_checked.elapsed() >= if room.held.is_some() { RECHECK_AGAIN } else { RECHECK } {
                room.recheck();
            }
            room.serve_resyncs();
            room.announce_if_due();
            room.save_if_due(false);
            if room.clients.is_empty()
                && room.dirty_since.is_none()
                && room.saving.is_none()
                && room.empty_since.is_some_and(|t| t.elapsed() > EMPTY_FOR)
                && room.close(&rx)
            {
                return;
            }
        }
    }

    /// Takes the room out of the list, unless a message is waiting (someone just joined).
    fn close(&mut self, rx: &Receiver<RoomMsg>) -> bool {
        let mut map = self.app.rooms.map.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(msg) = rx.try_recv() {
            drop(map);
            self.handle(msg);
            return false;
        }
        map.remove(&self.file);
        self.app.rooms.replacements.closes(&self.file);
        true
    }

    fn open(&mut self) -> Result<(), String> {
        let (path, bytes, written) = {
            let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::listcache::changed();
            let path = self
                .app
                .store
                .path_of(&self.file)
                .map_err(|e| format!("Can't read the file list: {e}"))?
                .ok_or("This file isn't on the server any more.")?;
            let full = self.app.store.full(&path);
            self.path = Some(path.clone());
            self.seen_at(&path);
            let bytes = std::fs::read(&full).map_err(|e| format!("Can't read the file: {e}"))?;
            self.disk = self.app.store.version_of(&full).ok();
            self.disk_checked = Instant::now();
            // After the bytes: replaced in between, it is too new rather than too old.
            let written = std::fs::metadata(&full).and_then(|m| m.modified()).ok();
            (path, bytes, written)
        };
        // Not "now": a file nobody has changed since last week was saved last week (card 640). Whoever
        // changed it here before that is named only if the file is still as they left it.
        self.saved_at = written.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or_else(|| now() as i64, |d| d.as_secs() as i64);
        self.last_edit = None;
        self.read_sha = points::hash(&bytes);
        let region = crate::text_region::of_file(&self.app.store, &path);
        let mut s = crate::text_region::open(&crate::store::base_of(&path), &bytes, &region).map_err(|e| format!("Can't open the file: {e}"))?;
        // StarSheets' section of the file: Google Sheets' Clip back onto the cells, and the
        // imports the file last showed (the room may have closed since; nothing is fetched).
        let taken = s.active_mut().and_then(|d| sync::taken::take(Arc::make_mut(&mut d.wb)));
        self.marks = taken::Marks::of(taken, written);
        sync::from_host_recalc(&mut s);
        self.session = s;
        self.file_several = self.wb().is_some_and(|wb| wb.sheets.len() > 1);
        self.several = self.file_several;
        self.kept = None;
        self.pristine_seq = Some(self.seq);
        Ok(())
    }

    fn wb(&self) -> Option<Arc<Workbook>> {
        self.session.active().map(|d| d.wb.clone())
    }

    fn to(&self, client: &str, m: &ToClient) {
        if let Some(c) = self.clients.get(client) {
            c.out.send(text(m));
        }
    }

    /// Card 252: a message that may name a folder, worded for each tab's own person.
    fn all_each(&self, make: impl Fn(&Client) -> ToClient) {
        for c in self.clients.values() {
            c.out.send(text(&make(c)));
        }
    }

    fn all(&self, m: &ToClient) {
        let t = text(m);
        for c in self.clients.values() {
            c.out.send(t.clone());
        }
    }

    /// Who changed the file last and when: this room's own last change, else the one noted at
    /// the last save. Shown as the person's display name, or "you" to that person (`user`).
    fn last_edit_now(&self, user: Option<&crate::auth::User>) -> Option<sync::LastEdit> {
        let (username, at) = self.last_edit.clone().or_else(|| crate::lastsave::made_by(&self.app.store, &self.file, self.saved_at))?;
        if user.is_some_and(|u| u.username == username) {
            return Some(sync::LastEdit { by: "you".into(), at });
        }
        let by = crate::auth::users(&self.app.store).into_iter().find(|u| u.username == username).map(|u| u.name).unwrap_or(username);
        Some(sync::LastEdit { by, at })
    }

    /// The whole workbook to send, with what its formulas spill.
    fn snapshot(&self) -> (sync::Whole, Vec<sync::SheetSpill>) {
        match self.wb() {
            Some(wb) => (sync::workbook_json(&wb), sync::workbook_spills(&wb)),
            None => (serde_json::value::to_raw_value(&serde_json::Value::Null).expect("null"), Vec::new()),
        }
    }

    /// The fingerprint of the whole workbook now (worked out once per revision).
    fn whole_hash(&mut self) -> String {
        if let Some((seq, h)) = &self.hash
            && *seq == self.seq
        {
            return h.clone();
        }
        let h = self.wb().map(|wb| sync::fingerprint(&wb)).unwrap_or_default();
        self.hash = Some((self.seq, h.clone()));
        h
    }

    /// Welcome for a tab: without the workbook when the tab already opened exactly this version
    /// and nothing has changed here since (it checks the fingerprint, and asks again if it differs).
    /// `last`: the revision of the copy it has, when it was here before.
    fn welcome(
        &mut self,
        (have, last): (Option<String>, Option<u64>),
        can_edit: bool,
        you: &str,
        mark: Option<&str>,
        user: Option<&crate::auth::User>,
    ) -> ToClient {
        let you = you.to_string();
        let last_edit = self.last_edit_now(user);
        let done = self.marks.done(mark.unwrap_or_default());
        let same = have.is_some() && have == self.disk && self.pristine_seq == Some(self.seq) && self.dirty_since.is_none();
        if same {
            crate::log::note(
                &self.app.store,
                &format!("{}: the tab already had this version (sent a check, not the file)", self.path.clone().unwrap_or_default()),
            );
            return ToClient::Welcome {
                seq: self.seq,
                workbook: None,
                spills: Vec::new(),
                hash: Some(self.whole_hash()),
                can_edit,
                last_edit,
                you,
                done,
                dirty: false,
                save_problem: None,
                saved_at: Some(self.saved_at),
                binned: self.path.is_none(),
                since: None,
            };
        }
        let (workbook, spills) = self.snapshot();
        let unsaved = self.dirty_since.is_some();
        let problem = self.told.as_deref().or(self.copy_told.as_deref()).filter(|_| unsaved);
        let kept = self.kept.as_ref().map(|kept| self.kept_for(kept, user));
        let dirty = unsaved || kept.is_some(); // not in this file
        let save_problem = problem.map(|why| self.not_saved_for(user, why)).or(kept);
        ToClient::Welcome {
            seq: self.seq,
            workbook: Some(workbook),
            spills,
            hash: None,
            can_edit,
            last_edit,
            you,
            done,
            dirty,
            save_problem,
            saved_at: Some(self.saved_at),
            binned: self.path.is_none(),
            since: last.and_then(|last| self.nothing_moved(last)),
        }
    }

    /// While nobody can tell who may have the file open: keeps `msg` for later, unless it is one that
    /// needs no answer to that. Sheets to add are refused, as the person who asks waits for it.
    fn hold(&mut self, msg: RoomMsg) -> Option<RoomMsg> {
        let Some(held) = &mut self.held else { return Some(msg) };
        match msg {
            RoomMsg::Recheck | RoomMsg::Stop | RoomMsg::Workbook { .. } => return Some(msg),
            RoomMsg::AddSheets { reply, .. } => {
                let _ = reply.send(Err(crate::store::failed_reads::NOT_SAVED.into()));
            }
            msg => {
                // Of one tab's moves about the sheet only the last counts.
                let place = |m: &RoomMsg| match m {
                    RoomMsg::From { client, msg: ToServer::Presence { .. } } => Some(client.clone()),
                    _ => None,
                };
                if place(&msg).is_some() && held.back().and_then(place) == place(&msg) {
                    held.pop_back();
                }
                held.push_back(msg);
            }
        }
        None
    }

    fn handle(&mut self, msg: RoomMsg) {
        let Some(msg) = self.hold(msg) else { return };
        match msg {
            RoomMsg::Join { client, tab, user, can_edit, out, have, last, line } => {
                let can_edit = can_edit && !self.is_cut();
                let out = Out { to: out, line, waits: RefCell::default() };
                // Names are the server's and never reused, so this doesn't happen; if it did, the
                // one already here stays (nobody can push someone else out).
                if self.clients.contains_key(&client) {
                    out.send(text(&ToClient::Message { text: "This connection is already open.".into() }));
                    return;
                }
                let undo_as = format!("{}/{tab}", user.as_ref().map_or("", |u| u.username.as_str()));
                let mark = (!tab.is_empty()).then(|| taken::name(&undo_as));
                // The tab has left its older connection. What that one still brings must not be
                // taken after this Welcome said what was: the tab sends it again here.
                if mark.is_some() {
                    self.clients.retain(|_, c| c.mark != mark);
                }
                let welcome = self.welcome((have, last), can_edit, &client, mark.as_deref(), user.as_ref());
                // Without the workbook: the tab has this very copy, also under what it did meanwhile.
                let has_it = matches!(welcome, ToClient::Welcome { workbook: None, .. }).then_some(self.seq);
                out.send(text(&welcome));
                let answered = mark.as_deref().map_or(0, |m| self.marks.last(m));
                // Without sign-in (STARBASE_AUTH=off) people are guests, numbered as they come.
                let can = can_word(can_edit);
                let person = match user.clone() {
                    Some(u) => sync::Person { client: client.clone(), username: u.username, name: u.name, colour: u.colour, can },
                    None => {
                        self.guests += 1;
                        let name = format!("Guest {}", self.guests);
                        let colour = starbase_design::people::css(starbase_design::people::person_colour(&name));
                        sync::Person { client: client.clone(), username: String::new(), name, colour, can }
                    }
                };
                for (other, c) in &self.clients {
                    if let Some((sheet, sel)) = &c.presence {
                        out.send(text(&ToClient::Presence { client: other.clone(), sheet: *sheet, sel: sel.clone() }));
                    }
                }
                let name = client.clone();
                let account = away::Account::now(&self.app.store, &person.username);
                self.clients.insert(
                    client,
                    Client {
                        out,
                        person,
                        can_edit,
                        user,
                        account,
                        undo_as,
                        mark,
                        answered,
                        resync_at: None,
                        resync_wanted: false,
                        presence: None,
                        blocked: None,
                        waited: None,
                    },
                );
                let waited = has_it.or_else(|| self.knew.get(&self.tab_key(&name)).copied()).unwrap_or(0);
                if let Some(c) = self.clients.get_mut(&name) {
                    c.waited = Some((waited, self.seq));
                }
                self.empty_since = None;
                self.people();
            }
            RoomMsg::Leave { client } => {
                if let Some(c) = self.clients.get(&client) {
                    let name = if c.person.username.is_empty() { c.person.name.clone() } else { c.person.username.clone() };
                    crate::log::note(&self.app.store, &format!("{name} closed {}", self.path.clone().unwrap_or_default()));
                }
                self.clients.remove(&client);
                self.people();
                if self.clients.is_empty() {
                    self.empty_since = Some(Instant::now());
                    self.save_if_due(true);
                }
            }
            RoomMsg::Replaced => self.look_now = true,
            RoomMsg::Recheck => self.recheck(),
            RoomMsg::AddSheets { name, bytes, by, reply } => {
                let _ = reply.send(self.add_sheets(&name, &bytes, &by));
            }
            RoomMsg::Workbook { reply } => {
                let _ = reply.send(self.wb());
            }
            RoomMsg::Imports { results, asked, chain } => self.imports_arrived(&results, asked, &chain),
            RoomMsg::RefreshImports { source } => self.refresh_imports(Some(&source)),
            RoomMsg::SourceChanged { source, change, chain } => self.source_changed(&source, &change, chain),
            RoomMsg::RereadImports => self.refresh_imports(None),
            RoomMsg::Stop => {}
            // From a connection that isn't (or is no longer) in the room, or whose sign-in is over:
            // nothing it says counts. No answer: the tab keeps it and sends it when signed in again.
            RoomMsg::From { client, .. } if self.clients.get(&client).is_none_or(|c| c.out.is_over()) => {}
            RoomMsg::From { client, msg }
                if matches!(msg, ToServer::Change { .. } | ToServer::Undo { .. } | ToServer::Redo { .. })
                    && !self.clients.get(&client).is_some_and(|c| c.can_edit) =>
            {
                let why = gridcraft_engine::VIEW_ONLY;
                let (cseq, answer) = match msg {
                    ToServer::Change { cseq, .. } => (cseq, ToClient::Rejected { cseq, why: why.into() }),
                    ToServer::Undo { cseq, .. } | ToServer::Redo { cseq, .. } => (cseq, ToClient::Undone { cseq, why: Some(why.into()) }),
                    _ => return,
                };
                // Remembered for someone who could edit until now: a later change that is
                // taken would else count this one as taken too. Others leave no trace.
                let c = self.clients.get(&client);
                if c.is_some_and(|c| cseq > c.answered && c.mark.as_deref().is_some_and(|m| self.marks.last(m) > 0)) && taken::can_keep(cseq) {
                    self.answered(&client, cseq, Some((why, self.seq + 1)));
                }
                self.to(&client, &answer);
            }
            RoomMsg::From { client, msg } => match msg {
                ToServer::Change { cseq, base, made, change } => self.change(&client, cseq, (base, made), change),
                ToServer::Undo { cseq, heard } => self.ask(&client, cseq, heard, false),
                ToServer::Redo { cseq, heard } => self.ask(&client, cseq, heard, true),
                ToServer::Resync => {
                    if let Some(c) = self.clients.get_mut(&client) {
                        c.resync_wanted = true;
                    }
                    self.serve_resyncs();
                }
                ToServer::Presence { sheet, sel } => {
                    if let Some(c) = self.clients.get_mut(&client) {
                        c.presence = Some((sheet, sel.clone()));
                        if c.blocked.is_none() {
                            c.waited = None;
                        }
                    }
                    if let Some((by, at)) = &mut self.last_sheet
                        && *by == client
                    {
                        *at = sheet;
                    }
                    let m = text(&ToClient::Presence { client: client.clone(), sheet, sel });
                    for (other, c) in &self.clients {
                        if *other != client {
                            c.out.send(m.clone());
                        }
                    }
                }
                ToServer::Dropped { cseq } => {
                    if let Some(c) = self.clients.get_mut(&client) {
                        c.blocked.take_if(|(waiting, _)| *waiting == cseq);
                    }
                }
                ToServer::Hello { .. } => {}
            },
        }
    }

    /// Tells everyone who has the file open (each tab learns which entry is its own).
    fn people(&self) {
        let mut people: Vec<sync::Person> = self.clients.values().map(|c| c.person.clone()).collect();
        people.sort_by(|a, b| a.name.cmp(&b.name).then(a.client.cmp(&b.client)));
        for (id, c) in &self.clients {
            c.out.send(text(&ToClient::People { people: people.clone(), you: id.clone() }));
        }
    }

    /// The file was just read, as revision `seq`.
    fn note_opened(&mut self) {
        let look = self.wb().map(|wb| sync::look(&wb)).unwrap_or_default();
        let shown = points::Shown { sha: self.read_sha.clone(), look };
        self.same = (points::opened(&self.app.store, &self.file, &shown, self.seq), self.seq);
    }

    /// Every revision after `base`, or None when that can't be told: `base` is above ours, from
    /// another room that showed other contents than we opened, or so old that its revisions are
    /// forgotten.
    fn since(&self, base: u64) -> Option<Vec<&Revision>> {
        let (same, opened) = &self.same;
        let base = if same.contains(&base) { *opened } else { base };
        let missed = self.seq.checked_sub(base)?;
        let since: Vec<&Revision> = self.revisions.iter().filter(|r| r.seq > base).collect();
        (since.len() as u64 == missed).then_some(since)
    }

    /// Whether every change after `base` came from `client`, so its change was made on exactly
    /// what the server has.
    fn same_base(&self, client: &str, base: u64) -> bool {
        self.since(base).is_some_and(|s| s.iter().all(|r| matches!(r.made, Made::Edit) && r.conn == client))
    }

    /// Whose tab this is, the same after reconnecting. A tab that sent no id is only itself.
    fn tab_key(&self, client: &str) -> String {
        match self.clients.get(client) {
            Some(c) if !c.undo_as.ends_with('/') => c.undo_as.clone(),
            Some(c) => format!("{}{client}", c.undo_as),
            None => format!("/{client}"),
        }
    }

    /// Card 401: why a finished state (whole sheets, all styles and the sheet list: a paste) made
    /// on revision `base` may not go in: it would undo what others did since. With the connection
    /// that made the last such change. None: only this tab's own changes came since, or imports,
    /// which the server puts back itself, or refusals (`unheard`). The tab always names the revision
    /// it really made the change on, also when it sends it much later (`queue::Pending::base`).
    fn late(&self, client: &str, base: u64) -> Option<(&'static str, String)> {
        let me = self.tab_key(client);
        let Some(since) = self.since(base) else { return Some((sync::LATE, String::new())) };
        let undone: Vec<&Revision> = since
            .into_iter()
            .filter(|r| match r.made {
                Made::Edit => r.tab != me,
                Made::Imports | Made::Refusal => false,
                Made::Undo | Made::Server => true,
            })
            .collect();
        let last = undone.last()?.conn.clone();
        let others = undone.iter().any(|r| match r.made {
            Made::Edit | Made::Undo => person(&r.tab) != person(&me),
            Made::Imports | Made::Server | Made::Refusal => false,
        });
        Some((if others { sync::LATE_OTHERS } else { sync::LATE }, last))
    }

    /// Revision `made` as this room counts it, when all that moved cells since is known: not one of another
    /// room that showed other contents, nor one that is forgotten or not there yet.
    fn placed(&self, made: u64) -> Option<u64> {
        let (same, opened) = &self.same;
        let made = if same.contains(&made) { *opened } else { made };
        (made >= *opened && made >= self.movers_forgot && made <= self.seq).then_some(made)
    }

    /// Card 706: said to a tab that was away, whose copy is revision `last`, when it is certain. A row of
    /// its own counts as well: it may not have heard that it went in.
    fn nothing_moved(&self, last: u64) -> Option<sync::Since> {
        let last = self.placed(last)?;
        let moved = self.movers.iter().rev().take_while(|m| m.seq > last).any(|m| m.moves == Moves::Cells);
        (!moved).then_some(sync::Since::NothingMoved)
    }

    /// Card 529: why a change made on revision `made` may not go in: somebody else may have moved the
    /// cells it names since, or this tab's own undo did, which it had not heard of. With the
    /// connection that did it last. Its own other changes it had on screen. A revision that can't be
    /// placed (another room's that showed other contents, or none) is refused too.
    fn strayed(&self, client: &str, made: u64, change: &Change) -> Option<(&'static str, String)> {
        let Some(made) = self.placed(made) else { return Some((sync::MOVED, String::new())) };
        let me = self.tab_key(client);
        let one_cell = sync::is_typing(change);
        let counts = |m: &&Mover| (m.undo || m.tab != me) && (m.moves == Moves::Cells || !one_cell);
        let since = || self.movers.iter().rev().take_while(|m| m.seq > made).filter(counts);
        let last = since().next()?.conn.clone();
        let others = since().any(|m| !m.tab.is_empty() && person(&m.tab) != person(&me));
        Some((if others { sync::MOVED_OTHERS } else { sync::MOVED }, last))
    }

    /// Card 401: why a change this tab made on revision `base` is refused with an earlier one: the
    /// tab had not heard of that refusal yet, and the change could take something away. The tab
    /// needs no new message to say what it has heard: `base` is the newest revision it knows, and
    /// the refusal has a revision of its own (tabs from before this rule do the same).
    fn unheard(&self, client: &str, base: u64, change: &Change) -> Option<(&'static str, String)> {
        let r = self.refused.get(&self.tab_key(client))?;
        let lands = base >= r.at || self.wb().is_some_and(|wb| sync::only_adds(&wb, change, base < r.moved_at));
        (!lands).then(|| (r.why, r.last.clone()))
    }

    /// The same for an undo or redo: it was meant for the refused change, so it must not reach the
    /// step before. What to answer then: nothing to say, as the tab's own box says so. A tab too old
    /// to say what it has `heard` is told, once: its next undo counts, however little it has done
    /// since.
    fn undo_unheard(&mut self, client: &str, heard: Option<u64>) -> Option<Result<(), &'static str>> {
        let tab = self.tab_key(client);
        let r = self.refused.get_mut(&tab)?;
        if let Some(heard) = heard {
            return (heard < r.first).then_some(Ok(()));
        }
        let told = std::mem::replace(&mut r.undo_told, true);
        (!told).then_some(Err(sync::UNDO_AFTER_REFUSED))
    }

    /// Undo or redo number `cseq`: done once, and always answered. Not while a change of this tab is
    /// awaited as its finished state: it is meant for that one, and comes again after it.
    fn ask(&mut self, client: &str, cseq: u64, heard: Option<u64>, redo: bool) {
        let Some(c) = self.clients.get(client) else { return };
        if self.had_already(client, cseq) || c.blocked.is_some() {
            return;
        }
        if !taken::can_keep(cseq) {
            self.to(client, &ToClient::Undone { cseq, why: Some(NO_NUMBER.into()) });
            return;
        }
        if let (Some(mark), Some(heard)) = (&c.mark, heard.filter(|h| *h <= self.seq)) {
            self.marks.heard(mark, heard);
        }
        let done = match self.undo_unheard(client, heard) {
            Some(done) => done,
            None if redo => self.redo(client),
            None => self.undo(client),
        };
        let why = done.err();
        // Nothing to undo is nothing the tab must hear of later.
        let refused = why.filter(|w| ![sync::NOTHING_TO_UNDO, sync::NOTHING_TO_REDO].contains(w)).map(|w| (w, self.seq + 1));
        self.answered(client, cseq, refused);
        self.to(client, &ToClient::Undone { cseq, why: why.map(str::to_string) });
    }

    /// Sent again on a connection that already had it (a Welcome can come on an open one): its
    /// answer is on the way.
    fn had_already(&self, client: &str, cseq: u64) -> bool {
        let Some(c) = self.clients.get(client).filter(|c| cseq <= c.answered) else { return false };
        crate::log::note(&self.app.store, &format!("{}: a change sent twice was done once", who(&c.user)));
        true
    }

    /// Refuses `change`. `why` is also what the tab is told about what it did after it, unless the
    /// words only fit this change. The revision
    /// goes up with an empty change, for this tab only: its screen may show the refused change over
    /// newer work until it hears of this, so whatever it sends before then is older than this
    /// revision (`late`, `unheard`).
    fn refuse(&mut self, client: &str, cseq: u64, base: u64, change: &Change, why: &str, last: String) {
        let Some(wb) = self.wb() else { return };
        self.to(client, &ToClient::Rejected { cseq, why: why.into() });
        let tab = self.tab_key(client);
        let behind = self.seq.checked_sub(base).map_or("unknown".to_string(), |n| n.to_string());
        self.revision(last.clone(), tab.clone(), Made::Refusal, Moves::Nothing);
        self.answered(client, cseq, Some((why, self.seq)));
        let before = self.refused.get(&tab);
        let first = before.map(|r| r.first).filter(|first| base < *first).unwrap_or(self.seq);
        let moved_at = if sync::could_move(change) { self.seq } else { before.map_or(0, |r| r.moved_at) };
        let after = [sync::LATE, sync::LATE_OTHERS, sync::MOVED, sync::MOVED_OTHERS].into_iter().find(|w| *w == why).unwrap_or(sync::AFTER_REFUSED);
        self.refused.insert(tab, Refused { at: self.seq, first, moved_at, why: after, last: last.clone(), undo_told: false });
        // Named after whoever made the last change, so "Last edit by" stays right.
        let change = Change::State { patch: sync::make_patch(&wb, &wb) };
        self.to(client, &ToClient::Applied { seq: self.seq, client: last, cseq: 0, change, undo: None });
        // The tab now waits for a "saved": with nothing to save, none would come.
        if self.dirty_since.is_none() {
            points::same_again(&self.app.store, &self.file, self.seq - 1, self.seq);
            self.to(client, &ToClient::Saved { at: self.saved_at });
        }
        let name = self.clients.get(client).map(|c| who(&c.user)).unwrap_or_default();
        let path = self.path.clone().unwrap_or_default();
        crate::log::note(&self.app.store, &format!("{name}: a change to {path} was refused (revisions behind: {behind}): {why}"));
    }

    /// Change `cseq` is answered now: done, or `refused` (why, and the first revision that shows the
    /// tab heard). The only place that remembers it, before the answer goes out.
    fn answered(&mut self, client: &str, cseq: u64, refused: Option<(&str, u64)>) {
        let Some(c) = self.clients.get_mut(client) else { return };
        c.answered = cseq;
        let Some(mark) = c.mark.clone() else { return };
        let clients = &self.clients;
        self.marks.answered(&mark, cseq, refused, |m| clients.values().any(|c| c.mark.as_deref() == Some(m)));
    }

    /// The connection that made the last change ("": the server, or none yet).
    fn last_conn(&self) -> String {
        self.revisions.back().map(|r| r.conn.clone()).unwrap_or_default()
    }

    /// The next revision, who made it, and what it does to the cells others name: the only place
    /// `seq` goes up.
    fn revision(&mut self, conn: String, tab: String, made: Made, moves: Moves) {
        self.seq += 1;
        self.several |= self.session.active().is_some_and(|d| d.wb.sheets.len() > 1);
        if moves != Moves::Nothing {
            self.movers.push_back(Mover { seq: self.seq, moves, conn: conn.clone(), tab: tab.clone(), undo: matches!(made, Made::Undo) });
            if self.movers.len() > MOST_MOVERS {
                self.movers_forgot = self.movers.pop_front().map_or(0, |m| m.seq);
            }
        }
        self.revisions.push_back(Revision { seq: self.seq, conn, tab, made });
        if self.revisions.len() > 1000 {
            self.revisions.pop_front();
        }
    }

    fn change(&mut self, client: &str, cseq: u64, (base, made): (u64, Option<u64>), mut change: Change) {
        let Some(c) = self.clients.get(client) else { return };
        if self.had_already(client, cseq) {
            return;
        }
        if !taken::can_keep(cseq) {
            self.to(client, &ToClient::Rejected { cseq, why: NO_NUMBER.into() });
            return;
        }
        if let Some(mark) = &c.mark
            && base <= self.seq
        {
            self.marks.heard(mark, base);
        }
        if let Some((waiting, id)) = &c.blocked {
            match &mut change {
                // The server knows which command this is the finished state of.
                Change::State { patch } if cseq == *waiting => patch.by = id.clone(),
                _ => return,
            }
        }
        if let Change::Cmd { id, .. } = &change
            && !sync::server_allows(id)
        {
            let (why, last) = (format!("The server doesn't run \"{id}\" for a tab."), self.last_conn());
            self.refuse(client, cseq, base, &change, &why, last);
            return;
        }
        // An older tab doesn't raise the revision of a finished state.
        let waited = c.waited.filter(|_| matches!(change, Change::Cmd { .. }));
        let made = made.unwrap_or_else(|| waited.filter(|(_, upto)| base <= *upto).map_or(base, |(had, _)| had.min(base)));
        // From here this change is answered: only NeedState (below) makes the tab wait again.
        if let Some(c) = self.clients.get_mut(client) {
            c.blocked = None;
        }
        if matches!(change, Change::State { .. })
            && let Some((why, last)) = self.late(client, base)
        {
            self.refuse(client, cseq, base, &change, why, last);
            return;
        }
        if let Some((why, last)) = self.unheard(client, base, &change).or_else(|| self.strayed(client, made, &change)) {
            self.refuse(client, cseq, base, &change, why, last);
            return;
        }
        let tab = self.tab_key(client);
        self.knew.insert(tab, made);
        let Some(before) = self.wb() else { return };
        let (done, edits) = sync::apply_noting(&mut self.session, &change);
        if let Err(why) = done {
            sync::restore_workbook(&mut self.session, &before);
            let last = self.last_conn();
            self.refuse(client, cseq, base, &change, &why, last);
            return;
        }
        let Some(after) = self.wb() else { return };
        if let Change::Cmd { fp, id, .. } = &change
            && self.same_base(client, base)
            && sync::change_fingerprint(&before, &after) != *fp
        {
            sync::restore_workbook(&mut self.session, &before);
            if let Some(c) = self.clients.get_mut(client) {
                c.blocked = Some((cseq, id.clone()));
            }
            self.to(client, &ToClient::NeedState { cseq });
            return;
        }
        // Where the tab is: its last Presence, else the sheet the change was made on.
        let sheet = match &change {
            Change::Cmd { sheet, .. } => Some(*sheet),
            Change::State { .. } => None,
        };
        if let Some(at) = self.clients.get(client).and_then(|c| c.presence.as_ref().map(|p| p.0)).or(sheet) {
            self.last_sheet = Some((client.to_string(), at));
        }
        if let Some(c) = self.clients.get_mut(client) {
            self.undone.retain(|s| s.by != c.undo_as);
            self.looks.typed();
            if !c.person.username.is_empty() {
                self.last_editor = Some(c.account.clone());
                self.last_edit = Some((c.person.username.clone(), crate::store::now() as i64));
                self.copy_failed_at = None;
                self.copy_fails = 0;
            }
        }
        self.record(client, before.clone(), after.clone(), sync::moves(&change, &before, &after), edits);
        self.answered(client, cseq, None);
        self.all(&ToClient::Applied { seq: self.seq, client: client.to_string(), cseq, change, undo: None });
        // Imports are the server's: a tab's finished state made before a snapshot arrived must
        // not take it away again.
        if sync::keep_imports(&mut self.session, &before) {
            self.server_change(after, "", Made::Imports, Moves::Nothing);
        }
        self.look_for_imports(&before);
        if self.seq.is_multiple_of(CHECK_EVERY) {
            self.check();
        }
    }

    fn record(&mut self, client: &str, before: Arc<Workbook>, after: Arc<Workbook>, moves: Moves, edits: Vec<(String, Edit)>) {
        self.revision(client.to_string(), self.tab_key(client), Made::Edit, moves);
        let by = self.clients.get(client).map(|c| c.undo_as.clone()).unwrap_or_default();
        // A delete that left every note, for one: Undo is not for that.
        if !Arc::ptr_eq(&before, &after) {
            self.history.push_back(Step { by, before, after, moves, edits: edits.into() });
        }
        if self.history.len() > HISTORY {
            self.history.pop_front();
        }
        self.dirty_since.get_or_insert_with(Instant::now);
        self.last_change = Instant::now();
    }

    fn check(&mut self) {
        if self.wb().is_some() {
            let hash = self.whole_hash();
            self.all(&ToClient::Check { seq: self.seq, hash });
        }
    }

    /// Undo of your own latest change. When it's also the file's latest change the whole file goes
    /// back; otherwise the cells it changed go back, as long as it changed only cells and nobody
    /// has changed those cells since (`sync::undo_cells`). Why not, when it isn't done.
    fn undo(&mut self, client: &str) -> Result<(), &'static str> {
        let me = self.clients.get(client).map(|c| c.undo_as.clone());
        let Some(k) = self.history.iter().rposition(|s| Some(&s.by) == me.as_ref()) else { return Err(sync::NOTHING_TO_UNDO) };
        let current = self.wb().ok_or(sync::NOTHING_TO_UNDO)?;
        let step = self.history[k].clone();
        let moves = step.moves;
        let whole = k + 1 == self.history.len() && Arc::ptr_eq(&current, &step.after);
        if whole {
            sync::restore_workbook(&mut self.session, &step.before);
        } else {
            sync::set_workbook_recalc(&mut self.session, sync::undo_cells(&step.before, &step.after, &current)?);
        }
        let undid = Undid::new(client, moves == Moves::Cells, if whole { &step.edits } else { &[] }, false);
        self.history.remove(k);
        self.undone.push_back(step);
        if self.undone.len() > HISTORY {
            self.undone.pop_front();
        }
        sync::keep_imports(&mut self.session, &current);
        self.send_change(current.clone(), client, Made::Undo, moves, Some(undid));
        self.look_for_imports(&current);
        Ok(())
    }

    /// Redo of what you undid, the same way round.
    fn redo(&mut self, client: &str) -> Result<(), &'static str> {
        let me = self.clients.get(client).map(|c| c.undo_as.clone());
        let Some(k) = self.undone.iter().rposition(|s| Some(&s.by) == me.as_ref()) else { return Err(sync::NOTHING_TO_REDO) };
        let current = self.wb().ok_or(sync::NOTHING_TO_REDO)?;
        let step = self.undone[k].clone();
        let moves = step.moves;
        let whole = Arc::ptr_eq(&current, &step.before);
        if whole {
            sync::restore_workbook(&mut self.session, &step.after);
        } else {
            let again = sync::undo_cells(&step.after, &step.before, &current);
            let again = again.map_err(|why| if why == sync::UNDO_CHANGED { sync::REDO_CHANGED } else { sync::REDO_LAYOUT })?;
            sync::set_workbook_recalc(&mut self.session, again);
        }
        let undid = Undid::new(client, moves == Moves::Cells, if whole { &step.edits } else { &[] }, true);
        self.undone.remove(k);
        self.history.push_back(step);
        sync::keep_imports(&mut self.session, &current);
        self.send_change(current.clone(), client, Made::Undo, moves, Some(undid));
        self.look_for_imports(&current);
        Ok(())
    }

    /// A change the server made of its own accord. `moves`: as for `revision`.
    fn server_change(&mut self, before: Arc<Workbook>, asked: &str, made: Made, moves: Moves) {
        self.send_change(before, asked, made, moves, None);
    }

    /// The same, or an undo or redo (`undo`: what it did): everyone applies it, as the finished state of
    /// what it changed (sender "" = the server). `asked`: the connection that asked for it, or "".
    fn send_change(&mut self, before: Arc<Workbook>, asked: &str, made: Made, moves: Moves, undo: Option<Undid>) {
        let Some(after) = self.wb() else { return };
        let tab = if asked.is_empty() { String::new() } else { self.tab_key(asked) };
        self.revision(asked.to_string(), tab, made, moves);
        self.dirty_since.get_or_insert_with(Instant::now);
        self.last_change = Instant::now();
        let patch = sync::make_patch(&before, &after);
        self.all(&ToClient::Applied { seq: self.seq, client: String::new(), cseq: 0, change: Change::State { patch }, undo });
    }

    /// After a change (the workbook was `before`): reads the ranges that IMPORTRANGE formulas
    /// written by this change ask for, on another thread; the room gets them as
    /// `RoomMsg::Imports`. A source is read only with the permissions of whoever pressed Allow
    /// access for this pair of files (`imports::fetch_allowed`): never the editor's or a
    /// reader's own, so a file shared with you can't pull your data in. An import that already
    /// has its values is left alone (it refreshes on open and when someone allows its source).
    /// Imports whose formula is gone are forgotten.
    fn look_for_imports(&mut self, before: &Workbook) {
        let Some(after) = self.wb() else { return };
        let written = sync::importrange_written(before, &after);
        if written.is_empty() && after.imports.is_empty() {
            return;
        }
        let (wanted, forgot) = sync::wanted_imports(&mut self.session);
        if forgot {
            self.server_change(after, "", Made::Imports, Moves::Nothing);
        }
        let fetch: Vec<(String, String)> =
            wanted.into_iter().filter(|w| !w.ready && w.cells.iter().any(|c| written.contains(c))).map(|w| (w.source, w.range)).collect();
        self.read_imports(fetch, Vec::new());
    }

    /// Reads every import again (`source`: only those from that file id): when the file is
    /// opened, and when someone presses Allow access. Values that didn't change send nothing.
    fn refresh_imports(&mut self, source: Option<&str>) {
        let Some(before) = self.wb() else { return };
        let (wanted, forgot) = sync::wanted_imports(&mut self.session);
        if forgot {
            self.server_change(before, "", Made::Imports, Moves::Nothing);
        }
        let fetch: Vec<(String, String)> = wanted
            .into_iter()
            .filter(|w| source.is_none_or(|id| crate::imports::file_id(&w.source).as_deref() == Some(id)))
            .map(|w| (w.source, w.range))
            .collect();
        self.read_imports(fetch, Vec::new());
    }

    /// A file this one imports from changed: reads again only the imports from it whose range
    /// touches the change. An announcement that already passed through this file is a loop of
    /// imports: those imports show circular (#REF!) instead of being read, and the change goes on
    /// once more so the other files of the loop mark theirs; marking again changes nothing, so it
    /// ends there. An announcement that passed through MAX_HOPS files stops here.
    fn source_changed(&mut self, source: &str, change: &crate::imports::SourceChange, chain: Vec<String>) {
        let looped = chain.contains(&self.file);
        if chain.len() >= MAX_HOPS && !looped {
            return;
        }
        let Some(before) = self.wb() else { return };
        let (wanted, forgot) = sync::wanted_imports(&mut self.session);
        if forgot {
            self.server_change(before, "", Made::Imports, Moves::Nothing);
        }
        let fetch: Vec<(String, String)> = wanted
            .into_iter()
            .filter(|w| crate::imports::file_id(&w.source).as_deref() == Some(source) && crate::imports::overlaps(&w.range, change))
            .map(|w| (w.source, w.range))
            .collect();
        if fetch.is_empty() {
            return;
        }
        if looped {
            let circular = crate::imports::Fail::Circular.name().to_string();
            let asked = self.ask_imports(&fetch);
            let marks: Vec<ImportResult> = fetch.into_iter().map(|(s, r)| (s, r, Err(circular.clone()))).collect();
            self.imports_arrived(&marks, asked, &chain);
            return;
        }
        self.read_imports(fetch, chain);
    }

    /// Tells the files importing from this one what changed, once nothing changed for
    /// ANNOUNCE_QUIET (at the latest ANNOUNCE_MAX after the first change), so typing a word
    /// causes one read, not ten. Only while some file imports from this one.
    fn announce_if_due(&mut self) {
        let importers = self.app.imports.importers(&self.file);
        if importers.is_empty() {
            (self.announced, self.pending) = (None, None);
            return;
        }
        let Some(now) = self.wb() else { return };
        let Some(base) = self.announced.clone() else {
            self.announced = Some(now);
            return;
        };
        if Arc::ptr_eq(&base, &now) {
            self.pending = None;
            return;
        }
        let t = Instant::now();
        let (first, last, seq) = self.pending.get_or_insert((t, t, self.seq));
        if *seq != self.seq {
            (*last, *seq) = (t, self.seq);
        }
        if last.elapsed() < ANNOUNCE_QUIET && first.elapsed() < ANNOUNCE_MAX {
            return;
        }
        let change = crate::imports::source_change(&base, &now);
        (self.announced, self.pending) = (Some(now), None);
        if change == (crate::imports::SourceChange::Cells { cells: Vec::new(), names: Vec::new() }) {
            self.chain_in.clear();
            return;
        }
        let mut chain = std::mem::take(&mut self.chain_in);
        chain.push(self.file.clone());
        self.app.rooms.source_changed(&self.app, &self.file, &change, &chain);
    }

    /// Numbers a read (or circular mark) of these imports: the latest asked for each.
    fn ask_imports(&mut self, fetch: &[(String, String)]) -> u64 {
        self.import_seq += 1;
        for key in fetch {
            self.import_asked.insert(key.clone(), self.import_seq);
        }
        self.import_seq
    }

    fn read_imports(&mut self, fetch: Vec<(String, String)>, chain: Vec<String>) {
        if fetch.is_empty() {
            return;
        }
        let asked = self.ask_imports(&fetch);
        let n = fetch.len();
        self.app.rooms.import_reads.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
        let (app, file) = (self.app.clone(), self.file.clone());
        let _ = std::thread::Builder::new().name(format!("imports-{file}")).spawn(move || {
            let results = fetch
                .into_iter()
                .map(|(source, range)| {
                    let got = crate::imports::fetch_allowed(&app, &file, &source, &range).map_err(|e| e.name().to_string());
                    (source, range, got)
                })
                .collect();
            app.rooms.deliver_imports(&file, results, asked, chain);
            app.rooms.import_reads_done.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
        });
    }

    /// What was read for this file's IMPORTRANGE formulas: into the workbook, and to every tab
    /// as one change by the server.
    fn imports_arrived(&mut self, results: &[ImportResult], asked: u64, chain: &[String]) {
        let Some(before) = self.wb() else { return };
        let mut changed = false;
        for (source, range, got) in results {
            // A later read or mark of this import was asked for: this result is out of date.
            if self.import_asked.get(&(source.clone(), range.clone())).is_some_and(|&latest| latest > asked) {
                continue;
            }
            changed |= sync::set_import(&mut self.session, source, range, got).unwrap_or(false);
        }
        if changed {
            for file in chain {
                if !self.chain_in.contains(file) {
                    self.chain_in.push(file.clone());
                }
            }
            self.server_change(before, "", Made::Imports, Moves::Nothing);
        }
    }

    /// Sends the whole file to tabs that asked (Resync), each at most once per RESYNC_GAP: a tab
    /// asking over and over can't keep the room busy making copies of a big file.
    fn serve_resyncs(&mut self) {
        let due: Vec<String> = self
            .clients
            .iter()
            .filter(|(_, c)| c.resync_wanted && c.resync_at.is_none_or(|t| t.elapsed() >= RESYNC_GAP))
            .map(|(k, _)| k.clone())
            .collect();
        if due.is_empty() {
            return;
        }
        let (workbook, spills) = self.snapshot();
        let m = text(&ToClient::Reset { seq: self.seq, workbook, spills });
        // A tab that got the whole file waits for a "saved" (with something unsaved it comes later).
        let saved = (self.dirty_since.is_none() && self.kept.is_none()).then(|| text(&ToClient::Saved { at: self.saved_at }));
        for k in due {
            if let Some(c) = self.clients.get_mut(&k) {
                c.resync_wanted = false;
                c.resync_at = Some(Instant::now());
                c.out.send(m.clone());
                if let Some(saved) = &saved {
                    c.out.send(saved.clone());
                }
            }
        }
    }

    /// Checks again what everyone here may do, the same way joining does (security review
    /// #10). Someone who may no longer open the file is told and disconnected; someone whose
    /// role changed between viewing and editing gets the file again with the new role.
    /// Card 518: when a record could not be read meanwhile, nobody's role changes and nobody is put
    /// out, but until a check can be made nothing is taken from anybody or handed to anybody
    /// (`Room::held`): the pages keep what is not answered.
    fn recheck(&mut self) {
        self.access_checked = Instant::now();
        if self.clients.is_empty() && self.held.is_none() {
            return;
        }
        #[cfg(test)]
        {
            PLACE_TEST.lock().unwrap_or_else(|e| e.into_inner()).entry(self.file.clone()).or_default().0 += 1;
        }
        let failed = crate::store::failed_reads::count_here_but_locks();
        // Found once for everyone here, before the lock (data review S1).
        let place = recheck_place(&self.app, &self.file);
        let roles: Vec<(String, crate::sharing::Role)> = {
            let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::listcache::changed();
            // Accounts as they are now: removed ones are gone, owners may have changed.
            let users = crate::auth::users(&self.app.store);
            let mut seen: HashMap<Option<String>, crate::sharing::Role> = HashMap::new();
            self.clients
                .iter()
                .map(|(k, c)| {
                    let name = c.user.as_ref().map(|u| u.username.clone());
                    let role = *seen.entry(name.clone()).or_insert_with(|| {
                        let now = name.as_ref().and_then(|n| users.iter().find(|u| &u.username == n));
                        // Someone signed in whose account is gone has no access (unlike a guest).
                        if name.is_some() && now.is_none() {
                            return crate::sharing::Role::None;
                        }
                        match &place {
                            Place::At(at) => live_role_at(&self.app, now, &self.file, at.clone()),
                            // The place can't be read (data review S2): nobody gains anything, but a
                            // removal still counts (review r2 M1) unless a record can't be read
                            // either (card 518, below): membership, shares and links are
                            // judged at the last indexed place (no NAS read), capped at what they
                            // have now. Joining gives nobody a role on an error.
                            Place::Unreadable(last) => {
                                let have = if c.can_edit { crate::sharing::Role::Edit } else { crate::sharing::Role::View };
                                have.min(live_role_at(&self.app, now, &self.file, last.clone()))
                            }
                        }
                    });
                    (k.clone(), role)
                })
                .collect()
        };
        // Before anyone is told anything: a record that could not be read says nothing about them.
        if failed != crate::store::failed_reads::count_here_but_locks() {
            if self.held.is_none() {
                eprintln!("{}: who may still have it open can't be checked now; looked at again.", self.path.clone().unwrap_or_default());
                self.held = Some(VecDeque::new());
                self.clients.values().for_each(|c| c.out.wait());
            }
            // The look itself may have taken long.
            self.access_checked = Instant::now();
            return;
        }
        let gone = matches!(place, Place::At(None)) && self.last_place.is_some() && !self.app.store.in_bin(&self.file);
        let held = self.held.take();
        // Somebody left, or may do something else now: the others are told (card 661).
        let mut left = false;
        let mut changed = false;
        for (k, role) in roles {
            if role == crate::sharing::Role::None {
                if let Some(c) = self.clients.remove(&k) {
                    crate::log::note(
                        &self.app.store,
                        &format!("{} no longer has access to {}: disconnected", who(&c.user), self.path.clone().unwrap_or_default()),
                    );
                    c.out.forget_waiting();
                    // Dropping `out` ends the connection once this is sent.
                    c.out.send(text(&ToClient::NoAccess { text: if gone { away::GONE } else { NO_ACCESS }.into() }));
                }
                left = true;
                continue;
            }
            if let Some(c) = self.clients.get(&k) {
                c.out.go_on();
            }
            let can_edit = role >= crate::sharing::Role::Edit && !self.is_cut();
            if self.clients.get(&k).is_some_and(|c| c.can_edit != can_edit) {
                let (mark, user) = self.clients.get(&k).map(|c| (c.mark.clone(), c.user.clone())).unwrap_or_default();
                let welcome = self.welcome((None, None), can_edit, &k, mark.as_deref(), user.as_ref());
                if let Some(c) = self.clients.get_mut(&k) {
                    c.can_edit = can_edit;
                    c.person.can = can_word(can_edit);
                    c.blocked = None;
                    c.out.send(text(&welcome));
                }
                changed = true;
            }
        }
        if left || changed {
            self.people();
        }
        if left && self.clients.is_empty() {
            self.empty_since = Some(Instant::now());
            self.save_if_due(true);
        }
        for msg in held.into_iter().flatten() {
            self.handle(msg);
        }
    }

    /// Starts a save once changes have rested (or have waited too long). The work (writing the
    /// .xlsx, the preview picture) runs on its own thread, so the room keeps taking changes and
    /// the server's file lock is held only while the file is written.
    fn save_if_due(&mut self, now_please: bool) {
        let Some(since) = self.dirty_since else { return };
        if self.saving.is_some() || self.save_failed_at.is_some_and(|t| t.elapsed() < self.save_wait()) {
            return;
        }
        if !now_please && self.last_change.elapsed() < SAVE_IDLE && since.elapsed() < SAVE_MAX {
            return;
        }
        let Some(wb) = self.wb() else { return };
        let thumb = self.clients.is_empty() || self.thumb_at.is_none_or(|t| t.elapsed() > Duration::from_secs(60));
        if thumb {
            self.thumb_at = Some(Instant::now());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (app, file, disk, editor) = (self.app.clone(), self.file.clone(), self.disk.clone(), self.last_editor.take());
        let sheet = self.last_sheet.as_ref().map(|(_, at)| *at);
        let (taken, seq) = (self.marks.to_save(), self.seq); // of the same moment as `wb`
        let several = self.several;
        std::thread::spawn(move || {
            let name = editor.as_ref().map(|e| e.name.as_str());
            let result = save_file(&app, &file, (&wb, seq), &taken, (sheet, several), disk.as_deref(), name);
            if let Ok(Some(v)) = &result
                && thumb
                && !app.rooms.ending.begun() // drawn when Drive next asks for it instead
                && let Ok(png) = crate::thumbs::draw(&wb)
            {
                let _ = crate::thumbs::keep(&app.store, &file, v, &png);
            }
            let _ = tx.send(Saved { result, several: wb.sheets.len() > 1, editor });
        });
        self.saving = Some((self.seq, rx));
    }

    /// Takes in a background save's result, if it has finished.
    fn save_finished(&mut self) {
        let Some((seq, rx)) = &self.saving else { return };
        let saved = match rx.try_recv() {
            Ok(s) => s,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Saved { result: Err(SaveError::Failed("the save stopped".into())), several: false, editor: None }
            }
        };
        let seq = *seq;
        self.saving = None;
        match saved.result {
            Ok(version) => {
                self.disk = version;
                self.file_several = saved.several;
                // Changes made while it saved are still to be saved.
                if self.seq == seq {
                    self.dirty_since = None;
                    self.several = saved.several;
                }
                self.save_failed_at = None;
                let failed_before = self.told.take().is_some() | self.kept.take().is_some();
                self.saved_at = now() as i64;
                if self.dirty_since.is_none() {
                    self.all(&ToClient::Saved { at: self.saved_at });
                } else if failed_before {
                    self.all(&ToClient::SaveWorks);
                }
            }
            Err(SaveError::Outside) => {
                self.last_editor = self.last_editor.take().or(saved.editor);
                self.check_disk();
            }
            Err(SaveError::Sheets) => {
                self.last_editor = self.last_editor.take().or(saved.editor);
                self.keep_sheets();
            }
            Err(SaveError::Failed(why)) => {
                self.last_editor = self.last_editor.take().or(saved.editor);
                self.save_failed_because(why);
            }
        }
    }

    fn save_failed_because(&mut self, why: Why) {
        self.save_failed_at = Some(Instant::now());
        let Why { said, detail } = why;
        if self.told.as_ref() != Some(&said) {
            crate::log::note(&self.app.store, &format!("couldn't save {}: {detail}", self.path.clone().unwrap_or_default()));
        }
        // Moved to the bin: check_disk says so once, in plain words; other failures are
        // told once each, not every 10 s.
        if self.disk_now().is_some() && self.told.as_ref() != Some(&said) {
            self.all_each(|c| ToClient::NotSaved { why: self.not_saved_for(c.user.as_ref(), &said) });
            self.told = Some(said);
        }
    }

    /// Why the file couldn't be saved, as `user` may read it: a folder name is only found with
    /// words before it.
    fn not_saved_for(&self, user: Option<&crate::auth::User>, why: &str) -> String {
        const BEFORE: &str = "Couldn't save: ";
        let shown = crate::hidepath::shown_text(&self.app.store, user, &format!("{BEFORE}{why}"));
        shown.strip_prefix(BEFORE).map_or(shown.clone(), str::to_string)
    }

    /// The file's version on disk now (None: gone, moved to the bin, or unreadable).
    fn disk_now(&self) -> Option<String> {
        let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::listcache::changed();
        let path = self.app.store.path_of(&self.file).ok()??;
        self.app.store.version_of(&self.app.store.full(&path)).ok()
    }

    /// Someone may have changed the file outside this room (in Excel, over a file share, or by restoring or
    /// uploading a version: `replaced::How`). If so, their version wins the file: changes made here that
    /// weren't saved yet go into a copy next to it, and every tab is shown the file as it is on disk now.
    /// Nothing is written over.
    fn check_disk(&mut self) {
        self.disk_checked = Instant::now();
        self.look_now = false;
        self.check_place();
        // Not there: `check_place` looked, and looking again would list the whole folder tree.
        let now_on_disk = self.path.is_some().then(|| self.disk_now()).flatten();
        if now_on_disk.is_none() || now_on_disk == self.disk {
            return;
        }
        // While the copy keeps failing, don't serialise the whole workbook under the global lock
        // at every check: wait longer after each failure.
        if self.dirty_since.is_some() && self.copy_failed_at.is_some_and(|t| !copy_retry_due(self.copy_fails, t.elapsed())) {
            return;
        }
        let kept = if self.dirty_since.is_some() { self.wb().map(|wb| self.keep_copy(&wb)) } else { None };
        // The copy couldn't be written: the changes made here are NOT dropped. Nothing is reloaded,
        // every tab keeps what it shows, and the copy is tried again on the next check (the folder
        // may be writable again). Told once per reason, not at every check.
        if let Some(Err(why)) = &kept {
            let what = self.app.rooms.replacements.how(&self.file, now_on_disk.as_deref()).said();
            self.save_failed_at = Some(Instant::now());
            self.copy_fails = self.copy_fails.saturating_add(1);
            self.copy_failed_at = Some(Instant::now());
            let Why { said, detail } = why;
            if self.copy_told.as_ref() != Some(said) {
                crate::log::note(
                    &self.app.store,
                    &format!("{}: {what}; unsaved changes could NOT be kept ({detail}) and are still open", self.path.clone().unwrap_or_default()),
                );
                self.all_each(|c| ToClient::Message {
                    text: format!(
                        "{what}. Your changes couldn't be saved as a copy: {}. They're still here; use File > Download to keep them.",
                        self.not_saved_for(c.user.as_ref(), said)
                    ),
                });
                self.copy_told = Some(said.clone());
            }
            return;
        }
        self.copy_told = None;
        self.copy_fails = 0;
        self.copy_failed_at = None;
        if matches!(kept, Some(Ok(_))) {
            self.dirty_since = None; // kept: don't make a second copy if reading fails below
        }
        let opened = self.reload();
        // Of the file that was read: another one may have come since the look above.
        let how = self.app.rooms.replacements.how(&self.file, if opened { self.disk.as_deref() } else { now_on_disk.as_deref() });
        crate::log::note(
            &self.app.store,
            &format!(
                "{}: {}; {}",
                self.path.clone().unwrap_or_default(),
                how.said(),
                match &kept {
                    Some(Ok(kept)) => format!("unsaved changes kept in {}", crate::store::join(&kept.folder, &kept.name)),
                    _ => "nothing was unsaved".into(),
                }
            ),
        );
        for c in self.clients.values() {
            let user = c.user.as_ref();
            let kept = kept.as_ref().and_then(|kept| kept.as_ref().ok()).map(|kept| kept.said_to(user));
            if let Some(said) = how.told(opened, kept.as_deref()) {
                c.out.send(text(&ToClient::Message { text: crate::hidepath::shown_text(&self.app.store, user, &said) }));
            }
        }
    }

    /// Notices the file being renamed, moved (here or in another tab, by anyone) or put in the bin,
    /// and tells every tab: they show the new name and place; in the bin, nothing saves until
    /// it's restored (then saving carries on by itself).
    fn check_place(&mut self) {
        let now = {
            let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::listcache::changed();
            let now = self.look();
            if let Some(now) = &now {
                self.seen_at(now);
            } else if self.last_place.is_some() && self.app.store.in_bin(&self.file) {
                self.last_place = None;
            }
            now
        };
        if now == self.path {
            return;
        }
        // Still known by where it was: not in the Bin.
        let away = now.is_none() && self.last_place.is_some();
        let (name, folder) = match (&now, &self.path) {
            (Some(p), _) | (None, Some(p)) => (crate::store::base_of(p), crate::store::parent_of(p)),
            (None, None) => return,
        };
        crate::log::note(
            &self.app.store,
            &format!(
                "{} is now {}",
                self.path.clone().unwrap_or_default(),
                now.as_deref().unwrap_or(if away { "not where it was (moved or deleted outside Starbase?)" } else { "in the bin" })
            ),
        );
        // Card 252: someone the file reaches through a share is told the shared folder's
        // stand-in, never the owner's folders above it.
        let binned = now.is_none();
        self.all_each(|c| ToClient::Moved {
            name: name.clone(),
            folder: crate::hidepath::shown_folder(&self.app.store, c.user.as_ref(), &folder),
            binned,
            away,
        });
        if self.path.is_none() {
            self.save_failed_at = None; // there again: saved at once
        }
        self.path = now;
        // Moved to another folder or space: other shares may apply now.
        self.recheck();
    }

    /// Copies the sheets of another spreadsheet file to the end of this one, as a change made by
    /// the server (every tab gets it at once; undo history isn't touched).
    fn add_sheets(&mut self, name: &str, bytes: &[u8], by: &str) -> Result<Vec<String>, String> {
        let region = crate::text_region::of(&self.app.store, by);
        let s = crate::text_region::open(name, bytes, &region).map_err(|e| format!("Can't read that sheet: {e}"))?;
        let src = s.active().map(|d| d.wb.clone()).ok_or("nothing to copy")?;
        let before = self.wb().ok_or("the spreadsheet isn't open")?;
        let mut wb = (*before).clone();
        let mut names = Vec::new();
        for i in 0..src.sheets.len() {
            if let Some(n) = sync::copy_sheet_into(&src, i, &mut wb) {
                names.push(n);
            }
        }
        sync::set_workbook_recalc(&mut self.session, wb);
        self.server_change(before, "", Made::Server, Moves::Cells);
        if !by.is_empty() {
            self.last_editor = Some(away::Account::now(&self.app.store, by));
            self.last_edit = Some((by.to_string(), crate::store::now() as i64));
            self.copy_failed_at = None;
            self.copy_fails = 0;
        }
        Ok(names)
    }

    /// Saves the room's workbook as a new file next to this one. Card 640: a file that is not there now has no
    /// folder; where its copy goes then says [`Room::folder_for_copy`]. Never for a file in the Bin.
    fn keep_copy(&self, wb: &Workbook) -> Result<away::Kept, Why> {
        // Card 277 L3: the reserved name's journal entry goes when this ends (write_file renames
        // the copy over it, a new inode), not at the next start.
        let _claims = crate::store::claims::Scope::enter();
        let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::listcache::changed();
        let store = &self.app.store;
        let found = store.path_of(&self.file);
        let (path, folder, place) = if let Ok(Some(path)) = &found {
            (path.clone(), crate::store::parent_of(path), away::Where::Beside)
        } else {
            let last = self.last_place.clone().filter(|_| !store.in_bin(&self.file));
            match (last, found) {
                (Some(last), _) => {
                    let (folder, place) = self.folder_for_copy(&last)?;
                    (last, folder, place)
                }
                (None, Err(e)) => return Err(plain(&e)),
                (None, Ok(_)) => return Err("the file is gone".into()),
            }
        };
        let (stem, _) = crate::store::split_name(&crate::store::base_of(&path));
        // A long name is cut before the suffix, so the copy's name always fits on the disk.
        let suffix = format!(" (Starbase Sheets copy {})", crate::store::readable_stamp());
        let wanted = crate::store::name_with_suffix(&stem, &suffix, ".xlsx");
        let (name, version) = self.write_copy(wb, &folder, &wanted)?;
        let own = if place == away::Where::Beside { self.own_copy(wb, &folder, &wanted) } else { None };
        Ok(away::Kept { name, folder, place, version, own })
    }

    /// `wb` as a new file `wanted` in `folder`, under the store lock: its name and version.
    fn write_copy(&self, wb: &Workbook, folder: &str, wanted: &str) -> Result<(String, Option<String>), Why> {
        let store = &self.app.store;
        let name = store.reserve_name(folder, wanted, ".xlsx", None).map_err(|e| match e.code {
            404 | 500 => Why { said: CANT_WRITE.into(), detail: e.msg },
            _ => e.msg.into(),
        })?;
        let target = store.full(&crate::store::join(folder, &name));
        // The file we just created: only it, and only while still empty, may be removed again.
        let claimed_ino = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(&target).ok().map(|m| m.ino())
        };
        // The name was claimed by creating an empty file: when the copy can't be written, that
        // empty file must not stay behind (it would look like a saved copy).
        let written = (|| -> Result<(), Why> {
            let bytes = gridcraft_engine::io::save_bytes(wb, &name).map_err(|e| e.to_string())?;
            #[cfg(test)]
            if COPY_FAILS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|d| target.starts_with(d)) {
                return Err(format!("{folder} is read-only").into());
            }
            // Card 535: a new file: none of the ids an earlier one left at that name.
            store.forget_at_claim(&crate::store::join(folder, &name)).map_err(|e| plain(&e))?;
            store.write_file(&target, &bytes).map_err(|e| plain(&e))
        })();
        if let Err(e) = written {
            remove_if_still_ours(&target, claimed_ino);
            return Err(e);
        }
        let version = store.version_of(&target).ok();
        Ok((name, version))
    }

    /// Reads the file again and gives every tab the new state (history starts again). False: it can't be opened, and
    /// everything is as it was.
    fn reload(&mut self) -> bool {
        let was_cut = self.is_cut();
        let opened = self.open().is_ok();
        if opened {
            self.history.clear();
            self.undone.clear();
            self.dirty_since = None;
            self.told = None;
            self.revision(String::new(), String::new(), Made::Server, Moves::Cells);
            self.pristine_seq = Some(self.seq);
            self.note_opened();
            let (workbook, spills) = self.snapshot();
            self.all(&ToClient::Reset { seq: self.seq, workbook, spills });
            // Nothing is unsaved now: neither "Saving" nor an earlier "Not saved" may stay.
            self.all(&ToClient::Saved { at: self.saved_at });
            // Who may type depends on the file as well (card 668): looked at again at once.
            if was_cut != self.is_cut() {
                self.recheck();
            }
        }
        opened
    }

    /// Whether the file held more than a sheet can (card 668). Only a part of it is here, so nobody types in it and
    /// nothing is written over it.
    fn is_cut(&self) -> bool {
        self.session.active().is_some_and(|d| d.wb.csv_cut)
    }
}

/// Removes a claimed copy file only if it is still the empty file we created (same inode, size 0):
/// anything someone wrote into it meanwhile is theirs and stays.
pub(crate) fn remove_if_still_ours(path: &std::path::Path, claimed_ino: Option<u64>) {
    use std::os::unix::fs::MetadataExt;
    if let (Ok(m), Some(ino)) = (std::fs::symlink_metadata(path), claimed_ino)
        && m.is_file()
        && m.len() == 0
        && m.ino() == ino
    {
        let _ = std::fs::remove_file(path);
    }
}

/// How long to wait after the `fails`-th failed safety copy: 3 s, 10 s, 30 s, 60 s, then 5 min.
fn copy_backoff(fails: u32) -> Duration {
    let secs = match fails {
        0 | 1 => 3,
        2 => 10,
        3 => 30,
        4 => 60,
        _ => 300,
    };
    // Tests run on a millisecond scale.
    if cfg!(test) { Duration::from_millis(secs) } else { Duration::from_secs(secs) }
}

/// Whether the next safety-copy attempt is due, `since` after the last failure.
fn copy_retry_due(fails: u32, since: Duration) -> bool {
    since >= copy_backoff(fails)
}

/// Test hook: folders where writing a safety copy fails after its name was claimed (a read-only
/// folder or a full disk; the tests run as root, so a real read-only folder would not stop them).
#[cfg(test)]
pub(crate) static COPY_FAILS: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Whether a tab speaking `protocol` must reload first: any other protocol than ours, older or
/// newer (protocol 9: a tab on 8 would drop sheets' grid sizes and so show data the others can't).
fn needs_reload(protocol: u32) -> bool {
    protocol != sync::PROTOCOL
}

/// Writes `wb` (as it is at revision `seq`) over file `id`, as long as the file on disk is still `expected` (never over a
/// change made outside StarSheets). The .xlsx is made before taking the server's file lock.
/// Returns the file's new version. `sheet`: the sheet the file opens on (the last editor's); `several`: there was
/// more than one sheet since the file was read.
fn save_file(
    app: &Shared,
    id: &str,
    (wb, seq): (&Workbook, u64),
    taken: &sync::taken::Taken,
    (sheet, several): (Option<usize>, bool),
    expected: Option<&str>,
    editor: Option<&str>,
) -> Result<Option<String>, SaveError> {
    let failed = |e: Why| SaveError::Failed(e);
    let look = sync::look(wb);
    // Cells with Google Sheets' Clip are listed in StarSheets' section (Excel has no such setting).
    let mut wb = wb.clone();
    if let Some(at) = sheet.filter(|at| wb.sheet(*at).is_some_and(|sh| sh.visibility == gridcraft_engine::model::Visibility::Visible)) {
        wb.set_active_sheet(at);
    }
    sync::into_host(&mut wb);
    sync::taken::put(&mut wb, taken);
    // Without its name nothing is written (card 640): the name decides the format, and a guessed one put
    // .xlsx contents in a .csv or .ods that was back a moment later. The room keeps the changes and tries again.
    let find = || {
        let found = app.store.path_of(id).map_err(|e| failed(plain(&e)))?;
        found.ok_or_else(|| failed(if app.store.in_bin(id) { "the file was moved to the bin" } else { NOT_FOUND }.into()))
    };
    let name = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::store::base_of(&find()?)
    };
    #[cfg(test)]
    tests::on_save(&app.store.root).map_err(|e| failed(e.into()))?;
    // Card 667: text of one sheet would take the others away, for everyone who has the file.
    let one = starbase_templates::kinds::holds_one_sheet(&name);
    if one && wb.sheets.len() > 1 {
        return Err(SaveError::Sheets);
    }
    let bytes = gridcraft_engine::io::save_bytes(&wb, &name).map_err(|e| failed(e.to_string().into()))?;
    // The contents are hashed before the lock too: a big file takes a while.
    let shown = points::Shown { sha: points::hash(&bytes), look };
    let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
    crate::listcache::changed();
    let path = find()?;
    let full = app.store.full(&path);
    if app.store.version_of(&full).ok().as_deref() != expected {
        return Err(SaveError::Outside);
    }
    // Nor is it emptied by a blank sheet that took the place of the one that was read.
    if one && several && bytes.is_empty() && !std::fs::metadata(&full).is_ok_and(|m| m.len() == 0) {
        return Err(SaveError::Sheets);
    }
    app.store.keep_version_before(id, &full, crate::store::Writer::App).map_err(|e| failed(plain(&e)))?;
    if !app.store.write_over(&full, &bytes, expected).map_err(|e| failed(plain(&e)))? {
        return Err(SaveError::Outside);
    }
    let version = app.store.version_of(&full).ok();
    app.store.note_wrote_as(id, &full, &bytes, Some(&shown.sha));
    points::saved(&app.store, id, &shown, seq);
    if let Some(who) = editor {
        let _ = crate::spaces::note_changed(&app.store, id, who);
    }
    crate::log::note(&app.store, &format!("saved {path} (last change by {})", editor.unwrap_or("someone")));
    Ok(version)
}

#[cfg(test)]
#[path = "live_tests.rs"]
pub(crate) mod tests;
