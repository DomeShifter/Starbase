//! Card 113: the who-may-do-what truth table (plan-113 section 3), one table-driven test.
use crate::Role;
use crate::comment_rule::*;

const ROLES: [Role; 4] = [Role::Viewer, Role::Commenter, Role::Editor, Role::Owner];

/// The owner's and lead's decisions as written on the card (V C E O = Can view, Can comment, Can
/// change, Owner; Y = allowed). A change to [`TABLE`] must change this line too, on purpose.
const DECIDED: [(Act, &str); 12] = [
    (Act::See, "YYYY"),
    (Act::Add, "-YYY"),
    (Act::Reply, "-YYY"),
    (Act::Resolve, "-YYY"),
    (Act::Reopen, "-YYY"),
    (Act::EditOwn, "-YYY"),
    (Act::EditOther, "----"),
    // LEGACY: no Starbase author (Excel, older or desktop files): "Can change" may edit, as before card 113.
    (Act::EditLegacy, "--YY"),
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
                    Act::EditOther | Act::EditLegacy => NOT_YOURS,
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

/// Whose decides the row. `whose` mirrors `signature`: "Name (username)", or the bare username
/// when the display name is empty. An author with no username that is not the signed-in person's
/// bare username (Excel, an older file, none) is LEGACY; nobody signed in owns nothing.
#[test]
fn own_and_replied_pick_the_row() {
    use Whose::{Legacy, Other, Own};
    let cases: [(&str, &str, Whose); 11] = [
        ("Maya Lee (maya)", "maya", Own),
        ("Maya Lee (maya)", "sam", Other),
        ("Maya Lee", "maya", Legacy),
        // Empty display name: Maya signs with her bare username, and that is her own.
        ("maya", "maya", Own),
        ("maya", "sam", Legacy),
        // Bob's display name is "maya": the "(bob)" tells him apart from Maya.
        ("maya (bob)", "maya", Other),
        ("maya (bob)", "bob", Own),
        ("Maya (maya)", "", Other),
        ("", "maya", Legacy),
        ("", "", Legacy),
        ("Sam (maya2)", "maya", Other),
    ];
    for (author, me, want) in cases {
        assert_eq!(whose(author, me), want, "whose({author:?}, {me:?})");
        assert_eq!(is_own(author, me), want == Own, "is_own({author:?}, {me:?})");
    }
    // The mirror: whatever Starbase signs for a person is that person's own, and nobody else's.
    for (name, user, other) in [("Maya Lee", "maya", "sam"), ("", "maya", "sam"), ("  ", "maya", "sam"), ("sam", "bob", "sam")] {
        let signed = signature(name, user);
        assert_eq!(whose(&signed, user), Own, "{signed:?} for {user}");
        assert_ne!(whose(&signed, other), Own, "{signed:?} for {other}");
    }
    assert_eq!(signature("", "maya"), "maya");
    assert_eq!(signature(" Maya Lee ", "maya"), "Maya Lee (maya)");
    assert!(others_replied(["Sam (sam)"], "maya"));
    assert!(others_replied(["Maya (maya)", "Excel Person"], "maya"), "a reply with no username is someone else's");
    assert!(!others_replied(["Maya (maya)", "maya"], "maya"), "her bare-username reply is her own");
    assert!(!others_replied(std::iter::empty(), "maya"));
    let rows: [(Change, Whose, bool, Act); 9] = [
        (Change::Edit, Own, true, Act::EditOwn),
        (Change::Edit, Other, false, Act::EditOther),
        (Change::Edit, Legacy, false, Act::EditLegacy),
        (Change::Delete, Own, false, Act::DeleteOwn),
        (Change::Delete, Own, true, Act::DeleteOwnReplied),
        (Change::Delete, Other, false, Act::DeleteOther),
        (Change::Delete, Other, true, Act::DeleteOther),
        (Change::Delete, Legacy, false, Act::DeleteOther),
        (Change::Delete, Legacy, true, Act::DeleteOther),
    ];
    for (c, w, replied, act) in rows {
        assert_eq!(act_for(c, w, replied), act, "{c:?} {w:?} replied={replied}");
    }
    // End to end: a commenter may delete an own thread until Sam replies.
    let mine = whose("Maya (maya)", "maya");
    assert!(may(Role::Commenter, act_for(Change::Delete, mine, others_replied([], "maya"))).is_ok());
    assert_eq!(may(Role::Commenter, act_for(Change::Delete, mine, others_replied(["Sam (sam)"], "maya"))), Err(REPLIED));
    assert_eq!(may(Role::Commenter, act_for(Change::Edit, whose("Sam (sam)", "maya"), false)), Err(NOT_YOURS));
    // LEGACY: an Excel author's words may be edited by "Can change", not by "Can comment" or a viewer.
    let excel = whose("Excel Person", "maya");
    assert!(may(Role::Editor, act_for(Change::Edit, excel, false)).is_ok());
    assert!(may(Role::Owner, act_for(Change::Edit, excel, false)).is_ok());
    assert_eq!(may(Role::Commenter, act_for(Change::Edit, excel, false)), Err(NOT_YOURS));
    assert_eq!(may(Role::Viewer, act_for(Change::Edit, excel, false)), Err(VIEW_ONLY));
}
