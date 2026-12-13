//! Card 319 S9 (rule 15): Exact copies on the shared v3 parts, through the real HTTP routes. An
//! Exact group is one version with rule 4's defaults (a starred copy is binned and the star
//! moves); Keep and Keep many take `bin` + `chosen`; rule 7 per group; the byte proof still
//! decides what may go; Undo and Bin -> Restore give the same files back; two people never share
//! an answer.

use super::http::{get, send};
use super::lookalike_keep_moves_tests::{EXIF, binned, ids_of, prop, set_side};
use super::lookalike_v3_tests::{app_with_bytes, meta};
use super::*;
use crate::Shared;
use serde_json::{Value, json};

const KEEP: &str = "/api/photos/duplicates/keep";

/// The Exact copies group holding file `id`, as `user` sees it (first list page).
async fn exact(app: &Shared, user: &str, id: &str) -> Value {
    let g = get(app, "/api/photos/duplicates", Some(user), &[]).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let has = |g: &&Value| g["photos"].as_array().into_iter().flatten().any(|p| p["id"] == id);
    g.json["groups"].as_array().into_iter().flatten().find(has).cloned().unwrap_or_else(|| panic!("no group with {id}: {}", g.json))
}

/// The `v3` part of the photo `id` in group `g`.
fn v3(g: &Value, id: &str) -> Value {
    g["photos"].as_array().into_iter().flatten().find(|p| p["id"] == id).map(|p| p["v3"].clone()).unwrap_or(Value::Null)
}

fn body(g: &Value, bin: &[&str], chosen: &[&str]) -> Value {
    json!({"exact": {"key": g["key"], "stamp": g["stamp"]}, "bin": bin, "chosen": chosen})
}

fn starred(app: &Shared, who: &str) -> Vec<String> {
    let p = crate::spaces::prefs_for_display(&app.store, who);
    p["starred"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

fn there(app: &Shared, path: &str) -> bool {
    app.store.full(path).is_file()
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// One version, rule 4 defaults (a starred copy and a copy with a date the best lacks are both
/// binned by default), the star and the date move to the kept copy, Undo puts everything back
/// with the same ids, and Bin -> Restore does too (RS).
#[tokio::test]
async fn s9_exact_group_is_one_version_and_its_moves_undo() {
    let pic = jpeg(&halves(60, 40));
    let files: Vec<(&str, Vec<u8>)> = ["ada/A/p.jpg", "ada/B/p.jpg", "ada/C/p.jpg"].iter().map(|p| (*p, pic.clone())).collect();
    let (app, _) = app_with_bytes("s9-exact-one", &["ada"], &files, None).await;
    let ids = ids_of(&app);
    let id = |d: &str| ids[&format!("ada/{d}/p.jpg")].clone();
    // A: place and camera (the best); C: a date A lacks; B: nothing, starred by ada.
    meta(&app, "ada/A/p.jpg", None, Some((51.5, -0.1)), Some("Canon"));
    set_side(&app, "ada/C/p.jpg", &[(EXIF, "exif", "DateTimeOriginal", "2024-05-01T10:00:00")]);
    meta(&app, "ada/C/p.jpg", Some("2024-05-01T10:00:00"), None, None);
    let star = send(&app, "POST", &format!("/api/files/{}/star", id("B")), Some("ada"), &[], r#"{"on":true}"#).await;
    assert_eq!(star.status, 200, "{}", star.json);
    let g = exact(&app, "ada", &id("A")).await;
    for d in ["A", "B", "C"] {
        assert_eq!(v3(&g, &id(d))["version"], json!(0), "one version: {g}");
        assert_eq!(v3(&g, &id(d))["version_best"], json!(id("A")), "{g}");
    }
    let def = |d: &str| (v3(&g, &id(d))["default"].clone(), v3(&g, &id(d))["default_reason"].clone());
    assert_eq!(def("A"), (json!("keep"), json!("best")), "{g}");
    assert_eq!(def("B"), (json!("bin"), json!("lesser")), "a star never keeps a copy (Protect lifted): {g}");
    assert_eq!(def("C"), (json!("bin"), json!("moves:date")), "rule 4 (11 Dec): {g}");
    assert_eq!(v3(&g, &id("C"))["moves_to"], json!(id("A")), "{g}");
    assert!(g["stamp"].is_string(), "{g}");

    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("B"), &id("C")], &[]).to_string()).await;
    assert_eq!((r.status, binned(&r.json)), (200, sorted(vec![id("B"), id("C")])), "{}", r.json);
    assert!(there(&app, "ada/A/p.jpg") && !there(&app, "ada/B/p.jpg") && !there(&app, "ada/C/p.jpg"));
    assert!(starred(&app, "ada").contains(&format!("f:{}", id("A"))), "the star moved: {}", r.json);
    assert_eq!(prop(&app, "ada/A/p.jpg", EXIF, "DateTimeOriginal").as_deref(), Some("2024-05-01T10:00:00"), "the date moved");

    // Undo (RS): the same files and ids; only what this Keep added is taken out.
    let u = send(
        &app,
        "POST",
        "/api/photos/duplicates/undo",
        Some("ada"),
        &[],
        &json!({"keep_id": r.json["keep_id"], "binned": r.json["binned"]}).to_string(),
    )
    .await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert_eq!(ids_of(&app), ids, "Undo gives the same files and ids");
    assert!(!starred(&app, "ada").contains(&format!("f:{}", id("A"))), "our star taken out");
    assert!(starred(&app, "ada").contains(&format!("f:{}", id("B"))), "B still starred");
    assert_eq!(prop(&app, "ada/A/p.jpg", EXIF, "DateTimeOriginal"), None, "our date taken out");

    // Bin -> Restore (RS).
    let g = exact(&app, "ada", &id("A")).await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&id("B")], &[]).to_string()).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![id("B")]), "{}", r.json);
    let b = &r.json["binned"][0];
    let enc = |s: &str| -> String {
        s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
    };
    let uri = format!("/api/bin/restore?space=ada&name={}&expect={}&exact=1", enc(b["bin"].as_str().unwrap()), enc(b["original"].as_str().unwrap()));
    assert_eq!(send(&app, "POST", &uri, Some("ada"), &[], "{}").await.status, 200);
    assert_eq!(ids_of(&app), ids, "Restore gives the same ids");
    assert!(starred(&app, "ada").contains(&format!("f:{}", id("B"))), "B comes back starred");
}

