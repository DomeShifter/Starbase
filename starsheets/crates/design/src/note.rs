//! Card notes (card #171): a note's Markdown held as blocks of styled runs, written back as Markdown.
//!
//! No egui here: the note editor and the board face draw from this model.
//!
//! **The dialect** (lead decision, spec v2): one line = one line (a single Enter is a new line, so old
//! plain-text notes look the same); `#` needs a space; no setext headings (`---` under text is a rule);
//! no indented code (fenced only); no intraword `_` emphasis (CommonMark already leaves `snake_case`
//! alone); `- [ ]` tick lists; bare http/https/mailto addresses become links; only those three kinds of
//! link are clickable ([`safe_link`]); HTML is never run and images are never fetched (both become
//! [`Kind::Kept`] blocks, shown as text).
//!
//! **Byte for byte.** Every block remembers the exact text it was read from. A block nobody touched is
//! written back from that text, so opening and saving a card changes nothing, and two people's edits can
//! be combined line by line (card #172). Only blocks changed through [`Note::edit`] (or new ones) are
//! written by our own Markdown writer.
//!
//! The block structure is our own line scanner (that is what makes the dialect rules above exact);
//! pulldown-cmark parses the inline text of each line (bold, italic, strikethrough, code, links).

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

/// Links open only when they are web or mail links (shared with Drive's file preview).
pub fn safe_link(url: &str) -> bool {
    let u = url.trim_start().to_ascii_lowercase();
    u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:")
}

/// Inline look of a run of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
}

/// Where a run links to. `bare` = the address was typed as plain text (or `<…>`), not `[text](url)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Link {
    pub url: String,
    pub bare: bool,
}

/// A piece of text with one look. `text` may hold `\n` (a new line inside the block).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub style: Style,
    pub link: Option<Link>,
}

impl Run {
    pub fn plain(text: impl Into<String>) -> Self {
        Run { text: text.into(), style: Style::default(), link: None }
    }
}

/// What kind of block. List items carry their own indent (spaces) so nesting survives a rewrite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Paragraph,
    /// Level 1..=6 (the editor offers 1-3).
    Heading(u8),
    Bullet {
        indent: usize,
        marker: char,
    },
    /// Keeps its own number (a list may start at 4).
    Numbered {
        indent: usize,
        number: u64,
    },
    Tick {
        indent: usize,
        marker: char,
        done: bool,
    },
    Quote,
    /// Fenced code: the fence as typed (```` ``` ```` or `~~~`) and the info string. Text = the one run.
    Code {
        fence: String,
        info: String,
    },
    Rule,
    Blank,
    /// Tables, HTML, images, anything else: shown as text, kept byte for byte, deletable as a unit.
    Kept,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: Kind,
    pub runs: Vec<Run>,
    /// The exact source text (line ends included) while nobody has changed the block.
    raw: Option<String>,
}

impl Block {
    /// A new (never stored) block: written by the Markdown writer.
    pub fn new(kind: Kind, runs: Vec<Run>) -> Self {
        Block { kind, runs, raw: None }
    }
    /// The source text this block was read from, while untouched.
    pub fn raw(&self) -> Option<&str> {
        self.raw.as_deref()
    }
    /// The block's text with all formatting removed.
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

/// A whole card note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    blocks: Vec<Block>,
    newline_at_end: bool,
}

