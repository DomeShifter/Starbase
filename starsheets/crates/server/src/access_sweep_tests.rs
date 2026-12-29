//! Card 356 S1: the ACCESS TABLE (`access_table.tsv`) and three checks on it. Tests only: nothing
//! here changes what the server does, and the table is never read in production (`include_str!`
//! under cfg(test)); `lockstat::route_label` is untouched.
//!
//! 1. `access_sweep_table_is_well_formed`: every row parses, no duplicates.
//! 2. `access_sweep_table_matches_router_source`: the route words the router's source compares
//!    (`p[1] == "x"`, `(["files", id, "x"], "GET")`, `.route("/api/x")`, ...) are exactly the words the
//!    table names. A route added without a row, or a row for a route that is gone, fails here.
//!    (Word level: it cannot see a new METHOD or SHAPE made only of words already in the table.)
//!    `access_sweep_table_matches_the_route_table` (card 336 S5) compares the table with `ROUTES`
//!    itself, both ways, method by method.
//! 3. `access_sweep_roles_*`: for every `sweep=run` row, someone below the row's role is refused,
//!    and where `hidden=y` a stranger gets the same answer for a real id and a made-up one.
//!
//! Gaps found today that are not fixed here are in `KNOWN_GAPS`, each with its reason; a gap that
//! stops happening must be taken out (the test says so).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::Shared;
use crate::routes::{Owner, ROUTES, Route, Seg};
use crate::tests::{Got, cookie_of, owned, post, send};

const TABLE: &str = include_str!("access_table.tsv");

const METHODS: &[&str] = &["GET", "POST", "PUT", "DELETE", "PATCH"];
const CHECKS: &[&str] = &["file", "folder", "drive", "notebook", "album", "person", "upload", "job", "self", "admin", "public", "none"];
const MINS: &[&str] = &["none", "signin", "admin", "starter", "member", "View", "Comment", "Edit", "Manager", "Owner"];

