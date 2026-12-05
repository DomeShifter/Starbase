//! The job bar (card 189 slice 5): one card for a many-file job that runs on the server (Bin or
//! Move of thousands of files, and its Undo). Drive and Photos both use it. It sits in the
//! bottom-left corner of the page content (the Undo-toast spot), floats over the page so nothing
//! jumps, and changes in place: running (n of N, what is happening, Cancel, a progress line) >
//! finished (Undo) / cancelled half-way (what is done, Undo) / finished with refusals (listed, Undo).
//!
//! The words are worked out here too ([`job_words`]), so both apps say the same thing.
//! Colours: the house dark tip card on both themes (TIP_BG, white, VIEW_BAR_DIM, VIEW_BAR_LINK).

use super::rgb;
use crate::current::{house, radius, space, text};
use crate::deep_space;
use egui::{Align2, Color32, CornerRadius, Frame, Pos2, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

/// The widest the job bar gets (mockup card189-jobbar: 460 px at 1280 wide).
pub const JOB_BAR_MAX_WIDTH: f32 = 460.0;
/// From the page card's left edge to the bar (in line with the page content, mockup: 24 px).
pub const JOB_BAR_INSET: f32 = 24.0;
const ICON: f32 = 18.0;
const PAD: f32 = space::L;
/// The finished tick's green (house success on the dark card).
const DONE_GREEN: u32 = 0x81C995;

/// Where a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    Running,
    Finished,
    Cancelled,
}

/// What a job does, for its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobKind {
    /// To the Bin.
    Bin,
    /// To a folder (its name).
    Move(String),
    /// Back out of the Bin (the Undo of a big Bin).
    Restore,
}

/// Everything the bar shows.
#[derive(Clone, Debug, PartialEq)]
pub struct JobBar {
    pub state: JobState,
    /// The first line ("Moving 1,240 of 5,000 to the Bin").
    pub title: String,
    /// The second line, dim (or amber when `warn`), if any.
    pub detail: Option<String>,
    /// Some items were refused: amber "!" icon and detail.
    pub warn: bool,
    /// "Cancel" while running, "Undo" when done (None: no button).
    pub action: Option<String>,
    /// 0..1 while running.
    pub progress: Option<f32>,
    /// Refused items: (name, why), listed under a line.
    pub refused: Vec<(String, String)>,
}

/// What [`job_bar`] drew (rects for the test hook's real clicks).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JobBarOut {
    pub bar: Option<Rect>,
    pub action: Option<Rect>,
    pub action_clicked: bool,
}

/// 5000 → "5,000".
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// One refusal reason from the server in the bar's words ("You can only view it").
pub fn refusal_words(why: &str) -> String {
    if why.contains("only view") { "You can only view it".into() } else { why.trim_end_matches('.').to_string() }
}

/// The bar for a job: `kind`, `total` items, `done` handled so far (moved or refused), `moved`
/// actually moved, `refused` (name, server reason), `noun` ("items" / "pictures"), `app` ("Drive" /
/// "Photos"), `reloaded` (the page was reloaded while it ran).
#[allow(clippy::too_many_arguments)]
pub fn job_words(
    kind: &JobKind,
    state: JobState,
    total: usize,
    done: usize,
    moved: usize,
    refused: &[(String, String)],
    noun: &str,
    app: &str,
    reloaded: bool,
) -> JobBar {
    let to = match kind {
        JobKind::Bin => "to the Bin".to_string(),
        JobKind::Move(f) => format!("to {f}"),
        JobKind::Restore => String::new(),
    };
    let refused_rows: Vec<(String, String)> = refused.iter().map(|(n, w)| (n.clone(), refusal_words(w))).collect();
    match state {
        JobState::Running => {
            let title = match kind {
                JobKind::Restore => format!("Putting back {} of {}", thousands(done), thousands(total)),
                _ => format!("Moving {} of {} {to}", thousands(done), thousands(total)),
            };
            let detail = if reloaded {
                "Still running. Reloading the page didn't stop it.".to_string()
            } else {
                format!("You can keep using {app}. The list updates at the end.")
            };
            let progress = if total == 0 { 0.0 } else { done as f32 / total as f32 };
            JobBar { state, title, detail: Some(detail), warn: false, action: Some("Cancel".into()), progress: Some(progress), refused: vec![] }
        }
        JobState::Cancelled => {
            let stayed = total.saturating_sub(moved);
            let detail = match kind {
                JobKind::Bin => format!("{} {noun} are in the Bin. {} stayed where they were.", thousands(moved), thousands(stayed)),
                JobKind::Move(f) => format!("{} {noun} are in {f}. {} stayed where they were.", thousands(moved), thousands(stayed)),
                JobKind::Restore => format!("{} {noun} are back. {} are still in the Bin.", thousands(moved), thousands(stayed)),
            };
            let undo = (moved > 0 && *kind != JobKind::Restore).then(|| "Undo".to_string());
            JobBar { state, title: "Cancelled".into(), detail: Some(detail), warn: false, action: undo, progress: None, refused: vec![] }
        }
        JobState::Finished => {
            let title = match kind {
                JobKind::Restore => format!("{} {noun} are back", thousands(moved)),
                _ => format!("{} {noun} moved {to}", thousands(moved)),
            };
            let n = refused_rows.len();
            let detail = (n > 0).then(|| {
                let verb = if *kind == JobKind::Restore { "put back" } else { "moved" };
                if refused_rows.iter().all(|(_, w)| w == "You can only view it") {
                    format!("{n} couldn't be {verb}: you can only view {}", if n == 1 { "it" } else { "them" })
                } else {
                    format!("{n} couldn't be {verb}")
                }
            });
            let undo = (moved > 0 && *kind != JobKind::Restore).then(|| "Undo".to_string());
            JobBar { state, title, detail, warn: n > 0, action: undo, progress: None, refused: refused_rows }
        }
    }
}

