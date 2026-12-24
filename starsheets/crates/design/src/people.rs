//! One colour per person, in every app (card "Shared: one colour per person everywhere").
//!
//! Avatars, live cursors, presence dots, comment avatars and version-history author dots all take
//! their colour from [`PALETTE`]: an account's saved colour when the app has it ([`fill`]), or
//! [`person_colour`] of their USERNAME. The server gives a new account `person_colour(username)`, and
//! comments and version history record the username ([`author_parts`]), so a rename never changes
//! a person's colour. Only a guest with no account is hashed by the name it gives.
//!
//! The initials are drawn in white in light and dark looks alike, so every palette colour must give
//! white text at least 4.5:1 (WCAG AA): the test below checks it. No blues: blue is your own selection.
//! The design-blocks check fails a new hand-made palette in app or server code.

use crate::Hex;

/// The people palette. Two colours of the old server list were darkened for 4.5:1 with white
/// (orange 0xE37400 -> 0xB45309, pink 0xE52592 -> 0xC2185B); saved accounts with the old ones are
/// shown in the new shade ([`fill`]).
pub const PALETTE: [Hex; 8] = [0xD93025, 0x188038, 0xB45309, 0x9334E6, 0x007B83, 0xC2185B, 0xB06000, 0x5F6368];

/// The colour of the initials on a person's colour.
pub const INITIALS: Hex = 0xFFFFFF;

/// Old saved colours and the palette colour that replaces them.
const RENAMED: [(Hex, Hex); 2] = [(0xE37400, 0xB45309), (0xE52592, 0xC2185B)];

/// The same palette colour for the same user id or name, every time, in every app.
pub fn person_colour(key: &str) -> Hex {
    let h = key.trim().bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    PALETTE[h as usize % PALETTE.len()]
}

/// `#RRGGBB`, the way accounts store a colour.
pub fn css(hex: Hex) -> String {
    format!("#{hex:06X}")
}

/// `#RRGGBB` (or `RRGGBB`) to a colour; None when it isn't one.
pub fn parse(c: &str) -> Option<Hex> {
    let s = c.trim().trim_start_matches('#');
    if s.len() == 6 { Hex::from_str_radix(s, 16).ok() } else { None }
}

/// A person's colour: their saved one (`saved`, `#RRGGBB`) when it is valid, an old palette colour
/// moved to its readable shade, else [`person_colour`] of `key` (username or name).
pub fn fill(saved: &str, key: &str) -> Hex {
    match parse(saved) {
        Some(h) => RENAMED.iter().find(|r| r.0 == h).map_or(h, |r| r.1),
        None => person_colour(key),
    }
}

/// A recorded author split into `(display name, username)`. Comments are signed
/// "Ann Lee (ann)" (the server's form, so nobody can sign as someone else's display name);
/// version history records the bare username. A name without "(username)" gives `None`.
pub fn author_parts(author: &str) -> (&str, Option<&str>) {
    let a = author.trim();
    if let Some(open) = a.strip_suffix(')').and_then(|r| r.rfind(" (")) {
        let user = &a[open + 2..a.len() - 1];
        if !user.is_empty() && !user.contains([' ', '(', ')']) {
            return (a[..open].trim_end(), Some(user));
        }
    }
    (a, None)
}

/// The words shown when the pointer rests on a person's name, in every list of people.
pub fn user_hint(username: &str) -> String {
    format!("user: {username}")
}

/// The name as "the same name" compares it (James, 24 Dec 2026: the same person must never look
/// like two, nor two like one): invisible characters and the zero-width joiner dropped, every run
/// of white space (no-break space included) one space, trimmed, lower case.
pub fn fold(name: &str) -> String {
    let kept: String = name.chars().filter(|&c| !crate::settings::invisible(c) && c != '\u{200D}').collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Who needs "(username)" behind the name in a list: the display names that more than one person
/// has, and a name that is somebody else's username (James, 24 Dec 2026).
#[derive(Clone, Debug, Default)]
pub struct SameNames {
    /// Folded names that two people have.
    twice: std::collections::HashSet<String>,
    /// Folded usernames.
    users: std::collections::HashSet<String>,
}

impl SameNames {
    /// `people`: everybody in the list as `(shown name, username)`, one entry per person.
    pub fn of_people<'a>(people: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let (mut seen, mut twice, mut users) = (std::collections::HashSet::new(), std::collections::HashSet::new(), std::collections::HashSet::new());
        for (name, username) in people {
            let n = fold(name);
            if !seen.insert(n.clone()) {
                twice.insert(n);
            }
            users.insert(fold(username));
        }
        SameNames { twice, users }
    }

    /// Whether `username` stands beside `name`: somebody else has the same name or has it as their
    /// username, or `query` (what is typed in the list's search) found the person by username only.
    /// Never when the name is empty: the username is then shown as the name.
    pub fn username_shown(&self, name: &str, username: &str, query: &str) -> bool {
        let (n, q) = (fold(name), fold(query));
        if n.is_empty() {
            return false;
        }
        self.twice.contains(&n)
            || (self.users.contains(&n) && fold(username) != n)
            || (!q.is_empty() && !n.contains(&q) && fold(username).contains(&q))
    }
}

