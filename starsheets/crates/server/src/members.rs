//! The member roles shared by Photos' shared albums (card 69) and Drive's shared drives
//! (card 303): Manager, Editor, Viewer. One enum, so both read and write the same words.

/// A member's role in an album or a shared drive.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Role {
    Viewer,
    Editor,
    Manager,
}

impl Role {
    /// Only the three stored words; anything else is not a role.
    pub(crate) fn parse(s: &str) -> Option<Role> {
        match s {
            "viewer" => Some(Role::Viewer),
            "editor" => Some(Role::Editor),
            "manager" => Some(Role::Manager),
            _ => None,
        }
    }

    /// The same role in the shared sharing rules' words (`starbase_design::share_rule`):
    /// "Can view", "Can add photos" (an editor) and "Can manage" (an owner there).
    pub(crate) fn shared(self) -> starbase_design::Role {
        match self {
            Role::Viewer => starbase_design::Role::Viewer,
            Role::Editor => starbase_design::Role::Editor,
            Role::Manager => starbase_design::Role::Owner,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Role::Viewer => "viewer",
            Role::Editor => "editor",
            Role::Manager => "manager",
        }
    }

    /// Drive's access for this role inside a shared drive (card 303 D11): Manager = Owner,
    /// Editor = Edit, Viewer = View. No Commenter in drives.
    pub(crate) fn access(self) -> crate::sharing::Role {
        match self {
            Role::Viewer => crate::sharing::Role::View,
            Role::Editor => crate::sharing::Role::Edit,
            Role::Manager => crate::sharing::Role::Owner,
        }
    }
}
