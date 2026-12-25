//! Card 595, part 1A, through the real routes: what a save may do to a board's own fields and to the
//! dates of its cards, with the header (a page or tool that knows fields) and without it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "tests")]

use super::notes_bin_items_tests::two;
use super::tests::{post, send};
use super::*;

const KNOWS: (&str, &str) = ("x-kanban-fields", "1");

struct Site {
    app: Shared,
    ip: String,
    ann: String,
    bob: String,
    id: String,
}

fn card(uid: u64, title: &str) -> Value {
    let mut c = json!({"title": title, "number": uid, "description": "", "label": "", "due": "", "checklist": []});
    if uid != 0 {
        c["uid"] = json!(uid);
    }
    c
}

fn with(mut card: Value, more: Value) -> Value {
    for (k, v) in more.as_object().unwrap() {
        card[k] = v.clone();
    }
    card
}

fn board(columns: Value) -> Value {
    let columns: Vec<Value> = columns.as_array().unwrap().iter().map(|c| json!({"name": c[0], "limit": null, "cards": c[1]})).collect();
    json!({"columns": columns, "numbering": true, "last_number": 9, "archive": []})
}

fn stage() -> Value {
    json!([{"id": "f1", "name": "Stage", "kind": "select", "options": [{"id": "o1", "name": "building"}, {"id": "o2", "name": "in review"}]}])
}

impl Site {
    /// Ann's board, which bob may edit.
    async fn new(board: &Value) -> Self {
        let (app, ip, ann, bob) = two().await;
        let r = send(&app, &ip, "POST", "/api/files?name=Fields.kanban&as_is=1", &ann, &[], serde_json::to_vec(board).unwrap()).await;
        assert!(r.status < 300, "{:?}", r.json);
        let id = r.json["id"].as_str().unwrap().to_string();
        let g = post(&app, &ip, &format!("/api/files/{id}/sharing"), &ann, json!({"people": {"bob": "edit"}})).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        Self { app, ip, ann, bob, id }
    }

    async fn get(&self) -> (Value, String) {
        let r = send(&self.app, &self.ip, "GET", &format!("/api/files/{}", self.id), &self.ann, &[], vec![]).await;
        assert_eq!(r.status, 200);
        (serde_json::from_slice(&r.bytes).unwrap(), r.headers[header::ETAG].to_str().unwrap().trim_matches('"').to_string())
    }

    async fn read(&self) -> Value {
        self.get().await.0
    }

    /// Saves as a page does: over the version it read. Returns the stored board.
    async fn save(&self, who: &str, board: &Value, knows: bool) -> Value {
        let version = self.get().await.1;
        let headers = [("if-match", version.as_str()), KNOWS];
        let headers = if knows { &headers[..] } else { &headers[..1] };
        let r = send(&self.app, &self.ip, "PUT", &format!("/api/files/{}", self.id), who, headers, serde_json::to_vec(board).unwrap()).await;
        assert_eq!(r.status, 200, "{:?}", r.json);
        self.read().await
    }

    async fn op(&self, who: &str, uid: u64, what: &str) -> u16 {
        let at = self.read().await["bin"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["uid"] == uid)
            .and_then(|c| c["binned"].as_str().map(str::to_string));
        let q = at.map(|at| format!("?binned={}", at.replace(':', "%3A"))).unwrap_or_default();
        post(&self.app, &self.ip, &format!("/api/files/{}/kanban/{uid}/{what}{q}", self.id), who, json!({})).await.status
    }
}

fn values(v: &str) -> Value {
    json!({"values": {"f1": [v]}})
}

