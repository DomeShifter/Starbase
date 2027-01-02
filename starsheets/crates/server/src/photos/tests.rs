//! Photos: decoding with limits, orientation, EXIF, the service's index and thumbnails, and the
//! routes' access checks. Pictures are made here, a few pixels each.

use std::collections::HashMap;
use std::io::Cursor;
use std::time::{Duration, Instant};

use super::decode::{self, LIMITS, Meta};
use super::index::State;
use super::testkit::settle;
use super::*;

static LAGGING: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);

/// Tests that need the index to lag behind the disk (another app wrote a file, the scanner has not
/// read it yet): from now on the scanner leaves what the file watcher saw under `root` unread.
/// Without it the watcher caught the edit within ~2 s and, when test runs shared the machine,
/// before the test's next request (r887c/r887d p4 flaked on main too, 12 Dec).
pub(super) fn hold_index_lag(root: &Path) {
    LAGGING.lock().unwrap_or_else(|e| e.into_inner()).insert(root.to_path_buf());
}

/// Roots whose scans stand still between their walk and applying it (card 335), so a test can look
/// at a scan that is provably running. A scan waits at most `PAUSE_MAX` for it: a test that forgets
/// to let go makes a slow test, never a hang.
static PAUSED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> = std::sync::LazyLock::new(Default::default);
const PAUSE_MAX: Duration = Duration::from_secs(10);

pub(super) fn pause_scans(root: &Path) {
    PAUSED.lock().unwrap_or_else(|e| e.into_inner()).insert(root.to_path_buf());
}

pub(super) fn resume_scans(root: &Path) {
    PAUSED.lock().unwrap_or_else(|e| e.into_inner()).remove(root);
}

/// Called by every scan (any thread) before it applies its changes.
pub(super) fn wait_while_paused(root: &Path) {
    let t = Instant::now();
    while PAUSED.lock().unwrap_or_else(|e| e.into_inner()).contains(root) && t.elapsed() < PAUSE_MAX {
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn lagging(root: &Path) -> bool {
    LAGGING.lock().unwrap_or_else(|e| e.into_inner()).contains(root)
}

pub(super) fn tmp(what: &str) -> PathBuf {
    // Card 380: deleted when the test ends.
    crate::testapp::temp_folder(&format!("starbase-photos-{what}"))
}

/// A picture `w` × `h`: the left half red, the right half blue.
pub(super) fn halves(w: u32, h: u32) -> image::RgbImage {
    image::RgbImage::from_fn(w, h, |x, _| if x < w / 2 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) })
}

pub(super) fn jpeg(img: &image::RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95).encode_image(img).unwrap();
    out
}

pub(super) fn encoded(img: &image::DynamicImage, f: image::ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, f).unwrap();
    out.into_inner()
}

/// A big-endian TIFF/EXIF block with orientation, camera, date (in the EXIF sub-IFD) and GPS.
/// Degrees, minutes, seconds.
pub(super) type Dms = (u32, u32, u32);

pub(super) fn exif_block(orientation: u16, date: &str, gps: Option<(Dms, char, Dms, char)>) -> Vec<u8> {
    // Entries: (tag, type, count, value bytes); values over 4 bytes go after the IFDs.
    type Entry = (u16, u16, u32, Vec<u8>);
    fn ifd(entries: &[Entry], start: u32, data: &mut Vec<u8>, data_at: u32) -> Vec<u8> {
        let mut out = (entries.len() as u16).to_be_bytes().to_vec();
        for (tag, ty, count, val) in entries {
            out.extend(tag.to_be_bytes());
            out.extend(ty.to_be_bytes());
            out.extend(count.to_be_bytes());
            if val.len() <= 4 {
                let mut v = val.clone();
                v.resize(4, 0);
                out.extend(v);
            } else {
                out.extend((data_at + data.len() as u32).to_be_bytes());
                data.extend(val);
                if data.len() % 2 == 1 {
                    data.push(0);
                }
            }
        }
        out.extend(0u32.to_be_bytes());
        let _ = start;
        out
    }
    let ascii = |s: &str| {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        v
    };
    let rat = |(a, b, c): (u32, u32, u32)| [a, 1, b, 1, c, 1].iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
    let size = |e: &[Entry]| 2 + 12 * e.len() as u32 + 4;
    // Layout: header(8) | IFD0 | ExifIFD | GPS IFD | data
    let n0 = 5 + u32::from(gps.is_some());
    let ifd0_at = 8;
    let exif_at = ifd0_at + 2 + 12 * n0 + 4;
    let exif_entries: Vec<Entry> = vec![(0x9003, 2, ascii(date).len() as u32, ascii(date)), (0x9011, 2, 7, ascii("+01:00"))];
    let gps_at = exif_at + size(&exif_entries);
    let gps_entries: Vec<Entry> = match gps {
        Some((lat, ns, lon, ew)) => {
            vec![(0x0001, 2, 2, ascii(&ns.to_string())), (0x0002, 5, 3, rat(lat)), (0x0003, 2, 2, ascii(&ew.to_string())), (0x0004, 5, 3, rat(lon))]
        }
        None => vec![],
    };
    let data_at = gps_at + if gps.is_some() { size(&gps_entries) } else { 0 };
    let mut ifd0: Vec<Entry> = vec![
        (0x010F, 2, 6, ascii("Canon")),
        (0x0110, 2, 9, ascii("EOS R6 2")),
        (0x0112, 3, 1, orientation.to_be_bytes().to_vec()),
        (0x0132, 2, 20, ascii("2000:01:01 00:00:00")),
        (0x8769, 4, 1, exif_at.to_be_bytes().to_vec()),
    ];
    if gps.is_some() {
        ifd0.push((0x8825, 4, 1, gps_at.to_be_bytes().to_vec()));
    }
    let mut data = Vec::new();
    let mut out = b"MM\x00\x2a\x00\x00\x00\x08".to_vec();
    out.extend(ifd(&ifd0, ifd0_at, &mut data, data_at));
    out.extend(ifd(&exif_entries, exif_at, &mut data, data_at));
    if gps.is_some() {
        out.extend(ifd(&gps_entries, gps_at, &mut data, data_at));
    }
    assert_eq!(out.len() as u32, data_at);
    out.extend(data);
    out
}

/// `jpeg` with an EXIF (APP1) segment put right after its start marker.
pub(super) fn with_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
    let mut seg = b"Exif\x00\x00".to_vec();
    seg.extend(tiff);
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(((seg.len() + 2) as u16).to_be_bytes());
    out.extend(seg);
    out.extend(&jpeg[2..]);
    out
}

fn decoded(t: &decode::Thumb) -> image::RgbImage {
    image::load_from_memory(&t.bytes).unwrap().into_rgb8()
}

#[test]
fn thumbnails_are_made_small_and_never_enlarged() {
    let made = decode::make(&jpeg(&halves(3000, 2000)), &LIMITS).unwrap();
    let sizes: Vec<(u32, u32, u32)> = made.thumbs.iter().map(|t| (t.size, decoded(t).width(), decoded(t).height())).collect();
    assert_eq!(sizes, vec![(256, 256, 171), (1024, 1024, 683)]);
    assert!(made.thumbs.iter().all(|t| t.ext == "jpg" && t.bytes.starts_with(&[0xFF, 0xD8])));
    assert_eq!((made.meta.width, made.meta.height, made.meta.orientation), (3000, 2000, 1));
    let small = decode::make(&jpeg(&halves(40, 20)), &LIMITS).unwrap();
    assert!(small.thumbs.iter().all(|t| decoded(t).dimensions() == (40, 20)), "a small picture stays its size");
}

#[test]
fn every_format_and_transparency() {
    let rgb = image::DynamicImage::ImageRgb8(halves(64, 32));
    for f in [image::ImageFormat::Png, image::ImageFormat::Gif, image::ImageFormat::WebP] {
        let made = decode::make(&encoded(&rgb, f), &LIMITS).unwrap_or_else(|e| panic!("{f:?}: {e}"));
        assert_eq!((made.meta.width, made.meta.height), (64, 32), "{f:?}");
        let px = decoded(&made.thumbs[0]);
        assert!(px.get_pixel(2, 16)[0] > 200 && px.get_pixel(60, 16)[2] > 200, "{f:?}: red left, blue right");
    }
    let clear = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(10, 10, image::Rgba([0, 255, 0, 0])));
    let made = decode::make(&encoded(&clear, image::ImageFormat::Png), &LIMITS).unwrap();
    assert!(made.thumbs.iter().all(|t| t.ext == "png"), "transparency kept: PNG thumbnails");
    // The format comes from the bytes: a PNG named .jpg is still read; text is refused.
    assert!(decode::make(b"<svg xmlns='http://www.w3.org/2000/svg'/>", &LIMITS).unwrap_err().contains("not a JPEG"));
    assert!(decode::make_guarded(b"\xFF\xD8\xFF\xE0 garbage that is not a jpeg at all", &LIMITS, None).is_err());
}

