//! Card 319 S11a: the data behind the "Compare details" pop-up, worked out from the server's v3
//! answer (`photos[].v3.cells / decided_by / folders / details / arriving`, S11-srv) and the
//! page's CURRENT ticks. No screen code here: S11b draws it. Read-only (James 14 Dec): nothing
//! in this file chooses, saves or sends anything.
//!
//! Fails closed: a column whose answer lacks the 10 checks, or a group that is not v3, gives no
//! model at all (the pop-up then shows no table rather than a guess); a value the app does not
//! know stays "unknown"; a detail that would arrive from another copy is only named while the
//! ticks are the server's own, else it says it is worked out when Keep runs.
#![allow(dead_code)] // the screen (S11b) is the only caller of the public items

use serde_json::Value as Json;

use super::lookalike_v3::{hard_note, ids, overridden, shows_best};
use super::lookalikes::{LGroup, LPic};

/// What the server says about one check's value (`recorded`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Rec {
    Recorded,
    NotRecorded,
    Reading,
    Unknown,
}

/// The server's `outcome` of a cell against its own version's best.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Out {
    Best,
    Same,
    Better,
    Worse,
    Lost,
    Na,
    Unknown,
}

#[derive(Clone, Debug)]
pub(in crate::home) struct CellData {
    pub check: u8,
    pub value: Json,
    pub rec: Rec,
    pub out: Out,
}

/// One file row the server sent in `v3.folders[].rows` (the first rows of each folder).
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct RowData {
    pub id: String,
    pub name: String,
    pub size: u64,
    /// Saved date, seconds since 1970.
    pub saved: Option<i64>,
    /// Stays whatever the tick (another person's file, or one I may not bin).
    pub hard: bool,
}

#[derive(Clone, Debug, Default)]
pub(in crate::home) struct FolderData {
    pub folder: String,
    pub files: u64,
    pub bytes: u64,
    pub hard: u64,
    pub rows: Vec<RowData>,
}

/// A column's date, place and camera as written in its first file that records them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::home) struct DetailVals {
    pub date: Option<String>,
    pub place: Option<String>,
    pub camera: Option<String>,
}

/// Everything the pop-up reads from one column's `v3` (`LPic.v3.compare`).
#[derive(Clone, Debug, Default)]
pub(in crate::home) struct ColData {
    /// All 10 checks in the server's order; empty when the server did not send them all.
    pub cells: Vec<CellData>,
    /// The check this column lost at to its own version's best (`decided_by.check`).
    pub decided: Option<u8>,
    /// `None` = the server sent no folders.
    pub folders: Option<Vec<FolderData>>,
    pub details: Option<DetailVals>,
    /// (field, from id): what arrives INTO this column when it is kept (`arriving`).
    pub arriving: Vec<(String, String)>,
}

fn rec(s: &str) -> Rec {
    match s {
        "rec" => Rec::Recorded,
        "none" => Rec::NotRecorded,
        "unread" => Rec::Reading,
        _ => Rec::Unknown,
    }
}

fn out(s: &str) -> Out {
    match s {
        "best" => Out::Best,
        "same" => Out::Same,
        "better" => Out::Better,
        "worse" => Out::Worse,
        "lost" => Out::Lost,
        "na" => Out::Na,
        _ => Out::Unknown,
    }
}

pub(in crate::home) fn place_text(p: &Json) -> Option<String> {
    if let Some(n) = p["name"].as_str().filter(|n| !n.is_empty()) {
        return Some(n.to_string());
    }
    Some(format!("{:.4}, {:.4}", p["lat"].as_f64()?, p["lon"].as_f64()?))
}

