//! Card 499 slice 00: Docs drops some of Word's tracked changes (rows, cells, styles) when it
//! saves. So its first save over a Word file from outside keeps the file as a version named
//! "Original, as uploaded", which is never thinned out, also when that file replaced one with a history.
//! Not for what Docs wrote: the file itself says who did (`docProps/app.xml`).
//! Card 690: the same for every file Sheets, Docs and Slides save, not only Word's.

use serde_json::{Value, json};

use crate::tests::{cookie_of, owned, post, send};
use crate::{Shared, auth};

const CAME: &str = "Original, as uploaded";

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

    fn age(&self, id: &str, days: i64) {
        age(&self.folder(id), days);
    }

    /// A page's save: it names the version it opened, where [`Self::save`] is an upload over the file.
    async fn page_save(&self, id: &str, body: &[u8]) {
        let h = send(&self.app, &self.ip, "GET", &format!("/api/files/{id}/history"), &self.boss, &[], vec![]).await;
        let version = h.json["current"]["version"].as_str().unwrap().to_string();
        let g = send(&self.app, &self.ip, "PUT", &format!("/api/files/{id}"), &self.boss, &[("if-match", &version)], body.to_vec()).await;
        assert_eq!(g.status, 200, "{}", g.json);
    }

    /// What every earlier version holds, oldest first.
    async fn kept(&self, id: &str) -> Vec<Vec<u8>> {
        let h = send(&self.app, &self.ip, "GET", &format!("/api/files/{id}/versions"), &self.boss, &[], vec![]).await;
        let mut out = Vec::new();
        for v in h.json.as_array().unwrap().iter().rev() {
            let uri = format!("/api/files/{id}/versions/{}", v["v"].as_str().unwrap());
            out.push(send(&self.app, &self.ip, "GET", &uri, &self.boss, &[], vec![]).await.bytes);
        }
        out
    }

    async fn copy(&self, id: &str) -> String {
        self.post(&format!("/api/files/{id}/copy"), b"").await["id"].as_str().unwrap().to_string()
    }
}

/// Every version kept in `folder` was saved `days` ago, as far as [`crate::store`]'s thinning knows.
fn age(folder: &std::path::Path, days: i64) {
    let f = folder.join("versions.json");
    let mut meta: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    for e in meta.as_object_mut().unwrap().values_mut().filter(|e| e["saved"].is_i64()) {
        let t = e["saved"].as_i64().unwrap() - days * 86_400;
        e["saved"] = json!(t);
    }
    std::fs::write(&f, serde_json::to_vec(&meta).unwrap()).unwrap();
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
        d.page_save(id, &docs(&format!("essay {i}"))).await;
    }
    assert_eq!(d.names(id).await, ["", ""]);
    // Uploaded three times (the wrong one first, the right one twice): Docs has saved over none.
    for t in ["first", "second", "second"] {
        assert_eq!(d.save(&d.boss, id, &word(t)).await, 200);
    }
    assert_eq!(d.named(id).await, Vec::<Vec<u8>>::new(), "Docs saved over none of them yet");
    for t in ["typed", "typed more"] {
        d.page_save(id, &docs(t)).await;
    }
    assert_eq!(d.named(id).await, [word("second")]);
    // The same through the folder.
    let at = d.app.store.root.join(g["folder"].as_str().unwrap()).join("Essay.docx");
    assert!(at.is_file());
    std::fs::write(&at, word("synced")).unwrap();
    for t in ["typed", "typed more"] {
        d.page_save(id, &docs(t)).await;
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
    d.page_save(&id, &docs("again")).await;
    assert_eq!(d.names(&id).await, [CAME, "", ""]);
    // Another file from Word of the same length is not those bytes.
    let other = word("tuTor");
    assert_eq!(other.len(), word("tutor").len());
    assert_eq!(d.save(&d.boss, &id, &other).await, 200);
    d.page_save(&id, &docs("typed")).await;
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

/// The same when the person had given it a name: the name waits for the save that works.
#[tokio::test]
async fn a_failed_copy_leaves_the_name_given_before() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &word("tutor")).await;
    d.post(&format!("/api/files/{id}/versions/current/name?name=From%20Lucy"), b"").await;
    std::fs::create_dir_all(d.folder(&id).join(".as-it-came.tmp/x")).unwrap();
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await / 100, 5);
    std::fs::remove_dir_all(d.folder(&id).join(".as-it-came.tmp")).unwrap();
    assert_eq!(d.save(&d.boss, &id, &docs("typed")).await, 200);
    assert_eq!(d.names(&id).await, ["From Lucy"]);
}

