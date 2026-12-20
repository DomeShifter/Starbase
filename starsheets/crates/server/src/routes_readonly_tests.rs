//! Card 390 S4c: the guard over the route table's "only reads" mark. Every request but a GET
//! (HEAD, OPTIONS) counts as a change (it dates the kept Look-alikes answer and the Drive's kept
//! lists) unless its row is listed below, with the reason it writes nothing. A new row is made by
//! `row`/`store`/`media`/`photos`, which all give `Lists::OnWrite`, so a new POST can never only
//! read by default: marking one means adding it here, with its reason, in review.

use super::{Lists, ROUTES, Route, Seg, changes_list, is_change, lookup};

/// The only rows that never count as a change: (method, path, why it writes nothing). The reason
/// must be the row's own `Lists::ReadsOnly` text, word for word.
pub(crate) const READS_ONLY: &[(&str, &str, &str)] = &[
    (
        "POST",
        "photos/duplicates/preview",
        "what Keep would do, written nowhere: reads the copies, their details files and the index (keep_merge::preview_now)",
    ),
    (
        "POST",
        "photos/tags/describe",
        "ranks the asker's own pictures by a phrase: reads the index; the phrase model and its answers are kept in memory only (tags_api::describe)",
    ),
];

const METHODS: &[&str] = &["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"];

fn words(p: &str) -> Vec<String> {
    p.split('/').map(str::to_string).collect()
}

/// Whether `method` on `p` is one of the listed rows (routes_tests' frozen list-cache answers
/// leave these out).
pub(crate) fn listed(method: &str, p: &[String]) -> bool {
    READS_ONLY.iter().any(|(m, path, _)| *m == method && words(path) == p)
}

fn path_of(r: &Route) -> Option<String> {
    r.path.iter().map(|s| if let Seg::Lit(w) = s { Some(*w) } else { None }).collect::<Option<Vec<_>>>().map(|v| v.join("/"))
}

/// Sample paths for a row: each word, an id for `Any`, nothing and one word for `Rest`.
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

#[test]
fn only_listed_rows_read_only_and_every_other_write_is_a_change() {
    // Every row marked as only reading is listed, with the same reason, on named methods (never
    // GET, which is no change anyway, and never "any method") and a path of plain words.
    let mut marked = vec![];
    for (i, r) in ROUTES.iter().enumerate() {
        let Lists::ReadsOnly(why) = r.lists else { continue };
        assert!(!r.methods.is_empty(), "row {i}: only reading needs named methods");
        let path = path_of(r).unwrap_or_else(|| panic!("row {i}: only reading needs a path of plain words, not {:?}", r.path));
        for m in r.methods {
            assert!(
                READS_ONLY.iter().any(|(lm, lp, lw)| lm == m && *lp == path && *lw == why),
                "row {i} ({m} {path}) only reads but is not listed with its reason in READS_ONLY"
            );
            marked.push((*m, path.clone()));
        }
        assert!(!why.trim().is_empty(), "row {i}: give the reason");
    }
    // Each listed request reaches its own marked row, and counts as no change for either cache.
    for (m, path, _) in READS_ONLY {
        let p = words(path);
        assert!(marked.iter().any(|(mm, pp)| mm == m && pp == path), "{m} {path} is listed but no row marks it");
        assert!(matches!(lookup(m, &p).map(|r| r.lists), Some(Lists::ReadsOnly(_))), "{m} {path}: an earlier row takes it");
        assert!(!is_change(m, &p), "{m} {path} counts as a change for Look-alikes");
        assert!(!changes_list(m, &p), "{m} {path} dates the Drive's kept lists");
        // The same path by any other write method stays a change.
        for other in METHODS.iter().filter(|x| !matches!(**x, "GET" | "HEAD") && *x != m) {
            assert!(is_change(other, &p), "{other} {path} must stay a change");
        }
    }
    // Every other request but a read counts as a change (positive control: the probe reaches
    // thousands of samples, every row's).
    let mut writes = 0;
    for r in ROUTES {
        let methods: &[&str] = if r.methods.is_empty() { METHODS } else { r.methods };
        for m in methods.iter().filter(|m| !matches!(**m, "GET" | "HEAD")) {
            for p in samples(r) {
                if listed(m, &p) {
                    continue;
                }
                writes += 1;
                assert!(is_change(m, &p), "{m} /api/{} does not count as a change", p.join("/"));
                assert!(changes_list(m, &p), "{m} /api/{} does not date the lists", p.join("/"));
            }
        }
    }
    assert!(writes > 100, "only {writes} write samples checked");
    // No row: a change (fails closed). Reads never are.
    assert!(is_change("POST", &words("nosuch/thing")));
    assert!(!is_change("GET", &words("photos/duplicates/preview")));
    assert!(!is_change("HEAD", &words("files")));
    assert!(!is_change("OPTIONS", &words("photos/tags/describe")));
}
