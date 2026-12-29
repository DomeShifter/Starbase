//! Card 424: a page says whose it is (`x-starbase-page-person`), and nothing it sends is written as
//! somebody else who signed in on the same browser meanwhile. Over the real HTTP router; the list
//! of writing requests comes from the route table, so a new route is covered by itself.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use super::routes::{ROUTES, Route, Seg, SignIn, is_change, lookup};
use super::tests::{Got, SAME, cookie_of, next_text, owned, post, send};
use super::*;

const PAGE: &str = "x-starbase-page-person";
const PERSON: &str = "x-starbase-person";
const ACCOUNT: &str = "x-starbase-account";
/// Not 401, 403, 404, 409 or 502-504: no app takes it for signed out, no access, a conflict or offline.
const REFUSED: u16 = 422;
/// Requests that sign a person in: they must work from anybody's page.
const ANY_PAGE: &[&str] = &["setup", "way-in", "signup", "login"];

struct World {
    app: Shared,
    ip: String,
    ann: String,
    ben: String,
}

/// Ann and Ben, each signed in (the browser's cookie is `ben` once he signed in on Ann's browser).
async fn world(tag: &str) -> World {
    let (app, ip, boss) = owned().await;
    let mut cookies = vec![];
    for (who, name) in [("ann", "Ann Lee"), ("ben", "Ben Hur")] {
        let u = format!("{tag}{who}");
        let made = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": name, "password": "s424password"})).await;
        assert_eq!(made.status, 200, "{:?}", made.json);
        cookies.push(cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": "s424password"})).await));
    }
    let ben = cookies.pop().unwrap();
    World { app, ip, ann: cookies.pop().unwrap(), ben }
}

impl World {
    async fn ask(&self, m: &str, uri: &str, cookie: &str, page: Option<&str>, extra: &[(&str, &str)], body: &[u8]) -> Got {
        let mut h = vec![SAME];
        h.extend(page.map(|p| (PAGE, p)));
        h.extend_from_slice(extra);
        send(&self.app, &self.ip, m, uri, cookie, &h, body.to_vec()).await
    }
}

fn samples(r: &Route) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = vec![vec![]];
    for seg in r.path {
        let one = |v: &Vec<String>, w: &str| [v.clone(), vec![w.to_string()]].concat();
        out = match seg {
            Seg::Lit(w) => out.iter().map(|v| one(v, w)).collect(),
            Seg::Any => out.iter().map(|v| one(v, "a1b2")).collect(),
            Seg::Rest => out.iter().flat_map(|v| [v.clone(), one(v, "a1b2")]).collect(),
        };
    }
    out
}

/// Every writing request of the table, except the ones with no account at all (public links).
fn writes() -> Vec<(&'static str, Vec<String>)> {
    let mut out = vec![];
    for r in ROUTES.iter().filter(|r| r.sign_in != SignIn::Open) {
        let methods: &[&'static str] = if r.methods.is_empty() { &["POST", "PUT", "PATCH", "DELETE"] } else { r.methods };
        for m in methods {
            out.extend(samples(r).into_iter().filter(|p| is_change(m, p) && lookup(m, p).is_some_and(|hit| std::ptr::eq(hit, r))).map(|p| (*m, p)));
        }
    }
    out
}

/// Every file under the server's folder but the log.
fn disk(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                todo.push(p);
            } else if p.extension().is_none_or(|x| x != "log") {
                out.insert(p.display().to_string(), std::fs::read(&p).unwrap_or_default());
            }
        }
    }
    out
}

