//! Card 654: a person's Faces tab shows each photo once. The faces of one person (or group) that are
//! the same face in the same photo, kept more than once, become one [`Tile`].
//!
//! Only for showing: no face row, name or group is written here, and nothing is joined that is not
//! with this person already. Two faces share a tile only when
//! - their pictures are a finished look-alike pair whose reason is "saved", "smaller" or "colours"
//!   with nothing cut off: never "moment" (another photo, taken shortly after), turned or
//!   cropped; and this account has not said "Not duplicates" about them;
//! - they are at the same place in it ([`faces::SAME_BOX`]), and nobody else is, in either picture;
//! - the two faces are somewhat alike ([`ALIKE`]), as a pair can be judged wrongly;
//! - the same holds for every other face of the tile: A like B and B like C is not enough.
//!
//! In doubt a face stands alone. The same file stored twice needs none of this: both have one face row,
//! and its tile counts both files.

use std::collections::{HashMap, HashSet};

use rusqlite::params;

use super::faces::{self, Face};
use super::index::Index;
use super::lookalike;

/// Faces (places in the list given to [`tiles`]) shown as one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Tile {
    /// The face that is drawn: the person's chosen picture when it is here, else the largest.
    pub shown: usize,
    /// All of them, `shown` first, then by face number.
    pub faces: Vec<usize>,
}

/// Faces less alike than this ([`faces::similarity`]) are not one face, whatever the check says about
/// their pictures. Low on purpose: a small or recoloured copy gives other measurements.
const ALIKE: f32 = 0.35;

/// Every face by itself: what a page opened before card 654 still gets.
pub(super) fn apart(mine: &[Face]) -> Vec<Tile> {
    (0..mine.len()).map(|i| Tile { shown: i, faces: vec![i] }).collect()
}

/// SQL: the pairs of one account (?1) that are the same photo.
fn links_sql() -> String {
    format!(
        "SELECT a, b FROM lookalike_pair p WHERE {} AND reason IN ('saved', 'smaller', 'colours')
           AND COALESCE(crop_pct, 0) BETWEEN 0 AND {}
           AND NOT EXISTS (SELECT 1 FROM lookalike_dismissed d WHERE d.user = ?1 AND d.a = p.a AND d.b = p.b)",
        lookalike::final_sql(lookalike::SAME),
        lookalike::SAVED_CUT_MAX,
    )
}

/// The faces `mine` of one person as tiles, in the order of their first face. `cover`: the face `user`
/// chose as the person's picture.
pub(super) fn tiles(ix: &Index, model: &str, user: &str, mine: &[Face], cover: Option<i64>) -> rusqlite::Result<Vec<Tile>> {
    let mut of: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, f) in mine.iter().enumerate() {
        of.entry(&f.thumb).or_default().push(i);
    }
    // Pictures of these faces only: whatever else looks alike is not even looked up.
    let mut near: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut st = ix.conn().prepare_cached(&links_sql())?;
    let mut rows = st.query([user])?;
    while let Some(r) = rows.next()? {
        let (a, b) = (r.get_ref(0)?.as_str()?, r.get_ref(1)?.as_str()?);
        if let (Some((a, _)), Some((b, _))) = (of.get_key_value(a), of.get_key_value(b)) {
            near.entry(a).or_default().insert(b);
            near.entry(b).or_default().insert(a);
        }
    }
    if near.is_empty() {
        return Ok(apart(mine));
    }
    // Everybody found in those pictures, whoever they are with: two people close together are a doubt.
    let mut all: HashMap<&str, Vec<(i64, [f32; 4])>> = HashMap::new();
    let mut looks: HashMap<i64, Vec<f32>> = HashMap::new();
    let mut st = ix.conn().prepare_cached("SELECT id, x, y, w, h, emb FROM faces WHERE thumb = ?1 AND model = ?2")?;
    for t in near.keys() {
        let here = st.query_map(params![t, model], |r| {
            let id = r.get(0)?;
            looks.insert(id, faces::blob_to_emb(r.get_ref(5)?.as_blob().unwrap_or_default()));
            Ok((id, [r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]))
        })?;
        all.insert(t, here.collect::<rusqlite::Result<_>>()?);
    }
    // `y` is the only face of its picture where `x` is in the other.
    let only = |x: &Face, y: &Face| {
        let mut at = all.get(y.thumb.as_str()).into_iter().flatten().filter(|f| faces::overlap(x.bx, f.1) >= faces::SAME_BOX);
        at.next().is_some_and(|f| f.0 == y.id) && at.next().is_none()
    };
    // Without measurements the likeness is 0: a doubt.
    let alike = |x: &Face, y: &Face| looks.get(&x.id).zip(looks.get(&y.id)).is_some_and(|(a, b)| faces::similarity(a, b) >= ALIKE);
    let same = |i: usize, j: usize| {
        let (x, y) = (&mine[i], &mine[j]);
        near.get(x.thumb.as_str()).is_some_and(|n| n.contains(y.thumb.as_str())) && only(x, y) && only(y, x) && alike(x, y)
    };
    // By face number, so that a copy that comes later never changes who is with whom already.
    let mut order: Vec<usize> = (0..mine.len()).collect();
    order.sort_by_key(|&i| mine[i].id);
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut tile_of: HashMap<usize, usize> = HashMap::new();
    for i in order {
        let next = near.get(mine[i].thumb.as_str()).into_iter().flatten().filter_map(|t| of.get(t)).flatten();
        let mut maybe: Vec<usize> = next.filter_map(|j| tile_of.get(j).copied()).collect();
        maybe.sort_unstable();
        maybe.dedup();
        let t = maybe.into_iter().find(|&t| out[t].iter().all(|&j| same(i, j))).unwrap_or(out.len());
        if t == out.len() {
            out.push(Vec::new());
        }
        out[t].push(i);
        tile_of.insert(i, t);
    }
    Ok(out.into_iter().map(|faces| tile(mine, faces, cover)).collect())
}

fn tile(mine: &[Face], mut faces: Vec<usize>, cover: Option<i64>) -> Tile {
    let best = |a: &usize, b: &usize| {
        let (x, y) = (&mine[*a], &mine[*b]);
        (cover == Some(y.id)).cmp(&(cover == Some(x.id))).then(y.px.total_cmp(&x.px)).then(x.id.cmp(&y.id))
    };
    let shown = faces.iter().copied().min_by(best).unwrap_or(faces[0]);
    faces.retain(|&i| i != shown);
    faces.insert(0, shown);
    Tile { shown, faces }
}

/// What the grouping adds to the page's version: another one starts the pages again, as every tile
/// after the changed one has another place.
pub(super) fn version(mine: &[Face], tiles: &[Tile]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for t in tiles.iter().filter(|t| t.faces.len() > 1) {
        t.faces.iter().map(|&i| mine[i].id).collect::<Vec<_>>().hash(&mut h);
    }
    format!("t{}.{:x}", tiles.len(), h.finish())
}
