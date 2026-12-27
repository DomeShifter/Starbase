//! "Is this Sam?" answered face by face (card 650): nobody's face is added to a person unless the
//! person answering was shown it.
//!
//! - `POST /api/photos/people/ID/same/open` `{"face"}`: opens the question about FACE's group and
//!   person ID: `{"person", "name", "known": [face], "faces": [face], "total"}`. `faces` is every
//!   face of the question I may see, least alike to the person first; the app keeps this list for
//!   the whole sitting, so no face moves or is skipped. `known`: up to [`KNOWN`] of the person's
//!   own faces, the ones people gave first, spread over the years.
//! - `POST /api/photos/people/ID/same` `{"shown": [..], "yes": [..]}`: one batch (at most
//!   [`BATCH`]): the faces of `yes` join the person, the others shown are "not this person", and
//!   no other face is touched. Answers `{"merge", "added", "not", "left", "remaining"}`: the record
//!   for undo, how many shown faces were left alone (somebody else
//!   answered them, they are not in this question, or I may not see them), and how many faces of
//!   the question are still to answer.
//!
//! **Held faces** (`face_open`): from the moment a question is opened, [`super::faces::regroup`]
//! leaves its faces alone until they are answered. Without that, adding the first batch gives the
//! person so many more faces to compare with that the rest of the group passes the "sure" line and
//! joins by itself, unseen.
//!
//! **After any answer** (card 653, [`answered`]) the faces that are in the index are only offered,
//! as a question; only a new photo's clear match joins by itself.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::decisions_ix;
use super::faces::{self, Face, Kept, Who};
use super::index::Index;
use super::people::{Answer, Vis, face_json, faces_of, svc, user, who_of};
use crate::{App, auth, error};

/// The most faces of one batch (James 2026-12-26).
pub const BATCH: usize = 60;
/// A group of up to this many faces is answered on its card, which shows them all.
pub const CARD: usize = 3;
/// The most of the person's own faces shown beside the question.
const KNOWN: usize = 12;

/// Faces of an opened question: the face, who it is asked about, and which question it is in (the
/// group's id when it was opened). Made when first used (no schema step), like `face_confirmed`.
const OPEN: &str = "CREATE TABLE IF NOT EXISTS face_open(face INTEGER PRIMARY KEY, person INTEGER NOT NULL, q INTEGER NOT NULL)";

/// The highest face id in the index when somebody last answered anything ([`answered`]).
const ANSWERED: &str = "CREATE TABLE IF NOT EXISTS face_answered(one INTEGER PRIMARY KEY CHECK (one = 1), upto INTEGER NOT NULL)";

/// Faces with a number above [`ANSWERED`]'s that are old all the same ([`came`]).
const LATE: &str = "CREATE TABLE IF NOT EXISTS face_late(face INTEGER PRIMARY KEY)";

/// SQL: a regroup may only offer this row of `faces` to a person, never put it there by itself
/// (card 653): it was in the index at the last answer, or is an old face with a new number. Every
/// answer changes whom a face is compared with, and faces that then pass the "sure" line would
/// join without anybody having seen them. A new photo's faces are not among them.
pub(super) const ASKED: &str = "(faces.id <= COALESCE((SELECT upto FROM face_answered), 0) OR faces.id IN (SELECT face FROM face_late))";

