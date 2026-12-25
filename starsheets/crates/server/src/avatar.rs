//! A person's own picture (their avatar): one small square JPEG per account, kept next to the
//! other per-person settings (`people/<name>.avatar.jpg`).
//!
//! The upload (any common picture format, at most `MAX_UPLOAD`) is turned, cropped to the square
//! the person chose, shrunk to `SIDE` pixels and saved as a JPEG; the upload itself is never
//! written to disk, so only the small picture is kept. A new picture replaces the old file, and
//! removing the picture (or the account) deletes it. Re-encoding also drops everything else the
//! file carried (camera details, where it was taken).

use std::fs;
use std::io::{self, Cursor};
use std::path::PathBuf;
use std::sync::Mutex;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

use crate::store::Store;

/// The biggest upload taken (10 MB).
pub const MAX_UPLOAD: usize = 10 * 1024 * 1024;
/// The saved picture's width and height, in pixels.
pub const SIDE: u32 = 256;
/// The saved picture's JPEG quality (about 10–25 kB at 256 px).
const QUALITY: u8 = 85;
/// The longest side read, and the most memory one decode may use.
const MAX_SIDE: u32 = 16_384;
const MAX_ALLOC: u64 = 256 * 1024 * 1024;

pub const UNREADABLE: &str = "This file isn't a picture Starbase can read. Use a PNG, JPEG, WebP, GIF or BMP picture.";
pub const TOO_BIG: &str = "That picture is over 10 MB. Choose a smaller one.";
pub const TOO_MANY_PIXELS: &str = "That picture has too many pixels to open. Choose a smaller one.";

/// One picture is made at a time (a decode can take a lot of memory).
static MAKING: Mutex<()> = Mutex::new(());

/// The square to keep: quarter turns clockwise, then the square's middle (as fractions of the
/// turned picture's width and height) and its side (as a fraction of the shorter side).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    pub turns: u8,
    pub cx: f64,
    pub cy: f64,
    pub size: f64,
}

impl Default for Crop {
    /// The biggest square, in the middle.
    fn default() -> Self {
        Crop { turns: 0, cx: 0.5, cy: 0.5, size: 1.0 }
    }
}

impl Crop {
    /// From a request's `?turns=&cx=&cy=&size=` (anything missing or odd is the default).
    pub fn from_query(q: &std::collections::HashMap<String, String>) -> Self {
        let d = Crop::default();
        let num = |k: &str, d: f64| q.get(k).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(d);
        Crop { turns: (num("turns", 0.0).rem_euclid(4.0)) as u8 % 4, cx: num("cx", d.cx), cy: num("cy", d.cy), size: num("size", d.size) }
    }

    /// The square in a turned picture of `w` × `h` pixels: (left, top, side), always inside it.
    pub fn square(&self, w: u32, h: u32) -> (u32, u32, u32) {
        let short = w.min(h).max(1);
        let side = ((self.size.clamp(0.05, 1.0) * f64::from(short)).round() as u32).clamp(1, short);
        let place = |c: f64, full: u32| {
            let left = (c.clamp(0.0, 1.0) * f64::from(full) - f64::from(side) / 2.0).round();
            left.clamp(0.0, f64::from(full - side)) as u32
        };
        (place(self.cx, w), place(self.cy, h), side)
    }
}

pub(crate) fn path(store: &Store, username: &str) -> PathBuf {
    store.meta().join("people").join(format!("{username}.avatar.jpg"))
}

