//! Answers name folders as they are shown to whoever asks. Every route of the access table that a member can
//! ask is asked through the real router by somebody with "Can view" and by somebody with "Can edit", and each
//! answer (body and headers) is searched for folder names that belong to the owner's own view. Asked by the
//! owner, the same search does find them.
//!
//! Not asked here: the sockets, public links, and the writes of routes that take no file, folder, album or
//! notebook (outside Photos).

use super::*;
use crate::tests::{fresh_user, owned_as};

/// Folders in the owner's own view only: two that hold the shared folder, one that holds a picture shared by itself.
const HERS: [&str; 3] = ["Zztopmark", "Zzmidmark", "Zzsolomark"];

/// GET routes that must have answered both members with something, else the search proves nothing.
const MUST_ANSWER: &[&str] = &[
    "/api/files",
    "/api/files/{file}",
    "/api/files/{file}/activity",
    "/api/files/{file}/place",
    "/api/files/{file}/sharing",
    "/api/content-search",
    "/api/folders/sharing",
    "/api/photos",
    "/api/photos/albums",
    "/api/photos/albums/{x}/{album}",
    "/api/photos/edits/{file}",
    "/api/photos/faces/{file}",
    "/api/photos/info/{file}",
    "/api/photos/shared",
    "/api/zip",
];

/// Writes that must have answered the member who may edit, for the same reason.
const MUST_WRITE: &[&str] = &[
    "POST /api/files/{file}/copy",
    "POST /api/files/{file}/rename",
    "POST /api/files/{file}/star",
    "POST /api/photos/albums/{x}/{album}/add",
    "POST /api/photos/rotate/{file}",
    "PUT /api/photos/edits/{file}",
    "PUT /api/photos/info/{file}",
];

/// GET routes of Photos that say nothing to a member here, each with the reason. Every other one must answer, so
/// a new route is searched too. (Those for the server's owner alone are left out by the table.)
const SILENT_PHOTOS: &[(&str, &str)] = &[
    ("/api/photos/albums/{album}", "their own albums only"),
    ("/api/photos/locked/ids", "Locked is closed"),
    ("/api/photos/map/{x}/{x}/{x}/{x}", "no world map in a test"),
    ("/api/photos/people/{person}", "their own people only"),
    ("/api/photos/people/{person}/alike", "their own people only"),
    ("/api/photos/people/{person}/faces", "their own people only"),
    ("/api/photos/people/{person}/photos", "their own people only"),
    ("/api/photos/tiles/{x}/{x}/{x}", "no map tiles in a test"),
];

struct Names {
    app: Shared,
    ip: String,
    ann: String,
    owner: String,
    n: std::cell::Cell<u32>,
}

struct Member {
    name: String,
    cookie: String,
    /// The shared folder as they are shown it.
    folder: String,
    edits: bool,
}

/// What stands still while everybody reads: files by themselves and in the shared folder, and an album.
struct Things {
    files: Vec<String>,
    face: i64,
    album: String,
    notebook: String,
}

/// Which of [`HERS`] `r` holds, with a little of what stands around it.
fn told(r: &Got) -> Option<String> {
    let mut all = String::from_utf8_lossy(&r.bytes).to_string();
    for (k, v) in &r.headers {
        all.push_str(&format!("\n{k}: {}", String::from_utf8_lossy(v.as_bytes())));
    }
    let low = all.to_ascii_lowercase();
    HERS.iter().find_map(|m| {
        let at = low.find(&m.to_ascii_lowercase())?;
        let near: String = String::from_utf8_lossy(&all.as_bytes()[at.saturating_sub(60)..(at + 60).min(all.len())]).into();
        Some(format!("{m} in {near:?}"))
    })
}

fn answered(r: &Got) -> bool {
    r.status < 300 && !r.bytes.is_empty()
}

impl Names {
    async fn ask(&self, cookie: &str, method: &str, uri: &str, extra: &[(&str, &str)], body: Vec<u8>) -> Got {
        send(&self.app, &self.ip, method, uri, cookie, extra, body).await
    }

    async fn ann_does(&self, uri: &str, body: serde_json::Value) -> serde_json::Value {
        let r = post(&self.app, &self.ip, uri, &self.ann, body).await;
        assert!(r.status < 300, "{uri}: {} {}", r.status, r.json);
        r.json
    }

