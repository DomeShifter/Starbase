//! Card notes drawn as a page (card #171, slice 1: the read view).
//!
//! A note is stored as Markdown ([`crate::note`]); this draws it the way people expect a page to look:
//! headings, **bold**, *italic*, bullets, numbers, ticks and clickable links, with no `#`, `*` or `[ ]`
//! on screen. Used by Kanban for people who can only view a card (writers keep the text box until the
//! editor slice lands) and meant for Drive's preview and Notes later, which is why it lives here.
//!
//! - [`render_model`] turns a [`Note`] into lines of styled spans (no egui, unit tested).
//! - [`rich_note`] lays every block out once per (text, width, theme), keeps the galleys in egui's temp
//!   memory, and paints only the blocks inside the clip rect, so a very long note stays cheap.
//! - Links open on one click in a new tab, for everyone (viewers included); only http, https and mailto
//!   ([`safe_link`]) ever become links. Ticks are drawn, greyed when `greyed` (viewers cannot tick).

use std::{hash::Hash, ops::Range, sync::Arc};

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Galley, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, text::CCursor, text::LayoutJob,
    vec2,
};

use crate::note::{Kind, Note, Run, safe_link};
use crate::ui::Look;

/// Body text size (the house body size; never under 12 px).
pub const BODY: f32 = 14.0;
/// Room left of a list item's text for its bullet, number or tick.
pub const LIST_PAD: f32 = 26.0;
/// Extra room per nesting step (two typed spaces) of a list item.
pub const NEST: f32 = 20.0;
/// Height of an empty line between paragraphs.
pub const GAP: f32 = 8.0;

/// What sits in front of a line's text.
#[derive(Clone, Debug, PartialEq)]
pub enum Lead {
    None,
    Bullet,
    Number(u64),
    Tick(bool),
    Quote,
    Code,
    Rule,
    /// A blank line: vertical room only.
    Gap,
}

/// A piece of text with one look. `link` is set only for links that may open ([`safe_link`]).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// Drawn in the dim colour (done ticks, quotes).
    pub dim: bool,
    pub link: Option<String>,
}

/// One block of the note as it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub lead: Lead,
    /// Heading level 1..=6, 0 for body text.
    pub level: u8,
    /// Nesting step of a list item (typed indent / 2).
    pub nest: usize,
    pub spans: Vec<Span>,
}

