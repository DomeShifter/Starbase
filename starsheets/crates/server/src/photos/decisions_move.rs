//! Card 332 slice S5a: the data move's export and check, and the dry run. No NAS writes here (S5b
//! adds the backup copy, the file, the rename or `check-failed-*`; S6a calls it).
//!
//! - [`settle_all`] gives every decision the index holds its line when its line is missing or
//!   says something else: names, faces, chosen pictures, Not-duplicates pairs and Keep-all groups
//!   from before S3/S4 included. Idempotent: a second run writes nothing, lines S3/S4 wrote already
//!   are the heads. Never a removal for a missing face; never a delete or change of a mark row.
//!   It does write two index columns/rows the S3 writers write too: `faces.fk` where it is NULL
//!   (a face's identity, kept once) and a `person_sid` row for a person that has none yet.
//!   A chosen picture whose face is gone, or there but not that person's now (an Undo can give
//!   it back; face ids are reused after "Delete all face data"), waits: no line, skipped and named.
//! - [`export`] is the file text: the header, then EVERY line in the index (not only new ones).
//! - [`check`] reads that text back and compares, per kind and account: what the tables hold with
//!   what the heads say (round trip, item by item), the counts, and a digest of the heads in the
//!   text against the heads in the index. Anything it can't key is skipped and named, never guessed.
//! - [`dry_run`] does all of that on an in-memory copy of an index file opened read-only.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::decisions::{FORMAT, Line, Read, heads, parse};
use super::decisions_ix as dx;
use super::faces::Kept;

/// What a move (or a dry run) found. `counts`: "kind account" → (items in the tables, items in
/// the heads); faces and merges have no account.
#[derive(Debug, Default)]
pub struct Report {
    pub written: usize,
    pub counts: BTreeMap<String, (usize, usize)>,
    pub skipped: Vec<String>,
    pub problems: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.problems.is_empty()
    }

    pub fn text(&self) -> String {
        let mut t = format!("lines written: {}\n", self.written);
        for (k, (a, b)) in &self.counts {
            t.push_str(&format!("{k}: tables {a}, lines {b}\n"));
        }
        for s in &self.skipped {
            t.push_str(&format!("skipped: {s}\n"));
        }
        for p in &self.problems {
            t.push_str(&format!("CHECK FAILED: {p}\n"));
        }
        t.push_str(if self.ok() { "result: OK (round trip, counts and digest agree)\n" } else { "result: CHECK FAILED (nothing would be moved)\n" });
        t
    }
}

fn q<T>(c: &Connection, sql: &str, f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> rusqlite::Result<Vec<T>> {
    c.prepare(sql)?.query_map([], f)?.collect()
}

fn three(r: &rusqlite::Row) -> rusqlite::Result<(String, String, String)> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
}

fn two(r: &rusqlite::Row) -> rusqlite::Result<(String, String)> {
    Ok((r.get(0)?, r.get(1)?))
}

/// Account names never hold ':' (auth.rs checks new ones); a row of one that does can't be keyed
/// safely (`<kind>:<account>:...`), so it is skipped and named and stays in the index.
fn odd(user: &str) -> bool {
    user.contains(':')
}

/// A cover setting `cover:<person>:<account>` = face id, when it parses.
fn cover_of(k: &str, v: &str) -> Option<(i64, String, i64)> {
    let (p, u) = k.strip_prefix("cover:")?.split_once(':')?;
    Some((p.parse().ok()?, u.to_string(), v.parse().ok()?))
}

/// A merge record: (id, person kept, undone, what it changed if it reads).
type Merge = (i64, i64, bool, Option<Kept>);

fn merge_records(c: &Connection) -> rusqlite::Result<Vec<Merge>> {
    q(c, "SELECT id, person, undone, kept FROM merges ORDER BY id", |r| {
        Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0, serde_json::from_str::<Kept>(&r.get::<_, String>(3)?).ok()))
    })
}

/// Face `f`'s person now: `None` = the face is not there, `Some(None)` = there, with nobody.
fn face_person(c: &Connection, f: i64) -> rusqlite::Result<Option<Option<i64>>> {
    c.query_row("SELECT person FROM faces WHERE id = ?1", [f], |r| r.get::<_, Option<i64>>(0)).optional()
}

/// Merge `mid` had lines and a `reset:faces` line cleared them all ("Delete all face data…
/// Everyone" keeps the `merges` rows but clears their lines).
fn merge_cleared(c: &Connection, mid: &str) -> rusqlite::Result<bool> {
    let k = format!("merge:{mid}");
    let mut all = dx::lines(c, &k)?;
    if all.is_empty() {
        return Ok(false);
    }
    all.extend(dx::lines(c, "reset:faces")?);
    Ok(!heads(&all).contains_key(&k))
}

/// Lines for every decision in the tables whose line is missing or differs (the derivers S3/S4
/// writers use). Run inside one transaction. Returns the items skipped (named).
pub fn settle_all(c: &Connection) -> rusqlite::Result<Vec<String>> {
    let (units, mut skipped) = settle_plan(c)?;
    settle_units(c, &units, &mut skipped)?;
    Ok(skipped.into_iter().collect())
}