    async fn upload(&self, folder: &str, name: &str, bytes: Vec<u8>) -> String {
        let r = self.ask(&self.ann, "POST", &format!("/api/files?name={name}&as_is=1&folder={}", enc(folder)), &[], bytes).await;
        r.json["id"].as_str().unwrap_or_else(|| panic!("upload {name}: {} {}", r.status, r.json)).to_string()
    }

    fn trip(&self) -> String {
        format!("{}/Zztopmark/Zzmidmark/Shared trip", self.owner)
    }

    fn solo(&self) -> String {
        format!("{}/Zztopmark/Zzsolomark", self.owner)
    }

    fn next(&self) -> u32 {
        self.n.set(self.n.get() + 1);
        self.n.get()
    }

    /// A new picture for one question that may change it: in the shared folder, or shared by itself.
    async fn one_more(&self, alone: bool, who: &Member) -> String {
        let n = self.next();
        let folder = if alone { self.solo() } else { self.trip() };
        let id = self.upload(&folder, &format!("More{n}.jpg"), tiny_jpeg_n(n)).await;
        if alone {
            self.ann_does(&format!("/api/files/{id}/sharing"), json!({"people": {&who.name: "edit"}})).await;
        }
        id
    }
}

async fn made() -> (Names, Things, [Member; 2]) {
    let owner = fresh_user("ann");
    let (app, ip, ann) = owned_as(&owner).await;
    let w = Names { app, ip, ann, owner, n: std::cell::Cell::new(10) };
    let mut members = Vec::new();
    for edits in [false, true] {
        let name = fresh_user(if edits { "eve" } else { "vic" });
        let pw = "memberpassword1";
        w.ann_does("/api/users", json!({"username": name, "name": name, "password": pw})).await;
        let cookie = cookie_of(&post(&w.app, &w.ip, "/api/login", "", json!({"username": name, "password": pw})).await);
        members.push(Member { name, cookie, folder: String::new(), edits });
    }
    let (top, mid) = (format!("{}/Zztopmark", w.owner), format!("{}/Zztopmark/Zzmidmark", w.owner));
    for (at, name) in [(&w.owner, "Zztopmark"), (&top, "Zzmidmark"), (&top, "Zzsolomark"), (&mid, "Shared trip"), (&w.trip(), "Day1")] {
        w.ann_does(&format!("/api/folders?path={}&name={}", enc(at), enc(name)), json!({})).await;
    }
    let day = format!("{}/Day1", w.trip());
    let mut files = vec![
        w.upload(&w.trip(), "Beach.jpg", tiny_jpeg_n(1)).await,
        w.upload(&day, "Morning.jpg", tiny_jpeg_n(2)).await,
        w.upload(&w.solo(), "Alone.jpg", tiny_jpeg_n(3)).await,
        w.upload(&w.trip(), "Costs.csv", b"Beach,1\n".to_vec()).await,
        w.upload(&w.solo(), "List.csv", b"Beach,2\n".to_vec()).await,
    ];
    let people = json!({"people": {&members[0].name: "view", &members[1].name: "edit"}});
    w.ann_does(&format!("/api/folders/sharing?path={}", enc(&w.trip())), people.clone()).await;
    for id in [&files[2], &files[4]] {
        w.ann_does(&format!("/api/files/{id}/sharing"), people.clone()).await;
    }
    // Her folders are in her Photos, and a face is kept on a shared picture.
    w.ann_does(&format!("/api/photos/enable?folder={}", enc(&w.owner)), json!({})).await;
    let face = crate::photos::access_people_tests::seed_face(&w.app, &format!("{}/Beach.jpg", w.trip()), 1).await;
    files.push(w.upload(&w.trip(), "Again.jpg", tiny_jpeg_n(1)).await);
    let album = w.ann_does("/api/photos/albums", json!({"name": "Album", "files": [files[0], files[2]]})).await;
    let album = album["id"].as_str().unwrap().to_string();
    let in_it = json!({"people": {&members[0].name: "viewer", &members[1].name: "editor"}});
    w.ann_does(&format!("/api/photos/albums/{}/{album}/members", w.owner), in_it).await;
    let notebook = w.ann_does("/api/notes", json!({"name": "Ideas"})).await["id"].as_str().unwrap().to_string();
    let share = json!({"people": {&members[0].name: "view", &members[1].name: "edit"}}).to_string().into_bytes();
    assert!(w.ask(&w.ann, "PUT", &format!("/api/notes/{notebook}/share"), &[], share).await.status < 300, "the notebook is shared");
    for m in &mut members {
        let list = w.ask(&m.cookie, "GET", "/api/files", &[], vec![]).await;
        let roots = list.json["shared"]["folders"].as_array().unwrap_or_else(|| panic!("{}", list.json));
        m.folder = roots.iter().filter_map(|x| x.as_str()).find(|p| p.ends_with("/Shared trip")).unwrap_or_else(|| panic!("{roots:?}")).into();
        // The shared folder is in their own Photos too.
        let on = post(&w.app, &w.ip, &format!("/api/photos/enable?folder={}", enc(&m.folder)), &m.cookie, json!({})).await;
        assert!(on.status < 500, "{}", on.json);
    }
    crate::photos::access_people_tests::settled(&w.app).await;
    crate::listcache::changed();
    let [vic, eve] = <[Member; 2]>::try_from(members).ok().unwrap();
    (w, Things { files, face, album, notebook }, [vic, eve])
}

