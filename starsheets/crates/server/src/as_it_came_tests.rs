//! Card 499 slice 00: Docs drops some of Word's tracked changes (rows, cells, styles) when it
//! saves. So its first save over a Word file from outside keeps the file as a version named
//! "As it came", which is never thinned out, also when that file replaced one with a history.
//! Not for what Docs wrote: the file itself says who did (`docProps/app.xml`).

use serde_json::{Value, json};

use crate::tests::{cookie_of, owned, post, send};
use crate::{Shared, auth};

const CAME: &str = "As it came";

/// A `.docx` saying `text` with a tracked row, and this `docProps/app.xml` (none when empty).
fn file(text: &str, app: &str) -> Vec<u8> {
    use std::io::Write;
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
    let row = r#"<w:tr><w:trPr><w:ins w:id="1" w:author="Tutor"/></w:trPr><w:tc><w:p/></w:tc></w:tr>"#;
    let doc = format!("<w:document {NS}><w:body><w:p><w:r><w:t>{text}</w:t></w:r></w:p><w:tbl>{row}</w:tbl></w:body></w:document>");
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, words) in [("word/document.xml", doc.as_str()), ("docProps/app.xml", app)] {
        if !words.is_empty() {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(words.as_bytes()).unwrap();
        }
    }
    z.finish().unwrap().into_inner()
}

/// The part of a file that says which program wrote it.
fn app(program: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Template>Normal.dotm</Template><Application>{program}</Application></Properties>"#
    )
}

/// A file as Word saves it.
fn word(text: &str) -> Vec<u8> {
    file(text, &app("Microsoft Office Word"))
}

/// A file as Docs saves it.
fn docs(text: &str) -> Vec<u8> {
    file(text, &app("WordCraft"))
}

struct Desk {
    app: Shared,
    ip: String,
    boss: String,
}

impl Desk {
    async fn new() -> Self {
        let (app, ip, boss) = owned().await;
        Desk { app, ip, boss }
    }

    async fn upload(&self, name: &str, body: &[u8]) -> String {
        let g = send(&self.app, &self.ip, "POST", &format!("/api/files?name={name}&as_is=1"), &self.boss, &[], body.to_vec()).await;
        assert_eq!(g.status, 201, "{}", g.json);
        g.json["id"].as_str().unwrap().to_string()
    }

    async fn post(&self, uri: &str, body: &[u8]) -> Value {
        let g = send(&self.app, &self.ip, "POST", uri, &self.boss, &[], body.to_vec()).await;
        assert!(g.status == 200 || g.status == 201, "{uri}: {} {}", g.status, g.json);
        g.json
    }

    async fn save(&self, who: &str, id: &str, body: &[u8]) -> u16 {
        send(&self.app, &self.ip, "PUT", &format!("/api/files/{id}"), who, &[("if-match", "*")], body.to_vec()).await.status
    }

    /// The names of the earlier versions, oldest first.
    async fn names(&self, id: &str) -> Vec<String> {
        let h = send(&self.app, &self.ip, "GET", &format!("/api/files/{id}/history"), &self.boss, &[], vec![]).await;
        assert_eq!(h.status, 200, "{}", h.json);
        h.json["versions"].as_array().unwrap().iter().rev().map(|v| v["name"].as_str().unwrap().to_string()).collect()
    }

    /// What the versions named [`CAME`] hold, oldest first.
    async fn named(&self, id: &str) -> Vec<Vec<u8>> {
        let h = send(&self.app, &self.ip, "GET", &format!("/api/files/{id}/history"), &self.boss, &[], vec![]).await;
        let mut out = Vec::new();
        for v in h.json["versions"].as_array().unwrap().iter().rev().filter(|v| v["name"] == CAME) {
            let uri = format!("/api/files/{id}/versions/{}", v["v"].as_str().unwrap());
            out.push(send(&self.app, &self.ip, "GET", &uri, &self.boss, &[], vec![]).await.bytes);
        }
        out
    }

    fn folder(&self, id: &str) -> std::path::PathBuf {
        self.app.store.meta().join("versions").join(id)
    }

    /// Every kept version saved `days` ago, as far as [`crate::store`]'s thinning knows.
    fn age(&self, id: &str, days: i64) {
        let f = self.folder(id).join("versions.json");
        let mut meta: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        for e in meta.as_object_mut().unwrap().values_mut().filter(|e| e.is_object()) {
            let t = e["saved"].as_i64().unwrap_or(0) - days * 86_400;
            e["saved"] = json!(t);
        }
        std::fs::write(&f, serde_json::to_vec(&meta).unwrap()).unwrap();
    }
}

