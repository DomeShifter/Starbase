//! Card 568: which headings look different from their style, in what, and making them match. Works on the
//! document alone; the panel (`styles_panel.rs`) shows it.
//!
//! "Different" is a fixed list ([`Prop`]). What isn't on it (page breaks, list numbers, Arabic and Asian
//! fonts, a few words in italics) is neither reported nor touched. A heading is judged by its look before
//! any suggested formatting, and one with such a suggestion is never changed here.

use std::ops::Range;

use wordcraft_doc::para::OBJ;
use wordcraft_doc::props::{LineSpacing, Underline};
use wordcraft_doc::resolve::{ResolvedChar, ResolvedPara};
use wordcraft_doc::styles::PartSet;
use wordcraft_doc::{Align, CharProps, Document, ParaProps, Paragraph, Path, Rgb, Style, StyleKind, StyleSheet, StoryRef, TextColor};

/// The styles the panel is about, as (id, name) in a document of our own. A Word file in another language
/// has the same names, but ids of its own.
pub const HEADINGS: [(&str, &str); 8] = [
    ("Title", "Title"),
    ("Subtitle", "Subtitle"),
    ("Heading1", "Heading 1"),
    ("Heading2", "Heading 2"),
    ("Heading3", "Heading 3"),
    ("Heading4", "Heading 4"),
    ("Heading5", "Heading 5"),
    ("Heading6", "Heading 6"),
];

/// The document's own paragraph style called `name`, else the one with the id `id`.
pub fn style_called<'a>(sheet: &'a StyleSheet, id: &str, name: &str) -> Option<&'a Style> {
    let paragraph = |s: &&Style| s.kind == StyleKind::Paragraph;
    sheet.styles.iter().filter(paragraph).find(|s| s.name.trim().eq_ignore_ascii_case(name)).or_else(|| sheet.get(id).filter(paragraph))
}

/// What is compared, and all that is ever changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Font,
    Size,
    Bold,
    Italic,
    Underline,
    Strike,
    Capitals,
    Colour,
    Highlight,
    Align,
    IndentLeft,
    IndentRight,
    IndentFirst,
    SpaceBefore,
    SpaceAfter,
    Lines,
    Background,
    Border,
}

/// One difference.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    pub prop: Prop,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Fonts(Vec<String>),
    Sizes(Vec<f32>),
    /// On in the heading but not in the style, or the other way round; and whether that is all of it.
    Switch {
        on: bool,
        all: bool,
    },
    /// Both have it, in another kind or colour.
    Another,
    /// The heading's colours, and the style's.
    Colours {
        now: Vec<TextColor>,
        style: TextColor,
        all: bool,
    },
    Align(Align),
    Points(f32),
    Lines(LineSpacing),
}

/// A heading as it was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    pub path: Path,
    /// Its place in [`HEADINGS`].
    pub style: usize,
    pub text: String,
    /// Empty: it looks like its style.
    pub reasons: Vec<Reason>,
    /// The character styles that go when it is made to match.
    pub text_styles: Vec<String>,
    /// Somebody suggested other formatting for it: it is left alone.
    pub waiting: bool,
}

/// What a table style gives the text of one cell.
type CellText = (ParaProps, CharProps);

/// A run of text (never an object, a symbol or a suggested deletion) that is judged.
struct Seen {
    letters: usize,
    /// Letters drawn with the ordinary font, size, bold and italic: not Arabic, Hebrew and the like.
    plain: usize,
    /// And those drawn in the ordinary font: not Chinese and the like, when that has a font of its own.
    faced: usize,
    look: ResolvedChar,
    /// The text of a link, and how it looks by the link's own style.
    link: Option<ResolvedChar>,
}

/// The letters that count for one property.
struct Tally<V> {
    all: usize,
    off: usize,
    /// The different values among them.
    values: Vec<V>,
}

impl<V> Tally<V> {
    fn most(&self) -> bool {
        self.off * 2 > self.all
    }
}

fn tally<V>(seen: &[Seen], count: fn(&Seen) -> usize, value: impl Fn(&ResolvedChar) -> V, base: &V, same: fn(&V, &V) -> bool) -> Tally<V> {
    let mut t = Tally { all: 0, off: 0, values: Vec::new() };
    for s in seen {
        let (n, v) = (count(s), value(&s.look));
        let differs = !same(&v, base);
        // What a link's own style makes different is the link's look, not a change by hand.
        if n == 0 || (differs && s.link.as_ref().is_some_and(|l| same(&v, &value(l)))) {
            continue;
        }
        t.all += n;
        t.off += if differs { n } else { 0 };
        if !t.values.iter().any(|x| same(x, &v)) {
            t.values.push(v);
        }
    }
    t
}

