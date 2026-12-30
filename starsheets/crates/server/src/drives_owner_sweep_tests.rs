//! Card 407 slice 2: every GET route there is, asked by the server's owner who HAS one of
//! everything (files, a version, pictures, a face, an album, a notebook, a public link, an upload,
//! jobs, backups, things in the Bin), so an answer is never quiet just because it is empty:
//! - taken out of a drive, no answer names its folders; with the hiding switched off the same
//!   questions do name them (`NAMED`), so the data reaches every leak;
//! - in the drive, and on a server without drives, every answer is byte for byte what it was.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::hidepath::shown_whole;

/// GET routes that have nothing to answer here, each with its reason. One that does answer must
/// go from this list (the sweep says so), and a new route without data fails it.
const NO_DATA: &[(&str, &str)] = &[
    ("/api/avatar", "a picture of a person, by POST only for one's own"),
    ("/api/devices", "names of signed-in computers, never a folder"),
    ("/api/devices/code", "a sign-in code, never a folder"),
    ("/api/drives", "right: the owner is in no drive now"),
    ("/api/drives/{drive}", "right: not theirs to open"),
    ("/api/drives/{drive}/activity", "right: not theirs to open"),
    ("/api/drives/{drive}/move-preview", "right: not theirs to open"),
    ("/api/files/{file}/cover", "sound files only: a picture, no words"),
    ("/api/files/{file}/external", "a yes or no"),
    ("/api/files/{file}/imports", "needs a spreadsheet that reads another; ids of files the asker may open"),
    ("/api/files/{file}/playable", "videos only: how far the copy for the browser is"),
    ("/api/files/{file}/playable/raw", "videos only: the video itself"),
    ("/api/files/{file}/tags", "sound files only: the file's own tags"),
    ("/api/folders/live", "a socket: numbers the tab chose, no names (folderlive.rs)"),
    ("/api/grammar", "a yes or no"),
    ("/api/here", "a socket: people who have a file open, for those who may open it; no folder (here.rs)"),
    ("/api/link-preview/image", "a picture from the internet"),
    ("/api/link-preview/settings", "a yes or no"),
    ("/api/live", "a socket: a_live_message_names_a_drive_folder_to_members_only and the test above it"),
    ("/api/oidc/callback", "single sign-on, not set up in tests: no files"),
    ("/api/oidc/login", "single sign-on, not set up in tests: no files"),
    ("/api/photos/events", "needs trips; a drive's pictures never join a library (card 303)"),
    ("/api/photos/locked", "a yes or no"),
    ("/api/photos/locked/ids", "ids of one's own locked pictures, after the password"),
    ("/api/photos/map/{x}/{x}/{x}/{x}", "pictures of the world, none in tests"),
    ("/api/photos/people/{person}/alike", "needs a second person who looks alike; faces of one's own library"),
    ("/api/photos/places", "needs places; a drive's pictures never join a library (card 303)"),
    ("/api/photos/tags/{file}", "words the server gave a picture; that is off in tests"),
    ("/api/photos/tiles/{x}/{x}/{x}", "map pictures, none in tests"),
    ("/api/server-folders", "folders of the machine an installer mounts, none in tests"),
    ("/api/signup/settings", "a code and a yes or no"),
    ("/api/storage/watch", "whole storage folders, only once the server's watcher runs"),
];

/// The routes that named the drive to its former member, the server's owner, before this slice.
const NAMED: &[&str] = &[
    "/api/backup/list",
    "/api/files",
    "/api/files/batch",
    "/api/files/batch/{job}",
    "/api/files/uploads",
    "/api/photos/status",
    "/api/storage",
    "/api/transfers",
    "/api/transfers/{job}",
];

/// The owner's own things, by the slot of a route they fit.
struct Own {
    files: Vec<String>,
    face: i64,
    album: String,
    notebook: String,
    token: String,
    upload: String,
    batch: String,
    transfer: String,
}

