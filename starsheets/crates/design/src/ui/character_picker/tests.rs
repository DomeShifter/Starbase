//! The character picker's own rules: the search, where it opens, and whose the keyboard is.
use super::*;
use egui::{Modifiers, Pos2};
use egui_kittest::Harness;

const PLACES: [(f32, f32); 3] = [(1200.0, 700.0), (1200.0, 900.0), (1920.0, 1080.0)];

fn first(query: &str) -> &'static str {
    let l = special_characters();
    l.search(query, &[]).first().map_or("(nothing)", |i| l.entries[*i as usize].text)
}

/// What a person types, and what must come first.
const FINDS: &[(&str, &str)] = &[
    ("e acute", "é"),
    ("E ACUTE", "é"),
    ("é", "é"),
    ("É", "É"),
    ("e grave", "è"),
    ("e circumflex", "ê"),
    ("umlaut", "ä"),
    ("u umlaut", "ü"),
    ("o diaeresis", "ö"),
    ("n tilde", "ñ"),
    ("spanish", "ñ"),
    ("c cedilla", "ç"),
    ("a ring", "å"),
    ("polish", "ł"),
    ("eszett", "ß"),
    ("thorn", "þ"),
    ("long dash", "—"),
    ("em dash", "—"),
    ("en dash", "–"),
    ("dash", "–"),
    ("ellipsis", "…"),
    ("three dots", "…"),
    ("bullet", "•"),
    ("middle dot", "·"),
    ("dagger", "†"),
    ("double dagger", "‡"),
    ("section", "§"),
    ("paragraph", "¶"),
    ("pilcrow", "¶"),
    ("copyright", "©"),
    ("registered", "®"),
    ("trademark", "™"),
    ("speech marks", "“"),
    ("prime", "′"),
    ("interrobang", "‽"),
    ("numero", "№"),
    ("per mille", "‰"),
    ("plus minus", "±"),
    ("plus or minus", "±"),
    ("times", "×"),
    ("multiply", "×"),
    ("divide", "÷"),
    ("minus", "−"),
    ("less than or equal", "≤"),
    ("at least", "≥"),
    ("not equal", "≠"),
    ("approximately", "≈"),
    ("infinity", "∞"),
    ("square root", "√"),
    ("sum", "∑"),
    ("delta", "δ"),
    ("half", "½"),
    ("1/2", "½"),
    ("quarter", "¼"),
    ("third", "⅓"),
    ("degree", "°"),
    ("degrees", "°"),
    ("squared", "²"),
    ("cubed", "³"),
    ("chi", "χ"),
    ("chi squared", "χ²"),
    ("chi square", "χ²"),
    ("eta", "η"),
    ("eta squared", "η²"),
    ("r squared", "R²"),
    ("x bar", "x̄"),
    ("p hat", "p̂"),
    ("alpha", "α"),
    ("beta", "β"),
    ("mu", "μ"),
    ("mean", "μ"),
    ("sigma", "σ"),
    ("rho", "ρ"),
    ("omega", "ω"),
    ("capital omega", "Ω"),
    ("therefore", "∴"),
    ("empty set", "∅"),
    ("schwa", "ə"),
    ("glottal stop", "ʔ"),
    ("esh", "ʃ"),
    ("eth", "ð"),
    ("theta", "θ"),
    ("pound", "£"),
    ("sterling", "£"),
    ("euro", "€"),
    ("yen", "¥"),
    ("right arrow", "→"),
    ("arrow", "→"),
    ("implies", "⇒"),
    ("equilibrium", "⇌"),
    ("tick", "✓"),
    ("check mark", "✓"),
    ("cross mark", "✗"),
    ("ballot", "✗"),
    ("star", "★"),
    ("solid star", "★"),
    ("heart", "♥"),
    ("music", "♪"),
    ("nbsp", "\u{A0}"),
    ("non-breaking space", "\u{A0}"),
    ("soft hyphen", "\u{AD}"),
    ("zero width space", "\u{200B}"),
    ("U+00B0", "°"),
    ("u+2260", "≠"),
    ("00B0", "°"),
    ("0x00B0", "°"),
    ("qwertyuiop", "(nothing)"),
];

#[test]
fn each_search_word_finds_its_character_first() {
    let wrong: Vec<_> = FINDS.iter().filter(|(q, want)| first(q) != *want).map(|(q, want)| format!("{q}: {want} expected, {}", first(q))).collect();
    assert!(FINDS.len() >= 90);
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}