fn equal<V: PartialEq>(a: &V, b: &V) -> bool {
    a == b
}

fn near(a: &f32, b: &f32) -> bool {
    (a - b).abs() < 0.05
}

/// Automatic is drawn black on paper.
fn same_colour(a: &TextColor, b: &TextColor) -> bool {
    let rgb = |c: &TextColor| match c {
        TextColor::Auto => Rgb(0, 0, 0),
        TextColor::Rgb(c) => *c,
    };
    rgb(a) == rgb(b)
}

fn behind(c: &ResolvedChar) -> Option<Rgb> {
    c.highlight.or(c.shading)
}

fn capitals(c: &ResolvedChar) -> u8 {
    if c.caps { 2 } else { u8::from(c.small_caps) }
}

const SIMPLE_LINK_STYLES: [&str; 2] = ["Hyperlink", "FollowedHyperlink"];

fn is_link(c: &CharProps) -> bool {
    c.link.is_some() || c.style.as_deref().is_some_and(|s| SIMPLE_LINK_STYLES.contains(&s))
}

/// The run's properties before a suggested change of them.
fn before_suggestion(c: &CharProps) -> CharProps {
    match &c.fmt_change {
        Some(f) => CharProps { link: c.link.clone(), ins: c.ins, del: c.del, fmt_change: None, ..f.old.clone() },
        None => c.clone(),
    }
}

/// Text a match may change: no objects (pictures, note numbers, fields), no symbol characters.
fn text_pieces(p: &Paragraph) -> Vec<(Range<usize>, CharProps)> {
    let mut out = Vec::new();
    for (r, c) in p.run_ranges().filter(|(_, c)| c.sym_font.is_none()) {
        let mut from = r.start;
        for (i, _) in p.text.get(r.clone()).unwrap_or_default().match_indices(OBJ) {
            let at = r.start + i;
            out.push((from..at, c.clone()));
            from = at + OBJ.len_utf8();
        }
        out.push((from..r.end, c.clone()));
    }
    out.retain(|(r, _)| !r.is_empty());
    out
}

/// The text formatting `c` without the properties in `drop`, with their Arabic and Asian twins.
fn without(c: &CharProps, drop: &[Prop]) -> CharProps {
    let (mut c, link) = (c.clone(), is_link(c));
    for p in drop {
        match p {
            Prop::Font => (c.font, c.font_cs, c.font_ea) = (None, None, None),
            Prop::Size => (c.size, c.size_cs) = (None, None),
            Prop::Bold => (c.bold, c.bold_cs) = (None, None),
            Prop::Italic => (c.italic, c.italic_cs) = (None, None),
            // The colour and the line of a link are how it is known as one.
            Prop::Underline if !link => (c.underline, c.underline_color) = (None, None),
            Prop::Colour if !link => c.color = None,
            Prop::Strike => (c.strike, c.double_strike) = (None, None),
            Prop::Capitals => (c.caps, c.small_caps) = (None, None),
            Prop::Highlight => (c.highlight, c.shading) = (None, None),
            _ => {}
        }
    }
    c
}

/// The paragraph formatting without the properties in `drop`. The indents in characters and the automatic
/// spacing win over the plain values, so they go along.
fn without_para(p: &ParaProps, drop: &[Prop]) -> ParaProps {
    let mut p = p.clone();
    for d in drop {
        match d {
            Prop::Align => p.align = None,
            Prop::IndentLeft => (p.indent_left, p.indent_left_chars) = (None, None),
            Prop::IndentRight => (p.indent_right, p.indent_right_chars) = (None, None),
            Prop::IndentFirst => (p.indent_first, p.indent_first_chars) = (None, None),
            Prop::SpaceBefore => (p.space_before, p.space_before_auto) = (None, None),
            Prop::SpaceAfter => (p.space_after, p.space_after_auto) = (None, None),
            Prop::Lines => p.line_spacing = None,
            Prop::Background => p.shading = None,
            Prop::Border => p.borders = None,
            _ => {}
        }
    }
    p
}

