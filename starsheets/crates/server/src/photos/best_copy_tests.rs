//! Card 319 spec §5: the best-copy ranking on fixtures built from the research's recorded
//! values (real files can't go in the public repo).

use super::best_copy::*;

const KB: u64 = 1024;

/// Card 368 S13b: a date taken that wins check 10 against an undated copy (the save time,
/// which these tests once moved, decides nothing now).
const TAKEN: &str = "2012-03-04T10:00:00";

fn v(key: &str) -> Version {
    Version {
        key: key.into(),
        mine: true,
        owner: None,
        pixels: (6000, 4000),
        scan: Some(format!("scan-{key}")),
        quality: Fact::Rec(95),
        original: Fact::Rec(Original { yes: true, why: Vec::new(), software: None }),
        people: Fact::None,
        place: Fact::None,
        notes: Fact::Rec(true),
        folder: FolderKind::Sorted,
        folders: 1,
        size: 5_000 * KB,
        edit: false,
        tie: String::new(),
        taken: super::best_copy::Fact::None,
    }
}

fn same_scan(a: &mut Version, b: &mut Version) {
    a.scan = Some("shared".into());
    b.scan = Some("shared".into());
}

fn people(names: &[&str]) -> Fact<People> {
    Fact::Rec(People { names: names.iter().map(|s| s.to_string()).collect(), rating: None })
}

fn lightroom() -> Fact<Original> {
    Fact::Rec(Original { yes: false, why: vec!["software"], software: Some("Adobe Lightroom".into()) })
}

fn decided(r: &Ranking, i: usize) -> Option<Check> {
    r.per[i].lost.as_ref().and_then(|l| l.check)
}

fn cell(r: &Ranking, i: usize, c: Check) -> &Cell {
    r.per[i].cells.iter().find(|x| x.check == c).expect("every check has a cell")
}

#[test]
fn same_picture_people_tags_beat_a_bigger_file() {
    // Pair 0 (DSCF7278): A 5.11 MB q97 with notes, no XMP; B +5 KB with people tags.
    let (mut a, mut b) = (v("a"), v("b"));
    same_scan(&mut a, &mut b);
    (a.size, a.quality) = (5_110 * KB, Fact::Rec(97));
    (b.size, b.people) = (5_115 * KB, people(&["Ada"]));
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::People)));
    assert_eq!(Check::People.lost_key(), "lost.no_people_tags");
    assert_eq!(cell(&r, 0, Check::Size).outcome, "na", "file size does not count: same picture");
    assert_eq!(cell(&r, 0, Check::People).recorded, "none");
    assert_eq!(reason_line(&r), "Same picture · has people tags");
    assert_eq!((r.won.clone(), r.only.clone()), (vec![Check::People], vec![Check::People]));
}

#[test]
fn people_tags_before_camera_notes() {
    // Pair 10 (Sony): people tags on one, camera notes on the other.
    let (mut a, mut b) = (v("a"), v("b"));
    same_scan(&mut a, &mut b);
    (a.people, a.notes) = (people(&["Ben"]), Fact::Rec(false));
    b.notes = Fact::Rec(true);
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 1)), (0, Some(Check::People)));
}

#[test]
fn resaves_are_decided_by_quality_from_a_gap_of_two() {
    for (qa, qb) in [(83u8, 79u8), (90, 88)] {
        let (mut a, mut b) = (v("a"), v("b"));
        (a.quality, b.quality) = (Fact::Rec(qa), Fact::Rec(qb));
        let r = rank(&[b, a], None);
        assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Quality)), "q{qa} vs q{qb}");
    }
    // Pair 12: camera q96 vs Lightroom q93.
    let (mut a, mut b) = (v("a"), v("b"));
    (a.quality, b.quality, b.original) = (Fact::Rec(96), Fact::Rec(93), lightroom());
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 1)), (0, Some(Check::Quality)));
    assert_eq!(reason_line(&r), "Higher quality save");
}

#[test]
fn a_gap_of_one_falls_to_the_camera_original() {
    // Design C: Lightroom q95 vs camera q96.
    let (mut a, mut b) = (v("a"), v("b"));
    (a.quality, a.original, b.quality) = (Fact::Rec(95), lightroom(), Fact::Rec(96));
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Original)));
    assert_eq!(cell(&r, 0, Check::Quality).outcome, "same");
}

