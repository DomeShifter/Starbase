//! Date taken, place and camera from a picture's XMP sidecar (card 260, slice 1). The sidecar
//! wins over the picture's own EXIF, field by field: a sidecar that only sets a place keeps the
//! file's date. Read are what Starbase's details writer writes (and what Lightroom, darktable and
//! digiKam write): `exif:DateTimeOriginal` (with its zone when known), else
//! `photoshop:DateCreated`, else `exif:DateTimeDigitized` (never a saved/modified date);
//! `exif:GPSLatitude`/`GPSLongitude` ("51,30.5N", "51,30,15N" or decimal degrees) and
//! `exif:GPSAltitude` (a rational, below sea level when `exif:GPSAltitudeRef` is 1);
//! `tiff:Make`/`tiff:Model`. A sidecar that can't be read gives nothing (the file's own values
//! stand).

use super::decode::Meta;
use serde::{Deserialize, Serialize};

const EXIF: &str = "http://ns.adobe.com/exif/1.0/";
const TIFF: &str = "http://ns.adobe.com/tiff/1.0/";
const PHOTOSHOP: &str = "http://ns.adobe.com/photoshop/1.0/";

/// What a sidecar says about when, where and with what a picture was taken.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Over {
    /// `YYYY-MM-DDTHH:MM:SS[+HH:MM]`, as in [`Meta::taken`].
    pub taken: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub alt: Option<f64>,
    pub make: Option<String>,
    pub model: Option<String>,
}

impl Over {
    pub fn is_empty(&self) -> bool {
        *self == Over::default()
    }

    /// The picture's own `meta` with these values first. A place travels whole: the sidecar's
    /// latitude and longitude replace the file's together, its altitude only with them; the
    /// camera's make and model likewise.
    pub fn apply(&self, meta: &Meta) -> Meta {
        let mut m = meta.clone();
        if self.taken.is_some() {
            m.taken = self.taken.clone();
        }
        if let (Some(lat), Some(lon)) = (self.lat, self.lon) {
            (m.lat, m.lon, m.alt) = (Some(lat), Some(lon), self.alt);
        }
        if self.make.is_some() || self.model.is_some() {
            (m.make, m.model) = (self.make.clone(), self.model.clone());
        }
        m
    }
}

/// The date, place and camera in sidecar `bytes` (nothing when it isn't readable).
pub fn read(bytes: &[u8]) -> Over {
    let Ok(values) = super::sidecar::simple_values(bytes) else { return Over::default() };
    let get = |ns: &str, name: &str| values.iter().find(|v| v.0 == ns && v.1 == name).map(|v| v.2.trim().to_string()).filter(|v| !v.is_empty());
    let taken = [(EXIF, "DateTimeOriginal"), (PHOTOSHOP, "DateCreated"), (EXIF, "DateTimeDigitized")]
        .iter()
        .find_map(|(ns, n)| get(ns, n).and_then(|v| date(&v)));
    let lat = get(EXIF, "GPSLatitude").and_then(|v| coord(&v, 'N', 'S')).filter(|v| v.abs() <= 90.0);
    let lon = get(EXIF, "GPSLongitude").and_then(|v| coord(&v, 'E', 'W')).filter(|v| v.abs() <= 180.0);
    let (lat, lon) = if lat.is_some() && lon.is_some() { (lat, lon) } else { (None, None) };
    let below = get(EXIF, "GPSAltitudeRef").is_some_and(|r| r == "1");
    let alt = lat.and(get(EXIF, "GPSAltitude")).and_then(|v| number(&v)).map(|a| if below { -a } else { a });
    let text = |v: Option<String>| v.map(|s| s.chars().take(120).collect::<String>());
    Over { taken, lat, lon, alt, make: text(get(TIFF, "Make")), model: text(get(TIFF, "Model")) }
}

/// An XMP date (`2024-07-14T19:05:33.12+01:00`, `…Z`, `2024-07-14T19:05`, `2024:07:14 19:05:33`)
/// as `YYYY-MM-DDTHH:MM:SS[+HH:MM]`. A date without a time isn't a moment: None.
pub fn date(v: &str) -> Option<String> {
    let b = v.as_bytes();
    if b.len() < 16 || !b.is_ascii() {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && digits(5..7) && digits(8..10) && digits(11..13) && digits(14..16)) || !matches!(b[10], b'T' | b' ') {
        return None;
    }
    let (y, mo, d, h, mi) = (&v[0..4], &v[5..7], &v[8..10], &v[11..13], &v[14..16]);
    let mut rest = &v[16..];
    let mut s = "00";
    if let Some(r) = rest.strip_prefix(':') {
        if r.len() < 2 || !r.as_bytes()[..2].iter().all(u8::is_ascii_digit) {
            return None;
        }
        s = &r[..2];
        rest = &r[2..];
        if let Some(r) = rest.strip_prefix('.') {
            rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
        }
    }
    let n = |t: &str| t.parse::<u32>().unwrap_or(99);
    if !(1..=12).contains(&n(mo)) || !(1..=31).contains(&n(d)) || n(h) > 23 || n(mi) > 59 || n(s) > 60 || n(y) == 0 {
        return None;
    }
    let zone = match rest {
        "" => String::new(),
        "Z" => "+00:00".into(),
        z if z.len() == 6 && matches!(&z[..1], "+" | "-") && &z[3..4] == ":" && z[1..3].bytes().chain(z[4..].bytes()).all(|c| c.is_ascii_digit()) => {
            z.into()
        }
        _ => return None,
    };
    Some(format!("{y}-{mo}-{d}T{h}:{mi}:{s}{zone}"))
}