/// The [`ASKED`] faces of `model` nobody gave to a person: face → the person it was matched with
/// automatically before (it may stay there).
pub(super) fn asked_only(c: &Connection, model: &str) -> rusqlite::Result<HashMap<i64, Option<i64>>> {
    let mut st = c.prepare(&format!("SELECT id, person FROM faces WHERE model = ?1 AND {ASKED} AND (person IS NULL OR auto = 1)"))?;
    st.query_map([model], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

/// Somebody answered something about faces (a name, a merge, yes, no, hide, assign, or Undo of
/// one): the faces in the index now are only offered from here on. Everything that writes such an
/// answer calls this in its own savepoint. The highest number as it is now, also when it was higher
/// before: the numbers of deleted faces are given to new ones. Without faces there is no answer.
pub(super) fn answered(c: &Connection) -> rusqlite::Result<()> {
    table(c)?;
    c.execute(
        "INSERT INTO face_answered(one, upto) SELECT 1, top FROM (SELECT MAX(id) AS top FROM faces) WHERE top IS NOT NULL
         ON CONFLICT(one) DO UPDATE SET upto = excluded.upto",
        [],
    )
    .map(|_| ())
}

/// Whether anybody answered anything in this index: not in one just made again from nothing.
pub(super) fn any_answer(c: &Connection) -> rusqlite::Result<bool> {
    table(c)?;
    c.query_row("SELECT EXISTS(SELECT 1 FROM face_answered)", [], |r| r.get(0))
}

/// Face `id` just came into the index; `late`: with a new number, but it is an old face.
pub(super) fn came(c: &Connection, id: i64, late: bool) -> rusqlite::Result<()> {
    let sql = if late { "INSERT OR IGNORE INTO face_late(face) VALUES(?1)" } else { "DELETE FROM face_late WHERE face = ?1" };
    c.prepare_cached(sql)?.execute([id]).map(|_| ())
}

/// Pictures the face finder has looked at, whatever it found: by content, so that one is known again
/// when its edits change (a turn, a crop) and it gets another thumbnail key.
const SEEN: &str = "CREATE TABLE IF NOT EXISTS face_seen(hash TEXT NOT NULL, model TEXT NOT NULL, PRIMARY KEY(hash, model)) WITHOUT ROWID";

/// Notes that `model` looked at the picture with content `hash`. True when it had before: what is
/// found in it now are old faces.
pub(super) fn seen_before(c: &Connection, model: &str, hash: &str) -> rusqlite::Result<bool> {
    Ok(c.prepare_cached("INSERT OR IGNORE INTO face_seen(hash, model) VALUES(?1, ?2)")?.execute([hash, model])? == 0)
}

/// A photo got another key: `thumb`, the one its picture `hash` had, isn't "looked at" any more, so that
/// it is looked at again when the photo is turned back. Kept here for [`forgotten`].
const AGAIN: &str = "CREATE TABLE IF NOT EXISTS face_again(hash TEXT NOT NULL, thumb TEXT NOT NULL, model TEXT NOT NULL, PRIMARY KEY(hash, thumb, model)) WITHOUT ROWID";

/// The photo with content `hash` has the key `thumb` now: the keys no photo has any more at which it
/// has faces are looked at again when they come back.
pub(super) fn look_again(c: &Connection, model: &str, hash: &str, thumb: &str) -> rusqlite::Result<()> {
    let old = "model = ?2 AND thumb != ?3 AND thumb IN (SELECT f.thumb FROM faces f WHERE f.hash = ?1 AND f.model = ?2)
        AND NOT EXISTS (SELECT 1 FROM photos p WHERE COALESCE(p.thumb, p.hash) = faces_done.thumb)";
    let at = [hash, model, thumb];
    c.execute(&format!("INSERT OR IGNORE INTO face_again(hash, thumb, model) SELECT ?1, thumb, model FROM faces_done WHERE {old}"), at)?;
    c.execute(&format!("DELETE FROM faces_done WHERE {old}"), at).map(|_| ())
}

/// The face data of the pictures in `forget_keys` was deleted: those photos aren't looked at again when
/// they get an earlier key back either.
pub(super) fn forgotten(c: &Connection) -> rusqlite::Result<()> {
    table(c)?;
    c.execute(
        "INSERT OR IGNORE INTO faces_done(thumb, model, detect)
           SELECT a.thumb, a.model, ?1 FROM face_again a JOIN photos p ON p.hash = a.hash JOIN forget_keys k ON k.thumb = COALESCE(p.thumb, p.hash)
           WHERE NOT EXISTS (SELECT 1 FROM photos q WHERE COALESCE(q.thumb, q.hash) = a.thumb)",
        [faces::DETECT_VERSION],
    )
    .map(|_| ())
}

/// Its row is there once [`start`] ran; `scanned`: every photo was looked at once since the index
/// was made ([`first_scan_over`]).
const FIRST: &str = "CREATE TABLE IF NOT EXISTS face_first(one INTEGER PRIMARY KEY CHECK (one = 1), scanned INTEGER NOT NULL DEFAULT 0)";

/// SQL: every ready photo was looked at (and there was one).
const ALL_SCANNED: &str = "EXISTS (SELECT 1 FROM faces_done) AND NOT EXISTS (SELECT 1 FROM photos p WHERE p.state = 1
    AND COALESCE(p.thumb, p.hash) IS NOT NULL AND NOT EXISTS (SELECT 1 FROM faces_done d WHERE d.thumb = COALESCE(p.thumb, p.hash)))";

/// The first time this version (card 653) opens an index: puts down what the versions before did
/// not. Whether faces came before or after an answer isn't known, so with people in it the faces
/// that are there are only offered; else a grouping the update cut off, or a name that still waits,
/// would add them unseen. And which pictures were looked at. It only notes: no face and no "looked at" is
/// taken away, as that note also keeps a picture from a new look after its face data was deleted. No
/// schema step.
pub(super) fn start(c: &Connection) -> rusqlite::Result<()> {
    table(c)?;
    if c.query_row("SELECT EXISTS(SELECT 1 FROM face_first)", [], |r| r.get(0))? {
        return Ok(());
    }
    let tx = c.unchecked_transaction()?;
    tx.execute(&format!("INSERT INTO face_first(one, scanned) SELECT 1, {ALL_SCANNED}"), [])?;
    tx.execute_batch(
        "INSERT OR IGNORE INTO face_seen(hash, model)
           SELECT p.hash, d.model FROM faces_done d JOIN photos p ON COALESCE(p.thumb, p.hash) = d.thumb WHERE p.hash IS NOT NULL
           UNION SELECT thumb, model FROM faces_done
           UNION SELECT hash, model FROM faces WHERE hash IS NOT NULL;",
    )?;
    if tx.query_row("SELECT EXISTS(SELECT 1 FROM people)", [], |r| r.get(0))? {
        answered(&tx)?;
    }
    tx.commit()
}

/// The face finder has nothing new left to look at, after a look through all folders: from now on a
/// choice from the decisions file is an answer like any other ([`super::decisions_apply`]).
pub(super) fn first_scan_over(c: &Connection) -> rusqlite::Result<()> {
    if !first_scan_done(c)? {
        c.execute("UPDATE face_first SET scanned = 1 WHERE EXISTS (SELECT 1 FROM faces_done)", [])?;
    }
    Ok(())
}

pub(super) fn first_scan_done(c: &Connection) -> rusqlite::Result<bool> {
    c.query_row("SELECT EXISTS(SELECT 1 FROM face_first WHERE scanned = 1)", [], |r| r.get(0))
}

/// All face data was deleted: nothing is known of earlier faces, and the next scan is a first one.
pub(super) fn forget_all(c: &Connection) -> rusqlite::Result<()> {
    table(c)?;
    c.execute_batch(
        "DELETE FROM face_answered; DELETE FROM face_late; DELETE FROM face_seen; DELETE FROM face_again; UPDATE face_first SET scanned = 0;",
    )
}

/// SQL: the row of `faces` is held: its question is open, not answered with a no, and its person
/// still exists. (A yes gives the face a person: callers look at `person IS NULL` themselves.)
pub(super) const HELD: &str = "EXISTS (SELECT 1 FROM face_open o WHERE o.face = faces.id
    AND EXISTS (SELECT 1 FROM people pe WHERE pe.id = o.person)
    AND NOT EXISTS (SELECT 1 FROM face_not fn WHERE fn.face = o.face AND fn.person = o.person))";