/// The first letter or digit of a name, upper case ("?" when there is none).
pub fn initial(name: &str) -> String {
    name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into())
}

/// WCAG contrast ratio between two colours (1.0 to 21.0).
pub fn contrast(a: Hex, b: Hex) -> f32 {
    fn lum(h: Hex) -> f32 {
        let c = crate::parts(h).map(|v| {
            let x = f32::from(v) / 255.0;
            if x <= 0.039_28 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        });
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_id_same_colour() {
        for k in ["ada", "Ada Lovelace", "Guest 3", "", "bob"] {
            assert_eq!(person_colour(k), person_colour(k));
            assert!(PALETTE.contains(&person_colour(k)));
        }
        assert_eq!(person_colour(" ada "), person_colour("ada"));
        assert_eq!(author_parts("Ann Lee (ann)"), ("Ann Lee", Some("ann")));
        assert_eq!(author_parts("ann"), ("ann", None));
        assert_eq!(author_parts("Ann (the boss)"), ("Ann (the boss)", None), "a name with brackets is no username");
        assert_eq!(author_parts("()"), ("()", None));
    }

    #[test]
    fn username_only_for_a_shared_name_or_a_username_search() {
        let same = SameNames::of_people([("James", "james"), ("james ", "james2"), ("Claude", "claude"), ("Ann", "zed9")]);
        assert!(same.username_shown("James", "james", "") && same.username_shown("james", "james2", ""));
        assert!(!same.username_shown("Claude", "claude", "") && !same.username_shown("Claude", "claude", "clau"));
        assert!(same.username_shown("Ann", "zed9", "zed"), "found by username: say so");
        assert!(!same.username_shown("Ann", "zed9", "an"));
        assert!(!same.username_shown("", "james", "jam"), "no name: the username is the name already");
        assert_eq!(user_hint("ann"), "user: ann");
    }

    #[test]
    fn names_that_only_look_the_same_are_the_same_name() {
        for (a, b) in [
            ("James", "James\u{200B}"),
            ("Ann Lee", "Ann  Lee"),
            ("Ann Lee", "Ann\u{00A0}Lee"),
            ("Ann Lee", " ANN\u{200E} lee "),
            ("Zoe", "Zo\u{2060}e"),
        ] {
            assert_eq!(fold(a), fold(b), "{a:?} and {b:?}");
            let same = SameNames::of_people([(a, "u1"), (b, "u2")]);
            assert!(same.username_shown(a, "u1", "") && same.username_shown(b, "u2", ""), "{a:?} and {b:?} need their usernames");
        }
        assert_eq!(fold("Anna"), "anna");
        assert_ne!(fold("Ann Lee"), fold("AnnLee"), "a space still separates");
        assert_eq!(fold("Ann\u{200D}"), fold("Ann"), "the joiner is dropped too");
    }

    #[test]
    fn a_name_that_is_anothers_username_is_taken() {
        let same = SameNames::of_people([("ann", "eve"), ("Ann Lee", "ann"), ("Claude", "claude")]);
        assert!(same.username_shown("ann", "eve", ""), "'ann' is the username of somebody else");
        assert!(!same.username_shown("Ann Lee", "ann", ""));
        assert!(!same.username_shown("Claude", "claude", ""), "a name equal to one's own username is not taken");
        let same = SameNames::of_people([("ANN ", "eve"), ("Bob", "ann")]);
        assert!(same.username_shown("ANN ", "eve", ""), "folded: case and spaces");
    }

    #[test]
    fn initials_readable_on_every_colour() {
        for c in PALETTE {
            assert!(contrast(c, INITIALS) >= 4.5, "{c:06X}: {:.2}", contrast(c, INITIALS));
        }
        for (_, new) in RENAMED {
            assert!(PALETTE.contains(&new));
        }
    }

    #[test]
    fn saved_colour_wins_and_old_shades_move() {
        assert_eq!(fill("#188038", "x"), 0x188038);
        assert_eq!(fill("#E37400", "x"), 0xB45309);
        assert_eq!(fill("", "ada"), person_colour("ada"));
        assert_eq!(fill("nonsense", "ada"), person_colour("ada"));
        assert_eq!(css(0x007B83), "#007B83");
        assert_eq!(initial(" ada"), "A");
        assert_eq!(initial("--"), "?");
    }
}
