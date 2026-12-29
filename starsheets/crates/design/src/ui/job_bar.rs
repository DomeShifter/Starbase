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
    /// No known length yet (counting, waiting): a sliding stretch instead of a filling line.
    pub sweep: bool,
    /// Card 177 B4: one line per move when several run together ("Moving 3 items"), each with its
    /// own button. Empty: the bar is one job, as always.
    pub rows: Vec<JobRow>,
    /// Card 586: a × at the end of the first line, for a bar that stays until it is closed.
    pub close: bool,
}

/// One move on the combined card (mockup card177-b, picture 4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRow {
    /// "Big to Games".
    pub label: String,
    /// Dim, at the right: "2.1 of 5.2 GB" or "Waiting to move".
    pub status: String,
    /// "Cancel" (None once it can't be stopped any more).
    pub action: Option<String>,
}

/// What [`job_bar`] drew (rects for the test hook's real clicks).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobBarOut {
    pub bar: Option<Rect>,
    pub action: Option<Rect>,
    pub action_clicked: bool,
    /// The combined card's buttons: (row number, where).
    pub row_actions: Vec<(usize, Rect)>,
    /// The row whose button was clicked.
    pub row_clicked: Option<usize>,
    pub close: Option<Rect>,
    pub closed: bool,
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

/// Why an item isn't among those that went: it was in the Bin before.
const ALREADY: &str = "It was already in the Bin";

/// One refusal reason from the server in the bar's words ("You can only view it").
pub fn refusal_words(why: &str) -> String {
    if why.contains("only view") { "You can only view it".into() } else { why.trim_end_matches('.').to_string() }
}

/// "1 picture" / "5,000 pictures"; without a noun just the number.
fn count(n: usize, noun: &str) -> String {
    let noun = if n == 1 { noun.strip_suffix('s').unwrap_or(noun) } else { noun };
    format!("{} {noun}", thousands(n)).trim_end().to_string()
}

/// [`count`] with "is" or "are".
fn are(n: usize, noun: &str) -> String {
    format!("{} {}", count(n, noun), if n == 1 { "is" } else { "are" })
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
            JobBar {
                state,
                title,
                detail: Some(detail),
                warn: false,
                action: Some("Cancel".into()),
                progress: Some(progress),
                refused: vec![],
                sweep: false,
                rows: vec![],
                close: false,
            }
        }
        JobState::Cancelled => {
            let stayed = total.saturating_sub(moved);
            let stay = format!("{} stayed where {}.", thousands(stayed), if stayed == 1 { "it was" } else { "they were" });
            let detail = match kind {
                JobKind::Bin => format!("{} in the Bin. {stay}", are(moved, noun)),
                JobKind::Move(f) => format!("{} in {f}. {stay}", are(moved, noun)),
                JobKind::Restore => format!("{} back. {} still in the Bin.", are(moved, noun), are(stayed, "")),
            };
            let undo = (moved > 0 && *kind != JobKind::Restore).then(|| "Undo".to_string());
            JobBar {
                state,
                title: "Cancelled".into(),
                detail: Some(detail),
                warn: false,
                action: undo,
                progress: None,
                refused: vec![],
                sweep: false,
                rows: vec![],
                close: false,
            }
        }
        JobState::Finished => {
            let title = match kind {
                JobKind::Restore => format!("{} back", are(moved, noun)),
                _ => format!("{} moved {to}", count(moved, noun)),
            };
            // Somebody else's work, or another tab's: nothing went wrong with these.
            let was = refused_rows.iter().filter(|(_, w)| w == ALREADY).count();
            let was_there =
                (was > 0).then(|| format!("{} already in the Bin", if was == 1 { "1 was".into() } else { format!("{} were", thousands(was)) }));
            let n = refused_rows.len() - was;
            let no = (n > 0).then(|| {
                let verb = if *kind == JobKind::Restore { "put back" } else { "moved" };
                if refused_rows.iter().filter(|(_, w)| w != ALREADY).all(|(_, w)| w == "You can only view it") {
                    format!("{n} couldn't be {verb}: you can only view {}", if n == 1 { "it" } else { "them" })
                } else {
                    format!("{n} couldn't be {verb}")
                }
            });
            let detail = match (was_there, no) {
                (Some(a), Some(b)) => Some(format!("{a}. {b}")),
                (a, b) => a.or(b),
            };
            let undo = (moved > 0 && *kind != JobKind::Restore).then(|| "Undo".to_string());
            JobBar {
                state,
                title,
                detail,
                warn: n > 0,
                action: undo,
                progress: None,
                refused: refused_rows,
                sweep: false,
                rows: vec![],
                close: false,
            }
        }
    }
}

