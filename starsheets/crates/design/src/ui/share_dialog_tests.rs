use super::*;
use crate::ui::share_public::{PublicLink, PublicSave};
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

/// Usernames of a group, in list order.
fn names(d: &ShareDialog, idx: &[usize]) -> Vec<String> {
    idx.iter().map(|&i| d.people[i].username.clone()).collect()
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
fn add_as_starts_at_can_view_for_every_kind_and_never_offers_more_than_your_own_role() {
    for kind in [Kind::Sheet, Kind::Doc, Kind::Slides, Kind::File, Kind::Folder, Kind::Album, Kind::Drive, Kind::Notebook] {
        let d = ShareDialog::new(kind, "x");
        assert_eq!(d.add_as, Role::Viewer, "{kind:?}");
        assert_eq!(kind.label(d.add_as), if matches!(kind, Kind::Album | Kind::Drive) { "Viewer" } else { "Can view" }, "{kind:?}");
    }
    // A new person added with no change to Add as gets "view" on the wire.
    let mut d = five(Role::Owner);
    assert!(d.add("sam"));
    assert_eq!(save(d.changes()).0, [("sam".to_string(), "view")]);
    // A co-editor may give up to Can change, never Owner; a viewer can add nobody.
    let mut e = ShareDialog::new(Kind::Album, "x");
    e.load(vec![p("ann", Some(Role::Owner)), p("cat", Some(Role::Editor))], vec![p("ann", None), p("cat", None), p("eve", None)], None, Role::Editor);
    assert_eq!(e.add_choices(), [Role::Viewer, Role::Editor]);
    e.set_add_as(Role::Owner);
    assert_eq!(e.add_as, Role::Viewer, "a Manager role is refused for an Editor");
    e.set_add_as(Role::Editor);
    assert!(e.add("eve"));
    assert_eq!(e.shown_role("eve"), Some(Role::Editor), "Add as sticks for the next add");
    let mut v = five(Role::Viewer);
    assert!(!v.can_add() && !v.add("sam") && v.changes().is_none(), "a viewer adds nobody and sends nothing");
}

#[test]
fn add_puts_the_person_just_under_the_owner_marks_them_new_and_clears_the_search() {
    let mut d = five(Role::Owner);
    d.search = "sa".into();
    assert!(d.add("sam"));
    assert!(d.search.is_empty(), "the box clears after an add");
    assert_eq!(names(&d, &d.groups().0), ["james", "sam", "aurelie", "claude"]);
    assert!(d.add("alex"));
    assert_eq!(names(&d, &d.groups().0), ["james", "alex", "sam", "aurelie", "claude"], "newest first, under the owner");
    assert!(!d.add("alex") && !d.add("claude") && !d.add("james") && !d.add("nobody"), "already in, has access, owner, unknown: refused");
    assert_eq!(d.summary(), "Adding 2");
    assert_eq!(d.access_line(), "Who has access \u{b7} 5 people");
}

#[test]
fn what_save_sends_is_exactly_what_the_window_shows_as_pending() {
    let mut d = five(Role::Owner);
    d.add("sam");
    d.set("claude", Some(Role::Commenter));
    d.set("aurelie", None);
    d.link = Some(Role::Viewer);
    // Shown: Sam new, Claude changed, Aurelie struck through (still listed until Save).
    let (has, _) = d.groups();
    assert_eq!(names(&d, &has), ["james", "sam", "aurelie", "claude"]);
    assert_eq!([d.ticked("sam"), d.ticked("claude"), d.ticked("aurelie")], [true, true, false]);
    assert_eq!(d.summary(), "Adding 1 \u{b7} Changing 1 \u{b7} Removing 1 \u{b7} General access changed");
    assert_eq!(d.counts(), (1, 1, 1));
    let (people, link) = save(d.changes());
    assert_eq!(people, [("aurelie".into(), "remove"), ("claude".into(), "comment"), ("sam".into(), "view")]);
    assert_eq!(link, Some("view"));
    // Nothing else: untouched people are never sent (two people saving at once never wipe each other).
    assert!(!people.iter().any(|(u, _)| u == "james" || u == "alex"));
}

#[test]
fn undoing_a_pick_in_the_window_drops_it_from_the_save() {
    let mut d = five(Role::Owner);
    d.set("claude", Some(Role::Editor));
    d.set("claude", Some(Role::Viewer));
    d.set("aurelie", None);
    d.keep("aurelie");
    d.add("sam");
    d.set("sam", None);
    assert!(!d.has_changes());
    assert_eq!(d.summary(), "");
    assert!(d.changes().is_none());
    assert_eq!(names(&d, &d.groups().0), ["james", "aurelie", "claude"], "an un-added person leaves the list");
}

#[test]
fn remove_then_keep_restores_the_person() {
    let mut d = five(Role::Owner);
    d.set("aurelie", None);
    assert_eq!(d.counts(), (0, 0, 1));
    assert!(names(&d, &d.groups().0).contains(&"aurelie".to_string()), "still listed, marked for removal");
    assert!(!d.ticked("aurelie"));
    d.keep("aurelie");
    assert!(d.ticked("aurelie") && d.shown_role("aurelie") == Some(Role::Editor), "back with the role they had");
    assert_eq!(d.counts(), (0, 0, 0));
    assert!(d.changes().is_none(), "nothing left to save");
    d.keep("claude");
    assert!(d.changes().is_none(), "Keep on someone not marked does nothing");
}

#[test]
fn saved_gives_message_and_the_reverse_for_undo() {
    let mut d = five(Role::Owner);
    d.add("sam");
    d.add("alex");
    d.set("claude", Some(Role::Editor));
    d.set("aurelie", None);
    d.link = Some(Role::Viewer);
    let (words, undo) = d.saved();
    assert_eq!(words, "Shared with 2 people \u{b7} 1 changed \u{b7} 1 removed \u{b7} General access changed");
    let (people, link) = save(Some(undo));
    assert_eq!(people, [("alex".into(), "remove"), ("aurelie".into(), "edit"), ("claude".into(), "view"), ("sam".into(), "remove")]);
    assert_eq!(link, Some("none"));
}

#[test]
fn enter_adds_the_first_match_without_access_and_does_nothing_without_one() {
    let mut d = five(Role::Owner);
    d.search = "a".into();
    // "a" matches James, Aurelie, Claude (they have access) and Alex, Sam (they don't): first by name is Alex.
    assert!(d.add_first());
    assert_eq!(d.shown_role("alex"), Some(Role::Viewer));
    assert!(d.search.is_empty());
    d.search = "zz".into();
    assert!(!d.add_first(), "no match: nothing");
    assert_eq!(d.search, "zz", "and the text stays");
    assert_eq!(d.counts(), (1, 0, 0));
}

#[test]
fn typing_splits_people_with_and_without_access() {
    let d = {
        let mut d = five(Role::Owner);
        d.search = "al".into();
        d
    };
    let (has, none) = d.groups();
    assert!(has.is_empty(), "no one with access matches 'al'");
    assert_eq!(names(&d, &none), ["alex"]);
    let mut d = five(Role::Owner);
    d.search = "aur".into();
    let (has, none) = d.groups();
    assert_eq!((names(&d, &has), none.len()), (vec!["aurelie".to_string()], 0));
    assert_eq!(
        d.choices("aurelie"),
        [Some(Role::Viewer), Some(Role::Commenter), Some(Role::Editor), None],
        "a match with access keeps its menu, Remove included"
    );
    assert!(d.groups().1.is_empty() && d.chips().is_some());
    // Nothing typed: no "No access" group at all.
    d.search.clear();
    assert!(d.groups().1.is_empty());
}

#[test]
fn chips_show_only_while_every_other_account_fits() {
    let d = five(Role::Owner);
    assert_eq!(names(&d, &d.chips().unwrap()), ["alex", "sam"]);
    let mut six = ShareDialog::new(Kind::Doc, "x");
    let all: Vec<SharePerson> = ["o", "a1", "a2", "a3", "a4", "a5", "a6"].iter().map(|u| p(u, None)).collect();
    six.load(vec![p("o", Some(Role::Owner))], all.clone(), None, Role::Owner);
    assert_eq!(six.chips().map(|c| c.len()), Some(6), "6 others: chips");
    let mut seven = ShareDialog::new(Kind::Doc, "x");
    let mut all = all;
    all.push(p("a7", None));
    seven.load(vec![p("o", Some(Role::Owner))], all, None, Role::Owner);
    assert!(seven.chips().is_none(), "7 others: search only");
    assert!(many().chips().is_none());
    let mut d = five(Role::Owner);
    d.add("sam");
    assert_eq!(names(&d, &d.chips().unwrap()), ["alex"], "an added person is no longer a chip");
}

#[test]
fn status_line_says_who_can_open_it_and_the_public_link_wins() {
    let mut d = with_extras(Role::Owner, Kind::Sheet, true);
    let s = d.status();
    assert_eq!((s.kind, s.warn, s.text.as_str()), (StatusKind::Restricted, false, "Only the people listed below can open it"));
    for (r, word) in [(Role::Viewer, "view"), (Role::Editor, "change")] {
        d.link = Some(r);
        let s = d.status();
        assert_eq!((s.kind, s.warn), (StatusKind::Group, false));
        assert_eq!(s.text, format!("Anyone signed in here with the link can {word}"));
    }
    let mut doc = with_extras(Role::Owner, Kind::Doc, true);
    doc.link = Some(Role::Commenter);
    assert_eq!(doc.status().text, "Anyone signed in here with the link can comment");
    d.public.as_mut().unwrap().now.on = true;
    let s = d.status();
    assert_eq!((s.kind, s.warn), (StatusKind::Public, true), "public wins over General access");
    assert_eq!(s.text, PUBLIC_STATUS_AFTER_SAVE, "turned on but not saved: says what Save will do, not that it is on");
    assert!(!s.text.starts_with("Public link on"), "{}", s.text);
    d.public.as_mut().unwrap().start.on = true;
    assert_eq!(d.status().text, PUBLIC_STATUS, "saved and on: the plain statement");
    d.public.as_mut().unwrap().now.on = false;
    assert_eq!(d.status().text, PUBLIC_OFF_AFTER_SAVE, "turned off but not saved: still on until Save");
    let nb = ShareDialog::new(Kind::Notebook, "x");
    assert_eq!(nb.status().kind, StatusKind::Restricted);
}

#[test]
fn escape_clears_the_search_then_asks_then_closes() {
    let mut d = five(Role::Owner);
    d.add("sam");
    d.search = "x".into();
    assert_eq!(d.escape(), EscapeStep::ClearedSearch);
    assert!(d.search.is_empty() && !d.discard, "the first Escape only clears the search");
    assert_eq!(d.escape(), EscapeStep::AskedDiscard);
    assert!(d.discard);
    let mut clean = five(Role::Owner);
    assert_eq!(clean.escape(), EscapeStep::Close, "no changes: closes");
}

#[test]
fn a_co_editor_cannot_touch_the_owner_or_give_more_than_their_own_role() {
    let mut d = five(Role::Editor);
    assert!(!d.may_edit("james"), "owner row has no menu");
    d.set("james", None);
    assert!(!d.add("james"));
    assert!(d.changes().is_none(), "nothing sent for the owner");
    assert_eq!(d.choices("claude"), [Some(Role::Viewer), Some(Role::Commenter), Some(Role::Editor), None]);
    d.set("claude", Some(Role::Owner));
    assert_eq!(d.shown_role("claude"), Some(Role::Viewer), "can't give Owner");
}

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
    h.run_steps(12);
    h
}

