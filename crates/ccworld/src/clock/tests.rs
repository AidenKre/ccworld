//! Tests for `clock`.

use super::*;
use std::cell::RefCell;
use std::rc::Rc;

/// A fake `date`: records every call and answers from `reply`.
fn recorder(
    reply: impl Fn(&[&str]) -> Option<String> + 'static,
) -> (Box<DateFn>, Rc<RefCell<Vec<String>>>) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let seen = log.clone();
    let f = move |args: &[&str]| {
        seen.borrow_mut().push(args.join(" "));
        reply(args)
    };
    (Box::new(f), log)
}

#[test]
fn iso_epoch_and_exact_value() {
    assert_eq!(parse_iso_ms("1970-01-01T00:00:00Z"), Some(0));
    // 2026-12-03 is day 20_790 since the epoch: 20_790 * 86_400 + 10 h.
    assert_eq!(
        parse_iso_ms("2026-12-03T10:00:00.123Z"),
        Some(1_796_292_000_123)
    );
}

#[test]
fn iso_offset_fraction_and_zone_forms() {
    assert_eq!(parse_iso_ms("1970-01-02T01:00:00+01:00"), Some(86_400_000));
    assert_eq!(parse_iso_ms("1970-01-01T00:00:00-01:30"), Some(5_400_000));
    assert_eq!(parse_iso_ms("1970-01-01T00:00:00.5Z"), Some(500));
    assert_eq!(parse_iso_ms("1970-01-01T00:00:00.123456789Z"), Some(123));
    assert_eq!(parse_iso_ms("1970-01-01T00:00:01"), Some(1000));
    assert_eq!(parse_iso_ms("1970-01-01T00:00:00.1234567890Z"), None);
    assert_eq!(parse_iso_ms("1970-01-01T00:00:00.Z"), None);
}

#[test]
fn iso_calendar_validation() {
    assert!(parse_iso_ms("2024-02-29T00:00:00Z").is_some());
    assert_eq!(parse_iso_ms("2023-02-29T00:00:00Z"), None);
    assert!(parse_iso_ms("2000-02-29T00:00:00Z").is_some());
    assert_eq!(parse_iso_ms("1900-02-29T00:00:00Z"), None);
    assert_eq!(parse_iso_ms("2024-04-31T00:00:00Z"), None);
    assert!(parse_iso_ms("2024-04-30T23:59:59Z").is_some());
    assert_eq!(parse_iso_ms("2024-13-01T00:00:00Z"), None);
    assert_eq!(parse_iso_ms("2024-00-01T00:00:00Z"), None);
    assert_eq!(parse_iso_ms("2024-01-00T00:00:00Z"), None);
    assert_eq!(parse_iso_ms("2024-01-01T24:00:00Z"), None);
    assert_eq!(parse_iso_ms("2024-01-01T00:60:00Z"), None);
    assert_eq!(parse_iso_ms("2024-01-01T00:00:60Z"), None);
    assert_eq!(parse_iso_ms("2024-01-01T00:00:00+24:00"), None);
    assert_eq!(parse_iso_ms("2024-01-01T00:00:00+01:60"), None);
}

#[test]
fn iso_rejects_junk_without_panicking() {
    for s in [
        "",
        "2024",
        "2024-01-01",
        "2024-01-01 00:00:00Z",
        "2024-01-01T00:00:00X",
        "2024-01-01T00:00:00+0100",
        "2024-01-01T00:00:00Zjunk",
        "２０２４-01-01T00:00:00Z",
        "2024-01-01T00:00:0é",
        "é2024-01-01T00:00:00Z",
        "1969-12-31T23:59:59Z",
    ] {
        assert_eq!(parse_iso_ms(s), None, "{s}");
    }
}

#[test]
fn offset_parsing() {
    assert_eq!(parse_offset("+0000"), Some(0));
    assert_eq!(parse_offset("+0130"), Some(5400));
    assert_eq!(parse_offset("+0530"), Some(19_800));
    assert_eq!(parse_offset("-0800"), Some(-28_800));
    for s in [
        "0100", "+01", "", "+0160", "+9959", "+2360", "+01:30", "*0100", "+01é0",
    ] {
        assert_eq!(parse_offset(s), None, "{s}");
    }
}

#[test]
fn current_runs_once_then_caches() {
    let (date, log) = recorder(|_| Some("+0100".into()));
    let mut o = Offsets::new();
    // 1000 s is 00:16:40 UTC, far from a boundary.
    assert_eq!(o.current(1000, &*date), 3600);
    assert_eq!(o.current(1001, &*date), 3600);
    assert_eq!(*log.borrow(), vec!["+%z"]);
}

