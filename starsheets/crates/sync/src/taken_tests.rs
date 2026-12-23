use super::*;
use gridcraft_engine::Session;
use serde_json::json;

fn book(host: Option<&str>) -> Workbook {
    let mut s = Session::new();
    s.execute("file.new", json!({})).unwrap();
    let mut wb = (*s.active().unwrap().wb).clone();
    wb.host_data = host.map(Into::into);
    wb
}

fn some() -> Taken {
    Taken { forgot: 7, tabs: vec![("00aa".into(), 12), ("00bb".into(), 9)] }
}

#[test]
fn taken_comes_back_from_a_saved_spreadsheet() {
    let mut wb = book(Some(r#"{"v":1,"dv":[]}"#));
    put(&mut wb, &some());
    let bytes = gridcraft_engine::io::save_bytes(&wb, "t.xlsx").unwrap();
    let mut back = gridcraft_engine::io::open_bytes("t.xlsx", &bytes).unwrap().0;
    assert_eq!(take(&mut back), Some(some()));
    assert_eq!(take(&mut back), None, "taken out");
    assert_eq!(serde_json::from_str::<Json>(back.host_data.as_deref().unwrap()).unwrap(), json!({"v": 1, "dv": []}), "the rest stays");
}

/// A tab opens the file itself: it must not keep, show or save the numbers.
#[test]
fn taken_is_gone_from_what_a_tab_opens() {
    let mut wb = book(None);
    put(&mut wb, &some());
    assert!(wb.host_data.as_deref().unwrap().contains("taken"));
    crate::from_host(&mut wb);
    assert_eq!(wb.host_data, None);
}

#[test]
fn taken_that_is_not_understood_is_unknown_as_a_whole() {
    let many: Vec<Json> = (0..=MAX_TABS).map(|i| json!([format!("{i:04x}"), 1])).collect();
    for bad in [
        json!(5),
        json!({"v": 2, "forgot": 1, "tabs": []}),
        json!({"forgot": 1, "tabs": []}),
        json!({"v": 1, "tabs": []}),
        json!({"v": 1, "forgot": -1, "tabs": []}),
        json!({"v": 1, "forgot": MAX_NUMBER + 1, "tabs": []}),
        json!({"v": 1, "forgot": 1}),
        json!({"v": 1, "forgot": 1, "tabs": [["00aa", 1], ["00bb"]]}),
        json!({"v": 1, "forgot": 1, "tabs": [["00aa", MAX_NUMBER + 1]]}),
        json!({"v": 1, "forgot": 1, "tabs": many}),
        json!({"v": 1, "forgot": 1, "tabs": [["0123456789abcdef0", 1]]}),
    ] {
        let mut wb = book(Some(&json!({"v": 1, "taken": bad}).to_string()));
        assert_eq!(take(&mut wb), None, "{bad}");
    }
    let mut good = book(Some(&json!({"v": 1, "taken": {"v": 1, "forgot": 7, "tabs": [["00aa", 12], ["00bb", 9]]}}).to_string()));
    assert_eq!(take(&mut good), Some(some()), "the format in the plan");
}

/// A section that can't be read is somebody's all the same: it stays as it is.
#[test]
fn taken_never_replaces_a_section_that_can_not_be_read() {
    let mut wb = book(Some("not json"));
    put(&mut wb, &some());
    assert_eq!(wb.host_data.as_deref(), Some("not json"));
    assert_eq!(take(&mut wb), None);
}

#[test]
fn taken_a_number_more_than_a_day_ahead_is_not_believed() {
    let (now, day) = (1_800_000_000_000, 86_400_000);
    assert_eq!(limit(now), now + day);
    assert_eq!(limit(MAX_NUMBER), MAX_NUMBER);
    assert_eq!(some().highest(), 12);
    assert_eq!(Taken { forgot: 20, ..some() }.highest(), 20);
}
