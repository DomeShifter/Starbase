//! Card 336: the route table (routes.rs) and the stages that read it (S2) give the same answers
//! as the hand lists they replaced (kept below, frozen, as `legacy_*`), and every first path word
//! the server answers has a row.
use super::*;
use crate::routes::{self, Body as Kind, Owner, ROUTES, Route, Seg, SignIn};

const METHODS: &[&str] = &["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"];

fn words(p: &[&str]) -> Vec<String> {
    p.iter().map(|s| s.to_string()).collect()
}

// What the server's stages decide today, through the code they really run.
fn stage_before_sign_in(m: &str, p: &[String]) -> bool {
    routes::before_sign_in(m, p)
}
fn stage_body(m: &str, p: &[String]) -> Kind {
    routes::body(m, p)
}
fn stage_changes_list(m: &str, p: &[String]) -> bool {
    listcache::may_change(m, p)
}
fn stage_label(m: &str, p: &[String]) -> String {
    lockstat::route_label(m, &format!("/api/{}", p.join("/")))
}

// The hand lists the stages used before card 336 S2, frozen word for word: the table must keep
// giving their answers (a behaviour-neutral move).
fn legacy_takes_a_file(m: &str, p: &[String]) -> bool {
    let p: Vec<&str> = p.iter().map(String::as_str).collect();
    matches!(
        (m, p.as_slice()),
        ("POST", ["files"]) | ("PUT", ["files", _]) | ("POST", ["files", _, "add-sheets"]) | ("PUT", ["files", "uploads", _]) | ("PUT", ["notes", _])
            // Card 340 S2d (added after the freeze): a `.doc`/`.rtf`'s first Save carries a `.docx`.
            | ("POST", ["files", _, "docx"])
    )
}
fn legacy_before_sign_in(p: &[String]) -> bool {
    matches!(
        p.first().map(String::as_str),
        Some("info" | "setup" | "way-in" | "signup" | "login" | "logout" | "me" | "users" | "storage" | "oidc" | "devices")
    )
}
fn legacy_body_kind(m: &str, p: &[String]) -> Kind {
    if !legacy_before_sign_in(p) && legacy_takes_a_file(m, p) {
        return Kind::File;
    }
    if p.len() == 3 && p[0] == "photos" && (p[1] == "edits" || p[1] == "export") {
        return Kind::PhotosEdit;
    }
    if m == "POST" && p.len() == 1 && p[0] == "avatar" {
        return Kind::Avatar;
    }
    Kind::Small
}
fn legacy_may_change(method: &str, p: &[String]) -> bool {
    method != "GET" || (p.first().is_some_and(|f| f == "files") && p.len() == 2)
}
const LEGACY_PHOTOS_ROUTES: &[&str] = &[
    "albums",
    "background",
    "disable",
    "duplicates",
    "edits",
    "enable",
    "events",
    "export",
    "faces",
    "have",
    "info",
    "lookalikes",
    "map",
    "people",
    "places",
    "rotate",
    "scan",
    "shared",
    "status",
    "tags",
    "thumb",
    "tiles",
];
fn legacy_label(method: &str, path: &str) -> String {
    let mut seg = path.split('/').filter(|s| !s.is_empty());
    let a = seg.next().unwrap_or("");
    let b = seg.next().unwrap_or("");
    match seg.next() {
        Some(c) if a == "api" && b == "photos" && LEGACY_PHOTOS_ROUTES.contains(&c) => format!("{method} /{a}/{b}/{c}"),
        _ => format!("{method} /{a}/{b}"),
    }
}

