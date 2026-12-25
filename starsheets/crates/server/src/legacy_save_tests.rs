//! Card 340 S2d: a `.doc`/`.rtf` opened in Docs is never written: its first Save is
//! `POST files/<id>/docx`, a new `.docx` (one ending) beside it when the person may add files
//! there, else in their own folder, or in a folder they picked with the folder icon; a save over
//! the original (`PUT`) is refused. Every case checks the original's bytes are unchanged.

use crate::auth;
use crate::tests::{cookie_of, owned, post, send};
use serde_json::{Value, json};

const RTF: &[u8] = b"{\\rtf1\\ansi Hello from the original}";
const DOCX: &[u8] = b"PK\x03\x04 pretend docx bytes";

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// What one request should do: (who, query after `docx`, status, folder of the new file, name).
struct Case {
    who: &'static str,
    query: String,
    status: u16,
    folder: Option<String>,
    name: Option<&'static str>,
    beside: Option<bool>,
}

#[tokio::test]
async fn a_legacy_file_is_never_written_and_its_first_save_lands_where_the_person_may_add_files() {
    let (app, ip, boss) = owned().await;
    let mut cookies = std::collections::HashMap::new();
    cookies.insert("boss", boss.clone());
    for name in ["ed", "vic", "eve"] {
        let pw = format!("{name}password");
        assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": name, "name": name, "password": pw})).await.status, 200);
        cookies.insert(name, cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": name, "password": pw})).await));
    }
    let me = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username;
    let team = format!("{me}/Team");
    assert!(send(&app, &ip, "POST", &format!("/api/folders?path={}&name=Team", enc(&me)), &boss, &[], vec![]).await.status < 300);
    let up = send(&app, &ip, "POST", &format!("/api/files?name=Letter.rtf&as_is=1&folder={}", enc(&team)), &boss, &[], RTF.to_vec()).await;
    assert_eq!(up.status, 201, "{:?}", up.json);
    let id = up.json["id"].as_str().unwrap().to_string();
    assert_eq!(up.json["name"], "Letter.rtf");
    // ed may edit only the file; vic may only view it; eve has no access at all.
    let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &boss, json!({"people": {"ed": "edit", "vic": "view"}})).await;
    assert_eq!(g.status, 200, "{:?}", g.json);

    let original = || {
        let (app, ip, boss, id) = (app.clone(), ip.clone(), boss.clone(), id.clone());
        async move {
            let got = send(&app, &ip, "GET", &format!("/api/files/{id}"), &boss, &[], vec![]).await;
            assert_eq!(got.status, 200, "the original is still readable");
            got
        }
    };

    let cases = [
        // Beside the original: the owner may add files to its folder.
        Case { who: "boss", query: String::new(), status: 201, folder: Some(team.clone()), name: Some("Letter.docx"), beside: Some(true) },
        // Taken: a free name, still one ending.
        Case { who: "boss", query: String::new(), status: 201, folder: Some(team.clone()), name: Some("Letter (2).docx"), beside: Some(true) },
        // A name typed in the title row before the first save (with an old ending typed too).
        Case { who: "boss", query: "?name=Plan.rtf".into(), status: 201, folder: Some(team.clone()), name: Some("Plan.docx"), beside: Some(true) },
        // A folder picked with the folder icon before the first save.
        Case {
            who: "boss",
            query: format!("?folder={}", enc(&me)),
            status: 201,
            folder: Some(me.clone()),
            name: Some("Letter.docx"),
            beside: Some(false),
        },
        // May edit only the file: their own folder.
        Case { who: "ed", query: String::new(), status: 201, folder: Some("ed".into()), name: Some("Letter.docx"), beside: Some(false) },
        Case { who: "ed", query: "?name=Notes".into(), status: 201, folder: Some("ed".into()), name: Some("Notes.docx"), beside: Some(false) },
        // A picked folder they can't add files to is refused, never swapped for another.
        Case { who: "ed", query: format!("?folder={}", enc(&team)), status: 403, folder: None, name: None, beside: None },
        // A viewer's copy goes to their own folder, as Make a copy does.
        Case { who: "vic", query: String::new(), status: 201, folder: Some("vic".into()), name: Some("Letter.docx"), beside: Some(false) },
        // No access: refused.
        Case { who: "eve", query: String::new(), status: 403, folder: None, name: None, beside: None },
    ];
    for (n, c) in cases.iter().enumerate() {
        let cookie = &cookies[c.who];
        let r = send(&app, &ip, "POST", &format!("/api/files/{id}/docx{}", c.query), cookie, &[], DOCX.to_vec()).await;
        let at = format!("case {n} ({} {})", c.who, c.query);
        if c.status == 403 {
            assert!(r.status == 403 || r.status == 404, "{at}: {} {:?}", r.status, r.json);
        } else {
            assert_eq!(r.status, c.status, "{at}: {:?}", r.json);
        }
        if let Some(folder) = &c.folder {
            assert_eq!(r.json["folder"].as_str(), Some(folder.as_str()), "{at}: {:?}", r.json);
            assert_eq!(r.json["name"].as_str(), c.name, "{at}");
            assert_eq!(r.json["beside"].as_bool(), c.beside, "{at}");
            let new_id = r.json["id"].as_str().unwrap();
            assert_ne!(new_id, id, "{at}: a new file");
            // Positive control: the new file holds the sent bytes (so the original check below
            // would see a write).
            let got = send(&app, &ip, "GET", &format!("/api/files/{new_id}"), cookie, &[], vec![]).await;
            assert_eq!(got.bytes, DOCX, "{at}: the .docx holds what was sent");
            // The upload came from outside, so its copy's outside content waits for a yes too.
            let ext = send(&app, &ip, "GET", &format!("/api/files/{new_id}/external"), cookie, &[], vec![]).await;
            assert_eq!(ext.json["allowed"], false, "{at}: {} {:?}", ext.status, ext.json);
            let act = send(&app, &ip, "GET", &format!("/api/files/{new_id}/activity"), cookie, &[], vec![]).await;
            assert!(act.json.to_string().contains("a .docx copy"), "{at}: its activity says how it was made: {:?}", act.json);
        }
        let o = original().await;
        assert_eq!(o.bytes, RTF, "{at}: the original's bytes are unchanged");
    }
    // The original keeps its name and folder.
    let l = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    let row = l.json["files"].as_array().unwrap().iter().find(|f| f["id"] == id.as_str()).cloned().unwrap_or_default();
    assert_eq!((row["name"].as_str(), row["folder"].as_str()), (Some("Letter.rtf"), Some(team.as_str())), "{row:?}");

    // A save over the original, with its version, with none, by the owner and by an editor:
    // refused, nothing written, no version kept.
    let o = original().await;
    let etag = o.headers.get("etag").and_then(|v| v.to_str().ok()).unwrap_or_default().trim_matches('"').to_string();
    assert!(!etag.is_empty(), "the original has a version");
    for who in ["boss", "ed"] {
        for if_match in [Some(etag.as_str()), None] {
            let extra: Vec<(&str, &str)> = if_match.map(|v| ("if-match", v)).into_iter().collect();
            let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &cookies[who], &extra, DOCX.to_vec()).await;
            assert_eq!(r.status, 422, "{who} PUT with {if_match:?}: {:?}", r.json);
            assert_eq!(original().await.bytes, RTF, "{who} PUT with {if_match:?}: unchanged");
        }
    }
    let h = send(&app, &ip, "GET", &format!("/api/files/{id}/versions"), &boss, &[], vec![]).await;
    assert_eq!(h.json.as_array().map(Vec::len), Some(0), "no version kept by a refused save: {:?}", h.json);

    // Not a legacy file: no `.docx` copy route (the app saves those in place).
    let up = send(&app, &ip, "POST", &format!("/api/files?name=Real.docx&as_is=1&folder={}", enc(&team)), &boss, &[], DOCX.to_vec()).await;
    let docx_id = up.json["id"].as_str().unwrap().to_string();
    let r = send(&app, &ip, "POST", &format!("/api/files/{docx_id}/docx"), &boss, &[], b"other".to_vec()).await;
    assert!(r.status >= 400, "a .docx gets no copy route: {} {:?}", r.status, r.json);
    let l = send(&app, &ip, "GET", "/api/files", &boss, &[], vec![]).await;
    let names: Vec<&str> = l.json["files"].as_array().unwrap().iter().filter_map(|f| f["name"].as_str()).collect();
    assert!(names.iter().all(|n| !n.contains(".rtf.") && !n.ends_with(".xlsx")), "never a double ending: {names:?}");

    // Positive control for the refusal: the Drive's deliberate "upload a new version" (If-Match: *)
    // still replaces it (the refusal above is about app saves, not about the route).
    let r = send(&app, &ip, "PUT", &format!("/api/files/{id}"), &boss, &[("if-match", "*")], b"{\\rtf1 new}".to_vec()).await;
    assert_eq!(r.status, 200, "{:?}", r.json);
    assert_eq!(original().await.bytes, b"{\\rtf1 new}", "the deliberate replace landed");
}

