//! Review of #1321 (card 345 S4, speed): a Look-alikes page no longer works out the person's
//! library again for every request (13 ms -> ~300 ms per page at 100k pictures). The set of ids a
//! page is filtered by is kept per person and used again only while nothing it was worked out
//! from has changed; after a share, a Locked, a library folder switched off or a file taken away
//! (reported by the watcher), the very next request works it out again and the picture is gone.
//!
//! Mutants (chain): `allowed_never_invalidated` (the `fresh` check removed: a kept set is always
//! used) -> `a_file_taken_out_of_the_library_leaves_the_next_page`; `allowed_one_key` (the set
//! kept under one key for everyone, not per person) ->
//! `page_requests_of_two_people_build_each_allowed_set_once`.

use super::given_folder::{copies_in, give, take};
use super::http::{get, send};
use super::lookalike_cache::{allowed_builds, allowed_now, computes};
use super::lookalike_cache_tests::{names, settled, two};
use super::lookalike_keep::owner;
use super::*;
use crate::Shared;
use crate::sharing::{self, Item, Role};
use serde_json::{Value, json};

const LOOKS: &str = "/api/photos/lookalikes";

fn user(app: &Shared, who: &str) -> Option<crate::auth::User> {
    let u = crate::auth::users(&app.store).into_iter().find(|u| u.username == who);
    assert!(u.is_some(), "no user {who}");
    u
}

/// The file id of `p` (the allowed set holds file ids; `two`'s map holds thumbnail keys).
fn id(app: &Shared, p: &str) -> String {
    app.store.synced_index().unwrap().into_iter().find(|(_, q)| q == p).unwrap_or_else(|| panic!("no id for {p}")).0
}

async fn page(app: &Shared, who: &str, offset: usize) -> Value {
    let r = get(app, &format!("{LOOKS}?offset={offset}"), Some(who), &[]).await;
    assert_eq!(r.status, 200, "{who}: {}", r.json);
    r.json
}

/// Ben's two pictures, as the next page shows them to `who`.
fn bens(j: &Value) -> Vec<String> {
    names(j, true).into_iter().filter(|n| n == "a.jpg" || n == "b.jpg").collect()
}

/// (1) Page requests with nothing changed in between work the set out once per person, two people
/// asking in turn (the set is kept per person: one key for everyone makes them push each other
/// out). In a process of its own (card 335): other tests move the visibility count (one count per
/// process) and fill the remembered-answer cache (64 accounts shared by every test's server folder),
/// so that for 120 s no round was quiet. What can still move by itself (a time limit) has the round
/// asked again; a round in which nothing moved must build nothing.
#[tokio::test]
async fn page_requests_of_two_people_build_each_allowed_set_once() {
    if !crate::testapp::alone(module_path!(), "page_requests_of_two_people_build_each_allowed_set_once") {
        return;
    }
    let (app, _) = two("lk-allowed-once").await;
    let (ada, ben) = (owner(&app.store.root, "ada"), owner(&app.store.root, "ben"));
    // Positive controls: each person's page shows what it should.
    assert_eq!(names(&page(&app, "ben", 0).await, false), ["a.jpg", "b.jpg"], "ben's own pair is a stack");
    // Card 548 (James, 24 Dec: "Just show my photos."): the server's owner has her own only.
    assert!(bens(&page(&app, "ada", 0).await).is_empty(), "ben's pictures are not in the owner's library");
    assert_eq!(allowed_now(&app, user(&app, "ada")).await.len(), 1, "her set holds her own z.jpg");
    let pushed = || super::vis_cache::PUSHED_OUT.load(std::sync::atomic::Ordering::SeqCst);
    // Everything the kept set is checked against (`AllowedKept::fresh`) that can move on its own
    // while the round runs: the visibility count, the listing count, the shared cache being
    // cleared, and the person's access view being built again (its own 120 s limit, or another
    // thing moving its key: card 399, run s390d: ben's set was built once more in a quiet round).
    let state = || {
        (
            crate::listcache::vis_start(),
            app.store.listing_epoch(),
            pushed(),
            crate::sharing::builds_at(&app.store.root),
            crate::sharing::access_gen(&app.store.root),
        )
    };
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(120) {
        let _ = (page(&app, "ada", 0).await, page(&app, "ben", 0).await);
        let at = state();
        // The remembered answers' 30 s TTL (vis_cache.rs, by design) must not run out inside the
        // round either: only a round starting with both answers under 20 s old counts.
        let young = |who: &str| {
            let me = user(&app, who);
            super::vis_cache::get(&super::vis_cache::key(&app, &me), at.1).is_some_and(|(t, _)| t.elapsed() < std::time::Duration::from_secs(20))
        };
        if !(young("ada") && young("ben")) {
            continue;
        }
        let before = (allowed_builds(&ada), allowed_builds(&ben));
        for i in 0..6 {
            let j = page(&app, "ada", (i % 2) * 20).await;
            let k = page(&app, "ben", (i % 2) * 20).await;
            if i % 2 == 0 {
                assert!(bens(&j).is_empty(), "ada's page {i}: {j}");
                assert_eq!(names(&k, false), ["a.jpg", "b.jpg"], "ben's page {i}: {k}");
            }
        }
        if state() == at {
            let after = (allowed_builds(&ada), allowed_builds(&ben));
            assert_eq!(after, before, "12 page requests with nothing changed built the library listing again");
            assert!(before.0 >= 1 && before.1 >= 1, "the counter counts: {before:?}");
            return;
        }
    }
    panic!("in 120 s the visibility count or the shared cache never stood still for 12 requests");
}