impl Note {
    pub fn parse(src: &str) -> Self {
        Note { blocks: scan(src), newline_at_end: src.ends_with('\n') }
    }
    /// A note made of these blocks (a copied or pasted piece).
    pub fn from_blocks(blocks: Vec<Block>) -> Self {
        Note { blocks, newline_at_end: false }
    }
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }
    /// Change block `i`: from now on it is written by our writer (every other block keeps its bytes).
    pub fn edit(&mut self, i: usize) -> &mut Block {
        let b = &mut self.blocks[i];
        b.raw = None;
        b
    }
    pub fn insert(&mut self, i: usize, block: Block) {
        self.blocks.insert(i, Block { raw: None, ..block });
    }
    pub fn remove(&mut self, i: usize) -> Block {
        self.blocks.remove(i)
    }
    /// The note as Markdown: untouched blocks byte for byte, changed ones from the writer.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let last = self.blocks.len().saturating_sub(1);
        for (i, b) in self.blocks.iter().enumerate() {
            match &b.raw {
                Some(raw) => out.push_str(raw),
                None => {
                    out.push_str(&write_block(b));
                    if i < last || self.newline_at_end {
                        out.push('\n');
                    }
                }
            }
            if i < last && !out.ends_with('\n') {
                out.push('\n');
            }
        }
        out
    }
    /// Up to `max` lines of plain text (no marks) for the board card face: blank lines and rules skipped,
    /// list items keep a •, number or ☐/☑ in front.
    pub fn plain_lines(&self, max: usize) -> Vec<String> {
        let mut out = Vec::new();
        for b in &self.blocks {
            let prefix = match &b.kind {
                Kind::Blank | Kind::Rule => continue,
                Kind::Bullet { .. } => "• ".to_string(),
                Kind::Numbered { number, .. } => format!("{number}. "),
                Kind::Tick { done, .. } => (if *done { "☑ " } else { "☐ " }).to_string(),
                _ => String::new(),
            };
            for (n, line) in b.text().lines().enumerate() {
                let line = line.trim_end();
                if line.trim().is_empty() {
                    continue;
                }
                if out.len() == max {
                    return out;
                }
                out.push(if n == 0 { format!("{prefix}{}", line.trim_start()) } else { line.trim_start().to_string() });
            }
        }
        out
    }
}

/// Plain-text preview of a stored note: its first `max_lines` lines with formatting removed.
pub fn preview(src: &str, max_lines: usize) -> String {
    Note::parse(src).plain_lines(max_lines).join("\n")
}

// ---------------------------------------------------------------- line scanner

fn strip_eol(line: &str) -> &str {
    let l = line.strip_suffix('\n').unwrap_or(line);
    l.strip_suffix('\r').unwrap_or(l)
}

/// Leading whitespace as (columns, bytes); a tab counts 4.
fn indent(l: &str) -> (usize, usize) {
    let mut cols = 0;
    for (i, c) in l.char_indices() {
        match c {
            ' ' => cols += 1,
            '\t' => cols += 4,
            _ => return (cols, i),
        }
    }
    (cols, l.len())
}

fn is_rule(l: &str) -> bool {
    let t = l.trim();
    let Some(c) = t.chars().next() else { return false };
    matches!(c, '-' | '*' | '_')
        && indent(l).0 <= 3
        && t.chars().all(|x| x == c || x == ' ' || x == '\t')
        && t.chars().filter(|&x| x == c).count() >= 3
}

/// A fence line: (fence char, length, info).
fn fence(l: &str) -> Option<(char, usize, &str)> {
    let (cols, b) = indent(l);
    let t = &l[b..];
    let c = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = t.chars().take_while(|&x| x == c).count();
    let info = t[n..].trim();
    (cols <= 3 && n >= 3 && !(c == '`' && info.contains('`'))).then_some((c, n, info))
}

fn heading(l: &str) -> Option<(u8, &str)> {
    let (cols, b) = indent(l);
    let t = &l[b..];
    let n = t.chars().take_while(|&c| c == '#').count();
    let rest = &t[n..];
    if cols > 3 || !(1..=6).contains(&n) || !rest.starts_with([' ', '\t']) {
        return None;
    }
    let mut c = rest.trim();
    // Optional closing #s ("# Title #").
    let body = c.trim_end_matches('#');
    if body.len() < c.len() && (body.is_empty() || body.ends_with([' ', '\t'])) {
        c = body.trim_end();
    }
    Some((n as u8, c))
}

struct Item<'a> {
    kind: Kind,
    /// Column where continuation lines must start.
    content_col: usize,
    content: &'a str,
}

fn item(l: &str) -> Option<Item<'_>> {
    let (cols, b) = indent(l);
    let t = &l[b..];
    let first = t.chars().next()?;
    let (mut kind, mlen) = if matches!(first, '-' | '*' | '+') {
        (Kind::Bullet { indent: cols, marker: first }, 1)
    } else {
        let d = t.chars().take_while(char::is_ascii_digit).count();
        if !(1..=9).contains(&d) || !t[d..].starts_with('.') {
            return None;
        }
        (Kind::Numbered { indent: cols, number: t[..d].parse().ok()? }, d + 1)
    };
    let rest = &t[mlen..];
    if !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let mut content = rest.strip_prefix([' ', '\t']).unwrap_or(rest);
    let mut content_col = cols + mlen + 1;
    if let Kind::Bullet { marker, .. } = kind {
        let tick = content.get(..3).and_then(|m| match m {
            "[ ]" => Some(false),
            "[x]" | "[X]" => Some(true),
            _ => None,
        });
        if let Some(done) = tick
            && (content.len() == 3 || content[3..].starts_with([' ', '\t']))
        {
            kind = Kind::Tick { indent: cols, marker, done };
            content = content[3..].strip_prefix([' ', '\t']).unwrap_or(&content[3..]);
            content_col += 4;
        }
    }
    Some(Item { kind, content_col, content })
}

