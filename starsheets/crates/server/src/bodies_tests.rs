//! Card 693: a save never waits for somebody else's upload (bodies.rs), and an upload's bytes are
//! on the disk before the store lock is taken (store/ahead.rs).
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use tokio::task::JoinSet;
use tower::ServiceExt;

use super::tests::{Got, cookie_of, owned, post, send};
use super::*;

const MB: u64 = 1024 * 1024;
/// Far longer than any step here takes: only a request that would wait for ever meets it.
const STUCK: Duration = Duration::from_secs(20);

type Meanwhile = Box<dyn FnOnce(&Path) + Send>;
static WRITTEN: Mutex<Vec<(PathBuf, Meanwhile)>> = Mutex::new(Vec::new());

/// Runs once, when an upload's bytes into `folder` were written ahead of the store lock; it is
/// given the file they are in.
fn once_written(folder: &Path, f: impl FnOnce(&Path) + Send + 'static) -> Arc<AtomicBool> {
    let ran = Arc::new(AtomicBool::new(false));
    let said = ran.clone();
    let f: Meanwhile = Box::new(move |at: &Path| {
        f(at);
        said.store(true, Ordering::SeqCst);
    });
    WRITTEN.lock().unwrap().push((folder.to_path_buf(), f));
    ran
}

/// Called by the store in that instant.
pub(crate) fn written(at: &Path) {
    let found = {
        let mut waiting = WRITTEN.lock().unwrap();
        waiting.iter().position(|(f, _)| Some(f.as_path()) == at.parent()).map(|i| waiting.remove(i).1)
    };
    if let Some(f) = found {
        f(at);
    }
}

/// The owner "boss" with a folder "boss/Up" that Ben may edit.
struct Team {
    app: Shared,
    ip: String,
    boss: String,
    ben: String,
}

impl Team {
    async fn new() -> Team {
        let (app, ip, boss) = owned().await;
        let made = post(&app, &ip, "/api/users", &boss, json!({"username": "s693ben", "name": "Ben", "password": "s693password"})).await;
        assert_eq!(made.status, 200, "{:?}", made.json);
        let ben = cookie_of(&post(&app, &ip, "/api/login", "", json!({"username": "s693ben", "password": "s693password"})).await);
        let t = Team { app, ip, boss, ben };
        let made = post(&t.app, &t.ip, "/api/folders?path=boss&name=Up", &t.boss, json!({})).await;
        assert!(made.status < 300, "{:?}", made.json);
        let shared = t.share("edit").await;
        assert_eq!(shared.status, 200, "{:?}", shared.json);
        t
    }

    async fn share(&self, role: &str) -> Got {
        post(&self.app, &self.ip, "/api/folders/sharing?path=boss%2FUp", &self.boss, json!({"people": {"s693ben": role}})).await
    }

    fn up(&self) -> PathBuf {
        self.app.store.full("boss/Up")
    }

