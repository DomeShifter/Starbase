//! Card 510: Settings > Backups in the real Settings window, on the real server's answers (copied from a test
//! server: `GET api/backup`, `GET api/backup/list`, the refusal of a damaged folder).

use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use serde_json::{Value as Json, json};

use super::super::Backups;
use super::{Act, View};
use crate::{house, theme};

pub(super) const DAMAGED: &str =
    "The backup folder is damaged: files Starbase needs to open it were deleted outside Starbase. These backups can't be opened any more.";

pub(super) fn settings() -> Json {
    json!({"among_files":null,"enabled":true,"folders":[],"hour":3,
        "last":{"folders":[],"message":"Backed up 32 files (2 KB new)","ok":true,"when":"2026-12-23T10:53:12.797766802Z","why":"now"},
        "last_ok":"2026-12-23T10:53:12.797766802Z","on":false,"running":false,"set_up":true,"suggest":"","timezone":"Etc/UTC",
        "to":"/backups/one","version":"f5680dd079b7a45f"})
}

fn list() -> Vec<Json> {
    vec![
        json!({"damaged":null,"files":32,"id":"f90e8ce3","label":"2026-12-23 10.53","short":"f90e8ce3","size":"670 KB","time":"2026-12-23T10:53:12.734490675Z"}),
        json!({"damaged":null,"files":32,"id":"8703fcef","label":"2026-12-23 10.53","short":"8703fcef","size":"670 KB","time":"2026-12-23T10:53:10.661767746Z"}),
    ]
}

/// What the tests hold: the tab's own state, and what the clicks asked for.
#[derive(Default)]
pub(super) struct Tab {
    pub(super) b: Backups,
    pub(super) busy: bool,
    pub(super) error: Option<String>,
    pub(super) done: Option<String>,
    pub(super) acts: Vec<Act>,
    /// The bodies the window's Save sent.
    pub(super) sent: Vec<Json>,
    pub(super) dark: bool,
}

/// The tab in the shared Settings window, 1200 x 800, after these answers arrived in the real order.
pub(super) fn tab(answer: Json, kept: Option<Vec<Json>>) -> Harness<'static, Tab> {
    let mut t = Tab::default();
    t.b.take_settings(answer);
    t.b.list = kept;
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_ui_state(
        |ui, t: &mut Tab| {
            let ctx = ui.ctx().clone();
            // The "▾" of a drop-down is in the app's own fonts only.
            ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            theme::sync_dark(&ctx, t.dark);
            let out = starbase_design::ui::settings_window(&ctx, theme::look(), "starbase_settings", true, |ui| {
                house::form_style(ui);
                let view = View { busy: t.busy, auth: true, me: "ada", error: t.error.as_deref(), done: t.done.as_deref() };
                let room = ui.available_height();
                t.b.tab_ui(ui, room, &view)
            });
            if out.act.save {
                t.sent.extend(t.b.window_save());
            }
            if out.inner.set_up {
                t.sent.extend(t.b.first_set_up());
            }
            t.acts.push(out.inner);
        },
        t,
    );
    h.run_steps(3);
    h
}

/// The words really painted (a cut line paints its "…" instead of the rest), each with whether it was cut
/// and whether all of it is inside what may be seen.
fn painted(h: &Harness<'static, Tab>) -> Vec<(String, bool, bool)> {
    fn walk(clip: egui::Rect, s: &egui::Shape, out: &mut Vec<(String, bool, bool)>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(clip, s, out)),
            egui::Shape::Text(t) => {
                out.push((t.galley.job.text.clone(), t.galley.elided, clip.expand(1.0).contains_rect(t.galley.rect.translate(t.pos.to_vec2()))))
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| walk(c.clip_rect, &c.shape, &mut out));
    out
}

/// Puts `text` in the folder box (the tab's only text box) in place of what is there.
pub(super) fn type_folder(h: &mut Harness<'static, Tab>, text: &str) {
    let role = egui::accesskit::Role::TextInput;
    h.get_by_role(role).click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.get_by_role(role).type_text(text);
    h.run_steps(2);
}

