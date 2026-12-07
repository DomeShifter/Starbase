//! Card 171 slice 5: pasted and copied HTML for card notes. Pure functions, no egui, no browser.
//!
//! **Paste** ([`blocks_from_html`]): the clipboard's `text/html` is read by this small tolerant
//! tokenizer, never inserted into any page and never given to a browser parser, so nothing in it can
//! run or fetch. Only an allowlist survives (h1-h6, p, div, br, b/strong, i/em, s/del, code/pre,
//! a with http/https/mailto, ul/ol/li, checkbox ticks, blockquote, hr, table as a kept block); fonts,
//! colours, sizes, images, scripts, styles and every attribute except `href`, a checkbox's `checked`
//! and the three inline styles Google Docs uses for bold/italic/strike are dropped. Unknown tags
//! disappear and their text stays as plain text.
//!
//! **Copy** ([`blocks_to_html`]): the selected blocks as HTML for the clipboard's `text/html`.

use super::{Block, Kind, Link, Run, Style, safe_link};

/// Longest HTML read (bytes); anything beyond is ignored.
const MAX_HTML: usize = 2_000_000;
/// Tags whose whole content is dropped.
const SKIP: &[&str] = &[
    "script", "style", "head", "title", "template", "noscript", "iframe", "object", "embed", "svg", "math", "select", "textarea", "button", "canvas",
    "audio", "video", "xml", "form",
];
const VOID: &[&str] = &["br", "hr", "img", "input", "meta", "link", "wbr", "col", "source", "area", "base"];

#[derive(Debug, Clone)]
enum Tok {
    Open { name: String, attrs: Vec<(String, String)>, selfclose: bool },
    Close(String),
    Text(String),
}

fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let Some(end) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('\u{2013}'),
            "mdash" => Some('\u{2014}'),
            "hellip" => Some('\u{2026}'),
            "lsquo" => Some('\u{2018}'),
            "rsquo" => Some('\u{2019}'),
            "ldquo" => Some('\u{201c}'),
            "rdquo" => Some('\u{201d}'),
            "bull" => Some('\u{2022}'),
            "copy" => Some('\u{a9}'),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(if c == '\u{a0}' { ' ' } else { c });
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn tokenize(html: &str) -> Vec<Tok> {
    let html = if html.len() > MAX_HTML { &html[..html.floor_char_boundary(MAX_HTML)] } else { html };
    let b = html.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0;
    let mut text_from = 0;
    macro_rules! flush {
        ($to:expr) => {
            if $to > text_from {
                toks.push(Tok::Text(decode(&html[text_from..$to])));
            }
        };
    }
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &html[i..];
        if rest.starts_with("<!--") {
            flush!(i);
            i = rest.find("-->").map_or(b.len(), |e| i + e + 3);
            text_from = i;
            continue;
        }
        let next = rest.as_bytes().get(1).copied().unwrap_or(0);
        if next == b'!' || next == b'?' {
            flush!(i);
            i = rest.find('>').map_or(b.len(), |e| i + e + 1);
            text_from = i;
            continue;
        }
        if !(next.is_ascii_alphabetic() || next == b'/') {
            i += 1; // a lone "<" is text
            continue;
        }
        // Find the tag's end, skipping quoted attribute values.
        let mut j = i + 1;
        let mut quote = 0u8;
        while j < b.len() {
            let c = b[j];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                break;
            }
            j += 1;
        }
        flush!(i);
        let inner = &html[i + 1..j.min(b.len())];
        i = (j + 1).min(b.len());
        text_from = i;
        if let Some(name) = inner.strip_prefix('/') {
            let name: String = name.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == ':').collect();
            toks.push(Tok::Close(name.to_ascii_lowercase()));
        } else {
            let (selfclose, inner) = match inner.strip_suffix('/') {
                Some(x) => (true, x),
                None => (false, inner),
            };
            let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
            let name = inner[..name_end].to_ascii_lowercase();
            toks.push(Tok::Open { name, attrs: attrs(&inner[name_end..]), selfclose });
        }
    }
    flush!(b.len());
    toks
}

