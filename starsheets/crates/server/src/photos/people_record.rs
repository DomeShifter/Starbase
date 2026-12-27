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
//! earlier person came only from a change that somebody asked to undo is left alone too
//! ([`unfounded`]): "as it was before" would put it with somebody nobody says it is.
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

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::decisions_ix;
use super::faces::{self, CONFIRMED_NOW, Kept, Undone};
use super::index::Index;
use super::others;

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
pub(super) fn state(c: &Connection, id: i64) -> rusqlite::Result<Option<(String, State)>> {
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
    /// About a whole person, no faces picked: never a correction (others.rs).
    pub whole: bool,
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
    /// Faces left alone because another account named their person (others.rs).
    pub theirs: usize,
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
/// none. `change` puts a person it makes in [`Kept::made`], and writes its own decision lines. It gets
/// the faces it may change: those another account named are taken out here, for every action.
pub fn recorded<T>(ix: &Index, a: &Action, ids: &[i64], change: impl FnOnce(&mut Kept, &[i64]) -> rusqlite::Result<T>) -> rusqlite::Result<Recorded> {
    let c = ix.conn();
    // A Yes takes no face away. Taking out, moving and "Not a face" are corrections for whoever named
    // the person: they say something about the face. Hide is about the list, and stays closed, and so
    // does "Not a face" on a whole person.
    let theirs = |ids: &[i64]| match a.act {
        "confirm" => Ok(HashSet::new()),
        act => others::theirs(c, a.user, a.person, matches!(act, "remove" | "notface") && !a.whole, ids),
    };
    faces::atomic(ix, "recorded", || {
        if let Some((id, undone, k)) = sent(c, a.user, a.send)? {
            if undone {
                return Ok(Recorded { undone, ..Default::default() });
            }
            let list = k.fix.unwrap_or_default().faces;
            let to = list.iter().find_map(|f| f.now.person);
            // Counted again, so that the answer is the one that got lost.
            let done: HashSet<i64> = list.iter().map(|f| f.id).collect();
            let rest: Vec<i64> = ids.iter().copied().filter(|i| !done.contains(i)).collect();
            let theirs = theirs(&rest)?.len();
            return Ok(Recorded { undone, to, faces: list.iter().map(|f| f.id).collect(), record: Some(id), theirs });
        }
        faces::confirmed_table(c)?;
        let theirs = theirs(ids)?;
        let ids: Vec<i64> = ids.iter().copied().filter(|i| !theirs.contains(i)).collect();
        let mut seen = HashSet::new();
        let mut before = Vec::new();
        for &id in ids.iter().filter(|id| seen.insert(**id)) {
            if let Some((_, s)) = state(c, id)? {
                before.push((id, s));
            }
        }
        let mut k = Kept { send: a.send.into(), ..Default::default() };
        change(&mut k, &ids)?;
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
            Some(faces::record(c, a.user, a.person, &mut k)?)
        };
        Ok(Recorded { undone: false, to, faces, record, theirs: theirs.len() })
    })
}

/// How [`undo_sent`] went for one action.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UndoneSent {
    pub back: usize,
    pub left: usize,
    /// It hadn't arrived: it won't be done when it does.
    pub early: usize,
    /// Of `left`: a "Yes" that stays ([`Undone::yes`]).
    pub yes: usize,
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
                    let id = faces::record(c, user, 0, &mut Kept { send: send.clone(), ..Default::default() })?;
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
                    out.yes += n.yes;
                }
            }
        }
        Ok(out)
    })
}

/// The faces that records after `id`, by anybody and not undone, changed: somebody decided about
/// them since, even where they look the same again. Also those an Undo left as the record had made them.
pub(super) fn changed_since(c: &Connection, id: i64) -> rusqlite::Result<HashSet<i64>> {
    let mut out = HashSet::new();
    let mut st = c.prepare("SELECT undone, kept FROM merges WHERE id > ?1 AND (undone = 0 OR instr(kept, '\"stayed\":[') > 0)")?;
    for r in st.query_map([id], |r| Ok((r.get::<_, bool>(0)?, r.get::<_, String>(1)?)))? {
        let (undone, json) = r?;
        let k = faces::kept(&json)?;
        if undone {
            out.extend(k.stayed.into_iter().flatten());
            continue;
        }
        out.extend(k.faces.iter().map(|f| f.0));
        out.extend(k.no.iter().map(|f| f.0));
        out.extend(k.fix.iter().flat_map(|f| &f.faces).map(|f| f.id));
    }
    Ok(out)
}

