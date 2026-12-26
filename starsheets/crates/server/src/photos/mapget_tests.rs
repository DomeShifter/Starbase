//! Card 45: larger maps come and go. A small release server of our own answers here, as well or as
//! badly as a test wants; nothing reaches the internet.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::{FileExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::http::{Got, ask, get, send};
use super::maproute_tests::{ALL, layer, listed, map, set_maps, small};
use super::tmp;
use crate::photos::mapfile::{Known, MapFile};
use crate::photos::mapget::{Maps, SPARE, Ways, id};
use crate::photos::maproute::Map;
use crate::{Shared, auth, store::Store};

const PART: u64 = 512;

fn plain(base: String) -> Ways {
    Ways {
        base,
        agent: ureq::Agent::new_with_config(ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).build()),
        pause: Duration::from_millis(1),
        free: |_| None,
        write: |f, b, at| f.write_all_at(b, at),
    }
}
/// For tests that download nothing: an address where nobody answers.
pub(super) fn nowhere() -> Ways {
    plain("http://127.0.0.1:9".into())
}

/// What the release server does with a request.
#[derive(Clone)]
enum Act {
    Good,
    /// The whole file from its start, as from a server that knows no ranges.
    Whole,
    /// The right bytes under another range.
    OtherRange,
    Damaged,
    /// Half of what it promised.
    Cut,
    Status(u16),
    /// Half, then the rest once the gate opens.
    Wait(Arc<AtomicBool>),
}

struct Release {
    base: String,
    /// (file, first byte) of every request.
    asked: Arc<Mutex<Vec<(String, u64)>>>,
    /// What to do from now on, given how often this place was asked for already and the place.
    act: Arc<Acts>,
}

impl Release {
    fn new(files: &[(&Known, &[u8])]) -> Release {
        let files: HashMap<String, Vec<u8>> = files.iter().map(|(k, b)| (format!("/{}/{}", k.release, k.file), b.to_vec())).collect();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let asked: Arc<Mutex<Vec<(String, u64)>>> = Arc::default();
        let act: Arc<Acts> = Arc::new(Mutex::new(Box::new(|_, _| Act::Good)));
        let (a, c) = (asked.clone(), act.clone());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(s) = s else { return };
                let (files, a, c) = (files.clone(), a.clone(), c.clone());
                std::thread::spawn(move || answer(s, &files, &a, &c));
            }
        });
        Release { base, asked, act }
    }
    fn acts(&self, f: impl Fn(usize, u64) -> Act + Send + 'static) {
        *self.act.lock().unwrap() = Box::new(f);
    }
    fn places(&self) -> Vec<u64> {
        self.asked.lock().unwrap().iter().map(|a| a.1).collect()
    }
}

