//! Card 706: whether a tab that was away hears that no cell moved meanwhile (Welcome `since`), on a real
//! room with the web app's own queue. The page's tests play the same answers (`since_answers.json`,
//! back_again_tests.rs of the app).
use super::*;
use serde_json::Value as Json;

fn answers() -> Json {
    serde_json::from_str(include_str!("../../sync/src/since_answers.json")).unwrap()
}

/// Runs the commands of a list in the file: `[["cell.set", {…}], …]`.
fn does(list: &Json, mut run: impl FnMut(&str, Json)) {
    for op in list.as_array().unwrap() {
        run(op[0].as_str().unwrap(), op[1].clone());
    }
}

/// The room of one case, with Ada and Ben in it.
fn room(all: &Json, case: &Json) -> (Shared, String, Person, Person) {
    let mut s = new_session();
    for list in [&all["start"], &case["setup"]] {
        does(list, |id, p| drop(s.execute(id, p).unwrap()));
    }
    let (app, file) = serve(&s);
    let (a, b) = (Person::new(&app, &file, "ada"), Person::new(&app, &file, "ben"));
    (app, file, a, b)
}

fn said(p: &Person) -> Json {
    serde_json::to_value(p.since).unwrap()
}

/// The file holds what this server really says.
#[test]
fn since_answers_are_the_ones_the_page_is_tested_with() {
    let all = answers();
    let mut wrong = Vec::new();
    for case in all["cases"].as_array().unwrap() {
        let (app, file, mut a, mut b) = room(&all, case);
        assert!(a.since.is_none(), "control: she was not away");
        a.drops(&app, &file);
        does(&case["ops"], |id, p| b.runs(id, &p));
        b.settle(&app, &file);
        a.joins(&app, &file, "ada");
        if said(&a) != case["since"] {
            wrong.push(format!("{}: {}, not {}", case["name"], said(&a), case["since"]));
        }
        assert_eq!(shows(&a.s.active().unwrap().wb), shows(&app.rooms.live_workbook(&file).unwrap()), "{}", case["name"]);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Her own row went in, and the connection was lost before she heard so: what she sees counts in other
/// rows than the room does, so nothing is said. The time after, all is known again.
#[test]
fn since_says_nothing_of_her_own_row_whose_answer_was_lost() {
    let all = answers();
    let (app, file, mut a, _b) = room(&all, &all["cases"][0]);
    a.does(&vec![("home.insertRows", json!({ "rows": "6:6" }))]);
    a.sends(&app, &file);
    app.rooms.live_workbook(&file).expect("the room has it");
    a.drops(&app, &file);
    a.joins(&app, &file, "ada");
    assert_eq!((said(&a), a.q.is_empty()), (Json::Null, true), "it went in");
    a.drops(&app, &file);
    a.joins(&app, &file, "ada");
    assert_eq!(said(&a), json!("nothing_moved"), "nothing happened since");
}

/// A tab from before this was sent doesn't say what it has, and one that names a revision this room never
/// had can't be placed: both are told nothing.
#[test]
fn since_is_not_sent_to_a_tab_that_does_not_ask() {
    let all = answers();
    let (app, file, mut a, mut b) = room(&all, &all["cases"][0]);
    a.drops(&app, &file);
    b.does(&vec![("cell.set", json!({ "cell": "B6", "input": "ben" }))]);
    b.settle(&app, &file);
    for (tab, last) in [("older", None), ("elsewhere", Some(1_000_000))] {
        let (out, mut heard) = unbounded_channel();
        let client = format!("{tab}-1");
        app.rooms.send(&app, &file, RoomMsg::Join { client, tab: tab.into(), user: None, can_edit: true, out, have: None, last, line: None });
        app.rooms.live_workbook(&file).expect("the room answers");
        let welcome: Json = serde_json::from_str(&heard.try_recv().unwrap()).unwrap();
        assert_eq!((welcome["t"].as_str(), welcome["c"].get("since")), (Some("welcome"), None), "{tab}");
    }
}
