use super::*;
use crate::ui::share_public::PublicLink;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn p(u: &str, role: Option<Role>) -> SharePerson {
    let mut name = u.to_string();
    name[..1].make_ascii_uppercase();
    SharePerson { username: u.into(), name, colour: String::new(), role, you: u == "james" }
}

/// The mockup's 5: James owner, Aurélie can change, Claude can view, Sam and Alex without access.
fn five(you: Role) -> ShareDialog {
    let mut d = ShareDialog::new(Kind::Doc, "Household budget 2027");
    let with = vec![p("james", Some(Role::Owner)), p("aurelie", Some(Role::Editor)), p("claude", Some(Role::Viewer))];
    let all = ["james", "aurelie", "claude", "sam", "alex"].iter().map(|u| p(u, None)).collect();
    d.load(with, all, None, you);
    d
}

/// 140 accounts, 5 with access.
fn many() -> ShareDialog {
    let mut d = ShareDialog::new(Kind::Doc, "Budget");
    let with = vec![
        p("james", Some(Role::Owner)),
        p("dana", Some(Role::Viewer)),
        p("morgan", Some(Role::Viewer)),
        p("joan", Some(Role::Viewer)),
        p("zed", Some(Role::Editor)),
    ];
    let mut all: Vec<SharePerson> = (0..135).map(|i| p(&format!("user{i:03}"), None)).collect();
    all.extend(["anna", "andrew", "hannah"].iter().map(|u| p(u, None)));
    d.load(with, all, None, Role::Owner);
    d
}