pub(super) fn table(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(OPEN)?;
    c.execute_batch(ANSWERED)?;
    c.execute_batch(LATE)?;
    c.execute_batch(SEEN)?;
    c.execute_batch(AGAIN)?;
    c.execute_batch(FIRST)
}

/// Keeps every open question one group: its faces still to answer share the smallest face id
/// among them as their group, and at least one of them is offered to its person. Run after every
/// change to a question and before every regroup.
pub(super) fn regather(c: &Connection) -> rusqlite::Result<()> {
    table(c)?;
    c.execute("DELETE FROM face_open WHERE face NOT IN (SELECT id FROM faces) OR person NOT IN (SELECT id FROM people)", [])?;
    let mut st = c.prepare(&format!(
        "SELECT ho.person, ho.q, faces.id, faces.grp, faces.suggest, faces.hidden, faces.suggest IN (SELECT id FROM people)
         FROM face_open ho JOIN faces ON faces.id = ho.face WHERE faces.person IS NULL AND faces.hidden IN (0, 2) AND {HELD} ORDER BY faces.id"
    ))?;
    type Row = (i64, Option<i64>, Option<i64>, i64, bool);
    let mut qs: BTreeMap<(i64, i64), Vec<Row>> = BTreeMap::new();
    let rows = st.query_map([], |r| {
        Ok(((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get::<_, Option<bool>>(6)?.unwrap_or(false))))
    })?;
    for r in rows {
        let (k, v): ((i64, i64), Row) = r?;
        qs.entry(k).or_default().push(v);
    }
    for ((p, _), rows) in qs {
        let first = rows.iter().find(|r| r.3 == 0).map(|r| r.0);
        let offered = rows.iter().any(|r| r.3 == 0 && r.2 == Some(p));
        for (id, grp, sug, hidden, known) in rows {
            // A face taken out of the group by hand (hidden 2) stays out: it is asked about alone.
            let g = if hidden == 0 { first } else { grp };
            let s = if known && offered { sug } else { Some(p) };
            if g != grp || s != sug {
                c.execute("UPDATE faces SET grp = ?2, suggest = ?3 WHERE id = ?1", params![id, g, s])?;
            }
        }
    }
    Ok(())
}