/// The small JPEG made from an upload.
pub fn make(bytes: &[u8], crop: Crop) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_UPLOAD {
        return Err(TOO_BIG.into());
    }
    let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| UNREADABLE.to_string())?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif | ImageFormat::Bmp)) {
        return Err(UNREADABLE.into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    reader.limits(limits);
    let refused = |e: image::ImageError| match e {
        image::ImageError::Limits(_) => TOO_MANY_PIXELS.to_string(),
        _ => UNREADABLE.to_string(),
    };
    let mut decoder = reader.into_decoder().map_err(refused)?;
    // The way up the camera recorded, as browsers show it (the editor's preview is the browser's).
    let way_up = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(refused)?;
    img.apply_orientation(way_up);
    let img = match crop.turns % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    };
    let (left, top, side) = crop.square(img.width(), img.height());
    let mut square = img.crop_imm(left, top, side, side);
    drop(img);
    // A big square is first shrunk the quick way, then finished with the good filter.
    if side > SIDE * 4 {
        square = square.thumbnail_exact(SIDE * 4, SIDE * 4);
    }
    let small = square.resize_exact(SIDE, SIDE, image::imageops::FilterType::Lanczos3).into_rgba8();
    // JPEG has no see-through: see-through parts become white.
    let mut rgb = image::RgbImage::new(SIDE, SIDE);
    for (to, from) in rgb.pixels_mut().zip(small.pixels()) {
        let a = u32::from(from[3]);
        let over = |c: u8| ((u32::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
        *to = image::Rgb([over(from[0]), over(from[1]), over(from[2])]);
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY).encode_image(&rgb).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Keeps a picture made by `make` as `username`'s, in place of any older one.
pub fn keep(store: &Store, username: &str, jpeg: &[u8]) -> Result<(), String> {
    let save = || -> io::Result<()> {
        let to = path(store, username);
        fs::create_dir_all(store.meta().join("people"))?;
        let mut tmp = to.as_os_str().to_owned();
        tmp.push(".tmp");
        fs::write(&tmp, jpeg)?;
        fs::rename(&tmp, &to)
    };
    save().map_err(|_| "The picture couldn't be saved.".to_string())
}

/// `username`'s picture (a JPEG), if they have one.
pub fn get(store: &Store, username: &str) -> Option<Vec<u8>> {
    fs::read(path(store, username)).ok()
}

/// Deletes `username`'s picture; fine if there is none.
pub fn remove(store: &Store, username: &str) {
    let _ = fs::remove_file(path(store, username));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::auth;
    use crate::tests::{cookie_of, owned, post, send};

    /// A picture in four plain quarters: red top left, green top right, blue bottom left, white
    /// bottom right.
    fn quarters(w: u32, h: u32) -> image::RgbaImage {
        image::RgbaImage::from_fn(w, h, |x, y| match (x < w / 2, y < h / 2) {
            (true, true) => image::Rgba([255, 0, 0, 255]),
            (false, true) => image::Rgba([0, 255, 0, 255]),
            (true, false) => image::Rgba([0, 0, 255, 255]),
            (false, false) => image::Rgba([255, 255, 255, 255]),
        })
    }

    fn file(img: &image::RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let img = DynamicImage::ImageRgba8(img.clone());
        match format {
            ImageFormat::Jpeg | ImageFormat::Bmp => DynamicImage::ImageRgb8(img.to_rgb8()).write_to(&mut out, format).unwrap(),
            _ => img.write_to(&mut out, format).unwrap(),
        }
        out.into_inner()
    }

    /// The made picture's colour at a place (fractions), as "red", "green", "blue" or "white".
    fn colour_at(jpeg: &[u8], fx: f64, fy: f64) -> &'static str {
        let img = image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg).unwrap().into_rgb8();
        assert_eq!((img.width(), img.height()), (SIDE, SIDE));
        let p = img.get_pixel((fx * f64::from(SIDE)) as u32, (fy * f64::from(SIDE)) as u32);
        match (p[0] > 128, p[1] > 128, p[2] > 128) {
            (true, false, false) => "red",
            (false, true, false) => "green",
            (false, false, true) => "blue",
            (true, true, true) => "white",
            _ => panic!("unexpected colour {p:?}"),
        }
    }

    fn corners(jpeg: &[u8]) -> [&'static str; 4] {
        [colour_at(jpeg, 0.2, 0.2), colour_at(jpeg, 0.8, 0.2), colour_at(jpeg, 0.2, 0.8), colour_at(jpeg, 0.8, 0.8)]
    }

    #[test]
    fn every_common_format_becomes_a_small_square_jpeg() {
        let img = quarters(640, 400);
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif, ImageFormat::Bmp] {
            let made = make(&file(&img, format), Crop::default()).unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert_eq!(image::guess_format(&made).unwrap(), ImageFormat::Jpeg, "{format:?}");
            assert_eq!(corners(&made), ["red", "green", "blue", "white"], "{format:?}");
            assert!(made.len() < 40_000, "{format:?}: {} bytes", made.len());
        }
        // Not a picture, a format we don't take, and too big a file.
        assert_eq!(make(b"hello", Crop::default()).unwrap_err(), UNREADABLE);
        assert_eq!(make(&file(&img, ImageFormat::Tiff), Crop::default()).unwrap_err(), UNREADABLE);
        assert_eq!(make(&vec![0; MAX_UPLOAD + 1], Crop::default()).unwrap_err(), TOO_BIG);
    }

    #[test]
    fn every_turn_and_the_crop_pick_the_right_part() {
        let png = file(&quarters(400, 400), ImageFormat::Png);
        // Quarter turns clockwise: top left, top right, bottom left, bottom right.
        let turned = [
            (0, ["red", "green", "blue", "white"]),
            (1, ["blue", "red", "white", "green"]),
            (2, ["white", "blue", "green", "red"]),
            (3, ["green", "white", "red", "blue"]),
        ];
        for (turns, want) in turned {
            assert_eq!(corners(&make(&png, Crop { turns, ..Crop::default() }).unwrap()), want, "{turns} turns");
        }
        // A half-size square around a point in each quarter is all that quarter's colour.
        for (cx, cy, want) in [(0.25, 0.25, "red"), (0.75, 0.25, "green"), (0.25, 0.75, "blue"), (0.75, 0.75, "white")] {
            let made = make(&png, Crop { turns: 0, cx, cy, size: 0.4 }).unwrap();
            assert_eq!(corners(&made), [want; 4], "{cx},{cy}");
        }
        // After a turn, the crop is placed in the turned picture.
        let made = make(&png, Crop { turns: 1, cx: 0.25, cy: 0.25, size: 0.4 }).unwrap();
        assert_eq!(corners(&made), ["blue"; 4]);
    }

    #[test]
    fn the_square_always_stays_inside_the_picture() {
        assert_eq!(Crop::default().square(640, 400), (120, 0, 400));
        assert_eq!(Crop::default().square(400, 640), (0, 120, 400));
        assert_eq!(Crop { turns: 0, cx: 0.0, cy: 1.0, size: 0.5 }.square(640, 400), (0, 200, 200));
        assert_eq!(Crop { turns: 0, cx: 9.0, cy: -3.0, size: 0.0 }.square(100, 100), (95, 0, 5));
        assert_eq!(Crop { turns: 0, cx: 0.5, cy: 0.5, size: 7.0 }.square(1, 1), (0, 0, 1));
        let q = |s: &str| -> std::collections::HashMap<String, String> {
            s.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
        };
        assert_eq!(Crop::from_query(&q("turns=5&cx=0.25&cy=nan&size=0.5")), Crop { turns: 1, cx: 0.25, cy: 0.5, size: 0.5 });
        assert_eq!(Crop::from_query(&q("turns=-1")), Crop { turns: 3, ..Crop::default() });
    }

    #[test]
    fn see_through_parts_become_white() {
        let clear = image::RgbaImage::from_pixel(300, 300, image::Rgba([0, 0, 0, 0]));
        assert_eq!(corners(&make(&file(&clear, ImageFormat::Png), Crop::default()).unwrap()), ["white"; 4]);
    }

    #[tokio::test]
    async fn a_person_changes_only_their_own_picture_and_only_signed_in_people_see_it() {
        let (app, ip, boss) = owned().await;
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username":"ada", "name":"Ada", "password":"adapassword"})).await.status, 200);
        let ada = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username":"ada", "password":"adapassword"})).await);
        let png = file(&quarters(400, 400), ImageFormat::Png);
        let kept = || {
            fs::read_dir(app.store.meta().join("people"))
                .map(|d| d.filter_map(Result::ok).map(|e| e.file_name().into_string().unwrap()).filter(|n| n.contains("avatar")).collect::<Vec<_>>())
                .unwrap_or_default()
        };

        // Not signed in: nothing is taken, shown or removed.
        for (method, uri) in [("POST", "/api/avatar"), ("GET", "/api/avatar/ada"), ("DELETE", "/api/avatar")] {
            assert_eq!(send(&app, &ip, method, uri, "", &[], png.clone()).await.status, 401, "{method} {uri}");
        }
        // No picture yet: an empty answer; a name that isn't an account: not found.
        assert_eq!(send(&app, &ip, "GET", "/api/avatar/ada", &boss, &[], vec![]).await.status, 204);
        assert_eq!(send(&app, &ip, "GET", "/api/avatar/nobody", &boss, &[], vec![]).await.status, 404);
        assert_eq!(send(&app, &ip, "GET", "/api/avatar/..%2Fusers", &boss, &[], vec![]).await.status, 404);

        // Ada sets hers (the green quarter); the upload itself isn't kept.
        let set = send(&app, &ip, "POST", "/api/avatar?cx=0.75&cy=0.25&size=0.4", &ada, &[], png.clone()).await;
        assert_eq!(set.status, 200, "{:?}", set.json);
        assert_eq!(kept(), ["ada.avatar.jpg"]);
        let got = send(&app, &ip, "GET", "/api/avatar/ada", &boss, &[], vec![]).await;
        assert_eq!((got.status, got.headers.get("content-type").unwrap().to_str().unwrap()), (200, "image/jpeg"));
        assert_eq!(corners(&got.bytes), ["green"; 4]);
        assert!(got.bytes.len() < png.len().max(40_000));
        assert_eq!(send(&app, &ip, "GET", "/api/avatar/boss", &ada, &[], vec![]).await.status, 204, "the owner's is untouched");

        // A new one replaces the old file (still one file); a bad upload changes nothing.
        assert_eq!(send(&app, &ip, "POST", "/api/avatar?cx=0.25&cy=0.25&size=0.4", &ada, &[], png.clone()).await.status, 200);
        assert_eq!(kept(), ["ada.avatar.jpg"]);
        let bad = send(&app, &ip, "POST", "/api/avatar", &ada, &[], b"not a picture".to_vec()).await;
        assert_eq!((bad.status, bad.json["error"].as_str()), (400, Some(UNREADABLE)));
        let big = send(&app, &ip, "POST", "/api/avatar", &ada, &[], vec![0; MAX_UPLOAD + 1]).await;
        assert_eq!(big.status, 413);
        assert_eq!(corners(&send(&app, &ip, "GET", "/api/avatar/ada", &ada, &[], vec![]).await.bytes), ["red"; 4]);

        // The owner removing "theirs" leaves Ada's; Ada removes hers.
        assert_eq!(send(&app, &ip, "DELETE", "/api/avatar", &boss, &[], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "GET", "/api/avatar/ada", &boss, &[], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "DELETE", "/api/avatar/ada", &boss, &[], vec![]).await.status, 405);
        assert_eq!(send(&app, &ip, "DELETE", "/api/avatar", &ada, &[], vec![]).await.status, 200);
        assert_eq!(send(&app, &ip, "GET", "/api/avatar/ada", &boss, &[], vec![]).await.status, 204);
        assert!(kept().is_empty());

        // Removing the account removes its picture.
        assert_eq!(send(&app, &ip, "POST", "/api/avatar", &ada, &[], png).await.status, 200);
        assert_eq!(kept(), ["ada.avatar.jpg"]);
        auth::remove(&app.store, "ada").unwrap();
        assert!(kept().is_empty());
    }
}
