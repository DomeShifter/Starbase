//! Card 595, part 1A: two people, or a person and our own tool, change the board's fields and what
//! cards hold in them at the same time. Boards are written as the file has them.

use serde_json::{Value, json};

use super::kanban_model::{Board, Card, merge::merge};
use super::kanban_save::{self, Commit};

fn card(uid: u64, title: &str, values: Value) -> Value {
    json!({"uid": uid, "title": title, "number": uid, "description": "", "label": "", "due": "", "checklist": [], "values": values})
}

fn fields() -> Value {
    json!([
        {"id": "stage", "name": "Stage", "kind": "select", "options": [{"id": "s1", "name": "building"}, {"id": "s2", "name": "in review"}, {"id": "s3", "name": "final check"}]},
        {"id": "place", "name": "Place", "kind": "multi", "options": [{"id": "p1", "name": "Drive"}, {"id": "p2", "name": "Docs"}, {"id": "p3", "name": "Sheets"}]},
        {"id": "note", "name": "Note", "kind": "text"}, {"id": "size", "name": "Size", "kind": "number"}, {"id": "day", "name": "Day", "kind": "date"},
        {"id": "who", "name": "Who", "kind": "person"}, {"id": "web", "name": "Web", "kind": "link"}, {"id": "ok", "name": "Seen", "kind": "tick"},
        {"id": "new", "name": "Newer", "kind": "from the future"},
    ])
}

fn board(columns: Value) -> Value {
    // With the ids every page gives columns on reading.
    let columns = columns.as_array().unwrap();
    let ids = starsheets_sync::boardcolumns::ids(&columns.iter().map(|c| (0, c[0].as_str().unwrap())).collect::<Vec<_>>(), &[]);
    let columns: Vec<Value> = columns.iter().zip(ids).map(|(c, id)| json!({"uid": id, "name": c[0], "limit": null, "cards": c[1]})).collect();
    json!({"columns": columns, "numbering": true, "last_number": 9, "archive": [], "fields": fields()})
}

fn one(title: &str, values: Value) -> Value {
    board(json!([["To do", [card(1, title, values)]]]))
}

fn read(v: &Value) -> Board {
    serde_json::from_value(v.clone()).unwrap()
}

/// The merged board as the file will have it, and the clashes.
fn merged(base: &Value, mine: &Value, theirs: &Value) -> (Value, Vec<String>) {
    let m = merge(&read(base), &read(mine), &read(theirs));
    (serde_json::to_value(&m.board).unwrap(), m.conflicts)
}

fn values(v: &Value) -> Value {
    v["columns"][0]["cards"][0]["values"].clone()
}

/// Ada changes the title while the other side changes only a value, either way round: both stay.
#[test]
fn a_title_and_a_value_changed_at_once_both_stay() {
    let base = one("a", json!({"stage": ["s1"]}));
    let (title, stage) = (one("a, better", json!({"stage": ["s1"]})), one("a", json!({"stage": ["s2"], "note": "x"})));
    for (mine, theirs) in [(&title, &stage), (&stage, &title)] {
        let (got, clashes) = merged(&base, mine, theirs);
        assert_eq!(got["columns"][0]["cards"][0]["title"], "a, better");
        assert_eq!(values(&got), json!({"stage": ["s2"], "note": "x"}));
        assert!(clashes.is_empty());
    }
}

/// A card dragged to another column while its value is set: it arrives with the new value. So does
/// one put in the archive.
#[test]
fn a_dragged_card_keeps_a_value_set_meanwhile() {
    let base = board(json!([["To do", [card(1, "a", json!({}))]], ["Done", []]]));
    let set = board(json!([["To do", [card(1, "a", json!({"stage": ["s2"]}))]], ["Done", []]]));
    let dragged = board(json!([["To do", []], ["Done", [card(1, "a", json!({}))]]]));
    for (mine, theirs) in [(&dragged, &set), (&set, &dragged)] {
        let (got, _) = merged(&base, mine, theirs);
        assert_eq!(got["columns"][0]["cards"], json!([]), "{got}");
        assert_eq!(got["columns"][1]["cards"][0]["values"], json!({"stage": ["s2"]}), "{got}");
    }
    let mut archived = dragged.clone();
    archived["archive"] = archived["columns"][1]["cards"].take();
    archived["columns"][1]["cards"] = json!([]);
    let (got, _) = merged(&base, &archived, &set);
    assert_eq!(got["archive"][0]["values"], json!({"stage": ["s2"]}), "{got}");
}

