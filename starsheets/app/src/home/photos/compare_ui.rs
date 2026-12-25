//! Card 319 S11b: the Look-alikes "Compare details" pop-up (design v3 a/b/c, James 14 Dec).
//! Three sections over the S11a model (`compare_model.rs`, which holds every rule): why each copy
//! is kept or binned (a table of the checks, best-copy column pinned, the rest scrolls sideways),
//! where every file is, and what Keep will write onto the kept copy. READ-ONLY: nothing here
//! ticks, saves or sends anything; the only button is Close.

use egui::{Align, Color32, Label, Layout, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2};

use super::compare_model::{Cell, Column, DetailRow, FileRow, FolderRow, Mark, Model, Rec, Source, place_text};
use super::dups::human;
use super::keepdetails::when;
use super::lookalike_v3::{VersionRun, hard_note, ids};
use super::lookalikes::{LGroup, files_word, lost_words};
use crate::house;
use crate::theme;

/// The pop-up's own state (reset whenever another group is opened).
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::home) struct View {
    pub group: Option<usize>,
    /// "Show all 10 checks".
    pub show_all: bool,
    /// A picked "why binned" chip (the check), None = all.
    pub chip: Option<u8>,
    /// "Show the other N folders".
    pub all_folders: bool,
    /// Folders opened in the folder table.
    pub open: std::collections::BTreeSet<String>,
    /// Set by "N more →": scroll the copies this far sideways next frame.
    pub scroll_to: Option<f32>,
}

/// What a click in the pop-up asks for (only view changes, never data).
#[derive(Default)]
pub(in crate::home) struct Out {
    pub close: bool,
}

/// The widest the pop-up gets; it keeps 32 px of the page on each side.
pub(in crate::home) const MAX_W: f32 = 1060.0;
/// Copy columns side by side before the rest scrolls (the best copy's stays pinned).
pub(in crate::home) const FIT: usize = 4;
const CHECK_W: f32 = 188.0;
const BAND_H: f32 = 30.0;
/// The space between two blocks of the table: the Check block and each version (card 368 S12).
pub(in crate::home) const GAP: f32 = 12.0;
/// A heading is at least this tall; it grows to fit its lines (card 368 S2).
const HEAD_H: f32 = 68.0;
const ROW_H: f32 = 64.0;
/// A copy column is never squeezed under this: a narrower dialog shows fewer copies side by
/// side and the rest scroll (card 368 S2, the 960 px mockup).
const MIN_COL_W: f32 = 200.0;
/// A column heading's small picture (design v3: 54×36) and the room its stack needs around it.
const TH_W: f32 = 54.0;
const TH_H: f32 = 36.0;
const STACK_PAD: f32 = 6.0;
/// From a heading's picture to its words: clear of a stack's turned back cards (card 368 S2).
const HEAD_GAP: f32 = starbase_design::ui::photo_stack::PAD;
/// A heading's picture sits this far under the heading's top (room for a stack's back cards).
const TH_TOP: f32 = 12.0;
/// From a column's left edge to its heading words, and the words' margin on the right.
const HEAD_TEXT_X: f32 = 10.0 + STACK_PAD + TH_W + HEAD_GAP;
const HEAD_TEXT_PAD: f32 = 10.0;

/// Each copy's loaded thumbnail (texture, pixel size), by its index in the group.
pub(in crate::home) type Thumbs = Vec<Option<(egui::TextureId, egui::Vec2)>>;
/// A per-file list up to this many files; above it the list is by folder (design B).
pub(in crate::home) const FILE_LIST_MAX: usize = 40;

fn amber() -> Color32 {
    starbase_design::ui::warning_colour(true)
}

/// A check's name and its rule, as the row heading shows them.
pub(in crate::home) fn check_words(n: u8) -> (&'static str, &'static str) {
    match n {
        1 => ("Yours", "your own file wins"),
        2 => ("Picture size", "more pixels wins"),
        3 => ("Save quality", "saved again only; higher by 2 or more wins"),
        4 => ("Camera original", "the camera's own file wins"),
        5 => ("People tags or rating", "same picture only; having them wins"),
        6 => ("Place", "having one wins"),
        7 => ("Title and notes", "having them wins"),
        8 => ("Folder", "sorted beats Unsorted, Downloads, exports"),
        9 => ("File size", "saved again only; bigger by 2% or more wins"),
        // Card 368 S13b (owner, 20 Dec): the date TAKEN decides; the save time decides nothing.
        _ => ("Earliest date taken", "earlier day taken wins; a dated copy beats an undated one"),
    }
}

/// Card 368 S13b (owner, 20 Dec): said wherever nothing tells two copies apart (Starbase picked
/// one in a fixed, repeatable way).
pub(in crate::home) const NO_DIFFERENCE: &str = "No difference between these copies";

/// The server's lost key for a check (the card's own reason words, `lost_words`).
fn lost_key(n: u8) -> &'static str {
    match n {
        1 => "lost.not_yours",
        2 => "lost.smaller_picture",
        3 => "lost.lower_quality",
        4 => "lost.not_camera_original",
        5 => "lost.no_people_tags",
        6 => "lost.no_place",
        7 => "lost.no_camera_notes",
        8 => "lost.unsorted_folder",
        9 => "lost.smaller_file",
        10 => "lost.later_taken",
        _ => "",
    }
}

/// "4 Jan 2014" from seconds since 1970 (UTC).
pub(in crate::home) fn day_words(secs: i64) -> String {
    use starbase_design::days::{MONTHS, UNIX_EPOCH_DAY, ymd};
    let (y, m, d) = ymd(secs.div_euclid(86_400) + UNIX_EPOCH_DAY);
    let mon: String = MONTHS[(m.clamp(1, 12) - 1) as usize].chars().take(3).collect();
    format!("{d} {mon} {y}")
}

/// "4 Jan 2014" from the server's ISO time.
fn iso_day(t: &str) -> String {
    let w = when(t);
    // "Sat 4 Jan 2014, 14:03" -> "4 Jan 2014"
    let w = w.split(", ").next().unwrap_or(&w).to_string();
    w.split_once(' ').filter(|(wd, _)| wd.len() == 3).map_or(w.clone(), |(_, r)| r.to_string())
}