/// A tab from before fields saves the board: it can't change or drop fields and values, on a card
/// in a column, in the archive, without an id, going to the Bin, or coming back from it.
#[tokio::test]
async fn a_save_without_the_header_keeps_fields_and_values() {
    let mut start = board(json!([["To do", [with(card(1, "a"), values("o1")), with(card(2, "b"), values("o1")), {
        "title": "old", "number": 3, "description": "", "label": "", "due": "", "checklist": [], "values": {"f1": ["o2"]}}]], ["Done", []]]));
    start["fields"] = stage();
    start["archive"] = json!([with(card(4, "d"), values("o2"))]);
    start["bin"] = json!([with(
        card(5, "e"),
        json!({"values": {"f1": ["o1"]}, "binned": "2026-12-20T10:00:00Z", "deleted_by": "ann", "deleted_by_id": "x", "from": "To do"})
    )]);
    let s = Site::new(&start).await;
    // Card 1 edited with an old value, 2 deleted, 3 without values, 4 without; no fields; 5 restored.
    let mut sent = board(json!([["To do", [with(card(1, "a edited"), values("o9")), card(0, "old")]], ["Done", [card(5, "e")]]]));
    sent["columns"][0]["cards"][1]["number"] = json!(3);
    sent["archive"] = json!([card(4, "d")]);
    sent["bin"] = json!([card(2, "b")]);
    let got = s.save(&s.bob, &sent, false).await;
    assert_eq!(got["fields"], stage());
    let cards = &got["columns"][0]["cards"];
    assert_eq!((&cards[0]["title"], &cards[0]["values"]), (&json!("a edited"), &json!({"f1": ["o1"]})));
    assert_eq!(cards[1]["values"], json!({"f1": ["o2"]}), "a card without an id: {got}");
    assert_eq!(got["archive"][0]["values"], json!({"f1": ["o2"]}));
    assert_eq!((&got["bin"][0]["title"], &got["bin"][0]["values"]), (&json!("b"), &json!({"f1": ["o1"]})), "on its way to the Bin: {got}");
    assert_eq!(got["bin"].as_array().map(Vec::len), Some(1));
    assert_eq!(got["columns"][1]["cards"][0]["values"], json!({"f1": ["o1"]}), "back from the Bin: {got}");
    // Fields made up without the header are not taken on a board that has none.
    let s = Site::new(&board(json!([["To do", [card(1, "a")]]]))).await;
    let mut sent = board(json!([["To do", [with(card(1, "a"), values("o1"))]]]));
    sent["fields"] = stage();
    let got = s.save(&s.bob, &sent, false).await;
    assert!(got.get("fields").is_none() && got["columns"][0]["cards"][0].get("values").is_none(), "{got}");
}

/// With the header what is sent counts: a new value, one taken off, a renamed field. The same for
/// a new version put in the file's place on purpose.
#[tokio::test]
async fn a_save_that_knows_fields_changes_them() {
    let mut start = board(json!([["To do", [with(card(1, "a"), values("o1")), with(card(2, "b"), values("o1"))]]]));
    start["fields"] = stage();
    let s = Site::new(&start).await;
    let mut sent = board(json!([["To do", [with(card(1, "a"), values("o2")), card(2, "b")]]]));
    sent["fields"] = stage();
    sent["fields"][0]["name"] = json!("How far");
    for on_purpose in [false, true] {
        let got = if on_purpose {
            assert_eq!(s.save(&s.ann, &start, true).await["fields"], stage(), "back to the start");
            let r =
                send(&s.app, &s.ip, "PUT", &format!("/api/files/{}", s.id), &s.ann, &[("if-match", "*")], serde_json::to_vec(&sent).unwrap()).await;
            assert_eq!(r.status, 200);
            s.read().await
        } else {
            s.save(&s.bob, &sent, true).await
        };
        assert_eq!(got["fields"][0]["name"], "How far");
        assert_eq!(got["columns"][0]["cards"][0]["values"], json!({"f1": ["o2"]}));
        assert!(got["columns"][0]["cards"][1].get("values").is_none(), "{got}");
    }
}

