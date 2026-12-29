use super::*;

const TODAY: Ymd = Ymd::new(2026, 11, 30);

fn v(v: u64, date: Ymd, time: &str, mark: Mark, name: Option<&str>) -> VersionRow {
    VersionRow { v, date, time: time.into(), who: "James".into(), name: name.map(Into::into), summary: Some("Edited 14 cells".into()), mark }
}

/// Current, a named one, a run of 4 plain saves yesterday, a before-restore.
fn sample() -> Vec<VersionRow> {
    let y = Ymd::new(2026, 11, 29);
    vec![
        v(9, TODAY, "16:40", Mark::Current, None),
        v(8, TODAY, "06:40", Mark::Saved, Some("Before tidy-up")),
        v(7, y, "17:10", Mark::Saved, None),
        v(6, y, "15:00", Mark::Saved, None),
        v(5, y, "12:00", Mark::Saved, None),
        v(4, y, "09:00", Mark::Saved, None),
        v(3, Ymd::new(2025, 10, 2), "08:00", Mark::BeforeRestore, None),
    ]
}

fn state() -> HistoryState {
    let mut st = HistoryState::new(TODAY);
    st.open = true;
    st
}

fn frame(ctx: &egui::Context, events: Vec<egui::Event>, f: impl FnOnce(&egui::Context) -> HistoryOut) -> HistoryOut {
    frame_ui(ctx, events, |ui| f(&ui.ctx().clone()))
}

fn frame_ui(ctx: &egui::Context, events: Vec<egui::Event>, f: impl FnOnce(&mut Ui) -> HistoryOut) -> HistoryOut {
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))), events, ..Default::default() };
    let mut out = None;
    let mut f = Some(f);
    ctx.run_ui(input, |ui| {
        if let Some(f) = f.take() {
            out = Some(f(ui));
        }
    })
    .textures_delta
    .clear();
    out.unwrap()
}

fn area() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))
}

fn click(ctx: &egui::Context, at: Pos2, rows: &[VersionRow], st: &mut HistoryState) -> HistoryOut {
    let look = Look::DARK;
    let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(ctx, vec![egui::Event::PointerMoved(at)], |c| version_history(c, &look, area(), rows, st));
    frame(ctx, vec![press(true)], |c| version_history(c, &look, area(), rows, st));
    frame(ctx, vec![press(false)], |c| version_history(c, &look, area(), rows, st))
}

fn target(out: &HistoryOut, name: &str) -> Rect {
    out.targets
        .iter()
        .find(|t| t.0 == name)
        .unwrap_or_else(|| panic!("no target {name}: {:?}", out.targets.iter().map(|t| &t.0).collect::<Vec<_>>()))
        .1
}

#[test]
fn headings_and_dates() {
    assert_eq!(heading(TODAY, TODAY), "Today");
    assert_eq!(heading(Ymd::new(2026, 11, 29), TODAY), "Yesterday");
    assert_eq!(heading(Ymd::new(2026, 11, 3), TODAY), "3 Nov");
    assert_eq!(heading(Ymd::new(2026, 9, 3), TODAY), "September");
    assert_eq!(heading(Ymd::new(2025, 10, 2), TODAY), "October 2025");
    assert_eq!(heading(Ymd::new(2025, 12, 31), Ymd::new(2026, 1, 1)), "Yesterday");
    assert_eq!(bar_date(&sample()[1], TODAY), "30 Nov, 06:40");
    assert_eq!(bar_date(&sample()[6], TODAY), "2 Oct 2025, 08:00");
}

#[test]
fn plain_saves_group_and_expand() {
    let rows = sample();
    let mut st = state();
    let l = lines(&rows, &st);
    assert!(l.contains(&Line::Group { key: 7, count: 4, from: "09:00".into(), to: "17:10".into(), open: false }), "{l:?}");
    assert!(!l.contains(&Line::Row(4)));
    st.expanded.push(7);
    let l = lines(&rows, &st);
    assert!(l.contains(&Line::Row(4)) && l.contains(&Line::Row(6)));
    st.named_only = true;
    let rows_shown: Vec<_> = lines(&rows, &st).into_iter().filter(|l| matches!(l, Line::Row(_))).collect();
    assert_eq!(rows_shown, vec![Line::Row(0), Line::Row(1)]);
}

