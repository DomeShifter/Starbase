//! Card 319 S10: Exact copies on the v3 answer (S9 server): a tick per column, Keep/Bin words, the
//! stack line, columns that wrap, a live tally, and the Keep / Undo words. The pages are shaped like
//! the server's real reply (`photos[].v3` + the group's `stamp`, routes.rs): every copy is one
//! column of one version; the first is the best copy, the others are binned by default.
//! Every check is by label or id. The Bin tick means Bin (card 259, as Look-alikes): the bin list
//! sent is exactly the ticked columns' files.
use super::{ALL, tests::base};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value as Json, json};

pub(super) type H = egui_kittest::Harness<'static, super::super::PhotoMode>;

/// The server's v3 part for copy `i` of a group whose best copy is `e0`.
fn v3(i: usize, default: &str) -> Json {
    json!({"version": 0, "version_best": "e0", "default": default, "default_reason": if i == 0 { "best" } else { "lesser" },
        "hard": null, "mine": true, "has": {"date": false, "place": false, "camera": false}})
}

/// One Exact group of `folders.len()` copies (IMG_1.jpg in the first folder, ...). `edit(i, photo)` may change a copy.
pub(super) fn page_at(offset: usize, folders: &[&str], edit: impl Fn(usize, &mut Json)) -> Json {
    let photos: Vec<Json> = folders
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut p = json!({"id": format!("e{i}"), "name": format!("IMG_{}.jpg", i + 1), "size": 1000 + i, "where": f, "can_bin": true,
                "pixels": [4000, 3000], "best": i == 0, "reason": if i == 0 { "Oldest file" } else { "Same file" }, "why_not": null,
                "ticked": i > 0, "v3": v3(i, if i == 0 { "keep" } else { "bin" })});
            edit(i, &mut p);
            p
        })
        .collect();
    let g = json!({"key": "ek1", "wasted": 1000 * (folders.len() as u64 - 1), "stamp": "stamp-1", "photos": photos});
    json!({"enabled": true, "wasted": 1000 * (folders.len() as u64 - 1), "offset": offset, "hidden_offset": 0, "total": 1, "groups": [g], "hidden": []})
}

pub(super) fn page(r: &Json) -> H {
    let mut p = base(0);
    p.dups.take(ALL, r);
    let mut h = super::tests::harness(p);
    h.run_steps(3);
    h
}

pub(super) fn letters(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("F{}", (b'A' + i as u8) as char)).collect()
}

pub(super) fn nine() -> Json {
    let l = letters(9);
    page_at(0, &l.iter().map(String::as_str).collect::<Vec<_>>(), |_, _| {})
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn ids(list: &[&str]) -> Vec<String> {
    sorted(list.iter().map(|s| s.to_string()).collect())
}

/// The v3 Keep body the page would send now.
fn body(h: &H) -> Json {
    h.state().dups.exact[0].v3_keep_body().expect("a v3 Keep body")
}

fn list(b: &Json, k: &str) -> Vec<String> {
    sorted(b[k].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_string()).collect())
}

pub(super) fn tick(h: &mut H, label: &str) {
    h.get_by_label_contains(label).click();
    h.run_steps(3);
}