/// One piece of the settle's work, named by key only: [`settle_units`] reads its value again in
/// its own batch (a choice changed between two batches is noted as it is then, never as listed).
#[derive(Debug)]
pub enum Unit {
    Face(i64),
    Names(i64),
    /// A `cover:<person>:<account>` setting.
    Cover(String),
    /// A "Not duplicates" pair (account, a, b).
    Apart(String, String, String),
    /// A Keep-all group (account, mark).
    Keepall(String, String),
}

/// What the settle has to look at (a read only), and the items skipped from the start (named):
/// accounts that can't be a key, merge records that never get a line.
pub fn settle_plan(c: &Connection) -> rusqlite::Result<(Vec<Unit>, BTreeSet<String>)> {
    let mut skipped = BTreeSet::new();
    let mut units = Vec::new();
    let has_ok: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'face_confirmed'", [], |r| r.get(0))?;
    let ok = if has_ok > 0 { " OR id IN (SELECT face FROM face_confirmed)" } else { "" };
    let faces: Vec<i64> = q(
        c,
        &format!(
            "SELECT id FROM faces WHERE fk IS NOT NULL OR (person IS NOT NULL AND COALESCE(auto, 0) = 0)
             OR COALESCE(hidden, 0) != 0 OR id IN (SELECT face FROM face_not){ok} ORDER BY id"
        ),
        |r| r.get(0),
    )?;
    units.extend(faces.into_iter().map(Unit::Face));
    for p in q(c, "SELECT person FROM person_names UNION SELECT person FROM person_sid ORDER BY 1", |r| r.get::<_, i64>(0))? {
        units.push(Unit::Names(p));
    }
    for u in q(c, "SELECT DISTINCT user FROM person_names ORDER BY user", |r| r.get::<_, String>(0))? {
        if odd(&u) {
            skipped.insert(format!("names of account {u:?}: an account name with ':' can't be a line key"));
        }
    }
    for k in q(c, "SELECT k FROM settings WHERE k LIKE 'cover:%' ORDER BY k", |r| r.get::<_, String>(0))? {
        units.push(Unit::Cover(k));
    }
    let mut groups = BTreeSet::new();
    for (u, a, b) in q(c, "SELECT user, a, b FROM lookalike_dismissed ORDER BY user, a, b", three)? {
        if odd(&u) {
            skipped.insert(format!("marks of account {u:?}: an account name with ':' can't be a line key"));
        } else if a.starts_with("x:") || a.starts_with("r:") {
            groups.insert((u, a));
        } else {
            units.push(Unit::Apart(u, a, b));
        }
    }
    units.extend(groups.into_iter().map(|(u, a)| Unit::Keepall(u, a)));
    for (id, _, _, k) in merge_records(c)? {
        // An answer that only said "not Sam" (card 650) merged nobody: its faces' lines say it all.
        if k.as_ref().is_some_and(|k| k.faces.is_empty() && !k.no.is_empty()) {
            continue;
        }
        if k.as_ref().is_none_or(|k| k.mid.is_empty()) {
            skipped.insert(format!("merge #{id}: made before card 332 (no line id); it stays in the index and Undo still works"));
        } else if let Some(k) = k
            && merge_cleared(c, &k.mid)?
        {
            skipped.insert(format!("merge #{id}: its line was cleared by \"Delete all face data… Everyone\"; the record stays in the index"));
        }
    }
    Ok((units, skipped))
}

