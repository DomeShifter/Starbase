//! Duplicates > Exact copies: which copy to keep, "Keep all" and "Clear many" (card 302, part B).
//!
//! - Keep rule (James, 7 Dec): the copy with the most details (date, place, camera, the sidecar's
//!   included: the index reads it), then the oldest file, then one not in an upload inbox (a
//!   folder named "Inbox" or "... Inbox"), then folder A-Z. The best copy's reason line says why.
//! - `POST /api/photos/duplicates/keepall` / `unkeepall` `{key, ids}`: hides (or shows again) a
//!   group kept on purpose, per person, in the Look-alikes "Not duplicates" store as rows
//!   (`x:<group key>`, file id). A group stays hidden only while every copy in it is marked, so a
//!   new copy brings it back.
//! - `POST /api/photos/duplicates/keepmany` `{groups: [{keep, others}]}` (at most 100): Keep in
//!   each group (details added, others to the Bin, never deleted, the kept copy never binned).
//!   The `files` map older clients send is ignored: the guard is the server's own byte proof
//!   against the index row, which must match the disk now. `undomany` `{groups: [{keep, etag, binned}]}`
//!   puts every one back.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use axum::{body::Body, http::Response};
use rusqlite::params;
use serde_json::{Value, json};

use super::index::{Index, Row, Side};
use super::keep_merge::MAX_COPIES;
use super::service;
use crate::{App, Shared, auth, blocking, error, send_json};

/// At most this many groups in one Clear many (one page of the list).
pub const MAX_GROUPS: usize = 100;

/// What the Exact copies keep rule looks at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExactRank {
    /// In the caller's own space: my own copy always beats another person's (data review 5).
    pub mine: bool,
    pub taken: bool,
    pub place: bool,
    pub camera: bool,
    pub mtime_ns: i64,
    pub folder: String,
    pub name: String,
}

impl ExactRank {
    pub fn of(r: &Row, me: &str) -> ExactRank {
        ExactRank {
            mine: theirs(me, &r.path).is_none(),
            taken: r.meta.taken.is_some(),
            place: r.meta.lat.is_some() && r.meta.lon.is_some(),
            camera: r.meta.make.is_some() || r.meta.model.is_some(),
            mtime_ns: r.mtime_ns,
            folder: r.folder.clone(),
            name: r.name.clone(),
        }
    }
    fn details(&self) -> u8 {
        u8::from(self.taken) + u8::from(self.place) + u8::from(self.camera)
    }
}

/// A folder people upload into (a phone's "Inbox", "Camera Inbox"): its copy is the one to bin.
pub fn is_inbox(folder: &str) -> bool {
    let last = folder.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_lowercase();
    last == "inbox" || last.ends_with(" inbox")
}

/// `Less` when `a` is the better copy to keep (sorts best first).
pub fn exact_order(a: &ExactRank, b: &ExactRank) -> Ordering {
    // My own copy first: Keep never bins mine in favour of a copy I don't own (data review 5).
    b.mine
        .cmp(&a.mine)
        .then(b.details().cmp(&a.details()))
        .then(a.mtime_ns.cmp(&b.mtime_ns))
        .then(is_inbox(&a.folder).cmp(&is_inbox(&b.folder)))
        .then_with(|| a.folder.cmp(&b.folder))
        .then_with(|| a.name.cmp(&b.name))
}

/// The best copy's reason line: what it has that the next copy lacks, else why it won.
pub fn exact_reason(best: &ExactRank, next: Option<&ExactRank>) -> String {
    let Some(n) = next else { return "Only copy".into() };
    if best.mine && !n.mine {
        return "Your own copy".into();
    }
    if best.details() > n.details() {
        if best.place && !n.place {
            return "Has place".into();
        }
        if best.taken && !n.taken {
            return "Has date".into();
        }
        if best.camera && !n.camera {
            return "Has camera details".into();
        }
        return "Most details".into();
    }
    if best.mtime_ns < n.mtime_ns {
        return "Oldest file".into();
    }
    if !is_inbox(&best.folder) && is_inbox(&n.folder) {
        return "Not in an upload inbox".into();
    }
    "Same as the others".into()
}

/// Sorts a group best first for `me` (my own copies first); returns each copy's reason line
/// (best: why; others "Same file").
pub fn rank_group(v: &mut [&Row], me: &str) -> Vec<String> {
    v.sort_by(|a, b| exact_order(&ExactRank::of(a, me), &ExactRank::of(b, me)));
    let ranks: Vec<ExactRank> = v.iter().map(|r| ExactRank::of(r, me)).collect();
    (0..v.len()).map(|i| if i == 0 { exact_reason(&ranks[0], ranks.get(1)) } else { "Same file".into() }).collect()
}

