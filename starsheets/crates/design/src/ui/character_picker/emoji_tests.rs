//! The emoji half (card 625): what is found, the skin tones, the two halves in one search.
use super::tests::{Win, frame, key, press_on, text, up, window};
use super::*;
use egui::{Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};

type H = Harness<'static, Win>;

fn first(query: &str) -> &'static str {
    emoji().search(query, &[]).first().map_or("(nothing)", |i| emoji().entries[*i as usize].text)
}

/// What a person types, and what must come first.
const FINDS: &[(&str, &str)] = &[
    ("tea", "☕"),
    ("cup of tea", "☕"),
    ("coffee", "☕"),
    ("green tea", "🍵"),
    ("uk", "🇬🇧"),
    ("UK", "🇬🇧"),
    ("gb", "🇬🇧"),
    ("britain", "🇬🇧"),
    ("british", "🇬🇧"),
    ("great britain", "🇬🇧"),
    ("united kingdom", "🇬🇧"),
    ("england", "🏴󠁧󠁢󠁥󠁮󠁧󠁿"),
    ("scotland", "🏴󠁧󠁢󠁳󠁣󠁴󠁿"),
    ("wales", "🏴󠁧󠁢󠁷󠁬󠁳󠁿"),
    ("usa", "🇺🇸"),
    ("america", "🇺🇸"),
    ("eu", "🇪🇺"),
    ("france", "🇫🇷"),
    ("french", "🇫🇷"),
    ("germany", "🇩🇪"),
    ("spain", "🇪🇸"),
    ("ireland", "🇮🇪"),
    ("holland", "🇳🇱"),
    ("ukraine", "🇺🇦"),
    ("thank you", "🙏"),
    ("thanks", "🙏"),
    ("please", "🙏"),
    ("well done", "👏"),
    ("clap", "👏"),
    ("congratulations", "🎉"),
    ("party", "🎉"),
    ("birthday", "🎂"),
    ("crisps", "🍿"),
    ("chips", "🍟"),
    ("sweets", "🍬"),
    ("biscuit", "🍪"),
    ("rubbish", "🗑️"),
    ("bin", "🗑️"),
    ("mum", "👩"),
    ("dad", "👨"),
    ("gran", "👵"),
    ("baby", "👶"),
    ("jumper", "🧥"),
    ("trousers", "👖"),
    ("trainers", "👟"),
    ("exam", "📝"),
    ("essay", "📝"),
    ("university", "🎓"),
    ("school", "🏫"),
    ("study", "📚"),
    ("books", "📚"),
    ("heart", "❤️"),
    ("red heart", "❤️"),
    ("love", "❤️"),
    ("broken heart", "💔"),
    ("star", "⭐"),
    ("tick", "✔️"),
    ("done", "✅"),
    ("cross", "❌"),
    ("wrong", "❌"),
    ("warning", "⚠️"),
    ("question", "❓"),
    ("fire", "🔥"),
    ("idea", "💡"),
    ("rocket", "🚀"),
    ("smile", "😀"),
    ("happy", "😀"),
    ("laugh", "😂"),
    ("lol", "😂"),
    ("sad", "😢"),
    ("cry", "😢"),
    ("angry", "😡"),
    ("thinking", "🤔"),
    ("wink", "😉"),
    ("cool", "😎"),
    ("thumbs up", "👍"),
    ("yes", "👍"),
    ("no", "👎"),
    ("wave", "👋"),
    ("hello", "👋"),
    ("good luck", "🤞"),
    ("shrug", "🤷"),
    ("facepalm", "🤦"),
    ("christmas", "🎄"),
    ("pumpkin", "🎃"),
    ("car", "🚗"),
    ("lorry", "🚚"),
    ("train", "🚆"),
    ("tube", "🚇"),
    ("plane", "✈️"),
    ("holiday", "✈️"),
    ("rain", "🌧️"),
    ("umbrella", "☂️"),
    ("sun", "☀️"),
    ("dog", "🐕"),
    ("cat", "🐈"),
    ("football", "⚽"),
    ("beer", "🍺"),
    ("cheers", "🥂"),
    ("music", "🎵"),
    ("email", "📧"),
    ("calendar", "📅"),
    ("money", "💰"),
    ("toilet", "🚽"),
    ("torch", "🔦"),
    ("aubergine", "🍆"),
    ("petrol", "⛽"),
    ("1F600", "😀"),
    ("U+1F600", "😀"),
    ("qwertyuiop", "(nothing)"),
];

