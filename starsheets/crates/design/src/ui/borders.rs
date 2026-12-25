//! The parts of a "Borders and shading" window (card 624): the row of border buttons, the paper
//! that shows what Apply will do, lines and colours as rows of a list. They know nothing of a
//! document: the app gives them what to draw.

use super::{ICON_SIZE, Look, ui_font};
use crate::current::{radius, size, space, text};
use egui::{Align2, Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

/// The line kinds that are drawn differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Solid,
    Dashed,
    Dotted,
    Double,
    Triple,
    DashDot,
    Wavy,
}

/// One drawn border line; `width` in the painter's points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderLine {
    pub kind: LineKind,
    pub width: f32,
    pub colour: Color32,
}

/// Paints `line` from `a` to `b` (level or upright), centred on them.
pub fn paint_border_line(p: &Painter, a: Pos2, b: Pos2, line: BorderLine) {
    let w = line.width.max(1.0);
    let stroke = Stroke::new(w, line.colour);
    let across = (b - a).normalized().rot90();
    let parallel = |gaps: &[f32], w: f32| {
        for g in gaps {
            p.line_segment([a + across * *g, b + across * *g], Stroke::new(w, line.colour));
        }
    };
    match line.kind {
        LineKind::Solid => {
            p.line_segment([a, b], stroke);
        }
        LineKind::Dashed => {
            p.extend(Shape::dashed_line(&[a, b], stroke, 4.0 + 2.0 * w, 2.0 + w));
        }
        LineKind::Dotted => {
            p.extend(Shape::dashed_line(&[a, b], stroke, w, 1.5 * w));
        }
        LineKind::DashDot => {
            p.extend(Shape::dashed_line_with_offset(&[a, b], stroke, &[4.0 + 2.0 * w, w], &[2.0 + w, 2.0 + w], 0.0));
        }
        LineKind::Double => {
            let thin = (w / 3.0).max(1.0);
            parallel(&[-thin, thin], thin);
        }
        LineKind::Triple => {
            let thin = (w / 5.0).max(1.0);
            parallel(&[-2.0 * thin, 0.0, 2.0 * thin], thin);
        }
        LineKind::Wavy => {
            let (along, len) = ((b - a).normalized(), a.distance(b));
            let pts = (0..=(len / 1.5) as usize).map(|i| {
                let t = i as f32 * 1.5;
                a + along * t + across * ((t * 0.9).sin() * 1.5)
            });
            p.add(Shape::line(pts.collect(), Stroke::new((w / 2.0).max(1.0), line.colour)));
        }
    }
}

/// Paints the lines of `sides` (top, bottom, left, right) round `r`.
fn paint_sides(p: &Painter, r: Rect, sides: &[Option<BorderLine>; 4]) {
    let ends =
        [(r.left_top(), r.right_top()), (r.left_bottom(), r.right_bottom()), (r.left_top(), r.left_bottom()), (r.right_top(), r.right_bottom())];
    for (side, (a, b)) in sides.iter().zip(ends) {
        if let Some(line) = side {
            paint_border_line(p, a, b, *line);
        }
    }
}

/// The names of the four sides, in the order every array of sides here has.
pub const SIDE_NAMES: [&str; 4] = ["Top", "Bottom", "Left", "Right"];

/// A button of [`border_buttons`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderPick {
    None,
    Box,
    /// Index into [`SIDE_NAMES`].
    Side(usize),
}

/// The row "None, Box, then Top, Bottom, Left, Right": which are lit. `sides: None` leaves the
/// four sides out (a border round words is always a whole box).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BorderButtons {
    pub none: bool,
    pub all: bool,
    pub sides: Option<[bool; 4]>,
}

