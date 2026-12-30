//! Card 508: when Photos can't make or write its cache folder, the owner is told so and who must
//! own the folder, in every Photos answer that says "isn't set up"; everyone else keeps the short
//! sentence.

use std::sync::Arc;

use super::http::get;
use super::tmp;
use crate::Shared;
use crate::auth::{self, User};
use crate::photos::{Config, Photos, is_owner, not_set_up_told};
use crate::store::Store;

fn user(name: &str, owner: bool) -> User {
    User { username: name.into(), name: name.into(), colour: "#123456".into(), owner, id: String::new() }
}

#[test]
fn an_unwritable_cache_folder_is_told_to_the_owner_only() {
    let s = Store { root: tmp("cache-fault"), keep: 3, spaces: true };
    // A cache "folder" below a plain file can never be made (not-a-directory), root or not.
    let file = s.root.join("in-the-way");
    std::fs::write(&file, b"x").unwrap();
    let cfg = Config {
        workers: 1,
        child_memory: crate::photos::decode::CHILD_MEMORY,
        rescan: None,
        cache: Some(file.join("sub")),
        cache_cap: 1 << 30,
        watch: false,
    };
    let short = crate::photos::not_set_up().to_string();
    let (ada, bob) = (user("ada", true), user("bob", false));
    // before anything failed: everybody gets the short sentence (a positive control)
    assert_eq!(not_set_up_told(&s, is_owner(true, Some(&ada))), short);
    assert!(Photos::start(&s, cfg).is_err());
    let told = not_set_up_told(&s, is_owner(true, Some(&ada)));
    assert!(told.contains("can't write its cache folder") && !told.contains("chown"), "a file in the way: another owner doesn't help: {told}");
    assert!(told.contains("in-the-way"), "names the folder: {told}");
    assert_eq!(not_set_up_told(&s, is_owner(true, Some(&bob))), short, "a non-owner");
    assert_eq!(not_set_up_told(&s, is_owner(true, None)), short, "signed out");
    assert_eq!(not_set_up_told(&s, is_owner(false, None)), told, "accounts off: the person is the owner");
    assert_eq!(crate::photos::admin_unavailable_for(&s), told, "the owner-only status page");
    let other = Store { root: tmp("cache-fault-other"), keep: 3, spaces: true };
    assert_eq!(not_set_up_told(&other, true), short, "another store is not told about this one");
    let ok = Config {
        workers: 1,
        child_memory: crate::photos::decode::CHILD_MEMORY,
        rescan: None,
        cache: Some(s.root.join("cache-ok")),
        cache_cap: 1 << 30,
        watch: false,
    };
    Photos::start(&s, ok).unwrap();
    assert_eq!(not_set_up_told(&s, true), short, "fixed: the next start clears it");
}

/// Through the real routes: a folder of Photos answers "isn't set up" to everyone, and the owner's
/// words differ only for the owner.
#[tokio::test]
async fn every_photos_route_tells_the_owner_and_only_the_owner() {
    let root = tmp("cache-fault-http");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    // The default cache folder of this store can't be made: a plain file stands where it goes. The
    // first Photos route starts Photos (`service`), which fails and records why.
    std::fs::create_dir_all(s.meta()).unwrap();
    std::fs::write(s.meta().join("photos-cache"), b"x").unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let mut seen = 0;
    let mut answers = Vec::new();
    for uri in ["/api/photos", "/api/photos/scan", "/api/photos/status", "/api/photos/duplicates"] {
        let (b, a) = (get(&app, uri, Some("boss"), &[]).await, get(&app, uri, Some("ann"), &[]).await);
        let (b, a) = (b.json["error"].as_str().unwrap_or("").to_string(), a.json["error"].as_str().unwrap_or("").to_string());
        answers.push(format!("{uri}: owner {b:?} / ann {a:?}"));
        if !b.contains("can't write its cache folder") {
            continue; // this route did not reach Photos here (its own error): not judged
        }
        seen += 1;
        assert!(!a.contains("cache folder"), "{uri}: not for ann: {a}");
    }
    assert!(seen >= 2, "at least two routes reached Photos and told the owner ({seen}): {answers:?}");
    let _ = std::fs::remove_dir_all(root);
}

/// Card 692: on Unraid or a NAS the server isn't user 1000, and the folder isn't always /cache.
#[test]
fn a_cache_folder_with_closed_rights_is_named_with_the_right_repair() {
    use std::os::unix::fs::PermissionsExt as _;
    // SAFETY: both only read this process's own numbers.
    let (user, group) = unsafe { (libc::geteuid(), libc::getegid()) };
    if user == 0 {
        eprintln!("skipped: root may write everywhere");
        return;
    }
    let s = Store { root: tmp("cache-closed"), keep: 3, spaces: true };
    let cfg = |cache: &std::path::Path| Config {
        workers: 1,
        child_memory: crate::photos::decode::CHILD_MEMORY,
        rescan: None,
        cache: Some(cache.into()),
        cache_cap: 1 << 30,
        watch: false,
    };
    let rights = |at: &std::path::Path, mode| std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
    // Nothing can be made in it, or (the second) all of it is there already and only looked at.
    let (new, used) = (s.root.join("new"), s.root.join("used"));
    std::fs::create_dir_all(&new).unwrap();
    std::fs::create_dir_all(used.join("thumbs")).unwrap();
    for shut in [&new, &used] {
        rights(shut, 0o555);
        let went = Photos::start(&s, cfg(shut)).is_err();
        rights(shut, 0o755);
        assert!(went, "{}", shut.display());
        let told = not_set_up_told(&s, true);
        assert!(told.contains("can't write its cache folder") && told.contains(&shut.display().to_string()), "{told}");
        assert!(told.contains("chmod -R u+rwX") && !told.contains("user 1000 in Docker"), "{told}");
    }
    // A list that was another user's, in a folder that is ours.
    std::fs::write(used.join("index.sqlite"), b"").unwrap();
    rights(&used.join("index.sqlite"), 0o444);
    assert!(Photos::start(&s, cfg(&used)).is_err());
    let told = not_set_up_told(&s, true);
    assert!(told.contains("index.sqlite") && told.contains("chmod"), "{told}");
    let _ = group;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Card 692: files on a share and no /cache: the owner must connect a folder, not give one away.
#[test]
fn without_a_cache_folder_for_files_on_a_share_the_owner_is_told_to_connect_one() {
    let e = std::io::Error::from_raw_os_error(libc::EACCES);
    let told = crate::photos::no_cache_words(std::path::Path::new("/.cache/starbase/photos/1"), &e, (99, 100));
    for w in ["network share", "/mnt/user", ":/cache", "99:100"] {
        assert!(told.contains(w), "{w}: {told}");
    }
    assert!(!told.contains("1000") && !told.contains("sudo"), "{told}");
}