#[test]
fn each_search_word_finds_its_emoji_first() {
    let wrong: Vec<_> = FINDS.iter().filter(|(q, want)| first(q) != *want).map(|(q, want)| format!("{q}: {want} expected, {}", first(q))).collect();
    assert!(FINDS.len() >= 90);
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}

/// The old window's list: each of its words, alone and together, still finds its emoji.
#[test]
fn every_word_of_the_first_picker_still_finds_its_emoji() {
    let old: Vec<_> = include_str!("emoji-first-picker.tsv").lines().filter_map(|l| l.split_once('\t')).collect();
    assert_eq!(old.len(), 82);
    for (e, words) in old {
        let i = emoji().find(e).unwrap_or_else(|| panic!("{e} is offered"));
        for q in words.split(' ').chain([words]) {
            assert!(emoji().search(q, &[]).contains(&i), "{q}: {e}");
        }
    }
}

#[test]
fn the_emoji_are_whole_and_only_in_their_half() {
    let l = emoji();
    assert!(l.entries.len() >= 1_900, "{}", l.entries.len());
    let names: Vec<&str> = l.tabs.iter().map(|t| t.name).collect();
    assert_eq!(names, ["Smileys", "People", "Animals and nature", "Food", "Travel", "Activities", "Objects", "Symbols", "Flags"]);
    assert_eq!(l.tabs.iter().map(|t| t.items.len()).sum::<usize>(), l.entries.len(), "each is in one tab");
    assert!(l.tabs.iter().all(|t| l.find(t.icon).is_some() && t.items.len() > 50));
    assert!(l.entries.iter().all(|e| !e.name.is_empty() && e.about.is_none()));
    assert_eq!(Half::Emoji.often_used().len(), RECENT);
    let asked = include_str!("emoji-favourites.txt").split_whitespace().count();
    assert_eq!(l.favourites.len(), asked, "every favourite is an emoji of the list");
    let twice: Vec<_> =
        l.favourites.iter().enumerate().filter(|(n, i)| l.favourites[..*n].contains(i)).map(|(_, i)| l.entries[*i as usize].text).collect();
    assert!(twice.is_empty(), "{twice:?}");
    assert!(special_characters().find("⭐").is_none() && l.find("★").is_none());
}

#[test]
fn a_skin_tone_goes_where_unicode_has_it() {
    let toned = |t: &str, tone| emoji().entries[emoji().find(t).unwrap() as usize].toned(tone);
    assert_eq!(toned("👍", 0), "👍");
    assert_eq!(toned("👍", 3), "👍🏽");
    assert_eq!(toned("✌️", 1), "✌🏻", "without the sign that asks for a picture");
    assert_eq!(toned("🕵️‍♀️", 5), "🕵🏿‍♀️");
    assert_eq!(toned("🧑‍🤝‍🧑", 2), "🧑🏼‍🤝‍🧑🏼", "both people");
    assert_eq!(toned("👩‍❤️‍💋‍👨", 4), "👩🏾‍❤️‍💋‍👨🏾");
    assert_eq!(toned("🎉", 3), "🎉");
    assert_eq!(toned("👍", 9), "👍", "a tone that doesn't exist");
    assert!(emoji().entries.iter().filter(|e| !e.tones.is_empty()).count() > 300);
    // An emoji that was used in a tone is the same emoji.
    for e in &emoji().entries {
        for tone in 0..=5 {
            assert_eq!(emoji().find(&e.toned(tone)).map(|i| emoji().entries[i as usize].text), Some(e.text));
        }
    }
}

fn emoji_window() -> H {
    let mut h = window();
    h.state_mut().p.open(Half::Emoji);
    frame(&mut h, vec![]);
    frame(&mut h, vec![]);
    h
}

fn search(h: &mut H, t: &str) {
    frame(h, vec![key(Key::A, Modifiers::COMMAND), text(t)]);
    frame(h, vec![]);
}

fn click(h: &mut H, label: &str) {
    let at = h.get(By::new().role(egui::accesskit::Role::Button).label(label)).rect().center();
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for e in [Event::PointerMoved(at), button(true), button(false)] {
        frame(h, vec![e]);
    }
    frame(h, vec![]);
}

