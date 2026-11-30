//! The date slider on the right edge of a long run of pictures (the Photos library, and the open stack in
//! Places): one tick per month, spaced by how many pictures the month has, a year where the year
//! changes, and a marker for where the view is. Pressing or dragging on it names a picture to
//! jump to; the caller does the scrolling, since each view lays its pictures out its own way.

use egui::{Align2, Color32, FontId, Rect, Sense, Ui, pos2, vec2};

use super::Pic;
use crate::house;
use crate::theme;

/// How wide the slider is.
pub(super) const WIDTH: f32 = 36.0;
const PAD: f32 = 10.0;

/// Where the pointer is on the slider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hit {
    /// The pointer's height on screen (where a bubble belongs).
    pub y: f32,
    /// The picture there, counted through every month in order.
    pub index: usize,
    /// The month there (its place in the list given).
    pub month: usize,
    /// The button is down (a click or a drag); false while the pointer only hovers.
    pub pressed: bool,
}

/// "August 2024".
pub(super) fn label(year: i32, month: u32) -> String {
    format!("{} {year}", super::timeline::MONTHS[(month.clamp(1, 12) - 1) as usize])
}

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

/// The picture and the month `f` of the way down (0 = top, 1 = bottom) a slider over `months`
/// (year, pictures). None when there are no pictures.
pub(super) fn locate(months: &[(i32, usize)], f: f32) -> Option<(usize, usize)> {
    let n: usize = months.iter().map(|m| m.1).sum();
    if n == 0 {
        return None;
    }
    let index = ((f.clamp(0.0, 0.9999) * n as f32) as usize).min(n - 1);
    let mut first = 0;
    for (k, m) in months.iter().enumerate() {
        if index < first + m.1 {
            return Some((index, k));
        }
        first += m.1;
    }
    Some((index, months.len() - 1))
}

/// Draws the slider in `rect` over `months` (year, pictures), with the view marker `cur` of the
/// way down. Returns where the pointer is on it, if it is: `pressed` tells a click or drag from
/// a hover.
pub(super) fn show(ui: &Ui, rect: Rect, salt: &str, months: &[(i32, usize)], cur: f32) -> Option<Hit> {
    let n: usize = months.iter().map(|m| m.1).sum();
    if n == 0 {
        return None;
    }
    let resp = ui.interact(rect, ui.scope_id().with(salt), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let (y0, span) = (rect.min.y + PAD, rect.height() - 2.0 * PAD);
    let mut last_year = i32::MIN;
    let mut seen = 0usize;
    for &(year, count) in months {
        let y = y0 + span * seen as f32 / n as f32;
        seen += count;
        if year != last_year {
            last_year = year;
            painter.text(pos2(rect.max.x - 4.0, y), Align2::RIGHT_TOP, year.to_string(), FontId::proportional(house::NOTE), theme::text_dim());
        } else {
            painter.line_segment([pos2(rect.max.x - 10.0, y + 1.0), pos2(rect.max.x - 4.0, y + 1.0)], (1.0, theme::text_dim()));
        }
    }
    // Where the view is now.
    painter.rect_filled(Rect::from_center_size(pos2(rect.max.x - 2.0, y0 + span * cur.clamp(0.0, 1.0) + 8.0), vec2(4.0, 16.0)), 2, theme::share());
    let pressed = resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on();
    let p = if pressed { resp.interact_pointer_pos() } else { resp.hover_pos() }?;
    let (index, month) = locate(months, (p.y - y0) / span.max(1.0))?;
    Some(Hit { y: p.y, index, month, pressed })
}

/// The bubble that names the date, to the left of the slider at height `y`.
pub(super) fn bubble(ui: &Ui, rect: Rect, y: f32, label: &str) {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(house::BODY), Color32::WHITE);
    let r = Rect::from_min_size(pos2(rect.min.x - galley.size().x - 24.0, y - 14.0), galley.size() + vec2(16.0, 10.0));
    ui.painter().rect_filled(r, 8, Color32::from_black_alpha(220));
    ui.painter().galley(r.min + vec2(8.0, 5.0), galley, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locate_finds_the_picture_and_its_month() {
        // 2 pictures in the newest month, 6 in the next, 2 in the oldest: 10 in all.
        let months = [(2025, 2), (2025, 6), (2024, 2)];
        for (f, want) in
            [(-1.0, (0, 0)), (0.0, (0, 0)), (0.15, (1, 0)), (0.2, (2, 1)), (0.5, (5, 1)), (0.79, (7, 1)), (0.8, (8, 2)), (1.0, (9, 2)), (7.0, (9, 2))]
        {
            assert_eq!(locate(&months, f), Some(want), "at {f}");
        }
        assert_eq!(locate(&[], 0.5), None);
        assert_eq!(locate(&[(2025, 0)], 0.5), None);
        assert_eq!(locate(&[(2025, 1)], 0.5), Some((0, 0)));
    }

    #[test]
    fn months_group_a_dated_run() {
        let pic = |taken: &str| Pic { taken: Some(taken.to_string()), ..Default::default() };
        let run = [pic("2025-03-09T10:00:00"), pic("2025-03-01T10:00:00"), pic("2025-02-27T10:00:00"), pic("2024-03-01T10:00:00")];
        assert_eq!(months(run.iter()), [(2025, 3, 2), (2025, 2, 1), (2024, 3, 1)]);
        assert!(months([].iter()).is_empty());
        assert_eq!(label(2024, 8), "August 2024");
    }
}
