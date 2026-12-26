//! The wrong-try limit (`login-user:<name>`, guard::LOGIN_USER) is ONE table for the whole test
//! process, so a test that COUNTS tries up to the limit must use a username no other test uses
//! (main_tests::too_many_wrong_passwords was red in 7 branches because it used "boss", which
//! other tests also fail logins as). `fresh_user()` hands out such a name, as `address()` does
//! for addresses; this file keeps tests from going back to a shared one.
//!
//! The same table counts more than sign-ins by username (`PER_PERSON`), and a sweep that asks
//! EVERY route uses all of those tries up without counting any (card 407: a sweep as "boss" typed
//! wrong device codes, and other tests' "boss" then got 429). So `all_routes`, the only way to the
//! list of routes, refuses a sweep signed in as anyone but a `fresh_user`.

use super::tests::{fresh_user, owned, owned_as};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

fn test_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).expect("the source folder is readable") {
        let p = e.expect("a folder entry is readable").path();
        if p.is_dir() {
            test_files(&p, out);
        } else if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with("_tests.rs")) {
            out.push(p);
        }
    }
}

/// Splits a test file into its functions (each chunk starts at a line holding `fn `).
fn functions(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if t.starts_with("fn ") || t.starts_with("async fn ") || t.starts_with("pub(crate) fn ") || t.starts_with("pub(crate) async fn ") {
            out.push(String::new());
        }
        if let Some(last) = out.last_mut() {
            last.push_str(line);
            last.push('\n');
        }
    }
    out
}

/// A function that counts wrong tries up to the limit: it asserts the 429 answer of a sign-in
/// path (login, a second-step code, the Photos unlock, linking a sign-in).
fn counts_tries(body: &str) -> bool {
    // It ASSERTS a 429 (a sweep that merely tolerates one is a victim, not a counter).
    let asserts_429 = body.lines().any(|l| l.contains("assert") && l.contains("429"));
    asserts_429 && ["/api/login", "/2fa/", "locked/unlock", "/api/oidc/link", "/api/me\""].iter().any(|p| body.contains(p))
}

#[test]
fn fresh_user_never_repeats_and_is_never_a_shared_name() {
    let names: HashSet<String> = (0..2000).map(|_| fresh_user("tmwp")).collect();
    assert_eq!(names.len(), 2000, "a repeated name would share a try limit");
    for shared in ["boss", "ann", "bob", "eve", "vic", "cat", "dan", "ben"] {
        assert!(!names.contains(shared));
    }
}

#[test]
fn every_test_that_counts_tries_to_the_limit_uses_its_own_username() {
    let mut files = Vec::new();
    test_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(files.len() > 20, "the scan found only {} test files", files.len());
    let (mut seen, mut bad) = (0, Vec::new());
    for f in &files {
        if f.ends_with("try_limit_names_tests.rs") {
            continue;
        }
        let src = std::fs::read_to_string(f).expect("a test file is readable");
        for body in functions(&src) {
            if !counts_tries(&body) {
                continue;
            }
            seen += 1;
            let name = body.lines().next().unwrap_or_default().trim().to_string();
            // Comments may name a shared user; only code counts.
            let code: String = body.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
            // No fresh_user at all, or a shared name written out as a quoted word (the test also calls
            // fresh_user for other names, so the call alone would not notice "boss" coming back).
            let shared = ["boss", "ann", "bob", "eve", "vic", "cat", "dan", "ben"].iter().any(|s| code.contains(&format!("\"{s}\"")));
            if !code.contains("fresh_user(") || shared {
                bad.push(format!("{}: {name}", f.display()));
            }
        }
    }
    // Positive control: the scan really sees the counting test (a scan that finds nothing proves nothing).
    assert!(seen >= 1, "the scan found no test that counts tries: it is blind");
    assert!(bad.is_empty(), "these tests count tries without a username of their own (use fresh_user): {}", bad.join(" ; "));
}

