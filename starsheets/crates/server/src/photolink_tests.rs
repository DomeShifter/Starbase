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

/// Whether product code names the Photos module: a `photos::` path, or `photos` in a `use`.
fn names_photos(text: &str) -> bool {
    let code = product(text);
    let used = code.split(';').any(|s| {
        let at = s.lines().position(|l| {
            let l = l.trim_start();
            l.starts_with("use ") || l.starts_with("pub") && l.contains(" use ")
        });
        at.is_some_and(|n| has_word(&s.lines().skip(n).collect::<Vec<_>>().join("\n"), ""))
    });
    has_word(&code, "::") || used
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

/// A backup first has Photos put a fresh copy of its index in the settings folder.
#[tokio::test]
async fn a_backup_carries_a_fresh_copy_of_the_photo_index() {
    let (app, _ip, _boss) = owned().await;
    let _photos = photos::service(&app.store).expect("photos starts");
    let copy = app.store.meta().join(photos::index_copy::META_COPY);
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
    assert!(copy.is_file(), "the backup asked Photos for no copy of its index");
}

/// The poster of a video in Drive is a picture of that video.
#[test]
fn a_videos_poster_is_a_picture_of_it() {
    let root = crate::testapp::temp_folder("starbase-photolink-poster");
    let store = Store { root, keep: 3, spaces: false };
    std::fs::create_dir_all(store.meta()).unwrap();
    let clip = store.full("clip.mp4");
    let o = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", "color=c=red:s=320x180:d=1", "-c:v", "mpeg4"])
        .arg(&clip)
        .output()
        .unwrap();
    assert!(o.status.success(), "ffmpeg makes the clip: {}", String::from_utf8_lossy(&o.stderr));
    let version = Store::file_version(&std::fs::metadata(&clip).unwrap());
    let png = crate::thumbs::video_poster(&store, "clip1", "clip.mp4", &version).unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgb8();
    assert!(img.width() > img.height(), "the clip's shape: {}x{}", img.width(), img.height());
    let p = img.get_pixel(img.width() / 2, img.height() / 2).0;
    assert!(p[0] > 180 && p[1] < 80 && p[2] < 80, "red like the clip: {p:?}");
}

/// Kept link previews are found again after an update: an address has the same number for good
/// (64-bit FNV-1a; these two are its published test values).
#[test]
fn an_address_keeps_its_number() {
    assert_eq!(crate::photolink::address_hash(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(crate::photolink::address_hash("a"), 0xaf63_dc4c_8601_ec8c);
}
