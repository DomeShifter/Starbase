//! Card 312 P3.2: what the ThumbHash (`th`) adds to the rows sent, at 100k pictures: the whole
//! list and one timeline month's reply, with and without it. Prints `TH-BYTES`.

use super::*;

/// 100k rows as the kept list holds them (same shape as the P3 month measure), each with `th`
/// when given.
fn library(th: Option<&str>) -> Entry {
    let mut e = Entry::empty();
    for i in 0..100_000i64 {
        let (y, m) = (2016 + i / 10_000, 1 + (i / 834) % 12);
        let taken = format!("{y}-{m:02}-{:02}T{:02}:{:02}:00", 1 + i % 28, i % 24, i % 60);
        let mut v = json!({"id": format!("id{i:06}"), "pid": i, "name": format!("IMG_{i:06}.jpg"), "folder": format!("ada/Photos/{y}"), "media": "image/jpeg", "size": 2_400_000, "modified": 1_600_000_000 + i, "state": "ready", "v": format!("{:016x}", i * 7919), "edited": false, "taken": taken, "width": 4032, "height": 3024, "orientation": 1, "starred": false, "labels": []});
        if let Some(th) = th {
            v["th"] = json!(th);
        }
        e.pics.insert(i, Pic::new(format!("ada/Photos/{y}/IMG_{i:06}.jpg"), &v));
    }
    e.n = 1;
    e
}

#[test]
fn thumbhash_bytes_at_100k() {
    // A real hash of a real thumbnail (4:3, two colours), as the server sends it.
    let img = image::RgbImage::from_fn(256, 192, |x, _| if x < 128 { image::Rgb([200, 40, 30]) } else { image::Rgb([20, 60, 210]) });
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 85).encode_image(&img).unwrap();
    let raw = super::super::tilehash::of_thumbnail(&jpg).expect("a hash");
    use base64::Engine;
    let th = base64::engine::general_purpose::STANDARD_NO_PAD.encode(&raw);
    let (mut without, mut with) = (library(None), library(Some(&th)));
    let (full0, n0) = full_json(&without, "taken", true);
    let (full1, n1) = full_json(&with, "taken", true);
    assert_eq!((n0, n1), (100_000, 100_000));
    let months: Vec<String> = month_counts(&without, 0).into_iter().map(|(m, _)| m).collect();
    let (mut m0, mut m1, mut rows) = (0usize, 0usize, 0usize);
    for m in &months {
        let a = month_json(&mut without, "taken", true, m, 0, &Filter::default());
        let b = month_json(&mut with, "taken", true, m, 0, &Filter::default());
        assert_eq!(a.1, b.1);
        m0 += a.0.len();
        m1 += b.0.len();
        rows += a.1;
    }
    assert_eq!(rows, 100_000, "the months together are the list");
    let per_row = (full1.len() - full0.len()) as f64 / 100_000.0;
    println!(
        "TH-BYTES 100000 photos: hash {} bytes raw, {} base64; full list {} -> {} bytes (+{:.1}%, +{per_row:.1} bytes/row); one month's reply (mean of {} months) {} -> {} bytes (+{:.1}%)",
        raw.len(),
        th.len(),
        full0.len(),
        full1.len(),
        100.0 * (full1.len() - full0.len()) as f64 / full0.len() as f64,
        months.len(),
        m0 / months.len(),
        m1 / months.len(),
        100.0 * (m1 - m0) as f64 / m0 as f64
    );
    assert!((20..=30).contains(&raw.len()), "a ThumbHash is about 25 bytes: {}", raw.len());
    // `,"th":"…"` per row, nothing else.
    assert_eq!(full1.len() - full0.len(), 100_000 * (th.len() + 8), "only the th field is added");
}
