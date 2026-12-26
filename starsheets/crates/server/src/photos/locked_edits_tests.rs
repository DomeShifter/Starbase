//! The edits beside a picture (`photo.jpg.xmp`) follow the picture into Locked: in lists, by id,
//! in a zip and through a public link they are where the picture is, and nowhere else.

use super::http::{Got, get, send};
use super::*;
use crate::{Shared, auth, mounts, sharing};

const PASSWORD: &str = "longpassword";

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

struct Set {
    app: Shared,
    owner: String,
}

/// `owner`'s folder Trip (a name no other test uses: who has Locked open is kept by name) with
/// `names` in it, shared with bob as "Can view".
async fn set(owner: &str, names: &[&str]) -> Set {
    let s = Store { root: tmp(owner), keep: 3, spaces: true };
    for u in ["boss", owner, "bob"] {
        auth::add(&s, u, u, PASSWORD).unwrap();
        std::fs::create_dir_all(s.full(u)).unwrap();
    }
    let trip = format!("{owner}/Trip");
    std::fs::create_dir_all(s.full(&trip)).unwrap();
    fill(&s, &trip, names);
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let dir = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| *p == trip).unwrap().0;
    share(&app, &dir);
    Set { app, owner: owner.to_string() }
}

fn fill(s: &Store, dir: &str, names: &[&str]) {
    for (i, n) in names.iter().enumerate() {
        let bytes = if locked::lockable(n) { jpeg(&halves(40 + 2 * i as u32, 40)) } else { format!("text of {n}").into_bytes() };
        std::fs::write(s.full(&format!("{dir}/{n}")), bytes).unwrap();
    }
}

fn share(app: &Shared, dir: &str) {
    let share = sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() };
    sharing::set(&app.store, sharing::Item::Folder(dir), &share).unwrap();
}

/// Whether an answer names this file.
fn names(g: &Got, name: &str) -> bool {
    String::from_utf8_lossy(&g.bytes).contains(&format!("\"{name}\""))
}

fn zipped(g: &Got) -> Vec<String> {
    assert_eq!(g.status, 200, "zip: {}", g.json);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&g.bytes[..])).unwrap();
    let mut all: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).filter(|n| !n.ends_with('/')).collect();
    all.sort();
    all
}

impl Set {
    fn id_at(&self, path: &str) -> String {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (mut all, on) = (self.app.store.load_index(), mounts::private_path(path));
        if !on {
            all = self.app.store.synced_index().unwrap();
        }
        all.into_iter().find(|(_, p)| *p == path).unwrap_or_else(|| panic!("no id: {path}")).0
    }

    fn id(&self, name: &str) -> String {
        self.id_at(&format!("{}/Trip/{name}", self.owner))
    }

    async fn lock(&self, name: &str) {
        self.lock_id(&self.id(name)).await;
    }

    async fn lock_id(&self, id: &str) {
        assert_eq!(post(&self.app, "/api/photos/locked/add", &self.owner, json!({"files": [id]})).await.json["changed"], 1);
    }

    /// In every list of files `who` can ask for: is `name` there? (The same in all of them.)
    async fn listed(&self, who: &str, name: &str) -> bool {
        let find = name.replace(' ', "%20");
        let mut seen = Vec::new();
        for u in ["/api/files".to_string(), format!("/api/files?q={find}")] {
            let g = get(&self.app, &u, Some(who), &[]).await;
            assert_eq!(g.status, 200, "{who} {u}: {}", g.json);
            seen.push((names(&g, name), u));
        }
        assert!(seen.iter().all(|(there, _)| *there == seen[0].0), "{who}: {name} in one list and not in another: {seen:?}");
        seen[0].0
    }

    /// What `who` gets for the file itself, by its id and by its place.
    async fn answers(&self, who: &str, name: &str) -> Vec<(u16, String)> {
        let id = self.id(name);
        let mut all = Vec::new();
        for u in [
            format!("/api/files/{id}"),
            format!("/api/files/{id}/versions"),
            format!("/api/zip?files={id}"),
            format!("/api/find-path?path={}/Trip/{name}", self.owner),
        ] {
            all.push((get(&self.app, &u, Some(who), &[]).await.status, u));
        }
        all
    }
}

