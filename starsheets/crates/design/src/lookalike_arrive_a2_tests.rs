//! Card 368 S3b-A2: three lead decisions of 17 Dec on the giver rule
//! (`lookalike_arrive::arriving_all`), one table test per decision. Every "never" test first
//! shows the same read seeing the thing when it is allowed (its control).
//!
//! 1. A kept copy whose own date is a camera's never-set clock, in the future or unreadable
//!    counts as having no date: it is filled. A date the person typed is never touched.
//! 2. A date without a zone is in the future only later than now + 14 hours; at the same moment
//!    a date with a zone beats one without.
//! 3. A camera with make and model beats a make alone; a place giver needs both halves.

use crate::lookalike_arrive::*;

const NOW: &str = "2026-12-17T12:00:00";
const OLD: &str = "2013-05-16T10:00:00";
const MID: &str = "2016-08-01T09:30:00";
const LATE: &str = "2019-06-03T18:00:00";
/// Dates that are no date: the three never-set clocks (one with a zone), year 0, text that
/// does not read, far in the future, one second past the 14 hours a missing zone allows, and
/// one second from now with a zone.
const NO_DATE: [&str; 9] = [
    "1970-01-01T00:00:00",
    "1980-01-01T00:00:00",
    "2000-01-01T00:00:00",
    "2000-01-01T00:00:00+01:00",
    "0000-01-01T00:00:00",
    "some day in May",
    "2031-01-01T10:00:00",
    "2026-12-18T02:00:01",
    "2026-12-17T12:00:01+00:00",
];

/// A file of mine that can take details and may go to the Bin, with nothing recorded.
fn file(path: &str) -> File {
    File {
        path: path.to_string(),
        can: Can { own: true, may_edit: true, writable: true },
        may_bin: true,
        entry: Some(path.bytes().fold(7u64, |e, b| e * 131 + u64::from(b))),
        marked: false,
        sorted: false,
        time: 100,
        vals: Vals::default(),
    }
}
fn dated(path: &str, d: &str) -> File {
    let mut f = file(path);
    f.vals.taken = Some(d.to_string());
    f
}
fn camera(path: &str, make: Option<&str>, model: Option<&str>) -> File {
    let mut f = file(path);
    (f.vals.make, f.vals.model) = (make.map(str::to_string), model.map(str::to_string));
    f
}
fn one(f: File) -> ColAll {
    ColAll { files: vec![f], ..ColAll::default() }
}
fn give(field: Field, from: usize) -> Give {
    Give { field, from, file: 0 }
}
fn plan(cols: &[ColAll], bin: &[bool]) -> Plan {
    arriving_all(cols, bin, NOW)
}
fn gets(p: &Plan, t: usize, f: Field) -> Option<usize> {
    p.added[t].iter().find(|g| g.field == f).map(|g| g.from)
}

/// Decision 1: a kept copy's own date that is no date is filled with the earliest usable date
/// (never "replaced"); a real date is not filled.
#[test]
fn a2_a_kept_date_that_is_no_date_is_filled() {
    let others = [one(dated("b.jpg", LATE)), one(dated("c.jpg", OLD))];
    let group = |own: &str| [one(dated("a.jpg", own)), others[0].clone(), others[1].clone()];
    // Control: a real date is a date of its own: nothing is added, the earlier one replaces it.
    for real in [MID, "2026-12-18T01:59:59", "2026-12-17T12:00:00+00:00"] {
        let p = plan(&group(real), &[false, true, true]);
        assert!(p.added[0].is_empty(), "{real}: {p:?}");
        assert_eq!(p.replaced[0], Some(give(Field::Date, 2)), "{real}");
    }
    for junk in NO_DATE {
        let p = plan(&group(junk), &[false, true, true]);
        assert_eq!(p.added[0], vec![give(Field::Date, 2)], "{junk} is filled with the earliest date");
        assert_eq!(p.replaced, vec![None, None, None], "{junk} is filled, not replaced");
        // A kept giver fills it too (a fill needs no file going to the Bin).
        assert_eq!(plan(&group(junk), &[false, false, false]).added[0], vec![give(Field::Date, 2)], "{junk}");
        // Nothing usable to give: it stays as it is.
        let alone = [one(dated("a.jpg", junk)), one(dated("b.jpg", "1970-01-01T00:00:00"))];
        let p = plan(&alone, &[false, true]);
        assert!(p.added[0].is_empty() && p.replaced[0].is_none(), "{junk}: {p:?}");
    }
}

/// Decision 1: the camera follows the date that fills a kept copy's no-date.
#[test]
fn a2_the_camera_follows_the_date_that_fills_a_no_date() {
    let mut giver = camera("c.jpg", Some("Fuji"), Some("X100"));
    giver.vals.taken = Some(OLD.to_string());
    let cols = [one(dated("a.jpg", "1980-01-01T00:00:00")), one(camera("b.jpg", Some("Canon"), Some("G7"))), one(giver)];
    assert_eq!(plan(&cols, &[false, true, true]).added[0], vec![give(Field::Date, 2), give(Field::Camera, 2)]);
}