fn click(h: &mut Harness<'static, (ShareDialog, ShareOut)>, at: egui::Pos2) {
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(12);
}

#[test]
fn fits_every_window_with_the_buttons_on_one_line_and_only_the_list_scrolling() {
    for look in [&Look::LIGHT, &Look::DARK] {
        for (w, hgt) in [(1280.0, 800.0), (640.0, 720.0), (640.0, 480.0), (360.0, 640.0)] {
            for mut d in [five(Role::Owner), many()] {
                d.add("user001");
                d.set("dana", None);
                let n = d.people.len();
                let h = harness(d, vec2(w, hgt), look);
                let out = &h.state().1;
                let win = Rect::from_min_size(egui::Pos2::ZERO, vec2(w, hgt));
                let dlg = out.dialog.unwrap_or(Rect::NOTHING);
                assert!(win.contains_rect(dlg), "{n} people: dialog {dlg:?} in {w}x{hgt}");
                assert!(out.search.is_some() && out.status.is_some() && out.add_as.is_some(), "status, search and Add as are drawn");
                assert_eq!(out.buttons.len(), 2);
                let (cancel, save) = (out.buttons[0], out.buttons[1]);
                assert!(
                    (cancel.center().y - save.center().y).abs() < 1.0 && cancel.right() < save.left(),
                    "Cancel and Save on ONE line at {w}x{hgt}"
                );
                assert!(win.contains_rect(cancel) && win.contains_rect(save), "buttons on the screen at {w}x{hgt}");
                assert!(out.copy.is_some(), "Copy link (needs sign-in) is always in the bottom bar");
                assert!(out.rows.len() >= 2, "rows drawn at {w}x{hgt}");
                assert_eq!(out.rows[0].0, "james", "owner on top");
            }
        }
    }
}

