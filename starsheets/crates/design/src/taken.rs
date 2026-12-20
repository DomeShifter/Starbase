//! Taken dates and places as the detail rules read them: which date is earlier, whether two
//! dates are the same moment, how exact a place is, how far apart two places are. Moved here
//! from the server's `keep_merge` (card 368 S3b) so the shared giver rule
//! (`lookalike_arrive::arriving_all`) and the merge that writes rank a value with one code.

fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy
}

/// A taken date (`YYYY-MM-DDTHH:MM:SS[+HH:MM]`) as (local seconds, zone offset in seconds if
/// known). The seconds count from the calendar's own start, not from 1970: compare two of
/// these, never one with a clock reading.
pub fn moment(s: &str) -> Option<(i64, Option<i64>)> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let local = days(n(0..4)?, n(5..7)?, n(8..10)?) * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?;
    let zone = match s.get(19..) {
        Some(z) if z.len() == 6 => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            Some(sign * (z.get(1..3)?.parse::<i64>().ok()? * 3600 + z.get(4..6)?.parse::<i64>().ok()? * 60))
        }
        _ => None,
    };
    Some((local, zone))
}

/// Whether two taken dates are the same moment: equal instants, or the same local time when one
/// has no zone.
pub fn same_moment(a: &str, b: &str) -> bool {
    match (moment(a), moment(b)) {
        (Some((la, Some(za))), Some((lb, Some(zb)))) => la - za == lb - zb,
        (Some((la, _)), Some((lb, _))) => la == lb,
        _ => a == b,
    }
}

/// `a` is earlier than `b` (instants when both have a zone, else local times). A date that
/// does not read is never earlier and nothing is earlier than it.
pub fn earlier(a: &str, b: &str) -> bool {
    match (moment(a), moment(b)) {
        (Some((la, Some(za))), Some((lb, Some(zb)))) => la - za < lb - zb,
        (Some((la, _)), Some((lb, _))) => la < lb,
        _ => false,
    }
}

/// Both dates are written on the same calendar day (the text's own day, no zone applied).
pub fn same_day(a: &str, b: &str) -> bool {
    a.get(..10) == b.get(..10)
}

/// `a` was taken on an earlier DAY than `b` (card 368 S13b): [`earlier`] and not [`same_day`].
/// The ONE rule for "an earlier date taken": Keep's replace (`lookalike_arrive`) and the best
/// copy's check 10 (server `best_copy`) both ask it, so the page never ticks a copy as taken
/// earliest whose date Keep would then replace.
pub fn earlier_day(a: &str, b: &str) -> bool {
    earlier(a, b) && !same_day(a, b)
}

/// How many decimal places a coordinate was recorded with (how exact a place is).
pub fn decimals(v: f64) -> usize {
    let s = format!("{v}");
    s.split_once('.').map_or(0, |(_, f)| f.len().min(12))
}

/// Metres between two places.
pub fn metres(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (p1, p2) = (a.0.to_radians(), b.0.to_radians());
    let (dp, dl) = ((b.0 - a.0).to_radians(), (b.1 - a.1).to_radians());
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().min(1.0).asin()
}
