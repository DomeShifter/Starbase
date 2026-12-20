//! Card 319 S11a: the Compare details data model, pure (no screen). The scene is James's 11 Dec
//! group in the server's v3 shape (field names and words as `lookalike_route.rs` sends them; the
//! cell values are the REAL ones of `lookalikes_header_scene_a.json`): A best.jpg (version 1
//! best, Keep, 1 file), B same.jpg (version 1, Bin, 2 files, lost at people), C c.jpg (version 2
//! best, Keep, 1 file), D small.jpg (version 2, Bin, 3 files, lost at picture size to C).
use super::super::lookalikes::{LGroup, Looks};
use super::*;
use serde_json::{Value as Json, json};

const SCENE_A: &str = include_str!("lookalikes_header_scene_a.json");

/// The 10 cells of a column as the server sends them: (value, recorded, outcome) per check.
fn cells(c: [(Json, &str, &str); 10]) -> Json {
    Json::Array(c.into_iter().enumerate().map(|(i, (v, r, o))| json!({"check": i + 1, "value": v, "recorded": r, "outcome": o})).collect())
}

fn oldest() -> Json {
    json!("2026-12-10T19:08:35Z")
}

fn size(b: u64, gap: u64) -> Json {
    json!({"bytes": b, "gap_pct_x10": gap})
}

fn kind(n: u64) -> Json {
    json!({"folders": n, "kind": "sorted"})
}

/// One column. `files` = (folder, count, hard); `copies` = my exact copies (ids).
struct Col {
    id: &'static str,
    name: &'static str,
    version: u64,
    bin: bool,
    best: bool,
    px: [u64; 2],
    files: Vec<(&'static str, u64, u64)>,
    copies: Vec<&'static str>,
    cells: Json,
    decided: Json,
    details: Json,
    arriving: Json,
}

fn none() -> (Json, &'static str, &'static str) {
    (Json::Null, "none", "same")
}

fn scene_cols() -> Vec<Col> {
    let people = json!({"names": ["Ann"], "rating": null});
    let a = cells([
        (json!(true), "rec", "best"),
        (json!([80, 60]), "rec", "best"),
        (json!(95), "rec", "best"),
        (Json::Null, "none", "best"),
        (people.clone(), "rec", "best"),
        (Json::Null, "none", "best"),
        (Json::Null, "none", "best"),
        (kind(1), "rec", "best"),
        (size(869, 0), "rec", "best"),
        (oldest(), "rec", "best"),
    ]);
    let b = cells([
        (json!(true), "rec", "same"),
        (json!([80, 60]), "rec", "same"),
        (json!(95), "rec", "na"),
        (Json::Null, "none", "same"),
        (Json::Null, "none", "lost"),
        none(),
        none(),
        (kind(2), "rec", "same"),
        (size(876, 8), "rec", "na"),
        (oldest(), "rec", "same"),
    ]);
    let c = cells([
        (json!(true), "rec", "best"),
        (json!([64, 48]), "rec", "best"),
        (json!(95), "rec", "best"),
        (Json::Null, "none", "best"),
        (Json::Null, "none", "best"),
        (Json::Null, "none", "best"),
        (Json::Null, "none", "best"),
        (kind(1), "rec", "best"),
        (size(869, 0), "rec", "best"),
        (oldest(), "rec", "best"),
    ]);
    let d = cells([
        (json!(true), "rec", "same"),
        (json!([56, 42]), "rec", "lost"),
        (json!(90), "rec", "na"),
        (Json::Null, "none", "same"),
        (Json::Null, "none", "na"),
        none(),
        none(),
        (kind(3), "rec", "same"),
        (size(866, 3), "rec", "na"),
        (oldest(), "rec", "same"),
    ]);
    let no = json!({"date": null, "place": null, "camera": null});
    vec![
        Col {
            id: "A",
            name: "best.jpg",
            version: 1,
            bin: false,
            best: true,
            px: [80, 60],
            files: vec![("ann/Pics/A", 1, 0)],
            copies: vec![],
            cells: a,
            decided: Json::Null,
            details: no.clone(),
            arriving: json!([{"field": "date", "from": "B"}]),
        },
        Col {
            id: "B",
            name: "same.jpg",
            version: 1,
            bin: true,
            best: false,
            px: [80, 60],
            files: vec![("ann/Pics/B", 1, 0), ("ann/Pics/C", 1, 0)],
            copies: vec!["B2"],
            cells: b,
            decided: json!({"check": 5, "mine": {"names": null, "rating": null}, "best": people}),
            details: json!({"date": "2024-05-01T10:00:00", "place": null, "camera": null}),
            arriving: json!([]),
        },
        Col {
            id: "C",
            name: "c.jpg",
            version: 2,
            bin: false,
            best: true,
            px: [64, 48],
            files: vec![("ann/Pics/G", 1, 0)],
            copies: vec![],
            cells: c,
            decided: Json::Null,
            details: no.clone(),
            arriving: json!([]),
        },
        Col {
            id: "D",
            name: "small.jpg",
            version: 2,
            bin: true,
            best: false,
            px: [56, 42],
            files: vec![("ann/Pics/D", 2, 0), ("ann/Pics/E", 1, 0)],
            copies: vec!["D2", "D3"],
            cells: d,
            decided: json!({"check": 2, "mine": [56, 42], "best": [64, 48]}),
            details: no,
            arriving: json!([]),
        },
    ]
}

fn photo(c: &Col, base: &Json) -> Json {
    let mut p = base.clone();
    p["id"] = c.id.into();
    p["name"] = c.name.into();
    p["where"] = c.files[0].0.into();
    p["best"] = c.best.into();
    p["ticked"] = c.bin.into();
    p["can_bin"] = true.into();
    p["copies"] = json!(c.copies);
    p["pixels"] = json!(c.px);
    let total: u64 = c.files.iter().map(|f| f.1).sum();
    p["version"] = json!({"bucket": if c.bin { "bin" } else { "keep" }, "files_total": total, "files": [], "cells": [], "kind": "saved_again", "why": {"key": "lost.no_difference"}});
    let folders: Vec<Json> = c
        .files
        .iter()
        .enumerate()
        .map(|(i, (f, n, hard))| {
            let rows: Vec<Json> = (0..*n)
                .map(|k| json!({"id": format!("{}-{i}-{k}", c.id), "name": c.name, "size": 869, "modified": 1_700_000_000 + k, "hard": k < *hard}))
                .collect();
            json!({"folder": f, "files": n, "bytes": n * 869, "hard": hard, "rows": rows})
        })
        .collect();
    p["v3"] = json!({
        "version": c.version, "version_best": if c.best { c.id } else { "" }, "default": if c.bin { "bin" } else { "keep" },
        "default_reason": if c.best { "best" } else { "lesser" }, "hard": null, "moves_to": null, "mine": true,
        "arriving": c.arriving, "has": {"date": false, "place": false, "camera": false},
        "gives": {"date": false, "place": false, "camera": false}, "receiver": "A", "moment": false,
        "cells": c.cells, "decided_by": c.decided, "folders": folders, "details": c.details,
    });
    p
}

fn group_of(cols: &[Col]) -> LGroup {
    let all: Json = serde_json::from_str(SCENE_A).unwrap();
    let mut g = all[0].clone();
    let base = g["photos"][0].clone();
    g["photos"] = Json::Array(cols.iter().map(|c| photo(c, &base)).collect());
    let files: u64 = cols.iter().map(|c| c.files.iter().map(|f| f.1).sum::<u64>()).sum();
    let bin: u64 = cols.iter().filter(|c| c.bin).map(|c| 1 + c.copies.len() as u64).sum();
    g["versions_n"] = cols.iter().map(|c| c.version).collect::<std::collections::BTreeSet<u64>>().len().into();
    g["files_n"] = files.into();
    g["keep_n"] = (files - bin).into();
    g["bin_n"] = bin.into();
    g["stay_n"] = 0.into();
    g["lost_counts"] = json!({});
    let reply = json!({"enabled": true, "ai_tags": "on", "offset": 0, "total": 1, "free": 0, "groups": [g]});
    let mut l = Looks { asked: Some("*".into()), ..Default::default() };
    l.take("*", &reply);
    l.groups[0].clone()
}

/// Also the Compare details pop-up's scene (S11b, compare_ui_tests.rs).
pub(in crate::home) fn scene() -> LGroup {
    group_of(&scene_cols())
}

/// S11b UI tests: the scene with A's own date, so Keep leaves it (Source::Own).
pub(in crate::home) fn scene_own_date() -> LGroup {
    let mut cols = scene_cols();
    cols[0].details = json!({"date": "2023-01-01T09:00:00", "place": null, "camera": null});
    group_of(&cols)
}

/// S11b UI tests: nothing arrives onto A although B has a date (Source::NothingMoves).
pub(in crate::home) fn scene_nothing_moves() -> LGroup {
    let mut cols = scene_cols();
    cols[0].arriving = json!([]);
    group_of(&cols)
}

/// S11b UI tests: the scene with `n` copies in all (the four of `scene` + extra version-2 Bin copies).
pub(in crate::home) fn scene_copies(n: usize) -> LGroup {
    let mut cols = scene_cols();
    let extra = [("E", "e.jpg", "ann/Pics/H"), ("F", "f.jpg", "ann/Pics/I"), ("G", "g.jpg", "ann/Pics/J")];
    for (id, name, folder) in extra.iter().take(n.saturating_sub(4)) {
        let d = &cols[3];
        let col = Col {
            id,
            name,
            version: d.version,
            bin: true,
            best: false,
            px: d.px,
            files: vec![(folder, 1, 0)],
            copies: vec![],
            cells: d.cells.clone(),
            decided: d.decided.clone(),
            details: d.details.clone(),
            arriving: json!([]),
        };
        cols.push(col);
    }
    group_of(&cols)
}

/// The scene with version 2's first copy between version 1's two (the order A, C, B, D): a
/// version split by another (card 368 S12).
pub(in crate::home) fn scene_split() -> LGroup {
    let mut cols = scene_cols();
    cols.swap(1, 2);
    group_of(&cols)
}

/// 412 files in two folders (+ the scene's other files), only the first rows sent.
pub(in crate::home) fn scene_412() -> LGroup {
    let mut cols = scene_cols();
    cols[3].files = vec![("ann/Pics/D", 300, 0), ("ann/Pics/E", 112, 0)];
    cols[3].copies = (0..411).map(|i| &*Box::leak(format!("D{i}").into_boxed_str())).collect();
    let mut g = group_of(&cols);
    for f in g.pics[3].v3.as_mut().unwrap().compare.folders.as_mut().unwrap() {
        f.rows.truncate(50);
    }
    g
}

fn checks(m: &Model) -> Vec<u8> {
    m.rows.iter().map(|r| r.check).collect()
}

fn cell<'a>(m: &'a Model, check: u8, col: usize) -> &'a Cell {
    &m.rows.iter().find(|r| r.check == check).unwrap_or_else(|| panic!("row {check} not shown: {:?}", checks(m))).cells[col]
}