/// Card 319 S9 (rule 15): where `owner`'s Exact copies answers are remembered (one list page:
/// `offset` + `hidden_offset`), apart from the Look-alikes answers so loading one list never
/// turns the other's stamps stale. `owner` is `lookalike_keep::owner` (library + person).
pub fn exact_owner(owner: &str, offset: usize, hidden_offset: usize) -> String {
    format!("{owner}\nexact\n{offset}\n{hidden_offset}")
}

/// One copy of an Exact group as [`exact_v3`] reads it (all from the server's own index).
pub(super) struct ExactCol<'r> {
    pub row: &'r Row,
    pub id: String,
    /// Mine (my own space) and I may bin it.
    pub can_bin: bool,
    pub theirs: bool,
    /// I may edit it, whoever owns it (card 368 S4a-3: what a filling Keep checks again).
    pub may_edit: bool,
    /// Starred or in an album of mine.
    pub marked: bool,
}

/// Card 319 S9 (rule 15): an Exact group as ONE version, each copy its own column (best first,
/// `cols` in [`rank_group`] order). Defaults are the shared rules 3, 4 (11 Dec: a lesser copy
/// with details the best lacks is binned and they move), 6 and 8 (`best_copy::v3_answer`, the
/// same code Look-alikes uses); a copy with a Starbase edit shows a different picture, so it is
/// its own version (rule 2) and kept. Returns each copy's `v3` part and the group's snapshot.
pub(super) fn exact_v3(
    store: &crate::store::Store,
    key: &str,
    cols: &[ExactCol],
    own: &HashMap<String, Option<bool>>,
) -> (Vec<Value>, super::lookalike_keep::GroupSnap) {
    use super::best_copy as bc;
    use super::lookalike_keep::{ColSnap, FileSnap, GroupSnap};
    use starbase_design::lookalike_arrive as arrive;
    use starbase_design::lookalike_rule as rule;
    use starbase_design::lookalike_versions::Pair;
    let of = |r: &Row| rule::Details {
        date: r.meta.taken.is_some(),
        place: r.meta.lat.is_some() && r.meta.lon.is_some(),
        camera: r.meta.make.is_some() || r.meta.model.is_some(),
    };
    let mut ins = Vec::with_capacity(cols.len());
    let mut recv = Vec::with_capacity(cols.len());
    // Card 368 S4a-3: each copy as the giver rule reads it (one file per column), its "gives
    // nothing, takes nothing" and its "date was typed", for a filling Keep (`keep_fill.rs`).
    let mut given: Vec<(arrive::File, bool, bool)> = Vec::with_capacity(cols.len());
    // Card 368 S4a-4: ONE date source for this page and Keep, as on Look-alikes: a date that
    // is only the file's saved date is no date here (`real_taken`). A copy that can't be read
    // to tell keeps the index's date and gives nothing and receives nothing (`blind`).
    let mut rows: Vec<Row> = cols.iter().map(|c| c.row.clone()).collect();
    let mut blind = vec![false; rows.len()];
    // `own`: `real_taken::saved_only_all` of the page's rows, read off the async threads.
    for (r, b) in rows.iter_mut().zip(&mut blind) {
        match super::real_taken::of(own, &r.path) {
            Some(true) => r.meta.taken = None,
            Some(false) => {}
            None => *b = true,
        }
    }
    for (k, c) in cols.iter().enumerate() {
        let r = &rows[k];
        // The receiver is the copy itself: mine, binnable (may edit) and its folder takes a write.
        // Its details file is read once, for every copy: whether it can take details, and
        // whether its date stands there (typed, never filled over; unreadable counts as typed).
        let side = super::edits::details_file(store, &r.path);
        let writable = c.can_bin && side.writable;
        // E18 / E7: a copy Photos has not read or could not decode (a broken picture), or whose
        // details file can't be read, gives nothing and receives nothing, whoever owns it.
        let unread = r.state != super::index::State::Ready || side.side.is_none() || blind[k];
        let can = arrive::Can { own: !c.theirs, may_edit: c.may_edit, writable };
        given.push((super::lookalike_route::giver_file(r, can, c.may_edit, c.marked), unread, super::lookalike_route::typed_date(&side)));
        let hard = if c.theirs {
            Some(rule::Hard::NotMine)
        } else if !c.can_bin {
            Some(rule::Hard::Shared)
        } else if r.state != super::index::State::Ready {
            Some(rule::Hard::Reading)
        } else if sidecar_hold(store, &r.path) == Some(UNCHECKED) {
            Some(rule::Hard::Unchecked)
        } else {
            None
        };
        recv.push(writable.then(|| c.id.clone()));
        ins.push(bc::V3In {
            key: r.path.clone(),
            pos: k,
            moment: false,
            alone: r.edits.is_some(),
            hard,
            details: of(r),
            mine: writable,
            has: if writable { of(r) } else { rule::Details::default() },
            moment_photo: false,
        });
    }
    // Every copy has the same bytes: the identical tier. Edges from the first copy I can act on
    // and from the first Hard copy reach every version best `versions` can pick (no N^2 list).
    let mut anchors: Vec<usize> = Vec::new();
    for hard in [false, true] {
        if let Some(k) = ins.iter().position(|c| c.hard.is_some() == hard && !c.alone) {
            anchors.push(k);
        }
    }
    let mut edges = Vec::new();
    for &a in &anchors {
        for k in (0..ins.len()).filter(|&k| k != a) {
            if !edges.iter().any(|&(x, y, _)| (x, y) == (a.min(k), a.max(k))) {
                edges.push((a.min(k), a.max(k), Pair::Identical));
            }
        }
    }
    let v3 = bc::v3_answer(&ins, &edges);
    let (mut out, mut snap_cols, mut files) = (Vec::new(), Vec::new(), Vec::new());
    for (k, c) in cols.iter().enumerate() {
        let o = v3.out[k];
        let hard = match o.why {
            rule::Why::Hard(h) => Some(bc::hard_id(h)),
            _ => None,
        };
        let moves_to = o.moves_to.map(|t| cols[t].id.clone());
        let arriving: Vec<(&'static str, String)> = v3.arriving[k].iter().map(|a| (a.field.id(), cols[a.from].id.clone())).collect();
        let (has, gives) = (v3.cols[k].has, ins[k].details);
        out.push(json!({
            "version": o.version, "version_best": cols[o.best].id, "default": o.bucket.as_str(),
            "default_reason": bc::why_id(o.why), "hard": hard, "moves_to": moves_to, "mine": ins[k].mine,
            "arriving": arriving.iter().map(|(f, from)| json!({"field": f, "from": from})).collect::<Vec<_>>(),
            "has": {"date": has.date, "place": has.place, "camera": has.camera},
            "gives": {"date": gives.date, "place": gives.place, "camera": gives.camera},
            "receiver": recv[k], "moment": false,
        }));
        snap_cols.push(ColSnap {
            id: c.id.clone(),
            files: vec![c.id.clone()],
            version: o.version,
            version_best: cols[o.best].id.clone(),
            default: o.bucket.as_str(),
            reason: bc::why_id(o.why),
            hard,
            moves_to,
            arriving,
            has,
            gives,
            receiver: recv[k].clone(),
            moment: false,
            // Each Exact copies tile is one file: no stack of its own (card 368 S8-1).
            one: None,
            goes: vec![],
        });
        let r = c.row;
        files.push(FileSnap {
            id: c.id.clone(),
            path: r.path.clone(),
            size: r.size,
            mtime_ns: r.mtime_ns,
            side: super::lookalike_keep::read_side(store, &r.path)
                .map(|d| super::lookalike_keep::side_print(r.edits.is_some(), d.as_ref().map(|d| d.bytes.as_slice()))),
            bucket: o.bucket.as_str(),
            moment: false,
            check: None,
            why: None,
        });
    }
    let mut versions: Vec<String> = Vec::new();
    for o in &v3.out {
        if !versions.contains(&cols[o.best].id) {
            versions.push(cols[o.best].id.clone());
        }
    }
    let best = cols.first().map(|c| c.id.clone()).unwrap_or_default();
    // Card 368 S4a-3: the columns a filling Keep works its plan out from and compares with the
    // disk. No moment photos here; a copy's version is the one the answer above gave it.
    let plan_cols = given.into_iter().zip(&v3.out);
    let fill = plan_cols
        .map(|((file, unread, typed), o)| arrive::ColAll {
            version: o.version,
            version_best: o.best,
            moment: false,
            unread,
            typed,
            files: vec![file],
            // Exact copies carry no "Not duplicates" marks.
            apart: Vec::new(),
        })
        .collect();
    (out, GroupSnap { key: key.to_string(), best, versions, files, v3: snap_cols, marks: Vec::new(), fill })
}

/// Which Keep-all a mark belongs to: Exact copies (`x:<group key>`) or Look-alikes (card 319
/// S5c, rule 10: `r:<group key>`). Both live in the "Not duplicates" store, one row per file id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptBy {
    Exact,
    Lookalike,
}