/// Draws the row and returns what was clicked, with each button's name and place. The sides stand
/// where they are on the page, so the row is never mirrored.
pub fn border_buttons(ui: &mut Ui, look: &Look, lit: &BorderButtons) -> (Option<BorderPick>, Vec<(&'static str, Response)>) {
    let mut picked = None;
    let mut out = Vec::new();
    let mut buttons = vec![(BorderPick::None, "None", lit.none), (BorderPick::Box, "Box", lit.all)];
    for (i, on) in lit.sides.iter().flatten().enumerate() {
        buttons.push((BorderPick::Side(i), SIDE_NAMES[i], *on));
    }
    ui.allocate_ui_with_layout(vec2(ui.available_width(), size::BUTTON_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        for (pick, name, on) in buttons {
            if pick == BorderPick::Side(0) {
                let (r, _) = ui.allocate_exact_size(vec2(space::S + 1.0, size::BUTTON_HEIGHT), Sense::hover());
                ui.painter().vline(r.center().x, r.shrink(space::S).y_range(), Stroke::new(1.0, look.edge));
            }
            let r = border_button(ui, look, pick, name, on);
            if r.clicked() {
                picked = Some(pick);
            }
            out.push((name, r));
        }
    });
    (picked, out)
}

fn border_button(ui: &mut Ui, look: &Look, pick: BorderPick, name: &str, on: bool) -> Response {
    let side = matches!(pick, BorderPick::Side(_));
    let font = ui_font(ui.style(), text::BODY);
    let word = (!side).then(|| ui.painter().layout_no_wrap(name.to_string(), font, look.text));
    let w = word.as_ref().map_or(size::BUTTON_HEIGHT, |g| ICON_SIZE + space::S + g.size().x + 2.0 * space::M);
    let (rect, r) = ui.allocate_exact_size(vec2(w, size::BUTTON_HEIGHT), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, format!("Border: {name}")));
    let p = ui.painter();
    let fill = match (on, r.hovered() && enabled) {
        (true, _) => look.selected,
        (_, true) => look.hover,
        _ => Color32::TRANSPARENT,
    };
    let edge = if on || r.has_focus() { Stroke::new(1.0, look.accent) } else { Stroke::NONE };
    p.rect(rect, CornerRadius::same(radius::BUTTON), fill, edge, StrokeKind::Inside);
    let left = if side { rect.center().x - ICON_SIZE / 2.0 } else { rect.left() + space::M };
    let icon = Rect::from_min_size(pos2(left, rect.center().y - ICON_SIZE / 2.0), vec2(ICON_SIZE, ICON_SIZE)).shrink(3.5);
    let thick = Stroke::new(2.0, look.text);
    match pick {
        BorderPick::None => {
            p.circle_stroke(icon.center(), icon.width() / 2.0, Stroke::new(1.5, look.text));
            let d = icon.width() / 2.0 * std::f32::consts::FRAC_1_SQRT_2;
            p.line_segment([icon.center() + vec2(-d, -d), icon.center() + vec2(d, d)], Stroke::new(1.5, look.text));
        }
        BorderPick::Box => {
            p.rect_stroke(icon, CornerRadius::ZERO, thick, StrokeKind::Middle);
        }
        BorderPick::Side(i) => {
            let line = |kind, width| Some(BorderLine { kind, width, colour: look.text });
            let mut sides = [line(LineKind::Dotted, 1.0); 4];
            sides[i] = line(LineKind::Solid, 2.0);
            paint_sides(p, icon, &sides);
        }
    }
    if let Some(g) = word {
        p.galley(pos2(left + ICON_SIZE + space::S, rect.center().y - g.size().y / 2.0), g, look.text);
    }
    if side { r.on_hover_text(name) } else { r }
}

/// A piece of a paragraph on the paper: its words, the box round them, the colour behind them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreviewSpan {
    pub text: String,
    pub line: Option<BorderLine>,
    pub fill: Option<Color32>,
}

/// A paragraph on the paper.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreviewPara {
    pub spans: Vec<PreviewSpan>,
    /// Top, bottom, left, right.
    pub sides: [Option<BorderLine>; 4],
    pub fill: Option<Color32>,
    /// The page draws it and the next one as one box.
    pub joined: bool,
}

/// What [`border_preview`] shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BorderPreview {
    /// At most three are drawn; `more` says how many follow.
    pub paras: Vec<PreviewPara>,
    pub more: usize,
    /// A whole page with a border instead of paragraphs.
    pub page: Option<[Option<BorderLine>; 4]>,
}

