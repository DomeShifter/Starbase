//! Photos in the access table, by the source: a new route needs a row, and a new check of its own beside the
//! one place that answers who may see a picture (photos/visible.rs) needs a reason.
//!
//! Not seen: what only the handler behind an arm tells apart, by method or by the last word of the address
//! (`match act`: albums.rs and shared_albums.rs `change`, people.rs `mark_faces`, `marked` and `change`). A new word
//! there needs its own test: album_owner_tests.rs, shared_albums_tests.rs and `access_sweep_people_acts_by_a_stranger`
//! have the ones of today.

use super::*;

/// The arms of Photos: (file, code, rows of the table).
const ARMS: &str = include_str!("photo_arms.tsv");

/// The source under photos/ without tests and comments: (file, its lines).
fn photos_source() -> Vec<(String, Vec<String>)> {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/photos");
    let mut files = Vec::new();
    source_files(&top, &mut files);
    files.sort();
    let one = |f: PathBuf| {
        let text = std::fs::read_to_string(&f).unwrap();
        let tests = |i: usize| {
            let next = text[i..].lines().nth(2).unwrap_or("");
            (next.starts_with("mod ") || next.starts_with("pub(crate) mod ")) && next.trim_end().ends_with('{')
        };
        let end = text.match_indices("\n#[cfg(test)]\n").map(|(i, _)| i).find(|i| tests(*i)).unwrap_or(text.len());
        let lines = text[..end].lines().map(|l| l.trim().to_string()).filter(|l| !l.starts_with("//")).collect();
        (f.strip_prefix(&top).unwrap().to_string_lossy().replace('\\', "/"), lines)
    };
    files.into_iter().map(one).collect()
}

/// The code of a line that chooses by method or path, `None` for any other line.
fn arm(t: &str) -> Option<&str> {
    let b = t.as_bytes();
    let method = METHODS.iter().any(|m| t.contains(&format!("\"{m}\"")));
    let part = t.match_indices("p[").any(|(i, _)| {
        (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'))
            && b.get(i + 2).is_some_and(u8::is_ascii_digit)
            && b.get(i + 3) == Some(&b']')
    });
    let compares = ["==", "!=", "matches!", "contains("].iter().any(|c| t.contains(c));
    let by_length = b.first().is_some_and(u8::is_ascii_digit) && t.contains(" => ") && t.contains("(app");
    (t.starts_with('(') && method || part && t.contains('"') && compares || by_length).then(|| t.split(" => ").next().unwrap_or(t))
}

fn listed_arms() -> Vec<(String, String, String)> {
    let rows = ARMS.lines().filter(|l| !l.starts_with('#') && !l.is_empty());
    rows.map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        assert_eq!(c.len(), 3, "photo_arms.tsv: want 3 columns: {l}");
        (c[0].to_string(), c[1].to_string(), c[2].to_string())
    })
    .collect()
}

/// What of `a` is not in `b`, each as often as it is there.
fn beyond(a: &[(String, String)], b: &[(String, String)]) -> Vec<String> {
    let mut left = b.to_vec();
    let mut out = Vec::new();
    for x in a {
        match left.iter().position(|y| y == x) {
            Some(i) => _ = left.swap_remove(i),
            None => out.push(format!("{}: {}", x.0, x.1)),
        }
    }
    out
}