fn attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut r = s.trim_start();
    while !r.is_empty() {
        let end = r.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(r.len());
        let name = r[..end].to_ascii_lowercase();
        r = r[end..].trim_start();
        let mut val = String::new();
        if let Some(v) = r.strip_prefix('=') {
            let v = v.trim_start();
            if let Some(q) = v.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let body = &v[1..];
                let e = body.find(q).unwrap_or(body.len());
                val = decode(&body[..e]);
                r = body.get(e + 1..).unwrap_or("");
            } else {
                let e = v.find(char::is_whitespace).unwrap_or(v.len());
                val = decode(&v[..e]);
                r = &v[e..];
            }
        }
        if !name.is_empty() {
            out.push((name, val));
        }
        r = r.trim_start();
    }
    out
}

fn attr<'a>(a: &'a [(String, String)], name: &str) -> Option<&'a str> {
    a.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

/// Bold / italic / strike set by an inline `style` (Google Docs writes them this way).
fn style_attr(css: &str, s: &mut Style) {
    for decl in css.split(';') {
        let Some((k, v)) = decl.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_ascii_lowercase());
        match k.as_str() {
            "font-weight" => s.bold = v == "bold" || v == "bolder" || v.parse::<u32>().is_ok_and(|n| n >= 600),
            "font-style" => s.italic = v == "italic" || v == "oblique",
            "text-decoration" | "text-decoration-line" if v.contains("line-through") => s.strike = true,
            _ => {}
        }
    }
}

/// A web or mail address that can sit inside `[text](url)` untouched.
fn clean_url(u: &str) -> Option<String> {
    let u = u.trim();
    if !safe_link(u) || u.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"' | '\\' | '(' | ')')) {
        return None;
    }
    Some(u.to_string())
}

struct Frame {
    tag: String,
    style: Style,
    link: Option<Link>,
}

struct Conv {
    out: Vec<(Block, bool)>, // block, tight (a div/li line: no blank line wanted next to a like one)
    cur: Option<(Kind, Vec<Run>, bool)>,
    stack: Vec<Frame>,
    lists: Vec<(bool, u64)>, // ordered, next number
    quote: usize,
    li_open: bool,
    pre: bool,
    code_info: String,
    table: Option<Vec<Vec<String>>>,
    cell: Option<String>,
}