/// The compare part of one column's `v3` JSON. Anything missing or odd leaves that part empty.
pub(in crate::home) fn parse(v3: &Json) -> ColData {
    let mut cells: Vec<CellData> = v3["cells"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let check = u8::try_from(c["check"].as_u64()?).ok().filter(|n| (1..=10).contains(n))?;
            Some(CellData { check, value: c["value"].clone(), rec: rec(c["recorded"].as_str()?), out: out(c["outcome"].as_str().unwrap_or("")) })
        })
        .collect();
    let all = (1..=10).all(|n| cells.iter().filter(|c| c.check == n).count() == 1);
    if all {
        cells.sort_by_key(|c| c.check);
    } else {
        cells.clear();
    }
    let folders = v3["folders"].as_array().map(|fs| {
        fs.iter()
            .map(|f| FolderData {
                folder: f["folder"].as_str().unwrap_or("").into(),
                files: f["files"].as_u64().unwrap_or(0),
                bytes: f["bytes"].as_u64().unwrap_or(0),
                hard: f["hard"].as_u64().unwrap_or(0),
                rows: f["rows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| RowData {
                        id: r["id"].as_str().unwrap_or("").into(),
                        name: r["name"].as_str().unwrap_or("").into(),
                        size: r["size"].as_u64().unwrap_or(0),
                        saved: r["modified"].as_i64(),
                        // A row that does not say it may be binned stays (fail closed).
                        hard: r["hard"].as_bool().unwrap_or(true),
                    })
                    .collect(),
            })
            .collect()
    });
    let d = &v3["details"];
    let details = d.is_object().then(|| DetailVals {
        date: d["date"].as_str().filter(|s| !s.is_empty()).map(|s| s.replacen('T', " ", 1)),
        place: place_text(&d["place"]),
        camera: d["camera"].as_str().filter(|s| !s.is_empty()).map(str::to_string),
    });
    ColData {
        cells,
        decided: v3["decided_by"]["check"].as_u64().and_then(|c| u8::try_from(c).ok()),
        folders,
        details,
        arriving: v3["arriving"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| Some((a["field"].as_str()?.to_string(), a["from"].as_str()?.to_string())))
            .collect(),
    }
}

// ---------------------------------------------------------------- the view model

/// What a cell says at a glance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Mark {
    /// The tick: this column has the row's best value (best, same as best, or better).
    Best,
    /// A Bin column lost at this check (outlined, "lost here").
    LostHere,
    /// "Not recorded in this file".
    NotRecorded,
    /// "Still reading".
    Reading,
    /// Nothing to say (also every cell of a moment column, and any unknown word).
    Plain,
}

#[derive(Clone, Debug)]
pub(in crate::home) struct Cell {
    pub mark: Mark,
    /// What the file recorded (a LostHere cell may still be "Not recorded in this file").
    pub rec: Rec,
    pub value: Json,
    /// This column beats its version's best here (the green "moves to the kept copy" cell).
    pub better: bool,
    /// The check counts for this pair (false: "does not count: same picture").
    pub counts: bool,
}

#[derive(Clone, Debug)]
pub(in crate::home) struct Column {
    pub index: usize,
    pub id: String,
    pub name: String,
    pub version: i64,
    /// Its version's best copy.
    pub best: bool,
    /// Binned by Keep as ticked now (a hard column or one with nothing I may bin is never).
    pub binned: bool,
    pub moment: bool,
    /// "Make this the best copy" was used in its version: the server's marks were measured against
    /// the old best, so they are blank (S11b words it "worked out again when you Keep").
    pub reworked: bool,
    /// The check it lost at, only while it is binned.
    pub lost_at: Option<u8>,
}

#[derive(Clone, Debug)]
pub(in crate::home) struct Row {
    pub check: u8,
    pub name: &'static str,
    /// The shown columns do not all have the same value here.
    pub differs: bool,
    /// A Bin column lost at this check.
    pub decides: bool,
    pub cells: Vec<Cell>,
}

/// The "same in every version" line: row names, in rule order.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::home) struct SameLine {
    pub same: Vec<&'static str>,
    pub not_recorded: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) struct Boxes {
    /// The card header's numbers (`LGroup::v3_files` and `v3_bin`).
    pub keep_files: u64,
    pub bin_files: u64,
    /// Versions (as numbered on the card) that keep / lose files, ascending.
    pub keep_versions: Vec<i64>,
    pub bin_versions: Vec<i64>,
    /// Bytes the ticked columns free (`LGroup::v3_free`).
    pub frees: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) struct FolderRow {
    pub folder: String,
    pub files: u64,
    pub bytes: u64,
    pub keep: u64,
    pub bin: u64,
}

#[derive(Clone, Debug)]
pub(in crate::home) struct FileRow {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub size: u64,
    pub saved: Option<i64>,
    pub column: usize,
    pub version: i64,
    pub keep: bool,
    /// Why a file the tick would not bin is kept ("Ben's file, so it is kept").
    pub why: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::home) enum Field {
    Date,
    Place,
    Camera,
}