/// The faces of the question "is this `p`?" about face `face`: its group's unnamed faces (or the
/// face alone), without the ones somebody said are not `p`. Empty: no such question.
fn members(ix: &Index, model: &str, face: i64, p: i64) -> rusqlite::Result<Vec<Face>> {
    let c = ix.conn();
    let Some(f) = faces::face_in_model(ix, face, model)?.filter(|f| f.person.is_none() && (f.state == 0 || f.state == 2)) else {
        return Ok(Vec::new());
    };
    if c.query_row("SELECT 1 FROM people WHERE id = ?1", [p], |_| Ok(())).optional()?.is_none() {
        return Ok(Vec::new());
    }
    let not: HashSet<i64> =
        c.prepare_cached("SELECT face FROM face_not WHERE person = ?1")?.query_map([p], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut v = faces::faces_of(ix, model, f.grp.map_or(Who::Loose(face), Who::Group))?;
    v.retain(|f| !not.contains(&f.id));
    Ok(v)
}

/// Opens the question about face `face` and person `p`: all its faces are held (also those the
/// caller may not see: they must not join unseen either). Its faces, or none.
pub(super) fn hold(ix: &Index, model: &str, face: i64, p: i64) -> rusqlite::Result<Vec<Face>> {
    let c = ix.conn();
    faces::atomic(ix, "hold", || {
        table(c)?;
        let v = members(ix, model, face, p)?;
        if !v.iter().any(|f| f.id == face) {
            return Ok(Vec::new());
        }
        // Opened before for this person: still the same question.
        let had: Option<i64> = c.query_row("SELECT q FROM face_open WHERE face = ?1 AND person = ?2", [face, p], |r| r.get(0)).optional()?;
        let q = had.or(v[0].grp).unwrap_or(face);
        for f in &v {
            c.execute("INSERT OR REPLACE INTO face_open(face, person, q) VALUES(?1, ?2, ?3)", params![f.id, p, q])?;
        }
        regather(c)?;
        Ok(v)
    })
}

/// What one batch did.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Batch {
    pub merge: Option<i64>,
    pub added: usize,
    pub not: usize,
    pub left: usize,
    pub remaining: usize,
}

/// Which of `shown` may be answered about `p` now: unnamed, `seen`, never said not to be `p`, and
/// in a question that showed every face: an opened one, or a card of at most [`CARD`] faces.
fn answerable(ix: &Index, model: &str, p: i64, shown: &[i64], seen: &dyn Fn(&str) -> bool) -> rusqlite::Result<Vec<i64>> {
    let c = ix.conn();
    let mut out = Vec::new();
    for &id in shown {
        let Some(f) = faces::face_in_model(ix, id, model)?.filter(|f| f.person.is_none() && (f.state == 0 || f.state == 2) && seen(&f.thumb)) else {
            continue;
        };
        let has = |sql: &str| c.prepare_cached(sql)?.query_row([f.id, p], |_| Ok(())).optional().map(|r| r.is_some());
        if has("SELECT 1 FROM face_not WHERE face = ?1 AND person = ?2")? {
            continue;
        }
        if !has("SELECT 1 FROM face_open WHERE face = ?1 AND person = ?2")? {
            let card: Vec<Face> = members(ix, model, id, p)?.into_iter().filter(|f| seen(&f.thumb)).collect();
            if card.len() > CARD || !card.iter().any(|f| f.suggest == Some(p)) {
                continue;
            }
        }
        out.push(id);
    }
    Ok(out)
}