#[test]
fn current_refreshes_at_half_hour_boundary() {
    let (date, log) = recorder(|_| Some("+0100".into()));
    let mut o = Offsets::new();
    o.current(1799, &*date);
    o.current(1799, &*date);
    assert_eq!(log.borrow().len(), 1);
    o.current(1800, &*date);
    assert_eq!(log.borrow().len(), 2);
}

#[test]
fn current_refreshes_after_ten_minutes() {
    let (date, log) = recorder(|_| Some("+0100".into()));
    let mut o = Offsets::new();
    o.current(0, &*date);
    o.current(599, &*date);
    assert_eq!(log.borrow().len(), 1);
    o.current(600, &*date);
    assert_eq!(log.borrow().len(), 2);
}

#[test]
fn current_is_zero_for_junk_and_does_not_respawn_each_call() {
    let (date, log) = recorder(|_| Some("junk".into()));
    let mut o = Offsets::new();
    assert_eq!(o.current(10, &*date), 0);
    assert_eq!(o.current(11, &*date), 0);
    assert_eq!(log.borrow().len(), 1);
    let (none, _) = recorder(|_| None);
    assert_eq!(Offsets::new().current(10, &*none), 0);
}

#[test]
fn at_tries_bsd_then_gnu_and_caches() {
    let (date, log) = recorder(|a| (a[0] == "-d").then(|| "-0800".to_string()));
    let mut o = Offsets::new();
    assert_eq!(o.at(5000, 0, &*date), -28_800);
    assert_eq!(*log.borrow(), vec!["-r 5000 +%z", "-d @5000 +%z"]);
    assert_eq!(o.at(5000, 0, &*date), -28_800);
    assert_eq!(log.borrow().len(), 2);
}

#[test]
fn at_uses_bsd_result_without_trying_gnu() {
    let (date, log) = recorder(|_| Some("+0200".into()));
    assert_eq!(Offsets::new().at(7, 0, &*date), 7200);
    assert_eq!(*log.borrow(), vec!["-r 7 +%z"]);
}

#[test]
fn at_falls_back_to_current_and_caches_the_failure() {
    let (date, log) = recorder(|a| (a == ["+%z"]).then(|| "+0300".to_string()));
    let mut o = Offsets::new();
    assert_eq!(o.at(9, 0, &*date), 10_800);
    assert_eq!(log.borrow().len(), 3);
    assert_eq!(o.at(9, 0, &*date), 10_800);
    assert_eq!(o.at(9, 5000, &*date), 10_800);
    assert_eq!(log.borrow().len(), 3);
}

#[test]
fn current_keeps_the_last_good_offset_when_a_read_fails() {
    let good = Rc::new(RefCell::new(true));
    let flag = good.clone();
    let (date, log) = recorder(move |_| flag.borrow().then(|| "+0100".to_string()));
    let mut o = Offsets::new();
    assert_eq!(o.current(0, &*date), 3600);
    *good.borrow_mut() = false;
    assert_eq!(o.current(600, &*date), 3600);
    assert_eq!(o.current(629, &*date), 3600);
    assert_eq!(log.borrow().len(), 2);
    assert_eq!(o.current(630, &*date), 3600);
    assert_eq!(log.borrow().len(), 3);
    *good.borrow_mut() = true;
    let (date2, _) = recorder(|_| Some("+0200".into()));
    assert_eq!(o.current(660, &*date2), 7200);
}

#[test]
fn at_follows_a_zone_change_seen_by_current() {
    let zone = Rc::new(RefCell::new("+0100"));
    let z = zone.clone();
    let (date, _) = recorder(move |_| Some((*z.borrow()).to_string()));
    let mut o = Offsets::new();
    o.current(0, &*date);
    assert_eq!(o.at(5000, 0, &*date), 3600);
    *zone.borrow_mut() = "-0500";
    assert_eq!(o.current(600, &*date), -18_000);
    assert_eq!(o.at(5000, 600, &*date), -18_000);
}

#[test]
fn at_keeps_its_cache_when_current_reads_the_same_zone() {
    let (date, log) = recorder(|_| Some("+0100".into()));
    let mut o = Offsets::new();
    o.current(0, &*date);
    o.at(5000, 0, &*date);
    o.current(600, &*date);
    let before = log.borrow().len();
    o.at(5000, 600, &*date);
    assert_eq!(log.borrow().len(), before);
}

#[test]
fn a_zero_cached_before_any_good_read_is_replaced_once_date_works() {
    let works = Rc::new(RefCell::new(false));
    let flag = works.clone();
    let (date, _) = recorder(move |_| flag.borrow().then(|| "+0100".to_string()));
    let mut o = Offsets::new();
    assert_eq!(o.at(5000, 0, &*date), 0);
    *works.borrow_mut() = true;
    assert_eq!(o.current(600, &*date), 3600);
    assert_eq!(o.at(5000, 600, &*date), 3600);
}

