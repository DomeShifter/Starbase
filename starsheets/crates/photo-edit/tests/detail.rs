//! Detail (card 98): sharpen, noise reduction, vignette, grain.

use image::{Rgba, RgbaImage};
use starbase_photo_edit::{Edits, Frame, detail, render, render_base, render_preview};

/// A busy test picture: gradients, stripes and a hash for "noise".
fn pattern(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        let n = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) >> 27;
        let stripe = if (x / 7 + y / 5) % 2 == 0 { 40 } else { 0 };
        Rgba([((x * 255 / w) as u8).saturating_add(n as u8), (y * 255 / h) as u8, (128 + stripe - n as i32 % 16) as u8, 255])
    })
}

fn all_detail() -> Edits {
    Edits { sharpen: 60, sharpen_radius: 1.5, noise: 40, vignette: -30, grain: 25, ..Edits::default() }
}

#[test]
fn each_effect_at_zero_is_byte_identical() {
    let img = pattern(97, 61);
    // The radius alone changes nothing.
    let e = Edits { sharpen_radius: 2.5, ..Edits::default() };
    assert_eq!(render(&img, &e).as_raw(), img.as_raw());
    for e in [
        Edits { sharpen: 50, ..Edits::default() },
        Edits { noise: 50, ..Edits::default() },
        Edits { vignette: -50, ..Edits::default() },
        Edits { grain: 50, ..Edits::default() },
    ] {
        assert_ne!(render(&img, &e).as_raw(), img.as_raw(), "{e:?} changes the picture");
        let off = Edits { sharpen: 0, noise: 0, vignette: 0, grain: 0, ..e.clone() };
        assert_eq!(render(&img, &off).as_raw(), img.as_raw(), "{e:?} at zero is a no-op");
    }
    // Other edits with Detail at zero: the same as before Detail existed.
    let tone = Edits { contrast: 20, ..Edits::default() };
    assert_eq!(render(&img, &tone).as_raw(), render_base(&img, &tone).as_raw());
}

#[test]
fn sidecar_round_trip_and_old_sidecars() {
    let e = all_detail();
    let j = serde_json::to_string(&e).unwrap();
    assert_eq!(serde_json::from_str::<Edits>(&j).unwrap(), e);
    // Without Detail nothing new is written, so old readers and old files see the same JSON.
    let plain = serde_json::to_string(&Edits { contrast: 5, ..Edits::default() }).unwrap();
    for k in ["sharpen", "noise", "vignette", "grain"] {
        assert!(!plain.contains(k), "{plain}");
    }
    // An old sidecar (no Detail fields) loads with Detail off.
    let old = r#"{"v":1,"rot90":0,"flip_h":false,"angle":0,"crop":{"l":0,"t":0,"r":1,"b":1},"exposure":0.5,"contrast":10}"#;
    let o: Edits = serde_json::from_str(old).unwrap();
    assert_eq!((o.sharpen, o.noise, o.vignette, o.grain, o.sharpen_radius), (0, 0, 0, 0, 1.0));
    assert_eq!(o.contrast, 10);
    // Out of range is refused.
    for bad in [r#"{"sharpen":151}"#, r#"{"sharpen":-1}"#, r#"{"sharpen_radius":0.1}"#, r#"{"noise":101}"#, r#"{"vignette":-101}"#, r#"{"grain":-3}"#]
    {
        assert!(serde_json::from_str::<Edits>(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_part_rendered_at_100_matches_the_whole_save() {
    // The 100 % view renders only the part on screen (plus a margin); the saved file is the whole
    // photo. Inside the margin they must agree within ±2 per channel.
    let img = pattern(240, 160);
    let e = Edits { contrast: 15, saturation: 10, ..all_detail() };
    let whole = render(&img, &e);
    let base = render_base(&img, &e);
    let m = starbase_photo_edit::detail_margin(&e, 1.0);
    assert!(m <= 40, "margin {m}");
    let (x, y, w, h) = (70u32, 40u32, 90u32, 70u32);
    let mut part = image::imageops::crop_imm(&base, x - m, y - m, w + 2 * m, h + 2 * m).to_image();
    detail(&mut part, &e, &Frame { full_w: 240, full_h: 160, x0: x - m, y0: y - m, scale: 1.0 });
    let mut worst = 0;
    for yy in 0..h {
        for xx in 0..w {
            let (a, b) = (whole.get_pixel(x + xx, y + yy), part.get_pixel(m + xx, m + yy));
            for c in 0..3 {
                worst = worst.max((a[c] as i32 - b[c] as i32).abs());
            }
        }
    }
    assert!(worst <= 2, "worst difference {worst}");
}

#[test]
fn grain_is_deterministic_and_follows_the_photo() {
    let img = pattern(120, 80);
    let e = Edits { grain: 60, ..Edits::default() };
    assert_eq!(render(&img, &e).as_raw(), render(&img, &e).as_raw());
    // A different photo (size) gets different grain.
    let other = render(&pattern(121, 80), &e);
    let a = render(&img, &e);
    assert_ne!(&a.as_raw()[..400], &other.as_raw()[..400]);
}

#[test]
fn the_preview_scales_the_radii_and_keeps_the_look() {
    // A 4× smaller preview of a sharpened, vignetted photo: corners darker than the centre, as in the save.
    let big = pattern(400, 240);
    let small = image::imageops::resize(&big, 100, 60, image::imageops::FilterType::Triangle);
    let e = Edits { vignette: -80, sharpen: 100, sharpen_radius: 3.0, ..Edits::default() };
    let p = render_preview(&small, &e, 400, 240);
    let s = image::imageops::resize(&render(&big, &e), 100, 60, image::imageops::FilterType::Triangle);
    for (x, y) in [(2, 2), (50, 30), (97, 57)] {
        for c in 0..3 {
            let d = (p.get_pixel(x, y)[c] as i32 - s.get_pixel(x, y)[c] as i32).abs();
            assert!(d <= 40, "({x},{y}) channel {c}: {d}");
        }
    }
    let lum = |i: &RgbaImage, x, y| i.get_pixel(x, y).0[..3].iter().map(|&v| v as u32).sum::<u32>();
    let flat = image::imageops::resize(&small, 100, 60, image::imageops::FilterType::Nearest);
    assert!(lum(&p, 1, 1) < lum(&flat, 1, 1));
}