/// `pattern` with every slot filled but `{file}`.
fn filled(w: &Names, t: &Things, pattern: &str) -> String {
    let x = if pattern.contains("/people/face/") {
        t.face.to_string()
    } else if pattern.contains("/thumb/") {
        "256".into()
    } else if pattern.contains("/versions/") {
        "v1".into()
    } else {
        "0".into()
    };
    let p = pattern.replace("/albums/{x}/{album}", &format!("/albums/{}/{}", w.owner, t.album));
    let mut u = p.replace("{x}", &x).replace("{album}", &t.album).replace("{notebook}", &t.notebook);
    u = u.replace("{person}", &format!("f{}", t.face));
    for slot in ["{job}", "{upload}", "{drive}", "{token}"] {
        u = u.replace(slot, "none");
    }
    u
}

type Found = BTreeMap<String, String>;

/// Every GET there is, as `who`: what told a name goes to `found`, what answered to `spoke`.
async fn reads(w: &Names, t: &Things, cookie: &str, folder: &str, found: &mut Found, spoke: &mut BTreeSet<String>) -> usize {
    let mut asked = 0;
    for (_, pattern, _) in all_routes(&w.app, cookie).into_iter().filter(|(m, _, _)| m == "GET") {
        let u = filled(w, t, &pattern);
        let ids = if u.contains("{file}") || pattern == "/api/zip" { &t.files[..] } else { &t.files[..1] };
        for id in ids {
            let uri = u.replace("{file}", id);
            let at = enc(folder);
            let album = enc(&format!("{}/{}", w.owner, t.album));
            for q in [
                String::new(),
                format!("?folder={at}&path={at}&q=Beach&files={id}&name=New.jpg&all=1&sub=1"),
                format!("?path={at}"),
                format!("?q=Beach&files={id}"),
                format!("?folder={at}"),
                format!("?album={album}"),
                "?shared=with_me".to_string(),
            ] {
                let r = w.ask(cookie, "GET", &format!("{uri}{q}"), &[], vec![]).await;
                asked += 1;
                if answered(&r) {
                    spoke.insert(pattern.clone());
                }
                if let Some(what) = told(&r) {
                    found.entry(format!("GET {pattern}")).or_insert_with(|| format!("{} {what}", r.status));
                }
            }
        }
    }
    asked
}

