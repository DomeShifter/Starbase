//! Decision lines in the photo index (card 332): the tables, [`note`], which face a `face:<fk>`
//! line means (S2), and the writers' line makers (S3): every People change notes its line(s) in
//! the same savepoint as the change. Lines stay in the index until S5 adds the NAS file.
use std::collections::{BTreeMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use super::decisions::{Line, heads, new_id};
use super::faces::{SAME_BOX, overlap};

/// Index schema 18 (card 332): the decision lines (`in_file` = 1 once in the NAS file; only a
/// hint), the face lines whose face isn't found yet, each person's stable random id, and each
/// face's stored identity `fk`. Additive only: new tables and one new column, no row changes. Runs
/// again safely (an index stepped down by hand keeps its tables, column and lines).
pub fn schema_v18(c: &Connection) -> rusqlite::Result<()> {
    let has: bool = c.query_row("SELECT COUNT(*) FROM pragma_table_info('faces') WHERE name = 'fk'", [], |r| r.get::<_, i64>(0))? > 0;
    let add = if has { "" } else { "ALTER TABLE faces ADD COLUMN fk TEXT;" };
    c.execute_batch(&format!(
        "BEGIN;
        {add}
        CREATE INDEX IF NOT EXISTS faces_fk ON faces(fk);
        CREATE TABLE IF NOT EXISTS decision_line(id TEXT PRIMARY KEY, k TEXT NOT NULL, line TEXT NOT NULL, in_file INTEGER NOT NULL DEFAULT 0);
        CREATE INDEX IF NOT EXISTS decision_line_k ON decision_line(k);
        CREATE TABLE IF NOT EXISTS decision_wait(thumb TEXT NOT NULL, k TEXT NOT NULL, PRIMARY KEY(thumb, k));
        CREATE TABLE IF NOT EXISTS person_sid(person INTEGER PRIMARY KEY, sid TEXT NOT NULL UNIQUE);
        PRAGMA user_version = 18;
        COMMIT;"
    ))
}

/// Card 332 S6b-2: `decision_line.applied` (0 = a line taken in from the decisions file whose
/// choice isn't in the tables yet). NOT a schema step: an older build ignores the column and its
/// own inserts get the default 1, as does every line already there (an index from before the flag
/// takes nothing in again). Idempotent, runs on every open of an index with decision lines.
pub fn applied_flag(c: &Connection) -> rusqlite::Result<()> {
    let table: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'decision_line'", [], |r| r.get(0))?;
    if table == 0 {
        return Ok(());
    }
    let has: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('decision_line') WHERE name = 'applied'", [], |r| r.get(0))?;
    if has == 0 {
        c.execute_batch("ALTER TABLE decision_line ADD COLUMN applied INTEGER NOT NULL DEFAULT 1;")?;
    }
    c.execute_batch(
        "CREATE INDEX IF NOT EXISTS decision_line_waiting ON decision_line(k) WHERE applied = 0;
         CREATE INDEX IF NOT EXISTS decision_wait_k ON decision_wait(k);",
    )
}

/// Whether `k` has a line taken in from the file whose choice isn't applied yet: no writer notes
/// `k` from the tables then (that would write the tables' older value over the file's choice).
pub fn waits(c: &Connection, k: &str) -> rusqlite::Result<bool> {
    c.prepare_cached("SELECT EXISTS(SELECT 1 FROM decision_line WHERE k = ?1 AND applied = 0)")?.query_row([k], |r| r.get(0))
}

/// Whether any line waits to be applied (a cheap check before the per-face one).
fn any_waits(c: &Connection) -> rusqlite::Result<bool> {
    c.prepare_cached("SELECT EXISTS(SELECT 1 FROM decision_line WHERE applied = 0)")?.query_row([], |r| r.get(0))
}

/// Card 332 S6c: whether choices taken in from the decisions file still wait to be applied (the
/// People, Look-alikes and Exact copies replies say `"restoring"` while this is true). A read only,
/// for a notice line (only lines whose face is here, or not tried yet: one whose face is gone doesn't count): an index that can't be read says false (nothing is decided on it).
pub fn restoring(ix: &super::index::Index) -> bool {
    // A line parked in `decision_wait` has no face here now: it waits for the face and holds nothing
    // up. So does an `alias:X` whose `face:X` is parked, and a `reset:faces` that clears a parked key
    // (the rest of it is applied each round; it waits on the parked face).
    ix.conn()
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM decision_line d WHERE d.applied = 0
             AND NOT EXISTS(SELECT 1 FROM decision_wait w WHERE w.k = d.k)
             AND NOT (d.k LIKE 'alias:%' AND EXISTS(SELECT 1 FROM decision_wait w WHERE w.k = 'face:' || substr(d.k, 7)))
             AND NOT (d.k = 'reset:faces'
                 AND EXISTS(SELECT 1 FROM decision_line x WHERE x.id IN (SELECT j.value FROM json_each(d.line, '$.v.clears') j)
                            AND EXISTS(SELECT 1 FROM decision_wait w WHERE w.k = x.k))))",
        )
        .and_then(|mut st| st.query_row([], |r| r.get(0)))
        .unwrap_or(false)
}

