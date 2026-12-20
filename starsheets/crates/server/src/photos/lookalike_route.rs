//! Photos > Duplicates > Look-alikes (card #199 PR-b, spec steps 4 and 5): the pictures the
//! close check confirmed as the same picture (lookalike.rs), grouped around a best copy.
//!
//! - `GET /api/photos/lookalikes?offset=N`: the groups across my whole library (card 218; a
//!   `folder` sent by an older app is ignored), only pictures I may view (the same rule as
//!   `duplicates`, `routes::library`), 100 groups from `offset`. Groups are stars, not
//!   chains: every member was confirmed directly against the best copy, except that a set of
//!   identical copies (card 207, pictures with the very same sketch) always joins whole, with
//!   the group's best copy on top. Each distinct picture
//!   (same file content) shows once, its exact copies ride along as `copies`.
//! - `POST /api/photos/lookalikes/dismiss` / `undismiss` `{"pairs": [[a, b], ...]}`: "Not
//!   duplicates" and its Undo, per person, keyed by thumbnail key (survives moves and renames).
//! - `POST /api/photos/lookalikes/keepall` `{"key", "stamp", "on"}` (card 319 S5c, rule 10):
//!   "Keep all N files" bins nothing and marks the group reviewed: one `r:<group key>` row per file
//!   id of the group as the page showed it (the server's own copy, found by `stamp`; never ids the
//!   app sends). The group stays hidden while every file id in it is marked, so a new copy or a
//!   new best (a new key) shows it again. `"on": false` (Undo) removes the group's rows.

use std::collections::{HashMap, HashSet};

use axum::body::Body;
use axum::http::Response;
use rusqlite::params;
use serde_json::{Value, json};

use super::best_copy::{self as bc, Bucket, Guard, Version, VersionIn, ranked};
use super::index::{Index, Row};
use super::lookalike::{self, SAME, TIER_IDENTICAL};
use super::routes::{off, photo_json, stars_of, tag};
use super::service;
use crate::{Shared, auth, blocking, error, send_json, sharing};
use starbase_design::lookalike_arrive as arrive;
use starbase_design::lookalike_rule as rule;
use starbase_design::lookalike_versions as lv;

pub const SCHEMA_V12: &str = "BEGIN;
    -- Look-alike pairs someone marked \"Not duplicates\" (a < b, thumbnail keys).
    CREATE TABLE IF NOT EXISTS lookalike_dismissed(
        user TEXT NOT NULL,
        a TEXT NOT NULL,
        b TEXT NOT NULL,
        PRIMARY KEY(user, a, b)
    );
    PRAGMA user_version = 12;
    COMMIT;";

/// A confirmed pair: a, b, reason, crop_pct, whether it links identical copies (card 207).
pub type Confirmed = (String, String, String, i64, bool);

/// Confirmed pairs.
pub fn confirmed(ix: &Index) -> rusqlite::Result<Vec<Confirmed>> {
    // Only pairs judged at the current check version (card 320 review 2): an older verdict waits.
    let mut s = ix.conn().prepare(&format!(
        "SELECT a, b, COALESCE(reason, ''), COALESCE(crop_pct, 0), tier FROM lookalike_pair WHERE {}",
        lookalike::final_sql(SAME)
    ))?;
    s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)? == TIER_IDENTICAL)))?.collect()
}

fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

/// Groups when some pictures are identical copies (card 207). `same` links identical copies
/// (any shape: chains through a representative), `edges` the other confirmed look-alikes. Each
/// identical set stands as one picture (its best copy, check 10 by the save time) in [`stars`];
/// then every set joins its group whole, and the group's best copy (the centre set's copy taken
/// first, card 368) is on top. 50 identical copies are one group. With no `same` links this is
/// [`stars`] with check 10 by the save time.
pub fn stars_with_sets(ranks: &[Version], edges: &[(usize, usize)], same: &[(usize, usize)]) -> Vec<(usize, Vec<usize>)> {
    let n = ranks.len();
    let mut up: Vec<usize> = (0..n).collect();
    for &(a, b) in same.iter().filter(|&&(a, b)| a < n && b < n) {
        let (ra, rb) = (root(&mut up, a), root(&mut up, b));
        up[ra.max(rb)] = ra.min(rb);
    }
    // The sets (in order of their lowest picture) and their best copies: the set's node.
    let mut node = vec![usize::MAX; n];
    let mut sets: Vec<Vec<usize>> = Vec::new();
    for i in 0..n {
        let r = root(&mut up, i);
        if node[r] == usize::MAX {
            node[r] = sets.len();
            sets.push(Vec::new());
        }
        node[i] = node[r];
        sets[node[i]].push(i);
    }
    // Card 368 option B: the SHAPE (each set's node, the star centres, so every group's members)
    // is chosen by the save time, as before check 10 went by the date taken; the owner decided
    // the date may change the best copy, not which pictures form a group. The date taken picks
    // only the best copy inside the centre's set of identical copies (`emit`).
    let shape = bc::save_time_only(ranks);
    let best_of = |m: &[usize]| ranked(&shape, m)[0];
    let bests: Vec<usize> = sets.iter().map(|m| best_of(m)).collect();
    let node_ranks: Vec<Version> = bests.iter().map(|&b| shape[b].clone()).collect();
    let node_edges: Vec<(usize, usize)> =
        edges.iter().filter(|&&(a, b)| a < n && b < n && node[a] != node[b]).map(|&(a, b)| (node[a], node[b])).collect();
    let mut grouped = vec![false; sets.len()];
    let mut out = Vec::new();
    let mut emit = |centre: usize, others: &[usize], grouped: &mut Vec<bool>| {
        // The centre set's copy taken first (all checks, check 10 by the date): same set, same
        // members; every member's own pair is with some copy of this set, as before.
        let best = if sets[centre].len() > 1 { ranked(ranks, &sets[centre])[0] } else { bests[centre] };
        let members: Vec<usize> =
            std::iter::once(centre).chain(others.iter().copied()).flat_map(|s| sets[s].iter().copied()).filter(|&u| u != best).collect();
        let members = ranked(ranks, &members);
        for &s in std::iter::once(&centre).chain(others) {
            grouped[s] = true;
        }
        if !members.is_empty() {
            out.push((best, members));
        }
    };
    for (c, others) in stars(&node_ranks, &node_edges) {
        emit(c, &others, &mut grouped);
    }
    // A set of identical copies with no other look-alike is a group of its own.
    for s in 0..sets.len() {
        if !grouped[s] && sets[s].len() > 1 {
            emit(s, &[], &mut grouped);
        }
    }
    out
}

