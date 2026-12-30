//! Card 332 S6a-2: the decisions sync thread. Each minute, under one file lock (taken before the
//! index lock, never the other way round; the index lock only briefly, never around NAS I/O):
//! - **Not moved yet** (`decisions_moved` unset): a readable decisions file's lines the index
//!   lacks (an index lost or put back from an older copy) are taken in and applied first (S6b-2),
//!   then the gated move. A file with unreadable lines is left untouched and Photos stays on the
//!   index. A refused or failed move waits for the next start.
//! - **Moved**: when the file was read (first round, or it changed under us: replaced, shrunk,
//!   written by someone else) its lines the index lacks are taken in and applied, and every index
//!   line is checked again, not only the unsent ones; then the index's lines the file lacks are
//!   appended by id and marked sent. Choices still waiting are tried each round, except those
//!   parked for a face that isn't there: those at each whole-file read, as their face comes, and
//!   once every [`PARKED_EVERY`] rounds (card 332 S7: never a rescan of every waiting key a minute). A missing file with a readable settings folder runs the gated move again (never a
//!   bare create).
//! - **Leftover settle** (S6b-1): after a whole-file read whose lines are all taken in and
//!   applied (each start, or the file changed), every choice the tables hold without its line gets
//!   one: an older build's changes (an un-name as a removal), or a choice left without a line
//!   before (its face away then). Never before the file's choices are in, never every minute.
//! - Taking in, applying and the leftover settle run in batches of [`BATCH`] under the index lock, let go between them.
//! - Any NAS or index error = outage: nothing written, tried again next minute, one log line.
//!
//! Readers pick the newest line per key by `(at, id)` ([`super::decisions::heads`]), never by its
//! place in the file: after a restore the index can append lines older than the file's own.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension};

use super::decisions::{Decisions, Line, Opened, Read, parse};
use super::decisions_apply::{BATCH, apply_batch, take_in};
use super::decisions_move::{FILE, Moved, Unit, settle_plan, settle_units};

/// One writer of the decisions file at a time (lock order: this, then the index lock).
static FILE_LOCK: Mutex<()> = Mutex::new(());
const EVERY: Duration = Duration::from_secs(60);
/// Choices parked for a face that isn't there (`decision_wait`) are applied as their face comes
/// (`faces::keep` / `add_new`) and at each whole-file read; a plain round tries them again only
/// once in this many rounds (an hour), not every minute (card 332 S7: 30k parked keys).
pub const PARKED_EVERY: u32 = 60;

/// What one round keeps for the next.
#[derive(Default)]
pub struct SyncState {
    file: Option<Decisions>,
    /// The move was tried in this process: a refused or failed one waits for the next start.
    tried: bool,
    /// That try found a new, empty data folder: no word about it.
    nothing_yet: bool,
    /// Plain rounds since parked choices were last tried.
    rounds: u32,
}

/// How a round ended.
#[derive(Debug)]
pub enum Synced {
    Moved(Moved),
    /// Photos stays on the index for now; the file is left as it is.
    Waits(String),
    /// Lines appended now; lines of the file taken into the index now.
    Sent {
        #[cfg_attr(not(test), expect(dead_code, reason = "tests count the lines each round sends; not logged each minute"))]
        sent: usize,
        #[cfg_attr(not(test), expect(dead_code, reason = "tests count the lines taken in; taking in logs its own line"))]
        foreign: usize,
        /// Lines the leftover settle wrote now (S6b-1; the settle logs its own line).
        #[cfg_attr(not(test), expect(dead_code, reason = "tests count the leftover lines; the settle logs its own line"))]
        settled: usize,
    },
    /// The NAS or the index couldn't be read or written: nothing written, tried again next round.
    Outage(String),
}

impl Synced {
    /// The log line for this result ("" = nothing to say).
    pub(super) fn say(&self) -> String {
        match self {
            // The move logs its own line; once in place, the lines go to the file from now on.
            Synced::Moved(Moved::Done(_)) => "decisions go to their own file from now on".into(),
            Synced::Moved(_) => String::new(),
            Synced::Waits(w) => w.clone(),
            // Taking lines in logs its own line.
            Synced::Sent { .. } => String::new(),
            Synced::Outage(e) => format!("the decisions file can't be reached, tried again each minute: {e}"),
        }
    }
}

/// The points a test can crash at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The unsent lines read, nothing appended.
    Read,
    /// Appended and synced, not yet marked sent.
    Appended,
    /// One batch of the file's lines taken in, the rest not yet.
    TakenIn,
    /// The leftover settle's lines written in its transaction, not yet committed.
    Settled,
}

