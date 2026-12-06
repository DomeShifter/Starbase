//! Tone curve through the public API: an untouched curve changes nothing, a lifted mid point
//! brightens the mid tones but keeps black and white, a Red-only curve leaves green and blue, the
//! stored JSON round-trips, and the small preview agrees with the full-size Save copy.

use image::{Rgba, RgbaImage, imageops};
use starbase_photo_edit::{Channel, Edits, ToneCurve, curve_eval, render};

/// Left to right: black, dark grey, mid grey, light grey, white bars, then a colour bar.
fn bars(w: u32, h: u32) -> RgbaImage {
    let v = [0u8, 64, 128, 192, 255];
    RgbaImage::from_fn(w, h, |x, _| match (x * 6 / w) as usize {
        i @ 0..=4 => Rgba([v[i], v[i], v[i], 255]),
        _ => Rgba([200, 120, 60, 255]),
    })
}

fn lifted(c: Channel) -> Edits {
    let mut e = Edits::default();
    e.curve.set(c, vec![[0, 0], [128, 170], [255, 255]]);
    e
}

fn px(img: &RgbaImage, bar: u32) -> [u8; 3] {
    let p = img.get_pixel(img.width() * (2 * bar + 1) / 12, img.height() / 2);
    [p[0], p[1], p[2]]
}

#[test]
fn identity_curve_changes_nothing() {
    let img = bars(120, 20);
    let mut e = Edits::default();
    e.curve.set(Channel::All, vec![[0, 0], [255, 255]]);
    assert!(e.curve.is_identity() && e.is_identity());
    assert_eq!(render(&img, &e), render(&img, &Edits::default()));
    for i in 0..=255u8 {
        assert!((curve_eval(&[[0, 0], [255, 255]], i as f32 / 255.0) * 255.0 - i as f32).abs() < 0.01);
    }
}

#[test]
fn lifted_mid_brightens_mids_and_keeps_black_and_white() {
    let img = bars(120, 20);
    let out = render(&img, &lifted(Channel::All));
    assert_eq!(px(&out, 0), [0, 0, 0], "black stays black");
    assert_eq!(px(&out, 4), [255, 255, 255], "white stays white");
    for bar in 1..=3 {
        let (a, b) = (px(&img, bar)[0], px(&out, bar)[0]);
        assert!(b >= a + 15, "bar {bar}: {a} -> {b} should brighten");
    }
    assert!((px(&out, 2)[0] as i32 - 170).abs() <= 1, "the point itself: {:?}", px(&out, 2));
}

#[test]
fn curve_never_overshoots_between_points() {
    let pts = [[0, 0], [100, 200], [120, 210], [255, 255]];
    let mut last = 0.0;
    for i in 0..=1000 {
        let v = curve_eval(&pts, i as f32 / 1000.0);
        assert!((0.0..=1.0).contains(&v) && v + 1e-6 >= last, "monotone and inside at {i}");
        last = v;
    }
}

#[test]
fn red_curve_leaves_green_and_blue() {
    let img = bars(120, 20);
    let out = render(&img, &lifted(Channel::Red));
    for bar in 0..6 {
        let (a, b) = (px(&img, bar), px(&out, bar));
        assert_eq!((a[1], a[2]), (b[1], b[2]), "bar {bar}: green/blue unchanged");
    }
    assert!(px(&out, 2)[0] > px(&img, 2)[0] + 30, "red mid lifted");
}

#[test]
fn sidecar_json_round_trip_and_bad_curves_refused() {
    let mut e = lifted(Channel::All);
    e.curve.set(Channel::Blue, vec![[0, 20], [255, 230]]);
    let json = serde_json::to_string(&e).unwrap();
    assert!(json.contains(r#""curve":{"all":[[0,0],[128,170],[255,255]],"blue":[[0,20],[255,230]]}"#), "{json}");
    let back: Edits = serde_json::from_str(&json).unwrap();
    assert_eq!(back, e);
    assert!(!serde_json::to_string(&Edits::default()).unwrap().contains("curve"));
    for bad in [r#"{"curve":{"all":[[0,0],[300,10]]}}"#, r#"{"curve":{"red":[[10,0],[5,9]]}}"#, r#"{"curve":{"red":[[10,0]]}}"#] {
        assert!(serde_json::from_str::<Edits>(bad).is_err(), "{bad}");
    }
    assert_eq!(ToneCurve::default().shown(Channel::Green), vec![[0, 0], [255, 255]]);
}

#[test]
fn save_copy_equals_preview() {
    let img = bars(600, 60);
    let e = lifted(Channel::All);
    let small = imageops::resize(&img, 120, 12, imageops::FilterType::Triangle);
    let preview = render(&small, &e);
    let saved = imageops::resize(&render(&img, &e), 120, 12, imageops::FilterType::Triangle);
    for bar in 0..6 {
        let (a, b) = (px(&preview, bar), px(&saved, bar));
        for c in 0..3 {
            assert!((a[c] as i32 - b[c] as i32).abs() <= 2, "bar {bar}: {a:?} vs {b:?}");
        }
    }
}

/// A point clicked onto the straight line is kept (it is about to be dragged); the curve still
/// counts as unchanged until it moves off the line.
#[test]
fn point_on_the_line_is_kept() {
    let mut e = Edits::default();
    e.curve.set(Channel::All, vec![[0, 0], [128, 128], [255, 255]]);
    assert_eq!(e.curve.shown(Channel::All).len(), 3);
    assert!(e.curve.is_identity());
    e.curve.set(Channel::All, vec![[0, 0], [255, 255]]);
    assert!(e.curve.points(Channel::All).is_empty());
}
