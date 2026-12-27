//! What another account named stays as it is.
//!
//! Accounts that have the same picture share its faces, but each gives its own names. So before one
//! account hides faces, takes them out, joins two people or undoes that, this is asked:
//! - a face is *theirs* when its person has a name by another account that has the picture too
//!   ([`theirs`]): it is left alone and counted. Whoever named the person themselves may still take a
//!   wrong face out, move it or say of picked faces that they are none: otherwise two accounts that
//!   named the same person could neither of them correct her;
//! - two people stay two when another account gave them different names and has a picture of the one
//!   that would go ([`both_named`]);
//! - an Undo leaves a face with a person that another account named since ([`named_since`]).
//!
//! Asked inside the index lock and the action's own savepoint. Without a sign-in, or when nobody else
//! has named anybody, that is one look at `person_names`.
//!
//! A picture is an account's when it lies in its own space now, under the face's picture key or with
//! the same content (an edited copy). Not known here: a picture in that account's Bin, and one it only
//! sees in a shared drive or folder.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use super::faces::Kept;

/// The person face ?1 is with and each account but ?2 that named them and has the picture.
/// `+`: a comparison that the indexes on `photos` can serve (`faces.thumb` is a TEXT column, the key an
/// expression), and never a walk through all of an account's paths.
pub(super) const WHOSE: &str = "SELECT f.person, n.user FROM faces f JOIN person_names n ON n.person = f.person
    WHERE f.id = ?1 AND n.user != ?2 AND n.name != ''
    AND (EXISTS(SELECT 1 FROM photos p WHERE COALESCE(p.thumb, p.hash) = +f.thumb AND +p.path > n.user || '/' AND +p.path < n.user || '0')
      OR EXISTS(SELECT 1 FROM photos p WHERE p.hash = f.hash AND +p.path > n.user || '/' AND +p.path < n.user || '0'))";

/// Whether any account but `me` named anybody. Without a sign-in there are no others.
fn any(c: &Connection, me: &str) -> rusqlite::Result<bool> {
    Ok(!me.is_empty() && c.prepare_cached("SELECT EXISTS(SELECT 1 FROM person_names WHERE user != ?1)")?.query_row([me], |r| r.get(0))?)
}