/// A card from before ids gets its id and another title in one save (what the page does): without
/// the header its value stays, and it gets no made-up "Created".
#[tokio::test]
async fn an_old_card_edited_as_it_gets_its_id_is_still_that_card() {
    let old =
        with(json!({"title": "old", "description": "", "label": "", "due": "", "checklist": []}), json!({"number": 3, "values": {"f1": ["o1"]}}));
    let unnumbered = json!({"title": "older", "description": "", "label": "", "due": "", "checklist": []});
    let mut start = board(json!([["To do", [old]]]));
    start["fields"] = stage();
    let s = Site::new(&start).await;
    let mut sent = board(json!([["To do", [with(card(77, "old, edited"), json!({"number": 3}))]]]));
    sent["fields"] = stage();
    let got = s.save(&s.bob, &sent, false).await;
    let c = &got["columns"][0]["cards"][0];
    assert_eq!((&c["values"], &c["title"]), (&json!({"f1": ["o1"]}), &json!("old, edited")));
    assert!(c.get("made").is_none(), "its Created was not recorded: {c}");
    assert_eq!(c["changed"]["by"], "bob");
    // Nothing says which card it was: then no date is better than a wrong one.
    let s = Site::new(&board(json!([["To do", [unnumbered]]]))).await;
    let mut edited = card(78, "older, edited");
    edited["number"] = Value::Null;
    let got = s.save(&s.bob, &board(json!([["To do", [edited]]])), true).await;
    assert!(got["columns"][0]["cards"][0].get("made").is_none(), "{got}");
}

fn at_of(card: &Value, key: &str) -> i64 {
    crate::notes::stamp_secs(card[key]["at"].as_str().unwrap_or("")).unwrap_or(0)
}

/// Dates come from the server alone: on a new card, a known one, one binned and one restored, what
/// was sent about them is not read.
#[tokio::test]
async fn sent_stamps_are_ignored() {
    let forged = json!({"made": {"at": "1999-01-01T00:00:00Z", "by": "ann", "by_id": "x"}, "changed": {"at": "1999-01-01T00:00:00Z", "by": "ann", "by_id": "x"}});
    let s = Site::new(&board(json!([["To do", [card(1, "a"), card(2, "b")]]]))).await;
    let before = store::now() as i64;
    let sent = board(json!([[
        "To do",
        [with(card(1, "a edited"), forged.clone()), with(card(2, "b"), forged.clone()), with(card(10, "new"), forged.clone())]
    ]]));
    let got = s.save(&s.bob, &sent, true).await;
    let cards = &got["columns"][0]["cards"];
    let ids = auth::account_id(&s.app.store, "bob");
    assert!(cards[0].get("made").is_none(), "an old card's Created stays not recorded: {got}");
    assert_eq!((&cards[0]["changed"]["by"], &cards[0]["changed"]["by_id"]), (&json!("bob"), &json!(ids)));
    assert!(cards[1].get("made").is_none() && cards[1].get("changed").is_none(), "nothing changed on it: {got}");
    for key in ["made", "changed"] {
        assert_eq!(cards[2][key]["by"], "bob");
        assert!(at_of(&cards[2], key) >= before, "{got}");
    }
    // To the Bin and back, by a save and by the server's own routes.
    let new = cards[2].clone();
    let mut sent = got.clone();
    sent["columns"][0]["cards"] = json!([card(2, "b")]);
    sent["bin"] = json!([with(card(10, "new"), forged.clone()), with(card(1, "a edited"), forged)]);
    let got = s.save(&s.ann, &sent, true).await;
    for c in got["bin"].as_array().unwrap() {
        assert_eq!(c["changed"]["by"], "ann", "{got}");
    }
    assert_eq!(got["bin"][0]["made"], new["made"]);
    assert_eq!(s.op(&s.bob, 10, "restore").await, 200);
    let got = s.read().await;
    let back = &got["columns"][0]["cards"][1];
    assert_eq!((&back["title"], &back["made"], &back["changed"]["by"]), (&json!("new"), &new["made"], &json!("bob")));
    assert_eq!(s.op(&s.ann, 10, "bin").await, 200);
    let got = s.read().await;
    let binned = got["bin"].as_array().unwrap().iter().find(|c| c["uid"] == 10).unwrap();
    assert_eq!((&binned["made"], &binned["changed"]["by"]), (&new["made"], &json!("ann")));
}