/// One cell's words: the value, and a dim line under it.
pub(in crate::home) fn cell_words(check: u8, c: &Cell, files: u64) -> (String, String) {
    let v = &c.value;
    let main = match c.rec {
        Rec::NotRecorded if check == 10 => return ("No date taken".into(), String::new()),
        Rec::NotRecorded => return ("Not recorded in this file".into(), String::new()),
        // Card 368 S13b: an unreadable date is a tie for good, never "still reading".
        Rec::Reading if check == 10 => return ("Date not readable".into(), String::new()),
        Rec::Reading => return ("Still reading".into(), String::new()),
        Rec::Unknown => return (String::new(), String::new()),
        Rec::Recorded => match check {
            1 => match (v.as_bool(), v["owner"].as_str()) {
                (Some(true), _) => "Yours".into(),
                (_, Some(o)) => format!("{o}'s file"),
                _ => "Not yours".into(),
            },
            2 => match (v[0].as_u64(), v[1].as_u64()) {
                (Some(w), Some(h)) => format!("{w} \u{d7} {h}"),
                _ => String::new(),
            },
            3 => v.as_u64().map(|q| format!("about {q}")).unwrap_or_default(),
            4 => {
                if v["yes"].as_bool() == Some(true) {
                    "Camera original".into()
                } else {
                    "Not the camera original".into()
                }
            }
            5 => {
                // Names as the rest of Photos shows them (James 14 Dec), else how many.
                let names: Vec<&str> = v["names"].as_array().map(|a| a.iter().filter_map(|n| n.as_str()).collect()).unwrap_or_default();
                let n = if names.is_empty() { v["count"].as_u64().unwrap_or(0) as usize } else { names.len() };
                match n {
                    0 => "No people tags".into(),
                    1 => "1 person".into(),
                    n => format!("{n} people"),
                }
            }
            6 => place_text(v).unwrap_or_default(),
            7 => v.as_str().map(str::to_string).unwrap_or_else(|| "Has a title or notes".into()),
            8 => match v["kind"].as_str().unwrap_or("") {
                "sorted" => "Sorted".into(),
                "unsorted" => "Unsorted".into(),
                "downloads" => "Downloads".into(),
                "export" | "exports" => "Export folder".into(),
                "shared" => "Shared".into(),
                k => k.to_string(),
            },
            9 => {
                let each = if files > 1 { " each" } else { "" };
                format!("{}{each}", human(v["bytes"].as_u64().unwrap_or(0)))
            }
            // Card 368 S1: two copies taken on the same day show the time, so the tick is plain.
            // S13b: the value is the date taken as the file writes it (local time, no shift).
            _ => v
                .as_str()
                .map(|t| match t.get(11..19).filter(|_| c.time) {
                    Some(clock) => format!("{}, {clock}", iso_day(t)),
                    None => iso_day(t),
                })
                .unwrap_or_default(),
        },
    };
    let sub = match check {
        5 => {
            let names: Vec<&str> = v["names"].as_array().map(|a| a.iter().filter_map(|n| n.as_str()).collect()).unwrap_or_default();
            let rating = match v["rating"].as_u64() {
                Some(r) if r > 0 => format!("rated {r}"),
                _ => "no rating".into(),
            };
            if names.is_empty() { rating } else { format!("{} \u{b7} {rating}", names.join(", ")) }
        }
        4 => v["software"].as_str().map(|s| format!("written by {s}")).unwrap_or_default(),
        8 => match v["folders"].as_u64() {
            Some(1) => "1 folder".into(),
            Some(n) => format!("{n} folders"),
            None => String::new(),
        },
        // Bigger or smaller by the real bytes (card 368 S1); a direction the app does not know
        // is not said. "Does not count" is the SERVER's word (its outcome "same"), never the
        // app's own sum on the rounded gap: a copy 1.96% smaller shows as 1.9% and counted.
        9 => match (v["gap_pct_x10"].as_u64(), c.bigger) {
            (Some(g), Some(big)) if g > 0 => {
                let line = format!("{}.{}% {}", g / 10, g % 10, if big { "bigger" } else { "smaller" });
                if c.same { format!("{line}\nunder 2%: does not count") } else { line }
            }
            _ => String::new(),
        },
        _ => String::new(),
    };
    let sub = if !c.counts && sub.is_empty() { "does not count: same picture".into() } else { sub };
    (main, sub)
}

/// A column's heading: what it is, "N files · Keep|Bin · lost at check N", and why a kept file stays.
pub(in crate::home) fn head_words(g: &LGroup, c: &Column, top: i64) -> (String, String, Option<String>) {
    let p = &g.pics[c.index];
    let hard = p.v3.as_ref().is_some_and(|v| v.hard.is_some());
    let title = if c.best {
        if c.version == top { "Best copy".to_string() } else { format!("Best of version {}", c.version + 1) }
    } else if hard {
        match p.files.first().and_then(|f| f.owner.clone()) {
            Some(o) => format!("{o}'s copy"),
            None if p.files.first().and_then(|f| f.stay.as_deref()) == Some("shared") => "Viewing share".into(),
            None => "Not your copy".into(),
        }
    } else if c.lost_at == Some(2) {
        "Smaller copy".into()
    } else if c.moment {
        "A moment apart".into()
    } else if p.v3.as_ref().is_some_and(|v| v.server_best && !v.best_now) {
        // Card 368 S1: only a copy that WAS its version's best ("Make this the best copy" chose another).
        "Was the best copy".into()
    } else if let Some(n) = c.lost_at {
        // The tile's own reason words, so the tile and Compare name a copy the same way.
        lost_words(lost_key(n)).into()
    } else if p.why == "lost.no_difference" {
        // Card 368 S13b (owner, 20 Dec): lost only on the neutral pick.
        NO_DIFFERENCE.into()
    } else {
        "Saved again".into()
    };
    let files = if c.binned { ids(p).len() as u64 } else { p.files_total.max(1) };
    let mut line = format!("{} \u{b7} {}", files_word(files), if c.binned { "Bin" } else { "Keep" });
    // The row's number (its place in the server's order), so it matches the numbered rows.
    if let Some(n) = c.lost_pos {
        line.push_str(&format!(" \u{b7} lost at check {n}"));
    }
    (title, line, hard.then(|| hard_note(p)).flatten())
}

/// The first row, not a check: how the column's picture compares with its version's best.
fn picture_words(g: &LGroup, c: &Column, label: &str) -> (String, String) {
    let p = &g.pics[c.index];
    if c.moment {
        return ("A different photo".into(), "taken a moment apart".into());
    }
    if c.best {
        let top = g.pics.iter().filter_map(|p| p.v3.as_ref()).map(|v| v.version).min().unwrap_or(0);
        if c.version == top {
            return ("This is the best copy".into(), String::new());
        }
        let kind = label.split(" \u{b7} ").nth(1).unwrap_or("Changed copy").trim_end_matches(" (continued)");
        return (kind.to_string(), "its own version".into());
    }
    match (c.lost_at, p.kind.as_str()) {
        (Some(2), _) => ("Smaller copy".into(), "edited".into()),
        (_, "saved_again") => ("Same picture".into(), "only the details saved in the file differ".into()),
        _ => ("Same picture".into(), "as this version's best".into()),
    }
}

/// Card 368 S1: what Keep does with one file, with the ticks as they are: "stays", "to the Bin",
/// "stays (Ben's)" for another person's file, "stays (can't be binned)" for any other file the
/// tick leaves. Today a kept copy keeps every one of its files.
pub(in crate::home) fn fate_words(g: &LGroup, f: &FileRow) -> String {
    if !f.keep {
        return "to the Bin".into();
    }
    if f.why.is_none() {
        return "stays".into();
    }
    match g.pics.get(f.column).and_then(|p| p.files.iter().find(|x| x.id == f.id)).and_then(|x| x.owner.as_deref()) {
        Some(o) => format!("stays ({o}'s)"),
        None => "stays (can't be binned)".into(),
    }
}

/// The two boxes over the table: Keep N files / Bin N files, and the line under each.
pub(in crate::home) fn box_words(m: &Model) -> (String, String, String, String) {
    let b = &m.boxes;
    let vs = |v: &[i64]| -> String {
        let n: Vec<String> = v.iter().map(|x| (x + 1).to_string()).collect();
        match n.len() {
            0 => String::new(),
            1 => format!("Version {}", n[0]),
            _ => format!("Version {} and Version {}", n[..n.len() - 1].join(", Version "), n[n.len() - 1]),
        }
    };
    let bests = m.columns.iter().filter(|c| !c.binned && c.best).count();
    let mut keep = match bests {
        0 => vs(&b.keep_versions),
        1 if b.keep_versions.len() == 1 => format!("{}, the best copy", vs(&b.keep_versions)),
        _ => format!("{}, each its best copy", vs(&b.keep_versions)),
    };
    let hard = m.files.as_ref().map_or(0, |f| f.iter().filter(|r| r.keep && r.why.is_some()).count());
    match hard {
        0 => {}
        1 => keep.push_str(" \u{b7} 1 file is not yours, so it is kept"),
        n => keep.push_str(&format!(" \u{b7} {n} files are not yours, so they are kept")),
    }
    let bin = match b.bin_files {
        0 => "nothing is binned".to_string(),
        1 => format!("frees {} \u{b7} it goes to the Bin; you can restore it", human(b.frees)),
        _ => format!("frees {} \u{b7} they go to the Bin; you can restore them", human(b.frees)),
    };
    (format!("Keep {}", files_word(b.keep_files)), keep, format!("Bin {}", files_word(b.bin_files)), bin)
}