/// Parks `k` under the thumbnail of `fk` (its face isn't here): applied when that face arrives.
pub fn park(c: &Connection, k: &str, fk: &str) -> rusqlite::Result<()> {
    let thumb = parse_fk(&resolve(c, fk)?).map_or(String::new(), |p| p.1.to_string());
    c.execute("INSERT OR IGNORE INTO decision_wait(thumb, k) VALUES(?1, ?2)", params![thumb, k])?;
    Ok(())
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A face's identity: `<model>|<thumb key>|<x,y,w,h to 4 places>`.
pub fn fk(model: &str, thumb: &str, bx: [f32; 4]) -> String {
    format!("{model}|{thumb}|{:.4},{:.4},{:.4},{:.4}", bx[0], bx[1], bx[2], bx[3])
}

/// (model, thumb key, box) of an `fk`.
pub fn parse_fk(fk: &str) -> Option<(&str, &str, [f32; 4])> {
    let mut it = fk.rsplitn(3, '|');
    let (b, thumb, model) = (it.next()?, it.next()?, it.next()?);
    let v: Vec<f32> = b.split(',').map(str::parse).collect::<Result<_, _>>().ok()?;
    let bx: [f32; 4] = v.try_into().ok()?;
    Some((model, thumb, bx))
}

/// Every line of key `k` in the index.
pub fn lines(c: &Connection, k: &str) -> rusqlite::Result<Vec<Line>> {
    let mut st = c.prepare_cached("SELECT line FROM decision_line WHERE k = ?1")?;
    let rows = st.query_map([k], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.iter().filter_map(|s| serde_json::from_str(s).ok()).collect())
}

/// Keys starting with `prefix` (which ends in `|` or `:`), by range on the `k` index.
fn keys_with(c: &Connection, prefix: &str) -> rusqlite::Result<Vec<String>> {
    let mut hi = prefix.to_string();
    let last = hi.pop().map_or('\u{1}', |ch| char::from_u32(ch as u32 + 1).unwrap_or(ch));
    hi.push(last);
    let mut st = c.prepare_cached("SELECT DISTINCT k FROM decision_line WHERE k >= ?1 AND k < ?2")?;
    st.query_map([prefix, hi.as_str()], |r| r.get(0))?.collect()
}

/// Puts a line into the index (from the file, or [`note`]); false when its id was there already.
pub fn insert(c: &Connection, l: &Line, in_file: bool) -> rusqlite::Result<bool> {
    let json = serde_json::to_string(l).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    Ok(c.execute("INSERT OR IGNORE INTO decision_line(id, k, line, in_file) VALUES(?1, ?2, ?3, ?4)", params![l.id, l.k, json, in_file])? == 1)
}

/// Records a decision: key `k` now has value `v` (`null` = removed), replacing every line of `k`
/// that nothing replaces yet. Run inside the writer's own savepoint, so the change and its line
/// are kept together or not at all.
pub fn note(c: &Connection, k: &str, v: serde_json::Value, by: &str) -> rusqlite::Result<Line> {
    note_after(c, k, v, by, 0)
}

/// [`note`], its time also at least `floor` (a face's line: after every line of every `fk` that
/// means the face, so it holds the face, as [`face_value`] reads it).
fn note_after(c: &Connection, k: &str, v: serde_json::Value, by: &str, floor: u64) -> rusqlite::Result<Line> {
    let all = lines(c, k)?;
    let replaced: std::collections::HashSet<&str> = all.iter().flat_map(|l| l.prev.iter().map(String::as_str)).collect();
    let mut prev: Vec<String> = all.iter().filter(|l| !replaced.contains(l.id.as_str())).map(|l| l.id.clone()).collect();
    prev.sort();
    // Never behind the newest line of `k` (one from a clock ahead, or taken in from the file): a
    // choice made now is the newest by time too, not only by `prev` (data review #1134).
    let after = all.iter().map(|l| l.at.saturating_add(1)).max().unwrap_or(0).max(floor);
    let l = Line { id: new_id(), k: k.into(), prev, at: now().max(after), by: by.into(), v };
    insert(c, &l, false)?;
    Ok(l)
}

/// A person's random id (16 hex), made the first time it is asked for.
pub fn sid(c: &Connection, person: i64) -> rusqlite::Result<String> {
    if let Some(s) = c.query_row("SELECT sid FROM person_sid WHERE person = ?1", [person], |r| r.get(0)).optional()? {
        return Ok(s);
    }
    let s = format!("{:016x}", rand::random::<u64>());
    c.execute("INSERT INTO person_sid(person, sid) VALUES(?1, ?2)", params![person, s])?;
    Ok(s)
}

/// The head of `k` (resets taken into account), if any.
fn head(c: &Connection, k: &str) -> rusqlite::Result<Option<Line>> {
    let mut all = lines(c, k)?;
    all.extend(lines(c, "reset:faces")?);
    Ok(heads(&all).remove(k))
}

/// Follows `alias:<fk>` lines (at most 16 steps; a loop stops where it began).
fn resolve(c: &Connection, fk: &str) -> rusqlite::Result<String> {
    let mut cur = fk.to_string();
    for _ in 0..16 {
        match head(c, &format!("alias:{cur}"))?.and_then(|l| l.v.as_str().map(String::from)) {
            Some(next) if next != fk => cur = next,
            _ => break,
        }
    }
    Ok(cur)
}

/// The face an `fk` means now: through its aliases, then the face holding that stored `fk`, else
/// the face of the same model and thumbnail key whose box overlaps it most (at least [`SAME_BOX`]).
/// Two equally good faces: none. No other fallback (a different thumbnail key never matches).
pub fn match_fk(c: &Connection, fk: &str) -> rusqlite::Result<Option<i64>> {
    let fk = resolve(c, fk)?;
    if let Some(id) = c.query_row("SELECT id FROM faces WHERE fk = ?1 LIMIT 1", [&fk], |r| r.get(0)).optional()? {
        return Ok(Some(id));
    }
    let Some((model, thumb, bx)) = parse_fk(&fk) else { return Ok(None) };
    let mut st = c.prepare_cached("SELECT id, x, y, w, h FROM faces WHERE model = ?1 AND thumb = ?2")?;
    let found = st
        .query_map([model, thumb], |r| Ok((r.get::<_, i64>(0)?, [r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?])))?
        .collect::<rusqlite::Result<Vec<(i64, [f32; 4])>>>()?;
    let mut best: Option<(i64, f32)> = None;
    let mut tie = false;
    for (id, b) in found {
        let o = overlap(b, bx);
        if o < SAME_BOX {
            continue;
        }
        match best {
            Some((_, bo)) if o < bo => {}
            Some((_, bo)) if o == bo => tie = true,
            _ => {
                best = Some((id, o));
                tie = false;
            }
        }
    }
    Ok(if tie { None } else { best.map(|b| b.0) })
}

/// Finds the face a `face:<fk>` line means: it keeps that `fk` when it has none yet, and the line
/// stops waiting. Not found: the line waits under its thumbnail key (`decision_wait`).
pub fn place(c: &Connection, k: &str) -> rusqlite::Result<Option<i64>> {
    let Some(fk) = k.strip_prefix("face:") else { return Ok(None) };
    match match_fk(c, fk)? {
        Some(id) => {
            c.execute("UPDATE faces SET fk = ?1 WHERE id = ?2 AND fk IS NULL", params![resolve(c, fk)?, id])?;
            c.execute("DELETE FROM decision_wait WHERE k = ?1", [k])?;
            Ok(Some(id))
        }
        None => {
            let thumb = parse_fk(&resolve(c, fk)?).map_or(String::new(), |p| p.1.to_string());
            c.execute("INSERT OR IGNORE INTO decision_wait(thumb, k) VALUES(?1, ?2)", params![thumb, k])?;
            Ok(None)
        }
    }
}

/// Every `fk` with face lines that means face `id`: lines under its own thumbnail key, and lines
/// whose `alias` leads to it.
pub fn fks_of(c: &Connection, id: i64) -> rusqlite::Result<Vec<String>> {
    let Some((model, thumb)) =
        c.query_row("SELECT model, thumb FROM faces WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional()?
    else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let own = keys_with(c, &format!("face:{model}|{thumb}|"))?;
    let aliased = keys_with(c, "alias:")?.into_iter().map(|k| format!("face:{}", &k["alias:".len()..]));
    for k in own.into_iter().chain(aliased) {
        let fk = k["face:".len()..].to_string();
        if !out.contains(&fk) && !lines(c, &k)?.is_empty() && match_fk(c, &fk)? == Some(id) {
            out.push(fk);
        }
    }
    Ok(out)
}

/// The decision that holds for face `id`: across every `fk` that means it, the head with the
/// largest `(at, id)`. One face never holds two values.
pub fn face_value(c: &Connection, id: i64) -> rusqlite::Result<Option<Line>> {
    let mut best: Option<Line> = None;
    for fk in fks_of(c, id)? {
        if let Some(h) = head(c, &format!("face:{fk}"))?
            && best.as_ref().is_none_or(|b| (h.at, &h.id) > (b.at, &b.id))
        {
            best = Some(h);
        }
    }
    Ok(best)
}

/// Face `id`'s stored `fk`, kept now when it has none: the `fk` its decision came from, else its
/// own box.
pub fn face_fk(c: &Connection, id: i64) -> rusqlite::Result<String> {
    let (stored, model, thumb, bx): (Option<String>, String, String, [f32; 4]) =
        c.query_row("SELECT fk, model, thumb, x, y, w, h FROM faces WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, [r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?]))
        })?;
    if let Some(s) = stored {
        return Ok(s);
    }
    let from = match face_value(c, id)? {
        Some(l) => match l.k.strip_prefix("face:") {
            Some(f) => Some(resolve(c, f)?),
            None => None,
        },
        None => None,
    };
    let f = from.unwrap_or_else(|| fk(&model, &thumb, bx));
    c.execute("UPDATE faces SET fk = ?1 WHERE id = ?2", params![f, id])?;
    Ok(f)
}

#[cfg_attr(not(test), expect(dead_code, reason = "card 332: S5 (apply) closes forks"))]
/// Writes `alias:<fk> → <stored fk>` for every other `fk` that means face `id` and doesn't lead
/// there yet, so later writers (who use the stored `fk`) close the fork. The number written.
pub fn settle(c: &Connection, id: i64, by: &str) -> rusqlite::Result<usize> {
    let mine = face_fk(c, id)?;
    let mut n = 0;
    for other in fks_of(c, id)? {
        if other != mine && resolve(c, &other)? != mine {
            note(c, &format!("alias:{other}"), serde_json::Value::String(mine.clone()), by)?;
            n += 1;
        }
    }
    Ok(n)
}

// ---- S3: the writers' line makers. Each runs inside the writer's savepoint. ----

/// Line ids any `reset:faces` line clears (they add up, as in [`heads`]).
fn cleared(c: &Connection) -> rusqlite::Result<HashSet<String>> {
    let mut out = HashSet::new();
    for l in lines(c, "reset:faces")? {
        if let Some(a) = l.v.get("clears").and_then(Value::as_array) {
            out.extend(a.iter().filter_map(|x| x.as_str().map(String::from)));
        }
    }
    Ok(out)
}

/// The value of `k` now (its head's value, resets taken into account; `null` when it has none).
pub fn value(c: &Connection, k: &str) -> rusqlite::Result<Value> {
    current(c, k, &cleared(c)?)
}

/// The value of `k` now (its head's value; `null` when it has none).
fn current(c: &Connection, k: &str, cleared: &HashSet<String>) -> rusqlite::Result<Value> {
    let all = lines(c, k)?;
    let replaced: HashSet<&str> = all.iter().flat_map(|l| l.prev.iter().map(String::as_str)).collect();
    Ok(all
        .iter()
        .filter(|l| !replaced.contains(l.id.as_str()) && !cleared.contains(&l.id))
        .max_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)))
        .map_or(Value::Null, |l| l.v.clone()))
}

