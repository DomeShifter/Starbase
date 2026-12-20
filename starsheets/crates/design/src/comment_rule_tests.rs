//! Card 113: the who-may-do-what truth table (plan-113 section 3), one table-driven test.
use crate::Role;
use crate::comment_rule::*;

const ROLES: [Role; 4] = [Role::Viewer, Role::Commenter, Role::Editor, Role::Owner];

/// The owner's and lead's decisions as written on the card (V C E O = Can view, Can comment, Can
/// change, Owner; Y = allowed). A change to [`TABLE`] must change this line too, on purpose.
const DECIDED: [(Act, &str); 11] = [
    (Act::See, "YYYY"),
    (Act::Add, "-YYY"),
    (Act::Reply, "-YYY"),
    (Act::Resolve, "-YYY"),
    (Act::Reopen, "-YYY"),
    (Act::EditOwn, "-YYY"),
    (Act::EditOther, "----"),
    (Act::DeleteOwn, "-YYY"),
    (Act::DeleteOwnReplied, "--YY"),
    (Act::DeleteOther, "--YY"),
    (Act::Mention, "-YYY"),
];

#[test]
fn who_may_do_what() {
    assert_eq!(TABLE.len(), DECIDED.len());
    for (i, (act, _)) in TABLE.iter().enumerate() {
        assert_eq!(*act as usize, i, "TABLE row {i} is {act:?}: rows must follow Act's order (may() indexes by it)");
    }
    for (act, row) in DECIDED {
        let in_table = TABLE.iter().find(|(a, _)| *a == act).unwrap_or_else(|| panic!("{act:?} missing from TABLE")).1;
        for (i, role) in ROLES.into_iter().enumerate() {
            let want = row.as_bytes()[i] == b'Y';
            assert_eq!(in_table[i], want, "{act:?} for {role:?}: TABLE differs from the decision");
            let got = may(role, act);
            assert_eq!(got.is_ok(), want, "{act:?} for {role:?}: may() said {got:?}");
            if let Err(words) = got {
                let expected = match act {
                    _ if role == Role::Viewer => VIEW_ONLY,
                    Act::EditOther => NOT_YOURS,
                    Act::DeleteOwnReplied => REPLIED,
                    _ => OTHERS_DELETE,
                };
                assert_eq!(words, expected, "{act:?} for {role:?}");
            }
        }
    }
    // An unknown role word from the server is a viewer: nothing but See (fail closed).
    let stranger = Role::read(Some("superuser"), Role::Owner);
    assert!(may(stranger, Act::Resolve).is_err() && may(stranger, Act::See).is_ok());
}

/// Own or not decides the row: "Name (username)" matches the signed-in username only; an author
/// with no username (Excel), or nobody signed in, is nobody's own.
#[test]
fn own_and_replied_pick_the_row() {
    let cases: [(&str, &str, bool); 7] = [
        ("Maya Lee (maya)", "maya", true),
        ("Maya Lee (maya)", "sam", false),
        ("Maya Lee", "maya", false),
        ("maya", "maya", false),
        ("Maya (maya)", "", false),
        ("", "", false),
        ("Sam (maya2)", "maya", false),
    ];
    for (author, me, want) in cases {
        assert_eq!(is_own(author, me), want, "is_own({author:?}, {me:?})");
    }
    assert!(others_replied(["Sam (sam)"], "maya"));
    assert!(others_replied(["Maya (maya)", "Excel Person"], "maya"), "a reply with no username is someone else's");
    assert!(!others_replied(["Maya (maya)"], "maya"));
    assert!(!others_replied(std::iter::empty(), "maya"));
    let rows: [(Change, bool, bool, Act); 6] = [
        (Change::Edit, true, true, Act::EditOwn),
        (Change::Edit, false, false, Act::EditOther),
        (Change::Delete, true, false, Act::DeleteOwn),
        (Change::Delete, true, true, Act::DeleteOwnReplied),
        (Change::Delete, false, false, Act::DeleteOther),
        (Change::Delete, false, true, Act::DeleteOther),
    ];
    for (c, own, replied, act) in rows {
        assert_eq!(act_for(c, own, replied), act, "{c:?} own={own} replied={replied}");
    }
    // End to end: a commenter may delete an own thread until Sam replies.
    let mine = is_own("Maya (maya)", "maya");
    assert!(may(Role::Commenter, act_for(Change::Delete, mine, others_replied([], "maya"))).is_ok());
    assert_eq!(may(Role::Commenter, act_for(Change::Delete, mine, others_replied(["Sam (sam)"], "maya"))), Err(REPLIED));
    assert_eq!(may(Role::Commenter, act_for(Change::Edit, is_own("Sam (sam)", "maya"), false)), Err(NOT_YOURS));
}