/// A server without any drive, ann on it too.
async fn no_drive() -> World {
    let boss_is = fresh_user("boss");
    let (app, ip, boss) = owned_as(&boss_is).await;
    let pw = "annannpassword1";
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": pw})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": pw})).await);
    for who in [&boss, &ann] {
        assert_eq!(send(&app, &ip, "GET", "/api/files", who, &[], vec![]).await.status, 200);
    }
    let none = String::new;
    World { app, ip, boss, ann, bob: none(), cy: none(), eve: none(), drive: none(), boxed: none(), inside: none(), boss_is, bob_is: none() }
}

fn picture() -> Vec<u8> {
    let img = image::RgbImage::from_fn(16, 16, |x, y| image::Rgb([(x * 16) as u8, (y * 16) as u8, 90]));
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img).unwrap();
    out
}

/// One of everything for the owner. `into`: where their jobs and their upload go.
async fn own_everything(w: &World, into: &str) -> Own {
    let ok = |r: Got, what: &str| {
        assert!(r.status < 300, "{what}: {} {}", r.status, r.json);
        r.json
    };
    let boss = w.boss_is.as_str();
    let file = boss_uploads(w, boss, "Own.csv").await;
    let any = [("if-match", "*")];
    ok(send(&w.app, &w.ip, "PUT", &format!("/api/files/{file}"), &w.boss, &any, b"Own,2\n".to_vec()).await, "a second version");
    ok(boss_posts(w, &format!("/api/files/{file}/star"), json!({"on": true})).await, "a star");
    let public = ok(boss_posts(w, &format!("/api/files/{file}/sharing"), json!({"public": {"on": true}})).await, "a public link");
    let token = public["public"]["token"].as_str().unwrap_or_else(|| panic!("{public}")).to_string();
    let shot = async |name: &str| {
        let up = send(&w.app, &w.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder={boss}"), &w.boss, &[], picture()).await;
        up.json["id"].as_str().unwrap_or_else(|| panic!("{}", up.json)).to_string()
    };
    let mut files = vec![file, shot("Own.jpg").await];
    ok(boss_posts(w, &format!("/api/photos/enable?folder={boss}"), json!({})).await, "Photos on");
    let face = crate::photos::access_people_tests::seed_face(&w.app, &format!("{boss}/Own.jpg"), 1).await;
    // The same picture again, once the face is kept on the first: Exact copies has a group.
    files.push(shot("Same.jpg").await);
    let album = ok(boss_posts(w, "/api/photos/albums", json!({"name": "Trip"})).await, "an album")["id"].as_str().unwrap().to_string();
    ok(boss_posts(w, &format!("/api/photos/albums/{album}/add"), json!({"files": [files[1]]})).await, "a picture in it");
    let notebook = ok(boss_posts(w, "/api/notes", json!({"name": "Ideas"})).await, "a notebook")["id"].as_str().unwrap().to_string();
    let junk = boss_uploads(w, boss, "Junk.csv").await;
    ok(w.ask("DELETE", &format!("/api/files/{junk}"), &w.boss, vec![]).await, "something in the Bin");

    ok(boss_posts(w, "/api/words", json!({"word": "ownword"})).await, "a word");
    // Something ann gave them by name: a folder with a picture.
    ok(w.ask("POST", "/api/folders?path=ann&name=Pics", &w.ann, vec![]).await, "ann's folder");
    ok(send(&w.app, &w.ip, "POST", "/api/files?name=Hers.jpg&as_is=1&folder=ann/Pics", &w.ann, &[], picture()).await, "ann's picture");
    ok(w.ask("POST", "/api/photos/enable?folder=ann/Pics", &w.ann, b"{}".to_vec()).await, "Photos on for it");
    ok(post(&w.app, &w.ip, "/api/folders/sharing?path=ann/Pics", &w.ann, json!({"people": {boss: "view"}})).await, "ann shares it");

    let going = boss_uploads(w, boss, "Going.csv").await;
    let batch = boss_moves(w, json!({"id": going, "folder": into})).await;
    ok(boss_posts(w, &format!("/api/folders?path={boss}&name=Stuff"), json!({})).await, "a folder");
    boss_uploads(w, &format!("{boss}/Stuff"), "Thing.csv").await;
    let transfer = move_as_job(&w.app.store, &format!("folders/copy?path={boss}/Stuff&to={into}&who={boss}"));
    until(w, &format!("/api/transfers/{transfer}"), ended).await;
    crate::listcache::changed();
    let key = enc(&format!("{into}/Up.csv:100:0~t.1"));
    let up = ok(boss_posts(w, &format!("/api/files/uploads?folder={}&name=Up.csv&size=100&key={key}", enc(into)), json!({})).await, "an upload");
    let upload = up["upload"].as_str().unwrap().to_string();
    backed_up(w, vec![format!("{into}/Lost.csv")]).await;
    // That was ten days ago, on a server that had made them for longer, and the last one failed: the
    // notice about it has words.
    let now = jiff::Timestamp::now();
    crate::backup::update(&w.app.base, |s| {
        s.insert("on".into(), json!(true));
        s.insert("last_ok".into(), json!((now - jiff::SignedDuration::from_hours(240)).to_string()));
        s.insert("last".into(), json!({"when": now.to_string(), "ok": false, "message": crate::backup::DIDNT_WORK, "why": "daily"}));
        s.remove("since");
    })
    .unwrap();
    let told = boss_gets(w, "/api/backup/notice").await.json;
    assert_eq!(told["notice"]["reason"], json!(crate::backup::DIDNT_WORK), "{told}");
    crate::photos::service(&w.app.store).unwrap().enable(into, "ann").unwrap();
    settled(w).await;
    Own { files, face, album, notebook, token, upload, batch, transfer }
}

/// Photos has read everything, so two answers a moment apart are the same.
async fn settled(w: &World) {
    until(w, "/api/photos/status", |v| {
        let busy = ["queued", "working"].iter().any(|k| v[*k] != json!(0)) || v["scanning"] == json!(true);
        !busy && v["pictures"]["pending"] == json!(0)
    })
    .await;
}

/// (route, what to ask) for every GET route in the access table.
fn questions(w: &World, own: &Own) -> Vec<(String, String)> {
    let boss = w.boss_is.as_str();
    let mut out = Vec::new();
    for (method, pattern, _) in crate::access_sweep_tests::all_routes(&w.app, &w.boss) {
        if method != "GET" {
            continue;
        }
        let job = if pattern.contains("/batch/") { &own.batch } else { &own.transfer };
        let first = if pattern.contains("/people/face/") {
            own.face.to_string()
        } else if pattern.contains("/albums/{x}/") {
            boss.to_string()
        } else {
            "0".to_string()
        };
        // What a question must hold to be answered at all.
        let own_words = match pattern.as_str() {
            "/api/find-path" => format!("?path={boss}/Own.csv"),
            "/api/folders/sharing" => format!("?path={boss}/Stuff"),
            // Ann is in the drive with others, so its name is not told either.
            "/api/users/removal" => "?username=ann".to_string(),
            _ => String::new(),
        };
        let mut u = pattern.replace("/thumb/{file}/{x}", "/thumb/{file}/256").replace("{token}/{x}", "{token}/download").replace("{x}", &first);
        for (slot, id) in [
            ("{job}", job.as_str()),
            ("{album}", &own.album),
            ("{notebook}", &own.notebook),
            ("{token}", &own.token),
            ("{upload}", &own.upload),
            ("{person}", &format!("f{}", own.face)),
            ("{drive}", &w.drive),
        ] {
            u = u.replace(slot, id);
        }
        let ids: Vec<&String> = if u.contains("{file}") { own.files.iter().collect() } else { vec![&own.files[0]] };
        for id in ids {
            let uri = u.replace("{file}", id);
            out.push((pattern.clone(), format!("{uri}{own_words}")));
            out.push((pattern.clone(), format!("{uri}?folder={boss}&path={boss}&q=Own&files={id}&name=Own.csv&all=1&sub=1")));
        }
    }
    out
}

/// Something is in `v`: not only empty lists, blanks, zeros and "no".
fn says_something(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => a.iter().any(says_something),
        Value::Object(o) => o.values().any(says_something),
    }
}

