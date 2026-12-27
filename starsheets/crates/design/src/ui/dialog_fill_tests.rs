//! Card 293 S1: every dialog frame fills with the one dialog token ([`crate::deep_space::dialog_bg`]),
//! in both looks, whatever the host app's own window colour (Docs and Slides use a grey).

use super::*;
use egui::vec2;
use egui_kittest::Harness;

fn no_icon(_: &str, _: Color32) -> Option<egui::Image<'static>> {
    None
}

fn flat(s: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
    match s {
        egui::Shape::Rect(r) if r.brush.is_none() => out.push(r.clone()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
        _ => {}
    }
}

/// Draws one dialog (by number) with `look`, host visuals painted grey, and returns the big filled rects.
fn big_fills(which: usize, look: &'static Look) -> Vec<Color32> {
    let mut search = String::new();
    let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui(move |ui| {
        let ctx = ui.ctx().clone();
        match which {
            0 => {
                confirm_dialog(&ctx, look, "t:confirm", "Delete “Budget”?", "It goes to the bin.", "Move to bin");
            }
            1 => {
                choice_dialog(&ctx, look, "t:choice", "Save changes?", "Your edits are not saved.", &["Discard", "Save"]);
            }
            2 => {
                pick_dialog(&ctx, look, "t:pick", 400.0, "Pick a sheet", "Choose one.", |ui| ui.label("Sheet 1"));
            }
            3 => {
                let rows = [PickRow { name: "Budgets".into(), current: false, blocked: None, picked: false }];
                let v = PickView {
                    title: "Move “Budget”",
                    now_in: "My files",
                    here: "My files",
                    can_back: false,
                    rows: &rows,
                    loading: false,
                    main: "Move here",
                    main_on: true,
                    new_folder: true,
                    error: None,
                    note: None,
                };
                folder_picker(&ctx, look, &mut search, &v, &no_icon);
            }
            _ => {
                settings_window(&ctx, look, "t:settings", true, |ui| ui.label("Body"));
            }
        }
    });
    h.ctx.all_styles_mut(|st| {
        st.visuals.window_fill = Color32::from_gray(44);
        st.visuals.panel_fill = Color32::from_gray(44);
    });
    h.run_steps(3);
    let mut rects = Vec::new();
    h.output().shapes.iter().for_each(|c| flat(&c.shape, &mut rects));
    rects.iter().filter(|r| r.rect.width() >= 250.0 && r.rect.height() >= 100.0).map(|r| r.fill).collect()
}

#[test]
fn every_dialog_frame_fills_with_the_dialog_token_in_both_looks() {
    for (look, dark) in [(&Look::LIGHT, false), (&Look::DARK, true)] {
        let want = rgb(crate::deep_space::dialog_bg(dark));
        assert_eq!(look.dialog, want, "Look::dialog is the token (dark={dark})");
        for which in 0..5 {
            let fills = big_fills(which, look);
            assert!(fills.contains(&want), "dialog {which} painted with the token (dark={dark}): {fills:?}");
            if dark {
                assert!(!fills.contains(&look.card), "dialog {which} frame is not the field grey in dark: {fills:?}");
            }
        }
    }
    assert_eq!(Look::DARK.dialog, rgb(0x1A1F3A));
}
