//! The words and addresses Docs and Slides share, as each app had them before the move (card 349).

use crate::browser_file::{api, home_address, reason, restored_words, sign_in_address, title};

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
