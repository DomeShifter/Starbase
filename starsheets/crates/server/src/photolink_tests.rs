//! Card 379 slice B2: the border around Photos, and the doors no other test noticed when their
//! call was left out (an account's removal, the backup's index copy, a video's poster, the name
//! of a kept link preview).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

use crate::photos;
use crate::store::Store;
use crate::tests::owned;

/// Files above Photos: they answer its requests, start it or show its pictures. (`photolink.rs`
/// is the door itself.) Everything else goes through the door.
const ABOVE: &[&str] = &["accounts/library.rs", "main.rs", "media.rs", "photolink.rs", "start.rs"];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// `text` without its comments and without an inline `mod tests { .. }` (up to its closing brace).
fn product(text: &str) -> String {
    let mut out = String::new();
    let mut in_tests = false;
    for l in text.lines() {
        if l == "mod tests {" {
            in_tests = true;
        }
        if !in_tests && !l.trim_start().starts_with("//") {
            out.push_str(l.split(" // ").next().unwrap_or(l));
            out.push('\n');
        }
        if l == "}" {
            in_tests = false;
        }
    }
    out
}

/// Whether `text` holds the word `photos` followed by `after` (any text when `after` is empty).
fn has_word(text: &str, after: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices("photos").any(|(i, w)| {
        let rest = &text[i + w.len()..];
        !text[..i].ends_with(part) && !rest.starts_with(part) && rest.starts_with(after)
    })
}

/// The `use` statements of product code that name the Photos module, each from its `use` line on.
fn uses_of_photos(code: &str) -> Vec<String> {
    let of = |s: &str| {
        let at = s.lines().position(|l| {
            let l = l.trim_start();
            l.starts_with("use ") || l.starts_with("pub") && l.contains(" use ")
        })?;
        let used = s.lines().skip(at).collect::<Vec<_>>().join("\n").trim().to_string();
        has_word(&used, "").then_some(used)
    };
    code.split(';').filter_map(of).collect()
}

/// Whether product code names the Photos module: a `photos::` path, or `photos` in a `use`.
fn names_photos(text: &str) -> bool {
    let code = product(text);
    has_word(&code, "::") || !uses_of_photos(&code).is_empty()
}

/// Whether the file `name` hands Photos on to others: a `pub use` of it, or any `use` of it in
/// main.rs (the crate's top, where a plain `use` can be seen from every file).
fn hands_photos_on(name: &str, text: &str) -> bool {
    uses_of_photos(&product(text)).iter().any(|u| u.starts_with("pub") || name == "main.rs")
}

#[test]
fn only_the_door_and_the_files_above_photos_name_photos() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 100, "scanned too few files: {}", files.len());
    let mut found: Vec<String> = Vec::new();
    for f in files {
        let name = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        let test = name.ends_with("_tests.rs") || name.ends_with("/tests.rs") || name == "testapp.rs";
        if !test && !name.starts_with("photos/") && names_photos(&std::fs::read_to_string(&f).unwrap()) {
            found.push(name);
        }
    }
    found.sort();
    assert_eq!(found, ABOVE, "call Photos through crate::photolink (left: files that name photos)");
    let open: Vec<&str> = ABOVE.iter().copied().filter(|f| hands_photos_on(f, &std::fs::read_to_string(src.join(f)).unwrap())).collect();
    assert!(open.is_empty(), "these files make Photos reachable past the door: {open:?}");
}

#[test]
fn the_scan_sees_photos_handed_on() {
    for bad in [
        "pub use crate::photos::file_moved;",
        "pub(crate) use photos::locked;",
        "pub(super) use crate::{\n    auth,\n    photos,\n};",
        "fn a() {}\npub use crate::photos as pictures;",
    ] {
        assert!(hands_photos_on("start.rs", bad), "{bad}");
    }
    assert!(hands_photos_on("main.rs", "use photos::service;"), "every file sees a use at the crate's top");
    for fine in ["use crate::photos;", "pub use crate::auth;\nuse crate::photos::service;", "pub fn a() { photos::service(s); }"] {
        assert!(!hands_photos_on("start.rs", fine), "{fine}");
    }
}

#[test]
fn the_scan_sees_every_way_to_name_photos() {
    for bad in [
        "fn a() { crate::photos::file_moved(s, a, b); }",
        "    photos::service(store)",
        "use crate::photos;",
        "use crate::{\n    auth,\n    photos,\n};",
        "use crate::photos as p;",
        "mod tests {\n}\nfn b() { crate::photos::x(); }",
    ] {
        assert!(names_photos(bad), "{bad}");
    }
    for fine in [
        "/// as `photos::edits` does\nfn a() {}",
        "mounts::photos_whole_space(s)",
        "crate::photolink::file_moved(s, a, b)",
        "out.insert(\"photos\", 1);",
        "mod tests {\n    use crate::photos;\n}",
    ] {
        assert!(!names_photos(fine), "{fine}");
    }
}

