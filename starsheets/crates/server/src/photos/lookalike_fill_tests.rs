//! Card 368 S4a (spec M1, M3, P5, P5a, P10, E1, E6, E13, E16, E17; onepage "Decided for you"): a
//! Keep whose request carries `"fill": 2` fills each kept copy's missing date, place and camera
//! from the plan the shared rule computes (`lookalike_arrive::arriving_all`, the plan the page
//! previews as `v3.plan`), into ONE file per kept copy. Without the flag Keep does what it does
//! today. Every test goes through the real HTTP route.
//!
//! The request (read only with the flag): `"shown"` is the list of arrivals the page drew for
//! the ticks it sends, `{"to": receiver file id, "field", "from": giver copy id}`. The server
//! only compares it with its own plan; no value in the body is ever written.

use super::http::{Got, get, send};
use super::lookalike_giver_tests::{OLD, date_from, fresh, v3};
use super::lookalike_keep_moves_tests::{EXIF, KEEP, TIFF, XMP, binned, body, four, ids_of, prop, set_side, side_of};
use super::lookalike_v3_tests::{app_with, app_with_bytes, meta, pairs};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const UNDO: &str = "/api/photos/duplicates/undo";
/// A later date than `OLD` (16 May 2013).
pub(super) const NEW: &str = "2019-06-03T10:00:00";
pub(super) const MINE: &str = "ada/M/b.jpg";
pub(super) const LESSER: &str = "ada/M/c.jpg";
/// A folder name that must never leave its owner's space (spec M3, checklist class 11).
pub(super) const SECRET: &str = "ZZPRIVATEPARENT";

/// A date in `path`'s details file (what Keep reads from the disk) and in the index (what the
/// page reads), as the reader would have left them.
pub(super) fn give(app: &Shared, path: &str, date: &str) {
    set_side(app, path, &[(EXIF, "exif", "DateTimeOriginal", date)]);
    meta(app, path, Some(date), None, None);
}

pub(super) fn date_of(app: &Shared, path: &str) -> Option<String> {
    prop(app, path, EXIF, "DateTimeOriginal")
}

pub(super) fn id(p: &HashMap<String, Value>, name: &str) -> String {
    p[name]["id"].as_str().unwrap_or_else(|| panic!("no copy {name} in the group")).to_string()
}

/// What the page shows arriving under its default ticks (`v3.plan` of every copy): the list a
/// filling Keep sends back (spec D2).
pub(super) fn shown(g: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for p in g["photos"].as_array().into_iter().flatten() {
        let plan = &p["v3"]["plan"];
        for a in plan["added"].as_array().into_iter().flatten() {
            out.push(json!({"to": plan["keeper"], "field": a["field"], "from": a["from"]}));
        }
    }
    out
}