/// Decision 1 (lead, 17 Dec): a date the person typed is never touched, whatever it looks like:
/// not filled and not replaced.
#[test]
fn a2_a_typed_date_is_never_touched() {
    for junk in NO_DATE {
        let mut cols = [one(dated("a.jpg", junk)), one(dated("b.jpg", OLD))];
        assert_eq!(plan(&cols, &[false, true]).added[0], vec![give(Field::Date, 1)], "control: {junk} not typed is filled");
        cols[0].typed = true;
        let p = plan(&cols, &[false, true]);
        assert!(p.added[0].is_empty(), "{junk} typed: {p:?}");
        assert_eq!(p.replaced, vec![None, None], "{junk} typed");
    }
}

/// Decision 1 and P12: a kept copy's no-date keeps nobody else's date safe: a date that goes to
/// the Bin and reaches no kept copy is lost, also when a kept copy that cannot be written holds
/// a never-set clock. A typed one is the person's own date: it counts.
#[test]
fn a2_a_kept_no_date_keeps_no_other_date_safe() {
    let locked = |own: &str| {
        let mut f = dated("a.jpg", own);
        f.can.writable = false;
        f
    };
    let lost = |cols: &[ColAll]| lost_with_bin(cols, &[false, true], NOW)[1].date;
    assert!(!lost(&[one(locked(LATE)), one(dated("b.jpg", OLD))]), "control: the kept copy has a real date");
    for junk in NO_DATE {
        let mut cols = [one(locked(junk)), one(dated("b.jpg", OLD))];
        assert!(lost(&cols), "{junk}: the only real date goes to the Bin");
        cols[0].typed = true;
        assert!(!lost(&cols), "{junk} typed is his own date");
        // The kept copy can be written: the date arrives, so it is not lost.
        assert!(!lost(&[one(dated("a.jpg", junk)), one(dated("b.jpg", OLD))]), "{junk} is filled");
    }
}

/// Decision 2: a date without a zone may be up to 14 hours ahead of UTC, so it is in the future
/// only later than now + 14 hours; a date with a zone is in the future one second after now.
#[test]
fn a2_a_date_without_a_zone_is_future_only_14_hours_on() {
    for (date, usable) in [
        ("2026-12-17T12:00:00", true),
        ("2026-12-17T20:00:00", true),
        ("2026-12-18T01:59:59", true),
        ("2026-12-18T02:00:00", true),
        ("2026-12-18T02:00:01", false),
        ("2031-01-01T10:00:00", false),
        ("2026-12-17T12:00:00+00:00", true),
        ("2026-12-17T12:00:01+00:00", false),
        ("2026-12-18T02:00:00+14:00", true),
        ("2026-12-18T02:00:01+14:00", false),
        ("2026-12-17T00:00:00-12:00", true),
        ("2026-12-17T00:00:01-12:00", false),
    ] {
        assert_eq!(usable_date(date, NOW), usable, "{date}");
        let cols = [one(file("a.jpg")), one(dated("b.jpg", date))];
        assert_eq!(gets(&plan(&cols, &[false, true]), 0, Field::Date), usable.then_some(1), "{date} as a giver");
    }
}

/// Decision 2: two givers at the same moment: the date with a zone wins, whichever is ranked
/// first; with no zone on either (or on both) the best-ranked gives, as before.
#[test]
fn a2_the_same_moment_a_date_with_a_zone_wins() {
    let bare = "2016-08-01T09:30:00";
    let zoned = "2016-08-01T09:30:00+02:00";
    let fill =
        |b: &str, c: &str| gets(&plan(&[one(file("a.jpg")), one(dated("b.jpg", b)), one(dated("c.jpg", c))], &[false, true, true]), 0, Field::Date);
    assert_eq!(fill(bare, bare), Some(1), "control: no zone on either, the best-ranked");
    assert_eq!(fill(zoned, zoned), Some(1), "control: a zone on both, the best-ranked");
    assert_eq!(fill(zoned, bare), Some(1));
    assert_eq!(fill(bare, zoned), Some(2), "the zone wins over the rank");
    // An earlier date still beats a zone.
    assert_eq!(fill("2016-08-01T09:29:59", zoned), Some(1));
    // The replace picks the same way.
    let swap = [one(dated("a.jpg", LATE)), one(dated("b.jpg", bare)), one(dated("c.jpg", zoned))];
    assert_eq!(plan(&swap, &[false, true, true]).replaced[0], Some(give(Field::Date, 2)));
}