/// Whether two looks differ in one of `props`.
fn differ(a: &ResolvedChar, b: &ResolvedChar, props: &[Prop]) -> bool {
    props.iter().any(|p| match p {
        Prop::Font => !a.font.eq_ignore_ascii_case(&b.font),
        Prop::Size => !near(&a.size, &b.size),
        Prop::Bold => a.bold != b.bold,
        Prop::Italic => a.italic != b.italic,
        Prop::Underline => a.underline != b.underline,
        Prop::Strike => (a.strike || a.double_strike) != (b.strike || b.double_strike),
        Prop::Capitals => capitals(a) != capitals(b),
        Prop::Colour => !same_colour(&a.color, &b.color),
        Prop::Highlight => behind(a) != behind(b),
        _ => false,
    })
}

fn letter_reasons(seen: &[Seen], base: &ResolvedChar) -> Vec<Reason> {
    let mut out = Vec::new();
    let mut add = |prop, what| out.push(Reason { prop, what });
    let not_link = |s: &Seen| if s.link.is_some() { 0 } else { s.letters };

    let fonts = tally(seen, |s| s.faced, |c| c.font.clone(), &base.font, |a, b| a.eq_ignore_ascii_case(b));
    if fonts.off > 0 {
        add(Prop::Font, What::Fonts(fonts.values));
    }
    let mut sizes = tally(seen, |s| s.plain, |c| c.size, &base.size, near);
    if sizes.off > 0 {
        sizes.values.sort_by(f32::total_cmp);
        add(Prop::Size, What::Sizes(sizes.values));
    }
    let mut switch = |prop, count, value: fn(&ResolvedChar) -> bool| {
        let t = tally(seen, count, value, &value(base), equal);
        if t.most() {
            add(prop, What::Switch { on: !value(base), all: t.off == t.all });
        }
    };
    switch(Prop::Bold, |s| s.plain, |c| c.bold);
    switch(Prop::Italic, |s| s.plain, |c| c.italic);
    switch(Prop::Strike, |s| s.letters, |c| c.strike || c.double_strike);

    let lines = tally(seen, not_link, |c| c.underline, &base.underline, equal);
    if lines.most() {
        let all = lines.off == lines.all;
        let (some, none) = (base.underline != Underline::None, lines.values.contains(&Underline::None));
        add(Prop::Underline, if some && !none { What::Another } else { What::Switch { on: !some, all } });
    }
    let caps = tally(seen, |s| s.letters, capitals, &capitals(base), equal);
    if caps.most() {
        let all = caps.off == caps.all;
        let (some, none) = (capitals(base) != 0, caps.values.contains(&0));
        add(Prop::Capitals, if some && !none { What::Another } else { What::Switch { on: !some, all } });
    }
    let colours = tally(seen, not_link, |c| c.color, &base.color, same_colour);
    if colours.most() {
        let now = colours.values.into_iter().filter(|c| !same_colour(c, &base.color)).collect();
        add(Prop::Colour, What::Colours { now, style: base.color, all: colours.off == colours.all });
    }
    let marked = tally(seen, |s| s.letters, behind, &behind(base), equal);
    if marked.most() {
        let all = marked.off == marked.all;
        let (some, none) = (behind(base).is_some(), marked.values.contains(&None));
        add(Prop::Highlight, if some && !none { What::Another } else { What::Switch { on: !some, all } });
    }
    out
}

fn para_reasons(now: &ResolvedPara, base: &ResolvedPara) -> Vec<Reason> {
    let mut out = Vec::new();
    let mut add = |prop, what| out.push(Reason { prop, what });
    if now.align != base.align {
        // Left and right are where the text starts and ends: a heading that reads right to left has them swapped.
        let seen = match (now.align, now.bidi) {
            (Align::Left, true) => Align::Right,
            (Align::Right, true) => Align::Left,
            (a, _) => a,
        };
        add(Prop::Align, What::Align(seen));
    }
    let points = [
        (Prop::IndentLeft, now.indent_left, base.indent_left),
        (Prop::IndentRight, now.indent_right, base.indent_right),
        (Prop::IndentFirst, now.indent_first, base.indent_first),
        (Prop::SpaceBefore, now.space_before, base.space_before),
        (Prop::SpaceAfter, now.space_after, base.space_after),
    ];
    for (prop, a, b) in points {
        // A numbered heading's indents are its list's.
        let of_list = matches!(prop, Prop::IndentLeft | Prop::IndentRight | Prop::IndentFirst) && now.numbering.is_some();
        if !of_list && !near(&a, &b) {
            add(prop, What::Points(a));
        }
    }
    let same_lines = match (now.line_spacing, base.line_spacing) {
        (LineSpacing::Multiple(a), LineSpacing::Multiple(b)) => (a - b).abs() < 0.005,
        (a, b) => a == b,
    };
    if !same_lines {
        add(Prop::Lines, What::Lines(now.line_spacing));
    }
    let mut thing = |prop, differs: bool, now: bool, base: bool| {
        if differs {
            add(prop, if now && base { What::Another } else { What::Switch { on: now, all: true } });
        }
    };
    thing(Prop::Background, now.shading != base.shading, now.shading.is_some(), base.shading.is_some());
    thing(Prop::Border, now.borders != base.borders, now.borders.is_some(), base.borders.is_some());
    out
}

