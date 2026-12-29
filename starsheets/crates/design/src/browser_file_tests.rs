//! The words and addresses Docs and Slides share, as each app had them before the move (card 349).

use crate::browser_file::{
    FOREIGN, MadeCopy, api, home_address, is_a_file, kept, names, ours, reason, restored_words, said, sign_in_address, tells_role, title,
};
use std::future::Future as _;
use std::task::{Context, Poll, Waker};

#[test]
fn s349g_reason_is_the_servers_words_or_the_status() {
    for (code, body, want) in [
        (403, r#"{"error":"you can view this file but not change it"}"#, "you can view this file but not change it"),
        (409, r#"{"error":"changed elsewhere","version":"v2","folder":"Plans"}"#, "changed elsewhere"),
        (400, r#"{"error":""}"#, ""),
        (500, r#"{"error":null}"#, "error 500"),
        (500, r#"{"error":{"why":"x"}}"#, "error 500"),
        (404, r#"{"ok":false}"#, "error 404"),
        (502, "<html>Bad Gateway</html>", "error 502"),
        (0, "", "error 0"),
    ] {
        assert_eq!(reason(code, body.as_bytes()), want, "{code} {body}");
    }
    assert_eq!(reason(500, &[0xff, 0xfe]), "error 500");
}

#[test]
fn s349g_title_is_the_name_without_its_ending() {
    for (name, app, want) in [
        ("Plan.docx", "Docs", "Plan - Starbase Docs"),
        ("Plan.pptx", "Slides", "Plan - Starbase Slides"),
        ("Plan v1.2.docx", "Docs", "Plan v1.2 - Starbase Docs"),
        ("Plan", "Slides", "Plan - Starbase Slides"),
        (".hidden", "Docs", " - Starbase Docs"),
        ("", "Docs", " - Starbase Docs"),
    ] {
        assert_eq!(title(name, app), want, "{name}");
    }
}

#[test]
fn s349g_addresses_lead_to_the_home_page_beside_the_app() {
    assert_eq!(api("api/files/abc"), "../api/files/abc");
    assert_eq!(home_address(""), "../");
    assert_eq!(home_address("Plans/Été & co"), "../?dir=Plans%2F%C3%89t%C3%A9%20%26%20co");
    assert_eq!(sign_in_address("/docs/?file=a1&x=(b)"), "../?next=%2Fdocs%2F%3Ffile%3Da1%26x%3D(b)");
    let words = "\"Plan.docx\" was restored. Your changes from before that are kept as \"Plan (conflicted copy).docx\".";
    assert_eq!(restored_words("Plan.docx", "\"Plan (conflicted copy).docx\""), words);
}

/// What the server answers to each try for a copy of "Plan.docx" in `folder`: what came of it, and the
/// folders that were asked. Nothing waits, so one look at the future is enough.
fn copy_made(folder: &str, answers: &[Result<(u16, &str), &str>]) -> (Result<Result<MadeCopy, String>, String>, Vec<String>) {
    let asked = std::cell::RefCell::new(Vec::new());
    let post = async |folder: &str| {
        let answer = answers[asked.borrow().len()];
        asked.borrow_mut().push(folder.to_string());
        answer.map(|(code, body)| (code, body.as_bytes().to_vec())).map_err(str::to_string)
    };
    let done = std::pin::pin!(kept(folder, "Plan.docx", post)).poll(&mut Context::from_waker(Waker::noop()));
    let Poll::Ready(done) = done else { panic!("it waits for something") };
    (done, asked.into_inner())
}

/// The way of every copy, from the first folder to what it is called.
#[test]
fn s349g_copy_goes_beside_the_file_or_to_own_files() {
    let (there, own) = (r#"{"id":"c1","name":"Plan (2).docx","folder":"ada/Team"}"#, r#"{"id":"c2","name":"Plan.docx","folder":"bob"}"#);
    let is = |id: &str, name: &str, words: &str, body: &str| MadeCopy { id: id.into(), name: name.into(), words: words.into(), body: body.into() };
    for code in [200, 201] {
        let want = is("c1", "Plan (2).docx", "\"Plan (2).docx\"", there);
        assert_eq!(copy_made("ada/Team", &[Ok((code, there))]), (Ok(Ok(want)), vec!["ada/Team".into()]), "{code}: beside it");
    }
    for code in [403, 404] {
        let want = is("c2", "Plan.docx", "\"Plan.docx\" in your own files", own);
        let asked = vec!["ada/Team".to_string(), String::new()];
        assert_eq!(copy_made("ada/Team", &[Ok((code, "{}")), Ok((201, own))]), (Ok(Ok(want)), asked), "{code}: own files");
    }
    let nameless = is("c3", "Plan.docx", "\"Plan.docx\"", r#"{"id":"c3"}"#);
    assert_eq!(copy_made("ada/Team", &[Ok((201, r#"{"id":"c3"}"#))]).0, Ok(Ok(nameless)), "an answer without a name: the one asked for");
}

/// No step that fails is taken for a copy, and only a closed or missing folder leads to a second one.
#[test]
fn s349g_copy_that_failed_says_why() {
    let full = r#"{"error":"disk full"}"#;
    for (folder, answers, want, tries) in [
        ("ada/Team", &[Ok((500, full))][..], Ok("disk full"), 1),
        ("ada/Team", &[Ok((409, full))], Ok("disk full"), 1),
        ("ada/Team", &[Ok((401, "{}"))], Ok("error 401"), 1),
        ("", &[Ok((403, full))], Ok("disk full"), 1),
        ("ada/Team", &[Ok((403, "{}")), Ok((500, full))], Ok("disk full"), 2),
        ("ada/Team", &[Ok((404, "{}")), Ok((403, "{}"))], Ok("error 403"), 2),
        ("ada/Team", &[Err("no network")], Err("no network"), 1),
        ("ada/Team", &[Ok((403, "{}")), Err("no network")], Err("no network"), 2),
    ] {
        let (got, asked) = copy_made(folder, answers);
        let want = want.map(|why| Err(why.to_string())).map_err(str::to_string);
        assert_eq!((got, asked.len()), (want, tries), "{folder:?} {answers:?}");
    }
}

/// Something before the server may answer for it (a sign-in page): nothing was made then.
#[test]
fn s349g_answer_without_an_id_is_no_copy() {
    for body in ["<html>Sign in</html>", "", "{}", r#"{"id":""}"#, r#"{"id":null,"name":"Plan.docx"}"#, r#"{"id":7}"#] {
        for code in [200, 201] {
            assert_eq!(copy_made("", &[Ok((code, body))]).0, Ok(Err("the answer names no file".into())), "{code} {body}");
            assert!(matches!(copy_made("ada/Team", &[Ok((403, "{}")), Ok((code, body))]).0, Ok(Err(_))), "{code} {body}: own files");
        }
    }
}

/// What the server answers to each request that stores something (0.1 to now), and what the apps ask of it.
const REAL: [(&str, u16, &str, &[&str]); 14] = [
    (
        "a save",
        200,
        r#"{"folder":"ada","last_save":{"at":1766900000,"by":"Ada","you":true},"name":"Plan.docx","version":"18c5a1f2b3d4e5f6-1f40"}"#,
        &["version"],
    ),
    ("a save on an old server", 200, r#"{"folder":"","name":"Plan.docx","version":"18c5a1f2b3d4e5f6-1f40"}"#, &["version"]),
    ("a commenter's save", 200, r#"{"folder":"ada","ids":{"3":7},"left_out":0,"name":"Plan.docx","version":"18c5a1f2b3d4e5f6-1f41"}"#, &["version"]),
    ("a board's save", 200, r#"{"folder":"","name":"Plan.board","stamps":{},"version":"18c5a1f2b3d4e5f6-2a"}"#, &["version"]),
    ("a new file", 201, r#"{"folder":"ada","id":"0123456789abcdef","name":"Plan.docx","version":"18c5a1f2b3d4e5f6-1f40"}"#, &["id", "version"]),
    (
        "the first save of a .doc",
        201,
        r#"{"beside":true,"folder":"ada","id":"0123456789abcdef","name":"Plan.docx","version":"18c5a1f2b3d4e5f6-1f40"}"#,
        &["id", "version"],
    ),
    ("a copy", 200, r#"{"id":"0123456789abcdef","name":"Copy of Plan.docx"}"#, &["id"]),
    ("a large file's copy", 200, r#"{"job":"0123456789ab","moving":true,"path":"ada/Copy of Plan.docx"}"#, &["job"]),
    ("a picture's edits", 200, r#"{"etag":"0123456789abcdef","thumb_v":"18c5a1f2"}"#, &["etag"]),
    ("a picture's edits taken away", 200, r#"{"etag":"none","thumb_v":"18c5a1f2"}"#, &["etag"]),
    ("a picture's details", 200, r#"{"etag":"0123456789abcdef"}"#, &["etag"]),
    ("a picture's details emptied", 200, r#"{"etag":"none"}"#, &["etag"]),
    ("an edited picture's copy", 201, r#"{"folder":"Photos","id":"0123456789abcdef","name":"Sea.jpg","path":"Photos/Sea.jpg"}"#, &["id"]),
    ("a notebook's save", 200, r#"{"etag":"18c5a1f2b3d4e5f6-9","ok":true}"#, &["etag"]),
];

#[test]
fn s349h_the_servers_own_answers_are_kept_as_they_came() {
    for (what, code, body, needs) in REAL {
        let answer = Ok((code, body.as_bytes().to_vec()));
        assert_eq!(ours(answer.clone(), needs), answer, "{what}");
    }
    // A refusal and a lost connection are nobody's to change, whatever is in them.
    for answer in [Ok((409, br#"{"error":"changed elsewhere"}"#.to_vec())), Ok((401, vec![])), Ok((500, b"<html>".to_vec())), Err("cut".to_string())]
    {
        assert_eq!(ours(answer.clone(), &["version"]), answer);
    }
}

#[test]
fn s349h_a_page_that_says_yes_stored_nothing() {
    for (code, body) in [
        (200, "<html>Sign in</html>"),
        (201, "<html>Sign in</html>"),
        (200, ""),
        (204, ""),
        (200, "{}"),
        (200, r#"{"ok":true}"#),
        (200, r#"["version"]"#),
        (200, r#"{"version":""}"#),
        (200, r#"{"version":null}"#),
        (200, r#"{"version":3}"#),
        (200, r#"{"id":"0123456789abcdef"}"#),
    ] {
        assert_eq!(ours(Ok((code, body.into())), &["version"]), Err(FOREIGN.to_string()), "{code} {body}");
    }
    assert!(!names(br#"{"version":"18c5-1f"}"#, &["id", "version"]), "a new file needs its id too");
    assert!(!FOREIGN.contains("Reload"), "reloading would lose what is on the page");
}

#[test]
fn s349h_an_old_version_is_the_servers_or_an_office_file() {
    assert!(is_a_file(true, b"{\\rtf1"), "an old .rtf, named by the server");
    assert!(is_a_file(true, b""), "an empty version is one");
    assert!(is_a_file(false, b"PK\x03\x04"), "a proxy may leave the name out");
    assert!(!is_a_file(false, b"<html>Sign in</html>"));
    assert!(!is_a_file(false, b""));
}

#[test]
fn s349h_said_is_the_servers_reason_or_why_nothing_came() {
    assert_eq!(said(&Ok(500), br#"{"error":"disk full"}"#), "disk full");
    assert_eq!(said(&Ok(502), b"<html>"), "error 502");
    assert_eq!(said(&Err(FOREIGN.to_string()), b""), FOREIGN);
}

#[test]
fn s349h_a_page_that_says_yes_tells_no_role() {
    for role in ["owner", "edit", "comment", "view", "a word of a later version"] {
        assert!(tells_role(200, format!(r#"{{"folder":false,"people":[],"you":"{role}"}}"#).as_bytes()), "{role}");
    }
    for body in ["<html>Sign in</html>", "", "{}", r#"{"you":""}"#, r#"{"you":null}"#, r#"{"you":true}"#, r#"{"moving":true}"#] {
        assert!(!tells_role(200, body.as_bytes()), "{body}");
    }
    for code in [403, 404] {
        assert!(tells_role(code, br#"{"error":"You can't open that."}"#), "taken away: {code}");
    }
}

/// Who is signed in is told by Starbase's own answer only: a Wi-Fi's sign-in page answers 200 too.
#[test]
fn only_starbase_tells_who_is_signed_in() {
    use crate::browser_file::tells_who;
    assert!(tells_who(200, br#"{"auth":true,"signed_in":false,"user":null}"#) && tells_who(200, br#"{"signed_in":true}"#));
    for (status, body) in [(200, "<html>Sign in to the Wi-Fi</html>"), (200, "{}"), (200, ""), (502, r#"{"signed_in":true}"#), (401, "")] {
        assert!(!tells_who(status, body.as_bytes()), "{status} {body}");
    }
}
