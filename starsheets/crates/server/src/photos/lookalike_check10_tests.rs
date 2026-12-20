//! Card 368 S13b: check 10 through GET /api/photos/lookalikes. Two copies of one picture that
//! tie on checks 1-9; a.jpg is written first (saved first, and first by path), b.jpg was TAKEN
//! years earlier. The answer's best copy is b.jpg, row 10 shows each copy's date taken, and the
//! loser says "taken later" (before S13b: a.jpg won by its save time / path).

use super::lookalike_fill_date_tests::{OLD_EXIF, SAVED, SAVED_EXIF, taken, two};
use super::lookalike_giver_tests::{fresh, v3};
use super::*;
use serde_json::json;

#[tokio::test]
async fn lookalikes_check10_through_get() {
    let pic = jpeg(&halves(80, 60));
    let app = two("lk-check10-get", taken(&pic, SAVED_EXIF), taken(&pic, OLD_EXIF)).await;
    let (g, p) = fresh(&app, "ada", "a.jpg").await;
    let cell = |n: &str| v3(&p, n, "cells").as_array().unwrap().iter().find(|c| c["check"] == json!(10)).cloned().unwrap();
    assert!(cell("a.jpg")["value"].as_str().is_some_and(|d| d.starts_with(SAVED)), "row 10 is a.jpg's date taken: {g}");
    assert!(cell("b.jpg")["value"].as_str().is_some_and(|d| d.starts_with("2013-05-16T10:00:00")), "b.jpg's date taken: {g}");
    assert_eq!((v3(&p, "b.jpg", "default"), v3(&p, "a.jpg", "default")), (json!("keep"), json!("bin")), "the earliest date taken is kept: {g}");
    assert_eq!(p["a.jpg"]["version"]["why"]["key"], json!("lost.later_taken"), "{g}");
    assert_eq!(cell("a.jpg")["outcome"], json!("lost"), "{g}");
}
