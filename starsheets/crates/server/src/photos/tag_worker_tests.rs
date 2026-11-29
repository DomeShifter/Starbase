//! The AI tags worker step, with a tiny made-up word file and a fake picture model (no model
//! files: these run in CI).

use std::path::PathBuf;
use std::sync::Mutex;

use super::index::Index;
use super::tag_worker::{self, SIZE, TagState, Tagger, WORDS_FILE, WORDS_MAGIC, WORDS_SHA256, WORDS_URL, Words, WordsSource};
use super::tags::{self, FINGERPRINT_LEN, MAX_TAGS, TAG_CUTOFF};

const MODEL: &str = "siglip2-light";

fn dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("starbase-tag-worker-{}", crate::store::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn index() -> Mutex<Index> {
    Mutex::new(Index::open(&dir().join("index.sqlite")).unwrap())
}

/// A fingerprint from (position, amount) pairs; every other number is 0.
fn print(at: &[(usize, f32)]) -> Vec<f32> {
    let mut v = vec![0.0; FINGERPRINT_LEN];
    for (i, x) in at {
        v[*i] = *x;
    }
    v
}

/// A word file: each word with its fingerprint.
fn file(words: &[(&str, Vec<f32>)]) -> Vec<u8> {
    let dim = words.first().map_or(FINGERPRINT_LEN, |(_, e)| e.len());
    let mut b = format!("{WORDS_MAGIC} 1 {} {dim}\n", words.len()).into_bytes();
    for (w, _) in words {
        b.extend_from_slice(format!("{w}\n").as_bytes());
    }
    for (_, e) in words {
        e.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes()));
    }
    b
}

/// Eight words, word `i` pointing along number `i` (word 0 twice as long: lengths don't matter).
fn eight() -> Vec<(&'static str, Vec<f32>)> {
    let names = ["dog", "beach", "sea", "sand", "sky", "ball", "tree", "cake"];
    names.iter().enumerate().map(|(i, w)| (*w, print(&[(i, if i == 0 { 2.0 } else { 1.0 })]))).collect()
}

fn words() -> Words {
    Words::parse(&file(&eight())).unwrap()
}

/// A ready picture in the index, its thumbnail key `thumb`.
fn picture(db: &Mutex<Index>, path: &str, thumb: &str) {
    let ix = db.lock().unwrap();
    ix.found(path, 10, 1, "image", true).unwrap();
    assert_eq!(ix.conn().execute("UPDATE photos SET state = 1, hash = ?2 WHERE path = ?1", rusqlite::params![path, thumb]).unwrap(), 1);
}

fn todo(db: &Mutex<Index>) -> Vec<String> {
    tag_worker::todo(&db.lock().unwrap(), MODEL, 10, &|_| true).unwrap()
}

fn sha(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A fake picture model: every picture gets the same fingerprint, and calls are counted.
struct Fake(Vec<f32>, usize);

impl Tagger for Fake {
    fn fingerprint(&mut self, img: &image::RgbImage) -> Result<Vec<f32>, String> {
        assert!(img.width() > 0);
        self.1 += 1;
        Ok(self.0.clone())
    }
}

fn png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 6, image::Rgb([200, 100, 50])).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn a_word_file_is_read_and_broken_ones_are_refused() {
    let w = words();
    assert_eq!(w.len(), 8);
    // Fingerprints are brought to unit length: "dog" (stored twice as long) scores 1, not 2.
    assert_eq!(w.tags(&print(&[(0, 1.0)])), [("dog".to_string(), 1.0)]);
    let good = file(&eight());
    for (bad, why) in [
        (b"hello\n".to_vec(), "not a word file"),
        (good[..good.len() - 4].to_vec(), "a fingerprint cut short"),
        ([good.clone(), vec![0; 4]].concat(), "bytes left over"),
        (file(&[("dog", vec![1.0; 4])]), "the wrong fingerprint length"),
        (file(&[("dog", print(&[]))]), "an all-zero fingerprint"),
        (file(&[("dog", print(&[(0, f32::NAN)]))]), "not a number"),
        (file(&[("", print(&[(0, 1.0)]))]), "an empty word"),
        (file(&[]), "no words"),
        (format!("{WORDS_MAGIC} 2 1 {FINGERPRINT_LEN}\ndog\n").into_bytes(), "another version"),
        (format!("{WORDS_MAGIC} 1 999999999999 {FINGERPRINT_LEN}\n").into_bytes(), "a huge word count"),
    ] {
        assert!(Words::parse(&bad).is_err(), "{why}");
    }
}

