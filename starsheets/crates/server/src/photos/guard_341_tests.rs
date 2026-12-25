//! Card 341 (follow-ups of #1026, #1021, #1065): tests that pin guards by route or by rank, each
//! one with a mutant that removes the guard it covers (named in the test's doc comment).

use super::given_folder::{copies_in, give, take};
use super::http::get;
use super::lookalike_cache_tests::{names, settled, two};
use super::shared_privacy_tests::{World, world};
use super::*;
use crate::mounts;
use serde_json::{Value, json};

// ---- best copy: a group where nothing separates the copies ----

fn alike(key: &str) -> best_copy::Version {
    use best_copy::{Fact, FolderKind, Original, People, Version};
    Version {
        key: key.to_string(),
        mine: false,
        owner: None,
        pixels: (4000, 3000),
        scan: Some("s0".into()),
        quality: Fact::Rec(90),
        original: Fact::Rec(Original { yes: true, why: Vec::new(), software: None }),
        people: Fact::Rec(People { names: Vec::new(), rating: None }),
        place: Fact::Rec((1.0, 2.0)),
        notes: Fact::Rec(false),
        folder: FolderKind::Sorted,
        folders: 1,
        size: 5000,
        edit: false,
        tie: String::new(),
        taken: super::best_copy::Fact::None,
    }
}

/// Mutants: the key order removed (the first by index wins), the index tie-break reversed (the
/// last of two equal keys wins). Nothing in this group beats anything else, so the pick is only
/// the order of the keys, then the order the copies came in.
#[test]
fn a_group_of_all_equal_copies_picks_the_first_key_then_the_first_by_index() {
    let vs: Vec<best_copy::Version> = ["k5", "k3", "k1", "k4", "k1", "k2"].iter().map(|k| alike(k)).collect();
    let r = best_copy::rank(&vs, None);
    assert_eq!(r.best, 2, "the smallest key; of the two k1 the first one found");
    assert_eq!(r.order.len(), vs.len());
    assert_eq!(r.order[0], 2);
    assert!(r.won.is_empty(), "nothing was won: {:?}", r.won);
    assert!(r.only.is_empty());
    let given = best_copy::rank(&vs, Some(2));
    assert_eq!((given.best, &given.order), (r.best, &r.order), "the same answer when the best is given");
    // The rest follow in key order (then index): k1(4), k2(5), k3(1), k4(3), k5(0).
    assert_eq!(r.order, [2, 4, 5, 1, 3, 0]);
}

// ---- Photos routes: who may open a picture ----

async fn open_photos(w: &World) {
    for f in ["ada", "ada/Named", "ada/ForCarol", "ada/LinkOnly", "ada/Unshared"] {
        let u = format!("/api/photos/enable?folder={f}");
        assert_eq!(super::http::send(&w.app, "POST", &u, Some("ada"), &[], "").await.status, 200, "{f}");
    }
    let svc = service(&w.app.store).expect("photos service");
    crate::photos::testkit::settle_async(&svc).await;
}

async fn thumb(w: &World, who: Option<&str>, p: &str) -> u16 {
    get(&w.app, &format!("/api/photos/thumb/{}/256", w.id(p)), who, &[]).await.status
}

/// Mutant: `acc.photo_allowed(..)` removed from `viewable` (thumbnail route). bob chose "only
/// these folders" (none of ada's): what is shared with him BY NAME still opens, what only a link
/// gives him does not.
#[tokio::test]
async fn photos_only_mode_opens_a_named_share_and_not_a_link_only_one() {
    let w = world("g341-only-thumb");
    open_photos(&w).await;
    assert_eq!(thumb(&w, Some("bob"), "ada/LinkOnly/c.jpg").await, 200, "control: on the default scope the link gives bob the picture");
    mounts::set_photos_mode(&w.app.store, &w.user("bob"), mounts::PhotosMode::Only).unwrap();
    assert_eq!(thumb(&w, Some("bob"), "ada/Named/a.jpg").await, 200, "named for bob: opens in Only mode");
    assert_eq!(thumb(&w, Some("bob"), "ada/LinkOnly/c.jpg").await, 404, "link only, outside his Photos folders");
    assert_eq!(thumb(&w, Some("bob"), "ada/Unshared/d.jpg").await, 403);
}

/// Mutant: `acc.file_role(..) < View` removed from the thumbnail route. On the default scope
/// every unshared picture of someone else passes `photo_allowed`, so the role alone keeps a
/// signed-in stranger out; a link-only share gives the signed-in person the picture.
#[tokio::test]
async fn a_signed_in_person_opens_a_link_only_share_and_nothing_else_of_anothers() {
    let w = world("g341-link-signed-in");
    open_photos(&w).await;
    assert_eq!(thumb(&w, Some("dave"), "ada/LinkOnly/c.jpg").await, 200, "the link gives dave view");
    assert_eq!(thumb(&w, Some("dave"), "ada/LinkOnly.jpg").await, 200, "also a single picture shared by link");
    for p in ["ada/Unshared/d.jpg", "ada/Named/a.jpg", "ada/ForCarol/b.jpg"] {
        assert_eq!(thumb(&w, Some("dave"), p).await, 403, "dave must not open {p}");
    }
    assert_eq!(thumb(&w, Some("ada"), "ada/Unshared/d.jpg").await, 200, "control: the owner");
}