fn quote(l: &str) -> Option<&str> {
    let (cols, b) = indent(l);
    let rest = l[b..].strip_prefix('>')?;
    (cols <= 3).then(|| rest.strip_prefix(' ').unwrap_or(rest))
}

fn html_start(l: &str) -> bool {
    let (cols, b) = indent(l);
    let mut c = l[b..].chars();
    cols <= 3 && c.next() == Some('<') && c.next().is_some_and(|x| x.is_ascii_alphabetic() || x == '/' || x == '!')
}

fn table_delim(l: &str) -> bool {
    let t = l.trim();
    t.contains('-') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// Does this line start a block of its own (anything but paragraph text)?
fn starts_block(l: &str) -> bool {
    l.trim().is_empty() || fence(l).is_some() || is_rule(l) || heading(l).is_some() || item(l).is_some() || quote(l).is_some() || html_start(l)
}

fn scan(src: &str) -> Vec<Block> {
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let start = i;
        let l = strip_eol(lines[i]);
        i += 1;
        // (kind, content lines for inline parsing, or None = take the text as is)
        let (kind, content): (Kind, Option<Vec<String>>) = if l.trim().is_empty() {
            (Kind::Blank, Some(vec![]))
        } else if let Some((c, n, info)) = fence(l) {
            let mut body = Vec::new();
            while i < lines.len() {
                let x = strip_eol(lines[i]);
                i += 1;
                if fence(x).is_some_and(|(c2, n2, info2)| c2 == c && n2 >= n && info2.is_empty()) {
                    break;
                }
                body.push(x);
            }
            let fence_str: String = std::iter::repeat_n(c, n).collect();
            (Kind::Code { fence: fence_str, info: info.to_string() }, Some(vec![body.join("\n")]))
        } else if is_rule(l) {
            (Kind::Rule, Some(vec![]))
        } else if let Some((level, c)) = heading(l) {
            (Kind::Heading(level), Some(vec![c.to_string()]))
        } else if let Some(it) = item(l) {
            let mut content = vec![it.content.to_string()];
            while i < lines.len() {
                let x = strip_eol(lines[i]);
                if starts_block(x) || indent(x).0 < it.content_col {
                    break;
                }
                content.push(x.trim_start().to_string());
                i += 1;
            }
            (it.kind, Some(content))
        } else if let Some(q) = quote(l) {
            let mut content = vec![q.to_string()];
            while let Some(q) = lines.get(i).and_then(|x| quote(strip_eol(x))) {
                content.push(q.to_string());
                i += 1;
            }
            (Kind::Quote, Some(content))
        } else if html_start(l) {
            while i < lines.len() && !strip_eol(lines[i]).trim().is_empty() {
                i += 1;
            }
            (Kind::Kept, None)
        } else if l.trim_start().starts_with('|') && lines.get(i).is_some_and(|x| table_delim(strip_eol(x))) {
            while i < lines.len() && strip_eol(lines[i]).trim_start().starts_with('|') {
                i += 1;
            }
            (Kind::Kept, None)
        } else {
            let mut content = vec![l.to_string()];
            while i < lines.len() && !starts_block(strip_eol(lines[i])) {
                content.push(strip_eol(lines[i]).to_string());
                i += 1;
            }
            (Kind::Paragraph, Some(content))
        };
        let raw: String = lines[start..i].concat();
        let text = || lines[start..i].iter().map(|x| strip_eol(x)).collect::<Vec<_>>().join("\n");
        let block = match (kind, content) {
            (k @ Kind::Code { .. }, Some(c)) => Block { kind: k, runs: vec![Run::plain(c.concat())], raw: Some(raw) },
            (Kind::Kept, _) => Block { kind: Kind::Kept, runs: vec![Run::plain(text())], raw: Some(raw) },
            (k, Some(c)) => match inline_lines(&c, k == Kind::Paragraph) {
                Some(runs) => Block { kind: k, runs, raw: Some(raw) },
                None => Block { kind: Kind::Kept, runs: vec![Run::plain(text())], raw: Some(raw) },
            },
            (k, None) => Block { kind: k, runs: vec![], raw: Some(raw) },
        };
        blocks.push(block);
    }
    blocks
}

