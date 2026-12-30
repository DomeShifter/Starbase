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

/// This thread alone works as an ordinary user until it is dropped, and `root` is that user's: rights
/// say nothing to root, as whom the tests can run. Nothing changes when they don't.
struct Ordinary(bool);
impl Ordinary {
    const ID: u32 = 65534;
    fn at(root: &std::path::Path) -> Ordinary {
        if crate::chown::me().0 != 0 {
            return Ordinary(false);
        }
        fn give(at: &std::path::Path) {
            std::os::unix::fs::chown(at, Some(Ordinary::ID), Some(Ordinary::ID)).unwrap();
            for e in std::fs::read_dir(at).into_iter().flatten().flatten() {
                give(&e.path());
            }
        }
        give(root);
        Ordinary::become_user(Ordinary::ID);
        assert_eq!(crate::chown::me().0, Ordinary::ID);
        Ordinary(true)
    }
    fn become_user(id: u32) {
        // SAFETY: only numbers are passed. The bare call (not libc's own) changes this thread alone.
        let done = unsafe { libc::syscall(libc::SYS_setresuid, -1, id as libc::c_int, -1) };
        assert_eq!(done, 0, "{}", std::io::Error::last_os_error());
    }
}
impl Drop for Ordinary {
    fn drop(&mut self) {
        if self.0 {
            Ordinary::become_user(0);
        }
    }
}

/// Card 692: on Unraid or a NAS the server isn't user 1000, and the folder isn't always /cache.
#[test]
fn a_cache_folder_with_closed_rights_is_named_with_the_right_repair() {
    use std::os::unix::fs::PermissionsExt as _;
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
    let _ordinary = Ordinary::at(&s.root);
    assert!(used.join("thumbs").is_dir(), "control: this user reaches the folder");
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
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Card 692: the folder isn't there, and what it would be made in is the machine's: that one is never
/// to be given away.
#[test]
fn a_cache_folder_that_isnt_there_is_to_be_connected() {
    use std::path::Path;
    let e = std::io::Error::from_raw_os_error(libc::EACCES);
    let words = |cache: &Path, connect: &Path| crate::photos::cache_fault_words(cache, connect, &cache.join("thumbs"), &e);
    for cache in ["/c692-none", "/c692-none/photos", "/mnt/c692-none/photos"] {
        let told = words(Path::new(cache), Path::new(cache));
        assert!(!told.contains("chown") && !told.contains("chmod"), "{told}");
        assert!(told.contains(&format!("Connect a folder of the machine at {cache}:")), "{told}");
    }
    // The one in the data folder: what it would be made in holds the accounts.
    let root = tmp("cache-none");
    let told = words(&root.join("photos-cache"), Path::new("/cache"));
    assert!(told.contains("at /cache:") && !told.contains("chown") && !told.contains("chmod"), "{told}");
    // A connected /cache in which `photos` can't be made is Photos' own.
    let told = words(&root.join("photos"), &root);
    assert!(!told.contains("Connect a folder") && told.contains("its cache folder"), "control: {told}");
    let _ = std::fs::remove_dir_all(root);
}

/// Card 692: without new previews Photos still shows everything it has.
#[test]
fn closed_previews_dont_stop_photos() {
    use std::os::unix::fs::PermissionsExt as _;
    let s = Store { root: tmp("cache-thumbs"), keep: 3, spaces: true };
    let thumbs = s.root.join("cache/thumbs");
    std::fs::create_dir_all(&thumbs).unwrap();
    std::fs::set_permissions(&thumbs, std::fs::Permissions::from_mode(0o555)).unwrap();
    let _ordinary = Ordinary::at(&s.root);
    assert!(std::fs::write(thumbs.join("x"), b"x").is_err(), "control: it is closed");
    let cfg = Config {
        workers: 1,
        child_memory: crate::photos::decode::CHILD_MEMORY,
        rescan: None,
        cache: Some(s.root.join("cache")),
        cache_cap: 1 << 30,
        watch: false,
    };
    let went = Photos::start(&s, cfg).map(|_| ());
    std::fs::set_permissions(&thumbs, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(went, Ok(()));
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
