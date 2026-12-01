//! Card 52 (design A5): the sums behind the editors' two-line header, kept free of egui so they
//! can be tested on their own. The drawing is in `header.rs`.
//!
//! The header has a two-row left block (name + save chip over the menus) and a one-row right
//! block (search, comments, Share, account) with a reserved, space-only gap between them. The
//! right block is placed first at its own width, the gap is kept, and the left block gets the
//! rest: the name truncates (in the middle) and the menus go into "More" before the gap shrinks.

/// The reserved gap between the left and the right block: 32 px at 960 px and wider, 24 below.
pub fn gap(window_width: f32) -> f32 {
    if window_width >= 960.0 { 32.0 } else { 24.0 }
}

/// Share shows the word "Share" beside its icon at 960 px and wider; icon only below.
pub fn share_wide(window_width: f32) -> bool {
    window_width >= 960.0
}

/// The "Search menus" field is a full box above 700 px and a 32 px magnifier at 700 and below.
pub fn search_wide(window_width: f32) -> bool {
    window_width > 700.0
}

/// The smallest room the name keeps before anything else gives way.
pub const NAME_MIN: f32 = 80.0;

/// How many menus fit in `room`, in order, given each title's width. When they do not all fit,
/// room is kept for the "More" button (`more` wide) and the rightmost menus go into it first:
/// menus never reorder. At least one menu always shows.
pub fn menus_fit(widths: &[f32], room: f32, more: f32) -> usize {
    let total: f32 = widths.iter().sum();
    if total <= room {
        return widths.len();
    }
    let mut used = more;
    let mut n = 0;
    for w in widths {
        if used + w > room {
            break;
        }
        used += w;
        n += 1;
    }
    n.max(1).min(widths.len().saturating_sub(1).max(1))
}

/// Shortens `name` in the middle until `fits` accepts it: about two thirds of the head, then
/// "…", then a tail that starts at a word ("Allotment association budget…v3 final draft"), so
/// files that differ only at the end ("v3 final" / "v3 draft") stay told apart. A name that fits
/// comes back unchanged; one that cannot fit even as one letter + "…" gives "…".
pub fn middle_truncate(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(name) {
        return name.to_string();
    }
    let chars: Vec<char> = name.chars().collect();
    // Try ever fewer kept characters; the first (longest) candidate that fits wins.
    for keep in (1..chars.len()).rev() {
        let head_n = ((keep * 2) / 3).max(1);
        let tail_n = keep - head_n;
        let head: String = chars[..head_n].iter().collect::<String>().trim_end().to_string();
        let tail = word_tail(&chars, tail_n);
        let candidate = format!("{head}…{tail}");
        if fits(&candidate) {
            return candidate;
        }
    }
    "…".to_string()
}

/// The last `n` characters, moved forward to the start of a word when one starts within them.
fn word_tail(chars: &[char], n: usize) -> String {
    if n == 0 {
        return String::new();
    }
    let start = chars.len() - n;
    let tail = &chars[start..];
    // Keep a word whole: when the cut lands inside a word, start at the next word instead.
    let inside_word = start > 0 && !chars[start - 1].is_whitespace() && !tail[0].is_whitespace();
    let tail: &[char] = if inside_word {
        match tail.iter().position(|c| c.is_whitespace()) {
            Some(i) if i + 1 < tail.len() => &tail[i + 1..],
            _ => tail,
        }
    } else {
        tail
    };
    tail.iter().collect::<String>().trim_start().to_string()
}

/// Where the header's pieces go, left to right, for a header `width` wide inside a window
/// `window_width` wide: the left block's room (logo excluded), given the right block's width.
pub fn left_room(width: f32, logo: f32, right: f32, window_width: f32) -> f32 {
    (width - logo - right - gap(window_width)).max(NAME_MIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character counts 8 px, like a rough 14 px font.
    fn width(s: &str) -> f32 {
        s.chars().count() as f32 * 8.0
    }

    #[test]
    fn gap_is_32_from_960_and_24_below() {
        for (w, g) in [(1280.0, 32.0), (960.0, 32.0), (959.0, 24.0), (640.0, 24.0), (400.0, 24.0)] {
            assert_eq!(gap(w), g, "window {w}");
        }
        assert!(share_wide(960.0) && !share_wide(959.0));
        assert!(search_wide(701.0) && !search_wide(700.0));
    }

    #[test]
    fn all_menus_show_when_they_fit() {
        let w = [40.0; 8];
        assert_eq!(menus_fit(&w, 320.0, 60.0), 8);
        assert_eq!(menus_fit(&w, 1000.0, 60.0), 8);
    }

    #[test]
    fn menus_overflow_from_the_right_and_leave_room_for_more() {
        let w = [40.0; 8];
        // 300 px: 60 for More leaves 240 = 6 menus.
        assert_eq!(menus_fit(&w, 300.0, 60.0), 6);
        // Always at least one menu, and never all of them when More is needed.
        assert_eq!(menus_fit(&w, 10.0, 60.0), 1);
        assert_eq!(menus_fit(&w, 319.0, 0.0), 7);
    }

    #[test]
    fn short_names_stay_whole() {
        assert_eq!(middle_truncate("Budget", |s| width(s) <= 200.0), "Budget");
    }

    #[test]
    fn long_names_lose_their_middle_and_keep_the_end() {
        let name = "Allotment association budget for the spring season v3 final draft";
        let out = middle_truncate(name, |s| width(s) <= 320.0);
        assert!(width(&out) <= 320.0, "{out}");
        assert!(out.starts_with("Allotment"), "{out}");
        assert!(out.contains('…'), "{out}");
        assert!(out.ends_with("draft"), "{out}");
        // The tail starts at a word, never half way through one.
        let tail = out.split('…').nth(1).unwrap();
        assert!(name.contains(&format!(" {tail}")), "{tail}");
    }

    #[test]
    fn a_150_character_name_fits_any_room() {
        let name = "x".repeat(60) + " " + &"y".repeat(89);
        assert_eq!(name.chars().count(), 150);
        for room in [80.0, 200.0, 600.0] {
            let out = middle_truncate(&name, |s| width(s) <= room);
            assert!(width(&out) <= room, "{room}: {out}");
        }
        assert_eq!(middle_truncate(&name, |s| width(s) <= 4.0), "…");
    }

    #[test]
    fn left_room_keeps_the_gap_and_a_minimum() {
        assert_eq!(left_room(1280.0, 48.0, 400.0, 1280.0), 1280.0 - 48.0 - 400.0 - 32.0);
        assert_eq!(left_room(640.0, 48.0, 200.0, 640.0), 640.0 - 48.0 - 200.0 - 24.0);
        assert_eq!(left_room(300.0, 48.0, 400.0, 300.0), NAME_MIN);
    }
}