#[test]
fn clicking_add_on_a_match_then_save_sends_only_that_person() {
    let mut d = five(Role::Owner);
    d.search = "sam".into();
    let mut h = harness(d, vec2(1280.0, 800.0), &Look::LIGHT);
    let add = h.state().1.rows.iter().find(|r| r.0 == "sam").expect("Sam is a match").1.center();
    click(&mut h, add);
    assert!(h.state().0.ticked("sam") && h.state().0.search.is_empty());
    // The window must settle: it once grew by half its free height every frame after a change.
    let (dlg, buttons) = (h.state().1.dialog, h.state().1.buttons.clone());
    h.run_steps(12);
    assert_eq!((h.state().1.dialog, &h.state().1.buttons), (dlg, &buttons), "dialog grows after an add");
    assert!(h.query_by_label("Adding 1").is_some(), "the pending text matches summary()");
    assert!(h.query_by_label(SHARED_NOTE).is_some(), "the 'Shared with me' line shows while adding");
    let save_at = h.state().1.buttons[1].center();
    click(&mut h, save_at);
    assert_eq!(h.state().1.event, Some(ShareEvent::Save { people: vec![("sam".into(), "view")], link: None }));
}

#[test]
fn a_chip_adds_and_save_is_greyed_until_something_changes() {
    let mut h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    let save_at = h.state().1.buttons[1].center();
    click(&mut h, save_at);
    assert_eq!(h.state().1.event, None, "Save is greyed with no changes");
    let chip = h.state().1.chips.iter().find(|c| c.0 == "alex").expect("a chip for Alex").1.center();
    click(&mut h, chip);
    assert_eq!(h.state().0.shown_role("alex"), Some(Role::Viewer));
    let save_at = h.state().1.buttons[1].center();
    click(&mut h, save_at);
    assert_eq!(h.state().1.event, Some(ShareEvent::Save { people: vec![("alex".into(), "view")], link: None }));
}

#[test]
fn cancel_sends_nothing_it_asks_discard_and_keep_editing_keeps_the_picks() {
    let mut h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    let cancel = h.state().1.buttons[0].center();
    // No changes: Cancel just closes.
    click(&mut h, cancel);
    assert_eq!(h.state().1.event, Some(ShareEvent::Close));
    let mut h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    h.state_mut().0.add("alex");
    h.run_steps(12);
    let cancel = h.state().1.buttons[0].center();
    click(&mut h, cancel);
    assert!(h.state().0.discard, "Discard changes? shown");
    assert_eq!(h.state().1.event, None, "Cancel itself sends nothing");
    let keep = h.state().1.discard[0].center();
    click(&mut h, keep);
    assert!(!h.state().0.discard && h.state().0.ticked("alex"), "Keep editing keeps the pick");
    click(&mut h, cancel);
    let discard = h.state().1.discard[1].center();
    click(&mut h, discard);
    assert_eq!(h.state().1.event, Some(ShareEvent::Close), "Discard closes and never saves");
}