/// Decision 3: a camera with make and model beats a make (or a model) alone, whatever the rank
/// and whichever copy the date came from; with no whole camera anywhere the part still gives.
#[test]
fn a2_a_camera_with_make_and_model_beats_a_part() {
    let whole = || one(camera("c.jpg", Some("Fuji"), Some("X100")));
    // Column 0 is kept, every other column is ticked.
    let cam = |cols: &[ColAll]| {
        let bin: Vec<bool> = (0..cols.len()).map(|i| i != 0).collect();
        gets(&plan(cols, &bin), 0, Field::Camera)
    };
    for (make, model) in [(Some("Canon"), None), (None, Some("G7"))] {
        let part = one(camera("b.jpg", make, model));
        assert_eq!(cam(&[one(file("a.jpg")), part.clone()]), Some(1), "control: a part gives when it is all there is");
        assert_eq!(cam(&[one(file("a.jpg")), part.clone(), whole()]), Some(2), "{make:?} {model:?}: the whole camera wins over the rank");
        // The date comes from the copy with the part: the date from it, the camera from the whole.
        let mut dated_part = part.clone();
        dated_part.files[0].vals.taken = Some(OLD.to_string());
        let p = plan(&[one(file("a.jpg")), dated_part.clone(), whole()], &[false, true, true]);
        assert_eq!(p.added[0], vec![give(Field::Date, 1), give(Field::Camera, 2)], "{make:?} {model:?}");
        // No whole camera: the date's copy gives its part before a better-ranked part.
        let p = plan(&[one(file("a.jpg")), part, one(dated_part.files[0].clone())], &[false, true, true]);
        assert_eq!(p.added[0], vec![give(Field::Date, 2), give(Field::Camera, 2)]);
    }
    // Two whole cameras: the date's copy first (unchanged).
    let mut dated_whole = whole();
    dated_whole.files[0].vals.taken = Some(OLD.to_string());
    let p = plan(&[one(file("a.jpg")), one(camera("b.jpg", Some("Canon"), Some("G7"))), dated_whole], &[false, true, true]);
    assert_eq!(p.added[0], vec![give(Field::Date, 2), give(Field::Camera, 2)]);
}

/// Decision 3: a place giver needs both halves: a latitude or a longitude alone (even with a
/// height, even written more exactly) never gives.
#[test]
fn giver_place_needs_both_halves() {
    let place = |lat: Option<f64>, lon: Option<f64>| {
        let mut f = file("b.jpg");
        (f.vals.lat, f.vals.lon, f.vals.alt) = (lat, lon, Some(120.0));
        f
    };
    let mut full = file("c.jpg");
    (full.vals.lat, full.vals.lon) = (Some(52.1), Some(-2.2));
    let from = |b: File| gets(&plan(&[one(file("a.jpg")), one(b), one(full.clone())], &[false, true, true]), 0, Field::Place);
    assert_eq!(from(place(Some(52.12345), Some(-2.23456))), Some(1), "control: both halves and more exact");
    assert_eq!(from(place(Some(52.12345), None)), Some(2), "a latitude alone");
    assert_eq!(from(place(None, Some(-2.23456))), Some(2), "a longitude alone");
    let only = |b: File| gets(&plan(&[one(file("a.jpg")), one(b)], &[false, true]), 0, Field::Place);
    assert_eq!(only(place(Some(52.12345), None)), None);
    assert_eq!(only(place(None, Some(-2.23456))), None);
}

/// Lead decision of 18 Dec (card 368 S4a, after #1211): half a place is NOT held. The rule
/// never gives half a place (a place giver needs both halves), so holding a copy for it saves
/// nothing: a latitude, a longitude or a height alone is not "lost with its copy".
#[test]
fn lost_with_bin_half_a_place_is_not_held() {
    // The kept copy can't be written, so nothing can arrive on it.
    let mut kept = file("a.jpg");
    kept.can.writable = false;
    let placed = |lat: Option<f64>, lon: Option<f64>, alt: Option<f64>| {
        let mut f = file("b.jpg");
        (f.vals.lat, f.vals.lon, f.vals.alt) = (lat, lon, alt);
        f
    };
    let lost = |b: File| lost_with_bin(&[one(kept.clone()), one(b)], &[false, true], NOW)[1].place;
    assert!(lost(placed(Some(51.5), Some(-0.1), None)), "control: a whole place that reaches no kept copy is lost with its copy");
    assert!(!lost(placed(Some(51.5), None, None)), "a latitude alone");
    assert!(!lost(placed(None, Some(-0.1), None)), "a longitude alone");
    assert!(!lost(placed(None, None, Some(12.0))), "a height alone");
}

/// Lead, 18 Dec 06:05Z: a kept copy with half a place has NO place, so a binned copy's whole
/// place that can't be given to it (the kept copy can't be written) is lost with its copy:
/// never lose the only whole place. Control: a kept copy with a whole place keeps it safe.
#[test]
fn lost_with_bin_a_whole_place_beside_a_kept_half_place_is_lost() {
    let kept = |lon: Option<f64>| {
        let mut f = file("a.jpg");
        f.can.writable = false;
        (f.vals.lat, f.vals.lon) = (Some(51.5), lon);
        f
    };
    let mut whole = file("b.jpg");
    (whole.vals.lat, whole.vals.lon) = (Some(51.5), Some(-0.1));
    let lost = |k: File| lost_with_bin(&[one(k), one(whole.clone())], &[false, true], NOW)[1].place;
    assert!(!lost(kept(Some(-0.1))), "control: the kept copy has a whole place");
    assert!(lost(kept(None)), "the kept copy has only a latitude");
}