/// Different fields of one card: both sides' changes. The same tags field: theirs, with what I added
/// and without what I took off. A tick box can't clash.
#[test]
fn each_field_is_merged_by_itself() {
    let base = one("a", json!({"place": ["p1", "p2"], "note": "x", "size": 1, "ok": false}));
    let mine = one("a", json!({"place": ["p2", "p3"], "note": "x", "size": 2, "ok": true}));
    let theirs = one("a", json!({"place": ["p1", "p2", "p9"], "note": "y", "size": 1, "ok": false, "day": "2026-12-24"}));
    let (got, clashes) = merged(&base, &mine, &theirs);
    assert_eq!(values(&got), json!({"place": ["p2", "p9", "p3"], "note": "y", "size": 2, "ok": true, "day": "2026-12-24"}));
    assert!(clashes.is_empty() && got["columns"][0]["cards"][0]["description"] == "");
    // Ticked here, unticked there from no value at all.
    let (got, clashes) = merged(&one("a", json!({})), &one("a", json!({"ok": true})), &one("a", json!({"ok": false})));
    assert!(values(&got)["ok"] == true && clashes.is_empty());
}

/// The same field changed differently: mine stays, theirs stands in the card's text, in words.
#[test]
fn a_real_clash_keeps_mine_and_tells_theirs_in_words() {
    for (field, was, my, their, said) in [
        (
            "stage",
            json!(["s1"]),
            json!(["s2"]),
            json!(["s3"]),
            "[Clash] Stage: someone else changed it to \"final check\" at the same time. Yours (\"in review\") is kept.",
        ),
        (
            "note",
            json!("x"),
            json!("mine"),
            json!("theirs"),
            "[Clash] Note: someone else changed it to \"theirs\" at the same time. Yours (\"mine\") is kept.",
        ),
        ("size", json!(1), json!(2), json!(12.5), "[Clash] Size: someone else changed it to \"12.5\" at the same time. Yours (\"2\") is kept."),
        (
            "day",
            Value::Null,
            json!("2026-12-24"),
            json!("2026-12-25"),
            "[Clash] Day: someone else changed it to \"2026-12-25\" at the same time. Yours (\"2026-12-24\") is kept.",
        ),
        (
            "who",
            Value::Null,
            json!({"id": "u1", "name": "Ada"}),
            json!({"id": "u2", "name": "Ben"}),
            "[Clash] Who: someone else changed it to \"Ben\" at the same time. Yours (\"Ada\") is kept.",
        ),
        (
            "web",
            json!("a.org"),
            json!(""),
            json!("b.org"),
            "[Clash] Web: someone else changed it to \"b.org\" at the same time. Yours (\"\") is kept.",
        ),
        ("new", json!(1), json!(2), json!(3), "[Clash] Newer: someone else changed it to \"3\" at the same time. Yours (\"2\") is kept."),
        (
            "stage",
            json!(["s1"]),
            json!(["s2"]),
            json!(["gone"]),
            "[Clash] Stage: someone else changed it to \"Unknown tag\" at the same time. Yours (\"in review\") is kept.",
        ),
    ] {
        let of = |v: &Value| one("a", json!({ field: v }));
        let (got, clashes) = merged(&of(&was), &of(&my), &of(&their));
        let c = &got["columns"][0]["cards"][0];
        assert_eq!(c["description"].as_str(), Some(said));
        assert_eq!((&c["values"][field], clashes), (&my, vec!["a".to_string()]), "{field}");
        // Both the same: nothing to say.
        let (got, clashes) = merged(&of(&was), &of(&my), &of(&my));
        assert!(clashes.is_empty() && got["columns"][0]["cards"][0]["description"] == "", "{field}");
    }
}