#[test]
fn s510_the_tab_has_one_save_and_one_way_out() {
    let mut h = tab(settings(), Some(list()));
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Save").count(), 1, "the window's Save only");
    assert_eq!(h.query_all_by_label("Cancel").count(), 1, "the window's Cancel only");
    assert_eq!(h.query_all_by_label("Close").count(), 0);
    assert_eq!(h.query_all_by_label("Back up now").count(), 1);
}

#[test]
fn s510_the_windows_save_sends_the_backup_settings() {
    let mut h = tab(settings(), Some(list()));
    type_folder(&mut h, "/backups/two");
    assert_eq!(h.state().b.to, "/backups/two", "positive control: it was typed");
    let save = h.get_all_by_label("Save").last().expect("the window's Save");
    save.click();
    h.run_steps(2);
    assert_eq!(h.state().sent, [json!({ "to": "/backups/two", "on": false, "hour": 3 })]);
}

#[test]
fn s510_the_whole_delete_question_is_drawn_light_and_dark() {
    for dark in [false, true] {
        for one in [false, true] {
            let mut h = tab(settings(), Some(list()[..if one { 1 } else { 2 }].to_vec()));
            h.state_mut().dark = dark;
            h.state_mut().b.delete_ask = Some("f90e8ce3".into());
            h.state_mut().b.frees = Some(("f90e8ce3".into(), "211 bytes".into()));
            h.run_steps(2);
            // It scrolls into view by itself.
            h.run_steps(20);
            let seen = painted(&h);
            let safe = seen.iter().find(|(w, ..)| w.contains("This can't be undone.")).expect("the question's second line");
            assert!(!safe.1, "dark {dark}, only one {one}: the line is cut off");
            assert!(safe.2, "dark {dark}, only one {one}: part of the line is outside the tab");
            assert_eq!(safe.0.starts_with("This is your only backup."), one);
            let question = seen.iter().find(|(w, ..)| w.starts_with("Delete the backup from")).expect("the question");
            assert!(!question.1 && question.2, "dark {dark}: the question is cut off");
        }
    }
}

#[test]
fn s510_a_damaged_folder_says_so_and_not_that_it_is_loading() {
    let mut h = tab(settings(), None);
    assert_eq!(h.query_all_by_label("Loading…").count(), 1, "positive control: loading until the answer");
    h.state_mut().b.list_failed(DAMAGED.into());
    h.state_mut().b.people_failed(DAMAGED.into());
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("Loading…").count(), 0, "the list was answered");
    assert_eq!(h.query_all_by_label(DAMAGED).count(), 1);
    assert_eq!(h.query_all_by_label("Start new backups here").count(), 1);
    assert_eq!(h.query_all_by_label("Try again").count(), 0, "asking again can't bring deleted files back");
    let error = painted(&h).into_iter().find(|(w, ..)| w == DAMAGED).expect("the error is drawn");
    assert!(!error.1 && error.2, "the whole error is readable: {error:?}");
    // It empties the saved folder: not while another one is typed.
    h.state_mut().b.to = "/backups/two".into();
    h.run_steps(2);
    h.get_by_label("Start new backups here").scroll_to_me();
    h.run_steps(10);
    h.get_by_label("Start new backups here").click();
    h.run_steps(2);
    assert!(!h.state().b.fresh_ask, "a changed folder waits for Save");
    h.state_mut().b.to = "/backups/one".into();
    h.run_steps(2);
    h.get_by_label("Start new backups here").scroll_to_me();
    h.run_steps(10);
    h.get_by_label("Start new backups here").click();
    h.run_steps(2);
    assert!(h.state().b.fresh_ask, "positive control: it asks");
    h.run_steps(20);
    let words = painted(&h).into_iter().find(|(w, ..)| w.starts_with("The unreadable backup files there are removed.")).expect("the question");
    assert!(!words.1 && words.2, "the whole question is in view without scrolling: {words:?}");
}