#[test]
fn every_typed_word_must_begin_a_word() {
    let l = special_characters();
    let all = |q: &str| l.search(q, &[]);
    assert!(all("cute").iter().all(|i| !l.entries[*i as usize].name.contains("acute")), "not from the middle of a word");
    assert!(all("e acute qwerty").is_empty(), "every word counts");
    assert!(all("   ").is_empty());
    let recent = [l.find("—").unwrap()];
    assert_eq!(l.search("dash", &recent)[0], recent[0], "among equally good ones the recent one is first");
    assert_eq!(l.entries[l.search("en dash", &recent)[0] as usize].text, "–", "but a better find stays before it");
}

#[test]
fn the_lists_are_whole() {
    let l = special_characters();
    assert!(l.entries.len() > 3_700, "{}", l.entries.len());
    let names: Vec<&str> = l.tabs.iter().map(|t| t.name).collect();
    assert_eq!(
        names,
        ["Punctuation", "Maths and statistics", "Greek", "Phonetic", "Accented letters", "Currency", "Arrows", "Shapes and ticks", "Cyrillic"]
    );
    for t in &l.tabs {
        assert!(t.items.len() >= 20, "{}: {}", t.name, t.items.len());
        assert!(l.find(t.icon).is_some(), "{}: its button's character", t.name);
    }
    assert!(Half::Characters.often_used().len() == RECENT);
    let empty: Vec<_> = l.entries.iter().filter(|e| e.name.trim().is_empty() || e.text.is_empty()).collect();
    assert!(empty.is_empty(), "{empty:?}");
    let unseen = |c: char| c.is_whitespace() || c.is_control() || crate::settings::invisible(c);
    for e in &l.entries {
        assert_eq!(e.text.chars().all(unseen) || e.text == "\u{2011}", e.about.is_some(), "{:?} {}", e.text, e.name);
    }
}

#[test]
fn it_never_opens_over_the_caret_and_always_inside_the_window() {
    let mut seen = 0;
    for (w, h) in PLACES {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
        // With and without the Comments panel, which takes the right of the page.
        for right in [0.0, 340.0] {
            let page = Rect::from_min_max(pos2(0.0, 150.0), pos2(w - right, h - 24.0));
            for x in [page.left() + 2.0, page.center().x - 200.0, page.center().x, page.center().x + 200.0, page.right() - 20.0] {
                for line in [16.0, 60.0] {
                    let mut y = page.top();
                    while y + line <= page.bottom() {
                        let caret = Rect::from_min_size(pos2(x, y), vec2(2.0, line));
                        let r = place(window, page, Some(caret));
                        let at = format!("window {w}x{h}, comments {right}, caret {caret:?}: {r:?}");
                        assert!(!covers(r, caret), "over the caret: {at}");
                        assert!(window.contains_rect(r), "outside: {at}");
                        assert!(r.height() >= LEAST_HEIGHT && r.height() <= HEIGHT && r.width() == WIDTH, "{at}");
                        seen += 1;
                        y += 7.0;
                    }
                }
            }
        }
    }
    assert!(seen > 2_000, "{seen}");
    // The order of the places: under it, then above it, then beside it.
    let window = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0));
    let page = Rect::from_min_max(pos2(0.0, 150.0), pos2(1200.0, 876.0));
    let at = |y: f32| place(window, page, Some(Rect::from_min_size(pos2(300.0, y), vec2(2.0, 20.0))));
    assert_eq!(at(200.0).top(), 228.0);
    assert_eq!(at(800.0).bottom(), 792.0);
    let small = Rect::from_min_max(pos2(0.0, 150.0), pos2(1200.0, 676.0));
    let beside = place(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 700.0)), small, Some(Rect::from_min_size(pos2(300.0, 400.0), vec2(2.0, 20.0))));
    assert_eq!(beside.left(), 310.0, "on the side with more room");
}

/// The picker over nothing: what it answers, and what it leaves for the page.
pub(super) struct Win {
    pub(super) p: Picker,
    pub(super) out: Vec<Answer>,
    pub(super) left: String,
    pub(super) epoch: u64,
    pub(super) missing: &'static str,
    pub(super) no_place: Option<&'static str>,
    /// The header's name box, while a name is being changed.
    pub(super) name: Option<String>,
    pub(super) recent: Vec<String>,
    pub(super) tone: u8,
    pub(super) pictures: Pictures,
    /// What the panel had drawn in the last frame.
    pub(super) painted: std::cell::RefCell<Vec<String>>,
}

