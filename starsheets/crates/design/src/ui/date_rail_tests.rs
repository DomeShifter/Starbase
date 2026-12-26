//! Card 209: the date rail copes with any span of years.

use super::*;

/// Months `years` (newest first, 12 months each), each month as tall in the view as `weight(year)`.
fn run(years: &[i32], weight: impl Fn(i32) -> f32) -> Vec<Seg> {
    let mut l = 0.0;
    let mut out = Vec::new();
    for &y in years {
        for m in (1..=12).rev() {
            let h = weight(y).max(0.1);
            out.push(Seg { year: y, month: Some(m), l0: l, l1: l + h });
            l += h;
        }
    }
    out
}

/// James's library (screenshot 2026-12-03): 2005-2019, busy 2012-2018, sparse 2005-2009.
fn james() -> Vec<Seg> {
    let years: Vec<i32> = (2005..=2019).rev().collect();
    run(&years, |y| match y {
        2012..=2018 => 4000.0,
        2005..=2009 => 30.0,
        _ => 400.0,
    })
}

/// A few hundred years: 12 scattered years with pictures, then every year 1990-2026.
fn centuries() -> Vec<Seg> {
    let mut years: Vec<i32> = (1990..=2026).rev().collect();
    years.extend([1975, 1962, 1951, 1923, 1918, 1890, 1861, 1850, 1801, 1777, 1744, 1726]);
    run(&years, |y| if y >= 1990 { 500.0 } else { 20.0 })
}

fn check_labels(lay: &Layout, what: &str) {
    for w in lay.labels.windows(2) {
        assert!(w[1].y - w[0].y >= LABEL_GAP - 0.01, "{what}: {} and {} only {} px apart", w[0].text, w[1].text, w[1].y - w[0].y);
    }
    for l in &lay.labels {
        assert!(l.y >= LABEL_H / 2.0 && l.y <= lay.h - LABEL_H / 2.0, "{what}: {} outside the rail", l.text);
    }
}

fn check_marks(lay: &Layout, what: &str) {
    let mut marks: Vec<f32> = lay.dots.clone();
    marks.sort_by(f32::total_cmp);
    for w in marks.windows(2) {
        assert!(w[1] - w[0] >= DOT_GAP - 0.01, "{what}: dots {} px apart", w[1] - w[0]);
    }
    for &d in lay.dots.iter().chain(&lay.dashes) {
        for l in &lay.labels {
            assert!((d - l.y).abs() >= LABEL_H / 2.0 + 3.0 - 0.01, "{what}: a mark inside label {}", l.text);
        }
    }
}

fn check_landing(segs: &[Seg], lay: &Layout, what: &str) {
    for y in 0..lay.h as i32 {
        let (k, l) = lay.to_layout(segs, y as f32).unwrap();
        let s = &segs[k];
        assert!(s.l0 <= l && (l < s.l1 || s.l1 <= s.l0), "{what}: y {y} names {} but lands at {l}", s.name());
        assert_eq!(seg_at(segs, l), Some(k), "{what}: y {y}: the bubble's month is not where the view lands");
    }
}

fn dated_years(segs: &[Seg]) -> Vec<i32> {
    let mut ys: Vec<i32> = segs.iter().filter(|s| s.month.is_some()).map(|s| s.year).collect();
    ys.dedup();
    ys
}