#[test]
fn rows_default_to_the_differing_and_deciding_checks_in_rule_order() {
    let m = Model::build(&scene(), false).unwrap();
    // pixels, quality, people, folder, file size differ; yours, original, place, notes, oldest do not.
    assert_eq!(checks(&m), vec![2, 3, 5, 8, 9]);
    assert_eq!(m.hidden, 5);
    assert!(m.rows.iter().all(|r| r.differs || r.decides));
    // Show all: every check, in rule order, nothing hidden.
    let all = Model::build(&scene(), true).unwrap();
    assert_eq!(checks(&all), (1..=10).collect::<Vec<u8>>());
    assert_eq!(all.hidden, 0);
    assert_eq!(all.rows[0].name, "yours");
}

#[test]
fn a_deciding_check_is_shown_even_when_its_values_match() {
    // D lost at "original" although every column shows the same there: the row stays.
    let mut cols = scene_cols();
    cols[3].decided = json!({"check": 4, "mine": null, "best": null});
    cols[3].cells = {
        let mut c = cols[3].cells.clone();
        c[1]["outcome"] = "same".into();
        c[3]["outcome"] = "lost".into();
        c
    };
    let m = Model::build(&group_of(&cols), false).unwrap();
    let row = m.rows.iter().find(|r| r.check == 4).expect("the deciding row is shown");
    assert!(row.decides && !row.differs);
    assert_eq!((row.cells[3].mark, row.cells[3].rec), (Mark::LostHere, Rec::NotRecorded), "outlined, and still says not recorded");
}

#[test]
fn each_cell_says_wins_lost_here_or_not_recorded() {
    let m = Model::build(&scene(), true).unwrap();
    // Picture size: A and B are equal (a quiet "same", card 368 S12 A2, as C wins); C wins its version, D lost there.
    let marks = |n: u8| -> Vec<Mark> { m.rows.iter().find(|r| r.check == n).unwrap().cells.iter().map(|c| c.mark).collect() };
    assert_eq!(marks(2), vec![Mark::Same, Mark::Same, Mark::Best, Mark::LostHere]);
    // People: only B lost (its version's best has Ann).
    assert_eq!(marks(5), vec![Mark::Best, Mark::LostHere, Mark::NotRecorded, Mark::NotRecorded]);
    // ... and B's outlined cell still says the file does not record it.
    assert_eq!(cell(&m, 5, 1).rec, Rec::NotRecorded);
    // A check the file cannot answer.
    assert_eq!(marks(6), vec![Mark::NotRecorded; 4]);
    // A check that does not count for the pair is plain, and so is the best copy's cell there.
    assert_eq!(marks(3), vec![Mark::Plain; 4]);
    assert!(!cell(&m, 3, 1).counts && cell(&m, 3, 0).counts);
    // A copy that is worse here gets no tick (and no outline unless it is the deciding check).
    let mut cols = scene_cols();
    cols[1].cells = {
        let mut c = cols[1].cells.clone();
        c[2]["outcome"] = "worse".into();
        c
    };
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(cell(&m, 3, 1).mark, Mark::Plain);
    assert_eq!(cell(&m, 3, 0).mark, Mark::Best, "the copies differ now, so the better one wins");
}

#[test]
fn a_better_cell_gets_the_tick_and_the_best_copy_without_the_value_gets_none() {
    let mut cols = scene_cols();
    // B has a place its version's best A lacks: outcome better (rule 4).
    cols[1].cells = {
        let mut c = cols[1].cells.clone();
        c[5] = json!({"check": 6, "value": {"lat": 51.5, "lon": -0.14, "name": null}, "recorded": "rec", "outcome": "better"});
        c
    };
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(cell(&m, 6, 1).mark, Mark::Best);
    assert_eq!(cell(&m, 6, 0).mark, Mark::NotRecorded, "the best copy has no place: no tick");
}

