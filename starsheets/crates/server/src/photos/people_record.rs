//! One record of what faces were before somebody changed them, for an exact Undo (card 666).
//!
//! "Not Sam", Hide, "Not a face" and "Yes, this is Sam" run inside [`recorded`]: it reads every
//! face before and after the change and keeps the ones that really changed, with both states, as
//! one row of `merges` ([`Kept::fix`]; merges and "Is this Sam?" answers have their own fields in
//! the same record). `POST people/merges/ID/undo` takes any of them back.
//!
//! [`undo`] restores exactly what was there before, and only for faces still as that action left
//! them: a face that somebody changed since, that the grouping gave to somebody else, or whose
//! person is gone is left alone and counted. A face is known by its picture and box as well as its
//! number, because the index can give the number of a deleted face to a new one. And a face whose
//! earlier person came only from a change that was taken back meanwhile is left alone too
//! ([`taken_back`]): "as it was before" would put it with somebody nobody says it is.
//!
//! **Sent twice, or late.** The page gives every action a name of its own (`"send"`), kept in the
//! record. The same name again gets the first answer. [`undo_sent`] undoes by that name; when the
//! action hasn't arrived yet it leaves an undone record with the name, so the action that arrives
//! after its own Undo does nothing.
//!
//! A new action only has to call [`recorded`] around its own writes, for one face or for several
//! that belong together (one answer in an open photo; one tile that stands for several copies).
//!
//! An older version of the program ignores the `fix` field: it keeps the row and refuses its Undo.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::decisions_ix;
use super::faces::{self, CONFIRMED_NOW, Kept, Undone};
use super::index::Index;

/// Everything about one face that a person's action can change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub person: Option<i64>,
    pub auto: i64,
    pub grp: Option<i64>,
    pub suggest: Option<i64>,
    pub hidden: i64,
    /// Somebody said "Yes, this is …" about this person.
    pub ok: bool,
    /// The people somebody said it is not.
    pub not: Vec<i64>,
}

/// One face an action changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Changed {
    pub id: i64,
    /// Its model, picture and box ([`decisions_ix::fk`]).
    pub key: String,
    pub was: State,
    pub now: State,
}

/// What one action changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    pub act: String,
    pub faces: Vec<Changed>,
    /// How many faces its Undo left alone (an Undo whose answer got lost is asked again).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Face `id` as it is now, with its key; none when it is gone.
fn state(c: &Connection, id: i64) -> rusqlite::Result<Option<(String, State)>> {
    let found = c
        .prepare_cached(&format!("SELECT model, thumb, x, y, w, h, person, auto, grp, suggest, hidden, {CONFIRMED_NOW} FROM faces WHERE id = ?1"))?
        .query_row([id], |r| {
            let (model, thumb): (String, String) = (r.get(0)?, r.get(1)?);
            let key = decisions_ix::fk(&model, &thumb, [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?]);
            let s =
                State { person: r.get(6)?, auto: r.get(7)?, grp: r.get(8)?, suggest: r.get(9)?, hidden: r.get(10)?, ok: r.get(11)?, not: Vec::new() };
            Ok((key, s))
        })
        .optional()?;
    let Some((key, mut s)) = found else { return Ok(None) };
    s.not = c
        .prepare_cached("SELECT person FROM face_not WHERE face = ?1 ORDER BY person")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some((key, s)))
}

/// Who does what, for [`recorded`].
pub struct Action<'a> {
    pub user: &'a str,
    /// Whose page it was done on (0: nobody's).
    pub person: i64,
    pub act: &'a str,
    /// The page's name for it ("" without one).
    pub send: &'a str,
}

/// What [`recorded`] did.
#[derive(Debug, Default)]
pub struct Recorded {
    /// Undone before it arrived: nothing was changed.
    pub undone: bool,
    /// The person the faces went to, if any.
    pub to: Option<i64>,
    /// The faces that really changed.
    pub faces: Vec<i64>,
    /// The record for Undo; none when nothing changed.
    pub record: Option<i64>,
}