#[test]
fn orientation_is_applied() {
    // Stored 40 × 20 (red left, blue right); EXIF 6 = turn a quarter clockwise to show.
    let pic = with_exif(&jpeg(&halves(40, 20)), &exif_block(6, "2024:07:14 18:30:05", None));
    let made = decode::make(&pic, &LIMITS).unwrap();
    assert_eq!((made.meta.width, made.meta.height, made.meta.orientation), (20, 40, 6));
    let t = decoded(&made.thumbs[0]);
    assert_eq!(t.dimensions(), (20, 40));
    assert!(t.get_pixel(10, 3)[0] > 200 && t.get_pixel(10, 3)[2] < 60, "the left side is now at the top: {:?}", t.get_pixel(10, 3));
    assert!(t.get_pixel(10, 36)[2] > 200, "the right side at the bottom");
    // All eight, on a 3 × 2 picture of numbers.
    let buf: Vec<u8> = (1..=6).collect();
    let want: [(&[u8], u32, u32); 8] = [
        (&[1, 2, 3, 4, 5, 6], 3, 2),
        (&[3, 2, 1, 6, 5, 4], 3, 2),
        (&[6, 5, 4, 3, 2, 1], 3, 2),
        (&[4, 5, 6, 1, 2, 3], 3, 2),
        (&[1, 4, 2, 5, 3, 6], 2, 3),
        (&[4, 1, 5, 2, 6, 3], 2, 3),
        (&[6, 3, 5, 2, 4, 1], 2, 3),
        (&[3, 6, 2, 5, 1, 4], 2, 3),
    ];
    for (o, (px, w, h)) in want.iter().enumerate() {
        assert_eq!(decode::orient(&buf, 3, 2, 1, o as u16 + 1), (px.to_vec(), *w, *h), "orientation {}", o + 1);
    }
}

#[test]
fn exif_date_camera_and_place() {
    let pic = with_exif(&jpeg(&halves(8, 8)), &exif_block(1, "2024:07:14 18:30:05", Some(((51, 30, 36), 'N', (0, 7, 12), 'W'))));
    let m = decode::exif_meta(&pic);
    assert_eq!(m.taken.as_deref(), Some("2024-07-14T18:30:05+01:00"), "the original date, with its zone");
    assert_eq!((m.make.as_deref(), m.model.as_deref()), (Some("Canon"), Some("EOS R6 2")));
    assert!((m.lat.unwrap() - 51.51).abs() < 1e-9 && (m.lon.unwrap() + 0.12).abs() < 1e-9, "{:?} {:?}", m.lat, m.lon);
    assert_eq!(decode::exif_meta(&jpeg(&halves(8, 8))), Meta { orientation: 1, ..Meta::default() }, "no EXIF: defaults");
}

#[test]
fn decompression_bombs_are_refused_before_decoding() {
    // A real PNG of 30000 × 30000 one-bit pixels: about 110 KB on disk, 900 million pixels.
    let mut png = Vec::new();
    {
        let mut e = png::Encoder::new(&mut png, 30_000, 30_000);
        e.set_color(png::ColorType::Grayscale);
        e.set_depth(png::BitDepth::One);
        e.set_compression(png::Compression::Fast);
        let mut w = e.write_header().unwrap();
        let row = vec![0u8; 30_000 / 8];
        let mut s = w.stream_writer().unwrap();
        for _ in 0..30_000 {
            std::io::Write::write_all(&mut s, &row).unwrap();
        }
        s.finish().unwrap();
    }
    assert!(png.len() < 2_000_000, "{} bytes", png.len());
    let t = Instant::now();
    let e = decode::make_guarded(&png, &LIMITS, None).err().unwrap();
    assert!(e.contains("too big"), "{e}");
    assert!(t.elapsed() < Duration::from_millis(500), "refused from the header, not decoded: {:?}", t.elapsed());
    // A long thin one (under the pixel limit, over the side limit) and a JPEG claiming 60000².
    let thin = encoded(&image::DynamicImage::ImageLuma8(image::GrayImage::new(40_000, 1)), image::ImageFormat::Png);
    assert!(decode::make(&thin, &LIMITS).unwrap_err().contains("too big"));
    let mut big = jpeg(&halves(16, 16));
    let sof = big.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    big[sof + 5..sof + 9].copy_from_slice(&[0xEA, 0x60, 0xEA, 0x60]);
    assert!(decode::make_guarded(&big, &LIMITS, None).unwrap_err().contains("too big"));
    // Tighter limits are honoured.
    let tight = decode::Limits { max_pixels: 100, max_pixels_jpeg: 100, ..LIMITS };
    assert!(decode::make(&jpeg(&halves(11, 10)), &tight).unwrap_err().contains("too big"));
}

#[test]
fn a_child_that_hangs_or_crashes_is_one_failed_picture() {
    let t = Instant::now();
    let mut sleep = std::process::Command::new("sleep");
    sleep.arg("30");
    let e = decode::run_child(sleep, decode::Input::Bytes(b"x".to_vec()), Duration::from_millis(300)).err().unwrap();
    assert!(e.contains("stopped"), "{e}");
    assert!(t.elapsed() < Duration::from_secs(5), "killed, not waited for");
    let mut crash = std::process::Command::new("sh");
    crash.args(["-c", "ulimit -c 0; kill -SEGV $$"]);
    let e = decode::run_child(crash, decode::Input::Bytes(b"x".to_vec()), Duration::from_secs(5)).err().unwrap();
    assert!(e.contains("signal"), "{e}");
    let mut nonsense = std::process::Command::new("echo");
    nonsense.arg("{not json");
    assert!(decode::run_child(nonsense, decode::Input::Bytes(Vec::new()), Duration::from_secs(5)).is_err());
}

fn config(workers: usize, watch: bool) -> Config {
    Config { workers, child_memory: decode::CHILD_MEMORY, rescan: Some(86_400), cache: None, cache_cap: 1 << 30, watch }
}

/// A scan of everything Photos is on for, through the scanner thread, waited for.
pub(super) fn rescan(svc: &Photos) {
    let t = svc.request_scan("", true, true);
    assert!(svc.wait_scan(t, Duration::from_secs(30)), "scan didn't finish");
}

/// A store with pictures, Photos on for ann/Trip and bob: (store, service).
pub(super) fn with_pictures() -> (Store, Arc<Photos>) {
    let root = tmp("store");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    let put = |p: &str, b: &[u8]| {
        let f = s.full(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, b).unwrap();
    };
    put("ann/Trip/beach.jpg", &with_exif(&jpeg(&halves(1600, 1200)), &exif_block(1, "2024:07:14 18:30:05", None)));
    put("ann/Trip/sunset.JPG", &with_exif(&jpeg(&halves(800, 600)), &exif_block(8, "2023:01:02 03:04:05", None)));
    put("ann/Trip/map.png", &encoded(&image::DynamicImage::ImageRgb8(halves(300, 200)), image::ImageFormat::Png));
    put("ann/Trip/iphone.heic", b"not decoded yet");
    put("ann/Trip/broken.jpg", b"\xFF\xD8\xFF\xE0 this is not really a jpeg");
    put("ann/Trip/clip.mp4", b"\0\0\0\x08free");
    put("ann/Trip/notes.txt", b"not a picture");
    put("ann/Trip/.hidden.jpg", &jpeg(&halves(8, 8)));
    put("ann/Private/me.jpg", &jpeg(&halves(8, 8)));
    put("ann/.bin/old.jpg", &jpeg(&halves(8, 8)));
    put("bob/me.gif", &encoded(&image::DynamicImage::ImageRgb8(halves(30, 30)), image::ImageFormat::Gif));
    std::os::unix::fs::symlink(s.full("bob/me.gif"), s.full("ann/Trip/link.gif")).unwrap();
    std::os::unix::fs::symlink(s.full("ann/Private"), s.full("ann/Trip/linked-folder")).unwrap();
    let svc = Photos::start(&s, config(2, false)).unwrap();
    (s, svc)
}

#[test]
fn scanner_reconciles_an_enabled_parent_with_the_selected_library() {
    let (store, svc) = with_pictures();
    let ann = crate::auth::add_hashed(&store, "ann", "Ann", String::new()).unwrap();
    svc.enable("ann", "ann").unwrap();
    rescan(&svc);
    assert!(!svc.rows("ann/Private", true).is_empty());
    crate::mounts::set_roots(&store, &ann, None, Some(crate::mounts::PhotosChoice::Folder("Trip".into()))).unwrap();
    rescan(&svc);
    assert!(!svc.rows("ann/Trip", true).is_empty());
    // Out of the library, but the rows stay (hidden), so a folder added back finds them again.
    assert!(!svc.rows("ann/Private", true).is_empty());
    svc.stop();
}