impl KeptBy {
    fn prefix(self) -> &'static str {
        match self {
            KeptBy::Exact => "x:",
            KeptBy::Lookalike => "r:",
        }
    }

    fn mark(self, key: &str) -> String {
        format!("{}{key}", self.prefix())
    }
}

/// The groups `user` kept on purpose: group key -> the file ids marked.
pub fn kept_all(ix: &Index, user: &str) -> rusqlite::Result<HashMap<String, HashSet<String>>> {
    kept_by(ix, user, KeptBy::Exact)
}

/// [`kept_all`] for one kind of group.
pub fn kept_by(ix: &Index, user: &str, by: KeptBy) -> rusqlite::Result<HashMap<String, HashSet<String>>> {
    let mut s = ix.conn().prepare("SELECT a, b FROM lookalike_dismissed WHERE user = ?1 AND substr(a, 1, 2) = ?2")?;
    let rows = s.query_map(params![user, by.prefix()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out: HashMap<String, HashSet<String>> = HashMap::new();
    for r in rows {
        let (a, b) = r?;
        out.entry(a[2..].to_string()).or_default().insert(b);
    }
    Ok(out)
}

/// Marks (or, `on` false, unmarks) group `key` with these file ids as kept on purpose.
pub fn keep_all(ix: &Index, user: &str, key: &str, ids: &[String], on: bool) -> rusqlite::Result<usize> {
    write_kept(ix, user, KeptBy::Exact, key, ids, on)
}

/// THE one writer of Keep-all marks (both kinds; card 332 moves them to their own file here).
/// `on`: adds a row per file id (refused with [`TOO_MANY`] past [`MAX_KEPT_ROWS`] rows of either
/// kind for this person); off: removes every row of the group. Only `user`'s rows are touched.
pub fn write_kept(ix: &Index, user: &str, by: KeptBy, key: &str, ids: &[String], on: bool) -> rusqlite::Result<usize> {
    let mark = by.mark(key);
    let tx = ix.conn().unchecked_transaction()?;
    let n = if on {
        // Card 332 S4: rows of groups no picture has now are kept (a restore brings them back), so
        // only groups there now count against the cap.
        let marked: i64 = tx.query_row(
            "SELECT COUNT(*) FROM lookalike_dismissed WHERE user = ?1 AND (a LIKE 'x:%' OR a LIKE 'r:%')
             AND substr(a, 3) IN (SELECT DISTINCT substr(hash, 1, 16) FROM photos WHERE hash IS NOT NULL)",
            [user],
            |r| r.get(0),
        )?;
        if marked as usize + ids.len() > MAX_KEPT_ROWS {
            return Err(rusqlite::Error::InvalidParameterName(TOO_MANY.into()));
        }
        let mut n = 0;
        for id in ids {
            n += tx.execute("INSERT OR IGNORE INTO lookalike_dismissed(user, a, b) VALUES (?1, ?2, ?3)", params![user, mark, id])?;
        }
        n
    } else {
        tx.execute("DELETE FROM lookalike_dismissed WHERE user = ?1 AND a = ?2", params![user, mark])?
    };
    let now: Vec<String> = tx
        .prepare("SELECT b FROM lookalike_dismissed WHERE user = ?1 AND a = ?2 ORDER BY b")?
        .query_map(params![user, mark], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let v = if now.is_empty() { serde_json::Value::Null } else { serde_json::json!(now) };
    super::decisions_ix::note_value(&tx, &format!("keepall:{user}:{mark}"), v, user)?; // s4-keepall
    tx.commit()?;
    Ok(n)
}

/// At most this many Keep-all rows (one per copy, Exact and Look-alikes together) per person.
pub const MAX_KEPT_ROWS: usize = 20_000;
pub const TOO_MANY: &str = "Too many groups are kept on purpose already. Show some again first.";

/// Hidden while every copy is marked: a new copy (a new file id) brings the group back.
pub fn is_hidden(kept: &HashMap<String, HashSet<String>>, key: &str, ids: &[&str]) -> bool {
    kept.get(key).is_some_and(|m| ids.iter().all(|id| m.contains(*id)))
}

/// Card 368 SK (Look-alikes only; Exact copies keep [`is_hidden`]): one person's reviewed marks
/// by file id, so a group is checked against the marks that hold its first file only.
pub struct Reviewed<'a>(HashMap<&'a str, Vec<&'a HashSet<String>>>);

impl<'a> Reviewed<'a> {
    /// `kept` = ONE person's Look-alikes marks ([`kept_by`], which reads only that person's rows).
    pub fn of(kept: &'a HashMap<String, HashSet<String>>) -> Self {
        let mut by_file: HashMap<&str, Vec<&HashSet<String>>> = HashMap::new();
        for mark in kept.values() {
            for id in mark {
                by_file.entry(id.as_str()).or_default().push(mark);
            }
        }
        Reviewed(by_file)
    }

    /// Hidden while ONE mark holds every file id of the group, whatever key it was written under
    /// (the key is the best copy's, and the best copy changes when a detail is filled in). A new
    /// file is in no mark, and two marks are never added together (two reviewed groups that merge
    /// show again). A group with no file ids is never hidden.
    pub fn hides(&self, ids: &[&str]) -> bool {
        let Some(first) = ids.first() else { return false };
        self.0.get(first).is_some_and(|marks| marks.iter().any(|m| ids.iter().all(|id| m.contains(*id))))
    }
}

pub(super) async fn route(app: &Shared, m: &str, what: &str, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    if m != "POST" {
        return error(405, "use POST");
    }
    if app.auth && me.is_none() {
        return error(401, "sign in first");
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    match what {
        "keepall" | "unkeepall" => {
            let on = what == "keepall";
            let Some(key) = v["key"].as_str().map(str::to_string).filter(|k| !k.is_empty() && k.len() <= 64) else {
                return error(400, "Say which group.");
            };
            let ids: Vec<String> = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).take(1000).collect();
            if on && ids.len() < 2 {
                return error(400, "Say which copies.");
            }
            let who = me.map(|u| u.username).unwrap_or_default();
            let a = app.clone();
            match super::routes::off(move || service(&a.store).map(|svc| svc.with_db(|ix| keep_all(ix, &who, &key, &ids, on)))).await.flatten() {
                Some(Ok(n)) => send_json(&json!({ "changed": n }), 200),
                Some(Err(rusqlite::Error::InvalidParameterName(m))) if m == TOO_MANY => error(409, TOO_MANY),
                Some(Err(_)) => error(500, "server error"),
                None => error(503, super::not_set_up()),
            }
        }
        "keepmany" | "undomany" => {
            let undo = what == "undomany";
            let groups: Vec<Value> = v["groups"].as_array().cloned().unwrap_or_default();
            if groups.is_empty() || groups.len() > MAX_GROUPS {
                return error(400, &format!("Send 1 to {MAX_GROUPS} groups."));
            }
            let done = blocking(app, move |a| many(a, me.as_ref(), &groups, undo)).await;
            let Some((reply, saved)) = done else { return error(500, "server error") };
            let app2 = app.clone();
            let _ = crate::lockstat::spawn_blocking(move || {
                if let Some(s) = service(&app2.store) {
                    for (path, side) in saved {
                        if s.covers(&path) {
                            let _ = s.edits_saved(&path, &side);
                        }
                    }
                }
            })
            .await;
            send_json(&reply, 200)
        }
        _ => error(404, "not found"),
    }
}

/// The message of a refused Keep/Undo (its reply body's "error").
fn refusal(r: Response<Body>) -> String {
    let status = r.status();
    body_error(r).unwrap_or_else(|| format!("It couldn't be done ({status})."))
}

fn body_error(r: Response<Body>) -> Option<String> {
    // Error replies are small JSON bodies built in memory; this runs on a blocking thread.
    let bytes = tokio::runtime::Handle::current().block_on(axum::body::to_bytes(r.into_body(), 64 * 1024)).ok()?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    v["error"].as_str().map(str::to_string)
}

/// What Keep must leave out of the Bin until card 267 carries stars and albums to the kept copy
/// (lead decision 7 Dec, safe default): starred copies and copies in one of my albums.
/// Also: only my own copies are binned (data review 7 Dec): a copy in my own space (a server folder
/// given to me that sits there included). Another person's copy (a folder they shared with me as
/// Can edit, for the server owner any other account's files, and a server folder in another
/// account's space even when it is given to me too: data review 4, its Bin, stars and albums are
/// that account's) is left, whatever my rights to it.
pub(super) struct Protect {
    albums: HashSet<String>,
    stars: HashSet<String>,
    me: String,
}

impl Protect {
    pub(super) fn load(a: &App, me: Option<&auth::User>) -> Protect {
        let who = me.map(|u| u.username.clone()).unwrap_or_default();
        let albums = super::albums::load_for(a, album_key(me)).iter().flat_map(super::albums::files_of).collect();
        let stars = me.map(|u| crate::spaces::starred(&a.store, u).into_iter().collect()).unwrap_or_default();
        Protect { albums, stars, me: who }
    }
    /// [`Self::load`] with the tri-state readers (card 177; review r885 M1): a star list or albums
    /// file that can't be read is Err, never "no stars / no albums", so the caller refuses.
    pub(super) fn try_load(a: &App, me: Option<&auth::User>) -> std::io::Result<Protect> {
        let who = me.map(|u| u.username.clone()).unwrap_or_default();
        let albums = super::albums::try_load_for(a, album_key(me))?.iter().flat_map(super::albums::files_of).collect();
        let stars = match me {
            Some(u) => crate::spaces::try_starred(&a.store, u)?.into_iter().collect(),
            None => HashSet::new(),
        };
        Ok(Protect { albums, stars, me: who })
    }
    /// Why the copy at `path` stays because it isn't mine (None: it is mine to bin).
    pub(super) fn not_mine(&self, path: &str) -> Option<String> {
        theirs(&self.me, path)
    }
    /// Why copy `id` stays (None: it may be binned).
    pub(super) fn why(&self, id: &str) -> Option<&'static str> {
        if self.albums.contains(id) {
            Some(IN_ALBUM)
        } else if self.stars.contains(&format!("f:{id}")) {
            Some(STARRED)
        } else {
            None
        }
    }
}

/// Whose albums file to read: the albums writer's own key ("local" with sign-in off; S4 round-2
/// review: reading "" missed every album).
pub(super) fn album_key(me: Option<&auth::User>) -> &str {
    me.map_or("local", |u| u.username.as_str())
}

/// "belongs to <name>" when `path` is not in `me`'s own space (None: mine). The one ownership
/// rule for Keep, Clear many, Undo and the Duplicates / Look-alikes lists (data review 4: a server
/// folder in another account's space is that account's, even when it is given to me too).
pub fn theirs(me: &str, path: &str) -> Option<String> {
    let space = crate::store::space_of(path);
    // No accounts (sign-in off): one person, every file is theirs.
    if me.is_empty() || space == me { None } else { Some(format!("belongs to {space}")) }
}

pub const IN_ALBUM: &str = "in an album";
pub const EDITED: &str = "edited in Starbase";
pub const RATED: &str = "has a rating";
/// A sidecar (or its folder) that could not be read: the copy stays, and says so plainly (card 302
/// review 7, N1: it was reported as "edited in Starbase" / "has a rating").
pub const UNCHECKED: &str = "couldn't check its edits, so it's kept";
pub const SECOND_NAME: &str = "the kept file under a second name";
pub const STARRED: &str = "starred";

/// "2 copies left: starred or in an album" for the copies a Keep left (`skipped`: `{id, why}`).
pub fn left_say(skipped: &[Value]) -> String {
    if skipped.is_empty() {
        return String::new();
    }
    let mut whys: Vec<&str> = Vec::new();
    for w in skipped.iter().filter_map(|s| s["why"].as_str()) {
        if !whys.contains(&w) {
            whys.push(w);
        }
    }
    let protected = whys.iter().all(|w| *w == IN_ALBUM || *w == STARRED);
    let why = if protected && whys.len() > 1 { format!("{STARRED} or {IN_ALBUM}") } else { whys.join("; ") };
    let n = skipped.len();
    format!("{n} {} left: {why}", if n == 1 { "copy" } else { "copies" })
}

/// A copy as the server itself proves it for Clear many: its content hash from an index row that is
/// up to date (size and modified time in ns match the file on disk now) and the file's dev+inode.
/// Nothing the client sent is trusted for this.
struct Proven {
    hash: String,
    file: (u64, u64),
    path: String,
    /// Why it stays whatever the bytes say: Starbase edits or a rating in its sidecar (L2).
    keep_for: Option<&'static str>,
}

fn mtime_ns(m: &std::fs::Metadata) -> i64 {
    use std::os::unix::fs::MetadataExt;
    m.mtime().saturating_mul(1_000_000_000).saturating_add(m.mtime_nsec())
}

/// A sidecar holding Starbase edits ("edited in Starbase") or a rating other than 0 ("has a
/// rating"). A sidecar that can't be read counts as edited (the safe side).
pub(super) fn edited_or_rated(side: &[u8]) -> Option<&'static str> {
    match super::sidecar::read(side) {
        Ok(p) if p.edits.is_identity() => {}
        Ok(_) => return Some(EDITED),
        Err(_) => return Some(UNCHECKED),
    }
    rated(side).then_some(RATED)
}

/// Why a copy must stay, from the sidecar found by `look`: a sidecar that could not be read (over
/// the size cap, no permission, NAS error, not a plain file) counts as edited, never as "none"
/// (data review 6, B1). The one place every keep route asks.
pub(super) fn keep_reason(l: &super::edits::Look) -> Option<&'static str> {
    match &l.disk {
        Err(_) => Some(UNCHECKED),
        Ok(_) => l.bytes().and_then(edited_or_rated),
    }
}