/// A tick per column, the Keep/Bin words, the live tally and the Keep button agree (rule 16).
#[test]
fn kittest_v3_exact_a_tick_per_column_words_and_live_tally() {
    let mut h = page(&page_at(0, &["FA", "FB", "FC"], |_, _| {}));
    for (name, folder) in [("IMG_1.jpg", "FA"), ("IMG_2.jpg", "FB"), ("IMG_3.jpg", "FC")] {
        assert!(h.query_by_label(&format!("Bin this copy (1 file): {name} in {folder}")).is_some(), "a tick on {name}, the best copy too");
    }
    assert!(h.query_by_label("Keep · 1 file").is_some(), "the best copy's verdict (was 'Will be kept')");
    assert_eq!(h.query_all_by_label("Bin · 1 file").count(), 2, "the others say Bin");
    assert!(h.query_by_label("Will be kept").is_none() && h.query_by_label("Keep best, bin 2").is_none(), "old words are gone");
    assert!(h.query_by_label("Keep 1 file").is_some() && h.query_by_label("Bin 2 files").is_some() && h.query_by_label("= 3 files").is_some());
    assert!(h.query_by_label("Keep 1 file, bin 2").is_some(), "the button follows the ticks");
    assert!(h.query_by_label("Same file · 2 files").is_some(), "the chip counts files");
    // Untick IMG_3: the tally, the button and the chip follow at once.
    tick(&mut h, "Bin this copy (1 file): IMG_3.jpg in FC");
    assert!(h.query_by_label("Keep 2 files").is_some() && h.query_by_label("Bin 1 file").is_some() && h.query_by_label("= 3 files").is_some());
    assert!(h.query_by_label("Keep 2 files, bin 1").is_some());
    assert!(h.query_by_label("Same file · 1 file").is_some());
    // Tick the best copy too: the last kept column greys, and the numbers still add up.
    tick(&mut h, "Bin this copy (1 file): IMG_1.jpg in FA");
    assert!(h.query_by_label("Keep 1 file, bin 2").is_some());
    assert!(h.get_by_label("Bin this copy (1 file): IMG_3.jpg in FC").accesskit_node().is_disabled(), "the last kept column is greyed");
}

/// The data rule: the bin list sent is exactly the ticked columns' files; `chosen` is what moved away from the server's default.
#[test]
fn kittest_v3_exact_the_bin_list_sent_is_exactly_the_ticked_files() {
    let mut h = page(&page_at(200, &["FA", "FB", "FC", "FD"], |_, _| {}));
    let b = body(&h);
    assert_eq!(list(&b, "bin"), ids(&["e1", "e2", "e3"]));
    assert!(list(&b, "chosen").is_empty(), "nothing overridden");
    assert_eq!(b["exact"], json!({"key": "ek1", "stamp": "stamp-1", "offset": 200, "hidden_offset": 0}), "the page the stamp is for");
    assert!(b.get("lookalike").is_none() && b.get("keep").is_none(), "the Exact body shape: {b}");
    tick(&mut h, "Bin this copy (1 file): IMG_2.jpg in FB");
    tick(&mut h, "Bin this copy (1 file): IMG_1.jpg in FA");
    let b = body(&h);
    assert_eq!(list(&b, "bin"), ids(&["e0", "e2", "e3"]), "ticked = sent, and only those");
    assert_eq!(list(&b, "chosen"), ids(&["e0", "e1"]), "both moved away from their defaults");
    // Every id sent is a ticked column's file, and every ticked column is sent.
    let g = &h.state().dups.exact[0];
    let ticked: Vec<String> = g.pics.iter().filter(|p| p.ticked).map(|p| p.pic.id.clone()).collect();
    assert_eq!(list(&b, "bin"), sorted(ticked));
}

/// U2: Ben's copy is Hard (never mine to bin): no tick, never in the bin list, kept in the tally, even when forced.
#[test]
fn kittest_v3_exact_bens_copy_is_never_offered_or_sent() {
    let mut h = page(&page_at(0, &["FA", "FB", "FC"], |i, p| {
        if i == 2 {
            p["can_bin"] = false.into();
            p["why_not"] = "Not yours".into();
            p["v3"]["default"] = "hard".into();
            p["v3"]["hard"] = "not_mine".into();
            p["v3"]["mine"] = false.into();
        }
    }));
    assert!(h.query_by_label_contains("Bin this copy (1 file): IMG_3.jpg").is_none(), "no tick on Ben's copy");
    assert_eq!(h.query_all_by_label("Keep · 1 file").count(), 2, "the best copy and Ben's copy read Keep");
    assert!(h.query_by_label("Keep 2 files, bin 1").is_some(), "Ben's copy is counted as kept");
    assert_eq!(list(&body(&h), "bin"), ids(&["e1"]));
    // Even a forced tick never reaches the bin list, the tally or the button.
    std::rc::Rc::make_mut(&mut h.state_mut().dups.exact)[0].pics[2].ticked = true;
    h.run_steps(3);
    assert_eq!(list(&body(&h), "bin"), ids(&["e1"]), "never Ben's copy");
    assert!(h.query_by_label("Keep 2 files, bin 1").is_some());
}

