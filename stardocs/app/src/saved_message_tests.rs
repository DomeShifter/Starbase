//! Card 640: which of the shared states (`starbase_design::saved`) a document's page is in.

use starbase_design::save_rules::Next;

use super::*;

fn kind(saved: &Saved, facts: &Facts, page: PageIs) -> Kind {
    save_kind(saved, facts, page).0
}

#[test]
fn a_page_with_nothing_wrong() {
    let (ok, page) = (Facts::default(), PageIs::default());
    assert_eq!(kind(&Saved::Done, &ok, page), Kind::Saved);
    assert_eq!(kind(&Saved::Done, &ok, PageIs { dirty: true, ..page }), Kind::Unsaved);
    assert_eq!(kind(&Saved::Saving, &ok, PageIs { dirty: true, ..page }), Kind::Saving);
    assert_eq!(kind(&Saved::Nothing, &ok, PageIs { new: true, opening: true, ..page }), Kind::New);
    assert_eq!(kind(&Saved::Nothing, &ok, PageIs { new: true, dirty: true, ..page }), Kind::Unsaved);
    assert_eq!(kind(&Saved::Nothing, &ok, PageIs { opening: true, ..page }), Kind::Opening);
    assert_eq!(kind(&Saved::Done, &ok, PageIs { view_only: true, ..page }), Kind::ViewOnly);
}

/// "Comment only" is for a commenter with nothing on the way: a comment that is being saved, or is not
/// saved, is said.
#[test]
fn a_commenter_whose_comment_is_not_saved_sees_that() {
    let (ok, page) = (Facts::default(), PageIs { comment_only: true, ..PageIs::default() });
    assert_eq!(kind(&Saved::Done, &ok, page), Kind::CommentOnly);
    assert_eq!(kind(&Saved::Saving, &ok, page), Kind::Saving);
    assert_eq!(kind(&Saved::Offline, &ok, page), Kind::Offline);
    assert_eq!(kind(&Saved::Done, &ok, PageIs { dirty: true, ..page }), Kind::Unsaved);
    assert_eq!(kind(&Saved::Failed("Not saved: x".into()), &ok, page), Kind::Problem);
}

#[test]
fn a_failed_save_says_why_in_the_servers_words() {
    let mut facts = Facts::default();
    let failed = Saved::Failed("Not saved: something the app says".into());
    assert_eq!(save_kind(&failed, &facts, PageIs::default()), (Kind::Problem, "something the app says".into()));
    facts.answered(&Ok(507), &Next::TryAgain(String::new()), "The disk is full", false);
    assert_eq!(save_kind(&failed, &facts, PageIs::default()), (Kind::Problem, "The disk is full".into()));
    facts.answered(&Ok(401), &Next::SignedOut, "", false);
    assert_eq!(kind(&failed, &facts, PageIs::default()), Kind::SignedOut);
    // In the Bin or taken away: before "View only", which the page then is as well.
    facts.asked(false, true);
    assert_eq!(kind(&failed, &facts, PageIs { view_only: true, ..PageIs::default() }), Kind::Gone);
    facts.asked(true, false);
    assert_eq!(kind(&failed, &facts, PageIs { view_only: true, ..PageIs::default() }), Kind::ViewOnly);
}

/// Card 349: a page of something else answered the last save. The next one may hang: until it is answered the
/// title row goes on saying so, not only "Saving…".
#[test]
fn s349h_the_reason_stays_while_the_next_save_is_on_its_way() {
    use starbase_design::saved::FOREIGN;
    let mut facts = Facts::default();
    facts.answered(&Err(FOREIGN.into()), &Next::TryAgain(String::new()), FOREIGN, false);
    let (kind, said) = save_kind(&Saved::Saving, &facts, PageIs { dirty: true, ..PageIs::default() });
    assert_eq!((kind, said.as_str()), (Kind::Problem, FOREIGN));
    facts.answered(&Ok(200), &Next::Saved, "", false);
    assert_eq!(save_kind(&Saved::Saving, &facts, PageIs::default()).0, Kind::Saving);
}