/// Why the picture at `path` stays because of its sidecar, for the lists' ticks: [`RATED`] for a
/// rating other than 0, [`UNCHECKED`] when the folder or the sidecar can't be read (the safe side).
pub(super) fn sidecar_hold(store: &crate::store::Store, path: &str) -> Option<&'static str> {
    let (folder, name) = super::index::split(path);
    let Some(dir) = super::sidecar::Folder::open(store, folder) else { return Some(UNCHECKED) };
    match dir.read(&super::sidecar::name_for(name)) {
        Ok(Some(d)) => rated(&d.bytes).then_some(RATED),
        Ok(None) => None,
        Err(_) => Some(UNCHECKED),
    }
}

/// `xmp:Rating` (attribute or element, any prefix) set to something other than 0.
pub(super) fn rated(side: &[u8]) -> bool {
    const XMP: &str = "http://ns.adobe.com/xap/1.0/";
    let text = String::from_utf8_lossy(side);
    let text = text.trim_start_matches('\u{feff}');
    if !text.contains("Rating") {
        return false;
    }
    let Ok(doc) = super::sidecar::parse_untrusted(text) else { return true };
    let set = |v: &str| !matches!(v.trim(), "" | "0");
    doc.descendants().filter(roxmltree::Node::is_element).any(|n| {
        n.attributes().any(|a| a.namespace() == Some(XMP) && a.name() == "Rating" && set(a.value()))
            || (n.tag_name().namespace() == Some(XMP) && n.tag_name().name() == "Rating" && set(n.text().unwrap_or_default()))
    })
}