type Acts = Mutex<Box<dyn Fn(usize, u64) -> Act + Send>>;
fn answer(mut s: std::net::TcpStream, files: &HashMap<String, Vec<u8>>, asked: &Mutex<Vec<(String, u64)>>, act: &Acts) {
    let mut lines = BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok);
    let Some(first) = lines.next() else { return };
    let path = first.split(' ').nth(1).unwrap().to_string();
    let range = lines.take_while(|l| !l.is_empty()).filter_map(|l| l.to_lowercase().strip_prefix("range: bytes=").map(str::to_string)).last();
    let (from, to) = range.as_deref().and_then(|r| r.split_once('-')).map(|(a, b)| (a.parse::<u64>().unwrap(), b.parse::<u64>().unwrap())).unwrap();
    let before = {
        let mut a = asked.lock().unwrap();
        a.push((path.clone(), from));
        a.iter().filter(|x| **x == (path.clone(), from)).count() - 1
    };
    let act = act.lock().unwrap()(before, from);
    let Some(file) = files.get(&path) else {
        let _ = write!(s, "HTTP/1.1 404 No\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        return;
    };
    let mut b = file[from as usize..=to as usize].to_vec();
    let mut head = format!("HTTP/1.1 206 Part\r\ncontent-range: bytes {from}-{to}/{}\r\n", file.len());
    match &act {
        Act::Whole => (head, b) = ("HTTP/1.1 200 OK\r\n".into(), file.clone()),
        Act::OtherRange => head = format!("HTTP/1.1 206 Part\r\ncontent-range: bytes 0-{}/{}\r\n", to - from, file.len()),
        Act::Damaged => b[0] ^= 1,
        Act::Status(c) => (head, b) = (format!("HTTP/1.1 {c} No\r\n"), vec![]),
        _ => {}
    }
    let _ = write!(s, "{head}content-length: {}\r\nconnection: close\r\n\r\n", b.len());
    let half = b.len() / 2;
    let _ = s.write_all(&b[..half]);
    match act {
        Act::Cut => return,
        Act::Wait(gate) => {
            for _ in 0..3000 {
                if gate.load(SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        _ => {}
    }
    let _ = s.write_all(&b[half..]);
}

/// A real map of this level, some thousand bytes long; `salt` makes another version of it.
fn made(level: u8, salt: u32) -> Vec<u8> {
    let mut x = 12345 + salt;
    let names: Vec<String> = (0..500)
        .map(|_| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            format!("Town {x:x}")
        })
        .collect();
    let about: Vec<Vec<(&str, &str)>> = names.iter().map(|n| vec![("kind", "locality"), ("name", n.as_str())]).collect();
    let at: &[&[[i64; 2]]] = &[&[[100, 200]]];
    let features: Vec<_> = about.iter().map(|a| (1, &a[..], at)).collect();
    let land = layer("earth", 4096, &[(3, &[("kind", "earth")], &[ALL])]);
    map(level, &[(0, 0, 0, land.clone()), (level, 0, 0, [land, layer("places", 4096, &features)].concat())])
}

fn known(b: &[u8], level: u8, name: &str, version: &str, current: bool) -> Known {
    use sha2::Digest;
    let k = listed(b, level);
    let file = format!("world-{level}-{version}-{}.pmtiles", &k.sha256[..8]);
    let parts = b.chunks(PART as usize).map(|c| crate::photos::mapfile::hex(&sha2::Sha256::digest(c))).collect();
    Known { file, name: name.into(), current, release: format!("map-{version}"), part_bytes: PART, parts, ..k }
}

/// Cities (level 1) came with Starbase; Towns is level 2, Villages level 3.
struct Set {
    towns: (Known, Vec<u8>),
    villages: (Known, Vec<u8>),
    cache: PathBuf,
    release: Release,
}

impl Set {
    fn new(what: &str) -> Set {
        let (t, v) = (made(2, 0), made(3, 0));
        let towns = (known(&t, 2, "Towns", "2026-12", true), t);
        let villages = (known(&v, 3, "Villages", "2026-12", true), v);
        let release = Release::new(&[(&towns.0, &towns.1), (&villages.0, &villages.1)]);
        assert!(towns.0.parts.len() > 6, "{} parts", towns.0.parts.len());
        Set { towns, villages, cache: tmp(&format!("{what}-cache")), release }
    }
    fn ways(&self) -> Ways {
        plain(self.release.base.clone())
    }
    fn list(&self) -> Vec<Known> {
        vec![self.towns.0.clone(), self.villages.0.clone()]
    }
    /// The server's maps as after a start.
    fn maps(&self) -> Arc<Maps> {
        self.maps_with(self.list(), self.ways())
    }
    fn maps_with(&self, list: Vec<Known>, ways: Ways) -> Arc<Maps> {
        let dir = tmp("mapget-base");
        let b = small();
        std::fs::write(dir.join("m.pmtiles"), &b).unwrap();
        let k = listed(&b, 1);
        let m = Arc::new(Map::new(MapFile::open(&dir.join("m.pmtiles"), &k).unwrap()));
        Maps::with(&self.cache, list, Some((k, m)), ways)
    }
    fn dir(&self) -> PathBuf {
        self.cache.join("maps")
    }
    /// What lies in the maps folder.
    fn files(&self) -> Vec<String> {
        let mut f: Vec<String> =
            std::fs::read_dir(self.dir()).map(|r| r.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()).unwrap_or_default();
        f.sort();
        f
    }
    fn part_of(&self, k: &Known) -> PathBuf {
        self.dir().join(format!("{}.part", k.file))
    }
}

fn using(m: &Maps) -> String {
    let s = m.state(false);
    let on: Vec<&str> = s["rows"].as_array().unwrap().iter().filter(|r| r["in_use"] == true).map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(on.len(), 1, "exactly one is in use: {s}");
    on[0].to_string()
}
fn row(s: &Value, name: &str) -> Value {
    s["rows"].as_array().unwrap().iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("no {name}: {s}")).clone()
}
fn why(m: &Maps) -> String {
    m.state(false)["job"]["why"].as_str().unwrap_or("").to_string()
}

/// ann owns the server, bob only uses it.
fn server(what: &str, set: &Set, ways: Ways) -> (Shared, Arc<Maps>) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    auth::add(&s, "bob", "Bob", "bobpassword").unwrap();
    let m = set.maps_with(set.list(), ways);
    set_maps(&root, m.clone());
    (Arc::new(crate::App::for_test(s).build()), m)
}
async fn post(app: &Shared, who: Option<&str>, what: &str, id: &str) -> Got {
    send(app, "POST", &format!("/api/photos/map/{what}"), who, &[], &json!({"id": id}).to_string()).await
}