#[tokio::test]
async fn edits_of_a_locked_picture_are_in_no_list() {
    let s = set("lelist", &["ZZa.jpg", "ZZa.jpg.xmp", "ZZb.jpg", "ZZb.jpg.xmp", "ZZlone.jpg.xmp", "ZZnotes.xmp"]).await;
    for who in ["lelist", "bob"] {
        assert!(s.listed(who, "ZZa.jpg.xmp").await, "control: {who} sees it before");
    }
    s.lock("ZZa.jpg").await;
    for who in ["lelist", "bob"] {
        assert!(!s.listed(who, "ZZa.jpg").await, "control: {who}: the picture");
        for n in ["ZZb.jpg", "ZZb.jpg.xmp", "ZZlone.jpg.xmp", "ZZnotes.xmp"] {
            assert!(s.listed(who, n).await, "{who}: {n} has nothing to do with it");
        }
        assert!(!s.listed(who, "ZZa.jpg.xmp").await, "{who}: the locked picture's edits");
    }
}

#[tokio::test]
async fn edits_of_a_locked_picture_open_for_nobody() {
    let s = set("leopen", &["ZZa.jpg", "ZZa.jpg.xmp", "ZZb.jpg", "ZZb.jpg.xmp"]).await;
    for who in ["leopen", "bob", "boss"] {
        for (status, u) in s.answers(who, "ZZa.jpg.xmp").await {
            assert!(status == 200 || who == "boss", "control: {who} {u}: {status}");
        }
    }
    s.lock("ZZa.jpg").await;
    let mut open = Vec::new();
    for who in ["leopen", "bob", "boss"] {
        let (picture, edits) = (s.answers(who, "ZZa.jpg").await, s.answers(who, "ZZa.jpg.xmp").await);
        assert!(picture.iter().all(|(status, _)| *status >= 400), "control: {who}: the picture: {picture:?}");
        for ((p, _), (e, u)) in picture.iter().zip(edits) {
            if *p != e {
                open.push(format!("{who} {u}: {e}, the picture {p}"));
            }
        }
        assert!(who == "boss" || s.answers(who, "ZZb.jpg.xmp").await.iter().all(|(status, _)| *status == 200), "{who}: the other one's");
    }
    assert_eq!(open, Vec::<String>::new());
}

#[tokio::test]
async fn a_zip_of_the_folder_has_no_edits_of_a_locked_picture() {
    let s = set("lezip", &["ZZa.jpg", "ZZa.jpg.xmp", "ZZb.jpg", "ZZb.jpg.xmp", "ZZlone.jpg.xmp"]).await;
    s.lock("ZZa.jpg").await;
    for who in ["lezip", "bob"] {
        let g = get(&s.app, "/api/zip?folders=lezip/Trip", Some(who), &[]).await;
        assert_eq!(zipped(&g), ["Trip/ZZb.jpg", "Trip/ZZb.jpg.xmp", "Trip/ZZlone.jpg.xmp"], "{who}");
    }
}

