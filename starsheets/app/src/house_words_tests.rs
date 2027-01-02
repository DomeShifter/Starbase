//! House words, the characters half (card 324 follow-up): no string in the UI code holds a character
//! the house fonts cannot draw (on 14 Dec an arrow, U+2192, showed as an empty box in Ubuntu-Light,
//! egui-icons, NotoEmoji and emoji-icon-font). The button-words half (no "OK" or "Apply" labels) lives
//! in `crates/design/src/blocks_check.rs` (`ok-button`); this half needs the app's real fonts, which
//! only the app crate can load.
//!
//! The test reads the UI sources (`app/src` and `crates/design/src`) at test time. Test files and
//! everything after a file's first `#[cfg(test)]` / `#[test]` are skipped. It prints `file:line`.
//! A character that must stay goes in [`CHAR_ALLOW`] with its reason.

use std::path::{Path, PathBuf};

/// (source file ending, character, reason): a character the fonts lack but that is never drawn there.
const CHAR_ALLOW: [(&str, char, &str); 4] = [
    ("app/src/settings.rs", '日', "the language menu shows Japanese in its own name; the web build draws it from the browser's system fonts"),
    ("app/src/settings.rs", '本', "same Japanese language name"),
    ("app/src/settings.rs", '語', "same Japanese language name"),
    ("app/src/print_letters.rs", '\u{0378}', "no font has it: drawn on a hidden canvas to know the browser's empty box again, never shown"),
];

