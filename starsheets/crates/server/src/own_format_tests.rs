//! Card 667: a save never puts another kind of file under a spreadsheet's name. A page whose live editing
//! couldn't connect sent an .xlsx for every file, and a .csv then held a zip that other programs can't read.
//! All through the real route; every refusal also checks the bytes on disk and that no version was made.

use super::tests::{owned, send};

const TEXT: &[u8] = b"name;amount\r\nrent;1200\r\n";
const OLE: &[u8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 an old or password-protected workbook";

fn xlsx() -> Vec<u8> {
    gridcraft_engine::io::save_bytes(&gridcraft_engine::model::Workbook::new(), "a.xlsx").unwrap()
}

/// What one save should do: the file's name, what is on disk, what is sent, `If-Match: *` or the version, allowed.
struct Case(&'static str, Vec<u8>, Vec<u8>, bool, bool);

#[tokio::test(flavor = "multi_thread")]
async fn a_save_never_puts_another_kind_of_file_under_a_spreadsheets_name() {
    let (app, ip, boss) = owned().await;
    let (text, ole, zip, ods) = (TEXT.to_vec(), OLE.to_vec(), xlsx(), crate::live::tests::ods_file());
    let mut cases = Vec::new();
    for star in [false, true] {
        cases.extend([
            // Another kind over a file that is what its name says: refused.
            Case("a.csv", text.clone(), zip.clone(), star, false),
            Case("a.CSV", text.clone(), zip.clone(), star, false),
            Case("a.tsv", text.clone(), zip.clone(), star, false),
            Case("a.csv", text.clone(), ole.clone(), star, false),
            Case("a.csv", vec![], zip.clone(), star, false),
            Case("a.xlsx", zip.clone(), text.clone(), star, false),
            Case("a.xlsm", zip.clone(), text.clone(), star, false),
            Case("a.ods", ods.clone(), zip.clone(), star, false),
            Case("a.xls", ole.clone(), zip.clone(), star, false),
            // What its name says, or nothing: as always.
            Case("a.csv", text.clone(), b"x;y\r\n".to_vec(), star, true),
            Case("a.csv", text.clone(), vec![], star, true),
            Case("a.csv", text.clone(), b"PK;is a word too\r\n".to_vec(), star, true),
            Case("a.csv", text.clone(), b"\xFF\xFEa\0;\0b\0".to_vec(), star, true),
            Case("a.xlsx", zip.clone(), [zip.clone(), b"\0".to_vec()].concat(), star, true),
            Case("a.xlsx", zip.clone(), vec![], star, true),
            Case("a.xlsx", vec![], zip.clone(), star, true),
            // A workbook with a password isn't a zip.
            Case("a.xlsx", zip.clone(), ole.clone(), star, true),
            Case("a.ods", ods.clone(), [ods.clone(), b"\0".to_vec()].concat(), star, true),
            // Banks and others call a web page or a text .xls.
            Case("a.xls", ole.clone(), b"<html><table></table></html>".to_vec(), star, true),
            // A file from outside with a wrong ending: what it already is may replace it, and so may the right kind.
            Case("a.csv", zip.clone(), [zip.clone(), b"\0".to_vec()].concat(), star, true),
            Case("a.csv", zip.clone(), text.clone(), star, true),
            Case("a.xlsx", text.clone(), b"x;y\r\n".to_vec(), star, true),
            Case("a.xls", zip.clone(), [zip.clone(), b"\0".to_vec()].concat(), star, true),
            // Not a spreadsheet: any contents, as before.
            Case("a.txt", text.clone(), zip.clone(), star, true),
            Case("a.zip", zip.clone(), text.clone(), star, true),
        ]);
    }
    for (n, Case(name, was, sent, star, allowed)) in cases.into_iter().enumerate() {
        let at = format!("case {n}: {name}, If-Match {}", if star { "*" } else { "its version" });
        // An upload may be anything under any name.
        let made = send(&app, &ip, "POST", &format!("/api/files?name={n}{name}&as_is=1"), &boss, &[], was.clone()).await;
        assert_eq!(made.status, 201, "{at}: {:?}", made.json);
        let uri = format!("/api/files/{}", made.json["id"].as_str().unwrap());
        let version = made.json["version"].as_str().unwrap();
        let versions = || async { send(&app, &ip, "GET", &format!("{uri}/versions"), &boss, &[], vec![]).await.json };
        let before = versions().await;
        let put = send(&app, &ip, "PUT", &uri, &boss, &[("If-Match", if star { "*" } else { version })], sent.clone()).await;
        let now = send(&app, &ip, "GET", &uri, &boss, &[], vec![]).await.bytes;
        if allowed {
            assert_eq!(put.status, 200, "{at}: {:?}", put.json);
            assert_eq!(now, sent, "{at}");
            continue;
        }
        // A page's save hears "changed" (409): one from before the repair then keeps its .xlsx as a copy and stops.
        assert_eq!(put.status, if star { 422 } else { 409 }, "{at}: {:?}", put.json);
        assert_eq!(now, was, "{at}: the file is as it was");
        assert_eq!(versions().await, before, "{at}: no version of a save that wasn't made");
        let said = put.json["error"].as_str().unwrap();
        let ending = name.rsplit_once('.').unwrap().1.to_lowercase();
        assert!(said.contains(&format!(".{ending}")), "{at}: {said}");
        assert_eq!(said.contains("upload it as a new file"), star, "{at}: {said}");
        assert_eq!(said.contains("save it as a copy"), !star, "{at}: {said}");
    }
}

/// A page that is also behind hears that first: it then keeps its changes in an .xlsx copy.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_is_behind_still_hears_that_the_file_changed() {
    let (app, ip, boss) = owned().await;
    let made = send(&app, &ip, "POST", "/api/files?name=b.csv&as_is=1", &boss, &[], TEXT.to_vec()).await;
    let uri = format!("/api/files/{}", made.json["id"].as_str().unwrap());
    let put = send(&app, &ip, "PUT", &uri, &boss, &[("If-Match", "\"older\"")], xlsx()).await;
    assert_eq!(put.status, 409, "{:?}", put.json);
}

/// A file that Starbase only shows is read with its version in quotes, and a page that names it so doesn't write
/// over it: it hears "changed" and puts what was typed in an .xlsx copy. A .tsv rewritten by Sheets would change
/// cells nobody touched (007 to 7), and an .html would become a page of Sheets' own.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_never_writes_over_a_file_that_is_only_shown() {
    let (app, ip, boss) = owned().await;
    for (name, was) in [("d.tsv", "id\tn\r\n007\t1.50\r\n"), ("d.txt", "Dear all,\n"), ("d.html", "<p>hello</p>"), ("d.htm", "<p>hello</p>")] {
        let made = send(&app, &ip, "POST", &format!("/api/files?name={name}&as_is=1"), &boss, &[], was.as_bytes().to_vec()).await;
        let uri = format!("/api/files/{}", made.json["id"].as_str().unwrap());
        let quoted = send(&app, &ip, "GET", &uri, &boss, &[], vec![]).await.headers["etag"].to_str().unwrap().to_string();
        let versions = || async { send(&app, &ip, "GET", &format!("{uri}/versions"), &boss, &[], vec![]).await.json };
        let before = versions().await;
        for tag in [quoted.as_str(), "\"*\""] {
            let put = send(&app, &ip, "PUT", &uri, &boss, &[("If-Match", tag)], b"7\tw\r\n".to_vec()).await;
            assert_eq!(put.status, 409, "{name}, {tag}: {:?}", put.json);
        }
        assert_eq!(send(&app, &ip, "GET", &uri, &boss, &[], vec![]).await.bytes, was.as_bytes(), "{name}");
        assert_eq!(versions().await, before, "{name}");
    }
}