/// Notes `k` = `now` unless that is its value already. True when a line was written.
fn note_if(c: &Connection, k: &str, now: Value, by: &str, cleared: &HashSet<String>) -> rusqlite::Result<bool> {
    note_if_over(c, k, now, by, cleared, None)
}

/// [`note_if`] for a face's key: `face` = (what the face reads as now across every `fk` that means
/// it, the time after its newest line). Its value only on this key isn't enough to skip: another
/// `fk`'s newer line could say otherwise.
fn note_if_over(c: &Connection, k: &str, now: Value, by: &str, cleared: &HashSet<String>, face: Option<(&Value, u64)>) -> rusqlite::Result<bool> {
    if waits(c, k)? {
        // The tables still hold what they held before the file's choice came in: this writer
        // changed nothing here, so the file's choice stays to be applied (never written over).
        if applied_head(c, k, cleared)?.map_or(Value::Null, |l| l.v) == now {
            return Ok(false);
        }
        // Changed now: a choice made now is the newest; the waiting one is superseded.
        supersede(c, k)?;
    }
    if current(c, k, cleared)? == now && face.is_none_or(|(held, _)| *held == now) {
        return Ok(false);
    }
    note_after(c, k, now, by, face.map_or(0, |f| f.1))?;
    Ok(true)
}