/// One batch: of the faces `shown`, those in `yes` join `p` (one merge by `user`, undone as one)
/// and the others are "not `p`". Nothing else is touched. None when nothing could be answered.
pub(super) fn answer_shown(
    ix: &Index,
    model: &str,
    user: &str,
    p: i64,
    shown: &[i64],
    yes: &HashSet<i64>,
    seen: &dyn Fn(&str) -> bool,
) -> rusqlite::Result<Option<Batch>> {
    let c = ix.conn();
    faces::atomic(ix, "answer_shown", || {
        table(c)?;
        let ok = answerable(ix, model, p, shown, seen)?;
        let Some(&one) = ok.first() else { return Ok(None) };
        let q: Option<i64> = c.query_row("SELECT q FROM face_open WHERE face = ?1", [one], |r| r.get(0)).optional()?;
        let (add, no): (Vec<i64>, Vec<i64>) = ok.iter().partition(|id| yes.contains(id));
        let mut k = Kept::default();
        faces::move_faces(c, &mut k, &add, p, true)?;
        // Until the next regroup the refused ones stay together, apart from the question's rest.
        let apart = no.iter().min().copied();
        for &id in &no {
            let was = c.query_row("SELECT grp, suggest, hidden FROM faces WHERE id = ?1", [id], |r| Ok((id, r.get(0)?, r.get(1)?, r.get(2)?)))?;
            k.no.push(was);
            c.execute("INSERT OR IGNORE INTO face_not(face, person) VALUES(?1, ?2)", params![id, p])?;
            c.execute(
                "UPDATE faces SET suggest = NULLIF(suggest, ?2), grp = CASE WHEN grp IS NULL THEN NULL ELSE ?3 END WHERE id = ?1",
                params![id, p, apart],
            )?;
        }
        let merge = if add.is_empty() {
            // Nobody joined: no merge line, only a record that Undo can find.
            decisions_ix::note_faces(c, &no, user)?;
            Some(faces::record(c, user, p, &mut k)?)
        } else {
            Some(faces::record_noted(c, user, p, &mut k)?)
        };
        regather(c)?;
        let mut remaining = 0;
        if let Some(q) = q {
            let mut st = c.prepare(&format!(
                "SELECT thumb FROM faces WHERE person IS NULL AND hidden IN (0, 2) AND model = ?3 AND {HELD}
                 AND id IN (SELECT face FROM face_open WHERE person = ?1 AND q = ?2)"
            ))?;
            for t in st.query_map(params![p, q, model], |r| r.get::<_, String>(0))? {
                remaining += usize::from(seen(&t?));
            }
        }
        Ok(Some(Batch { merge, added: add.len(), not: no.len(), left: shown.len() - ok.len(), remaining }))
    })
}

/// Puts back what a batch's refusals changed ([`faces::undo`]): only its own "not this person"
/// rows, and the group only of a face that is still nobody's. How many refusals it took back.
pub(super) fn undo_no(c: &Connection, user: &str, p: i64, k: &Kept, since: &HashSet<i64>) -> rusqlite::Result<usize> {
    let mut back = 0;
    // A face decided about since keeps its "not Sam": it may be that later word's.
    for (id, grp, suggest, hidden) in k.no.iter().filter(|n| !since.contains(&n.0)) {
        if c.execute("DELETE FROM face_not WHERE face = ?1 AND person = ?2", params![id, p])? > 0 {
            back += 1;
            c.execute(
                "UPDATE faces SET grp = ?2, suggest = ?3, hidden = ?4 WHERE id = ?1 AND person IS NULL AND hidden IN (0, 2)",
                params![id, grp, suggest, hidden],
            )?;
        }
    }
    if back == 0 && k.faces.is_empty() {
        return Ok(0); // Nothing of it is left to undo: nothing is touched.
    }
    decisions_ix::note_faces(c, &k.no.iter().map(|n| n.0).collect::<Vec<_>>(), user)?;
    regather(c)?;
    Ok(back)
}

