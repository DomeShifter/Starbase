//! IMPORTRANGE, the server's side: reading a range of another spreadsheet for a person.
//!
//! A formula never fetches by itself (every tab must work out the same values), so the server
//! reads the source range and gives every tab the same snapshot (see `live.rs`). This file
//! works out which file a formula names, checks that the person asking may read it, and reads
//! the values.
//!
//! Whose permission counts: the person whose change wrote the formula. Opening a file, or
//! editing something else in it, never fetches anything for you, so nobody can get your data
//! by sharing a file with a ready-made formula in it.

use std::sync::Arc;

use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef, Value};
use gridcraft_engine::model::Workbook;
use serde_json::{Value as Json, json};

use crate::Shared;
use crate::auth::User;
use crate::sharing::{self, Role};
use crate::store::Store;

/// Most cells one import holds (the engine's `IMPORT_MAX_CELLS`).
pub const MAX_CELLS: u64 = 50_000;
/// Largest source file read from disk for an import.
const MAX_FILE: u64 = 64 * 1024 * 1024;
/// File types a range can be read from.
const TYPES: [&str; 6] = [".xlsx", ".xlsm", ".xls", ".ods", ".csv", ".tsv"];

/// Why an import can't be delivered, by the names the engine's `imports.set` takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    /// No such file, not a spreadsheet, or the person may not read it: one answer for all, so
    /// the error never says that a private file exists.
    NotFound,
    BadRange,
    TooLarge,
    /// The formula names the file it is in.
    Circular,
    /// Nobody who may read the source has pressed Allow access for this file yet (or the one who
    /// did can't read it any more).
    NeedsAccess,
}

impl Fail {
    pub fn name(self) -> &'static str {
        match self {
            Fail::NotFound => "notFound",
            Fail::BadRange => "badRange",
            Fail::TooLarge => "tooLarge",
            Fail::Circular => "circular",
            Fail::NeedsAccess => "needsAccess",
        }
    }
}

/// The file id in what a formula gives as its source: a link to the file (`…?file=<id>`, as
/// Share gives it) or the id alone.
pub fn file_id(source: &str) -> Option<String> {
    let source = source.trim();
    let id = match source.split_once('?') {
        Some((_, query)) => query.split('#').next().unwrap_or_default().split('&').find_map(|p| p.strip_prefix("file="))?,
        None => source,
    };
    let ok = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| id.to_string())
}

/// The sheet (when named) and the cells of a range text: `Sheet1!A1:C10`, `'My sheet'!A:C`.
fn split_range(text: &str) -> (Option<String>, &str) {
    match text.rsplit_once('!') {
        Some((sheet, cells)) => {
            let name = sheet.trim();
            let name = match name.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')) {
                Some(quoted) => quoted.replace("''", "'"),
                None => name.to_string(),
            };
            (Some(name), cells.trim())
        }
        None => (None, text.trim()),
    }
}

/// The cells a range text names: `A1`, `A1:B2`, `A:C`, `2:5`, and open at the bottom or the
/// right (`A2:C`, `A2:5`) as Google Sheets accepts.
fn parse_cells(cells: &str) -> Option<RangeRef> {
    if let Some(r) = RangeRef::parse(cells) {
        return Some(r);
    }
    let (a, b) = cells.split_once(':')?;
    let start = CellRef::parse(a)?;
    let b = b.strip_prefix('$').unwrap_or(b);
    if b.is_empty() {
        return None;
    }
    let end = if b.bytes().all(|c| c.is_ascii_alphabetic()) {
        CellRef::new(MAX_ROWS - 1, CellRef::parse(&format!("{b}1"))?.col)
    } else if b.bytes().all(|c| c.is_ascii_digit()) {
        CellRef::new(CellRef::parse(&format!("A{b}"))?.row, MAX_COLS - 1)
    } else {
        return None;
    };
    Some(RangeRef::new(start, end))
}

fn json_of(v: &Value) -> Json {
    match v {
        Value::Empty => Json::Null,
        Value::Number(n) => json!(*n),
        Value::Text(t) => json!(&**t),
        Value::Bool(b) => json!(*b),
        Value::Error(e) => json!({"error": e.as_str()}),
        // A cell holds one value; a list here is its first.
        Value::Array(a) => a.data.first().filter(|x| !matches!(x, Value::Array(_))).map(json_of).unwrap_or(Json::Null),
    }
}

