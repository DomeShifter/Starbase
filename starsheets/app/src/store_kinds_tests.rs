//! Card 340 slice 2: Drive opens a file in the same app as the desktop opener (`starbase-open`
//! map.rs `program_for`) and the server (James 19 Dec: `.docm` in Docs, `.potx` in Slides).
//! `.doc` and `.rtf` stay plain files in Drive until James decides (Docs can't save them back).

use crate::store::{app_icon, is_doc, is_slides, program_for};

/// (name, the program that opens it; "" = a plain file Drive previews or downloads).
const TABLE: [(&str, &str); 17] = [
    ("Budget.xlsx", "starsheets"),
    ("Budget.XLSM", "starsheets"),
    ("rows.csv", "starsheets"),
    ("Calc.ods", "starsheets"),
    ("Letter.docx", "stardocs"),
    ("Macro.DOCM", "stardocs"),
    ("Form.dotx", "stardocs"),
    ("Form.dotm", "stardocs"),
    ("Note.odt", "stardocs"),
    ("Talk.pptx", "starslides"),
    ("Theme.POTX", "starslides"),
    ("Show.ppsx", "starslides"),
    ("Plan.kanban", "starsheets"),
    ("Old.doc", ""),
    ("Old.rtf", ""),
    ("photo.jpg", ""),
    ("x.potx.zip", ""),
];

#[test]
fn drive_opens_each_ending_where_the_desktop_opener_does() {
    for (name, program) in TABLE {
        let docs_or_slides = matches!(program, "stardocs" | "starslides");
        assert_eq!(is_doc(name), docs_or_slides, "{name} opens in Docs or Slides");
        assert_eq!(is_slides(name), program == "starslides", "{name} Slides");
        if docs_or_slides {
            assert_eq!(program_for(name), program, "{name} program");
            assert_eq!(app_icon(name), program, "{name} logo");
        } else {
            assert_eq!(program_for(name), "starsheets", "{name}: not Docs or Slides");
        }
    }
}