/// A server folder isn't in the walk: its zip is listed from the disk.
#[tokio::test]
async fn a_zip_of_a_server_folder_has_neither_a_locked_picture_nor_its_edits() {
    let s = set("lelinked", &["ZZc.jpg"]).await;
    let given = format!("lelinked/{}/Disk", mounts::DIRECTORY);
    std::fs::create_dir_all(s.app.store.full(&given)).unwrap();
    fill(&s.app.store, &given, &["ZZa.jpg", "ZZa.jpg.xmp", "ZZb.jpg", "ZZb.jpg.xmp"]);
    let user = auth::users(&s.app.store).into_iter().find(|u| u.username == "lelinked").unwrap();
    let key = mounts::account_key(&s.app.store, &user).unwrap();
    std::fs::write(s.app.store.meta().join("mounts.json"), json!({ (key.as_str()): { "disk": given } }).to_string()).unwrap();
    mounts::fake_mount(&s.app.store, &given);
    let list = get(&s.app, &format!("/api/files?folder={given}"), Some("lelinked"), &[]).await;
    share(&s.app, list.json["folder_info"][&given]["id"].as_str().unwrap());
    let zip = async |who: &str| zipped(&get(&s.app, &format!("/api/zip?folders={given}"), Some(who), &[]).await);
    for who in ["lelinked", "bob"] {
        assert_eq!(zip(who).await.len(), 4, "control: {who}: all of it before");
    }
    s.lock_id(&s.id_at(&format!("{given}/ZZa.jpg"))).await;
    // Put in by hand and never listed: it has no id, and is in the zip all the same.
    std::fs::write(s.app.store.full(&format!("{given}/new.txt")), "x").unwrap();
    for who in ["bob", "lelinked"] {
        assert_eq!(zip(who).await, ["Disk/ZZb.jpg", "Disk/ZZb.jpg.xmp", "Disk/new.txt"], "{who}");
    }
}

#[tokio::test]
async fn a_public_link_to_the_edits_ends_with_the_picture() {
    let s = set("lelink", &["ZZa.jpg", "ZZa.jpg.xmp"]).await;
    let g = post(&s.app, &format!("/api/files/{}/sharing", s.id("ZZa.jpg.xmp")), "lelink", json!({"public": {"on": true}})).await;
    let url = format!("/api/public/{}/download", g.json["public"]["token"].as_str().unwrap_or_else(|| panic!("{}", g.json)));
    assert_eq!(get(&s.app, &url, None, &[]).await.status, 200, "control: it works");
    s.lock("ZZa.jpg").await;
    let g = get(&s.app, &url, None, &[]).await;
    assert!(g.status == 404 && !names(&g, "ZZa.jpg.xmp"), "{}", g.status);
}

/// The kept view takes a new file in without being built again: by the same rule.
#[tokio::test]
async fn edits_made_after_the_picture_was_locked_are_hidden_at_once() {
    let s = set("lelater", &["ZZa.jpg", "ZZb.jpg"]).await;
    s.lock("ZZa.jpg").await;
    let me = |n: &str| auth::users(&s.app.store).into_iter().find(|u| u.username == n).unwrap();
    for who in ["lelater", "bob"] {
        let _ = sharing::Access::cached(&s.app.store, true, Some(&me(who)), false);
    }
    for n in ["ZZa.jpg.xmp", "ZZb.jpg.xmp"] {
        let g = post(&s.app, &format!("/api/files?name={n}&folder=lelater/Trip&as_is=1"), "lelater", json!({})).await;
        assert!(g.status < 300 && g.json["name"] == n, "{n}: {}", g.json);
    }
    for who in ["lelater", "bob"] {
        let kept = sharing::Access::cached(&s.app.store, true, Some(&me(who)), false);
        assert_eq!(kept.same_view(&sharing::Access::new(&s.app.store, true, Some(&me(who)))), Ok(()), "{who}: kept as built");
        assert_eq!(kept.file_role(&s.id("ZZa.jpg.xmp")), sharing::Role::None, "{who}");
        assert!(kept.file_role(&s.id("ZZb.jpg.xmp")) >= sharing::Role::View, "{who}: the other one's");
    }
}

/// On a network share `zza.JPG.XMP` is ZZa.jpg's sidecar too. Where both names are pictures, each
/// has its own.
#[tokio::test]
async fn upper_and_lower_case_names_are_the_same_pictures_edits() {
    let s = set("lecase", &["ZZa.jpg", "zza.JPG.XMP", "ZZb.jpg", "ZZb.JPG", "ZZb.jpg.xmp", "ZZb.JPG.xmp"]).await;
    s.lock("ZZa.jpg").await;
    s.lock("ZZb.jpg").await;
    for who in ["lecase", "bob"] {
        assert!(s.listed(who, "ZZb.JPG").await && s.listed(who, "ZZb.JPG.xmp").await, "{who}: the picture that isn't locked");
        assert!(!s.listed(who, "ZZb.jpg.xmp").await, "{who}: the locked one's");
        assert!(!s.listed(who, "zza.JPG.XMP").await, "{who}: written another way");
    }
}

