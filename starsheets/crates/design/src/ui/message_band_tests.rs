//! Card 661: the band under the toolbar comes by itself, so whatever somebody has open lies over it and gets the clicks.

use super::*;
use crate::ui::share_dialog::{Kind, ShareDialog};
use egui::{Order, Pos2, Rect, pos2};
use egui_kittest::Harness;

#[derive(Default)]
struct Seen {
    band: bool,
    window: bool,
    share: Option<ShareDialog>,
    out: MessageBarOut,
    row: Option<usize>,
    rows: Vec<Rect>,
    pressed: u32,
}

const LIST: Rect = Rect { min: pos2(440.0, 60.0), max: pos2(560.0, 80.0) };
/// Lies over the band's × and leaves its words free.
const WINDOW: Rect = Rect { min: pos2(640.0, 90.0), max: pos2(1100.0, 300.0) };

fn page(close: bool) -> Harness<'static, Seen> {
    Harness::builder().with_size(vec2(1280.0, 800.0)).with_accessibility_check(false).build_ui_state(
        move |ui, st: &mut Seen| {
            let ctx = ui.ctx().clone();
            let list = ui.put(LIST, egui::Button::new("List"));
            egui::Popup::menu(&list).show(|ui| {
                st.rows = (0..8)
                    .map(|n| {
                        let r = ui.add_sized([400.0, 24.0], egui::Button::new(format!("Row {n}")));
                        st.row = if r.clicked() { Some(n) } else { st.row };
                        r.rect
                    })
                    .collect();
            });
            if st.window {
                egui::Area::new(egui::Id::unique("paper size")).order(Order::Middle).fixed_pos(WINDOW.min).show(&ctx, |ui| {
                    st.pressed += u32::from(ui.add_sized(WINDOW.size(), egui::Button::new("OK")).clicked());
                });
            }
            if let Some(share) = &mut st.share {
                share.show(&ctx, &Look::LIGHT, "t");
            }
            st.out = match (st.band, close) {
                (false, _) => MessageBarOut::default(),
                (true, true) => editing_bar(&ctx, &Look::LIGHT, "Ada is editing this too. If you both type, one of you may get a copy.", 96.0),
                (true, false) => moving_bar(&ctx, &Look::LIGHT, true, 96.0),
            };
        },
        Seen { band: true, ..Seen::default() },
    )
}

fn click(h: &mut Harness<'static, Seen>, pos: Pos2) {
    h.event(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(2);
}

fn on_top(h: &Harness<'static, Seen>, at: Pos2) -> Order {
    h.ctx.layer_id_at(at).unwrap().order
}

#[test]
fn a_list_of_the_toolbar_lies_over_the_band() {
    for close in [true, false] {
        let mut h = page(close);
        h.run_steps(3);
        let bar = h.state().out.bar.unwrap();
        click(&mut h, LIST.center());
        let under = h.state().rows.iter().position(|r| r.intersect(bar).height() > 15.0).expect("a row lies where the band is");
        let at = h.state().rows[under].intersect(bar).center();
        assert_eq!(on_top(&h, at), Order::Foreground, "close={close}");
        click(&mut h, at);
        assert_eq!(h.state().row, Some(under), "close={close}: the row gets the click");
    }
}

#[test]
fn the_share_window_lies_over_the_band() {
    for close in [true, false] {
        let mut h = page(close);
        h.state_mut().share = Some(ShareDialog::new(Kind::Doc, "Budget"));
        h.run_steps(4);
        let bar = h.state().out.bar.unwrap();
        assert_eq!(on_top(&h, bar.center()), Order::Foreground, "close={close}");
        if let Some(x) = h.state().out.close {
            click(&mut h, x.center());
            assert!(!h.state().out.closed);
        }
    }
}

/// Docs' own windows (Paper size) are on the band's layer, where the newest and the last one pressed is on top.
#[test]
fn a_window_on_the_same_layer_stays_over_the_band() {
    for band_first in [true, false] {
        let mut h = page(true);
        (h.state_mut().band, h.state_mut().window) = (band_first, !band_first);
        h.run_steps(3);
        (h.state_mut().band, h.state_mut().window) = (true, true);
        h.run_steps(4);
        let x = h.state().out.close.unwrap().center();
        assert!(WINDOW.contains(x));
        click(&mut h, x);
        assert_eq!(h.state().pressed, 1, "band_first={band_first}: the window gets the click");
        // Pressed on its words, the band comes no higher.
        let words = pos2(560.0, h.state().out.bar.unwrap().center().y);
        assert!(!WINDOW.contains(words));
        click(&mut h, words);
        click(&mut h, x);
        assert_eq!(h.state().pressed, 2, "band_first={band_first}: also after a press on the band");
        h.state_mut().window = false;
        h.run_steps(4);
        click(&mut h, x);
        assert_eq!(h.state().pressed, 2, "band_first={band_first}: closed, it is gone");
    }
}