/// Face `id`'s decision as the tables hold it: `{"sid", "not", "mark", "ok"}` (a person only when
/// someone put it there, `auto = 0`), `null` when nothing is decided. None when the face is gone.
pub fn face_now(c: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    let Some((person, auto, hidden)) = c
        .query_row("SELECT person, auto, hidden FROM faces WHERE id = ?1", [id], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(0), r.get::<_, Option<i64>>(2)?.unwrap_or(0)))
        })
        .optional()?
    else {
        return Ok(None);
    };
    let s = match person {
        Some(p) if auto == 0 => Some(sid(c, p)?),
        _ => None,
    };
    let ps: Vec<i64> =
        c.prepare_cached("SELECT person FROM face_not WHERE face = ?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut not = Vec::new();
    for p in ps {
        not.push(sid(c, p)?);
    }
    not.sort();
    super::faces::confirmed_table(c)?;
    // Not a "Yes" about somebody it is no longer with (as faces::CONFIRMED_NOW: one without a person
    // counts on a face given by hand only, card 666).
    let ok = c
        .query_row("SELECT 1 FROM face_confirmed WHERE face = ?1 AND (person = ?2 OR person IS NULL AND ?3 = 0)", params![id, person, auto], |_| {
            Ok(())
        })
        .optional()?
        .is_some();
    Ok(Some(if s.is_none() && not.is_empty() && hidden == 0 && !ok { Value::Null } else { json!({"sid": s, "not": not, "mark": hidden, "ok": ok}) }))
}