#[tokio::test]
async fn a_copied_folder_has_no_edits_of_a_locked_picture_in_any_case() {
    let s = set("lecopy", &["ZZa.jpg", "zza.JPG.XMP", "ZZb.jpg", "ZZb.JPG", "ZZb.jpg.xmp", "ZZb.JPG.xmp"]).await;
    s.lock("ZZa.jpg").await;
    s.lock("ZZb.jpg").await;
    std::fs::create_dir_all(s.app.store.full("lecopy/Mine")).unwrap();
    let g = post(&s.app, "/api/folders/copy?path=lecopy/Trip&to=lecopy/Mine", "lecopy", json!({})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let made = std::fs::read_dir(s.app.store.full("lecopy/Mine/Trip")).unwrap().flatten();
    let mut made: Vec<_> = made.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    made.sort();
    assert_eq!(made, ["ZZb.JPG", "ZZb.JPG.xmp"]);
}

#[tokio::test]
async fn edits_stay_hidden_when_the_picture_is_renamed_or_moved() {
    let s = set("lemove", &["ZZa.jpg", "ZZa.jpg.xmp"]).await;
    let picture = s.id("ZZa.jpg");
    s.lock("ZZa.jpg").await;
    // (Whether the edits keep their id or get another one is not the point here.)
    let hidden = async |when: &str, now: &str| {
        for (what, id) in [("picture", s.id_at(now)), ("edits", s.id_at(&format!("{now}.xmp")))] {
            for who in ["lemove", "bob"] {
                let g = get(&s.app, &format!("/api/files/{id}"), Some(who), &[]).await;
                assert!(g.status >= 400, "{when}: {who}: {what}: {}", g.status);
            }
        }
    };
    let query = |k: &str, v: &str| HashMap::from([(k.to_string(), v.to_string())]);
    let act = |what: &str, q: HashMap<String, String>| {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let p = ["files".to_string(), picture.clone(), what.to_string()];
        assert!(s.app.store.route("POST", &p, &q, &crate::store::Caller::default(), None, b"").is_ok(), "{what}");
    };
    act("rename", query("name", "ZZc.jpg"));
    hidden("renamed", "lemove/Trip/ZZc.jpg").await;
    assert_eq!(post(&s.app, "/api/folders/rename?path=lemove/Trip&name=Tour", "lemove", json!({})).await.status, 200);
    hidden("its folder renamed", "lemove/Tour/ZZc.jpg").await;
    act("move", query("folder", "lemove"));
    hidden("moved", "lemove/ZZc.jpg").await;
}

#[tokio::test]
async fn while_nobody_can_tell_what_is_locked_no_pictures_edits_show() {
    let s = set("leunread", &["ZZa.jpg", "ZZa.jpg.xmp", "ZZb.jpg", "ZZb.jpg.xmp", "ZZnotes.xmp"]).await;
    s.lock("ZZa.jpg").await;
    let picture = s.id("ZZa.jpg.xmp");
    std::fs::write(s.app.store.meta().join("locked.json"), "{").unwrap();
    for who in ["leunread", "bob"] {
        assert!(s.listed(who, "ZZnotes.xmp").await, "{who}: not a picture's");
        let g = get(&s.app, &format!("/api/files/{picture}"), Some(who), &[]).await;
        assert!(g.status >= 400, "{who}: opened: {}", g.status);
        for n in ["ZZa.jpg.xmp", "ZZb.jpg.xmp"] {
            assert!(!s.listed(who, n).await, "{who}: {n}");
        }
    }
}

#[tokio::test]
async fn with_locked_open_the_edits_are_there_for_the_one_who_locked_the_picture() {
    let s = set("leunlock", &["ZZa.jpg", "ZZa.jpg.xmp"]).await;
    s.lock("ZZa.jpg").await;
    let role = |who: &str, name: &str| {
        let me = auth::users(&s.app.store).into_iter().find(|u| u.username == who);
        sharing::Access::with_locked(&s.app.store, true, me.as_ref()).file_role(&s.id(name))
    };
    for n in ["ZZa.jpg", "ZZa.jpg.xmp"] {
        assert_eq!(role("leunlock", n), sharing::Role::None, "closed: {n}");
    }
    assert_eq!(post(&s.app, "/api/photos/locked/unlock", "leunlock", json!({"password": PASSWORD})).await.status, 200);
    for n in ["ZZa.jpg", "ZZa.jpg.xmp"] {
        assert_eq!(role("leunlock", n), sharing::Role::Owner, "open: {n}");
        for who in ["bob", "boss"] {
            assert_eq!(role(who, n), sharing::Role::None, "{who}: {n}");
        }
    }
}

/// A picture put into Locked while an edited copy of it is being made: no copy is saved.
#[tokio::test]
async fn no_edited_copy_is_saved_of_a_picture_locked_meanwhile() {
    for who in ["leexport", "bob"] {
        let s = Arc::new(set("leexport", &["ZZa.jpg", "ZZb.jpg"]).await);
        let dir = s.app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == "leexport/Trip").unwrap().0;
        let edit = sharing::Share { people: vec![("bob".into(), sharing::Role::Edit)], link: sharing::Role::None, ..Default::default() };
        sharing::set(&s.app.store, sharing::Item::Folder(&dir), &edit).unwrap();
        let count = || std::fs::read_dir(s.app.store.full("leexport/Trip")).unwrap().count();
        let g = post(&s.app, &format!("/api/photos/export/{}", s.id("ZZb.jpg")), who, json!({})).await;
        assert_eq!((g.status, count()), (201, 3), "control: {who}: {}", g.json);
        let s2 = s.clone();
        export::before_saving(&s.app.store, async move { s2.lock("ZZa.jpg").await });
        let g = post(&s.app, &format!("/api/photos/export/{}", s.id("ZZa.jpg")), who, json!({})).await;
        assert!(!export::still_waiting(&s.app.store), "control: {who}: it was locked in between");
        assert_eq!((g.status, count()), (403, 3), "{who}: {}", g.json);
    }
}

