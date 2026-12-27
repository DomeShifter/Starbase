//! One person's page, in pages (card 240): their faces least sure first (or by picture date),
//! their pictures, the face they chose as the person's picture, and fixing many faces at once
//! (a face taken out of a person can go straight to another person, or a new one by name).
//!
//! - `GET people/ID/faces?from=&limit=&sort=sure|new|old` → `{"total", "from", "sort", "faces"}`;
//!   each face as the old answer shows it plus `"sure"` (0..100, higher = surer it is this
//!   person). `sure` (the default) is least sure first, ties by face id. `check=1` keeps only the
//!   faces under [`SURE_LINE`] (the "N to check" ones; `total` is then that count).
//!   `copies=1` (card 654; also on `GET people/ID`): each photo once. A face is then a tile
//!   (people_copies.rs); one that stands for more than one file has `"copies": [{"face", "id", "v",
//!   "box", "files": [file ids]}]`, the shown one first. `sure` is that of its least sure face, and
//!   every total counts tiles. Without it the answer is as before.
//! - `GET people/ID/photos?from=&limit=&sort=new|old` → `{"total", "from", "sort", "photos"}`.
//! - `POST people/ID/cover {"face"}`: the face that shows as this person (per account).
//! - Every page (and `GET people/ID`) carries `"version"`: it changes when the person's faces
//!   change. Paging in "sure" order is only stable while it stays the same: when a page comes
//!   back with another version, start again from 0.
//! - `POST people/ID/remove {"faces", "move_to_person"|"move_to_name"}` (at most 500 a call):
//!   `{"changed", "moved_to"}`. Chunk 1 may give the name, later chunks the returned
//!   `moved_to` id (the same name also works: it means this account's person with exactly
//!   that name). Sent again, it moves nothing and still says where the faces are.
//! - `POST people/ID/ignore|notface`: with no `faces`, the whole person in one call (one hidden
//!   group); with `faces`, at most 500, faces no longer there skipped (safe to send again).
//!
//! The person's own answer (`GET people/ID`) also carries `faces_total`, `photos_total`,
//! `to_check` (faces under [`SURE_LINE`]), `sure_line` and `cover`; `?lists=0` leaves out its
//! old full `faces`/`photos` lists (the app pages them with the calls above).

use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::params;
use serde_json::{Value, json};

use super::decisions_ix;
use super::faces::{self, Face, Who};
use super::people::{Answer, Entries, Vis, face_json, user};
use super::people_copies::{self, Tile};
use super::people_record::{self, Action, Recorded};
use super::routes::photo_json;
use crate::{App, auth, error};

/// Most faces or pictures one page call answers.
pub const PAGE_MAX: usize = 200;
/// "How sure" at or above this: the face is surely this person. Below it, the app asks the
/// owner to check it ("N to check").
pub const SURE_LINE: u8 = 60;

/// What the cached "how sure" values were worked out from: (faces, sum of ids, hash of the sorted ids).
/// Power sums alone collide ({1,5,6} and {2,3,7}), so the last part hashes the exact set.
pub(super) type SureKey = (i64, i64, i64);
/// Per (model, person or group, the faces it was worked out from): each face's value.
pub(super) type SureCache = HashMap<(String, Who, SureKey), Arc<HashMap<i64, u8>>>;
/// Most entries kept in the cache (one per person and set of faces an account sees).
const SURE_CACHE_MAX: usize = 512;

/// The faces `mine` stand for: changes when one joins or leaves.
fn fingerprint(mine: &[Face]) -> SureKey {
    use std::hash::{Hash, Hasher};
    let mut ids: Vec<i64> = mine.iter().map(|f| f.id).collect();
    ids.sort_unstable();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ids.hash(&mut h);
    (ids.len() as i64, ids.iter().fold(0i64, |a, i| a.wrapping_add(*i)), h.finish() as i64)
}

/// The page `version`: changes whenever the person's faces I may see change, so the app starts
/// its pages again (paging in "how sure" order is only stable while it stays the same).
pub(super) fn version(mine: &[Face]) -> String {
    let (n, a, b) = fingerprint(mine);
    format!("{n}.{a:x}.{b:x}")
}