#[test]
fn owner_row_says_owner_and_your_name_says_you() {
    let h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    assert!(h.query_by_label("Owner").is_some(), "the owner row says Owner");
    assert!(h.query_by_label("Access for James").is_none(), "no role menu for the owner");
    assert!(h.query_by_label("James (you)").is_some(), "(you) after your own name");
    assert!(h.query_by_label("Aurelie (you)").is_none());
    assert!(h.query_by_label("Access for Aurelie").is_some() && h.query_by_label("Access for Sam").is_none(), "only people WITH access have a menu");
}

#[test]
fn short_window_folds_the_link_card_and_still_has_copy_link() {
    let h = harness(many(), vec2(640.0, 480.0), &Look::LIGHT);
    assert!(h.state().1.link_settings.is_some(), "folded into Link settings below {FOLD_BELOW}");
    assert!(h.state().1.copy.is_some());
    assert!(h.query_by_label(SHARED_NOTE).is_none(), "the 'Shared with me' line only shows while adding");
    let h = harness(five(Role::Owner), vec2(640.0, 800.0), &Look::LIGHT);
    assert!(h.state().1.link_settings.is_none() && h.state().1.link_card.is_some());
}

// Card 159 step B: Sheets + Drive use this one window, so the public link is proved here.
fn with_extras(you: Role, kind: Kind, public: bool) -> ShareDialog {
    let mut d = ShareDialog::new(kind, "Budget");
    let with = vec![p("james", Some(Role::Owner)), p("aurelie", Some(Role::Editor))];
    let all = ["james", "aurelie", "sam"].iter().map(|u| p(u, None)).collect();
    d.load(with, all, None, you);
    let link = public.then(|| PublicLink { on: false, url: "x".into(), ..PublicLink::default() });
    d.load_extras(link);
    d
}

#[test]
fn owner_turns_public_link_on_and_save_sends_it_then_undo_turns_it_off() {
    let mut h = harness(with_extras(Role::Owner, Kind::Sheet, true), vec2(1280.0, 800.0), &Look::LIGHT);
    let sw = h.state().1.extras.public_switch.expect("owner sees the Public link switch").center();
    click(&mut h, sw);
    let d = &h.state().0;
    assert!(d.has_changes(), "the switch counts as a change");
    assert_eq!(d.public_change().map(|c| c.on), Some(true));
    assert!(!d.extras_summary().is_empty(), "the summary mentions it");
    assert_eq!(d.status().kind, StatusKind::Public, "the status line turns to the warning at once");
    assert_eq!(h.state().1.status_text, PUBLIC_STATUS_AFTER_SAVE, "before Save the top line says what Save will do");
    let undo = h.state().0.extras_undo();
    assert_eq!(undo.map(|u| u.on), Some(false), "Undo turns it back off");
    let (cancel, save) = (h.state().1.buttons[0], h.state().1.buttons[1]);
    assert!((cancel.center().y - save.center().y).abs() < 1.0, "Cancel and Save stay on one line with the public link on");
    click(&mut h, save.center());
    assert!(matches!(h.state().1.event, Some(ShareEvent::Save { .. })), "Save saves");
}

#[test]
fn copy_public_link_shows_only_while_the_link_is_on_and_only_for_the_owner() {
    let mut d = with_extras(Role::Owner, Kind::Sheet, true);
    let h = harness(d.clone(), vec2(1280.0, 800.0), &Look::LIGHT);
    assert!(h.state().1.extras.copy_public.is_none(), "link off: no Copy public link");
    d.public.as_mut().unwrap().now.on = true;
    let h = harness(d, vec2(1280.0, 900.0), &Look::LIGHT);
    assert!(h.state().1.extras.copy_public.is_some(), "link on: Copy public link beside the address");
    let mut e = with_extras(Role::Editor, Kind::Sheet, true);
    e.public.as_mut().unwrap().now.on = true;
    let h = harness(e, vec2(1280.0, 900.0), &Look::LIGHT);
    assert!(h.state().1.extras.copy_public.is_none() && h.state().1.extras.public_switch.is_none(), "a co-editor sees no controls");
}

/// The warning is there from the moment the switch goes on (before Save), stays while the link is on, sits
/// between the switch and the Copy button, and Save stays on the screen in every window.
#[test]
fn the_public_link_warning_shows_while_the_link_is_on() {
    for look in [&Look::LIGHT, &Look::DARK] {
        for (w, hgt) in [(1280.0, 800.0), (640.0, 720.0), (360.0, 640.0)] {
            let mut d = with_extras(Role::Owner, Kind::Doc, true);
            let off = harness(d.clone(), vec2(w, hgt), look);
            assert!(off.state().1.extras.public_warning.is_none(), "link off: no warning at {w}x{hgt}");
            d.public.as_mut().unwrap().now.on = true;
            let on = harness(d, vec2(w, hgt), look);
            let out = &on.state().1;
            assert!(
                out.buttons.iter().all(|b| Rect::from_min_size(egui::Pos2::ZERO, vec2(w, hgt)).contains_rect(*b)),
                "Save is on the screen at {w}x{hgt}"
            );
            // A narrow or short window folds the public link into "Link settings".
            if out.link_settings.is_none() {
                let x = &out.extras;
                let (warn, _) = x.public_warning.expect("link on: the warning is drawn");
                assert!(
                    x.public_switch.unwrap().bottom() <= warn.top() && warn.bottom() <= x.copy_public.unwrap().top(),
                    "between switch and Copy at {w}x{hgt}"
                );
                assert!(
                    out.dialog.unwrap().x_range().contains(warn.left()) && out.dialog.unwrap().x_range().contains(warn.right()),
                    "inside the window at {w}x{hgt}"
                );
            }
        }
    }
    let mut e = with_extras(Role::Editor, Kind::Doc, true);
    e.public.as_mut().unwrap().now.on = true;
    let h = harness(e, vec2(1280.0, 900.0), &Look::LIGHT);
    assert!(h.state().1.extras.public_warning.is_none(), "a co-editor has no public link controls and no warning");
}