fn emoji_answer(t: &str) -> Answer {
    Answer::Insert(t.into(), Half::Emoji)
}

#[test]
fn a_search_looks_in_both_halves_the_open_one_first() {
    let mut h = emoji_window();
    search(&mut h, "star");
    let all = h.state().p.listed();
    let star = all.iter().position(|t| *t == "★").expect("the other half's too");
    assert_eq!(all[0], "⭐");
    assert!(emoji().find(all[star - 1]).is_some() && all.len() - star <= PER_ROW, "at most a row of the other half: {all:?}");
    click(&mut h, "Show all");
    let more = h.state().p.listed();
    assert!(more.len() > all.len() && more[..all.len()] == all[..], "the rest comes behind it");
    assert!(h.state().p.has_keyboard(), "the search keeps the keyboard");
    assert!(h.query_by_label("Show all").is_none());
    search(&mut h, "arrow");
    assert!(h.query_by_label("Show all").is_some(), "a new search is short again");
    // A pick from the other half says so: it is kept in that half's Recent.
    search(&mut h, "solid star");
    let release = press_on(&mut h, "★");
    frame(&mut h, vec![release]);
    assert_eq!(h.state().out, [Answer::Insert("★".into(), Half::Characters)]);
}

#[test]
fn a_half_with_no_find_has_no_heading() {
    let mut h = emoji_window();
    let headings = |h: &H| h.query_all(By::new().role(egui::accesskit::Role::Label).label("Emoji")).count();
    search(&mut h, "e acute");
    assert_eq!((headings(&h), h.state().p.marked()), (0, Some("é")));
    search(&mut h, "uk");
    assert_eq!((headings(&h), h.state().p.marked()), (1, Some("🇬🇧")));
}

#[test]
fn the_switch_opens_the_other_half_and_the_letters_go_into_its_search() {
    let mut h = emoji_window();
    search(&mut h, "arrow");
    assert!(h.state().p.marked().and_then(|t| emoji().find(t)).is_some());
    click(&mut h, "Special characters");
    assert_eq!((h.state().p.half(), h.state().p.marked(), h.state().p.query()), (Half::Characters, Some("→"), "arrow"));
    frame(&mut h, vec![text("s")]);
    assert_eq!((h.state().p.query(), h.state().left.as_str()), ("arrows", ""));
    // Also when the page had the keyboard.
    let tile = h.state().p.tiles()[0].0;
    let release = press_on(&mut h, tile);
    frame(&mut h, vec![release]);
    assert!(!h.state().p.has_keyboard());
    click(&mut h, "Emoji");
    assert!(h.state().p.has_keyboard() && h.state().p.half() == Half::Emoji);
}

#[test]
fn the_tone_is_chosen_from_six_hands_and_used_for_every_pick() {
    let mut h = emoji_window();
    click(&mut h, "Skin tone");
    click(&mut h, "Medium");
    assert_eq!(std::mem::take(&mut h.state_mut().out), [Answer::Tone(3)]);
    assert!(h.query_by_label("Medium").is_none(), "the list closes");
    assert!(h.state().p.has_keyboard(), "the search keeps the keyboard");
    h.state_mut().tone = 3;
    frame(&mut h, vec![]);
    assert!(h.state().painted.borrow().iter().any(|t| t == "👍🏽"), "the tiles have it");
    let release = press_on(&mut h, "👍");
    frame(&mut h, vec![release]);
    let release = press_on(&mut h, "🎉");
    frame(&mut h, vec![release]);
    assert_eq!(h.state().out, [emoji_answer("👍🏽"), emoji_answer("🎉")]);
}

