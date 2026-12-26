//! One piece of the detailed world map (card 45), unpacked from its vector-tile form (Mapbox
//! Vector Tile 2, a protocol buffer) into what `mapdraw` draws and the names the app writes.
//!
//! Coordinates run from 0 to 4,096 across the piece; shapes go a little past the edge, so that
//! neighbouring pieces meet without a seam.

use super::mapfile::{Bad, varint};

/// The width of a piece in its own units.
pub const EXTENT: u32 = 4096;
/// More corners than this in one piece is not a map. The most in level 6 is 57,203.
const MAX_POINTS: usize = 2_000_000;
const MAX_NAMES: usize = 20_000;
/// More features, words or values than this in one layer is not a map either (level 6: 105 features),
/// nor more things said about one feature.
const MAX_LISTED: usize = 100_000;
const MAX_SAID: usize = 100;
/// The longest name passed on (characters).
const NAME_LEN: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Land,
    Green,
    Ice,
    Water,
    River,
    Region,
    Minor,
    Major,
    Highway,
    Country,
}

/// One area (its rings, the holes turning the other way) or one or more lines of a kind.
pub struct Shape {
    pub kind: Kind,
    /// The range of `Piece::parts` it owns.
    pub parts: std::ops::Range<usize>,
}

/// A place the app writes the name of.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Name {
    pub name: String,
    pub x: u16,
    pub y: u16,
    /// 0 country, 1 region, 2 town or city.
    pub kind: u8,
    /// How big: 0 to about 17.
    pub rank: u8,
    /// The map's own idea of the zoom it belongs from.
    pub from: u8,
}

#[derive(Default)]
pub struct Piece {
    pub shapes: Vec<Shape>,
    /// Where each ring or line ends in `points` (it starts where the one before ended).
    pub parts: Vec<u32>,
    pub points: Vec<[i16; 2]>,
    pub names: Vec<Name>,
}

const CUT: Bad = "a piece is cut off";

enum Field<'a> {
    Num(u64),
    Bytes(&'a [u8]),
    Fixed(&'a [u8]),
}

/// The next `n` bytes, if they are there.
fn take<'a>(b: &'a [u8], at: &mut usize, n: u64) -> Result<&'a [u8], Bad> {
    let end = usize::try_from(n).ok().and_then(|n| at.checked_add(n)).ok_or(CUT)?;
    let s = b.get(*at..end).ok_or(CUT)?;
    *at = end;
    Ok(s)
}

/// The fields of one message, one after another.
struct Fields<'a>(&'a [u8], usize);

impl<'a> Fields<'a> {
    fn next(&mut self) -> Result<Option<(u64, Field<'a>)>, Bad> {
        let (b, at) = (self.0, &mut self.1);
        if *at >= b.len() {
            return Ok(None);
        }
        let tag = varint(b, at).ok_or(CUT)?;
        let v = match tag & 7 {
            0 => Field::Num(varint(b, at).ok_or(CUT)?),
            1 => Field::Fixed(take(b, at, 8)?),
            2 => {
                let n = varint(b, at).ok_or(CUT)?;
                Field::Bytes(take(b, at, n)?)
            }
            5 => Field::Fixed(take(b, at, 4)?),
            _ => return Err("a piece holds an unknown kind of field"),
        };
        Ok(Some((tag >> 3, v)))
    }
}

/// A value that says something about a shape: we only use words and whole numbers.
#[derive(Clone, Copy)]
enum Value<'a> {
    Text(&'a str),
    Num(i64),
    Other,
}

fn value(b: &[u8]) -> Result<Value<'_>, Bad> {
    let mut f = Fields(b, 0);
    let mut out = Value::Other;
    while let Some((n, v)) = f.next()? {
        out = match (n, v) {
            (1, Field::Bytes(b)) => std::str::from_utf8(b).map_or(Value::Other, Value::Text),
            (2, Field::Fixed(b)) => b.try_into().map_or(Value::Other, |b| Value::Num(f32::from_le_bytes(b) as i64)),
            (3, Field::Fixed(b)) => b.try_into().map_or(Value::Other, |b| Value::Num(f64::from_le_bytes(b) as i64)),
            (4 | 5, Field::Num(n)) => Value::Num(n as i64),
            (6, Field::Num(n)) => Value::Num(unzig(n)),
            _ => out,
        };
    }
    Ok(out)
}

