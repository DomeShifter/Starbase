//! Card 348 H4: the extra folders are still read one at a time, from their place in `LazyTree`.

use serde_json::json;

use super::driver::{Driver, FakeServer, Reply};
use crate::store::Method;

const MUSIC: &str = "bob/starbase-mounts/Music";
const FILMS: &str = "bob/starbase-mounts/Films";

/// The whole list names two extra folders; a read of one folder (`?folder=`) gets no answer.
fn server() -> std::rc::Rc<FakeServer> {
    let s = FakeServer::new();
    s.on_fn(Method::Get, "api/files", |r| {
        if r.query("folder").is_some() {
            return Reply::Hold;
        }
        Reply::Json(
            200,
            json!({"admin": false, "extra_folders": [MUSIC, FILMS], "files": [], "folder_info": {}, "folders": ["bob"], "moving": {}, "people": [],
                "shared": {"files": [], "folders": [], "roles": {}}, "space": "bob"}),
        )
    });
    s
}

/// How many reads of one folder were sent so far.
fn folder_reads(s: &FakeServer) -> usize {
    s.sent(Method::Get, "api/files").iter().filter(|r| r.query("folder").is_some()).count()
}

#[test]
fn lazy_whole_list_read_forgets_what_was_asked_and_keeps_the_rest() {
    let s = server();
    let mut d = Driver::drive(&s);
    assert_eq!(d.home().lazy.extra_folders, [MUSIC, FILMS]);
    assert_eq!(folder_reads(&s), 2, "each extra folder's first level is read once, straight away");
    {
        let l = &mut d.home_mut().lazy;
        l.asked.insert(format!("{MUSIC}\nsong"));
        l.asked.insert(format!("{MUSIC}/Rock\n"));
        l.done.insert(MUSIC.into());
        l.failed.insert(FILMS.into());
        l.capped.insert("song".into());
        l.scope_all = true;
    }
    d.frames(4);
    assert_eq!(folder_reads(&s), 2, "not read again while nothing changed");
    let ctx = d.h.ctx.clone();
    d.home_mut().refresh(&ctx);
    d.frames(4);
    assert_eq!(folder_reads(&s), 4, "both are read again after the whole list");
    let l = &d.home().lazy;
    let mut asked: Vec<&str> = l.asked.iter().map(String::as_str).collect();
    asked.sort();
    assert_eq!(asked, [format!("{FILMS}\n"), format!("{MUSIC}\n")], "the search and the folder below are forgotten");
    assert!(l.done.contains(MUSIC) && l.failed.contains(FILMS) && l.capped.contains("song") && l.scope_all);
}

#[test]
fn lazy_late_answers_mark_only_their_own_folder_and_search() {
    let s = server();
    let mut d = Driver::drive(&s);
    let h = d.home_mut();
    h.take_lazy(json!({"lazy": MUSIC, "q": "song", "capped": true, "files": [], "folders": []}));
    h.take_lazy(json!({"lazy_failed": FILMS}));
    h.take_lazy(json!({"lazy": MUSIC, "q": "other", "capped": false, "files": [], "folders": []}));
    let l = &h.lazy;
    assert!(l.capped.contains("song") && !l.capped.contains("other"), "a later full answer leaves the first one's mark");
    assert!(l.done.contains(MUSIC) && !l.done.contains(FILMS));
    assert!(l.failed.contains(FILMS) && !l.failed.contains(MUSIC));
}

#[test]
fn lazy_changed_folder_alone_is_read_again() {
    let s = server();
    let mut d = Driver::drive(&s);
    let ctx = d.h.ctx.clone();
    d.home_mut().lazy.asked.extend([format!("{MUSIC}\n"), format!("{MUSIC}\nsong"), format!("{FILMS}\n")]);
    let before = folder_reads(&s);
    d.home_mut().folder_changed(&ctx, MUSIC);
    assert_eq!(folder_reads(&s), before + 1, "one read, of that folder");
    let l = &d.home().lazy;
    assert!(!l.asked.contains(&format!("{MUSIC}\nsong")), "its searches are asked again too");
    assert!(l.asked.contains(&format!("{MUSIC}\n")), "it is being read now");
    assert!(l.asked.contains(&format!("{FILMS}\n")), "the other folder is left alone");
}