pub(super) fn window() -> Harness<'static, Win> {
    let win = Win {
        p: Picker::default(),
        out: Vec::new(),
        left: String::new(),
        epoch: 1,
        missing: "",
        no_place: None,
        name: None,
        recent: Vec::new(),
        tone: 0,
        pictures: Pictures::Here,
        painted: Default::default(),
    };
    let mut h = Harness::builder().with_size(vec2(1200.0, 900.0)).build_ui_state(
        |ui, w: &mut Win| {
            let ctx = ui.ctx().clone();
            w.p.before(&ctx);
            let missing = w.missing;
            let no_place = w.no_place;
            let page = Rect::from_min_max(pos2(0.0, 150.0), pos2(1200.0, 876.0));
            let painted = std::mem::take(&mut w.painted);
            painted.borrow_mut().clear();
            let answers = w.p.show(
                &ctx,
                Host {
                    look: Look::pick(false),
                    nothing: "No character found",
                    no_font: "No font has this character",
                    recent: [&w.recent, &[]],
                    tone: w.tone,
                    pictures: w.pictures,
                    epoch: w.epoch,
                    can_draw: &|t| !missing.contains(t),
                    paint: &mut |_, _, _, t, _, _| painted.borrow_mut().push(t.to_string()),
                    shortcut: &|_| None,
                    caret: Some(Rect::from_min_size(pos2(300.0, 200.0), vec2(2.0, 20.0))),
                    page,
                    escape: true,
                    no_place,
                },
            );
            w.painted = painted;
            w.out.extend(answers);
            if w.name.is_some() {
                crate::header::name_box(ui, "Report", &mut w.name, 300.0, true, egui::Color32::BLACK);
                return;
            }
            if !w.p.has_keyboard() {
                for e in ctx.input(|i| i.events.clone()) {
                    match e {
                        Event::Text(t) => w.left.push_str(&t),
                        Event::Key { key: Key::Enter, pressed: true, .. } => w.left.push('\n'),
                        _ => {}
                    }
                }
            }
        },
        win,
    );
    h.step();
    h.state_mut().p.open(Half::Characters);
    h
}

pub(super) fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

pub(super) fn up(key: Key) -> Event {
    Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }
}

pub(super) fn frame(h: &mut Harness<'static, Win>, events: Vec<Event>) {
    h.input_mut().events.extend(events);
    h.step();
}

pub(super) fn text(t: &str) -> Event {
    Event::Text(t.into())
}

fn insert(t: &str) -> Answer {
    Answer::Insert(t.into(), Half::Characters)
}

/// Presses on the first tile that shows `t` and gives back the release.
pub(super) fn press_on(h: &mut Harness<'static, Win>, t: &str) -> Event {
    let at = h.state().p.tiles().into_iter().find(|(s, _)| *s == t).expect("on the screen").1.center();
    let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    frame(h, vec![Event::PointerMoved(at)]);
    frame(h, vec![button(true)]);
    button(false)
}

#[test]
fn letters_in_the_first_frame_are_the_search() {
    let mut h = window();
    frame(&mut h, vec![text("tick")]);
    assert_eq!(h.state().left, "", "not one letter is left for the page");
    // egui measures a new panel in its first frame; the letters are in the box in the next one.
    frame(&mut h, vec![]);
    assert_eq!(h.state().p.query(), "tick");
    assert_eq!(h.state().p.marked(), Some("✓"));
}

#[test]
fn the_enter_that_chose_the_menu_row_picks_nothing() {
    let mut h = window();
    frame(&mut h, vec![key(Key::Enter, Modifiers::NONE), text("ti")]);
    frame(&mut h, vec![]);
    assert!(h.state().p.is_open() && h.state().out.is_empty(), "{:?}", h.state().out);
    assert_eq!(h.state().p.query(), "ti");
}

