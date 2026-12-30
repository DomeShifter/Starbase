//! Card 331 B8: the "busy" flag of Settings and Copy to. A write sets it; only the write's own
//! answer (or its error) clears it. A quiet read arriving meanwhile (a list, a preview) must not,
//! or a second click could send the same write twice. Native, so the rule is tested without a browser.
//!
//! Answers are classified by the REQUEST that caused them: a reply type that both a read and a
//! write can produce must be split into two (as `TagSettings` / `TagSettingsSaved`).

/// Every answer a Settings or Copy to request can come back with (`Reply::answer()` in account.rs
/// is an exhaustive match onto this, so a new reply must be classified here).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    ServerFolders,
    PathChecked,
    Conflict,
    MeFresh,
    Info,
    Check,
    LinkPreview,
    Signup,
    Reload,
    SignedIn,
    Saved,
    People,
    Go,
    Error,
    Done,
    Storage,
    SetUp,
    Restarting,
    Backup,
    FaceSettings,
    TagSettings,
    TagSettingsSaved,
    LibraryRoots,
    Paths,
    PathFolders,
    FaceSettingsChanged,
    FaceModels,
    Forgot,
    BackupEnabled,
    SettingsSaved,
    BackupList,
    BackupListFailed,
    BackupPeopleFailed,
    BackupPeople,
    BackupKey,
    BackupFrees,
    BackupDone,
    Devices,
    DeviceGone,
    TwoStepState,
    TwoStepSetup,
    TwoStepCodes,
    Files,
    PersonApps,
    PersonPassword,
    Removal,
    Waiting,
    Updates,
}

/// A quiet read nobody waits for: it never ends the busy of a write that is still in flight.
/// `PersonPassword` answers a write, but that window has a "sending" of its own (set_password.rs): it
/// neither sets nor ends this one. So have the window that removes somebody (`Removal`, removal.rs)
/// and the section about new versions (`Updates`, updates.rs).
pub fn is_background(a: Answer) -> bool {
    use Answer::*;
    match a {
        PathChecked | MeFresh | Info | Check | LinkPreview | Signup | Backup | FaceSettings | TagSettings | LibraryRoots | PathFolders
        | BackupList | BackupListFailed | BackupPeopleFailed | BackupPeople | BackupFrees | Devices | Files | PersonApps | PersonPassword
        | Removal | Waiting | Updates => true,
        ServerFolders | Conflict | Reload | SignedIn | Saved | People | Go | Error | Done | Storage | SetUp | Restarting | TagSettingsSaved
        | Paths | FaceSettingsChanged | FaceModels | Forgot | BackupEnabled | SettingsSaved | BackupKey | BackupDone | DeviceGone | TwoStepState
        | TwoStepSetup | TwoStepCodes => false,
    }
}

/// What `busy` becomes when one answer arrives.
pub fn after_reply(busy: bool, background_read: bool) -> bool {
    busy && background_read
}

