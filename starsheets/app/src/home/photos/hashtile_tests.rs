//! Card 312 P3.2: colour tiles. A listed picture with a ThumbHash (`th`) shows its colours, in
//! its tile's own rect, until its preview arrives; then the preview takes the same rect (no
//! layout jump). Pictures without a hash keep the grey tile. The real grid is drawn by egui in
//! an egui_kittest harness (no browser, no GPU).
use super::hashtile::{self, Look};
use super::*;
use base64::Engine;

/// A real ThumbHash of a 60 x 40 picture, red on the left and blue on the right, as the server
/// sends it (base64, no padding).
fn red_blue_hash() -> String {
    let (w, h) = (60usize, 40usize);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for _ in 0..h {
        for x in 0..w {
            rgba.extend(if x < w / 2 { [230, 20, 20, 255] } else { [20, 20, 230, 255] });
        }
    }
    base64::engine::general_purpose::STANDARD_NO_PAD.encode(thumbhash::rgba_to_thumb_hash(w, h, &rgba))
}

fn pic(i: usize, th: Option<&str>) -> Pic {
    Pic {
        id: format!("p{i:03}"),
        modified: 1_000_000_000 - i as i64,
        width: 300,
        height: 200,
        state: "ready".into(),
        th: th.map(str::to_string),
        ..Default::default()
    }
}

fn harness(pics: Vec<Pic>) -> egui_kittest::Harness<'static, PhotoMode> {
    let store = Backend::default();
    let pm = PhotoMode { drive_viewer: true, pics: pics.into(), ..Default::default() };
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 900.0)).with_accessibility_check(false).build_ui_state(
        move |ui, p: &mut PhotoMode| {
            p.logic(&ui.ctx().clone(), &store, None);
            p.grid(ui, &store);
        },
        pm,
    );
    h.run_steps(2);
    h
}

/// A decoded preview for `id` arrives (what `decode` pushes), size SMALL.
fn preview(h: &egui_kittest::Harness<'static, PhotoMode>, id: &str) {
    let img = egui::ColorImage::new([8, 8], vec![Color32::GREEN; 64]);
    PhotoMode::push(&h.state().inbox, &h.ctx, Got::Image((id.to_string(), SMALL), Some(img)));
}

#[test]
fn kittest_a_hash_tile_shows_colour_then_the_preview_in_the_same_rect() {
    let th = red_blue_hash();
    let mut h = harness(vec![pic(0, Some(&th)), pic(1, None), pic(2, Some("not a hash!"))]);
    let (look, rect) = h.state().tile_look("p000").expect("p000 drawn");
    assert_eq!(look, Look::Colour, "a picture with a hash shows its colours, not grey");
    assert_eq!(h.state().tile_look("p001").map(|l| l.0), Some(Look::Grey), "no hash: today's grey tile");
    assert_eq!(h.state().tile_look("p002").map(|l| l.0), Some(Look::Grey), "a hash that doesn't decode: grey, no crash");
    let shape = rect.width() / rect.height();
    assert!((shape - 1.5).abs() < 0.05, "the tile keeps the picture's 3:2 shape: {rect:?}");
    // The preview arrives: it takes the same rect.
    preview(&h, "p000");
    let mut steps = 0;
    while h.state().tile_look("p000").map(|l| l.0) != Some(Look::Preview) && steps < 10 {
        h.run_steps(1);
        steps += 1;
    }
    let (look, after) = h.state().tile_look("p000").unwrap();
    assert_eq!(look, Look::Preview, "the preview replaces the colour tile");
    assert_eq!(after, rect, "no layout jump: the preview sits exactly where the colour tile was");
    assert_eq!(h.state().tile_look("p001").map(|l| l.0), Some(Look::Grey));
}

/// The listing's `th` reaches the picture; a row without one has none.
#[test]
fn kittest_the_listing_th_is_read_into_the_picture() {
    let v = serde_json::json!({"photos": [{"id": "a", "state": "ready", "th": "abc"}, {"id": "b", "state": "ready"}]});
    let pics = PhotoMode::parse_pics(&v);
    assert_eq!(pics[0].th.as_deref(), Some("abc"));
    assert_eq!(pics[1].th, None);
}

