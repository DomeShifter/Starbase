//! What "2-4, 7" in a print screen means (card 648); no egui.

/// The pages `typed` names out of `count`, counted from 0, in order and each once; else what to say.
/// `one` and `many`: what is counted ("slide", "slides"). "3-" goes to the end, "-3" starts at the first.
pub fn read(typed: &str, count: usize, one: &str, many: &str) -> Result<Vec<usize>, String> {
    let how = || format!("Type which {many} to print, like 1-3, 5");
    let mut plain = typed.replace(['\u{2013}', '\u{2014}'], "-");
    // "1 - 3" is one range; any other space parts two.
    while plain.contains(" -") || plain.contains("- ") {
        plain = plain.replace(" -", "-").replace("- ", "-");
    }
    let number = |s: &str| s.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(how);
    let mut on = vec![false; count];
    let mut any = false;
    for part in plain.split([',', ';']).flat_map(str::split_whitespace) {
        any = true;
        let (from, to) = match part.split_once('-') {
            None => (number(part)?, number(part)?),
            Some(("", "")) => return Err(how()),
            Some((a, "")) => (number(a)?, count),
            Some(("", b)) => (1, number(b)?),
            Some((a, b)) => (number(a)?.min(number(b)?), number(a)?.max(number(b)?)),
        };
        if from > count || to > count {
            return Err(match count {
                1 => format!("There is only 1 {one}"),
                n => format!("There are only {n} {many}"),
            });
        }
        on[from - 1..to].fill(true);
    }
    if !any {
        return Err(how());
    }
    Ok(on.iter().enumerate().filter_map(|(i, on)| on.then_some(i)).collect())
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn numbers_and_ranges_are_read_in_order_and_once() {
        let r = |s: &str| read(s, 9, "slide", "slides").map(|v| v.iter().map(|i| i + 1).collect::<Vec<_>>());
        for (typed, want) in [
            ("2-4, 7", vec![2, 3, 4, 7]),
            ("7,2-4", vec![2, 3, 4, 7]),
            ("1 - 3; 5", vec![1, 2, 3, 5]),
            ("1\u{2013}3 5", vec![1, 2, 3, 5]),
            ("4-2, 3, 3", vec![2, 3, 4]),
            ("8-", vec![8, 9]),
            ("-2", vec![1, 2]),
            ("9,", vec![9]),
        ] {
            assert_eq!(r(typed), Ok(want), "{typed}");
        }
        for typed in ["", "  ", ",", "-", "a", "1-b", "0", "0-3", "1-2-3", "99999999999999999999999"] {
            assert_eq!(r(typed), Err("Type which slides to print, like 1-3, 5".into()), "{typed:?}");
        }
        assert_eq!(r("3, 12"), Err("There are only 9 slides".into()));
        assert_eq!(r("10-"), Err("There are only 9 slides".into()));
        assert_eq!(read("2", 1, "page", "pages"), Err("There is only 1 page".into()));
    }
}