fn save(e: Option<ShareEvent>) -> (Vec<(String, &'static str)>, Option<&'static str>) {
    match e {
        Some(ShareEvent::Save { people, link }) => (people, link),
        other => panic!("expected Save, got {other:?}"),
    }
}

#[test]
fn kinds_give_the_right_roles_and_words() {
    assert_eq!(Kind::Doc.roles(), &[Role::Viewer, Role::Commenter, Role::Editor]);
    assert_eq!(Kind::Sheet.roles(), &[Role::Viewer, Role::Editor], "a sheet has no Can comment");
    assert_eq!(ShareDialog::new(Kind::Doc, " ").name, "Untitled document");
    assert!(Kind::Folder.hint().is_some() && Kind::Doc.hint().is_none());
    assert_eq!([role_label(Role::Viewer), role_label(Role::Editor)], ["Can view", "Can change"]);
}

#[test]
fn owner_first_then_people_with_access_then_others_and_ticking_never_moves_a_row() {
    let mut d = five(Role::Owner);
    let names = |d: &ShareDialog| d.order().into_iter().map(|i| d.people[i].username.clone()).collect::<Vec<_>>();
    assert_eq!(names(&d), ["james", "aurelie", "claude", "alex", "sam"]);
    d.toggle("sam");
    d.toggle("claude");
    assert_eq!(names(&d), ["james", "aurelie", "claude", "alex", "sam"]);
    assert_eq!(d.count_line(), "3 of 5 have access");
}

#[test]
fn new_people_start_as_can_change_and_done_sends_only_changes() {
    let mut d = five(Role::Owner);
    assert!(d.changes().is_none(), "nothing changed: Done just closes");
    d.toggle("sam");
    assert_eq!(d.shown_role("sam"), Some(Role::Editor), "E10: new people start as Can change");
    d.set("claude", Some(Role::Commenter));
    d.set("aurelie", None);
    assert_eq!(d.summary(), "Adding 1 \u{b7} Changing 1 \u{b7} Removing 1");
    let (people, link) = save(d.changes());
    assert_eq!(people, [("aurelie".into(), "remove"), ("claude".into(), "comment"), ("sam".into(), "edit")]);
    assert_eq!(link, None, "General access untouched: not sent");
    assert!(!people.iter().any(|(u, _)| u == "james"), "the owner is never sent");
}

#[test]
fn undoing_a_pick_in_the_window_drops_it_from_the_save() {
    let mut d = five(Role::Owner);
    d.set("claude", Some(Role::Editor));
    d.set("claude", Some(Role::Viewer));
    d.toggle("aurelie");
    d.toggle("aurelie");
    d.toggle("sam");
    d.toggle("sam");
    assert!(!d.has_changes());
    assert_eq!(d.summary(), "");
}

#[test]
fn saved_gives_message_and_the_reverse_for_undo() {
    let mut d = five(Role::Owner);
    d.toggle("sam");
    d.toggle("alex");
    d.set("claude", Some(Role::Editor));
    d.toggle("aurelie");
    d.link = Some(Role::Viewer);
    let (words, undo) = d.saved();
    assert_eq!(words, "Shared with 2 people \u{b7} 1 changed \u{b7} 1 removed \u{b7} General access changed");
    let (people, link) = save(Some(undo));
    assert_eq!(people, [("alex".into(), "remove"), ("aurelie".into(), "edit"), ("claude".into(), "view"), ("sam".into(), "remove")]);
    assert_eq!(link, Some("none"));
}

#[test]
fn ticks_survive_searches_and_the_selected_chip_lists_only_ticked_people() {
    let mut d = many();
    d.search = "an".into();
    let found: Vec<String> = d.order().into_iter().map(|i| d.people[i].username.clone()).collect();
    assert!(found.contains(&"anna".to_string()) && found.contains(&"hannah".to_string()));
    for u in ["anna", "andrew", "hannah"] {
        d.toggle(u);
    }
    d.search = "user00".into();
    d.toggle("user001");
    d.search.clear();
    for u in ["anna", "andrew", "hannah", "user001"] {
        assert!(d.ticked(u), "{u} still ticked after another search");
    }
    assert_eq!(d.selected(), 8, "4 with access (owner left out) + 4 new");
    d.selected_only = true;
    assert_eq!(d.order().len(), 9, "owner + the 8 ticked");
    assert!(d.count_line().starts_with("5 of 143 have access"));
}

#[test]
fn a_co_editor_cannot_touch_the_owner_or_give_more_than_their_own_role() {
    let mut d = five(Role::Editor);
    assert!(!d.may_edit("james"), "owner row has no menu");
    d.set("james", None);
    d.toggle("james");
    assert!(d.changes().is_none(), "nothing sent for the owner");
    assert_eq!(d.choices("claude"), [Some(Role::Viewer), Some(Role::Commenter), Some(Role::Editor), None]);
    assert!(!d.link_choices().is_empty(), "co-editors may open it to everyone here (up to their role)");
    let mut c = five(Role::Commenter);
    assert!(!c.may_edit("sam"), "a commenter changes nobody");
    c.toggle("sam");
    assert!(c.changes().is_none());
}

/// Draws the dialog and keeps the last event.
fn harness(d: ShareDialog, size: egui::Vec2, look: &'static Look) -> Harness<'static, (ShareDialog, ShareOut)> {
    let mut h = Harness::builder().with_size(size).build_ui_state(
        move |ui, st: &mut (ShareDialog, ShareOut)| {
            let ctx = ui.ctx().clone();
            let keep = st.1.event.clone();
            st.1 = st.0.show(&ctx, look, "t");
            if st.1.event.is_none() {
                st.1.event = keep;
            }
        },
        (d, ShareOut::default()),
    );
    h.run();
    h
}

fn click(h: &mut Harness<'static, (ShareDialog, ShareOut)>, at: egui::Pos2) {
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run();
}

#[test]
fn fits_every_window_light_and_dark_with_5_and_140_people() {
    for look in [&Look::LIGHT, &Look::DARK] {
        for (w, hgt) in [(1280.0, 800.0), (640.0, 720.0), (640.0, 480.0)] {
            for d in [five(Role::Owner), many()] {
                let n = d.people.len();
                let h = harness(d, vec2(w, hgt), look);
                let out = &h.state().1;
                let win = Rect::from_min_size(egui::Pos2::ZERO, vec2(w, hgt));
                let dlg = out.dialog.unwrap();
                assert!(win.contains_rect(dlg), "{n} people: dialog {dlg:?} in {w}x{hgt}");
                assert_eq!(out.search.is_some(), n > SEARCH_FROM, "search only above {SEARCH_FROM}");
                assert_eq!(out.selected_chip.is_some(), n > SEARCH_FROM);
                assert!(out.rows.len() >= 3, "at least 3 rows seen at {w}x{hgt}");
                assert_eq!(out.buttons.len(), 2);
                let left = if hgt < FOLD_BELOW { out.note.expect("short window: footer note") } else { out.copy.expect("Copy link") };
                assert_eq!(out.copy.is_some(), hgt >= FOLD_BELOW, "Copy link only when General access shows");
                assert!(
                    left.right() < out.buttons[0].left() && out.buttons[0].left() < out.buttons[1].left(),
                    "Copy link (or the note) | Cancel | Done at {w}x{hgt}"
                );
                assert_eq!(out.link_settings.is_some(), hgt < FOLD_BELOW, "folds below {FOLD_BELOW}");
                assert_eq!(out.rows[0].0, "james", "owner on top");
            }
        }
    }
}

#[test]
fn click_tick_then_done_saves_only_that_person() {
    let mut h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    let sam = h.state().1.rows.iter().find(|r| r.0 == "sam").unwrap().1.center();
    click(&mut h, sam);
    assert!(h.state().0.ticked("sam"));
    // The window must settle: it once grew by half its free height every frame after a change.
    let (dlg, buttons) = (h.state().1.dialog, h.state().1.buttons.clone());
    h.run();
    assert_eq!((h.state().1.dialog, &h.state().1.buttons), (dlg, &buttons), "dialog grows after a tick");
    assert!(dlg.unwrap().bottom() <= 800.0, "Done stays on the screen");
    let done = h.state().1.buttons[1].center();
    click(&mut h, done);
    assert_eq!(h.state().1.event, Some(ShareEvent::Save { people: vec![("sam".into(), "edit")], link: None }));
}

#[test]
fn cancel_with_changes_asks_discard_and_keep_editing_keeps_the_picks() {
    let mut h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    let cancel = h.state().1.buttons[0].center();
    // No changes: Cancel just closes.
    click(&mut h, cancel);
    assert_eq!(h.state().1.event, Some(ShareEvent::Close));
    let mut h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    h.state_mut().0.toggle("alex");
    h.run();
    // "Adding 1" now sits above the buttons: read Cancel again.
    let cancel = h.state().1.buttons[0].center();
    click(&mut h, cancel);
    assert!(h.state().0.discard, "Discard changes? shown");
    assert_eq!(h.state().1.event, None);
    let keep = h.state().1.discard[0].center();
    click(&mut h, keep);
    assert!(!h.state().0.discard && h.state().0.ticked("alex"), "Keep editing keeps the pick");
    click(&mut h, cancel);
    let discard = h.state().1.discard[1].center();
    click(&mut h, discard);
    assert_eq!(h.state().1.event, Some(ShareEvent::Close));
}

#[test]
fn owner_row_has_a_lock_and_your_name_says_you() {
    let h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    assert!(h.query_by_label("Owner (always has access)").is_some(), "lock on the owner row");
    assert!(h.query_by_label("Share with James").is_none(), "no tick box for the owner");
    assert!(h.query_by_label("James (you)").is_some(), "(you) after your own name");
    assert!(h.query_by_label("Aurelie (you)").is_none());
}

#[test]
fn short_window_footer_says_where_they_find_it() {
    let h = harness(many(), vec2(640.0, 480.0), &Look::LIGHT);
    assert!(h.query_by_label(SHARED_NOTE).is_some(), "footer note at 640x480");
    assert!(h.query_by_label("Copy link").is_none());
    let h = harness(five(Role::Owner), vec2(640.0, 800.0), &Look::LIGHT);
    assert!(h.query_by_label(SHARED_NOTE).is_none(), "tall window: Copy link instead");
    assert!(h.state().1.copy.is_some());
}

// Card 159 step B: Sheets + Drive use this one window, so the public link and location are proved here.
fn with_extras(you: Role, kind: Kind, public: bool, keep: Option<bool>) -> ShareDialog {
    let mut d = ShareDialog::new(kind, "Budget");
    let with = vec![p("james", Some(Role::Owner)), p("aurelie", Some(Role::Editor))];
    let all = ["james", "aurelie", "sam"].iter().map(|u| p(u, None)).collect();
    d.load(with, all, None, you);
    let link = public.then(|| PublicLink { on: false, url: "x".into(), ..PublicLink::default() });
    d.load_extras(link, keep);
    d
}

#[test]
fn owner_turns_public_link_on_and_done_sends_it_then_undo_turns_it_off() {
    let mut h = harness(with_extras(Role::Owner, Kind::Sheet, true, None), vec2(1280.0, 800.0), &Look::LIGHT);
    if h.state().1.extras.public_switch.is_none() {
        let ls = h.state().1.link_settings.expect("Link settings");
        click(&mut h, ls.center());
    }
    let sw = h.state().1.extras.public_switch.expect("owner sees the Public link switch").center();
    click(&mut h, sw);
    let d = &h.state().0;
    assert!(d.has_changes(), "the switch counts as a change");
    assert_eq!(d.public_change().map(|c| c.on), Some(true));
    assert!(!d.extras_summary().is_empty(), "the summary mentions it");
    let (undo, _) = d.extras_undo();
    assert_eq!(undo.map(|u| u.on), Some(false), "Undo turns it back off");
    let done = h.state().1.buttons[1].center();
    click(&mut h, done);
    assert!(matches!(h.state().1.event, Some(ShareEvent::Save { .. })), "Done saves");
}

#[test]
fn co_editor_cannot_change_the_public_link() {
    let h = harness(with_extras(Role::Editor, Kind::Sheet, true, Some(true)), vec2(1280.0, 800.0), &Look::LIGHT);
    assert!(h.state().1.extras.public_switch.is_none(), "no switch for a co-editor");
    assert!(!h.state().0.may_set_extras());
    let mut h = h;
    let loc = h.state().1.extras.location.expect("location row").center();
    click(&mut h, loc);
    assert!(!h.state().0.has_changes(), "clicking the disabled location switch changes nothing");
}

#[test]
fn location_switch_shows_only_where_it_applies_and_only_changes_what_was_touched() {
    let d = with_extras(Role::Owner, Kind::Folder, false, None);
    assert!(d.keep_location_change().is_none() && !d.has_changes(), "nothing touched, nothing sent");
    let mut d = with_extras(Role::Owner, Kind::Folder, false, Some(true));
    assert!(d.keep_location_change().is_none());
    d.location = d.location.map(|(s, n)| (s, !n));
    assert!(d.keep_location_change().is_some() && d.has_changes());
}

#[test]
fn password_expiry_and_remove_password_are_sent_only_when_set() {
    let mut d = with_extras(Role::Owner, Kind::Sheet, true, None);
    assert!(d.public_change().is_none());
    {
        let p = d.public.as_mut().unwrap();
        p.now.on = true;
        p.now.expires = " 2027-01-01 ".into();
        p.password = "secret".into();
    }
    let c = d.public_change().unwrap();
    assert_eq!((c.expires.as_str(), c.password.as_deref()), ("2027-01-01", Some("secret")));
    let mut d = with_extras(Role::Owner, Kind::Sheet, true, None);
    d.public.as_mut().unwrap().start.has_password = true;
    d.public.as_mut().unwrap().remove_password = true;
    assert_eq!(d.public_change().unwrap().password.as_deref(), Some(""), "removing a password sends an empty one");
}

// Card 159 step D: Photos albums use this one window, behaving as before: the album roles, the
// same rule as files (up to your own role), the album's link switch instead of General access.
/// Ann owns the album; Bob is a Manager, Cat an Editor, Dan a Viewer; Eve has no access.
fn album(you: Role, me: &str) -> ShareDialog {
    let mut d = ShareDialog::new(Kind::Album, "Summer 2026");
    d.owner = Some("ann".into());
    let with = vec![p("ann", Some(Role::Owner)), p("bob", Some(Role::Owner)), p("cat", Some(Role::Editor)), p("dan", Some(Role::Viewer))];
    let all = ["ann", "bob", "cat", "dan", "eve"]
        .iter()
        .map(|u| {
            let mut x = p(u, None);
            x.you = *u == me;
            x
        })
        .collect();
    d.load(with, all, None, you);
    d
}

#[test]
fn album_offers_viewer_editor_manager_and_its_link_switch() {
    for look in [&Look::DARK, &Look::LIGHT] {
        for size in [vec2(1280.0, 800.0), vec2(640.0, 480.0)] {
            let mut h = harness(album(Role::Owner, "ann"), size, look);
            assert!(h.query_by_label("General access").is_none(), "no General access for albums at {size:?}");
            assert!(h.query_by_label("Link settings").is_none(), "no Link settings for albums");
            assert!(h.query_by_label("Copy link").is_none(), "no Copy link while the album link is off");
            assert!(h.query_by_label("Public link").is_none(), "no public link for albums");
            for words in [ALBUM_HINT, ALBUM_FOLDERS, ALBUM_LINK] {
                assert!(h.query_by_label(words).is_some(), "{words:?} shown at {size:?}");
            }
            assert!(h.query_by_label(ALBUM_LINK_NOTE).is_none(), "link note only while on");
            assert!(h.query_by_label("Owner (always has access)").is_some(), "the album's owner has the lock");
            assert!(h.query_by_label("Share with Bob").is_some(), "a Manager member is not the owner: has a tick");
            let out = &h.state().1;
            assert!(out.link_settings.is_none() && out.copy.is_none());
            assert_eq!(out.rows[0].0, "ann", "owner on top");
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            assert!(out.buttons.len() == 2 && out.buttons.iter().all(|b| screen.contains_rect(*b)), "Cancel and Done on screen at {size:?}");
            // Open Eve's role menu: Viewer, Editor, Manager.
            let eve = out.rows.iter().find(|r| r.0 == "eve").unwrap().2;
            assert!(screen.contains_rect(eve), "Eve's menu on screen at {size:?}: {eve:?}");
            // Eve's role menu offers Viewer, Editor, Manager (the menu is the window's `choices`).
            assert!(h.query_by_label("Access for Eve").is_some(), "Eve has a role menu");
            let choices = h.state().0.choices("eve");
            let words: Vec<&str> = choices.iter().map(|c| Kind::Album.word(*c)).collect();
            assert_eq!(words, ["viewer", "editor", "manager"], "album roles in Eve's menu");
            let labels: Vec<&str> = choices.iter().flatten().map(|r| Kind::Album.label(*r)).collect();
            assert_eq!(labels, ["Viewer", "Editor", "Manager"]);
            assert!(h.query_by_label("Can change").is_none() && h.query_by_label("Can comment").is_none(), "no file roles");
        }
    }
}

#[test]
fn album_link_switch_shows_copy_link_and_saves() {
    let mut h = harness(album(Role::Owner, "ann"), vec2(1280.0, 800.0), &Look::DARK);
    h.get_by_label(ALBUM_LINK).click();
    h.run();
    assert!(h.query_by_label(ALBUM_LINK_NOTE).is_some(), "the link note once on");
    assert!(h.query_by_label("Copy link").is_some(), "Copy link once on");
    h.get_by_label("Copy link").click();
    h.run();
    assert!(matches!(h.state().1.event, Some(ShareEvent::CopyLink)), "Copy link asks the app to copy");
    let (_, link) = save(h.state().0.changes());
    assert_eq!(link, Some("view"), "Done sends the link on (the app sends link: true)");
    let mut d = album(Role::Owner, "ann");
    d.link_start = Some(Role::Viewer);
    d.link = None;
    assert_eq!(save(d.changes()).1, Some("none"), "and off again");
}

#[test]
fn album_manager_saves_album_words_and_never_the_owner() {
    let mut d = album(Role::Owner, "bob");
    d.toggle("eve");
    d.set("eve", Some(Role::Owner));
    d.set("dan", Some(Role::Editor));
    d.set("cat", None);
    d.set("ann", None);
    assert!(!d.may_edit("ann"), "nobody changes the album's owner");
    assert!(d.may_edit("bob"), "a Manager may change another Manager");
    let (people, link) = save(d.changes());
    assert_eq!(people, [("cat".to_string(), "remove"), ("dan".to_string(), "editor"), ("eve".to_string(), "manager")]);
    assert_eq!(link, None, "the link untouched");
    let (_, undo) = d.saved();
    assert_eq!(save(Some(undo)).0, [("cat".to_string(), "editor"), ("dan".to_string(), "viewer"), ("eve".to_string(), "remove")]);
}

/// The rule as before step D (PR #411): an Editor shares up to Editor, never touches a Manager; a Viewer can't.
#[test]
fn album_editor_shares_up_to_editor_and_viewer_not_at_all() {
    let mut d = album(Role::Editor, "cat");
    assert_eq!(d.choices("eve"), [Some(Role::Viewer), Some(Role::Editor)], "no Manager for an Editor to give");
    assert!(!d.may_edit("bob"), "a Manager is above an Editor");
    d.toggle("eve");
    d.set("dan", Some(Role::Editor));
    d.set("eve", Some(Role::Owner));
    assert_eq!(save(d.changes()).0, [("dan".to_string(), "editor"), ("eve".to_string(), "editor")]);
    let mut d = album(Role::Viewer, "dan");
    d.toggle("eve");
    d.set("cat", Some(Role::Viewer));
    assert!(d.changes().is_none(), "a Viewer changes nothing");
}

/// What the Share window lays out under one app's own egui setup (card 294): its fonts and style.
fn laid_out_under(app_face: Option<&'static [u8]>, app_style: impl Fn(&mut egui::Style), look: &'static Look) -> Vec<Rect> {
    use std::{cell::RefCell, rc::Rc};
    let out = Rc::new(RefCell::new(ShareOut::default()));
    let seen = out.clone();
    let mut d = five(Role::Owner);
    let mut h = Harness::builder().with_size(vec2(900.0, 800.0)).build_ui(move |ui| *seen.borrow_mut() = d.show(ui.ctx(), look, "card294"));
    if let Some(face) = app_face {
        // The way Docs and Slides install Inter: their own face as THE proportional font.
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("app-face".into(), std::sync::Arc::new(egui::FontData::from_static(face)));
        fonts.families.insert(egui::FontFamily::Proportional, vec!["app-face".into()]);
        h.ctx.set_fonts(fonts);
    }
    h.ctx.all_styles_mut(&app_style);
    for _ in 0..4 {
        h.run();
    }
    // The tick is a named tick box (found by its role and label).
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "Share with Aurelie");
    let o = out.borrow();
    assert!(o.rows.len() >= 5, "rows drawn: {}", o.rows.len());
    let mut rects: Vec<Rect> = [o.dialog, o.search, o.copy, o.general].into_iter().flatten().collect();
    rects.extend(o.buttons.iter().copied());
    for (_, tick, menu) in &o.rows {
        rects.extend([*tick, *menu]);
    }
    rects
}

/// Card 294 (James 7 Dec: "fonts and tick-boxes look different in Docs"): the Share window draws its
/// text in the design face at the guide's sizes and its tick boxes itself, so an app that installs
/// its own proportional font (Docs, Slides: Inter) or changes egui's checkbox style gets exactly the
/// same window, part for part, as Drive and Photos.
#[test]
fn share_window_looks_the_same_whatever_the_apps_fonts_and_style() {
    let drive = laid_out_under(None, |_| {}, &Look::LIGHT);
    let docs = laid_out_under(
        Some(crate::fonts::roboto::BOLD_ITALIC),
        |s| {
            s.spacing.icon_width = 24.0;
            s.spacing.interact_size.y = 30.0;
            s.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(9);
            for (_, f) in s.text_styles.iter_mut() {
                f.size += 3.0;
            }
        },
        &Look::LIGHT,
    );
    assert_eq!(drive.len(), docs.len());
    let differ: Vec<String> = drive
        .iter()
        .zip(&docs)
        .enumerate()
        .filter(|(_, (a, b))| (a.min - b.min).length() >= 0.5 || (a.size() - b.size()).length() >= 0.5)
        .map(|(i, (a, b))| format!("part {i}: Drive {a:?} vs Docs {b:?}"))
        .collect();
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    // Photos (dark) draws the same parts in the same places: only the colours change.
    let photos = laid_out_under(None, |s| s.visuals = egui::Visuals::dark(), &Look::DARK);
    assert_eq!(photos, drive, "Photos' window has the same layout");
    let tick = drive[drive.len() - 2];
    assert!((tick.height() - crate::ui::TICK_SIZE).abs() < 0.5, "tick box is the shared 16 px square: {tick:?}");
}
