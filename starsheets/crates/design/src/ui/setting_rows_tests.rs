//! Card 397 slice 1c: a section's rows come from the catalogue data; the switch and the pill.
use super::*;
use crate::settings_catalogue::SECTIONS;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

fn section(id: &str) -> &'static Section {
    SECTIONS.iter().find(|s| s.id == id).expect("a catalogue section")
}

/// Draws `id` and returns the ids the control callback saw and the rows reported.
fn draw(id: &'static str, owner: bool, on: Where) -> (Vec<&'static str>, Vec<(&'static str, Rect)>) {
    let seen = std::cell::RefCell::new(Vec::new());
    let rows = std::cell::RefCell::new(Vec::new());
    let mut h = Harness::builder().with_size(vec2(900.0, 700.0)).with_accessibility_check(false).build_ui(|ui| {
        seen.borrow_mut().clear();
        *rows.borrow_mut() = section_rows(ui, &Look::LIGHT, section(id), owner, on, |ui, s| {
            seen.borrow_mut().push(s.id);
            ui.label(format!("control of {}", s.id));
        });
    });
    h.run();
    drop(h);
    (seen.into_inner(), rows.into_inner())
}

#[test]
fn s397c_every_row_is_drawn_from_the_data_with_its_label_and_sentence() {
    let sec = section("sheets.suggest");
    let mut h = Harness::builder().with_size(vec2(900.0, 700.0)).with_accessibility_check(false).build_ui(|ui| {
        section_rows(ui, &Look::LIGHT, sec, false, Where::Web, |ui, s| {
            ui.label(format!("control of {}", s.id));
        });
    });
    h.run();
    assert_eq!(sec.settings.len(), 4, "the section holds the four Suggestions settings");
    for s in sec.settings {
        assert!(h.query_by_label(s.label).is_some(), "label of {} is drawn", s.id);
        assert!(h.query_by_label(s.sentence).is_some(), "sentence of {} is drawn", s.id);
        assert!(h.query_by_label(&format!("control of {}", s.id)).is_some(), "control of {} is asked for", s.id);
    }
}

#[test]
fn s397c_rows_follow_the_catalogue_order_and_the_program_filter() {
    let (seen, rows) = draw("sheets.suggest", false, Where::Web);
    assert_eq!(seen, ["sheets.suggest.smartfill", "sheets.suggest.value", "sheets.suggest.formula", "sheets.suggest.answer"]);
    let ids: Vec<_> = rows.iter().map(|r| r.0).collect();
    assert_eq!(ids, seen);
    assert!(rows.windows(2).all(|w| w[0].1.bottom() <= w[1].1.top() + 0.5), "rows do not overlap: {rows:?}");
    assert!(rows.iter().all(|r| r.1.height() > 20.0), "each row has a height: {rows:?}");
    // The updates settings exist only in the desktop program: none are asked for in the browser.
    let (seen, rows) = draw("sheets.updates", false, Where::Web);
    assert!(seen.is_empty() && rows.is_empty(), "browser shows no desktop-only row: {seen:?}");
    let (seen, _) = draw("sheets.updates", false, Where::Desktop);
    assert_eq!(seen, ["sheets.updates.on", "sheets.updates.now"]);
}

#[test]
fn s397c_the_section_note_comes_from_the_data() {
    let sec = section("sheets.formats");
    let mut h = Harness::builder().with_size(vec2(900.0, 700.0)).with_accessibility_check(false).build_ui(|ui| {
        section_rows(ui, &Look::LIGHT, sec, false, Where::Web, |_, _| {});
    });
    h.run();
    assert!(h.query_by_label(sec.note.expect("Formats has a note")).is_some());
}

#[test]
fn s397c_a_switch_flips_on_a_click_and_says_so() {
    let mut h = Harness::builder().with_size(vec2(300.0, 100.0)).with_accessibility_check(false).build_ui_state(
        |ui, on: &mut bool| {
            switch(ui, &Look::LIGHT, on, "Show it switch");
        },
        false,
    );
    h.run();
    assert_eq!(format!("{:?}", h.get_by_label("Show it switch").accesskit_node().toggled()), "Some(False)");
    h.get_by_label("Show it switch").click();
    h.run();
    assert_eq!(format!("{:?}", h.get_by_label("Show it switch").accesskit_node().toggled()), "Some(True)");
    assert!(*h.state());
}

#[test]
fn s397c_the_pill_shows_its_words() {
    let mut h = Harness::builder().with_size(vec2(300.0, 100.0)).with_accessibility_check(false).build_ui(|ui| {
        pill(ui, &Look::LIGHT, "Applies at once");
    });
    h.run();
    assert!(h.query_by_label("Applies at once").is_some());
}

/// An owner's setting stays hidden from everyone else, in the order of the data. (No section has
/// one yet, so the section here is made for the test.)
#[test]
fn s397c_an_owner_only_setting_is_shown_to_the_owner_alone() {
    use crate::settings_catalogue::{Apply, Body, Kept, Key};
    const fn one(id: &'static str, owner_only: bool) -> Setting {
        Setting {
            id,
            label: id,
            sentence: "",
            control: Control::Tick,
            key: Key::None,
            kept: Kept::Account,
            words: &[],
            owner_only,
            on: Where::Both,
            row: None,
        }
    }
    static SETTINGS: [Setting; 2] = [one("t.everyone", false), one("t.owner", true)];
    let sec = Section { id: "t", app: None, title: "T", apply: Apply::Instant, note: None, owner_only: false, body: Body::Rows, settings: &SETTINGS };
    let ids = |owner| shown_settings(&sec, owner, Where::Web).map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(ids(true), ["t.everyone", "t.owner"], "positive control: the owner sees it");
    assert_eq!(ids(false), ["t.everyone"], "nobody else does");
}

/// Settings next to each other that name the same shared row are drawn side by side in equal columns,
/// under ONE label and sentence, in the order of the data; the ones around them keep their own rows.
/// The data is made for the test: any app's section can do it.
#[test]
fn s397c_settings_that_share_a_row_sit_side_by_side_in_equal_columns() {
    use crate::settings_catalogue::{Apply, Body, Kept, Key, SharedRow};
    static PAIR: SharedRow = SharedRow { label: "Both of them", sentence: "One sentence for the two." };
    const fn one(id: &'static str, sentence: &'static str, row: Option<&'static SharedRow>) -> Setting {
        let (key, kept) = (Key::None, Kept::Account);
        Setting { id, label: id, sentence, control: Control::Choice, key, kept, words: &[], owner_only: false, on: Where::Both, row }
    }
    static SETTINGS: [Setting; 4] =
        [one("t.a", "Own a.", None), one("t.b", "Own b.", Some(&PAIR)), one("t.c", "Own c.", Some(&PAIR)), one("t.d", "Own d.", None)];
    static SEC: Section =
        Section { id: "t", app: None, title: "T", apply: Apply::Instant, note: None, owner_only: false, body: Body::Rows, settings: &SETTINGS };
    let rows = std::cell::RefCell::new(Vec::new());
    let mut h = Harness::builder().with_size(vec2(700.0, 600.0)).with_accessibility_check(false).build_ui(|ui| {
        *rows.borrow_mut() = section_rows(ui, &Look::LIGHT, &SEC, false, Where::Web, |ui, s| {
            ui.add_sized(vec2(ui.available_width(), 36.0), egui::Button::new(format!("control of {}", s.id)));
        });
    });
    h.run();
    for l in ["Both of them", "One sentence for the two.", "t.b", "t.c", "Own a.", "Own d."] {
        assert_eq!(h.query_all_by_label(l).count(), 1, "{l} is drawn once");
    }
    assert!(h.query_by_label("Own b.").is_none() && h.query_by_label("Own c.").is_none(), "the shared sentence stands for theirs");
    let (b, c) = (h.get_by_label("control of t.b").rect(), h.get_by_label("control of t.c").rect());
    assert!((b.top() - c.top()).abs() < 0.5 && (b.width() - c.width()).abs() < 0.5, "side by side, equally wide: {b:?} {c:?}");
    assert!((c.left() - b.right() - space::S).abs() < 0.6, "8 px between the columns: {b:?} {c:?}");
    assert!(h.get_by_label("t.b").rect().bottom() <= b.top(), "its own label is above its control");
    drop(h);
    let rows = rows.into_inner();
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), ["t.a", "t.b", "t.c", "t.d"]);
    assert!(rows[0].1.bottom() < rows[1].1.top() && rows[1].1.bottom().max(rows[2].1.bottom()) < rows[3].1.top(), "no overlap: {rows:?}");
}

/// A setting picked in the search results is scrolled into view once.
#[test]
fn s397c_a_setting_picked_in_search_is_scrolled_into_view() {
    let ctx = std::cell::RefCell::new(None);
    let mut h = Harness::builder().with_size(vec2(700.0, 200.0)).with_accessibility_check(false).build_ui(|ui| {
        *ctx.borrow_mut() = Some(ui.ctx().clone());
        egui::ScrollArea::vertical().show(ui, |ui| {
            section_rows(ui, &Look::LIGHT, section("sheets.formats"), false, Where::Web, |ui, s| {
                ui.add_sized(vec2(ui.available_width(), 36.0), egui::Button::new(format!("control of {}", s.id)));
            });
        });
    });
    h.run();
    let bottom = |h: &Harness| h.get_by_label("control of sheets.formats.separators").rect().bottom();
    assert!(bottom(&h) > 200.0, "positive control: out of view at first");
    let c = ctx.borrow().clone().unwrap();
    with_state(&c, |s| s.scroll_to = Some("sheets.formats.separators"));
    h.run();
    assert!(bottom(&h) <= 200.0, "in view: {}", bottom(&h));
    assert_eq!(with_state(&c, |s| s.scroll_to), None, "asked once, so the person can scroll away");
}