/// A card's answer without an account ([`faces::answer`]).
#[cfg(test)]
pub(super) fn answer_card(ix: &Index, model: &str, face: i64, p: i64, yes: bool) -> rusqlite::Result<bool> {
    table(ix.conn())?;
    let all: Vec<i64> = members(ix, model, face, p)?.iter().map(|f| f.id).collect();
    if !all.contains(&face) {
        return Ok(false);
    }
    if !yes {
        return refuse(ix, "", p, &all).map(|_| true);
    }
    Ok(answer_shown(ix, model, "", p, &all, &all.iter().copied().collect(), &|_| true)?.is_some())
}

fn ids(v: &Value, what: &str) -> Result<Vec<i64>, axum::http::Response<axum::body::Body>> {
    let list = v.as_array().ok_or_else(|| error(400, &format!("Which faces? (\"{what}\")")))?;
    let mut out = Vec::new();
    for x in list {
        let id = x.as_i64().ok_or_else(|| error(400, "Face ids are whole numbers."))?;
        if !out.contains(&id) {
            out.push(id);
        }
        if out.len() > BATCH {
            return Err(error(400, &format!("At most {BATCH} faces at a time.")));
        }
    }
    Ok(out)
}

/// `POST people/ID/same`, for person `p` whose page the caller may see.
pub(super) fn answer(s: &super::Photos, model: &str, me: &Option<auth::User>, vis: &Vis, p: i64, b: &Value) -> Answer {
    let db_err = |_| error(500, "couldn't save");
    let gone = || error(404, "That question was already answered.");
    let seen = |t: &str| vis.get(t).is_some_and(|v| !v.is_empty());
    let (shown, yes) = if b["shown"].is_null() {
        // The answer without a list: a No to the whole card, or a page opened before card 650.
        let face = b["face"].as_i64().ok_or_else(|| error(400, "Which face?"))?;
        let yes = b["yes"].as_bool().ok_or_else(|| error(400, "Yes or no?"))?;
        let all = s.with_db(|ix| members(ix, model, face, p)).map_err(db_err)?;
        let mine: Vec<i64> = all.into_iter().filter(|f| seen(&f.thumb)).map(|f| f.id).collect();
        if !mine.contains(&face) {
            return Err(gone());
        }
        if !yes {
            let (n, m) = s.with_db(|ix| refuse(ix, user(me), p, &mine)).map_err(db_err)?;
            return Ok(json!({"id": null, "merge": m, "added": 0, "not": n, "left": 0, "remaining": 0}));
        }
        // Such a page's card may have shown fewer faces than the group has: only a face alone is
        // surely the one that was shown.
        if mine.len() > 1 {
            let m = format!("There are {} faces in this group. Reload the page and look at all of them before you add them.", mine.len());
            return Err(error(409, &m));
        }
        (mine.clone(), mine)
    } else {
        (ids(&b["shown"], "shown")?, ids(&b["yes"], "yes")?)
    };
    if shown.is_empty() {
        return Err(error(400, "Which faces?"));
    }
    if !yes.iter().all(|y| shown.contains(y)) {
        return Err(error(400, "Only faces that were shown can be added."));
    }
    let yes: HashSet<i64> = yes.into_iter().collect();
    let r = s
        .with_db(|ix| match saved_before(ix, user(me), p, &shown, &yes)? {
            Some(b) => Ok::<_, rusqlite::Error>(Some(b)),
            None => answer_shown(ix, model, user(me), p, &shown, &yes, &seen),
        })
        .map_err(db_err)?;
    let Some(r) = r else {
        // Nothing was answered: because it was answered before, or because the group has more
        // faces by now than the card showed.
        let n = s.with_db(|ix| grown(ix, model, p, &shown, &seen)).map_err(db_err)?;
        return Err(n.map_or_else(gone, |n| error(409, &format!("There are {n} faces in this group now. Look at all of them before you add them."))));
    };
    Ok(json!({"id": null, "merge": r.merge, "added": r.added, "not": r.not, "left": r.left, "remaining": r.remaining}))
}

