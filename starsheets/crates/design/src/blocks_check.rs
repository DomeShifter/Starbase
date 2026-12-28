//! The design-blocks check (card #70): new app code uses the shared pieces in `ui` instead of
//! sizing text by hand or building raw buttons and text boxes.
//!
//! It counts, per app source file, three kinds of hand-made UI:
//! - `text-size`: a text size written as a number (`.size(14.0)`, `FontId::proportional(13.0)`);
//! - `raw-button`: `Button::new(`, `.button(`, `.small_button(`;
//! - `raw-textbox`: `TextEdit::singleline(` / `multiline(`, `text_edit_singleline(` / `multiline(`;
//! - `raw-colour`: `Color32::from_rgb(` and the other `Color32::from_…` makers (house style: colours
//!   come from `deep_space` only);
//! - `raw-radius`: a corner written as a number (`CornerRadius::same(8)`, `.corner_radius(6`);
//! - `raw-shadow`: a hand-made `Shadow {` (use `deep_space::shadow`);
//! - `raw-loading`: `Spinner::new(`, `.spinner(`, a `"Loading…` string (house::loading comes in step 8);
//! - `ok-button`: an `"OK"` or `"Apply"` label (say the action: Save, Close, Dismiss);
//! - `raw-slider`: `egui::Slider::new(` (use `ui::Slider`, one slider look for every app);
//! - `raw-toast`: a hand-made bottom message (`toast_bg`, a `…_toast_area"`): use `ui::message_bar`.
//!
//! Every place that existed when the check came in is listed in `blocks-allow.txt` (file, kind,
//! count). The test fails only when a file has MORE than its allowance: use `ui::page_title`,
//! `ui::primary_button`, `ui::text_field`… (or a token size such as `text::BODY`) instead. When you
//! remove old ones, lower the number (`python3 testing/design_blocks_allow.py` rewrites the list).
//! Comment lines are skipped. The same counting lives in testing/design_blocks_allow.py.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const APP_DIRS: [&str; 3] = ["starsheets/app/src", "stardocs/app/src", "slides/app/src"];
/// Where only the person-palette kind is checked (the server hands out colours too).
const SERVER_DIR: &str = "starsheets/crates/server/src";

/// Where only hand-made text boxes are counted (card 583): the shared fields ask what becomes of the words.
const DESIGN_DIR: &str = "starsheets/crates/design/src";

/// What is counted in the file `rel`.
fn count_file(rel: &str, source: &str) -> BTreeMap<&'static str, usize> {
    let mut n = count_source(source);
    if rel.starts_with(DESIGN_DIR) {
        n.retain(|kind, _| *kind == "raw-textbox" && !rel.ends_with("/blocks_check.rs"));
    }
    n
}

/// Kinds that count only when a number follows the needle (`.size(14.0)`, not `.size(BODY)`).
const NUMBER_ONLY: [&str; 2] = ["text-size", "raw-radius"];

const KINDS: [(&str, &[&str]); 11] = [
    ("text-size", &[".size(", "FontId::proportional("]),
    ("raw-button", &["Button::new(", ".button(", ".small_button("]),
    ("raw-textbox", &["TextEdit::singleline(", "TextEdit::multiline(", "text_edit_singleline(", "text_edit_multiline("]),
    (
        "raw-colour",
        &[
            "Color32::from_rgb(",
            "Color32::from_rgba_unmultiplied(",
            "Color32::from_rgba_premultiplied(",
            "Color32::from_gray(",
            "Color32::from_black_alpha(",
            "Color32::from_white_alpha(",
            "Color32::from_hex(",
        ],
    ),
    ("raw-radius", &["CornerRadius::same(", ".corner_radius("]),
    ("raw-shadow", &["Shadow {"]),
    ("raw-loading", &["Spinner::new(", ".spinner(", "\"Loading"]),
    ("ok-button", &["\"OK\"", "\"Apply\""]),
    // a hand-made bottom message: use `ui::message_bar` (card "one Undo/toast message")
    ("raw-toast", &["toast_bg", "_toast_area\""]),
    // a hand-made list of person colours: use starbase_design::people (one colour per person)
    ("person-palette", &["[Color32; ", "] = [\"#"]),
    // a hand-styled slider: use starbase_design::ui::Slider (card #97 prep, one slider for every app)
    ("raw-slider", &["egui::Slider::new("]),
];

