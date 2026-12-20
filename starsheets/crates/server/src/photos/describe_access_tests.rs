//! Card 398: descriptive search ("red car at night") answers only about pictures the person
//! asking can see: the same pictures their All photos list shows (the list the page takes its
//! `v`s from, `Visible`'s library rule, card 345). Anything else is treated exactly like a
//! picture that does not exist, and is never handed to the scoring. Only full `v`s (16 hex
//! characters, as the lists give them) are matched.
//!
//! The test build has no text model: a stand-in (`DescribeState::use_model`) gives every phrase
//! the same fingerprint the pictures have, so every picture that is looked at scores 1.0 and the
//! route's 200 answer is reached. `DescribeState::scored` records what was handed to the scoring.
//!
//! Mutants (chain): the access check removed, the check moved after the scoring, a prefix matched
//! again: each fails `descriptive_search_answers_only_about_pictures_the_asker_can_see`.

use super::http::{Got, send};
use super::*;
use crate::photos::testkit::settle;
use crate::photos::{describe, faces, tags};
use crate::{Shared, auth, sharing};
use std::collections::{HashMap, HashSet};

struct Same(Vec<f32>);

impl describe::TextModel for Same {
    fn fingerprint(&mut self, _text: &str) -> Result<Vec<f32>, String> {
        Ok(self.0.clone())
    }
}

fn emb() -> Vec<f32> {
    (0..tags::FINGERPRINT_LEN).map(|i| (i % 7) as f32 + 1.0).collect()
}

const Q: &str = "a dog on a beach";

async fn ask(app: &Shared, who: &str, vs: &[&str]) -> Got {
    send(app, "POST", "/api/photos/tags/describe", Some(who), &[], &json!({"q": Q, "v": vs}).to_string()).await
}

/// The `v`s found, after checking the answer's shape.
fn found(r: &Got) -> Vec<String> {
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["q"], Q, "{}", r.json);
    r.json["found"].as_array().unwrap_or_else(|| panic!("no found list: {}", r.json)).iter().map(|f| f["v"].as_str().unwrap().to_string()).collect()
}

fn scored(ph: &Photos) -> Vec<String> {
    std::mem::take(&mut *ph.ml.describe.scored.lock().unwrap())
}

