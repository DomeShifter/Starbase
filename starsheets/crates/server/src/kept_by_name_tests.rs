//! The list is whole: every kind is looked for and taken away, and every file and table of the
//! server is either on the list or said to be harmless here.

use std::path::Path;

use serde_json::json;

use super::*;
use crate::store::now;

/// What a place holds: a kind of [`KINDS`], or why a username in it opens nothing.
enum Holds {
    Kind(&'static str),
    Not(&'static str),
}
use Holds::{Kind as K, Not};

/// Every file of the settings folder, by the source file that names it. Red here? A new file that
/// is kept under a username, or holds one that gives or shows somebody something, goes into
/// `KINDS`; otherwise say why it doesn't have to.
const FILES: &[(&str, &str, Holds)] = &[
    ("accounts/session.rs", "\"setup-code\"", Not("a code, no names")),
    ("activity.rs", "\"activity\"", Not("who did what, for showing")),
    ("audiotags.rs", "\"audiotags\"", Not("a cache of sound files")),
    ("auth.rs", "\"sessions.json\"", K("sign-ins")),
    ("auth.rs", "\"setup-code\"", Not("a code, no names")),
    ("auth.rs", "\"users.json\"", Not("the accounts: a removed one is not in it")),
    ("avatar.rs", "\"people\"", K("picture")),
    ("commenting.rs", "\"commenting.json\"", K("comments")),
    ("devices.rs", "\"devices.json\"", K("desktop apps")),
    ("drive_activity.rs", "\"drive-activity\"", Not("who did what, for showing")),
    ("drives.rs", "\"bin.json\"", K("Bin")),
    ("drives.rs", "\"retired.json\"", Not("the removed names: it keeps them out of their old drives")),
    ("imports.rs", "\"imports.json\"", K("imports")),
    ("kanbanbin.rs", "\"kanban-bin.json\"", Not("cards of a board, no owner")),
    ("kept_by_name.rs", "\"users.json\"", Not("the accounts: a removed one is not in it")),
    ("kept_by_name.rs", "name", Not("the kinds themselves")),
    ("log.rs", "\"log.1.txt\"", Not("the log")),
    ("log.rs", "\"log.txt\"", Not("the log")),
    ("mounts.rs", "\"mounts.json\"", Not("by a random key in the person's settings")),
    ("mounts.rs", "&name", Not("the access files, for their times")),
    ("mounts.rs", "ACCESS_CHOICES", Not("only narrows; written again when a folder is given")),
    ("mounts.rs", "BACKUP_CHOICES", Not("what the backup takes along")),
    ("mounts.rs", "name", Not("the access files, for their times")),
    ("photos/albums.rs", "format!(\"albums-{hex}.json\")", K("albums")),
    ("photos/decisions_move.rs", "\"index.json\"", K("file ids")),
    ("photos/decisions_move.rs", "\"photos-index-pre332.sqlite.tmp\"", Not("a copy from before the lines")),
    ("photos/decisions_move.rs", "&name", Not("a copy from before the lines")),
    ("photos/decisions_move.rs", "FILE", K("names in Photos")),
    ("photos/decisions_move.rs", "format!(\"{FILE}.check-failed-{}\", utc())", Not("set aside, never read")),
    ("photos/decisions_move.rs", "format!(\"{FILE}.tmp\")", Not("half written, never read")),
    ("photos/decisions_move.rs", "n", Not("a copy from before the lines")),
    ("photos/decisions_sync.rs", "\"index.json\"", K("file ids")),
    ("photos/decisions_sync.rs", "FILE", K("names in Photos")),
    ("photos/choices.rs", "FILE", Not("only that face data was deleted; stays for older copies of the list")),
    ("photos/choices.rs", "format!(\"{FILE}.tmp\")", Not("half written, never read")),
    ("photos/index_start.rs", "\"photos-cache\"", Not("only read, to find the index used last")),
    ("photos/index_start.rs", "super::decisions_move::FILE", Not("only read here; decisions_sync.rs has it")),
    ("photos/index_copy.rs", "META_COPY", Not("a copy of the index, for when that is damaged")),
    ("photos/keep_moves.rs", "format!(\"keep-undo-{hex}.json\")", K("Keep's Undo")),
    ("photos/locked.rs", "\"locked.json\"", K("Locked")),
    ("photos/removed.rs", "super::decisions_move::FILE", K("names in Photos")),
    ("playable.rs", "\"playable\"", Not("a cache of prepared videos")),
    ("publiclink.rs", "\"publiclinks.json\"", Not("by file")),
    ("sharing.rs", "\"sharing.json\"", K("shares")),
    ("spaces.rs", "\"changed.json\"", Not("who changed what, for showing")),
    ("spaces.rs", "\"layout.json\"", Not("no names")),
    ("start_check.rs", "\"people\"", Not("only looks whether they can be read and written: keeps nothing")),
    ("start_check.rs", "name", Not("only opens the lists every start needs: keeps nothing")),
    ("spaces.rs", "\"people\"", K("settings")),
    ("store.rs", "\"bin.json\"", K("Bin")),
    ("store.rs", "\"folders.json\"", K("folder ids")),
    ("store.rs", "\"index.json\"", K("file ids")),
    ("store.rs", "\"missing.json\"", Not("ids")),
    ("store.rs", "\"versions\"", Not("by file")),
    ("store.rs", "b", Not("whichever of these has a journal")),
    ("store/batch.rs", "\"batches.json\"", K("batches")),
    ("store/claims.rs", "\"claims\"", Not("by file")),
    ("store/purge.rs", "\"bin-purge.json\"", Not("what the Bin's clean-up is at")),
    ("store/transfer.rs", "\"transfers.json\"", K("moves")),
    ("store/uploads.rs", "\"uploads\"", K("uploads")),
    ("store/whole_change.rs", "\"transfers.json\"", K("moves")),
    ("store/whole_change.rs", "name", Not("whichever of these the caller says")),
    ("text_region.rs", "\"regions.json\"", Not("by file")),
    ("thumbs.rs", "\"thumbs\"", Not("a cache of pictures")),
    ("updatecheck.rs", "\"updates.json\"", Not("about new versions of Starbase: no names")),
    ("way_in.rs", "\"users.json\"", Not("the accounts: a removed one is not in it")),
    ("way_in.rs", "\"way-in.json\"", Not("a code for 15 minutes, for the account's id")),
    ("way_in.rs", "format!(\"way-in.{}.tmp\", random_hex(8))", Not("half written, never read")),
    ("words.rs", "\"people\"", K("own words")),
    ("store/reserve.rs", "NAME", Not("random bytes, room for deleting on a full disk")),
];

/// Every table of Photos' index, the same way.
const TABLES: &[(&str, Holds)] = &[
    ("ai_fingerprints", Not("by picture")),
    ("ai_tags", Not("by picture")),
    ("ai_tags_done", Not("by picture")),
    ("ai_tags_removed", Not("by picture")),
    ("date_facts", Not("by picture")),
    ("decision_line", K("names in Photos")),
    ("decision_wait", Not("which line waits for which picture")),
    ("face_confirmed", Not("by face")),
    ("face_open", Not("by face and person number: which question is open")),
    ("face_again", Not("by picture")),
    ("face_answered", Not("one face number: how far the questions were answered")),
    ("face_first", Not("one row: whether the first scan is over")),
    ("face_late", Not("face numbers: old faces that came later")),
    ("face_not", Not("by face")),
    ("face_seen", Not("by picture")),
    ("faces", Not("by picture")),
    ("faces_done", Not("by picture")),
    ("folders", Not("who turned Photos on for a folder: opens nothing")),
    ("lookalike_dismissed", K("names in Photos")),
    ("lookalike_hash", Not("by picture")),
    ("lookalike_pair", Not("by picture")),
    ("lookalike_shot", Not("by picture")),
    ("merges", K("names in Photos")),
    ("people", Not("their names are in person_names")),
    ("person_names", K("names in Photos")),
    ("person_sid", Not("ids")),
    ("photos", Not("by picture")),
    ("settings", K("names in Photos")),
    ("side_facts", Not("by picture")),
];

/// The server's own source files: (name, text without comments and tests).
fn sources() -> Vec<(String, String)> {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut todo, mut out) = (vec![top.clone()], Vec::new());
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.strip_prefix(&top).unwrap().to_string_lossy().into_owned();
            if p.is_dir() {
                todo.push(p);
            } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                let text = text.split("\nmod tests {").next().unwrap();
                out.push((name, text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")));
            }
        }
    }
    assert!(out.len() > 100, "read too few files: {}", out.len());
    out
}

