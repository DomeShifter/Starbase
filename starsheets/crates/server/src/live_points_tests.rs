//! Card 401: a paste made offline goes in when the room it was made in is gone but the file still
//! holds exactly what it was made on; never when the contents differ.
use super::*;

/// A folder with one spreadsheet of this kind.
fn folder_of(kind: &str) -> std::path::PathBuf {
    let dir = folder();
    if kind == "csv" {
        std::fs::remove_file(dir.join("t.xlsx")).unwrap();
        std::fs::write(dir.join("t.csv"), "x,b\n1,2\n").unwrap();
    }
    dir
}

/// Comes back with a paste made on revision `base`; whether the server took it.
fn back(app: &Shared, file: &str, conn: &str, base: u64) -> bool {
    let mut t = join_as(app, file, conn, "tab", None, true);
    t.session.sync_log = None;
    t.session.execute("edit.copy", json!({"range": "A1"})).unwrap();
    t.session.sync_log = Some(Vec::new());
    t.seq = base;
    edit(app, file, &mut t, "edit.paste", json!({"at": "D4"}));
    loop {
        match next(&mut t) {
            ToClient::Applied { client, cseq, .. } if client == t.name && cseq == t.cseq => return true,
            ToClient::Rejected { cseq, .. } if cseq == t.cseq => return false,
            _ => {}
        }
    }
}

/// Joins, types when `types`, waits until that is saved; the revision heard of last.
fn worked(app: &Shared, file: &str, conn: &str, types: bool) -> u64 {
    let mut a = join_as(app, file, conn, "tab", None, true);
    if types {
        edit(app, file, &mut a, "cell.set", json!({"cell": "B1", "input": conn}));
        take_applied(&mut a);
        saved(&mut a);
    }
    a.seq
}

/// As a release does it: everything is saved, and another server opens the folder.
fn restarted(app: &Shared, dir: &Path) -> (Shared, String) {
    app.rooms.stop(app, Duration::from_secs(30));
    serve(dir)
}

#[test]
fn points_alone_and_offline_while_the_room_closed() {
    for kind in ["xlsx", "csv"] {
        let (app, file) = serve(&folder_of(kind));
        let base = worked(&app, &file, "c1", true);
        leave(&app, &file, "c1");
        let end = Instant::now() + Duration::from_secs(60);
        while app.rooms.open_count() > 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(app.rooms.open_count(), 0, "the room closed");
        assert!(back(&app, &file, "c2", base), "{kind}");
    }
}

#[test]
fn points_alone_and_offline_over_restarts() {
    for (kind, types) in [("xlsx", true), ("xlsx", false), ("csv", true), ("csv", false)] {
        let dir = folder_of(kind);
        let (app, file) = serve(&dir);
        let base = worked(&app, &file, "c1", types);
        let (app, file) = restarted(&app, &dir);
        // Somebody looks at it, and it starts again: the contents are still the same.
        let looked = join(&app, &file, "ben").seq;
        assert_ne!(looked, base);
        let (app, file) = restarted(&app, &dir);
        assert!(back(&app, &file, "c2", base), "{kind}, typed: {types}");
        // It went in: what somebody made on the copy before it is late now.
        let mut ben = join(&app, &file, "ben");
        ben.seq = looked;
        edit(&app, &file, &mut ben, "home.autofitColumnWidth", json!({"cols": "A:B"}));
        assert!(matches!(next(&mut ben), ToClient::Rejected { .. }), "{kind}, typed: {types}");
    }
}

/// Unsaved when the server stops: the stop saves it, so it is still what she made the paste on.
#[test]
fn points_a_release_right_after_typing() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let mut a = join_as(&app, &file, "c1", "tab", None, true);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "B1", "input": "1"}));
    take_applied(&mut a);
    let (app, file) = restarted(&app, &dir);
    assert!(back(&app, &file, "c2", a.seq));
}

/// A refusal changes nothing in the file: what was made after hearing it still fits.
#[test]
fn points_after_a_refusal() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let start = worked(&app, &file, "c1", false);
    let mut ben = join(&app, &file, "ben");
    edit(&app, &file, &mut ben, "cell.set", json!({"cell": "C1", "input": "ben"}));
    take_applied(&mut ben);
    saved(&mut ben);
    assert!(!back(&app, &file, "c2", start), "late");
    let heard = join(&app, &file, "ada").seq;
    let (app, file) = restarted(&app, &dir);
    assert!(back(&app, &file, "c3", heard));
}