#[test]
fn unread_is_still_reading_and_never_hidden_as_the_same() {
    let mut cols = scene_cols();
    for c in cols.iter_mut() {
        c.cells = {
            let mut x = c.cells.clone();
            x[6] = json!({"check": 7, "value": null, "recorded": "unread", "outcome": "na"});
            x
        };
    }
    let m = Model::build(&group_of(&cols), false).unwrap();
    assert!(checks(&m).contains(&7), "{:?}", checks(&m));
    // Every column is still reading it: the values look equal, the row must still be shown.
    assert_eq!(cell(&m, 7, 0).mark, Mark::Reading);
    assert!(!m.same.same.contains(&"title and notes") && !m.same.not_recorded.contains(&"title and notes"));
}

#[test]
fn the_same_in_every_version_line_lists_what_is_hidden() {
    let m = Model::build(&scene(), false).unwrap();
    assert_eq!(m.same.same, vec!["yours", "oldest"]);
    // original, place and notes are recorded nowhere; camera too (details), date differs (B has one).
    assert_eq!(m.same.not_recorded, vec!["original", "place", "title and notes", "camera"]);
    // With Show all nothing is hidden, but the line is still the same facts.
    assert_eq!(Model::build(&scene(), true).unwrap().hidden, 0);
}

#[test]
fn boxes_equal_the_card_header_and_follow_a_flipped_tick() {
    let g = scene();
    let m = Model::build(&g, false).unwrap();
    assert_eq!((m.boxes.keep_files, m.boxes.bin_files), (2, 5));
    assert_eq!(g.v3_button(), "Keep 2 files, bin 5");
    assert_eq!((m.boxes.keep_versions.clone(), m.boxes.bin_versions.clone()), (vec![1, 2], vec![1, 2]));
    // Untick D: its 3 files are kept, the boxes and the header move together; D no longer lost here.
    let mut g2 = g.clone();
    g2.pics[3].ticked = false;
    let m2 = Model::build(&g2, false).unwrap();
    assert_eq!((m2.boxes.keep_files, m2.boxes.bin_files), (5, 2));
    assert_eq!(g2.v3_button(), "Keep 5 files, bin 2");
    assert_eq!(cell(&m2, 2, 3).mark, Mark::Plain);
    assert!(!m2.columns[3].binned && m2.columns[3].lost_at.is_none());
    assert_eq!(m2.boxes.bin_versions, vec![1]);
}

#[test]
fn folders_and_files_get_keep_or_bin_from_the_ticks_and_agree_with_the_header() {
    let g = scene();
    let m = Model::build(&g, false).unwrap();
    assert!(m.folders_agree);
    let f = |n: &str| m.folders.iter().find(|f| f.folder == n).unwrap().clone();
    assert_eq!((f("ann/Pics/A").keep, f("ann/Pics/A").bin), (1, 0));
    assert_eq!((f("ann/Pics/B").keep, f("ann/Pics/B").bin), (0, 1));
    assert_eq!((f("ann/Pics/D").keep, f("ann/Pics/D").bin), (0, 2));
    assert_eq!(m.folders.iter().map(|f| f.files).sum::<u64>(), 7);
    assert_eq!(m.folders[0].folder, "ann/Pics/D", "biggest folder first");
    let files = m.files.as_ref().expect("every file listed");
    assert_eq!((files.iter().filter(|f| f.keep).count(), files.iter().filter(|f| !f.keep).count()), (2, 5));
    assert_eq!(files[0].saved, Some(1_700_000_000));
    // Flip D's tick: its folders become Keep and the sums still agree.
    let mut g2 = g.clone();
    g2.pics[3].ticked = false;
    let m2 = Model::build(&g2, false).unwrap();
    assert!(m2.folders_agree);
    assert_eq!(m2.folders.iter().find(|f| f.folder == "ann/Pics/D").map(|f| (f.keep, f.bin)), Some((2, 0)));
    assert_eq!(m2.files.as_ref().unwrap().iter().filter(|f| !f.keep).count(), 2);
}

#[test]
fn another_persons_file_stays_in_a_binned_column_and_says_whose() {
    let m = Model::build(&scene_bens_file(), false).unwrap();
    assert_eq!((m.boxes.keep_files, m.boxes.bin_files), (3, 4));
    assert!(m.folders_agree);
    let files = m.files.unwrap();
    let ben = files.iter().find(|f| f.folder == "ben/Pics/C").unwrap();
    assert!(ben.keep);
    assert_eq!(ben.why.as_deref(), Some("Ben's file, so it is kept"));
    assert!(files.iter().filter(|f| f.column == 1 && f.folder == "ann/Pics/B").all(|f| !f.keep && f.why.is_none()));
}

/// The scene with B's second file (ben/Pics/C) Ben's: not in `copies`, a hard row in its folder.
pub(in crate::home) fn scene_bens_file() -> LGroup {
    let mut cols = scene_cols();
    cols[1].files = vec![("ann/Pics/B", 1, 0), ("ben/Pics/C", 1, 1)];
    cols[1].copies = vec![];
    let mut g = group_of(&cols);
    g.pics[1].files = vec![super::super::lookalikes::LFile {
        id: "B-1-0".into(),
        name: "same.jpg".into(),
        folder: "ben/Pics/C".into(),
        size: 876,
        bucket: "stay".into(),
        stay: Some("theirs".into()),
        owner: Some("Ben".into()),
    }];
    g
}

#[test]
fn a_folder_rows_cap_keeps_the_counts_and_drops_the_per_file_list() {
    // 412 files in two folders, only the first rows sent: counts are exact, no per-file list.
    let mut g = scene_412();
    let m = Model::build(&g, false).unwrap();
    assert_eq!(m.folders.iter().map(|f| f.files).sum::<u64>(), 416);
    assert_eq!((m.boxes.keep_files, m.boxes.bin_files), (2, 414));
    assert!(m.folders_agree && m.files.is_none());
    // A header that disagrees with the folder sums: the model refuses per-folder Keep/Bin.
    g.counts.as_mut().unwrap().files += 1;
    assert!(!Model::build(&g, false).unwrap().folders_agree);
}

#[test]
fn details_name_which_copy_each_value_comes_from() {
    let m = Model::build(&scene(), false).unwrap();
    let date = m.details.iter().find(|d| d.field == Field::Date).unwrap();
    // A (kept, version 1) records no date; it arrives from B, which has one.
    let a = date.kept.iter().find(|k| k.column == 0).unwrap();
    assert_eq!(a.source, Source::From(1, "same.jpg".into()));
    assert_eq!(a.value.as_deref(), Some("2024-05-01 10:00:00"));
    // C (kept) has nothing arriving and nothing of its own.
    assert_eq!(date.kept.iter().find(|k| k.column == 2).unwrap().source, Source::NothingMoves);
    assert_eq!(date.values[1], (1, Some("2024-05-01 10:00:00".into())));
    // Binned columns are not listed as kept.
    assert_eq!(date.kept.iter().map(|k| k.column).collect::<Vec<_>>(), vec![0, 2]);
    // A kept copy that has its own value keeps it, whatever arrives.
    let mut cols = scene_cols();
    cols[0].details = json!({"date": "2023-01-01T09:00:00", "place": {"lat": 51.5, "lon": -0.14, "name": "London"}, "camera": "Canon X"});
    let m = Model::build(&group_of(&cols), false).unwrap();
    let d = |f| m.details.iter().find(|d| d.field == f).unwrap().kept[0].clone();
    assert_eq!(d(Field::Date).source, Source::Own);
    assert_eq!(d(Field::Place).value.as_deref(), Some("London"));
    assert_eq!(d(Field::Camera).value.as_deref(), Some("Canon X"));
}