/// `user`'s record of the action the page named `send`: (id, undone, kept).
pub(super) fn sent(c: &Connection, user: &str, send: &str) -> rusqlite::Result<Option<(i64, bool, Kept)>> {
    if send.is_empty() {
        return Ok(None);
    }
    let row: Option<(i64, bool, String)> = c
        .query_row(
            "SELECT id, undone, kept FROM merges WHERE user = ?1 AND instr(kept, ?2) > 0 AND json_valid(kept) AND json_extract(kept, '$.send') = ?2 ORDER BY id DESC LIMIT 1",
            params![user, send],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    row.map(|(id, undone, k)| Ok((id, undone, faces::kept(&k)?))).transpose()
}

/// Runs `change` on faces `ids` and records what it changed about them; all of it is kept, or
/// none. `change` puts a person it makes in [`Kept::made`], and writes its own decision lines.
pub fn recorded<T>(ix: &Index, a: &Action, ids: &[i64], change: impl FnOnce(&mut Kept) -> rusqlite::Result<T>) -> rusqlite::Result<Recorded> {
    let c = ix.conn();
    faces::atomic(ix, "recorded", || {
        if let Some((id, undone, k)) = sent(c, a.user, a.send)? {
            if undone {
                return Ok(Recorded { undone, ..Default::default() });
            }
            let list = k.fix.unwrap_or_default().faces;
            let to = list.iter().find_map(|f| f.now.person);
            return Ok(Recorded { undone, to, faces: list.iter().map(|f| f.id).collect(), record: Some(id) });
        }
        faces::confirmed_table(c)?;
        let mut seen = HashSet::new();
        let mut before = Vec::new();
        for &id in ids.iter().filter(|id| seen.insert(**id)) {
            if let Some((_, s)) = state(c, id)? {
                before.push((id, s));
            }
        }
        let mut k = Kept { send: a.send.into(), ..Default::default() };
        change(&mut k)?;
        let mut list = Vec::new();
        for (id, was) in before {
            if let Some((key, now)) = state(c, id)?
                && now != was
            {
                list.push(Changed { id, key, was, now });
            }
        }
        let faces: Vec<i64> = list.iter().map(|f| f.id).collect();
        let to = list.iter().find_map(|f| f.now.person);
        let record = if faces.is_empty() {
            None
        } else {
            k.fix = Some(Fix { act: a.act.into(), faces: list, left: 0 });
            Some(faces::record(c, a.user, a.person, &k)?)
        };
        Ok(Recorded { undone: false, to, faces, record })
    })
}

/// How [`undo_sent`] went for one action.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UndoneSent {
    pub back: usize,
    pub left: usize,
    /// It hadn't arrived: it won't be done when it does.
    pub early: usize,
}

/// Undoes the actions `user`'s page named `sends` (the parts of one press), last part first. One
/// undone already counts as done.
pub fn undo_sent(ix: &Index, user: &str, sends: &[String]) -> rusqlite::Result<UndoneSent> {
    let c = ix.conn();
    faces::atomic(ix, "undo_sent", || {
        let mut out = UndoneSent::default();
        for send in sends.iter().rev() {
            match sent(c, user, send)? {
                None => {
                    let id = faces::record(c, user, 0, &Kept { send: send.clone(), ..Default::default() })?;
                    c.execute("UPDATE merges SET undone = 1 WHERE id = ?1", [id])?;
                    out.early += 1;
                }
                Some((_, true, k)) => {
                    let f = k.fix.unwrap_or_default();
                    out.back += f.faces.len() - f.left.min(f.faces.len());
                    out.left += f.left;
                }
                Some((id, false, _)) => {
                    let n = faces::undo_told(ix, user, id)?.1;
                    out.back += n.back;
                    out.left += n.left;
                }
            }
        }
        Ok(out)
    })
}

/// The faces that records after `id`, by anybody and not undone, changed: somebody decided about
/// them since, even where they look the same again.
pub(super) fn changed_since(c: &Connection, id: i64) -> rusqlite::Result<HashSet<i64>> {
    let mut out = HashSet::new();
    let mut st = c.prepare("SELECT kept FROM merges WHERE id > ?1 AND undone = 0")?;
    for r in st.query_map([id], |r| r.get::<_, String>(0))? {
        let k = faces::kept(&r?)?;
        out.extend(k.faces.iter().map(|f| f.0));
        out.extend(k.no.iter().map(|f| f.0));
        out.extend(k.fix.iter().flat_map(|f| &f.faces).map(|f| f.id));
    }
    Ok(out)
}

/// The faces that earlier records put with somebody and that were undone while record `id` stood, as
/// (face, that person). Sam's face goes to Bo with a merge, somebody hides it, the merge is undone:
/// that leaves the hidden face out, and to put it with Bo again would be wrong ever after. A record
/// undone by a version that didn't note when ([`Kept::upto`]) counts too.
fn taken_back(c: &Connection, id: i64) -> rusqlite::Result<HashSet<(i64, i64)>> {
    let mut out = HashSet::new();
    let mut st = c.prepare(
        "SELECT person, kept FROM merges WHERE id < ?1 AND undone = 1 AND json_valid(kept) AND COALESCE(json_extract(kept, '$.upto'), ?1) >= ?1",
    )?;
    for r in st.query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (p, k) = r?;
        let k = faces::kept(&k)?;
        out.extend(k.faces.iter().filter(|f| f.1 != Some(p)).map(|f| (f.0, p)));
        let fixed = k.fix.iter().flat_map(|f| &f.faces).filter(|f| f.now.person != f.was.person);
        out.extend(fixed.filter_map(|f| Some((f.id, f.now.person?))));
    }
    Ok(out)
}