#[tokio::test]
async fn only_the_owner_changes_the_map_and_sees_sizes() {
    let set = Set::new("mapget-who");
    let (app, m) = server("mapget-who", &set, Ways { free: |_| Some(77_000_000_000), ..set.ways() });
    let t = id(&set.towns.0).to_string();
    for what in ["download", "stop", "discard", "remove"] {
        assert_eq!(post(&app, Some("bob"), what, &t).await.status, 403, "{what}");
        assert_eq!(post(&app, None, what, &t).await.status, 401, "{what}");
        assert_eq!(get(&app, &format!("/api/photos/map/{what}"), Some("ann"), &[]).await.status, 404, "{what} needs a POST");
        assert_eq!(send(&app, "POST", &format!("/api/photos/map/{what}"), Some("ann"), &[], "{}").await.status, 400, "{what}: which map?");
    }
    assert_eq!(ask(&app, "POST", "/api/photos/map", Some("ann"), &[]).await.status, 405);
    assert!(set.release.places().is_empty() && set.files().is_empty(), "nothing happened");
    let g = post(&app, Some("ann"), "download", &t).await;
    assert_eq!(g.status, 200, "{}", g.json);
    m.settle();
    // The same map for both; the sizes, the room and the download for the owner alone.
    let (ann, bob) = (get(&app, "/api/photos/map", Some("ann"), &[]).await.json, get(&app, "/api/photos/map", Some("bob"), &[]).await.json);
    assert_eq!((&ann["map"], bob["map"]["name"].as_str()), (&bob["map"], Some("Towns")), "{bob}");
    assert_eq!(bob["detail"], json!({"owner": false, "outside": false}));
    assert_eq!((ann["detail"]["owner"].as_bool(), ann["detail"]["free"].as_u64()), (Some(true), Some(77_000_000_000)), "{ann}");
    assert_eq!(row(&ann["detail"], "Towns")["bytes"], set.towns.1.len());
    assert_eq!(post(&app, Some("bob"), "remove", &t).await.status, 403);
    assert_eq!(using(&m), "Towns");
}