/// How sure each face is: its cosine similarity to the person's centre (the mean of their
/// faces' unit embeddings), placed so that the model's "sure" join line (`auto`, the line under
/// which "Same person?" asks first) is [`SURE_LINE`], and every 0.05 of similarity is 10 points.
pub fn sure_values(embs: &[(i64, Vec<f32>)], auto: f32) -> HashMap<i64, u8> {
    let dim = embs.first().map_or(0, |e| e.1.len());
    let mut centre = vec![0.0f32; dim];
    for (_, e) in embs.iter().filter(|e| e.1.len() == dim) {
        let norm = e.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        centre.iter_mut().zip(e).for_each(|(a, b)| *a += b / norm);
    }
    embs.iter()
        .map(|(id, e)| {
            let sim = if e.len() == dim { faces::similarity(e, &centre) } else { 0.0 };
            let v = (f32::from(SURE_LINE) + (sim - auto) * 200.0).round().clamp(0.0, 100.0);
            (*id, v as u8)
        })
        .collect()
}

/// The page version and "how sure" value of each face of `who` I may see (`mine`; a loose face
/// is sure of itself). The centre is worked out from `mine` only, so no one else's private
/// pictures move it. Cached until those faces change.
pub(super) fn sure_of(s: &super::Photos, model: &str, who: Who, mine: &[Face]) -> rusqlite::Result<(String, Arc<HashMap<i64, u8>>)> {
    let ver = version(mine);
    let (col, key) = match who {
        Who::Person(p) => ("person", p),
        Who::Group(g) => ("grp", g),
        Who::Loose(f) => return Ok((ver, Arc::new(HashMap::from([(f, 100)])))),
    };
    let slot = (model.to_string(), who, fingerprint(mine));
    let cached = s.sure.lock().unwrap_or_else(|e| e.into_inner()).get(&slot).cloned();
    if let Some(v) = cached {
        return with_confirmed(s, ver, v, mine);
    }
    let ids: std::collections::HashSet<i64> = mine.iter().map(|f| f.id).collect();
    let shown = faces::SHOWN;
    let embs: Vec<(i64, Vec<f32>)> = s.with_db(|ix| {
        let mut st = ix.conn().prepare(&format!("SELECT id, emb FROM faces WHERE {col} = ?1 AND model = ?2 AND {shown}"))?;
        st.query_map(params![key, model], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)))?
            .filter(|r| r.as_ref().map_or(true, |(id, _)| ids.contains(id)))
            .map(|r| r.map(|(id, b)| (id, faces::blob_to_emb(&b))))
            .collect::<rusqlite::Result<Vec<_>>>()
    })?;
    let v = Arc::new(sure_values(&embs, faces::thresholds(model).auto));
    let mut cache = s.sure.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= SURE_CACHE_MAX {
        cache.clear();
    }
    cache.insert(slot, v.clone());
    drop(cache);
    with_confirmed(s, ver, v, mine)
}

/// Card 255: faces someone confirmed are sure (100), whatever the numbers say; the version changes
/// with them so the app asks its pages again.
fn with_confirmed(s: &super::Photos, ver: String, v: Arc<HashMap<i64, u8>>, mine: &[Face]) -> rusqlite::Result<(String, Arc<HashMap<i64, u8>>)> {
    let ids: std::collections::HashSet<i64> = mine.iter().map(|f| f.id).collect();
    let done = s.with_db(|ix| faces::confirmed(ix, &ids))?;
    if done.is_empty() {
        return Ok((ver, v));
    }
    let mut m = (*v).clone();
    for id in &done {
        m.insert(*id, 100);
    }
    let sum: i64 = done.iter().sum();
    Ok((format!("{ver}c{}-{sum}", done.len()), Arc::new(m)))
}

/// `from` and `limit` of a page call (`limit` 1..=[`PAGE_MAX`], default the most).
fn window(q: &HashMap<String, String>) -> Result<(usize, usize), axum::http::Response<axum::body::Body>> {
    let num = |k: &str, d: usize| q.get(k).map_or(Ok(d), |v| v.parse::<usize>().map_err(|_| error(400, "from and limit are whole numbers.")));
    Ok((num("from", 0)?, num("limit", PAGE_MAX)?.clamp(1, PAGE_MAX)))
}