/// Card 221: pictures the scan found just before their folder left the library are hidden, not
/// "waiting" for ever (the workers skip them on purpose), and are read once the folder is back.
#[test]
fn pictures_outside_the_library_are_hidden_not_stuck_and_read_when_back() {
    let (store, svc) = with_pictures();
    let ann = crate::auth::add_hashed(&store, "ann", "Ann", String::new()).unwrap();
    let library = |folder: &str| crate::mounts::set_roots(&store, &ann, None, Some(crate::mounts::PhotosChoice::Folder(folder.into()))).unwrap();
    library("Trip");
    svc.enable("ann", "ann").unwrap();
    rescan(&svc);
    settle(&svc);
    let path = "ann/Later/late.jpg";
    std::fs::create_dir_all(store.full("ann/Later")).unwrap();
    std::fs::write(store.full(path), jpeg(&halves(40, 30))).unwrap();
    let m = std::fs::metadata(store.full(path)).unwrap();
    assert!(svc.db().found(path, m.len(), mtime_ns(&m), "image/jpeg", true).unwrap());
    svc.enqueue(vec![path.to_string()], false);
    settle(&svc);
    assert_eq!(svc.row(path).unwrap().state, State::Pending, "outside the library: not read");
    let st = svc.status();
    assert_eq!(st["pictures"]["pending"], 0, "{st}");
    assert_eq!(st["pictures"]["hidden"], 1, "{st}");
    library("Later");
    rescan(&svc);
    settle(&svc);
    assert_eq!(svc.row(path).unwrap().state, State::Ready);
    assert_eq!(svc.status()["pictures"]["hidden"], 0);
    svc.stop();
}

/// Card 221: a picture whose file couldn't be read gets an error (not "not read yet" for ever),
/// and is tried again at the next start.
#[test]
fn unreadable_pictures_are_tried_again_at_start() {
    let ix = index::Index::open(&tmp("unreadable").join("index.sqlite")).unwrap();
    assert!(ix.found("a/x.jpg", 5, 7, "image/jpeg", true).unwrap());
    ix.failed("a/x.jpg", 5, 7, None, index::UNREADABLE, decode::RENDER).unwrap();
    ix.found("a/y.jpg", 5, 7, "image/jpeg", true).unwrap();
    ix.failed("a/y.jpg", 5, 7, None, "not a picture", decode::RENDER).unwrap();
    assert_eq!(ix.counts().unwrap(), [0, 0, 2, 0]);
    assert_eq!(ix.retry_unreadable().unwrap(), 1);
    assert_eq!(ix.pending().unwrap(), vec!["a/x.jpg".to_string()]);
}

/// A picture whose reader was ended from outside (the machine was short of memory) is tried again at the
/// next start; one that ran into its own limits is not. The words are the ones older servers wrote too.
#[test]
fn a_picture_whose_reader_was_ended_is_tried_again_at_start() {
    let ix = index::Index::open(&tmp("ended").join("index.sqlite")).unwrap();
    let stopped = |signal: u32| format!("the picture reader stopped (signal {signal}: out of memory or time, or a crash)");
    for (name, why) in [("ended", stopped(9)), ("memory", stopped(6)), ("cpu", stopped(24)), ("late", "took over 60 s: stopped".into())] {
        let path = format!("a/{name}.jpg");
        ix.found(&path, 5, 7, "image/jpeg", true).unwrap();
        ix.failed(&path, 5, 7, None, &why, decode::RENDER).unwrap();
    }
    ix.retry_unreadable().unwrap();
    assert_eq!(ix.pending().unwrap(), vec!["a/ended.jpg".to_string()]);
    // One that ends its reader every time: three more tries in all, however often the server starts.
    let starts = |ix: &index::Index| {
        let mut tries = 0;
        for _ in 0..10 {
            ix.retry_unreadable().unwrap();
            if !ix.pending().unwrap().is_empty() {
                tries += 1;
                ix.failed("a/ended.jpg", 5, 7, None, &stopped(9), decode::RENDER).unwrap();
            }
        }
        tries
    };
    assert_eq!(starts(&ix), 3, "the first of them was already waiting");
    // The file changed: counted from the beginning.
    ix.found("a/ended.jpg", 6, 8, "image/jpeg", true).unwrap();
    ix.failed("a/ended.jpg", 6, 8, None, &stopped(9), decode::RENDER).unwrap();
    ix.retry_unreadable().unwrap();
    assert_eq!(ix.pending().unwrap().len(), 1);
}

/// Ended from outside and stopped by a limit of its own are two answers.
#[test]
fn a_reader_ended_from_outside_is_told_apart() {
    let by = |signal: &str| {
        let mut sh = std::process::Command::new("/bin/sh");
        sh.args(["-c", &format!("kill -{signal} $$")]);
        decode::run_child(sh, decode::Input::Bytes(Vec::new()), Duration::from_secs(20)).err().unwrap()
    };
    assert_eq!(by("KILL"), decode::ENDED);
    assert!(by("ABRT").contains("signal 6") && by("XCPU").contains("signal 24"));
}

/// #146: a folder inside an assigned mount, listed as a second Photos folder next to one that
/// was switched on before, is scanned too (it used to stay empty: only switched-on folders were
/// walked, and listing a folder never switched it on).
#[test]
fn a_listed_photos_folder_inside_an_assigned_mount_is_scanned() {
    use crate::mounts::{self, Kind};
    let (store, svc) = with_pictures();
    let ann = crate::auth::add_hashed(&store, "ann", "Ann", String::new()).unwrap();
    let key = mounts::account_key(&store, &ann).unwrap();
    std::fs::create_dir_all(store.meta()).unwrap();
    std::fs::write(store.meta().join("mounts.json"), serde_json::json!({ (key.as_str()): { "media": "ann/starbase-mounts/Media" } }).to_string())
        .unwrap();
    for name in ["one.jpg", "two.jpg", "three.jpg"] {
        let f = store.full(&format!("ann/starbase-mounts/Media/Images/Sub/{name}"));
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, jpeg(&halves(16, 12))).unwrap();
    }
    mounts::fake_mount(&store, "ann/starbase-mounts/Media");
    // Like the account on the live server: Photos switched on for one folder, listed first ...
    svc.enable("ann/Trip", "ann").unwrap();
    mounts::set_photos_mode(&store, &ann, mounts::PhotosMode::Only).unwrap();
    mounts::add_path(&store, &ann, Kind::PhotosOnly, "ann/Trip", "").unwrap();
    // ... then a folder inside the mount added as the second Photos folder.
    mounts::add_path(&store, &ann, Kind::Photos, "ann/starbase-mounts/Media/Images/Sub", "").unwrap();
    rescan(&svc);
    assert_eq!(svc.rows("ann/starbase-mounts/Media/Images/Sub", true).len(), 3, "folders on: {:?}", svc.db().enabled());
    assert!(!svc.rows("ann/Trip", true).is_empty());
    // Not listed: the rest of the mount stays out.
    std::fs::write(store.full("ann/starbase-mounts/Media/loose.jpg"), jpeg(&halves(8, 8))).unwrap();
    rescan(&svc);
    assert!(svc.rows("ann/starbase-mounts/Media", false).is_empty());
    svc.stop();
}

/// #365 (real input 2026-11-30): a server folder in ann's space given to bob as "Can view",
/// never listed by ann herself, is scanned once bob lists it in his Photos settings (the
/// scanner used to read only the owner's library, so bob saw no pictures). Ann's own Photos
/// settings stay as they were.
#[test]
fn a_can_view_server_folder_only_the_viewer_listed_is_scanned() {
    use crate::mounts::{self, Kind};
    let (store, svc) = with_pictures();
    let ann = crate::auth::add_hashed(&store, "ann", "Ann", String::new()).unwrap();
    // A new account starts without a folder (kept_by_name.rs).
    std::fs::remove_dir_all(store.full("bob")).unwrap();
    let bob = crate::auth::add_hashed(&store, "bob", "Bob", String::new()).unwrap();
    let root = "ann/starbase-mounts/Media";
    for name in ["one.jpg", "two.jpg"] {
        let f = store.full(&format!("{root}/Pics/{name}"));
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, jpeg(&halves(16, 12))).unwrap();
    }
    mounts::fake_mount(&store, root);
    let ann_before = format!("{:?}", mounts::library_paths(&store, &ann, Kind::Photos).unwrap());
    let given = mounts::give_folder(&store, root, "view", "ann", Some("bob")).unwrap();
    assert_eq!(given.viewers, vec!["bob".to_string()]);
    mounts::add_path(&store, &bob, Kind::Photos, &format!("{root}/Pics"), "").unwrap();
    let t = svc.request_scan("bob", true, true);
    assert!(svc.wait_scan(t, Duration::from_secs(30)), "scan didn't finish");
    assert_eq!(svc.rows(&format!("{root}/Pics"), true).len(), 2, "folders on: {:?}", svc.db().enabled());
    rescan(&svc);
    assert_eq!(svc.rows(&format!("{root}/Pics"), true).len(), 2, "a full rescan keeps them");
    assert_eq!(format!("{:?}", mounts::library_paths(&store, &ann, Kind::Photos).unwrap()), ann_before, "ann's Photos settings unchanged");
    svc.stop();
}

/// #146 (verify run 2026-11-30): a Photos folder added in Settings is scanned by the scan the
/// add asks for (`request_scan(<account>)`, as the library-paths route does), not only by the
/// hourly full rescan an hour later.
#[test]
fn a_photos_folder_added_in_settings_is_scanned_by_the_scan_the_add_asks_for() {
    // Photos listed as one folder first, and as the whole account (the default) first.
    added_folder_is_scanned_at_once(true);
    added_folder_is_scanned_at_once(false);
}