#[test]
fn at_evicts_the_oldest_after_sixteen() {
    let (date, log) = recorder(|_| Some("+0100".into()));
    let mut o = Offsets::new();
    for e in 0..16 {
        o.at(e, 0, &*date);
    }
    assert_eq!(log.borrow().len(), 16);
    o.at(1, 0, &*date);
    assert_eq!(log.borrow().len(), 16);
    o.at(16, 0, &*date);
    assert_eq!(log.borrow().len(), 17);
    o.at(1, 0, &*date);
    assert_eq!(log.borrow().len(), 17);
    o.at(0, 0, &*date);
    assert_eq!(log.borrow().len(), 18);
}

const H24: Hours = Hours::TwentyFour;
const H12: Hours = Hours::Twelve;

#[test]
fn the_24_hour_time_formats_and_wraps() {
    assert_eq!(time_of_day(0, 0, H24), "00:00");
    assert_eq!(time_of_day(3600 * 13 + 300, 0, H24), "13:05");
    assert_eq!(time_of_day(3600 * 13 + 300, -3600, H24), "12:05");
    assert_eq!(time_of_day(1800, -3600, H24), "23:30");
    assert_eq!(time_of_day(86_399, 0, H24), "23:59");
    assert_eq!(time_of_day(86_399, 3600, H24), "00:59");
}

#[test]
fn the_12_hour_time_has_no_leading_zero_and_names_the_half_day() {
    assert_eq!(time_of_day(0, 0, H12), "12:00 AM");
    assert_eq!(time_of_day(60, 0, H12), "12:01 AM");
    assert_eq!(time_of_day(3600 + 300, 0, H12), "1:05 AM");
    assert_eq!(time_of_day(3600 * 11 + 3540, 0, H12), "11:59 AM");
    assert_eq!(time_of_day(3600 * 12, 0, H12), "12:00 PM");
    assert_eq!(time_of_day(3600 * 13 + 300, 0, H12), "1:05 PM");
    assert_eq!(time_of_day(86_399, 0, H12), "11:59 PM");
    assert_eq!(time_of_day(3600 * 13 + 300, -3600, H12), "12:05 PM");
    assert_eq!(time_of_day(1800, -3600, H12), "11:30 PM");
    assert_eq!(time_of_day(86_399, 3600, H12), "12:59 AM");
}

#[test]
fn the_hours_choice_is_written_and_read_as_a_word() {
    assert_eq!(Hours::default(), H24);
    for hours in [H24, H12] {
        assert_eq!(Hours::from_text(hours.text()), Some(hours));
    }
    assert_eq!(Hours::from_text("24h"), Some(H24));
    assert_eq!(Hours::from_text("12h"), Some(H12));
    assert_eq!(Hours::from_text("24"), None);
    assert_eq!(Hours::from_text(""), None);
}

#[test]
fn the_largest_timestamp_does_not_overflow_in_any_zone() {
    for offset in [i32::MIN, -43_200, 0, 3600, 50_400, i32::MAX] {
        assert_eq!(time_of_day(u64::MAX, offset, H24).len(), 5);
        assert!((7..=8).contains(&time_of_day(u64::MAX, offset, H12).len()));
        assert_eq!(weekday(u64::MAX, offset).len(), 3);
        assert!(same_local_day((u64::MAX, offset), (u64::MAX - 1, offset)));
    }
}

#[test]
fn only_times_up_to_year_9999_are_plausible() {
    assert_eq!(plausible_epoch_s(0), Some(0));
    assert_eq!(plausible_epoch_s(MAX_EPOCH_S), Some(MAX_EPOCH_S));
    assert_eq!(plausible_epoch_s(MAX_EPOCH_S + 1), None);
    assert_eq!(plausible_epoch_s(u64::MAX), None);
    assert_eq!(
        parse_iso_ms("9999-12-31T23:59:59Z"),
        Some(MAX_EPOCH_S * 1000)
    );
}

#[test]
fn weekday_cycles_and_follows_offset() {
    assert_eq!(weekday(0, 0), "Thu");
    let names: Vec<_> = (0..8).map(|d| weekday(d * 86_400, 0)).collect();
    assert_eq!(
        names,
        ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed", "Thu"]
    );
    assert_eq!(weekday(0, -3600), "Wed");
    assert_eq!(weekday(86_399, 1), "Fri");
    assert_eq!(weekday(86_399, 0), "Thu");
}

