//! Borders and shading (card 624): what a change goes to, what is there now, and the change itself.
//! The same place has one border and one background: a new one replaces the old, and what the
//! person doesn't touch stays as it was. The window (`borders_window.rs`) shows its preview with
//! the same functions the commands use, so it shows what Apply does.
//!
//! WordCraft's own commands (`para.borders`, `format.border`, `para.shading`) stay as they are; ours
//! are added to the session's list ([`install`]) and run as any other: one undo step, refused for
//! viewers and commenters, a formatting suggestion while suggesting.

use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wordcraft_doc::para::{OBJ, Paragraph};
use wordcraft_doc::props::{Border, BorderStyle, Borders, CharProps, Highlight, ParaProps, Rgb};
use wordcraft_doc::styles::StyleSheet;
use wordcraft_doc::{Document, Path, StoryRef};
use wordcraft_engine::{CmdError, CmdResult, CommandSpec, Registry, Session};

/// Changes the border and background of the paragraphs or words the selection stands for.
pub const APPLY: &str = "para.boxApply";
/// Changes the border round the pages of a section, or of the whole document.
pub const APPLY_PAGE: &str = "design.pageBoxApply";

/// Top, bottom, left, right: the order of every array of sides here and in the design crate.
pub type Sides = [Option<Border>; 4];

/// How far a new paragraph border is from the text, points (Word's).
const PARA_SPACE: [f32; 4] = [1.0, 1.0, 4.0, 4.0];
/// The same for a page border.
const PAGE_SPACE: [f32; 4] = [24.0; 4];
/// A first border: solid, 1 pt, automatic colour.
const FIRST: Border = Border { style: BorderStyle::Single, width: 1.0, color: None, space: 0.0 };
/// A side that a style draws and this paragraph doesn't.
const OFF: Border = Border { style: BorderStyle::None, width: 0.0, color: None, space: 0.0 };
const WHITE: Rgb = Rgb(255, 255, 255);

/// Adds our commands to `s`, once; and Horizontal line keeps the other sides of a border.
pub fn install(s: &mut Session) {
    if s.registry.get(APPLY).is_some() {
        return;
    }
    let mut specs = s.registry.all().to_vec();
    for spec in &mut specs {
        if spec.id == "insert.horizontalLine" {
            spec.run = horizontal_line;
        }
    }
    specs.push(CommandSpec::new(APPLY, "Borders and Shading", "Format", apply));
    specs.push(CommandSpec::new(APPLY_PAGE, "Page Border", "Format", apply_page));
    s.registry = Arc::new(Registry::new(specs));
}

/// A colour to set: Automatic (or, for a background, none) or a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Paint {
    None,
    Is(Rgb),
}

impl Paint {
    pub fn rgb(self) -> Option<Rgb> {
        match self {
            Paint::None => None,
            Paint::Is(c) => Some(c),
        }
    }
}

/// What the person changed in the window; everything else stays as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Patch {
    /// None (`false`) or Box (`true`): all four sides at once.
    pub all: Option<bool>,
    /// Single sides switched after that.
    pub sides: [Option<bool>; 4],
    pub line: Option<BorderStyle>,
    /// Points.
    pub width: Option<f32>,
    pub color: Option<Paint>,
    pub background: Option<Paint>,
    /// Takes the boxes round some of a paragraph's words off too.
    pub word_boxes: bool,
}

impl Patch {
    pub fn moves_sides(&self) -> bool {
        self.all.is_some() || self.sides.iter().any(Option::is_some)
    }
    /// Whether side `i` is one the person chose to have or not to have.
    fn moves(&self, i: usize) -> bool {
        self.all.is_some() || self.sides[i].is_some()
    }
    pub fn border(&self) -> bool {
        self.moves_sides() || self.line.is_some() || self.width.is_some() || self.color.is_some()
    }
    /// Takes everything off.
    pub fn remove_all() -> Patch {
        Patch { all: Some(false), background: Some(Paint::None), word_boxes: true, ..Patch::default() }
    }
    fn restyle(&self, b: &mut Border) {
        if let Some(x) = self.line {
            b.style = x;
        }
        if let Some(x) = self.width.filter(|x| x.is_finite()) {
            b.width = x.clamp(0.25, 12.0);
        }
        if let Some(x) = self.color {
            b.color = x.rgb();
        }
    }
}

// ----- What a change goes to -----

