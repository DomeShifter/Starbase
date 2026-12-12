//! Card 319: `copy_marks` reads quality, software, camera notes, a rewritten date, XMP people
//! and rating from real encoded files (spec §5 item 11).

use super::copy_marks::{Marks, copy_marks, edited_name, editor_software, jpeg_quality, xmp_people};

fn plain(q: u8) -> Vec<u8> {
    let img = image::RgbImage::from_fn(48, 32, |x, y| image::Rgb([(x * 5) as u8, (y * 7) as u8, ((x + y) * 3) as u8]));
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q).encode_image(&img).unwrap();
    out
}

/// A little-endian TIFF with IFD0 ASCII entries and an Exif sub-IFD (tag, type, bytes).
fn tiff(ifd0: &[(u16, &str)], sub: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
    let n0 = ifd0.len() + 1;
    let sub_off = 8 + 2 + 12 * n0 + 4;
    let data_off = sub_off + 2 + 12 * sub.len() + 4;
    let mut data: Vec<u8> = Vec::new();
    let mut entry = |out: &mut Vec<u8>, tag: u16, ty: u16, bytes: &[u8]| {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        if bytes.len() <= 4 {
            let mut v = bytes.to_vec();
            v.resize(4, 0);
            out.extend_from_slice(&v);
        } else {
            out.extend_from_slice(&((data_off + data.len()) as u32).to_le_bytes());
            data.extend_from_slice(bytes);
            if data.len() % 2 == 1 {
                data.push(0);
            }
        }
    };
    let mut t = b"II*\0".to_vec();
    t.extend_from_slice(&8u32.to_le_bytes());
    t.extend_from_slice(&(n0 as u16).to_le_bytes());
    for (tag, s) in ifd0 {
        let mut b = s.as_bytes().to_vec();
        b.push(0);
        entry(&mut t, *tag, 2, &b);
    }
    t.extend_from_slice(&0x8769u16.to_le_bytes());
    t.extend_from_slice(&4u16.to_le_bytes());
    t.extend_from_slice(&1u32.to_le_bytes());
    t.extend_from_slice(&(sub_off as u32).to_le_bytes());
    t.extend_from_slice(&0u32.to_le_bytes());
    t.extend_from_slice(&(sub.len() as u16).to_le_bytes());
    for (tag, ty, b) in sub {
        entry(&mut t, *tag, *ty, b);
    }
    t.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(t.len(), data_off);
    t.extend_from_slice(&data);
    t
}