#[test]
fn points_somebody_elses_change_in_between_refuses() {
    for kind in ["xlsx", "csv"] {
        let dir = folder_of(kind);
        let (app, file) = serve(&dir);
        let base = worked(&app, &file, "c1", true);
        let (app, file) = restarted(&app, &dir);
        let mut ben = join(&app, &file, "ben");
        edit(&app, &file, &mut ben, "cell.set", json!({"cell": "C1", "input": "ben"}));
        take_applied(&mut ben);
        assert!(!back(&app, &file, "c2", base), "{kind}: in the room he changed it in");
        saved(&mut ben);
        let (app, file) = restarted(&app, &dir);
        assert!(!back(&app, &file, "c3", base), "{kind}: and in the next");
    }
}

/// The file as Excel would leave it: other contents, our hidden section kept.
fn outside_edit(dir: &Path) {
    let mut s = Session::new();
    let bytes = std::fs::read(dir.join("t.xlsx")).unwrap();
    s.execute("file.open", json!({"name": "t.xlsx", "base64": gridcraft_engine::io::base64_encode(&bytes)})).unwrap();
    s.execute("cell.set", json!({"cell": "C1", "input": "excel"})).unwrap();
    let wb = s.active().unwrap().wb.clone();
    std::fs::write(dir.join("t.xlsx"), gridcraft_engine::io::save_bytes(&wb, "t.xlsx").unwrap()).unwrap();
}

#[test]
fn points_an_edit_outside_in_between_refuses() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let base = worked(&app, &file, "c1", true);
    app.rooms.stop(&app, Duration::from_secs(30));
    outside_edit(&dir);
    let (app, file) = serve(&dir);
    assert!(!back(&app, &file, "c2", base));
}

/// The same while the room is open: it reads the file again, and closes.
#[test]
fn points_an_edit_outside_an_open_room_refuses() {
    let dir = folder();
    let (app, file) = serve(&dir);
    let base = worked(&app, &file, "c1", true);
    let mut ben = join(&app, &file, "ben");
    outside_edit(&dir);
    while !matches!(next(&mut ben), ToClient::Reset { .. }) {}
    assert!(!back(&app, &file, "c2", base));
    let now = join(&app, &file, "ada").seq;
    let (app, file) = restarted(&app, &dir);
    let same = killed(&dir);
    assert!(back(&app, &file, "c3", now), "what was made on their version fits it");
    let (app, file) = serve(&same);
    assert!(!back(&app, &file, "c4", base));
}

#[test]
fn points_a_restored_version_refuses() {
    let dir = folder();
    let (app, file) = serve(&dir);
    worked(&app, &file, "c1", true);
    let older = std::fs::read(dir.join("t.xlsx")).unwrap();
    let base = worked(&app, &file, "c2", true);
    app.rooms.stop(&app, Duration::from_secs(30));
    std::fs::write(dir.join("t.xlsx"), older).unwrap();
    let (app, file) = serve(&dir);
    assert!(!back(&app, &file, "c3", base));
}

/// The server was killed with a change she heard of not saved: the file is older than her copy.
#[test]
fn points_a_change_lost_with_the_server_refuses() {
    let dir = folder();
    let (app, file) = serve(&dir);
    worked(&app, &file, "c1", true);
    let mut a = join_as(&app, &file, "c2", "tab", None, true);
    let now = killed(&dir);
    edit(&app, &file, &mut a, "cell.set", json!({"cell": "B2", "input": "lost"}));
    take_applied(&mut a);
    let (app, file) = serve(&now);
    assert!(!back(&app, &file, "c3", a.seq));
}

/// What the server noted can't be read, or belongs to other contents: refused.
#[test]
fn points_unreadable_notes_refuse() {
    for bad in ["", "{", "{\"sha\": 3, \"revs\": 4}", "{\"revs\": [REV]}", "{\"sha\": \"0\", \"revs\": [REV]}"] {
        let dir = folder();
        let (app, file) = serve(&dir);
        let base = worked(&app, &file, "c1", true);
        app.rooms.stop(&app, Duration::from_secs(30));
        std::fs::write(dir.join(".starsheets/versions").join(&file).join("live.json"), bad.replace("REV", &base.to_string())).unwrap();
        let (app, file) = serve(&dir);
        assert!(!back(&app, &file, "c2", base), "{bad}");
    }
}