/// Removing an account ([`crate::spaces::retire`]) reaches the albums: the person is off every
/// member list, and their own albums are gone.
#[tokio::test]
async fn a_removed_account_leaves_every_album_and_takes_its_own_along() {
    let (app, _ip, boss) = owned().await;
    assert!(!boss.is_empty());
    for who in ["ann", "bob"] {
        crate::auth::add(&app.store, who, who, &format!("{who}password")).unwrap();
        std::fs::create_dir_all(app.store.full(who)).unwrap();
    }
    let album = |name: &str, members: serde_json::Value| json!({"id": "a1", "name": name, "files": [], "members": members});
    assert!(photos::albums::save_for(&app, "ann", vec![album("Trip", json!([["bob", "viewer"]]))]).is_ok());
    assert!(photos::albums::save_for(&app, "bob", vec![album("Mine", json!([]))]).is_ok());
    let seen = |who: &str| crate::photolink::album_member_view(&app.store, who, "ann/a1").map(|(name, _)| name);
    assert_eq!(seen("bob").as_deref(), Some("Trip"), "control: bob is a member");
    assert_eq!(photos::albums::load_for(&app, "bob").len(), 1, "control: bob has an album");

    crate::spaces::retire(&app.store, "bob").unwrap();

    assert_eq!(seen("bob"), None, "bob is still on the album's member list");
    assert!(photos::albums::load_for(&app, "bob").is_empty(), "a new bob would find the old one's albums");
    assert_eq!(photos::albums::load_for(&app, "ann").len(), 1, "ann keeps her album");
}

/// A backup holds a copy of the photo index: Photos makes it before the files are read.
#[tokio::test]
async fn a_backup_carries_a_fresh_copy_of_the_photo_index() {
    let (app, _ip, _boss) = owned().await;
    let _photos = photos::service(&app.store).expect("photos starts");
    let copy = app.store.meta().join(photos::index_copy::META_COPY);
    let inside = copy.strip_prefix(&app.store.root).unwrap().to_path_buf();
    let base = crate::testapp::temp_folder("starbase-photolink-backup");
    std::fs::create_dir_all(&base).unwrap();
    let to = base.join("backups");
    let key = crate::backup::new_key();
    crate::backup::prepare(to.to_str().unwrap(), &key).unwrap();
    crate::backup::update(&base, |s| {
        s.insert("to".into(), json!(to.to_str().unwrap()));
        s.insert("key".into(), json!(key));
    })
    .unwrap();
    assert!(!copy.exists(), "control: no copy yet");
    crate::backup::start(&base).unwrap().run(&base, &app.store.root, "test").unwrap();
    let kept = crate::backup::list(&base).unwrap();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let back = base.join("restored");
    crate::backup::restore_skipping(&base, kept[0]["id"].as_str().unwrap(), "", &back, &|_| None).unwrap();
    assert!(back.join(".starsheets/users.json").is_file(), "control: the settings folder came back");
    let bytes = std::fs::read(back.join(inside)).expect("the backup holds no copy of the photo index");
    assert!(bytes.starts_with(b"SQLite format 3"), "a whole index file");
}

/// The boxes of an MP4 (or of one of its boxes): each kind with its whole bytes.
fn boxes(mut rest: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    while !rest.is_empty() {
        let size = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
        assert!((8..=rest.len()).contains(&size), "a plain box: {size} of {}", rest.len());
        let (one, more) = rest.split_at(size);
        out.push((&one[4..8], one));
        rest = more;
    }
    out
}

/// `mp4` with its cover picture listed before its film, as some programs write it. (ffmpeg puts
/// the tags, `udta`, last in `moov`; `moov` is at the end of the file, so no other place moves.)
fn cover_first(mp4: &[u8]) -> Vec<u8> {
    let all = boxes(mp4);
    let (last, front) = all.split_last().unwrap();
    assert_eq!(last.0, b"moov", "moov is at the end");
    let mut inner = boxes(&last.1[8..]);
    assert!(inner.iter().any(|b| b.0 == b"udta"), "the clip has a cover");
    inner.sort_by_key(|b| match b.0 {
        b"mvhd" => 0,
        b"udta" => 1,
        _ => 2,
    });
    let mut out: Vec<u8> = front.iter().flat_map(|b| b.1).copied().collect();
    out.extend(&last.1[..8]);
    out.extend(inner.iter().flat_map(|b| b.1));
    assert_eq!(out.len(), mp4.len());
    out
}

/// The poster of a video in Drive is a picture of the film, not the cover stored in the file.
#[test]
fn a_videos_poster_is_a_picture_of_it() {
    let root = crate::testapp::temp_folder("starbase-photolink-poster");
    let store = Store { root, keep: 3, spaces: false };
    std::fs::create_dir_all(store.meta()).unwrap();
    let clip = store.full("clip.mp4");
    let o = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", "color=c=red:s=320x180:d=1", "-f", "lavfi", "-i", "color=c=blue:s=200x200:d=1"])
        .args(["-map", "0:v", "-map", "1:v", "-c:v:0", "mpeg4", "-c:v:1", "png", "-frames:v:1", "1", "-disposition:v:1", "attached_pic"])
        .arg(&clip)
        .output()
        .unwrap();
    assert!(o.status.success(), "ffmpeg makes the clip: {}", String::from_utf8_lossy(&o.stderr));
    std::fs::write(&clip, cover_first(&std::fs::read(&clip).unwrap())).unwrap();
    let middle = |png: &[u8]| {
        let img = image::load_from_memory(png).unwrap().to_rgb8();
        img.get_pixel(img.width() / 2, img.height() / 2).0
    };
    let c = middle(&crate::photolink::extract_cover(std::fs::File::open(&clip).unwrap()).unwrap());
    assert!(c[2] > 180 && c[0] < 80, "control: the stored cover is blue: {c:?}");

    let version = Store::file_version(&std::fs::metadata(&clip).unwrap());
    let p = middle(&crate::thumbs::video_poster(&store, "clip1", "clip.mp4", &version).unwrap());
    assert!(p[0] > 180 && p[1] < 80 && p[2] < 80, "red like the film: {p:?}");
}

/// Kept link previews are found again after an update: an address has the same number for good
/// (64-bit FNV-1a; these two are its published test values).
#[test]
fn an_address_keeps_its_number() {
    assert_eq!(crate::photolink::address_hash(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(crate::photolink::address_hash("a"), 0xaf63_dc4c_8601_ec8c);
}
