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

/// One line of [`Blocks`]: a heading, or a row of items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// The heading of this group.
    Heading(usize),
    /// The items of a row, by their place in the whole list.
    Row(Range<usize>),
}

/// The layout of a long list or grid in groups (card 616): a heading above each group, then its items in
/// rows of `per`, each row `step` tall (row + gap). A group's last row may be half full; the next group
/// starts under it. Without groups it is one block without a heading.
///
/// Everything is counted in *lines* (headings and rows, from the top), because the lines on screen are
/// always one unbroken run of them, whatever groups they are of.
#[derive(Clone, Debug, PartialEq)]
pub struct Blocks {
    groups: Vec<Block>,
    items: usize,
    per: usize,
    /// The height of a heading; None = there are none.
    heading: Option<f32>,
    step: f32,
}

#[derive(Clone, Debug, PartialEq)]
struct Block {
    /// Its first line, item and y, and its number of items.
    line: usize,
    item: usize,
    top: f32,
    n: usize,
}

impl Blocks {
    /// `counts`: how many items each group has. `heading`: the height of a heading.
    pub fn grouped(counts: &[usize], per: usize, heading: f32, step: f32) -> Blocks {
        Blocks::new(counts, per, Some(heading), step)
    }

    /// `n` items without groups.
    pub fn plain(n: usize, per: usize, step: f32) -> Blocks {
        Blocks::new(&[n], per, None, step)
    }

    fn new(counts: &[usize], per: usize, heading: Option<f32>, step: f32) -> Blocks {
        let per = per.max(1);
        let (mut line, mut item) = (0, 0);
        let mut groups = Vec::with_capacity(counts.len());
        for (g, &n) in counts.iter().enumerate() {
            // Worked out from the counts, not added up: 60 additions of a fraction would drift.
            let rows_above = line - if heading.is_some() { g } else { 0 };
            groups.push(Block { line, item, top: heading.unwrap_or(0.0) * g as f32 + rows_above as f32 * step, n });
            line += usize::from(heading.is_some()) + n.div_ceil(per);
            item += n;
        }
        Blocks { groups, items: item, per, heading, step }
    }

    fn head_lines(&self) -> usize {
        usize::from(self.heading.is_some())
    }

    /// How many lines there are.
    pub fn lines(&self) -> usize {
        self.groups.last().map_or(0, |b| b.line + self.head_lines() + b.n.div_ceil(self.per))
    }

    /// The height of everything (with the gap under the last row).
    pub fn height(&self) -> f32 {
        self.y(self.lines())
    }

    /// The group a line is in.
    fn group_of(&self, line: usize) -> usize {
        self.groups.partition_point(|b| b.line <= line).saturating_sub(1)
    }

    /// Where a line starts; the line after the last one: where everything ends.
    pub fn y(&self, line: usize) -> f32 {
        let Some(b) = self.groups.get(self.group_of(line)) else { return 0.0 };
        match (self.heading, line - b.line) {
            (_, 0) => b.top,
            (h, k) => b.top + h.unwrap_or(0.0) + (k - self.head_lines()) as f32 * self.step,
        }
    }

    /// What stands on a line (one of [`Blocks::lines`]).
    pub fn line(&self, line: usize) -> Line {
        let g = self.group_of(line);
        let Some(b) = self.groups.get(g) else { return Line::Row(0..0) };
        let k = line - b.line;
        if self.heading.is_some() && k == 0 {
            return Line::Heading(g);
        }
        let row = k - self.head_lines();
        let end = b.item + b.n;
        Line::Row((b.item + row * self.per).min(end)..(b.item + (row + 1) * self.per).min(end))
    }

    /// The line an item is on.
    pub fn line_of(&self, item: usize) -> usize {
        // The last group that starts at or before it (a group without items starts where the next does).
        let Some(b) = self.groups.get(self.groups.partition_point(|b| b.item <= item).saturating_sub(1)) else { return 0 };
        b.line + self.head_lines() + (item - b.item) / self.per
    }

    /// The lines that touch the band `top..bottom` (from the top of the first line), and `extra` more
    /// on either side: what [`rows_in`] is for rows of one height.
    pub fn lines_in(&self, top: f32, bottom: f32, extra: usize) -> Range<usize> {
        let n = self.lines();
        if n == 0 || self.step <= 0.0 || bottom < top {
            return 0..0;
        }
        // The last line that starts at or above `y`.
        let at = |y: f32| {
            let g = self.groups.partition_point(|b| b.top <= y).saturating_sub(1);
            let below = y - self.groups[g].top - self.heading.unwrap_or(0.0);
            let next = self.groups.get(g + 1).map_or(n, |b| b.line);
            if below < 0.0 {
                self.groups[g].line
            } else {
                (self.groups[g].line + self.head_lines() + (below / self.step) as usize).min(next.max(1) - 1)
            }
        };
        let (first, last) = if top >= self.height() { (n, n) } else { (at(top), (at(bottom) + 1).min(n)) };
        first.saturating_sub(extra)..(last + extra).min(n)
    }