/// Words the source scan finds that are not route words (file types, codecs, query keys, JSON keys).
/// It can hide no route that has a row in ROUTES: those are compared one by one, never by word
/// (`access_sweep_table_matches_the_route_table`). Still needed for the words handlers match below a
/// `Rest` or `Any` row.
const NOT_ROUTE_WORDS: &[&str] = &[
    "1",
    "23",
    "album",
    "all",
    "as_is",
    "begin",
    "changed",
    "close_call",
    "csv",
    "dark",
    "edit",
    "enabled",
    "end",
    "expires",
    "folder",
    "gif",
    "high",
    "imported",
    "jpeg",
    "jpg",
    "left",
    "libx264",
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
    "separate",
    "sface",
    "side",
    "size",
    "ttf",
    "txt",
    "username",
    "veryfast",
    "wasm",
    "webp",
    "with_me",
    "woff2",
    "xlsx",
    "yuv420p",
    // Commands of the program (main.rs).
    "photo-worker",
    "photos-decisions",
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
        assert!(["run", "own", "census"].contains(&c[5]), "line {n}: sweep must be run, own or census");
        for seg in c[1].split('/') {
            if seg.starts_with('{') {
                assert!(
                    ["{file}", "{drive}", "{notebook}", "{album}", "{person}", "{upload}", "{job}", "{token}", "{x}"].contains(&seg),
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
    // Card 336 S3: routes found through the route table (dispatch.rs) are named only in its rows,
    // not in an `if p[0] == ..` line, so every literal word of every row counts as a route word.
    for (i, r) in crate::routes::ROUTES.iter().enumerate() {
        for s in r.path {
            if let crate::routes::Seg::Lit(w) = s {
                words.entry(w.to_string()).or_insert_with(|| format!("routes.rs ROUTES[{i}]"));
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

/// Table rows main.rs answers itself, before ROUTES is read (the health check, the live connections).
const MAIN_ROUTES: &[&str] = &["/healthz", "/api/live", "/api/folders/live", "/api/here"];

/// ROUTES rows that are no route of their own: they only catch what the rows before them left over.
const LEFTOVER_ROWS: &[(&str, &str)] = &[
    ("oidc/**", "any other method or longer path: sso()'s 404"),
    ("devices/**", "any other method or longer path: device_api()'s 404"),
    ("photos/edits/**", "longer or shorter than edits/{file}: photos/routes.rs answers 404"),
    ("photos/export/**", "longer or shorter than export/{file}: photos/routes.rs answers 404"),
];

/// Routes with a row in ROUTES still to be listed in the table, by an open job. Remove each entry
/// once its rows are in (it is not checked for being out of date, so that job can land first or last).
const TO_BE_LISTED: &[(&str, &str)] = &[("backup/{}", "card 407 part 2 lists the backup acts one by one")];

/// A ROUTES path as text: `files/{}/docx`, `photos/**`.
fn shape(path: &[Seg]) -> String {
    let one = |s: &Seg| match s {
        Seg::Lit(w) => w.to_string(),
        Seg::Any => "{}".to_string(),
        Seg::Rest => "**".to_string(),
    };
    path.iter().map(one).collect::<Vec<_>>().join("/")
}

/// The path words of a table pattern, with a made-up id in each slot.
fn words_of(pattern: &str) -> Vec<String> {
    pattern.trim_start_matches("/api/").split('/').map(|s| if s.starts_with('{') { "a1b2".to_string() } else { s.to_string() }).collect()
}

/// What is wrong between the table's `(METHOD, pattern)` list and `routes`: a listed route that no
/// row answers, and a row (each method it names; any one method when it takes all) nobody listed.
fn table_against_routes(listed: &[(String, String)], routes: &[Route]) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut hit: BTreeSet<(usize, &str)> = BTreeSet::new();
    for (m, pattern) in listed.iter().filter(|(_, p)| !MAIN_ROUTES.contains(&p.as_str())) {
        let p = words_of(pattern);
        match routes.iter().position(|r| r.matches(m, &p)) {
            // The account family's catch-all rows have no handler: a request there is no route.
            Some(i) if routes[i].owner != Owner::Accounts => _ = hit.insert((i, m.as_str())),
            _ => wrong.push(format!("{m} {pattern} is in access_table.tsv but no row of ROUTES answers it")),
        }
    }
    for (i, r) in routes.iter().enumerate() {
        let shape = shape(r.path);
        if r.owner == Owner::Accounts || LEFTOVER_ROWS.iter().chain(TO_BE_LISTED).any(|(s, _)| *s == shape) {
            continue;
        }
        if r.methods.is_empty() && !hit.iter().any(|(at, _)| *at == i) {
            wrong.push(format!("/api/{shape} (any method) has a row in ROUTES but none in access_table.tsv"));
        }
        // HEAD is answered as its GET; the table lists the GET.
        for m in r.methods.iter().filter(|m| **m != "HEAD" && !hit.contains(&(i, **m))) {
            wrong.push(format!("{m} /api/{shape} has a row in ROUTES but none in access_table.tsv"));
        }
    }
    wrong
}

/// Card 336 S5: the access table against the route table itself, so a route is missed neither
/// because its word is also a file type or a JSON key (`docx`, `templates`) nor because the word is
/// already in the table with another method.
#[test]
fn access_sweep_table_matches_the_route_table() {
    let listed: Vec<(String, String)> = listed_routes().into_iter().map(|(m, p, _)| (m, p)).collect();
    let wrong = table_against_routes(&listed, ROUTES);
    assert!(wrong.is_empty(), "add the row with its check and role, or remove the one that is gone: {}", wrong.join(" ;; "));
    // Positive controls: with one route taken off either side, the same comparison names it.
    for (m, p) in [("POST", "/api/files/{file}/docx"), ("GET", "/api/link-preview/image"), ("GET", "/api/find-path")] {
        let less: Vec<_> = listed.iter().filter(|(lm, lp)| (lm.as_str(), lp.as_str()) != (m, p)).cloned().collect();
        let wrong = table_against_routes(&less, ROUTES);
        assert!(wrong.len() == 1 && wrong[0].contains("none in access_table.tsv"), "{m} {p} not listed: {wrong:?}");
    }
    let less: Vec<Route> = ROUTES.iter().filter(|r| shape(r.path) != "find-path").copied().collect();
    let wrong = table_against_routes(&listed, &less);
    assert_eq!(wrong, ["GET /api/find-path is in access_table.tsv but no row of ROUTES answers it"]);
}

#[test]
fn access_sweep_exceptions_are_still_true() {
    let main = include_str!("main.rs");
    for p in MAIN_ROUTES {
        assert!(
            main.contains(&format!("path == \"{p}\" {{")) || main.contains(&format!(".route(\"{p}\",")),
            "main.rs does not answer {p} itself any more"
        );
    }
    let all: Vec<(String, String)> = listed_routes().into_iter().map(|(m, p, _)| (m, p)).collect();
    for (s, why) in LEFTOVER_ROWS {
        assert!(ROUTES.iter().any(|r| shape(r.path) == *s), "{s} ({why}) is not a row of ROUTES any more");
        let taken = all.iter().find(|(m, p)| crate::routes::lookup(m, &words_of(p)).is_some_and(|r| shape(r.path) == *s));
        assert!(taken.is_none(), "{s} ({why}) is a route of its own now: {taken:?}");
    }
    for r in ROUTES.iter().flat_map(|r| r.path) {
        if let Seg::Lit(w) = r {
            assert!(!NOT_ROUTE_WORDS.contains(w), "\"{w}\" is a route word: take it out of NOT_ROUTE_WORDS");
        }
    }
}

// ---- who may do what ----

const USERS: [(&str, u8); 6] = [("ann", 4), ("eve", 3), ("cam", 2), ("vic", 1), ("bob", 0), ("anon", 0)];

fn need(min: &str) -> u8 {
    match min {
        "View" | "member" => 1,
        "Comment" => 2,
        "Edit" => 3,
        // The sweep's album has no Manager member, so only its owner reaches a Manager row.
        "Manager" | "Owner" => 4,
        _ => 0,
    }
}

/// Card 356 S3b: every route that takes a FILE id in its path, from the table (as `(METHOD, uri)`
/// with `{}` where the id goes), for the drive sweep. Replaces its hand-written lists.
pub(crate) fn file_id_routes() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for r in rows().iter().filter(|r| r.check == "file" && r.pattern.contains("{file}")) {
        let mut u = r.pattern.replace("{file}", "{}");
        let slot = if u.contains("/versions/{x}") {
            "v1"
        } else if u.contains("/kanban/{x}") || u.contains("/people/face/{x}") {
            "1"
        } else if u.contains("/photos/thumb/") {
            "256"
        } else {
            "x1"
        };
        u = u.replace("{x}", slot);
        if u.ends_with("/move") || u.ends_with("/copy") || u.ends_with("/docx") {
            u.push_str("?folder=bob");
        } else if u.ends_with("/rename") {
            u.push_str("?name=x.csv");
        }
        for m in &r.methods {
            out.push((m.clone(), u.clone()));
        }
    }
    out
}

/// Every `(METHOD, pattern, check)` of the table, to look at only: to ASK them, [`all_routes`].
fn listed_routes() -> Vec<(String, String, String)> {
    rows().into_iter().flat_map(|r| r.methods.into_iter().map(move |m| (m, r.pattern.clone(), r.check.clone()))).collect()
}

/// Card 407: every `(METHOD, pattern, check)` of the table, for a sweep that asks them all with
/// `cookie` (empty: signed out). Asking them all uses up that person's tries (a wrong device code,
/// a wrong password, link previews, ...), which the whole test process counts by username, so the
/// person must be a `fresh_user`: anyone else is refused here (`try_limit_names_tests.rs`).
pub(crate) fn all_routes(app: &Shared, cookie: &str) -> Vec<(String, String, String)> {
    if !cookie.is_empty() {
        let mut heads = axum::http::HeaderMap::new();
        heads.insert(axum::http::header::COOKIE, cookie.parse().unwrap());
        let who = crate::current_user(app, &heads).expect("the sweep's person is signed in").username;
        assert!(crate::tests::is_fresh(&who), "a sweep over every route signed in as {who:?} uses up tries other tests need: use fresh_user");
    }
    listed_routes()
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
    /// The face number kept for the last People row (the first slot of the face-picture route).
    face: std::cell::Cell<i64>,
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
    World { app, ip, ck, n: std::cell::Cell::new(0), face: std::cell::Cell::new(0) }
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
        // The face-picture route's first slot is a face number: the real one, kept for this row.
        let uri = uri.replace("/people/face/x1/", &format!("/people/face/{}/", self.face.get()));
        send(&self.app, &self.ip, method, &uri, &self.ck[who], stale, body).await
    }

    /// Photos on for ann's folder, and a real face kept on her picture `name` (as the face worker
    /// would): People and the face picture then answer from real data. Sets `self.face`.
    async fn keep_face(&self, name: &str, n: u32) {
        let on = send(&self.app, &self.ip, "POST", "/api/photos/enable?folder=ann", &self.ck["ann"], &[], b"{}".to_vec()).await;
        assert_eq!(on.status, 200, "photos on: {}", on.json);
        self.face.set(crate::photos::access_people_tests::seed_face(&self.app, &format!("ann/{name}"), n as usize).await);
    }

    /// A new picture of ann's own, in her Photos folder, with a real face kept on it: the face number.
    async fn photo_face(&self) -> i64 {
        let n = self.next();
        let name = format!("sweep{n}.jpg");
        let up = send(&self.app, &self.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder=ann"), &self.ck["ann"], &[], tiny_jpeg_n(n)).await;
        assert_eq!(up.status, 201, "upload: {}", up.json);
        self.keep_face(&name, n).await;
        self.face.get()
    }

    fn next(&self) -> u32 {
        self.n.set(self.n.get() + 1);
        self.n.get()
    }

    /// A new thing of this kind, shared with vic (view), cam (comment), eve (edit): (real, made-up).
    async fn fresh(&self, check: &str, pattern: &str) -> (String, String) {
        let n = self.next();
        // Card 356 S2: Photos rows get a real picture, so each answer is the route's own.
        let (name, bytes) = if pattern.starts_with("/api/photos/") {
            (format!("sweep{n}.jpg"), tiny_jpeg())
        } else if pattern.ends_with("/docx") {
            // Card 340 S2d: only a .doc/.rtf has this route, so its answers are the route's own.
            (format!("sweep{n}.rtf"), b"{\\rtf1 a}".to_vec())
        } else {
            (format!("sweep{n}.csv"), b"a,1\n".to_vec())
        };
        let people = json!({"people": {"vic": "view", "cam": "comment", "eve": "edit"}});
        let face_row = pattern.starts_with("/api/photos/people/face/");
        let bytes = if face_row || check == "person" { tiny_jpeg_n(n) } else { bytes };
        match check {
            // Card 356 S3a2: a person (here a loose face) of ann's own, in a picture Photos shows.
            "person" => {
                let f = self.photo_face().await;
                (format!("f{f}"), format!("f{}", f + 1_000_000))
            }
            "file" => {
                let up = send(&self.app, &self.ip, "POST", &format!("/api/files?name={name}&as_is=1&folder=ann"), &self.ck["ann"], &[], bytes).await;
                assert_eq!(up.status, 201, "upload: {}", up.json);
                let id = up.json["id"].as_str().unwrap().to_string();
                let sh = post(&self.app, &self.ip, &format!("/api/files/{id}/sharing"), &self.ck["ann"], people).await;
                assert_eq!(sh.status, 200, "share: {}", sh.json);
                if face_row {
                    self.keep_face(&name, n).await;
                }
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
    } else if r.check == "person" {
        "name"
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
            // Photos names its folder `folder`.
            let key = if u.starts_with("/api/photos") { "folder" } else { "path" };
            u = format!("{u}?{key}={}", enc(id));
            if u.contains("/folders/move") || u.contains("/folders/copy") {
                u.push_str(&format!("&to={}", enc(home)));
            }
        }
        "file" if u.ends_with("/move") || u.ends_with("/copy") || u.ends_with("/docx") => u.push_str(&format!("?folder={}", enc(home))),
        _ => {}
    }
    u
}

fn tiny_jpeg() -> Vec<u8> {
    tiny_jpeg_n(0)
}

/// Pictures that differ in content (n), so each has its own thumbnail key and its own face.
fn tiny_jpeg_n(n: u32) -> Vec<u8> {
    let img = image::RgbImage::from_fn(16, 16, |x, y| image::Rgb([(x * 16) as u8, (y * 16) as u8, if n == 0 { 90 } else { (n * 23 % 200) as u8 }]));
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
        // Card 356 S3b: every header too, not only the type. Not the date, nor the length (an id
        // echoed back differs in length between a person number and a made-up one; the body is compared).
        let mut heads: Vec<String> =
            g.headers.iter().filter(|(k, _)| *k != "date" && *k != "content-length").map(|(k, v)| format!("{k}: {v:?}")).collect();
        heads.sort();
        (g.status, t, heads)
    };
    norm(a) == norm(b)
}

async fn sweep(kinds: &[&str], label: &str) {
    let w = world().await;
    let mut found: Vec<(String, String)> = Vec::new(); // ("METHOD pattern", detail)
    let mut checked = 0;
    for r in rows().iter().filter(|r| r.sweep == "run") {
        let resource = matches!(r.check.as_str(), "file" | "folder" | "drive" | "notebook" | "album" | "person");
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
                USERS.iter().rev().map(|(u, rank)| (*u, if (own_album && *u != "ann") || *u == "cam" { 0 } else { *rank })).collect()
            } else if resource && !matches!(r.check.as_str(), "drive" | "person") {
                USERS.to_vec()
            } else if resource {
                // A drive, or a person (People are per account): the owner's alone.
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

/// Card 356 S3a2: every person/group route of People, by role (People are per account: a stranger
/// gets the same refusal for a real person and a made-up one).
#[tokio::test]
async fn access_sweep_roles_people() {
    sweep(&["person"], "people").await;
}

#[tokio::test]
async fn access_sweep_roles_accounts() {
    sweep(&["account"], "accounts").await;
}

/// Card 356 S3a2: what a stranger (a signed-in person with no picture of ann's) can do to ann's
/// People through every act, by person number or by face numbers in the body. Each answer is the
/// same for a real and a made-up number, nothing of ann's changes, and ann's own call (the
/// positive control) does change it, so a refusal is not a blind read.
#[tokio::test]
async fn access_sweep_people_acts_by_a_stranger() {
    stranger_acts(&world().await, false).await;
}

/// Card 356 S3a2 (review of #1120): the same, with ann and the stranger on ONE face model (no saved
/// folder choice), where the picture-visibility filter in `faces_in` is the only guard.
#[tokio::test]
async fn access_sweep_people_shared_face_model() {
    stranger_acts(&world().await, true).await;
}

async fn stranger_acts(w: &World, one_model: bool) {
    let (fa, fb) = (w.photo_face().await, w.photo_face().await);
    if one_model {
        let users = crate::auth::users(&w.app.store);
        let model = |name: &str| crate::mounts::face_model(&w.app.store, users.iter().find(|u| u.username == name), "m");
        assert_eq!(model("ann"), model("bob"), "set-up: ann and bob share one face model");
    }
    let (a, b) = (format!("f{fa}"), format!("f{fb}"));
    let fake = format!("f{}", fb + 1_000_000);
    let before = w.go("ann", "GET", "/api/photos/people").await;
    assert_eq!(before.status, 200, "{}", before.json);
    assert_eq!(before.json["groups"].as_array().map(Vec::len), Some(2), "ann has two people: {}", before.json);
    assert_eq!(w.go("ann", "GET", &format!("/api/photos/people/{a}")).await.status, 200, "positive control: ann opens her own");
    let body = |face: i64, into: &str| json!({"name": "Mallory", "into": into, "faces": [face], "face": face, "photos": [], "yes": true, "move_to_name": "Mallory"});
    let mut seen = 0;
    for who in ["bob", "anon"] {
        for act in ["name", "merge", "cover", "same", "same/open", "ignore", "notface", "remove", "take", "confirm", "unconfirm"] {
            let (real, made) = (format!("/api/photos/people/{a}/{act}"), format!("/api/photos/people/{fake}/{act}"));
            let (x, y) = (post_as(w, who, &real, body(fa, &b)).await, post_as(w, who, &made, body(fa, &b)).await);
            seen += 1;
            assert!(same_answer(&x, &y, [&fake, &a]), "{who} {act}: real {} {} vs made-up {} {}", x.status, x.json, y.status, y.json);
            assert!(x.status != 200 || x.json["changed"].as_i64().unwrap_or(0) == 0, "{who} {act} changed ann's people: {} {}", x.status, x.json);
        }
        for uri in [
            "/api/photos/people/faces/ignore",
            "/api/photos/people/faces/notface",
            "/api/photos/people/marked/unignore",
            "/api/photos/people/marked/regroup",
            "/api/photos/people/marked/isface",
            "/api/photos/people/marked/assign",
            "/api/photos/people/merge",
        ] {
            let g = post_as(w, who, uri, json!({"faces": [fa, fb], "ids": [a, b], "into": b})).await;
            seen += 1;
            assert!(refused(&g) || g.status == 400, "{who} {uri} got {} {}", g.status, g.json);
        }
    }
    let after = w.go("ann", "GET", "/api/photos/people").await;
    assert_eq!(before.json, after.json, "a stranger changed ann's people");
    // Positive control: ann's own merge, then a stranger's undo of it (real and made-up number: same refusal), then ann's own undo.
    let merged = post_as(w, "ann", "/api/photos/people/merge", json!({"ids": [a], "into": b})).await;
    assert_eq!(merged.status, 200, "{}", merged.json);
    let m = merged.json["merge"].as_i64().expect("merge number");
    let (x, y) = (
        post_as(w, "bob", &format!("/api/photos/people/merges/{m}/undo"), json!({})).await,
        post_as(w, "bob", &format!("/api/photos/people/merges/{}/undo", m + 1000), json!({})).await,
    );
    assert!(
        refused(&x) && same_answer(&x, &y, [&(m + 1000).to_string(), &m.to_string()]),
        "bob undo: {} {} vs {} {}",
        x.status,
        x.json,
        y.status,
        y.json
    );
    assert_eq!(post_as(w, "ann", &format!("/api/photos/people/merges/{m}/undo"), json!({})).await.status, 200, "ann's own undo");
    eprintln!("access sweep people acts: {seen} stranger calls");
}

async fn post_as(w: &World, who: &str, uri: &str, body: serde_json::Value) -> Got {
    send(&w.app, &w.ip, "POST", uri, &w.ck[who], &[], body.to_string().into_bytes()).await
}

// Card 356 S3b: uploads, jobs, public-token routes and websockets (the table's `own` rows).
#[path = "access_sweep_3b_tests.rs"]
pub(crate) mod sweep_3b;

// Photos' routes and checks, by the source.
#[path = "access_photos_tests.rs"]
mod sweep_photos;

// Folder names in every answer.
#[path = "access_sweep_names_tests.rs"]
mod sweep_names;

/// Card 356 S3b: a row marked `own` is swept by a test of its own, named in the last column
/// (`test:<name>`); that test must exist, so the mark can't outlive it.
#[test]
fn access_sweep_own_rows_name_a_real_test() {
    let (mine, drives) = (include_str!("access_sweep_3b_tests.rs"), include_str!("drives_sweep_tests.rs"));
    let mut n = 0;
    for l in TABLE.lines().filter(|l| l.split('\t').nth(5) == Some("own")) {
        let note = l.split('\t').nth(6).unwrap_or("");
        let name = note.split("test:").nth(1).map(|t| t.split_whitespace().next().unwrap_or("")).unwrap_or("");
        assert!(
            !name.is_empty() && (mine.contains(&format!("async fn {name}(")) || drives.contains(&format!("async fn {name}("))),
            "access_table.tsv: an `own` row must say `test:<name>` of a real test: {l}"
        );
        n += 1;
    }
    assert!(n >= 10, "the own rows went missing: {n}");
}
