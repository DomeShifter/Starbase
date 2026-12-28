//! The window's behaviour, tested natively without a browser: our `Shell` over WordCraft's page,
//! driven through egui_kittest's accessibility tree (no GPU, no pictures).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use egui::{Event, Key, Modifiers, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::{Value, json};
use wordcraft_engine::Session;
use wordcraft_ui_egui::{HostChrome, Services, WordApp};

use crate::shell::Shell;

/// A blank Docs-style document in our window, as web.rs sets it up (no server, no host).
pub(crate) struct Win {
    pub(crate) app: WordApp,
    pub(crate) shell: Shell,
    /// Where the buttons are with no menu open: the toolbar's (see [`entry`]).
    toolbar: Vec<egui::Rect>,
    /// Whether the engine was told to draw dark pages, as it stood when it drew the last frame.
    pub(crate) drawn_dark: bool,
}

impl Win {
    pub(crate) fn state(&mut self) -> Value {
        self.shell.test_state(&mut self.app, None)
    }
    pub(crate) fn view(&mut self, key: &str) -> Value {
        self.app.run("view.state", json!({})).unwrap()[key].clone()
    }
}

pub(crate) fn window(width: f32) -> Harness<'static, Win> {
    let mut doc = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_defaults(&mut doc);
    let mut services = Services::default();
    crate::pasting::wire(&mut services);
    let mut app = WordApp::new(Session::new(doc), services).with_chrome(HostChrome { title_bar: false, ribbon: false, status_bar: false });
    app.ui.language = "en".into();
    crate::looks::apply(&mut app);
    app.autosave = false;
    let win = Win { app, shell: Shell::default(), toolbar: Vec::new(), drawn_dark: false };
    let mut h = Harness::builder().with_size(egui::vec2(width, 900.0)).build_ui_state(
        |ui, w: &mut Win| {
            starbase_design::header::note_root(ui);
            egui_extras::install_image_loaders(ui.ctx());
            w.shell.before_engine(&mut w.app, ui.ctx(), None);
            w.shell.before_keys(&w.app, ui.ctx());
            w.app.logic(ui.ctx());
            w.shell.ui(&mut w.app, ui, None);
            w.drawn_dark = w.app.session.view.dark_mode;
            w.app.ui(ui);
            crate::pasting::end_frame();
        },
        win,
    );
    steps(&mut h, 6);
    remember_toolbar(&mut h);
    h
}

/// Notes where the buttons are with no menu open (the toolbar's), for [`entry`]; again after
/// the toolbar changes (a selected picture's tools).
fn remember_toolbar(h: &mut Harness<'static, Win>) {
    steps(h, 2);
    let toolbar = h.query_all(By::new().role(Role::Button)).map(|n| n.rect()).collect();
    h.state_mut().toolbar = toolbar;
}

/// Runs frames, passing input through WordCraft's raw input hook as the web runner does.
pub(crate) fn steps(h: &mut Harness<'static, Win>, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        let ctx = h.ctx.clone();
        h.state_mut().app.raw_input_hook(&ctx, &mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

/// Clicks the control named `label` exactly.
pub(crate) fn click(h: &mut Harness<'static, Win>, label: &str) {
    h.get(By::new().label(label)).click();
    steps(h, 3);
}

/// Clicks the one control whose name contains `part` (a menu tick, a two-line item).
fn click_containing(h: &mut Harness<'static, Win>, part: &str) {
    h.get(By::new().label_contains(part)).click();
    steps(h, 3);
}

pub(crate) fn keys(h: &mut Harness<'static, Win>, modifiers: Modifiers, key: Key) {
    h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    steps(h, 1);
    h.input_mut().events.push(Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers });
    steps(h, 2);
}

pub(crate) fn type_text(h: &mut Harness<'static, Win>, text: &str) {
    h.input_mut().events.push(Event::Text(text.into()));
    steps(h, 3);
}

pub(crate) fn body_text(h: &mut Harness<'static, Win>) -> String {
    h.state().app.session.doc.plain_text(wordcraft_doc::StoryRef::Body)
}

#[test]
fn view_show_outline_turns_the_outline_on_and_off() {
    let mut h = window(1400.0);
    assert_eq!(h.state_mut().view("navPane"), false);
    click(&mut h, "View");
    click_containing(&mut h, "Show outline");
    assert_eq!(h.state_mut().view("navPane"), true);
    click(&mut h, "View");
    click_containing(&mut h, "Show outline");
    assert_eq!(h.state_mut().view("navPane"), false);
}

#[test]
fn insert_table_grid_inserts_a_table() {
    let mut h = window(1400.0);
    click(&mut h, "Insert");
    click(&mut h, "Table");
    click(&mut h, "Table size");
    let doc = &h.state().app.session.doc;
    let tables = doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().filter(|b| b.as_table().is_some()).count();
    assert_eq!(tables, 1, "the grid inserted one table");
}

#[test]
fn mode_box_switches_to_suggesting() {
    let mut h = window(1400.0);
    assert_eq!(h.state_mut().state()["mode"], "editing");
    h.get(By::new().label_contains("Editing")).click();
    steps(&mut h, 3);
    // Card 575: the menu is as wide as its words need, not as the window.
    let row = h.get(By::new().label_contains("Edits become suggestions")).rect();
    assert!((280.0..340.0).contains(&row.width()), "a menu row is {row:?}");
    click_containing(&mut h, "Edits become suggestions");
    assert!(h.state().app.session.doc.settings.track_changes);
    assert_eq!(h.state_mut().state()["mode"], "suggesting");
}

#[test]
fn shortcuts_toggle_compact_and_open_the_shortcuts_list() {
    let mut h = window(1400.0);
    assert_eq!(h.state_mut().state()["compact"], false);
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    assert_eq!(h.state_mut().state()["compact"], true);
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    assert_eq!(h.state_mut().state()["compact"], false);
    keys(&mut h, Modifiers::COMMAND, Key::Slash);
    assert_eq!(h.state_mut().state()["dialogs"]["shortcuts"], true);
}

#[test]
fn search_the_menus_in_docs_finds_commands_and_shows_no_sentences() {
    // Card 396: the shared search box gained a sentence line for Sheets; Docs passes none, so it must look as before.
    let mut h = window(1400.0);
    keys(&mut h, Modifiers::ALT, Key::Slash);
    type_text(&mut h, "find");
    let s = h.state_mut().state()["cmdsearch"].clone();
    assert_eq!(s["open"], true, "{s}");
    let results = s["results"].as_array().unwrap();
    assert!(!results.is_empty(), "'find' finds commands: {s}");
    let hints = s["hints"].as_array().unwrap();
    assert_eq!(hints.len(), results.len(), "one hint slot per row: {s}");
    assert!(hints.iter().all(|x| x == ""), "Docs shows no sentence under any row: {s}");
}

#[test]
fn toolbar_fits_at_1440_and_moves_groups_into_the_more_menu_when_narrower() {
    // Like Google Docs, every group shows at 1440 px (1400 before card 589, which keeps room for the longest mode word); narrower windows put the last ones in ⋮.
    let mut wide = window(WIDE);
    let t = wide.state_mut().state()["toolbar"].clone();
    assert_eq!(t["groupsInMoreMenu"], 0, "{t}");
    assert!(wide.query(By::new().role(Role::Button).label("More")).is_none(), "no ⋮ button at 1440 px");
    for width in [1100.0, 900.0] {
        let mut narrow = window(width);
        let more = narrow.state_mut().state()["toolbar"]["groupsInMoreMenu"].as_u64().unwrap();
        assert!(more > 0, "at {width} px some groups are in the ⋮ menu");
        assert!(narrow.query(By::new().role(Role::Button).label("More")).is_some(), "the ⋮ button is shown");
    }
}

/// A window wide enough for every group of tools: the toolbar keeps room for the longest mode word (card 589).
const WIDE: f32 = 1440.0;

/// Card 589: the mode box hugs its word, but the toolbar decides what fits as if the longest of
/// Editing, Suggesting and Viewing stood there: the same tools are shown in all three modes.
#[test]
fn the_same_tools_are_shown_in_every_mode() {
    use crate::shell::{Mode, set_mode};
    // 1200, 1280 and 1920, and every width between 1200 and 1300 (where a group's edge falls depends on the font).
    let widths = (1200..=1300).step_by(4).chain([1280, 1920]).map(|w| w as f32);
    for width in widths {
        let mut seen = Vec::new();
        for mode in [Mode::Editing, Mode::Suggesting, Mode::Viewing] {
            let mut h = window(width);
            set_mode(&mut h.state_mut().app, mode);
            steps(&mut h, 6);
            let more = h.state_mut().state()["toolbar"]["groupsInMoreMenu"].as_u64().unwrap();
            seen.push((mode as u8, more));
        }
        assert!(seen.iter().all(|(_, m)| *m == seen[0].1), "at {width} px the tools in the More menu change with the mode: {seen:?}");
    }
}

fn font_size(h: &mut Harness<'static, Win>) -> Value {
    h.state_mut().app.run("format.state", json!({})).unwrap()["size"].clone()
}

#[test]
fn typing_in_the_font_size_box_sets_the_size() {
    let mut h = window(1400.0);
    assert_eq!(font_size(&mut h), json!(12.0));
    h.get(By::new().label("Font size")).focus();
    steps(&mut h, 3);
    assert!(h.query(By::new().label("14")).is_some(), "the size list opens under the box");
    type_text(&mut h, "13");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(font_size(&mut h), json!(13.0));
    assert!(h.query(By::new().label("14")).is_none(), "Enter closes the list");
    type_text(&mut h, "after");
    assert!(body_text(&mut h).contains("after"), "the page has the keyboard again");
    // Out of range: nothing changes.
    h.get(By::new().label("Font size")).focus();
    steps(&mut h, 3);
    type_text(&mut h, "999");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(font_size(&mut h), json!(13.0));
}

/// Card 646: the page moves the caret on the press and the box loses the keyboard on the release, so a size
/// that nobody confirmed was given to the text that was clicked.
#[test]
fn a_size_typed_and_then_a_click_on_the_page_changes_nothing() {
    let mut h = window(1400.0);
    type_text(&mut h, "First");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    type_text(&mut h, "Second");
    h.get(By::new().label("Font size")).focus();
    steps(&mut h, 3);
    type_text(&mut h, "40");
    let page = h.state().app.canvas.page_rects[0];
    let pos = egui::pos2(page.right() - 120.0, page.top() + 300.0);
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(&mut h, 1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        steps(&mut h, 2);
    }
    steps(&mut h, 3);
    assert_eq!(font_size(&mut h), json!(12.0));
    type_text(&mut h, "after");
    assert!(body_text(&mut h).contains("after"), "the click went to the page");
}

#[test]
fn the_font_size_list_still_works() {
    let mut h = window(1400.0);
    h.get(By::new().label("Font size")).focus();
    steps(&mut h, 3);
    click(&mut h, "18");
    assert_eq!(font_size(&mut h), json!(18.0));
}

#[test]
fn own_commands_run_through_the_test_hook() {
    let mut h = window(1400.0);
    let Win { app, shell, .. } = h.state_mut();
    assert_eq!(shell.test_command(app, None, "stardocs.words", json!({})), Ok(json!(true)));
    assert!(shell.test_command(app, None, "format.bold", json!({})).is_err(), "only StarDocs' own commands");
    steps(&mut h, 2);
    // The details bar starts on (never stored = on), so the command turns it off.
    assert_eq!(h.state_mut().state()["wordCountShown"], false);
}

#[test]
fn bold_button_makes_typed_text_bold() {
    let mut h = window(1400.0);
    click(&mut h, "Bold (Ctrl+B)");
    type_text(&mut h, "strong");
    let f = h.state_mut().app.run("format.state", json!({})).unwrap();
    assert_eq!(f["bold"], true, "{f}");
}

#[test]
fn ctrl_b_i_u_format_the_selection() {
    let mut h = window(1400.0);
    type_text(&mut h, "plain words");
    run(&mut h, "select.all", json!({}));
    for key in [Key::B, Key::I, Key::U] {
        keys(&mut h, Modifiers::COMMAND, key);
    }
    let f = h.state_mut().app.run("format.state", json!({})).unwrap();
    assert_eq!((f["bold"].clone(), f["italic"].clone(), f["underline"].as_bool().is_some_and(|u| u)), (json!(true), json!(true), true), "{f}");
    keys(&mut h, Modifiers::COMMAND, Key::Z);
    let f = h.state_mut().app.run("format.state", json!({})).unwrap();
    assert_ne!(f["underline"], json!(true), "Ctrl+Z undoes the underline: {f}");
}

#[test]
fn toolbar_click_gives_the_keyboard_back_to_the_page() {
    let mut h = window(1400.0);
    click(&mut h, "Italic (Ctrl+I)");
    type_text(&mut h, "typed after a toolbar click");
    assert!(body_text(&mut h).contains("typed after a toolbar click"), "the page has the keyboard");
}

// Menu entries for WordCraft commands (gap list batch 1). Each test opens the menus as a person
// would and checks the document changed.

/// The open menu's entry worded `label`. A menu entry is named "wording shortcut", and some
/// toolbar buttons share Docs' wording ("Increase font size"), so buttons already on screen
/// before any menu opened don't count.
pub(crate) fn entry<'a>(h: &'a Harness<'static, Win>, label: &str) -> egui_kittest::Node<'a> {
    let toolbar = &h.state().toolbar;
    // The switch at the top of the character panel has the names of the two menu rows.
    let picker = h.state().shell.characters.picker.rect();
    let panel = |r: egui::Rect| picker.is_some_and(|p| p.contains_rect(r) && r.top() < p.top() + 48.0);
    let named = |n: &egui_kittest::Node<'_>| {
        let l = n.accesskit_node().label().unwrap_or_default();
        let l = l.trim();
        l == label
            || l.strip_prefix(label)
                .and_then(|rest| rest.strip_prefix(' '))
                .is_some_and(|keys| ["Ctrl", "Alt", "Shift", "F11"].iter().any(|k| keys.starts_with(k)))
    };
    let mut found: Vec<_> =
        h.query_all(By::new().role(Role::Button)).filter(|n| named(n) && !toolbar.contains(&n.rect()) && !panel(n.rect())).collect();
    assert_eq!(found.len(), 1, "one menu entry worded {label:?}");
    found.pop().unwrap()
}

/// Opens `path` one menu level at a time ("Format", "Table", …), clicking the last entry too.
pub(crate) fn menu(h: &mut Harness<'static, Win>, path: &[&str]) {
    click(h, path[0]);
    for label in &path[1..] {
        entry(h, label).click();
        steps(h, 3);
    }
}

/// Whether the open menu's entry worded `label` is greyed out.
pub(crate) fn is_greyed(h: &Harness<'static, Win>, label: &str) -> bool {
    entry(h, label).accesskit_node().is_disabled()
}

pub(crate) fn close_menus(h: &mut Harness<'static, Win>) {
    keys(h, Modifiers::NONE, Key::Escape);
}

pub(crate) fn run(h: &mut Harness<'static, Win>, id: &str, p: Value) {
    h.state_mut().app.run(id, p).unwrap();
    steps(h, 2);
}

/// The first table's (rows, columns, a row pinned as a header).
fn table_shape(h: &Harness<'static, Win>) -> Option<(usize, usize, bool)> {
    let doc = &h.state().app.session.doc;
    let t = doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().find_map(|b| b.as_table())?;
    Some((t.rows.len(), t.grid.len(), t.rows.iter().any(|r| r.props.header)))
}

fn para(h: &Harness<'static, Win>) -> wordcraft_doc::resolve::ResolvedPara {
    wordcraft_engine::cmd::para::selection_para(&h.state().app.session)
}

#[test]
fn every_menu_command_is_a_wordcraft_or_stardocs_command() {
    use crate::shell::Item;
    fn walk(items: &[Item], s: &Session, bad: &mut Vec<String>) {
        for item in items {
            match item {
                Item::Cmd(_, id, _, _) | Item::Toggle(_, id, _, _) | Item::Flip(_, _, id, _) | Item::Choice(_, id, _) => {
                    // WordCraft's window commands (not in the engine's registry) the menus use.
                    let window = matches!(*id, "ui.crop" | "ui.changePicture");
                    if !(window || id.starts_with("stardocs.") || id.starts_with("ui.dialog:") || s.registry.get(id).is_some()) {
                        bad.push((*id).to_string());
                    }
                }
                Item::Sub(_, sub) => walk(sub, s, bad),
                _ => {}
            }
        }
    }
    let h = window(1400.0);
    let mut bad = Vec::new();
    for (_, items) in crate::shell::MENUS {
        walk(items, &h.state().app.session, &mut bad);
    }
    assert!(bad.is_empty(), "unknown commands in the menus: {bad:?}");
}

#[test]
fn format_table_is_greyed_outside_a_table_and_edits_the_table_inside_one() {
    let mut h = window(1400.0);
    menu(&mut h, &["Format", "Table"]);
    for label in ["Insert row above", "Delete table", "Merge cells", "Table properties"] {
        assert!(is_greyed(&h, label), "{label} is greyed outside a table");
    }
    close_menus(&mut h);
    run(&mut h, "insert.table", json!({"rows": 2, "cols": 2}));
    assert_eq!(table_shape(&h), Some((2, 2, false)));
    menu(&mut h, &["Format", "Table"]);
    assert!(!is_greyed(&h, "Insert row above"), "enabled in a table");
    assert!(is_greyed(&h, "Merge cells"), "one cell: nothing to merge");
    entry(&h, "Insert row below").click();
    steps(&mut h, 3);
    assert_eq!(table_shape(&h), Some((3, 2, false)));
    menu(&mut h, &["Format", "Table", "Insert column right"]);
    assert_eq!(table_shape(&h), Some((3, 3, false)));
    menu(&mut h, &["Format", "Table", "Delete row"]);
    menu(&mut h, &["Format", "Table", "Delete column"]);
    assert_eq!(table_shape(&h), Some((2, 2, false)));
    menu(&mut h, &["Format", "Table", "Pin header row"]);
    assert_eq!(table_shape(&h), Some((2, 2, true)));
    menu(&mut h, &["Format", "Table", "Table properties"]);
    assert_eq!(h.state_mut().state()["dialogs"]["wordcraft"], true, "Table properties opens WordCraft's dialog");
    h.state_mut().app.dialog = None;
    steps(&mut h, 2);
    menu(&mut h, &["Format", "Table", "Delete table"]);
    assert_eq!(table_shape(&h), None);
}