/// "The same in every version: yours, date taken. Not recorded in any file: place."
pub(in crate::home) fn same_words(m: &Model) -> Option<String> {
    let mut s = String::new();
    if !m.same.same.is_empty() {
        s.push_str(&format!("The same in every version: {}.", m.same.same.join(", ")));
    }
    if !m.same.not_recorded.is_empty() {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(&format!("Not recorded in any file: {}.", m.same.not_recorded.join(", ")));
    }
    (!s.is_empty()).then_some(s)
}

fn show_value(row: &DetailRow, v: &str) -> String {
    if row.field == super::compare_model::Field::Date { when(v) } else { v.to_string() }
}

/// Section 3, one field: the kept copy's value, where it comes from (green) and a dim line.
pub(in crate::home) fn detail_words(g: &LGroup, row: &DetailRow) -> Option<(String, Option<String>, String)> {
    if row.values.iter().all(|v| v.1.is_none()) && row.kept.iter().all(|k| k.value.is_none()) {
        return None;
    }
    let k = row.kept.first()?;
    let what = row.field.name().to_lowercase();
    let others: Vec<String> = row
        .values
        .iter()
        .filter(|(i, v)| *i != k.column && v.is_some() && *v != k.value)
        .filter_map(|(i, v)| v.as_ref().map(|v| (*i, show_value(row, v))))
        .map(|(i, v)| format!("{} says {v}", g.pics[i].pic.name))
        .collect();
    Some(match &k.source {
        Source::Own => {
            let main = show_value(row, k.value.as_deref().unwrap_or(""));
            let sub = if others.is_empty() {
                "the same on every copy that has one".to_string()
            } else {
                format!("the kept copy's own {what} stays. {}; it is not moved.", others.join("; "))
            };
            (main, None, sub)
        }
        Source::From(i, name) => {
            let folder = g.pics[*i].folder.clone();
            let from = if folder.is_empty() { format!("from {name}") } else { format!("from {name} ({folder})") };
            (show_value(row, k.value.as_deref().unwrap_or("")), Some(from), format!("the kept copy had no {what}"))
        }
        Source::NoneRecorded => ("Not recorded in any copy".into(), None, String::new()),
        // #1028 round 2: another copy records it, but Keep does not move it.
        Source::NothingMoves => (
            "Not recorded in the kept copy".into(),
            None,
            if others.is_empty() { "it is not moved".to_string() } else { format!("{}; it is not moved.", others.join("; ")) },
        ),
        Source::Unsure => ("Worked out when you press Keep".into(), None, "you changed a tick, so what moves is decided then".into()),
    })
}

pub(in crate::home) fn label(ui: &mut Ui, s: &str, size: f32, colour: Color32) -> egui::Response {
    ui.add(Label::new(RichText::new(s).size(size).color(colour)).wrap())
}

/// [`label`] for a copy's own name, folder or detail: it can be copied (card 578).
fn value(ui: &mut Ui, s: &str, size: f32, colour: Color32) -> egui::Response {
    ui.add(starbase_design::ui::copyable(RichText::new(s).size(size).color(colour)).wrap())
}

fn child(ui: &mut Ui, r: Rect, layout: Layout) -> Ui {
    let mut c = ui.new_child(UiBuilder::new().max_rect(r).layout(layout));
    c.set_clip_rect(r.intersect(ui.clip_rect()));
    c.spacing_mut().item_spacing = vec2(4.0, 1.0);
    c
}

/// The band over a column: a version's label, short when it only continues the version to its
/// left ("Version 1 (continued)", without the kind), so it stays on one line.
pub(in crate::home) fn band_words(band: &str) -> String {
    match band.strip_suffix(" (continued)") {
        Some(l) => format!("{} (continued)", l.split(" \u{b7} ").next().unwrap_or(l)),
        None => band.to_string(),
    }
}

/// A heading's lines, top to bottom: the title, "N files · Keep|Bin", "lost at check N"
/// (amber, on its own line) and why a kept file stays.
fn head_lines(g: &LGroup, c: &Column, low: i64) -> [Option<String>; 4] {
    let (t, l, why) = head_words(g, c, low);
    match l.split_once(" \u{b7} lost at") {
        Some((a, b)) => [Some(t), Some(a.to_string()), Some(format!("lost at{b}")), why],
        None => [Some(t), Some(l), None, why],
    }
}

/// How tall the headings must be for every column's lines to fit beside its picture.
fn head_height(ui: &Ui, g: &LGroup, m: &Model, col_w: f32, low: i64) -> f32 {
    let wrap = (col_w - HEAD_TEXT_X - HEAD_TEXT_PAD).max(1.0);
    let font = egui::FontId::proportional(house::NOTE);
    let tallest = m.columns.iter().map(|c| {
        let lines = head_lines(g, c, low);
        let text: f32 = lines.iter().flatten().map(|s| ui.painter().layout(s.clone(), font.clone(), Color32::WHITE, wrap).size().y + 1.0).sum();
        text + 12.0
    });
    tallest.fold(HEAD_H, f32::max).ceil()
}

