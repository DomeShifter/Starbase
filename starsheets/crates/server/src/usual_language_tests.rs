//! Card 499: a document made here names the language of the person who made it: the account's
//! `spell` setting, British English when none was chosen or it can't be read just now.

use serde_json::json;

use crate::tests::{cookie_of, owned, post, send};
use crate::{Shared, auth};

/// The proofing language and the body font a new document starts in, from inside the `.docx`.
fn starts_in(docx: &[u8]) -> (Option<String>, Option<String>) {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut s = String::new();
    if let Ok(mut f) = z.by_name("word/styles.xml") {
        f.read_to_string(&mut s).unwrap();
    }
    let defaults = s.split_once("<w:docDefaults>").and_then(|(_, r)| r.split_once("</w:docDefaults>")).map_or("", |d| d.0);
    let after = |mark: &str| defaults.split_once(mark).and_then(|(_, r)| r.split_once('"')).map(|v| v.0.to_string());
    (after("<w:lang w:val=\""), after("w:ascii=\""))
}

fn starts(lang: &str) -> (Option<String>, Option<String>) {
    (Some(lang.into()), Some("Roboto".into()))
}

async fn made(app: &Shared, ip: &str, who: &str, uri: &str) -> Vec<u8> {
    let g = send(app, ip, "POST", uri, who, &[], vec![]).await;
    assert_eq!(g.status, 201, "{uri}: {}", g.json);
    let got = send(app, ip, "GET", &format!("/api/files/{}", g.json["id"].as_str().unwrap()), who, &[], vec![]).await;
    assert_eq!(got.status, 200, "{uri}");
    got.bytes
}

/// Every way that makes a document here.
const WAYS: [&str; 9] = [
    "/api/new?kind=doc&name=Plan",
    "/api/new?kind=doc&name=Plan&template=letter",
    "/api/new?kind=doc&name=Plan&template=cv",
    "/api/new?kind=doc&name=Plan&template=meeting-notes",
    "/api/new?kind=doc&name=Plan&template=report",
    "/api/templates/letter?",
    "/api/templates/cv?",
    "/api/templates/meeting-notes?",
    "/api/templates/report?",
];

async fn all_start_in(app: &Shared, ip: &str, who: &str, lang: &str, when: &str) {
    for (i, way) in WAYS.iter().enumerate() {
        let token = format!("{}{i}", when.replace(' ', ""));
        assert_eq!(starts_in(&made(app, ip, who, &format!("{way}&token={token}")).await), starts(lang), "{when}: {way}");
    }
}

#[tokio::test]
async fn a_new_document_starts_in_the_usual_language_of_who_makes_it() {
    let (app, ip, boss) = owned().await;
    assert_eq!(post(&app, &ip, "/api/users", &boss, json!({"username": "ann", "name": "ann", "password": "annpassword"})).await.status, 200);
    let ann = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "ann", "password": "annpassword"})).await);
    all_start_in(&app, &ip, &boss, "en-GB", "nothing chosen").await;
    for (lang, when) in [("en-US", "American"), ("en-GB", "British")] {
        let r = post(&app, &ip, "/api/me/settings", &boss, json!({"changes": {"spell": {"v": {"on": true, "lang": lang, "grammar": true}}}})).await;
        assert_eq!(r.status, 200, "{}", r.json);
        all_start_in(&app, &ip, &boss, lang, when).await;
        all_start_in(&app, &ip, &ann, "en-GB", &format!("ann, boss {when}")).await;
    }
    // A choice that says nothing about the language is no language: British.
    let r = post(&app, &ip, "/api/me/settings", &boss, json!({"changes": {"spell": {"v": {"on": false}}}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    all_start_in(&app, &ip, &boss, "en-GB", "no language in it").await;
}

/// Settings that can't be read never stop a new document: it is British, as when none was chosen.
#[tokio::test]
async fn unreadable_settings_make_a_british_document() {
    let (app, ip, boss) = owned().await;
    let r = post(&app, &ip, "/api/me/settings", &boss, json!({"changes": {"spell": {"v": {"on": true, "lang": "en-US", "grammar": true}}}})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let name = auth::users(&app.store).into_iter().find(|u| u.owner).unwrap().username;
    crate::spaces::update_prefs(&app.store, &name, |p| {
        p.insert("settings".into(), json!("damaged"));
    })
    .unwrap();
    assert_eq!(send(&app, &ip, "GET", "/api/me/settings", &boss, &[], vec![]).await.status / 100, 5, "the settings are really unreadable");
    all_start_in(&app, &ip, &boss, "en-GB", "unreadable").await;
}

/// Width, height and the four margins in twentieths of a point, from inside the `.docx`.
fn paper(docx: &[u8]) -> [u32; 6] {
    use std::io::Read;
    let mut s = String::new();
    zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap().by_name("word/document.xml").unwrap().read_to_string(&mut s).unwrap();
    let of = |tag: &str, name: &str| {
        let t = s.split_once(tag).unwrap().1.split_once("/>").unwrap().0;
        t.split_once(&format!("{name}=\"")).unwrap().1.split_once('"').unwrap().0.parse().unwrap()
    };
    let (size, margins) = ("<w:pgSz", "<w:pgMar");
    [of(size, "w:w"), of(size, "w:h"), of(margins, "w:top"), of(margins, "w:right"), of(margins, "w:bottom"), of(margins, "w:left")]
}

/// Card 631: an empty document (and card 629: a report) made in Drive has the paper of the account's English, as one made in Docs.
#[tokio::test]
async fn a_new_empty_document_has_the_paper_of_the_accounts_english() {
    let (app, ip, boss) = owned().await;
    let (a4, letter) = ([11906, 16838, 1134, 1134, 1134, 1134], [12240, 15840, 1440, 1440, 1440, 1440]);
    let new = |n: &str| format!("/api/new?kind=doc&name=Plan&token=paper{n}");
    assert_eq!(paper(&made(&app, &ip, &boss, &new("0")).await), a4, "nothing chosen");
    for (lang, want) in [("en-US", letter), ("en-GB", a4)] {
        let r = post(&app, &ip, "/api/me/settings", &boss, json!({"changes": {"spell": {"v": {"on": true, "lang": lang, "grammar": true}}}})).await;
        assert_eq!(r.status, 200, "{}", r.json);
        assert_eq!(paper(&made(&app, &ip, &boss, &new(lang)).await), want, "{lang}");
        assert_eq!(paper(&made(&app, &ip, &boss, &new(&format!("report{lang}&template=report"))).await), want, "report {lang}");
    }
}