/// Notes the faces `ids` whose decision changed (one line each). A face that is gone writes
/// nothing (missing for now is never a removal), and neither does an undecided face that never had
/// a line. The number of lines written.
pub fn note_faces(c: &Connection, ids: &[i64], by: &str) -> rusqlite::Result<usize> {
    let cl = cleared(c)?;
    let some_wait = any_waits(c)?;
    let mut seen = HashSet::new();
    let mut n = 0;
    for &id in ids {
        if !seen.insert(id) {
            continue;
        }
        let Some(v) = face_now(c, id)? else { continue };
        // A choice for this face taken in from the file (under any `fk` that means it) and not
        // applied yet: unchanged tables note nothing (the file's choice is applied next round);
        // a change made now supersedes it.
        let w = if some_wait { waiting_fks(c, id)? } else { Vec::new() };
        if !w.is_empty() {
            let mut before: Option<Line> = None;
            for f in fks_of(c, id)? {
                if let Some(h) = applied_head(c, &format!("face:{f}"), &cl)?
                    && before.as_ref().is_none_or(|b| (h.at, &h.id) > (b.at, &b.id))
                {
                    before = Some(h);
                }
            }
            if before.map_or(Value::Null, |l| l.v) == v {
                continue;
            }
            for f in w {
                supersede(c, &format!("face:{f}"))?;
            }
        }
        if v.is_null() && c.query_row("SELECT fk FROM faces WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0))?.is_none() {
            continue;
        }
        let mut fk = face_fk(c, id)?;
        // Its stored `fk` now means another face (an `alias` leads there): a line under it would
        // be that face's choice (data review #1151), so the face gets a fresh `fk` of its own and
        // its line goes there (card 332 S7). None free: no line, as before.
        if match_fk(c, &fk)? != Some(id) {
            let Some(f) = fresh_fk(c, id)? else { continue }; // s6b3-aliased
            fk = f;
        }
        let k = format!("face:{fk}");
        let (held, floor) = face_held(c, id)?;
        n += usize::from(note_if_over(c, &k, v, by, &cl, Some((&held, floor)))?);
    }
    Ok(n)
}