#[test]
fn the_word_file_is_found_checked_and_missing_is_not_a_crash() {
    let models = dir();
    let plain = WordsSource::default();
    assert_eq!(plain.path(&models), models.join(WORDS_FILE));
    // No file is an error to show, never a panic.
    let why = Words::load(&plain, &models).unwrap_err();
    assert!(why.contains("isn't there yet"), "{why}");
    let bytes = file(&eight());
    std::fs::write(models.join(WORDS_FILE), &bytes).unwrap();
    assert_eq!(Words::load(&plain, &models).unwrap(), words());
    // With a checksum the file must match it.
    let right = WordsSource { at: None, sha256: Some(sha(&bytes)) };
    assert_eq!(Words::load(&right, &models).unwrap().len(), 8);
    let wrong = WordsSource { at: None, sha256: Some(sha(b"another file")) };
    assert!(Words::load(&wrong, &models).unwrap_err().contains("SHA-256"));
    // A path of the owner's choosing; a web address is fetched into the models folder.
    let own = dir().join("my-words.bin");
    std::fs::write(&own, &bytes).unwrap();
    let at = WordsSource { at: Some(own.to_string_lossy().into_owned()), sha256: None };
    assert_eq!((at.url(), at.path(&models)), (None, own.clone()));
    assert_eq!(Words::load(&at, &models).unwrap().len(), 8);
    let web = WordsSource { at: Some("https://example.org/words.bin".into()), sha256: None };
    assert_eq!((web.url(), web.path(&models)), (Some("https://example.org/words.bin"), models.join(WORDS_FILE)));
    // No other file named: ours, an asset of one release of this project, with a pinned checksum.
    assert_eq!(plain.url(), Some(WORDS_URL));
    assert!(WORDS_URL.starts_with("https://github.com/DomeShifter/Starbase/releases/download/models-") && WORDS_URL.ends_with(WORDS_FILE));
    assert!(WORDS_SHA256.len() == 64 && WORDS_SHA256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    // A broken file says which file and why.
    std::fs::write(&own, b"junk").unwrap();
    assert!(Words::load(&at, &models).unwrap_err().contains("my-words.bin"));
}

#[test]
fn tags_are_the_best_words_over_the_cut_off() {
    let w = words();
    // Seven words over the cut-off, "cake" under it: the best MAX_TAGS are kept, best first.
    let mut emb = print(&[(0, 0.9), (1, 0.8), (2, 0.7), (3, 0.6), (4, 0.5), (5, 0.4), (6, 0.3), (7, TAG_CUTOFF / 4.0)]);
    let n = emb.iter().map(|x| x * x).sum::<f32>().sqrt();
    emb.iter_mut().for_each(|x| *x /= n);
    let got = w.tags(&emb);
    assert_eq!(got.iter().map(|(w, _)| w.as_str()).collect::<Vec<_>>(), ["dog", "beach", "sea", "sand", "sky"]);
    assert_eq!(got.len(), MAX_TAGS);
    assert!(got.iter().all(|(_, s)| *s >= TAG_CUTOFF && *s <= 1.0));
    // Nothing like any word: no tags.
    assert!(w.tags(&print(&[(100, 1.0)])).is_empty());
}

#[test]
fn a_picture_is_tagged_once_and_the_work_can_carry_on() {
    let (db, w) = (index(), words());
    picture(&db, "ann/a.jpg", "ta");
    picture(&db, "ann/b.jpg", "tb");
    // The same picture in two places is one job.
    picture(&db, "ann/copy of b.jpg", "tb");
    let mut left = todo(&db);
    left.sort();
    assert_eq!(left, ["ta", "tb"]);
    // Only allowed paths are offered.
    assert_eq!(tag_worker::todo(&db.lock().unwrap(), MODEL, 10, &|p| p.ends_with("a.jpg")).unwrap(), ["ta"]);
    assert_eq!(tag_worker::todo(&db.lock().unwrap(), MODEL, 1, &|_| true).unwrap().len(), 1);

    let mut eng = Fake(print(&[(0, 3.0), (1, 4.0)]), 0);
    let bytes = png();
    assert!(tag_worker::needs_model(&db.lock().unwrap(), "ta", MODEL));
    assert_eq!(tag_worker::tag_thumb(&db, "ta", MODEL, &w, || tag_worker::look(&mut eng, &bytes).map(Some)).unwrap(), None);
    assert_eq!(eng.1, 1);
    {
        let ix = db.lock().unwrap();
        let got = tags::tags_of(&ix, "ta", MODEL).unwrap();
        assert_eq!(got.iter().map(|(w, _)| w.as_str()).collect::<Vec<_>>(), ["beach", "dog"]);
        assert!((got[0].1 - 0.8).abs() < 1e-5 && (got[1].1 - 0.6).abs() < 1e-5, "{got:?}");
        // The fingerprint is kept at unit length, and the picture is done.
        let kept = tags::fingerprint(&ix, "ta", MODEL).unwrap().unwrap();
        assert!((kept[0] - 0.6).abs() < 1e-5 && (kept[1] - 0.8).abs() < 1e-5);
        assert_eq!(tags::done(&ix, "ta", MODEL).unwrap(), Some(tags::TAGS_VERSION));
        assert!(!tag_worker::needs_model(&ix, "ta", MODEL));
    }
    // Stopped here and started again: only the other picture is left.
    assert_eq!(todo(&db), ["tb"]);
    // The other model size has its own marks.
    assert_eq!(tag_worker::todo(&db.lock().unwrap(), "siglip2-standard", 10, &|_| true).unwrap().len(), 2);
}

#[test]
fn a_removed_tag_stays_removed_and_a_retag_needs_no_model() {
    let (db, w) = (index(), words());
    picture(&db, "ann/a.jpg", "ta");
    tags::remove(&db.lock().unwrap(), "ta", "beach").unwrap();
    let mut eng = Fake(print(&[(0, 3.0), (1, 4.0)]), 0);
    let bytes = png();
    tag_worker::tag_thumb(&db, "ta", MODEL, &w, || tag_worker::look(&mut eng, &bytes).map(Some)).unwrap();
    let names = |db: &Mutex<Index>| tags::tags_of(&db.lock().unwrap(), "ta", MODEL).unwrap().into_iter().map(|(w, _)| w).collect::<Vec<_>>();
    assert_eq!(names(&db), ["dog"], "the removed tag is not suggested again");
    // Marked at an older version (the word list changed): it is due again...
    db.lock().unwrap().conn().execute("UPDATE ai_tags_done SET version = 0", []).unwrap();
    assert_eq!(todo(&db), ["ta"]);
    // ...and is tagged from the stored fingerprint: the model is not asked.
    let other = Words::parse(&file(&[("puppy", print(&[(0, 1.0)])), ("beach", print(&[(1, 1.0)]))])).unwrap();
    let asked = std::cell::Cell::new(false);
    let r = tag_worker::tag_thumb(&db, "ta", MODEL, &other, || {
        asked.set(true);
        Ok(None)
    });
    assert_eq!((r.unwrap(), asked.get()), (None, false));
    assert_eq!(names(&db), ["puppy"]);
    assert!(todo(&db).is_empty());
}

#[test]
fn a_picture_that_cannot_be_looked_at_is_done_with_no_tags() {
    let (db, w) = (index(), words());
    type Seen = Result<Option<Vec<f32>>, String>;
    let cases: [(&str, Seen, bool); 5] = [
        ("gone", Ok(None), false),
        ("broken", Err("bad picture".into()), true),
        ("short", Ok(Some(vec![1.0; 3])), true),
        ("zero", Ok(Some(print(&[]))), true),
        ("nan", Ok(Some(print(&[(0, f32::NAN)]))), true),
    ];
    for (thumb, seen, shown) in cases {
        picture(&db, &format!("ann/{thumb}.jpg"), thumb);
        let why = tag_worker::tag_thumb(&db, thumb, MODEL, &w, || seen).unwrap();
        assert_eq!(why.is_some(), shown, "{thumb}: {why:?}");
        let ix = db.lock().unwrap();
        assert!(tags::tags_of(&ix, thumb, MODEL).unwrap().is_empty());
        assert_eq!(tags::fingerprint(&ix, thumb, MODEL).unwrap(), None);
    }
    assert!(todo(&db).is_empty(), "none of them comes round again");
    // A thumbnail that isn't a picture is an error to show, and the model is not asked.
    let mut eng = Fake(print(&[(0, 1.0)]), 0);
    assert!(tag_worker::look(&mut eng, b"not a picture").is_err());
    assert_eq!(eng.1, 0);
}

#[test]
fn the_model_input_is_planes_from_minus_one_to_one() {
    let n = (SIZE * SIZE) as usize;
    let img = image::RgbImage::from_pixel(40, 20, image::Rgb([255, 0, 51]));
    let data = tag_worker::siglip_input(&img);
    assert_eq!(data.len(), 3 * n);
    // Red plane, then green, then blue.
    for (plane, want) in [(0, 1.0), (1, -1.0), (2, -0.6)] {
        assert!(data[plane * n..(plane + 1) * n].iter().all(|x: &f32| (x - want).abs() < 1e-5), "plane {plane}");
    }
}

#[test]
fn why_it_cannot_work_is_noted_and_logged_once() {
    let t = TagState::default();
    assert!(!t.told());
    t.stuck("The word file for AI tags isn't there yet.");
    assert!(t.told());
    t.stuck("Still not there.");
    assert_eq!(t.note(), "Still not there.");
}
