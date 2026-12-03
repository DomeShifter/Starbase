//! Photos > Duplicates > Look-alikes (card #199 PR-b, spec steps 4 and 5): the pictures the
//! close check confirmed as the same picture (lookalike.rs), grouped around a best copy.
//!
//! - `GET /api/photos/lookalikes?folder=PATH` (or `folder_id`): the groups inside the folder and
//!   below, only pictures I may view (the same rule as `duplicates`). Groups are stars, not
//!   chains: every member was confirmed directly against the best copy. Each distinct picture
//!   (same file content) shows once, its exact copies ride along as `copies`.
//! - `POST /api/photos/lookalikes/dismiss` / `undismiss` `{"pairs": [[a, b], ...]}`: "Not
//!   duplicates" and its Undo, per person, keyed by thumbnail key (survives moves and renames).

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use axum::body::Body;
use axum::http::Response;
use rusqlite::params;
use serde_json::{Value, json};

use super::index::{Index, Row};
use super::lookalike::{self, SAME};
use super::routes::{folder_of, off, photo_json, stars_of, tag};
use super::service;
use crate::{Shared, auth, blocking, error, send_json, sharing, store};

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

/// Confirmed pairs: (a, b, reason, crop_pct).
pub fn confirmed(ix: &Index) -> rusqlite::Result<Vec<(String, String, String, i64)>> {
    let mut s = ix.conn().prepare("SELECT a, b, COALESCE(reason, ''), COALESCE(crop_pct, 0) FROM lookalike_pair WHERE verdict = ?1")?;
    s.query_map([SAME], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect()
}

/// The pairs `user` marked "Not duplicates".
pub fn dismissed(ix: &Index, user: &str) -> rusqlite::Result<HashSet<(String, String)>> {
    let mut s = ix.conn().prepare("SELECT a, b FROM lookalike_dismissed WHERE user = ?1")?;
    s.query_map([user], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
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
    let mut n = 0;
    for (a, b) in pairs {
        let (a, b) = sorted(a, b);
        n += ix.conn().execute(sql, params![user, a, b])?;
    }
    Ok(n)
}

/// Forgets "Not duplicates" marks of thumbnail keys no picture uses any more (with the
/// unused-thumbnail sweep).
pub fn sweep(ix: &Index) -> rusqlite::Result<()> {
    ix.conn().execute_batch(
        "DELETE FROM lookalike_dismissed WHERE a NOT IN (SELECT thumb FROM lookalike_hash) OR b NOT IN (SELECT thumb FROM lookalike_hash);",
    )
}

/// What the best-copy rule looks at (spec §5).
#[derive(Clone, Debug, Default)]
pub struct Rank {
    pub pixels: u64,
    pub camera: bool,
    pub place: bool,
    pub size: u64,
    pub taken: Option<String>,
    pub mtime: i64,
}

/// `Greater` when `a` is the better copy to keep: most pixels, then camera details and a taken
/// date, then a place, then the bigger file, then the oldest taken date, then the oldest file.
pub fn better(a: &Rank, b: &Rank) -> Ordering {
    a.pixels
        .cmp(&b.pixels)
        .then((a.camera && a.taken.is_some()).cmp(&(b.camera && b.taken.is_some())))
        .then(a.place.cmp(&b.place))
        .then(a.size.cmp(&b.size))
        .then_with(|| match (&a.taken, &b.taken) {
            (Some(x), Some(y)) => y.cmp(x),
            _ => Ordering::Equal,
        })
        .then(b.mtime.cmp(&a.mtime))
}

/// The line under the best copy: why it was chosen (spec §5), next to its "Best copy" badge
/// (card 204). Leads with what beat the strongest other copy, then what else it has, e.g.
/// "Biggest · has place and date".
pub fn best_reason(best: &Rank, others: &[&Rank]) -> String {
    let next = others.iter().copied().max_by(|a, b| better(a, b));
    let lead = match next {
        None => "Only copy",
        Some(n) if best.pixels > n.pixels => "Biggest",
        Some(n) if (best.camera && best.taken.is_some()) && !(n.camera && n.taken.is_some()) => "Has camera details",
        Some(n) if best.place && !n.place => "Has place",
        Some(n) if best.size > n.size => "Biggest file",
        Some(n) if best.taken != n.taken || best.mtime != n.mtime => "Oldest",
        Some(_) => "Same as the others",
    };
    let mut has = Vec::new();
    if best.place && lead != "Has place" {
        has.push("place");
    }
    if best.taken.is_some() && lead != "Has camera details" {
        has.push("date");
    }
    match has.as_slice() {
        [] => lead.to_string(),
        [one] => format!("{lead} · has {one}"),
        _ => format!("{lead} · has {}", has.join(" and ")),
    }
}

/// Star groups from confirmed edges between pictures `0..ranks.len()`: in each connected part
/// the best copy is the centre and only pictures confirmed directly against it join; the rest
/// form further groups. Returns (best, members best-first order of rank).
pub fn stars(ranks: &[Rank], edges: &[(usize, usize)]) -> Vec<(usize, Vec<usize>)> {
    let mut adj: Vec<HashSet<usize>> = vec![HashSet::new(); ranks.len()];
    for &(a, b) in edges {
        if a != b && a < ranks.len() && b < ranks.len() {
            adj[a].insert(b);
            adj[b].insert(a);
        }
    }
    let mut left: Vec<bool> = adj.iter().map(|s| !s.is_empty()).collect();
    let mut out = Vec::new();
    while let Some(start) = (0..ranks.len()).find(|&i| left[i] && adj[i].iter().any(|&j| left[j])) {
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
        let best = *part.iter().max_by(|&&x, &&y| better(&ranks[x], &ranks[y]).then(y.cmp(&x))).unwrap_or(&start);
        let mut members: Vec<usize> = adj[best].iter().copied().filter(|&j| left[j]).collect();
        members.sort_by(|&x, &y| better(&ranks[y], &ranks[x]).then(x.cmp(&y)));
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
        "colours" => "Colours changed".into(),
        "turned" => "Turned sideways".into(),
        "cropped" => format!("Cropped (about {crop_pct}% cut)"),
        _ => "Same picture".into(),
    }
}

/// True for reasons that mean someone changed the picture (the group is "Edited or cropped").
pub fn edited(reason: &str) -> bool {
    reason == "colours" || reason == "cropped"
}

/// Why a copy is not ticked for the Bin (None: ticked).
pub fn why_not(can_bin: bool, in_album: bool, starred: bool, labels: bool, edits: bool, given: bool) -> Option<&'static str> {
    if !can_bin {
        Some("You can only view this one")
    } else if in_album {
        Some("Not ticked: in an album")
    } else if starred {
        Some("Not ticked: starred")
    } else if labels {
        Some("Not ticked: has labels")
    } else if edits {
        Some("Not ticked: edited in Starbase")
    } else if given {
        Some("Not ticked: in a folder shared with you")
    } else {
        None
    }
}

/// `Some(answer)` for `/api/photos/lookalikes…`.
pub(super) async fn route(app: &Shared, m: &str, p: &[String], q: &HashMap<String, String>, me: Option<auth::User>, body: &[u8]) -> Response<Body> {
    match (m, p.len(), p.get(2).map(String::as_str)) {
        ("GET", 2, _) => lookalikes(app, q, me).await,
        ("POST", 3, Some(w @ ("dismiss" | "undismiss"))) => mark(app, me, body, w == "dismiss").await,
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
        None => error(503, super::NOT_SET_UP),
    }
}

/// What the access check hands on: folder, path -> file id, ids I may bin, ids in folders given
/// to me, ids in my albums, whether the folder was named.
type Seen = (String, HashMap<String, String>, HashSet<String>, HashSet<String>, HashSet<String>, bool);

/// One distinct picture: its rows (same content; the first stands for it) and thumbnail keys.
struct Unit {
    rows: Vec<Row>,
    thumbs: Vec<String>,
}

async fn lookalikes(app: &Shared, q: &HashMap<String, String>, me: Option<auth::User>) -> Response<Body> {
    let (q2, me2) = (q.clone(), me.clone());
    let checked = blocking(app, move |a| -> Result<Seen, Response<Body>> {
        super::give_mount_ids(&a.store);
        let acc = sharing::Access::new(&a.store, a.auth, me2.as_ref());
        let (folder, _, named) = folder_of(a, &acc, &q2)?;
        let inside = |p: &str| {
            let parent = store::parent_of(p);
            parent == folder || folder.is_empty() || parent.starts_with(&format!("{folder}/"))
        };
        let (mut ids, mut bin, mut given) = (HashMap::new(), HashSet::new(), HashSet::new());
        for (id, p) in acc.file_paths.iter().filter(|(_, p)| inside(p)) {
            ids.insert(p.clone(), id.clone());
            if acc.folder_role(&store::parent_of(p)) >= sharing::Role::Edit {
                bin.insert(id.clone());
            }
            if acc.in_given_folder(p) {
                given.insert(id.clone());
            }
        }
        let who = me2.as_ref().map(|u| u.username.clone()).unwrap_or_default();
        let albums: HashSet<String> = super::albums::load_for(a, &who).iter().flat_map(super::albums::files_of).collect();
        Ok((folder, ids, bin, given, albums, named))
    })
    .await
    .unwrap_or_else(|| Err(error(500, "server error")));
    let (folder, ids, bin, given, albums, named) = match checked {
        Ok(c) => c,
        Err(r) => return r,
    };
    let user = me.as_ref().map(|u| u.username.clone()).unwrap_or_default();
    let (a, f2) = (app.clone(), folder.clone());
    type Got = (Vec<Row>, Vec<(String, String, String, i64)>, HashSet<(String, String)>, [i64; 4], bool);
    let got: Option<Option<Got>> = off(move || {
        let svc = service(&a.store)?;
        if !svc.covers(&f2) {
            return Some(None);
        }
        svc.look_at(&f2, true);
        let rows = svc.rows(&f2, true);
        let (pairs, gone, counts, ai) = svc.with_db(|ix| {
            (
                confirmed(ix).unwrap_or_default(),
                dismissed(ix, &user).unwrap_or_default(),
                lookalike::counts(ix).unwrap_or([0; 4]),
                super::tags::on(ix),
            )
        });
        Some(Some((rows, pairs, gone, counts, ai)))
    })
    .await
    .flatten();
    let Some(got) = got else { return error(503, super::NOT_SET_UP) };
    let Some((rows, pairs, gone, counts, ai)) = got else {
        return send_json(&json!({ "folder": folder, "enabled": false, "groups": [], "hidden": [] }), 200);
    };
    let stars_on = stars_of(app, me.as_ref()).await;

    // Distinct pictures (by content hash), only those I may view inside the folder.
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
    let stem = |r: &Row| (r.folder.clone(), r.name.rsplit_once('.').map(|(s, _)| s.to_lowercase()).unwrap_or_default());
    // Confirmed edges between distinct pictures, split into shown and "Not duplicates".
    let (mut shown, mut hidden, mut why) = (Vec::new(), Vec::new(), HashMap::<(usize, usize), (String, i64)>::new());
    for (ta, tb, reason, crop) in pairs {
        let (Some(&ua), Some(&ub)) = (by_thumb.get(&ta), by_thumb.get(&tb)) else { continue };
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
    let ranks: Vec<Rank> = units
        .iter()
        .map(|u| {
            let r = &u.rows[0];
            Rank {
                pixels: r.meta.width as u64 * r.meta.height as u64,
                camera: r.meta.make.is_some() || r.meta.model.is_some(),
                place: r.meta.lat.is_some(),
                size: r.size,
                taken: r.meta.taken.clone(),
                mtime: r.mtime_ns,
            }
        })
        .collect();
    let group = |best: usize, members: &[usize]| -> Value {
        let mut free = 0u64;
        let mut bin_n = 0usize;
        let mut kind_edited = false;
        let mut pics = Vec::new();
        for &u in std::iter::once(&best).chain(members) {
            let r = &units[u].rows[0];
            let id = ids[&r.path].clone();
            let can_bin = bin.contains(&id);
            let (reason, crop) = if u == best { (String::new(), 0) } else { why.get(&(u.min(best), u.max(best))).cloned().unwrap_or_default() };
            kind_edited |= edited(&reason);
            let wn = if u == best {
                None
            } else {
                why_not(
                    can_bin,
                    units[u].rows.iter().any(|r| ids.get(&r.path).is_some_and(|i| albums.contains(i))),
                    units[u].rows.iter().any(|r| ids.get(&r.path).is_some_and(|i| stars_on.contains(&format!("f:{i}")))),
                    units[u].rows.iter().any(|r| r.labels.as_deref().is_some_and(|l| !l.trim().is_empty())),
                    units[u].rows.iter().any(|r| r.edits.is_some()),
                    given.contains(&id),
                )
            };
            let ticked = u != best && wn.is_none();
            let copies: Vec<String> = units[u].rows[1..].iter().filter_map(|c| ids.get(&c.path).cloned()).filter(|i| bin.contains(i)).collect();
            let size: u64 = units[u].rows.iter().map(|c| c.size).sum();
            if ticked {
                free += size;
                bin_n += 1 + copies.len();
            }
            let mut j = photo_json(r, &id, named && can_bin);
            j["folder"] = json!(r.folder);
            j["best"] = json!(u == best);
            j["ticked"] = json!(ticked);
            j["can_bin"] = json!(can_bin);
            j["why_not"] = json!(wn);
            j["reason"] = json!(if u == best {
                best_reason(&ranks[best], &members.iter().map(|&m| &ranks[m]).collect::<Vec<_>>())
            } else {
                label(&reason, crop)
            });
            j["edited"] = json!(edited(&reason));
            j["copies"] = json!(copies);
            j["copies_size"] = json!(size - r.size);
            j["pixels"] = json!([r.meta.width, r.meta.height]);
            pics.push(j);
        }
        let thumbs: Vec<&String> = std::iter::once(&best).chain(members).flat_map(|&u| units[u].thumbs.iter()).collect();
        let mut pairs = Vec::new();
        for (i, a) in thumbs.iter().enumerate() {
            for b in &thumbs[i + 1..] {
                pairs.push(json!([a, b]));
            }
        }
        let key = units[best].rows[0].hash.as_deref().map(tag).unwrap_or("").to_string();
        json!({
            "key": key,
            "kind": if kind_edited { "Edited or cropped copies" } else { "Smaller copies" },
            "free": free, "bin_n": bin_n, "photos": pics, "pairs": pairs,
        })
    };
    let mut groups: Vec<Value> = stars(&ranks, &shown).iter().map(|(b, m)| group(*b, m)).collect();
    groups.sort_by(|a, b| b["free"].as_u64().cmp(&a["free"].as_u64()).then(a["key"].as_str().cmp(&b["key"].as_str())));
    let hidden: Vec<Value> = stars(&ranks, &hidden).iter().map(|(b, m)| group(*b, m)).collect();
    let free: u64 = groups.iter().filter_map(|g| g["free"].as_u64()).sum();
    send_json(
        &json!({
            "folder": folder, "enabled": true, "ai_tags": if ai { "on" } else { "off" },
            "checking": { "done": counts[0], "total": counts[1], "waiting": counts[2] },
            "free": free, "groups": groups, "hidden": hidden,
        }),
        200,
    )
}
