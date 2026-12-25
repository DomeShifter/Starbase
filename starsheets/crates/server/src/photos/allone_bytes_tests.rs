//! Card 364 slice 5: the all-photos reply is sent as three pieces (head, the kept list text as it
//! is, tail). Joined, they must be byte for byte what ONE serialise of the whole reply gave before.

use std::collections::HashMap;

use axum::body::Bytes;

/// The reply as it was written before slice 5: one serialise of the whole struct.
#[derive(serde::Serialize)]
struct Before {
    folder: &'static str,
    sub: bool,
    all: bool,
    full: bool,
    #[serde(rename = "gen")]
    stamp: String,
    role: &'static str,
    enabled: bool,
    can_enable: bool,
    can_disable: bool,
    photos: Box<serde_json::value::RawValue>,
    waiting: u64,
    repaired: Option<String>,
    shared_folders: HashMap<String, u64>,
    drive_folders: HashMap<String, u64>,
}

#[test]
fn the_reply_bytes_are_one_serialise_of_the_whole_reply() {
    let rows = r#"[{"id":"a1","name":"p1.jpg","path":"ann/Trip/p1.jpg","starred":false},{"id":"b2","name":"q \"x\".jpg","stack":[{"id":"c3"}]}]"#;
    type Case<'a> = (&'a str, u64, Option<String>, HashMap<String, u64>);
    let cases: Vec<Case> = vec![
        (rows, 0, None, HashMap::new()),
        (rows, 7, Some("Fixed 2 pictures \"now\"".into()), HashMap::from([("bob/Shared".to_string(), 3)])),
        ("[]", 12, None, HashMap::from([("cara/Out \u{e9}".to_string(), 1), ("bob/Two".to_string(), 2)])),
    ];
    let drives = HashMap::from([("+0d5e8a41c2b7/Trip".to_string(), 4)]);
    for (photos, waiting, repaired, shared) in cases {
        let want = serde_json::to_vec(&Before {
            folder: "",
            sub: true,
            all: true,
            full: true,
            stamp: "18c.3.42".into(),
            role: "view",
            enabled: true,
            can_enable: false,
            can_disable: false,
            photos: serde_json::value::RawValue::from_string(photos.to_string()).unwrap(),
            waiting,
            repaired: repaired.clone(),
            shared_folders: shared.clone(),
            drive_folders: drives.clone(),
        })
        .unwrap();
        // `shared.clone()` above keeps the map's table, so both walk it in the same order.
        let parts = crate::photos::everything::full_reply("18c.3.42".into(), Bytes::from(photos.to_string()), waiting, repaired, &shared, &drives);
        let got: Vec<u8> = parts.iter().flat_map(|b| b.iter().copied()).collect();
        assert_eq!(String::from_utf8(got).unwrap(), String::from_utf8(want).unwrap());
        assert_eq!(parts[1], Bytes::from(photos.to_string()), "the list text goes in as it is");
    }
}
