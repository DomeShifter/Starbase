//! Card 45: the detailed world map. The files here are made by hand, byte by byte, so that they can
//! also be made wrong.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use super::{
    http::{ask, get},
    tmp,
};
use crate::photos::mapdraw::{self, SIZES};
use crate::photos::mapfile::{self, FORMAT, Known, MapFile, number};
use crate::photos::mapget::Maps;
use crate::photos::mappiece::{Kind, Piece};
use crate::photos::maproute::{Kept, MOST_WAITING, MOST_WAITING_EACH, Map, Waiting, route};
use crate::{Shared, auth, store::Store};
use starbase_design::current::photos as ink;

/// The maps of the test server whose store is at this path (none unless a test sets them).
static MAPS: LazyLock<Mutex<HashMap<PathBuf, Arc<Maps>>>> = LazyLock::new(Mutex::default);
pub(super) fn set_maps(root: &Path, m: Arc<Maps>) {
    MAPS.lock().unwrap().insert(root.to_path_buf(), m);
}
pub(in crate::photos) fn maps_of(root: &Path) -> Option<Arc<Maps>> {
    MAPS.lock().unwrap().get(root).cloned()
}

fn num(mut v: u64) -> Vec<u8> {
    let mut out = vec![];
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
    out
}
fn zig(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}
fn field(n: u64, b: &[u8]) -> Vec<u8> {
    [num(n << 3 | 2), num(b.len() as u64), b.to_vec()].concat()
}
fn gz(b: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
    e.write_all(b).unwrap();
    e.finish().unwrap()
}

/// One feature: its shape (1 point, 2 line, 3 area), what is said about it, its rings or lines.
pub(super) type Feature<'a> = (u64, &'a [(&'a str, &'a str)], &'a [&'a [[i64; 2]]]);

fn geometry(shape: u64, parts: &[&[[i64; 2]]]) -> Vec<u8> {
    let (mut out, mut at) = (vec![], [0i64; 2]);
    for part in parts {
        for (i, p) in part.iter().enumerate() {
            if i == 0 {
                out.extend(num(1 << 3 | 1));
            } else if i == 1 {
                out.extend(num(((part.len() - 1) as u64) << 3 | 2));
            }
            out.extend(num(zig(p[0] - at[0])));
            out.extend(num(zig(p[1] - at[1])));
            at = *p;
        }
        if shape == 3 {
            out.extend(num(1 << 3 | 7));
        }
    }
    out
}

pub(super) fn layer(name: &str, extent: u64, features: &[Feature]) -> Vec<u8> {
    let (mut words, mut values, mut out) = (vec![], vec![], field(1, name.as_bytes()));
    for (shape, about, parts) in features {
        let mut tags = vec![];
        for (k, v) in *about {
            tags.extend(num(words.len() as u64));
            tags.extend(num(values.len() as u64));
            words.push(k.to_string());
            values.push(match v.parse::<u64>() {
                Ok(n) => [num(5 << 3), num(n)].concat(),
                Err(_) => field(1, v.as_bytes()),
            });
        }
        let f = [field(2, &tags), num(3 << 3), num(*shape), field(4, &geometry(*shape, parts))].concat();
        out.extend(field(2, &f));
    }
    words.iter().for_each(|w| out.extend(field(3, w.as_bytes())));
    values.iter().for_each(|v| out.extend(field(4, v)));
    out.extend([num(5 << 3), num(extent)].concat());
    field(3, &out)
}

/// An index row: (step from the one before, how many, length, place + 1 or 0).
fn rows(r: &[(u64, u64, u64, u64)]) -> Vec<u8> {
    let mut b = num(r.len() as u64);
    r.iter().for_each(|e| b.extend(num(e.0)));
    r.iter().for_each(|e| b.extend(num(e.1)));
    r.iter().for_each(|e| b.extend(num(e.2)));
    r.iter().for_each(|e| b.extend(num(e.3)));
    b
}