/// An XMP GPS coordinate: "DDD,MM.mmK", "DDD,MM,SSK" (K = `pos` or `neg`), or decimal degrees.
fn coord(v: &str, pos: char, neg: char) -> Option<f64> {
    let last = v.chars().last()?.to_ascii_uppercase();
    let (body, sign) = if last == pos {
        (&v[..v.len() - 1], 1.0)
    } else if last == neg {
        (&v[..v.len() - 1], -1.0)
    } else {
        return v.parse::<f64>().ok().filter(|x| x.is_finite());
    };
    let parts: Vec<f64> = body.split(',').map(|p| p.trim().parse::<f64>()).collect::<Result<_, _>>().ok()?;
    let deg = match parts[..] {
        [d] => d,
        [d, m] => d + m / 60.0,
        [d, m, s] => d + m / 60.0 + s / 3600.0,
        _ => return None,
    };
    (deg.is_finite() && parts.iter().all(|p| *p >= 0.0)).then_some(sign * deg)
}

/// An XMP rational ("1234/10") or decimal number.
fn number(v: &str) -> Option<f64> {
    let x = match v.split_once('/') {
        Some((a, b)) => a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok().filter(|b| *b != 0.0)?,
        None => v.parse::<f64>().ok()?,
    };
    x.is_finite().then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xmp(attrs: &str) -> Vec<u8> {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="{EXIF}" xmlns:tiff="{TIFF}" xmlns:photoshop="{PHOTOSHOP}" {attrs}/></rdf:RDF></x:xmpmeta>"#
        )
        .into_bytes()
    }

    #[test]
    fn reads_what_the_details_writer_writes() {
        let o = read(&xmp(
            r#"exif:DateTimeOriginal="2019-08-03T14:22:05+02:00" exif:GPSLatitude="48,51.5N" exif:GPSLongitude="2,21,0W" exif:GPSAltitude="355/10" tiff:Make="Canon" tiff:Model="EOS 5D""#,
        ));
        assert_eq!(o.taken.as_deref(), Some("2019-08-03T14:22:05+02:00"));
        assert!((o.lat.unwrap() - 48.858333).abs() < 1e-5);
        assert!((o.lon.unwrap() + 2.35).abs() < 1e-9);
        assert_eq!(o.alt, Some(35.5));
        assert_eq!((o.make.as_deref(), o.model.as_deref()), (Some("Canon"), Some("EOS 5D")));
    }

    #[test]
    fn element_form_and_other_date_fields() {
        let b = format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:photoshop="{PHOTOSHOP}" xmlns:exif="{EXIF}"><photoshop:DateCreated>2001-02-03T04:05:06.789Z</photoshop:DateCreated><exif:GPSLatitude>-33.5</exif:GPSLatitude><exif:GPSLongitude>151.25</exif:GPSLongitude><exif:GPSAltitude>10</exif:GPSAltitude><exif:GPSAltitudeRef>1</exif:GPSAltitudeRef></rdf:Description></rdf:RDF>"#
        );
        let o = read(b.as_bytes());
        assert_eq!(o.taken.as_deref(), Some("2001-02-03T04:05:06+00:00"));
        assert_eq!((o.lat, o.lon, o.alt), (Some(-33.5), Some(151.25), Some(-10.0)));
    }

    #[test]
    fn broken_or_odd_values_give_nothing() {
        assert!(read(b"<x:xmpmeta not xml").is_empty());
        assert!(read(b"").is_empty());
        let o = read(&xmp(r#"exif:DateTimeOriginal="2019-08-03" exif:GPSLatitude="95,0N" exif:GPSLongitude="2,0E""#));
        assert!(o.is_empty(), "a date without a time, a latitude past the pole (and so no place): {o:?}");
        assert_eq!(date("2019-13-01T00:00:00"), None);
        assert_eq!(date("2019:08:03 14:22:05"), Some("2019-08-03T14:22:05".into()));
        assert_eq!(date("2019-08-03T14:22"), Some("2019-08-03T14:22:00".into()));
        assert_eq!(date("2019-08-03T14:22:05+0200"), None);
    }

    #[test]
    fn the_sidecar_wins_field_by_field() {
        let file = Meta {
            taken: Some("2020-01-01T00:00:00".into()),
            make: Some("Sony".into()),
            lat: Some(1.0),
            lon: Some(2.0),
            alt: Some(3.0),
            ..Meta::default()
        };
        let only_place = Over { lat: Some(10.0), lon: Some(20.0), ..Over::default() };
        let m = only_place.apply(&file);
        assert_eq!((m.taken.as_deref(), m.make.as_deref()), (Some("2020-01-01T00:00:00"), Some("Sony")));
        assert_eq!((m.lat, m.lon, m.alt), (Some(10.0), Some(20.0), None), "the place travels whole, the file's altitude doesn't stay");
        let m = Over { taken: Some("1999-12-31T23:59:59+01:00".into()), ..Over::default() }.apply(&file);
        assert_eq!(m.taken.as_deref(), Some("1999-12-31T23:59:59+01:00"));
        assert_eq!(m.lat, Some(1.0));
    }
}
