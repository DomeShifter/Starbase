//! Card 586: `GET /api/photos?shared=with_me|drives`: who sees what in the one list of everything
//! shared with me, or everything in my shared drives. Through the real router.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth, sharing};

const WITH_ME: &str = "/api/photos?shared=with_me";
const DRIVES: &str = "/api/photos?shared=drives";
/// The overview's folders and albums.
const PAGE: &str = "/api/photos/shared?limit=1";
/// In the names of what nobody but its owner may read about.
const SECRET: &str = "ZZSECRET";
/// In the names of a drive and all that is in it.
const DRIVE: &str = "ZZDRIVE";

struct World {
    app: Shared,
    album: String,
}

fn put(s: &Store, path: &str, bytes: Vec<u8>) {
    std::fs::create_dir_all(s.full(path).parent().unwrap()).unwrap();
    std::fs::write(s.full(path), bytes).unwrap();
}

fn picture(w: u32, date: &str) -> Vec<u8> {
    with_exif(&jpeg(&halves(w, 20)), &exif_block(1, date, Some(((51, 30, 36), 'N', (0, 7, 12), 'W'))))
}

fn id_of(app: &Shared, path: &str) -> String {
    app.store.synced_index().unwrap().into_iter().find(|(_, p)| p == path).unwrap_or_else(|| panic!("no {path}")).0
}

fn share_folder(app: &Shared, path: &str, people: &[(&str, sharing::Role)]) {
    let id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == path).unwrap().0;
    share(app, sharing::Item::Folder(&id), people, sharing::Role::None);
}

fn share(app: &Shared, item: sharing::Item, people: &[(&str, sharing::Role)], link: sharing::Role) {
    let people = people.iter().map(|(u, r)| (u.to_string(), *r)).collect();
    sharing::set(&app.store, item, &sharing::Share { people, link, ..Default::default() }).unwrap();
}

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    let g = send(app, "POST", uri, Some(who), &[], &body.to_string()).await;
    assert_eq!(g.status, 200, "{uri} by {who}: {}", g.json);
    g
}

/// sboss owns the server; sann shares; sbob is shared with; scem has nothing from anybody.
/// sann's folder Trip (view, its Deep: edit) lies in a private folder with a private picture beside
/// it; one file of One is shared on its own; an album holds a picture of Trip, one of a folder
/// nobody else may see, and one sbob put there himself. Photos reads Deep and One for nobody yet.
async fn world(name: &str) -> World {
    let s = Store { root: tmp(&format!("shared-all-{name}")), keep: 3, spaces: true };
    for (u, n) in [("sboss", "Boss"), ("sann", "Ann"), ("sbob", "Bob"), ("scem", "Cem")] {
        auth::add(&s, u, n, &format!("{u}password1")).unwrap();
    }
    let up = format!("sann/{SECRET}up");
    put(&s, &format!("{up}/Trip/a.jpg"), picture(60, "2024:01:01 10:00:00"));
    put(&s, &format!("{up}/Trip/locked.jpg"), picture(61, "2024:01:02 10:00:00"));
    put(&s, &format!("{up}/Trip/Deep/b.jpg"), picture(62, "2024:01:03 10:00:00"));
    put(&s, &format!("{up}/{SECRET}beside.jpg"), picture(63, "2024:01:04 10:00:00"));
    put(&s, "sann/One/single.jpg", picture(64, "2024:01:05 10:00:00"));
    put(&s, &format!("sann/One/{SECRET}sibling.jpg"), picture(65, "2024:01:06 10:00:00"));
    put(&s, &format!("sann/{SECRET}albums/in_album.jpg"), picture(66, "2024:01:07 10:00:00"));
    put(&s, "sann/Link/by_link.jpg", picture(67, "2024:01:08 10:00:00"));
    put(&s, "sbob/Pics/own.jpg", picture(68, "2024:01:09 10:00:00"));
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for (who, folder) in [("sann", format!("sann/{SECRET}albums")), ("sann", "sann/Link".into()), ("sbob", "sbob/Pics".into())] {
        post(&app, &format!("/api/photos/enable?folder={folder}"), who, json!({})).await;
    }
    use sharing::Role::{Edit, None as Nobody, View};
    share_folder(&app, &format!("{up}/Trip"), &[("sbob", View)]);
    share_folder(&app, &format!("{up}/Trip/Deep"), &[("sbob", Edit)]);
    share(&app, sharing::Item::File(&id_of(&app, "sann/One/single.jpg")), &[("sbob", View)], Nobody);
    let link = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "sann/Link").unwrap().0;
    share(&app, sharing::Item::Folder(&link), &[], View);
    let files = json!([id_of(&app, &format!("{up}/Trip/a.jpg")), id_of(&app, &format!("sann/{SECRET}albums/in_album.jpg"))]);
    let album = post(&app, "/api/photos/albums", "sann", json!({"name": "Best", "files": files})).await.json["id"].as_str().unwrap().to_string();
    post(&app, &format!("/api/photos/albums/sann/{album}/members"), "sann", json!({"members": [["sbob", "editor"]]})).await;
    let own = json!({"files": [id_of(&app, "sbob/Pics/own.jpg")]});
    assert_eq!(post(&app, &format!("/api/photos/albums/sann/{album}/add"), "sbob", own).await.json["added"], 1);
    let locked = json!({"files": [id_of(&app, &format!("{up}/Trip/locked.jpg"))]});
    assert_eq!(post(&app, "/api/photos/locked/add", "sann", locked).await.json["changed"], 1);
    // The folders switched on above are looked through in the background: the tests start after that.
    testkit::settle_async(&service(&app.store).unwrap()).await;
    World { app, album }
}

