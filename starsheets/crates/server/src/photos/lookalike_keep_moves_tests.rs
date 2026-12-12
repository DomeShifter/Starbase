//! Card 319 v3 S5a + S5b (spec rules 8 and 9): a v3 Keep moves what a binned copy has onto the
//! kept copy (date, place and camera the kept copy lacks, people tags, a rating, my star, my
//! albums), all or nothing, and Undo takes out only what this Keep added. Through the real HTTP
//! route, as a second user where it matters.

use super::http::send;
use super::lookalike_v3_tests::{app_with, group, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

pub(super) const KEEP: &str = "/api/photos/duplicates/keep";
const UNDO: &str = "/api/photos/duplicates/undo";
pub(super) const XMP: &str = "http://ns.adobe.com/xap/1.0/";
pub(super) const EXIF: &str = "http://ns.adobe.com/exif/1.0/";
pub(super) const TIFF: &str = "http://ns.adobe.com/tiff/1.0/";

pub(super) fn ids_of(app: &Shared) -> HashMap<String, String> {
    app.store.synced_index().unwrap().into_iter().filter(|(_, p)| p.ends_with(".jpg")).map(|(id, p)| (p, id)).collect()
}

pub(super) fn body(g: &Value, bin: &[&str], chosen: &[&str]) -> String {
    json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": chosen}).to_string()
}

pub(super) fn binned(r: &Value) -> Vec<String> {
    let mut v: Vec<String> = r["binned"].as_array().into_iter().flatten().filter_map(|b| b["id"].as_str().map(str::to_string)).collect();
    v.sort();
    v
}

pub(super) fn side_of(app: &Shared, path: &str) -> Option<Vec<u8>> {
    std::fs::read(app.store.full(&format!("{path}.xmp"))).ok()
}

pub(super) fn prop(app: &Shared, path: &str, ns: &str, name: &str) -> Option<String> {
    side_of(app, path).and_then(|b| sidecar::simple_value(&b, ns, name))
}

/// Writes simple properties into `path`'s sidecar (as another app or Starbase's rating would).
pub(super) fn set_side(app: &Shared, path: &str, set: &[(&'static str, &'static str, &'static str, &str)]) {
    let set: Vec<sidecar::SetProp> =
        set.iter().map(|(ns, prefix, name, v)| sidecar::SetProp { ns, prefix, name, value: Some(v.to_string()) }).collect();
    let old = side_of(app, path);
    let sidecar::Merged::Write(b) = sidecar::set_simple(old.as_deref(), &set).unwrap() else { panic!("no sidecar") };
    std::fs::write(app.store.full(&format!("{path}.xmp")), b).unwrap();
}

/// People named in a file's own XMP, as the marks reader stored them.
fn tag(app: &Shared, thumbs: &HashMap<String, String>, path: &str, names: &[&str]) {
    service(&app.store).unwrap().with_db(|ix| {
        let q = "UPDATE lookalike_shot SET people = ?2 WHERE thumb = ?1";
        assert_eq!(ix.conn().execute(q, rusqlite::params![thumbs[path], json!(names).to_string()]).unwrap(), 1);
    });
}

/// The "No people tags" check's names for `name` in `user`'s group (the same reader as the page).
async fn names_in_answer(app: &Shared, user: &str, name: &str) -> Vec<String> {
    let (_, p) = group(app, user, name).await;
    let cells = p[name]["version"]["cells"].as_array().cloned().unwrap_or_default();
    let names = cells.iter().find_map(|c| c["value"]["names"].as_array().cloned()).unwrap_or_default();
    let got: Vec<String> = names.iter().filter_map(|n| n.as_str().map(str::to_string)).collect();
    assert!(!got.is_empty(), "no names for {name} in the answer: {}", p.get(name).cloned().unwrap_or_default());
    got
}

/// a best; b a re-save of a (same version); c a's colours changed (version 2); d a re-save of c.
pub(super) async fn four(what: &str, users: &[&str], dir: &str) -> (Shared, HashMap<String, String>, HashMap<String, String>) {
    let p = |n: &str| format!("{dir}/{n}");
    let f = [(p("a.jpg"), (80, 60)), (p("b.jpg"), (72, 54)), (p("c.jpg"), (64, 48)), (p("d.jpg"), (56, 42))];
    let f: Vec<(&str, (u32, u32))> = f.iter().map(|(x, s)| (x.as_str(), *s)).collect();
    let (app, th) = app_with(what, users, &f).await;
    let (a, b, c, d) = (p("a.jpg"), p("b.jpg"), p("c.jpg"), p("d.jpg"));
    let all = [
        (a.as_str(), b.as_str(), "saved"),
        (a.as_str(), c.as_str(), "colours"),
        (a.as_str(), d.as_str(), "colours"),
        (b.as_str(), c.as_str(), "colours"),
        (b.as_str(), d.as_str(), "colours"),
        (c.as_str(), d.as_str(), "saved"),
    ];
    pairs(&app, &th, &all);
    let ids = ids_of(&app);
    (app, th, ids)
}

/// S5a: b's date, camera, rating and people tags land on a (its version's kept best), in a's
/// sidecar only (the picture is never written); the "No people tags" check reads them there.
/// Undo puts b back and takes out only what this Keep wrote: a title typed on a since stays.
#[tokio::test]
async fn v3_keep_moves_details_tags_and_rating_and_undo_takes_only_ours() {
    let (app, th, ids) = four("lk-v3-moves", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    set_side(
        &app,
        "ada/T/b.jpg",
        &[(EXIF, "exif", "DateTimeOriginal", "2024-05-01T10:00:00"), (TIFF, "tiff", "Make", "Canon"), (XMP, "xmp", "Rating", "4")],
    );
    meta(&app, "ada/T/b.jpg", Some("2024-05-01T10:00:00"), None, Some("Canon"));
    tag(&app, &th, "ada/T/b.jpg", &["Ann"]);
    let picture = std::fs::read(app.store.full("ada/T/a.jpg")).unwrap();
    let (g, p) = group(&app, "ada", "a.jpg").await;
    // S5b rule 4 (James 11 Dec 21:21): b's date and camera move to a, so b is binned by default
    // (no `chosen` needed) and a lists them arriving from b.
    assert_eq!((p["b.jpg"]["v3"]["default"].clone(), p["b.jpg"]["v3"]["default_reason"].clone()), (json!("bin"), json!("moves:date+camera")), "{g}");
    assert_eq!(p["b.jpg"]["v3"]["moves_to"], json!(id("a.jpg")), "{g}");
    assert_eq!(p["a.jpg"]["v3"]["arriving"], json!([{"field": "date", "from": id("b.jpg")}, {"field": "camera", "from": id("b.jpg")}]), "{g}");
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("b.jpg")]), "{}", r.json);
    assert_eq!(prop(&app, "ada/T/a.jpg", EXIF, "DateTimeOriginal").as_deref(), Some("2024-05-01T10:00:00"), "date moved");
    assert_eq!(prop(&app, "ada/T/a.jpg", TIFF, "Make").as_deref(), Some("Canon"), "camera moved");
    assert_eq!(prop(&app, "ada/T/a.jpg", XMP, "Rating").as_deref(), Some("4"), "rating moved");
    assert_eq!(std::fs::read(app.store.full("ada/T/a.jpg")).unwrap(), picture, "the picture file is never written");
    assert_eq!(names_in_answer(&app, "ada", "a.jpg").await, vec!["Ann".to_string()], "tags read by the same check");
    // A title typed on a after the Keep is not ours: Undo leaves it.
    let old = side_of(&app, "ada/T/a.jpg");
    let info = sidecar::Info { title: "Later".into(), ..sidecar::Info::default() };
    let sidecar::Merged::Write(b) = sidecar::merge_info(old.as_deref(), &info).unwrap() else { panic!() };
    std::fs::write(app.store.full("ada/T/a.jpg.xmp"), b).unwrap();
    let u = send(&app, "POST", UNDO, Some("ada"), &[], &json!({"keep_id": r.json["keep_id"], "binned": r.json["binned"]}).to_string()).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(app.store.full("ada/T/b.jpg").is_file(), "b is back");
    assert_eq!(ids_of(&app), ids, "the same ids");
    assert_eq!(prop(&app, "ada/T/a.jpg", EXIF, "DateTimeOriginal"), None, "our date taken out");
    assert_eq!(prop(&app, "ada/T/a.jpg", XMP, "Rating"), None, "our rating taken out");
    assert_eq!(sidecar::read_info(&side_of(&app, "ada/T/a.jpg").unwrap()).title, "Later", "a later title stays");
    assert!(keep_merge::keep_people(side_of(&app, "ada/T/a.jpg").as_deref()).is_empty(), "our names taken out");
}

/// Rule 9 (v): the second kept copy's sidecar can't be written: nothing is binned and the first
/// sidecar is back byte for byte.
#[tokio::test]
async fn v3_keep_second_sidecar_fails_then_nothing_binned_and_first_is_back() {
    let (app, th, ids) = four("lk-v3-moves-fail", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let info = sidecar::Info { title: "Mine".into(), ..sidecar::Info::default() };
    let sidecar::Merged::Write(b) = sidecar::merge_info(None, &info).unwrap() else { panic!() };
    std::fs::write(app.store.full("ada/T/a.jpg.xmp"), b).unwrap();
    let before = side_of(&app, "ada/T/a.jpg").unwrap();
    tag(&app, &th, "ada/T/b.jpg", &["Ann"]);
    tag(&app, &th, "ada/T/d.jpg", &["Di"]);
    keep_merge::fail_write(&app.store.full("ada/T/c.jpg").to_string_lossy());
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg"), &id("d.jpg")], &[])).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(r.json["error"].as_str().unwrap_or("").contains("Couldn't add the details"), "{}", r.json);
    assert!(app.store.full("ada/T/b.jpg").is_file() && app.store.full("ada/T/d.jpg").is_file(), "nothing binned");
    assert_eq!(side_of(&app, "ada/T/a.jpg").unwrap(), before, "the first sidecar is back byte for byte");
    assert_eq!(side_of(&app, "ada/T/c.jpg"), None);
}

/// Rule 8 target: tags go to the same version's kept copy; a whole version binned goes to the
/// group's top kept copy.
#[tokio::test]
async fn v3_keep_tags_go_to_the_version_then_the_group_top() {
    let (app, th, ids) = four("lk-v3-moves-target", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    tag(&app, &th, "ada/T/b.jpg", &["Ann"]);
    tag(&app, &th, "ada/T/c.jpg", &["Cy"]);
    tag(&app, &th, "ada/T/d.jpg", &["Di"]);
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("d.jpg")], &[])).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(keep_merge::keep_people(side_of(&app, "ada/T/c.jpg").as_deref()), vec!["Di".to_string()], "d's tags on c");
    assert_eq!(side_of(&app, "ada/T/a.jpg"), None, "a untouched");
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("c.jpg"), &id("b.jpg")], &[&id("c.jpg")])).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let mut got = keep_merge::keep_people(side_of(&app, "ada/T/a.jpg").as_deref());
    got.sort();
    assert_eq!(got, vec!["Ann".to_string(), "Cy".to_string(), "Di".to_string()], "c's (and d's, moved to c) and b's on a");
}

