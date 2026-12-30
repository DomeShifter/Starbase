//! Places for big request bodies (card 693). A body is kept in memory until its request is done, so
//! only so many MB of them are let in at once; the others wait before anything of them is read.
//!
//! Saves and uploads have places of their own: a save never waits for somebody else's upload.
//! Together they are at most 600 + 64 + 200 MB, however many people send.
use std::collections::HashMap;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use futures_util::StreamExt as _;
use tokio::sync::{OwnedMutexGuard, OwnedSemaphorePermit, Semaphore};

const MB: u64 = 1024 * 1024;
/// Of all saves together, in MB.
const SAVES_MB: usize = 600;
/// Of all uploads the pages send (8 MB at most each), in MB.
const UPLOADS_MB: usize = 64;
/// An upload bigger than this, or one that doesn't say how big it is, comes from a script or an old
/// page. One such at a time, in a place of its own: it can take all day and holds up only its like.
const WHOLE_MB: u64 = 16;
/// Upload requests at once, those that wait included. Each takes one of the server's 128 turns
/// (guard.rs) all that time, so they never get all of them.
const UPLOADS_AT_ONCE: usize = 64;
/// An upload that waited this long for a place is told to come again: a proxy in front often gives up
/// after a minute, and while nobody reads its body the server can't see that a sender has gone.
const PATIENCE: Duration = Duration::from_secs(45);
/// The most the page sends in one request, in MB.
const PIECE_MB: usize = 8;

/// How long an upload may take in all: as long as it goes on ([`paced`]), so only a bound at all.
pub(crate) const NO_ROOF: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// An upload that brings less than [`LEAST`] in each [`EVERY`] is ended.
pub(crate) const LEAST: u64 = 64 * 1024;
const EVERY: Duration = Duration::from_secs(60);

pub(crate) struct Places {
    saves: Arc<Semaphore>,
    uploads: Arc<Semaphore>,
    whole: Arc<Semaphore>,
    line: Arc<Semaphore>,
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// [`PATIENCE`]; a test has less.
    pub(crate) patience: Duration,
}

impl Default for Places {
    fn default() -> Self {
        let of = |n| Arc::new(Semaphore::new(n));
        Places {
            saves: of(SAVES_MB),
            uploads: of(UPLOADS_MB),
            whole: of(1),
            line: of(UPLOADS_AT_ONCE),
            turns: Mutex::default(),
            patience: PATIENCE,
        }
    }
}

/// A body's place, free again when this is dropped.
pub(crate) struct Place {
    _held: [Option<OwnedSemaphorePermit>; 2],
}

/// Whether this request brings a file from outside (a piece of one, or a small one whole). Every other
/// big body is a save.
pub(crate) fn is_upload(m: &str, p: &[String], q: &HashMap<String, String>) -> bool {
    match (m, p) {
        ("PUT", [files, uploads, _]) => files == "files" && uploads == "uploads",
        ("POST", [files]) => files == "files" && q.get("as_is").is_some_and(|v| v == "1"),
        _ => false,
    }
}

impl Places {
    /// Waits for a place for a body of `length` bytes (`None`: it doesn't say). `None`: too many
    /// uploads are under way, or this one waited too long; nothing of it was read.
    pub(crate) async fn take(&self, upload: bool, length: Option<u64>) -> Option<Place> {
        let turn = if upload { Some(self.line.clone().try_acquire_owned().ok()?) } else { None };
        let mb = length.unwrap_or(crate::MAX_BYTES).div_ceil(MB);
        // Small, or refused by its length before it is read.
        let free = length.is_some_and(|n| n <= MB || n > crate::MAX_BYTES);
        let (lane, mb) = match upload {
            _ if free => return Some(Place { _held: [turn, None] }),
            true if length.is_none() || mb > WHOLE_MB => (&self.whole, 1),
            true => (&self.uploads, mb as u32),
            false => (&self.saves, mb as u32),
        };
        let place = lane.clone().acquire_many_owned(mb);
        let place = if upload { tokio::time::timeout(self.patience, place).await.ok()? } else { place.await };
        Some(Place { _held: [turn, Some(place.ok()?)] })
    }

    /// Whether an upload the page sends now may have to wait. An upload without an answer says nothing
    /// about its file then: the page hears this with the list of unfinished uploads.
    pub(crate) fn full(&self) -> bool {
        self.uploads.available_permits() < PIECE_MB || self.line.available_permits() == 0
    }

    /// One request at a time about one person's unfinished uploads: a piece is written into its part
    /// file without the store lock, and a start, a look or a "give up" cuts or removes that file. Taken
    /// before the store lock, never while holding it.
    pub(crate) async fn turn(&self, who: &str) -> OwnedMutexGuard<()> {
        let one = self.turns.lock().unwrap_or_else(|e| e.into_inner()).entry(who.to_string()).or_default().clone();
        one.lock_owned().await
    }
}

/// An upload's body, ended when next to nothing comes in: a byte now and then is no silence.
pub(crate) fn paced(body: Body) -> Body {
    paced_by(body, LEAST, EVERY)
}

/// [`paced`] with at least `least` bytes in each `every` given.
pub(crate) fn paced_by(body: Body, least: u64, every: Duration) -> Body {
    let start = (body.into_data_stream(), Instant::now(), 0);
    Body::from_stream(futures_util::stream::unfold(start, move |(mut parts, mut since, mut got)| async move {
        let part: io::Result<Bytes> = match parts.next().await? {
            Ok(b) => {
                got += b.len() as u64;
                if since.elapsed() < every {
                    Ok(b)
                } else if got < least {
                    Err(io::Error::other("next to nothing comes in"))
                } else {
                    (since, got) = (Instant::now(), 0);
                    Ok(b)
                }
            }
            Err(e) => Err(io::Error::other(e)),
        };
        Some((part, (parts, since, got)))
    }))
}