/// What counts as a change: text, a value, another column, the archive. What doesn't: the order in a
/// column, a column's new name, numbers, the same save again, a card somebody else changed.
#[tokio::test]
async fn only_a_real_change_gets_a_new_date_and_name() {
    let s = Site::new(&board(json!([["To do", []], ["Done", []]]))).await;
    let mine = board(json!([["To do", [card(1, "a"), card(2, "b"), card(3, "c")]], ["Done", [card(4, "d")]]]));
    let first = s.save(&s.bob, &mine, true).await;
    let by = |b: &Value, id: u64| {
        let all = b["columns"].as_array().unwrap().iter().flat_map(|c| c["cards"].as_array().unwrap()).chain(b["archive"].as_array().unwrap());
        let c = all.into_iter().find(|c| c["uid"] == id).unwrap();
        (c["made"]["by"].as_str().unwrap().to_string(), c["changed"]["by"].as_str().unwrap().to_string())
    };
    let bob = ("bob".to_string(), "bob".to_string());
    let ann = ("bob".to_string(), "ann".to_string());
    // The same again, another order and a renamed column: bob's names stay.
    assert_eq!(s.save(&s.ann, &first, true).await, first);
    let renamed = board(json!([["Doing", [card(3, "c"), card(1, "a"), card(2, "b")]], ["Done", [card(4, "d")]]]));
    let got = s.save(&s.ann, &renamed, true).await;
    assert!([1, 2, 3, 4].iter().all(|id| by(&got, *id) == bob), "{got}");
    // Ann's merge holds bob's edit: only the cards she changed get her name.
    let mut sent = board(json!([["Doing", [with(card(1, "a"), values("o1"))]], ["Done", [card(4, "d"), card(2, "b")]]]));
    sent["archive"] = json!([card(3, "c")]);
    let got = s.save(&s.ann, &sent, true).await;
    assert_eq!([1, 2, 3, 4].map(|id| by(&got, id)), [ann.clone(), ann.clone(), ann, bob], "{got}");
}

/// Restore beside a live card with the same text but another value: both stay. With the same value
/// it is the same card.
#[tokio::test]
async fn a_restored_card_is_dropped_only_if_its_values_are_the_same() {
    for (live, left) in [("o2", 2), ("o1", 1)] {
        let mut start = board(json!([["To do", [with(card(1, "a"), values(live))]]]));
        start["fields"] = stage();
        start["bin"] = json!([with(
            card(1, "a"),
            json!({"values": {"f1": ["o1"]}, "binned": "2026-12-20T10:00:00Z", "deleted_by": "ann", "deleted_by_id": "x", "from": "To do"})
        )]);
        let s = Site::new(&start).await;
        assert_eq!(s.op(&s.ann, 1, "restore").await, 200);
        let got = s.read().await;
        assert_eq!(got["columns"][0]["cards"].as_array().map(Vec::len), Some(left), "{live}: {got}");
        // The same through a save that has the live card on the board and leaves the Bin out.
        let s = Site::new(&start).await;
        let mut sent = start.clone();
        sent.as_object_mut().unwrap().remove("bin");
        let got = s.save(&s.ann, &sent, true).await;
        assert_eq!(got["bin"].as_array().map_or(0, Vec::len), left - 1, "{live}: {got}");
    }
}

