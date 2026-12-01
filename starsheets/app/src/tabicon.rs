//! The browser tab's icon for each app (Drive, Photos, Kanban, Notes, an open sheet).
//!
//! The page switches its `<link rel="icon">` hrefs at run time (web.rs `set_tab_title`). Browsers
//! keep favicons in their own cache, keyed by the icon URL, and do not always check it again when the
//! server says the file changed: after the space-card redesign the Photos tab kept the old icon. So
//! every href carries `?v=<hash of the file's bytes>`, computed at compile time: a changed icon file
//! is a new URL, and the browser has to fetch it. One way for every app that lives in this page.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

/// FNV-1a (64-bit) of `b`, at compile time: only used to make the icon URL change with its file.
const fn fnv(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < b.len() {
        h ^= b[i] as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    h
}

/// (icon name, svg hash, ico hash). Every icon the tab can show; the files sit in `app/` and are
/// copied next to index.html by Trunk (index.html `copy-file` lines).
pub const ICONS: [(&str, u64, u64); 5] = [
    ("favicon", fnv(include_bytes!("../favicon.svg")), fnv(include_bytes!("../favicon.ico"))),
    ("stardrive", fnv(include_bytes!("../stardrive.svg")), fnv(include_bytes!("../stardrive.ico"))),
    ("starphotos", fnv(include_bytes!("../starphotos.svg")), fnv(include_bytes!("../starphotos.ico"))),
    ("starkanban", fnv(include_bytes!("../starkanban.svg")), fnv(include_bytes!("../starkanban.ico"))),
    ("starnotes", fnv(include_bytes!("../starnotes.svg")), fnv(include_bytes!("../starnotes.ico"))),
];

/// Which icon the tab shows: the sheet icon for an open file, else the home screen app's own.
pub fn tab_icon(file_open: bool, photos: bool, kanban: bool, notes: bool) -> &'static str {
    if file_open {
        "favicon"
    } else if photos {
        "starphotos"
    } else if kanban {
        "starkanban"
    } else if notes {
        "starnotes"
    } else {
        "stardrive"
    }
}

/// The versioned href for `icon` (a name from [`ICONS`]) with extension `ext` ("svg" or "ico").
pub fn href(icon: &str, ext: &str) -> String {
    let (_, svg, ico) = ICONS.iter().find(|(n, _, _)| *n == icon).copied().unwrap_or(ICONS[0]);
    let v = if ext == "ico" { ico } else { svg };
    format!("{icon}.{ext}?v={:08x}", (v >> 32) as u32 ^ v as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/");

    #[test]
    fn each_app_gets_its_own_icon() {
        assert_eq!(tab_icon(false, true, false, false), "starphotos");
        assert_eq!(tab_icon(false, false, true, false), "starkanban");
        assert_eq!(tab_icon(false, false, false, true), "starnotes");
        assert_eq!(tab_icon(false, false, false, false), "stardrive");
        assert_eq!(tab_icon(true, true, false, false), "favicon");
    }

    /// Each app serves its current icon: the href's version is the hash of the file on disk now,
    /// so an edited icon is a new URL; and index.html copies every icon into the served folder.
    #[test]
    fn hrefs_carry_the_current_file_hash_and_every_icon_is_served() {
        let html = std::fs::read_to_string(format!("{APP}index.html")).unwrap();
        for (name, _, _) in ICONS {
            for ext in ["svg", "ico"] {
                let bytes = std::fs::read(format!("{APP}{name}.{ext}")).unwrap();
                let v = fnv(&bytes);
                assert_eq!(href(name, ext), format!("{name}.{ext}?v={:08x}", (v >> 32) as u32 ^ v as u32));
                assert!(html.contains(&format!("rel=\"copy-file\" href=\"{name}.{ext}\"")), "{name}.{ext} is not copied by index.html");
            }
        }
        assert_ne!(href("starphotos", "svg"), href("stardrive", "svg"), "Photos and Drive have different icons");
    }
}