#[tokio::test]
async fn the_first_save_of_a_word_file_from_outside_keeps_it_as_it_came() {
    let d = Desk::new().await;
    for name in ["Essay.docx", "Macro.DOCM", "Form.dotx", "Form2.dotm"] {
        let id = d.upload(name, &word("tutor")).await;
        assert_eq!(d.names(&id).await, Vec::<String>::new(), "nothing kept before a save");
        for i in 0..3 {
            assert_eq!(d.save(&d.boss, &id, &docs(&format!("save {i}"))).await, 200);
        }
        assert_eq!(d.names(&id).await, [CAME, "", ""], "{name}: the first only");
        // Ten days on, the unnamed ones of one day are thinned to one; the original stays.
        d.age(&id, 10);
        assert_eq!(d.save(&d.boss, &id, &docs("later")).await, 200);
        let names = d.names(&id).await;
        assert_eq!((names[0].as_str(), names.len()), (CAME, 3), "{names:?}");
        let h = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/history"), &d.boss, &[], vec![]).await;
        let v = h.json["versions"].as_array().unwrap().last().unwrap()["v"].as_str().unwrap().to_string();
        let got = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/versions/{v}"), &d.boss, &[], vec![]).await;
        assert_eq!(got.bytes, word("tutor"), "byte for byte");
    }
}

/// Blank documents, templates and the `.docx` Docs writes from a `.doc` are Docs' own.
#[tokio::test]
async fn a_document_made_here_gets_no_such_version() {
    let d = Desk::new().await;
    let mut ids = Vec::new();
    for lang in ["en-GB", "en-US"] {
        let r =
            post(&d.app, &d.ip, "/api/me/settings", &d.boss, json!({"changes": {"spell": {"v": {"on": true, "lang": lang, "grammar": true}}}})).await;
        assert_eq!(r.status, 200, "{}", r.json);
        for t in ["", "letter", "cv", "meeting-notes", "report"] {
            ids.push(d.post(&format!("/api/new?kind=doc&name=Plan&template={t}&token={lang}{t}"), b"").await["id"].clone());
        }
        ids.push(d.post("/api/templates/letter", b"").await["id"].clone());
    }
    let old = d.upload("Old.rtf", b"{\\rtf1 Hello}").await;
    ids.push(d.post(&format!("/api/files/{old}/docx"), &docs("Hello")).await["id"].clone());
    for id in &ids {
        let id = id.as_str().unwrap();
        assert_eq!(d.save(&d.boss, id, &docs("typed")).await, 200);
        assert_eq!(d.names(id).await, [""], "kept as before, without the name");
    }
    // One replaced in its folder before its first save (a synced folder): from outside after all.
    let g = d.post(&format!("/api/files/{old}/docx?name=Swapped"), &docs("Hello")).await;
    let at = d.app.store.root.join(g["folder"].as_str().unwrap()).join("Swapped.docx");
    std::fs::write(&at, word("swapped")).unwrap();
    let id = g["id"].as_str().unwrap();
    assert_eq!(d.save(&d.boss, id, &docs("typed")).await, 200);
    assert_eq!(d.names(id).await, [CAME]);
    // Control: one from Word.
    let id = d.upload("Plan.docx", &word("tutor")).await;
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
    assert_eq!(d.names(&id).await, [CAME]);
}

/// A blank document or template handed out before card 499 (the American blank one: before card 631),
/// and not saved since, is ours as well.
#[tokio::test]
async fn an_untouched_document_made_before_is_ours() {
    let d = Desk::new().await;
    let before: [&[u8]; 5] = [
        include_bytes!("testdata/before-499-blank-document.docx"),
        include_bytes!("testdata/before-499-letter.docx"),
        include_bytes!("testdata/before-499-cv.docx"),
        include_bytes!("testdata/before-499-meeting-notes.docx"),
        include_bytes!("testdata/before-631-blank-document-us.docx"),
    ];
    for (i, file) in before.into_iter().enumerate() {
        let id = d.upload(&format!("Old{i}.docx"), file).await;
        assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
        assert_eq!(d.names(&id).await, [""], "file {i}");
        // Control: one byte more and it is somebody's file.
        let id = d.upload(&format!("Other{i}.docx"), &[file, b"x"].concat()).await;
        assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
        assert_eq!(d.names(&id).await, [CAME], "file {i}");
    }
}