/// The settle's lines for `units`, each read again now (run inside the caller's transaction). A
/// mark row or setting gone since the plan writes nothing (its writer noted the removal).
pub fn settle_units(c: &Connection, units: &[Unit], skipped: &mut BTreeSet<String>) -> rusqlite::Result<()> {
    let faces: Vec<i64> = units.iter().filter_map(|u| if let Unit::Face(f) = u { Some(*f) } else { None }).collect();
    dx::note_faces(c, &faces, "")?;
    for unit in units {
        match unit {
            Unit::Face(_) => {}
            Unit::Names(p) => {
                dx::note_names(c, *p, "")?;
            }
            Unit::Cover(k) => {
                let Some(v) = c.query_row("SELECT v FROM settings WHERE k = ?1", [k], |r| r.get::<_, String>(0)).optional()? else { continue };
                let Some((p, u, f)) = cover_of(k, &v).filter(|x| !odd(&x.1)) else {
                    skipped.insert(format!("chosen picture {k}: the setting can't be keyed"));
                    continue;
                };
                match face_person(c, f)? {
                    Some(q) if q == Some(p) => {
                        dx::note_cover(c, p, &u, Some(f), &u)?;
                    }
                    Some(_) => {
                        // Someone else's face now: the People page shows the choice again once the
                        // face is back with this person (an Undo), so it waits; never a null line.
                        skipped.insert(format!("chosen picture {k}: its face is not this person's now (waits; never a removal)"));
                    }
                    None => {
                        skipped.insert(format!("chosen picture {k}: its face is not there now (waits; never a removal)"));
                    }
                }
            }
            Unit::Apart(u, a, b) => {
                let there = c
                    .query_row("SELECT 1 FROM lookalike_dismissed WHERE user = ?1 AND a = ?2 AND b = ?3", [u, a, b], |_| Ok(()))
                    .optional()?
                    .is_some();
                if there {
                    dx::note_value(c, &format!("apart:{u}:{a}:{b}"), Value::Bool(true), u)?;
                }
            }
            Unit::Keepall(u, a) => {
                let ids: Vec<String> = c
                    .prepare_cached("SELECT b FROM lookalike_dismissed WHERE user = ?1 AND a = ?2 ORDER BY b")?
                    .query_map([u, a], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                if !ids.is_empty() {
                    dx::note_value(c, &format!("keepall:{u}:{a}"), Value::from(ids), u)?;
                }
            }
        }
    }
    Ok(())
}

/// The file text: the header, then every line in the index with a rowid above `since` (the move
/// uses 0: all of them, S3/S4-era lines included).
pub fn export(c: &Connection, since: i64) -> rusqlite::Result<Vec<u8>> {
    export_as(c, since, None)
}

/// [`export`] with the file's id in its header (the move: `decisions_moved` names that id).
fn export_as(c: &Connection, since: i64, file: Option<&str>) -> rusqlite::Result<Vec<u8>> {
    let mut out = match file {
        Some(f) => serde_json::json!({ "format": FORMAT, "file": f }).to_string().into_bytes(),
        None => format!("{{\"format\":{FORMAT}}}").into_bytes(),
    };
    let mut st = c.prepare("SELECT line FROM decision_line WHERE rowid > ?1 ORDER BY rowid")?;
    for l in st.query_map([since], |r| r.get::<_, String>(0))? {
        out.push(b'\n');
        out.extend(l?.as_bytes());
    }
    Ok(out)
}

type Item = (String, String, String);

fn item(kind: &str, account: &str, what: String) -> Item {
    (kind.to_string(), account.to_string(), what)
}

fn stored_fk(c: &Connection, id: i64) -> rusqlite::Result<String> {
    Ok(c.query_row("SELECT fk FROM faces WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0)).optional()?.flatten().unwrap_or_else(|| "?".into()))
}

fn sid_of(c: &Connection, p: i64) -> rusqlite::Result<String> {
    Ok(c.query_row("SELECT sid FROM person_sid WHERE person = ?1", [p], |r| r.get(0)).optional()?.unwrap_or_else(|| "?".into()))
}

/// Every decision as the tables hold it, one item each (a Keep-all group: one per file id).
fn table_items(c: &Connection) -> rusqlite::Result<BTreeSet<Item>> {
    let mut out = BTreeSet::new();
    for id in q(c, "SELECT id FROM faces ORDER BY id", |r| r.get::<_, i64>(0))? {
        if let Some(v) = dx::face_now(c, id)?.filter(|v| !v.is_null()) {
            out.insert(item("face", "", format!("{}={v}", stored_fk(c, id)?)));
        }
    }
    for (p, u, n) in
        q(c, "SELECT person, user, name FROM person_names", |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
    {
        if !odd(&u) {
            out.insert(item("name", &u, format!("{}={}", sid_of(c, p)?, Value::String(n))));
        }
    }
    for (k, v) in q(c, "SELECT k, v FROM settings WHERE k LIKE 'cover:%'", two)? {
        if let Some((p, u, f)) = cover_of(&k, &v).filter(|x| !odd(&x.1))
            && face_person(c, f)? == Some(Some(p))
        {
            out.insert(item("cover", &u, format!("{}={}", sid_of(c, p)?, stored_fk(c, f)?)));
        }
    }
    for (u, a, b) in q(c, "SELECT user, a, b FROM lookalike_dismissed", three)? {
        if odd(&u) {
            continue;
        }
        if a.starts_with("x:") || a.starts_with("r:") {
            out.insert(item("keepall", &u, format!("{a}|{b}")));
        } else {
            out.insert(item("apart", &u, format!("{a}:{b}")));
        }
    }
    for (_, p, undone, k) in merge_records(c)? {
        let Some(k) = k.filter(|k| !k.mid.is_empty()) else { continue };
        if merge_cleared(c, &k.mid)? {
            continue;
        }
        out.insert(item("merge", "", if undone { format!("{}=undone", k.mid) } else { format!("{}={}/{}", k.mid, sid_of(c, p)?, k.faces.len()) }));
    }
    Ok(out)
}

/// The same items as the heads say them (applied against the faces in `c`). A face line whose face
/// isn't found is waiting, not counted (a face missing for now is never a removal).
fn line_items(c: &Connection, h: &HashMap<String, Line>) -> rusqlite::Result<BTreeSet<Item>> {
    let mut out = BTreeSet::new();
    let mut faces: HashMap<i64, &Line> = HashMap::new();
    // Chosen pictures that wait (the setting's face is gone or someone else's now): left out here
    // as in the tables, so a line written while the choice held stays and is not counted.
    let mut waiting = std::collections::HashSet::new();
    for (k, v) in q(c, "SELECT k, v FROM settings WHERE k LIKE 'cover:%'", two)? {
        if let Some((p, u, f)) = cover_of(&k, &v)
            && face_person(c, f)? != Some(Some(p))
        {
            waiting.insert(format!("cover:{u}:{}", sid_of(c, p)?));
        }
    }
    for (k, l) in h {
        if waiting.contains(k) {
            continue;
        }
        let Some((kind, rest)) = k.split_once(':') else { continue };
        match kind {
            "face" => {
                if let Some(id) = dx::match_fk(c, rest)?
                    && faces.get(&id).is_none_or(|b| (l.at, &l.id) > (b.at, &b.id))
                {
                    faces.insert(id, l);
                }
            }
            "name" if !l.v.is_null() => {
                let Some((u, s)) = rest.rsplit_once(':') else { continue };
                if !odd(u) {
                    out.insert(item(kind, u, format!("{s}={}", l.v)));
                }
            }
            "cover" if !l.v.is_null() => {
                let Some((u, s)) = rest.rsplit_once(':') else { continue };
                if odd(u) {
                    continue;
                }
                let Some(fk) = l.v.as_str() else {
                    out.insert(item(kind, u, format!("{s}={}", l.v)));
                    continue;
                };
                // A chosen face not there now waits (as face lines do); one that is someone
                // else's now is no chosen picture (as the People page shows it).
                let Some(id) = dx::match_fk(c, fk)? else { continue };
                if face_person(c, id)?.flatten().map(|p| sid_of(c, p)).transpose()?.as_deref() == Some(s) {
                    out.insert(item(kind, u, format!("{s}={}", stored_fk(c, id)?)));
                }
            }
            "apart" if !l.v.is_null() => {
                let Some((u, ab)) = rest.split_once(':') else { continue };
                out.insert(item("apart", u, if l.v == Value::Bool(true) { ab.to_string() } else { format!("{ab}={}", l.v) }));
            }
            "keepall" if !l.v.is_null() => {
                let Some((u, mark)) = rest.split_once(':') else { continue };
                match l.v.as_array() {
                    Some(ids) => out.extend(ids.iter().map(|i| item("keepall", u, format!("{mark}|{}", i.as_str().unwrap_or("?"))))),
                    None => {
                        out.insert(item("keepall", u, format!("{mark}={}", l.v)));
                    }
                }
            }
            "merge" if !l.v.is_null() => {
                let n = l.v.get("faces").and_then(Value::as_array).map_or(0, Vec::len);
                let what = if l.v.get("undone") == Some(&Value::Bool(true)) {
                    format!("{rest}=undone")
                } else {
                    format!("{rest}={}/{n}", l.v.get("into").and_then(Value::as_str).unwrap_or("?"))
                };
                out.insert(item("merge", "", what));
            }
            _ => {}
        }
    }
    for (id, l) in faces {
        if !l.v.is_null() {
            out.insert(item("face", "", format!("{}={}", stored_fk(c, id)?, l.v)));
        }
    }
    Ok(out)
}

fn digest(h: &HashMap<String, Line>) -> String {
    let mut v: Vec<(&String, String)> = h.iter().map(|(k, l)| (k, l.v.to_string())).collect();
    v.sort();
    let mut d = Sha256::new();
    for (k, val) in v {
        d.update(k.as_bytes());
        d.update([0u8]);
        d.update(val.as_bytes());
        d.update([0u8]);
    }
    hex::encode(d.finalize())
}

fn counts(items: &BTreeSet<Item>) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for (k, a, _) in items {
        *m.entry(format!("{k} {a}").trim_end().to_string()).or_default() += 1;
    }
    m
}

/// Reads `file` back and checks it against the tables of `c` (nothing written).
pub fn check(c: &Connection, file: &[u8], skipped: Vec<String>) -> rusqlite::Result<Report> {
    let mut rep = Report { skipped, ..Report::default() };
    let lines = match parse(file) {
        Ok(Read::Lines { lines, skipped: 0 }) => lines,
        Ok(Read::Lines { skipped, .. }) => {
            rep.problems.push(format!("{skipped} lines of the file text don't read back"));
            return Ok(rep);
        }
        Ok(Read::Newer(f)) => {
            rep.problems.push(format!("the file text reads as format {f}"));
            return Ok(rep);
        }
        Ok(Read::Missing) | Err(_) => {
            rep.problems.push("the file text has no header".into());
            return Ok(rep);
        }
    };
    let from_file = heads(&lines);
    let in_ix: Vec<Line> =
        q(c, "SELECT line FROM decision_line", |r| r.get::<_, String>(0))?.iter().filter_map(|s| serde_json::from_str(s).ok()).collect();
    if digest(&from_file) != digest(&heads(&in_ix)) {
        rep.problems.push("digest: the heads in the file text differ from the heads in the index".into());
    }
    let (want, got) = (table_items(c)?, line_items(c, &from_file)?);
    let (cw, cg) = (counts(&want), counts(&got));
    for k in cw.keys().chain(cg.keys()) {
        let n = (cw.get(k).copied().unwrap_or(0), cg.get(k).copied().unwrap_or(0));
        if n.0 != n.1 && !rep.counts.contains_key(k) {
            rep.problems.push(format!("count {k}: tables {}, lines {}", n.0, n.1));
        }
        rep.counts.insert(k.clone(), n);
    }
    let differ: Vec<&Item> = want.symmetric_difference(&got).collect();
    if !differ.is_empty() {
        let first: Vec<String> = differ.iter().take(5).map(|(k, a, _)| format!("{k} {a}").trim_end().to_string()).collect();
        rep.problems.push(format!("round trip: {} items differ ({})", differ.len(), first.join(", ")));
    }
    Ok(rep)
}

/// The move's export and check on `c`: [`settle_all`] in one transaction, then [`export`] of every
/// line and [`check`].
pub fn run(c: &Connection) -> rusqlite::Result<Report> {
    let before: i64 = c.query_row("SELECT COALESCE(MAX(rowid), 0) FROM decision_line", [], |r| r.get(0))?;
    let tx = c.unchecked_transaction()?;
    let skipped = settle_all(&tx)?;
    tx.commit()?;
    let written: i64 = c.query_row("SELECT COUNT(*) FROM decision_line WHERE rowid > ?1", [before], |r| r.get(0))?;
    let file = export(c, 0)?;
    let mut rep = check(c, &file, skipped)?;
    rep.written = usize::try_from(written).unwrap_or(0);
    Ok(rep)
}

/// The index file at `path` copied into memory (opened read-only and immutable: nothing on disk
/// is written, no `-wal`/`-shm` made). Use a checkpointed copy, such as a nightly index copy.
fn copy_to_memory(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_in_memory_with_flags(OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_URI)?;
    let p = path.to_string_lossy().replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    c.execute("ATTACH DATABASE ?1 AS src", [format!("file:{p}?mode=ro&immutable=1")])?;
    let made = q(
        &c,
        "SELECT type, name, sql FROM src.sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%'
         ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'index' THEN 2 ELSE 3 END",
        three,
    )?;
    // Tables first, filled, then indexes and anything else (no trigger fires on the copy).
    for (ty, name, sql) in made {
        c.execute_batch(&sql)?;
        if ty == "table" {
            let n = name.replace('"', "\"\"");
            c.execute_batch(&format!("INSERT INTO main.\"{n}\" SELECT * FROM src.\"{n}\";"))?;
        }
    }
    c.execute_batch("DETACH DATABASE src;")?;
    Ok(c)
}

/// `starsheets-server photos-decisions --dry-run --index PATH`: the move's export and check on an
/// in-memory copy of the index at `path`; writes nothing.
pub fn dry_run(path: &Path) -> Result<Report, String> {
    // The copy is opened immutable, which ignores a `-wal`: a non-empty one means a stale view.
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    match std::fs::metadata(&wal) {
        Ok(m) if m.len() == 0 => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => return Err(format!("{} has a non-empty -wal beside it: use a checkpointed copy (such as a nightly index copy)", path.display())),
        Err(e) => return Err(format!("can't tell whether {} has a -wal beside it: {e}", path.display())),
    }
    let c = copy_to_memory(path).map_err(|e| format!("can't read the index copy {}: {e}", path.display()))?;
    run(&c).map_err(|e| format!("dry run stopped: {e}"))
}

// ---- S5b: the gated move ----
//
// | step | written before the next step                       | crash here: the next run                     |
// |------|----------------------------------------------------|----------------------------------------------|
// | 0    | nothing (`decisions_moved` set: stop, a no-op)      | -                                            |
// | 1    | local tmp copy; `pre332.sqlite.tmp` in .starsheets  | makes the copy again (fixed tmp names)       |
// | 1b   | `photos-index-pre332-<UTC>.sqlite` (checked)        | finds it (setting or folder): no 2nd copy    |
// | 2    | `decision_line` rows (settle_all, one transaction)  | writes 0 more (the heads are there)          |
// | 3    | `photos-decisions.jsonl.tmp` (synced, read back)    | writes the tmp again (truncated first)       |
// | 4    | renamed: the file, or `.check-failed-<UTC>` (kept)  | file there, setting unset: its ids are all   |
// |      |                                                    | in the new tmp, so the new one replaces it   |
// | 5    | `decisions_moved` = the header's file id            | stop: a no-op                                |
// No index table row is deleted or changed (settle_all writes lines, `faces.fk` and `person_sid` only).

/// The decision file in the store's settings folder (`.starsheets/`).
pub const FILE: &str = "photos-decisions.jsonl";
const BACKUP: &str = "photos-index-pre332-";
const MOVED: &str = "decisions_moved";
const BACKED: &str = "decisions_backup";

/// How a move ended.
#[derive(Debug)]
pub enum Moved {
    /// `decisions_moved` was set already: nothing done.
    Already,
    /// Nothing to move yet, as in a new, empty data folder (what is checked: `Photos::nothing_yet`).
    /// The next start tries again.
    NothingYet,
    Done(Report),
    /// The check failed: the file text is kept under this name, Photos stays on the index.
    CheckFailed(Report, std::path::PathBuf),
    /// Stopped before the file (too little room, a bad backup, an unreadable folder or setting).
    Refused(String),
}

/// The points a test can crash at (or tamper with the file named).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Vacuumed,
    BackupCopied,
    BackedUp,
    Settled,
    TmpWritten,
    Checked,
    Renamed,
}

#[cfg(test)]
type Hook = Box<dyn FnMut(Step, &Path) -> bool>;

#[cfg(test)]
thread_local! {
    /// Called at each [`Step`] with the file just written; `true` = crash there.
    pub static HOOK: std::cell::RefCell<Option<Hook>> = std::cell::RefCell::new(None);
    /// Free bytes every folder reports instead of the real number.
    pub static FREE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// Free bytes per folder (`None` from it = can't tell), ahead of [`FREE`].
    pub static FREE_IN: std::cell::RefCell<Option<FreeIn>> = std::cell::RefCell::new(None);
}

#[cfg(test)]
type FreeIn = Box<dyn Fn(&Path) -> Option<u64>>;

fn at(step: Step, p: &Path) -> Result<(), String> {
    #[cfg(test)]
    if HOOK.with(|h| h.borrow_mut().as_mut().is_some_and(|f| f(step, p))) {
        return Err(format!("crash at {step:?}"));
    }
    let _ = (step, p);
    Ok(())
}

fn free(dir: &Path) -> Option<u64> {
    #[cfg(test)]
    if let Some(f) = FREE_IN.with(|h| h.borrow().as_ref().map(|f| f(dir))) {
        return f;
    }
    #[cfg(test)]
    if let Some(f) = FREE.with(std::cell::Cell::get) {
        return Some(f);
    }
    super::index_copy::free_bytes(dir)
}

/// `dir` has at least `need` bytes free (`what` says for what); unknown counts as not.
fn room(dir: &Path, need: u64, what: &str) -> Result<(), String> {
    match free(dir) {
        Some(f) if f >= need => Ok(()),
        Some(f) => Err(format!("{f} bytes free in {}, {need} needed ({what})", dir.display())),
        None => Err(format!("can't tell how much free space {} has", dir.display())),
    }
}

/// `check-failed-*` texts kept in the settings folder: the newest this many.
const KEEP_FAILED: usize = 3;

/// Removes `check-failed-*` texts in `meta` beyond the newest [`KEEP_FAILED`] (names carry the
/// UTC time, so newest = largest). A folder or entry that can't be read: nothing removed.
fn prune_failed(meta: &Path) {
    let pre = format!("{FILE}.check-failed-");
    let Ok(rd) = std::fs::read_dir(meta) else { return };
    let mut found = Vec::new();
    for e in rd {
        let Ok(e) = e else { return };
        if let Some(n) = e.file_name().to_str().filter(|n| n.starts_with(&pre)) {
            found.push(n.to_string());
        }
    }
    found.sort_unstable_by(|a, b| b.cmp(a));
    for n in found.into_iter().skip(KEEP_FAILED) {
        let _ = std::fs::remove_file(meta.join(n));
    }
}

/// Bytes of `p`; a missing file is 0 only when `missing_ok` (any other error: unknown, stop).
fn bytes_of(p: &Path, missing_ok: bool) -> Result<u64, String> {
    match std::fs::metadata(p) {
        Ok(m) => Ok(m.len()),
        Err(e) if missing_ok && e.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(format!("can't read the size of {}: {e}", p.display())),
    }
}

/// Tables every photo index has; a pre-332 copy must hold each, readable to the end.
const INDEX_TABLES: [&str; 5] = ["faces", "people", "person_names", "settings", "decision_line"];

/// Whether `p` is a whole photo index, not only a file SQLite opens: an empty or cut-short file
/// opens as an empty database and passes `quick_check` (data review #1116). Its size must be
/// exactly what its header says (page size x page count, both non-zero) and every table of
/// [`INDEX_TABLES`] must read to the end. Any doubt: false (a fresh backup is made).
fn whole_index(p: &Path) -> bool {
    use std::io::Read as _;
    let mut head = [0u8; 100];
    let Ok(len) = std::fs::metadata(p).map(|m| m.len()) else { return false };
    if std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut head)).is_err() || &head[..16] != b"SQLite format 3\0" {
        return false;
    }
    let page = match u16::from_be_bytes([head[16], head[17]]) {
        1 => 65536,
        n => u64::from(n),
    };
    let pages = u64::from(u32::from_be_bytes([head[28], head[29], head[30], head[31]]));
    if page < 512 || pages == 0 || len != page * pages {
        return false;
    }
    let Ok(c) = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else { return false };
    INDEX_TABLES.iter().all(|t| c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).is_ok())
}

