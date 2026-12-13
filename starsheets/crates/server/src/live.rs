//! Live editing (docs/live-editing.md): tabs connect to /api/live with a WebSocket and name a
//! file; every open file has a room, a thread that holds the file in a GridCraft session, applies
//! changes in the order they arrive, sends them to every tab and saves the file a moment after
//! things go quiet.

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use gridcraft_engine::Session;
use gridcraft_engine::model::Workbook;
use serde_json::json;
use starsheets_sync::{self as sync, Change, ToClient, ToServer};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::Shared;
use crate::store::now;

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
    },
    Leave {
        client: String,
    },
    From {
        client: String,
        msg: ToServer,
    },
    /// The file was replaced through the files API (a version restored): read it again.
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
}

impl Rooms {
    /// Sends to the room for `file`, starting it if needed.
    fn send(&self, app: &Shared, file: &str, msg: RoomMsg) {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        Self::send_locked(&mut map, app, file, msg);
    }

    fn send_locked(map: &mut HashMap<String, Sender<RoomMsg>>, app: &Shared, file: &str, msg: RoomMsg) {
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
        rx.recv_timeout(Duration::from_secs(5)).ok().flatten()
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
    }
}

/// Card 303 8a (G2): THE role check for a live file, used by joining and by every recheck.
/// The file is judged where it is NOW, never at its stored index path: `path_of` first (it
/// re-syncs the index when the stored path is gone), then the access view read after it. In a
/// shared drive: exactly the member role there (a file moved in by hand takes the drive role).
/// Fails closed: a place that can't be read, or a view that still disagrees with where the file
/// is, gives no access rather than a role from the old place. Call under the store lock.
pub(crate) fn live_role(app: &crate::App, user: Option<&crate::auth::User>, file: &str) -> crate::sharing::Role {
    match app.store.path_of(file) {
        Ok(now) => live_role_at(app, user, file, now),
        Err(_) => crate::sharing::Role::None,
    }
}