/// Prints how long the view of a big library takes, with nothing locked and with 1,000 pictures
/// locked (no limit: a shared box is no clock).
#[tokio::test]
async fn measure_the_view_of_a_big_library() {
    let s = set("lebig", &["ZZa.jpg"]).await;
    let store = &s.app.store;
    let mut index: HashMap<String, String> = store.index().iter().map(|(id, p)| (id.clone(), p.clone())).collect();
    for i in 0..20_000 {
        index.insert(format!("p{i:08}"), format!("lebig/Trip/p{i}.jpg"));
        index.insert(format!("x{i:08}"), format!("lebig/Trip/p{i}.jpg.xmp"));
    }
    store.save_json(&store.meta().join("index.json"), &json!(index)).unwrap();
    let me = auth::users(store).into_iter().find(|u| u.username == "lebig");
    for locked in [0, 1000] {
        let files: serde_json::Map<String, Value> = (0..locked).map(|i| (format!("p{i:08}"), json!("lebig"))).collect();
        store.save_json(&store.meta().join("locked.json"), &json!({ "files": files })).unwrap();
        let mut ms = Vec::new();
        let mut left = 0;
        for _ in 0..21 {
            let t = Instant::now();
            let view = sharing::Access::new(store, true, me.as_ref());
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
            left = 40_001 - view.file_paths.len();
        }
        ms.sort_by(f64::total_cmp);
        eprintln!("measure: one view of 40,001 files, {locked} locked: {:.1} ms ({:.1}-{:.1}); left out {left}", ms[10], ms[5], ms[15]);
        assert!(left == 2 * locked, "{left}");
    }
}