/// The arguments of every `.join(…)` on the settings folder in `text`.
fn joined(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for folder in ["meta()", "meta", "people"] {
        for (i, _) in text.match_indices(folder) {
            let own = |c: char| c.is_alphanumeric() || c == '_' || c == '"';
            let rest = text[i + folder.len()..].trim_start();
            if text[..i].ends_with(own) || !rest.starts_with(".join(") {
                continue;
            }
            let (arg, mut depth) = (&rest[".join(".len()..], 1);
            let end = arg.find(|c| {
                depth += i32::from(c == '(') - i32::from(c == ')');
                depth == 0
            });
            out.push(arg[..end.unwrap()].to_string());
        }
    }
    out
}

#[test]
fn every_file_and_table_is_on_the_list_or_said_to_be_harmless() {
    assert_eq!(joined("a.meta().join(\"x.json\"); meta\n .join(f(1)); my_meta.join(b)"), ["\"x.json\"", "f(1)"], "the scan itself");
    let (mut files, mut tables) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for (name, text) in sources() {
        files.extend(joined(&text).into_iter().map(|arg| (name.clone(), arg)));
        let made = text.split("CREATE TABLE ").skip(1).map(|t| t.trim_start_matches("IF NOT EXISTS "));
        tables.extend(made.map(|t| t.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap().to_string()));
    }
    let listed = FILES.iter().map(|(f, arg, _)| (f.to_string(), arg.to_string())).collect();
    let new: Vec<_> = files.symmetric_difference(&listed).collect();
    assert!(new.is_empty(), "say in FILES what these hold (or take out what is gone): {new:?}");
    let listed = TABLES.iter().map(|(t, _)| t.to_string()).collect();
    let new: Vec<_> = tables.symmetric_difference(&listed).collect();
    assert!(new.is_empty(), "say in TABLES what these hold (or take out what is gone): {new:?}");
    let said: Vec<&Holds> = FILES.iter().map(|(_, _, h)| h).chain(TABLES.iter().map(|(_, h)| h)).collect();
    for h in &said {
        match h {
            K(kind) => assert!(KINDS.iter().any(|k| k.name == *kind), "no such kind: {kind}"),
            Not(why) => assert!(!why.is_empty()),
        }
    }
    for kind in KINDS.iter().filter(|k| !["folder", "others' albums"].contains(&k.name)) {
        assert!(said.iter().any(|h| matches!(h, K(k) if *k == kind.name)), "{} is kept nowhere", kind.name);
    }
}