/// Sign-in off: one space; the copy goes beside the original.
#[tokio::test]
async fn with_sign_in_off_the_first_save_goes_beside_the_original() {
    let app = crate::tests::app(false);
    let ip = "10.9.8.7";
    let up = send(&app, ip, "POST", "/api/files?name=Memo.doc&as_is=1", "", &[], RTF.to_vec()).await;
    assert!(up.status < 300, "{} {:?}", up.status, up.json);
    let id = up.json["id"].as_str().unwrap().to_string();
    let r = send(&app, ip, "POST", &format!("/api/files/{id}/docx?name=Memo.doc"), "", &[], DOCX.to_vec()).await;
    assert_eq!(r.status, 201, "{:?}", r.json);
    assert_eq!(r.json["folder"], Value::from(""));
    assert_eq!(r.json["beside"], Value::from(true));
    assert_eq!(r.json["name"], Value::from("Memo.docx"));
    let o = send(&app, ip, "GET", &format!("/api/files/{id}"), "", &[], vec![]).await;
    assert_eq!(o.bytes, RTF, "unchanged");
    let r = send(&app, ip, "PUT", &format!("/api/files/{id}"), "", &[("if-match", "x")], DOCX.to_vec()).await;
    assert_eq!(r.status, 422, "{:?}", r.json);
}