fn answered(r: &Got) -> bool {
    r.status == 200 && if r.json.is_null() { !r.bytes.is_empty() } else { says_something(&r.json) }
}

/// Numbers that move by themselves, so two answers a moment apart need not be alike: (route, the
/// number's name with what it is in, what it is). None says anything about folders; the rest of the
/// answer is compared.
const MOVING: &[(&str, &str, &str)] = &[
    ("/api/bin-purge", "now", "the time in seconds"),
    ("/api/me/settings", "now", "the time in milliseconds"),
    ("/api/usage", "free", "free space on the disk every test (and every build) writes to"),
    ("/api/photos/map", "detail/free", "the same free space"),
];

/// Everything of a reply that must not change: all of it but the numbers of `MOVING`.
fn whole(pattern: &str, r: &Got) -> (u16, Vec<u8>, Vec<String>) {
    let mut heads: Vec<String> = r.headers.iter().filter(|(k, _)| *k != "date").map(|(k, v)| format!("{k}: {v:?}")).collect();
    heads.sort();
    let mut bytes = r.bytes.clone();
    for (_, name, _) in MOVING.iter().filter(|(route, _, _)| *route == pattern) {
        let number = r.json.pointer(&format!("/{name}")).and_then(Value::as_u64);
        let number = number.unwrap_or_else(|| panic!("no {name:?} in {pattern}: {}", r.json));
        let name = name.rsplit('/').next().unwrap_or(name);
        let (part, text) = (format!("\"{name}\":{number}"), String::from_utf8(bytes).unwrap());
        assert_eq!(text.matches(&part).count(), 1, "{part} once in {text}");
        bytes = text.replace(&part, "").into_bytes();
    }
    (r.status, bytes, heads)
}