/// The parts of the switch "Apply to".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// The selected paragraphs.
    Paras,
    /// Every paragraph the page draws in one border with the selected ones.
    Group,
    /// The one paragraph the cursor or the words are in.
    One,
    /// The selected words.
    Words,
    /// The words in the box the cursor stands in.
    Boxed,
}

/// Words of one paragraph: a border goes round `edge` (whole boxes), a background behind `fill`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Words {
    pub edge: Range<usize>,
    pub fill: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub kind: Kind,
    pub label: String,
    pub spots: Vec<(StoryRef, Path)>,
    pub words: Option<Words>,
}

/// The possible targets of the selection, in the order of the switch, and which one comes first.
#[derive(Clone, Debug, PartialEq)]
pub struct Targets {
    pub list: Vec<Target>,
    pub first: usize,
}

impl Targets {
    fn only(spots: Vec<(StoryRef, Path)>) -> Targets {
        Targets { list: vec![Target { kind: Kind::Paras, label: String::new(), spots, words: None }], first: 0 }
    }
    /// The target of this kind, or the one that comes first when the selection has no such.
    pub fn pick(&self, kind: Option<Kind>) -> usize {
        kind.and_then(|k| self.list.iter().position(|t| t.kind == k)).unwrap_or(self.first)
    }
}

/// Reads the selection. An empty list: there is nothing to change.
pub fn targets(s: &Session) -> Targets {
    let story = s.sel.focus.story;
    if let Some((at, object)) = wordcraft_engine::cmd::objects::object_selection(s) {
        let boxes = object.text_boxes();
        if boxes.is_empty() {
            return Targets::only(vec![(at.story, at.path)]);
        }
        let spots = boxes.into_iter().map(StoryRef::Part).flat_map(|b| s.doc.para_paths(b).into_iter().map(move |p| (b, p)));
        return Targets::only(spots.collect());
    }
    let mut paths = wordcraft_engine::cmd::selected_paths(s);
    // Text ends before a paragraph it only touches the start of; a chosen empty cell is chosen.
    let end = s.sel.ordered().1.path;
    if s.cell_range().is_some() && s.column_segments().is_none() && !paths.contains(&end) {
        paths.push(end);
    }
    let spots = |paths: Vec<Path>| paths.into_iter().map(|p| (story, p)).collect::<Vec<_>>();
    if s.cell_range().is_some() || s.column_segments().is_some() {
        return Targets::only(spots(paths));
    }
    let Some(first) = paths.first() else { return Targets::only(Vec::new()) };
    if let [path] = paths.as_slice()
        && let Some(p) = s.doc.para(story, path)
        && let Some((kind, words)) = words_of(s, path, p)
    {
        let label = if kind == Kind::Words { "Selected words" } else { "Boxed words" };
        let part = Target { kind, label: label.into(), spots: spots(vec![path.clone()]), words: Some(words) };
        let whole = Target { kind: Kind::One, label: "Whole paragraph".into(), spots: spots(vec![path.clone()]), words: None };
        return Targets { list: vec![part, whole], first: 0 };
    }
    let group = group_of(&s.doc, story, first);
    if group.len() <= paths.len() || !paths.iter().all(|p| group.contains(p)) {
        return Targets::only(spots(paths));
    }
    let all = Target { kind: Kind::Group, label: format!("All {} paragraphs", group.len()), spots: spots(group), words: None };
    let one = paths.len() == 1;
    let kind = if one { Kind::One } else { Kind::Paras };
    let label = if one { "This paragraph" } else { "Selected paragraphs" };
    // A cursor means the box it stands in; what is selected is what changes.
    let first = usize::from(s.sel.anchor != s.sel.focus);
    Targets { list: vec![all, Target { kind, label: label.into(), spots: spots(paths), words: None }], first }
}

/// The words of `p` that a selection inside it, or the box round the cursor, stands for; `None`
/// when that is the whole paragraph.
fn words_of(s: &Session, path: &Path, p: &Paragraph) -> Option<(Kind, Words)> {
    let (a, b) = s.sel.ordered();
    let from = if a.path == *path { a.off } else { 0 };
    let to = if b.path == *path { b.off } else { p.len() };
    let boxes = word_boxes(&s.doc.styles, p);
    if from == to {
        let inside = |r: &Range<usize>| r.start < from && from < r.end;
        let touching = |r: &Range<usize>| r.start <= from && from <= r.end;
        let found = boxes.iter().find(|(r, _)| inside(r)).or_else(|| boxes.iter().find(|(r, _)| touching(r)))?;
        return (!covers(p, &found.0)).then(|| (Kind::Boxed, Words { edge: found.0.clone(), fill: found.0.clone() }));
    }
    let fill = from..to;
    if covers(p, &fill) {
        return None;
    }
    let mut edge = fill.clone();
    for (r, _) in boxes.iter().filter(|(r, _)| r.start < to && from < r.end) {
        edge = edge.start.min(r.start)..edge.end.max(r.end);
    }
    Some((Kind::Words, Words { edge, fill }))
}