#[test]
fn a_changed_tick_stops_naming_where_a_detail_comes_from() {
    let mut g = scene();
    g.pics[1].ticked = false; // the person kept B: the server's arrival was worked out without that
    let m = Model::build(&g, false).unwrap();
    let date = m.details.iter().find(|d| d.field == Field::Date).unwrap();
    let a = date.kept.iter().find(|k| k.column == 0).unwrap();
    assert_eq!((a.source.clone(), a.value.clone()), (Source::Unsure, None));
}

#[test]
fn a_place_without_a_name_shows_its_coordinates() {
    let mut cols = scene_cols();
    cols[1].details = json!({"date": null, "place": {"lat": 51.501, "lon": -0.142, "name": null}, "camera": null});
    let m = Model::build(&group_of(&cols), false).unwrap();
    let place = m.details.iter().find(|d| d.field == Field::Place).unwrap();
    assert_eq!(place.values[1].1.as_deref(), Some("51.5010, -0.1420"));
}

#[test]
fn a_moment_column_never_gets_a_tick_or_lost_here() {
    let mut g = scene();
    g.pics[3].v3.as_mut().unwrap().moment = true;
    let m = Model::build(&g, false).unwrap();
    assert!(m.columns[3].moment && m.columns[3].lost_at.is_none());
    assert_eq!(cell(&m, 2, 3).mark, Mark::Plain);
}

#[test]
fn nothing_is_modelled_from_an_incomplete_answer() {
    // 9 checks: no model at all.
    let mut cols = scene_cols();
    cols[2].cells = Json::Array(cols[2].cells.as_array().unwrap()[..9].to_vec());
    assert!(Model::build(&group_of(&cols), false).is_none());
    // A repeated check id: no model.
    let mut cols = scene_cols();
    let mut v = cols[0].cells.as_array().unwrap().clone();
    v[9]["check"] = 1.into();
    cols[0].cells = Json::Array(v);
    assert!(Model::build(&group_of(&cols), false).is_none());
    // An answer from before S11 (no cells in v3): no model.
    let mut cols = scene_cols();
    cols[0].cells = Json::Null;
    assert!(Model::build(&group_of(&cols), false).is_none());
}

#[test]
fn unknown_words_and_missing_parts_fail_closed() {
    // An unknown `recorded` word is never "recorded"; an unknown outcome never ticks.
    let mut cols = scene_cols();
    cols[0].cells = {
        let mut c = cols[0].cells.clone();
        c[1]["outcome"] = "excellent".into();
        c[4]["recorded"] = "maybe".into();
        c
    };
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(cell(&m, 2, 0).mark, Mark::Plain);
    assert_eq!(cell(&m, 5, 0).mark, Mark::Plain);
    // No folders sent: no per-folder Keep/Bin and no per-file list.
    let mut g = scene();
    g.pics[0].v3.as_mut().unwrap().compare.folders = None;
    let m = Model::build(&g, false).unwrap();
    assert!(!m.folders_agree && m.files.is_none());
    // A hard flag the row does not carry means the file stays.
    let v = parse(&json!({"folders": [{"folder": "f", "files": 1, "bytes": 1, "hard": 0, "rows": [{"id": "x", "name": "n", "size": 1}]}]}));
    assert!(v.folders.unwrap()[0].rows[0].hard);
}

#[test]
fn parse_reads_the_servers_names_exactly() {
    let c = scene_cols();
    let p = parse(&photo(&c[1], &serde_json::from_str::<Json>(SCENE_A).unwrap()[0]["photos"][0])["v3"]);
    assert_eq!((p.cells.len(), p.decided), (10, Some(5)));
    assert_eq!(p.cells[4].out, Out::Lost);
    assert_eq!(p.cells[3].rec, Rec::NotRecorded);
    assert_eq!(p.folders.as_ref().map(Vec::len), Some(2));
    assert_eq!(p.details.as_ref().and_then(|d| d.date.clone()).as_deref(), Some("2024-05-01 10:00:00"));
    let a = parse(&photo(&c[0], &serde_json::from_str::<Json>(SCENE_A).unwrap()[0]["photos"][0])["v3"]);
    assert_eq!(a.arriving, vec![("date".to_string(), "B".to_string())]);
    assert_eq!(a.decided, None);
}

#[test]
fn file_sizes_are_compared_by_their_bytes_not_by_each_columns_own_gap() {
    // Every column has the same bytes; only the gap to its own version's best differs.
    let mut cols = scene_cols();
    for (c, gap) in cols.iter_mut().zip([0, 8, 0, 3]) {
        c.cells = {
            let mut x = c.cells.clone();
            x[8]["value"] = size(869, gap);
            x
        };
    }
    let m = Model::build(&group_of(&cols), false).unwrap();
    assert!(!checks(&m).contains(&9), "{:?}", checks(&m));
    assert!(m.same.same.contains(&"file size"));
}

#[test]
fn a_moment_column_never_says_it_moves_and_a_column_without_details_claims_nothing() {
    let mut g = scene();
    g.pics[3].v3.as_mut().unwrap().compare.cells[1].out = Out::Better;
    g.pics[3].v3.as_mut().unwrap().moment = true;
    let m = Model::build(&g, true).unwrap();
    assert_eq!(cell(&m, 2, 3).mark, Mark::Plain);
    // One column whose details were not sent: the line never says "camera recorded in no file".
    let mut g = scene();
    g.pics[2].v3.as_mut().unwrap().compare.details = None;
    let m = Model::build(&g, false).unwrap();
    assert!(!m.same.not_recorded.contains(&"camera") && !m.same.same.contains(&"camera"), "{:?}", m.same);
}

#[test]
fn the_reason_a_file_stays_follows_whose_it_is() {
    // A file shared with me, a file of someone unnamed, and a whole hard column ("Not compared yet").
    let mut cols = scene_cols();
    cols[1].files = vec![("ann/Pics/B", 1, 0), ("sh/C", 1, 1)];
    cols[1].copies = vec![];
    let mut g = group_of(&cols);
    let lf = |stay: &str| super::super::lookalikes::LFile { id: "B-1-0".into(), stay: Some(stay.into()), ..Default::default() };
    g.pics[1].files = vec![lf("shared")];
    let m = Model::build(&g, false).unwrap();
    assert_eq!(m.files.as_ref().unwrap().iter().find(|f| f.folder == "sh/C").unwrap().why.as_deref(), Some("Shared with you, so it is kept"));
    g.pics[1].files = vec![];
    let m = Model::build(&g, false).unwrap();
    assert_eq!(
        m.files.as_ref().unwrap().iter().find(|f| f.folder == "sh/C").unwrap().why.as_deref(),
        None,
        "a file past the 200 the server listed is not guessed"
    );
    // A hard column: nothing of it is binned, every file says why.
    let mut g = scene();
    let v = g.pics[3].v3.as_mut().unwrap();
    v.hard = Some("not_compared".into());
    g.pics[3].ticked = false;
    for f in g.pics[3].v3.as_mut().unwrap().compare.folders.as_mut().unwrap() {
        f.hard = f.files;
        f.rows.iter_mut().for_each(|r| r.hard = true);
    }
    let m = Model::build(&g, false).unwrap();
    let d: Vec<_> = m.files.as_ref().unwrap().iter().filter(|f| f.column == 3).collect();
    assert!(d.iter().all(|f| f.keep && f.why.as_deref() == Some("Not compared yet")), "{d:?}");
}

