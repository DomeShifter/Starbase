//! Card 701: a request whose answer was lost, sent again over the real router: one file, one
//! "created" in its activity, still marked as from outside. And the list of unfinished uploads is
//! never given to another person's page.

use std::time::Duration;

use super::tests::{SAME, cookie_of, owned, post, send};
use super::*;

/// How many times a file's activity says "created".
async fn created(app: &Shared, ip: &str, who: &str, id: &str) -> usize {
    let got = send(app, ip, "GET", &format!("/api/files/{id}/activity"), who, &[], vec![]).await;
    assert_eq!(got.status, 200, "{:?}", got.json);
    got.json.to_string().matches("\"created\"").count()
}

async fn allowed(app: &Shared, ip: &str, who: &str, id: &str) -> Value {
    send(app, ip, "GET", &format!("/api/files/{id}/external"), who, &[], vec![]).await.json["allowed"].clone()
}

#[tokio::test]
async fn a_repeated_upload_is_created_once_and_stays_from_outside() {
    let (app, ip, boss) = owned().await;
    let url = "/api/files?name=Mail.docx&as_is=1&once=tab.1";
    let first = send(&app, &ip, "POST", url, &boss, &[SAME], b"two".to_vec()).await;
    let again = send(&app, &ip, "POST", url, &boss, &[SAME], b"two".to_vec()).await;
    let id = first.json["id"].as_str().unwrap().to_string();
    assert_eq!((again.status, again.json["id"].as_str()), (201, Some(id.as_str())));
    assert_eq!(created(&app, &ip, &boss, &id).await, 1);
    assert_eq!(allowed(&app, &ip, &boss, &id).await, false);
}

/// Between the first answer (lost) and the repeat a colleague saved the file and its uploader allowed its
/// web content: the repeat made nothing, so it takes neither back.
#[tokio::test]
async fn a_repeat_undoes_nothing_done_meanwhile() {
    let (app, ip, boss) = owned().await;
    let small = "/api/files?name=Mail.docx&as_is=1&once=tab.1";
    let start = "/api/files/uploads?name=Film.docx&as_is=1&size=4&key=k&tab=t&once=tab.2";
    let first = send(&app, &ip, "POST", small, &boss, &[SAME], b"two".to_vec()).await;
    let up = send(&app, &ip, "POST", start, &boss, &[SAME], vec![]).await;
    let piece = format!("/api/files/uploads/{}?offset=0&tab=t", up.json["upload"].as_str().unwrap());
    let big = send(&app, &ip, "PUT", &piece, &boss, &[SAME], b"mail".to_vec()).await;
    assert_eq!((first.status, big.status), (201, 201), "{:?} {:?}", first.json, big.json);
    for (url, body, id) in [(small, b"two".to_vec(), &first.json["id"]), (start, vec![], &big.json["id"])] {
        let id = id.as_str().unwrap();
        assert_eq!(spaces::last_change(&app.store, id).unwrap().0, "boss");
        spaces::note_changed(&app.store, id, "ben").unwrap();
        let allow = post(&app, &ip, &format!("/api/files/{id}/external"), &boss, json!({"allow": true})).await;
        assert_eq!(allow.status, 200, "{:?}", allow.json);
        let again = send(&app, &ip, "POST", url, &boss, &[SAME], body).await;
        assert_eq!((again.status, again.json["id"].as_str()), (201, Some(id)));
        assert_eq!(spaces::last_change(&app.store, id).unwrap().0, "ben", "{url}");
        assert_eq!(allowed(&app, &ip, &boss, id).await, true, "{url}");
    }
}

