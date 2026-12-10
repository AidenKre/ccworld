//! How the table writes a count and a share: short enough for its columns, never rounded up
//! into the next unit.
//!
//! Must not know: columns, rows, colours.

/// The most a count is shown as: five digits and a unit, so six cells at the most.
const MAX_GIGA: u64 = 99_999;

/// `n` in at most six cells: exact below 1000, then `9.9k`, `412k`, `1.2M`, `412M`, `1.2G`. The
/// digits are cut, not rounded, so `999_999` is `999k` and never `1000k`, and no count is shown
/// as more than it is.
pub fn short_count(n: u64) -> String {
    let (unit, letter) = match n {
        0..1_000 => return n.to_string(),
        1_000..1_000_000 => (1_000, 'k'),
        1_000_000..1_000_000_000 => (1_000_000, 'M'),
        _ => (1_000_000_000, 'G'),
    };
    let whole = n / unit;
    if whole >= 10 {
        return format!("{}{letter}", whole.min(MAX_GIGA));
    }
    format!("{whole}.{}{letter}", n % unit / (unit / 10))
}

/// `permille` thousandths as a whole percent: `42%`, `<1%` for a part too small to round to one,
/// and an empty string for none.
pub fn percent(permille: Option<u16>) -> String {
    match permille {
        None => String::new(),
        Some(0) => "0%".to_owned(),
        Some(p) if p < 5 => "<1%".to_owned(),
        Some(p) => format!("{}%", p.saturating_add(5) / 10),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_below_a_thousand_are_exact() {
        assert_eq!(short_count(0), "0");
        assert_eq!(short_count(7), "7");
        assert_eq!(short_count(999), "999");
    }

    #[test]
    fn thousands_keep_one_decimal_below_ten_and_none_above() {
        assert_eq!(short_count(1_000), "1.0k");
        assert_eq!(short_count(1_999), "1.9k");
        assert_eq!(short_count(9_999), "9.9k");
        assert_eq!(short_count(10_000), "10k");
        assert_eq!(short_count(412_345), "412k");
        assert_eq!(short_count(999_999), "999k");
    }

    #[test]
    fn millions_and_billions_follow_the_same_pattern() {
        assert_eq!(short_count(1_000_000), "1.0M");
        assert_eq!(short_count(1_234_567), "1.2M");
        assert_eq!(short_count(9_999_999), "9.9M");
        assert_eq!(short_count(10_000_000), "10M");
        assert_eq!(short_count(412_000_000), "412M");
        assert_eq!(short_count(999_999_999), "999M");
        assert_eq!(short_count(1_000_000_000), "1.0G");
        assert_eq!(short_count(1_250_000_000), "1.2G");
        assert_eq!(short_count(12_000_000_000), "12G");
    }

    #[test]
    fn a_count_too_large_for_the_column_stops_at_five_digits() {
        assert_eq!(short_count(u64::MAX), "99999G");
        assert_eq!(short_count(99_999_000_000_000), "99999G");
    }

    #[test]
    fn a_share_is_a_whole_percent_with_tiny_ones_marked() {
        assert_eq!(percent(None), "");
        assert_eq!(percent(Some(0)), "0%");
        assert_eq!(percent(Some(1)), "<1%");
        assert_eq!(percent(Some(4)), "<1%");
        assert_eq!(percent(Some(5)), "1%");
        assert_eq!(percent(Some(424)), "42%");
        assert_eq!(percent(Some(425)), "43%");
        assert_eq!(percent(Some(1000)), "100%");
    }
}