/// Every write that names a file, folder, album or notebook, and every write in Photos, as `who`. Somebody
/// who may edit gets a new picture or folder for each question, as many of them change or bin it.
async fn writes(w: &Names, t: &Things, who: &Member, found: &mut Found, spoke: &mut BTreeSet<String>) -> usize {
    let mut asked = 0;
    for (method, pattern, check) in all_routes(&w.app, &who.cookie) {
        let named = matches!(check.as_str(), "file" | "folder" | "album" | "notebook");
        if method == "GET" || !(named || pattern.starts_with("/api/photos/") && check != "admin") {
            continue;
        }
        for alone in [false, true] {
            let id = if who.edits { w.one_more(alone, who).await } else { t.files[if alone { 2 } else { 0 }].clone() };
            let mut folder = who.folder.clone();
            if who.edits && check == "folder" {
                let name = format!("Sub{}", w.next());
                w.ann_does(&format!("/api/folders?path={}&name={name}", enc(&w.trip())), json!({})).await;
                folder = format!("{folder}/{name}");
            }
            let uri = filled(w, t, &pattern).replace("{file}", &id);
            let (at, home) = (enc(&folder), enc(&who.name));
            let into = if uri.ends_with("/move") || uri.ends_with("/copy") { &home } else { &at };
            let uri = format!("{uri}?path={at}&folder={into}&to={home}&name=New{}.jpg", w.next());
            // Details and edits are saved with the etag they were read with.
            let mut etag = "*".to_string();
            if pattern.contains("/photos/info/") || pattern.contains("/photos/edits/") {
                let r = w.ask(&who.cookie, "GET", uri.split('?').next().unwrap(), &[], vec![]).await;
                etag = r.json["etag"].as_str().map(|e| format!("\"{e}\"")).unwrap_or(etag);
            }
            let body = if pattern.contains("/photos/info/") {
                json!({"title": "Sea", "caption": "", "labels": ["sand"], "subject": "", "copyright": "", "artist": "", "licence": ""})
            } else if pattern.contains("/photos/edits/") {
                json!({"exposure": 1.0})
            } else if pattern == "/api/files/batch" {
                json!({"op": "bin", "ids": [id], "items": [{"id": id}]})
            } else {
                json!({"files": [id], "ids": [id], "id": id, "dir": "left", "name": "New", "on": true, "folder": folder, "path": folder})
            };
            let r = w.ask(&who.cookie, &method, &uri, &[("if-match", &etag)], body.to_string().into_bytes()).await;
            asked += 1;
            if answered(&r) {
                spoke.insert(format!("{method} {pattern}"));
            }
            if let Some(what) = told(&r) {
                found.entry(format!("{method} {pattern}")).or_insert_with(|| format!("{} {what}", r.status));
            }
        }
    }
    asked
}

#[tokio::test]
async fn answers_name_folders_as_they_are_shown() {
    let (w, t, members) = made().await;
    let mut all: Vec<String> = Vec::new();
    let mut silent: Vec<String> = Vec::new();
    for who in &members {
        let (mut found, mut spoke) = (Found::new(), BTreeSet::new());
        let mut asked = reads(&w, &t, &who.cookie, &who.folder, &mut found, &mut spoke).await;
        silent.extend(MUST_ANSWER.iter().filter(|p| !spoke.contains(**p)).map(|p| format!("{p} (edits: {})", who.edits)));
        asked += writes(&w, &t, who, &mut found, &mut spoke).await;
        if who.edits {
            silent.extend(MUST_WRITE.iter().filter(|p| !spoke.contains(**p)).map(|p| p.to_string()));
        }
        // Again, now that there is something in the Bin, in the activity and in the notices.
        crate::listcache::changed();
        asked += reads(&w, &t, &who.cookie, &who.folder, &mut found, &mut spoke).await;
        let photos = all_routes(&w.app, &who.cookie).into_iter().filter(|(m, p, c)| m == "GET" && c != "admin" && p.starts_with("/api/photos/"));
        for (_, p, _) in photos.filter(|(_, p, _)| spoke.contains(p) == SILENT_PHOTOS.iter().any(|(s, _)| s == p)) {
            silent.push(format!("{p} (edits: {}): SILENT_PHOTOS says otherwise", who.edits));
        }
        eprintln!("names, edits {}: {asked} asked, {} routes answered: {spoke:?}", who.edits, spoke.len());
        all.extend(found.into_iter().map(|(route, what)| format!("edits {}: {route}: {what}", who.edits)));
    }
    // Ann is told her own folders: the same search does see the names, as a path and as a bare word.
    let (mut hers, mut spoke) = (Found::new(), BTreeSet::new());
    reads(&w, &t, &w.ann, &w.trip(), &mut hers, &mut spoke).await;
    assert!(hers.contains_key("GET /api/photos/info/{file}") && hers.contains_key("GET /api/files"), "the search is blind: {hers:?}");
    assert!(silent.is_empty(), "nothing was answered, so nothing is proven: {silent:?}; found: {all:?}");
    assert!(all.is_empty(), "not as it is shown: {all:?}");
}
