use super::{Person, for_other, heard, learn, marks, refused};

fn who(username: &str, account: Option<&str>) -> Person {
    Person { username: username.into(), account: account.map(str::to_string) }
}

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

/// Card 701: the page asks for its person's unfinished uploads again while it is open. Somebody else's
/// (signed in since, in another tab) must not come.
#[test]
fn page_person_marks_the_list_of_unfinished_uploads() {
    let here = "https://office.example";
    assert!(marks("GET", "https://office.example/api/files/uploads", here));
    assert!(marks("GET", "https://office.example/api/files/uploads?tab=t1", here));
    for other in [
        "https://other.example/api/files/uploads",
        "https://office.example/api/files/uploads/u1",
        "https://office.example/api/files?x=api/files/uploads",
    ] {
        assert!(!marks("GET", other, here), "{other}");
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

/// Ben signs in on Ann's browser and leaves again: her page isn't held up by him any more.
#[test]
fn page_person_who_has_left_is_not_signed_in() {
    let (ann, ben, mut last) = (who("ann", None), who("ben", None), None);
    for (status, said, now) in [
        (200, Some(&ann), Some(&ann)),
        (403, Some(&ben), Some(&ben)),
        // No answer about anybody: a picture the browser keeps, a server that is away.
        (200, None, Some(&ben)),
        (502, None, Some(&ben)),
        (401, None, None),
    ] {
        heard(&mut last, status, said);
        assert_eq!(last.as_ref(), now, "{status}");
    }
}

/// Ben's role (viewer, "no access") is not Ann's: her page leaves such an answer alone.
#[test]
fn page_person_an_answer_to_somebody_else_is_not_this_pages() {
    let (ann, ben) = (who("ann", None), who("ben", None));
    assert!(for_other(Some(&ben), Some(&ann)));
    assert!(!for_other(Some(&ann), Some(&ann)));
    // An older server says nothing, and a page with sign-in off knows nobody: as before.
    assert!(!for_other(None, Some(&ann)) && !for_other(Some(&ben), None) && !for_other(None, None));
}

/// Accounts are told apart by their id; a side that does not know it goes by the username.
#[test]
fn page_person_goes_by_the_account() {
    let (one, two, old) = (who("ann", Some("a1")), who("ann", Some("b2")), who("ann", None));
    assert!(for_other(Some(&two), Some(&one)));
    assert!(!for_other(Some(&one), Some(&one)));
    assert!(!for_other(Some(&old), Some(&one)) && !for_other(Some(&one), Some(&old)));
}

#[test]
fn page_person_stays_the_one_the_page_was_loaded_for() {
    let mut page = None;
    for said in ["ann", "ben", "ann", "cy"] {
        learn(&mut page, who(said, Some(said)));
        assert_eq!(page, Some(who("ann", Some("ann"))), "after a reply to {said}");
    }
    // The id comes with the first reply or not at all.
    let mut page = None;
    learn(&mut page, who("ann", None));
    learn(&mut page, who("ann", Some("b2")));
    assert_eq!(page, Some(who("ann", None)));
}