/// The words' size on the paper, and the height of a line.
const PAPER_TEXT: f32 = 14.0;
const PAPER_LINE: f32 = 18.0;
/// From a border to the words in it.
const PAPER_PAD: f32 = 5.0;
/// From the paper's edge to a paragraph's border.
const PAPER_MARGIN: f32 = 26.0;
/// Between two boxes, and between the grey bars that stand for other text.
const PAPER_GAP: f32 = 8.0;
/// Room for "and 9 more paragraphs".
const PAPER_MORE: f32 = 16.0;

/// Where [`border_preview`] drew each box of paragraphs.
pub struct PreviewOut {
    pub response: Response,
    pub boxes: Vec<Rect>,
}

/// White paper `height` tall, in light and dark, with the real words and the lines round them as
/// they will be, between grey bars for the text above and below.
pub fn border_preview(ui: &mut Ui, look: &Look, height: f32, shown: &BorderPreview) -> PreviewOut {
    let (paper, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let words: Vec<&str> = shown.paras.iter().flat_map(|p| p.spans.iter().map(|s| s.text.as_str())).collect();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("Preview: {}", words.concat())));
    let p = ui.painter().with_clip_rect(paper.intersect(ui.clip_rect()));
    p.rect(paper, CornerRadius::same(radius::FIELD), Look::LIGHT.card, Stroke::new(1.0, look.edge), StrokeKind::Inside);
    let grey = Look::LIGHT.text.gamma_multiply(0.18);
    let mut boxes = Vec::new();
    if let Some(sides) = &shown.page {
        let h = height - 2.0 * space::M;
        let page = Rect::from_center_size(paper.center(), vec2(h * 0.72, h));
        p.rect(page, CornerRadius::ZERO, Look::LIGHT.card, Stroke::new(1.0, grey), StrokeKind::Inside);
        let edge = page.shrink(space::S);
        paint_sides(&p, edge, sides);
        let inner = edge.shrink(space::M);
        let mut y = inner.top();
        while y < inner.bottom() {
            let last = y + PAPER_GAP >= inner.bottom();
            bar(&p, pos2(inner.left(), y), inner.width() * if last { 0.5 } else { 1.0 }, grey);
            y += PAPER_GAP;
        }
        boxes.push(edge);
        return PreviewOut { response, boxes };
    }
    let shown_paras = &shown.paras[..shown.paras.len().min(3)];
    let rows = if shown_paras.len() == 1 { 3 } else { 2 };
    let area = paper.shrink2(vec2(PAPER_MARGIN, 0.0));
    let texts: Vec<_> = shown_paras.iter().map(|q| layout_para(ui, q, area.width() - 2.0 * PAPER_PAD, rows)).collect();
    // One box after another: (first, last) of each.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for i in 0..shown_paras.len() {
        match groups.last_mut() {
            Some(g) if shown_paras[i - 1].joined => g.1 = i,
            _ => groups.push((i, i)),
        }
    }
    let tall = |g: &(usize, usize)| (g.0..=g.1).map(|i| texts[i].size().y.max(PAPER_LINE)).sum::<f32>() + 2.0 * PAPER_PAD;
    let more = if shown.more > 0 { PAPER_MORE } else { 0.0 };
    let body = groups.iter().map(tall).sum::<f32>() + PAPER_GAP * groups.len().saturating_sub(1) as f32 + more;
    let bars = (((height - body) / 2.0 - PAPER_GAP) / PAPER_GAP).floor().clamp(0.0, 2.0) as usize;
    let mut y = paper.center().y - body / 2.0;
    for k in 0..bars {
        bar(
            &p,
            pos2(area.left() + PAPER_PAD, y - PAPER_GAP * (k as f32 + 1.0)),
            (area.width() - 2.0 * PAPER_PAD) * if k == 0 { 0.5 } else { 1.0 },
            grey,
        );
    }
    for g in &groups {
        let rect = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), tall(g)));
        let mut line_y = y + PAPER_PAD;
        for i in g.0..=g.1 {
            let h = texts[i].size().y.max(PAPER_LINE);
            // The colour runs on to the box's edge above the first and below the last.
            let top = if i == g.0 { rect.top() } else { line_y };
            let bottom = if i == g.1 { rect.bottom() } else { line_y + h };
            if let Some(c) = shown_paras[i].fill {
                p.rect_filled(Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), bottom)), CornerRadius::ZERO, c);
            }
            let at = pos2(rect.left() + PAPER_PAD, line_y);
            if shown_paras[i].spans.iter().all(|s| s.text.trim().is_empty()) {
                bar(&p, at + vec2(0.0, PAPER_LINE / 2.0), rect.width() * 0.4, grey);
            } else {
                paint_words(&p, at, &shown_paras[i], &texts[i]);
            }
            line_y += h;
        }
        paint_sides(&p, rect, &shown_paras[g.0].sides);
        boxes.push(rect);
        y = rect.bottom() + PAPER_GAP;
    }
    y -= PAPER_GAP;
    if shown.more > 0 {
        let words = if shown.more == 1 { "and 1 more paragraph".to_string() } else { format!("and {} more paragraphs", shown.more) };
        p.text(
            pos2(area.left() + PAPER_PAD, y + PAPER_MORE / 2.0 + 2.0),
            Align2::LEFT_CENTER,
            words,
            ui_font(ui.style(), text::NOTE),
            Look::LIGHT.dim,
        );
        y += PAPER_MORE;
    }
    for k in 0..bars {
        bar(
            &p,
            pos2(area.left() + PAPER_PAD, y + PAPER_GAP * (k as f32 + 1.0)),
            (area.width() - 2.0 * PAPER_PAD) * if k == 0 { 1.0 } else { 0.5 },
            grey,
        );
    }
    PreviewOut { response, boxes }
}