/// The body of a filling Keep: today's body plus the flag and the shown arrivals.
pub(super) fn fill_body(g: &Value, bin: &[&str], shown: &[Value]) -> String {
    json!({"lookalike": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": [], "fill": 2, "shown": shown}).to_string()
}

/// A filling Keep of group `g` with the page's default ticks `bin` and what the page showed.
pub(super) async fn keep_fill(app: &Shared, user: &str, g: &Value, bin: &[&str]) -> Got {
    send(app, "POST", KEEP, Some(user), &[], &fill_body(g, bin, &shown(g))).await
}

pub(super) async fn undo(app: &Shared, user: &str, r: &Value) -> Got {
    send(app, "POST", UNDO, Some(user), &[], &json!({"keep_id": r["keep_id"], "binned": r["binned"]}).to_string()).await
}

/// `folder` is shared with `with` to view (`on`), or with nobody.
pub(super) fn share(app: &Shared, folder: &str, with: &str, on: bool) {
    let id = app.store.synced_folders().unwrap().into_iter().find(|(_, p)| p == folder).unwrap().0;
    let people = if on { vec![(with.into(), crate::sharing::Role::View)] } else { vec![] };
    let s = crate::sharing::Share { people, ..Default::default() };
    crate::sharing::set(&app.store, crate::sharing::Item::Folder(&id), &s).unwrap();
}

/// Ben's a.jpg in `ben_dir` (the bigger picture, never ada's to change), ada's b.jpg (her best
/// copy: kept) and c.jpg (binned by default) in ada/M. Ben's folder is shared with nobody: ada
/// owns the server, so it is in her library and Ben's copy is in her group (card 345 S4, James
/// 19 Dec: shared with her by name, it would only be in her Shared with me).
/// Returns Ben's picture's path.
pub(super) async fn with_ben(what: &str, ben_dir: &str) -> (Shared, String) {
    let ben = format!("{ben_dir}/a.jpg");
    let (app, th) = app_with(what, &["ada", "ben"], &[(ben.as_str(), (80, 60)), (MINE, (64, 48)), (LESSER, (56, 42))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(&ben, MINE, "saved"), (&ben, LESSER, "saved"), (MINE, LESSER, "saved")]);
    (app, ben)
}

/// a.jpg (best) + b.jpg (its re-save) and c.jpg (a's colours changed: version 2) + d.jpg (its
/// re-save), all ada's, in ada/T. By default a and c are kept, b and d binned.
pub(super) async fn four_held(what: &str) -> Shared {
    let (app, _, _) = four(what, &["ada"], "ada/T").await;
    super::hold_index_lag(&app.store.root);
    app
}

fn taken_in_index(app: &Shared, path: &str) -> Option<String> {
    service(&app.store).unwrap().with_db(|ix| ix.conn().query_row("SELECT taken FROM photos WHERE path = ?1", [path], |r| r.get(0)).unwrap())
}

/// M1: a Keep without the flag does exactly what it does today, also when the body carries a
/// shown list: a kept copy gives nothing. Control: the same scene with the flag fills a.jpg.
#[tokio::test]
async fn old_shape_keep_writes_only_todays_targets() {
    let app = four_held("lk-fill-old").await;
    give(&app, "ada/T/c.jpg", OLD);
    let c_before = side_of(&app, "ada/T/c.jpg");
    for what in ["no flag", "a shown list without the flag", "fill: 1"] {
        let (g, p) = fresh(&app, "ada", "a.jpg").await;
        assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "c.jpg", OLD, None)]), "setup, {what}: the page previews it: {g}");
        let (b, d) = (id(&p, "b.jpg"), id(&p, "d.jpg"));
        let mut old: Value = serde_json::from_str(&body(&g, &[&b, &d], &[])).unwrap();
        match what {
            "a shown list without the flag" => old["shown"] = json!(shown(&g)),
            "fill: 1" => (old["fill"], old["shown"]) = (json!(1), json!(shown(&g))),
            _ => {}
        }
        let r = send(&app, "POST", KEEP, Some("ada"), &[], &old.to_string()).await;
        assert_eq!((r.status, binned(&r.json).len()), (200, 2), "{what}: {}", r.json);
        assert_eq!(side_of(&app, "ada/T/a.jpg"), None, "{what}: a kept copy gave its date without the flag");
        assert_eq!(side_of(&app, "ada/T/c.jpg"), c_before, "{what}");
        assert_eq!(undo(&app, "ada", &r.json).await.status, 200, "{what}");
        assert!(app.store.full("ada/T/b.jpg").is_file() && app.store.full("ada/T/d.jpg").is_file(), "{what}: Undo");
    }
    // Control: the same read sees the date arrive when the flag is sent.
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(OLD), "control: with the flag c's date fills a");
}

/// E1 (P5): two kept versions lack a date and a binned copy has it: both get it.
#[tokio::test]
async fn p5_two_kept_versions_both_get_the_date() {
    let app = four_held("lk-fill-e1").await;
    give(&app, "ada/T/b.jpg", OLD);
    let pictures: Vec<Vec<u8>> = ["a", "c"].iter().map(|n| std::fs::read(app.store.full(&format!("ada/T/{n}.jpg"))).unwrap()).collect();
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let defaults = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"].map(|n| v3(&p, n, "default"));
    assert_eq!(defaults, [json!("keep"), json!("bin"), json!("keep"), json!("bin")], "setup: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!((r.status, binned(&r.json).len()), (200, 2), "{}", r.json);
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(OLD), "its own version's kept copy");
    assert_eq!(date_of(&app, "ada/T/c.jpg").as_deref(), Some(OLD), "the other version's kept copy gets it too");
    let now: Vec<Vec<u8>> = ["a", "c"].iter().map(|n| std::fs::read(app.store.full(&format!("ada/T/{n}.jpg"))).unwrap()).collect();
    assert_eq!(now, pictures, "the picture files are never written");
}

