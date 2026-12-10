//! Card 319: what a picture file says about itself that the best-copy ranking reads
//! (`best_copy.rs`): its save quality, the editing software, whether the camera's own notes
//! (MakerNote) are still in it, a rewritten date, the people named in its XMP and an XMP
//! rating. Read once per file and kept in `lookalike_shot` (schema 16). No pixel decoding.
// Card 319 S1 step 4 wires the route to this; until then only tests use parts of it.
#![cfg_attr(not(test), allow(dead_code))]

use std::io::Cursor;

/// Bump when what [`copy_marks`] reads changes: the back-fill reads every older row again.
pub const MARKS_VERSION: i64 = 2;
/// Header reads stop here (the back-fill): the marks live before the picture data.
pub const HEADER_CAP: u64 = 1 << 20;
const MAX_NAMES: usize = 20;
const MAX_NAME_CHARS: usize = 64;
const XMP_LIMIT: usize = 4 << 20;

/// One file's marks. `None` = not recorded in the file (no EXIF, no XMP, not a JPEG).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub subsec: Option<String>,
    pub scan: Option<String>,
    /// Estimated libjpeg save quality 1..100 from the luminance table.
    pub quality: Option<u8>,
    pub software: Option<String>,
    /// MakerNote present (None: no EXIF at all).
    pub notes: Option<bool>,
    /// DateTime differs from DateTimeOriginal (None: one of them missing).
    pub date_changed: Option<bool>,
    /// People named in the XMP (None: no XMP packet).
    pub people: Option<Vec<String>>,
    pub rating: Option<i32>,
}

/// Every mark of a whole file (or of a header prefix: then `scan` is wrong and the caller
/// keeps the one it has, see `lookalike::backfill_marks`).
pub fn copy_marks(bytes: &[u8]) -> Marks {
    let (subsec, scan) = super::decode::shot_marks(bytes);
    let mut m = Marks { subsec, scan, quality: jpeg_quality(bytes), ..Marks::default() };
    if let Ok(e) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) {
        use exif::{In, Tag, Value};
        let text = |t: Tag| -> Option<String> {
            match &e.get_field(t, In::PRIMARY)?.value {
                Value::Ascii(v) => {
                    let s = String::from_utf8_lossy(v.first()?).trim().trim_end_matches('\0').trim().to_string();
                    (!s.is_empty()).then(|| s.chars().take(120).collect())
                }
                _ => None,
            }
        };
        m.software = text(Tag::Software);
        m.notes = Some(e.get_field(Tag::MakerNote, In::PRIMARY).is_some());
        m.date_changed = match (text(Tag::DateTime), text(Tag::DateTimeOriginal)) {
            (Some(a), Some(b)) => Some(a != b),
            _ => None,
        };
    }
    if let Some(x) = jpeg_xmp(bytes) {
        let (people, rating) = xmp_people(&x);
        m.people = people;
        m.rating = rating;
    }
    m
}

/// Words in EXIF Software that mean an editor saved the file (not the camera).
pub const EDITORS: [&str; 16] = [
    "lightroom",
    "photoshop",
    "adobe",
    "gimp",
    "picasa",
    "google",
    "aperture",
    "snapseed",
    "darktable",
    "capture one",
    "affinity",
    "luminar",
    "facebook",
    "instagram",
    "acdsee",
    "paint.net",
];

/// True when `software` names an editor from [`EDITORS`].
pub fn editor_software(software: &str) -> bool {
    let s = software.to_ascii_lowercase();
    EDITORS.iter().any(|w| s.contains(w))
}

/// True when the file name ends in `-edited` / `_edited` (before the extension).
pub fn edited_name(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s).to_ascii_lowercase();
    stem.ends_with("-edited") || stem.ends_with("_edited")
}

/// The JPEG segments before the picture data: (marker, payload).
fn segments(b: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    if b.get(..2) != Some(&[0xFF, 0xD8][..]) {
        return out;
    }
    let mut i = 2;
    while i + 3 < b.len() {
        if b[i] != 0xFF {
            break;
        }
        let m = b[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0x01 || (0xD0..=0xD7).contains(&m) {
            i += 2;
            continue;
        }
        if m == 0xDA || m == 0xD9 {
            break;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        if len < 2 {
            break;
        }
        let Some(p) = b.get(i + 4..i + 2 + len) else { break };
        out.push((m, p));
        i += 2 + len;
    }
    out
}

/// libjpeg's base luminance table (natural order; compared sorted, so the order is irrelevant).
const BASE: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56,
    68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// The libjpeg quality whose scaled luminance table is closest to the file's first table 0.
pub fn jpeg_quality(b: &[u8]) -> Option<u8> {
    let mut table: Option<Vec<u32>> = None;
    for (m, p) in segments(b) {
        if m != 0xDB || table.is_some() {
            continue;
        }
        let mut i = 0;
        while i < p.len() {
            let (pq, tq) = (p[i] >> 4, p[i] & 0x0F);
            let n = 64 * (pq as usize + 1);
            let Some(v) = p.get(i + 1..i + 1 + n) else { break };
            if tq == 0 {
                table = Some(if pq == 0 {
                    v.iter().map(|&x| x as u32).collect()
                } else {
                    v.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]]) as u32).collect()
                });
                break;
            }
            i += 1 + n;
        }
    }
    let mut t = table?;
    t.sort_unstable();
    let mut best = (u64::MAX, 0u8);
    for q in 1..=100u32 {
        let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
        let mut s: Vec<u32> = BASE.iter().map(|&v| ((v as u32 * scale + 50) / 100).clamp(1, 255)).collect();
        s.sort_unstable();
        let d: u64 = s.iter().zip(&t).map(|(a, b)| a.abs_diff(*b) as u64).sum();
        if d <= best.0 {
            best = (d, q as u8);
        }
    }
    Some(best.1)
}

