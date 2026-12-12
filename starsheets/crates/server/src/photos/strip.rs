//! A copy of a picture without where it was taken, for people who aren't its owner (a share link,
//! a download by someone it's shared with). Nothing is re-encoded: the pixels are the original's
//! bytes. A JPEG keeps only its drawing segments (tables, frame, scans, JFIF, Adobe, ICC); its EXIF is rebuilt from the same allow-list the export
//! uses (camera, date, exposure; orientation as stored), and XMP and Photoshop blocks are left out.
//! Both are copied through an allow-list (only what draws the picture), and everything after the end
//! of the picture is dropped. A PNG loses its EXIF, text (where XMP lives) and unknown chunks.

use super::export;

/// Most bytes looked at; a bigger file is not copied here (the caller sends nothing).
pub const MAX: u64 = super::MAX_FILE;

/// `bytes` without location data, for a JPEG or PNG; None for anything else or a broken file.
pub fn without_location(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        jpeg(bytes)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(bytes)
    } else {
        None
    }
}

fn jpeg(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![0xFF, 0xD8];
    let mut at = 2;
    loop {
        if *b.get(at)? != 0xFF {
            return None;
        }
        let m = *b.get(at + 1)?;
        if m == 0xFF {
            at += 1; // fill byte
            continue;
        }
        if m == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            break; // end of the picture: whatever follows (a motion-photo video, ...) is dropped
        }
        if m == 0x01 || (0xD0..=0xD7).contains(&m) {
            at += 2;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([*b.get(at + 2)?, *b.get(at + 3)?]));
        let end = at + 2 + len;
        if len < 2 || end > b.len() {
            return None;
        }
        if keep_segment(m, &b[at + 4..end]) {
            out.extend_from_slice(&b[at..end]);
        }
        at = end;
        if m == 0xDA {
            // The scan's entropy-coded data runs to the next real marker (not a stuffed 0xFF00 or a restart).
            let from = at;
            loop {
                let i = b[at..].iter().position(|&x| x == 0xFF)? + at;
                let n = *b.get(i + 1)?;
                if n == 0 || (0xD0..=0xD7).contains(&n) {
                    at = i + 2;
                } else {
                    at = i;
                    break;
                }
            }
            out.extend_from_slice(&b[from..at]);
        }
    }
    let o = crate::photos::decode::exif_meta(b).orientation;
    Some(match export::exif_block_turned(b, false, o) {
        Some(tiff) => export::with_exif(out, &tiff),
        None => out,
    })
}

/// What a JPEG needs to be shown, and nothing else (an allow-list: unknown segments go): the
/// tables, frame and scan headers, restart interval, JFIF (APP0), Adobe colour transform (APP14)
/// and an ICC colour profile (APP2 that says so; MPF and other APP2 payloads are dropped).
fn keep_segment(m: u8, body: &[u8]) -> bool {
    match m {
        0xDB | 0xC4 | 0xCC | 0xDD | 0xDA | 0xDC => true, // DQT DHT DAC DRI SOS DNL
        0xC0..=0xCF => true,                             // SOF (DHT/DAC matched above)
        0xE0 => body.starts_with(b"JFIF\0"),
        0xEE => body.starts_with(b"Adobe"),
        0xE2 => body.starts_with(b"ICC_PROFILE\0"),
        _ => false,
    }
}

fn png(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = b[..8].to_vec();
    let mut at = 8;
    while at < b.len() {
        let len = u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize;
        let end = at.checked_add(12)?.checked_add(len)?;
        if end > b.len() {
            return None;
        }
        let kind = &b[at + 4..at + 8];
        // Allow-list: what draws the picture (and its colours); text, EXIF, time and unknown chunks go.
        if matches!(
            kind,
            b"IHDR"
                | b"PLTE"
                | b"IDAT"
                | b"IEND"
                | b"tRNS"
                | b"gAMA"
                | b"cHRM"
                | b"sRGB"
                | b"iCCP"
                | b"sBIT"
                | b"bKGD"
                | b"pHYs"
                | b"cICP"
                | b"acTL"
                | b"fcTL"
                | b"fdAT"
        ) {
            out.extend_from_slice(&b[at..end]);
        }
        at = end;
        if kind == b"IEND" {
            break; // anything after the end of the picture is dropped
        }
    }
    Some(out)
}
