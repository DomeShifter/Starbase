//! Card 629: `POST api/new` with `template=file:<id>` (a document from a template of one's own) and
//! `as=template` (Save as template), through the real router.
//! Tokens here start with `tpl-`: they are remembered by account name across every test server in the run.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use serde_json::json;

use crate::Shared;
use crate::docx_comments::tests::part;
use crate::template_copy::tests::{doc, file};
use crate::tests::{Got, cookie_of, owned, post, send};

struct World {
    app: Shared,
    ip: String,
    boss: String,
    ann: String,
    bob: String,
}

async fn account(app: &Shared, ip: &str, boss: &str, name: &str, shown: &str) -> String {
    let pw = format!("{name}password1");
    assert_eq!(post(app, ip, "/api/users", boss, json!({"username": name, "name": shown, "password": pw})).await.status, 200);
    cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": pw})).await)
}

async fn world() -> World {
    let (app, ip, boss) = owned().await;
    let ann = account(&app, &ip, &boss, "ann", "Ann Lee").await;
    let bob = account(&app, &ip, &boss, "bob", "Bob Ray").await;
    World { app, ip, boss, ann, bob }
}

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

impl World {
    async fn send(&self, who: &str, method: &str, uri: &str, body: Vec<u8>) -> Got {
        send(&self.app, &self.ip, method, uri, who, &[], body).await
    }
    /// A file uploaded from this computer.
    async fn upload(&self, who: &str, name: &str, bytes: Vec<u8>) -> String {
        let g = self.send(who, "POST", &format!("/api/files?as_is=1&name={}", enc(name)), bytes).await;
        assert_eq!(g.status, 201, "{}", g.json);
        g.json["id"].as_str().unwrap().to_string()
    }
    async fn ask(&self, who: &str, more: &str) -> Got {
        self.send(who, "POST", &format!("/api/new?{more}"), vec![]).await
    }
    async fn save_as(&self, who: &str, id: &str, name: &str, token: &str) -> Got {
        self.ask(who, &format!("kind=doc&name={}&template=file:{id}&as=template&token=tpl-{token}", enc(name))).await
    }
    async fn use_it(&self, who: &str, id: &str, name: &str, token: &str) -> Got {
        self.ask(who, &format!("kind=doc&name={}&template=file:{id}&token=tpl-{token}", enc(name))).await
    }
    async fn bytes(&self, who: &str, id: &str) -> Vec<u8> {
        let g = self.send(who, "GET", &format!("/api/files/{id}"), vec![]).await;
        assert_eq!(g.status, 200, "{}", g.json);
        g.bytes
    }
    async fn share(&self, who: &str, id: &str, with: &str, role: &str) {
        let g = post(&self.app, &self.ip, &format!("/api/files/{id}/sharing"), who, json!({"people": {with: role}})).await;
        assert_eq!(g.status, 200, "{}", g.json);
    }
    /// How many files `who`'s list shows in their own folder.
    async fn count(&self, who: &str, home: &str) -> usize {
        let l = self.send(who, "GET", "/api/files", vec![]).await.json;
        l["files"].as_array().unwrap().iter().filter(|f| f["folder"] == home).count()
    }
    async fn external(&self, who: &str, id: &str) -> bool {
        self.send(who, "GET", &format!("/api/files/{id}/external"), vec![]).await.json["allowed"].as_bool().unwrap()
    }
}