/// Draw one copy column of the table at `x` (band, heading `head_h` tall, picture row, check rows).
#[allow(clippy::too_many_arguments)]
fn draw_column(
    ui: &mut Ui,
    g: &LGroup,
    m: &Model,
    ci: usize,
    band: &str,
    x: f32,
    top: f32,
    (w, head_h): (f32, f32),
    low: i64,
    thumb: Option<(egui::TextureId, egui::Vec2)>,
) {
    let look = theme::look();
    let c = &m.columns[ci];
    let line = look.dim.gamma_multiply(0.35);
    let kept_fill = theme::rgb(starbase_design::deep_space::DARK.sel);
    let col = Rect::from_min_size(pos2(x, top), vec2(w, BAND_H + head_h + ROW_H * (m.rows.len() + 1) as f32));
    ui.painter().vline(x, (col.top() + BAND_H)..=col.bottom(), egui::Stroke::new(1.0, line));
    // The band over the column is the version block's (`draw_block`); `band` is the version's label.
    let head = Rect::from_min_size(pos2(x, top + BAND_H), vec2(w, head_h));
    if !c.binned {
        ui.painter().rect_filled(head, 0.0, kept_fill);
    }
    // The copy's small picture, drawn as a stack when it stands for several identical files
    // (the card's stack, design v3: one picture on top of another, slightly turned).
    let th = Rect::from_min_size(pos2(x + 10.0 + STACK_PAD, head.top() + TH_TOP), vec2(TH_W, TH_H));
    let files_here = g.pics[c.index].files_total.max(1);
    let pp = ui.painter().with_clip_rect(head.intersect(ui.clip_rect()));
    starbase_design::ui::photo_stack::paint_back(&pp, th, files_here);
    pp.rect_filled(th, 5, theme::menu_hover());
    if let Some((id, size)) = thumb {
        pp.image(id, th, super::cover_uv(size.x * TH_H / TH_W, size.y), Color32::WHITE);
    }
    house::target(ui.ctx(), &format!("look:cmp:thumb:{ci}"), th);
    let text = Rect::from_min_max(pos2(x + HEAD_TEXT_X, head.top() + 6.0), pos2(head.right() - HEAD_TEXT_PAD, head.bottom() - 6.0));
    let mut h = child(ui, text, Layout::top_down(Align::Min));
    for (s, colour) in head_lines(g, c, low).iter().zip([look.text, look.dim, amber(), look.dim]) {
        if let Some(s) = s {
            value(&mut h, s, house::NOTE, colour);
        }
    }
    house::target(ui.ctx(), &format!("look:cmp:col:{ci}"), head);
    let mut y = top + BAND_H + head_h;
    let pic = Rect::from_min_size(pos2(x, y), vec2(w, ROW_H));
    ui.painter().hline(pic.x_range(), y, egui::Stroke::new(1.0, line));
    let (a, b) = picture_words(g, c, band);
    let mut p = child(ui, pic.shrink2(vec2(10.0, 8.0)), Layout::top_down(Align::Min));
    value(&mut p, &a, house::NOTE, if c.best { look.text } else { look.dim });
    if !b.is_empty() {
        value(&mut p, &b, house::NOTE, look.dim);
    }
    y += ROW_H;
    let files = g.pics[c.index].files_total.max(1);
    for row in &m.rows {
        let r = Rect::from_min_size(pos2(x, y), vec2(w, ROW_H));
        ui.painter().hline(r.x_range(), y, egui::Stroke::new(1.0, line));
        let cell = &row.cells[ci];
        match cell.mark {
            Mark::LostHere => {
                ui.painter().rect_filled(r.shrink(1.0), 0.0, theme::rgb(starbase_design::history::DARK.warn));
                ui.painter().rect_stroke(r.shrink(1.0), 0.0, egui::Stroke::new(2.0, amber()), egui::StrokeKind::Inside);
            }
            _ if !c.binned => {
                ui.painter().rect_filled(r, 0.0, kept_fill);
            }
            _ => {}
        }
        if cell.mark == Mark::Best && cell.rec == Rec::Recorded {
            let mut t = child(ui, r.shrink2(vec2(8.0, 5.0)), Layout::right_to_left(Align::Min));
            // A tick icon (the app's fonts have no check mark glyph) and the word "wins" (card
            // 368 S1: "best" is never written in a cell; it means the best COPY).
            let w = label(&mut t, "wins", house::NOTE, house::GREEN);
            if let Some(img) = crate::icons::icon_in("check", house::GREEN) {
                t.add(img.fit_to_exact_size(vec2(14.0, 14.0)));
            }
            house::target(ui.ctx(), &format!("look:cmp:wins:{}:{ci}", row.check), w.rect);
        }
        if cell.mark == Mark::Same {
            // Card 368 S12 A2: where "wins" would be, on the same baseline and right edge, dim, no tick.
            let mut t = child(ui, r.shrink2(vec2(8.0, 5.0)), Layout::right_to_left(Align::Min));
            let s = label(&mut t, "same", house::NOTE, look.dim);
            house::target(ui.ctx(), &format!("look:cmp:same:{}:{ci}", row.check), s.rect);
        }
        let (main, sub) = cell_words(row.check, cell, files);
        let mut v = child(ui, Rect::from_min_max(r.min + vec2(10.0, 8.0), r.max - vec2(58.0, 4.0)), Layout::top_down(Align::Min));
        let dim = matches!(cell.mark, Mark::NotRecorded | Mark::Reading) || cell.rec != Rec::Recorded;
        let main_l = if dim {
            v.add(starbase_design::ui::copyable(RichText::new(&main).size(house::NOTE).italics().color(look.dim)).wrap())
        } else {
            value(&mut v, &main, house::NOTE, look.text)
        };
        house::target(ui.ctx(), &format!("look:cmp:cell:{}:{ci}", row.check), main_l.rect);
        if cell.mark == Mark::LostHere {
            label(&mut v, "lost here", house::NOTE, amber());
        } else if !sub.is_empty() {
            value(&mut v, &sub, house::NOTE, look.dim);
        }
        y += ROW_H;
    }
}

impl super::PhotoMode {
    /// The Look-alikes Compare details pop-up for group `gi` (design v3). Read-only.
    pub(super) fn compare_v3_ui(&mut self, ctx: &egui::Context, store: &crate::store::Backend, gi: usize) {
        let groups = std::rc::Rc::clone(&self.dups.look.groups);
        let Some(g) = groups.get(gi) else {
            self.dups.look.compare = None;
            return;
        };
        // The column headings' small pictures: the card's own thumbnails (same size, so usually
        // already loaded). Asking for one is a picture GET, never a write.
        let mut thumbs: Thumbs = vec![None; g.pics.len()];
        if let Some(m) = Model::build(g, true) {
            let frame = self.frame;
            for c in &m.columns {
                let p = &g.pics[c.index].pic;
                self.want_id(ctx, store, &p.id, p.v.as_deref(), super::SMALL);
                if let Some(t) = self.tex.get(&(p.id.clone(), super::SMALL), frame) {
                    let [w, h] = t.size();
                    thumbs[c.index] = Some((t.id(), vec2(w as f32, h as f32)));
                }
            }
        }
        let mut view = std::mem::take(&mut self.dups.look.compare_view);
        if view.group != Some(gi) {
            view = View { group: Some(gi), ..View::default() };
        }
        let out = compare_dialog(ctx, g, gi, &mut view, &thumbs);
        if out.close {
            self.dups.look.compare = None;
            view = View::default();
        }
        self.dups.look.compare_view = view;
    }
}

/// The subtitle: "Look-alike copies · 2 versions · 6 files in 6 folders".
pub(in crate::home) fn subtitle(g: &LGroup, m: &Model) -> String {
    let mut vs: Vec<i64> = m.columns.iter().map(|c| c.version).collect();
    vs.sort_unstable();
    vs.dedup();
    let files: u64 = m.boxes.keep_files + m.boxes.bin_files;
    let folders = m.folders.len();
    let v = if vs.len() == 1 { "1 version".to_string() } else { format!("{} versions", vs.len()) };
    let what = if m.columns.iter().any(|c| c.moment) { "Photos taken a moment apart" } else { "Look-alike copies" };
    let _ = g;
    format!("{what} \u{b7} {v} \u{b7} {} in {folders} {}", files_word(files), if folders == 1 { "folder" } else { "folders" })
}

/// The dialog itself (split from the state so a test can draw it).
pub(in crate::home) fn compare_dialog(ctx: &egui::Context, g: &LGroup, gi: usize, view: &mut View, thumbs: &Thumbs) -> Out {
    let look = theme::look();
    let model = Model::build(g, view.show_all);
    let width = MAX_W.min(ctx.content_rect().width() - 64.0);
    let sub = model.as_ref().map(|m| subtitle(g, m)).unwrap_or_default();
    let mut out = Out::default();
    let shown = starbase_design::ui::pick_dialog(ctx, look, "photos-compare-v3", width, "Compare details", &sub, |ui| {
        let max_h = (ctx.content_rect().height() - 220.0).max(200.0);
        // min_scrolled_height: without it the scroll area is only as tall as the room left in
        // last frame's dialog, so on a tall window the dialog grew one footer-height per frame
        // and its buttons moved under the pointer (the S11b Close/Show-all kittests).
        let scroll = egui::ScrollArea::vertical().id_salt(("look-cmp-v", gi)).max_height(max_h).min_scrolled_height(max_h);
        scroll.auto_shrink([false, true]).show(ui, |ui| match &model {
            Some(m) => body(ui, g, gi, m, view, thumbs),
            None => {
                let r = value(ui, "These details are not ready yet. Close this and open it again in a moment.", house::BODY, look.dim);
                house::target(ctx, "look:cmp:notready", r.rect);
            }
        });
        ui.add_space(house::M);
        let (_, b) = starbase_design::ui::dialog_footer_note(
            ui,
            look,
            "Nothing here changes your picture files. This shows what Keep will write onto the copy you keep.",
            &["Close"],
            true,
        );
        if let Some(r) = b.first() {
            house::target(ctx, "look:cmp:close", r.rect);
            if r.clicked() {
                out.close = true;
            }
        }
    });
    house::target(ctx, "look:cmp", shown.rect);
    if shown.dismiss {
        out.close = true;
    }
    out
}