/// `p`'s text without the spaces at its ends; `None` when there is nothing else.
fn trimmed(p: &Paragraph) -> Option<Range<usize>> {
    let start = p.text.len() - p.text.trim_start().len();
    let end = p.text.trim_end().len();
    (start < end).then_some(start..end)
}

/// Whether `r` holds all the text of `p`; spaces at the ends don't matter.
fn covers(p: &Paragraph, r: &Range<usize>) -> bool {
    trimmed(p).is_none_or(|t| r.start <= t.start && t.end <= r.end)
}

/// The boxes round words of `p`: neighbouring text with the same border is one box.
fn word_boxes(styles: &StyleSheet, p: &Paragraph) -> Vec<(Range<usize>, Border)> {
    let mut out: Vec<(Range<usize>, Border)> = Vec::new();
    for (r, c) in p.run_ranges() {
        let Some(b) = styles.resolve_char(p.props.style.as_deref(), c).border else { continue };
        match out.last_mut() {
            Some((last, same)) if last.end == r.start && *same == b => last.end = r.end,
            _ => out.push((r, b)),
        }
    }
    out
}

/// The colour behind each piece of text, as the page shows it (a highlight lies over shading).
fn fills(styles: &StyleSheet, p: &Paragraph, r: &Range<usize>) -> Vec<Option<Rgb>> {
    let part = p.run_ranges().filter(|(x, _)| x.start < r.end && r.start < x.end);
    part.map(|(_, c)| char_fill(styles, p.props.style.as_deref(), c)).collect()
}

pub fn char_fill(styles: &StyleSheet, style: Option<&str>, c: &CharProps) -> Option<Rgb> {
    let shown = styles.resolve_char(style, c);
    shown.highlight.or(shown.shading)
}

/// Whether the page draws two neighbouring paragraphs as one box: the engine's own rule
/// (`border_group` in its layout; `the_page_joins_the_boxes_we_join` holds the two together).
pub fn joined(styles: &StyleSheet, a: &Paragraph, b: &Paragraph) -> bool {
    let (a, b) = (styles.resolve_para(&a.props), styles.resolve_para(&b.props));
    a.borders.is_some() && a.borders == b.borders && a.indent_left == b.indent_left && a.indent_right == b.indent_right
}

/// Whether `b` is the block right after `a`.
pub fn follows(a: &(StoryRef, Path), b: &(StoryRef, Path)) -> bool {
    a.0 == b.0 && a.1.parent() == b.1.parent() && a.1.last() + 1 == b.1.last()
}

/// The paragraphs drawn in one border with the one at `path`, itself among them.
fn group_of(doc: &Document, story: StoryRef, path: &Path) -> Vec<Path> {
    let same = |a: &Path, b: &Path| matches!((doc.para(story, a), doc.para(story, b)), (Some(a), Some(b)) if joined(&doc.styles, a, b));
    let mut first = path.clone();
    while first.last() > 0 && same(&first.with_last(first.last() - 1), &first) {
        first = first.with_last(first.last() - 1);
    }
    let mut out = vec![first];
    while let Some(last) = out.last() {
        let next = last.with_last(last.last() + 1);
        if !same(last, &next) {
            break;
        }
        out.push(next);
    }
    out
}

/// The paragraphs of `t`, copied: the preview changes them as the command does.
pub fn paragraphs(doc: &Document, t: &Target) -> Vec<Paragraph> {
    t.spots.iter().filter_map(|(story, path)| doc.para(*story, path).cloned()).collect()
}

/// A number for what the window showed: the text and formatting of the target. Not where it is:
/// someone else's new paragraph above changes nothing here.
pub fn fingerprint(doc: &Document, t: &Target) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (t.kind, &t.words, t.spots.len()).hash(&mut h);
    for p in paragraphs(doc, t) {
        serde_json::to_string(&p).unwrap_or_default().hash(&mut h);
        let shown = doc.styles.resolve_para(&p.props);
        format!("{:?}{:?}", shown.borders, shown.shading).hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

// ----- What is there -----

/// One thing about several places: the same everywhere, different, or not there at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen<T> {
    Nothing,
    One(T),
    Mixed,
}