/// True when every other copy's index row has the kept copy's content hash: an Exact group, so
/// the route gives it the server's byte proof whatever the client's `exact` flag says (L1).
pub(super) fn exact_group(a: &App, me: Option<&auth::User>, keep: &str, v: &Value) -> bool {
    let Some(svc) = service(&a.store) else { return false };
    let hash = |id: &str| {
        let path = super::edits::look(a, me, id).ok()?.path;
        svc.with_db(|ix| ix.get(&path).ok().flatten()).and_then(|r| r.hash)
    };
    let Some(kept) = hash(keep) else { return false };
    let others: Vec<&str> =
        v["others"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|id| *id != keep).take(MAX_COPIES).collect();
    !others.is_empty() && others.iter().all(|id| hash(id).as_ref() == Some(&kept))
}

fn prove(a: &App, me: Option<&auth::User>, id: &str) -> Result<Proven, String> {
    use std::os::unix::fs::MetadataExt;
    let l = super::edits::look(a, me, id).map_err(refusal)?;
    let md = l.file.as_ref().and_then(|f| f.metadata().ok()).filter(|m| m.is_file()).ok_or_else(|| "it can't be read any more".to_string())?;
    let path = l.path.clone();
    let row =
        service(&a.store).and_then(|svc| svc.with_db(|ix| ix.get(&path).ok().flatten())).ok_or_else(|| "Photos hasn't read it yet".to_string())?;
    match row.hash {
        Some(hash) if row.size == md.len() && row.mtime_ns == mtime_ns(&md) => {
            Ok(Proven { hash, file: (md.dev(), md.ino()), path, keep_for: keep_reason(&l) })
        }
        _ => Err("it changed since Photos last read it".into()),
    }
}

