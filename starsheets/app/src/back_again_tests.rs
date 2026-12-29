//! Card 706: Ada's connection was away for a moment, and the server says that no cell moved meanwhile
//! (Welcome `since`): the cell she was typing in stays hers. Where it says nothing, `place_tests.rs` has the rule. What the server says is in `since_answers.json`, which its own test
//! `since_answers_are_the_ones_the_page_is_tested_with` keeps true.
use super::*;

/// Ada is on `from`, `open`: typing there. Ben does what the case called `what` says while she is away. Where
/// her place is then, what Enter does with what she typed, and whether she is told to look.
fn back_again(what: &str, from: &str, to: &str, end: End, open: bool) -> Result<(), String> {
    let all: Json = serde_json::from_str(include_str!("../../crates/sync/src/since_answers.json")).unwrap();
    let case = all["cases"].as_array().unwrap().iter().find(|c| c["name"] == what).unwrap_or_else(|| panic!("{what}"));
    let list = |of: &Json| of.as_array().unwrap().iter().map(|op| (op[0].as_str().unwrap().to_string(), op[1].clone())).collect::<Vec<_>>();
    let mut server = session();
    for (id, p) in list(&all["start"]).into_iter().chain(list(&case["setup"])) {
        server.execute(&id, p).unwrap();
    }
    let mut room = Room::with(server);
    room.click(CellRef::parse(from).unwrap());
    if open {
        room.keys("hers");
    }
    for (id, p) in list(&case["ops"]) {
        room.ben_does(&id, p);
    }
    let since: Option<sync::Since> = serde_json::from_value(case["since"].clone()).unwrap();
    let whole = copy(&room.server);
    room.gets(None, |q, s, seq| q.welcome(s, seq, whole, &Default::default()).since(since));
    room.frame();
    let at = room.at().1;
    let mut want = cells(&wb(&room.server));
    let mut bar: Vec<String> = (end == Looks).then(|| LOOK.to_string()).into_iter().collect();
    if open {
        room.ada.key_press(egui::Key::Enter);
        room.ada.run_steps(3);
        room.sends();
        match end {
            Enters => drop(want.insert((room.at().0, to.into()), "hers".into())),
            _ => bar.push(moved("hers")),
        }
    }
    let told = crate::arrived::texts();
    match (cells(&wb(&room.server)) == want, at == to, told == bar) {
        (true, true, true) => Ok(()),
        (file, _, _) => Err(format!("{what}, open {open}: the file is right {file}, she is at {at}, not {to}, told {told:?}, not {bar:?}")),
    }
}

/// Every case is tried, so that one run shows all that is wrong.
fn all_of(cases: &[(&str, &str, &str, End)]) {
    let tried = cases.iter().flat_map(|(what, from, to, end)| [false, true].map(|open| back_again(what, from, to, *end, open)));
    let wrong: Vec<String> = tried.filter_map(Result::err).collect();
    assert!(wrong.is_empty(), "{}", wrong.join(" || "));
}

/// Card 401's check, part 7: she types in the first empty rows, and Ben fills a cell meanwhile.
#[test]
fn back_again_after_ben_typed() {
    all_of(&[
        ("a value a row higher", "B7", "B7", Enters),
        ("a value beside her", "B7", "B7", Enters),
        ("a value in the row above, in another column", "B7", "B7", Enters),
        ("a value in another column", "B7", "B7", Enters),
        ("a filter put on and kept as a filter view", "B7", "B7", Enters),
    ]);
}

/// No cell moved, but the comment on hers did, and it may be what she was writing about.
#[test]
fn back_again_after_the_comment_on_her_cell_was_cut_away() {
    all_of(&[("her cell's comment cut away", "B7", "B7", Parks)]);
}

/// Another row may stand at her place, and what is around it doesn't tell: what she typed is shown, never entered there.
#[test]
fn back_again_after_a_row_that_cannot_be_seen() {
    all_of(&[("a row put in among equal rows", "B8", "B8", Looks), ("a row taken out among equal rows", "B8", "B8", Looks)]);
}

/// As before card 706: a row put in among empty ones leaves the whole sheet as she saw it. Her words go where she
/// typed them, with the same rows above and below, and there is nothing to look for.
#[test]
fn back_again_after_an_empty_row_that_changed_nothing_to_see() {
    all_of(&[("a row put in above, in the empty part", "B7", "B7", Enters)]);
}

/// Cells moved, or the server can't tell: she is told to look.
#[test]
fn back_again_after_what_the_server_cannot_say() {
    all_of(&[("a sort", "B7", "B7", Looks), ("cut and pasted", "B7", "B7", Looks), ("the sheet renamed", "B7", "B7", Looks)]);
}