fn get(c: &Connection, k: &str) -> Result<Option<String>, String> {
    c.query_row("SELECT v FROM settings WHERE k = ?1", [k], |r| r.get(0)).optional().map_err(|e| format!("can't read the setting {k}: {e}"))
}

fn put(c: &Connection, k: &str, v: &str) -> Result<(), String> {
    c.execute("INSERT INTO settings(k, v) VALUES(?1, ?2) ON CONFLICT(k) DO UPDATE SET v = excluded.v", [k, v])
        .map(drop)
        .map_err(|e| format!("can't set {k}: {e}"))
}

fn utc() -> String {
    chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ").to_string()
}

impl super::Photos {
    /// The gated move (card 332 S5b; S6a calls it at start): backup, file text, read back, check,
    /// then the file or `check-failed-*`. Logs one plain line. Never deletes or changes a mark.
    pub fn move_decisions(&self) -> Moved {
        told(self.move_steps())
    }

    /// The gated move once more although `decisions_moved` is set: the file went missing while
    /// the settings folder is there (removed by hand or lost by a restore). Never a bare create.
    pub fn move_decisions_again(&self) -> Moved {
        told(self.gated().unwrap_or_else(Moved::Refused))
    }

    /// The list of files (`index.json`) is missing, and Photos' own list has no picture and no
    /// decision. That is a new, empty data folder, but the folder itself isn't looked at: it is also
    /// true when `index.json` is missing while files exist and Photos' own list is empty. Any other
    /// error, of the file or of the database: false.
    fn nothing_yet(&self) -> bool {
        std::fs::metadata(self.meta.join("index.json")).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            && self
                .with_db(|ix| {
                    let sql = "SELECT NOT EXISTS(SELECT 1 FROM photos) AND NOT EXISTS(SELECT 1 FROM decision_line)";
                    ix.conn().query_row(sql, [], |r| r.get(0))
                })
                .unwrap_or(false)
    }

