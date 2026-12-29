//! Comparing one face with many at once (card 552). Grouping compares every face with thousands of
//! others; here the numbers of [`SIDE`] faces lie side by side, so the computer does [`SIDE`] of
//! those sums in one go.
//!
//! The answers are the same to the last bit as [`super::faces::similarity`], one pair at a time:
//! each sum has a place of its own and adds the same products in the same order. Nothing is added
//! in another order or fused (Rust never does that by itself), and `+ * /` and the square root of
//! an `f32` are exactly defined (IEEE 754) on every processor we build for, so amd64 and arm64
//! decide the same too.

/// So many comparisons at once.
pub const SIDE: usize = 16;

/// Lists of numbers of one length, side by side per [`SIDE`], with the sum of squares of each.
pub struct Packed {
    dim: usize,
    data: Vec<f32>,
    norms: Vec<f32>,
}

/// The sum of squares, in the order [`super::faces::similarity`] adds it.
pub fn norm2(v: &[f32]) -> f32 {
    let mut n = 0.0f32;
    for x in v {
        n += x * x;
    }
    n
}

impl Packed {
    /// `None` when there is nothing to pack or the lengths differ: those go one pair at a time.
    pub fn new(rows: &[Vec<f32>]) -> Option<Packed> {
        let dim = rows.first()?.len();
        if dim == 0 || rows.iter().any(|r| r.len() != dim) {
            return None;
        }
        let mut data = vec![0f32; rows.len().div_ceil(SIDE) * SIDE * dim];
        for (i, row) in rows.iter().enumerate() {
            let block = i / SIDE * SIDE * dim;
            for (k, x) in row.iter().enumerate() {
                data[block + k * SIDE + i % SIDE] = *x;
            }
        }
        Some(Packed { dim, data, norms: rows.iter().map(|r| norm2(r)).collect() })
    }

    pub fn count(&self) -> usize {
        self.norms.len()
    }

    /// The sum of squares of row `i`.
    pub fn norm(&self, i: usize) -> f32 {
        self.norms[i]
    }

    /// Can `a` be compared here (is it as long as the rows)?
    pub fn fits(&self, a: &[f32]) -> bool {
        a.len() == self.dim
    }

    /// `a · row` for the rows `block * SIDE ..`; places after the last row are 0. `a` must fit.
    pub fn dots(&self, a: &[f32], block: usize) -> [f32; SIDE] {
        let mut sums = [0f32; SIDE];
        let one = SIDE * self.dim;
        for (x, row) in a.iter().zip(self.data[block * one..(block + 1) * one].as_chunks::<SIDE>().0) {
            for (s, y) in sums.iter_mut().zip(row) {
                *s += x * y;
            }
        }
        sums
    }

    /// The similarity of `a` (its sum of squares is `na`) with every row from `from` on, in order.
    pub fn similarities<'a>(&'a self, a: &'a [f32], na: f32, from: usize) -> impl Iterator<Item = (usize, f32)> + 'a {
        let n = self.count();
        (from / SIDE..n.div_ceil(SIDE)).flat_map(move |block| {
            let sums = self.dots(a, block);
            let start = block * SIDE;
            (start.max(from)..(start + SIDE).min(n)).map(move |j| {
                let nb = self.norms[j];
                (j, if na == 0.0 || nb == 0.0 { 0.0 } else { sums[j - start] / (na.sqrt() * nb.sqrt()) })
            })
        })
    }
}