#[tokio::test]
async fn page_person_every_writing_route_refuses_another_persons_page() {
    let w = world("s424r").await;
    let all = writes();
    assert!(all.len() > 100, "only {} writing requests", all.len());
    let before = disk(&w.app.store.root);
    let mut refused = 0;
    for (m, p) in &all {
        let uri = format!("/api/{}", p.join("/"));
        if p.len() == 1 && *m == "POST" && ANY_PAGE.contains(&p[0].as_str()) {
            continue;
        }
        let g = w.ask(m, &uri, &w.ben, Some("s424rann"), &[], b"{}").await;
        assert_eq!(g.status, REFUSED, "{m} {uri}: {:?}", g.json);
        assert_eq!(g.json["other_person"], true, "{m} {uri}");
        refused += 1;
    }
    assert!(refused > 100, "only {refused} refused");
    // A path with no row is refused too, and one spelled with escapes at the door (card 515).
    for (uri, code) in [("/api/nosuch", REFUSED), ("/api/%66iles", 400)] {
        assert_eq!(w.ask("POST", uri, &w.ben, Some("s424rann"), &[], b"{}").await.status, code, "{uri}");
    }
    assert!(disk(&w.app.store.root) == before, "a refused request wrote something");
    // Positive control: the same reader sees a write that is let through.
    assert_eq!(w.ask("POST", "/api/files?name=c.txt&as_is=1", &w.ben, Some("s424rben"), &[], b"x").await.status, 201);
    assert!(disk(&w.app.store.root) != before, "the disk reader is blind");
}

