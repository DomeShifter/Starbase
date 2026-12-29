//! Card 355 S3f: Sheets opened from a public link. One test per "Done when" line: the mode switch,
//! no writes, the header as in S3c, View only (no Download, no Copy), the one-minute recheck.
use super::*;
use egui::vec2;
use egui_kittest::kittest::Queryable;
use gridcraft_engine::core::CellRef;
use serde_json::json;

const TOKEN: &str = "0123456789abcdef0123456789abcdef";
const NAME: &str = "Household budget.xlsx";

fn meta(download: bool) -> String {
    json!({"name": NAME, "app": "sheets", "download": download}).to_string()
}

/// A workbook as the server holds it: two sheets, values and a formula.
fn xlsx() -> Vec<u8> {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    s.execute("range.setValues", json!({"range": "A1", "values": [["Month", "Income", "Rent", "Left"], ["Jan", 2400, 950, "=B2-C2"]]})).unwrap();
    s.execute("sheet.rename", json!({"sheet": 0, "name": "2026"})).unwrap();
    s.execute("home.insertSheet", json!({})).unwrap();
    s.execute("sheet.rename", json!({"sheet": 1, "name": "2025"})).unwrap();
    s.execute("sheet.activate", json!({"sheet": 0})).unwrap();
    gridcraft_engine::io::save_bytes(&s.active().unwrap().wb, NAME).unwrap()
}

/// A viewer that has had `meta` and `content` answered, as the browser does.
fn opened(download: bool) -> Viewer {
    let mut v = Viewer::new(TOKEN.to_string());
    assert_eq!(v.due(0.0), vec![Route::Meta]);
    v.meta_reply(200, &meta(download), 0.1);
    assert_eq!(v.due(0.2), vec![Route::Content]);
    v.content_reply(200, &xlsx());
    v
}

fn harness(v: Viewer) -> egui_kittest::Harness<'static, Viewer> {
    let h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 800.0)).allow_missing_glyphs().with_accessibility_check(false).build_ui_state(
        |ui, v: &mut Viewer| {
            if let Some(app) = v.app_mut() {
                app.logic(ui.ctx());
            }
            v.ui(ui);
        },
        v,
    );
    egui_extras::install_image_loaders(&h.ctx);
    starbase_design::fonts::install_shared_faces(&h.ctx);
    h
}

fn value(v: &Viewer, cell: &str) -> Option<f64> {
    v.app()?.session.active()?.wb.active()?.value(CellRef::parse(cell).unwrap()).as_f64()
}

#[test]
fn only_view_public_with_a_fragment_token_starts_public_mode() {
    assert_eq!(token("?view=public", &format!("#pl={TOKEN}")).as_deref(), Some(TOKEN));
    for (q, h) in [
        ("", "#pl=abc"),
        ("?view=public", ""),
        ("?view=public", "#pl="),
        ("?view=public&file=1", "#pl=abc"),
        ("?file=1", "#pl=abc"),
        ("?view=publicx", "#pl=abc"),
        ("?view=public", "#pl=ab/../c"),
        ("?view=public", "#x=abc"),
    ] {
        assert_eq!(token(q, h), None, "{q} {h}");
    }
}

#[test]
fn the_viewer_has_three_addresses_and_all_sit_under_the_link() {
    assert_eq!(url("T1", Route::Meta), "/api/public/T1/meta");
    assert_eq!(url("T1", Route::Content), "/api/public/T1/content");
    assert_eq!(url("T1", Route::Download), "/api/public/T1/download");
}

#[test]
fn the_viewer_asks_meta_then_content_then_meta_again_every_minute() {
    let mut v = opened(false);
    assert_eq!(v.state(), State::Shown);
    assert!(v.due(30.0).is_empty(), "nothing before a minute is up");
    assert_eq!(v.due(61.0), vec![Route::Meta], "a minute after the first answer");
    v.meta_reply(200, &meta(false), 61.0);
    assert!(v.due(100.0).is_empty(), "the clock restarts at each answer");
    assert_eq!(v.due(125.0), vec![Route::Meta]);
    assert_eq!(v.sent.iter().filter(|u| u.ends_with("/content")).count(), 1, "the file is fetched once");
}