/// Of the faces `want` (number, person), which record `id` found given by hand to that person: those
/// nobody's word stands for any more. Sam's face goes to Bo with a merge, somebody hides it, the
/// merge is undone (or somebody asked for that and was refused): to put the face with Bo again would
/// make it an example of Bo for ever, and nobody says that it is Bo.
///
/// Goes back through the records about each face, newest first, to the newest word: a record that
/// nobody asked to undo. One that somebody did is no word; the face was where it put it all the same
/// if it was left there ([`Kept::stayed`]). When a record left the face with somebody else than the
/// next one found it with, it was given by hand in between without a record (a name for a group).
pub(super) fn unfounded(c: &Connection, id: i64, want: &[(i64, i64)]) -> rusqlite::Result<HashSet<i64>> {
    no_word(c, id, want, true)
}

/// Of the faces `want` (number, person), which record `id` found as the computer's guess: those
/// whose "Yes, this is …" nobody says any more. Somebody asked it back, was refused as the face had
/// changed, and now that change is undone: the guess comes back without the Yes.
pub(super) fn yes_taken_back(c: &Connection, id: i64, want: &[(i64, i64)]) -> rusqlite::Result<HashSet<i64>> {
    no_word(c, id, want, false)
}

/// [`unfounded`] (`by_hand`) and [`yes_taken_back`].
fn no_word(c: &Connection, id: i64, want: &[(i64, i64)], by_hand: bool) -> rusqlite::Result<HashSet<i64>> {
    struct Back {
        key: String,
        person: i64,
        /// Who it was with by hand, as the record after the ones still to read found it.
        found: Option<i64>,
        /// A record that gave its "Yes" was asked back.
        yes_back: bool,
    }
    let mut open: HashMap<i64, Back> = HashMap::new();
    for &(face, person) in want {
        if let Some((key, _)) = state(c, face)? {
            open.insert(face, Back { key, person, found: by_hand.then_some(person), yes_back: false });
        }
    }
    let mut out = HashSet::new();
    let mut st = c.prepare("SELECT person, undone, kept FROM merges WHERE id < ?1 AND json_valid(kept) ORDER BY id DESC")?;
    let mut rows = st.query([id])?;
    while !open.is_empty()
        && let Some(r) = rows.next()?
    {
        let (into, undone, k) = (r.get::<_, i64>(0)?, r.get::<_, bool>(1)?, faces::kept(&r.get::<_, String>(2)?)?);
        // Of each face: number, key, with whom by hand before and after, who the record says it is, and
        // whether it gave the "Yes".
        let hand = |p: Option<i64>, auto: i64| p.filter(|_| auto == 0);
        let merged = k.faces.iter().map(|f| (f.0, None, hand(f.1, f.2), Some(into), Some(into), false));
        let no = k.no.iter().map(|f| (f.0, None, None, None, None, false));
        let fixed = k.fix.iter().flat_map(|f| &f.faces).map(|f| {
            let now = hand(f.now.person, f.now.auto);
            (f.id, Some(&f.key), hand(f.was.person, f.was.auto), now, now.or(f.now.person.filter(|_| f.now.ok)), f.now.ok && !f.was.ok)
        });
        for (n, key, was, now, says, yes) in merged.chain(no).chain(fixed) {
            let Some(b) = open.get_mut(&n).filter(|b| key.is_none_or(|k| *k == b.key)) else { continue };
            // An older version didn't note what its Undo left.
            let there = k.stayed.as_ref().map_or(!undone || b.found == now, |s| s.contains(&n));
            if !there {
                continue;
            }
            let word = if now != b.found {
                b.found
            } else if undone || k.stayed.is_some() {
                b.found = was;
                b.yes_back |= yes;
                continue;
            } else {
                says
            };
            if word != Some(b.person) && (by_hand || b.yes_back) {
                out.insert(n);
            }
            open.remove(&n);
        }
    }
    // Before all records: by hand, or it was the computer's guess. A "Yes" from before there were
    // records stands: nobody can have asked it back.
    out.extend(open.iter().filter(|(_, b)| b.found != Some(b.person) && (by_hand || b.yes_back)).map(|(n, _)| *n));
    Ok(out)
}