#[test]
fn co_editor_cannot_change_the_public_link() {
    let h = harness(with_extras(Role::Editor, Kind::Sheet, true), vec2(1280.0, 800.0), &Look::LIGHT);
    assert!(h.state().1.extras.public_switch.is_none(), "no switch for a co-editor");
    assert!(!h.state().0.may_set_extras());
}

#[test]
fn a_folder_has_no_public_link_row_whatever_the_app_sends() {
    // Even if an app passes a public link for a folder, the window drops it: no row, no change.
    let d = with_extras(Role::Owner, Kind::Folder, true);
    assert!(d.public.is_none(), "folders keep no public link");
    let h = harness(d, vec2(1280.0, 800.0), &Look::LIGHT);
    assert!(h.state().1.extras.public_switch.is_none());
    assert!(h.query_by_label("Public link").is_none());
    for kind in [Kind::Album, Kind::Notebook, Kind::Drive] {
        assert!(with_extras(Role::Owner, kind, true).public.is_none(), "{kind:?}");
    }
    for kind in [Kind::Sheet, Kind::Doc, Kind::Slides, Kind::File] {
        assert!(with_extras(Role::Owner, kind, true).public.is_some(), "{kind:?}");
    }
}

#[test]
fn the_window_offers_no_location_option() {
    // James 12 Dec 2026: shared pictures are never stripped, so there is nothing to choose.
    for kind in [Kind::Folder, Kind::File] {
        let h = harness(with_extras(Role::Owner, kind, false), vec2(1280.0, 800.0), &Look::LIGHT);
        assert!(h.query_by_label("Remove location when sharing").is_none(), "{kind:?}");
    }
}

#[test]
fn password_expiry_and_remove_password_are_sent_only_when_set() {
    let mut d = with_extras(Role::Owner, Kind::Sheet, true);
    assert!(d.public_change().is_none());
    {
        let p = d.public.as_mut().unwrap();
        p.now.on = true;
        p.now.expires = " 2027-01-01 ".into();
        p.password = "secret".into();
    }
    let c = d.public_change().unwrap();
    assert_eq!((c.expires.as_str(), c.password.as_deref()), ("2027-01-01", Some("secret")));
    let mut d = with_extras(Role::Owner, Kind::Sheet, true);
    d.public.as_mut().unwrap().start.has_password = true;
    d.public.as_mut().unwrap().remove_password = true;
    assert_eq!(d.public_change().unwrap().password.as_deref(), Some(""), "removing a password sends an empty one");
}

#[test]
fn the_public_link_json_is_what_the_sheets_wrapper_always_sent_and_read() {
    // A reply as the server sends it to the owner, and to everyone else (only `on`).
    let reply = serde_json::json!({"on": true, "token": "t0k3n", "expires": "2027-01-01", "no_download": true, "has_password": true});
    let l = PublicLink::from_reply(&reply, "https://office.example");
    assert_eq!(
        l,
        PublicLink {
            on: true,
            expires: "2027-01-01".into(),
            no_download: true,
            has_password: true,
            url: "https://office.example/api/public/t0k3n".into()
        }
    );
    let other = PublicLink::from_reply(&serde_json::json!({"on": true}), "https://office.example");
    assert_eq!((other.on, other.url.as_str(), other.has_password), (true, "", false), "no token: no address");
    assert_eq!(PublicLink::from_reply(&serde_json::Value::Null, "x"), PublicLink::default());
    let keep = PublicSave { on: true, expires: "".into(), no_download: false, password: None };
    assert_eq!(keep.to_json(), serde_json::json!({"on": true, "expires": "", "no_download": false}), "no password key keeps the password");
    let set = PublicSave { password: Some("pw".into()), ..keep.clone() };
    assert_eq!(set.to_json()["password"], "pw");
    let off = PublicSave { password: Some(String::new()), ..keep };
    assert_eq!(off.to_json()["password"], "", "an empty password removes it");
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
            let h = harness(album(Role::Owner, "ann"), size, look);
            assert!(h.query_by_label("People signed in here").is_none(), "no General access for albums at {size:?}");
            assert!(h.query_by_label("Link settings").is_none(), "no Link settings for albums");
            assert!(h.query_by_label("Public link").is_none(), "no public link for albums");
            for words in [ALBUM_HINT, ALBUM_FOLDERS, ALBUM_LINK] {
                assert!(h.query_by_label(words).is_some(), "{words:?} shown at {size:?}");
            }
            assert!(h.query_by_label(ALBUM_LINK_NOTE).is_none(), "link note only while on");
            assert!(h.query_by_label("Owner").is_some(), "the album's owner row says Owner");
            assert!(h.query_by_label("Access for Bob").is_some(), "a Manager member is not the owner: has a menu");
            let out = &h.state().1;
            assert!(out.link_settings.is_none());
            assert_eq!(out.rows[0].0, "ann", "owner on top");
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            assert!(out.buttons.len() == 2 && out.buttons.iter().all(|b| screen.contains_rect(*b)), "Cancel and Save on screen at {size:?}");
            let eve = out.chips.iter().find(|c| c.0 == "eve").expect("a chip for Eve").1;
            assert!(screen.contains(eve.min), "Eve's chip starts on screen (the list scrolls) at {size:?}: {eve:?}");
            // Eve's role menu (after she is added) offers Viewer, Editor, Manager.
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
fn album_link_switch_shows_its_note_and_saves() {
    let mut h = harness(album(Role::Owner, "ann"), vec2(1280.0, 800.0), &Look::DARK);
    h.get_by_label(ALBUM_LINK).click();
    h.run_steps(12);
    assert!(h.query_by_label(ALBUM_LINK_NOTE).is_some(), "the link note once on");
    assert_eq!(h.state().0.status().text, ALBUM_LINK, "the status line says the album link is on");
    h.get_by_label("Copy link (needs sign-in)").click();
    h.run_steps(12);
    assert!(matches!(h.state().1.event, Some(ShareEvent::CopyLink)), "Copy link asks the app to copy");
    let (_, link) = save(h.state().0.changes());
    assert_eq!(link, Some("view"), "Save sends the link on (the app sends link: true)");
    let mut d = album(Role::Owner, "ann");
    d.link_start = Some(Role::Viewer);
    d.link = None;
    assert_eq!(save(d.changes()).1, Some("none"), "and off again");
}

#[test]
fn album_manager_saves_album_words_and_never_the_owner() {
    let mut d = album(Role::Owner, "bob");
    d.add("eve");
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
    d.add("eve");
    d.set("dan", Some(Role::Editor));
    d.set("eve", Some(Role::Owner));
    assert_eq!(save(d.changes()).0, [("dan".to_string(), "editor"), ("eve".to_string(), "viewer")], "Manager refused: eve keeps Viewer");
    let mut d = album(Role::Viewer, "dan");
    d.add("eve");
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
        h.run_steps(12);
    }
    let o = out.borrow();
    assert!(o.rows.len() >= 3, "rows drawn: {}", o.rows.len());
    let mut rects: Vec<Rect> = [o.dialog, o.search, o.copy, o.status, o.add_as].into_iter().flatten().collect();
    rects.extend(o.buttons.iter().copied());
    for (_, action, menu) in &o.rows {
        rects.extend([*action, *menu].into_iter().filter(|r| r.is_finite()));
    }
    rects
}