/// Only routes that were there before card 340 S2d, so it fails on the old server by what
/// happened to the file: an app save (it names the version it opened) wrote `.docx` bytes over it.
#[tokio::test]
async fn an_app_save_over_a_doc_or_rtf_changes_nothing() {
    let app = crate::tests::app(false);
    let ip = "10.9.8.7";
    for (name, legacy) in [("Memo.doc", true), ("Letter.rtf", true), ("Shout.RTF", true), ("Real.docx", false)] {
        let up = send(&app, ip, "POST", &format!("/api/files?name={name}&as_is=1"), "", &[], RTF.to_vec()).await;
        assert_eq!(up.json["name"], name, "{} {:?}", up.status, up.json);
        let url = format!("/api/files/{}", up.json["id"].as_str().unwrap());
        let version = up.json["version"].as_str().unwrap().to_string();
        let r = send(&app, ip, "PUT", &url, "", &[("if-match", version.as_str())], DOCX.to_vec()).await;
        let now = send(&app, ip, "GET", &url, "", &[], vec![]).await;
        // `.docx` is the positive control: the same save does land there.
        assert_eq!(now.bytes, if legacy { RTF } else { DOCX }, "{name}: its bytes after an app save");
        assert_eq!(r.status, if legacy { 422 } else { 200 }, "{name}: {:?}", r.json);
        // Refused for being an app save, whatever it holds: only `*` may bring a newer .doc/.rtf.
        if legacy {
            let r = send(&app, ip, "PUT", &url, "", &[("if-match", version.as_str())], b"{\\rtf1 other}".to_vec()).await;
            assert_eq!(r.status, 422, "{name}: {:?}", r.json);
            assert_eq!(send(&app, ip, "GET", &url, "", &[], vec![]).await.bytes, RTF, "{name}: unchanged");
        }
    }
}