/// Gives face `id` an `fk` nothing else uses (its own box, else that box moved by 0.0001 steps;
/// no line or `alias` under it, no other face holding it) and keeps it as the face's stored `fk`.
/// `None` when 16 tries find none free (nothing changed).
fn fresh_fk(c: &Connection, id: i64) -> rusqlite::Result<Option<String>> {
    let (model, thumb, bx): (String, String, [f32; 4]) = c.query_row("SELECT model, thumb, x, y, w, h FROM faces WHERE id = ?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?, [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?]))
    })?;
    for step in 0..16u8 {
        let x = bx[0] + f32::from(step) * 0.0001;
        let cand = fk(&model, &thumb, [x, bx[1], bx[2], bx[3]]);
        let used = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM decision_line WHERE k = ?1 OR k = ?2) OR EXISTS(SELECT 1 FROM faces WHERE fk = ?3 AND id != ?4)",
            params![format!("face:{cand}"), format!("alias:{cand}"), cand, id],
            |r| r.get::<_, bool>(0),
        )?;
        if !used {
            c.execute("UPDATE faces SET fk = ?1 WHERE id = ?2", params![cand, id])?;
            return Ok(Some(cand));
        }
    }
    Ok(None)
}

/// What face `id` reads as now ([`face_value`]: the newest head across every `fk` that means it;
/// `null` when none), and the time just after the newest line of any of those `fk`s (a line from
/// a clock ahead under another `fk` included, card 332 #1147 review).
fn face_held(c: &Connection, id: i64) -> rusqlite::Result<(Value, u64)> {
    let mut floor = 0;
    for f in fks_of(c, id)? {
        for l in lines(c, &format!("face:{f}"))? {
            floor = floor.max(l.at.saturating_add(1));
        }
    }
    Ok((face_value(c, id)?.map_or(Value::Null, |l| l.v), floor))
}

/// The `fk`s meaning face `id` whose lines wait to be applied.
fn waiting_fks(c: &Connection, id: i64) -> rusqlite::Result<Vec<String>> {
    let mut out = Vec::new();
    for f in fks_of(c, id)? {
        if waits(c, &format!("face:{f}"))? {
            out.push(f);
        }
    }
    Ok(out)
}

/// `k`'s head among the lines already applied to the tables (what they held before a writer
/// changed them now), resets taken into account.
fn applied_head(c: &Connection, k: &str, cleared: &HashSet<String>) -> rusqlite::Result<Option<Line>> {
    let rows: Vec<String> = c
        .prepare_cached("SELECT line FROM decision_line WHERE k = ?1 AND applied = 1")?
        .query_map([k], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let all: Vec<Line> = rows.iter().filter_map(|s| serde_json::from_str(s).ok()).collect();
    let replaced: HashSet<&str> = all.iter().flat_map(|l| l.prev.iter().map(String::as_str)).collect();
    Ok(all.iter().filter(|l| !replaced.contains(l.id.as_str()) && !cleared.contains(&l.id)).max_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id))).cloned())
}