#[test]
fn after_make_this_the_best_copy_the_old_marks_are_blank_and_details_are_unsure() {
    // Reviewer's probe: the server measured A as the best of version 1; the person makes B the best.
    let mut g = scene();
    g.make_best_v3(1);
    let m = Model::build(&g, true).unwrap();
    let marks = |i: usize| m.rows.iter().flat_map(|r| r.cells.get(i)).filter(|c| matches!(c.mark, Mark::Best | Mark::LostHere)).count();
    assert_eq!((marks(0), marks(1)), (0, 0), "no tick on the copy about to be binned, none on the new best");
    assert!(m.columns[0].reworked && m.columns[1].reworked && m.columns[0].lost_at.is_none());
    assert!(!m.columns[2].reworked && marks(2) > 0, "the other version is untouched");
    // Facts about the file itself still show.
    assert_eq!(cell(&m, 6, 0).mark, Mark::NotRecorded);
    // The details are not named from the server's old arrivals.
    let date = m.details.iter().find(|d| d.field == Field::Date).unwrap();
    assert!(date.kept.iter().all(|k| k.source == Source::Unsure || k.source == Source::Own));
}

#[test]
fn frees_is_what_the_ticked_columns_free_and_follows_a_tick() {
    let g = scene();
    let m = Model::build(&g, false).unwrap();
    assert_eq!(m.boxes.frees, g.v3_free());
    assert!(m.boxes.frees > 0);
    let mut g2 = g.clone();
    g2.pics[3].ticked = false;
    let m2 = Model::build(&g2, false).unwrap();
    assert_eq!(m2.boxes.frees, g2.v3_free());
    assert!(m2.boxes.frees < m.boxes.frees);
}

#[test]
fn nothing_is_recorded_anywhere_is_its_own_word() {
    let mut cols = scene_cols();
    cols[1].details = json!({"date": null, "place": null, "camera": null});
    cols[0].arriving = json!([]);
    let m = Model::build(&group_of(&cols), false).unwrap();
    let date = m.details.iter().find(|d| d.field == Field::Date).unwrap();
    assert!(date.kept.iter().all(|k| k.source == Source::NoneRecorded), "{:?}", date.kept);
}

#[test]
fn a_reworked_version_blanks_lost_better_and_arrivals_even_with_the_servers_ticks() {
    let mut g = scene();
    // Ticks are the server's own; only the reworked flag says the answer is out of date.
    g.pics[1].v3.as_mut().unwrap().reworked = true;
    g.pics[1].v3.as_mut().unwrap().compare.cells[0].out = Out::Better;
    let m = Model::build(&g, true).unwrap();
    assert!(m.columns[1].binned && m.columns[1].reworked);
    assert_eq!(m.columns[1].lost_at, None, "B was lost at people; not any more once reworked");
    assert_eq!(cell(&m, 1, 1).mark, Mark::Plain, "a reworked column's Better is no tick");
    let date = m.details.iter().find(|d| d.field == Field::Date).unwrap();
    assert_eq!(date.kept.iter().find(|k| k.column == 0).unwrap().source, Source::Unsure);
}

// ---------------------------------------------------------------- card 368 S1

/// One cell of a column's `cells` (by check id) replaced.
fn set(cells: &mut Json, check: usize, value: Json, recorded: &str, outcome: &str) {
    cells[check - 1] = json!({"check": check, "value": value, "recorded": recorded, "outcome": outcome});
}

fn original(yes: bool) -> Json {
    if yes { json!({"yes": true, "why": [], "software": null}) } else { json!({"yes": false, "why": ["software"], "software": "Adobe Lightroom"}) }
}

/// The checks in the order James chose (camera original 4th, file size 5th), ids unchanged.
pub(in crate::home) const NEW_ORDER: [u8; 10] = [1, 2, 3, 4, 9, 5, 6, 7, 8, 10];

fn in_order(cells: &Json, order: &[u8]) -> Json {
    Json::Array(order.iter().map(|&n| cells[n as usize - 1].clone()).collect())
}

/// James's 17 Dec group. A: version 1's best, the camera original, 5,120,000 bytes, saved 16
/// May 2013 14:02:07. B: Bin, a re-save (lost at camera original), 0.9% bigger, saved the same
/// day 48 s later. C: version 2's best (not a camera original either). D: Bin, 10.5% smaller
/// than C (lost at file size, id 9), saved later. `order` = the order the server lists the checks.
pub(in crate::home) fn scene_s1(order: &[u8]) -> LGroup {
    group_of(&s1_cols(order))
}

/// Card 368 S13f-1: [`scene_s1`] (James's order) with some columns' row-10 cell replaced:
/// (column, date taken or `None` = "No date taken", the server's outcome against the version's best).
pub(in crate::home) fn scene_s1_dates(dates: &[(usize, Option<&str>, &str)]) -> LGroup {
    let mut cols = s1_cols(&(1..=10).collect::<Vec<u8>>());
    s1_set_dates(&mut cols, dates);
    for c in &mut cols {
        c.cells = in_order(&c.cells, &NEW_ORDER);
    }
    group_of(&cols)
}

/// Card 368 S13f-1: [`scene_s1_dates`] with a THIRD version: E (version 3's best) and F (its Bin
/// copy, taken later) built like C and D; `dates` may name columns 4 (E) and 5 (F).
pub(in crate::home) fn scene_s1_three(dates: &[(usize, Option<&str>, &str)]) -> LGroup {
    let mut cols = s1_cols(&(1..=10).collect::<Vec<u8>>());
    for (k, (id, name)) in [("E", "e.jpg"), ("F", "f.jpg")].into_iter().enumerate() {
        let c = &cols[2 + k];
        let e = Col {
            id,
            name,
            version: 3,
            bin: c.bin,
            best: c.best,
            px: c.px,
            files: vec![("ada/Pics/V3", 1, 0)],
            copies: vec![],
            cells: c.cells.clone(),
            decided: c.decided.clone(),
            details: c.details.clone(),
            arriving: json!([]),
        };
        cols.push(e);
    }
    set(&mut cols[4].cells, 10, json!("2015-01-01T10:00:00Z"), "rec", "best");
    set(&mut cols[5].cells, 10, json!("2017-01-01T10:00:00Z"), "rec", "worse");
    s1_set_dates(&mut cols, dates);
    for c in &mut cols {
        c.cells = in_order(&c.cells, &NEW_ORDER);
    }
    group_of(&cols)
}