fn write(s: &Store, file: &str, holds: &Value) {
    let path = s.meta().join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, holds.to_string()).unwrap();
}

/// A server where zelda has something of every kind.
fn world() -> Store {
    let root = crate::testapp::temp_folder("kept-by-name");
    std::fs::create_dir_all(&root).unwrap();
    let s = Store { root, keep: 3, spaces: true };
    for u in ["boss", "ann", "zelda"] {
        auth::add(&s, u, u, &format!("{u}password")).unwrap();
        std::fs::create_dir_all(s.full(u)).unwrap();
    }
    std::fs::create_dir_all(s.full("zelda/Letters")).unwrap();
    std::fs::write(s.full("zelda/Letters/a.txt"), "dear").unwrap();
    std::fs::write(s.full("ann/b.txt"), "b").unwrap();
    s.synced_index().unwrap();
    s.synced_folders().unwrap();
    write(&s, "bin.json", &json!({"zelda/old.txt": {"original": "zelda/old.txt"}, "ann/x.txt": {"original": "ann/x.txt"}}));
    auth::new_session(&s, "zelda").unwrap();
    write(&s, "devices.json", &json!({"devices": {"h": {"user": "zelda", "used": now()}, "i": {"user": "ann", "used": now()}}}));
    let b = s.synced_index().unwrap().into_iter().find(|(_, p)| p == "ann/b.txt").unwrap().0;
    let share = sharing::Share { people: vec![("zelda".into(), sharing::Role::View)], ..Default::default() };
    sharing::set(&s, sharing::Item::File(&b), &share).unwrap();
    write(&s, "commenting.json", &json!({"owned": {"f": {"zelda": {}, "ann": {}}}}));
    let hex = |who: &str| who.bytes().map(|b| format!("{b:02x}")).collect::<String>();
    write(&s, &format!("albums-{}.json", hex("zelda")), &json!({"albums": []}));
    write(&s, &format!("albums-{}.json", hex("ann")), &json!({"albums": [{"id": "a", "members": [["zelda", "viewer"]], "added": {"f": "zelda"}}]}));
    write(&s, &format!("keep-undo-{}.json", hex("zelda")), &json!({"records": []}));
    let zelda = auth::users(&s).into_iter().find(|u| u.username == "zelda").unwrap();
    spaces::set_star(&s, &zelda, "f:x", true).unwrap();
    words::add(&s, "zelda", "triforce").unwrap();
    avatar::keep(&s, "zelda", b"jpeg").unwrap();
    write(&s, "locked.json", &json!({"files": {"f": "zelda", "g": "ann"}}));
    let end = now() as i64;
    for (file, done) in [("transfers.json", "closed"), ("batches.json", "done")] {
        write(&s, file, &json!({"j": {"who": "zelda", "state": done, "ended": end}, "k": {"who": "ann", "state": done, "ended": end}}));
    }
    write(&s, "imports.json", &json!({"d": {"f": {"by": "zelda", "at": 1}, "g": {"by": "ann", "at": 1}}}));
    let photos = crate::photos::service(&s).expect("photos starts");
    photos.say_for_test("zelda");
    photos.say_for_test("ann");
    s
}