    /// The names in boss/Up: (shown, hidden).
    fn names(&self) -> (Vec<String>, Vec<String>) {
        let mut all: Vec<String> = std::fs::read_dir(self.up()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        all.sort();
        all.into_iter().partition(|n| !n.starts_with('.'))
    }

    /// A request with its real length, as a browser sends it.
    async fn ask(&self, method: &str, uri: &str, who: &str, body: Vec<u8>) -> Got {
        let length = body.len().to_string();
        let extra = [("content-length", length.as_str()), ("if-match", "*")];
        let asked = send(&self.app, &self.ip, method, uri, who, &extra, body);
        tokio::time::timeout(STUCK, asked).await.unwrap_or_else(|_| panic!("{method} {uri} waits for somebody else"))
    }

    /// Ben starts an upload in pieces into boss/Up; its id.
    async fn start(&self, name: &str, size: usize) -> String {
        let g = self.ask("POST", &start_url(name, size), &self.ben, vec![]).await;
        assert_eq!(g.status, 200, "{:?}", g.json);
        g.json["upload"].as_str().unwrap().to_string()
    }

    /// Ben sends a body that says it has `length` bytes, sends one and then nothing more. `begun`
    /// counts those the server has begun to read.
    fn slow(&self, all: &mut JoinSet<u16>, begun: &Arc<AtomicUsize>, uri: &str, length: Option<u64>) {
        let begun = begun.clone();
        let body = Body::from_stream(futures_util::stream::unfold(true, move |first| {
            let begun = begun.clone();
            async move {
                if !first {
                    std::future::pending::<()>().await;
                }
                begun.fetch_add(1, Ordering::SeqCst);
                Some((Ok::<_, std::io::Error>(Bytes::from_static(b"a")), false))
            }
        }));
        let mut b = axum::http::Request::builder().method("POST").uri(uri).header(header::HOST, "192.168.1.5:8080").header(header::COOKIE, &self.ben);
        if let Some(n) = length {
            b = b.header(header::CONTENT_LENGTH, n);
        }
        let mut req = b.body(body).unwrap();
        req.extensions_mut().insert(axum::extract::ConnectInfo(std::net::SocketAddr::new(self.ip.parse().unwrap(), 50000)));
        let app = self.app.clone();
        all.spawn(async move { router(app).oneshot(req).await.unwrap().status().as_u16() });
    }

    /// The owner makes a document and saves it, small and with 5 MB.
    async fn owner_saves(&self, name: &str) {
        let made = self.ask("POST", &format!("/api/files?name={name}.docx"), &self.boss, vec![b'n'; 50 * 1024]).await;
        assert_eq!(made.status, 201, "{:?}", made.json);
        let at = format!("/api/files/{}", made.json["id"].as_str().unwrap());
        for size in [50 * 1024, 5 * MB as usize] {
            let saved = self.ask("PUT", &at, &self.boss, vec![b's'; size]).await;
            assert_eq!(saved.status, 200, "{size}: {:?}", saved.json);
        }
    }
}

fn start_url(name: &str, size: usize) -> String {
    format!("/api/files/uploads?folder=boss%2FUp&name={name}&size={size}&key={name}&tab=t&as_is=1")
}

fn piece_url(id: &str, offset: usize) -> String {
    format!("/api/files/uploads/{id}?offset={offset}&tab=t")
}

fn whole_url(name: &str) -> String {
    format!("/api/files?folder=boss%2FUp&name={name}&as_is=1")
}

/// What the server says beside the list of unfinished uploads.
async fn busy(t: &Team) -> Option<bool> {
    t.ask("GET", "/api/files/uploads?tab=t", &t.boss, vec![]).await.json["busy"].as_bool()
}

async fn until(begun: &AtomicUsize, n: usize) {
    let t0 = std::time::Instant::now();
    while begun.load(Ordering::SeqCst) < n {
        assert!(t0.elapsed() < STUCK, "only {} of {n} are being read", begun.load(Ordering::SeqCst));
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

// ---------------------------------------------------------------- places

#[tokio::test]
async fn slow_uploads_hold_up_no_save_and_only_so_many_are_read() {
    let t = Team::new().await;
    let (mut all, begun) = (JoinSet::new(), Arc::new(AtomicUsize::new(0)));
    for n in 0..10 {
        t.slow(&mut all, &begun, &whole_url(&format!("p{n}.bin")), Some(8 * MB));
    }
    until(&begun, 8).await;
    t.owner_saves("Doc").await;
    // A small upload (a photo's sidecar, a note) needs no place either.
    assert_eq!(t.ask("POST", &whole_url("small.txt"), &t.ben, b"small".to_vec()).await.status, 201);
    assert_eq!(begun.load(Ordering::SeqCst), 8, "64 MB of uploads at once, the others wait");
    // Those that went away leave their places.
    all.shutdown().await;
    assert_eq!(t.ask("POST", &whole_url("next.bin"), &t.ben, vec![1; 2 * MB as usize]).await.status, 201);
}

#[tokio::test]
async fn slow_big_saves_leave_room_for_another_save() {
    let t = Team::new().await;
    let (mut all, begun) = (JoinSet::new(), Arc::new(AtomicUsize::new(0)));
    for n in 0..3 {
        t.slow(&mut all, &begun, &format!("/api/files?name=Big{n}.docx"), Some(100 * MB));
    }
    until(&begun, 3).await;
    t.owner_saves("Doc").await;
    for n in 3..8 {
        t.slow(&mut all, &begun, &format!("/api/files?name=Big{n}.docx"), Some(100 * MB));
    }
    until(&begun, 6).await;
    // Small ones pass even then.
    for n in 0..3 {
        assert_eq!(t.ask("POST", &format!("/api/files?name=N{n}.docx"), &t.boss, b"note".to_vec()).await.status, 201);
    }
    assert_eq!(begun.load(Ordering::SeqCst), 6, "600 MB of saves at once, the others wait");
}

/// A script (or an old page) that sends a whole big file waits only for others like it.
#[tokio::test]
async fn a_very_big_upload_holds_up_no_page() {
    let t = Team::new().await;
    let (mut all, begun) = (JoinSet::new(), Arc::new(AtomicUsize::new(0)));
    t.slow(&mut all, &begun, &whole_url("a.mkv"), Some(200 * MB));
    t.slow(&mut all, &begun, &whole_url("b.mkv"), Some(100 * MB));
    t.slow(&mut all, &begun, &whole_url("c.mkv"), None);
    until(&begun, 1).await;
    for n in 0..3 {
        assert_eq!(t.ask("POST", &whole_url(&format!("p{n}.bin")), &t.ben, vec![1; 8 * MB as usize]).await.status, 201);
    }
    t.owner_saves("Doc").await;
    assert_eq!(begun.load(Ordering::SeqCst), 1, "one very big one at a time");
}

/// Every request the server is busy with takes one of its turns, waiting ones too: uploads never get
/// all of them.
#[tokio::test]
async fn one_upload_too_many_is_refused_at_once_and_a_save_is_not() {
    let t = Team::new().await;
    let (mut all, begun) = (JoinSet::new(), Arc::new(AtomicUsize::new(0)));
    for n in 0..64 {
        t.slow(&mut all, &begun, &whole_url(&format!("p{n}.txt")), Some(10));
    }
    until(&begun, 64).await;
    let more = t.ask("POST", &whole_url("more.txt"), &t.ben, b"more".to_vec()).await;
    assert_eq!(more.status, 503, "{:?}", more.json);
    t.owner_saves("Doc").await;
    // "New" is no upload, though it goes the same way inside the server.
    let new = t.ask("POST", "/api/new?kind=doc&name=Plan&token=s693new", &t.boss, vec![]).await;
    assert_eq!(new.status, 201, "{:?}", new.json);
    all.shutdown().await;
    assert_eq!(t.ask("POST", &whole_url("more.txt"), &t.ben, b"more".to_vec()).await.status, 201);
}

/// It is told to come again, before a proxy in front gives up on it, and leaves the line.
#[tokio::test]
async fn an_upload_waits_only_so_long_for_a_place() {
    let mut places = bodies::Places::default();
    assert!(places.patience < Duration::from_secs(60), "{:?}", places.patience);
    places.patience = Duration::from_millis(5);
    let mut held = Vec::new();
    for _ in 0..8 {
        held.push(places.take(true, Some(8 * MB)).await.unwrap());
    }
    // More of them than the line has room for.
    for n in 0..70 {
        let late = tokio::time::timeout(STUCK, places.take(true, Some(8 * MB))).await;
        assert!(late.unwrap_or_else(|_| panic!("{n} waits without end")).is_none());
    }
    held.pop();
    assert!(places.take(true, Some(8 * MB)).await.is_some(), "those that left are not in the line any more");
}

/// The page asks for the list after an upload that got no answer: with no place free, that says nothing
/// about the file.
#[tokio::test]
async fn the_list_of_unfinished_uploads_says_when_no_place_is_free() {
    let t = Team::new().await;
    let (mut all, begun) = (JoinSet::new(), Arc::new(AtomicUsize::new(0)));
    assert_eq!(busy(&t).await, Some(false));
    for n in 0..8 {
        t.slow(&mut all, &begun, &whole_url(&format!("p{n}.bin")), Some(8 * MB));
    }
    until(&begun, 8).await;
    assert_eq!(busy(&t).await, Some(true));
    all.shutdown().await;
    assert_eq!(busy(&t).await, Some(false));
}

/// A sender that lets a byte through now and then is never silent; it is ended all the same.
#[tokio::test]
async fn a_trickle_is_ended_and_a_slow_line_is_not() {
    let body = |part: &'static [u8], parts: usize| {
        Body::from_stream(futures_util::stream::unfold(parts, move |left| async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            (left > 0).then(|| (Ok::<_, std::io::Error>(Bytes::from_static(part)), left - 1))
        }))
    };
    let (headers, long, every) = (HeaderMap::new(), Duration::from_secs(600), Duration::from_millis(100));
    let paced = |part, parts| bodies::paced_by(body(part, parts), 10, every);
    let trickle = read_body_within(paced(b"a", 60), &headers, 1000, long, long).await;
    assert_eq!(trickle.map(|b| b.len()).map_err(|r| r.status().as_u16()), Err(408));
    let slow = read_body_within(paced(b"0123456789", 20), &headers, 1000, long, long).await;
    assert_eq!(slow.unwrap().len(), 200, "enough comes in: it goes on");
}

// ---------------------------------------------------------------- bytes before the lock

/// Changes one byte of the file: only if these very bytes become the file does it show there.
fn mark(at: &Path, offset: u64) {
    use std::os::unix::fs::FileExt as _;
    std::fs::File::options().write(true).open(at).unwrap().write_all_at(b"#", offset).unwrap();
}

/// Nobody holds the store lock for good (another test may hold this one lock for a moment).
fn the_lock_is_free() {
    let t0 = std::time::Instant::now();
    while store::LOCK.is_held() {
        assert!(t0.elapsed() < STUCK, "the bytes are written while the store lock is held");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[tokio::test]
async fn an_uploads_bytes_are_on_the_disk_before_the_store_lock() {
    let t = Team::new().await;
    let kept = Arc::new(Mutex::new(PathBuf::new()));
    let name = kept.clone();
    let ran = once_written(&t.up(), move |at| {
        the_lock_is_free();
        assert_eq!(std::fs::read(at).unwrap(), b"whole");
        mark(at, 0);
        *name.lock().unwrap() = at.to_path_buf();
    });
    let whole = t.ask("POST", &whole_url("whole.bin"), &t.ben, b"whole".to_vec()).await;
    assert_eq!((whole.status, whole.json["name"].as_str()), (201, Some("whole.bin")), "{:?}", whole.json);
    assert!(ran.load(Ordering::SeqCst));
    assert_eq!(std::fs::read(t.up().join("whole.bin")).unwrap(), b"#hole", "written once");

    let film = t.start("film.bin", 8).await;
    for (offset, bytes, there) in [(0, b"abcd", &b"abcd"[..]), (4, b"efgh", &b"#bcdefgh"[..])] {
        let ran = once_written(&t.up(), move |at| {
            the_lock_is_free();
            assert_eq!(std::fs::read(at).unwrap(), there);
            mark(at, offset as u64);
        });
        let g = t.ask("PUT", &piece_url(&film, offset), &t.ben, bytes.to_vec()).await;
        assert_eq!((g.status, g.json["offset"].as_u64()), (if offset == 0 { 200 } else { 201 }, Some(offset as u64 + 4)), "{:?}", g.json);
        assert!(ran.load(Ordering::SeqCst));
    }
    assert_eq!(std::fs::read(t.up().join("film.bin")).unwrap(), b"#bcd#fgh", "written once");
    assert_eq!(t.names(), (vec!["film.bin".into(), "whole.bin".into()], vec![]));

    // What a stopped server leaves of a whole file: in no list, and gone with the daily walk after a day.
    let left = kept.lock().unwrap().clone();
    std::fs::write(&left, b"half").unwrap();
    let list = t.ask("GET", "/api/files", &t.boss, vec![]).await;
    let list = String::from_utf8_lossy(&list.bytes).to_string();
    assert!(list.contains("whole.bin") && !list.contains(".tmp"), "{list}");
    assert_eq!(t.app.store.sweep_orphan_parts(), 0, "not while it may still be written");
    let old = std::time::SystemTime::now() - Duration::from_secs(2 * 24 * 3600);
    std::fs::File::options().write(true).open(&left).unwrap().set_modified(old).unwrap();
    assert_eq!(t.app.store.sweep_orphan_parts(), 1);
}

/// The owner takes the folder back while the bytes are being written.
#[tokio::test]
async fn access_taken_away_while_the_bytes_are_written_places_nothing() {
    let t = Arc::new(Team::new().await);
    let film = t.start("film.bin", 4).await;
    for (method, uri) in [("POST", whole_url("whole.bin")), ("PUT", piece_url(&film, 0))] {
        assert_eq!(t.share("edit").await.status, 200);
        let (t2, here) = (t.clone(), tokio::runtime::Handle::current());
        let ran = once_written(&t.up(), move |_| assert_eq!(here.block_on(t2.share("remove")).status, 200));
        let g = t.ask(method, &uri, &t.ben, b"four".to_vec()).await;
        assert!(ran.load(Ordering::SeqCst));
        assert!([403, 404].contains(&g.status), "{method}: {} {:?}", g.status, g.json);
        let (shown, hidden) = t.names();
        assert!(shown.is_empty(), "{method}: {shown:?}");
        assert_eq!(hidden.len(), 1, "only the unfinished upload's own part: {hidden:?}");
    }
}

#[tokio::test]
async fn a_folder_moved_while_the_bytes_are_written_gets_nothing() {
    let t = Team::new().await;
    let film = t.start("film.bin", 4).await;
    let (from, to) = (t.up(), t.app.store.full("boss/Moved"));
    for (method, uri) in [("POST", whole_url("whole.bin")), ("PUT", piece_url(&film, 0))] {
        assert_eq!(t.share("edit").await.status, 200);
        let (a, b) = (from.clone(), to.clone());
        let ran = once_written(&from, move |_| std::fs::rename(a, b).unwrap());
        let g = t.ask(method, &uri, &t.ben, b"four".to_vec()).await;
        assert!(ran.load(Ordering::SeqCst));
        assert!([403, 404].contains(&g.status), "{method}: {} {:?}", g.status, g.json);
        assert!(!from.exists(), "{method}: the old folder is not made again");
        std::fs::rename(&to, &from).unwrap();
        assert!(t.names().0.is_empty(), "{method}: {:?}", t.names());
    }
}

/// Phones ask for this: a photo that is there already is not saved twice. Only a file people can see
/// counts, never the bytes of an upload under way (this one's, or somebody else's of the same photo).
#[tokio::test]
async fn an_upload_under_way_is_never_the_copy_that_is_there_already() {
    let t = Team::new().await;
    let uri = format!("{}&skip_dup=1", whole_url("photo.jpg"));
    let other = t.up().join(format!(".{}.part.tmp", "a".repeat(32)));
    std::fs::write(&other, b"photo").unwrap();
    let g = t.ask("POST", &uri, &t.ben, b"photo".to_vec()).await;
    assert_eq!((g.status, g.json["name"].as_str()), (201, Some("photo.jpg")), "{:?}", g.json);
    assert_eq!(std::fs::read(t.up().join("photo.jpg")).unwrap(), b"photo");
    // The same photo again: said to be there, under the name people see, and nothing is left behind.
    let again = t.ask("POST", &uri, &t.ben, b"photo".to_vec()).await;
    assert_eq!(
        (again.status, again.json["duplicate"].as_bool(), again.json["name"].as_str()),
        (200, Some(true), Some("photo.jpg")),
        "{:?}",
        again.json
    );
    assert_eq!(again.json["existing"], g.json["id"], "{:?}", again.json);
    assert_eq!(t.names(), (vec!["photo.jpg".to_string()], vec![other.file_name().unwrap().to_string_lossy().to_string()]));
}

/// The file with the bytes is not the one that was written, or not whole: written again under the lock.
#[tokio::test]
async fn bytes_that_are_not_the_ones_written_are_written_again() {
    let t = Team::new().await;
    let another = |at: &Path| {
        std::fs::remove_file(at).unwrap();
        std::fs::write(at, b"FOUR").unwrap();
    };
    let shorter = |at: &Path| std::fs::File::options().write(true).open(at).unwrap().set_len(2).unwrap();
    for (n, change) in [another as fn(&Path), shorter].into_iter().enumerate() {
        let film = t.start(&format!("film{n}.bin"), 4).await;
        for (method, uri, name) in [("POST", whole_url(&format!("whole{n}.bin")), "whole"), ("PUT", piece_url(&film, 0), "film")] {
            let ran = once_written(&t.up(), change);
            let g = t.ask(method, &uri, &t.ben, b"four".to_vec()).await;
            assert!(ran.load(Ordering::SeqCst));
            assert_eq!(g.status, 201, "{name}{n}: {:?}", g.json);
            assert_eq!(std::fs::read(t.up().join(format!("{name}{n}.bin"))).unwrap(), b"four", "{name}{n}");
        }
    }
    assert!(t.names().1.is_empty(), "{:?}", t.names());
}

/// "Start again" of the same file cuts its part back to the bytes counted: never while a piece is
/// being written into it.
#[tokio::test]
async fn a_start_of_the_same_upload_waits_for_the_piece_being_written() {
    let t = Arc::new(Team::new().await);
    let film = t.start("film.bin", 8).await;
    let (tell, told) = tokio::sync::oneshot::channel();
    let (t2, here) = (t.clone(), tokio::runtime::Handle::current());
    let ran = once_written(&t.up(), move |at| {
        let again = here.spawn(async move { t2.ask("POST", &start_url("film.bin", 8), &t2.ben, vec![]).await });
        std::thread::sleep(Duration::from_millis(300));
        assert!(!again.is_finished(), "it did not wait");
        assert_eq!(std::fs::read(at).unwrap(), b"abcd");
        let _ = tell.send(again);
    });
    let g = t.ask("PUT", &piece_url(&film, 0), &t.ben, b"abcd".to_vec()).await;
    assert!(ran.load(Ordering::SeqCst));
    assert_eq!((g.status, g.json["offset"].as_u64()), (200, Some(4)), "{:?}", g.json);
    let again = told.await.unwrap().await.unwrap();
    assert_eq!((again.status, again.json["offset"].as_u64()), (200, Some(4)), "{:?}", again.json);
}