#[tokio::test]
async fn descriptive_search_answers_only_about_pictures_the_asker_can_see() {
    let s = Store { root: tmp("s398-describe"), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada398", "Ada"), ("bob398", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    let pics = [
        ("own", "ada398/Pics/own.jpg", (60, 40)),
        ("locked", "ada398/Pics/lock.jpg", (44, 40)),
        ("binned", "ada398/Pics/bin.jpg", (48, 40)),
        ("shared", "bob398/Shared/s.jpg", (40, 60)),
        ("gone", "bob398/Gone/g.jpg", (40, 44)),
        ("private", "bob398/Mine/p.jpg", (40, 48)),
    ];
    for (_, p, (w, h)) in pics {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(w, h))).unwrap();
    }
    let ids = s.synced_index().unwrap();
    let id = |p: &str| ids.iter().find(|(_, q)| q.as_str() == p).unwrap_or_else(|| panic!("no id for {p}")).0.clone();
    let folders = s.synced_folders().unwrap();
    let share = |f: &str, role: &str| {
        let fid = folders.iter().find(|(_, x)| x.as_str() == f).unwrap().0.clone();
        sharing::update(&s, sharing::Item::Folder(&fid), f, &json!({"people": {"ada398": role}}), sharing::Role::Owner).unwrap();
    };
    share("bob398/Shared", "view");
    share("bob398/Gone", "view");
    share("bob398/Gone", "remove");
    let (lock_id, bin_id) = (id("ada398/Pics/lock.jpg"), id("ada398/Pics/bin.jpg"));
    let app: Shared = Arc::new(crate::App::for_test(s).build());
    let ph = service(&app.store).unwrap();
    for (f, u) in [("ada398/Pics", "ada398"), ("bob398/Shared", "bob398"), ("bob398/Gone", "bob398"), ("bob398/Mine", "bob398")] {
        ph.enable(f, u).unwrap();
    }
    settle(&ph);
    let t = Instant::now();
    while ph.with_db(faces::thumb_paths).unwrap_or_default().len() < pics.len() {
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Every picture has its fingerprint stored (as the AI tags worker keeps them).
    let thumbs = ph.with_db(faces::thumb_paths).unwrap();
    let model = ph.tags_model();
    let mut v: HashMap<&str, String> = HashMap::new();
    for (name, p, _) in pics {
        let (thumb, _) = thumbs.iter().find(|(_, q)| q.as_str() == p).unwrap_or_else(|| panic!("no thumbnail for {p}"));
        ph.with_db(|ix| tags::keep(ix, thumb, model, &emb(), &[("dog".to_string(), 0.3)])).unwrap();
        v.insert(name, super::routes::tag(thumb).to_string());
    }
    let distinct: HashSet<&String> = v.values().collect();
    assert_eq!(distinct.len(), pics.len(), "each picture has its own v: {v:?}");
    ph.with_db(|ix| tags::set_on(ix, true)).unwrap();
    ph.with_db(|ix| describe::set_on(ix, true)).unwrap();
    ph.ml.describe.use_model(Box::new(Same(emb())));

    // Positive controls: each picture is found by the person whose library holds it, so a
    // "not found" below is the rule, not a blind search.
    for (who, name) in
        [("ada398", "own"), ("ada398", "locked"), ("ada398", "binned"), ("bob398", "shared"), ("bob398", "gone"), ("bob398", "private")]
    {
        let r = ask(&app, who, &[v[name].as_str()]).await;
        assert_eq!(found(&r), [v[name].clone()], "{who} finds {name}");
        assert_eq!(r.json["found"][0]["score"].as_f64().map(|s| (s * 100.0).round()), Some(100.0), "{}", r.json);
        assert_eq!(scored(&ph), [v[name].clone()], "{who}: only {name} was scored");
    }

    // Ada locks one picture and bins another (through the app's own routes).
    let l = send(&app, "POST", "/api/photos/locked/add", Some("ada398"), &[], &json!({"files": [lock_id]}).to_string()).await;
    assert_eq!((l.status, &l.json["changed"]), (200, &json!(1)), "{}", l.json);
    assert_eq!(send(&app, "DELETE", &format!("/api/files/{bin_id}"), Some("ada398"), &[], "").await.status, 200);
    settle(&ph);

    // The table: asker x picture -> found or not. Not found is the same answer as an unknown id,
    // and the scoring never sees the picture.
    let unknown = "0123456789abcdef";
    assert!(!v.values().any(|x| x == unknown));
    let nobody = ask(&app, "ada398", &[unknown]).await;
    assert_eq!(found(&nobody), Vec::<String>::new());
    assert_eq!(scored(&ph), Vec::<String>::new(), "an unknown id is never scored");
    let table = [
        ("ada398", "own", true),
        ("ada398", "shared", false),
        ("ada398", "private", false),
        ("ada398", "gone", false),
        ("ada398", "locked", false),
        ("ada398", "binned", false),
        ("bob398", "private", true),
        ("bob398", "own", false),
    ];
    for (who, name, want) in table {
        let r = ask(&app, who, &[v[name].as_str()]).await;
        let s = scored(&ph);
        if want {
            assert_eq!(found(&r), [v[name].clone()], "{who} x {name}: found");
            assert_eq!(s, [v[name].clone()], "{who} x {name}: scored once");
        } else {
            assert_eq!(found(&r), Vec::<String>::new(), "{who} x {name}: not found");
            assert_eq!(r.bytes, nobody.bytes, "{who} x {name}: the same answer as an unknown id");
            assert_eq!(s, Vec::<String>::new(), "{who} x {name}: never handed to the scoring");
        }
    }

    // All at once: only Ada's own picture, scored alone.
    let all: Vec<&str> = v.values().map(String::as_str).chain([unknown]).collect();
    assert_eq!(found(&ask(&app, "ada398", &all).await), [v["own"].clone()]);
    assert_eq!(scored(&ph), [v["own"].clone()], "only the visible picture is scored");

    // Only full ids: one hex character (each of the 16), or all but the last character of Ada's
    // own `v`, matches nothing and scores nothing.
    let hex: Vec<String> = (0..16).map(|i| format!("{i:x}")).collect();
    let short = v["own"][..15].to_string();
    let mut prefixes: Vec<&str> = hex.iter().map(String::as_str).collect();
    prefixes.push(&short);
    for who in ["ada398", "bob398"] {
        let r = ask(&app, who, &prefixes).await;
        assert_eq!(found(&r), Vec::<String>::new(), "{who}: prefixes find nothing");
        assert_eq!(r.bytes, nobody.bytes, "{who}: prefixes answer as an unknown id does");
        assert_eq!(scored(&ph), Vec::<String>::new(), "{who}: prefixes are never scored");
    }

    // An empty list: a real, empty answer.
    assert_eq!(found(&ask(&app, "ada398", &[]).await), Vec::<String>::new());
    assert_eq!(scored(&ph), Vec::<String>::new());
}