#[test]
fn format_text_size_and_capitalisation() {
    let mut h = window(1400.0);
    type_text(&mut h, "hello world");
    run(&mut h, "select.all", json!({}));
    menu(&mut h, &["Format", "Text", "Capitalisation", "UPPERCASE"]);
    assert!(body_text(&mut h).contains("HELLO WORLD"), "{}", body_text(&mut h));
    menu(&mut h, &["Format", "Text", "Capitalisation", "Title Case"]);
    assert!(body_text(&mut h).contains("Hello World"), "{}", body_text(&mut h));
    menu(&mut h, &["Format", "Text", "Size", "Increase font size"]);
    assert_eq!(font_size(&mut h), json!(13.0));
    // Docs' keys: one point at a time.
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Period);
    assert_eq!(font_size(&mut h), json!(14.0));
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Comma);
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Comma);
    assert_eq!(font_size(&mut h), json!(12.0));
}

#[test]
fn paragraph_styles_reach_heading_6_and_update_to_match() {
    let mut h = window(1400.0);
    let style =
        |h: &mut Harness<'static, Win>| h.state_mut().app.run("format.state", json!({})).unwrap()["styleName"].as_str().map(str::to_lowercase);
    menu(&mut h, &["Format", "Paragraph styles", "Heading 6", "Apply 'Heading 6'"]);
    assert_eq!(style(&mut h).as_deref(), Some("heading 6"));
    keys(&mut h, Modifiers::COMMAND | Modifiers::ALT, Key::Num4);
    assert_eq!(style(&mut h).as_deref(), Some("heading 4"));
    type_text(&mut h, "Title words");
    run(&mut h, "select.all", json!({}));
    run(&mut h, "format.underline", json!({}));
    menu(&mut h, &["Format", "Paragraph styles", "Heading 4", "Update 'Heading 4' to match"]);
    let doc = &h.state().app.session.doc;
    let h4 = doc.styles.find("Heading 4").unwrap();
    assert!(h4.chr.underline.is_some(), "Heading 4 now underlines: {:?}", h4.chr);
}

#[test]
fn line_and_paragraph_spacing_quick_items() {
    let mut h = window(1400.0);
    type_text(&mut h, "spacing");
    assert!(para(&h).space_before <= 0.0);
    menu(&mut h, &["Format", "Line and paragraph spacing", "Add space before paragraph"]);
    assert!(para(&h).space_before > 0.0);
    menu(&mut h, &["Format", "Line and paragraph spacing", "Remove space before paragraph"]);
    assert!(para(&h).space_before <= 0.0);
    let after = para(&h).space_after > 0.0;
    let label = if after { "Remove space after paragraph" } else { "Add space after paragraph" };
    menu(&mut h, &["Format", "Line and paragraph spacing", label]);
    assert_eq!(para(&h).space_after > 0.0, !after);
    assert!(!para(&h).keep_next && !para(&h).keep_lines);
    menu(&mut h, &["Format", "Line and paragraph spacing", "Keep with next"]);
    menu(&mut h, &["Format", "Line and paragraph spacing", "Keep lines together"]);
    assert!(para(&h).keep_next && para(&h).keep_lines);
}

#[test]
fn bullets_and_numbering_styles_and_restart_numbering() {
    let mut h = window(1400.0);
    type_text(&mut h, "one");
    menu(&mut h, &["Format", "Bullets and numbering", "List options"]);
    assert!(is_greyed(&h, "Restart numbering"), "not in a numbered list");
    close_menus(&mut h);
    menu(&mut h, &["Format", "Bullets and numbering", "Bullet style", "Star"]);
    assert!(para(&h).numbering.is_some_and(|n| n.num != 0), "a bulleted list");
    menu(&mut h, &["Format", "Bullets and numbering", "Numbering style", "i.  ii.  iii."]);
    let n = para(&h).numbering.unwrap();
    let lvl = h.state().app.session.doc.numbering.level(n.num, n.level).unwrap().clone();
    assert_eq!(lvl.format, wordcraft_doc::section::NumFormat::LowerRoman, "{lvl:?}");
    menu(&mut h, &["Format", "Bullets and numbering", "List options", "Restart numbering"]);
    assert_eq!(h.state_mut().state()["dialogs"]["restartNumbering"], true);
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    type_text(&mut h, "5");
    click(&mut h, "Restart");
    assert_eq!(h.state_mut().state()["dialogs"]["restartNumbering"], false);
    let n = para(&h).numbering.unwrap();
    let num = h.state().app.session.doc.numbering.nums.iter().find(|x| x.id == n.num).unwrap().clone();
    assert_eq!(num.start_overrides, vec![(0, 5)], "the list starts at 5");
}

fn comment_text(h: &mut Harness<'static, Win>, id: u32) -> String {
    let doc = &h.state().app.session.doc;
    doc.plain_text(wordcraft_doc::StoryRef::Part(doc.comments[&id].part))
}

#[test]
fn add_comment_takes_the_keyboard_and_writes_as_it_is_typed() {
    let mut h = window(1400.0);
    type_text(&mut h, "Some words here");
    h.state_mut().app.session.dirty = false;
    click(&mut h, "Add comment (Ctrl+Alt+M)");
    let id = *h.state().app.session.doc.comments.keys().next().expect("a comment was added");
    type_text(&mut h, "A note");
    assert_eq!(comment_text(&mut h, id), "A note", "typed into the new comment, written at once");
    assert_eq!(body_text(&mut h), "Some words here", "not into the page");
    assert!(h.state().app.session.dirty, "an unsaved change, so the page saves it");
}

/// Card 359 (James 16 Dec): after Comment (post) the keyboard is back on the page, as in Google
/// Docs: Shift+Right then Delete deletes document text, not text of the comment card.
#[test]
fn after_posting_a_comment_the_keyboard_is_back_on_the_page() {
    let mut h = window(1400.0);
    type_text(&mut h, "Some words here");
    click(&mut h, "Add comment (Ctrl+Alt+M)");
    let id = *h.state().app.session.doc.comments.keys().next().expect("a comment was added");
    type_text(&mut h, "A note");
    click(&mut h, "Comment");
    steps(&mut h, 4);
    h.state_mut().app.run("caret.docStart", json!({})).unwrap();
    steps(&mut h, 2);
    for _ in 0..3 {
        keys(&mut h, Modifiers::SHIFT, Key::ArrowRight);
    }
    keys(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(body_text(&mut h), "e words here", "the selected text of the page is gone");
    assert_eq!(comment_text(&mut h, id), "A note", "the comment's text is untouched");
}

/// The same after posting a reply.
#[test]
fn after_posting_a_reply_the_keyboard_is_back_on_the_page() {
    let mut h = window(1400.0);
    type_text(&mut h, "Some words here");
    click(&mut h, "Add comment (Ctrl+Alt+M)");
    type_text(&mut h, "A note");
    click(&mut h, "Comment");
    steps(&mut h, 4);
    let root = *h.state().app.session.doc.comments.keys().next().unwrap();
    // Open the reply box and type a reply, as a person does.
    h.get(By::new().role(Role::MultilineTextInput).label("Reply")).click();
    steps(&mut h, 3);
    assert!(h.state().app.replies_typed().is_empty(), "an empty box is no reply");
    type_text(&mut h, "My reply");
    assert_eq!(h.state().app.replies_typed(), [root], "card 495: the page knows it is being answered");
    assert_eq!(crate::shell::half_written(&h.state().app), Some("a reply to a comment"), "card 583: Move to bin asks here");
    // Sign out asks about it before anything is sent, and a no leaves the reply as it was.
    h.state_mut().app.session.dirty = false;
    let ctx = h.ctx.clone();
    h.state_mut().shell.sign_out.chosen(&ctx);
    steps(&mut h, 3);
    assert!(h.query_by_label("You are still writing a reply to a comment. Sign out and lose it?").is_some());
    keys(&mut h, Modifiers::NONE, Key::Escape);
    steps(&mut h, 3);
    assert!(h.query_by_label("Sign out?").is_none());
    assert_eq!(h.state().app.replies_typed(), [root], "Escape answers no and keeps the reply");
    h.get(By::new().role(Role::Button).label("Reply")).click();
    steps(&mut h, 3);
    steps(&mut h, 4);
    assert_eq!(h.state().app.session.doc.comments.len(), 2, "the reply was posted");
    assert!(h.state().app.replies_typed().is_empty(), "and is not being typed any more");
    assert_eq!(crate::shell::half_written(&h.state().app), None);
    let mut own = starbase_design::half_written::Draft::empty("a note");
    egui::TextBuffer::replace_with(&mut own, "words");
    assert_eq!(crate::shell::half_written(&h.state().app), Some("a note"), "the page's own words count there too");
    h.state_mut().app.run("caret.docStart", json!({})).unwrap();
    steps(&mut h, 2);
    for _ in 0..3 {
        keys(&mut h, Modifiers::SHIFT, Key::ArrowRight);
    }
    keys(&mut h, Modifiers::NONE, Key::Delete);
    assert_eq!(body_text(&mut h), "e words here");
    assert_eq!(comment_text(&mut h, root), "A note");
}

/// A comment card's text boxes have names of their own, so they can be found and announced.
#[test]
fn a_comment_cards_reply_box_is_findable_by_the_label_reply() {
    let mut h = window(1400.0);
    type_text(&mut h, "Some words here");
    run(&mut h, "select.all", json!({}));
    run(&mut h, "review.newComment", json!({"text": "Look here"}));
    run(&mut h, "view.commentsPane", json!({"value": true}));
    steps(&mut h, 4);
    assert!(h.query_all(By::new().role(Role::MultilineTextInput).label("Reply")).next().is_some(), "the reply box is named Reply");
    assert!(h.query_all(By::new().role(Role::MultilineTextInput).label("Add a comment")).next().is_some(), "the comment's own text box is named too");
}

#[test]
fn style_is_null_when_the_selection_mixes_paragraph_styles() {
    let mut h = window(1400.0);
    let app = &mut h.state_mut().app;
    app.run("text.insert", json!({"text": "Heading"})).unwrap();
    app.run("para.style", json!({"style": "Heading1"})).unwrap();
    app.run("text.newParagraph", json!({})).unwrap();
    app.run("text.insert", json!({"text": "Body"})).unwrap();
    app.run("para.style", json!({"style": "Normal"})).unwrap();
    app.run("select.all", json!({})).unwrap();
    let f = app.run("format.state", json!({})).unwrap();
    assert!(f["style"].is_null(), "{f}");
}

#[test]
fn style_box_is_empty_when_the_selection_mixes_paragraph_styles() {
    let mut h = window(1400.0);
    run(&mut h, "text.insert", json!({"text": "Heading"}));
    run(&mut h, "para.style", json!({"style": "Heading1"}));
    assert_eq!(h.state_mut().state()["toolbar"]["style"], "Heading 1");
    run(&mut h, "text.newParagraph", json!({}));
    run(&mut h, "text.insert", json!({"text": "Body"}));
    run(&mut h, "para.style", json!({"style": "Normal"}));
    assert_eq!(h.state_mut().state()["toolbar"]["style"], "Normal text");
    run(&mut h, "select.all", json!({}));
    assert_eq!(h.state_mut().state()["toolbar"]["style"], "", "Docs shows an empty style box");
}

#[test]
fn the_mini_toolbar_is_off_while_the_comments_panel_is_open() {
    let mut h = window(1400.0);
    let app = &mut h.state_mut().app;
    app.run("text.insert", json!({"text": "Some words"})).unwrap();
    app.run("select.all", json!({})).unwrap();
    assert!(wordcraft_ui_egui::mini_toolbar::visible(app), "a selection would show the bar");
    app.run("view.commentsPane", json!({"value": true})).unwrap();
    assert!(!wordcraft_ui_egui::mini_toolbar::visible(app), "not with the comments panel open");
}

/// A 4 × 2 red PNG.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAADwyuo0AAAAEklEQVR4nGP4z8AARwjWfwYGAG+qB/lC/d2tAAAAAElFTkSuQmCC";

/// The selected picture, and whether it floats (any wrapping but "In line with text").
fn selected_picture(h: &Harness<'static, Win>) -> Option<bool> {
    match wordcraft_engine::cmd::objects::selected(&h.state().app.session) {
        Some((_, o @ wordcraft_doc::para::InlineObject::Image { .. })) => Some(o.is_floating()),
        _ => None,
    }
}

#[test]
fn format_image_is_greyed_without_a_picture_and_wraps_a_selected_one() {
    let mut h = window(1400.0);
    let items = ["Crop image", "Size and rotation", "Alt text", "Replace image", "Reset image"];
    menu(&mut h, &["Format", "Image"]);
    for label in items {
        assert!(is_greyed(&h, label), "{label} is greyed with no picture selected");
    }
    close_menus(&mut h);
    run(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
    if selected_picture(&h).is_none() {
        run(&mut h, "select.all", json!({}));
    }
    assert_eq!(selected_picture(&h), Some(false), "an inline picture, selected");
    // The toolbar now shows the picture tools, worded as some of the menu's entries.
    remember_toolbar(&mut h);
    menu(&mut h, &["Format", "Image"]);
    for label in items {
        assert!(!is_greyed(&h, label), "{label} works on a selected picture");
    }
    entry(&h, "Text wrapping").click();
    steps(&mut h, 3);
    entry(&h, "Wrap text").click();
    steps(&mut h, 3);
    assert_eq!(selected_picture(&h), Some(true), "Wrap text floats it");
    menu(&mut h, &["Format", "Image", "Text wrapping", "In line with text"]);
    assert_eq!(selected_picture(&h), Some(false), "back in line");
    menu(&mut h, &["Format", "Image", "Alt text"]);
    assert!(h.state().app.session.view.alt_text_pane, "Alt text opens WordCraft's alt text panel");
    menu(&mut h, &["Format", "Image", "Size and rotation"]);
    assert_eq!(h.state_mut().state()["dialogs"]["wordcraft"], true, "Size and rotation opens WordCraft's size dialog");
}

#[test]
fn file_download_writes_other_formats_without_saving_the_document() {
    use std::{cell::RefCell, rc::Rc};
    let mut h = window(1400.0);
    let got: Rc<RefCell<Vec<(String, Vec<u8>)>>> = Rc::default();
    let keep = got.clone();
    h.state_mut().app.services.download = Some(Box::new(move |name: &str, bytes: &[u8]| {
        keep.borrow_mut().push((name.to_string(), bytes.to_vec()));
        Ok(())
    }));
    type_text(&mut h, "Downloaded words");
    assert!(h.state().app.session.dirty);
    for (label, ext) in [
        ("OpenDocument format (.odt)", "odt"),
        ("Rich Text Format (.rtf)", "rtf"),
        ("Plain text (.txt)", "txt"),
        ("Web page (.html)", "html"),
        ("Markdown (.md)", "md"),
    ] {
        menu(&mut h, &["File", "Download", label]);
        let (name, bytes) = got.borrow_mut().pop().unwrap_or_else(|| panic!("{label}: nothing downloaded"));
        assert!(name.ends_with(&format!(".{ext}")), "{label}: {name}");
        if ext == "odt" {
            assert!(bytes.starts_with(b"PK"), "an .odt is a zip package");
        } else {
            assert!(String::from_utf8_lossy(&bytes).contains("Downloaded words"), "{label} has the text");
        }
    }
    assert!(h.state().app.session.dirty, "a download is a copy: the document still needs saving");
    assert!(h.state().app.session.path.is_none(), "and it is still the same document");
}

/// The body's section breaks (paragraphs that end a section).
fn section_breaks(h: &Harness<'static, Win>) -> usize {
    let doc = &h.state().app.session.doc;
    doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().filter_map(|b| b.as_para()).filter(|p| p.section.is_some()).count()
}

#[test]
fn insert_break_headers_and_page_numbers() {
    let mut h = window(1400.0);
    type_text(&mut h, "One");
    menu(&mut h, &["Insert", "Break", "Section break (continuous)"]);
    assert_eq!(section_breaks(&h), 1);
    menu(&mut h, &["Insert", "Break", "Section break (next page)"]);
    assert_eq!(section_breaks(&h), 2);
    let before = body_text(&mut h).chars().count();
    menu(&mut h, &["Insert", "Break", "Column break"]);
    assert_eq!(body_text(&mut h).chars().count(), before + 1, "a column break character");

    let sect = |h: &Harness<'static, Win>| wordcraft_engine::cmd::page::sect(&h.state().app.session);
    assert!(!sect(&h).title_page);
    menu(&mut h, &["Insert", "Headers and footers", "Different first page"]);
    assert!(sect(&h).title_page);
    menu(&mut h, &["Insert", "Headers and footers", "Different odd and even"]);
    assert!(h.state().app.session.doc.settings.even_odd_headers);
    menu(&mut h, &["Insert", "Page numbers", "Number format", "i, ii, iii"]);
    assert_eq!(sect(&h).page_num_format, wordcraft_doc::section::NumFormat::LowerRoman);
    menu(&mut h, &["Insert", "Page numbers", "More options"]);
    assert_eq!(h.state_mut().state()["dialogs"]["wordcraft"], true, "WordCraft's page number dialog");
}

#[test]
fn tools_review_one_suggestion_at_a_time() {
    let mut h = window(1400.0);
    type_text(&mut h, "Kept ");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    type_text(&mut h, "suggested");
    let changes = |h: &mut Harness<'static, Win>| h.state_mut().app.run("review.changes", json!({})).unwrap().as_array().map_or(0, Vec::len);
    assert_eq!(changes(&mut h), 1);
    menu(&mut h, &["Tools", "Review suggested edits", "Previous suggestion"]);
    menu(&mut h, &["Tools", "Review suggested edits", "Reject suggestion"]);
    assert_eq!(changes(&mut h), 0);
    assert_eq!(body_text(&mut h), "Kept ");
}

/// Card 360: typing over words in Suggesting mode is one suggestion; Tools > Accept suggestion
/// takes the removed and the added part in one click, and one Undo brings both back.
#[test]
fn tools_accept_suggestion_on_a_replace_is_one_click_one_undo() {
    let mut h = window(1400.0);
    type_text(&mut h, "Keep old words");
    run(&mut h, "review.trackChanges", json!({"value": true}));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 5}, "focus": {"block": 0, "off": 8}}));
    type_text(&mut h, "new");
    let changes = |h: &mut Harness<'static, Win>| h.state_mut().app.run("review.changes", json!({})).unwrap().as_array().map_or(0, Vec::len);
    let suggestions = |h: &mut Harness<'static, Win>| h.state_mut().app.run("review.trackedSuggestions", json!({})).unwrap();
    assert_eq!(changes(&mut h), 2, "a removal and an addition");
    menu(&mut h, &["Tools", "Review suggested edits", "Accept suggestion"]);
    assert_eq!(changes(&mut h), 0, "one click settles both parts");
    assert_eq!(body_text(&mut h), "Keep new words");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(changes(&mut h), 2, "one Undo brings the whole suggestion back");
    let list = suggestions(&mut h);
    assert_eq!(list.as_array().map(Vec::len), Some(1), "one suggestion: {list}");
    assert_eq!((list[0]["kind"].as_str(), list[0]["old"].as_str(), list[0]["new"].as_str()), (Some("replace"), Some("old"), Some("new")));
    run(&mut h, "select.range", json!({"anchor": {"block": 0, "off": 8}, "focus": {"block": 0, "off": 8}}));
    menu(&mut h, &["Tools", "Review suggested edits", "Reject suggestion"]);
    assert_eq!(changes(&mut h), 0);
    assert_eq!(body_text(&mut h), "Keep old words");
}

