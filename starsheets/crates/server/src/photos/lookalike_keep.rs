//! Card 319 S1b: what a Look-alikes answer said about each group (a stamp per group), and the
//! Keep-time check that the request matches it and nothing changed since (spec §4).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};

use axum::body::Body;
use axum::http::Response;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use starbase_design::lookalike_rule as rule;

use crate::send_json;

/// One file of a group as the page showed it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileSnap {
    pub id: String,
    pub path: String,
    pub size: u64,
    pub mtime_ns: i64,
    /// Review r887b M2 + r887c M3/M4: its sidecar as the page judged it (`side_print`: edited or
    /// not as the index said, and a hash of the sidecar's bytes then), so a copy edited since the
    /// page loaded, or one the index hadn't read yet, is never binned unseen. None: its sidecar
    /// couldn't be read when the page was made, so a Keep refuses its group.
    pub side: Option<String>,
    pub bucket: &'static str,
    pub moment: bool,
    pub check: Option<u8>,
    pub why: Option<String>,
}

/// Card 319 v3 S3: one column (a stack of same-content files) as the answer's `v3` part said:
/// its version, that version's best, the default Keep/Bin, why, and a Hard keep's reason.
#[derive(Clone, Debug, PartialEq)]
pub struct ColSnap {
    /// The column's first file id (the answer's photo id).
    pub id: String,
    /// Every file id of the column that the page shows.
    pub files: Vec<String>,
    pub version: usize,
    pub version_best: String,
    pub default: &'static str,
    pub reason: String,
    pub hard: Option<&'static str>,
    /// S5b: a default-binned column whose details move: the kept column's id they arrive on.
    pub moves_to: Option<String>,
    /// S5b: what arrives on this column under the default ticks: (field, from column id).
    pub arriving: Vec<(&'static str, String)>,
    /// S5b: the date, place and camera its receiver file has recorded (review r906 L2: that
    /// file's own, never another row of the stack).
    pub has: starbase_design::lookalike_rule::Details,
    /// Review r906: what any of its files has recorded (what it gives when binned).
    pub gives: starbase_design::lookalike_rule::Details,
    /// Review r906 L1/L3: its receiver, the first file that is mine AND I may edit (None: not
    /// mine). Keep works it out again and refuses (409) when it differs.
    pub receiver: Option<String>,
    /// Review r906 M2: a moment photo (moves nothing, receives nothing).
    pub moment: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GroupSnap {
    pub key: String,
    pub best: String,
    /// Each version's first file id (the ids the app may name as `keep`).
    pub versions: Vec<String>,
    pub files: Vec<FileSnap>,
    /// Card 319 v3 S3: each column's v3 answer (the stamp covers it).
    pub v3: Vec<ColSnap>,
    /// Card 319 v3 S4: the person's "Not duplicates" marks between two of the group's thumbnails
    /// when the answer was made (sorted); a v3 Keep refuses if they changed since.
    pub marks: Vec<(String, String)>,
}

/// The sidecar of the picture at `path`, read the safe way (no links followed). Tri-state (r887c
/// L8): `Some(None)` = it has none, `Some(Some(_))` = read, `None` = it couldn't be read (a Keep
/// refuses; an error never reads as "no sidecar").
pub fn read_side(store: &crate::store::Store, path: &str) -> Option<Option<super::sidecar::OnDisk>> {
    let (folder, name) = super::index::split(path);
    let dir = super::sidecar::Folder::open(store, folder)?;
    dir.read(&super::sidecar::name_for(name)).ok()
}

/// Review r887c M3/M4: what Keep compares for each copy, the same at the page and at Keep: the
/// copy is edited or not (at the page: as the index said, which is what the page judged its
/// default on; at Keep: read from the sidecar now) and a sha256 of the sidecar's bytes. Content,
/// never size and time: a same-size rewrite within one clock tick (network storage) differs too.
pub fn side_print(edited: bool, bytes: Option<&[u8]>) -> String {
    match bytes {
        Some(b) => format!("{}:{}", u8::from(edited), hex::encode(Sha256::digest(b))),
        None => format!("{}:none", u8::from(edited)),
    }
}

/// The stamp (v3): sha256 over the user, the best version, each file's id, size, mtime, sidecar, bucket,
/// moment flag and deciding check, and each column's v3 answer (its files, version, version best,
/// default, reason and Hard reason: a late date read changes a default, so it changes the stamp);
/// first 16 hex characters. S5b ("v3b", rule 4 of 11 Dec): also where its details move, what
/// arrives on it and from which column, and what it has, so a page made under the old rule 4
/// (or showing other arrivals) never matches and its Keep gets 409.
pub fn stamp(user: &str, g: &GroupSnap) -> String {
    let mut h = Sha256::new();
    h.update(b"v3b\0");
    h.update(user.as_bytes());
    h.update([0]);
    h.update(g.best.as_bytes());
    for f in &g.files {
        h.update(format!("\0{}\0{}\0{}\0{:?}\0{}\0{}\0{:?}", f.id, f.size, f.mtime_ns, f.side, f.bucket, f.moment, f.check).as_bytes());
    }
    for c in &g.v3 {
        h.update(format!("\x01{}\0{:?}\0{}\0{}\0{}\0{}\0{:?}", c.id, c.files, c.version, c.version_best, c.default, c.reason, c.hard).as_bytes());
        h.update(
            format!("\x02{:?}\0{:?}\0{}{}{}", c.moves_to, c.arriving, u8::from(c.has.date), u8::from(c.has.place), u8::from(c.has.camera)).as_bytes(),
        );
        h.update(format!("\x03{:?}\0{:?}\0{}\0{}", c.gives, c.receiver, c.moment, c.files.len()).as_bytes());
    }
    hex::encode(h.finalize())[..16].to_string()
}

type Answers = HashMap<String, VecDeque<HashMap<String, GroupSnap>>>;

fn snaps() -> &'static Mutex<Answers> {
    static S: OnceLock<Mutex<Answers>> = OnceLock::new();
    S.get_or_init(Mutex::default)
}

/// Whose answers these are: the person within this server's library. One server has one library,
/// so this is the person; the route tests run many libraries in one process, and keyed by name
/// alone one test's Look-alikes reloads pushed another test's stamp out (card 319 2b-a2).
pub fn owner(root: &std::path::Path, user: &str) -> String {
    format!("{}\n{user}", root.display())
}

/// Keeps one answer's groups (by stamp) for `user`; the last 2 answers per user are kept.
pub fn remember(user: &str, groups: HashMap<String, GroupSnap>) {
    let mut s = snaps().lock().unwrap_or_else(|e| e.into_inner());
    let q = s.entry(user.to_string()).or_default();
    q.push_back(groups);
    while q.len() > 2 {
        q.pop_front();
    }
}

fn find(user: &str, stamp: &str) -> Option<GroupSnap> {
    let s = snaps().lock().unwrap_or_else(|e| e.into_inner());
    s.get(user)?.iter().rev().find_map(|a| a.get(stamp).cloned())
}

/// Card 319 S5c: the group a recent answer showed `user` under `stamp` (Keep all marks its files).
pub fn group_of(user: &str, stamp: &str) -> Option<GroupSnap> {
    find(user, stamp)
}

/// The stamp the person's NEWEST answer gives group `key` (None: that answer has no such group).
fn current(user: &str, key: &str) -> Option<String> {
    let s = snaps().lock().unwrap_or_else(|e| e.into_inner());
    s.get(user)?.back()?.iter().find(|(_, g)| g.key == key).map(|(st, _)| st.clone())
}

/// Card 319 v3 S4 (M3): one Keep at a time per person (`owner` string), held from the check to
/// the last bin, so two tabs can't each keep the copy the other bins.
pub fn keep_lock(user: &str) -> std::sync::Arc<Mutex<()>> {
    static L: OnceLock<Mutex<HashMap<String, std::sync::Arc<Mutex<()>>>>> = OnceLock::new();
    let mut m = L.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    m.entry(user.to_string()).or_default().clone()
}

/// The `others` that may go and the ones dropped, or a 409 that bins nothing.
pub type Verified = Result<(Vec<String>, Vec<Value>), Response<Body>>;

pub const CHANGED: &str = "This group changed. Reload to see it again. Nothing was binned.";

/// A Keep with no stamp that is not an Exact-copies group (card 319 2b-a2): a page from before
/// the stamp; it bins nothing and reloads.
pub const RELOAD: &str = "This list changed. Reload Look-alikes and try again.";

fn changed() -> Response<Body> {
    send_json(&json!({"error": CHANGED, "reload": true}), 409)
}

/// Keep-time check (spec §4). `None`: the body has no `lookalike` stamp (the old app). Else the
/// `others` that may go and the ones dropped (`skipped`), or a 409 that bins nothing. `now(path)`
/// = the file's current (size, mtime_ns) from the index.
/// Which copy may go is `starbase_design::lookalike_rule::may_bin`, the one rule the app's tick
/// boxes (`lookalikes::binnable`) also ask, so the two cannot drift (card 319).
pub fn verify_keep(user: &str, v: &Value, now: &dyn Fn(&str) -> Option<(u64, i64)>) -> Option<Verified> {
    let l = v.get("lookalike")?;
    let (Some(key), Some(st)) = (l["key"].as_str(), l["stamp"].as_str()) else { return Some(Err(changed())) };
    let Some(g) = find(user, st).filter(|g| g.key == key && stamp(user, g) == st) else { return Some(Err(changed())) };
    let keep = v["keep"].as_str().unwrap_or_default();
    if !g.versions.iter().any(|k| k == keep) {
        return Some(Err(changed()));
    }
    let by_id: HashMap<&str, &FileSnap> = g.files.iter().map(|f| (f.id.as_str(), f)).collect();
    let chosen: HashSet<&str> = v["chosen"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let new_best = keep != g.best;
    let (mut ok, mut skipped) = (Vec::new(), Vec::new());
    for id in v["others"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|id| *id != keep) {
        let Some(f) = by_id.get(id) else { return Some(Err(changed())) };
        let copy = rule::Copy { bucket: f.bucket, moment: f.moment, chosen: chosen.contains(id), new_best };
        match rule::may_bin(copy) {
            Ok(()) => ok.push(id.to_string()),
            Err(rule::Left::Moment) => skipped.push(json!({"id": id, "why": super::lookalike_route::MOMENT_STAYS})),
            Err(rule::Left::Stay | rule::Left::KeptByPage) => {
                skipped.push(json!({"id": id, "why": f.why.clone().unwrap_or_else(|| "You chose Keep".into())}))
            }
        }
    }
    // Every file that is kept or binned must still be the one the page showed.
    for id in ok.iter().map(String::as_str).chain(std::iter::once(keep)) {
        let Some(f) = by_id.get(id) else { return Some(Err(changed())) };
        if now(&f.path) != Some((f.size, f.mtime_ns)) {
            return Some(Err(changed()));
        }
    }
    Some(Ok((ok, skipped)))
}

pub const LAST_COPY: &str = "A group always keeps at least one copy. Nothing was binned.";
pub const NOT_MINE: &str = "not in your own files, so it is kept";
pub const KEPT_BY_DEFAULT: &str = "kept by default (not chosen to bin)";

/// "Not duplicates" marks as sorted thumbnail pairs.
pub type Marks = Vec<(String, String)>;

/// What the v3 check reads from the server now (never from the request).
pub struct V3Env<'a> {
    /// The file's (size, mtime_ns) from the index, None when it is gone from the index or disk.
    pub now: &'a dyn Fn(&str) -> Option<(u64, i64)>,
    /// Review r887c M3/M4: the file's sidecar now as `side_print` (read and hashed under the Keep
    /// lock; only this group's files). None: it couldn't be read, so the group is refused.
    pub side: &'a dyn Fn(&str) -> Option<String>,
    /// The file at this path is in the caller's own space.
    pub mine: &'a dyn Fn(&str) -> bool,
    /// A direct, final `moment` pair joins the file at the first path to one at another path.
    pub moment_pair: &'a dyn Fn(&str, &[&str]) -> bool,
    /// The person's "Not duplicates" marks between these files' thumbnails (sorted; None: failed).
    pub marks: &'a dyn Fn(&[&str]) -> Option<Marks>,
}

/// A v3 Keep that passed the check: the files that may go, the rest of the group, and the ticked
/// files that stay with why.
pub struct V3Ok {
    pub group: GroupSnap,
    pub bin: Vec<FileSnap>,
    pub skipped: Vec<Value>,
}

/// Card 319 v3 S4: the check of a v3 Keep (`{lookalike{key, stamp}, bin, chosen}`), run under
/// the person's `keep_lock`. 409 (nothing binned) when the stamp is not the newest answer's for
/// this group, a `bin` id is not in it, the files or the "Not duplicates" marks changed since,
/// or none of the caller's own files would stay (rule 7). Each ticked file goes only as
/// `may_bin_v3` says; another person's file always stays (rule 6).
pub fn verify_v3(user: &str, v: &Value, e: &V3Env) -> Result<V3Ok, Response<Body>> {
    // Card 319 S9: an Exact copies Keep names its group as `exact` (the caller picks `user`, the
    // answers of that list page).
    let l = if v["exact"].is_object() { &v["exact"] } else { &v["lookalike"] };
    let (Some(key), Some(st)) = (l["key"].as_str(), l["stamp"].as_str()) else { return Err(changed()) };
    let Some(g) = find(user, st).filter(|g| g.key == key && stamp(user, g) == st) else { return Err(changed()) };
    if current(user, key).as_deref() != Some(st) {
        return Err(changed());
    }
    let chosen: HashSet<&str> = v["chosen"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut want: Vec<&str> = v["bin"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    want.sort_unstable();
    want.dedup();
    let (mut ok, mut skipped) = (Vec::new(), Vec::new());
    for id in want {
        let Some(f) = g.files.iter().find(|f| f.id == id) else { return Err(changed()) };
        let Some(col) = g.v3.iter().find(|c| c.files.iter().any(|x| x == id)) else { return Err(changed()) };
        if !(e.mine)(&f.path) {
            skipped.push(json!({"id": id, "why": NOT_MINE}));
            continue;
        }
        let moment_pair = col.default == rule::Bucket::Moment.as_str() && {
            let others: Vec<&str> = g.files.iter().filter(|o| o.path != f.path).map(|o| o.path.as_str()).collect();
            (e.moment_pair)(&f.path, &others)
        };
        match rule::may_bin_v3(rule::Ask { bucket: col.default, chosen: chosen.contains(id), moment_pair }) {
            Ok(()) => ok.push(f.clone()),
            Err(h) => {
                let why = match h {
                    rule::Hold::Moment => super::lookalike_route::MOMENT_STAYS.to_string(),
                    rule::Hold::DefaultKeep => KEPT_BY_DEFAULT.to_string(),
                    rule::Hold::Hard | rule::Hold::Unknown => format!("kept: {}", col.hard.unwrap_or("unknown")),
                };
                skipped.push(json!({"id": id, "why": why}));
            }
        }
    }
    // Rule 7 (M2): from the server's own list, at least one of my files stays.
    let gone: HashSet<&str> = ok.iter().map(|f| f.id.as_str()).collect();
    let held: Vec<rule::Held> = g.files.iter().map(|f| rule::Held { id: &f.id, mine: (e.mine)(&f.path) }).collect();
    if !gone.is_empty() && !rule::keeps_one(&held, &gone) {
        return Err(send_json(&json!({"error": LAST_COPY, "skipped": skipped}), 409));
    }
    // Every file binned AND kept is still the one the page showed (M3: a file another tab binned
    // is gone from the disk, so this tab's Keep stops here), its sidecar too (r887b M2: a copy
    // edited since the page loaded is not binned unseen; the whole group is asked again). r887c
    // M3/M4: the sidecar by its content and the page's own "edited" (from the index), so an edit
    // the index hadn't read yet, or a same-size rewrite in one clock tick, refuses too; a sidecar
    // that couldn't be read at the page or now refuses (tri-state).
    let side_moved = |f: &FileSnap| f.side.is_none() || (e.side)(&f.path) != f.side;
    if g.files.iter().any(|f| (e.now)(&f.path) != Some((f.size, f.mtime_ns)) || side_moved(f)) {
        return Err(changed());
    }
    let paths: Vec<&str> = g.files.iter().map(|f| f.path.as_str()).collect();
    if (e.marks)(&paths).as_ref() != Some(&g.marks) {
        return Err(changed());
    }
    Ok(V3Ok { group: g, bin: ok, skipped })
}