#[test]
fn one_version_error_and_paging_lines() {
    let one = vec![sample()[0].clone()];
    let mut st = state();
    assert_eq!(lines(&one, &st).last(), Some(&Line::Note(ONE_VERSION_NOTE)));
    st.error = true;
    assert_eq!(lines(&one, &st)[0], Line::Heading("Current version".into()));
    st.error = false;
    st.has_more = true;
    // 500 versions: groups keep the list short, Load more at the end.
    let many: Vec<VersionRow> = (0..500u64)
        .map(|i| v(500 - i, Ymd::new(2026, 11, 29 - (i / 100) as u8), "10:00", if i == 0 { Mark::Current } else { Mark::Saved }, None))
        .collect();
    let l = lines(&many, &st);
    assert!(l.len() < 20, "{}", l.len());
    assert_eq!(l.last(), Some(&Line::LoadMore));
}

#[test]
fn viewer_menu_has_no_restore_or_naming() {
    let mut st = state();
    assert_eq!(menu_items(&st, false), vec!["Name this version", "Compare with current version", "Make a copy", "Restore"]);
    assert_eq!(menu_items(&st, true), vec!["Name this version", "Make a copy"]);
    st.can_restore = false;
    assert_eq!(menu_items(&st, false), vec!["Compare with current version", "Make a copy"]);
    st.can_copy = false;
    assert_eq!(menu_items(&st, false), vec!["Compare with current version"]);
}

#[test]
fn width_is_a_quarter_between_260_and_320_slim_below_960() {
    assert_eq!(panel_width(1280.0), 320.0);
    assert_eq!(panel_width(1600.0), 320.0);
    assert_eq!(panel_width(1100.0), 275.0);
    assert_eq!(panel_width(960.0), 260.0);
    assert_eq!(panel_width(959.0), SLIM_WIDTH);
    assert_eq!(panel_width(640.0), SLIM_WIDTH);
}

#[test]
fn tints_follow_the_look() {
    assert_eq!(selected_tint(&Look::DARK), c(crate::history::DARK.selected));
    assert_eq!(selected_tint(&Look::LIGHT), c(crate::history::LIGHT.selected));
    assert_eq!(changed_tint(&Look::DARK), c(crate::history::DARK.changed));
}

#[test]
fn rows_are_even_and_menu_column_is_stable() {
    let rows = sample();
    let ctx = egui::Context::default();
    for look in [Look::DARK, Look::LIGHT] {
        let mut st = state();
        st.expanded.push(7);
        let out = frame(&ctx, vec![], |c| version_history(c, &look, area(), &rows, &mut st));
        assert!(out.rect.width() <= PANEL_MAX_WIDTH + 0.5, "{}", out.rect.width());
        let row_h: Vec<f32> = out.targets.iter().filter(|t| t.0.starts_with("history:row-")).map(|t| t.1.height()).collect();
        assert_eq!(row_h.len(), 7);
        assert!(row_h.iter().all(|h| *h == ROW_HEIGHT));
        let before = target(&out, "history:menu-8");
        st.selected = Some(8);
        let out = frame(&ctx, vec![], |c| version_history(c, &look, area(), &rows, &mut st));
        assert_eq!(target(&out, "history:menu-8"), before, "⋮ column moved on select");
    }
}