/// Which big move between server folders a bar is for (card 177).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BigKind {
    #[default]
    Move,
    Copy,
    /// The Undo of a big move.
    Back,
}

/// "5.2 GB", "412 MB" (decimal, as the server counts).
pub fn gb_words(bytes: u64) -> String {
    if bytes >= 999_500_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.0} MB", bytes as f64 / 1e6)
    } else {
        format!("{} KB", bytes.div_ceil(1000))
    }
}

/// The job bar for one big move/copy between server folders (mockup card177-b, frames 1, 2, 7, 8):
/// `phase` is what the transfer jobs API reports ("waiting", "counting", "copying", "finishing",
/// "done", "cancelled"); `bytes`/`done` its progress. TODO(card 177 slice 2): "Counting… N files so
/// far" needs a running count from the server (it reports the count only once counted).
pub fn big_move_words(kind: BigKind, phase: &str, name: &str, to: &str, bytes: u64, done: u64) -> JobBar {
    let bar = |state, title: String, detail: Option<String>, action: Option<&str>, progress, sweep| JobBar {
        state,
        title,
        detail,
        warn: false,
        action: action.map(str::to_string),
        progress,
        refused: vec![],
        sweep,
        rows: vec![],
        close: false,
    };
    match phase {
        "done" => match kind {
            BigKind::Move => bar(JobState::Finished, format!("{name} moved to {to}"), None, Some("Undo"), None, false),
            BigKind::Copy => bar(JobState::Finished, format!("{name} copied to {to}"), None, None, None, false),
            BigKind::Back => bar(JobState::Finished, format!("{name} is back in {to}"), None, None, None, false),
        },
        "cancelled" => bar(
            JobState::Cancelled,
            "Cancelled".into(),
            Some(format!("Nothing was {}.", if kind == BigKind::Copy { "copied" } else { "moved" })),
            None,
            None,
            false,
        ),
        _ => {
            let title = match kind {
                BigKind::Move => format!("Moving {name} to {to}"),
                BigKind::Copy => format!("Copying {name} to {to}"),
                BigKind::Back => format!("Putting {name} back"),
            };
            let verb = match kind {
                BigKind::Move => "Moving",
                BigKind::Copy => "Copying",
                BigKind::Back => "Putting back",
            };
            match phase {
                // At most 2 big moves run at once on the whole server (James, 6 Dec; mockup picture 4):
                // the rest wait and start by themselves, in turn.
                "waiting" => bar(
                    JobState::Running,
                    title,
                    Some("Waiting to move. 2 big moves run at a time, so it starts by itself when one ends.".into()),
                    Some("Cancel"),
                    None,
                    true,
                ),
                "counting" => {
                    let d = if kind == BigKind::Back { "Checking there is enough free space\u{2026}" } else { "Counting\u{2026}" };
                    bar(JobState::Running, title, Some(d.into()), Some("Cancel"), None, true)
                }
                _ => {
                    let (total, so_far) = (gb_words(bytes), gb_words(done.min(bytes)));
                    // "2.1 of 5.2 GB": the unit once when both have it.
                    let unit = total.rsplit(' ').next().unwrap_or("");
                    let so_far = so_far.strip_suffix(&format!(" {unit}")).unwrap_or(&so_far).to_string();
                    let d = format!("{verb}\u{2026} {so_far} of {total}. This can take a while.");
                    let p = if bytes == 0 { 0.0 } else { done as f32 / bytes as f32 };
                    // The last step (swapping the copy into place) can't be cancelled.
                    let action = (phase != "finishing").then_some("Cancel");
                    bar(JobState::Running, title, Some(d), action, Some(p), false)
                }
            }
        }
    }
}