fn upload(s: &Store) -> std::path::PathBuf {
    let file = "uploads/0123456789abcdef0123456789abcdef.json";
    write(s, file, &json!({"who": "zelda", "folder": "ann", "name": "a", "size": 1}));
    s.meta().join(file)
}

fn left(s: &Store, who: &str) -> Vec<&'static str> {
    KINDS.iter().filter(|k| (k.left)(s, who).unwrap().is_some()).map(|k| k.name).collect()
}

#[test]
fn every_kind_is_looked_for_and_taken_away() {
    let s = world();
    let up = upload(&s);
    let all: Vec<&str> = KINDS.iter().map(|k| k.name).collect();
    assert_eq!(left(&s, "zelda"), all, "each kind is seen (a new one: give zelda something of it in `world`)");
    let anns = left(&s, "ann");
    std::fs::remove_file(up).unwrap();
    // A folder of her own that a removal moves away, with everything else.
    assert_eq!(spaces::remove_account(&s, "zelda").unwrap().as_deref(), Some("boss/Removed – zelda"));
    assert_eq!(left(&s, "zelda"), [""; 0]);
    assert_eq!(left(&s, "ann"), anns, "nobody else loses anything");
    // Nothing says her name any more, but what is said to be harmless.
    let fine = [
        "retired.json",
        "log.txt",
        "drive-activity",
        "activity",
        "photos-cache",
        "changed.json",
        "photos-decisions.jsonl",
        "photos-index-copy.sqlite",
        "photos-choices.json",
    ];
    let mut todo = vec![s.meta()];
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let (p, name) = e.map(|e| (e.path(), e.file_name().to_string_lossy().into_owned())).unwrap();
            if fine.contains(&name.as_str()) {
                continue;
            }
            assert!(!name.contains("zelda") && !name.contains("7a656c6461"), "{}", p.display());
            if p.is_dir() {
                todo.push(p);
                continue;
            }
            let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).replace("Removed – zelda", "").replace("removed:zelda", "");
            assert!(!text.contains("zelda"), "{}: {text}", p.display());
        }
    }
    assert!(auth::add(&s, "zelda", "New", "zeldapassword").is_ok());
}

