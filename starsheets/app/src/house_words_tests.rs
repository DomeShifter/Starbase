//! House words (card 324 follow-up): two things a reviewer used to catch by eye, now one test.
//!
//! 1. No button is labelled "OK", "Ok" or "Apply": say the action ("Save", "Close", "Dismiss").
//! 2. No string in the UI code holds a character the house fonts cannot draw (on 14 Dec an arrow,
//!    U+2192, showed as an empty box in Ubuntu-Light, egui-icons, NotoEmoji and emoji-icon-font).
//!
//! The test reads the UI sources (`app/src` and `crates/design/src`) at test time. Test files and
//! everything after a file's first `#[cfg(test)]` / `#[test]` are skipped. Both checks print
//! `file:line` and what is wrong. A place that must stay as it is goes in [`LABEL_ALLOW`] or
//! [`CHAR_ALLOW`] with its reason; do not add one to get a build green, fix the word instead.

use std::path::{Path, PathBuf};

/// Button helpers: a line that has one of these and a literal exactly "OK"/"Ok"/"Apply" is a button label.
const BUTTON_HINTS: [&str; 10] = ["actions", "primary", "secondary", "danger", "plain_button", "text_button", "link(", "button", "Button", "Pill"];
const BAD_LABELS: [&str; 3] = ["OK", "Ok", "Apply"];

/// (source file ending, label, reason). Old places not yet renamed; each is its own follow-up.
const LABEL_ALLOW: [(&str, &str, &str); 10] = [
    ("app/src/customdate.rs", "Apply", "browser kit testing/sheets-small-dialogs-input.py clicks 'Apply'; rename together with that script"),
    ("app/src/customnumber.rs", "Apply", "same kit script as customdate.rs"),
    ("app/src/colourpicker.rs", "OK", "old OK button, counted in blocks-allow.txt; rename in its own card"),
    ("app/src/copyto.rs", "OK", "old OK button, counted in blocks-allow.txt; rename in its own card"),
    ("app/src/filebrowser.rs", "OK", "old OK button, counted in blocks-allow.txt; rename in its own card"),
    ("app/src/home/items.rs", "OK", "old OK link on a notice, counted in blocks-allow.txt; rename in its own card"),
    ("app/src/home/photos/shell.rs", "OK", "old OK link on a notice, counted in blocks-allow.txt; rename in its own card"),
    ("app/src/merge.rs", "OK", "old OK button, counted in blocks-allow.txt; rename in its own card"),
    ("app/src/messages.rs", "OK", "old OK button, counted in blocks-allow.txt; rename in its own card"),
    ("app/src/protectpanel.rs", "OK", "old OK button, counted in blocks-allow.txt; rename in its own card"),
];

/// (source file ending, character, reason): a character the fonts lack but that is never drawn there.
const CHAR_ALLOW: [(&str, char, &str); 0] = [];

struct Lit {
    line: usize,
    text: String,
}

/// Every string and char literal in `src` (comments skipped), with its 1-based line.
fn literals(src: &str) -> Vec<Lit> {
    let c: Vec<char> = src.chars().collect();
    let (mut i, mut line, mut out) = (0, 1, Vec::new());
    while i < c.len() {
        match c[i] {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                let mut depth = 0;
                while i < c.len() {
                    if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 2;
                    } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        if c[i] == '\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                }
            }
            'r' | 'b' if is_raw_start(&c, i) => {
                let mut j = i + 1;
                if c[i] == 'b' {
                    j += 1;
                }
                let mut hashes = 0;
                while c[j] == '#' {
                    hashes += 1;
                    j += 1;
                }
                j += 1; // opening quote
                let (start, at) = (j, line);
                while j < c.len() && !(c[j] == '"' && (0..hashes).all(|k| c.get(j + 1 + k) == Some(&'#'))) {
                    if c[j] == '\n' {
                        line += 1;
                    }
                    j += 1;
                }
                out.push(Lit { line: at, text: c[start..j.min(c.len())].iter().collect() });
                i = j + 1 + hashes;
            }
            '"' => {
                let (mut j, at, mut text) = (i + 1, line, String::new());
                while j < c.len() && c[j] != '"' {
                    if c[j] == '\\' {
                        j += 1;
                        match c.get(j) {
                            Some('u') if c.get(j + 1) == Some(&'{') => {
                                let end = (j..c.len()).find(|&k| c[k] == '}').unwrap_or(c.len() - 1);
                                let hex: String = c[j + 2..end].iter().filter(|h| **h != '_').collect();
                                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                                    text.push(ch);
                                }
                                j = end;
                            }
                            Some('\n') => {
                                line += 1;
                                while c.get(j + 1).is_some_and(|w| w.is_whitespace()) {
                                    j += 1;
                                    if c[j] == '\n' {
                                        line += 1;
                                    }
                                }
                            }
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some(o) => text.push(*o),
                            None => {}
                        }
                    } else {
                        if c[j] == '\n' {
                            line += 1;
                        }
                        text.push(c[j]);
                    }
                    j += 1;
                }
                out.push(Lit { line: at, text });
                i = j + 1;
            }
            '\'' => {
                // a char literal ('→', '\n', '\u{2192}') or a lifetime ('a)
                if c.get(i + 1) == Some(&'\\') {
                    let end = (i + 2..c.len().min(i + 14)).find(|&k| c[k] == '\'').unwrap_or(i + 1);
                    let body: String = c[i + 2..end].iter().collect();
                    if let Some(h) = body.strip_prefix("u{").and_then(|h| h.strip_suffix('}')) {
                        if let Some(ch) = u32::from_str_radix(&h.replace('_', ""), 16).ok().and_then(char::from_u32) {
                            out.push(Lit { line, text: ch.to_string() });
                        }
                    }
                    i = end + 1;
                } else if c.get(i + 2) == Some(&'\'') {
                    out.push(Lit { line, text: c[i + 1].to_string() });
                    i += 3;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    out
}

fn is_raw_start(c: &[char], i: usize) -> bool {
    if i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '_') {
        return false;
    }
    let mut j = i + 1;
    if c[i] == 'b' {
        if c.get(j) != Some(&'r') {
            return false;
        }
        j += 1;
    }
    while c.get(j) == Some(&'#') {
        j += 1;
    }
    c.get(j) == Some(&'"') && (j > i + 1 || c[i] == 'r')
}

/// The UI part of a source file: nothing from the first test attribute on.
fn ui_part(src: &str) -> String {
    let mut out = String::new();
    for l in src.lines() {
        let t = l.trim();
        if t == "#[cfg(test)]" || t == "#[test]" {
            break;
        }
        out.push_str(l);
        out.push('\n');
    }
    out
}

fn ui_files() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display())).flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if name != "tests" {
                    walk(&p, out);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") && !name.ends_with("_test.rs") {
                out.push(p);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut out = Vec::new();
    walk(&root.join("src"), &mut out);
    walk(&root.join("../crates/design/src"), &mut out);
    out.sort();
    out
}