/// [`scene_s1_dates`] with only the columns `keep` (indices into A, B, C, D), in that order: e.g.
/// `[0, 2]` = two versions of one copy each. `dates` indices are A=0..D=3 as in the full scene.
pub(in crate::home) fn scene_s1_only(keep: &[usize], dates: &[(usize, Option<&str>, &str)]) -> LGroup {
    let mut cols = s1_cols(&(1..=10).collect::<Vec<u8>>());
    s1_set_dates(&mut cols, dates);
    let mut out: Vec<Col> = Vec::new();
    for (i, mut c) in cols.into_iter().enumerate() {
        if keep.contains(&i) {
            c.cells = in_order(&c.cells, &NEW_ORDER);
            out.push(c);
        }
    }
    group_of(&out)
}

/// `Some("unread")` = the server's "unread" (still being read) with no value; `Some("unknown")` =
/// a `recorded` word the page does not know (with a 2001 date that must not count).
fn s1_set_dates(cols: &mut [Col], dates: &[(usize, Option<&str>, &str)]) {
    for &(i, d, outcome) in dates {
        match d {
            Some("unread") => set(&mut cols[i].cells, 10, Json::Null, "unread", outcome),
            Some("unknown") => set(&mut cols[i].cells, 10, json!("2001-01-01T10:00:00Z"), "odd", outcome),
            Some(t) => set(&mut cols[i].cells, 10, json!(t), "rec", outcome),
            None => set(&mut cols[i].cells, 10, Json::Null, "none", outcome),
        }
    }
}

fn s1_cols(order: &[u8]) -> Vec<Col> {
    let mut cols = scene_cols();
    let day = |t: &str| json!(t);
    set(&mut cols[0].cells, 4, original(true), "rec", "best");
    set(&mut cols[0].cells, 9, size(5_120_000, 0), "rec", "best");
    set(&mut cols[0].cells, 10, day("2013-05-16T14:02:07Z"), "rec", "best");
    set(&mut cols[1].cells, 4, original(false), "rec", "lost");
    set(&mut cols[1].cells, 5, people_none(), "rec", "same");
    set(&mut cols[1].cells, 9, size(5_166_000, 9), "rec", "same");
    set(&mut cols[1].cells, 10, day("2013-05-16T14:02:55Z"), "rec", "worse");
    cols[1].decided = json!({"check": 4, "mine": original(false), "best": original(true)});
    set(&mut cols[0].cells, 5, people_none(), "rec", "best");
    set(&mut cols[2].cells, 4, original(false), "rec", "best");
    set(&mut cols[2].cells, 9, size(2_100_000, 0), "rec", "best");
    set(&mut cols[2].cells, 10, day("2014-06-09T10:00:00Z"), "rec", "best");
    set(&mut cols[3].cells, 2, json!([64, 48]), "rec", "same");
    set(&mut cols[3].cells, 4, original(false), "rec", "same");
    set(&mut cols[3].cells, 9, size(1_880_000, 105), "rec", "lost");
    set(&mut cols[3].cells, 10, day("2016-02-02T10:00:00Z"), "rec", "worse");
    cols[3].decided = json!({"check": 9, "mine": size(1_880_000, 105), "best": size(2_100_000, 0)});
    for c in &mut cols {
        c.cells = in_order(&c.cells, order);
    }
    cols
}

/// Card 368 S2's scene, in James's order. A: version 1's best, the camera original. B (2 files,
/// a stack; continues version 1 beside the pinned best copy): Bin, equal to A until the last
/// check, so its heading says "lost at check 10". C: version 2's best. D (3 files, a stack):
/// Bin, lost at picture size; its file is 1.9% smaller than C's and the server calls that
/// "worse" (it counted).
pub(in crate::home) fn scene_s2() -> LGroup {
    let mut cols = scene_cols();
    let day = |t: &str| json!(t);
    set(&mut cols[0].cells, 4, original(true), "rec", "best");
    set(&mut cols[0].cells, 5, people_none(), "rec", "best");
    set(&mut cols[0].cells, 9, size(5_120_000, 0), "rec", "best");
    set(&mut cols[0].cells, 10, day("2013-05-16T14:02:07Z"), "rec", "best");
    set(&mut cols[1].cells, 4, original(true), "rec", "same");
    set(&mut cols[1].cells, 5, people_none(), "rec", "same");
    set(&mut cols[1].cells, 9, size(5_120_000, 0), "rec", "same");
    set(&mut cols[1].cells, 10, day("2013-05-16T14:02:55Z"), "rec", "lost");
    cols[1].decided = json!({"check": 10, "mine": day("2013-05-16T14:02:55Z"), "best": day("2013-05-16T14:02:07Z")});
    set(&mut cols[2].cells, 4, original(false), "rec", "best");
    set(&mut cols[2].cells, 9, size(2_100_000, 0), "rec", "best");
    set(&mut cols[2].cells, 10, day("2014-06-09T10:00:00Z"), "rec", "best");
    set(&mut cols[3].cells, 4, original(false), "rec", "same");
    set(&mut cols[3].cells, 9, size(2_058_840, 19), "rec", "worse");
    set(&mut cols[3].cells, 10, day("2016-02-02T10:00:00Z"), "rec", "worse");
    for c in &mut cols {
        c.cells = in_order(&c.cells, &NEW_ORDER);
    }
    group_of(&cols)
}

fn people_none() -> Json {
    json!({"names": [], "rating": null})
}

fn marks(m: &Model, check: u8) -> Vec<Mark> {
    m.rows.iter().find(|r| r.check == check).unwrap().cells.iter().map(|c| c.mark).collect()
}

fn ticks(m: &Model) -> usize {
    m.rows.iter().flat_map(|r| &r.cells).filter(|c| c.mark == Mark::Best).count()
}

/// James 17 Dec, point 1: "Why is 'Not the camera original' marked best?"
#[test]
fn not_the_camera_original_never_gets_a_tick() {
    let m = Model::build(&scene_s1(&NEW_ORDER), true).unwrap();
    // A is the camera original and B is not: A wins, B is outlined. C and D are both not: no tick, and no "same" either (card 368 S13a: a fact in words).
    assert_eq!(marks(&m, 4), vec![Mark::Best, Mark::LostHere, Mark::Plain, Mark::Plain]);
}

#[test]
fn rows_follow_the_servers_order_and_keep_their_ids() {
    let m = Model::build(&scene_s1(&NEW_ORDER), true).unwrap();
    assert_eq!(checks(&m), NEW_ORDER.to_vec(), "the server's order, not the ids'");
    assert_eq!(m.rows[4].name, "file size", "named by id");
    // The same answer in the old order: the ids' order.
    let old: Vec<u8> = (1..=10).collect();
    assert_eq!(checks(&Model::build(&scene_s1(&old), true).unwrap()), old);
    // The stored cells stay by id whatever the order (the rest of the app reads them so).
    let g = scene_s1(&NEW_ORDER);
    let ids: Vec<u8> = g.pics[0].v3.as_ref().unwrap().compare.cells.iter().map(|c| c.check).collect();
    assert_eq!(ids, old);
}

