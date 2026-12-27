//! Card 332 S6b-2: the decisions file's lines the index lacks come into the index ([`take_in`],
//! `applied = 0`) and their choices into the People tables ([`apply_batch`]). Both run in batches
//! of [`BATCH`] under the index lock, which the sync thread lets go between batches (a People
//! request never waits for a whole file). The value applied is always the key's newest line by
//! `(at, id)` across every line the index holds ([`super::decisions::heads`]), never the last one
//! read. A key whose choice can't be applied yet (its face isn't there now) keeps waiting
//! (`applied = 0`, so no writer notes the tables' older value over it) and is tried each round.
//! A wrongly typed value is never applied (r1031: no free text under a key without an account).
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::Value;

use super::decisions::Line;
use super::decisions_ix as dx;

/// Lines taken in, or keys applied, per hold of the index lock.
pub const BATCH: usize = 1_000;

/// Puts the file's lines into the index as taken in and not applied; ids there already are left
/// as they are. The number new.
pub fn take_in(c: &Connection, lines: &[Line]) -> rusqlite::Result<usize> {
    let tx = c.unchecked_transaction()?;
    let mut n = 0;
    for l in lines {
        let json = serde_json::to_string(l).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        n += tx.execute("INSERT OR IGNORE INTO decision_line(id, k, line, in_file, applied) VALUES(?1, ?2, ?3, 1, 0)", params![l.id, l.k, json])?;
    }
    tx.commit()?;
    Ok(n)
}

/// Applies up to `n` waiting keys after `after` (in key order), all in one transaction. The last
/// key looked at (the next batch starts after it), `None` when none is left. `parked = false`
/// leaves out keys parked for a face that isn't there (`decision_wait`; `arrived` applies them as
/// the face comes), an `alias:X` whose `face:X` is parked, and a `reset:faces` that clears a
/// parked key (it would apply every key it clears again): a plain round never rescans them all.
pub fn apply_batch(c: &Connection, after: &str, n: usize, parked: bool) -> rusqlite::Result<Option<String>> {
    let keys: Vec<String> = c
        .prepare_cached(
            "SELECT DISTINCT d.k FROM decision_line d WHERE d.applied = 0 AND d.k > ?1 AND (?3 OR (
                 NOT EXISTS(SELECT 1 FROM decision_wait w WHERE w.k = d.k)
                 AND NOT (d.k LIKE 'alias:%' AND EXISTS(SELECT 1 FROM decision_wait w WHERE w.k = 'face:' || substr(d.k, 7)))
                 AND NOT (d.k = 'reset:faces'
                     AND EXISTS(SELECT 1 FROM decision_line x WHERE x.id IN (SELECT j.value FROM json_each(d.line, '$.v.clears') j)
                                AND EXISTS(SELECT 1 FROM decision_wait w WHERE w.k = x.k)))))
             ORDER BY d.k LIMIT ?2",
        )?
        .query_map(params![after, i64::try_from(n).unwrap_or(-1), parked], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    #[cfg(test)]
    TRIED.with(|t| t.borrow_mut().extend(keys.iter().cloned()));
    let Some(last) = keys.last().cloned() else { return Ok(None) };
    let tx = c.unchecked_transaction()?;
    // An answer only offers faces from then on (card 653). In an index made again from nothing and
    // not filled yet, the file's names are no answers: they come as in a first scan. But once
    // somebody answered in it, a name that changes a face already there may not pull in others.
    let answer = super::same_faces::first_scan_done(&tx)? || super::same_faces::any_answer(&tx)?;
    for k in &keys {
        let mut done = true;
        if k == "reset:faces" {
            // The keys whose lines a reset clears hold their value without them now (mostly none).
            let cleared: Vec<String> = tx
                .prepare(
                    "SELECT DISTINCT d.k FROM decision_line d WHERE d.id IN (SELECT j.value FROM decision_line r,
                     json_each(r.line, '$.v.clears') j WHERE r.k = 'reset:faces' AND r.applied = 0)",
                )?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for ck in cleared {
                done &= apply_key(&tx, &ck, answer)?;
            }
        } else {
            done = apply_key(&tx, k, answer)?;
        }
        if done {
            tx.execute("UPDATE decision_line SET applied = 1 WHERE k = ?1 AND applied = 0", [k])?;
        }
    }
    tx.commit()?;
    Ok(Some(last))
}