#[test]
fn escape_closes_the_tones_then_the_search_then_the_panel() {
    let mut h = emoji_window();
    search(&mut h, "tea");
    click(&mut h, "Skin tone");
    let escape = |h: &mut H| {
        frame(h, vec![key(Key::Escape, Modifiers::NONE), up(Key::Escape)]);
        frame(h, vec![]);
        (h.query_by_label("Medium").is_some(), h.state().p.query().to_string(), h.state().p.is_open())
    };
    assert!(h.query_by_label("Medium").is_some());
    assert_eq!(escape(&mut h), (false, "tea".into(), true));
    assert_eq!(escape(&mut h), (false, String::new(), true));
    assert_eq!(escape(&mut h), (false, String::new(), false));
    // A press beside the hands closes them, and an emoji under it is picked with the same click.
    let mut h = emoji_window();
    click(&mut h, "Skin tone");
    let at = h.state().p.tiles().into_iter().find(|(t, _)| *t == "🎉").unwrap().1.center();
    assert!(h.get_by_label("Yellow").rect().left() > at.x, "🎉 is beside the hands");
    let release = press_on(&mut h, "🎉");
    frame(&mut h, vec![release]);
    frame(&mut h, vec![]);
    assert!(h.query_by_label("Medium").is_none());
    assert_eq!(h.state().out, [emoji_answer("🎉")]);
}

#[test]
fn a_hand_over_an_emoji_picks_no_emoji() {
    let mut h = emoji_window();
    click(&mut h, "Skin tone");
    for name in ["Yellow", "Light", "Medium light", "Medium", "Medium dark", "Dark"] {
        if h.query_by_label(name).is_none() {
            click(&mut h, "Skin tone");
        }
        click(&mut h, name);
    }
    let out = std::mem::take(&mut h.state_mut().out);
    assert_eq!(out, (0..6).map(Answer::Tone).collect::<Vec<_>>());
}

#[test]
fn recent_has_each_emoji_once_whatever_its_tone() {
    let mut h = window();
    h.state_mut().recent = ["🎉", "👍🏽", "👍", "✌🏻", "★"].map(String::from).to_vec();
    h.state_mut().p.open(Half::Emoji);
    frame(&mut h, vec![]);
    frame(&mut h, vec![]);
    assert_eq!(h.state().p.listed()[..3], ["🎉", "👍", "✌️"]);
    assert_eq!(h.state().p.listed()[3], "😀", "then the tabs");
    assert!(h.query_all_by_label("Recent").count() > 0);
}

#[test]
fn pictures_that_did_not_come_say_so_and_the_search_still_works() {
    let mut h = emoji_window();
    assert!(h.query_by_label("The colour emoji did not load.").is_none());
    h.state_mut().pictures = Pictures::Coming;
    search(&mut h, "uk");
    assert!(h.query_by_label("The colour emoji did not load.").is_none());
    h.state_mut().pictures = Pictures::Missing;
    frame(&mut h, vec![]);
    assert!(h.query_by_label("The colour emoji did not load.").is_some());
    click(&mut h, "Try again");
    assert_eq!(std::mem::take(&mut h.state_mut().out), [Answer::Retry]);
    assert_eq!((h.state().p.marked(), h.state().p.has_keyboard()), (Some("🇬🇧"), true));
    frame(&mut h, vec![key(Key::Enter, Modifiers::NONE), up(Key::Enter)]);
    assert_eq!(h.state().out, [emoji_answer("🇬🇧")]);
}

#[test]
fn an_emoji_tab_jumps_and_only_what_is_near_is_drawn() {
    let mut h = emoji_window();
    for t in &emoji().tabs {
        h.get(By::new().role(egui::accesskit::Role::Tab).label(t.name)).click();
        for _ in 0..3 {
            h.step();
        }
        let on = h.get(By::new().role(egui::accesskit::Role::Tab).label(t.name)).accesskit_node().toggled();
        assert_eq!(on, Some(egui::accesskit::Toggled::True), "{}", t.name);
        let first = emoji().entries[t.items[0] as usize].text;
        assert!(h.state().p.tiles().iter().any(|(s, r)| *s == first && r.height() > 30.0), "{}: {first} is in view", t.name);
        let drawn = h.state().painted.borrow().len();
        assert!(drawn < 200, "{}: {drawn}", t.name);
    }
}

#[test]
fn an_emoji_shows_its_name_and_no_code() {
    let mut h = emoji_window();
    search(&mut h, "uk");
    assert!(h.query_all_by_label("flag: United Kingdom").count() > 1, "on the tile and in the bar");
    assert!(h.query_by_label_contains("U+1F1EC").is_none());
}

const NOT_LOADED: &str = "The colour emoji did not load.";

