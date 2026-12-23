//! Tests of `account/pure.rs`: what the Account windows say. They sat in account.rs, which is built
//! for the browser only, so they had never run before card 348 slice A1.

mod storage_picker_tests {
    use super::super::{storage_children, storage_has_files};
    use serde_json::json;

    #[test]
    fn children_carry_the_dim_notes() {
        let v = json!({ "current": "data", "folders": ["data", "old", "old/x", "b"], "has_files": ["old"], "top_has_files": true });
        let (kids, here) = storage_children(&v, "");
        let rows: Vec<(&str, &str, bool)> = kids.iter().map(|f| (f.name.as_str(), f.note.as_str(), f.inside)).collect();
        assert_eq!(rows, [("b", "", false), ("data", "in use", false), ("old", "has Starbase files", true)]);
        assert_eq!(here, None);
        assert_eq!(storage_children(&v, "old").0.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["x"]);
        assert!(storage_has_files(&v, "") && storage_has_files(&v, "old") && !storage_has_files(&v, "b"));
    }
}

mod backup_list_tests {
    use super::super::{backup_list_failed, backup_list_shown};
    use serde_json::json;

    #[test]
    fn backups_off_with_backups_there_still_lists_them() {
        let one = [json!({ "id": "abc" })];
        assert_eq!(backup_list_shown(false, Some(&one)), "off-list");
        assert_eq!(backup_list_shown(true, Some(&one)), "list");
    }

    #[test]
    fn backups_off_with_a_missing_or_broken_store_just_says_off() {
        // Missing store: the server lists none; broken: the list fails. Either way no error while off.
        assert_eq!(backup_list_shown(false, Some(&[])), "off");
        assert_eq!(backup_list_shown(false, None), "off");
        let got = backup_list_failed(false, "That backup couldn't be read.".into()).unwrap();
        assert!(got.is_empty());
        assert_eq!(backup_list_shown(false, Some(&got)), "off");
        // On: the plain error is shown, and an empty folder is "none".
        assert_eq!(backup_list_failed(true, "x".into()), Err("x".to_string()));
        assert_eq!(backup_list_shown(true, Some(&[])), "none");
        assert_eq!(backup_list_shown(true, None), "loading");
        assert_eq!(super::super::backups_damaged_line(0), None);
        assert!(super::super::backups_damaged_line(1).unwrap().contains(" 1 backup can't be fully restored"));
        assert!(super::super::backups_damaged_line(2).unwrap().contains(" 2 backups can't be fully restored"));
    }
}

mod settings_tab_tests {
    use serde_json::json;

    #[test]
    fn waiting_choices_show_over_the_server_state() {
        let mut draft = serde_json::Map::new();
        let server = json!({"on": false, "model": "standard", "model_chosen": false, "describe": {"on": false, "have": true}});
        assert_eq!(super::super::overlay_tags(&server, &draft), server, "nothing waiting: the server's state");
        draft.insert("on".into(), json!(true));
        draft.insert("model".into(), json!("large"));
        draft.insert("describe".into(), json!(true));
        let shown = super::super::overlay_tags(&server, &draft);
        assert_eq!(shown["on"], json!(true));
        assert_eq!(shown["model"], json!("large"));
        assert_eq!(shown["model_chosen"], json!(true));
        assert_eq!(shown["describe"], json!({"on": true, "have": true}));
        assert_eq!(server["on"], json!(false), "the server's copy is unchanged");
    }

    #[test]
    fn the_test_hook_names_what_waits_for_save() {
        let mut d = super::super::SettingsDraft::default();
        assert!(d.waiting().is_empty());
        d.scheme = Some(starbase_design::scheme::Scheme::Dark);
        d.faces = Some(true);
        d.tags.insert("describe".into(), json!(true));
        d.preview = Some(false);
        assert_eq!(d.waiting(), ["appearance", "faces", "tags-describe", "link-preview"]);
    }
    #[test]
    fn one_folders_tab_and_no_server_or_storage_tab() {
        assert_eq!(super::super::settings_labels(true), ["Appearance", "Photos", "Folders", "Backups"]);
        assert_eq!(super::super::settings_labels(false), ["Appearance", "Photos", "Folders"]);
    }
}

