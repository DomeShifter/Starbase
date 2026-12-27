//! Card 419: stopping the server without losing typing. A room saves a moment after things go
//! quiet, so at a stop (every release does one) its newest changes may be only in memory. On the
//! stop signal: no room takes a change any more, every room with unsaved changes saves, everyone
//! is sent what was still on its way to them, and only then does the process end.
//!
//! A change a room did not take gets no answer: its tab keeps it and sends it again after
//! reconnecting. So each tab must have got the answers to the changes that WERE taken before its
//! connection ends ([`goodbye`]), or it would send those again too.

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use starsheets_sync::{ALL_ANSWERED, ToClient};

use super::{Room, RoomMsg, Rooms};
use crate::Shared;

/// Docker ends the program 10 s after asking it to stop. The rooms have this long to save ...
const SAVE_LIMIT: Duration = Duration::from_secs(6);
/// ... the requests under way (a document being saved, an upload) this long to finish ...
#[cfg(not(test))]
const REQUEST_LIMIT: Duration = Duration::from_secs(7);
#[cfg(test)]
const REQUEST_LIMIT: Duration = Duration::from_millis(300);
/// ... and the tabs this long, after the saving, to take in their last messages (a slow line needs
/// it: a tab that misses an answer sends that change again) ...
const GOODBYE: Duration = Duration::from_secs(3);
/// ... but saving and goodbyes together no longer than this.
const ALL_LIMIT: Duration = Duration::from_millis(7500);
/// Spreadsheets written at the same time (each needs memory for its file).
const AT_ONCE: usize = 4;

/// How a room ended.
enum End {
    /// Nothing was unsaved.
    Clean,
    Saved,
    /// The file couldn't be written; the changes are in a copy next to it (or where it was last seen).
    Copied,
    Lost,
}

/// What [`Rooms::stop`] did.
#[derive(Debug, Default, PartialEq)]
pub struct Stopped {
    pub clean: usize,
    pub saved: usize,
    pub copied: usize,
    /// Neither the file nor a copy could be written.
    pub lost: usize,
    /// Not finished when the time was up.
    pub late: usize,
}

/// The stop as the rooms see it (part of [`Rooms`]).
#[derive(Default)]
pub struct Ending {
    /// Set once, when the server stops: where rooms report, and until when they may save.
    begun: OnceLock<(Sender<(String, End)>, Instant)>,
    saving: Mutex<usize>,
    turn: Condvar,
    sockets: AtomicUsize,
}

/// One of the [`AT_ONCE`] places to save in.
struct Turn<'a>(&'a Ending);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self.0.saving.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        self.0.turn.notify_one();
    }
}

/// An open live connection, counted while it lives.
pub struct Socket<'a>(&'a Ending);