#[test]
fn an_18_kb_gap_on_5_mb_does_not_decide() {
    let (mut a, mut b) = (v("a"), v("b"));
    (a.size, b.size) = (5_120 * KB, 5_102 * KB);
    b.taken = Fact::Rec(TAKEN.into());
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Oldest)), "the 0.35% gap is not a real difference");
    assert_eq!(cell(&r, 0, Check::Size).outcome, "same");
    assert_eq!(cell(&r, 0, Check::Size).value["gap_pct_x10"], 3, "0.35%");
    // 1.75% doesn't decide; 2.1% does.
    let (mut a, mut b) = (v("a"), v("b"));
    (a.size, b.size, b.taken) = (5_800 * KB, 5_700 * KB, Fact::Rec(TAKEN.into()));
    assert_eq!(compare(&a, &b).check, Some(Check::Oldest));
    a.size = 5_820 * KB;
    assert_eq!((compare(&a, &b).winner, compare(&a, &b).check), (Win::A, Some(Check::Size)));
    // Same picture data: a 5 KB gap never reaches the size check.
    same_scan(&mut a, &mut b);
    (a.size, b.taken) = (5_705 * KB, a.taken.clone());
    assert_eq!(compare(&a, &b), Pair { winner: Win::Tie, check: None, branch: Branch::Same });
}

#[test]
fn not_recorded_and_unread_marks() {
    let (mut a, mut b) = (v("a"), v("b"));
    same_scan(&mut a, &mut b);
    a.people = people(&["Cy"]);
    let r = rank(&[a.clone(), b.clone()], None);
    assert_eq!(decided(&r, 1), Some(Check::People));
    assert_eq!((cell(&r, 1, Check::People).recorded, cell(&r, 1, Check::Place).recorded), ("none", "none"));
    assert_eq!(cell(&r, 1, Check::Place).outcome, "same");
    assert!(!r.reading);
    // Unread people on one side: the check is skipped, the group is "reading".
    b.people = Fact::Unread;
    b.taken = Fact::Rec(TAKEN.into());
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Oldest)));
    assert!(r.reading);
    assert_eq!(cell(&r, 1, Check::People).recorded, "unread");
}

#[test]
fn an_edit_with_two_more_quality_points_ranks_first() {
    // Pair 34: -edited q93 vs original q91. Ranked at check 3 (the owner keeps both: S1 step 5
    // puts the edit in Stay, "Your edit, kept").
    let (mut a, mut b) = (v("a/IMG_1.jpg"), v("a/IMG_1-edited.jpg"));
    (a.quality, b.quality) = (Fact::Rec(91), Fact::Rec(93));
    b.original = Fact::Rec(Original { yes: false, why: vec!["edited_name", "no_notes"], software: None });
    b.edit = is_edit(&b.key, None);
    let r = rank(&[a, b], None);
    assert_eq!(r.best, 1);
    // Card 319 review: the camera original is not a plain loser; rank marks the edit pair (Q1).
    assert_eq!(r.per[0].lost, None, "pair 34: the original must not be a plain loser");
    assert_eq!(r.per[0].edit_pair, Some(EditPair { mine_is_edit: false, check: Some(Check::Quality) }));
    assert_eq!(r.per[1].edit_pair, None);
    assert_eq!(cell(&r, 1, Check::Original).value["why"], serde_json::json!(["edited_name", "no_notes"]));
}

#[test]
fn an_editor_tag_makes_an_edit_and_no_versions_rank_to_nothing() {
    assert!(is_edit("a/IMG_1.jpg", Some("Adobe Lightroom")) && !is_edit("a/IMG_1.jpg", None));
    let r = rank(&[], None);
    assert!(r.order.is_empty() && r.per.is_empty());
}

#[test]
fn my_copy_beats_a_bigger_one_i_do_not_own() {
    let (a, mut b) = (v("a"), v("b"));
    (b.mine, b.owner, b.pixels) = (false, Some("ben".into()), (8000, 6000));
    let r = rank(&[b, a], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Yours)));
    assert_eq!(r.per[0].lost.as_ref().unwrap().mine["owner"], "ben");
}