fn unzig(n: u64) -> i64 {
    ((n >> 1) as i64) ^ -((n & 1) as i64)
}

/// What a feature of layer `layer` is to us. `shape`: 1 point, 2 line, 3 area.
fn kind(layer: &str, shape: u64, kind: &str) -> Option<Kind> {
    Some(match (layer, shape, kind) {
        ("earth", 3, _) => Kind::Land,
        ("landuse", 3, "glacier") => Kind::Ice,
        ("landuse", 3, "park" | "nature_reserve" | "national_park") => Kind::Green,
        ("water", 3, _) => Kind::Water,
        ("water", 2, _) => Kind::River,
        ("boundaries", 2, "country") => Kind::Country,
        ("boundaries", 2, "region") => Kind::Region,
        ("roads", 2, "highway") => Kind::Highway,
        ("roads", 2, "major_road") => Kind::Major,
        ("roads", 2, "minor_road") => Kind::Minor,
        _ => return None,
    })
}

/// A name as the app may write it: one line, no control characters, not endless.
fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(NAME_LEN).collect()
}

impl Piece {
    pub fn read(b: &[u8]) -> Result<Piece, Bad> {
        let mut p = Piece::default();
        let mut f = Fields(b, 0);
        while let Some((n, v)) = f.next()? {
            if let (3, Field::Bytes(layer)) = (n, v) {
                p.layer(layer)?;
            }
        }
        Ok(p)
    }

    /// About how much memory it takes.
    pub fn weight(&self) -> usize {
        size_of::<Piece>()
            + self.points.capacity() * size_of::<[i16; 2]>()
            + self.parts.capacity() * 4
            + self.shapes.capacity() * size_of::<Shape>()
            + self.names.iter().map(|n| size_of::<Name>() + n.name.capacity()).sum::<usize>()
    }

    /// The corners of ring or line `i`.
    pub fn part(&self, i: usize) -> &[[i16; 2]] {
        let from = if i == 0 { 0 } else { self.parts[i - 1] as usize };
        &self.points[from..self.parts[i] as usize]
    }

