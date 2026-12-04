//! Long virtual lists and grids for every app (card 240, Photos' Faces tab is the first user).
//!
//! A list of 300,000 items draws only the rows on screen and one screen each way ([`rows_to_draw`]);
//! the scroll area still covers every row, so the scrollbar is real. While the scrollbar is
//! dragged, a bubble beside its thumb says where you are ("Faces 12,481–12,528 of 300,000",
//! [`position_text`], [`position_bubble`]). The maths here has no egui state, so tests are fixed.

use std::ops::Range;

#[cfg(feature = "egui")]
use egui::{CornerRadius, FontId, Pos2, Rect, Stroke, pos2, vec2};

#[cfg(feature = "egui")]
use crate::current::{radius, space, text};
#[cfg(feature = "egui")]
use crate::ui::Look;

/// The scrollbar thumb is never shorter than this, however long the list.
pub const THUMB_MIN: f32 = 32.0;

/// 12345 → "12,345".
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// How many `item`-wide cells with `gap` between them fit in `width` (at least one).
pub fn per_row(width: f32, item: f32, gap: f32) -> usize {
    (((width + gap) / (item + gap)).floor().max(1.0)) as usize
}

/// Rows needed for `total` items, `per` to a row.
pub fn row_count(total: usize, per: usize) -> usize {
    total.div_ceil(per.max(1))
}

/// The rows (of height `row`) that the view from `top`, `height` tall, shows (any part of).
pub fn rows_on_screen(top: f32, height: f32, row: f32, rows: usize) -> Range<usize> {
    if row <= 0.0 {
        return 0..0;
    }
    let first = (top.max(0.0) / row).floor() as usize;
    let last = ((top + height).max(0.0) / row).ceil() as usize;
    first.min(rows)..last.min(rows)
}

/// The rows to draw: those on screen plus one screen above and below.
pub fn rows_to_draw(top: f32, height: f32, row: f32, rows: usize) -> Range<usize> {
    rows_on_screen(top - height, height * 3.0, row, rows)
}

/// "Faces 12,481–12,528 of 300,000" for items `shown` (0-based, end not included) of `total`.
pub fn position_text(noun: &str, shown: Range<usize>, total: usize) -> String {
    let last = shown.end.min(total);
    let first = (shown.start + 1).min(last.max(1));
    format!("{noun} {}–{} of {}", thousands(first as u64), thousands(last as u64), thousands(total as u64))
}

/// Where the middle of the scrollbar thumb is, from the top of a `view` tall area showing
/// `content` tall content scrolled down by `offset`.
pub fn thumb_centre(view: f32, content: f32, offset: f32) -> f32 {
    if content <= view || view <= 0.0 {
        return view / 2.0;
    }
    let thumb = (view * view / content).max(THUMB_MIN).min(view);
    thumb / 2.0 + (view - thumb) * (offset / (content - view)).clamp(0.0, 1.0)
}

/// The "where am I" bubble: a small tooltip-coloured box whose right edge is at `right_mid.x`,
/// centred on `right_mid.y`, saying `words` in [`text::NOTE`]. Returns the box (for a test target).
#[cfg(feature = "egui")]
pub fn position_bubble(painter: &egui::Painter, look: &Look, right_mid: Pos2, words: &str) -> Rect {
    let galley = painter.layout_no_wrap(words.to_string(), FontId::proportional(text::NOTE), look.card);
    let pad = vec2(space::M, space::S);
    let size = galley.size() + 2.0 * pad;
    let rect = Rect::from_min_size(pos2(right_mid.x - size.x, right_mid.y - size.y / 2.0), size);
    painter.rect(rect, CornerRadius::same(radius::FIELD), look.text, Stroke::NONE, egui::StrokeKind::Inside);
    painter.galley(rect.min + pad, galley, look.card);
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_rows() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(422), "422");
        assert_eq!(thousands(300_000), "300,000");
        assert_eq!(thousands(1_234_567), "1,234,567");
        // Spec 3: 96 px faces, 12 px gaps: 9 to a row at 1280 (992 wide), 6 at 960 (672 wide).
        assert_eq!(per_row(992.0, 96.0, 12.0), 9);
        assert_eq!(per_row(672.0, 96.0, 12.0), 6);
        assert_eq!(per_row(10.0, 96.0, 12.0), 1);
        assert_eq!(row_count(300_000, 9), 33_334);
        assert_eq!(row_count(3, 9), 1);
        assert_eq!(row_count(0, 9), 0);
    }

    #[test]
    fn only_a_screen_each_way_is_drawn() {
        assert_eq!(rows_on_screen(0.0, 540.0, 108.0, 100), 0..5);
        assert_eq!(rows_on_screen(1080.0, 540.0, 108.0, 100), 10..15);
        assert_eq!(rows_to_draw(1080.0, 540.0, 108.0, 100), 5..20);
        assert_eq!(rows_to_draw(0.0, 540.0, 108.0, 100), 0..10);
        assert_eq!(rows_to_draw(10_700.0, 540.0, 108.0, 100), 94..100);
        assert_eq!(rows_to_draw(0.0, 540.0, 108.0, 0), 0..0);
        // 300,000 faces at 9 a row: the drawn rows hold well under 700 faces.
        let r = rows_to_draw(1_000_000.0, 700.0, 108.0, 33_334);
        assert!(r.len() * 9 < 700, "{r:?}");
    }

    #[test]
    fn bubble_words_and_thumb() {
        assert_eq!(position_text("Faces", 12_480..12_528, 300_000), "Faces 12,481–12,528 of 300,000");
        assert_eq!(position_text("Faces", 0..18, 3), "Faces 1–3 of 3");
        assert_eq!(thumb_centre(500.0, 400.0, 0.0), 250.0);
        let top = thumb_centre(500.0, 1_000_000.0, 0.0);
        let end = thumb_centre(500.0, 1_000_000.0, 999_500.0);
        assert_eq!(top, THUMB_MIN / 2.0);
        assert_eq!(end, 500.0 - THUMB_MIN / 2.0);
    }
}
