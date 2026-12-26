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
    // One card in the Bin, one deleted for good: neither goes out.
    let mut sent = s.read().await;
    sent["columns"][0]["cards"].as_array_mut().unwrap().push(card(4, "binned words"));
    s.save(&s.bob, &sent, true).await;
    let mut sent = s.read().await;
    sent["columns"][0]["cards"].as_array_mut().unwrap().retain(|c| c["uid"] != 2 && c["uid"] != 4);
    s.save(&s.bob, &sent, true).await;
    assert_eq!(s.op(&s.ann, 2, "forget").await, 200);
    let got = s.read().await;
    assert_eq!(got["columns"][0]["cards"][0]["made"]["by"], "bob", "the names are in the file");
    assert!(got["bin"][0]["title"] == "binned words" && got["gone"].as_array().is_some_and(|g| g.len() == 1), "{got}");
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
                let board: Value = serde_json::from_slice(&r.bytes).unwrap();
                assert!(board.get("bin").is_none() && board.get("gone").is_none() && !body.contains("binned words"), "{body}");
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
    let out: Value = serde_json::from_slice(&crate::kanbanfields::for_public(serde_json::to_vec(&sent).unwrap()).unwrap()).unwrap();
    assert_eq!(out["columns"][0]["cards"][0]["values"], json!({"f1": ["o1"]}));
    assert!(!out.to_string().contains("Bob"), "{out}");
}

/// Who deleted a card is a name too.
#[tokio::test]
async fn r536_a_public_link_names_nobody_who_deleted_a_card() {
    let s = Site::new(&board(json!([["To do", [card(1, "a plan"), card(2, "gone")]]]))).await;
    s.save(&s.bob, &board(json!([["To do", [card(1, "a plan")]]])), true).await;
    let g = post(&s.app, &s.ip, &format!("/api/files/{}/sharing", s.id), &s.ann, json!({"public": {"on": true}})).await;
    let token = g.json["public"]["token"].as_str().unwrap().to_string();
    let r = send(&s.app, &s.ip, "GET", &format!("/api/public/{token}/download"), "", &[("x-starbase-viewer", "1")], vec![]).await;
    let body = String::from_utf8_lossy(&r.bytes).to_string();
    assert!(r.status == 200 && !body.contains("bob"), "{body}");
}

/// Deleted fields and tags stay inside, with what cards still have of them.
#[test]
fn a_public_copy_has_nothing_that_was_deleted() {
    let at = "2026-01-01T00:00:00Z";
    let fields = json!([
        {"id": "f1", "name": "Stage", "kind": "multi", "options": [{"id": "o1", "name": "Building"}, {"id": "o2", "name": "Secret tag", "deleted": at}]},
        {"id": "f2", "name": "Secret field", "kind": "text", "deleted": at},
        {"id": "f3", "name": "Size", "kind": "select", "options": [{"id": "o1", "name": "Small", "deleted": null}]},
    ]);
    let one = with(card(1, "a plan"), json!({"values": {"f1": ["o2", "o1"], "f2": "secret words", "f3": ["o1"]}}));
    let mut sent = board(json!([["To do", [one]]]));
    sent["archive"] = json!([with(card(2, "old"), json!({"values": {"f1": ["o2"]}}))]);
    sent["fields"] = fields;
    let out: Value = serde_json::from_slice(&crate::kanbanfields::for_public(serde_json::to_vec(&sent).unwrap()).unwrap()).unwrap();
    assert_eq!(out["columns"][0]["cards"][0]["values"], json!({"f1": ["o1"], "f3": ["o1"]}), "{out}");
    assert!(!out.to_string().to_lowercase().contains("secret") && !out.to_string().contains("o2"), "{out}");
    assert_eq!(out["fields"].as_array().unwrap().len(), 2);
}