impl Line {
    /// The text shown (no marks).
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

fn span(r: &Run, dim: bool, strike: bool) -> Span {
    // A link that may not open (javascript:, data:) stays visible as text with its address, never clickable.
    let text = match &r.link {
        Some(l) if !safe_link(&l.url) => format!("{} ({})", r.text, l.url),
        _ => r.text.clone(),
    };
    Span {
        text,
        bold: r.style.bold,
        italic: r.style.italic,
        strike: r.style.strike || strike,
        code: r.style.code,
        dim,
        link: r.link.as_ref().map(|l| l.url.clone()).filter(|u| safe_link(u)),
    }
}

/// The note as drawn lines: one per block, in order, nothing dropped (tables, HTML and images show
/// as their own text).
pub fn render_model(note: &Note) -> Vec<Line> {
    note.blocks()
        .iter()
        .map(|b| {
            let spans = |dim: bool, strike: bool| b.runs.iter().map(|r| span(r, dim, strike)).collect::<Vec<_>>();
            let (lead, level, nest, spans) = match &b.kind {
                Kind::Paragraph => (Lead::None, 0, 0, spans(false, false)),
                Kind::Heading(l) => (Lead::None, (*l).clamp(1, 6), 0, spans(false, false)),
                Kind::Bullet { indent, .. } => (Lead::Bullet, 0, indent / 2, spans(false, false)),
                Kind::Numbered { indent, number } => (Lead::Number(*number), 0, indent / 2, spans(false, false)),
                Kind::Tick { indent, done, .. } => (Lead::Tick(*done), 0, indent / 2, spans(*done, *done)),
                Kind::Quote => (Lead::Quote, 0, 0, spans(true, false)),
                Kind::Code { .. } => (Lead::Code, 0, 0, vec![Span { text: b.text(), code: true, ..Span::default() }]),
                Kind::Rule => (Lead::Rule, 0, 0, Vec::new()),
                Kind::Blank => (Lead::Gap, 0, 0, Vec::new()),
                Kind::Kept => (Lead::None, 0, 0, vec![Span { text: b.text().trim_end_matches(['\n', '\r']).to_string(), ..Span::default() }]),
            };
            Line { lead, level, nest, spans }
        })
        .collect()
}

/// Heading sizes: level 1, 2, 3, then body size (bold).
pub fn heading_size(level: u8) -> f32 {
    match level {
        1 => 20.0,
        2 => 17.0,
        3 => 15.5,
        _ => BODY,
    }
}

/// A link inside a laid-out line: its character range and address.
#[derive(Clone, Debug)]
struct LinkAt {
    chars: Range<usize>,
    url: String,
}

#[derive(Clone)]
struct Laid {
    /// Top of the line (relative to the widget), text left, the galley.
    top: f32,
    left: f32,
    lead: Lead,
    galley: Option<Arc<Galley>>,
    height: f32,
    links: Vec<LinkAt>,
}

#[derive(Clone)]
struct Layout {
    lines: Arc<Vec<Laid>>,
    height: f32,
}

/// What [`rich_note`] drew this frame.
#[derive(Clone, Debug)]
pub struct RichNoteOut {
    /// The whole note (laid out height, available width).
    pub rect: Rect,
    /// Visible links: on-screen rect (first piece of a wrapped link) and address.
    pub links: Vec<(Rect, String)>,
    /// Visible tick boxes.
    pub ticks: Vec<Rect>,
    /// The address opened by a click this frame (already handed to the browser as a new tab).
    pub opened: Option<String>,
    /// Blocks laid out / blocks painted this frame (painting skips what is scrolled away).
    pub blocks: usize,
    pub painted: usize,
}

fn colours(look: &Look) -> (Color32, Color32, Color32, Color32) {
    // text, dim, link, code background
    (look.text, look.dim, look.accent, look.hover)
}

fn lay(ui: &Ui, look: &Look, model: &[Line], width: f32) -> Layout {
    let (text, dim, link, code_bg) = colours(look);
    let bold_id = |size: f32| crate::header::bold(ui.ctx(), size);
    let mut lines = Vec::with_capacity(model.len());
    let mut y = 0.0;
    for (i, line) in model.iter().enumerate() {
        let gap_above = if line.level > 0 && i > 0 { 6.0 } else { 0.0 };
        y += gap_above;
        let left = match line.lead {
            Lead::Bullet | Lead::Number(_) | Lead::Tick(_) => LIST_PAD + NEST * line.nest as f32,
            Lead::Quote => 14.0,
            Lead::Code => 8.0,
            _ => 0.0,
        };
        match line.lead {
            Lead::Gap => {
                lines.push(Laid { top: y, left, lead: Lead::Gap, galley: None, height: GAP, links: Vec::new() });
                y += GAP;
                continue;
            }
            Lead::Rule => {
                lines.push(Laid { top: y, left, lead: Lead::Rule, galley: None, height: 13.0, links: Vec::new() });
                y += 13.0;
                continue;
            }
            _ => {}
        }
        let size = if line.level > 0 { heading_size(line.level) } else { BODY };
        let mut job = LayoutJob::default();
        job.wrap.max_width = (width - left - if line.lead == Lead::Code { 8.0 } else { 0.0 }).max(40.0);
        let mut links = Vec::new();
        let mut at = 0;
        for s in &line.spans {
            let colour = if s.link.is_some() {
                link
            } else if s.dim {
                dim
            } else {
                text
            };
            let font = if s.code {
                FontId::new(size - 1.0, FontFamily::Monospace)
            } else if s.bold || line.level > 0 {
                bold_id(size)
            } else {
                FontId::proportional(size)
            };
            let format = egui::TextFormat {
                font_id: font,
                color: colour,
                italics: s.italic,
                strikethrough: if s.strike { Stroke::new(1.0, colour) } else { Stroke::NONE },
                underline: if s.link.is_some() { Stroke::new(1.0, colour) } else { Stroke::NONE },
                background: if s.code && line.lead != Lead::Code { code_bg } else { Color32::TRANSPARENT },
                ..Default::default()
            };
            let n = s.text.chars().count();
            if let Some(url) = &s.link {
                links.push(LinkAt { chars: at..at + n, url: url.clone() });
            }
            at += n;
            job.append(&s.text, 0.0, format);
        }
        if job.text.is_empty() {
            job.append(" ", 0.0, egui::TextFormat { font_id: FontId::proportional(size), color: text, ..Default::default() });
        }
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let pad = if line.lead == Lead::Code { 8.0 } else { 0.0 };
        let height = galley.size().y + 2.0 * pad + 2.0;
        lines.push(Laid { top: y + pad, left, lead: line.lead.clone(), galley: Some(galley), height, links });
        y += height;
    }
    Layout { lines: Arc::new(lines), height: y }
}

/// Host part of a link, for the "Opens … in a new tab" hint.
pub fn link_host(url: &str) -> &str {
    let rest = url.split_once("://").map(|(_, r)| r).or_else(|| url.split_once(':').map(|(_, r)| r)).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// Draws `src` (a stored note) as a page at the full available width. `salt` keeps two notes apart;
/// `greyed` draws ticks greyed (people who cannot change the card). Links open for everyone.
pub fn rich_note(ui: &mut Ui, salt: impl Hash + std::fmt::Debug, src: &str, look: &Look, greyed: bool) -> RichNoteOut {
    let id = egui::Id::unique(("rich_note", ui.scope_id(), salt));
    let width = ui.available_width().max(60.0);
    let bold_ready = crate::header::bold(ui.ctx(), BODY).family != FontFamily::Proportional;
    let key = egui::Id::unique((src, width.to_bits(), look.text, look.accent, bold_ready)).value();
    let cached = ui.ctx().data_mut(|d| d.get_temp::<(u64, Layout)>(id)).filter(|(k, _)| *k == key).map(|(_, l)| l);
    let layout = match cached {
        Some(l) => l,
        None => {
            let l = lay(ui, look, &render_model(&Note::parse(src)), width);
            ui.ctx().data_mut(|d| d.insert_temp(id, (key, l.clone())));
            l
        }
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, layout.height.max(BODY + 4.0)), Sense::hover());
    let mut out = RichNoteOut { rect, blocks: layout.lines.len(), opened: None, links: Vec::new(), ticks: Vec::new(), painted: 0 };
    paint(ui, id, look, &layout, rect, greyed, true, &mut out);
    out
}

/// Paints laid-out lines (only the visible ones) and fills `out` with links and ticks. `links_live`:
/// links open on a click (read view); the editor leaves clicks to the caret.
// One call per mode; a struct for eight plain values would add nothing.
#[allow(clippy::too_many_arguments)]
fn paint(ui: &mut Ui, id: egui::Id, look: &Look, layout: &Layout, rect: Rect, greyed: bool, links_live: bool, out: &mut RichNoteOut) {
    let clip = ui.clip_rect();
    let painter = ui.painter_at(clip);
    let (_, dim, _, code_bg) = colours(look);
    for (li, l) in layout.lines.iter().enumerate() {
        let top = rect.top() + l.top;
        if top > clip.bottom() || top + l.height < clip.top() {
            continue;
        }
        out.painted += 1;
        let x = rect.left() + l.left;
        let first_row = l.galley.as_ref().map(|g| g.pos_from_cursor(CCursor::new(0)).height()).unwrap_or(BODY);
        let mid = top + first_row / 2.0 + 1.0;
        match &l.lead {
            Lead::Rule => {
                painter.hline(rect.left()..=rect.right(), top + 6.5, Stroke::new(1.0, look.edge));
            }
            Lead::Bullet => {
                painter.circle_filled(Pos2::new(x - 12.0, mid), 2.5, look.text);
            }
            Lead::Number(n) => {
                painter.text(Pos2::new(x - 7.0, mid), Align2::RIGHT_CENTER, format!("{n}."), FontId::proportional(BODY), look.text);
            }
            Lead::Tick(done) => {
                let r = Rect::from_center_size(Pos2::new(x - 13.0, mid), vec2(14.0, 14.0));
                let colour = if greyed { dim } else { look.accent };
                if *done {
                    painter.rect_filled(r, CornerRadius::same(3), colour);
                    let c = r.center();
                    let mark = vec![c + vec2(-3.5, 0.0), c + vec2(-1.0, 3.0), c + vec2(4.0, -3.0)];
                    painter.add(egui::Shape::line(mark, Stroke::new(1.8, look.card)));
                } else {
                    painter.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.5, colour), StrokeKind::Inside);
                }
                out.ticks.push(r);
            }
            Lead::Quote => {
                painter.rect_filled(Rect::from_min_size(Pos2::new(rect.left() + 2.0, top), vec2(3.0, l.height - 2.0)), 1.0, look.edge);
            }
            Lead::Code => {
                painter.rect_filled(
                    Rect::from_min_max(Pos2::new(rect.left(), top - 8.0), Pos2::new(rect.right(), top + l.height - 10.0)),
                    CornerRadius::same(4),
                    code_bg,
                );
            }
            Lead::None | Lead::Gap => {}
        }
        let Some(g) = &l.galley else { continue };
        let pos = Pos2::new(x, top);
        painter.galley(pos, g.clone(), look.text);
        for (k, link) in l.links.iter().enumerate() {
            let a = g.pos_from_cursor(CCursor::new(link.chars.start));
            let b = g.pos_from_cursor(CCursor::new(link.chars.end));
            let same_row = (a.min.y - b.min.y).abs() < 1.0;
            let mut pieces = vec![Rect::from_min_max(pos + a.min.to_vec2(), pos + vec2(if same_row { b.min.x } else { g.rect.max.x }, a.max.y))];
            if !same_row {
                pieces.push(Rect::from_min_max(pos + vec2(0.0, b.min.y), pos + b.max.to_vec2()));
            }
            for (p, piece) in pieces.iter().enumerate() {
                let hit = piece.intersect(clip);
                if !hit.is_positive() {
                    continue;
                }
                if !links_live {
                    continue;
                }
                let r = ui
                    .interact(hit, id.with(("link", li, k, p)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("Opens {} in a new tab", link_host(&link.url)));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, link_text(l, link)));
                if p == 0 {
                    out.links.push((hit, link.url.clone()));
                }
                if links_live && r.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&link.url));
                    out.opened = Some(link.url.clone());
                }
            }
        }
    }
}

fn link_text(l: &Laid, link: &LinkAt) -> String {
    l.galley.as_ref().map(|g| g.text().chars().skip(link.chars.start).take(link.chars.len()).collect()).unwrap_or_default()
}

/// The board face's preview of a note: up to `max` plain lines (no marks) and whether more was cut,
/// cached per note text so a big board does not parse every card every frame.
pub fn face_lines(ctx: &egui::Context, src: &str, max: usize) -> (String, bool) {
    let id = egui::Id::unique(("rich_note_face", src, max));
    if let Some(v) = ctx.data_mut(|d| d.get_temp::<(String, bool)>(id)) {
        return v;
    }
    let mut lines = Note::parse(src).plain_lines(max + 1);
    let more = lines.len() > max;
    lines.truncate(max);
    let v = (lines.join("\n"), more);
    ctx.data_mut(|d| d.insert_temp(id, v.clone()));
    v
}

pub mod edit;

#[cfg(test)]
mod tests;
