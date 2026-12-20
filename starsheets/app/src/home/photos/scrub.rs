//! The date rail on the right edge of a long run of pictures (the Photos library, and the open
//! stack in Places). The rail itself is the shared part `starbase_design::ui::date_rail` (card
//! 209: years spaced at least 20 px apart, a guaranteed slice per year, empty years folded into a
//! break, round years first, fine drag); this file turns a run of pictures into its months and
//! draws the rail with the house colours. The caller does the scrolling, since each view lays its
//! pictures out its own way.

use egui::{Rect, Ui};
pub(super) use starbase_design::ui::date_rail::{Layout, RailOut, Seg, WIDTH, WheelBubble, date_bubble, layout, seg_at};

use super::Pic;
use crate::house;

/// The months of a run of pictures that is already in date order: (year, month, pictures).
pub(super) fn months<'a>(pics: impl Iterator<Item = &'a Pic>) -> Vec<(i32, u32, usize)> {
    let mut out: Vec<(i32, u32, usize)> = Vec::new();
    for p in pics {
        let (y, m, ..) = super::timeline::when(p);
        match out.last_mut() {
            Some(last) if last.0 == y && last.1 == m => last.2 += 1,
            _ => out.push((y, m, 1)),
        }
    }
    out
}

/// Months as rail segments measured in pictures (picture `i` sits at `i`): for a view laid out in
/// rows of pictures, where a month's height follows its picture count.
pub(super) fn by_pictures(months: &[(i32, u32, usize)]) -> Vec<Seg> {
    let mut at = 0.0;
    months
        .iter()
        .map(|&(year, month, n)| {
            let s = Seg { year, month: Some(month), l0: at, l1: at + n as f32 };
            at += n as f32;
            s
        })
        .collect()
}

/// A rail and the layout it was drawn from, kept while the run and the rail's height stay the same.
#[derive(Default)]
pub(in crate::home) struct Rail {
    key: Option<(u64, usize, u32)>,
    pub lay: Layout,
    pub wheel: WheelBubble,
    /// For the test hook: what was drawn last.
    pub out: RailOut,
}

impl Rail {
    /// Draws the rail for `segs` in `rect` with the marker at view position `cur`; `stamp` tells one
    /// run from another (the layout is re-made when it, the segments or the height change).
    pub fn show(&mut self, ui: &Ui, rect: Rect, salt: &str, segs: &[Seg], cur: f32, stamp: u64) -> &RailOut {
        let key = (stamp, segs.len(), rect.height().to_bits());
        if self.key != Some(key) {
            self.key = Some(key);
            self.lay = layout(segs, rect.height());
        }
        self.out = starbase_design::ui::date_rail::date_rail(ui, &house::house_look(), rect, salt, segs, &self.lay, cur);
        &self.out
    }

    /// The bubble's text and height: the rail's own hit while hovered or pressed, else for a moment
    /// after a wheel scroll, the month at the top of the view beside the marker.
    pub fn bubble(&mut self, ui: &Ui, segs: &[Seg], cur: f32) -> Option<(f32, String)> {
        let busy = self.out.hit.is_some();
        let wheel = self.wheel.update(ui, cur, busy);
        if let Some(h) = &self.out.hit {
            return Some((h.y, h.text.clone()));
        }
        (wheel && !segs.is_empty()).then(|| seg_at(segs, cur).map(|k| (self.out.marker.center().y, segs[k].name()))).flatten()
    }

    /// For the test hook.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn state(&self) -> serde_json::Value {
        let r = |r: &Rect| [r.min.x, r.min.y, r.max.x, r.max.y];
        serde_json::json!({
            "labels": self.out.labels.iter().map(|(t, b)| serde_json::json!({ "text": t, "rect": r(b) })).collect::<Vec<_>>(),
            "breaks": self.out.breaks.iter().map(|(t, b)| serde_json::json!({ "text": t, "rect": r(b) })).collect::<Vec<_>>(),
            "dots": self.lay.dots.len(),
            "dashes": self.lay.dashes.len(),
            "marker": r(&self.out.marker),
            "fine": self.out.hit.as_ref().is_some_and(|h| h.fine),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_group_a_dated_run() {
        let pic = |taken: &str| Pic { taken: Some(taken.to_string()), ..Default::default() };
        let run = [pic("2025-03-09T10:00:00"), pic("2025-03-01T10:00:00"), pic("2025-02-27T10:00:00"), pic("2024-03-01T10:00:00")];
        let m = months(run.iter());
        assert_eq!(m, [(2025, 3, 2), (2025, 2, 1), (2024, 3, 1)]);
        assert!(months([].iter()).is_empty());
        let segs = by_pictures(&m);
        assert_eq!(segs.iter().map(|s| (s.l0, s.l1)).collect::<Vec<_>>(), [(0.0, 2.0), (2.0, 3.0), (3.0, 4.0)]);
        assert_eq!(segs[2].name(), "March 2024");
    }
}
