use super::*;

fn at(before: &str) -> Option<(String, usize)> {
    place(before, ',').call.map(|c| (c.name, c.arg))
}

fn call(name: &str, arg: usize) -> Option<(String, usize)> {
    Some((name.to_string(), arg))
}

#[test]
fn the_function_at_the_caret_is_found_in_quotes_and_plain_brackets() {
    assert_eq!(at("=SUM("), call("SUM", 0));
    assert_eq!(at("=sum(A1, B1"), call("SUM", 1));
    assert_eq!(at("=TEXT(A1,\"dd"), call("TEXT", 1), "inside an open quote");
    assert_eq!(at("=TEXT(A1,\"d,(d\""), call("TEXT", 1), "marks inside quotes count for nothing");
    assert_eq!(at("=IF((A1"), call("IF", 0), "inside a bracket without a name");
    assert_eq!(at("=IF((A1+B1)>2, SUM(C1:C3), "), call("IF", 2));
    assert_eq!(at("=IF(A1, SUM(C1, C2"), call("SUM", 1), "the innermost one");
    assert_eq!(at("=SUM('Costs (old, 2024)'!A1, 2"), call("SUM", 1), "brackets in a sheet's name");
    assert_eq!(at("=SUM({1,2;3,4}, 2"), call("SUM", 1), "commas in braces are not parts");
    assert_eq!(at("=SUM({1,2"), call("SUM", 0));
    assert_eq!(at("=SUM(Table[a,b], 2"), call("SUM", 1));
    assert_eq!(at("=SUM(A1)"), None, "behind the closing bracket");
    assert_eq!(at("=(A1"), None);
    assert_eq!(at("=C25*2"), None);
    assert_eq!(place("=SUM(1;2", ';').call.map(|c| c.arg), Some(1), "the edit's own separator");
}

#[test]
fn a_part_that_begins_is_told_from_one_being_typed() {
    let p = |t: &str| {
        let p = place(t, ',');
        (p.fresh, p.call.is_some_and(|c| c.empty))
    };
    assert_eq!(p("=SUM("), (true, true));
    assert_eq!(p("=SUM(  "), (true, true));
    assert_eq!(p("=SUM(A1"), (false, false));
    assert_eq!(p("=SUM(A1, "), (true, false));
    assert_eq!(p("=IF(("), (true, false));
    assert_eq!(p("=TEXT(A1, \"a, "), (false, false), "a comma in a text begins nothing");
    assert_eq!(p("=SUM(MAX(1), "), (true, false));
    assert_eq!(p("=SUM(\""), (false, false));
}

#[test]
fn a_selected_part_is_only_read_when_it_stands_alone() {
    assert!(stands_alone("C22*2", ','));
    assert!(stands_alone("SUM(A1, B1)", ','));
    assert!(stands_alone("\"a, b\"", ','));
    assert!(!stands_alone("A1, B1", ','));
    assert!(!stands_alone("A1)+2", ','));
}

#[test]
fn a_signature_becomes_parts() {
    let s = Signature::parse("SUMIFS(sum_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)").unwrap();
    assert_eq!(
        s.tokens.iter().map(|t| t.shown.as_str()).collect::<Vec<_>>().join(", "),
        "sum_range, criteria_range1, criteria1, [criteria_range2, criteria2], …"
    );
    assert_eq!(s.required(), 3);
    let names: Vec<&str> = (0..9).map(|i| s.tokens[s.token_at(i).unwrap()].name.as_str()).collect();
    assert_eq!(
        names,
        ["sum_range", "criteria_range1", "criteria1", "criteria_range2", "criteria2", "criteria_range2", "criteria2", "criteria_range2", "criteria2"]
    );

    let s = Signature::parse("IFS(test1, value1, ...)").unwrap();
    assert_eq!((0..5).map(|i| s.token_at(i).unwrap()).collect::<Vec<_>>(), [0, 1, 0, 1, 0]);
    let s = Signature::parse("SUM(number1, [number2], ...)").unwrap();
    assert_eq!((0..4).map(|i| s.token_at(i).unwrap()).collect::<Vec<_>>(), [0, 1, 1, 1]);
    let s = Signature::parse("LET(name1, value1, ..., calculation)").unwrap();
    assert_eq!((s.required(), s.token_at(1), s.token_at(2), s.token_at(3)), (3, Some(1), Some(3), Some(1)));
    let s = Signature::parse("LAMBDA([parameter1, ...], calculation)").unwrap();
    assert_eq!((s.required(), s.token_at(0), s.token_at(1)), (1, Some(0), Some(2)));
    let s = Signature::parse("ROUND(number, num_digits)").unwrap();
    assert_eq!((s.token_at(1), s.token_at(2)), (Some(1), None), "one part too many belongs nowhere");
    assert_eq!(Signature::parse("TODAY()").unwrap().tokens, []);
}