fn with_app1(jpeg: &[u8], prefix: &[u8], body: &[u8]) -> Vec<u8> {
    let len = (2 + prefix.len() + body.len()) as u16;
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(prefix);
    out.extend_from_slice(body);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn with_exif(jpeg: &[u8], software: Option<&str>, saved: &str, taken: &str, maker: bool) -> Vec<u8> {
    let mut ifd0 = vec![];
    if let Some(s) = software {
        ifd0.push((0x0131, s));
    }
    ifd0.push((0x0132, saved));
    let mut dto = taken.as_bytes().to_vec();
    dto.push(0);
    let mut sub = vec![(0x9003u16, 2u16, dto)];
    if maker {
        sub.push((0x927C, 7, b"FUJIFILM-notes-0123".to_vec()));
    }
    with_app1(jpeg, b"Exif\0\0", &tiff(&ifd0, &sub))
}

const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

#[test]
fn quality_is_estimated_from_the_luminance_table() {
    for q in [50u8, 75, 90, 97] {
        let est = jpeg_quality(&plain(q)).expect("a JPEG has a quality");
        assert!(est.abs_diff(q) <= 1, "q{q} estimated as {est}");
    }
    assert_eq!(jpeg_quality(b"not a jpeg"), None);
    assert_eq!(copy_marks(b"not a jpeg"), Marks::default());
}

#[test]
fn exif_software_camera_notes_and_rewritten_date() {
    let j = plain(90);
    let cam = copy_marks(&with_exif(&j, None, "2019:12:02 13:06:45", "2019:12:02 13:06:45", true));
    assert_eq!((cam.notes, cam.date_changed, cam.software.as_deref()), (Some(true), Some(false), None));
    assert_eq!(cam.quality, Some(90));
    let lr = copy_marks(&with_exif(&j, Some("Adobe Photoshop Lightroom Classic 12.0"), "2021:01:05 10:00:00", "2019:12:02 13:06:45", false));
    assert_eq!((lr.notes, lr.date_changed), (Some(false), Some(true)));
    assert!(editor_software(lr.software.as_deref().unwrap()));
    assert!(!editor_software("Ver.1.10") && editor_software("GIMP 2.10"));
    // No EXIF at all: not recorded, never "no notes".
    assert_eq!((copy_marks(&j).notes, copy_marks(&j).date_changed), (None, None));
}

#[test]
fn xmp_people_from_mwg_mp_and_iptc_with_rating() {
    let xml = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
      <rdf:Description xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/"
        xmlns:MPRI="http://ns.microsoft.com/photo/1.2/t/RegionInfo#" xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/" xmp:Rating="4">
        <mwg-rs:Regions><rdf:Bag><rdf:li mwg-rs:Name="Ada"/><rdf:li><mwg-rs:Name>Ben</mwg-rs:Name></rdf:li></rdf:Bag></mwg-rs:Regions>
        <MPRI:Regions><rdf:Bag><rdf:li MPRI:PersonDisplayName="Cy"/><rdf:li MPRI:PersonDisplayName="Ada"/></rdf:Bag></MPRI:Regions>
        <Iptc4xmpExt:PersonInImage><rdf:Bag><rdf:li>Dee</rdf:li></rdf:Bag></Iptc4xmpExt:PersonInImage>
      </rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let m = copy_marks(&with_app1(&plain(80), XMP, xml.as_bytes()));
    assert_eq!(m.people, Some(vec!["Ada".to_string(), "Ben".into(), "Cy".into(), "Dee".into()]));
    assert_eq!(m.rating, Some(4));
    // An XMP packet with nobody in it: recorded, empty.
    let none = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/></x:xmpmeta>"#;
    assert_eq!(xmp_people(none), (Some(vec![]), None));
}

#[test]
fn garbage_or_cut_xmp_is_not_recorded_and_never_panics() {
    let cut = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Descr"#;
    assert_eq!(xmp_people(cut), (None, None));
    assert_eq!(xmp_people("\u{0}\u{1}<<>>"), (None, None));
    let m = copy_marks(&with_app1(&plain(80), XMP, b"<x:xmpmeta><!DOCTYPE a [<!ENTITY b 'c'>]></x:xmpmeta>"));
    assert_eq!(m.people, None);
    // A file cut inside its segments still gives what it can.
    let j = plain(80);
    let _ = copy_marks(&j[..j.len() / 3]);
    let _ = copy_marks(&j[..7]);
}

#[test]
fn edited_names() {
    assert!(edited_name("a/IMG_1-edited.jpg") && edited_name("IMG_1_EDITED.JPG") && !edited_name("a/edited/IMG_1.jpg"));
}

/// Schema 16 back-fill queue: pictures in confirmed same-picture pairs whose marks are missing
/// or pre-319 (kept scan returned so a header read never replaces it); a saved row leaves it.
#[test]
fn backfill_queue_lists_stale_pair_pictures_once() {
    use super::lookalike::{SAME, decide, marks_save, marks_stale};
    let dir = std::env::temp_dir().join(format!("copymarks-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let ix = super::index::Index::open(&dir.join("index.db")).unwrap();
    let t = |n: u32| format!("{n:064x}");
    for n in 0..3 {
        super::lookalike_tests::add_photo(&ix, n as usize, &t(n));
    }
    ix.conn().execute("INSERT INTO lookalike_pair(a, b, turn, tier) VALUES(?1, ?2, 0, 1)", [t(0), t(1)]).unwrap();
    decide(&ix, &t(0), &t(1), SAME, "saved", 0, 0.9).unwrap();
    // A row from card 320 (scan only, marks_version NULL).
    ix.conn().execute("INSERT INTO lookalike_shot(thumb, subsec, scan) VALUES(?1, NULL, 'abc')", [t(0)]).unwrap();
    let mut q = marks_stale(&ix, 10).unwrap();
    q.sort();
    assert_eq!(q, vec![(t(0), "f/0.jpg".into(), true), (t(1), "f/1.jpg".into(), false)], "picture 2 is in no pair");
    let m = Marks { scan: Some("abc".into()), quality: Some(91), people: Some(vec!["Ada".into()]), ..Marks::default() };
    marks_save(&ix, &t(0), &m, false, false).unwrap();
    marks_save(&ix, &t(1), &Marks::default(), true, true).unwrap();
    assert!(marks_stale(&ix, 10).unwrap().is_empty());
    let (q0, p0, v0): (Option<i64>, Option<String>, i64) = ix
        .conn()
        .query_row("SELECT quality, people, marks_version FROM lookalike_shot WHERE thumb = ?1", [t(0)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!((q0, p0.as_deref(), v0), (Some(91), Some(r#"["Ada"]"#), super::copy_marks::MARKS_VERSION));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Card 319 review (HIGH): a failed read during the back-fill writes nothing (card 320's
/// sub-seconds and scan stay, people stay unread) and is retried, at most `MARKS_TRIES` times;
/// a good read then fills only the marks. Orphan pairs never stall the queue.
#[test]
fn backfill_read_error_leaves_the_row_and_retries() {
    use super::lookalike::{MARKS_TRIES, SAME, backfill_marks_batch, decide, marks_stale};
    use std::sync::Mutex;
    let dir = std::env::temp_dir().join(format!("copymarks-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let ix = super::index::Index::open(&dir.join("index.db")).unwrap();
    let t = |n: u32| format!("{n:064x}");
    for n in 0..2 {
        super::lookalike_tests::add_photo(&ix, n as usize, &t(n));
    }
    ix.conn().execute("INSERT INTO lookalike_pair(a, b, turn, tier) VALUES(?1, ?2, 0, 1)", [t(0), t(1)]).unwrap();
    decide(&ix, &t(0), &t(1), SAME, "moment", 0, 0.9).unwrap();
    // 40 confirmed pairs whose thumbs no picture uses any more.
    for n in 100..140 {
        ix.conn()
            .execute("INSERT INTO lookalike_pair(a, b, turn, tier, verdict) VALUES(?1, ?2, 0, 1, ?3)", rusqlite::params![t(n), t(n + 100), SAME])
            .unwrap();
    }
    assert_eq!(marks_stale(&ix, 2).unwrap().len(), 2, "orphan pairs stall the back-fill");
    // Card 320 read picture 0: sub-seconds kept (the burst's "moment" fact).
    ix.conn().execute("INSERT INTO lookalike_shot(thumb, subsec, scan) VALUES(?1, '120', 'abc')", [t(0)]).unwrap();
    type Row = (Option<String>, Option<String>, Option<String>, Option<i64>);
    let row = |ix: &super::index::Index, n: u32| -> Option<Row> {
        ix.conn()
            .query_row("SELECT subsec, scan, people, marks_version FROM lookalike_shot WHERE thumb = ?1", [t(n)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .ok()
    };
    let db = Mutex::new(ix);
    let tries = Mutex::new(std::collections::HashMap::new());
    let blip = |_: &str, _: bool| -> std::io::Result<Vec<u8>> { Err(std::io::Error::other("NAS blip")) };
    let never = || false;
    for _ in 0..MARKS_TRIES {
        assert_eq!(backfill_marks_batch(&db, &tries, 32, &never, &blip), 2);
        let ix = db.lock().unwrap();
        assert_eq!(row(&ix, 0), Some((Some("120".into()), Some("abc".into()), None, None)), "a failed read changed the row");
        assert_eq!(row(&ix, 1), None, "a failed read wrote a row");
    }
    assert_eq!(backfill_marks_batch(&db, &tries, 32, &never, &blip), 0, "a bad file is tried at most MARKS_TRIES times");
    // Retried later (next start): a good read fills the marks, never the sub-seconds or scan.
    tries.lock().unwrap().clear();
    assert_eq!(backfill_marks_batch(&db, &tries, 32, &|| true, &blip), 0, "the batch stops on shutdown");
    let good = |_: &str, _: bool| -> std::io::Result<Vec<u8>> { Ok(b"not a picture".to_vec()) };
    assert_eq!(backfill_marks_batch(&db, &tries, 32, &never, &good), 2);
    let ix = db.lock().unwrap();
    let v = Some(super::copy_marks::MARKS_VERSION);
    assert_eq!(row(&ix, 0), Some((Some("120".into()), Some("abc".into()), None, v)));
    assert_eq!(row(&ix, 1), Some((None, None, None, v)));
    assert!(marks_stale(&ix, 10).unwrap().is_empty());
    drop(ix);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn capped_header_without_picture_data_is_read_whole() {
    use super::copy_marks::{HEADER_CAP, header_complete};
    use super::lookalike::{SAME, backfill_marks_batch, decide};
    use std::sync::Mutex;
    assert!(header_complete(&[0xFF, 0xD8, 0xFF, 0xE1, 0, 4, 1, 2, 0xFF, 0xDA, 0, 2]));
    assert!(!header_complete(&[0xFF, 0xD8, 0xFF, 0xE1, 0x40, 0, 1, 2]), "cut inside the EXIF");
    assert!(!header_complete(b"\x89PNG...."), "not a JPEG");
    let dir = std::env::temp_dir().join(format!("copymarks-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let ix = super::index::Index::open(&dir.join("index.db")).unwrap();
    let t = |n: u32| format!("{n:064x}");
    for n in 0..2 {
        super::lookalike_tests::add_photo(&ix, n as usize, &t(n));
    }
    ix.conn().execute("INSERT INTO lookalike_pair(a, b, turn, tier) VALUES(?1, ?2, 0, 1)", [t(0), t(1)]).unwrap();
    decide(&ix, &t(0), &t(1), SAME, "saved", 0, 0.9).unwrap();
    for n in 0..2 {
        ix.conn().execute("INSERT INTO lookalike_shot(thumb, subsec, scan) VALUES(?1, NULL, 'abc')", [t(n)]).unwrap();
    }
    let db = Mutex::new(ix);
    let tries = Mutex::new(std::collections::HashMap::new());
    let wholes = Mutex::new(0);
    // A header read fills the cap with no SOS (a late EXIF): the whole file is read.
    let read = |_: &str, whole: bool| -> std::io::Result<Vec<u8>> {
        if whole {
            *wholes.lock().unwrap() += 1;
            Ok(b"the whole file".to_vec())
        } else {
            Ok(vec![0u8; HEADER_CAP as usize])
        }
    };
    assert_eq!(backfill_marks_batch(&db, &tries, 32, &|| false, &read), 2);
    assert_eq!(*wholes.lock().unwrap(), 2, "a capped header with no picture data must be read whole");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Card 331 B5: XMP nested deeper than the sidecar guard allows is treated as no XMP (crash
/// guard only: the picture's other details are untouched).
fn deep_xmp(levels: usize) -> String {
    let mut s = String::from(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">"#);
    for _ in 0..levels {
        s.push_str("<a>");
    }
    for _ in 0..levels {
        s.push_str("</a>");
    }
    s.push_str("</x:xmpmeta>");
    s
}

#[test]
fn deeply_nested_xmp_is_treated_as_no_xmp() {
    let deep = deep_xmp(200);
    assert_eq!(xmp_people(&deep), (None, None), "xmp_people must refuse deep nesting");
    let m = copy_marks(&with_app1(&plain(80), XMP, deep.as_bytes()));
    assert_eq!(m.people, None);
    assert_eq!(m.rating, None);
    assert!(m.quality.is_some(), "the picture's other details are still read");
    // A normal packet still reads.
    assert_eq!(xmp_people(&deep_xmp(3)), (Some(vec![]), None));
}