/// Keep many: a group whose request would bin every copy gets 409 (rule 7, per group) and keeps
/// all its files, while the other group is done; Undo many by `keep_id` puts that one back.
#[tokio::test]
async fn s9_keep_many_refuses_only_the_group_binning_every_copy() {
    let (p, q) = (jpeg(&halves(60, 40)), jpeg(&halves(40, 60)));
    let files: Vec<(&str, Vec<u8>)> = vec![("ada/X/p.jpg", p.clone()), ("ada/Y/p.jpg", p), ("ada/X/q.jpg", q.clone()), ("ada/Y/q.jpg", q)];
    let (app, _) = app_with_bytes("s9-exact-many", &["ada"], &files, None).await;
    let ids = ids_of(&app);
    let id = |p: &str| ids[p].clone();
    let (gp, gq) = (exact(&app, "ada", &id("ada/X/p.jpg")).await, exact(&app, "ada", &id("ada/X/q.jpg")).await);
    let best = |g: &Value| g["photos"][0]["id"].as_str().unwrap().to_string();
    let other = |g: &Value| g["photos"][1]["id"].as_str().unwrap().to_string();
    let (bp, op, oq) = (best(&gp), other(&gp), other(&gq));
    let groups = json!({"groups": [body(&gp, &[&bp, &op], &[&bp]), body(&gq, &[&oq], &[])]});
    let r = send(&app, "POST", "/api/photos/duplicates/keepmany", Some("ada"), &[], &groups.to_string()).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let refused = r.json["refused"].as_array().cloned().unwrap_or_default();
    assert_eq!(refused.len(), 1, "{}", r.json);
    assert_eq!((refused[0]["key"].clone(), refused[0]["status"].clone()), (gp["key"].clone(), json!(409)), "{}", r.json);
    assert!(refused[0]["error"].as_str().unwrap_or("").contains("at least one copy"), "rule 7 refused it: {}", r.json);
    assert!(there(&app, "ada/X/p.jpg") && there(&app, "ada/Y/p.jpg"), "nothing of the refused group was binned");
    let done = r.json["done"].as_array().cloned().unwrap_or_default();
    assert_eq!(done.len(), 1, "{}", r.json);
    assert_eq!(binned(&done[0]["reply"]), vec![oq.clone()], "{}", r.json);
    assert_eq!(ids_of(&app).len(), 3, "the other group was done");
    let undo = json!({"groups": [{"keep_id": done[0]["reply"]["keep_id"], "binned": done[0]["reply"]["binned"]}]});
    let u = send(&app, "POST", "/api/photos/duplicates/undomany", Some("ada"), &[], &undo.to_string()).await;
    assert_eq!(u.status, 200, "{}", u.json);
    assert!(u.json["refused"].as_array().is_some_and(Vec::is_empty), "{}", u.json);
    assert_eq!(ids_of(&app), ids, "Undo many: the same files and ids");
}

