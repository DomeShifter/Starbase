//! Card 578: the two-step codes, shown only once, and the secret can be copied.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;
use crate::pointer_check::{over, pointer_check};
use egui_kittest::Harness;

fn two_step(acc: Account) -> Harness<'static, Account> {
    let mut h = Harness::builder().with_size(vec2(700.0, 800.0)).build_ui_state(
        |ui, acc: &mut Account| {
            let ctx = ui.ctx().clone();
            acc.two_step_ui(&ctx, Some(ui));
        },
        acc,
    );
    crate::home::driver::real_fonts(&h.ctx);
    h.run_steps(4);
    h
}

#[test]
fn s578_backup_codes_and_the_secret_can_be_copied() {
    let mut h = two_step(Account { ts_codes: Some(vec!["abcd-1234".into(), "efgh-5678".into()]), ..Account::default() });
    assert_eq!(over(&mut h, "efgh-5678"), egui::CursorIcon::Text);
    assert_eq!(pointer_check(&mut h, egui::Rect::EVERYTHING, &["abcd-1234", "efgh-5678"]).last().map(String::as_str), Some("Done"));
    let setup = json!({"secret": "JBSWY3DPEHPK3PXP", "qr": ["10", "01"]});
    let mut h = two_step(Account { ts_on: Some(false), ts_setup: Some(setup), ..Account::default() });
    assert_eq!(over(&mut h, "JBSWY3DPEHPK3PXP"), egui::CursorIcon::Text);
    assert_eq!(over(&mut h, "2. Type the 6-digit code it shows."), egui::CursorIcon::Default);
}