/// P5, E16: a copy that stays gives too, and giving never changes it.
#[tokio::test]
async fn p5_a_kept_copy_gives_and_is_not_changed() {
    let app = four_held("lk-fill-kept").await;
    give(&app, "ada/T/c.jpg", OLD);
    let c_before = side_of(&app, "ada/T/c.jpg");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(OLD), "the kept copy c.jpg gives its date to a.jpg");
    assert_eq!(side_of(&app, "ada/T/c.jpg"), c_before, "the giver's details file is byte-identical");
    assert!(c_before.is_some() && app.store.full("ada/T/c.jpg").is_file());
}

/// E4: a date the kept copy has in its details file (typed) is never replaced. Lead, 18 Dec
/// 06:05Z: a kept copy with only half a place counts as having NO place: a giver's whole place
/// fills it, and Undo puts the half back exactly. Control: the other kept copy, which has
/// neither, gets both.
#[tokio::test]
async fn p5_a_typed_date_is_never_replaced_and_half_a_place_is_filled() {
    let app = four_held("lk-fill-has").await;
    let (lat, lon) = ("51,30.0000N", "0,7.0000W");
    set_side(&app, "ada/T/a.jpg", &[(EXIF, "exif", "DateTimeOriginal", NEW), (EXIF, "exif", "GPSLatitude", lat)]);
    service(&app.store).unwrap().with_db(|ix| {
        let q = "UPDATE photos SET taken = ?2, lat = 51.5, lon = NULL, make = NULL WHERE path = ?1";
        assert_eq!(ix.conn().execute(q, rusqlite::params!["ada/T/a.jpg", NEW]).unwrap(), 1);
    });
    set_side(
        &app,
        "ada/T/b.jpg",
        &[(EXIF, "exif", "DateTimeOriginal", OLD), (EXIF, "exif", "GPSLatitude", lat), (EXIF, "exif", "GPSLongitude", lon)],
    );
    meta(&app, "ada/T/b.jpg", Some(OLD), Some((51.5, -0.116_666_7)), None);
    let a_before = side_of(&app, "ada/T/a.jpg");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let place = json!([{"field": "place", "from": p["b.jpg"]["id"], "file": p["b.jpg"]["id"]}]);
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], place, "setup: only the place is shown arriving on a.jpg: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(date_of(&app, "ada/T/c.jpg").as_deref(), Some(OLD), "control: c.jpg had no date and gets it");
    assert!(prop(&app, "ada/T/c.jpg", EXIF, "GPSLongitude").is_some(), "control: c.jpg had no place and gets it");
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(NEW), "a.jpg keeps the date in its details file");
    assert!(prop(&app, "ada/T/a.jpg", EXIF, "GPSLongitude").is_some(), "a.jpg had half a place and gets the whole place");
    assert_eq!(undo(&app, "ada", &r.json).await.status, 200);
    // Every value is back exactly; the details file's own layout is the writer's (the latitude
    // was taken out and put back), so the values are compared, not the bytes.
    let values = |b: &Option<Vec<u8>>| {
        let mut v = sidecar::simple_values(b.as_deref().unwrap()).unwrap();
        v.sort();
        v
    };
    let after = side_of(&app, "ada/T/a.jpg");
    assert_eq!(values(&after), values(&a_before), "Undo puts a.jpg's own date and half place back exactly");
    assert_eq!(prop(&app, "ada/T/a.jpg", EXIF, "GPSLongitude"), None, "the place that arrived is gone again");
    assert_eq!(prop(&app, "ada/T/a.jpg", EXIF, "GPSLatitude").as_deref(), Some(lat));
}