/// Where two answers part, for the message of a failed test.
fn difference(a: &(u16, Vec<u8>, Vec<String>), b: &(u16, Vec<u8>, Vec<String>)) -> String {
    let at = a.1.iter().zip(&b.1).take_while(|(x, y)| x == y).count().saturating_sub(40);
    let part = |v: &[u8]| String::from_utf8_lossy(&v[at..]).chars().take(160).collect::<String>();
    format!("{} {:?} became {} {:?}; headers alike: {}", a.0, part(&a.1), b.0, part(&b.1), a.2 == b.2)
}

/// Every question gets, byte for byte, the answer it got before this slice: the ones that don't.
async fn changed(w: &World, own: &Own) -> Vec<String> {
    let root = &w.app.store.root;
    let (mut compared, mut out) = (0, Vec::new());
    for (pattern, uri) in questions(w, own) {
        // Some answers tell what other tests' work does meanwhile: asked again.
        let mut differs = String::new();
        for _ in 0..5 {
            shown_whole::set(root, true, true);
            let before = whole(&pattern, &w.ask("GET", &uri, &w.boss, vec![]).await);
            shown_whole::set(root, false, false);
            let after = whole(&pattern, &w.ask("GET", &uri, &w.boss, vec![]).await);
            if before == after {
                differs.clear();
                break;
            }
            differs = difference(&before, &after);
        }
        if !differs.is_empty() {
            out.push(format!("{uri}: {differs}"));
        }
        compared += 1;
    }
    assert!(compared > 150, "only {compared} compared");
    out
}