/// Card 368 S8-2 (P13, D5): `other` may go beside the kept `one` only when both are proven now
/// (`prove`: an index row up to date with the disk) with the same content hash, and `other` is
/// not `one` under a second name (another disk entry). Err (why) for anything else, a read that
/// fails included: never "the same".
pub(super) fn prove_identical(a: &App, me: Option<&auth::User>, one: &str, other: &str) -> Result<(), String> {
    let (k, f) = (prove(a, me, one)?, prove(a, me, other)?);
    if k.hash != f.hash {
        return Err("not the same file as the kept copy".into());
    }
    if k.file == f.file {
        return Err(SECOND_NAME.into());
    }
    Ok(())
}

/// Card 319 S9: the byte proof on a v3 Exact copies Keep (as Clear many's). The kept side is the
/// first copy of mine that stays, proven now (an index row up to date with the disk) with the
/// group's own content hash; each copy to bin goes only when it is proven with that same hash,
/// else it stays (`skipped`). No kept copy proven: 409, nothing binned.
pub(super) fn prove_exact(
    a: &App,
    me: Option<&auth::User>,
    g: &super::lookalike_keep::GroupSnap,
    bin: &mut Vec<super::lookalike_keep::FileSnap>,
    skipped: &mut Vec<Value>,
) -> Result<(), Response<Body>> {
    let who = me.map(|u| u.username.clone()).unwrap_or_default();
    let gone: HashSet<String> = bin.iter().map(|f| f.id.clone()).collect();
    let (mut kept, mut why) = (None, "none of your copies stays".to_string());
    for f in g.files.iter().filter(|f| !gone.contains(&f.id) && theirs(&who, &f.path).is_none()) {
        match prove(a, me, &f.id) {
            Ok(p) if super::routes::tag(&p.hash) == g.key => {
                kept = Some(p);
                break;
            }
            Ok(_) => why = "it is not the same file any more".into(),
            Err(w) => why = w,
        }
    }
    let Some(kept) = kept else {
        return Err(send_json(&refused_group(format!("The copy to keep was left as it was: {why}. Nothing was binned."), skipped), 409));
    };
    bin.retain(|f| {
        let why = match prove(a, me, &f.id) {
            Ok(p) if p.hash == kept.hash => return true,
            Ok(_) => "not the same file as the kept copy".to_string(),
            Err(w) => w,
        };
        skipped.push(json!({"id": f.id, "why": why}));
        false
    });
    Ok(())
}