/// A list that couldn't be read for another reason (no answer in time): the error, and a way to ask again.
#[test]
fn s510_a_list_that_failed_can_be_asked_for_again() {
    let mut h = tab(settings(), None);
    h.state_mut().b.list_failed("the file server did not answer in time".into());
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("Loading…").count(), 0);
    assert_eq!(h.query_all_by_label("the file server did not answer in time").count(), 1);
    assert_eq!(h.state().b.hook_state()["shown"], "failed");
    h.get_by_label("Try again").scroll_to_me();
    h.run_steps(10);
    h.state_mut().acts.clear();
    h.get_by_label("Try again").click();
    h.run_steps(2);
    assert!(h.state().acts.iter().any(|a| a.list_again));
    h.state_mut().b.list_asked();
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Loading…").count(), 1, "asked again: loading");
    h.state_mut().b.list = Some(list());
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Restore").count(), 2, "and the list is there");
    assert_eq!(h.query_all_by_label("the file server did not answer in time").count(), 0);
}

/// The settings themselves couldn't be read: the error instead of "Loading", and a way to ask again.
#[test]
fn s510_settings_that_failed_can_be_asked_for_again() {
    let mut h = tab(settings(), None);
    h.state_mut().b.settings = None;
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Loading…").count(), 1, "positive control");
    h.state_mut().b.settings_error = Some("the file server did not answer in time".into());
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Loading…").count(), 0);
    assert_eq!(h.query_all_by_label("the file server did not answer in time").count(), 1);
    h.state_mut().acts.clear();
    h.get_by_label("Try again").click();
    h.run_steps(2);
    assert!(h.state().acts.iter().any(|a| a.again));
    h.state_mut().b.take_settings(settings());
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Backup folder").count(), 1);
    assert_eq!(h.query_all_by_label("the file server did not answer in time").count(), 0);
}

/// "Back up now" never goes to the old folder without a word: with a change not saved yet it is grey
/// and says why.
#[test]
fn s510_back_up_now_waits_for_a_changed_setting_to_be_saved() {
    let mut h = tab(settings(), Some(list()));
    h.get_by_label("Back up now").click();
    h.run_steps(2);
    assert!(h.state().acts.iter().any(|a| a.now), "positive control: nothing changed, it backs up");
    assert_eq!(h.query_all_by_label(super::SAVE_FIRST).count(), 0);
    type_folder(&mut h, "/backups/two");
    h.state_mut().acts.clear();
    h.get_by_label("Back up now").click();
    h.run_steps(2);
    assert!(h.state().acts.iter().all(|a| !a.now));
    assert_eq!(h.query_all_by_label(super::SAVE_FIRST).count(), 1);
    // Put back by hand: nothing waits any more.
    type_folder(&mut h, "/backups/one/");
    assert_eq!(h.query_all_by_label(super::SAVE_FIRST).count(), 0);
    // One at a time: grey while a backup runs.
    let mut runs = settings();
    runs["running"] = json!(true);
    h.state_mut().b.take_settings(runs);
    h.run_steps(2);
    h.state_mut().acts.clear();
    h.get_by_label("Back up now").click();
    h.run_steps(2);
    assert!(h.state().acts.iter().all(|a| !a.now));
}

/// Before the first set-up: no "Back up now"; the window's Save sends nothing, the tab's own button does, once.
/// Also while backups are switched off, as before.
#[test]
fn s510_the_first_set_up_has_its_own_button() {
    for enabled in [true, false] {
        let mut v = settings();
        (v["set_up"], v["to"], v["suggest"], v["last"], v["enabled"]) = (json!(false), json!(""), json!("/backups"), Json::Null, json!(enabled));
        let mut h = tab(v, None);
        assert_eq!(h.query_all_by_label("Back up now").count(), 0);
        assert_eq!(h.query_all_by_label("Set up backups").count(), 1);
        assert_eq!(h.query_all_by_label(super::NOT_SET_UP).count(), 1);
        type_folder(&mut h, "/backups/two");
        h.get_by_label("Save").click();
        h.run_steps(2);
        assert_eq!(h.state().sent, Vec::<Json>::new(), "Save sets nothing up");
        for _ in 0..2 {
            h.get_by_label("Set up backups").click();
            h.run_steps(2);
        }
        assert_eq!(h.state().sent, [json!({ "to": "/backups/two", "on": true, "hour": 3 })]);
        h.state_mut().busy = true;
        h.state_mut().b.sent = None;
        h.run_steps(2);
        h.get_by_label("Set up backups").click();
        h.run_steps(2);
        assert_eq!(h.state().sent.len(), 1, "one request at a time");
    }
}