    fn move_steps(&self) -> Moved {
        match self.with_db(|ix| get(ix.conn(), MOVED)) {
            Ok(Some(_)) => return Moved::Already,
            Ok(None) => {}
            Err(e) => return Moved::Refused(e),
        }
        if self.nothing_yet() {
            return Moved::NothingYet;
        }
        match self.gated() {
            Ok(m) => m,
            Err(e) => Moved::Refused(e),
        }
    }
}

/// Logs one plain line for how a move ended.
fn told(r: Moved) -> Moved {
    if let Some(line) = r.line() {
        eprintln!("{line}");
    }
    r
}

impl Moved {
    /// The log line for how the move ended; none when there is nothing to say.
    pub(super) fn line(&self) -> Option<String> {
        Some(match self {
            Moved::Already | Moved::NothingYet => return None,
            Moved::Done(rep) => {
                format!("Photos: decisions moved to {FILE}: {} lines, {} written now", rep.counts.values().map(|n| n.1).sum::<usize>(), rep.written)
            }
            Moved::CheckFailed(rep, p) => format!(
                "Photos: decisions not moved, the check failed ({}); kept as {}; Photos stays on the index",
                rep.problems.join("; "),
                p.display()
            ),
            Moved::Refused(why) => format!("Photos: decisions not moved: {why}; tried again at the next start"),
        })
    }
}