/// Requests the frozen lists are compared on: every row's samples, each with odd words added
/// after it, every word any row or the Photos list names, alone and with more after it, and words
/// no row knows.
fn probes() -> Vec<(&'static str, Vec<String>)> {
    let mut paths: Vec<Vec<String>> = vec![vec![], words(&["no-such-route"]), words(&["no-such-route", "x"])];
    for r in ROUTES {
        for p in samples(r) {
            for extra in [&[][..], &["x"][..], &["x", "y"][..], &["add-sheets"][..], &["raw"][..]] {
                paths.push([p.clone(), words(extra)].concat());
            }
        }
        for s in r.path {
            if let Seg::Lit(w) = s {
                paths.push(words(&[w]));
                paths.push(words(&[w, "x"]));
                paths.push(words(&["photos", w, "x"]));
            }
        }
    }
    for w in LEGACY_PHOTOS_ROUTES.iter().chain(&["locked", "secretname", "edits", "export"]) {
        for tail in [&[][..], &["x"][..], &["x", "y"][..]] {
            paths.push([words(&["photos", w]), words(tail)].concat());
        }
    }
    paths.sort();
    paths.dedup();
    let mut out = vec![];
    for m in METHODS {
        for p in &paths {
            out.push((*m, p.clone()));
        }
    }
    out
}

#[test]
fn the_stages_give_the_frozen_answers() {
    let probes = probes();
    assert!(probes.len() > 2000, "compared {} requests", probes.len());
    let (mut early, mut files, mut edits, mut avatars, mut reads, mut words) = (0, 0, 0, 0, 0, 0);
    for (m, p) in &probes {
        let at = format!("{m} /api/{}", p.join("/"));
        let want = legacy_before_sign_in(p);
        early += usize::from(want);
        assert_eq!(stage_before_sign_in(m, p), want, "{at}: before sign-in");
        let want = legacy_body_kind(m, p);
        files += usize::from(want == Kind::File);
        edits += usize::from(want == Kind::PhotosEdit);
        avatars += usize::from(want == Kind::Avatar);
        // A public link (two words or more) is answered before the body stage and reads its own
        // 4 KiB form; every other request gets the stage's limit.
        let public = routes::lookup(m, p).is_some_and(|r| r.owner == Owner::Public);
        assert!(!public || (p[0] == "public" && p.len() >= 2), "{at}: a public link row on a path handle_inner does not answer first");
        assert_eq!(stage_body(m, p), if public { Kind::Form } else { want }, "{at}: body limit");
        // Card 390 S4c moved this pin on purpose: the rows listed as only reading
        // (`routes::readonly_tests::READS_ONLY`, which pins them) no longer date the lists.
        let want = legacy_may_change(m, p) && !routes::readonly_tests::listed(m, p);
        reads += usize::from(*m == "GET" && want);
        assert_eq!(stage_changes_list(m, p), want, "{at}: list cache");
        let path = format!("/api/{}", p.join("/"));
        let want = legacy_label(m, &path);
        words += usize::from(want.matches('/').count() == 3);
        assert_eq!(stage_label(m, p), want, "{at}: lock log name");
    }
    // Positive controls: every kind of answer is among the probes.
    for (n, what) in [
        (early, "before sign-in"),
        (files, "file"),
        (edits, "photos edit"),
        (avatars, "avatar"),
        (reads, "GET that changes the list"),
        (words, "Photos word"),
    ] {
        assert!(n > 0, "no probe gets {what}");
    }
}

/// The text of `src` from `start` to the first `end` after it, or "" when `start` is gone.
fn part<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let Some(at) = src.find(start) else { return "" };
    let len = src[at..].find(end).unwrap_or(src.len() - at);
    &src[at..at + len]
}

/// Card 336 S2: the stages read the table; the hand lists they used are gone, so a new endpoint
/// is added in one place.
#[test]
fn the_stages_keep_no_hand_lists() {
    let main = include_str!("main.rs");
    let listcache = include_str!("listcache.rs");
    let lockstat = include_str!("lockstat.rs");
    for (src, start, end, hand_list) in [
        (main, "fn before_sign_in(", "\n}\n", "Some(\"info\""),
        (main, "fn takes_a_file(", "\n}\n", "(\"PUT\", [\"notes\", _])"),
        (main, "fn body_kind(", "\n}\n", "== \"avatar\""),
        (main, "fn body_kind(", "\n}\n", "\"edits\""),
        (listcache, "pub fn may_change(", "\n}\n", "== \"files\""),
        (lockstat, "pub fn route_label(", "\n}\n", "PHOTOS_ROUTES"),
        (lockstat, "const PHOTOS_ROUTES", "];", "\"albums\""),
    ] {
        assert!(!part(src, start, end).contains(hand_list), "{start} still decides from its own list ({hand_list})");
    }
    // Positive control: the same reader finds a hand list that is still there (the gate's arms).
    assert!(part(include_str!("gate.rs"), "async fn gate(", "\n}\n").contains("([\"bin\", ..], _)"), "the reader is blind");
}