/// A grey bar that stands for a line of other text, its middle at `at`.
fn bar(p: &Painter, at: Pos2, width: f32, colour: Color32) {
    p.line_segment([at, at + vec2(width, 0.0)], Stroke::new(3.0, colour));
}

fn layout_para(ui: &Ui, para: &PreviewPara, width: f32, rows: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    let font = ui_font(ui.style(), PAPER_TEXT);
    for s in &para.spans {
        let format = egui::TextFormat { line_height: Some(PAPER_LINE), ..egui::TextFormat::simple(font.clone(), Look::LIGHT.text) };
        job.append(&s.text, 0.0, format);
    }
    job.wrap = egui::text::TextWrapping { max_width: width, max_rows: rows, ..Default::default() };
    ui.painter().layout_job(job)
}

/// The words, with the colour behind and the box round each span that has one: a closed box on
/// every line, as the page draws it.
fn paint_words(p: &Painter, at: Pos2, para: &PreviewPara, galley: &std::sync::Arc<egui::Galley>) {
    let mut owner = Vec::new();
    for (i, s) in para.spans.iter().enumerate() {
        owner.extend(s.text.chars().map(|_| i));
    }
    let mut pieces: Vec<(usize, Rect)> = Vec::new();
    let mut n = 0;
    for row in &galley.rows {
        let mut last = None;
        for g in &row.glyphs {
            let Some(&i) = owner.get(n) else { break };
            n += 1;
            let r = g.logical_rect().translate(at.to_vec2() + row.pos.to_vec2());
            let r = Rect::from_min_max(pos2(r.left(), at.y + row.pos.y + 1.0), pos2(r.right(), at.y + row.pos.y + PAPER_LINE - 1.0));
            match pieces.last_mut() {
                Some((j, all)) if last == Some(i) && *j == i => *all = all.union(r),
                _ => pieces.push((i, r)),
            }
            last = Some(i);
        }
    }
    for (i, r) in &pieces {
        if let Some(c) = para.spans[*i].fill {
            p.rect_filled(*r, CornerRadius::ZERO, c);
        }
    }
    p.galley(at, galley.clone(), Look::LIGHT.text);
    for (i, r) in &pieces {
        if let Some(line) = para.spans[*i].line {
            paint_sides(p, r.expand2(vec2(1.0, 0.0)), &[Some(line); 4]);
        }
    }
}