/// One line of the combined card for a big move in `phase` (see [`big_move_words`] for the phases).
pub fn big_row_words(kind: BigKind, phase: &str, name: &str, to: &str, bytes: u64, done: u64, cancelling: bool) -> JobRow {
    let label = match kind {
        BigKind::Back => format!("Putting {name} back"),
        _ => format!("{name} to {to}"),
    };
    let status = match phase {
        _ if cancelling => "Cancelling\u{2026}".to_string(),
        "waiting" => "Waiting to move".to_string(),
        "counting" => "Counting\u{2026}".to_string(),
        "finishing" => "Finishing\u{2026}".to_string(),
        _ => {
            let (total, so_far) = (gb_words(bytes), gb_words(done.min(bytes)));
            let unit = total.rsplit(' ').next().unwrap_or("");
            format!("{} of {total}", so_far.strip_suffix(&format!(" {unit}")).unwrap_or(&so_far))
        }
    };
    let action = (!cancelling && phase != "finishing").then(|| "Cancel".to_string());
    JobRow { label, status, action }
}

/// The ONE card for several big moves at once (mockup picture 4): "Moving 3 items", why some wait,
/// then a line per move.
pub fn big_moves_bar(rows: Vec<JobRow>, copying: bool) -> JobBar {
    JobBar {
        state: JobState::Running,
        title: format!("{} {} items", if copying { "Copying" } else { "Moving" }, rows.len()),
        detail: Some("2 moves run at a time. The next one starts when one ends.".into()),
        warn: false,
        action: None,
        progress: None,
        refused: vec![],
        sweep: false,
        rows,
        close: false,
    }
}

/// What a failed big move says (mockup frames 5, 6, 9) and whether it offers "Try again".
/// `message` is the server's reason (it carries the free figure), `bytes` what the move needs.
pub fn big_move_failure(kind: BigKind, name: &str, to: &str, message: &str, bytes: u64) -> (String, bool) {
    let back = kind == BigKind::Back;
    let (lead, stays) = if back {
        ("Can't undo: ".to_string(), format!(" {name} stays in {to}."))
    } else {
        let (does, done) = if kind == BigKind::Copy { ("copy", "copied") } else { ("move", "moved") };
        (format!("Couldn't {does} {name}: "), format!(" Nothing was {done}."))
    };
    if message.starts_with("Not enough space") {
        // The server says "(5.2 GB needed, 1.1 GB free)": the free figure is part of the text.
        let free = message.rsplit(", ").next().and_then(|t| t.strip_suffix(" free).")).map(|f| format!(" and {f} is free")).unwrap_or_default();
        let t = if back {
            format!("there isn't enough free space to put {name} back. It needs {}{free}.{stays}", gb_words(bytes))
        } else {
            format!("there isn't enough free space. It needs {}{free}.{stays}", gb_words(bytes))
        };
        return (format!("{lead}{t}"), false);
    }
    if message.contains("keeps changing") {
        let t = if back {
            format!("files in it kept changing while it was put back.{stays}")
        } else {
            format!("files in it kept changing during the {}.{stays}", if kind == BigKind::Copy { "copy" } else { "move" })
        };
        return (format!("{lead}{t}"), !back);
    }
    (if message.is_empty() { format!("{lead}something went wrong.{stays}") } else { message.to_string() }, !back)
}

/// How wide the bar is for a page `content_width` wide.
pub fn job_bar_width(content_width: f32) -> f32 {
    (content_width - 2.0 * space::L).clamp(0.0, JOB_BAR_MAX_WIDTH)
}

/// The top of the job bar on the page now (drawn in this pass or the one before), if there is one:
/// the message bar sits above it, so that the job bar's own buttons stay in reach (card 539).
pub(super) fn job_bar_top(ctx: &egui::Context) -> Option<f32> {
    let now = ctx.cumulative_pass_nr();
    drawn_top(ctx).filter(|(pass, _)| pass + 1 >= now).map(|(_, top)| top)
}