fn short(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    match s.find("crates/design/src") {
        Some(at) => s[at..].to_string(),
        None => format!("app/src{}", s.rsplit_once("/src").map_or("", |x| x.1)),
    }
}

/// Every problem found in `files`' UI code, one plain line each. `has_glyph` says whether the house fonts draw a character.
fn problems(files: &[(String, String)], has_glyph: &mut dyn FnMut(char) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    for (name, src) in files {
        let src = ui_part(src);
        let lines: Vec<&str> = src.lines().collect();
        for lit in literals(&src) {
            let code = lines.get(lit.line - 1).copied().unwrap_or("");
            if BAD_LABELS.contains(&lit.text.as_str())
                && BUTTON_HINTS.iter().any(|h| code.contains(h))
                && !LABEL_ALLOW.iter().any(|(f, l, _)| name.ends_with(f) && *l == lit.text)
            {
                found.push(format!("{name}:{}: a button labelled \"{}\": say what it does (\"Save\", \"Close\", \"Dismiss\")", lit.line, lit.text));
            }
            for ch in lit.text.chars().filter(|c| !c.is_ascii() && !c.is_control()) {
                if !CHAR_ALLOW.iter().any(|(f, a, _)| name.ends_with(f) && *a == ch) && !has_glyph(ch) {
                    found.push(format!(
                        "{name}:{}: the character '{ch}' (U+{:04X}) in \"{}\" is not in the house fonts and would draw as an empty box",
                        lit.line,
                        ch as u32,
                        lit.text.trim()
                    ));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

fn real_font_check() -> impl FnMut(char) -> bool {
    let ctx = egui::Context::default();
    // the app's real fonts, as web.rs/native.rs install them before the first frame
    crate::fonts::install();
    let mut defs = gridcraft_ui_egui::theme::font_definitions();
    starbase_design::fonts::add_shared_faces(&mut defs);
    ctx.set_fonts(defs);
    // fonts are installed at the start of the next pass
    for _ in 0..2 {
        ctx.begin_pass(egui::RawInput::default());
        let _ = ctx.end_pass();
    }
    move |c| ctx.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(14.0), c))
}

#[test]
fn the_scanner_reads_literals_and_skips_comments_and_tests() {
    let l = literals(
        "// \"no\"\nlet a = \"x→\"; let b = r#\"raw \"q\"\"#; let c = '→'; let d: &'a str = \"\\u{2192}\"; /* \"no\" */\nlet e = \"two\nlines\"; f(\"end\");",
    );
    let got: Vec<(usize, &str)> = l.iter().map(|l| (l.line, l.text.as_str())).collect();
    assert_eq!(got, [(2, "x→"), (2, "raw \"q\""), (2, "→"), (2, "→"), (3, "two\nlines"), (4, "end")]);
    assert_eq!(ui_part("a\n#[cfg(test)]\nb\n"), "a\n");
}

#[test]
fn the_checks_name_file_and_line() {
    let files = vec![
        ("app/src/x.rs".to_string(), "fn a() {\n    house::actions(ui, &[\"Cancel\", \"Apply\"]);\n    ui.label(\"Next →\");\n    log(\"OK\");\n}\n#[cfg(test)]\nmod t { fn b() { house::primary(\"OK\"); } }\n".to_string()),
    ];
    let got = problems(&files, &mut |c| c != '→');
    assert_eq!(got.len(), 2, "{got:#?}");
    assert!(got[0].starts_with("app/src/x.rs:2: a button labelled \"Apply\""), "{got:#?}");
    assert!(got[1].starts_with("app/src/x.rs:3: the character '→' (U+2192)"), "{got:#?}");
}

/// The one test of the card: the real sources, the real fonts.
#[test]
fn house_words_no_ok_apply_buttons_and_only_drawable_characters() {
    let files: Vec<(String, String)> = ui_files().iter().map(|p| (short(p), std::fs::read_to_string(p).unwrap())).collect();
    assert!(files.len() > 100, "found only {} UI files: the scan is blind", files.len());
    let mut has = real_font_check();
    assert!(has('a') && !has('\u{10FFFF}'), "the font check is blind: it must draw 'a' and not U+10FFFF");
    let found = problems(&files, &mut has);
    assert!(found.is_empty(), "house words: {} problem(s):\n{}", found.len(), found.join("\n"));
}