#[test]
fn a_tab_coming_back_asks_meta_at_once() {
    let mut v = opened(false);
    assert!(v.due(5.0).is_empty());
    v.tab_visible_again();
    assert_eq!(v.due(6.0), vec![Route::Meta]);
    assert!(v.due(7.0).is_empty(), "once");
}

#[test]
fn a_link_turned_off_clears_the_document_and_stops_asking() {
    let mut v = opened(false);
    assert!(v.app().is_some());
    v.meta_reply(404, r#"{"error":"gone"}"#, 70.0);
    assert!(v.app().is_none(), "the document is gone from memory");
    assert!(matches!(v.state(), State::Gone(_)));
    assert!(v.due(500.0).is_empty(), "a gone link is not polled");
    let mut h = harness(v);
    h.run_steps(3);
    assert!(h.query_by_label("This link was turned off").is_some());
    assert!(h.query_by_label(NAME).is_none(), "no bar over a message");
}

#[test]
fn a_link_to_another_kind_of_file_is_not_drawn() {
    let mut v = Viewer::new(TOKEN.to_string());
    v.due(0.0);
    v.meta_reply(200, r#"{"name":"a.docx","app":"docs","download":true}"#, 0.0);
    assert!(v.due(0.1).iter().all(|r| *r != Route::Content), "its bytes are never asked for");
    assert!(matches!(v.state(), State::Gone(_)));
}

#[test]
fn the_file_shows_under_the_public_bar_with_none_of_sheets_own_chrome() {
    for download in [false, true] {
        let mut h = harness(opened(download));
        h.run_steps(4);
        assert!(h.query_by_label(NAME).is_some(), "the file name");
        assert!(h.query_by_label("Shared with a public link").is_some(), "the note");
        assert_eq!(h.query_by_label("View only").is_some(), !download, "badge only when View only is on");
        assert_eq!(h.query_by_label("Download").is_some(), download, "Download only when the link allows it");
        for gone in [
            "File",
            "Edit",
            "View",
            "Insert",
            "Format",
            "Data",
            "Tools",
            "Share",
            "Sign in",
            "Add sheet (Shift+F11)",
            "Sheet menu",
            "All sheets (Alt+Shift+K)",
        ] {
            assert!(h.query_by_label(gone).is_none(), "{gone} must not show");
        }
        assert!(h.query_by_label("2026").is_some() && h.query_by_label("2025").is_some(), "both sheet tabs");
    }
}

#[test]
fn the_sheet_tabs_switch_sheets() {
    let mut h = harness(opened(true));
    h.run_steps(4);
    h.get_by_label("2025").click();
    h.run_steps(4);
    assert_eq!(h.state().app().unwrap().session.active().unwrap().wb.active_sheet.get(), 1);
}

#[test]
fn values_and_formulas_both_come_through() {
    let v = opened(false);
    assert_eq!(value(&v, "B2"), Some(2400.0));
    assert_eq!(value(&v, "D2"), Some(1450.0), "the formula's value");
    let wb = &v.app().unwrap().session.active().unwrap().wb;
    let f = wb.active().unwrap().cell(CellRef::parse("D2").unwrap()).and_then(|c| c.formula.as_ref()).map(|f| f.text.clone());
    assert!(f.is_some_and(|t| t.contains("B2")), "the formula text is kept (James, Q4)");
}

#[test]
fn an_edit_attempt_changes_nothing_and_asks_the_server_for_nothing() {
    let mut h = harness(opened(false));
    h.run_steps(4);
    let asked = h.state().sent.clone();
    assert!(h.state_mut().app_mut().unwrap().session.read_only, "the document is read-only");
    let tried = h.state_mut().app_mut().unwrap().session.execute("range.setValues", json!({"range": "B2", "values": [[1]]}));
    assert!(tried.is_err(), "the engine refuses a change");
    h.state_mut().app_mut().unwrap().begin_edit(Some(String::new()), false);
    h.run_steps(2);
    for ch in "99".chars() {
        h.input_mut().events.push(egui::Event::Text(ch.to_string()));
        h.run_steps(1);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(value(h.state(), "B2"), Some(2400.0), "the cell is unchanged");
    assert_eq!(h.state_mut().due(5.0), Vec::<Route>::new());
    assert_eq!(h.state().sent, asked, "no request was made by the attempt");
    assert!(h.state().sent.iter().all(|u| u.ends_with("/meta") || u.ends_with("/content")), "only meta and content: {:?}", h.state().sent);
}

#[test]
fn download_is_asked_only_when_the_link_allows_it() {
    let mut off = opened(false);
    off.ask_download();
    assert!(!off.due(1.0).contains(&Route::Download), "View only: never");
    let mut on = opened(true);
    on.ask_download();
    assert!(on.due(1.0).contains(&Route::Download), "allowed: the button's request goes out");
    assert!(on.due(2.0).is_empty(), "once per click");
}

#[test]
fn clicking_the_download_button_asks_for_the_download() {
    let mut h = harness(opened(true));
    h.run_steps(4);
    h.get_by_label("Download").click();
    h.run_steps(3);
    assert!(h.state_mut().due(1.0).contains(&Route::Download));
}

#[test]
fn view_only_refuses_copy_and_cut_and_allowed_keeps_them() {
    let events = || egui::RawInput { events: vec![egui::Event::Copy, egui::Event::Cut, egui::Event::PointerGone], ..Default::default() };
    let view_only = opened(false);
    let mut raw = events();
    view_only.filter_input(&mut raw);
    assert_eq!(raw.events, vec![egui::Event::PointerGone], "copy and cut are taken out");
    let allowed = opened(true);
    let mut raw = events();
    allowed.filter_input(&mut raw);
    assert_eq!(raw.events.len(), 3, "a link that allows download keeps copy");
}

#[test]
fn view_only_drops_copied_text_from_the_output() {
    let ctx = egui::Context::default();
    for (download, kept) in [(false, 0), (true, 1)] {
        let v = opened(download);
        ctx.output_mut(|o| o.commands.push(egui::OutputCommand::CopyText("secret".into())));
        v.filter_output(&ctx);
        let n = ctx.output(|o| o.commands.iter().filter(|c| matches!(c, egui::OutputCommand::CopyText(_))).count());
        assert_eq!(n, kept, "download={download}");
        ctx.output_mut(|o| o.commands.clear());
    }
}

#[test]
fn a_file_too_big_to_show_says_so_and_a_broken_reply_is_a_message() {
    let mut v = Viewer::new(TOKEN.to_string());
    v.due(0.0);
    v.meta_reply(200, &meta(true), 0.0);
    v.due(0.1);
    v.content_reply(413, b"");
    assert_eq!(v.state(), State::TooBig);
    let mut h = harness(v);
    h.run_steps(3);
    assert!(h.query_by_label("This file is too big to show here").is_some());
    assert!(h.query_by_label("Download").is_some(), "Download stays when the link allows it");
}

#[test]
fn meta_is_not_asked_again_while_its_answer_is_on_the_way() {
    let mut v = Viewer::new(TOKEN.to_string());
    assert_eq!(v.due(0.0), vec![Route::Meta]);
    for t in 1..50 {
        assert!(v.due(f64::from(t)).is_empty(), "frame {t}");
    }
    assert_eq!(v.sent.len(), 1);
}

/// Typing a letter or Enter or F2, and double-clicking a cell, must never open the cell editor
/// here (GridCraft's `begin_edit` does not look at read-only), and nothing is asked of the server.
/// The grid is clicked first so it has the keyboard, as in a browser.
#[test]
fn typing_and_double_clicking_a_cell_open_no_editor_and_ask_for_nothing() {
    let mut h = harness(opened(false));
    h.run_steps(4);
    let asked = h.state().sent.clone();
    let editor = |h: &egui_kittest::Harness<'_, Viewer>| h.state().app().unwrap().editor.as_ref().map(|e| e.text.clone());
    let at = egui::pos2(300.0, 300.0);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(1);
    h.input_mut().events.extend([button(true), button(false)]);
    h.run_steps(3);
    assert_eq!(editor(&h), None, "a single click opens no editor");
    // A letter into the selected cell.
    h.input_mut().events.push(egui::Event::Text("x".into()));
    h.run_steps(3);
    assert_eq!(editor(&h), None, "a typed letter opens no editor");
    // Enter and F2 start an edit in Sheets.
    for key in [egui::Key::Enter, egui::Key::F2] {
        h.key_press(key);
        h.run_steps(3);
        assert_eq!(editor(&h), None, "{key:?} opens no editor");
    }
    // A double-click on the grid.
    h.input_mut().events.extend([button(true), button(false), button(true), button(false)]);
    h.run_steps(3);
    assert_eq!(editor(&h), None, "a double-click opens no editor");
    assert_eq!(value(h.state(), "B2"), Some(2400.0), "nothing changed");
    assert_eq!(h.state().sent, asked, "no request was queued");
    assert_eq!(h.state_mut().due(9.0), Vec::<Route>::new());
}

/// The viewer's per-frame logic is the list in `public.rs` below: the signed-in editor's others
/// (spelling word lists, preference sync, pictures, files, live, account) never run here, because
/// some of them write to the server or wipe local storage.
#[test]
fn the_public_viewer_never_calls_the_signed_in_logic() {
    let source = include_str!("public.rs");
    for (a, b) in [
        ("spelling", "::logic("),
        ("images", "::logic("),
        ("prefs", "::"),
        ("files", "::"),
        ("account", "::"),
        ("live", "::"),
        ("share", "::"),
        ("settings_sync", "::"),
        ("unload_guard", "::"),
    ] {
        let needle = [a, b].concat();
        let hits: Vec<&str> = source.lines().filter(|l| !l.trim_start().starts_with("//") && l.contains(&needle)).collect();
        assert!(hits.is_empty(), "public.rs must not use {needle}: {hits:?}");
    }
}

/// What the grid does for a typed letter, Enter, F2 or a double-click is `begin_edit`, which does not
/// look at read-only: the viewer must close the editor before the frame ends.
#[test]
fn a_cell_editor_the_grid_opens_is_closed_before_the_frame_ends() {
    let mut h = harness(opened(false));
    h.run_steps(4);
    h.state_mut().app_mut().unwrap().session.execute("selection.set", json!({"cell": "B2"})).unwrap();
    h.run_steps(2);
    h.state_mut().app_mut().unwrap().begin_edit(Some("x".to_string()), false);
    h.run_steps(2);
    assert!(h.state().app().unwrap().editor.is_none(), "the public viewer closes it");
}

#[test]
fn edit_keys_are_taken_out_of_the_input_and_arrows_stay() {
    let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    let mut raw = egui::RawInput {
        events: vec![
            egui::Event::Text("x".into()),
            egui::Event::Paste("p".into()),
            key(egui::Key::Enter),
            key(egui::Key::F2),
            key(egui::Key::ArrowDown),
        ],
        ..Default::default()
    };
    refuse_edit_keys(&mut raw);
    assert_eq!(raw.events, vec![key(egui::Key::ArrowDown)], "moving around is still allowed");
}

#[test]
fn a_busy_server_is_asked_again_until_the_file_shows() {
    let mut v = Viewer::new(TOKEN.to_string());
    assert_eq!(v.due(0.0), vec![Route::Meta]);
    v.meta_reply(503, "", 0.0);
    assert!(v.due(0.1).is_empty() && v.wake_in(0.1) <= 1.0, "a short wait, and the page wakes for it");
    assert_eq!(v.due(1.2), vec![Route::Meta]);
    v.meta_reply(200, &meta(false), 1.3);
    assert_eq!(v.due(1.4), vec![Route::Content]);
    v.content_reply(0, b"");
    assert!(v.due(1.5).is_empty());
    let mut h = harness(v);
    h.run_steps(3);
    assert!(h.query_by_label("This can't be shown right now. Trying again.").is_some());
    let v = h.state_mut();
    assert_eq!(v.due(3.6), vec![Route::Meta, Route::Content]);
    assert!(v.due(3.7).is_empty(), "once each");
    v.content_reply(200, &xlsx());
    v.meta_reply(200, &meta(false), 3.8);
    assert_eq!(v.state(), State::Shown);
    assert!(v.due(30.0).is_empty());
}
