//! Card 578: a board shows the arrow over its columns, cards and buttons.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::*;
use crate::pointer_check::{over, pointer_check};
use egui_kittest::Harness;

#[test]
fn s578_a_board_shows_the_arrow_over_columns_and_cards() {
    let mut k = Kanban::default();
    let mut board = Board::default();
    let column = board.columns[0].name.clone();
    board.columns[0].cards.push(Card { uid: 7, title: "Paint the shed".into(), ..Card::default() });
    k.board = Some(board);
    k.writable = true;
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, k: &mut Kanban| k.draw_board(ui), k);
    super::super::driver::real_fonts(&h.ctx);
    h.run_steps(4);
    let seen = pointer_check(&mut h, egui::Rect::EVERYTHING, &[]);
    assert!(seen.iter().any(|s| s == "New column"), "{seen:?}");
    assert_eq!(over(&mut h, "Paint the shed"), egui::CursorIcon::Default);
    assert_eq!(over(&mut h, &column), egui::CursorIcon::Default);
}
