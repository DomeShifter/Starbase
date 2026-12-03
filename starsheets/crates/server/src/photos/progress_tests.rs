use super::*;

fn steady(rate: &mut Rate, from: f64, n: u32, every: f64) -> f64 {
    let mut t = from;
    for _ in 0..n {
        t += every;
        rate.record(t);
    }
    t
}

#[test]
fn rounding_bands() {
    assert_eq!(round_eta(2.0), "less than 5 min");
    assert_eq!(round_eta(42.0), "40 min");
    assert_eq!(round_eta(58.0), "1 h");
    assert_eq!(round_eta(150.0), "2 h 30 min");
    assert_eq!(round_eta(180.0), "3 h");
    assert_eq!(round_eta(14.0 * 60.0 + 20.0), "14 h");
    assert_eq!(round_eta(3.0 * 24.0 * 60.0), "3 days");
}

#[test]
fn no_estimate_early_idle_or_too_far() {
    let mut r = Rate::default();
    let t = steady(&mut r, 0.0, 40, 2.0);
    assert!(r.per_minute(t).is_none(), "under 50 pictures");
    let t = steady(&mut r, t, 200, 2.0);
    let p = r.per_minute(t).expect("steady");
    assert!((p - 30.0).abs() < 0.5, "{p}");
    assert!(r.per_minute(t + 90.0).is_none(), "nothing finished lately: paused");
    assert!(minutes_left(10_000_000, p).is_none(), "over 30 days");
}

#[test]
fn a_pause_does_not_count_as_working_time() {
    let mut r = Rate::default();
    let t = steady(&mut r, 0.0, 120, 2.0);
    let t = steady(&mut r, t + 900.0, 120, 2.0);
    let p = r.per_minute(t).unwrap();
    assert!((p - 30.0).abs() < 1.0, "pause counted: {p}");
}

#[test]
fn five_hundred_added_just_lengthen_the_left_count() {
    let mut r = Rate::default();
    let t = steady(&mut r, 0.0, 300, 1.0);
    let p = r.per_minute(t).unwrap();
    assert!((minutes_left(1500, p).unwrap() - minutes_left(1000, p).unwrap() * 1.5).abs() < 0.01);
}

fn counts() -> Counts {
    Counts { faces_on: true, faces_done: 10, faces_all: 30, faces_old: 0, tags_on: true, tags_done: 0, model_missing: false, paused: false }
}

#[test]
fn phases_in_order() {
    let a = answer(&counts(), Some(60.0), None);
    assert_eq!((a["phase"].as_str(), a["left"].as_u64(), a["eta"].as_str()), (Some("faces"), Some(20), Some("less than 5 min")));
    let c = Counts { faces_done: 30, faces_old: 4, ..counts() };
    let a = answer(&c, None, None);
    assert_eq!((a["phase"].as_str(), a["left"].as_u64(), a["done"].as_u64(), a["eta"].as_str()), (Some("recheck"), Some(4), Some(26), None));
    let c = Counts { faces_done: 30, tags_done: 12, ..counts() };
    assert_eq!(answer(&c, None, Some(1.0))["phase"], "tags");
    assert_eq!(answer(&Counts { model_missing: true, ..c }, None, Some(1.0))["phase"], "model");
    let c = Counts { faces_done: 30, tags_done: 30, ..counts() };
    assert!(answer(&c, None, None)["phase"].is_null());
    assert!(answer(&Counts { paused: true, ..counts() }, Some(60.0), None)["eta"].is_null());
}