/// The pass in which a job bar was drawn last, and the top of the highest one.
fn drawn_top(ctx: &egui::Context) -> Option<(u64, f32)> {
    ctx.data(|d| d.get_temp(egui::Id::unique("starbase_job_bar_top")))
}

/// Draws `bar` with its bottom-left corner at `bottom_left` (the page content's left edge, a gap
/// above the window's bottom), `width` wide, floating over the page.
pub fn job_bar(ctx: &egui::Context, bottom_left: Pos2, width: f32, bar: &JobBar) -> JobBarOut {
    job_bar_at(ctx, "starbase_job_bar", bottom_left, width, bar)
}

/// Another job's bar (`id`, its own) in the same corner: above the ones drawn in this pass already, so
/// that a job never takes the place of another one's news or buttons (card 586).
pub fn job_bar_above(ctx: &egui::Context, id: &str, bottom_left: Pos2, width: f32, bar: &JobBar) -> JobBarOut {
    let top = drawn_top(ctx).filter(|(pass, _)| *pass == ctx.cumulative_pass_nr()).map(|(_, top)| top - space::S);
    job_bar_at(ctx, id, pos2(bottom_left.x, top.map_or(bottom_left.y, |t| t.min(bottom_left.y))), width, bar)
}

fn job_bar_at(ctx: &egui::Context, id: &str, bottom_left: Pos2, width: f32, bar: &JobBar) -> JobBarOut {
    let mut out = JobBarOut::default();
    let area = egui::Area::new(egui::Id::unique(id)).order(egui::Order::Foreground).pivot(Align2::LEFT_BOTTOM).fixed_pos(bottom_left);
    let shown = area.show(ctx, |ui| {
        out = job_bar_in(ui, width, bar);
    });
    out.bar = Some(shown.response.rect);
    let pass = ctx.cumulative_pass_nr();
    // The highest one drawn in this pass: the message bar goes above them all.
    let before = drawn_top(ctx).filter(|(p, _)| *p == pass).map(|(_, top)| top);
    let top = shown.response.rect.top().min(before.unwrap_or(f32::INFINITY));
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("starbase_job_bar_top"), (pass, top)));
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
                        let close_w = if bar.close { ICON + space::S } else { 0.0 };
                        at_left(
                            ui,
                            vec2(text_w - act_w - close_w, ICON),
                            egui::Label::new(RichText::new(&bar.title).font(bold.clone()).color(fg)).truncate(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if bar.close {
                                // As the message bar's (`message_bar::bar_row`).
                                let x = egui::Button::new(RichText::new("\u{00D7}").size(text::BODY).color(fg)).frame(false);
                                let x = ui.add_sized(vec2(ICON, ICON), x).on_hover_text("Close");
                                out.close = Some(x.rect);
                                out.closed = x.clicked();
                            }
                            if let Some(a) = &bar.action {
                                let b = ui.add(egui::Button::new(RichText::new(a).font(bold).color(link)).frame(false));
                                out.action = Some(b.rect);
                                out.action_clicked = b.clicked();
                            }
                        });
                    });
                    if let Some(d) = &bar.detail {
                        let c = if bar.warn { amber } else { dim };
                        ui.add(super::copyable(RichText::new(d).size(13.0).color(c)).wrap());
                    }
                    if !bar.rows.is_empty() {
                        ui.add_space(space::S);
                        let (line, _) = ui.allocate_exact_size(vec2(text_w, 1.0), Sense::hover());
                        ui.painter().rect_filled(line, CornerRadius::ZERO, rgb(house::TIP_HOVER));
                        ui.add_space(space::XS);
                        for (n, row) in bar.rows.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let font = egui::FontId::proportional(13.0);
                                let wide = |ui: &Ui, t: &str| ui.fonts_mut(|f| f.layout_no_wrap(t.to_string(), font.clone(), dim).size().x);
                                let act_w = row.action.as_ref().map_or(0.0, |a| wide(ui, a) + space::L);
                                let status_w = wide(ui, &row.status) + space::S;
                                let label_w = (text_w - act_w - status_w - space::S).max(40.0);
                                at_left(ui, vec2(label_w, 28.0), super::copyable(RichText::new(&row.label).size(13.0).color(fg)).truncate());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if let Some(a) = &row.action {
                                        let b = ui.add(egui::Button::new(RichText::new(a).size(13.0).strong().color(link)).frame(false));
                                        out.row_actions.push((n, b.rect));
                                        if b.clicked() {
                                            out.row_clicked = Some(n);
                                        }
                                    }
                                    ui.add(super::copyable(RichText::new(&row.status).size(13.0).color(dim)));
                                });
                            });
                        }
                    }
                    if bar.sweep {
                        ui.add_space(space::S);
                        let (rect, _) = ui.allocate_exact_size(vec2(text_w, 3.0), Sense::hover());
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, CornerRadius::same(2), rgb(house::TIP_HOVER));
                        let (w, t) = (text_w * 0.22, ui.input(|i| i.time) as f32 * 0.6);
                        // Back and forth along the line.
                        let at = (t % 2.0 - 1.0).abs();
                        let mut part = rect;
                        part.min.x = rect.min.x + (text_w - w) * at;
                        part.set_width(w);
                        painter.rect_filled(part, CornerRadius::same(2), link);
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
                                at_left(ui, vec2(text_w * 0.6, 20.0), super::copyable(RichText::new(name).size(13.0).color(fg)).truncate());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.add(super::copyable(RichText::new(why).size(13.0).color(dim)));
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