/// Clear many, one group: the kept copy must be proven; each other copy is binned only when it is
/// proven byte-identical to it (same hash), is not the kept file under a second name (same
/// dev+inode), is mine (not another person's) and is not starred or in an album. Copies that fail are left and reported.
/// Single Keep on an Exact group (`exact: true`): the same proof as Clear many, one group.
pub(super) fn keep_exact(a: &App, me: Option<&auth::User>, keep: &str, v: &Value) -> super::keep_merge::Done {
    // A refusal carries `skipped` and `left_say` like keep_with's own 409, so the client can say what stayed.
    keep_one(a, me, keep, v, &Protect::load(a, me)).map(|(r, s)| (r, s.into_iter().next())).map_err(|e| send_json(&e, 409))
}

/// A refused group: `{error, skipped, left_say}`.
fn refused_group(error: String, skipped: &[Value]) -> Value {
    json!({"error": error, "skipped": skipped, "left_say": left_say(skipped)})
}

fn keep_one(a: &App, me: Option<&auth::User>, keep: &str, g: &Value, protect: &Protect) -> Result<(Value, Saved), Value> {
    let kept = prove(a, me, keep).map_err(|why| refused_group(format!("The copy to keep was left as it was: {why}."), &[]))?;
    let (mut bin, mut skipped) = (Vec::new(), Vec::new());
    for id in g["others"].as_array().into_iter().flatten().filter_map(Value::as_str).take(MAX_COPIES) {
        if id == keep || bin.contains(&id) {
            continue;
        }
        let why = match prove(a, me, id) {
            Err(why) => Some(why),
            Ok(p) if protect.not_mine(&p.path).is_some() => protect.not_mine(&p.path),
            Ok(p) if p.hash != kept.hash => Some("not the same file as the kept copy".into()),
            Ok(p) if p.file == kept.file => Some(SECOND_NAME.into()),
            // Like Look-alikes: a copy edited in Starbase or rated stays (its sidecar would go to the Bin with it).
            Ok(p) if p.keep_for.is_some() => p.keep_for.map(str::to_string),
            Ok(_) => protect.why(id).map(str::to_string),
        };
        match why {
            Some(why) => skipped.push(json!({"id": id, "why": why})),
            None => bin.push(id),
        }
    }
    if bin.is_empty() {
        let say = left_say(&skipped);
        let why = if say.is_empty() { "Nothing to bin in this group.".into() } else { format!("Nothing was binned: {say}.") };
        return Err(refused_group(why, &skipped));
    }
    let mut v = g.clone();
    v["others"] = json!(bin);
    let (mut reply, saved) = super::keep_merge::keep_with(a, me, keep, &v, protect).map_err(|r| refused_group(refusal(r), &skipped))?;
    if let Some(more) = reply["skipped"].as_array().cloned() {
        skipped.extend(more);
    }
    reply["left_say"] = json!(left_say(&skipped));
    reply["skipped"] = json!(skipped);
    Ok((reply, saved.into_iter().collect()))
}