    /// How many items there are.
    pub fn items(&self) -> usize {
        self.items
    }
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

    /// Every line of `b` by its height, added up one by one: (y, height, what is there).
    fn slow(counts: &[usize], per: usize, heading: f32, step: f32) -> Vec<(f32, f32, Line)> {
        let (mut y, mut item, mut out) = (0.0, 0, Vec::new());
        for (g, &n) in counts.iter().enumerate() {
            out.push((y, heading, Line::Heading(g)));
            y += heading;
            let end = item + n;
            while item < end {
                let to = (item + per).min(end);
                out.push((y, step, Line::Row(item..to)));
                y += step;
                item = to;
            }
        }
        out
    }

    fn check_blocks(counts: &[usize], per: usize, heading: f32, step: f32) {
        let (b, want) = (Blocks::grouped(counts, per, heading, step), slow(counts, per, heading, step));
        assert_eq!(b.lines(), want.len(), "{counts:?} per {per}");
        assert_eq!(b.items(), counts.iter().sum::<usize>());
        for (l, (y, _, what)) in want.iter().enumerate() {
            assert_eq!((b.y(l), &b.line(l)), (*y, what), "{counts:?} per {per} line {l}");
            if let Line::Row(items) = what {
                assert!(items.clone().all(|i| b.line_of(i) == l), "{counts:?} per {per}: items {items:?} are on line {l}");
            }
        }
        let end = want.last().map_or(0.0, |(y, h, _)| y + h);
        assert_eq!(b.height(), end, "{counts:?} per {per}: the heights add up");
        // Every place a page of 300 can be scrolled to, by thirds of a row: nothing on screen is missing.
        let mut top = -step;
        while top < end + step {
            let seen = b.lines_in(top, top + 300.0, 0);
            let need: Vec<usize> = (0..want.len()).filter(|l| want[*l].0 < top + 300.0 && want[*l].0 + want[*l].1 > top).collect();
            assert!(need.iter().all(|l| seen.contains(l)), "{counts:?} per {per} at {top}: {seen:?} lacks one of {need:?}");
            assert!(seen.len() <= need.len() + 2, "{counts:?} per {per} at {top}: {seen:?} for {need:?}");
            top += step / 3.0;
        }
    }

    #[test]
    fn blocks_match_adding_up_line_by_line() {
        // Whole numbers, so that adding up is exact.
        for per in [1, 2, 5] {
            for counts in [&[][..], &[1], &[7], &[5, 5], &[1, 2, 3, 4, 5, 6, 11], &[10, 1, 10, 1]] {
                check_blocks(counts, per, 40.0, 36.0);
                check_blocks(counts, per, 40.0, 228.0);
            }
        }
    }

    #[test]
    fn blocks_of_5000_items_in_60_groups() {
        let counts: Vec<usize> = (0..60).map(|g| 41 + (g * 37) % 85).collect();
        let counts: Vec<usize> = counts.iter().scan(5000, |left, n| Some((*n).min(std::mem::replace(left, *left - (*n).min(*left))))).collect();
        for per in [1, 2, 5] {
            check_blocks(&counts, per, 40.0, if per == 1 { 36.0 } else { 228.0 });
        }
    }

    #[test]
    fn a_plain_block_is_rows_in() {
        for (n, per) in [(0, 1), (1, 1), (5000, 1), (5000, 3), (11, 5)] {
            let b = Blocks::plain(n, per, 40.0);
            let rows = n.div_ceil(per);
            assert_eq!((b.lines(), b.height()), (rows, rows as f32 * 40.0));
            for (top, bottom) in [(-50.0, 30.0), (0.0, 110.0), (410.0, 510.0), (9_010.0, 9_110.0), (199_010.0, 200_390.0)] {
                let (new, old) = (b.lines_in(top, bottom, 3), rows_in(top, bottom, 40.0, rows, 3));
                if rows as f32 * 40.0 > top {
                    assert_eq!(new, old, "{n} by {per} in {top}..{bottom}");
                } else {
                    assert!(new.end == rows && old.end == rows, "{n} by {per}: below the list");
                }
            }
            if n > 0 {
                assert_eq!(b.line(b.lines() - 1), Line::Row((rows - 1) * per..n));
            }
        }
    }
}