#[cfg(test)]
thread_local! {
    /// `true` = crash at this step.
    pub static CRASH: std::cell::Cell<Option<Step>> = const { std::cell::Cell::new(None) };
}

/// A settings folder whose NAS writes hang (tests), until set back to `None`.
#[cfg(test)]
pub static NAS_BLOCK: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

/// A settings folder whose apply waits after each batch (tests; `.1` = a batch got there),
/// until set back to `None`.
#[cfg(test)]
pub static BATCH_HOLD: Mutex<Option<(std::path::PathBuf, bool)>> = Mutex::new(None);

/// The same for the gap between two leftover-settle batches (its own slot: a test holding one
/// never clears or takes another test's hold of the other).
#[cfg(test)]
pub static SETTLE_HOLD: Mutex<Option<(std::path::PathBuf, bool)>> = Mutex::new(None);

fn at(step: Step) -> Result<(), String> {
    #[cfg(test)]
    if CRASH.with(std::cell::Cell::get) == Some(step) {
        return Err(format!("crash at {step:?}"));
    }
    let _ = step;
    Ok(())
}

/// Waits while a test holds the NAS of `meta` (NAS I/O comes right after).
fn nas(meta: &Path) {
    #[cfg(test)]
    while NAS_BLOCK.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(meta) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = meta;
}