/// A card is live while an older copy of it lies in the Bin. A tab from before fields that doesn't
/// have that copy deletes the card: what was filled in on the live card goes along, not the old copy's.
#[tokio::test]
async fn a_deleted_card_keeps_its_own_values_next_to_an_old_copy_in_the_bin() {
    let mut start = board(json!([["To do", [with(card(5, "v2"), values("o1"))]]]));
    start["fields"] = stage();
    start["bin"] = json!([with(
        card(5, "v1"),
        json!({"values": {"f1": ["o2"]}, "binned": "2026-12-20T10:00:00Z", "deleted_by": "ann", "deleted_by_id": "x", "from": "To do"})
    )]);
    let s = Site::new(&start).await;
    let mut sent = board(json!([["To do", []]]));
    sent["bin"] = json!([card(5, "v2")]);
    let got = s.save(&s.bob, &sent, false).await;
    let of = |title: &str| got["bin"].as_array().unwrap().iter().filter(|c| c["title"] == title).map(|c| c["values"].clone()).collect::<Vec<_>>();
    assert_eq!((of("v2"), of("v1")), (vec![json!({"f1": ["o1"]})], vec![json!({"f1": ["o2"]})]), "{got}");
}

/// Two cards from before ids that say the same: each keeps what was filled in on it.
#[tokio::test]
async fn two_equal_cards_without_ids_keep_their_own_values() {
    let mut old = card(0, "same");
    old["number"] = Value::Null;
    let mut start = board(json!([["To do", [with(old.clone(), values("o1")), with(old.clone(), values("o2"))]]]));
    start["fields"] = stage();
    let s = Site::new(&start).await;
    let got = s.save(&s.bob, &board(json!([["To do", [old.clone(), old]]])), false).await;
    let cards = &got["columns"][0]["cards"];
    assert_eq!((&cards[0]["values"], &cards[1]["values"]), (&json!({"f1": ["o1"]}), &json!({"f1": ["o2"]})), "{got}");
}

/// "Upload new version" puts another board in this one's place, fields and all: the one before it is
/// kept as an earlier version. An ordinary save keeps none, as before.
#[tokio::test]
async fn uploading_a_new_version_of_a_board_keeps_the_one_before() {
    let mut start = board(json!([["To do", [with(card(1, "a"), values("o1"))]]]));
    start["fields"] = stage();
    let s = Site::new(&start).await;
    let kept = || {
        let files = std::fs::read_dir(s.app.store.meta().join("versions").join(&s.id)).into_iter().flatten().flatten().map(|f| f.path());
        files.filter(|p| p.extension().is_some_and(|e| e == "kanban")).map(|p| std::fs::read(p).unwrap()).collect::<Vec<_>>()
    };
    let mut edited = s.read().await;
    edited["columns"][0]["cards"][0]["title"] = json!("b");
    let before = s.save(&s.ann, &edited, true).await;
    assert_eq!(kept().len(), 0, "an ordinary save");
    let url = format!("/api/files/{}", s.id);
    let put = |body: Vec<u8>| send(&s.app, &s.ip, "PUT", &url, &s.ann, &[("if-match", "*")], body);
    // Refused: nothing is written and nothing kept.
    let refused = put(b"no board".to_vec()).await;
    assert!(refused.status >= 400 && kept().is_empty(), "{} {:?}", refused.status, refused.json);
    assert_eq!(put(serde_json::to_vec(&board(json!([["Other", []]]))).unwrap()).await.status, 200);
    let kept = kept();
    assert_eq!(kept.len(), 1);
    assert_eq!(serde_json::from_slice::<Value>(&kept[0]).unwrap(), before);
}