#[cfg(test)]
thread_local! {
    /// `true` = [`arrived`] fails after applying (tests: the caller's savepoint must undo it all).
    pub static ARRIVE_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Every key [`apply_batch`] tried on this thread (tests: what a round rescans).
    pub static TRIED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Card 332 S6b-3: faces of thumbnail `thumb` just came into the index (`faces::keep`,
/// `faces::add_new`, inside their savepoint): the choices taken in from the file that wait under
/// that thumbnail (`decision_wait`) and still wait to be applied go into the tables now, with
/// the same code and the same newest-wins value a sync round uses (so this is never more than
/// the next round would do, only sooner). A choice whose face still isn't found keeps waiting;
/// a key with nothing left to apply is left alone. The number applied.
pub fn arrived(c: &Connection, thumb: &str) -> rusqlite::Result<usize> {
    let keys: Vec<String> = c
        .prepare_cached(
            "SELECT w.k FROM decision_wait w WHERE w.thumb = ?1
             AND EXISTS(SELECT 1 FROM decision_line d WHERE d.k = w.k AND d.applied = 0) ORDER BY w.k",
        )?
        .query_map([thumb], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    // While an index made again from nothing is being filled every photo brings its names along: that
    // is no answer, or most of the library would become questions (card 653). What somebody's own
    // answer meanwhile guards stays guarded: that note only moves with another answer.
    let answer = super::same_faces::first_scan_done(c)?;
    let mut n = 0;
    for k in keys {
        if apply_key(c, &k, answer)? {
            c.execute("UPDATE decision_line SET applied = 1 WHERE k = ?1 AND applied = 0", [&k])?; // s6b3-applied
            // An `alias:X` applies exactly what `face:X` does (`apply_key`): done now too, so it
            // never reads "not applied" (and holds the restoring notice up) after its face came.
            if let Some(rest) = k.strip_prefix("face:") {
                c.execute("UPDATE decision_line SET applied = 1 WHERE k = ?1 AND applied = 0", [format!("alias:{rest}")])?; // s7-alias-done
            }
            n += 1;
        }
    }
    #[cfg(test)]
    if ARRIVE_FAILS.with(std::cell::Cell::get) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(n)
}

/// A face line's value (`face:<fk>`); `deny_unknown_fields`: nothing else, no text.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FaceV {
    sid: Option<String>,
    #[serde(default)]
    not: Vec<String>,
    #[serde(default)]
    mark: i64,
    #[serde(default)]
    ok: bool,
}

fn hex16(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Puts key `k`'s choice now into the tables. False when it must wait (its face isn't there).
/// `answer`: a choice that changes a face counts as one made now, so that it only offers other
/// faces ([`super::same_faces::answered`]).
fn apply_key(c: &Connection, k: &str, answer: bool) -> rusqlite::Result<bool> {
    let Some((kind, rest)) = k.split_once(':') else { return Ok(true) };
    match kind {
        "face" => {
            if dx::lines(c, k)?.is_empty() {
                return Ok(true);
            }
            let Some(id) = dx::place(c, k)? else { return Ok(false) };
            // The face's own choice: the newest across every `fk` that means it.
            let v = dx::face_value(c, id)?.map_or(Value::Null, |l| l.v);
            let was = super::people_record::state(c, id)?;
            face(c, id, &v)?;
            if answer && super::people_record::state(c, id)? != was {
                super::same_faces::answered(c)?;
            }
            Ok(true)
        }
        // An `fk` that now leads to another face: that face's lines are looked at again.
        "alias" => apply_key(c, &format!("face:{rest}"), answer),
        "name" => {
            let Some((u, s)) = rest.split_once(':').filter(|(u, s)| !u.is_empty() && hex16(s)) else { return Ok(true) };
            match dx::value(c, k)? {
                Value::String(n) if n.chars().count() <= 200 => {
                    let p = person(c, s)?;
                    c.execute(
                        "INSERT INTO person_names(person, user, name) VALUES(?1, ?2, ?3) ON CONFLICT(person, user) DO UPDATE SET name = excluded.name",
                        params![p, u, n],
                    )?;
                }
                Value::Null => {
                    if let Some(p) = known(c, s)? {
                        c.execute("DELETE FROM person_names WHERE person = ?1 AND user = ?2", params![p, u])?;
                    }
                }
                _ => {}
            }
            Ok(true)
        }
        "cover" => {
            let Some((u, s)) = rest.split_once(':').filter(|(u, s)| !u.is_empty() && hex16(s)) else { return Ok(true) };
            match dx::value(c, k)? {
                Value::String(fk) => {
                    let Some(f) = dx::match_fk(c, &fk)? else {
                        dx::park(c, k, &fk)?; // s6c-park: waits for its face, holds the notice up no longer
                        return Ok(false);
                    };
                    c.execute("DELETE FROM decision_wait WHERE k = ?1", [k])?;
                    let p = person(c, s)?;
                    c.execute("INSERT OR REPLACE INTO settings(k, v) VALUES(?1, ?2)", params![format!("cover:{p}:{u}"), f.to_string()])?;
                }
                Value::Null => {
                    if let Some(p) = known(c, s)? {
                        c.execute("DELETE FROM settings WHERE k = ?1", [format!("cover:{p}:{u}")])?;
                    }
                }
                _ => {}
            }
            Ok(true)
        }
        "apart" => {
            let Some((u, (a, b))) = rest.split_once(':').and_then(|(u, ab)| Some((u, ab.split_once(':')?))) else { return Ok(true) };
            match dx::value(c, k)? {
                Value::Bool(true) => {
                    c.execute("INSERT OR IGNORE INTO lookalike_dismissed(user, a, b) VALUES(?1, ?2, ?3)", params![u, a, b])?;
                }
                Value::Null => {
                    c.execute("DELETE FROM lookalike_dismissed WHERE user = ?1 AND a = ?2 AND b = ?3", params![u, a, b])?;
                }
                _ => {}
            }
            Ok(true)
        }
        "keepall" => {
            let Some((u, mark)) = rest.split_once(':').filter(|(_, m)| m.starts_with("x:") || m.starts_with("r:")) else { return Ok(true) };
            let ids: Option<Vec<String>> = match dx::value(c, k)? {
                Value::Null => Some(Vec::new()),
                v => serde_json::from_value(v).ok(),
            };
            if let Some(ids) = ids {
                c.execute("DELETE FROM lookalike_dismissed WHERE user = ?1 AND a = ?2", params![u, mark])?;
                for id in ids {
                    c.execute("INSERT OR IGNORE INTO lookalike_dismissed(user, a, b) VALUES(?1, ?2, ?3)", params![u, mark, id])?;
                }
            }
            Ok(true)
        }
        // A merge's result is in its face and name lines; its record (for Undo) stays index-only.
        _ => Ok(true),
    }
}

/// The person of `sid`, if the index knows it.
fn known(c: &Connection, sid: &str) -> rusqlite::Result<Option<i64>> {
    c.query_row("SELECT person FROM person_sid WHERE sid = ?1", [sid], |r| r.get(0)).optional()
}

/// The person of `sid`: the index's, else a new one (above every id ever used) given that `sid`.
/// A known person whose row went is put back, unnamed.
fn person(c: &Connection, sid: &str) -> rusqlite::Result<i64> {
    if let Some(p) = known(c, sid)? {
        c.execute("INSERT OR IGNORE INTO people(id, name, created) VALUES(?1, '', strftime('%s', 'now'))", [p])?;
        return Ok(p);
    }
    let p = super::faces::new_person(c)?;
    c.execute("INSERT INTO person_sid(person, sid) VALUES(?1, ?2)", params![p, sid])?;
    Ok(p)
}

/// Face `id` takes the choice `v` (`null` = nothing decided: a person someone put there taken
/// off, marks cleared; a matcher's person stays).
fn face(c: &Connection, id: i64, v: &Value) -> rusqlite::Result<()> {
    let f: FaceV = if v.is_null() {
        FaceV { sid: None, not: Vec::new(), mark: 0, ok: false }
    } else {
        match serde_json::from_value(v.clone()) {
            Ok(f) => f,
            Err(_) => return Ok(()),
        }
    };
    if !matches!(f.mark, 0 | 2 | 3 | 4) || f.sid.as_deref().is_some_and(|s| !hex16(s)) || f.not.iter().any(|s| !hex16(s)) {
        return Ok(());
    }
    match &f.sid {
        Some(s) => {
            let p = person(c, s)?;
            c.execute("UPDATE faces SET person = ?1, auto = 0 WHERE id = ?2", params![p, id])?;
        }
        None => {
            c.execute("UPDATE faces SET person = NULL WHERE id = ?1 AND auto = 0", [id])?;
        }
    }
    c.execute("UPDATE faces SET hidden = ?1 WHERE id = ?2", params![f.mark, id])?;
    c.execute("DELETE FROM face_not WHERE face = ?1", [id])?;
    for s in &f.not {
        let p = person(c, s)?;
        c.execute("INSERT OR IGNORE INTO face_not(face, person) VALUES(?1, ?2)", params![id, p])?;
    }
    super::faces::confirmed_table(c)?;
    if f.ok && f.sid.is_some() {
        c.execute("INSERT OR REPLACE INTO face_confirmed(face, person) SELECT id, person FROM faces WHERE id = ?1", [id])?;
    } else if f.ok {
        // The line of a guess doesn't say whom the Yes was about, so neither does the row.
        c.execute("INSERT OR IGNORE INTO face_confirmed(face) VALUES(?1)", [id])?;
    } else {
        c.execute("DELETE FROM face_confirmed WHERE face = ?1", [id])?;
    }
    Ok(())
}