/// An answer without the names of folders.
fn bare(v: &Value) -> Value {
    match v {
        Value::Object(m) => m.iter().filter(|(k, _)| *k != "folder").map(|(k, v)| (k.clone(), bare(v))).collect(),
        Value::Array(a) => a.iter().map(bare).collect(),
        v => v.clone(),
    }
}

/// Bob asks `url` while the read of `file` after the next `ok` ones fails: the answer, and whether that read came.
///
/// The view that hides names in every answer (`hidepath`) is a kept one, but now and then it is made anew: when
/// a scan ends, or when a read failed in another test. Then ITS read of the file may be the one that fails, and
/// the list's own reads are fine: such an answer must be the whole one or refused (503, as for the locks), and the same read is tried again.
/// Only a folder's name may be missing in it: made without the drive's record, that view hides it.
async fn failing(app: &Shared, url: &str, file: &std::path::Path, ok: usize) -> (Got, bool) {
    let t = Instant::now();
    loop {
        testkit::settle_async(&service(&app.store).unwrap()).await;
        let whole = get(app, url, Some("sbob"), &[]).await;
        assert_eq!((whole.status, &whole.json["incomplete"]), (200, &json!(false)), "control: {url}: {}", whole.json);
        crate::store::fail_read_anywhere(file, ok);
        let g = get(app, url, Some("sbob"), &[]).await;
        let failed = crate::store::end_fail_anywhere(file);
        if !crate::store::failed_in_kept(file) {
            return (g, failed);
        }
        if g.status != 503 {
            assert_eq!((g.status, bare(&g.json)), (200, bare(&whole.json)), "read {ok}, for the kept view");
        }
        assert!(t.elapsed() < Duration::from_secs(60), "{url}: the kept view takes it every time");
    }
}