fn added_folder_is_scanned_at_once(trip_first: bool) {
    use crate::mounts::{self, Kind};
    let (store, svc) = with_pictures();
    let ann = crate::auth::add_hashed(&store, "ann", "Ann", String::new()).unwrap();
    let key = mounts::account_key(&store, &ann).unwrap();
    std::fs::create_dir_all(store.meta()).unwrap();
    std::fs::write(store.meta().join("mounts.json"), serde_json::json!({ (key.as_str()): { "media": "ann/starbase-mounts/Media" } }).to_string())
        .unwrap();
    for name in ["one.jpg", "two.jpg"] {
        let f = store.full(&format!("ann/starbase-mounts/Media/Images/Sub/{name}"));
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, jpeg(&halves(16, 12))).unwrap();
    }
    mounts::fake_mount(&store, "ann/starbase-mounts/Media");
    if trip_first {
        mounts::set_photos_mode(&store, &ann, mounts::PhotosMode::Only).unwrap();
        mounts::add_path(&store, &ann, Kind::PhotosOnly, "ann/Trip", "").unwrap();
    } else {
        svc.enable("ann", "ann").unwrap();
    }
    rescan(&svc);
    assert!(svc.rows("ann/starbase-mounts/Media/Images/Sub", true).is_empty(), "not listed yet ({trip_first})");
    // Add, then exactly the scan the route asks for.
    mounts::add_path(&store, &ann, Kind::Photos, "ann/starbase-mounts/Media/Images/Sub", "").unwrap();
    let t = svc.request_scan("ann", true, true);
    assert!(svc.wait_scan(t, Duration::from_secs(30)), "scan didn't finish");
    assert_eq!(svc.rows("ann/starbase-mounts/Media/Images/Sub", true).len(), 2, "trip_first {trip_first}, folders on: {:?}", svc.db().enabled());
    svc.stop();
}

#[test]
fn nothing_is_indexed_until_photos_is_turned_on() {
    let (s, svc) = with_pictures();
    rescan(&svc);
    assert!(svc.rows("", true).is_empty(), "off by default: nothing read");
    assert!(!svc.covers("ann/Trip") && !svc.hurry("ann/Trip/beach.jpg"));
    svc.enable("ann/Trip", "ann").unwrap();
    rescan(&svc);
    settle(&svc);
    assert!(svc.covers("ann/Trip/Day 2/x.jpg"), "a folder inside is covered too");
    assert!(svc.rows("ann/Private", true).is_empty(), "other folders stay out");
    assert_eq!(svc.status()["folders"], json!(["ann/Trip"]));
    svc.stop();
    let _ = std::fs::remove_dir_all(&s.root);
}

#[test]
fn the_index_and_thumbnails_of_a_store() {
    let (s, svc) = with_pictures();
    svc.enable("ann/Trip", "ann").unwrap();
    svc.enable("bob", "bob").unwrap();
    rescan(&svc);
    settle(&svc);
    let rows: HashMap<String, index::Row> = svc.rows("", true).into_iter().map(|r| (r.path.clone(), r)).collect();
    let mut paths: Vec<&str> = rows.keys().map(String::as_str).collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            "ann/Trip/beach.jpg",
            "ann/Trip/broken.jpg",
            "ann/Trip/clip.mp4",
            "ann/Trip/iphone.heic",
            "ann/Trip/map.png",
            "ann/Trip/sunset.JPG",
            "bob/me.gif"
        ],
        "no hidden files, bins, text, anything through a link, or folders Photos is off for"
    );
    let beach = &rows["ann/Trip/beach.jpg"];
    assert_eq!((beach.state, beach.meta.width, beach.meta.taken.as_deref()), (State::Ready, 1600, Some("2024-07-14T18:30:05+01:00")));
    assert_eq!(rows["ann/Trip/sunset.JPG"].meta.orientation, 8);
    assert_eq!((rows["ann/Trip/sunset.JPG"].meta.width, rows["ann/Trip/sunset.JPG"].meta.height), (600, 800));
    assert_eq!(rows["ann/Trip/iphone.heic"].state, State::Unsupported);
    assert_eq!((rows["ann/Trip/clip.mp4"].state, rows["ann/Trip/clip.mp4"].media.as_str()), (State::Unsupported, "video/mp4"), "videos are listed");
    assert_eq!(rows["ann/Trip/broken.jpg"].state, State::Failed);
    assert!(rows["ann/Trip/broken.jpg"].error.is_some());
    for p in ["ann/Trip/beach.jpg", "ann/Trip/map.png", "bob/me.gif"] {
        let hash = rows[p].hash.as_deref().unwrap();
        for size in decode::SIZES {
            let (file, _) = svc.thumb_file(hash, size).unwrap_or_else(|| panic!("{p} {size}"));
            assert!(file.starts_with(s.meta()), "kept beside the server's state, never in people's folders");
            let img = image::open(&file).unwrap();
            assert!(img.width().max(img.height()) <= size);
        }
    }
    assert!(
        !s.full("ann/Trip").read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("256")),
        "nothing written into the folder"
    );
    // A rename keeps the row (and its id); a copy reuses the thumbnails; a change is read again.
    let id = beach.id;
    std::fs::rename(s.full("ann/Trip/beach.jpg"), s.full("ann/Trip/beach 2024.jpg")).unwrap();
    std::fs::copy(s.full("ann/Trip/map.png"), s.full("ann/Trip/map copy.png")).unwrap();
    let made_before = svc.made.load(Ordering::Relaxed);
    rescan(&svc);
    settle(&svc);
    let moved = svc.row("ann/Trip/beach 2024.jpg").unwrap();
    assert_eq!((moved.id, moved.state), (id, State::Ready), "renamed: same row");
    assert_eq!(svc.row("ann/Trip/map copy.png").unwrap().state, State::Ready);
    assert_eq!(svc.made.load(Ordering::Relaxed), made_before, "nothing decoded again");
    std::fs::write(s.full("ann/Trip/map.png"), encoded(&image::DynamicImage::ImageRgb8(halves(50, 40)), image::ImageFormat::Png)).unwrap();
    let t = svc.look_at("ann/Trip", false).unwrap();
    assert!(svc.wait_scan(t, Duration::from_secs(10)));
    settle(&svc);
    assert_eq!(svc.row("ann/Trip/map.png").unwrap().meta.width, 50, "changed: read again");
    // A deleted picture leaves the index, and its thumbnails go at once.
    let gif = rows["bob/me.gif"].hash.clone().unwrap();
    std::fs::remove_file(s.full("bob/me.gif")).unwrap();
    rescan(&svc);
    assert!(svc.row("bob/me.gif").is_none(), "deleted: gone from the index");
    assert!(svc.thumb_file(&gif, 256).is_none(), "and its thumbnails");
    // Turned off: the folder's pictures and their thumbnails are forgotten.
    let sunset = rows["ann/Trip/sunset.JPG"].hash.clone().unwrap();
    assert!(!svc.disable("ann/Trip").unwrap());
    assert!(svc.rows("ann", true).is_empty() && svc.thumb_file(&sunset, 1024).is_none());
    assert_eq!(svc.status()["pictures"]["unsupported"], 0);
    svc.stop();
    let _ = std::fs::remove_dir_all(&s.root);
}