/// The values of `range` in `wb`, as rows (what `imports.set` takes): values only, no formats,
/// as shown (formula results, spilled values). Without a sheet name it is the first sheet. A
/// range reaching past the sheet's content (`A:C`) ends where the content ends.
pub fn read_range(wb: &Workbook, range: &str) -> Result<Json, Fail> {
    let (sheet, cells) = split_range(range);
    if sheet.is_none() && parse_cells(cells).is_none() {
        return read_name(wb, cells);
    }
    let index = match sheet {
        Some(name) => wb.sheet_index(&name).ok_or(Fail::BadRange)?,
        None => 0,
    };
    read_cells(wb, index, cells)
}

/// A named range of the source (`cityPop`): workbook-level names, or the first sheet's own.
/// Only a name that stands for cells counts; a number, a formula or a LAMBDA is not a range.
fn read_name(wb: &Workbook, name: &str) -> Result<Json, Fail> {
    let defined = wb.name(name, 0).ok_or(Fail::BadRange)?;
    let formula = defined.formula.trim();
    let (sheet, cells) = split_range(formula);
    let index = wb.sheet_index(&sheet.ok_or(Fail::BadRange)?).ok_or(Fail::BadRange)?;
    read_cells(wb, index, cells)
}

fn read_cells(wb: &Workbook, index: usize, cells: &str) -> Result<Json, Fail> {
    let sh = wb.sheet(index).ok_or(Fail::BadRange)?;
    let r = parse_cells(cells).ok_or(Fail::BadRange)?;
    let (top, left) = (r.start.row.min(r.end.row), r.start.col.min(r.end.col));
    let (mut bottom, mut right) = (r.start.row.max(r.end.row), r.start.col.max(r.end.col));
    let used = sh.used_range();
    bottom = bottom.min(used.map_or(0, |u| u.end.row)).max(top);
    right = right.min(used.map_or(0, |u| u.end.col)).max(left);
    if u64::from(bottom - top + 1) * u64::from(right - left + 1) > MAX_CELLS {
        return Err(Fail::TooLarge);
    }
    let rows: Vec<Json> =
        (top..=bottom).map(|row| Json::Array((left..=right).map(|col| json_of(&sh.value(CellRef::new(row, col)))).collect())).collect();
    Ok(Json::Array(rows))
}

// ---------------------------------------------------------------- following source changes

/// Most cells one announcement names; more counts as "everything changed".
pub const CHANGED_MAX: usize = 1_000;

/// What changed in a source file since it last announced (card #73): the importing rooms read
/// again only the imports whose range touches it. Carries cell positions and names only, never
/// values: values are still read through `fetch_allowed` with the allower's rights.
#[derive(Clone, Debug, PartialEq)]
pub enum SourceChange {
    /// Too much to name, a sheet added, removed, renamed or moved, or a named range changed.
    Everything,
    Cells {
        /// (sheet name, sheet position, the cells): one cell, or from a spilling formula to the
        /// sheet's end (what it spills into can't be told from the cell alone).
        cells: Vec<(String, usize, RangeRef)>,
        /// The source's named ranges that cover any of those cells.
        names: Vec<String>,
    },
}

/// What changed between two versions of a source workbook. Cells whose result changed count:
/// a formula's cached result is part of the cell.
pub fn source_change(before: &Workbook, after: &Workbook) -> SourceChange {
    let same_sheets = before.sheets.len() == after.sheets.len()
        && before.sheets.iter().zip(&after.sheets).all(|(b, a)| b.uid.get() == a.uid.get() && b.name == a.name);
    if !same_sheets || before.names != after.names {
        return SourceChange::Everything;
    }
    let mut cells = Vec::new();
    for (index, (b, a)) in before.sheets.iter().zip(&after.sheets).enumerate() {
        if Arc::ptr_eq(a, b) {
            continue;
        }
        for at in a.cells.diff(&b.cells) {
            if cells.len() >= CHANGED_MAX {
                return SourceChange::Everything;
            }
            let spills = |c: Option<&gridcraft_engine::model::Cell>| c.is_some_and(|c| matches!(c.value, Value::Array(_)));
            let end = if spills(b.cells.get(at)) || spills(a.cells.get(at)) { CellRef::new(MAX_ROWS - 1, MAX_COLS - 1) } else { at };
            cells.push((a.name.clone(), index, RangeRef::new(at, end)));
        }
    }
    let names = after
        .names
        .iter()
        .filter(|n| {
            let (sheet, part) = split_range(n.formula.trim());
            let (Some(sheet), Some(r)) = (sheet, parse_cells(part)) else { return false };
            cells.iter().any(|(name, _, c)| name.eq_ignore_ascii_case(&sheet) && meet(c, &r))
        })
        .map(|n| n.name.clone())
        .collect();
    SourceChange::Cells { cells, names }
}