/// E6 (James Q3, "facts only"): Ben's copy gives its date. Ben's picture and details file are
/// byte-identical afterwards, and his rating is not copied.
#[tokio::test]
async fn p5_bens_copy_gives_its_date_and_bens_files_are_byte_identical() {
    let (app, ben) = with_ben("lk-fill-ben", "ben/T").await;
    set_side(&app, &ben, &[(EXIF, "exif", "DateTimeOriginal", OLD), (XMP, "xmp", "Rating", "5")]);
    meta(&app, &ben, Some(OLD), None, None);
    let before = (std::fs::read(app.store.full(&ben)).unwrap(), side_of(&app, &ben));
    let (g, p) = fresh(&app, "ada", "b.jpg").await;
    let defaults = [v3(&p, "a.jpg", "default"), v3(&p, "b.jpg", "default"), v3(&p, "c.jpg", "default")];
    assert_eq!(defaults, [json!("hard"), json!("keep"), json!("bin")], "setup: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "c.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "c.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, MINE).as_deref(), Some(OLD), "Ben's copy gives its date to ada's kept copy");
    assert_eq!(prop(&app, MINE, XMP, "Rating"), None, "Ben's rating is not copied");
    assert_eq!((std::fs::read(app.store.full(&ben)).unwrap(), side_of(&app, &ben)), before, "Ben's files are byte-identical");
}

/// M3, D3: for a giver that is not his, only the owner's name is stored: Ben's folder is in none
/// of the five places (the receiver's details file, the Info answer, the Keep reply, the undo
/// file; the page answer says it no more often than before the Keep).
#[tokio::test]
async fn p5_bens_folder_is_stored_and_shown_nowhere() {
    let (app, ben) = with_ben("lk-fill-m3", &format!("ben/{SECRET}")).await;
    give(&app, &ben, OLD);
    let (g, p) = fresh(&app, "ada", "b.jpg").await;
    let page_before = g.to_string().matches(SECRET).count();
    let mine = id(&p, "b.jpg");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "c.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(date_of(&app, MINE).as_deref(), Some(OLD), "setup: Ben's date arrived");
    // 1. The receiver's details file names the owner (the same read that would see a folder).
    let side = String::from_utf8_lossy(&side_of(&app, MINE).unwrap()).to_string();
    assert!(side.to_lowercase().contains("ben"), "the details file names the owner: {side}");
    assert!(!side.contains(SECRET), "Ben's folder is in ada's details file: {side}");
    // 2. The Info answer of ada's kept copy.
    let info = get(&app, &format!("/api/photos/info/{mine}"), Some("ada"), &[]).await;
    assert_eq!(info.status, 200, "{}", info.json);
    assert!(!info.json.to_string().contains(SECRET), "Info shows Ben's folder: {}", info.json);
    // 3. The page answer after the Keep.
    let (g2, _) = fresh(&app, "ada", "b.jpg").await;
    assert!(g2.to_string().matches(SECRET).count() <= page_before, "the page shows Ben's folder more often after the Keep: {g2}");
    // 4. The Keep reply.
    assert!(!r.json.to_string().contains(SECRET), "the Keep reply: {}", r.json);
    // 5. ada's undo file (it holds this Keep's record: the read is not blind).
    let keep_id = r.json["keep_id"].as_str().expect("a filling Keep has an undo record");
    let undo_files: Vec<String> = std::fs::read_dir(app.store.meta())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("keep-undo-"))
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    assert!(undo_files.iter().any(|f| f.contains(keep_id)), "setup: the undo file was read");
    assert!(undo_files.iter().all(|f| !f.contains(SECRET)), "the undo file holds Ben's folder");
}