/// A public link gives a board away without the names of who made and changed its cards.
#[tokio::test]
async fn a_public_link_names_nobody_who_changed_a_card() {
    let s = Site::new(&board(json!([["To do", []]]))).await;
    let mut sent = board(json!([["To do", [card(1, "a plan"), card(2, "gone")]]]));
    sent["archive"] = json!([card(3, "put away")]);
    s.save(&s.bob, &sent, true).await;
    let got = s.read().await;
    assert_eq!(got["columns"][0]["cards"][0]["made"]["by"], "bob", "the names are in the file");
    let g = post(&s.app, &s.ip, &format!("/api/files/{}/sharing", s.id), &s.ann, json!({"public": {"on": true}})).await;
    let token = g.json["public"]["token"].as_str().unwrap().to_string();
    let id = auth::account_id(&s.app.store, "bob");
    for what in ["", "/download", "/view", "/meta", "/content"] {
        for method in ["GET", "HEAD"] {
            let r = send(&s.app, &s.ip, method, &format!("/api/public/{token}{what}"), "", &[("x-starbase-viewer", "1")], vec![]).await;
            let body = String::from_utf8_lossy(&r.bytes).to_string();
            assert!(!body.contains("bob") && !body.contains(&id) && !body.contains("\"changed\""), "{method} {what}: {body}");
            if (method, what) == ("GET", "/download") {
                assert!(r.status == 200 && body.contains("a plan") && body.contains("put away"), "{}: {body}", r.status);
            }
        }
    }
}

/// Who is filled in on a card stays inside; so does what a newer version filled in.
#[test]
fn a_public_copy_has_no_values_that_can_name_a_person() {
    let values = json!({"f1": ["o1"], "who": {"id": "u7", "name": "Bob"}, "new": ["Bob"], "lost": "Bob"});
    let mut sent = board(json!([["To do", [with(card(1, "a plan"), json!({"values": values}))]]]));
    sent["archive"] = json!([with(card(2, "old"), json!({"values": {"who": {"id": "u7", "name": "Bob"}}}))]);
    let mut fields = stage();
    fields
        .as_array_mut()
        .unwrap()
        .extend([json!({"id": "who", "name": "Who", "kind": "person"}), json!({"id": "new", "name": "New", "kind": "team"})]);
    sent["fields"] = fields;
    let out: Value = serde_json::from_slice(&crate::kanbanfields::for_public(serde_json::to_vec(&sent).unwrap())).unwrap();
    assert_eq!(out["columns"][0]["cards"][0]["values"], json!({"f1": ["o1"]}));
    assert!(!out.to_string().contains("Bob"), "{out}");
}

/// The ids and names of a stored board's columns.
fn columns(b: &Value) -> Vec<(Option<u64>, &str)> {
    b["columns"].as_array().unwrap().iter().map(|c| (c["uid"].as_u64(), c["name"].as_str().unwrap())).collect()
}

/// Card 536: a tab from before columns had ids sends them without. Whatever it did to its columns,
/// each keeps its own id, and one that is really new gets another.
#[tokio::test]
async fn a_tab_from_before_column_ids_cannot_lose_or_swap_them() {
    let with_ids = |ids: &[u64], mut b: Value| {
        for (c, id) in b["columns"].as_array_mut().unwrap().iter_mut().zip(ids) {
            c["uid"] = json!(id);
        }
        b
    };
    let start = board(json!([["A", []], ["B", [card(1, "a")]], ["C", []], ["Twin", []], ["Twin", [card(2, "b")]]]));
    let s = Site::new(&with_ids(&[11, 12, 13, 14, 15], start)).await;
    // Renamed B and C, took A away, moved the second Twin to the front, made a new column.
    let sent = board(json!([["Twin", [card(2, "b")]], ["Busy", [card(1, "a")]], ["Finished", []], ["Twin", []], ["New", []]]));
    let got = s.save(&s.bob, &sent, false).await;
    let ids = columns(&got);
    assert_eq!(ids[..4], [(Some(15), "Twin"), (Some(12), "Busy"), (Some(13), "Finished"), (Some(14), "Twin")]);
    assert!(ids[4].0.is_some_and(|id| id != 0 && ![11, 12, 13, 14, 15].contains(&id)), "{ids:?}");
    // A page that knows them says itself which is which.
    let mine = with_ids(&[13, 12], board(json!([["Busy", []], ["Finished", [card(1, "a"), card(2, "b")]]])));
    assert_eq!(columns(&s.save(&s.ann, &mine, true).await), [(Some(13), "Busy"), (Some(12), "Finished")]);
    // Renamed and moved in one save: only its cards tell which one it is.
    let sent = board(json!([["Ready", [card(1, "a"), card(2, "b")]], ["Busy", []]]));
    assert_eq!(columns(&s.save(&s.bob, &sent, false).await), [(Some(12), "Ready"), (Some(13), "Busy")]);
}