type Pattern = (&'static str, Box<dyn Fn(i32) -> f32>);

#[test]
fn labels_never_overlap_and_the_ends_stay() {
    for h in [120.0, 300.0, 500.0, 700.0, 1000.0, 1400.0] {
        for n in [1, 2, 5, 15, 40, 60] {
            let years: Vec<i32> = (0..n).map(|i| 2026 - i).collect();
            let patterns: [Pattern; 3] = [
                ("even", Box::new(|_| 100.0)),
                ("one huge", Box::new(|y| if y == 2020 { 50_000.0 } else { 50.0 })),
                ("James-like", Box::new(|y| if (2012..=2018).contains(&y) { 4000.0 } else { 30.0 })),
            ];
            for (name, w) in &patterns {
                let segs = run(&years, w);
                let lay = layout(&segs, h);
                let what = format!("{h} px, {n} years, {name}");
                check_labels(&lay, &what);
                check_marks(&lay, &what);
                // Every year keeps its guaranteed slice.
                let span = h - 2.0 * PAD;
                let floor = YEAR_FLOOR.min(0.5 * span / n as f32);
                for y in &years {
                    let ks: Vec<usize> = (0..segs.len()).filter(|&k| segs[k].year == *y).collect();
                    let got = lay.seg_y[*ks.last().unwrap()].1 - lay.seg_y[ks[0]].0;
                    assert!(got >= floor - 0.01, "{what}: {y} has {got} px < {floor}");
                }
                // The newest and the oldest are named when there is room for both.
                let first = years[0].to_string();
                assert_eq!(lay.labels.first().map(|l| l.text.as_str()), Some(first.as_str()), "{what}: newest");
                let last = lay.seg_y[segs.len() - 12].0;
                if n > 1 && last - lay.seg_y[0].0 >= LABEL_GAP + 1.0 {
                    let oldest = years[years.len() - 1].to_string();
                    assert!(lay.labels.iter().any(|l| l.text == oldest), "{what}: oldest missing");
                }
            }
        }
    }
}

#[test]
fn james_library_is_spaced_out() {
    let segs = james();
    for h in [500.0, 700.0, 1000.0] {
        let lay = layout(&segs, h);
        let names: Vec<&str> = lay.labels.iter().map(|l| l.text.as_str()).collect();
        check_labels(&lay, &format!("James {h}"));
        check_marks(&lay, &format!("James {h}"));
        for want in ["2019", "2005", "2010", "2015"] {
            assert!(names.contains(&want), "{h} px: {want} missing from {names:?}");
        }
        // No empty years here, so no breaks; every year gets a number or a dash.
        assert!(lay.breaks.is_empty());
        assert_eq!(lay.labels.len() + lay.dashes.len(), 15, "{h} px: {names:?}, dashes {:?}", lay.dashes);
        check_landing(&segs, &lay, &format!("James {h}"));
    }
}

#[test]
fn one_mapping_for_marker_bubble_and_jump() {
    let segs = james();
    let lay = layout(&segs, 700.0);
    let total = segs.last().unwrap().l1;
    assert_eq!(lay.to_rail(&segs, 0.0), PAD, "the top of the view is the top of the rail");
    let mut last = 0.0;
    for i in 0..1000 {
        let l = total * i as f32 / 1000.0;
        let y = lay.to_rail(&segs, l);
        assert!(y >= last, "to_rail goes down the rail");
        last = y;
        let (_, l2) = lay.to_layout(&segs, y).unwrap();
        assert!((lay.to_rail(&segs, l2) - y).abs() <= 0.5, "round trip at {l}");
    }
}

#[test]
fn empty_years_fold_into_one_break() {
    let segs = run(&[2016, 2006, 2005], |_| 100.0);
    let lay = layout(&segs, 500.0);
    assert_eq!(lay.breaks.len(), 1);
    let b = &lay.breaks[0];
    assert_eq!((b.from, b.to, b.before), (2007, 2015, 12));
    assert_eq!(b.name(), "No pictures 2007-2015");
    assert_eq!(lay.at(b.y), Some(Spot::Break(0)));
    // A press on the break lands on a neighbour, never between.
    let (k, _) = lay.to_layout(&segs, b.y + 1.0).unwrap();
    assert_eq!(segs[k].year, 2006);
    let (k, _) = lay.to_layout(&segs, b.y - 1.0).unwrap();
    assert_eq!(segs[k].year, 2016);
    check_landing(&segs, &lay, "break");
    // One empty year reads as one year.
    let lay = layout(&run(&[2012, 2010], |_| 1.0), 300.0);
    assert_eq!(lay.breaks[0].name(), "No pictures 2011");
}

#[test]
fn one_year_writes_month_names() {
    let segs = run(&[2024], |_| 100.0);
    let lay = layout(&segs, 600.0);
    check_labels(&lay, "one year");
    assert_eq!(lay.labels[0].text, "2024");
    let months: Vec<&str> = lay.labels.iter().filter(|l| !l.year).map(|l| l.text.as_str()).collect();
    assert!(months.len() >= 6, "{months:?}");
    assert!(months.contains(&"Jan"), "the last month is named: {months:?}");
    assert!(lay.dots.is_empty() || lay.dots.len() < 12);
}

#[test]
fn hundreds_of_years_fit_without_scrolling() {
    let segs = centuries();
    let dated = dated_years(&segs);
    for h in [500.0, 1400.0] {
        let lay = layout(&segs, h);
        let what = format!("centuries {h}");
        check_labels(&lay, &what);
        check_marks(&lay, &what);
        assert!(lay.seg_y.last().unwrap().1 <= h - PAD + 0.01, "{what}: the whole run fits");
        // 12 scattered years with gaps between all of them, and 1975 to 1990.
        assert_eq!(lay.breaks.len(), 12, "{what}");
        let names: Vec<&str> = lay.labels.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(names.first(), Some(&"2026"), "{what}");
        assert_eq!(names.last(), Some(&"1726"), "{what}");
        assert!(names.contains(&"2000"), "{what}: round years win: {names:?}");
        // Every month of every year can be reached: it has height, and a fine drag (1/5 speed)
        // gives several steps inside it.
        for (k, &(a, b)) in lay.seg_y.iter().enumerate() {
            assert!((b - a) * 5.0 >= 1.0, "{what}: {} is {} px", segs[k].name(), b - a);
            let (got, _) = lay.to_layout(&segs, (a + b) / 2.0).unwrap();
            assert_eq!(got, k, "{what}");
        }
        assert_eq!(dated.len(), 37 + 12);
        check_landing(&segs, &lay, &what);
    }
}

#[test]
fn a_short_rail_keeps_only_the_ends_and_a_tiny_one_none() {
    let segs = james();
    assert!(layout(&segs, 70.0).labels.is_empty(), "under 60 px of span: marker and bubble only");
    let lay = layout(&segs, 130.0);
    assert_eq!(lay.labels.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["2019", "2005"]);
}

#[test]
fn no_date_comes_last_with_a_dash() {
    let mut segs = run(&[2020, 2019], |_| 10.0);
    let l = segs.last().unwrap().l1;
    segs.push(Seg { year: 0, month: None, l0: l, l1: l + 50.0 });
    let lay = layout(&segs, 400.0);
    check_labels(&lay, "no date");
    assert!(lay.breaks.is_empty(), "no break before No date");
    assert!(!lay.labels.iter().any(|l| l.text == "0"));
    assert_eq!(segs.last().unwrap().name(), "No date");
    let (k, _) = lay.to_layout(&segs, 389.0).unwrap();
    assert_eq!(k, segs.len() - 1);
}

#[test]
fn oldest_first_works_the_same() {
    let mut years: Vec<i32> = (2005..=2019).collect();
    years.retain(|y| *y != 2010);
    let segs = run(&years, |y| if y > 2011 { 3000.0 } else { 20.0 });
    let lay = layout(&segs, 600.0);
    check_labels(&lay, "oldest first");
    assert_eq!(lay.labels.first().unwrap().text, "2005");
    assert_eq!(lay.breaks[0].name(), "No pictures 2010");
    check_landing(&segs, &lay, "oldest first");
}