/// Cities, Towns, Villages, and back: one larger map is kept, pages with the old one are told.
#[tokio::test]
async fn a_larger_map_is_used_as_soon_as_it_is_whole() {
    let set = Set::new("mapget-flow");
    let (app, m) = server("mapget-flow", &set, set.ways());
    let version = async |app: &Shared| get(app, "/api/photos/map", Some("bob"), &[]).await.json["map"]["version"].as_str().unwrap().to_string();
    let picture = async |app: &Shared, v: &str| get(app, &format!("/api/photos/map/{v}/0/0/0.png"), Some("bob"), &[]).await.status;
    let v0 = version(&app).await;
    assert_eq!(picture(&app, &v0).await, 200);
    assert_eq!(post(&app, Some("ann"), "download", id(&set.towns.0)).await.status, 200);
    m.settle();
    assert_eq!((using(&m), set.files()), ("Towns".into(), vec![set.towns.0.file.clone()]));
    assert_eq!(std::fs::read(set.dir().join(&set.towns.0.file)).unwrap(), set.towns.1);
    let v1 = version(&app).await;
    assert_eq!((picture(&app, &v0).await, picture(&app, &v1).await), (409, 200));
    let names = get(&app, &format!("/api/photos/map/{v1}/2/0/0.names"), Some("bob"), &[]).await;
    assert_eq!(names.json["names"].as_array().map(Vec::len), Some(500), "drawn from the new file");
    // A second click on what is here: nothing is fetched again.
    let asked = set.release.places().len();
    assert_eq!(post(&app, Some("ann"), "download", id(&set.towns.0)).await.status, 200);
    m.settle();
    assert_eq!(set.release.places().len(), asked);
    // Villages takes the place of Towns.
    assert_eq!(post(&app, Some("ann"), "download", id(&set.villages.0)).await.status, 200);
    m.settle();
    assert_eq!((using(&m), set.files()), ("Villages".into(), vec![set.villages.0.file.clone()]));
    let s = m.state(false);
    assert_eq!((&row(&s, "Towns")["included_in"], &row(&s, "Towns")["here"]), (&json!("Villages"), &json!(false)));
    assert_eq!(post(&app, Some("ann"), "download", id(&set.towns.0)).await.status, 409, "Villages holds it all");
    // The page still showed Towns when somebody pressed Remove: Villages stays.
    assert_eq!(post(&app, Some("ann"), "remove", id(&set.towns.0)).await.status, 409);
    // Cities is never removed.
    let cities = row(&s, "Cities")["id"].as_str().unwrap().to_string();
    assert_eq!(post(&app, Some("ann"), "remove", &cities).await.status, 409);
    assert_eq!(set.files(), std::slice::from_ref(&set.villages.0.file));
    assert_eq!(post(&app, Some("ann"), "remove", id(&set.villages.0)).await.status, 200);
    assert_eq!((using(&m), set.files()), ("Cities".into(), vec![]));
    assert_eq!(version(&app).await, v0);
}

/// Only a listed, current file can be asked for; nothing in the request is an address or a path.
#[tokio::test]
async fn nothing_else_can_be_fetched_or_deleted() {
    let set = Set::new("mapget-odd");
    let (app, _m) = server("mapget-odd", &set, set.ways());
    std::fs::create_dir_all(set.dir()).unwrap();
    std::fs::write(set.dir().join("mine.txt"), "mine").unwrap();
    for odd in ["", "../mine.txt", "mine.txt", "http://127.0.0.1/x", &set.towns.0.file, &set.towns.0.sha256[..7], "00000000"] {
        for what in ["download", "remove"] {
            assert_eq!(post(&app, Some("ann"), what, odd).await.status, 409, "{what} {odd}");
        }
        assert_eq!(post(&app, Some("ann"), "discard", odd).await.status, 200, "there is nothing to discard");
    }
    assert_eq!((set.files(), set.release.places().len()), (vec!["mine.txt".to_string()], 0));
}

#[test]
fn a_broken_connection_goes_on_where_it_stopped() {
    let set = Set::new("mapget-net");
    let m = set.maps();
    // Every part breaks off once; the third never arrives.
    set.release.acts(|n, at| if n == 0 || at == 2 * PART { if n % 2 == 0 { Act::Cut } else { Act::Status(503) } } else { Act::Good });
    m.start(id(&set.towns.0)).unwrap();
    m.settle();
    let s = m.state(false);
    assert_eq!(
        (s["job"]["running"].as_bool(), s["job"]["kept"].as_u64(), s["job"]["got"].as_u64()),
        (Some(false), Some(2 * PART), Some(2 * PART)),
        "{s}"
    );
    assert!(why(&m).contains("can't be reached"), "{s}");
    assert_eq!(set.release.places(), [0, 0, 512, 512, 1024, 1024, 1024, 1024, 1024], "five tries, then it stops");
    assert_eq!(using(&m), "Cities");
    set.release.asked.lock().unwrap().clear();
    set.release.acts(|_, _| Act::Good);
    m.start(id(&set.towns.0)).unwrap();
    m.settle();
    assert_eq!(set.release.places()[0], 2 * PART, "what is here isn't fetched again");
    assert_eq!(set.release.places().len(), set.towns.0.parts.len() - 2);
    assert_eq!(using(&m), "Towns");
}

