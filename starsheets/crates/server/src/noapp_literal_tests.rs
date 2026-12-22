//! Card 335: a test builds its server with `App::for_test(store)` (testapp.rs), never by writing
//! out every field of `App`. This scan fails if a hand-written `App { .. }` literal shows up in a
//! test file. The allow-list is empty on purpose: a new field belongs in `AppBuilder::build`,
//! once, not in dozens of tests.
use std::path::Path;

/// Where a literal is allowed: nowhere. (testapp.rs builds the App for everyone else.)
const ALLOWED: &[&str] = &[];

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Lines in `text` that start an `App { store: ...` literal (any path before `App`).
fn literals(text: &str) -> Vec<usize> {
    let lines: Vec<&str> = text.lines().collect();
    let mut hits = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let Some(at) = l.find("App {") else { continue };
        let before = &l[..at];
        if before.ends_with("struct ") || before.ends_with("impl ") || before.ends_with("for ") || before.ends_with("Test") {
            continue;
        }
        if before.chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue; // TestApp {, Gapp { ...
        }
        if lines.get(i + 1).is_some_and(|n| n.trim_start().starts_with("store")) || l[at + 5..].trim_start().starts_with("store") {
            hits.push(i + 1);
        }
    }
    hits
}

#[test]
fn no_test_builds_an_app_by_hand() {
    let mut files = Vec::new();
    rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(files.len() > 100, "scanned too few files: {}", files.len());
    let mut bad = Vec::new();
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        // testapp.rs builds the App; this file talks about it; start.rs builds the real one.
        if ["testapp.rs", "noapp_literal_tests.rs", "start.rs"].contains(&name.as_str()) || ALLOWED.contains(&name.as_str()) {
            continue;
        }
        for line in literals(&std::fs::read_to_string(&f).unwrap()) {
            bad.push(format!("{name}:{line}"));
        }
    }
    assert!(bad.is_empty(), "use App::for_test(store).build() instead of an App literal: {bad:?}");
}

#[test]
fn the_scan_sees_a_literal() {
    assert_eq!(literals("let a = Arc::new(crate::App {\n    store: s,\n});").len(), 1);
    assert_eq!(literals("let a = Arc::new(App {\n    store: s,\n});").len(), 1);
    assert!(literals("let a = crate::App::for_test(s).build();").is_empty());
}
