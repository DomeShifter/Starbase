//! Card 368 S4a-5: the three MUSTs of #1237's data review, on how the Look-alikes page reads a
//! copy's own date (`real_taken`). (1) A date TYPED for a copy is its date whatever its value,
//! also when it equals the file's saved date. (2) What was read is kept only when the file read
//! is the file the index row describes. (3) A picture that is not a JPEG is read only as far as
//! its details need, off the async threads.

use super::lookalike_fill_date_tests::{A, OLD_EXIF, SAVED, SAVED_EXIF, dates_added, in_index, page_date, saved_only, taken, two};
use super::lookalike_fill_tests::{date_of, id, keep_fill};
use super::lookalike_giver_tests::{OLD, fresh, v3};
use super::lookalike_keep_moves_tests::{EXIF, binned, set_side};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

/// How much of a picture the date read may take when its details stand at its start.
const HEAD: u64 = 256 << 10;

/// MUST (1). A date typed for the kept copy that is the same as the date its file was last
/// saved is a typed date: the page shows it, no date arrives over it and Keep agrees with the
/// page (it used to be dropped as "only the saved date", so Keep refused the group on every
/// reload). Control: `a_typed_date_is_never_replaced_on_a_copy_with_a_saved_date`, a typed
/// date of another value, and `a_kept_copy_with_only_a_saved_date_is_filled_with_the_real_date`,
/// the same scene without the typed date.
#[tokio::test]
async fn a_typed_date_equal_to_the_saved_date_is_a_typed_date() {
    let app = two("lk-date-typed-eq", saved_only(&jpeg(&halves(80, 60)), SAVED_EXIF), taken(&jpeg(&halves(72, 54)), OLD_EXIF)).await;
    set_side(&app, A, &[(EXIF, "exif", "DateTimeOriginal", SAVED)]);
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute("UPDATE photos SET taken = ?2 WHERE path = ?1", [A, SAVED]).unwrap());
    assert_eq!(in_index(&app, A).as_deref(), Some(SAVED), "setup: the index holds the typed date");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(page_date(&p, "a.jpg"), json!(SAVED), "the typed date is the copy's date: {g}");
    assert_eq!(
        (dates_added(&p, "a.jpg"), v3(&p, "a.jpg", "plan")["replaced"].clone()),
        (vec![], Value::Null),
        "no date arrives on a typed date: {g}"
    );
    assert_eq!(v3(&p, "b.jpg", "default"), json!("bin"), "setup: b.jpg goes by default: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "Keep agrees with the page: {}", r.json);
    assert_eq!(date_of(&app, A).as_deref(), Some(SAVED), "the typed date was touched: {}", r.json);
}

/// A file's size and modified time in the units the index keeps them.
fn stat(app: &Shared, path: &str) -> (u64, i64) {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(app.store.full(path)).unwrap();
    (m.len(), m.mtime().saturating_mul(1_000_000_000).saturating_add(m.mtime_nsec()))
}