#[test]
fn a_damaged_or_wrong_answer_never_reaches_the_disk() {
    for (what, act, tries, says) in [
        ("damaged", Act::Damaged, 3, "damaged"),
        ("whole", Act::Whole, 3, "something else"),
        ("range", Act::OtherRange, 3, "something else"),
        ("gone", Act::Status(404), 1, "doesn't have"),
    ] {
        let set = Set::new(&format!("mapget-bad-{what}"));
        let m = set.maps();
        let bad = act.clone();
        set.release.acts(move |_, at| if at == PART { bad.clone() } else { Act::Good });
        m.start(id(&set.towns.0)).unwrap();
        m.settle();
        assert!(why(&m).contains(says), "{what}: {}", why(&m));
        assert_eq!(set.release.places().iter().filter(|p| **p == PART).count(), tries, "{what}");
        assert_eq!(std::fs::read(set.part_of(&set.towns.0)).unwrap(), set.towns.1[..PART as usize], "{what}: only the good part is kept");
        // Once is no reason to stop.
        set.release.asked.lock().unwrap().clear();
        if tries > 1 {
            let once = act.clone();
            set.release.acts(move |n, _| if n == 0 { once.clone() } else { Act::Good });
        } else {
            set.release.acts(|_, _| Act::Good);
        }
        m.start(id(&set.towns.0)).unwrap();
        m.settle();
        assert_eq!(using(&m), "Towns", "{what}");
    }
}

/// After a restart nothing is fetched without a click, and what is on the disk is read again.
#[test]
fn a_restart_stands_still_until_continue() {
    let set = Set::new("mapget-restart");
    std::fs::create_dir_all(set.dir()).unwrap();
    // Three parts and a bit; the second went bad on the disk.
    let mut b = set.towns.1[..3 * PART as usize + 100].to_vec();
    b[PART as usize + 5] ^= 1;
    std::fs::write(set.part_of(&set.towns.0), &b).unwrap();
    let m = set.maps();
    let j = m.state(false)["job"].clone();
    assert_eq!(
        (j["name"].as_str(), j["running"].as_bool(), j["kept"].as_u64(), j["old"].as_bool()),
        (Some("Towns"), Some(false), Some(3 * PART), Some(false)),
        "{j}"
    );
    std::thread::sleep(Duration::from_millis(100));
    assert!(set.release.places().is_empty(), "no connection without a click");
    assert_eq!(m.start(id(&set.villages.0)).unwrap_err().0, 409, "one unfinished download at a time");
    m.start(id(&set.towns.0)).unwrap();
    m.settle();
    assert_eq!(set.release.places()[0], PART, "it goes on after the last good part");
    assert_eq!(using(&m), "Towns");
    assert_eq!(std::fs::read(set.dir().join(&set.towns.0.file)).unwrap(), set.towns.1);
}

/// A stopped download can't write, bring its file back or finish, even when its answer comes later.
#[test]
fn a_stopped_download_touches_nothing_any_more() {
    let set = Set::new("mapget-stop");
    let m = set.maps();
    let gate = Arc::new(AtomicBool::new(false));
    let g = gate.clone();
    set.release.acts(move |n, at| if at == PART && n == 0 { Act::Wait(g.clone()) } else { Act::Good });
    let t = id(&set.towns.0);
    m.start(t).unwrap();
    let waits = || m.state(false)["job"]["got"].as_u64().unwrap() > PART;
    assert!(
        (0..1000).any(|_| waits() || {
            std::thread::sleep(Duration::from_millis(5));
            false
        }),
        "half of the second part is here"
    );
    assert_eq!(m.discard(t).unwrap_err().0, 409, "not while it runs");
    assert_eq!(m.stop(id(&set.villages.0)).unwrap_err().0, 409, "another one");
    m.stop(t).unwrap();
    let j = m.state(false)["job"].clone();
    assert_eq!((j["running"].as_bool(), j["got"].as_u64(), j["why"].is_null()), (Some(false), Some(PART), true), "{j}");
    m.discard(t).unwrap();
    gate.store(true, SeqCst);
    m.settle();
    assert_eq!((set.files(), m.state(false)["job"].is_null(), using(&m)), (vec![], true, "Cities".into()));
    // Stop, then Continue at once, while the first thread still waits for its answer.
    let gate2 = Arc::new(AtomicBool::new(false));
    let g = gate2.clone();
    set.release.asked.lock().unwrap().clear();
    set.release.acts(move |n, at| if at == PART && n == 0 { Act::Wait(g.clone()) } else { Act::Good });
    m.start(t).unwrap();
    assert!((0..1000).any(|_| waits() || {
        std::thread::sleep(Duration::from_millis(5));
        false
    }));
    let first = m.number();
    assert!(m.may_write(first), "the one that runs may");
    m.stop(t).unwrap();
    assert!(!m.may_write(first), "stopped: also when its part had just arrived whole");
    m.start(t).unwrap();
    m.start(t).unwrap();
    assert!(!m.may_write(first), "and not when another one runs");
    assert!((0..1000).any(|_| using(&m) == "Towns" || {
        std::thread::sleep(Duration::from_millis(5));
        false
    }));
    gate2.store(true, SeqCst);
    m.settle();
    assert_eq!((set.files(), std::fs::read(set.dir().join(&set.towns.0.file)).unwrap() == set.towns.1), (vec![set.towns.0.file.clone()], true));
}