impl super::Photos {
    fn gated(&self) -> Result<Moved, String> {
        let meta = self.meta.clone();
        self.backed_up()?;
        // 2. Lines for every decision, the file text, and a snapshot to check against.
        self.export_and_check(&meta)
    }

    /// Step 1 of the move (also run before the file's lines are taken in, so the copy is of the
    /// index as it was): the settings folder is there, room, one checked copy of the index.
    pub(super) fn backed_up(&self) -> Result<(), String> {
        let meta = self.meta.clone();
        let index = self.cache.join("index.sqlite");
        if !std::fs::metadata(meta.join("index.json")).map_err(|e| format!("the store's settings folder isn't readable: {e}"))?.is_file() {
            return Err("the store's settings folder has no index.json".into());
        }
        let need = 2 * (bytes_of(&index, false)? + bytes_of(&index.with_file_name("index.sqlite-wal"), true)?);
        room(&self.cache, need, "twice the index")?;
        // 1. One checked copy of the index from before the move (one found in the folder after a
        // crash before its setting gets named in the setting now). Only a new copy needs room for
        // twice the index in the settings folder; the file's own room is asked below.
        match self.backup_there(&meta)? {
            Some(n) => self.with_db(|ix| put(ix.conn(), BACKED, &n))?,
            None => {
                room(&meta, need, "twice the index")?;
                self.backup(&meta)?
            }
        }
        Ok(())
    }