impl Conv {
    fn style(&self) -> Style {
        self.stack.last().map(|f| f.style).unwrap_or_default()
    }
    fn link(&self) -> Option<Link> {
        self.stack.iter().rev().find_map(|f| f.link.clone())
    }
    fn flush(&mut self) {
        let Some((kind, mut runs, tight)) = self.cur.take() else { return };
        if !matches!(kind, Kind::Code { .. }) {
            // Trim the line ends of the block.
            if let Some(f) = runs.first_mut() {
                f.text = f.text.trim_start_matches([' ', '\n']).to_string();
            }
            if let Some(l) = runs.last_mut() {
                l.text = l.text.trim_end_matches([' ', '\n']).to_string();
            }
            runs.retain(|r| !r.text.is_empty());
            if runs.is_empty() && !matches!(kind, Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. }) {
                return;
            }
        }
        self.out.push((Block::new(kind, runs), tight));
    }
    fn start(&mut self, kind: Kind, tight: bool) {
        self.flush();
        self.cur = Some((kind, Vec::new(), tight));
    }
    fn plain_kind(&self) -> Kind {
        if self.quote > 0 { Kind::Quote } else { Kind::Paragraph }
    }
    fn text(&mut self, t: &str) {
        if let Some(c) = &mut self.cell {
            c.push_str(&t.replace(['\n', '\r'], " "));
            return;
        }
        if self.pre {
            let t = t.replace('\r', "");
            if let Some((_, runs, _)) = &mut self.cur {
                match runs.first_mut() {
                    Some(r) => r.text.push_str(&t),
                    None => runs.push(Run::plain(t)),
                }
            }
            return;
        }
        // Collapse white space like a browser does.
        let mut s = String::new();
        let mut last_space = self.cur.as_ref().and_then(|(_, r, _)| r.last()).is_none_or(|r| r.text.ends_with([' ', '\n']));
        for c in t.chars() {
            if c.is_control() && c != '\n' && c != '\t' && c != '\r' {
                continue;
            }
            if c.is_whitespace() {
                if !last_space {
                    s.push(' ');
                }
                last_space = true;
            } else {
                s.push(c);
                last_space = false;
            }
        }
        if s.is_empty() {
            return;
        }
        if self.cur.is_none() {
            if s.trim().is_empty() {
                return;
            }
            let kind = self.plain_kind();
            self.cur = Some((kind, Vec::new(), false));
            s = s.trim_start().to_string();
        }
        let (style, link) = (self.style(), self.link());
        let heading = matches!(self.cur, Some((Kind::Heading(_), _, _)));
        let style = if heading { Style { bold: false, ..style } } else { style };
        if let Some((_, runs, _)) = &mut self.cur {
            match runs.last_mut() {
                Some(l) if l.style == style && l.link == link => l.text.push_str(&s),
                _ => runs.push(Run { text: s, style, link }),
            }
        }
    }
    fn br(&mut self) {
        if self.cell.is_some() {
            return;
        }
        let style = self.style();
        match &mut self.cur {
            Some((Kind::Heading(_), _, _)) => self.text(" "),
            Some((_, runs, _)) => {
                if let Some(l) = runs.last_mut() {
                    l.text = l.text.trim_end_matches(' ').to_string();
                }
                runs.push(Run { text: "\n".into(), style, link: None });
            }
            None => {
                let kind = self.plain_kind();
                self.cur = Some((kind, vec![Run::plain("\n")], false));
            }
        }
    }
    fn item_kind(&self) -> Kind {
        let depth = self.lists.len().saturating_sub(1);
        let indent = (depth * 3).min(12);
        match self.lists.last() {
            Some((true, n)) => Kind::Numbered { indent, number: *n },
            _ => Kind::Bullet { indent, marker: '-' },
        }
    }

    fn open(&mut self, name: &str, a: &[(String, String)]) {
        let mut style = self.style();
        let mut link = None;
        match name {
            "b" | "strong" => {
                // Google Docs wraps everything in <b style="font-weight:normal">: the style below undoes this.
                style.bold = true;
            }
            "i" | "em" | "cite" | "dfn" => style.italic = true,
            "s" | "del" | "strike" => style.strike = true,
            "code" | "tt" | "kbd" | "samp" => {
                if self.pre {
                    if let Some(c) = attr(a, "class").and_then(|c| c.split_whitespace().find_map(|w| w.strip_prefix("language-"))) {
                        let c: String = c.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '#')).collect();
                        self.code_info = c;
                    }
                } else {
                    style.code = true;
                }
            }
            "a" => {
                link = attr(a, "href").and_then(clean_url).map(|url| Link { url, bare: false });
            }
            "span" | "font" => {}
            _ => {}
        }
        if let Some(css) = attr(a, "style") {
            style_attr(css, &mut style);
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name[1..].parse::<u8>().unwrap_or(3).min(3);
                self.start(Kind::Heading(level), false);
            }
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "aside" | "nav" | "figure" | "figcaption" | "address"
            | "details" | "summary" | "dl" | "dt" | "dd" | "center" | "tr" => {
                if self.li_open && matches!(&self.cur, Some((Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. }, _, _))) {
                    // A paragraph inside a list item (Google Docs): same item, a new line when it already has text.
                    if self.cur.as_ref().is_some_and(|(_, r, _)| r.iter().any(|r| !r.text.trim().is_empty())) {
                        self.br();
                    }
                } else if self.table.is_none() {
                    self.start(self.plain_kind(), name != "p");
                }
            }
            "blockquote" => {
                self.flush();
                self.quote += 1;
            }
            "pre" => {
                self.start(Kind::Code { fence: "```".into(), info: String::new() }, false);
                self.pre = true;
                self.code_info.clear();
            }
            "ul" | "ol" => {
                self.flush();
                self.li_open = false;
                let start = attr(a, "start").and_then(|s| s.parse::<u64>().ok()).unwrap_or(1);
                self.lists.push((name == "ol", start));
            }
            "li" => {
                let kind = self.item_kind();
                if let Some((ordered, n)) = self.lists.last_mut()
                    && *ordered
                {
                    *n += 1;
                }
                self.start(kind, true);
                self.li_open = true;
            }
            "hr" => {
                self.flush();
                self.out.push((Block::new(Kind::Rule, Vec::new()), false));
            }
            "table" => {
                self.flush();
                self.table = Some(Vec::new());
            }
            "td" | "th" => {
                if self.table.is_some() {
                    self.cell = Some(String::new());
                }
            }
            "input" => {
                let checkbox = attr(a, "type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox"));
                if checkbox {
                    let done = attr(a, "checked").is_some();
                    if let Some((kind, _, _)) = &mut self.cur {
                        let indent = match kind {
                            Kind::Bullet { indent, .. } | Kind::Numbered { indent, .. } => *indent,
                            _ => 0,
                        };
                        if matches!(kind, Kind::Bullet { .. } | Kind::Numbered { .. }) {
                            *kind = Kind::Tick { indent, marker: '-', done };
                        }
                    }
                }
            }
            "br" => self.br(),
            _ => {}
        }
        if !VOID.contains(&name) {
            self.stack.push(Frame { tag: name.to_string(), style, link });
        }
    }

    fn close(&mut self, name: &str) {
        // Close the nearest open element of that name, and anything left open inside it.
        if let Some(i) = self.stack.iter().rposition(|f| f.tag == name) {
            self.stack.truncate(i);
        } else if !matches!(name, "p" | "br") {
            return;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.flush(),
            "p" | "div" | "section" | "article" | "header" | "footer" | "main" | "aside" | "nav" | "figure" | "figcaption" | "address"
            | "details" | "summary" | "dl" | "dt" | "dd" | "center" | "tr" => {
                if !self.li_open {
                    self.flush();
                }
            }
            "li" => {
                self.flush();
                self.li_open = false;
            }
            "ul" | "ol" => {
                self.flush();
                self.lists.pop();
                self.li_open = false;
            }
            "blockquote" => {
                self.flush();
                self.quote = self.quote.saturating_sub(1);
            }
            "pre" => {
                if let Some((Kind::Code { info, .. }, runs, _)) = &mut self.cur {
                    *info = std::mem::take(&mut self.code_info);
                    if let Some(r) = runs.first_mut() {
                        r.text = r.text.trim_matches('\n').to_string();
                    }
                }
                self.pre = false;
                let empty = matches!(&self.cur, Some((_, r, _)) if r.is_empty());
                if empty {
                    self.cur = None;
                } else {
                    self.flush();
                }
            }
            "td" | "th" => {
                if let (Some(c), Some(t)) = (self.cell.take(), self.table.as_mut()) {
                    if t.is_empty() {
                        t.push(Vec::new());
                    }
                    t.last_mut().expect("row").push(c.trim().to_string());
                }
            }
            "table" => {
                if let Some(rows) = self.table.take() {
                    self.table_block(rows);
                }
            }
            _ => {}
        }
        if name == "tr"
            && let Some(t) = &mut self.table
        {
            t.push(Vec::new());
        }
    }

    fn table_block(&mut self, rows: Vec<Vec<String>>) {
        let rows: Vec<Vec<String>> = rows.into_iter().filter(|r| !r.is_empty()).collect();
        let Some(width) = rows.iter().map(Vec::len).max() else { return };
        let line = |r: &Vec<String>| {
            let mut cells: Vec<String> = r.iter().map(|c| c.replace('|', "\\|")).collect();
            cells.resize(width, String::new());
            format!("| {} |", cells.join(" | "))
        };
        let mut text = line(&rows[0]);
        text.push('\n');
        text.push_str(&format!("|{}|", vec![" --- "; width].join("|")));
        for r in &rows[1..] {
            text.push('\n');
            text.push_str(&line(r));
        }
        self.out.push((Block::new(Kind::Kept, vec![Run::plain(text)]), false));
    }
}

