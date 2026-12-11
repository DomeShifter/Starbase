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
}

/// The stamp (v3): sha256 over the user, the best version, each file's id, size, mtime, bucket,
/// moment flag and deciding check, and each column's v3 answer (its files, version, version best,
/// default, reason and Hard reason: a late date read changes a default, so it changes the stamp);
/// first 16 hex characters.
pub fn stamp(user: &str, g: &GroupSnap) -> String {
    let mut h = Sha256::new();
    h.update(b"v3\0");
    h.update(user.as_bytes());
    h.update([0]);
    h.update(g.best.as_bytes());
    for f in &g.files {
        h.update(format!("\0{}\0{}\0{}\0{}\0{}\0{:?}", f.id, f.size, f.mtime_ns, f.bucket, f.moment, f.check).as_bytes());
    }
    for c in &g.v3 {
        h.update(format!("\x01{}\0{:?}\0{}\0{}\0{}\0{}\0{:?}", c.id, c.files, c.version, c.version_best, c.default, c.reason, c.hard).as_bytes());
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

/// The `others` that may go and the ones dropped, or a 409 that bins nothing.
pub type Verified = Result<(Vec<String>, Vec<Value>), Response<Body>>;

pub const CHANGED: &str = "This group changed; it was looked at again.";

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
                skipped.push(json!({"id": id, "why": f.why.clone().unwrap_or_else(|| "Left: kept by the page's choice".into())}))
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
