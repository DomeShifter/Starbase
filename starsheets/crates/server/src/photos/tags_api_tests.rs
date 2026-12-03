//! AI tags through the router: who may read and change them, and that they stay apart from the
//! labels people type.

use super::http::{Got, get, send};
use super::*;
use crate::photos::{faces, tags};
use crate::{Shared, auth};

async fn post(app: &Shared, uri: &str, who: &str, body: Value) -> Got {
    send(app, "POST", uri, Some(who), &[], &body.to_string()).await
}

fn words(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|t| t["word"].as_str().unwrap_or_else(|| t.as_str().unwrap()).to_string()).collect()
}

#[tokio::test]
async fn ai_tags_are_the_owners_switch_and_stay_apart_from_labels() {
    let root = tmp("tagsapi");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ada", "Ada"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, img) in [("ada/Pics/a.jpg", halves(60, 40)), ("bob/Mine/b.jpg", halves(40, 60))] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&img)).unwrap();
    }
    s.synced_index().unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root.clone(),
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    for (u, f) in [("ada", "ada/Pics"), ("bob", "bob/Mine")] {
        assert_eq!(send(&app, "POST", &format!("/api/photos/enable?folder={f}"), Some(u), &[], "").await.status, 200);
    }
    let ph = service(&app.store).unwrap();
    let t = Instant::now();
    while ph.with_db(faces::thumb_paths).unwrap_or_default().len() < 2 {
        assert!(t.elapsed() < Duration::from_secs(60), "never read");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // Status: everyone signed in reads it; only the owner changes it; nothing sensitive for others.
    let st = get(&app, "/api/photos/tags", Some("ada"), &[]).await;
    assert_eq!((st.status, &st.json["on"], &st.json["can_toggle"]), (200, &json!(false), &json!(false)), "{}", st.json);
    assert_eq!(st.json["model"], "standard");
    assert_eq!(st.json["models"].as_array().unwrap().len(), 2);
    assert!(st.json["download"].is_null() && st.json["missing"] == json!([]), "{}", st.json);
    assert_eq!(st.json["progress"]["all"], 2);
    assert_eq!(get(&app, "/api/photos/tags", None, &[]).await.status, 401);
    for body in [json!({"on": true}), json!({"model": "light"})] {
        assert_eq!(post(&app, "/api/photos/tags", "ada", body).await.status, 403);
    }
    assert_eq!(post(&app, "/api/photos/tags/models", "ada", json!({})).await.status, 403);
    // The owner: a model size, never a made-up one, and a body that says something.
    // Card 110: turning AI tags on picks no model, so nothing downloads until the owner picks one.
    let fresh = get(&app, "/api/photos/tags", Some("boss"), &[]).await;
    assert_eq!(fresh.json["model_chosen"], false, "{}", fresh.json);
    let on = post(&app, "/api/photos/tags", "boss", json!({"on": true})).await;
    assert_eq!((on.json["on"].clone(), on.json["model_chosen"].clone()), (json!(true), json!(false)), "{}", on.json);
    assert!(!ph.tags_model_chosen(), "on alone is not a model choice");
    ph.with_db(|ix| tags::set_on(ix, false)).unwrap();
    let own = post(&app, "/api/photos/tags", "boss", json!({"model": "light"})).await;
    assert_eq!((own.status, &own.json["model"]), (200, &json!("light")), "{}", own.json);
    assert_eq!(own.json["model_chosen"], true, "picking a size is the choice");
    assert!(own.json["download"].is_object(), "the owner sees the download state");
    // Card 203: with a model picked and its file missing, switching on is the go-ahead the switch
    // acts on at once (the download itself only in an `ml` build). Tests never download: the
    // always-running photo worker would otherwise start a real fetch here, racing the checks below.
    let on = post(&app, "/api/photos/tags", "boss", json!({"on": true})).await;
    assert!(ph.tag_model_wanted(), "{}", on.json);
    ph.with_db(|ix| tags::set_on(ix, false)).unwrap();
    assert!(!ph.tag_model_wanted(), "off: nothing wanted");
    assert_eq!(on.json["download"]["busy"], false, "tests never start a real download");
    assert_eq!(post(&app, "/api/photos/tags", "boss", json!({"model": "huge"})).await.status, 400);
    assert_eq!(post(&app, "/api/photos/tags", "boss", json!({})).await.status, 400);
    assert_eq!(post(&app, "/api/photos/tags", "boss", json!({"model": "standard"})).await.json["model"], "standard");

    // Descriptive search (card 144): off by default, only the owner switches it, and off (or
    // with AI tags off) a search is refused and nothing is ranked or downloaded.
    assert_eq!(st.json["describe"]["on"], false, "{}", st.json);
    assert_eq!(st.json["describe"]["can_toggle"], false);
    assert!(st.json["describe"]["note"].is_null(), "only the owner sees the note");
    let ask = json!({"q": "red car at night", "v": ["0123456789abcdef"]});
    assert_eq!(post(&app, "/api/photos/tags/describe", "ada", ask.clone()).await.status, 409);
    assert_eq!(post(&app, "/api/photos/tags", "ada", json!({"describe": true})).await.status, 403);
    let d = post(&app, "/api/photos/tags", "boss", json!({"describe": true})).await;
    assert_eq!((d.status, &d.json["describe"]["on"], &d.json["describe"]["usable"]), (200, &json!(true), &json!(false)), "{}", d.json);
    assert_eq!(d.json["download"]["busy"], false, "AI tags off: no download yet");
    assert_eq!(post(&app, "/api/photos/tags/describe", "ada", ask).await.status, 409, "AI tags still off");
    assert_eq!(post(&app, "/api/photos/tags/describe", "ada", json!({"q": "x"})).await.status, 400);
    assert_eq!(post(&app, "/api/photos/tags", "boss", json!({"describe": "yes"})).await.status, 400);
    assert_eq!(post(&app, "/api/photos/tags", "boss", json!({"describe": false})).await.json["describe"]["on"], false);

    // Tags made for Ada's picture (as the worker keeps them), AI tags on.
    let (thumb, _) = ph.with_db(faces::thumb_paths).unwrap().into_iter().find(|(_, p)| p.starts_with("ada/")).unwrap();
    let model = ph.tags_model();
    let emb: Vec<f32> = (0..tags::FINGERPRINT_LEN).map(|i| i as f32 / 1000.0).collect();
    let tg = |w: &str, s: f32| (w.to_string(), s);
    ph.with_db(|ix| tags::keep(ix, &thumb, model, &emb, &[tg("dog", 0.3), tg("beach", 0.2), tg("sunset", 0.1)])).unwrap();
    let list = |who: &'static str, folder: &'static str| {
        let app = app.clone();
        async move { get(&app, &format!("/api/photos?folder={folder}"), Some(who), &[]).await.json["photos"][0].clone() }
    };
    // Off: no tags anywhere.
    let ada_pic = list("ada", "ada/Pics").await;
    assert!(ada_pic.get("ai").is_none(), "{ada_pic}");
    let id = ada_pic["id"].as_str().unwrap().to_string();
    assert_eq!(get(&app, &format!("/api/photos/info/{id}"), Some("ada"), &[]).await.json["ai_tags"], json!([]));
    ph.with_db(|ix| tags::set_on(ix, true)).unwrap();

    // On: in the list and the Info answer, apart from the labels.
    let ada_pic = list("ada", "ada/Pics").await;
    assert_eq!(ada_pic["ai"], json!(["dog", "beach", "sunset"]), "{ada_pic}");
    let info = get(&app, &format!("/api/photos/info/{id}"), Some("ada"), &[]).await.json;
    assert_eq!(words(&info["ai_tags"]), ["dog", "beach", "sunset"]);
    assert_eq!(info["info"]["labels"], json!([]), "AI tags are not labels: {info}");
    assert_eq!(words(&get(&app, &format!("/api/photos/tags/{id}"), Some("ada"), &[]).await.json["tags"]), ["dog", "beach", "sunset"]);
    // Bob never sees Ada's tags: not in his list, and not by asking for her picture.
    let bob_pic = list("bob", "bob/Mine").await;
    assert!(bob_pic.get("ai").is_none(), "{bob_pic}");
    for uri in [format!("/api/photos/tags/{id}"), format!("/api/photos/info/{id}")] {
        let r = get(&app, &uri, Some("bob"), &[]).await;
        assert_eq!(r.status, 403, "{uri}");
        assert!(!r.json.to_string().contains("dog"), "{}", r.json);
    }
    for act in ["remove", "keep"] {
        let r = post(&app, &format!("/api/photos/tags/{id}/{act}"), "bob", json!({"word": "dog"})).await;
        assert_eq!(r.status, 403, "{act}");
    }
    assert_eq!(words(&list("ada", "ada/Pics").await["ai"]), ["dog", "beach", "sunset"], "Bob's tries changed nothing");

    // Remove: gone for good, also after the picture is tagged again.
    assert_eq!(post(&app, &format!("/api/photos/tags/{id}/remove"), "ada", json!({"word": "nope"})).await.status, 404);
    assert_eq!(post(&app, &format!("/api/photos/tags/{id}/remove"), "ada", json!({})).await.status, 400);
    let r = post(&app, &format!("/api/photos/tags/{id}/remove"), "ada", json!({"word": "sunset"})).await;
    assert_eq!((r.status, words(&r.json["tags"])), (200, vec!["dog".to_string(), "beach".to_string()]), "{}", r.json);
    ph.with_db(|ix| tags::retag(ix, &thumb, model, &[tg("dog", 0.3), tg("beach", 0.2), tg("sunset", 0.1)])).unwrap();
    assert_eq!(words(&get(&app, &format!("/api/photos/tags/{id}"), Some("ada"), &[]).await.json["tags"]), ["dog", "beach"]);

    // Keep: becomes a label (in the sidecar), leaves the suggestions, other tags stay.
    let r = post(&app, &format!("/api/photos/tags/{id}/keep"), "ada", json!({"word": "dog"})).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["labels"], json!(["dog"]));
    assert_eq!(words(&r.json["tags"]), ["beach"]);
    let info = get(&app, &format!("/api/photos/info/{id}"), Some("ada"), &[]).await.json;
    assert_eq!(info["info"]["labels"], json!(["dog"]), "{info}");
    assert_eq!(words(&info["ai_tags"]), ["beach"]);
    assert!(
        root.join("ada/Pics").read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".xmp")),
        "the label is in the sidecar"
    );
    // Keeping a word that is already a label (any case) only takes it off the suggestions.
    ph.with_db(|ix| tags::retag(ix, &thumb, model, &[tg("Beach", 0.2)])).unwrap();
    let r = post(&app, &format!("/api/photos/tags/{id}/keep"), "ada", json!({"word": "Beach"})).await;
    assert_eq!(r.status, 200);
    let r = post(&app, &format!("/api/photos/tags/{id}/keep"), "ada", json!({"word": "Beach"})).await;
    assert_eq!(r.status, 404, "already taken off");
    // Turned off again: nothing is shown.
    ph.with_db(|ix| tags::set_on(ix, false)).unwrap();
    assert!(list("ada", "ada/Pics").await.get("ai").is_none());
}