/// The accounts were saved and nothing after that: whatever one kind leaves, the name stays shut.
#[test]
fn any_kind_that_stays_keeps_the_name() {
    let s = world();
    let up = upload(&s);
    let users = s.meta().join("users.json");
    auth::remove_from(&s, s.load_json(&users), "zelda").unwrap();
    let mut still: Vec<&Kind> = KINDS.iter().collect();
    for kind in KINDS {
        let why = no_left_overs(&s, "zelda").unwrap_err();
        for k in &still {
            let what = (k.left)(&s, "zelda").unwrap().unwrap_or_else(|| panic!("{} went with another", k.name));
            assert!(why.contains(&what), "{}: {why}", k.name);
        }
        match kind.name {
            // These two go in one step with the kind before them.
            "albums" | "others' albums" => {
                photolink::hand_over_albums(&s, &auth::users(&s), "zelda", "boss").unwrap();
                still.retain(|k| (k.left)(&s, "zelda").unwrap().is_some());
                continue;
            }
            "sign-ins" | "desktop apps" => {
                (kind.forget)(&s, "zelda").unwrap();
                still.retain(|k| (k.left)(&s, "zelda").unwrap().is_some());
                continue;
            }
            "uploads" => std::fs::remove_file(&up).unwrap(),
            "folder" => std::fs::remove_dir_all(s.full("zelda")).unwrap(),
            "file ids" => write(&s, "index.json", &json!({})),
            "folder ids" => write(&s, "folders.json", &json!({})),
            "Bin" => write(&s, "bin.json", &json!({})),
            _ => (kind.forget)(&s, "zelda").unwrap(),
        }
        still.retain(|k| k.name != kind.name);
    }
    assert_eq!(no_left_overs(&s, "zelda"), Ok(()));
}

/// A list that is there but can't be read as one is taken for empty by the places that change it: the
/// removal must not say that all is put away, for nobody knows what is in it.
#[test]
fn a_removal_that_cant_read_a_list_is_said_to_be_unfinished() {
    for file in ["commenting.json", "imports.json", "batches.json"] {
        let s = world();
        std::fs::write(s.meta().join(file), "{\"cut o").unwrap();
        let r = spaces::remove_account(&s, "zelda");
        assert!(r.as_ref().is_err_and(|e| e.contains("may not all be put away")), "{file}: {r:?}");
        assert!(s.full("boss/Removed – zelda/Letters/a.txt").is_file(), "{file}: the rest is still done");
        assert_eq!(std::fs::read_to_string(s.meta().join(file)).unwrap(), "{\"cut o", "{file}: left as it is, for mending");
        assert!(no_left_overs(&s, "zelda").is_err(), "{file}");
    }
}

/// Every file of a person in `people/` is theirs alone: a kind whose file would be another
/// account's settings needs its part in [`PARTS`], and no new account may end in one.
#[test]
fn no_new_account_can_own_anothers_file() {
    let s = world();
    let mut seen = 0;
    for e in std::fs::read_dir(s.meta().join("people")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        let Some(as_settings) = name.strip_suffix(".json").filter(|n| *n != "zelda" && n.starts_with("zelda")) else { continue };
        seen += 1;
        assert!(new_name(&s, as_settings).is_err(), "an account called {as_settings} would have {name} for its settings");
    }
    assert!(seen > 0, "control: the dictionary");
}
