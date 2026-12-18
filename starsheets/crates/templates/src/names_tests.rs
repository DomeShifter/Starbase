//! Card 340 slice 1: the one table of new-file naming rules (see `names`).

use crate::names::{MAX_BYTES, MAX_NAME, default_stem, ending, problem, stem_for};

const KINDS: [(&str, &str, &str); 5] = [
    ("doc", ".docx", "Untitled document"),
    ("sheet", ".xlsx", "Untitled spreadsheet"),
    ("slides", ".pptx", "Untitled presentation"),
    ("board", ".kanban", "Untitled board"),
    ("notes", ".notes", "Untitled notebook"),
];

#[test]
fn every_kind_has_one_ending_and_one_default_name() {
    for (kind, end, stem) in KINDS {
        assert_eq!(ending(kind), Some(end), "{kind}");
        assert_eq!(default_stem(kind), stem, "{kind}");
    }
    assert_eq!(ending("kanban"), None, "only the popup's own kind words");
    assert_eq!(ending(""), None);
}

#[test]
fn a_name_the_popup_would_not_send_gets_the_servers_words() {
    let long = "x".repeat(MAX_NAME + 1);
    let cases: [(&str, Option<&str>); 9] = [
        ("", Some("Type a name")),
        ("   ", Some("Type a name")),
        ("a/b", Some("A name can't contain / or \\")),
        ("a\\b", Some("A name can't contain / or \\")),
        ("a\nb", Some("A name can't contain / or \\")),
        (long.as_str(), Some("That name is too long (200 characters at most)")),
        ("Garden jobs", None),
        ("..", None),
        (" padded ", None),
    ];
    for (name, want) in cases {
        assert_eq!(problem(name), want, "{name:?}");
    }
}

#[test]
fn the_length_limit_is_exact_in_characters_and_in_bytes() {
    assert_eq!((MAX_NAME, MAX_BYTES), (200, 240));
    assert_eq!(problem(&"x".repeat(MAX_NAME)), None, "200 characters fit");
    assert!(problem(&"x".repeat(MAX_NAME + 1)).is_some(), "201 do not");
    assert_eq!(problem(&"é".repeat(MAX_BYTES / 2)), None, "120 two-byte letters = 240 bytes fit");
    assert!(problem(&"é".repeat(MAX_BYTES / 2 + 1)).is_some(), "121 do not");
    assert_eq!(problem(&format!("  {}  ", "x".repeat(MAX_NAME))), None, "spaces round the name do not count");
}

#[test]
fn only_dots_and_spaces_make_the_kinds_default_name() {
    for (kind, _, stem) in KINDS {
        for name in [".", "..", " .. ", ". ."] {
            assert_eq!(stem_for(kind, name), stem, "{kind} {name:?}");
        }
        assert_eq!(stem_for(kind, "  Plan  "), "Plan", "{kind}: trimmed, otherwise as typed");
        assert_eq!(stem_for(kind, ".hidden"), ".hidden", "{kind}: a leading dot with more after it stays");
    }
}