/// A page that saves a copy (Make a copy, an import) under a name that still ends in .csv sends a workbook: it
/// becomes an .xlsx, not a .csv that no program can read. A file uploaded by hand keeps its name.
#[tokio::test(flavor = "multi_thread")]
async fn a_workbook_saved_as_a_new_csv_becomes_an_xlsx() {
    let (app, ip, boss) = owned().await;
    for (asked, body, want) in [
        ("Copy of Sales.csv", xlsx(), "Copy of Sales.csv.xlsx"),
        ("Rows.TSV", xlsx(), "Rows.TSV.xlsx"),
        ("Plain.csv", TEXT.to_vec(), "Plain.csv"),
        ("Empty.csv", vec![], "Empty.csv"),
        ("Budget", xlsx(), "Budget.xlsx"),
        ("Hand.csv&as_is=1", xlsx(), "Hand.csv"),
    ] {
        let uri = format!("/api/files?name={}", asked.replace(' ', "%20"));
        let made = send(&app, &ip, "POST", &uri, &boss, &[], body.clone()).await;
        assert_eq!((made.status, made.json["name"].as_str()), (201, Some(want)), "{asked}: {:?}", made.json);
        let back = send(&app, &ip, "GET", &format!("/api/files/{}", made.json["id"].as_str().unwrap()), &boss, &[], vec![]).await;
        assert_eq!(back.bytes, body, "{asked}");
    }
}

/// Version history gives back what was there, whatever it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_version_of_another_kind_can_be_restored() {
    let (app, ip, boss) = owned().await;
    let zip = xlsx();
    let made = send(&app, &ip, "POST", "/api/files?name=c.csv&as_is=1", &boss, &[], zip.clone()).await;
    let uri = format!("/api/files/{}", made.json["id"].as_str().unwrap());
    let put = send(&app, &ip, "PUT", &uri, &boss, &[("If-Match", "*")], TEXT.to_vec()).await;
    assert_eq!(put.status, 200, "{:?}", put.json);
    let list = send(&app, &ip, "GET", &format!("{uri}/versions"), &boss, &[], vec![]).await.json;
    let old = list.as_array().unwrap().iter().filter_map(|v| v["v"].as_str()).next().unwrap().to_string();
    let back = send(&app, &ip, "POST", &format!("{uri}/versions/{old}/restore"), &boss, &[], vec![]).await;
    assert_eq!(back.status, 200, "{:?}", back.json);
    assert_eq!(send(&app, &ip, "GET", &uri, &boss, &[], vec![]).await.bytes, zip);
}
