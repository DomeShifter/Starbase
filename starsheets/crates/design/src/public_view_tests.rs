//! Card 355 S3c: the public viewer's reply parsing and state machine.
use super::*;

const META: &str = r#"{"name":"Budget.xlsx","app":"sheets","download":false}"#;

/// A viewer that has opened its document (`meta` then `content` both answered).
fn shown() -> PublicView<String> {
    let mut v = PublicView::new();
    v.meta_reply(200, META, 0.0);
    v.content_reply(200, Some("the workbook".to_string()));
    assert_eq!(v.state(), State::Shown);
    assert!(v.doc().is_some());
    v
}

#[test]
fn meta_parse_reads_the_three_keys_and_ignores_the_rest() {
    let m = Meta::parse(r#"{"name":"Plan.docx","app":"docs","download":true,"extra":[1,2],"owner":"x"}"#).unwrap();
    assert_eq!(m, Meta { name: "Plan.docx".into(), app: "docs".into(), download: true });
    assert!(!Meta::parse(META).unwrap().download, "download:false = View only");
}

#[test]
fn a_missing_or_odd_download_value_means_view_only() {
    for body in [r#"{"name":"a","app":"docs"}"#, r#"{"name":"a","app":"docs","download":"yes"}"#, r#"{"name":"a","app":"docs","download":1}"#] {
        assert!(!Meta::parse(body).unwrap().download, "{body}");
    }
}

#[test]
fn meta_parse_refuses_what_is_not_the_reply() {
    for body in [
        "",
        "<html>Password</html>",
        "[]",
        "null",
        r#"{"app":"docs","download":true}"#,
        r#"{"name":"a","download":true}"#,
        r#"{"name":3,"app":"docs"}"#,
    ] {
        assert!(Meta::parse(body).is_err(), "{body:?} must be refused");
    }
}

#[test]
fn a_garbled_first_answer_is_an_error_state() {
    let mut v: PublicView<String> = PublicView::new();
    v.meta_reply(200, "<html>Password</html>", 0.0);
    assert_eq!(v.state(), State::Gone(Gone::Broken));
}

#[test]
fn a_garbled_recheck_keeps_what_is_shown() {
    let mut v = shown();
    v.meta_reply(200, "<html>", 70.0);
    v.meta_reply(502, "", 130.0);
    assert_eq!(v.state(), State::Shown);
    assert!(v.doc().is_some());
}

#[test]
fn each_gone_status_has_its_own_words_and_drops_the_document() {
    let cases = [
        (404, Gone::Off, "This link was turned off"),
        (410, Gone::Expired, "This link has expired"),
        (401, Gone::Password, "Open the link again to type the password"),
    ];
    for (status, why, words) in cases {
        let mut v = shown();
        v.meta_reply(status, r#"{"error":"x"}"#, 61.0);
        assert_eq!(v.state(), State::Gone(why), "{status}");
        assert_eq!(why.heading(), words, "{status}");
        assert!(v.doc().is_none(), "{status}: the document handle is dropped");
    }
}

#[test]
fn a_gone_content_reply_drops_the_document_too() {
    for status in [404, 410, 401] {
        let mut v = shown();
        v.content_reply(status, None);
        assert!(matches!(v.state(), State::Gone(_)), "{status}");
        assert!(v.doc().is_none(), "{status}");
    }
}

#[test]
fn a_late_document_does_not_bring_a_gone_link_back() {
    let mut v: PublicView<String> = PublicView::new();
    v.meta_reply(404, "", 0.0);
    v.content_reply(200, Some("late".to_string()));
    assert_eq!(v.state(), State::Gone(Gone::Off));
    assert!(v.doc().is_none());
}

#[test]
fn a_big_file_says_so_and_holds_no_document() {
    let mut v: PublicView<String> = PublicView::new();
    v.meta_reply(200, META, 0.0);
    v.content_reply(413, None);
    assert_eq!(v.state(), State::TooBig);
    assert_eq!(TOO_BIG_HEADING, "This file is too big to show here");
    assert!(v.doc().is_none());
    assert!(v.meta().is_some(), "the header (and Download, if allowed) stays");
}

#[test]
fn loading_becomes_shown_only_with_a_document() {
    let mut v: PublicView<String> = PublicView::new();
    assert_eq!(v.state(), State::Loading);
    v.meta_reply(200, META, 0.0);
    assert_eq!(v.state(), State::Loading, "meta alone shows nothing yet");
    assert_eq!(v.meta().unwrap().name, "Budget.xlsx");
    v.content_reply(200, Some("d".to_string()));
    assert_eq!(v.state(), State::Shown);
}

#[test]
fn a_recheck_can_turn_the_download_button_on_or_off() {
    let mut v = shown();
    assert!(!v.meta().unwrap().download);
    v.meta_reply(200, r#"{"name":"Budget.xlsx","app":"sheets","download":true}"#, 61.0);
    assert!(v.meta().unwrap().download);
    assert_eq!(v.state(), State::Shown);
}

#[test]
fn the_recheck_comes_every_minute_and_when_the_tab_returns() {
    let mut v = shown();
    assert!(!v.recheck_due(59.0, false), "not before 60 s");
    assert!(v.recheck_due(60.0, false), "at 60 s");
    assert!(v.recheck_due(10.0, true), "tab visible again");
    let mut fresh: PublicView<String> = PublicView::new();
    assert!(fresh.recheck_due(0.0, false), "never asked: ask");
}

#[test]
fn a_gone_link_is_not_asked_again() {
    let mut v = shown();
    v.meta_reply(404, "", 61.0);
    assert!(!v.recheck_due(1000.0, true));
}

#[test]
fn busy_at_first_is_asked_again() {
    for busy in [0, 502, 503, 504] {
        let mut v: PublicView<String> = PublicView::new();
        assert!(v.recheck_due(0.0, false));
        v.meta_reply(busy, "", 0.0);
        assert_eq!((v.state(), v.opening("Opening")), (State::Loading, "Opening"), "{busy}: one failure says nothing");
        assert!(!v.recheck_due(0.0, false) && !v.recheck_due(0.9, false), "{busy}: not before the wait is over");
        assert!((v.wake_in(0.9, 5.0) - 0.1).abs() < 1e-9, "the page is drawn in time");
        assert!(v.recheck_due(1.0, false), "{busy}: asked again after a second");
        v.meta_reply(200, META, 1.1);
        assert!(v.content_due());
        v.content_reply(busy, None);
        assert_eq!((v.state(), v.opening("Opening")), (State::Loading, NOT_NOW), "{busy}: the second failure is told");
        assert!(!v.content_due() && !v.recheck_due(1.2, false) && !v.recheck_due(3.1, false), "{busy}: the content waits too, longer");
        assert!(v.recheck_due(3.2, false) && v.content_due(), "{busy}: both again");
        v.content_reply(200, Some("the workbook".into()));
        assert_eq!(v.state(), State::Shown, "{busy}");
    }
}

#[test]
fn two_answers_of_one_round_count_once_and_a_tab_shown_again_does_not_wait() {
    let mut v: PublicView<String> = PublicView::new();
    v.meta_reply(503, "", 0.0);
    v.content_reply(503, None);
    assert_eq!(v.opening("Opening"), "Opening");
    assert!(!v.recheck_due(0.1, false));
    assert!(v.recheck_due(0.2, true));
}

#[test]
fn a_file_that_came_before_its_name_asks_for_the_name_again() {
    let mut v = PublicView::new();
    v.meta_reply(503, "", 0.0);
    v.content_reply(200, Some("the document".to_string()));
    assert_eq!(v.state(), State::Shown);
    assert!(!v.recheck_due(0.1, false) && v.recheck_due(1.1, false), "not a minute later");
    v.meta_reply(200, META, 1.2);
    assert!(v.meta().is_some() && !v.recheck_due(20.0, false));
}

#[test]
fn gone_stays_gone() {
    for (status, state) in [
        (404, State::Gone(Gone::Off)),
        (410, State::Gone(Gone::Expired)),
        (401, State::Gone(Gone::Password)),
        (500, State::Gone(Gone::Broken)),
        (413, State::TooBig),
    ] {
        for first in [status, 503] {
            let mut v: PublicView<String> = PublicView::new();
            v.meta_reply(first, "", 0.0);
            v.recheck_due(0.1, false);
            v.meta_reply(status, "", 2.0);
            assert_eq!(v.state(), state, "{status}");
            // A late "busy" of the other question changes nothing.
            v.content_reply(503, None);
            assert_eq!(v.state(), state, "{status}");
            assert!(state == State::TooBig || (v.wake_in(500.0, 5.0) - 5.0).abs() < 1e-9, "{status}: the page rests");
            assert!(state == State::TooBig || !v.recheck_due(500.0, true), "{status}: not asked again");
        }
    }
}