/// A copy holds what came from outside, so its own first save keeps that too.
#[tokio::test]
async fn a_copy_of_a_word_file_is_kept_as_it_came_too() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &word("tutor")).await;
    let copy = d.post(&format!("/api/files/{id}/copy"), b"").await["id"].as_str().unwrap().to_string();
    assert_eq!(d.save(&d.boss, &copy, &docs("typed")).await, 200);
    assert_eq!((d.names(&copy).await, d.names(&id).await), (vec![CAME.to_string()], vec![]));
}

/// A tutor's file put over an essay written here, which has a history: uploaded as a new version, or
/// changed in its folder. What Docs then saves over is kept by name, once for each such file.
#[tokio::test]
async fn a_word_file_put_over_an_essay_with_a_history_is_kept_as_it_came() {
    let d = Desk::new().await;
    let g = d.post("/api/new?kind=doc&name=Essay&token=essay", b"").await;
    let id = g["id"].as_str().unwrap();
    for i in 0..2 {
        assert_eq!(d.save(&d.boss, id, &docs(&format!("essay {i}"))).await, 200);
    }
    assert_eq!(d.names(id).await, ["", ""]);
    // Uploaded three times (the wrong one first, the right one twice): Docs has saved over none.
    for t in ["first", "second", "second"] {
        assert_eq!(d.save(&d.boss, id, &word(t)).await, 200);
    }
    assert_eq!(d.named(id).await, Vec::<Vec<u8>>::new(), "Docs saved over none of them yet");
    for t in ["typed", "typed more"] {
        assert_eq!(d.save(&d.boss, id, &docs(t)).await, 200);
    }
    assert_eq!(d.named(id).await, [word("second")]);
    // The same through the folder.
    let at = d.app.store.root.join(g["folder"].as_str().unwrap()).join("Essay.docx");
    assert!(at.is_file());
    std::fs::write(&at, word("synced")).unwrap();
    for t in ["typed", "typed more"] {
        assert_eq!(d.save(&d.boss, id, &docs(t)).await, 200);
    }
    assert_eq!(d.named(id).await, [word("second"), word("synced")]);
}

/// Her own version put back over the tutor's file: Docs' writing takes its place, so it is kept too.
#[tokio::test]
async fn a_word_file_an_older_version_replaces_is_kept_as_it_came() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &docs("essay")).await;
    assert_eq!(d.save(&d.boss, &id, &word("tutor")).await, 200);
    let v = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/versions"), &d.boss, &[], vec![]).await.json[0]["v"].as_str().unwrap().to_string();
    d.post(&format!("/api/files/{id}/versions/{v}/restore"), b"").await;
    assert_eq!(d.names(&id).await, ["", CAME]);
    assert_eq!(d.named(&id).await, [word("tutor")]);
}

/// Put back and typed in again: those bytes are kept by name already.
#[tokio::test]
async fn the_original_put_back_is_not_named_twice() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &word("tutor")).await;
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
    let v = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/versions"), &d.boss, &[], vec![]).await.json[0]["v"].as_str().unwrap().to_string();
    d.post(&format!("/api/files/{id}/versions/{v}/restore"), b"").await;
    assert_eq!(d.save(&d.boss, &id, &docs("again")).await, 200);
    assert_eq!(d.names(&id).await, [CAME, "", ""]);
    // Another file from Word of the same length is not those bytes.
    let other = word("tuTor");
    assert_eq!(other.len(), word("tutor").len());
    assert_eq!(d.save(&d.boss, &id, &other).await, 200);
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
    assert_eq!(d.named(&id).await, [word("tutor"), other]);
}

/// What Docs wrote never gets the name, whatever number it has: a conflicted copy, a copy, files
/// Docs saved a month ago.
#[tokio::test]
async fn what_docs_wrote_gets_no_such_version() {
    let d = Desk::new().await;
    let id =
        d.post("/api/files?name=Essay (conflicted copy).docx".replace(' ', "%20").as_str(), &docs("mine")).await["id"].as_str().unwrap().to_string();
    let copy = d.post(&format!("/api/files/{id}/copy"), b"").await["id"].as_str().unwrap().to_string();
    let s = d.upload("S.docx", include_bytes!("testdata/wordcraft-s.docx")).await;
    let u = d.upload("U.docx", include_bytes!("testdata/wordcraft-u.docx")).await;
    for id in [id, copy, s, u] {
        assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
        assert_eq!(d.names(&id).await, [""]);
    }
}