/// How often `kind` appears in one line of code.
fn count_in_line(kind: &str, needles: &[&str], line: &str) -> usize {
    needles
        .iter()
        .map(|needle| {
            line.match_indices(needle)
                .filter(|(at, _)| !NUMBER_ONLY.contains(&kind) || line[at + needle.len()..].starts_with(|c: char| c.is_ascii_digit()))
                // whole names only: `RadioButton::new(` is not `Button::new(` (2026-11-29, main went red on aitags.rs)
                .filter(|(at, _)| {
                    !needle.starts_with(|c: char| c.is_ascii_alphabetic()) || !line[..*at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                })
                .count()
        })
        .sum()
}

/// `(kind, count)` for one file's source.
fn count_source(source: &str) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::new();
    for line in source.lines() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        for (kind, needles) in KINDS {
            let n = count_in_line(kind, needles, line);
            if n > 0 {
                *out.entry(kind).or_insert(0) += n;
            }
        }
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[test]
fn line_counting() {
    let n = |s: &str| count_source(s).into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(",");
    assert_eq!(n(r#"RichText::new("x").size(14.0)"#), "text-size=1");
    assert_eq!(n(r#"RichText::new("x").size(house::BODY)"#), "");
    assert_eq!(n("egui::FontId::proportional(13.0)"), "text-size=1");
    assert_eq!(n(r#"ui.button("Go"); egui::Button::new("x")"#), "raw-button=2");
    assert_eq!(n("blocks::primary_button(look, \"New\")"), "");
    assert_eq!(n("egui::TextEdit::singleline(&mut s); ui.text_edit_multiline(&mut t)"), "raw-textbox=2");
    assert_eq!(n("// ui.button(\"old\")"), "");
    assert_eq!(n("egui::RadioButton::new(on, \"x\")"), "");
    assert_eq!(n("let r = ui.add(egui::Slider::new(&mut v, 0.0..=1.0)); ui::Slider::new(\"Volume\", 0.0, 1.0)"), "raw-slider=1");
    assert_eq!(n("Color32::from_rgb(1, 2, 3); egui::Color32::from_gray(9)"), "raw-colour=2");
    assert_eq!(n("rgb(deep_space::LIGHT.fill)"), "");
    assert_eq!(n("CornerRadius::same(8); .corner_radius(radius::LARGE)"), "raw-radius=1");
    assert_eq!(n("egui::epaint::Shadow { offset: [0, 2] }"), "raw-shadow=1");
    assert_eq!(n(r#"ui.spinner(); ui.label("Loading…")"#), "raw-loading=2");
    assert_eq!(n(r#"house::primary("OK")"#), "ok-button=1");
    assert_eq!(n(r#"house::primary("Okay")"#), "");
    assert_eq!(n(r#"house::actions(ui, &["Cancel", "Apply"])"#), "ok-button=1");
    assert_eq!(n("const DOTS: [Color32; 6] = ["), "person-palette=1");
    assert_eq!(n(r##"const C: [&str; 2] = ["#D93025", "#188038"];"##), "person-palette=1");
}

#[test]
fn a_hand_made_box_in_the_design_crate_is_seen() {
    let n = |rel: &str| count_file(rel, "ui.add(egui::TextEdit::multiline(&mut s)); ui.button(\"x\");").into_iter().collect::<Vec<_>>();
    assert_eq!(n("starsheets/crates/design/src/ui/x.rs"), [("raw-textbox", 1)]);
    assert_eq!(n("slides/app/src/x.rs"), [("raw-button", 1), ("raw-textbox", 1)]);
}

#[test]
fn no_new_hand_made_ui() {
    let root = repo_root();
    let allow_text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("blocks-allow.txt")).expect("blocks-allow.txt");
    let mut allow: BTreeMap<(String, String), usize> = BTreeMap::new();
    for line in allow_text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(parts.len(), 3, "bad line in blocks-allow.txt: {line}");
        allow.insert((parts[0].to_string(), parts[1].to_string()), parts[2].parse().expect("count"));
    }
    assert!(root.join(APP_DIRS[0]).is_dir(), "Sheets app sources not found from {}", root.display());
    let mut files = Vec::new();
    for dir in APP_DIRS.into_iter().chain([DESIGN_DIR]) {
        rust_files(&root.join(dir), &mut files);
    }
    let mut server = Vec::new();
    rust_files(&root.join(SERVER_DIR), &mut server);
    for file in &server {
        let Ok(source) = std::fs::read_to_string(file) else { continue };
        let n = count_source(&source).get("person-palette").copied().unwrap_or(0);
        assert_eq!(n, 0, "{}: a hand-made person palette; use starbase_design::people", file.display());
    }
    let mut checked = 0;
    let mut over = Vec::new();
    for file in files {
        let rel = file.strip_prefix(&root).unwrap_or(&file).to_string_lossy().replace('\\', "/");
        // Test files never draw UI for James; they name labels like "OK" to prove they are gone (card 324).
        if rel.ends_with("_tests.rs") || rel.ends_with("/tests.rs") {
            continue;
        }
        let Ok(source) = std::fs::read_to_string(&file) else { continue };
        checked += 1;
        for (kind, n) in count_file(&rel, &source) {
            let allowed = allow.get(&(rel.clone(), kind.to_string())).copied().unwrap_or(0);
            if n > allowed {
                over.push(format!("{rel}: {n} {kind} (allowed {allowed})"));
            }
        }
    }
    assert!(checked > 100, "only {checked} app files found: the check is not looking in the right place");
    assert!(
        over.is_empty(),
        "New hand-made UI (card #70, house style card 139). Use starbase_design::ui / house pieces (page_title, \
         primary_button, text_field, list_row, snackbar…), token sizes, deep_space colours and shadows, guide::radius, \
         and say the action instead of OK:\n  {}",
        over.join("\n  ")
    );
}

/// Card "One shared app header": the header's shared pieces (app icon + switcher, the account
/// picture and menu, Share) are drawn only by `starbase_design::header` / `account`. An app that
/// draws its own copy fails here: pass data to `header::two_line` instead.
/// Card 130: Drive's own header (Drive, Photos, Kanban, Notes) asks the design crate for the one app
/// switcher through this single call (the editors get it from `header::two_line`).
const SWITCHER_CALL: &str = "starbase_design::topbar::app_switcher(";

/// Card 155 follow-up: the account menu's rows too (one menu, Drive's, in every app).
const HEADER_ONLY: [&str; 9] = [
    "fn avatar(",
    "fn parse_colour(",
    "app_switcher(",
    "topbar::app_logo(",
    "Share with people or by link",
    "\"Hi, {",
    "fn paint_avatar(",
    "\"Sign out\"",
    "\"Sign-in and security…\"",
];

/// Card 155 follow-up (James 2026-12-01: Slides' File, Edit, View… were in another font): every
/// app's menu bar draws its titles through `header::menu_title`, the one font, size and padding.
#[test]
fn menu_bars_use_the_shared_title() {
    let root = repo_root();
    for f in ["starsheets/app/src/shell.rs", "stardocs/app/src/shell.rs", "slides/app/src/shell.rs"] {
        let src = std::fs::read_to_string(root.join(f)).unwrap_or_default();
        assert!(src.contains("header::menu_title("), "{f}: the menu bar must use starbase_design::header::menu_title");
        assert!(!src.contains("Part::AccountMenu"), "{f}: the account menu rows come from starbase_design::account");
    }
}

/// The HEADER_ONLY pieces on one line of app code. A call INTO the design crate by its full path
/// (`starbase_design::topbar::app_logo(`: an app asking for a logo) is allowed; drawing the piece
/// in the app is not.
fn header_only_hits(code: &str) -> Vec<&'static str> {
    let code = code.replace("starbase_design::topbar::app_logo(", "").replace(SWITCHER_CALL, "");
    HEADER_ONLY.into_iter().filter(|n| code.contains(n)).collect()
}

#[test]
fn header_check_allows_asking_the_design_crate_for_a_logo_but_not_hand_made_pieces() {
    assert!(header_only_hits("starbase_design::topbar::app_logo(slug, size)").is_empty());
    assert_eq!(header_only_hits("topbar::app_logo(slug, 40.0)"), ["topbar::app_logo("]);
    assert_eq!(header_only_hits("let sw = app_switcher(ui, look, None, \"x\");"), ["app_switcher("]);
    assert_eq!(header_only_hits("fn avatar(ui: &mut Ui) {"), ["fn avatar("]);
    assert_eq!(header_only_hits("x = starbase_design::topbar::app_logo(a, b); fn paint_avatar("), ["fn paint_avatar("]);
}

#[test]
fn header_pieces_live_in_the_design_crate() {
    let root = repo_root();
    let mut bad = Vec::new();
    for dir in APP_DIRS {
        let mut files = Vec::new();
        rust_files(&root.join(dir), &mut files);
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap_or_default();
            for (n, line) in src.lines().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") {
                    continue;
                }
                for needle in header_only_hits(code) {
                    {
                        bad.push(format!("{}:{}: {needle}", f.strip_prefix(&root).unwrap_or(&f).display(), n + 1));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "draw these through starbase_design::header / account, not in the app:\n{}", bad.join("\n"));
}

/// Card 130: ONE app switcher everywhere. Outside the design crate the switcher is called from exactly
/// one place (Drive's header, shared by its four screens); Drive has no grid or quick logos of its own.
#[test]
fn one_app_switcher_call_site_outside_the_design_crate() {
    let root = repo_root();
    let mut calls = Vec::new();
    for dir in APP_DIRS {
        let mut files = Vec::new();
        rust_files(&root.join(dir), &mut files);
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap_or_default();
            for (n, line) in src.lines().enumerate() {
                let code = line.trim_start();
                if !code.starts_with("//") && code.contains(SWITCHER_CALL) {
                    calls.push(format!("{}:{}", f.strip_prefix(&root).unwrap_or(&f).display(), n + 1));
                }
            }
        }
    }
    assert_eq!(calls.len(), 1, "exactly one app-switcher call site expected: {calls:?}");
    assert!(calls[0].contains("home/header.rs"), "the call lives in Drive's header: {calls:?}");
    let header = std::fs::read_to_string(root.join("app/src/home/header.rs")).unwrap_or_default();
    for gone in ["apps_grid", "fn paint_apps_mark", "fn app_button", "Other apps"] {
        assert!(!header.contains(gone), "Drive's own app grid / quick logos are gone: {gone}");
    }
}

/// Card 159 step E: sharing roles live in ONE place (`share_rule` and `ui::share_dialog::Kind`).
/// An app that defines its own `ROLES` / `ROLE_NAMES` list for sharing fails here (card 159).
/// The own-role definitions on one line of code (`const ROLES: ...`, `static ROLE_NAMES: ...`).
fn own_role_lists(code: &str) -> Vec<&'static str> {
    let code = code.trim_start();
    let code = code.strip_prefix("pub(crate) ").or_else(|| code.strip_prefix("pub(super) ")).or_else(|| code.strip_prefix("pub ")).unwrap_or(code);
    let Some(rest) = code.strip_prefix("const ").or_else(|| code.strip_prefix("static ")) else { return Vec::new() };
    ["ROLE_NAMES", "ROLES"].into_iter().filter(|n| rest.strip_prefix(n).is_some_and(|r| r.starts_with(':') || r.starts_with(' '))).collect()
}

#[test]
fn role_list_check_spots_own_lists_only() {
    assert_eq!(own_role_lists("const ROLES: [&str; 4] = [\"Viewer\"];"), ["ROLES"]);
    assert_eq!(own_role_lists("    pub(super) const ROLE_NAMES: [&str; 4] = [];"), ["ROLE_NAMES"]);
    assert_eq!(own_role_lists("static ROLES : &[&str] = &[];"), ["ROLES"]);
    assert!(own_role_lists("const ROLES_PER_PAGE: usize = 3;").is_empty());
    assert!(own_role_lists("let n = ROLES.len();").is_empty());
}

#[test]
fn no_app_defines_its_own_sharing_roles() {
    let root = repo_root();
    let mut bad = Vec::new();
    for dir in APP_DIRS {
        let mut files = Vec::new();
        rust_files(&root.join(dir), &mut files);
        for f in files {
            let rel = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
            let src = std::fs::read_to_string(&f).unwrap_or_default();
            for (n, line) in src.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for name in own_role_lists(line) {
                    bad.push(format!("{rel}:{}: {name}", n + 1));
                }
            }
        }
    }
    assert!(bad.is_empty(), "own sharing role lists; use starbase_design::share_rule / ui::share_dialog::Kind (card 159):\n{}", bad.join("\n"));
}

/// Card 589: one drop-down arrow. Whatever opens a menu shows `starbase_design::ui::Dropdown` or
/// `paint_dropdown_arrow`. A typed arrow, the `arrow_drop_down` icon, a filled shape painted by hand
/// or a `ComboBox` (which brings egui's own arrow) in app or design code fails here.
const ARROW_NEEDLES: [&str; 9] = ["▾", "▼", "⏷", "⌄", "\\u{25be}", "\\u{25bc}", "\"arrow_drop_down\"", "Shape::convex_polygon(", "ComboBox::from"];

/// (file, how many marks it may hold, why). None is a home-made drop-down arrow.
const ARROW_EXCEPTIONS: [(&str, usize, &str); 9] = [
    ("starsheets/crates/design/src/ui/dropdown.rs", 1, "the drop-down arrow itself"),
    ("starsheets/app/src/chartpanel.rs", 1, "fold arrow: opens a section, not a menu"),
    ("starsheets/crates/design/src/ui/version_history.rs", 2, "fold arrow of a version group, and a painted marker"),
    ("starsheets/crates/design/src/ui/fold_row.rs", 1, "fold arrow of a folded list row"),
    (
        "starsheets/crates/design/src/ui.rs",
        3,
        "fold arrow of the side menu's tree, the avatar's figure, and house_dropdown's ComboBox with the shared arrow",
    ),
    ("starsheets/crates/design/src/ui/calendar.rs", 1, "the month's ComboBox, with the shared arrow"),
    ("starsheets/crates/design/src/ui/people_picker.rs", 1, "the access ComboBox, with the shared arrow"),
    ("starsheets/crates/design/src/ui/photo_stack.rs", 2, "a picture of stacked photos"),
    ("starsheets/app/src/home/photos.rs", 1, "the play sign on a video"),
];

fn arrow_marks(line: &str) -> usize {
    if line.trim_start().starts_with("//") {
        return 0;
    }
    let code =
        line.split(" // ").next().unwrap_or(line).replace("\\u{25B", "\\u{25b").replace("\\u{25bE", "\\u{25be").replace("\\u{25bC", "\\u{25bc");
    ARROW_NEEDLES.iter().map(|n| code.matches(n).count()).sum()
}

#[test]
fn arrow_marks_are_counted() {
    for one in [
        r#"RichText::new("Open with  ▾")"#,
        r#"icon("arrow_drop_down")"#,
        r#"const A: &str = "\u{25be}";"#,
        r#"const A: &str = "\u{25BE}";"#,
        "p.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));",
        "egui::ComboBox::from_id_salt(1)",
    ] {
        assert_eq!(arrow_marks(one), 1, "{one}");
    }
    for none in [r#"icon("arrow_drop_down_circle")"#, "let x = 1; // a ▾ in a comment", "    /// the ▾ menu", "Dropdown::quiet(look, \"Zoom\")"] {
        assert_eq!(arrow_marks(none), 0, "{none}");
    }
}

/// What is wrong with the arrows of file `rel`, if anything.
fn arrow_fault(rel: &str, src: &str) -> Option<String> {
    let found: usize = src.lines().map(arrow_marks).sum();
    let may = ARROW_EXCEPTIONS.iter().find(|(p, ..)| *p == rel).map_or(0, |(_, n, _)| *n);
    let marks = src.lines().enumerate().filter(|(_, l)| arrow_marks(l) > 0).map(|(n, l)| format!("\n  {rel}:{}: {}", n + 1, l.trim()));
    (found != may).then(|| format!("{rel}: {found} marks, {may} allowed{}", marks.collect::<String>()))
}

#[test]
fn a_new_arrow_is_refused_also_in_a_file_with_an_exception() {
    let typed = "ui.button(\"Sort ▾\");\n";
    assert!(arrow_fault("stardocs/app/src/shell.rs", typed).is_some());
    assert!(arrow_fault("stardocs/app/src/shell.rs", "ui.button(\"Sort\");\n").is_none());
    let (rel, may, _) = ARROW_EXCEPTIONS[1];
    assert!(arrow_fault(rel, &typed.repeat(may)).is_none());
    assert!(arrow_fault(rel, &typed.repeat(may + 1)).is_some());
}

#[test]
fn one_drop_down_arrow() {
    let root = repo_root();
    let mut files = Vec::new();
    for dir in APP_DIRS.into_iter().chain(["starsheets/crates/design/src"]) {
        rust_files(&root.join(dir), &mut files);
    }
    let mut bad = Vec::new();
    let mut read = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        if rel.ends_with("_tests.rs") || rel.ends_with("/tests.rs") || rel.ends_with("blocks_check.rs") {
            continue;
        }
        bad.extend(arrow_fault(&rel, &std::fs::read_to_string(&f).unwrap_or_default()));
        read.push(rel);
    }
    for (path, ..) in ARROW_EXCEPTIONS {
        assert!(read.iter().any(|r| r == path), "{path} in ARROW_EXCEPTIONS is gone: take it out");
    }
    assert!(
        bad.is_empty(),
        "A home-made drop-down arrow (card 589): use starbase_design::ui::Dropdown, dropdown_menu or paint_dropdown_arrow. \
         Something that is not a drop-down arrow goes in ARROW_EXCEPTIONS with its reason (fewer marks: lower the number):\n{}",
        bad.join("\n")
    );
}

/// Card 639: files that still have a Keyboard shortcuts list of their own. The list may only get shorter.
/// `cmdsearch` draws Drive's; there the keys of the photo grid count on that box.
const OWN_SHORTCUTS: [&str; 2] = ["starsheets/app/src/home/photo_edit/mod.rs", "starsheets/crates/cmdsearch/src/lib.rs"];

/// The window's title written out, instead of `menus::SHORTCUTS.name`. A row in an app's menu table
/// (`Cmd("…")`) is that app's own menu check's business.
fn writes_shortcuts_itself(src: &str) -> bool {
    // Written out, as `menus` isn't there without egui; `menus_tests` holds the two together.
    let title = "\"Keyboard shortcuts\"";
    working_code(src).into_iter().any(|l| l.contains(title) && !l.contains(&format!("Cmd({title}")))
}

#[test]
fn one_keyboard_shortcuts_window() {
    assert!(writes_shortcuts_itself("    house::dialog(ctx, \"mine\", 592.0, \"Keyboard shortcuts\", None, |ui| {"));
    assert!(!writes_shortcuts_itself("/// \"Keyboard shortcuts\"\nc(\"help.shortcuts\", \"Help › Keyboard shortcuts\", \"Ctrl+/\"),"));
    assert!(!writes_shortcuts_itself("Cmd(\"Keyboard shortcuts\", \"x.shortcuts\", NO, \"Ctrl+/\"),"));
    assert!(!writes_shortcuts_itself("fn a() {}\n#[cfg(test)]\nmod tests {\n    has(\"Keyboard shortcuts\");\n}\n"), "a file's own tests");
    let root = repo_root();
    let mut files = Vec::new();
    for dir in APP_DIRS.into_iter().chain(["starsheets/crates/cmdsearch/src"]) {
        rust_files(&root.join(dir), &mut files);
    }
    let mut own: Vec<String> = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        if !rel.ends_with("tests.rs") && writes_shortcuts_itself(&std::fs::read_to_string(&f).unwrap_or_default()) {
            own.push(rel);
        }
    }
    assert_eq!(
        own, OWN_SHORTCUTS,
        "use starbase_design::ui::ShortcutsWindow and menus::SHORTCUTS; a file that no longer has its own goes off the list"
    );
}

/// Card 645: windows that draw their own frame, with how many. A new window uses `ui::PickForm` (or
/// `ui::pick_dialog`), which knows Enter, Escape, a click outside and where the keyboard goes afterwards.
/// The list may only get shorter: a window that moved to the form goes off it.
const OWN_WINDOWS: [(&str, usize); 11] = [
    ("slides/app/src/connect.rs", 1),
    ("slides/app/src/dialogs.rs", 1),
    ("stardocs/app/src/connect.rs", 1),
    ("stardocs/app/src/shell.rs", 2),
    ("stardocs/app/src/versions.rs", 1),
    ("stardocs/app/src/wordcount.rs", 1),
    ("starsheets/app/src/filebrowser.rs", 1),
    ("starsheets/app/src/house.rs", 1),
    ("starsheets/crates/cmdsearch/src/lib.rs", 1),
    ("starsheets/crates/design/src/about.rs", 1),
    ("starsheets/crates/design/src/ui.rs", 2),
];

const WINDOW_CALLS: [&str; 2] = ["Modal::new(", "Window::new("];

/// The files that open a window of their own, and how many. Tests and the shared pieces in `ui/` don't count.
fn own_windows(files: &[(String, String)]) -> Vec<(&str, usize)> {
    let count = |src: &str| -> usize { working_code(src).into_iter().map(|l| count_in_line("own-window", &WINDOW_CALLS, l)).sum() };
    let shared = |rel: &str| rel.starts_with("starsheets/crates/design/src/ui/") || rel.ends_with("tests.rs") || rel.contains("/tests/");
    let mut own: Vec<(&str, usize)> =
        files.iter().filter(|(rel, _)| !shared(rel)).map(|(rel, src)| (rel.as_str(), count(src))).filter(|(_, n)| *n > 0).collect();
    own.sort_unstable();
    own
}

#[test]
fn own_windows_are_seen() {
    let of = |rel: &str, src: &str| own_windows(&[(rel.to_string(), src.to_string())]).first().map_or(0, |(_, n)| *n);
    let app = "stardocs/app/src/new.rs";
    assert_eq!(of(app, "let m = egui::Modal::new(id).show(ctx, |ui| ());\nuse egui::Window;\nWindow::new(\"x\")"), 2);
    assert_eq!(of(app, "// egui::Modal::new(id)\nShortcutsWindow::new()"), 0);
    assert_eq!(of(app, "fn a() {}\n#[cfg(test)]\nmod tests {\n    egui::Modal::new(id)\n}\n"), 0);
    assert_eq!(of("stardocs/app/src/new_tests.rs", "egui::Modal::new(id)"), 0);
    assert_eq!(of("starsheets/crates/design/src/ui/pick_dialog.rs", "egui::Modal::new(id)"), 0);
}

#[test]
fn no_new_window_of_its_own() {
    let root = repo_root();
    let mut paths = Vec::new();
    for dir in APP_DIRS.into_iter().chain(["starsheets/crates"]) {
        rust_files(&root.join(dir), &mut paths);
    }
    let read = |f: &PathBuf| {
        let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().replace('\\', "/");
        (rel, std::fs::read_to_string(f).unwrap_or_default())
    };
    let files: Vec<(String, String)> = paths.iter().map(read).filter(|(rel, _)| !rel.ends_with("blocks_check.rs")).collect();
    assert_eq!(
        own_windows(&files),
        OWN_WINDOWS,
        "left: windows with a frame of their own; right: the known ones (OWN_WINDOWS). A new one: draw it with \
         starbase_design::ui::PickForm. One that is gone: lower its number or take it off the list."
    );
}

/// Card 639: public pieces of `ui` that nothing but tests calls, with what is to become of them. A shared
/// piece that no app uses is how the apps came to draw their own: make the app use it in the same change.
/// The list may only get shorter; a new piece may go on it only with the number of the card that will use it.
const NO_CALLER: [(&str, &str); 12] = [
    ("back_bounds", "tells the tests how far a stack of photos reaches"),
    ("binned_page", "for the editors, when the open file is in the Bin"),
    ("changed_tint", "older than this list"),
    ("confirm_dialog", "older than this list: the apps use the one that also says where its buttons are"),
    ("day_heading", "older than this list"),
    ("dialog_footer_left", "older than this list"),
    ("editor_fill", "tells the tests the message bar's colour"),
    ("info_card", "older than this list"),
    ("info_row", "older than this list"),
    ("last_char", "tells the tests where a text was cut"),
    ("secs_day_words_at", "older than this list"),
    ("split_footer", "older than this list"),
];

/// The code lines of `src` without comments, `mod` and `pub use` lines (they name a piece without using
/// it) and test modules.
fn working_code(src: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut in_tests, mut before) = (false, "");
    for line in src.lines() {
        if in_tests {
            in_tests = !line.starts_with('}');
        } else if before == "#[cfg(test)]" && line.starts_with("mod ") && line.trim_end().ends_with('{') {
            in_tests = true;
        } else if !["//", "mod ", "pub mod ", "pub use "].iter().any(|p| line.trim_start().starts_with(p)) {
            out.push(line);
        }
        before = line;
    }
    out
}

fn words(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty())
}

/// The name of the public function a line starts.
fn public_fn(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("pub ")?;
    words(rest.strip_prefix("const ").unwrap_or(rest).strip_prefix("fn ")?).next()
}

/// The public functions of the files called `ui…` that no working code names, from `(file, source)`.
fn without_caller(files: &[(String, String)]) -> Vec<String> {
    let mut named: BTreeMap<&str, usize> = BTreeMap::new();
    let mut made: BTreeMap<&str, usize> = BTreeMap::new();
    for (rel, src) in files {
        for line in working_code(src) {
            words(line).for_each(|w| *named.entry(w).or_default() += 1);
            if let Some(name) = public_fn(line).filter(|_| rel.starts_with("starsheets/crates/design/src/ui")) {
                *made.entry(name).or_default() += 1;
            }
        }
    }
    made.into_iter().filter(|(name, n)| named.get(name).is_none_or(|m| m <= n)).map(|(name, _)| name.to_string()).collect()
}

#[test]
fn a_piece_without_a_caller_is_seen() {
    let ui = |s: &str| ("starsheets/crates/design/src/ui/x.rs".to_string(), s.to_string());
    let app = |s: &str| ("stardocs/app/src/x.rs".to_string(), s.to_string());
    let piece = "/// [`thing`] is nice\npub fn thing(ui: &mut Ui) {\n}\n#[cfg(test)]\nmod tests {\n    thing(ui);\n}\n";
    assert_eq!(without_caller(&[ui(piece), ui("pub use x::thing;"), app("// thing(ui)")]), ["thing"]);
    assert!(without_caller(&[ui(piece), app("ui::thing(ui);")]).is_empty());
    assert!(without_caller(&[ui(&format!("{piece}fn more() {{\n    thing(ui);\n}}"))]).is_empty(), "code after the tests counts");
}

#[test]
fn every_shared_piece_has_a_caller() {
    let root = repo_root();
    let mut paths = Vec::new();
    for dir in APP_DIRS.into_iter().chain(["starsheets/crates"]) {
        rust_files(&root.join(dir), &mut paths);
    }
    let mut files = Vec::new();
    for f in paths {
        let rel = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        // `pointer_check.rs` and `browser_frames.rs` hold the tests' own helpers.
        let helper = ["blocks_check.rs", "ui/pointer_check.rs", "ui/browser_frames.rs"].iter().any(|f| rel.ends_with(f));
        if !rel.ends_with("tests.rs") && !rel.contains("/tests/") && !helper {
            files.push((rel, std::fs::read_to_string(&f).unwrap_or_default()));
        }
    }
    assert!(files.len() > 400, "only {} files found: the check is not looking in the right place", files.len());
    let known: Vec<&str> = NO_CALLER.iter().map(|(n, _)| *n).collect();
    assert_eq!(
        without_caller(&files),
        known,
        "left: the shared pieces nothing calls; right: the known ones (NO_CALLER). A new one: let an app use it in this change. \
         One that has a caller now, or is gone: take it off the list."
    );
}