/// `label` at the left of a space of `size` (`add_sized` would put it in the middle).
fn at_left(ui: &mut Ui, size: egui::Vec2, label: egui::Label) {
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        ui.add(label);
    });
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
        let one = job_words(&JobKind::Restore, JobState::Finished, 1, 1, 1, &[], "pictures", "Photos", false);
        assert_eq!(one.title, "1 picture is back");
        let one = job_words(&JobKind::Move("Ann\u{2019}s Bin".into()), JobState::Cancelled, 2, 1, 1, &[], "pictures", "Photos", false);
        assert_eq!(one.detail.as_deref(), Some("1 picture is in Ann\u{2019}s Bin. 1 stayed where it was."));
    }

    /// Card 586: what was in the Bin before is an answer of its own, not a failure.
    #[test]
    fn what_was_in_the_bin_already_is_said_as_such() {
        let words = |why: &[&str]| {
            let refused: Vec<_> = why.iter().map(|w| ("a.jpg".to_string(), w.to_string())).collect();
            let b = job_words(&JobKind::Bin, JobState::Finished, 9, 9, 9 - why.len(), &refused, "pictures", "Photos", false);
            (b.detail.unwrap_or_default(), b.warn)
        };
        let (was, look) = ("It was already in the Bin.", "You can only view that.");
        assert_eq!(words(&[was]), ("1 was already in the Bin".into(), false));
        assert_eq!(words(&[was, was]), ("2 were already in the Bin".into(), false));
        assert_eq!(words(&[was, look]), ("1 was already in the Bin. 1 couldn't be moved: you can only view it".into(), true));
    }

    #[test]
    fn big_move_words_match_the_mockup_frames() {
        let c = big_move_words(BigKind::Move, "counting", "Big", "Games", 0, 0);
        assert_eq!((c.title.as_str(), c.detail.as_deref(), c.sweep), ("Moving Big to Games", Some("Counting\u{2026}"), true));
        let m = big_move_words(BigKind::Move, "copying", "Big", "Games", 5_200_000_000, 2_100_000_000);
        assert_eq!(m.detail.as_deref(), Some("Moving\u{2026} 2.1 of 5.2 GB. This can take a while."));
        assert_eq!((m.action.as_deref(), m.sweep), (Some("Cancel"), false));
        let d = big_move_words(BigKind::Move, "done", "Big", "Games", 0, 0);
        assert_eq!((d.title.as_str(), d.action.as_deref()), ("Big moved to Games", Some("Undo")));
        let b = big_move_words(BigKind::Back, "counting", "Big", "Mockup177", 0, 0);
        assert_eq!((b.title.as_str(), b.detail.as_deref()), ("Putting Big back", Some("Checking there is enough free space\u{2026}")));
        let (t, retry) = big_move_failure(BigKind::Move, "Big", "Games", "Big keeps changing, so it wasn't moved.", 0);
        assert_eq!((t.as_str(), retry), ("Couldn't move Big: files in it kept changing during the move. Nothing was moved.", true));
        let (t, retry) = big_move_failure(BigKind::Back, "Big", "Games", "Not enough space in x for y (5.2 GB needed, 1.1 GB free).", 5_200_000_000);
        assert_eq!(
            (t.as_str(), retry),
            ("Can't undo: there isn't enough free space to put Big back. It needs 5.2 GB and 1.1 GB is free. Big stays in Games.", false)
        );
    }

    #[test]
    fn thousands_and_width() {
        assert_eq!([thousands(0), thousands(999), thousands(1000), thousands(1234567)], ["0", "999", "1,000", "1,234,567"]);
        assert_eq!(job_bar_width(1200.0), JOB_BAR_MAX_WIDTH);
        assert_eq!(job_bar_width(300.0), 300.0 - 2.0 * space::L);
    }

    /// Card 177 B3 (mockup picture 4): a big move waiting for one of the server's two places says
    /// "Waiting to move" and why, and can still be cancelled. Found by label, clicked like a person.
    #[test]
    fn a_waiting_big_move_says_waiting_to_move_and_can_be_cancelled() {
        use egui_kittest::kittest::Queryable;
        let bar = big_move_words(BigKind::Move, "waiting", "Trip notes", "Games", 0, 0);
        let mut h = egui_kittest::Harness::builder().with_size(vec2(520.0, 240.0)).build_ui_state(
            move |ui, clicked: &mut bool| {
                if job_bar_in(ui, 480.0, &bar).action_clicked {
                    *clicked = true;
                }
            },
            false,
        );
        h.ctx.set_fonts(egui::FontDefinitions::default());
        h.run();
        const WAITING_TO_MOVE: &str = "Waiting to move. 2 big moves run at a time, so it starts by itself when one ends.";
        h.get_by_label("Moving Trip notes to Games");
        h.get_by_label(WAITING_TO_MOVE);
        assert!(!*h.state(), "nothing clicked yet");
        h.get_by_label("Cancel").click();
        h.run();
        assert!(*h.state(), "Cancel works while it waits");
        // Counting, copying and done never say it.
        for phase in ["counting", "copying", "done"] {
            let b = big_move_words(BigKind::Move, phase, "Trip notes", "Games", 10, 5);
            assert_ne!(b.detail.as_deref(), Some(WAITING_TO_MOVE), "{phase}");
        }
    }

    /// The title, the line under it, the rows and the refused names begin at the same place.
    #[test]
    fn every_line_begins_at_the_left() {
        use egui_kittest::kittest::Queryable;
        let mut bar = big_move_words(BigKind::Move, "copying", "Trip", "Games", 10, 5);
        bar.detail = Some("A line under it.".into());
        bar.rows = vec![JobRow { label: "Row".into(), status: "1 of 2".into(), action: None }];
        bar.refused = vec![("name.png".into(), "why".into())];
        let title = bar.title.clone();
        let mut h = egui_kittest::Harness::builder().with_size(vec2(520.0, 300.0)).build_ui(move |ui| {
            job_bar_in(ui, 480.0, &bar);
        });
        h.ctx.set_fonts(egui::FontDefinitions::default());
        h.run_steps(3);
        let left = |t: &str| h.get_by_label(t).rect().left();
        let line = left("A line under it.");
        for t in [title.as_str(), "Row", "name.png"] {
            assert!((left(t) - line).abs() < 1.0, "{t} begins at {}, the line under the title at {line}", left(t));
        }
    }
}