impl Drop for Socket<'_> {
    fn drop(&mut self) {
        self.0.sockets.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Ending {
    /// Whether the server is stopping: rooms take nothing more.
    pub fn begun(&self) -> bool {
        self.begun.get().is_some()
    }

    pub fn socket(&self) -> Socket<'_> {
        self.sockets.fetch_add(1, Ordering::SeqCst);
        Socket(self)
    }

    fn wait_turn(&self, until: Instant) -> Turn<'_> {
        let mut n = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        while *n >= AT_ONCE {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            n = self.turn.wait_timeout(n, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        *n += 1;
        Turn(self)
    }
}

impl Rooms {
    /// Ends every room, each saving what it has unsaved; returns when all have, or after `limit`.
    /// From the first line on no change is taken and no room opens.
    pub fn stop(&self, app: &Shared, limit: Duration) -> Stopped {
        let started = Instant::now();
        let mut s = Stopped::default();
        let (tx, rx) = channel();
        if self.ending.begun.set((tx, started + limit)).is_err() {
            return s; // stopped already
        }
        let mut waiting: HashSet<String> = {
            let map = self.map.lock().unwrap_or_else(|e| e.into_inner());
            map.iter().filter(|(_, room)| room.send(RoomMsg::Stop).is_ok()).map(|(file, _)| file.clone()).collect()
        };
        while !waiting.is_empty() {
            let Ok((file, end)) = rx.recv_timeout((started + limit).saturating_duration_since(Instant::now())) else { break };
            waiting.remove(&file);
            match end {
                End::Clean => s.clean += 1,
                End::Saved => s.saved += 1,
                End::Copied => s.copied += 1,
                End::Lost => s.lost += 1,
            }
        }
        s.late = waiting.len();
        // To Docker's log first: writing the storage folder's own log may be what hangs.
        for file in &waiting {
            eprintln!("STOPPING: spreadsheet {file} did not finish saving in {limit:?}; its last changes may be lost");
        }
        let Stopped { clean, saved, copied, lost, late } = s;
        crate::log::note(
            &app.store,
            &format!(
                "stopping: {saved} open spreadsheet(s) saved, {copied} kept as a copy, {lost} NOT saved, {late} not finished, {clean} had nothing unsaved ({} ms)",
                started.elapsed().as_millis()
            ),
        );
        s
    }
}

impl Room {
    /// The server is stopping: saves what is unsaved and reports it. The caller then drops the
    /// room, which ends its tabs' connections once they have been sent everything.
    pub(super) fn finish(&mut self) {
        let app = self.app.clone();
        let Some((report, until)) = app.rooms.ending.begun.get() else { return };
        // Nothing that waited for a check of who has access goes out any more. What became of the
        // changes taken before it does.
        self.clients.values().for_each(|c| c.out.forget_waiting());
        let end = if self.dirty_since.is_none() && self.saving.is_none() {
            End::Clean
        } else {
            let _turn = app.rooms.ending.wait_turn(*until);
            self.last_save(*until)
        };
        let _ = report.send((self.file.clone(), end));
    }

    fn last_save(&mut self, until: Instant) -> End {
        // A save may be running (its changes may not be the newest), or have failed a moment
        // ago: up to two more tries, now.
        self.sheets_kept = false;
        for _ in 0..2 {
            if self.settled(until) {
                return self.saved_or_kept();
            }
            self.save_failed_at = None;
            self.copy_failed_at = None;
            self.save_if_due(true);
        }
        if self.settled(until) {
            return self.saved_or_kept();
        }
        // Still being written (a storage folder that hangs): a copy would hang too.
        let kept = if self.saving.is_some() {
            Err("the save did not finish".into())
        } else {
            self.wb().map_or(Err("no workbook".into()), |wb| self.keep_copy(&wb))
        };
        match kept {
            Ok(kept) => {
                // For the server's own log only: each page hears no more than `said_to` gives it.
                let from = self.path.as_ref().or(self.last_place.as_ref()).cloned().unwrap_or_default();
                let to = crate::store::join(&kept.folder, &kept.name);
                crate::log::note(&self.app.store, &format!("stopping: the last changes to {from} are kept in {to}"));
                self.all_each(|c| ToClient::Message {
                    text: format!("The server restarted and this file couldn't be saved. The last changes are {}.", kept.said_to(c.user.as_ref())),
                });
                End::Copied
            }
            Err(why) => {
                eprintln!("STOPPING: the last changes to spreadsheet {} could NOT be saved: {}", self.file, why.detail);
                let text = "The server restarted and the last changes to this file couldn't be saved. Please check what you typed last.";
                self.all(&ToClient::Message { text: text.into() });
                End::Lost
            }
        }
    }

    /// Nothing is unsaved any more: it is in the file, or all its sheets are in a copy (card 667).
    fn saved_or_kept(&self) -> End {
        if self.sheets_kept { End::Copied } else { End::Saved }
    }

    /// Waits for a running save; whether everything is saved then.
    fn settled(&mut self, until: Instant) -> bool {
        while self.saving.is_some() && Instant::now() < until {
            self.save_finished();
            std::thread::sleep(Duration::from_millis(5));
        }
        self.dirty_since.is_none() && self.saving.is_none()
    }
}

/// Ends a live connection so that everything sent to the tab arrives: a Close frame, then what
/// the tab still sends is read and dropped (closing with unread data would reset the connection,
/// and the tab could miss the answers to its last changes). The code tells the tab that what is
/// still unanswered was not taken: only after everything the room sent.
pub async fn goodbye(socket: &mut WebSocket) {
    let _ = tokio::time::timeout(GOODBYE, async {
        let all = CloseFrame { code: ALL_ANSWERED, reason: "".into() };
        if socket.send(Message::Close(Some(all))).await.is_ok() {
            while let Some(Ok(_)) = socket.recv().await {}
        }
    })
    .await;
}

/// Until when the tabs are waited for: the stop began at `started`, the saving ended at `saved`.
fn goodbyes_end(started: Instant, saved: Instant) -> Instant {
    (saved + GOODBYE).min(started + ALL_LIMIT)
}

/// Runs the server until `signal`, then stops it: `halt` ends `serving` (no new connections; the
/// requests under way finish), and at the same time the rooms save. Everything here is limited,
/// so one request that never ends can't use up the time.
pub async fn serve_until(
    app: Shared,
    serving: impl Future<Output = std::io::Result<()>>,
    halt: tokio::sync::oneshot::Sender<()>,
    signal: impl Future<Output = ()>,
) -> Stopped {
    let mut serving = std::pin::pin!(serving);
    let running = tokio::select! {
        r = &mut serving => {
            if let Err(e) = r {
                eprintln!("server stopped: {e}");
            }
            false
        },
        () = signal => true,
    };
    let _ = halt.send(());
    let requests = async {
        if running && tokio::time::timeout(REQUEST_LIMIT, serving).await.is_err() {
            eprintln!("stopping: requests still running after {REQUEST_LIMIT:?} were cut off");
        }
    };
    let started = Instant::now();
    let rooms = async {
        let a = app.clone();
        let stop = crate::lockstat::spawn_blocking(move || a.rooms.stop(&a, SAVE_LIMIT));
        let done = tokio::time::timeout(SAVE_LIMIT + Duration::from_millis(500), stop).await.ok().and_then(Result::ok).unwrap_or_default();
        let end = goodbyes_end(started, Instant::now());
        while app.rooms.ending.sockets.load(Ordering::SeqCst) > 0 && Instant::now() < end {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        done
    };
    tokio::join!(requests, rooms).1
}

#[cfg(test)]
#[path = "live_stop_tests.rs"]
mod tests;