#[test]
fn enter_takes_the_first_find_of_the_text_now_in_the_box() {
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("tick")]);
    // The search is written over and Enter follows in the same frame.
    frame(&mut h, vec![key(Key::A, Modifiers::COMMAND), text("e acute"), key(Key::Enter, Modifiers::NONE), text("s")]);
    assert_eq!(h.state().out, [insert("é")]);
    assert!(!h.state().p.is_open());
    assert_eq!(h.state().left, "s", "what follows Enter is the page's");
}

#[test]
fn a_held_enter_picks_once_and_types_nothing() {
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("tick")]);
    frame(&mut h, vec![key(Key::Enter, Modifiers::NONE)]);
    for _ in 0..5 {
        frame(&mut h, vec![key(Key::Enter, Modifiers::NONE)]);
    }
    assert_eq!((h.state().out.as_slice(), h.state().left.as_str()), ([insert("✓")].as_slice(), ""));
    // Let go and pressed again, it is an ordinary Enter.
    frame(&mut h, vec![up(Key::Enter)]);
    frame(&mut h, vec![key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(h.state().left, "\n");
}

#[test]
fn enter_in_an_empty_box_picks_nothing() {
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![key(Key::Enter, Modifiers::NONE)]);
    assert!(h.state().p.is_open() && h.state().out.is_empty() && h.state().p.has_keyboard());
}

#[test]
fn shift_enter_stays_and_the_next_word_replaces_the_search() {
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("tick")]);
    frame(&mut h, vec![key(Key::Enter, Modifiers::SHIFT), text("degree")]);
    frame(&mut h, vec![up(Key::Enter)]);
    assert_eq!(h.state().p.query(), "degree");
    frame(&mut h, vec![key(Key::Enter, Modifiers::SHIFT)]);
    assert_eq!(h.state().out, [insert("✓"), insert("°")]);
    assert!(h.state().p.is_open() && h.state().p.has_keyboard());
    assert_eq!(h.state().left, "");
}

#[test]
fn a_click_picks_and_the_page_has_the_keyboard() {
    let mut h = window();
    frame(&mut h, vec![]);
    let release = press_on(&mut h, "±");
    frame(&mut h, vec![release, text("5")]);
    frame(&mut h, vec![text("6")]);
    assert_eq!(h.state().out, [insert("±")]);
    assert_eq!(h.state().left, "56", "from the same frame on");
    assert_eq!(h.state().p.query(), "");
    assert!(h.state().p.is_open() && !h.state().p.has_keyboard());
}

#[test]
fn a_click_and_enter_in_one_frame_pick_once() {
    for click_first in [true, false] {
        let mut h = window();
        frame(&mut h, vec![]);
        frame(&mut h, vec![text("equal")]);
        let marked = h.state().p.marked().expect("the first find");
        assert_ne!(marked, "≠", "the two would pick different ones");
        let release = press_on(&mut h, "≠");
        let enter = key(Key::Enter, Modifiers::NONE);
        frame(&mut h, if click_first { vec![release, enter] } else { vec![enter, release] });
        frame(&mut h, vec![]);
        // Whichever came first picks. The Enter after a click is the page's own, once; the click after
        // an Enter (which closed the panel) is nobody's.
        let (picked, page) = if click_first { ("≠", "\n") } else { (marked, "") };
        assert_eq!((h.state().out.as_slice(), h.state().left.as_str()), ([insert(picked)].as_slice(), page), "click first {click_first}");
    }
}

#[test]
fn letters_typed_in_the_page_before_a_click_go_in_before_the_character() {
    let mut h = window();
    frame(&mut h, vec![]);
    let release = press_on(&mut h, "±");
    frame(&mut h, vec![release]);
    let release = press_on(&mut h, "×");
    frame(&mut h, vec![text("a"), release, text("b")]);
    assert_eq!((h.state().out.len(), h.state().left.as_str()), (1, "a"), "the letter first");
    frame(&mut h, vec![]);
    assert_eq!(h.state().out, [insert("±"), insert("×")]);
    assert_eq!(h.state().left, "ab");
}

fn often() -> Vec<&'static str> {
    let l = special_characters();
    Half::Characters.often_used().into_iter().map(|i| l.entries[i as usize].text).collect()
}