#[test]
fn same_local_day_at_midnight() {
    assert!(same_local_day((0, 0), (86_399, 0)));
    assert!(!same_local_day((86_399, 0), (86_400, 0)));
    assert!(same_local_day((86_399, -1), (86_400, -1)));
    assert!(same_local_day((86_398, -1), (86_399, -1)));
    // Each instant counts in the offset of its own.
    assert!(!same_local_day((82_800, 0), (86_400, 3600)));
    assert!(same_local_day((82_800, 3600), (86_400, 0)));
}

#[test]
fn iso_combines_every_field() {
    assert_eq!(parse_iso_ms("1970-01-01T01:02:03Z"), Some(3_723_000));
    assert_eq!(parse_iso_ms("1970-01-01T00:00:00.001Z"), Some(1));
    assert_eq!(parse_iso_ms("1970-01-01T00:00:00.01Z"), Some(10));
    assert_eq!(
        parse_iso_ms("2100-02-28T00:00:00Z"),
        Some(4_107_456_000_000)
    );
    assert_eq!(parse_iso_ms("2100-02-29T00:00:00Z"), None);
    assert_eq!(parse_iso_ms("2000-03-01T00:00:00Z"), Some(951_868_800_000));
}

#[test]
fn zone_and_offset_bounds_are_inclusive() {
    assert_eq!(parse_iso_ms("1970-01-02T00:00:00+23:59"), Some(60_000));
    assert_eq!(parse_iso_ms("1970-01-01T01:00:00+00:59"), Some(60_000));
    // After the epoch, so a rejection here is the zone's, not a negative instant's.
    assert_eq!(parse_iso_ms("1970-01-02T00:00:00+01:00"), Some(82_800_000));
    assert_eq!(parse_iso_ms("1970-01-02T00:00:00+01:00X"), None);
    assert_eq!(parse_iso_ms("1970-01-02T00:00:00+01x00"), None);
    assert_eq!(parse_iso_ms("1970-01-02T00:00:00+12"), None);
    assert_eq!(parse_iso_ms("1970-01-02T00:00:00+01:0"), None);
    assert_eq!(parse_iso_ms("1970-01-02T00:00:00+0100:"), None);
    assert_eq!(parse_offset("+2359"), Some(86_340));
    assert_eq!(parse_offset("-0059"), Some(-3540));
}

#[test]
fn wrappers_run_for_real() {
    let date = ccworld_term::find_program("date", Some("/bin:/usr/bin"), &|p| p.is_file());
    let date = date.as_deref();
    assert!(parse_offset(&system_date(date, &["+%z"]).unwrap()).is_some());
    assert!(system_date(date, &["--no-such-option-x"]).is_none());
    assert!(system_date(None, &["+%z"]).is_none());
    assert!(now_ms() > 1_764_547_200_000);
}

#[test]
fn day_month_names_the_local_date_across_leap_days_and_year_ends() {
    assert_eq!(day_month(0, 0), "1 Jan");
    assert_eq!(day_month(1_709_164_800, 0), "29 Feb");
    assert_eq!(day_month(1_709_164_800 + 86_400, 0), "1 Mar");
    assert_eq!(day_month(1_704_067_200 - 1, 0), "31 Dec");
    assert_eq!(day_month(1_704_067_200, 0), "1 Jan");
    assert_eq!(day_month(1_704_067_200 - 3_600, 3_600), "1 Jan");
    assert_eq!(day_month(1_704_067_200, -1), "31 Dec");
    assert_eq!(day_month(1_698_969_600, 0), "3 Nov");
    assert_eq!(day_month(1_698_969_600 - 86_400 * 3, 0), "31 Oct");
    assert!(day_month(u64::MAX, 0).len() > 3);
}

#[test]
fn try_at_remembers_an_answer_and_never_a_failure() {
    let works = Rc::new(RefCell::new(false));
    let on = works.clone();
    let (date, log) = recorder(move |_| (*on.borrow()).then(|| "+0530".to_owned()));
    let mut offsets = Offsets::new();
    assert_eq!(offsets.try_at(100, &*date), None);
    assert_eq!(offsets.try_at(100, &*date), None);
    // Both forms of `date` were tried, each time.
    assert_eq!(log.borrow().len(), 4);
    *works.borrow_mut() = true;
    assert_eq!(offsets.try_at(100, &*date), Some(19_800));
    let spent = log.borrow().len();
    assert_eq!(offsets.try_at(100, &*date), Some(19_800));
    assert_eq!(log.borrow().len(), spent, "an answer is asked for once");
}

#[test]
fn at_still_settles_an_instant_with_the_current_offset_when_date_fails() {
    let (date, log) = recorder(|_| None);
    let mut offsets = Offsets::new();
    assert_eq!(offsets.at(100, 1_000, &*date), 0);
    let spent = log.borrow().len();
    assert_eq!(offsets.at(100, 1_000, &*date), 0);
    assert_eq!(log.borrow().len(), spent);
}