/// What a public link gives away of a board doesn't hang on the file's name, and any other file goes out as it is.
#[tokio::test]
async fn a_public_board_under_another_name_is_a_board() {
    let mut sent = board(json!([["To do", [card(1, "a plan")]]]));
    sent["bin"] = json!([with(card(2, "binned words"), json!({"binned": "2026-01-01T00:00:00Z", "deleted_by": "bob", "from": "To do"}))]);
    let s = Site::new(&sent).await;
    let ways =
        [("plan.json", &["download"][..]), ("plan.txt", &["download", "view"]), ("plan.xlsx", &["download", "content"]), ("plan.dat", &["download"])];
    for (name, ways) in ways {
        // By upload, as from a disk: a rename in the app keeps the ending.
        let r = send(&s.app, &s.ip, "POST", &format!("/api/files?name={name}&as_is=1"), &s.ann, &[], serde_json::to_vec(&sent).unwrap()).await;
        assert!(r.status < 300 && r.json["name"].as_str() == Some(name), "{name}: {} {}", r.status, r.json);
        let id = r.json["id"].as_str().unwrap();
        let g = post(&s.app, &s.ip, &format!("/api/files/{id}/sharing"), &s.ann, json!({"public": {"on": true}})).await;
        let token = g.json["public"]["token"].as_str().unwrap();
        for what in ways {
            for method in ["GET", "HEAD"] {
                let r = send(&s.app, &s.ip, method, &format!("/api/public/{token}/{what}"), "", &[("x-starbase-viewer", "1")], vec![]).await;
                let body = String::from_utf8_lossy(&r.bytes).to_string();
                assert!(r.status == 200 && (method == "HEAD" || body.contains("a plan")), "{method} {name} {what}: {} {body}", r.status);
                assert!(!body.contains("binned words") && !body.contains("bob"), "{method} {name} {what}: {body}");
            }
        }
    }
}

