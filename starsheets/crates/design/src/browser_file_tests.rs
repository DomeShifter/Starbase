//! The words and addresses Docs and Slides share, as each app had them before the move (card 349).

use crate::browser_file::{MadeCopy, api, home_address, kept, reason, restored_words, sign_in_address, title};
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
