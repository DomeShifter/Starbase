//! One person's page, in pages (card 240): their faces least sure first (or by picture date),
//! their pictures, the face they chose as the person's picture, and fixing many faces at once
//! (a face taken out of a person can go straight to another person, or a new one by name).
//!
//! - `GET people/ID/faces?from=&limit=&sort=sure|new|old` → `{"total", "from", "sort", "faces"}`;
//!   each face as the old answer shows it plus `"sure"` (0..100, higher = surer it is this
//!   person). `sure` (the default) is least sure first, ties by face id.
//! - `GET people/ID/photos?from=&limit=&sort=new|old` → `{"total", "from", "sort", "photos"}`.
//! - `POST people/ID/cover {"face"}`: the face that shows as this person (per account).
//!
//! The person's own answer (`GET people/ID`) also carries `faces_total`, `photos_total`,
//! `to_check` (faces under [`SURE_LINE`]), `sure_line` and `cover`; `?lists=0` leaves out its
//! old full `faces`/`photos` lists (the app pages them with the calls above).

use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::params;
use serde_json::{Value, json};

use super::faces::{self, Face, Who};
use super::people::{Answer, Entries, Vis, face_json, user};
use super::routes::photo_json;
use crate::{App, auth, error};

/// Most faces or pictures one page call answers.
pub const PAGE_MAX: usize = 200;
/// "How sure" at or above this: the face is surely this person. Below it, the app asks the
/// owner to check it ("N to check").
pub const SURE_LINE: u8 = 60;

/// What the cached "how sure" values were worked out from: (faces, sum of ids, sum of squares).
pub(super) type SureKey = (i64, f64, f64);
/// Per (model, person or group): the faces it was worked out from, and each face's value.
pub(super) type SureCache = HashMap<(String, Who), (SureKey, Arc<HashMap<i64, u8>>)>;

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

/// The "how sure" value of each face of `who` (a loose face is sure of itself), cached until
/// the faces it holds change.
pub(super) fn sure_of(s: &super::Photos, model: &str, who: Who) -> rusqlite::Result<Arc<HashMap<i64, u8>>> {
    let (col, key) = match who {
        Who::Person(p) => ("person", p),
        Who::Group(g) => ("grp", g),
        Who::Loose(f) => return Ok(Arc::new(HashMap::from([(f, 100)]))),
    };
    let shown = faces::SHOWN;
    let fp: SureKey = s.with_db(|ix| {
        ix.conn().query_row(
            &format!("SELECT count(*), total(id), total(id * id) FROM faces WHERE {col} = ?1 AND model = ?2 AND {shown}"),
            params![key, model],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    })?;
    let slot = (model.to_string(), who);
    if let Some((k, v)) = s.sure.lock().unwrap_or_else(|e| e.into_inner()).get(&slot)
        && *k == fp
    {
        return Ok(v.clone());
    }
    let embs: Vec<(i64, Vec<f32>)> = s.with_db(|ix| {
        let mut st = ix.conn().prepare(&format!("SELECT id, emb FROM faces WHERE {col} = ?1 AND model = ?2 AND {shown}"))?;
        st.query_map(params![key, model], |r| Ok((r.get::<_, i64>(0)?, faces::blob_to_emb(&r.get::<_, Vec<u8>>(1)?))))?
            .collect::<rusqlite::Result<Vec<_>>>()
    })?;
    let v = Arc::new(sure_values(&embs, faces::thresholds(model).auto));
    s.sure.lock().unwrap_or_else(|e| e.into_inner()).insert(slot, (fp, v.clone()));
    Ok(v)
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

/// `GET people/ID/faces`: one page of the faces.
pub(super) fn faces_page(a: &App, me: Option<auth::User>, id: &str, q: &HashMap<String, String>) -> Answer {
    let s = super::people::svc(a)?;
    let who = super::people::who_of(id)?;
    let (from, limit) = window(q)?;
    let sort = q.get("sort").map_or("sure", String::as_str);
    let (mine, vis) = super::people::faces_of(a, &s, &me, who)?;
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let sure = sure_of(&s, &model, who).map_err(|_| error(500, "couldn't read the faces"))?;
    let sure_of_face = |f: &Face| sure.get(&f.id).copied().unwrap_or(100);
    let mut list: Vec<&Face> = mine.iter().collect();
    match sort {
        "sure" => list.sort_by_key(|f| (sure_of_face(f), f.id)),
        "new" | "old" => {
            // By the date of the picture the face is in (the newest I may see), ties by face id.
            let mut taken: HashMap<&str, String> = HashMap::new();
            for f in &mine {
                if !taken.contains_key(f.thumb.as_str()) {
                    let t = vis.get(&f.thumb).into_iter().flatten().filter_map(|(_, p, _)| s.row(p)?.meta.taken).max().unwrap_or_default();
                    taken.insert(&f.thumb, t);
                }
            }
            list.sort_by(|x, y| taken[x.thumb.as_str()].cmp(&taken[y.thumb.as_str()]).then_with(|| x.id.cmp(&y.id)));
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
        .filter_map(|f| {
            let mut v = face_json(f, &vis)?;
            v["sure"] = json!(sure_of_face(f));
            Some(v)
        })
        .collect();
    Ok(json!({"total": list.len(), "from": from, "sort": sort, "faces": page}))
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
    let page: Vec<Value> = rows.iter().skip(from).take(limit).map(|(id, r, g)| photo_json(r, id, *g)).collect();
    Ok(json!({"total": rows.len(), "from": from, "sort": sort, "photos": page}))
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
    s.with_db(|ix| ix.conn().execute("INSERT OR REPLACE INTO settings(k, v) VALUES(?1, ?2)", params![cover_key(p, user(me)), face.to_string()]))
        .map_err(|_| error(500, "couldn't save"))?;
    Ok(json!({"id": who.key(), "cover": face_json(f, vis)}))
}

/// Where faces taken out of a person go: an existing person, or a new one by this name.
pub(super) enum MoveTo {
    Person(i64),
    Name(String),
}

/// Takes faces `list` out of `who` and, with `to`, gives them straight to that person, all in
/// one transaction. The person they went to (when `to`).
pub(super) fn remove_and_move(ix: &super::index::Index, who: Who, list: &[i64], to: Option<&MoveTo>, user: &str) -> rusqlite::Result<Option<i64>> {
    if list.is_empty() {
        // Nothing left to move (a chunk sent again): no new, empty person either.
        return Ok(None);
    }
    let c = ix.conn();
    let tx = c.unchecked_transaction()?;
    for id in list {
        faces::remove(ix, who, *id)?;
    }
    let p = match to {
        None => None,
        Some(MoveTo::Person(p)) => Some(*p),
        Some(MoveTo::Name(n)) => {
            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            c.execute("INSERT INTO people(name, created) VALUES('', ?1)", [at])?;
            let p = c.last_insert_rowid();
            c.execute("INSERT OR REPLACE INTO person_names(person, user, name) VALUES(?1, ?2, ?3)", params![p, user, n])?;
            Some(p)
        }
    };
    if let Some(p) = p {
        for id in list {
            c.execute("DELETE FROM face_not WHERE face = ?1 AND person = ?2", params![id, p])?;
            c.execute("UPDATE faces SET person = ?2, auto = 0, grp = NULL, suggest = NULL, hidden = 0 WHERE id = ?1", params![id, p])?;
        }
    }
    tx.commit()?;
    Ok(p)
}
