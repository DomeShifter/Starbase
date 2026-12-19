//! Card 336 S1: the route table (routes.rs) agrees with the stages that still decide by hand,
//! and every first path word the server answers has a row.
use super::*;
use crate::routes::{self, Body as Kind, Owner, ROUTES, Route, Seg, SignIn};

const METHODS: &[&str] = &["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"];

fn words(p: &[&str]) -> Vec<String> {
    p.iter().map(|s| s.to_string()).collect()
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
        let want = before_sign_in(p);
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
        assert_eq!(r.body, body_kind(m, &p), "{m} /api/{}: body limit", p.join("/"));
        let file = !before_sign_in(&p) && takes_a_file(m, &p);
        assert_eq!(r.body == Kind::File, file, "{m} /api/{}: takes_a_file says {file}", p.join("/"));
    }
    assert!(compared > 100, "compared {compared} samples");
}

#[test]
fn the_body_limit_names_each_kind() {
    // Positive controls: the hand stages do give every kind the table uses.
    let cases: [(&str, &[&str], Kind); 11] = [
        ("POST", &["files"], Kind::File),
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
        assert_eq!(body_kind(m, &p), want, "{m} /api/{}", p.join("/"));
        assert_eq!(routes::lookup(m, &p).map(|r| r.body), Some(want), "{m} /api/{}: the row", p.join("/"));
    }
}

#[test]
fn rows_agree_with_the_list_cache() {
    let own = own_samples();
    let mut reads_that_change = 0;
    for (r, m, p) in &own {
        let want = listcache::may_change(m, p);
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
    // accounts(): its top-level arms only (deeper arms match words after the first).
    for w in after(item(main, "async fn accounts(", "\n}\n"), "\n        ([\"") {
        out.push((w, "accounts"));
    }
    let route = item(store, "    pub fn route(&self, method", "\n    }\n");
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
        ("notes", "handle_inner"),
        ("connect", "handle_inner"),
        ("new", "handle_paths"),
        ("templates", "template_upload"),
        ("login", "accounts"),
        ("avatar", "accounts"),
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
    let route = item(store, "    pub fn route(&self, method", "\n    }\n");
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
