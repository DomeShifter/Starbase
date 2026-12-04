//! Long lists and grids that draw only what is on screen (card 191: a Drive folder of 5,000
//! files drew every row 60 times a second). No egui: the caller gives the visible band (in the
//! list's own coordinates) and gets back which rows fall in it, so any app's list can use it.

use std::ops::Range;

/// The rows of a list of `n` rows, each `step` tall (row + gap), that touch the band
/// `top..bottom` (measured from the top of the first row), plus `extra` rows either side so a
/// fast wheel turn never shows a gap.
pub fn rows_in(top: f32, bottom: f32, step: f32, n: usize, extra: usize) -> Range<usize> {
    if n == 0 || step <= 0.0 || bottom < top {
        return 0..0;
    }
    let first = (top / step).floor().max(0.0) as usize;
    let last = ((bottom / step).ceil().max(0.0) as usize).max(first + 1);
    first.saturating_sub(extra).min(n)..(last + extra).min(n)
}

/// How many tiles `w` wide fit in a row `avail` wide with `gap` between them (at least one), as a
/// left-to-right wrapping layout places them.
pub fn per_row(avail: f32, w: f32, gap: f32) -> usize {
    if w <= 0.0 {
        return 1;
    }
    (((avail + gap) / (w + gap)).floor().max(1.0)) as usize
}

/// Card 231: a grid that fills its width. Cards are at least `min` wide with `gap` between: as
/// many columns as fit at that width (at least one), then every card is widened so the row
/// fills `avail` (to within a point per column; widths are whole points so a wrapping layout
/// never pushes the last card onto the next line). Returns (columns, card width). A card is
/// narrower than `min` only when `avail` itself is.
pub fn fill_row(avail: f32, min: f32, gap: f32) -> (usize, f32) {
    let avail = avail.max(0.0);
    let cols = per_row(avail, min, gap);
    let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(0.0);
    (cols, w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids_fill_the_width() {
        for avail in [400.0, 640.0, 999.0, 1000.0, 1333.0, 1920.0, 2560.0] {
            let (cols, w) = fill_row(avail, 216.0, 12.0);
            let used = cols as f32 * w + 12.0 * (cols as f32 - 1.0);
            assert!(used <= avail && used > avail - cols as f32, "{avail}: {cols} × {w} uses {used}");
            assert!(w >= 216.0, "{avail}: never under the minimum when it fits");
            assert_eq!(cols, per_row(avail, 216.0, 12.0));
        }
        assert_eq!(fill_row(1000.0, 216.0, 12.0), (4, 241.0));
        assert_eq!(fill_row(216.0 * 5.0 + 48.0, 216.0, 12.0), (5, 216.0), "exactly five at the minimum");
        assert_eq!(fill_row(216.0 * 5.0 + 47.0, 216.0, 12.0).0, 4, "a point short: four, wider");
        assert_eq!(fill_row(300.0, 216.0, 12.0), (1, 300.0), "one column fills");
        assert_eq!(fill_row(150.0, 216.0, 12.0), (1, 150.0), "narrower than the minimum: one card, shrunk");
        assert_eq!(fill_row(-5.0, 216.0, 12.0), (1, 0.0));
    }

    #[test]
    fn rows_in_the_band_with_a_margin() {
        assert_eq!(rows_in(0.0, 100.0, 40.0, 5000, 0), 0..3);
        assert_eq!(rows_in(400.0, 500.0, 40.0, 5000, 2), 8..15);
        assert_eq!(rows_in(199_000.0, 200_400.0, 40.0, 5000, 3), 4972..5000, "the end is clamped");
        assert_eq!(rows_in(-50.0, 30.0, 40.0, 10, 0), 0..1, "above the list");
        assert_eq!(rows_in(0.0, 100.0, 40.0, 0, 2), 0..0);
        assert_eq!(rows_in(9_000.0, 9_100.0, 40.0, 10, 1), 10..10, "below the list: nothing");
    }

    #[test]
    fn tiles_per_row_match_wrapping() {
        assert_eq!(per_row(1000.0, 216.0, 12.0), 4);
        assert_eq!(per_row(216.0 * 5.0 + 12.0 * 4.0, 216.0, 12.0), 5, "exactly five");
        assert_eq!(per_row(100.0, 216.0, 12.0), 1, "never none");
    }
}
