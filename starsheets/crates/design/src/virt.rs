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

#[cfg(test)]
mod tests {
    use super::*;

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