/// Test 7 rewritten (James Q1; E13): a kept copy that is a stack of identical files is written
/// in ONE file only. Here the date comes from its own identical copy, which is not changed.
#[tokio::test]
async fn p5_only_the_one_file_of_a_kept_stack_gets_the_date() {
    let f = [("ada/S/a.jpg", (80, 60)), ("ada/U/a.jpg", (80, 60)), ("ada/S/b.jpg", (72, 54))];
    let (app, th) = app_with("lk-fill-stack", &["ada"], &f).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[("ada/S/a.jpg", "ada/S/b.jpg", "saved"), ("ada/U/a.jpg", "ada/S/b.jpg", "saved")]);
    let paths: HashMap<String, String> = ids_of(&app).into_iter().map(|(p, i)| (i, p)).collect();
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let one = v3(&p, "a.jpg", "plan")["keeper"].as_str().unwrap_or_else(|| panic!("setup: no file to write: {g}")).to_string();
    let files: Vec<String> =
        p["a.jpg"]["version"]["files"].as_array().into_iter().flatten().filter_map(|f| f["id"].as_str().map(str::to_string)).collect();
    assert_eq!(files.len(), 2, "setup: the two identical files are one copy: {g}");
    let other = files.iter().find(|f| **f != one).unwrap().clone();
    // The date sits on the identical copy that is NOT the one file.
    give(&app, &paths[&other], OLD);
    let other_before = side_of(&app, &paths[&other]);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["keeper"], json!(one), "setup: the same one file: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, &paths[&one]).as_deref(), Some(OLD), "the one file gets the date of its identical copy");
    assert_eq!(side_of(&app, &paths[&other]), other_before, "the other file's details file is byte-identical");
    assert!(app.store.full(&paths[&other]).is_file(), "S4a bins no identical copy (that is S8)");
}

/// P5a (James Q3): of several dates the earliest is the one copied, whichever copy ranks higher.
#[tokio::test]
async fn p5_the_earliest_date_is_the_one_copied() {
    let app = four_held("lk-fill-earliest").await;
    give(&app, "ada/T/b.jpg", NEW);
    give(&app, "ada/T/d.jpg", OLD);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(OLD), "a.jpg: the earliest, not its own version's");
    assert_eq!(date_of(&app, "ada/T/c.jpg").as_deref(), Some(OLD));
}

/// Onepage "Decided for you" (17 Dec) + lead 18 Dec 01:08Z: a kept copy whose own date is a
/// camera's unset clock counts as having no date: the date is written over it (beside the
/// picture, never into it), and Undo leaves no details file behind.
#[tokio::test]
async fn p5_an_unset_clock_date_is_filled_over_and_undo_takes_it_back() {
    let (a, b) = ("ada/T/a.jpg", "ada/T/b.jpg");
    let unset = with_exif(&jpeg(&halves(80, 60)), &exif_block(1, "1970:01:01 00:00:00", None));
    let (app, th) = app_with_bytes("lk-fill-unset", &["ada"], &[(a, unset.clone()), (b, jpeg(&halves(72, 54)))], None).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(a, b, "saved")]);
    meta(&app, a, Some("1970-01-01T00:00:00"), None, None);
    give(&app, b, OLD);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    assert_eq!(v3(&p, "a.jpg", "plan")["added"], json!([date_from(&p, "b.jpg", OLD, None)]), "setup: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "b.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, a).as_deref(), Some(OLD), "the unset clock is written over");
    assert_eq!(std::fs::read(app.store.full(a)).unwrap(), unset, "the picture file is never written");
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!((u.status, u.json["say"].as_str()), (200, Some("")), "{}", u.json);
    assert_eq!(side_of(&app, a), None, "a receiver that had no details file has none after Undo");
    assert_eq!(std::fs::read(app.store.full(a)).unwrap(), unset);
}

/// Failure (checklist class 9): the second kept copy's details file can't be written: nothing
/// is binned and the first is back byte for byte.
#[tokio::test]
async fn p5_second_write_fails_then_nothing_binned_and_the_first_is_back() {
    let app = four_held("lk-fill-fail").await;
    let info = sidecar::Info { title: "Mine".into(), ..sidecar::Info::default() };
    let sidecar::Merged::Write(bytes) = sidecar::merge_info(None, &info).unwrap() else { panic!() };
    std::fs::write(app.store.full("ada/T/a.jpg.xmp"), bytes).unwrap();
    give(&app, "ada/T/b.jpg", OLD);
    let before = side_of(&app, "ada/T/a.jpg");
    keep_merge::fail_write(&app.store.full("ada/T/c.jpg").to_string_lossy());
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let two = json!([date_from(&p, "b.jpg", OLD, None)]);
    assert_eq!((v3(&p, "a.jpg", "plan")["added"].clone(), v3(&p, "c.jpg", "plan")["added"].clone()), (two.clone(), two), "setup: two receivers: {g}");
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(r.json["error"].as_str().unwrap_or("").contains("Couldn't add the details"), "{}", r.json);
    assert!(app.store.full("ada/T/b.jpg").is_file() && app.store.full("ada/T/d.jpg").is_file(), "nothing binned");
    assert_eq!(side_of(&app, "ada/T/a.jpg"), before, "the first details file is back byte for byte");
    assert_eq!(side_of(&app, "ada/T/c.jpg"), None);
}