/// The byte proof is still the guard: a copy whose index row no longer has the kept copy's
/// content hash is never binned, whatever the answer said.
#[tokio::test]
async fn s9_exact_keep_still_needs_the_byte_proof() {
    let pic = jpeg(&halves(60, 40));
    let files: Vec<(&str, Vec<u8>)> = vec![("ada/X/p.jpg", pic.clone()), ("ada/Y/p.jpg", pic.clone()), ("ada/Z/p.jpg", pic)];
    let (app, _) = app_with_bytes("s9-exact-proof", &["ada"], &files, None).await;
    let ids = ids_of(&app);
    let g = exact(&app, "ada", &ids["ada/X/p.jpg"]).await;
    let (o1, o2) = (g["photos"][1]["id"].as_str().unwrap().to_string(), g["photos"][2]["id"].as_str().unwrap().to_string());
    let path_of = |id: &str| ids.iter().find(|(_, v)| v.as_str() == id).map(|(p, _)| p.clone()).unwrap();
    // The index now says o2 has other bytes (as if it changed and was read again).
    service(&app.store).unwrap().with_db(|ix| {
        let n = ix.conn().execute("UPDATE photos SET hash = ?2 WHERE path = ?1", rusqlite::params![path_of(&o2), "0".repeat(64)]).unwrap();
        assert_eq!(n, 1);
    });
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&o1, &o2], &[]).to_string()).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![o1.clone()]), "{}", r.json);
    assert!(there(&app, &path_of(&o2)), "a copy without the byte proof stays");
    let why: Vec<&str> =
        r.json["skipped"].as_array().into_iter().flatten().filter(|s| s["id"] == json!(o2)).filter_map(|s| s["why"].as_str()).collect();
    assert_eq!(why, vec!["not the same file as the kept copy"], "{}", r.json);
}

/// U2: ada (the server owner) and ben each have the same picture twice. Each person's answer is
/// their own: ben's Keep is not made stale by ada loading hers, ada's answer never bins ben's
/// copy, and ben can't use ada's stamp.
#[tokio::test]
async fn s9_two_people_keep_only_their_own_copies() {
    let pic = jpeg(&halves(60, 40));
    let files: Vec<(&str, Vec<u8>)> = ["ada/A/p.jpg", "ada/B/p.jpg", "ben/A/p.jpg", "ben/B/p.jpg"].iter().map(|p| (*p, pic.clone())).collect();
    let (app, _) = app_with_bytes("s9-exact-u2", &["ada", "ben"], &files, None).await;
    let ids = ids_of(&app);
    let id = |p: &str| ids[p].clone();
    let gb = exact(&app, "ben", &id("ben/A/p.jpg")).await;
    let ga = exact(&app, "ada", &id("ada/A/p.jpg")).await;
    assert!(!gb.to_string().contains(&id("ada/A/p.jpg")), "ben never sees ada's copies: {gb}");
    // Ben with ada's answer: refused, nothing binned.
    let r = send(&app, "POST", KEEP, Some("ben"), &[], &body(&ga, &[&id("ada/B/p.jpg")], &[]).to_string()).await;
    assert_eq!(r.status, 409, "{}", r.json);
    assert!(there(&app, "ada/B/p.jpg"));
    // Ben's own answer still holds after ada loaded hers (same group key).
    let ben_other = gb["photos"][1]["id"].as_str().unwrap().to_string();
    let r = send(&app, "POST", KEEP, Some("ben"), &[], &body(&gb, &[&ben_other], &[]).to_string()).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![ben_other.clone()]), "{}", r.json);
    assert!(there(&app, "ada/A/p.jpg") && there(&app, "ada/B/p.jpg"), "ada's copies untouched");
    // Ada bins her lesser copy and names every copy of ben's she is shown too: his stay (rule 6).
    let g = exact(&app, "ada", &id("ada/A/p.jpg")).await;
    let adas = [id("ada/A/p.jpg"), id("ada/B/p.jpg")];
    let ada_other = adas.iter().find(|i| g["photos"][0]["id"] != json!(i)).unwrap().clone();
    let bens: Vec<String> = g["photos"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["id"].as_str())
        .filter(|i| !adas.iter().any(|a| a == i))
        .map(str::to_string)
        .collect();
    let mut bin = vec![ada_other.as_str()];
    bin.extend(bens.iter().map(String::as_str));
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &bin, &[]).to_string()).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![ada_other.clone()]), "{}", r.json);
    assert!(there(&app, "ben/A/p.jpg") || there(&app, "ben/B/p.jpg"), "ben's copy is never binned by ada");
    assert_eq!(ids_of(&app).len(), 2, "only ada's lesser copy and ben's own choice went");
}

