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
    /// THE one place a role word from the server becomes a role (card 347 slice 2): no word at
    /// all (or an empty one) is `missing`, which the caller names because it differs by reply;
    /// a word this build does not know is a viewer, never more (fail closed). Everything below
    /// goes through here, so a mistake can only be made once.
    pub fn read(word: Option<&str>, missing: Role) -> Role {
        match word {
            None | Some("") => missing,
            Some(w) => Role::parse(w).unwrap_or(Role::Viewer),
        }
    }

    /// A role in a file or folder listing or a file's sharing reply (`you`): the server leaves
    /// the word out for your own items, so no word means owner (the server still checks every
    /// change); an unknown word is a viewer.
    pub fn from_you(word: Option<&str>) -> Role {
        Role::read(word, Role::Owner)
    }

    /// A role from a share or album reply: a missing or unknown word means viewer.
    pub fn or_viewer(word: Option<&str>) -> Role {
        Role::read(word, Role::Viewer)
    }

    /// The name a shared drive gives this role (card 303): Manager, Editor or Viewer.
    pub fn drive_label(self) -> &'static str {
        match self {
            Role::Owner => "Manager",
            Role::Editor => "Editor",
            Role::Commenter => "Commenter",
            Role::Viewer => "Viewer",
        }
    }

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

/// The words that say a file is read-only for this person: "View only", and inside a shared
/// drive why ("View only: you are a Viewer in Team"). A role that may edit gets no such text.
pub fn view_only_text(role: Role, drive: Option<&str>) -> String {
    match drive.filter(|d| !d.is_empty()) {
        Some(d) if !role.can_edit() => format!("View only: you are a {} in {d}", role.drive_label()),
        _ => "View only".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::Role::{self, *};
    use super::view_only_text;

    #[test]
    fn from_you_fails_closed() {
        assert_eq!(Role::from_you(None), Owner);
        assert_eq!(Role::from_you(Some("")), Owner);
        assert_eq!(Role::from_you(Some("view")), Viewer);
        assert_eq!(Role::from_you(Some("edit")), Editor);
        assert_eq!(Role::from_you(Some("owner")), Owner);
        assert_eq!(Role::from_you(Some("odd")), Viewer, "an unknown word is never more than a viewer");
    }

    #[test]
    fn view_only_names_the_drive() {
        assert_eq!(view_only_text(Viewer, Some("Team")), "View only: you are a Viewer in Team");
        assert_eq!(view_only_text(Viewer, None), "View only");
        assert_eq!(view_only_text(Viewer, Some("")), "View only");
        assert_eq!(view_only_text(Editor, Some("Team")), "View only", "an editor is never told they are a viewer");
    }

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
        assert_eq!(Role::from_you(Some("")), Owner, "own items carry no role word");
        assert_eq!(Role::from_you(Some("view")), Viewer);
        assert_eq!(Role::read(None, Editor), Editor, "no word: what the caller says it means");
        assert_eq!(Role::read(Some("odd"), Owner), Viewer, "an unknown word is a viewer whatever missing means");
        assert_eq!(Role::or_viewer(None), Viewer);
        assert_eq!(Role::or_viewer(Some("odd")), Viewer);
        assert_eq!(Role::or_viewer(Some("manager")), Owner);
        for r in ALL {
            assert_eq!(Role::parse(r.word()), Some(r));
        }
        assert!(Viewer < Commenter && Commenter < Editor && Editor < Owner);
    }
}