    fn export_and_check(&self, meta: &Path) -> Result<Moved, String> {
        let meta = meta.to_path_buf();
        let id = super::decisions::new_id();
        let snap = self.cache.join("photos-decisions-check.sqlite");
        let (text, skipped, written) = self
            .with_db(|ix| -> rusqlite::Result<_> {
                let c = ix.conn();
                let before: i64 = c.query_row("SELECT COALESCE(MAX(rowid), 0) FROM decision_line", [], |r| r.get(0))?;
                let tx = c.unchecked_transaction()?;
                let skipped = settle_all(&tx)?;
                tx.commit()?;
                let written: i64 = c.query_row("SELECT COUNT(*) FROM decision_line WHERE rowid > ?1", [before], |r| r.get(0))?;
                let text = export_as(c, 0, Some(&id))?;
                ix.vacuum_into(&snap)?;
                Ok((text, skipped, usize::try_from(written).unwrap_or(0)))
            })
            .map_err(|e| format!("the export stopped: {e}"))?;
        at(Step::Settled, &snap)?;
        if let Err(e) = room(&meta, text.len() as u64, "the decision file") {
            let _ = std::fs::remove_file(&snap);
            return Err(e);
        }
        // 3. The file text, synced, read back.
        let tmp = meta.join(format!("{FILE}.tmp"));
        crate::store::write_synced(&tmp, &text).map_err(|e| format!("can't write {}: {e}", tmp.display()))?;
        at(Step::TmpWritten, &tmp)?;
        let back = std::fs::read(&tmp).map_err(|e| format!("can't read {} back: {e}", tmp.display()))?;
        // 4. The check, against the snapshot (no lock held).
        let c = Connection::open(&snap).map_err(|e| format!("can't open the snapshot: {e}"))?;
        let mut rep = check(&c, &back, skipped).map_err(|e| format!("the check stopped: {e}"))?;
        drop(c);
        let _ = std::fs::remove_file(&snap);
        rep.written = written;
        if back != text {
            rep.problems.push("the file read back differs from what was written".into());
        }
        let fin = meta.join(FILE);
        if let Some(p) = there_already(&fin, &back) {
            rep.problems.push(p);
        }
        at(Step::Checked, &tmp)?;
        if !rep.ok() {
            let aside = meta.join(format!("{FILE}.check-failed-{}", utc()));
            std::fs::rename(&tmp, &aside).map_err(|e| format!("the check failed and the file text couldn't be kept aside: {e}"))?;
            crate::store::sync_dir(&meta);
            prune_failed(&meta);
            return Ok(Moved::CheckFailed(rep, aside));
        }
        // 5. Into place, then the setting.
        std::fs::rename(&tmp, &fin).map_err(|e| format!("can't put {FILE} in place: {e}"))?;
        crate::store::sync_dir(&meta);
        at(Step::Renamed, &fin)?;
        self.with_db(|ix| put(ix.conn(), MOVED, &id))?;
        Ok(Moved::Done(rep))
    }