/// Other files, JSON ones too, are not looked at twice: byte for byte what was stored.
#[test]
fn a_file_that_is_no_board_is_left_alone() {
    let at = std::env::temp_dir().join(format!("sb-noboard-{}", std::process::id()));
    let inside = |bytes: &[u8]| {
        std::fs::write(&at, bytes).unwrap();
        let mut file = std::fs::File::open(&at).unwrap();
        let out = crate::kanbanfields::board_inside(&file, 1000).unwrap();
        let mut left = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut left).unwrap();
        assert_eq!(left, bytes, "the file is read from its start afterwards");
        out
    };
    for other in [
        &b"name,bin\n1,2"[..],
        b"",
        b"PK\x03\x04 zip",
        br#"{"bin": [1], "changed": 2}"#,
        br#"{ "columns": [], "gone": [1] }"#,
        br#"{"columns": ["a", "b"], "bin": []}"#,
        br#"{"columns": [{"name": "a", "cards": 3}], "bin": []}"#,
        br#"{"columns": [{"name": "a", "limit": null, "cards": []}], "#,
        // Another program's, that looks alike: it keeps its "bin" and "from".
        br#"{"columns": [{"name": "a", "cards": []}], "bin": []}"#,
        br#"{"columns": [{"name": "a", "limit": 3, "cards": [{"title": "x", "from": "me"}]}], "bin": [1]}"#,
        br#"{"columns": [{"name": "a", "cards": [{"title": "x", "description": "", "label": "", "due": null, "checklist": [], "from": "me"}]}]}"#,
    ] {
        assert_eq!(inside(other), None, "{}", String::from_utf8_lossy(other));
    }
    assert!(inside(&[b' '; 1200]).is_none() && inside(br#" {"columns": [{"name": "a", "limit": null, "cards": []}], "bin": []}"#).is_some());
    // One card of ours is enough, wherever it lies and whatever lies beside it.
    let ours = card(1, "x");
    for file in [json!({"bin": [ours], "columns": []}), json!({"archive": [3, ours], "columns": [{"name": "a", "cards": []}]})] {
        assert!(inside(&serde_json::to_vec(&file).unwrap()).is_some(), "{file}");
    }
    let long = serde_json::to_vec(&board(json!([["To do", [card(1, &"x".repeat(1000))]]]))).unwrap();
    assert!(inside(&long).is_none(), "over the limit it can't be a board");
    std::fs::write(&at, &long).unwrap();
    let may = |most| crate::kanbanfields::may_be_board(&std::fs::File::open(&at).unwrap(), most).unwrap();
    assert!(!may(1000) && may(2000), "told by its size, before anything is read");
    let _ = std::fs::remove_file(&at);
}

/// What the Bin writes on a card is no business of the public on a card that is back, or put away.
#[test]
fn a_public_copy_has_no_trace_of_the_bin_on_a_card() {
    let left = json!({"binned": "2026-01-01T00:00:00Z", "deleted_by": "Bob", "deleted_by_id": "u7", "from": "Secret column"});
    let mut sent = board(json!([["To do", [with(card(1, "a plan"), left.clone())]]]));
    sent["archive"] = json!([with(card(2, "old"), left)]);
    let out: Value = serde_json::from_slice(&crate::kanbanfields::for_public(serde_json::to_vec(&sent).unwrap()).unwrap()).unwrap();
    for c in [&out["columns"][0]["cards"][0], &out["archive"][0]] {
        assert!(["binned", "deleted_by", "deleted_by_id", "from"].iter().all(|k| c.get(k).is_none()) && c["title"].is_string(), "{c}");
    }
}

/// A HEAD reads none of it and says no length: a wrong one would be the length with the Bin in it.
#[tokio::test]
async fn a_head_for_a_board_in_another_name_has_no_length() {
    let s = Site::new(&board(json!([["To do", [card(1, "a plan")]]]))).await;
    for (name, body, length) in [
        ("plan.dat", serde_json::to_vec(&board(json!([["To do", [card(1, "a plan")]]]))).unwrap(), false),
        ("words.dat", b"no board at all".to_vec(), true),
    ] {
        let r = send(&s.app, &s.ip, "POST", &format!("/api/files?name={name}&as_is=1"), &s.ann, &[], body).await;
        let id = r.json["id"].as_str().unwrap();
        let g = post(&s.app, &s.ip, &format!("/api/files/{id}/sharing"), &s.ann, json!({"public": {"on": true}})).await;
        let token = g.json["public"]["token"].as_str().unwrap();
        let [get, head] = [
            send(&s.app, &s.ip, "GET", &format!("/api/public/{token}/download"), "", &[], vec![]).await,
            send(&s.app, &s.ip, "HEAD", &format!("/api/public/{token}/download"), "", &[], vec![]).await,
        ];
        assert_eq!((get.status, head.status), (200, 200), "{name}");
        assert_eq!(get.headers.get(header::CONTENT_DISPOSITION), head.headers.get(header::CONTENT_DISPOSITION), "{name}");
        let same = head.headers.get(header::CONTENT_LENGTH).is_some_and(|l| l.to_str().unwrap() == get.bytes.len().to_string());
        assert_eq!((same, head.headers.contains_key(header::CONTENT_LENGTH)), (length, length), "{name}");
    }
}

/// A link anybody can open, to a file of ann's with these bytes: its id and its token.
async fn shared(s: &Site, name: &str, bytes: &[u8]) -> (String, String) {
    let r = send(&s.app, &s.ip, "POST", &format!("/api/files?name={name}&as_is=1"), &s.ann, &[], bytes.to_vec()).await;
    assert!(r.status < 300, "{name}: {} {}", r.status, r.json);
    let id = r.json["id"].as_str().unwrap().to_string();
    let g = post(&s.app, &s.ip, &format!("/api/files/{id}/sharing"), &s.ann, json!({"public": {"on": true}})).await;
    (id, g.json["public"]["token"].as_str().unwrap().to_string())
}

/// Puts other bytes in a shared file. An upload and a new link for each would drop everybody's kept lists over and
/// over, and tests of those lists run at the same time.
fn refill(s: &Site, id: &str, bytes: &[u8]) {
    std::fs::write(s.app.store.full(&s.app.store.index()[id]), bytes).unwrap();
}

const NAMES: [(&str, &[&str]); 5] = [
    ("p.kanban", &["download"]),
    ("p.json", &["download"]),
    ("p.dat", &["download"]),
    ("p.txt", &["download", "view"]),
    ("p.xlsx", &["download", "content"]),
];

/// A board that can't be read whole can't be cleaned either: it isn't given out, whatever its name. One that only
/// starts with a byte order mark can. Ann gets every byte of hers.
#[tokio::test]
async fn a_damaged_board_gives_nothing_away() {
    let mut b = board(json!([["To do", [card(1, "a plan")]]]));
    b["bin"] = json!([with(card(2, "binned words"), json!({"binned": "2026-01-01T00:00:00Z", "deleted_by": "bob"}))]);
    let text = b.to_string();
    // As a page writes it: the Bin after the columns, and here cut off in its only card.
    let paged =
        format!(r#"{{"columns":{},"numbering":true,"last_number":9,"archive":[],"bin":[{{"uid":2,"title":"binned words","numb"#, b["columns"]);
    let wide: Vec<u8> = format!("\u{feff}{text}").encode_utf16().flat_map(u16::to_le_bytes).collect();
    let cases = [
        ("byte order mark", format!("\u{feff}{text}").into_bytes(), true),
        ("cut off", text.as_bytes()[..text.len() - 1].to_vec(), false),
        ("cut off in the Bin", text[..text.find("binned words").unwrap() + 12].into(), false),
        ("cut off in a page's Bin", paged.into_bytes(), false),
        ("half an emoji", text.replace("a plan", "a plan \\ud83d").into_bytes(), false),
        ("half an emoji in the Bin", text.replace("binned words", "binned words \\ud83d").into_bytes(), false),
        ("something after it", format!("{text}}}").into_bytes(), false),
        ("two bytes a letter", wide, false),
    ];
    let s = Site::new(&board(json!([["To do", []]]))).await;
    let mut wrong = Vec::new();
    for (name, ways) in NAMES {
        let (id, token) = shared(&s, name, b"{}").await;
        for (what, bytes, whole) in &cases {
            refill(&s, &id, bytes);
            let own = send(&s.app, &s.ip, "GET", &format!("/api/files/{id}"), &s.ann, &[], vec![]).await;
            assert!(own.status == 200 && own.bytes[..] == bytes[..], "{what}, {name}: ann's own is complete");
            for way in ways {
                let r = send(&s.app, &s.ip, "GET", &format!("/api/public/{token}/{way}"), "", &[("x-starbase-viewer", "1")], vec![]).await;
                let body = String::from_utf8_lossy(&r.bytes).replace('\0', "");
                let told = body.contains("This board can't be downloaded: the file is damaged. Ask its owner.");
                let right = if *whole { r.status == 200 && body.contains("a plan") } else { r.status == 422 && told };
                if !right || body.contains("binned words") || body.contains("bob") {
                    wrong.push(format!("{what}, {name} {way}: {}", r.status));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What isn't a board goes out byte for byte, also when it can't be read as JSON, looks like a board or talks about one.
#[tokio::test]
async fn other_files_go_out_byte_for_byte() {
    let task = r#"{"title": "x", "description": "", "label": "", "due": "", "checklist": []}"#;
    let whole = board(json!([["To do", [card(1, "x")]]]));
    let long = format!("{{\"a\": [{}", "\"title\", 1, ".repeat(100_000));
    let cases = [
        String::new(),
        "{".into(),
        "\u{feff}{\"a\": 1}".into(),
        "\u{feff}words".into(),
        r#"{"name": "tool", "bin": {"tool": "x.js"}, "title": "t", "description": "d", // note"#.into(),
        r#"{"title": "Plot", "columns": ["a"], "binned": true, "values": [NaN]}"#.into(),
        r#"{"columns": [{"name": "a", "limit": 3, "cards": []}], /* another program */ }"#.into(),
        // One task on each line, and a log line with a board in a text.
        format!("{task}\n{task}\n"),
        format!("{{\"log\": {}}}\n{{\"log\": 2}}\n", json!(whole.to_string())),
        format!("A board looks like this:\n\n```\n{whole}\n```\n\nIts \"bin\": has a \"binned\": date."),
        format!("fn main() {{ let board = r#\"{whole}\"#; }}"),
        format!("[{whole}]"),
        json!({"boards": [whole], "bin": [1]}).to_string(),
        json!({"archive": [card(1, "x")], "changed": 2, "bin": []}).to_string(),
        json!({"columns": [{"title": "a", "cards": [{"from": "me"}]}], "archive": [{"title": "t", "from": "me"}], "bin": [2]}).to_string(),
        long,
    ];
    let s = Site::new(&board(json!([["To do", []]]))).await;
    for (name, ways) in &NAMES[1..] {
        let (id, token) = shared(&s, name, b"{}").await;
        for bytes in &cases {
            refill(&s, &id, bytes.as_bytes());
            for way in *ways {
                let r = send(&s.app, &s.ip, "GET", &format!("/api/public/{token}/{way}"), "", &[("x-starbase-viewer", "1")], vec![]).await;
                let start: String = bytes.chars().take(80).collect();
                assert!(r.status == 200 && r.bytes[..] == *bytes.as_bytes(), "{name} {way}: {} {start}", r.status);
            }
        }
    }
}

/// A HEAD has no place in the queue of public reads, so it may not wait for a board that is being built.
#[tokio::test]
async fn a_head_for_a_board_waits_for_nobody() {
    let s = Site::new(&board(json!([["To do", []]]))).await;
    let (_, token) = shared(&s, "p.kanban", board(json!([["To do", [card(1, "a plan")]]])).to_string().as_bytes()).await;
    let (built, building) = std::sync::mpsc::channel::<()>();
    let (started, has_started) = std::sync::mpsc::channel();
    let builder = std::thread::spawn(move || {
        let _turn = crate::kanbanfields::one_at_a_time();
        started.send(()).unwrap();
        let _ = building.recv();
    });
    has_started.recv().unwrap();
    let path = format!("/api/public/{token}/download");
    let head = tokio::time::timeout(std::time::Duration::from_secs(20), send(&s.app, &s.ip, "HEAD", &path, "", &[], vec![])).await;
    drop(built);
    builder.join().unwrap();
    assert_eq!(head.expect("the HEAD waited for the board").status, 200);
}

/// Somebody who edits a board by hand may leave out what every card or column has: what is left still tells.
#[tokio::test]
async fn a_board_edited_by_hand_is_still_a_board() {
    let bin = json!([{"title": "binned words", "binned": "2026-01-01T00:00:00Z", "deleted_by": "bob"}]);
    let secret = with(card(2, "binned words"), json!({"changed": {"by": "bob"}}));
    let short = json!([{"name": "To do", "cards": [{"title": "a plan"}]}]);
    let cases = [
        json!({"columns": short, "numbering": true, "last_number": 2, "bin": [{"title": "binned words"}]}),
        json!({"columns": short, "bin": bin}),
        // A column without a name, or without cards: the app may not open it, but it has a Bin.
        json!({"columns": [{"name": "a plan", "limit": null}], "bin": [secret]}),
        json!({"columns": [{"limit": null, "cards": [card(1, "a plan")]}], "bin": [secret]}),
    ];
    let s = Site::new(&board(json!([["To do", []]]))).await;
    let (id, token) = shared(&s, "p.json", b"{}").await;
    for b in cases.iter().flat_map(|b| [b.to_string(), format!("\u{feff}{b}")]) {
        refill(&s, &id, b.as_bytes());
        let r = send(&s.app, &s.ip, "GET", &format!("/api/public/{token}/download"), "", &[], vec![]).await;
        let body = String::from_utf8_lossy(&r.bytes);
        assert!(r.status == 200 && body.contains("a plan") && !body.contains("binned words") && !body.contains("bob"), "{b}\n{} {body}", r.status);
    }
}

/// What a big file costs one visitor: memory and time, now and the way before. One case in each process, as memory
/// once used is not all given back: `COST=board,before cargo test -p starsheets-server the_cost_of_a_big_file -- --ignored --nocapture`.
#[test]
#[ignore = "24 MB of data, and the memory of the whole process is read"]
fn the_cost_of_a_big_file() {
    let status = |key: &str| {
        let s = std::fs::read_to_string("/proc/self/status").unwrap();
        s.lines().find(|l| l.starts_with(key)).unwrap().split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() / 1024
    };
    let case = std::env::var("COST").unwrap_or_else(|_| "other,now".into());
    let is_board = case.starts_with("board");
    let at = std::env::temp_dir().join(format!("sb-big-{}", std::process::id()));
    {
        use std::io::Write;
        let mut out = std::io::BufWriter::new(std::fs::File::create(&at).unwrap());
        if is_board {
            let note = "words ".repeat(40);
            write!(out, r#"{{"columns":[{{"name":"To do","limit":null,"cards":["#).unwrap();
            for n in 1..=74_000 {
                let comma = if n > 1 { "," } else { "" };
                write!(out, r#"{comma}{{"uid":{n},"title":"Card {n}","number":{n},"description":"{note}","label":"","due":"","checklist":[]}}"#)
                    .unwrap();
            }
            write!(out, r#"]}}],"archive":[],"bin":[{{"title":"gone"}}]}}"#).unwrap();
        } else {
            write!(out, r#"{{"a":[1"#).unwrap();
            for _ in 0..12 << 20 {
                out.write_all(b",1").unwrap();
            }
            // Without its end it can't be read, and is looked through once more.
            write!(out, "{}", if case.starts_with("cut") { "" } else { "]}" }).unwrap();
        }
    }
    let file = std::fs::File::open(&at).unwrap();
    let size = file.metadata().unwrap().len();
    assert!((23 << 20..25 << 20).contains(&size), "{size}");
    let (start, t) = (status("VmRSS"), std::time::Instant::now());
    let found = if case.ends_with("now") {
        crate::kanbanfields::board_inside(&file, 25 << 20).unwrap().is_some()
    } else {
        let bytes = std::fs::read(&at).unwrap();
        let columns = serde_json::from_slice::<Value>(&bytes).unwrap().get("columns").is_some();
        columns && !crate::kanbanfields::for_public(bytes).unwrap().is_empty()
    };
    let (ms, more) = (t.elapsed().as_millis(), status("VmHWM").saturating_sub(start));
    let _ = std::fs::remove_file(&at);
    println!("COST {case}: {more} MB more, {ms} ms");
    assert_eq!(found, is_board);
    // The way before proves that the measuring sees it.
    assert!(if case == "other,now" || case == "cut,now" { more < 8 } else { more > 20 }, "{case}: {more} MB");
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
