//! Why a file is read-only inside a shared drive (card 303 step 8c): both editors (Sheets, Docs)
//! read the server's `GET api/files/<id>/sharing` reply and `GET api/drives`, and say
//! "View only: you are a Viewer in <drive name>". The parsing is here once.

use crate::role::{Role, view_only_text};
use serde_json::Value;

/// The drive a file is in: a drive's file has the drive itself (`+<id>`) as its owner row.
pub fn drive_id(sharing: &Value) -> Option<String> {
    let rows = sharing["people"].as_array()?;
    let owner = rows.iter().find(|p| p["role"].as_str() == Some("owner"))?;
    owner["username"].as_str()?.strip_prefix('+').filter(|i| !i.is_empty()).map(str::to_string)
}

/// The signed-in person's role in a sharing reply (`you`; unknown words are a viewer).
pub fn role_of(sharing: &Value) -> Role {
    Role::from_you(sharing["you"].as_str())
}

/// The name of drive `id` in a `GET api/drives` reply.
pub fn drive_name(drives: &Value, id: &str) -> Option<String> {
    drives["drives"].as_array()?.iter().find(|d| d["id"].as_str() == Some(id))?["name"].as_str().map(str::to_string)
}

/// The read-only text for a file: names the drive when both replies say which.
pub fn reason(sharing: &Value, drives: Option<&Value>) -> String {
    let name = drive_id(sharing).and_then(|id| drives.and_then(|d| drive_name(d, &id)));
    view_only_text(role_of(sharing), name.as_deref())
}

/// The second line under "View only" in the save chip's hover ("You are a Viewer in Team"),
/// from a [`reason`] text; None for the plain "View only".
pub fn why_line(text: &str) -> Option<String> {
    let rest = text.strip_prefix("View only: ")?;
    let mut c = rest.chars();
    Some(c.next()?.to_uppercase().collect::<String>() + c.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real replies from a test server (GET api/files/<id>/sharing for a sheet in the drive "Team b303s8c",
    // and GET api/drives as the Viewer), copied as they came.
    const VIEWER: &str = r##"{"folder":false,"keep_location":false,"link":"none","link_since":null,"people":[{"colour":"#5F6368","name":"+8fc88d35","role":"owner","username":"+8fc88d35"}],"public":{"on":false},"you":"view"}"##;
    const EDITOR: &str = r##"{"folder":false,"keep_location":false,"link":"none","link_since":null,"people":[{"colour":"#5F6368","name":"+8fc88d35","role":"owner","username":"+8fc88d35"}],"public":{"on":false},"you":"edit"}"##;
    const MANAGER: &str = r##"{"folder":false,"keep_location":false,"link":"none","link_since":null,"people":[{"colour":"#5F6368","name":"+8fc88d35","role":"owner","username":"+8fc88d35"}],"public":{"on":false},"you":"owner"}"##;
    const DRIVES: &str = r##"{"drives":[{"changed":1796954622,"id":"8fc88d35","members":2,"name":"Team b303s8c","role":"viewer"}],"notices":[{"at":1796954622401,"by":"ada","drive":"8fc88d35","kind":"added","name":"Team b303s8c"}]}"##;
    const OWN_FILE: &str = r##"{"folder":false,"keep_location":false,"link":"none","link_since":null,"people":[{"colour":"#5F6368","name":"Ada","role":"owner","username":"ada"}],"public":{"on":false},"you":"owner"}"##;

    fn j(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn a_drive_file_names_its_drive_and_my_role() {
        for (reply, role) in [(VIEWER, Role::Viewer), (EDITOR, Role::Editor), (MANAGER, Role::Owner)] {
            assert_eq!(role_of(&j(reply)), role, "{reply}");
            assert_eq!(drive_id(&j(reply)).as_deref(), Some("8fc88d35"));
        }
        assert_eq!(drive_name(&j(DRIVES), "8fc88d35").as_deref(), Some("Team b303s8c"));
        assert_eq!(reason(&j(VIEWER), Some(&j(DRIVES))), "View only: you are a Viewer in Team b303s8c");
        assert_eq!(why_line("View only: you are a Viewer in Team b303s8c").as_deref(), Some("You are a Viewer in Team b303s8c"));
    }

    #[test]
    fn editors_and_managers_are_never_told_view_only_with_a_reason() {
        for reply in [EDITOR, MANAGER] {
            assert_eq!(reason(&j(reply), Some(&j(DRIVES))), "View only", "{reply}");
        }
    }

    #[test]
    fn what_is_missing_gives_plain_view_only() {
        // The drives list not read (failed, or another drive): plain words, still read-only.
        assert_eq!(reason(&j(VIEWER), None), "View only");
        assert_eq!(reason(&j(VIEWER), Some(&j(r#"{"drives":[]}"#))), "View only");
        // A file that is not in a drive has no drive.
        assert_eq!(drive_id(&j(OWN_FILE)), None);
        assert_eq!(why_line("View only"), None);
        // A reply with an unknown role word is a viewer, never an editor.
        assert_eq!(role_of(&j(r#"{"you":"boss"}"#)), Role::Viewer);
        assert!(!role_of(&j(r#"{"you":"boss"}"#)).can_edit());
    }
}
