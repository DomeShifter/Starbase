//! Sharing rules through the real router, as NON-owners (card 159 step A0, with card 164): who
//! may share, the per-person diff, owner-only settings, deleted accounts and saves at once.

use serde_json::{Value, json};

use super::*;
use crate::Shared;
use crate::tests::{Got, cookie_of, owned, post, send};

struct World {
    app: Shared,
    ip: String,
    boss: String,
    /// ann can change, cat can comment, vic can view, eve has no access; dan has an account.
    ann: String,
    cat: String,
    vic: String,
    eve: String,
    file: String,
}

async fn world() -> World {
    let (app, ip, boss) = owned().await;
    let mut c = Vec::new();
    for who in ["ann", "cat", "vic", "eve", "dan"] {
        let g = post(&app, &ip, "/api/users", &boss, json!({"username": who, "name": who, "password": format!("{who}password")})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        c.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": who, "password": format!("{who}password")})).await));
    }
    let file = send(&app, &ip, "POST", "/api/files?name=Sums.xlsx", &boss, &[], b"sheet".to_vec()).await.json["id"].as_str().unwrap().to_string();
    let w = World { app, ip, boss, ann: c[0].clone(), cat: c[1].clone(), vic: c[2].clone(), eve: c[3].clone(), file };
    let g = w
        .save(
            &w.boss.clone(),
            json!({"people": {"ann": "edit", "cat": "comment", "vic": "view"}, "keep_location": true,
        "public": {"on": true, "expires": "2099-01-31", "password": "secretpassword"}}),
        )
        .await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    w
}

impl World {
    async fn save(&self, who: &str, body: Value) -> Got {
        post(&self.app, &self.ip, &format!("/api/files/{}/sharing", self.file), who, body).await
    }
    fn now(&self) -> Value {
        describe(&self.app.store, Item::File(&self.file), "boss/Sums.xlsx", Role::Owner)
    }
}

fn people(v: &Value) -> Vec<(String, String)> {
    v["people"].as_array().unwrap().iter().map(|p| (p["username"].as_str().unwrap().into(), p["role"].as_str().unwrap().into())).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[tokio::test]
async fn a_co_editor_shares_a_diff_and_the_owners_public_link_stays() {
    let w = world().await;
    let before = w.now();
    // Ann (can change) adds Dan and opens General access up to her own role.
    let g = w.save(&w.ann, json!({"people": {"dan": "edit"}, "link": "edit"})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    let want = pairs(&[("boss", "owner"), ("ann", "edit"), ("cat", "comment"), ("vic", "view"), ("dan", "edit")]);
    assert_eq!(people(&g.json), want, "the reply holds the fresh list, everyone else untouched");
    assert_eq!(g.json["skipped"], json!([]));
    let after = w.now();
    assert_eq!(after["public"], before["public"], "token, expiry and password are the owner's");
    assert_eq!(after["public"]["has_password"], true);
    assert_eq!(after["keep_location"], true);
    // She changes and removes people (not the owner).
    let g = w.save(&w.ann, json!({"people": {"vic": "comment", "cat": "remove"}})).await;
    assert_eq!(people(&g.json), pairs(&[("boss", "owner"), ("ann", "edit"), ("vic", "comment"), ("dan", "edit")]), "Vic keeps his place");
    // The old whole-record request (what today's Share dialog sends) still works for her, and
    // sending the owner-only settings back unchanged changes nothing.
    let old = json!({"people": {"ann": "edit", "vic": "comment", "dan": "view"}, "link": "view", "keep_location": true,
        "public": {"on": true, "expires": "2099-01-31", "no_download": false}});
    let g = w.save(&w.ann, old).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(people(&g.json).last().unwrap(), &("dan".to_string(), "view".to_string()));
    assert_eq!(w.now()["public"], before["public"], "the co-editor's save kept the owner's public link");
}

#[tokio::test]
async fn owner_only_settings_and_the_owner_are_refused_for_co_editors() {
    let w = world().await;
    let before = w.now();
    let cases = [
        (json!({"keep_location": false}), "Only the owner can change whether photo locations are shared."),
        (json!({"public": {"on": false}}), "Only the owner can change the public link."),
        (json!({"public": {"on": true, "password": ""}}), "Only the owner can change the public link."),
        (json!({"public": {"on": true, "expires": "2100-01-01"}}), "Only the owner can change the public link."),
        (json!({"public": {"on": true, "no_download": true}}), "Only the owner can change the public link."),
        (json!({"public": {"password": "newpassword1"}}), "Only the owner can change the public link."),
        (json!({"people": {"boss": "view"}}), "Nobody can change or remove the owner."),
        (json!({"people": {"boss": "remove"}}), "Nobody can change or remove the owner."),
    ];
    for (body, why) in cases {
        let g = w.save(&w.ann, body.clone()).await;
        assert_eq!((g.status, g.json["error"].as_str()), (403, Some(why)), "{body}");
    }
    // `public` without `on` changes nothing for a co-editor (it is not "turn it off").
    assert_eq!(w.save(&w.ann, json!({"public": {}})).await.status, 200);
    assert_eq!(w.now(), before);
    // A refused request changes nothing at all, not even its allowed parts.
    let g = w.save(&w.ann, json!({"people": {"dan": "view"}, "keep_location": false})).await;
    assert_eq!(g.status, 403);
    assert_eq!(w.now(), before);
    // The owner may change them all.
    let g = w.save(&w.boss, json!({"keep_location": false, "public": {"on": false}})).await;
    assert_eq!((g.status, g.json["keep_location"].clone(), g.json["public"]["on"].clone()), (200, json!(false), json!(false)));
}

#[tokio::test]
async fn viewers_commenters_and_strangers_may_not_share() {
    let w = world().await;
    let before = w.now();
    for who in [&w.vic, &w.cat] {
        let g = w.save(who, json!({"people": {"dan": "view"}})).await;
        assert_eq!((g.status, g.json["error"].as_str()), (403, Some(starbase_design::share_rule::NOT_YOURS)));
        let g = w.save(who, json!({"link": "view"})).await;
        assert_eq!(g.status, 403);
    }
    assert_eq!(w.save(&w.eve, json!({"people": {"eve": "edit"}})).await.status, 403, "no access at all");
    assert_eq!(w.now(), before);
    // A role the server doesn't know is a bad request, not a promotion.
    assert_eq!(w.save(&w.ann, json!({"people": {"dan": "owner"}})).await.status, 400);
}

#[tokio::test]
async fn a_deleted_account_never_blocks_a_save() {
    let w = world().await;
    // An account that is gone but still on the list (as an older server could leave it).
    let mut s = get(&w.app.store, Item::File(&w.file));
    s.people.push(("ghost".into(), Role::View));
    set(&w.app.store, Item::File(&w.file), &s).unwrap();
    // The old dialog sends everyone back, the ghost too: saved, ghost left out with a note.
    let g = w.save(&w.ann, json!({"people": {"ann": "edit", "cat": "comment", "vic": "edit", "ghost": "view"}})).await;
    assert_eq!((g.status, g.json["skipped"].clone()), (200, json!(["ghost"])), "{:?}", g.json);
    assert!(g.json["note"].as_str().unwrap().starts_with("ghost no longer has an account here"));
    assert!(people(&g.json).contains(&("vic".into(), "edit".into())), "the rest of the save landed");
    // Remove clears it; a new name nobody has is still refused.
    let g = w.save(&w.ann, json!({"people": {"ghost": "remove"}})).await;
    assert!(!people(&g.json).iter().any(|(u, _)| u == "ghost"), "{:?}", g.json);
    assert_eq!(w.save(&w.ann, json!({"people": {"nobody": "view"}})).await.status, 400);
    assert_eq!(w.save(&w.ann, json!({"people": {"nobody": "remove"}})).await.status, 200, "removing an unknown account is fine");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_people_saving_at_once_both_land_person_by_person() {
    let w = world().await;
    for _ in 0..20 {
        let (a, b) = tokio::join!(w.save(&w.ann, json!({"people": {"dan": "edit"}})), w.save(&w.boss, json!({"people": {"vic": "comment"}})));
        assert_eq!((a.status, b.status), (200, 200));
        let now = people(&w.now());
        assert!(now.contains(&("dan".into(), "edit".into())) && now.contains(&("vic".into(), "comment".into())), "{now:?}");
        let (a, b) = tokio::join!(w.save(&w.ann, json!({"people": {"dan": "remove"}})), w.save(&w.boss, json!({"people": {"vic": "view"}})));
        assert_eq!((a.status, b.status), (200, 200));
        assert!(!people(&w.now()).iter().any(|(u, _)| u == "dan"));
    }
}

#[tokio::test]
async fn folders_follow_the_same_rules() {
    let w = world().await;
    let url = "/api/folders/sharing?path=boss%2FTeam";
    assert_eq!(post(&w.app, &w.ip, "/api/folders?path=boss&name=Team", &w.boss, json!({})).await.status, 201, "folder made");
    assert_eq!(post(&w.app, &w.ip, url, &w.boss, json!({"people": {"ann": "edit", "vic": "view"}})).await.status, 200);
    let g = post(&w.app, &w.ip, url, &w.ann, json!({"people": {"dan": "view"}, "link": "comment"})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert_eq!(g.json["link"], "comment");
    let g = post(&w.app, &w.ip, url, &w.ann, json!({"keep_location": true})).await;
    assert_eq!((g.status, g.json["error"].as_str()), (403, Some("Only the owner can change whether photo locations are shared.")));
    assert_eq!(post(&w.app, &w.ip, url, &w.ann, json!({"public": {"on": true}})).await.status, 403);
    assert_eq!(post(&w.app, &w.ip, url, &w.vic, json!({"people": {"dan": "edit"}})).await.status, 403);
}

/// Card 187: the cached permission view is per person, and a share removed counts on the very
/// next request (no stale view is reused).
#[tokio::test]
async fn cached_views_are_per_person_and_a_removed_share_counts_at_once() {
    let w = world().await;
    let who = |c: &str| {
        let tok = c.split(';').next().unwrap().split_once('=').unwrap().1;
        crate::auth::session_user(&w.app.store, tok).unwrap()
    };
    let (vic, eve) = (who(&w.vic), who(&w.eve));
    let store = &w.app.store;
    // vic may view, eve may not; asking twice gives the same answer (from the cache).
    for _ in 0..2 {
        assert!(Access::cached(store, true, Some(&vic), true).file_role(&w.file) >= Role::View);
        assert!(Access::cached(store, true, Some(&eve), true).file_role(&w.file) < Role::View, "eve never gets vic's view");
    }
    let before = Access::cached(store, true, Some(&vic), true);
    assert!(Arc::ptr_eq(&before, &Access::cached(store, true, Some(&vic), true)), "served from the cache");
    // The owner takes vic off the file: the very next view says no.
    let g = w.save(&w.boss.clone(), json!({"people": {"vic": "remove"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    assert!(Access::cached(store, true, Some(&vic), true).file_role(&w.file) < Role::View, "a removed share counts at once");
    assert!(Access::cached(store, true, Some(&eve), true).file_role(&w.file) < Role::View);
}

/// Card 159 step B: changing a person to view only, or removing them, counts on their very next
/// request through the router: a view-only person's save is refused and the file is unchanged; a
/// removed person can no longer open it.
#[tokio::test]
async fn view_only_cannot_write_and_removal_counts_at_once() {
    let w = world().await;
    let put = |who: String, body: &'static [u8]| {
        let (app, ip, file) = (w.app.clone(), w.ip.clone(), w.file.clone());
        async move { send(&app, &ip, "PUT", &format!("/api/files/{file}"), &who, &[("if-match", "*")], body.to_vec()).await }
    };
    let open = |who: String| {
        let (app, ip, file) = (w.app.clone(), w.ip.clone(), w.file.clone());
        async move { send(&app, &ip, "GET", &format!("/api/files/{file}"), &who, &[], vec![]).await }
    };
    assert_eq!(put(w.ann.clone(), b"by ann").await.status, 200, "an editor saves");
    assert!(put(w.vic.clone(), b"by vic").await.status >= 400, "a viewer is refused");
    // ann becomes view only: her next save is refused, the file keeps her last save.
    assert_eq!(w.save(&w.boss, json!({"people": {"ann": "view"}})).await.status, 200);
    assert!(put(w.ann.clone(), b"by ann again").await.status >= 400, "view only now");
    assert_eq!(open(w.ann.clone()).await.bytes, b"by ann", "she can still read it");
    // Removed: the very next open is refused.
    assert_eq!(w.save(&w.boss, json!({"people": {"ann": "remove"}})).await.status, 200);
    assert!(open(w.ann.clone()).await.status >= 400, "removed at once");
    assert!(!people(&w.now()).iter().any(|(u, _)| u == "ann"));
}

// ---- card 237: when something was shared, when a public link ends

/// True when a recorded moment (seconds) is within a minute of now.
fn is_now(v: &Value) -> bool {
    v.as_f64().is_some_and(|d| (crate::store::now() - d).abs() < 60.0)
}

fn since_of(v: &Value, who: &str) -> Option<f64> {
    v["people"].as_array().unwrap().iter().find(|p| p["username"] == who).and_then(|p| p["since"].as_f64())
}

/// Rewrites a file's record in sharing.json by hand (to age a date, or drop it as an older server would).
fn edit_record(w: &World, f: impl FnOnce(&mut Value)) {
    let path = w.app.store.meta().join("sharing.json");
    let mut all: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    f(&mut all["files"][&w.file]);
    std::fs::write(&path, all.to_string()).unwrap();
}

#[tokio::test]
async fn a_link_role_change_keeps_its_date_and_off_then_on_gets_a_new_one() {
    let w = world().await;
    assert_eq!(w.save(&w.boss.clone(), json!({"link": "view"})).await.status, 200);
    edit_record(&w, |r| r["link_since"] = json!(86400.0 * 365.0));
    let g = w.save(&w.boss.clone(), json!({"link": "edit"})).await;
    assert_eq!((g.json["link"].as_str(), g.json["link_since"].as_f64()), (Some("edit"), Some(86400.0 * 365.0)), "a role change keeps the date");
    let g = w.save(&w.boss.clone(), json!({"link": "none"})).await;
    assert!(g.json["link_since"].is_null(), "off: no date");
    let g = w.save(&w.boss.clone(), json!({"link": "view"})).await;
    assert!(is_now(&g.json["link_since"]), "off then on is a new share: {}", g.json["link_since"]);
}

#[tokio::test]
async fn a_link_with_no_recorded_date_stays_dateless_after_a_role_change() {
    let w = world().await;
    assert_eq!(w.save(&w.boss.clone(), json!({"link": "view"})).await.status, 200);
    edit_record(&w, |r| {
        r.as_object_mut().unwrap().remove("link_since");
    });
    assert!(w.now()["link_since"].is_null());
    let g = w.save(&w.boss.clone(), json!({"link": "comment"})).await;
    assert_eq!(g.json["link"], "comment");
    assert!(g.json["link_since"].is_null(), "an older link gets no made-up date: {}", g.json["link_since"]);
}

#[tokio::test]
async fn a_new_share_gets_a_date_and_a_role_change_keeps_it() {
    let w = world().await;
    let n = w.now();
    assert!(is_now(&json!(since_of(&n, "ann"))));
    assert_eq!(since_of(&n, "boss"), None, "the owner was not 'shared with'");
    assert!(is_now(&n["public"]["since"]));
    assert_eq!(n["public"]["expires"], "2099-01-31", "the link end already existed and is reused");
    // Make Vic's date old, change his role: the date stays.
    let path = w.app.store.meta().join("sharing.json");
    let raw = std::fs::read_to_string(&path).unwrap();
    let mut all: Value = serde_json::from_str(&raw).unwrap();
    let list = all["files"][&w.file]["people"].as_array_mut().unwrap();
    list.iter_mut().find(|p| p["username"] == "vic").unwrap()["since"] = json!(86400.0 * 365.0);
    std::fs::write(&path, all.to_string()).unwrap();
    assert_eq!(since_of(&w.now(), "vic"), Some(86400.0 * 365.0));
    let g = w.save(&w.boss.clone(), json!({"people": {"vic": "edit", "dan": "view"}})).await;
    assert_eq!(g.status, 200);
    assert_eq!(since_of(&g.json, "vic"), Some(86400.0 * 365.0), "a role change keeps the date");
    assert!(is_now(&json!(since_of(&g.json, "dan"))), "a new person gets today");
    // Turning General access on stamps it; a later change of its role keeps the stamp.
    assert!(w.now()["link_since"].is_null());
    let g = w.save(&w.boss.clone(), json!({"link": "view"})).await;
    assert!(is_now(&g.json["link_since"]));
}

#[tokio::test]
async fn an_old_share_without_dates_loads_and_shows_none() {
    let w = world().await;
    // Rewrite the files as an older server wrote them: no dates anywhere.
    let sp = w.app.store.meta().join("sharing.json");
    let mut all: Value = serde_json::from_str(&std::fs::read_to_string(&sp).unwrap()).unwrap();
    for p in all["files"][&w.file]["people"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("since");
    }
    std::fs::write(&sp, all.to_string()).unwrap();
    let lp = w.app.store.meta().join("publiclinks.json");
    let mut links: Value = serde_json::from_str(&std::fs::read_to_string(&lp).unwrap()).unwrap();
    for (_, l) in links.as_object_mut().unwrap() {
        l.as_object_mut().unwrap().remove("created");
    }
    std::fs::write(&lp, links.to_string()).unwrap();
    let n = w.now();
    assert_eq!(since_of(&n, "ann"), None);
    assert!(n["public"]["since"].is_null());
    assert_eq!(n["public"]["expires"], "2099-01-31");
    assert_eq!(people(&n).len(), 4);
    // Saving something else must not invent a date for them.
    let g = w.save(&w.boss.clone(), json!({"people": {"dan": "view"}})).await;
    assert_eq!(since_of(&g.json, "ann"), None, "no made-up date for an old share");
    assert!(is_now(&json!(since_of(&g.json, "dan"))));
}

#[tokio::test]
async fn dates_survive_a_restart_and_only_people_with_access_read_them() {
    let w = world().await;
    let want = w.now();
    // The server holds no copy in memory: everything is read back from disk, as after a restart.
    let again = describe(&w.app.store, Item::File(&w.file), "boss/Sums.xlsx", Role::Owner);
    assert_eq!(again, want);
    assert_eq!(parse(&load(&w.app.store)["files"][&w.file]).since.len(), 3);
    let url = format!("/api/files/{}/sharing", w.file);
    let got = send(&w.app, &w.ip, "GET", &url, &w.vic, &[], vec![]).await;
    assert_eq!(got.status, 200, "{:?}", got.json);
    assert!(is_now(&json!(since_of(&got.json, "ann"))), "{:?}", got.json);
    let got = send(&w.app, &w.ip, "GET", &url, &w.eve, &[], vec![]).await;
    assert_eq!(got.status, 403, "someone with no access cannot read who it is shared with, or when");
}

/// Card 312 S2 review 1: the kept view (`Access::cached`, warmed as a request would) against a
/// fresh build, in every field that decides access. Review 2: a hand edit is noticed by the file
/// stamp, re-read at most once a second, so the kept view may lag by up to ~1 s; it must match
/// within 2 s.
fn kept_is_fresh(store: &Store, user: &User, step: &str) {
    let fresh = Access::new(store, true, Some(user));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut kept = Access::cached(store, true, Some(user), false);
    while std::time::Instant::now() < deadline
        && (kept.private_roots != fresh.private_roots || kept.view_roots != fresh.view_roots || kept.file_paths != fresh.file_paths)
    {
        std::thread::sleep(std::time::Duration::from_millis(50));
        kept = Access::cached(store, true, Some(user), false);
    }
    assert_eq!(kept.private_roots, fresh.private_roots, "{step}: kept view's linked folders");
    assert_eq!(kept.view_roots, fresh.view_roots, "{step}: kept view's view-only folders");
    assert_eq!(kept.file_paths, fresh.file_paths, "{step}: kept view's files");
    assert_eq!(kept.hidden, fresh.hidden, "{step}: kept view's hidden files");
    assert_eq!(kept.shared_folders, fresh.shared_folders, "{step}: kept view's shared folders");
}

/// Card 312 S2 review 1 (data review, round 1): mounts.json is edited by hand
/// (docs/install/docker.md), which moves no `access_gen`. A grant taken back that way, the
/// folder still mounted, must not keep granting in a kept view; nor may a view-only choice put
/// in mount-access.json by hand be missed. Fails on main (and on round 1) at the kept-view
/// asserts in `kept_is_fresh`.
#[tokio::test]
async fn review_grant_removed_by_hand_in_mounts_json() {
    let (app, ip, boss) = owned().await;
    let made = post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword1"})).await;
    assert_eq!(made.status, 200, "make ann: {}", made.json);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword1"})).await);
    let linked = "ann/starbase-mounts/Media";
    std::fs::create_dir_all(app.store.full(linked)).unwrap();
    let me = crate::auth::users(&app.store).into_iter().find(|u| u.username == "ann").unwrap();
    let key = crate::mounts::account_key(&app.store, &me).unwrap();
    let grants = app.store.meta().join("mounts.json");
    app.store.save_json(&grants, &json!({ key: { "mm": linked } })).unwrap();
    crate::mounts::fake_mount(&app.store, linked);
    let up = send(&app, &ip, "POST", "/api/files?name=Warm.txt", &ann, &[], b"x".to_vec()).await;
    assert!(up.status < 300, "upload: {}", up.json);
    kept_is_fresh(&app.store, &me, "mounted grant");
    let warm = Access::cached(&app.store, true, Some(&me), false);
    assert!(warm.private_roots.iter().any(|r| r == linked), "the grant counts while given: {:?}", warm.private_roots);

    // View only, set by hand in mount-access.json.
    let view_only = serde_json::to_vec(&json!({ linked: { "ann": "view" } })).unwrap();
    std::fs::write(app.store.meta().join("mount-access.json"), view_only).unwrap();
    kept_is_fresh(&app.store, &me, "view only set by hand in mount-access.json");

    // The grant taken back by hand, the folder still mounted.
    std::fs::write(&grants, b"{}").unwrap();
    kept_is_fresh(&app.store, &me, "grant removed by hand in mounts.json");
    let kept = Access::cached(&app.store, true, Some(&me), false);
    assert!(kept.private_roots.is_empty(), "a grant removed by hand still counts: {:?}", kept.private_roots);
    let _ = std::fs::remove_dir_all(&app.store.root);
}