/// (2a) A server folder with a copy of Ben's b.jpg is given to ada, and later taken back. Each time
/// the very next request has the new set. (Before card 548 this was a share by name, which took
/// ben's picture out of the owner's library; it isn't there any more, and no share can put it there.)
#[tokio::test]
async fn a_folder_given_and_taken_back_changes_the_very_next_page() {
    let (app, th) = two("lk-allowed-share").await;
    let ada = owner(&app.store.root, "ada");
    let dir = "ben/starbase-mounts/Disk";
    let b = copies_in(&app, dir, &["ben/T/a.jpg", "ben/T/b.jpg"]).await[&format!("{dir}/b.jpg")].clone();
    settled(&app).await;
    let thumb = th["ben/T/b.jpg"].clone();
    assert!(bens(&page(&app, "ada", 0).await).is_empty(), "control: nothing of ben's is ada's");
    assert!(!allowed_now(&app, user(&app, "ada")).await.contains(&b), "control: nor in her set");
    let n = allowed_builds(&ada);
    give(&app, dir, "ada", "view").await;
    assert_eq!(bens(&page(&app, "ada", 0).await), ["b.jpg"], "given: on the very next page");
    assert!(allowed_now(&app, user(&app, "ada")).await.contains(&b), "and in her set");
    assert!(allowed_builds(&ada) > n, "the set was worked out again");
    take(&app, dir, "ada").await;
    let j = page(&app, "ada", 0).await;
    assert!(bens(&j).is_empty() && !j.to_string().contains(&thumb), "taken back: gone on the very next page: {j}");
    assert!(!allowed_now(&app, user(&app, "ada")).await.contains(&b), "and from her set");
}

/// (2a, below the routes) No request says that something changed: the share is given and taken back
/// by the bare `sharing::update` alone, and the very next page still follows it. Ada has a server
/// folder of Ben's; his picture in it shared with her by name is only in her Shared with me. The
/// file stays in her file list all the while, so only the visibility count tells the kept answer.
/// Mutant: `listcache::changed()` removed from `sharing::set`.
#[tokio::test]
async fn a_share_given_and_taken_back_below_the_routes_changes_the_very_next_page() {
    let (app, _) = two("lk-allowed-bare").await;
    let dir = "ben/starbase-mounts/Disk";
    let path = format!("{dir}/b.jpg");
    let b = copies_in(&app, dir, &["ben/T/b.jpg"]).await[&path].clone();
    settled(&app).await;
    give(&app, dir, "ada", "view").await;
    let share = |role: &str| sharing::update(&app.store, Item::File(&b), &path, &json!({"people": {"ada": role}}), Role::Owner).unwrap();
    let opens = || sharing::Access::new(&app.store, app.auth, user(&app, "ada").as_ref()).file_paths.contains_key(&b);
    // Asked twice: the second answer is the kept one.
    for _ in 0..2 {
        assert_eq!(bens(&page(&app, "ada", 0).await), ["b.jpg"], "control: the given picture");
        assert!(allowed_now(&app, user(&app, "ada")).await.contains(&b), "control: in her set");
    }
    share("view");
    assert!(opens(), "control: still in her file list");
    assert!(!allowed_now(&app, user(&app, "ada")).await.contains(&b), "shared by name: out of her set at once");
    let j = page(&app, "ada", 0).await;
    assert!(bens(&j).is_empty(), "and off the very next page: {j}");
    share("remove");
    assert!(allowed_now(&app, user(&app, "ada")).await.contains(&b), "taken back: in her set at once");
    assert_eq!(bens(&page(&app, "ada", 0).await), ["b.jpg"], "and on the very next page");
}