/// A list of lines, each drawn as it is; `names` say what they are (hover, screen readers).
/// Returns the row that was chosen; a click closes the menu.
pub fn line_choices(ui: &mut Ui, look: &Look, lines: &[(LineKind, &str)], chosen: Option<usize>) -> (Option<usize>, Vec<Response>) {
    let mut out = Vec::new();
    for (i, (kind, name)) in lines.iter().enumerate() {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width().clamp(120.0, 160.0), size::ROW_HEIGHT), Sense::click());
        let on = chosen == Some(i);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, *name));
        choice_fill(ui, look, rect, &r, on);
        let y = rect.center().y;
        let line = BorderLine { kind: *kind, width: 2.0, colour: look.text };
        paint_border_line(ui.painter(), pos2(rect.left() + space::M, y), pos2(rect.right() - space::M, y), line);
        if r.clicked() {
            ui.close();
        }
        out.push(r.on_hover_text(*name));
    }
    focus_first(ui, &out, chosen);
    (out.iter().position(Response::clicked), out)
}

fn choice_fill(ui: &Ui, look: &Look, rect: Rect, r: &Response, on: bool) {
    let fill = match (on, r.hovered() || r.has_focus()) {
        (true, _) => look.selected,
        (_, true) => look.hover,
        _ => Color32::TRANSPARENT,
    };
    let edge = if r.has_focus() { Stroke::new(1.0, look.accent) } else { Stroke::NONE };
    ui.painter().rect(rect, CornerRadius::same(radius::FIELD), fill, edge, StrokeKind::Inside);
}

/// The first arrow key goes to the chosen one; from there egui moves the focus itself.
fn focus_first(ui: &Ui, all: &[Response], chosen: Option<usize>) {
    if !all.iter().any(Response::has_focus)
        && ui.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::ArrowUp))
        && let Some(r) = all.get(chosen.unwrap_or(0))
    {
        r.request_focus();
    }
}

/// Diameter of a colour in [`colour_grid`].
const COLOUR: f32 = 20.0;

/// The width [`colour_grid`] takes with this many colours beside each other.
pub fn colour_grid_width(columns: usize) -> f32 {
    columns as f32 * (COLOUR + 2.0 * space::XS) - space::XS
}

/// Rows of round colours to choose from, `(rgb, name)`; a click closes the menu.
pub fn colour_grid(ui: &mut Ui, look: &Look, rows: &[&[([u8; 3], &str)]], chosen: Option<[u8; 3]>) -> (Option<[u8; 3]>, Vec<Response>) {
    let (mut picked, mut out) = (None, Vec::new());
    ui.spacing_mut().item_spacing = vec2(space::XS, space::XS);
    for row in rows {
        ui.horizontal(|ui| {
            for (rgb, name) in *row {
                let (rect, r) = ui.allocate_exact_size(vec2(COLOUR + space::XS, COLOUR + space::XS), Sense::click());
                let on = chosen == Some(*rgb);
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, *name));
                colour_dot(ui.painter(), look, rect.center(), COLOUR, super::data_colour(*rgb));
                if on || r.hovered() || r.has_focus() {
                    let ring = Stroke::new(if on { 2.0 } else { 1.0 }, look.accent);
                    ui.painter().circle_stroke(rect.center(), COLOUR / 2.0 + 1.5, ring);
                }
                if r.clicked() {
                    picked = Some(*rgb);
                    ui.close();
                }
                out.push(r.on_hover_text(*name));
            }
        });
    }
    (picked, out)
}

/// A round sample of a colour with a thin edge, so white shows on white.
fn colour_dot(p: &Painter, look: &Look, at: Pos2, d: f32, colour: Color32) {
    p.circle(at, d / 2.0, colour, Stroke::new(1.0, look.edge));
}

#[cfg(test)]
#[path = "borders_tests.rs"]
mod borders_tests;