mod folder_row_tests {
    use super::super::{FolderRow, entry_name, list_key, removal_warning, stored_line};
    use serde_json::json;

    #[test]
    fn removal_warning_names_up_to_three_then_counts() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            removal_warning(&n(&["Music"]), "media"),
            "Saving will remove \u{201c}Music\u{201d} from the list, because it's inside \u{201c}media\u{201d}. Its files stay where they are."
        );
        assert!(
            removal_warning(&n(&["A", "B"]), "x")
                .starts_with("Saving will remove \u{201c}A\u{201d} and \u{201c}B\u{201d} from the list, because they're")
        );
        assert!(removal_warning(&n(&["A", "B", "C", "D", "E"]), "x").contains("\u{201c}C\u{201d} and 2 more"));
        assert_eq!((list_key("photos-only"), list_key("photos"), list_key("drive")), ("photos_only", "photos", "drive"));
        assert_eq!(entry_name(&json!({"path": "srv/media/Music", "label": ""})), "Music");
        assert_eq!(entry_name(&json!({"path": "x", "label": "Tax 2026"})), "Tax 2026");
    }

    #[test]
    fn name_is_the_label_or_the_last_folder() {
        let r = FolderRow::new("ann", "ann/Documents", "", true);
        assert_eq!(r, FolderRow { name: "Documents".into(), detail: "My files \u{203a} Documents".into() });
        let top = FolderRow::new("ann", "ann", "", true);
        assert_ne!(top.name, top.detail, "a root must not show its name twice");
        let r = FolderRow::new("ann", "shared/Family/Photos", "Family photos", true);
        assert_eq!(r.name, "Family photos");
        assert_eq!(r.detail, "shared \u{203a} Family \u{203a} Photos");
        assert_eq!(FolderRow::new("ann", "ann", "", true).name, "My files");
    }

    #[test]
    fn a_missing_folder_says_why() {
        let r = FolderRow::new("ann", "ann/Old phone", "", false);
        assert_eq!(r.name, "Old phone");
        assert!(r.detail.starts_with("Can't use this folder"));
        assert_eq!(stored_line("/srv/data", "ann"), "Stored on the server in data/ann");
        assert_eq!(stored_line("", "ann"), "Stored on the server in the data folder/ann");
    }
}

mod removed_word_tests {
    /// Card 116 (James): one word for taking a folder off a list, "Removed", in every list.
    #[test]
    fn every_folder_list_says_removed() {
        let src = include_str!("mod.rs");
        assert!(!src.contains(concat!("taken off", " the list.")));
        // The rows of Your folders and of Settings > Photos (one shared list since card 170), and Server folders.
        // It was three: card 170 also made Undo of an added folder say "Change undone.", as every other Undo does.
        assert_eq!(src.matches("\"Folder removed.\"").count(), 2);
        assert_eq!(src.matches("\"Folder removed from everyone.\"").count(), 1);
    }
}

mod path_answer_tests {
    use super::super::PathAnswer;
    use serde_json::json;

    #[test]
    fn dry_run_answers_read_as_fine_refused_or_warning() {
        assert_eq!(PathAnswer::from_reply(200, &json!({"ok": true}), "a"), PathAnswer::Fine);
        assert_eq!(PathAnswer::from_reply(400, &json!({"error": "No."}), "a"), PathAnswer::Refused("No.".into()));
        let w = PathAnswer::from_reply(409, &json!({"would_remove": [{"path": "u/a/b"}, {"path": "u/a/c"}]}), "a");
        assert!(matches!(w, PathAnswer::Warn(_, 2)), "{w:?}");
    }
}

mod ago_tests {
    use super::super::ago;

    #[test]
    fn how_long_ago_never_says_one_minutes() {
        assert_eq!((ago(-5.0), ago(119.0)), ("just now".into(), "just now".into()));
        assert_eq!((ago(120.0), ago(7199.0)), ("2 minutes ago".into(), "119 minutes ago".into()));
        assert_eq!((ago(7200.0), ago(172_799.0)), ("2 hours ago".into(), "47 hours ago".into()));
        assert_eq!(ago(172_800.0), "2 days ago");
    }
}