/// While the server hasn't answered, the tab says so and a second Save sends nothing.
#[test]
fn s510_a_second_save_waits_for_the_first_ones_answer() {
    let mut h = tab(settings(), Some(list()));
    type_folder(&mut h, "/backups/two");
    assert_eq!(h.query_all_by_label(super::SAVING).count(), 0);
    for _ in 0..2 {
        h.get_all_by_label("Save").last().expect("the window's Save").click();
        h.run_steps(2);
        assert_eq!(h.state().sent.len(), 1);
        assert_eq!(h.query_all_by_label(super::SAVING).count(), 1);
    }
    h.state_mut().b.saved();
    h.run_steps(2);
    assert_eq!(h.query_all_by_label(super::SAVING).count(), 0);
}

/// Set up already: no set-up button.
#[test]
fn s510_no_set_up_button_once_backups_are_set_up() {
    let h = tab(settings(), Some(list()));
    assert_eq!(h.query_all_by_label("Set up backups").count(), 0);
}

/// Backups switched off: no "Back up now".
#[test]
fn s510_no_back_up_now_while_backups_are_off() {
    let mut v = settings();
    v["enabled"] = json!(false);
    let h = tab(v, Some(list()));
    assert_eq!(h.query_all_by_label("Back up now").count(), 0);
}

/// Card 692: a backup folder that is lost with the container is said under the folder.
#[test]
fn c692_a_backup_folder_that_wont_last_is_said_in_the_tab() {
    let said = "Backups in /backups/one won't last.";
    assert_eq!(tab(settings(), Some(list())).query_all_by_label(said).count(), 0, "control");
    let mut v = settings();
    v["wont_last"] = json!(said);
    assert_eq!(tab(v, Some(list())).query_all_by_label(said).count(), 1);
}

/// Card 704: Drive's line has a button that opens this page.
#[test]
fn stopped_backups_read_as_they_do_in_drive() {
    let mut v = settings();
    v["notice"] = json!({"last_ok": 1_797_163_200, "never": false, "reason": "The backup disk is full."});
    v["last_ok"] = json!("2026-12-13T12:00:00Z");
    let said = crate::home::backup_notice::sentence(&v).unwrap();
    assert!(said.starts_with("Backups stopped.") && said.ends_with("The backup disk is full."), "control: {said}");
    let h = tab(v.clone(), Some(list()));
    assert!(h.query_by_label(&said).is_some(), "{said}");
    assert!(h.query_by_label_contains("Last good backup:").is_none(), "its day is in the words already");
    assert!(h.query_by_label_contains("Last backup:").is_none(), "good and stopped at once");
    // Drive goes on saying it until one is good, so this page does too.
    v["running"] = json!(true);
    let h = tab(v, Some(list()));
    let stopped = h.query_by_label(&said).expect("the same while the next one runs");
    assert!(stopped.rect().bottom() <= h.get_by_label("Backing up now\u{2026}").rect().top());
}

