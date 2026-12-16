//! Card 356 S1: the ACCESS TABLE (`access_table.tsv`) and three checks on it. Tests only: nothing
//! here changes what the server does, and the table is never read in production (`include_str!`
//! under cfg(test)); `lockstat::route_label` is untouched.
//!
//! 1. `access_sweep_table_is_well_formed`: every row parses, no duplicates.
//! 2. `access_sweep_table_matches_router_source`: the route words the router's source compares
//!    (`p[1] == "x"`, `(["files", id, "x"], "GET")`, `.route("/api/x")`, ...) are exactly the words the
//!    table names. A route added without a row, or a row for a route that is gone, fails here.
//!    (Word level: it cannot see a new METHOD or SHAPE made only of words already in the table.)
//! 3. `access_sweep_roles_*`: for every `sweep=run` row, someone below the row's role is refused,
//!    and where `hidden=y` a stranger gets the same answer for a real id and a made-up one.
//!
//! Gaps found today that are not fixed here are in `KNOWN_GAPS`, each with its reason; a gap that
//! stops happening must be taken out (the test says so).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::Shared;
use crate::tests::{Got, cookie_of, owned, post, send};

const TABLE: &str = include_str!("access_table.tsv");

const METHODS: &[&str] = &["GET", "POST", "PUT", "DELETE", "PATCH"];
const CHECKS: &[&str] = &["file", "folder", "drive", "notebook", "album", "upload", "job", "self", "admin", "public", "none"];
const MINS: &[&str] = &["none", "signin", "admin", "starter", "member", "View", "Comment", "Edit", "Owner"];

/// Words the source scan finds that are not route words (file types, codecs, query keys, JSON keys).
const NOT_ROUTE_WORDS: &[&str] = &[
    "1",
    "23",
    "all",
    "as_is",
    "changed",
    "close_call",
    "csv",
    "dark",
    "docx",
    "edit",
    "enabled",
    "expires",
    "folder",
    "frees",
    "fresh",
    "gif",
    "high",
    "imported",
    "jpeg",
    "jpg",
    "key",
    "left",
    "libx264",
    "list",
    "md",
    "media",
    "no_download",
    "on",
    "op",
    "otf",
    "pdf",
    "png",
    "pptx",
    "reading",
    "right",
    "run",
    "sface",
    "templates",
    "ttf",
    "txt",
    "username",
    "veryfast",
    "wasm",
    "webp",
    "woff2",
    "xlsx",
    "yuv420p",
];

/// (kind of sweep, "METHOD pattern", reason). Found by the sweep, not fixed in this slice.
/// S2 fixed the two S1 found (add-sheets, thumb: the role is checked before the file type).
const KNOWN_GAPS: &[(&str, &str, &str)] = &[];

/// How many KNOWN_GAPS there may be: adding a gap needs a visible edit here too (card 356 S2).
const KNOWN_GAPS_COUNT: usize = 0;

#[test]
fn access_sweep_known_gaps_are_counted() {
    assert_eq!(KNOWN_GAPS.len(), KNOWN_GAPS_COUNT, "KNOWN_GAPS changed: change KNOWN_GAPS_COUNT with it, on purpose");
}

struct Row {
    line: usize,
    methods: Vec<String>,
    pattern: String,
    check: String,
    min: String,
    hidden: bool,
    sweep: String,
}

fn rows() -> Vec<Row> {
    let mut out = Vec::new();
    for (i, l) in TABLE.lines().enumerate() {
        let n = i + 1;
        if l.trim().is_empty() || l.starts_with('#') {
            continue;
        }
        let c: Vec<&str> = l.split('\t').collect();
        assert_eq!(c.len(), 7, "access_table.tsv line {n}: want 7 tab-separated columns, got {}", c.len());
        let methods: Vec<String> = c[0].split('|').map(str::to_string).collect();
        for m in &methods {
            assert!(METHODS.contains(&m.as_str()), "access_table.tsv line {n}: unknown method {m}");
        }
        assert!(c[1].starts_with('/'), "line {n}: pattern must start with /");
        assert!(CHECKS.contains(&c[2]), "line {n}: unknown check {}", c[2]);
        assert!(MINS.contains(&c[3]), "line {n}: unknown min_role {}", c[3]);
        assert!(c[4] == "y" || c[4] == "n", "line {n}: hidden must be y or n");
        assert!(c[5] == "run" || c[5] == "census", "line {n}: sweep must be run or census");
        for seg in c[1].split('/') {
            if seg.starts_with('{') {
                assert!(
                    ["{file}", "{drive}", "{notebook}", "{album}", "{upload}", "{job}", "{token}", "{x}"].contains(&seg),
                    "line {n}: unknown slot {seg}"
                );
            }
        }
        out.push(Row { line: n, methods, pattern: c[1].to_string(), check: c[2].into(), min: c[3].into(), hidden: c[4] == "y", sweep: c[5].into() });
    }
    out
}