/// How wide the bar is for a page `content_width` wide.
pub fn job_bar_width(content_width: f32) -> f32 {
    (content_width - 2.0 * space::L).clamp(0.0, JOB_BAR_MAX_WIDTH)
}

/// Draws `bar` with its bottom-left corner at `bottom_left` (the page content's left edge, a gap
/// above the window's bottom), `width` wide, floating over the page.
pub fn job_bar(ctx: &egui::Context, bottom_left: Pos2, width: f32, bar: &JobBar) -> JobBarOut {
    let mut out = JobBarOut::default();
    let area = egui::Area::new(egui::Id::unique("starbase_job_bar")).order(egui::Order::Foreground).pivot(Align2::LEFT_BOTTOM).fixed_pos(bottom_left);
    let shown = area.show(ctx, |ui| {
        out = job_bar_in(ui, width, bar);
    });
    out.bar = Some(shown.response.rect);
    if bar.state == JobState::Running {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
    out
}

/// The bar's card drawn in place (galleries, tests).
pub fn job_bar_in(ui: &mut Ui, width: f32, bar: &JobBar) -> JobBarOut {
    let mut out = JobBarOut::default();
    let (bg, fg, dim, link) = (rgb(house::TIP_BG), Color32::WHITE, rgb(house::VIEW_BAR_DIM), rgb(house::VIEW_BAR_LINK));
    let amber = super::inline_message::warning_colour(true);
    let r = Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(radius::PANEL))
        .shadow(super::shadow_of(deep_space::shadow::MENU))
        .inner_margin(egui::Margin { left: PAD as i8, right: PAD as i8, top: (space::M) as i8, bottom: (space::M) as i8 })
        .show(ui, |ui| {
            let inner = width - 2.0 * PAD;
            ui.set_width(inner);
            ui.spacing_mut().item_spacing = vec2(space::S + 2.0, space::XS);
            ui.horizontal_top(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(ICON, ICON), Sense::hover());
                paint_icon(ui, icon, bar, link, amber);
                ui.vertical(|ui| {
                    let text_w = inner - ICON - space::S - 2.0;
                    ui.set_width(text_w);
                    ui.horizontal(|ui| {
                        let bold = crate::header::bold(ui.ctx(), text::BODY);
                        let act_w = bar
                            .action
                            .as_ref()
                            .map_or(0.0, |a| ui.fonts_mut(|f| f.layout_no_wrap(a.clone(), bold.clone(), link).size().x) + space::L);
                        ui.add_sized(
                            vec2(text_w - act_w, ICON),
                            egui::Label::new(RichText::new(&bar.title).font(bold.clone()).color(fg)).truncate().halign(egui::Align::LEFT),
                        );
                        if let Some(a) = &bar.action {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let b = ui.add(egui::Button::new(RichText::new(a).font(bold).color(link)).frame(false));
                                out.action = Some(b.rect);
                                out.action_clicked = b.clicked();
                            });
                        }
                    });
                    if let Some(d) = &bar.detail {
                        let c = if bar.warn { amber } else { dim };
                        ui.add(egui::Label::new(RichText::new(d).size(13.0).color(c)).wrap());
                    }
                    if let Some(p) = bar.progress {
                        ui.add_space(space::S);
                        let (rect, _) = ui.allocate_exact_size(vec2(text_w, 3.0), Sense::hover());
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, CornerRadius::same(2), rgb(house::TIP_HOVER));
                        let mut part = rect;
                        part.set_width(text_w * p.clamp(0.0, 1.0));
                        painter.rect_filled(part, CornerRadius::same(2), link);
                    }
                    if !bar.refused.is_empty() {
                        ui.add_space(space::S);
                        let (line, _) = ui.allocate_exact_size(vec2(text_w, 1.0), Sense::hover());
                        ui.painter().rect_filled(line, CornerRadius::ZERO, rgb(house::TIP_HOVER));
                        ui.add_space(space::S);
                        for (name, why) in bar.refused.iter().take(5) {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    vec2(text_w * 0.6, 20.0),
                                    egui::Label::new(RichText::new(name).size(13.0).color(fg)).truncate().halign(egui::Align::LEFT),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(why).size(13.0).color(dim));
                                });
                            });
                        }
                        if bar.refused.len() > 5 {
                            ui.label(RichText::new(format!("and {} more", thousands(bar.refused.len() - 5))).size(13.0).color(dim));
                        }
                    }
                });
            });
        });
    out.bar = Some(r.response.rect);
    out
}