pub(in crate::home) fn section_head(ui: &mut Ui, s: &str) {
    ui.add_space(house::M);
    ui.label(RichText::new(s).size(house::BODY + 2.0).color(theme::look().text));
}

/// The two boxes over the pop-up: "Keep N files" / "Bin N files" and the line under each (Exact copies
/// use the same two).
pub(in crate::home) fn summary_boxes(ui: &mut Ui, (kt, kl, bt, bl): (String, String, String, String)) {
    let look = theme::look();
    let ctx = ui.ctx().clone();
    ui.horizontal_top(|ui| {
        let w = ((ui.available_width() - house::M) / 2.0).floor();
        // Both boxes as tall as the one whose line wraps most (card 368 S2: a pair, as drawn).
        let font = egui::FontId::proportional(house::NOTE);
        let lines = [&kl, &bl].map(|l| ui.painter().layout(l.clone(), font.clone(), Color32::WHITE, w - 26.0).size().y);
        let tall = lines[0].max(lines[1]) - lines[0].min(lines[1]);
        for (i, (t, l, c)) in [(kt, kl, house::GREEN), (bt, bl, look.text)].into_iter().enumerate() {
            let fill = if lines[i] < lines[1 - i] { tall } else { 0.0 };
            let f = egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, look.dim.gamma_multiply(0.4)))
                .corner_radius(starbase_design::guide::radius::MEDIUM)
                .inner_margin(12)
                .show(ui, |ui| {
                    // The line under the title (a frame takes its row's left-to-right layout).
                    ui.vertical(|ui| {
                        ui.set_width(w - 26.0);
                        ui.label(RichText::new(&t).size(house::BODY + 4.0).color(c));
                        label(ui, &l, house::NOTE, look.dim);
                        ui.add_space(fill);
                    });
                });
            house::target(&ctx, if i == 0 { "look:cmp:keepbox" } else { "look:cmp:binbox" }, f.response.rect);
        }
    });
}

/// The Bin box's second line (frees how much; where it goes).
pub(in crate::home) fn bin_line(files: u64, frees: u64) -> String {
    match files {
        0 => "nothing is binned".to_string(),
        1 => format!("frees {} \u{b7} it goes to the Bin; you can restore it", human(frees)),
        _ => format!("frees {} \u{b7} they go to the Bin; you can restore them", human(frees)),
    }
}

fn body(ui: &mut Ui, g: &LGroup, gi: usize, m: &Model, view: &mut View, thumbs: &Thumbs) {
    let look = theme::look();
    let ctx = ui.ctx().clone();
    // The two boxes: the card header's numbers.
    summary_boxes(ui, box_words(m));
    // 1 · Why this one is kept
    section_head(ui, "1 \u{b7} Why this one is kept");
    let moment = m.columns.iter().any(|c| c.moment);
    if moment {
        label(ui, "These are different photos taken a moment apart.", house::NOTE, amber());
    }
    // Card 368 S13b (owner, 20 Dec): when no check tells the copies apart, say so plainly.
    if m.columns.iter().any(|c| c.best && g.pics[c.index].why == "kept.no_difference") {
        label(ui, NO_DIFFERENCE, house::NOTE, look.dim);
    }
    let low = m.columns.iter().map(|c| c.version).min().unwrap_or(0);
    // The chips (only when the copies do not all fit): counted in files.
    let binned: Vec<&Column> = m.columns.iter().filter(|c| c.binned).collect();
    if m.columns.len() > FIT && !binned.is_empty() {
        let mut reasons: Vec<(u8, u64)> = Vec::new();
        for c in &binned {
            if let Some(n) = c.lost_at {
                let f = ids(&g.pics[c.index]).len() as u64;
                match reasons.iter_mut().find(|r| r.0 == n) {
                    Some(r) => r.1 += f,
                    None => reasons.push((n, f)),
                }
            }
        }
        reasons.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        ui.horizontal_wrapped(|ui| {
            let all = format!("All {} binned", starbase_design::ui::thousands(m.boxes.bin_files));
            let r = ui.add(starbase_design::ui::chip(look, &all, view.chip.is_none()));
            house::target(&ctx, "look:cmp:chip:all", r.rect);
            if r.clicked() {
                view.chip = None;
            }
            for (n, f) in &reasons {
                let r = ui.add(starbase_design::ui::chip(
                    look,
                    &format!("{} \u{b7} {}", lost_words(lost_key(*n)), starbase_design::ui::thousands(*f)),
                    view.chip == Some(*n),
                ));
                house::target(&ctx, &format!("look:cmp:chip:{n}"), r.rect);
                if r.clicked() {
                    view.chip = if view.chip == Some(*n) { None } else { Some(*n) };
                }
            }
        });
    }
    ui.horizontal(|ui| {
        let sw = starbase_design::ui::section_head::toggle_switch_width(ui, "Show all 10 checks");
        let intro = if view.show_all {
            "Each version keeps its own best copy. A tick and \u{201c}wins\u{201d} mark the copy that wins that check inside its version; a quiet \u{201c}same\u{201d} shows where a version\u{2019}s copies are equal on a check another version wins. The outlined cell is where a Bin copy lost. Showing all 10 checks."
        } else {
            "Each version keeps its own best copy. A tick and \u{201c}wins\u{201d} mark the copy that wins that check inside its version; a quiet \u{201c}same\u{201d} shows where a version\u{2019}s copies are equal on a check another version wins. The outlined cell is where a Bin copy lost. Showing only the checks where the copies differ."
        };
        ui.allocate_ui(vec2(ui.available_width() - sw - house::L, 0.0), |ui| label(ui, intro, house::NOTE, look.dim));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let r = starbase_design::ui::toggle_switch(ui, look, view.show_all, "Show all 10 checks", true);
            house::target(&ctx, "look:cmp:showall", r.rect);
            if r.clicked() {
                view.show_all = !view.show_all;
            }
        });
    });
    ui.add_space(house::S);
    table(ui, g, gi, m, view, low, thumbs);
    if let Some(s) = same_words(m) {
        let r = label(ui, &s, house::NOTE, look.dim);
        house::target(&ctx, "look:cmp:same", r.rect);
    }
    // 2 · Where every file is
    section_head(ui, "2 \u{b7} Where every file is");
    files_section(ui, g, m, view);
    // 3 · Details for the copy you keep (read-only, James 14 Dec)
    section_head(ui, "3 \u{b7} Details for the copy you keep");
    label(
        ui,
        "This is read-only: it shows what Keep will write onto each kept copy. A date, place or camera the kept copy already has stays as it is.",
        house::NOTE,
        look.dim,
    );
    ui.add_space(house::S);
    for row in &m.details {
        let Some((main, from, sub)) = detail_words(g, row) else { continue };
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(140.0, 0.0), |ui| {
                ui.set_width(140.0);
                ui.label(RichText::new(row.field.name()).size(house::BODY).color(look.text));
            });
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    let r = ui.add(starbase_design::ui::copyable(RichText::new(&main).size(house::BODY).color(look.text)));
                    house::target(&ctx, &format!("look:cmp:detail:{}", row.field.id()), r.rect);
                    if let Some(f) = &from {
                        ui.label(RichText::new(format!("\u{b7} {f}")).size(house::NOTE).color(house::GREEN));
                    }
                });
                if !sub.is_empty() {
                    value(ui, &sub, house::NOTE, look.dim);
                }
            });
        });
        ui.add_space(house::S);
    }
}

/// What the band over a block says: the version's whole label, or (for the visible part of a
/// version that goes on from the left) its short "Version N (continued)".
fn block_words(label: &str, continued: bool) -> String {
    if continued { band_words(&format!("{label} (continued)")) } else { label.to_string() }
}