// ---------------------------------------------------------------- inline text

/// Inline-parse each line; lines are joined with `\n`. Paragraph lines keep their leading spaces.
fn inline_lines(lines: &[String], keep_indent: bool) -> Option<Vec<Run>> {
    let mut runs = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        if n > 0 {
            push(&mut runs, Run::plain("\n"));
        }
        let (_, b) = indent(line);
        if keep_indent && b > 0 {
            push(&mut runs, Run::plain(&line[..b]));
        }
        for r in inline(&line[b..])? {
            push(&mut runs, r);
        }
    }
    Some(runs)
}

/// Add a run, merging it into the previous one when they look the same.
fn push(runs: &mut Vec<Run>, r: Run) {
    if r.text.is_empty() {
        return;
    }
    match runs.last_mut() {
        Some(last) if last.style == r.style && last.link == r.link && !matches!(&r.link, Some(l) if l.bare) => last.text.push_str(&r.text),
        _ => runs.push(r),
    }
}

/// Backslash-escape what pulldown-cmark would read as the start of a block, so a line of text (or the
/// content of a heading/list item/quote) is only ever inline text.
fn guard(line: &str) -> String {
    let (_, b) = indent(line);
    let (lead, t) = line.split_at(b);
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let spaced = |rest: &str| rest.is_empty() || rest.starts_with([' ', '\t']);
    let esc_at = if t.starts_with(['#', '>', '|'])
        || (t.starts_with(['-', '+', '*']) && spaced(&t[1..]))
        || is_rule(t)
        || t.starts_with("```")
        || t.starts_with("~~~")
        || (t.starts_with('[') && t.find("]:").is_some_and(|e| !t[..e].contains(']')))
    {
        Some(0)
    } else if digits > 0 && t[digits..].starts_with(['.', ')']) && spaced(&t[digits + 1..]) {
        Some(digits)
    } else {
        None
    };
    match esc_at {
        Some(at) => format!("{lead}{}\\{}", &t[..at], &t[at..]),
        None => line.to_string(),
    }
}

fn inline(line: &str) -> Option<Vec<Run>> {
    let src = guard(line);
    let mut out = Vec::new();
    let (mut bold, mut italic, mut strike) = (0u32, 0u32, 0u32);
    let mut link: Option<Link> = None;
    for ev in Parser::new_ext(&src, Options::ENABLE_STRIKETHROUGH) {
        let style = Style { bold: bold > 0, italic: italic > 0, strike: strike > 0, code: false };
        match ev {
            Event::Start(Tag::Paragraph | Tag::HtmlBlock) | Event::End(TagEnd::Paragraph | TagEnd::HtmlBlock) => {}
            Event::Start(Tag::Strong) => bold += 1,
            Event::End(TagEnd::Strong) => bold = bold.saturating_sub(1),
            Event::Start(Tag::Emphasis) => italic += 1,
            Event::End(TagEnd::Emphasis) => italic = italic.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => strike += 1,
            Event::End(TagEnd::Strikethrough) => strike = strike.saturating_sub(1),
            Event::Start(Tag::Link { link_type, dest_url, .. }) => {
                if link.is_some() {
                    return None;
                }
                let mut url = dest_url.to_string();
                if link_type == LinkType::Email && !url.to_ascii_lowercase().starts_with("mailto:") {
                    url = format!("mailto:{url}");
                }
                link = Some(Link { url, bare: link_type == LinkType::Autolink });
            }
            Event::End(TagEnd::Link) => link = None,
            Event::Text(t) => push(&mut out, Run { text: t.to_string(), style, link: link.clone() }),
            Event::Html(t) | Event::InlineHtml(t) => push(&mut out, Run { text: t.trim_end_matches('\n').to_string(), style, link: link.clone() }),
            Event::Code(t) => push(&mut out, Run { text: t.to_string(), style: Style { code: true, ..style }, link: link.clone() }),
            Event::SoftBreak | Event::HardBreak => push(&mut out, Run { text: " ".into(), style, link: link.clone() }),
            _ => return None,
        }
    }
    // Linkify after merging: pulldown-cmark splits one address into several text events at escapes and `_`.
    let mut linked = Vec::with_capacity(out.len());
    for r in out {
        if r.link.is_some() || r.style.code {
            push(&mut linked, r);
            continue;
        }
        let mut rest = r.text.as_str();
        while let Some((s, e)) = find_url(rest) {
            push(&mut linked, Run { text: rest[..s].to_string(), style: r.style, link: None });
            let url = &rest[s..e];
            push(&mut linked, Run { text: url.to_string(), style: r.style, link: Some(Link { url: url.to_string(), bare: true }) });
            rest = &rest[e..];
        }
        push(&mut linked, Run { text: rest.to_string(), style: r.style, link: None });
    }
    // pulldown-cmark drops a line's trailing spaces; they are typed text (card 171: a note ending in a
    // space must reopen exactly as typed), so they come back as plain text.
    let trail = line.len() - line.trim_end_matches([' ', '\t']).len();
    let have = linked.last().map_or(0, |r| r.text.len() - r.text.trim_end_matches([' ', '\t']).len());
    if trail > have && !line.trim().is_empty() {
        push(&mut linked, Run::plain(&line[line.len() - (trail - have)..]));
    }
    Some(linked)
}

