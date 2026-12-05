//! Colour mix through the public API: JSON round trip (what the sidecar stores), the render
//! changes only the chosen band, and the small preview agrees with the full-size Save copy.

use image::{Rgba, RgbaImage, imageops};
use starbase_photo_edit::{BANDS, ColourMix, Edits, MixBand, nearest_band, render};

/// Top half sky blue, bottom half sand with a green stripe: three bands on one picture.
fn beach(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |_, y| {
        if y < h / 2 {
            Rgba([88, 140, 200, 255])
        } else if y < h * 3 / 4 {
            Rgba([226, 200, 150, 255])
        } else {
            Rgba([60, 160, 70, 255])
        }
    })
}

fn blue_change() -> Edits {
    let mut e = Edits::default();
    let i = ColourMix::index("blue").unwrap();
    e.mix.0[i] = MixBand { hue: -40, saturation: 30, brightness: -10 };
    e
}

#[test]
fn sidecar_json_round_trip() {
    let e = blue_change();
    let json = serde_json::to_string(&e).unwrap();
    assert!(json.contains(r#""mix":{"blue":{"hue":-40,"saturation":30,"brightness":-10}}"#), "{json}");
    let back: Edits = serde_json::from_str(&json).unwrap();
    assert_eq!(back, e);
    // No mix: the field is left out, so older edits keep the same JSON (and thumbnail keys).
    assert!(!serde_json::to_string(&Edits::default()).unwrap().contains("mix"));
    // Out of range and unknown colours are refused.
    assert!(serde_json::from_str::<Edits>(r#"{"mix":{"blue":{"hue":101}}}"#).is_err());
    assert!(serde_json::from_str::<Edits>(r#"{"mix":{"teal":{"hue":1}}}"#).is_err());
    assert!(serde_json::from_str::<Edits>(r#"{"mix":{"blue":{"tone":1}}}"#).is_err());
}

#[test]
fn only_blues_change() {
    let img = beach(40, 40);
    let out = render(&img, &blue_change());
    assert_ne!(out.get_pixel(5, 5), img.get_pixel(5, 5), "sky changes");
    assert_eq!(out.get_pixel(5, 25), img.get_pixel(5, 25), "sand unchanged");
    assert_eq!(out.get_pixel(5, 35), img.get_pixel(5, 35), "grass unchanged");
    assert!(!blue_change().pixels_are_identity());
    assert_eq!(BANDS[nearest_band([88, 140, 200])].key, "blue");
}

#[test]
fn save_copy_equals_preview() {
    // The preview renders a shrunk copy; Save copy renders the full picture. The mix works per
    // pixel, so shrink-then-render and render-then-shrink agree (within rounding).
    let img = beach(400, 400);
    let e = blue_change();
    let small = imageops::resize(&img, 100, 100, imageops::FilterType::Triangle);
    let preview = render(&small, &e);
    let saved = imageops::resize(&render(&img, &e), 100, 100, imageops::FilterType::Triangle);
    // Where shrinking blends two areas (the sky/sand edge) a per-pixel change can't commute with the
    // blend, so only flat areas are compared.
    let flat = |x: u32, y: u32| (y.saturating_sub(1)..=(y + 1).min(99)).all(|yy| small.get_pixel(x, yy) == small.get_pixel(x, y));
    let mut checked = 0;
    for (x, y, a) in preview.enumerate_pixels() {
        if !flat(x, y) {
            continue;
        }
        checked += 1;
        let b = saved.get_pixel(x, y);
        for c in 0..3 {
            assert!((a[c] as i32 - b[c] as i32).abs() <= 2, "{a:?} vs {b:?} at {x},{y}");
        }
    }
    assert!(checked > 9000, "most of the picture is flat ({checked})");
}