#[tokio::test]
async fn page_person_annes_typing_is_not_saved_as_ben() {
    let w = world("s424s").await;
    let made = w.ask("POST", "/api/files?name=t.txt&as_is=1", &w.ann, None, &[], b"one").await;
    assert_eq!(made.status, 201, "{:?}", made.json);
    let (id, v1) = (made.json["id"].as_str().unwrap().to_string(), made.json["version"].as_str().unwrap().to_string());
    let shared = w.ask("POST", &format!("/api/files/{id}/sharing"), &w.ann, None, &[], br#"{"people":{"s424sben":"edit"}}"#).await;
    assert_eq!(shared.status, 200, "{:?}", shared.json);
    let uri = format!("/api/files/{id}");
    // Ben may edit the file, but the page is Ann's: refused in words, the file as it was.
    let no = w.ask("PUT", &uri, &w.ben, Some("s424sann"), &[("if-match", &v1)], b"two").await;
    assert_eq!(no.status, REFUSED, "{:?}", no.json);
    assert_eq!(
        no.json["error"],
        "You're signed in as Ben Hur now. This page belongs to Ann Lee: sign in as Ann Lee to save it, or reload the page to go on as Ben Hur without it."
    );
    assert_eq!(w.ask("GET", &uri, &w.ann, None, &[], b"").await.bytes, b"one");
    // Ann is back: the same save goes through, once.
    let yes = w.ask("PUT", &uri, &w.ann, Some("s424sann"), &[("if-match", &v1)], b"two").await;
    assert_eq!(yes.status, 200, "{:?}", yes.json);
    assert_eq!(w.ask("GET", &uri, &w.ann, None, &[], b"").await.bytes, b"two");
    // No header (an old tab, the desktop app, a script): as before.
    let v2 = yes.json["version"].as_str().unwrap().to_string();
    let old = w.ask("PUT", &uri, &w.ben, None, &[("if-match", &v2)], b"three").await;
    assert_eq!(old.status, 200, "{:?}", old.json);
    // An empty or unreadable name is nobody: refused.
    for odd in ["", "nobody-here"] {
        let g = w.ask("POST", "/api/folders?name=Odd", &w.ben, Some(odd), &[], b"").await;
        assert_eq!(g.status, REFUSED, "{odd:?}");
        assert_eq!(
            g.json["error"],
            "You're signed in as Ben Hur now. This page belongs to someone else: reload it to go on as Ben Hur, or sign in as them."
        );
    }
    // What saves nothing typed (a star, sharing, a delete) does not speak of saving.
    for (m, uri) in [("POST", format!("{uri}/star")), ("POST", format!("{uri}/sharing")), ("DELETE", uri.clone())] {
        let g = w.ask(m, &uri, &w.ben, Some("s424sann"), &[], b"{}").await;
        let words = "You're signed in as Ben Hur now. This page belongs to Ann Lee: reload it to go on as Ben Hur, or sign in as Ann Lee.";
        assert_eq!((g.status, g.json["error"].as_str()), (REFUSED, Some(words)), "{m} {uri}");
    }
    // Reading is not refused, and every answer says whose it is: a page must not take Ben's role for
    // Ann's (Docs and Slides ask for theirs every 10 s). "No access" and "not found" say it too.
    let sharing = w.ask("GET", &format!("{uri}/sharing"), &w.ben, Some("s424sann"), &[], b"").await;
    assert_eq!((sharing.status, sharing.headers.get(PERSON).map(|v| v.to_str().unwrap())), (200, Some("s424sben")));
    let hidden = w.ask("POST", "/api/files?name=h.txt&as_is=1", &w.ann, None, &[], b"h").await;
    for id in [hidden.json["id"].as_str().unwrap(), "nosuchid"] {
        let g = w.ask("GET", &format!("/api/files/{id}/sharing"), &w.ben, Some("s424sann"), &[], b"").await;
        assert!(matches!(g.status, 403 | 404), "{}", g.status);
        assert_eq!(g.headers.get(PERSON).map(|v| v.to_str().unwrap()), Some("s424sben"), "{id}");
    }
    assert_eq!(w.ask("GET", &uri, &w.ben, Some("s424sann"), &[], b"").await.status, 200);
}

#[tokio::test]
async fn page_person_a_new_notebook_is_not_made_as_ben() {
    let w = world("s424n").await;
    let uri = "/api/new?kind=notes&name=Mine&token=s424tok";
    let g = w.ask("POST", uri, &w.ben, Some("s424nann"), &[], b"").await;
    assert_eq!(g.status, REFUSED, "{:?}", g.json);
    let list = |v: &Got| v.json["rows"].as_array().unwrap().iter().any(|r| r["name"].as_str().is_some_and(|n| n.contains("Mine")));
    assert!(!list(&w.ask("GET", "/api/notes", &w.ben, None, &[], b"").await));
    assert_eq!(w.ask("POST", uri, &w.ben, Some("s424nben"), &[], b"").await.status, 201);
    assert!(list(&w.ask("GET", "/api/notes", &w.ben, None, &[], b"").await), "the reader is blind");
}

#[tokio::test]
async fn page_person_signing_in_works_from_any_page_and_out_from_their_own() {
    let w = world("s424a").await;
    let body = br#"{"username":"s424aann","password":"s424password"}"#;
    let g = w.ask("POST", "/api/login", &w.ben, Some("s424aann"), &[("content-type", "application/json")], body).await;
    assert_eq!(g.status, 200, "{:?}", g.json);
    // Signing out belongs to the person whose page it is: Ann's page doesn't end Ben's session, by name or by account.
    let signed_in = async |who: &str| w.ask("GET", "/api/users", who, None, &[], b"").await.status == 200;
    let ann = auth::account_id(&w.app.store, "s424aann");
    let by_account = w.ask("POST", "/api/logout", &w.ben, Some("s424aben"), &[("x-starbase-page-account", &ann)], b"{}").await;
    let by_name = w.ask("POST", "/api/logout", &w.ben, Some("s424aann"), &[], b"{}").await;
    for g in [by_account, by_name] {
        assert_eq!((g.status, &g.json["other_person"]), (REFUSED, &json!(true)), "{:?}", g.json);
    }
    assert!(signed_in(&w.ben).await);
    // Their own page, and one that doesn't say whose it is (an old tab, a script).
    assert_eq!(w.ask("POST", "/api/logout", &w.ben, Some("s424aben"), &[], b"{}").await.status, 200);
    assert_eq!(w.ask("POST", "/api/logout", &w.ann, None, &[], b"{}").await.status, 200);
    assert!(!signed_in(&w.ben).await && !signed_in(&w.ann).await);
    // Nobody is signed in any more: there is no one to protect.
    assert_eq!(w.ask("POST", "/api/logout", &w.ben, Some("s424aann"), &[], b"{}").await.status, 200);
    // Signed out: the ordinary "please sign in", so the page knows it must ask.
    assert_eq!(w.ask("POST", "/api/folders?name=X", &w.ben, Some("s424aann"), &[], b"").await.status, 401);
}

#[tokio::test]
async fn page_person_is_ignored_with_sign_in_off() {
    let app = super::tests::app(false);
    let g = send(&app, "10.4.2.4", "POST", "/api/files?name=t.txt&as_is=1", "", &[SAME, (PAGE, "ann")], b"x".to_vec()).await;
    assert_eq!(g.status, 201, "{:?}", g.json);
    assert!(g.headers.get(PERSON).is_none() && g.headers.get(ACCOUNT).is_none());
}

/// The page learns whose it is from the replies it is made of, never from one a browser may keep.
#[tokio::test]
async fn page_person_replies_name_the_person_only_when_never_kept() {
    let w = world("s424h").await;
    let own = |who: &str| auth::account_id(&w.app.store, who);
    // The account's id is said with the name, always the same person's, and in no other reply.
    let name = |g: &Got| {
        let get = |h: &str| g.headers.get(h).map(|v| v.to_str().unwrap().to_string());
        let who = get(PERSON);
        assert_eq!(get(ACCOUNT), who.as_deref().map(own));
        who
    };
    assert_ne!(own("s424hann"), own("s424hben"));
    let made = w.ask("POST", "/api/files?name=t.docx&as_is=1", &w.ann, None, &[], b"PK").await;
    let file = format!("/api/files/{}", made.json["id"].as_str().unwrap());
    for uri in ["/api/info", "/api/files", "/api/notes", file.as_str()] {
        let g = w.ask("GET", uri, &w.ann, None, &[], b"").await;
        assert_eq!((g.status, name(&g).as_deref()), (200, Some("s424hann")), "{uri}");
        assert_eq!(g.headers[header::CACHE_CONTROL], "no-store", "{uri}");
    }
    // Refused for Ben: the reply says it was him, so Ann's page does not take it for hers.
    let no = w.ask("GET", &file, &w.ben, None, &[], b"").await;
    assert!(matches!(no.status, 403 | 404), "{}", no.status);
    assert_eq!(name(&no).as_deref(), Some("s424hben"));
    assert_eq!(name(&w.ask("GET", "/api/info", "", None, &[], b"").await), None, "signed out");
    let mut kept = 0;
    for uri in ["/api/avatar/s424hann", "/api/home-start", "/api/public/nosuch"] {
        let g = w.ask("GET", uri, &w.ann, None, &[], b"").await;
        let store = g.headers.get(header::CACHE_CONTROL).is_some_and(|v| v == "no-store");
        if !store || uri.contains("public") {
            assert_eq!(name(&g), None, "{uri}");
            kept += 1;
        }
    }
    assert!(kept > 0);
}

/// A sheet's connection opened again: refused before the file is looked at, in words that keep the
/// typing on the page ("no access" would drop it).
#[tokio::test]
async fn page_person_a_sheet_reopened_as_ben_does_not_join() {
    let w = world("s424l").await;
    let made = w.ask("POST", "/api/files?name=t.csv", &w.ann, None, &[], b"a,b\n1,2\n").await;
    let id = made.json["id"].as_str().unwrap().to_string();
    let share = w.ask("POST", &format!("/api/files/{id}/sharing"), &w.ann, None, &[], br#"{"people":{"s424lben":"edit"}}"#).await;
    assert_eq!(share.status, 200, "{:?}", share.json);
    let join_file = |page: Option<&'static str>, id: &str| {
        let (app, ben, id) = (w.app.clone(), w.ben.clone(), id.to_string());
        async move {
            let mut hello = json!({"t": "hello", "c": {"file": id, "build": "test", "client": "t1", "protocol": starsheets_sync::PROTOCOL}});
            if let Some(p) = page {
                hello["c"]["page"] = json!(p);
            }
            let (head, mut s) = access_sweep_tests::sweep_3b::socket(&app, "/api/live", &ben, "").await;
            assert!(head.starts_with("HTTP/1.1 101"), "{head}");
            access_sweep_tests::sweep_3b::send_text(&mut s, hello.to_string().as_bytes()).await;
            next_text(&mut s, Duration::from_secs(10)).await.expect("an answer").to_string()
        }
    };
    let join = |page| join_file(page, &id);
    let no = join(Some("s424lann")).await;
    let kind = |t: &str| serde_json::from_str::<serde_json::Value>(t).unwrap()["t"].as_str().unwrap().to_string();
    assert_eq!(kind(&no), "other_person", "the page asks who is signed in only after this one: {no}");
    assert!(no.contains("This page belongs to Ann Lee") && !no.contains("no_access") && !no.contains("welcome"), "{no}");
    for page in [Some("s424lben"), None] {
        let yes = join(page).await;
        assert!(yes.contains("welcome"), "{page:?}: {yes}");
    }
    // A sheet that can't be read (a cut-off package; plain text would open as text) is an ordinary message: his own page has no reason to start again (and again).
    let bad = w.ask("POST", "/api/files?name=bad.xlsx&as_is=1", &w.ben, None, &[], b"PK\x03\x04 cut off").await;
    let said = join_file(Some("s424lben"), bad.json["id"].as_str().unwrap()).await;
    assert!(kind(&said) == "message" && said.contains("Can't open the file"), "{said}");
}

/// Card 580: a page from before notes and comments joined on a cell is told to load again, and
/// nothing it sends before it does reaches the file, not even in part.
#[tokio::test]
async fn note_and_comment_a_page_from_before_them_changes_nothing() {
    let w = world("s580p").await;
    let made = w.ask("POST", "/api/files?name=t.csv", &w.ann, None, &[], b"a,b\n1,2\n").await;
    let id = made.json["id"].as_str().unwrap().to_string();
    let send = access_sweep_tests::sweep_3b::send_text;
    let hello = |protocol: u32| json!({"t": "hello", "c": {"file": id, "build": "test", "client": "t1", "protocol": protocol}}).to_string();
    // As a page makes it, on the workbook it shows.
    let change = |seq: u64, text: &str| {
        let mut s = gridcraft_engine::Session::new();
        s.execute("file.new", json!({})).unwrap();
        s.active_mut().unwrap().wb = w.app.rooms.live_workbook(&id).expect("open");
        s.sync_log = Some(Vec::new());
        s.execute("review.newComment", json!({"cell": "A1", "text": text, "author": "Ann"})).unwrap();
        let st = s.sync_log.take().unwrap().remove(0);
        let fp = starsheets_sync::change_fingerprint(&st.before, &st.after);
        let locale = starsheets_sync::InputLocale::current();
        let change = starsheets_sync::Change::Cmd { sheet: st.sheet, sel: st.selection, id: st.id, params: st.params, locale, fp };
        serde_json::to_string(&starsheets_sync::ToServer::Change { cseq: 1, base: seq, made: Some(seq), change }).unwrap()
    };
    let on_a1 = || {
        let wb = w.app.rooms.live_workbook(&id).expect("open");
        wb.sheets[0].comments.values().map(|c| c.text.clone()).collect::<Vec<_>>()
    };
    // Control: this page's comment arrives.
    let (_, mut now) = access_sweep_tests::sweep_3b::socket(&w.app, "/api/live", &w.ann, "").await;
    send(&mut now, hello(starsheets_sync::PROTOCOL).as_bytes()).await;
    let welcome: serde_json::Value = serde_json::from_str(&next_text(&mut now, Duration::from_secs(10)).await.unwrap().to_string()).unwrap();
    let seq = welcome["c"]["seq"].as_u64().unwrap_or_else(|| panic!("no welcome: {welcome}"));
    send(&mut now, change(seq, "first").as_bytes()).await;
    while on_a1().is_empty() {
        let heard = next_text(&mut now, Duration::from_secs(10)).await.expect("an answer").to_string();
        assert!(!heard.contains("rejected"), "{heard}");
    }
    let (_, mut old) = access_sweep_tests::sweep_3b::socket(&w.app, "/api/live", &w.ann, "").await;
    send(&mut old, hello(11).as_bytes()).await;
    send(&mut old, change(seq, "the old page's").as_bytes()).await;
    let said = next_text(&mut old, Duration::from_secs(10)).await.expect("an answer").to_string();
    assert!(said.contains("reload") && !said.contains("welcome"), "{said}");
    assert_eq!(next_text(&mut old, Duration::from_millis(500)).await, None, "and nothing after it");
    assert_eq!(on_a1(), ["first"]);
}

/// "My Bin" is whoever is signed in: Ann's Bin page must not empty, delete from or restore from Ben's.
#[tokio::test]
async fn page_person_the_bin_on_anns_page_never_touches_bens() {
    let w = world("s424b").await;
    let mut names = vec![];
    for (ck, text) in [(&w.ann, b"ann's"), (&w.ben, b"ben's")] {
        let made = w.ask("POST", "/api/files?name=Same.txt&as_is=1", ck, None, &[], text).await;
        let gone = w.ask("DELETE", &format!("/api/files/{}", made.json["id"].as_str().unwrap()), ck, None, &[], b"").await;
        assert_eq!(gone.status, 200, "{:?}", gone.json);
        names.push(gone.json["bin"].as_str().unwrap().to_string());
    }
    let bin = async |ck: &str| w.ask("GET", "/api/bin", ck, None, &[], b"").await.bytes;
    let (anns, bens) = (bin(&w.ann).await, bin(&w.ben).await);
    assert!(String::from_utf8_lossy(&bens).contains("Same.txt"), "Ben's Bin holds his file");
    let before = disk(&w.app.store.root);
    let one = format!("/api/bin?name={}", names[1]);
    let restore = format!("/api/bin/restore?name={}", names[1]);
    for (m, uri) in [("DELETE", "/api/bin"), ("DELETE", one.as_str()), ("POST", restore.as_str())] {
        let g = w.ask(m, uri, &w.ben, Some("s424bann"), &[], b"").await;
        assert_eq!((g.status, &g.json["other_person"]), (REFUSED, &json!(true)), "{m} {uri}: {:?}", g.json);
    }
    assert_eq!((bin(&w.ann).await, bin(&w.ben).await), (anns.clone(), bens), "both Bins as they were");
    assert!(disk(&w.app.store.root) == before, "nothing gone or moved");
    // Positive control: from his own page each of them does it, to his Bin only.
    assert_eq!(w.ask("POST", &restore, &w.ben, Some("s424bben"), &[], b"").await.status, 200);
    assert!(!String::from_utf8_lossy(&bin(&w.ben).await).contains("Same.txt"));
    let id = w.ask("GET", "/api/files", &w.ben, None, &[], b"").await.json["files"][0]["id"].as_str().unwrap().to_string();
    for all in [false, true] {
        let id = if all {
            w.ask("POST", "/api/files?name=Two.txt&as_is=1", &w.ben, None, &[], b"2").await.json["id"].as_str().unwrap().to_string()
        } else {
            id.clone()
        };
        let gone = w.ask("DELETE", &format!("/api/files/{id}"), &w.ben, None, &[], b"").await;
        let uri = if all { "/api/bin".to_string() } else { format!("/api/bin?name={}", gone.json["bin"].as_str().unwrap()) };
        let full = bin(&w.ben).await;
        assert_eq!(w.ask("DELETE", &uri, &w.ben, Some("s424bben"), &[], b"").await.status, 200, "{uri}");
        assert_ne!(bin(&w.ben).await, full, "{uri} did something");
    }
    assert_eq!(bin(&w.ann).await, anns, "Ann's Bin all the while");
}