/// Whether two ranges share a cell (either may be written corner to corner either way round).
fn meet(a: &RangeRef, b: &RangeRef) -> bool {
    let span = |r: &RangeRef| (r.start.row.min(r.end.row), r.start.row.max(r.end.row), r.start.col.min(r.end.col), r.start.col.max(r.end.col));
    let ((t1, b1, l1, r1), (t2, b2, l2, r2)) = (span(a), span(b));
    t1 <= b2 && t2 <= b1 && l1 <= r2 && l2 <= r1
}

/// Whether an import of `range` (as its formula writes it: `Sheet1!A1:C9`, `A:C`, `2:5`,
/// `A2:C`, a named range) may read something `change` changed. A range that can't be read is
/// left alone (it stays an error until a sheet or name changes, which is "everything").
pub fn overlaps(range: &str, change: &SourceChange) -> bool {
    let SourceChange::Cells { cells, names } = change else { return true };
    let (sheet, part) = split_range(range);
    let Some(r) = parse_cells(part) else {
        return sheet.is_none() && names.iter().any(|n| n.eq_ignore_ascii_case(part));
    };
    cells.iter().any(|(name, index, c)| {
        let here = match &sheet {
            Some(s) => name.eq_ignore_ascii_case(s),
            None => *index == 0,
        };
        here && meet(c, &r)
    })
}
/// The source's workbook: as people have it open right now (changes not saved yet included),
/// else as it is on disk.
fn workbook(app: &Shared, id: &str) -> Result<Arc<Workbook>, Fail> {
    if let Some(wb) = app.rooms.live_workbook(id) {
        return Ok(wb);
    }
    let (path, bytes) = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        let path = app.store.path_of(id).ok().flatten().ok_or(Fail::NotFound)?;
        let full = app.store.full(&path);
        if std::fs::metadata(&full).map_err(|_| Fail::NotFound)?.len() > MAX_FILE {
            return Err(Fail::TooLarge);
        }
        let bytes = std::fs::read(&full).map_err(|_| Fail::NotFound)?;
        (path, bytes)
    };
    let region = crate::text_region::of_file(&app.store, id, &path).map_err(|_| Fail::NotFound)?;
    let mut s = crate::text_region::open(&crate::store::base_of(&path), &bytes, &region).map_err(|_| Fail::NotFound)?;
    // The imports the file last showed are part of its values: another file importing these
    // cells (a chain of imports, card #73) reads them as the file shows them.
    starsheets_sync::from_host_recalc(&mut s);
    s.active().map(|d| d.wb.clone()).ok_or(Fail::NotFound)
}

/// Most files (and imports) the loop check below looks through.
const LOOP_FILES: usize = 10;
const LOOP_STEPS: usize = 200;

/// The sheet position and cells a range text names in `wb` (no sheet name: the first sheet).
fn place(wb: &Workbook, text: &str) -> Option<(usize, RangeRef)> {
    let (sheet, part) = split_range(text);
    let index = match sheet {
        Some(name) => wb.sheets.iter().position(|s| s.name.eq_ignore_ascii_case(&name))?,
        None => 0,
    };
    Some((index, parse_cells(part)?))
}

/// The imports a workbook's formulas ask for: (source file id, range, where its values land).
/// Where they land: from the formula's cell, as many rows and columns as the range has.
/// An import as the loop check sees it: (source file id, range, where its values land).
type Landing = (String, String, Vec<(usize, RangeRef)>);

fn imports_of(wb: &Workbook) -> Vec<Landing> {
    let mut s = Session::new();
    if s.execute("file.new", json!({})).is_err() {
        return Vec::new();
    }
    starsheets_sync::set_workbook(&mut s, wb.clone());
    let Ok(list) = s.execute("imports.list", json!({})) else { return Vec::new() };
    let mut out = Vec::new();
    for i in list["imports"].as_array().into_iter().flatten() {
        let (Some(source), Some(range)) = (i["source"].as_str(), i["range"].as_str()) else { continue };
        let Some(id) = file_id(source) else { continue };
        let span = parse_cells(split_range(range).1).map(|r| (r.end.row.abs_diff(r.start.row), r.end.col.abs_diff(r.start.col)));
        let lands = i["cells"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| place(wb, c.as_str()?))
            .map(|(sheet, at)| {
                let (rows, cols) = span.unwrap_or((MAX_ROWS, MAX_COLS));
                let end = CellRef::new((at.start.row + rows).min(MAX_ROWS - 1), (at.start.col + cols).min(MAX_COLS - 1));
                (sheet, RangeRef::new(at.start, end))
            })
            .collect();
        out.push((id, range.to_string(), lands));
    }
    out
}