/// A choice made now beats the waiting lines of `k` taken in from the file: they count as applied
/// (the new line names them in `prev`, or is newer), so no later round applies them over it.
fn supersede(c: &Connection, k: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE decision_line SET applied = 1 WHERE k = ?1 AND applied = 0", [k])?;
    Ok(())
}

/// Notes person `person`'s names, every account's (`name:<account>:<sid>`): the name in
/// `person_names`, or `null` where an account's name line has no row any more. The number written.
pub fn note_names(c: &Connection, person: i64, by: &str) -> rusqlite::Result<usize> {
    let rows: Vec<(String, String)> = c
        .prepare_cached("SELECT user, name FROM person_names WHERE person = ?1")?
        .query_map([person], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let known: Option<String> = c.query_row("SELECT sid FROM person_sid WHERE person = ?1", [person], |r| r.get(0)).optional()?;
    let s = match known {
        Some(s) => s,
        None if rows.is_empty() => return Ok(0),
        None => sid(c, person)?,
    };
    let tail = format!(":{s}");
    let mut users: BTreeMap<String, Value> = BTreeMap::new();
    for k in keys_with(c, "name:")? {
        if let Some(u) = k.strip_prefix("name:").and_then(|r| r.strip_suffix(&tail)) {
            users.insert(u.to_string(), Value::Null);
        }
    }
    for (u, name) in rows {
        users.insert(u, Value::String(name));
    }
    let cl = cleared(c)?;
    let mut n = 0;
    for (u, v) in users {
        // An account name with ':' can't be a line key (card 332 S5a): its rows stay in the index only.
        if u.contains(':') {
            continue;
        }
        n += usize::from(note_if(c, &format!("name:{u}:{s}"), v, by, &cl)?);
    }
    Ok(n)
}

/// Notes `user`'s chosen picture of person `person`: the face's stored `fk`, `null` for none.
pub fn note_cover(c: &Connection, person: i64, user: &str, face: Option<i64>, by: &str) -> rusqlite::Result<bool> {
    let v = match face {
        Some(f) => Value::String(face_fk(c, f)?),
        None => Value::Null,
    };
    let k = format!("cover:{user}:{}", sid(c, person)?);
    note_if(c, &k, v, by, &cleared(c)?)
}

/// Notes `k` = `v` unless that is its value already (Look-alikes and Keep-all marks, which no
/// reset clears). True when a line was written.
pub fn note_value(c: &Connection, k: &str, v: Value, by: &str) -> rusqlite::Result<bool> {
    note_if(c, k, v, by, &HashSet::new())
}

/// "Delete all face data… Everyone": one `reset:faces` line clearing every face, name, cover and
/// merge line there is. The number of lines it clears.
pub fn note_reset(c: &Connection, by: &str) -> rusqlite::Result<usize> {
    let ids: Vec<String> = c
        .prepare("SELECT id FROM decision_line WHERE k LIKE 'face:%' OR k LIKE 'name:%' OR k LIKE 'cover:%' OR k LIKE 'merge:%' ORDER BY id")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if !ids.is_empty() {
        note(c, "reset:faces", json!({"clears": ids}), by)?;
        // Choices from the file still waiting are cleared too: never applied later (#1151).
        let_go(c, None)?; // s6b3-reset-waiting
    }
    Ok(ids.len())
}

/// The same deletion done again to a copy of the list (choices.rs): only the lines still waiting are
/// let go of, `user`'s names and the face lines `waiting` (None: all). No new line: it would be newer
/// than what was chosen since, and take that.
pub fn let_go(c: &Connection, user: Option<(&str, &[String])>) -> rusqlite::Result<()> {
    let Some((user, waiting)) = user else {
        c.execute(
            "UPDATE decision_line SET applied = 1 WHERE applied = 0 AND (k LIKE 'face:%' OR k LIKE 'name:%' OR k LIKE 'cover:%' OR k LIKE 'merge:%')",
            [],
        )?;
        return Ok(());
    };
    keys_with(c, &format!("name:{user}:"))?.iter().chain(waiting).try_for_each(|k| supersede(c, k))
}

/// "Delete all face data…" for one account: `null` lines for every name `user` gave, for each
/// face of `faces` (every `fk` that means it) and for the waiting face lines `waiting`. Run before
/// the rows go. The number written.
pub fn note_forget(c: &Connection, user: &str, faces: &[i64], waiting: &[String], by: &str) -> rusqlite::Result<usize> {
    let cl = cleared(c)?;
    let mut keys: Vec<String> = keys_with(c, &format!("name:{user}:"))?;
    for &id in faces {
        keys.extend(fks_of(c, id)?.into_iter().map(|f| format!("face:{f}")));
    }
    keys.extend(waiting.iter().cloned());
    keys.sort();
    keys.dedup();
    let mut n = 0;
    for k in keys {
        // A choice from the file still waiting is cancelled too: superseded, then its removal
        // noted (else a face coming back would get it again; data review #1151).
        if waits(c, &k)? {
            supersede(c, &k)?; // s6b3-forget-waiting
        }
        n += usize::from(note_if(c, &k, Value::Null, by, &cl)?);
    }
    Ok(n)
}

/// What an account says by its name: people's names and pictures, "not alike", "Keep all".
const BY_NAME: [&str; 4] = ["name", "cover", "apart", "keepall"];

/// `user`'s account was removed: `null` lines for everything it said ([`BY_NAME`]), a choice from
/// the file still waiting included. Run before the rows go.
pub fn note_gone(c: &Connection, user: &str) -> rusqlite::Result<()> {
    let cl = cleared(c)?;
    for what in BY_NAME {
        for k in keys_with(c, &format!("{what}:{user}:"))? {
            if waits(c, &k)? {
                supersede(c, &k)?;
            }
            note_if(c, &k, Value::Null, user, &cl)?;
        }
    }
    Ok(())
}

/// Whether `user` says anything by its name, or a line of the file waits to.
pub fn says(c: &Connection, user: &str) -> rusqlite::Result<bool> {
    let cl = cleared(c)?;
    for what in BY_NAME {
        for k in keys_with(c, &format!("{what}:{user}:"))? {
            if waits(c, &k)? || current(c, &k, &cl)? != Value::Null {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The face's line identity kept after an edit: `alias:<old fk> → <new fk>` (faces::keep, when a
/// face inherits a face with a stored `fk` under another key).
pub fn note_alias(c: &Connection, old: &str, new: &str, by: &str) -> rusqlite::Result<bool> {
    if old == new {
        return Ok(false);
    }
    let cl = cleared(c)?;
    // The face is at `new` now: after a turn and a turn back, `new` leads nowhere else any more
    // (two lines that lead to each other would mean no face at all).
    note_if(c, &format!("alias:{new}"), Value::Null, by, &cl)?;
    note_if(c, &format!("alias:{old}"), Value::String(new.to_string()), by, &cl)
}

/// Card 332 S7: choices taken in from the file that wait for their face (parked, not applied),
/// counted per face model (`face:` keys; a chosen picture waiting for its face counts under
/// "chosen pictures"). The start-up log line (spec §6); a changed face model leaves the old
/// model's choices waiting, and this line says so.
pub fn waiting_by_model(c: &Connection) -> rusqlite::Result<BTreeMap<String, usize>> {
    let keys: Vec<String> = c
        .prepare(
            "SELECT DISTINCT w.k FROM decision_wait w
             WHERE EXISTS(SELECT 1 FROM decision_line d WHERE d.k = w.k AND d.applied = 0) ORDER BY w.k",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = BTreeMap::new();
    for k in keys {
        let group = match k.strip_prefix("face:").and_then(parse_fk) {
            Some((model, _, _)) => format!("model {model}"),
            None => "chosen pictures".to_string(),
        };
        *out.entry(group).or_insert(0) += 1;
    }
    Ok(out)
}

/// The log line for [`waiting_by_model`] ("" when nothing waits).
pub fn waiting_line(by: &BTreeMap<String, usize>) -> String {
    let n: usize = by.values().sum();
    if n == 0 {
        return String::new();
    }
    let parts: Vec<String> = by.iter().map(|(g, c)| format!("{g}: {c}")).collect();
    format!("{n} choices from the decisions file wait for their face to be found ({})", parts.join(", "))
}