/// The picture with an XMP packet in its own header (rating 4, Ann tagged), as a phone or an editor writes it.
fn jpeg_with_xmp() -> Vec<u8> {
    let xml = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
      <rdf:Description xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:Iptc4xmpExt="http://iptc.org/std/Iptc4xmpExt/2008-02-29/" xmp:Rating="4">
        <Iptc4xmpExt:PersonInImage><rdf:Bag><rdf:li>Ann</rdf:li></rdf:Bag></Iptc4xmpExt:PersonInImage>
      </rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let (prefix, base) = (b"http://ns.adobe.com/xap/1.0/\0".as_slice(), jpeg(&halves(60, 40)));
    let mut out = base[..2].to_vec();
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&((2 + prefix.len() + xml.len()) as u16).to_be_bytes());
    out.extend_from_slice(prefix);
    out.extend_from_slice(xml.as_bytes());
    out.extend_from_slice(&base[2..]);
    out
}

/// S9 reviewer S1 (#988): Exact copies have no marks row (the marks reader keeps rows only for
/// pictures in a look-alike pair), so Keep reads the marks from the file itself. The kept copy's
/// file says rating 4, so the binned copy's sidecar rating 5 does NOT move onto it (a rating moves
/// only when the kept copy has none). A reader that ignored the file would call the kept copy
/// "unrated" and write the 5 into its sidecar.
#[tokio::test]
async fn s10_marks_are_read_from_a_file_with_no_marks_row() {
    let pic = jpeg_with_xmp();
    let files: Vec<(&str, Vec<u8>)> = ["ada/A/p.jpg", "ada/B/p.jpg"].iter().map(|p| (*p, pic.clone())).collect();
    let (app, _) = app_with_bytes("s10-exact-marks", &["ada"], &files, None).await;
    let rows =
        service(&app.store).unwrap().with_db(|ix| ix.conn().query_row("SELECT COUNT(*) FROM lookalike_shot", [], |r| r.get::<_, i64>(0)).unwrap());
    assert_eq!(rows, 0, "no marks row exists for these copies");
    let ids = ids_of(&app);
    let path_of = |id: &str| ids.iter().find(|(_, v)| v.as_str() == id).map(|(p, _)| p.clone()).unwrap();
    let g = exact(&app, "ada", &ids["ada/A/p.jpg"]).await;
    let (best, other) = (g["photos"][0]["id"].as_str().unwrap().to_string(), g["photos"][1]["id"].as_str().unwrap().to_string());
    // The binned copy's sidecar says 5 stars (sidecar first), its picture says 4.
    set_side(&app, &path_of(&other), &[(super::lookalike_keep_moves_tests::XMP, "xmp", "Rating", "5")]);
    let g = exact(&app, "ada", &best).await;
    let r = send(&app, "POST", KEEP, Some("ada"), &[], &body(&g, &[&other], &[]).to_string()).await;
    assert_eq!((r.status, binned(&r.json)), (200, vec![other.clone()]), "marks read from the file, not refused: {}", r.json);
    assert_eq!(
        prop(&app, &path_of(&best), super::lookalike_keep_moves_tests::XMP, "Rating"),
        None,
        "the kept copy's own rating (4, read from its file) stands: nothing moved onto it"
    );
}