/// Sample paths for a row: each word as written, an id for `Any`, nothing and one word for `Rest`.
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

/// Every (method, path) sample that resolves to its own row (a narrower row before it may take
/// some of a family's samples; those are checked as that row's).
fn own_samples() -> Vec<(&'static Route, &'static str, Vec<String>)> {
    let mut out = vec![];
    for r in ROUTES {
        let methods: &[&str] = if r.methods.is_empty() { METHODS } else { r.methods };
        for m in methods {
            for p in samples(r) {
                if routes::lookup(m, &p).is_some_and(|hit| std::ptr::eq(hit, r)) {
                    out.push((r, *m, p));
                }
            }
        }
    }
    out
}

#[test]
fn every_row_is_reachable() {
    assert!(ROUTES.len() > 40, "the table lists the server's route families ({} rows)", ROUTES.len());
    let own = own_samples();
    for (i, r) in ROUTES.iter().enumerate() {
        assert!(own.iter().any(|(hit, ..)| std::ptr::eq(*hit, r)), "row {i} ({:?}) is hidden by the rows before it", r.path);
        assert!(r.path.iter().rev().skip(1).all(|s| *s != Seg::Rest), "row {i}: Rest only last");
    }
}

#[test]
fn rows_agree_with_before_sign_in() {
    let own = own_samples();
    assert!(own.len() > 100, "compared {} samples", own.len());
    for (r, m, p) in &own {
        let want = legacy_before_sign_in(p);
        assert_eq!(r.sign_in == SignIn::Before, want, "{m} /api/{}: before_sign_in says {want}, the row says {:?}", p.join("/"), r.sign_in);
    }
}

#[test]
fn rows_agree_with_the_body_limit() {
    let mut compared = 0;
    for (r, m, p) in own_samples() {
        // Open rows are answered before the body stage (the public form reads its own 4 KiB).
        if r.sign_in == SignIn::Open {
            assert_eq!(r.body == Kind::Form, r.owner == Owner::Public, "{m} /api/{}", p.join("/"));
            continue;
        }
        compared += 1;
        assert_eq!(r.body, legacy_body_kind(m, &p), "{m} /api/{}: body limit", p.join("/"));
        let file = !legacy_before_sign_in(&p) && legacy_takes_a_file(m, &p);
        assert_eq!(r.body == Kind::File, file, "{m} /api/{}: takes_a_file says {file}", p.join("/"));
    }
    assert!(compared > 100, "compared {compared} samples");
}

#[test]
fn the_body_limit_names_each_kind() {
    // Positive controls: the hand stages do give every kind the table uses.
    let cases: [(&str, &[&str], Kind); 12] = [
        ("POST", &["files"], Kind::File),
        ("POST", &["files", "x", "docx"], Kind::File),
        ("PUT", &["files", "x"], Kind::File),
        ("POST", &["files", "x", "add-sheets"], Kind::File),
        ("PUT", &["files", "uploads", "x"], Kind::File),
        ("PUT", &["notes", "x"], Kind::File),
        ("PUT", &["photos", "edits", "x"], Kind::PhotosEdit),
        ("POST", &["photos", "export", "x"], Kind::PhotosEdit),
        ("POST", &["avatar"], Kind::Avatar),
        ("GET", &["avatar"], Kind::Small),
        ("POST", &["login"], Kind::Small),
        ("GET", &["files"], Kind::Small),
    ];
    for (m, p, want) in cases {
        let p = words(p);
        assert_eq!(stage_body(m, &p), want, "{m} /api/{}", p.join("/"));
        assert_eq!(routes::lookup(m, &p).map(|r| r.body), Some(want), "{m} /api/{}: the row", p.join("/"));
    }
}