#[test]
fn table_of_contents_update_and_delete() {
    let mut h = window(1400.0);
    run(&mut h, "text.insert", json!({"text": "Chapter one"}));
    run(&mut h, "para.style", json!({"style": "Heading 1"}));
    run(&mut h, "text.newParagraph", json!({}));
    menu(&mut h, &["Insert", "Table of contents", "With page numbers"]);
    assert!(body_text(&mut h).matches("Chapter one").count() >= 2, "{}", body_text(&mut h));
    menu(&mut h, &["Insert", "Table of contents", "Update table of contents"]);
    menu(&mut h, &["Insert", "Table of contents", "Delete table of contents"]);
    assert_eq!(body_text(&mut h).matches("Chapter one").count(), 1, "{}", body_text(&mut h));
}

#[test]
fn tools_citations_style_and_source_dialog() {
    let mut h = window(1400.0);
    menu(&mut h, &["Tools", "Citations", "Citation style", "MLA"]);
    assert_eq!(h.state().app.session.bib_style, "MLA");
    menu(&mut h, &["Tools", "Citations", "Add citation source"]);
    assert_eq!(h.state_mut().state()["dialogs"]["wordcraft"], true, "WordCraft's source dialog");
}

#[test]
fn comment_cards_reply_resolve_and_delete_are_reachable() {
    let mut h = window(1400.0);
    type_text(&mut h, "Some words");
    run(&mut h, "select.all", json!({}));
    run(&mut h, "review.newComment", json!({"text": "Look here"}));
    run(&mut h, "view.commentsPane", json!({"value": true}));
    steps(&mut h, 3);
    for label in ["Resolve", "More options"] {
        assert!(h.query_all(By::new().label(label)).next().is_some(), "the comments panel shows {label}");
    }
}

#[test]
fn viewing_mode_refuses_edits_for_this_session_only() {
    let mut h = window(1400.0);
    type_text(&mut h, "Draft");
    h.get(By::new().label_contains("Editing")).click();
    steps(&mut h, 3);
    click_containing(&mut h, "Read or print the final document");
    assert_eq!(h.state_mut().state()["mode"], "viewing");
    assert_eq!(h.state_mut().view("viewing"), true);
    assert_eq!(h.state_mut().view("showMarkup"), false, "Viewing shows the final document");
    type_text(&mut h, " more");
    assert_eq!(body_text(&mut h).trim_end(), "Draft", "typing is refused while viewing");
    assert!(h.state().app.session.doc.settings.protection.is_none(), "nothing is written into the document");
    assert!(h.get(By::new().label("Bold (Ctrl+B)")).accesskit_node().is_disabled(), "the toolbar is greyed");
    // The mode box and View › Mode still work.
    menu(&mut h, &["View", "Mode", "Editing: edit the document directly"]);
    assert_eq!(h.state_mut().state()["mode"], "editing");
    assert_eq!(h.state_mut().view("showMarkup"), true);
    type_text(&mut h, "!");
    assert_eq!(body_text(&mut h).trim_end(), "Draft!");
    menu(&mut h, &["View", "Mode", "Viewing: read or print the final document"]);
    assert_eq!(h.state_mut().state()["mode"], "viewing");
}

fn checklist_items(h: &Harness<'static, Win>) -> usize {
    let doc = &h.state().app.session.doc;
    let body = wordcraft_doc::StoryRef::Body;
    doc.para_paths(body).iter().filter(|p| wordcraft_engine::cmd::checklist::item_box(doc, body, p).is_some()).count()
}

#[test]
fn checklist_from_the_menu_and_ctrl_shift_9() {
    let mut h = window(1400.0);
    type_text(&mut h, "Milk");
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::Num9);
    assert_eq!(checklist_items(&h), 1, "Ctrl+Shift+9 makes a checklist");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    type_text(&mut h, "Eggs");
    assert_eq!(checklist_items(&h), 2, "Enter starts the next item");
    run(&mut h, "select.all", json!({}));
    menu(&mut h, &["Format", "Bullets and numbering", "Checklist"]);
    assert_eq!(checklist_items(&h), 0, "Checklist again takes the boxes away");
    assert_eq!(body_text(&mut h).trim_end().replace('\r', "\n"), "Milk\nEggs");
}

#[test]
fn checklist_toolbar_button_and_click_to_tick() {
    let mut h = window(WIDE);
    type_text(&mut h, "Milk");
    click_containing(&mut h, "Checklist (Ctrl+Shift+9)");
    assert_eq!(checklist_items(&h), 1, "the toolbar button makes a checklist item");
    let doc = &h.state().app.session.doc;
    let body = wordcraft_doc::StoryRef::Body;
    let p = doc.para_paths(body)[0].clone();
    let ticked = |h: &Harness<'static, Win>| {
        let doc = &h.state().app.session.doc;
        wordcraft_engine::cmd::checklist::item_box(doc, body, &p)
            .is_some_and(|r| matches!(r.control.kind, wordcraft_doc::ControlKind::CheckBox { checked: true, .. }))
    };
    assert!(!ticked(&h));
    run(&mut h, "developer.toggleCheckBox", json!({"control": wordcraft_engine::cmd::checklist::TAG}));
    assert!(ticked(&h), "ticking the box marks the item done");
}

#[test]
fn a_pictures_right_click_menu_offers_format_image() {
    let mut h = window(1400.0);
    run(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
    if selected_picture(&h).is_none() {
        run(&mut h, "select.all", json!({}));
    }
    assert!(selected_picture(&h).is_some());
    // Shift+F10 opens the page's right-click menu, as a right-click on the picture does.
    h.state_mut().app.canvas.context_menu_from_keys = true;
    steps(&mut h, 3);
    let labels: Vec<String> =
        h.query_all(By::new().role(Role::Button)).map(|n| n.accesskit_node().label().unwrap_or_default().trim().to_string()).collect();
    assert!(!labels.iter().any(|l| l.starts_with("Size and Crop")), "not WordCraft's item, which opens a hidden ribbon tab: {labels:?}");
    for label in ["Crop image", "Size and rotation", "Text wrapping", "Alt text", "Replace image", "Reset image"] {
        assert!(labels.iter().any(|l| l == label), "Format › Image's {label} is in the menu: {labels:?}");
    }
    click_containing(&mut h, "Size and rotation");
    assert_eq!(h.state_mut().state()["dialogs"]["wordcraft"], true, "Size and rotation opens WordCraft's size dialog");
}

#[test]
fn every_menu_icon_is_bundled() {
    fn walk(items: &[crate::shell::Item], bad: &mut Vec<String>) {
        use crate::shell::Item::{Cmd, Sub};
        for item in items {
            if let Cmd(label, ..) | Sub(label, _) = item
                && let Some(name) = crate::icons::menu_icon_name(label)
                && crate::icons::icon(name).is_none()
            {
                bad.push(format!("{label}: {name}"));
            }
            if let Sub(_, sub) = item {
                walk(sub, bad);
            }
        }
    }
    let mut bad = Vec::new();
    for (_, items) in crate::shell::MENUS {
        walk(items, &mut bad);
    }
    assert!(bad.is_empty(), "menu icons missing from icons.rs: {bad:?}");
}

/// The page's right-click menus read like Sheets' cell menu: sentence case ("Paste special",
/// never Word's "Paste Special…"), and every entry has a bundled icon, as Sheets' rows do. Only a
/// trailing "…" may go (Sheets' "Paste special" has none).
#[test]
fn right_click_entries_are_sentence_case_with_icons() {
    for (word, ours, icon) in crate::icons::context_entries() {
        assert!(crate::icons::icon(icon).is_some(), "{word}: icon {icon} is not bundled");
        assert_eq!(
            word.trim_end_matches('…').to_lowercase(),
            ours.trim_end_matches('…').to_lowercase(),
            "{word} is reworded, not just recased: {ours}"
        );
        let rest: Vec<&str> = ours.split(' ').skip(1).collect();
        assert!(rest.iter().all(|w| w.chars().next().is_some_and(|c| !c.is_uppercase())), "{ours} is not sentence case");
    }
}

/// The text right-click menu: Sheets' wording and an icon on every row.
#[test]
fn the_text_right_click_menu_uses_sheets_wording() {
    let mut h = window(1400.0);
    run(&mut h, "text.insert", json!({"text": "Some words"}));
    h.state_mut().app.canvas.context_menu_from_keys = true;
    steps(&mut h, 3);
    let labels: Vec<String> =
        h.query_all(By::new().role(Role::Button)).map(|n| n.accesskit_node().label().unwrap_or_default().trim().to_string()).collect();
    for label in ["Cut", "Copy", "Paste", "Keep text only", "Merge formatting", "Paste special", "New comment"] {
        // A row's name is its wording, then its shortcut if it has one: "Cut Ctrl+X" on Windows
        // and Linux, "Cut ⌘X" on macOS (egui writes the platform's own keys). A following
        // lowercase word is a longer entry ("Paste special"), not a shortcut.
        let is_row = |l: &str| {
            l.strip_prefix(label)
                .is_some_and(|rest| rest.is_empty() || rest.strip_prefix(' ').and_then(|k| k.chars().next()).is_some_and(|c| !c.is_lowercase()))
        };
        assert!(labels.iter().any(|l| is_row(l)), "{label} is in the menu: {labels:?}");
    }
    for label in ["Keep Text Only", "Merge Formatting", "Paste Special…", "New Comment"] {
        assert!(!labels.iter().any(|l| l.starts_with(label)), "Word's Title Case {label} is gone: {labels:?}");
    }
}

/// Docs' menus: every row the same height, and every row (so every label after the icon
/// column) starting at the same place.
#[test]
fn menu_rows_are_even_and_line_up() {
    let mut h = window(1400.0);
    for menu in ["File", "Edit", "View", "Insert", "Format", "Tools", "Help"] {
        click(&mut h, menu);
        let toolbar = h.state().toolbar.clone();
        let named: Vec<(String, egui::Rect)> = h
            .query_all(By::new().role(Role::Button))
            .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.rect()))
            .filter(|(_, r)| !toolbar.contains(r))
            .collect();
        let rows: Vec<egui::Rect> = named.iter().map(|(_, r)| *r).collect();
        assert!(rows.len() >= 3, "{menu} opened: {rows:?}");
        for r in &rows {
            assert!((r.height() - 32.0).abs() < 0.6, "{menu}: a {}-px row in {named:?}", r.height());
        }
        let lefts: Vec<f32> = rows.iter().map(|r| r.left()).collect();
        assert!(lefts.iter().all(|l| (l - lefts[0]).abs() < 0.6), "{menu}: rows start together {lefts:?}");
        close_menus(&mut h);
    }
}

/// File › Version history, as in Docs: the menu and Ctrl+Alt+Shift+H open the panel on the
/// right. Without a Starbase server there is no history, and the panel says so.
#[test]
fn version_history_opens_from_the_menu_and_its_keys() {
    let mut h = window(1400.0);
    menu(&mut h, &["File", "Version history", "See version history"]);
    let s = h.state_mut().state();
    assert_eq!(s["dialogs"]["versionHistory"], true, "{s}");
    assert_eq!(s["versions"]["error"], crate::versions::NO_SERVER);
    h.get_by_label_contains("Couldn't load earlier versions");
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state_mut().state()["dialogs"]["versionHistory"], false);
    keys(&mut h, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT, Key::H);
    assert_eq!(h.state_mut().state()["dialogs"]["versionHistory"], true, "Ctrl+Alt+Shift+H");
    // The history is a mode of its own, read-only, with its own bar in place of the menus.
    assert_eq!(h.state_mut().state()["mode"], "viewing", "the history shows the document read-only");
    assert!(h.query_by_label("File").is_none(), "no menus while the history shows");
    assert!(h.query_by_label("Back").is_none(), "no Back arrow: the panel's × is the way out");
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state_mut().state()["mode"], "editing", "back to editing once the history closes");
    keys(&mut h, Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT, Key::H);
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(h.state_mut().state()["dialogs"]["versionHistory"], false, "Escape leaves the history");
    assert_eq!(h.state_mut().state()["mode"], "editing");
    menu(&mut h, &["File", "Version history", "Name current version"]);
    assert_eq!(h.state_mut().state()["dialogs"]["nameVersion"], true);
}

/// Docs' picture tools: with a picture selected the toolbar swaps its text tools for crop, image
/// options, replace, reset and the five ways of wrapping text, the current one lit.
#[test]
fn a_selected_picture_gets_the_picture_tools_in_the_toolbar() {
    let mut h = window(1400.0);
    assert_eq!(h.state_mut().state()["toolbar"]["pictureTools"], false);
    run(&mut h, "insert.picture", json!({"data": PNG, "width": 100}));
    if selected_picture(&h).is_none() {
        run(&mut h, "select.all", json!({}));
    }
    steps(&mut h, 2);
    assert_eq!(h.state_mut().state()["toolbar"]["pictureTools"], true);
    for label in ["Crop image", "Image options", "Replace image", "Reset image", "Behind text", "In front of text"] {
        h.get(By::new().label(label));
    }
    assert!(h.query_by_label("Bold (Ctrl+B)").is_none(), "the text tools give way");
    click(&mut h, "Wrap text");
    assert_eq!(selected_picture(&h), Some(true), "Wrap text floats it");
    click(&mut h, "In line with text");
    assert_eq!(selected_picture(&h), Some(false), "back in line");
    click(&mut h, "Image options");
    assert_eq!(h.state_mut().state()["dialogs"]["wordcraft"], true, "Image options opens WordCraft's size dialog");
}

/// Whether the document's Heading 1 style is italic.
fn heading1_italic(h: &Harness<'static, Win>) -> bool {
    h.state().app.session.doc.styles.get("Heading1").and_then(|st| st.chr.italic).unwrap_or(false)
}

/// Format › Paragraph styles › Options, as Docs: save the styles as my defaults, reset to Docs'
/// own, use mine again (one undo step), and new documents start with mine.
#[test]
fn paragraph_style_options_save_reset_and_use_my_default_styles() {
    let mut h = window(1400.0);
    menu(&mut h, &["Format", "Paragraph styles", "Options"]);
    assert!(is_greyed(&h, "Use my default styles"), "nothing saved yet");
    close_menus(&mut h);
    run(&mut h, "text.insert", json!({"text": "Chapter"}));
    run(&mut h, "para.style", json!({"style": "Heading 1"}));
    run(&mut h, "select.all", json!({}));
    run(&mut h, "format.italic", json!({}));
    run(&mut h, "styles.updateToMatch", json!({"style": "Heading 1"}));
    assert!(heading1_italic(&h), "Heading 1 updated to match");
    menu(&mut h, &["Format", "Paragraph styles", "Options", "Save as my default styles"]);
    menu(&mut h, &["Format", "Paragraph styles", "Options", "Reset styles"]);
    assert!(!heading1_italic(&h), "Reset styles: Docs' own Heading 1");
    menu(&mut h, &["Format", "Paragraph styles", "Options", "Use my default styles"]);
    assert!(heading1_italic(&h), "Use my default styles");
    run(&mut h, "edit.undo", json!({}));
    assert!(!heading1_italic(&h), "one undo step");
    let mut doc = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_defaults(&mut doc);
    assert_eq!(doc.styles.get("Heading1").and_then(|st| st.chr.italic), Some(true), "a new document starts with my default styles");
    // The style box's Options, through the test hook's commands too.
    let Win { app, shell, .. } = h.state_mut();
    assert_eq!(shell.test_command(app, None, "stardocs.resetStyles", json!({})), Ok(json!(true)));
    assert!(!heading1_italic(&h));
}

/// What was handed to `Services::download`, newest last.
pub(crate) type Downloads = std::rc::Rc<std::cell::RefCell<Vec<(String, Vec<u8>)>>>;

pub(crate) fn catch_downloads(h: &mut Harness<'static, Win>) -> Downloads {
    let got = Downloads::default();
    let keep = got.clone();
    h.state_mut().app.services.download = Some(Box::new(move |name: &str, bytes: &[u8]| {
        keep.borrow_mut().push((name.to_string(), bytes.to_vec()));
        Ok(())
    }));
    got
}

/// File › Download's Word and PDF entries (the others: `file_download_writes_other_formats…`).
#[test]
fn file_download_word_and_pdf() {
    let mut h = window(1400.0);
    let got = catch_downloads(&mut h);
    type_text(&mut h, "Word words");
    menu(&mut h, &["File", "Download", "Microsoft Word (.docx)"]);
    // Without a server the document's own save is the download (or WordCraft asks for a name).
    let downloaded = got.borrow().last().is_some_and(|(name, bytes)| name.ends_with(".docx") && bytes.starts_with(b"PK"));
    let names: Vec<String> = got.borrow().iter().map(|g| g.0.clone()).collect();
    assert!(downloaded || h.state_mut().state()["dialogs"]["wordcraft"] == true, "{names:?}");
    h.state_mut().app.dialog = None;
    steps(&mut h, 2);
    menu(&mut h, &["File", "Download", "PDF document (.pdf)"]);
    // WordCraft's Export PDF: where there is no Save dialog (the browser), the download.
    let pdf = got.borrow().last().is_some_and(|(name, bytes)| name.ends_with(".pdf") && bytes.starts_with(b"%PDF"));
    let names: Vec<String> = got.borrow().iter().map(|g| g.0.clone()).collect();
    assert!(pdf || h.state_mut().state()["dialogs"]["wordcraft"] == true, "{names:?}");
}

/// File › Make a copy with no server and no file of its own (the plain web app): a download of
/// "Copy of <name>.docx"; the document itself is left as it was.
#[test]
fn file_make_a_copy_without_a_server_downloads_one() {
    let mut h = window(1400.0);
    let got = catch_downloads(&mut h);
    type_text(&mut h, "Copied words");
    menu(&mut h, &["File", "Make a copy"]);
    let (name, bytes) = got.borrow_mut().pop().expect("a copy was downloaded");
    assert!(name.starts_with("Copy of ") && name.ends_with(".docx"), "{name}");
    let back = wordcraft_engine::io::open_bytes(&name, &bytes).unwrap();
    assert!(back.plain_text(wordcraft_doc::StoryRef::Body).contains("Copied words"));
    assert!(h.state().app.session.dirty, "still the same document, still to be saved");
}