#[tokio::test]
async fn sweep_the_owner_taken_out_of_a_drive() {
    let w = world().await;
    owner_in(&w, Some("editor")).await;
    // A second copy of the files beside the one in use: a move that failed half way, or the old
    // folder kept after one. It holds the drives too.
    std::fs::create_dir_all(w.app.base.join("Elsewhere").join(w.plans())).unwrap();
    std::fs::create_dir_all(w.app.base.join("Elsewhere/ann/Box")).unwrap();
    crate::listcache::changed();
    let own = own_everything(&w, &w.plans()).await;
    let asks = questions(&w, &own);
    let changed_inside = changed(&w, &own).await;

    owner_in(&w, None).await;
    let mut empty: BTreeMap<String, String> = asks.iter().map(|(p, _)| (p.clone(), String::new())).collect();
    for (pattern, uri) in &asks {
        let r = w.ask("GET", uri, &w.boss, vec![]).await;
        w.quiet(&r, &format!("the owner, taken out of the drive: GET {uri}"));
        if pattern == "/api/storage" {
            assert!(r.json["folders"].as_array().unwrap().contains(&json!("Elsewhere")), "the copy itself can be chosen: {}", r.json);
        }
        if answered(&r) {
            empty.remove(pattern);
        } else if let Some(why) = empty.get_mut(pattern) {
            *why = format!("{} {}", r.status, String::from_utf8_lossy(&r.bytes).chars().take(90).collect::<String>());
        }
    }
    // Control: with the hiding off, the same questions name the drive on every route it was on.
    let root = &w.app.store.root;
    shown_whole::set(root, true, true);
    let mut named = BTreeSet::new();
    for (pattern, uri) in &asks {
        let r = w.ask("GET", uri, &w.boss, vec![]).await;
        if w.named(&String::from_utf8_lossy(&r.bytes)).is_some() {
            named.insert(pattern.as_str());
        }
    }
    shown_whole::set(root, false, false);

    let allowed: BTreeSet<&str> = NO_DATA.iter().map(|(p, _)| *p).collect();
    let new: Vec<_> = empty.iter().filter(|(p, _)| !allowed.contains(p.as_str())).collect();
    let stale: Vec<_> = allowed.iter().filter(|p| !empty.contains_key(**p)).collect();
    assert!(
        new.is_empty(),
        "stale: {stale:?}; named with the hiding off: {named:?}; changed in the drive: {changed_inside:?}; routes that had nothing to say, so prove nothing (give them data, or list them with a reason): {new:?}"
    );
    assert!(changed_inside.is_empty(), "in the drive these are not what they were: {changed_inside:?}");
    assert!(stale.is_empty(), "these do answer now, take them off NO_DATA: {stale:?}");
    assert_eq!(named, NAMED.iter().copied().collect::<BTreeSet<_>>(), "the routes that need the hiding");
    // The last step alone still takes every PATH out, whatever a source forgets.
    shown_whole::set(root, false, true);
    for uri in [format!("/api/transfers/{}", own.transfer), format!("/api/files/batch/{}", own.batch), "/api/photos/status".to_string()] {
        w.quiet(&boss_gets(&w, &uri).await, &format!("the last step alone: {uri}"));
    }
    shown_whole::set(root, false, false);
}

#[tokio::test]
async fn without_drives_the_owners_answers_are_what_they_were() {
    let w = no_drive().await;
    assert!(boss_posts(&w, &format!("/api/folders?path={}&name=Into", w.boss_is), json!({})).await.status < 300);
    let own = own_everything(&w, &format!("{}/Into", w.boss_is)).await;
    assert_eq!(changed(&w, &own).await, Vec::<String>::new(), "no drive on the server");
}

/// How long the owner's big file list takes with and without the last step, by turns. Not a check
/// (`--ignored`, release build): prints the medians and the middle halves.
#[tokio::test]
#[ignore]
async fn bench_the_owners_big_list() {
    const FILES: usize = 40_000;
    for inside in [false, true] {
        let w = world().await;
        owner_in(&w, inside.then_some("viewer")).await;
        for i in 0..FILES {
            let dir = w.app.store.full(&format!("{}/Year {}/Month {}", w.boss_is, i % 20, i % 240));
            if i < 240 {
                std::fs::create_dir_all(&dir).unwrap();
            }
            std::fs::write(dir.join(format!("Picture {i}.txt")), b"x").unwrap();
        }
        crate::listcache::changed();
        let root = &w.app.store.root;
        for uri in ["/api/files", "/api/info"] {
            let mut ms: [Vec<f64>; 2] = Default::default();
            let mut size = 0;
            for turn in 0..42 {
                let before = turn % 2 == 0;
                shown_whole::set(root, before, before);
                let t = std::time::Instant::now();
                size = boss_gets(&w, uri).await.bytes.len();
                // The first of each makes the kept list.
                if turn > 1 {
                    ms[usize::from(!before)].push(t.elapsed().as_secs_f64() * 1000.0);
                }
            }
            for (what, mut all) in ["before", "after"].into_iter().zip(ms) {
                all.sort_by(f64::total_cmp);
                let at = |q: usize| all[all.len() * q / 4];
                eprintln!(
                    "BENCH owner in the drive: {inside} | {uri} {size} bytes | {what}: {:.2} ms ({:.2}-{:.2}) N={}",
                    at(2),
                    at(1),
                    at(3),
                    all.len()
                );
            }
        }
    }
}