/// Marks record `id` as undone, with the newest record there is now ([`Kept::upto`]).
pub(super) fn mark_undone(c: &Connection, id: i64) -> rusqlite::Result<()> {
    c.execute("UPDATE merges SET undone = 1, kept = json_set(kept, '$.upto', (SELECT MAX(id) FROM merges)) WHERE id = ?1", [id]).map(|_| ())
}

/// Whether the face is still as the action left it. Its group and who it is offered to are the
/// grouping's own work and may have changed.
fn untouched(key: &str, cur: &State, f: &Changed) -> bool {
    key == f.key && (cur.person, cur.auto, cur.hidden, cur.ok) == (f.now.person, f.now.auto, f.now.hidden, f.now.ok)
}

fn person_exists(c: &Connection, p: i64) -> rusqlite::Result<bool> {
    Ok(c.prepare_cached("SELECT 1 FROM people WHERE id = ?1")?.query_row([p], |_| Ok(())).optional()?.is_some())
}

/// Puts face `f.id` back as it was. `not` rows: only the ones the action itself added or took away.
fn put_back(c: &Connection, f: &Changed) -> rusqlite::Result<()> {
    for p in f.now.not.iter().filter(|p| !f.was.not.contains(p)) {
        c.execute("DELETE FROM face_not WHERE face = ?1 AND person = ?2", params![f.id, p])?;
    }
    for p in f.was.not.iter().filter(|p| !f.now.not.contains(p)) {
        c.execute("INSERT OR IGNORE INTO face_not(face, person) VALUES(?1, ?2)", params![f.id, p])?;
    }
    let w = &f.was;
    c.execute(
        "UPDATE faces SET person = ?2, auto = ?3, grp = ?4, suggest = ?5, hidden = ?6 WHERE id = ?1",
        params![f.id, w.person, w.auto, w.grp, w.suggest, w.hidden],
    )?;
    c.execute("DELETE FROM face_confirmed WHERE face = ?1", [f.id])?;
    if w.ok {
        c.execute("INSERT INTO face_confirmed(face, person) VALUES(?1, ?2)", params![f.id, w.person])?;
    }
    Ok(())
}

/// Deletes person `p` that a recorded move made, once Undo leaves nobody in it.
fn drop_made(c: &Connection, p: i64) -> rusqlite::Result<()> {
    if c.query_row("SELECT 1 FROM faces WHERE person = ?1 LIMIT 1", [p], |_| Ok(())).optional()?.is_some() {
        return Ok(());
    }
    // Made by this action, or by another part of it that is undone already (many faces go in parts).
    let made: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM merges WHERE undone = 1 AND json_valid(kept) AND json_extract(kept, '$.fix') IS NOT NULL
                       AND json_extract(kept, '$.made') = ?1)",
        [p],
        |r| r.get(0),
    )?;
    if made {
        c.execute("DELETE FROM person_names WHERE person = ?1", [p])?;
        c.execute("DELETE FROM face_not WHERE person = ?1", [p])?;
        c.execute("DELETE FROM people WHERE id = ?1", [p])?;
    }
    Ok(())
}

/// Takes back record `id` (its `fix`), in the caller's savepoint. How many faces are as before
/// again, and how many were left alone. Nothing to take back: nothing is changed.
pub(super) fn undo(c: &Connection, user: &str, id: i64, fix: &Fix) -> rusqlite::Result<Undone> {
    faces::confirmed_table(c)?;
    let since = changed_since(c, id)?;
    let taken = taken_back(c, id)?;
    let mut back = Vec::new();
    let mut to = HashSet::new();
    for f in &fix.faces {
        let Some((key, cur)) = state(c, f.id)? else { continue };
        if since.contains(&f.id) || !untouched(&key, &cur, f) {
            continue;
        }
        if let Some(p) = f.was.person
            && (!person_exists(c, p)? || f.now.person != f.was.person && taken.contains(&(f.id, p)))
        {
            continue;
        }
        put_back(c, f)?;
        back.push(f.id);
        to.extend(f.now.person);
    }
    let left = fix.faces.len() - back.len();
    if back.is_empty() {
        return Ok(Undone { back: 0, left });
    }
    c.execute("UPDATE merges SET kept = json_set(kept, '$.fix.left', ?2) WHERE id = ?1", params![id, left as i64])?;
    mark_undone(c, id)?;
    for &p in &to {
        drop_made(c, p)?;
    }
    super::same_faces::regather(c)?;
    decisions_ix::note_faces(c, &back, user)?;
    for p in to {
        decisions_ix::note_names(c, p, user)?;
    }
    Ok(Undone { back: back.len(), left })
}