impl<T: PartialEq + Copy> Seen<T> {
    fn of(all: impl IntoIterator<Item = T>) -> Seen<T> {
        let mut out = Seen::Nothing;
        for x in all {
            out = match out {
                Seen::Nothing => Seen::One(x),
                Seen::One(y) if y == x => out,
                _ => return Seen::Mixed,
            };
        }
        out
    }
    pub fn one(self) -> Option<T> {
        match self {
            Seen::One(x) => Some(x),
            _ => None,
        }
    }
}

/// What the window's controls show.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// Top, bottom, left, right: there, not there, or `Mixed`.
    pub sides: [Seen<bool>; 4],
    pub line: Seen<BorderStyle>,
    pub width: Seen<f32>,
    /// `One(None)`: Automatic.
    pub color: Seen<Option<Rgb>>,
    pub background: Seen<Option<Rgb>>,
    /// The words in each box round only some of a paragraph's words.
    pub word_boxes: Vec<String>,
    /// The lines the paragraphs have themselves: a box round the words is shown in [`Self::sides`]
    /// too, but a click on a side is about the paragraph.
    pub own_sides: [Seen<bool>; 4],
    /// A style gives a paragraph a background, which None can only cover with white.
    pub style_fill: bool,
    /// Lines between the paragraphs, from Word.
    pub between: bool,
    /// The borders aren't the same in every paragraph.
    pub borders_differ: bool,
}

impl State {
    fn new(borders: &[Sides], background: Seen<Option<Rgb>>) -> State {
        let lines = || borders.iter().flatten().flatten().copied();
        State {
            sides: on(borders),
            line: Seen::of(lines().map(|b| b.style)),
            width: Seen::of(lines().map(|b| b.width)),
            color: Seen::of(lines().map(|b| b.color)),
            background,
            word_boxes: Vec::new(),
            own_sides: on(borders),
            style_fill: false,
            between: false,
            borders_differ: borders.windows(2).any(|w| (0..4).any(|i| !alike(w[0][i], w[1][i]))),
        }
    }
    pub fn all_on(&self) -> bool {
        self.sides.iter().all(|s| *s == Seen::One(true))
    }
    pub fn all_off(&self) -> bool {
        self.sides.iter().all(|s| matches!(s, Seen::One(false) | Seen::Nothing))
    }
}

/// Which sides have a line.
fn on(borders: &[Sides]) -> [Seen<bool>; 4] {
    std::array::from_fn(|i| Seen::of(borders.iter().map(|b| b[i].is_some())))
}

/// The same line, whatever its distance from the text.
fn alike(a: Option<Border>, b: Option<Border>) -> bool {
    let line = |b: Border| (b.style, b.width, b.color);
    a.map(line) == b.map(line)
}

/// A paragraph's border and background as the window shows them: its own, or else what lies
/// round or behind all of its words.
struct Look {
    borders: Borders,
    fill: Option<Rgb>,
}

fn visible(b: &Borders) -> Sides {
    [b.top, b.bottom, b.left, b.right].map(|x| x.filter(Border::is_visible))
}

fn look(styles: &StyleSheet, p: &Paragraph) -> Look {
    let mut borders = styles.resolve_para(&p.props).borders.unwrap_or_default();
    if let Some(b) = only_words_box(styles, p) {
        [borders.top, borders.bottom, borders.left, borders.right] = PARA_SPACE.map(|space| Some(Border { space, ..b }));
    }
    Look { borders, fill: para_fill(styles, p).or_else(|| covering_fill(styles, p)) }
}

/// The lines the paragraph itself has.
fn own_sides(styles: &StyleSheet, p: &Paragraph) -> Sides {
    visible(&styles.resolve_para(&p.props).borders.unwrap_or_default())
}

/// The box round all the words of a paragraph that has no border itself: the window shows it as
/// the paragraph's, and Box makes it that.
fn only_words_box(styles: &StyleSheet, p: &Paragraph) -> Option<Border> {
    covering_box(styles, p).filter(|_| own_sides(styles, p) == [None; 4])
}

/// The paragraph's own background.
pub fn para_fill(styles: &StyleSheet, p: &Paragraph) -> Option<Rgb> {
    let shown = styles.resolve_para(&p.props).shading?;
    (shown != WHITE || p.props.shading != Some(WHITE) || style_fill(styles, p).is_none()).then_some(shown)
}