#[test]
fn any_input_order_gives_the_same_answer() {
    let mut vs = vec![v("d"), v("b"), v("c"), v("a")];
    vs[0].pixels = (7000, 5000);
    vs[1].quality = Fact::Rec(80);
    vs[2].place = Fact::Rec((51.0, -2.0));
    let base = rank(&vs, None);
    let keys = |r: &Ranking, vs: &[Version]| r.order.iter().map(|&i| vs[i].key.clone()).collect::<Vec<_>>();
    let want = keys(&base, &vs);
    assert_eq!(want[0], "d");
    let mut idx = [0usize, 1, 2, 3];
    // All 24 orders (Heap's algorithm).
    let mut c = [0usize; 4];
    let mut i = 0;
    let mut seen = 1;
    while i < 4 {
        if c[i] < i {
            if i % 2 == 0 {
                idx.swap(0, i)
            } else {
                idx.swap(c[i], i)
            }
            let p: Vec<Version> = idx.iter().map(|&k| vs[k].clone()).collect();
            assert_eq!(keys(&rank(&p, None), &p), want);
            seen += 1;
            c[i] += 1;
            i = 0;
        } else {
            c[i] = 0;
            i += 1;
        }
    }
    assert_eq!(seen, 24);
    // All equal: the lowest path wins, the others "no real difference".
    let mut eq = vec![v("z"), v("m"), v("b")];
    for e in &mut eq {
        e.scan = Some("x".into());
    }
    let r = rank(&eq, None);
    assert_eq!(eq[r.best].key, "b");
    assert_eq!(decided(&r, 0), None);
    assert!(r.per[0].lost.is_some());
    assert_eq!(reason_line(&r), "No real difference: kept the first one found");
}

#[test]
fn checks_in_a_circle_never_panic_and_the_winner_over_best_stays_a_close_call() {
    // v1 people, no place; v2 place (same picture as v1); v3 a re-save with a place, newer than v2.
    let (mut v1, mut v2, mut v3) = (v("v1"), v("v2"), v("v3"));
    same_scan(&mut v1, &mut v2);
    v1.people = people(&["Dee"]);
    v2.place = Fact::Rec((1.0, 2.0));
    v3.place = Fact::Rec((1.0, 2.0));
    // Card 368 S13b: "newer" is now the date taken (the save time decides nothing).
    (v1.taken, v2.taken) = (Fact::Rec(TAKEN.into()), Fact::Rec(TAKEN.into()));
    assert_eq!(compare(&v1, &v2).winner, Win::A);
    assert_eq!(compare(&v2, &v3).winner, Win::A);
    assert_eq!(compare(&v3, &v1).winner, Win::A);
    let all = [v1.clone(), v2.clone(), v3.clone()];
    let r = rank(&all, None);
    let best = all[r.best].key.clone();
    assert_eq!(r.per.iter().filter(|p| p.close_call.is_some()).count(), 1, "one copy beats the best pairwise");
    for p in [[v3.clone(), v1.clone(), v2.clone()], [v2.clone(), v3.clone(), v1.clone()]] {
        let q = rank(&p, None);
        assert_eq!(p[q.best].key, best);
    }
}