#[test]
fn rows_agree_with_the_list_cache() {
    let own = own_samples();
    let mut reads_that_change = 0;
    for (r, m, p) in &own {
        // Card 390 S4c: the listed read-only rows are left out on purpose (pinned by readonly_tests).
        let want = legacy_may_change(m, p) && !routes::readonly_tests::listed(m, p);
        reads_that_change += usize::from(*m == "GET" && want);
        assert_eq!(r.changes_list(m), want, "{m} /api/{}: may_change says {want}", p.join("/"));
    }
    // Positive control: a GET that changes the list (a document opened) is among the samples.
    assert!(reads_that_change > 0, "no GET sample changes the list");
}

#[test]
fn an_unknown_route_has_no_row() {
    assert!(routes::lookup("GET", &words(&["no-such-route"])).is_none());
    assert!(routes::lookup("GET", &[]).is_none());
    // Positive control: the same lookup finds a real one.
    assert_eq!(routes::lookup("GET", &words(&["files", "x"])).map(|r| r.owner), Some(Owner::Store));
}

/// The text of the item that starts at `start` up to the first `end` after it.
fn item<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
    let at = src.find(start).unwrap_or_else(|| panic!("{start:?} not found: has it been renamed?"));
    let len = src[at..].find(end).unwrap_or_else(|| panic!("no end for {start:?}"));
    &src[at..at + len]
}

/// Every quoted word right after `prefix` in `text`.
fn after(text: &str, prefix: &str) -> Vec<String> {
    text.match_indices(prefix).filter_map(|(i, _)| text[i + prefix.len()..].split('"').next().map(str::to_string)).collect()
}