#[test]
fn access_sweep_table_is_well_formed() {
    let rows = rows();
    let mut seen = BTreeSet::new();
    let mut count = 0;
    for r in &rows {
        for m in &r.methods {
            assert!(seen.insert(format!("{m} {}", r.pattern)), "access_table.tsv line {}: {m} {} is listed twice", r.line, r.pattern);
            count += 1;
        }
    }
    eprintln!("access table: {} rows, {count} routes (method + shape)", rows.len());
    assert!(count > 150, "the table lost rows: {count}");
}

// ---- the route words in the router's source ----

fn lits(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'"' {
            let mut j = i + 1;
            if j < b.len() && (b[j].is_ascii_lowercase() || b[j].is_ascii_digit()) {
                while j < b.len() && (b[j].is_ascii_lowercase() || b[j].is_ascii_digit() || b[j] == b'_' || b[j] == b'-') {
                    j += 1;
                }
                if j < b.len() && b[j] == b'"' {
                    out.push(s[i + 1..j].to_string());
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

fn has_p(t: &str) -> bool {
    let b = t.as_bytes();
    ["p[", "p.first()", "p.get(", "p.last()", "p.len()"]
        .iter()
        .any(|pat| t.match_indices(pat).any(|(i, _)| i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_')))
}

/// After each `"/api/`, the path up to the closing quote.
fn api_paths(t: &str) -> Vec<String> {
    t.split("\"/api/").skip(1).filter_map(|r| r.split('"').next()).map(str::to_string).collect()
}

fn scan_line(t: &str) -> Vec<String> {
    let head = t.split("=>").next().unwrap_or(t);
    let starts = ["([\"", "(&[\"", "[\"", "| [\"", "(sub", "(["].iter().any(|s| t.starts_with(s));
    let upper_tuple = t.starts_with("(\"") && t.as_bytes().get(2).is_some_and(u8::is_ascii_uppercase);
    let a = starts && (t.contains("=>") || t.ends_with('|') || t.ends_with(','));
    let b = (t.starts_with("Some(\"") || t.starts_with("(Some(\"") || upper_tuple) && t.contains("=>");
    if a || b {
        lits(head)
    } else if t.contains("path == \"/") {
        api_paths(t)
            .iter()
            .filter_map(|p| p.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')).next().map(str::to_string))
            .collect()
    } else if has_p(t) && (t.contains("==") || t.contains("!=") || t.contains("matches!")) {
        lits(head)
    } else if t.contains(".route(\"/") {
        api_paths(t).iter().flat_map(|p| p.split('/').map(str::to_string).collect::<Vec<_>>()).collect()
    } else {
        Vec::new()
    }
}

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_dir() {
            source_files(&p, out);
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") && !["tests.rs", "testapp.rs", "testkit.rs"].contains(&name.as_str()) {
            out.push(p);
        }
    }
}

/// word -> first place it was found.
fn router_words() -> BTreeMap<String, String> {
    let mut files = Vec::new();
    source_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let mut words = BTreeMap::new();
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        for (i, line) in text.lines().enumerate() {
            let t = line.trim();
            if t.starts_with("//") {
                continue;
            }
            for w in scan_line(t) {
                words.entry(w).or_insert_with(|| format!("{}:{}", f.file_name().unwrap().to_string_lossy(), i + 1));
            }
        }
    }
    words
}

#[test]
fn access_sweep_table_matches_router_source() {
    let mut table_words = BTreeSet::new();
    for r in rows() {
        if let Some(rest) = r.pattern.strip_prefix("/api/") {
            for s in rest.split('/').filter(|s| !s.is_empty() && !s.starts_with('{')) {
                table_words.insert(s.to_string());
            }
        }
    }
    let source = router_words();
    let missing: Vec<String> = source
        .iter()
        .filter(|(w, _)| !table_words.contains(*w) && !NOT_ROUTE_WORDS.contains(&w.as_str()))
        .map(|(w, at)| format!("\"{w}\" ({at})"))
        .collect();
    assert!(
        missing.is_empty(),
        "route words in the source with no row in access_table.tsv (add a row with its check and role, or add the word to NOT_ROUTE_WORDS if it is not a route): {}",
        missing.join(", ")
    );
    let gone: Vec<&String> = table_words.iter().filter(|w| !source.contains_key(*w)).collect();
    assert!(gone.is_empty(), "access_table.tsv names routes the source no longer has: {gone:?}");
}

// ---- who may do what ----

const USERS: [(&str, u8); 6] = [("ann", 4), ("eve", 3), ("cam", 2), ("vic", 1), ("bob", 0), ("anon", 0)];

fn need(min: &str) -> u8 {
    match min {
        "View" | "member" => 1,
        "Comment" => 2,
        "Edit" => 3,
        "Owner" => 4,
        _ => 0,
    }
}

fn enc(s: &str) -> String {
    form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn refused(g: &Got) -> bool {
    matches!(g.status, 401 | 403 | 404)
}

struct World {
    app: Shared,
    ip: String,
    ck: BTreeMap<&'static str, String>,
    n: std::cell::Cell<u32>,
}

async fn world() -> World {
    let (app, ip, boss) = owned().await;
    let mut ck = BTreeMap::new();
    ck.insert("anon", String::new());
    ck.insert("boss", boss.clone());
    for (u, _) in USERS.iter().filter(|(u, _)| *u != "anon") {
        let pw = format!("{u}{u}password");
        let r = post(&app, &ip, "/api/users", &boss, json!({"username": u, "name": u, "password": pw})).await;
        assert_eq!(r.status, 200, "add {u}: {}", r.json);
        ck.insert(u, cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": u, "password": pw})).await));
        // Card 356 S3a: each home is made (as the first page open does), so a notebook shared with
        // someone is answered from past their own store, not "unavailable".
        assert_eq!(send(&app, &ip, "GET", "/api/files", &ck[u], &[], vec![]).await.status, 200, "{u} files");
    }
    World { app, ip, ck, n: std::cell::Cell::new(0) }
}

fn made_up(real: &str) -> String {
    let mut s = crate::store::random_hex(real.len().div_ceil(2) + 1);
    s.truncate(real.len());
    assert_ne!(s, real);
    s
}

impl World {
    async fn go(&self, who: &str, method: &str, uri: &str) -> Got {
        let body = if method == "GET" {
            vec![]
        } else if uri.contains("/photos/rotate/") {
            // A well-formed turn, so the answer is the role's and not the body check's.
            br#"{"dir": "left"}"#.to_vec()
        } else {
            b"{}".to_vec()
        };
        // Photos edits/details changes need an If-Match: send one (stale), so the editor's answer
        // comes from past the role and If-Match checks.
        let stale: &[(&str, &str)] = if method != "GET" && (uri.contains("/photos/edits/") || uri.contains("/photos/info/")) {
            &[("if-match", "\"sweep-stale\"")]
        } else {
            &[]
        };
        send(&self.app, &self.ip, method, uri, &self.ck[who], stale, body).await
    }

    fn next(&self) -> u32 {
        self.n.set(self.n.get() + 1);
        self.n.get()
    }

    /// A new thing of this kind, shared with vic (view), cam (comment), eve (edit): (real, made-up).
    async fn fresh(&self, check: &str, pattern: &str) -> (String, String) {
        let n = self.next();
        // Card 356 S2: Photos rows get a real picture, so each answer is the route's own.
        let (name, bytes) =
            if pattern.starts_with("/api/photos/") { (format!("sweep{n}.jpg"), tiny_jpeg()) } else { (format!("sweep{n}.csv"), b"a,1\n".to_vec()) };
        let people = json!({"people": {"vic": "view", "cam": "comment", "eve": "edit"}});
        match check {
            "file" => {
                let up = send(&self.app, &self.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder=ann"), &self.ck["ann"], &[], bytes).await;
                assert_eq!(up.status, 201, "upload: {}", up.json);
                let id = up.json["id"].as_str().unwrap().to_string();
                let sh = post(&self.app, &self.ip, &format!("/api/files/{id}/sharing"), &self.ck["ann"], people).await;
                assert_eq!(sh.status, 200, "share: {}", sh.json);
                let fake = made_up(&id);
                (id, fake)
            }
            "folder" => {
                let r =
                    send(&self.app, &self.ip, "POST", &format!("/api/folders?path=ann&name=SweepF{n}"), &self.ck["ann"], &[], b"{}".to_vec()).await;
                assert!(r.status < 300, "make folder: {} {}", r.status, r.json);
                let path = format!("ann/SweepF{n}");
                let sh = post(&self.app, &self.ip, &format!("/api/folders/sharing?path={}", enc(&path)), &self.ck["ann"], people).await;
                assert_eq!(sh.status, 200, "share folder: {}", sh.json);
                (path, format!("ann/Nothing{n}x"))
            }
            // Card 356 S3a: a notebook has View and Edit shares only (vic views, eve edits; cam none).
            "notebook" => {
                let r = post(&self.app, &self.ip, "/api/notes", &self.ck["ann"], json!({"name": format!("Sweep notes {n}")})).await;
                assert_eq!(r.status, 200, "notebook: {}", r.json);
                let id = r.json["id"].as_str().unwrap().to_string();
                let body = json!({"people": {"vic": "view", "eve": "edit"}}).to_string().into_bytes();
                let sh = send(&self.app, &self.ip, "PUT", &format!("/api/notes/{id}/share"), &self.ck["ann"], &[], body).await;
                assert_eq!(sh.status, 200, "share notebook: {}", sh.json);
                let fake = made_up(&id);
                (id, fake)
            }
            // Card 356 S3a: an album has viewer, editor and manager members (vic, eve; cam none).
            "album" => {
                let r = post(&self.app, &self.ip, "/api/photos/albums", &self.ck["ann"], json!({"name": format!("Sweep album {n}")})).await;
                assert_eq!(r.status, 200, "album: {}", r.json);
                let id = r.json["id"].as_str().unwrap().to_string();
                let members = json!({"members": [["vic", "viewer"], ["eve", "editor"]]});
                let sh = post(&self.app, &self.ip, &format!("/api/photos/albums/ann/{id}/members"), &self.ck["ann"], members).await;
                assert_eq!(sh.status, 200, "album members: {}", sh.json);
                let fake = made_up(&id);
                (id, fake)
            }
            _ => {
                let r = post(&self.app, &self.ip, "/api/drives", &self.ck["ann"], json!({"name": format!("Sweep drive {n}")})).await;
                assert_eq!(r.status, 200, "drive: {}", r.json);
                let id = r.json["id"].as_str().unwrap().to_string();
                let fake = made_up(&id);
                (id, fake)
            }
        }
    }
}

fn uri_for(r: &Row, id: &str, who: &str) -> String {
    let x = if r.pattern.starts_with("/api/photos/thumb/") {
        "256"
    } else if r.check == "album" {
        // Card 356 S3a: a real album action (Editor), so the answer is the role's, not "not found".
        "add"
    } else {
        "x1"
    };
    // A shared album is addressed by its owner and id: the first {x} of /albums/{x}/{album} is ann.
    let p = r.pattern.replace("/albums/{x}/{album}", "/albums/ann/{album}");
    let mut u = p.replace("{file}", id).replace("{drive}", id).replace("{notebook}", id).replace("{album}", id).replace("{x}", x);
    let home = if who == "anon" { "" } else { who };
    match r.check.as_str() {
        "folder" => {
            u = format!("{u}?path={}", enc(id));
            if u.contains("/folders/move") || u.contains("/folders/copy") {
                u.push_str(&format!("&to={}", enc(home)));
            }
        }
        "file" if u.ends_with("/move") || u.ends_with("/copy") => u.push_str(&format!("?folder={}", enc(home))),
        _ => {}
    }
    u
}

fn tiny_jpeg() -> Vec<u8> {
    let img = image::RgbImage::from_fn(16, 16, |x, y| image::Rgb([(x * 16) as u8, (y * 16) as u8, 90]));
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img).unwrap();
    out
}

fn same_answer(a: &Got, b: &Got, ids: [&str; 2]) -> bool {
    let norm = |g: &Got| {
        let mut t = String::from_utf8_lossy(&g.bytes).to_string();
        for id in ids {
            t = t.replace(&enc(id), "ID").replace(id, "ID");
        }
        (g.status, t, g.headers.get("content-type").map(|v| v.as_bytes().to_vec()))
    };
    norm(a) == norm(b)
}

async fn sweep(kinds: &[&str], label: &str) {
    let w = world().await;
    let mut found: Vec<(String, String)> = Vec::new(); // ("METHOD pattern", detail)
    let mut checked = 0;
    for r in rows().iter().filter(|r| r.sweep == "run") {
        let resource = matches!(r.check.as_str(), "file" | "folder" | "drive" | "notebook" | "album");
        let kind = if resource { r.check.as_str() } else { "account" };
        if !kinds.contains(&kind) {
            continue;
        }
        for m in &r.methods {
            let key = format!("{m} {}", r.pattern);
            let (real, fake) = if resource { w.fresh(&r.check, &r.pattern).await } else { (String::new(), String::new()) };
            let ranks: Vec<(&str, u8)> = if matches!(r.check.as_str(), "notebook" | "album") {
                // Card 356 S3a: the shares fresh() gives (no comment role here: cam has none). My own
                // album's routes are the owner's alone. Lowest first, so the owner's delete or move
                // comes last and every other person is answered about a live item.
                let own_album = r.check == "album" && !r.pattern.starts_with("/api/photos/albums/{x}/");
                USERS
                    .iter()
                    .rev()
                    .map(|(u, rank)| (*u, if (own_album && *u != "ann") || *u == "cam" { 0 } else { *rank }))
                    .collect()
            } else if resource && r.check != "drive" {
                USERS.to_vec()
            } else if resource {
                USERS.iter().map(|(u, _)| (*u, if *u == "ann" { 4 } else { 0 })).collect()
            } else {
                Vec::new()
            };
            if resource {
                let min = need(&r.min);
                for (u, rank) in &ranks {
                    let uri = uri_for(r, &real, u);
                    let g = w.go(u, m, &uri).await;
                    checked += 1;
                    if g.status == 429 {
                        continue;
                    }
                    if *rank < min && !refused(&g) {
                        found.push((
                            key.clone(),
                            format!(
                                "{u} (below {}) got {}: {}",
                                r.min,
                                g.status,
                                String::from_utf8_lossy(&g.bytes).chars().take(80).collect::<String>()
                            ),
                        ));
                    } else if *rank >= min && *rank > 0 && m == "GET" && matches!(g.status, 401 | 403) {
                        found.push((key.clone(), format!("{u} (allowed, {}) got {}", r.min, g.status)));
                    }
                }
                if r.hidden {
                    for u in ["bob", "anon"] {
                        let a = w.go(u, m, &uri_for(r, &real, u)).await;
                        let b = w.go(u, m, &uri_for(r, &fake, u)).await;
                        checked += 1;
                        if !same_answer(&a, &b, [&real, &fake]) {
                            found.push((
                                key.clone(),
                                format!(
                                    "{u} can tell a real id from a made-up one: {} {:?} vs {} {:?}",
                                    a.status,
                                    String::from_utf8_lossy(&a.bytes).chars().take(50).collect::<String>(),
                                    b.status,
                                    String::from_utf8_lossy(&b.bytes).chars().take(50).collect::<String>()
                                ),
                            ));
                        }
                    }
                }
            } else {
                // No id in it: signed-out is refused (every row here), and a non-owner for admin rows.
                let who: Vec<&str> = if r.min == "admin" { vec!["anon", "ann", "eve", "cam", "vic", "bob"] } else { vec!["anon"] };
                for u in who {
                    let g = w.go(u, m, &r.pattern.replace("{x}", "x1")).await;
                    checked += 1;
                    if g.status != 429 && !refused(&g) {
                        found.push((
                            key.clone(),
                            format!(
                                "{u} (needs {}) got {}: {}",
                                r.min,
                                g.status,
                                String::from_utf8_lossy(&g.bytes).chars().take(80).collect::<String>()
                            ),
                        ));
                    }
                }
            }
        }
    }
    eprintln!("access sweep {label}: {checked} requests, {} findings", found.len());
    let allowed = |k: &str| KNOWN_GAPS.iter().any(|(kd, key, _)| kinds.contains(kd) && *key == k);
    let new: Vec<String> = found.iter().filter(|(k, _)| !allowed(k)).map(|(k, d)| format!("{k}: {d}")).collect();
    assert!(new.is_empty(), "access sweep {label}: gaps not in KNOWN_GAPS: {}", new.join(" ;; "));
    let stale: Vec<&str> =
        KNOWN_GAPS.iter().filter(|(kd, key, _)| kinds.contains(kd) && !found.iter().any(|(k, _)| k == key)).map(|(_, k, _)| *k).collect();
    assert!(stale.is_empty(), "access sweep {label}: KNOWN_GAPS entries that no longer happen, remove them: {stale:?}");
}

#[tokio::test]
async fn access_sweep_roles_files() {
    sweep(&["file"], "files").await;
}

#[tokio::test]
async fn access_sweep_roles_folders_and_drives() {
    sweep(&["folder", "drive"], "folders and drives").await;
}

/// Card 356 S3a: every notebook route, by role; a stranger can't tell a real notebook from a made-up one.
#[tokio::test]
async fn access_sweep_roles_notebooks() {
    sweep(&["notebook"], "notebooks").await;
}

/// Card 356 S3a: my own albums and albums shared by owner and id, by role; a stranger can't tell a
/// real album from a made-up one.
#[tokio::test]
async fn access_sweep_roles_albums() {
    sweep(&["album"], "albums").await;
}

#[tokio::test]
async fn access_sweep_roles_accounts() {
    sweep(&["account"], "accounts").await;
}
