//! Card 682: a file named .csv that holds no text at all (a workbook that was renamed, a file only half written). It counts as one
//! that can't be opened: shown as text, the next cell typed would be saved over it.
use super::*;

/// What such a file can hold, all named Plan.csv.
fn not_text() -> Vec<(&'static str, Vec<u8>)> {
    let half = [b"a,b\r\none,1\r\n".as_slice(), &[0; 500]].concat();
    let (book, cut) = (sheet("words"), sheet("words").len() / 2);
    vec![("a workbook, half of it", book[..cut].to_vec()), ("an old Excel file", locked(0)), ("half written", half), ("only zeros", vec![0; 900])]
}

/// Card 667: a whole workbook under such a name opens as the workbook it is.
#[tokio::test]
async fn a_whole_workbook_opens_as_what_it_is() {
    let d = Desk::csv().await;
    std::fs::write(&d.full, sheet("words")).unwrap();
    let mut boss = d.open("boss");
    assert_eq!(d.shown(), "words");
    assert_eq!(refused(&d, &mut boss, "C1"), None);
    past_a_save();
}

#[tokio::test]
async fn it_is_not_typed_over_when_it_arrives() {
    for (what, bytes) in not_text() {
        let d = Desk::csv().await;
        let mut boss = d.open("boss");
        std::fs::write(&d.full, &bytes).unwrap();
        let (_, words) = told(&mut boss);
        let why = refused(&d, &mut boss, "C1");
        past_a_save();
        assert!(d.on_disk() == bytes, "{what}: typed over");
        assert!(why.is_some(), "{what}");
        assert_eq!(words, format!("{OUTSIDE}, {DAMAGED}."), "{what}");
    }
}

#[tokio::test]
async fn it_is_not_opened() {
    for (what, bytes) in not_text() {
        let d = Desk::csv().await;
        std::fs::write(&d.full, &bytes).unwrap();
        let user = crate::auth::users(&d.app.store).into_iter().find(|u| u.username == "boss");
        let mut heard = d.app.rooms.join_for_tests(&d.app, &d.file, "fresh", user, None);
        let first: ToClient = serde_json::from_str(&heard.recv().await.unwrap()).unwrap();
        assert!(matches!(&first, ToClient::Message { text } if text.starts_with("Can't open the file: ")), "{what}");
        assert!(d.on_disk() == bytes, "{what}");
    }
}

/// Text files open and are typed in as before, whatever their letters and separators.
#[tokio::test]
async fn real_text_files_open_as_before() {
    let text = "naam,plaats\r\nZoë,Café\r\n";
    let wide = |mark: [u8; 2], unit: fn(u16) -> [u8; 2]| mark.into_iter().chain(text.encode_utf16().flat_map(unit)).collect::<Vec<u8>>();
    let files: [(&str, Vec<u8>); 8] = [
        ("UTF-8", text.into()),
        ("UTF-8 with its mark", [b"\xEF\xBB\xBF", text.as_bytes()].concat()),
        ("UTF-16, low byte first", wide([0xFF, 0xFE], u16::to_le_bytes)),
        ("UTF-16, high byte first", wide([0xFE, 0xFF], u16::to_be_bytes)),
        ("Windows-1252", text.chars().map(|c| c as u8).collect()),
        ("semicolons", text.replace(',', ";").into()),
        ("tabs", text.replace(',', "\t").into()),
        ("starts with PK", text.replace("naam", "PK").into()),
    ];
    for (what, bytes) in files {
        let d = Desk::csv().await;
        std::fs::write(&d.full, &bytes).unwrap();
        let mut boss = d.open("boss");
        assert!(d.shown().contains("Zoë") && d.shown().contains("Café"), "{what}: {}", d.shown());
        assert_eq!(refused(&d, &mut boss, "C1"), None, "{what}");
        wait_until(|| d.on_disk() != bytes);
        assert!(d.on_disk() != bytes, "{what}");
    }
    let d = Desk::csv().await;
    std::fs::write(&d.full, b"name,pla\0ce\r\nAnna,here\r\n").unwrap();
    assert_eq!(refused(&d, &mut d.open("boss"), "D1"), None, "a stray zero byte");
    wait_until(|| String::from_utf8_lossy(&d.on_disk()).contains("typed after"));
    assert!(String::from_utf8_lossy(&d.on_disk()).contains("Anna,here"), "a stray zero byte");
    let d = Desk::csv().await;
    std::fs::write(&d.full, b"").unwrap();
    assert_eq!(refused(&d, &mut d.open("boss"), "A1"), None, "an empty file");
}

/// Cut in the middle of a letter: what is still there stays as it was when a cell is typed.
#[tokio::test]
async fn a_text_cut_inside_a_letter_keeps_its_other_letters() {
    let d = Desk::csv().await;
    std::fs::write(&d.full, b"naam,plaats\r\nZo\xC3\xAB,Caf\xC3").unwrap();
    let mut boss = d.open("boss");
    assert_eq!(refused(&d, &mut boss, "D1"), None);
    wait_until(|| String::from_utf8_lossy(&d.on_disk()).contains("typed after"));
    let now = d.on_disk();
    assert!(now.windows(4).any(|w| w == b"Zo\xC3\xAB"), "{}", String::from_utf8_lossy(&now));
}