/// A board from before ids: the id comes from the name it had when it was stored, as every page works it out
/// for itself. These numbers may never change: another version would take each column for a new one.
#[tokio::test]
async fn a_column_renamed_by_an_old_tab_has_the_id_every_page_gave_it() {
    let s = Site::new(&board(json!([["A", []], ["A", [card(1, "a")]], ["Done", []]]))).await;
    // Nothing done to the columns: nothing to write, every page works out the same.
    let same = board(json!([["A", [card(3, "c")]], ["A", [card(1, "a")]], ["Done", []]]));
    assert!(columns(&s.save(&s.bob, &same, false).await).iter().all(|c| c.0.is_none()));
    let renamed = board(json!([["A", [card(3, "c")]], ["Other", [card(1, "a")]], ["Done", []]]));
    let want = [(Some(2345519043552588), "A"), (Some(1800520164898391), "Other"), (Some(2474618595246179), "Done")];
    assert_eq!(columns(&s.save(&s.bob, &renamed, false).await), want);
}

/// An id that can't be one, or that two columns have, would stop the board from opening or make two
/// columns one in the next merge.
#[tokio::test]
async fn a_column_id_that_cannot_be_right_is_replaced() {
    let mut start = board(json!([["A", []], ["B", []], ["C", []]]));
    for (i, id) in [json!(11), json!(12), json!(13)].into_iter().enumerate() {
        start["columns"][i]["uid"] = id;
    }
    let s = Site::new(&start).await;
    let mut sent = start.clone();
    sent["columns"][1]["uid"] = json!("twelve");
    sent["columns"][2]["uid"] = json!(11);
    assert_eq!(columns(&s.save(&s.bob, &sent, true).await), [(Some(11), "A"), (Some(12), "B"), (Some(13), "C")]);
}

/// A card binned, its column renamed, another column given the old name, the card restored: it is back in
/// its own column. Whichever way it went into the Bin.
#[tokio::test]
async fn a_restored_card_goes_to_its_own_column_under_another_name() {
    let mut start = board(json!([["A", []], ["B", [card(1, "a"), card(2, "b"), card(3, "c")]]]));
    (start["columns"][0]["uid"], start["columns"][1]["uid"]) = (json!(11), json!(12));
    let s = Site::new(&start).await;
    assert_eq!(s.op(&s.bob, 1, "bin").await, 200);
    // One sent in the Bin, one left out.
    let mut sent = s.read().await;
    sent["columns"][1]["cards"] = json!([]);
    sent["bin"].as_array_mut().unwrap().push(card(2, "b"));
    let mut sent = s.save(&s.bob, &sent, true).await;
    sent["columns"][0]["name"] = json!("B");
    sent["columns"][1]["name"] = json!("Busy");
    s.save(&s.bob, &sent, true).await;
    for uid in [1, 2, 3] {
        assert_eq!(s.op(&s.bob, uid, "restore").await, 200, "{uid}");
    }
    let got = s.read().await;
    assert_eq!(got["columns"][0]["cards"], json!([]), "{got}");
    let titles: Vec<&str> = got["columns"][1]["cards"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["a", "b", "c"]);
    assert!(got["columns"][1]["cards"][0].get("from_column").is_none());
}