/// Invisible direction/format marks (bidi isolates, zero-width, joiners): they are never drawn, so need no glyph.
fn is_invisible_mark(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}')
}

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
    // every non-ASCII character once, with every place it is used; each character is looked up once
    let mut places: std::collections::BTreeMap<char, Vec<String>> = std::collections::BTreeMap::new();
    for (name, src) in files {
        for lit in literals(&ui_part(src)) {
            for ch in lit.text.chars().filter(|c| !c.is_ascii() && !c.is_control() && !is_invisible_mark(*c)) {
                if !CHAR_ALLOW.iter().any(|(f, a, _)| name.ends_with(f) && *a == ch) {
                    places.entry(ch).or_default().push(format!("{name}:{} in \"{}\"", lit.line, lit.text.trim()));
                }
            }
        }
    }
    let mut found = Vec::new();
    for (ch, at) in places {
        if !has_glyph(ch) {
            for place in at {
                found.push(format!("{place}: the character '{ch}' (U+{:04X}) is not in the house fonts and would draw as an empty box", ch as u32));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Whether any font in the app's Proportional chain has a glyph for a character, read straight from the font
/// files (no layout, no drawing: fast, and it cannot overflow the glyph atlas).
fn real_font_check() -> impl FnMut(char) -> bool {
    font_check_with(&[])
}

/// [`real_font_check`] plus extra bundled font files (paths from the repo root), for an app that ships its own faces.
fn font_check_with(extra: &[&[u8]]) -> impl FnMut(char) -> bool {
    use ab_glyph::Font;
    // the app's real fonts, as web.rs/native.rs install them before the first frame
    crate::fonts::install();
    // Hermetic: the bundled faces only, never the fonts installed on the machine running the test (a web build
    // has none, and a Mac has different ones than Linux CI: card 373).
    let mut defs = gridcraft_ui_egui::theme::pinned_font_definitions();
    starbase_design::fonts::add_shared_faces(&mut defs);
    // Labels, buttons and notes draw in the Proportional family: only its fallback chain counts (a font
    // registered under another family name, e.g. a header face, does not help a button label).
    let chain = defs.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    let mut faces: Vec<Vec<u8>> = Vec::new();
    for name in &chain {
        let data = defs.font_data.get(name).unwrap_or_else(|| panic!("font {name} is in the Proportional chain but not registered"));
        let bytes: &[u8] = AsRef::<[u8]>::as_ref(&*data.font);
        ab_glyph::FontRef::try_from_slice_and_index(bytes, data.index).unwrap_or_else(|e| panic!("font {name} cannot be read: {e}"));
        faces.push(bytes.to_vec());
    }
    assert!(faces.len() >= 2, "only {} fonts in the Proportional chain: the check is blind", faces.len());
    for (i, bytes) in extra.iter().enumerate() {
        ab_glyph::FontRef::try_from_slice(bytes).unwrap_or_else(|e| panic!("extra font {i} cannot be read: {e}"));
        faces.push(bytes.to_vec());
    }
    move |c| {
        faces.iter().any(|b| {
            // (index 0: every registered file is a plain .ttf/.otf; a collection would still answer for its first face)
            ab_glyph::FontRef::try_from_slice(b).is_ok_and(|f| f.glyph_id(c).0 != 0)
        })
    }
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
fn the_check_names_file_and_line() {
    let files = vec![(
        "app/src/x.rs".to_string(),
        "fn a() {\n    ui.label(\"Next →\");\n}\n#[cfg(test)]\nmod t { fn b() { ui.label(\"→\"); } }\n".to_string(),
    )];
    let got = problems(&files, &mut |c| c != '→');
    assert_eq!(got.len(), 1, "{got:#?}");
    assert!(got[0].starts_with("app/src/x.rs:2 in \"Next →\": the character '→' (U+2192)"), "{got:#?}");
}

/// The one test of the card: the real sources, the real fonts.
#[test]
fn house_words_only_drawable_characters() {
    let files: Vec<(String, String)> = ui_files().iter().map(|p| (short(p), std::fs::read_to_string(p).unwrap())).collect();
    assert!(files.len() > 100, "found only {} UI files: the scan is blind", files.len());
    let mut has = real_font_check();
    assert!(has('a') && !has('\u{10FFFF}'), "the font check is blind: it must draw 'a' and not U+10FFFF");
    let found = problems(&files, &mut has);
    assert!(found.is_empty(), "house words: {} problem(s): {}", found.len(), found.join(" ## "));
}

/// The Docs and Slides sources (their user strings). Listed with include_str! because a
/// build slot only receives the files a test names that way (starsheets-check.sh); `the_docs_slides_list_is_complete`
/// keeps the list honest wherever the whole repo is present.
const DOCS_SLIDES_SOURCES: &[(&str, &str)] = &[
    ("slides/app/src/api.rs", include_str!("../../../slides/app/src/api.rs")),
    ("slides/app/src/comment_window.rs", include_str!("../../../slides/app/src/comment_window.rs")),
    ("slides/app/src/connect.rs", include_str!("../../../slides/app/src/connect.rs")),
    ("slides/app/src/dialog_kit.rs", include_str!("../../../slides/app/src/dialog_kit.rs")),
    ("slides/app/src/dialogs.rs", include_str!("../../../slides/app/src/dialogs.rs")),
    ("slides/app/src/find.rs", include_str!("../../../slides/app/src/find.rs")),
    ("slides/app/src/fonts.rs", include_str!("../../../slides/app/src/fonts.rs")),
    ("slides/app/src/fullscreen.rs", include_str!("../../../slides/app/src/fullscreen.rs")),
    ("slides/app/src/history_web.rs", include_str!("../../../slides/app/src/history_web.rs")),
    ("slides/app/src/host.rs", include_str!("../../../slides/app/src/host.rs")),
    ("slides/app/src/icons.rs", include_str!("../../../slides/app/src/icons.rs")),
    ("slides/app/src/localfile.rs", include_str!("../../../slides/app/src/localfile.rs")),
    ("slides/app/src/main.rs", include_str!("../../../slides/app/src/main.rs")),
    ("slides/app/src/menu_keys.rs", include_str!("../../../slides/app/src/menu_keys.rs")),
    ("slides/app/src/native.rs", include_str!("../../../slides/app/src/native.rs")),
    ("slides/app/src/newest.rs", include_str!("../../../slides/app/src/newest.rs")),
    ("slides/app/src/once.rs", include_str!("../../../slides/app/src/once.rs")),
    ("slides/app/src/own.rs", include_str!("../../../slides/app/src/own.rs")),
    ("slides/app/src/pasteprompt.rs", include_str!("../../../slides/app/src/pasteprompt.rs")),
    ("slides/app/src/presenter.rs", include_str!("../../../slides/app/src/presenter.rs")),
    ("slides/app/src/print.rs", include_str!("../../../slides/app/src/print.rs")),
    ("slides/app/src/public.rs", include_str!("../../../slides/app/src/public.rs")),
    ("slides/app/src/public_web.rs", include_str!("../../../slides/app/src/public_web.rs")),
    ("slides/app/src/savequeue.rs", include_str!("../../../slides/app/src/savequeue.rs")),
    ("slides/app/src/server.rs", include_str!("../../../slides/app/src/server.rs")),
    ("slides/app/src/serverfile.rs", include_str!("../../../slides/app/src/serverfile.rs")),
    ("slides/app/src/share.rs", include_str!("../../../slides/app/src/share.rs")),
    ("slides/app/src/share_wire.rs", include_str!("../../../slides/app/src/share_wire.rs")),
    ("slides/app/src/shell.rs", include_str!("../../../slides/app/src/shell.rs")),
    ("slides/app/src/shell/tools.rs", include_str!("../../../slides/app/src/shell/tools.rs")),
    ("slides/app/src/show_start.rs", include_str!("../../../slides/app/src/show_start.rs")),
    ("slides/app/src/spelling.rs", include_str!("../../../slides/app/src/spelling.rs")),
    ("slides/app/src/testhook.rs", include_str!("../../../slides/app/src/testhook.rs")),
    ("slides/app/src/theme.rs", include_str!("../../../slides/app/src/theme.rs")),
    ("slides/app/src/under_window.rs", include_str!("../../../slides/app/src/under_window.rs")),
    ("slides/app/src/waiting.rs", include_str!("../../../slides/app/src/waiting.rs")),
    ("slides/app/src/web.rs", include_str!("../../../slides/app/src/web.rs")),
    ("stardocs/app/src/account_region.rs", include_str!("../../../stardocs/app/src/account_region.rs")),
    ("stardocs/app/src/after_window.rs", include_str!("../../../stardocs/app/src/after_window.rs")),
    ("stardocs/app/src/api.rs", include_str!("../../../stardocs/app/src/api.rs")),
    ("stardocs/app/src/borders.rs", include_str!("../../../stardocs/app/src/borders.rs")),
    ("stardocs/app/src/borders_window.rs", include_str!("../../../stardocs/app/src/borders_window.rs")),
    ("stardocs/app/src/bundled_fonts.rs", include_str!("../../../stardocs/app/src/bundled_fonts.rs")),
    ("stardocs/app/src/character_pictures.rs", include_str!("../../../stardocs/app/src/character_pictures.rs")),
    ("stardocs/app/src/characters.rs", include_str!("../../../stardocs/app/src/characters.rs")),
    ("stardocs/app/src/columns.rs", include_str!("../../../stardocs/app/src/columns.rs")),
    ("stardocs/app/src/columns_window.rs", include_str!("../../../stardocs/app/src/columns_window.rs")),
    ("stardocs/app/src/comment_ids.rs", include_str!("../../../stardocs/app/src/comment_ids.rs")),
    ("stardocs/app/src/comment_merge.rs", include_str!("../../../stardocs/app/src/comment_merge.rs")),
    ("stardocs/app/src/comments_only.rs", include_str!("../../../stardocs/app/src/comments_only.rs")),
    ("stardocs/app/src/connect.rs", include_str!("../../../stardocs/app/src/connect.rs")),
    ("stardocs/app/src/corrections.rs", include_str!("../../../stardocs/app/src/corrections.rs")),
    ("stardocs/app/src/details.rs", include_str!("../../../stardocs/app/src/details.rs")),
    ("stardocs/app/src/dict.rs", include_str!("../../../stardocs/app/src/dict.rs")),
    ("stardocs/app/src/download.rs", include_str!("../../../stardocs/app/src/download.rs")),
    ("stardocs/app/src/find_row.rs", include_str!("../../../stardocs/app/src/find_row.rs")),
    ("stardocs/app/src/grammar.rs", include_str!("../../../stardocs/app/src/grammar.rs")),
    ("stardocs/app/src/host.rs", include_str!("../../../stardocs/app/src/host.rs")),
    ("stardocs/app/src/icons.rs", include_str!("../../../stardocs/app/src/icons.rs")),
    ("stardocs/app/src/image_options.rs", include_str!("../../../stardocs/app/src/image_options.rs")),
    ("stardocs/app/src/image_window.rs", include_str!("../../../stardocs/app/src/image_window.rs")),
    ("stardocs/app/src/joining.rs", include_str!("../../../stardocs/app/src/joining.rs")),
    ("stardocs/app/src/keys_out.rs", include_str!("../../../stardocs/app/src/keys_out.rs")),
    ("stardocs/app/src/lengths.rs", include_str!("../../../stardocs/app/src/lengths.rs")),
    ("stardocs/app/src/line_spacing.rs", include_str!("../../../stardocs/app/src/line_spacing.rs")),
    ("stardocs/app/src/link_window.rs", include_str!("../../../stardocs/app/src/link_window.rs")),
    ("stardocs/app/src/localfile.rs", include_str!("../../../stardocs/app/src/localfile.rs")),
    ("stardocs/app/src/looks.rs", include_str!("../../../stardocs/app/src/looks.rs")),
    ("stardocs/app/src/main.rs", include_str!("../../../stardocs/app/src/main.rs")),
    ("stardocs/app/src/mystyles.rs", include_str!("../../../stardocs/app/src/mystyles.rs")),
    ("stardocs/app/src/native.rs", include_str!("../../../stardocs/app/src/native.rs")),
    ("stardocs/app/src/native_stubs.rs", include_str!("../../../stardocs/app/src/native_stubs.rs")),
    ("stardocs/app/src/opening.rs", include_str!("../../../stardocs/app/src/opening.rs")),
    ("stardocs/app/src/own_format.rs", include_str!("../../../stardocs/app/src/own_format.rs")),
    ("stardocs/app/src/own_windows.rs", include_str!("../../../stardocs/app/src/own_windows.rs")),
    ("stardocs/app/src/own_word_menu.rs", include_str!("../../../stardocs/app/src/own_word_menu.rs")),
    ("stardocs/app/src/page_setup.rs", include_str!("../../../stardocs/app/src/page_setup.rs")),
    ("stardocs/app/src/paper_marks.rs", include_str!("../../../stardocs/app/src/paper_marks.rs")),
    ("stardocs/app/src/paragraph_window.rs", include_str!("../../../stardocs/app/src/paragraph_window.rs")),
    ("stardocs/app/src/pasting.rs", include_str!("../../../stardocs/app/src/pasting.rs")),
    ("stardocs/app/src/pdf_wait.rs", include_str!("../../../stardocs/app/src/pdf_wait.rs")),
    ("stardocs/app/src/prefs.rs", include_str!("../../../stardocs/app/src/prefs.rs")),
    ("stardocs/app/src/public.rs", include_str!("../../../stardocs/app/src/public.rs")),
    ("stardocs/app/src/save_answer.rs", include_str!("../../../stardocs/app/src/save_answer.rs")),
    ("stardocs/app/src/save_fallback.rs", include_str!("../../../stardocs/app/src/save_fallback.rs")),
    ("stardocs/app/src/saves.rs", include_str!("../../../stardocs/app/src/saves.rs")),
    ("stardocs/app/src/server.rs", include_str!("../../../stardocs/app/src/server.rs")),
    ("stardocs/app/src/serverfile.rs", include_str!("../../../stardocs/app/src/serverfile.rs")),
    ("stardocs/app/src/settings_window.rs", include_str!("../../../stardocs/app/src/settings_window.rs")),
    ("stardocs/app/src/share.rs", include_str!("../../../stardocs/app/src/share.rs")),
    ("stardocs/app/src/shell.rs", include_str!("../../../stardocs/app/src/shell.rs")),
    ("stardocs/app/src/shortcuts.rs", include_str!("../../../stardocs/app/src/shortcuts.rs")),
    ("stardocs/app/src/spelling_panel.rs", include_str!("../../../stardocs/app/src/spelling_panel.rs")),
    ("stardocs/app/src/style_match.rs", include_str!("../../../stardocs/app/src/style_match.rs")),
    ("stardocs/app/src/styles_panel.rs", include_str!("../../../stardocs/app/src/styles_panel.rs")),
    ("stardocs/app/src/synonyms.rs", include_str!("../../../stardocs/app/src/synonyms.rs")),
    ("stardocs/app/src/table_refusal.rs", include_str!("../../../stardocs/app/src/table_refusal.rs")),
    ("stardocs/app/src/template.rs", include_str!("../../../stardocs/app/src/template.rs")),
    ("stardocs/app/src/testhook.rs", include_str!("../../../stardocs/app/src/testhook.rs")),
    ("stardocs/app/src/theme.rs", include_str!("../../../stardocs/app/src/theme.rs")),
    ("stardocs/app/src/updates.rs", include_str!("../../../stardocs/app/src/updates.rs")),
    ("stardocs/app/src/versions.rs", include_str!("../../../stardocs/app/src/versions.rs")),
    ("stardocs/app/src/web.rs", include_str!("../../../stardocs/app/src/web.rs")),
    ("stardocs/app/src/web/font_store.rs", include_str!("../../../stardocs/app/src/web/font_store.rs")),
    ("stardocs/app/src/who.rs", include_str!("../../../stardocs/app/src/who.rs")),
    ("stardocs/app/src/without_names.rs", include_str!("../../../stardocs/app/src/without_names.rs")),
    ("stardocs/app/src/without_names_window.rs", include_str!("../../../stardocs/app/src/without_names_window.rs")),
    ("stardocs/app/src/wordcount.rs", include_str!("../../../stardocs/app/src/wordcount.rs")),
    ("stardocs/app/src/words.rs", include_str!("../../../stardocs/app/src/words.rs")),
];

fn docs_slides_files() -> Vec<(String, String)> {
    DOCS_SLIDES_SOURCES.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect()
}

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display())).flatten() {
        let p = e.path();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_dir() {
            if name != "tests" {
                walk_rs(&p, out);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") && !name.ends_with("_test.rs") {
            out.push(p);
        }
    }
}

/// With the whole repo present (CI, a laptop), every Docs and Slides source is in the list; on a build slot that
/// holds only starsheets and the named files, this has nothing to compare and passes.
#[test]
fn the_docs_slides_list_is_complete() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if !root.join("stardocs/app/src/shell.rs").exists() || !root.join("slides/app/src").exists() {
        return;
    }
    let mut on_disk: Vec<String> = Vec::new();
    for app in ["stardocs", "slides"] {
        let mut paths = Vec::new();
        walk_rs(&root.join(app).join("app/src"), &mut paths);
        on_disk.extend(paths.iter().map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/")));
    }
    on_disk.sort();
    let listed: Vec<String> = DOCS_SLIDES_SOURCES.iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(listed, on_disk, "DOCS_SLIDES_SOURCES is out of date: add or remove the files that differ");
}

/// Card 373 slice 2: Docs and Slides draw with their own bundled faces (Arimo, Noto Emoji, Inter) on top of the
/// house chain; no string they show may need a glyph none of them has.
#[test]
fn docs_and_slides_only_drawable_characters() {
    let files = docs_slides_files();
    assert!(files.iter().any(|(n, _)| n.ends_with("stardocs/app/src/shell.rs")), "no Docs source found: the scan is blind");
    assert!(files.iter().any(|(n, _)| n.starts_with("slides/")), "no Slides source found: the scan is blind");
    let mut has = font_check_with(&[
        include_bytes!("../../../stardocs/app/fonts/Arimo-Regular.ttf") as &[u8],
        include_bytes!("../../../stardocs/app/fonts/NotoEmoji-Regular.ttf") as &[u8],
        include_bytes!("../../../slides/app/fonts/Inter-Regular.ttf") as &[u8],
    ]);
    assert!(has('a') && !has('\u{10FFFF}'), "the font check is blind: it must draw 'a' and not U+10FFFF");
    // positive control: an emoji the bundled emoji font draws
    assert!(has('\u{1F44D}'), "the font check is blind: the thumbs up must be drawable");
    let found = problems(&files, &mut has);
    assert!(found.is_empty(), "docs/slides: {} problem(s): {}", found.len(), found.join(" ## "));
}

/// A `\u{...}` escape is read like the character itself, in a string and in a char literal, including emoji
/// beyond the first plane.
#[test]
fn unicode_escapes_are_checked_like_literal_characters() {
    let files = vec![("app/src/x.rs".to_string(), "fn a() { ui.label(\"fox \\u{1F98A}\"); let c = '\\u{1F327}'; }\n".to_string())];
    let got = problems(&files, &mut |c| c != '\u{1F98A}' && c != '\u{1F327}');
    assert_eq!(got.len(), 2, "{got:#?}");
    assert!(got.iter().any(|g| g.contains("U+1F98A")) && got.iter().any(|g| g.contains("U+1F327")), "{got:#?}");
}