/// (2b) Locked: Ben moves b.jpg to Locked; his very next page has no stack and his set no b.jpg.
#[tokio::test]
async fn a_picture_moved_to_locked_leaves_the_very_next_page() {
    let (app, th) = two("lk-allowed-locked").await;
    let (b, thumb) = (id(&app, "ben/T/b.jpg"), th["ben/T/b.jpg"].clone());
    assert_eq!(names(&page(&app, "ben", 0).await, false), ["a.jpg", "b.jpg"], "control");
    let _ = page(&app, "ben", 20).await;
    assert!(allowed_now(&app, user(&app, "ben")).await.contains(&b), "control: b.jpg is in ben's set");
    let r = send(&app, "POST", "/api/photos/locked/add", Some("ben"), &[], &json!({"files": [b]}).to_string()).await;
    assert_eq!(r.json["changed"], json!(1), "{}", r.json);
    let j = page(&app, "ben", 0).await;
    assert!(!j.to_string().contains(&thumb) && !names(&j, true).contains(&"b.jpg".to_string()), "a Locked picture on the very next page: {j}");
    assert!(!allowed_now(&app, user(&app, "ben")).await.contains(&b), "a Locked picture in ben's set");
}

/// (2c) A library folder switched off: Ben turns Photos off for his space; nothing of his is left.
#[tokio::test]
async fn a_library_folder_switched_off_empties_the_very_next_page() {
    let (app, _) = two("lk-allowed-root").await;
    let (a, b) = (id(&app, "ben/T/a.jpg"), id(&app, "ben/T/b.jpg"));
    assert_eq!(names(&page(&app, "ben", 0).await, false), ["a.jpg", "b.jpg"], "control");
    let set = allowed_now(&app, user(&app, "ben")).await;
    assert!(set.contains(&a) && set.contains(&b), "control: ben's set");
    let r = send(&app, "POST", "/api/photos/disable?folder=ben", Some("ben"), &[], "").await;
    assert!(r.status < 300, "{} {}", r.status, r.json);
    let j = page(&app, "ben", 0).await;
    assert!(bens(&j).is_empty(), "his pair on the very next page after Photos was turned off: {j}");
    let set = allowed_now(&app, user(&app, "ben")).await;
    assert!(!set.contains(&a) && !set.contains(&b), "ben's set still holds his pictures");
}

/// (2d) A file taken out of the library by hand (no request, so nothing but the watcher's report
/// tells): the kept answer is served (nothing indexed changed) and the very next page after the
/// report drops the stack. Only the listing epoch moves here, so this is the test that catches a
/// kept set used without its check (`allowed_never_invalidated`).
#[tokio::test]
async fn a_file_taken_out_of_the_library_leaves_the_next_page() {
    let (app, _) = two("lk-allowed-gone").await;
    let ben = owner(&app.store.root, "ben");
    let b = id(&app, "ben/T/b.jpg");
    assert_eq!(names(&page(&app, "ben", 0).await, false), ["a.jpg", "b.jpg"], "control");
    hold_index_lag(&app.store.root);
    let _ = page(&app, "ben", 0).await;
    assert!(allowed_now(&app, user(&app, "ben")).await.contains(&b), "control: b.jpg is in ben's set");
    std::fs::remove_file(app.store.full("ben/T/b.jpg")).unwrap();
    // Unreported: the kept listing still has it (the watcher, not a clock, tells).
    assert_eq!(names(&page(&app, "ben", 0).await, false), ["a.jpg", "b.jpg"], "unreported");
    let (n, built) = (computes(&ben), allowed_builds(&ben));
    app.store.forget_listing("ben/T/b.jpg");
    let j = page(&app, "ben", 0).await;
    assert_eq!(computes(&ben), n, "the kept answer was served: the page's set is what is tested");
    assert!(names(&j, true).is_empty(), "reported: the stack with the gone file is still shown: {j}");
    assert!(allowed_builds(&ben) > built, "the set was worked out again");
    assert!(!allowed_now(&app, user(&app, "ben")).await.contains(&b));
    let _ = std::fs::remove_dir_all(&app.store.root);
}