#[test]
fn the_arrows_walk_through_the_list_and_back() {
    let mut h = window();
    let marked = |h: &Harness<'static, Win>| h.state().p.marked();
    let press = |h: &mut Harness<'static, Win>, k| frame(h, vec![key(k, Modifiers::NONE), up(k)]);
    frame(&mut h, vec![]);
    assert_eq!(marked(&h), None);
    press(&mut h, Key::ArrowDown);
    assert_eq!(marked(&h), Some(often()[0]));
    press(&mut h, Key::ArrowRight);
    press(&mut h, Key::ArrowDown);
    assert_eq!(marked(&h), Some(often()[PER_ROW + 1]));
    press(&mut h, Key::ArrowDown);
    assert_eq!(marked(&h), Some("—"), "the next part, same column");
    press(&mut h, Key::ArrowUp);
    press(&mut h, Key::ArrowUp);
    press(&mut h, Key::ArrowUp);
    assert_eq!(marked(&h), None, "in the box again");
    // Several in one frame, then Enter.
    frame(&mut h, vec![key(Key::ArrowDown, Modifiers::NONE), key(Key::ArrowRight, Modifiers::NONE), key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(h.state().out, [insert(often()[1])]);
}

#[test]
fn typing_in_the_list_goes_on_in_the_search() {
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("e")]);
    frame(&mut h, vec![key(Key::ArrowDown, Modifiers::NONE), key(Key::ArrowRight, Modifiers::NONE)]);
    frame(&mut h, vec![text(" acute")]);
    assert_eq!(h.state().p.query(), "e acute");
    assert_eq!(h.state().p.marked(), Some("é"));
}

#[test]
fn escape_empties_the_search_then_closes() {
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("tick")]);
    frame(&mut h, vec![key(Key::Escape, Modifiers::NONE), up(Key::Escape), text("st")]);
    assert_eq!(h.state().p.query(), "st", "typed after it, in the emptied box");
    frame(&mut h, vec![key(Key::Escape, Modifiers::NONE), up(Key::Escape)]);
    assert!(h.state().p.is_open() && h.state().p.has_keyboard());
    frame(&mut h, vec![key(Key::Escape, Modifiers::NONE), up(Key::Escape), text("x")]);
    assert!(!h.state().p.is_open());
    assert_eq!((h.state().left.as_str(), h.state().out.len()), ("x", 0));
}

#[test]
fn escape_in_the_page_closes_and_loses_no_letter() {
    let mut h = window();
    frame(&mut h, vec![]);
    let release = press_on(&mut h, "±");
    frame(&mut h, vec![release]);
    frame(&mut h, vec![text("a"), key(Key::Escape, Modifiers::NONE), text("b")]);
    assert!(!h.state().p.is_open());
    assert_eq!(h.state().left, "ab");
}

#[test]
fn undo_is_the_pages_until_something_is_typed_in_the_box() {
    let mut h = window();
    let z = || key(Key::Z, Modifiers::COMMAND);
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("tick")]);
    frame(&mut h, vec![z()]);
    assert!(h.state().out.is_empty(), "the box's own: {:?}", h.state().out);
    frame(&mut h, vec![key(Key::A, Modifiers::COMMAND), text("tick")]);
    frame(&mut h, vec![key(Key::Enter, Modifiers::SHIFT), up(Key::Enter)]);
    frame(&mut h, vec![z()]);
    assert_eq!(h.state().out, [insert("✓"), Answer::Undo], "nothing typed since the pick");
    frame(&mut h, vec![key(Key::Y, Modifiers::COMMAND)]);
    assert_eq!(h.state().out.last(), Some(&Answer::Redo));
    // Only what was picked from the box: the second Undo would be the page's own typing.
    for _ in 0..3 {
        frame(&mut h, vec![z()]);
    }
    assert_eq!(h.state().out, [insert("✓"), Answer::Undo, Answer::Redo, Answer::Undo]);
}

#[test]
fn a_late_font_leaves_the_marked_one_and_the_search_alone() {
    let mut h = window();
    h.state_mut().missing = "→⇒↦";
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("right")]);
    let marked = h.state().p.marked();
    let before = h.state().p.listed().len();
    assert!(!h.state().p.listed().contains(&"→"), "what can't be drawn is not offered");
    frame(&mut h, vec![key(Key::ArrowDown, Modifiers::NONE), key(Key::ArrowRight, Modifiers::NONE)]);
    let second = h.state().p.marked();
    assert_ne!(marked, second);
    h.state_mut().missing = "";
    h.state_mut().epoch = 2;
    frame(&mut h, vec![]);
    assert!(h.state().p.listed().len() > before, "the font's characters are there now");
    assert_eq!(h.state().p.marked(), second);
    assert_eq!(h.state().p.query(), "right");
}