impl Field {
    pub fn id(self) -> &'static str {
        match self {
            Field::Date => "date",
            Field::Place => "place",
            Field::Camera => "camera",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Field::Date => "Date taken",
            Field::Place => "Place",
            Field::Camera => "Camera",
        }
    }
}

/// Where the kept copy's value comes from.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) enum Source {
    /// Written in the kept copy itself.
    Own,
    /// Moves in from this other copy (column index, its name).
    From(usize, String),
    /// No copy records it.
    NoneRecorded,
    /// The kept copy has none and another copy does, but it is not moved ("... is not moved").
    NothingMoves,
    /// The ticks are not the server's, so what moves is worked out when Keep runs.
    Unsure,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::home) struct Kept {
    pub column: usize,
    /// The value the kept copy ends up with (None for NoneRecorded / NothingMoves / Unsure).
    pub value: Option<String>,
    pub source: Source,
}

#[derive(Clone, Debug)]
pub(in crate::home) struct DetailRow {
    pub field: Field,
    /// Every column's own value, in column order.
    pub values: Vec<(usize, Option<String>)>,
    /// One per kept column.
    pub kept: Vec<Kept>,
}

#[derive(Clone, Debug)]
pub(in crate::home) struct Model {
    pub columns: Vec<Column>,
    /// The rows to show: differing + deciding, or all 10 with `show_all`.
    pub rows: Vec<Row>,
    /// Rows left out because they are the same everywhere (empty with `show_all`).
    pub hidden: usize,
    pub same: SameLine,
    pub boxes: Boxes,
    /// All files of the group by folder, biggest folder first.
    pub folders: Vec<FolderRow>,
    /// Per column folder rows (column index, rows): design F's per-version table.
    pub by_column: Vec<(usize, Vec<FolderRow>)>,
    /// The folder sums equal the card header's Keep and Bin; false = show no per-folder Keep/Bin.
    pub folders_agree: bool,
    /// Per-file rows, only when the server sent every file of every column.
    pub files: Option<Vec<FileRow>>,
    pub details: Vec<DetailRow>,
}

/// The rule order of the 10 checks (`best_copy::ALL`), with the words the "same" line uses.
pub(in crate::home) const CHECKS: [(u8, &str); 10] = [
    (1, "yours"),
    (2, "picture size"),
    (3, "quality"),
    (4, "original"),
    (5, "people and rating"),
    (6, "place"),
    (7, "title and notes"),
    (8, "folder"),
    (9, "file size"),
    (10, "oldest"),
];

/// A value as the table compares it: the file size by its bytes (its gap is against each
/// column's own best), a people cell by what it shows, the rest as sent; with what was recorded.
fn key(c: &CellData) -> (Rec, Json) {
    let v = if c.check == 9 { c.value["bytes"].clone() } else { c.value.clone() };
    (c.rec, v)
}

fn mark(c: &CellData, col: &Column) -> Mark {
    // A deciding cell is outlined even when the file does not record the value ("Not recorded"
    // is then said inside it: `Cell::rec`); a word the app does not know says nothing.
    let out = if col.reworked { Out::Na } else { c.out };
    match (c.rec, out) {
        (Rec::Unknown, _) => Mark::Plain,
        (_, Out::Lost) if col.binned && !col.moment => Mark::LostHere,
        (Rec::NotRecorded, _) => Mark::NotRecorded,
        (Rec::Reading, _) => Mark::Reading,
        _ if col.moment => Mark::Plain,
        (_, Out::Best | Out::Same | Out::Better) => Mark::Best,
        _ => Mark::Plain,
    }
}

/// Why a file the tick leaves is kept. `version.files` stops at 200 per column, so a file past
/// it is not found: then nothing is said (never a guessed owner).
fn hard_why(p: &LPic, id: &str) -> Option<String> {
    if p.v3.as_ref().is_some_and(|v| v.hard.is_some()) {
        return hard_note(p);
    }
    let f = p.files.iter().find(|f| f.id == id)?;
    Some(match (&f.owner, f.stay.as_deref()) {
        (_, Some("shared")) => "Shared with you, so it is kept".into(),
        (Some(o), _) => format!("{o}'s file, so it is kept"),
        _ => "Not yours, so it is kept".into(),
    })
}