/// Stop at the very end: either the map is there, or a stopped download that can go on.
#[test]
fn stop_and_finish_at_the_same_moment() {
    let set = Set::new("mapget-race");
    let t = id(&set.towns.0);
    let (mut finished, mut stopped) = (0, 0);
    for i in 0..60u64 {
        let m = set.maps();
        m.start(t).unwrap();
        while m.state(false)["job"]["kept"].as_u64().is_some_and(|k| k + 2 * PART < set.towns.0.bytes) {
            std::hint::spin_loop();
        }
        std::thread::sleep(Duration::from_micros(i * 40));
        m.stop(t).unwrap();
        m.settle();
        if using(&m) == "Towns" {
            finished += 1;
            assert_eq!((set.files(), m.state(false)["job"].is_null()), (vec![set.towns.0.file.clone()], true));
            m.remove(t).unwrap();
        } else {
            stopped += 1;
            assert_eq!((set.files(), &m.state(false)["job"]["running"]), (vec![format!("{}.part", set.towns.0.file)], &json!(false)));
            m.discard(t).unwrap();
        }
        assert!(set.files().is_empty());
    }
    assert_eq!(finished + stopped, 60);
}

#[test]
fn a_full_disk_gives_the_room_back_and_says_so() {
    let set = Set::new("mapget-full");
    let full =
        |f: &File, b: &[u8], at: u64| if at >= 3 * PART { Err(std::io::Error::from_raw_os_error(libc::ENOSPC)) } else { f.write_all_at(b, at) };
    let m = set.maps_with(set.list(), Ways { write: full, ..set.ways() });
    m.start(id(&set.towns.0)).unwrap();
    m.settle();
    let s = m.state(false);
    assert_eq!((set.files(), s["job"].is_null()), (vec![], true), "{s}");
    assert!(row(&s, "Towns")["said"].as_str().unwrap().contains("disk is full"), "{s}");
    // Another fault keeps what is here.
    let sick = |f: &File, b: &[u8], at: u64| if at >= 3 * PART { Err(std::io::Error::from_raw_os_error(libc::EIO)) } else { f.write_all_at(b, at) };
    let m = set.maps_with(set.list(), Ways { write: sick, ..set.ways() });
    m.start(id(&set.towns.0)).unwrap();
    m.settle();
    assert_eq!(m.state(false)["job"]["kept"], 3 * PART);
    assert_eq!(set.files().len(), 1);
}

#[test]
fn room_for_the_rest_and_one_gigabyte() {
    static FREE: AtomicU64 = AtomicU64::new(0);
    let set = Set::new("mapget-room");
    let m = set.maps_with(set.list(), Ways { free: |_| Some(FREE.load(SeqCst)), ..set.ways() });
    let t = id(&set.towns.0);
    let all = set.towns.0.bytes;
    FREE.store(all + SPARE - 1, SeqCst);
    let no = m.start(t).unwrap_err();
    assert!(no.0 == 409 && no.1.contains("free space"), "{no:?}");
    assert!(set.release.places().is_empty() && m.state(false)["job"].is_null());
    // Enough at first, then somebody else fills the disk.
    set.release.acts(|_, at| {
        if at == PART {
            FREE.store(SPARE, SeqCst);
        }
        Act::Good
    });
    FREE.store(all + SPARE, SeqCst);
    m.start(t).unwrap();
    m.settle();
    assert!(why(&m).contains("free space"), "{}", why(&m));
    assert_eq!(m.state(false)["job"]["kept"], 2 * PART);
    // Only the rest has to fit now.
    set.release.acts(|_, _| Act::Good);
    FREE.store(all - 2 * PART + SPARE, SeqCst);
    m.start(t).unwrap();
    m.settle();
    assert_eq!(using(&m), "Towns");
}