/// The pictures `mine` are in that I may see, newest first: (file id, row, may I see places).
pub(super) fn pictures(s: &super::Photos, mine: &[Face], vis: &Vis) -> Vec<(String, super::index::Row, bool)> {
    let mut seen_ids = std::collections::BTreeSet::new();
    let mut rows = Vec::new();
    for f in mine {
        for (fid, path, gps) in vis.get(&f.thumb).into_iter().flatten() {
            if seen_ids.insert(fid.clone())
                && let Some(r) = s.row(path)
            {
                rows.push((fid.clone(), r, *gps));
            }
        }
    }
    // Newest first, ties by file id, so pages never shift between calls.
    rows.sort_by(|a, b| b.1.meta.taken.cmp(&a.1.meta.taken).then_with(|| a.0.cmp(&b.0)));
    rows
}

/// `rows` as the app lists them, each saying whether I starred it (card 607).
pub(super) fn listed(a: &App, me: &Option<auth::User>, rows: &[(String, super::index::Row, bool)]) -> Vec<Value> {
    let stars = me.as_ref().map(|u| crate::spaces::starred(&a.store, u).into_iter().collect()).unwrap_or_default();
    let mut photos: Vec<Value> = rows.iter().map(|(id, r, g)| photo_json(r, id, *g)).collect();
    super::routes::mark_stars(&mut photos, &stars);
    photos
}

/// The faces `mine` as the page shows them, and its version: with `once`, each photo once (card 654).
/// The person's numbers and the pages both come from here, so they can't differ.
pub(super) fn tiles_of(
    s: &super::Photos,
    model: &str,
    me: &Option<auth::User>,
    who: Who,
    mine: &[Face],
    version: String,
    once: bool,
) -> Result<(Vec<Tile>, String), axum::http::Response<axum::body::Body>> {
    if !once {
        return Ok((people_copies::apart(mine), version));
    }
    let cover = if let Who::Person(p) = who { chosen_cover(s, p, user(me)) } else { None };
    let tiles = s.with_db(|ix| people_copies::tiles(ix, model, user(me), mine, cover)).map_err(|_| error(500, "couldn't read the faces"))?;
    let version = format!("{version}{}", people_copies::version(mine, &tiles));
    Ok((tiles, version))
}

/// How sure a tile is: as sure as its least sure face, so a doubt about one copy is never hidden.
pub(super) fn sure_of_tile(t: &Tile, mine: &[Face], sure: &HashMap<i64, u8>) -> u8 {
    t.faces.iter().map(|&i| sure.get(&mine[i].id).copied().unwrap_or(100)).min().unwrap_or(100)
}

/// The faces behind a tile and the files I may see them in; None when that is one file.
fn copies_json(t: &Tile, mine: &[Face], vis: &Vis) -> Option<Value> {
    let files = |f: &Face| -> Vec<String> { vis.get(&f.thumb).into_iter().flatten().map(|v| v.0.clone()).collect() };
    let all: Vec<Value> = t
        .faces
        .iter()
        .filter_map(|&i| {
            let mut v = face_json(&mine[i], vis)?;
            v["files"] = json!(files(&mine[i]));
            Some(v)
        })
        .collect();
    (all.iter().map(|v| v["files"].as_array().map_or(0, Vec::len)).sum::<usize>() > 1).then(|| json!(all))
}