/// [`live_role`] with the file's place already found (`now`, from `path_of` or [`recheck_place`]):
/// a recheck finds it once for the whole room, not once per person (data review S1).
/// Call under the store lock.
fn live_role_at(app: &crate::App, user: Option<&crate::auth::User>, file: &str, now: Option<String>) -> crate::sharing::Role {
    use crate::sharing::{Access, Role};
    let a = Access::new(&app.store, app.auth, user);
    let Some(now) = now.filter(|_| app.auth && app.store.spaces) else { return a.file_role(file) };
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
    // Listening for removed devices before the sign-in is checked: a device removed in between
    // is caught either way (refused here, or seen as a change at once).
    let revoked = crate::devices::REVOKED.subscribe();
    // Card 334 slice 3: who is asking, worked out once (was twice: the check, then the person).
    let user = crate::current_user(&app, &headers);
    if app.auth && user.is_none() {
        return crate::please_sign_in(&app, &headers).into_response();
    }
    // A desktop app signed in with a device token (devices.rs): its connection ends as soon as
    // that device is removed.
    let device = crate::guard::device_token(&headers).filter(|_| app.auth).map(|t| crate::devices::hash(&t));
    // A tab's biggest message is a change sent whole; packed it stays well under MAX_FRAME (and
    // a frame may unpack to at most sync::MAX_UNPACKED).
    upgrade.max_message_size(sync::MAX_FRAME).max_frame_size(sync::MAX_FRAME).on_upgrade(move |socket| connection(app, socket, user, device, revoked))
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

/// A person for the log: their username, or "a guest" with sign-in off.
fn who(user: &Option<crate::auth::User>) -> String {
    user.as_ref().map_or_else(|| "a guest".to_string(), |u| u.username.clone())
}

async fn connection(
    app: Shared,
    mut socket: WebSocket,
    user: Option<crate::auth::User>,
    device: Option<String>,
    mut revoked: tokio::sync::watch::Receiver<u64>,
) {
    // The first message says which file.
    let (file, tab, have) = loop {
        match socket.recv().await {
            Some(Ok(Message::Text(t))) => match serde_json::from_str::<ToServer>(&t) {
                Ok(ToServer::Hello { file, build, client, protocol, have }) => {
                    // Only a different protocol needs the tab to reload (not every new build).
                    if needs_reload(protocol) {
                        crate::log::note(&app.store, &format!("tab of {} on an older Starbase (build {build:?}) asked to reload", who(&user)));
                        let _ = socket.send(Message::Text(text(&ToClient::Reload).into())).await;
                        return;
                    }
                    // Only for undo after reconnecting (with the username); kept short.
                    let tab: String = client.chars().take(64).collect();
                    break (file, tab, have);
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
    // Card 303: a drive file one is not in (the server owner too) joins as a made-up id would.
    let file = {
        let (app, user, asked) = (app.clone(), user.clone(), file.clone());
        crate::lockstat::spawn_blocking(move || crate::sharing::seen_id(&app.store, app.auth, user.as_ref(), &asked)).await.unwrap_or(file)
    };
    // Only people the file is shared with get in; viewers can't change it. The role is checked
    // before anything is noted, and the file id (the tab's text) is logged only quoted.
    let role = {
        let (app, user, file) = (app.clone(), user.clone(), file.clone());
        crate::lockstat::spawn_blocking(move || {
            let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::listcache::changed();
            let role = live_role(&app, user.as_ref(), &file);
            if role == crate::sharing::Role::None {
                crate::log::note(&app.store, &format!("{} was refused file {file:?} (no access)", who(&user)));
                return role;
            }
            if let Some(u) = &user {
                let _ = crate::spaces::note_opened(&app.store, u, &file);
            }
            let name = app.store.path_of(&file).ok().flatten().unwrap_or_else(|| format!("{file:?}"));
            crate::log::note(&app.store, &format!("{} opened {name}", who(&user)));
            role
        })
        .await
        .unwrap_or_default()
    };
    if role == crate::sharing::Role::None {
        let _ = socket.send(Message::Text(text(&ToClient::NoAccess { text: NO_ACCESS.into() }).into())).await;
        return;
    }
    // Only spreadsheets have a live room: a document opens in Starbase Docs, and any other file
    // (a photo, a PDF…) is never read or saved as a spreadsheet.
    let path = {
        let (app, file) = (app.clone(), file.clone());
        crate::lockstat::spawn_blocking(move || app.store.path_of(&file).ok().flatten()).await.ok().flatten()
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
    let name = who(&user);
    app.rooms.send(&app, &file, RoomMsg::Join { client: client.clone(), tab, user, can_edit, out, have });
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
                    Ok(msg) => app.rooms.send(&app, &file, RoomMsg::From { client: client.clone(), msg }),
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
                None => break,
            },
        }
    }
    app.rooms.send(&app, &file, RoomMsg::Leave { client });
}

// ---------------------------------------------------------------- rooms

const NO_ACCESS: &str = "You don't have access to this file.";
const DEVICE_REMOVED: &str = "This app was disconnected from your account. Connect it again to carry on.";

struct Client {
    out: UnboundedSender<String>,
    can_edit: bool,
    /// Who it is (None: a guest, with sign-in off), to check their access again.
    user: Option<crate::auth::User>,
    /// Whose undo history this tab uses: the username and the tab's own id, so the same tab
    /// can undo its earlier changes after reconnecting but nobody can undo as someone else.
    undo_as: String,
    /// When this tab was last sent the whole file on asking (Resync), and whether it asked again
    /// since (answered once RESYNC_GAP has passed).
    resync_at: Option<Instant>,
    resync_wanted: bool,
    person: sync::Person,
    /// Where the tab is (its last Presence), sent to people who join later.
    presence: Option<(usize, gridcraft_engine::selection::Selection)>,
    /// Waiting for this change as its finished state (after NeedState); other changes from
    /// this tab are dropped until it comes, and the tab sends them again.
    blocked: Option<u64>,
    /// Changes this tab undid, newest last.
    redo: Vec<Step>,
}

#[derive(Clone)]
struct Step {
    /// Whose change it is (`Client::undo_as`).
    by: String,
    before: Arc<Workbook>,
    after: Arc<Workbook>,
}

struct Room {
    app: Shared,
    file: String,
    session: Session,
    seq: u64,
    clients: HashMap<String, Client>,
    history: VecDeque<Step>,
    /// Who made each recent change, to tell whether a tab's change was made on exactly what
    /// the server had (then its fingerprint must match).
    authors: VecDeque<(u64, String)>,
    dirty_since: Option<Instant>,
    last_change: Instant,
    save_failed_at: Option<Instant>,
    empty_since: Option<Instant>,
    guests: u32,
    /// The file's version on disk when we last read or wrote it, and when we last looked.
    disk: Option<String>,
    disk_checked: Instant,
    /// When the preview picture was last drawn (at most once a minute while people edit).
    thumb_at: Option<Instant>,
    /// Where the file is (its path in the store), to notice it being moved or binned.
    path: Option<String>,
    /// Who made the last change not yet saved (for "Last changed by" in Details).
    last_editor: Option<String>,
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
    /// The whole-file fingerprint and the `seq` it is for (worked out once per revision).
    hash: Option<(u64, String)>,
    /// A save running in the background: the `seq` it saves and where its result comes.
    saving: Option<(u64, std::sync::mpsc::Receiver<Saved>)>,
    /// When everyone's access was last checked again.
    access_checked: Instant,
    /// The tab that made the last change and the sheet it is on: the file is saved open on that
    /// sheet, so a download or another device opens where the work was (each tab itself reopens
    /// where its person last was, remembered in the browser).
    last_sheet: Option<(String, usize)>,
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
    /// The editor it noted (given back on failure, for the next try).
    editor: Option<String>,
}

/// Why a save didn't happen.
enum SaveError {
    /// The file changed on disk since we read it: never write over that.
    Outside,
    Failed(String),
}

impl Room {
    fn run(app: Shared, file: String, rx: Receiver<RoomMsg>) {
        let mut room = Room {
            app,
            file,
            session: Session::new(),
            seq: 0,
            clients: HashMap::new(),
            history: VecDeque::new(),
            authors: VecDeque::new(),
            dirty_since: None,
            last_change: Instant::now(),
            save_failed_at: None,
            empty_since: Some(Instant::now()), // until someone joins (a room opened only to add sheets closes too)
            guests: 0,
            disk: None,
            disk_checked: Instant::now(),
            thumb_at: None,
            path: None,
            last_editor: None,
            last_edit: None,
            told: None,
            copy_told: None,
            copy_fails: 0,
            copy_failed_at: None,
            pristine_seq: None,
            hash: None,
            saving: None,
            access_checked: Instant::now(),
            last_sheet: None,
            announced: None,
            pending: None,
            chain_in: Vec::new(),
            import_seq: 0,
            import_asked: HashMap::new(),
        };
        let opened = room.open();
        if opened.is_ok() {
            room.refresh_imports(None);
        }
        loop {
            match rx.recv_timeout(Duration::from_millis(250)) {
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
            if room.saving.is_none() && room.disk_checked.elapsed() >= DISK_CHECK {
                room.check_disk();
            }
            if room.access_checked.elapsed() >= RECHECK {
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
        true
    }

    fn open(&mut self) -> Result<(), String> {
        let (name, bytes) = {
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
            let bytes = std::fs::read(&full).map_err(|e| format!("Can't read the file: {e}"))?;
            self.disk = self.app.store.version_of(&full).ok();
            self.disk_checked = Instant::now();
            (crate::store::base_of(&path), bytes)
        };
        let mut s = Session::new();
        let b64 = gridcraft_engine::io::base64_encode(&bytes);
        s.execute("file.open", json!({ "name": name, "base64": b64 })).map_err(|e| format!("Can't open the file: {e}"))?;
        // StarSheets' section of the file: Google Sheets' Clip back onto the cells, and the
        // imports the file last showed (the room may have closed since; nothing is fetched).
        sync::from_host_recalc(&mut s);
        self.session = s;
        self.pristine_seq = Some(self.seq);
        Ok(())
    }

    fn wb(&self) -> Option<Arc<Workbook>> {
        self.session.active().map(|d| d.wb.clone())
    }

    fn to(&self, client: &str, m: &ToClient) {
        if let Some(c) = self.clients.get(client) {
            let _ = c.out.send(text(m));
        }
    }

    /// Card 252: a message that may name a folder, worded for each tab's own person.
    fn all_each(&self, make: impl Fn(&Client) -> ToClient) {
        for c in self.clients.values() {
            let _ = c.out.send(text(&make(c)));
        }
    }

    fn all(&self, m: &ToClient) {
        let t = text(m);
        for c in self.clients.values() {
            let _ = c.out.send(t.clone());
        }
    }

    /// Who changed the file last and when: this room's own last change, else the one noted at
    /// the last save. Shown as the person's display name.
    fn last_edit_now(&self) -> Option<sync::LastEdit> {
        let (username, at) = self.last_edit.clone().or_else(|| crate::spaces::last_change(&self.app.store, &self.file))?;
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
    fn welcome(&mut self, have: Option<String>, can_edit: bool, you: &str) -> ToClient {
        let you = you.to_string();
        let last_edit = self.last_edit_now();
        let same = have.is_some() && have == self.disk && self.pristine_seq == Some(self.seq) && self.dirty_since.is_none();
        if same {
            crate::log::note(
                &self.app.store,
                &format!("{}: the tab already had this version (sent a check, not the file)", self.path.clone().unwrap_or_default()),
            );
            return ToClient::Welcome { seq: self.seq, workbook: None, spills: Vec::new(), hash: Some(self.whole_hash()), can_edit, last_edit, you };
        }
        let (workbook, spills) = self.snapshot();
        ToClient::Welcome { seq: self.seq, workbook: Some(workbook), spills, hash: None, can_edit, last_edit, you }
    }

    fn handle(&mut self, msg: RoomMsg) {
        match msg {
            RoomMsg::Join { client, tab, user, can_edit, out, have } => {
                // Names are the server's and never reused, so this doesn't happen; if it did, the
                // one already here stays (nobody can push someone else out).
                if self.clients.contains_key(&client) {
                    let _ = out.send(text(&ToClient::Message { text: "This connection is already open.".into() }));
                    return;
                }
                let _ = out.send(text(&self.welcome(have, can_edit, &client)));
                let undo_as = format!("{}/{tab}", user.as_ref().map_or("", |u| u.username.as_str()));
                // Without sign-in (STARBASE_AUTH=off) people are guests, numbered as they come.
                let person = match user.clone() {
                    Some(u) => sync::Person { client: client.clone(), username: u.username, name: u.name, colour: u.colour },
                    None => {
                        self.guests += 1;
                        let name = format!("Guest {}", self.guests);
                        let colour = starbase_design::people::css(starbase_design::people::person_colour(&name));
                        sync::Person { client: client.clone(), username: String::new(), name, colour }
                    }
                };
                for (other, c) in &self.clients {
                    if let Some((sheet, sel)) = &c.presence {
                        let _ = out.send(text(&ToClient::Presence { client: other.clone(), sheet: *sheet, sel: sel.clone() }));
                    }
                }
                self.clients.insert(
                    client,
                    Client {
                        out,
                        person,
                        can_edit,
                        user,
                        undo_as,
                        resync_at: None,
                        resync_wanted: false,
                        presence: None,
                        blocked: None,
                        redo: Vec::new(),
                    },
                );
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
            RoomMsg::Replaced => self.reload(),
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
            // From a connection that isn't (or is no longer) in the room: nothing it says counts.
            RoomMsg::From { client, .. } if !self.clients.contains_key(&client) => {}
            RoomMsg::From { client, msg }
                if matches!(msg, ToServer::Change { .. } | ToServer::Undo | ToServer::Redo)
                    && !self.clients.get(&client).is_some_and(|c| c.can_edit) =>
            {
                if let ToServer::Change { cseq, .. } = msg {
                    self.to(&client, &ToClient::Rejected { cseq, why: gridcraft_engine::VIEW_ONLY.into() });
                }
            }
            RoomMsg::From { client, msg } => match msg {
                ToServer::Change { cseq, base, change } => self.change(&client, cseq, base, change),
                ToServer::Undo => self.undo(&client),
                ToServer::Redo => self.redo(&client),
                ToServer::Resync => {
                    if let Some(c) = self.clients.get_mut(&client) {
                        c.resync_wanted = true;
                    }
                    self.serve_resyncs();
                }
                ToServer::Presence { sheet, sel } => {
                    if let Some(c) = self.clients.get_mut(&client) {
                        c.presence = Some((sheet, sel.clone()));
                    }
                    if let Some((by, at)) = &mut self.last_sheet
                        && *by == client
                    {
                        *at = sheet;
                    }
                    let m = text(&ToClient::Presence { client: client.clone(), sheet, sel });
                    for (other, c) in &self.clients {
                        if *other != client {
                            let _ = c.out.send(m.clone());
                        }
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
            let _ = c.out.send(text(&ToClient::People { people: people.clone(), you: id.clone() }));
        }
    }

    /// Whether every change after `base` came from `client`, so its change was made on exactly
    /// what the server has.
    fn same_base(&self, client: &str, base: u64) -> bool {
        base == self.seq
            || self.authors.iter().filter(|(s, _)| *s > base).all(|(_, c)| c == client) && self.authors.front().is_some_and(|(s, _)| *s <= base + 1)
    }

    fn change(&mut self, client: &str, cseq: u64, base: u64, change: Change) {
        let Some(c) = self.clients.get(client) else { return };
        if let Some(waiting) = c.blocked
            && (cseq != waiting || !matches!(change, Change::State { .. }))
        {
            return;
        }
        if let Change::Cmd { id, .. } = &change
            && !sync::server_allows(id)
        {
            self.to(client, &ToClient::Rejected { cseq, why: format!("The server doesn't run \"{id}\" for a tab.") });
            return;
        }
        let Some(before) = self.wb() else { return };
        if let Err(why) = sync::apply(&mut self.session, &change) {
            sync::restore_workbook(&mut self.session, &before);
            self.to(client, &ToClient::Rejected { cseq, why });
            return;
        }
        let Some(after) = self.wb() else { return };
        if let Change::Cmd { fp, .. } = &change
            && self.same_base(client, base)
            && sync::change_fingerprint(&before, &after) != *fp
        {
            sync::restore_workbook(&mut self.session, &before);
            if let Some(c) = self.clients.get_mut(client) {
                c.blocked = Some(cseq);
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
            c.blocked = None;
            c.redo.clear();
            if !c.person.username.is_empty() {
                self.last_editor = Some(c.person.username.clone());
                self.last_edit = Some((c.person.username.clone(), crate::store::now() as i64));
                self.copy_failed_at = None;
                self.copy_fails = 0;
            }
        }
        self.record(client, before.clone(), after.clone());
        self.all(&ToClient::Applied { seq: self.seq, client: client.to_string(), cseq, change });
        // Imports are the server's: a tab's finished state made before a snapshot arrived must
        // not take it away again.
        if sync::keep_imports(&mut self.session, &before) {
            self.server_change(after);
        }
        self.look_for_imports(&before);
        if self.seq.is_multiple_of(CHECK_EVERY) {
            self.check();
        }
    }

    fn record(&mut self, client: &str, before: Arc<Workbook>, after: Arc<Workbook>) {
        self.seq += 1;
        let by = self.clients.get(client).map(|c| c.undo_as.clone()).unwrap_or_default();
        self.history.push_back(Step { by, before, after });
        if self.history.len() > HISTORY {
            self.history.pop_front();
        }
        self.authors.push_back((self.seq, client.to_string()));
        if self.authors.len() > 1000 {
            self.authors.pop_front();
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
    /// has changed those cells since (`sync::undo_cells`).
    fn undo(&mut self, client: &str) {
        let Some(me) = self.clients.get(client).map(|c| c.undo_as.clone()) else { return };
        let Some(k) = self.history.iter().rposition(|s| s.by == me) else {
            self.to(client, &ToClient::Message { text: sync::NOTHING_TO_UNDO.into() });
            return;
        };
        let Some(current) = self.wb() else { return };
        let step = self.history[k].clone();
        if k + 1 == self.history.len() && Arc::ptr_eq(&current, &step.after) {
            sync::restore_workbook(&mut self.session, &step.before);
        } else {
            match sync::undo_cells(&step.before, &step.after, &current) {
                Ok(wb) => sync::set_workbook_recalc(&mut self.session, wb),
                Err(why) => {
                    self.to(client, &ToClient::Message { text: why.into() });
                    return;
                }
            }
        }
        self.history.remove(k);
        if let Some(c) = self.clients.get_mut(client) {
            c.redo.push(step);
        }
        sync::keep_imports(&mut self.session, &current);
        self.server_change(current.clone());
        self.look_for_imports(&current);
    }

    /// Redo of what you undid, the same way round.
    fn redo(&mut self, client: &str) {
        let Some(step) = self.clients.get(client).and_then(|c| c.redo.last()).cloned() else {
            self.to(client, &ToClient::Message { text: sync::NOTHING_TO_REDO.into() });
            return;
        };
        let Some(current) = self.wb() else { return };
        if Arc::ptr_eq(&current, &step.before) {
            sync::restore_workbook(&mut self.session, &step.after);
        } else {
            match sync::undo_cells(&step.after, &step.before, &current) {
                Ok(wb) => sync::set_workbook_recalc(&mut self.session, wb),
                Err(why) => {
                    self.to(client, &ToClient::Message { text: why.replace("undo", "redo") });
                    return;
                }
            }
        }
        if let Some(c) = self.clients.get_mut(client) {
            c.redo.pop();
        }
        self.history.push_back(step);
        sync::keep_imports(&mut self.session, &current);
        self.server_change(current.clone());
        self.look_for_imports(&current);
    }

    /// A change the server made (undo, redo): everyone applies it, as the finished state of what
    /// it changed (sender "" = the server).
    fn server_change(&mut self, before: Arc<Workbook>) {
        let Some(after) = self.wb() else { return };
        self.seq += 1;
        self.authors.push_back((self.seq, String::new()));
        self.dirty_since.get_or_insert_with(Instant::now);
        self.last_change = Instant::now();
        let patch = sync::make_patch(&before, &after);
        self.all(&ToClient::Applied { seq: self.seq, client: String::new(), cseq: 0, change: Change::State { patch } });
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
            self.server_change(after);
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
            self.server_change(before);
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
            self.server_change(before);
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
            self.server_change(before);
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
        for k in due {
            if let Some(c) = self.clients.get_mut(&k) {
                c.resync_wanted = false;
                c.resync_at = Some(Instant::now());
                let _ = c.out.send(m.clone());
            }
        }
    }

    /// Checks again what everyone here may do, the same way joining does (security review
    /// #10). Someone who may no longer open the file is told and disconnected; someone whose
    /// role changed between viewing and editing gets the file again with the new role.
    fn recheck(&mut self) {
        self.access_checked = Instant::now();
        if self.clients.is_empty() {
            return;
        }
        #[cfg(test)]
        {
            PLACE_TEST.lock().unwrap_or_else(|e| e.into_inner()).entry(self.file.clone()).or_default().0 += 1;
        }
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
                            // The place can't be read (data review S2): nobody gains anything, but
                            // removal always wins (review r2 M1): membership, shares and links are
                            // judged at the last indexed place (no NAS read), capped at what they
                            // have now. Joining still refuses on an error.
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
        let mut left = false;
        for (k, role) in roles {
            if role == crate::sharing::Role::None {
                if let Some(c) = self.clients.remove(&k) {
                    crate::log::note(
                        &self.app.store,
                        &format!("{} no longer has access to {}: disconnected", who(&c.user), self.path.clone().unwrap_or_default()),
                    );
                    // Dropping `out` ends the connection once this is sent.
                    let _ = c.out.send(text(&ToClient::NoAccess { text: NO_ACCESS.into() }));
                }
                left = true;
                continue;
            }
            let can_edit = role >= crate::sharing::Role::Edit;
            if self.clients.get(&k).is_some_and(|c| c.can_edit != can_edit) {
                let welcome = self.welcome(None, can_edit, &k);
                if let Some(c) = self.clients.get_mut(&k) {
                    c.can_edit = can_edit;
                    c.blocked = None;
                    c.redo.clear();
                    let _ = c.out.send(text(&welcome));
                }
            }
        }
        if left {
            self.people();
            if self.clients.is_empty() {
                self.empty_since = Some(Instant::now());
                self.save_if_due(true);
            }
        }
    }

    /// Starts a save once changes have rested (or have waited too long). The work (writing the
    /// .xlsx, the preview picture) runs on its own thread, so the room keeps taking changes and
    /// the server's file lock is held only while the file is written.
    fn save_if_due(&mut self, now_please: bool) {
        let Some(since) = self.dirty_since else { return };
        if self.saving.is_some() || self.save_failed_at.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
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
        std::thread::spawn(move || {
            let result = save_file(&app, &file, &wb, sheet, disk.as_deref(), editor.as_deref());
            if let Ok(Some(v)) = &result
                && thumb
                && let Ok(png) = crate::thumbs::draw(&wb)
            {
                let _ = crate::thumbs::keep(&app.store, &file, v, &png);
            }
            let _ = tx.send(Saved { result, editor });
        });
        self.saving = Some((self.seq, rx));
    }

    /// Takes in a background save's result, if it has finished.
    fn save_finished(&mut self) {
        let Some((seq, rx)) = &self.saving else { return };
        let saved = match rx.try_recv() {
            Ok(s) => s,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Saved { result: Err(SaveError::Failed("the save stopped".into())), editor: None },
        };
        let seq = *seq;
        self.saving = None;
        match saved.result {
            Ok(version) => {
                self.disk = version;
                // Changes made while it saved are still to be saved.
                if self.seq == seq {
                    self.dirty_since = None;
                }
                self.save_failed_at = None;
                self.told = None;
                self.all(&ToClient::Saved { at: now() as i64 });
            }
            Err(SaveError::Outside) => {
                self.last_editor = self.last_editor.take().or(saved.editor);
                self.check_disk();
            }
            Err(SaveError::Failed(why)) => {
                self.last_editor = self.last_editor.take().or(saved.editor);
                self.save_failed_at = Some(Instant::now());
                if self.told.as_deref() != Some(why.as_str()) {
                    crate::log::note(&self.app.store, &format!("couldn't save {}: {why}", self.path.clone().unwrap_or_default()));
                }
                // Moved to the bin: check_disk says so once, in plain words; other failures are
                // told once each, not every 10 s.
                if self.disk_now().is_some() && self.told.as_deref() != Some(why.as_str()) {
                    let text = format!("Couldn't save: {why}");
                    self.all_each(|c| ToClient::Message { text: crate::hidepath::shown_text(&self.app.store, c.user.as_ref(), &text) });
                    self.told = Some(why);
                }
            }
        }
    }

    /// The file's version on disk now (None: gone, moved to the bin, or unreadable).
    fn disk_now(&self) -> Option<String> {
        let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::listcache::changed();
        let path = self.app.store.path_of(&self.file).ok()??;
        self.app.store.version_of(&self.app.store.full(&path)).ok()
    }

    /// Someone may have changed the file outside StarSheets (in Excel, over a file share). If so,
    /// their version wins the file: changes made here that weren't saved yet go into a copy next
    /// to it, and every tab is shown the file as it is on disk now. Nothing is written over.
    fn check_disk(&mut self) {
        self.disk_checked = Instant::now();
        self.check_place();
        let now_on_disk = self.disk_now();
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
            self.save_failed_at = Some(Instant::now());
            self.copy_fails = self.copy_fails.saturating_add(1);
            self.copy_failed_at = Some(Instant::now());
            if self.copy_told.as_deref() != Some(why.as_str()) {
                crate::log::note(
                    &self.app.store,
                    &format!(
                        "{} changed outside Starbase; unsaved changes could NOT be kept ({why}) and are still open",
                        self.path.clone().unwrap_or_default()
                    ),
                );
                self.all(&ToClient::Message {
                    text: format!(
                        "This file was changed outside Starbase. Your changes couldn't be saved as a copy: {why}. They're still here; use File > Download to keep them."
                    ),
                });
                self.copy_told = Some(why.clone());
            }
            return;
        }
        self.copy_told = None;
        self.copy_fails = 0;
        self.copy_failed_at = None;
        crate::log::note(
            &self.app.store,
            &format!(
                "{} changed outside Starbase; {}",
                self.path.clone().unwrap_or_default(),
                match &kept {
                    Some(Ok(n)) => format!("unsaved changes kept in {n}"),
                    _ => "nothing was unsaved".into(),
                }
            ),
        );
        if matches!(kept, Some(Ok(_))) {
            self.dirty_since = None; // kept: don't make a second copy if reading fails below
        }
        self.reload();
        let text = match kept {
            Some(Ok(name)) => format!(
                "This file was changed outside Starbase (for example in Excel). You're now seeing that version; the changes made here in the last few seconds are kept in \u{201c}{name}\u{201d} in the same folder."
            ),
            _ => "This file was changed outside Starbase (for example in Excel), so it was opened again.".to_string(),
        };
        self.all_each(|c| ToClient::Message { text: crate::hidepath::shown_text(&self.app.store, c.user.as_ref(), &text) });
    }

    /// Notices the file being renamed, moved (here or in another tab, by anyone) or put in the bin,
    /// and tells every tab: they show the new name and place; in the bin, nothing saves until
    /// it's restored (then saving carries on by itself).
    fn check_place(&mut self) {
        let now = {
            let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
            crate::listcache::changed();
            self.app.store.path_of(&self.file).ok().flatten()
        };
        if now == self.path {
            return;
        }
        let (name, folder) = match (&now, &self.path) {
            (Some(p), _) | (None, Some(p)) => (crate::store::base_of(p), crate::store::parent_of(p)),
            (None, None) => return,
        };
        crate::log::note(
            &self.app.store,
            &format!("{} is now {}", self.path.clone().unwrap_or_default(), now.clone().unwrap_or_else(|| "in the bin".into())),
        );
        // Card 252: someone the file reaches through a share is told the shared folder's
        // stand-in, never the owner's folders above it.
        let binned = now.is_none();
        self.all_each(|c| ToClient::Moved {
            name: name.clone(),
            folder: crate::hidepath::shown_folder(&self.app.store, c.user.as_ref(), &folder),
            binned,
        });
        self.path = now;
        // Moved to another folder or space: other shares may apply now.
        self.recheck();
    }

    /// Copies the sheets of another spreadsheet file to the end of this one, as a change made by
    /// the server (every tab gets it at once; undo history isn't touched).
    fn add_sheets(&mut self, name: &str, bytes: &[u8], by: &str) -> Result<Vec<String>, String> {
        let mut s = Session::new();
        s.execute("file.open", json!({ "name": name, "base64": gridcraft_engine::io::base64_encode(bytes) }))
            .map_err(|e| format!("Can't read that sheet: {e}"))?;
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
        self.server_change(before);
        if !by.is_empty() {
            self.last_editor = Some(by.to_string());
            self.last_edit = Some((by.to_string(), crate::store::now() as i64));
            self.copy_failed_at = None;
            self.copy_fails = 0;
        }
        Ok(names)
    }

    /// Saves the room's workbook as a new file next to this one; returns its name.
    fn keep_copy(&self, wb: &Workbook) -> Result<String, String> {
        // Card 277 L3: the reserved name's journal entry goes when this ends (write_file renames
        // the copy over it, a new inode), not at the next start.
        let _claims = crate::store::claims::Scope::enter();
        let _g = self.app.lock.lock().unwrap_or_else(|e| e.into_inner());
        crate::listcache::changed();
        let store = &self.app.store;
        let path = store.path_of(&self.file).map_err(|e| e.to_string())?.ok_or("the file is gone")?;
        let folder = crate::store::parent_of(&path);
        let (stem, _) = crate::store::split_name(&crate::store::base_of(&path));
        // A long name is cut before the suffix, so the copy's name always fits on the disk.
        let suffix = format!(" (Starbase Sheets copy {})", crate::store::readable_stamp());
        let wanted = crate::store::name_with_suffix(&stem, &suffix, ".xlsx");
        let name = store.reserve_name(&folder, &wanted, ".xlsx", None).map_err(|e| e.msg)?;
        let target = store.full(&crate::store::join(&folder, &name));
        // The file we just created: only it, and only while still empty, may be removed again.
        let claimed_ino = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(&target).ok().map(|m| m.ino())
        };
        // The name was claimed by creating an empty file: when the copy can't be written, that
        // empty file must not stay behind (it would look like a saved copy).
        let written = (|| -> Result<(), String> {
            let bytes = gridcraft_engine::io::save_bytes(wb, &name).map_err(|e| e.to_string())?;
            #[cfg(test)]
            if COPY_FAILS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|d| target.starts_with(d)) {
                return Err("the folder is read-only".into());
            }
            store.write_file(&target, &bytes).map_err(|e| e.to_string())
        })();
        if let Err(e) = written {
            remove_if_still_ours(&target, claimed_ino);
            return Err(e);
        }
        Ok(name)
    }

    /// Reads the file again and gives every tab the new state (history starts again).
    fn reload(&mut self) {
        if self.open().is_ok() {
            self.history.clear();
            self.dirty_since = None;
            self.seq += 1;
            self.pristine_seq = Some(self.seq);
            let (workbook, spills) = self.snapshot();
            self.all(&ToClient::Reset { seq: self.seq, workbook, spills });
        }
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

/// Writes `wb` over file `id`, as long as the file on disk is still `expected` (never over a
/// change made outside StarSheets). The .xlsx is made before taking the server's file lock.
/// Returns the file's new version. `sheet`: the sheet the file opens on (the last editor's).
fn save_file(
    app: &Shared,
    id: &str,
    wb: &Workbook,
    sheet: Option<usize>,
    expected: Option<&str>,
    editor: Option<&str>,
) -> Result<Option<String>, SaveError> {
    let failed = |e: String| SaveError::Failed(e);
    // Cells with Google Sheets' Clip are listed in StarSheets' section (Excel has no such setting).
    let mut wb = wb.clone();
    if let Some(at) = sheet.filter(|at| wb.sheet(*at).is_some_and(|sh| sh.visibility == gridcraft_engine::model::Visibility::Visible)) {
        wb.set_active_sheet(at);
    }
    sync::into_host(&mut wb);
    let name = app.store.path_of(id).ok().flatten().map(|p| crate::store::base_of(&p)).unwrap_or_else(|| "file.xlsx".into());
    let bytes = gridcraft_engine::io::save_bytes(&wb, &name).map_err(|e| failed(e.to_string()))?;
    let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
    crate::listcache::changed();
    let path = app.store.path_of(id).map_err(|e| failed(e.to_string()))?.ok_or_else(|| failed("the file was moved to the bin".into()))?;
    let full = app.store.full(&path);
    if app.store.version_of(&full).ok().as_deref() != expected {
        return Err(SaveError::Outside);
    }
    app.store.keep_version(id, &full).map_err(|e| failed(e.to_string()))?;
    app.store.write_file(&full, &bytes).map_err(|e| failed(e.to_string()))?;
    let version = app.store.version_of(&full).ok();
    if let Some(who) = editor {
        let _ = crate::spaces::note_changed(&app.store, id, who);
    }
    crate::log::note(&app.store, &format!("saved {path} (last change by {})", editor.unwrap_or("someone")));
    Ok(version)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::App;
    use crate::store::Store;
    use std::collections::HashMap;
    use tokio::sync::mpsc::UnboundedReceiver;

    pub(crate) struct Tab {
        name: String,
        pub(crate) rx: UnboundedReceiver<String>,
        pub(crate) session: Session,
        seq: u64,
        cseq: u64,
        /// Who-is-here messages, kept aside.
        seen: Vec<ToClient>,
    }

    /// Polls until the condition holds (at most 10 s): the room saves on its own thread, and a fixed
    /// sleep flakes under load.
    fn wait_until(mut cond: impl FnMut() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while !cond() && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn app() -> (Shared, String, std::path::PathBuf) {
        app_with(false)
    }

    /// A test server with one file; `auth`: sign-in on (people and sharing apply).
    fn app_with(auth: bool) -> (Shared, String, std::path::PathBuf) {
        app_named(auth, "t.csv")
    }

    fn app_named(auth: bool, file_name: &str) -> (Shared, String, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("starsheets-live-{}", crate::store::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file_name), "a,b\n1,2\n").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        let app = Arc::new(App {
            store,
            base: dir.clone(),
            lock: &crate::store::LOCK,
            location: String::new(),
            auth,
            site: None,
            rooms: Rooms::default(),
            imports: Default::default(),
            oidc: None,
        });
        (app, id, dir)
    }

    pub(crate) fn next(t: &mut Tab) -> ToClient {
        // Card 185: a generous cap (only a real hang hits it); a busy machine is just slower.
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            if let Ok(m) = t.rx.try_recv() {
                let m: ToClient = serde_json::from_str(&m).unwrap();
                if matches!(m, ToClient::People { .. } | ToClient::Presence { .. }) {
                    t.seen.push(m);
                    continue;
                }
                return m;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("{}: nothing from the server", t.name);
    }

    fn join(app: &Shared, file: &str, name: &str) -> Tab {
        join_as(app, file, name, name, None, true)
    }

    /// Joins as connection `name` (the server's name for it), from a tab with id `tab`.
    pub(crate) fn join_as(app: &Shared, file: &str, name: &str, tab: &str, user: Option<crate::auth::User>, can_edit: bool) -> Tab {
        let (out, rx) = unbounded_channel();
        app.rooms.send(app, file, RoomMsg::Join { client: name.into(), tab: tab.into(), user, can_edit, out, have: None });
        let mut t = Tab { name: name.into(), rx, session: Session::new(), seq: 0, cseq: 0, seen: Vec::new() };
        match next(&mut t) {
            ToClient::Welcome { seq, workbook, .. } => {
                t.session.execute("file.new", json!({})).unwrap();
                sync::set_workbook(&mut t.session, sync::workbook_from_json(&workbook.expect("a test tab gets the workbook"), None).unwrap());
                t.seq = seq;
            }
            m => panic!("expected welcome, got {m:?}"),
        }
        t.session.sync_log = Some(Vec::new());
        t
    }

    /// The tab `client` closes (as the socket ending does).
    pub(crate) fn leave(app: &Shared, file: &str, client: &str) {
        app.rooms.send(app, file, RoomMsg::Leave { client: client.into() });
    }

    /// Runs a command in the tab and sends what it logged, as the web app does.
    pub(crate) fn edit(app: &Shared, file: &str, t: &mut Tab, id: &str, p: serde_json::Value) {
        t.session.execute(id, p).unwrap();
        for st in t.session.sync_log.replace(Vec::new()).unwrap() {
            let change = if sync::replayable(&st.id) && sync::server_allows(&st.id) {
                let fp = sync::change_fingerprint(&st.before, &st.after);
                Change::Cmd { sheet: st.sheet, sel: st.selection, id: st.id, params: st.params, locale: sync::InputLocale::current(), fp }
            } else {
                Change::State { patch: sync::make_patch(&st.before, &st.after) }
            };
            t.cseq += 1;
            app.rooms.send(app, file, RoomMsg::From { client: t.name.clone(), msg: ToServer::Change { cseq: t.cseq, base: t.seq, change } });
        }
    }

    /// Takes one Applied: the sender just notes the revision, others apply the change. A "saved"
    /// notice on the way is skipped: the room saves on its own clock (SAVE_IDLE), so a test that
    /// waits a few seconds gets one in between (card #73).
    pub(crate) fn take_applied(t: &mut Tab) -> (String, u64) {
        let mut m = next(t);
        while matches!(m, ToClient::Saved { .. }) {
            m = next(t);
        }
        match m {
            ToClient::Applied { seq, client, cseq, change } => {
                if client != t.name {
                    sync::apply(&mut t.session, &change).unwrap();
                }
                t.seq = seq;
                (client, cseq)
            }
            m => panic!("{}: expected applied, got {m:?}", t.name),
        }
    }

    /// Applies what reaches tab `t` until `cond` holds (at most `secs` seconds); whether it does.
    /// For results that depend on the server's timing (a busy CI machine), instead of a fixed wait.
    fn applied_until(t: &mut Tab, secs: u64, cond: impl Fn(&Tab) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(secs.max(60));
        while !cond(t) && Instant::now() < end {
            let Ok(m) = t.rx.try_recv() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            if let ToClient::Applied { seq, client, change, .. } = serde_json::from_str(&m).unwrap() {
                if client != t.name {
                    sync::apply(&mut t.session, &change).unwrap();
                }
                t.seq = seq;
            }
        }
        cond(t)
    }

    fn print(t: &Tab) -> String {
        sync::fingerprint(&t.session.active().unwrap().wb)
    }

    #[test]
    fn a_tab_on_an_older_protocol_reloads() {
        assert!(needs_reload(8), "protocol 8 knows no grid sizes");
        assert!(needs_reload(sync::PROTOCOL + 1));
        assert!(!needs_reload(sync::PROTOCOL));
    }

    /// One person makes the sheet smaller while another types below the new end: the typing
    /// isn't lost, the grid grows to hold it (on the server and in the first person's tab).
    #[test]
    fn shrinking_while_someone_types_below_keeps_the_typing() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        let mut b = join(&app, &file, "b");
        edit(&app, &file, &mut a, "home.deleteRows", json!({"rows": "51:1048576"}));
        take_applied(&mut a);
        take_applied(&mut b);
        // b types before it hears that a made the sheet 40 rows (b's change is on an older base);
        // the server runs b's typing after a's delete, so the grid grows back to hold it.
        edit(&app, &file, &mut a, "home.deleteRows", json!({"rows": "41:50"}));
        edit(&app, &file, &mut b, "cell.set", json!({"cell": "B45", "input": "typed"}));
        for _ in 0..2 {
            take_applied(&mut a);
        }
        let sh = a.session.active().unwrap().wb.sheets[0].clone();
        assert_eq!(sh.value(gridcraft_engine::core::CellRef::parse("B45").unwrap()), gridcraft_engine::core::Value::Text("typed".into()));
        assert!(sh.row_count() >= 45, "the grid grew to hold it: {}", sh.row_count());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_tabs_stay_identical_and_the_file_is_saved() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        let mut b = join(&app, &file, "b");
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "from a"}));
        edit(&app, &file, &mut b, "cell.set", json!({"cell": "C2", "input": "from b"}));
        for _ in 0..2 {
            take_applied(&mut a);
            take_applied(&mut b);
        }
        assert_eq!(print(&a), print(&b));
        // A paste travels as finished state.
        a.session.sync_log = None;
        a.session.execute("selection.set", json!({"range": "A1:B2"})).unwrap();
        a.session.execute("edit.copy", json!({})).unwrap();
        a.session.execute("selection.set", json!({"range": "E5"})).unwrap();
        a.session.sync_log = Some(Vec::new());
        edit(&app, &file, &mut a, "edit.paste", json!({}));
        take_applied(&mut a);
        take_applied(&mut b);
        assert_eq!(print(&a), print(&b));
        // Leaving saves at once.
        app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
        app.rooms.send(&app, &file, RoomMsg::Leave { client: "b".into() });
        wait_until(|| std::fs::read_to_string(dir.join("t.csv")).is_ok_and(|s| s.contains("from a") && s.contains("from b")));
        let saved = std::fs::read_to_string(dir.join("t.csv")).unwrap();
        assert!(saved.contains("from a") && saved.contains("from b"), "{saved}");
        let copies = std::fs::read_dir(dir.join(".starsheets/versions").join(&file)).unwrap().flatten();
        assert_eq!(copies.filter(|e| !e.file_name().to_string_lossy().ends_with(".json")).count(), 1, "the old copy is kept");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A tab that already opened the file's current version gets a fingerprint instead of the
    /// whole workbook (protocol 5); a tab with another version, or once the file has changed
    /// here, gets the workbook.
    #[test]
    fn a_tab_with_the_same_version_is_not_sent_the_workbook_again() {
        let (app, file, dir) = app();
        let version = app.store.version_of(&dir.join("t.csv")).unwrap();
        let welcome = |have: Option<String>, name: &str| {
            let (out, rx) = unbounded_channel();
            app.rooms.send(&app, &file, RoomMsg::Join { client: name.into(), tab: name.into(), user: None, can_edit: true, out, have });
            let mut t = Tab { name: name.into(), rx, session: Session::new(), seq: 0, cseq: 0, seen: Vec::new() };
            next(&mut t)
        };
        let ToClient::Welcome { workbook: None, hash: Some(hash), .. } = welcome(Some(version.clone()), "same") else {
            panic!("expected no workbook")
        };
        // The hash is the file as anyone opening it gets it.
        let mut s = Session::new();
        let b64 = gridcraft_engine::io::base64_encode(&std::fs::read(dir.join("t.csv")).unwrap());
        s.execute("file.open", json!({ "name": "t.csv", "base64": b64 })).unwrap();
        sync::from_host_recalc(&mut s);
        assert_eq!(hash, sync::fingerprint(&s.active().unwrap().wb));
        assert!(matches!(welcome(Some("other".into()), "old"), ToClient::Welcome { workbook: Some(_), .. }));
        assert!(matches!(welcome(None, "none"), ToClient::Welcome { workbook: Some(_), .. }));
        let mut a = join(&app, &file, "a");
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "x"}));
        take_applied(&mut a);
        assert!(matches!(welcome(Some(version), "late"), ToClient::Welcome { workbook: Some(_), .. }), "changed since: sent whole");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Waits for the next Message, skipping anything else.
    fn message(t: &mut Tab) -> String {
        for _ in 0..20 {
            if let ToClient::Message { text } = next(t) {
                return text;
            }
        }
        panic!("no message");
    }

    #[test]
    fn open_tabs_hear_about_moves_and_get_copied_sheets() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        // Renamed (by the files API, or anyone): the tab is told the new name and folder.
        std::fs::create_dir_all(dir.join("Work")).unwrap();
        {
            let _g = app.lock.lock().unwrap();
            crate::listcache::changed();
            let q: HashMap<String, String> = [("folder".to_string(), "Work".to_string())].into();
            app.store.route("POST", &["files".into(), file.clone(), "move".into()], &q, None, b"").unwrap();
        }
        let mut moved = None;
        for _ in 0..20 {
            if let ToClient::Moved { name, folder, binned } = next(&mut a) {
                moved = Some((name, folder, binned));
                break;
            }
        }
        assert_eq!(moved, Some(("t.csv".into(), "Work".into(), false)));
        // Another spreadsheet's sheet copied in: every tab gets it.
        let names = app.rooms.add_sheets(&app, &file, "x.csv".into(), b"from,another\n1,2\n".to_vec(), String::new()).unwrap();
        assert_eq!(names.len(), 1);
        assert!(matches!(next(&mut a), ToClient::Applied { .. }));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn changes_made_outside_starsheets_are_never_overwritten() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        // Changed outside while nothing is unsaved: the room opens the file again.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.join("t.csv"), "a,b\n1,2\nexcel,3\n").unwrap();
        assert!(matches!(next(&mut a), ToClient::Reset { .. }));
        assert!(message(&mut a).contains("opened again"));
        // Changed outside while a change waits to be saved: ours goes into a copy, theirs stays.
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "ours"}));
        take_applied(&mut a);
        std::fs::write(dir.join("t.csv"), "a,b\ntheirs,9\n").unwrap();
        assert!(matches!(next(&mut a), ToClient::Reset { .. }));
        assert!(message(&mut a).contains("Starbase Sheets copy"));
        app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
        wait_until(|| std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("Starbase Sheets copy")));
        assert!(std::fs::read_to_string(dir.join("t.csv")).unwrap().contains("theirs"), "their version is untouched");
        let copies: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains("Starbase Sheets copy"))
            .collect();
        assert_eq!(copies.len(), 1, "{copies:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The safety copy can't be written (read-only folder, full disk): the edits stay open in
    /// the tab, nothing is reloaded over them, no empty copy is left, and it says so (card 315).
    #[test]
    fn edits_are_kept_when_the_safety_copy_cannot_be_written() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": "ours"}));
        take_applied(&mut a);
        COPY_FAILS.lock().unwrap().push(dir.clone());
        std::fs::write(dir.join("t.csv"), "a,b\ntheirs,9\n").unwrap();
        let text = message(&mut a);
        assert!(text.contains("couldn't be saved as a copy") && text.contains("still here"), "{text}");
        assert!(!text.contains("Apply"));
        // Let it check again a few times: still no reload, no second message, no copy file.
        std::thread::sleep(Duration::from_millis(900));
        let all: Vec<ToClient> = std::iter::from_fn(|| a.rx.try_recv().ok()).map(|m| serde_json::from_str(&m).unwrap()).collect();
        assert!(!all.iter().any(|m| matches!(m, ToClient::Reset { .. } | ToClient::Message { .. })), "nothing reloaded or repeated");
        let leftovers = |d: &std::path::Path| -> Vec<String> {
            std::fs::read_dir(d)
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.contains("copy"))
                .collect()
        };
        assert!(leftovers(&dir).is_empty(), "no empty copy left behind: {:?}", leftovers(&dir));
        assert!(std::fs::read_to_string(dir.join("t.csv")).unwrap().contains("theirs"), "their file untouched");
        // The folder works again: the copy is made at the next check and the tab reloads.
        COPY_FAILS.lock().unwrap().retain(|d| d != &dir);
        assert!(matches!(next(&mut a), ToClient::Reset { .. }));
        assert!(message(&mut a).contains("Starbase Sheets copy"));
        wait_until(|| !leftovers(&dir).is_empty());
        let copy = leftovers(&dir).remove(0);
        assert!(std::fs::metadata(dir.join(&copy)).unwrap().len() > 0, "the copy has the edits");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Card 315 L1: the retry gap grows with each failure, and a copy is due only after it.
    #[test]
    fn copy_retries_back_off() {
        let unit = |d: Duration| if cfg!(test) { d.as_millis() as u64 } else { d.as_secs() };
        let gaps: Vec<u64> = (1..=7).map(|f| unit(copy_backoff(f))).collect();
        assert_eq!(gaps, vec![3, 10, 30, 60, 300, 300, 300]);
        // Fake clock: ticks of one gap-unit; attempts counted over 400 units with failures.
        let (mut fails, mut last, mut attempts) = (0u32, None::<u64>, 0);
        for t in 0..400u64 {
            if last.is_none_or(|l| copy_retry_due(fails, Duration::from_millis(t - l))) {
                attempts += 1;
                fails += 1;
                last = Some(t);
            }
        }
        assert!(attempts <= 7, "{attempts} attempts in 400 units (a check every unit would be 400)");
        assert!(!copy_retry_due(2, Duration::from_millis(9)) && copy_retry_due(2, Duration::from_millis(10)));
    }

    /// Card 315 L2: a claimed copy that got content (or was replaced) is not removed.
    #[test]
    fn claimed_copy_is_removed_only_while_empty_and_ours() {
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("c315-claim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x.xlsx");
        std::fs::write(&f, b"").unwrap();
        let ino = std::fs::metadata(&f).unwrap().ino();
        std::fs::write(&f, b"someone else wrote this").unwrap();
        remove_if_still_ours(&f, Some(ino));
        assert!(f.exists(), "a file with content stays");
        std::fs::remove_file(&f).unwrap();
        std::fs::write(&f, b"").unwrap(); // a new empty file, another inode (or none known)
        remove_if_still_ours(&f, None);
        assert!(f.exists(), "unknown claim: stays");
        let ino2 = std::fs::metadata(&f).unwrap().ino();
        remove_if_still_ours(&f, Some(ino2 + 1_000_000));
        assert!(f.exists(), "different inode: stays");
        remove_if_still_ours(&f, Some(ino2));
        assert!(!f.exists(), "still empty and ours: removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An outside change to `file_name` while an edit waits: the edit must land in a copy.
    /// Returns the copies' names.
    fn outside_change_copies(file_name: &str, times: usize) -> Vec<String> {
        let (app, file, dir) = app_named(false, file_name);
        let mut a = join(&app, &file, "a");
        for i in 0..times {
            edit(&app, &file, &mut a, "cell.set", json!({"cell": "C1", "input": format!("ours{i}")}));
            take_applied(&mut a);
            std::fs::write(dir.join(file_name), format!("a,b\ntheirs,{i}\n")).unwrap();
            assert!(matches!(next(&mut a), ToClient::Reset { .. }));
            assert!(message(&mut a).contains("Starbase Sheets copy"), "kept, not lost");
        }
        app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
        let copies = |d: &std::path::Path| -> Vec<String> {
            std::fs::read_dir(d)
                .unwrap()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.contains("Starbase Sheets copy"))
                .collect()
        };
        wait_until(|| copies(&dir).len() == times);
        let mut found = copies(&dir);
        found.sort();
        let _ = std::fs::remove_dir_all(dir);
        found
    }

    #[test]
    fn a_very_long_name_still_gets_its_copy() {
        let name = format!("{}.csv", "a".repeat(225));
        assert_eq!(name.len(), 229);
        let copies = outside_change_copies(&name, 1);
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert!(copies[0].ends_with(").xlsx") && copies[0].len() <= 240, "{copies:?}");
    }

    #[test]
    fn a_long_name_of_wide_letters_is_cut_on_a_letter() {
        let name = format!("{}.csv", "\u{6f22}".repeat(75)); // 225 bytes
        let copies = outside_change_copies(&name, 1);
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert!(copies[0].ends_with(").xlsx") && copies[0].len() <= 240, "{copies:?}");
        assert!(copies[0].starts_with('\u{6f22}'));
    }

    #[test]
    fn two_copies_in_one_minute_get_a_number() {
        let name = format!("{}.csv", "b".repeat(225));
        let copies = outside_change_copies(&name, 2);
        // (A minute change between the two would give two different stamps, no "(2)".)
        assert_eq!(copies.len(), 2, "{copies:?}");
        let stamps: std::collections::HashSet<_> = copies.iter().map(|c| c.split("copy ").nth(1).unwrap_or("")[..16].to_string()).collect();
        if stamps.len() == 1 {
            assert!(copies.iter().any(|c| c.ends_with(" (2).xlsx")), "{copies:?}");
        }
        assert!(copies.iter().all(|c| c.len() <= 240), "{copies:?}");
    }

    #[test]
    fn a_wrong_replay_asks_for_the_finished_state() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        let change = Change::Cmd {
            sheet: 0,
            sel: gridcraft_engine::selection::Selection::default(),
            id: "cell.set".into(),
            params: json!({"cell": "A1", "input": "x"}),
            locale: sync::InputLocale::current(),
            fp: "not the right one".into(),
        };
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Change { cseq: 1, base: 0, change } });
        assert!(matches!(next(&mut a), ToClient::NeedState { cseq: 1 }));
        // Until the state comes, its next change is dropped; the state is accepted.
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "B9", "input": "later"}));
        let wb = a.session.active().unwrap().wb.clone();
        let patch = sync::make_patch(&wb, &wb);
        app.rooms.send(
            &app,
            &file,
            RoomMsg::From { client: "a".into(), msg: ToServer::Change { cseq: 1, base: 0, change: Change::State { patch } } },
        );
        assert_eq!(take_applied(&mut a), ("a".into(), 1));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn people_and_where_they_are() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        let sel = gridcraft_engine::selection::Selection::default();
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Presence { sheet: 0, sel: sel.clone() } });
        let mut b = join(&app, &file, "b");
        // b hears where a already is, and both hear that two people are here.
        std::thread::sleep(Duration::from_millis(100));
        while let Ok(m) = b.rx.try_recv() {
            b.seen.push(serde_json::from_str(&m).unwrap());
        }
        assert!(b.seen.iter().any(|m| matches!(m, ToClient::Presence { client, .. } if client == "a")), "{:?}", b.seen.len());
        assert!(b.seen.iter().any(|m| matches!(m, ToClient::People { people, you } if people.len() == 2 && you == "b")));
        while let Ok(m) = a.rx.try_recv() {
            a.seen.push(serde_json::from_str(&m).unwrap());
        }
        assert!(a.seen.iter().any(|m| matches!(m, ToClient::People { people, .. } if people.iter().any(|p| p.name == "Guest 2"))));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A new spreadsheet: the tab uploads it as it was before the first edit and sends the edit as
    /// a change, so the very first edit can be undone (it used to answer "Nothing to undo.").
    #[test]
    fn the_first_edit_of_a_new_file_can_be_undone() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        let start = print(&a);
        // What the tab did before the file was on the server, as it sends it once it has joined.
        let doc = a.session.active().unwrap().uid;
        a.session.execute("cell.set", json!({"cell": "A5", "input": "=SUM(1,2)"})).unwrap();
        let (base, steps) = sync::new_file_plan(a.session.sync_log.as_ref().unwrap(), doc).unwrap();
        assert_eq!(sync::fingerprint(&base), start, "the upload is the file before the edit");
        assert_eq!(steps.len(), 1);
        a.session.execute("edit.undo", json!({})).unwrap();
        a.session.sync_log = Some(Vec::new());
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "A5", "input": "=SUM(1,2)"}));
        take_applied(&mut a);
        assert_ne!(print(&a), start);
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Undo });
        assert_eq!(take_applied(&mut a).0, "", "the undo is done by the server, not answered with a message");
        assert_eq!(print(&a), start);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn undo_only_your_own_latest_change() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        let mut b = join(&app, &file, "b");
        let start = print(&a);
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "A5", "input": "a's"}));
        take_applied(&mut a);
        take_applied(&mut b);
        app.rooms.send(&app, &file, RoomMsg::From { client: "b".into(), msg: ToServer::Undo });
        assert!(matches!(next(&mut b), ToClient::Message { .. }));
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Undo });
        for t in [&mut a, &mut b] {
            assert_eq!(take_applied(t).0, "", "undo comes from the server");
        }
        assert_eq!(print(&a), start);
        assert_eq!(print(&b), start);
        // Undo of a's change after b changed another cell keeps b's change.
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "A7", "input": "a again"}));
        take_applied(&mut a);
        take_applied(&mut b);
        edit(&app, &file, &mut b, "cell.set", json!({"cell": "B7", "input": "b's"}));
        take_applied(&mut a);
        take_applied(&mut b);
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Undo });
        take_applied(&mut a);
        take_applied(&mut b);
        let csv = |t: &Tab| {
            format!(
                "{:?}",
                t.session.active().unwrap().wb.sheets[0].cells.iter().map(|(c, x)| (c.a1(), format!("{:?}", x.value))).collect::<Vec<_>>()
            )
        };
        assert!(!csv(&b).contains("a again") && csv(&b).contains("b's"), "{}", csv(&b));
        assert_eq!(print(&a), print(&b));
        // b overwrites a's cell: a's undo is refused.
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "C8", "input": "a3"}));
        take_applied(&mut a);
        take_applied(&mut b);
        edit(&app, &file, &mut b, "cell.set", json!({"cell": "C8", "input": "b over"}));
        take_applied(&mut a);
        take_applied(&mut b);
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Undo });
        assert!(matches!(next(&mut a), ToClient::Message { text } if text == sync::UNDO_CHANGED));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Security review #3: a tab that reuses another tab's id (it is sent to everyone) gets its
    /// own connection name from the server, so it can't push that tab out, edit as it (when it
    /// may only view) or undo its changes.
    #[test]
    fn a_tab_cannot_pass_itself_off_as_another() {
        use crate::sharing::{Item, Role, Share};
        // Real accounts with real shares: the periodic access check (every RECHECK, 300 ms in
        // tests) would otherwise disconnect people who don't exist, or re-send a viewer the file
        // as an editor, on a slow machine (the test failed at random, 2026-11-26).
        let (app, file, dir) = app_with(true);
        crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
        let users: Vec<_> = [("ed", Role::Edit), ("vi", Role::View), ("mal", Role::Edit)]
            .into_iter()
            .map(|(n, r)| (crate::auth::add(&app.store, n, n, "a long password").unwrap(), r))
            .collect();
        let people = users.iter().map(|(u, r)| (u.username.clone(), *r)).collect();
        crate::sharing::set(&app.store, Item::File(&file), &Share { people, link: Role::None, ..Default::default() }).unwrap();
        let person = |n: &str| users.iter().find(|(u, _)| u.username == n).map(|(u, _)| u.clone());
        let mut ed = join_as(&app, &file, "c1", "tab1", person("ed"), true);
        let mut viewer = join_as(&app, &file, "c2", "tab1", person("vi"), false);
        // A second Join under a name already in the room is refused; the editor stays.
        let (out, rx) = unbounded_channel();
        app.rooms.send(&app, &file, RoomMsg::Join { client: "c1".into(), tab: "tab1".into(), user: person("vi"), can_edit: false, out, have: None });
        let mut late = Tab { name: "late".into(), rx, session: Session::new(), seq: 0, cseq: 0, seen: Vec::new() };
        assert!(matches!(next(&mut late), ToClient::Message { text } if text.contains("already open")));
        // The viewer's change is refused, whatever tab id it gave.
        edit(&app, &file, &mut viewer, "cell.set", json!({"cell": "A9", "input": "viewer"}));
        assert!(matches!(next(&mut viewer), ToClient::Rejected { .. }));
        // The editor still edits, and gets its own changes back as its own.
        edit(&app, &file, &mut ed, "cell.set", json!({"cell": "A5", "input": "ed's"}));
        assert_eq!(take_applied(&mut ed), ("c1".into(), 1));
        take_applied(&mut viewer);
        // Another editor with the same tab id can't undo the first editor's change.
        let mut mal = join_as(&app, &file, "c3", "tab1", person("mal"), true);
        app.rooms.send(&app, &file, RoomMsg::From { client: "c3".into(), msg: ToServer::Undo });
        assert!(matches!(next(&mut mal), ToClient::Message { text } if text == "Nothing to undo."));
        // Nor can a connection that isn't in the room.
        app.rooms.send(&app, &file, RoomMsg::From { client: "ghost".into(), msg: ToServer::Undo });
        // The editor's own undo works (the first thing after the refused ones).
        app.rooms.send(&app, &file, RoomMsg::From { client: "c1".into(), msg: ToServer::Undo });
        assert_eq!(take_applied(&mut ed).0, "", "undo comes from the server");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Security review #10: access is checked again while the file is open, at once after a
    /// sharing change (recheck_access) and every RECHECK anyway.
    #[test]
    fn access_is_checked_again_while_the_file_is_open() {
        use crate::sharing::{Item, Role, Share};
        let (app, file, dir) = app_with(true);
        crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
        let bob = crate::auth::add(&app.store, "bob", "Bob", "a long password").unwrap();
        let share = |role: Role| {
            let people = if role == Role::None { Vec::new() } else { vec![("bob".to_string(), role)] };
            crate::sharing::set(&app.store, Item::File(&file), &Share { people, link: Role::None, ..Default::default() }).unwrap();
        };
        share(Role::Edit);
        let mut b = join_as(&app, &file, "c1", "tab", Some(bob), true);
        // Made a viewer: told at once, with the file again and its own name.
        share(Role::View);
        app.rooms.recheck_access();
        match next(&mut b) {
            ToClient::Welcome { can_edit, you, .. } => {
                assert!(!can_edit);
                assert_eq!(you, "c1");
            }
            m => panic!("expected welcome, got {m:?}"),
        }
        edit(&app, &file, &mut b, "cell.set", json!({"cell": "A1", "input": "x"}));
        assert!(matches!(next(&mut b), ToClient::Rejected { .. }));
        // Share taken away, nobody says so: the periodic check finds it and disconnects.
        share(Role::None);
        assert!(matches!(next(&mut b), ToClient::NoAccess { .. }));
        for _ in 0..100 {
            match b.rx.try_recv() {
                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => break,
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        assert!(matches!(b.rx.try_recv(), Err(tokio::sync::mpsc::error::TryRecvError::Disconnected)), "the connection is ended");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A tab asking for the whole file over and over gets it at most once per RESYNC_GAP.
    #[test]
    fn resync_is_rate_limited() {
        let (app, file, dir) = app();
        let mut a = join(&app, &file, "a");
        // Card 185: judged by what arrives, not by fixed sleeps a busy machine outruns. Five asks
        // get the file twice: once at once, once more (the asks in between) no sooner than
        // RESYNC_GAP after the first went out, which was after `asked`.
        let asked = Instant::now();
        for _ in 0..5 {
            app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Resync });
        }
        assert!(matches!(next(&mut a), ToClient::Reset { .. }));
        assert!(matches!(next(&mut a), ToClient::Reset { .. }), "the asks in between are answered");
        assert!(asked.elapsed() >= RESYNC_GAP, "not again straight away: {:?}", asked.elapsed());
        std::thread::sleep(RESYNC_GAP * 2);
        let mut resets = 0;
        while let Ok(m) = a.rx.try_recv() {
            resets += usize::from(matches!(serde_json::from_str(&m).unwrap(), ToClient::Reset { .. }));
        }
        assert_eq!(resets, 0, "the asks in between are answered once");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The file is saved open on the sheet of whoever changed it last, not the one it was first
    /// saved on (someone who added Sheet2 early saw an empty Sheet2 on every reopen).
    #[test]
    fn the_file_is_saved_open_where_the_last_change_was() {
        let dir = std::env::temp_dir().join(format!("starsheets-live-{}", crate::store::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("home.insertSheet", json!({})).unwrap();
        s.execute("sheet.activate", json!({ "sheet": 1 })).unwrap();
        let bytes = gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap();
        std::fs::write(dir.join("t.xlsx"), bytes).unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let file = store.synced_index().unwrap().keys().next().unwrap().clone();
        let app = Arc::new(App {
            store,
            base: dir.clone(),
            lock: &crate::store::LOCK,
            location: String::new(),
            auth: false,
            site: None,
            rooms: Rooms::default(),
            imports: Default::default(),
            oidc: None,
        });
        let opened = |dir: &std::path::Path| {
            let bytes = std::fs::read(dir.join("t.xlsx")).unwrap();
            gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap().0.active_sheet()
        };
        assert_eq!(opened(&dir), 1);
        let mut a = join(&app, &file, "a");
        let sel = gridcraft_engine::selection::Selection::default();
        app.rooms.send(&app, &file, RoomMsg::From { client: "a".into(), msg: ToServer::Presence { sheet: 0, sel } });
        a.session.execute("sheet.activate", json!({ "sheet": 0 })).unwrap();
        a.session.sync_log = Some(Vec::new());
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": "on Sheet1"}));
        take_applied(&mut a);
        app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
        wait_until(|| opened(&dir) == 0);
        assert_eq!(opened(&dir), 0, "saved open on Sheet1, where the change was");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// IMPORTRANGE values outlive the room (E2): saved in StarSheets' section of the .xlsx, they
    /// are back when the file is opened again (a fresh server here, so a new room reads the
    /// disk), dependents included, without anything being fetched again.
    #[test]
    fn imports_are_back_when_the_file_is_opened_again() {
        use gridcraft_engine::core::{CellRef, Value};
        let dir = std::env::temp_dir().join(format!("starsheets-live-{}", crate::store::random_hex(6)));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "t.xlsx").unwrap()).unwrap();
        std::fs::write(dir.join("src.csv"), "pay\n4100\n").unwrap();
        let store = || Store { root: dir.clone(), keep: 3, spaces: false };
        let index = store().synced_index().unwrap();
        let find = |name: &str| index.iter().find(|(_, p)| p.ends_with(name)).map(|(id, _)| id.clone()).unwrap();
        let (file, source) = (find("t.xlsx"), find("src.csv"));
        let server = || {
            Arc::new(App {
                store: store(),
                base: dir.clone(),
                lock: &crate::store::LOCK,
                location: String::new(),
                auth: false,
                site: None,
                rooms: Rooms::default(),
                imports: Default::default(),
                oidc: None,
            })
        };
        let at = |t: &Tab, cell: &str| t.session.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
        let app = server();
        // Allowed for this pair of files (H2): without it the import stays needsAccess.
        crate::imports::set_allowed(&app.imports, &app.store, &file, &source, "a").unwrap();
        let mut a = join(&app, &file, "a");
        a.session.sync_log = Some(Vec::new());
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "A1", "input": format!("=IMPORTRANGE(\"{source}\",\"A1:A2\")")}));
        edit(&app, &file, &mut a, "cell.set", json!({"cell": "B1", "input": "=A2+1"}));
        // Both edits are acknowledged and the import has arrived. The import is read on its own thread,
        // so it can land before or after the second edit: counting a fixed three messages sometimes
        // stopped before it had, so keep taking until the tab holds the value.
        let mut mine = 0;
        while mine < 2 || at(&a, "A2") != Value::number(4100.0) {
            mine += usize::from(take_applied(&mut a).0 == "a");
        }
        // Not asserted on this tab's B1: when the import wins the race against the second edit, the
        // test tab (which, unlike the web app, never recalculates) can hold a stale B1. What matters
        // is what the server saved, checked after reopening below.
        app.rooms.send(&app, &file, RoomMsg::Leave { client: "a".into() });
        let saved = || {
            let bytes = std::fs::read(dir.join("t.xlsx")).unwrap();
            gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap().0.host_data.unwrap_or_default().contains("imports")
        };
        wait_until(saved);
        let again = server();
        let mut b = join(&again, &file, "b");
        // The test tab skips the spills a real tab takes from Welcome: recalculating its copy
        // shows what the new room's workbook (imports included) gives.
        let w = (*b.session.active().unwrap().wb).clone();
        sync::set_workbook_recalc(&mut b.session, w);
        assert_eq!(at(&b, "A2"), Value::number(4100.0), "the import is back");
        assert_eq!(at(&b, "B1"), Value::number(4101.0), "and so are its dependents");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// IMPORTRANGE: the server reads the other file for the person who wrote the formula, and
    /// only if that person may read it. Bob edits the destination but can't open the source: his
    /// formula gets an error and none of the data; the owner's formula gets the values, and
    /// every tab holds the same workbook afterwards. The source file is left as it was.
    #[test]
    fn importrange_reads_the_source_only_once_someone_who_may_read_it_allows_it() {
        use crate::sharing::{Item, Role, Share};
        use gridcraft_engine::core::{CellError, CellRef, Value};
        let (app, dest, dir) = app_with(true);
        std::fs::write(dir.join("secret.csv"), "pay,rise\n4100,7\n").unwrap();
        let index = app.store.synced_index().unwrap();
        let source = index.keys().find(|id| **id != dest).expect("two files").clone();
        let source_bytes = std::fs::read(dir.join("secret.csv")).unwrap();
        let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
        let bob = crate::auth::add(&app.store, "bob", "Bob", "a long password").unwrap();
        crate::sharing::set(
            &app.store,
            Item::File(&dest),
            &Share { people: vec![("bob".to_string(), Role::Edit)], link: Role::None, ..Default::default() },
        )
        .unwrap();
        assert_eq!(crate::sharing::file_role(&app.store, true, Some(&bob), &source), Role::None, "bob can't open the source");
        assert!(crate::sharing::file_role(&app.store, true, Some(&boss), &source) >= Role::View);

        let mut a = join_as(&app, &dest, "c1", "tab-a", Some(boss), true);
        let mut b = join_as(&app, &dest, "c2", "tab-b", Some(bob), true);
        let at = |t: &Tab, cell: &str| t.session.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
        let state = |t: &mut Tab, range: &str| {
            let list = t.session.execute("imports.list", json!({})).unwrap();
            let found = list["imports"].as_array().unwrap().iter().find(|i| i["range"] == range).cloned().unwrap_or_default();
            (found["state"].as_str().unwrap_or_default().to_string(), found["error"].as_str().unwrap_or_default().to_string())
        };
        // Both tabs take the typed formula, then the server's change with what it read.
        let both = |a: &mut Tab, b: &mut Tab| {
            for _ in 0..2 {
                take_applied(a);
                take_applied(b);
            }
        };

        // Bob writes the formula, with the file's link: nobody allowed it, so an error and no
        // value from the source.
        let link = format!("https://sheets.example/?file={source}");
        edit(&app, &dest, &mut b, "cell.set", json!({"cell": "D1", "input": format!("=IMPORTRANGE(\"{link}\",\"A1:A2\")")}));
        both(&mut a, &mut b);
        for t in [&mut a, &mut b] {
            assert_eq!(state(t, "A1:A2"), ("error".to_string(), "needsAccess".to_string()), "{}", t.name);
            assert_eq!(at(t, "D1"), Value::Error(CellError::Ref));
            assert_eq!(at(t, "D2"), Value::Empty, "nothing of the source reached {}", t.name);
        }

        // A file that doesn't exist answers the same, so the error never says a file is there.
        edit(&app, &dest, &mut b, "cell.set", json!({"cell": "D4", "input": "=IMPORTRANGE(\"nosuchfile\",\"A1:A2\")"}));
        both(&mut a, &mut b);
        let missing = b.session.execute("imports.list", json!({})).unwrap();
        let errors: Vec<&str> = missing["imports"].as_array().unwrap().iter().map(|i| i["error"].as_str().unwrap_or_default()).collect();
        assert_eq!(errors, ["needsAccess", "needsAccess"]);

        // Only someone who can view the source may allow it, and never the file itself; Bob's
        // refusal reads the same as for a file that isn't there.
        let (boss_u, bob_u) = {
            let all = crate::auth::users(&app.store);
            let find = |n: &str| all.iter().find(|u| u.username == n).unwrap().clone();
            (find("boss"), find("bob"))
        };
        assert_eq!(crate::imports::may_allow(&app.store, &bob_u, &dest, &link), None);
        assert_eq!(crate::imports::may_allow(&app.store, &bob_u, &dest, "nosuchfile"), None);
        assert_eq!(crate::imports::may_allow(&app.store, &boss_u, &dest, &dest), None);
        assert_eq!(crate::imports::may_allow(&app.store, &boss_u, &dest, &link).as_deref(), Some(source.as_str()));

        // The owner writes one: still nothing until someone allows the pair of files.
        edit(&app, &dest, &mut a, "cell.set", json!({"cell": "F1", "input": format!("=IMPORTRANGE(\"{source}\",\"A1:B2\")")}));
        both(&mut a, &mut b);
        assert_eq!(state(&mut b, "A1:B2"), ("error".to_string(), "needsAccess".to_string()));
        assert_eq!(at(&b, "F2"), Value::Empty);

        // The owner allows it (as POST /api/files/<dest>/imports does): every import from that
        // source arrives in every tab as one change, Bob's formula included (allowed per pair of
        // files, as in Google).
        crate::imports::set_allowed(&app.imports, &app.store, &dest, &source, "boss").unwrap();
        assert_eq!(crate::imports::allowed_by(&app.store, &dest, &source).as_deref(), Some("boss"));
        app.rooms.refresh_imports(&dest, &source);
        take_applied(&mut a);
        take_applied(&mut b);
        for t in [&mut a, &mut b] {
            assert_eq!(state(t, "A1:B2").0, "ready", "{}", t.name);
            assert_eq!(at(t, "F1"), Value::text("pay"));
            assert_eq!(at(t, "F2"), Value::number(4100.0));
            assert_eq!(at(t, "G2"), Value::number(7.0));
            assert_eq!(state(t, "A1:A2").0, "ready");
            assert_eq!(at(t, "D2"), Value::number(4100.0));
        }
        assert_eq!(print(&a), print(&b), "both tabs hold the same workbook, imports included");

        // Bob edits something else: nothing is fetched (no further change comes from the server).
        edit(&app, &dest, &mut b, "cell.set", json!({"cell": "A9", "input": "hello"}));
        take_applied(&mut a);
        take_applied(&mut b);
        std::thread::sleep(Duration::from_millis(300));
        assert!(a.rx.try_recv().is_err() && b.rx.try_recv().is_err());

        // The formula naming its own file is a circular import.
        edit(&app, &dest, &mut a, "cell.set", json!({"cell": "J1", "input": format!("=IMPORTRANGE(\"{dest}\",\"A1\")")}));
        both(&mut a, &mut b);
        assert_eq!(state(&mut b, "A1"), ("error".to_string(), "circular".to_string()));

        // Deleting a formula forgets its import (one more change by the server).
        edit(&app, &dest, &mut a, "cell.set", json!({"cell": "J1", "input": ""}));
        both(&mut a, &mut b);
        assert_eq!(b.session.active().unwrap().wb.imports.len(), 3);
        assert_eq!(print(&a), print(&b));

        // The one who allowed can't read the source any more (here: Bob's name on the record):
        // the next read turns the cells to #REF! until someone who can read it allows again.
        crate::imports::set_allowed(&app.imports, &app.store, &dest, &source, "bob").unwrap();
        app.rooms.refresh_imports(&dest, &source);
        take_applied(&mut a);
        take_applied(&mut b);
        for t in [&mut a, &mut b] {
            assert_eq!(state(t, "A1:B2"), ("error".to_string(), "needsAccess".to_string()), "{}", t.name);
            assert_eq!(at(t, "G2"), Value::Empty);
        }
        assert_eq!(print(&a), print(&b));

        assert_eq!(std::fs::read(dir.join("secret.csv")).unwrap(), source_bytes, "the source is unchanged");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Card #73: an edit in the source reaches the files importing it within seconds, once per
    /// burst of typing, and only when it touches the imported range.
    #[test]
    fn a_source_edit_reaches_the_files_importing_it() {
        use gridcraft_engine::core::{CellRef, Value};
        use std::sync::atomic::Ordering::Relaxed;
        let (app, dest, dir) = app_with(true);
        std::fs::write(dir.join("src.csv"), "1,2\n3,4\n").unwrap();
        let source = app.store.synced_index().unwrap().keys().find(|id| **id != dest).expect("two files").clone();
        let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
        crate::imports::set_allowed(&app.imports, &app.store, &dest, &source, "boss").unwrap();
        let mut s = join_as(&app, &source, "c1", "tab-s", Some(boss.clone()), true);
        let mut d = join_as(&app, &dest, "c2", "tab-d", Some(boss), true);
        let at = |t: &Tab, cell: &str| t.session.active().unwrap().wb.sheets[0].value(CellRef::parse(cell).unwrap());
        let reads = || app.rooms.import_reads.load(Relaxed);

        edit(&app, &dest, &mut d, "cell.set", json!({"cell": "D1", "input": format!("=IMPORTRANGE(\"{source}\",\"A1:B2\")")}));
        take_applied(&mut d);
        take_applied(&mut d);
        assert_eq!(at(&d, "D1"), Value::number(1.0));
        let n = reads();

        // An edit inside the range: one read, and the new value reaches the importing tab.
        edit(&app, &source, &mut s, "cell.set", json!({"cell": "A1", "input": "7"}));
        take_applied(&mut s);
        assert!(applied_until(&mut d, 15, |t| at(t, "D1") == Value::number(7.0)), "the new value reaches the importing tab");
        assert_eq!(reads(), n + 1);

        // An edit outside the range: no read, nothing sent.
        edit(&app, &source, &mut s, "cell.set", json!({"cell": "C9", "input": "far away"}));
        take_applied(&mut s);
        // Card 185: wait until the rooms are quiet (no read under way, no message held back),
        // not a fixed 2.5 s a busy machine can outrun.
        assert!(settled(&app), "the rooms go quiet");
        assert_eq!(reads(), n + 1, "an edit outside the range reads nothing");
        // Nothing but "saved" notices reached the importing tab.
        while let Ok(m) = d.rx.try_recv() {
            let m: ToClient = serde_json::from_str(&m).unwrap();
            assert!(matches!(m, ToClient::Saved { .. } | ToClient::People { .. } | ToClient::Presence { .. }), "unexpected {m:?}");
        }

        // Twenty quick edits: one read, with the last value. (A machine so busy that the edits
        // take longer than ANNOUNCE_MAX legitimately reads in between: then only "few".)
        let burst = Instant::now();
        for i in 0..20 {
            edit(&app, &source, &mut s, "cell.set", json!({"cell": "B2", "input": i.to_string()}));
            take_applied(&mut s);
        }
        let quick = burst.elapsed() < ANNOUNCE_MAX - ANNOUNCE_QUIET;
        assert!(applied_until(&mut d, 15, |t| at(t, "E2") == Value::number(19.0)), "the last value arrives");
        assert!(settled(&app), "the rooms go quiet after the burst");
        if quick {
            assert_eq!(reads(), n + 2, "a burst of typing is read once");
        } else {
            assert!(reads() <= n + 4, "a slow burst of typing is read a few times: {}", reads() - n);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Card #73 PR 5: makes `names`.xlsx in the test server, each with 1 in A1; their file ids.
    fn xlsx_files(app: &Shared, dir: &std::path::Path, names: &[&str]) -> Vec<String> {
        for n in names {
            let mut s = Session::new();
            s.execute("file.new", json!({})).unwrap();
            s.execute("cell.set", json!({"cell": "A1", "input": "1"})).unwrap();
            let bytes = gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "x.xlsx").unwrap();
            std::fs::write(dir.join(format!("{n}.xlsx")), bytes).unwrap();
        }
        let index = app.store.synced_index().unwrap();
        names
            .iter()
            .map(|n| {
                let f = format!("{n}.xlsx");
                index.iter().find(|(_, p)| p.ends_with(f.as_str())).map(|(id, _)| id.clone()).unwrap()
            })
            .collect()
    }

    fn is_open(app: &Shared, file: &str) -> bool {
        app.rooms.map.lock().unwrap().contains_key(file)
    }

    /// A cell of the first sheet as `file`'s room holds it now (Empty when it isn't open).
    fn live_at(app: &Shared, file: &str, cell: &str) -> gridcraft_engine::core::Value {
        use gridcraft_engine::core::{CellRef, Value};
        app.rooms.live_workbook(file).map(|wb| wb.sheets[0].value(CellRef::parse(cell).unwrap())).unwrap_or(Value::Empty)
    }

    /// Why the import of `range` in `file`'s room shows #REF! ("" when it doesn't).
    fn import_error(app: &Shared, file: &str, range: &str) -> String {
        let Some(wb) = app.rooms.live_workbook(file) else { return String::new() };
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        sync::set_workbook(&mut s, (*wb).clone());
        let list = s.execute("imports.list", json!({})).unwrap();
        let found = list["imports"].as_array().unwrap().iter().find(|i| i["range"] == range).cloned().unwrap_or_default();
        found["error"].as_str().unwrap_or_default().to_string()
    }

    /// Polls until the condition holds; whether it did. Waits at least 60 s (card 185: `secs` is
    /// how long it usually takes at most, but a busy build machine can take far longer, and the
    /// cap should only ever matter on a real hang).
    fn wait_secs(secs: u64, mut cond: impl FnMut() -> bool) -> bool {
        let end = std::time::Instant::now() + Duration::from_secs(secs.max(60));
        while !cond() && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        cond()
    }

    fn formula(source: &str, range: &str) -> serde_json::Value {
        json!({"cell": "C1", "input": format!("=IMPORTRANGE(\"{source}\",\"{range}\")")})
    }

    fn announced(app: &Shared) -> usize {
        app.rooms.announcements.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Waits (at most 120 s: only a real hang hits it) until the files have settled: no IMPORTRANGE
    /// read under way and no announcement for longer than a room may hold one back
    /// (ANNOUNCE_MAX, plus a second for the room to act). Card 185: judged from what the rooms
    /// are doing, not from a fixed sample of the clock, so a busy machine only makes it slower.
    /// Whether it settled.
    fn settled(app: &Shared) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let busy = || app.rooms.import_reads.load(Relaxed) != app.rooms.import_reads_done.load(Relaxed);
        let window = ANNOUNCE_MAX + Duration::from_secs(1);
        let end = Instant::now() + Duration::from_secs(120);
        let (mut last, mut since) = (announced(app), Instant::now());
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
            let now = announced(app);
            if now != last || busy() {
                (last, since) = (now, Instant::now());
            } else if since.elapsed() >= window {
                return true;
            }
        }
        false
    }

    /// Waits until no announcement has been made for `quiet_ms` (at most 60 s): a fixed sleep is
    /// too short on a busy machine, when each hop takes longer than its usual second or so.
    fn wait_quiet(app: &Shared, quiet_ms: u64) {
        let end = Instant::now() + Duration::from_secs(60);
        let (mut last, mut since) = (announced(app), Instant::now());
        while Instant::now() < end && since.elapsed() < Duration::from_millis(quiet_ms) {
            std::thread::sleep(Duration::from_millis(50));
            let now = announced(app);
            if now != last {
                (last, since) = (now, Instant::now());
            }
        }
    }

    /// Card #73: A <- B <- C with B closed and C open: an edit in A wakes B without tabs, B
    /// passes the change on, C shows it, and B closes again. D imports from A too but nobody
    /// imports from D: it stays closed.
    #[test]
    fn a_change_passes_through_a_closed_file_in_the_middle() {
        use gridcraft_engine::core::Value;
        let (app, _, dir) = app_with(true);
        let ids = xlsx_files(&app, &dir, &["ca", "cb", "cc", "cd"]);
        let (a, b, c, d) = (&ids[0], &ids[1], &ids[2], &ids[3]);
        let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
        for (dest, source) in [(b, a), (c, b), (d, a)] {
            crate::imports::set_allowed(&app.imports, &app.store, dest, source, "boss").unwrap();
        }
        let me = |file: &str, name: &str| join_as(&app, file, name, &format!("tab-{name}"), Some(boss.clone()), true);
        for (file, name) in [(b, "tb"), (d, "td")] {
            let mut t = me(file, name);
            edit(&app, file, &mut t, "cell.set", formula(a, "A1"));
            assert!(wait_secs(10, || live_at(&app, file, "C1") == Value::number(1.0)), "{name} reads A");
            app.rooms.send(&app, file, RoomMsg::Leave { client: name.into() });
        }
        assert!(wait_secs(40, || !is_open(&app, b) && !is_open(&app, d)), "B and D close");
        let mut ta = me(a, "ta");
        let mut tc = me(c, "tc");
        edit(&app, c, &mut tc, "cell.set", formula(b, "C1"));
        assert!(wait_secs(10, || live_at(&app, c, "C1") == Value::number(1.0)), "C reads B's imported value from disk");
        assert!(!is_open(&app, b));

        edit(&app, a, &mut ta, "cell.set", json!({"cell": "A1", "input": "42"}));
        assert!(wait_secs(20, || live_at(&app, c, "C1") == Value::number(42.0)), "the edit in A reaches C through the closed B");
        assert!(!is_open(&app, d), "D (nobody downstream) was not woken");
        assert!(wait_secs(40, || !is_open(&app, b)), "the woken B closes again");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Card #73: A imports from B and B from A, over the same cells: both imports stop and show
    /// circular, and the messages between the two rooms end (counted).
    #[test]
    fn a_loop_of_imports_stops_and_shows_circular() {
        let (app, _, dir) = app_with(true);
        let ids = xlsx_files(&app, &dir, &["la", "lb"]);
        let (a, b) = (&ids[0], &ids[1]);
        let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
        crate::imports::set_allowed(&app.imports, &app.store, a, b, "boss").unwrap();
        crate::imports::set_allowed(&app.imports, &app.store, b, a, "boss").unwrap();
        let mut ta = join_as(&app, a, "ta", "tab-a", Some(boss.clone()), true);
        let mut tb = join_as(&app, b, "tb", "tab-b", Some(boss), true);
        // B!C1:E1 = A!A1:C1, and A!C1:E1 = B!C1:E1: A!E1 = B!E1 = A!C1, A's own import comes
        // back to itself. (Was A!C1 = B!C1 = A!A1: no loop of cells, and it showed circular only
        // when B's own first announcement happened to reach A while A's edit was waiting to go
        // out; GitHub CI hit the other order.)
        edit(&app, b, &mut tb, "cell.set", formula(a, "A1:C1"));
        assert!(wait_secs(10, || live_at(&app, b, "C1") == gridcraft_engine::core::Value::number(1.0)));
        edit(&app, a, &mut ta, "cell.set", formula(b, "C1:E1"));
        // The loop is read from the formulas, whatever order the rooms ran in.
        assert!(crate::imports::loops_back(&app, a, b, "C1:E1"), "A's import is a loop");
        assert!(crate::imports::loops_back(&app, b, a, "A1:C1"), "B's import is a loop");
        assert!(wait_secs(20, || import_error(&app, a, "C1:E1") == "circular"), "A's import shows circular");
        assert!(wait_secs(20, || import_error(&app, b, "A1:C1") == "circular"), "B's import shows circular");
        // Quiet first: on a busy machine a newer read can still be under way and briefly replace
        // circular before the next mark (FW16 under load, card 185); only a stale read is tested.
        assert!(settled(&app), "the messages end");
        assert_eq!(import_error(&app, a, "C1:E1"), "circular", "still circular once quiet");
        // A read of A's import that started before the mark and finishes after it (a busy
        // machine) is out of date: it must not overwrite circular.
        app.rooms.deliver_imports(a, vec![(b.to_string(), "C1:E1".to_string(), Ok(json!([[1.0, null, 1.0]])))], 0, Vec::new());
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(import_error(&app, a, "C1:E1"), "circular", "a late, older read leaves circular");
        let n = announced(&app);
        assert!(n <= 8, "a handful of messages, not endless: {n}");

        // A new edit in the loop: again a few messages, then quiet; still circular.
        edit(&app, a, &mut ta, "cell.set", json!({"cell": "A1", "input": "5"}));
        assert!(settled(&app), "the messages end after an edit too");
        let more = announced(&app) - n;
        assert!(more <= 4, "an edit in a loop sends a few messages: {more}");
        assert_eq!(import_error(&app, a, "C1:E1"), "circular");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Card #73: A and B import from each other, but not each other's imported cells
    /// (B!C1 = A!A1, A!C1 = B!C1, A!A1 is a plain value): not a loop, both show the value.
    #[test]
    fn importing_each_others_other_cells_is_not_a_loop() {
        let (app, _, dir) = app_with(true);
        let ids = xlsx_files(&app, &dir, &["na", "nb"]);
        let (a, b) = (&ids[0], &ids[1]);
        let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
        crate::imports::set_allowed(&app.imports, &app.store, a, b, "boss").unwrap();
        crate::imports::set_allowed(&app.imports, &app.store, b, a, "boss").unwrap();
        let mut ta = join_as(&app, a, "ta", "tab-a", Some(boss.clone()), true);
        let mut tb = join_as(&app, b, "tb", "tab-b", Some(boss), true);
        edit(&app, b, &mut tb, "cell.set", formula(a, "A1"));
        assert!(wait_secs(10, || live_at(&app, b, "C1") == gridcraft_engine::core::Value::number(1.0)));
        edit(&app, a, &mut ta, "cell.set", formula(b, "C1"));
        assert!(wait_secs(10, || live_at(&app, a, "C1") == gridcraft_engine::core::Value::number(1.0)), "A shows B's value");
        assert!(!crate::imports::loops_back(&app, a, b, "C1"));
        assert!(!crate::imports::loops_back(&app, b, a, "A1"));
        assert_eq!(import_error(&app, a, "C1"), "");
        assert_eq!(import_error(&app, b, "A1"), "");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Card #73: a chain of 12 files, each importing from the one before: an edit in the first
    /// passes through 10 files (MAX_HOPS) and stops; 9 messages.
    #[test]
    fn a_chain_of_twelve_stops_after_ten() {
        use gridcraft_engine::core::Value;
        let (app, _, dir) = app_with(true);
        let names: Vec<String> = (0..12).map(|i| format!("k{i:02}")).collect();
        let ids = xlsx_files(&app, &dir, &names.iter().map(String::as_str).collect::<Vec<_>>());
        let boss = crate::auth::add(&app.store, "boss", "Boss", "a long password").unwrap();
        let mut tabs: Vec<Tab> = ids.iter().zip(&names).map(|(id, n)| join_as(&app, id, n, &format!("tab-{n}"), Some(boss.clone()), true)).collect();
        for i in 1..12 {
            crate::imports::set_allowed(&app.imports, &app.store, &ids[i], &ids[i - 1], "boss").unwrap();
            let range = if i == 1 { "A1" } else { "C1" };
            edit(&app, &ids[i], &mut tabs[i], "cell.set", formula(&ids[i - 1], range));
            assert!(wait_secs(10, || live_at(&app, &ids[i], "C1") == Value::number(1.0)), "{} reads", names[i]);
        }
        wait_quiet(&app, 4000);
        let n = announced(&app);

        edit(&app, &ids[0], &mut tabs[0], "cell.set", json!({"cell": "A1", "input": "42"}));
        assert!(wait_secs(60, || live_at(&app, &ids[9], "C1") == Value::number(42.0)), "the 10th file shows the edit");
        wait_quiet(&app, 5000);
        assert_eq!(live_at(&app, &ids[10], "C1"), Value::number(1.0), "the 11th does not");
        assert_eq!(live_at(&app, &ids[11], "C1"), Value::number(1.0));
        assert_eq!(announced(&app) - n, 9, "one message per hop, none past the limit");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Card 177 follow-up: a file moved by hand while the walk can only read part of the
    /// store (one folder fails). `recheck_place` gives `Unreadable`, drops no id (the moved
    /// file's old id, nor those in the unreadable folder), and a save for the old id lands
    /// nowhere: no second copy at the old path, the moved file untouched, the id kept.
    fn hand_moved_with_a_partial_walk() -> (Shared, String, String, String, std::path::PathBuf) {
        let (app, _, dir) = app();
        for d in ["Old", "New", "Other"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("Old/m.csv"), "a,b\n1,2\n").unwrap();
        std::fs::write(dir.join("Other/o.csv"), "o\n").unwrap();
        // Old keeps another file, so the moved file is not "under an empty folder" (the hold).
        std::fs::write(dir.join("Old/keep.csv"), "k\n").unwrap();
        let ix = app.store.synced_index().unwrap();
        let id_at = |p: &str| ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone()).unwrap();
        let (m, o) = (id_at("Old/m.csv"), id_at("Other/o.csv"));
        std::fs::rename(dir.join("Old/m.csv"), dir.join("New/m.csv")).unwrap();
        crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().push("Other".into()));
        (app, m, o, "New/m.csv".into(), dir)
    }

    #[test]
    fn a_partial_walk_in_a_recheck_is_unreadable_and_drops_no_id() {
        let (app, m, o, _, dir) = hand_moved_with_a_partial_walk();
        let place = recheck_place(&app, &m);
        crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
        assert!(matches!(&place, Place::Unreadable(Some(p)) if p == "Old/m.csv"), "unreadable at the last indexed place");
        let ix = app.store.load_index();
        assert_eq!(ix.get(&m).map(String::as_str), Some("Old/m.csv"), "the moved file's old id is kept");
        assert_eq!(ix.get(&o).map(String::as_str), Some("Other/o.csv"), "ids in the unreadable folder are kept");
        // Folder back: a complete look now ends the old id (a hand move gives a new one).
        let place = recheck_place(&app, &m);
        assert!(matches!(place, Place::At(None)), "a complete walk: the old id names nothing");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_save_while_the_hand_moved_file_is_unreadable_lands_nowhere() {
        let (app, m, o, moved, dir) = hand_moved_with_a_partial_walk();
        let wb = Workbook::default();
        let r = save_file(&app, &m, &wb, None, None, None);
        crate::store::tests::READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
        assert!(matches!(r, Err(SaveError::Failed(_))), "the save is refused, not written somewhere");
        assert!(!dir.join("Old/m.csv").exists(), "no second copy at the old path");
        assert_eq!(std::fs::read_to_string(dir.join(&moved)).unwrap(), "a,b\n1,2\n", "the moved file is untouched");
        let ix = app.store.load_index();
        assert_eq!(ix.get(&m).map(String::as_str), Some("Old/m.csv"), "the id is not lost");
        assert_eq!(ix.get(&o).map(String::as_str), Some("Other/o.csv"), "no other id dropped");
        let copies = ix.values().filter(|p| p.ends_with("m.csv") && **p != "Old/m.csv").count();
        assert!(copies <= 1, "at most the one new id for the moved file: {ix:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
