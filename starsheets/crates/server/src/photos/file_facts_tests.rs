//! Card 390 S2: a Look-alikes build reads each details file (sidecar) once, 8 at a time, before
//! the group loop, and every place that read one before keeps its own gate and today's meaning.

use super::file_facts::{Facts, hook};
use super::lookalike_date_lanes_tests::set;
use super::lookalike_date_read_tests::{png, row_for, saved_tiff};
use super::lookalike_fill_date_tests::{SAVED, SAVED_EXIF, two};
use super::lookalike_keep_moves_tests::{EXIF, set_side};
use super::lookalike_v3_tests::app_with;
use super::lookalike_viewer_answer_tests::{dans_answer, viewer_scene};
use super::real_taken::{hook as dates, saved_only_all_lanes};
use super::*;

const XMP: &str = "http://ns.adobe.com/xap/1.0/";

/// Each fact gives what today's helper gives for the same file: a typed date, a rating, none, an
/// unreadable sidecar (a link), a read-only folder and a folder that is gone. Each file differs
/// from its neighbour, so a fact placed on the wrong picture fails (mutant: off by one); an
/// unreadable sidecar stays not known, never "none" (mutant).
#[tokio::test]
async fn facts_match_the_old_reads() {
    let f = [
        ("ada/F390b/a.jpg", (80, 60)),
        ("ada/F390b/b.jpg", (72, 54)),
        ("ada/F390b/c.jpg", (64, 48)),
        ("ada/F390b/d.jpg", (56, 42)),
        ("ada/Ro390b/e.jpg", (48, 36)),
        ("ada/Gone390b/g.jpg", (40, 30)),
    ];
    let (app, _) = app_with("s390b-facts", &["ada"], &f).await;
    set_side(&app, "ada/F390b/a.jpg", &[(EXIF, "exif", "DateTimeOriginal", "2020:01:01 01:01:01")]);
    set_side(&app, "ada/F390b/b.jpg", &[(XMP, "xmp", "Rating", "3")]);
    std::os::unix::fs::symlink(app.store.full("ada/F390b/a.jpg"), app.store.full("ada/F390b/d.jpg.xmp")).unwrap();
    set_side(&app, "ada/Ro390b/e.jpg", &[(XMP, "xmp", "Rating", "0")]);
    super::edits::set_read_only("ada/Ro390b");
    std::fs::remove_dir_all(app.store.full("ada/Gone390b")).unwrap();
    let paths: Vec<String> = f.iter().map(|(p, _)| p.to_string()).collect();
    let mut facts = Facts::default();
    facts.gather(&app.store, &paths, 8);
    let st = &app.store;
    let mut seen = Vec::new();
    for p in &paths {
        let (new, old) = (facts.details(st, p, "details"), super::edits::details_file(st, p));
        let typed = old.side.as_ref().map(|s| s.as_ref().is_some_and(|d| super::sidecar_meta::read(&d.bytes).taken.is_some()));
        assert_eq!((new.writable, new.typed), (old.writable, typed), "details of {p}");
        assert_eq!(facts.hold(st, p), super::dups_keep::sidecar_hold(st, p), "hold of {p}");
        let side = super::lookalike_keep::read_side(st, p).map(|s| super::lookalike_keep::side_print(true, s.as_ref().map(|d| d.bytes.as_slice())));
        assert_eq!(facts.print(st, p, true), side, "print of {p}");
        seen.push((old.writable, super::lookalike_route::typed_flag(new.typed), facts.hold(st, p)));
    }
    use super::dups_keep::{RATED, UNCHECKED};
    let want = [
        (true, true, None),
        (true, false, Some(RATED)),
        (true, false, None),
        (false, true, Some(UNCHECKED)),
        (false, false, None),
        (false, true, Some(UNCHECKED)),
    ];
    assert_eq!(seen, want, "setup: each file gives its own answer");
    let line = format!("{} ", facts.line());
    // Today: one sidecar read per fact asked (4 per picture here = 24); now: 6 files gathered once each.
    for f in ["G1_files=6 ", "G1_reads=5 ", "G1_fail=2 ", "G1_uses=24 ", "G1_late=0 ", "reads_saved=18"] {
        assert!(line.contains(f), "{f}: {line}");
    }
    assert_eq!(facts.raw_buffers(), 0, "no raw sidecar bytes are kept");
    // Gathered again: nothing is read twice.
    facts.gather(&app.store, &paths, 8);
    assert!(facts.line().contains("G1_files=6 "), "{}", facts.line());
}