#[test]
fn long_name_clips_in_row() {
    let mut rows = sample();
    rows[1].name = Some("x ".repeat(75));
    let ctx = egui::Context::default();
    let mut st = state();
    let out = frame(&ctx, vec![], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    assert_eq!(target(&out, "history:row-8").height(), ROW_HEIGHT);
}

#[test]
fn clicks_emit_actions() {
    let rows = sample();
    let ctx = egui::Context::default();
    let mut st = state();
    let out = frame(&ctx, vec![], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    let row = target(&out, "history:row-8");
    let out = click(&ctx, row.center(), &rows, &mut st);
    assert!(out.actions.contains(&Action::Select(8)), "{:?}", out.actions);
    assert_eq!(st.selected, Some(8));
    // ⋮ → Restore.
    click(&ctx, target(&out, "history:menu-8").center(), &rows, &mut st);
    assert_eq!(st.menu.map(|m| m.0), Some(8));
    let out2 = frame(&ctx, vec![], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    let restore = target(&out2, "history:menu:restore");
    let out = click(&ctx, restore.center(), &rows, &mut st);
    assert!(out.actions.contains(&Action::Restore(8)), "{:?}", out.actions);
    assert!(st.restoring);
    // Group toggles.
    let g = target(&out, "history:group-7");
    click(&ctx, g.center(), &rows, &mut st);
    assert_eq!(st.expanded, vec![7]);
    // Chip.
    let out = frame(&ctx, vec![], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    click(&ctx, target(&out, "history:named-chip").center(), &rows, &mut st);
    assert!(st.named_only);
}

#[test]
fn keyboard_moves_shows_and_closes() {
    let rows = sample();
    let ctx = egui::Context::default();
    let mut st = state();
    let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    frame(&ctx, vec![key(egui::Key::ArrowDown)], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    frame(&ctx, vec![key(egui::Key::ArrowDown)], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    assert_eq!(st.cursor, Some(8));
    let out = frame(&ctx, vec![key(egui::Key::Enter)], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    assert_eq!(out.actions, vec![Action::Select(8)]);
    let out = frame(&ctx, vec![key(egui::Key::Escape)], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    assert_eq!(out.actions, vec![Action::Close]);
    assert!(!st.open && st.selected.is_none());
}

/// Card 648: the panel stays open under a window (the print screen) and leaves it the keys.
#[test]
fn a_window_above_the_panel_has_the_keys() {
    let rows = sample();
    let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    for naming in [None, Some((8, "Before".to_string()))] {
        let ctx = egui::Context::default();
        let mut st = state();
        (st.selected, st.cursor, st.naming) = (Some(8), Some(7), naming.clone());
        let show = |events, above: bool, st: &mut HistoryState| {
            frame(&ctx, events, |c| {
                let out = version_history(c, &Look::DARK, area(), &rows, st);
                if above {
                    egui::Modal::new(egui::Id::unique("above")).show(c, |ui| ui.label("above"));
                }
                out
            })
        };
        for _ in 0..3 {
            show(vec![], true, &mut st);
        }
        for k in [egui::Key::ArrowDown, egui::Key::ArrowUp, egui::Key::Enter, egui::Key::Escape] {
            assert!(show(vec![key(k)], true, &mut st).actions.is_empty(), "{k:?}");
            assert_eq!((st.open, st.selected, st.cursor, &st.naming), (true, Some(8), Some(7), &naming), "{k:?}");
        }
        for _ in 0..2 {
            show(vec![], false, &mut st);
        }
        show(vec![key(egui::Key::Escape)], false, &mut st);
        assert!(st.naming.is_none() && st.open == naming.is_some(), "control: now they are its own");
    }
}

/// Enter used to put the version under the cursor on the page as well, Escape used to close the panel too.
#[test]
fn enter_and_escape_in_the_version_name_are_only_its_own() {
    let rows = sample();
    let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    for (k, did) in [(egui::Key::Enter, vec![Action::Name(8, "Before".into())]), (egui::Key::Escape, vec![])] {
        let ctx = egui::Context::default();
        let mut st = state();
        (st.selected, st.cursor, st.naming) = (Some(8), Some(7), Some((8, "Before".into())));
        let show = |events, st: &mut HistoryState| frame(&ctx, events, |c| version_history(c, &Look::DARK, area(), &rows, st));
        for _ in 0..3 {
            show(vec![], &mut st);
        }
        assert_eq!(show(vec![key(k)], &mut st).actions, did, "{k:?}");
        assert_eq!((st.open, st.selected, st.cursor, &st.naming), (true, Some(8), Some(7), &None), "{k:?}");
        assert_eq!(show(vec![key(egui::Key::Escape)], &mut st).actions, [Action::Close], "{k:?}: the next Escape is the panel's");
    }
}

/// The box was higher than the room its row has: the next row lay over its lower edge.
#[test]
fn the_version_name_box_fits_in_its_row() {
    let rows = sample();
    let ctx = egui::Context::default();
    let mut st = state();
    st.naming = Some((8, "Before".into()));
    frame(&ctx, vec![], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    let out = frame(&ctx, vec![], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    let (row, field) = (target(&out, "history:row-8"), target(&out, "history:name-field"));
    assert!(row.contains_rect(field) && field.height() >= 24.0, "{field:?} in {row:?}");
}

/// Card 676: the picked version is still on its way, so the page shows another one.
#[test]
fn restore_waits_until_the_picked_version_is_shown() {
    let rows = sample();
    let ctx = egui::Context::default();
    let look = Look::DARK;
    let mut st = state();
    st.selected = Some(8);
    st.opening = true;
    let press = |st: &mut HistoryState| {
        let at = target(&frame_ui(&ctx, vec![], |ui| history_bar(ui, &look, &rows, st)), "history:restore").center();
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame_ui(&ctx, vec![egui::Event::PointerMoved(at)], |ui| history_bar(ui, &look, &rows, st));
        frame_ui(&ctx, vec![button(true)], |ui| history_bar(ui, &look, &rows, st));
        frame_ui(&ctx, vec![button(false)], |ui| history_bar(ui, &look, &rows, st)).actions
    };
    assert!(press(&mut st).is_empty(), "nothing is restored that nobody saw");
    st.opening = false;
    assert!(!press(&mut st).is_empty(), "it is on the page now");
}

#[test]
fn viewer_bar_strip_toast_and_retry() {
    let rows = sample();
    let ctx = egui::Context::default();
    let mut st = state();
    st.selected = Some(8);
    st.can_restore = false;
    let out = frame_ui(&ctx, vec![], |ui| history_bar(ui, &Look::LIGHT, &rows, &mut st));
    target(&out, "history:viewer-note");
    assert!(!out.targets.iter().any(|t| t.0 == "history:restore"));
    st.can_restore = true;
    let out = frame_ui(&ctx, vec![], |ui| {
        let mut o = history_bar(ui, &Look::DARK, &rows, &mut st);
        o.targets.extend(read_only_strip(ui, &Look::DARK, Some(5), &mut st).targets);
        o
    });
    target(&out, "history:restore");
    target(&out, "history:bar-name");
    target(&out, "history:show-changes");
    st.restored(&rows[1]);
    assert!(!st.open && st.toast.as_deref() == Some("06:40"));
    let out = frame(&ctx, vec![], |c| restore_toast(c, &Look::DARK, area(), &mut st));
    target(&out, "history:undo");
    target(&out, "message-bar");
    target(&out, "message-bar:action");
    st.open = true;
    st.error = true;
    let out = frame(&ctx, vec![], |c| version_history(c, &Look::DARK, area(), &rows[..1], &mut st));
    target(&out, "history:retry");
    assert!(st.snapshot().contains("\"error\":true") && st.snapshot().starts_with('{'));
}

/// Card 349: a restore that failed takes its message back; the same version restored a while later says so again.
#[test]
fn s349h_a_message_taken_back_does_not_shorten_the_next() {
    let ctx = egui::Context::default();
    let mut st = state();
    let mut shown = |time: f64, toast: Option<&str>| {
        st.toast = toast.map(str::to_string);
        let mut there = false;
        let input = egui::RawInput { screen_rect: Some(area()), time: Some(time), ..Default::default() };
        ctx.run_ui(input, |ui| there = restore_toast(&ui.ctx().clone(), &Look::DARK, area(), &mut st).targets.iter().any(|t| t.0 == "history:undo"))
            .textures_delta
            .clear();
        there
    };
    assert!(shown(1.0, Some("06:40")));
    assert!(!shown(2.0, None));
    assert!(shown(60.0, Some("06:40")), "the second restore says so");
}

#[test]
fn slim_panel_at_640_keeps_rows_and_names() {
    let rows = sample();
    let ctx = egui::Context::default();
    let mut st = state();
    let small = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 800.0));
    let out = frame(&ctx, vec![], |c| version_history(c, &Look::LIGHT, small, &rows, &mut st));
    assert_eq!(out.rect.width(), SLIM_WIDTH);
    assert_eq!(target(&out, "history:row-8").height(), ROW_HEIGHT);
    assert!(target(&out, "history:menu-8").right() <= out.rect.right());
}

#[test]
fn list_in_a_dialog_without_compare() {
    let rows = sample();
    let mut st = state();
    st.can_compare = false;
    st.can_copy = false;
    assert_eq!(menu_items(&st, false), vec!["Name this version", "Restore"]);
    assert!(st.snapshot().contains("\"can_compare\":false"));
    let ctx = egui::Context::default();
    let out = frame_ui(&ctx, vec![], |ui| version_list(ui, &Look::LIGHT, &rows, &mut st));
    assert!(out.targets.iter().any(|(n, _)| n == "history:row-9"), "{:?}", out.targets);
    assert!(out.targets.iter().any(|(n, _)| n == "history:named-chip"));
    assert!(out.rect.height() > 0.0);
}

#[test]
fn download_item_only_for_older_versions_and_empty_menu_has_no_dots() {
    let mut st = state();
    st.can_restore = false;
    st.can_copy = false;
    st.can_compare = false;
    st.can_download = true;
    assert_eq!(menu_items(&st, false), vec!["Download"]);
    assert!(menu_items(&st, true).is_empty());
    assert!(st.snapshot().contains("\"can_download\":true"));
}

/// WCAG 2 contrast of two egui colours.
fn ratio(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let f = |v: u8| {
            let x = f32::from(v) / 255.0;
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn list_at(width: f32, look: &Look, st: &mut HistoryState, rows: &[VersionRow]) -> HistoryOut {
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 800.0))), ..Default::default() };
    let mut out = None;
    for _ in 0..2 {
        ctx.run_ui(input.clone(), |ui| {
            // Drive's Details dialog is 480 wide (narrower only when the window is).
            ui.set_width((width - 48.0).min(480.0));
            out = Some(version_list(ui, look, rows, st));
        })
        .textures_delta
        .clear();
    }
    out.unwrap()
}

#[test]
fn note_and_menu_text_pass_4_5_in_dark_and_light() {
    for look in [Look::DARK, Look::LIGHT] {
        assert!(ratio(look.text, look.card) >= 4.5, "text on card {}", ratio(look.text, look.card));
    }
}

#[test]
fn drive_actions_share_one_row_and_hide_when_unusable() {
    let rows = sample();
    for width in [1280.0, 640.0] {
        for look in [Look::DARK, Look::LIGHT] {
            // Editor, nothing picked: chip + Upload on one row, no Download, no inline naming.
            let mut st = state();
            (st.can_compare, st.can_copy, st.can_download, st.can_upload) = (false, false, true, true);
            let out = list_at(width, &look, &mut st, &rows);
            let chip = target(&out, "history:named-chip");
            let up = target(&out, "history:upload");
            assert!((chip.center().y - up.center().y).abs() < 1.0, "{width}: {chip:?} {up:?}");
            assert!(!out.targets.iter().any(|t| t.0 == "history:download" || t.0 == "history:name-current" || t.0 == "history:viewer-note"));
            assert!(st.snapshot().contains("\"can_upload\":true"));
            // An older version picked: Download joins the row, above every row.
            st.selected = Some(8);
            let out = list_at(width, &look, &mut st, &rows);
            let d = target(&out, "history:download");
            assert!(d.bottom() <= target(&out, "history:row-9").top() + 0.5, "{width}: {d:?}");
            assert!((d.center().y - chip.center().y).abs() < 40.0, "{width}: Download wrapped far {d:?}");
            // The current version picked: no Download.
            st.selected = Some(9);
            let out = list_at(width, &look, &mut st, &rows);
            assert!(!out.targets.iter().any(|t| t.0 == "history:download"));
            // Viewer: no Upload, the note in full text colour under the row.
            st.can_restore = false;
            st.selected = None;
            let out = list_at(width, &look, &mut st, &rows);
            assert!(!out.targets.iter().any(|t| t.0 == "history:upload"));
            assert!(target(&out, "history:viewer-note").top() >= chip.bottom());
        }
    }
}

#[test]
fn naming_lives_only_in_the_menu() {
    let rows = sample();
    let mut st = state();
    let out = list_at(1280.0, &Look::DARK, &mut st, &rows);
    assert!(!out.targets.iter().any(|t| t.0 == "history:name-current"));
    assert!(menu_items(&st, true).contains(&"Name this version"));
}

#[test]
fn content_rect_leaves_room_for_panel_and_strip() {
    for w in [1280.0, 640.0] {
        let area = Rect::from_min_size(pos2(0.0, 80.0), vec2(w, 600.0));
        let mut st = HistoryState::new(TODAY);
        assert_eq!(content_rect(area, &st, 40.0), area, "closed = whole page");
        st.open = true;
        let r = content_rect(area, &st, 0.0);
        assert_eq!(r.right(), w - panel_width(w));
        assert_eq!(r.top(), area.top());
        let r = content_rect(area, &st, 40.0);
        assert_eq!(r.top(), 120.0);
        assert!(r.width() > 0.0 && r.height() > 0.0);
    }
}

#[test]
fn each_version_shows_its_person_colour_dot() {
    super::super::know_person("James", "#e8710a");
    let rows = sample();
    let ctx = egui::Context::default();
    let mut st = state();
    let out = frame(&ctx, vec![], |c| version_history(c, &Look::DARK, area(), &rows, &mut st));
    assert!(out.targets.iter().any(|t| t.0.starts_with("history:dot-")), "no person dot drawn");
    assert_eq!(rows[0].who_dot(), Some(super::super::account_colour("James")));
    let nobody = VersionRow { who: "Someone".into(), ..rows[0].clone() };
    assert_eq!(nobody.who_dot(), None);
}

/// Focus on opening, letters while typing, let go under a window, and back afterwards.
#[test]
fn the_version_name_leaves_the_keyboard_to_a_window_on_top_and_gets_it_back() {
    let rows = sample();
    let ctx = egui::Context::default();
    let mut st = state();
    st.naming = Some((8, String::new()));
    let (mut above, mut asked) = (String::new(), false);
    let mut seen = Vec::new();
    for i in 0..24 {
        let covered = (8..16).contains(&i);
        let ev = if i % 8 > 4 { vec![egui::Event::Text("x".into())] } else { vec![] };
        frame_ui(&ctx, ev, |ui| {
            let out = version_history(&ui.ctx().clone(), &Look::DARK, area(), &rows, &mut st);
            if covered {
                egui::Modal::new(egui::Id::unique("above")).show(ui.ctx(), |ui| {
                    let r = ui.text_edit_singleline(&mut above);
                    if !std::mem::replace(&mut asked, true) {
                        r.request_focus();
                    }
                });
            }
            out
        });
        if i % 8 == 7 {
            seen.push((st.naming.as_ref().map(|n| n.1.clone()).unwrap_or_default(), above.clone()));
        }
    }
    let s = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(seen, [s("xxx", ""), s("xxx", "xxx"), s("xxxxxx", "xxx")]);
}