/// A file that doesn't say who wrote it, says so unreadably, or only seems to say Docs did.
#[tokio::test]
async fn not_known_to_be_docs_own_is_from_outside() {
    let d = Desk::new().await;
    let far = format!("<Properties><!--{}--><Application>WordCraft</Application></Properties>", " ".repeat(1 << 20));
    let mut cut = docs("cut");
    cut.truncate(cut.len() / 2);
    let odd = [
        file("none", ""),
        file("other", &app("WordCraft 2")),
        file("words", "<Properties><Company>&lt;Application&gt;WordCraft</Company></Properties>"),
        file("far", &far),
        cut,
        b"not a zip".to_vec(),
    ];
    for (i, body) in odd.into_iter().enumerate() {
        let id = d.upload(&format!("Odd{i}.docx"), &body).await;
        assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
        assert_eq!(d.named(&id).await, [body], "file {i}");
    }
}

/// The original could not be kept: the save is refused and the file stays as it is.
#[tokio::test]
async fn a_failed_copy_refuses_the_save() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &word("tutor")).await;
    // Something in the way of the half copy.
    std::fs::create_dir_all(d.folder(&id).join(".as-it-came.tmp/x")).unwrap();
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await / 100, 5);
    let got = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}"), &d.boss, &[], vec![]).await;
    assert_eq!(got.bytes, word("tutor"));
    std::fs::remove_dir_all(d.folder(&id).join(".as-it-came.tmp")).unwrap();
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
    assert_eq!(d.named(&id).await, [word("tutor")]);
}

/// Only a file that is gone or empty has nothing to keep; one that can't be looked at is an error.
#[tokio::test]
async fn a_file_that_cant_be_looked_at_is_not_nothing_to_keep() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &word("tutor")).await;
    let root = &d.app.store.root;
    std::fs::write(root.join("empty.docx"), b"").unwrap();
    std::fs::write(root.join("plain"), b"x").unwrap();
    d.app.store.keep_version(&id, &root.join("empty.docx")).unwrap();
    d.app.store.keep_version(&id, &root.join("gone.docx")).unwrap();
    assert!(d.app.store.keep_version(&id, &root.join("plain/under.docx")).is_err(), "not a folder: neither gone nor empty");
    assert_eq!(d.names(&id).await, Vec::<String>::new());
}

/// Only Word files: nothing else loses tracked changes at a save here.
#[tokio::test]
async fn other_files_keep_their_history_as_before() {
    let d = Desk::new().await;
    for name in ["Sums.xlsx", "Talk.pptx", "Text.odt", "Notes.txt"] {
        let id = d.upload(name, &word("tutor")).await;
        assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
        assert_eq!(d.names(&id).await, [""], "{name}");
    }
}

/// A name the person gave the file before its first save is theirs: it stays, and keeps the
/// version just as well.
#[tokio::test]
async fn a_name_given_before_the_first_save_stays() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &word("tutor")).await;
    d.post(&format!("/api/files/{id}/versions/current/name?name=From%20Lucy"), b"").await;
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
    assert_eq!(d.names(&id).await, ["From Lucy"]);
}