/// The last one that ended was good, the next was cut off: only days later does Drive say so.
#[test]
fn a_backup_cut_off_is_told_with_the_last_good_one_under_it() {
    let mut v = settings();
    // The day as Drive says it: 23 December 2026, 10:53 in UTC.
    let drive = json!({"notice": {"last_ok": 1_798_023_192, "never": false, "reason": ""}});
    let drive = crate::home::backup_notice::sentence(&drive).unwrap();
    let day = drive.strip_prefix("Backups stopped. The last good one is from ").and_then(|w| w.strip_suffix(". ")).expect("a day");
    let good = &format!("Last good backup: {day}");
    let h = tab(v.clone(), Some(list()));
    assert!(h.query_by_label_contains("Last backup: 2026-12-23 10:53 UTC").is_some(), "control: all is well");
    assert!(h.query_by_label(good).is_none());
    v["cut_off"] = json!(true);
    let h = tab(v.clone(), Some(list()));
    let cut = h.query_by_label("The last backup was cut off: the server stopped during it.").expect("the warning");
    assert!(cut.rect().bottom() <= h.get_by_label(good).rect().top());
    assert!(h.query_by_label_contains("Last backup:").is_none());
    // The next one goes on: how the one before went no longer matters.
    v["running"] = json!(true);
    let h = tab(v, Some(list()));
    assert!(h.query_by_label("Backing up now\u{2026}").is_some());
    assert!(h.query_by_label_contains("was cut off").is_none());
}

#[test]
fn a_backup_that_runs_for_days_is_told_as_that() {
    let mut v = settings();
    v["running"] = json!(true);
    v["notice"] = json!({"last_ok": null, "never": true, "running": 1_797_163_200});
    v["last_ok"] = Json::Null;
    let h = tab(v, Some(list()));
    assert!(h.query_by_label_contains("The first backup is still running, since ").is_some());
    assert!(h.query_by_label("Backing up now\u{2026}").is_some());
    assert!(h.query_by_label_contains("Last good backup").is_none(), "there is none");
}

/// Without this the page asks for a first set-up, and the old settings are still there.
#[test]
fn settings_that_cant_be_read_are_not_taken_for_none() {
    let mut v = settings();
    (v["set_up"], v["last"], v["last_ok"]) = (json!(false), Json::Null, Json::Null);
    let h = tab(v.clone(), None);
    assert!(h.query_by_label(super::NOT_SET_UP).is_some(), "control: nothing set up");
    v["notice"] = json!({"last_ok": null, "never": false, "reason": "Starbase can't read its backup settings."});
    let h = tab(v, None);
    assert!(h.query_by_label("Backups stopped. Starbase can't read its backup settings.").is_some());
    assert!(h.query_by_label(super::NOT_SET_UP).is_none());
}

/// The colour of the words that begin with `start`, and of what is painted behind them.
fn ink_and_paper(h: &Harness<'static, Tab>, start: &str) -> (egui::Color32, egui::Color32) {
    fn flat<'a>(s: &'a egui::Shape, out: &mut Vec<&'a egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
            s => out.push(s),
        }
    }
    let mut all = Vec::new();
    h.output().shapes.iter().for_each(|c| flat(&c.shape, &mut all));
    let words = |s: &egui::Shape| match s {
        egui::Shape::Text(t) if t.galley.job.text.starts_with(start) => {
            let ink = t.override_text_color.unwrap_or(t.galley.job.sections[0].format.color);
            Some((ink, t.pos + t.galley.rect.center().to_vec2()))
        }
        _ => None,
    };
    let (i, (ink, at)) = all.iter().enumerate().find_map(|(i, s)| Some((i, words(s)?))).expect("the words are painted");
    let paper = all[..i].iter().rev().find_map(|s| match s {
        egui::Shape::Rect(r) if r.fill.a() == 255 && r.rect.contains(at) => Some(r.fill),
        _ => None,
    });
    (ink, paper.expect("something behind the words"))
}

#[test]
fn how_the_last_backup_went_can_be_read_in_both_looks() {
    let hex = |c: egui::Color32| u32::from_be_bytes([0, c.r(), c.g(), c.b()]);
    let mut stopped = settings();
    stopped["cut_off"] = json!(true);
    for (v, starts) in [(settings(), &["Last backup:"][..]), (stopped, &["The last backup was cut off", "Last good backup:"][..])] {
        for dark in [false, true] {
            let mut h = tab(v.clone(), Some(list()));
            h.state_mut().dark = dark;
            h.run_steps(3);
            for start in starts {
                let (ink, paper) = ink_and_paper(&h, start);
                assert_eq!(hex(paper) < 0x80_0000, dark, "control: {start} stands on {paper:?}");
                let ratio = starbase_design::contrast(hex(ink), hex(paper));
                assert!(ratio >= 4.5, "{start} dark={dark}: {ratio}");
            }
        }
    }
}

