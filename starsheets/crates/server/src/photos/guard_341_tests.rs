//! Card 341 (follow-ups of #1026, #1021, #1065): tests that pin guards by route or by rank, each
//! one with a mutant that removes the guard it covers (named in the test's doc comment).

use super::http::get;
use super::lookalike_cache_tests::{names, two};
use super::shared_privacy_tests::{World, world};
use super::*;
use crate::mounts;
use crate::sharing::{self, Item, Role};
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
        oldest_s: 1_600_000_000,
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

/// Mutant: the kept library answer not thrown away when who-may-see-what changes (the
/// visibility count check `*g == crate::listcache::vis_start()` removed in `vis_cache::get`; card
/// 345 S4 moved Look-alikes' allowed set onto that per-account memory). ada (the server's owner)
/// asks FIRST, so an answer holding ben's pictures is kept; ben then shares T with ada BY NAME
/// (through the route), which takes it out of her library (card 345 S4, James 19 Dec), and ada
/// must lose ben's pictures. Then ben's share is taken back WITHOUT any request (the store call a
/// request makes), and the next answer holds ben's picture again.
///
/// ada's Look-alikes hold ONE of ben's pictures, b.jpg, never a.jpg: her own z.jpg is the best of
/// the group, and a group takes only pictures confirmed directly against its best
/// (`lookalike_route::stars`); a.jpg is paired only with b.jpg ("saved"), so it joins no group.
/// Not this slice's rule: a.jpg IS in her library (`Visible::library_listing`), checked below.
#[tokio::test]
async fn the_kept_allowed_set_follows_a_share_given_and_taken_back() {
    let (app, th) = two("g341-allowed-set").await;
    let bens = |j: &Value| names(j, true).into_iter().filter(|n| n == "a.jpg" || n == "b.jpg").collect::<Vec<_>>();
    let first = get(&app, LOOKS, Some("ada"), &[]).await.json;
    assert_eq!(bens(&first), ["b.jpg"], "control: the owner sees ben's unshared picture: {first}");
    assert!(first.to_string().contains(&th["ben/T/b.jpg"]), "control: ben's b.jpg is paired in her answer: {first}");
    {
        // Both of ben's pictures are in ada's library: a.jpg is left out of the groups only.
        let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ada");
        let acc = sharing::Access::new(&app.store, app.auth, me.as_ref());
        // `routes::library` (also on main, so the fail-first build compiles): nothing is shared
        // by name yet, so it lists what `Visible::library_listing` lists here.
        let lib = super::routes::library(&app, &acc);
        assert!(lib.ids.contains_key("ben/T/a.jpg") && lib.ids.contains_key("ben/T/b.jpg"), "{:?}", lib.ids);
    }
    let _ = (app.store.synced_index(), app.store.synced_folders());
    let b = json!({"people": {"ada": "view"}}).to_string();
    let g = super::http::send(&app, "POST", "/api/folders/sharing?path=ben%2FT", Some("ben"), &[], &b).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let t = Instant::now();
    loop {
        let j = get(&app, LOOKS, Some("ada"), &[]).await.json;
        if j["refreshing"] == json!(false) && bens(&j).is_empty() && names(&j, true).contains(&"c.jpg".to_string()) {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "ben's pictures shared with ada by name stayed in her Look-alikes: {j}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Taken back below the routes: only the permission count tells the kept answer.
    let fid = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "ben/T").expect("ben/T").0;
    sharing::update(&app.store, Item::Folder(&fid), "ben/T", &json!({"people": {"ada": "remove"}}), Role::Owner).unwrap();
    let j = get(&app, LOOKS, Some("ada"), &[]).await.json;
    assert_eq!(bens(&j), ["b.jpg"], "ada never got ben's picture back after the share was taken back: {j}");
    assert_eq!(names(&j, true), names(&first, true), "the same answer as before the share: {j}");
}