/// `GET people/ID/faces`: one page of the faces.
pub(super) fn faces_page(a: &App, me: Option<auth::User>, id: &str, q: &HashMap<String, String>) -> Answer {
    let s = super::people::svc(a)?;
    let who = super::people::who_of(id)?;
    let (from, limit) = window(q)?;
    let sort = q.get("sort").map_or("sure", String::as_str);
    let (mine, vis) = super::people::faces_of(a, &s, &me, who)?;
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let (version, sure) = sure_of(&s, &model, who, &mine).map_err(|_| error(500, "couldn't read the faces"))?;
    let once = q.get("copies").is_some_and(|v| v == "1");
    let (tiles, version) = tiles_of(&s, &model, &me, who, &mine, version, once)?;
    // Each tile with how sure it is and the face it shows.
    let mut list: Vec<(u8, &Face, &Tile)> = tiles.iter().map(|t| (sure_of_tile(t, &mine, &sure), &mine[t.shown], t)).collect();
    // `check=1` (card 255): only the faces under the sure line, the ones "N to check" counts.
    if q.get("check").is_some_and(|v| v == "1") {
        list.retain(|t| t.0 < SURE_LINE);
    }
    match sort {
        "sure" => list.sort_by_key(|t| (t.0, t.1.id)),
        "new" | "old" => {
            // By the date of the picture the face is in (the newest I may see), ties by face id.
            let mut taken: HashMap<&str, String> = HashMap::new();
            for (_, f, _) in &list {
                if !taken.contains_key(f.thumb.as_str()) {
                    let t = vis.get(&f.thumb).into_iter().flatten().filter_map(|(_, p, _)| s.row(p)?.meta.taken).max().unwrap_or_default();
                    taken.insert(&f.thumb, t);
                }
            }
            list.sort_by(|(_, x, _), (_, y, _)| taken[x.thumb.as_str()].cmp(&taken[y.thumb.as_str()]).then_with(|| x.id.cmp(&y.id)));
            if sort == "new" {
                list.reverse();
            }
        }
        _ => return Err(error(400, "sort is sure, new or old.")),
    }
    let page: Vec<Value> = list
        .iter()
        .skip(from)
        .take(limit)
        .filter_map(|(sure, f, t)| {
            let mut v = face_json(f, &vis)?;
            v["sure"] = json!(sure);
            if once && let Some(c) = copies_json(t, &mine, &vis) {
                v["copies"] = c;
            }
            Some(v)
        })
        .collect();
    Ok(json!({"total": list.len(), "from": from, "sort": sort, "version": version, "faces": page}))
}

/// `GET people/ID/photos`: one page of the pictures.
pub(super) fn photos_page(a: &App, me: Option<auth::User>, id: &str, q: &HashMap<String, String>) -> Answer {
    let s = super::people::svc(a)?;
    let who = super::people::who_of(id)?;
    let (from, limit) = window(q)?;
    let sort = q.get("sort").map_or("new", String::as_str);
    if sort != "new" && sort != "old" {
        return Err(error(400, "sort is new or old."));
    }
    let (mine, vis) = super::people::faces_of(a, &s, &me, who)?;
    let mut rows = pictures(&s, &mine, &vis);
    if sort == "old" {
        rows.reverse();
    }
    let page = listed(a, &me, &rows[from.min(rows.len())..(from.saturating_add(limit)).min(rows.len())]);
    Ok(json!({"total": rows.len(), "from": from, "sort": sort, "version": super::people_page::version(&mine), "photos": page}))
}

fn cover_key(p: i64, user: &str) -> String {
    format!("cover:{p}:{user}")
}

/// The face `user` chose as person `p`'s picture, if any.
pub(super) fn chosen_cover(s: &super::Photos, p: i64, user: &str) -> Option<i64> {
    s.with_db(|ix| ix.conn().query_row("SELECT v FROM settings WHERE k = ?1", [cover_key(p, user)], |r| r.get::<_, String>(0)))
        .ok()
        .and_then(|v| v.parse().ok())
}

/// The cover of `who` as `me` sees it: the chosen face while it is still theirs, else the first.
pub(super) fn cover(s: &super::Photos, me: &Option<auth::User>, who: Who, mine: &[Face], vis: &Vis) -> Option<Value> {
    let chosen = match who {
        Who::Person(p) => chosen_cover(s, p, user(me)),
        _ => None,
    };
    chosen.and_then(|c| mine.iter().find(|f| f.id == c)).or(mine.first()).and_then(|f| face_json(f, vis))
}

