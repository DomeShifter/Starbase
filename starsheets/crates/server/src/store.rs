//! The file store: spreadsheets as ordinary .xlsx files in a folder tree.
//!
//! Same layout and behaviour as the earlier server/files.py, so an existing folder keeps working:
//! readable names (a taken name gets " (2)", claimed with an exclusive create), hidden ids in
//! `.starsheets/index.json`, the last KEEP versions in `.starsheets/versions/<id>/`, and a bin in
//! `.bin` (original places in `.starsheets/bin.json`). Folders and files starting with "." are
//! not shown. Callers hold one lock around every call, as the Python server did.
//!
//! With accounts (`spaces`), each person has a folder at the top named after their username
//! (`<username>/…`), and their bin is `<username>/.bin`; bin.json keys are then
//! "<username>/<name in the bin>". Folders get hidden ids too (`.starsheets/folders.json`), so
//! sharing a folder survives renaming and moving it. Something moved to the bin remembers the ids
//! inside it, so restoring brings back its versions and sharing. Things stay in a bin for
//! BIN_DAYS days.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

/// Days something stays in the bin before it's deleted for good.
pub const BIN_DAYS: i64 = 30;

/// A Bin record with who deleted it, as the server's session says (card 148 step 1): never a
/// name from the request. Nothing is added when nobody is signed in (a store without accounts).
fn stamped(store: &Store, mut rec: Value, who: &str) -> Value {
    if !who.is_empty() {
        rec["deleted_by"] = json!(who);
        rec["deleted_by_id"] = json!(crate::auth::account_id(store, who));
    }
    rec
}

/// Files the apps edit (Sheets, Docs and Slides). Every other file is stored, listed, shared, moved and
/// binned and versioned the same way, but is never opened in a live room: the Drive
/// previews it (preview.rs) or downloads it.
pub const EXTS: [&str; 8] = [".xlsx", ".xlsm", ".xls", ".csv", ".ods", ".docx", ".odt", ".pptx"];

/// Documents (StarDocs) and presentations (Starbase Slides) rather than spreadsheets: stored,
/// listed, shared and versioned like any file, but never opened in a live spreadsheet room or
/// drawn as a sheet preview.
pub const DOC_EXTS: [&str; 3] = [".docx", ".odt", ".pptx"];

/// Whether a file name is a StarDocs document.
pub fn is_doc(name: &str) -> bool {
    let lower = name.to_lowercase();
    DOC_EXTS.iter().any(|x| lower.ends_with(x))
}

/// The biggest file of another type (photo, PDF, video...) that keeps versions: copies of bigger
/// ones would eat the disk, so their old content goes to the bin instead.
pub const MAX_VERSIONED_OTHER: u64 = 64 * 1024 * 1024;

/// Whether a file is a Kanban board (its picture is drawn by the server, as a sheet's is).
pub fn is_board(name: &str) -> bool {
    name.to_lowercase().ends_with(".kanban")
}

/// Whether a file is one the apps edit (a spreadsheet, document or presentation).
pub fn is_editable(name: &str) -> bool {
    let lower = name.to_lowercase();
    EXTS.iter().any(|x| lower.ends_with(x))
}

/// A request that can't be done: (http status, message).
#[derive(Debug)]
pub struct Bad {
    pub code: u16,
    pub msg: String,
    /// Card 318: set only by a "being moved" refusal: the real path of what is moving. `msg` is
    /// then the safe wording (no name); `place::worded_for` names it for someone who may see it.
    pub moving: Option<String>,
}

impl Bad {
    pub fn new(code: u16, msg: impl Into<String>) -> Self {
        Bad { code, msg: msg.into(), moving: None }
    }
}

impl From<io::Error> for Bad {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::NotFound { Bad::new(404, "not found") } else { Bad::new(500, format!("storage error: {e}")) }
    }
}

pub type R<T> = Result<T, Bad>;

fn qs<'a>(q: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    q.get(key).map(String::as_str)
}

/// What a request answers with.
pub enum Reply {
    Json(Value, u16),
    /// The full file list as rows, written straight into the reply's bytes (card 364 slice 3).
    List(Box<FileList>, u16),
    File {
        data: Vec<u8>,
        name: String,
        version: String,
        folder: String,
        modified: i64,
    },
}

fn ok(v: Value) -> R<Reply> {
    Ok(Reply::Json(v, 200))
}

// ---------------------------------------------------------------- small helpers

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Brings an id map in line with the paths a walk found: new paths get ids, gone ones drop.
/// Ids inside extra folders always stay (those are never walked; their folder hands them out).
/// `still` re-checks one difference on disk before it is applied (the background walk); a
/// difference it says is no longer true is skipped. Returns whether the map changed.
fn reconcile(ids: &mut Index, found: &[String], still: impl Fn(&str) -> bool) -> bool {
    let present: BTreeSet<&str> = found.iter().map(String::as_str).collect();
    let before = ids.len();
    ids.retain(|_, path| present.contains(path.as_str()) || crate::mounts::private_path(path) || !still(path));
    let mut changed = ids.len() != before;
    let known: BTreeSet<String> = ids.values().cloned().collect();
    for path in present.iter().filter(|p| !known.contains(**p)) {
        if still(path) {
            ids.insert(random_hex(8), path.to_string());
            changed = true;
        }
    }
    changed
}

/// Card 344 S1 (review r1 SHOULD): dropped background-walk rounds in a row, per store folder,
/// and how many may be dropped before one round runs under the store lock.
static REWALK_DROPS: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, u32>>> = std::sync::LazyLock::new(Default::default);
const REWALK_MAX_DROPS: u32 = 3;

/// The background walk's merge, worked out without the store lock ([`Store::plan_merge`],
/// card 344 S1): what to save (`None` = unchanged).
struct WalkMerge {
    since: Option<Map<String, Value>>,
    files: Option<Index>,
    folders: Option<Index>,
}

/// missing.json as [`Store::load_missing`] read it, for a walk that may change it. Fail closed:
/// no walk drops or re-attaches ids while the record cannot be read.
fn writable_missing((since, writable): (Map<String, Value>, bool)) -> io::Result<Map<String, Value>> {
    if writable { Ok(since) } else { Err(io::Error::other("missing.json could not be read; ids are kept as they are")) }
}

/// Card 312 S1: per store folder, how many writes to its id maps there have been
/// ([`Store::ids_gen`]); a `Store` is made more than once for one folder, so it lives here.
static IDS_GEN: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, u64>>> = std::sync::LazyLock::new(Default::default);

/// Card 345 S2: per store folder, the folder listings the one Photos rule keeps
/// ([`Store::listing`]), so a request over a network share reads no folder it read before.
static LISTINGS: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, Listings>>> = std::sync::LazyLock::new(Default::default);

#[derive(Default)]
struct Listings {
    /// Bumped by every watcher report and full rescan: a listing read across one is not kept.
    epoch: u64,
    folders: HashMap<String, std::sync::Arc<Listed>>,
}

/// One kept folder listing (card 345 S2): its plain files, the [`Store::ids_gen`] when it was
/// read (a snapshot name it lacks is looked for again only after the ids changed) and when.
pub struct Listed {
    pub files: BTreeSet<String>,
    generation: u64,
    at: std::time::Instant,
}

/// A kept listing is read again after this long, so a wrong "missing" (a file caught mid
/// temp-then-rename, a remount) heals by itself even with no watcher report (data review #1200).
const LISTING_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Now, for the listing cache's age (tests move it on with `tests::LISTING_SKEW_SECS`).
fn listing_now() -> std::time::Instant {
    let now = std::time::Instant::now();
    #[cfg(test)]
    let now = now + std::time::Duration::from_secs(tests::LISTING_SKEW_SECS.with(|s| s.get()));
    now
}

/// How long ids under a folder that suddenly lists empty are held ([`Store::held_missing`]).
const MISSING_HOLD_SECS: f64 = 7.0 * 24.0 * 3600.0;
/// missing.json's value for an id whose missing-since was lost with a damaged record (card 177
/// follow-up): held until a file appears at its path (then a new id) or it is surely gone.
const MISSING_UNKNOWN: &str = "unknown";

/// The last missing.json this server read whole or wrote whole, per file (card 177 review r1
/// MUST 1): an I/O error never acts on its read; the held ids stay what they were.
static MISSING_LAST_GOOD: std::sync::Mutex<BTreeMap<PathBuf, Map<String, Value>>> = std::sync::Mutex::new(BTreeMap::new());

fn remember_missing(path: &Path, m: &Map<String, Value>) {
    MISSING_LAST_GOOD.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf(), m.clone());
}

fn last_good_missing(path: &Path) -> Option<Map<String, Value>> {
    MISSING_LAST_GOOD.lock().unwrap_or_else(|e| e.into_inner()).get(path).cloned()
}

#[cfg(test)]
thread_local! {
    /// Card 344 S5, tests: how many times [`Store::give_extra_ids`] on this thread copied the
    /// index and built the set of every path (the part that grows with the server).
    pub(crate) static EXTRA_ID_SETS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Tests: a server that just started (no missing.json read yet).
#[cfg(test)]
fn forget_missing(path: &Path) {
    MISSING_LAST_GOOD.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
}

/// A map file read strictly (card 177 follow-up): damaged is never "empty".
enum Strict {
    Absent,
    Good(Map<String, Value>),
    Damaged(Vec<u8>),
    Failed(io::Error),
}

fn read_strict(path: &Path) -> Strict {
    match read_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Strict::Absent,
        Err(e) => Strict::Failed(e),
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(Value::Object(m)) => Strict::Good(m),
            _ => Strict::Damaged(b),
        },
    }
}

/// One filesystem check with three answers (card 177 review r3): only "not found" (ENOENT)
/// and "a step of the path is not a folder" (ENOTDIR: a folder above was replaced by a file,
/// review r3 MUST 1; a stable, structural answer, it never goes away by retrying) are
/// [`Probe::Absent`]. Every other error stays [`Probe::Unknown`]: EIO/ESTALE/EHOSTDOWN/
/// ETIMEDOUT/ENOTCONN (a NAS blip), EACCES/EPERM (rights, the item may be there), ELOOP (a
/// link loop on the way; no stable std kind, and the item may exist past a fixed link),
/// ENAMETOOLONG/EINVAL (says nothing about the item). Any other error is [`Probe::Unknown`], and in the held-id code an
/// Unknown never drops, re-attaches or resolves an id (it holds, or the caller stops).
/// Inventory of every call: `~/.cache/starbase-briefs/b177cor/fs-error-inventory.md` (outside the repo).
pub(crate) enum Probe {
    Present(fs::Metadata),
    Absent,
    Unknown(io::Error),
}

fn probe(r: io::Result<fs::Metadata>) -> Probe {
    match r {
        Ok(m) => Probe::Present(m),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Probe::Absent,
        Err(e) => Probe::Unknown(e),
    }
}

/// [`probe`] of a record file (missing.json's `.bak`, a `.corrupt-` name). Test seam:
/// `tests::UNREACHABLE` makes its stat AND its read fail, as a NAS blip does.
fn probe_path(path: &Path) -> Probe {
    #[cfg(test)]
    if tests::UNREACHABLE.with(|f| f.borrow().iter().any(|p| p == path)) {
        return Probe::Unknown(io::Error::other("injected: unreachable (NAS hiccup)"));
    }
    probe(fs::symlink_metadata(path))
}

/// The "f:<id>"/"d:<id>" keys still whole in a damaged missing.json (a cut-off file keeps its
/// first ones). A key cut before its closing quote is not taken.
fn salvage_keys(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let parts: Vec<&str> = text.split('"').collect();
    let mut out = Vec::new();
    // The last part has no closing quote.
    for part in parts[..parts.len() - 1].iter().skip(1).step_by(2) {
        if let Some(id) = part.strip_prefix("f:").or_else(|| part.strip_prefix("d:"))
            && !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            out.push(part.to_string());
        }
    }
    out
}

/// [`now`], with a test seam to move the clock.
fn clock() -> f64 {
    #[cfg(test)]
    if let Some(t) = tests::CLOCK.with(std::cell::Cell::get) {
        return t;
    }
    now()
}

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::fill(&mut buf[..]);
    hex::encode(buf)
}

fn mtime(meta: &fs::Metadata) -> (i64, u128) {
    let d = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
    (d.as_secs() as i64, d.as_nanos())
}

/// "YYYYmmdd-HHMMSS" (UTC) for version file names.
fn stamp() -> String {
    let (y, m, d, h, mi, s) = civil(now() as i64);
    format!("{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}")
}

/// What each earlier version is (when saved, by whom, its name), in its file's versions folder;
/// `current` describes the file as it is now until the next save makes it a version.
const VERSIONS_META: &str = "versions.json";

/// The longest version name.
const MAX_VERSION_NAME: usize = 100;
/// Biggest file (bytes) whose versions get a change summary.
const SUMMARY_MAX_FILE: u64 = 16 * 1024 * 1024;
/// Versions per page of `history` (`limit` changes it).
const HISTORY_PAGE: usize = 100;

const DAY: i64 = 86_400;

/// Seconds per step when [`thin`] compares how close versions are (a minute).
const GAP_UNIT: i64 = 60;

/// The versions in a versions folder, oldest first (their names sort by when they were made).
fn version_names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(folder).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    names.retain(|n| !n.starts_with('.') && !n.ends_with(".json") && !n.ends_with(".tmp"));
    names.sort();
    names
}

/// A version's name without its extension (".xlsx", ".docx", …).
fn version_stem(name: &str) -> &str {
    name.split_once('.').map_or(name, |(s, _)| s)
}

/// A version file's lower-case extension with its dot ("" if none).
fn version_ext(p: &Path) -> String {
    p.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// Thins a file's versions the way Google Docs does: every version from the last day, the newest
/// of each hour for a week, and the newest of each day before that. Named versions are always
/// kept. At most `keep` unnamed ones stay: past that, the one closest in time to the next newer
/// one goes first (the oldest of equals), so what is kept stays spread over the file's life.
/// Gaps are compared in whole minutes: save times are whole seconds, so a burst of saves that
/// happens to straddle a second boundary must not keep an older one over a newer one.
fn thin(folder: &Path, meta: &mut Map<String, Value>, keep: usize, now: i64) -> io::Result<()> {
    let mut seen = BTreeSet::new();
    let mut kept: Vec<(String, i64, bool)> = Vec::new();
    let mut gone = Vec::new();
    for n in version_names(folder).into_iter().rev() {
        let e = meta.get(&n);
        let saved = e.and_then(|e| e["saved"].as_i64()).or_else(|| fs::metadata(folder.join(&n)).ok().map(|m| mtime(&m).0)).unwrap_or(0);
        // Named versions and the automatic "Before restore" copies are never thinned out.
        let named = e.is_some_and(|e| ["name", "auto"].iter().any(|k| e[*k].as_str().is_some_and(|s| !s.is_empty())));
        let age = now - saved;
        let bucket = if age < DAY {
            None
        } else if age < 7 * DAY {
            Some((0, saved.div_euclid(3600)))
        } else {
            Some((1, saved.div_euclid(DAY)))
        };
        if named || bucket.is_none_or(|b| seen.insert(b)) {
            kept.push((n, saved, named));
        } else {
            gone.push(n);
        }
    }
    let keep = keep.max(1);
    while kept.iter().filter(|k| !k.2).count() > keep {
        let mut best: Option<(i64, usize)> = None;
        for (i, k) in kept.iter().enumerate().filter(|(_, k)| !k.2) {
            let gap = if i == 0 { i64::MAX } else { (kept[i - 1].1 - k.1).div_euclid(GAP_UNIT) };
            if best.is_none_or(|(g, _)| gap <= g) {
                best = Some((gap, i));
            }
        }
        let Some((_, i)) = best else { break };
        gone.push(kept.remove(i).0);
    }
    for n in &gone {
        fs::remove_file(folder.join(n))?;
    }
    let names: BTreeSet<String> = kept.into_iter().map(|k| k.0).collect();
    meta.retain(|k, _| k == "current" || k == COUNTER || names.contains(k));
    Ok(())
}

/// The key in a file's `versions.json` holding the next version number: a counter that only goes
/// up, so numbers are never reused after versions are thinned out, restored or the file moved.
const COUNTER: &str = "next";

/// Takes the next version number. First touch of a file made before numbering: its versions that
/// have no number get 1, 2, … oldest first (after the highest number any already has).
fn take_number(folder: &Path, meta: &mut Map<String, Value>) -> u64 {
    let mut next = meta.get(COUNTER).and_then(Value::as_u64).unwrap_or(0);
    let highest = meta.values().filter_map(|e| e.get("n").and_then(Value::as_u64)).max().unwrap_or(0);
    next = next.max(highest + 1).max(1);
    for name in version_names(folder) {
        if let Some(Value::Object(e)) = meta.get_mut(&name) {
            if e.get("n").is_none() {
                e.insert("n".into(), json!(next));
                next += 1;
            }
        } else if !meta.contains_key(&name) {
            meta.insert(name, json!({"n": next}));
            next += 1;
        }
    }
    meta.insert(COUNTER.into(), json!(next + 1));
    next
}

/// "YYYY-mm-dd HH:MM:SS" (UTC) for the activity log.
pub fn log_stamp() -> String {
    let (y, m, d, h, mi, s) = civil(now() as i64);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

/// "YYYY-mm-dd HH.MM" (UTC) for names people read (no ":" — Windows and SMB refuse it).
pub fn readable_stamp() -> String {
    let (y, m, d, h, mi, _) = civil(now() as i64);
    format!("{y:04}-{m:02}-{d:02} {h:02}.{mi:02}")
}

fn civil(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// A safe folder path relative to the store ("" = the top), or Bad.
pub fn rel(path: Option<&str>) -> R<String> {
    let s = path.unwrap_or("").replace('\\', "/");
    let parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    if parts.iter().any(|p| p.starts_with('.')) {
        return Err(Bad::new(400, "bad folder name"));
    }
    Ok(parts.join("/"))
}

pub fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}

pub fn parent_of(relpath: &str) -> String {
    relpath.rsplit_once('/').map(|(a, _)| a.to_string()).unwrap_or_default()
}

pub fn base_of(relpath: &str) -> String {
    relpath.rsplit_once('/').map(|(_, b)| b).unwrap_or(relpath).to_string()
}

/// A safe display name: no folders, no characters Windows/SMB refuse, not empty.
pub fn clean_name(name: Option<&str>) -> String {
    let swapped: String = name
        .unwrap_or("")
        .trim()
        .chars()
        // Direction marks (U+202A–202E, U+2066–2069, U+200E/F) go: they can make "gpj.exe" look
        // like "exe.jpg".
        .filter(|c| !matches!(*c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}'))
        .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) < 0x20 { '-' } else { c })
        .collect();
    let s = cut_keeping_ending(swapped.trim_matches(|c| c == '.' || c == ' '), MAX_NAME_CHARS);
    if s.is_empty() { "Untitled spreadsheet".to_string() } else { s }
}

/// The longest cleaned name, in characters (the ending included).
const MAX_NAME_CHARS: usize = 150;
/// The longest ending (with its dot) that is kept whole when a name is cut: ".xlsx", ".docx", ".jpeg"…
const MAX_ENDING_CHARS: usize = 16;
/// A file name on disk holds at most 255 bytes: 240 leaves room for a " (2)" number, so 150
/// Chinese letters (3 bytes each) are cut, not refused by the disk.
const MAX_NAME_BYTES: usize = 240;

/// `s` cut to `max` characters and `MAX_NAME_BYTES` bytes (never inside a character) by
/// shortening what comes BEFORE the ending: a long "Report ….docx" stays a .docx. A cut never
/// leaves a trailing dot or space.
fn cut_keeping_ending(s: &str, max: usize) -> String {
    if s.chars().count() <= max && s.len() <= MAX_NAME_BYTES {
        return s.to_string();
    }
    // The first `n` characters that fit in `bytes` bytes.
    let plain = |t: &str, n: usize, bytes: usize| {
        let mut used = 0;
        let kept: String = t
            .chars()
            .take(n)
            .take_while(|c| {
                used += c.len_utf8();
                used <= bytes
            })
            .collect();
        kept.trim_end_matches(['.', ' ']).to_string()
    };
    let (stem, ext) = splitext(s);
    let ext_len = ext.chars().count();
    if ext_len == 0 || ext_len > MAX_ENDING_CHARS || ext.chars().any(char::is_whitespace) {
        return plain(s, max, MAX_NAME_BYTES);
    }
    let cut = plain(&stem, max - ext_len, MAX_NAME_BYTES - ext.len());
    if cut.is_empty() { plain(s, max, MAX_NAME_BYTES) } else { format!("{cut}{ext}") }
}

/// `stem` + `suffix` + `ext` as a name that fits ([`MAX_NAME_CHARS`], [`MAX_NAME_BYTES`]): the
/// part of `stem` that doesn't fit is cut (never inside a character), the suffix and the ending
/// always stay whole. Room is left for a " (2)" number, like [`clean_name`].
pub fn name_with_suffix(stem: &str, suffix: &str, ext: &str) -> String {
    let chars = MAX_NAME_CHARS.saturating_sub(suffix.chars().count() + ext.chars().count());
    let bytes = MAX_NAME_BYTES.saturating_sub(suffix.len() + ext.len());
    let mut used = 0;
    let kept: String = stem
        .chars()
        .take(chars)
        .take_while(|c| {
            used += c.len_utf8();
            used <= bytes
        })
        .collect();
    format!("{}{suffix}", kept.trim_end_matches(['.', ' ']))
}

/// Python's os.path.splitext for a bare name: leading dots don't start an extension.
fn splitext(name: &str) -> (String, String) {
    if let Some(d) = name.rfind('.')
        && name[..d].chars().any(|c| c != '.')
    {
        return (name[..d].to_string(), name[d..].to_string());
    }
    (name.to_string(), String::new())
}

fn is_sheet_ext(ext: &str) -> bool {
    EXTS.contains(&ext.to_lowercase().as_str())
}

pub fn split_name(name: &str) -> (String, String) {
    let (stem, ext) = splitext(name);
    if is_sheet_ext(&ext) { (stem, ext) } else { (name.to_string(), ".xlsx".to_string()) }
}

/// An existing file's (stem, extension), whatever its type: a moved, copied or restored file
/// keeps its own extension. Same as [`split_name`] for spreadsheets and documents.
pub fn split_existing(name: &str) -> (String, String) {
    splitext(name)
}

/// The (stem, extension) of the new name `typed` for an existing file `old`: a spreadsheet or
/// document as before ([`split_name`], keeping the old extension); any other file keeps its own
/// extension (none, if it had none), and typing that extension again doesn't double it.
fn renamed(old: &str, typed: &str) -> (String, String) {
    let (_, old_ext) = split_existing(old);
    if is_editable(old) {
        let (stem, ext) = split_name(typed);
        return (stem, if old_ext.is_empty() { ext } else { old_ext });
    }
    let lower = typed.to_lowercase();
    let stem = if !old_ext.is_empty() && lower.ends_with(&old_ext.to_lowercase()) && typed.len() > old_ext.len() {
        typed[..typed.len() - old_ext.len()].to_string()
    } else {
        typed.to_string()
    };
    (stem, old_ext)
}

/// An Undo's check (?from=<path>): the file is still where the action being undone left it.
fn still_at(path: &str, q: &HashMap<String, String>) -> R<()> {
    match qs(q, "from") {
        Some(from) if rel(Some(from))? != path => {
            Err(Bad::new(409, format!("\u{201c}{}\u{201d} has been moved or renamed since, so it was left where it is.", base_of(path))))
        }
        _ => Ok(()),
    }
}

fn taken(name: &str) -> Bad {
    Bad::new(409, format!("Something called \u{201c}{name}\u{201d} is there now, so it wasn't put back."))
}

fn numbered(stem: &str, n: u32, ext: &str) -> String {
    if n == 1 { format!("{stem}{ext}") } else { format!("{stem} ({n}){ext}") }
}

/// A picture's XMP sidecar (`photo.jpg.xmp`: its edits, photos/sidecar.rs) is part of it: it is
/// renamed, moved, copied, binned and restored with it, so edits are never lost and a later file
/// of the same name never inherits them. Only a plain file is carried, never a link.
fn sidecar_of(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".xmp");
    PathBuf::from(s)
}

/// Moves (or copies) the picture `src` to `dst` (a name just claimed) together with its sidecar
/// `side` (if it is a plain file), all or nothing. The sidecar goes first and never replaces a
/// file already at `dst`'s sidecar name, which may be someone else's file in a shared folder: that
/// refuses with 409 like a taken name. If the picture can't follow, the sidecar goes back.
fn with_sidecar(src: &Path, side: &Path, dst: &Path, copy: bool) -> R<()> {
    let drop_claim = || {
        // The empty placeholder claim_name made, so a failed move leaves no stray file.
        if fs::symlink_metadata(dst).is_ok_and(|m| m.is_file() && m.len() == 0) {
            let _ = fs::remove_file(dst);
        }
    };
    let mut carried = None;
    if fs::symlink_metadata(side).is_ok_and(|m| m.is_file()) {
        let to = sidecar_of(dst);
        match if copy { copy_new(side, &to) } else { move_new(side, &to) } {
            Ok(()) => carried = Some(to),
            Err(e) => {
                drop_claim();
                return Err(if e.kind() == io::ErrorKind::AlreadyExists {
                    Bad::new(409, "a file named like its edits (.xmp) is already there")
                } else {
                    e.into()
                });
            }
        }
    }
    // Never a copy across disks here: callers send those to a transfer job ([`crosses`]).
    let moved = if copy { fs::copy(src, dst).map(|_| ()) } else { fs::rename(src, dst) };
    if let Err(e) = moved {
        if let Some(to) = carried {
            let _ = if copy { fs::remove_file(&to) } else { move_new(&to, side) };
        }
        drop_claim();
        return Err(e.into());
    }
    Ok(())
}

fn cpath(p: &Path) -> io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

/// Renames a file, failing with `AlreadyExists` instead of replacing one at `dst`: atomically by
/// `renameat2(RENAME_NOREPLACE)`, else by link + unlink, else (another file system, or no hard
/// links) by an exclusive copy and removal.
fn move_new(src: &Path, dst: &Path) -> io::Result<()> {
    let (s, d) = (cpath(src)?, cpath(dst)?);
    // SAFETY: both are valid NUL-terminated paths; renameat2 only reads them.
    let r = unsafe { libc::renameat2(libc::AT_FDCWD, s.as_ptr(), libc::AT_FDCWD, d.as_ptr(), libc::RENAME_NOREPLACE) };
    if r == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if !matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS | libc::EXDEV)) {
        return Err(e);
    }
    match fs::hard_link(src, dst) {
        Ok(()) => return fs::remove_file(src),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
        Err(_) => {}
    }
    copy_new(src, dst)?;
    fs::remove_file(src)
}

/// Copies a file to `dst`, which must not exist yet (not even as a link: never followed), keeping
/// its permissions and modified time.
fn copy_new(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut from = fs::File::options().read(true).custom_flags(libc::O_NOFOLLOW).open(src)?;
    let m = from.metadata()?;
    let mut to = fs::File::options().write(true).create_new(true).custom_flags(libc::O_NOFOLLOW).mode(m.permissions().mode() & 0o777).open(dst)?;
    let done = io::copy(&mut from, &mut to).and_then(|_| to.sync_all());
    if let Err(e) = done {
        let _ = fs::remove_file(dst);
        return Err(e);
    }
    if let Ok(t) = m.modified() {
        let _ = to.set_modified(t);
    }
    Ok(())
}

/// Where the sidecar of `name` in a bin is kept (a hidden folder: not listed as its own item).
fn binned_sidecar(bin: &Path, name: &str) -> PathBuf {
    bin.join(".sidecars").join(format!("{name}.xmp"))
}

/// The store lock every caller holds around a store call (main.rs `App::lock`). Process-wide, so
/// a Bin copy that has to cross disks can run on its own thread without it and take it only to
/// finish ([`Store::finish_restore_copy`]).
pub static LOCK: crate::lockstat::TimedMutex = crate::lockstat::TimedMutex::new();

/// A journal is folded into its file once it holds this many lines ([`Store::append_json`]) ...
pub const FOLD_LINES: usize = 500;
/// ... or once its oldest line is this old ([`Store::fold_if_due`]).
pub const FOLD_AGE: std::time::Duration = std::time::Duration::from_secs(60);
/// Lines in each journal since its last fold, and when the first of them was written.
static PENDING: std::sync::Mutex<std::collections::BTreeMap<PathBuf, (usize, std::time::Instant)>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

mod batch;
#[cfg(test)]
mod bin_crash_tests;
mod binroles;
pub(crate) mod claims;
#[cfg(test)]
mod claims_tests;
mod file_list;
#[cfg(test)]
mod file_list_tests;
pub use file_list::{FileList, FileRow};
#[cfg(test)]
mod fold_unlocked_tests;
#[cfg(test)]
mod index_unlocked_tests;
#[cfg(test)]
mod kinds_tests;
#[cfg(test)]
mod list_apply_tests;
#[cfg(test)]
mod list_unlocked_tests;
pub(crate) mod purge;
#[cfg(test)]
pub(crate) mod purge_lock_tests;
#[cfg(test)]
mod purge_tests;
#[cfg(test)]
mod purge_unlocked_tests;
#[cfg(test)]
mod rewalk_unlocked_tests;
mod snap;
mod transfer;
#[cfg(test)]
mod upload_cost_tests;
mod uploads;
#[cfg(test)]
mod uploads_tests;
pub(crate) use batch::moves::move_items as batch_move_items;
#[cfg(test)]
pub(crate) use batch::{job_is_parked, pause_jobs_after_chunk, release_jobs};

/// The hidden Bin at the top of a server folder (a NAS share mounted at
/// `<account>/starbase-mounts/<name>`): binning inside a share is a rename on the share's own
/// disk, never a copy to the server. Starts with "." (not listed, hidden over SMB by most
/// clients). On a network share it is left out of Starbase's backups (the NAS's own snapshots
/// cover it); a local extra folder's Bin is backed up like the folder.
pub const SHARE_BIN: &str = ".starbase-bin";

/// The server folder (`<account>/starbase-mounts/<name>`) that `relpath` is strictly inside.
pub fn share_of(relpath: &str) -> Option<String> {
    let parts: Vec<&str> = relpath.split('/').collect();
    (parts.len() > 3 && parts[1] == crate::mounts::DIRECTORY).then(|| parts[..3].join("/"))
}

/// A Notes notebook (card 125): a `.notes` file.
fn is_notebook(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("notes"))
}

/// The biggest notebook the Notes app opens (25 MB); bigger files get no count.
const NOTEBOOK_MAX: u64 = 25 * 1024 * 1024;

/// One row of the full file list (card 364 slice 3: a struct, not a `Value` map per file); a
/// notebook row gets "notes", its active-note count (card 125, Notes side menu).
fn row_of(id: &str, path: &str, full: &Path, m: &fs::Metadata) -> FileRow {
    let (modified, ns) = mtime(m);
    let size = m.len();
    let version = format!("{ns:x}-{size:x}");
    let notes = if is_notebook(path) { notebook_count(full, &version, size) } else { None };
    FileRow {
        id: id.to_string(),
        name: base_of(path),
        folder: parent_of(path),
        modified,
        size,
        version,
        notes,
        changed_by: None,
        mentioned_by: None,
        opened: None,
        owner: None,
        role: None,
        shared: None,
        sharing: None,
        starred: None,
    }
}

/// A notebook row gets "notes": its active-note count (Notes side menu).
fn add_notebook_count(row: &mut Value, path: &str, full: &Path, version: &str, len: u64) {
    if is_notebook(path)
        && let Some(n) = notebook_count(full, version, len)
    {
        row["notes"] = json!(n);
    }
}

/// How many active notes (not archived, not in the Bin) a notebook holds, for the count on every
/// notebook in the Notes side menu, so the file list carries a number, never note bodies. Read
/// once per file version and remembered, so listing again costs a map lookup.
fn notebook_count(full: &Path, version: &str, len: u64) -> Option<usize> {
    type Seen = HashMap<PathBuf, (String, Option<usize>)>;
    static SEEN: std::sync::LazyLock<std::sync::Mutex<Seen>> = std::sync::LazyLock::new(Default::default);
    if len > NOTEBOOK_MAX {
        return None;
    }
    if let Some((v, n)) = SEEN.lock().ok()?.get(full)
        && v == version
    {
        return *n;
    }
    let n = fs::read(full).ok().and_then(|b| count_active_notes(&b));
    let mut seen = SEEN.lock().ok()?;
    if seen.len() > 4096 {
        seen.clear();
    }
    seen.insert(full.to_path_buf(), (version.to_string(), n));
    n
}

/// Active notes in a notebook file's bytes: a note without a "state" is active (the app's
/// default). None when it isn't a notebook.
pub(crate) fn count_active_notes(bytes: &[u8]) -> Option<usize> {
    #[derive(serde::Deserialize)]
    struct Note {
        #[serde(default)]
        state: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct Book {
        format: u32,
        #[serde(default)]
        notes: Vec<Note>,
    }
    let book: Book = serde_json::from_slice(bytes).ok()?;
    (book.format > 0).then(|| book.notes.iter().filter(|n| n.state.as_deref().is_none_or(|s| s == "active")).count())
}

#[cfg(test)]
thread_local! {
    /// Card 381 B tests: Delete forever / the hourly job crash (panic, nothing after it runs) at
    /// their n-th step (1-based); 0 = never.
    pub(crate) static CRASH_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Tests: pretend every Bin move crosses disks.
    static FORCE_CROSS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Tests: stop right after the Bin record is written, as a crash would.
    static CRASH_AFTER_RECORD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Tests: every account has its server folders granted (no real mounts in a test).
    static GRANT_MOUNTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Tests: how many saves moved the permission count on this thread.
    static SAVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Tests: a whole write stops before removing the old journal, as a crash would (card 276).
    static CRASH_BEFORE_JOURNAL_DELETE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Card 275 Photos tests: Moves as transfer jobs (as across disks), paused and waited on.
#[cfg(test)]
pub(crate) mod job_test {
    pub(crate) use super::transfer::tests::{MOVE_KILL_POINTS, move_as_job, move_killed_at, pause_next, resume_job, wait_job, wait_job_copying};
}

/// Card 381 B tests: one step of a Delete forever / clean-up; panics at the step [`CRASH_AT`] names.
#[cfg(test)]
fn crash_point() {
    CRASH_AT.with(|c| match c.get() {
        0 => {}
        1 => {
            c.set(0);
            panic!("injected crash");
        }
        n => c.set(n - 1),
    });
}

/// Tests through the HTTP routes (other threads, so not a thread-local): these Bin items count
/// as on another disk.
#[cfg(test)]
static CROSS_AT: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
fn lock_cross() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    CROSS_AT.lock().unwrap_or_else(|e| e.into_inner())
}
#[cfg(test)]
impl Store {
    /// Tests: `name` in `space`'s own bin is put back by copying (as from another disk), and its
    /// record is `days` old.
    pub(crate) fn test_old_cross_disk_bin_item(&self, space: &str, name: &str, days: i64) {
        lock_cross().push(self.bin(space).join(name));
        let mut bins = self.load_json(&self.bin_index_path());
        bins[&self.bin_key(space, name)]["deleted"] = json!(now() as i64 - days * 86400);
        self.save_json(&self.bin_index_path(), &Value::Object(bins)).unwrap();
    }
    /// Tests: the Bin records as saved.
    pub(crate) fn test_bin_records(&self) -> Map<String, Value> {
        self.load_json(&self.bin_index_path())
    }
}

#[cfg(test)]
fn test_grant() -> bool {
    GRANT_MOUNTS.with(std::cell::Cell::get)
}
#[cfg(not(test))]
fn test_grant() -> bool {
    false
}

/// `a` (an existing file or folder) and the folder `dir` are on the same disk: a rename works.
fn same_disk(a: &Path, dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    #[cfg(test)]
    if FORCE_CROSS.with(std::cell::Cell::get) || lock_cross().iter().any(|p| p == a) {
        return false;
    }
    match (fs::symlink_metadata(a), fs::metadata(dir)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev(),
        _ => false,
    }
}

/// Moving `a` into the folder `dir` can't be one rename: another disk, or another mount of the
/// same disk (two server folders on one NAS share are separate binds: rename gives EXDEV though
/// st_dev is equal). Probed with an empty folder renamed across and removed again.
fn crosses(a: &Path, dir: &Path) -> bool {
    if !same_disk(a, dir) {
        return true;
    }
    let Some(parent) = a.parent() else { return true };
    let name = format!(".starbase-probe-{}", random_hex(6));
    let (here, there) = (parent.join(&name), dir.join(&name));
    if fs::create_dir(&here).is_err() {
        return true;
    }
    let moved = fs::rename(&here, &there);
    let _ = fs::remove_dir(if moved.is_ok() { &there } else { &here });
    moved.is_err()
}

/// This server process (a new id at every start): a put-back marked with another id was cut off
/// by a restart, and is tidied up at the next Bin call ([`Store::undo_restoring`]).
static BOOT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| random_hex(8));

/// A put-back from the Bin that has to copy across disks: done on its own thread, without the
/// store lock, into a hidden staging name next to its target; then finished under the lock. The
/// first user of the transfer job ([`transfer::Job`]).
struct RestoreCopy {
    /// Its job id: a record in transfers.json (kind "putback"), so it shows in GET transfers.
    id: String,
    /// (bytes, files) counted, kept in the record when the job ends.
    sizes: (u64, u64),
    src: PathBuf,
    side: PathBuf,
    key: String,
    info: Value,
    folder: String,
    target: String,
    stage: PathBuf,
    /// The inode of the empty file that reserved a file's name (None for a folder).
    claim: Option<u64>,
    is_dir: bool,
}

/// A file Copy bigger than this (64 MiB) is a transfer job even on one disk.
const BIG_FILE: u64 = 64 << 20;

/// Deletes a file or folder if it is there (never following a link).
fn remove_any(p: &Path) {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => {
            let _ = fs::remove_dir_all(p);
        }
        Ok(_) => {
            let _ = fs::remove_file(p);
        }
        Err(_) => {}
    }
}

// ---------------------------------------------------------------- the store

pub struct Store {
    pub root: PathBuf,
    pub keep: usize,
    /// A folder per person at the top (sign-in on); false = one shared tree (sign-in off).
    pub spaces: bool,
}

/// The first part of a path: whose space it's in (spaces on).
/// Bytes of the regular files below `dir` (no links followed; bounded depth).
fn dir_bytes(dir: &Path, depth: u32) -> u64 {
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let Ok(m) = fs::symlink_metadata(e.path()) else { continue };
        if m.is_file() {
            n += m.len();
        } else if m.is_dir() && depth < 64 {
            n += dir_bytes(&e.path(), depth + 1);
        }
    }
    n
}

/// Free bytes on the disk holding `path` (None if it can't be told).
fn free_bytes(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c is a valid NUL-terminated path and st a valid out-pointer.
    (unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0).then(|| st.f_bavail as u64 * st.f_frsize as u64)
}

/// The size of the disk holding `path` (the "of 2 TB" under Storage).
fn total_bytes(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: c is a valid NUL-terminated path and st a valid out-pointer.
    (unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0).then(|| st.f_blocks as u64 * st.f_frsize as u64)
}

pub fn space_of(relpath: &str) -> &str {
    relpath.split('/').next().unwrap_or("")
}

type Index = BTreeMap<String, String>;

/// `<file><suffix>` beside a JSON map file.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(suffix);
    PathBuf::from(p)
}

/// The key under which a journaled map file records its generation ([`Store::append_json`]).
/// No path or id holds a NUL, and [`Store::load_json`] strips it, so no reader ever sees it.
const GEN_KEY: &str = "\u{0}gen";

/// What a journaled map's `<file>.gen` says (card 276): the generation new lines go to, and the
/// exact contents (length, hash) of the whole files this server wrote whose journals may be
/// replayed. Replaying is decided from the file's content, never from modified times (a clock
/// stepping back or a restore that loses times made the old time check drop lines).
#[derive(Clone, Debug, PartialEq)]
struct SideGen {
    generation: u64,
    trusted: Vec<(u64, u64)>,
}

/// `<file>.gen`: absent (never journaled: every file written by main, every map nobody appends
/// to), unreadable (damaged), or read.
enum Side {
    None,
    Bad,
    Some(SideGen),
}

/// Map files a read of which failed (not "missing": an I/O error, too many open files, a
/// network share reconnecting) since this server last wrote them whole. The empty map such a read
/// gives is never kept in memory, and the next whole write is checked against the file
/// ([`Store::write_json`]): card 276 re-review N1.
static READ_FAILED: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

#[cfg(test)]
thread_local! {
    /// Tests: the next read of this file fails once, as a network share blip does.
    static FAIL_READ: std::cell::RefCell<Option<(PathBuf, usize, bool)>> = const { std::cell::RefCell::new(None) };
}

/// Tests (card 334): how many times each map file was read and parsed ([`Store::load_full`]),
/// across threads (a request runs its reads on blocking threads).
#[cfg(test)]
static PARSES: std::sync::Mutex<BTreeMap<PathBuf, u64>> = std::sync::Mutex::new(BTreeMap::new());

/// Tests: how many times `path` was read and parsed so far.
#[cfg(test)]
pub(crate) fn parses_of(path: &Path) -> u64 {
    PARSES.lock().unwrap_or_else(|e| e.into_inner()).get(path).copied().unwrap_or(0)
}

/// A read of `path` failed since the last whole write: its map is not kept in memory (snap.rs).
fn read_failed(path: &Path) -> bool {
    READ_FAILED.lock().unwrap_or_else(|e| e.into_inner()).contains(path)
}

/// Tests: the next read of `path` (on this thread) fails once, as a network share blip does.
#[cfg(test)]
pub(crate) fn fail_next_read(path: &Path) {
    FAIL_READ.with(|f| *f.borrow_mut() = Some((path.to_path_buf(), 0, false)));
}

/// Tests: on this thread, the first `ok` reads of `path` work and every later one fails (a share
/// that drops out mid-request), until [`stop_failing_reads`].
#[cfg(test)]
pub(crate) fn fail_reads_after(path: &Path, ok: usize) {
    FAIL_READ.with(|f| *f.borrow_mut() = Some((path.to_path_buf(), ok, true)));
}

/// Tests: ends [`fail_reads_after`].
#[cfg(test)]
pub(crate) fn stop_failing_reads() {
    FAIL_READ.with(|f| f.borrow_mut().take());
}

#[cfg(test)]
thread_local! {
    /// Tests: the next `n` reads of this file "work" but return only its first `keep` bytes.
    static SHORT_READ: std::cell::RefCell<Option<(PathBuf, usize, usize)>> = const { std::cell::RefCell::new(None) };
}

/// Tests: on this thread, the next `n` reads of `path` return no error but only its first `keep`
/// bytes (0 = an empty read), as a share that hiccups mid-read does.
#[cfg(test)]
pub(crate) fn short_reads(path: &Path, n: usize, keep: usize) {
    SHORT_READ.with(|f| *f.borrow_mut() = Some((path.to_path_buf(), n, keep)));
}

/// `fs::read`, with the test hooks above.
fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    #[cfg(test)]
    if tests::UNREACHABLE.with(|f| f.borrow().iter().any(|p| p == path)) {
        return Err(io::Error::other("injected: unreachable (NAS hiccup)"));
    }
    #[cfg(test)]
    {
        let short = SHORT_READ.with(|f| {
            let mut f = f.borrow_mut();
            let (at, n, keep) = f.as_mut()?;
            if at != path || *n == 0 {
                return None;
            }
            *n -= 1;
            Some(*keep)
        });
        if let Some(keep) = short {
            let mut b = fs::read(path)?;
            b.truncate(keep);
            return Ok(b);
        }
        let fail = FAIL_READ.with(|f| {
            let mut f = f.borrow_mut();
            let Some((at, ok, sticky)) = f.as_mut() else { return false };
            if at != path {
                return false;
            }
            if *ok > 0 {
                *ok -= 1;
                return false;
            }
            if !*sticky {
                f.take();
            }
            true
        });
        if fail {
            return Err(io::Error::other("injected read failure"));
        }
    }
    fs::read(path)
}

/// A whole file's identity: its length and FNV-1a hash (stable across Rust versions).
fn mark(bytes: &[u8]) -> (u64, u64) {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3);
    }
    (bytes.len() as u64, h)
}

fn read_side(path: &Path) -> Side {
    let Ok(text) = fs::read_to_string(beside(path, ".gen")) else {
        return if beside(path, ".gen").exists() { Side::Bad } else { Side::None };
    };
    let mut lines = text.lines();
    let Some(generation) = lines.next().and_then(|l| l.trim().parse().ok()) else { return Side::Bad };
    let mut trusted = Vec::new();
    for l in lines.filter(|l| !l.trim().is_empty()) {
        match l.split_once(' ').and_then(|(a, b)| Some((a.parse().ok()?, u64::from_str_radix(b.trim(), 16).ok()?))) {
            Some(m) => trusted.push(m),
            None => return Side::Bad,
        }
    }
    Side::Some(SideGen { generation, trusted })
}

/// The journal generation new lines go to; `None` = never journaled (or `.gen` unreadable).
#[cfg(test)]
fn side_gen(path: &Path) -> Option<u64> {
    match read_side(path) {
        Side::Some(s) => Some(s.generation),
        _ => None,
    }
}

/// The generation a whole write of the map `data` at `path` records inside it: `None` when the
/// map is not journaled. A journaled map (card 276) records it so the file and the generation
/// whose journal it already holds change in the one rename.
fn journal_gen(path: &Path, data: &Value) -> Option<u64> {
    match read_side(path) {
        Side::Some(s) if data.is_object() => Some(s.generation),
        _ => None,
    }
}

/// The exact bytes a whole write of `data` puts on disk ([`journal_gen`] inside, if any).
fn map_bytes(journaled: Option<u64>, data: &Value) -> Vec<u8> {
    let bytes = match (journaled, data) {
        (Some(n), Value::Object(m)) => {
            let mut m = m.clone();
            m.insert(GEN_KEY.into(), json!(n + 1));
            serde_json::to_vec_pretty(&Value::Object(m))
        }
        _ => serde_json::to_vec_pretty(data),
    };
    bytes.unwrap_or_default()
}

/// Card 344 S1b: a whole write of index.json flushed to `tmp` WITHOUT the store lock (the
/// background walk), holding `bytes`. Only [`Store::write_json_with`] may rename it in.
struct Prepared {
    tmp: PathBuf,
    bytes: Vec<u8>,
}

/// One background walk per process prepares a temp at a time: the walk's own temp name is
/// never shared by two writers. Taken before the store lock, never while holding it.
static WALK_TEMP: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Card 344 S2: one timer fold per process writes its temps (`<file>.fold`) at a time. Taken
/// before the write locks, never while holding them ([`Store::fold_if_due`]).
static FOLD_TEMP: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Timer folds dropped because their file was written to during both tries (logged).
static FOLD_DROPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Card 344 S3: timer folds dropped in a row, per file, and how many may be dropped before one
/// round folds that file under the locks ([`Store::fold_one_unlocked`]).
static FOLD_IN_ROW: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, u32>>> = std::sync::LazyLock::new(Default::default);
const FOLD_MAX_DROPS: u32 = 3;

/// Card 344 S2: whole writes and journal lines of each map file so far in this process, counted
/// by [`Store::id_map_write`] (which every writer calls before writing, under the lock it holds).
static MAP_WRITES: std::sync::LazyLock<std::sync::Mutex<HashMap<PathBuf, u64>>> = std::sync::LazyLock::new(Default::default);

/// What a timer fold compares under the locks ([`Store::fold_seen`]).
type FoldSeen = (u64, Option<(u64, Option<SystemTime>)>, Option<Vec<u8>>);

fn map_writes(path: &Path) -> u64 {
    MAP_WRITES.lock().unwrap_or_else(|e| e.into_inner()).get(path).copied().unwrap_or(0)
}

/// The timer fold's rename (tests: it fails, as a crash right at it leaves things).
fn fold_rename(tmp: &Path, path: &Path) -> io::Result<()> {
    #[cfg(test)]
    if fold_unlocked_tests::FAIL_RENAME.with(|f| f.get()) {
        return Err(io::Error::other("injected: the fold's rename failed"));
    }
    fs::rename(tmp, path)
}

/// Writes `<file>.gen` (temp file flushed to disk, then renamed over).
fn write_side(path: &Path, s: &SideGen) -> io::Result<()> {
    let mut text = format!("{}\n", s.generation);
    for (len, h) in &s.trusted {
        text.push_str(&format!("{len} {h:x}\n"));
    }
    let tmp = beside(path, ".gen.tmp");
    write_synced(&tmp, text.as_bytes())?;
    fs::rename(&tmp, beside(path, ".gen")).inspect_err(|_| remove_any(&tmp))
}

/// Moves the next generation on, keeping what is trusted (tests: a crash before the rename).
#[cfg(test)]
fn set_side_gen(path: &Path, generation: u64) -> io::Result<()> {
    let trusted = match read_side(path) {
        Side::Some(s) => s.trusted,
        _ => Vec::new(),
    };
    write_side(path, &SideGen { generation, trusted })
}

#[cfg(test)]
thread_local! {
    /// Tests: the order of flushes, renames and journal removals in the last writes.
    static EVENTS: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn event(_e: &'static str) {
    #[cfg(test)]
    EVENTS.with(|v| v.borrow_mut().push(_e));
}

/// Writes `bytes` to `path` and flushes them to disk before returning (card 276: a rename of a
/// file still in the page cache can leave an empty file after a power cut).
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let done = fs::File::create(path).and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()));
    if let Err(e) = done {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    #[cfg(test)]
    index_unlocked_tests::on_sync(path);
    event("sync tmp");
    Ok(())
}

/// Flushes a folder's entries (a rename) to disk. Best effort: some network shares refuse to
/// flush a folder; that is logged once and the write goes on.
pub(crate) fn sync_dir(dir: &Path) {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    event("sync dir");
    if let Err(e) = fs::File::open(dir).and_then(|d| d.sync_all())
        && !SAID.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        eprintln!("Could not flush the folder {} to disk ({e}); carrying on without it.", dir.display());
    }
}

/// Generation `n`'s append-only journal beside a JSON map file (`<file>.add.<n>`).
fn journal_at(path: &Path, generation: u64) -> PathBuf {
    beside(path, &format!(".add.{generation}"))
}

/// Every journal beside `path`, oldest generation first.
fn journals(path: &Path) -> Vec<(u64, PathBuf)> {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return Vec::new() };
    let prefix = format!("{name}.add.");
    let Ok(dir) = fs::read_dir(path.parent().unwrap_or(Path::new("."))) else { return Vec::new() };
    let mut v: Vec<(u64, PathBuf)> =
        dir.flatten().filter_map(|e| Some((e.file_name().to_str()?.strip_prefix(&prefix)?.parse().ok()?, e.path()))).collect();
    v.sort();
    v
}

/// A journal that was not replayed is never deleted: it is renamed `<file>.skipped.<n>.<random>`
/// (kept for recovery by hand) and logged.
fn skip_journal(path: &Path, generation: u64, journal: &Path) {
    let to = beside(path, &format!(".skipped.{generation}.{}", random_hex(4)));
    match fs::rename(journal, &to) {
        Ok(()) => eprintln!("Kept {} as {} (its lines were not read: the file beside it changed).", journal.display(), to.display()),
        Err(e) => eprintln!("Could not set aside {}: {e}", journal.display()),
    }
}

/// A map file as [`Store::load_json`] reads it, and what that read relied on.
struct Loaded {
    map: Map<String, Value>,
    /// The whole file's bytes (or the `.tmp` it was recovered from).
    bytes: Vec<u8>,
    /// Its journals may be replayed (`.gen` vouches for exactly these bytes).
    trusted: bool,
    /// The newest generation that may be replayed.
    upper: u64,
    /// Damaged with journals beside it: nothing may be written over it.
    refused: bool,
}

/// Map files that are damaged while journals (or `.gen`, or a `.tmp`) lie beside them: no
/// whole write goes over them until someone mends the file ([`Store::load_json`] logs it).
static REFUSED: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());
/// The file stamp at which this server last checked a journaled file against its `.gen`, so an
/// append costs a `stat`, not a read of the whole file ([`Store::append_json`]).
static CHECKED: std::sync::Mutex<BTreeMap<PathBuf, (u64, Option<SystemTime>)>> = std::sync::Mutex::new(BTreeMap::new());
/// Meta folders whose server is stopping: after the last fold, a line is written whole instead.
static STOPPED: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

fn file_stamp(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()))
}

/// The journal new lines go to now.
#[cfg(test)]
fn journal_of(path: &Path) -> PathBuf {
    journal_at(path, side_gen(path).unwrap_or(0))
}

/// Where a Bin item goes back to ([`Store::back_target`]).
pub(crate) enum Back {
    /// This path (name reserved); the item is moved there by [`Store::move_back`].
    To(String),
    /// Its folder is on another disk: copied back ([`Store::restore_by_copy`]) into this folder,
    /// from this original path.
    Copy(String, String),
}

/// Items per lock hold when many go to the Bin at once (card 189): bin.json, index.json and
/// folders.json are each saved once per chunk.
const BIN_CHUNK: usize = 200;

/// The folders above a relative path, nearest first ("a/b/c" -> "a/b", "a").
fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.char_indices().rev().filter(|&(_, c)| c == '/').map(move |(i, _)| &path[..i])
}

/// Most entries one extra-folder listing or search reads.
pub const LAZY_VISIT: usize = 10_000;
/// A search below an extra folder reads names only (no stat), so it may look further.
pub const LAZY_SEARCH_VISIT: usize = 100_000;
/// Most matches one search inside an extra folder returns.
pub const LAZY_HITS: usize = 200;

/// `<account>/starbase-mounts`: where an account's extra folders are mounted.
fn is_mounts_dir(here: &str, name: &str) -> bool {
    name == crate::mounts::DIRECTORY && !here.is_empty() && !here.contains('/')
}

impl Store {
    pub fn meta(&self) -> PathBuf {
        self.root.join(".starsheets")
    }
    fn index_path(&self) -> PathBuf {
        self.meta().join("index.json")
    }
    fn bin_index_path(&self) -> PathBuf {
        self.meta().join("bin.json")
    }
    fn versions(&self) -> PathBuf {
        self.meta().join("versions")
    }
    fn folders_path(&self) -> PathBuf {
        self.meta().join("folders.json")
    }
    /// "Missing since" times ({"f:<file id>"|"d:<folder id>": secs}) of ids held back because
    /// a folder above them suddenly lists empty ([`Self::held_missing`]).
    fn missing_path(&self) -> PathBuf {
        self.meta().join("missing.json")
    }
    /// The bin for `space` ("" = the shared one, without spaces).
    fn bin(&self, space: &str) -> PathBuf {
        if self.spaces && !space.is_empty() { self.full(space).join(".bin") } else { self.root.join(".bin") }
    }
    fn bin_key(&self, space: &str, name: &str) -> String {
        if self.spaces && !space.is_empty() { format!("{space}/{name}") } else { name.to_string() }
    }
    /// Where something at `relpath` goes when binned (relative to the files folder): inside a
    /// server folder, the account's own folder in that share's hidden Bin
    /// (`<share>/.starbase-bin/<account>`, same disk; one share mounted for two accounts keeps
    /// them apart); otherwise its owner's bin.
    fn bin_rel_for(&self, relpath: &str) -> String {
        let space = if self.spaces { space_of(relpath) } else { "" };
        match share_of(relpath) {
            Some(share) if self.spaces => format!("{share}/{SHARE_BIN}/{space}"),
            _ if self.spaces && !space.is_empty() => format!("{space}/.bin"),
            _ => ".bin".into(),
        }
    }
    /// The bin folder `rel_bin`, made if missing, refused if any part of it is a link.
    fn plain_bin(&self, rel_bin: &str) -> io::Result<PathBuf> {
        let bin = self.full(rel_bin);
        fs::create_dir_all(&bin)?;
        if !self.plain_dir(&bin) {
            return Err(io::Error::other("the Bin folder there isn't a plain folder"));
        }
        Ok(bin)
    }
    /// `dir` is inside the store, a folder, and no part of it from the store's root on is a link
    /// (or `..`). Every bin the Bin page or the hourly job reads must pass this.
    fn plain_dir(&self, dir: &Path) -> bool {
        plain_under(&self.root, dir)
    }
    /// `space` (from a folder listing or a Bin record key) is a plain account folder: not empty,
    /// not hidden, no `/` or `..`, and a real folder, not a link.
    pub(crate) fn plain_space(&self, space: &str) -> bool {
        !space.is_empty() && !space.starts_with('.') && !space.contains('/') && !space.contains("..") && self.plain_dir(&self.root.join(space))
    }
    /// Lists a bin folder: `Ok(None)` when it isn't there, `Err` when it is there but can't be
    /// read (no permission, a disk or share error): such a bin is unavailable, never empty.
    fn list_bin(dir: &Path) -> io::Result<Option<Vec<fs::DirEntry>>> {
        #[cfg(test)]
        while HANGING.lock().unwrap_or_else(|e| e.into_inner()).contains(dir) {
            HANG_ENTERED.lock().unwrap_or_else(|e| e.into_inner()).insert(dir.to_path_buf());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        #[cfg(test)]
        if UNLISTABLE.lock().unwrap_or_else(|e| e.into_inner()).contains(dir) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        match fs::read_dir(dir) {
            Ok(rd) => rd.collect::<io::Result<Vec<_>>>().map(Some),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(None),
            Err(e) => Err(e),
        }
    }
    /// Every bin folder of `space`: its own, then its folder in each of its server folders' hidden
    /// Bins (never through a link). The Bin page lists them together.
    fn bins_of(&self, space: &str) -> Vec<PathBuf> {
        if self.spaces && !self.plain_space(space) {
            return Vec::new();
        }
        let mut out = vec![self.bin(space)];
        if self.spaces && !space.is_empty() {
            let mut shares: Vec<PathBuf> = fs::read_dir(self.full(&crate::mounts::account_mount_dir(space)))
                .map(|rd| {
                    rd.flatten()
                        .map(|e| e.path().join(SHARE_BIN))
                        .filter(|b| fs::symlink_metadata(b).is_ok_and(|m| m.is_dir()))
                        .map(|b| b.join(space))
                        .filter(|b| fs::symlink_metadata(b).is_ok_and(|m| m.is_dir()))
                        .collect()
                })
                .unwrap_or_default();
            shares.sort();
            out.extend(shares);
        }
        // A bin that is a link, or sits behind one, is never read (nothing there is dated or deleted).
        out.retain(|b| self.plain_dir(b));
        out
    }
    /// Lists every bin of `space` WITHOUT the store lock (the hourly job; the Bin page under it):
    /// the same bins as [`Self::bins_of`], but each server folder is checked and listed on its own
    /// thread with a time limit ([`LIST_TIMEOUT`]), so a hung or slow share (an SMB/CIFS mount that
    /// stopped answering) is skipped as unavailable instead of freezing the caller. A share still
    /// hung from an earlier run is not tried again until that listing returns.
    pub(crate) fn list_space_bins(&self, space: &str) -> BinListing {
        let mut out = BinListing::default();
        if self.spaces && !self.plain_space(space) {
            return out;
        }
        let mut candidates = vec![self.bin(space)];
        if self.spaces && !space.is_empty() {
            // The account's mount folder: one entry per server folder (reading it doesn't enter the shares).
            let mounts = self.full(&crate::mounts::account_mount_dir(space));
            let space_ = space.to_string();
            match timed(&mounts.clone(), move || -> Vec<PathBuf> {
                let mut v: Vec<PathBuf> =
                    fs::read_dir(&mounts).map(|rd| rd.flatten().map(|e| e.path().join(SHARE_BIN).join(&space_)).collect()).unwrap_or_default();
                v.sort();
                v
            }) {
                Some(v) => candidates.extend(v),
                None => out.unavailable.push((self.full(&crate::mounts::account_mount_dir(space)), "timed out".into())),
            }
        }
        for dir in candidates {
            let root = self.root.clone();
            let d = dir.clone();
            let got = timed(&dir, move || -> io::Result<Option<Vec<(String, u64)>>> {
                // A bin that is a link, or sits behind one, is never read.
                if !plain_under(&root, &d) {
                    return Ok(None);
                }
                // The inode from lstat, the same call the purge's re-check under the lock makes:
                // never the listing's d_ino, which a CIFS share mounted without serverino reports
                // differently (its items would never match, and never be cleaned).
                Ok(Self::list_bin(&d)?.map(|l| l.into_iter().map(|e| (e.file_name().to_string_lossy().into_owned(), item_ino(&e.path()))).collect()))
            });
            match got {
                None => {
                    eprintln!("bin: {} didn't answer in {}s; skipped as unavailable", dir.display(), LIST_TIMEOUT.as_secs());
                    out.unavailable.push((dir, "timed out".into()));
                }
                Some(Err(e)) => {
                    // There but unreadable (permissions, a share's disk error): unavailable, not
                    // empty. Its records stay and nothing in it is touched.
                    eprintln!("bin: {} can't be read ({e}); its records are kept", dir.display());
                    out.unavailable.push((dir, e.to_string()));
                }
                Some(Ok(None)) => {}
                Some(Ok(Some(entries))) => {
                    for (n, ino) in entries {
                        if n.starts_with(".purging-") {
                            out.tombs.push(dir.join(&n));
                        } else if !n.starts_with('.') {
                            out.where_.entry(n).or_insert_with(|| (dir.clone(), ino));
                        }
                    }
                    out.listed.insert(dir);
                }
            }
        }
        out
    }
    /// `name` can't be used in `bin`: something is there, or a record of `space` has it (names are
    /// unique across a space's bins; decided without listing its other bins).
    fn name_taken(&self, space: &str, bin: &Path, name: &str, bins: &Map<String, Value>) -> bool {
        bins.contains_key(&self.bin_key(space, name)) || fs::symlink_metadata(bin.join(name)).is_ok()
    }
    /// The bin folder a record's item is in (records from before they said: the space's own).
    fn record_bin(&self, space: &str, info: &Value) -> PathBuf {
        info.get("bin").and_then(Value::as_str).map_or_else(|| self.bin(space), |b| self.full(b))
    }
    /// Clears an interrupted put-back's marker: the hidden staging copy goes (on its own thread),
    /// and the empty file that reserved the name, if it is still that same empty file.
    fn undo_restoring(&self, info: &mut Value) {
        use std::os::unix::fs::MetadataExt;
        if let Some(stage) = info.get("stage").and_then(Value::as_str) {
            let stage = self.full(stage);
            std::thread::spawn(move || {
                remove_any(&sidecar_of(&stage));
                remove_any(&stage);
            });
        }
        if let (Some(t), Some(ino)) = (info.get("restoring").and_then(Value::as_str), info.get("claim").and_then(Value::as_u64)) {
            let dst = self.full(t);
            if fs::symlink_metadata(&dst).is_ok_and(|m| m.is_file() && m.len() == 0 && m.ino() == ino) {
                let _ = fs::remove_file(&dst);
            }
        }
        if let Value::Object(m) = info {
            for k in ["restoring", "boot", "stage", "claim"] {
                m.remove(k);
            }
        }
    }

    pub fn full(&self, relpath: &str) -> PathBuf {
        let mut p = self.root.clone();
        if !relpath.is_empty() {
            p.extend(relpath.split('/'));
        }
        p
    }

    pub fn load_json(&self, path: &Path) -> Map<String, Value> {
        self.load_full(path).map
    }

    /// [`Self::load_json`] from memory while the file is unchanged (card 334: the account list
    /// was read and parsed up to 4-5 times per request). The copy is trusted only while the file
    /// has the size and time it had when read AND this server has written nothing to it since
    /// (every whole write and journal line moves the stamp, snap.rs), so an account, role or
    /// sign-up change, by Starbase or by hand, is read on the very next call. A read that failed
    /// or was refused is never kept.
    pub(crate) fn load_json_kept(&self, path: &Path) -> std::sync::Arc<Map<String, Value>> {
        snap::DOCS.get_if(path, || {
            let loaded = self.load_full(path);
            let keep = !loaded.refused;
            (loaded.map, keep)
        })
    }

    /// [`Self::load_json`] for a read-change-write: a read that fails (anything but "missing") or a
    /// file refused as damaged with journals beside it is an error, never an empty map, so the
    /// caller writes nothing over it (card 142 slice 0 review).
    pub(crate) fn try_load_json(&self, path: &Path) -> io::Result<Map<String, Value>> {
        self.try_load_json_with_bytes(path).map(|(map, _)| map)
    }

    /// [`Self::try_load_json`] plus the exact bytes the map was read from (the file, or the `.tmp`
    /// it was recovered from), so a caller can check the very read it edits: a separate read
    /// could differ (card 142 slice 0 review round 3).
    pub(crate) fn try_load_json_with_bytes(&self, path: &Path) -> io::Result<(Map<String, Value>, Vec<u8>)> {
        let loaded = self.load_full(path);
        if loaded.refused {
            return Err(io::Error::other(format!("{} could not be read; not writing over it", path.display())));
        }
        Ok((loaded.map, loaded.bytes))
    }

    /// Reads a map file and replays the journal lines added since it was last written whole
    /// ([`Self::append_json`]), when `<file>.gen` vouches for the file's exact content: a file
    /// put back by hand or written by an older version is read alone (the file wins, so a line is
    /// never replayed over a value someone changed since). A file a crash left empty or cut off
    /// is read from its flushed `.tmp`; failing that, with journals beside it, it is refused
    /// (logged, and no whole write may go over it), never read as an empty map.
    fn load_full(&self, path: &Path) -> Loaded {
        #[cfg(test)]
        {
            *PARSES.lock().unwrap_or_else(|e| e.into_inner()).entry(path.to_path_buf()).or_insert(0) += 1;
        }
        let parse = |b: &[u8]| match serde_json::from_slice::<Value>(b) {
            Ok(Value::Object(m)) => Some(m),
            _ => None,
        };
        let exists = fs::symlink_metadata(path).is_ok();
        let failed = |why: &io::Error| {
            eprintln!("Could not read {} ({why}): treated as unreadable, not as empty.", path.display());
            READ_FAILED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf());
            // A copy stamped before this read no longer matches: the empty map is never kept.
            snap::changed(path);
            Loaded { map: Map::new(), bytes: Vec::new(), trusted: false, upper: 0, refused: true }
        };
        let mut bytes = match read_file(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return failed(&e),
        };
        let mut map = parse(&bytes);
        let side = read_side(path);
        let journaled = !matches!(side, Side::None);
        if (map.is_none() || !exists)
            && journaled
            && let Ok(t) = fs::read(beside(path, ".tmp"))
            && let Some(m) = parse(&t)
        {
            eprintln!("{} is missing or damaged: read from its last whole write ({}.tmp).", path.display(), path.display());
            (bytes, map) = (t, Some(m));
        }
        let damaged = map.is_none() && exists;
        if damaged && (journaled || !journals(path).is_empty()) {
            eprintln!(
                "REFUSING {}: it is empty or damaged and journal lines lie beside it. Nothing is written over it until it is mended by hand.",
                path.display()
            );
            REFUSED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf());
            snap::changed(path);
            return Loaded { map: Map::new(), bytes, trusted: false, upper: 0, refused: true };
        }
        REFUSED.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
        let mut map = map.unwrap_or_default();
        let had_gen = map.contains_key(GEN_KEY);
        let file_gen = map.remove(GEN_KEY).and_then(|v| v.as_u64()).unwrap_or(0);
        let (trusted, upper) = match &side {
            Side::Some(s) => (s.trusted.contains(&mark(&bytes)), s.generation),
            // `.gen` unreadable: a file this server wrote (it carries a generation) still names
            // the journals that came after it.
            Side::Bad => (had_gen, u64::MAX),
            Side::None => (false, 0),
        };
        if trusted {
            for (g, j) in journals(path) {
                if g < file_gen || g > upper {
                    continue;
                }
                let j = match read_file(&j) {
                    Ok(j) => j,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return failed(&e),
                };
                for line in j.split(|b| *b == b'\n') {
                    // A line cut short by a crash mid-write is skipped; the next line starts clean.
                    if let Ok(Value::Array(kv)) = serde_json::from_slice::<Value>(line)
                        && let [Value::String(k), v] = kv.as_slice()
                    {
                        map.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        Loaded { map, bytes, trusted, upper, refused: false }
    }

    /// After a whole write of `path` (now holding every line `old` replayed): the journals the
    /// old file vouched for go; any other is set aside ([`skip_journal`]), never deleted.
    fn settle_journals(path: &Path, old: &Loaded, below: u64) {
        let mut gone = false;
        for (g, j) in journals(path) {
            if g >= below {
                continue;
            }
            if old.trusted && g <= old.upper {
                remove_any(&j);
                gone = true;
            } else {
                skip_journal(path, g, &j);
            }
        }
        if gone {
            event("remove journals");
        }
    }

    /// Makes sure `.gen` vouches for the file as it is now and returns the generation lines go
    /// to. Costs a `stat` when nothing changed. When `.gen` is missing or unreadable, or the file
    /// was changed by something else (a restore, an older version), whatever [`Self::load_full`]
    /// replays now is folded into the file first, and journals it would not replay are set aside.
    fn ensure_journal(&self, path: &Path) -> io::Result<u64> {
        let side = read_side(path);
        let now = file_stamp(path);
        if let Side::Some(s) = &side
            && CHECKED.lock().unwrap_or_else(|e| e.into_inner()).get(path) == Some(&now.unwrap_or_default())
            && now.is_some()
        {
            return Ok(s.generation);
        }
        if let Side::Some(s) = &side
            && s.trusted.contains(&mark(&fs::read(path).unwrap_or_default()))
            && !REFUSED.lock().unwrap_or_else(|e| e.into_inner()).contains(path)
        {
            if let Some(st) = now {
                CHECKED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf(), st);
            }
            return Ok(s.generation);
        }
        let old = self.load_full(path);
        if old.refused {
            return Err(io::Error::other(format!("{} is damaged; refusing to add to it", path.display())));
        }
        let old_side = match &side {
            Side::Some(s) => Some(s.generation),
            _ => None,
        };
        let js = journals(path);
        let file_gen = serde_json::from_slice::<Value>(&old.bytes).ok().and_then(|v| v.get(GEN_KEY)?.as_u64()).unwrap_or(0);
        let next = [Some(file_gen), old_side.map(|g| g + 1), js.last().map(|(g, _)| g + 1)].into_iter().flatten().max().unwrap_or(0);
        let mut bytes = old.bytes.clone();
        if old.trusted && !js.is_empty() {
            // Fold first: the lines it replays go into the file before any journal moves.
            bytes = serde_json::to_vec_pretty(&Value::Object(old.map.clone()))?;
            self.id_map_write(path);
            let tmp = beside(path, ".tmp");
            write_synced(&tmp, &bytes)?;
            snap::forget(path);
            fs::rename(&tmp, path).inspect_err(|_| remove_any(&tmp))?;
            sync_dir(&self.meta());
            snap::changed(path);
        }
        Self::settle_journals(path, &old, u64::MAX);
        write_side(path, &SideGen { generation: next, trusted: vec![mark(&bytes)] })?;
        sync_dir(&self.meta());
        if let Some(st) = file_stamp(path) {
            CHECKED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf(), st);
        }
        Ok(next)
    }

    /// Adds `key: value` to the map saved at `path` by appending one short line to the journal
    /// beside it (`<file>.add.<generation>`), instead of reading, parsing and rewriting the whole
    /// file (card 276: every upload rewrote the 2 MB id list and the 3 MB changed.json in a big
    /// library). [`Self::load_json`] reads the journal back; the next whole write folds it in,
    /// starts the next generation and removes it.
    /// Returns true once the journal holds [`FOLD_LINES`] lines: the caller then writes the whole
    /// map. Lines older than [`FOLD_AGE`] are folded in by [`Self::fold_if_due`] (a timer).
    /// Once the server is stopping ([`Self::fold_journals_at_stop`]) the line is written whole.
    pub(crate) fn append_json(&self, path: &Path, key: &str, value: &Value) -> io::Result<bool> {
        use std::io::Write;
        self.id_map_write(path);
        fs::create_dir_all(self.meta())?;
        if STOPPED.lock().unwrap_or_else(|e| e.into_inner()).contains(&self.meta()) {
            let mut m = self.load_json(path);
            m.insert(key.to_string(), value.clone());
            self.write_json(path, &Value::Object(m))?;
            return Ok(false);
        }
        // The line starts with a newline: a line a crash cut short is ended before this one.
        let mut line = b"\n".to_vec();
        line.extend(serde_json::to_vec(&json!([key, value]))?);
        let generation = self.ensure_journal(path)?;
        let mut f = fs::OpenOptions::new().create(true).append(true).open(journal_at(path, generation))?;
        f.write_all(&line)?;
        // After the line is written: a copy read before it no longer matches (snap.rs).
        snap::changed(path);
        // Bounded window (card 276 review): a crash then a rollback to an older version, which
        // reads the file alone, misses at most FOLD_LINES lines or FOLD_AGE of them.
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let p = pending.entry(path.to_path_buf()).or_insert((0, std::time::Instant::now()));
        p.0 += 1;
        Ok(p.0 >= FOLD_LINES)
    }

    pub fn save_json(&self, path: &Path, data: &Value) -> io::Result<()> {
        self.save_json_with(path, data, None)
    }

    /// [`Self::save_json`] that may rename a temp the background walk flushed before taking the
    /// store lock ([`Self::write_json_with`]).
    fn save_json_with(&self, path: &Path, data: &Value, pre: Option<Prepared>) -> io::Result<()> {
        self.write_json_with(path, data, pre)?;
        #[cfg(test)]
        SAVES.with(|c| c.set(c.get() + 1));
        // After the rename: a view built between a bump and the rename would hold the old file.
        crate::sharing::bump_access_gen(&self.root);
        Ok(())
    }

    /// [`Self::save_json`] for a file that decides nobody's view (sessions: every sign-in, sign-out
    /// and renewal writes one): the permission count stays put, so signing in does not make every
    /// kept photo list start again (card 188).
    pub fn save_json_unrelated(&self, path: &Path, data: &Value) -> io::Result<()> {
        self.write_json(path, data)
    }

    /// Card 344 S1 (data review r1 MUST): every write of an id map (file ids, folder ids, held
    /// ids and its copy) moves [`Self::ids_gen`], whoever writes it, so the background walk never
    /// applies a merge one of them overtook. Called by every writer of a whole file or a journal
    /// line ([`Self::write_json`], [`Self::append_json`], the fold before a journal starts), so a
    /// caller that writes an id map straight through `save_json` (`spaces::rewrite_paths` on an
    /// account removal or the first-owner move) cannot forget it. Before the write: the count is
    /// read under the store lock, where these writes are.
    fn id_map_write(&self, path: &Path) {
        // Card 344 S2: every map file's own count, for the timer fold ([`Self::fold_one_unlocked`]).
        *MAP_WRITES.lock().unwrap_or_else(|e| e.into_inner()).entry(path.to_path_buf()).or_default() += 1;
        if [self.index_path(), self.folders_path(), self.missing_path(), self.missing_bak_path()].iter().any(|p| p == path) {
            self.ids_written();
        }
    }

    fn write_json(&self, path: &Path, data: &Value) -> io::Result<()> {
        self.write_json_with(path, data, None)
    }

    /// Card 344 S1b: `pre` is a temp already flushed WITHOUT the store lock
    /// ([`Self::prepare_walk_index`]). It is renamed in only if it holds exactly the bytes this
    /// write works out now, under the lock (same generation, same held-id clashes, same map);
    /// otherwise it is thrown away and the file is written here as always. Every other step (the
    /// refusals, `.gen`, the rename, the journals) is the same either way.
    fn write_json_with(&self, path: &Path, data: &Value, pre: Option<Prepared>) -> io::Result<()> {
        self.id_map_write(path);
        fs::create_dir_all(self.meta())?;
        // Refused earlier: only once it reads cleanly again (mended by hand). The copy in memory
        // is dropped, so the caller's next try starts from the file.
        if REFUSED.lock().unwrap_or_else(|e| e.into_inner()).contains(path) && self.load_full(path).refused {
            snap::forget(path);
            return Err(io::Error::other(format!("{} is damaged with journal lines beside it; refusing to overwrite it", path.display())));
        }
        // A read of it failed since the last whole write: `data` may have been built from the
        // empty map that read gave. The file must read now, and a map may not shrink below half.
        if READ_FAILED.lock().unwrap_or_else(|e| e.into_inner()).remove(path) {
            snap::forget(path);
            let now = self.load_full(path);
            if now.refused {
                return Err(io::Error::other(format!("{} could not be read; not writing over it", path.display())));
            }
            if let Value::Object(m) = data
                && m.len() < now.map.len() / 2
            {
                return Err(io::Error::other(format!(
                    "refusing to shrink {} from {} to {} entries right after a failed read",
                    path.display(),
                    now.map.len(),
                    m.len()
                )));
            }
        }
        let journaled = journal_gen(path, data);
        let old = journaled.map(|_| self.load_full(path));
        if old.as_ref().is_some_and(|o| o.refused) {
            return Err(io::Error::other(format!("{} is damaged with journal lines beside it; refusing to overwrite it", path.display())));
        }
        let bytes = map_bytes(journaled, data);
        let tmp = match pre {
            // Flushed before the lock was taken, and exactly what is written now.
            Some(p) if p.bytes == bytes => p.tmp,
            other => {
                if let Some(p) = other {
                    remove_any(&p.tmp);
                }
                let tmp = beside(path, ".tmp");
                write_synced(&tmp, &bytes)?;
                tmp
            }
        };
        // From here an error leaves no `.tmp` behind (a later load could take it for a whole
        // write a crash cut off).
        let undo = |e: io::Error| {
            remove_any(&tmp);
            e
        };
        // Lines from now on go to generation n+1, and `.gen` vouches for both the old file and
        // the new one ([`Self::load_full`] replays from either's generation on), so a crash
        // between here and the rename loses no line.
        if let (Some(n), Some(o)) = (journaled, &old) {
            let mut trusted = Vec::new();
            if o.trusted {
                trusted.push(mark(&o.bytes));
            }
            trusted.push(mark(&bytes));
            write_side(path, &SideGen { generation: n + 1, trusted }).map_err(undo)?;
        }
        // Every saved setting (shares, Locked, extra folders, accounts, the id maps) may change
        // what someone may see: cached permission views built before it are not used again.
        snap::forget(path);
        fs::rename(&tmp, path).map_err(undo)?;
        event("rename");
        // The rename is on disk before any journal goes.
        sync_dir(&self.meta());
        snap::changed(path);
        // The file now holds every line the old file's journals had. A crash before they are
        // removed leaves them on disk but unread: the file's generation is newer.
        if let (Some(n), Some(o)) = (journaled, &old) {
            #[cfg(test)]
            if CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.get()) {
                return Ok(());
            }
            Self::settle_journals(path, o, n + 1);
            write_side(path, &SideGen { generation: n + 1, trusted: vec![mark(&bytes)] })?;
            if let Some(st) = file_stamp(path) {
                CHECKED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf(), st);
            }
            PENDING.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
        }
        Ok(())
    }

    /// Folds every journal into its file and leaves the file exactly as a server without
    /// journals writes it (no generation inside, no `.gen`, no `.add.*`). Run at start and on a
    /// clean stop (card 276), so an older version put back after a stop reads every entry.
    /// Callers hold [`LOCK`] and [`crate::spaces::CHANGED_LOCK`] (or nothing else runs yet).
    /// Atomic: the whole map goes to a flushed `<file>.tmp` and is renamed over the file; the
    /// journals go after the rename is on disk (a crash in between leaves a file `.gen` does not
    /// vouch for, so they are not replayed, and are set aside, not deleted).
    pub fn fold_journals(&self) -> io::Result<usize> {
        let mut folded = 0;
        for path in self.journaled_files() {
            let old = self.load_full(&path);
            if old.refused {
                eprintln!("Not folding {}: it is damaged (see above).", path.display());
                continue;
            }
            let tmp = beside(&path, ".tmp");
            write_synced(&tmp, &serde_json::to_vec_pretty(&Value::Object(old.map.clone()))?)?;
            if self.fold_commit(&path, &tmp, &old)? {
                folded += 1;
            }
        }
        Ok(folded)
    }

    /// The map files with a journal record (`<file>.gen`) in this store's meta folder.
    fn journaled_files(&self) -> Vec<PathBuf> {
        let Ok(dir) = fs::read_dir(self.meta()) else { return Vec::new() };
        dir.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".gen")).map(|b| self.meta().join(b))).collect()
    }

    /// A fold's last steps, under both write locks: `tmp` (flushed, holding every line `old`
    /// read) renamed over `path`, the rename flushed, and only then the journals `old` read and
    /// `.gen` removed. False when a test's crash point stopped it before the journals went.
    fn fold_commit(&self, path: &Path, tmp: &Path, old: &Loaded) -> io::Result<bool> {
        let settle = || Self::settle_journals(path, old, u64::MAX);
        snap::forget(path);
        fold_rename(tmp, path).inspect_err(|_| remove_any(tmp))?;
        sync_dir(&self.meta());
        snap::changed(path);
        #[cfg(test)]
        if CRASH_BEFORE_JOURNAL_DELETE.with(|c| c.get()) {
            return Ok(false);
        }
        settle();
        remove_any(&beside(path, ".gen"));
        CHECKED.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
        PENDING.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
        Ok(true)
    }

    /// What the timer fold compares under both write locks: the writes to `path` so far (every
    /// whole write and journal line, [`Self::id_map_write`]), its size and time, and its `.gen`
    /// record. `None` = could not be read (not "absent"): the fold is not used.
    fn fold_seen(&self, path: &Path) -> Option<FoldSeen> {
        let stamp = match fs::metadata(path) {
            Ok(m) => Some((m.len(), m.modified().ok())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(_) => return None,
        };
        let side = match fs::read(beside(path, ".gen")) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(_) => return None,
        };
        Some((map_writes(path), stamp, side))
    }

    /// Card 344 S2: folds `path`'s journal WITHOUT the store lock for the slow part. Under both
    /// write locks: what [`Self::fold_seen`] says. No lock: the file and its journals read, the
    /// whole map written to `<file>.fold` and flushed. Under both locks again: only if nothing
    /// wrote the file or a line to it since (same count, size, time, `.gen`), the rename and the
    /// journal clean-up ([`Self::fold_commit`]). Otherwise the temp goes and the fold is done
    /// once more; overtaken again = this round is dropped (logged): the lines stay in the journal,
    /// read as always, and the next tick folds them. Callers hold [`FOLD_TEMP`] and no lock.
    ///
    /// Card 344 S3 (from the #1205 review): after [`FOLD_MAX_DROPS`] dropped rounds in a row for
    /// this file (written to all the time), the next round folds it under the locks the old way,
    /// so its journal never grows for ever; then the count starts again.
    fn fold_one_unlocked(&self, path: &Path, lock: &crate::lockstat::TimedMutex) -> io::Result<bool> {
        let locks = || (lock.lock().unwrap_or_else(|e| e.into_inner()), crate::spaces::CHANGED_LOCK.lock().unwrap_or_else(|e| e.into_inner()));
        let tmp = beside(path, ".fold");
        let in_row = |set: Option<u32>| {
            let mut all = FOLD_IN_ROW.lock().unwrap_or_else(|e| e.into_inner());
            let n = all.entry(path.to_path_buf()).or_default();
            *n = set.unwrap_or(*n);
            *n
        };
        if in_row(None) >= FOLD_MAX_DROPS {
            in_row(Some(0));
            eprintln!("journal fold: {} was dropped {FOLD_MAX_DROPS} rounds in a row; this one runs under the locks", path.display());
            let _l = locks();
            let old = self.load_full(path);
            if old.refused {
                eprintln!("Not folding {}: it is damaged (see above).", path.display());
                return Ok(false);
            }
            write_synced(&tmp, &serde_json::to_vec_pretty(&Value::Object(old.map.clone()))?)?;
            return self.fold_commit(path, &tmp, &old);
        }
        for _ in 0..2 {
            let seen = {
                let _l = locks();
                self.fold_seen(path)
            };
            let old = self.load_full(path);
            if old.refused {
                eprintln!("Not folding {}: it is damaged (see above).", path.display());
                return Ok(false);
            }
            write_synced(&tmp, &serde_json::to_vec_pretty(&Value::Object(old.map.clone()))?)?;
            #[cfg(test)]
            fold_unlocked_tests::mid_fold(path);
            let _l = locks();
            let same = seen.is_some() && self.fold_seen(path) == seen;
            if !same {
                // Never renamed over a newer state: the temp goes with this read.
                remove_any(&tmp);
                continue;
            }
            in_row(Some(0));
            return self.fold_commit(path, &tmp, &old);
        }
        in_row(Some(in_row(None) + 1));
        let n = FOLD_DROPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        eprintln!("journal fold: {} was written to during both tries; this round is dropped ({n} so far)", path.display());
        Ok(false)
    }

    /// The last fold on a clean stop: background writers (live edits, photo exports) may still
    /// add lines afterwards; from here on each is written whole in the plain format instead
    /// ([`Self::append_json`]), so the folder stays as an older version reads it.
    /// Callers hold [`LOCK`] and [`crate::spaces::CHANGED_LOCK`].
    pub fn fold_journals_at_stop(&self) -> io::Result<usize> {
        STOPPED.lock().unwrap_or_else(|e| e.into_inner()).insert(self.meta());
        self.fold_journals()
    }

    /// The timer half of the bounded window: when any of this store's journals has held a line
    /// for `age`, folds every journal in, the slow part without the write locks (card 344 S2,
    /// [`Self::fold_one_unlocked`]). The server calls it every few seconds with [`FOLD_AGE`].
    /// Returns the files folded.
    pub fn fold_if_due(&self, age: std::time::Duration) -> io::Result<usize> {
        self.fold_if_due_with(age, &LOCK)
    }

    /// [`Self::fold_if_due`] with `lock` as the store lock (tests pass their own).
    pub(crate) fn fold_if_due_with(&self, age: std::time::Duration, lock: &crate::lockstat::TimedMutex) -> io::Result<usize> {
        let meta = self.meta();
        let due = PENDING.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(p, (_, t))| p.starts_with(&meta) && t.elapsed() >= age);
        if !due {
            return Ok(0);
        }
        // One fold's temps at a time (taken before the locks, never while holding them).
        let _fold = FOLD_TEMP.lock().unwrap_or_else(|e| e.into_inner());
        let mut folded = 0;
        for path in self.journaled_files() {
            if self.fold_one_unlocked(&path, lock)? {
                folded += 1;
            }
        }
        Ok(folded)
    }

    fn read_ids(&self, path: &Path) -> Index {
        self.load_json(path).into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect()
    }

    pub(crate) fn load_index(&self) -> Index {
        (*self.raw_index()).clone()
    }

    /// Tests: where the saved index puts `id`, without the re-listing [`Self::path_of`] falls
    /// back on.
    #[cfg(test)]
    pub(crate) fn indexed(&self, id: &str) -> Option<String> {
        self.load_index().get(id).cloned()
    }

    /// Every write of the file ids goes through here: a held id at a path another id now has
    /// (an upload, a new file, a move, copy or restore into it) is dropped first (card 177 r3).
    fn save_index(&self, index: &Index) -> io::Result<()> {
        self.save_index_with(index, None)
    }

    /// [`Self::save_index`] that may rename the background walk's flushed temp
    /// ([`Self::prepare_walk_index`]) if it holds exactly what is written now.
    fn save_index_with(&self, index: &Index, pre: Option<Prepared>) -> io::Result<()> {
        self.ids_written();
        let path = self.index_path();
        let index = self.drop_held_clashes(index, 'f')?;
        self.save_json_with(&path, &json!(&*index), pre)?;
        snap::put(&path, index.into_owned());
        Ok(())
    }

    /// Card 177 (data review r3 must 1): `ids` without the held ids (`kind` 'f'/'d') whose path
    /// another, live id now has, so one path never has two ids. Their missing.json keys stay
    /// until the next full walk clears them ([`Self::held_missing`]): a caller that saves an
    /// older copy again only brings back an id that is still held, so it still never resolves.
    /// While missing.json cannot be read (review r2 MUST 1: then every id may be held) a write
    /// that would drop a held id is REFUSED: dropping nothing would leave two ids at one path,
    /// and dropping would act on a record nobody could read.
    fn drop_held_clashes<'a>(&self, ids: &'a Index, kind: char) -> io::Result<std::borrow::Cow<'a, Index>> {
        let held = self.held_keys();
        let is_held = |id: &str| held.contains_key(&format!("{kind}:{id}"));
        if !ids.keys().any(|id| is_held(id)) {
            return Ok(std::borrow::Cow::Borrowed(ids));
        }
        let live: BTreeSet<&str> = ids.iter().filter(|(id, _)| !is_held(id)).map(|(_, p)| p.as_str()).collect();
        if !ids.iter().any(|(id, p)| is_held(id) && live.contains(p.as_str())) {
            return Ok(std::borrow::Cow::Borrowed(ids));
        }
        if read_failed(&self.missing_path()) {
            return Err(io::Error::other("missing.json could not be read; not saving over a held id until it can"));
        }
        Ok(std::borrow::Cow::Owned(
            ids.iter().filter(|(id, p)| !(is_held(id) && live.contains(p.as_str()))).map(|(k, v)| (k.clone(), v.clone())).collect(),
        ))
    }

    /// Whether id `id` (`kind` 'f' file, 'd' folder) is held ([`Self::held_missing`]): it
    /// never resolves, even where a write path reads the saved map with held ids in it.
    pub(crate) fn held(&self, kind: char, id: &str) -> bool {
        self.held_keys().contains_key(&format!("{kind}:{id}"))
    }

    /// The held ids ([`Self::held_missing`]) as their missing.json keys ("f:<id>"/"d:<id>"),
    /// from memory: one `stat` while nothing is held.
    fn held_keys(&self) -> std::sync::Arc<Index> {
        let path = self.missing_path();
        // Review r3 MUST 2: a map from a read that failed (the start-up "hold every id" map,
        // an unsure scan) is never cached, even if another thread's good read cleared
        // READ_FAILED between this read and the cache insert.
        snap::get_if(&path, || {
            let (m, writable) = self.load_missing();
            #[cfg(test)]
            if let Some(hook) = tests::AFTER_MISSING_READ.with(|f| f.borrow_mut().take()) {
                hook();
            }
            (m.into_iter().map(|(k, v)| (k, v.to_string())).collect(), writable)
        })
    }

    /// The second copy of missing.json, written before it on every save, so a damaged
    /// missing.json never loses which ids are held (card 177 follow-up).
    fn missing_bak_path(&self) -> PathBuf {
        beside(&self.missing_path(), ".bak")
    }

    /// Every write of missing.json: the `.bak` copy first, then the file (both whole writes:
    /// temp file, flush, rename). A failure between them leaves the `.bak` with at least every
    /// key the file needs, so reading the `.bak` after the file is damaged hides no less.
    fn save_missing(&self, since: &Map<String, Value>) -> io::Result<()> {
        self.ids_written();
        let data = Value::Object(since.clone());
        // A whole write (not "unrelated"): which ids are held decides what shares reach.
        self.save_json(&self.missing_bak_path(), &data)?;
        self.save_json(&self.missing_path(), &data)?;
        remember_missing(&self.missing_path(), since);
        Ok(())
    }

    /// missing.json read FAIL-CLOSED (card 177 follow-up): a file that cannot be read never
    /// reads as "nothing held". Returns the keys and whether a caller may write the record.
    /// - Readable: as it is.
    /// - Damaged (not a JSON object, empty, cut off) or deleted while its `.bak` is there: the
    ///   file is kept aside as `missing.json.corrupt-<time>` (never deleted), one line is
    ///   logged, and every id the `.bak` or the damaged bytes name is held with an UNKNOWN
    ///   missing-since ([`MISSING_UNKNOWN`]): it never re-attaches and never expires by time.
    ///   Without a readable `.bak` the ids cannot all be known, so every id in the maps whose
    ///   path has no file now is held the same way. The repaired record is written back.
    /// - Unreadable (an I/O error on the file OR its `.bak`, e.g. the NAS share blinked; both
    ///   sit in one folder): NOT damage, and nothing acts on that read (review r1 MUST 1). The
    ///   last good record this server holds in memory stays held (plus any key a readable copy
    ///   names); nothing is kept aside, repaired or written, no walk drops or re-attaches ids
    ///   (`false`), and one line is logged. Just after start (nothing in memory) every id
    ///   whose file is not there is held until a later good read.
    fn load_missing(&self) -> (Map<String, Value>, bool) {
        let path = self.missing_path();
        let bak = self.missing_bak_path();
        let good = |m: &Map<String, Value>| {
            remember_missing(&path, m);
            // Review r2 SHOULD B: a good read ends "unreadable" (writers may drop again).
            READ_FAILED.lock().unwrap_or_else(|e| e.into_inner()).remove(&path);
        };
        match read_strict(&path) {
            Strict::Good(m) => {
                good(&m);
                return (m, true);
            }
            // Review r2 MUST 2: only a .bak PROVEN absent; a stat error goes to the repair
            // branch below, where its read fails and nothing acts on it.
            Strict::Absent if matches!(probe_path(&bak), Probe::Absent) => {
                good(&Map::new());
                return (Map::new(), true);
            }
            _ => {}
        }
        static REPAIR: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = REPAIR.lock().unwrap_or_else(|e| e.into_inner());
        // Again under the lock: another caller may have repaired it meanwhile.
        let main = read_strict(&path);
        let copy = read_strict(&bak);
        match &main {
            Strict::Good(m) => {
                good(m);
                return (m.clone(), true);
            }
            Strict::Absent if matches!(copy, Strict::Absent) => {
                good(&Map::new());
                return (Map::new(), true);
            }
            _ => {}
        }
        if let Some(e) = [&main, &copy].into_iter().find_map(|r| if let Strict::Failed(e) = r { Some(e) } else { None }) {
            return (self.missing_unreadable(&path, &main, &copy, e), false);
        }
        let mut keys = Map::new();
        let mut hold = |k: String| {
            keys.insert(k, json!(MISSING_UNKNOWN));
        };
        let known = match &copy {
            Strict::Good(b) => {
                b.keys().cloned().for_each(&mut hold);
                true
            }
            _ => false,
        };
        if let Strict::Damaged(bytes) = &main {
            salvage_keys(bytes).into_iter().for_each(&mut hold);
        }
        let mut unsure = false;
        if !known {
            for (kind, ids) in [('f', self.raw_index()), ('d', self.raw_folders())] {
                for (id, p) in ids.iter() {
                    match self.gone_state(p, kind == 'd') {
                        Some(false) => {}
                        Some(true) => hold(format!("{kind}:{id}")),
                        // Review r3: a stat error holds the id and nothing is repaired or written
                        // on this read; the next call scans again.
                        None => {
                            hold(format!("{kind}:{id}"));
                            unsure = true;
                        }
                    }
                }
            }
        }
        if unsure {
            READ_FAILED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.clone());
            eprintln!("DAMAGED {}: a file could not be checked; {} ids held, nothing repaired until it can.", path.display(), keys.len());
            return (keys, false);
        }
        let how = if known { "the ids its .bak copy names" } else { "every id whose file is not there (no readable .bak)" };
        let aside = if matches!(main, Strict::Damaged(_)) {
            let mut aside = beside(&path, &format!(".corrupt-{}", clock() as u64));
            loop {
                match probe_path(&aside) {
                    Probe::Absent => break,
                    Probe::Present(_) => aside = beside(&aside, "-1"),
                    // Review r3: never rename over a name that could not be checked.
                    Probe::Unknown(e) => {
                        READ_FAILED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.clone());
                        eprintln!("Could not check {} ({e}); the damaged {} stays, nothing is written.", aside.display(), path.display());
                        return (keys, false);
                    }
                }
            }
            if let Err(e) = fs::rename(&path, &aside) {
                eprintln!("Could not keep the damaged {} aside ({e}); nothing is written over it.", path.display());
                return (keys, false);
            }
            aside.display().to_string()
        } else {
            "(deleted)".to_string()
        };
        eprintln!(
            "DAMAGED {} (kept as {aside}): {} ids held with an unknown missing-since, from {how}; they never re-attach.",
            path.display(),
            keys.len()
        );
        match self.save_missing(&keys) {
            Ok(()) => (keys, true),
            Err(e) => {
                eprintln!("Could not write the repaired {} ({e}).", path.display());
                (keys, false)
            }
        }
    }

    /// [`Self::load_missing`] after an I/O error on missing.json or its `.bak`: the held ids
    /// without acting on the read. Never written; the caller may not write the record.
    fn missing_unreadable(&self, path: &Path, main: &Strict, copy: &Strict, e: &io::Error) -> Map<String, Value> {
        READ_FAILED.lock().unwrap_or_else(|e| e.into_inner()).insert(path.to_path_buf());
        let mut keys = last_good_missing(path);
        let from = if keys.is_some() { "the last good record in memory" } else { "EVERY id (just started, no good record yet)" };
        let mut out = keys.take().unwrap_or_default();
        // More hidden only: keys a readable copy (or whole keys in damaged bytes) still names.
        if let Strict::Good(m) = main {
            for k in m.keys() {
                out.entry(k.clone()).or_insert(json!(MISSING_UNKNOWN));
            }
        }
        if let Strict::Good(m) = copy {
            for k in m.keys() {
                out.entry(k.clone()).or_insert(json!(MISSING_UNKNOWN));
            }
        }
        if let Strict::Damaged(b) = main {
            for k in salvage_keys(b) {
                out.entry(k).or_insert(json!(MISSING_UNKNOWN));
            }
        }
        // Review r2 MUST 1: with no good record in memory, no id is proven safe (a held id's
        // path may already have a NEW file, and a stat during the blip proves nothing): every
        // id is held, with no disk check, until a good read. Writers drop nothing meanwhile
        // ([`Self::drop_held_clashes`]). Never written, never cached (READ_FAILED).
        if last_good_missing(path).is_none() {
            for (kind, ids) in [('f', self.raw_index()), ('d', self.raw_folders())] {
                for id in ids.keys() {
                    out.entry(format!("{kind}:{id}")).or_insert(json!(MISSING_UNKNOWN));
                }
            }
        }
        eprintln!("Could not read {} or its .bak ({e}): not acted on; held from {from}, walks skipped until it reads again.", path.display());
        out
    }

    /// `raw` without the held ids of `kind`: what everyone outside the walk sees, so a held id
    /// never resolves (no share, link, star or open reaches it) and costs no walk.
    fn without_held(&self, raw: std::sync::Arc<Index>, kind: char) -> std::sync::Arc<Index> {
        let held = self.held_keys();
        let is_held = |id: &str| held.contains_key(&format!("{kind}:{id}"));
        if !raw.keys().any(|id| is_held(id)) {
            return raw;
        }
        std::sync::Arc::new(raw.iter().filter(|(id, _)| !is_held(id)).map(|(k, v)| (k.clone(), v.clone())).collect())
    }

    fn load_folders(&self) -> Index {
        (*self.raw_folders()).clone()
    }

    /// A new file's id (an upload, card 276): one journal line, the whole list only now and then.
    /// A held id at `path` is dropped from `index` too (the caller keeps using it).
    fn add_index_entry(&self, index: &mut Index, id: &str, path: &str) -> io::Result<()> {
        self.ids_written();
        let held = self.held_keys();
        let clash = !held.is_empty() && index.iter().any(|(i, p)| p == path && held.contains_key(&format!("f:{i}")));
        if clash {
            *index = self.drop_held_clashes(index, 'f')?.into_owned();
        }
        if self.append_json(&self.index_path(), id, &json!(path))? || clash {
            self.save_index(index)?;
        } else {
            // Card 303: a journal line does not move the view count (card 276), so kept views
            // learn the new id here and add it on their next use (`Access::cached`); without
            // this a file made by `api/new` answered "no such file" to anyone with a kept view.
            crate::sharing::note_new_id(&self.root, id, path);
        }
        Ok(())
    }

    /// Like [`Self::save_index`]; a folder made again at a held folder's path also drops the
    /// held ids below it (files and folders).
    fn save_folders(&self, folders: &Index) -> io::Result<()> {
        self.ids_written();
        let path = self.folders_path();
        let kept = self.drop_held_clashes(folders, 'd')?;
        let remade: Vec<String> = folders.iter().filter(|(id, _)| !kept.contains_key(*id)).map(|(_, p)| format!("{p}/")).collect();
        let held = self.held_keys();
        let below = |kind: char, id: &str, p: &str| held.contains_key(&format!("{kind}:{id}")) && remade.iter().any(|r| p.starts_with(r.as_str()));
        let kept: Index = kept.iter().filter(|(id, p)| !below('d', id, p)).map(|(k, v)| (k.clone(), v.clone())).collect();
        self.save_json(&path, &json!(&kept))?;
        snap::put(&path, kept);
        if !remade.is_empty() {
            let index = self.load_index();
            if index.iter().any(|(id, p)| below('f', id, p)) {
                self.save_index(&index.into_iter().filter(|(id, p)| !below('f', id, p)).collect())?;
            }
        }
        Ok(())
    }

    /// The file ids ({id: path}) as last saved, from memory (card 187): no walk. Files put in
    /// by hand since the last walk have no id yet; gone ones still do (every open checks the
    /// file with `safe_file`). [`Self::synced_index`] walks and brings it in line.
    /// Held ids ([`Self::held_missing`]) are left out: they never resolve.
    pub fn index(&self) -> std::sync::Arc<Index> {
        self.without_held(self.raw_index(), 'f')
    }

    /// The folder ids as last saved, from memory, like [`Self::index`] (held ones left out).
    pub fn folder_index(&self) -> std::sync::Arc<Index> {
        self.without_held(self.raw_folders(), 'd')
    }

    /// Every saved file id, held ones too: only for the walk and writes of the map.
    fn raw_index(&self) -> std::sync::Arc<Index> {
        let path = self.index_path();
        snap::get(&path, || self.read_ids(&path))
    }

    fn raw_folders(&self) -> std::sync::Arc<Index> {
        let path = self.folders_path();
        snap::get(&path, || self.read_ids(&path))
    }

    /// Brings the file ids in line with a walk's `files`: new files get ids, gone ones drop
    /// (ids inside extra folders stay: those are never walked). Saves when anything changed.
    /// `complete` = the walk read every folder and entry ([`Self::walk_checked`]). After a walk
    /// that could not (a NAS hiccup), nothing is dropped, only added: the next walk retries.
    /// After a full walk a path drops unless checking it now fails with an error other than
    /// "not found" (then it stays too).
    fn reconcile_files(&self, index: &mut Index, files: &[String], complete: bool, why: &str) -> io::Result<bool> {
        let present: BTreeSet<&str> = files.iter().map(String::as_str).collect();
        let (held, reborn) = if complete { self.held_missing(index, &present, 'f')? } else { Default::default() };
        index.retain(|id, _| !reborn.contains(id));
        let changed =
            !reborn.is_empty() | reconcile(index, files, |p| present.contains(p) || (complete && !held.contains(p) && self.surely_gone(p, false)));
        if changed {
            self.save_index(index)?;
            self.clear_gone_keys(index, 'f')?;
        }
        if snap::timing() {
            eprintln!("walk ids files={} saved={} why={why}", files.len(), if changed { "yes" } else { "no" });
        }
        Ok(changed)
    }

    fn reconcile_folders(&self, ids: &mut Index, folders: &[String], complete: bool, why: &str) -> io::Result<bool> {
        let present: BTreeSet<&str> = folders.iter().map(String::as_str).collect();
        let (held, reborn) = if complete { self.held_missing(ids, &present, 'd')? } else { Default::default() };
        ids.retain(|id, _| !reborn.contains(id));
        let changed =
            !reborn.is_empty() | reconcile(ids, folders, |p| present.contains(p) || (complete && !held.contains(p) && self.surely_gone(p, true)));
        if changed {
            self.save_folders(ids)?;
            self.clear_gone_keys(ids, 'd')?;
        }
        if snap::timing() {
            eprintln!("walk ids folders={} saved={} why={why}", folders.len(), if changed { "yes" } else { "no" });
        }
        Ok(changed)
    }

    /// The background walk (card 187): `files` and `folders` come from a [`Self::walk`] made
    /// WITHOUT the store lock (it is slow on a network share). Call under the store lock: only
    /// differences that are still true now are applied, each checked again on disk, so a walk
    /// that raced a move or an upload never undoes it. Returns whether anything changed.
    /// `complete` as in [`Self::reconcile_files`]: after a partial walk nothing drops. A check
    /// that fails with anything but "not found" leaves that path as it is (only a real "not
    /// found" counts as gone). [`Self::rewalk_unlocked`] does the same with the checks outside
    /// the lock (the background walk, card 344); this one is for callers already holding it.
    pub fn rewalk_merge(&self, files: &[String], folders: &[String], complete: bool) -> io::Result<bool> {
        let since = if complete { Some(self.load_missing_writable()?) } else { None };
        let merge = self.plan_merge(self.load_index(), self.load_folders(), since, files, folders, complete)?;
        self.apply_merge(merge, None)
    }

    /// Card 344 S1b: writes the merged file ids to the walk's own temp `tmp` and flushes it to
    /// disk WITHOUT the store lock (one such flush took 2.7 s under it on a busy disk). The bytes
    /// are what a save would write as things stand now; under the lock
    /// [`Self::write_json_with`] renames it in only if they are still exactly that. A failed
    /// write just means no temp: the save then writes under the lock as before.
    fn prepare_walk_index(&self, index: &Index, tmp: &Path) -> Option<Prepared> {
        let data = json!(index);
        let bytes = map_bytes(journal_gen(&self.index_path(), &data), &data);
        match write_synced(tmp, &bytes) {
            Ok(()) => Some(Prepared { tmp: tmp.to_path_buf(), bytes }),
            Err(e) => {
                eprintln!("background walk: could not write {} ({e}); saving under the lock instead", tmp.display());
                None
            }
        }
    }

    /// Card 344 S1: the background walk WITHOUT holding `lock` (the store lock) for its disk
    /// work. The walk AND every re-check of a difference (one `lstat` each, plus the held-id
    /// checks) used to run under the lock: 1 to 4 s at 100k files, spikes of 113 s on a busy
    /// disk, while every request waited. Now, as the file list does (card 312 S1):
    /// 1. under the lock: the id-map count ([`Self::ids_gen`]), copies of the id maps and of
    ///    missing.json (read before the count: a repair of missing.json bumps it);
    /// 2. no lock: the walk, then the merge worked out on the copies ([`Self::plan_merge`]);
    /// 3. under the lock: applied only if the count has not moved, i.e. no write to the id maps
    ///    or missing.json landed since step 1. Otherwise it is thrown away and done once more
    ///    (a fresh walk); if that is overtaken too, this round is DROPPED (`Ok(false)`, one log
    ///    line) and the next round runs as usual. A stale merge is never applied.
    /// 4. After [`REWALK_MAX_DROPS`] dropped rounds in a row (ids written all the time), the next
    ///    round is done the old way, walk and merge under the lock (review r1 SHOULD), so files
    ///    put in by hand still get their ids on a busy server.
    ///
    /// Still under the lock in step 3, and only when something changed: the writes themselves
    /// (missing.json, the id maps), the same calls as before. Card 344 S1b: the new file ids are
    /// written to the walk's own temp (`index.json.walk`) and flushed in step 2; step 3 renames
    /// it in only when the count has not moved and its bytes are exactly what the save works
    /// out under the lock ([`Self::write_json_with`]). Crash-safety table: PR notes of S1b.
    pub fn rewalk_unlocked(&self, lock: &crate::lockstat::TimedMutex) -> io::Result<bool> {
        let drops = |set: Option<u32>| {
            let mut all = REWALK_DROPS.lock().unwrap_or_else(|e| e.into_inner());
            let n = all.entry(self.root.clone()).or_default();
            *n = set.unwrap_or(*n);
            *n
        };
        if drops(None) >= REWALK_MAX_DROPS {
            drops(Some(0));
            eprintln!("background walk: {REWALK_MAX_DROPS} rounds in a row were dropped; this one runs under the lock");
            let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
            let (files, folders, complete) = self.walk_checked();
            return self.rewalk_merge(&files, &folders, complete);
        }
        // Card 344 S1b: the walk's own temp, one walk at a time (taken before the store lock).
        let _walk = WALK_TEMP.lock().unwrap_or_else(|e| e.into_inner());
        let walk_tmp = beside(&self.index_path(), ".walk");
        for _ in 0..2 {
            let (before, index, ids, missing) = {
                let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
                let (index, ids, missing) = (self.raw_index(), self.raw_folders(), self.load_missing());
                (self.ids_gen(), index, ids, missing)
            };
            let (files, folders, complete) = self.walk_checked();
            let since = if complete { Some(writable_missing(missing)?) } else { None };
            let merge = self.plan_merge((*index).clone(), (*ids).clone(), since, &files, &folders, complete)?;
            let pre = merge.files.as_ref().and_then(|ix| self.prepare_walk_index(ix, &walk_tmp));
            #[cfg(test)]
            rewalk_unlocked_tests::mid_merge();
            let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
            if self.ids_gen() != before {
                if snap::timing() {
                    eprintln!("background walk: a write to the ids came in meanwhile, walked again");
                }
                // Never renamed over a newer file: the temp goes with the merge.
                remove_any(&walk_tmp);
                continue;
            }
            drops(Some(0));
            let applied = self.apply_merge(merge, pre);
            // Renamed in (gone already) or not used (an error, other bytes): never left behind.
            remove_any(&walk_tmp);
            return applied;
        }
        let n = drops(None) + 1;
        drops(Some(n));
        eprintln!("background walk: the ids changed during both tries; this round is dropped ({n} in a row)");
        Ok(false)
    }

    /// The background walk's merge worked out on copies (card 344 S1): `index`/`ids` are the file
    /// and folder id maps WITH held ids, `since` missing.json (only after a complete walk). Only
    /// reads the disk; nothing is saved, so it runs without the store lock. The rules are the
    /// ones [`Self::rewalk_merge`] always had (card 177: held ids, reborn ids, a partial walk
    /// drops nothing, each difference re-checked, Unknown keeps). The file and folder passes
    /// touch only their own missing.json keys ("f:"/"d:"), so one copy serves both.
    fn plan_merge(
        &self,
        mut index: Index,
        mut ids: Index,
        mut since: Option<Map<String, Value>>,
        files: &[String],
        folders: &[String],
        complete: bool,
    ) -> io::Result<WalkMerge> {
        let now_is = |p: &str, dir: bool| match probe(self.lstat(p)) {
            Probe::Present(m) => Some(if dir { m.is_dir() } else { m.is_file() }),
            Probe::Absent => Some(false),
            Probe::Unknown(_) => None,
        };
        let before = since.clone();
        let mut side = |map: &mut Index, found: &[String], kind: char| -> io::Result<bool> {
            let dir = kind == 'd';
            let walked: BTreeSet<&str> = found.iter().map(String::as_str).collect();
            let (held, reborn) = match since.as_mut() {
                Some(s) => self.held_missing_in(map, &walked, kind, s)?,
                None => Default::default(),
            };
            map.retain(|id, _| !reborn.contains(id));
            let still = |p: &str| {
                let found = walked.contains(p);
                (found || (complete && !held.contains(p))) && now_is(p, dir) == Some(found)
            };
            Ok(!reborn.is_empty() | reconcile(map, found, still))
        };
        let files_changed = side(&mut index, files, 'f')?;
        let folders_changed = side(&mut ids, folders, 'd')?;
        Ok(WalkMerge {
            since: since.filter(|s| Some(s) != before.as_ref()),
            files: files_changed.then_some(index),
            folders: folders_changed.then_some(ids),
        })
    }

    /// Saves a [`WalkMerge`] (under the store lock), in the order the merge always saved:
    /// missing.json first (a new hold hides its id before any map changes), then each map
    /// followed by dropping the keys of ids it no longer has (never before its save).
    /// `pre`: the walk's temp of the new file ids, flushed without the lock (card 344 S1b).
    fn apply_merge(&self, merge: WalkMerge, pre: Option<Prepared>) -> io::Result<bool> {
        if let Some(since) = &merge.since {
            self.save_missing(since)?;
        }
        if let Some(index) = &merge.files {
            self.save_index_with(index, pre)?;
            self.clear_gone_keys(index, 'f')?;
        }
        if let Some(ids) = &merge.folders {
            self.save_folders(ids)?;
            self.clear_gone_keys(ids, 'd')?;
        }
        Ok(merge.files.is_some() || merge.folders.is_some())
    }

    /// Gives ids to `paths` that are files on disk now but have none yet (card 187): Photos
    /// calls this for pictures its own scan found, so a picture copied in by hand is usable in
    /// Photos as soon as it is scanned, not only after the next background walk. Only adds,
    /// never drops. Call under the store lock. Returns whether anything changed.
    pub fn add_ids(&self, paths: &[String]) -> io::Result<bool> {
        let mut index = self.load_index();
        let known: BTreeSet<String> = index.values().cloned().collect();
        let mut changed = false;
        for p in paths {
            if !known.contains(p) && fs::symlink_metadata(self.full(p)).is_ok_and(|m| m.is_file()) {
                index.insert(random_hex(8), p.clone());
                changed = true;
            }
        }
        if changed {
            self.save_index(&index)?;
        }
        Ok(changed)
    }

    /// Folder ids ({id: path}), in line with the folder tree, as `synced_index` does for files.
    pub fn synced_folders(&self) -> io::Result<Index> {
        let mut ids = self.load_folders();
        let (_, folders, complete) = self.walk_checked();
        self.reconcile_folders(&mut ids, &folders, complete, "synced_folders")?;
        Ok(ids)
    }

    /// After a folder moved from `old` to `new`: the ids inside follow it.
    fn moved_prefix(&self, index: &mut Index, old: &str, new: &str) -> io::Result<()> {
        let follow = |v: &mut String| {
            if v == old {
                *v = new.to_string();
            } else if let Some(tail) = v.strip_prefix(&format!("{old}/")) {
                *v = format!("{new}/{tail}");
            }
        };
        index.values_mut().for_each(follow);
        self.save_index(index)?;
        transfer::crash_at(2)?;
        crate::photos::folder_moved(self, old, new);
        let mut folders = self.load_folders();
        folders.values_mut().for_each(follow);
        self.save_folders(&folders)?;
        transfer::crash_at(3)
    }

    /// One file's row as the full list gives it (card 246: a file shared from someone's linked
    /// folder, which the walk never reaches, still shows in "Shared with me").
    pub fn file_row(&self, id: &str, path: &str) -> Option<FileRow> {
        let full = self.safe_file(path)?;
        let m = fs::metadata(&full).ok().filter(fs::Metadata::is_file)?;
        Some(row_of(id, path, &full, &m))
    }

    /// Spreadsheet files and folders as paths relative to the store, skipping hidden ones.
    /// Same order as Python's os.walk with sorted folders.
    pub fn walk(&self) -> (Vec<String>, Vec<String>) {
        let (files, folders, _) = self.walk_checked();
        (files, folders)
    }

    /// [`Self::walk`], plus whether it read every folder and entry (data review S3: a folder the
    /// NAS fails to list for a moment must not look emptied). On a failure one warning line is
    /// logged (at most once a minute) and callers keep the ids they cannot see.
    pub fn walk_checked(&self) -> (Vec<String>, Vec<String>, bool) {
        let (mut files, mut folders, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        let t = std::time::Instant::now();
        self.walk_dir("", &mut files, &mut folders, &mut failed);
        #[cfg(test)]
        tests::slow_walk(&self.root);
        if snap::timing() {
            eprintln!("walk files={} folders={} ms={}", files.len(), folders.len(), t.elapsed().as_millis());
        }
        if let Some(first) = failed.first() {
            use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
            static LAST_WARN: AtomicU64 = AtomicU64::new(0);
            let secs = now() as u64;
            let last = LAST_WARN.load(Relaxed);
            if secs >= last + 60 && LAST_WARN.compare_exchange(last, secs, Relaxed, Relaxed).is_ok() {
                eprintln!("walk: {} place(s) could not be read, their ids are kept until a full walk; first: {first}", failed.len());
            }
        }
        // Nothing visible at all = the share or dataset is most likely not mounted (the mount
        // point lists empty): a partial walk, so no id drops (data review r1 must 2). A store
        // emptied for real keeps its stale ids until something is in it again; they serve
        // nothing (every lookup checks the disk) and a fresh store has none to keep.
        let complete = failed.is_empty() && !(files.is_empty() && folders.is_empty());
        (files, folders, complete)
    }

    /// `symlink_metadata` of a store path (with a test seam, as walk_dir's `read_dir`).
    fn lstat(&self, rel: &str) -> io::Result<fs::Metadata> {
        #[cfg(test)]
        if tests::STAT_FAILS.with(|f| f.borrow().iter().any(|d| d == rel)) {
            return Err(io::Error::other("injected: entry unreadable (NAS hiccup)"));
        }
        #[cfg(test)]
        rewalk_unlocked_tests::on_stat();
        fs::symlink_metadata(self.full(rel))
    }

    /// For a path a full walk did not list (`dir`: a folder id, else a file id): true when
    /// checking it now says "not found", or finds something the walk skips on purpose (a link,
    /// the wrong kind, a hidden name), the same rule as [`Self::rewalk_merge`]. A path that
    /// still stats as the right kind is NOT gone (data review r1 must 1: a NAS hiccup can list a
    /// folder as empty while its files are there). Any other error (EIO, EACCES, a stale
    /// handle) = not sure = false, so its id stays.
    fn surely_gone(&self, rel: &str, dir: bool) -> bool {
        self.gone_state(rel, dir) == Some(true)
    }

    /// [`Self::surely_gone`] as three answers: `None` = the check failed (Unknown).
    fn gone_state(&self, rel: &str, dir: bool) -> Option<bool> {
        match probe(self.lstat(rel)) {
            Probe::Absent => Some(true),
            Probe::Unknown(_) => None,
            Probe::Present(m) => {
                Some(m.file_type().is_symlink() || (if dir { !m.is_dir() } else { !m.is_file() }) || rel.split('/').any(|s| s.starts_with('.')))
            }
        }
    }

    /// Lead rule (card 177, data review r2 must 1): a child dataset that is not mounted (or a
    /// locked one) inside a mounted share lists as an EMPTY folder and every path below it says
    /// "not found". Ids under a folder that now lists empty are held, not dropped, for
    /// [`MISSING_HOLD_SECS`] from when they were first seen missing ("missing since", saved in
    /// `missing.json`); back at the same path within that time, they keep their ids (and so
    /// stars, shares and links). Held items are not on disk, so no listing, search or Recent
    /// shows them (all of those check the disk). After the hold, or when the folder still lists
    /// something or is itself gone, they drop as before. `kind`: 'f' file ids, 'd' folder ids.
    /// Returns the held paths, and the "reborn" ids (review r3 must 1(b)): a held id whose
    /// path is back but whose item changed (ctime, else mtime) after it went missing is a NEW
    /// item made there (a remounted dataset's files were not changed meanwhile): the caller
    /// drops that id, so the path gets a fresh one and none of the old shares, links or stars.
    /// Cost: one `lstat` per ancestor + one listing per empty folder, only for ids a full walk
    /// did not find, and one `lstat` per held id that is back.
    fn held_missing(&self, ids: &Index, present: &BTreeSet<&str>, kind: char) -> io::Result<(BTreeSet<String>, BTreeSet<String>)> {
        let mut since = self.load_missing_writable()?;
        let before = since.clone();
        let out = self.held_missing_in(ids, present, kind, &mut since)?;
        if since != before {
            self.save_missing(&since)?;
        }
        Ok(out)
    }

    /// missing.json for a walk that may change it ([`writable_missing`]).
    fn load_missing_writable(&self) -> io::Result<Map<String, Value>> {
        writable_missing(self.load_missing())
    }

    /// [`Self::held_missing`] on a copy of missing.json (`since`, updated in place, not saved):
    /// only disk checks, so the background walk (card 344) runs it WITHOUT the store lock.
    fn held_missing_in(
        &self,
        ids: &Index,
        present: &BTreeSet<&str>,
        kind: char,
        since: &mut Map<String, Value>,
    ) -> io::Result<(BTreeSet<String>, BTreeSet<String>)> {
        let (t, mut empty, mut held, mut reborn) = (clock(), BTreeMap::<String, bool>::new(), BTreeSet::new(), BTreeSet::new());
        since.retain(|k, _| !k.strip_prefix(&format!("{kind}:")).is_some_and(|id| !ids.contains_key(id)));
        for (id, path) in ids {
            let key = format!("{kind}:{id}");
            if present.contains(path.as_str()) || crate::mounts::private_path(path) || !self.under_empty_folder(path, &mut empty)? {
                let at = since.get(&key).map(Value::as_f64);
                // A held id with an unknown missing-since (a damaged record, [`Self::load_missing`])
                // never re-attaches: a file at its path is taken as new. A failed check of
                // the file (review r3) stops this pass: nothing drops or re-attaches.
                let changed = match at {
                    Some(Some(at)) if present.contains(path.as_str()) => self.changed_after(path, at)?,
                    _ => true,
                };
                if present.contains(path.as_str()) && at.is_some() && changed {
                    // Review r4 must 1: the key stays until the saved map no longer has this id
                    // ([`Self::clear_gone_keys`] after the save, else the `retain` above next
                    // pass), so a failed map write or a crash never lets the old id resolve.
                    reborn.insert(id.clone());
                } else {
                    since.remove(&key);
                }
                continue;
            }
            let at = since.entry(key.clone()).or_insert(json!(t)).as_f64().unwrap_or(t);
            if t - at < MISSING_HOLD_SECS {
                held.insert(path.clone());
            }
            // Expired: the key stays (the id stays hidden) until the saved map drops the id.
        }
        Ok((held, reborn))
    }

    /// Review r4 must 1: after `ids` (`kind` 'f'/'d') was SAVED, drops the missing.json keys
    /// of ids it no longer has (reborn or expired). Never before the save: the key keeps the
    /// old id hidden while the saved map still has it. A crash in between leaves a key for an
    /// id that exists nowhere (harmless; [`Self::held_missing`] clears it next pass).
    fn clear_gone_keys(&self, ids: &Index, kind: char) -> io::Result<()> {
        let (mut since, writable) = self.load_missing();
        let n = since.len();
        since.retain(|k, _| !k.strip_prefix(&format!("{kind}:")).is_some_and(|id| !ids.contains_key(id)));
        if writable && since.len() != n {
            self.save_missing(&since)?;
        }
        Ok(())
    }

    /// Whether `rel` was changed (ctime: copy tools cannot set it back; else mtime) after `at`.
    /// An error other than "not found" is Unknown (review r3): the caller stops, never re-attaches.
    fn changed_after(&self, rel: &str, at: f64) -> io::Result<bool> {
        let m = match probe(self.lstat(rel)) {
            Probe::Present(m) => m,
            // Listed by the walk, gone now: changed under it, so this pass acts on nothing.
            Probe::Absent => return Err(io::Error::other(format!("{rel} went away during the walk; ids are kept as they are"))),
            Probe::Unknown(e) => return Err(io::Error::other(format!("could not check {rel} ({e}); ids are kept as they are"))),
        };
        #[cfg(unix)]
        let t = {
            use std::os::unix::fs::MetadataExt;
            m.ctime() as f64 + m.ctime_nsec() as f64 / 1e9
        };
        #[cfg(not(unix))]
        let t = mtime(&m).0 as f64;
        Ok(t > at)
    }

    /// Whether the nearest folder above `rel` that still exists (below the top) lists nothing
    /// visible. A missing step in between is fine (the whole subtree vanished with the mount).
    /// A check that fails with anything but "not found" (review r3) is an error: the caller
    /// ([`Self::held_missing`]) then drops and re-attaches nothing. An entry that cannot be
    /// read is skipped, which can only make the folder look empty (more held, never less).
    fn under_empty_folder(&self, rel: &str, cache: &mut BTreeMap<String, bool>) -> io::Result<bool> {
        let mut here = rel;
        while let Some((up, _)) = here.rsplit_once('/') {
            here = up;
            match probe(self.lstat(up)) {
                Probe::Absent => continue,
                Probe::Present(m) if m.is_dir() && !m.file_type().is_symlink() => {
                    if let Some(&e) = cache.get(up) {
                        return Ok(e);
                    }
                    let rd = fs::read_dir(self.full(up));
                    #[cfg(test)]
                    let rd = if tests::READ_DIR_FAILS.with(|f| f.borrow().iter().any(|d| d == up)) {
                        Err(io::Error::other("injected: folder unreadable (NAS hiccup)"))
                    } else {
                        rd
                    };
                    let rd = rd.map_err(|e| io::Error::other(format!("could not list {up} ({e}); ids are kept as they are")))?;
                    let empty = rd.flatten().all(|e| e.file_name().to_string_lossy().starts_with('.'));
                    cache.insert(up.to_string(), empty);
                    return Ok(empty);
                }
                Probe::Present(_) => return Ok(false),
                Probe::Unknown(e) => return Err(io::Error::other(format!("could not check {up} ({e}); ids are kept as they are"))),
            }
        }
        Ok(false)
    }

    /// Adds what it could not read to `failed` ("<path>: <error>") instead of skipping it quietly.
    fn walk_dir(&self, here: &str, files: &mut Vec<String>, folders: &mut Vec<String>, failed: &mut Vec<String>) {
        let rd = fs::read_dir(self.full(here));
        #[cfg(test)]
        let rd = if tests::READ_DIR_FAILS.with(|f| f.borrow().iter().any(|d| d == here)) {
            Err(io::Error::other("injected: folder unreadable (NAS hiccup)"))
        } else {
            rd
        };
        let rd = match rd {
            Ok(rd) => rd,
            Err(e) => {
                failed.push(format!("{}: {e}", if here.is_empty() { "(top)" } else { here }));
                return;
            }
        };
        #[cfg(test)]
        if tests::READ_DIR_EMPTY.with(|f| f.borrow().iter().any(|d| d == here)) {
            return;
        }
        let mut dirs = Vec::new();
        for e in rd {
            let e = match e {
                Ok(e) => e,
                Err(err) => {
                    failed.push(format!("{here}/(an entry): {err}"));
                    continue;
                }
            };
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            // Symbolic links are never followed, to files or folders: one made over a file share
            // could lead to StarSheets' own data (.starsheets: sign-ins, passwords) or into
            // someone else's folder, past the sharing checks of the folder it sits in.
            let meta = match self.lstat(&join(here, &name)) {
                Ok(m) => m,
                // Gone since the folder was listed: really gone.
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => {
                    failed.push(format!("{}: {err}", join(here, &name)));
                    continue;
                }
            };
            if meta.is_dir() {
                // An account's extra folders (bind mounts, often a NAS share with tens of
                // thousands of files) are never walked: they're listed one folder at a time
                // when someone opens one ([`Self::lazy_listing`]).
                if !is_mounts_dir(here, &name) {
                    dirs.push(name);
                }
            } else if meta.is_file() {
                // Every kind of file (not sockets or pipes, which can't be read like one).
                files.push(join(here, &name));
            }
        }
        dirs.sort();
        folders.extend(dirs.iter().map(|d| join(here, d)));
        for d in dirs {
            self.walk_dir(&join(here, &d), files, folders, failed);
        }
    }

    /// GET /api/files?folder=F[&q=words]: one folder inside an extra folder, read only now (an
    /// extra folder is never walked with the rest of the store). Files and subfolders get ids
    /// as they're listed. With `q`: names holding the words anywhere below F. Both stop after
    /// [`LAZY_VISIT`] entries (`"capped": true`), search also after [`LAZY_HITS`] matches.
    fn lazy_listing(&self, folder: &str, q: &str, index: &mut Index) -> R<Reply> {
        if !self.spaces || !crate::mounts::private_path(folder) || folder.split('/').count() < 3 {
            return Err(Bad::new(404, "no such folder"));
        }
        self.need_folder(folder)?;
        let q = q.trim().to_lowercase();
        let (files, folders, capped) = self.lazy_scan(folder, &q);
        let mut changed = false;
        if q.is_empty() {
            // Files that went from this folder lose their ids (a search sees only part of it).
            let here: BTreeSet<&String> = files.iter().collect();
            let before = index.len();
            index.retain(|_, p| parent_of(p) != folder || here.contains(p));
            changed |= index.len() != before;
        }
        let mut by_path: HashMap<String, String> = index.iter().map(|(k, v)| (v.clone(), k.clone())).collect();
        let mut out = Vec::new();
        for path in &files {
            let Ok(m) = fs::symlink_metadata(self.full(path)) else { continue };
            let id = by_path.entry(path.clone()).or_insert_with(|| {
                let id = random_hex(8);
                index.insert(id.clone(), path.clone());
                changed = true;
                id
            });
            let (secs, ns) = mtime(&m);
            let version = format!("{ns:x}-{:x}", m.len());
            let mut row = json!({
                "id": id, "name": base_of(path), "folder": parent_of(path), "modified": secs,
                "size": m.len(), "version": version,
            });
            add_notebook_count(&mut row, path, &self.full(path), &version, m.len());
            out.push(row);
        }
        if changed {
            self.save_index(index)?;
        }
        let mut ids = self.load_folders();
        let mut folder_ids: HashMap<String, String> = ids.iter().map(|(k, v)| (v.clone(), k.clone())).collect();
        let mut new_folder = false;
        for path in folders.iter().chain(std::iter::once(&folder.to_string())) {
            folder_ids.entry(path.clone()).or_insert_with(|| {
                let id = random_hex(8);
                ids.insert(id.clone(), path.clone());
                new_folder = true;
                id
            });
        }
        if new_folder {
            self.save_folders(&ids)?;
        }
        let mut listed = folders.clone();
        listed.push(folder.to_string());
        let folder_ids: Map<String, Value> = listed.iter().filter_map(|p| Some((p.clone(), json!(folder_ids.get(p)?)))).collect();
        ok(json!({"files": out, "folders": listed, "folder_ids": folder_ids, "lazy": folder, "q": q, "capped": capped}))
    }

    /// Every file and folder below `folder` (an extra folder, which `walk` never enters), for a
    /// zip download. `None` when there are more than `cap` entries: the caller says so rather
    /// than reading a huge folder in full. Never through a symbolic link; hidden names skipped.
    pub fn walk_below(&self, folder: &str, cap: usize) -> Option<(Vec<String>, Vec<String>)> {
        if !self.no_links(folder) {
            return None;
        }
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        let mut todo = std::collections::VecDeque::from([folder.to_string()]);
        while let Some(here) = todo.pop_front() {
            let Ok(rd) = fs::read_dir(self.full(&here)) else { continue };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let Ok(meta) = fs::symlink_metadata(e.path()) else { continue };
                let path = join(&here, &name);
                if meta.is_dir() {
                    todo.push_back(path.clone());
                    folders.push(path);
                } else if meta.is_file() {
                    files.push(path);
                }
                if files.len() + folders.len() > cap {
                    return None;
                }
            }
        }
        files.sort();
        folders.sort();
        Some((files, folders))
    }

    /// The paths in `folder` (or, searching, below it whose names hold `q`), at most
    /// [`LAZY_VISIT`] entries read; true when it stopped early.
    fn lazy_scan(&self, folder: &str, q: &str) -> (Vec<String>, Vec<String>, bool) {
        let (mut files, mut folders, mut seen) = (Vec::new(), Vec::new(), 0usize);
        let mut todo = std::collections::VecDeque::from([folder.to_string()]);
        while let Some(here) = todo.pop_front() {
            let Ok(rd) = fs::read_dir(self.full(&here)) else { continue };
            for e in rd.flatten() {
                seen += 1;
                let limit = if q.is_empty() { LAZY_VISIT } else { LAZY_SEARCH_VISIT };
                if seen > limit || (!q.is_empty() && files.len() + folders.len() >= LAZY_HITS) {
                    return (files, folders, true);
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                // Never through a symbolic link (walk_dir says why). The entry's own type: no stat.
                let Ok(meta) = e.file_type() else { continue };
                let path = join(&here, &name);
                let hit = q.is_empty() || name.to_lowercase().contains(q);
                if meta.is_dir() {
                    if !q.is_empty() {
                        todo.push_back(path.clone());
                    }
                    if hit {
                        folders.push(path);
                    }
                } else if meta.is_file() && hit {
                    files.push(path);
                }
            }
        }
        files.sort();
        folders.sort();
        (files, folders, false)
    }

    /// Whether no part of `relpath` (below the store's own folder) is a symbolic link or hidden.
    /// Missing parts are fine (checked by whoever needs them to exist).
    pub fn no_links(&self, relpath: &str) -> bool {
        if !self.spaces && crate::mounts::private_path(relpath) {
            return false;
        }
        let mut p = self.root.clone();
        for part in relpath.split('/').filter(|x| !x.is_empty()) {
            if part.starts_with('.') {
                return false;
            }
            p.push(part);
            if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
                return false;
            }
        }
        true
    }

    /// [`Self::safe_file`] for a path taken from the snapshot (`index()`), which holds only what
    /// [`Self::walk`] or a create/upload recorded as a plain, non-hidden, non-linked file. The
    /// file's own type is that recorded entry, so no per-file call is made (over a NAS share each
    /// `lstat` costs ~0.1 ms, 19k pictures = seconds, card 187). Only the folder part is checked,
    /// once per folder. Reads still go through [`Self::open_safe`], which re-checks the file.
    pub fn safe_listed_in(&self, relpath: &str, dirs: &mut std::collections::HashMap<String, bool>) -> bool {
        if relpath.split('/').any(|p| p.is_empty() || p.starts_with('.')) {
            return false;
        }
        let parent = parent_of(relpath);
        if let Some(c) = dirs.get(&parent) {
            return *c;
        }
        let c = self.no_links(&parent) && !(!self.spaces && crate::mounts::private_path(relpath));
        dirs.insert(parent, c);
        c
    }

    /// [`Self::safe_file`] for many snapshot paths at once (card 345 S2, the per-FILE check of the
    /// one Photos rule): the file must still be a plain file in its folder now, never a link and
    /// never gone since the snapshot. Each folder is read ONCE (`read_dir`, whose entries carry
    /// their own type), so 19k pictures cost one listing per folder, never one `lstat` each
    /// (card 187), and the listing is KEPT across requests ([`Self::listing`]): a second request
    /// reads no folder. `dirs` is this call's memo (no lock per picture). A folder that can't be
    /// read (any error, a NAS hiccup) shows none of its files: unknown is never visible.
    pub fn safe_files_in(&self, relpath: &str, dirs: &mut HashMap<String, Option<std::sync::Arc<Listed>>>) -> bool {
        if relpath.split('/').any(|p| p.is_empty() || p.starts_with('.')) || (!self.spaces && crate::mounts::private_path(relpath)) {
            return false;
        }
        let parent = parent_of(relpath);
        let name = relpath.rsplit('/').next().unwrap_or(relpath);
        let kept = dirs.entry(parent.clone()).or_insert_with(|| self.listing(&parent, None));
        let Some((has, generation)) = kept.as_ref().map(|l| (l.files.contains(name), l.generation)) else {
            return false;
        };
        // A snapshot name the listing lacks: if the ids changed since it was read (a new picture
        // there), read THIS folder again, once; never any other folder.
        if has || generation == self.ids_gen() {
            return has;
        }
        let again = self.listing(&parent, Some(generation));
        let found = again.as_ref().is_some_and(|l| l.files.contains(name));
        *kept = again;
        found
    }

    /// A folder's plain files, kept per folder until the file watcher reports a change in or
    /// above it ([`Self::forget_listing`]), a full rescan ends ([`Self::forget_all_listings`]),
    /// it is [`LISTING_MAX_AGE`] old, or (`stale`) the caller found it older than the ids it
    /// needs. A write in another folder never drops it. A listing read while a report came in is
    /// used once and not kept; a failed one is never kept (the next request tries again).
    pub fn listing(&self, folder: &str, stale: Option<u64>) -> Option<std::sync::Arc<Listed>> {
        let epoch = {
            let mut all = LISTINGS.lock().unwrap_or_else(|e| e.into_inner());
            let kept = all.entry(self.root.clone()).or_default();
            if let Some(hit) = kept.folders.get(folder) {
                let young = listing_now().saturating_duration_since(hit.at) < LISTING_MAX_AGE;
                if young && stale != Some(hit.generation) {
                    return Some(hit.clone());
                }
                kept.folders.remove(folder);
            }
            kept.epoch
        };
        // The ids before the read: a name added after it is looked for again.
        let generation = self.ids_gen();
        let fresh = std::sync::Arc::new(Listed { files: self.plain_files(folder)?, generation, at: listing_now() });
        let mut all = LISTINGS.lock().unwrap_or_else(|e| e.into_inner());
        let kept = all.entry(self.root.clone()).or_default();
        if kept.epoch == epoch {
            kept.folders.insert(folder.to_string(), fresh.clone());
        }
        Some(fresh)
    }

    /// The file watcher saw `relpath` change (a file or a folder): the kept listings of its
    /// folder, of itself and of every folder below it are read again next time.
    pub fn forget_listing(&self, relpath: &str) {
        let mut all = LISTINGS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(kept) = all.get_mut(&self.root) {
            let parent = parent_of(relpath);
            kept.folders.retain(|f, _| *f != parent && !(f == relpath || f.starts_with(&format!("{relpath}/")) || relpath.is_empty()));
            kept.epoch += 1;
        }
    }

    /// How many times a kept listing of this store was dropped ([`Self::forget_listing`]): an
    /// answer worked out from older listings is not used again (People's memory, card 345 S3).
    pub fn listing_epoch(&self) -> u64 {
        LISTINGS.lock().unwrap_or_else(|e| e.into_inner()).get(&self.root).map_or(0, |k| k.epoch)
    }

    /// A full rescan ended: every kept listing of this store is read again next time.
    pub fn forget_all_listings(&self) {
        self.forget_listing("");
    }

    /// The plain files directly in `folder` (reached without a link), from one listing; None
    /// when it can't be listed (or the listing breaks off part way).
    fn plain_files(&self, folder: &str) -> Option<BTreeSet<String>> {
        #[cfg(test)]
        {
            tests::LISTED.with(|n| n.set(n.get() + 1));
            if tests::READ_DIR_FAILS.with(|f| f.borrow().iter().any(|d| d == folder)) {
                return None;
            }
            if let Some(r) = tests::REPORT_DURING_LISTING.with(|r| r.borrow_mut().take()) {
                self.forget_listing(&r);
            }
        }
        if !self.no_links(folder) {
            return None;
        }
        let mut out = BTreeSet::new();
        for e in fs::read_dir(self.full(folder)).ok()? {
            // An entry whose type can't be read is unknown: left out (not visible), the rest kept.
            // A name that is not UTF-8 is no snapshot path either.
            let e = e.ok()?;
            if e.file_type().is_ok_and(|t| t.is_file())
                && let Ok(n) = e.file_name().into_string()
            {
                out.insert(n);
            }
        }
        Some(out)
    }

    /// The file at `relpath` on disk, if it is a plain file reached without any symbolic link
    /// (never a pipe, never a hidden one). Every file read or written by id is checked with this
    /// ([`Self::path_of`]); reads open it with [`Self::open_safe`].
    pub fn safe_file(&self, relpath: &str) -> Option<PathBuf> {
        if relpath.split('/').any(|p| p.is_empty() || p.starts_with('.')) || !self.no_links(relpath) {
            return None;
        }
        let full = self.full(relpath);
        fs::symlink_metadata(&full).ok()?.is_file().then_some(full)
    }

    /// Opens the file at `relpath` for reading, as [`Self::safe_file`] allows, and makes sure the
    /// file opened is that one: the last part is opened without following a link, and the opened
    /// file's real path (or, without /proc, its device and inode) must be the path checked, so a
    /// link swapped in between the check and the open is refused.
    pub fn open_safe(&self, relpath: &str) -> Option<fs::File> {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        use std::os::unix::io::AsRawFd;
        let full = self.safe_file(relpath)?;
        let f = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(&full).ok()?;
        let m = f.metadata().ok()?;
        if !m.is_file() {
            return None;
        }
        match fs::read_link(format!("/proc/self/fd/{}", f.as_raw_fd())) {
            Ok(real) => (real == fs::canonicalize(&self.root).ok()?.join(relpath)).then_some(f),
            Err(_) => {
                let again = fs::symlink_metadata(self.safe_file(relpath)?).ok()?;
                ((again.dev(), again.ino()) == (m.dev(), m.ino())).then_some(f)
            }
        }
    }

    /// Keeps a copy of the file at `relpath` in its owner's bin (restorable, under its own name),
    /// before it is replaced by an upload: files without versions don't lose what they held.
    /// Inside a server folder that is the share's own Bin. The record is written first.
    pub fn copy_to_bin(&self, relpath: &str, who: &str) -> io::Result<()> {
        use std::io::Read;
        let space = if self.spaces { space_of(relpath) } else { "" };
        let rel_bin = self.bin_rel_for(relpath);
        let bin = self.plain_bin(&rel_bin)?;
        let mut bins = self.try_load_json(&self.bin_index_path())?;
        let name = base_of(relpath);
        let (stem, ext) = splitext(&name);
        let mut target = name;
        let mut n = 1;
        while self.name_taken(space, &bin, &target, &bins) {
            n += 1;
            target = numbered(&stem, n, &ext);
        }
        let mut data = Vec::new();
        self.open_safe(relpath).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such file"))?.read_to_end(&mut data)?;
        bins.insert(
            self.bin_key(space, &target),
            stamped(self, json!({"original": relpath, "deleted": now() as i64, "files": {}, "folders": {}, "bin": rel_bin}), who),
        );
        self.save_json(&self.bin_index_path(), &Value::Object(bins))?;
        fs::write(bin.join(&target), data)
    }

    /// Where file `id` is now. The index is trusted while the file is still at the path it
    /// gives, which costs one file check; only when it isn't (moved or binned outside
    /// StarSheets) is the whole folder tree listed again ([`Self::synced_index`]). Listing a big
    /// tree over a network share every few seconds for each open file held up everyone else.
    pub fn path_of(&self, id: &str) -> io::Result<Option<String>> {
        // A held id never resolves, and costs no walk (card 177 r3).
        if self.held('f', id) {
            return Ok(None);
        }
        if let Some(path) = self.load_index().get(id)
            && self.safe_file(path).is_some()
        {
            return Ok(Some(path.clone()));
        }
        let found = self.synced_index()?.get(id).filter(|p| self.safe_file(p).is_some()).cloned();
        Ok(found.filter(|_| !self.held('f', id)))
    }

    /// The index ({id: path}), in line with the folder tree: new files get ids, gone ones drop.
    pub fn synced_index(&self) -> io::Result<Index> {
        let mut index = self.load_index();
        let (files, _, complete) = self.walk_checked();
        self.reconcile_files(&mut index, &files, complete, "synced_index")?;
        Ok(index)
    }

    /// Ids for files in extra folders (`<account>/starbase-mounts/...`) that Photos indexed:
    /// `walk` never goes there, and a Drive listing of the folder (`lazy_listing`) is what
    /// normally hands them out, so without this no Photos list would show them until someone
    /// opened the folder in Drive. Files already with an id keep it. Call under the store lock.
    /// Card 344 S5: with no paths (most servers, after every scan) it returns at once: copying
    /// the index and a set of every path took ~34 ms at 100,000 files, all under the lock.
    pub fn give_extra_ids(&self, paths: &[String]) -> io::Result<()> {
        if !self.spaces || paths.is_empty() {
            return Ok(());
        }
        let mut index = self.load_index();
        let mut known: BTreeSet<String> = index.values().cloned().collect();
        #[cfg(test)]
        EXTRA_ID_SETS.with(|n| n.set(n.get() + 1));
        let mut changed = false;
        for path in paths {
            if crate::mounts::private_path(path) && !known.contains(path) && self.safe_file(path).is_some() {
                index.insert(random_hex(8), path.clone());
                known.insert(path.clone());
                changed = true;
            }
        }
        if changed {
            self.save_index(&index)?;
        }
        Ok(())
    }

    /// Tests: an id for a file `walk` never visits (one inside an extra folder, as a lazy listing
    /// would hand out).
    #[cfg(test)]
    pub fn give_id(&self, path: &str) -> String {
        let mut index = self.load_index();
        let id = random_hex(8);
        index.insert(id.clone(), path.to_string());
        self.save_index(&index).unwrap();
        id
    }

    /// Tests: an id for a folder inside an extra folder, as a lazy listing would hand out.
    #[cfg(test)]
    pub fn give_folder_id(&self, path: &str) -> String {
        let mut ids = self.load_folders();
        let id = random_hex(8);
        ids.insert(id.clone(), path.to_string());
        self.save_folders(&ids).unwrap();
        id
    }

    pub fn version_of(&self, path: &Path) -> io::Result<String> {
        Ok(Self::file_version(&fs::metadata(path)?))
    }

    pub fn file_version(m: &fs::Metadata) -> String {
        format!("{:x}-{:x}", mtime(m).1, m.len())
    }

    /// The name of the newest kept version of a file ("" when none): changes whenever someone's
    /// save keeps a new one, which the file's own timestamp can't tell (it ticks in milliseconds,
    /// so two saves of equal length can share a version string).
    pub fn newest_kept(&self, fid: &str) -> String {
        version_names(&self.versions().join(fid)).pop().unwrap_or_default()
    }

    /// Stages the write beside its destination so replacing it also works on bind mounts.
    pub fn write_file(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        use std::io::Write as _;

        let tmp = path.with_file_name(format!(".{}.tmp", random_hex(6)));
        let mut out = fs::File::options().write(true).create_new(true).open(&tmp)?;
        // The bytes reach the disk before the rename makes them the file: a power cut then leaves
        // the old file or the whole new one, never an empty or half-written name.
        let written = out.write_all(data).and_then(|()| out.sync_all());
        drop(out);
        let result = written.and_then(|()| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    /// Copies the file as it is now into its versions folder ([`thin`] says which are kept). The
    /// copy remembers when that content was saved, who saved it (`spaces::last_change`, noted
    /// after every save) and the name it was given while it was the current version.
    pub fn keep_version(&self, fid: &str, path: &Path) -> io::Result<()> {
        let saved = match fs::metadata(path) {
            Ok(m) if m.len() > 0 => mtime(&m).0,
            _ => return Ok(()),
        };
        let folder = self.versions().join(fid);
        fs::create_dir_all(&folder)?;
        // Names sort in the order the versions were made, also several within one millisecond:
        // a name that wouldn't sort after the newest one takes the newest name plus "z".
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_millis()).unwrap_or(0);
        let existing = version_names(&folder);
        let mut stem = format!("{}-{ms:03}0", stamp());
        if let Some(last) = existing.last().map(|l| version_stem(l))
            && stem.as_str() <= last
        {
            stem = format!("{last}z");
        }
        let lower = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let (_, ext) = splitext(&lower);
        let file = format!("{stem}{}", if ext.is_empty() { ".xlsx" } else { &ext });
        let mut meta = self.load_json(&folder.join(VERSIONS_META));
        // Numbered before the new copy exists, so older unnumbered versions come first.
        let number = take_number(&folder, &mut meta);
        // What this save changed since the version before it ("Edited 14 cells"); none for other
        // formats, a first version or anything too big (summary.rs).
        let summary = existing.last().and_then(|prev| {
            let small = |p: &Path| fs::metadata(p).is_ok_and(|m| m.len() <= SUMMARY_MAX_FILE);
            let prev = folder.join(prev);
            if version_ext(&prev) != ext || !small(&prev) || !small(path) {
                return None;
            }
            crate::summary::summarize(&fs::read(&prev).ok()?, &fs::read(path).ok()?, &ext)
        });
        fs::copy(path, folder.join(&file))?;
        let current = match meta.remove("current") {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        let mut entry = Map::new();
        entry.insert("n".into(), json!(number));
        entry.insert("saved".into(), json!(saved));
        if let Some(s) = summary {
            entry.insert("summary".into(), json!(s));
        }
        entry.insert("author".into(), json!(crate::spaces::last_change(self, fid).map(|c| c.0).unwrap_or_default()));
        for key in ["name", "restored_from", "auto"] {
            if let Some(v) = current.get(key).filter(|v| !v.is_null()) {
                entry.insert(key.into(), v.clone());
            }
        }
        meta.insert(file, Value::Object(entry));
        thin(&folder, &mut meta, self.keep, now() as i64)?;
        self.save_json(&folder.join(VERSIONS_META), &Value::Object(meta))
    }

    /// A file's earlier versions, newest first: id, when that content was saved, who saved it,
    /// the name it was given, and its size.
    fn version_list(&self, fid: &str) -> io::Result<Vec<Value>> {
        let folder = self.versions().join(fid);
        let meta = self.load_json(&folder.join(VERSIONS_META));
        let mut out = Vec::new();
        for v in version_names(&folder).iter().rev() {
            let m = fs::metadata(folder.join(v))?;
            let e = meta.get(v);
            // Copies made before versions were described: the copy's own time.
            let saved = e.and_then(|e| e["saved"].as_i64()).unwrap_or(mtime(&m).0);
            out.push(json!({
                "v": v, "number": e.and_then(|e| e["n"].as_u64()), "modified": saved, "saved": saved, "size": m.len(),
                "author": e.and_then(|e| e["author"].as_str()).unwrap_or(""),
                "colour": crate::auth::colour_of(self, e.and_then(|e| e["author"].as_str()).unwrap_or("")),
                "name": e.and_then(|e| e["name"].as_str()).unwrap_or(""),
                "restored_from": e.and_then(|e| e.get("restored_from")).cloned().unwrap_or(Value::Null),
                "auto": e.and_then(|e| e["auto"].as_str()).unwrap_or(""),
                "summary": e.and_then(|e| e["summary"].as_str()).unwrap_or(""),
            }));
        }
        Ok(out)
    }

    /// Sets (an empty name clears) the name of version `v` of a file, or of the file as it is now
    /// with `current` (Docs' "Name current version"). Named versions are never thinned out.
    fn name_version(&self, fid: &str, v: &str, name: &str) -> R<()> {
        let folder = self.versions().join(fid);
        if v != "current" && !version_names(&folder).iter().any(|n| n == v) {
            return Err(Bad::new(404, "no such version"));
        }
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(MAX_VERSION_NAME).collect();
        fs::create_dir_all(&folder)?;
        let mut meta = self.load_json(&folder.join(VERSIONS_META));
        if let Value::Object(e) = meta.entry(v.to_string()).or_insert_with(|| json!({})) {
            if name.is_empty() {
                e.remove("name");
            } else {
                e.insert("name".into(), json!(name));
            }
        }
        self.save_json(&folder.join(VERSIONS_META), &Value::Object(meta))?;
        Ok(())
    }

    /// Moves a file or folder into the bin (its owner's, with spaces; inside a server folder, the
    /// account's folder in that share's own hidden Bin), remembering where it was and the ids of
    /// everything in it. Always a rename on one disk, never a copy (a big folder would hold the
    /// store lock for minutes and could fill the server's disk). The record is written BEFORE
    /// the move: a crash can leave a record without an item (dropped later), never an item
    /// without a record. The one-item call of [`Self::to_bin_many`].
    #[cfg(test)]
    fn to_bin(&self, relpath: &str, index: &mut Index) -> io::Result<String> {
        self.to_bin_by(relpath, index, "")
    }

    /// [`Self::to_bin`] for the person `who` (from their session, never from the request): the
    /// record says who deleted it (card 148 step 1).
    fn to_bin_by(&self, relpath: &str, index: &mut Index, who: &str) -> io::Result<String> {
        self.to_bin_many_by(&[relpath.to_string()], index, who).pop().unwrap_or_else(|| Err(io::Error::other("nothing to bin")))
    }

    /// Moves many files and folders into their bins (card 189), one result per item in order:
    /// the bin name, or why that item could not go (the others still do). Works in chunks of
    /// [`BIN_CHUNK`]: per chunk bin.json is read once and the records of the whole chunk are
    /// saved BEFORE any of its renames (the crash rule of [`Self::to_bin`]), then index.json and
    /// folders.json are saved once each. So the permission count moves 3 times per chunk, not
    /// 3 times per item. Each item keeps its own Bin record: one can be restored on its own.
    /// An item inside another item of the same call is refused (it goes with its folder).
    #[cfg(test)]
    fn to_bin_many(&self, relpaths: &[String], index: &mut Index) -> Vec<io::Result<String>> {
        self.to_bin_many_by(relpaths, index, "")
    }

    /// [`Self::to_bin_many`] for the person `who`.
    pub(crate) fn to_bin_many_by(&self, relpaths: &[String], index: &mut Index, who: &str) -> Vec<io::Result<String>> {
        let listed: BTreeSet<&str> = relpaths.iter().map(String::as_str).collect();
        let mut seen = BTreeSet::new();
        let mut out: Vec<io::Result<String>> = Vec::with_capacity(relpaths.len());
        let mut todo = Vec::new();
        for (i, relpath) in relpaths.iter().enumerate() {
            let dup = !seen.insert(relpath.as_str());
            if dup || ancestors(relpath).any(|a| listed.contains(a)) {
                out.push(Err(io::Error::other("this is inside something else being moved to the Bin")));
            } else {
                out.push(Err(io::Error::other("not done")));
                todo.push(i);
            }
        }
        for chunk in todo.chunks(BIN_CHUNK) {
            self.bin_chunk(relpaths, chunk, index, &mut out, who);
        }
        // Card 303 slice 7b-B: one "binned" line per drive for what went (Drive, folder DELETE,
        // batch, Photos all end here).
        let binned: Vec<String> = relpaths.iter().zip(&out).filter(|(_, r)| r.is_ok()).map(|(p, _)| p.clone()).collect();
        crate::drive_activity::note_items(self, who, "binned", &binned);
        out
    }

    /// One chunk of [`Self::to_bin_many`]: `chunk` holds indexes into `relpaths` and `out`.
    fn bin_chunk(&self, relpaths: &[String], chunk: &[usize], index: &mut Index, out: &mut [io::Result<String>], who: &str) {
        struct Item {
            i: usize,
            key: String,
            src: PathBuf,
            bin: PathBuf,
            target: String,
            was_file: bool,
        }
        // Card 381 B: never every other record written over from an unreadable bin.json.
        let mut bins = match self.try_load_json(&self.bin_index_path()) {
            Ok(b) => b,
            Err(e) => {
                for &i in chunk {
                    out[i] = Err(io::Error::new(e.kind(), e.to_string()));
                }
                return;
            }
        };
        let mut folders = self.load_folders();
        // Path -> id once per chunk: a file finds its id without a scan of the whole library.
        let file_of: HashMap<&str, &str> = index.iter().map(|(id, p)| (p.as_str(), id.as_str())).collect();
        let mut items = Vec::new();
        for &i in chunk {
            let relpath = relpaths[i].as_str();
            let space = if self.spaces { space_of(relpath) } else { "" };
            let rel_bin = self.bin_rel_for(relpath);
            let bin = match self.plain_bin(&rel_bin) {
                Ok(b) => b,
                Err(e) => {
                    out[i] = Err(e);
                    continue;
                }
            };
            let src = self.full(relpath);
            if !same_disk(&src, &bin) {
                out[i] = Err(io::Error::other("this is on another disk than its Bin, so it can't go to the Bin"));
                continue;
            }
            let name = base_of(relpath);
            let was_file = src.is_file();
            let (stem, ext) = if was_file { splitext(&name) } else { (name.clone(), String::new()) };
            // Its own name; only a clash in the space's bins (this chunk's records too) adds " (2)", " (3)"…
            let mut target = name;
            let mut n = 1;
            while self.name_taken(space, &bin, &target, &bins) {
                n += 1;
                target = numbered(&stem, n, &ext);
            }
            let under = |path: &str| -> Option<String> {
                if path == relpath { Some(String::new()) } else { path.strip_prefix(&format!("{relpath}/")).map(str::to_string) }
            };
            let file_ids: Map<String, Value> = if was_file {
                file_of.get(relpath).map(|id| (String::new(), json!(id))).into_iter().collect()
            } else {
                index.iter().filter_map(|(id, p)| Some((under(p)?, json!(id)))).collect()
            };
            let folder_ids: Map<String, Value> = folders.iter().filter_map(|(id, p)| Some((under(p)?, json!(id)))).collect();
            let key = self.bin_key(space, &target);
            bins.insert(
                key.clone(),
                stamped(self, json!({"original": relpath, "deleted": now() as i64, "files": file_ids, "folders": folder_ids, "bin": rel_bin}), who),
            );
            items.push(Item { i, key, src, bin, target, was_file });
        }
        drop(file_of);
        if items.is_empty() {
            return;
        }
        let record = Value::Object(std::mem::take(&mut bins));
        let saved = self.save_json(&self.bin_index_path(), &record);
        if let Value::Object(m) = record {
            bins = m;
        }
        if let Err(e) = saved {
            for it in &items {
                out[it.i] = Err(io::Error::new(e.kind(), e.to_string()));
            }
            return;
        }
        #[cfg(test)]
        if CRASH_AFTER_RECORD.with(std::cell::Cell::get) {
            for it in &items {
                out[it.i] = Err(io::Error::other("crashed"));
            }
            return;
        }
        let mut gone = BTreeSet::new();
        let mut unrecorded = false;
        for it in items {
            if let Err(e) = fs::rename(&it.src, it.bin.join(&it.target)) {
                bins.remove(&it.key);
                unrecorded = true;
                out[it.i] = Err(e);
                continue;
            }
            gone.insert(relpaths[it.i].as_str());
            let side = sidecar_of(&it.src);
            out[it.i] = if it.was_file && fs::symlink_metadata(&side).is_ok_and(|m| m.is_file()) {
                fs::create_dir_all(it.bin.join(".sidecars")).and_then(|()| fs::rename(&side, binned_sidecar(&it.bin, &it.target))).map(|()| it.target)
            } else {
                Ok(it.target)
            };
        }
        if unrecorded {
            let _ = self.save_json(&self.bin_index_path(), &Value::Object(bins));
        }
        if gone.is_empty() {
            return;
        }
        let binned = |p: &str| gone.contains(p) || ancestors(p).any(|a| gone.contains(a));
        index.retain(|_, p| !binned(p));
        folders.retain(|_, p| !binned(p));
        for (name, r) in [("index", self.save_index(index)), ("folders", self.save_folders(&folders))] {
            if let Err(e) = r {
                for &i in chunk {
                    if out[i].is_ok() {
                        out[i] = Err(io::Error::new(e.kind(), format!("{name}: {e}")));
                    }
                }
            }
        }
    }

    /// The bin's name for what was just binned, and whose bin it is: an Undo puts it back with
    /// `POST /api/bin/restore?name=…&expect=<original>&exact=1`. For someone who isn't the Bin's owner: the place is told from the shared
    /// folder's name on (the folders above it are the owner's business), and an Undo's `expect`
    /// of that form is understood ([`Self::restore_one`]). `view` holds the person's rights,
    /// made once (and only when needed) by the caller.
    fn binned_for(&self, relpath: &str, name: String, who: &str, view: &std::cell::OnceCell<crate::sharing::Access>) -> Value {
        let space = if self.spaces { space_of(relpath) } else { "" };
        let original = if self.spaces && !who.is_empty() && space != who {
            {
                let _ = view;
                crate::hidepath::shown_for_bin(self, who, relpath)
            }
        } else {
            relpath.to_string()
        };
        json!({"ok": true, "bin": name, "original": original, "space": space})
    }

    /// A file in `folder` (not below it) whose bytes are exactly `body`: sizes first, then the bytes.
    fn same_bytes_in(&self, folder: &str, body: &[u8]) -> Option<String> {
        for e in fs::read_dir(self.full(folder)).ok()?.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_file() && m.len() == body.len() as u64 && fs::read(e.path()).is_ok_and(|b| b == body) {
                return Some(join(folder, &e.file_name().to_string_lossy()));
            }
        }
        None
    }

    /// Card 277 root rule: only a placeholder that a later step REPLACES with a new inode (a
    /// rename or link over it) may be journaled, because a restart's sweep removes a journaled
    /// placeholder that is still empty and untouched. A placeholder that itself becomes the
    /// person's file (written into in place) must never be journaled: an entry that outlived
    /// the request would delete their genuinely empty file. So there are two doors:
    /// [`Self::claim_name`] / [`Self::claim_folder`] (final, never journaled) and
    /// [`Self::reserve_name`] / [`Self::reserve_exact`] (to be replaced, journaled).
    ///
    /// Reserves a free file name in `folder` (stem.ext, stem (2).ext, …) by creating it
    /// exclusively; the empty file made IS the result (a caller writes into it in place).
    /// Never journaled. For a placeholder a rename replaces, use [`Self::reserve_name`].
    pub fn claim_name(&self, folder: &str, stem: &str, ext: &str, own: Option<&str>) -> R<String> {
        self.free_file_name(folder, stem, ext, own, false)
    }

    /// Like [`Self::claim_name`], for a placeholder a later rename or link REPLACES (a new
    /// inode): journaled, so a stop before the real file lands leaves no empty file.
    pub fn reserve_name(&self, folder: &str, stem: &str, ext: &str, own: Option<&str>) -> R<String> {
        self.free_file_name(folder, stem, ext, own, true)
    }

    fn free_file_name(&self, folder: &str, stem: &str, ext: &str, own: Option<&str>, replaced: bool) -> R<String> {
        for n in 1..10000 {
            let name = numbered(stem, n, ext);
            if own == Some(join(folder, &name).as_str()) {
                return Ok(name);
            }
            // A left-over sidecar (or someone's file of that name) would be taken for this
            // picture's edits, or block carrying its own: skip the name like a taken one.
            if fs::symlink_metadata(sidecar_of(&self.full(folder).join(&name))).is_ok() {
                continue;
            }
            match self.make_empty_file(&join(folder, &name), replaced) {
                Ok(()) => return Ok(name),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(Bad::new(409, "no free name"))
    }

    /// Creates the empty file at `relpath` (create-new); journaled only when `replaced`.
    fn make_empty_file(&self, relpath: &str, replaced: bool) -> io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let make = |f: &Path| fs::OpenOptions::new().write(true).create_new(true).mode(0o664).open(f).map(drop);
        if replaced { self.claim_journaled(relpath, make) } else { make(&self.full(relpath)) }
    }

    /// Creates a free folder name in `parent` ("Name", "Name (2)", …). The folder made IS the
    /// person's new folder (nothing replaces it), so it is never journaled (card 277 M1).
    fn claim_folder(&self, parent: &str, name: Option<&str>) -> R<String> {
        let name = if name.unwrap_or("").is_empty() { "New folder".to_string() } else { clean_name(name) };
        if self.spaces && join(parent, &name) == crate::mounts::account_mount_dir(parent) && !parent.contains('/') {
            return Err(Bad::new(403, "The deployment manages this mount folder."));
        }
        for n in 1..10000 {
            let candidate = numbered(&name, n, "");
            match fs::create_dir(self.full(parent).join(&candidate)) {
                Ok(()) => return Ok(join(parent, &candidate)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(Bad::new(409, "no free name"))
    }

    fn free_folder_name(&self, parent: &str, name: &str) -> R<String> {
        if self.spaces && join(parent, name) == crate::mounts::account_mount_dir(parent) && !parent.contains('/') {
            return Err(Bad::new(403, "The deployment manages this mount folder."));
        }
        (1..10000).map(|n| numbered(name, n, "")).find(|c| !self.full(parent).join(c).exists()).ok_or_else(|| Bad::new(409, "no free name"))
    }

    /// Exactly stem.ext in `folder` (reserved by creating it), or 409 when that name is taken.
    /// For a placeholder a later rename REPLACES: journaled (see [`Self::claim_name`]).
    fn reserve_exact(&self, folder: &str, stem: &str, ext: &str, own: Option<&str>) -> R<String> {
        let name = numbered(stem, 1, ext);
        if own == Some(join(folder, &name).as_str()) {
            return Ok(name);
        }
        match self.make_empty_file(&join(folder, &name), true) {
            Ok(()) => Ok(name),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(taken(&name)),
            Err(e) => Err(e.into()),
        }
    }

    /// `name` in `parent` if nothing there has it, else 409.
    fn exact_folder_name(&self, parent: &str, name: &str) -> R<String> {
        if self.spaces && join(parent, name) == crate::mounts::account_mount_dir(parent) && !parent.contains('/') {
            return Err(Bad::new(403, "The deployment manages this mount folder."));
        }
        if fs::symlink_metadata(self.full(parent).join(name)).is_ok() { Err(taken(name)) } else { Ok(name.to_string()) }
    }

    fn need_folder(&self, folder: &str) -> R<()> {
        // Never through a symbolic link (walk() doesn't list them either).
        if self.no_links(folder) && self.full(folder).is_dir() { Ok(()) } else { Err(Bad::new(404, "no such folder")) }
    }

    // ------------------------------------------------------------ the API

    /// Answers one /api/ request (after the login check). `p` = path parts after "api".
    pub fn route(&self, method: &str, p: &[String], q: &HashMap<String, String>, if_match: Option<&str>, body: &[u8]) -> R<Reply> {
        // Card 277: the name placeholders this request makes are filled (or handed to a job) by
        // the time it ends; their journal entries go then.
        let _claims = claims::Scope::enter();
        fs::create_dir_all(self.meta())?;
        // The ids from memory (card 187): the whole-tree list below walks and brings them in line;
        // nothing else needs a walk per request.
        // An upload (card 276) borrows the ids kept in memory instead of copying all of them (52k
        // in a big library, every upload) and hands them back with its one new id.
        // Uploads in pieces (card 193) finish like one: the same borrowed ids.
        let pieces = p.len() >= 2 && p[0] == "files" && p[1] == "uploads";
        if (method == "POST" && p.len() == 1 && p[0] == "files") || pieces {
            let path = self.index_path();
            let mut index = snap::take(&path, || self.read_ids(&path));
            let r =
                if pieces { self.route_uploads(method, p, q, body, &mut index) } else { self.route_files(method, p, q, if_match, body, &mut index) };
            // A failed upload may have added an id it never saved: the next read loads the file.
            if r.is_ok() {
                snap::put(&path, index);
            }
            return r;
        }
        let mut index = self.load_index();
        let head = p.first().map(String::as_str);
        match head {
            Some("files") => self.route_files(method, p, q, if_match, body, &mut index),
            Some("folders") => self.route_folders(method, p, q, &mut index),
            Some("bin") => self.route_bin_with(method, p, q, &mut index, None, body),
            Some("transfers") => self.route_transfers(method, p, q),
            Some("usage") if p.len() == 1 && method == "GET" => self.storage(q),
            _ => Err(Bad::new(404, "not found")),
        }
    }

    /// GET /api/usage: bytes used by the person's own files (their space, hidden folders and the
    /// bin left out), what their bin holds, and the free space of the disk. There is no quota.
    fn storage(&self, q: &HashMap<String, String>) -> R<Reply> {
        let space = if self.spaces { rel(qs(q, "space"))? } else { String::new() };
        if self.spaces && (space.is_empty() || space.contains('/')) {
            return Err(Bad::new(400, "whose storage?"));
        }
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        self.walk_dir(&space, &mut files, &mut folders, &mut Vec::new());
        let used: u64 = files.iter().filter_map(|f| fs::symlink_metadata(self.full(f)).ok()).map(|m| m.len()).sum();
        // Unfinished uploads (card 193 Q6, not decided): left out unless the flag says otherwise.
        let used = used + if uploads::PARTS_COUNT_IN_STORAGE { self.open_upload_bytes(&space) } else { 0 };
        let bin_bytes = dir_bytes(&self.bin(&space), 0);
        ok(json!({"used": used, "files": files.len(), "bin": bin_bytes, "free": free_bytes(&self.root), "total": total_bytes(&self.root)}))
    }

    /// The full file list, step 1 (under the store lock): walk the tree and bring the ids in line
    /// (one walk for the list, not three). Step 2, [`Store::list_rows`], reads each file's size and
    /// date and needs no lock, so a big library's list never holds up a save or a new folder.
    pub fn list_snapshot(&self, index: &mut Index) -> R<ListSnap> {
        let (files, folders, complete) = self.walk_checked();
        self.list_apply(index, files, folders, complete)
    }

    /// Card 312 S1: [`Self::list_snapshot`] WITHOUT holding `lock` (the store lock) for the walk,
    /// which takes 0.2 to 1.7 s on a network share; everyone else's requests used to wait for it.
    /// The id-map count ([`Self::ids_gen`]) is read before the walk; under the lock the walk is
    /// applied only if that count has not moved, with the very same steps as before (card 177:
    /// held ids, a partial walk drops nothing, a path drops only when a check now says it is
    /// gone). A walk overtaken by a write to the ids (an upload, move, rename, delete, a held id)
    /// is thrown away and done once more; if that one is overtaken too, the list is made the old
    /// way, walk under the lock. A stale walk is never applied.
    ///
    /// `lock` is the timed store lock (#868): each short hold below (the count read, the apply)
    /// is measured like any other; the walk runs between them, so it is neither wait nor hold.
    pub fn list_snapshot_unlocked(&self, lock: &crate::lockstat::TimedMutex) -> R<ListSnap> {
        for _ in 0..2 {
            // Read UNDER the lock (review r1): a writer bumps the count at the start of its hold
            // and may change the disk after it (a big move: index first, then the move-aside), so
            // a count read mid-hold could match at apply time while the walk saw the old place.
            // Under the lock no hold is half done; every hold that overlaps the walk ends before
            // the apply below can take the lock, and each bumps inside it, so the count moves.
            // Waits only for the current holder, never for a walk.
            // Card 312 S5: the saved id maps are taken in the same hold (shared copies, no tree
            // work), so the usual case (the walk matches them) is worked out WITHOUT the lock.
            let (before, saved_files, saved_folders) = {
                let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
                (self.ids_gen(), self.raw_index(), self.spaces.then(|| self.raw_folders()))
            };
            let (mut files, mut folders, complete) = self.walk_checked();
            let ready = self.list_unchanged(&saved_files, saved_folders.as_deref(), &files, &folders);
            // The ids `list_apply` answers with when it changes nothing (and nothing is held).
            let quick: Option<(HashMap<String, String>, Option<Index>)> =
                ready.then(|| (saved_files.iter().map(|(k, v)| (v.clone(), k.clone())).collect(), saved_folders.as_deref().cloned()));
            let g = lock.lock().unwrap_or_else(|e| e.into_inner());
            if self.ids_gen() != before {
                if snap::timing() {
                    eprintln!("files list: a write to the ids came in during the walk, walked again");
                }
                continue;
            }
            // No write to the ids since the maps were read (the count, read under the lock both
            // times) and nothing held or unreadable in missing.json: the apply would save and
            // drop nothing, so its answer is the one worked out above.
            // The fallback gets the walk exactly as walked (data review #1139): extra-folder paths
            // are cut only on the quick answer, as `list_apply` cuts them after its reconcile.
            return match quick {
                Some(s) if self.nothing_held() => {
                    drop(g);
                    let (ids, folder_ids) = s;
                    if !self.spaces {
                        files.retain(|path| !crate::mounts::private_path(path));
                        folders.retain(|path| !crate::mounts::private_path(path));
                    }
                    Ok(ListSnap { files, folders, ids, folder_ids })
                }
                _ => self.list_apply(&mut self.load_index(), files, folders, complete),
            };
        }
        let _g = lock.lock().unwrap_or_else(|e| e.into_inner());
        self.list_snapshot(&mut self.load_index())
    }

    /// The writes to the id maps (file ids, folder ids, held ids) made so far in this store
    /// folder (card 312 S1). Read and compared under the store lock, where every such write is
    /// (the bump may come before the hold's disk change; reading it under the lock covers that).
    pub(crate) fn ids_gen(&self) -> u64 {
        IDS_GEN.lock().unwrap_or_else(|e| e.into_inner()).get(&self.root).copied().unwrap_or(0)
    }

    fn ids_written(&self) {
        *IDS_GEN.lock().unwrap_or_else(|e| e.into_inner()).entry(self.root.clone()).or_default() += 1;
    }

    /// Card 312 S5 (no lock needed): whether a walk's `files` and `folders` match the saved id
    /// maps so `reconcile` would add no id and drop none: every walked path has an id, and every
    /// saved id's path was walked or sits in an extra folder (never walked, always kept). With
    /// that, `reconcile` never asks the disk (its `still` check is not reached). Folder ids
    /// count only with `spaces`, as in [`Self::list_apply`]. No = the full apply, as before.
    fn list_unchanged(&self, saved_files: &Index, saved_folders: Option<&Index>, files: &[String], folders: &[String]) -> bool {
        let same = |ids: &Index, walked: &[String]| {
            let present: std::collections::HashSet<&str> = walked.iter().map(String::as_str).collect();
            let known: std::collections::HashSet<&str> = ids.values().map(String::as_str).collect();
            ids.values().all(|p| present.contains(p.as_str()) || crate::mounts::private_path(p)) && present.iter().all(|p| known.contains(p))
        };
        same(saved_files, files) && saved_folders.is_none_or(|f| same(f, folders))
    }

    /// Card 312 S5 (under the store lock): missing.json reads and holds nothing, so
    /// [`Self::held_missing`] would hold, re-attach and save nothing and no id is held. An
    /// unreadable record is NOT nothing (fail closed: the full apply refuses as before).
    fn nothing_held(&self) -> bool {
        let (m, writable) = self.load_missing();
        writable && m.is_empty()
    }

    /// Step 1 of the list after its walk: bring the ids in line (under the store lock).
    fn list_apply(&self, index: &mut Index, mut files: Vec<String>, mut folders: Vec<String>, complete: bool) -> R<ListSnap> {
        #[cfg(test)]
        tests::note_apply(&self.root, files.len());
        self.reconcile_files(index, &files, complete, "list")?;
        let folder_ids = if self.spaces {
            let mut ids = self.load_folders();
            self.reconcile_folders(&mut ids, &folders, complete, "list")?;
            Some(ids)
        } else {
            None
        };
        if !self.spaces {
            files.retain(|path| !crate::mounts::private_path(path));
            folders.retain(|path| !crate::mounts::private_path(path));
        }
        let by_path: HashMap<String, String> = index.iter().filter(|(k, _)| !self.held('f', k)).map(|(k, v)| (v.clone(), k.clone())).collect();
        let folder_ids = folder_ids.map(|ids| ids.into_iter().filter(|(k, _)| !self.held('d', k)).collect());
        Ok(ListSnap { files, folders, ids: by_path, folder_ids })
    }

    /// The full file list, step 2 (no lock needed): one row per file. A file removed since the
    /// walk is left out (the next list, after that change, is worked out again).
    pub fn list_rows(&self, snap: ListSnap) -> FileList {
        let ListSnap { files, folders, ids, folder_ids } = snap;
        let mut out = Vec::with_capacity(files.len());
        let mut kept_paths = Vec::with_capacity(files.len());
        for path in &files {
            let full = self.full(path);
            let Ok(m) = fs::metadata(&full) else { continue };
            // card 125: the full list (Drive, Notes side menu) carries the count too, not only the lazy one
            out.push(row_of(ids.get(path).map(String::as_str).unwrap_or(""), path, &full, &m));
            kept_paths.push(path);
        }
        // Size and date were read after the lock was let go: a file renamed and another uploaded
        // under the old name since the walk would pair the old id with the new file. Rows whose
        // id no longer points at their path (in the index as it is now) are left out; the change
        // that did it has already made this answer one that is not kept (listcache.rs).
        let now = self.index();
        let mut at = 0;
        out.retain(|row| {
            let path = kept_paths[at];
            at += 1;
            row.id.is_empty() || now.get(&row.id).is_some_and(|p| p == path)
        });
        drop(kept_paths);
        let mut rest = Map::new();
        rest.insert("folders".into(), json!(folders));
        if let Some(ids) = folder_ids {
            let by_path: HashMap<String, String> = ids.into_iter().map(|(id, path)| (path, id)).collect();
            rest.insert("folder_ids".into(), json!(by_path));
        }
        FileList { files: out, rest }
    }

    fn route_files(
        &self,
        method: &str,
        p: &[String],
        q: &HashMap<String, String>,
        if_match: Option<&str>,
        body: &[u8],
        index: &mut Index,
    ) -> R<Reply> {
        // Many files as one job (card 189): store/batch.rs.
        if p.get(1).map(String::as_str) == Some("batch") {
            return self.route_batch(method, p, q, body);
        }
        if p.len() == 1
            && method == "GET"
            && let Some(folder) = qs(q, "folder")
        {
            return self.lazy_listing(&rel(Some(folder))?, qs(q, "q").unwrap_or(""), index);
        }
        if p.len() == 1 && method == "GET" {
            let snap = self.list_snapshot(index)?;
            // Not the server's route (main.rs answers /api/files with the rows' bytes): a value here.
            return ok(self.list_rows(snap).to_value());
        }
        if p.len() == 1 && method == "POST" {
            let folder = rel(qs(q, "folder"))?;
            self.need_folder(&folder)?;
            self.not_busy_into(&folder)?;
            // ?skip_dup=1 (phone uploads): a file already in this folder with exactly these bytes
            // is not saved again; the reply says which one it is ("duplicate", no new "id").
            if qs(q, "skip_dup") == Some("1")
                && let Some(same) = self.same_bytes_in(&folder, body)
            {
                let id = index.iter().find(|(_, p)| **p == same).map(|(i, _)| i.clone()).unwrap_or_default();
                return Ok(Reply::Json(json!({"duplicate": true, "existing": id, "name": base_of(&same), "folder": folder}), 200));
            }
            // ?as_is=1: a file uploaded to the Drive keeps its name and type, whatever it is
            // (photo.jpg stays photo.jpg); otherwise a name that isn't a spreadsheet or document
            // gets .xlsx, as before.
            let cleaned = clean_name(qs(q, "name"));
            let (stem, ext) = if qs(q, "as_is") == Some("1") { split_existing(&cleaned) } else { split_name(&cleaned) };
            let name = self.reserve_name(&folder, &stem, &ext, None)?;
            let path = join(&folder, &name);
            self.write_file(&self.full(&path), body)?;
            let fid = random_hex(8);
            index.insert(fid.clone(), path.clone());
            self.add_index_entry(index, &fid, &path)?;
            let version = self.version_of(&self.full(&path))?;
            return Ok(Reply::Json(json!({"id": fid, "name": name, "folder": folder, "version": version}), 201));
        }
        if p.len() < 2 {
            return Err(Bad::new(404, "not found"));
        }
        let fid = p[1].as_str();
        let path = index.get(fid).filter(|_| !self.held('f', fid)).cloned().ok_or_else(|| Bad::new(404, "no such file"))?;
        let fpath = self.safe_file(&path).ok_or_else(|| Bad::new(404, "no such file"))?;
        let rest: Vec<&str> = p[2..].iter().map(String::as_str).collect();
        if method != "GET" {
            self.not_busy(&path)?;
        }
        match (rest.as_slice(), method) {
            ([], "GET") => {
                let mut data = Vec::new();
                std::io::Read::read_to_end(&mut self.open_safe(&path).ok_or_else(|| Bad::new(404, "no such file"))?, &mut data)?;
                let modified = mtime(&fs::metadata(&fpath)?).0;
                Ok(Reply::File { data, name: base_of(&path), version: self.version_of(&fpath)?, folder: parent_of(&path), modified })
            }
            ([], "PUT") => {
                // Saving over an existing file must name the version it was made from (`If-Match`).
                // `If-Match: *` is the explicit "replace whatever is there"; no header or an empty one
                // is refused, so a client that lost track of the version cannot silently overwrite.
                match if_match.map(str::trim) {
                    None | Some("") => {
                        return Ok(Reply::Json(
                            json!({"error": "If-Match required: send the version you opened (or * to replace it on purpose)", "name": base_of(&path)}),
                            428,
                        ));
                    }
                    Some("*") => {}
                    Some(want) if want != self.version_of(&fpath)? => {
                        return Ok(Reply::Json(json!({"error": "changed elsewhere", "name": base_of(&path)}), 409));
                    }
                    Some(_) => {}
                }
                // Kanban and Notes autosaves retain the current file. Other writes keep their existing history policy.
                if !path.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("kanban") || ext.eq_ignore_ascii_case("notes")) {
                    if is_editable(&path) || fs::metadata(&fpath).map_or(0, |m| m.len()) <= MAX_VERSIONED_OTHER {
                        self.keep_version(fid, &fpath)?;
                    } else {
                        self.copy_to_bin(&path, qs(q, "who").unwrap_or(""))?;
                    }
                }
                // Card 148 step 2e: a board's Bin list survives every save (a tab from before the Bin
                // drops it) and the server stamps newly binned cards itself.
                let kept = if is_board(&path) {
                    let who = qs(q, "who").unwrap_or("");
                    let now = format!("{}Z", crate::photos::routes::iso(now() as i64));
                    // Review M2: an unreadable board fails the save (never "no Bin"); M1/M3/M5: refused
                    // saves write nothing.
                    let refused = |(code, msg): crate::kanbanbin::Refused| Ok(Reply::Json(json!({"error": msg, "name": base_of(&path)}), code));
                    let stored = match crate::kanbanbin::read_board(&fpath) {
                        Ok(b) => b,
                        Err(e) => return refused(e),
                    };
                    match crate::kanbanbin::keep_bin(&stored, body, &now, who, &crate::auth::account_id(self, who)) {
                        Ok(kept) => kept,
                        Err(e) => return refused(e),
                    }
                } else {
                    None
                };
                let written = kept.as_deref().unwrap_or(body);
                self.write_file(&fpath, written)?;
                let mut answer = json!({"version": self.version_of(&fpath)?, "name": base_of(&path), "folder": parent_of(&path)});
                // Review round 3 (2g): the stored Bin's stamps come back with the save (no read back).
                if is_board(&path) {
                    answer["stamps"] = crate::kanbanbin::stamps(written);
                }
                ok(answer)
            }
            // Card 148 step 2f: one Kanban card's Bin op (bin / restore / delete forever), by its id.
            // Server time and caller; one write. Delete forever: only the board's owner (13g: the
            // account whose space holds it; a co-editor, or a server folder, is refused).
            (["kanban", card, what @ ("bin" | "restore" | "forget")], "POST") if is_board(&path) => {
                let who = qs(q, "who").unwrap_or("");
                let refused = |(code, msg): crate::kanbanbin::Refused| Ok(Reply::Json(json!({"error": msg}), code));
                if *what == "forget" && self.spaces && space_of(&path) != who {
                    return refused((403, "Only the owner of this board can delete a card forever."));
                }
                let stored = match crate::kanbanbin::read_board(&fpath) {
                    Ok(b) => b,
                    Err(e) => return refused(e),
                };
                let now = format!("{}Z", crate::photos::routes::iso(now() as i64));
                let id = card.parse::<u64>().unwrap_or(0);
                match crate::kanbanbin::item_op(&stored, what, id, qs(q, "binned"), &now, who, &crate::auth::account_id(self, who)) {
                    Ok((bytes, card)) => {
                        if let Some(b) = bytes {
                            self.write_file(&fpath, &b)?;
                        }
                        ok(json!({"ok": true, "card": card, "version": self.version_of(&fpath)?}))
                    }
                    Err(e) => refused(e),
                }
            }
            ([], "DELETE") => {
                let who = qs(q, "who").unwrap_or("");
                let name = self.to_bin_by(&path, index, who)?;
                ok(self.binned_for(&path, name, who, &Default::default()))
            }
            // Card 305: no `discard` route any more. A new file stays even if its tab is closed or
            // refreshed before anything is typed (James, card 293 Q2: made at Create, binned by hand).
            // ?from=<path it should be at> (an Undo: refused when it was moved or renamed since);
            // ?exact=1: that name or nothing, never "name (2)".
            (["rename"], "POST") => {
                still_at(&path, q)?;
                let folder = parent_of(&path);
                let (stem, ext) = renamed(&base_of(&path), &clean_name(qs(q, "name")));
                let name = if qs(q, "exact") == Some("1") {
                    self.reserve_exact(&folder, &stem, &ext, Some(&path))?
                } else {
                    self.reserve_name(&folder, &stem, &ext, Some(&path))?
                };
                let new = join(&folder, &name);
                if new != path {
                    with_sidecar(&fpath, &sidecar_of(&fpath), &self.full(&new), false)?;
                    crate::photos::file_moved(self, &path, &new);
                    index.insert(fid.to_string(), new.clone());
                    self.save_index(index)?;
                    crate::drive_activity::note_rename(self, qs(q, "who").unwrap_or(""), &path, &new);
                }
                ok(json!({"name": name, "id": fid}))
            }
            // ?from= and ?as=<name> (exactly that name there, or refused): an Undo moving it back.
            (["move"], "POST") => {
                still_at(&path, q)?;
                let folder = rel(qs(q, "folder"))?;
                self.need_folder(&folder)?;
                if folder == parent_of(&path) {
                    return ok(json!({"name": base_of(&path), "id": fid}));
                }
                self.not_busy_into(&folder)?;
                let name = match qs(q, "as") {
                    // Named as a rename would be: the file keeps its own extension, so a move
                    // can't turn report.xlsx into report.html.
                    Some(want) => {
                        let (stem, ext) = renamed(&base_of(&path), &clean_name(Some(want)));
                        self.reserve_exact(&folder, &stem, &ext, None)?
                    }
                    None => {
                        let (stem, ext) = split_existing(&base_of(&path));
                        self.reserve_name(&folder, &stem, &ext, None)?
                    }
                };
                if crosses(&fpath, &self.full(&folder)) {
                    // Across disks: a transfer job (card 179), the id follows when it lands.
                    return self.job_on_claim(false, &path, &join(&folder, &name), q);
                }
                with_sidecar(&fpath, &sidecar_of(&fpath), &self.full(&folder).join(&name), false)?;
                let new = join(&folder, &name);
                index.insert(fid.to_string(), new.clone());
                self.save_index(index)?;
                crate::photos::file_moved(self, &path, &new);
                // Card 303 S2 (I2): landed, so sharing ends now if it crossed into or out of a drive.
                crate::sharing::after_move_landed(self, &path, &new)?;
                crate::drive_activity::note_moves(self, qs(q, "who").unwrap_or(""), &[(path.clone(), new)]);
                ok(json!({"name": name, "id": fid}))
            }
            (["copy"], "POST") => {
                let parent = parent_of(&path);
                let folder = rel(Some(qs(q, "folder").unwrap_or(&parent)))?;
                self.need_folder(&folder)?;
                let (mut stem, ext) = split_existing(&base_of(&path));
                if folder == parent {
                    stem = format!("Copy of {stem}");
                }
                self.not_busy_into(&folder)?;
                // Card 277: final, not journaled: a same-disk copy writes into this very file
                // (fs::copy keeps its inode), so it IS the copy, even an empty one. A transfer
                // job (below) hands it to its own record.
                let name = self.claim_name(&folder, &stem, &ext, None)?;
                if crosses(&fpath, &self.full(&folder)) || fs::metadata(&fpath)?.len() > BIG_FILE {
                    return self.job_on_claim(true, &path, &join(&folder, &name), q);
                }
                with_sidecar(&fpath, &sidecar_of(&fpath), &self.full(&folder).join(&name), true)?;
                let new_id = random_hex(8);
                index.insert(new_id.clone(), join(&folder, &name));
                self.save_index(index)?;
                ok(json!({"id": new_id, "name": name}))
            }
            (["versions"], "GET") => ok(Value::Array(self.version_list(fid)?)),
            (["versions", v], "GET") => {
                let vdir = self.versions().join(fid);
                if !version_names(&vdir).iter().any(|n| n == v) {
                    return Err(Bad::new(404, "no such version"));
                }
                let data = fs::read(vdir.join(v))?;
                Ok(Reply::File { data, name: base_of(&path), version: String::new(), folder: String::new(), modified: 0 })
            }
            // Version history in one reply: the file as it is now, and its earlier versions.
            // Paged with `before=<v>` (versions older than v) and `limit` (default 100, at most
            // 500); `more` says whether older ones are left. `can_restore` comes from the caller's
            // role (main.rs sets it), so the app never guesses.
            (["history"], "GET") => {
                let limit = qs(q, "limit").and_then(|l| l.parse::<usize>().ok()).unwrap_or(HISTORY_PAGE).clamp(1, 500);
                let mut all = self.version_list(fid)?;
                if let Some(b) = qs(q, "before") {
                    let at = all.iter().position(|e| e["v"] == b).ok_or_else(|| Bad::new(404, "no such version"))?;
                    all.drain(..=at);
                }
                let more = all.len() > limit;
                all.truncate(limit);
                let m = fs::metadata(&fpath)?;
                let meta = self.load_json(&self.versions().join(fid).join(VERSIONS_META));
                let cur = meta.get("current");
                ok(json!({
                    "current": {
                        "saved": mtime(&m).0, "size": m.len(), "version": self.version_of(&fpath)?,
                        "colour": crate::auth::colour_of(self, &crate::spaces::last_change(self, fid).map(|c| c.0).unwrap_or_default()),
                        "author": crate::spaces::last_change(self, fid).map(|c| c.0).unwrap_or_default(),
                        "name": cur.and_then(|c| c["name"].as_str()).unwrap_or(""),
                        "restored_from": cur.and_then(|c| c.get("restored_from")).cloned().unwrap_or(Value::Null),
                    },
                    "versions": all,
                    "more": more,
                    "can_restore": qs(q, "can_restore") != Some("0"),
                }))
            }
            (["versions", v, "name"], "POST") => {
                self.name_version(fid, v, qs(q, "name").unwrap_or(""))?;
                ok(json!({"ok": true}))
            }
            // Puts an earlier version back as a new version: the current one is kept first, so
            // nothing is lost and a restore can itself be undone.
            (["versions", v, "restore"], "POST") => {
                let vdir = self.versions().join(fid);
                if !version_names(&vdir).iter().any(|n| n == v) {
                    return Err(Bad::new(404, "no such version"));
                }
                let data = fs::read(vdir.join(v))?;
                let mut meta = self.load_json(&vdir.join(VERSIONS_META));
                let from = meta.get(*v).and_then(|e| e["saved"].as_i64());
                // The file as it was just before the restore is kept as a "Before restore"
                // version (never thinned), so the app's Undo restores that one.
                if let Value::Object(c) = meta.entry("current").or_insert_with(|| json!({})) {
                    c.insert("auto".into(), json!("before-restore"));
                }
                fs::create_dir_all(&vdir)?;
                self.save_json(&vdir.join(VERSIONS_META), &Value::Object(meta))?;
                self.keep_version(fid, &fpath)?;
                self.write_file(&fpath, &data)?;
                let mut meta = self.load_json(&vdir.join(VERSIONS_META));
                meta.insert("current".into(), json!({"restored_from": from}));
                self.save_json(&vdir.join(VERSIONS_META), &Value::Object(meta))?;
                ok(json!({"version": self.version_of(&fpath)?, "name": base_of(&path), "folder": parent_of(&path)}))
            }
            _ => Err(Bad::new(404, "not found")),
        }
    }

    fn route_folders(&self, method: &str, p: &[String], q: &HashMap<String, String>, index: &mut Index) -> R<Reply> {
        let action = p.get(1).map(String::as_str).unwrap_or("");
        if action.is_empty() && method == "POST" {
            let parent = rel(qs(q, "path"))?;
            self.need_folder(&parent)?;
            // Card 177 B2: nothing new goes into a folder that is being moved.
            self.not_busy_into(&parent)?;
            if self.spaces && parent.is_empty() {
                return Err(Bad::new(400, "Folders go inside someone's own folder."));
            }
            let made = self.claim_folder(&parent, qs(q, "name"))?;
            // Card 187: no walk per request, so the new folder gets its id now (write-through).
            let mut ids = self.load_folders();
            // A held id at that path is not this new folder's (card 177 r3): it gets its own.
            if !ids.iter().any(|(id, p)| *p == made && !self.held('d', id)) {
                ids.insert(random_hex(8), made.clone());
                self.save_folders(&ids)?;
            }
            return Ok(Reply::Json(json!({"path": made}), 201));
        }
        let path = rel(qs(q, "path"))?;
        if path.is_empty() {
            return Err(Bad::new(400, "the top folder can't be changed"));
        }
        self.need_folder(&path)?;
        if self.spaces && !path.contains('/') {
            return Err(Bad::new(400, "A person's own folder can't be changed."));
        }
        if (crate::mounts::private_path(&path) && path.split('/').count() <= 3)
            || (!path.contains('/') && self.full(&crate::mounts::account_mount_dir(&path)).symlink_metadata().is_ok())
        {
            return Err(Bad::new(403, "The deployment manages this mount folder."));
        }
        let folder_ids = self.synced_folders()?;
        let fid = folder_ids.iter().find(|(_, p)| **p == path).map(|(k, _)| k.clone()).unwrap_or_default();
        // ?id=<the folder's id> (an Undo): the folder at `path` must still be the one the action
        // being undone moved or renamed, not another that has taken its name since.
        if qs(q, "id").is_some_and(|want| want != fid) {
            return Err(Bad::new(409, format!("\u{201c}{}\u{201d} has been moved or renamed since, so it was left where it is.", base_of(&path))));
        }
        if method != "GET" {
            self.not_busy(&path)?;
        }
        match (action, method) {
            // ?if_empty=1 (an Undo of New folder): refused once something has been put in it.
            ("", "DELETE") => {
                if qs(q, "if_empty") == Some("1")
                    && fs::read_dir(self.full(&path))?.flatten().any(|e| !e.file_name().to_string_lossy().starts_with('.'))
                {
                    return Err(Bad::new(409, format!("\u{201c}{}\u{201d} has things in it now, so it was left as it is.", base_of(&path))));
                }
                let who = qs(q, "who").unwrap_or("");
                let name = self.to_bin_by(&path, index, who)?;
                ok(self.binned_for(&path, name, who, &Default::default()))
            }
            // ?exact=1 (an Undo): that name or nothing.
            ("rename", "POST") => {
                let want = clean_name(qs(q, "name"));
                if want == base_of(&path) {
                    return ok(json!({"path": path}));
                }
                let parent = parent_of(&path);
                let free = if qs(q, "exact") == Some("1") { self.exact_folder_name(&parent, &want)? } else { self.free_folder_name(&parent, &want)? };
                let new = join(&parent, &free);
                fs::rename(self.full(&path), self.full(&new))?;
                self.moved_prefix(index, &path, &new)?;
                crate::drive_activity::note_rename(self, qs(q, "who").unwrap_or(""), &path, &new);
                ok(json!({"path": new, "id": fid}))
            }
            ("move" | "copy", "POST") => {
                let to = rel(qs(q, "to"))?;
                self.need_folder(&to)?;
                if to == path || to.starts_with(&format!("{path}/")) {
                    return Err(Bad::new(400, "a folder can't go inside itself"));
                }
                if action == "move" && to == parent_of(&path) {
                    return ok(json!({"path": path}));
                }
                self.not_busy_into(&to)?;
                // ?as=<name> (an Undo moving it back): exactly that name there, or refused.
                let free = match qs(q, "as") {
                    Some(want) => self.exact_folder_name(&to, &clean_name(Some(want)))?,
                    None => self.free_folder_name(&to, &base_of(&path))?,
                };
                let new = join(&to, &free);
                // A copy, or a move across disks, is a transfer job (card 179): never copied
                // under the store lock.
                let cross = crosses(&self.full(&path), &self.full(&to));
                if action == "copy" && !cross && transfer::small(&self.full(&path)) {
                    // A small copy on one disk: done now, as before.
                    transfer::copy_run(&self.full(&path), &self.full(&new), &Default::default())?;
                    return ok(json!({"path": new}));
                }
                if action == "copy" || cross {
                    return self.begin_transfer(action == "copy", &path, &new, None, qs(q, "who").unwrap_or(""));
                }
                fs::rename(self.full(&path), self.full(&new))?;
                self.moved_prefix(index, &path, &new)?;
                crate::sharing::after_move_landed(self, &path, &new)?;
                crate::drive_activity::note_moves(self, qs(q, "who").unwrap_or(""), &[(path.clone(), new.clone())]);
                ok(json!({"path": new, "id": fid}))
            }
            _ => Err(Bad::new(404, "not found")),
        }
    }

    /// The bin of `space` (q "space"; "" without spaces). Old things are cleared out first.
    /// Brings `space`'s Bin records in line with its bin folders (the listing and the hourly job
    /// both start here): an interrupted put-back is undone, an item with no record is dated from
    /// now ("first seen", never its modified time), a record whose item never arrived goes after a
    /// few minutes (only while its bin is there: an unmounted share keeps its records), and
    /// deletions a restart cut off are finished. Returns each item's bin, and whether `bins` changed.
    fn bin_tidy(&self, space: &str, bins: &mut Map<String, Value>, now_s: i64, listing: &BinListing) -> (BTreeMap<String, PathBuf>, bool) {
        let prefix = format!("{space}/");
        let mine = |k: &str| -> bool { if self.spaces { k.strip_prefix(&prefix).is_some_and(|r| !r.contains('/')) } else { !k.contains('/') } };
        let mut changed = false;
        // A put-back cut off by a restart: clear its marker and what it left behind.
        for (k, info) in bins.iter_mut() {
            if mine(k) && info.get("restoring").is_some() && info.get("boot").and_then(Value::as_str) != Some(BOOT.as_str()) {
                self.undo_restoring(info);
                changed = true;
            }
        }
        // Every item in the space's bins (its own and its server folders'), and which bin holds it,
        // from the listing (made before the lock by the hourly job).
        let where_: BTreeMap<String, PathBuf> = listing.where_.iter().map(|(n, (d, _))| (n.clone(), d.clone())).collect();
        let unreadable = !listing.unavailable.is_empty();
        let mut leftovers = Vec::new();
        for t in &listing.tombs {
            let n = t.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !n.starts_with(&format!(".purging-{}-", BOOT.as_str())) && !purge::removing(t) {
                purge::mark(t);
                leftovers.push(t.clone());
            }
        }
        if !leftovers.is_empty() {
            // Deletions a restart cut off: finished without the store lock.
            std::thread::spawn(move || {
                leftovers.into_iter().for_each(|p| {
                    purge::remove_aside(p);
                })
            });
        }
        let rel_of = |dir: &Path| dir.strip_prefix(&self.root).map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
        // Something in a bin without a record (put there by hand, or cut off by a crash) counts
        // from when it was first seen, never from its own modified time: a rename keeps an old
        // file's time, which would delete it at once.
        for (n, dir) in &where_ {
            let k = self.bin_key(space, n);
            // (Still there: it may have been put back since the listing.)
            if !bins.contains_key(&k) && fs::symlink_metadata(dir.join(n)).is_ok() {
                bins.insert(k, json!({"original": n, "deleted": now_s, "files": {}, "folders": {}, "first_seen": true, "bin": rel_of(dir)}));
                changed = true;
            }
        }
        // A record whose item never arrived (a crash between record and move): dropped after a few
        // minutes, but only when its own bin was listed without error just now (never a bin that
        // is unmounted, unreadable, timed out, or a link): an unavailable bin keeps its records.
        let stale: Vec<String> = bins
            .iter()
            .filter(|(k, info)| {
                mine(k)
                    && !unreadable
                    && !where_.contains_key(&k[if self.spaces { prefix.len() } else { 0 }..])
                    && info.get("restoring").is_none()
                    // Card 381 B: a journalled forget goes only with its versions (below).
                    && info.get("forgetting").is_none()
                    && info.get("deleted").and_then(Value::as_i64).is_some_and(|d| d < now_s - 300)
                    && listing.listed.contains(&self.record_bin(space, info))
                    // The listing was made before the lock: still missing now (an error that
                    // isn't "not found" proves nothing: kept).
                    && fs::symlink_metadata(self.record_bin(space, info).join(&k[if self.spaces { prefix.len() } else { 0 }..]))
                        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in stale {
            bins.remove(&k);
            changed = true;
        }
        // Card 381 B: a Delete forever journalled ("forgetting", saved before the item's rename)
        // whose item is still there never started: the mark goes. One whose item is gone is
        // finished by the hourly job under the store lock ([`Self::sweep_journalled`]).
        for (k, info) in bins.iter_mut() {
            if mine(k) && info.get("forgetting").is_some() {
                let item_bin = self.record_bin(space, info);
                if fs::symlink_metadata(item_bin.join(&k[if self.spaces { prefix.len() } else { 0 }..])).is_ok() {
                    if let Some(o) = info.as_object_mut() {
                        o.remove("forgetting");
                    }
                    changed = true;
                }
            }
        }
        (where_, changed)
    }

    /// Card 381 B (data review MUST 1, 3): finishes Delete forevers a crash cut off. Called by the
    /// hourly job UNDER the store lock, on bin.json as read (nobody wrote it since): a record still
    /// marked "forgetting" (never one being put back, never one of `skip`, picked this batch)
    /// whose item is surely gone now (not found, its bin listed without error) has its files'
    /// version folders set aside, then goes. Never touched: an id the live file list or the held
    /// ids name, or that any other Bin record names (that item may still be put back).
    /// Anything unreadable keeps every record and folder. True when `bins` changed.
    pub(crate) fn sweep_journalled(&self, space: &str, bins: &mut Map<String, Value>, listing: &BinListing, skip: &[String]) -> bool {
        if !listing.unavailable.is_empty() {
            return false;
        }
        let prefix = format!("{space}/");
        let name_of = |k: &str| -> Option<String> {
            let n = if self.spaces { k.strip_prefix(&prefix)? } else { k };
            (!n.contains('/')).then(|| n.to_string())
        };
        let gone: Vec<String> = bins
            .iter()
            .filter(|(_, i)| i.get("forgetting").is_some() && i.get("restoring").is_none())
            .filter_map(|(k, i)| {
                let n = name_of(k).filter(|n| !skip.contains(n))?;
                let item_bin = self.record_bin(space, i);
                (listing.listed.contains(&item_bin) && fs::symlink_metadata(item_bin.join(&n)).is_err_and(|e| e.kind() == io::ErrorKind::NotFound))
                    .then(|| k.clone())
            })
            .collect();
        if gone.is_empty() {
            return false;
        }
        let Ok(mut keep) = self.live_ids() else { return false };
        // Every other record's ids (any space): that item may still be put back with them.
        for (k, i) in bins.iter() {
            if !gone.contains(k) {
                keep.extend(
                    i.get("files").and_then(Value::as_object).into_iter().flat_map(|m| m.values()).filter_map(Value::as_str).map(str::to_string),
                );
            }
        }
        let mut changed = false;
        for k in gone {
            if self.sweep_versions(&bins[&k], &keep) {
                bins.remove(&k);
                changed = true;
            }
        }
        changed
    }

    /// Card 381 B: every id a file may still be using: the file list's and the held (missing
    /// for now) ones. An unreadable file list or held list is an error, never "none".
    fn live_ids(&self) -> io::Result<BTreeSet<String>> {
        let mut live: BTreeSet<String> = self.try_load_json(&self.index_path())?.into_iter().map(|(id, _)| id).collect();
        live.extend(self.load_missing_writable()?.into_iter().map(|(id, _)| id));
        Ok(live)
    }

    /// Card 381 B: sets aside the version folders of a journalled forget's files (the hourly job
    /// deletes `.purging-…` folders there); `live` ids and anything that isn't one plain name are
    /// never touched. True when every folder is gone (moved now, or not there).
    fn sweep_versions(&self, info: &Value, live: &BTreeSet<String>) -> bool {
        let mut all = true;
        for id in info.get("files").and_then(Value::as_object).into_iter().flat_map(|m| m.values()).filter_map(Value::as_str) {
            if live.contains(id) {
                continue;
            }
            if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                all = false;
                continue;
            }
            match fs::rename(self.versions().join(id), self.versions().join(format!(".purging-{}-{}", BOOT.as_str(), random_hex(6)))) {
                Ok(()) => {}
                // Never kept, or set aside before the crash.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => {
                    eprintln!("bin clean-up: could not set aside versions {id} ({e}); kept for the next run");
                    all = false;
                    continue;
                }
            }
            crate::thumbs::forget(self, id);
            crate::commenting::forget_file(self, id);
            #[cfg(test)]
            crash_point();
        }
        all
    }

    /// Card 381 B: journals a Delete forever: the Bin records of `names` are marked "forgetting"
    /// and bin.json is saved BEFORE any of them is renamed, so a crash between an item's rename and
    /// its versions' leaves a record the hourly job finishes ([`Self::bin_tidy`]). A failed save
    /// is an error: nothing is renamed.
    fn journal_forget(&self, space: &str, names: &[String], bins: &mut Map<String, Value>) -> io::Result<()> {
        let mut any = false;
        for n in names {
            if let Some(Value::Object(o)) = bins.get_mut(&self.bin_key(space, n)) {
                o.insert("forgetting".into(), json!(BOOT.as_str()));
                any = true;
            }
        }
        if any {
            let record = Value::Object(std::mem::take(bins));
            let saved = self.save_json(&self.bin_index_path(), &record);
            if let Value::Object(m) = record {
                *bins = m;
            }
            saved?;
        }
        #[cfg(test)]
        crash_point();
        Ok(())
    }

    /// Card 381 B (data review MUST 1): a put-back of an item whose record is still journalled
    /// (a Delete forever a crash cut off before its rename) clears the mark and saves bin.json
    /// BEFORE anything moves: a crash after the move must never leave a marked record whose item
    /// is gone, which the hourly job would finish by deleting the put-back files' history.
    /// A failed save is an error: nothing moves.
    pub(crate) fn unmark_put_back(&self, keys: &[String], bins: &mut Map<String, Value>) -> io::Result<()> {
        let mut any = false;
        for k in keys {
            if let Some(Value::Object(o)) = bins.get_mut(k) {
                any |= o.remove("forgetting").is_some();
            }
        }
        if any {
            let record = Value::Object(std::mem::take(bins));
            let saved = self.save_json(&self.bin_index_path(), &record);
            if let Value::Object(m) = record {
                *bins = m;
            }
            saved?;
        }
        Ok(())
    }

    /// The marks [`Self::journal_forget`] left on records of `names` that were not forgotten.
    fn unjournal_forget(&self, space: &str, names: &[String], bins: &mut Map<String, Value>) {
        for n in names {
            if let Some(Value::Object(o)) = bins.get_mut(&self.bin_key(space, n)) {
                o.remove("forgetting");
            }
        }
    }

    /// The Bin page's listing (GET /api/bin), made by the caller WITHOUT the store lock (bins on
    /// server folders may be slow shares); None for a request that isn't a valid Bin page.
    pub(crate) fn bin_page_listing(&self, q: &HashMap<String, String>) -> Option<BinListing> {
        let space = if self.spaces { rel(qs(q, "space")).ok()? } else { String::new() };
        if self.spaces && (space.is_empty() || space.contains('/')) {
            return None;
        }
        Some(self.list_space_bins(&space))
    }

    /// GET /api/bin with a listing made before the store lock ([`Self::bin_page_listing`]); the
    /// caller holds the lock now.
    pub(crate) fn bin_page(&self, q: &HashMap<String, String>, listing: BinListing) -> R<Reply> {
        fs::create_dir_all(self.meta())?;
        self.route_bin("GET", &["bin".to_string()], q, &mut self.load_index(), Some(listing))
    }

    fn route_bin(&self, method: &str, p: &[String], q: &HashMap<String, String>, index: &mut Index, listed: Option<BinListing>) -> R<Reply> {
        self.route_bin_with(method, p, q, index, listed, &[])
    }

    /// [`Self::route_bin`] with the request body (the batch call's names).
    fn route_bin_with(
        &self,
        method: &str,
        p: &[String],
        q: &HashMap<String, String>,
        index: &mut Index,
        listed: Option<BinListing>,
        body: &[u8],
    ) -> R<Reply> {
        let space = if self.spaces { rel(qs(q, "space"))? } else { String::new() };
        if self.spaces && (space.is_empty() || space.contains('/')) {
            return Err(Bad::new(400, "which bin?"));
        }
        // Whose Bin this is, and who is asking (from the session, set by the gate): the owner of
        // the space does anything; someone else (a co-editor who deleted there) only sees and
        // puts back their own deletes, while they still have Edit (store/binroles.rs).
        let who = qs(q, "who").unwrap_or("");
        let binroles::BinWho { foreign, access, may_forget, drive } = self.bin_who(&space, who)?;
        // Card 381 B: an unreadable bin.json is an error, never an empty map (the tidy below would
        // re-date every item and save over every record).
        let mut bins = self.try_load_json(&self.bin_index_path())?;
        let now_s = now() as i64;
        let listing = listed.unwrap_or_else(|| self.list_space_bins(&space));
        let (where_, changed) = self.bin_tidy(&space, &mut bins, now_s, &listing);
        if changed {
            self.save_json(&self.bin_index_path(), &Value::Object(bins.clone()))?;
        }
        let present: Vec<String> = where_.keys().cloned().collect();
        let bin_of = |name: &str| -> PathBuf { where_.get(name).cloned().unwrap_or_else(|| self.bin(&space)) };
        // Being put back (copying): never deleted meanwhile.
        let busy = |bins: &Map<String, Value>, name: &str| bins.get(&self.bin_key(&space, name)).is_some_and(|i| i.get("restoring").is_some());
        // Nothing is deleted for good here (card 148 step 0): the hourly job does it, behind its
        // clock guard ([`Store::purge_bins`]). The listing itself never fails on one item.
        let sub: Vec<&str> = p[1..].iter().map(String::as_str).collect();
        // One item of this Bin a foreign person may not touch is "not in the bin" (it is never named);
        // one that was theirs but whose place they can't edit any more is a plain 403.
        let allowed = |bins: &Map<String, Value>, name: &str| -> R<()> {
            let Some(a) = &access else { return Ok(()) };
            let info = bins.get(&self.bin_key(&space, name)).cloned().unwrap_or(json!({}));
            match self.deleter_may(a, who, &info) {
                binroles::Mine::Yes => Ok(()),
                binroles::Mine::Lost => Err(Bad::new(403, "You can't put that back any more: you no longer have edit access to where it was.")),
                binroles::Mine::No => Err(Bad::new(404, "That isn't in the Bin any more.")),
            }
        };
        let owner_only = || {
            if drive {
                Bad::new(403, "Only a Manager can delete things in this drive's Bin for good.")
            } else {
                Bad::new(403, "Only its owner can delete things there for good.")
            }
        };
        match (sub.as_slice(), method) {
            ([], "GET") => {
                let rows = self.bin_rows(&space, who, q, &bins, &where_, access.as_ref());
                let rows = self.bin_page_of(rows, q);
                // Names under their space's own view: someone else's Bin shows places from the shared folder on.
                let other = (!foreign && self.spaces && !who.is_empty() && qs(q, "shared") == Some("1")).then(|| self.bin_access(who));
                // An account that has been removed since: "a former user" (its name goes with it).
                let users: BTreeSet<String> = crate::auth::users(self).into_iter().map(|u| u.username).collect();
                let ids: BTreeSet<String> = users.iter().map(|n| crate::auth::account_id(self, n)).collect();
                let out: Vec<Value> = rows
                    .iter()
                    .map(|r| {
                        let mut v = self.bin_row_json(r, now_s, if r.space != space || foreign { other.as_ref().or(access.as_ref()) } else { None });
                        let id = r.info.get("deleted_by_id").and_then(Value::as_str);
                        if v["deleted_by"].as_str().is_some_and(|by| !users.contains(by)) || id.is_some_and(|i| !ids.contains(i)) {
                            v["deleted_by"] = json!("a former user");
                        }
                        v
                    })
                    .collect();
                ok(Value::Array(out))
            }
            (["restore"], "POST") => {
                let name = qs(q, "name").unwrap_or("");
                if !present.iter().any(|n| n == name) || name.contains('/') {
                    return Err(Bad::new(404, "That isn't in the Bin any more."));
                }
                allowed(&bins, name)?;
                let r = self.restore_one(&space, name, &bin_of(name), &mut bins, index, q, foreign, access.as_ref())?;
                if matches!(r, Reply::Json(_, 200)) {
                    crate::drive_activity::note_items(self, qs(q, "who").unwrap_or(""), "restored", &[format!("{space}/{name}")]);
                }
                Ok(r)
            }
            // Many at once: {"names": [...]} (at most BATCH_NAMES), one answer per name, none stops
            // the others. "op": "restore" (the same rules as one) or "forget" (owner only).
            (["batch"], "POST") => {
                let v: Value = serde_json::from_slice(body).map_err(|_| Bad::new(400, "bad request"))?;
                let names: Vec<String> = v["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect();
                if names.is_empty() || names.len() > binroles::BATCH_NAMES {
                    return Err(Bad::new(400, format!("Send between 1 and {} names.", binroles::BATCH_NAMES)));
                }
                let op = v["op"].as_str().unwrap_or("");
                if !matches!(op, "restore" | "forget") {
                    return Err(Bad::new(400, "op must be restore or forget"));
                }
                if op == "forget" && !may_forget {
                    return Err(owner_only());
                }
                let mut results = Vec::new();
                let mut seen = BTreeSet::new();
                let mut restored = Vec::new();
                if op == "forget" {
                    // Only items in the Bin now: a record whose item never arrived may be a live file's.
                    let here: Vec<String> = names.iter().filter(|n| present.contains(n) && !busy(&bins, n)).cloned().collect();
                    self.journal_forget(&space, &here, &mut bins)?;
                }
                for name in names.clone() {
                    let one: R<Value> = (|| {
                        if !seen.insert(name.clone()) {
                            return Err(Bad::new(409, "That name was sent twice."));
                        }
                        if !present.contains(&name) || name.contains('/') {
                            return Err(Bad::new(404, "That isn't in the Bin any more."));
                        }
                        allowed(&bins, &name)?;
                        if op == "restore" {
                            match self.restore_one(&space, &name, &bin_of(&name), &mut bins, index, q, foreign, access.as_ref())? {
                                Reply::Json(v, 200) => Ok(v),
                                Reply::Json(v, code) => Err(Bad::new(code, v["error"].as_str().unwrap_or("not done"))),
                                _ => Err(Bad::new(500, "not done")),
                            }
                        } else if busy(&bins, &name) {
                            Err(Bad::new(409, "That is being put back."))
                        } else {
                            self.forget(&bin_of(&name), &space, &name, &mut bins).map(|()| json!({})).map_err(|e| Bad::new(500, e.to_string()))
                        }
                    })();
                    results.push(match one {
                        Ok(mut v) => {
                            if op == "restore" {
                                restored.push(format!("{space}/{name}"));
                            }
                            v["name"] = json!(name);
                            v["ok"] = json!(true);
                            v
                        }
                        Err(b) => json!({"name": name, "ok": false, "code": b.code, "error": b.msg}),
                    });
                }
                if op == "forget" {
                    self.unjournal_forget(&space, &names, &mut bins);
                    self.save_json(&self.bin_index_path(), &Value::Object(bins))?;
                }
                crate::drive_activity::note_items(self, qs(q, "who").unwrap_or(""), "restored", &restored);
                ok(json!({ "results": results }))
            }
            ([], "DELETE") => {
                if !may_forget {
                    return Err(owner_only());
                }
                let names: Vec<String> = match qs(q, "name") {
                    Some(n) => vec![n.to_string()],
                    None => present.clone(),
                };
                let names: Vec<String> = names.into_iter().filter(|n| present.contains(n) && !n.contains('/') && !busy(&bins, n)).collect();
                self.journal_forget(&space, &names, &mut bins)?;
                for name in &names {
                    if let Err(e) = self.forget(&bin_of(name), &space, name, &mut bins) {
                        eprintln!("bin: couldn't delete {name}: {e}");
                    }
                }
                self.unjournal_forget(&space, &names, &mut bins);
                self.save_json(&self.bin_index_path(), &Value::Object(bins))?;
                ok(json!({"ok": true}))
            }
            _ => Err(Bad::new(404, "not found")),
        }
    }

    /// Puts Bin item `name` (in `bin`) back, as `POST bin/restore` and the batch call do: the
    /// caller has already checked the person may. An Undo (?expect=<where it was>&exact=1) puts
    /// back exactly what it binned, exactly where it was, or says why not: never somewhere else
    /// or under another name. Someone who isn't the Bin's owner (`foreign`) never has it land at
    /// the top of the owner's files when its folder is gone (409 instead), and is told the place
    /// from the shared folder's name on, never the folders above it.
    #[allow(clippy::too_many_arguments)]
    fn restore_one(
        &self,
        space: &str,
        name: &str,
        bin: &Path,
        bins: &mut Map<String, Value>,
        index: &mut Index,
        q: &HashMap<String, String>,
        foreign: bool,
        access: Option<&crate::sharing::Access>,
    ) -> R<Reply> {
        let key = self.bin_key(space, name);
        // Card 381 B: a leftover "forgetting" mark goes (saved) before anything moves.
        self.unmark_put_back(std::slice::from_ref(&key), bins)?;
        let info = bins.get(&key).cloned().unwrap_or(json!({}));
        let exact = qs(q, "exact") == Some("1");
        // A person who isn't the owner was told the place from the shared folder's name on.
        let original = info.get("original").and_then(Value::as_str).unwrap_or(name);
        let expect = match (qs(q, "expect"), access) {
            (Some(e), Some(a)) if foreign && e == crate::hidepath::shown_for_bin(self, a.me(), original) => Some(original),
            (e, _) => e,
        };
        let target = match self.back_target(space, name, bin, &info, expect, exact, foreign)? {
            // Only the owner's own (pre-share-Bin) items are copied back; a co-editor would be told
            // full paths in the reply and the transfer record, so never from someone else.
            Back::Copy(..) if foreign => return Err(Bad::new(409, "That can't be put back from here.")),
            Back::Copy(folder, original) => {
                return self.restore_by_copy(bins, &key, &info, bin, name, &folder, &original, exact, qs(q, "who").unwrap_or(""));
            }
            Back::To(target) => target,
        };
        self.move_back(bin, name, &target)?;
        #[cfg(test)]
        crash_point();
        self.put_ids_back(&info, &target, index)?;
        bins.remove(&key);
        self.save_json(&self.bin_index_path(), &Value::Object(bins.clone()))?;
        let shown = match (foreign, access) {
            (true, Some(a)) => crate::hidepath::shown_for_bin(self, a.me(), &target),
            _ => target,
        };
        ok(json!({"path": shown}))
    }

    /// Where Bin item `name` (in `bin`, record `info`) goes back to, its name reserved (a file's
    /// by creating it empty). `expect` = where the caller says it was (409 if something else is
    /// in the Bin under that name); `exact` = that very name or 409, otherwise the next free
    /// numbered one; `stay` = its own folder or 409, otherwise a gone folder means the top of the
    /// space. Shared by `POST bin/restore` and the restore-many job (card 189).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn back_target(&self, space: &str, name: &str, bin: &Path, info: &Value, expect: Option<&str>, exact: bool, stay: bool) -> R<Back> {
        let original = info.get("original").and_then(Value::as_str).unwrap_or(name).to_string();
        if info.get("restoring").is_some() {
            return Err(Bad::new(409, "That is already being put back."));
        }
        if expect.is_some_and(|e| e != original) {
            return Err(Bad::new(409, "That isn't in the bin any more."));
        }
        let mut folder = parent_of(&original);
        let private = crate::mounts::private_path(&original);
        if private {
            let grant = self.spaces
                && space_of(&original) == space
                && (test_grant()
                    || crate::auth::users(self)
                        .iter()
                        .find(|u| u.username == space)
                        .is_some_and(|u| crate::mounts::choices(self, u).values().any(|root| crate::mounts::within(&folder, root))));
            if !grant {
                return Err(Bad::new(409, "The original account mount is unavailable."));
            }
        }
        if !self.full(&folder).is_dir() || !self.no_links(&folder) || (self.spaces && space_of(&folder) != space) {
            if exact || stay || private {
                return Err(Bad::new(409, format!("The folder \u{201c}{}\u{201d} was in isn't there any more.", base_of(&original))));
            }
            folder = space.to_string();
        }
        let src = bin.join(name);
        if crosses(&src, &self.full(&folder)) {
            // Only an item in the account's own bin (binned before shares had their own
            // Bin) is ever copied back; a share's Bin item goes back by rename or not at all.
            if bin != self.bin(space).as_path() {
                return Err(Bad::new(409, "That can't be put back from here."));
            }
            return Ok(Back::Copy(folder, original));
        }
        let free = if src.is_dir() {
            if exact { self.exact_folder_name(&folder, &base_of(&original))? } else { self.free_folder_name(&folder, &base_of(&original))? }
        } else {
            let (stem, ext) = split_existing(&base_of(&original));
            if exact { self.reserve_exact(&folder, &stem, &ext, None)? } else { self.reserve_name(&folder, &stem, &ext, None)? }
        };
        Ok(Back::To(join(&folder, &free)))
    }

    /// Moves Bin item `name` to `target` (from [`Self::back_target`]); a picture's edits come too.
    pub(crate) fn move_back(&self, bin: &Path, name: &str, target: &str) -> R<()> {
        let src = bin.join(name);
        if src.is_dir() {
            fs::rename(&src, self.full(target))?;
            Ok(())
        } else {
            with_sidecar(&src, &binned_sidecar(bin, name), &self.full(target), false)
        }
    }

    /// The ids of what was binned come back with it: versions and sharing are kept.
    fn put_ids_back(&self, info: &Value, target: &str, index: &mut Index) -> io::Result<()> {
        let at = |sub: &str| if sub.is_empty() { target.to_string() } else { format!("{target}/{sub}") };
        if let Some(ids) = info.get("files").and_then(Value::as_object) {
            for (sub, id) in ids {
                if let Some(id) = id.as_str() {
                    index.retain(|_, p| *p != at(sub));
                    index.insert(id.to_string(), at(sub));
                }
            }
            self.save_index(index)?;
        }
        if let Some(ids) = info.get("folders").and_then(Value::as_object) {
            let mut folders = self.load_folders();
            for (sub, id) in ids {
                if let Some(id) = id.as_str() {
                    folders.retain(|_, p| *p != at(sub));
                    folders.insert(id.to_string(), at(sub));
                }
            }
            self.save_folders(&folders)?;
        }
        Ok(())
    }

    /// Puts back something in the account's own bin whose folder is on another disk (an item
    /// binned before server folders had their own Bin): the name is reserved and the record
    /// marked (with this process's id) now; the copy runs on its own thread WITHOUT the store
    /// lock, and only the last step takes it. Answers at once with `"copying": true`. The mark
    /// goes into the caller's `bins` too, so a later save of that list in the same call (a batch
    /// putting back the next item) keeps it.
    #[allow(clippy::too_many_arguments)]
    fn restore_by_copy(
        &self,
        bins: &mut Map<String, Value>,
        key: &str,
        info: &Value,
        bin: &Path,
        name: &str,
        folder: &str,
        original: &str,
        exact: bool,
        who: &str,
    ) -> R<Reply> {
        use std::os::unix::fs::MetadataExt;
        let src = bin.join(name);
        let is_dir = fs::symlink_metadata(&src)?.is_dir();
        let (target, claim) = if is_dir {
            let free = if exact { self.exact_folder_name(folder, &base_of(original))? } else { self.free_folder_name(folder, &base_of(original))? };
            (join(folder, &free), None)
        } else {
            // claim_* reserves the name with an empty file; the copy replaces exactly that file.
            let (stem, ext) = split_existing(&base_of(original));
            let claimed = if exact { self.reserve_exact(folder, &stem, &ext, None)? } else { self.reserve_name(folder, &stem, &ext, None)? };
            let t = join(folder, &claimed);
            let ino = fs::symlink_metadata(self.full(&t))?.ino();
            (t, Some(ino))
        };
        let stage = join(folder, &format!(".starbase-restoring-{}", random_hex(6)));
        let mut entry = if info.is_object() { info.clone() } else { json!({"original": original, "deleted": now() as i64}) };
        entry["restoring"] = json!(target);
        entry["boot"] = json!(BOOT.as_str());
        entry["stage"] = json!(stage);
        entry["claim"] = json!(claim);
        let before = bins.insert(key.to_string(), entry);
        if let Err(e) = self.save_json(&self.bin_index_path(), &Value::Object(bins.clone())) {
            // Not marked on disk: the caller's list must not carry the mark either.
            match before {
                Some(old) => bins.insert(key.to_string(), old),
                None => bins.remove(key),
            };
            return Err(e.into());
        }
        // Card 277: the restore record owns the placeholder now (finish_restore_copy).
        self.claim_handed(&target);
        let id = format!("bin-{}", random_hex(6));
        self.save_transfer(
            &id,
            &json!({
                "kind": "putback", "src": original, "target": target, "stage": stage, "claimed": "",
                "who": who, "started": now() as i64, "state": "copying", "dir": is_dir,
            }),
        )?;
        let job = RestoreCopy {
            id: id.clone(),
            sizes: (0, 0),
            side: binned_sidecar(bin, name),
            src,
            key: key.to_string(),
            info: info.clone(),
            folder: folder.to_string(),
            target: target.clone(),
            stage: self.full(&stage),
            claim,
            is_dir,
        };
        transfer::start(self, &id, job);
        ok(json!({"path": target, "copying": true, "job": id}))
    }

    /// A file Move/Copy as a transfer job: `target` was just claimed (an empty file).
    fn job_on_claim(&self, copy: bool, path: &str, target: &str, q: &HashMap<String, String>) -> R<Reply> {
        use std::os::unix::fs::MetadataExt;
        let ino = fs::symlink_metadata(self.full(target))?.ino();
        let r = self.begin_transfer(copy, path, target, Some(ino), qs(q, "who").unwrap_or(""));
        if r.is_err() {
            let _ = fs::remove_file(self.full(target));
        } else {
            // The transfer's record owns the placeholder now (it finishes or undoes it).
            self.claim_handed(target);
        }
        r
    }

    /// The last step of a [`RestoreCopy`], under the store lock. The copy takes the reserved name
    /// only if that is still the same empty file (or, for a folder, still free); if someone saved
    /// something there meanwhile, both are kept: the copy goes under "<name> (restored)". Then
    /// the ids come back, the record goes, and the bin's copy is renamed aside (hidden) to be
    /// deleted after the lock is let go. Returns that aside path.
    fn finish_restore_copy(&self, job: &RestoreCopy) -> io::Result<PathBuf> {
        use std::os::unix::fs::MetadataExt;
        let dst = self.full(&job.target);
        let ours = if job.is_dir {
            fs::symlink_metadata(&dst).is_err()
        } else {
            fs::symlink_metadata(&dst).is_ok_and(|m| m.is_file() && m.len() == 0 && Some(m.ino()) == job.claim)
        };
        let target = if ours {
            job.target.clone()
        } else {
            let no_name = |_| io::Error::other("no free name to put it back under");
            let base = base_of(&job.target);
            if job.is_dir {
                join(&job.folder, &self.free_folder_name(&job.folder, &format!("{base} (restored)")).map_err(no_name)?)
            } else {
                let (stem, ext) = split_existing(&base);
                join(&job.folder, &self.reserve_name(&job.folder, &format!("{stem} (restored)"), &ext, None).map_err(no_name)?)
            }
        };
        let dst = self.full(&target);
        fs::rename(&job.stage, &dst)?;
        let staged_side = sidecar_of(&job.stage);
        if fs::symlink_metadata(&staged_side).is_ok_and(|m| m.is_file()) {
            let to = sidecar_of(&dst);
            if fs::symlink_metadata(&to).is_err() { fs::rename(&staged_side, &to)? } else { fs::remove_file(&staged_side)? }
        }
        let mut index = self.load_index();
        self.put_ids_back(&job.info, &target, &mut index)?;
        let aside = job.src.with_file_name(format!(".purging-{}-{}", BOOT.as_str(), random_hex(6)));
        fs::rename(&job.src, &aside)?;
        let _ = fs::remove_file(&job.side);
        // Card 381 B: unreadable = the record stays (its tidy finds the item gone), never every
        // other record written over.
        let mut bins = self.try_load_json(&self.bin_index_path())?;
        bins.remove(&job.key);
        self.save_json(&self.bin_index_path(), &Value::Object(bins))?;
        Ok(aside)
    }

    /// Deletes something in a bin for good, with the versions of the files in it. Under the
    /// store lock it is only renamed aside (hidden, instant); the deleting runs on its own thread.
    fn forget(&self, bin: &Path, space: &str, name: &str, bins: &mut Map<String, Value>) -> io::Result<()> {
        let (aside, versions) = self.forget_aside(bin, space, name, bins)?;
        std::thread::spawn(move || {
            versions.into_iter().for_each(|v| {
                purge::remove_aside(v);
            });
            purge::remove_aside(aside);
        });
        Ok(())
    }

    /// The part of [`Self::forget`] under the store lock: the item is renamed to a hidden
    /// `.purging-…` tombstone (instant; it is no longer in the Bin, so it can't be put back), its
    /// record goes. Its files' version folders are renamed to hidden `.purging-…` tombstones in
    /// the versions folder here, under the lock (card 344 S3 data review r1: the record naming
    /// them is gone, so a crash before the off-lock delete must leave something the hourly job
    /// finds; the item's own tombstone may be on another disk, a share). Returns the item's
    /// tombstone and the version tombstones, which the caller deletes WITHOUT the store lock. A
    /// tombstone that can't be deleted stays and is retried by the hourly job.
    fn forget_aside(&self, bin: &Path, space: &str, name: &str, bins: &mut Map<String, Value>) -> io::Result<(PathBuf, Vec<PathBuf>)> {
        let aside = bin.join(format!(".purging-{}-{}", BOOT.as_str(), random_hex(6)));
        fs::rename(bin.join(name), &aside)?;
        purge::mark(&aside);
        #[cfg(test)]
        crash_point();
        let _ = fs::remove_file(binned_sidecar(bin, name));
        let mut versions = Vec::new();
        if let Some(info) = bins.remove(&self.bin_key(space, name))
            && let Some(ids) = info.get("files").and_then(Value::as_object)
        {
            for id in ids.values().filter_map(Value::as_str) {
                let (v, t) = (self.versions().join(id), self.versions().join(format!(".purging-{}-{}", BOOT.as_str(), random_hex(6))));
                let moved = fs::rename(&v, &t);
                match moved {
                    Ok(()) => {
                        purge::mark(&t);
                        versions.push(t);
                    }
                    // No versions kept for this file: nothing to delete.
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    // Not movable: deleted off the lock as it is (a crash first leaves it).
                    Err(e) => {
                        eprintln!("bin: could not set aside {} ({e}); deleting it as it is", v.display());
                        versions.push(v);
                    }
                }
                crate::thumbs::forget(self, id);
                crate::commenting::forget_file(self, id);
                #[cfg(test)]
                crash_point();
            }
        }
        Ok((aside, versions))
    }
}

/// The walked tree for the full file list ([`Store::list_snapshot`] -> [`Store::list_rows`]).
pub struct ListSnap {
    files: Vec<String>,
    folders: Vec<String>,
    ids: HashMap<String, String>,
    folder_ids: Option<Index>,
}

// pub(crate): live.rs tests reuse the walk-failure seam (card 177 follow-up).
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Card 312 S1: store folders whose next walk (in any thread) takes this long after reading
    /// the tree, as a slow network share does; each entry is used once.
    pub(crate) static SLOW_WALK: std::sync::Mutex<Vec<(PathBuf, std::time::Duration)>> = std::sync::Mutex::new(Vec::new());

    /// Card 312 S5: per store folder, how many walked files the full list has brought in line
    /// UNDER the store lock (`list_apply`); a list whose walk matches the saved ids adds none.
    pub(crate) static APPLIED: std::sync::Mutex<Vec<(PathBuf, usize)>> = std::sync::Mutex::new(Vec::new());

    pub(super) fn note_apply(root: &Path, files: usize) {
        APPLIED.lock().unwrap_or_else(|e| e.into_inner()).push((root.to_path_buf(), files));
    }

    /// Walked files brought in line under the lock so far for store folder `root`.
    pub(crate) fn applied(root: &Path) -> usize {
        APPLIED.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(r, _)| r == root).map(|(_, n)| n).sum()
    }

    pub(super) fn slow_walk(root: &Path) {
        let wait = {
            let mut all = SLOW_WALK.lock().unwrap_or_else(|e| e.into_inner());
            all.iter().position(|(r, _)| r == root).map(|i| all.remove(i).1)
        };
        if let Some(d) = wait {
            std::thread::sleep(d);
        }
    }

    #[test]
    fn card125_notebook_count_is_active_notes_and_follows_the_file_version() {
        let book = br#"{"format":1,"notes":[{"id":"a","text":"long body"},{"id":"b","state":"active"},{"id":"c","state":"archived"},{"id":"d","state":"binned"}]}"#;
        assert_eq!(count_active_notes(book), Some(2), "archived and binned notes are not counted");
        assert_eq!(count_active_notes(br#"{"format":1}"#), Some(0));
        assert_eq!(count_active_notes(br#"{"format":0,"notes":[]}"#), None, "not a notebook");
        assert_eq!(count_active_notes(b"not json"), None);
        assert!(is_notebook("ada/Home.notes") && is_notebook("ada/Home.NOTES") && !is_notebook("ada/notes.txt"));
        let dir = crate::testapp::temp_folder("card125-count");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Home.notes");
        fs::write(&file, book).unwrap();
        assert_eq!(notebook_count(&file, "v1", book.len() as u64), Some(2));
        fs::write(&file, br#"{"format":1,"notes":[]}"#).unwrap();
        assert_eq!(notebook_count(&file, "v1", 1), Some(2), "same version: the remembered count");
        assert_eq!(notebook_count(&file, "v2", 1), Some(0), "a new version is counted again");
        assert_eq!(notebook_count(&file, "v3", NOTEBOOK_MAX + 1), None, "too big to open: no count");
        fs::remove_dir_all(&dir).ok();
    }

    /// Card 273 follow-up: the list reads sizes after the lock is let go. A file renamed, and another
    /// uploaded under the old name, between the walk and that read must not give the old id the new
    /// file's size and version.
    #[test]
    fn list_rows_skips_a_row_whose_id_moved_since_the_walk() {
        let dir = crate::testapp::temp_folder("card273b-rows");
        let s = Store { root: dir.clone(), keep: 2, spaces: true };
        fs::create_dir_all(s.meta()).unwrap();
        fs::create_dir_all(s.full("ann")).unwrap();
        fs::write(s.full("ann/a.txt"), "old").unwrap();
        fs::write(s.full("ann/keep.txt"), "k").unwrap();
        let snap = s.list_snapshot(&mut s.load_index()).unwrap();
        let old_id = s.load_index().iter().find(|(_, p)| *p == "ann/a.txt").map(|(k, _)| k.clone()).unwrap();
        // After the walk: a.txt is renamed to b.txt, and a new a.txt is uploaded.
        fs::rename(s.full("ann/a.txt"), s.full("ann/b.txt")).unwrap();
        fs::write(s.full("ann/a.txt"), "a much longer new file").unwrap();
        let mut idx = s.load_index();
        idx.insert(old_id.clone(), "ann/b.txt".into());
        idx.insert("newid".into(), "ann/a.txt".into());
        s.save_index(&idx).unwrap();
        let rows = s.list_rows(snap).to_value();
        let files = rows["files"].as_array().unwrap();
        assert!(
            !files.iter().any(|f| f["id"] == old_id.as_str() && f["name"] == "a.txt"),
            "the old id must not be paired with the new a.txt: {files:?}"
        );
        assert!(files.iter().any(|f| f["name"] == "keep.txt"), "untouched files stay: {files:?}");
        fs::remove_dir_all(&dir).ok();
    }

    /// Calls POST files with a body, as an upload does.
    fn post_file(store: &Store, folder: &str, name: &str, body: &[u8]) -> (u16, Value) {
        let q: HashMap<String, String> = [("folder", folder), ("name", name), ("as_is", "1")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        match store.route("POST", &["files".into()], &q, None, body) {
            Ok(Reply::Json(v, code)) => (code, v),
            Err(b) => panic!("upload {name:?} refused: {} {}", b.code, b.msg),
            Ok(_) => panic!("upload {name:?}: not a JSON reply"),
        }
    }

    #[test]
    fn card293_long_names_keep_their_ending() {
        for ext in [".docx", ".xlsx", ".pptx", ".jpeg", ".md"] {
            let long = format!("{}{ext}", "n".repeat(200));
            let got = clean_name(Some(&long));
            assert_eq!(got.chars().count(), 150, "{ext}");
            assert!(got.ends_with(ext), "{ext}: {got}");
            assert!(got.starts_with("nnn"));
        }
        // Short names, and names of exactly 150, are untouched.
        let exact = format!("{}.docx", "a".repeat(145));
        assert_eq!(clean_name(Some(&exact)), exact);
        assert_eq!(clean_name(Some("a.docx")), "a.docx");
        // No ending, a dot that is not an ending, a hidden name: still cut to 150.
        assert_eq!(clean_name(Some(&"x".repeat(200))).chars().count(), 150);
        let odd = format!("{}.{}", "x".repeat(100), "y".repeat(100));
        assert_eq!(clean_name(Some(&odd)).chars().count(), 150);
        let hidden = format!(".{}", "h".repeat(200));
        assert_eq!(clean_name(Some(&hidden)).chars().count(), 150);
        // A cut never leaves a trailing space or dot before the ending or at the end.
        let spaced = format!("{} {}.docx", "a".repeat(144), "b".repeat(10));
        let got = clean_name(Some(&spaced));
        assert!(got.ends_with(".docx") && !got.contains(" .docx") && !got.contains("..docx"), "{got}");
        let dots = format!("{}. {}", "a".repeat(148), "b".repeat(5));
        assert!(!clean_name(Some(&dots)).ends_with(['.', ' ']));
    }

    #[test]
    fn card293_multibyte_names_are_cut_whole() {
        for unit in ["é", "日", "😀", "e\u{301}"] {
            let long = format!("{}.docx", unit.repeat(200));
            let got = clean_name(Some(&long));
            assert!(got.ends_with(".docx"), "{unit}");
            assert!(got.chars().count() <= 150 && got.len() <= 240, "{unit}: {} bytes", got.len());
            let stem = got.strip_suffix(".docx").unwrap();
            assert!(stem.chars().all(|c| unit.contains(c)), "no broken character: {unit}");
            let plain = clean_name(Some(&unit.repeat(200)));
            assert!(plain.chars().count() <= 150 && plain.len() <= 240 && plain.chars().count() >= 50, "{unit}");
        }
        // An ending made of multi-byte characters is kept whole too.
        let long = format!("{}.日本語", "a".repeat(200));
        assert!(clean_name(Some(&long)).ends_with(".日本語"));
    }

    #[test]
    fn card293_long_names_through_the_routes_keep_their_ending_and_never_overwrite() {
        let dir = crate::testapp::temp_folder("starsheets-293");
        fs::create_dir_all(&dir).unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let long = format!("{}.docx", "L".repeat(200));
        let (code, first) = post_file(&store, "", &long, b"first");
        assert_eq!(code, 201);
        let name = first["name"].as_str().unwrap().to_string();
        assert!(name.ends_with(".docx") && name.chars().count() == 150, "{name}");
        // Same long name again: a numbered twin, the first file keeps its bytes.
        let (code, second) = post_file(&store, "", &long, b"second");
        assert_eq!(code, 201);
        let twin = second["name"].as_str().unwrap().to_string();
        assert_ne!(twin, name);
        assert!(twin.ends_with(" (2).docx"), "{twin}");
        assert_eq!(fs::read(dir.join(&name)).unwrap(), b"first");
        assert_eq!(fs::read(dir.join(&twin)).unwrap(), b"second");
        // Multi-byte long name through the route.
        let (code, mb) = post_file(&store, "", &format!("{}.xlsx", "日".repeat(200)), b"m");
        assert_eq!(code, 201);
        assert!(mb["name"].as_str().unwrap().ends_with(".xlsx"));
        // Rename: typed long names keep the ending, and a taken name is refused (exact) or numbered.
        let (_, other) = post_file(&store, "", "short.docx", b"other");
        let id = other["id"].as_str().unwrap().to_string();
        let q: HashMap<String, String> = [("name", long.as_str())].map(|(k, v)| (k.to_string(), v.to_string())).into();
        let r = store.route("POST", &["files".into(), id.clone(), "rename".into()], &q, None, b"");
        let Ok(Reply::Json(v, 200)) = r else { panic!("rename failed") };
        let renamed_to = v["name"].as_str().unwrap().to_string();
        assert!(renamed_to.ends_with(" (2).docx") || renamed_to.ends_with(" (3).docx"), "{renamed_to}");
        assert_eq!(fs::read(dir.join(&name)).unwrap(), b"first", "the first file is never replaced");
        // A renamed picture keeps its own ending too.
        let (_, pic) = post_file(&store, "", "pic.jpg", b"p");
        let pid = pic["id"].as_str().unwrap().to_string();
        let q: HashMap<String, String> = [("name", format!("{}.jpg", "P".repeat(200)))].map(|(k, v)| (k.to_string(), v)).into();
        let Ok(Reply::Json(v, 200)) = store.route("POST", &["files".into(), pid, "rename".into()], &q, None, b"") else { panic!("rename pic") };
        assert!(v["name"].as_str().unwrap().ends_with(".jpg") && v["name"].as_str().unwrap().chars().count() <= 150);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn card293_write_file_leaves_no_temp_file_and_keeps_the_old_one_on_failure() {
        let dir = crate::testapp::temp_folder("starsheets-293w");
        fs::create_dir_all(&dir).unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let path = dir.join("a.docx");
        store.write_file(&path, b"one").unwrap();
        store.write_file(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "no temp file left");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn names() {
        assert_eq!(clean_name(Some("  a/b:c?.xlsx. ")), "a-b-c-.xlsx");
        assert_eq!(clean_name(None), "Untitled spreadsheet");
        assert_eq!(clean_name(Some(" ... ")), "Untitled spreadsheet");
        assert_eq!(split_name("Budget.XLSX"), ("Budget".into(), ".XLSX".into()));
        assert_eq!(split_name("notes.txt"), ("notes.txt".into(), ".xlsx".into()));
        assert_eq!(split_name("Letter.docx"), ("Letter".into(), ".docx".into()));
        assert!(is_doc("a/Letter.DOCX") && is_doc("b.odt") && !is_doc("c.xlsx"));
        assert!(is_doc("Talk.pptx") && is_sheet_ext(".PPTX"), "presentations are kept, not as sheets");
        assert_eq!(split_name(".xlsx"), (".xlsx".into(), ".xlsx".into()));
        assert_eq!(split_existing("photo.JPG"), ("photo".into(), ".JPG".into()));
        assert_eq!(split_existing("README"), ("README".into(), String::new()));
        assert_eq!(renamed("photo.jpg", "Trip"), ("Trip".into(), ".jpg".into()));
        assert_eq!(renamed("photo.jpg", "Trip.JPG"), ("Trip".into(), ".jpg".into()));
        assert_eq!(renamed("README", "NOTES"), ("NOTES".into(), String::new()));
        assert_eq!(renamed("Budget.xlsx", "Plan.txt"), ("Plan.txt".into(), ".xlsx".into()));
        assert!(is_editable("a.CSV") && is_editable("b.docx") && !is_editable("c.png"));
        assert_eq!(clean_name(Some("photo\u{202E}gpj.exe")), "photogpj.exe", "no direction marks");
        assert_eq!(clean_name(Some("\u{2066}a\u{2069}\u{200E}\u{200F}.png")), "a.png");
        assert_eq!(splitext("a.b.csv"), ("a.b".into(), ".csv".into()));
        assert!(rel(Some("a/../b")).is_err());
        assert_eq!(rel(Some("\\a//b/")).unwrap(), "a/b");
        assert_eq!(parent_of("a/b/c.xlsx"), "a/b");
        assert_eq!(base_of("c.xlsx"), "c.xlsx");
        assert_eq!(stamp().len(), 15);
    }

    /// Google-like thinning: all of the last day, one an hour for a week, one a day before
    /// that; named versions stay; past the cap the most crowded go first.
    #[test]
    fn versions_are_thinned_like_google_docs() {
        let dir = crate::testapp::temp_folder("starsheets-thin");
        fs::create_dir_all(&dir).unwrap();
        let now = 100 * DAY;
        let mut meta = Map::new();
        // (age in seconds, named): name order is age order, oldest first.
        let ages: [(i64, bool); 10] = [
            (20 * DAY - 50, false), // 20 days ago: two in one day → the newer kept
            (20 * DAY - 100, false),
            (10 * DAY, true), // named: always kept
            (10 * DAY - 60, false),
            (3 * DAY + 120, false), // 3 days ago, same hour as the next → the newer kept
            (3 * DAY + 60, false),
            (3 * DAY - 7200, false),
            (3600, false), // the last day: all kept
            (3500, false),
            (60, false),
        ];
        for (i, (age, named)) in ages.iter().enumerate() {
            let n = format!("v{i:02}.docx");
            fs::write(dir.join(&n), b"x").unwrap();
            let mut e = json!({"saved": now - age});
            if *named {
                e["name"] = json!("Draft");
            }
            meta.insert(n, e);
        }
        meta.insert("current".into(), json!({"name": "Now"}));
        thin(&dir, &mut meta, 100, now).unwrap();
        let left = version_names(&dir);
        assert_eq!(left, ["v01.docx", "v02.docx", "v03.docx", "v05.docx", "v06.docx", "v07.docx", "v08.docx", "v09.docx"]);
        assert!(meta.contains_key("current") && !meta.contains_key("v00.docx"));
        // A cap of 3 unnamed: the crowded last hour loses the most; the named one stays.
        thin(&dir, &mut meta, 3, now).unwrap();
        let left = version_names(&dir);
        assert!(left.contains(&"v02.docx".to_string()), "named kept: {left:?}");
        assert!(left.contains(&"v09.docx".to_string()) && left.contains(&"v01.docx".to_string()), "newest and oldest kept: {left:?}");
        assert_eq!(left.len(), 4, "{left:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn thin_drops_the_oldest_of_a_burst_across_a_second_boundary() {
        // Seven saves in about a second, the clock ticking over after the third (parity.py's
        // "version order" check, which failed now and then in CI): the newest two stay.
        let dir = crate::testapp::temp_folder("starsheets-burst");
        fs::create_dir_all(&dir).unwrap();
        let now = 100 * DAY;
        let mut meta = Map::new();
        for i in 0..7 {
            let n = format!("v{i}.xlsx");
            fs::write(dir.join(&n), b"x").unwrap();
            meta.insert(n, json!({"saved": now - if i < 3 { 1 } else { 0 }}));
        }
        thin(&dir, &mut meta, 2, now).unwrap();
        assert_eq!(version_names(&dir), ["v5.xlsx", "v6.xlsx"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keep_version_names_docx_versions_and_carries_the_current_name() {
        let dir = crate::testapp::temp_folder("starsheets-keep");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Letter.docx"), b"one").unwrap();
        let store = Store { root: dir.clone(), keep: 5, spaces: false };
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        store.name_version(&id, "current", "  First draft\n").unwrap();
        store.keep_version(&id, &dir.join("Letter.docx")).unwrap();
        let list = store.version_list(&id).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0]["v"].as_str().unwrap().ends_with(".docx"));
        assert_eq!(list[0]["name"], "First draft");
        // The name moved with the version: the file as it is now has none.
        assert!(store.load_json(&store.versions().join(&id).join(VERSIONS_META)).get("current").is_none());
        assert!(store.name_version(&id, "nope.docx", "x").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Card 151: a kept version says what that save changed since the version before it; the
    /// first one, and formats without a summary, say nothing.
    #[test]
    fn keep_version_notes_what_changed() {
        use std::io::Write;
        let doc = |ps: &str| {
            let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            w.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(format!("<document><body>{ps}</body></document>").as_bytes()).unwrap();
            w.finish().unwrap().into_inner()
        };
        let dir = crate::testapp::temp_folder("starsheets-sum");
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("Letter.docx");
        fs::write(&f, doc("<p><t>One</t></p>")).unwrap();
        let store = Store { root: dir.clone(), keep: 5, spaces: false };
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        store.keep_version(&id, &f).unwrap();
        fs::write(&f, doc("<p><t>One</t></p><p><t>Two</t></p>")).unwrap();
        store.keep_version(&id, &f).unwrap();
        let list = store.version_list(&id).unwrap();
        assert_eq!((list[0]["summary"].as_str(), list[1]["summary"].as_str()), (Some("Changed 1 paragraph"), Some("")), "{list:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    fn numbers(store: &Store, id: &str) -> Vec<u64> {
        store.version_list(id).unwrap().iter().filter_map(|v| v["number"].as_u64()).collect()
    }

    #[test]
    fn version_numbers_only_go_up_after_pruning_restore_and_moves() {
        let dir = crate::testapp::temp_folder("starsheets-num");
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.xlsx");
        fs::write(&f, b"0").unwrap();
        let store = Store { root: dir.clone(), keep: 2, spaces: false };
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        for i in 1..=5 {
            store.keep_version(&id, &f).unwrap();
            fs::write(&f, format!("{i}")).unwrap();
        }
        // keep = 2: older ones were pruned, yet the newest keeps rising and nothing repeats.
        let n = numbers(&store, &id);
        assert!(n.len() <= 2, "{n:?}");
        assert_eq!(n[0], 5, "newest first: {n:?}");
        // Restore keeps the current file as a new, higher number.
        let v = store.version_list(&id).unwrap()[0]["v"].as_str().unwrap().to_string();
        let vdir = store.versions().join(&id);
        fs::copy(vdir.join(&v), &f).unwrap();
        store.keep_version(&id, &f).unwrap();
        assert_eq!(numbers(&store, &id)[0], 6);
        // A moved file keeps its id, so its counter.
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::rename(&f, dir.join("sub/a.xlsx")).unwrap();
        store.keep_version(&id, &dir.join("sub/a.xlsx")).unwrap();
        assert_eq!(numbers(&store, &id)[0], 7);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_numbers_start_after_the_highest_for_files_from_before_numbering() {
        let dir = crate::testapp::temp_folder("starsheets-mig");
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.xlsx");
        fs::write(&f, b"x").unwrap();
        let store = Store { root: dir.clone(), keep: 10, spaces: false };
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        let vdir = store.versions().join(&id);
        fs::create_dir_all(&vdir).unwrap();
        for n in ["20260101-000000-0000.xlsx", "20260102-000000-0000.xlsx"] {
            fs::write(vdir.join(n), b"old").unwrap();
        }
        store.keep_version(&id, &f).unwrap();
        assert_eq!(numbers(&store, &id), vec![3, 2, 1]);
        store.keep_version(&id, &f).unwrap();
        assert_eq!(numbers(&store, &id)[0], 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn path_of_follows_a_file_moved_outside_starsheets() {
        let dir = crate::testapp::temp_folder("starsheets-store");
        fs::create_dir_all(dir.join("old")).unwrap();
        fs::write(dir.join("old/a.xlsx"), b"x").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        assert_eq!(store.path_of(&id).unwrap().as_deref(), Some("old/a.xlsx"));
        // Moved over the file share: the index is out of date, so the tree is listed again.
        fs::create_dir_all(dir.join("new")).unwrap();
        fs::rename(dir.join("old/a.xlsx"), dir.join("new/a.xlsx")).unwrap();
        let moved = store.path_of(&id).unwrap();
        assert!(moved.is_none() || moved.as_deref() == Some("new/a.xlsx"), "{moved:?}");
        // Deleted: gone.
        let _ = fs::remove_file(dir.join("new/a.xlsx"));
        assert_eq!(store.path_of(&id).unwrap(), None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Calls the API the way the Drive does: "GET files/x?a=1".
    fn call(store: &Store, method: &str, url: &str) -> (u16, Value) {
        let (path, query) = url.split_once('?').unwrap_or((url, ""));
        let p: Vec<String> = path.split('/').map(str::to_string).collect();
        let q: HashMap<String, String> = query.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        match store.route(method, &p, &q, None, b"") {
            Ok(Reply::Json(v, code)) => (code, v),
            Ok(Reply::List(list, code)) => (code, list.to_value()),
            Ok(Reply::File { .. }) => (200, Value::Null),
            Err(b) => (b.code, json!({"error": b.msg})),
        }
    }

    fn undo_store() -> (PathBuf, Store, String) {
        let dir = crate::testapp::temp_folder("starsheets-undo");
        fs::create_dir_all(dir.join("A")).unwrap();
        fs::create_dir_all(dir.join("B")).unwrap();
        fs::write(dir.join("A/a.xlsx"), b"x").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let id = store.synced_index().unwrap().keys().next().unwrap().clone();
        (dir, store, id)
    }

    #[test]
    fn card125_full_file_list_carries_the_notebook_count() {
        // The Notes side menu reads the full "GET files" list (not the lazy folder one): measured
        // 2026-12-03, the count only reached the lazy list, so every notebook showed none.
        let dir = crate::testapp::temp_folder("card125-list");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Home.notes"), br#"{"format":1,"notes":[{"id":"a"},{"id":"b","state":"archived"},{"id":"c"}]}"#).unwrap();
        fs::write(dir.join("a.xlsx"), b"x").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let (code, v) = call(&store, "GET", "files");
        assert_eq!(code, 200, "{v}");
        let rows = v["files"].as_array().unwrap();
        let row = |n: &str| rows.iter().find(|r| r["name"] == n).unwrap_or_else(|| panic!("no {n} in {v}")).clone();
        assert_eq!(row("Home.notes")["notes"], json!(2), "{v}");
        assert!(row("a.xlsx").get("notes").is_none(), "only notebooks get a count");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn storage_counts_own_files_and_the_bin_separately() {
        let dir = crate::testapp::temp_folder("starsheets-stor");
        fs::create_dir_all(dir.join("ann/docs")).unwrap();
        fs::create_dir_all(dir.join("ann/.bin")).unwrap();
        fs::create_dir_all(dir.join("bob")).unwrap();
        fs::write(dir.join("ann/a.xlsx"), vec![0u8; 100]).unwrap();
        fs::write(dir.join("ann/docs/b.bin"), vec![0u8; 50]).unwrap();
        fs::write(dir.join("ann/.bin/old.xlsx"), vec![0u8; 7]).unwrap();
        fs::write(dir.join("bob/c.xlsx"), vec![0u8; 1000]).unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: true };
        let (code, v) = call(&store, "GET", "usage?space=ann");
        assert_eq!((code, v["used"].as_u64(), v["bin"].as_u64(), v["files"].as_u64()), (200, Some(150), Some(7), Some(2)), "{v}");
        assert!(v["free"].as_u64().is_some());
        assert_eq!(call(&store, "GET", "usage").0, 400, "no space named");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_file_write_uses_the_destination_filesystem() {
        use std::os::unix::fs::MetadataExt as _;

        let root = std::env::temp_dir();
        let other = Path::new("/dev/shm");
        let base = match (fs::metadata(&root), fs::metadata(other)) {
            (Ok(root_meta), Ok(other_meta)) if root_meta.dev() != other_meta.dev() => other,
            _ => root.as_path(),
        };
        let dir = base.join(format!("starsheets-write-{}", random_hex(6)));
        fs::create_dir(&dir).unwrap();
        let store = Store { root, keep: 3, spaces: true };
        let path = dir.join("Photo.jpg");
        fs::write(&path, b"original").unwrap();
        store.write_file(&path, b"replacement").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"replacement");

        let occupied = dir.join("folder");
        fs::create_dir(&occupied).unwrap();
        assert!(store.write_file(&occupied, b"fails to replace a directory").is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn private_bin_restore_waits_for_the_original_mount() {
        let dir = crate::testapp::temp_folder("starsheets-private-bin");
        let store = Store { root: dir.clone(), keep: 3, spaces: true };
        let library = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library");
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("Photo.jpg"), b"fixture").unwrap();
        let file = format!("ann/{}/Library/Photo.jpg", crate::mounts::DIRECTORY);
        let name = store.to_bin(&file, &mut store.synced_index().unwrap()).unwrap();

        // Not granted (no mount): it stays in the share's own Bin.
        assert_eq!(call(&store, "POST", &format!("bin/restore?space=ann&name={name}")).0, 409);
        assert!(library.join(SHARE_BIN).join("ann").join(&name).is_file());
        assert!(!dir.join("ann/Photo.jpg").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// A store with ann's server folder "Library" holding folder "Big" (300 files).
    fn share_store() -> (PathBuf, Store, PathBuf, String) {
        let dir = crate::testapp::temp_folder("starsheets-share-bin");
        let store = Store { root: dir.clone(), keep: 3, spaces: true };
        let library = dir.join("ann").join(crate::mounts::DIRECTORY).join("Library");
        fs::create_dir_all(library.join("Big/sub")).unwrap();
        for i in 0..300 {
            fs::write(library.join(format!("Big/sub/f{i}.txt")), b"data").unwrap();
        }
        (dir, store, library, format!("ann/{}/Library/Big", crate::mounts::DIRECTORY))
    }

    fn ino(p: &Path) -> u64 {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(p).unwrap().ino()
    }

    #[test]
    fn a_server_folder_bins_into_its_own_share_by_rename_and_comes_back() {
        let (dir, store, library, big) = share_store();
        let before = ino(&library.join("Big"));
        let name = store.to_bin(&big, &mut store.synced_index().unwrap()).unwrap();
        // Renamed into the share's hidden Bin: the same folder (inode), nothing copied to the server.
        assert_eq!(ino(&library.join(SHARE_BIN).join("ann").join(&name)), before);
        assert!(!dir.join("ann/.bin").join(&name).exists() && !library.join("Big").exists());
        let (code, v) = call(&store, "GET", "bin?space=ann");
        assert_eq!(
            (code, v[0]["name"].as_str(), v[0]["original"].as_str(), v[0]["folder"].as_bool()),
            (200, Some("Big"), Some(big.as_str()), Some(true))
        );
        // Names are unique across ann's bins: another "Big" in her own bin is "Big (2)".
        fs::create_dir_all(dir.join("ann/Big")).unwrap();
        assert_eq!(store.to_bin("ann/Big", &mut store.synced_index().unwrap()).unwrap(), "Big (2)");
        GRANT_MOUNTS.with(|g| g.set(true));
        let (code, v) = call(&store, "POST", &format!("bin/restore?space=ann&name={name}&expect={big}&exact=1"));
        GRANT_MOUNTS.with(|g| g.set(false));
        assert_eq!((code, v["path"].as_str(), v.get("copying")), (200, Some(big.as_str()), None), "{v}");
        assert_eq!(ino(&library.join("Big")), before);
        assert_eq!(fs::read_dir(library.join("Big/sub")).unwrap().count(), 300);
        assert!(!store.load_json(&store.bin_index_path()).contains_key(&format!("ann/{name}")));
        let _ = fs::remove_dir_all(&dir);
    }

    /// ann's files a0..a{n-1} in Pics, a folder Pics/Sub with a file, and Other/a0.txt (same
    /// name: its Bin name gets " (2)"), ids given; then the same store copied (same ids).
    fn twin_stores(n: usize) -> (PathBuf, Store, Store, Vec<String>) {
        let dir = crate::testapp::temp_folder("starsheets-bin-many");
        let a = dir.join("a");
        fs::create_dir_all(a.join("ann/Pics/Sub")).unwrap();
        fs::create_dir_all(a.join("ann/Other")).unwrap();
        let mut paths: Vec<String> = (0..n).map(|i| format!("ann/Pics/a{i}.txt")).collect();
        paths.push("ann/Pics/Sub".into());
        paths.push("ann/Other/a0.txt".into());
        for p in &paths[..n] {
            fs::write(a.join(p), b"x").unwrap();
        }
        fs::write(a.join("ann/Pics/Sub/s.txt"), b"s").unwrap();
        fs::write(a.join("ann/Other/a0.txt"), b"o").unwrap();
        fs::write(a.join("ann/keep.txt"), b"k").unwrap();
        let one = Store { root: a.clone(), keep: 3, spaces: true };
        one.synced_index().unwrap();
        assert!(one.index().len() > n);
        let ok = std::process::Command::new("cp").arg("-a").arg(&a).arg(dir.join("b")).status().unwrap();
        assert!(ok.success());
        (dir.clone(), one, Store { root: dir.join("b"), keep: 3, spaces: true }, paths)
    }

    /// bin.json without the times, which differ by when each was binned.
    fn bin_records(store: &Store) -> Value {
        let mut bins = store.load_json(&store.bin_index_path());
        for v in bins.values_mut() {
            v.as_object_mut().unwrap().remove("deleted");
        }
        Value::Object(bins)
    }

    #[test]
    fn binning_many_at_once_matches_one_by_one_with_three_saves_per_chunk() {
        // 198 files + a folder + a same-named file = 200 items = one chunk.
        let (dir, one, many, paths) = twin_stores(198);
        assert_eq!(paths.len(), BIN_CHUNK);
        SAVES.with(|c| c.set(0));
        let names_one: Vec<String> = paths.iter().map(|p| one.to_bin(p, &mut one.load_index()).unwrap()).collect();
        let saves_one = SAVES.with(std::cell::Cell::get);
        SAVES.with(|c| c.set(0));
        let names_many: Vec<String> = many.to_bin_many(&paths, &mut many.load_index()).into_iter().map(Result::unwrap).collect();
        let saves_many = SAVES.with(std::cell::Cell::get);
        // Before: 3 saves (bin, ids, folder ids) per item; now 3 for the whole chunk.
        assert_eq!((saves_one, saves_many), (3 * BIN_CHUNK, 3));
        assert_eq!(names_one, names_many);
        assert_eq!(names_many[BIN_CHUNK - 1], "a0 (2).txt");
        assert_eq!(bin_records(&one), bin_records(&many));
        assert_eq!(bin_records(&many).as_object().unwrap().len(), BIN_CHUNK);
        assert_eq!(*one.index(), *many.index());
        assert_eq!(*one.folder_index(), *many.folder_index());
        assert_eq!(many.index().values().collect::<Vec<_>>(), ["ann/keep.txt"]);
        assert_eq!(fs::read(one.index_path()).unwrap(), fs::read(many.index_path()).unwrap());
        assert_eq!(fs::read(one.folders_path()).unwrap(), fs::read(many.folders_path()).unwrap());
        // Each item has its own record: one picture comes back on its own, with its id.
        let id = bin_records(&many)["ann/a5.txt"]["files"][""].as_str().unwrap().to_string();
        let (code, v) = call(&many, "POST", "bin/restore?space=ann&name=a5.txt&expect=ann/Pics/a5.txt&exact=1");
        assert_eq!(code, 200, "{v}");
        assert_eq!(many.index().get(&id).map(String::as_str), Some("ann/Pics/a5.txt"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn binning_more_than_a_chunk_saves_once_per_chunk_and_skips_items_inside_others() {
        let (dir, _, many, mut paths) = twin_stores(BIN_CHUNK + 48);
        paths.push("ann/Pics/Sub/s.txt".into());
        paths.push("ann/Pics/a1.txt".into());
        SAVES.with(|c| c.set(0));
        let r = many.to_bin_many(&paths, &mut many.load_index());
        assert_eq!(SAVES.with(std::cell::Cell::get), 6);
        assert_eq!(r.iter().filter(|r| r.is_ok()).count(), BIN_CHUNK + 50);
        assert!(r[r.len() - 2].is_err() && r[r.len() - 1].is_err(), "inside a binned folder / listed twice");
        assert_eq!(many.index().values().collect::<Vec<_>>(), ["ann/keep.txt"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn many_bin_records_are_written_before_any_move() {
        let (dir, _, many, paths) = twin_stores(3);
        CRASH_AFTER_RECORD.with(|c| c.set(true));
        let r = many.to_bin_many(&paths, &mut many.load_index());
        CRASH_AFTER_RECORD.with(|c| c.set(false));
        assert!(r.iter().all(Result::is_err));
        assert_eq!(many.load_json(&many.bin_index_path()).len(), paths.len());
        assert!(paths.iter().all(|p| many.full(p).exists()), "nothing moved");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ancestors_are_nearest_first() {
        assert_eq!(ancestors("a/b/c").collect::<Vec<_>>(), ["a/b", "a"]);
        assert_eq!(ancestors("a").count(), 0);
    }

    #[test]
    fn the_bin_record_is_written_before_the_move() {
        let (dir, store, library, big) = share_store();
        // A crash right after the record: the item is untouched, the stray record is harmless.
        CRASH_AFTER_RECORD.with(|c| c.set(true));
        assert!(store.to_bin(&big, &mut store.synced_index().unwrap()).is_err());
        CRASH_AFTER_RECORD.with(|c| c.set(false));
        assert!(store.load_json(&store.bin_index_path()).contains_key("ann/Big"));
        assert!(library.join("Big/sub/f0.txt").is_file());
        assert_eq!(call(&store, "GET", "bin?space=ann").1, json!([]));
        // Binning again works (the stray record keeps its name until it is dropped).
        assert_eq!(store.to_bin(&big, &mut store.synced_index().unwrap()).unwrap(), "Big (2)");
        assert_eq!(call(&store, "GET", "bin?space=ann").1.as_array().map(Vec::len), Some(1));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bin_move_across_disks_is_refused_never_copied() {
        let (dir, store, library, big) = share_store();
        FORCE_CROSS.with(|c| c.set(true));
        let r = store.to_bin(&big, &mut store.synced_index().unwrap());
        FORCE_CROSS.with(|c| c.set(false));
        assert!(r.is_err());
        assert!(library.join("Big/sub/f299.txt").is_file());
        assert!(!library.join(SHARE_BIN).join("ann").join("Big").exists() && !dir.join("ann/.bin/Big").exists(), "no half copy");
        assert!(!store.load_json(&store.bin_index_path()).contains_key("ann/Big"), "no record left");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn purge_and_empty_bin_reach_the_share_bin() {
        let (dir, store, library, big) = share_store();
        store.to_bin(&big, &mut store.synced_index().unwrap()).unwrap();
        fs::create_dir_all(library.join("Old")).unwrap();
        store.to_bin(&format!("ann/{}/Library/Old", crate::mounts::DIRECTORY), &mut store.synced_index().unwrap()).unwrap();
        // An item with no record and an old modified time counts from first seen: not purged.
        fs::write(library.join(SHARE_BIN).join("ann").join("stray.txt"), b"s").unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(400 * 86400);
        fs::File::options().write(true).open(library.join(SHARE_BIN).join("ann").join("stray.txt")).unwrap().set_modified(old).unwrap();
        let mut bins = store.load_json(&store.bin_index_path());
        bins["ann/Old"]["deleted"] = json!(now() as i64 - (BIN_DAYS + 1) * 86400);
        store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
        // Opening the Bin deletes nothing (card 148 step 0): the hourly job does.
        assert_eq!(call(&store, "GET", "bin?space=ann").0, 200);
        assert!(library.join(SHARE_BIN).join("ann").join("Old").exists(), "listing never deletes");
        let t = now() as i64;
        assert!(store.purge_bins(t - 3600).first);
        assert_eq!(store.purge_bins(t).purged, vec!["ann/Old".to_string()]);
        let (_, v) = call(&store, "GET", "bin?space=ann");
        let names: Vec<&str> = v.as_array().unwrap().iter().filter_map(|i| i["name"].as_str()).collect();
        assert_eq!((names.len(), names.contains(&"Big"), names.contains(&"stray.txt")), (2, true, true), "{v}");
        assert!(!library.join(SHARE_BIN).join("ann").join("Old").exists(), "30 days: gone from the share");
        assert_eq!(call(&store, "DELETE", "bin?space=ann").0, 200);
        assert_eq!(
            fs::read_dir(library.join(SHARE_BIN).join("ann"))
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                .count(),
            0
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cross_disk_put_back_copies_without_the_store_lock() {
        let (dir, store, library, _) = share_store();
        // An item binned before shares had their own Bin: in ann's own bin, on another disk.
        let mut index = store.synced_index().unwrap();
        fs::create_dir_all(dir.join("ann/.bin")).unwrap();
        fs::rename(library.join("Big"), dir.join("ann/.bin/Big")).unwrap();
        let original = format!("ann/{}/Library/Big", crate::mounts::DIRECTORY);
        let mut bins = Map::new();
        bins.insert("ann/Big".into(), json!({"original": original, "deleted": now() as i64, "files": {}, "folders": {}}));
        store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
        index.clear();
        let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        GRANT_MOUNTS.with(|g| g.set(true));
        FORCE_CROSS.with(|c| c.set(true));
        let (code, v) = call(&store, "POST", "bin/restore?space=ann&name=Big&who=ann");
        FORCE_CROSS.with(|c| c.set(false));
        GRANT_MOUNTS.with(|g| g.set(false));
        assert_eq!((code, v["path"].as_str(), v["copying"].as_bool()), (200, Some(original.as_str()), Some(true)), "{v}");
        // A job like Move/Copy (verify run 2: it had no id and was missing from the list).
        let job = v["job"].as_str().expect("a job id").to_string();
        let (code, list) = call(&store, "GET", "transfers?who=ann");
        let mine: Vec<&Value> = list.as_array().unwrap().iter().filter(|j| j["job"] == json!(job)).collect();
        assert_eq!((code, mine.len()), (200, 1), "{list}");
        assert_eq!((mine[0]["kind"].as_str(), mine[0]["path"].as_str()), (Some("putback"), Some(original.as_str())));
        assert_eq!(call(&store, "GET", &format!("transfers/{job}?who=bob")).0, 404, "only ann's");
        assert_eq!(call(&store, "POST", "bin/restore?space=ann&name=Big").0, 409, "already being put back");
        // The whole copy happens while the store lock is held elsewhere (here).
        let staged = || {
            fs::read_dir(&library).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with(".starbase-restoring-")).map(|e| e.path())
        };
        // Each file is synced to disk, so with many tests (and a build) writing at once 300 files
        // can take minutes (card 262: 79 files after 40 s, still copying). So no wait here caps the
        // whole copy: each fails only once nothing has moved for transfer::tests::STALL. 10 files
        // copied while this test holds the lock prove the copy never takes it, without holding the
        // one process-wide lock (and every other test's finishing step) for the whole copy.
        use super::transfer::tests::{jobs_report, progress, until_stalled};
        let count = || staged().map_or(0, |s| fs::read_dir(s.join("sub")).map_or(0, Iterator::count));
        until_stalled(
            || if count() >= 10 { Ok(()) } else { Err((count(), progress(&job))) },
            || format!("the copy waited for the lock: {}", jobs_report()),
        );
        assert!(!library.join("Big").exists(), "finished only under the lock");
        drop(guard);
        until_stalled(
            || if library.join("Big").exists() && !dir.join("ann/.bin/Big").exists() { Ok(()) } else { Err(progress(&job)) },
            || format!("never finished: {}", jobs_report()),
        );
        assert_eq!(fs::read_dir(library.join("Big/sub")).unwrap().count(), 300);
        let state = || call(&store, "GET", &format!("transfers/{job}?who=ann")).1;
        until_stalled(
            || {
                if !store.load_json(&store.bin_index_path()).contains_key("ann/Big") && state()["state"] == json!("done") {
                    Ok(())
                } else {
                    Err(progress(&job))
                }
            },
            || format!("{}", state()),
        );
        assert!(call(&store, "GET", &format!("transfers/{job}?who=ann")).1["files"].as_u64().is_some_and(|n| n >= 300));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_put_back_cut_off_by_a_restart_is_tidied() {
        use std::os::unix::fs::MetadataExt;
        let (dir, store, _library, _) = share_store();
        fs::create_dir_all(dir.join("ann/.bin/Old")).unwrap();
        let stage = format!("ann/{}/Library/.starbase-restoring-x", crate::mounts::DIRECTORY);
        fs::create_dir_all(store.full(&stage)).unwrap();
        let target = format!("ann/{}/Library/Old", crate::mounts::DIRECTORY);
        fs::write(store.full(&target), b"").unwrap();
        let ino = fs::metadata(store.full(&target)).unwrap().ino();
        let mut bins = Map::new();
        bins.insert(
            "ann/Old".into(),
            json!({"original": target, "deleted": now() as i64, "restoring": target, "boot": "earlier", "stage": stage, "claim": ino}),
        );
        store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
        let (_, v) = call(&store, "GET", "bin?space=ann");
        assert_eq!((v[0]["name"].as_str(), v[0]["restoring"].as_bool()), (Some("Old"), None), "{v}");
        assert!(!store.full(&target).exists(), "the empty claim goes");
        assert!(store.load_json(&store.bin_index_path())["ann/Old"].get("restoring").is_none());
        let t0 = std::time::Instant::now();
        while store.full(&stage).exists() {
            assert!(t0.elapsed().as_secs() < 10, "the staging copy stays");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_put_back_keeps_a_file_saved_meanwhile_and_empty_bin_waits_for_it() {
        let (dir, store, library, _) = share_store();
        fs::create_dir_all(dir.join("ann/.bin")).unwrap();
        fs::write(dir.join("ann/.bin/Note.txt"), b"old words").unwrap();
        let original = format!("ann/{}/Library/Note.txt", crate::mounts::DIRECTORY);
        let mut bins = Map::new();
        bins.insert("ann/Note.txt".into(), json!({"original": original, "deleted": now() as i64, "files": {}, "folders": {}}));
        store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
        let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        GRANT_MOUNTS.with(|g| g.set(true));
        FORCE_CROSS.with(|c| c.set(true));
        let (code, v) = call(&store, "POST", "bin/restore?space=ann&name=Note.txt");
        FORCE_CROSS.with(|c| c.set(false));
        GRANT_MOUNTS.with(|g| g.set(false));
        assert_eq!((code, v["copying"].as_bool()), (200, Some(true)), "{v}");
        assert_eq!(call(&store, "GET", "bin?space=ann").1[0]["restoring"].as_bool(), Some(true));
        assert_eq!(call(&store, "DELETE", "bin?space=ann").0, 200);
        assert!(dir.join("ann/.bin/Note.txt").is_file(), "Empty Bin skips what is being put back");
        // Someone saves a file under the reserved name meanwhile: both are kept.
        fs::write(library.join("Note.txt"), b"new words").unwrap();
        drop(guard);
        let t0 = std::time::Instant::now();
        while store.load_json(&store.bin_index_path()).contains_key("ann/Note.txt") {
            assert!(t0.elapsed().as_secs() < 10, "never finished: {}", super::transfer::tests::jobs_report());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(fs::read(library.join("Note.txt")).unwrap(), b"new words");
        assert_eq!(fs::read(library.join("Note (restored).txt")).unwrap(), b"old words");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unmounted_share_keeps_its_bin_records_and_lost_records_go() {
        let (dir, store, library, big) = share_store();
        store.to_bin(&big, &mut store.synced_index().unwrap()).unwrap();
        fs::create_dir_all(dir.join("ann/.bin")).unwrap();
        let mut bins = store.load_json(&store.bin_index_path());
        bins["ann/Big"]["deleted"] = json!(now() as i64 - 600);
        // A record whose item never arrived, in a bin that is there: dropped after a few minutes.
        bins.insert("ann/Lost".into(), json!({"original": "ann/Lost", "deleted": now() as i64 - 600, "bin": "ann/.bin"}));
        store.save_json(&store.bin_index_path(), &Value::Object(bins)).unwrap();
        // The share goes away (unmounted: an empty folder is left).
        let away = dir.join("away");
        fs::rename(&library, &away).unwrap();
        fs::create_dir(&library).unwrap();
        assert_eq!(call(&store, "GET", "bin?space=ann").1, json!([]));
        let bins = store.load_json(&store.bin_index_path());
        assert!(bins.contains_key("ann/Big") && !bins.contains_key("ann/Lost"));
        // Mounted again: listed with its own days.
        fs::remove_dir(&library).unwrap();
        fs::rename(&away, &library).unwrap();
        let (_, v) = call(&store, "GET", "bin?space=ann");
        assert_eq!((v[0]["name"].as_str(), v[0]["original"].as_str()), (Some("Big"), Some(big.as_str())), "{v}");
        assert!(v[0]["deleted"].as_i64().unwrap() < now() as i64 - 500);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_of_a_move_puts_the_file_back_where_it_was() {
        let (dir, store, id) = undo_store();
        let (code, v) = call(&store, "POST", &format!("files/{id}/move?folder=B"));
        assert_eq!((code, v["name"].as_str(), v["id"].as_str()), (200, Some("a.xlsx"), Some(id.as_str())));
        // The Drive's Undo: back to A under its old name, checked to be still in B.
        let (code, _) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/a.xlsx&as=a.xlsx"));
        assert_eq!(code, 200);
        assert!(dir.join("A/a.xlsx").is_file() && !dir.join("B/a.xlsx").exists());
        assert_eq!(store.path_of(&id).unwrap().as_deref(), Some("A/a.xlsx"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_of_a_moved_photo_brings_its_sidecar_back_too() {
        let (dir, store, _) = undo_store();
        fs::write(dir.join("A/p.jpg"), b"pic").unwrap();
        fs::write(dir.join("A/p.jpg.xmp"), b"edits").unwrap();
        let id = store.synced_index().unwrap().iter().find(|(_, v)| v.as_str() == "A/p.jpg").unwrap().0.clone();
        let (code, _) = call(&store, "POST", &format!("files/{id}/move?folder=B"));
        assert_eq!(code, 200);
        assert!(dir.join("B/p.jpg.xmp").is_file() && !dir.join("A/p.jpg.xmp").exists());
        let (code, _) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/p.jpg&as=p.jpg"));
        assert_eq!(code, 200);
        assert!(dir.join("A/p.jpg").is_file() && !dir.join("B/p.jpg").exists());
        assert_eq!(fs::read(dir.join("A/p.jpg.xmp")).unwrap(), b"edits");
        assert!(!dir.join("B/p.jpg.xmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_of_a_move_is_refused_after_it_moved_again_or_the_name_was_taken() {
        let (dir, store, id) = undo_store();
        fs::create_dir_all(dir.join("C")).unwrap();
        assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=B")).0, 200);
        // Someone else moves it on to C: the Undo of our move must not drag it back from there.
        assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=C")).0, 200);
        let (code, v) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/a.xlsx&as=a.xlsx"));
        assert_eq!(code, 409, "{v}");
        assert!(v["error"].as_str().unwrap().contains("moved or renamed since"));
        assert!(dir.join("C/a.xlsx").is_file(), "left where it is");
        // Back in B, but a new a.xlsx now sits in A: refused rather than putting back "a (2).xlsx".
        assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=B")).0, 200);
        fs::write(dir.join("A/a.xlsx"), b"new").unwrap();
        let (code, v) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/a.xlsx&as=a.xlsx"));
        assert_eq!(code, 409, "{v}");
        assert!(dir.join("B/a.xlsx").is_file() && !dir.join("A/a (2).xlsx").exists());
        assert_eq!(fs::read(dir.join("A/a.xlsx")).unwrap(), b"new", "the other file is untouched");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_of_renames_folder_moves_new_folders_and_the_bin() {
        let (dir, store, id) = undo_store();
        // A file's rename, undone exactly; refused when the old name was taken meanwhile.
        assert_eq!(call(&store, "POST", &format!("files/{id}/rename?name=Plan")).0, 200);
        assert!(dir.join("A/Plan.xlsx").is_file());
        assert_eq!(call(&store, "POST", &format!("files/{id}/rename?name=a.xlsx&from=A/Plan.xlsx&exact=1")).0, 200);
        assert!(dir.join("A/a.xlsx").is_file());
        assert_eq!(call(&store, "POST", &format!("files/{id}/rename?name=Plan")).0, 200);
        fs::write(dir.join("A/a.xlsx"), b"other").unwrap();
        assert_eq!(call(&store, "POST", &format!("files/{id}/rename?name=a.xlsx&from=A/Plan.xlsx&exact=1")).0, 409);
        fs::remove_file(dir.join("A/a.xlsx")).unwrap();
        // A folder moved into B and back under its own name; refused once one of that name is there.
        assert_eq!(call(&store, "POST", "folders/move?path=A&to=B").1["path"], "B/A");
        assert_eq!(call(&store, "POST", "folders/move?path=B/A&to=&as=A").1["path"], "A");
        assert_eq!(call(&store, "POST", "folders/move?path=A&to=B").1["path"], "B/A");
        fs::create_dir(dir.join("A")).unwrap();
        assert_eq!(call(&store, "POST", "folders/move?path=B/A&to=&as=A").0, 409);
        assert!(dir.join("B/A/Plan.xlsx").is_file());
        // A new folder's Undo only bins it while it is empty.
        let (_, v) = call(&store, "POST", "folders?path=B&name=New");
        assert_eq!(v["path"], "B/New");
        fs::write(dir.join("B/New/x.txt"), b"x").unwrap();
        assert_eq!(call(&store, "DELETE", "folders?path=B/New&if_empty=1").0, 409);
        fs::remove_file(dir.join("B/New/x.txt")).unwrap();
        assert_eq!(call(&store, "DELETE", "folders?path=B/New&if_empty=1").0, 200);
        // Binned, then put back by its Undo: same place, same id.
        let (code, v) = call(&store, "DELETE", &format!("files/{id}"));
        assert_eq!((code, v["bin"].as_str()), (200, Some("Plan.xlsx")));
        assert_eq!(call(&store, "POST", "bin/restore?name=Plan.xlsx&expect=B/A/Wrong.xlsx&exact=1").0, 409);
        let (code, v) = call(&store, "POST", "bin/restore?name=Plan.xlsx&expect=B/A/Plan.xlsx&exact=1");
        assert_eq!((code, v["path"].as_str()), (200, Some("B/A/Plan.xlsx")));
        assert_eq!(store.path_of(&id).unwrap().as_deref(), Some("B/A/Plan.xlsx"));
        // Its folder gone meanwhile: refused (a plain Restore would put it at the top).
        call(&store, "DELETE", &format!("files/{id}"));
        fs::remove_dir_all(dir.join("B/A")).unwrap();
        assert_eq!(call(&store, "POST", "bin/restore?name=Plan.xlsx&expect=B/A/Plan.xlsx&exact=1").0, 409);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_move_back_keeps_the_files_own_extension() {
        let (dir, store, id) = undo_store();
        assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=B")).0, 200);
        // `as=` names it as a rename would: never a new extension (report.xlsx -> report.html).
        let (code, v) = call(&store, "POST", &format!("files/{id}/move?folder=A&from=B/a.xlsx&as=evil.html"));
        assert_eq!(code, 200, "{v}");
        assert_eq!(v["name"], "evil.html.xlsx");
        assert!(!dir.join("A/evil.html").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_undo_refuses_another_folder_that_took_its_place() {
        let (dir, store, _) = undo_store();
        let (code, v) = call(&store, "POST", "folders/move?path=A&to=B");
        assert_eq!(code, 200);
        let fid = v["id"].as_str().unwrap().to_string();
        assert!(!fid.is_empty());
        // Someone renames ours away and makes a different "A" in B.
        assert_eq!(call(&store, "POST", "folders/rename?path=B/A&name=Mine").1["path"], "B/Mine");
        fs::create_dir(dir.join("B/A")).unwrap();
        let (code, v) = call(&store, "POST", &format!("folders/move?path=B/A&to=&as=A&id={fid}"));
        assert_eq!(code, 409, "{v}");
        assert!(dir.join("B/A").is_dir() && !dir.join("A").exists(), "the other folder is left alone");
        // Ours, with its id: moved back. A rename answers with the id too.
        let (code, v) = call(&store, "POST", &format!("folders/move?path=B/Mine&to=&as=A&id={fid}"));
        assert_eq!((code, v["path"].as_str()), (200, Some("A")), "{v}");
        let (_, v) = call(&store, "POST", "folders/rename?path=A&name=Z");
        assert_eq!(v["id"].as_str(), Some(fid.as_str()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidecars_never_replace_or_follow_and_moves_are_all_or_nothing() {
        let dir = crate::testapp::temp_folder("starsheets-side");
        fs::create_dir_all(dir.join("to")).unwrap();
        let (pic, side) = (dir.join("a.jpg"), dir.join("a.jpg.xmp"));
        fs::write(&pic, b"picture").unwrap();
        fs::write(&side, b"ours").unwrap();
        // Someone else's file at the destination's sidecar name: refused (409), nothing moved,
        // their file untouched, the claimed placeholder gone.
        fs::write(dir.join("to/b.jpg.xmp"), b"theirs").unwrap();
        fs::write(dir.join("to/b.jpg"), b"").unwrap();
        let e = with_sidecar(&pic, &side, &dir.join("to/b.jpg"), false).unwrap_err();
        assert_eq!(e.code, 409);
        assert_eq!(fs::read(dir.join("to/b.jpg.xmp")).unwrap(), b"theirs");
        assert!(!dir.join("to/b.jpg").exists());
        assert_eq!((fs::read(&pic).unwrap(), fs::read(&side).unwrap()), (b"picture".to_vec(), b"ours".to_vec()));
        // A link at the sidecar name is neither followed nor replaced, by a copy or a move.
        let outside = dir.join("outside");
        fs::write(&outside, b"keep").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("to/c.jpg.xmp")).unwrap();
        assert!(with_sidecar(&pic, &side, &dir.join("to/c.jpg"), true).is_err());
        assert!(with_sidecar(&pic, &side, &dir.join("to/c.jpg"), false).is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"keep");
        assert!(copy_new(&side, &dir.join("to/c.jpg.xmp")).is_err() && move_new(&side, &dir.join("to/c.jpg.xmp")).is_err());
        // The picture can't follow (gone): the sidecar comes back.
        let e = with_sidecar(&dir.join("missing.jpg"), &side, &dir.join("to/d.jpg"), false);
        assert!(e.is_err() && side.exists() && !dir.join("to/d.jpg.xmp").exists());
        // The normal case: both arrive, and a copy leaves both behind.
        with_sidecar(&pic, &side, &dir.join("to/e.jpg"), true).unwrap();
        assert_eq!(fs::read(dir.join("to/e.jpg.xmp")).unwrap(), b"ours");
        with_sidecar(&pic, &side, &dir.join("to/f.jpg"), false).unwrap();
        assert!(!pic.exists() && !side.exists() && dir.join("to/f.jpg.xmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_whose_sidecar_exists_counts_as_taken() {
        let dir = crate::testapp::temp_folder("starsheets-claim");
        fs::create_dir_all(dir.join("f")).unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        fs::write(dir.join("f/p.jpg.xmp"), b"theirs").unwrap();
        assert_eq!(store.claim_name("f", "p", ".jpg", None).unwrap(), "p (2).jpg");
        let _ = fs::remove_dir_all(&dir);
    }

    thread_local! {
        /// How many folder listings [`Store::listing`] read in this test thread (card 345 S2).
        pub(crate) static LISTED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        /// Seconds the listing cache's clock is moved on in this test thread (its max age).
        pub(crate) static LISTING_SKEW_SECS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
        /// A watcher report made WHILE the next listing is read (the epoch race), then cleared.
        pub(crate) static REPORT_DURING_LISTING: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
        /// Folders whose `read_dir` fails in this test thread (walk_dir's test seam).
        pub(crate) static READ_DIR_FAILS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
        /// Store paths whose `symlink_metadata` fails in this test thread ([`Store::lstat`]'s seam).
        pub(super) static STAT_FAILS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
        /// Folders whose `read_dir` succeeds but lists nothing in this test thread (a CIFS
        /// hiccup can serve a folder as empty while its files still stat fine).
        pub(super) static READ_DIR_EMPTY: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
        /// Record files whose stat AND read fail in this test thread ([`super::probe_path`]).
        pub(super) static UNREACHABLE: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
        /// Runs once inside [`Store::held_keys`], after its read and before the cache insert
        /// (review r3 MUST 2: another thread's good read lands there).
        pub(super) static AFTER_MISSING_READ: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
        /// The time [`super::clock`] gives in this test thread (None = the real clock).
        pub(crate) static CLOCK: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    }

    /// Data review S3 (investigation, fails on main): one folder that can't be read for a moment
    /// (a NAS hiccup) must not cost the files under it their ids. `path_of` for a file whose
    /// indexed path is unreachable falls back on `synced_index`, which walks, skips the
    /// unreadable folder without a word, drops every id under it and SAVES the index; when the
    /// folder is back the same files get NEW ids, orphaning stars, shares, links and comments.
    #[test]
    fn unreadable_folder_during_a_sync_keeps_ids_beneath_it() {
        let dir = crate::testapp::temp_folder("starsheets-walkfail");
        fs::create_dir_all(dir.join("Work/Deep")).unwrap();
        fs::create_dir_all(dir.join("Other")).unwrap();
        fs::write(dir.join("Work/a.xlsx"), b"a").unwrap();
        fs::write(dir.join("Work/Deep/b.xlsx"), b"b").unwrap();
        fs::write(dir.join("Other/c.xlsx"), b"c").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let before = store.synced_index().unwrap();
        let id_of = |ix: &Index, p: &str| ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone());
        let a = id_of(&before, "Work/a.xlsx").expect("id for a");
        let b = id_of(&before, "Work/Deep/b.xlsx").expect("id for b");
        // The NAS drops "Work" for a moment; an open file elsewhere asks where it is now.
        READ_DIR_FAILS.with(|f| f.borrow_mut().push("Work".into()));
        let _ = store.path_of("no-such-id");
        READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
        let saved = store.load_index();
        assert_eq!(saved.get(&a).map(String::as_str), Some("Work/a.xlsx"), "id of Work/a.xlsx survives an unreadable Work (saved index)");
        assert_eq!(saved.get(&b).map(String::as_str), Some("Work/Deep/b.xlsx"), "id of Work/Deep/b.xlsx survives");
        // Folder back: same ids, not new ones.
        let after = store.synced_index().unwrap();
        assert_eq!(id_of(&after, "Work/a.xlsx"), Some(a), "Work/a.xlsx keeps its id after the folder is back");
        assert_eq!(id_of(&after, "Work/Deep/b.xlsx"), Some(b), "Work/Deep/b.xlsx keeps its id");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Work/a.xlsx, Work/Deep/b.xlsx, Other/c.xlsx with ids (and folder ids) from one full walk.
    fn walkfail_store() -> (PathBuf, Store, Index, Index) {
        let dir = crate::testapp::temp_folder("starsheets-walkfail");
        fs::create_dir_all(dir.join("Work/Deep")).unwrap();
        fs::create_dir_all(dir.join("Other")).unwrap();
        fs::write(dir.join("Work/a.xlsx"), b"a").unwrap();
        fs::write(dir.join("Work/Deep/b.xlsx"), b"b").unwrap();
        fs::write(dir.join("Other/c.xlsx"), b"c").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let files = store.synced_index().unwrap();
        let folders = store.synced_folders().unwrap();
        (dir, store, files, folders)
    }

    fn id_at(ix: &Index, p: &str) -> Option<String> {
        ix.iter().find(|(_, v)| *v == p).map(|(k, _)| k.clone())
    }

    /// No regression: a folder deleted for real (outside Starbase) still loses its ids, files
    /// and folders, on the next full walk; nothing else does.
    #[test]
    fn a_truly_deleted_folder_still_drops_its_ids() {
        let (dir, store, files, folders) = walkfail_store();
        let a = id_at(&files, "Work/a.xlsx").unwrap();
        let c = id_at(&files, "Other/c.xlsx").unwrap();
        let deep = id_at(&folders, "Work/Deep").unwrap();
        fs::remove_dir_all(dir.join("Work")).unwrap();
        assert_eq!(store.path_of(&a).unwrap(), None, "a deleted file is not served");
        let saved = store.load_index();
        assert!(!saved.contains_key(&a), "deleted file's id dropped");
        assert!(id_at(&saved, "Work/Deep/b.xlsx").is_none(), "deleted file's id dropped (deep)");
        assert_eq!(saved.get(&c).map(String::as_str), Some("Other/c.xlsx"), "the rest keeps its ids");
        assert!(!store.synced_folders().unwrap().contains_key(&deep), "deleted folder's id dropped");
        // The background walk agrees, and drops a hand-deleted file too (in a folder that still
        // lists something: a folder left empty holds its ids for 7 days, see below).
        fs::write(dir.join("Other/keep.xlsx"), b"k").unwrap();
        fs::remove_file(dir.join("Other/c.xlsx")).unwrap();
        let (f, d, complete) = store.walk_checked();
        assert!(complete);
        assert!(store.rewalk_merge(&f, &d, complete).unwrap());
        assert!(!store.load_index().contains_key(&c), "background walk drops a deleted file");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Data review S3 through the HTTP route (rule 13h): the full Drive list made while "Work"
    /// can't be read keeps Work's file and folder ids; once it can, the list shows the SAME ids
    /// (so stars "f:<id>", shares, links and comments, all keyed by id, stay with the files).
    #[test]
    fn unreadable_then_readable_folder_keeps_the_same_ids_through_the_list() {
        let (dir, store, files, folders) = walkfail_store();
        let a = id_at(&files, "Work/a.xlsx").unwrap();
        let b = id_at(&files, "Work/Deep/b.xlsx").unwrap();
        let deep = id_at(&folders, "Work/Deep").unwrap();
        READ_DIR_FAILS.with(|f| f.borrow_mut().push("Work".into()));
        let (code, _) = call(&store, "GET", "files");
        let folders_now = store.synced_folders().unwrap();
        READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
        assert_eq!(code, 200);
        let saved = store.load_index();
        assert_eq!(saved.get(&a).map(String::as_str), Some("Work/a.xlsx"), "kept while unreadable");
        assert_eq!(saved.get(&b).map(String::as_str), Some("Work/Deep/b.xlsx"), "kept while unreadable (deep)");
        assert_eq!(folders_now.get(&deep).map(String::as_str), Some("Work/Deep"), "folder id kept while unreadable");
        let (code, v) = call(&store, "GET", "files");
        assert_eq!(code, 200);
        let row_id =
            |name: &str| v["files"].as_array().unwrap().iter().find(|f| f["name"] == name).and_then(|f| f["id"].as_str()).map(str::to_string);
        assert_eq!(row_id("a.xlsx"), Some(a), "same id in the list once Work reads again");
        assert_eq!(row_id("b.xlsx"), Some(b), "same id (deep) once Work reads again");
        assert_eq!(id_at(&store.synced_folders().unwrap(), "Work/Deep"), Some(deep), "same folder id");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Data review r1 must 1: a folder the NAS lists as EMPTY (no error) while its files still
    /// stat fine loses no ids, in the saved index, `path_of`, the Drive list and folder ids.
    #[test]
    fn folder_listed_empty_while_its_files_stat_keeps_ids() {
        let (dir, store, files, folders) = walkfail_store();
        let a = id_at(&files, "Work/a.xlsx").unwrap();
        let b = id_at(&files, "Work/Deep/b.xlsx").unwrap();
        let deep = id_at(&folders, "Work/Deep").unwrap();
        READ_DIR_EMPTY.with(|f| f.borrow_mut().push("Work".into()));
        let _ = store.path_of("no-such-id");
        let ix = store.synced_index().unwrap();
        let (code, _) = call(&store, "GET", "files");
        let fo = store.synced_folders().unwrap();
        let a_at = store.path_of(&a).unwrap();
        READ_DIR_EMPTY.with(|f| f.borrow_mut().clear());
        assert_eq!(code, 200);
        assert_eq!(ix.get(&a).map(String::as_str), Some("Work/a.xlsx"), "listed-empty folder keeps file id");
        assert_eq!(ix.get(&b).map(String::as_str), Some("Work/Deep/b.xlsx"), "keeps deep file id");
        assert_eq!(store.load_index().get(&a).map(String::as_str), Some("Work/a.xlsx"), "saved index keeps it");
        assert_eq!(fo.get(&deep).map(String::as_str), Some("Work/Deep"), "keeps folder id");
        assert_eq!(a_at.as_deref(), Some("Work/a.xlsx"), "path_of still finds it");
        assert_eq!(id_at(&store.synced_index().unwrap(), "Work/a.xlsx"), Some(a), "same id afterwards");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Data review r1 must 2: a top level that lists nothing (share or dataset not mounted:
    /// every path then stats "not found") or a root that is missing drops no id; when the files
    /// are back they have the same ids.
    #[test]
    fn empty_or_missing_root_keeps_every_id() {
        let (dir, store, files, folders) = walkfail_store();
        let a = id_at(&files, "Work/a.xlsx").unwrap();
        let c = id_at(&files, "Other/c.xlsx").unwrap();
        let deep = id_at(&folders, "Work/Deep").unwrap();
        // Unmounted: only the hidden .starsheets is left at the top.
        let away = dir.with_extension("away");
        fs::create_dir_all(&away).unwrap();
        fs::rename(dir.join("Work"), away.join("Work")).unwrap();
        fs::rename(dir.join("Other"), away.join("Other")).unwrap();
        let (_, _, complete) = store.walk_checked();
        let _ = store.path_of("no-such-id");
        let ix = store.synced_index().unwrap();
        let (code, _) = call(&store, "GET", "files");
        let fo = store.synced_folders().unwrap();
        let (f, d, cm) = store.walk_checked();
        store.rewalk_merge(&f, &d, cm).unwrap();
        fs::rename(away.join("Work"), dir.join("Work")).unwrap();
        fs::rename(away.join("Other"), dir.join("Other")).unwrap();
        assert!(!complete, "an empty top level is a partial walk");
        assert_eq!(code, 200);
        assert!(ix.contains_key(&a) && ix.contains_key(&c), "empty root drops no file id");
        assert!(fo.contains_key(&deep), "empty root drops no folder id");
        let saved = store.load_index();
        assert!(saved.contains_key(&a) && saved.contains_key(&c), "saved index keeps every id");
        // Root missing altogether: nothing is written, nothing drops.
        let gone = dir.with_extension("gone");
        fs::rename(&dir, &gone).unwrap();
        let _ = store.synced_index();
        let _ = store.synced_folders();
        let missing_root_recreated = dir.exists();
        fs::rename(&gone, &dir).unwrap();
        assert!(!missing_root_recreated, "a missing root is not recreated (no index written)");
        let after = store.synced_index().unwrap();
        assert_eq!(id_at(&after, "Work/a.xlsx"), Some(a), "same id once mounted again");
        assert_eq!(id_at(&after, "Other/c.xlsx"), Some(c), "same id once mounted again");
        assert_eq!(id_at(&store.synced_folders().unwrap(), "Work/Deep"), Some(deep), "same folder id");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&away);
    }

    /// Moves Work's contents away so Work lists EMPTY and everything below it says "not
    /// found" (a child dataset not mounted, or locked, inside a mounted share). Returns where.
    fn unmount_work(dir: &Path) -> PathBuf {
        let away = dir.with_extension("away");
        fs::create_dir_all(&away).unwrap();
        fs::rename(dir.join("Work/a.xlsx"), away.join("a.xlsx")).unwrap();
        fs::rename(dir.join("Work/Deep"), away.join("Deep")).unwrap();
        away
    }

    fn remount_work(dir: &Path, away: &Path) {
        fs::rename(away.join("a.xlsx"), dir.join("Work/a.xlsx")).unwrap();
        fs::rename(away.join("Deep"), dir.join("Work/Deep")).unwrap();
    }

    /// Lead rule (data review r2 must 1): a child folder that suddenly lists empty (unmounted
    /// dataset) keeps the ids under it, hidden from the list and from `path_of`, through every
    /// walk path (synced_index, GET files, synced_folders, the background walk); when it fills
    /// again the same ids come back (stars, shares and links are kept by id).
    #[test]
    fn an_unmounted_child_folder_keeps_its_ids_hidden_until_it_comes_back() {
        let (dir, store, files, folders) = walkfail_store();
        let a = id_at(&files, "Work/a.xlsx").unwrap();
        let b = id_at(&files, "Work/Deep/b.xlsx").unwrap();
        let deep = id_at(&folders, "Work/Deep").unwrap();
        let away = unmount_work(&dir);
        // Seen missing "an hour from now": the test's rename back (its remount) then sets a
        // ctime before missing-since, as a real remount (which changes no file) would.
        CLOCK.with(|c| c.set(Some(now() + 3600.0)));
        let (f, d, complete) = store.walk_checked();
        let ix = store.synced_index().unwrap();
        let (code, v) = call(&store, "GET", "files");
        let fo = store.synced_folders().unwrap();
        store.rewalk_merge(&f, &d, complete).unwrap();
        let a_at = store.path_of(&a).unwrap();
        let (saved, saved_folders) = (store.load_index(), store.load_folders());
        let names: Vec<String> = v["files"].as_array().unwrap().iter().filter_map(|r| r["name"].as_str().map(str::to_string)).collect();
        CLOCK.with(|c| c.set(None));
        remount_work(&dir, &away);
        assert!(complete, "the rest of the share lists fine: a full walk");
        assert_eq!(code, 200);
        assert_eq!(ix.get(&a).map(String::as_str), Some("Work/a.xlsx"), "file id under the empty folder is kept");
        assert_eq!(ix.get(&b).map(String::as_str), Some("Work/Deep/b.xlsx"), "deep file id is kept");
        assert_eq!(fo.get(&deep).map(String::as_str), Some("Work/Deep"), "folder id under it is kept");
        assert!(saved.contains_key(&a) && saved.contains_key(&b), "background walk keeps the file ids too");
        assert!(saved_folders.contains_key(&deep), "background walk keeps the folder id too");
        assert!(!names.iter().any(|n| n == "a.xlsx" || n == "b.xlsx"), "held files are not listed: {names:?}");
        assert_eq!(a_at, None, "a held file does not open (it is not on disk)");
        let after = store.synced_index().unwrap();
        assert_eq!(id_at(&after, "Work/a.xlsx"), Some(a), "same id once the folder fills again");
        assert_eq!(id_at(&after, "Work/Deep/b.xlsx"), Some(b), "same deep id once back");
        assert_eq!(id_at(&store.synced_folders().unwrap(), "Work/Deep"), Some(deep), "same folder id once back");
        assert!(store.load_json(&store.missing_path()).is_empty(), "missing-since records cleared once back");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&away);
    }

    /// Solo/a.txt (Solo's only file) and Top.txt with ids and a public link on a.txt; a.txt is
    /// then deleted outside and a full walk holds its id (seen missing 10 s ago).
    fn held_solo() -> (PathBuf, Store, String, String) {
        let dir = crate::testapp::temp_folder("starsheets-held");
        fs::create_dir_all(dir.join("Solo")).unwrap();
        fs::write(dir.join("Solo/a.txt"), b"old").unwrap();
        fs::write(dir.join("Top.txt"), b"t").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let a = id_at(&store.synced_index().unwrap(), "Solo/a.txt").unwrap();
        crate::publiclink::update(&store, &a, &json!({"public": {"on": true}})).unwrap();
        let token = crate::publiclink::describe(&store, &a)["token"].as_str().unwrap().to_string();
        assert_eq!(crate::publiclink::serve(&store, &token, "download", "").code, 200, "the link works first");
        fs::remove_file(dir.join("Solo/a.txt")).unwrap();
        CLOCK.with(|c| c.set(Some(now() - 10.0)));
        let ix = store.synced_index().unwrap();
        CLOCK.with(|c| c.set(None));
        assert!(ix.contains_key(&a), "held: Solo lists empty");
        (dir, store, a, token)
    }

    /// Card 177 follow-up (r4 SHOULD 2/4): a missing.json that cannot be read must not let a
    /// held id resolve again (the old link must not serve a file made at its path).
    #[test]
    fn a_corrupt_missing_list_never_unhides_a_held_id() {
        let (dir, store, a, token) = held_solo();
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        fs::write(store.missing_path(), b"{ this is not json").unwrap();
        reaches_nothing(&store, &a, &token);
        damaged_record_kept_and_never_reattached(&dir, &store, &a, &token, b"{ this is not json");
    }

    /// The damaged file is kept aside byte for byte, the id is held with an unknown
    /// missing-since, and a complete walk gives the file at its path a NEW id.
    fn damaged_record_kept_and_never_reattached(dir: &Path, store: &Store, a: &str, token: &str, bad: &[u8]) {
        let aside: Vec<_> = fs::read_dir(store.meta())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("missing.json.corrupt-"))
            .map(|e| fs::read(e.path()).unwrap())
            .collect();
        assert_eq!(aside, vec![bad.to_vec()], "the damaged file is kept aside, unchanged");
        assert_eq!(store.load_json(&store.missing_path()).get(&format!("f:{a}")), Some(&json!(MISSING_UNKNOWN)), "held, since unknown");
        let ix = store.synced_index().unwrap();
        let new = id_at(&ix, "Solo/a.txt");
        assert!(new.is_some() && new.as_deref() != Some(a), "a walk never re-attaches the old id: {new:?}");
        reaches_nothing(store, a, token);
        let _ = fs::remove_dir_all(dir);
    }

    /// A missing.json cut off half way (a damaged disk or copy): the held id stays hidden.
    #[test]
    fn a_half_written_missing_list_never_unhides_a_held_id() {
        let (dir, store, a, token) = held_solo();
        let whole = fs::read(store.missing_path()).unwrap();
        let half = whole[..whole.len() / 2].to_vec();
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        fs::write(store.missing_path(), &half).unwrap();
        reaches_nothing(&store, &a, &token);
        damaged_record_kept_and_never_reattached(&dir, &store, &a, &token, &half);
    }

    /// An empty missing.json: the held id stays hidden, even when the very same file comes
    /// back (its missing-since is unknown, so it cannot be told from a new one).
    #[test]
    fn an_empty_missing_list_never_unhides_a_held_id() {
        let (dir, store, a, token) = held_solo();
        fs::write(dir.join("Solo/a.txt"), b"old").unwrap();
        fs::write(store.missing_path(), b"").unwrap();
        reaches_nothing(&store, &a, &token);
        damaged_record_kept_and_never_reattached(&dir, &store, &a, &token, b"");
    }

    /// No readable copy names the held ids (missing.json and its .bak both damaged): every id
    /// whose file is not there is held instead, so a file made at its path later is new.
    #[test]
    fn without_any_readable_record_an_id_with_no_file_is_held() {
        let (dir, store, a, token) = held_solo();
        fs::write(store.missing_path(), b"{ this is not json").unwrap();
        fs::write(store.missing_bak_path(), b"").unwrap();
        reaches_nothing(&store, &a, &token);
        assert!(!store.held('f', &id_at(&store.load_index(), "Top.txt").unwrap()), "a file that is there stays reachable");
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        reaches_nothing(&store, &a, &token);
        damaged_record_kept_and_never_reattached(&dir, &store, &a, &token, b"{ this is not json");
    }

    /// Makes missing.json and its .bak unreadable by an I/O error (a directory in their place:
    /// "Is a directory", as a NAS blip gives for both files in one folder). Returns the bytes.
    fn break_missing_reads(store: &Store) -> (Vec<u8>, Vec<u8>) {
        let (main, bak) = (store.missing_path(), store.missing_bak_path());
        let saved = (fs::read(&main).unwrap_or_default(), fs::read(&bak).unwrap_or_default());
        for f in [&main, &bak] {
            let _ = fs::remove_file(f);
            fs::create_dir_all(f).unwrap();
        }
        saved
    }

    fn mend_missing_reads(store: &Store, saved: &(Vec<u8>, Vec<u8>)) {
        for (f, b) in [(store.missing_path(), &saved.0), (store.missing_bak_path(), &saved.1)] {
            fs::remove_dir_all(&f).unwrap();
            fs::write(&f, b).unwrap();
        }
    }

    /// Review r1 MUST 1: missing.json AND its .bak fail to read (I/O, not damage) while a NEW
    /// file sits at a held path: the last good record in memory keeps the id held, nothing is
    /// kept aside or written, no walk runs on that read; once it reads, the file gets a new id.
    #[test]
    fn an_unreadable_missing_list_and_bak_never_unhide_a_held_id() {
        let (dir, store, a, token) = held_solo();
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        let saved = break_missing_reads(&store);
        reaches_nothing(&store, &a, &token);
        assert!(store.held('f', &a), "still held while both files fail to read");
        assert!(store.synced_index().is_err(), "no walk acts on an unreadable record");
        assert!(store.missing_path().is_dir() && store.missing_bak_path().is_dir(), "nothing written over them");
        reaches_nothing(&store, &a, &token);
        mend_missing_reads(&store, &saved);
        let new = id_at(&store.synced_index().unwrap(), "Solo/a.txt");
        assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
        reaches_nothing(&store, &a, &token);
        assert!(
            !fs::read_dir(store.meta()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(".corrupt-")),
            "an I/O error is not damage"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Review r1 MUST 1, just after start (no record in memory) with missing.json damaged and
    /// its .bak unreadable by I/O: EVERY id is held (review r2 MUST 1), nothing is kept aside
    /// or rewritten; after a good read the file there is reachable again and the file made at
    /// the held path gets a new id.
    #[test]
    fn at_start_with_no_readable_missing_list_every_id_is_held() {
        let (dir, store, a, token) = held_solo();
        let saved = break_missing_reads(&store);
        fs::remove_dir_all(store.missing_path()).unwrap();
        fs::write(store.missing_path(), b"{ this is not json").unwrap();
        forget_missing(&store.missing_path());
        reaches_nothing(&store, &a, &token);
        let top = id_at(&store.load_index(), "Top.txt").unwrap();
        assert!(store.held('f', &top), "no id is proven safe until a good read");
        assert!(store.synced_index().is_err(), "no walk acts on an unreadable record");
        assert_eq!(fs::read(store.missing_path()).ok().as_deref(), Some(&b"{ this is not json"[..]), "not kept aside or rewritten on an I/O error");
        assert!(store.missing_bak_path().is_dir(), ".bak not written over");
        fs::remove_file(store.missing_path()).unwrap();
        fs::create_dir_all(store.missing_path()).unwrap();
        mend_missing_reads(&store, &saved);
        assert!(!store.held('f', &top), "a good read releases the file that is there");
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        let new = id_at(&store.synced_index().unwrap(), "Solo/a.txt");
        assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
        reaches_nothing(&store, &a, &token);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Review r2 MUST 1: a server that just started (no record in memory) while missing.json
    /// and its .bak fail to read, with a NEW file already at the held path: the old id is held
    /// (no stat of the path decides it), a write that would drop a held id is refused, and the
    /// first good read gives the new file a new id.
    #[test]
    fn at_start_an_unreadable_record_holds_a_held_id_whose_path_has_a_new_file() {
        let (dir, store, a, token) = held_solo();
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        let saved = break_missing_reads(&store);
        forget_missing(&store.missing_path());
        reaches_nothing(&store, &a, &token);
        let mut index = (*store.raw_index()).clone();
        index.insert("newid1".into(), "Top.txt".into());
        assert!(store.add_index_entry(&mut index, "newid1", "Top.txt").is_err(), "a write that would drop a held id is refused");
        assert!(store.raw_index().contains_key(&a), "nothing dropped meanwhile");
        mend_missing_reads(&store, &saved);
        let new = id_at(&store.synced_index().unwrap(), "Solo/a.txt");
        assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
        reaches_nothing(&store, &a, &token);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Review r2 MUST 2: missing.json gone (a crash between the .bak and the file, or deleted)
    /// while the .bak cannot be checked (a real error: a link loop, ELOOP, which `exists()`
    /// reads as "not there"): never "nothing held".
    #[cfg(unix)]
    #[test]
    fn a_missing_list_gone_with_an_unreachable_bak_never_unhides_a_held_id() {
        let (dir, store, a, token) = held_solo();
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        fs::remove_file(store.missing_path()).unwrap();
        let bak = store.missing_bak_path();
        let good = fs::read(&bak).unwrap();
        fs::remove_file(&bak).unwrap();
        std::os::unix::fs::symlink(&bak, &bak).unwrap();
        reaches_nothing(&store, &a, &token);
        assert!(store.synced_index().is_err(), "no walk acts on it");
        fs::remove_file(&bak).unwrap();
        fs::write(&bak, good).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Review r3 MUST 1: a folder replaced by a FILE of the same name (folder A deleted over
    /// SMB, a file "A" made): stat of "A/B" says ENOTDIR, which is "not there", not a blip.
    /// The walk goes on (new files get ids) and the id under A drops as for any delete.
    #[cfg(unix)]
    #[test]
    fn a_folder_replaced_by_a_file_never_stalls_the_walk() {
        let dir = crate::testapp::temp_folder("starsheets-notdir");
        fs::create_dir_all(dir.join("A/B")).unwrap();
        fs::write(dir.join("A/B/c.txt"), b"c").unwrap();
        fs::write(dir.join("Top.txt"), b"t").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let c = id_at(&store.synced_index().unwrap(), "A/B/c.txt").unwrap();
        fs::remove_dir_all(dir.join("A")).unwrap();
        fs::write(dir.join("A"), b"now a file").unwrap();
        fs::write(dir.join("New.txt"), b"n").unwrap();
        let ix = store.synced_index();
        assert!(ix.is_ok(), "ENOTDIR is 'gone', the walk must not stop: {:?}", ix.err());
        let ix = ix.unwrap();
        assert!(!ix.contains_key(&c), "the id under the replaced folder drops");
        assert!(id_at(&ix, "New.txt").is_some(), "a new file gets an id");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Review r3 MUST 1, damaged record with no readable .bak: the scan reads ENOTDIR as
    /// "gone", so the id is held and the record IS repaired (not "unsure" on every request).
    #[cfg(unix)]
    #[test]
    fn a_damaged_record_with_a_folder_replaced_by_a_file_is_repaired() {
        let dir = crate::testapp::temp_folder("starsheets-notdir");
        fs::create_dir_all(dir.join("A/B")).unwrap();
        fs::write(dir.join("A/B/c.txt"), b"c").unwrap();
        fs::write(dir.join("Top.txt"), b"t").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let c = id_at(&store.synced_index().unwrap(), "A/B/c.txt").unwrap();
        fs::remove_dir_all(dir.join("A")).unwrap();
        fs::write(dir.join("A"), b"now a file").unwrap();
        fs::create_dir_all(store.missing_path().parent().unwrap()).unwrap();
        fs::write(store.missing_path(), b"{ bad").unwrap();
        fs::write(store.missing_bak_path(), b"").unwrap();
        assert!(store.held('f', &c), "gone = held");
        let now = fs::read(store.missing_path()).unwrap();
        assert_ne!(now, b"{ bad".to_vec(), "the record is repaired, not left 'unsure' forever");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Review r3 MUST 2, the race: thread A's read fails at start (every id held, READ_FAILED
    /// set); thread B's good read clears READ_FAILED before A stores its map. A's all-held map
    /// must not be cached: the next lookup (file unchanged) releases Top.txt.
    #[test]
    fn a_start_up_all_held_map_is_never_cached_after_a_racing_good_read() {
        let (dir, store, a, _token) = held_solo();
        let top = id_at(&store.raw_index(), "Top.txt").unwrap();
        let main = store.missing_path();
        forget_missing(&main);
        snap::forget(&main);
        fail_reads_after(&main, 0);
        let root = dir.clone();
        tests::AFTER_MISSING_READ.with(|f| {
            *f.borrow_mut() = Some(Box::new(move || {
                // Thread B: the share is back; its good read of the same, unchanged file.
                stop_failing_reads();
                let b = Store { root, keep: 3, spaces: false };
                assert!(b.load_missing().1, "B's read is good");
            }))
        });
        assert!(store.held('f', &top), "A: just started, unreadable: every id held");
        assert!(!read_failed(&main), "B's good read cleared the mark before A stores its map");
        assert!(!store.held('f', &top), "A's all-held map was not cached: Top.txt is released");
        assert!(store.held('f', &a), "the real held id stays held");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Review r3 inventory: an error (not "not found") injected at each held-id filesystem
    /// call that has a test seam never drops, re-attaches or resolves the held id.
    #[test]
    fn an_error_at_any_checked_call_never_drops_or_reattaches_a_held_id() {
        type Case = (&'static str, fn(&Path, &Store, &str));
        let cases: [Case; 6] = [
            ("changed_after: the file back at the held path", |dir, store, a| {
                fs::write(dir.join("Solo/a.txt"), b"new").unwrap();
                STAT_FAILS.with(|f| f.borrow_mut().push("Solo/a.txt".into()));
                let present: BTreeSet<&str> = ["Solo/a.txt", "Top.txt"].into();
                assert!(store.held_missing(&store.raw_index(), &present, 'f').is_err());
                assert!(store.held('f', a));
            }),
            ("under_empty_folder: stat of the folder above", |_, store, a| {
                STAT_FAILS.with(|f| f.borrow_mut().push("Solo".into()));
                let present: BTreeSet<&str> = ["Top.txt"].into();
                assert!(store.held_missing(&store.raw_index(), &present, 'f').is_err());
                assert!(store.held('f', a));
            }),
            ("under_empty_folder: listing the folder above", |_, store, a| {
                READ_DIR_FAILS.with(|f| f.borrow_mut().push("Solo".into()));
                let present: BTreeSet<&str> = ["Top.txt"].into();
                assert!(store.held_missing(&store.raw_index(), &present, 'f').is_err());
                assert!(store.held('f', a));
            }),
            (".bak stat with missing.json gone", |_, store, a| {
                fs::remove_file(store.missing_path()).unwrap();
                UNREACHABLE.with(|f| f.borrow_mut().push(store.missing_bak_path()));
                assert!(store.held('f', a));
                assert!(store.synced_index().is_err());
            }),
            ("damaged, no .bak: stat of an id's file", |_, store, a| {
                fs::write(store.missing_path(), b"{ bad").unwrap();
                fs::write(store.missing_bak_path(), b"").unwrap();
                let top = id_at(&store.load_index(), "Top.txt").unwrap();
                STAT_FAILS.with(|f| f.borrow_mut().push("Top.txt".into()));
                assert!(store.held('f', a) && store.held('f', &top), "unknown = held");
                assert_eq!(fs::read(store.missing_path()).unwrap(), b"{ bad", "nothing kept aside or repaired");
            }),
            ("damaged: stat of the .corrupt- name", |_, store, a| {
                fs::write(store.missing_path(), b"{ bad").unwrap();
                CLOCK.with(|c| c.set(Some(1000.0)));
                UNREACHABLE.with(|f| f.borrow_mut().push(beside(&store.missing_path(), ".corrupt-1000")));
                assert!(store.held('f', a));
                assert_eq!(fs::read(store.missing_path()).unwrap(), b"{ bad", "never renamed over an unchecked name");
                CLOCK.with(|c| c.set(None));
            }),
        ];
        for (name, case) in cases {
            let (dir, store, a, token) = held_solo();
            case(&dir, &store, &a);
            assert!(store.raw_index().contains_key(&a), "{name}: the id is not dropped");
            reaches_nothing(&store, &a, &token);
            STAT_FAILS.with(|f| f.borrow_mut().clear());
            READ_DIR_FAILS.with(|f| f.borrow_mut().clear());
            UNREACHABLE.with(|f| f.borrow_mut().clear());
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// The old id reaches nothing: its public link answers "File not found", no share or open
    /// finds a file for it.
    fn reaches_nothing(store: &Store, a: &str, token: &str) {
        let r = crate::publiclink::serve(store, token, "download", "");
        assert_eq!(r.code, 404, "old public link");
        assert!(String::from_utf8_lossy(&r.body).contains("File not found"), "old link page");
        assert_eq!(crate::sharing::Access::path_for(store, false, None, a), None, "old id opens nothing");
        assert!(!crate::sharing::Access::new(store, false, None).file_paths.contains_key(a), "old shares name no file");
        assert!(!store.index().contains_key(a), "old id not in the map anyone reads");
    }

    /// Review r3 must 1: a DIFFERENT file made outside at a held path gets a new id; the held
    /// id never resolves (no walk for it either), so the old link and shares reach nothing.
    #[test]
    fn a_different_file_made_outside_at_a_held_path_gets_a_new_id() {
        let (dir, store, a, token) = held_solo();
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        fs::write(dir.join("Later.txt"), b"a walk would give this an id").unwrap();
        let before_walk = store.path_of(&a).unwrap();
        reaches_nothing(&store, &a, &token);
        let walked = id_at(&store.load_index(), "Later.txt");
        let ix = store.synced_index().unwrap();
        let new = id_at(&ix, "Solo/a.txt");
        assert_eq!(before_walk, None, "a held id never resolves, even with a file back at its path");
        assert_eq!(walked, None, "the old link and path_of ran no walk");
        assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "new file, new id: {new:?}");
        assert!(!ix.contains_key(&a), "old id dropped");
        reaches_nothing(&store, &a, &token);
        assert!(store.load_json(&store.missing_path()).is_empty(), "missing-since cleared");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Review r4 must 1: a crash (or failed id-map write) right after the reborn decision,
    /// before the map without the old id is saved: the old id still resolves to nothing, and
    /// the retry gives the new file a fresh id and clears the missing-since key.
    #[test]
    fn a_failed_map_save_after_a_reborn_decision_never_reattaches_the_old_id() {
        let (dir, store, a, token) = held_solo();
        fs::write(dir.join("Solo/a.txt"), b"someone else's new file").unwrap();
        let saved = store.load_index();
        let present: BTreeSet<&str> = saved.values().map(String::as_str).collect();
        let (_, reborn) = store.held_missing(&saved, &present, 'f').unwrap();
        assert!(reborn.contains(&a), "reborn decision made");
        // The map save never happens (crash / NAS write error): the saved map still has `a`.
        assert!(store.load_index().contains_key(&a), "saved map still names the old id");
        assert_eq!(store.path_of(&a).unwrap(), None, "old id does not resolve between decision and save");
        reaches_nothing(&store, &a, &token);
        let ix = store.synced_index().unwrap();
        let new = id_at(&ix, "Solo/a.txt");
        assert!(new.is_some() && new.as_deref() != Some(a.as_str()), "retry: new file, new id: {new:?}");
        assert!(!ix.contains_key(&a), "retry drops the old id");
        reaches_nothing(&store, &a, &token);
        assert!(store.load_json(&store.missing_path()).is_empty(), "key cleared once the map was saved");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Card 177 follow-up (r5 SHOULD 3, stale-key cleanup): a file missing for more than the
    /// hold (7 days) drops with its missing-since key; one missing for less keeps both; a key
    /// left for an id that exists nowhere (crash after the map save, before the clear) goes too.
    #[test]
    fn held_ids_older_than_seven_days_drop_with_their_keys_and_younger_ones_stay() {
        let dir = crate::testapp::temp_folder("starsheets-heldage");
        for d in ["Old", "Young", "Pad"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        fs::write(dir.join("Old/a.txt"), b"a").unwrap();
        fs::write(dir.join("Young/b.txt"), b"b").unwrap();
        fs::write(dir.join("Pad/c.txt"), b"c").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let ix = store.synced_index().unwrap();
        let (a, b, c) = (id_at(&ix, "Old/a.txt").unwrap(), id_at(&ix, "Young/b.txt").unwrap(), id_at(&ix, "Pad/c.txt").unwrap());
        let walk_at = |ago: f64| {
            CLOCK.with(|c| c.set(Some(now() - ago)));
            let ix = store.synced_index().unwrap();
            CLOCK.with(|c| c.set(None));
            ix
        };
        let day = 24.0 * 3600.0;
        fs::remove_file(dir.join("Old/a.txt")).unwrap();
        let ix = walk_at(8.0 * day);
        assert!(ix.contains_key(&a), "held when first seen missing");
        fs::remove_file(dir.join("Young/b.txt")).unwrap();
        let ix = walk_at(6.0 * day);
        assert!(ix.contains_key(&a) && ix.contains_key(&b), "a is 2 days old, b just now: both held");
        // A key for an id that exists nowhere, as a crash between the map save and the clear leaves.
        let mut since = store.load_json(&store.missing_path());
        since.insert("f:gone0000".into(), json!(now() - 20.0 * day));
        store.save_json(&store.missing_path(), &Value::Object(since)).unwrap();
        let ix = walk_at(0.0);
        assert!(!ix.contains_key(&a), "a missing 8 days: dropped");
        assert!(ix.contains_key(&b), "b missing 6 days: still held");
        assert!(ix.contains_key(&c), "an id never missing is untouched");
        let keys = store.load_json(&store.missing_path());
        assert!(!keys.contains_key(&format!("f:{a}")), "a's key cleared with it: {keys:?}");
        assert!(!keys.contains_key("f:gone0000"), "the stale key of an id nobody has is cleared: {keys:?}");
        assert!(keys.contains_key(&format!("f:{b}")), "b's key stays: {keys:?}");
        assert_eq!(store.path_of(&b).unwrap(), None, "b stays hidden while held");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Card 177 follow-up (r4 SHOULD 4): a rename (through the route) onto a held id's path
    /// gives that path to the renamed file and drops the held id; the old link reaches nothing.
    #[test]
    fn a_rename_onto_a_held_path_drops_the_held_id() {
        let (dir, store, a, token) = held_solo();
        let (code, v) = post_file(&store, "Solo", "x.txt", b"made in Starbase");
        assert!(code < 300, "{v}");
        let x = v["id"].as_str().unwrap().to_string();
        let q: HashMap<String, String> = [("name", "a.txt")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        let Ok(Reply::Json(r, 200)) = store.route("POST", &["files".into(), x.clone(), "rename".into()], &q, None, b"") else {
            panic!("rename refused")
        };
        assert_eq!(r["name"], "a.txt", "{r}");
        let saved = store.load_index();
        assert_eq!(saved.get(&x).map(String::as_str), Some("Solo/a.txt"), "the renamed file keeps its own id");
        assert!(!saved.contains_key(&a), "the held id at that path is dropped by the rename");
        reaches_nothing(&store, &a, &token);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Same through POST files: the upload gets a new id and the held one is dropped at once.
    #[test]
    fn an_upload_at_a_held_path_gets_a_new_id() {
        let (dir, store, a, token) = held_solo();
        let (code, v) = post_file(&store, "Solo", "a.txt", b"new upload");
        let new = v["id"].as_str().unwrap_or_default().to_string();
        let saved = store.load_index();
        assert!(code < 300, "{code} {v}");
        assert!(!new.is_empty() && new != a, "upload gets its own id: {v}");
        assert_eq!(saved.get(&new).map(String::as_str), Some("Solo/a.txt"));
        assert!(!saved.contains_key(&a), "held id at that path dropped by the write");
        reaches_nothing(&store, &a, &token);
        assert_eq!(id_at(&store.synced_index().unwrap(), "Solo/a.txt"), Some(new), "the next walk keeps the upload's id");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Same through the new-folder route: a folder made at a held folder's path gets a new id;
    /// the held folder id and the held ids below it are dropped.
    #[test]
    fn a_new_folder_at_a_held_folder_path_gets_a_new_id() {
        let dir = crate::testapp::temp_folder("starsheets-heldf");
        fs::create_dir_all(dir.join("Box/Sub")).unwrap();
        fs::write(dir.join("Box/Sub/b.txt"), b"b").unwrap();
        fs::write(dir.join("Top.txt"), b"t").unwrap();
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let b = id_at(&store.synced_index().unwrap(), "Box/Sub/b.txt").unwrap();
        let sub = id_at(&store.synced_folders().unwrap(), "Box/Sub").unwrap();
        fs::remove_dir_all(dir.join("Box/Sub")).unwrap();
        CLOCK.with(|c| c.set(Some(now() - 10.0)));
        let held = store.synced_index().unwrap().contains_key(&b) && store.synced_folders().unwrap().contains_key(&sub);
        CLOCK.with(|c| c.set(None));
        let hidden = !store.folder_index().contains_key(&sub);
        let (code, v) = call(&store, "POST", "folders?path=Box&name=Sub");
        let (fo, ix) = (store.load_folders(), store.load_index());
        let new = id_at(&fo, "Box/Sub");
        assert!(held && hidden, "held and hidden while Box lists empty");
        assert_eq!((code, v["path"].as_str()), (201, Some("Box/Sub")));
        assert!(new.is_some() && new.as_deref() != Some(sub.as_str()), "new folder, new id: {new:?}");
        assert!(!fo.contains_key(&sub), "held folder id dropped");
        assert!(!ix.contains_key(&b), "held file id below it dropped");
        let _ = fs::remove_dir_all(&dir);
    }

    /// After 7 days missing, ids under a folder that still lists empty drop as before.
    #[test]
    fn ids_missing_for_seven_days_under_an_empty_folder_drop() {
        let (dir, store, files, folders) = walkfail_store();
        let a = id_at(&files, "Work/a.xlsx").unwrap();
        let deep = id_at(&folders, "Work/Deep").unwrap();
        let away = unmount_work(&dir);
        let t0 = now();
        let at = |t: f64| {
            CLOCK.with(|c| c.set(Some(t)));
            (store.synced_index().unwrap(), store.synced_folders().unwrap())
        };
        let (ix0, _) = at(t0);
        let (ix6, fo6) = at(t0 + 6.9 * 86400.0);
        let (ix7, fo7) = at(t0 + 7.0 * 86400.0 + 1.0);
        CLOCK.with(|c| c.set(None));
        assert!(ix0.contains_key(&a), "held when first missing");
        assert!(ix6.contains_key(&a) && fo6.contains_key(&deep), "still held after 6.9 days");
        assert!(!ix7.contains_key(&a), "file id dropped after 7 days missing");
        assert!(!fo7.contains_key(&deep), "folder id dropped after 7 days missing");
        assert!(!store.load_index().contains_key(&a), "drop saved");
        remount_work(&dir, &away);
        assert_ne!(id_at(&store.synced_index().unwrap(), "Work/a.xlsx"), Some(a), "back after the hold: a new id");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&away);
    }

    /// An ordinary delete outside Starbase, in a folder that still lists other entries, drops
    /// the id on the next walk as before (no hold).
    #[test]
    fn deleting_one_file_in_a_non_empty_folder_still_drops_at_once() {
        let (dir, store, _, _) = walkfail_store();
        fs::write(dir.join("Other/d.xlsx"), b"d").unwrap();
        let c = id_at(&store.synced_index().unwrap(), "Other/c.xlsx").unwrap();
        fs::remove_file(dir.join("Other/c.xlsx")).unwrap();
        let after = store.synced_index().unwrap();
        assert!(!after.contains_key(&c), "ordinary delete drops at once");
        assert!(store.load_json(&store.missing_path()).is_empty(), "no missing-since record");
        let _ = fs::remove_dir_all(&dir);
    }

    /// One file whose stat fails (not "not found") during a walk keeps its id; a partial walk
    /// still gives NEW files their ids (add-only), so one bad folder never blocks new files.
    #[test]
    fn a_file_that_cannot_be_checked_keeps_its_id_and_new_files_still_get_ids() {
        let (dir, store, files, _) = walkfail_store();
        let c = id_at(&files, "Other/c.xlsx").unwrap();
        fs::write(dir.join("Other/new.xlsx"), b"n").unwrap();
        STAT_FAILS.with(|f| f.borrow_mut().push("Other/c.xlsx".into()));
        let (_, _, complete) = store.walk_checked();
        let after = store.synced_index().unwrap();
        STAT_FAILS.with(|f| f.borrow_mut().clear());
        assert!(!complete, "a stat error makes the walk partial");
        assert_eq!(after.get(&c).map(String::as_str), Some("Other/c.xlsx"), "unreadable file keeps its id");
        assert!(id_at(&store.load_index(), "Other/new.xlsx").is_some(), "new file got an id (saved)");
        assert_eq!(id_at(&store.synced_index().unwrap(), "Other/c.xlsx"), Some(c), "same id once readable");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The background walk: only a real "not found" counts as gone. A recheck that fails with
    /// another error keeps the id even after a full walk; a partial walk drops nothing, even a
    /// file that is really gone (the next full walk does that).
    #[test]
    fn background_walk_drops_only_on_a_real_not_found() {
        let (dir, store, files, folders) = walkfail_store();
        let a = id_at(&files, "Work/a.xlsx").unwrap();
        let c = id_at(&files, "Other/c.xlsx").unwrap();
        let deep = id_at(&folders, "Work/Deep").unwrap();
        // A walk result that misses Work/a.xlsx and Work/Deep (as if the NAS hid them) but
        // claims to be complete: the recheck errors (not "not found"), so both stay.
        let (f, d, _) = store.walk_checked();
        let f: Vec<String> = f.into_iter().filter(|p| p != "Work/a.xlsx").collect();
        let d: Vec<String> = d.into_iter().filter(|p| !p.starts_with("Work/Deep")).collect();
        STAT_FAILS.with(|s| s.borrow_mut().extend(["Work/a.xlsx".to_string(), "Work/Deep".to_string()]));
        let changed = store.rewalk_merge(&f, &d, true).unwrap();
        STAT_FAILS.with(|s| s.borrow_mut().clear());
        assert!(!changed, "nothing applied on an unsure recheck");
        assert_eq!(store.load_index().get(&a).map(String::as_str), Some("Work/a.xlsx"));
        assert_eq!(store.load_folders().get(&deep).map(String::as_str), Some("Work/Deep"));
        // A partial walk: c is really deleted, but nothing drops until a full walk (Other keeps
        // an entry: a folder left empty holds its ids for 7 days).
        fs::write(dir.join("Other/keep.xlsx"), b"k").unwrap();
        fs::remove_file(dir.join("Other/c.xlsx")).unwrap();
        READ_DIR_FAILS.with(|s| s.borrow_mut().push("Work".into()));
        let (f, d, complete) = store.walk_checked();
        assert!(!complete);
        store.rewalk_merge(&f, &d, complete).unwrap();
        READ_DIR_FAILS.with(|s| s.borrow_mut().clear());
        let saved = store.load_index();
        assert!(saved.contains_key(&a) && saved.contains_key(&c), "partial walk drops nothing");
        let (f, d, complete) = store.walk_checked();
        assert!(complete && store.rewalk_merge(&f, &d, complete).unwrap());
        assert!(!store.load_index().contains_key(&c), "full walk drops the deleted file");
        assert!(store.load_index().contains_key(&a), "and keeps the rest");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Card 187: files put in or taken out by hand are found by the background walk, which never
    /// undoes a change made while it was walking; ids kept in memory follow a hand-restored
    /// index.json.
    #[test]
    fn ids_in_memory_follow_outside_changes_and_racing_moves() {
        let (dir, store, id) = undo_store();
        assert_eq!(store.index().get(&id).map(String::as_str), Some("A/a.xlsx"));
        // Added by hand: no id until a walk; the background walk gives it one.
        fs::write(dir.join("B/new.xlsx"), b"n").unwrap();
        assert!(!store.index().values().any(|p| p == "B/new.xlsx"));
        let (files, folders) = store.walk();
        assert!(store.rewalk_merge(&files, &folders, true).unwrap());
        assert!(store.index().values().any(|p| p == "B/new.xlsx"), "outside-added file has an id");
        // Deleted by hand: the id is refused at once (safe_file), dropped by the next walk.
        let new_id = store.index().iter().find(|(_, p)| *p == "B/new.xlsx").unwrap().0.clone();
        fs::write(dir.join("B/keep.txt"), b"k").unwrap(); // B not left empty (that holds ids 7 days)
        fs::remove_file(dir.join("B/new.xlsx")).unwrap();
        assert_eq!(store.path_of(&new_id).unwrap(), None, "outside-deleted file is not served");
        let (files, folders) = store.walk();
        store.rewalk_merge(&files, &folders, true).unwrap();
        assert!(!store.index().contains_key(&new_id));
        // A walk that raced a move: the moved file keeps its id, the old path gets none.
        let (files, folders) = store.walk();
        assert_eq!(call(&store, "POST", &format!("files/{id}/move?folder=B")).0, 200);
        assert!(!store.rewalk_merge(&files, &folders, true).unwrap(), "nothing stale applied");
        assert_eq!(store.index().get(&id).map(String::as_str), Some("B/a.xlsx"));
        assert_eq!(store.index().len(), 2, "a.xlsx and B/keep.txt");
        // index.json written by something else (a restore): the memory copy is not trusted.
        fs::write(store.index_path(), format!("{{\"{id}\": \"B/a.xlsx\", \"zz\": \"B/gone-but-restored.xlsx\"}}")).unwrap();
        assert_eq!(store.index().len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Card 187 (spec A6/A7): a file copied in by hand shows, with an id, the moment its folder is
    /// opened in Drive; anywhere else (thumbnails, sharing) it is known after one background walk.
    #[test]
    fn hand_copied_file_shows_at_once_in_an_opened_folder_and_after_one_walk_elsewhere() {
        let (dir, store, _) = undo_store();
        fs::write(dir.join("B/copied.xlsx"), b"c").unwrap();
        let (code, v) = call(&store, "GET", "files");
        assert_eq!(code, 200);
        let row = v["files"].as_array().unwrap().iter().find(|f| f["name"] == "copied.xlsx").cloned();
        let row = row.expect("hand-copied file listed when its folder is opened");
        assert_eq!(row["folder"], "B");
        let id = row["id"].as_str().unwrap().to_string();
        assert!(!id.is_empty(), "listed with an id at once");
        assert_eq!(store.index().get(&id).map(String::as_str), Some("B/copied.xlsx"), "id kept in memory");
        assert!(store.path_of(&id).unwrap().is_some(), "opens at once");
        // Nobody opens Drive: the in-memory map learns about it on the next background walk.
        fs::write(dir.join("A/elsewhere.xlsx"), b"e").unwrap();
        assert!(!store.index().values().any(|p| p == "A/elsewhere.xlsx"), "no walk per request");
        let (files, folders) = store.walk();
        assert!(store.rewalk_merge(&files, &folders, true).unwrap());
        assert!(store.index().values().any(|p| p == "A/elsewhere.xlsx"), "known after one walk");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Card 187: a file binned and put back keeps its id, with no walk in between.
    #[test]
    fn ids_survive_bin_and_restore_without_a_walk() {
        let (dir, store, id) = undo_store();
        assert_eq!(call(&store, "DELETE", &format!("files/{id}")).0, 200);
        let (_, bin) = call(&store, "GET", "bin");
        let name = bin[0]["name"].as_str().unwrap().to_string();
        assert_eq!(call(&store, "POST", &format!("bin/restore?name={name}")).0, 200);
        assert_eq!(store.index().get(&id).map(String::as_str), Some("A/a.xlsx"), "restored file has its old id");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Card 187: the listing takes a file's type from the snapshot, so a symlinked file pointing
    /// outside the library is never in the snapshot (the walk skips links) and a linked folder is
    /// refused at folder level by `safe_listed_in`.
    #[test]
    fn listing_refuses_symlinks_without_per_file_calls() {
        let (dir, store, _) = undo_store();
        fs::create_dir_all(dir.join("real")).unwrap();
        fs::write(dir.join("real/p.jpg"), b"p").unwrap();
        let outside = std::env::temp_dir().join(format!("sl-out-{}", std::process::id()));
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("o.jpg"), b"o").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("linkdir")).unwrap();
        std::os::unix::fs::symlink(outside.join("o.jpg"), dir.join("real/linkfile.jpg")).unwrap();
        let (files, _) = store.walk();
        assert!(files.iter().any(|f| f == "real/p.jpg"));
        assert!(!files.iter().any(|f| f.ends_with("linkfile.jpg") || f.starts_with("linkdir")), "{files:?}");
        let mut memo = std::collections::HashMap::new();
        assert!(store.safe_listed_in("real/p.jpg", &mut memo));
        assert!(!store.safe_listed_in("linkdir/o.jpg", &mut memo));
        assert!(!store.safe_listed_in("real/.hid.jpg", &mut memo));
        assert!(store.safe_file("real/linkfile.jpg").is_none(), "reads still refuse the linked file");
        let _ = fs::remove_dir_all(&outside);
        let _ = fs::remove_dir_all(&dir);
    }
}

/// How long one bin folder (one server folder) may take to list before it counts as unavailable.
#[cfg(not(test))]
pub const LIST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
#[cfg(test)]
pub const LIST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Tests only: a longer limit for ONE bin folder (keyed by its path), so a test that must act while
/// that share hangs gets a wide margin on a loaded box without touching any other test's folders.
#[cfg(test)]
pub(crate) static LIST_TIMEOUT_FOR: std::sync::Mutex<BTreeMap<PathBuf, std::time::Duration>> = std::sync::Mutex::new(BTreeMap::new());
fn list_timeout(key: &Path) -> std::time::Duration {
    #[cfg(test)]
    if let Some(d) = LIST_TIMEOUT_FOR.lock().unwrap_or_else(|e| e.into_inner()).get(key) {
        return *d;
    }
    let _ = key;
    LIST_TIMEOUT
}

/// What listing a space's bins found ([`Store::list_space_bins`]).
#[derive(Debug, Default)]
pub(crate) struct BinListing {
    /// Each item's name -> the bin holding it (first bin wins) and its inode then.
    pub where_: BTreeMap<String, (PathBuf, u64)>,
    /// Bins listed without error this time: only these may lose records of missing items.
    pub listed: BTreeSet<PathBuf>,
    /// Bins that were there but couldn't be read or timed out, with why.
    pub unavailable: Vec<(PathBuf, String)>,
    /// `.purging-…` tombstones in the listed bins.
    pub tombs: Vec<PathBuf>,
}

/// `dir` is inside `root`, a folder, and no part of it from `root` on is a link (or `..`).
fn plain_under(root: &Path, dir: &Path) -> bool {
    let Ok(rel) = dir.strip_prefix(root) else { return false };
    let mut p = root.to_path_buf();
    for c in rel.components() {
        let std::path::Component::Normal(part) = c else { return false };
        p.push(part);
        if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
            return false;
        }
    }
    true
}

/// The inode of a Bin item as lstat sees it (0 if it is gone: then it matches nothing).
pub(crate) fn item_ino(p: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    fs::symlink_metadata(p).map(|m| m.ino()).unwrap_or(0)
}

/// Listings that timed out and are still running (a hung share's thread): not started again
/// until they return, so a share that stays hung costs one stuck thread, not one per run.
static HUNG: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

/// Runs `f` (disk work on `key`) on its own thread and waits at most [`LIST_TIMEOUT`]: `None`
/// when it didn't finish (the thread is left to finish on its own) or is still hung from before.
fn timed<T: Send + 'static>(key: &Path, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    if HUNG.lock().unwrap_or_else(|e| e.into_inner()).contains(key) {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let k = key.to_path_buf();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let d = done.clone();
    std::thread::spawn(move || {
        let r = f();
        let mut hung = HUNG.lock().unwrap_or_else(|e| e.into_inner());
        d.store(true, std::sync::atomic::Ordering::SeqCst);
        hung.remove(&k);
        drop(hung);
        let _ = tx.send(r);
    });
    match rx.recv_timeout(list_timeout(key)) {
        Ok(r) => Some(r),
        Err(_) => {
            #[cfg(test)]
            GAVE_UP.lock().unwrap_or_else(|e| e.into_inner()).insert(key.to_path_buf());
            let mut hung = HUNG.lock().unwrap_or_else(|e| e.into_inner());
            if !done.load(std::sync::atomic::Ordering::SeqCst) {
                hung.insert(key.to_path_buf());
            }
            None
        }
    }
}

/// Bin folders whose listing hangs until removed from here, for tests (a share that stopped answering).
#[cfg(test)]
pub(crate) static HANGING: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

/// Bin folders whose listing has reached the hang above (tests wait for this, not for a time).
#[cfg(test)]
pub(crate) static HANG_ENTERED: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

/// Folders whose listing the job has given up on (time limit passed), for tests: set when it gives up.
#[cfg(test)]
pub(crate) static GAVE_UP: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());

/// Bin folders that fail to list, for tests (a permission or disk error while mounted).
#[cfg(test)]
pub(crate) static UNLISTABLE: std::sync::Mutex<BTreeSet<PathBuf>> = std::sync::Mutex::new(BTreeSet::new());