fn paint_icon(ui: &Ui, r: Rect, bar: &JobBar, link: Color32, amber: Color32) {
    let p = ui.painter();
    let c = r.center();
    let rad = r.width() / 2.0 - 1.5;
    match bar.state {
        JobState::Running => {
            // A turning arc: grey ring, blue quarter.
            p.circle_stroke(c, rad, Stroke::new(2.0, rgb(house::TIP_HOVER)));
            let t = ui.input(|i| i.time) as f32 * 4.0;
            let pts: Vec<Pos2> = (0..=12).map(|k| t + k as f32 * 0.13).map(|a| pos2(c.x + rad * a.cos(), c.y + rad * a.sin())).collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.0, link)));
        }
        JobState::Finished if bar.warn => {
            p.circle_stroke(c, rad, Stroke::new(1.8, amber));
            p.line_segment([c + vec2(0.0, -4.0), c + vec2(0.0, 1.5)], Stroke::new(1.8, amber));
            p.circle_filled(c + vec2(0.0, 4.2), 1.1, amber);
        }
        JobState::Finished => {
            let g = rgb(DONE_GREEN);
            p.line_segment([c + vec2(-6.0, 0.5), c + vec2(-2.0, 4.5)], Stroke::new(2.0, g));
            p.line_segment([c + vec2(-2.0, 4.5), c + vec2(6.5, -4.5)], Stroke::new(2.0, g));
        }
        JobState::Cancelled => {
            let d = rgb(house::VIEW_BAR_DIM);
            p.circle_stroke(c, rad, Stroke::new(1.6, d));
            p.line_segment([c + vec2(-3.5, -3.5), c + vec2(3.5, 3.5)], Stroke::new(1.6, d));
            p.line_segment([c + vec2(3.5, -3.5), c + vec2(-3.5, 3.5)], Stroke::new(1.6, d));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused() -> Vec<(String, String)> {
        vec![("Receipts 2026.pdf".into(), "You can only view that.".into()), ("Council letter.docx".into(), "You can only view that.".into())]
    }

    #[test]
    fn words_match_the_mockup_frames() {
        let run = job_words(&JobKind::Bin, JobState::Running, 5000, 1240, 1240, &[], "items", "Drive", false);
        assert_eq!(run.title, "Moving 1,240 of 5,000 to the Bin");
        assert_eq!(run.detail.as_deref(), Some("You can keep using Drive. The list updates at the end."));
        assert_eq!((run.action.as_deref(), run.progress), (Some("Cancel"), Some(0.248)));
        let again = job_words(&JobKind::Bin, JobState::Running, 5000, 2310, 2310, &[], "pictures", "Photos", true);
        assert_eq!(again.detail.as_deref(), Some("Still running. Reloading the page didn't stop it."));
        let done = job_words(&JobKind::Bin, JobState::Finished, 5000, 5000, 5000, &[], "pictures", "Photos", false);
        assert_eq!((done.title.as_str(), done.action.as_deref(), done.detail), ("5,000 pictures moved to the Bin", Some("Undo"), None));
        let cut = job_words(&JobKind::Bin, JobState::Cancelled, 5000, 1860, 1860, &[], "items", "Drive", false);
        assert_eq!(cut.title, "Cancelled");
        assert_eq!(cut.detail.as_deref(), Some("1,860 items are in the Bin. 3,140 stayed where they were."));
        assert_eq!(cut.action.as_deref(), Some("Undo"));
        let some = job_words(&JobKind::Bin, JobState::Finished, 5000, 5000, 4998, &refused(), "items", "Drive", false);
        assert_eq!(some.title, "4,998 items moved to the Bin");
        assert_eq!(some.detail.as_deref(), Some("2 couldn't be moved: you can only view them"));
        assert!(some.warn);
        assert_eq!(some.refused[1], ("Council letter.docx".to_string(), "You can only view it".to_string()));
        let moved = job_words(&JobKind::Move("Recipes".into()), JobState::Finished, 40, 40, 40, &[], "items", "Drive", false);
        assert_eq!(moved.title, "40 items moved to Recipes");
        let back = job_words(&JobKind::Restore, JobState::Finished, 40, 40, 40, &[], "items", "Drive", false);
        assert_eq!((back.title.as_str(), back.action), ("40 items are back", None));
    }

    #[test]
    fn thousands_and_width() {
        assert_eq!([thousands(0), thousands(999), thousands(1000), thousands(1234567)], ["0", "999", "1,000", "1,234,567"]);
        assert_eq!(job_bar_width(1200.0), JOB_BAR_MAX_WIDTH);
        assert_eq!(job_bar_width(300.0), 300.0 - 2.0 * space::L);
    }
}