/// A commenter's window (WordCraft's Commenting, fork change StarDocs 0010): comments work;
/// typing, formatting and the other modes don't, and the mode box says so.
#[test]
fn commenting_allows_comments_only() {
    let mut h = window(1400.0);
    type_text(&mut h, "Shared words");
    run(&mut h, "view.commenting", json!({ "value": true }));
    assert_eq!(h.state_mut().state()["mode"], "commenting");
    assert!(h.query_by_label_contains("Commenting").is_some(), "the mode box says Commenting");
    type_text(&mut h, " more");
    assert_eq!(body_text(&mut h), "Shared words", "typing is refused");
    run(&mut h, "select.all", json!({}));
    menu(&mut h, &["Format", "Text"]);
    assert!(is_greyed(&h, "Bold"), "formatting is greyed");
    close_menus(&mut h);
    close_menus(&mut h);
    menu(&mut h, &["Insert", "Comment"]);
    let id = *h.state().app.session.doc.comments.keys().next().expect("Insert › Comment works");
    type_text(&mut h, "Nice");
    assert_eq!(comment_text(&mut h, id), "Nice");
    assert_eq!(body_text(&mut h), "Shared words");
}

/// Card 589: from 1200 to about 1440 px the list buttons sit in the toolbar's "..." menu. Their style
/// grids must open from there (a menu opened from a menu closed both) and a pick must apply.
#[test]
fn list_style_grids_open_from_the_more_menu_and_apply() {
    for width in [1200.0, 1250.0, 1300.0] {
        for (arrow, item, want) in [("Bullet styles", "\u{25CB}", "\u{25CB}"), ("Numbering styles", "i. ii. iii.", "i.")] {
            let mut h = window(width);
            type_text(&mut h, "a");
            run(&mut h, "select.all", json!({}));
            click(&mut h, "More");
            click(&mut h, arrow);
            steps(&mut h, 3);
            click(&mut h, item);
            let doc = &h.state().app.session.doc;
            let n = doc.para(wordcraft_doc::StoryRef::Body, &doc.para_paths(wordcraft_doc::StoryRef::Body)[0]).and_then(|p| p.props.numbering);
            let n = n.unwrap_or_else(|| panic!("{arrow} at {width} px: no list was made"));
            let mut c = wordcraft_doc::numbering::Counters::default();
            let label = c.next_label(&doc.numbering, n.num, n.level).map(|(l, _)| l);
            assert_eq!(label.as_deref(), Some(want), "{arrow} at {width} px");
        }
    }
}

/// Every item of both list-style grids: applied on plain text it shows its own markers 1-3 and
/// the style survives a save as .docx; picking it while the paragraphs are already a list of
/// another kind switches the style instead of removing the list.
#[test]
fn list_style_grid_items_apply_switch_and_round_trip_docx() {
    use wordcraft_doc::numbering::Counters;
    use wordcraft_doc::section::NumFormat;
    let labels = |h: &Harness<'static, Win>| -> Vec<String> {
        let doc = &h.state().app.session.doc;
        let mut c = Counters::default();
        doc.para_paths(wordcraft_doc::StoryRef::Body)
            .iter()
            .filter_map(|p| doc.para(wordcraft_doc::StoryRef::Body, p).and_then(|x| x.props.numbering))
            .filter(|n| n.num != 0)
            .filter_map(|n| c.next_label(&doc.numbering, n.num, n.level).map(|(l, _)| l))
            .collect()
    };
    let items: &[(&str, &str, [&str; 3])] = &[
        ("Bullet styles", "\u{25CF}", ["\u{2022}"; 3]),
        ("Bullet styles", "\u{25CB}", ["\u{25CB}"; 3]),
        ("Bullet styles", "\u{25A0}", ["\u{25A0}"; 3]),
        ("Bullet styles", "\u{25B6}", ["\u{27A2}"; 3]),
        ("Bullet styles", "\u{25C6}", ["\u{2756}"; 3]),
        ("Bullet styles", "\u{2605}", ["\u{2605}"; 3]),
        ("Numbering styles", "1. 2. 3.", ["1.", "2.", "3."]),
        ("Numbering styles", "1) 2) 3)", ["1)", "2)", "3)"]),
        ("Numbering styles", "a. b. c.", ["a.", "b.", "c."]),
        ("Numbering styles", "i. ii. iii.", ["i.", "ii.", "iii."]),
        ("Numbering styles", "A. B. C.", ["A.", "B.", "C."]),
        ("Numbering styles", "1. 1.1. 1.1.1.", ["1.", "2.", "3."]),
    ];
    for (arrow, item, want) in items {
        let mut h = window(WIDE);
        let got = catch_downloads(&mut h);
        type_text(&mut h, "a");
        keys(&mut h, Modifiers::NONE, Key::Enter);
        type_text(&mut h, "b");
        keys(&mut h, Modifiers::NONE, Key::Enter);
        type_text(&mut h, "c");
        run(&mut h, "select.all", json!({}));
        click(&mut h, arrow);
        click(&mut h, item);
        assert_eq!(labels(&h), want.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "{item}");
        // Over a list of another kind: still a list, now this style.
        run(&mut h, "para.numbering", json!({"kind": if arrow == &"Numbering styles" { "upperLetter" } else { "numberedParen" }, "apply": true}));
        click(&mut h, arrow);
        click(&mut h, item);
        assert_eq!(labels(&h), want.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "{item} over another list");
        menu(&mut h, &["File", "Make a copy"]);
        let (name, bytes) = got.borrow_mut().pop().expect("a copy was downloaded");
        let back = wordcraft_engine::io::open_bytes(&name, &bytes).unwrap();
        let n = back
            .para(wordcraft_doc::StoryRef::Body, &back.para_paths(wordcraft_doc::StoryRef::Body)[0])
            .and_then(|p| p.props.numbering)
            .expect("list survives .docx");
        let l = back.numbering.level(n.num, n.level).expect("level").clone();
        // Compare with the list the first paragraph really uses (a style switch may reuse an
        // existing list definition, so the newest one is not necessarily it).
        let live = &h.state().app.session.doc;
        let m = live
            .para(wordcraft_doc::StoryRef::Body, &live.para_paths(wordcraft_doc::StoryRef::Body)[0])
            .and_then(|p| p.props.numbering)
            .expect("live list");
        let orig = live.numbering.level(m.num, m.level).unwrap();
        assert_eq!((l.format, l.text.clone()), (orig.format, orig.text.clone()), "{item} survives .docx");
        let _ = NumFormat::Bullet;
    }
    let h = window(WIDE);
    assert!(h.query_by_label("Checklist (Ctrl+Shift+9)").is_some(), "the checklist button sits beside the list buttons");
}

#[test]
fn insert_chart_drawing_emoji_and_ctrl_enter_page_break() {
    let mut h = window(1400.0);
    type_text(&mut h, "One");
    let before = body_text(&mut h).chars().count();
    keys(&mut h, Modifiers::COMMAND, Key::Enter);
    assert!(body_text(&mut h).contains('\u{000C}'), "Ctrl+Enter inserts a page break");
    assert_eq!(body_text(&mut h).chars().count(), before + 1);

    let objects = |h: &Harness<'static, Win>| -> usize {
        let doc = &h.state().app.session.doc;
        doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().filter_map(|b| b.as_para()).map(|p| p.objects.len()).sum()
    };
    assert_eq!(objects(&h), 0);
    menu(&mut h, &["Insert", "Chart", "Pie"]);
    assert_eq!(objects(&h), 1, "a chart");
    menu(&mut h, &["Insert", "Drawing", "Ellipse"]);
    assert_eq!(objects(&h), 2, "a shape");

    menu(&mut h, &["Insert", "Emoji"]);
    type_text(&mut h, "thumbs up");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 3);
    assert!(body_text(&mut h).contains('👍'));
}

/// The body's raw paragraph text, objects included (as `OBJ`), one paragraph per line.
fn raw_body(h: &Harness<'static, Win>) -> String {
    let doc = &h.state().app.session.doc;
    let body = doc.story(wordcraft_doc::StoryRef::Body).unwrap();
    body.iter().filter_map(|b| b.as_para()).map(|p| p.text.clone()).collect::<Vec<_>>().join("\n")
}

fn object_count(h: &Harness<'static, Win>) -> usize {
    raw_body(h).matches(wordcraft_doc::para::OBJ).count()
}

/// Members of the first drawing canvas in the body, if there is one.
fn canvas_members(doc: &wordcraft_doc::Document) -> Option<usize> {
    doc.story(wordcraft_doc::StoryRef::Body)?.iter().filter_map(|b| b.as_para()).flat_map(|p| p.objects.iter()).find_map(|o| match o {
        wordcraft_doc::InlineObject::Group { canvas: Some(_), children, .. } => Some(children.len()),
        _ => None,
    })
}