    /// The name of a checked pre-move copy in `meta`: the one the setting names, else any in the
    /// folder (a crash after its rename, before the setting). Folder unreadable: unknown, stop.
    fn backup_there(&self, meta: &Path) -> Result<Option<String>, String> {
        let mut names: Vec<String> = self.with_db(|ix| get(ix.conn(), BACKED))?.into_iter().collect();
        let rd = std::fs::read_dir(meta).map_err(|e| format!("can't list {}: {e}", meta.display()))?;
        let mut found = Vec::new();
        for e in rd {
            let n = e.map_err(|e| format!("can't list {}: {e}", meta.display()))?.file_name().to_string_lossy().into_owned();
            if n.starts_with(BACKUP) && n.ends_with(".sqlite") {
                found.push(n);
            }
        }
        found.sort_unstable_by(|a, b| b.cmp(a));
        names.extend(found);
        Ok(names.into_iter().find(|n| super::index_copy::check(&meta.join(n)) && whole_index(&meta.join(n))))
    }

    /// Step 1: `VACUUM INTO` a local tmp (the only part under the index lock), copy it into
    /// `meta` as a fixed tmp name, `quick_check` that copy, then rename it and set the setting.
    fn backup(&self, meta: &Path) -> Result<(), String> {
        let local = self.cache.join("photos-index-pre332.sqlite.tmp");
        self.with_db(|ix| ix.vacuum_into(&local)).map_err(|e| format!("the backup copy failed: {e}"))?;
        at(Step::Vacuumed, &local)?;
        let tmp = meta.join("photos-index-pre332.sqlite.tmp");
        let copied = std::fs::copy(&local, &tmp).and_then(|_| super::index_copy::sync_file(&tmp));
        let _ = std::fs::remove_file(&local);
        copied.map_err(|e| format!("can't copy the backup into {}: {e}", meta.display()))?;
        at(Step::BackupCopied, &tmp)?;
        if !super::index_copy::check(&tmp) {
            let _ = std::fs::remove_file(&tmp);
            return Err("the backup copy failed its check".into());
        }
        let name = format!("{BACKUP}{}.sqlite", utc());
        std::fs::rename(&tmp, meta.join(&name)).map_err(|e| format!("can't name the backup copy: {e}"))?;
        crate::store::sync_dir(meta);
        at(Step::BackedUp, &meta.join(&name))?;
        self.with_db(|ix| put(ix.conn(), BACKED, &name))
    }
}

/// Why the decision file already at `fin` must not be replaced by `text`, if so: only a file whose
/// every line is in `text` (a crash after the rename, before the setting) may be. Unreadable =
/// unknown: keep it.
fn there_already(fin: &Path, text: &[u8]) -> Option<String> {
    match std::fs::symlink_metadata(fin) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => return Some(format!("can't tell whether {FILE} is there: {e}")),
        Ok(_) => {}
    }
    let ours: BTreeSet<String> = match parse(text) {
        Ok(Read::Lines { lines, .. }) => lines.into_iter().map(|l| l.id).collect(),
        _ => BTreeSet::new(),
    };
    match std::fs::read(fin).map(|b| parse(&b)) {
        Ok(Ok(Read::Missing)) => None,
        Ok(Ok(Read::Lines { lines, skipped: 0 })) if lines.iter().all(|l| ours.contains(&l.id)) => None,
        _ => Some(format!("{FILE} is there already with lines this index doesn't hold (kept)")),
    }
}
