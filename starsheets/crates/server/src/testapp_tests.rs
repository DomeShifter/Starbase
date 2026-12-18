//! Card 380: test folders go away when the test is done with them. They used to stay in the
//! temporary folder for ever (about 1000 every 10 minutes on the build box), which filled it and
//! made unrelated tests fail with "No space left on device".

use crate::photos;
use crate::testapp::{TestApp, temp_folder};

#[test]
fn a_test_app_leaves_no_folder_behind_when_dropped() {
    let a = TestApp::new().named("c380-drop").build();
    let root = a.store.root.clone();
    std::fs::write(root.join("Letter.txt"), b"x").unwrap();
    // Positive control: the same check sees the folder while the App is alive.
    assert!(root.is_dir(), "the folder exists while the App lives");
    let clone = a.clone();
    drop(a);
    assert!(root.is_dir(), "a copy of the App still holds the folder");
    drop(clone);
    assert!(!root.exists(), "the last copy gone: {} is deleted", root.display());
}

#[test]
fn a_test_app_with_photos_running_leaves_no_folder_behind() {
    let a = TestApp::new().named("c380-photos").background(true).build();
    let root = a.store.root.clone();
    std::fs::create_dir_all(a.store.full("Camera")).unwrap();
    let svc = photos::service(&a.store).expect("photos starts");
    svc.enable("Camera", "").unwrap();
    let t = svc.request_scan("", true, true);
    assert!(svc.wait_scan(t, std::time::Duration::from_secs(30)));
    drop(svc);
    assert!(root.join("Camera").is_dir(), "the folder exists while the App lives");
    drop(a);
    assert!(!photos::is_running(&root), "Photos was stopped first");
    assert!(!root.exists(), "{} is deleted", root.display());
}

#[test]
fn a_temp_folder_is_deleted_when_its_thread_ends() {
    let (path, seen) = std::thread::spawn(|| {
        let p = temp_folder("c380-thread");
        std::fs::write(p.join("a.txt"), b"x").unwrap();
        let seen = p.join("a.txt").is_file();
        (p, seen)
    })
    .join()
    .unwrap();
    assert!(seen, "the folder was there for the thread that made it");
    assert!(!path.exists(), "{} is deleted when the thread ends", path.display());
}

#[test]
fn a_temp_folder_is_deleted_even_when_the_test_panics() {
    let path = std::sync::Arc::new(std::sync::Mutex::new(None));
    let p2 = path.clone();
    let r = std::thread::spawn(move || {
        let p = temp_folder("c380-panic");
        *p2.lock().unwrap() = Some(p);
        panic!("a failing test");
    })
    .join();
    assert!(r.is_err());
    let p = path.lock().unwrap().clone().expect("the thread made a folder");
    assert!(!p.exists(), "{} is deleted after a panic", p.display());
}
