//! Card 424: the role check every 10 s is a read, so the server answers it as whoever is signed in
//! now. `ask_role` only runs in a browser (testing/card424-sign-in-again-input.py runs it, with the
//! other person as viewer and with no access); this keeps its one guard in place.

#[test]
#[allow(clippy::expect_used)]
fn another_persons_role_never_reaches_the_page() {
    let source = include_str!("server.rs");
    let ask = &source[source.find("fn ask_role(").expect("ask_role")..];
    let ask = &ask[..ask.find("\n    }\n").expect("its end")];
    let asked = ask.find("let got = fetch(\"GET\", &url").expect("the ask");
    let guard = ask.find("page_person::answered_other").expect("an answer for somebody else is dropped");
    // The answer is judged before anything reads it.
    let used = ask.find("matches!(got").expect("the first use");
    assert!(asked < guard && guard < used, "{asked} {guard} {used}");
}

/// Card 349: a sign-in page before the server answers 200 as well. It tells no role: asked again, and the
/// page keeps the role it had (testing/card349-login-page-input.py, its `every` cases).
#[test]
#[allow(clippy::expect_used)]
fn a_page_that_tells_no_role_never_reaches_the_page() {
    let source = include_str!("server.rs");
    let ask = &source[source.find("fn ask_role(").expect("ask_role")..];
    let ask = &ask[..ask.find("\n    }\n").expect("its end")];
    let guard = ask.find("!tells_role(r.0, &r.2) => Err(").expect("such an answer is a failed ask");
    let used = ask.find("matches!(got").expect("the first use");
    assert!(guard < used, "{guard} {used}");
}

/// The file read again while somebody else, without access, is signed in: their "no access" must not
/// turn this page read-only.
#[test]
#[allow(clippy::expect_used)]
fn another_persons_refused_read_leaves_the_page_alone() {
    let source = include_str!("server.rs");
    let read = &source[..source.find("Couldn't open the presentation (").expect("the read")];
    let read = &read[read.rfind("fetch(").expect("the ask")..];
    assert!(read.contains("page_person::answered_other"), "{read}");
}
