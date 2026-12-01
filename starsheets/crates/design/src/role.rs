//! What someone may do with a file, folder or album: the one place every Starbase app (Sheets,
//! Docs, Slides, Photos, Notes, Kanban) turns the server's role word into yes/no answers.
//! Before this each app compared role strings its own way ("view", "edit", "viewer", "manager"…);
//! `scripts/check-role-strings.sh` (CI) now fails on a new hand-rolled comparison outside this file.
//!
//! No egui here, so the server could use it too; the server still keeps its own ordered
//! `sharing::Role` (with `None`), which decides access, and sends one of the words below.

/// Someone's access, weakest first (so `>=` reads "at least").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Can look, not change.
    #[default]
    Viewer,
    /// Can look and comment (Docs); everywhere else the same as a viewer.
    Commenter,
    /// Can change, rename, bin and restore older versions.
    Editor,
    /// Can do everything, including sharing. An album "manager" is an owner here.
    Owner,
}

impl Role {
    /// The server's word for a role, in either spelling (files say "view"/"edit"/"owner",
    /// albums say "viewer"/"editor"/"manager"). `None` for anything else.
    pub fn parse(word: &str) -> Option<Role> {
        Some(match word {
            "view" | "viewer" => Role::Viewer,
            "comment" | "commenter" => Role::Commenter,
            "edit" | "editor" => Role::Editor,
            "owner" | "manager" => Role::Owner,
            _ => return None,
        })
    }

    /// A role from a file or folder listing: the server leaves the word out for your own items,
    /// so a missing or unknown word means owner (the server still checks every change).
    pub fn of_item(word: &str) -> Role {
        Role::parse(word).unwrap_or(Role::Owner)
    }

    /// A role from a share or album reply: a missing or unknown word means viewer.
    pub fn or_viewer(word: Option<&str>) -> Role {
        word.and_then(Role::parse).unwrap_or(Role::Viewer)
    }

    /// The file-sharing word the server uses ("view", "comment", "edit", "owner").
    pub fn word(self) -> &'static str {
        match self {
            Role::Viewer => "view",
            Role::Commenter => "comment",
            Role::Editor => "edit",
            Role::Owner => "owner",
        }
    }

    pub fn can_edit(self) -> bool {
        self >= Role::Editor
    }
    pub fn can_comment(self) -> bool {
        self >= Role::Commenter
    }
    pub fn can_share(self) -> bool {
        self == Role::Owner
    }
    /// Bring back an older version.
    pub fn can_restore(self) -> bool {
        self.can_edit()
    }
    pub fn can_rename(self) -> bool {
        self.can_edit()
    }
    /// Move to the bin.
    pub fn can_bin(self) -> bool {
        self.can_edit()
    }
    pub fn is_owner(self) -> bool {
        self == Role::Owner
    }
}

#[cfg(test)]
mod tests {
    use super::Role::{self, *};

    const ALL: [Role; 4] = [Viewer, Commenter, Editor, Owner];

    fn row(r: Role) -> [bool; 7] {
        [r.can_edit(), r.can_comment(), r.can_share(), r.can_restore(), r.can_rename(), r.can_bin(), r.is_owner()]
    }

    #[test]
    fn every_method_for_every_role() {
        assert_eq!(row(Viewer), [false; 7]);
        assert_eq!(row(Commenter), [false, true, false, false, false, false, false]);
        assert_eq!(row(Editor), [true, true, false, true, true, true, false]);
        assert_eq!(row(Owner), [true; 7]);
    }

    #[test]
    fn both_spellings_parse() {
        for (w, r) in [
            ("view", Viewer),
            ("viewer", Viewer),
            ("comment", Commenter),
            ("commenter", Commenter),
            ("edit", Editor),
            ("editor", Editor),
            ("owner", Owner),
            ("manager", Owner),
        ] {
            assert_eq!(Role::parse(w), Some(r), "{w}");
        }
        assert_eq!(Role::parse(""), None);
        assert_eq!(Role::parse("remove"), None);
    }

    #[test]
    fn defaults_and_words_round_trip() {
        assert_eq!(Role::of_item(""), Owner, "own items carry no role word");
        assert_eq!(Role::of_item("view"), Viewer);
        assert_eq!(Role::or_viewer(None), Viewer);
        assert_eq!(Role::or_viewer(Some("odd")), Viewer);
        assert_eq!(Role::or_viewer(Some("manager")), Owner);
        for r in ALL {
            assert_eq!(Role::parse(r.word()), Some(r));
        }
        assert!(Viewer < Commenter && Commenter < Editor && Editor < Owner);
    }
}