/// FEEDBACK 2: a column holding several files says "N files in N folders" under its name (every
/// folder on hover); a single file keeps its folder.
#[test]
fn kittest_v3_exact_a_stack_says_files_in_folders_under_its_name() {
    let mut h = page(&page_at(0, &["FA", "FB"], |_, _| {}));
    assert!(h.query_by_label_contains("files in ").is_none(), "single files show their folder");
    {
        let g = &mut std::rc::Rc::make_mut(&mut h.state_mut().dups.exact)[0];
        let files = |ids: &[(&str, &str)]| {
            ids.iter().map(|(i, f)| super::super::lookalikes::LFile { id: i.to_string(), folder: f.to_string(), ..Default::default() }).collect()
        };
        g.pics[1].files_total = 3;
        g.pics[1].files = files(&[("s1", "FB"), ("s2", "FX"), ("s3", "FY")]);
    }
    h.run_steps(3);
    let name = h.query_all_by_label("IMG_2.jpg").next().expect("name line").rect();
    let line = h.get_by_label("3 files in 3 folders").rect();
    assert!(line.top() >= name.bottom() - 1.0 && line.top() - name.bottom() < 12.0, "right under the name: {name:?} / {line:?}");
    assert_eq!(h.query_all_by_label("3 files in 3 folders").count(), 1, "said once");
}

/// Every column inside the screen at 1280, 960, 600 and 320 px (nothing off-screen, nothing hidden).
#[test]
fn kittest_v3_exact_wrap_every_column_is_inside_the_screen() {
    for w in [1280.0, 960.0, 600.0, 320.0] {
        let mut h = page(&nine());
        h.set_size(egui::vec2(w, 6000.0));
        h.run_steps(4);
        let pics: Vec<_> = h.query_all_by_label_contains("Open ").collect();
        assert_eq!(pics.len(), 9, "{w}: every one of the 9 columns is drawn");
        for n in &pics {
            let r = n.rect();
            assert!(r.left() >= 0.0 && r.right() + starbase_design::ui::photo_stack::PAD <= w + 0.5, "{w}: tile {r:?} outside");
        }
        for n in h.query_all_by_label_contains("Bin this copy") {
            let r = n.rect();
            assert!(r.left() >= 0.0 && r.right() <= w + 0.5, "{w}: tick {r:?} outside");
        }
        for n in h.query_all_by_label_contains("") {
            let r = n.rect();
            assert!(r.width() > 4000.0 || r.right() <= w + 0.5, "{w} px: {:?} ends at {} (outside)", n.accesskit_node().label(), r.right());
        }
    }
}

/// Card 319 S8 (the #994 review's gap): the CARD itself is never wider than the screen, so the title
/// row, the chips, the stack line and the Keep button wrap onto new rows instead of running off the
/// right edge. Long folder names make every row as wide as it can be; nine copies fill the tile rows.
#[test]
fn kittest_v3_exact_wrap_the_card_and_its_title_and_action_rows_stay_inside_a_tiny_screen() {
    // One folder name has no space to break at, so it would push the card wider than the screen.
    let long: Vec<String> =
        (0..9).map(|i| if i == 4 { "x".repeat(300) } else { format!("Pictures/Holidays/2019/Very long folder name number {i}") }).collect();
    let r = page_at(0, &long.iter().map(String::as_str).collect::<Vec<_>>(), |_, _| {});
    for w in [420.0, 320.0] {
        let mut h = page(&r);
        h.set_size(egui::vec2(w, 6000.0));
        h.run_steps(4);
        assert!(h.query_all_by_label_contains("Open ").count() == 9, "{w}: every column is drawn");
        let mut seen = 0;
        for n in h.query_all_by_label_contains("") {
            let rect = n.rect();
            seen += 1;
            assert!(rect.width() > 4000.0 || rect.right() <= w + 0.5, "{w} px: {:?} ends at {} (outside)", n.accesskit_node().label(), rect.right());
        }
        assert!(seen > 20, "{w}: the page's named things were compared ({seen})");
        assert!(h.query_all_by_label_contains("Bin this copy").count() > 0, "{w}: the tick boxes are there");
        assert!(h.query_all_by_label_contains("frees ").count() > 0, "{w}: the chips are there");
    }
}

/// A server that records every request and answers `{}` (or the reply set for a URL).
#[derive(Default)]
struct Rec {
    calls: std::cell::RefCell<Vec<(String, Json)>>,
    replies: std::cell::RefCell<Vec<(String, Json)>>,
}

