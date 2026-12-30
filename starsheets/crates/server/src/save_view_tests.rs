//! Card 364: a save uses the kept view of who may do what (`Access::cached_now`) instead of making it
//! anew from every file id. Nothing that changes who may write may wait for it: through the real router.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use std::io::{Read, Write};

use serde_json::{Value, json};

use super::builds_at;
use crate::Shared;
use crate::tests::{Got, cookie_of, owned, post, send};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const EDITING: [(&str, &str); 1] = [("x-docs-mode", "edit")];
const COMMENTING: [(&str, &str); 1] = [("x-docs-mode", "comment")];
const BOX_SHARING: &str = "/api/folders/sharing?path=ann%2FBox";

/// A .docx saying `text`, with a comment saying `comment` on it (none when that is empty).
fn docx(text: &str, comment: &str) -> Vec<u8> {
    let (mut body, mut parts) = (format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>"), Vec::new());
    if !comment.is_empty() {
        body = format!(
            r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>{text}</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#
        );
        let said = format!(r#"<w:comment w:id="0" w:author="Whoever"><w:p><w:r><w:t>{comment}</w:t></w:r></w:p></w:comment>"#);
        parts.push(("word/comments.xml", format!("<w:comments {NS}>{said}</w:comments>")));
    }
    parts.extend([
        ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string()),
        ("word/document.xml", format!("<w:document {NS}><w:body>{body}</w:body></w:document>")),
    ]);
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, t) in parts {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut s = String::new();
    if let Ok(mut f) = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap().by_name(name) {
        f.read_to_string(&mut s).unwrap();
    }
    s
}

struct Place {
    app: Shared,
    ip: String,
    boss: String,
    /// Owns what is shared.
    ann: String,
    /// It is shared with bob, who doesn't own the server.
    bob: String,
}

impl Place {
    async fn new() -> Self {
        let (app, ip, boss) = owned().await;
        let ann = Self::account(&app, &ip, &boss, "ann").await;
        let bob = Self::account(&app, &ip, &boss, "bob").await;
        Self { app, ip, boss, ann, bob }
    }

    /// One where only Starbase's own count can drop a kept view, not the look at the settings files. (Its folder is
    /// its own, so nobody else's stamp is held.)
    async fn by_count() -> Self {
        let p = Self::new().await;
        crate::mounts::hold_files_stamp(&p.app.store, true);
        p
    }

    /// A document of ann's, shared with bob to edit.
    async fn letter_for_bob(&self) -> String {
        let file = self.made(&self.ann, "ann", "Letter.docx", docx("Hello", "")).await;
        self.tell(&format!("/api/files/{file}/sharing"), &self.ann, json!({"people": {"bob": "edit"}})).await;
        file
    }

    /// ann's folder Box, shared with bob to edit: the document in it.
    async fn box_for_bob(&self) -> String {
        self.ask("POST", "/api/folders?path=ann&name=Box", &self.ann, vec![]).await;
        let inside = self.made(&self.ann, "ann%2FBox", "Inside.docx", docx("Hello", "")).await;
        self.tell(BOX_SHARING, &self.ann, json!({"people": {"bob": "edit"}})).await;
        inside
    }

    async fn account(app: &Shared, ip: &str, boss: &str, name: &str) -> String {
        let made = post(app, ip, "/api/users", boss, json!({"username": name, "name": name, "password": format!("{name}password1")})).await;
        assert_eq!(made.status, 200, "make {name}: {}", made.json);
        cookie_of(&post(app, ip, "/api/login", "", json!({"username": name, "password": format!("{name}password1")})).await)
    }

    async fn ask(&self, method: &str, url: &str, who: &str, body: Vec<u8>) -> Got {
        let g = send(&self.app, &self.ip, method, url, who, &[], body).await;
        assert!(g.status < 300, "{method} {url}: {} {}", g.status, g.json);
        g
    }

    async fn tell(&self, url: &str, who: &str, what: Value) {
        self.ask("POST", url, who, serde_json::to_vec(&what).unwrap()).await;
    }

    async fn made(&self, who: &str, folder: &str, name: &str, body: Vec<u8>) -> String {
        let g = self.ask("POST", &format!("/api/files?name={name}&as_is=1&folder={folder}"), who, body).await;
        g.json["id"].as_str().unwrap().to_string()
    }

    /// The version on the disk, looked at by its owner: bob's save is then the first thing bob asks.
    async fn now(&self, file: &str) -> (String, Vec<u8>) {
        let g = self.ask("GET", &format!("/api/files/{file}"), &self.ann, vec![]).await;
        (g.headers.get("etag").unwrap().to_str().unwrap().to_string(), g.bytes)
    }

    async fn save(&self, who: &str, file: &str, mode: &[(&str, &str)], body: Vec<u8>) -> Got {
        let (version, _) = self.now(file).await;
        let mut headers = vec![("if-match", version.as_str())];
        headers.extend(mode);
        send(&self.app, &self.ip, "PUT", &format!("/api/files/{file}"), who, &headers, body).await
    }

    /// bob writes, twice, so that the view of bob's rights is kept.
    async fn bob_writes(&self, file: &str) {
        for n in 0..2 {
            let g = self.save(&self.bob, file, &EDITING, docx(&format!("Written {n}"), "")).await;
            assert_eq!(g.status, 200, "bob may write: {}", g.json);
        }
    }

    /// bob's very next save is taken.
    async fn accepted(&self, file: &str, what: &str) {
        let g = self.save(&self.bob, file, &EDITING, docx(what, "")).await;
        assert_eq!(g.status, 200, "{what}: {}", g.json);
        assert!(part(&self.now(file).await.1, "word/document.xml").contains(what), "{what}: not written");
    }

    /// bob's very next save is refused with `status` and writes nothing.
    async fn refused(&self, file: &str, status: u16, what: &str) {
        let (_, before) = self.now(file).await;
        let g = self.save(&self.bob, file, &EDITING, docx("Not any more", "")).await;
        assert_eq!(g.status, status, "{what}: {}", g.json);
        assert!(self.now(file).await.1 == before, "{what}: the file changed");
    }
}

/// Before: two views of every id for each save, both while everybody else's saves wait.
#[tokio::test]
async fn a_save_makes_no_view_while_nobodys_rights_change() {
    let p = Place::new().await;
    let shared = p.made(&p.ann, "ann", "Letter.docx", docx("Hello", "")).await;
    p.tell(&format!("/api/files/{shared}/sharing"), &p.ann, json!({"people": {"bob": "edit"}})).await;
    let sheet = p.made(&p.bob, "bob", "Sums.csv", b"a,0\n".to_vec()).await;
    // What other jobs on the machine mount or unmount is not this test's subject.
    crate::mounts::hold_files_stamp(&p.app.store, true);
    let round = async |n: u32| {
        let g = p.save(&p.bob, &shared, &EDITING, docx(&format!("Text {n}"), "")).await;
        assert_eq!(g.status, 200, "{}", g.json);
        let url = format!("/api/files/{sheet}");
        let g = send(&p.app, &p.ip, "PUT", &url, &p.bob, &[("if-match", "*")], format!("a,{n}\n").into_bytes()).await;
        assert_eq!(g.status, 200, "{}", g.json);
    };
    round(1).await;
    let before = builds_at(&p.app.store.root);
    for n in 2..6 {
        round(n).await;
    }
    let made = builds_at(&p.app.store.root) - before;
    crate::mounts::hold_files_stamp(&p.app.store, false);
    assert_eq!(made, 0, "8 saves made {made} views");
    let versions = p.ask("GET", &format!("/api/files/{shared}/versions"), &p.ann, vec![]).await;
    assert!(versions.json.to_string().contains("bob"), "the versions are still kept: {}", versions.json);
}

// What ends or gives writing counts on the very next save. Each is a test of its own with only the one change in it.
// `Place::by_count`: the stamp of the settings files stands still, so nothing but Starbase's own count drops the view.

/// Shared with bob to edit; then only `role`.
async fn less_than_edit(role: &str) {
    let p = Place::by_count().await;
    let file = p.letter_for_bob().await;
    p.bob_writes(&file).await;
    p.tell(&format!("/api/files/{file}/sharing"), &p.ann, json!({"people": {"bob": role}})).await;
    p.refused(&file, 403, role).await;
}

#[tokio::test]
async fn may_only_comment_counts_on_the_very_next_save() {
    less_than_edit("comment").await;
}

#[tokio::test]
async fn may_only_view_counts_on_the_very_next_save() {
    less_than_edit("view").await;
}

#[tokio::test]
async fn no_longer_shared_counts_on_the_very_next_save() {
    less_than_edit("remove").await;
}

#[tokio::test]
async fn a_folders_share_that_ended_counts_on_the_very_next_save() {
    let p = Place::by_count().await;
    let inside = p.box_for_bob().await;
    p.bob_writes(&inside).await;
    p.tell(BOX_SHARING, &p.ann, json!({"people": {"bob": "remove"}})).await;
    p.refused(&inside, 403, "the folder's share ended").await;
}

#[tokio::test]
async fn moved_out_of_a_shared_folder_counts_on_the_very_next_save() {
    let p = Place::by_count().await;
    let inside = p.box_for_bob().await;
    p.ask("POST", "/api/folders?path=ann&name=Own", &p.ann, vec![]).await;
    p.bob_writes(&inside).await;
    p.ask("POST", &format!("/api/files/{inside}/move?folder=ann%2FOwn"), &p.ann, vec![]).await;
    p.refused(&inside, 403, "moved out of the shared folder").await;
}

#[tokio::test]
async fn moved_into_a_shared_folder_counts_on_the_very_next_save() {
    let p = Place::by_count().await;
    let inside = p.box_for_bob().await;
    let own = p.made(&p.ann, "ann", "Own.docx", docx("Hello", "")).await;
    p.bob_writes(&inside).await;
    p.refused(&own, 403, "not in the shared folder yet").await;
    p.ask("POST", &format!("/api/files/{own}/move?folder=ann%2FBox"), &p.ann, vec![]).await;
    p.accepted(&own, "moved into the shared folder").await;
}

/// The share goes with the folder: for what is in it, and for what is put in it under its new name.
#[tokio::test]
async fn a_renamed_shared_folder_counts_on_the_very_next_save() {
    let p = Place::by_count().await;
    let inside = p.box_for_bob().await;
    p.bob_writes(&inside).await;
    p.ask("POST", "/api/folders/rename?path=ann%2FBox&name=Crate", &p.ann, vec![]).await;
    let new = p.made(&p.ann, "ann%2FCrate", "New.docx", docx("Hello", "")).await;
    p.accepted(&new, "new in the renamed folder").await;
    p.accepted(&inside, "in the folder when it was renamed").await;
}

#[tokio::test]
async fn back_from_the_bin_counts_on_the_very_next_save() {
    let p = Place::by_count().await;
    let inside = p.box_for_bob().await;
    let letter = p.letter_for_bob().await;
    let other = p.made(&p.bob, "bob", "Other.docx", docx("Hello", "")).await;
    // Both are in the Bin before bob asks for anything, so the view of bob's rights is made without them.
    let folder = p.ask("DELETE", "/api/folders?path=ann%2FBox", &p.ann, vec![]).await;
    let file = p.ask("DELETE", &format!("/api/files/{letter}"), &p.ann, vec![]).await;
    for (binned, id, what) in [(folder, inside, "in a folder that is back"), (file, letter, "back itself")] {
        // bob's own, which ann can't look at for its version (`bob_writes`).
        for n in 0..2 {
            let url = format!("/api/files/{other}");
            let g = send(&p.app, &p.ip, "PUT", &url, &p.bob, &[("if-match", "*"), EDITING[0]], docx(&format!("Written {n}"), "")).await;
            assert_eq!(g.status, 200, "bob's own: {}", g.json);
        }
        let name = binned.json["bin"].as_str().unwrap();
        p.ask("POST", &format!("/api/bin/restore?name={name}"), &p.ann, vec![]).await;
        p.accepted(&id, what).await;
    }
}

/// "Anyone with the link may edit": no name is in the share.
#[tokio::test]
async fn a_closed_link_counts_on_the_very_next_save() {
    let p = Place::by_count().await;
    let file = p.made(&p.ann, "ann", "Letter.docx", docx("Hello", "")).await;
    let share = format!("/api/files/{file}/sharing");
    p.tell(&share, &p.ann, json!({"link": "edit"})).await;
    p.bob_writes(&file).await;
    p.tell(&share, &p.ann, json!({"link": "none"})).await;
    p.refused(&file, 403, "the link is closed").await;
}

#[tokio::test]
async fn no_longer_in_a_shared_drive_counts_on_the_very_next_save() {
    let p = Place::by_count().await;
    let drive = p.ask("POST", "/api/drives", &p.ann, serde_json::to_vec(&json!({"name": "Team"})).unwrap()).await;
    let drive = drive.json["id"].as_str().unwrap().to_string();
    let members = async |who: Value| {
        let version = p.ask("GET", &format!("/api/drives/{drive}"), &p.ann, vec![]).await.json["version"].clone();
        let body = serde_json::to_vec(&json!({"members": who, "version": version})).unwrap();
        p.ask("PUT", &format!("/api/drives/{drive}/members"), &p.ann, body).await;
    };
    members(json!([["ann", "manager"], ["bob", "editor"]])).await;
    let team = p.made(&p.ann, &format!("%2B{drive}"), "Team.docx", docx("Hello", "")).await;
    p.bob_writes(&team).await;
    members(json!([["ann", "manager"]])).await;
    p.refused(&team, 403, "no longer in the shared drive").await;
}

/// The kept view goes by the name, and the name can be given to somebody else.
#[tokio::test]
async fn a_removed_account_counts_on_the_very_next_save() {
    let mut p = Place::by_count().await;
    let file = p.letter_for_bob().await;
    p.bob_writes(&file).await;
    p.ask("DELETE", "/api/users?username=bob", &p.boss, vec![]).await;
    p.refused(&file, 401, "the account is gone").await;
    p.bob = Place::account(&p.app, &p.ip, &p.boss, "bob").await;
    p.refused(&file, 403, "another person of that name").await;
}

/// A sharing record changed by hand from "may edit" to `role`: Starbase saved nothing, so only the look at the
/// files tells. A plain save must not get through in the second between two looks. `old_time`: written by a
/// program that puts the time of the file back.
async fn changed_by_hand(role: &str, old_time: bool) {
    let p = Place::new().await;
    let file = p.made(&p.ann, "ann", "Letter.docx", docx("Hello", "")).await;
    p.tell(&format!("/api/files/{file}/sharing"), &p.ann, json!({"people": {"bob": "edit"}})).await;
    // Looked at anew by bob's first save here, whose view is then kept: the next look is a second away.
    crate::mounts::expire_files_stamp(&p.app.store);
    p.bob_writes(&file).await;
    let record = p.app.store.meta().join("sharing.json");
    let was = std::fs::read_to_string(&record).unwrap();
    let now = was.replace("\"edit\"", &format!("\"{role}\""));
    assert_ne!(was, now, "the share is in the record");
    let (version, before) = p.now(&file).await;
    let time = std::fs::metadata(&record).unwrap().modified().unwrap();
    std::fs::write(&record, now).unwrap();
    if old_time {
        std::fs::File::options().write(true).open(&record).unwrap().set_modified(time).unwrap();
    }
    let url = format!("/api/files/{file}");
    let g = send(&p.app, &p.ip, "PUT", &url, &p.bob, &[("if-match", &version), EDITING[0]], docx("Not any more", "")).await;
    assert_eq!(g.status, 403, "{}", g.json);
    assert!(p.now(&file).await.1 == before, "the file changed");
}

#[tokio::test]
async fn a_record_changed_by_hand_counts_on_the_very_next_save() {
    changed_by_hand("comment", false).await;
}

/// As long as before, the same file, its time put back: only the time of the change itself tells.
#[tokio::test]
async fn a_record_changed_by_hand_under_its_old_time_counts_too() {
    changed_by_hand("view", true).await;
}

/// Three people save the same document in turn: each by their own rights.
#[tokio::test]
async fn each_saves_by_their_own_rights() {
    let p = Place::new().await;
    let cy = Place::account(&p.app, &p.ip, &p.boss, "cy").await;
    let file = p.made(&p.ann, "ann", "Letter.docx", docx("Hello", "")).await;
    p.tell(&format!("/api/files/{file}/sharing"), &p.ann, json!({"people": {"bob": "edit", "cy": "comment"}})).await;
    for n in 0..3 {
        let text = format!("Text {n}");
        assert_eq!(p.save(&p.bob, &file, &EDITING, docx(&text, "")).await.status, 200);
        let g = p.save(&cy, &file, &EDITING, docx("Typed by cy", "")).await;
        assert_eq!(g.status, 403, "{}", g.json);
        let g = p.save(&cy, &file, &COMMENTING, docx(&text, &format!("Said {n}"))).await;
        assert_eq!(g.status, 200, "{}", g.json);
        let (_, now) = p.now(&file).await;
        assert!(part(&now, "word/document.xml").contains(&text), "bob's text stays");
        assert!(part(&now, "word/comments.xml").contains(&format!("Said {n}")), "cy's comment is in");
        assert_eq!(p.save(&p.ann, &file, &EDITING, docx("From ann", "")).await.status, 200);
    }
}