/// Mutant: the same role check. Anyone not signed in gets nothing, link or not ("anyone signed in
/// with the link": the anonymous visitor is no one). The signed-in control sees the same picture.
#[tokio::test]
async fn an_anonymous_visitor_opens_no_picture_and_sees_an_empty_shared_page() {
    let w = world("g341-anonymous");
    open_photos(&w).await;
    assert_eq!(thumb(&w, Some("dave"), "ada/LinkOnly/c.jpg").await, 200, "control: signed in with the link");
    for p in ["ada/LinkOnly/c.jpg", "ada/LinkOnly.jpg", "ada/Named/a.jpg", "ada/Unshared/d.jpg"] {
        let s = thumb(&w, None, p).await;
        assert!(s == 401 || s == 403, "anonymous got {s} for {p}");
    }
    let g = get(&w.app, "/api/photos/shared", None, &[]).await;
    assert!(
        g.status == 401 || g.status == 403 || (g.status == 200 && g.json["folders"] == json!([]) && g.json["photos"] == json!([])),
        "{} {}",
        g.status,
        g.json
    );
}

/// Mutant: `|| self.shared_with_me_by_name(path)` removed from `photo_allowed`. In "only these
/// folders" mode the Shared page still lists what is shared with bob by name WITH its cover.
#[tokio::test]
async fn photos_only_mode_keeps_a_named_share_and_its_cover_on_the_shared_page() {
    let w = world("g341-only-shared");
    open_photos(&w).await;
    mounts::set_photos_mode(&w.app.store, &w.user("bob"), mounts::PhotosMode::Only).unwrap();
    let g = get(&w.app, "/api/photos/shared", Some("bob"), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let list =
        |k: &str| -> Vec<String> { g.json[k].as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(str::to_string)).collect() };
    assert_eq!(list("folders"), ["Named"], "{}", g.json);
    assert_eq!(list("photos"), ["Named.jpg"], "{}", g.json);
    assert_eq!(g.json["folders"][0]["cover"]["id"], json!(w.id("ada/Named/a.jpg")), "{}", g.json);
    let all = String::from_utf8_lossy(&g.bytes).to_string();
    for not in ["LinkOnly", "Unshared", "ForCarol"] {
        assert!(!all.contains(not), "bob's page shows {not}: {all}");
    }
}

// ---- Look-alikes: two people, the kept allowed-set and the permission count ----

const LOOKS: &str = "/api/photos/lookalikes";

/// ada holds a server folder with a copy of ben's b.jpg and asks FIRST, so an answer holding it is
/// kept; the folder is taken back, and she must lose the picture; given again, the next answer holds
/// it again. (Until card 548 the server's owner had ben's own pictures, and a share by name took
/// them out.) The access view itself leaves a folder out that was taken back, so this no longer
/// catches the visibility count check removed from `vis_cache::get`; these do:
/// `lookalike_allowed_tests::a_library_folder_switched_off_empties_the_very_next_page` and
/// `vis_cache_tests::a_picture_moved_out_of_the_library_or_binned_leaves_people_on_the_next_request`.
#[tokio::test]
async fn the_kept_allowed_set_follows_a_folder_given_and_taken_back() {
    let (app, th) = two("g341-allowed-set").await;
    let dir = "ben/starbase-mounts/Disk";
    let _ = copies_in(&app, dir, &["ben/T/b.jpg"]).await;
    settled(&app).await;
    give(&app, dir, "ada", "view").await;
    let bens = |j: &Value| names(j, true).into_iter().filter(|n| n == "a.jpg" || n == "b.jpg").collect::<Vec<_>>();
    let first = get(&app, LOOKS, Some("ada"), &[]).await.json;
    assert_eq!(bens(&first), ["b.jpg"], "control: the given picture is in her answer: {first}");
    assert!(first.to_string().contains(&th["ben/T/b.jpg"]), "control: paired by its content: {first}");
    take(&app, dir, "ada").await;
    let t = Instant::now();
    loop {
        let j = get(&app, LOOKS, Some("ada"), &[]).await.json;
        if j["refreshing"] == json!(false) && bens(&j).is_empty() {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "the picture stayed in her Look-alikes after the folder was taken back: {j}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    give(&app, dir, "ada", "view").await;
    let j = get(&app, LOOKS, Some("ada"), &[]).await.json;
    assert_eq!(names(&j, true), names(&first, true), "given again: the same answer as at first: {j}");
}