/// The words over the choice of who gets ann's files.
const GIVE_TO: &str = "The account ann was made after this backup. Give the files to:";

fn click(h: &mut Harness<'static, Tab>, label: &str) {
    h.get_by_label(label).scroll_to_me();
    h.run_steps(10);
    h.state_mut().acts.clear();
    h.get_by_label(label).click();
    h.run_steps(20);
}

/// ann's files are chosen, and Restore was clicked once for a backup; `choose` is what the server says about it.
fn anns_restore(choose: Json) -> Harness<'static, Tab> {
    let mut b = list()[0].clone();
    b["choose"] = choose;
    let mut h = tab(settings(), Some(vec![b]));
    h.state_mut().b.people = vec![json!({"name": "ann", "account": true, "drive": null})];
    h.state_mut().b.whose = 1;
    h.run_steps(2);
    click(&mut h, "Restore");
    h
}

/// The account is newer than the backup: the owner says who gets the files before anything is asked of the server.
#[test]
fn a_restore_waits_for_who_gets_the_files() {
    let radio = egui::accesskit::Role::RadioButton;
    for to in ["ann", "Me"] {
        let mut h = anns_restore(json!(["ann"]));
        assert_eq!(h.query_all_by_label(GIVE_TO).count(), 1, "it asks");
        assert_eq!(h.query_all_by_label("If that is somebody else, choose Me.").count(), 1, "and says when not to give them away");
        for name in ["ann", "Me"] {
            let on = format!("{:?}", h.get_by_role_and_label(radio, name).accesskit_node().toggled());
            assert_eq!(on, "Some(False)", "{name}: nothing is marked beforehand");
        }
        let words = painted(&h).into_iter().find(|(w, ..)| w == GIVE_TO).expect("drawn");
        assert!(!words.1 && words.2, "the whole question is in view: {words:?}");
        click(&mut h, "Restore");
        assert!(h.state().acts.iter().all(|a| a.restore.is_none()), "nothing chosen yet");
        h.get_by_role_and_label(radio, to).click();
        h.run_steps(2);
        click(&mut h, "Click again to restore");
        let sent = h.state().acts.iter().find_map(|a| a.restore.clone()).expect("chosen, so it goes on");
        let who = if to == "Me" { "ada" } else { to };
        assert_eq!(sent, ("f90e8ce3".into(), Some("ann".into()), Some(who.into())), "{to}: the choice goes along");
    }
    // Nothing to choose, or an older server that doesn't say: the second click restores.
    for none in [json!([]), json!(["bob"]), Json::Null] {
        let mut h = anns_restore(none);
        assert_eq!(h.query_all_by_label(GIVE_TO).count(), 0);
        click(&mut h, "Click again to restore");
        let sent = h.state().acts.iter().find_map(|a| a.restore.clone()).expect("it goes on");
        assert_eq!(sent, ("f90e8ce3".into(), Some("ann".into()), None));
    }
}

/// A choice made for one person's files doesn't stand for another's.
#[test]
fn who_gets_the_files_is_asked_for_each_person() {
    let mut h = anns_restore(json!(["ann", "bob"]));
    h.state_mut().b.people.push(json!({"name": "bob", "account": true, "drive": null}));
    h.get_by_role_and_label(egui::accesskit::Role::RadioButton, "ann").click();
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Click again to restore").count(), 1, "chosen");
    h.state_mut().b.whose = 2;
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("Click again to restore").count(), 0, "bob's: not chosen yet");
    assert_eq!(h.query_all_by_label("The account bob was made after this backup. Give the files to:").count(), 1);
}