/// One block of the table (card 368 S12): the Check column or the visible part of a version.
struct Block<'a> {
    rect: Rect,
    /// Has a band over the top (the Check block has none).
    band: bool,
    /// The band's words, drawn here; empty = the caller draws them (a version drawn in two
    /// pieces, pinned copy and scrolled copies, has ONE band and ONE label across both).
    text: String,
    /// The copies in it: (copy, left, right), for their band targets.
    cols: &'a [(usize, f32, f32)],
    /// The left / right side goes on in a neighbouring piece of the same version (no rounding,
    /// no edge line: no seam).
    joins: (bool, bool),
}

/// The one-line band label inside `[left, right]` (cut with "..." rather than wrapped; the whole
/// words on hover).
fn band_text(ui: &mut Ui, top: f32, left: f32, right: f32, shown: &str, whole: &str) {
    if right - left <= 16.0 {
        return;
    }
    let look = theme::look();
    let mut l =
        child(ui, Rect::from_min_max(pos2(left + 8.0, top + 6.0), pos2(right - 8.0, top + BAND_H - 6.0)), Layout::left_to_right(Align::Center));
    l.add(Label::new(RichText::new(shown).size(house::NOTE).color(look.text)).truncate()).on_hover_text(whole);
}

/// Paint a block: its box, and a band over the top with its words at the left edge of what is
/// visible ("(continued)" when the version's first copy is out of view). Returns the part of the
/// block that is in view: the one rectangle the tests name (`look:cmp:block:...`).
fn draw_block(ui: &mut Ui, b: &Block) -> Rect {
    let look = theme::look();
    let (jl, jr) = b.joins;
    let corner = |j: bool| if j { 0 } else { 8 };
    let round = egui::CornerRadius { nw: corner(jl), sw: corner(jl), ne: corner(jr), se: corner(jr) };
    let vis = b.rect.intersect(ui.clip_rect());
    let p = ui.painter();
    p.rect_filled(b.rect, round, look.dim.gamma_multiply(0.08));
    let stroke = egui::Stroke::new(1.0, look.dim.gamma_multiply(0.35));
    // A joined side's edge line is drawn outside the box and cut away: no seam between pieces.
    let out = |j: bool| if j { 3.0 } else { 0.0 };
    let edge = Rect::from_min_max(b.rect.min - vec2(out(jl), 0.0), b.rect.max + vec2(out(jr), 0.0));
    let q = p.with_clip_rect(b.rect.intersect(p.clip_rect()));
    if b.band {
        let band = Rect::from_min_size(b.rect.min, vec2(b.rect.width(), BAND_H));
        let top = egui::CornerRadius { nw: round.nw, ne: round.ne, sw: 0, se: 0 };
        p.rect_filled(band, top, look.dim.gamma_multiply(0.14));
        q.hline(band.x_range(), band.bottom(), stroke);
    }
    q.rect_stroke(edge, round, stroke, egui::StrokeKind::Inside);
    if b.band {
        let band_top = b.rect.top();
        if !b.text.is_empty() && vis.width() > 16.0 {
            let cut = b.rect.left() < vis.left() - 0.5 && !b.text.ends_with("(continued)");
            let text = if cut { block_words(&b.text, true) } else { b.text.clone() };
            band_text(ui, band_top, vis.left(), vis.right(), &text, &b.text);
        }
        let band = Rect::from_min_size(b.rect.min, vec2(b.rect.width(), BAND_H));
        for &(ci, l, r) in b.cols {
            let slice = Rect::from_min_max(pos2(l, band.top()), pos2(r, band.bottom())).intersect(vis);
            if slice.width() > 0.0 {
                house::target(ui.ctx(), &format!("look:cmp:band:{ci}"), slice);
            }
        }
    }
    vis
}

/// The target names of the version runs: `look:cmp:block:{version}`, a later run of the same
/// version `...:{version}:{n}`.
fn block_names(runs: &[VersionRun]) -> Vec<String> {
    let mut seen: std::collections::HashMap<i64, usize> = Default::default();
    runs.iter()
        .map(|r| {
            let n = seen.entry(r.version).or_insert(0);
            *n += 1;
            if *n == 1 { format!("look:cmp:block:{}", r.version) } else { format!("look:cmp:block:{}:{}", r.version, *n - 1) }
        })
        .collect()
}

fn register_block(ctx: &egui::Context, name: &str, vis: Rect) {
    if vis.width() > 0.0 {
        house::target(ctx, name, vis);
    }
}

/// The copies beside the pinned one, in table order (card 368 S12, lead 19 Dec): the pinned copy's
/// version first, then each further version in ascending number, so a version is one block;
/// inside a version the arrival order stays. `cands` = (copy index, version, passes the chip
/// filter); the filter applies first, only when a chip is on.
fn order_others(cands: &[(usize, i64, bool)], pinned: usize, pinned_version: i64, chip_on: bool) -> Vec<usize> {
    let mut v: Vec<(usize, i64)> = cands.iter().filter(|c| c.0 != pinned && (!chip_on || c.2)).map(|c| (c.0, c.1)).collect();
    // Stable: ties keep their order. The pinned copy's version sorts before all others.
    v.sort_by_key(|&(_, ver)| (ver != pinned_version, ver));
    v.into_iter().map(|c| c.0).collect()
}