/// Card #73: whether IMPORTRANGE(source, range) in file `dest` is a loop of imports: the cells
/// it reads are (through imports of other files, at most LOOP_FILES deep) the values of that
/// same import. Decided from the files' formulas and the allow list, so the answer is the same
/// whatever order the rooms read in (the announcement chains in live.rs only see a loop when
/// a value changes on the way round). Only import to import: a loop through an ordinary
/// formula (B!X1 = B!C1 * 2) is left to the chains.
pub fn loops_back(app: &Shared, dest: &str, source: &str, range: &str) -> bool {
    let Some(start) = file_id(source) else { return false };
    let mut todo = vec![(start.clone(), range.to_string(), 0usize)];
    let mut seen = std::collections::HashSet::new();
    let mut steps = 0;
    let first = range;
    while let Some((file, range, depth)) = todo.pop() {
        steps += 1;
        if depth >= LOOP_FILES || steps > LOOP_STEPS || !seen.insert((file.clone(), range.clone())) {
            continue;
        }
        // A file that imports from nothing allowed ends the path without being read.
        let sources = app.imports.sources_of(&file);
        if sources.is_empty() {
            continue;
        }
        let Ok(wb) = workbook(app, &file) else { continue };
        let Some((sheet, cells)) = place(&wb, &range) else { continue };
        for (from, r, lands) in imports_of(&wb) {
            if !sources.contains(&from) || !lands.iter().any(|(s, l)| *s == sheet && meet(l, &cells)) {
                continue;
            }
            if file == dest && from == start && r == first {
                return true;
            }
            todo.push((from, r, depth + 1));
        }
    }
    false
}

/// What IMPORTRANGE(source, range), written in file `dest` by `user`, shows: the rows of
/// values, or why not. `user` must be allowed to view the source file: the same check as
/// opening it (owner, shared with them, or a folder above it shared with them).
pub fn fetch(app: &Shared, dest: &str, user: Option<&User>, source: &str, range: &str) -> Result<Json, Fail> {
    let id = file_id(source).ok_or(Fail::NotFound)?;
    if id == dest {
        return Err(Fail::Circular);
    }
    // Permission first, and the same answer whether the file is missing or just not theirs.
    if sharing::file_role(&app.store, app.auth, user, &id) < Role::View {
        return Err(Fail::NotFound);
    }
    // Review 7 (H1): through the resolver, so a drive file `user` is not in reads as missing.
    let path = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        sharing::Access::path_for(&app.store, app.auth, user, &id).ok_or(Fail::NotFound)?.to_ascii_lowercase()
    };
    if !TYPES.iter().any(|t| path.ends_with(t)) {
        return Err(Fail::NotFound);
    }
    let wb = workbook(app, &id)?;
    read_range(&wb, range)
}

/// How many sources one file may be allowed to import from (the engine's limit on imports).
const MAX_ALLOWS: usize = 50;

fn allows_path(store: &Store) -> std::path::PathBuf {
    store.meta().join("imports.json")
}

/// The sources (file ids) that file `dest` may import from, each with who allowed it.
pub fn allows(store: &Store, dest: &str) -> Vec<(String, String)> {
    let all = store.load_json(&allows_path(store));
    let Some(m) = all.get(dest).and_then(Json::as_object) else { return Vec::new() };
    m.iter().map(|(src, v)| (src.clone(), v["by"].as_str().unwrap_or_default().to_string())).collect()
}

/// Who allowed `dest` to import from `source` (a file id), if anyone did.
pub fn allowed_by(store: &Store, dest: &str, source: &str) -> Option<String> {
    allows(store, dest).into_iter().find(|(s, _)| s == source).map(|(_, by)| by)
}

/// Whether an allow in `all` (imports.json) is `username`'s.
pub fn names(all: &serde_json::Map<String, Json>, username: &str) -> bool {
    all.values().filter_map(Json::as_object).any(|sources| sources.values().any(|v| v["by"] == *username))
}