#[test]
fn the_cache_keeps_to_its_size() {
    let (s, svc) = with_pictures();
    svc.enable("ann/Trip", "ann").unwrap();
    rescan(&svc);
    settle(&svc);
    svc.clear_unused();
    let full = svc.cache_bytes.load(Ordering::Relaxed);
    assert!(full > 0, "the cache's size is counted");
    // A cap below what is there: the least recently shown go, down to 90% of the cap.
    let small = Photos { cfg: Config { cache_cap: full / 2, ..svc.cfg.clone() }, ..clone_for_test(&svc) };
    small.clear_unused();
    assert!(small.cache_bytes.load(Ordering::Relaxed) <= full / 2, "{} of {full}", small.cache_bytes.load(Ordering::Relaxed));
    svc.stop();
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A second service over the same store and cache, without threads (for a different setting).
fn clone_for_test(p: &Photos) -> Photos {
    Photos {
        store: Store { root: p.store.root.clone(), keep: 3, spaces: p.store.spaces },
        cache: p.cache.clone(),
        journal: library::Journal::new(),
        db: Mutex::new(Index::open(&tmp("other-index").join("i.sqlite")).unwrap()),
        queue: Mutex::default(),
        wake: Condvar::new(),
        cfg: p.cfg.clone(),
        network: false,
        enabled: Mutex::default(),
        scans: Mutex::default(),
        scans_wake: Condvar::new(),
        watching: Mutex::new(String::new()),
        watcher: Mutex::new(None),
        dirty: Mutex::default(),
        looked: Mutex::default(),
        scan_now: Mutex::default(),
        marks_tries: Mutex::default(),
        lookalike_steps: Mutex::new(()),
        last_scan: Mutex::new(None),
        sure: Mutex::default(),
        scanning: AtomicBool::new(false),
        scans_running: AtomicUsize::new(0),
        scans_finished: AtomicU64::new(1),
        mount_ids_at: AtomicU64::new(0),
        made: AtomicU64::new(0),
        cache_bytes: AtomicU64::new(0),
        screen_jpeg_bytes: AtomicU64::new(0),
        stop: AtomicBool::new(true),
        ml: super::ml::State::new(super::ml::MlConfig::from_env()),
        meta: p.meta.clone(),
        repaired: p.repaired,
        shared_dirs: Mutex::default(),
        share_sync: Mutex::default(),
    }
}

#[test]
fn workers_and_memory_fit_the_server() {
    let gb = 1024 * 1024 * 1024;
    assert_eq!(fit_memory(2, decode::CHILD_MEMORY, None), (2, decode::CHILD_MEMORY), "no limit: as asked");
    assert_eq!(fit_memory(2, decode::CHILD_MEMORY, Some(8 * gb)), (2, decode::CHILD_MEMORY), "plenty");
    assert_eq!(fit_memory(2, decode::CHILD_MEMORY, Some(2 * gb)), (2, 512 * 1024 * 1024), "less memory per child first");
    assert_eq!(fit_memory(4, decode::CHILD_MEMORY, Some(gb + gb / 2)), (1, decode::MIN_CHILD_MEMORY), "then fewer workers");
    assert_eq!(fit_memory(2, decode::CHILD_MEMORY, Some(gb / 4)), (1, decode::MIN_CHILD_MEMORY), "never below one");
}

#[test]
fn inotify_sees_a_new_picture() {
    let root = tmp("watch");
    let s = Store { root: root.clone(), keep: 3, spaces: false };
    std::fs::create_dir_all(s.full("Camera")).unwrap();
    std::fs::create_dir_all(s.full("Elsewhere")).unwrap();
    let svc = Photos::start(&s, config(1, true)).unwrap();
    svc.enable("Camera", "").unwrap();
    rescan(&svc);
    assert_eq!(svc.status()["watching"], "inotify");
    std::fs::write(s.full("Camera/new.jpg"), jpeg(&halves(20, 10))).unwrap();
    std::fs::write(s.full("Elsewhere/other.jpg"), jpeg(&halves(20, 10))).unwrap();
    let t = Instant::now();
    while svc.row("Camera/new.jpg").is_none_or(|r| r.state != State::Ready) {
        assert!(t.elapsed() < Duration::from_secs(15), "not seen");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(svc.row("Elsewhere/other.jpg").is_none(), "only folders Photos is on for");
    svc.stop();
    let _ = std::fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------- through the router

#[path = "albums_speed_tests.rs"]
mod albums_speed_tests;
#[path = "batch_lookup_tests.rs"]
mod batch_lookup_tests;
#[path = "choices_tests.rs"]
mod choices_tests;
#[path = "content_lookup_tests.rs"]
mod content_lookup_tests;
#[path = "key_index_tests.rs"]
mod key_index_tests;
#[path = "mapget_tests.rs"]
mod mapget_tests;
#[path = "maproute_tests.rs"]
pub(super) mod maproute_tests;
#[path = "watch_default_tests.rs"]
mod watch_default_tests;

#[path = "album_view_tests.rs"]
mod album_view_tests;
#[path = "albums_rows_read_tests.rs"]
mod albums_rows_read_tests;
#[path = "albums_tests.rs"]
mod albums_tests;
#[path = "allone_bytes_tests.rs"]
mod allone_bytes_tests;
#[path = "allone_copy_tests.rs"]
mod allone_copy_tests;
#[path = "b11_b13_tests.rs"]
mod b11_b13_tests;
#[path = "cache_fault_tests.rs"]
mod cache_fault_tests;
#[path = "counts_gen_tests.rs"]
mod counts_gen_tests;
#[path = "counts_roles_tests.rs"]
mod counts_roles_tests;
#[path = "counts_tests.rs"]
mod counts_tests;
#[path = "date_facts_tests.rs"]
mod date_facts_tests;
#[path = "decisions_move_tests.rs"]
mod decisions_move_tests;
#[path = "decisions_s3_tests.rs"]
mod decisions_s3_tests;
#[path = "decisions_s4_tests.rs"]
mod decisions_s4_tests;
#[path = "decisions_s5b_tests.rs"]
mod decisions_s5b_tests;
#[path = "decisions_s6a2_tests.rs"]
mod decisions_s6a2_tests;
#[path = "decisions_s6a_tests.rs"]
mod decisions_s6a_tests;
#[path = "decisions_s6b1_tests.rs"]
mod decisions_s6b1_tests;
#[path = "decisions_s6b3_tests.rs"]
mod decisions_s6b3_tests;
#[path = "decisions_s6b_tests.rs"]
mod decisions_s6b_tests;
#[path = "decisions_s6c_tests.rs"]
mod decisions_s6c_tests;
#[path = "decisions_s7_tests.rs"]
mod decisions_s7_tests;
#[path = "decisions_s7b_tests.rs"]
mod decisions_s7b_tests;
#[path = "describe_access_tests.rs"]
mod describe_access_tests;
#[path = "drive_faces_tests.rs"]
mod drive_faces_tests;
#[path = "drive_view_tests.rs"]
mod drive_view_tests;
#[path = "dups_keep_tests.rs"]
mod dups_keep_tests;
#[path = "dups_page_tests.rs"]
mod dups_page_tests;
#[path = "dups_tests.rs"]
mod dups_tests;
#[path = "edits_tests.rs"]
mod edits_tests;
#[path = "exact_v3_tests.rs"]
mod exact_v3_tests;
#[path = "export_tests.rs"]
mod export_tests;
#[path = "file_facts_tests.rs"]
mod file_facts_tests;
#[path = "forget_speed_tests.rs"]
mod forget_speed_tests;
#[path = "forget_tests.rs"]
mod forget_tests;
#[path = "given_folder.rs"]
mod given_folder;
#[path = "guard_341_tests.rs"]
mod guard_341_tests;
#[path = "have_tests.rs"]
mod have_tests;
#[path = "index_read_503_tests.rs"]
mod index_read_503_tests;
#[path = "index_start_tests.rs"]
mod index_start_tests;
#[path = "index_tmp_race_tests.rs"]
mod index_tmp_race_tests;
#[path = "info_tests.rs"]
mod info_tests;
#[path = "keep_merge_tests.rs"]
mod keep_merge_tests;
#[path = "library_cache_tests.rs"]
mod library_cache_tests;

#[path = "library_tests.rs"]
mod library_tests;
#[path = "locked_copy_tests.rs"]
mod locked_copy_tests;
#[path = "locked_edits_tests.rs"]
mod locked_edits_tests;
#[path = "locked_tests.rs"]
mod locked_tests;
#[path = "locked_unread_tests.rs"]
mod locked_unread_tests;
#[path = "lookalike_allowed_tests.rs"]
mod lookalike_allowed_tests;
#[path = "lookalike_cache_tests.rs"]
mod lookalike_cache_tests;
#[path = "lookalike_cap_tests.rs"]
mod lookalike_cap_tests;
#[path = "lookalike_check10_tests.rs"]
mod lookalike_check10_tests;
#[path = "lookalike_date_lanes_tests.rs"]
mod lookalike_date_lanes_tests;
#[path = "lookalike_date_read_tests.rs"]
mod lookalike_date_read_tests;
#[path = "lookalike_fill_cross_tests.rs"]
mod lookalike_fill_cross_tests;
#[path = "lookalike_fill_date_tests.rs"]
mod lookalike_fill_date_tests;
#[path = "lookalike_fill_exact_tests.rs"]
mod lookalike_fill_exact_tests;
#[path = "lookalike_fill_fresh_tests.rs"]
mod lookalike_fill_fresh_tests;
#[path = "lookalike_fill_gone_tests.rs"]
mod lookalike_fill_gone_tests;
#[path = "lookalike_fill_readonly_tests.rs"]
mod lookalike_fill_readonly_tests;
#[path = "lookalike_fill_replace_tests.rs"]
mod lookalike_fill_replace_tests;
#[path = "lookalike_fill_tests.rs"]
mod lookalike_fill_tests;
#[path = "lookalike_giver_followup_tests.rs"]
mod lookalike_giver_followup_tests;
#[path = "lookalike_giver_tests.rs"]
mod lookalike_giver_tests;
#[path = "lookalike_keep_moves_tests.rs"]
mod lookalike_keep_moves_tests;
#[path = "lookalike_keep_one_tests.rs"]
mod lookalike_keep_one_tests;
#[path = "lookalike_keep_r906_tests.rs"]
mod lookalike_keep_r906_tests;
#[path = "lookalike_keep_s12_tests.rs"]
mod lookalike_keep_s12_tests;
#[path = "lookalike_keep_v3_tests.rs"]
mod lookalike_keep_v3_tests;
#[path = "lookalike_keepall_safe_tests.rs"]
mod lookalike_keepall_safe_tests;
#[path = "lookalike_keepall_tests.rs"]
mod lookalike_keepall_tests;
#[path = "lookalike_order_tests.rs"]
mod lookalike_order_tests;
#[path = "lookalike_readonly_tests.rs"]
mod lookalike_readonly_tests;
#[path = "lookalike_reviewed_tests.rs"]
mod lookalike_reviewed_tests;
#[path = "lookalike_route_tests.rs"]
mod lookalike_route_tests;
#[path = "lookalike_s13b_truth_tests.rs"]
mod lookalike_s13b_truth_tests;
#[path = "lookalike_setup_race_tests.rs"]
mod lookalike_setup_race_tests;
#[path = "lookalike_stack_one_tests.rs"]
mod lookalike_stack_one_tests;
#[path = "lookalike_sweep_tests.rs"]
mod lookalike_sweep_tests;
#[path = "lookalike_v3_tests.rs"]
mod lookalike_v3_tests;
#[path = "lookalike_viewer_answer_tests.rs"]
mod lookalike_viewer_answer_tests;
#[path = "months_tests.rs"]
mod months_tests;
#[path = "newer_index_tests.rs"]
mod newer_index_tests;
#[path = "open_lock_tests.rs"]
mod open_lock_tests;
#[path = "owed_tests.rs"]
mod owed_tests;
#[path = "pdf_again_tests.rs"]
mod pdf_again_tests;
#[path = "people_copies_tests.rs"]
mod people_copies_tests;
#[path = "people_merge_tests.rs"]
mod people_merge_tests;
#[path = "people_model_tests.rs"]
mod people_model_tests;
#[path = "people_offered_speed_tests.rs"]
mod people_offered_speed_tests;
#[path = "people_offered_tests.rs"]
mod people_offered_tests;
#[path = "people_others_tests.rs"]
mod people_others_tests;
#[path = "people_page_tests.rs"]
mod people_page_tests;
#[path = "people_progress_tests.rs"]
mod people_progress_tests;
#[path = "people_tests.rs"]
mod people_tests;
#[path = "people_undo_tests.rs"]
mod people_undo_tests;
#[path = "perf257_tests.rs"]
mod perf257_tests;
#[path = "preview_lock_tests.rs"]
mod preview_lock_tests;
#[path = "progress_route_tests.rs"]
mod progress_route_tests;
#[path = "rank_speed_tests.rs"]
mod rank_speed_tests;
#[path = "removed_name_tests.rs"]
mod removed_name_tests;
#[path = "same_faces_tests.rs"]
mod same_faces_tests;
#[path = "scan_now_tests.rs"]
mod scan_now_tests;
#[path = "search_months_tests.rs"]
mod search_months_tests;
#[path = "settle_scan_tests.rs"]
mod settle_scan_tests;
#[path = "shared_albums_kept_tests.rs"]
mod shared_albums_kept_tests;
#[path = "shared_albums_tests.rs"]
mod shared_albums_tests;
#[path = "shared_all_tests.rs"]
mod shared_all_tests;
#[path = "shared_page_paging_tests.rs"]
mod shared_page_paging_tests;
#[path = "shared_page_tests.rs"]
mod shared_page_tests;
#[path = "shared_privacy_tests.rs"]
mod shared_privacy_tests;
#[path = "shared_view_tests.rs"]
mod shared_view_tests;
#[path = "side_facts_tests.rs"]
mod side_facts_tests;
#[path = "sidecar_meta_tests.rs"]
mod sidecar_meta_tests;
#[path = "switched_on_tests.rs"]
mod switched_on_tests;
#[path = "tag_cursor_tests.rs"]
mod tag_cursor_tests;
#[path = "tags_api_tests.rs"]
mod tags_api_tests;
#[path = "tilehash_tests.rs"]
mod tilehash_tests;
#[path = "vis_cache_tests.rs"]
mod vis_cache_tests;
#[path = "visible_tests.rs"]
mod visible_tests;

mod http {
    use super::*;
    use crate::{Shared, auth, sharing};
    use axum::body::Body;
    use axum::http::{HeaderMap, header};
    use tower::ServiceExt;

    pub(super) struct Got {
        pub status: u16,
        pub headers: HeaderMap,
        pub json: Value,
        pub bytes: Vec<u8>,
    }

    pub(super) async fn ask(app: &Shared, method: &str, uri: &str, who: Option<&str>, extra: &[(header::HeaderName, &str)]) -> Got {
        send(app, method, uri, who, extra, "").await
    }

    /// The address this test asks from: one for each test (each runs on a thread of its own). Tries
    /// at a password are counted by address in one table for the whole process, right ones too, so
    /// tests that open Locked would use up each other's.
    pub(super) fn address() -> std::net::IpAddr {
        static NEXT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(1);
        thread_local! {
            static MINE: [u8; 2] = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_be_bytes();
        }
        let [a, b] = MINE.with(|m| *m);
        [10, 9, a, b].into()
    }

    pub(super) async fn send(app: &Shared, method: &str, uri: &str, who: Option<&str>, extra: &[(header::HeaderName, &str)], body: &str) -> Got {
        let mut b = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "192.168.1.5:8080")
            .header(header::ORIGIN, "http://192.168.1.5:8080");
        if let Some(u) = who {
            let token = auth::new_session(&app.store, u).unwrap();
            b = b.header(header::COOKIE, format!("{}={token}", crate::COOKIE));
        }
        for (k, v) in extra {
            b = b.header(k, *v);
        }
        let mut req = b.body(Body::from(body.to_string())).unwrap();
        req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new(address(), 50000)));
        let resp = crate::router(app.clone()).oneshot(req).await.unwrap();
        let status = resp.status().as_u16();
        let headers = resp.headers().clone();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap().to_vec();
        Got { status, headers, json: serde_json::from_slice(&bytes).unwrap_or(Value::Null), bytes }
    }

    pub(super) async fn get(app: &Shared, uri: &str, who: Option<&str>, extra: &[(header::HeaderName, &str)]) -> Got {
        ask(app, "GET", uri, who, extra).await
    }

    #[tokio::test]
    async fn only_the_owner_may_download_face_models() {
        let root = tmp("facemodels");
        let s = Store { root: root.clone(), keep: 3, spaces: true };
        for (u, n) in [("boss", "Boss"), ("ann", "Ann")] {
            auth::add(&s, u, n, &format!("{u}password")).unwrap();
        }
        let app: Shared = Arc::new(crate::App::for_test(s).build());
        assert_eq!(ask(&app, "POST", "/api/photos/faces/models", None, &[]).await.status, 401);
        let g = ask(&app, "POST", "/api/photos/faces/models", Some("ann"), &[]).await;
        assert_eq!(g.status, 403, "not the owner: {}", g.json);
        let g = get(&app, "/api/photos/faces", Some("ann"), &[]).await;
        assert_ne!(g.json["can_download"].as_bool(), Some(true), "{}", g.json);
        assert!(g.json["download"].is_null(), "no download details for others: {}", g.json);
        let g = ask(&app, "POST", "/api/photos/faces/models", Some("boss"), &[]).await;
        assert_ne!(g.status, 200, "no models fetched in tests (no ml feature or no Photos here): {}", g.json);
        assert_eq!(get(&app, "/api/photos/faces/models", Some("boss"), &[]).await.status, 404);
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn pictures_in_an_added_mount_folder_are_listed_without_opening_it_in_drive() {
        use crate::mounts::{self, Kind};
        let root = tmp("mountlist");
        let s = Store { root: root.clone(), keep: 3, spaces: true };
        let ann = auth::add(&s, "ann", "Ann", "annpassword").unwrap();
        let key = mounts::account_key(&s, &ann).unwrap();
        std::fs::create_dir_all(s.meta()).unwrap();
        std::fs::write(s.meta().join("mounts.json"), json!({ (key.as_str()): { "media": "ann/starbase-mounts/Media" } }).to_string()).unwrap();
        for name in ["one.jpg", "two.jpg"] {
            let f = s.full(&format!("ann/starbase-mounts/Media/Images/Sub/{name}"));
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, jpeg(&halves(16, 12))).unwrap();
        }
        mounts::fake_mount(&s, "ann/starbase-mounts/Media");
        mounts::add_path(&s, &ann, Kind::Photos, "ann/starbase-mounts/Media/Images/Sub", "").unwrap();
        let svc = service(&s).unwrap();
        let t = svc.request_scan("ann", true, true);
        assert!(svc.wait_scan(t, Duration::from_secs(30)), "scan didn't finish");
        assert_eq!(svc.rows("ann/starbase-mounts/Media/Images/Sub", true).len(), 2, "indexed");
        let app: Shared = Arc::new(crate::App::for_test(s).build());
        // No /api/files?folder=… first: Drive never opened the folder, so nothing gave ids yet.
        let names = |g: &Got| -> Vec<String> {
            let mut n: Vec<String> =
                g.json["photos"].as_array().map(|a| a.iter().filter_map(|p| p["name"].as_str().map(String::from)).collect()).unwrap_or_default();
            n.sort();
            n
        };
        let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
        assert_eq!(names(&g), ["one.jpg", "two.jpg"], "everything: {}", g.json);
        let g = get(&app, "/api/photos?folder=ann/starbase-mounts/Media/Images/Sub", Some("ann"), &[]).await;
        assert_eq!(names(&g), ["one.jpg", "two.jpg"], "the folder: {}", g.json);
        svc.stop();
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    /// #146 live bug shape (same-device mounts are covered in mounts.rs).
    async fn mount_folder_listed_when_photos_is_on_for_the_whole_account_and_main_is_a_subfolder() {
        use crate::mounts::{self, Kind};
        let root = tmp("mountlist");
        let s = Store { root: root.clone(), keep: 3, spaces: true };
        let ann = auth::add(&s, "ann", "Ann", "annpassword").unwrap();
        let key = mounts::account_key(&s, &ann).unwrap();
        std::fs::create_dir_all(s.meta()).unwrap();
        std::fs::write(s.meta().join("mounts.json"), json!({ (key.as_str()): { "media": "ann/starbase-mounts/Media" } }).to_string()).unwrap();
        for name in ["one.jpg", "two.jpg"] {
            let f = s.full(&format!("ann/starbase-mounts/Media/Images/Sub/{name}"));
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, jpeg(&halves(16, 12))).unwrap();
        }
        mounts::fake_mount(&s, "ann/starbase-mounts/Media");
        // Like James on the live server: Photos on for the whole account, "main" set to a folder inside it.
        std::fs::create_dir_all(s.full("ann/Photos")).unwrap();
        service(&s).unwrap().enable("ann", "ann").unwrap();
        mounts::set_photos_mode(&s, &ann, mounts::PhotosMode::Only).unwrap();
        mounts::add_path(&s, &ann, Kind::PhotosOnly, "ann/Photos", "").unwrap();
        mounts::add_path(&s, &ann, Kind::Photos, "ann/starbase-mounts/Media/Images/Sub", "").unwrap();
        let svc = service(&s).unwrap();
        let t = svc.request_scan("ann", true, true);
        assert!(svc.wait_scan(t, Duration::from_secs(30)), "scan didn't finish");
        assert_eq!(svc.rows("ann/starbase-mounts/Media/Images/Sub", true).len(), 2, "indexed");
        let app: Shared = Arc::new(crate::App::for_test(s).base(root.clone()).build());
        // No /api/files?folder=… first: Drive never opened the folder, so nothing gave ids yet.
        let names = |g: &Got| -> Vec<String> {
            let mut n: Vec<String> =
                g.json["photos"].as_array().map(|a| a.iter().filter_map(|p| p["name"].as_str().map(String::from)).collect()).unwrap_or_default();
            n.sort();
            n
        };
        let g = get(&app, "/api/photos?all=1", Some("ann"), &[]).await;
        assert_eq!(names(&g), ["one.jpg", "two.jpg"], "everything: {}", g.json);
        let g = get(&app, "/api/photos?folder=ann/starbase-mounts/Media/Images/Sub", Some("ann"), &[]).await;
        assert_eq!(names(&g), ["one.jpg", "two.jpg"], "the folder: {}", g.json);
        svc.stop();
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    /// Card 181 V1: a picture uploaded from the Library (no folder open: it lands in My files)
    /// switches Photos on there, so the Library lists it; any other file switches nothing on.
    async fn a_picture_uploaded_into_my_files_switches_photos_on_there() {
        let root = tmp("libupload");
        let s = Store { root: root.clone(), keep: 3, spaces: true };
        for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
            auth::add(&s, u, n, &format!("{u}password")).unwrap();
        }
        let svc = service(&s).unwrap();
        let app: Shared = Arc::new(crate::App::for_test(s).build());
        assert!(!svc.covers("ann") && !svc.covers("bob"), "nothing on yet");
        let up = send(&app, "POST", "/api/files?folder=&name=sheet.xlsx&as_is=1", Some("bob"), &[], "x").await;
        assert_eq!(up.status, 201, "{}", up.json);
        assert!(!svc.covers("bob"), "a spreadsheet switches nothing on");
        let up = send(&app, "POST", "/api/files?folder=&name=beach.jpg&as_is=1", Some("ann"), &[], "x").await;
        assert_eq!(up.status, 201, "{}", up.json);
        assert!(svc.covers("ann/beach.jpg"), "Photos is on where the picture went");
        assert!(!svc.covers("bob"), "only the uploader's own folder");
        svc.stop();
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn only_people_who_may_see_a_picture_get_it() {
        let root = tmp("http");
        let s = Store { root: root.clone(), keep: 3, spaces: true };
        for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
            auth::add(&s, u, n, &format!("{u}password")).unwrap();
        }
        std::fs::create_dir_all(s.full("bob/Empty")).unwrap();
        let put = |p: &str, b: Vec<u8>| {
            std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
            std::fs::write(s.full(p), b).unwrap();
        };
        put("ann/Trip/b.jpg", with_exif(&jpeg(&halves(600, 400)), &exif_block(1, "2024:07:14 18:30:05", None)));
        put("ann/Trip/a.jpg", with_exif(&jpeg(&halves(600, 400)), &exif_block(1, "2021:01:01 00:00:00", Some(((51, 30, 0), 'N', (0, 7, 0), 'W')))));
        put("ann/Trip/Day 2/c.png", encoded(&image::DynamicImage::ImageRgb8(halves(30, 20)), image::ImageFormat::Png));
        put("ann/Trip/plan.xlsx", b"x".to_vec());
        put("ann/Private/secret.jpg", jpeg(&halves(30, 20)));
        let ids: HashMap<String, String> = s.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect();
        let app: Shared = Arc::new(crate::App::for_test(s).build());
        let a = &ids["ann/Trip/a.jpg"];

        // Ann keeps "all of My files" (the default): her own folders show pictures without asking (card 170).
        let g = get(&app, "/api/photos?folder=ann/Trip", Some("ann"), &[]).await;
        assert_eq!((g.status, g.json["enabled"].as_bool()), (200, Some(true)), "{}", g.json);
        // Even an empty folder of Bob's is on at once.
        let g = get(&app, "/api/photos?folder=bob/Empty&sub=1", Some("bob"), &[]).await;
        assert_eq!((g.status, g.json["enabled"].as_bool()), (200, Some(true)), "{}", g.json);
        assert_eq!(g.json["photos"], json!([]));
        assert_eq!(get(&app, "/api/photos/enable?folder=ann/Trip", Some("ann"), &[]).await.status, 405, "a GET changes nothing");
        assert_eq!(ask(&app, "POST", "/api/photos/enable?folder=ann/Trip", Some("bob"), &[]).await.status, 403, "not Bob's");

        let g = get(&app, "/api/photos?folder=ann/Trip", Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        assert_eq!(g.json["photos"].as_array().unwrap().len(), 2, "listed at once, read or not: {}", g.json);
        // Asked again once both are read (dates come from EXIF).
        let t = Instant::now();
        let g = loop {
            let g = get(&app, "/api/photos?folder=ann/Trip", Some("ann"), &[]).await;
            if g.json["photos"].as_array().unwrap().iter().all(|p| p["state"] == "ready") || t.elapsed() > Duration::from_secs(10) {
                break g;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let names: Vec<&str> = g.json["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["a.jpg", "b.jpg"], "by date taken; no spreadsheets; not the folder inside");
        assert_eq!(g.json["photos"][0]["taken"], "2021-01-01T00:00:00+01:00");
        assert!(g.json["photos"][0]["gps"]["lat"].as_f64().is_some(), "the owner sees where: {}", g.json);
        assert!(g.json["photos"][0]["gps"]["place"].as_str().is_some_and(|p| !p.is_empty()), "named for the Info panel: {}", g.json);
        // With the folders inside (rescanned in the background: asked again until it's there).
        let t = Instant::now();
        loop {
            let g = get(&app, "/api/photos?folder=ann/Trip&sub=1&sort=name&desc=1", Some("ann"), &[]).await;
            let names: Vec<String> = g.json["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
            if names.len() == 3 || t.elapsed() > Duration::from_secs(10) {
                assert_eq!(names, ["c.png", "b.jpg", "a.jpg"]);
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // Stars show for pictures in folders inside too (Photos can't find those in the Drive listing).
        let deep = "/api/photos?folder=ann/Trip&sub=1&sort=name";
        let top = get(&app, "/api/photos?folder=ann/Trip", Some("ann"), &[]).await.json["photos"].clone();
        let g = get(&app, deep, Some("ann"), &[]).await;
        let inner = g.json["photos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| !top.as_array().unwrap().iter().any(|t| t["id"] == p["id"]))
            .expect("one in a subfolder")
            .clone();
        assert_eq!(inner["starred"], false, "{}", g.json);
        let id = inner["id"].as_str().unwrap();
        assert_eq!(send(&app, "POST", &format!("/api/files/{id}/star"), Some("ann"), &[], r#"{"on":true}"#).await.status, 200);
        let g = get(&app, deep, Some("ann"), &[]).await;
        let stars: Vec<(String, bool)> =
            g.json["photos"].as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap().into(), p["starred"].as_bool().unwrap())).collect();
        let want: Vec<(String, bool)> = stars.iter().map(|(n, _)| (n.clone(), *n == inner["name"].as_str().unwrap())).collect();
        assert_eq!(stars, want, "only the starred one, found by id");
        assert_eq!(get(&app, "/api/photos?folder=ann/Trip", None, &[]).await.status, 401, "signed in only");
        assert_eq!(get(&app, "/api/photos?folder=ann/Trip", Some("bob"), &[]).await.status, 403);
        assert_eq!(get(&app, "/api/photos?folder=ann", Some("bob"), &[]).await.status, 403);
        assert_eq!(get(&app, "/api/photos?folder=ann/.bin", Some("ann"), &[]).await.status, 400);
        assert_eq!(get(&app, "/api/photos?folder=ann/Nowhere", Some("ann"), &[]).await.status, 404);

        // The thumbnail: waited for (a few seconds at most), then kept by the browser by hash.
        let g = get(&app, &format!("/api/photos/thumb/{a}/256"), Some("ann"), &[]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        assert_eq!(g.headers[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(g.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(g.headers[header::CACHE_CONTROL], "private, no-cache", "no v: checked each time");
        assert!(g.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap().starts_with("sandbox"));
        assert_eq!(image::load_from_memory(&g.bytes).unwrap().width(), 256);
        let listed = get(&app, "/api/photos?folder=ann/Trip", Some("ann"), &[]).await;
        let v = listed.json["photos"][0]["v"].as_str().unwrap().to_string();
        let g = get(&app, &format!("/api/photos/thumb/{a}/1024?v={v}"), Some("ann"), &[]).await;
        assert_eq!(g.headers[header::CACHE_CONTROL], "private, max-age=31536000, immutable");
        assert_eq!(image::load_from_memory(&g.bytes).unwrap().width(), 600, "never enlarged");
        let etag = g.headers[header::ETAG].to_str().unwrap().to_string();
        assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/1024"), Some("ann"), &[(header::IF_NONE_MATCH, &etag)]).await.status, 304);
        assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/512"), Some("ann"), &[]).await.status, 400, "only the two sizes");
        assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/256"), Some("bob"), &[]).await.status, 403);
        assert_eq!(get(&app, "/api/photos/thumb/nosuchid/256", Some("ann"), &[]).await.status, 403);
        let x = &ids["ann/Trip/plan.xlsx"];
        assert_eq!(get(&app, &format!("/api/photos/thumb/{x}/256"), Some("ann"), &[]).await.status, 404, "not a picture");

        // Shared with Bob (view): the folder and its pictures (not where they were taken), nothing
        // else of Ann's; he can't turn Photos on or off.
        let folder_id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ann/Trip").unwrap().0;
        sharing::set(
            &app.store,
            sharing::Item::Folder(&folder_id),
            &sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() },
        )
        .unwrap();
        let g = get(&app, &format!("/api/photos?folder_id={folder_id}"), Some("bob"), &[]).await;
        assert_eq!((g.status, g.json["photos"].as_array().map(Vec::len)), (200, Some(2)), "{}", g.json);
        assert!(g.json["photos"].as_array().unwrap().iter().all(|p| p["gps"].is_null()), "no places for viewers: {}", g.json);
        assert_eq!(g.json["can_enable"], false);
        assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/256"), Some("bob"), &[]).await.status, 200);
        let secret = &ids["ann/Private/secret.jpg"];
        assert_eq!(get(&app, &format!("/api/photos/thumb/{secret}/256"), Some("bob"), &[]).await.status, 403);
        assert_eq!(get(&app, "/api/photos?folder=ann/Private", Some("bob"), &[]).await.status, 403);
        assert_eq!(ask(&app, "POST", "/api/photos/disable?folder=ann/Trip", Some("bob"), &[]).await.status, 403);

        // Everything (all=1): my own library only. Bob has no Photos folders of his own, and what
        // Ann shared with him (Trip and the folder inside) shows in that folder, not here (card 292).
        // All three are read first, so the empty list can't be "not read yet".
        let svc = service(&app.store).expect("Photos is on");
        for p in ["ann/Trip/a.jpg", "ann/Trip/b.jpg", "ann/Trip/Day 2/c.png"] {
            assert!(svc.wait_for(p, Duration::from_secs(20)), "{p} read");
        }
        let names_of =
            |g: &Got| -> Vec<String> { g.json["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect() };
        let g = get(&app, "/api/photos?all=1&sort=name", Some("bob"), &[]).await;
        // Card 292 (James, card 316): shared pictures show only in their folder, never in All photos.
        assert_eq!((g.status, names_of(&g)), (200, Vec::<String>::new()), "{}", g.json);
        assert_eq!((g.json["all"].as_bool(), g.json["can_enable"].as_bool()), (Some(true), Some(false)));
        let g = get(&app, "/api/photos?all=1&sort=name&desc=1", Some("ann"), &[]).await;
        let n = names_of(&g);
        assert!(n.contains(&"a.jpg".to_string()) && !n.contains(&"secret.jpg".to_string()), "Photos is off for Private: {}", g.json);
        assert_eq!(n.first().map(String::as_str), n.iter().max().map(String::as_str), "descending by name");
        assert_eq!(get(&app, "/api/photos?all=1", None, &[]).await.status, 401, "signed in only");

        // Status: the server's owner only.
        let g = get(&app, "/api/photos/status", Some("boss"), &[]).await;
        assert_eq!(g.status, 200);
        assert!(g.json["pictures"]["ready"].as_u64().is_some() && g.json["cache"]["bytes"].as_u64().is_some(), "{}", g.json);
        assert_eq!(get(&app, "/api/photos/status", Some("bob"), &[]).await.status, 403);
        assert_eq!(get(&app, "/api/photos/status", Some("ann"), &[]).await.status, 403);

        // Ann turns it off: forgotten.
        let g = ask(&app, "POST", "/api/photos/disable?folder=ann/Trip", Some("ann"), &[]).await;
        assert_eq!((g.status, g.json["enabled"].as_bool()), (200, Some(false)), "{}", g.json);
        assert_eq!(get(&app, &format!("/api/photos/thumb/{a}/256"), Some("ann"), &[]).await.json["state"], "off");
        if let Some(svc) = service(&app.store) {
            assert!(svc.rows("ann", true).is_empty());
            svc.stop();
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn cache_dir_choice() {
    use std::path::{Path, PathBuf};
    let root = Path::new("/data");
    let meta = Path::new("/data/.starsheets");
    let pick = |set: Option<&str>, mounted: bool, net: bool, xdg: Option<&str>, home: Option<&str>| {
        super::pick_cache(set.map(PathBuf::from), mounted, root, meta, |_| net, xdg.map(PathBuf::from), home.map(PathBuf::from)).0
    };
    assert_eq!(pick(Some("/x"), true, true, None, None), PathBuf::from("/x"));
    assert_eq!(pick(None, true, true, None, None), PathBuf::from("/cache/photos"));
    let n = pick(None, false, true, Some("/xdg"), Some("/home/u"));
    assert!(n.starts_with("/xdg/starbase/photos"), "{n:?}");
    assert!(pick(None, false, true, None, Some("/home/u")).starts_with("/home/u/.cache/starbase/photos"));
    assert!(pick(None, false, true, None, None).starts_with("/var/cache/starbase/photos"));
    assert_eq!(pick(None, false, false, Some("/xdg"), None), PathBuf::from("/data/.starsheets/photos-cache"));
}

#[test]
fn drive_tiles_get_an_upright_thumbnail_without_photos_turned_on() {
    // Stored 40 × 20 (red left, blue right) with EXIF 6: shown 20 × 40, red at the top.
    let dir = tmp("drive");
    std::fs::write(dir.join("p.jpg"), with_exif(&jpeg(&halves(40, 20)), &exif_block(6, "2024:07:14 18:30:05", None))).unwrap();
    std::fs::write(dir.join("notes.bmp"), b"BM").unwrap();
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    let t = image::load_from_memory(&drive_thumb(&store, "p.jpg").unwrap()).unwrap().to_rgb8();
    assert_eq!(t.dimensions(), (20, 40));
    assert!(t.get_pixel(10, 3)[0] > 200 && t.get_pixel(10, 36)[2] > 200, "upright");
    // As a tile: the card's shape, cut around the middle.
    let tile = image::load_from_memory(&crate::thumbs::tile(&drive_thumb(&store, "p.jpg").unwrap()).unwrap()).unwrap();
    assert_eq!((tile.width(), tile.height()), (crate::thumbs::TILE_W, crate::thumbs::TILE_H));
    assert!(drive_thumb(&store, "notes.bmp").is_err());
    assert!(drive_thumb(&store, "missing.jpg").is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn drive_tiles_and_viewer_pictures_of_bmp_tiff_and_ico() {
    // Made here with the image crate: 40 × 20, red left, blue right.
    let dir = tmp("drive-formats");
    let img = image::DynamicImage::ImageRgb8(halves(40, 20));
    for (name, format) in [("p.bmp", image::ImageFormat::Bmp), ("p.tif", image::ImageFormat::Tiff), ("p.ico", image::ImageFormat::Ico)] {
        // An icon's PNG is RGBA (the decoder refuses others), as real icons are.
        let img = if format == image::ImageFormat::Ico { image::DynamicImage::ImageRgba8(img.to_rgba8()) } else { img.clone() };
        let mut bytes = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bytes, format).unwrap();
        std::fs::write(dir.join(name), bytes.into_inner()).unwrap();
    }
    let store = Store { root: dir.clone(), keep: 3, spaces: false };
    for name in ["p.bmp", "p.tif", "p.ico"] {
        for size in decode::SIZES {
            let t = image::load_from_memory(&drive_picture(&store, name, size).unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap().to_rgb8();
            assert_eq!(t.dimensions(), (40, 20), "{name} {size}: never enlarged");
            assert!(t.get_pixel(3, 10)[0] > 200 && t.get_pixel(36, 10)[2] > 200, "{name}: the picture");
        }
        assert!(drive_picture(&store, name, 300).is_err(), "only the thumbnail sizes");
    }
    let _ = std::fs::remove_dir_all(dir);
}
