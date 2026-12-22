use super::{marks, refused};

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
    assert_eq!(refused("Ben", Some("Ann")), "You're signed in as Ben now. This page belongs to Ann: sign in as Ann to save it.");
    assert_eq!(refused("Ben", None), "You're signed in as Ben now. This page belongs to someone else: sign in as them to save it.");
}