/// Ctrl+Enter (and Insert › Break › Page break) never deletes a selected object: Docs keeps it
/// and breaks the page after it. With text selected the break replaces the text, as typing does;
/// with only a caret it goes at the caret.
#[test]
fn ctrl_enter_keeps_a_selected_object_and_breaks_after_it() {
    type Setup = fn(&mut Harness<'static, Win>);
    let cases: [(&str, Setup, bool); 6] = [
        ("selected shape", |h| menu(h, &["Insert", "Drawing", "Ellipse"]), true),
        ("selected image", |h| run(h, "insert.picture", json!({"data": PNG, "width": 100})), true),
        ("selected chart", |h| menu(h, &["Insert", "Chart", "Pie"]), true),
        ("selected canvas", |h| menu(h, &["Insert", "Drawing", "New drawing canvas"]), true),
        ("text selection", |h| run(h, "select.all", json!({})), false),
        ("caret only", |_| {}, false),
    ];
    for via_menu in [false, true] {
        for (name, setup, object) in cases {
            let mut h = window(1400.0);
            type_text(&mut h, "One two");
            setup(&mut h);
            let selected = wordcraft_engine::cmd::objects::object_selection(&h.state().app.session).is_some();
            assert_eq!(selected, object, "{name}: object selected before the break");
            let objects = object_count(&h);
            if via_menu {
                menu(&mut h, &["Insert", "Break", "Page break"]);
            } else {
                keys(&mut h, Modifiers::COMMAND, Key::Enter);
            }
            let raw = raw_body(&h);
            let what = format!("{name} (menu {via_menu}): {raw:?}");
            assert_eq!(raw.matches(wordcraft_doc::para::PAGE_BREAK).count(), 1, "one page break: {what}");
            assert_eq!(object_count(&h), objects, "no object deleted: {what}");
            if object {
                let (o, b) = (raw.find(wordcraft_doc::para::OBJ).unwrap(), raw.find(wordcraft_doc::para::PAGE_BREAK).unwrap());
                assert!(o < b, "the break goes after the object: {what}");
                assert!(body_text(&mut h).contains("One two"), "the text stays: {what}");
            } else if name == "text selection" {
                assert!(!body_text(&mut h).contains("One two"), "the break replaces the selected text: {what}");
            } else {
                assert!(body_text(&mut h).starts_with("One two\u{000C}"), "the break goes at the caret: {what}");
            }
        }
    }
}

/// Insert › Drawing › New drawing canvas puts a selected canvas in the text; the next shape
/// goes inside it (a member, not a second object).
#[test]
fn new_drawing_canvas_takes_the_next_shape() {
    let mut h = window(1400.0);
    type_text(&mut h, "One");
    menu(&mut h, &["Insert", "Drawing", "New drawing canvas"]);
    assert!(wordcraft_engine::cmd::canvas::selected_canvas(&h.state().app.session).is_some(), "the new canvas is selected");
    assert_eq!(canvas_members(&h.state().app.session.doc), Some(0), "an empty canvas");
    assert_eq!(object_count(&h), 1);
    menu(&mut h, &["Insert", "Drawing", "Rectangle"]);
    assert_eq!(object_count(&h), 1, "the shape went into the canvas, not beside it");
    assert_eq!(canvas_members(&h.state().app.session.doc), Some(1), "the canvas holds the rectangle");
}

/// Saved as .docx and read back, a chart, drawings (a shape and a canvas) and a page break all
/// survive: the chart part exists and is referenced, the drawings are in document.xml.
#[test]
fn docx_keeps_chart_drawing_and_page_break() {
    use std::io::Read;
    let mut h = window(1400.0);
    let to_end = |h: &mut Harness<'static, Win>| {
        let end = h.state().app.session.doc.end_of(wordcraft_doc::StoryRef::Body);
        run(h, "caret.set", json!({ "pos": end }));
    };
    type_text(&mut h, "One");
    keys(&mut h, Modifiers::COMMAND, Key::Enter);
    menu(&mut h, &["Insert", "Chart", "Column"]);
    to_end(&mut h);
    menu(&mut h, &["Insert", "Drawing", "Ellipse"]);
    to_end(&mut h);
    menu(&mut h, &["Insert", "Drawing", "New drawing canvas"]);
    menu(&mut h, &["Insert", "Drawing", "Star"]);
    let before = raw_body(&h);
    assert_eq!(before.matches(wordcraft_doc::para::OBJ).count(), 3, "chart, ellipse, canvas: {before:?}");
    assert_eq!(canvas_members(&h.state().app.session.doc), Some(1));

    let bytes = wordcraft_engine::io::save_bytes("t.docx", &h.state().app.session.doc).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.clone())).unwrap();
    let names: Vec<String> = zip.file_names().map(str::to_string).collect();
    let mut part = |name: &str| {
        let mut s = String::new();
        zip.by_name(name).unwrap_or_else(|_| panic!("{name} in {names:?}")).read_to_string(&mut s).unwrap();
        s
    };
    let chart = names.iter().find(|n| n.starts_with("word/charts/chart") && n.ends_with(".xml")).unwrap_or_else(|| panic!("a chart part: {names:?}"));
    let rels = part("word/_rels/document.xml.rels");
    let target = chart.trim_start_matches("word/");
    assert!(rels.contains(target), "{target} is referenced: {rels}");
    let xml = part("word/document.xml");
    assert!(xml.contains(r#"<w:br w:type="page"/>"#), "a page break");
    assert!(xml.contains("<c:chart"), "the chart is placed");
    assert!(xml.contains("<wps:wsp"), "the ellipse is a shape");
    assert!(xml.contains("<wpc:wpc"), "the canvas is a drawing canvas");
    assert!(xml.matches("<w:drawing>").count() >= 3, "three drawings");

    // Read back: the same objects, the break, the canvas and its star.
    let back = wordcraft_engine::io::open_bytes("t.docx", &bytes).unwrap();
    let raw: String = back.story(wordcraft_doc::StoryRef::Body).unwrap().iter().filter_map(|b| b.as_para()).map(|p| p.text.clone()).collect();
    assert_eq!(raw.matches(wordcraft_doc::para::OBJ).count(), 3, "three objects after reload: {raw:?}");
    assert!(raw.contains(wordcraft_doc::para::PAGE_BREAK), "the page break after reload");
    assert_eq!(canvas_members(&back), Some(1), "the canvas and its star after reload");
}

/// Card 583: Sign out asks about changes that aren't saved before anything is sent; with all saved it asks nothing.
#[test]
fn sign_out_asks_before_a_change_is_lost() {
    let out = |h: &Harness<'_, _>| h.ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("signed out"))).is_some();
    let mut h = window(1400.0);
    type_text(&mut h, "Some words");
    let ctx = h.ctx.clone();
    h.state_mut().shell.sign_out.chosen(&ctx);
    steps(&mut h, 3);
    assert!(h.query_by_label("Your last changes aren't saved yet. Sign out and lose them?").is_some() && !out(&h));
    h.state_mut().app.session.dirty = false;
    steps(&mut h, 3);
    assert!(h.query_by_label("Sign out?").is_none() && out(&h), "saved while it asked");
}

#[test]
fn leave_page_guard_only_while_something_is_unsaved() {
    use crate::shell::should_guard_unload as g;
    // (editor dirty, save pending in the picker, not yet on the server)
    for (d, p, s, want) in [(false, false, false, false), (true, false, false, true), (false, true, false, true), (false, false, true, true)] {
        assert_eq!(g(d, p, s), want, "dirty={d} pending={p} server={s}");
    }
}

/// Card 583: a new field that takes bare text doesn't compile, its maker has to choose. It does not hold in Sheets yet.
#[test]
fn plain_text_is_no_choice() {
    // Two answers for something that is `Kept`: then this doesn't compile.
    trait Choice<A> {
        const NONE: bool = true;
    }
    struct Kept;
    impl<T> Choice<()> for T {}
    impl<T: starbase_design::half_written::Kept> Choice<Kept> for T {}
    const { assert!(<String as Choice<_>>::NONE) };
}

/// The Paste standard (pasting.rs): menu Paste pastes our own current copy once; without one it
/// asks for Ctrl+V (no stale copy pasted), which then pastes exactly once and closes the prompt (#114).
#[test]
fn menu_paste_follows_the_paste_standard() {
    use starbase_clipboard as clip;
    let mut h = window(1400.0);
    type_text(&mut h, "hello");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    run(&mut h, "edit.copy", json!({}));
    steps(&mut h, 2);
    assert!(clip::own_copy_current(), "the copy is remembered");
    keys(&mut h, Modifiers::NONE, Key::End);
    let route = clip::decide(clip::own_copy().as_deref(), false, false);
    assert_eq!(route, clip::PasteRoute::Own("hello".into()));
    crate::pasting::paste_by(&mut h.state_mut().app, route).unwrap();
    steps(&mut h, 2);
    assert_eq!(body_text(&mut h).trim_end(), "hellohello");
    clip::forget();
    let route = clip::decide(clip::own_copy().as_deref(), false, false);
    crate::pasting::paste_by(&mut h.state_mut().app, route).unwrap();
    steps(&mut h, 2);
    assert!(clip::prompt_shown());
    assert_eq!(body_text(&mut h).trim_end(), "hellohello", "no stale copy pasted");
    h.input_mut().events.push(Event::Paste("xyz".into()));
    steps(&mut h, 3);
    assert_eq!(body_text(&mut h).trim_end(), "hellohelloxyz", "Ctrl+V pastes once");
    assert!(!clip::prompt_shown(), "the paste closes the prompt");
}

/// An idle window must not keep repainting: after it settles, every frame may only ask for the next
/// one at least 200 ms later (at most 5 repaints a second), e.g. a caret blink or a clock.
#[test]
fn idle_window_does_not_repaint() {
    let mut h = window(1400.0);
    steps(&mut h, 20);
    let mut fast = Vec::new();
    for _ in 0..20 {
        steps(&mut h, 1);
        let delay = h.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        if delay < std::time::Duration::from_millis(200) {
            let causes: Vec<String> = h.ctx.repaint_causes().iter().map(|c| format!("{}:{} {}", c.file, c.line, c.reason)).collect();
            fast.push(format!("{delay:?} {causes:?}"));
        }
    }
    assert!(fast.is_empty(), "idle frames asked to repaint again within 200 ms: {fast:#?}");
}

/// "Some words" with a comment on "Some", the caret at the end (outside the commented text) and
/// no comment selected; the comment's id.
fn one_comment(h: &mut Harness<'static, Win>) -> u32 {
    // The web app's look: it is what puts the comment cards beside the page.
    crate::looks::apply(&mut h.state_mut().app);
    steps(h, 2);
    type_text(h, "Some words");
    run(h, "select.text", json!({"text": "Some"}));
    let app = &mut h.state_mut().app;
    let id = app.run("review.newComment", json!({"text": "Look here"})).unwrap()["id"].as_u64().unwrap() as u32;
    // The new comment's card takes the keyboard for a few frames; then leave it.
    steps(h, 6);
    let app = &mut h.state_mut().app;
    wordcraft_ui_egui::canvas::deselect_balloon(app);
    app.run("caret.docEnd", json!({})).unwrap();
    steps(h, 3);
    id
}

const COMMENT_CHOICES: [(&str, &str, wordcraft_ui_egui::CommentsBeside, bool); 4] = [
    ("Hide comments", "commentsHide", wordcraft_ui_egui::CommentsBeside::Hidden, false),
    ("Minimise comments", "commentsMinimise", wordcraft_ui_egui::CommentsBeside::Icons, false),
    ("Expand comments", "commentsExpand", wordcraft_ui_egui::CommentsBeside::Cards, false),
    ("Show comment side-bar", "commentsSideBar", wordcraft_ui_egui::CommentsBeside::Cards, true),
];

#[test]
fn view_comments_options_has_four_choices_one_at_a_time() {
    let mut h = window(1400.0);
    one_comment(&mut h);
    assert_eq!(h.state_mut().state()["commentsMode"], "commentsExpand", "cards beside the page, as before, until chosen otherwise");
    // Every choice, then the first again (leaving the side-bar through the menu).
    for (label, word, beside, pane) in COMMENT_CHOICES.iter().chain(&COMMENT_CHOICES[..1]) {
        menu(&mut h, &["View", "Comments options", *label]);
        close_menus(&mut h);
        steps(&mut h, 3);
        let st = h.state_mut().state();
        assert_eq!(st["commentsMode"], *word, "{label}");
        assert_eq!(st["commentsPaneOpen"], *pane, "{label}: the side-bar");
        let app = &h.state().app;
        assert_eq!(app.comments_beside(), *beside, "{label}");
        let widths: Vec<f32> = app.canvas.balloon_rects.iter().map(|(_, r)| r.width()).collect();
        match *word {
            "commentsHide" | "commentsSideBar" => assert!(widths.is_empty(), "{label}: nothing right of the page, {widths:?}"),
            "commentsMinimise" => assert!(!widths.is_empty() && widths.iter().all(|w| *w < 40.0), "{label}: only icons, {widths:?}"),
            _ => assert!(!widths.is_empty(), "{label}: the comment shows beside the page"),
        }
        // (WordCraft keeps the last drawn cards once the side-bar is shut, so only the open one counts.)
        assert!(!*pane || !app.canvas.pane_card_rects.is_empty(), "{label}: the side-bar's cards");
        // The menu ticks exactly this choice.
        let stored = crate::shell::store::get("stardocs.flags").unwrap_or_default();
        for (_, other, ..) in COMMENT_CHOICES {
            let kept = other != "commentsExpand" && other == *word;
            assert_eq!(stored.split(',').any(|w| w == other), kept, "{label}: stored {stored:?}");
        }
    }
}

#[test]
fn comments_choice_is_remembered_and_follows_the_side_bar_buttons() {
    let mut h = window(1400.0);
    one_comment(&mut h);
    menu(&mut h, &["View", "Comments options", "Minimise comments"]);
    close_menus(&mut h);
    // The comments button and the side-bar's own close button (both run view.commentsPane).
    run(&mut h, "view.commentsPane", json!({"value": true}));
    steps(&mut h, 2);
    assert_eq!(h.state_mut().state()["commentsMode"], "commentsSideBar");
    run(&mut h, "view.commentsPane", json!({"value": false}));
    steps(&mut h, 2);
    assert_eq!(h.state_mut().state()["commentsMode"], "commentsMinimise", "closing the side-bar goes back to the choice before it");
    // The next visit (another window of this browser) starts with the same choice.
    let mut again = window(1400.0);
    steps(&mut again, 2);
    assert_eq!(again.state_mut().state()["commentsMode"], "commentsMinimise");
    assert_eq!(again.state().app.comments_beside(), wordcraft_ui_egui::CommentsBeside::Icons);
}

#[test]
fn adding_a_comment_while_comments_are_hidden_shows_them_again() {
    let mut h = window(1400.0);
    one_comment(&mut h);
    menu(&mut h, &["View", "Comments options", "Hide comments"]);
    close_menus(&mut h);
    run(&mut h, "select.text", json!({"text": "words"}));
    run(&mut h, "review.newComment", json!({"text": ""}));
    steps(&mut h, 3);
    assert_eq!(h.state_mut().state()["commentsMode"], "commentsExpand");
    assert!(!h.state().app.canvas.balloon_rects.is_empty(), "the new comment's card is there to type in");
}

#[test]
fn a_click_anywhere_on_a_side_bar_comment_goes_to_its_text() {
    let mut h = window(1400.0);
    let id = one_comment(&mut h);
    menu(&mut h, &["View", "Comments options", "Show comment side-bar"]);
    close_menus(&mut h);
    steps(&mut h, 3);
    let at_caret = |h: &Harness<'static, Win>| wordcraft_engine::cmd::review::comment_range_at_caret(&h.state().app.session);
    assert_eq!(at_caret(&h), None, "the caret starts outside the commented text");
    let rect = h.state().app.canvas.pane_card_rects.iter().find(|(i, _)| *i == id).map(|(_, r)| *r).expect("the side-bar lists the comment");
    // The middle of the card (its text), then its bottom (the reply box): neither is the bare card.
    for pos in [rect.center(), egui::pos2(rect.center().x, rect.max.y - 24.0)] {
        h.state_mut().app.run("caret.docEnd", json!({})).unwrap();
        steps(&mut h, 2);
        assert_eq!(at_caret(&h), None);
        h.input_mut().events.push(Event::PointerMoved(pos));
        steps(&mut h, 1);
        for pressed in [true, false] {
            h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            steps(&mut h, 1);
        }
        steps(&mut h, 2);
        assert_eq!(at_caret(&h), Some(id), "a click at {pos:?} of {rect:?} puts the caret in the commented text, which highlights it");
        assert_eq!(h.state_mut().state()["commentsMode"], "commentsSideBar");
    }
}

#[test]
fn comments_open_in_the_shared_side_panel() {
    // Wide window: the panel pushes the page aside; the empty state is the shared one.
    let mut h = window(1400.0);
    run(&mut h, "view.commentsPane", json!({"value": true}));
    steps(&mut h, 4);
    let st = h.state_mut().state();
    assert_eq!(st["commentsPanel"]["open"], true);
    assert_eq!(st["commentsPanel"]["pushed"], true, "a wide window pushes the page aside");
    assert!(st["commentsPanel"]["width"].as_f64().unwrap() >= 280.0);
    h.get_by_label("No comments or suggestions yet");
    h.get_by_label("Add a comment");
    // A comment replaces the empty state and keeps its actions.
    type_text(&mut h, "Some words");
    run(&mut h, "select.all", json!({}));
    run(&mut h, "review.newComment", json!({"text": "Look here"}));
    steps(&mut h, 4);
    assert!(h.query_by_label("No comments or suggestions yet").is_none());
    for label in ["Resolve", "More options"] {
        assert!(h.query_all(By::new().label(label)).next().is_some(), "the panel shows {label}");
    }
    // Closed through the command, the panel goes.
    run(&mut h, "view.commentsPane", json!({"value": false}));
    steps(&mut h, 3);
    assert_eq!(h.state_mut().state()["commentsPanel"]["open"], false);
    // Narrow window: it lies over the page instead.
    let mut n = window(900.0);
    run(&mut n, "view.commentsPane", json!({"value": true}));
    steps(&mut n, 4);
    assert_eq!(n.state_mut().state()["commentsPanel"]["pushed"], false);
}

#[test]
fn compact_mode_starts_from_the_shared_key_then_the_old_word() {
    use crate::shell::initial_compact as c;
    assert!(!c(None, None));
    assert!(c(None, Some("words,compact")), "the old stored word is migrated");
    assert!(!c(Some(false), Some("compact")), "the shared key wins once it exists");
    assert!(c(Some(true), None));
}

/// Card 52 (A5, the shared header): the name and save chip on line 1, the menus under them,
/// the toolbar below; at 1280 px all menus fit; the test hook reports the header.
#[test]
fn menus_sit_under_the_name_above_the_toolbar() {
    let mut h = window(1280.0);
    h.run();
    let t = crate::shell::targets(&h.ctx);
    let y = |k: &str| t[k][1].as_f64().unwrap_or_else(|| panic!("{k} in {t}"));
    assert!(y("menu:View") > y("header:name") + 15.0, "menus under the name: {t}");
    assert!(y("chrome:toolbar") > y("menu:View") + 15.0, "toolbar below: {t}");
    assert!(y("bar:save") < y("menu:View"), "save chip on the name line: {t}");
    assert!(t.get("menu:Menu").is_none_or(|v| v.is_null()), "no one-button fold any more: {t}");
    let st = h.state_mut().state();
    assert_eq!(st["header"]["menus_shown"], st["header"]["menus"], "all menus fit at 1280: {st}");
}

/// Card 52: a 150-character name is cut to fit and never pushes the menus or the right block.
#[test]
fn a_narrow_window_keeps_the_header_on_two_lines() {
    let mut h = window(640.0);
    h.run();
    let t = crate::shell::targets(&h.ctx);
    let y = |k: &str| t[k][1].as_f64().unwrap_or_else(|| panic!("{k} in {t}"));
    assert!(y("menu:File") > y("header:name") + 15.0, "menus still under the name: {t}");
    assert!(t.get("menu:Menu").is_none_or(|v| v.is_null()), "{t}");
    let st = h.state_mut().state();
    assert!(st["header"]["gap"].as_f64().unwrap() >= 24.0, "the reserved gap: {st}");
}

/// Card #109: the comments side panel's layer used to cover the whole page every frame (shut or
/// open), so a click into the page or the mouse wheel over it reached the panel's layer instead:
/// in the browser nothing could be typed or scrolled. Real pointer input over the page must reach
/// the page, with the panel shut and with it open (wide window: it pushes the page aside).
#[test]
fn the_page_takes_clicks_and_the_wheel_with_the_comments_panel_shut_or_open() {
    for open in [false, true] {
        let mut h = window(1400.0);
        run(&mut h, "view.commentsPane", json!({"value": open}));
        steps(&mut h, 4);
        let page = |h: &mut Harness<'static, Win>| {
            let r = h.state_mut().state()["pageRects"][0].clone();
            egui::Rect::from_min_size(
                egui::pos2(r[0].as_f64().unwrap() as f32, r[1].as_f64().unwrap() as f32),
                egui::vec2(r[2].as_f64().unwrap() as f32, r[3].as_f64().unwrap() as f32),
            )
        };
        let before = page(&mut h);
        let pos = egui::pos2(before.center().x, 400.0);
        assert_eq!(h.ctx.layer_id_at(pos).map(|l| l.order), Some(egui::Order::Background), "open={open}: nothing lies over the page at {pos:?}");
        // A click into the page, then typing, edits the document.
        h.input_mut().events.push(Event::PointerMoved(pos));
        steps(&mut h, 1);
        for pressed in [true, false] {
            h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            steps(&mut h, 1);
        }
        type_text(&mut h, "Typed after a click");
        assert!(body_text(&mut h).contains("Typed after a click"), "open={open}: a click into the page lets the user type");
        // The wheel over the page scrolls it.
        let top = page(&mut h).min.y;
        h.input_mut().events.push(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -240.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        });
        steps(&mut h, 4);
        assert!(page(&mut h).min.y < top - 1.0, "open={open}: the wheel over the page scrolls it ({top} -> {})", page(&mut h).min.y);
    }
}

/// Card "One shared app header": the real Docs frame puts every shared header piece exactly
/// where the shared header (starbase_design::header::reference) does, at 1280 and 640 px.
#[test]
fn every_app_gets_the_same_header() {
    for w in [1280.0, 640.0] {
        let h = window(w);
        let bad = starbase_design::header::check_app(&h.ctx, w);
        assert!(bad.is_empty(), "Docs {w}: {bad:?}");
    }
}

/// Card 418: opened while the file is still being read (the page is held in Viewing), the history
/// must not take that Viewing for the reader's own mode and put it back for good.
#[test]
fn history_opened_while_the_file_is_read_gives_back_the_mode_it_opens_in() {
    use crate::shell::{Mode, history_mode};
    for own in [Mode::Editing, Mode::Suggesting] {
        let (mut kept, mut now) = (None, Mode::Viewing);
        let mut frame = |open: bool, held: bool, arrives: bool| {
            if arrives {
                now = own;
            }
            let (k, mode) = history_mode(open, kept, now, held);
            kept = k;
            now = mode.unwrap_or(now);
            now
        };
        assert_eq!(frame(true, true, false), Mode::Viewing);
        assert_eq!(frame(true, true, false), Mode::Viewing);
        assert_eq!(frame(true, false, true), Mode::Viewing, "the history is read-only");
        assert_eq!(frame(true, false, false), Mode::Viewing);
        assert_eq!(frame(false, false, false), own, "closed: her own mode again");
        // Closed before the file arrives: nothing is put back later either.
        assert_eq!(history_mode(true, None, Mode::Viewing, true).0, None);
        assert_eq!(history_mode(false, None, Mode::Viewing, true), (None, None));
        // Opened on a page that is not held: as always.
        assert_eq!(history_mode(true, None, own, false), (Some(own), Some(Mode::Viewing)));
        assert_eq!(history_mode(false, Some(own), Mode::Viewing, false), (None, Some(own)));
    }
}

/// Chromium (James's verify run, PR #378): the older version arrived as a new session after the
/// history had already switched to Viewing, so it came back editable and typing changed it. Any
/// order of events: while the history is open, the page stays read-only.
#[test]
fn older_version_is_read_only_whatever_the_order() {
    let mut h = window(1200.0);
    type_text(&mut h, "first");
    h.state_mut().shell.open_history();
    steps(&mut h, 3);
    assert_eq!(h.state_mut().state()["mode"], json!("viewing"), "{}", h.state_mut().state());
    // The older version lands afterwards as a fresh session (not viewing), the editor still focused.
    let mut doc = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_defaults(&mut doc);
    h.state_mut().app.session = Session::new(doc);
    steps(&mut h, 3);
    let before = body_text(&mut h);
    type_text(&mut h, "zzz");
    assert_eq!(body_text(&mut h), before, "typing must not change an older version");
    assert_eq!(h.state_mut().state()["mode"], json!("viewing"));
}

/// The browser has no voice, so Read aloud is offered nowhere there: not in the Tools
/// menu, the command search or by its keys. The desktop keeps it.
#[test]
fn read_aloud_is_offered_only_where_it_can_speak() {
    for offers in [true, false] {
        let mut h = window(1400.0);
        assert!(h.state().app.offers_read_aloud, "the desktop offers it");
        h.state_mut().app.offers_read_aloud = offers;
        type_text(&mut h, "The teh cat.");
        click(&mut h, "Tools");
        assert_eq!(h.query_by_label_contains("Read aloud").is_some(), offers, "Tools");
        close_menus(&mut h);
        keys(&mut h, Modifiers::ALT, Key::Slash);
        type_text(&mut h, "read aloud");
        let s = h.state_mut().state()["cmdsearch"].clone();
        assert_eq!(s["open"], true, "{s}");
        assert_eq!(s["results"].to_string().contains("Read aloud"), offers, "the command search: {s}");
    }
}

#[test]
fn read_alouds_keys_do_nothing_in_the_browser() {
    let mut h = window(1400.0);
    h.state_mut().app.offers_read_aloud = false;
    type_text(&mut h, "One. Two.");
    keys(&mut h, Modifiers::CTRL | Modifiers::ALT, Key::Space);
    assert!(!h.state().app.session.read_aloud.open);
    assert_eq!(body_text(&mut h).trim(), "One. Two.");
}

/// A right-click in the middle of a misspelt word opens the spelling menu (suggestions, Add to
/// dictionary), measured the way the real-input script does: the word's two edges from the caret.
#[test]
fn a_right_click_on_a_misspelt_word_offers_the_spelling_rows() {
    let mut h = window(1400.0);
    type_text(&mut h, "Plain words here teh end");
    let key = |h: &mut Harness<'static, Win>, key: Key| {
        for pressed in [true, false] {
            h.input_mut().events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
        }
        steps(h, 1);
    };
    let caret = |h: &mut Harness<'static, Win>| wordcraft_ui_egui::canvas::caret_screen(&mut h.state_mut().app).expect("a caret on screen");
    // " end" is 4 characters: 4 left = the word's end, 3 more = its start.
    for _ in 0..4 {
        key(&mut h, Key::ArrowLeft);
    }
    let (end, _) = caret(&mut h);
    for _ in 0..3 {
        key(&mut h, Key::ArrowLeft);
    }
    let (start, height) = caret(&mut h);
    key(&mut h, Key::End);
    let pos = egui::pos2((start.x + end.x) / 2.0, start.y + height / 2.0);
    h.input_mut().events.push(Event::PointerMoved(pos));
    steps(&mut h, 1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        steps(&mut h, 1);
    }
    steps(&mut h, 3);
    let labels: Vec<String> =
        h.query_all(By::new().role(Role::Button)).map(|n| n.accesskit_node().label().unwrap_or_default().trim().to_string()).collect();
    assert!(labels.iter().any(|l| l == "Add to dictionary"), "a right-click at {pos:?} on 'teh' offers Add to dictionary: {labels:?}");
}

// Card #238: the details bar at the bottom of the page.

#[test]
fn details_bar_shows_page_count_and_language_on_a_new_document() {
    let mut h = window(1280.0);
    assert_eq!(h.state_mut().state()["wordCountShown"], json!(true), "never stored = on");
    h.get_by_label("Page 1 of 1");
    h.get_by_label_contains("0 words");
    h.get_by_label_contains("Spelling: English");
}