/// MUST (2). The index lags behind a change: a.jpg (a real taken date) is saved again with only
/// a saved date, and the page is worked out before the index reads it. The page answers from the
/// disk as it is (no date taken), but that answer is NOT kept under the row's size and time: the
/// file is then put back as it was, with its old size and time, and the next page reads it again
/// and shows its real date (a kept answer would show none, and Keep, reading the disk, would
/// refuse the group).
#[tokio::test]
async fn a_read_of_a_file_the_row_does_not_describe_is_not_kept() {
    let app = two("lk-date-restore", taken(&jpeg(&halves(80, 60)), OLD_EXIF), jpeg(&halves(72, 54))).await;
    let own = in_index(&app, A).unwrap_or_default();
    assert!(own.starts_with(OLD), "setup: {own}");
    // The date without its zone, as a file that records only a saved date gives it (so the
    // changed file below reads as "only the saved date" for this row).
    service(&app.store).unwrap().with_db(|ix| ix.conn().execute("UPDATE photos SET taken = ?2 WHERE path = ?1", [A, OLD]).unwrap());
    let own = OLD;
    let was = std::fs::read(app.store.full(A)).unwrap();
    let when = std::fs::metadata(app.store.full(A)).unwrap().modified().unwrap();
    let row = stat(&app, A);
    std::fs::write(app.store.full(A), saved_only(&jpeg(&halves(80, 60)), OLD_EXIF)).unwrap();
    assert_ne!(stat(&app, A), row, "setup: the file changed");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(page_date(&p, "a.jpg"), Value::Null, "setup: the page answered from the disk as it is now: {g}");
    let reads = super::real_taken::reads(&app.store.root, A);
    // Put back as it was (a restore that keeps the file's time): the row describes it again.
    std::fs::write(app.store.full(A), &was).unwrap();
    std::fs::File::options().write(true).open(app.store.full(A)).unwrap().set_modified(when).unwrap();
    assert_eq!(stat(&app, A), row, "setup: the old size and time");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(page_date(&p, "a.jpg"), json!(own), "the answer read from the changed file was kept for the row: {g}");
    assert_eq!(super::real_taken::reads(&app.store.root, A), reads + 1, "read again");
    // Control: now the row and the file agree, so the answer is kept.
    let (_, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(
        (page_date(&p, "a.jpg"), super::real_taken::reads(&app.store.root, A)),
        (json!(own), reads + 1),
        "an unchanged file is not read again"
    );
}

/// The standard CRC-32 of a PNG chunk (its type and data).
fn crc(bytes: &[u8]) -> u32 {
    let mut c = !0u32;
    for &b in bytes {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    let start = out.len();
    out.extend(kind);
    out.extend(data);
    let sum = crc(&out[start..]);
    out.extend(sum.to_be_bytes());
    out
}

/// A PNG whose EXIF block `tiff` stands after `pad` bytes of text (0: at its start).
pub(super) fn png(tiff: &[u8], pad: usize) -> Vec<u8> {
    let small = encoded(&image::DynamicImage::ImageRgb8(halves(16, 12)), image::ImageFormat::Png);
    let ihdr_end = 8 + 25;
    let mut out = small[..ihdr_end].to_vec();
    if pad > 0 {
        let mut text = b"pad\0".to_vec();
        text.resize(pad, b'x');
        out.extend(chunk(b"tEXt", &text));
    }
    out.extend(chunk(b"eXIf", tiff));
    out.extend(&small[ihdr_end..]);
    out
}

/// A TIFF EXIF block with ONLY the saved date (DateTime), as `saved_only` puts in a JPEG.
pub(super) fn saved_tiff(date: &str) -> Vec<u8> {
    let mut tiff = vec![b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x32, 0, 2, 0, 0, 0, 20, 0, 0, 0, 26, 0, 0, 0, 0];
    tiff.extend(date.as_bytes());
    tiff.push(0);
    tiff
}

/// A RAW-like picture: a TIFF whose details stand at its start, then `size` bytes in all.
pub(super) fn raw(date: &str, size: usize) -> Vec<u8> {
    let mut out = exif_block(1, date, None);
    out.resize(size, 0);
    out
}

/// The row of `path` as the index would hold it: a.jpg's row with that file's size and time.
pub(super) fn row_for(app: &Shared, path: &str, taken: &str) -> super::index::Row {
    let row = service(&app.store).unwrap().rows("", true).into_iter().find(|r| r.path == A).expect("a.jpg's row");
    let (size, mtime_ns) = stat(app, path);
    let mut r = super::index::Row { path: path.to_string(), size, mtime_ns, ..row };
    r.meta.taken = Some(taken.to_string());
    r
}

/// MUST (3). A RAW (TIFF) or PNG picture whose details stand at its start is read only that far,
/// never whole (it was read up to 32 MB). Its real date is found.
#[tokio::test]
async fn a_picture_that_is_not_a_jpeg_is_read_only_as_far_as_its_details() {
    let app = two("lk-date-bound", jpeg(&halves(80, 60)), jpeg(&halves(72, 54))).await;
    let big = 4 << 20;
    let mut png = png(&exif_block(1, OLD_EXIF, None), 0);
    png.resize(big, 0);
    for (path, bytes) in [("ada/T/r.dng", raw(OLD_EXIF, big)), ("ada/T/p.png", png)] {
        std::fs::write(app.store.full(path), &bytes).unwrap();
        let r = row_for(&app, path, OLD);
        assert_eq!(super::real_taken::saved_only(&app.store, &r), Some(false), "{path}: a real taken date");
        let n = super::real_taken::bytes_read(&app.store.root, path);
        assert!(n > 0 && n <= HEAD, "{path}: {n} bytes of {big} read for its date");
    }
}

/// Control for MUST (3): a picture whose details stand beyond the part read first is read on
/// (as Keep reads it), so a saved date there is still found to be only a saved date, and a real
/// date there is still a real one.
#[tokio::test]
async fn details_beyond_the_first_part_are_still_found() {
    let app = two("lk-date-beyond", jpeg(&halves(80, 60)), jpeg(&halves(72, 54))).await;
    let pad = 1 << 20;
    std::fs::write(app.store.full("ada/T/s.png"), png(&saved_tiff(SAVED_EXIF), pad)).unwrap();
    let r = row_for(&app, "ada/T/s.png", SAVED);
    assert_eq!(super::real_taken::saved_only(&app.store, &r), Some(true), "a saved date past the first part");
    assert!(super::real_taken::bytes_read(&app.store.root, "ada/T/s.png") > HEAD, "read on");
    std::fs::write(app.store.full("ada/T/t.png"), png(&exif_block(1, SAVED_EXIF, None), pad)).unwrap();
    let r = row_for(&app, "ada/T/t.png", SAVED);
    assert_eq!(super::real_taken::saved_only(&app.store, &r), Some(false), "a real date past the first part");
    // A small picture is read whole by the first read: never read twice.
    let small = png(&saved_tiff(SAVED_EXIF), 0);
    std::fs::write(app.store.full("ada/T/u.png"), &small).unwrap();
    let r = row_for(&app, "ada/T/u.png", SAVED);
    assert_eq!(super::real_taken::saved_only(&app.store, &r), Some(true), "a saved date only");
    assert_eq!(super::real_taken::bytes_read(&app.store.root, "ada/T/u.png"), small.len() as u64, "read once, whole");
}

/// The cost of the date read for a group of 60 big pictures that are not JPEGs: 30 RAW (TIFF)
/// and 30 PNG files of 25 MB each, details at their start (hard links to two files, so only the
/// opening and the reads are measured), with nothing kept (cold). A timing test: by hand only.
#[tokio::test]
#[ignore]
async fn measure_the_date_read_of_60_raw_and_png_files() {
    const N: usize = 60;
    let app = two("lk-date-measure-raw", jpeg(&halves(80, 60)), jpeg(&halves(72, 54))).await;
    let size = 25 << 20;
    let mut png = png(&exif_block(1, OLD_EXIF, None), 0);
    png.resize(size, 0);
    std::fs::write(app.store.full("ada/T/big.dng"), raw(OLD_EXIF, size)).unwrap();
    std::fs::write(app.store.full("ada/T/big.png"), png).unwrap();
    let rows: Vec<_> = (0..N)
        .map(|i| {
            let ext = if i % 2 == 0 { "dng" } else { "png" };
            let path = format!("ada/T/m{i}.{ext}");
            std::fs::hard_link(app.store.full(&format!("ada/T/big.{ext}")), app.store.full(&path)).unwrap();
            row_for(&app, &path, OLD)
        })
        .collect();
    let t = std::time::Instant::now();
    let n = rows.iter().filter(|r| super::real_taken::saved_only(&app.store, r) == Some(false)).count();
    let cold = t.elapsed();
    let bytes: u64 = rows.iter().map(|r| super::real_taken::bytes_read(&app.store.root, &r.path)).sum();
    println!("MEASURE {N} RAW+PNG files of 25 MB: cold {cold:?}, {bytes} bytes read");
    assert_eq!(n, N, "every file a real taken date");
}
