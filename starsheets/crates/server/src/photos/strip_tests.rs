//! "Copy without location": nothing of where a picture was taken survives in the copy, wherever it
//! hides (EXIF, XMP, a second EXIF in APP2/MPF, a comment, a motion-photo video after the picture),
//! and the picture itself is untouched.

use super::strip::without_location;
use super::*;

const GPS_XMP: &[u8] =
    br#"http://ns.adobe.com/xap/1.0/ <x:xmpmeta><rdf:Description exif:GPSLatitude="51,30.0N" exif:GPSLongitude="0,7.0W"/></x:xmpmeta>"#;

fn seg(marker: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![0xFF, marker];
    v.extend(((body.len() + 2) as u16).to_be_bytes());
    v.extend(body);
    v
}

fn pixels(b: &[u8]) -> Vec<u8> {
    image::load_from_memory(b).unwrap().to_rgb8().into_raw()
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// A phone-style JPEG: EXIF with GPS, XMP with a position, an APP2 (MPF) and a comment before the
/// scan, then a motion-photo video (an MP4 box that carries a location) after the end of the picture.
fn motion_photo() -> Vec<u8> {
    let plain = jpeg(&halves(64, 48));
    let with = with_exif(&plain, &exif_block(1, "2024:07:14 18:30:05", Some(((51, 30, 0), 'N', (0, 7, 0), 'W'))));
    let mut xmp = GPS_XMP.to_vec();
    xmp[28] = 0;
    let mut out = with[..2].to_vec();
    out.extend(seg(0xE1, &xmp));
    out.extend(seg(0xE2, b"MPF\0SECRETMPFLOCATION"));
    out.extend(seg(0xFE, b"SECRETCOMMENT lat=51.5 lon=-0.12"));
    out.extend(&with[2..]);
    out.extend(b"\0\0\0\x20ftypmp42SECRETVIDEOLOCATION+51.5000-000.1200/");
    out
}

fn assert_clean(c: &[u8]) {
    for n in [&b"GPS"[..], b"SECRET", b"exif:GPS", b"ftyp", b"+51.5000", b"xmpmeta", b"MPF"] {
        assert!(!has(c, n), "copy still holds {:?}", String::from_utf8_lossy(n));
    }
    assert!(c.ends_with(&[0xFF, 0xD9]), "copy must end at the end of the picture");
    let ex = exif::Reader::new().read_from_container(&mut std::io::Cursor::new(c));
    if let Ok(ex) = ex {
        assert!(ex.fields().all(|f| f.tag.context() != exif::Context::Gps && !f.tag.to_string().contains("GPS")), "GPS field left");
    }
}

#[test]
fn copy_without_location_drops_every_hiding_place_and_keeps_the_pixels() {
    let src = motion_photo();
    assert!(has(&src, b"GPS") && has(&src, b"ftyp"), "the sample must carry location data");
    let copy = without_location(&src).unwrap();
    assert_clean(&copy);
    assert_eq!(pixels(&copy), pixels(&src), "the picture must decode to the same pixels");
}

#[test]
fn an_ordinary_jpeg_still_decodes_the_same() {
    let src = with_exif(&jpeg(&halves(40, 30)), &exif_block(1, "2024:07:14 18:30:05", None));
    let copy = without_location(&src).unwrap();
    assert_eq!(pixels(&copy), pixels(&src));
    assert!(copy.ends_with(&[0xFF, 0xD9]));
}

#[test]
fn a_progressive_style_second_scan_is_kept() {
    // Two scans: SOS, data, SOS, data, EOI. Build from a baseline file by repeating its scan.
    let src = jpeg(&halves(16, 16));
    let sos = src.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    let mut two = src[..src.len() - 2].to_vec();
    two.extend(&src[sos..]);
    two.extend(b"TRAILINGSECRET");
    let copy = without_location(&two).unwrap();
    assert!(!has(&copy, b"TRAILINGSECRET"));
    assert_eq!(copy.windows(2).filter(|w| *w == [0xFF, 0xDA]).count(), 2, "both scans stay");
}

#[test]
fn a_png_loses_text_unknown_chunks_and_trailing_data() {
    let png = encoded(&image::DynamicImage::ImageRgb8(halves(16, 16)), image::ImageFormat::Png);
    let chunk = |k: &[u8; 4], d: &[u8]| {
        let mut v = (d.len() as u32).to_be_bytes().to_vec();
        v.extend(k);
        v.extend(d);
        v.extend([0, 0, 0, 0]); // the checksum is not looked at here
        v
    };
    let mut src = png[..33].to_vec(); // signature + IHDR
    src.extend(chunk(b"tEXt", b"XML:com.adobe.xmp\0SECRET lat"));
    src.extend(chunk(b"zzZz", b"SECRETUNKNOWN"));
    src.extend(&png[33..]);
    src.extend(b"TRAILINGSECRET");
    let copy = without_location(&src).unwrap();
    assert!(!has(&copy, b"SECRET") && !has(&copy, b"TRAILING"));
    assert_eq!(pixels(&copy), pixels(&png));
}