fn place_of(h: &H, t: &str) -> Rect {
    h.state().p.tiles().into_iter().find(|(s, _)| *s == t).unwrap_or_else(|| panic!("{t} is on the screen")).1
}

/// The search in Special characters shows a row of emoji too.
#[test]
fn the_other_halfs_emoji_need_their_pictures_too() {
    let mut h = window();
    h.state_mut().pictures = Pictures::Missing;
    frame(&mut h, vec![]);
    frame(&mut h, vec![]);
    assert!(!h.state().p.shows_emoji() && h.query_by_label(NOT_LOADED).is_none(), "characters alone need none");
    search(&mut h, "star");
    assert!(h.state().p.half() == Half::Characters && h.state().p.listed().contains(&"⭐"));
    assert!(h.state().p.shows_emoji() && h.query_by_label(NOT_LOADED).is_some());
    click(&mut h, "Try again");
    assert_eq!(h.state().out, [Answer::Retry]);
    search(&mut h, "e acute");
    assert!(!h.state().p.shows_emoji() && h.query_by_label(NOT_LOADED).is_none());
    h.state_mut().p.close();
    assert!(!h.state().p.shows_emoji());
}

/// The fetch is tried again by itself, so nothing on the screen may move under a hand that is about to click.
#[test]
fn no_emoji_moves_when_their_pictures_fail_are_fetched_again_or_come() {
    // At the top, in a search, and at the very end of the list.
    for (what, tile) in [("top", "😀"), ("search", "⭐"), ("end", "🏴󠁧󠁢󠁷󠁬󠁳󠁿")] {
        let mut h = emoji_window();
        // Who goes to the end while the words are there sees a list that is longer by their room.
        h.state_mut().pictures = if what == "end" { Pictures::Missing } else { Pictures::Coming };
        match what {
            "search" => search(&mut h, "star"),
            "end" => {
                let at = h.state().p.rect().unwrap().center();
                frame(&mut h, vec![Event::PointerMoved(at)]);
                h.input_mut().events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -1.0e6),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Modifiers::NONE,
                });
                h.run_steps(30);
            }
            _ => frame(&mut h, vec![]),
        }
        let before = place_of(&h, tile);
        assert!(before.is_positive(), "{what}: {before:?}");
        for now in [Pictures::Missing, Pictures::Again, Pictures::Missing, Pictures::Again, Pictures::Here] {
            h.state_mut().pictures = now;
            h.run_steps(3);
            assert_eq!(place_of(&h, tile).left_top(), before.left_top(), "{what}: {now:?}");
            let words = h.query_by_label(NOT_LOADED).is_some();
            assert_eq!(words, now == Pictures::Missing, "{what}: {now:?}");
            assert_eq!(h.query_by_label("Loading the colour emoji again…").is_some(), now == Pictures::Again, "{what}: {now:?}");
        }
    }
}