/// `username`'s account was removed: what they allowed ends (it was read with their permissions).
/// The caller has the index read again.
pub fn forget_person(store: &Store, username: &str) -> std::io::Result<()> {
    let path = allows_path(store);
    let mut all = store.try_load_json(&path)?;
    if !names(&all, username) {
        return Ok(());
    }
    for sources in all.values_mut().filter_map(Json::as_object_mut) {
        sources.retain(|_, v| v["by"] != *username);
    }
    all.retain(|_, sources| sources.as_object().is_none_or(|s| !s.is_empty()));
    store.save_json(&path, &Json::Object(all))
}

/// Who imports from whom, the other way round from `imports.json` (which lists, for each
/// importing file, its sources): source file id -> the files allowed to import it. Kept in
/// memory only; built at server start and updated whenever an allow is saved or removed.
#[derive(Default)]
pub struct ImportIndex(std::sync::Mutex<std::collections::HashMap<String, std::collections::BTreeSet<String>>>);

impl ImportIndex {
    /// Builds the index from `meta/imports.json`. A missing or unreadable file gives an empty index.
    pub fn load(store: &Store) -> Self {
        Self::from_json(&store.load_json(&allows_path(store)))
    }

    /// Builds the index from the allow list's JSON (importing file -> { source -> {by, at} }).
    /// Entries of the wrong shape are skipped.
    pub fn from_json(all: &serde_json::Map<String, Json>) -> Self {
        let mut m: std::collections::HashMap<String, std::collections::BTreeSet<String>> = Default::default();
        for (dest, sources) in all {
            for source in sources.as_object().into_iter().flat_map(|o| o.keys()) {
                m.entry(source.clone()).or_default().insert(dest.clone());
            }
        }
        Self(std::sync::Mutex::new(m))
    }

    fn map(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, std::collections::BTreeSet<String>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The files `dest` may import from.
    pub fn sources_of(&self, dest: &str) -> Vec<String> {
        self.map().iter().filter(|(_, dests)| dests.contains(dest)).map(|(source, _)| source.clone()).collect()
    }

    /// The files that import from `source` (sorted).
    pub fn importers(&self, source: &str) -> Vec<String> {
        self.map().get(source).map(|s| s.iter().cloned().collect()).unwrap_or_default()
    }

    /// Forgets that `dest` imports from `source`. Not called by the server yet: kept for
    /// removing an allow (or a deleted file) later; `set_allowed` adds to the index itself.
    #[allow(dead_code)]
    pub fn remove(&self, dest: &str, source: &str) {
        let mut m = self.map();
        if let Some(set) = m.get_mut(source) {
            set.remove(dest);
            if set.is_empty() {
                m.remove(source);
            }
        }
    }
}

/// Remembers that `by` allowed `dest` to import from `source` (replaces an earlier allow) and
/// updates the index. The caller holds the app's lock (as every files API request does).
pub fn set_allowed(index: &ImportIndex, store: &Store, dest: &str, source: &str, by: &str) -> std::io::Result<()> {
    let path = allows_path(store);
    let mut all = store.load_json(&path);
    let mut m = all.get(dest).and_then(Json::as_object).cloned().unwrap_or_default();
    m.remove(source);
    while m.len() >= MAX_ALLOWS {
        let Some(first) = m.keys().next().cloned() else { break };
        m.remove(&first);
    }
    m.insert(source.to_string(), json!({ "by": by, "at": crate::store::now() as i64 }));
    // The oldest allows dropped to stay within MAX_ALLOWS leave the index too.
    let kept: Vec<String> = m.keys().cloned().collect();
    all.insert(dest.to_string(), Json::Object(m));
    std::fs::create_dir_all(store.meta())?;
    store.save_json(&path, &Json::Object(all))?;
    let mut map = index.map();
    for set in map.values_mut() {
        set.remove(dest);
    }
    map.retain(|_, set| !set.is_empty());
    for source in kept {
        map.entry(source).or_default().insert(dest.to_string());
    }
    Ok(())
}

/// The source file id `user` may allow file `dest` to import from (the formula's link or id):
/// a spreadsheet they can at least view, not `dest` itself. `None` for anything else, the same
/// answer whether the file is missing or just not theirs.
pub fn may_allow(store: &Store, user: &User, dest: &str, source: &str) -> Option<String> {
    let id = file_id(source)?;
    if id == dest || sharing::file_role(store, true, Some(user), &id) < Role::View {
        return None;
    }
    let path = sharing::Access::path_for(store, true, Some(user), &id)?.to_ascii_lowercase();
    TYPES.iter().any(|t| path.ends_with(t)).then_some(id)
}

/// What IMPORTRANGE(source, range) in file `dest` shows: read with the permissions of whoever
/// pressed Allow access for this pair of files. Nobody did, or they can't read the source any
/// more: `NeedsAccess` (#REF! until someone who can read it allows it again).
pub fn fetch_allowed(app: &Shared, dest: &str, source: &str, range: &str) -> Result<Json, Fail> {
    let id = file_id(source).ok_or(Fail::NotFound)?;
    if id == dest {
        return Err(Fail::Circular);
    }
    let by = allowed_by(&app.store, dest, &id).ok_or(Fail::NeedsAccess)?;
    // An allowed source that is gone (binned or deleted) answers notFound, not needsAccess.
    // Only after the allow check: a pair nobody allowed can't be used to probe which ids exist.
    // Review 7 (H1): the source id comes from formula text, so it goes through the resolver with
    // the allower's view: a drive file they are not in (an allow saved before) reads as gone.
    let user = if app.auth { crate::auth::users(&app.store).into_iter().find(|u| u.username == by) } else { None };
    let there = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        sharing::Access::path_for(&app.store, app.auth, user.as_ref(), &id).is_some()
    };
    if !there {
        return Err(Fail::NotFound);
    }
    if app.auth && user.is_none() {
        return Err(Fail::NeedsAccess);
    }
    if sharing::file_role(&app.store, app.auth, user.as_ref(), &id) < Role::View {
        return Err(Fail::NeedsAccess);
    }
    // After the checks above: a file nobody allowed can't be used to probe other files' formulas.
    if loops_back(app, dest, source, range) {
        return Err(Fail::Circular);
    }
    fetch(app, dest, user.as_ref(), source, range)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> serde_json::Map<String, Json> {
        let v = json!({
            "d1": { "s1": { "by": "a", "at": 1 }, "s2": { "by": "a", "at": 2 } },
            "d2": { "s1": { "by": "b", "at": 3 } },
            "junk": 5
        });
        v.as_object().unwrap().clone()
    }

