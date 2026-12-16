//! Card 355 S6 in Drive: the reply of `GET api/share-notices` (copied from the server's
//! sharenotices.rs `shown`), the toast, and what Open and Dismiss do.
use super::*;
use starbase_design::ui::message_bar;
use starbase_design::ui::share_notice::{Action, parse};

const REPLY: &str = r#"{"notices":[{"item":"folder","key":"d2","name":"Plans","by":"Bo","role":"view","at":1796954622500},{"item":"file","key":"f1","name":"Budget.xlsx","by":"Ada","role":"edit","at":1796954622401}]}"#;

fn home() -> Home {
    let mut h = Home { accounts: true, space: "me".into(), ..Default::default() };
    h.shared_folders = vec!["~d2/Plans".into()];
    h
}

fn text(ctx: &egui::Context) -> Option<String> {
    message_bar::current(ctx).map(|m| m.text)
}

#[test]
fn the_notice_shows_as_a_toast_with_open_and_dismiss_and_a_failed_get_shows_nothing() {
    let ctx = egui::Context::default();
    let mut h = home();
    h.share_notices_arrived(&ctx, None);
    assert!(text(&ctx).is_none(), "a failed GET: nothing");
    let list = parse(&serde_json::from_str(REPLY).unwrap());
    h.share_notices_arrived(&ctx, Some(list));
    let m = message_bar::current(&ctx).expect("a toast");
    assert_eq!(m.text, "Bo shared Plans with you");
    assert_eq!((m.action.as_deref(), m.second.as_deref()), (Some("Open"), Some("Dismiss")));
    assert_eq!(h.share_notices.snapshot()["waiting"], 1);
}

#[test]
fn open_goes_to_the_folder_and_dismiss_stays_where_it_is() {
    let ctx = egui::Context::default();
    let n = parse(&serde_json::from_str(REPLY).unwrap());
    let mut h = home();
    h.share_notice_acted(&ctx, Action::Dismiss(n[0].clone()));
    assert!(h.view.is_none(), "Dismiss opens nothing");
    h.share_notice_acted(&ctx, Action::Open(n[0].clone()));
    assert_eq!(h.view, Some(View::Shared(Some("~d2/Plans".into()))), "Open goes into the shared folder");
}