/// The People list's covers: each person's chosen face, where `me` chose one and may see it.
pub(super) fn apply_covers(s: &super::Photos, me: &Option<auth::User>, all: &[Face], vis: &Vis, groups: &mut Entries) {
    let suffix = format!(":{}", user(me));
    let chosen: Vec<(String, String)> = s
        .with_db(|ix| {
            let mut st = ix.conn().prepare("SELECT k, v FROM settings WHERE k LIKE 'cover:%'")?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default();
    for (k, v) in chosen {
        let Some(p) = k.strip_suffix(&suffix).and_then(|k| k.strip_prefix("cover:")).and_then(|p| p.parse::<i64>().ok()) else { continue };
        let Ok(face) = v.parse::<i64>() else { continue };
        if let Some(g) = groups.get_mut(&Who::Person(p))
            && let Some(f) = all.iter().find(|f| f.id == face && f.person == Some(p))
            && let Some(j) = face_json(f, vis)
        {
            g.1 = Some(j);
        }
    }
}

/// `POST people/ID/cover {"face"}`: one of the person's faces I may see becomes their picture.
pub(super) fn set_cover(s: &super::Photos, me: &Option<auth::User>, who: Who, mine: &[Face], vis: &Vis, b: &Value) -> Answer {
    let Who::Person(p) = who else { return Err(error(400, "Name them first.")) };
    let face = b["face"].as_i64().ok_or_else(|| error(400, "Which face?"))?;
    let Some(f) = mine.iter().find(|f| f.id == face) else { return Err(error(404, "That face isn't in this group.")) };
    s.with_db(|ix| {
        faces::atomic(ix, "cover", || {
            let c = ix.conn();
            c.execute("INSERT OR REPLACE INTO settings(k, v) VALUES(?1, ?2)", params![cover_key(p, user(me)), face.to_string()])?;
            decisions_ix::note_cover(c, p, user(me), Some(face), user(me)) // s3-cover
        })
    })
    .map_err(|_| error(500, "couldn't save"))?;
    Ok(json!({"id": who.key(), "cover": face_json(f, vis)}))
}

/// Where faces taken out of a person go: an existing person, or a new one by this name.
pub(super) enum MoveTo {
    Person(i64),
    Name(String),
}

/// Takes faces `list` out of `who` and, with `to`, gives them straight to that person, all in
/// one transaction (so under one lock: a face already gone from `who` is skipped, not moved).
/// A name means this account's person with exactly that name (not `who`), else a new one, so
/// chunks and resends land on one person. Returns how many faces left `who`, and the person
/// they are with now (when `to`; on a resend that moved nothing, the named person if any).
pub(super) fn remove_and_move(
    ix: &super::index::Index,
    who: Who,
    list: &[i64],
    to: Option<&MoveTo>,
    user: &str,
    send: &str,
) -> rusqlite::Result<(Recorded, usize)> {
    let c = ix.conn();
    let from = if let Who::Person(p) = who { p } else { 0 };
    let (mut left, mut target) = (0, None);
    let mut r = people_record::recorded(ix, &Action { user, person: from, act: "remove", send, whole: false }, list, |k, may| {
        let gone = faces::remove_in(c, who, may)?;
        left = list.len() - gone.len();
        let p = match to {
            None => None,
            Some(MoveTo::Person(p)) => Some(*p),
            Some(MoveTo::Name(n)) => {
                let not = if let Who::Person(p) = who { p } else { -1 };
                let have: Option<i64> = c.query_row(
                    "SELECT min(n.person) FROM person_names n JOIN people p ON p.id = n.person WHERE n.user = ?1 AND n.name = ?2 AND n.person != ?3",
                    params![user, n, not],
                    |r| r.get(0),
                )?;
                match have {
                    Some(p) => Some(p),
                    // Nothing moved and no such person: no new, empty person either.
                    None if gone.is_empty() => None,
                    None => {
                        let p = faces::new_person(c)?;
                        k.made = Some(p);
                        c.execute("INSERT OR REPLACE INTO person_names(person, user, name) VALUES(?1, ?2, ?3)", params![p, user, n])?;
                        Some(p)
                    }
                }
            }
        };
        target = p;
        if let Some(p) = p {
            for id in &gone {
                c.execute("DELETE FROM face_not WHERE face = ?1 AND person = ?2", params![id, p])?;
                c.execute("UPDATE faces SET person = ?2, auto = 0, grp = NULL, suggest = NULL, hidden = 0 WHERE id = ?1", params![id, p])?;
            }
            decisions_ix::note_names(c, p, user)?; // s3-move
        }
        decisions_ix::note_faces(c, &gone, user)?; // s3-move
        Ok(())
    })?;
    // Sent again without a name: nothing changes, and the answer still says where they are.
    r.to = target.or(r.to);
    Ok((r, left))
}