/// A link in place of the folder, the unfinished file or the map leads nowhere, and nothing behind
/// it is written, opened or deleted.
#[test]
fn a_link_is_never_followed() {
    let set = Set::new("mapget-link");
    let t = &set.towns.0;
    let out = tmp("mapget-link-out");
    let precious = out.join("precious");
    // Not the map: a download that went through the link would cut it off and write over it.
    std::fs::write(&precious, "somebody's own file").unwrap();
    // The folder.
    std::fs::write(out.join(&t.file), &set.towns.1).unwrap();
    symlink(&out, set.dir()).unwrap();
    let m = set.maps();
    assert_eq!(using(&m), "Cities");
    assert_eq!(m.start(id(t)).unwrap_err().0, 500);
    assert_eq!(m.remove(id(t)).unwrap_err().0, 409);
    assert!(out.join(&t.file).exists() && std::fs::read_dir(&out).unwrap().count() == 2);
    std::fs::remove_file(set.dir()).unwrap();
    std::fs::create_dir_all(set.dir()).unwrap();
    // The map and the unfinished file.
    symlink(out.join(&t.file), set.dir().join(&t.file)).unwrap();
    symlink(&precious, set.part_of(t)).unwrap();
    let m = set.maps();
    assert_eq!((using(&m), m.state(false)["job"].is_null()), ("Cities".into(), true));
    m.start(id(t)).unwrap();
    m.settle();
    assert_eq!(using(&m), "Cities");
    m.discard(id(t)).unwrap();
    assert_eq!(std::fs::read(&precious).unwrap(), b"somebody's own file");
    assert_eq!(std::fs::read(out.join(&t.file)).unwrap(), set.towns.1);
    assert_eq!(set.files().len(), 2, "the links are somebody's: they stay");
}

/// A link that stands under the finished map's own name isn't ours: the download ends beside it.
#[test]
fn a_link_under_the_finished_name_stays() {
    let set = Set::new("mapget-link-name");
    let t = &set.towns.0;
    let theirs = tmp("mapget-link-name-out").join("theirs");
    std::fs::write(&theirs, "somebody's own file").unwrap();
    std::fs::create_dir_all(set.dir()).unwrap();
    let name = set.dir().join(&t.file);
    symlink(&theirs, &name).unwrap();
    let m = set.maps();
    m.start(id(t)).unwrap();
    m.settle();
    assert_eq!(std::fs::read_link(&name).ok(), Some(theirs.clone()), "the link stays");
    assert_eq!(std::fs::read(&theirs).unwrap(), b"somebody's own file");
    assert_eq!(using(&m), "Cities");
    assert!(why(&m).contains("something else"), "{}", why(&m));
    assert!(set.part_of(t).is_file(), "what was fetched is kept");
    // Once it is out of the way, Continue finishes without fetching anything again.
    std::fs::remove_file(&name).unwrap();
    let asked = set.release.places().len();
    m.start(id(t)).unwrap();
    m.settle();
    assert_eq!((using(&m), set.release.places().len()), ("Towns".into(), asked));
}