/// P10 (S3): Undo is per detail and only for this Keep's record. A date he typed afterwards is
/// left and Undo says so; a receiver that had no details file has none after Undo.
#[tokio::test]
async fn p5_undo_takes_back_both_kept_copies_and_only_ours() {
    let app = four_held("lk-fill-undo").await;
    give(&app, "ada/T/b.jpg", OLD);
    let ids = ids_of(&app);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!((date_of(&app, "ada/T/a.jpg").as_deref(), date_of(&app, "ada/T/c.jpg").as_deref()), (Some(OLD), Some(OLD)), "setup: both filled");
    // He types another date on a.jpg after the Keep.
    let typed = "2001-02-03T04:05:06";
    set_side(&app, "ada/T/a.jpg", &[(EXIF, "exif", "DateTimeOriginal", typed)]);
    let u = undo(&app, "ada", &r.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!(ids_of(&app), ids, "the binned copies are back with the same ids");
    assert_eq!(date_of(&app, "ada/T/a.jpg").as_deref(), Some(typed), "a date typed since is left");
    assert!(u.json["say"].as_str().unwrap_or("").contains("left"), "Undo says a detail was left: {}", u.json);
    assert_eq!(side_of(&app, "ada/T/c.jpg"), None, "c.jpg had no details file and has none after Undo");
}

/// P10 (S3), third assert: after a second Keep wrote the same file, Undo of the FIRST Keep
/// leaves the file as it is and says "left".
#[tokio::test]
async fn p5_undo_of_an_older_keep_leaves_the_file_and_says_left() {
    let app = four_held("lk-fill-undo-old").await;
    give(&app, "ada/T/b.jpg", OLD);
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    // Only b.jpg is ticked, so d.jpg stays and takes the date too: the page draws that arrival
    // for these ticks, and the app sends what it drew.
    let mut drawn = shown(&g);
    drawn.push(json!({"to": id(&p, "d.jpg"), "field": "date", "from": id(&p, "b.jpg")}));
    let first = send(&app, "POST", KEEP, Some("ada"), &[], &fill_body(&g, &[&id(&p, "b.jpg")], &drawn)).await;
    assert_eq!(first.status, 200, "{}", first.json);
    assert_eq!(date_of(&app, "ada/T/c.jpg").as_deref(), Some(OLD), "setup: the first Keep filled c.jpg");
    assert_eq!(date_of(&app, "ada/T/d.jpg").as_deref(), Some(OLD), "setup: the first Keep filled d.jpg too");
    // A second Keep moves d.jpg's camera onto the same files. The index row keeps the date the
    // first Keep gave d.jpg (`meta` sets every column): the page must show what the disk holds.
    set_side(&app, "ada/T/d.jpg", &[(TIFF, "tiff", "Make", "Canon")]);
    meta(&app, "ada/T/d.jpg", Some(OLD), None, Some("Canon"));
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let second = keep_fill(&app, "ada", &g, &[&id(&p, "d.jpg")]).await;
    assert_eq!(second.status, 200, "{}", second.json);
    assert_eq!(prop(&app, "ada/T/c.jpg", TIFF, "Make").as_deref(), Some("Canon"), "setup: the second Keep wrote c.jpg");
    let after = (side_of(&app, "ada/T/a.jpg"), side_of(&app, "ada/T/c.jpg"));
    let u = undo(&app, "ada", &first.json).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(app.store.full("ada/T/b.jpg").is_file(), "b.jpg is back");
    assert_eq!((side_of(&app, "ada/T/a.jpg"), side_of(&app, "ada/T/c.jpg")), after, "the files a newer Keep wrote are left as they are");
    assert!(u.json["say"].as_str().unwrap_or("").contains("left"), "{}", u.json);
}

/// E17 (S4): a kept copy that gains a date moves to that month in Photos, and back after Undo.
#[tokio::test]
async fn p5_the_kept_photo_moves_month_and_undo_moves_it_back() {
    let app = four_held("lk-fill-month").await;
    give(&app, "ada/T/b.jpg", OLD);
    let in_may = |m: &[(String, u64)]| m.iter().find(|(k, _)| k.starts_with("2013-05")).map_or(0, |x| x.1);
    let (before, _) = super::months_tests::months(&app, "ada", 0).await;
    assert_eq!(in_may(&before), 1, "setup: only b.jpg is in May 2013: {before:?}");
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let r = keep_fill(&app, "ada", &g, &[&id(&p, "b.jpg"), &id(&p, "d.jpg")]).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(taken_in_index(&app, "ada/T/c.jpg").as_deref(), Some(OLD), "c.jpg is dated May 2013 in Photos");
    let (after, _) = super::months_tests::months(&app, "ada", 0).await;
    assert!(in_may(&after) >= 2, "a.jpg and c.jpg moved to May 2013: {after:?}");
    assert_eq!(undo(&app, "ada", &r.json).await.status, 200);
    assert_eq!(taken_in_index(&app, "ada/T/c.jpg"), None, "c.jpg is back among the undated");
    let (back, _) = super::months_tests::months(&app, "ada", 0).await;
    assert_eq!(in_may(&back), 1, "after Undo only b.jpg is in May 2013: {back:?}");
}

/// Second user (checklist classes 2, 10, 11): Ben as the caller fills his own kept copy from
/// ada's, never writes ada's files, and ada's folder is in neither his details file nor his reply.
/// Ben owns this server and ada's folder is shared with nobody, so it is in his library (card
/// 345 S4, James 19 Dec: a folder shared with him by name is only in his Shared with me).
#[tokio::test]
async fn p5_ben_as_the_caller_sees_his_own_answer_and_never_writes_adas_file() {
    let (a, e) = ("ben/T/a.jpg", "ben/T/e.jpg");
    let adas = format!("ada/{SECRET}/b.jpg");
    let (app, th) = app_with("lk-fill-ben-calls", &["ben", "ada"], &[(a, (80, 60)), (e, (72, 54)), (adas.as_str(), (64, 48))]).await;
    super::hold_index_lag(&app.store.root);
    pairs(&app, &th, &[(a, e, "saved"), (a, &adas, "saved"), (e, &adas, "saved")]);
    give(&app, &adas, OLD);
    let before = (std::fs::read(app.store.full(&adas)).unwrap(), side_of(&app, &adas));
    let (g, p) = fresh(&app, "ben", "a.jpg").await;
    let defaults = [v3(&p, "a.jpg", "default"), v3(&p, "e.jpg", "default"), v3(&p, "b.jpg", "default")];
    assert_eq!(defaults, [json!("keep"), json!("bin"), json!("hard")], "setup: Ben's own answer: {g}");
    // Ben ticks ada's copy too: it is never binned.
    let r = keep_fill(&app, "ben", &g, &[&id(&p, "e.jpg"), &id(&p, "b.jpg")]).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id(&p, "e.jpg")]), "{}", r.json);
    assert_eq!(date_of(&app, a).as_deref(), Some(OLD), "Ben's kept copy takes the date of ada's copy");
    assert_eq!((std::fs::read(app.store.full(&adas)).unwrap(), side_of(&app, &adas)), before, "ada's files are byte-identical");
    let side = String::from_utf8_lossy(&side_of(&app, a).unwrap()).to_string();
    assert!(side.to_lowercase().contains("ada") && !side.contains(SECRET), "only the owner's name is stored: {side}");
    assert!(!r.json.to_string().contains(SECRET), "the Keep reply: {}", r.json);
}