/// How many faces the question about one of `shown` has now, when that is more than a card shows.
fn grown(ix: &Index, model: &str, p: i64, shown: &[i64], seen: &dyn Fn(&str) -> bool) -> rusqlite::Result<Option<usize>> {
    for &id in shown {
        let mut v = members(ix, model, id, p)?;
        v.retain(|f| seen(&f.thumb));
        if v.len() > CARD && v.iter().any(|f| f.id == id) && v.iter().any(|f| f.suggest == Some(p)) {
            return Ok(Some(v.len()));
        }
    }
    Ok(None)
}

/// The batch about `p` that `user` saved last, when it says what this request says and still
/// stands: the page sends a batch again when the answer got lost, and is told what was kept. With
/// other ticks (a second tab, a first save that landed after its Undo) it is not the answer.
fn saved_before(ix: &Index, user: &str, p: i64, shown: &[i64], yes: &HashSet<i64>) -> rusqlite::Result<Option<Batch>> {
    let c = ix.conn();
    let last: Option<(i64, i64, String)> = c
        .query_row(
            &format!("SELECT id, person, kept FROM merges WHERE user = ?1 AND undone = 0 AND {} ORDER BY id DESC LIMIT 1", faces::A_MERGE),
            [user],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((id, k)) = last.filter(|l| l.1 == p).and_then(|l| Some((l.0, serde_json::from_str::<Kept>(&l.2).ok()?))) else { return Ok(None) };
    let (added, not) = (k.faces.len(), k.no.len());
    let ticked = k.faces.iter().all(|f| yes.contains(&f.0));
    let unticked = k.no.iter().all(|n| shown.contains(&n.0) && !yes.contains(&n.0));
    if added + not == 0 || !ticked || !unticked {
        return Ok(None);
    }
    for f in &k.faces {
        if c.query_row("SELECT 1 FROM faces WHERE id = ?1 AND person = ?2", [f.0, p], |_| Ok(())).optional()?.is_none() {
            return Ok(None);
        }
    }
    Ok(Some(Batch { merge: Some(id), added, not, left: shown.len() - added - not, remaining: 0 }))
}

/// "No" to the whole question: none of the faces `list` is `p`. How many are refused now, and the
/// record for undo.
fn refuse(ix: &Index, user: &str, p: i64, list: &[i64]) -> rusqlite::Result<(usize, Option<i64>)> {
    let c = ix.conn();
    faces::atomic(ix, "refuse", || {
        table(c)?;
        let mut k = Kept::default();
        for id in list {
            let was = c.query_row("SELECT grp, suggest, hidden FROM faces WHERE id = ?1", [id], |r| Ok((*id, r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let new =
                c.execute("INSERT OR IGNORE INTO face_not(face, person) SELECT id, ?2 FROM faces WHERE id = ?1 AND person IS NULL", params![id, p])?;
            if new > 0 {
                k.no.push(was);
            }
            c.execute("UPDATE faces SET suggest = NULL WHERE id = ?1 AND suggest = ?2", params![id, p])?;
        }
        decisions_ix::note_faces(c, list, user)?; // s3-answer
        let merge = if k.no.is_empty() { None } else { Some(faces::record(c, user, p, &mut k)?) };
        regather(c)?;
        Ok((k.no.len(), merge))
    })
}

/// `POST people/ID/same/open`.
pub(super) fn open(a: &App, me: Option<auth::User>, id: &str, b: &Value) -> Answer {
    let s = svc(a)?;
    let who = who_of(id)?;
    let Who::Person(p) = who else { return Err(error(404, "No such person.")) };
    let (own, vis) = faces_of(a, &s, &me, who)?;
    let face = b["face"].as_i64().ok_or_else(|| error(400, "Which face?"))?;
    let model = crate::mounts::face_model(&a.store, me.as_ref(), s.face_model());
    let gone = || error(404, "That question was already answered.");
    let db_err = |_| error(500, "couldn't read the faces");
    // The face asked about must be one I may see, before anything is held.
    let f = s.with_db(|ix| faces::face_in_model(ix, face, &model)).map_err(db_err)?;
    if !f.is_some_and(|f| vis.contains_key(&f.thumb)) {
        return Err(gone());
    }
    let mut mine: Vec<Face> = s.with_db(|ix| hold(ix, &model, face, p)).map_err(db_err)?;
    mine.retain(|f| vis.get(&f.thumb).is_some_and(|v| !v.is_empty()));
    if mine.is_empty() {
        return Err(gone());
    }
    let (given, embs, name) = s
        .with_db(|ix| {
            let want: Vec<i64> = own.iter().chain(&mine).map(|f| f.id).collect();
            Ok::<_, rusqlite::Error>((given(ix.conn(), p)?, embeddings(ix.conn(), &want)?, faces::people(ix, user(&me))?.remove(&p)))
        })
        .map_err(db_err)?;
    let like = alike(&own, &given, &embs);
    let sim: HashMap<i64, f32> = mine.iter().map(|f| (f.id, embs.get(&f.id).map_or(-1.0, |e| faces::similarity(e, &like)))).collect();
    mine.sort_by(|x, y| sim[&x.id].total_cmp(&sim[&y.id]).then_with(|| x.id.cmp(&y.id)));
    let taken = |f: &Face| vis.get(&f.thumb).into_iter().flatten().filter_map(|(_, path, _)| s.row(path)?.meta.taken).max().unwrap_or_default();
    let known: Vec<Value> = known(&own, &given, &taken).into_iter().filter_map(|f| face_json(f, &vis)).collect();
    let list: Vec<Value> = mine.iter().filter_map(|f| face_json(f, &vis)).collect();
    Ok(json!({"person": who.key(), "name": name.unwrap_or_default(), "known": known, "total": list.len(), "faces": list}))
}

/// The faces somebody gave person `p` (not put there by the computer), or confirmed.
fn given(c: &Connection, p: i64) -> rusqlite::Result<HashSet<i64>> {
    let mut out: HashSet<i64> =
        c.prepare("SELECT id FROM faces WHERE person = ?1 AND auto = 0")?.query_map([p], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    faces::confirmed_table(c)?;
    let mut st = c.prepare(&format!("SELECT id FROM faces WHERE person = ?1 AND {}", faces::CONFIRMED_NOW))?;
    for r in st.query_map([p], |r| r.get(0))? {
        out.insert(r?);
    }
    Ok(out)
}

fn embeddings(c: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, Vec<f32>>> {
    let mut st = c.prepare("SELECT emb FROM faces WHERE id = ?1")?;
    let mut out = HashMap::new();
    for &id in ids {
        if let Some(b) = st.query_row([id], |r| r.get::<_, Vec<u8>>(0)).optional()? {
            out.insert(id, faces::blob_to_emb(&b));
        }
    }
    Ok(out)
}

/// The middle of the person's faces: the ones people gave, else all of `own`.
fn alike(own: &[Face], given: &HashSet<i64>, embs: &HashMap<i64, Vec<f32>>) -> Vec<f32> {
    let any = own.iter().any(|f| given.contains(&f.id));
    let mut sum: Vec<f32> = Vec::new();
    for e in own.iter().filter(|f| !any || given.contains(&f.id)).filter_map(|f| embs.get(&f.id)) {
        sum.resize(sum.len().max(e.len()), 0.0);
        let n = e.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        sum.iter_mut().zip(e).for_each(|(a, b)| *a += b / n);
    }
    sum
}

/// Up to [`KNOWN`] of `own`: the given ones first, and of each kind evenly over the dates.
fn known<'a>(own: &'a [Face], given: &HashSet<i64>, taken: &dyn Fn(&Face) -> String) -> Vec<&'a Face> {
    let mut out: Vec<&Face> = Vec::new();
    for hand in [true, false] {
        let mut v: Vec<(String, &Face)> = own.iter().filter(|f| given.contains(&f.id) == hand).map(|f| (taken(f), f)).collect();
        v.sort_by(|x, y| x.0.cmp(&y.0).then_with(|| x.1.id.cmp(&y.1.id)));
        out.extend(spread(v.len(), KNOWN - out.len()).into_iter().map(|i| v[i].1));
    }
    out
}

/// `want` places spread evenly over `n`, the first and the last among them.
fn spread(n: usize, want: usize) -> Vec<usize> {
    if n <= want {
        return (0..n).collect();
    }
    match want {
        0 => Vec::new(),
        1 => vec![n - 1],
        _ => (0..want).map(|i| i * (n - 1) / (want - 1)).collect(),
    }
}
