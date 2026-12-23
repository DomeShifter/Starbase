use super::{for_other, learn, marks, refused};

#[test]
fn page_person_marks_only_writes_to_this_site() {
    let here = "https://office.example";
    for m in ["POST", "PUT", "PATCH", "DELETE"] {
        assert!(marks(m, "https://office.example/api/files", here), "{m}");
        // Nobody's name goes to another site.
        for other in ["https://other.example/api/files", "https://office.example.evil/api", "https://office.example", "blob:https://office.example/1"]
        {
            assert!(!marks(m, other, here), "{m} {other}");
        }
        assert!(!marks(m, "/x", ""), "no origin known");
    }
    for m in ["GET", "HEAD", "OPTIONS"] {
        assert!(!marks(m, "https://office.example/api/files", here), "{m}");
    }
}

#[test]
fn page_person_words_name_both_people() {
    assert_eq!(
        refused("Ben", Some("Ann"), true),
        "You're signed in as Ben now. This page belongs to Ann: sign in as Ann to save it, or reload the page to go on as Ben without it."
    );
    assert_eq!(
        refused("Ben", None, true),
        "You're signed in as Ben now. This page belongs to someone else: sign in as them to save it, or reload the page to go on as Ben without it."
    );
    let other = "You're signed in as Ben now. This page belongs to Ann: reload it to go on as Ben, or sign in as Ann.";
    assert_eq!(refused("Ben", Some("Ann"), false), other);
}

/// Ben's role (viewer, "no access") is not Ann's: her page leaves such an answer alone.
#[test]
fn page_person_an_answer_to_somebody_else_is_not_this_pages() {
    assert!(for_other(Some("ben"), Some("ann")));
    assert!(!for_other(Some("ann"), Some("ann")));
    // An older server says nothing, and a page with sign-in off knows nobody: as before.
    assert!(!for_other(None, Some("ann")) && !for_other(Some("ben"), None) && !for_other(None, None));
}

#[test]
fn page_person_stays_the_one_the_page_was_loaded_for() {
    let mut page = None;
    for said in ["ann", "ben", "ann", "cy"] {
        learn(&mut page, said.into());
        assert_eq!(page.as_deref(), Some("ann"), "after a reply to {said}");
    }
}