/// The one exception, both sides: the Drive's "Upload new version" (`If-Match: *`) replaces a
/// `.doc`/`.rtf`, but never with a `.docx`, which is what every Docs save sends.
#[tokio::test]
async fn a_docs_save_cannot_use_the_upload_a_new_version_exception() {
    let app = crate::tests::app(false);
    let ip = "10.9.8.7";
    let doc: &[u8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 a newer Word 97 file";
    for (name, newer) in [("Memo.doc", doc), ("Letter.rtf", b"{\\rtf1 a newer letter}".as_slice())] {
        let up = send(&app, ip, "POST", &format!("/api/files?name={name}&as_is=1"), "", &[], RTF.to_vec()).await;
        let url = format!("/api/files/{}", up.json["id"].as_str().unwrap());
        let r = send(&app, ip, "PUT", &url, "", &[("if-match", "*")], DOCX.to_vec()).await;
        assert_eq!(send(&app, ip, "GET", &url, "", &[], vec![]).await.bytes, RTF, "{name}: a .docx never goes into it");
        assert_eq!(r.status, 422, "{name}: {:?}", r.json);
        let r = send(&app, ip, "PUT", &url, "", &[("if-match", "*")], newer.to_vec()).await;
        assert_eq!(r.status, 200, "{name}: {:?}", r.json);
        assert_eq!(send(&app, ip, "GET", &url, "", &[], vec![]).await.bytes, newer, "{name}: the new version landed");
    }
}

/// Card 540: a Word file never takes OpenDocument content, whoever sends it; an .odt does.
#[tokio::test]
async fn opendocument_content_never_goes_into_a_word_file() {
    let app = crate::tests::app(false);
    let ip = "10.9.8.7";
    let mut odt = b"PK\x03\x04".to_vec();
    odt.resize(26, 0);
    odt.extend_from_slice(b"\x08\0\0\0mimetypeapplication/vnd.oasis.opendocument.text");
    for (name, taken) in [("A.docx", false), ("B.DOCM", false), ("C.dotx", false), ("D.dotm", false), ("E.odt", true)] {
        let up = send(&app, ip, "POST", &format!("/api/files?name={name}&as_is=1"), "", &[], DOCX.to_vec()).await;
        let url = format!("/api/files/{}", up.json["id"].as_str().unwrap());
        let versions = send(&app, ip, "GET", &format!("{url}/versions"), "", &[], vec![]).await.json;
        for mode in ["version", "*"] {
            let now = send(&app, ip, "GET", &url, "", &[], vec![]).await;
            let seen = if mode == "*" { "*".to_string() } else { now.headers["etag"].to_str().unwrap().trim_matches('"').to_string() };
            let r = send(&app, ip, "PUT", &url, "", &[("if-match", seen.as_str())], odt.clone()).await;
            let after = send(&app, ip, "GET", &url, "", &[], vec![]).await.bytes;
            assert_eq!(r.status, if taken { 200 } else { 422 }, "{name} {mode}: {:?}", r.json);
            assert!(after == if taken { odt.clone() } else { DOCX.to_vec() }, "{name} {mode}: its bytes");
        }
        if !taken {
            assert_eq!(send(&app, ip, "GET", &format!("{url}/versions"), "", &[], vec![]).await.json, versions, "{name}: no version kept");
        }
    }
}
