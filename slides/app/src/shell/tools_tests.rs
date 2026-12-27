use super::*;

#[test]
fn the_toolbar_has_the_shared_buttons_in_the_shared_order() {
    let seen: Vec<bar::Seen> = BUTTONS.iter().map(|b| bar::Seen { name: b.row_name(), icon: b.icon, keys: b.keys(), line: b.line }).collect();
    assert_eq!(bar::check("Slides", &seen, &[]), Vec::<String>::new());
    assert_eq!(BUTTONS.first().map(|b| b.name), Some("New slide"));
}

#[test]
fn every_button_has_its_picture_and_its_command() {
    for b in BUTTONS {
        assert!(b.icon.is_empty() || icons::is_white(b.icon), "{}: no white picture {}", b.name, b.icon);
        assert_eq!(b.icon.is_empty(), matches!(b.does, Does::Slide(_)), "{}", b.name);
        if let Does::Run(id, _) | Does::Switch(id, _) | Does::Align(id, _) | Does::Colour(id, _) = b.does {
            assert!(id.starts_with("slides.") || deckcraft_ui_egui::ribbon::known(id), "{}: no command {id}", b.name);
        }
        if let Does::Slide(sub) = b.does {
            assert!(!slide_sub(sub).is_empty(), "{sub}");
        }
    }
    assert!(LEAVE_FIRST.iter().all(|n| BUTTONS.iter().any(|b| b.name == *n)));
}