/// Reads the headings of one document.
pub struct Judge<'a> {
    doc: &'a Document,
    /// The ids of [`HEADINGS`] in this document.
    ids: Vec<Option<String>>,
    /// The table last looked at: where, its style, its columns.
    table: Option<(Path, Option<wordcraft_doc::styles::TableStyleProps>, usize)>,
}

impl<'a> Judge<'a> {
    pub fn new(doc: &'a Document) -> Judge<'a> {
        let ids = HEADINGS.iter().map(|(id, name)| style_called(&doc.styles, id, name).map(|s| s.id.clone())).collect();
        Judge { doc, ids, table: None }
    }

    /// What the style of the table around `path` gives its cell, as the page is drawn.
    fn cell_text(&mut self, path: &Path) -> Option<CellText> {
        let (at, cell) = path.0.split_at_checked(path.0.len().checked_sub(3)?)?;
        let (&row, &col) = (cell.first()?, cell.get(1)?);
        let at = Path(at.to_vec());
        let t = self.doc.table(StoryRef::Body, &at)?;
        if self.table.as_ref().is_none_or(|(p, ..)| *p != at) {
            let style = t.props.style.as_deref().and_then(|id| self.doc.styles.table_style(id));
            self.table = Some((at, style, t.cols()));
        }
        let (_, style, cols) = self.table.as_ref()?;
        let st = style.as_ref()?;
        let r = t.rows.get(row as usize)?;
        let before: usize = r.cells.iter().take(col as usize).map(wordcraft_doc::Cell::span).sum();
        let span = r.cells.get(col as usize)?.span();
        let bands = (st.parts.band_size.unwrap_or(0), st.parts.col_band_size.unwrap_or(0));
        let parts = PartSet::of_cell(&t.props.look, bands, (row as usize, t.rows.len()), (r.first_grid() + before, span, *cols));
        let (mut para, mut chr) = (st.para.clone(), CharProps::default());
        for part in parts.iter() {
            let f = st.part(part);
            chr.overlay(&f.chr);
            para.align = f.align.or(para.align);
        }
        Some((para, chr))
    }

    /// The heading at `path`; `None` for anything else, and for one without a letter.
    pub fn at(&mut self, path: &Path) -> Option<Judged> {
        let p = self.doc.para(StoryRef::Body, path)?;
        let props = p.props.fmt_change.as_ref().map_or(&p.props, |f| &f.old);
        let id = props.style.as_deref()?;
        let style = self.ids.iter().position(|i| i.as_deref() == Some(id))?;
        let cell = self.cell_text(path);
        let (table_para, table_chr) = (cell.as_ref().map(|c| &c.0), cell.as_ref().map(|c| &c.1));
        let sheet = &self.doc.styles;
        let look = |c: &CharProps| sheet.resolve_char_in(Some(id), table_chr, c);
        let base = look(&CharProps::default());

        let pieces: Vec<(Range<usize>, CharProps)> = text_pieces(p).into_iter().map(|(r, c)| (r, before_suggestion(&c))).collect();
        let mut seen = Vec::new();
        for (r, c) in pieces.iter().filter(|(_, c)| c.del.is_none()) {
            let l = look(c);
            let text = p.text.get(r.clone()).unwrap_or_default();
            let (mut letters, mut plain, mut faced) = (0, 0, 0);
            for ch in text.chars().filter(|ch| !ch.is_whitespace() && !ch.is_control()) {
                let complex = l.uses_complex(ch);
                letters += 1;
                plain += usize::from(!complex);
                faced += usize::from(!complex && (l.font_ea.is_none() || (ch as u32) < 0x2E80));
            }
            if letters > 0 && !l.hidden {
                let link = is_link(c).then(|| look(&CharProps { style: c.style.clone(), ..Default::default() }));
                seen.push(Seen { letters, plain, faced, look: l, link });
            }
        }
        if seen.is_empty() {
            return None;
        }
        let mut reasons = letter_reasons(&seen, &base);
        let own = ParaProps { style: props.style.clone(), ..Default::default() };
        reasons.extend(para_reasons(&sheet.resolve_para_in(props, table_para), &sheet.resolve_para_in(&own, table_para)));
        let drop: Vec<Prop> = reasons.iter().map(|r| r.prop).collect();
        let mut text_styles: Vec<String> = Vec::new();
        for (_, c) in pieces.iter().filter(|(_, c)| !is_link(c)) {
            let Some(s) = c.style.as_ref().filter(|s| !text_styles.contains(s)) else { continue };
            let left = look(&without(c, &drop));
            // Hidden text stays hidden.
            if !left.hidden && differ(&left, &base, &drop) {
                text_styles.push(s.clone());
            }
        }
        let waiting = p.props.fmt_change.is_some() || p.mark.fmt_change.is_some() || p.run_ranges().any(|(_, c)| c.fmt_change.is_some());
        let text = p.final_text().split_whitespace().collect::<Vec<_>>().join(" ");
        Some(Judged { path: path.clone(), style, text, reasons, text_styles, waiting })
    }

    /// How text of the style with this place in [`HEADINGS`] looks outside a table.
    pub fn style_look(&self, style: usize) -> Option<ResolvedChar> {
        let id = self.ids.get(style)?.as_deref()?;
        Some(self.doc.styles.resolve_char(Some(id), &CharProps::default()))
    }
}

/// What was found in a whole document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The headings that differ, in the order of the document.
    pub rows: Vec<Judged>,
    /// How many headings of each style there are.
    pub used: [usize; HEADINGS.len()],
}

