//! Card 704: whether the backups have stopped, for the line Drive shows the server's owner. Read from
//! the backup settings alone, never from the backup folder: a sleeping disk or a dead share holds
//! nobody up.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use jiff::Timestamp;
use serde_json::{Map, Value, json};

use crate::{backup, store};

const DAY: i64 = 86_400;
/// How old the last good backup may be. A disk away for a weekend is nobody's worry.
const TOO_OLD: i64 = 3 * DAY;
/// With less room than this, a backup that failed is taken for one that didn't fit.
const FULL: u64 = 200_000_000;

const DISK_FULL: &str = "The backup disk is full.";
const CANT_WRITE: &str = "Starbase can't write in the backup folder.";
const CUT_OFF: &str = "The server stopped during the backup.";
const NOT_TRIED: &str = "No backup has started for more than a day.";

static STARTED: OnceLock<Instant> = OnceLock::new();

/// The server starts now.
pub fn mark_start() {
    STARTED.get_or_init(Instant::now);
}

/// What GET backup/notice answers: null, or `last_ok` (seconds since 1970, null when there is none
/// or its time isn't known), `never` (there never was a good one) and the `reason`, a sentence. For
/// a backup that has been going on for over a day, `running` (since when) instead of a reason.
pub fn now(base: &Path) -> Value {
    let up = STARTED.get().map_or(0, |t| t.elapsed().as_secs() as i64);
    let (settings, at_work) = backup::beside(|| backup::at_work(base), || backup::settings_or_why(base));
    match settings {
        Ok(s) => notice(&s, Timestamp::now(), up, at_work == Some(true)),
        Err(why) => json!({ "last_ok": null, "never": false, "reason": why }),
    }
}

/// Backups are on, and have a folder.
fn wanted(s: &Map<String, Value>) -> bool {
    let to = s.get("to").and_then(Value::as_str).unwrap_or("");
    backup::enabled(s) && s.get("on").and_then(Value::as_bool).unwrap_or(false) && !to.is_empty()
}

/// Backups set up, turned on again or sent to another folder start with a clean slate: `since`.
pub fn count_anew(was: &Map<String, Value>, s: &mut Map<String, Value>) {
    if wanted(s) && (!wanted(was) || was.get("to") != s.get("to")) {
        s.insert("since".into(), json!(Timestamp::now().to_string()));
    }
}

/// Whether the last backup was cut off. One that `runs` isn't; one before it is, until one comes to
/// its end. Not one from before these settings, nor with backups off, when none comes to end it.
pub(crate) fn cut_off(s: &Map<String, Value>, now: Timestamp, runs: bool) -> bool {
    let time = |v| backup::moment(v, now);
    let from = time(s.get("last_ok")).max(time(s.get("since")));
    let ended = time(s.get("last").and_then(|l| l.get("when")));
    let open = |t: Timestamp| ended.is_none_or(|e| t > e) && from.is_none_or(|f| t >= f);
    wanted(s) && (time(s.get("cut")).is_some_and(open) || (!runs && time(s.get("started")).is_some_and(open)))
}

/// `up`: seconds the server has been running. `runs`: it is making a backup now.
pub(crate) fn notice(s: &Map<String, Value>, now: Timestamp, up: i64, runs: bool) -> Value {
    let time = |v| backup::moment(v, now);
    let age = |t: Timestamp| (now - t).get_seconds();
    let last_ok = time(s.get("last_ok"));
    let since = time(s.get("since"));
    // Neither known: settings from before `since`. The next try writes it.
    let Some(from) = last_ok.max(since).filter(|_| wanted(s)) else { return Value::Null };
    if age(from) <= TOO_OLD {
        return Value::Null;
    }
    let last = s.get("last").unwrap_or(&Value::Null);
    let ended = time(last.get("when"));
    let began = time(s.get("started")).filter(|b| ended.is_none_or(|e| *b > e));
    let (last_ok, never) = (last_ok.map(Timestamp::as_second), s.get("last_ok").is_none());
    if let Some(b) = began.filter(|b| runs && age(*b) > DAY) {
        // A big one that works or one that hangs: nobody can tell, so it isn't said to have stopped.
        return json!({ "last_ok": last_ok, "never": never, "running": b.as_second() });
    }
    let reason = if cut_off(s, now, runs) {
        CUT_OFF
    } else if last["ok"] == false && ended.is_none_or(|e| e >= from) {
        last["message"].as_str().unwrap_or(backup::DIDNT_WORK)
    } else if !runs && up > DAY && ended.is_none_or(|e| age(e) > DAY) {
        NOT_TRIED
    } else {
        return Value::Null;
    };
    json!({ "last_ok": last_ok, "never": never, "reason": reason })
}

/// Why a backup failed, when what it said doesn't tell: is the disk full, can Starbase write there?
/// Asked where the backup ran, for a dead share may take its time.
pub fn reason(base: &Path, said: String) -> String {
    if !said.starts_with(backup::DIDNT_WORK) {
        return said;
    }
    let s = backup::load(base);
    let to = Path::new(s.get("to").and_then(Value::as_str).unwrap_or(""));
    if !to.is_dir() {
        return said;
    }
    cause(store::free_bytes(to), &try_to_write(to)).map_or(said, str::to_string)
}

pub(crate) fn cause(free: Option<u64>, written: &std::io::Result<()>) -> Option<&'static str> {
    use std::io::ErrorKind::{AlreadyExists, QuotaExceeded, StorageFull};
    match written {
        Err(e) if matches!(e.kind(), StorageFull | QuotaExceeded) => Some(DISK_FULL),
        // In the way is only the file of an earlier try, where nothing can be deleted.
        Err(e) if e.kind() != AlreadyExists => Some(CANT_WRITE),
        _ => free.is_some_and(|f| f < FULL).then_some(DISK_FULL),
    }
}

/// Only ever into a file it makes itself: others may write in that folder too, and leave a link there.
pub(crate) fn try_to_write(to: &Path) -> std::io::Result<()> {
    let probe = to.join(".starbase-write-test");
    let _ = std::fs::remove_file(&probe);
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).and_then(|mut f| {
        std::io::Write::write_all(&mut f, &[0; 65_536])?;
        f.sync_all()
    });
    let _ = std::fs::remove_file(&probe);
    written
}
