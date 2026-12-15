//! Decision lines in the photo index (card 332 slice S2): the tables, [`note`], and which face a
//! `face:<fk>` line means. Nothing writes lines yet (S3 wires the writers, S5 the NAS file).
#![cfg_attr(not(test), expect(dead_code, reason = "card 332: wired in S3 (writers) and S5 (sync); remove this line then"))]
use rusqlite::{Connection, OptionalExtension, params};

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
    let all = lines(c, k)?;
    let replaced: std::collections::HashSet<&str> = all.iter().flat_map(|l| l.prev.iter().map(String::as_str)).collect();
    let mut prev: Vec<String> = all.iter().filter(|l| !replaced.contains(l.id.as_str())).map(|l| l.id.clone()).collect();
    prev.sort();
    let l = Line { id: new_id(), k: k.into(), prev, at: now(), by: by.into(), v };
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
fn fks_of(c: &Connection, id: i64) -> rusqlite::Result<Vec<String>> {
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
