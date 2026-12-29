//! Card 586: the words of a copy, as accepted.
use super::*;

fn end() -> CopyEnd {
    CopyEnd { place: "Holiday 2025".into(), total: 12, copied: 12, in_photos: true, ..Default::default() }
}
fn said(c: &CopyEnd) -> (String, String, Option<String>, bool) {
    let b = copy_end_words(c);
    assert_eq!(b.warn, b.close, "what went wrong stays until it is closed");
    (b.title, b.detail.unwrap_or_default(), b.action, b.warn)
}
fn is(c: &CopyEnd, title: &str, detail: &str, action: Option<&str>, warn: bool) {
    assert_eq!(said(c), (title.to_string(), detail.to_string(), action.map(str::to_string), warn));
}
const NOT: &str = "You can't copy this one: you can only look at it, or it is no longer shared with you.";
const OPEN: Option<&str> = Some(OPEN_FOLDER);

#[test]
fn a_copy_on_its_way() {
    let c = CopyRun { place: "Holiday 2025".into(), total: 12, done: 4, ..Default::default() };
    let b = copy_run_words(&c, "Photos");
    assert_eq!((b.title.as_str(), b.detail.as_deref()), ("Copying 4 of 12 to Holiday 2025", Some("You can keep using Photos.")));
    assert_eq!((b.action.as_deref(), b.progress, b.close), (Some("Cancel"), Some(4.0 / 12.0), false));
    let b = copy_run_words(&CopyRun { reloaded: true, ..c.clone() }, "Drive");
    assert_eq!(b.detail.as_deref(), Some("Still running. Reloading the page didn't stop it."));
    let b = copy_run_words(&CopyRun { reloaded: true, cancelling: true, ..c.clone() }, "Drive");
    assert_eq!((b.detail.as_deref(), b.action), (Some("Cancelling\u{2026}"), None));
    let two = copy_runs_words(&[c, CopyRun { place: "Garden".into(), total: 3, waiting: true, ..Default::default() }]);
    assert_eq!((two.title.as_str(), two.action.as_deref()), ("Copying 15 pictures", None));
    let rows: Vec<_> = two.rows.iter().map(|r| (r.label.as_str(), r.status.as_str())).collect();
    assert_eq!(rows, [("12 pictures to Holiday 2025", "4 of 12"), ("3 pictures to Garden", "Waiting to copy")]);
    // What it waits for may be a big move too.
    assert_eq!(two.detail.as_deref(), Some("The next one starts when another move or copy ends."));
    let b = copy_run_words(&CopyRun { total: 3, waiting: true, ..Default::default() }, "Photos");
    assert_eq!(b.detail.as_deref(), Some("Waiting to copy. Another move or copy is running."));
}

#[test]
fn a_copy_that_went_well() {
    is(&end(), "12 pictures copied to Holiday 2025", "", OPEN, false);
    is(&CopyEnd { total: 1, copied: 1, ..end() }, "1 picture copied to Holiday 2025", "", OPEN, false);
    let drive = CopyEnd { in_photos: false, ..end() };
    is(&drive, "12 pictures copied to Holiday 2025", "Photos doesn't show this folder. The pictures are in Drive.", OPEN, false);
}

#[test]
fn what_was_left_out_and_why() {
    let c = CopyEnd { left_out: 1, ..end() };
    is(&c, "12 pictures copied to Holiday 2025", "1 left out: from a shared album, only to look at.", OPEN, true);
    let c = CopyEnd { maybe_left_out: true, ..end() };
    is(&c, "12 pictures copied to Holiday 2025", "Pictures from a shared album, only to look at, may have been left out.", OPEN, true);
    let c = CopyEnd { copied: 10, locked: 2, ..end() };
    is(&c, "10 pictures copied to Holiday 2025", "2 left out: in your Locked folder.", OPEN, true);
    let refused = |n: usize| (0..n).map(|i| (format!("p{i}.jpg"), NOT.to_string())).collect::<Vec<_>>();
    let c = CopyEnd { copied: 9, refused: refused(3), ..end() };
    is(&c, "9 pictures copied to Holiday 2025", "3 couldn't be copied: no longer shared with you, or only to look at.", OPEN, true);
    assert_eq!(copy_end_words(&c).refused[2], ("p2.jpg".to_string(), "You can't copy it".to_string()));
    let c = CopyEnd { copied: 0, refused: refused(12), ..end() };
    is(&c, "Nothing was copied", "These pictures are no longer shared with you, or only to look at.", None, true);
    // The names aren't known after a reload: the number still is, and no line is empty.
    let c = CopyEnd { copied: 11, refused: vec![(String::new(), "It couldn't be read, so it wasn't copied. Try again.".into())], ..end() };
    is(&c, "11 pictures copied to Holiday 2025", "1 couldn't be copied.", OPEN, true);
    assert!(copy_end_words(&c).refused.is_empty());
}