/// U2: Ben's file is the version best: the tags go to ada's own kept copy, never Ben's.
#[tokio::test]
async fn v3_keep_never_writes_bens_copy() {
    let f = [("ben/T/a.jpg", (80, 60)), ("ada/M/b.jpg", (64, 48)), ("ada/M/c.jpg", (56, 42))];
    let (app, th) = app_with("lk-v3-moves-ben", &["ada", "ben"], &f).await;
    pairs(&app, &th, &[("ben/T/a.jpg", "ada/M/b.jpg", "saved"), ("ben/T/a.jpg", "ada/M/c.jpg", "saved"), ("ada/M/b.jpg", "ada/M/c.jpg", "saved")]);
    tag(&app, &th, "ada/M/c.jpg", &["Ann"]);
    let ids = ids_of(&app);
    let (g, _) = group(&app, "ada", "b.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&ids["ada/M/c.jpg"]], &[&ids["ada/M/c.jpg"]])).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(side_of(&app, "ben/T/a.jpg"), None, "Ben's sidecar untouched");
    assert_eq!(keep_merge::keep_people(side_of(&app, "ada/M/b.jpg").as_deref()), vec!["Ann".to_string()]);
}

/// S5b (M5, U2): a starred, rated copy in my album and in Ben's album is binned by default; my
/// star and my album move to the kept copy, Ben's album is never written and his album's name is
/// never in my reply. Undo takes out only the rows this Keep added; then Bin -> Restore gives b
/// back starred and in the album.
#[tokio::test]
async fn v3_keep_moves_my_star_and_album_and_undo_takes_only_ours() {
    let (app, _, ids) = four("lk-v3-moves-star", &["ada", "ben"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    set_side(&app, "ada/T/b.jpg", &[(XMP, "xmp", "Rating", "3")]);
    let star = send(&app, "POST", &format!("/api/files/{}/star", id("b.jpg")), Some("ada"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    assert!(albums::save_for(&app, "ada", vec![json!({"id": "al1", "name": "Trip", "files": [id("b.jpg")]})]).is_ok());
    let bens = vec![json!({"id": "al2", "name": "ZZBENSECRET", "files": [id("b.jpg")]})];
    assert!(albums::save_for(&app, "ben", bens.clone()).is_ok());
    let starred = |app: &Shared| -> Vec<String> {
        let p = crate::spaces::prefs_for_display(&app.store, "ada");
        p["starred"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
    };
    let trip = |app: &Shared| albums::files_of(&albums::load_for(app, "ada")[0]);
    let (g, p) = group(&app, "ada", "a.jpg").await;
    assert_eq!(p["b.jpg"]["v3"]["default"], json!("bin"), "a star, an album or a rating never keeps a copy {g}");
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("b.jpg")]), "{}", r.json);
    assert!(starred(&app).contains(&format!("f:{}", id("a.jpg"))), "my star moved");
    assert!(trip(&app).contains(&id("a.jpg")), "my album moved");
    assert_eq!(prop(&app, "ada/T/a.jpg", XMP, "Rating").as_deref(), Some("3"), "rating moved");
    assert_eq!(albums::load_for(&app, "ben"), bens, "Ben's album never written");
    let say = r.json["say"].as_str().unwrap_or("");
    assert!(say.contains("1 star") && say.contains("1 album") && say.contains("1 copy was in ben's album"), "{}", r.json);
    assert!(!r.json.to_string().contains("ZZBENSECRET"), "Ben's album name is private: {}", r.json);
    let u = send(&app, "POST", UNDO, Some("ada"), &[], &json!({"keep_id": r.json["keep_id"], "binned": r.json["binned"]}).to_string()).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!(ids_of(&app), ids, "b back with its id");
    assert!(!starred(&app).contains(&format!("f:{}", id("a.jpg"))), "our star taken out");
    assert!(starred(&app).contains(&format!("f:{}", id("b.jpg"))), "b still starred");
    assert_eq!(trip(&app), vec![id("b.jpg")], "our album row taken out, b still in it");
    assert_eq!(prop(&app, "ada/T/a.jpg", XMP, "Rating"), None);
    // Bin -> Restore (RS): b comes back starred and in the album.
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!(binned(&r.json), vec![id("b.jpg")], "{}", r.json);
    let b = &r.json["binned"][0];
    let enc = |s: &str| -> String {
        s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
    };
    let uri = format!("/api/bin/restore?space=ada&name={}&expect={}&exact=1", enc(b["bin"].as_str().unwrap()), enc(b["original"].as_str().unwrap()));
    assert_eq!(send(&app, "POST", &uri, Some("ada"), &[], "{}").await.status, 200);
    assert_eq!(ids_of(&app), ids);
    assert!(starred(&app).contains(&format!("f:{}", id("b.jpg"))) && trip(&app).contains(&id("b.jpg")));
    assert_eq!(prop(&app, "ada/T/b.jpg", XMP, "Rating").as_deref(), Some("3"), "b's own rating came back with it");
}

/// Rule 9 (vi): the album rows can't be saved: the stars and the sidecar written are put back,
/// nothing is binned.
#[tokio::test]
async fn v3_keep_album_save_fails_then_everything_rolls_back() {
    let (app, th, ids) = four("lk-v3-moves-dbfail", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    tag(&app, &th, "ada/T/b.jpg", &["Ann"]);
    let star = send(&app, "POST", &format!("/api/files/{}/star", id("b.jpg")), Some("ada"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200);
    assert!(albums::save_for(&app, "ada", vec![json!({"id": "al1", "name": "Trip", "files": [id("b.jpg")]})]).is_ok());
    keep_merge::fail_write(&albums::path_for(&app.store, "ada").to_string_lossy());
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(app.store.full("ada/T/b.jpg").is_file(), "nothing binned");
    assert_eq!(side_of(&app, "ada/T/a.jpg"), None, "the sidecar written is put back");
    let p = crate::spaces::prefs_for_display(&app.store, "ada");
    assert!(!p["starred"].to_string().contains(&format!("f:{}", id("a.jpg"))), "the star is put back");
}

/// Card 177 tri-state: the kept copy's sidecar can't be read as XMP, so what it already has is
/// unknown: Keep refuses and bins nothing (never "moves nothing and bins").
#[tokio::test]
async fn v3_keep_unreadable_kept_sidecar_refuses() {
    let (app, th, ids) = four("lk-v3-moves-unread", &["ada"], "ada/T").await;
    tag(&app, &th, "ada/T/b.jpg", &["Ann"]);
    std::fs::write(app.store.full("ada/T/a.jpg.xmp"), b"not xmp at all").unwrap();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&ids["ada/T/b.jpg"]], &[])).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(app.store.full("ada/T/b.jpg").is_file(), "nothing binned");
    assert_eq!(side_of(&app, "ada/T/a.jpg").as_deref(), Some(&b"not xmp at all"[..]), "nothing written");
}

/// S4 round-2 review: with sign-in off the albums live under "local" (the albums writer's key).
/// Every Keep-path reader uses that key: an album copy is never binned without its album moving.
#[tokio::test]
async fn sign_in_off_album_copy_is_never_lost() {
    let (app, _, ids) = four("lk-v3-moves-local", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let off: Shared = Arc::new(crate::App {
        store: Store { root: app.store.root.clone(), keep: 3, spaces: true },
        base: app.base.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: false,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    assert!(albums::save_for(&off, "local", vec![json!({"id": "al1", "name": "Trip", "files": [id("b.jpg")]})]).is_ok());
    let p = dups_keep::Protect::load(&off, None);
    assert_eq!(p.why(&id("b.jpg")), Some(dups_keep::IN_ALBUM), "the old Keep's reader sees the album");
    let p = dups_keep::Protect::try_load(&off, None).unwrap();
    assert_eq!(p.why(&id("b.jpg")), Some(dups_keep::IN_ALBUM), "the strict reader too");
    let g = super::http::get(&off, "/api/photos/lookalikes", None, &[]).await;
    let has = |g: &&Value| g["photos"].as_array().into_iter().flatten().any(|p| p["name"] == "a.jpg");
    let g0 = g.json["groups"].as_array().into_iter().flatten().find(has).cloned().unwrap_or(Value::Null);
    let r = send(&off, "POST", KEEP, None, &[], &body(&g0, &[&id("b.jpg")], &[])).await;
    let trip = albums::files_of(&albums::load_for(&off, "local")[0]);
    assert!(off.store.full("ada/T/b.jpg").is_file() || trip.contains(&id("a.jpg")), "b binned and its album lost: {} {}", r.status, r.json);
}

/// Review r887 M1: a title, caption and labels typed on a binned copy (Info panel) are never
/// silently binned with it (the old Keep moved them): they reach the kept copy, or Keep refuses.
#[tokio::test]
async fn r887_typed_title_caption_labels_on_binned_copy_are_not_lost() {
    let (app, _th, ids) = four("lk-v3-r887-info", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let info = sidecar::Info { title: "Beach day".into(), caption: "With Gran".into(), labels: vec!["Holiday".into()], ..sidecar::Info::default() };
    let sidecar::Merged::Write(b) = sidecar::merge_info(None, &info).unwrap() else { panic!() };
    std::fs::write(app.store.full("ada/T/b.jpg.xmp"), b).unwrap();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    match r.status {
        409 => assert!(app.store.full("ada/T/b.jpg").is_file(), "{}", r.json),
        200 => {
            assert_eq!(binned(&r.json), vec![id("b.jpg")], "{}", r.json);
            let got = side_of(&app, "ada/T/a.jpg").map(|s| sidecar::read_info(&s)).unwrap_or_default();
            assert_eq!(
                (got.title.as_str(), got.caption.as_str(), got.labels.clone()),
                ("Beach day", "With Gran", vec!["Holiday".to_string()]),
                "b's typed title/caption/labels were binned without reaching the kept copy: {}",
                r.json
            );
        }
        s => panic!("{s} {}", r.json),
    }
}

fn info_side(app: &Shared, path: &str, info: &sidecar::Info) {
    let sidecar::Merged::Write(b) = sidecar::merge_info(side_of(app, path).as_deref(), info).unwrap() else { panic!() };
    std::fs::write(app.store.full(&format!("{path}.xmp")), b).unwrap();
}

/// James 2026-12-11 (887 r2 M1): two different typed titles do not refuse the Keep: the kept
/// copy keeps its own title and the other title goes to the Bin with its copy.
#[tokio::test]
async fn r887_different_titles_keep_the_kept_copys_text() {
    let (app, _th, ids) = four("lk-v3-r887-clash", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    info_side(&app, "ada/T/a.jpg", &sidecar::Info { title: "Kept title".into(), ..sidecar::Info::default() });
    info_side(&app, "ada/T/b.jpg", &sidecar::Info { title: "Other title".into(), caption: "Cap".into(), ..sidecar::Info::default() });
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(binned(&r.json), vec![id("b.jpg")], "{}", r.json);
    let got = side_of(&app, "ada/T/a.jpg").map(|s| sidecar::read_info(&s)).unwrap_or_default();
    assert_eq!((got.title.as_str(), got.caption.as_str()), ("Kept title", "Cap"), "{}", r.json);
}

/// Sweep (review r887): subject, copyright, artist and licence typed on a binned copy move like a
/// title; Undo takes them out again; an Undo with no record left says so (L2).
#[tokio::test]
async fn r887_info_text_moves_and_undo_says_when_left() {
    let (app, _th, ids) = four("lk-v3-r887-text", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let info = sidecar::Info {
        subject: "Gran".into(),
        copyright: "Ada 2026".into(),
        artist: "Ada".into(),
        licence: "CC-BY".into(),
        labels: vec!["Sea".into()],
        ..sidecar::Info::default()
    };
    info_side(&app, "ada/T/b.jpg", &info);
    info_side(&app, "ada/T/a.jpg", &sidecar::Info { labels: vec!["sea".into(), "Sand".into()], ..sidecar::Info::default() });
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("b.jpg")]), "{}", r.json);
    let got = side_of(&app, "ada/T/a.jpg").map(|s| sidecar::read_info(&s)).unwrap_or_default();
    assert_eq!(
        (got.subject.as_str(), got.copyright.as_str(), got.artist.as_str(), got.licence.as_str(), got.labels.len()),
        ("Gran", "Ada 2026", "Ada", "CC-BY", 2),
        "{}",
        r.json
    );
    let u = send(&app, "POST", UNDO, Some("ada"), &[], &json!({"keep_id": r.json["keep_id"], "binned": r.json["binned"]}).to_string()).await;
    assert_eq!((u.status, u.json["say"].as_str()), (200, Some("")), "{}", u.json);
    let got = side_of(&app, "ada/T/a.jpg").map(|s| sidecar::read_info(&s)).unwrap_or_default();
    assert_eq!((got.subject.as_str(), got.licence.as_str(), got.labels.len()), ("", "", 2), "{}", u.json);
    // The same Undo again: its record is gone, so it says some details were left (never silent).
    let again = send(&app, "POST", UNDO, Some("ada"), &[], &json!({"keep_id": r.json["keep_id"], "binned": []}).to_string()).await;
    assert_ne!(again.json["say"].as_str().unwrap_or_default(), "", "{}", again.json);
}

/// Review r887b M2: a re-save edited in Starbase since the page loaded (Bin by default, not chosen)
/// is not binned with its edits: rule 2 makes an edited copy its own version (Keep). The group is
/// refused ("changed since you looked"), nothing in it binned, and the app asks again.
#[tokio::test]
async fn r887b_copy_edited_since_the_page_loaded_is_not_binned_unchosen() {
    let (app, _th, ids) = four("lk-v3-r887b-edit", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, p) = group(&app, "ada", "a.jpg").await;
    assert_eq!(p["b.jpg"]["v3"]["default"], json!("bin"), "{g}");
    let e: super::model::Edits = serde_json::from_str(r#"{"saturation": -40}"#).unwrap();
    let geo = super::sidecar::Geo { width: 72, height: 54, orientation: 1 };
    let super::sidecar::Merged::Write(x) = super::sidecar::merge(None, Some(&e), &geo).unwrap() else { panic!() };
    std::fs::write(app.store.full("ada/T/b.jpg.xmp"), x).unwrap();
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg"), &id("c.jpg")], &[])).await;
    assert!(app.store.full("ada/T/b.jpg").is_file(), "edited b binned unchosen: {} {}", r.status, r.json);
    assert!(app.store.full("ada/T/c.jpg").is_file(), "the group was not refused whole: {} {}", r.status, r.json);
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some(super::lookalike_keep::CHANGED)), "{}", r.json);
}

fn edits_side(app: &Shared, path: &str, sat: i32) {
    let e: super::model::Edits = serde_json::from_str(&format!(r#"{{"saturation": {sat}}}"#)).unwrap();
    let geo = super::sidecar::Geo { width: 72, height: 54, orientation: 1 };
    let super::sidecar::Merged::Write(x) = super::sidecar::merge(None, Some(&e), &geo).unwrap() else { panic!() };
    std::fs::write(app.store.full(&format!("{path}.xmp")), x).unwrap();
}

/// r887c: M1 Undo brings the binned copy back with its own title, and the kept copy keeps its own.
#[tokio::test]
async fn r887c_m1_undo_restores_the_other_title() {
    let (app, _th, ids) = four("lk-v3-r887c-m1", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    info_side(&app, "ada/T/a.jpg", &sidecar::Info { title: "Kept title".into(), ..sidecar::Info::default() });
    info_side(&app, "ada/T/b.jpg", &sidecar::Info { title: "Other title".into(), caption: "Cap".into(), ..sidecar::Info::default() });
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("b.jpg")]), "{}", r.json);
    assert!(!app.store.full("ada/T/b.jpg").exists());
    let u = send(&app, "POST", UNDO, Some("ada"), &[], &json!({"keep_id": r.json["keep_id"], "binned": r.json["binned"]}).to_string()).await;
    assert_eq!(u.status, 200, "{}", u.json);
    let b = side_of(&app, "ada/T/b.jpg").map(|s| sidecar::read_info(&s)).unwrap_or_default();
    assert_eq!((b.title.as_str(), b.caption.as_str()), ("Other title", "Cap"), "{}", u.json);
    let a = side_of(&app, "ada/T/a.jpg").map(|s| sidecar::read_info(&s)).unwrap_or_default();
    assert_eq!((a.title.as_str(), a.caption.as_str()), ("Kept title", ""), "{}", u.json);
}

/// r887c: a copy edited on disk BEFORE the page loaded, but after the index last read it (another
/// app, or the reader not caught up): the page judges it from the index, the stamp from the disk.
#[tokio::test]
async fn r887c_edit_the_index_has_not_seen_is_not_binned_unchosen() {
    let (app, _th, ids) = four("lk-v3-r887c-lag", &["ada"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    edits_side(&app, "ada/T/b.jpg", -40);
    let (g, p) = group(&app, "ada", "a.jpg").await;
    eprintln!("r887c b default = {}", p["b.jpg"]["v3"]["default"]);
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert!(
        app.store.full("ada/T/b.jpg").is_file(),
        "edited b binned unchosen: {} {} (page default {})",
        r.status,
        r.json,
        p["b.jpg"]["v3"]["default"]
    );
}

/// r887c: a sidecar rewritten to the same size within the same mtime tick (coarse NAS clock).
#[tokio::test]
async fn r887c_same_size_same_mtime_edit_is_caught() {
    let (app, _th, ids) = four("lk-v3-r887c-tick", &["ada"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    edits_side(&app, "ada/T/b.jpg", -40);
    let (g, p) = group(&app, "ada", "a.jpg").await;
    eprintln!("r887c tick b default = {}", p["b.jpg"]["v3"]["default"]);
    let full = app.store.full("ada/T/b.jpg.xmp");
    let before = std::fs::read(&full).unwrap();
    let t = std::fs::metadata(&full).unwrap().modified().unwrap();
    edits_side(&app, "ada/T/b.jpg", -50);
    let after = std::fs::read(&full).unwrap();
    std::fs::OpenOptions::new().write(true).open(&full).unwrap().set_modified(t).unwrap();
    eprintln!("r887c tick sizes {} {}", before.len(), after.len());
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert!(app.store.full("ada/T/b.jpg").is_file(), "same-size same-time edit binned: {} {}", r.status, r.json);
}

/// r887c L8 (tri-state): a sidecar that can't be read (here a folder where b's .xmp should be)
/// never reads as "no sidecar": the whole group is refused, nothing in it binned.
#[tokio::test]
async fn r887c_unreadable_sidecar_refuses_the_group() {
    let (app, _th, ids) = four("lk-v3-r887c-l8", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    std::fs::create_dir(app.store.full("ada/T/b.jpg.xmp")).unwrap();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg"), &id("c.jpg")], &[])).await;
    assert!(app.store.full("ada/T/c.jpg").is_file(), "the group was not refused whole: {} {}", r.status, r.json);
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some(super::lookalike_keep::CHANGED)), "{}", r.json);
}

// ---- r887d review probes (round 4): P1-P4 pin the sidecar checks, P5 = M5 ----

/// P1: Info title rewritten to the same size within the same mtime tick (edited 0 both times):
/// only the content hash can catch it.
#[tokio::test]
async fn r887d_p1_same_size_title_rewrite_same_tick_refuses() {
    let (app, _th, ids) = four("lk-v3-r887d-p1", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    info_side(&app, "ada/T/b.jpg", &sidecar::Info { title: "Aaaa".into(), ..sidecar::Info::default() });
    let (g, p) = group(&app, "ada", "a.jpg").await;
    eprintln!("r887d p1 b default = {}", p["b.jpg"]["v3"]["default"]);
    let full = app.store.full("ada/T/b.jpg.xmp");
    let before = std::fs::read(&full).unwrap();
    let t = std::fs::metadata(&full).unwrap().modified().unwrap();
    std::fs::write(&full, String::from_utf8(before.clone()).unwrap().replace("Aaaa", "Bbbb")).unwrap();
    std::fs::OpenOptions::new().write(true).open(&full).unwrap().set_modified(t).unwrap();
    let after = std::fs::read(&full).unwrap();
    assert_eq!(before.len(), after.len());
    assert_ne!(before, after);
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    assert!(app.store.full("ada/T/b.jpg").is_file(), "same-size title rewrite binned: {} {}", r.status, r.json);
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some(super::lookalike_keep::CHANGED)), "{}", r.json);
}

/// P2: an edited copy the index HAS read: page and Keep prints agree, so a Keep of another copy
/// in the group goes through (not refuse-always).
#[tokio::test]
async fn r887d_p2_edited_copy_index_knows_keep_goes_through() {
    let (app, _th, ids) = four("lk-v3-r887d-p2", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    edits_side(&app, "ada/T/b.jpg", -40);
    service(&app.store).unwrap().with_db(|ix| {
        assert_eq!(ix.conn().execute("UPDATE photos SET edits = 'probe' WHERE path = 'ada/T/b.jpg'", []).unwrap(), 1);
    });
    let (g, p) = group(&app, "ada", "a.jpg").await;
    eprintln!(
        "r887d p2 b default = {} d default = {}",
        p.get("b.jpg").map(|x| x["v3"]["default"].clone()).unwrap_or_default(),
        p.get("d.jpg").map(|x| x["v3"]["default"].clone()).unwrap_or_default()
    );
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("d.jpg")], &[])).await;
    eprintln!("r887d p2 keep = {} {}", r.status, r.json);
    assert_eq!(r.status, 200, "edited copy known to the index refuses every Keep: {}", r.json);
    assert!(app.store.full("ada/T/b.jpg").is_file());
}

/// P3: the sidecar reads fine at the page but not at Keep (a folder where the .xmp was).
#[tokio::test]
async fn r887d_p3_keep_time_read_error_refuses() {
    let (app, _th, ids) = four("lk-v3-r887d-p3", &["ada"], "ada/T").await;
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, _) = group(&app, "ada", "a.jpg").await;
    std::fs::create_dir(app.store.full("ada/T/b.jpg.xmp")).unwrap();
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg"), &id("c.jpg")], &[])).await;
    assert!(app.store.full("ada/T/c.jpg").is_file(), "not refused whole: {} {}", r.status, r.json);
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some(super::lookalike_keep::CHANGED)), "{}", r.json);
}

/// P4: M3 test, but asserting the refusal itself (not only that b is still there).
#[tokio::test]
async fn r887d_p4_index_lag_refuses_with_changed() {
    let (app, _th, ids) = four("lk-v3-r887d-p4", &["ada"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    edits_side(&app, "ada/T/b.jpg", -40);
    let (g, p) = group(&app, "ada", "a.jpg").await;
    eprintln!("r887d p4 b default = {}", p["b.jpg"]["v3"]["default"]);
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg"), &id("c.jpg")], &[])).await;
    assert!(app.store.full("ada/T/c.jpg").is_file(), "not refused whole: {} {}", r.status, r.json);
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some(super::lookalike_keep::CHANGED)), "{}", r.json);
}

/// P5: the PICTURE (not its sidecar) rewritten on disk by another app after the index read it
/// (index lagging): Keep compares only the index's size/mtime, so is the new file binned unchosen?
#[tokio::test]
async fn r887d_p5_picture_rewritten_index_lagging_is_not_binned_unchosen() {
    let (app, _th, ids) = four("lk-v3-r887d-p5", &["ada"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    let id = |n: &str| ids[&format!("ada/T/{n}")].clone();
    let (g, p) = group(&app, "ada", "a.jpg").await;
    eprintln!("r887d p5 b default = {}", p["b.jpg"]["v3"]["default"]);
    let full = app.store.full("ada/T/b.jpg");
    let mut bytes = std::fs::read(&full).unwrap();
    bytes.extend_from_slice(b"another app saved more here");
    std::fs::write(&full, &bytes).unwrap();
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("b.jpg")], &[])).await;
    eprintln!("r887d p5 keep = {} {}", r.status, r.json);
    assert!(app.store.full("ada/T/b.jpg").is_file(), "b rewritten on disk binned unchosen: {} {}", r.status, r.json);
    assert_eq!((r.status, r.json["error"].as_str()), (409, Some(super::lookalike_keep::CHANGED)), "{}", r.json);
}