/// Both work on the list of fields: a renamed one, a new tag, a new field, a colour, an order and
/// what a newer version wrote on the board all stay.
#[test]
fn the_list_of_fields_is_merged_by_id() {
    let base = one("a", json!({}));
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["fields"][0]["name"] = json!("How far");
    mine["fields"][1]["options"].as_array_mut().unwrap().push(json!({"id": "m1", "name": "Slides"}));
    mine["fields"][1]["options"].as_array_mut().unwrap().swap(0, 1);
    mine["fields"].as_array_mut().unwrap().push(json!({"id": "mf", "name": "Mine", "kind": "text"}));
    theirs["fields"][0]["front"] = json!(true);
    theirs["fields"][1]["options"][2]["colour"] = json!(4);
    theirs["fields"][1]["options"].as_array_mut().unwrap().push(json!({"id": "t1", "name": "Notes"}));
    theirs["fields"].as_array_mut().unwrap().push(json!({"id": "tf", "name": "Theirs", "kind": "text"}));
    mine["later"] = json!({"x": 1});
    let (got, _) = merged(&base, &mine, &theirs);
    assert_eq!((&got["fields"][0]["name"], &got["fields"][0]["front"], &got["later"]), (&json!("How far"), &json!(true), &json!({"x": 1})));
    let tags: Vec<&str> = got["fields"][1]["options"].as_array().unwrap().iter().map(|o| o["id"].as_str().unwrap()).collect();
    assert_eq!(tags, ["p2", "p1", "p3", "t1", "m1"]);
    assert_eq!(got["fields"][1]["options"][2]["colour"], 4);
    let ids: Vec<&str> = got["fields"].as_array().unwrap().iter().skip(9).map(|f| f["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["tf", "mf"]);
}

/// A tag's colour is one of three things: absent (automatic), "none" or a number; "stand out" is
/// beside it. Each goes through a save and a merge, also back to automatic, and a field that was
/// deleted comes back with what cards hold in it.
#[test]
fn how_a_tag_looks_is_kept_and_merged() {
    let mut base = one("a", json!({"stage": ["s1"]}));
    base["fields"][0]["options"][0]["colour"] = json!("none");
    base["fields"][0]["options"][1]["colour"] = json!(4);
    base["fields"][0]["deleted"] = json!("2026-12-24T10:00:00Z");
    assert_eq!(serde_json::to_value(read(&base)).unwrap()["fields"], base["fields"], "a save keeps it");
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["fields"][0]["options"][0].as_object_mut().unwrap().remove("colour");
    mine["fields"][0]["options"][2]["colour"] = json!("none");
    mine["fields"][0].as_object_mut().unwrap().remove("deleted");
    theirs["fields"][0]["options"][0]["stand_out"] = json!(true);
    theirs["fields"][0]["options"][1]["colour"] = json!("none");
    theirs["fields"][0]["front"] = json!(true);
    for (a, b) in [(&mine, &theirs), (&theirs, &mine)] {
        let (got, _) = merged(&base, a, b);
        let f = &got["fields"][0];
        assert!(f.get("deleted").is_none() && f["front"] == true && values(&got) == json!({"stage": ["s1"]}), "{f}");
        let tags = &f["options"];
        assert!(tags[0].get("colour").is_none() && tags[0]["stand_out"] == true, "{tags}");
        assert_eq!((&tags[1]["colour"], &tags[2]["colour"]), (&json!("none"), &json!("none")));
    }
}

/// Both make a tag of the same name: one tag, and my cards have it. A tag that was there before
/// is never taken for it.
#[test]
fn the_same_new_tag_on_both_sides_becomes_one() {
    let base = one("a", json!({}));
    let (mut mine, mut theirs) = (one("a", json!({"place": ["m1", "p1"]})), base.clone());
    mine["fields"][1]["options"].as_array_mut().unwrap().push(json!({"id": "m1", "name": "Slides "}));
    theirs["fields"][1]["options"].as_array_mut().unwrap().push(json!({"id": "t1", "name": "slides"}));
    let (got, _) = merged(&base, &mine, &theirs);
    assert_eq!(values(&got)["place"], json!(["t1", "p1"]));
    assert_eq!(got["fields"][1]["options"].as_array().map(Vec::len), Some(4), "{got}");
    // Theirs was new too, but they have deleted it again: mine is not hidden in it.
    let mut dropped = theirs.clone();
    dropped["fields"][1]["options"][3]["deleted"] = json!("2026-12-24T10:00:00Z");
    let (got, _) = merged(&base, &mine, &dropped);
    assert_eq!(values(&got)["place"], json!(["m1", "p1"]));
    assert!(got["fields"][1]["options"].as_array().unwrap().iter().any(|o| o["id"] == "m1" && o.get("deleted").is_none()), "{got}");
    // I deleted Drive and made a new Drive: my new one stays mine.
    let mut again = one("a", json!({"place": ["m1"]}));
    again["fields"][1]["options"][0]["deleted"] = json!("2026-12-24T10:00:00Z");
    again["fields"][1]["options"].as_array_mut().unwrap().push(json!({"id": "m1", "name": "Drive"}));
    let (got, _) = merged(&base, &again, &theirs);
    assert_eq!(values(&got)["place"], json!(["m1"]));
}

/// One deletes the field, the other fills it in: it stays deleted, what was filled in stays too.
#[test]
fn a_deleted_field_stays_deleted_and_keeps_what_was_filled_in() {
    let base = one("a", json!({}));
    let mut gone = base.clone();
    gone["fields"][0]["deleted"] = json!("2026-12-24T10:00:00Z");
    let used = one("a", json!({"stage": ["s1"]}));
    for (mine, theirs) in [(&used, &gone), (&gone, &used)] {
        let (got, _) = merged(&base, mine, theirs);
        assert_eq!(got["fields"][0]["deleted"], "2026-12-24T10:00:00Z");
        assert_eq!(values(&got), json!({"stage": ["s1"]}));
    }
}

/// A card from before ids gets a tag: still one card, with the tag.
#[test]
fn a_tag_on_a_card_without_an_id_does_not_double_it() {
    let of = |uid: u64, values: Value| {
        let mut c = card(uid, "old", values);
        if uid == 0 {
            c.as_object_mut().unwrap().remove("uid");
        }
        c["number"] = json!(3);
        board(json!([["To do", [c]]]))
    };
    let (base, tagged) = (of(0, json!({})), of(0, json!({"stage": ["s1"]})));
    for (mine, theirs) in [(&tagged, &base), (&base, &tagged), (&of(7, json!({})), &tagged), (&of(7, json!({"stage": ["s1"]})), &base)] {
        let (got, _) = merged(&base, mine, theirs);
        assert_eq!(got["columns"][0]["cards"].as_array().map(Vec::len), Some(1), "{got}");
        assert_eq!(values(&got), json!({"stage": ["s1"]}));
    }
}

/// The server's dates are nobody's change: they come along, my delete still works, nothing clashes.
#[test]
fn stamps_are_not_a_change() {
    let base = one("a", json!({}));
    let mut stamped = base.clone();
    stamped["columns"][0]["cards"][0]["changed"] = json!({"at": "2026-12-24T10:00:00Z", "by": "ben", "by_id": "u2"});
    let mut binned = board(json!([["To do", []]]));
    binned["bin"] = json!([card(1, "a", json!({}))]);
    let (got, _) = merged(&base, &binned, &stamped);
    assert_eq!((&got["columns"][0]["cards"], got["bin"].as_array().map(Vec::len)), (&json!([]), Some(1)), "{got}");
    let mut mine = one("a, better", json!({}));
    mine["columns"][0]["cards"][0]["changed"] = json!({"at": "1999-01-01T10:00:00Z", "by": "me", "by_id": "u1"});
    let (got, _) = merged(&base, &mine, &stamped);
    assert_eq!(got["columns"][0]["cards"][0]["changed"]["by"], "ben");
}

/// Columns: a setting nobody knows here survives a save and a merge, two settings of one column
/// changed at once both stay, and after somebody moved a column nothing lands on another one.
#[test]
fn columns_keep_every_setting_and_their_own_cards() {
    let base = board(json!([["A", []], ["B", [card(1, "a", json!({}))]], ["C", []]]));
    let mut known = base.clone();
    known["columns"][1]["later"] = json!([1]);
    assert_eq!(serde_json::to_value(read(&known)).unwrap()["columns"], known["columns"], "a save keeps it");
    let mut mine = base.clone();
    mine["columns"][1]["name"] = json!("Busy");
    mine["columns"][1]["limit"] = json!(3);
    let (got, _) = merged(&base, &mine, &known);
    assert_eq!((&got["columns"][1]["name"], &got["columns"][1]["limit"], &got["columns"][1]["later"]), (&json!("Busy"), &json!(3), &json!([1])));
    // They moved C to the front; I renamed B and put a card in C.
    let mut moved = base.clone();
    let c = moved["columns"].as_array_mut().unwrap().pop().unwrap();
    moved["columns"].as_array_mut().unwrap().insert(0, c);
    let mut mine = base.clone();
    mine["columns"][1]["limit"] = json!(3);
    mine["columns"][2]["cards"] = json!([card(2, "new", json!({}))]);
    let names = |v: &Value| {
        v["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| format!("{}:{}:{}", c["name"].as_str().unwrap(), c["limit"], c["cards"].as_array().unwrap().len()))
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&merged(&base, &mine, &moved).0), ["C:null:1", "A:null:0", "B:3:1"]);
    // I moved C and took A away; they changed the card in B.
    let mut mine = moved.clone();
    mine["columns"].as_array_mut().unwrap().remove(1);
    let mut theirs = base.clone();
    theirs["columns"][1]["cards"][0]["title"] = json!("b");
    assert_eq!(names(&merged(&base, &mine, &theirs).0), ["C:null:0", "B:null:1"]);
    // Both took away another empty one: a board keeps a column.
    let two = board(json!([["A", []], ["C", []]]));
    let (a, c) = (board(json!([["A", []]])), board(json!([["C", []]])));
    assert_eq!(names(&merged(&two, &a, &c).0).len(), 1);
    // My new column was saved, but the answer was lost: not two of them.
    let mut new = base.clone();
    new["columns"].as_array_mut().unwrap().push(json!({"name": "D", "limit": null, "cards": [card(3, "d", json!({}))]}));
    assert_eq!(names(&merged(&base, &new, &new).0), ["A:null:0", "B:null:1", "C:null:0", "D:null:1"]);
}

/// The columns of a board: name and the titles in it.
fn columns(v: &Value) -> Vec<String> {
    let titles = |c: &Value| c["cards"].as_array().unwrap().iter().map(|card| card["title"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    v["columns"].as_array().unwrap().iter().map(|c| format!("{}:{}", c["name"].as_str().unwrap(), titles(c).join("+"))).collect()
}

/// They took away the empty column I put a card in: the column comes back with my card (card 536),
/// which never lands in another one.
#[test]
fn a_card_put_in_a_column_they_removed_brings_it_back() {
    let base = board(json!([["A", []], ["B", []], ["C", []]]));
    for (at, want) in [(0, ["A:new", "B:", "C:"]), (2, ["A:", "B:", "C:new"])] {
        let (mut mine, mut theirs) = (base.clone(), base.clone());
        mine["columns"][at]["cards"] = json!([card(1, "new", json!({}))]);
        theirs["columns"].as_array_mut().unwrap().remove(at);
        assert_eq!(columns(&merged(&base, &mine, &theirs).0), want);
    }
}

/// Both moved the same card: it stays where the saved board has it. A column I took away while they
/// put a card in it stays, with that card.
#[test]
fn a_card_they_moved_stays_there_and_a_column_they_filled_stays() {
    let base = board(json!([["A", [card(1, "a", json!({}))]], ["B", []], ["C", []]]));
    let at = |place: usize| {
        let mut b = base.clone();
        let taken = b["columns"][0]["cards"].take();
        b["columns"][0]["cards"] = json!([]);
        b["columns"][place]["cards"] = taken;
        b
    };
    assert_eq!(columns(&merged(&base, &at(1), &at(2)).0), ["A:", "B:", "C:a"]);
    let mut mine = base.clone();
    mine["columns"].as_array_mut().unwrap().remove(1);
    let mut theirs = base.clone();
    theirs["columns"][1]["cards"] = json!([card(2, "b", json!({}))]);
    assert_eq!(columns(&merged(&base, &mine, &theirs).0), ["A:a", "B:b", "C:"]);
}

/// A change to only a value is a change: the card window saves it, and a new card with only a value
/// is not empty. Stamps are none.
#[test]
fn a_change_to_only_a_value_is_saved() {
    let mut b = read(&one("a", json!({"stage": ["s1"]})));
    let with = |c: &Card, key: &str, v: Value| {
        let mut c = c.clone();
        c.extra.insert(key.into(), v);
        c
    };
    let c = b.columns[0].cards[0].clone();
    let mut editor = (0, Some(0), 0, with(&c, "changed", json!({"by": "x"})));
    assert_eq!(kanban_save::commit_card(&mut b, &mut editor), Commit::Unchanged);
    let mut editor = (0, Some(0), 0, with(&c, "values", json!({"stage": ["s2"]})));
    assert_eq!(kanban_save::commit_card(&mut b, &mut editor), Commit::Saved);
    assert_eq!(b.columns[0].cards[0].extra["values"], json!({"stage": ["s2"]}));
    let mut new = (0, None, 0, with(&Card::default(), "values", json!({"stage": []})));
    assert_eq!(kanban_save::commit_card(&mut b, &mut new), Commit::Nothing);
    let mut new = (0, None, 0, with(&Card::default(), "values", json!({"stage": ["s1"]})));
    assert_eq!(kanban_save::commit_card(&mut b, &mut new), Commit::Saved);
}

/// Somebody types in an open card while its value is set elsewhere: the window has both.
#[test]
fn an_open_card_takes_a_value_set_elsewhere() {
    let (old, new) = (read(&one("a", json!({}))), read(&one("a", json!({"stage": ["s2"]}))));
    let base = old.columns[0].cards[0].clone();
    let typed = Card { title: "a, typing".into(), ..base.clone() };
    let placed = kanban_save::place_open_card(Some(&old), &new, (0, Some(0), 0, typed), Some(&base));
    let card = placed.editor.unwrap().3;
    assert_eq!((card.title.as_str(), &card.extra["values"], placed.clash), ("a, typing", &json!({"stage": ["s2"]}), None));
}

/// Restoring next to a live card with the same text but another value never drops the Bin's copy.
#[test]
fn restore_keeps_a_bin_copy_with_other_values() {
    for (live, left) in [(json!({"stage": ["s2"]}), 2), (json!({"stage": ["s1"]}), 1)] {
        let mut b = one("a", live);
        b["bin"] = json!([card(1, "a", json!({"stage": ["s1"]}))]);
        let mut b = read(&b);
        super::kanban_bin::restore_from_bin(&mut b, 0);
        assert_eq!(b.columns[0].cards.len(), left);
    }
}

/// A board without fields is written as before, byte for byte, also after a merge.
#[test]
fn a_board_without_fields_is_saved_as_before() {
    let text = r#"{"columns":[{"name":"To do","limit":null,"cards":[{"uid":5,"title":"a","number":3,"description":"d","label":"l","due":"","checklist":[[true,"x"]]}]},{"name":"Done","limit":2,"colour":[1,2,3],"cards":[]}],"numbering":true,"last_number":3,"archive":[]}"#;
    let b: Board = serde_json::from_str(text).unwrap();
    assert_eq!(serde_json::to_string(&b).unwrap(), text);
    assert_eq!(serde_json::to_string(&merge(&b, &b, &b).board).unwrap(), text);
}

fn notes(base: &Value, mine: &Value, theirs: &Value) -> Vec<String> {
    merge(&read(base), &read(mine), &read(theirs)).notes
}

/// Undo on "Changes saved" takes back what was changed in the window and leaves what somebody else
/// changed on the card since: a value, a tag among mine, a line of text, a tick.
#[test]
fn undo_takes_back_my_change_only() {
    let card_of = |v: Value| -> Card { serde_json::from_value(v).unwrap() };
    let mut before = card(1, "a", json!({"stage": ["s1"], "place": ["p1"]}));
    before["description"] = json!("one\n\ntwo");
    before["checklist"] = json!([[false, "x"], [false, "y"]]);
    let mut after = before.clone();
    after["title"] = json!("a, better");
    after["values"] = json!({"stage": ["s1"], "place": ["p1", "p2"], "size": 3});
    after["description"] = json!("one, mine\n\ntwo");
    after["checklist"] = json!([[true, "x"], [false, "y"]]);
    let mut now = after.clone();
    now["values"] = json!({"stage": ["s2"], "place": ["p1", "p2", "p3"], "size": 3});
    now["description"] = json!("one, mine\n\ntwo, theirs");
    now["changed"] = json!({"by": "ben"});
    let mut b = one("a", json!({}));
    b["columns"][0]["cards"][0] = now;
    let mut b = read(&b);
    let undo = |after: &Value| kanban_save::CardUndo { uid: 1, before: Some(card_of(before.clone())), after: card_of(after.clone()) };
    assert!(kanban_save::undo_card(&mut b, undo(&after)));
    let got = serde_json::to_value(&b.columns[0].cards[0]).unwrap();
    assert_eq!((&got["title"], &got["description"]), (&json!("a"), &json!("one\n\ntwo, theirs")));
    assert_eq!(got["values"], json!({"stage": ["s2"], "place": ["p1", "p3"]}));
    assert_eq!((&got["checklist"], &got["changed"]["by"]), (&before["checklist"], &json!("ben")));
    // They changed the title I had changed: theirs stays.
    b.columns[0].cards[0].title = "theirs".into();
    assert!(kanban_save::undo_card(&mut b, undo(&after)));
    assert_eq!(b.columns[0].cards[0].title, "theirs");
    // Nobody else touched it: exactly as it was.
    let mut alone = one("a", json!({}));
    alone["columns"][0]["cards"][0] = after.clone();
    let mut b = read(&alone);
    assert!(kanban_save::undo_card(&mut b, undo(&after)));
    assert_eq!(serde_json::to_value(&b.columns[0].cards[0]).unwrap(), before);
}

/// What was not used, or was used on something deleted, is said by name. Nothing else is.
#[test]
fn a_name_not_used_and_a_deleted_field_are_said() {
    let base = board(json!([["A", [card(1, "a", json!({}))]], ["B", []]]));
    let with = |change: &dyn Fn(&mut Value)| {
        let mut b = base.clone();
        change(&mut b);
        b
    };
    let named = |name: &str| {
        with(&|b| {
            b["fields"][0]["name"] = json!(name);
            b["fields"][1]["options"][0]["name"] = json!(name);
            b["columns"][1]["name"] = json!(name);
        })
    };
    let said = notes(&base, &named("Mine"), &named("Theirs")).join("|");
    for (what, was) in [("field", "Stage"), ("tag", "Drive"), ("column", "B")] {
        assert!(
            said.contains(&format!("the {what} \u{201c}{was}\u{201d} to \u{201c}Theirs\u{201d}"))
                && said.contains("Your name \u{201c}Mine\u{201d} was not used."),
            "{what}: {said}"
        );
    }
    assert!(notes(&base, &named("Same"), &named("Same")).is_empty() && notes(&base, &named("Mine"), &base).is_empty());
    let used = with(&|b| b["columns"][0]["cards"][0]["values"] = json!({"note": "x", "place": ["p2"]}));
    let gone = with(&|b| {
        b["fields"][2]["deleted"] = json!("2026-12-24T10:00:00Z");
        b["fields"][1]["options"][1]["deleted"] = json!("2026-12-24T10:00:00Z");
    });
    let said = notes(&base, &used, &gone).join("|");
    assert!(said.contains("deleted the field \u{201c}Note\u{201d}") && said.contains("deleted the tag \u{201c}Docs\u{201d}"), "{said}");
    assert!(notes(&base, &gone, &used).is_empty() && notes(&base, &with(&|b| b["columns"][0]["cards"][0]["title"] = json!("b")), &gone).is_empty());
}

/// The card that is open goes along when a tag both made becomes one.
#[test]
fn an_open_card_follows_a_folded_tag() {
    let base = one("a", json!({}));
    let (mut mine, mut theirs) = (base.clone(), base.clone());
    mine["fields"][1]["options"].as_array_mut().unwrap().push(json!({"id": "m1", "name": "Slides"}));
    theirs["fields"][1]["options"].as_array_mut().unwrap().push(json!({"id": "t1", "name": "Slides"}));
    let m = merge(&read(&base), &read(&mine), &read(&theirs));
    let mut open: Card = serde_json::from_value(card(1, "a", json!({"place": ["t1", "m1", "p1"], "note": "m1"}))).unwrap();
    m.folded.apply(&mut open);
    assert_eq!(open.extra["values"], json!({"place": ["t1", "p1"], "note": "m1"}));
}