/// The note blocks a piece of pasted HTML stands for (empty when there is nothing to keep).
pub fn blocks_from_html(html: &str) -> Vec<Block> {
    let toks = tokenize(html);
    let mut c = Conv {
        out: Vec::new(),
        cur: None,
        stack: Vec::new(),
        lists: Vec::new(),
        quote: 0,
        li_open: false,
        pre: false,
        code_info: String::new(),
        table: None,
        cell: None,
    };
    let mut skip: Option<(String, usize)> = None;
    for t in toks {
        if let Some((name, depth)) = &mut skip {
            match &t {
                Tok::Open { name: n, selfclose: false, .. } if n == name => *depth += 1,
                Tok::Close(n) if n == name => {
                    if *depth == 0 {
                        skip = None;
                    } else {
                        *depth -= 1;
                    }
                }
                _ => {}
            }
            continue;
        }
        match t {
            Tok::Open { name, attrs, selfclose } => {
                if SKIP.contains(&name.as_str()) {
                    if !selfclose {
                        skip = Some((name, 0));
                    }
                    continue;
                }
                let void = VOID.contains(&name.as_str());
                c.open(&name, &attrs);
                if selfclose && !void {
                    c.close(&name);
                }
            }
            Tok::Close(name) => c.close(&name),
            Tok::Text(t) => c.text(&t),
        }
    }
    c.flush();
    // Blank lines between blocks that would otherwise run together.
    let mut res: Vec<Block> = Vec::new();
    let mut prev: Option<(Kind, bool)> = None;
    for (b, tight) in c.out {
        if let Some((pk, ptight)) = &prev {
            let is_item = |k: &Kind| matches!(k, Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Tick { .. });
            let skip_blank = matches!(pk, Kind::Heading(_))
                || (is_item(pk) && is_item(&b.kind))
                || (*ptight && tight && matches!(pk, Kind::Paragraph) && matches!(b.kind, Kind::Paragraph));
            if !skip_blank {
                res.push(Block::new(Kind::Blank, Vec::new()));
            }
        }
        prev = Some((b.kind.clone(), tight));
        res.push(b);
    }
    res
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn inline_html(runs: &[Run]) -> String {
    let mut out = String::new();
    for r in runs {
        let mut s = esc(&r.text).replace('\n', "<br>");
        let st = r.style;
        if st.code {
            s = format!("<code>{s}</code>");
        }
        if st.bold {
            s = format!("<strong>{s}</strong>");
        }
        if st.italic {
            s = format!("<em>{s}</em>");
        }
        if st.strike {
            s = format!("<s>{s}</s>");
        }
        if let Some(l) = &r.link
            && safe_link(&l.url)
        {
            s = format!("<a href=\"{}\">{s}</a>", esc(&l.url));
        }
        out.push_str(&s);
    }
    out
}

/// Blocks as HTML (what Copy puts beside the plain text): lists are grouped into `ul`/`ol`.
pub fn blocks_to_html(blocks: &[Block]) -> String {
    let mut out = String::new();
    let mut open: Vec<&'static str> = Vec::new();
    let mut indents: Vec<usize> = Vec::new();
    fn close_to(out: &mut String, open: &mut Vec<&'static str>, indents: &mut Vec<usize>, n: usize) {
        while open.len() > n {
            out.push_str(&format!("</li></{}>", open.pop().expect("open")));
            indents.pop();
        }
    }
    for b in blocks {
        let item = match &b.kind {
            Kind::Bullet { indent, .. } | Kind::Tick { indent, .. } => Some((*indent, "ul")),
            Kind::Numbered { indent, .. } => Some((*indent, "ol")),
            _ => None,
        };
        let Some((indent, tag)) = item else {
            close_to(&mut out, &mut open, &mut indents, 0);
            match &b.kind {
                Kind::Heading(l) => out.push_str(&format!("<h{l}>{}</h{l}>", inline_html(&b.runs))),
                Kind::Quote => out.push_str(&format!("<blockquote>{}</blockquote>", inline_html(&b.runs))),
                Kind::Code { .. } => out.push_str(&format!("<pre><code>{}</code></pre>", esc(&b.text()))),
                Kind::Rule => out.push_str("<hr>"),
                Kind::Blank => {}
                Kind::Kept => out.push_str(&format!("<pre>{}</pre>", esc(&b.text()))),
                _ => out.push_str(&format!("<p>{}</p>", inline_html(&b.runs))),
            }
            continue;
        };
        // Deeper indent = a list inside the open item; shallower = back out to that level.
        while indents.last().is_some_and(|i| *i > indent) {
            {
                let n = open.len() - 1;
                close_to(&mut out, &mut open, &mut indents, n);
            }
        }
        if indents.last() == Some(&indent) {
            if open.last() == Some(&tag) {
                out.push_str("</li>");
            } else {
                {
                    let n = open.len() - 1;
                    close_to(&mut out, &mut open, &mut indents, n);
                }
            }
        }
        if indents.last() != Some(&indent) {
            out.push_str(&format!("<{tag}>"));
            open.push(tag);
            indents.push(indent);
        }
        out.push_str("<li>");
        if let Kind::Tick { done, .. } = &b.kind {
            out.push_str(&format!("<input type=\"checkbox\" disabled{}> ", if *done { " checked" } else { "" }));
        }
        out.push_str(&inline_html(&b.runs));
    }
    close_to(&mut out, &mut open, &mut indents, 0);
    out
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