/// A map file: `root` and `leaves` are packed indexes already.
fn pack(level: u8, root: &[u8], leaves: &[u8], data: &[u8]) -> Vec<u8> {
    let mut h = b"PMTiles\x03".to_vec();
    let (a, b, c) = (127 + root.len(), 127 + root.len() + leaves.len(), data.len());
    for n in [127, root.len(), a, 0, a, leaves.len(), b, c, 0, 0, 0] {
        h.extend((n as u64).to_le_bytes());
    }
    h.extend([1, 2, 2, 1, 0, level]);
    h.resize(127, 0);
    [&h[..], root, leaves, data].concat()
}

/// A file of whole pieces, each given with its place.
pub(super) fn map(level: u8, pieces: &[(u8, u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut p: Vec<(u64, Vec<u8>)> = pieces.iter().map(|(z, x, y, b)| (number(*z, *x, *y), gz(b))).collect();
    p.sort();
    let (mut last, mut data, mut r) = (0, vec![], vec![]);
    for (id, b) in &p {
        r.push((id - last, 1, b.len() as u64, data.len() as u64 + 1));
        last = *id;
        data.extend(b);
    }
    pack(level, &gz(&rows(&r)), &[], &data)
}

pub(super) fn listed(bytes: &[u8], level: u8) -> Known {
    use sha2::Digest;
    let sha256: String = sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    Known {
        file: "m.pmtiles".into(),
        format: FORMAT,
        level,
        name: "Cities".into(),
        current: true,
        bytes: bytes.len() as u64,
        sha256: sha256.clone(),
        release: "map-2026-12".into(),
        part_bytes: 16 << 20,
        parts: vec![sha256],
    }
}

/// Reads made bytes without the checksum, as when a disk goes bad after the check.
fn opened(dir: &Path, bytes: &[u8]) -> Result<MapFile, mapfile::Bad> {
    let p = dir.join("m.pmtiles");
    std::fs::write(&p, bytes).unwrap();
    MapFile::read(std::fs::File::open(p).unwrap(), &listed(bytes, 1))
}

pub(super) const ALL: &[[i64; 2]] = &[[-64, -64], [4160, -64], [4160, 4160], [-64, 4160]];

/// Land everywhere in the west; in the north-west also a lake, a road and three places.
pub(super) fn small() -> Vec<u8> {
    let land = || layer("earth", 4096, &[(3, &[("kind", "earth")], &[ALL])]);
    let lake: &[[i64; 2]] = &[[1024, 1024], [2048, 1024], [2048, 2048], [1024, 2048]];
    let road: &[[i64; 2]] = &[[0, 3072], [4096, 3072]];
    let full = [
        land(),
        layer("water", 4096, &[(3, &[("kind", "lake")], &[lake])]),
        layer("roads", 4096, &[(2, &[("kind", "highway")], &[road])]),
        layer(
            "places",
            4096,
            &[
                (
                    1,
                    &[("kind", "locality"), ("name", "Αθήνα"), ("name:en", "Athens"), ("population_rank", "12"), ("min_zoom", "3")],
                    &[&[[100, 200]]],
                ),
                (1, &[("kind", "locality"), ("name", "Next door")], &[&[[4096, 200]]]),
                (1, &[("kind", "country"), ("name", " Two\nlines\u{7} ")], &[&[[0, 4095]]]),
            ],
        ),
    ]
    .concat();
    map(1, &[(0, 0, 0, land()), (1, 0, 0, full), (1, 0, 1, land())])
}

pub(super) fn pixels(png: &[u8]) -> image::RgbImage {
    image::load_from_memory(png).unwrap().to_rgb8()
}
fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

#[test]
fn pieces_are_numbered_as_the_format_says() {
    let want = [((0, 0, 0), 0), ((1, 0, 0), 1), ((1, 0, 1), 2), ((1, 1, 1), 3), ((1, 1, 0), 4), ((2, 0, 0), 5), ((12, 3423, 1763), 19_078_479)];
    for ((z, x, y), n) in want {
        assert_eq!(number(z, x, y), n, "{z}/{x}/{y}");
    }
}

#[test]
fn a_piece_is_read_and_sea_is_not_a_fault() {
    let dir = tmp("map-read");
    let f = opened(&dir, &small()).unwrap();
    let p = Piece::read(&f.piece(1, 0, 0).unwrap().unwrap()).unwrap();
    assert_eq!(p.shapes.iter().map(|s| s.kind).collect::<Vec<_>>(), [Kind::Land, Kind::Water, Kind::Highway]);
    assert_eq!(p.part(1), [[1024, 1024], [2048, 1024], [2048, 2048], [1024, 2048]]);
    let names: Vec<_> = p.names.iter().map(|n| (n.name.as_str(), n.x, n.y, n.kind, n.rank, n.from)).collect();
    assert_eq!(names, [("Athens", 100, 200, 2, 12, 3), ("Two lines", 0, 4095, 0, 0, 0)], "the place on the edge belongs to the next piece");
    assert!(f.piece(1, 1, 0).unwrap().is_none(), "sea");
    for (z, x, y) in [(2, 0, 0), (1, 2, 0), (0, 0, 1)] {
        assert!(f.piece(z, x, y).is_err(), "{z}/{x}/{y} doesn't exist");
    }
}

/// A second index is followed; one that leads to a further index is refused, so none leads in a circle.
#[test]
fn an_index_leads_one_step_and_never_in_a_circle() {
    let dir = tmp("map-leaf");
    let piece = gz(&layer("earth", 4096, &[(3, &[], &[ALL])]));
    let leaf = gz(&rows(&[(1, 2, piece.len() as u64, 1)]));
    let root = gz(&rows(&[(1, 0, leaf.len() as u64, 1)]));
    let f = opened(&dir, &pack(1, &root, &leaf, &piece)).unwrap();
    assert!(f.piece(1, 0, 0).unwrap().is_some());
    assert!(f.piece(1, 0, 1).unwrap().is_some(), "the same bytes stand for two pieces");
    assert!(f.piece(1, 1, 1).unwrap().is_none());
    assert!(f.piece(0, 0, 0).unwrap().is_none(), "before the first row");
    // The leaf points to itself.
    let circle = gz(&rows(&[(1, 0, 10, 1)]));
    let root = gz(&rows(&[(1, 0, circle.len() as u64, 1)]));
    let f = opened(&dir, &pack(1, &root, &circle, &piece)).unwrap();
    assert_eq!(f.piece(1, 0, 0), Err("an index leads to another one again"));
}

#[test]
fn a_hostile_index_is_refused_before_memory_is_asked_for() {
    let dir = tmp("map-index");
    let max = u64::MAX;
    for (what, index) in [
        ("a made-up count", num(max)),
        ("a count above its bytes", [num(5000), vec![1; 100]].concat()),
        ("no order", rows(&[(1, 1, 1, 1), (0, 1, 1, 1)])),
        ("numbers that run over", rows(&[(max, 1, 1, 1), (1, 1, 1, 1)])),
        ("a place outside", rows(&[(1, 1, 5, 1000)])),
        ("a place that runs over", rows(&[(1, 1, 5, max)])),
        ("a length that runs over", rows(&[(1, 1, max, 2)])),
        ("nothing", rows(&[(1, 1, 0, 1)])),
        ("no first place", rows(&[(1, 1, 1, 0)])),
        ("too long a number", vec![0xFF; 40]),
        ("empty", vec![]),
    ] {
        assert!(opened(&dir, &pack(1, &gz(&index), &[], &[0; 20])).is_err(), "{what}");
    }
    // Positive control: the same maker makes a good one.
    assert!(opened(&dir, &pack(1, &gz(&rows(&[(1, 1, 5, 1)])), &[], &[0; 20])).is_ok());
    let bomb = gz(&vec![0u8; 40 << 20]);
    assert!(bomb.len() < 100_000, "the bomb is small when packed");
    assert_eq!(opened(&dir, &pack(1, &bomb, &[], &[])).unwrap_err(), "it unpacks to too much");
    let f = opened(&dir, &pack(1, &gz(&rows(&[(0, 1, bomb.len() as u64, 1)])), &[], &bomb)).unwrap();
    assert_eq!(f.piece(0, 0, 0), Err("it unpacks to too much"));
}

/// Every cut and every changed byte of a small map: an answer or a refusal, never a crash.
#[test]
fn a_damaged_file_never_crashes() {
    let dir = tmp("map-damaged");
    let good = small();
    let try_all = |bytes: &[u8]| {
        let Ok(f) = opened(&dir, bytes) else { return };
        for (z, x, y) in [(0, 0, 0), (1, 0, 0), (1, 0, 1), (1, 1, 1)] {
            if let Ok(Some(b)) = f.piece(z, x, y) {
                let _ = Piece::read(&b);
            }
        }
    };
    for n in 0..good.len() {
        assert!(opened(&dir, &good[..n]).is_err(), "cut off at {n}");
    }
    for i in 0..good.len() {
        let mut b = good.clone();
        b[i] ^= 0xFF;
        try_all(&b);
    }
}

/// The same for an unpacked piece, where the checksum of gzip no longer helps; it is drawn too.
#[test]
fn a_damaged_piece_never_crashes_the_drawing() {
    let dir = tmp("map-piece");
    let good = opened(&dir, &small()).unwrap().piece(1, 0, 0).unwrap().unwrap();
    let mut read = 0;
    for i in 0..good.len() {
        for change in [0xFF, 0x80, 0x01] {
            let mut b = good.clone();
            b[i] ^= change;
            if let Ok(p) = Piece::read(&b) {
                read += 1;
                if change == 0x01 {
                    mapdraw::draw(Some(&p), 1, 1, 0, 0, 512).unwrap();
                }
            }
        }
        let _ = Piece::read(&good[..i]);
    }
    assert!(read > 100, "most changes are still read: {read}");
    let road = [field(2, &[0, 0]), num(3 << 3), num(2), field(4, &num(1 << 40 | 2))].concat();
    let many = [field(1, b"roads"), field(2, &road), field(3, b"kind"), field(4, &field(1, b"highway"))].concat();
    for (what, b) in [
        ("corners that aren't there", field(3, &many)),
        ("another width", layer("earth", 1, &[])),
        ("a field longer than the piece", [num(3 << 3 | 2), num(u64::MAX)].concat()),
        ("more features than a map has", field(3, &[2 << 3 | 2, 0].repeat(200_000))),
    ] {
        assert!(Piece::read(&b).is_err(), "{what}");
    }
    // Far-off corners are held back, not wrapped round, and drawn within the picture.
    let far: &[[i64; 2]] = &[[i64::MIN / 4, 0], [i64::MAX / 4, 4096], [0, i64::MAX / 4]];
    let p = Piece::read(&layer("earth", 4096, &[(3, &[], &[far])])).unwrap();
    assert_eq!(p.part(0)[0], [i16::MIN, 0]);
    mapdraw::draw(Some(&p), 1, 17, 0, 0, 640).unwrap();
}

/// Only the file that was published is opened.
#[test]
fn a_wrong_file_is_not_used() {
    let dir = tmp("map-best");
    let good = small();
    let k = listed(&good, 1);
    let best = |k: &Known| mapfile::best(&dir, std::slice::from_ref(k)).map(|f| f.version);
    assert_eq!(best(&k), None, "no file");
    std::fs::write(dir.join("m.pmtiles"), &good).unwrap();
    assert_eq!(best(&k), Some(k.sha256[..8].to_string()));
    assert_eq!(best(&Known { format: FORMAT + 1, ..k.clone() }), None, "a format of a later Starbase");
    assert_eq!(best(&Known { level: 2, ..k.clone() }), None, "another level than listed");
    let mut b = good.clone();
    *b.last_mut().unwrap() ^= 1;
    std::fs::write(dir.join("m.pmtiles"), &b).unwrap();
    assert_eq!(best(&k), None, "one bit is different");
    std::fs::write(dir.join("m.pmtiles"), &good[..good.len() - 1]).unwrap();
    assert_eq!(best(&k), None, "cut off");
    // The most detailed one wins, then the current one.
    std::fs::write(dir.join("m.pmtiles"), &good).unwrap();
    let old = map(1, &[(0, 0, 0, layer("earth", 4096, &[]))]);
    std::fs::write(dir.join("old.pmtiles"), &old).unwrap();
    let o = Known { file: "old.pmtiles".into(), current: false, ..listed(&old, 1) };
    assert_eq!(mapfile::best(&dir, &[o, k.clone()]).unwrap().version, k.sha256[..8]);
}

#[test]
fn the_list_of_maps_is_sound() {
    let k = mapfile::known();
    assert_eq!(k.iter().filter(|k| k.current && k.level == 6 && k.format == FORMAT).count(), 1, "one current map of level 6");
    for m in &k {
        assert!(m.file.contains(&m.sha256[..8]) && m.sha256.len() == 64, "{}: the name carries the checksum", m.file);
        assert!(!m.file.contains('/') && m.file.ends_with(".pmtiles"));
    }
}

/// The colours land where the shapes are, and two pictures meet without a line between them.
#[test]
fn a_picture_shows_land_water_and_road_and_has_no_edge() {
    let dir = tmp("map-draw");
    let f = opened(&dir, &small()).unwrap();
    let p = Piece::read(&f.piece(1, 0, 0).unwrap().unwrap()).unwrap();
    for px in SIZES {
        let i = pixels(&mapdraw::draw(Some(&p), 1, 1, 0, 0, px).unwrap());
        assert_eq!(i.dimensions(), (px, px));
        let at = |x: u32, y: u32| i.get_pixel(x * px / 64, y * px / 64).0;
        assert_eq!(at(4, 4), rgb(ink::MAP_LAND));
        assert_eq!(at(24, 24), rgb(ink::MAP_SEA), "the lake");
        assert!(at(40, 48)[0] > at(4, 4)[0] + 20, "the road: {:?}", at(40, 48));
        for n in 0..px / 2 {
            assert_eq!([i.get_pixel(0, n).0, i.get_pixel(n, 0).0, i.get_pixel(px - 1, n).0], [rgb(ink::MAP_LAND); 3], "an edge shows at {n}");
        }
        let row = |x: u32| (0..px).map(|y| i.get_pixel(x, y).0).collect::<Vec<_>>();
        assert!(row(0) == row(px - 1), "the road runs on at the same height and width");
    }
    // The same piece, eight times larger: the lake's corner is where it belongs.
    let i = pixels(&mapdraw::draw(Some(&p), 1, 4, 2, 2, 512).unwrap());
    assert!(i.pixels().all(|c| c.0 == rgb(ink::MAP_SEA)), "inside the lake");
    let i = pixels(&mapdraw::draw(Some(&p), 1, 4, 1, 2, 512).unwrap());
    assert!(i.pixels().all(|c| c.0 == rgb(ink::MAP_LAND)), "beside the lake");
    let sea = pixels(&mapdraw::draw(None, 1, 1, 1, 0, 512).unwrap());
    assert!(sea.pixels().all(|c| c.0 == rgb(ink::MAP_SEA)));
}

/// Enlarged a lot, the borders of regions and then the roads fade out; countries and water stay.
#[test]
fn far_enlarged_regions_then_roads_fade_out_and_countries_stay() {
    let across: &[[i64; 2]] = &[[0, 100], [4096, 100]];
    let line = |name: &str, tags: &[(&str, &str)]| {
        let p = Piece::read(&[layer("earth", 4096, &[(3, &[], &[ALL])]), layer(name, 4096, &[(2, tags, &[across])])].concat()).unwrap();
        // How far the strongest pixel is from land, 0 to 5 levels past the piece's own.
        (0..=5u8)
            .map(|up| {
                let i = pixels(&mapdraw::draw(Some(&p), 6, 6 + up, 0, (100 << up) / 4096, 512).unwrap());
                i.pixels().map(|c| (0..3).map(|n| c.0[n].abs_diff(rgb(ink::MAP_LAND)[n])).max().unwrap()).max().unwrap()
            })
            .collect::<Vec<_>>()
    };
    let region = line("boundaries", &[("kind", "region")]);
    let road = line("roads", &[("kind", "highway")]);
    let country = line("boundaries", &[("kind", "country")]);
    let river = line("water", &[("kind", "river")]);
    assert!(region[2] > 0 && region[3] > 0 && region[3] < region[2] && region[4..] == [0, 0], "regions: {region:?}");
    assert!(road[2] > road[3] && road[3] > road[4] && road[4] > 0 && road[5] == 0, "roads: {road:?}");
    assert!(country[5] >= country[2] && country[2] > 0, "countries: {country:?}");
    assert!(river[5] >= river[2] && river[2] > 0, "rivers: {river:?}");
}

/// Areas that touch are one: no thin line of sea between them.
#[test]
fn neighbouring_areas_show_no_line_between_them() {
    let a: &[[i64; 2]] = &[[0, 0], [1333, 0], [2001, 4096], [0, 4096]];
    let b: &[[i64; 2]] = &[[1333, 0], [4096, 0], [4096, 4096], [2001, 4096]];
    let p = Piece::read(&layer("earth", 4096, &[(3, &[], &[a]), (3, &[], &[b])])).unwrap();
    for (z, x, y) in [(6, 0, 0), (7, 0, 1), (9, 3, 4), (12, 25, 30)] {
        let i = pixels(&mapdraw::draw(Some(&p), 6, z, x, y, 512).unwrap());
        let off = i.pixels().filter(|c| c.0 != rgb(ink::MAP_LAND)).count();
        assert_eq!(off, 0, "level {z}");
    }
}

#[test]
fn what_is_kept_stays_within_its_budget() {
    let mut k = Kept::new(100);
    (0..50).for_each(|i| k.put(i, i, 10));
    assert_eq!(k.total(), 100);
    assert_eq!((k.get(&39), k.get(&40), k.get(&49)), (None, Some(40), Some(49)));
    k.put(60, 60, 10);
    assert_eq!((k.get(&40), k.get(&41)), (Some(40), None), "the one used longest ago goes");
    k.put(61, 61, 51);
    assert_eq!((k.get(&61), k.total()), (None, 100), "one that would push out the rest isn't kept");
    k.put(49, 1, 5);
    assert_eq!(k.total(), 95, "put again: counted once");
}

fn server(what: &str, bytes: Option<&[u8]>) -> (Shared, Option<Arc<Map>>) {
    let root = tmp(what);
    let s = Store { root: root.clone(), keep: 3, spaces: true };
    auth::add(&s, "ann", "Ann", "annpassword").unwrap();
    let m = bytes.map(|b| {
        let dir = tmp(&format!("{what}-file"));
        std::fs::write(dir.join("m.pmtiles"), b).unwrap();
        Arc::new(Map::new(MapFile::open(&dir.join("m.pmtiles"), &listed(b, 1)).unwrap()))
    });
    if let Some(m) = &m {
        let base = Some((listed(bytes.unwrap(), 1), m.clone()));
        set_maps(&root, Maps::with(&tmp(&format!("{what}-cache")), vec![], base, super::mapget_tests::nowhere()));
    }
    (Arc::new(crate::App::for_test(s).build()), m)
}

#[tokio::test]
async fn the_map_is_for_signed_in_people_and_says_what_it_is() {
    let bytes = small();
    let (app, _) = server("map-route", Some(&bytes));
    let ann = Some("ann");
    let g = get(&app, "/api/photos/map", ann, &[]).await;
    let m = &g.json["map"];
    assert_eq!((m["level"].as_u64(), m["name"].as_str(), m["credit"].as_str()), (Some(1), Some("Cities"), Some("© OpenStreetMap")), "{}", g.json);
    assert_eq!(m["link"], "https://www.openstreetmap.org/copyright");
    let v = m["version"].as_str().unwrap().to_string();
    let at = |rest: &str| format!("/api/photos/map/{v}/{rest}");
    for uri in ["/api/photos/map".to_string(), at("1/0/0.png"), at("1/0/0.names")] {
        assert_eq!(get(&app, &uri, None, &[]).await.status, 401, "signed out: {uri}");
        assert_eq!(ask(&app, "POST", &uri, ann, &[]).await.status, 405, "{uri}");
        // The route says no by itself too, not only the gate in front of every route.
        let parts: Vec<String> = uri.trim_start_matches("/api/").split('/').map(str::to_string).collect();
        assert_eq!(route(&app, "GET", &parts, &HashMap::new(), None, b"").await.status(), 401, "without the gate: {uri}");
    }
    for _ in 0..2 {
        let g = get(&app, &at("1/0/0.png?px=640"), ann, &[]).await;
        assert_eq!((g.status, g.headers["content-type"].to_str().unwrap()), (200, "image/png"));
        assert_eq!(g.headers["cache-control"], "private, max-age=31536000, immutable");
        assert_eq!(pixels(&g.bytes).width(), 640);
    }
    assert_eq!(pixels(&get(&app, &at("17/3/5.png"), ann, &[]).await.bytes).width(), 512);
    let g = get(&app, &at("1/0/0.names"), ann, &[]).await;
    assert_eq!(g.json["names"][0]["name"], "Athens", "{}", g.json);
    let sea = get(&app, &at("1/1/0.names"), ann, &[]).await;
    assert_eq!((sea.status, sea.json["names"].as_array().map(Vec::len)), (200, Some(0)));
    for bad in [
        "1/2/0.png",
        "18/0/0.png",
        "1/0/0",
        "1/0/0.jpg",
        "1/0/0.png?px=5000",
        "1/0/0.png?px=x",
        "2/0/0.names",
        "1/-1/0.png",
        "1/+1/0.png",
        "1/%2e%2e/0.png",
        "9999999999/0/0.png",
    ] {
        assert_eq!(get(&app, &at(bad), ann, &[]).await.status, 400, "{bad}");
    }
    assert_eq!(get(&app, "/api/photos/map/00000000-1/1/0/0.png", ann, &[]).await.status, 409, "another version");
    assert_eq!(get(&app, &at("1/0/0.png/x"), ann, &[]).await.status, 404);
}

#[tokio::test]
async fn a_server_without_a_map_says_so() {
    let (app, _) = server("map-none", None);
    let g = get(&app, "/api/photos/map", Some("ann"), &[]).await;
    assert_eq!((g.status, g.json["map"].is_null()), (200, true), "{}", g.json);
    assert_eq!(get(&app, "/api/photos/map/00000000-1/0/0/0.png", Some("ann"), &[]).await.status, 404);
}

/// Too many at once: 202, which the app answers by asking again. What was drawn before still comes.
#[tokio::test]
async fn too_many_requests_are_told_to_come_back() {
    use std::sync::atomic::Ordering::SeqCst;
    let bytes = small();
    let (app, m) = server("map-busy", Some(&bytes));
    let m = m.unwrap();
    let v = get(&app, "/api/photos/map", Some("ann"), &[]).await.json["map"]["version"].as_str().unwrap().to_string();
    let uri = |y: u8| format!("/api/photos/map/{v}/1/0/{y}.png");
    assert_eq!(get(&app, &uri(0), Some("ann"), &[]).await.status, 200);
    assert_eq!(m.waiting.load(SeqCst), 0, "the place is given back");
    m.waiting.store(MOST_WAITING, SeqCst);
    assert_eq!(get(&app, &uri(1), Some("ann"), &[]).await.status, 202);
    assert_eq!(get(&app, &uri(0), Some("ann"), &[]).await.status, 200, "made before");
    assert_eq!(m.waiting.load(SeqCst), MOST_WAITING, "a refusal gives its place back too");
    m.waiting.store(0, SeqCst);
    assert_eq!(get(&app, &uri(1), Some("ann"), &[]).await.status, 200);
}

/// One person can't fill every place: somebody else still gets one.
#[test]
fn one_person_leaves_places_for_the_others() {
    let dir = tmp("map-fair");
    let bytes = small();
    std::fs::write(dir.join("m.pmtiles"), &bytes).unwrap();
    let m = Map::new(MapFile::open(&dir.join("m.pmtiles"), &listed(&bytes, 1)).unwrap());
    let ann: Vec<_> = (0..MOST_WAITING).filter_map(|_| Waiting::new(&m, "ann")).collect();
    assert_eq!(ann.len(), MOST_WAITING_EACH);
    let bob = Waiting::new(&m, "bob");
    assert!(bob.is_some());
    drop(ann);
    assert!(Waiting::new(&m, "ann").is_some(), "given back");
    drop(bob);
    assert_eq!(m.waiting.load(std::sync::atomic::Ordering::SeqCst), 0);
    // Without accounts everybody is one person: only the common limit counts.
    assert_eq!((0..2 * MOST_WAITING).filter_map(|_| Waiting::new(&m, "")).collect::<Vec<_>>().len(), MOST_WAITING);
}

/// Browsers keep a picture for good under its STYLE. This fails when anything about the drawing
/// changes: raise `mapdraw::STYLE` then, and write the new number here.
#[test]
fn another_drawing_needs_another_style() {
    let dir = tmp("map-style");
    let f = opened(&dir, &small()).unwrap();
    let kinds: &[(&str, &str, u64)] = &[
        ("water", "lake", 3),
        ("water", "river", 2),
        ("landuse", "park", 3),
        ("landuse", "glacier", 3),
        ("boundaries", "country", 2),
        ("boundaries", "region", 2),
        ("roads", "highway", 2),
        ("roads", "major_road", 2),
        ("roads", "minor_road", 2),
    ];
    let every: Vec<u8> = std::iter::once(layer("earth", 4096, &[(3, &[("kind", "earth")], &[ALL])]))
        .chain(kinds.iter().zip(1i64..).map(|((l, k, shape), i)| {
            let at = i * 400;
            let area: &[[i64; 2]] = &[[at, 300], [at + 300, 300], [at + 200, 3900], [at, 3500]];
            layer(l, 4096, &[(*shape, &[("kind", k)], &[area])])
        }))
        .flatten()
        .collect();
    let every = Piece::read(&every).unwrap();
    let west = Piece::read(&f.piece(1, 0, 0).unwrap().unwrap()).unwrap();
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    for (p, level, z, x, y) in [
        (None, 1, 1, 0, 0),
        (Some(&west), 1, 1, 0, 0),
        (Some(&every), 1, 1, 0, 0),
        (Some(&every), 4, 4, 0, 0),
        (Some(&every), 6, 6, 0, 0),
        (Some(&every), 6, 8, 1, 1),
        (Some(&every), 10, 13, 2, 2),
    ] {
        for px in SIZES {
            h.update(pixels(&mapdraw::draw(p, level, z, x, y, px).unwrap()).as_raw());
        }
    }
    let now: String = h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect();
    assert_eq!((mapdraw::STYLE, now.as_str()), (1, "0000000000000000"));
}

/// One damaged piece is refused; the rest of the map goes on.
#[tokio::test]
async fn a_damaged_piece_costs_only_itself() {
    let land = layer("earth", 4096, &[(3, &[], &[ALL])]);
    let bytes = map(1, &[(0, 0, 0, land), (1, 0, 0, vec![0xFF; 30])]);
    let (app, _) = server("map-broken", Some(&bytes));
    let v = get(&app, "/api/photos/map", Some("ann"), &[]).await.json["map"]["version"].as_str().unwrap().to_string();
    for (place, want) in [("1/0/0", 500), ("0/0/0", 200), ("1/0/0", 500)] {
        assert_eq!(get(&app, &format!("/api/photos/map/{v}/{place}.png"), Some("ann"), &[]).await.status, want, "{place}");
    }
}

/// Which piece somebody asks for shows where their pictures are: no line these files write names one.
#[test]
fn nothing_writes_down_which_piece_was_asked_for() {
    let said = |src: &str| src.split("eprintln!(").skip(1).map(|s| s.split(");").next().unwrap().to_string()).collect::<Vec<_>>();
    let all = [
        include_str!("mapget.rs"),
        include_str!("maproute.rs"),
        include_str!("mapfile.rs"),
        include_str!("mapdraw.rs"),
        include_str!("mappiece.rs"),
        include_str!("tiles.rs"),
    ];
    let lines: Vec<String> = all.iter().flat_map(|s| said(s)).collect();
    assert!(lines.len() >= 4, "the reader is blind: {lines:?}");
    for l in lines {
        assert!(
            ["{why}", "{e}", "({e})", "{{z}}", "dir.display()"].iter().any(|w| l.contains(w)),
            "a new line: check that it names no piece, then list it here: {l}"
        );
        assert!(!["{z}/", "{x}/", "{y}", "{s:?}", "{url}"].iter().any(|w| l.replace("{{y}}", "").contains(w)), "{l}");
    }
}
