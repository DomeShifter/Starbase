//! Card 541: a newly ticked person starts with Can view; whoever has it already keeps their access.
//! Real clicks on the drawn window, found by label.

use super::people_picker::{Access, PeoplePicker, PickPerson};
use super::{Look, people_picker::PickerOut};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

type Shown = (PeoplePicker, PickerOut);

/// Ann may change it, Bob may view it, Cat hasn't got it.
fn window(has: &[(&str, Access)]) -> Harness<'static, Shown> {
    let person = |n: &str| PickPerson { username: n.to_lowercase(), name: n.into(), colour: String::new(), you: false, owner: false };
    let pick = PeoplePicker::new("Share", "Line", ["Ann", "Bob", "Cat"].map(person).into(), has.iter().map(|(u, a)| (u.to_string(), *a)).collect());
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 720.0)).build_ui_state(
        |ui, st: &mut Shown| {
            let ctx = ui.ctx().clone();
            st.1 = st.0.show(&ctx, &Look::LIGHT, "t");
        },
        (pick, PickerOut::default()),
    );
    h.run();
    h
}

fn click(h: &mut Harness<'static, Shown>, label: &str) {
    h.get_by_label(label).click();
    h.run();
}

const HAS: [(&str, Access); 2] = [("ann", Access::Change), ("bob", Access::View)];

#[test]
fn a_new_tick_starts_with_can_view() {
    // A folder some people have, and one nobody has yet.
    for has in [&HAS[..], &[]] {
        let mut h = window(has);
        click(&mut h, "Give Cat");
        assert_eq!(h.state().0.changes(), [("cat".to_string(), Some(Access::View))], "had it: {has:?}");
        // Raised for the one who needs it: that is what is saved, also after another untick and tick.
        click(&mut h, "Access for Cat");
        click(&mut h, "Can change");
        assert_eq!(h.state().0.changes(), [("cat".to_string(), Some(Access::Change))]);
        click(&mut h, "Give Cat");
        assert!(h.state().0.changes().is_empty());
        click(&mut h, "Give Cat");
        assert_eq!(h.state().0.changes(), [("cat".to_string(), Some(Access::Change))]);
    }
}

#[test]
fn untick_and_tick_again_gives_the_saved_access_back() {
    let mut h = window(&HAS);
    for (label, who, access) in [("Give Ann", "ann", Access::Change), ("Give Bob", "bob", Access::View)] {
        click(&mut h, label);
        assert_eq!(h.state().0.changes(), [(who.to_string(), None)]);
        click(&mut h, label);
        assert_eq!(h.state().0.chosen.get(who), Some(&access));
        assert!(h.state().0.changes().is_empty(), "nothing to save for {who}");
    }
}

/// The dim menu of somebody not ticked says what a tick will give.
#[test]
fn the_menu_shows_what_the_tick_gives() {
    let mut h = window(&HAS);
    click(&mut h, "Access for Cat");
    let view = h.state().1.options.iter().find(|o| o.0 == "cat" && o.1 == "view").expect("the menu is open").2;
    let picked = h.get_all_by_label("Can view").find(|n| n.rect().intersects(view)).expect("the choice is drawn");
    assert_eq!(format!("{:?}", picked.accesskit_node().toggled()), "Some(True)");
}