fn whose(c: &Connection, me: &str, face: i64) -> rusqlite::Result<Vec<(i64, String)>> {
    c.prepare_cached(WHOSE)?.query_map(params![face, me], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
}

fn name_of(c: &Connection, p: i64, user: &str) -> rusqlite::Result<Option<String>> {
    c.prepare_cached("SELECT name FROM person_names WHERE person = ?1 AND user = ?2")?.query_row(params![p, user], |r| r.get(0)).optional()
}

/// Which of the faces `ids` are another account's, for `me`. `person`: only faces with them (0: with
/// anybody). `correct`: faces of a person `me` named are not (taking a wrong one out, "Not a face").
pub(super) fn theirs(c: &Connection, me: &str, person: i64, correct: bool, ids: &[i64]) -> rusqlite::Result<HashSet<i64>> {
    let mut out = HashSet::new();
    if !any(c, me)? {
        return Ok(out);
    }
    let mut mine: HashMap<i64, bool> = HashMap::new();
    for &id in ids {
        let Some((p, _)) = whose(c, me, id)?.into_iter().next().filter(|w| person == 0 || w.0 == person) else { continue };
        if correct {
            if let std::collections::hash_map::Entry::Vacant(e) = mine.entry(p) {
                e.insert(name_of(c, p, me)?.is_some());
            }
            if mine[&p] {
                continue;
            }
        }
        out.insert(id);
    }
    Ok(out)
}

/// Whether joining `from` into `into` would change what another account calls a face in its pictures: it
/// gave the two different names (capitals and spaces aside) and has a picture of `from`, whose name goes.
/// Without one it sees no difference. Names given while there was no sign-in are nobody's.
pub(super) fn both_named(c: &Connection, me: &str, from: i64, into: i64) -> rusqlite::Result<bool> {
    if me.is_empty() {
        return Ok(false);
    }
    let mut st = c.prepare_cached(
        "SELECT x.user, x.name, y.name FROM person_names x JOIN person_names y ON y.user = x.user AND y.person = ?2
         WHERE x.person = ?1 AND x.user NOT IN (?3, '') AND x.name != '' AND y.name != ''",
    )?;
    for r in st.query_map(params![from, into, me], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
        let (user, x, y) = r?;
        if x.trim().to_lowercase() != y.trim().to_lowercase() && has_picture_of(c, me, &user, from)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether account `user`, who named person `p`, has a picture with one of their faces.
fn has_picture_of(c: &Connection, me: &str, user: &str, p: i64) -> rusqlite::Result<bool> {
    let mut st = c.prepare_cached("SELECT id FROM faces WHERE person = ?1")?;
    for id in st.query_map([p], |r| r.get(0))? {
        if whose(c, me, id?)?.iter().any(|w| w.1 == user) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// For the record of `me`'s action `k` (a merge into `p`, or a fix): who had named the people its
/// faces are with now.
pub(super) fn at_record(c: &Connection, me: &str, p: i64, k: &Kept) -> rusqlite::Result<Option<Vec<(i64, String)>>> {
    if me.is_empty() {
        return Ok(None);
    }
    let mut out = Vec::new();
    if any(c, me)? {
        let mut people: Vec<i64> = match &k.fix {
            Some(f) => f.faces.iter().filter_map(|f| f.now.person).collect(),
            None => vec![p],
        };
        people.sort_unstable();
        people.dedup();
        let mut st = c.prepare_cached("SELECT person, user FROM person_names WHERE person = ?1 AND user != ?2 ORDER BY user")?;
        for q in people {
            for r in st.query_map(params![q, me], |r| Ok((r.get(0)?, r.get(1)?)))? {
                out.push(r?);
            }
        }
    }
    Ok(Some(out))
}

/// Of the faces `ids`, those with a person that another account named after the record that noted
/// `others`. None in a record from before that was noted: such an Undo is what it was.
pub(super) fn named_since(
    c: &Connection,
    me: &str,
    others: Option<&[(i64, String)]>,
    ids: impl Iterator<Item = i64>,
) -> rusqlite::Result<HashSet<i64>> {
    let mut out = HashSet::new();
    let Some(others) = others else { return Ok(out) };
    if any(c, me)? {
        for id in ids {
            if whose(c, me, id)?.iter().any(|w| !others.contains(w)) {
                out.insert(id);
            }
        }
    }
    Ok(out)
}

/// An Undo of `me`'s merge into `p` gives the names back that came along (`k.names`, `k.took`). What
/// another account called them since goes back with them: (person, account, name).
pub(super) fn names_back(c: &Connection, me: &str, p: i64, k: &Kept) -> rusqlite::Result<Vec<(i64, String, String)>> {
    let mut out = k.names.clone();
    for u in k.took.iter().filter(|u| *u != me) {
        let came = k.names.iter().find(|n| n.1 == *u).map(|n| &n.2);
        if let Some(now) = name_of(c, p, u)?.filter(|now| Some(now) != came) {
            out.iter_mut().filter(|n| n.1 == *u).for_each(|n| n.2.clone_from(&now));
        }
    }
    Ok(out)
}

/// Whether account `user` still needs its name for `p` after that Undo: one of its faces stays there
/// (`stay`: left by the Undo, or decided about since).
pub(super) fn still_named<'a>(c: &Connection, me: &str, user: &str, p: i64, stay: impl Iterator<Item = &'a i64>) -> rusqlite::Result<bool> {
    if user == me {
        return Ok(false);
    }
    for id in stay {
        if whose(c, me, *id)?.iter().any(|w| w.0 == p && w.1 == user) {
            return Ok(true);
        }
    }
    Ok(false)
}