#[test]
fn a_code_no_font_has_says_so() {
    use egui_kittest::kittest::Queryable;
    let mut h = window();
    h.state_mut().missing = "\u{13000}";
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("U+13000")]);
    frame(&mut h, vec![]);
    assert!(h.query_by_label("No font has this character").is_some());
    frame(&mut h, vec![key(Key::A, Modifiers::COMMAND), text("qwertyuiop")]);
    frame(&mut h, vec![]);
    assert!(h.query_by_label("No character found").is_some());
    // A character that is not in the list but can be drawn is found by its code.
    frame(&mut h, vec![key(Key::A, Modifiers::COMMAND), text("U+13001"), key(Key::Enter, Modifiers::NONE)]);
    assert_eq!(h.state().out, [insert("\u{13001}")]);
}

#[test]
fn nothing_found_leaves_no_earlier_character_below() {
    use egui_kittest::kittest::Queryable;
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("tick")]);
    frame(&mut h, vec![]);
    assert!(h.query_by_label("U+2713").is_some());
    frame(&mut h, vec![text("qqqq")]);
    frame(&mut h, vec![]);
    assert!(h.query_by_label("No character found").is_some());
    assert!(h.query_by_label("U+2713").is_none());
}

#[test]
fn a_tab_jumps_and_follows() {
    use egui_kittest::kittest::{By, NodeT, Queryable};
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![]);
    let on =
        |h: &Harness<'static, Win>| {
            let l = special_characters();
            l.tabs.iter().map(|t| t.name).chain(["Often used"]).find(|n| {
                h.get(By::new().role(egui::accesskit::Role::Tab).label(n)).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
            })
        };
    for t in &special_characters().tabs {
        h.get(By::new().role(egui::accesskit::Role::Tab).label(t.name)).click();
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(on(&h), Some(t.name));
        let first = special_characters().entries[t.items[0] as usize].text;
        assert!(h.state().p.tiles().iter().any(|(s, r)| *s == first && r.height() > 30.0), "{}: {first} is in view", t.name);
        assert!(h.state().p.has_keyboard(), "the search keeps the keyboard");
    }
    let drawn = h.state().p.tiles().len();
    assert!(drawn < 120, "only the rows in view are drawn: {drawn}");
}

#[test]
fn undo_in_the_box_just_opened_asks_nothing_of_the_page() {
    let mut h = window();
    frame(&mut h, vec![]);
    for k in [Key::Z, Key::Y] {
        frame(&mut h, vec![key(k, Modifiers::COMMAND)]);
    }
    assert!(h.state().out.is_empty(), "{:?}", h.state().out);
}

#[test]
fn with_no_place_for_it_a_pick_only_says_so() {
    let mut h = window();
    h.state_mut().no_place = Some("Click in the text first");
    frame(&mut h, vec![]);
    frame(&mut h, vec![text("tick")]);
    for m in [Modifiers::NONE, Modifiers::SHIFT] {
        frame(&mut h, vec![key(Key::Enter, m), up(Key::Enter)]);
        let p = &h.state().p;
        assert_eq!((p.refusal(), p.is_open(), p.query()), (Some("Click in the text first"), true, "tick"));
    }
    assert!(h.state().out.is_empty());
    frame(&mut h, vec![text("s")]);
    assert_eq!(h.state().p.refusal(), None, "gone with the next key");
}

/// A press outside the header's name box ends it, but not one on a character that goes into the name.
#[test]
fn the_name_box_stays_open_for_a_character() {
    let mut h = window();
    frame(&mut h, vec![]);
    frame(&mut h, vec![]);
    h.state_mut().name = Some("Report".into());
    let press = |h: &mut Harness<'static, Win>, at: egui::Pos2| {
        let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for e in [Event::PointerMoved(at), button(true), button(false)] {
            frame(h, vec![e]);
        }
    };
    let tile = h.state().p.tiles()[0].1.center();
    press(&mut h, tile);
    assert!(h.state().name.is_some(), "a character");
    assert_eq!(h.state().out.len(), 1);
    let search = h.state().p.rect().unwrap().min + vec2(200.0, 66.0);
    press(&mut h, search);
    assert!(h.state().name.is_none(), "the search box takes the keyboard, so the name is done");
}