/// Who saves first makes no difference: an editor of a shared file, who has their own rights to
/// it only through the share. A viewer's save is refused and keeps nothing.
#[tokio::test]
async fn the_first_save_of_someone_it_is_shared_with_keeps_it_too() {
    let d = Desk::new().await;
    for n in ["ed", "vic"] {
        let pw = format!("{n}password");
        assert_eq!(post(&d.app, &d.ip, "/api/users", &d.boss, json!({"username": n, "name": n, "password": pw})).await.status, 200);
    }
    let ed = cookie_of(&post(&d.app, &d.ip, "/api/login", "", json!({"username": "ed", "password": "edpassword"})).await);
    let vic = cookie_of(&post(&d.app, &d.ip, "/api/login", "", json!({"username": "vic", "password": "vicpassword"})).await);
    let id = d.upload("Essay.docx", &word("tutor")).await;
    let g = post(&d.app, &d.ip, &format!("/api/files/{id}/sharing"), &d.boss, json!({"people": {"ed": "edit", "vic": "view"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_eq!(d.save(&vic, &id, b"no").await, 403);
    assert_eq!(d.names(&id).await, Vec::<String>::new(), "a refused save keeps nothing");
    assert_eq!(d.save(&ed, &id, &docs("typed")).await, 200);
    assert_eq!(d.names(&id).await, [CAME]);
    let owner = auth::users(&d.app.store).into_iter().find(|u| u.owner).unwrap().username;
    let h = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/history"), &d.boss, &[], vec![]).await;
    assert_eq!(h.json["versions"][0]["author"], owner.as_str(), "who brought it, not who saved over it");
}

/// A `.docx` saying "Hello world", with a comment on it when `comment` says something.
fn letter(comment: &str) -> Vec<u8> {
    use std::io::Write;
    const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
    let (start, end) = if comment.is_empty() {
        ("", "")
    } else {
        (r#"<w:commentRangeStart w:id="0"/>"#, r#"<w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r>"#)
    };
    let body = format!("<w:document {NS}><w:body><w:p>{start}<w:r><w:t>Hello world</w:t></w:r>{end}</w:p></w:body></w:document>");
    let mut parts = vec![
        ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string()),
        ("word/document.xml", body),
    ];
    if !comment.is_empty() {
        parts.push((
            "word/comments.xml",
            format!(r#"<w:comments {NS}><w:comment w:id="0" w:author="Me"><w:p><w:r><w:t>{comment}</w:t></w:r></w:p></w:comment></w:comments>"#),
        ));
    }
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in parts {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// A commenter's save may be the first one, and their role may not name versions. The server
/// does: the file is kept by name all the same.
#[tokio::test]
async fn a_commenters_first_save_keeps_the_file_as_it_came() {
    let d = Desk::new().await;
    let cass = crate::tests::fresh_user("cass");
    assert_eq!(post(&d.app, &d.ip, "/api/users", &d.boss, json!({"username": cass, "name": cass, "password": "casspassword"})).await.status, 200);
    let who = cookie_of(&post(&d.app, &d.ip, "/api/login", "", json!({"username": cass, "password": "casspassword"})).await);
    let id = d.upload("Letter.docx", &letter("")).await;
    let g = post(&d.app, &d.ip, &format!("/api/files/{id}/sharing"), &d.boss, json!({"people": {cass.as_str(): "comment"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let h = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/history"), &d.boss, &[], vec![]).await;
    let version = h.json["current"]["version"].as_str().unwrap().to_string();
    let g = send(&d.app, &d.ip, "PUT", &format!("/api/files/{id}"), &who, &[("if-match", &version)], letter("Nice")).await;
    assert_eq!(g.status, 200, "{}", g.json);
    assert_ne!(g.json["version"].as_str(), Some(version.as_str()), "the comment was saved");
    assert_eq!(d.names(&id).await, [CAME]);
    let v = d.post(&format!("/api/files/{id}/versions/current/name?name=x"), b"").await;
    assert_eq!(v["ok"], true, "the owner may name one");
    let v = send(&d.app, &d.ip, "POST", &format!("/api/files/{id}/versions/current/name?name=x"), &who, &[], vec![]).await;
    assert_eq!(v.status, 403, "a commenter may not");
}

/// A crash half-way through keeping the file (its half copy is not a version) or a save that
/// failed after it: the next save still has the file as it came, once.
#[tokio::test]
async fn a_half_kept_original_is_kept_whole_at_the_next_save() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &word("tutor")).await;
    std::fs::create_dir_all(d.folder(&id)).unwrap();
    std::fs::write(d.folder(&id).join(".as-it-came.tmp"), &word("tutor")[..5]).unwrap();
    std::fs::write(
        d.folder(&id).join("versions.json"),
        json!({"next": 2, "20260101-000000-0000.docx": {"n": 1, "name": CAME, "saved": 5}}).to_string(),
    )
    .unwrap();
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
    assert_eq!(d.names(&id).await, [CAME]);
    let v = std::fs::read_dir(d.folder(&id)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
    assert_eq!(v.iter().filter(|n| n.ends_with(".tmp")).count(), 0, "{v:?}");
    let kept = v.iter().find(|n| n.ends_with(".docx")).unwrap();
    assert_eq!(std::fs::read(d.folder(&id).join(kept)).unwrap(), word("tutor"));
}