/// The connection can break between the store's work and the steps after it: the mark "from
/// outside" was then never set. The start that finds the finished file sets it.
#[tokio::test]
async fn a_start_that_finds_the_finished_file_does_the_steps_after_it() {
    let (app, ip, boss) = owned().await;
    let start = "/api/files/uploads?name=Mail.docx&as_is=1&size=4&key=k&tab=t&once=tab.1";
    let up = send(&app, &ip, "POST", start, &boss, &[SAME], vec![]).await;
    assert_eq!(up.status, 200, "{:?}", up.json);
    // The last piece reaches the store and nothing after it runs.
    let p: Vec<String> = ["files", "uploads", up.json["upload"].as_str().unwrap()].map(String::from).to_vec();
    let q = [("offset", "0"), ("tab", "t")].map(|(k, v)| (k.to_string(), v.to_string())).into();
    let by = store::Caller { who: "boss".into(), ..Default::default() };
    let id = {
        let _g = app.lock.lock().unwrap_or_else(|e| e.into_inner());
        match app.store.route("PUT", &p, &q, &by, None, b"mail") {
            Ok(Reply::Json(v, 201)) => v["id"].as_str().unwrap().to_string(),
            _ => panic!("the last piece"),
        }
    };
    for _ in 0..2 {
        let again = send(&app, &ip, "POST", start, &boss, &[SAME], vec![]).await;
        assert_eq!((again.status, again.json["id"].as_str()), (201, Some(id.as_str())), "{:?}", again.json);
        assert_eq!(allowed(&app, &ip, &boss, &id).await, false, "its web content stays blocked");
        assert_eq!(created(&app, &ip, &boss, &id).await, 1);
        assert_eq!(spaces::last_change(&app.store, &id).unwrap().0, "boss", "noted by the repeat");
    }
}

#[tokio::test]
async fn another_persons_page_is_not_told_the_unfinished_uploads() {
    let (app, ip, boss) = owned().await;
    let made = post(&app, &ip, "/api/users", &boss, json!({"username": "s701ben", "name": "Ben", "password": "s701password"})).await;
    assert_eq!(made.status, 200, "{:?}", made.json);
    let ben = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "s701ben", "password": "s701password"})).await);
    let start = "/api/files/uploads?name=Ben%20private.mkv&as_is=1&size=4&key=k&tab=t";
    assert_eq!(send(&app, &ip, "POST", start, &ben, &[SAME], vec![]).await.status, 200);
    let list = "/api/files/uploads?tab=t";
    let page = |who: &'static str| [SAME, ("x-starbase-page-person", who)];
    let own = send(&app, &ip, "GET", list, &ben, &page("s701ben"), vec![]).await;
    assert_eq!((own.status, own.json["uploads"][0]["name"].as_str()), (200, Some("Ben private.mkv")));
    let other = send(&app, &ip, "GET", list, &ben, &page("boss"), vec![]).await;
    assert_eq!(other.status, 422, "the page is the boss's, the sign-in Ben's");
    assert!(!other.json.to_string().contains("private"), "{:?}", other.json);
    assert_eq!(send(&app, &ip, "GET", list, &ben, &[SAME], vec![]).await.status, 200, "a page that doesn't say whose it is: as before");
}

/// A phone that left the network keeps its connection open without sending: its place (only
/// so many big bodies are read at once) is given up, not held for ten minutes.
#[tokio::test]
async fn a_body_that_goes_quiet_is_given_up() {
    let quiet = Duration::from_millis(80);
    let headers = HeaderMap::new();
    let body = |parts: Vec<&'static [u8]>, ends: bool| {
        Body::from_stream(futures_util::stream::unfold(parts.into_iter(), move |mut left| async move {
            match left.next() {
                Some(b) => {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    Some((Ok::<_, std::io::Error>(Bytes::from_static(b)), left))
                }
                None if ends => None,
                None => std::future::pending().await,
            }
        }))
    };
    let long = Duration::from_secs(600);
    let t0 = std::time::Instant::now();
    let gone = read_body_within(body(vec![b"ab", b"cd"], false), &headers, 100, long, quiet).await;
    assert_eq!(gone.unwrap_err().status(), 408);
    assert!(t0.elapsed() < Duration::from_secs(20), "{:?}", t0.elapsed());
    // Slow but going on is fine, however long it takes altogether.
    let slow = read_body_within(body(vec![b"ab"; 6], true), &headers, 100, long, quiet).await;
    assert_eq!(slow.unwrap(), Bytes::from_static(b"abababababab"));
    let big = read_body_within(body(vec![b"abc", b"def"], true), &headers, 5, long, quiet).await;
    assert_eq!(big.unwrap_err().status(), 413);
    let broken = Body::from_stream(futures_util::stream::iter([Ok(Bytes::from_static(b"ab")), Err(std::io::Error::other("cut"))]));
    assert_eq!(
        read_body_within(broken, &headers, 100, long, quiet).await.unwrap_err().status(),
        408,
        "cut off says nothing about the file: it is sent again"
    );
}