/// A button asks to send a write: false (and nothing changes) when one is already in flight.
pub fn try_submit(busy: &mut bool) -> bool {
    if *busy {
        return false;
    }
    *busy = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Settings / Copy to write (busy set) and the answer it comes back with. A write whose
    /// answer is "background" would leave the page stuck busy (the AI-tags Download bug, review of #941).
    const WRITES: &[(&str, Answer)] = &[
        ("POST api/photos/tags (AI tags switch/choices)", Answer::TagSettingsSaved),
        ("POST api/photos/tags/models (AI tags Download)", Answer::TagSettingsSaved),
        ("POST api/photos/faces (faces switch)", Answer::FaceSettingsChanged),
        ("POST api/photos/faces/models (faces Download)", Answer::FaceModels),
        ("POST faces/tags delete (Forget)", Answer::Forgot),
        ("POST api/signup/settings", Answer::SettingsSaved),
        ("library folder add/change/remove (path_call, path_queue)", Answer::Paths),
        ("POST/DELETE api/server-folders", Answer::ServerFolders),
        ("POST api/storage", Answer::Restarting),
        ("POST api/storage (reload)", Answer::Reload),
        ("POST api/backup enabled", Answer::BackupEnabled),
        ("POST api/backup save / run / restore / delete / fresh / folder", Answer::BackupDone),
        ("GET api/backup/key (Show key)", Answer::BackupKey),
        ("POST api/signup", Answer::SignedIn),
        ("POST api/setup", Answer::SetUp),
        ("POST api/oidc/link", Answer::Go),
        ("POST api/me (profile, password)", Answer::Saved),
        ("POST api/me/2fa/start", Answer::TwoStepSetup),
        ("POST api/me/2fa/on", Answer::TwoStepCodes),
        ("POST api/me/2fa/off", Answer::TwoStepState),
        ("device remove", Answer::DeviceGone),
        ("add/remove person", Answer::Done),
        ("any write that fails", Answer::Error),
        ("409 on a settings save", Answer::Conflict),
        ("POST api/files/<id>/add-sheets (Copy to)", Answer::Done),
    ];

    #[test]
    fn no_write_is_answered_by_a_background_read() {
        for (request, answer) in WRITES {
            assert!(!is_background(*answer), "{request} is answered by {answer:?}, which a quiet read also produces: busy would stick");
        }
    }

    #[test]
    fn the_quiet_reads_are_exactly_these() {
        let all = [
            Answer::ServerFolders,
            Answer::PathChecked,
            Answer::Conflict,
            Answer::MeFresh,
            Answer::Info,
            Answer::Check,
            Answer::LinkPreview,
            Answer::Signup,
            Answer::Reload,
            Answer::SignedIn,
            Answer::Saved,
            Answer::People,
            Answer::Go,
            Answer::Error,
            Answer::Done,
            Answer::Storage,
            Answer::SetUp,
            Answer::Restarting,
            Answer::Backup,
            Answer::FaceSettings,
            Answer::TagSettings,
            Answer::TagSettingsSaved,
            Answer::LibraryRoots,
            Answer::Paths,
            Answer::PathFolders,
            Answer::FaceSettingsChanged,
            Answer::FaceModels,
            Answer::Forgot,
            Answer::BackupEnabled,
            Answer::SettingsSaved,
            Answer::BackupList,
            Answer::BackupListFailed,
            Answer::BackupPeopleFailed,
            Answer::BackupPeople,
            Answer::BackupKey,
            Answer::BackupFrees,
            Answer::BackupDone,
            Answer::Devices,
            Answer::DeviceGone,
            Answer::TwoStepState,
            Answer::TwoStepSetup,
            Answer::TwoStepCodes,
            Answer::Files,
            Answer::PersonApps,
            Answer::PersonPassword,
            Answer::Removal,
            Answer::Waiting,
            Answer::Updates,
        ];
        let bg: Vec<String> = all.iter().filter(|a| is_background(**a)).map(|a| format!("{a:?}")).collect();
        assert_eq!(
            bg,
            [
                "PathChecked",
                "MeFresh",
                "Info",
                "Check",
                "LinkPreview",
                "Signup",
                "Backup",
                "FaceSettings",
                "TagSettings",
                "LibraryRoots",
                "PathFolders",
                "BackupList",
                "BackupListFailed",
                "BackupPeopleFailed",
                "BackupPeople",
                "BackupFrees",
                "Devices",
                "Files",
                "PersonApps",
                "PersonPassword",
                "Removal",
                "Waiting",
                "Updates"
            ]
        );
    }

    #[test]
    fn an_unrelated_reply_does_not_clear_busy_so_a_second_click_does_not_submit() {
        let mut busy = false;
        let mut sent = 0;
        if try_submit(&mut busy) {
            sent += 1;
        }
        busy = after_reply(busy, is_background(Answer::FaceSettings));
        if try_submit(&mut busy) {
            sent += 1;
        }
        assert!(busy);
        assert_eq!(sent, 1, "the second click must not submit");
    }

    #[test]
    fn the_saves_own_reply_or_error_clears_busy_and_allows_the_next_save() {
        for own in [Answer::TagSettingsSaved, Answer::Error] {
            let mut busy = false;
            assert!(try_submit(&mut busy));
            busy = after_reply(busy, is_background(own));
            assert!(!busy);
            assert!(try_submit(&mut busy));
        }
    }
}