type Saved = Vec<(String, Side)>;

fn many(a: &App, me: Option<&auth::User>, groups: &[Value], undo: bool) -> (Value, Saved) {
    let (mut done, mut refused, mut saved) = (Vec::new(), Vec::new(), Vec::new());
    let protect = Protect::load(a, me);
    for g in groups {
        // Card 319 S9 (rule 15): a v3 group (`exact{key, stamp}` + `bin` + `chosen`; Undo by
        // `keep_id`) gets the same Keep as one group, rule 7 per group; a refused group bins
        // nothing and the others still go.
        if !undo && g["bin"].is_array() && g["exact"].is_object() {
            match super::keep_merge::keep_v3(a, me, g) {
                Ok(reply) => done.push(json!({"key": g["exact"]["key"], "reply": reply})),
                Err(r) => {
                    let status = r.status().as_u16();
                    refused.push(json!({"key": g["exact"]["key"], "status": status, "error": refusal(r)}));
                }
            }
            continue;
        }
        let Some(keep) = g["keep"].as_str() else {
            // Card 319 S9: Undo of a v3 group (no `keep`): its `binned` and the Keep's `keep_id`
            // (None when nothing moved), as the single Undo takes them.
            if undo && g["binned"].is_array() {
                match super::keep_merge::undo_v3(a, me, g) {
                    Ok(reply) => done.push(json!({"keep_id": g["keep_id"], "reply": reply})),
                    Err(r) => refused.push(json!({"keep_id": g["keep_id"], "error": refusal(r)})),
                }
                continue;
            }
            refused.push(json!({"keep": null, "error": "Say which copy to keep."}));
            continue;
        };
        let result = if undo {
            super::keep_merge::undo_with(a, me, keep, g, &protect).map(|(r, s)| (r, s.into_iter().collect()))
        } else {
            match keep_one(a, me, keep, g, &protect) {
                Ok(d) => Ok(d),
                Err(mut why) => {
                    why["keep"] = json!(keep);
                    refused.push(why);
                    continue;
                }
            }
        };
        match result {
            Ok((reply, s)) => {
                saved.extend(s);
                done.push(json!({"keep": keep, "reply": reply}));
            }
            Err(r) => refused.push(json!({"keep": keep, "error": refusal(r)})),
        }
    }
    (json!({"done": done, "refused": refused}), saved)
}