/// The colour tile is the picture's colours: red on the left, blue on the right, and not the
/// grey of the loading tile.
#[test]
fn kittest_the_colour_tile_has_the_pictures_colours() {
    let img = hashtile::decode(&red_blue_hash()).expect("decodes");
    let [w, h] = img.size;
    let (left, right) = (img.pixels[h / 2 * w + w / 8], img.pixels[h / 2 * w + w - 1 - w / 8]);
    assert!(left.r() > left.b() + 60, "left is red: {left:?}");
    assert!(right.b() > right.r() + 60, "right is blue: {right:?}");
    assert!(hashtile::decode("AAAA").is_none() && hashtile::decode("").is_none(), "too short to be a hash");
}

/// A screenful of 120 hashed pictures: at most PER_FRAME colour tiles are made a frame (the rest
/// show grey for a frame or two), all on screen within a few frames.
#[test]
fn kittest_colour_tiles_are_made_a_few_a_frame() {
    let th: Vec<String> = (0..120)
        .map(|i| {
            let rgba: Vec<u8> = (0..16 * 16).flat_map(|_| [(i * 2) as u8, 100, 255 - (i * 2) as u8, 255]).collect();
            base64::engine::general_purpose::STANDARD_NO_PAD.encode(thumbhash::rgba_to_thumb_hash(16, 16, &rgba))
        })
        .collect();
    let mut h = harness((0..120).map(|i| pic(i, Some(&th[i]))).collect());
    let drawn = |h: &egui_kittest::Harness<'static, PhotoMode>| (0..120).filter(|i| h.state().tile_look(&format!("p{i:03}")).is_some()).count();
    let colour = |h: &egui_kittest::Harness<'static, PhotoMode>| {
        (0..120).filter(|i| h.state().tile_look(&format!("p{i:03}")).map(|l| l.0) == Some(Look::Colour)).count()
    };
    assert!(
        h.state().hashtiles.len() <= 2 * hashtile::PER_FRAME,
        "two frames, at most {} made: {}",
        2 * hashtile::PER_FRAME,
        h.state().hashtiles.len()
    );
    h.run_steps(4);
    assert!(drawn(&h) > 20, "a screenful is drawn: {}", drawn(&h));
    assert_eq!(colour(&h), drawn(&h), "every tile on screen shows colour");
}

/// Card 578: in Photos too, Ctrl+C is for the words marked in what went wrong; with none marked it copies the
/// selected pictures.
#[test]
fn s578_photos_ctrl_c_copies_marked_words_and_otherwise_the_pictures() {
    use crate::home::pointer_tests::{mark, press_copy};
    const WORDS: &str = "The server said 500";
    let pm = PhotoMode { drive_viewer: true, enabled: Some(true), pics: vec![pic(0, None)].into(), ..Default::default() };
    let store = Backend::default();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1280.0, 900.0)).with_accessibility_check(false).build_ui_state(
        move |ui, p: &mut PhotoMode| {
            // The order of the home screen: the keys before anything is drawn (card 570).
            p.keys_first(&ui.ctx().clone(), &store);
            ui.add(starbase_design::ui::copyable(WORDS));
            p.logic(&ui.ctx().clone(), &store, None);
            p.grid(ui, &store);
        },
        pm,
    );
    h.run_steps(2);
    h.state_mut().alb.selected.insert("p000".into());
    let copies = |p: &mut PhotoMode| std::mem::take(&mut p.out).iter().filter(|o| matches!(o, Out::Copy(_))).count();
    press_copy(&mut h, egui::Key::C);
    assert_eq!(copies(h.state_mut()), 1, "nothing marked: the picture is copied");
    mark(&mut h, WORDS);
    assert_eq!(h.state().alb.selected.len(), 1, "the picture is still selected");
    assert_eq!(press_copy(&mut h, egui::Key::C).as_deref(), Some(WORDS));
    assert_eq!(copies(h.state_mut()), 0, "the marked words are copied, not the picture");
}