/// Card 294 (James 7 Dec: "fonts look different in Docs"): the Share window draws its text in the
/// design face at the guide's sizes, so an app that installs its own proportional font (Docs, Slides:
/// Inter) or changes egui's style gets exactly the same window, part for part, as Drive and Photos.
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
}

// Card 355 S4, round 2: the viewer's window and a long list.
#[test]
fn a_viewer_sees_only_the_read_only_list_no_search_no_chips_no_role_menus() {
    for d in [five(Role::Viewer), many_viewer()] {
        let h = harness(d, vec2(1280.0, 800.0), &Look::LIGHT);
        let out = &h.state().1;
        assert!(out.search.is_none(), "a viewer gets no search box");
        assert!(out.add_as.is_none(), "a viewer gets no Add as menu");
        assert!(out.chips.is_empty(), "a viewer gets no chips");
        assert!(out.rows.len() >= 3, "the list of who has access is still shown");
        assert!(h.query_by_label_contains("Access for").is_none(), "no role menu is labelled for anyone");
        assert!(h.query_by_label("James (you)").is_some() && h.query_by_label("Owner").is_some(), "the read-only list names people");
    }
}

fn many_viewer() -> ShareDialog {
    let mut d = many();
    d.load(
        vec![p("james", Some(Role::Owner)), p("dana", Some(Role::Viewer)), p("claude", Some(Role::Viewer))],
        (0..30).map(|i| p(&format!("user{i:03}"), None)).collect(),
        None,
        Role::Viewer,
    );
    d
}

/// 25 people with access: James owner and you, then person01..person24 with the same stem on purpose.
fn twenty_five() -> ShareDialog {
    let mut d = ShareDialog::new(Kind::Doc, "Budget");
    let mut with = vec![p("james", Some(Role::Owner))];
    with.extend((1..=24).map(|i| p(&format!("person{i:02}"), Some(if i % 2 == 0 { Role::Editor } else { Role::Viewer }))));
    d.load(with, vec![], None, Role::Owner);
    d
}

#[test]
fn twenty_five_people_keep_save_and_cancel_on_screen_and_every_row_has_its_own_name_once() {
    for (w, hgt) in [(1280.0, 800.0), (360.0, 640.0)] {
        let h = harness(twenty_five(), vec2(w, hgt), &Look::LIGHT);
        let out = &h.state().1;
        let win = Rect::from_min_size(egui::Pos2::ZERO, vec2(w, hgt));
        assert!(win.contains_rect(out.dialog.unwrap_or(Rect::NOTHING)), "dialog on screen at {w}x{hgt}");
        let (cancel, save) = (out.buttons[0], out.buttons[1]);
        assert!(win.contains_rect(cancel) && win.contains_rect(save), "Save and Cancel on screen at {w}x{hgt}");
        assert!((cancel.center().y - save.center().y).abs() < 1.0 && cancel.right() < save.left(), "Save and Cancel on one line at {w}x{hgt}");
        assert_eq!(out.rows.len(), 25, "every person has a row at {w}x{hgt}");
        let mut seen = std::collections::HashSet::new();
        for (u, _, _) in &out.rows {
            assert!(seen.insert(u.clone()), "{u} appears once");
            let name = if u == "james" { "James (you)".to_string() } else { format!("Person{}", &u[6..]) };
            assert_eq!(h.query_all_by_label(&name).count(), 1, "the name {name} is shown once at {w}x{hgt}");
            assert_eq!(h.query_all_by_label(u).count(), 0, "the username {u} is not shown as well at {w}x{hgt}");
        }
        // Only the list scrolls: the rows run past the dialog's bottom, the bar does not.
        let last = out.rows.last().map(|r| r.1).unwrap_or(Rect::NOTHING);
        assert!(last.bottom() > save.bottom(), "the list is longer than the window and scrolls at {w}x{hgt}");
        assert!(save.bottom() <= out.dialog.unwrap_or(Rect::NOTHING).bottom(), "the bar stays inside the dialog at {w}x{hgt}");
    }
}