#[test]
fn a_tick_only_where_the_versions_columns_differ() {
    // One copy in its version: no tick on any row.
    let mut cols = scene_cols();
    cols.truncate(3);
    cols.remove(1);
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(ticks(&m), 0, "a lone copy wins nothing");
    // Two equal (picture size, A and B), two that differ (people: A has Ann, B lost), and a
    // check that does not count for the pair (quality: B "na").
    let m = Model::build(&scene(), true).unwrap();
    assert_eq!(marks(&m, 2)[..2], [Mark::Same, Mark::Same], "equal, and version 2 has a winner");
    assert_eq!(marks(&m, 5)[..2], [Mark::Best, Mark::LostHere]);
    assert_eq!(marks(&m, 3)[..2], [Mark::Plain, Mark::Plain]);
    // Three copies, 5.0 / 5.1 / 4 MB with the best copy on 5.0: only 5.1 wins.
    let mut cols = scene_cols();
    let mut e = Col {
        id: "E",
        name: "e.jpg",
        version: 1,
        bin: true,
        best: false,
        px: [80, 60],
        files: vec![("ann/Pics/H", 1, 0)],
        copies: vec![],
        cells: cols[1].cells.clone(),
        decided: cols[1].decided.clone(),
        details: cols[1].details.clone(),
        arriving: json!([]),
    };
    set(&mut cols[0].cells, 9, size(5_000_000, 0), "rec", "best");
    set(&mut cols[1].cells, 9, size(5_100_000, 20), "rec", "better");
    set(&mut e.cells, 9, size(4_000_000, 200), "rec", "worse");
    cols.insert(2, e);
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(marks(&m, 9)[..3], [Mark::Plain, Mark::Best, Mark::Plain]);
    // Two Better cells: only the one holding the highest value.
    set(&mut cols[2].cells, 9, size(5_200_000, 40), "rec", "better");
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(marks(&m, 9)[..3], [Mark::Plain, Mark::Plain, Mark::Best]);
    // The best copy has the worse value (James's point 2: the Bin copy is the older file).
    let mut cols = scene_cols();
    set(&mut cols[0].cells, 10, json!("2019-06-03T10:00:00Z"), "rec", "best");
    set(&mut cols[1].cells, 10, json!("2013-05-16T14:02:07Z"), "rec", "better");
    let m = Model::build(&group_of(&cols), true).unwrap();
    // Card 368 S13f-1: B (Bin) was taken years before A, so B has the row's one tick.
    assert_eq!(marks(&m, 10)[..2], [Mark::Plain, Mark::Best]);
}

#[test]
fn a_value_that_is_not_real_never_wins() {
    // (check, a value that is not a real one, a real one): the best copy A holds it, B is worse.
    let cases: [(usize, Json, Json); 5] = [
        (1, json!({"yours": false, "owner": "Ben"}), json!(true)),
        (4, original(false), original(true)),
        (5, people_none(), json!({"names": ["Ann"], "rating": null})),
        (7, json!(false), json!(true)),
        (8, json!({"folders": 1, "kind": "unsorted"}), kind(1)),
    ];
    for (n, unreal, real) in cases {
        let build = |v: &Json| {
            let mut cols = scene_cols();
            set(&mut cols[0].cells, n, v.clone(), "rec", "best");
            set(&mut cols[1].cells, n, Json::Null, "none", "worse");
            // B lost at people in the scene; here that row is A's, so B's own row is just worse.
            Model::build(&group_of(&cols), true).unwrap()
        };
        assert_eq!(marks(&build(&unreal), n as u8)[0], Mark::Plain, "check {n}: not a real value, no tick");
        // Positive control: the same row with a real value wins.
        assert_eq!(marks(&build(&real), n as u8)[0], Mark::Best, "check {n}: a real value wins");
    }
    // A place the file does not record is never a win either.
    let mut cols = scene_cols();
    set(&mut cols[1].cells, 6, Json::Null, "none", "worse");
    assert_eq!(marks(&Model::build(&group_of(&cols), true).unwrap(), 6)[0], Mark::NotRecorded);
    // Picture size, quality, file size and oldest are always real.
    let m = Model::build(&scene_s1(&NEW_ORDER), true).unwrap();
    // Card 368 S13f-1: row 10 has ONE winner across versions (A, taken 2013; C 2014 has no tick).
    assert_eq!((marks(&m, 9)[2], marks(&m, 10)[0], marks(&m, 10)[2]), (Mark::Best, Mark::Best, Mark::Plain));
}

#[test]
fn everything_tied_shows_no_ticks() {
    let mut cols = scene_cols();
    for c in &mut cols {
        for k in 0..10 {
            if c.cells[k]["outcome"] != "best" {
                c.cells[k]["outcome"] = "same".into();
            }
        }
        c.decided = Json::Null;
    }
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(ticks(&m), 0);
    // Positive control: the scene itself has ticks.
    assert!(ticks(&Model::build(&scene(), true).unwrap()) > 0);
}

/// Card 368 S3a: the server's REAL answer once file size is asked 5th (two re-saves: a.jpg has a
/// place and is 1,200 bytes, b.jpg is 1,300 bytes and the best). The server's route test of the
/// same name (lookalike_order_tests.rs) fails when this file is not what it sends.
const ORDER_S3A: &str = include_str!("lookalikes_order_s3a.json");

/// Old tabs (spec M5): today's app, given the answer in the new order, numbers each row by its
/// place and names it by its id, and says a.jpg lost at check 5, file size.
#[test]
fn todays_app_names_every_row_of_the_new_answer_correctly() {
    let real: Vec<Json> = serde_json::from_str(ORDER_S3A).unwrap();
    let by = |n: &str| real.iter().find(|c| c["name"] == n).unwrap_or_else(|| panic!("no {n} in the server's answer"));
    let mut cols = scene_cols();
    cols.truncate(2);
    // Column 1 is the kept best (b.jpg), column 2 goes to the Bin (a.jpg).
    for (col, n) in cols.iter_mut().zip(["b.jpg", "a.jpg"]) {
        (col.cells, col.decided) = (by(n)["cells"].clone(), by(n)["decided_by"].clone());
    }
    let m = Model::build(&group_of(&cols), true).expect("the app models nothing from the server's answer");
    let got: Vec<(u8, u8, &str)> = m.rows.iter().map(|r| (r.pos, r.check, r.name)).collect();
    let want = vec![
        (1, 1, "yours"),
        (2, 2, "picture size"),
        (3, 3, "quality"),
        (4, 4, "original"),
        (5, 9, "file size"),
        (6, 5, "people and rating"),
        (7, 6, "place"),
        (8, 7, "title and notes"),
        (9, 8, "folder"),
        (10, 10, "oldest"),
    ];
    assert_eq!(got, want);
    assert_eq!((m.columns[1].lost_at, m.columns[1].lost_pos), (Some(9), Some(5)), "lost at check 5, file size");
    assert_eq!((cell(&m, 9, 0).mark, cell(&m, 9, 1).mark), (Mark::Best, Mark::LostHere));
    assert_eq!((cell(&m, 9, 0).value["bytes"].clone(), cell(&m, 9, 1).value["bytes"].clone()), (json!(1300), json!(1200)));
    // The place is a.jpg's alone and no longer decides: no "lost here" on that row.
    assert!(marks(&m, 6).iter().all(|k| *k != Mark::LostHere), "{:?}", marks(&m, 6));
}

// ---------------------------------------------------------------- card 368 S12 A2: the quiet "same"

/// The scene with check 3 (save quality) changed on D so version 2 has a winner there: C 95
/// against D 90, counted (the server calls D "worse").
fn quality_scene() -> Vec<Col> {
    let mut cols = scene_cols();
    set(&mut cols[3].cells, 3, json!(90), "rec", "worse");
    cols
}

