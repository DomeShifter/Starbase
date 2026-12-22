//! The wrong-try limit (`login-user:<name>`, guard::LOGIN_USER) is ONE table for the whole test
//! process, so a test that COUNTS tries up to the limit must use a username no other test uses
//! (main_tests::too_many_wrong_passwords was red in 7 branches because it used "boss", which
//! other tests also fail logins as). `fresh_user()` hands out such a name, as `address()` does
//! for addresses; this file keeps tests from going back to a shared one.

use super::tests::fresh_user;
use std::collections::HashSet;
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