/// Tab goes from the search into the list and back. The switch, the hand and the X are for the pointer.
#[test]
fn tab_goes_between_the_search_and_the_list_and_nowhere_else() {
    let tab = |h: &mut H, m: Modifiers| {
        frame(h, vec![key(Key::Tab, m), up(Key::Tab)]);
        frame(h, vec![]);
        assert!(h.state().p.has_keyboard(), "never nobody's");
        assert_eq!(h.ctx.memory(|m| m.focused()), Some(Picker::box_id()));
    };
    let mut h = emoji_window();
    let first = h.state().p.listed()[0];
    for m in [Modifiers::NONE, Modifiers::SHIFT] {
        assert_eq!(h.state().p.marked(), None);
        tab(&mut h, m);
        assert_eq!(h.state().p.marked(), Some(first), "the first of the list");
        frame(&mut h, vec![key(Key::ArrowRight, Modifiers::NONE)]);
        assert_ne!(h.state().p.marked(), Some(first), "the arrows walk on");
        tab(&mut h, m);
        assert_eq!(h.state().p.marked(), None, "back in the box");
    }
    tab(&mut h, Modifiers::NONE);
    frame(&mut h, vec![text("tea")]);
    frame(&mut h, vec![]);
    assert_eq!((h.state().p.query(), h.state().p.marked(), h.state().left.as_str()), ("tea", Some("☕"), ""));
    // Tab and the next key in one frame.
    frame(&mut h, vec![key(Key::Tab, Modifiers::NONE), key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(h.state().out, [emoji_answer("☕")]);
}

#[test]
fn after_tab_escape_closes_and_the_next_letter_is_the_pages() {
    for tabs in 0..6 {
        for together in [false, true] {
            let mut h = emoji_window();
            let mut keys: Vec<Event> = (0..tabs).flat_map(|_| [key(Key::Tab, Modifiers::NONE), up(Key::Tab)]).collect();
            if !together {
                for e in keys.drain(..) {
                    frame(&mut h, vec![e]);
                }
            }
            keys.push(key(Key::Escape, Modifiers::NONE));
            frame(&mut h, keys);
            assert!(!h.state().p.is_open(), "{tabs} {together}");
            frame(&mut h, vec![text("x")]);
            assert_eq!(h.state().left, "x", "{tabs} {together}");
        }
    }
}

/// The keyboard can also come from somewhere else on the page (Tab in a box there).
#[test]
fn the_keyboard_on_the_switch_or_the_x_is_the_searchs() {
    for label in ["Emoji", "Special characters", "Close"] {
        let mut h = emoji_window();
        let release = press_on(&mut h, "😀");
        frame(&mut h, vec![release]);
        assert!(!h.state().p.has_keyboard());
        h.get(By::new().role(egui::accesskit::Role::Button).label(label)).focus();
        h.run_steps(2);
        assert!(h.state().p.has_keyboard(), "{label}");
        frame(&mut h, vec![text("uk")]);
        assert_eq!((h.state().p.query(), h.state().left.as_str()), ("uk", ""), "{label}");
    }
}

/// The mouse goes down at `at`, moves by `by` and comes up there, each in its own frame.
fn press_move_release(h: &mut H, at: egui::Pos2, by: egui::Vec2) {
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    for e in [Event::PointerMoved(at), button(at, true), Event::PointerMoved(at + by), button(at + by, false)] {
        frame(h, vec![e]);
    }
    frame(h, vec![]);
}

fn top_button(h: &H, label: &str) -> Rect {
    h.get(By::new().role(egui::accesskit::Role::Button).label(label)).rect()
}

#[test]
fn a_click_that_slips_still_switches_and_the_panel_stays() {
    // 0: the same without movement.
    for slip in [0.0, 2.0] {
        for edge in [false, true] {
            let mut h = emoji_window();
            let panel = h.state().p.rect();
            for (label, half) in [("Special characters", Half::Characters), ("Emoji", Half::Emoji)] {
                let b = top_button(&h, label);
                // Also just inside the edge, where the free part of the row is near.
                let at = if edge { pos2(b.right() - 3.0, b.center().y) } else { b.center() };
                press_move_release(&mut h, at, vec2(slip, 0.0));
                assert_eq!((h.state().p.half(), h.state().p.rect()), (half, panel), "{label}, moved by {slip}, at the edge: {edge}");
            }
            frame(&mut h, vec![text("s")]);
            assert_eq!((h.state().p.query(), h.state().left.as_str()), ("s", ""), "the letter goes into the search");
        }
    }
}

#[test]
fn a_click_that_slips_on_the_x_still_closes() {
    for slip in [0.0, 2.0] {
        let mut h = emoji_window();
        let at = top_button(&h, "Close").center();
        press_move_release(&mut h, at, vec2(slip, 0.0));
        assert!(!h.state().p.is_open(), "moved by {slip}");
    }
    // Pressed and then thought better of: the panel stays where it is, and open.
    let mut h = emoji_window();
    let panel = h.state().p.rect();
    let at = top_button(&h, "Close").center();
    press_move_release(&mut h, at, vec2(0.0, 60.0));
    assert_eq!((h.state().p.is_open(), h.state().p.rect()), (true, panel));
}

#[test]
fn a_press_beside_the_buttons_moves_the_panel() {
    let mut h = emoji_window();
    let panel = h.state().p.rect().expect("open");
    let free = (top_button(&h, "Special characters").right() + top_button(&h, "Close").left()) / 2.0;
    let at = pos2(free, top_button(&h, "Close").center().y);
    press_move_release(&mut h, at, vec2(40.0, 30.0));
    assert_eq!(h.state().p.rect(), Some(panel.translate(vec2(40.0, 30.0))));
    assert_eq!(h.state().p.half(), Half::Emoji);
}