fn style_fill(styles: &StyleSheet, p: &Paragraph) -> Option<Rgb> {
    styles.resolve_para(&ParaProps { shading: None, ..p.props.clone() }).shading
}

fn covering_box(styles: &StyleSheet, p: &Paragraph) -> Option<Border> {
    trimmed(p)?;
    word_boxes(styles, p).into_iter().find(|(r, _)| covers(p, r)).map(|(_, b)| b)
}

/// The colour the person put behind all the words. One from a style is not theirs: it can't be
/// taken off here, so it doesn't count as the paragraph's.
fn covering_fill(styles: &StyleSheet, p: &Paragraph) -> Option<Rgb> {
    let r = trimmed(p)?;
    let theirs = |c: &CharProps| match c.highlight {
        Some(h) => h != Highlight::None || c.shading.is_some(),
        None => c.shading.is_some() && styles.resolve_char(p.props.style.as_deref(), c).highlight.is_none(),
    };
    let all = p.run_ranges().filter(|(x, _)| x.start < r.end && r.start < x.end).all(|(_, c)| theirs(c));
    Seen::of(fills(styles, p, &r)).one().flatten().filter(|_| all)
}

/// What `paras` (the target's, `words` of the first) have now.
pub fn state(styles: &StyleSheet, paras: &[Paragraph], words: Option<&Words>) -> State {
    if let (Some(w), Some(p)) = (words, paras.first()) {
        let style = p.props.style.as_deref();
        let part = p.run_ranges().filter(|(r, _)| r.start < w.edge.end && w.edge.start < r.end);
        let boxes: Vec<Sides> = part.map(|(_, c)| [styles.resolve_char(style, c).border; 4]).collect();
        return State::new(&boxes, Seen::of(fills(styles, p, &w.fill)));
    }
    let looks: Vec<Look> = paras.iter().map(|p| look(styles, p)).collect();
    let sides: Vec<Sides> = looks.iter().map(|l| visible(&l.borders)).collect();
    let mut st = State::new(&sides, Seen::of(looks.iter().map(|l| l.fill)));
    let own: Vec<Sides> = paras.iter().map(|p| own_sides(styles, p)).collect();
    st.own_sides = on(&own);
    st.style_fill = paras.iter().any(|p| style_fill(styles, p).is_some());
    st.between = paras.len() > 1 && looks.iter().any(|l| l.borders.between.is_some_and(|b| b.is_visible()));
    st.word_boxes = paras.iter().filter(|p| covering_box(styles, p).is_none()).flat_map(|p| boxed_words(styles, p)).collect();
    st
}

/// The words in each box round words of `p`.
fn boxed_words(styles: &StyleSheet, p: &Paragraph) -> Vec<String> {
    word_boxes(styles, p).into_iter().map(|(r, _)| words_in(p, &r)).filter(|t| !t.is_empty()).collect()
}

/// The words in each box round words that `patch` leaves in `paras`, also when the person has them
/// removed after all (`word_boxes`).
pub fn boxes_left(styles: &StyleSheet, paras: &[Paragraph], patch: &Patch) -> Vec<String> {
    let mut left = paras.to_vec();
    change(styles, &mut left, None, &Patch { word_boxes: false, ..patch.clone() });
    // Another colour, line or thickness of a box that stands for the paragraph's changes that box.
    let stays = |p: &&Paragraph| patch.moves_sides() || only_words_box(styles, p).is_none();
    left.iter().filter(stays).flat_map(|p| boxed_words(styles, p)).collect()
}