/// Between two apply batches, or two leftover-settle batches (`settle`; no lock held): a test can
/// hold the round here.
fn between(meta: &Path, settle: bool) {
    #[cfg(test)]
    loop {
        let hold = if settle { &SETTLE_HOLD } else { &BATCH_HOLD };
        match hold.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            Some((p, got)) if p == meta => *got = true,
            _ => break,
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = (meta, settle);
}

fn moved(c: &Connection) -> rusqlite::Result<Option<String>> {
    c.query_row("SELECT v FROM settings WHERE k = 'decisions_moved'", [], |r| r.get(0)).optional()
}

fn index_ids(c: &Connection) -> rusqlite::Result<HashSet<String>> {
    c.prepare("SELECT id FROM decision_line")?.query_map([], |r| r.get(0))?.collect()
}

/// The index's lines not yet in the file (`all`: every line).
fn unsent(c: &Connection, all: bool) -> rusqlite::Result<Vec<Line>> {
    let sql = if all { "SELECT line FROM decision_line ORDER BY rowid" } else { "SELECT line FROM decision_line WHERE in_file = 0 ORDER BY rowid" };
    let rows: Vec<String> = c.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(rows.iter().filter_map(|s| serde_json::from_str(s).ok()).collect())
}

fn mark_sent(c: &Connection, lines: &[Line]) -> rusqlite::Result<()> {
    let tx = c.unchecked_transaction()?;
    for l in lines {
        tx.execute("UPDATE decision_line SET in_file = 1 WHERE id = ?1", [&l.id])?;
    }
    tx.commit()
}

#[cfg(test)]
thread_local! {
    /// Each hold of the index lock by the leftover settle on this thread: (units, how long).
    pub static SETTLE_HOLDS: std::cell::RefCell<Vec<(usize, Duration)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// One batch of the leftover settle: `units` in one transaction (a failure drops all of it).
fn settle_batch(c: &Connection, units: &[Unit], skipped: &mut BTreeSet<String>) -> rusqlite::Result<usize> {
    #[cfg(test)]
    let t = std::time::Instant::now();
    let top = "SELECT COALESCE(MAX(rowid), 0) FROM decision_line";
    let before: i64 = c.query_row(top, [], |r| r.get(0))?;
    let tx = c.unchecked_transaction()?;
    settle_units(&tx, units, skipped)?;
    // A failure here drops the transaction: none of this batch's lines are kept.
    at(Step::Settled).map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
    tx.commit()?;
    let n: i64 = c.query_row("SELECT COUNT(*) FROM decision_line WHERE rowid > ?1", [before], |r| r.get(0))?;
    #[cfg(test)]
    SETTLE_HOLDS.with(|h| h.borrow_mut().push((units.len(), t.elapsed())));
    Ok(usize::try_from(n).unwrap_or(0))
}

impl super::Photos {
    /// The leftover settle (choices the tables hold whose line is missing or says something else
    /// get one; a choice still waiting is never noted over), [`BATCH`] units per hold of the index
    /// lock, let go between batches: each batch reads its choices again, so a change made between
    /// two batches is noted by its own writer and never written over. (lines written, choices still
    /// without a line); logs both. The second count leaves out merge records (made before card
    /// 332, or cleared by "Delete all face data"): they never get a line, so they are not "tried
    /// again" (their result is in the face and name lines; Undo reads the index record). A failed
    /// batch keeps the batches before it (their lines are true; the next full round settles the
    /// rest, writing nothing twice).
    pub(super) fn settle_left(&self) -> rusqlite::Result<(usize, usize)> {
        let (units, mut skipped) = self.with_db(|ix| settle_plan(ix.conn()))?;
        let mut n = 0;
        for (i, chunk) in units.chunks(BATCH).enumerate() {
            if i > 0 {
                between(&self.meta, true);
            }
            n += self.with_db(|ix| settle_batch(ix.conn(), chunk, &mut skipped))?;
        }
        if n > 0 {
            eprintln!("Photos: {n} choices in the index got their line now (made by an older build, or left without one before)");
        }
        let still: Vec<&String> = skipped.iter().filter(|s| !s.starts_with("merge #")).collect();
        if let Some(first) = still.first() {
            eprintln!("Photos: {} choices still have no line, tried again at the next start (first: {first})", still.len());
        }
        Ok((n, still.len()))
    }
}

impl super::Photos {
    /// The sync thread: a round each minute until Photos stops; logs a line when what it has to
    /// say changes (one line per outage, not one per minute).
    pub(super) fn decisions_syncer(self: Arc<Self>) {
        let (mut st, mut last) = (SyncState::default(), String::new());
        while !self.stopped() {
            let say = self.decisions_sync(&mut st).say();
            if say != last && !say.is_empty() {
                eprintln!("Photos: {say}");
            }
            last = say;
            for _ in 0..EVERY.as_secs() {
                if self.stopped() {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }

    /// Takes the file's `lines` the index lacks into it, then applies every waiting choice; both
    /// in batches, the index lock let go between them. The number taken in (logged when any).
    fn take_in_and_apply(&self, lines: &[Line]) -> Result<usize, String> {
        let ids = self.with_db(|ix| index_ids(ix.conn())).map_err(|e| format!("can't read the index's lines: {e}"))?;
        let fresh: Vec<Line> = lines.iter().filter(|l| !ids.contains(&l.id)).cloned().collect();
        let mut n = 0;
        for chunk in fresh.chunks(BATCH) {
            n += self.with_db(|ix| take_in(ix.conn(), chunk)).map_err(|e| format!("can't take the decisions file's lines in: {e}"))?;
            at(Step::TakenIn)?;
        }
        if n > 0 {
            eprintln!("Photos: took {n} choices from the decisions file into the index");
        }
        self.apply_waiting(true)?;
        Ok(n)
    }

    /// Applies every choice taken in and not applied yet, [`BATCH`] keys per hold of the index lock
    /// (`parked`: those parked for a face that isn't there too). Choices whose face isn't there
    /// stay waiting for a later round.
    fn apply_waiting(&self, parked: bool) -> Result<(), String> {
        let mut after = String::new();
        loop {
            match self.with_db(|ix| apply_batch(ix.conn(), &after, BATCH, parked)) {
                Ok(Some(last)) => after = last,
                Ok(None) => return Ok(()),
                Err(e) => return Err(format!("can't apply the decisions file's choices: {e}")),
            }
            between(&self.meta, false);
        }
    }

    /// One round (see the module notes).
    pub fn decisions_sync(&self, st: &mut SyncState) -> Synced {
        let _one = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let path = self.meta.join(FILE);
        match self.with_db(|ix| moved(ix.conn())) {
            Err(e) => Synced::Outage(format!("can't read the setting decisions_moved: {e}")),
            Ok(None) => self.before_move(st, &path),
            Ok(Some(_)) => self.send(st, &path),
        }
    }

    fn before_move(&self, st: &mut SyncState, path: &Path) -> Synced {
        if st.nothing_yet {
            return Synced::Moved(Moved::NothingYet);
        }
        if st.tried {
            return Synced::Waits("Photos keeps using the index: the decisions move is tried again at the next start".into());
        }
        nas(&self.meta);
        let bytes = match std::fs::read(path) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Synced::Outage(format!("can't read {FILE}: {e}")),
        };
        if let Some(b) = bytes {
            let keep = |why: String| Synced::Waits(format!("Photos keeps using the index: {why}; the file is left as it is"));
            match parse(&b) {
                Ok(Read::Missing) => {}
                Ok(Read::Lines { lines, skipped: 0 }) => {
                    // The copy of the index from before the move is of the index as it was, so
                    // it's made before any of the file's lines go in (the move then reuses it).
                    if let Err(e) = self.backed_up() {
                        st.tried = true;
                        return Synced::Waits(format!("Photos keeps using the index: the copy of the index before the decisions move failed ({e})"));
                    }
                    if let Err(e) = self.take_in_and_apply(&lines) {
                        return Synced::Outage(e);
                    }
                }
                Ok(Read::Lines { skipped, .. }) => return keep(format!("{skipped} lines of the decisions file can't be read")),
                Ok(Read::Newer(f)) => return keep(format!("the decisions file is in a newer format ({f})")),
                Err(e) => return keep(format!("the decisions file can't be read ({e})")),
            }
        }
        st.tried = true;
        let moved = self.move_decisions();
        st.nothing_yet = matches!(moved, Moved::NothingYet);
        Synced::Moved(moved)
    }

    fn send(&self, st: &mut SyncState, path: &Path) -> Synced {
        match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                st.file = None;
                if !std::fs::metadata(self.meta.join("index.json")).is_ok_and(|m| m.is_file()) {
                    return Synced::Outage("the decisions file and the store's settings folder can't be found".into());
                }
                if st.tried {
                    return Synced::Waits("Photos keeps using the index: the decisions file is missing; it is made again at the next start".into());
                }
                st.tried = true;
                return Synced::Moved(self.move_decisions_again());
            }
            Err(e) => return Synced::Outage(format!("can't read {FILE}: {e}")),
            Ok(_) => {}
        }
        nas(&self.meta);
        let read = match st.file.as_mut() {
            Some(d) => match d.reload_if_changed() {
                Ok(changed) => changed,
                Err(e) => {
                    st.file = None;
                    return Synced::Outage(format!("can't read {FILE} again: {e}"));
                }
            },
            None => match Decisions::open(path) {
                Ok(Opened::Ready(d, lines)) => {
                    st.file = Some(d);
                    Some(lines)
                }
                Ok(Opened::Newer(f)) => {
                    return Synced::Waits(format!("Photos keeps the decisions in the index: the decisions file is in a newer format ({f})"));
                }
                Err(e) => return Synced::Outage(format!("can't read {FILE}: {e}")),
            },
        };
        let all = read.is_some();
        let Some(d) = st.file.as_mut() else { return Synced::Outage("no file".into()) };
        if !d.has_header() {
            st.file = None;
            return Synced::Waits("Photos keeps the decisions in the index: the decisions file has no header line; it is left as it is".into());
        }
        let taken = match &read {
            Some(lines) => {
                st.rounds = 0;
                self.take_in_and_apply(lines)
            }
            None => {
                st.rounds += 1;
                let parked = st.rounds >= PARKED_EVERY;
                if parked {
                    st.rounds = 0;
                }
                self.apply_waiting(parked).map(|()| 0)
            }
        };
        let taken = match taken {
            Ok(n) => n,
            Err(e) => {
                // Read the whole file again next round: lines not taken in yet are in no reload.
                st.file = None;
                return Synced::Outage(e);
            }
        };
        // S6b-1, the leftover settle: only once the file was read in full and its choices are in
        // the tables (so the tables' older values are never noted over them), give every choice
        // the tables hold without its line one now: an older build's changes, or a choice left
        // without one before (its face away). Failed: the whole file is read again next round.
        let settled = if all {
            match self.settle_left() {
                Ok((n, _)) => n,
                Err(e) => {
                    st.file = None;
                    return Synced::Outage(format!("can't give the index's choices their lines: {e}"));
                }
            }
        } else {
            0
        };
        // Card 332 S7 (spec §6): one line per whole-file read (each start) counting the choices
        // still waiting for their face, per model. A count that can't be read is only not logged.
        if all && let Ok(by) = self.with_db(|ix| super::decisions_ix::waiting_by_model(ix.conn())) {
            let say = super::decisions_ix::waiting_line(&by);
            if !say.is_empty() {
                eprintln!("Photos: {say}");
            }
        }
        let lines = match self.with_db(|ix| unsent(ix.conn(), all)) {
            Ok(l) => l,
            Err(e) => return Synced::Outage(format!("can't read the index's lines: {e}")),
        };
        if let Err(e) = at(Step::Read) {
            return Synced::Outage(e);
        }
        nas(&self.meta);
        let sent = match d.append(&lines) {
            Ok(n) => n,
            Err(e) => {
                st.file = None;
                return Synced::Outage(format!("can't add to {FILE}: {e}"));
            }
        };
        if let Err(e) = at(Step::Appended) {
            return Synced::Outage(e);
        }
        if let Err(e) = self.with_db(|ix| mark_sent(ix.conn(), &lines)) {
            return Synced::Outage(format!("can't note the lines as sent: {e}"));
        }
        Synced::Sent { sent, foreign: taken, settled }
    }
}