#[test]
fn what_is_there_already() {
    let c = CopyEnd { copied: 9, there: 3, ..end() };
    is(&c, "9 pictures copied to Holiday 2025", "3 are already there. Skip them or copy them anyway?", Some(CHOOSE), true);
    let all = CopyEnd { copied: 0, there: 12, ..end() };
    is(&all, "All 12 are already in Holiday 2025", "Skip them or copy them anyway?", Some(CHOOSE), true);
    let one = CopyEnd { copied: 0, there: 1, total: 1, ..end() };
    is(&one, "This picture is already in Holiday 2025", "Skip it or copy it anyway?", Some(CHOOSE), true);
    let ask = |c: &CopyEnd| copy_question_words(c);
    let line = "9 pictures were copied. Copy anyway adds these a second time; nothing is replaced.";
    assert_eq!(ask(&c), ("3 of these are already in Holiday 2025".into(), line.into(), "Skip them"));
    let line = "Nothing has been copied. Copy anyway adds these a second time; nothing is replaced.";
    assert_eq!(ask(&all), ("All 12 are already in Holiday 2025".into(), line.into(), "Skip them"));
    let line = "Copy anyway adds it a second time; nothing is replaced.";
    assert_eq!(ask(&one), ("This picture is already in Holiday 2025".into(), line.into(), "Skip it"));
    // Skipped, with what was refused in the same copy.
    let c = CopyEnd { copied: 7, skipped: 3, refused: vec![("a.jpg".into(), NOT.into()), ("b.jpg".into(), NOT.into())], ..end() };
    is(&c, "7 pictures copied to Holiday 2025", "3 were already there and were skipped. 2 couldn't be copied.", OPEN, true);
    is(&CopyEnd { copied: 0, skipped: 12, ..end() }, "Nothing was copied", "12 were already there and were skipped.", OPEN, false);
}

#[test]
fn a_copy_that_stopped() {
    let cut = CopyEnd { cancelled: true, copied: 4, there: 2, ..end() };
    is(&cut, "Cancelled", "4 pictures are in Holiday 2025. 8 weren't copied.", OPEN, false);
    is(&CopyEnd { copied: 0, ..cut }, "Cancelled", "Nothing was copied.", None, false);
    let stop = |copied, stop| CopyEnd { copied, stop: Some(stop), ..end() };
    let room = CopyStop::NoRoom(5_200_000_000, 1_100_000_000);
    is(&stop(0, room), "Nothing was copied", "There isn't enough free space. It needs 5.2 GB and 1.1 GB is free.", None, true);
    let full = format!("5 weren't copied: there isn't enough free space. {AGAIN}");
    is(&stop(7, CopyStop::DiskFull), "7 pictures copied to Holiday 2025", &full, OPEN, true);
    let gone = "The folder Holiday 2025 is gone, or no longer yours to change. 7 copies were already in it; 5 weren't copied.";
    is(&stop(7, CopyStop::FolderGone), "Copying stopped", gone, None, true);
    let unsure = format!("Then it stopped: the server couldn't check what you may copy. 5 weren't copied. {AGAIN}");
    is(&stop(7, CopyStop::Unsure), "7 pictures copied to Holiday 2025", &unsure, OPEN, true);
    // It goes on by itself: never also "copy them all again".
    let goes_on = "Starbase couldn't save that it stopped. The rest is copied the next time Starbase starts, unless you close this.";
    is(&stop(0, CopyStop::Stalled), "Copying stopped", goes_on, None, true);
    is(&stop(7, CopyStop::Stalled), "7 pictures copied to Holiday 2025", &format!("Then it stopped. {goes_on}"), OPEN, true);
    is(&stop(0, CopyStop::Other("Try later.".into())), "Nothing was copied", "Try later.", None, true);
}

/// A second job's bar stands on the first one's, and what is said above job bars stands on both.
#[test]
fn two_bars_never_cover_each_other() {
    use egui_kittest::kittest::Queryable;
    type Seen = (Vec<egui::Rect>, usize);
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 700.0)).build_ui_state(
        |ui, seen: &mut Seen| {
            let at = egui::pos2(300.0, 676.0);
            let below = copy_end_words(&CopyEnd { copied: 9, left_out: 1, ..end() });
            let above = copy_end_words(&CopyEnd { copied: 9, there: 3, ..end() });
            let a = super::super::job_bar(ui.ctx(), at, 460.0, &below);
            let b = super::super::job_bar_above(ui.ctx(), "copy", at, 460.0, &above);
            seen.0 = vec![a.bar.unwrap(), b.bar.unwrap()];
            seen.1 += usize::from(b.closed);
            assert!(!a.closed && !b.action_clicked);
        },
        (vec![], 0),
    );
    h.ctx.set_fonts(egui::FontDefinitions::default());
    h.run_steps(4);
    let [a, b] = h.state().0[..] else { panic!() };
    assert!(b.max.y < a.min.y && b.min.y > 0.0, "{a:?} {b:?}");
    assert_eq!(super::super::job_bar::job_bar_top(&h.ctx), Some(b.min.y));
    let x = h.get_all_by_label("\u{00D7}").map(|n| n.rect()).find(|r| b.contains_rect(*r)).expect("a close button in the bar");
    h.hover_at(x.center());
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: x.center(), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    assert_eq!(h.state().1, 1, "one click closes it once");
}