/// Asks as the page does until the answer no longer says that something waits.
async fn quiet(app: &Shared, url: &str, who: &str) -> Got {
    let t = Instant::now();
    loop {
        let g = get(app, url, Some(who), &[]).await;
        assert_eq!(g.status, 200, "{who}: {}", g.json);
        if g.json["waiting"] == json!(0) {
            return g;
        }
        assert!(t.elapsed() < Duration::from_secs(60), "{who} waits for ever: {}", g.json);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn names(g: &Got) -> Vec<&str> {
    g.json["photos"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect()
}

fn pic<'a>(g: &'a Got, name: &str) -> &'a Value {
    g.json["photos"].as_array().unwrap().iter().find(|p| p["name"] == name).unwrap_or_else(|| panic!("no {name} in {}", g.json))
}

/// `g` and every byte of its answer keep the names only the owner may read.
fn keeps(g: &Got, marker: &str) {
    assert!(!String::from_utf8_lossy(&g.bytes).contains(marker), "{marker} told: {}", g.json);
}

#[tokio::test]
async fn everything_shared_with_me_is_listed_once_with_what_i_may_do() {
    let w = world("once").await;
    let g = quiet(&w.app, &format!("{WITH_ME}&sort=name"), "sbob").await;
    // Not the locked one, not the one by link only, not the one of his own in the album.
    assert_eq!(names(&g), ["a.jpg", "b.jpg", "in_album.jpg", "single.jpg"], "{}", g.json);
    keeps(&g, SECRET);
    let roles: Vec<&Value> = g.json["photos"].as_array().unwrap().iter().map(|p| &p["role"]).collect();
    assert_eq!(roles, ["view", "edit", "view", "view"]);
    for p in g.json["photos"].as_array().unwrap() {
        assert_eq!((&p["owner"], &p["owner_name"]), (&json!("sann"), &json!("Ann")), "{p}");
    }
    // a.jpg is in the album too: the folder shared with him counts, not the album.
    assert_eq!(pic(&g, "a.jpg")["album"], Value::Null);
    let in_album = pic(&g, "in_album.jpg");
    assert_eq!((&in_album["album"], &in_album["folder"]), (&json!(format!("sann/{}", w.album)), &json!("")));
    // Places: where he may edit, and in an album that shows them.
    let placed = |g: &Got| -> Vec<String> {
        g.json["photos"].as_array().unwrap().iter().filter(|p| !p["gps"].is_null()).map(|p| p["name"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(placed(&g), ["b.jpg", "in_album.jpg"]);
    post(&w.app, &format!("/api/photos/albums/sann/{}/settings", w.album), "sann", json!({"show_places": false})).await;
    assert_eq!(placed(&quiet(&w.app, WITH_ME, "sbob").await), ["b.jpg"], "the album hides its places");
    // Photos doesn't read sann's folder One: the file is listed all the same.
    let single = pic(&g, "single.jpg");
    assert_eq!((&single["state"], &single["v"], &single["pid"]), (&json!("unsupported"), &Value::Null, &Value::Null));
    assert!(single["size"].as_u64().unwrap() > 0 && single["modified"].as_i64().unwrap() > 0, "{single}");
}

#[tokio::test]
async fn nothing_shared_enters_a_library_and_nobody_else_gets_it() {
    let w = world("others").await;
    assert_eq!(names(&quiet(&w.app, WITH_ME, "sbob").await).len(), 4, "control");
    let all = get(&w.app, "/api/photos?all=1", Some("sbob"), &[]).await;
    assert_eq!(names(&all), ["own.jpg"], "sbob's All photos: {}", all.json);
    // Being listed for sbob switched Trip on as a share's: sann's own library doesn't grow by it.
    let ann = get(&w.app, "/api/photos?all=1", Some("sann"), &[]).await;
    assert!(!names(&ann).iter().any(|n| ["a.jpg", "b.jpg"].contains(n)), "sann's All photos: {}", ann.json);
    // The server's owner could open it all; nothing of it is shared with them.
    for who in ["scem", "sboss", "sann"] {
        for url in [WITH_ME, DRIVES] {
            let g = quiet(&w.app, url, who).await;
            assert_eq!(names(&g), Vec::<&str>::new(), "{who}: {}", g.json);
            keeps(&g, "jpg");
        }
    }
    assert_eq!(get(&w.app, WITH_ME, None, &[]).await.status, 401);
}

#[tokio::test]
async fn access_that_ended_is_gone_on_the_next_request() {
    let w = world("ended").await;
    quiet(&w.app, WITH_ME, "sbob").await;
    let up = format!("sann/{SECRET}up");
    share_folder(&w.app, &format!("{up}/Trip"), &[]);
    share(&w.app, sharing::Item::File(&id_of(&w.app, "sann/One/single.jpg")), &[], sharing::Role::None);
    let g = get(&w.app, &format!("{WITH_ME}&sort=name"), Some("sbob"), &[]).await;
    // Deep has a share of its own; a.jpg is now reached through the album alone.
    assert_eq!(names(&g), ["a.jpg", "b.jpg", "in_album.jpg"], "{}", g.json);
    let a = pic(&g, "a.jpg");
    assert_eq!((a["album"].is_string(), &a["role"], &a["folder"]), (true, &json!("view"), &json!("")));
    keeps(&g, SECRET);
    share_folder(&w.app, &format!("{up}/Trip/Deep"), &[]);
    post(&w.app, &format!("/api/photos/albums/sann/{}/members", w.album), "sann", json!({"members": []})).await;
    let g = get(&w.app, WITH_ME, Some("sbob"), &[]).await;
    assert_eq!(names(&g), Vec::<&str>::new(), "{}", g.json);
}

#[tokio::test]
async fn more_than_two_hundred_single_pictures_all_come() {
    let s = Store { root: tmp("shared-all-many"), keep: 3, spaces: true };
    for u in ["sboss", "sann", "sbob"] {
        auth::add(&s, u, u, &format!("{u}password1")).unwrap();
    }
    for i in 0..205 {
        put(&s, &format!("sann/Many/p{i:03}.jpg"), vec![b'x'; 10 + i]);
    }
    let ids = s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    for id in ids.keys() {
        share(&app, sharing::Item::File(id), &[("sbob", sharing::Role::View)], sharing::Role::None);
    }
    let g = quiet(&app, &format!("{WITH_ME}&sort=name"), "sbob").await;
    let want: Vec<String> = (0..205).map(|i| format!("p{i:03}.jpg")).collect();
    assert_eq!(names(&g), want);
}

#[tokio::test]
async fn sorted_as_asked_and_a_wrong_question_is_refused() {
    let w = world("sorted").await;
    quiet(&w.app, WITH_ME, "sbob").await;
    // single.jpg isn't read, so its date is its file's: newer than any of the others.
    let taken = ["a.jpg", "b.jpg", "in_album.jpg", "single.jpg"];
    assert_eq!(names(&get(&w.app, WITH_ME, Some("sbob"), &[]).await), taken);
    let back: Vec<&str> = taken.into_iter().rev().collect();
    for more in ["&desc=1", "&sort=name&desc=1"] {
        assert_eq!(names(&get(&w.app, &format!("{WITH_ME}{more}"), Some("sbob"), &[]).await), back, "{more}");
    }
    for bad in ["/api/photos?shared=", "/api/photos?shared=all", "/api/photos?shared=drives&sort=size"] {
        assert_eq!(get(&w.app, bad, Some("sbob"), &[]).await.status, 400, "{bad}");
    }
}

async fn drive(app: &Shared, by: &str, name: &str) -> String {
    let id = post(app, "/api/drives", by, json!({"name": name})).await.json["id"].as_str().unwrap().to_string();
    put(&app.store, &format!("+{id}/{name}.jpg"), picture(70, "2024:02:01 10:00:00"));
    put(&app.store, &format!("+{id}/{name}-sub/{name}-deep.jpg"), picture(71, "2024:02:02 10:00:00"));
    app.store.synced_index().unwrap();
    id
}

async fn members(app: &Shared, id: &str, by: &str, members: Value) {
    let v = get(app, &format!("/api/drives/{id}"), Some(by), &[]).await.json["version"].clone();
    let r = send(app, "PUT", &format!("/api/drives/{id}/members"), Some(by), &[], &json!({"members": members, "version": v}).to_string()).await;
    assert_eq!(r.status, 200, "members: {}", r.json);
}

#[tokio::test]
async fn the_drives_i_am_in_and_no_other() {
    let w = world("drives").await;
    let team = drive(&w.app, "sann", &format!("{DRIVE}team")).await;
    drive(&w.app, "scem", &format!("{DRIVE}other")).await;
    members(&w.app, &team, "sann", json!([["sann", "manager"], ["sbob", "viewer"]])).await;
    let url = format!("{DRIVES}&sort=name");
    let team_pics = [format!("{DRIVE}team-deep.jpg"), format!("{DRIVE}team.jpg")];
    for (who, role) in [("sbob", "view"), ("sann", "owner")] {
        let g = quiet(&w.app, &url, who).await;
        assert_eq!((names(&g), &g.json["incomplete"]), (team_pics.iter().map(String::as_str).collect(), &json!(false)), "{who}: {}", g.json);
        keeps(&g, &format!("{DRIVE}other"));
        for p in g.json["photos"].as_array().unwrap() {
            assert_eq!((&p["role"], &p["drive"], &p["drive_name"]), (&json!(role), &json!(team), &json!(format!("{DRIVE}team"))), "{who}");
        }
        // A drive's pictures are not "shared with me".
        keeps(&quiet(&w.app, WITH_ME, who).await, DRIVE);
        // Nor in anyone's library (its folder counts, for the side menu's rows, do come along).
        let all = get(&w.app, "/api/photos?all=1", Some(who), &[]).await;
        assert!(!names(&all).is_empty() && !names(&all).iter().any(|n| n.contains(DRIVE)), "{who}'s All photos: {}", all.json);
    }
    // Not the server's owner, who is in no drive; nor a mark: another's drive isn't "missing".
    let g = quiet(&w.app, &url, "sboss").await;
    assert_eq!((names(&g).len(), &g.json["incomplete"]), (0, &json!(false)), "{}", g.json);
    keeps(&g, DRIVE);
    members(&w.app, &team, "sann", json!([["sann", "manager"]])).await;
    let g = get(&w.app, &url, Some("sbob"), &[]).await;
    assert_eq!((g.status, names(&g).len(), &g.json["incomplete"]), (200, 0, &json!(false)), "taken out of the drive: {}", g.json);
    keeps(&g, DRIVE);
}

#[tokio::test]
async fn what_is_not_read_yet_says_so() {
    let w = world("reading").await;
    drive(&w.app, "sbob", &format!("{DRIVE}new")).await;
    testkit::settle_async(&service(&w.app.store).unwrap()).await;
    let root = w.app.store.root.clone();
    super::tests::pause_scans(&root);
    for url in [DRIVES, WITH_ME] {
        for look in ["first", "second"] {
            let g = get(&w.app, url, Some("sbob"), &[]).await;
            assert_eq!((g.status, &g.json["reading"]), (200, &json!(true)), "{url}, {look} look: {}", g.json);
            assert!(g.json["waiting"].as_u64().unwrap() >= 1, "{url}, {look} look");
        }
    }
    super::tests::resume_scans(&root);
    assert_eq!(names(&quiet(&w.app, DRIVES, "sbob").await).len(), 2);
    assert_eq!(names(&quiet(&w.app, WITH_ME, "sbob").await).len(), 4);
}

/// The overview's question: only the files shared on their own, in the same shape.
#[tokio::test]
async fn single_ones_alone_when_asked() {
    let w = world("single").await;
    let g = quiet(&w.app, &format!("{WITH_ME}&single=1"), "sbob").await;
    assert_eq!(names(&g), ["single.jpg"], "{}", g.json);
    assert_eq!((&pic(&g, "single.jpg")["role"], &g.json["incomplete"]), (&json!("view"), &json!(false)));
    keeps(&g, SECRET);
}

/// The words AI found are for who reaches the picture itself, not for an album's guests.
#[tokio::test]
async fn an_album_only_picture_has_no_ai_words() {
    let w = world("words").await;
    let svc = service(&w.app.store).unwrap();
    svc.with_db(|ix| tags::set_on(ix, true)).unwrap();
    let g = quiet(&w.app, WITH_ME, "sbob").await;
    let v = |n: &str| pic(&g, n)["v"].as_str().unwrap().to_string();
    let model = svc.tags_model();
    svc.with_db(|ix| {
        for n in ["a.jpg", "in_album.jpg"] {
            tags::retag(ix, &v(n), model, &[("boat".to_string(), 0.3)]).unwrap();
        }
    });
    let g = quiet(&w.app, WITH_ME, "sbob").await;
    assert_eq!((&pic(&g, "a.jpg")["ai"], &pic(&g, "in_album.jpg")["ai"]), (&json!(["boat"]), &Value::Null), "{}", g.json);
}

/// A read that fails for a moment, whichever one it is: the whole list, 503, or (a drive, someone's albums)
/// the rest with `incomplete`; never a short list that doesn't say so, and never more than the whole.
#[tokio::test]
async fn a_failed_read_is_never_a_short_list() {
    let w = world("failed").await;
    let id = drive(&w.app, "sbob", &format!("{DRIVE}mine")).await;
    let svc = service(&w.app.store).unwrap();
    for (url, n) in [(WITH_ME, 4), (DRIVES, 2)] {
        let g = quiet(&w.app, url, "sbob").await;
        assert_eq!((names(&g).len(), &g.json["incomplete"]), (n, &json!(false)), "control");
        library::fail_next_rows(&svc);
        assert_eq!(get(&w.app, url, Some("sbob"), &[]).await.status, 503, "{url}: the index");
        assert_eq!(names(&get(&w.app, url, Some("sbob"), &[]).await).len(), n, "{url}: the next look");
    }
    let meta = w.app.store.meta();
    // (question, file, how many come when the answer is incomplete, whether some read of it must refuse).
    // The shares are read for my own view (503) and again for the view of each album's owner, whose
    // pictures alone are then left out.
    let records = [
        (WITH_ME, 4, meta.join("sharing.json"), 3, true),
        (WITH_ME, 4, super::albums::path_for(&w.app.store, "sann"), 3, false),
        (DRIVES, 2, w.app.store.full(&format!("+{id}/.drive.json")), 0, false),
    ];
    for (url, n, file, rest, refuses) in records {
        let (mut refused, mut short) = (0, 0);
        for ok in 0..20 {
            let (g, failed) = failing(&w.app, url, &file, ok).await;
            let some = g.json["incomplete"] == json!(true);
            let what = format!("{}, read {ok}: {} {}", file.display(), g.status, g.json);
            match g.status {
                503 => refused += 1,
                _ if some => {
                    assert_eq!((g.status, names(&g).len(), &g.json["waiting"]), (200, rest, &json!(0)), "{what}");
                    keeps(&g, SECRET);
                    keeps(&g, DRIVE);
                    short += 1;
                }
                _ => assert_eq!((g.status, names(&g).len()), (200, n), "{what}"),
            }
            if !failed {
                break;
            }
            assert_eq!(names(&quiet(&w.app, url, "sbob").await).len(), n, "{}: the next look", file.display());
        }
        assert!(short > 0 && (refused > 0 || !refuses), "{}: {refused} refused, {short} incomplete", file.display());
    }
}

/// A damaged record or albums file: the rest comes, marked, the same for somebody it doesn't concern.
#[tokio::test]
async fn a_damaged_drive_or_albums_file_leaves_the_rest_and_says_so() {
    let w = world("damaged").await;
    drive(&w.app, "sbob", &format!("{DRIVE}kept")).await;
    let gone = drive(&w.app, "sbob", &format!("{DRIVE}gone")).await;
    quiet(&w.app, DRIVES, "sbob").await;
    std::fs::write(w.app.store.full(&format!("+{gone}/.drive.json")), b"{\"format\": 1,").unwrap();
    std::fs::write(super::albums::path_for(&w.app.store, "sann"), b"{\"albums\": [").unwrap();
    let g = quiet(&w.app, &format!("{DRIVES}&sort=name"), "sbob").await;
    assert_eq!((names(&g), &g.json["incomplete"]), (vec!["ZZDRIVEkept-deep.jpg", "ZZDRIVEkept.jpg"], &json!(true)), "{}", g.json);
    keeps(&g, &format!("{DRIVE}gone"));
    keeps(&g, &gone);
    let g = quiet(&w.app, &format!("{WITH_ME}&sort=name"), "sbob").await;
    assert_eq!((names(&g), &g.json["incomplete"]), (vec!["a.jpg", "b.jpg", "single.jpg"], &json!(true)), "{}", g.json);
    keeps(&g, SECRET);
    for url in [DRIVES, WITH_ME] {
        let g = quiet(&w.app, url, "scem").await;
        assert_eq!((names(&g).len(), &g.json["incomplete"]), (0, &json!(true)), "nobody can say whether it is theirs: {}", g.json);
    }
}

/// "Anyone signed in with the link" opens an album at its address; it is not "shared with me".
#[tokio::test]
async fn an_album_open_by_link_alone_is_not_shared_with_me() {
    let w = world("link").await;
    let files = json!([id_of(&w.app, "sann/Link/by_link.jpg")]);
    let id = post(&w.app, "/api/photos/albums", "sann", json!({"name": format!("{SECRET}open"), "files": files})).await.json["id"].clone();
    let at = format!("/api/photos/albums/sann/{}", id.as_str().unwrap());
    post(&w.app, &format!("{at}/members"), "sann", json!({"people": {}, "link": true})).await;
    let open = get(&w.app, &at, Some("sbob"), &[]).await;
    assert_eq!((open.status, names(&open).len()), (200, 1), "control: it opens at its address: {}", open.json);
    let g = quiet(&w.app, &format!("{WITH_ME}&sort=name"), "sbob").await;
    assert_eq!((names(&g), &g.json["incomplete"]), (vec!["a.jpg", "b.jpg", "in_album.jpg", "single.jpg"], &json!(false)), "{}", g.json);
    keeps(&g, SECRET);
    let page = get(&w.app, PAGE, Some("sbob"), &[]).await;
    assert_eq!(page.json["albums"].as_array().unwrap().len(), 1, "the overview: {}", page.json);
    // Named in it as well: there it is.
    post(&w.app, &format!("{at}/members"), "sann", json!({"people": {"sbob": "viewer"}})).await;
    let g = quiet(&w.app, WITH_ME, "sbob").await;
    assert_eq!(names(&g).len(), 5, "control, named: {}", g.json);
}

/// The overview's folders and albums: albums that can't be read are left out, and the answer says so, the
/// same to somebody it doesn't concern.
#[tokio::test]
async fn the_overview_says_when_someones_albums_cant_be_read() {
    let w = world("overview").await;
    let told = |g: &Got| {
        let n = |k: &str| g.json[k].as_array().unwrap().len();
        (g.status, n("folders"), n("albums"), g.json["incomplete"].clone())
    };
    assert_eq!(told(&get(&w.app, PAGE, Some("sbob"), &[]).await), (200, 1, 1, json!(false)), "control");
    let file = super::albums::path_for(&w.app.store, "sann");
    let (g, failed) = failing(&w.app, PAGE, &file, 0).await;
    assert!(failed, "control: a read failed");
    assert_eq!(told(&g), (200, 1, 0, json!(true)), "one failed read: {}", g.json);
    assert_eq!(told(&get(&w.app, PAGE, Some("sbob"), &[]).await), (200, 1, 1, json!(false)), "the next look");
    std::fs::write(&file, b"{\"albums\": [").unwrap();
    let g = get(&w.app, PAGE, Some("sbob"), &[]).await;
    assert_eq!(told(&g), (200, 1, 0, json!(true)), "damaged: {}", g.json);
    let g = get(&w.app, PAGE, Some("scem"), &[]).await;
    assert_eq!(told(&g), (200, 0, 0, json!(true)), "nobody can say whether it is theirs: {}", g.json);
    keeps(&g, "sann");
}

/// The shares can't be read for a moment, whichever read of them: the whole overview, or `incomplete`, never
/// just nothing.
#[tokio::test]
async fn the_overview_says_when_the_shares_cant_be_read() {
    let w = world("shares").await;
    let cards = |g: &Got| (g.json["folders"].as_array().map(Vec::len), g.json["albums"].as_array().map(Vec::len));
    let whole = (Some(1), Some(1));
    let g = get(&w.app, PAGE, Some("sbob"), &[]).await;
    assert_eq!((cards(&g), &g.json["incomplete"]), (whole, &json!(false)), "control");
    let file = w.app.store.meta().join("sharing.json");
    let mut short = 0;
    for ok in 0..20 {
        let (g, failed) = failing(&w.app, PAGE, &file, ok).await;
        let said = g.status == 503 || g.json["incomplete"] == json!(true);
        assert!(cards(&g) == whole || said, "read {ok}: {} {}", g.status, g.json);
        short += usize::from(g.status == 200 && cards(&g) != whole);
        if !failed {
            break;
        }
    }
    assert!(short > 0, "control: a failed read does leave something out");
    let g = get(&w.app, PAGE, Some("sbob"), &[]).await;
    assert_eq!((cards(&g), &g.json["incomplete"]), (whole, &json!(false)), "the next look");
}

/// The list of my drives never leaves one out without saying so, whichever read of its record fails.
#[tokio::test]
async fn the_list_of_drives_says_when_a_record_cant_be_read() {
    let w = world("drivelist").await;
    drive(&w.app, "sbob", &format!("{DRIVE}kept")).await;
    let gone = drive(&w.app, "sbob", &format!("{DRIVE}gone")).await;
    let told = |g: &Got| {
        let n: Vec<String> = g.json["drives"].as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap().to_string()).collect();
        (g.status, n, g.json["incomplete"].clone())
    };
    let (both, kept) = (vec![format!("{DRIVE}gone"), format!("{DRIVE}kept")], vec![format!("{DRIVE}kept")]);
    let list = "/api/drives";
    assert_eq!(told(&get(&w.app, list, Some("sbob"), &[]).await), (200, both.clone(), json!(false)), "control");
    let record = w.app.store.full(&format!("+{gone}/.drive.json"));
    let mut short = 0;
    for ok in 0..20 {
        let (g, failed) = failing(&w.app, list, &record, ok).await;
        let (status, names, incomplete) = told(&g);
        assert!((status, &names) == (200, &both) || incomplete == json!(true), "read {ok}: {}", g.json);
        short += usize::from(names == kept);
        if !failed {
            break;
        }
    }
    assert!(short > 0, "control: a failed read does leave the drive out");
    std::fs::write(&record, b"{\"format\": 1,").unwrap();
    let g = get(&w.app, list, Some("sbob"), &[]).await;
    assert_eq!(told(&g), (200, kept, json!(true)), "damaged: {}", g.json);
    keeps(&g, &gone);
    let g = get(&w.app, list, Some("scem"), &[]).await;
    assert_eq!(told(&g), (200, Vec::new(), json!(true)), "nobody can say whether it is theirs: {}", g.json);
    keeps(&g, DRIVE);
}

/// What is locked can't be read, at whichever read of it: a locked picture of an album stays away,
/// for the whole answer is refused.
#[tokio::test]
async fn a_locked_picture_in_an_album_never_shows_when_the_locks_cant_be_read() {
    let w = world("locks").await;
    // Listed once while Trip is shared, so that Photos reads it: an album shows only what is read.
    quiet(&w.app, WITH_ME, "sbob").await;
    share_folder(&w.app, &format!("sann/{SECRET}up/Trip"), &[]);
    assert!(names(&quiet(&w.app, WITH_ME, "sbob").await).contains(&"a.jpg"), "control: it is in the album");
    let locked = json!({"files": [id_of(&w.app, &format!("sann/{SECRET}up/Trip/a.jpg"))]});
    post(&w.app, "/api/photos/locked/add", "sann", locked).await;
    assert!(!names(&quiet(&w.app, WITH_ME, "sbob").await).contains(&"a.jpg"), "control: locked");
    let file = w.app.store.meta().join("locked.json");
    assert!(file.is_file(), "{}", file.display());
    let mut said = 0;
    for ok in 0..20 {
        let (g, failed) = failing(&w.app, WITH_ME, &file, ok).await;
        keeps(&g, "a.jpg");
        assert_eq!(g.status, if failed { 503 } else { 200 }, "read {ok}: {}", g.json);
        said += usize::from(failed);
        if !failed {
            break;
        }
    }
    assert!(said > 1, "control: read for my own view and again for the album: {said}");
}