/// An unnamed version appears whole or not at all too: a copy that fails leaves nothing cut off behind.
#[tokio::test]
async fn a_failed_copy_leaves_no_part_of_a_version() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &docs("one")).await;
    std::fs::create_dir_all(d.folder(&id).join(".as-it-came.tmp/x")).unwrap();
    assert_eq!(d.save(&d.boss, &id, &docs("two")).await / 100, 5);
    assert_eq!(d.names(&id).await, Vec::<String>::new());
    std::fs::remove_dir_all(d.folder(&id).join(".as-it-came.tmp")).unwrap();
    d.page_save(&id, &docs("two")).await;
    assert_eq!(d.kept(&id).await, [docs("one")]);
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

/// A file no app here edits keeps its history as before.
#[tokio::test]
async fn other_files_keep_their_history_as_before() {
    let d = Desk::new().await;
    for name in ["Notes.txt", "Scan.pdf", "Table.tsv"] {
        let id = d.upload(name, b"tutor").await;
        assert_eq!(d.save(&d.boss, &id, b"typed").await, 200);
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

/// A comment on a tutor's file that replaced an essay with a history: the tutor's file is kept, not the one
/// the server put the comment in (it still says Word wrote it).
#[tokio::test]
async fn a_comment_on_a_word_file_put_over_an_essay_keeps_the_file_as_it_came() {
    let d = Desk::new().await;
    let cass = crate::tests::fresh_user("cass");
    assert_eq!(post(&d.app, &d.ip, "/api/users", &d.boss, json!({"username": cass, "name": cass, "password": "casspassword"})).await.status, 200);
    let who = cookie_of(&post(&d.app, &d.ip, "/api/login", "", json!({"username": cass, "password": "casspassword"})).await);
    let id = d.upload("Letter.docx", &docs("essay")).await;
    d.page_save(&id, &docs("more")).await;
    assert_eq!(d.save(&d.boss, &id, &letter("")).await, 200);
    let g = post(&d.app, &d.ip, &format!("/api/files/{id}/sharing"), &d.boss, json!({"people": {cass.as_str(): "comment"}})).await;
    assert_eq!(g.status, 200, "{}", g.json);
    let h = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/history"), &d.boss, &[], vec![]).await;
    let mut version = h.json["current"]["version"].as_str().unwrap().to_string();
    // The second one makes no version of its own (it is within ten minutes).
    for comment in ["Nice", "Very nice"] {
        let g = send(&d.app, &d.ip, "PUT", &format!("/api/files/{id}"), &who, &[("if-match", &version)], letter(comment)).await;
        assert_eq!(g.status, 200, "{}", g.json);
        version = g.json["version"].as_str().unwrap().to_string();
    }
    for t in ["typed", "typed more"] {
        d.page_save(&id, &docs(t)).await;
    }
    assert_eq!(d.named(&id).await, [letter("")]);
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

/// The name earlier releases gave ("As it came") goes on working: that version stays, and what it holds isn't
/// named a second time.
#[tokio::test]
async fn a_version_with_the_earlier_name_stays() {
    let d = Desk::new().await;
    let id = d.upload("Essay.docx", &word("tutor")).await;
    d.page_save(&id, &docs("one")).await;
    let f = d.folder(&id).join("versions.json");
    let before = std::fs::read_to_string(&f).unwrap();
    assert_eq!(before.matches(CAME).count(), 1);
    std::fs::write(&f, before.replace(CAME, "As it came")).unwrap();
    for t in ["two", "three"] {
        d.age(&id, 9);
        d.page_save(&id, &docs(t)).await;
    }
    assert_eq!(d.save(&d.boss, &id, &word("tutor")).await, 200);
    d.page_save(&id, &docs("four")).await;
    let names: Vec<String> = d.names(&id).await.into_iter().filter(|n| !n.is_empty()).collect();
    assert_eq!(names, ["As it came"]);
    assert!(d.kept(&id).await.contains(&word("tutor")));
}

/// `zip` with `part` holding `words`, in place of the one it may have.
fn with_part(zip: &[u8], part: &str, words: &str) -> Vec<u8> {
    use std::io::Write;
    let mut from = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..from.len() {
        let f = from.by_index_raw(i).unwrap();
        if f.name() != part {
            z.raw_copy_file(f).unwrap();
        }
    }
    z.start_file(part, zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(words.as_bytes()).unwrap();
    z.finish().unwrap().into_inner()
}

/// A workbook with `text` in A1, as Sheets saves it.
fn sheets(text: &str) -> Vec<u8> {
    let mut s = gridcraft_engine::Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": text})).unwrap();
    gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, "a.xlsx").unwrap()
}

/// The same as Excel saves it.
fn excel(text: &str) -> Vec<u8> {
    with_part(&sheets(text), "docProps/app.xml", &app("Microsoft Excel"))
}

/// The stamp [`crate::store`] goes by, from Sheets' own writer: on a new workbook and on one opened from an
/// Excel or LibreOffice file. (Slides and Docs have the same test: own_tests.rs, own_format.rs.)
#[test]
fn every_saved_workbook_says_who_wrote_it() {
    let said = |file: &[u8]| {
        let mut text = String::new();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
        std::io::Read::read_to_string(&mut zip.by_name("docProps/app.xml").unwrap(), &mut text).unwrap();
        text
    };
    for name in ["a.xlsx", "a.xlsm"] {
        assert!(said(&sheets("new")).contains("<Application>GridCraft</Application>"));
        for other in ["Microsoft Excel", "LibreOffice/24.8.4.2$Linux_X86_64 LibreOffice_project/480"] {
            let from = with_part(&sheets("tutor"), "docProps/app.xml", &app(other));
            assert!(said(&from).contains(other));
            let (wb, _) = gridcraft_engine::io::open_bytes(name, &from).unwrap();
            let again = said(&gridcraft_engine::io::save_bytes(&wb, name).unwrap());
            assert!(again.contains("<Application>GridCraft</Application>") && !again.contains(other), "{name}, from {other}: {again}");
        }
    }
}

/// A presentation by `program`.
fn slides(text: &str, program: &str) -> Vec<u8> {
    let deck = with_part(starbase_templates::blank(starbase_templates::Kind::Presentation), "docProps/app.xml", &app(program));
    with_part(&deck, "docProps/custom.xml", text)
}

/// An OpenDocument text by `program`.
fn odt(text: &str, program: &str) -> Vec<u8> {
    let made = with_part(&file(text, ""), "content.xml", text);
    with_part(
        &made,
        "meta.xml",
        &format!("<office:document-meta><office:meta><meta:generator>{program}</meta:generator></office:meta></office:document-meta>"),
    )
}

/// A file from outside called `name`, and what the app that opens it writes.
fn both(name: &str) -> (Vec<u8>, impl Fn(&str) -> Vec<u8>) {
    let ext = name.rsplit_once('.').unwrap().1.to_lowercase();
    let from = match ext.as_str() {
        "xlsx" | "xlsm" => excel("tutor"),
        "pptx" | "potx" | "ppsx" => slides("tutor", "Microsoft Office PowerPoint"),
        "odt" => odt("tutor", "LibreOffice/24.8.4.2$Linux_X86_64 LibreOffice_project/480"),
        _ => b"who,what\ntutor,1\n".to_vec(),
    };
    let ours = move |t: &str| match ext.as_str() {
        "xlsx" | "xlsm" => sheets(t),
        "pptx" | "potx" | "ppsx" => slides(t, "DeckCraft"),
        "odt" => odt(t, "WordCraft"),
        _ => format!("who,what\n{t},2\n").into_bytes(),
    };
    (from, ours)
}

const KINDS: [&str; 7] = ["Sums.xlsx", "Macros.XLSM", "Talk.pptx", "Theme.potx", "Show.ppsx", "Text.odt", "List.csv"];

/// Card 690: whatever the kind, the first bytes are there for good. They were gone a day after the first
/// edits: the hour's later save took their place.
#[tokio::test]
async fn a_file_from_outside_is_kept_as_it_came_whatever_its_kind() {
    let d = Desk::new().await;
    for name in KINDS {
        let (from, ours) = both(name);
        let id = d.upload(name, &from).await;
        for t in ["one", "two"] {
            d.page_save(&id, &ours(t)).await;
        }
        d.age(&id, 2);
        d.page_save(&id, &ours("three")).await;
        assert!(d.kept(&id).await.contains(&from), "{name}: the first bytes are gone");
        assert_eq!(d.named(&id).await, [from], "{name}: once, by its name");
    }
}

/// The same through Sheets' room, which writes the file itself.
#[test]
fn a_spreadsheet_edited_in_its_room_is_kept_as_it_came() {
    use crate::live::tests::{app_named, edit, join, leave, take_applied, wait_until};
    for name in ["Sums.xlsx", "List.csv"] {
        let (from, _) = both(name);
        let (app, id, dir) = app_named(false, name);
        let at = dir.join(name);
        std::fs::write(&at, &from).unwrap();
        let folder = app.store.meta().join("versions").join(&id);
        for (i, t) in ["one", "two", "three"].into_iter().enumerate() {
            if i == 2 {
                // The room writes the file and notes it as ours under one hold of the store lock; the file is
                // changed a moment before the note. Taken here, this waits for the note, and is not between.
                let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                age(&folder, 2);
            }
            let before = std::fs::read(&at).unwrap();
            let mut tab = join(&app, &id, t);
            edit(&app, &id, &mut tab, "cell.set", json!({"cell": "B9", "input": t}));
            take_applied(&mut tab);
            leave(&app, &id, t);
            wait_until(|| std::fs::read(&at).unwrap() != before);
            assert_ne!(std::fs::read(&at).unwrap(), before, "{name}: not saved");
        }
        let end = app.rooms.stop(&app, std::time::Duration::from_secs(60));
        assert_eq!((end.copied, end.lost, end.late), (0, 0, 0), "{end:?}");
        let meta: Value = serde_json::from_slice(&std::fs::read(folder.join("versions.json")).unwrap()).unwrap();
        let named: Vec<_> =
            meta.as_object().unwrap().iter().filter(|(_, e)| e["name"] == CAME).map(|(v, _)| std::fs::read(folder.join(v)).unwrap()).collect();
        assert_eq!(named, [from], "{name}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// New spreadsheets, presentations and what is made from a template are ours, and so is what an app
/// wrote, also under another name or before this rule was there.
#[tokio::test]
async fn a_sheet_or_deck_made_here_gets_no_such_version() {
    let d = Desk::new().await;
    let mut ids = Vec::new();
    for (kind, name, templates) in [("sheet", "a.xlsx", &["", "monthly-budget", "todo-tracker"][..]), ("slides", "a.pptx", &["", "plain-deck"])] {
        for t in templates {
            let g = d.post(&format!("/api/new?kind={kind}&name=Plan&template={t}&token={kind}{t}"), b"").await;
            ids.push((g["id"].as_str().unwrap().to_string(), name));
        }
    }
    for name in ["Copy.xlsx", "Copy.pptx", "Copy.odt"] {
        ids.push((d.upload(name, &both(name).1("saved here")).await, name));
    }
    for (id, name) in ids {
        let copy = d.copy(&id).await;
        for id in [id, copy] {
            d.page_save(&id, &both(name).1("typed")).await;
            assert_eq!(d.names(&id).await, [""], "{name}: kept as before, without the name");
        }
    }
}

/// Uploaded and edited before this rule: what is left of its history gets no false name.
#[tokio::test]
async fn a_file_edited_before_gets_no_false_name() {
    let d = Desk::new().await;
    for name in KINDS {
        let (_, ours) = both(name);
        let id = d.upload(name, &ours("edited before")).await;
        std::fs::create_dir_all(d.folder(&id)).unwrap();
        let v = format!("20260101-000000-0000.{}", name.rsplit_once('.').unwrap().1.to_lowercase());
        std::fs::write(d.folder(&id).join(&v), ours("older")).unwrap();
        std::fs::write(d.folder(&id).join("versions.json"), json!({"next": 2, v: {"n": 1, "saved": 5}}).to_string()).unwrap();
        for t in ["one", "two"] {
            d.page_save(&id, &ours(t)).await;
        }
        assert_eq!(d.named(&id).await, Vec::<Vec<u8>>::new(), "{name}");
    }
}

/// Text can't say who wrote it, so what Starbase wrote last is noted. A list replaced in its folder (a synced
/// one) is from outside; so is an untouched copy of one.
#[tokio::test]
async fn a_list_replaced_in_its_folder_is_kept_as_it_came() {
    let d = Desk::new().await;
    let (from, ours) = both("List.csv");
    let id = d.upload("List.csv", &from).await;
    let copy = d.copy(&id).await;
    let at = d.app.store.full(&d.app.store.path_of(&id).unwrap().unwrap());
    for t in ["one", "two"] {
        d.page_save(&id, &ours(t)).await;
        d.page_save(&copy, &ours(t)).await;
    }
    std::fs::write(&at, b"synced,list\n").unwrap();
    for t in ["three", "four"] {
        d.page_save(&id, &ours(t)).await;
    }
    assert_eq!(d.named(&id).await, [from.clone(), b"synced,list\n".to_vec()]);
    assert_eq!(d.named(&copy).await, [from]);
}

/// A password-protected Word file can't be looked into, whoever saved it: a tutor's, uploaded over an essay
/// with a history, is kept by name, and what Docs saves with the password after that is not.
#[tokio::test]
async fn a_protected_word_file_put_over_an_essay_is_kept_as_it_came() {
    let d = Desk::new().await;
    let locked = |t: &str| [b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1", t.as_bytes()].concat();
    let id = d.upload("Essay.docx", &docs("essay")).await;
    d.page_save(&id, &docs("more")).await;
    assert_eq!(d.save(&d.boss, &id, &locked("tutor")).await, 200);
    for t in ["typed", "typed more"] {
        d.page_save(&id, &locked(t)).await;
    }
    assert_eq!(d.named(&id).await, [locked("tutor")]);
}

/// A list of ours put back from Version history is still ours; one from outside still is not.
#[tokio::test]
async fn a_list_put_back_is_whose_it_was() {
    let d = Desk::new().await;
    let id = d.upload("List.csv", b"tutor,1\n").await;
    for t in [b"mine,1\n", b"mine,2\n"] {
        d.page_save(&id, t).await;
    }
    for t in [b"upload,1\n", b"upload,2\n"] {
        assert_eq!(d.save(&d.boss, &id, t).await, 200);
    }
    let put_back = async |what: &[u8]| {
        let l = send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/versions"), &d.boss, &[], vec![]).await.json;
        for v in l.as_array().unwrap() {
            let uri = format!("/api/files/{id}/versions/{}", v["v"].as_str().unwrap());
            if send(&d.app, &d.ip, "GET", &uri, &d.boss, &[], vec![]).await.bytes == what {
                d.post(&format!("{uri}/restore"), b"").await;
                return;
            }
        }
        panic!("no such version");
    };
    put_back(b"mine,1\n").await;
    d.page_save(&id, b"mine,3\n").await;
    // The second upload is what the restore took away, so that one is kept.
    assert_eq!(d.named(&id).await, [&b"tutor,1\n"[..], b"upload,2\n"]);
    put_back(b"upload,1\n").await;
    d.page_save(&id, b"mine,4\n").await;
    assert_eq!(d.named(&id).await, [&b"tutor,1\n"[..], b"upload,2\n", b"upload,1\n"]);
}

/// "Upload new version" over a file with a history: what the app then saves over is kept by name. One
/// uploaded over another is not, or a weekly upload would fill the disk.
#[tokio::test]
async fn an_upload_over_a_file_with_a_history_is_kept_as_it_came() {
    let d = Desk::new().await;
    for name in ["Sums.xlsx", "Talk.pptx", "Text.odt", "List.csv"] {
        let (from, ours) = both(name);
        let id = d.upload(name, &ours("made here")).await;
        d.page_save(&id, &ours("one")).await;
        let before = d.named(&id).await.len();
        let wrong = match name {
            "Sums.xlsx" => excel("wrong"),
            "Talk.pptx" => slides("wrong", "Microsoft Office PowerPoint"),
            "Text.odt" => odt("wrong", "LibreOffice"),
            _ => b"wrong,list\n".to_vec(),
        };
        for body in [&wrong, &from, &from] {
            assert_eq!(d.save(&d.boss, &id, body).await, 200);
        }
        assert_eq!(d.named(&id).await.len(), before, "{name}: no app saved over one yet");
        for t in ["two", "three"] {
            d.page_save(&id, &ours(t)).await;
        }
        assert_eq!(d.named(&id).await[before..], [from], "{name}");
    }
}

/// Restored and edited again: there by name already, once.
#[tokio::test]
async fn a_restored_original_is_not_named_twice() {
    let d = Desk::new().await;
    for name in KINDS {
        let (from, ours) = both(name);
        let id = d.upload(name, &from).await;
        d.page_save(&id, &ours("one")).await;
        let v =
            send(&d.app, &d.ip, "GET", &format!("/api/files/{id}/versions"), &d.boss, &[], vec![]).await.json[0]["v"].as_str().unwrap().to_string();
        d.post(&format!("/api/files/{id}/versions/{v}/restore"), b"").await;
        assert_eq!(send(&d.app, &d.ip, "GET", &format!("/api/files/{id}"), &d.boss, &[], vec![]).await.bytes, from, "{name}");
        d.page_save(&id, &ours("two")).await;
        assert_eq!(d.named(&id).await, [from], "{name}");
    }
}

/// Sheets only reads an .ods, so only another upload takes its place: the first one stays.
#[tokio::test]
async fn an_ods_replaced_by_an_upload_is_kept_as_it_came() {
    let d = Desk::new().await;
    let id = d.upload("Sums.ods", &crate::live::tests::ods_file()).await;
    for body in [b"two", b"six"] {
        assert_eq!(d.save(&d.boss, &id, body).await, 200);
    }
    assert_eq!(d.names(&id).await, [CAME, ""]);
}