impl Found {
    pub fn headings(&self) -> usize {
        self.used.iter().sum()
    }
}

/// Goes through a document a little at a time.
pub struct Counter {
    paths: std::vec::IntoIter<Path>,
    found: Found,
}

impl Counter {
    pub fn new(doc: &Document) -> Counter {
        Counter { paths: doc.para_paths(StoryRef::Body).into_iter(), found: Found::default() }
    }

    /// Goes on while `more` says so. The document must be the one it was made for. What was found, at the end.
    pub fn step(&mut self, doc: &Document, more: &mut dyn FnMut() -> bool) -> Option<Found> {
        let mut judge = Judge::new(doc);
        while more() {
            // A few paragraphs for each look at the clock: most are plain text.
            for _ in 0..16 {
                let Some(path) = self.paths.next() else { return Some(std::mem::take(&mut self.found)) };
                let Some(j) = judge.at(&path) else { continue };
                if let Some(n) = self.found.used.get_mut(j.style) {
                    *n += 1;
                }
                if !j.reasons.is_empty() {
                    self.found.rows.push(j);
                }
            }
        }
        None
    }
}

pub fn count_all(doc: &Document) -> Found {
    Counter::new(doc).step(doc, &mut || true).unwrap_or_default()
}

/// Makes the headings `rows` look like their style, all of them or, when one is no longer what was shown,
/// none. True when they were changed.
pub fn make_match(doc: &mut Document, rows: &[Judged]) -> bool {
    let mut judge = Judge::new(doc);
    if rows.is_empty() || rows.iter().any(|r| r.waiting || r.reasons.is_empty() || judge.at(&r.path).as_ref() != Some(r)) {
        return false;
    }
    for row in rows {
        let drop: Vec<Prop> = row.reasons.iter().map(|r| r.prop).collect();
        let Ok(p) = doc.para_mut(StoryRef::Body, &row.path) else { continue };
        let clean = |c: &CharProps| {
            let mut c = without(c, &drop);
            if !is_link(&c) && c.style.as_ref().is_some_and(|s| row.text_styles.contains(s)) {
                c.style = None;
            }
            c
        };
        for (r, _) in text_pieces(p) {
            // The pieces are whole parts of the text as it stands: this can't be refused.
            let _ = p.format(r.start, r.end, &|c| *c = clean(c));
        }
        p.mark = clean(&p.mark);
        p.props = without_para(&p.props, &drop);
        p.touch();
    }
    true
}