/// The pairs `user` marked "Not duplicates".
pub fn dismissed(ix: &Index, user: &str) -> rusqlite::Result<HashSet<(String, String)>> {
    let mut s = ix.conn().prepare("SELECT a, b FROM lookalike_dismissed WHERE user = ?1")?;
    s.query_map([user], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// True only when a final pair "saved" again joins these two thumbnails directly (or they are the
/// same picture: the same content and edits). No pair, a missing thumbnail or any other label: false.
fn saved_direct(direct: &HashMap<(String, String), (String, i64)>, a: Option<&str>, b: Option<&str>) -> bool {
    let (Some(a), Some(b)) = (a, b) else { return false };
    a == b || direct.get(&sorted(a, b)).is_some_and(|(r, c)| bc::tickable(r, *c))
}

/// Every ordered pair of pictures (by position in `thumbs`) with a thumbnail of one and a thumbnail
/// of the other marked "Not duplicates" in `gone`: found by walking the marks once, not by trying
/// every thumbnail pair of every candidate pair (card 341).
pub(super) fn apart_units(thumbs: &[&[String]], gone: &HashSet<(String, String)>) -> HashSet<(usize, usize)> {
    let mut of: HashMap<&str, Vec<usize>> = HashMap::new();
    for (u, ts) in thumbs.iter().enumerate() {
        for t in ts.iter() {
            of.entry(t.as_str()).or_default().push(u);
        }
    }
    let mut out = HashSet::new();
    for (a, b) in gone {
        if a > b {
            continue; // marks are stored sorted; the old per-pair check only ever looked up sorted keys
        }
        let (Some(ua), Some(ub)) = (of.get(a.as_str()), of.get(b.as_str())) else { continue };
        for &x in ua {
            for &y in ub {
                out.insert((x, y));
                out.insert((y, x));
            }
        }
    }
    out
}

fn sorted(a: &str, b: &str) -> (String, String) {
    if a <= b { (a.to_string(), b.to_string()) } else { (b.to_string(), a.to_string()) }
}

/// Marks (or, `on` false, unmarks) pairs as "Not duplicates" for `user`.
pub fn dismiss(ix: &Index, user: &str, pairs: &[(String, String)], on: bool) -> rusqlite::Result<usize> {
    let sql = if on {
        "INSERT OR IGNORE INTO lookalike_dismissed(user, a, b) VALUES (?1, ?2, ?3)"
    } else {
        "DELETE FROM lookalike_dismissed WHERE user = ?1 AND a = ?2 AND b = ?3"
    };
    // One transaction: a page of marks is one disk write, not one per pair; all or none.
    let tx = ix.conn().unchecked_transaction()?;
    let mut n = 0;
    {
        let mut st = tx.prepare_cached(sql)?;
        let v = if on { serde_json::Value::Bool(true) } else { serde_json::Value::Null };
        for (a, b) in pairs {
            let (a, b) = sorted(a, b);
            n += st.execute(params![user, a, b])?;
            super::decisions_ix::note_value(&tx, &format!("apart:{user}:{a}:{b}"), v.clone(), user)?; // s4-apart
        }
    }
    tx.commit()?;
    Ok(n)
}

/// What the best-copy rule looks at (spec §5).
/// Star groups from confirmed edges between pictures `0..ranks.len()`: in each connected part
/// the best copy is the centre and only pictures confirmed directly against it join; the rest
/// form further groups. Returns (best, members best-first order of rank).
pub fn stars(ranks: &[Version], edges: &[(usize, usize)]) -> Vec<(usize, Vec<usize>)> {
    let mut adj: Vec<HashSet<usize>> = vec![HashSet::new(); ranks.len()];
    for &(a, b) in edges {
        if a != b && a < ranks.len() && b < ranks.len() {
            adj[a].insert(b);
            adj[b].insert(a);
        }
    }
    let mut left: Vec<bool> = adj.iter().map(|s| !s.is_empty()).collect();
    let mut out = Vec::new();
    // `left` only ever goes from true to false, so a picture passed over once (no one left to
    // pair with) never qualifies later: each search resumes where the last one stopped, not at 0.
    let mut from = 0;
    while let Some(start) = (from..ranks.len()).find(|&i| left[i] && adj[i].iter().any(|&j| left[j])) {
        from = start;
        // The connected part (within what is left).
        let (mut part, mut stack, mut seen) = (Vec::new(), vec![start], HashSet::from([start]));
        while let Some(i) = stack.pop() {
            part.push(i);
            for &j in &adj[i] {
                if left[j] && seen.insert(j) {
                    stack.push(j);
                }
            }
        }
        part.sort_unstable();
        let best = ranked(ranks, &part).first().copied().unwrap_or(start);
        let mut members: Vec<usize> = adj[best].iter().copied().filter(|&j| left[j]).collect();
        members.sort_unstable();
        let members = ranked(ranks, &members);
        left[best] = false;
        for &m in &members {
            left[m] = false;
        }
        if !members.is_empty() {
            out.push((best, members));
        }
    }
    out
}

/// The words under a picture for a confirmed pair's reason.
pub fn label(reason: &str, crop_pct: i64) -> String {
    match reason {
        "smaller" => "Smaller copy".into(),
        "saved" => "Saved again".into(),
        "moment" => MOMENT.into(),
        "colours" => "Colours changed".into(),
        "turned" => "Turned sideways".into(),
        "cropped" => format!("Cropped (about {crop_pct}% cut)"),
        "cropped bw" => format!("Cropped (about {crop_pct}% cut), black and white"),
        "cropped colours" => format!("Cropped (about {crop_pct}% cut), colours changed"),
        _ => "Same picture".into(),
    }
}

/// A separate photo taken a moment after the other (card 320): its label and the group's kind.
pub const MOMENT: &str = "Taken a moment apart";
/// Why such a photo is never ticked for the Bin (James, 10 Dec).
pub const MOMENT_STAYS: &str = "Kept unless you tick it";
/// Keep's moment check could not run (DB error, no photo service): nothing is binned.
pub const CHECK_FAILED: &str = "Couldn't check these photos just now; nothing was binned.";

/// True for reasons that mean someone changed the picture (the group is "Edited or cropped").
pub fn edited(reason: &str) -> bool {
    matches!(reason, "colours" | "cropped" | "cropped bw" | "cropped colours")
}

/// An edit against its camera original is never binned (owner, 10 Dec, Q1).
pub const EDIT_STAYS: &str = "Your edit, kept";
/// The checks went round in a circle and it is better on one: it stays (owner, Q2).
pub const CLOSE_CALL: &str = "Close call, so it is kept";
/// A cropped, recoloured, turned or much smaller copy: never ticked (James, 10 Dec).
pub const CHANGED_STAYS: &str = "A changed copy, so it is kept";
/// Its details are not read yet: never ticked until they are (card 319 S1b).
pub const READING: &str = "Still reading its details";

/// The key of [`why_not`]'s answer (spec §2 `stay`), same order.
pub fn stay_key(can_bin: bool, in_album: bool, starred: bool, held: Option<&str>, edits: bool, theirs: bool) -> Option<&'static str> {
    if theirs {
        Some("theirs")
    } else if !can_bin {
        Some("shared")
    } else if in_album {
        Some("album")
    } else if starred {
        Some("starred")
    } else if edits {
        Some("edited")
    } else if held == Some(super::dups_keep::UNCHECKED) {
        Some("unchecked")
    } else if held.is_some() {
        Some("rated")
    } else {
        None
    }
}

/// Why a copy is not ticked for the Bin (None: ticked).
pub fn why_not(can_bin: bool, in_album: bool, starred: bool, held: Option<&str>, edits: bool, theirs: Option<&str>) -> Option<String> {
    // `theirs`: "belongs to <name>" when the copy isn't in my own space (card 302).
    if let Some(t) = theirs {
        Some(match t.strip_prefix("belongs to ") {
            Some(name) => format!("{name}'s file, so it is kept"),
            None => format!("{t}, so it is kept"),
        })
    } else if !can_bin {
        Some("Shared with you, so it is kept".into())
    } else if in_album {
        Some("In an album, so it is kept".into())
    } else if starred {
        Some("Starred, so it is kept".into())
    } else if edits {
        Some("Edited in Starbase, so it is kept".into())
    } else if held == Some(super::dups_keep::UNCHECKED) {
        // Its sidecar or folder can't be read: say so, never "edited" or "rated" (review 7, N1).
        Some("Couldn't check its edits, so it's kept".into())
    } else if held.is_some() {
        // Its sidecar (and the rating) would go to the Bin with it (data review 5, a).
        Some("Has a rating, so it is kept".into())
    } else {
        None
    }
}

/// `Some(answer)` for `/api/photos/lookalikes…`.
pub(super) async fn route(app: &Shared, m: &str, p: &[String], q: &HashMap<String, String>, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    match (m, p.len(), p.get(2).map(String::as_str)) {
        ("GET", 2, _) => lookalikes(app, q, me).await,
        ("POST", 3, Some(w @ ("dismiss" | "undismiss"))) => mark(app, me, body, w == "dismiss").await,
        ("POST", 3, Some("keepall")) => keep_all(app, me, body).await,
        (_, 2, _) => error(405, "use GET"),
        _ => error(404, "not found"),
    }
}

async fn mark(app: &Shared, me: Option<auth::User>, body: &[u8], on: bool) -> Response<Body> {
    if app.auth && me.is_none() {
        return error(401, "sign in first");
    }
    let who = me.map(|u| u.username).unwrap_or_default();
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let pairs: Vec<(String, String)> = v["pairs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p[0].as_str()?.to_string(), p[1].as_str()?.to_string())))
        .take(10_000)
        .collect();
    if pairs.is_empty() {
        return error(400, "no pairs");
    }
    let a = app.clone();
    let done = off(move || service(&a.store).map(|svc| svc.with_db(|ix| dismiss(ix, &who, &pairs, on)))).await.flatten();
    match done {
        Some(Ok(n)) => send_json(&json!({ "changed": n }), 200),
        Some(Err(_)) => error(500, "server error"),
        None => error(503, super::not_set_up()),
    }
}

/// Card 319 S5c: "Keep all" (rule 10) and its Undo. See the module notes.
async fn keep_all(app: &Shared, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    if app.auth && me.is_none() {
        return error(401, "sign in first");
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let on = v["on"].as_bool().unwrap_or(true);
    let Some(key) = v["key"].as_str().map(str::to_string).filter(|k| !k.is_empty() && k.len() <= 64) else {
        return error(400, "Say which group.");
    };
    // Card 368 S6a: the lock, the stamp check, the file check and the marks are one function
    // shared with Keep (`keep_merge::keep_all_v3`).
    let stamp = v["stamp"].as_str().map(str::to_string);
    let a = app.clone();
    match off(move || super::keep_merge::keep_all_v3(&a, me.as_ref(), &key, stamp.as_deref(), on)).await {
        Some(Ok(n)) => send_json(&json!({ "changed": n, "binned": 0 }), 200),
        Some(Err(refused)) => refused,
        None => error(500, "server error"),
    }
}

/// "Keep all" marks: group key -> the file ids marked.
type Kept = HashMap<String, HashSet<String>>;

/// Thumbnails sketched at the current version, and the pairs still waiting for the close check.
type Checked = (HashSet<String>, Vec<(String, String)>);

fn checked(ix: &Index) -> rusqlite::Result<Checked> {
    let c = ix.conn();
    let hashed = c
        .prepare("SELECT thumb FROM lookalike_hash WHERE version = ?1")?
        .query_map([lookalike::HASH_VERSION], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let waiting = c
        .prepare(&format!("SELECT a, b FROM lookalike_pair WHERE {}", lookalike::not_final_sql()))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok((hashed, waiting))
}

/// Card 319 S11: file rows sent per folder of a column in `v3.folders` (counts stay exact).
const FOLDER_ROWS: usize = 50;
/// One folder of a column in `v3.folders`: files, bytes, hard keeps, the first rows.
type FolderAcc = (u64, u64, u64, Vec<Value>);

/// What [`v3_of`] reads about one group (all from the server's own index, never the client).
struct V3Ctx<'a> {
    units: &'a [Unit],
    /// The group's columns (indexes into `units`), best first.
    us: &'a [usize],
    vs: &'a [Version],
    rk: &'a bc::Ranking,
    adj: &'a HashMap<usize, Vec<(usize, lv::Pair)>>,
    unfinal: &'a HashSet<&'a str>,
    moment: &'a dyn Fn(usize) -> bool,
    unchecked: &'a [bool],
    facts: &'a [ColFact],
    recv: &'a [Recv],
    stacks: &'a [Stack],
    /// The present time (UTC, `YYYY-MM-DDTHH:MM:SS`): a date after it is no date (E29).
    now: &'a str,
    /// The group's "Not duplicates" marks (thumbnail keys): no date crosses one (card 368 S12-B).
    marks: &'a [(String, String)],
}

/// Card 368 S3b-B: one column's files as the giver rule reads them (`arrive::File`, in the order
/// the page shows them), each file's id, and whether the date of the file that would be kept is
/// typed ([`typed_date`]).
struct Stack {
    ids: Vec<String>,
    files: Vec<arrive::File>,
    typed: bool,
    /// One of its pictures could not be read to tell a real taken date from a saved one
    /// (card 368 S4a-4): the column gives nothing and receives nothing.
    unread: bool,
}

/// E30: the date of the picture at `path` stands in its details file. Starbase cannot tell a
/// date the person typed (in any program) from another date written there, so every such date
/// counts as typed: never replaced, never filled over. A date read from the picture itself is
/// not typed. A details file that can't be read counts as typed too: what can't be checked is
/// never touched.
///
/// `file` is the picture's details file as `edits::details_file` read it (card 368 S3c: the
/// same read that says whether the file can take details; it is not read a second time).
/// [`typed_date`] from the worked-out fact (`None` = not known, which counts as typed).
pub(super) fn typed_flag(typed: Option<bool>) -> bool {
    typed.is_none_or(|t| t)
}

pub(super) fn typed_date(file: &super::edits::DetailsFile) -> bool {
    file.side.as_ref().is_none_or(|side| side.as_ref().is_some_and(|d| super::sidecar_meta::read(&d.bytes).taken.is_some()))
}

/// One file as the giver rule reads it on a page (Look-alikes and, card 368 S4a-3, Exact
/// copies): its values from the index, as the page shows them. `entry` (the disk entry) is not
/// read on a page: not known, so the rule sends no identical file to the Bin (slice S8).
pub(super) fn giver_file(f: &Row, can: arrive::Can, may_bin: bool, marked: bool) -> arrive::File {
    arrive::File {
        path: f.path.clone(),
        can,
        may_bin,
        entry: None,
        marked,
        sorted: bc::folder_kind(&f.path) == bc::FolderKind::Sorted,
        time: f.mtime_ns,
        vals: arrive::Vals {
            taken: f.meta.taken.clone(),
            lat: f.meta.lat,
            lon: f.meta.lon,
            alt: f.meta.alt,
            make: f.meta.make.clone(),
            model: f.meta.model.clone(),
        },
    }
}

/// Card 368 S8-1: the disk entry of the file at `path` (a store path), as one number: two names
/// of one entry give the same number. `None` when it can't be read (any error): not known, so
/// the file never goes (P13).
pub(super) fn disk_entry(st: &crate::store::Store, path: &str) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(st.full(path)).ok()?;
    let mut h = std::hash::DefaultHasher::new();
    (m.dev(), m.ino()).hash(&mut h);
    Some(h.finish())
}

/// E14 (James Q5), the read-only answer, for the default ticks `bin`: per column, the details
/// of its own that can reach no kept copy of mine BECAUSE a kept copy of mine can't be written
/// (its folder is read-only, or I may not edit it). Two cases, both worked out by the shared
/// rule: a detail that goes to the Bin with the column and that no kept copy of mine has or
/// receives (`lost_with_bin`); and an earlier date that would replace such a kept copy's later
/// one could it be written. Every kept copy can be written: nothing is held.
fn held_details(cols: &[arrive::ColAll], bin: &[bool], now: &str) -> Vec<rule::Details> {
    let plan = arrive::arriving_all(cols, bin, now);
    if !(0..cols.len()).any(|t| arrive::blocked(cols, &plan, t)) {
        return vec![rule::Details::default(); cols.len()];
    }
    // Card 368 S11: the shared rule (`lookalike_arrive::lost_for_ticks`), the page's and Keep's.
    arrive::lost_for_ticks(cols, bin, now)
}

/// Card 368 S3b-B: the present time for the giver rule (UTC, `YYYY-MM-DDTHH:MM:SS`; a date
/// after it is no date, E29), for the page and for a filling Keep. A clock that can't be read
/// gives 1970: every date is then "in the future" and none is used.
pub(super) fn now_utc() -> String {
    let now_secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    bc::iso(now_secs).trim_end_matches('Z').to_string()
}

/// Card 368 S3b-B: what Keep WOULD do under the default ticks (`arrive::arriving_all`), for the
/// answer's preview, and (card 368 S4a-1) the columns it was worked out from: they go into the
/// group's snapshot, where a filling Keep compares them with the disk.
struct Giver {
    plan: arrive::Plan,
    cols: Vec<arrive::ColAll>,
}

/// Review r906 L1/M1: a column's receiver (card 368 S8-2, D5: the stack's one file,
/// `stack_keeper`, when it can take details: what Keep writes): its id and its row.
#[derive(Clone, Debug, Default)]
struct Recv {
    id: Option<String>,
    row: Option<usize>,
}

/// The route's per-column facts: id, whose, can bin, reason, crop, moment, why it stays.
type ColFact = (String, Option<String>, bool, String, i64, bool, Option<String>);

/// Card 319 v3 S3: each column's version and default (spec rules 2-4 and 6). A column stands
/// for its first file (as the old buckets do): one whose first file is not mine is a Hard keep.
fn v3_of(c: &V3Ctx) -> (bc::V3All, Giver) {
    let n = c.us.len();
    let at: HashMap<usize, usize> = c.us.iter().enumerate().map(|(k, &u)| (u, k)).collect();
    let mut edges = Vec::new();
    for (k, u) in c.us.iter().enumerate() {
        for &(o, p) in c.adj.get(u).into_iter().flatten() {
            if let Some(&k2) = at.get(&o)
                && k < k2
            {
                edges.push((k, k2, p));
            }
        }
    }
    let moment_pair = |a: usize, b: usize| edges.iter().any(|e| (e.0, e.1) == (a, b) && e.2 == lv::Pair::Moment);
    let mut pos = vec![n; n];
    for (i, &k) in c.rk.order.iter().enumerate() {
        if let Some(p) = pos.get_mut(k) {
            *p = i;
        }
    }
    let unread = |v: &Version| {
        matches!(v.quality, bc::Fact::Unread)
            || matches!(v.original, bc::Fact::Unread)
            || matches!(v.people, bc::Fact::Unread)
            || matches!(v.notes, bc::Fact::Unread)
    };
    let cols: Vec<bc::V3In> =
        c.us.iter()
            .enumerate()
            .map(|(k, &u)| {
                let rows = &c.units[u].rows;
                let rv = &c.recv[k];
                let of = |r: &Row| rule::Details {
                    date: r.meta.taken.is_some(),
                    place: r.meta.lat.is_some() && r.meta.lon.is_some(),
                    camera: r.meta.make.is_some() || r.meta.model.is_some(),
                };
                // `can_bin`: the first file is mine and I may bin it (the route's own check).
                let (theirs, can_bin) = (&c.facts[k].1, c.facts[k].2);
                let compared = n < 2 || edges.iter().any(|e| e.0 == k || e.1 == k);
                let hard = if !can_bin {
                    Some(if theirs.is_some() { rule::Hard::NotMine } else { rule::Hard::Shared })
                } else if unread(&c.vs[k]) {
                    Some(rule::Hard::Reading)
                } else if c.unchecked[k] {
                    Some(rule::Hard::Unchecked)
                } else if !compared {
                    Some(rule::Hard::NotCompared)
                } else {
                    None
                };
                bc::V3In {
                    key: rows[0].path.clone(),
                    pos: pos[k],
                    moment: (c.moment)(u),
                    alone: rows.iter().any(|r| r.edits.is_some()) || c.units[u].thumbs.iter().any(|t| c.unfinal.contains(t.as_str())),
                    hard,
                    details: rule::Details {
                        date: rows.iter().any(|r| r.meta.taken.is_some()),
                        place: rows.iter().any(|r| r.meta.lat.is_some() && r.meta.lon.is_some()),
                        camera: rows.iter().any(|r| r.meta.make.is_some() || r.meta.model.is_some()),
                    },
                    // L2: what the receiver file itself has (Keep reads exactly that file).
                    mine: rv.row.is_some(),
                    has: rv.row.and_then(|i| rows.get(i)).map(of).unwrap_or_default(),
                    // L5 (lead 2026-12-12): only the moment photo itself moves nothing: a column
                    // with a moment link and no other link in the group (a pair with any moment
                    // row counts as a moment link, as card 320 reads it).
                    moment_photo: (c.moment)(u) && !edges.iter().any(|e| (e.0 == k || e.1 == k) && !moment_pair(e.0, e.1)),
                }
            })
            .collect();
    // Card 368 S3b-B: the same columns as the giver rule reads them. A column still being read,
    // with a details file that could not be read, or not compared yet gives nothing and
    // receives nothing (E7), whoever owns it.
    let quiet = |k: usize| unread(&c.vs[k]) || c.stacks[k].unread || c.unchecked[k] || !(n < 2 || edges.iter().any(|e| e.0 == k || e.1 == k));
    // Card 368 S12-B data review (MUST 2): the columns each column carries a "Not duplicates"
    // mark with, from any of its pictures' thumbnail keys, both ways round.
    let thumbs = |k: usize| c.units[c.us[k]].thumbs.iter().map(String::as_str).collect::<HashSet<&str>>();
    let apart = |k: usize| -> Vec<usize> {
        let mine = thumbs(k);
        (0..n)
            .filter(|&o| o != k)
            .filter(|&o| {
                let theirs = thumbs(o);
                c.marks.iter().any(|(a, b)| {
                    (mine.contains(a.as_str()) && theirs.contains(b.as_str())) || (mine.contains(b.as_str()) && theirs.contains(a.as_str()))
                })
            })
            .collect()
    };
    let all = |out: &[bc::V3Out]| -> Vec<arrive::ColAll> {
        (0..n)
            .map(|k| arrive::ColAll {
                version: out[k].version,
                version_best: out[k].best,
                moment: cols[k].moment_photo,
                unread: quiet(k),
                typed: c.stacks[k].typed,
                files: c.stacks[k].files.clone(),
                apart: apart(k),
            })
            .collect()
    };
    let bins = |out: &[bc::V3Out]| out.iter().map(|o| o.bucket == rule::Bucket::Bin).collect::<Vec<bool>>();
    let v3 = bc::v3_answer_held(&cols, &edges, &|out| held_details(&all(out), &bins(out), c.now));
    let cols = all(&v3.out);
    let plan = arrive::arriving_all(&cols, &bins(&v3.out), c.now);
    (v3, Giver { plan, cols })
}

/// One distinct picture: its rows (same content; the first stands for it) and thumbnail keys.
struct Unit {
    rows: Vec<Row>,
    thumbs: Vec<String>,
}

async fn lookalikes(app: &Shared, q: &HashMap<String, String>, me: Option<auth::User>) -> Response<Body> {
    super::lookalike_cache::serve(app, me, super::routes::page_of(q)).await
}

/// The whole Look-alikes answer for `me`, every group (card 312 P2: lookalike_cache.rs keeps it
/// and pages it). `None`: the server failed (500).
pub(super) async fn build(app: &Shared, me: Option<auth::User>) -> Result<super::lookalike_cache::Built, u16> {
    let mut laps = Laps::new();
    let me2 = me.clone();
    // The whole library (card 218): the open folder no longer limits it.
    let (lib, albums) = blocking(app, move |a| {
        super::give_mount_ids(&a.store);
        let counts = super::visible::Visible::counts(a);
        let acc = sharing::Access::new(&a.store, a.auth, me2.as_ref());
        let who = me2.as_ref().map(|u| u.username.clone()).unwrap_or_default();
        let albums: HashSet<String> = super::albums::load_for(a, &who).iter().flat_map(super::albums::files_of).collect();
        // Card 345 S4: only the pictures All photos counts (visible.rs): never proposed as "goes",
        // never counted in a stack.
        (super::visible::Visible::library_listing(a, &acc, &me2, counts), albums)
    })
    .await
    .ok_or(500u16)?;
    laps.lap("A");
    let (ids, bin) = (&lib.ids, &lib.bin);
    let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let who = user.clone();
    let snap_owner = super::lookalike_keep::owner(&app.store.root, &user);
    let now_text = now_utc();
    let store = app.clone();
    let a = app.clone();
    type Got = (Vec<Row>, Vec<Confirmed>, HashSet<(String, String)>, Checked, bool, HashMap<String, bc::ShotMarks>, Kept, super::file_facts::Facts);
    // Card 331 B11: `Some(Err(_))` = the database could not be read (a 503, never "nothing to show").
    // Review r1031 B1: the files I may open (a View share included). Keep-record names are read
    // only from these: identical pictures share one marks entry, so a sidecar of a file I can't
    // open would otherwise put its names on my own copy.
    let may_open: HashSet<String> = ids.keys().cloned().collect();
    let got: Option<Result<Got, rusqlite::Error>> = off(move || {
        let svc = service(&a.store)?;
        let rows = super::routes::library_rows(&svc);
        // A page load deletes nothing: "Keep all" marks of groups no picture has any more are kept
        // (card 332 S4: never swept; hiding is decided against the groups there now).
        let read = svc.with_db(|ix| {
            let kept = super::dups_keep::kept_by(ix, &user, super::dups_keep::KeptBy::Lookalike)?;
            Ok::<_, rusqlite::Error>((confirmed(ix)?, dismissed(ix, &user)?, checked(ix)?, super::tags::on(ix), bc::load_marks(ix)?, kept))
        });
        let (pairs, gone, checked, ai, marks, kept) = match read {
            Ok(t) => t,
            Err(e) => return Some(Err(e)),
        };
        // Card 319 v3 S5a: people names a Keep moved onto a copy live in its sidecar's Keep record;
        // the "No people tags" check reads them together with the file's own (paired copies only).
        let mut marks = marks;
        let paired: HashSet<&str> = pairs.iter().flat_map(|p| [p.0.as_str(), p.1.as_str()]).collect();
        // Card 390 S2: these sidecars are read first, 8 at a time (the build's facts), with the
        // same gate as the loop: only files I may open (review r1031 B1).
        let people_of: Vec<&Row> = rows
            .iter()
            .filter(|r| r.side.is_some() && may_open.contains(&r.path) && r.thumb_key().is_some_and(|t| paired.contains(t) && marks.contains_key(t)))
            .collect();
        let mut facts = super::file_facts::Facts::with_people();
        facts.gather(&a.store, &people_of.iter().map(|r| r.path.clone()).collect::<Vec<_>>(), super::real_taken::BUILD_LANES);
        for r in people_of {
            let Some(m) = r.thumb_key().and_then(|t| marks.get_mut(t)) else { continue };
            for n in facts.people(&a.store, &r.path) {
                let p = m.people.get_or_insert_with(Vec::new);
                if !p.contains(&n) {
                    p.push(n);
                }
            }
        }
        Some(Ok((rows, pairs, gone, checked, ai, marks, kept, facts)))
    })
    .await
    .flatten();
    laps.lap("B");
    let (rows, pairs, gone, (hashed, waiting), ai, marks, kept, facts) = match got.ok_or(500u16)? {
        Ok(t) => t,
        Err(e) => {
            eprintln!("lookalikes: database read failed: {e}");
            return Err(503);
        }
    };
    // Each final pair by its two thumbnails, for the tick: only a pair "saved" again DIRECTLY
    // with the best copy proves a copy may be ticked, never a link through a third picture
    // (card 319 review round 2: Keep re-checks the same way, so the page never ticks what Keep refuses).
    let direct: HashMap<(String, String), (String, i64)> = pairs.iter().map(|(a, b, r, c, _)| (sorted(a, b), (r.clone(), *c))).collect();
    if !lib.has_root && !rows.iter().any(|r| ids.contains_key(&r.path)) {
        return Ok(super::lookalike_cache::Built::with_ids(&json!({ "enabled": false, "hidden": [], "total": 0 }), &[], &HashMap::new()));
    }
    let stars_on = stars_of(app, me.as_ref()).await;

    // Distinct pictures (by content hash), only those I may view.
    let mut rows: Vec<Row> = rows.into_iter().filter(|r| ids.contains_key(&r.path) && r.hash.is_some() && r.media.starts_with("image/")).collect();
    rows.sort_by(|a, b| a.path.cmp(&b.path));
    let (mut units, mut by_hash, mut by_thumb) = (Vec::<Unit>::new(), HashMap::<String, usize>::new(), HashMap::<String, usize>::new());
    for r in rows {
        let h = r.hash.clone().unwrap_or_default();
        let u = *by_hash.entry(h).or_insert_with(|| {
            units.push(Unit { rows: Vec::new(), thumbs: Vec::new() });
            units.len() - 1
        });
        if let Some(t) = r.thumb_key().map(str::to_string) {
            by_thumb.entry(t.clone()).or_insert(u);
            if !units[u].thumbs.contains(&t) {
                units[u].thumbs.push(t);
            }
        }
        units[u].rows.push(r);
    }
    let unfinal: HashSet<&str> = waiting.iter().flat_map(|(a, b)| [a.as_str(), b.as_str()]).collect();
    let stem = |r: &Row| (r.folder.clone(), r.name.rsplit_once('.').map(|(s, _)| s.to_lowercase()).unwrap_or_default());
    // Card 319 v3 S3: every raw final pair row between two pictures, for the versions. Never
    // `why`/`direct` (one row per pair, whichever came first or last): rows that disagree count
    // as different looks (lookalike_versions), so a version never depends on row order.
    // Two pictures never link here when the person marked any of their thumbnail pairs "Not
    // duplicates" (that choice always wins: data review r878 round 1), nor when they are a RAW
    // and its own JPEG (one stack, never look-alikes: neither is a lesser copy to bin).
    let apart = apart_units(&units.iter().map(|u| u.thumbs.as_slice()).collect::<Vec<_>>(), &gone);
    let marked_apart = |ua: usize, ub: usize| apart.contains(&(ua, ub));
    let mut adj: HashMap<usize, Vec<(usize, lv::Pair)>> = HashMap::new();
    for (ta, tb, reason, crop, same) in &pairs {
        let (Some(&ua), Some(&ub)) = (by_thumb.get(ta), by_thumb.get(tb)) else { continue };
        if ua == ub || gone.contains(&sorted(ta, tb)) || marked_apart(ua, ub) || stem(&units[ua].rows[0]) == stem(&units[ub].rows[0]) {
            continue;
        }
        let p = bc::v3_pair(reason, *crop, *same);
        adj.entry(ua).or_default().push((ub, p));
        adj.entry(ub).or_default().push((ua, p));
    }
    // Confirmed edges between distinct pictures, split into shown and "Not duplicates".
    let (mut shown, mut hidden, mut why) = (Vec::new(), Vec::new(), HashMap::<(usize, usize), (String, i64)>::new());
    // Identical copies (card 207) link through their set's representative, which may be a
    // picture I cannot see here: the sets are found over all thumbnail keys first, and the
    // copies I can see are linked to the first of them (`lead`), standing for the whole set.
    let mut tid: HashMap<String, usize> = HashMap::new();
    let mut up: Vec<usize> = Vec::new();
    for (ta, tb, ..) in pairs.iter().filter(|p| p.4) {
        for t in [ta, tb] {
            if !tid.contains_key(t) {
                tid.insert(t.clone(), up.len());
                up.push(up.len());
            }
        }
        let (ra, rb) = (root(&mut up, tid[ta]), root(&mut up, tid[tb]));
        up[ra.max(rb)] = ra.min(rb);
    }
    let mut set_lead: HashMap<usize, (usize, String)> = HashMap::new();
    let mut seen: Vec<(&String, usize)> = by_thumb.iter().filter(|(t, _)| tid.contains_key(*t)).map(|(t, &u)| (t, u)).collect();
    seen.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(b.0)));
    for (t, u) in &seen {
        let r = root(&mut up, tid[*t]);
        set_lead.entry(r).or_insert((*u, (*t).clone()));
    }
    let mut lead: HashMap<usize, usize> = HashMap::new();
    let (mut shown_same, mut hidden_same) = (Vec::new(), Vec::new());
    let mut links = Vec::new();
    for (ta, tb, reason, crop, same) in &pairs {
        if *same {
            // Each copy I can see links to its set's lead (the lead's own pair gives it a reason).
            for t in [ta, tb] {
                let (Some(&u), Some(r)) = (by_thumb.get(t), tid.get(t).copied()) else { continue };
                let r = root(&mut up, r);
                let (l, lt) = set_lead[&r].clone();
                lead.insert(u, l);
                if u != l {
                    links.push((t.clone(), lt, u, l, reason.clone(), *crop));
                } else {
                    why.entry((l, l)).or_insert((reason.clone(), *crop));
                }
            }
        }
    }
    for (t, lt, u, l, reason, crop) in links {
        // A RAW and its own JPEG are one stack, never look-alikes.
        if stem(&units[u].rows[0]) == stem(&units[l].rows[0]) {
            continue;
        }
        let k = (u.min(l), u.max(l));
        if why.insert(k, (reason, crop)).is_some() {
            continue;
        }
        if gone.contains(&sorted(&t, &lt)) { hidden_same.push(k) } else { shown_same.push(k) }
    }
    let mut unit_of = |t: &String| -> Option<usize> {
        let r = tid.get(t).map(|&i| root(&mut up, i));
        by_thumb.get(t).copied().or_else(|| r.and_then(|r| set_lead.get(&r)).map(|l| l.0))
    };
    // Moment links come from the RAW pairs, never from `why` (which keeps one reason per edge,
    // so a later "saved" pair could hide a moment pair: data review card 320 round 1).
    let mut moment_links: HashSet<(usize, usize)> = HashSet::new();
    for (ta, tb, reason, _, _) in &pairs {
        if reason != "moment" {
            continue;
        }
        if let (Some(ua), Some(ub)) = (unit_of(ta), unit_of(tb))
            && ua != ub
        {
            moment_links.insert((ua.min(ub), ua.max(ub)));
        }
    }
    for (ta, tb, reason, crop, same) in pairs {
        if same {
            continue;
        }
        let (Some(ua), Some(ub)) = (unit_of(&ta), unit_of(&tb)) else { continue };
        // A RAW and its own JPEG are one stack, never look-alikes.
        if ua == ub || stem(&units[ua].rows[0]) == stem(&units[ub].rows[0]) {
            continue;
        }
        let k = (ua.min(ub), ua.max(ub));
        if why.insert(k, (reason, crop)).is_some() {
            continue;
        }
        if gone.contains(&sorted(&ta, &tb)) { hidden.push(k) } else { shown.push(k) }
    }
    // Card 368 S4a-4: ONE date source for this page and Keep. The index also holds the date a
    // picture was last SAVED when it records no taken date; Keep never reads that one. So for
    // every picture of a group (never the whole library) a date that is only the saved date
    // is no date here either: taken out of the row before anything below reads it.
    // `blind`: pictures that could not be read to tell. Their date stays as the index has it
    // (it may keep a copy, never bin one) and their column gives and receives nothing.
    let mut blind: HashSet<String> = HashSet::new();
    let grouped: HashSet<usize> = shown.iter().chain(&shown_same).chain(&hidden).chain(&hidden_same).flat_map(|&(a, b)| [a, b]).collect();
    // Read off the async threads (card 368 S4a-5): a picture may be read up to 32 MB.
    let to_read: Vec<Row> = grouped.iter().flat_map(|&u| units[u].rows.iter().cloned()).collect();
    laps.lap("D");
    // Card 390 S2: with them, each grouped picture's details file, once, 8 at a time (the
    // stage B ones are not read again). Below, each place asks for it with its own gate.
    let (own, e_stats, sides_read) = super::real_taken::dates_and_facts(&store, to_read, Some(facts), super::real_taken::BUILD_LANES).await;
    laps.lap("E");
    for u in grouped {
        for r in &mut units[u].rows {
            match super::real_taken::of(&own, &r.path) {
                Some(true) => r.meta.taken = None,
                Some(false) => {}
                None => drop(blind.insert(r.path.clone())),
            }
        }
    }
    let ranks: Vec<Version> = units
        .iter()
        .map(|u| {
            let r = &u.rows[0];
            let theirs = super::dups_keep::theirs(&who, &r.path);
            let vin = VersionIn {
                files: u.rows.iter().map(|f| (f.path.as_str(), f.size, f.mtime_ns)).collect(),
                mine: theirs.is_none(),
                owner: theirs,
                pixels: (r.meta.width, r.meta.height),
                place: r.meta.lat.zip(r.meta.lon),
                // Card 368 S13b: check 10's date taken, from the same dates (saved-only ones
                // already taken out above); a file not readable to tell = Unread (save time).
                taken: bc::taken_of(u.rows.iter().map(|f| f.meta.taken.as_deref()), u.rows.iter().any(|f| blind.contains(&f.path)), &now_text),
            };
            bc::version_of(&vin, r.thumb_key().and_then(|t| marks.get(t)))
        })
        .collect();
    laps.lap("F");
    let snaps = std::cell::RefCell::new(HashMap::<String, super::lookalike_keep::GroupSnap>::new());
    // A member's reason: its own pair with the best copy, else its set's, else its identical link.
    let reason_of = |u: usize, best: usize| -> (String, i64) {
        let w = |a: usize, b: usize| why.get(&(a.min(b), a.max(b))).cloned();
        let l = lead.get(&u).copied().unwrap_or(u);
        w(u, best).or_else(|| w(l, best)).or_else(|| w(u, l)).or_else(|| why.get(&(l, l)).cloned()).unwrap_or_default()
    };
    let group = |best: usize, members: &[usize], links: &[(usize, usize)]| -> Value {
        let mut kind_edited = false;
        let inside: HashSet<usize> = std::iter::once(best).chain(members.iter().copied()).collect();
        // A picture with a "moment" link to another in this group is a separate photo: never
        // ticked, never in bin_n or free (card 320). The one place that decides it.
        let moment = |u: usize| moment_links.iter().any(|&(a, b)| (a == u || b == u) && inside.contains(&a) && inside.contains(&b));
        let us: Vec<usize> = std::iter::once(best).chain(members.iter().copied()).collect();
        // Card 319 v3 S4: the "Not duplicates" marks inside this group, for the v3 Keep's re-check.
        let group_thumbs: HashSet<&str> = us.iter().flat_map(|&u| units[u].thumbs.iter().map(String::as_str)).collect();
        let mut marks: Vec<(String, String)> =
            gone.iter().filter(|(a, b)| group_thumbs.contains(a.as_str()) && group_thumbs.contains(b.as_str())).cloned().collect();
        marks.sort();
        // Facts per version (today's guards), then the ONE ranking and the ONE decision.
        let mut guards = Vec::with_capacity(us.len());
        let mut facts = Vec::with_capacity(us.len());
        let mut unchecked = Vec::with_capacity(us.len());
        let mut recv = Vec::with_capacity(us.len());
        let mut stacks: Vec<Stack> = Vec::with_capacity(us.len());
        for &u in &us {
            // Review r906 L1 + M3: the column's receiver, over the files the page shows (ColSnap.files
            // order): mine, editable, and its folder writable with its sidecar readable (the
            // folder is opened only for a file that is mine and editable).
            let shown: Vec<(usize, &Row)> = units[u].rows.iter().enumerate().filter(|(_, f)| ids.contains_key(&f.path)).collect();
            // Card 368 S3c: each details file read here is kept, so the kept file's is read once.
            let mut sides: Vec<Option<super::file_facts::Detail>> = Vec::with_capacity(shown.len());
            let cans: Vec<arrive::Can> = shown
                .iter()
                .map(|(_, f)| {
                    let (own, may_edit) = (super::dups_keep::theirs(&who, &f.path).is_none(), bin.contains(&ids[&f.path]));
                    let side = (own && may_edit).then(|| sides_read.details(&store.store, &f.path, "details"));
                    let writable = side.as_ref().is_some_and(|s| s.writable);
                    sides.push(side);
                    arrive::Can { own, may_edit, writable }
                })
                .collect();
            // Card 368 S3b-B: the same files as the giver rule reads them, values from the index
            // (as `has` and `gives` are). Card 368 S8-1: of a stack, the disk entry of each file
            // that can take details (mine, I may edit it, its folder takes a write and its
            // details file reads: what binning it needs too) is read, so the rule can name the
            // identical files that go (P13). Any other file's entry stays unknown, and a file
            // whose entry is not known never goes.
            let many = shown.len() > 1;
            // Card 368 S8-2 (lead): a file whose details file holds Starbase edits never goes with
            // its stack (Keep's own rule, `dups_keep::keep_reason`): its entry stays unknown.
            let has_edits: Vec<bool> = sides.iter().map(|s| s.as_ref().is_some_and(|d| d.edited)).collect();
            let files: Vec<arrive::File> = shown
                .iter()
                .zip(&cans)
                .enumerate()
                .map(|(i, ((_, f), can))| {
                    let fid = &ids[&f.path];
                    let mut g = giver_file(f, *can, bin.contains(fid), albums.contains(fid) || stars_on.contains(&format!("f:{fid}")));
                    if many && arrive::receiver([*can]) == Some(0) && !has_edits[i] {
                        g.entry = disk_entry(&store.store, &f.path);
                    }
                    g
                })
                .collect();
            // Card 368 S8-2 (D5): the receiver is the stack's ONE file (`stack_keeper`) when it can
            // take details, the file the giver plan writes and the one Keep keeps, so "kept" and
            // "written" are never two files (was: the first file that can take details).
            let at = arrive::stack_keeper(&files).filter(|&i| arrive::receiver([files[i].can]) == Some(0));
            // Only the file that would be kept can be written: its details file, as read above
            // when it is mine and editable (someone else's kept file is read here, once).
            let typed = arrive::stack_keeper(&files).is_some_and(|i| {
                let side = sides[i].take().unwrap_or_else(|| sides_read.details(&store.store, &files[i].path, "keeper"));
                typed_flag(side.typed)
            });
            let unread = shown.iter().any(|(_, f)| blind.contains(&f.path));
            stacks.push(Stack { ids: shown.iter().map(|(_, f)| ids[&f.path].clone()).collect(), files, typed, unread });
            recv.push(match at.map(|k| shown[k]) {
                Some((row, f)) => Recv { id: Some(ids[&f.path].clone()), row: Some(row) },
                None => Recv::default(),
            });
            let r = &units[u].rows[0];
            let id = ids[&r.path].clone();
            // Only my own copies are binned: my own space (data review 7 Dec + 4).
            let theirs = super::dups_keep::theirs(&who, &r.path);
            let can_bin = bin.contains(&id) && theirs.is_none();
            let (reason, crop) = if u == best { (String::new(), 0) } else { reason_of(u, best) };
            kind_edited |= edited(&reason);
            let is_moment = moment(u);
            // Read only for a copy of mine (one sidecar read each); v3 needs it for every column.
            let held = if can_bin {
                units[u].rows.iter().filter_map(|r| sides_read.hold(&store.store, &r.path)).min_by_key(|h| *h != super::dups_keep::UNCHECKED)
            } else {
                None
            };
            let (wn, key) = if is_moment || u == best {
                (None, None)
            } else {
                let in_album = units[u].rows.iter().any(|r| ids.get(&r.path).is_some_and(|i| albums.contains(i)));
                let starred = units[u].rows.iter().any(|r| ids.get(&r.path).is_some_and(|i| stars_on.contains(&format!("f:{i}"))));
                let edits = units[u].rows.iter().any(|r| r.edits.is_some());
                (
                    why_not(can_bin, in_album, starred, held, edits, theirs.as_deref()),
                    stay_key(can_bin, in_album, starred, held, edits, theirs.is_some()),
                )
            };
            // Only a pair "saved" again may be ticked (James, 10 Dec); the best copy has no pair.
            let changed = u != best && !saved_direct(&direct, units[u].rows[0].thumb_key(), units[best].rows[0].thumb_key());
            guards.push(Guard { stay: key, moment: is_moment, changed });
            unchecked.push(held == Some(super::dups_keep::UNCHECKED));
            facts.push((id, theirs, can_bin, reason, crop, is_moment, wn));
        }
        let vs: Vec<Version> = us.iter().map(|&u| ranks[u].clone()).collect();
        let rk = bc::rank(&vs, Some(0));
        let decided = bc::decide(&rk, &vs, &guards);
        let (v3, giver) = v3_of(&V3Ctx {
            stacks: &stacks,
            now: &now_text,
            units: &units,
            us: &us,
            vs: &vs,
            rk: &rk,
            adj: &adj,
            unfinal: &unfinal,
            moment: &moment,
            unchecked: &unchecked,
            facts: &facts,
            recv: &recv,
            marks: &marks,
        });
        let (mut free, mut bin_n, mut keep_n, mut stay_n, mut files_n) = (0u64, 0usize, 0usize, 0usize, 0usize);
        let (mut copies_n, mut moments_n) = (0usize, 0usize);
        let mut lost_counts: HashMap<&str, usize> = HashMap::new();
        let mut folders: std::collections::BTreeMap<String, [u64; 5]> = Default::default();
        let mut snap_files = Vec::new();
        let mut snap_cols = Vec::new();
        let mut pics = Vec::new();
        for (k, &u) in us.iter().enumerate() {
            let r = &units[u].rows[0];
            let (id, _theirs, can_bin, reason, crop, is_moment, wn) = &facts[k];
            let (bucket, stay) = decided[k];
            let p = &rk.per[k];
            if u != best {
                if *is_moment {
                    moments_n += 1
                } else {
                    copies_n += 1
                }
                if !*is_moment {
                    *lost_counts.entry(bc::why_key(&rk, k, false)).or_default() += 1;
                }
            }
            let wn = wn.clone().or_else(|| match stay {
                _ if *is_moment => Some(MOMENT_STAYS.to_string()),
                Some("edit") => Some(EDIT_STAYS.to_string()),
                Some("close_call") => Some(CLOSE_CALL.to_string()),
                Some("changed") => Some(CHANGED_STAYS.to_string()),
                Some("reading") => Some(READING.to_string()),
                _ => None,
            });
            let ticked = bucket == Bucket::Bin;
            let mine_copies = units[u].rows[1..]
                .iter()
                .filter(|c| ids.get(&c.path).is_some_and(|i| super::dups_keep::theirs(&who, &c.path).is_none() && !i.is_empty()));
            let copies: Vec<String> = mine_copies.clone().filter_map(|c| ids.get(&c.path).cloned()).filter(|i| bin.contains(i)).collect();
            let size: u64 = r.size + mine_copies.map(|c| c.size).sum::<u64>();
            if ticked {
                free += size;
            }
            // Card 368 S8-1 (P13, James Q1): of a kept stack, each file is the ONE file it keeps,
            // an identical file of mine that goes, or a file that stays whatever happens; the
            // giver rule's own plan, so the page says exactly what it works out. A copy binned
            // by its tick, still being read or with no file of mine says nothing.
            let one = giver.plan.keeper[k].map(|i| stacks[k].ids[i].as_str());
            let going: HashSet<&str> = giver.plan.stack_bin[k].iter().map(|&i| stacks[k].ids[i].as_str()).collect();
            let in_stack = |fid: &str| match one {
                None => Value::Null,
                Some(o) if o == fid => json!("one"),
                Some(_) if going.contains(fid) => json!("goes"),
                Some(_) => json!("stays"),
            };
            // Every file of this version and its bucket (a ticked version's files I may not bin stay).
            let mut files = Vec::new();
            // Card 319 S11 (critic B2): this column's files per folder, UNCAPPED counts (design F
            // has 412-file versions; `files` stops at 200). `hard` = files that stay whatever the
            // tick (another person's, or one I may not bin); rows capped per folder.
            let mut col_folders: std::collections::BTreeMap<String, FolderAcc> = Default::default();
            for (fi, f) in units[u].rows.iter().enumerate() {
                let Some(fid) = ids.get(&f.path) else { continue };
                {
                    let shown = lib.shown.get(&f.folder).cloned().unwrap_or_default();
                    let hard = super::dups_keep::theirs(&who, &f.path).is_some() || !bin.contains(fid);
                    let e = col_folders.entry(shown).or_default();
                    e.0 += 1;
                    e.1 += f.size;
                    e.2 += u64::from(hard);
                    if e.3.len() < FOLDER_ROWS {
                        e.3.push(json!({"id": fid, "name": f.name, "size": f.size, "modified": f.mtime_ns.div_euclid(1_000_000_000), "hard": hard}));
                    }
                }
                let fb = match bucket {
                    Bucket::Bin if fi == 0 || copies.contains(fid) => Bucket::Bin,
                    Bucket::Bin => Bucket::Stay,
                    b => b,
                };
                let fstay = match (bucket, fb) {
                    (Bucket::Bin, Bucket::Stay) => Some(if super::dups_keep::theirs(&who, &f.path).is_some() { "theirs" } else { "shared" }),
                    (_, Bucket::Stay) => stay,
                    _ => None,
                };
                files_n += 1;
                match fb {
                    Bucket::Keep => keep_n += 1,
                    Bucket::Bin => bin_n += 1,
                    Bucket::Stay => stay_n += 1,
                }
                let shown = lib.shown.get(&f.folder).cloned().unwrap_or_default();
                // Whose it is, for "1 file is Ben's, so it is kept" (the page already shows this name).
                let owner = super::dups_keep::theirs(&who, &f.path).map(|t| t.strip_prefix("belongs to ").unwrap_or(&t).to_string());
                let e = folders.entry(shown.clone()).or_default();
                e[0] += 1;
                e[1] += f.size;
                e[2 + fb as usize] += 1;
                let check = p.lost.as_ref().and_then(|l| l.check).map(|c| c.id());
                snap_files.push(super::lookalike_keep::FileSnap {
                    id: fid.clone(),
                    path: f.path.clone(),
                    size: f.size,
                    mtime_ns: f.mtime_ns,
                    // r887c M3: "edited" as the index said (what this page judged on), bytes now.
                    // Card 390 S2: the bytes gathered for this build (Keep compares them with a
                    // live read: a sidecar changed since gives 409).
                    side: sides_read.print(&store.store, &f.path, f.edits.is_some()),
                    bucket: fb.id(),
                    moment: *is_moment,
                    check,
                    why: wn.clone(),
                });
                if files.len() < 200 {
                    files.push(json!({"id": fid, "name": f.name, "folder": shown, "size": f.size, "saved": bc::iso(f.mtime_ns.div_euclid(1_000_000_000)), "bucket": fb.id(), "stay": fstay, "owner": owner, "stack": in_stack(fid)}));
                }
            }
            let mut j = photo_json(r, id, *can_bin);
            // The folder only as the Drive shows it to me: never another person's own path.
            let shown = lib.shown.get(&r.folder).cloned().unwrap_or_default();
            j["folder"] = json!(shown);
            j["where"] = json!(shown);
            j["best"] = json!(u == best);
            j["ticked"] = json!(ticked);
            j["can_bin"] = json!(can_bin);
            j["why_not"] = json!(wn);
            j["reason"] = json!(if u == best { bc::reason_line(&rk) } else { label(reason, *crop) });
            j["edited"] = json!(edited(reason));
            j["copies"] = json!(copies);
            j["copies_size"] = json!(size - r.size);
            j["pixels"] = json!([r.meta.width, r.meta.height]);
            let vkind = if u == best {
                "best"
            } else if *is_moment {
                "moment"
            } else if vs[k].scan.is_some() && vs[k].scan == vs[0].scan {
                "same_picture"
            } else if matches!(reason.as_str(), "smaller" | "colours" | "turned") || reason.starts_with("cropped") {
                "changed"
            } else {
                "saved_again"
            };
            let decided_by = match (&p.lost, *is_moment) {
                (Some(bc::Lost { check: Some(c), mine, best }), false) => json!({"check": c.id(), "mine": mine, "best": best}),
                _ => Value::Null,
            };
            let why = if u == best {
                json!({"key": bc::why_key(&rk, k, false), "checks": rk.won.iter().map(|c| c.id()).collect::<Vec<_>>(), "only": rk.only.iter().map(|c| c.id()).collect::<Vec<_>>()})
            } else {
                json!({"key": bc::why_key(&rk, k, *is_moment), "args": decided_by, "better_on": p.close_call.map(|c| c.id())})
            };
            j["version"] = json!({
                "kind": vkind, "change": if vkind == "changed" { json!(reason) } else { Value::Null }, "crop_pct": crop,
                "decided_by": decided_by, "why": why, "stay": stay.map(|s| format!("stay.{s}")), "bucket": bucket.id(),
                "cells": bc::cells_json(&p.cells), "files_total": units[u].rows.iter().filter(|f| ids.contains_key(&f.path)).count(), "files": files,
            });
            // Card 319 v3 S3 (dark): the version and default Keep/Bin; S6a's page reads them.
            let o = v3.out[k];
            let hard = match o.why {
                rule::Why::Hard(h) => Some(bc::hard_id(h)),
                _ => None,
            };
            // S5b: where this copy's details move (by default), what arrives on it and from which
            // column, and what it has: with `version`/`version_best` and `mine`, the app works the
            // arrivals out again from its own ticks (`lookalike_arrive::arriving`, the same code).
            let moves_to = o.moves_to.map(|t| facts[t].0.clone());
            let arriving: Vec<(&'static str, String)> = v3.arriving[k].iter().map(|a| (a.field.id(), facts[a.from].0.clone())).collect();
            // Card 368 SH: `has` is the RECEIVER file's own (what Keep reads before it writes,
            // `keep_moves::live`), never another file of the stack; no receiver = nothing. What any
            // file of the stack has recorded is `gives`.
            let has = v3.cols[k].has;
            // Card 319 S11 (G1): the Compare table's cells and deciding check against this
            // column's OWN version best (rule 3: each version keeps its best), additive to the
            // group-best `version.cells`/`decided_by` above. A version best is `best` on every
            // cell with no deciding check; a moment never "lost" (card 320).
            // Another person's copy I can see shows its values like the rest of Photos (James 14
            // Dec: names too); who may see the copy at all is decided where `ids` is built.
            let vp = bc::verdict_against(&vs, k, o.best);
            let v3_cells = vp.cells;
            let v3_decided = match (&vp.lost, *is_moment) {
                (Some(bc::Lost { check: Some(c), mine, best }), false) if o.best != k => json!({"check": c.id(), "mine": mine, "best": best}),
                _ => Value::Null,
            };
            let mut v3_folders: Vec<(String, FolderAcc)> = col_folders.into_iter().collect();
            v3_folders.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0)));
            let v3_folders: Vec<Value> = v3_folders
                .into_iter()
                .map(|(f, (n, bytes, hard, rows))| json!({"folder": f, "files": n, "bytes": bytes, "hard": hard, "rows": rows}))
                .collect();
            // Card 319 S11 (James 14 Dec, read-only "Details for the copy you keep"): this column's
            // date, place and camera VALUES, from the index. Which file gives each is
            // `best_copy::mover` over the files Keep reads (mine, ones I may bin): the same choice
            // Keep makes. A column with none of those (another person's) shows its first visible
            // file's values for reading only; `arriving` never names such a column. Which column's
            // value the kept copy ends up with is `arriving` (the same function Keep runs).
            let shown_rows: Vec<(&String, &Row)> = units[u].rows.iter().filter_map(|r| ids.get(&r.path).map(|i| (i, r))).collect();
            let keep_reads: Vec<(&String, &Row)> =
                shown_rows.iter().copied().filter(|(i, r)| bin.contains(*i) && super::dups_keep::theirs(&who, &r.path).is_none()).collect();
            let pick = |val: &dyn Fn(&Row) -> Option<Value>| -> Value {
                let from = if keep_reads.is_empty() { &shown_rows } else { &keep_reads };
                let got = if keep_reads.is_empty() {
                    from.iter().find_map(|(_, r)| val(r))
                } else {
                    bc::mover(from.iter().map(|(i, r)| (i.as_str(), *r)), |r| val(r).is_some()).and_then(val)
                };
                got.unwrap_or(Value::Null)
            };
            let v3_details = json!({
                "date": pick(&|r: &Row| r.meta.taken.clone().map(Value::from)),
                "place": pick(&|r: &Row| r.meta.lat.zip(r.meta.lon).map(|(lat, lon)| json!({"lat": lat, "lon": lon, "name": super::albums::place_name_cached(lat, lon)}))),
                "camera": pick(&|r: &Row| {
                    let c = [r.meta.make.as_deref(), r.meta.model.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
                    (!c.is_empty()).then(|| Value::from(c))
                }),
            });
            // Card 368 S3b-B: a PREVIEW of what Keep would do with this copy under the default
            // ticks, from the shared giver rule (`arriving_all`): the one file that would be
            // written, the missing details that would arrive on it, the earlier date that would
            // replace its later one. Nothing writes from it in this slice. A giver that is
            // someone else's is named by its column and file id only (ids the answer already
            // carries), never by a folder (D3).
            let file_id = |col: usize, file: usize| stacks[col].ids[file].clone();
            let give = |g: &arrive::Give, was: Option<&str>| {
                let mut j = json!({"field": g.field.id(), "from": facts[g.from].0, "file": file_id(g.from, g.file)});
                if g.field == arrive::Field::Date {
                    j["value"] = json!(stacks[g.from].files[g.file].vals.taken);
                }
                if let Some(w) = was {
                    j["was"] = json!(w);
                }
                j
            };
            let keeper = giver.plan.keeper[k];
            let own_date = keeper.and_then(|i| stacks[k].files[i].vals.taken.as_deref());
            let v3_plan = json!({
                "keeper": keeper.map(|i| file_id(k, i)),
                "goes": giver.plan.stack_bin[k].iter().map(|&i| file_id(k, i)).collect::<Vec<_>>(),
                "added": giver.plan.added[k].iter().map(|g| give(g, None)).collect::<Vec<_>>(),
                "replaced": giver.plan.replaced[k].map(|g| give(&g, own_date)),
                "typed": stacks[k].typed,
            });
            j["v3"] = json!({
                "version": o.version, "version_best": facts[o.best].0, "default": o.bucket.as_str(),
                "default_reason": bc::reason_id(&o), "hard": hard, "plan": v3_plan, "moves_to": moves_to, "mine": v3.cols[k].mine,
                "arriving": arriving.iter().map(|(f, from)| json!({"field": f, "from": from})).collect::<Vec<_>>(),
                "has": {"date": has.date, "place": has.place, "camera": has.camera},
                "gives": {"date": v3.cols[k].details.date, "place": v3.cols[k].details.place, "camera": v3.cols[k].details.camera},
                "receiver": recv[k].id, "moment": v3.cols[k].moment,
                "cells": bc::cells_json(&v3_cells), "decided_by": v3_decided, "folders": v3_folders, "details": v3_details,
            });
            snap_cols.push(super::lookalike_keep::ColSnap {
                id: id.clone(),
                files: units[u].rows.iter().filter_map(|f| ids.get(&f.path).cloned()).collect(),
                version: o.version,
                version_best: facts[o.best].0.clone(),
                default: o.bucket.as_str(),
                reason: bc::reason_id(&o),
                hard,
                moves_to,
                arriving,
                has,
                gives: v3.cols[k].details,
                receiver: recv[k].id.clone(),
                moment: v3.cols[k].moment,
                one: one.map(str::to_string),
                goes: giver.plan.stack_bin[k].iter().map(|&i| stacks[k].ids[i].clone()).collect(),
            });
            pics.push(j);
        }
        debug_assert_eq!(keep_n + bin_n + stay_n, files_n);
        let gkey = units[best].rows[0].hash.as_deref().map(tag).unwrap_or("").to_string();
        let snap = super::lookalike_keep::GroupSnap {
            key: gkey.clone(),
            best: facts[0].0.clone(),
            versions: facts.iter().map(|f| f.0.clone()).collect(),
            files: snap_files,
            v3: snap_cols,
            marks,
            fill: giver.cols.clone(),
        };
        let stamp = super::lookalike_keep::stamp(&snap_owner, &snap);
        snaps.borrow_mut().insert(stamp.clone(), snap);
        let folders: Vec<Value> =
            folders.into_iter().map(|(f, n)| json!({"folder": f, "files": n[0], "bytes": n[1], "keep": n[2], "bin": n[3], "stay": n[4]})).collect();
        // "Not duplicates" marks the group's own links (every pair of a group of 3000 identical
        // copies would be millions).
        let mut own: Vec<(usize, usize)> = links.iter().filter(|(a, b)| inside.contains(a) && inside.contains(b)).copied().collect();
        own.sort_unstable();
        own.dedup();
        let mut pairs = Vec::new();
        for (a, b) in own {
            for ta in &units[a].thumbs {
                for tb in &units[b].thumbs {
                    pairs.push(json!([ta, tb]));
                }
            }
        }
        let kind_id = if moments_n > 0 && copies_n == 0 {
            "moment"
        } else if kind_edited {
            "edited"
        } else {
            "copies"
        };
        json!({
            "key": gkey,
            "kind": match kind_id { "moment" => MOMENT, "edited" => "Edited or cropped copies", _ => "Smaller copies" },
            "kind_id": kind_id,
            "moments": moments_n,
            "free": free, "bin_n": bin_n, "photos": pics, "pairs": pairs,
            "versions_n": us.len(), "files_n": files_n, "keep_n": keep_n, "stay_n": stay_n, "folders_n": folders.len(),
            "folders": folders, "lost_counts": lost_counts, "reading": rk.reading, "stamp": stamp,
        })
    };
    let all_shown: Vec<(usize, usize)> = shown.iter().chain(&shown_same).copied().collect();
    let all_hidden: Vec<(usize, usize)> = hidden.iter().chain(&hidden_same).copied().collect();
    let mut groups: Vec<Value> = stars_with_sets(&ranks, &shown, &shown_same).iter().map(|(b, m)| group(*b, m, &all_shown)).collect();
    laps.lap("G0");
    // Card 319 S5c (rule 10): a group kept on purpose stays hidden while every file id in it is marked.
    // Card 368 SK: by one mark of mine that holds all its files, under any key (the key follows the
    // best copy). A group whose files can't be read here is shown.
    let reviewed = super::dups_keep::Reviewed::of(&kept);
    groups.retain(|g| {
        let Some(snap) = g["stamp"].as_str().and_then(|st| snaps.borrow().get(st).cloned()) else { return true };
        let ids: Vec<&str> = snap.files.iter().map(|f| f.id.as_str()).collect();
        !reviewed.hides(&ids)
    });
    groups.sort_by(|a, b| b["free"].as_u64().cmp(&a["free"].as_u64()).then(a["key"].as_str().cmp(&b["key"].as_str())));
    laps.lap("H");
    let hidden: Vec<Value> = stars_with_sets(&ranks, &hidden, &hidden_same).iter().map(|(b, m)| group(*b, m, &all_hidden)).collect();
    laps.lap("G1");
    // Card 390 S4a: every file id of each group (a version's `files` stops at 200), for the page
    // filter that leaves out a group holding a file the person can't open now.
    let full: HashMap<String, Vec<String>> =
        snaps.borrow().iter().map(|(st, s)| (st.clone(), s.files.iter().map(|f| f.id.clone()).collect())).collect();
    super::lookalike_keep::remember(&snap_owner, snaps.take());
    let free: u64 = groups.iter().filter_map(|g| g["free"].as_u64()).sum();
    let total = groups.len();
    // "Still checking X of Y" counts only pictures I may see: nothing about anyone else's.
    let mine: HashSet<&str> = units.iter().flat_map(|u| u.thumbs.iter().map(String::as_str)).collect();
    let done = mine.iter().filter(|t| hashed.contains(**t)).count();
    let waiting = waiting.iter().filter(|(a, b)| mine.contains(a.as_str()) && mine.contains(b.as_str())).count();
    let head = json!({
        "enabled": true, "ai_tags": if ai { "on" } else { "off" },
        "checking": { "done": done, "total": mine.len(), "waiting": waiting },
        "free": free, "total": total, "hidden": hidden, "rule": bc::rule_json(),
    });
    let built = super::lookalike_cache::Built::with_ids(&head, &groups, &full);
    laps.lap("I");
    // Card 390 S1: where a build's time goes (read by hand on the live server; no names, no paths).
    eprintln!("{}", laps.line(units.len(), format!("{} {}", e_stats.line(), sides_read.line())));
    Ok(built)
}

/// The stage timings of one `build`, in order: A library read, B the index read, D grouping,
/// E the pictures' dates, F ranking, G0 the shown groups, H hiding what was kept on purpose,
/// G1 the hidden groups, I the answer's text.
struct Laps(std::time::Instant, std::time::Instant, Vec<(&'static str, u128)>);

impl Laps {
    fn new() -> Laps {
        let now = std::time::Instant::now();
        Laps(now, now, Vec::new())
    }

    fn lap(&mut self, name: &'static str) {
        self.2.push((name, self.1.elapsed().as_millis()));
        self.1 = std::time::Instant::now();
    }

    fn line(&self, units: usize, dates: String) -> String {
        let stages: Vec<String> = self.2.iter().map(|(n, ms)| format!("{n}={ms}")).collect();
        format!("lookalikes stages ms={} {} pictures={units} {dates}", self.0.elapsed().as_millis(), stages.join(" "))
    }
}