/// A newer version of the map in use: the old one is used until the new one is whole.
#[test]
fn an_update_keeps_the_old_map_until_the_new_one_is_whole() {
    let set = Set::new("mapget-update");
    let old_bytes = made(2, 7);
    let old = known(&old_bytes, 2, "Towns", "2026-06", false);
    std::fs::create_dir_all(set.dir()).unwrap();
    std::fs::write(set.dir().join(&old.file), &old_bytes).unwrap();
    let list = vec![old.clone(), set.towns.0.clone(), set.villages.0.clone()];
    let m = set.maps_with(list.clone(), set.ways());
    let r = row(&m.state(false), "Towns");
    assert_eq!((r["id"].as_str(), r["in_use"].as_bool()), (Some(id(&old)), Some(true)), "{r}");
    assert_eq!(r["offer"], json!({"id": id(&set.towns.0), "bytes": set.towns.0.bytes}));
    assert_eq!(m.start(id(&old)).unwrap_err().0, 409, "the old version isn't offered");
    set.release.acts(|_, at| if at == PART { Act::Status(404) } else { Act::Good });
    m.start(id(&set.towns.0)).unwrap();
    m.settle();
    assert_eq!(row(&m.state(false), "Towns")["id"], id(&old), "a failed update changes nothing");
    assert!(set.files().contains(&old.file));
    set.release.acts(|_, _| Act::Good);
    m.start(id(&set.towns.0)).unwrap();
    m.settle();
    let r = row(&m.state(false), "Towns");
    assert_eq!((r["id"].as_str(), r["offer"].is_null(), set.files()), (Some(id(&set.towns.0)), true, vec![set.towns.0.file.clone()]), "{r}");
    m.remove(id(&old)).unwrap_err();
    assert_eq!(using(&m), "Towns");
    // Starbase was updated half way through a download: the old rest can only be discarded.
    m.remove(id(&set.towns.0)).unwrap();
    std::fs::write(set.part_of(&old), &old_bytes[..PART as usize]).unwrap();
    let m = set.maps_with(list, set.ways());
    assert_eq!(m.state(false)["job"]["old"], true);
    assert_eq!(m.start(id(&set.towns.0)).unwrap_err().0, 409);
    m.discard(id(&old)).unwrap();
    m.start(id(&set.towns.0)).unwrap();
    m.settle();
    assert_eq!(using(&m), "Towns");
}

/// The server went away between two steps, or a file went bad: the best whole map is used, and only
/// what a better one replaces is deleted.
#[test]
fn a_start_uses_the_best_map_and_clears_up_after_it() {
    let set = Set::new("mapget-start");
    let (t, v) = (&set.towns, &set.villages);
    let put = |k: &Known, b: &[u8]| std::fs::write(set.dir().join(&k.file), b).unwrap();
    std::fs::create_dir_all(set.dir()).unwrap();
    put(&t.0, &t.1);
    put(&v.0, &v.1);
    assert_eq!((using(&set.maps()), set.files()), ("Villages".into(), vec![v.0.file.clone()]));
    // Villages is cut off: Towns is used and both stay, until somebody removes the bad one.
    put(&t.0, &t.1);
    put(&v.0, &v.1[..v.1.len() - 1]);
    let m = set.maps();
    assert_eq!((using(&m), set.files().len()), ("Towns".into(), 2));
    assert!(row(&m.state(false), "Villages")["fault"].as_str().unwrap().contains("size"));
    m.remove(id(&v.0)).unwrap();
    assert_eq!((using(&m), set.files()), ("Towns".into(), vec![t.0.file.clone()]));
    // A map of a later kind isn't opened.
    let later = Known { format: 99, ..t.0.clone() };
    let m = set.maps_with(vec![later], set.ways());
    assert_eq!(using(&m), "Cities");
    assert!(row(&m.state(false), "Towns")["fault"].as_str().unwrap().contains("another version of Starbase"));
}

/// With a map from another place (STARBASE_MAP_TILES) nothing is offered, and Remove stays.
#[test]
fn an_outside_map_leaves_only_remove() {
    let set = Set::new("mapget-outside");
    std::fs::create_dir_all(set.dir()).unwrap();
    std::fs::write(set.dir().join(&set.towns.0.file), &set.towns.1).unwrap();
    let m = set.maps();
    let s = m.state(true);
    assert!(s["rows"].as_array().unwrap().iter().all(|r| r["offer"].is_null() && r["in_use"] == false), "{s}");
    assert_eq!(row(&s, "Towns")["here"], true);
    m.remove(id(&set.towns.0)).unwrap();
    assert!(set.files().is_empty());
}

/// What maps.json lists can be fetched in parts, within what GitHub and our memory take.
#[test]
fn the_larger_maps_listed_can_be_fetched() {
    let k = crate::photos::mapfile::known();
    let dir: &Path = &tmp("mapget-list");
    let m = Maps::with(dir, k.clone(), None, nowhere());
    let s = m.state(false);
    let names: Vec<_> = s["rows"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Towns", "Villages"], "both are offered: {s}");
    for k in &k {
        assert!(k.bytes < 1_900_000_000 && k.release.starts_with("map-") && k.parts.iter().all(|p| p.len() == 64), "{}", k.file);
        assert_eq!(k.parts.len() as u64, k.bytes.div_ceil(k.part_bytes), "{}", k.file);
    }
}