/// Dan views Ben's folder. Ben's sidecars may be gathered, but a fact is used only where today's
/// code read it: never the hold of a copy Dan can't bin, never the details of a file that is not
/// his and that is not the stack's kept file (mutants: a gate dropped at each place). Positive
/// control: Dan's own files' facts are used in the same build.
#[tokio::test]
async fn another_persons_files_are_judged_only_where_they_were_read_before() {
    let (app, _) = viewer_scene("s390b-gates").await;
    let _ = dans_answer(&app).await;
    let root = &app.store.root;
    let n = |p: &str, k: &str| hook::uses(root, p, k);
    assert!(n("dan/D/d.jpg", "details") >= 1 && n("dan/D/e.jpg", "hold") >= 1, "control: Dan's own facts were used");
    for p in ["ben/T/a.jpg", "ben/T/b.jpg"] {
        assert_eq!(n(p, "hold"), 0, "the hold of Ben's {p}: Dan can't bin it");
    }
    assert_eq!(n("ben/T/a.jpg", "details"), 0, "Ben's a.jpg is not Dan's and not the kept file of its stack");
}

/// Ben's copy is in Ada's group (she is the owner of the server and sees it), but it is not hers: no hold is used for it, and its details file is read only as the
/// kept file of its stack, if at all (mutants: `own && may_edit` dropped at the details call,
/// `can_bin` dropped at the hold call: each read would count for Ben's file). Positive control:
/// Ada's own copies' facts are used in the same build.
#[tokio::test]
async fn another_persons_copy_in_a_group_is_not_held_or_detailed_at_the_own_calls() {
    let f = [("ben/starbase-mounts/T/a.jpg", (80, 60)), ("ada/M/b.jpg", (64, 48)), ("ada/M/c.jpg", (56, 42))];
    let (app, th) = app_with("s390b-gates-edit", &["ada", "ben"], &f).await;
    super::lookalike_v3_tests::only_pairs(
        &app,
        &th,
        &[
            ("ben/starbase-mounts/T/a.jpg", "ada/M/b.jpg", "colours"),
            ("ben/starbase-mounts/T/a.jpg", "ada/M/c.jpg", "colours"),
            ("ada/M/b.jpg", "ada/M/c.jpg", "colours"),
        ],
    )
    .await;
    set_side(&app, "ben/starbase-mounts/T/a.jpg", &[(EXIF, "exif", "DateTimeOriginal", "2020:03:03 03:03:03")]);
    let t = std::time::Instant::now();
    let answer = loop {
        let r = super::http::get(&app, "/api/photos/lookalikes", Some("ada"), &[]).await;
        if r.status == 200 && r.json["refreshing"] != serde_json::json!(true) && r.json.to_string().contains("c.jpg") {
            break r.json.to_string();
        }
        assert!(t.elapsed() < std::time::Duration::from_secs(30), "ada never fresh: {}", r.json);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    let root = &app.store.root;
    let n = |p: &str, k: &str| hook::uses(root, p, k);
    assert!(answer.contains("\"a.jpg\""), "setup: Ben's copy is in Ada's group: {answer}");
    assert!(n("ada/M/b.jpg", "hold") >= 1 && n("ada/M/c.jpg", "hold") >= 1, "control: Ada's own holds were used");
    assert!(n("ada/M/b.jpg", "details") + n("ada/M/c.jpg", "details") >= 1, "control: Ada's own details were used at the page's call");
    assert_eq!(n("ben/starbase-mounts/T/a.jpg", "hold"), 0, "the hold of Ben's copy: not Ada's to bin");
    assert_eq!(n("ben/starbase-mounts/T/a.jpg", "details"), 0, "Ben's copy is not Ada's own: no details read at the page's own-and-editable call");
    // The keeper site (strict): only my own file can be a stack's keeper, so Ben's is never read
    // there; Ada's own files were read at the details site, so the keeper site takes them from
    // that read and reads nothing (the fallback read there is for an own file she may not edit,
    // which the page's library never gives: an own folder is always Edit).
    assert_eq!(n("ben/starbase-mounts/T/a.jpg", "keeper"), 0, "Ben's file is never a keeper: never read there");
    // The page may be built more than once (a refresh), and a build may not show every file yet:
    // a build that shows a file asks its print once, so every other count is exact against it.
    assert!(n("ben/starbase-mounts/T/a.jpg", "print") >= 1, "setup: Ben's copy was shown, its print asked");
    for p in ["ada/M/b.jpg", "ada/M/c.jpg"] {
        let shown = n(p, "print");
        assert!(shown >= 1, "setup: {p} was shown");
        assert_eq!(
            (n(p, "details"), n(p, "keeper")),
            (shown, 0),
            "{p}: read at the details site once per build that shows it, taken from it at the keeper site"
        );
    }
}

/// Memory (card 364): a sidecar of 200 KB is read in its lane and its bytes are dropped there: the
/// build holds facts only (mutant: the bytes are kept).
#[tokio::test]
async fn a_gather_keeps_no_raw_sidecar_bytes() {
    let f = [("ada/F390m/a.jpg", (80, 60)), ("ada/F390m/b.jpg", (72, 54))];
    let (app, _) = app_with("s390b-memory", &["ada"], &f).await;
    let big = "x".repeat(200 << 10);
    set_side(&app, "ada/F390m/a.jpg", &[(XMP, "xmp", "Label", big.as_str())]);
    set_side(&app, "ada/F390m/b.jpg", &[(XMP, "xmp", "Rating", "2")]);
    let paths: Vec<String> = f.iter().map(|(p, _)| p.to_string()).collect();
    let mut facts = Facts::with_people();
    facts.gather(&app.store, &paths, 8);
    let line = facts.line();
    let num = |k: &str| -> usize { line.split(k).nth(1).and_then(|t| t.split(' ').next()).and_then(|t| t.parse().ok()).expect(&line) };
    assert!(num("G1_bytes=") >= 200 << 10, "setup: the big sidecar was read: {line}");
    assert_eq!(facts.raw_buffers(), 0, "{line}");
    assert!(num("G1_kept_bytes=") < 4096, "the facts are small: {line}");
    assert_eq!(facts.hold(&app.store, "ada/F390m/b.jpg"), Some(super::dups_keep::RATED), "the facts still answer");
}

/// The date stage asks for a details file only for a picture whose date is only its saved one
/// (mutant: asked for every picture with a date).
#[tokio::test]
async fn the_date_stage_reads_a_details_file_only_for_a_saved_only_date() {
    let app = two("s390b-datesite", jpeg(&halves(80, 60)), jpeg(&halves(72, 54))).await;
    let rows = set(&app, "d", 8);
    let (_, _) = saved_only_all_lanes(&app, rows.clone(), 8).await;
    let n = |p: &str| hook::uses(&app.store.root, p, "date");
    let used: Vec<usize> = rows.iter().map(|r| n(&r.path)).collect();
    // kinds 0 a real date (not asked), 1 only a saved date (asked once), 2 no date (not asked), 3 gone (not asked)
    assert_eq!(used, [0, 1, 0, 0, 1, 0, 0, 1], "uses of the details file per picture");
}

/// Slice 1 review (b): a build whose every lane panics gives its permits back, so the next build
/// still gets its lanes (mutant: give the permit back only at the end of a lane's loop: the next
/// build waits for ever).
#[tokio::test]
async fn a_lane_panic_in_one_build_still_leaves_eight_lanes_for_the_next() {
    let app = two("s390b-panic", jpeg(&halves(80, 60)), jpeg(&halves(72, 54))).await;
    let boom = set(&app, "p", 8);
    for r in &boom {
        dates::set_boom(&app.store.root, &r.path, true);
    }
    let (all, _) = saved_only_all_lanes(&app, boom.clone(), 8).await;
    assert!(all.values().all(Option::is_none), "a panicked build knows nothing: {all:?}");
    for r in &boom {
        dates::set_boom(&app.store.root, &r.path, false);
    }
    let next = set(&app, "q", 40);
    for r in &next {
        dates::pause(&app.store.root, &r.path, 10);
    }
    let run = saved_only_all_lanes(&app, next.clone(), 8);
    let (all, s) = tokio::time::timeout(std::time::Duration::from_secs(60), run).await.expect("the next build never got a lane");
    assert_eq!(all.len(), 40, "{}", s.line());
    assert!(dates::most_at_once(&app.store.root, false) >= 2, "the next build ran in lanes: {}", s.line());
}

/// Slice 1 review (a): the time lanes wait for the one long read is given apart.
#[tokio::test]
async fn the_long_read_wait_is_counted_apart() {
    let app = two("s390b-wait", jpeg(&halves(80, 60)), jpeg(&halves(72, 54))).await;
    let rows: Vec<_> = (0..6)
        .map(|i| {
            let path = format!("ada/T/w{i}.png");
            std::fs::write(app.store.full(&path), png(&saved_tiff(SAVED_EXIF), 300 << 10)).unwrap();
            dates::pause(&app.store.root, &path, 40);
            row_for(&app, &path, SAVED)
        })
        .collect();
    let (_, s) = saved_only_all_lanes(&app, rows, 8).await;
    let line = s.line();
    let wait: u64 = line.split("E_long_wait_ms=").nth(1).and_then(|t| t.split(' ').next()).and_then(|t| t.parse().ok()).expect(&line);
    assert!(wait >= 40, "6 long reads of 40 ms each, one at a time, in 6 lanes: someone waited: {line}");
}

/// The group loop reads no sidecar itself any more: only through the build's facts.
#[test]
fn lookalike_route_reads_sidecars_only_through_file_facts() {
    let src = include_str!("lookalike_route.rs");
    for bad in ["details_file(", "sidecar_hold(", "read_side(", "Folder::open"] {
        assert_eq!(src.matches(bad).count(), 0, "lookalike_route.rs calls {bad}");
    }
}