/// Face `old` goes on as face `new`: its photo was edited. The records about it are about the new
/// one from now on, for Undo and for [`unfounded`]. Called while `old` is still there.
pub(super) fn keep_up(c: &Connection, old: i64, new: i64) -> rusqlite::Result<()> {
    let (Some((was, _)), Some((key, _))) = (state(c, old)?, state(c, new)?) else { return Ok(()) };
    let mut st = c.prepare_cached("SELECT id, kept FROM merges WHERE instr(kept, ?1) > 0 AND json_valid(kept)")?;
    let rows: Vec<(i64, String)> = st.query_map([old.to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (id, json) in rows {
        let Ok(mut k) = faces::kept(&json) else { continue };
        let before = k.clone();
        let numbers = k.faces.iter_mut().map(|f| &mut f.0).chain(k.no.iter_mut().map(|f| &mut f.0));
        let numbers = numbers.chain(k.face_not.iter_mut().map(|f| &mut f.0)).chain(k.open.iter_mut().map(|f| &mut f.0));
        numbers.filter(|n| **n == old).for_each(|n| *n = new);
        if let Some(s) = k.stayed.as_mut().filter(|s| s.contains(&old)) {
            s.remove(&old);
            s.insert(new);
        }
        for f in k.fix.iter_mut().flat_map(|f| &mut f.faces).filter(|f| f.id == old && f.key == was) {
            (f.id, f.key) = (new, key.clone());
        }
        if k != before {
            c.execute("UPDATE merges SET kept = ?2 WHERE id = ?1", params![id, faces::kept_json(&k)?])?;
        }
    }
    Ok(())
}

/// Notes that somebody asked to undo record `id`, whether that did anything (then faces are only
/// offered from here on, as after any answer), and the faces it left where they are.
pub(super) fn mark_asked(c: &Connection, id: i64, undone: bool, stayed: &HashSet<i64>) -> rusqlite::Result<()> {
    if undone {
        super::same_faces::answered(c)?;
    }
    c.execute(
        "UPDATE merges SET undone = MAX(undone, ?2), kept = json_set(kept, '$.stayed', json(?3)) WHERE id = ?1",
        params![id, undone, serde_json::json!(stayed).to_string()],
    )
    .map(|_| ())
}

/// Whether the face is still as the action left it. Its group and who it is offered to are the
/// grouping's own work and may have changed.
fn untouched(key: &str, cur: &State, f: &Changed) -> bool {
    key == f.key && (cur.person, cur.auto, cur.hidden, cur.ok) == (f.now.person, f.now.auto, f.now.hidden, f.now.ok)
}

fn person_exists(c: &Connection, p: i64) -> rusqlite::Result<bool> {
    Ok(c.prepare_cached("SELECT 1 FROM people WHERE id = ?1")?.query_row([p], |_| Ok(())).optional()?.is_some())
}

/// Puts face `f.id` back as it was, its "Yes" only with `yes`. `not` rows: only the ones the action
/// itself added or took away.
fn put_back(c: &Connection, f: &Changed, yes: bool) -> rusqlite::Result<()> {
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
    if w.ok && yes {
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
/// `others`: [`Kept::others`].
pub(super) fn undo(c: &Connection, user: &str, id: i64, fix: &Fix, others: Option<&[(i64, String)]>) -> rusqlite::Result<Undone> {
    faces::confirmed_table(c)?;
    let mut since = changed_since(c, id)?;
    let leaves = fix.faces.iter().filter(|f| f.was.person != f.now.person).map(|f| f.id);
    since.extend(others::named_since(c, user, others, leaves)?);
    let hand: Vec<(i64, i64)> = fix.faces.iter().filter(|f| f.was.auto == 0).filter_map(|f| Some((f.id, f.was.person?))).collect();
    let nobodys = unfounded(c, id, &hand)?;
    let guesses: Vec<(i64, i64)> = fix.faces.iter().filter(|f| f.was.auto != 0 && f.was.ok).filter_map(|f| Some((f.id, f.was.person?))).collect();
    let no_yes = yes_taken_back(c, id, &guesses)?;
    let (mut back, mut stayed, mut yes) = (Vec::new(), HashSet::new(), 0);
    let mut to = HashSet::new();
    for f in &fix.faces {
        stayed.insert(f.id);
        let Some((key, cur)) = state(c, f.id)? else { continue };
        if since.contains(&f.id) || !untouched(&key, &cur, f) {
            continue;
        }
        if let Some(p) = f.was.person {
            // Gone, or "not Sam" since, when Sam was merged into them.
            if !person_exists(c, p)? || cur.not.contains(&p) && !f.now.not.contains(&p) {
                continue;
            }
            if nobodys.contains(&f.id) {
                yes += usize::from(f.now.person == f.was.person);
                continue;
            }
        }
        put_back(c, f, !no_yes.contains(&f.id))?;
        stayed.remove(&f.id);
        back.push(f.id);
        to.extend(f.now.person);
    }
    let left = fix.faces.len() - back.len();
    if back.is_empty() {
        mark_asked(c, id, false, &stayed)?;
        return Ok(Undone { back: 0, left, yes });
    }
    c.execute("UPDATE merges SET kept = json_set(kept, '$.fix.left', ?2) WHERE id = ?1", params![id, left as i64])?;
    mark_asked(c, id, true, &stayed)?;
    for &p in &to {
        drop_made(c, p)?;
    }
    super::same_faces::regather(c)?;
    decisions_ix::note_faces(c, &back, user)?;
    for p in to {
        decisions_ix::note_names(c, p, user)?;
    }
    Ok(Undone { back: back.len(), left, yes })
}