#[test]
fn folder_kinds_and_dates() {
    assert_eq!(folder_kind("Photos/2019/a.jpg"), FolderKind::Sorted);
    assert_eq!(folder_kind("Photos/Unsorted stuff/a.jpg"), FolderKind::Unsorted);
    assert_eq!(folder_kind("Downloads/a.jpg"), FolderKind::Downloads);
    assert_eq!(folder_kind("x/For Facebook/a.jpg"), FolderKind::Export);
    assert_eq!(folder_kind("Phone/Camera Inbox/a.jpg"), FolderKind::Inbox);
    assert_eq!(iso(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso(1_575_291_605), "2019-12-02T13:00:05Z");
}

// Card 319 S1b: the owner's answers (10 Dec) through the one decision.
fn guards(n: usize) -> Vec<Guard> {
    vec![Guard::default(); n]
}

#[test]
fn edit_against_original_keeps_both() {
    // Q1: the -edited copy saved at higher quality vs the camera original: neither is ticked.
    let (mut a, mut b) = (v("a/IMG_1.jpg"), v("a/IMG_1-edited.jpg"));
    a.quality = Fact::Rec(91);
    b.quality = Fact::Rec(93);
    b.edit = true;
    let vs = [a, b];
    let r = rank(&vs, None);
    let d = decide(&r, &vs, &guards(2));
    let other = 1 - r.best;
    assert_eq!(d[other], (Bucket::Stay, Some("edit")), "{r:?}");
    assert_eq!(why_key(&r, other, false), "edit");
}

#[test]
fn close_call_stays_and_is_never_ticked() {
    // Q2: the kept copy (centre) is beaten pairwise: the better one stays.
    let (a, mut b) = (v("a"), v("b"));
    b.pixels = (8000, 6000);
    let vs = [a, b];
    let r = rank(&vs, Some(0));
    assert_eq!(r.per[1].close_call, Some(Check::Pixels));
    assert_eq!(decide(&r, &vs, &guards(2))[1], (Bucket::Stay, Some("close_call")));
}

#[test]
fn rating_inside_the_file_does_not_protect() {
    // Q3: only Starbase ratings (the route's guard) protect; an xmp:Rating is information only.
    let (mut a, mut b) = (v("a"), v("b"));
    a.pixels = (8000, 6000);
    b.people = Fact::Rec(People { names: Vec::new(), rating: Some(5) });
    let vs = [a, b];
    let r = rank(&vs, None);
    assert_eq!(r.best, 0);
    assert_eq!(decide(&r, &vs, &guards(2))[1], (Bucket::Bin, None));
    let g = vec![Guard::default(), Guard { stay: Some("rated"), ..Guard::default() }];
    assert_eq!(decide(&r, &vs, &g)[1], (Bucket::Stay, Some("rated")), "a Starbase rating protects");
}

#[test]
fn still_reading_and_moments_are_never_ticked() {
    let (mut a, mut b) = (v("a"), v("b"));
    a.pixels = (8000, 6000);
    b.notes = Fact::Unread;
    let vs = [a, b];
    let r = rank(&vs, None);
    assert!(r.reading);
    assert_eq!(decide(&r, &vs, &guards(2))[1], (Bucket::Stay, Some("reading")));
    let mut vs = vs;
    vs[1].notes = Fact::Rec(true);
    let r = rank(&vs, None);
    let g = vec![Guard::default(), Guard { moment: true, ..Guard::default() }];
    assert_eq!(decide(&r, &vs, &g)[1], (Bucket::Keep, Some("moment_default")));
    assert_eq!(decide(&r, &vs, &guards(2))[1], (Bucket::Bin, None));
}

#[test]
fn camera_details_are_the_maker_note() {
    // Q4: "camera details" = the MakerNote; a copy without it is not the camera original.
    let m = ShotMarks { notes: Some(false), version: Some(2), ..ShotMarks::default() };
    assert_eq!(original_of(&m, false), Fact::Rec(Original { yes: false, why: vec!["no_notes"], software: None }));
    let m = ShotMarks { notes: Some(true), version: Some(2), ..ShotMarks::default() };
    assert!(matches!(original_of(&m, false), Fact::Rec(Original { yes: true, .. })));
    assert_eq!(original_of(&ShotMarks::default(), false), Fact::None, "no EXIF: not recorded");
}

#[test]
fn old_capped_reads_count_as_unread() {
    let old = ShotMarks { version: Some(1), notes: None, ..ShotMarks::default() };
    assert!(marks_unread(None, 10), "no row");
    assert!(marks_unread(Some(&old), 5 << 20), "a big file read capped before 319 S1b is read again");
    assert!(!marks_unread(Some(&old), 1000), "a small file was read whole");
    let now = ShotMarks { version: Some(super::copy_marks::MARKS_VERSION), ..ShotMarks::default() };
    assert!(!marks_unread(Some(&now), 5 << 20));
}

/// James, 10 Dec: only "saved" (and no crop-sized cut) may be ticked; any other label stays.
#[test]
fn only_saved_again_is_tickable() {
    assert!(tickable("saved", 0) && tickable("saved", 1));
    for (r, c) in [
        ("saved", 2),
        ("saved", 4),
        ("saved", 5),
        ("cropped", 30),
        ("cropped bw", 8),
        ("cropped colours", 8),
        ("colours", 0),
        ("turned", 0),
        ("smaller", 0),
        ("", 0),
        ("moment", 0),
    ] {
        assert!(!tickable(r, c), "{r} {c}");
    }
}

/// Card 368 S3a (James 17 Dec): two re-saves of one size; A records a place, B is 4% bigger and
/// their save quality can't be read (not recorded, or not read yet). The bigger file is the
/// better-looking copy, so B is the best: file size is asked before the place.
#[test]
fn a_bigger_file_beats_a_place_when_quality_cannot_be_read() {
    for quality in [Fact::None, Fact::Unread] {
        let (mut a, mut b) = (v("a"), v("b"));
        (a.place, a.size, a.quality) = (Fact::Rec((51.5, -0.1)), 5_000 * KB, quality.clone());
        (b.size, b.quality) = (5_200 * KB, quality.clone());
        assert_eq!(compare(&a, &b), Pair { winner: Win::B, check: Some(Check::Size), branch: Branch::Resave }, "{quality:?}");
        let r = rank(&[a, b], None);
        assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Size)), "{quality:?}");
        assert_eq!(cell(&r, 0, Check::Size).outcome, "lost");
        assert_eq!(cell(&r, 0, Check::Place).outcome, "better", "the place A has is still shown as better");
        assert_eq!(reason_line(&r), "Less compressed");
    }
    // A gap under 2% is no difference: the place decides as before.
    let (mut a, mut b) = (v("a"), v("b"));
    (a.place, a.quality, b.quality, b.size) = (Fact::Rec((51.5, -0.1)), Fact::None, Fact::None, 5_050 * KB);
    let r = rank(&[a, b], None);
    assert_eq!((r.best, decided(&r, 1)), (0, Some(Check::Place)));
}