    #[test]
    fn the_index_is_built_from_the_allow_list() {
        let idx = ImportIndex::from_json(&sample());
        assert_eq!(idx.importers("s1"), vec!["d1", "d2"]);
        assert_eq!(idx.importers("s2"), vec!["d1"]);
        assert!(idx.importers("nobody").is_empty());
    }

    #[test]
    fn bad_json_gives_an_empty_index() {
        let dir = std::env::temp_dir().join(format!("ir-idx-{}", std::process::id()));
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        std::fs::create_dir_all(store.meta()).unwrap();
        std::fs::write(allows_path(&store), b"{ not json").unwrap();
        assert!(ImportIndex::load(&store).importers("s1").is_empty());
        std::fs::write(allows_path(&store), b"[1,2]").unwrap();
        assert!(ImportIndex::load(&store).importers("s1").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn set_allowed_updates_the_index_and_a_restart_rebuilds_it() {
        let dir = std::env::temp_dir().join(format!("ir-idx2-{}", std::process::id()));
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let idx = ImportIndex::default();
        set_allowed(&idx, &store, "d1", "s1", "a").unwrap();
        set_allowed(&idx, &store, "d2", "s1", "b").unwrap();
        set_allowed(&idx, &store, "d1", "s1", "c").unwrap(); // re-allow: no duplicate
        assert_eq!(idx.importers("s1"), vec!["d1", "d2"]);
        assert_eq!(ImportIndex::load(&store).importers("s1"), vec!["d1", "d2"]);
        idx.remove("d1", "s1");
        assert_eq!(idx.importers("s1"), vec!["d2"]);
        idx.remove("d2", "s1");
        assert!(idx.importers("s1").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_oldest_allow_dropped_at_the_limit_leaves_the_index() {
        let dir = std::env::temp_dir().join(format!("ir-idx3-{}", std::process::id()));
        let store = Store { root: dir.clone(), keep: 3, spaces: false };
        let idx = ImportIndex::default();
        for i in 0..=MAX_ALLOWS {
            set_allowed(&idx, &store, "d", &format!("s{i}"), "a").unwrap();
        }
        assert!(idx.importers("s0").is_empty());
        assert_eq!(idx.importers(&format!("s{MAX_ALLOWS}")), vec!["d"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_link_or_an_id_names_the_file() {
        assert_eq!(file_id("ab12"), Some("ab12".into()));
        assert_eq!(file_id("  https://example.org/sheets/?file=ab12 "), Some("ab12".into()));
        assert_eq!(file_id("https://example.org/?x=1&file=ab-1_2&test#top"), Some("ab-1_2".into()));
        assert_eq!(file_id("?file=ab12#sheet"), Some("ab12".into()));
        for bad in ["", "https://docs.google.com/spreadsheets/d/abc", "https://example.org/?id=5", "?file=", "../etc/passwd", "a b"] {
            assert_eq!(file_id(bad), None, "{bad}");
        }
    }

    fn book() -> Arc<Workbook> {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        for (cell, input) in [("A1", "name"), ("B1", "n"), ("A2", "x"), ("B2", "=1+2"), ("A3", "y"), ("B3", "=1/0"), ("C3", "TRUE")] {
            s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
        }
        s.active().unwrap().wb.clone()
    }

    /// Every way to write a range, in one table.
    #[test]
    fn ranges_are_read_as_values() {
        let wb = book();
        let all = json!([["name", "n", null], ["x", 3.0, null], ["y", {"error": "#DIV/0!"}, true]]);
        let cases = [
            ("A1", json!([["name"]])),
            ("B2", json!([[3.0]])),
            ("A1:B2", json!([["name", "n"], ["x", 3.0]])),
            ("$A$1:$B$2", json!([["name", "n"], ["x", 3.0]])),
            ("Sheet1!A1:C3", all.clone()),
            ("sheet1!A1:C3", all.clone()),
            ("'Sheet1'!A1:C3", all.clone()),
            ("A:C", all.clone()),
            ("1:3", all.clone()),
            ("A1:Z99", all.clone()),
            ("A2:C", json!([["x", 3.0, null], ["y", {"error": "#DIV/0!"}, true]])),
            ("B1:3", json!([["n", null], [3.0, null], [{"error": "#DIV/0!"}, true]])),
            // Outside the content: the one cell it starts at, empty.
            ("M50:N60", json!([[null]])),
        ];
        for (range, want) in cases {
            assert_eq!(read_range(&wb, range), Ok(want), "{range}");
        }
        for bad in ["Nope!A1", "A1:", "hello", "'Sheet1'!", "A1:B2:C3"] {
            assert_eq!(read_range(&wb, bad), Err(Fail::BadRange), "{bad}");
        }
    }

    fn named(wb: &Workbook, names: &[(&str, Option<usize>, &str)]) -> Workbook {
        let mut wb = wb.clone();
        for (name, scope, formula) in names {
            wb.names.push(gridcraft_engine::model::DefinedName {
                name: (*name).into(),
                scope: *scope,
                formula: (*formula).into(),
                comment: String::new(),
                hidden: false,
            });
        }
        wb
    }

    /// Card #73: which imports a source change touches, every way to write a range in one table.
    #[test]
    fn a_change_touches_the_ranges_that_cover_it() {
        let at = |a: &str| CellRef::parse(a).unwrap();
        let one = |sheet: &str, index: usize, cell: &str| (sheet.to_string(), index, RangeRef::new(at(cell), at(cell)));
        let change = SourceChange::Cells { cells: vec![one("Sheet1", 0, "B3"), one("Data", 1, "D1")], names: vec!["cityPop".into()] };
        for (range, want) in [
            ("A1:C10", true),
            ("C10:A1", true),
            ("B3", true),
            ("A1", false),
            ("Sheet1!B3", true),
            ("sheet1!A:C", true),
            ("'Sheet1'!B3", true),
            ("A:A", false),
            ("B:B", true),
            ("C:D", false),
            ("2:5", true),
            ("4:5", false),
            ("A2:C", true),
            ("A4:C", false),
            ("A2:5", true),
            ("C2:5", false),
            ("D1", false), // no sheet name: the first sheet
            ("Data!D1", true),
            ("Data!A:C", false),
            ("Other!B3", false),
            ("cityPop", true),
            ("CITYPOP", true),
            ("townPop", false),
            ("Sheet1!cityPop", false),
            ("", false),
        ] {
            assert_eq!(overlaps(range, &change), want, "{range}");
        }
        assert!(overlaps("Nowhere!Z99", &SourceChange::Everything));
        assert!(!overlaps("A:Z", &SourceChange::Cells { cells: Vec::new(), names: Vec::new() }));
    }

    /// The changed cells include formula results that moved (B2 = A1×2, edit A1), and the named
    /// ranges over them; a sheet renamed or a name changed is "everything".
    #[test]
    fn a_source_change_names_the_cells_and_ranges_it_touched() {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        for (cell, input) in [("A1", "1"), ("B2", "=A1*2"), ("D9", "x")] {
            s.execute("cell.set", json!({"cell": cell, "input": input})).unwrap();
        }
        let sheet = s.active().unwrap().wb.sheets[0].name.clone();
        let before = Arc::new(named(&s.active().unwrap().wb, &[("doubled", None, &format!("{sheet}!B2")), ("far", None, &format!("{sheet}!Z1:Z9"))]));
        starsheets_sync::set_workbook(&mut s, (*before).clone());
        s.execute("cell.set", json!({"cell": "A1", "input": "5"})).unwrap();
        let after = s.active().unwrap().wb.clone();
        let SourceChange::Cells { cells, names } = source_change(&before, &after) else { panic!("cells expected") };
        let mut got: Vec<String> = cells.iter().map(|(n, i, r)| format!("{n}:{i}:{}", r.start.a1())).collect();
        got.sort();
        assert_eq!(got, [format!("{sheet}:0:A1"), format!("{sheet}:0:B2")]);
        assert_eq!(names, ["doubled"]);
        assert!(overlaps("B1:B5", &source_change(&before, &after)));
        assert!(!overlaps("D9", &source_change(&before, &after)));
        assert_eq!(source_change(&after, &after), SourceChange::Cells { cells: Vec::new(), names: Vec::new() });
        let mut renamed = (*after).clone();
        let mut first = (*renamed.sheets[0]).clone();
        first.name = "Renamed".into();
        renamed.sheets[0] = Arc::new(first);
        assert_eq!(source_change(&after, &renamed), SourceChange::Everything);
        let mut fewer_names = (*after).clone();
        fewer_names.names.clear();
        assert_eq!(source_change(&after, &fewer_names), SourceChange::Everything);
    }
    /// Card #72: the second part may be a named range of the source file.
    #[test]
    fn a_named_range_is_read_like_its_cells() {
        let wb = named(
            &book(),
            &[
                ("cityPop", None, "Sheet1!$A$1:$B$2"),
                ("Whole", None, "'Sheet1'!A:C"),
                ("rate", None, "0.07"),
                ("calc", None, "A1+1"),
                ("Double", None, "LAMBDA(x,x*2)"),
                ("Gone", None, "Nope!A1:B2"),
            ],
        );
        let want = json!([["name", "n"], ["x", 3.0]]);
        for n in ["cityPop", "citypop", "  cityPop "] {
            assert_eq!(read_range(&wb, n), Ok(want.clone()), "{n}");
        }
        assert_eq!(read_range(&wb, "Whole"), read_range(&wb, "A:C"));
        for bad in ["nothing", "rate", "calc", "Double", "Gone", "Sheet1!cityPop"] {
            assert_eq!(read_range(&wb, bad), Err(Fail::BadRange), "{bad}");
        }
    }

    #[test]
    fn a_sheets_own_name_beats_the_workbook_one_on_the_first_sheet() {
        let wb = named(&book(), &[("pick", None, "Sheet1!A1"), ("pick", Some(0), "Sheet1!B2"), ("other", Some(1), "Sheet1!A1")]);
        assert_eq!(read_range(&wb, "pick"), Ok(json!([[3.0]])), "sheet-level first");
        assert_eq!(read_range(&wb, "other"), Err(Fail::BadRange), "another sheet's own name");
    }

    #[test]
    fn a_named_range_with_too_many_cells_is_refused() {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("cell.set", json!({"cell": "A1", "input": "a"})).unwrap();
        s.execute("cell.set", json!({"cell": "Z2001", "input": "z"})).unwrap();
        let wb = named(&s.active().unwrap().wb.clone(), &[("big", None, "Sheet1!A:Z")]);
        assert_eq!(read_range(&wb, "big"), Err(Fail::TooLarge));
    }

    #[test]
    fn a_range_with_too_many_cells_is_refused() {
        let mut s = Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.execute("cell.set", json!({"cell": "A1", "input": "a"})).unwrap();
        s.execute("cell.set", json!({"cell": "Z2001", "input": "z"})).unwrap();
        let wb = s.active().unwrap().wb.clone();
        assert_eq!(read_range(&wb, "A:Z"), Err(Fail::TooLarge), "26 x 2001 cells");
        assert!(read_range(&wb, "A:X").is_ok(), "24 x 2001 cells");
    }
}