/// The first path words the server answers today, read from the code that answers them.
fn answered_words() -> Vec<(String, &'static str)> {
    let main = include_str!("main.rs");
    let store = include_str!("store.rs");
    let mut out: Vec<(String, &'static str)> = vec![];
    let inner = item(main, "async fn handle_inner(", "\n}\n");
    for w in after(inner, "p[0] == \"").into_iter().chain(after(inner, "== Some(\"")).chain(after(inner, "path == \"/api/")) {
        out.push((w, "handle_inner"));
    }
    for w in after(item(main, "async fn handle_paths(", "\n}\n"), "path() == \"/api/") {
        out.push((w, "handle_paths"));
    }
    for w in after(item(main, "fn template_upload(", "\n}\n"), "!= Some(\"") {
        out.push((w, "template_upload"));
    }
    // (Card 336 S4b-3b: `accounts()` in main.rs is gone; every account arm sits in accounts/*.rs,
    // read below, and `dispatch::route` hands the rows over by owner, naming no words.)
    // Card 336 S4a: the session arms (login, signup, ...) moved to accounts/session.rs.
    for w in after(item(include_str!("accounts/session.rs"), "pub(crate) async fn route(", "\n}\n"), "\n        ([\"") {
        out.push((w, "accounts/session.rs"));
    }
    // Card 336 S4b-1: the library and folders arms moved to accounts/library.rs.
    for w in after(item(include_str!("accounts/library.rs"), "pub(crate) async fn route(", "\n}\n"), "\n        ([\"") {
        out.push((w, "accounts/library.rs"));
    }
    // Card 336 S4b-2: the people arms moved to accounts/people.rs.
    for w in after(item(include_str!("accounts/people.rs"), "pub(crate) async fn route(", "\n}\n"), "\n        ([\"") {
        out.push((w, "accounts/people.rs"));
    }
    // Card 336 S4b-3a: single sign-on and desktop-app sign-in moved to accounts/sso.rs and
    // accounts/device_api.rs (their arms sit in `sso()` and `device_api()`).
    for w in after(item(include_str!("accounts/sso.rs"), "async fn sso(", "\n}\n"), "\n        ([\"") {
        out.push((w, "accounts/sso.rs"));
    }
    for w in after(item(include_str!("accounts/device_api.rs"), "async fn device_api(", "\n}\n"), "\n        ([\"") {
        out.push((w, "accounts/device_api.rs"));
    }
    // Card 701: Store::route only looks for a repeated request; its words are in route_new.
    let route = item(store, "    fn route_new(&self, asked", "\n    }\n");
    for w in after(route, "Some(\"").into_iter().chain(after(route, "p[0] == \"")) {
        out.push((w, "Store::route"));
    }
    for (src, name) in [
        (include_str!("grammar.rs"), "grammar.rs"),
        (include_str!("contentsearch.rs"), "contentsearch.rs"),
        (include_str!("findpath.rs"), "findpath.rs"),
        (include_str!("photos/locked.rs"), "photos/locked.rs"),
        (include_str!("photos/routes.rs"), "photos/routes.rs"),
    ] {
        for w in after(src, "p[0] != \"").into_iter().chain(after(src, "p.first().map(String::as_str) != Some(\"")) {
            out.push((w, name));
        }
    }
    out
}

#[test]
fn every_answered_word_has_a_row() {
    let found = answered_words();
    // Positive control: the reader sees words from each place it reads.
    for (w, from) in [
        ("files", "handle_inner"),
        // (card 336 S3: notes, drives, backup and media are found through their rows now, so
        // handle_inner no longer names them.)
        ("public", "handle_inner"),
        ("connect", "handle_inner"),
        ("new", "handle_paths"),
        ("templates", "template_upload"),
        ("login", "accounts/session.rs"),
        ("avatar", "accounts/library.rs"),
        ("users", "accounts/people.rs"),
        ("signup", "accounts/people.rs"),
        ("oidc", "accounts/sso.rs"),
        ("devices", "accounts/device_api.rs"),
        ("folders", "Store::route"),
        ("transfers", "Store::route"),
        ("grammar", "grammar.rs"),
        ("photos", "photos/routes.rs"),
    ] {
        assert!(found.iter().any(|(fw, ff)| fw == w && *ff == from), "the reader missed {w:?} in {from}: {found:?}");
    }
    for (w, from) in &found {
        let has = ROUTES.iter().any(|r| starts_with(r, w));
        assert!(has, "/api/{w} is answered by {from} but has no row in routes.rs");
    }
}

/// Whether the row's first word is `w`.
fn starts_with(r: &Route, w: &str) -> bool {
    matches!(r.path.first(), Some(Seg::Lit(x)) if *x == w)
}

#[test]
fn store_rows_name_their_gate() {
    let store = include_str!("store.rs");
    let route = item(store, "    fn route_new(&self, asked", "\n    }\n");
    let words = after(route, "Some(\"");
    assert!(words.len() >= 5, "Store::route words: {words:?}");
    for (i, r) in ROUTES.iter().enumerate() {
        assert!(r.owner != Owner::Store || r.gate.is_some(), "row {i} ({:?}): a store row names its gate", r.path);
    }
    for w in &words {
        let has = ROUTES.iter().any(|r| r.owner == Owner::Store && r.gate.is_some() && starts_with(r, w));
        assert!(has, "/api/{w} reaches Store::route: it needs a store row with its gate");
    }
}

/// Card 336 S5: the check that runs while building sees a store row without a rule.
#[test]
fn a_store_row_without_a_rule_does_not_build() {
    assert!(routes::store_rows_name_a_rule(ROUTES));
    let files = *routes::lookup("POST", &words(&["files"])).unwrap();
    assert!(routes::store_rows_name_a_rule(&[files]), "positive control");
    assert!(!routes::store_rows_name_a_rule(&[files, Route { gate: None, ..files }]));
    assert!(routes::store_rows_name_a_rule(&[Route { gate: None, owner: Owner::Photos, ..files }]), "only the store's rows need one");
}

/// Card 336 S4a: each session arm has its own narrow row (owner Session, read before sign-in, small
/// body); any other method or longer path stays with the accounts family row.
#[test]
fn session_rows() {
    let owner = |m: &str, p: &[&str]| routes::lookup(m, &words(p)).map(|r| format!("{:?}", r.owner));
    let session = Some("Session".to_string());
    let family = Some("Accounts".to_string());
    for (m, p) in [("GET", "info"), ("POST", "setup"), ("POST", "way-in"), ("POST", "signup"), ("POST", "login"), ("POST", "logout"), ("POST", "me")]
    {
        assert_eq!(owner(m, &[p]), session, "{m} /api/{p}: its own row");
        let r = routes::lookup(m, &words(&[p])).unwrap();
        assert_eq!((r.sign_in, r.body), (SignIn::Before, Kind::Small), "{m} /api/{p}");
        // Not the same request: another method, or more words, is still the family's.
        let other = if m == "GET" { "POST" } else { "GET" };
        assert_eq!(owner(other, &[p]), family, "{other} /api/{p}: the family row");
        assert_eq!(owner(m, &[p, "x"]), family, "{m} /api/{p}/x: the family row");
    }
    // Their neighbours are not taken: settings are not the session's (S4b-2: they have their own
    // People rows, see `people_rows`; devices and single sign-on stay with accounts()).
    let people = Some("People".to_string());
    assert_eq!(owner("GET", &["me", "settings"]), people);
    assert_eq!(owner("GET", &["signup", "settings"]), people);
    assert_eq!(owner("POST", &["me", "2fa", "start"]), people);
    assert_eq!(owner("GET", &["devices", "code"]), Some("Devices".to_string()));
}

/// Card 336 S2 review: a thumbnail put on `files/uploads/thumb` is the per-file media route (the
/// word `uploads` is an id there), so it gets the small body limit, not the upload's file limit.
#[test]
fn a_put_on_uploads_thumb_gets_the_small_body_limit() {
    let p = words(&["files", "uploads", "thumb"]);
    assert_eq!(stage_body("PUT", &p), Kind::Small);
    assert_eq!(routes::lookup("PUT", &p).map(|r| r.owner), Some(Owner::Media));
    // Positive control: a real upload under the same first words does take a file.
    assert_eq!(stage_body("PUT", &words(&["files", "uploads", "x"])), Kind::File);
}

/// Card 336 S4b-1: each library/folders arm has its own row (owner Library, signed in, small body;
/// a new avatar picture has the avatar body). Another method on a narrow arm stays with the
/// accounts family row; avatar and words answer every method themselves.
#[test]
fn library_rows() {
    let owner = |m: &str, p: &[&str]| routes::lookup(m, &words(p)).map(|r| format!("{:?}", r.owner));
    let library = Some("Library".to_string());
    let family = Some("Accounts".to_string());
    let narrow: &[(&str, &[&str])] = &[
        ("POST", &["library-folders"]),
        ("GET", &["library-paths"]),
        ("PATCH", &["library-paths", "drive", "x"]),
        ("PUT", &["library-roots"]),
        ("DELETE", &["server-folders", "notice"]),
        ("GET", &["home-start"]),
        ("POST", &["link-preview", "settings"]),
        ("GET", &["link-preview"]),
        ("GET", &["link-preview", "image"]),
        ("POST", &["bin-purge"]),
    ];
    for (m, p) in narrow {
        assert_eq!(owner(m, p), library, "{m} /api/{}: its own row", p.join("/"));
        let r = routes::lookup(m, &words(p)).unwrap();
        assert_eq!((r.sign_in, r.body), (SignIn::Needed, Kind::Small), "{m} /api/{}", p.join("/"));
    }
    // Not the same request: another method (or a longer path) is still the family's.
    for (m, p) in [
        ("GET", &["library-folders"][..]),
        ("POST", &["library-roots"]),
        ("PUT", &["server-folders", "x"]),
        ("POST", &["home-start"]),
        ("DELETE", &["link-preview", "settings"]),
        ("POST", &["link-preview"]),
        ("GET", &["link-preview", "settings", "x"]),
        ("PUT", &["bin-purge"]),
    ] {
        assert_eq!(owner(m, p), family, "{m} /api/{}: the family row", p.join("/"));
    }
    // Every method per path against the OLD accounts() arm patterns (origin/main): the library row
    // takes exactly the methods the arm listed (library-paths includes DELETE: the arm answered it
    // with 404 after the sign-in check), the family row keeps the rest.
    let old_arms: &[(&[&str], &[&str])] = &[
        (&["library-folders"], &["POST"]),
        (&["library-paths"], &["GET", "POST", "PATCH", "DELETE"]),
        (&["library-paths", "drive", "x"], &["GET", "POST", "PATCH", "DELETE"]),
        (&["server-folders"], &["GET", "POST", "DELETE"]),
        (&["server-folders", "notice"], &["GET", "POST", "DELETE"]),
        (&["home-start"], &["GET"]),
        (&["library-roots"], &["GET", "PUT"]),
        (&["link-preview", "settings"], &["GET", "POST"]),
        (&["link-preview"], &["GET"]),
        (&["link-preview", "image"], &["GET"]),
        (&["bin-purge"], &["GET", "POST"]),
    ];
    for (p, takes) in old_arms {
        for m in METHODS {
            let want = if takes.contains(m) { &library } else { &family };
            assert_eq!(&owner(m, p), want, "{m} /api/{}: as the old arm", p.join("/"));
        }
    }
    // Avatar and words: every method, own rows; a new picture takes the avatar body.
    for m in METHODS {
        assert_eq!(owner(m, &["avatar"]), library, "{m} /api/avatar");
        assert_eq!(owner(m, &["avatar", "boss"]), library, "{m} /api/avatar/boss");
        assert_eq!(owner(m, &["words"]), library, "{m} /api/words");
        assert_eq!(owner(m, &["words", "import"]), library, "{m} /api/words/import");
        assert_eq!(owner(m, &["words", "change"]), library, "{m} /api/words/change");
    }
    assert_eq!(routes::lookup("POST", &words(&["avatar"])).map(|r| r.body), Some(Kind::Avatar));
    assert_eq!(routes::lookup("GET", &words(&["avatar", "boss"])).map(|r| r.body), Some(Kind::Small));
    // Their neighbours are not taken.
    assert_eq!(owner("GET", &["users"]), Some("People".to_string()));
    assert_eq!(owner("POST", &["signup", "settings"]), Some("People".to_string()));
    assert_eq!(owner("GET", &["devices", "code"]), Some("Devices".to_string()));
}

/// Card 336 S4b-2: each people arm has its own row (owner People, read before sign-in, small body),
/// exactly as wide as the old `accounts()` arm: every method on every path against the OLD arm
/// patterns (origin/main). What the arm did not answer stays with the accounts family row.
#[test]
fn people_rows() {
    let owner = |m: &str, p: &[&str]| routes::lookup(m, &words(p)).map(|r| format!("{:?}", r.owner));
    let people = Some("People".to_string());
    let family = Some("Accounts".to_string());
    let old_arms: &[(&[&str], &[&str])] = &[
        (&["signup", "settings"], &["GET", "POST"]),
        (&["me", "2fa", "start"], &["POST"]),
        (&["me", "2fa", "on"], &["POST"]),
        (&["me", "2fa", "anything"], &["POST"]),
        (&["users", "2fa"], &["DELETE"]),
        (&["me", "settings"], &["GET", "POST"]),
        (&["me", "appearance"], &["POST"]),
        (&["users"], &["GET", "POST", "DELETE"]),
        (&["users", "removal"], &["GET", "POST"]),
        (&["users", "sso"], &["DELETE"]),
        (&["users", "password"], &["POST"]),
    ];
    for (p, takes) in old_arms {
        for m in METHODS {
            let want = if takes.contains(m) { &people } else { &family };
            assert_eq!(&owner(m, p), want, "{m} /api/{}: as the old arm", p.join("/"));
            if takes.contains(m) {
                let r = routes::lookup(m, &words(p)).unwrap();
                assert_eq!((r.sign_in, r.body), (SignIn::Before, Kind::Small), "{m} /api/{}", p.join("/"));
            }
        }
    }
    // A longer or shorter path is not the arm's: the family keeps it (a 404 from accounts()).
    for p in [
        &["me", "2fa"][..],
        &["me", "2fa", "start", "x"],
        &["me", "settings", "x"],
        &["me", "appearance", "x"],
        &["signup", "settings", "x"],
        &["users", "x"],
        &["users", "2fa", "x"],
        &["users", "removal", "x"],
        &["users", "sso", "x"],
        &["users", "password", "x"],
    ] {
        for m in METHODS {
            assert_eq!(owner(m, p), family, "{m} /api/{}: the family row", p.join("/"));
        }
    }
    // Their neighbours are not taken: sign-in and sign-up stay with the session rows, devices and
    // single sign-on with the family row.
    assert_eq!(owner("POST", &["me"]), Some("Session".to_string()));
    assert_eq!(owner("POST", &["signup"]), Some("Session".to_string()));
    assert_eq!(owner("GET", &["devices", "code"]), Some("Devices".to_string()));
    assert_eq!(owner("GET", &["oidc", "login"]), Some("Sso".to_string()));
}

/// Card 336 S4b-3a: single sign-on and desktop-app sign-in each have a row per arm (owner Sso /
/// Devices, read before sign-in, small body) exactly as wide as the old `sso()` / `device_api()` arm,
/// and a Rest row after them that keeps every other method and longer path with the same handler (its
/// last arm answered 404). Positive control: a word that is in neither is not theirs.
#[test]
fn sso_and_devices_rows() {
    let owner = |m: &str, p: &[&str]| routes::lookup(m, &words(p)).map(|r| format!("{:?}", r.owner));
    let (sso, dev) = (Some("Sso".to_string()), Some("Devices".to_string()));
    for m in METHODS {
        // Every method and every longer path under oidc/ and devices/ is the handler's.
        for p in [&["oidc"][..], &["oidc", "x"], &["oidc", "login", "x"], &["oidc", "x", "y", "z"]] {
            assert_eq!(owner(m, p), sso, "{m} /api/{}", p.join("/"));
            let r = routes::lookup(m, &words(p)).unwrap();
            assert_eq!((r.sign_in, r.body), (SignIn::Before, Kind::Small), "{m} /api/{}", p.join("/"));
        }
        for p in [&["devices", "x"][..], &["devices", "start", "x"], &["devices", "x", "y", "z"]] {
            assert_eq!(owner(m, p), dev, "{m} /api/{}", p.join("/"));
            let r = routes::lookup(m, &words(p)).unwrap();
            assert_eq!((r.sign_in, r.body), (SignIn::Before, Kind::Small), "{m} /api/{}", p.join("/"));
        }
        assert_eq!(owner(m, &["devices"]), dev, "{m} /api/devices");
    }
    for (m, p) in [
        ("GET", &["oidc", "login"][..]),
        ("POST", &["oidc", "link"]),
        ("GET", &["oidc", "callback"]),
        ("POST", &["oidc", "unlink"]),
        ("POST", &["devices", "start"]),
        ("POST", &["devices", "poll"]),
        ("GET", &["devices", "code"]),
        ("POST", &["devices", "approve"]),
        ("GET", &["devices"]),
        ("DELETE", &["devices"]),
    ] {
        let want = if p[0] == "oidc" { &sso } else { &dev };
        assert_eq!(&owner(m, p), want, "{m} /api/{}", p.join("/"));
        // The narrow row (not the Rest row after it) answers: it is the first one that matches.
        let r = routes::lookup(m, &words(p)).unwrap();
        assert!(!r.path.iter().any(|s| matches!(s, Seg::Rest)), "{m} /api/{}: the arm's own row", p.join("/"));
    }
    // Positive control: other families are not taken.
    assert_eq!(owner("GET", &["users"]), Some("People".to_string()));
    assert_ne!(owner("GET", &["connect"]), sso);
}