/// The first bare http/https/mailto address in `t` as a byte range, trailing punctuation trimmed.
pub fn find_url(t: &str) -> Option<(usize, usize)> {
    let lower = t.to_ascii_lowercase();
    let mut from = 0;
    while from < t.len() {
        let s = ["https://", "http://", "mailto:"].iter().filter_map(|p| lower[from..].find(p).map(|i| (from + i, p.len()))).min()?;
        let (start, plen) = s;
        let boundary = t[..start].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let mut end = t[start..].find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"')).map_or(t.len(), |e| start + e);
        loop {
            let u = &t[start..end];
            let Some(last) = u.chars().next_back() else { break };
            let unbalanced = last == ')' && u.matches('(').count() < u.matches(')').count();
            if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | '~') || unbalanced {
                end -= last.len_utf8();
            } else {
                break;
            }
        }
        if boundary && end > start + plen {
            return Some((start, end));
        }
        from = start + plen;
    }
    None
}

// ---------------------------------------------------------------- writer

fn write_block(b: &Block) -> String {
    let lines = split_lines(&b.runs);
    let body = |n: usize| lines.get(n).map(|l| write_line(l)).unwrap_or_default();
    let item = |head: String, col: usize| {
        let mut s = head;
        let first = body(0);
        if !first.is_empty() {
            s.push(' ');
            s.push_str(&guard(&first));
        }
        for n in 1..lines.len() {
            s.push('\n');
            s.push_str(&" ".repeat(col));
            s.push_str(&guard(&body(n)));
        }
        s
    };
    match &b.kind {
        Kind::Blank => String::new(),
        Kind::Rule => "---".into(),
        Kind::Kept => b.text(),
        Kind::Code { fence, info } => {
            let text = b.text();
            if text.is_empty() { format!("{fence}{info}\n{fence}") } else { format!("{fence}{info}\n{text}\n{fence}") }
        }
        Kind::Heading(level) => {
            let one: Vec<Run> = b.runs.iter().map(|r| Run { text: r.text.replace('\n', " "), ..r.clone() }).collect();
            format!("{} {}", "#".repeat(usize::from(*level)), guard(&write_line(&one)))
        }
        Kind::Paragraph => (0..lines.len().max(1)).map(|n| guard(&body(n))).collect::<Vec<_>>().join("\n"),
        Kind::Quote => (0..lines.len().max(1))
            .map(|n| match guard(&body(n)) {
                l if l.is_empty() => ">".to_string(),
                l => format!("> {l}"),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Kind::Bullet { indent, marker } => item(format!("{}{marker}", " ".repeat(*indent)), indent + 2),
        Kind::Numbered { indent, number } => {
            let head = format!("{}{number}.", " ".repeat(*indent));
            let col = head.len() + 1;
            item(head, col)
        }
        Kind::Tick { indent, marker, done } => item(format!("{}{marker} [{}]", " ".repeat(*indent), if *done { 'x' } else { ' ' }), indent + 6),
    }
}

/// Runs cut at each `\n` into lines.
fn split_lines(runs: &[Run]) -> Vec<Vec<Run>> {
    let mut lines = vec![Vec::new()];
    for r in runs {
        for (n, part) in r.text.split('\n').enumerate() {
            if n > 0 {
                lines.push(Vec::new());
            }
            if !part.is_empty() {
                lines.last_mut().expect("never empty").push(Run { text: part.to_string(), ..r.clone() });
            }
        }
    }
    lines
}

#[derive(Clone, PartialEq)]
enum Mark {
    Link(String),
    Strike,
    Bold,
    Italic,
}

/// One line of runs as inline Markdown. Marks open outermost-first (link, strike, bold, italic) and close
/// in reverse; spaces at the edge of a bold/italic/struck run are moved outside its marks so they stay
/// valid emphasis.
fn write_line(runs: &[Run]) -> String {
    let mut norm: Vec<Run> = Vec::new();
    for r in runs {
        let mut r = r.clone();
        if r.link.as_ref().is_some_and(|l| l.bare && l.url == r.text) && !r.style.code {
            r.link = None; // a bare address is written bare and found again on reading
        }
        let s = r.style;
        if !s.code && (s.bold || s.italic || s.strike) {
            let core = r.text.trim();
            if core.len() != r.text.len() {
                let lead = &r.text[..r.text.len() - r.text.trim_start().len()];
                let trail = &r.text[r.text.trim_end().len()..];
                let plain = Style::default();
                norm.push(Run { text: lead.to_string(), style: plain, link: r.link.clone() });
                norm.push(Run { text: core.to_string(), ..r.clone() });
                norm.push(Run { text: trail.to_string(), style: plain, link: r.link.clone() });
                continue;
            }
        }
        norm.push(r);
    }
    let mut out = String::new();
    let mut stack: Vec<Mark> = Vec::new();
    let close = |out: &mut String, m: Mark| match m {
        Mark::Link(url) => {
            out.push_str("](");
            out.push_str(&link_dest(&url));
            out.push(')');
        }
        Mark::Strike => out.push_str("~~"),
        Mark::Bold => out.push_str("**"),
        Mark::Italic => out.push('*'),
    };
    for r in norm.iter().filter(|r| !r.text.is_empty()) {
        let mut want = Vec::new();
        if let Some(l) = &r.link {
            want.push(Mark::Link(l.url.clone()));
        }
        let s = r.style;
        for (on, m) in [(s.strike, Mark::Strike), (s.bold, Mark::Bold), (s.italic, Mark::Italic)] {
            if on {
                want.push(m);
            }
        }
        let keep = stack.iter().take_while(|m| want.contains(m)).count();
        while stack.len() > keep {
            close(&mut out, stack.pop().expect("len > keep"));
        }
        for m in want {
            if !stack.contains(&m) {
                out.push_str(match m {
                    Mark::Link(_) => "[",
                    Mark::Strike => "~~",
                    Mark::Bold => "**",
                    Mark::Italic => "*",
                });
                stack.push(m);
            }
        }
        if s.code { out.push_str(&code_span(&r.text)) } else { out.push_str(&escape(&r.text)) }
    }
    while let Some(m) = stack.pop() {
        close(&mut out, m);
    }
    out
}

fn link_dest(url: &str) -> String {
    if url.contains(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == '<' || c == '>') {
        format!("<{}>", url.replace('<', "%3C").replace('>', "%3E"))
    } else {
        url.to_string()
    }
}

fn code_span(t: &str) -> String {
    let mut longest = 0;
    let mut cur = 0;
    for c in t.chars() {
        cur = if c == '`' { cur + 1 } else { 0 };
        longest = longest.max(cur);
    }
    let ticks = "`".repeat(longest + 1);
    let pad = t.starts_with('`') || t.ends_with('`') || (t.starts_with(' ') && t.ends_with(' ') && !t.trim().is_empty());
    if pad { format!("{ticks} {t} {ticks}") } else { format!("{ticks}{t}{ticks}") }
}

/// Escape what would otherwise turn into formatting; `_` only where it is not inside a word.
fn escape(t: &str) -> String {
    let chars: Vec<char> = t.chars().collect();
    let mut out = String::with_capacity(t.len());
    for (i, &c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1).copied();
        let esc = match c {
            '\\' | '*' | '`' | '[' | ']' | '<' | '~' => true,
            '_' => !(prev.is_some_and(char::is_alphanumeric) && next.is_some_and(char::is_alphanumeric)),
            '&' => next.is_some_and(|n| n.is_ascii_alphanumeric() || n == '#'),
            '!' => next == Some('['),
            _ => false,
        };
        if esc {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub mod html;

#[cfg(test)]
mod tests;