// Card 355 S4c: the Link access card, the fold, the narrow wrap and the read-only window.
fn words(h: &Harness<'static, (ShareDialog, ShareOut)>) -> Vec<&'static str> {
    h.state().1.general_options.iter().map(|(w, _)| *w).collect()
}

#[test]
fn s4c_copy_public_link_follows_the_switch_in_the_real_window() {
    let mut h = harness(with_extras(Role::Owner, Kind::Sheet, true), vec2(1280.0, 900.0), &Look::LIGHT);
    assert!(h.state().1.extras.public_switch.is_some() && h.state().1.extras.copy_public.is_none(), "switch off: no Copy public link");
    let sw = h.state().1.extras.public_switch.unwrap().center();
    click(&mut h, sw);
    assert!(h.state().1.extras.copy_public.is_some(), "switch on: Copy public link is beside the address");
    let sw = h.state().1.extras.public_switch.unwrap().center();
    click(&mut h, sw);
    assert!(h.state().1.extras.copy_public.is_none(), "switch off again: gone");
    let mut e = with_extras(Role::Editor, Kind::Sheet, true);
    e.public.as_mut().unwrap().now.on = true;
    e.public.as_mut().unwrap().start.on = true;
    let h = harness(e, vec2(1280.0, 900.0), &Look::LIGHT);
    assert!(h.state().1.extras.copy_public.is_none(), "not the owner: never");
}

#[test]
fn s4c_a_read_only_window_has_no_save_and_no_role_menu() {
    for kind in [Kind::Sheet, Kind::Doc] {
        for (w, hgt) in [(1280.0, 800.0), (640.0, 480.0), (360.0, 640.0)] {
            let mut d = five(Role::Viewer);
            d.kind = kind;
            assert!(d.read_only());
            let mut h = harness(d, vec2(w, hgt), &Look::LIGHT);
            assert!(h.query_by_label("Save").is_none(), "no Save button at {w}x{hgt}");
            assert!(h.query_by_label_contains("Access for").is_none(), "no role menu at {w}x{hgt}");
            let btns = h.state().1.buttons.clone();
            assert_eq!(btns.len(), 1, "only Close");
            for b in btns.into_iter().chain(h.state().1.copy) {
                click(&mut h, b.center());
                assert!(!matches!(h.state().1.event, Some(ShareEvent::Save { .. })), "a read-only window never emits Save");
            }
            assert!(h.state().0.changes().is_none());
        }
    }
    assert!(!five(Role::Owner).read_only() && !five(Role::Editor).read_only());
}

fn scroll_down(h: &mut Harness<'static, (ShareDialog, ShareOut)>) {
    // A spot in the middle of the dialog is inside the scrolling list whatever is scrolled.
    let d = h.state().1.dialog.unwrap();
    let at = egui::pos2(d.center().x, d.top() + d.height() * 0.45);
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -400.0),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(40);
}

#[test]
fn s4c_only_a_short_window_folds_the_link_card_never_a_narrow_one() {
    let mut wide = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    assert!(wide.state().1.link_settings.is_none());
    let g = wide.state().1.general.unwrap().center();
    click(&mut wide, g);
    let full = words(&wide);
    assert!(full.len() >= 3, "{full:?}");
    for w in [540.0, 360.0] {
        let n = harness(five(Role::Owner), vec2(w, 800.0), &Look::LIGHT);
        assert!(n.state().1.link_settings.is_none() && n.state().1.link_card.is_some(), "{w} px wide but tall: no fold");
        assert!(n.state().1.general.is_some(), "General access shows at {w}");
    }
    let mut s = harness(five(Role::Owner), vec2(900.0, 480.0), &Look::LIGHT);
    assert!(s.state().1.link_settings.is_some(), "one Link settings row under 560 px high");
    assert!(s.state().1.general.is_none(), "General access is inside it");
    // The card is at the end of the scrolling list: scroll to it like a person would, then click the row.
    scroll_down(&mut s);
    let r = s.state().1.link_settings.unwrap().center();
    click(&mut s, r);
    scroll_down(&mut s);
    let g = s.state().1.general.expect("opening it shows General access").center();
    click(&mut s, g);
    assert_eq!(
        words(&s),
        full,
        "the same choices (general {:?}, dialog {:?}, link settings {:?})",
        s.state().1.general,
        s.state().1.dialog,
        s.state().1.link_settings
    );
}