/// Section 1's table: the Check column and the best copy pinned, the other copies scroll sideways.
fn table(ui: &mut Ui, g: &LGroup, gi: usize, m: &Model, view: &mut View, low: i64, thumbs: &Thumbs) {
    let look = theme::look();
    let ctx = ui.ctx().clone();
    let pinned = m.columns.iter().find(|c| c.best && c.version == low).or_else(|| m.columns.first()).map_or(0, |c| c.index);
    let pinned_version = m.columns.iter().find(|c| c.index == pinned).map_or(0, |c| c.version);
    let cands: Vec<(usize, i64, bool)> =
        m.columns.iter().map(|c| (c.index, c.version, c.binned && view.chip.is_some_and(|n| c.lost_at == Some(n)))).collect();
    let others = order_others(&cands, pinned, pinned_version, view.chip.is_some());
    let mut order = vec![pinned];
    order.extend(&others);
    // Card 368 S12: each version is its own block (a band over every column of it).
    let mut runs = g.version_runs(&order);
    if runs.is_empty() {
        runs.push(VersionRun { label: String::new(), version: 0, first: 0, last: order.len() - 1, continued: false });
    }
    let run_of = |k: usize| runs.iter().position(|r| (r.first..=r.last).contains(&k)).unwrap_or(0);
    let w = ui.available_width();
    // As many copies side by side as stay MIN_COL_W wide (four at most); the rest scroll.
    let room = (((w - CHECK_W) / MIN_COL_W).floor() as usize).clamp(1, FIT);
    let fit = (others.len() + 1).clamp(1, room);
    let gaps = 1 + (1..fit).filter(|&k| run_of(k) != run_of(k - 1)).count();
    let col_w = ((w - CHECK_W - GAP * gaps as f32) / fit as f32).floor();
    // Where each copy starts, from the right edge of the Check block (a GAP after it, and
    // another GAP between two versions).
    let mut xs = vec![GAP];
    for k in 1..order.len() {
        let gap = if run_of(k) != run_of(k - 1) { GAP } else { 0.0 };
        xs.push(xs[k - 1] + col_w + gap);
    }
    let head_h = head_height(ui, g, m, col_w, low);
    let h = BAND_H + head_h + ROW_H * (m.rows.len() + 1) as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    house::target(&ctx, "look:cmp:table", rect);
    // The Check column.
    let x0 = rect.left();
    let whole = Rect::from_min_size(rect.min, vec2(CHECK_W, h));
    let vis = draw_block(ui, &Block { rect: whole, band: false, text: String::new(), cols: &[], joins: (false, false) });
    register_block(&ctx, "look:cmp:block:check", vis);
    let mut y = rect.top() + BAND_H;
    let mut hc = child(ui, Rect::from_min_size(pos2(x0, y), vec2(CHECK_W, head_h)), Layout::centered_and_justified(egui::Direction::TopDown));
    label(&mut hc, "Check", house::NOTE, look.text);
    y += head_h;
    let mut pc = child(ui, Rect::from_min_size(pos2(x0, y), vec2(CHECK_W, ROW_H)).shrink2(vec2(10.0, 8.0)), Layout::top_down(Align::Min));
    label(&mut pc, "Picture", house::NOTE, look.text);
    label(&mut pc, "compared with its version\u{2019}s best copy", house::NOTE, look.dim);
    y += ROW_H;
    for row in &m.rows {
        let (name, rule) = check_words(row.check);
        let mut c = child(ui, Rect::from_min_size(pos2(x0, y), vec2(CHECK_W, ROW_H)).shrink2(vec2(10.0, 8.0)), Layout::top_down(Align::Min));
        let r = label(&mut c, &format!("{}) {name}", row.pos), house::NOTE, look.text);
        house::target(&ctx, &format!("look:cmp:row:{}", row.check), r.rect);
        label(&mut c, rule, house::NOTE, look.dim);
        y += ROW_H;
    }
    // The pinned best copy, in its version's block. Its version goes on in the scrolled copies
    // (one band, one label across both pieces, no seam), so the label is drawn after them.
    let names = block_names(&runs);
    let left = x0 + CHECK_W;
    let pr = &runs[run_of(0)];
    let joined = pr.last >= 1;
    let pinned_block = Rect::from_min_size(pos2(left + xs[0], rect.top()), vec2(col_w, h));
    let cols = [(pinned, pinned_block.left(), pinned_block.right())];
    let pinned_vis = draw_block(
        ui,
        &Block { rect: pinned_block, band: true, text: if joined { String::new() } else { pr.label.clone() }, cols: &cols, joins: (false, joined) },
    );
    draw_column(ui, g, m, pinned, &pr.label, pinned_block.left(), rect.top(), (col_w, head_h), low, thumbs[pinned]);
    if others.is_empty() {
        register_block(&ctx, &names[run_of(0)], pinned_vis);
        return;
    }
    // The others, sideways. `rel(k)`: where copy `k` of the order starts in the scrolled content.
    let rel = |k: usize| xs[k] - (xs[0] + col_w);
    let right = Rect::from_min_max(pos2(left + xs[0] + col_w, rect.top()), rect.max);
    let last = order.len() - 1;
    // Where "N more" may land: on a copy's left edge. The last page starts at the first copy from
    // which all the rest fit; room is added after the last copy when the gaps would otherwise
    // leave that page's left edge inside a copy.
    let end = rel(last) + col_w;
    let page_k = (1..=last).find(|&k| end - rel(k) <= right.width() + 0.5).unwrap_or(last);
    let pad = if end > right.width() + 0.5 { (rel(page_k) + right.width() - end).max(0.0) } else { 0.0 };
    // When the copies sit on a copy's left edge (where "N more" puts them), only whole copies are
    // in view: the spare room at the right (the gap that is not there any more) stays empty.
    let off_key = ui.make_persistent_id(("look-cmp-off", gi));
    let off_then = ctx.data(|d| d.get_temp::<f32>(off_key)).unwrap_or(0.0);
    let on_edge = off_then < 0.5 || (1..=last).any(|k| (rel(k) - off_then).abs() < 0.5);
    let view_w = if on_edge {
        (1..=last)
            .rev()
            .find(|&k| rel(k) + col_w - off_then <= right.width() + 0.5)
            .map_or(right.width(), |k| (rel(k) + col_w - off_then).min(right.width()))
    } else {
        right.width()
    };
    let mut sc = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(right.min, vec2(view_w, right.height()))));
    let mut area = egui::ScrollArea::horizontal().id_salt(("look-cmp-x", gi)).auto_shrink([false, true]);
    if let Some(x) = view.scroll_to.take() {
        area = area.horizontal_scroll_offset(x);
    }
    // How far the copies are scrolled: the content's left edge against the visible area's.
    let shown = area.show(&mut sc, |ui| {
        let (inner, _) = ui.allocate_exact_size(vec2(end + pad, h), Sense::hover());
        let mut own_vis = Rect::NOTHING;
        for (ri, r) in runs.iter().enumerate() {
            if r.last < 1 {
                continue;
            }
            let from = r.first.max(1);
            let piece = Rect::from_min_max(pos2(inner.left() + rel(from), inner.top()), pos2(inner.left() + rel(r.last) + col_w, inner.bottom()));
            let cols: Vec<(usize, f32, f32)> = (from..=r.last).map(|k| (order[k], inner.left() + rel(k), inner.left() + rel(k) + col_w)).collect();
            if ri == run_of(0) {
                // Goes on from the pinned copy: no label of its own (the pinned piece's band spans it).
                own_vis = draw_block(ui, &Block { rect: piece, band: true, text: String::new(), cols: &cols, joins: (true, false) });
            } else {
                let vis =
                    draw_block(ui, &Block { rect: piece, band: true, text: block_words(&r.label, r.continued), cols: &cols, joins: (false, false) });
                register_block(ui.ctx(), &names[ri], vis);
            }
        }
        for (k, &ci) in others.iter().enumerate() {
            let kk = k + 1;
            draw_column(ui, g, m, ci, &runs[run_of(kk)].label, inner.left() + rel(kk), inner.top(), (col_w, head_h), low, thumbs[ci]);
        }
        (inner.left(), own_vis)
    });
    let (inner_left, own_vis) = shown.inner;
    // The pinned copy's version: one block over the pinned copy and its scrolled mates in view.
    let mut whole = pinned_vis;
    if joined && own_vis.width() > 0.0 {
        whole = whole.union(own_vis);
    }
    register_block(&ctx, &names[run_of(0)], whole);
    if joined {
        band_text(ui, rect.top(), whole.left(), whole.right(), &pr.label, &pr.label);
    }
    let off = (right.left() - inner_left).max(0.0);
    if (off - off_then).abs() > 0.01 {
        ctx.data_mut(|d| d.insert_temp(off_key, off));
        ctx.request_repaint();
    }
    let seen = (1..order.len()).filter(|&k| rel(k) + col_w <= off + right.width() + 0.5).count();
    let more = others.len().saturating_sub(seen);
    if more > 0 || others.len() >= room {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if more > 0 {
                    let r = ui.add(starbase_design::ui::chip(look, &format!("{more} more \u{203a}"), false));
                    house::target(&ctx, "look:cmp:more", r.rect);
                    if r.clicked() {
                        let next = (1..=last).find(|&k| rel(k) + col_w > off + right.width() + 0.5).unwrap_or(last);
                        view.scroll_to = Some(rel(next).min(rel(page_k)));
                    }
                }
                let first = (1..=others.len()).filter(|&k| rel(k) + col_w / 2.0 <= off).count();
                let n = seen.min(others.len()).saturating_sub(first);
                label(ui, &format!("Showing {n} of {} copies beside the pinned best copy", others.len()), house::NOTE, look.dim);
            });
        });
    }
}