/// Card 368 S3a (James Q2, "After camera original"): the camera original stays ahead of file
/// size. A is the camera original; B was saved by an editor and is 10% bigger.
#[test]
fn camera_original_still_beats_a_bigger_file() {
    let (mut a, mut b) = (v("a"), v("b"));
    (b.original, b.size) = (lightroom(), 5_500 * KB);
    assert_eq!(compare(&a, &b), Pair { winner: Win::A, check: Some(Check::Original), branch: Branch::Resave });
    // Also with a place on the bigger one, and whichever comes first.
    b.place = Fact::Rec((51.5, -0.1));
    b.taken = Fact::Rec(TAKEN.into());
    let r = rank(&[b, a], None);
    assert_eq!((r.best, decided(&r, 0)), (1, Some(Check::Original)));
    assert_eq!(cell(&r, 0, Check::Size).outcome, "better", "the bigger file is still shown as better");
}

/// Card 368 S3a (M5): only the ORDER of the lists changed (camera original 4th, file size 5th);
/// every check keeps its id, and same-picture pairs still never ask quality or file size.
#[test]
fn the_lists_are_in_the_new_order_and_every_check_keeps_its_id() {
    let ids = |l: &[Check]| l.iter().map(|c| c.id()).collect::<Vec<u8>>();
    assert_eq!(ids(&ALL), vec![1, 2, 3, 4, 9, 5, 6, 7, 8, 10]);
    assert_eq!(ids(&RESAVE), vec![1, 2, 3, 4, 9, 6, 7, 8, 10]);
    assert_eq!(ids(&SAME), vec![1, 2, 5, 6, 7, 8, 10]);
    assert_eq!((Check::Size.id(), Check::Size.lost_key(), Check::Original.id()), (9, "lost.smaller_file", 4));
}

/// Data review of #1185: the copies that lost come closest first, and "closest" is the check
/// asked LAST (file size is asked 5th, the place 7th), not the highest check id. The route turns
/// this order into each version's best copy. The checks the best copy won are listed the same way.
#[test]
fn losers_and_won_checks_follow_the_order_the_checks_are_asked_in() {
    let (mut a, mut b, c) = (v("a"), v("b"), v("c"));
    a.place = Fact::Rec((51.5, -0.1));
    b.size = 4_600 * KB;
    let r = rank(&[a, b, c], None);
    assert_eq!((r.best, decided(&r, 1), decided(&r, 2)), (0, Some(Check::Size), Some(Check::Place)), "setup");
    assert_eq!(r.order, [0, 2, 1], "c lost at a later question than b, so it comes first");
    assert_eq!(r.won, [Check::Size, Check::Place]);
}

/// Card 368 S3a (M4): the order needs no new comparing of the library, so the look-alike
/// check version is not raised (raising it re-compares every pair of every library).
#[test]
fn check_version_is_still_4() {
    assert_eq!(super::lookalike::CHECK_VERSION, 4);
}
