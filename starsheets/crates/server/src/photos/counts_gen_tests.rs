//! Card 312 P3.3: the counts poll answers from a generation counter. While nothing changed it
//! takes no store lock and counts nothing again (the shared folders' numbers are kept with the
//! access number and the journal's boot + number); any change (a delete, an add, an add and a
//! delete that leave the same count, a share given or taken away) moves the generation and the
//! next poll counts again and carries the new numbers.

use super::http::{get, send};
use super::*;
use crate::{Shared, auth, sharing};

fn put(app: &Shared, p: &str, w: u32) {
    let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(app.store.full(p).parent().unwrap()).unwrap();
    std::fs::write(app.store.full(p), jpeg(&halves(w, 20))).unwrap();
}

async fn counts(app: &Shared, who: &str) -> Value {
    let c = get(app, "/api/photos?counts=1", Some(who), &[]).await;
    assert_eq!(c.status, 200, "{}", c.json);
    c.json
}

/// Polls until `ok(counts)` holds (the index reads new files in the background).
async fn until(app: &Shared, who: &str, why: &str, ok: impl Fn(&Value) -> bool) -> Value {
    let t = Instant::now();
    loop {
        let c = counts(app, who).await;
        if ok(&c) {
            return c;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "{why}: {c}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn library() -> (Shared, Arc<Photos>) {
    let root = tmp("counts-stamp");
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    for (u, n) in [("boss", "Boss"), ("ann", "Ann"), ("bob", "Bob")] {
        auth::add(&s, u, n, &format!("{u}password")).unwrap();
    }
    for (p, w) in [("ann/Shared/a.jpg", 40), ("ann/Shared/b.jpg", 30), ("ann/Own/c.jpg", 20)] {
        std::fs::create_dir_all(s.full(p).parent().unwrap()).unwrap();
        std::fs::write(s.full(p), jpeg(&halves(w, 20))).unwrap();
    }
    s.synced_index().unwrap();
    let id = s.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Shared").unwrap().0.clone();
    sharing::update(&s, sharing::Item::Folder(&id), "ann/Shared", &json!({"people": {"bob": "view"}}), sharing::Role::Owner).unwrap();
    let app: Shared = Arc::new(crate::App {
        store: s,
        base: root,
        lock: &crate::store::LOCK,
        location: "here".into(),
        auth: true,
        site: None,
        rooms: crate::live::Rooms::default(),
        imports: Default::default(),
        oidc: None,
    });
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Own", Some("ann"), &[], "").await.status, 200);
    assert_eq!(send(&app, "POST", "/api/photos/enable?folder=ann/Shared", Some("ann"), &[], "").await.status, 200);
    let svc = service(&app.store).unwrap();
    (app, svc)
}

fn shared_n(c: &Value) -> u64 {
    c["shared_folders"].as_object().map_or(0, |m| m.values().filter_map(Value::as_u64).sum())
}

/// Polls with nothing changed count nothing again; every kind of change is seen by the next poll.
#[tokio::test]
async fn a_counts_poll_after_a_change_returns_the_new_counts_same_count_change_too() {
    let (app, svc) = library().await;
    until(&app, "bob", "bob sees the shared folder's 2 pictures", |c| shared_n(c) == 2).await;
    // Settle first: Photos' workers read the new pictures in the background and each read moves the
    // generation (and so legitimately recounts). Quiet = nothing waiting, the same stamp 8 polls in a row.
    let (mut quiet, mut last) = (0, json!(null));
    let t = Instant::now();
    let first = loop {
        let c = counts(&app, "bob").await;
        quiet = if c["waiting"] == 0 && c["gen"] == last { quiet + 1 } else { 0 };
        last = c["gen"].clone();
        if quiet >= 8 {
            break c;
        }
        assert!(t.elapsed() < Duration::from_secs(30), "the library never went quiet: {c}");
        tokio::time::sleep(Duration::from_millis(150)).await;
    };
    let after_first = library::shared_recounts(&svc, "bob");
    assert!(after_first >= 1, "the shared folders were counted");
    for _ in 0..20 {
        let c = counts(&app, "bob").await;
        assert_eq!((c["gen"].clone(), shared_n(&c)), (first["gen"].clone(), 2), "nothing changed: the same answer");
    }
    assert_eq!(library::shared_recounts(&svc, "bob"), after_first, "20 quiet polls counted nothing again");

    // A delete: the count drops, the generation moves.
    let mut stamp = first["gen"].clone();
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::remove_file(app.store.full("ann/Shared/b.jpg")).unwrap();
        svc.with_db(|ix| ix.remove("ann/Shared/b.jpg").unwrap());
    }
    let c = until(&app, "bob", "the delete shows", |c| shared_n(c) == 1).await;
    assert_ne!(c["gen"], stamp, "a delete moves the generation");
    stamp = c["gen"].clone();

    // An add and a delete between two polls: the SAME count (1), a different picture.
    put(&app, "ann/Shared/d.jpg", 25);
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::remove_file(app.store.full("ann/Shared/a.jpg")).unwrap();
        svc.with_db(|ix| ix.remove("ann/Shared/a.jpg").unwrap());
    }
    app.store.synced_index().unwrap();
    let t = Instant::now();
    let c = loop {
        let c = counts(&app, "bob").await;
        if c["gen"] != stamp {
            break c;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "a same-count change never moved the generation: {c}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_ne!(c["gen"], stamp, "a same-count change moves the generation");
    let before = library::shared_recounts(&svc, "bob");
    let c = until(&app, "bob", "the add shows", |c| shared_n(c) == 1 && c["waiting"] == 0).await;
    assert_eq!(shared_n(&c), 1);
    assert!(library::shared_recounts(&svc, "bob") >= before, "recounted for the change");
    stamp = c["gen"].clone();

    // An add: the count rises.
    put(&app, "ann/Shared/e.jpg", 35);
    app.store.synced_index().unwrap();
    let c = until(&app, "bob", "the add shows", |c| shared_n(c) == 2).await;
    assert_ne!(c["gen"], stamp);
    stamp = c["gen"].clone();

    // A second share given (no picture row changes, only who may see what): bob's numbers count it at once.
    let own = app.store.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Own").unwrap().0.clone();
    sharing::set(
        &app.store,
        sharing::Item::Folder(&own),
        &sharing::Share { people: vec![("bob".into(), sharing::Role::View)], link: sharing::Role::None, ..Default::default() },
    )
    .unwrap();
    let c = until(&app, "bob", "the second share shows", |c| shared_n(c) == 3).await;
    assert_ne!(c["gen"], stamp);
    stamp = c["gen"].clone();

    // The share taken away: bob's shared numbers go at once (the access number moved).
    let id = app.store.synced_folders().unwrap().iter().find(|(_, f)| *f == "ann/Shared").unwrap().0.clone();
    sharing::set(&app.store, sharing::Item::Folder(&id), &sharing::Share { people: vec![], link: sharing::Role::None, ..Default::default() })
        .unwrap();
    let c = counts(&app, "bob").await;
    assert_eq!(shared_n(&c), 1, "the first share taken away, the second one stays: {c}");
    assert_ne!(c["gen"], stamp);
}

/// A person's kept numbers are never another person's: ann polls between bob's polls.
#[tokio::test]
async fn kept_shared_counts_are_per_person() {
    let (app, svc) = library().await;
    until(&app, "bob", "bob sees 2", |c| shared_n(c) == 2).await;
    for _ in 0..3 {
        let a = counts(&app, "ann").await;
        assert_eq!(shared_n(&a), 0, "ann's own shared folders are not 'shared with me': {a}");
        assert_eq!(shared_n(&counts(&app, "bob").await), 2, "bob still sees his");
    }
    assert!(library::shared_recounts(&svc, "bob") >= 1 && library::shared_recounts(&svc, "ann") >= 1, "each person counted once for themselves");
}

/// Card 312 P3.3 measure (run by hand: `-- --ignored --nocapture poll_cost_100k_files`): the server time of one
/// counts poll on a server holding 100,000 files, the old way (the shared folders counted again on every poll:
/// a walk over every file the person may see, under the store lock) and now (kept with the generation).
#[tokio::test]
#[ignore]
async fn poll_cost_100k_files() {
    let (app, svc) = library().await;
    until(&app, "bob", "bob sees 2", |c| shared_n(c) == 2).await;
    {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for i in 0..100_000 {
            let dir = app.store.full(&format!("ann/Docs/{:03}", i / 1000));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("f{i}.txt")), b"x").unwrap();
        }
    }
    app.store.synced_index().unwrap();
    // Let Photos' own scanner finish with the 100,000 files: then the polls are quiet ones.
    let mut quiet = 0;
    let mut last = counts(&app, "bob").await["gen"].clone();
    for _ in 0..120 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let g = counts(&app, "bob").await["gen"].clone();
        quiet = if g == last { quiet + 1 } else { 0 };
        last = g;
        if quiet >= 4 {
            break;
        }
    }
    println!("POLL-COST quiet polls in a row: {quiet}");
    let me = auth::users(&app.store).into_iter().find(|u| u.username == "bob");
    let runs = 20;
    let t = Instant::now();
    for _ in 0..runs {
        std::hint::black_box(library::shared_counts(&app, &svc, me.as_ref()));
    }
    let old = t.elapsed() / runs;
    counts(&app, "bob").await;
    let t = Instant::now();
    for _ in 0..runs {
        std::hint::black_box(library::shared_counts_kept(&app, &svc, me.as_ref()));
    }
    let new = t.elapsed() / runs;
    let t = Instant::now();
    for _ in 0..runs {
        counts(&app, "bob").await;
    }
    let whole = t.elapsed() / runs;
    // A route that does nothing, through the same test harness (sign-in, router): the harness's own cost.
    let t = Instant::now();
    for _ in 0..runs {
        get(&app, "/api/no-such-route", Some("bob"), &[]).await;
    }
    let harness = t.elapsed() / runs;
    let bob = me.clone();
    let t = Instant::now();
    for _ in 0..runs {
        std::hint::black_box(routes::stars_of(&app, bob.as_ref()).await);
    }
    let stars = t.elapsed() / runs;
    println!(
        "POLL-COST 100000 files: shared folders counted per poll, old {old:?}; now {new:?}; whole counts route now {whole:?} (of which the settings read for stars {stars:?}); an empty route through the same harness {harness:?}"
    );
    assert!(new * 20 < old, "kept answer is over 20x cheaper: {new:?} vs {old:?}");
}