/// The XMP packet of a JPEG, with ExtendedXMP chunks joined (None: no XMP).
fn jpeg_xmp(b: &[u8]) -> Option<String> {
    const MAIN: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
    const EXT: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";
    let mut main: Option<&[u8]> = None;
    let mut ext: Vec<(u32, &[u8])> = Vec::new();
    for (m, p) in segments(b) {
        if m != 0xE1 {
            continue;
        }
        if let Some(x) = p.strip_prefix(MAIN) {
            main.get_or_insert(x);
        } else if let Some(x) = p.strip_prefix(EXT)
            && x.len() > 40
        {
            ext.push((u32::from_be_bytes([x[36], x[37], x[38], x[39]]), &x[40..]));
        }
    }
    let main = main?;
    let mut out = String::from_utf8_lossy(&main[..main.len().min(XMP_LIMIT)]).into_owned();
    ext.sort_by_key(|e| e.0);
    let mut joined = Vec::new();
    for (_, c) in ext {
        if joined.len() + c.len() > XMP_LIMIT {
            break;
        }
        joined.extend_from_slice(c);
    }
    if !joined.is_empty() {
        out.push('\n');
        out.push_str(&String::from_utf8_lossy(&joined));
    }
    Some(out)
}

const XMP_NS: &str = "http://ns.adobe.com/xap/1.0/";
const MWG_RS: &str = "http://www.metadataworkinggroup.com/schemas/regions/";
const MP_RI: &str = "http://ns.microsoft.com/photo/1.2/t/RegionInfo#";
const IPTC_EXT: &str = "http://iptc.org/std/Iptc4xmpExt/2008-02-29/";

/// People named in XMP text (MWG regions, Microsoft regions, IPTC PersonInImage) and its
/// rating. The main packet and the extended one are separate documents: each is parsed on
/// its own. Garbage: (None, None).
pub fn xmp_people(text: &str) -> (Option<Vec<String>>, Option<i32>) {
    let (mut names, mut rating, mut any) = (Vec::<String>::new(), None, false);
    let add = |s: &str, names: &mut Vec<String>| {
        let s: String = s.trim().chars().take(MAX_NAME_CHARS).collect();
        if !s.is_empty() && names.len() < MAX_NAMES && !names.contains(&s) {
            names.push(s);
        }
    };
    for part in xml_docs(text) {
        let opts = roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: 100_000 };
        let Ok(doc) = roxmltree::Document::parse_with_options(part, opts) else { continue };
        any = true;
        for n in doc.descendants().filter(roxmltree::Node::is_element) {
            let tag = (n.tag_name().namespace(), n.tag_name().name());
            for a in n.attributes() {
                match (a.namespace(), a.name()) {
                    (Some(MWG_RS), "Name") | (Some(MP_RI), "PersonDisplayName") => add(a.value(), &mut names),
                    (Some(XMP_NS), "Rating") => rating = rating.or(a.value().trim().parse::<f32>().ok().map(|v| v as i32)),
                    _ => {}
                }
            }
            match tag {
                (Some(MWG_RS), "Name") | (Some(MP_RI), "PersonDisplayName") => add(n.text().unwrap_or_default(), &mut names),
                (Some(XMP_NS), "Rating") => rating = rating.or(n.text().and_then(|t| t.trim().parse::<f32>().ok()).map(|v| v as i32)),
                (Some(IPTC_EXT), "PersonInImage") => {
                    for li in n.descendants().filter(|d| d.tag_name().name() == "li") {
                        add(li.text().unwrap_or_default(), &mut names);
                    }
                }
                _ => {}
            }
        }
    }
    if any { (Some(names), rating) } else { (None, None) }
}

/// Each `<x:xmpmeta>…</x:xmpmeta>` document in the text (else each `<rdf:RDF>` one).
fn xml_docs(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for (open, close) in [("<x:xmpmeta", "</x:xmpmeta>"), ("<rdf:RDF", "</rdf:RDF>")] {
        let mut rest = text;
        while let Some(a) = rest.find(open) {
            let Some(b) = rest[a..].find(close) else { break };
            out.push(&rest[a..a + b + close.len()]);
            rest = &rest[a + b + close.len()..];
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

/// True when a header read holds everything before the picture data: a JPEG whose segment walk
/// reaches the SOS marker inside `b`. Anything else (not a JPEG, cut before SOS) is false, so a
/// read that hit [`HEADER_CAP`] is read again whole (card 319 S1b: late EXIF/XMP never stored as none).
pub fn header_complete(b: &[u8]) -> bool {
    if b.len() < 4 || b[0] != 0xFF || b[1] != 0xD8 {
        return false;
    }
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            return false;
        }
        let m = b[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xDA {
            return true;
        }
        if (0xD0..=0xD9).contains(&m) || m == 0x01 {
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        i += 2 + len;
    }
    false
}