#[test]
fn details_bar_hides_the_page_item_in_web_layout() {
    let mut h = window(1280.0);
    h.get_by_label("Page 1 of 1");
    h.state_mut().app.run("view.webLayout", json!({})).unwrap();
    h.run();
    assert!(h.query_by_label("Page 1 of 1").is_none(), "web layout has no page item");
    h.get_by_label_contains("0 words");
    h.state_mut().app.run("view.printLayout", json!({})).unwrap();
    h.run();
    h.get_by_label("Page 1 of 1");
}

#[test]
fn details_bar_counts_titles_and_headings_and_selection() {
    let mut h = window(1280.0);
    h.state_mut().app.session.run("format.style", &json!({"style": "Title"})).ok();
    type_text(&mut h, "Trip to Wales");
    // Past the debounce: the total follows the engine's count (titles and headings count).
    h.state_mut().shell.reset_word_count();
    steps(&mut h, 3);
    h.get_by_label_contains("3 words");
    keys(&mut h, Modifiers::COMMAND, Key::A);
    steps(&mut h, 3);
    h.get_by_label_contains("3 of 3 words");
    assert!(h.query_by_label("Language for new documents…").is_none(), "menu closed at rest");
}

#[test]
fn details_bar_total_is_the_word_count_windows_total() {
    let mut h = window(1280.0);
    type_text(&mut h, "one two three four");
    let dialog = h.state_mut().app.session.run("review.wordCount", &json!({})).unwrap()["words"].as_u64().unwrap();
    let bar = h.state_mut().app.cached_status_counts().words as u64;
    assert_eq!(dialog, bar);
    assert!(!h.state_mut().app.session.prefs.count_notes, "footnotes are left out, as Google Docs counts");
}

#[test]
fn details_bar_count_lines() {
    use wordcraft_ui_egui::StatusCount;
    assert_eq!(crate::wordcount::count_line(StatusCount::Words, 1204, Some(11)), "11 of 1,204 words");
    assert_eq!(crate::wordcount::count_line(StatusCount::Characters, 6830, None), "6,830 characters");
    assert!(crate::wordcount::counted_note(false).contains("headings"));
}

/// The 100-page measurement (spec: < 5 ms per recount in the wasm build; this is the native
/// number, printed for the PR). ~25,000 words with a table.
#[test]
fn details_bar_recount_time_on_a_hundred_pages() {
    let mut h = window(1280.0);
    // About 100 pages: 200 paragraphs of 256 words (~500 words a page). Built through the engine
    // commands: typing text events ending in "\n" left the document with no words (card 238).
    const PARAS: usize = 200;
    let para = "The quick brown fox jumps over the lazy dog near the river bank today and again. ".repeat(16);
    for i in 0..PARAS {
        let s = &mut h.state_mut().app.session;
        s.run("text.insert", &json!({"text": para})).unwrap();
        if i + 1 < PARAS {
            s.run("text.newParagraph", &json!({})).unwrap();
        }
    }
    let set_up = h.state_mut().app.cached_status_counts().words;
    assert_eq!(set_up, PARAS * 256, "the set-up text is all in the document");
    let t0 = std::time::Instant::now();
    h.state_mut().app.session.run("text.insert", &json!({"text": "x"})).unwrap();
    let words = h.state_mut().app.cached_status_counts().words;
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    // Written past the test's output capture, so the check script's log shows the number.
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "test details_bar_recount_timing: {words} words in {ms:.2} ms (test profile: optimised)");
    assert_eq!(words, set_up + 1);
    // Measured 5.2 ms here (debug, CT105, 51,201 words); the limit leaves room for a busy box.
    assert!(ms < 100.0, "recount took {ms:.2} ms");
}

// ---------------------------------------------------------------- card 239: synonyms on double-click

/// Types `text`, selects `word` and lets the strip's double-click wait run out (as if `word` had
/// just been double-clicked).
fn synonyms_for(h: &mut Harness<'static, Win>, text: &str, word: &str) {
    run(h, "text.insert", json!({"text": text, "raw": true}));
    run(h, "select.text", json!({"text": word}));
    steps(h, 2);
    h.state_mut().shell.synonyms.pending = Some(-10.0);
    steps(h, 2);
}

fn first_para(h: &Harness<'static, Win>) -> String {
    h.state().app.session.doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().find_map(|b| b.as_para()).unwrap().text.clone()
}

/// Lets the 300 ms guard pass and the pointer "move onto" the strip.
fn arm(h: &mut Harness<'static, Win>) {
    let o = h.state_mut().shell.synonyms.open.as_mut().expect("the strip is open");
    o.at -= 1.0;
    o.moved_onto = true;
}

#[test]
fn card239_strip_only_while_editing_and_only_for_words_with_an_entry() {
    crate::synonyms::set_on(true);
    let mut h = window(1400.0);
    synonyms_for(&mut h, "the project held up", "held");
    let o = h.state().shell.synonyms.open.as_ref().expect("Editing: the strip opens for held");
    assert_eq!(o.senses[0].words[0], "kept");
    h.state_mut().shell.synonyms.open = None;
    run(&mut h, "select.text", json!({"text": "the"}));
    h.state_mut().shell.synonyms.pending = Some(-10.0);
    steps(&mut h, 2);
    assert!(h.state().shell.synonyms.open.is_none(), "no entry: no strip at all");
    crate::shell::set_mode(&mut h.state_mut().app, crate::shell::Mode::Viewing);
    steps(&mut h, 2);
    run(&mut h, "select.text", json!({"text": "held"}));
    h.state_mut().shell.synonyms.pending = Some(-10.0);
    steps(&mut h, 2);
    assert!(h.state().shell.synonyms.open.is_none(), "Viewing: no strip");
    crate::shell::set_mode(&mut h.state_mut().app, crate::shell::Mode::Editing);
    crate::synonyms::set_on(false);
    run(&mut h, "select.text", json!({"text": "held"}));
    h.state_mut().shell.synonyms.pending = Some(-10.0);
    steps(&mut h, 2);
    assert!(h.state().shell.synonyms.open.is_none(), "turned off: no strip");
    crate::synonyms::set_on(true);
}

