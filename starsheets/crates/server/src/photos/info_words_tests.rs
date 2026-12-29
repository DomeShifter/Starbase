//! The folder words in a picture's Info (its Keywords) come from the folder as it is shown to whoever asks.
//! Through the real router.

use super::*;

/// The folder words `who` reads in the Info of `id` (every picture here has the same camera and
/// month, and no label or subject), and whether the answer came by the album in `query`.
async fn words(app: &Shared, id: &str, who: &str, query: &str) -> (Vec<String>, bool) {
    let g = get(app, &format!("/api/photos/info/{id}{query}"), Some(who), &[]).await;
    assert_eq!(g.status, 200, "{who}: {}", g.json);
    let all: Vec<String> = serde_json::from_value(g.json["keywords"].clone()).unwrap();
    let by_album = g.json["album"] == true;
    if by_album {
        return (all, true);
    }
    // The camera and the month are there for everyone: a list without folder words is an answer, not a silence.
    let folders = all.strip_suffix(&["Canon", "EOS R6 2", "2024", "January"].map(String::from)[..]).unwrap_or_else(|| panic!("{who}: {all:?}"));
    (folders.to_vec(), false)
}

fn put(w: &World, path: &str, n: u32) {
    let full = w.app.store.full(path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, picture(100 + 2 * n)).unwrap();
}

#[tokio::test]
async fn the_words_in_info_come_from_the_folder_as_it_is_shown_to_you() {
    let w = world("words").await;
    let given = format!("{DISK}/Sub/given.jpg");
    put(&w, "ann/Upper/Inner/Day/inner.jpg", 1);
    put(&w, "ann/Upper/Inner/top.jpg", 2);
    put(&w, "ann/Upper/Linked/Day/linked.jpg", 3);
    put(&w, "ann/Upper/Alone/alone.jpg", 4);
    put(&w, &given, 5);
    let drive = post(&w.app, "/api/drives", "ann", json!({"name": "Team"})).await.json;
    let drive_id = drive["id"].as_str().unwrap().to_string();
    put(&w, &format!("+{drive_id}/Plans/drive.jpg"), 6);
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        w.app.store.give_extra_ids(std::slice::from_ref(&given)).unwrap();
    }
    w.app.store.synced_index().unwrap();
    let ids: HashMap<String, String> =
        w.app.store.index().iter().map(|(id, p)| (p.rsplit('/').next().unwrap().trim_end_matches(".jpg").to_string(), id.clone())).collect();
    w.share("ann/Upper/Inner", &[("bob", Role::View), ("deb", Role::Edit)], Role::None);
    w.share("ann/Upper/Linked", &[], Role::View);
    let bob = sharing::Share { people: vec![("bob".to_string(), Role::View)], ..Default::default() };
    sharing::set(&w.app.store, Item::File(&ids["alone"]), &bob).unwrap();
    let v = get(&w.app, &format!("/api/drives/{drive_id}"), Some("ann"), &[]).await.json["version"].clone();
    let team = json!({"members": [["ann", "manager"], ["bob", "viewer"]], "version": v}).to_string();
    let r = send(&w.app, "PUT", &format!("/api/drives/{drive_id}/members"), Some("ann"), &[], &team).await;
    assert_eq!(r.status, 200, "members: {}", r.json);
    // One album with the picture bob was given by itself; eve has it by the album only.
    let album = post(&w.app, "/api/photos/albums", "ann", json!({"name": "Best", "files": [ids["alone"]]})).await.json;
    let album = format!("ann/{}", album["id"].as_str().unwrap());
    post(&w.app, &format!("/api/photos/albums/{album}/members"), "ann", json!({"people": {"bob": "viewer", "eve": "viewer"}})).await;
    let by_album = format!("?album={}", album.replace('/', "%2F"));

    let cases: &[(&str, &str, &str, &[&str])] = &[
        ("one's own", "inner", "ann", &["Upper", "Inner", "Day"]),
        ("one's own, shared by itself", "alone", "ann", &["Upper", "Alone"]),
        ("another's own", "own", "bob", &["Own"]),
        ("a folder in the shared one", "inner", "bob", &["Inner", "Day"]),
        ("the shared folder itself", "top", "bob", &["Inner"]),
        ("the same for an editor", "inner", "deb", &["Inner", "Day"]),
        ("a folder by its link", "linked", "dan", &["Linked", "Day"]),
        ("a single picture", "alone", "bob", &[]),
        ("a given server folder", "disk", "bob", &["Disk"]),
        ("a folder in a given one", "given", "bob", &["Disk", "Sub"]),
        ("given, not chosen for Photos", "given", "cy", &["Disk", "Sub"]),
        ("a shared drive", "drive", "bob", &["Plans"]),
        ("the server's owner", "inner", "boss", &["Upper", "Inner", "Day"]),
    ];
    let mut wrong = Vec::new();
    for (what, pic, who, want) in cases {
        let (got, _) = words(&w.app, &ids[*pic], who, "").await;
        if got != *want {
            wrong.push(format!("{what} ({pic} for {who}): {got:?}, not {want:?}"));
        }
    }
    // By itself and in an album as well: what the album says adds nothing.
    let (both, _) = words(&w.app, &ids["alone"], "bob", &by_album).await;
    if !both.is_empty() {
        wrong.push(format!("shared by itself and in an album: {both:?}"));
    }
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(words(&w.app, &ids["alone"], "eve", &by_album).await, (vec![], true), "by the album alone");
    for (pic, who) in [("alone", "eve"), ("drive", "boss"), ("drive", "cy")] {
        let g = get(&w.app, &format!("/api/photos/info/{}", ids[pic]), Some(who), &[]).await;
        assert!(g.status / 100 == 4 && g.json["keywords"].is_null(), "{pic} for {who}: {} {}", g.status, g.json);
    }
}