impl Model {
    /// `None` unless every column is a v3 column with all 10 checks (fail closed).
    pub fn build(g: &LGroup, show_all: bool) -> Option<Model> {
        if !g.is_v3() || g.pics.iter().any(|p| p.v3.as_ref().is_none_or(|v| v.compare.cells.is_empty())) {
            return None;
        }
        let columns: Vec<Column> = g
            .pics
            .iter()
            .enumerate()
            .map(|(index, p)| {
                let v = p.v3.as_ref().expect("checked");
                let binned = p.ticked && !ids(p).is_empty();
                Column {
                    index,
                    id: p.pic.id.clone(),
                    name: p.pic.name.clone(),
                    version: v.version,
                    best: shows_best(p),
                    binned,
                    moment: v.moment,
                    reworked: v.reworked,
                    lost_at: v.compare.decided.filter(|_| binned && !v.moment && !v.reworked),
                }
            })
            .collect();
        let data = |i: usize| &g.pics[i].v3.as_ref().expect("checked").compare;
        let mut all_rows: Vec<Row> = Vec::new();
        for (n, name) in CHECKS {
            let cells_of: Vec<&CellData> = (0..columns.len()).map(|i| data(i).cells.iter().find(|c| c.check == n).expect("all 10")).collect();
            let keys: Vec<(Rec, Json)> = cells_of.iter().map(|c| key(c)).collect();
            // Still reading anywhere: unknown, so shown (never hidden as "the same").
            let differs = keys.iter().any(|k| *k != keys[0]) || keys.iter().any(|k| k.0 == Rec::Reading || k.0 == Rec::Unknown);
            let decides = columns.iter().any(|c| c.lost_at == Some(n));
            let cells = cells_of
                .iter()
                .zip(&columns)
                .map(|(c, col)| Cell {
                    mark: mark(c, col),
                    rec: c.rec,
                    value: c.value.clone(),
                    better: c.out == Out::Better && !col.moment && !col.reworked,
                    counts: c.out != Out::Na,
                })
                .collect();
            all_rows.push(Row { check: n, name, differs, decides, cells });
        }
        let hidden: Vec<&Row> = all_rows.iter().filter(|r| !r.differs && !r.decides).collect();
        let mut same = SameLine::default();
        for r in &hidden {
            if r.cells.iter().all(|c| c.mark == Mark::NotRecorded) {
                same.not_recorded.push(r.name);
            } else {
                same.same.push(r.name);
            }
        }
        // Date taken and camera are not checks: the same line takes them from the details.
        for (f, name) in [(Field::Date, "date taken"), (Field::Camera, "camera")] {
            let vals: Vec<Option<String>> = (0..columns.len()).map(|i| field_of(data(i), f)).collect();
            if data_all(g) && vals.iter().all(|v| *v == vals[0]) {
                if vals[0].is_some() { same.same.push(name) } else { same.not_recorded.push(name) }
            }
        }
        let hidden_n = if show_all { 0 } else { hidden.len() };
        let rows: Vec<Row> = all_rows.into_iter().filter(|r| show_all || r.differs || r.decides).collect();
        let (keep_files, bin_files) = (g.v3_files().saturating_sub(g.v3_bin().len() as u64), g.v3_bin().len() as u64);
        let versions = |bin: bool| {
            let mut v: Vec<i64> = columns.iter().filter(|c| c.binned == bin).map(|c| c.version).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let boxes = Boxes { keep_files, bin_files, keep_versions: versions(false), bin_versions: versions(true), frees: g.v3_free() };
        let (folders, by_column, files) = folders_and_files(g, &columns);
        let folders_agree = g.pics.iter().all(|p| p.v3.as_ref().is_some_and(|v| v.compare.folders.is_some()))
            && folders.iter().map(|f| f.keep).sum::<u64>() == keep_files
            && folders.iter().map(|f| f.bin).sum::<u64>() == bin_files;
        let details = details(g, &columns);
        Some(Model { columns, rows, hidden: hidden_n, same, boxes, folders, by_column, folders_agree, files, details })
    }
}

fn data_all(g: &LGroup) -> bool {
    g.pics.iter().all(|p| p.v3.as_ref().is_some_and(|v| v.compare.details.is_some()))
}

fn field_of(d: &ColData, f: Field) -> Option<String> {
    let v = d.details.as_ref()?;
    match f {
        Field::Date => v.date.clone(),
        Field::Place => v.place.clone(),
        Field::Camera => v.camera.clone(),
    }
}

type Folders = (Vec<FolderRow>, Vec<(usize, Vec<FolderRow>)>, Option<Vec<FileRow>>);

/// Per-folder and per-file Keep/Bin from the CURRENT ticks. A binned column bins every file of
/// its folders except the hard ones; every other column keeps all its files. A file the server
/// did not list (rows are capped per folder) is only in the counts, so `files` is None then.
fn folders_and_files(g: &LGroup, columns: &[Column]) -> Folders {
    let mut total: std::collections::BTreeMap<String, FolderRow> = Default::default();
    let mut by_column = Vec::new();
    let mut files = Some(Vec::new());
    for (c, p) in columns.iter().zip(&g.pics) {
        let fs: &[FolderData] = p.v3.as_ref().and_then(|v| v.compare.folders.as_deref()).unwrap_or(&[]);
        let whole = p.v3.as_ref().is_some_and(|v| v.compare.folders.is_some());
        let mut mine = Vec::new();
        for f in fs {
            let bin = if c.binned { f.files.saturating_sub(f.hard) } else { 0 };
            let row = FolderRow { folder: f.folder.clone(), files: f.files, bytes: f.bytes, keep: f.files - bin, bin };
            let t = total.entry(f.folder.clone()).or_insert_with(|| FolderRow { folder: f.folder.clone(), files: 0, bytes: 0, keep: 0, bin: 0 });
            t.files += row.files;
            t.bytes += row.bytes;
            t.keep += row.keep;
            t.bin += row.bin;
            mine.push(row);
            match &mut files {
                Some(out) if f.rows.len() as u64 == f.files => out.extend(f.rows.iter().map(|r| FileRow {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    folder: f.folder.clone(),
                    size: r.size,
                    saved: r.saved,
                    column: c.index,
                    version: c.version,
                    keep: !(c.binned && !r.hard),
                    why: (r.hard && (c.binned || p.v3.as_ref().is_some_and(|v| v.hard.is_some()))).then(|| hard_why(p, &r.id)).flatten(),
                })),
                _ => files = None,
            }
        }
        if !whole {
            files = None;
        }
        by_column.push((c.index, mine));
    }
    let mut folders: Vec<FolderRow> = total.into_values().collect();
    folders.sort_by(|a, b| b.files.cmp(&a.files).then_with(|| a.folder.cmp(&b.folder)));
    (folders, by_column, files)
}

/// Read-only "details for the copy you keep": per field every column's own value and, for each
/// kept column, the value it ends up with and which copy it comes from (the server's `arriving`,
/// the same rule Keep runs). With any tick changed from the server's own, an arrival is not
/// named (`Unsure`), because it was worked out for the server's ticks.
fn details(g: &LGroup, columns: &[Column]) -> Vec<DetailRow> {
    let trusted = !g.pics.iter().any(|p| overridden(p) || p.v3.as_ref().is_some_and(|v| v.reworked));
    [Field::Date, Field::Place, Field::Camera]
        .into_iter()
        .map(|f| {
            let own = |i: usize| g.pics[i].v3.as_ref().and_then(|v| field_of(&v.compare, f));
            let kept = columns
                .iter()
                .filter(|c| !c.binned)
                .map(|c| {
                    if let Some(v) = own(c.index) {
                        return Kept { column: c.index, value: Some(v), source: Source::Own };
                    }
                    let from = g.pics[c.index].v3.as_ref().and_then(|v| v.compare.arriving.iter().find(|a| a.0 == f.id()).map(|a| a.1.clone()));
                    match from {
                        _ if !trusted => Kept { column: c.index, value: None, source: Source::Unsure },
                        Some(id) => match columns.iter().find(|x| x.id == id) {
                            Some(x) => Kept { column: c.index, value: own(x.index), source: Source::From(x.index, x.name.clone()) },
                            None => Kept { column: c.index, value: None, source: Source::Unsure },
                        },
                        None if columns.iter().any(|x| own(x.index).is_some()) => Kept { column: c.index, value: None, source: Source::NothingMoves },
                        None => Kept { column: c.index, value: None, source: Source::NoneRecorded },
                    }
                })
                .collect();
            DetailRow { field: f, values: columns.iter().map(|c| (c.index, own(c.index))).collect(), kept }
        })
        .collect()
}

#[cfg(test)]
#[path = "compare_model_tests.rs"]
pub(in crate::home) mod tests;
