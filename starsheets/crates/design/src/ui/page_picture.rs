//! The small picture of a page in a "Page setup" window (card 630): the paper in its true shape,
//! white in both looks, with dashed lines where the margins are. Pages that differ are shown as
//! two, side by side on one scale. [`page_picture_columns`] shows one page with its columns (card 631).

use super::Look;
use crate::current::{radius, space};
use egui::{CornerRadius, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

/// One page to draw; its unit doesn't matter, as long as it is the same for all lengths.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PageShape {
    pub size: Vec2,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// From one line of text to the next, and how thick one is drawn.
const LINE_STEP: f32 = 6.0;
const LINE: f32 = 2.0;

/// The columns of a page as shares of its text's width, in the order they stand: each column's width and the
/// space after it. None at all is one column.
pub type Shares<'a> = &'a [(f32, f32)];

/// Draws one or two `pages` in a box of `size`; returns where the pages are.
pub fn page_picture(ui: &mut Ui, look: &Look, size: Vec2, pages: &[PageShape]) -> (Response, Vec<Rect>) {
    draw(ui, look, size, pages, &[], false)
}

/// Draws one `page` with its `columns`, and a `line` between them, in a box of `size`.
pub fn page_picture_columns(ui: &mut Ui, look: &Look, size: Vec2, page: &PageShape, columns: Shares<'_>, line: bool) -> Response {
    draw(ui, look, size, std::slice::from_ref(page), columns, line).0
}

fn draw(ui: &mut Ui, look: &Look, size: Vec2, pages: &[PageShape], columns: Shares<'_>, line: bool) -> (Response, Vec<Rect>) {
    let (area, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| {
        let ways: Vec<&str> = pages.iter().map(|p| if p.size.x > p.size.y { "a wide page" } else { "an upright page" }).collect();
        let many = if columns.len() > 1 { format!(" with {} columns", columns.len()) } else { String::new() };
        egui::WidgetInfo::labeled(egui::Role::Image, true, format!("Preview: {}{many}", ways.join(" and ")))
    });
    let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    p.rect_filled(area, CornerRadius::same(radius::FIELD), look.text.gamma_multiply(0.07));
    let pages = &pages[..pages.len().min(2)];
    let gap = if pages.len() > 1 { space::S } else { 0.0 };
    let room = area.shrink(space::M).size() - vec2(gap, 0.0);
    let wide: f32 = pages.iter().map(|p| p.size.x).sum();
    let tall = pages.iter().map(|p| p.size.y).fold(0.0, f32::max);
    if wide <= 0.0 || tall <= 0.0 {
        return (response, Vec::new());
    }
    let scale = (room.x / wide).min(room.y / tall);
    let mut x = area.center().x - (wide * scale + gap) / 2.0;
    let mut out = Vec::new();
    for page in pages {
        let sheet = page.size * scale;
        let rect = Rect::from_min_size(pos2(x, area.center().y - sheet.y / 2.0), sheet);
        x += sheet.x + gap;
        paint_page(&p, look, rect, page, scale, columns, line);
        out.push(rect);
    }
    (response, out)
}

fn paint_page(p: &egui::Painter, look: &Look, rect: Rect, page: &PageShape, scale: f32, columns: Shares<'_>, line: bool) {
    // Paper is white in the dark look too, so what is on it is drawn in the light look.
    let paper = &Look::LIGHT;
    p.rect(rect, CornerRadius::ZERO, paper.card, Stroke::new(1.0, look.edge), StrokeKind::Outside);
    let text = Rect::from_min_max(rect.min + vec2(page.left, page.top) * scale, rect.max - vec2(page.right, page.bottom) * scale);
    if text.width() < 1.0 || text.height() < 1.0 {
        return;
    }
    let corners = [text.left_top(), text.right_top(), text.right_bottom(), text.left_bottom(), text.left_top()];
    p.extend(Shape::dashed_line(&corners, Stroke::new(1.0, paper.accent), 3.0, 2.0));
    let inner = text.shrink(3.0);
    let grey = paper.text.gamma_multiply(0.25);
    let (places, lines) = column_places(inner, columns);
    for x in lines.into_iter().filter(|_| line) {
        p.vline(x, inner.y_range(), Stroke::new(1.0, paper.text.gamma_multiply(0.6)));
    }
    for column in places {
        // Too narrow for lines of text.
        if column.width() < if columns.len() > 1 { 1.0 } else { LINE_STEP } {
            continue;
        }
        let (mut y, mut n) = (column.top() + LINE / 2.0, 1);
        while y + LINE / 2.0 <= column.bottom() {
            // Every fifth line ends a paragraph.
            let long = if n % 5 == 0 { 0.5 } else { 1.0 };
            p.hline(column.left()..=column.left() + column.width() * long, y, Stroke::new(LINE, grey));
            y += LINE_STEP;
            n += 1;
        }
    }
}

/// Where `columns` stand in the text's rectangle, and the middle of each space between two.
fn column_places(text: Rect, columns: Shares<'_>) -> (Vec<Rect>, Vec<f32>) {
    let Some((_, before)) = columns.split_last().filter(|(_, before)| !before.is_empty()) else { return (vec![text], Vec::new()) };
    let (mut x, mut places, mut lines) = (text.left(), Vec::new(), Vec::new());
    for (i, (width, space)) in columns.iter().enumerate() {
        let right = (x + width * text.width()).min(text.right());
        places.push(Rect::from_min_max(pos2(x, text.top()), pos2(right.max(x), text.bottom())));
        if i < before.len() {
            lines.push(right + space * text.width() / 2.0);
        }
        x = (right + space * text.width()).min(text.right());
    }
    (places, lines)
}

#[cfg(test)]
mod tests;