/// Section 2: per file for a small group (with a heading per copy), else per folder (design B).
fn files_section(ui: &mut Ui, g: &LGroup, m: &Model, view: &mut View) {
    let look = theme::look();
    let ctx = ui.ctx().clone();
    let total = m.boxes.keep_files + m.boxes.bin_files;
    let nf = m.folders.len();
    let fw = |n: usize| if n == 1 { "1 folder".to_string() } else { format!("{n} folders") };
    match &m.files {
        Some(files) if files.len() <= FILE_LIST_MAX => {
            label(
                ui,
                &format!(
                    "{} in {}. The files in one copy are identical and go together. Keep or Bin follows the tick on the card.",
                    files_word(total),
                    fw(nf)
                ),
                house::NOTE,
                look.dim,
            );
            let mut cols: Vec<&Column> = m.columns.iter().collect();
            cols.sort_by_key(|c| (c.version, !c.best, c.index));
            let low = m.columns.iter().map(|c| c.version).min().unwrap_or(0);
            for c in cols {
                let mine: Vec<_> = files.iter().filter(|f| f.column == c.index).collect();
                let bytes: u64 = mine.iter().map(|f| f.size).sum();
                let (t, _, _) = head_words(g, c, low);
                let head = format!("Version {} \u{b7} {t}", c.version + 1);
                egui::Frame::new().fill(look.dim.gamma_multiply(0.12)).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&head).size(house::NOTE).strong().color(look.text));
                        ui.label(
                            RichText::new(format!("{} \u{b7} {}", files_word(mine.len() as u64), human(bytes))).size(house::NOTE).color(look.dim),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // How many of its files stay or go, as the rows under it say.
                            let stay = mine.iter().filter(|f| f.keep).count() as u64;
                            let (w, col) = if c.binned {
                                (format!("Bin \u{b7} {}", files_word(mine.len() as u64 - stay)), look.text)
                            } else {
                                (format!("Keep \u{b7} {}", files_word(stay)), house::GREEN)
                            };
                            ui.label(RichText::new(w).size(house::NOTE).strong().color(col));
                        });
                    });
                });
                for (k, f) in mine.iter().enumerate() {
                    let r = ui.horizontal_top(|ui| {
                        ui.add_space(30.0);
                        let w = ui.available_width();
                        ui.allocate_ui(vec2(w * 0.42, 0.0), |ui| {
                            ui.set_width(w * 0.42);
                            value(ui, &f.folder, house::NOTE, look.text);
                        });
                        // Card 368 S13b (owner, 20 Dec): no save time in Compare at all.
                        ui.allocate_ui(vec2(w * 0.3, 0.0), |ui| {
                            ui.set_width(w * 0.3);
                            ui.add(starbase_design::ui::copyable(RichText::new(&f.name).size(house::NOTE).color(look.dim)).truncate());
                        });
                        ui.allocate_ui(vec2(w * 0.1, 0.0), |ui| {
                            ui.set_width(w * 0.1);
                            ui.label(RichText::new(human(f.size)).size(house::NOTE).color(look.dim));
                        });
                        ui.with_layout(Layout::top_down(Align::Max), |ui| {
                            let word = fate_words(g, f);
                            let col = match (f.keep, f.why.is_some()) {
                                (false, _) => look.text,
                                (true, true) => amber(),
                                (true, false) => house::GREEN,
                            };
                            ui.label(RichText::new(word).size(house::NOTE).color(col));
                        });
                    });
                    house::target(&ctx, &format!("look:cmp:file:{}:{k}", c.index), r.response.rect);
                }
            }
        }
        _ => {
            let capped = m.files.is_none() && g.pics.iter().any(|p| p.files_total > 200);
            let mut line = format!("{} in {}, most files first. Open a folder to see its files.", files_word(total), fw(nf));
            if capped {
                line.push_str(" It counts every file, not just the first 200 of a copy.");
            }
            label(ui, &line, house::NOTE, look.dim);
            folder_table(ui, &m.folders, m.folders_agree, m.files.as_deref(), view);
        }
    }
}

/// The table of folders (Folder, Files, Keep, Bin), top 5 then "Show the other N folders", and the All row.
/// `files` (when the server listed every file) lets a folder open to show them. Shared by Look-alikes
/// and Exact copies.
pub(in crate::home) fn folder_table(ui: &mut Ui, folders: &[FolderRow], agree: bool, files: Option<&[FileRow]>, view: &mut View) {
    let look = theme::look();
    let ctx = ui.ctx().clone();
    let nf = folders.len();
    let fw = |n: usize| if n == 1 { "1 folder".to_string() } else { format!("{n} folders") };
    let show = if view.all_folders { nf } else { nf.min(5) };
    let row = |ui: &mut Ui, name: &str, files: u64, keep: Option<(u64, u64)>, strong: bool| {
        ui.horizontal(|ui| {
            let w = ui.available_width();
            let t = RichText::new(name).size(house::NOTE).color(look.text);
            let r = ui.allocate_ui(vec2(w - 240.0, 18.0), |ui| {
                ui.set_width(w - 240.0);
                ui.add(Label::new(if strong { t.strong() } else { t }).truncate().sense(Sense::click()))
            });
            for v in [Some(files), keep.map(|k| k.0), keep.map(|k| k.1)] {
                ui.allocate_ui(vec2(72.0, 18.0), |ui| {
                    ui.set_width(72.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(v.map(starbase_design::ui::thousands).unwrap_or_default()).size(house::NOTE).color(look.text));
                    });
                });
            }
            r.inner
        })
        .inner
    };

    ui.horizontal(|ui| {
        ui.label(RichText::new("Folder").size(house::NOTE).color(look.dim));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for h in if agree { ["Bin", "Keep", "Files"] } else { ["", "", "Files"] } {
                ui.allocate_ui(vec2(72.0, 18.0), |ui| {
                    ui.set_width(72.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(h).size(house::NOTE).color(look.dim)));
                });
            }
        });
    });
    for f in folders.iter().take(show) {
        let open = view.open.contains(&f.folder);
        let arrow = if files.is_some() { if open { "\u{2212} " } else { "+ " } } else { "" };
        let r = row(ui, &format!("{arrow}{}", f.folder), f.files, agree.then_some((f.keep, f.bin)), false);
        house::target(&ctx, &format!("look:cmp:folder:{}", f.folder), r.rect);
        if r.clicked() && files.is_some() {
            if open {
                view.open.remove(&f.folder);
            } else {
                view.open.insert(f.folder.clone());
            }
        }
        if open && let Some(files) = files {
            let inside: Vec<_> = files.iter().filter(|x| x.folder == f.folder).collect();
            for x in inside.iter().take(20) {
                let word = if x.keep { "Keep" } else { "Bin" };
                value(
                    ui,
                    &format!("      {} \u{b7} {} \u{b7} Version {} \u{b7} {word}", x.name, human(x.size), x.version + 1),
                    house::NOTE,
                    look.dim,
                );
            }
            if inside.len() > 20 {
                label(ui, &format!("      \u{2026}and {} more files in this folder", inside.len() - 20), house::NOTE, look.dim);
            }
        }
    }
    if nf > 5 && !view.all_folders {
        let rest = &folders[5..];
        let sum = |k: fn(&super::compare_model::FolderRow) -> u64| rest.iter().map(k).sum::<u64>();
        let r = row(ui, &format!("Show the other {} folders", rest.len()), sum(|f| f.files), agree.then(|| (sum(|f| f.keep), sum(|f| f.bin))), false);
        house::target(&ctx, "look:cmp:folders:more", r.rect);
        if r.clicked() {
            view.all_folders = true;
        }
    }
    let sum = |k: fn(&super::compare_model::FolderRow) -> u64| folders.iter().map(k).sum::<u64>();
    row(ui, &format!("All {}", fw(nf)), sum(|f| f.files), agree.then(|| (sum(|f| f.keep), sum(|f| f.bin))), true);
}

#[cfg(test)]
#[path = "compare_oldest_ui_tests.rs"]
mod oldest_ui_tests;
#[cfg(test)]
#[path = "compare_ui_tests.rs"]
mod tests;