#[test]
fn card239_clicks_count_only_after_300ms_and_a_move_onto_the_strip() {
    crate::synonyms::set_on(true);
    let mut h = window(1400.0);
    synonyms_for(&mut h, "a larger room", "larger");
    let now = h.state().shell.synonyms.open.as_ref().unwrap().at;
    assert!(!h.state().shell.synonyms.armed(now + 0.1), "within 300 ms: ignored");
    h.state_mut().shell.synonyms.open.as_mut().unwrap().moved_onto = true;
    assert!(!h.state().shell.synonyms.armed(now + 0.29), "still within 300 ms");
    assert!(h.state().shell.synonyms.armed(now + 0.31), "after 300 ms, pointer moved onto it: counts");
    h.state_mut().shell.synonyms.open.as_mut().unwrap().moved_onto = false;
    assert!(!h.state().shell.synonyms.armed(now + 5.0), "a click aimed at the text before the strip slid under it");
    // An early click on the strip goes to the text: nothing is swapped.
    let r = h.state().shell.synonyms.open.as_ref().unwrap().rect.expect("drawn");
    h.event(egui::Event::PointerMoved(r.center()));
    h.event(egui::Event::PointerButton { pos: r.center(), button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.event(egui::Event::PointerButton { pos: r.center(), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    steps(&mut h, 2);
    assert!(first_para(&h).contains("larger"), "an early click swaps nothing: {}", first_para(&h));
}

#[test]
fn card239_swap_keeps_capitals_and_undo_restores() {
    crate::synonyms::set_on(true);
    let mut h = window(1400.0);
    synonyms_for(&mut h, "Responsible people", "Responsible");
    arm(&mut h);
    let ctx = h.ctx.clone();
    let w = &mut *h.state_mut();
    w.shell.synonyms.swap(&mut w.app, &ctx, "reliable");
    steps(&mut h, 2);
    assert_eq!(first_para(&h), "Reliable people", "first capital copied");
    let m = starbase_design::ui::message_bar::current(&h.ctx).expect("message bar");
    assert_eq!(m.text, "Replaced “Responsible” with “Reliable”");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(first_para(&h), "Responsible people", "one Undo step");
    assert_eq!(starbase_spell::thesaurus::match_case("LARGER", "bigger"), "BIGGER");
}

#[test]
fn card239_down_moves_into_the_strip_and_enter_swaps() {
    crate::synonyms::set_on(true);
    let mut h = window(1400.0);
    synonyms_for(&mut h, "a larger room", "larger");
    keys(&mut h, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(h.state().shell.synonyms.open.as_ref().map(|o| o.focus), Some(Some(0)), "Down highlights the first word");
    keys(&mut h, Modifiers::NONE, Key::ArrowRight);
    keys(&mut h, Modifiers::NONE, Key::Enter);
    steps(&mut h, 2);
    assert_eq!(first_para(&h), "a greater room");
    // Esc first gives the old behaviour: the strip closes, the word stays selected.
    synonyms_for(&mut h, " held", "held");
    assert!(h.state().shell.synonyms.open.is_some(), "held: strip open");
    keys(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().shell.synonyms.open.is_none());
    assert_eq!(h.state().app.session.selected_text(), "held");
}

#[test]
fn card239_a_swap_in_suggesting_is_a_suggestion() {
    crate::synonyms::set_on(true);
    let mut h = window(1400.0);
    run(&mut h, "text.insert", json!({"text": "she held it", "raw": true}));
    crate::shell::set_mode(&mut h.state_mut().app, crate::shell::Mode::Suggesting);
    steps(&mut h, 2);
    run(&mut h, "select.text", json!({"text": "held"}));
    h.state_mut().shell.synonyms.pending = Some(-10.0);
    steps(&mut h, 2);
    let ctx = h.ctx.clone();
    let w = &mut *h.state_mut();
    w.shell.synonyms.swap(&mut w.app, &ctx, "gripped");
    steps(&mut h, 2);
    let doc = &h.state().app.session.doc;
    let p = doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().find_map(|b| b.as_para()).unwrap();
    let mut off = 0;
    let (mut del, mut ins) = (String::new(), String::new());
    for r in &p.runs {
        let t = &p.text[off..off + r.len];
        if r.props.del.is_some() {
            del.push_str(t);
        }
        if r.props.ins.is_some() {
            ins.push_str(t);
        }
        off += r.len;
    }
    assert_eq!((del.as_str(), ins.as_str()), ("held", "gripped"), "a tracked swap: old struck, new inserted");
    let m = starbase_design::ui::message_bar::current(&h.ctx).expect("message bar");
    assert_eq!(m.text, "Suggested “gripped” for “held”");
}

#[test]
fn card239_raw_insert_over_a_word_is_a_suggestion_in_suggesting_mode() {
    let mut h = window(1400.0);
    run(&mut h, "text.insert", json!({"text": "waterfalls walk at", "raw": true}));
    crate::shell::set_mode(&mut h.state_mut().app, crate::shell::Mode::Suggesting);
    steps(&mut h, 2);
    assert!(h.state().app.session.doc.settings.track_changes, "Suggesting = track changes");
    run(&mut h, "select.text", json!({"text": "walk"}));
    let depth = h.state().app.session.undo_labels().len();
    run(&mut h, "text.insert", json!({"text": "hike", "raw": true}));
    let doc = &h.state().app.session.doc;
    let p = doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().find_map(|b| b.as_para()).unwrap();
    let mut off = 0;
    let (mut del, mut ins) = (String::new(), String::new());
    for r in &p.runs {
        let t = &p.text[off..off + r.len];
        if r.props.del.is_some() {
            del.push_str(t);
        }
        if r.props.ins.is_some() {
            ins.push_str(t);
        }
        off += r.len;
    }
    eprintln!("CARD239 text={:?} deleted={del:?} inserted={ins:?} undo_steps={}", p.text, h.state().app.session.undo_labels().len() - depth);
    assert_eq!(p.text, "waterfalls hikewalk at", "new word inserted before the struck old word");
    assert_eq!(del, "walk", "the old word is a tracked deletion");
    assert_eq!(ins, "hike", "the new word is a tracked insertion");
    assert_eq!(h.state().app.session.undo_labels().len() - depth, 1, "one Undo step");
    run(&mut h, "edit.undo", json!({}));
    let p = h.state().app.session.doc.story(wordcraft_doc::StoryRef::Body).unwrap().iter().find_map(|b| b.as_para()).unwrap().clone();
    assert_eq!(p.text, "waterfalls walk at");
    assert!(p.runs.iter().all(|r| r.props.del.is_none() && r.props.ins.is_none()), "undo removes the suggestion");
}

#[test]
fn the_shell_settles_with_no_font_pending() {
    // Card 283: reading the document's fonts must not itself ask for another frame, or the app repaints forever.
    let mut h = window(1280.0);
    h.run();
    h.run();
    let w = h.state_mut();
    assert_eq!(w.shell.used_fonts.as_ref().map(|(r, _)| *r), Some(w.app.session.rev()), "the font read is cached at the current revision");
}

/// Card 282 (D): "Expand comments" shows a card for every comment with an anchor, at any window
/// width, also when another comment of the file has no range start.
#[test]
fn expanded_comments_show_cards_at_1280_and_1920_with_an_unanchored_comment() {
    for width in [1280.0, 1920.0] {
        let mut h = window(width);
        crate::looks::apply(&mut h.state_mut().app);
        steps(&mut h, 2);
        type_text(&mut h, "alpha beta gamma delta");
        let mut ids = Vec::new();
        for word in ["alpha", "beta", "gamma"] {
            run(&mut h, "select.text", json!({"text": word}));
            let app = &mut h.state_mut().app;
            ids.push(app.run("review.newComment", json!({"text": "A note"})).unwrap()["id"].as_u64().unwrap() as u32);
            steps(&mut h, 4);
            let app = &mut h.state_mut().app;
            wordcraft_ui_egui::canvas::deselect_balloon(app);
        }
        // The third comment loses its range start (a file from another program).
        let extra = ids[2] + 100;
        let app = &mut h.state_mut().app;
        let c = app.session.doc.comments[&ids[2]].clone();
        app.session.doc.comments.insert(extra, c);
        app.run("caret.docEnd", json!({})).unwrap();
        steps(&mut h, 4);
        let app = &h.state().app;
        assert_eq!(app.comments_beside(), wordcraft_ui_egui::CommentsBeside::Cards);
        let widths: Vec<f32> = app.canvas.balloon_rects.iter().map(|(_, r)| r.width()).collect();
        assert!(widths.len() >= 3 && widths.iter().all(|w| *w > 100.0), "{width}: a full card for each anchored comment, {widths:?}");
    }
}

/// Card 293 S8, test 23 (Docs): File > New opens the shared New popup saving in the open file's
/// folder with "Opens in a new tab", and the File menu has no "New from a template…".
#[test]
fn t23_docs_file_new_opens_the_popup_in_this_folder() {
    fn has_template_row(items: &[crate::shell::Item]) -> bool {
        use crate::shell::Item;
        items.iter().any(|i| match i {
            Item::Cmd(label, id, ..) => *id != "stardocs.saveTemplate" && (label.contains("template") || id.contains("template")),
            Item::Sub(_, inner) => has_template_row(inner),
            _ => false,
        })
    }
    assert!(!crate::shell::MENUS.iter().any(|(_, items)| has_template_row(items)), "the only row about templates is Save as template (card 629)");
    let mut h = window(1280.0);
    h.state_mut().shell.open_new("ann/Home projects", "ann");
    steps(&mut h, 6);
    h.get_by_label("New document");
    h.get_by_label_contains("Home projects");
    h.get_by_label("Opens in a new tab");
    h.get_by_label("Cancel").click();
    steps(&mut h, 6);
    assert!(h.query_by_label("Opens in a new tab").is_none(), "Cancel closes the popup and makes nothing");
}

/// Card 293 S8 follow-up, test 30 (Docs): the browser blocked the new tab, so the popup is gone
/// and the "Made … Open" bar offers the file; with the tab opened there is no bar.
#[test]
fn t30_docs_a_blocked_new_tab_shows_the_made_bar() {
    let mut h = window(1280.0);
    h.state_mut().shell.open_new("ann/Home projects", "ann");
    steps(&mut h, 4);
    let ctx = h.ctx.clone();
    h.state_mut().shell.new_made(&ctx, "abc", "Garden jobs.docx", true);
    steps(&mut h, 4);
    assert!(h.query_by_label_contains("Made").is_none(), "a tab was opened: no bar");
    h.state_mut().shell.new_made(&ctx, "abc", "Garden jobs.docx", false);
    steps(&mut h, 4);
    h.get_by_label_contains("Made \u{201c}Garden jobs\u{201d}.");
    let said = starbase_design::ui::message_bar::current(&ctx).expect("the bar has a message");
    assert_eq!(said.action.as_deref(), Some("Open"));
}

// Card 342: the toolbar reads the selection's formatting from a cache, rebuilt only when what it
// reads changed. Each test checks the toolbar against a fresh `format.state` after the change, so a
// cache that is never refreshed shows a stale toolbar and fails.

/// The toolbar's state as the window reports it.
fn toolbar(h: &mut Harness<'static, Win>) -> Value {
    steps(h, 2);
    h.state_mut().state()["toolbar"].clone()
}

/// Fails unless the toolbar shows what the engine says now (`what` names the step).
fn toolbar_is_current(h: &mut Harness<'static, Win>, what: &str) {
    let t = toolbar(h);
    let f = h.state_mut().app.run("format.state", json!({})).unwrap();
    let zoom = h.state_mut().view("zoom").as_f64().unwrap();
    assert_eq!(t["bold"], f["bold"], "{what}: bold, toolbar {t} engine {f}");
    assert_eq!(t["italic"], f["italic"], "{what}: italic");
    assert_eq!(t["size"].as_f64(), f["size"].as_f64().or(Some(0.0)), "{what}: size");
    assert_eq!(t["font"].as_str().unwrap_or(""), f["font"].as_str().unwrap_or(""), "{what}: font");
    assert_eq!(t["zoom"].as_f64(), Some(zoom), "{what}: zoom");
}

#[test]
fn toolbar_follows_the_caret_when_the_selection_changes() {
    let mut h = window(1400.0);
    type_text(&mut h, "plain ");
    run(&mut h, "format.bold", json!({}));
    type_text(&mut h, "strong");
    assert_eq!(toolbar(&mut h)["bold"], true, "caret at the end of bold text");
    toolbar_is_current(&mut h, "after typing");
    run(&mut h, "caret.docStart", json!({}));
    assert_eq!(toolbar(&mut h)["bold"], false, "caret moved to the plain start: the Bold button lets go");
    toolbar_is_current(&mut h, "caret at the start");
    run(&mut h, "caret.docEnd", json!({}));
    assert_eq!(toolbar(&mut h)["bold"], true, "caret back at the end");
    toolbar_is_current(&mut h, "caret back at the end");
}

#[test]
fn toolbar_follows_style_change_undo_and_redo() {
    let mut h = window(1400.0);
    type_text(&mut h, "some words");
    run(&mut h, "select.all", json!({}));
    run(&mut h, "format.bold", json!({}));
    assert_eq!(toolbar(&mut h)["bold"], true);
    toolbar_is_current(&mut h, "bold on");
    run(&mut h, "edit.undo", json!({}));
    assert_eq!(toolbar(&mut h)["bold"], false, "undo turns Bold off");
    toolbar_is_current(&mut h, "undone");
    run(&mut h, "edit.redo", json!({}));
    assert_eq!(toolbar(&mut h)["bold"], true, "redo turns it on again");
    toolbar_is_current(&mut h, "redone");
    run(&mut h, "para.style", json!({"style": "Heading 1"}));
    let t = toolbar(&mut h);
    assert!(t["style"].as_str().is_some_and(|s| s.to_lowercase().contains("heading 1")), "style box after Heading 1: {t}");
    toolbar_is_current(&mut h, "heading style");
    run(&mut h, "view.zoom", json!({"value": 150}));
    toolbar_is_current(&mut h, "zoom changed");
}

#[test]
fn toolbar_follows_a_switch_to_another_document() {
    let mut h = window(1400.0);
    type_text(&mut h, "first");
    run(&mut h, "select.all", json!({}));
    run(&mut h, "format.bold", json!({}));
    assert_eq!(toolbar(&mut h)["bold"], true);
    let before = h.state().app.session.document_id();
    run(&mut h, "file.new", json!({"template": "blank"}));
    assert_ne!(h.state().app.session.document_id(), before, "a different document is open");
    assert_eq!(toolbar(&mut h)["bold"], false, "the new document's caret is not bold");
    toolbar_is_current(&mut h, "new document");
}

#[test]
fn toolbar_is_not_rebuilt_while_nothing_changes() {
    let mut h = window(1400.0);
    type_text(&mut h, "steady");
    // Fonts that another test of this program adds are a real change; read here, so that one just before the count is allowed too.
    let fonts = crate::bundled_fonts::epoch();
    steps(&mut h, 4);
    let before = h.state().shell.fmt.builds;
    steps(&mut h, 30);
    let added = crate::bundled_fonts::epoch() - fonts;
    let again = h.state().shell.fmt.builds - before;
    assert!(u64::from(again) <= added, "30 idle frames read format.state again {again} times ({added} fonts added)");
    run(&mut h, "select.all", json!({}));
    assert!(h.state().shell.fmt.builds > before, "a new selection is read again");
}

/// Card 342's numbers: the toolbar's per-frame cost on a large document with everything selected, read the old way
/// (two JSON round trips) and through the cache. The times are printed only: on a busy machine they say little. What must hold is
/// counted: reads without a change ask the engine once. Run: cargo test bench_toolbar_reading
#[test]
fn bench_toolbar_reading() {
    let mut h = window(1400.0);
    for _ in 0..200 {
        type_text(&mut h, &"The quick brown fox jumps over the lazy dog. ".repeat(20));
        keys(&mut h, Modifiers::NONE, Key::Enter);
    }
    run(&mut h, "select.all", json!({}));
    let n = 200;
    let app = &mut h.state_mut().app;
    let t = std::time::Instant::now();
    for _ in 0..n {
        let _ = crate::shell::read_current(app);
        let _ = app.run("view.state", json!({}));
    }
    let old = t.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
    let mut cache = crate::shell::FormatCache::default();
    // Fonts that another test of this program adds meanwhile are a real change: read again, once each.
    let fonts = crate::bundled_fonts::epoch();
    let t = std::time::Instant::now();
    for _ in 0..n {
        let _ = cache.current(app);
    }
    let new = t.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
    let chars = app.session.doc.plain_text(wordcraft_doc::StoryRef::Body).len();
    let line = format!("BENCH docs toolbar, {chars} chars selected: old {old:.4} ms/frame, cached {new:.4} ms/frame, rebuilds {}", cache.builds);
    println!("{line}");
    let added = crate::bundled_fonts::epoch() - fonts;
    assert!(
        cache.builds >= 1 && u64::from(cache.builds) <= 1 + added,
        "{n} reads of an unchanged document asked the engine again ({added} fonts added): {line}"
    );
}

/// Card 142 slice 7b (James: default styles apply to NEW documents only): an open document's words
/// and styles never change, and it is not marked unsaved, when my default styles arrive from the
/// account or change there. `mystyles::saved` reads them only when a document is made or at Use my
/// default styles (natively the stored key stands in for the account's answer, the same read).
/// The next new document gets them.
#[test]
fn s7b_my_default_styles_arriving_never_change_the_open_document() {
    let mut h = window(1400.0);
    type_text(&mut h, "Chapter");
    run(&mut h, "para.style", json!({"style": "Heading 1"}));
    h.state_mut().app.session.dirty = false;
    let styles = |h: &Harness<'static, Win>| serde_json::to_string(&h.state().app.session.doc.styles.styles).unwrap();
    let (before, text) = (styles(&h), body_text(&mut h));
    let heading1 = |h: &Harness<'static, Win>| h.state().app.session.doc.styles.get("Heading1").map(|s| (s.chr.italic, s.chr.size));
    let was = heading1(&h);
    for (italic, size) in [(Some(true), None), (None, Some(30.0))] {
        let mut mine = wordcraft_engine::blank_document(&Default::default());
        crate::shell::docs_look(&mut mine);
        let h1 = std::sync::Arc::make_mut(&mut mine.styles).get_mut("Heading1").unwrap();
        h1.chr.italic = italic.or(h1.chr.italic);
        h1.chr.size = size.or(h1.chr.size);
        let ours: Vec<_> = mine.styles.styles.iter().filter(|s| starbase_design::settings::DOCS_STYLES.contains(&s.id.as_str())).collect();
        let json = serde_json::to_string(&ours).unwrap();
        assert!(starbase_design::settings_view::to_account("stardocs.myStyles", &json).is_some(), "Docs' styles fit the account");
        crate::shell::store::set("stardocs.myStyles", &json);
        steps(&mut h, 5);
        assert_eq!(styles(&h), before, "the open document's styles never change");
        assert_eq!(heading1(&h), was);
        assert_eq!(body_text(&mut h), text, "nor its words");
        assert!(!h.state().app.session.dirty, "and it is not marked unsaved");
    }
    menu(&mut h, &["File", "New document"]);
    assert_eq!(heading1(&h).and_then(|(_, s)| s), Some(30.0), "the next new document starts with them");
    assert_eq!(body_text(&mut h).trim(), "", "a new document");
}

/// A document with "the" three times in the text and once in a table cell, the Navigation pane
/// open with its search box focused (what Ctrl+F does).
fn find_window() -> Harness<'static, Win> {
    let mut h = window(1280.0);
    run(&mut h, "text.insert", json!({"text": "the cat and the dog and the bird"}));
    run(&mut h, "insert.table", json!({"rows": 1, "cols": 2}));
    run(&mut h, "text.insert", json!({"text": "in the cell"}));
    keys(&mut h, Modifiers::COMMAND, Key::F);
    steps(&mut h, 3);
    assert!(h.state().app.session.view.nav_pane, "Ctrl+F opens the Navigation pane");
    h
}

fn painted(h: &Harness<'static, Win>) -> usize {
    h.state().app.canvas.find_painted
}

/// Card 353 A: Ctrl+F then typing marks every match in the text and the table cells on the page
/// as you type, with no Reading Highlight; clearing the box or closing the pane removes them.
#[test]
fn ctrl_f_marks_every_match_on_the_page_as_you_type() {
    let mut h = find_window();
    assert_eq!(painted(&h), 0, "nothing marked before anything is typed");
    assert!(!h.state().app.session.find.highlight, "Reading Highlight is not what marks them");
    type_text(&mut h, "the");
    steps(&mut h, 3);
    assert_eq!(h.state().app.session.find.results.len(), 4, "3 in the text, 1 in the table cell");
    assert_eq!(painted(&h), 4, "every match is marked on the page");
    // One more letter, one fewer match ("the" -> "thex" matches nothing).
    type_text(&mut h, "x");
    steps(&mut h, 3);
    assert_eq!(painted(&h), 0);
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    steps(&mut h, 3);
    assert_eq!(painted(&h), 4, "back to the 4 matches");
    // Clearing the box removes the marks.
    for _ in 0..3 {
        keys(&mut h, Modifiers::NONE, Key::Backspace);
    }
    steps(&mut h, 3);
    assert_eq!(painted(&h), 0, "an empty box marks nothing");
    // Closing the pane removes them too.
    type_text(&mut h, "the");
    steps(&mut h, 3);
    assert_eq!(painted(&h), 4);
    run(&mut h, "view.navigationPane", json!({"value": false}));
    steps(&mut h, 3);
    assert_eq!(painted(&h), 0, "a closed pane leaves no marks");
}

/// Card 353 A: an edit while marks show re-marks (a word inserted before the matches), not
/// leaving the marks at their old places.
#[test]
fn marks_follow_an_edit() {
    let mut h = find_window();
    type_text(&mut h, "the");
    steps(&mut h, 3);
    assert_eq!(painted(&h), 4);
    run(&mut h, "caret.docStart", json!({}));
    run(&mut h, "text.insert", json!({"text": "the the "}));
    steps(&mut h, 6);
    assert_eq!(h.state().app.session.find.results.len(), 6, "the list is searched again too");
    assert_eq!(painted(&h), 6, "the new matches are marked");
}

/// Card 353 A: the marks are on the screen only: the saved file and the PDF export are the same
/// bytes with the search open and marking as with no search at all.
/// Blanks the export-time fields of a PDF (Info/XMP dates, XMP Instance/DocumentID, trailer ID) so two exports can be compared byte for byte.
pub(crate) fn without_pdf_clock(pdf: &[u8]) -> Vec<u8> {
    let mut s = String::from_utf8_lossy(pdf).into_owned();
    for (open, close) in [("(D:", ")"), ("Date>", "<"), ("InstanceID>", "<"), ("DocumentID>", "<"), ("/ID[", "]")] {
        let mut at = 0;
        while let Some(i) = s[at..].find(open) {
            let a = at + i + open.len();
            let Some(j) = s[a..].find(close) else { break };
            s.replace_range(a..a + j, "");
            at = a;
        }
    }
    s.into_bytes()
}

/// 15 Dec flake: the XMP DocumentID (a hash made from the export time) differed between two exports of one document.
/// Two PDFs that differ only in their clock-made fields compare equal; a real content change still shows.
#[test]
fn pdf_comparison_ignores_every_clock_made_field_and_nothing_else() {
    let pdf = |date: &str, doc: &str, inst: &str, id: &str, body: &str| {
        format!("%PDF-1.7\n{body}(D:{date})/ID[<{id}>]\n<xmp:CreateDate>{date}</xmp:CreateDate><xmpMM:InstanceID>{inst}</xmpMM:InstanceID><xmpMM:DocumentID>{doc}</xmpMM:DocumentID></x>")
            .into_bytes()
    };
    let a = pdf("20261215060801", "g8BoADzOxf4QNtbmQ5xwUw==", "i1", "aa", "text one");
    let b = pdf("20261215060802", "VsHCj3MuGj0HxFEOksXZqA==", "i2", "bb", "text one");
    assert_eq!(without_pdf_clock(&a), without_pdf_clock(&b), "only clock fields differ");
    let c = pdf("20261215060802", "VsHCj3MuGj0HxFEOksXZqA==", "i2", "bb", "text two");
    assert_ne!(without_pdf_clock(&a), without_pdf_clock(&c), "a real content change still shows");
}

/// Card 648: a double press of Print is known by its pages, also when the clock's second turns in between.
#[test]
fn a_second_later_the_print_is_of_the_same_pages() {
    let mut h = window(1400.0);
    type_text(&mut h, "one");
    h.state_mut().app.session.doc.core.created.clear();
    let pdf = |h: &mut Harness<'static, Win>| h.state_mut().app.session.print_pdf(&json!({})).unwrap().0;
    let first = pdf(&mut h);
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    let later = pdf(&mut h);
    assert_ne!(first, later, "control: the time is in it");
    let pages = starbase_design::browser_print::pages;
    assert_eq!(pages(&first), pages(&later));
    type_text(&mut h, " two");
    assert!(body_text(&mut h).contains("one two"), "control: it is in the document");
    assert_ne!(pages(&first), pages(&pdf(&mut h)), "a change is other pages");
}

#[test]
fn marks_never_reach_the_saved_file_or_the_pdf() {
    let mut h = find_window();
    let save = |h: &Harness<'static, Win>| wordcraft_engine::io::save_bytes("a.docx", &h.state().app.session.doc).unwrap();
    // The PDF carries its creation time (Info dates, XMP dates) and an ID made from it: blank those so two exports
    // a second apart still compare equal (13 Dec: this flaked across a second boundary). Every other byte must match.
    let pdf = |h: &mut Harness<'static, Win>| without_pdf_clock(&h.state_mut().app.session.print_pdf(&json!({})).unwrap().0);
    let (saved, printed, rev) = (save(&h), pdf(&mut h), h.state().app.session.rev());
    type_text(&mut h, "the");
    steps(&mut h, 3);
    assert_eq!(painted(&h), 4, "the marks are showing");
    assert!(h.state().app.session.find.live);
    assert_eq!(save(&h), saved, "the saved file is the same");
    assert_eq!(pdf(&mut h), printed, "the PDF is the same");
    assert_eq!(h.state().app.session.rev(), rev, "and the search is not an edit of the document");
}

/// What the Results header says ("2 of 4", "No results").
fn find_count_text(h: &Harness<'static, Win>) -> String {
    let find = h.state().app.session.find.clone();
    let n = find.results.len();
    let text = if n == 0 { "No results".to_string() } else { format!("{} of {n}", find.current + 1) };
    // The same words must be on the screen, not only in the state.
    assert!(h.query_by_label(&text).is_some(), "the Results header shows {text:?}");
    text
}

fn current(h: &Harness<'static, Win>) -> usize {
    h.state().app.session.find.current
}

/// Card 353 B: the first match at or after where the cursor was is the current one when the search
/// starts, marked in the strong colour on the page; the header says which one of how many.
#[test]
fn the_first_match_after_the_cursor_is_current_when_the_search_starts() {
    let mut h = find_window();
    // The cursor is at the end of the table cell: nothing after it, so the search wraps to the first.
    type_text(&mut h, "the");
    steps(&mut h, 3);
    assert_eq!(current(&h), 0);
    assert_eq!(find_count_text(&h), "1 of 4");
    assert_eq!(h.state().app.canvas.find_painted_current, 1, "one mark is the strong one");
    assert_eq!(painted(&h), 4, "the others stay soft");
    // Cursor between the 2nd and 3rd match: the 3rd is current, "3 of 4" before any pick.
    let mut h = find_window();
    run(&mut h, "caret.docStart", json!({}));
    for _ in 0..12 {
        run(&mut h, "caret.right", json!({}));
    }
    keys(&mut h, Modifiers::COMMAND, Key::F);
    steps(&mut h, 3);
    type_text(&mut h, "the");
    steps(&mut h, 3);
    assert_eq!(current(&h), 1, "the 2nd 'the' (offset 12) is the first at or after the cursor");
    assert_eq!(find_count_text(&h), "2 of 4");
    // More letters do not walk it forward with the selection.
    type_text(&mut h, " ");
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    steps(&mut h, 3);
    assert_eq!(current(&h), 1);
}

/// Card 353 B: the arrows and Enter / Shift+Enter in the box step through the matches and wrap.
#[test]
fn the_arrows_and_enter_step_through_the_matches_and_wrap() {
    let mut h = find_window();
    type_text(&mut h, "the");
    steps(&mut h, 3);
    assert_eq!(find_count_text(&h), "1 of 4");
    // Enter and Shift+Enter in the box, and the box keeps the cursor.
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(find_count_text(&h), "2 of 4");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(find_count_text(&h), "4 of 4");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(find_count_text(&h), "1 of 4", "Enter on the last wraps to the first");
    keys(&mut h, Modifiers::SHIFT, Key::Enter);
    assert_eq!(find_count_text(&h), "4 of 4", "Shift+Enter on the first wraps to the last");
    assert_eq!(h.state().app.canvas.find_painted_current, 1);
    type_text(&mut h, "x");
    assert_eq!(find_count_text(&h), "No results", "the box still has the keyboard");
    keys(&mut h, Modifiers::NONE, Key::Backspace);
    steps(&mut h, 3);
    // The stepped-to match is the selection.
    let sel = h.state().app.session.sel.clone();
    assert_eq!(Some((sel.anchor, sel.focus)), h.state().app.session.find.results.get(current(&h)).cloned());
    // The arrows do the same.
    let at = current(&h);
    click(&mut h, "Next match");
    assert_eq!(current(&h), (at + 1) % 4, "down is the next match");
    while current(&h) != 3 {
        click(&mut h, "Next match");
    }
    click(&mut h, "Next match");
    assert_eq!((current(&h), find_count_text(&h).as_str()), (0, "1 of 4"), "down on the last wraps to the first");
    click(&mut h, "Previous match");
    assert_eq!((current(&h), find_count_text(&h).as_str()), (3, "4 of 4"), "up on the first wraps to the last");
    click(&mut h, "Previous match");
    assert_eq!(find_count_text(&h), "3 of 4");
    assert_eq!(h.state().app.canvas.find_painted_current, 1);
}

/// Card 353 B: nothing to step through: "No results", the arrows greyed, Enter does nothing.
#[test]
fn no_matches_greys_the_arrows_and_enter_does_nothing() {
    let mut h = find_window();
    type_text(&mut h, "zzz");
    steps(&mut h, 3);
    assert_eq!(find_count_text(&h), "No results");
    assert!(h.get(By::new().label("Previous match")).accesskit_node().is_disabled());
    assert!(h.get(By::new().label("Next match")).accesskit_node().is_disabled());
    let before = h.state().app.session.sel.clone();
    keys(&mut h, Modifiers::NONE, Key::Enter);
    keys(&mut h, Modifiers::SHIFT, Key::Enter);
    assert_eq!(h.state().app.session.sel, before, "nothing moved");
    assert_eq!(h.state().app.canvas.find_painted_current, 0);
    // Card 353 C: a click on a greyed arrow (the shared row, as in Sheets) moves nothing either.
    h.get(By::new().label("Next match")).click();
    h.get(By::new().label("Previous match")).click();
    steps(&mut h, 3);
    assert_eq!(h.state().app.session.sel, before, "a greyed arrow steps nothing");
    assert_eq!(find_count_text(&h), "No results");
}

/// Card 353 B: clicking a row makes that match the current one (strong mark, selected, header
/// updated) and nothing else changes colour.
#[test]
fn clicking_a_row_makes_that_match_current() {
    let mut h = find_window();
    type_text(&mut h, "the");
    steps(&mut h, 3);
    assert_eq!(current(&h), 0);
    let rows: Vec<_> = h.query_all(By::new().label_contains("the cat and")).collect();
    assert_eq!(rows.len(), 3, "the three matches in the first paragraph have a row each");
    rows[2].click();
    steps(&mut h, 3);
    assert_eq!(current(&h), 2, "the third row is the third match");
    assert_eq!(find_count_text(&h), "3 of 4");
    assert_eq!(h.state().app.canvas.find_painted_current, 1, "one strong mark on the page");
    assert_eq!(painted(&h), 4);
    let sel = h.state().app.session.sel.clone();
    assert_eq!(Some((sel.anchor, sel.focus)), h.state().app.session.find.results.get(2).cloned(), "the match is selected");
}

/// Card 353 D: after a click on an arrow, a result row or the count, the keyboard is still in the
/// search box, so Enter steps again and never replaces the selected (matched) text on the page.
/// (The reviewer of #1020 found a click on an arrow gave the page the keyboard: the next Enter
/// replaced the match with a new paragraph.)
#[test]
fn clicking_the_arrows_rows_or_count_keeps_the_keyboard_in_the_search_box() {
    let mut h = find_window();
    type_text(&mut h, "the");
    steps(&mut h, 3);
    let text = body_text(&mut h);
    h.state_mut().app.session.dirty = false;
    let mut at = current(&h);
    for how in ["Next match", "Previous match", "row", "count"] {
        match how {
            "row" => {
                let rows: Vec<_> = h.query_all(By::new().label_contains("the cat and")).collect();
                rows[2].click();
                steps(&mut h, 3);
                at = 2;
            }
            "count" => {
                let count = find_count_text(&h);
                h.get(By::new().label(count.as_str())).click();
                steps(&mut h, 3);
            }
            arrow => {
                click(&mut h, arrow);
                at = (at + if arrow == "Next match" { 1 } else { 3 }) % 4;
            }
        }
        assert_eq!(current(&h), at, "{how}: the click chose match {at}");
        keys(&mut h, Modifiers::NONE, Key::Enter);
        assert_eq!(body_text(&mut h), text, "{how}: Enter did not touch the document");
        at = (at + 1) % 4;
        assert_eq!(current(&h), at, "{how}: Enter stepped to the next match");
        keys(&mut h, Modifiers::SHIFT, Key::Enter);
        assert_eq!(body_text(&mut h), text, "{how}: Shift+Enter did not touch the document");
        at = (at + 3) % 4;
        assert_eq!(current(&h), at, "{how}: Shift+Enter stepped back");
        assert!(!h.state().app.session.dirty, "{how}: the document is not marked changed");
    }
}

/// Card 353 B: on a long document the page scrolls to the clicked or stepped-to match.
#[test]
fn the_page_scrolls_to_the_chosen_match() {
    let mut h = window(1280.0);
    let filler: String = (0..120).map(|i| format!("Line {i} of plain filler text.\n")).collect();
    run(&mut h, "text.insert", json!({"text": format!("needle at the top\n{filler}needle at the bottom")}));
    run(&mut h, "caret.docStart", json!({}));
    keys(&mut h, Modifiers::COMMAND, Key::F);
    steps(&mut h, 3);
    type_text(&mut h, "needle");
    steps(&mut h, 6);
    assert!(h.state_mut().app.session.layout().pages.len() >= 2, "the document is several pages long");
    assert_eq!(current(&h), 0);
    let top = h.state().app.canvas.scroll_offset.y;
    click(&mut h, "Next match");
    steps(&mut h, 6);
    assert_eq!(current(&h), 1);
    assert!(h.state().app.canvas.scroll_offset.y > top + 500.0, "stepping to the match at the bottom scrolled the page down");
    let down = h.state().app.canvas.scroll_offset.y;
    h.query_all(By::new().label_contains("needle at the top")).next().expect("a row for the first match").click();
    steps(&mut h, 6);
    assert_eq!(current(&h), 0);
    assert!(h.state().app.canvas.scroll_offset.y < down - 500.0, "clicking its row scrolled back up");
}

/// Card 567: Normal text is 12 in a new blank document; documents that already exist (and files
/// from Word) keep their own size; a person's saved default styles keep a size they chose and
/// otherwise follow the new 12.
#[test]
fn card_567_normal_text_is_12_in_new_documents_only() {
    let default_size = |d: &wordcraft_doc::Document| d.styles.default_chr.size;
    // New: Docs' look, with and without my default styles.
    let mut fresh = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_defaults(&mut fresh);
    assert_eq!(default_size(&fresh), Some(12.0), "a new blank document");
    let heads = |d: &wordcraft_doc::Document| (1..=6).map(|i| d.styles.get(&format!("Heading{i}")).and_then(|s| s.chr.size)).collect::<Vec<_>>();
    let new_heads = vec![Some(22.0), Some(18.0), Some(16.0), Some(14.0), Some(13.0), Some(12.0)];
    assert_eq!(heads(&fresh), new_heads, "Headings 1 to 6 in a new document");
    assert_eq!((fresh.styles.get("Title").and_then(|s| s.chr.size), fresh.styles.get("Subtitle").and_then(|s| s.chr.size)), (Some(28.0), Some(14.0)));
    // A file saved at 11 reads back at 11.
    let mut old = wordcraft_engine::blank_document(&Default::default());
    std::sync::Arc::make_mut(&mut old.styles).default_chr.size = Some(11.0);
    let bytes = wordcraft_engine::io::save_bytes("old.docx", &old).unwrap();
    let back = wordcraft_engine::io::open_bytes("old.docx", &bytes).unwrap();
    assert_eq!(default_size(&back), Some(11.0), "an existing document keeps 11");
    // Saved default styles from before (Normal has no size of its own): the new document is 12.
    let mut mine = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_look(&mut mine);
    let ours = |d: &wordcraft_doc::Document, normal: Option<f32>| {
        let mut v: Vec<_> = d.styles.styles.iter().filter(|s| starbase_design::settings::DOCS_STYLES.contains(&s.id.as_str())).cloned().collect();
        for s in &mut v {
            if s.id == "Normal" {
                s.chr.size = normal;
            }
        }
        serde_json::to_string(&v).unwrap()
    };
    crate::shell::store::set("stardocs.myStyles", &ours(&mine, None));
    let mut a = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_defaults(&mut a);
    assert_eq!(default_size(&a), Some(12.0), "saved styles without a Normal size follow the default");
    assert_eq!(a.styles.get("Normal").and_then(|s| s.chr.size), None);
    // A size somebody chose on purpose for Normal text stays.
    crate::shell::store::set("stardocs.myStyles", &ours(&mine, Some(14.0)));
    let mut b = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_defaults(&mut b);
    assert_eq!(b.styles.get("Normal").and_then(|s| s.chr.size), Some(14.0), "a chosen size stays");
    // Saved heading sizes (here the old 20) are kept as saved.
    let mut old_h1 = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_look(&mut old_h1);
    std::sync::Arc::make_mut(&mut old_h1.styles).get_mut("Heading1").unwrap().chr.size = Some(20.0);
    crate::shell::store::set("stardocs.myStyles", &ours(&old_h1, None));
    let mut c = wordcraft_engine::blank_document(&Default::default());
    crate::shell::docs_defaults(&mut c);
    assert_eq!(heads(&c)[0], Some(20.0), "saved heading sizes stay");
    crate::shell::store::set("stardocs.myStyles", "[]");
    // Reset styles in a new document leaves Normal text at 12.
    let mut h = window(1400.0);
    menu(&mut h, &["Format", "Paragraph styles", "Options", "Reset styles"]);
    assert_eq!(font_size(&mut h), json!(12.0));
    assert_eq!(heads(&h.state().app.session.doc), new_heads, "Reset styles gives the new heading sizes");
}

/// Card 574: File › Settings opens the shared Settings window over the document.
#[test]
fn s574_file_settings_opens_over_the_document() {
    let mut h = window(1400.0);
    type_text(&mut h, "The unsaved words");
    let caret = h.state().app.session.sel.clone();
    click(&mut h, "File");
    click(&mut h, "Settings");
    assert!(h.query_by_label("Close settings").is_some(), "the window is over the document");
    click(&mut h, "Close settings");
    assert!(h.query_by_label("Close settings").is_none());
    assert_eq!(h.state().app.session.sel, caret, "the caret is where it was");
    type_text(&mut h, "!");
    assert!(body_text(&mut h).contains("The unsaved words!"), "typing goes on at the caret");
}

/// A stand-in for the server's word list, answering through `words::step` as the browser does.
fn serve(server: &mut starbase_spell::own_words::Words) {
    serve_with(server, "The Qzclick word");
}

/// The same with `text` as the document's: a new word is kept as it is written there.
pub(crate) fn serve_with(server: &mut starbase_spell::own_words::Words, text: &str) {
    use starbase_spell::word_sync::{List, Op};
    let mut answer = None;
    while let Some(op) = crate::words::step(answer.take(), || text.into()) {
        let did = match op {
            Op::Read | Op::New { .. } => Default::default(),
            Op::Change { change, .. } => starbase_spell::own_words::apply(server, &change, Some("2026-12-25")),
        };
        answer = Some(Ok(List { who: Some("ann".into()), words: server.clone(), did, ..List::default() }));
    }
}

fn red(word: &str) -> bool {
    !crate::dict::is_correct(word, Some("en-GB"))
}

/// Clicks where the test target `name` was drawn (a text field has no label of its own).
pub(crate) fn click_target(h: &mut Harness<'static, Win>, name: &str) {
    let at = crate::shell::targets(&h.ctx)[name].clone();
    let at = egui::pos2(at[0].as_f64().unwrap() as f32, at[1].as_f64().unwrap() as f32);
    h.hover_at(at);
    h.drag_at(at);
    h.drop_at(at);
    steps(h, 3);
}

fn open_spelling(h: &mut Harness<'static, Win>) {
    click(h, "File");
    click(h, "Settings");
    click(h, "Spelling");
}

/// Card 574: a word added in Settings loses its red line in the open document, a removed one gets
/// it again, Undo puts it back, and what this page sends never brings a removed word back.
/// One test: WordCraft's word list is one per process.
#[test]
fn s574_words_added_and_removed_in_settings_reach_the_open_document_and_the_server() {
    use crate::words::Browser;
    let _alone = crate::words::alone_with_the_list();
    crate::dict::install_embedded();
    crate::words::start_again();
    let mut server: starbase_spell::own_words::Words = [("qzaccount".to_string(), starbase_spell::own_words::Entry::new("Qzaccount"))].into();
    let mut h = window(1400.0);
    type_text(&mut h, "qzaccount qznew");
    let before = body_text(&mut h);
    crate::words::ask_read();
    serve(&mut server);
    assert!(!red("qzaccount") && red("qznew"));
    open_spelling(&mut h);
    serve(&mut server);
    steps(&mut h, 2);

    click_target(&mut h, "spell:dictionary");
    serve(&mut server);
    steps(&mut h, 2);
    click(&mut h, "Qzaccount");
    keys(&mut h, Modifiers::NONE, Key::Delete);
    assert!(red("qzaccount"), "red again at once");
    serve(&mut server);
    assert!(!server.contains_key("qzaccount") && red("qzaccount"));
    // The page looks at the server again and again: the word stays gone on both sides.
    crate::words::ask_read();
    serve(&mut server);
    assert!(!server.contains_key("qzaccount") && red("qzaccount"), "sending back does not revive it");
    click(&mut h, "Undo");
    serve(&mut server);
    assert!(server.contains_key("qzaccount") && !red("qzaccount"));

    // Removed in another app while this document is open.
    server.remove("qzaccount");
    crate::words::ask_read();
    serve(&mut server);
    assert!(red("qzaccount") && !server.contains_key("qzaccount"));

    click(&mut h, "Add a word");
    type_text(&mut h, "qznew");
    keys(&mut h, Modifiers::NONE, Key::Enter);
    assert!(!red("qznew"), "no red line any more");
    assert_eq!(crate::words::dictionary_state()["line"], "", "the line stays, for the next word");
    // Escape closes one thing at a time: the line, "My dictionary", and only then Settings.
    for open in [true, false] {
        keys(&mut h, Modifiers::NONE, Key::Escape);
        assert_eq!(crate::words::dictionary_state()["open"], open);
        assert!(crate::shell::targets(&h.ctx).get("spell:dictionary").is_some(), "Settings is still there");
    }
    serve(&mut server);
    assert!(server.contains_key("qznew"));
    // Right-click, Add to Dictionary: WordCraft's own list. Kept as the document writes it.
    wordcraft_engine::proof::add_word("Qzclick");
    serve(&mut server);
    assert_eq!(server["qzclick"].text, "Qzclick");
    crate::words::change(|b| drop(b.remove("qzclick", &Browser)));
    serve(&mut server);
    assert!(!server.contains_key("qzclick") && red("qzclick"));
    // WordCraft's list has it with both apostrophes; handing it over and back must not lose it.
    crate::words::change(|b| drop(b.add(&[starbase_spell::own_words::Entry::new("O\u{2019}Qzbrien")], &Browser)));
    for _ in 0..3 {
        serve(&mut server);
        crate::words::ask_read();
    }
    assert_eq!(server["o'qzbrien"].text, "O\u{2019}Qzbrien");
    assert!(!red("O'Qzbrien") && !red("O\u{2019}Qzbrien"));
    wordcraft_engine::proof::add_word("Qzother");
    serve(&mut server);
    assert!(server.contains_key("o'qzbrien") && server.contains_key("qzother"), "nor does a change beside it");
    crate::words::change(|b| drop(b.remove("o'qzbrien", &Browser)));
    crate::words::change(|b| drop(b.remove("qzother", &Browser)));
    serve(&mut server);
    assert_eq!(body_text(&mut h), before, "nothing typed in the window reached the document");
    crate::words::change(|b| drop(b.remove("qznew", &Browser)));
    s632_a_word_that_did_not_reach_the_account_is_said_on_the_message_bar(&mut h);
}

/// Card 632: called by the test above (WordCraft's word list is one per process).
fn s632_a_word_that_did_not_reach_the_account_is_said_on_the_message_bar(h: &mut Harness<'static, Win>) {
    use crate::words::Browser;
    use starbase_spell::word_sync::{List, Op};
    const WHY: &str = "Your dictionary can't be read";
    let step = |a| crate::words::step(a, String::new);
    let unread = || Some(Err(starbase_spell::web::WordsError { status: 503, message: WHY.into(), who: Some("ann".into()), damaged: false }));
    let ctx = h.ctx.clone();
    let news = || {
        crate::words::tell(&ctx);
        let said = starbase_design::ui::message_bar::current(&ctx).filter(|m| m.owner == "words").map(|m| m.text);
        starbase_design::ui::message_bar::clear(&ctx, "words");
        said
    };
    // Other tests may add words to the one list meanwhile, so nothing here counts on being alone.
    crate::words::start_again();
    crate::words::ask_read();
    assert_eq!(step(None), Some(Op::Read));
    step(unread());
    news();
    wordcraft_engine::proof::add_word("qzlater");
    assert_eq!(step(None), Some(Op::Read), "looks again, sends nothing over a list nobody could read");
    assert_eq!(step(unread()), None);
    assert!(news().is_some_and(|n| n.starts_with(WHY)));
    // Read again, now it works: the word goes up. A change that fails after that is said too.
    crate::words::ask_read();
    assert_eq!(step(None), Some(Op::Read));
    let mut server = starbase_spell::own_words::Words::new();
    let mut op = step(Some(Ok(List { who: Some("ann".into()), ..List::default() })));
    loop {
        match op {
            Some(Op::Change { who, change }) if change.add.iter().any(|e| e.text == "qzlater") => break assert_eq!(who, "ann"),
            // A word another test put on the list first.
            Some(Op::Change { change, .. }) => {
                let did = starbase_spell::own_words::apply(&mut server, &change, None);
                op = step(Some(Ok(List { who: Some("ann".into()), words: server.clone(), did, ..List::default() })));
            }
            other => panic!("the word goes up: {other:?}"),
        }
    }
    wordcraft_engine::proof::add_word("qzmore");
    step(unread());
    assert!(news().is_some_and(|n| n.starts_with(WHY)));
    assert!(crate::words::info().words.contains(&"qzlater".to_string()) && !red("qzlater"), "the word stays in this document's list");
    // The account's id is not known here, so the word is nowhere else: closing the page asks.
    assert!(crate::words::unsent());
    crate::words::change(|b| drop(b.remove("qzlater", &Browser)));
    crate::words::change(|b| drop(b.remove("qzmore", &Browser)));
}

/// Keys pressed over the window never reach the document, in the frame it opens and closes too.
#[test]
fn s574_keys_stay_out_of_the_document_behind_settings() {
    let mut h = window(1400.0);
    type_text(&mut h, "The kept words");
    let before = body_text(&mut h);
    click(&mut h, "File");
    click(&mut h, "Settings");
    type_text(&mut h, "xx");
    for (m, k) in [(Modifiers::COMMAND, Key::Z), (Modifiers::COMMAND, Key::A), (Modifiers::NONE, Key::Backspace), (Modifiers::NONE, Key::Enter)] {
        keys(&mut h, m, k);
    }
    keys(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    assert_eq!(h.state_mut().state()["compact"], false);
    assert_eq!(body_text(&mut h), before);
    // Escape and a letter in one frame: the window closes, and the letter after it is the text's (card 639).
    let esc = Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.extend([esc, Event::Text("q".into())]);
    steps(&mut h, 3);
    assert!(h.query_by_label("Close settings").is_none());
    type_text(&mut h, "!");
    assert!(body_text(&mut h).contains("The kept wordsq!"));
}

/// Opens on Docs' own section; what only Drive draws opens there in a new tab; Spelling is found
/// by "dictionary".
#[test]
fn s574_sections_search_and_open_in_drive() {
    let mut h = window(1400.0);
    click(&mut h, "File");
    click(&mut h, "Settings");
    assert!(h.query_by_label("Synonyms on double-click switch").is_some());
    click(&mut h, "Folders");
    h.get(By::new().label("Open in Drive")).click();
    h.step();
    let opened = h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::OpenUrl(o) => Some((o.url.clone(), o.new_tab)),
        _ => None,
    });
    assert_eq!(opened, Some(("../?ss_account=folders".to_string(), true)));
    click_target(&mut h, "settings:search");
    type_text(&mut h, "dictionary");
    click_target(&mut h, "settings:hit:spelling");
    assert!(h.query_by_label("Check spelling while typing").is_some());
}
