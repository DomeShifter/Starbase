//! Settings > Folders: the plain-word parts of the Drive and Photos folder lists (how a stored
//! path reads, and where a folder picker starts), kept apart from the screen so they can be tested.

use std::collections::BTreeMap;

/// A stored folder path in words: "Starbase Drive › Pictures", or the assigned folder's own path.
/// The name of your own space in paths and the folder picker (one place, so a rename reaches all).
pub const MY_SPACE: &str = "Starbase Drive";

pub fn show_path(username: &str, path: &str) -> String {
    let words = |p: &str| p.replace('/', " › ");
    // An assigned folder reads by its own name: "<user>/starbase-mounts/Media/Images" is "Media › Images".
    if let Some(inside) =
        path.strip_prefix(username).and_then(|r| r.strip_prefix("/starbase-mounts/")).filter(|r| !username.is_empty() && !r.is_empty())
    {
        return words(inside.trim_end_matches('/'));
    }
    match path.strip_prefix(username) {
        Some("") => MY_SPACE.to_string(),
        Some(rest) if !username.is_empty() && rest.starts_with('/') => format!("{MY_SPACE}{}", words(rest)),
        _ => words(path),
    }
}

/// Which place a stored path lives in ("" = your own Starbase Drive, otherwise an assigned folder's
/// id) and the rest of the path below that place. The longest assigned folder wins.
pub fn split_root(username: &str, mounts: &BTreeMap<String, String>, path: &str) -> (String, String) {
    let below = |root: &str| -> Option<String> {
        if path == root { Some(String::new()) } else { path.strip_prefix(root).and_then(|r| r.strip_prefix('/')).map(str::to_string) }
    };
    let mut best: Option<(usize, String, String)> = None;
    let mut consider = |id: &str, root: &str| {
        if let Some(rest) = below(root)
            && best.as_ref().is_none_or(|(len, _, _)| root.len() > *len)
        {
            best = Some((root.len(), id.to_string(), rest));
        }
    };
    if !username.is_empty() {
        consider("", username);
    }
    for (id, root) in mounts {
        consider(id, root);
    }
    best.map_or_else(|| (String::new(), String::new()), |(_, id, rest)| (id, rest))
}

/// The stored path for a folder picked in a place.
pub fn join_root(username: &str, mounts: &BTreeMap<String, String>, root: &str, below: &str) -> Option<String> {
    let base = if root.is_empty() { username.to_string() } else { mounts.get(root)?.clone() };
    Some(if below.is_empty() { base } else { format!("{base}/{below}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mounts() -> BTreeMap<String, String> {
        BTreeMap::from([("m1".to_string(), "shared/Family".to_string())])
    }

    #[test]
    fn paths_read_in_words() {
        assert_eq!(show_path("ada", "ada"), "Starbase Drive");
        assert_eq!(show_path("ada", "ada/Pics/2024"), "Starbase Drive › Pics › 2024");
        assert_eq!(show_path("ada", "ada/starbase-mounts/Media/Images/Avatars"), "Media › Images › Avatars");
        assert_eq!(show_path("ada", "ada/starbase-mounts/Media"), "Media");
        assert!(!show_path("ada", "ada/starbase-mounts/Study/").contains("starbase-mounts"));
        assert_eq!(show_path("ada", "shared/Family"), "shared › Family");
        assert_eq!(show_path("ada", "adam/Pics"), "adam › Pics");
    }

    #[test]
    fn the_picker_starts_where_the_folder_is() {
        let m = mounts();
        assert_eq!(split_root("ada", &m, "ada/Pics"), (String::new(), "Pics".to_string()));
        assert_eq!(split_root("ada", &m, "ada"), (String::new(), String::new()));
        assert_eq!(split_root("ada", &m, "shared/Family/2024"), ("m1".to_string(), "2024".to_string()));
        assert_eq!(split_root("ada", &m, "shared/Family"), ("m1".to_string(), String::new()));
        assert_eq!(split_root("ada", &m, "adam/Pics"), (String::new(), String::new()));
    }

    #[test]
    fn a_picked_folder_joins_back_to_its_path() {
        let m = mounts();
        assert_eq!(join_root("ada", &m, "", "Pics").as_deref(), Some("ada/Pics"));
        assert_eq!(join_root("ada", &m, "", "").as_deref(), Some("ada"));
        assert_eq!(join_root("ada", &m, "m1", "2024").as_deref(), Some("shared/Family/2024"));
        assert_eq!(join_root("ada", &m, "gone", "x"), None);
    }
}
