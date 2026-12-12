//! Card 339: the test-hook target map holds only the last two passes.

#[test]
fn targets_map_stays_bounded_over_100_frames() {
    let ctx = egui::Context::default();
    for i in 0..100 {
        ctx.begin_pass(egui::RawInput::default());
        for k in 0..5 {
            crate::house::target(&ctx, &format!("btn{i}:{k}"), egui::Rect::from_min_size(egui::pos2(1.0, 2.0), egui::vec2(3.0, 4.0)));
        }
        let mut out = ctx.end_pass();
        out.textures_delta.clear();
    }
    let n = ctx.data(|d| d.get_temp::<crate::house::Targets>(egui::Id::NULL)).unwrap().0.len();
    assert!(n <= 10, "map grew to {n} entries");
    assert!(n >= 5, "latest pass must stay, got {n}");
}
