//! Where the character picker opens: beside the place where one types, never over it.
use egui::{Rect, Vec2, pos2, vec2};

/// The panel's width, its height when there is room, and the least it may shrink to.
pub const WIDTH: f32 = 408.0;
pub const HEIGHT: f32 = 470.0;
pub const LEAST_HEIGHT: f32 = 360.0;
/// Between the panel and the caret, and the window's edge.
const GAP: f32 = 8.0;

/// Whether a panel at `panel` hides the caret (or touches it).
pub fn covers(panel: Rect, caret: Rect) -> bool {
    panel.expand(2.0).intersects(caret)
}

/// Moves `panel` inside `window`.
pub fn inside(window: Rect, panel: Rect) -> Rect {
    let w = window.shrink(GAP);
    let at = |v: f32, lo: f32, hi: f32| v.min(hi).max(lo);
    let min = pos2(at(panel.left(), w.left(), w.right() - panel.width()), at(panel.top(), w.top(), w.bottom() - panel.height()));
    Rect::from_min_size(min, panel.size())
}

/// The first place that fits: under the caret's line, above it, beside it on the side with more
/// room; first within `page` (the room below the toolbar), then within the whole `window`. Under and
/// above it may shrink to [`LEAST_HEIGHT`]. Without a caret in view: the right of the page.
pub fn place(window: Rect, page: Rect, caret: Option<Rect>) -> Rect {
    let page = page.intersect(window);
    let sized = |x: f32, y: f32, h: f32| Rect::from_min_size(pos2(x, y), vec2(WIDTH, h));
    let Some(caret) = caret else {
        return inside(window, sized(page.right() - WIDTH - 2.0 * GAP, page.top() + GAP, HEIGHT.min(page.height() - 2.0 * GAP).max(LEAST_HEIGHT)));
    };
    let mut last = None;
    for room in [page.shrink(GAP), window.shrink(GAP)] {
        let below = room.bottom() - caret.bottom() - GAP;
        if below >= LEAST_HEIGHT {
            return inside(window, sized(caret.left(), caret.bottom() + GAP, below.min(HEIGHT)));
        }
        let above = caret.top() - GAP - room.top();
        if above >= LEAST_HEIGHT {
            let h = above.min(HEIGHT);
            return inside(window, sized(caret.left(), caret.top() - GAP - h, h));
        }
        let size: Vec2 = vec2(WIDTH, HEIGHT.min(room.height()));
        let (left, right) = (caret.left() - GAP - room.left(), room.right() - caret.right() - GAP);
        let x = if right >= left { caret.right() + GAP } else { caret.left() - GAP - WIDTH };
        let beside = inside(window, Rect::from_min_size(pos2(x, caret.center().y - size.y / 2.0), size));
        if left.max(right) >= WIDTH && size.y >= LEAST_HEIGHT {
            return beside;
        }
        last = Some(beside);
    }
    last.unwrap_or(sized(window.left(), window.top(), LEAST_HEIGHT))
}