impl crate::store::Store for Rec {
    fn call(&self, _: &egui::Context, _: crate::store::Method, url: &str, body: Option<Vec<u8>>, done: crate::store::Done) {
        let b = body.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Json::Null);
        self.calls.borrow_mut().push((url.to_string(), b));
        let v = self.replies.borrow().iter().find(|(u, _)| url.starts_with(u.as_str())).map_or(json!({}), |x| x.1.clone());
        done(Ok((200, v.to_string().into_bytes())));
    }
    fn open(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn new_file(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn pick_files(&self, _: crate::store::GotFile) {}
    fn download(&self, _: &str, _: &[u8]) -> Result<(), String> {
        Ok(())
    }
    fn setting(&self, _: &str) -> Option<String> {
        None
    }
    fn set_setting(&self, _: &str, _: &str) {}
}

fn page_rec(r: &Json, rec: std::rc::Rc<Rec>) -> H {
    let mut p = base(0);
    p.dups.take(ALL, r);
    let store = crate::store::Backend(rec);
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .with_accessibility_check(false)
        .build_ui_state(move |ui, p: &mut super::super::PhotoMode| p.dups_ui(ui, &store, ""), p);
    crate::fonts::install();
    h.ctx.set_fonts(gridcraft_ui_egui::theme::font_definitions());
    crate::theme::install(&h.ctx);
    h.run_steps(3);
    h
}

/// The app's own inbox step for Keep's and Undo's answers (what `PhotoMode::logic` does each frame).
fn drain(h: &mut H, rec: &std::rc::Rc<Rec>) {
    let got = std::mem::take(&mut *h.state().library_inbox.lock().unwrap());
    let (ctx, store) = (h.ctx.clone(), crate::store::Backend(rec.clone()));
    for g in got {
        match g {
            super::super::Got::DupKept(keep, v) => h.state_mut().dup_kept(&ctx, &store, keep, v),
            super::super::Got::DupUndone(v) => h.state_mut().dup_undone(&ctx, &store, v),
            _ => {}
        }
    }
    h.run_steps(3);
}

/// Keep sends the v3 body to the Keep route; the toast reads "Kept N files. Moved M files to the
/// Bin."; its Undo goes back by this Keep's id with the binned list (RS: the server restores them).
#[test]
fn kittest_v3_exact_keep_toast_words_and_undo_by_keep_id() {
    let rec = std::rc::Rc::new(Rec::default());
    let binned = json!([{"id": "e1", "bin": "b1"}, {"id": "e2", "bin": "b2"}]);
    rec.replies.borrow_mut().push(("api/photos/duplicates/keep".into(), json!({"binned": binned, "not_binned": [], "keep_id": "k7", "say": ""})));
    let mut h = page_rec(&page_at(0, &["FA", "FB", "FC"], |_, _| {}), rec.clone());
    h.get_by_label("Keep 1 file, bin 2").click();
    h.run_steps(3);
    drain(&mut h, &rec);
    let sent: Vec<(String, Json)> = rec.calls.borrow().iter().filter(|(u, _)| u == "api/photos/duplicates/keep").cloned().collect();
    assert_eq!(sent.len(), 1, "one Keep call: {:?}", rec.calls.borrow());
    assert_eq!(list(&sent[0].1, "bin"), ids(&["e1", "e2"]), "the request body: exactly the ticked files");
    assert!(sent[0].1["exact"]["stamp"] == "stamp-1" && sent[0].1.get("keep").is_none());
    assert!(h.query_by_label_contains("Kept 1 file. Moved 2 files to the Bin.").is_some(), "the Undo text");
    h.get_by_label("Undo").click();
    h.run_steps(3);
    let calls = rec.calls.borrow().clone();
    let undo = calls.iter().find(|(u, _)| u == "api/photos/duplicates/undo").expect("the Undo call");
    assert_eq!(undo.1, json!({"keep_id": "k7", "binned": binned}), "Undo goes by this Keep's id, with the files it binned");
}

/// A Keep that moved nothing has no keep_id: its Undo still brings the binned files back.
#[test]
fn kittest_v3_exact_undo_without_keep_id_sends_the_binned_files() {
    let rec = std::rc::Rc::new(Rec::default());
    let binned = json!([{"id": "e1", "bin": "b1"}]);
    rec.replies.borrow_mut().push(("api/photos/duplicates/keep".into(), json!({"binned": binned, "not_binned": []})));
    let mut h = page_rec(&page_at(0, &["FA", "FB"], |_, _| {}), rec.clone());
    h.get_by_label("Keep 1 file, bin 1").click();
    h.run_steps(3);
    drain(&mut h, &rec);
    assert!(h.query_by_label_contains("Kept 1 file. Moved 1 file to the Bin.").is_some());
    h.get_by_label("Undo").click();
    h.run_steps(3);
    let calls = rec.calls.borrow().clone();
    let undo = calls.iter().find(|(u, _)| u == "api/photos/duplicates/undo").expect("the Undo call");
    assert_eq!(undo.1["binned"], binned);
    assert!(undo.1.get("keep_id").is_none_or(Json::is_null) || undo.1["keep_id"].is_null());
}

/// Nothing ticked: the primary button cannot bin anything ("Keep all" is the link, as before).
#[test]
fn kittest_v3_exact_nothing_ticked_binds_nothing() {
    let mut h = page(&page_at(0, &["FA", "FB"], |_, _| {}));
    tick(&mut h, "Bin this copy (1 file): IMG_2.jpg in FB");
    assert!(h.query_by_label("Nothing to bin").is_some() && h.get_by_label("Nothing to bin").accesskit_node().is_disabled());
    assert!(h.query_by_label("Keep all").is_some(), "the Keep all link is still there");
    assert!(list(&body(&h), "bin").is_empty());
}

/// An older server (no `v3`): the old Exact copies page, unchanged.
#[test]
fn kittest_v3_exact_an_older_server_keeps_the_old_page() {
    let mut r = page_at(0, &["FA", "FB"], |_, p| {
        p.as_object_mut().unwrap().remove("v3");
    });
    r["groups"][0].as_object_mut().unwrap().remove("stamp");
    let h = page(&r);
    assert!(!h.state().dups.exact[0].is_v3());
    assert!(h.query_by_label("Keep best, bin 1").is_some(), "the old button");
    assert!(h.query_by_label_contains("Bin this copy").is_some(), "the old tick");
}

/// Keep many: each v3 group goes by its own ticks (`exact{..}` + `bin` + `chosen`); the toast and the one Undo use the new words.
#[test]
fn kittest_v3_exact_keep_many_sends_each_groups_ticks_and_undoes_by_keep_id() {
    let mut r = page_at(0, &["FA", "FB", "FC"], |_, _| {});
    let mut g2 = r["groups"][0].clone();
    g2["key"] = "ek2".into();
    g2["stamp"] = "stamp-2".into();
    for (i, p) in g2["photos"].as_array_mut().unwrap().iter_mut().enumerate() {
        p["id"] = format!("f{i}").into();
        p["v3"]["version_best"] = "f0".into();
    }
    r["groups"].as_array_mut().unwrap().push(g2);
    let mut p = base(0);
    p.dups.take(ALL, &r);
    let (b, n, _) = p.dups.many().expect("a Keep many body");
    assert_eq!(n, 4, "two bins in each group");
    let groups = b["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(list(&groups[0], "bin"), ids(&["e1", "e2"]));
    assert_eq!(list(&groups[1], "bin"), ids(&["f1", "f2"]));
    assert_eq!(groups[1]["exact"]["key"], "ek2");
    // The answer: group 1 done, group 2 refused.
    let (text, undo) = p.dups.take_many(&json!({"done": [{"key": "ek1", "reply": {"binned": [{"id": "e1"}, {"id": "e2"}], "keep_id": "k1"}}],
        "refused": [{"key": "ek2", "status": 409, "error": "This group changed."}]}));
    assert!(text.starts_with("Kept 1 file. Moved 2 files to the Bin."), "{text}");
    assert!(text.contains("1 group left as they were."), "{text}");
    assert_eq!(undo.unwrap(), json!({"groups": [{"keep_id": "k1", "binned": [{"id": "e1"}, {"id": "e2"}]}]}));
    assert_eq!(p.dups.exact.len(), 1, "the done group left the list; the refused one stays");
}