/// The text of `r` for a sentence: on one line, pictures left out.
pub fn words_in(p: &Paragraph, r: &Range<usize>) -> String {
    let text = p.text.get(r.clone()).unwrap_or_default();
    text.chars().filter(|c| *c != OBJ).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

// ----- The change -----

/// The new sides of each of `now`. `equal`: several paragraphs are to join into one box, so the
/// chosen sides also get the same distance from the text; the others keep each their own. `seen`:
/// what the window shows, which a new line looks like.
fn new_sides(now: &[Sides], seen: &[Sides], default: [f32; 4], equal: bool, patch: &Patch) -> Vec<Sides> {
    let first = seen.iter().flatten().flatten().next().copied();
    let template = first.unwrap_or(FIRST);
    // The distance of a side: the first there is, on this side or else on the one across from it.
    let space: [f32; 4] = std::array::from_fn(|i| {
        let on = |i: usize| seen.iter().find_map(|b| b[i]).map(|b| b.space);
        on(i).or_else(|| on(i ^ 1)).unwrap_or(default[i])
    });
    now.iter()
        .map(|own| {
            let line = own.iter().flatten().next().copied().unwrap_or(template);
            std::array::from_fn(|i| {
                let kept = own[i].map_or(space[i], |b| b.space);
                let mut side = match patch.all {
                    Some(true) => Some(Border { space: kept, ..template }),
                    Some(false) => None,
                    None => own[i],
                };
                match patch.sides[i] {
                    Some(true) => side = side.or(Some(Border { space: kept, ..line })),
                    Some(false) => side = None,
                    None => {}
                }
                if let Some(b) = &mut side {
                    if equal && patch.moves(i) {
                        b.space = space[i];
                    }
                    patch.restyle(b);
                }
                side
            })
        })
        .collect()
}

/// Makes the change of `patch` in `paras`: the target's paragraphs, or `words` of the only one.
pub fn change(styles: &StyleSheet, paras: &mut [Paragraph], words: Option<&Words>, patch: &Patch) {
    if let Some(w) = words {
        if let Some(p) = paras.first_mut() {
            change_words(styles, p, w, patch);
        }
        return;
    }
    // Another line, thickness or colour changes no shape: a box round the words stays one.
    let on_words: Vec<Option<Border>> = paras.iter().map(|p| only_words_box(styles, p).filter(|_| !patch.moves_sides())).collect();
    if patch.border() {
        change_borders(styles, paras, patch);
    }
    for (p, on_words) in paras.iter_mut().zip(on_words) {
        let style = p.props.style.clone();
        let covered = patch.all.is_some() && covering_box(styles, p).is_some();
        if let Some(old) = on_words {
            let mut new = old;
            patch.restyle(&mut new);
            each_char(p, |c| {
                if new != old && styles.resolve_char(style.as_deref(), c).border == Some(old) {
                    c.border = Some(new);
                }
            });
        } else if covered || patch.word_boxes {
            each_char(p, |c| no_box(styles, style.as_deref(), c));
        }
        let Some(paint) = patch.background else { continue };
        if covering_fill(styles, p).is_some() {
            each_char(p, |c| {
                if c.highlight.is_some() || c.shading.is_some() {
                    no_fill(styles, style.as_deref(), c);
                }
            });
        }
        p.props.shading = paint.rgb();
        if paint == Paint::None && style_fill(styles, p).is_some() {
            // The file format's "no colour" can't be kept in the document: white looks the same.
            p.props.shading = Some(WHITE);
        }
    }
}

fn change_borders(styles: &StyleSheet, paras: &mut [Paragraph], patch: &Patch) {
    let now: Vec<Borders> = paras.iter().map(|p| look(styles, p).borders).collect();
    let seen: Vec<Sides> = now.iter().map(visible).collect();
    let sides: Vec<Sides> = paras.iter().map(|p| own_sides(styles, p)).collect();
    let equal = paras.len() > 1 && patch.moves_sides();
    let new = new_sides(&sides, &seen, PARA_SPACE, equal, patch);
    let between = now.iter().find_map(|b| b.between.filter(Border::is_visible));
    // Taking a style's border off has to be written on each side, the same in every paragraph.
    let of_style = |p: &Paragraph| styles.resolve_para(&ParaProps { borders: None, ..p.props.clone() }).borders;
    let explicit = paras.iter().any(|p| of_style(p).is_some());
    let style_between = paras.iter().any(|p| of_style(p).is_some_and(|b| b.between.is_some()));
    for (((p, now), old), new) in paras.iter_mut().zip(&now).zip(&sides).zip(new) {
        let bare = patch.all != Some(false) || !now.between.is_some_and(|b| b.is_visible());
        if new == *old && bare && (!equal || new == [None; 4]) {
            continue;
        }
        // What is written takes the place of all of a style's borders, so the sides that stay go along.
        let shown = styles.resolve_para(&p.props).borders.unwrap_or_default();
        let own = [shown.top, shown.bottom, shown.left, shown.right];
        let [top, bottom, left, right] = std::array::from_fn(|i| {
            if !patch.moves(i) && new[i] == old[i] {
                return own[i];
            }
            new[i].or_else(|| explicit.then_some(OFF))
        });
        // Not one of the choices: each paragraph keeps its own. Only None takes it off, and Box on
        // several paragraphs gives them the same one: different ones would be separate boxes.
        let one_box = equal && patch.all == Some(true);
        let between = match patch.all {
            Some(false) => style_between.then_some(OFF),
            // Left out, Word would take the style's.
            Some(true) => if one_box { between } else { now.between.filter(Border::is_visible) }.or_else(|| style_between.then_some(OFF)),
            _ => shown.between,
        };
        let inside_v = if one_box { None } else { shown.inside_v };
        let all = Borders { top, left, bottom, right, between, inside_v };
        p.props.borders = if all == Borders::default() { None } else { Some(all) };
    }
}

fn change_words(styles: &StyleSheet, p: &mut Paragraph, w: &Words, patch: &Patch) {
    let style = p.props.style.clone();
    let style = style.as_deref();
    if patch.border() {
        let first = word_boxes(styles, p).into_iter().find(|(r, _)| r.start < w.edge.end && w.edge.start < r.end).map(|(_, b)| b);
        let edit = |c: &mut CharProps| {
            let now = styles.resolve_char(style, c).border;
            let new = match patch.all {
                Some(true) => Some(first.unwrap_or(FIRST)),
                Some(false) => None,
                None => now,
            };
            match new {
                Some(mut b) => {
                    patch.restyle(&mut b);
                    if now != Some(b) {
                        c.border = Some(b);
                    }
                }
                None if now.is_some() => no_box(styles, style, c),
                None => {}
            }
        };
        let _ = p.format(w.edge.start, w.edge.end, &edit);
    }
    if let Some(paint) = patch.background {
        let _ = p.format(w.fill.start, w.fill.end, &|c| {
            no_fill(styles, style, c);
            if let Some(x) = paint.rgb() {
                c.shading = Some(x);
            }
        });
    }
}

/// All of a paragraph's text, and its mark (what is typed into it next).
fn each_char(p: &mut Paragraph, f: impl Fn(&mut CharProps)) {
    let _ = p.format(0, p.len(), &f);
    f(&mut p.mark);
}

/// No box round this text, also when its style draws one.
fn no_box(styles: &StyleSheet, style: Option<&str>, c: &mut CharProps) {
    c.border = None;
    if styles.resolve_char(style, c).border.is_some() {
        c.border = Some(OFF);
    }
}

/// Takes this text's own colour from behind it. A style's shading stays: the document can't say
/// "no shading", and white would cover the paragraph's colour.
fn no_fill(styles: &StyleSheet, style: Option<&str>, c: &mut CharProps) {
    (c.highlight, c.shading) = (None, None);
    if styles.resolve_char(style, c).highlight.is_some() {
        c.highlight = Some(Highlight::None);
    }
}

// ----- The commands -----

const STALE: &str = "The text has changed. Check the preview and save again.";

fn read<T: serde::de::DeserializeOwned>(v: &Value, key: &str) -> Result<Option<T>, CmdError> {
    match v.get(key).filter(|x| !x.is_null()) {
        Some(x) => serde_json::from_value(x.clone()).map(Some).map_err(|e| CmdError::Params(format!("`{key}`: {e}"))),
        None => Ok(None),
    }
}

/// `{"target"?: kind, "patch": Patch, "expect"?: what the window showed}`.
fn apply(s: &mut Session, v: &Value) -> CmdResult {
    let patch: Patch = read(v, "patch")?.unwrap_or_default();
    let all = targets(s);
    let Some(t) = all.list.get(all.pick(read(v, "target")?)) else { return Err(CmdError::Failed("nothing is selected".into())) };
    if v.get("expect").and_then(Value::as_str).is_some_and(|x| x != fingerprint(&s.doc, t)) {
        return Err(CmdError::Failed(STALE.into()));
    }
    let mut paras = paragraphs(&s.doc, t);
    let styles = s.doc.styles.clone();
    change(&styles, &mut paras, t.words.as_ref(), &patch);
    for ((story, path), new) in t.spots.iter().zip(paras) {
        let p = s.doc.para_mut(*story, path)?;
        if *p != new {
            *p = new;
            p.touch();
        }
    }
    wordcraft_engine::cmd::sel_result(s)
}

/// A line under each selected paragraph; a border it has keeps its other sides.
fn horizontal_line(s: &mut Session, _: &Value) -> CmdResult {
    let story = s.sel.focus.story;
    let styles = s.doc.styles.clone();
    for path in wordcraft_engine::cmd::selected_paths(s) {
        let p = s.doc.para_mut(story, &path)?;
        let now = styles.resolve_para(&p.props).borders;
        let line = Border::single(1.5);
        let space = now.and_then(|b| b.bottom).map_or(if now.is_some() { PARA_SPACE[1] } else { line.space }, |b| b.space);
        p.props.borders = Some(Borders { bottom: Some(Border { space, ..line }), ..now.unwrap_or_default() });
        p.touch();
    }
    wordcraft_engine::cmd::sel_result(s)
}

// ----- Page borders -----

/// The section the cursor is in, also from its header, its notes or a text box.
pub fn section_here(s: &mut Session) -> usize {
    let mut at = s.sel.focus.clone();
    // A text box can hang in the header of a page, or in another text box.
    for _ in 0..8 {
        let StoryRef::Part(id) = at.story else { break };
        match s.doc.text_box_anchor(id) {
            Some(outer) => at = outer,
            None => return section_of_part(s, id),
        }
    }
    s.doc.section_index_of(at.path.0.first().copied().unwrap_or(0) as usize)
}

/// The section of a header, footer or note. One header can serve several sections: then the page
/// the cursor was put on says which.
fn section_of_part(s: &mut Session, id: u32) -> usize {
    let hint = s.page_hint;
    let layout = s.layout();
    let shows = |p: &&wordcraft_engine::layout::Page| p.header_story == Some(id) || p.footer_story == Some(id);
    if let Some(p) = layout.pages.get(hint).filter(shows).or_else(|| layout.pages.iter().find(shows)) {
        return p.section;
    }
    for path in s.doc.para_paths(StoryRef::Body) {
        let note = |o: &wordcraft_doc::para::InlineObject| matches!(o, wordcraft_doc::para::InlineObject::NoteRef { id: x, .. } if *x == id);
        if s.doc.para(StoryRef::Body, &path).is_some_and(|p| p.objects.iter().any(note)) {
            return s.doc.section_index_of(path.0.first().copied().unwrap_or(0) as usize);
        }
    }
    wordcraft_engine::cmd::page::section_index_of_focus(s)
}

/// The sections a page border goes to.
pub fn page_sections(s: &mut Session, whole: bool) -> Vec<usize> {
    if whole { (0..s.doc.sections().len()).collect() } else { vec![section_here(s)] }
}

pub fn page_borders(doc: &Document, sections: &[usize]) -> Vec<Option<Borders>> {
    let all = doc.sections();
    sections.iter().filter_map(|i| all.get(*i)).map(|(_, s)| s.page_borders).collect()
}

pub fn page_state(borders: &[Option<Borders>]) -> State {
    let sides: Vec<Sides> = borders.iter().map(|b| visible(&b.unwrap_or_default())).collect();
    State::new(&sides, Seen::Nothing)
}

pub fn change_page(borders: &mut [Option<Borders>], patch: &Patch) {
    if !patch.border() {
        return;
    }
    let sides: Vec<Sides> = borders.iter().map(|b| visible(&b.unwrap_or_default())).collect();
    for (b, new) in borders.iter_mut().zip(new_sides(&sides, &sides, PAGE_SPACE, false, patch)) {
        let [top, bottom, left, right] = new;
        let all = Borders { top, bottom, left, right, ..b.unwrap_or_default() };
        *b = Some(all).filter(Borders::any_visible);
    }
}

pub fn page_fingerprint(borders: &[Option<Borders>]) -> String {
    format!("{borders:?}")
}

/// `{"whole"?: bool, "patch": Patch, "expect"?: what the window showed}`.
fn apply_page(s: &mut Session, v: &Value) -> CmdResult {
    let patch: Patch = read(v, "patch")?.unwrap_or_default();
    let sections = page_sections(s, v.get("whole").and_then(Value::as_bool).unwrap_or(false));
    let mut borders = page_borders(&s.doc, &sections);
    if v.get("expect").and_then(Value::as_str).is_some_and(|x| x != page_fingerprint(&borders)) {
        return Err(CmdError::Failed(STALE.into()));
    }
    change_page(&mut borders, &patch);
    let ends: Vec<usize> = s.doc.sections().iter().map(|(end, _)| *end).collect();
    for (i, new) in sections.iter().zip(borders) {
        if let Some(end) = ends.get(*i) {
            s.doc.section_mut(*end).page_borders = new;
        }
    }
    Ok(json!({ "sections": sections }))
}