#[test]
fn s4c_expires_hint_fits_its_box_and_each_label_sits_above_its_box() {
    assert!(crate::ui::share_public::EXPIRES_HINT.chars().count() <= 8, "the hint must fit the 120 px box whole");
    let mut d = with_extras(Role::Owner, Kind::Sheet, true);
    d.public.as_mut().unwrap().now.on = true;
    d.link_settings_open = true;
    for (w, hgt) in [(1280.0, 900.0), (640.0, 900.0), (360.0, 900.0)] {
        let h = harness(d.clone(), vec2(w, hgt), &Look::LIGHT);
        let x = &h.state().1.extras;
        let dlg = h.state().1.dialog.unwrap();
        for (label, boxr, what) in [(x.expires_label, x.expires, "Expires"), (x.password_label, x.password, "Password")] {
            let (l, b) = (label.unwrap_or_else(|| panic!("{what} label at {w}")), boxr.unwrap());
            assert!(l.bottom() <= b.top(), "{what} label is above its box at {w}: {l:?} {b:?}");
            assert!((l.left() - b.left()).abs() < 4.0, "{what} label is left-aligned with its box at {w}: {l:?} {b:?}");
            assert!(b.right() <= dlg.right(), "{what} box inside the window at {w}");
        }
        let (e, pl, pb) = (x.expires.unwrap(), x.password_label.unwrap(), x.password.unwrap());
        assert!(pl.left() >= e.right() || pl.top() >= e.bottom(), "the Password pair never sits on the Expires box at {w}: {e:?} {pl:?}");
        assert!(pb.right() <= dlg.right() + 0.5, "Password box inside the window at {w}");
    }
}

#[test]
fn s4c_a_read_only_window_shows_general_access_as_plain_text_with_no_menu() {
    for (w, hgt) in [(1280.0, 800.0), (900.0, 480.0)] {
        let mut d = five(Role::Viewer);
        d.link = Some(Role::Viewer);
        d.link_start = Some(Role::Viewer);
        d.link_settings_open = true;
        let mut h = harness(d, vec2(w, hgt), &Look::LIGHT);
        assert!(h.state().1.general.is_none(), "no General access menu for a viewer at {w}x{hgt}");
        assert!(h.query_by_label("General access").is_none());
        if let Some(r) = h.state().1.link_settings {
            click(&mut h, r.center());
            assert!(h.state().1.general.is_none() && h.state().1.general_options.is_empty());
        }
    }
    let h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    assert!(h.state().1.general.is_some(), "the owner still has the menu");
}

#[test]
fn s4c_the_public_address_and_its_copy_button_wrap_when_narrow_and_sit_side_by_side_when_wide() {
    let mut d = with_extras(Role::Owner, Kind::Sheet, true);
    d.public.as_mut().unwrap().now.on = true;
    d.link_settings_open = true;
    let h = harness(d.clone(), vec2(360.0, 900.0), &Look::LIGHT);
    let (a, c) = (h.state().1.extras.address.unwrap(), h.state().1.extras.copy_public.unwrap());
    assert!(c.top() >= a.bottom() - 0.5, "narrow: Copy public link wraps under the address ({a:?} {c:?})");
    assert!(c.right() <= h.state().1.dialog.unwrap().right(), "and stays inside the window");
    let h = harness(d, vec2(1280.0, 900.0), &Look::LIGHT);
    let (a, c) = (h.state().1.extras.address.unwrap(), h.state().1.extras.copy_public.unwrap());
    assert!(c.left() >= a.right() && c.top() < a.bottom(), "wide: beside the address ({a:?} {c:?})");
}

#[test]
fn people_signed_in_here_wraps_on_a_narrow_window_and_is_never_cut() {
    let h = harness(five(Role::Owner), vec2(360.0, 900.0), &Look::LIGHT);
    let r = h.get_by_label("People signed in here").rect();
    assert!(r.height() > crate::current::text::BODY * 1.6, "wrapped onto two lines, not cut: {r:?}");
}

/// Card 430: "Copied" only when the clipboard took it; the link to copy by hand when it did not.
#[test]
fn copy_link_says_copied_only_when_it_is() {
    use crate::copy_out::answer;
    let mut h = harness(five(Role::Owner), vec2(1280.0, 800.0), &Look::LIGHT);
    h.get_by_label("Copy link (needs sign-in)").click();
    h.run_steps(3);
    assert!(h.query_by_label("Copied").is_none(), "not before the clipboard answered");
    answer(&h.ctx, "link", false);
    h.run_steps(3);
    assert!(h.query_by_label("Copied").is_none() && h.query_by_label_contains("Couldn't copy here").is_some());
    answer(&h.ctx, "link", true);
    h.run_steps(3);
    assert!(h.query_by_label("Copied").is_some() && h.query_by_label_contains("Couldn't copy here").is_none());
    h.run_steps(16);
    assert!(h.query_by_label("Copied").is_none(), "gone after a few seconds");
}

#[test]
fn copy_public_link_says_what_became_of_it() {
    use crate::copy_out::answer;
    let mut d = with_extras(Role::Owner, Kind::Slides, true);
    d.public.as_mut().unwrap().now.on = true;
    let mut h = harness(d, vec2(1280.0, 900.0), &Look::LIGHT);
    answer(&h.ctx, "public link", false);
    h.run_steps(3);
    assert!(h.query_by_label("Copied").is_none() && h.query_by_label_contains("Couldn't copy here").is_some());
    answer(&h.ctx, "public link", true);
    h.run_steps(3);
    assert!(h.query_by_label("Copied").is_some() && h.query_by_label_contains("Couldn't copy here").is_none());
    h.run_steps(16);
    assert!(h.query_by_label("Copied").is_none(), "gone after a few seconds");
}