    fn layer(&mut self, b: &[u8]) -> Result<(), Bad> {
        // A layer's words and values may stand after the features that use them: two rounds.
        let (mut name, mut extent, mut keys, mut values, mut features) = ("", u64::from(EXTENT), Vec::new(), Vec::new(), Vec::new());
        let mut f = Fields(b, 0);
        while let Some((n, v)) = f.next()? {
            match (n, v) {
                (1, Field::Bytes(b)) => name = std::str::from_utf8(b).unwrap_or(""),
                (2, Field::Bytes(b)) => features.push(b),
                (3, Field::Bytes(b)) => keys.push(std::str::from_utf8(b).unwrap_or("")),
                (4, Field::Bytes(b)) => values.push(value(b)?),
                (5, Field::Num(n)) => extent = n,
                _ => {}
            }
            if features.len().max(keys.len()).max(values.len()) > MAX_LISTED {
                return Err("a piece lists too much");
            }
        }
        if extent != u64::from(EXTENT) {
            return Err("a piece has another width than ours");
        }
        for b in features {
            let (mut shape, mut tags, mut geometry) = (0, &[][..], &[][..]);
            let mut f = Fields(b, 0);
            while let Some((n, v)) = f.next()? {
                match (n, v) {
                    (2, Field::Bytes(b)) => tags = b,
                    (3, Field::Num(n)) => shape = n,
                    (4, Field::Bytes(b)) => geometry = b,
                    _ => {}
                }
            }
            let mut about = Vec::new();
            let at = &mut 0;
            while *at < tags.len() {
                let (k, v) = (varint(tags, at).ok_or(CUT)?, varint(tags, at).ok_or(CUT)?);
                let k = usize::try_from(k).ok().and_then(|k| keys.get(k)).ok_or("a piece names a word it hasn't")?;
                let v = usize::try_from(v).ok().and_then(|v| values.get(v)).ok_or("a piece names a word it hasn't")?;
                if about.len() >= MAX_SAID {
                    return Err("a piece lists too much");
                }
                about.push((*k, *v));
            }
            let text = |k: &str| about.iter().find(|a| a.0 == k).and_then(|a| if let Value::Text(t) = a.1 { Some(t) } else { None });
            let num = |k: &str| about.iter().find(|a| a.0 == k).map_or(0, |a| if let Value::Num(n) = a.1 { n.clamp(0, 99) as u8 } else { 0 });
            let what = text("kind").unwrap_or("");
            if name == "places" && shape == 1 {
                let kind = match what {
                    "country" => 0,
                    "region" => 1,
                    "locality" => 2,
                    _ => continue,
                };
                let Some(called) = text("name:en").or_else(|| text("name")).map(tidy).filter(|n| !n.is_empty()) else { continue };
                let Some((x, y)) = first_point(geometry)? else { continue };
                // A place in the margin belongs to the piece next door, which names it too.
                let inside = 0..i64::from(EXTENT);
                if inside.contains(&x) && inside.contains(&y) {
                    if self.names.len() >= MAX_NAMES {
                        return Err("a piece holds too many names");
                    }
                    self.names.push(Name { name: called, x: x as u16, y: y as u16, kind, rank: num("population_rank"), from: num("min_zoom") });
                }
            } else if let Some(kind) = kind(name, shape, what) {
                let first = self.parts.len();
                self.geometry(geometry, shape == 3)?;
                if self.parts.len() > first {
                    self.shapes.push(Shape { kind, parts: first..self.parts.len() });
                }
            }
        }
        Ok(())
    }

    /// Adds a feature's rings or lines.
    fn geometry(&mut self, b: &[u8], area: bool) -> Result<(), Bad> {
        let least = if area { 3 } else { 2 };
        let (mut at, mut x, mut y) = (0usize, 0i64, 0i64);
        let mut from = self.points.len();
        while at < b.len() {
            let c = varint(b, &mut at).ok_or(CUT)?;
            let (what, times) = (c & 7, c >> 3);
            match what {
                1 | 2 => {
                    // Two numbers a corner, a byte each at least.
                    if times > ((b.len() - at) / 2) as u64 {
                        return Err(CUT);
                    }
                    for _ in 0..times {
                        x = x.wrapping_add(unzig(varint(b, &mut at).ok_or(CUT)?));
                        y = y.wrapping_add(unzig(varint(b, &mut at).ok_or(CUT)?));
                        if what == 1 {
                            self.end_part(from, least);
                            from = self.points.len();
                        }
                        if self.points.len() >= MAX_POINTS {
                            return Err("a piece holds too many corners");
                        }
                        let small = |v: i64| v.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16;
                        self.points.push([small(x), small(y)]);
                    }
                }
                7 => {}
                _ => return Err("a piece draws in a way we don't know"),
            }
        }
        self.end_part(from, least);
        Ok(())
    }

    /// The points from `from` are one ring or line; too few of them are dropped.
    fn end_part(&mut self, from: usize, least: usize) {
        if self.points.len() - from < least {
            self.points.truncate(from);
        } else {
            self.parts.push(self.points.len() as u32);
        }
    }
}

fn first_point(b: &[u8]) -> Result<Option<(i64, i64)>, Bad> {
    let at = &mut 0;
    let Some(c) = varint(b, at) else { return Ok(None) };
    if c & 7 != 1 || c >> 3 == 0 {
        return Ok(None);
    }
    Ok(Some((unzig(varint(b, at).ok_or(CUT)?), unzig(varint(b, at).ok_or(CUT)?))))
}