/// James 19 Dec, point 3: version 2 has a "wins" for picture size, version 1 has none. Both
/// version 1 copies are 80 x 60, so they say "same"; the row's winner and the lost cell stay.
#[test]
fn equal_copies_of_a_version_say_same_where_another_version_wins() {
    let m = Model::build(&scene(), true).unwrap();
    assert_eq!(marks(&m, 2), vec![Mark::Same, Mark::Same, Mark::Best, Mark::LostHere]);
}

/// Version 1 has one counted copy on save quality (B "does not count"): nothing to compare, no mark.
#[test]
fn a_version_with_one_counted_copy_gets_no_same() {
    let m = Model::build(&group_of(&quality_scene()), true).unwrap();
    assert_eq!(marks(&m, 3), vec![Mark::Plain, Mark::Plain, Mark::Best, Mark::Plain]);
}

/// A row nobody wins shows no "same" at all, in any scene.
#[test]
fn a_row_with_no_winner_has_no_same() {
    for g in [scene(), scene_s1(&NEW_ORDER), scene_s2(), scene_own_date()] {
        let m = Model::build(&g, true).unwrap();
        for r in &m.rows {
            if r.cells.iter().all(|c| c.mark != Mark::Best) {
                assert!(r.cells.iter().all(|c| c.mark != Mark::Same), "row {} {:?}", r.check, r.cells.iter().map(|c| c.mark).collect::<Vec<_>>());
            }
        }
    }
}

/// An unread, not recorded or unknown cell, or a copy that differs, never joins a "same".
#[test]
fn an_unread_unrecorded_or_unknown_cell_never_says_same() {
    for (word, other) in [("unread", "rec"), ("none", "rec"), ("odd", "rec"), ("rec", "rec")] {
        let mut cols = scene_cols();
        set(&mut cols[1].cells, 2, json!([80, 60]), word, "same");
        set(&mut cols[0].cells, 2, json!([80, 60]), other, "best");
        let m = Model::build(&group_of(&cols), true).unwrap();
        let k = marks(&m, 2);
        if word == "rec" {
            assert_eq!((k[0], k[1]), (Mark::Same, Mark::Same), "positive control");
        } else {
            assert!(k[..2].iter().all(|x| *x != Mark::Same), "{word}: {k:?}");
        }
    }
    // The server calls the pair "same" although the shown values differ (a size within 2%): it says "same".
    let mut cols = scene_cols();
    set(&mut cols[1].cells, 2, json!([80, 61]), "rec", "same");
    let k = marks(&Model::build(&group_of(&cols), true).unwrap(), 2);
    assert_eq!((k[0], k[1]), (Mark::Same, Mark::Same), "{k:?}");
    // A copy the server calls lost or worse (one is better): not "same".
    let mut cols = scene_cols();
    set(&mut cols[1].cells, 2, json!([80, 60]), "rec", "worse");
    let k = marks(&Model::build(&group_of(&cols), true).unwrap(), 2);
    assert!(k[..2].iter().all(|x| *x != Mark::Same), "{k:?}");
}

/// James's real group (19 Dec): File size V1 5.0 MB vs 5.1 MB and Folder 1 vs 2 folders are
/// not equal as shown, but the server calls the pair Same, so both say "same" beside V2's win.
#[test]
fn same_follows_the_servers_verdict_not_the_shown_values() {
    let mut cols = scene_cols();
    let mb = 1_000_000u64;
    set(&mut cols[0].cells, 9, size(5_000_000, 0), "rec", "best");
    set(&mut cols[1].cells, 9, size(5_100_000, 0), "rec", "same");
    set(&mut cols[2].cells, 9, size(6 * mb, 0), "rec", "better");
    set(&mut cols[3].cells, 9, size(4 * mb, 0), "rec", "worse");
    set(&mut cols[0].cells, 8, kind(1), "rec", "best");
    set(&mut cols[1].cells, 8, kind(2), "rec", "same");
    set(&mut cols[2].cells, 8, kind(1), "rec", "better");
    set(&mut cols[3].cells, 8, kind(1), "rec", "worse");
    let m = Model::build(&group_of(&cols), true).unwrap();
    let k = marks(&m, 9);
    assert_eq!((k[0], k[1]), (Mark::Same, Mark::Same), "{k:?}");
    assert_eq!(k[2], Mark::Best, "{k:?}");
    // Folder states a fact in words: no "same" there (card 368 S13a).
    assert_eq!(marks(&m, 8)[..2], [Mark::Plain, Mark::Plain]);
    // Picture size, save quality, people tags and oldest file keep their marks beside it.
    assert_eq!(marks(&m, 2)[..2], [Mark::Same, Mark::Same]);
    assert_eq!(marks(&m, 3)[..2], [Mark::Plain, Mark::Plain]);
    // People tags: V1 wins/lost; V2's two copies hold the same people, so they say "same" (mockup).
    let mut cols2 = cols.iter().map(|c| c.cells.clone()).collect::<Vec<_>>();
    let ann = json!({"names": ["Ann"], "rating": null});
    for (i, o) in [(2, "best"), (3, "same")] {
        set(&mut cols2[i], 5, ann.clone(), "rec", o);
    }
    for (c, x) in cols.iter_mut().zip(cols2) {
        c.cells = x;
    }
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(marks(&m, 5), vec![Mark::Best, Mark::LostHere, Mark::Plain, Mark::Plain], "people is a fact in words: no same (card 368 S13a)");
    // Oldest file: one winner across the versions, no "same" beside it.
    assert!(marks(&m, 10).iter().all(|x| *x != Mark::Same), "{:?}", marks(&m, 10));
    // A copy the server calls worse in version 1: no "same" there.
    set(&mut cols[1].cells, 9, size(5_100_000, 0), "rec", "worse");
    let k = marks(&Model::build(&group_of(&cols), true).unwrap(), 9);
    assert!(k[..2].iter().all(|x| *x != Mark::Same), "{k:?}");
}

/// Card 368 S13a (James 19 Dec): the quiet "same" is only on measured rows. Two copies that both
/// say "Not the camera original" show none; equal file sizes (and picture sizes) still do.
#[test]
fn same_shows_only_on_measured_rows() {
    let m = Model::build(&scene_s1(&NEW_ORDER), true).unwrap();
    assert_eq!(marks(&m, 4)[2..], [Mark::Plain, Mark::Plain], "both not the camera original: no same");
    let mut cols = scene_cols();
    set(&mut cols[0].cells, 9, size(5_000_000, 0), "rec", "best");
    set(&mut cols[1].cells, 9, size(5_100_000, 0), "rec", "same");
    set(&mut cols[2].cells, 9, size(6_000_000, 0), "rec", "better");
    set(&mut cols[3].cells, 9, size(4_000_000, 0), "rec", "worse");
    let m = Model::build(&group_of(&cols), true).unwrap();
    assert_eq!(marks(&m, 9)[..2], [Mark::Same, Mark::Same], "equal file sizes: same");
    assert_eq!(marks(&m, 2)[..2], [Mark::Same, Mark::Same], "equal picture sizes: same");
    for r in m.rows.iter().filter(|r| ![2, 9, 10].contains(&r.check)) {
        assert!(r.cells.iter().all(|c| c.mark != Mark::Same), "row {} says same", r.check);
    }
}