fn id_of(g: &Got) -> String {
    assert_eq!(g.status, 201, "{}", g.json);
    g.json["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_template_and_a_document_from_it_leave_the_source_alone() {
    let w = world().await;
    let src = w.upload(&w.ann, "Letter.docx", file(&[])).await;
    w.share(&w.ann, &src, "bob", "view").await;
    let look = async || {
        let s = w.send(&w.ann, "GET", &format!("/api/files/{src}/sharing"), vec![]).await.json;
        let v = w.send(&w.ann, "GET", &format!("/api/files/{src}/versions"), vec![]).await.json;
        let g = w.send(&w.ann, "GET", &format!("/api/files/{src}"), vec![]).await;
        (s["people"].clone(), v, g.headers.get("etag").cloned(), g.bytes)
    };
    let before = look().await;
    let t = w.save_as(&w.ann, &src, "Club letter", "keep-1").await;
    let tid = id_of(&t);
    assert_eq!((t.json["name"].as_str(), t.json["folder"].as_str()), (Some("Club letter.dotx"), Some("ann")), "{}", t.json);
    let d = w.use_it(&w.ann, &tid, "To Bob", "keep-2").await;
    let did = id_of(&d);
    assert_eq!(d.json["name"], "To Bob.docx");
    assert_eq!(look().await, before, "the document saved as a template: same bytes, version and people");
    // Both hold the text without the comments, in the name of the person who made them.
    for id in [&tid, &did] {
        let b = w.bytes(&w.ann, id).await;
        assert!(part(&b, "word/document.xml").contains("world") && !part(&b, "word/document.xml").contains("comment"));
        assert!(part(&b, "docProps/core.xml").contains("Ann Lee") && !part(&b, "docProps/core.xml").contains("Old"));
    }
    // It is its own file: nobody the source is shared with gets the template.
    assert_eq!(
        w.send(&w.bob, "GET", &format!("/api/files/{tid}"), vec![]).await.status,
        w.send(&w.bob, "GET", "/api/files/0123456789abcdef", vec![]).await.status
    );
}

#[tokio::test]
async fn the_same_token_twice_is_one_file_and_a_taken_name_gets_a_number() {
    let w = world().await;
    let src = w.upload(&w.ann, "Letter.docx", file(&[])).await;
    let (a, b) = tokio::join!(w.save_as(&w.ann, &src, "Club", "twice"), w.save_as(&w.ann, &src, "Club", "twice"));
    assert_eq!((id_of(&a), a.json), (id_of(&b), b.json));
    assert_eq!(w.count(&w.ann, "ann").await, 2);
    assert_eq!(w.save_as(&w.ann, &src, "Club", "twice-2").await.json["name"], "Club (2).dotx");
}

#[tokio::test]
async fn only_somebody_who_can_see_the_template_can_use_it() {
    let w = world().await;
    let tid = id_of(&w.save_as(&w.ann, &w.upload(&w.ann, "Letter.docx", file(&[])).await, "Club", "see-1").await);
    let made_up = w.use_it(&w.bob, "0123456789abcdef", "Mine", "see-2").await;
    assert_eq!(made_up.status, 404, "{}", made_up.json);
    let same = |g: &Got, what: &str| assert_eq!((g.status, &g.bytes), (made_up.status, &made_up.bytes), "{what}");
    same(&w.use_it(&w.bob, &tid, "Mine", "see-3").await, "not shared");
    same(&w.save_as(&w.bob, &tid, "Mine", "see-3b").await, "not shared, as a template");
    w.share(&w.ann, &tid, "bob", "view").await;
    let g = w.use_it(&w.bob, &tid, "Mine", "see-3").await;
    let mine = id_of(&g);
    assert_eq!(g.json["folder"], "bob", "somebody who may only view it uses it, and the new file is theirs");
    assert!(part(&w.bytes(&w.bob, &mine).await, "docProps/core.xml").contains("Bob Ray"));
    // The share ends before Create is pressed.
    let end = post(&w.app, &w.ip, &format!("/api/files/{tid}/sharing"), &w.ann, json!({"people": {"bob": "remove"}})).await;
    assert_eq!(end.status, 200, "{}", end.json);
    same(&w.use_it(&w.bob, &tid, "Mine", "see-4").await, "no longer shared");
    // In the Bin: also for its owner, and for the server's owner.
    assert!(w.send(&w.ann, "DELETE", &format!("/api/files/{tid}"), vec![]).await.status < 300);
    same(&w.use_it(&w.ann, &tid, "Mine", "see-5").await, "binned");
    same(&w.use_it(&w.boss, &tid, "Mine", "see-6").await, "binned, the server's owner");
    assert_eq!(w.count(&w.bob, "bob").await, 1);
}

#[tokio::test]
async fn a_folder_one_may_only_view_takes_no_template() {
    let w = world().await;
    assert!(w.send(&w.ann, "POST", "/api/folders?path=ann&name=Team", vec![]).await.status < 300);
    let g = post(&w.app, &w.ip, "/api/folders/sharing?path=ann%2FTeam", &w.ann, json!({"people": {"bob": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let src = w.upload(&w.bob, "Letter.docx", file(&[])).await;
    let g = w.ask(&w.bob, &format!("kind=doc&name=X&template=file:{src}&as=template&folder=ann%2FTeam&token=tpl-folder")).await;
    assert_eq!((g.status, g.json["error"].as_str()), (403, Some("You can only view “Team”.")), "{}", g.json);
}

#[tokio::test]
async fn a_refusal_makes_nothing_says_why_and_the_same_token_works_afterwards() {
    let w = world().await;
    let ins = doc(r#"<w:p><w:ins w:id="1" w:author="Bob"><w:r><w:t>x</w:t></w:r></w:ins></w:p>"#);
    let src = w.upload(&w.ann, "Letter.docx", file(&[("word/document.xml", &ins)])).await;
    let g = w.save_as(&w.ann, &src, "Club", "no-1").await;
    assert_eq!((g.status, g.json["error"].as_str()), (422, Some("Suggestions are still open. Accept or reject them, then save as template.")));
    let g = w.use_it(&w.ann, &src, "Club", "no-2").await;
    assert_eq!(g.json["error"], "This template has open suggestions. Settle them in the template first.");
    // Somebody who can't change the file can't settle them.
    w.share(&w.ann, &src, "bob", "comment").await;
    for g in [w.save_as(&w.bob, &src, "Club", "no-3").await, w.use_it(&w.bob, &src, "Club", "no-4").await] {
        assert!(g.json["error"].as_str().unwrap().ends_with("Ask someone who can change it to settle them."), "{}", g.json);
    }
    let signed = w.upload(&w.ann, "Signed.docx", file(&[("_xmlsignatures/sig1.xml", "<s/>")])).await;
    assert_eq!(w.save_as(&w.ann, &signed, "Club", "no-5").await.json["error"], "This file is signed, so it can't be a template.");
    let odd = w.upload(&w.ann, "Odd.docx", b"\xD0\xCF\x11\xE0 a password file".to_vec()).await;
    assert_eq!(w.save_as(&w.ann, &odd, "Club", "no-6").await.json["error"], "This file can't be a template: it has a password or is damaged.");
    let deep = crate::xmldoc::tests::deeper(&doc("<w:p/>"));
    let deep = w.upload(&w.ann, "Deep.docx", file(&[("word/document.xml", &deep)])).await;
    for g in [w.save_as(&w.ann, &deep, "Club", "no-7").await, w.use_it(&w.ann, &deep, "Club", "no-8").await] {
        assert_eq!(g.status, 422, "{}", g.json);
    }
    assert_eq!(w.count(&w.ann, "ann").await, 4, "only the four uploads");
    // The suggestions settled: the same window, the same token.
    let put = send(&w.app, &w.ip, "PUT", &format!("/api/files/{src}"), &w.ann, &[("if-match", "*")], file(&[])).await;
    let put = if put.status == 200 {
        put
    } else {
        let tag = w.send(&w.ann, "GET", &format!("/api/files/{src}"), vec![]).await.headers.get("etag").unwrap().to_str().unwrap().to_string();
        send(&w.app, &w.ip, "PUT", &format!("/api/files/{src}"), &w.ann, &[("if-match", &tag)], file(&[])).await
    };
    assert_eq!(put.status, 200, "{}", put.json);
    id_of(&w.save_as(&w.ann, &src, "Club", "no-1").await);
}

#[tokio::test]
async fn odd_asks_are_refused() {
    let w = world().await;
    let src = w.upload(&w.ann, "Letter.docx", file(&[])).await;
    let macros = w.upload(&w.ann, "Macros.docm", file(&[])).await;
    let text = w.upload(&w.ann, "Notes.txt", b"hello".to_vec()).await;
    for (what, ask) in [
        ("a sheet from a document", format!("kind=sheet&template=file:{src}")),
        ("slides as a template", format!("kind=slides&template=file:{src}&as=template")),
        ("a notebook", format!("kind=notes&template=file:{src}")),
        ("a template of nothing", "kind=doc&as=template".to_string()),
        ("a built-in one as a template", "kind=doc&template=cv&as=template".to_string()),
        ("as something else", format!("kind=doc&template=file:{src}&as=copy")),
        ("a macro file", format!("kind=doc&template=file:{macros}&as=template")),
        ("not a document", format!("kind=doc&template=file:{text}&as=template")),
    ] {
        let g = w.ask(&w.ann, &format!("{ask}&name=X&token=tpl-odd")).await;
        assert_eq!(g.status, 400, "{what}: {}", g.json);
    }
    assert_eq!(w.count(&w.ann, "ann").await, 3);
}

/// Unknown is not "gone": a file that is being moved, or can't be read just now, is "try again".
#[tokio::test]
async fn a_source_that_is_moving_or_unreadable_says_try_again() {
    let w = world().await;
    let src = w.upload(&w.ann, "Letter.docx", file(&[])).await;
    let rec = w.app.store.meta().join("transfers.json");
    std::fs::write(&rec, json!({"aa": {"kind": "move", "src": "ann/Letter.docx", "target": "bob/Letter.docx", "state": "copying"}}).to_string())
        .unwrap();
    let g = w.save_as(&w.ann, &src, "Club", "busy-1").await;
    assert_eq!((g.status, g.json["error"].as_str()), (409, Some(super::TRY_AGAIN)), "{}", g.json);
    let out = w.save_as(&w.bob, &src, "Club", "busy-2").await;
    assert_eq!(out.status, 404, "somebody who can't see it learns nothing: {}", out.json);
    std::fs::remove_file(&rec).unwrap();
    let ann = crate::auth::users(&w.app.store).into_iter().find(|u| u.username == "ann");
    crate::store::fail_next_read(&w.app.store.full("ann/Letter.docx"));
    let r = super::source(&w.app, ann.as_ref(), &src).err().expect("refused");
    assert_eq!(r.status().as_u16(), 409, "the NAS did not answer");
    assert!(super::source(&w.app, ann.as_ref(), &src).is_ok(), "and now it does");
}

/// Test 3: content from the web in a file from outside stays blocked in the copies until somebody allows it.
#[tokio::test]
async fn outside_content_stays_as_it_was_for_each_person() {
    let w = world().await;
    let src = w.upload(&w.ann, "Letter.docx", file(&[])).await;
    assert!(!w.external(&w.ann, &src).await, "an upload is from outside");
    let t = id_of(&w.save_as(&w.ann, &src, "Club", "ext-1").await);
    let d = id_of(&w.use_it(&w.ann, &t, "New", "ext-2").await);
    assert_eq!((w.external(&w.ann, &t).await, w.external(&w.ann, &d).await), (false, false), "still blocked for the maker");
    w.share(&w.ann, &t, "bob", "view").await;
    let b = id_of(&w.use_it(&w.bob, &t, "Bob's", "ext-3").await);
    assert!(!w.external(&w.bob, &b).await, "and for Bob");
    // Ann allows it in the template: hers follow, Bob's don't.
    assert_eq!(post(&w.app, &w.ip, &format!("/api/files/{t}/external"), &w.ann, json!({"allow": true})).await.status, 200);
    let d = id_of(&w.use_it(&w.ann, &t, "New", "ext-4").await);
    let b = id_of(&w.use_it(&w.bob, &t, "Bob's", "ext-5").await);
    assert_eq!((w.external(&w.ann, &d).await, w.external(&w.bob, &b).await), (true, false));
}

/// Larger than 64 MB: refused before it is read, in words that name the limit.
#[tokio::test]
async fn a_file_over_the_limit_is_refused_and_told_the_limit() {
    let w = world().await;
    let src = w.upload(&w.ann, "Letter.docx", file(&[])).await;
    // Only the size: nothing is written to the disk.
    let f = std::fs::OpenOptions::new().write(true).open(w.app.store.full("ann/Letter.docx")).unwrap();
    f.set_len(super::MAX_SOURCE + 1).unwrap();
    for g in [w.save_as(&w.ann, &src, "Club", "big-1").await, w.use_it(&w.ann, &src, "Club", "big-2").await] {
        assert_eq!((g.status, g.json["error"].as_str()), (413, Some("A template can't be larger than 64 MB.")), "{}", g.json);
    }
    assert_eq!(super::MAX_SOURCE, 64 << 20, "as the words say");
    assert_eq!(w.count(&w.ann, "ann").await, 1);
}

/// One copy at a time: the next one waits, makes nothing meanwhile, and is then made.
#[tokio::test]
async fn copies_are_made_one_at_a_time() {
    let w = world().await;
    let src = w.upload(&w.ann, "Letter.docx", file(&[])).await;
    let turn = super::TURN.clone().acquire_owned().await.unwrap();
    let mut second = Box::pin(w.save_as(&w.ann, &src, "Club", "turn-1"));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(500), &mut second).await.is_err(), "it did not wait");
    assert_eq!(w.count(&w.ann, "ann").await, 1);
    drop(turn);
    id_of(&second.await);
}