#[test]
fn every_photos_route_has_a_row() {
    let source: Vec<(String, String)> =
        photos_source().iter().flat_map(|(f, ls)| ls.iter().filter_map(|l| arm(l)).map(|a| (f.clone(), a.to_string()))).collect();
    let arms = listed_arms();
    let known: Vec<(String, String)> = arms.iter().map(|(f, a, _)| (f.clone(), a.clone())).collect();
    let new = beyond(&source, &known);
    assert!(new.is_empty(), "a route of Photos nobody listed: give it a row in access_table.tsv, then name that row in photo_arms.tsv: {new:#?}");
    let gone = beyond(&known, &source);
    assert!(gone.is_empty(), "photo_arms.tsv names code that is gone: {gone:#?}");
    // Each arm's rows are in the table, and each row has its arm.
    let named: BTreeSet<String> = arms.iter().filter(|(_, _, r)| r != "-").flat_map(|(_, _, r)| r.split(';').map(str::to_string)).collect();
    let photos = |p: &str| p == "/api/photos" || p.starts_with("/api/photos/");
    let table: BTreeSet<String> = listed_routes().into_iter().filter(|(_, p, _)| photos(p)).map(|(m, p, _)| format!("{m} {p}")).collect();
    assert_eq!(named.difference(&table).collect::<Vec<_>>(), Vec::<&String>::new(), "no row in access_table.tsv");
    assert_eq!(table.difference(&named).collect::<Vec<_>>(), Vec::<&String>::new(), "no arm in photo_arms.tsv");
}

/// The rows of Photos are asked, not only listed.
#[test]
fn every_photos_row_is_asked() {
    let only_listed: Vec<String> =
        rows().iter().filter(|r| r.pattern.starts_with("/api/photos") && r.sweep == "census").map(|r| r.pattern.clone()).collect();
    assert!(only_listed.is_empty(), "{only_listed:?}");
}

const CHECKS_COUNTED: [&str; 6] = ["file_role(", "folder_role(", "Access::new(", "photo_allowed(", "Access::cached(", "with_locked("];

/// How often each file asks by itself, in the order of [`CHECKS_COUNTED`]. This list may only get shorter: a new
/// place asks photos/visible.rs.
const OWN_CHECKS: &[(&str, [usize; 6])] = &[
    ("album_handover.rs", [0, 0, 1, 0, 0, 0]),
    ("albums.rs", [3, 0, 3, 2, 2, 0]),
    ("edits.rs", [2, 0, 2, 0, 0, 0]),
    ("events.rs", [0, 0, 0, 0, 1, 0]),
    ("export.rs", [2, 2, 2, 0, 0, 0]),
    ("keep_merge.rs", [0, 1, 1, 0, 0, 0]),
    ("keep_moves.rs", [0, 0, 1, 0, 0, 0]),
    ("library.rs", [0, 0, 0, 0, 3, 0]),
    ("locked.rs", [1, 0, 1, 0, 0, 1]),
    ("lookalike_cache.rs", [0, 0, 0, 0, 1, 0]),
    ("lookalike_route.rs", [0, 0, 1, 0, 0, 0]),
    ("people.rs", [1, 0, 1, 1, 1, 1]),
    ("routes.rs", [1, 2, 3, 3, 1, 0]),
    ("scan_now.rs", [0, 1, 2, 1, 0, 0]),
    ("shared_albums.rs", [3, 0, 2, 1, 3, 0]),
    ("shared_all.rs", [2, 1, 1, 0, 0, 0]),
    ("shared_page.rs", [0, 0, 1, 0, 0, 0]),
];

#[test]
fn photos_asks_who_may_see_a_picture_in_one_place() {
    let count = |t: &str, what: &str| {
        t.match_indices(what).filter(|(i, _)| *i == 0 || !(t.as_bytes()[i - 1].is_ascii_alphanumeric() || t.as_bytes()[i - 1] == b'_')).count()
    };
    let found: Vec<(String, [usize; 6])> = photos_source()
        .into_iter()
        .filter(|(f, _)| f != "visible.rs")
        .map(|(f, ls)| (f, CHECKS_COUNTED.map(|w| ls.iter().map(|l| count(l, w)).sum())))
        .filter(|(_, n)| n.iter().any(|n| *n > 0))
        .collect();
    let known: Vec<(String, [usize; 6])> = OWN_CHECKS.iter().map(|(f, n)| (f.to_string(), *n)).collect();
    assert_eq!(found, known, "more: ask photos/visible.rs instead; fewer: well done, lower the number here ({CHECKS_COUNTED:?})");
}