/// Moving and renaming columns is not a change to the cards in them; dragging a card to a column of the
/// same name is.
#[tokio::test]
async fn only_a_card_that_went_to_another_column_has_moved() {
    let mut start = board(json!([["A", [card(1, "a")]], ["A", [card(2, "b")]]]));
    (start["columns"][0]["uid"], start["columns"][1]["uid"]) = (json!(11), json!(12));
    let s = Site::new(&start).await;
    let mut sent = s.read().await;
    sent["columns"].as_array_mut().unwrap().swap(0, 1);
    sent["columns"][0]["name"] = json!("B");
    let got = s.save(&s.bob, &sent, true).await;
    let by = |b: &Value, column: usize, i: usize| b["columns"][column]["cards"][i]["changed"]["by"].as_str().map(str::to_string);
    assert!(by(&got, 0, 0).as_deref() != Some("bob") && by(&got, 1, 0).as_deref() != Some("bob"), "{got}");
    let mut sent = got.clone();
    sent["columns"][0]["name"] = json!("A");
    let one = sent["columns"][0]["cards"].as_array_mut().unwrap().remove(0);
    sent["columns"][1]["cards"].as_array_mut().unwrap().push(one);
    let got = s.save(&s.bob, &sent, true).await;
    assert_eq!((by(&got, 1, 1).as_deref(), by(&got, 1, 0).as_deref() == Some("bob")), (Some("bob"), false), "{got}");
}

/// A board from before ids; the first thing a new page does is delete a card, by a save or by the Bin's own
/// request. Its column gets another name before the card is restored.
async fn restore_after_a_rename(by_op: bool) {
    let s = Site::new(&board(json!([["A", []], ["B", [card(1, "a")]]]))).await;
    let ids = starsheets_sync::boardcolumns::of_board(&s.read().await);
    let known = |mut b: Value| {
        for (c, id) in b["columns"].as_array_mut().unwrap().iter_mut().zip(&ids) {
            c["uid"] = json!(id);
        }
        b
    };
    if by_op {
        assert_eq!(s.op(&s.bob, 1, "bin").await, 200);
    } else {
        let mut sent = known(board(json!([["A", []], ["B", []]])));
        sent["bin"] = json!([with(card(1, "a"), json!({"from": "B", "from_column": ids[1]}))]);
        s.save(&s.bob, &sent, true).await;
    }
    let mut sent = known(s.read().await);
    sent["columns"][1]["name"] = json!("Busy");
    s.save(&s.bob, &sent, true).await;
    assert_eq!(s.op(&s.bob, 1, "restore").await, 200);
    let got = s.read().await;
    assert_eq!(got["columns"][1]["cards"][0]["title"], "a", "{got}");
}

#[tokio::test]
async fn a_card_deleted_on_a_board_from_before_ids_finds_its_renamed_column() {
    restore_after_a_rename(false).await;
}

#[tokio::test]
async fn a_card_binned_on_a_board_from_before_ids_finds_its_renamed_column() {
    restore_after_a_rename(true).await;
}

/// Two of one name, the empty one is moved before the full one by an old tab.
#[tokio::test]
async fn old_tab_moves_twins() {
    let mut start = board(json!([["A", [card(1, "a")]], ["A", []]]));
    (start["columns"][0]["uid"], start["columns"][1]["uid"]) = (json!(11), json!(12));
    let s = Site::new(&start).await;
    let got = s.save(&s.bob, &board(json!([["A", []], ["A", [card(1, "a")]]])), false).await;
    assert_eq!(columns(&got), [(Some(12), "A"), (Some(11), "A")]);
}

/// An old tab gives a column the name another one had, both in one save.
#[tokio::test]
async fn old_tab_passes_a_name_on() {
    let mut start = board(json!([["Doing", [card(1, "a")]], ["Done", [card(2, "b")]]]));
    (start["columns"][0]["uid"], start["columns"][1]["uid"]) = (json!(11), json!(12));
    let s = Site::new(&start).await;
    let got = s.save(&s.bob, &board(json!([["Done", [card(1, "a")]], ["Old", [card(2, "b")]]])), false).await;
    assert_eq!(columns(&got), [(Some(11), "Done"), (Some(12), "Old")]);
}