/// Everything the server counts by username, as the first word of its key in `guard::LIMITS`.
const PER_PERSON: [&str; 4] = [
    "device-code",  // wrong codes on the connect page, typed or allowed
    "grammar",      // grammar checks
    "link-preview", // link previews
    "login-user",   // wrong passwords and codes: signing in, one's own account, Photos' Locked, linking a sign-in
];

fn source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).expect("the source folder is readable") {
        let p = e.expect("a folder entry is readable").path();
        if p.is_dir() {
            source_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The first words of the keys made of a username in `src`: `format!("word:{}", <..username..>)`.
fn keys_by_name(src: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in src.lines() {
        for made in line.split("format!(\"").skip(1) {
            if let Some((word, rest)) = made.split_once(":{}\"")
                && rest.contains("username")
                && word.chars().all(|c| c.is_ascii_lowercase() || c == '-')
            {
                out.insert(word.to_string());
            }
        }
    }
    out
}

/// A new count by username must be known here, with what uses it up.
#[test]
fn every_count_by_username_is_known() {
    let mut files = Vec::new();
    source_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let (mut found, mut list_used_in) = (BTreeSet::new(), Vec::new());
    for f in &files {
        let src = std::fs::read_to_string(f).expect("a source file is readable");
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if name != "try_limit_names_tests.rs" && src.contains("include_str!(\"access_table.tsv\")") {
            list_used_in.push(name.clone());
        }
        if !name.ends_with("_tests.rs") && src.contains("LIMITS") {
            found.extend(keys_by_name(&src));
        }
    }
    assert_eq!(found, PER_PERSON.iter().map(|w| w.to_string()).collect::<BTreeSet<_>>(), "counts by username in the source, and the ones known here");
    let guard = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/guard.rs")).unwrap();
    let limits = guard.lines().filter(|l| l.starts_with("pub const ") && l.contains("_USER: Bucket")).count();
    assert_eq!(limits, PER_PERSON.len(), "a limit per person (guard.rs) that is not known here");
    assert_eq!(list_used_in, ["access_sweep_tests.rs"], "the list of routes is read through all_routes only, which refuses shared names");
}

/// A sweep over every route, signed in as a name other tests use, is refused before it asks anything.
#[tokio::test]
async fn a_sweep_over_every_route_refuses_a_shared_username() {
    use crate::access_sweep_tests::all_routes;
    let refused = |app: &crate::Shared, cookie: &str| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| all_routes(app, cookie))).is_err();
    let (app, _, boss) = owned().await;
    assert!(refused(&app, &boss), "a sweep signed in as \"boss\" uses up other tests' tries");
    assert!(refused(&app, "starbase_session=gone"), "a cookie that signs nobody in is a mistake, not a signed-out sweep");
    assert!(all_routes(&app, "").len() > 200, "signed out: nobody's tries");
    let (app, _, own) = owned_as(&fresh_user("sweeper")).await;
    assert!(all_routes(&app, &own).len() > 200, "a name of its own");
}

/// Sign-ins without a name: any number of tests that post one leave this test its own tries, and within
/// one test they still run out (card 335: a status table got 429 for 401 when other tests had used them up).
#[tokio::test]
async fn tries_without_a_name_are_not_shared_between_tests() {
    use crate::guard::{LIMITS, LOGIN_USER};
    let used_up = || {
        let n = (0..100).take_while(|_| LIMITS.take("login-user:", LOGIN_USER)).count();
        // Ten, less the one this test may have used itself (more if a slow machine refills one).
        assert!((9..100).contains(&n), "they run out: {n}");
    };
    std::thread::spawn(used_up).join().expect("another test");
    let (app, _, _) = owned().await;
    let nameless =
        async || super::tests::post(&app, &super::accounts_handover_tests::fresh_ip(), "/api/login", "", serde_json::json!({"a": 1})).await.status;
    assert_eq!(nameless().await, 401, "another test's tries are not mine");
    used_up();
    assert_eq!(nameless().await, 429, "the limit itself still holds for a sign-in without a name");
}
