//! Tests for reading the process's own CPU time and memory: the parsers, a fake `/proc` tree,
//! and a fake and the real `ps`.

use super::*;
use crate::testutil::TempDir;
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// A `/proc/<pid>/stat` line with the given `utime` and `stime` ticks.
fn stat_line(name: &str, user: &str, system: &str) -> String {
    format!(
        "42 ({name}) S 1 42 42 0 -1 4194304 100 0 0 0 {user} {system} 0 0 20 0 3 0 777 1000 50 \
         18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 2 0 0 0 0 0\n"
    )
}

#[test]
fn cpu_time_is_user_plus_system_ticks_in_microseconds() {
    assert_eq!(
        parse_proc_cpu(&stat_line("ccworld", "150", "25")),
        Some(1_750_000)
    );
    assert_eq!(parse_proc_cpu(&stat_line("ccworld", "0", "0")), Some(0));
    assert_eq!(
        parse_proc_cpu(&stat_line("ccworld", "0", "1")),
        Some(10_000)
    );
}

#[test]
fn a_command_name_with_spaces_and_parentheses_does_not_shift_the_fields() {
    let line = stat_line("a b) (c", "7", "3");
    assert_eq!(parse_proc_cpu(&line), Some(100_000));
}

#[test]
fn a_damaged_stat_line_has_no_cpu_time() {
    assert_eq!(parse_proc_cpu(""), None);
    assert_eq!(parse_proc_cpu("42 (x) S 1 2 3"), None);
    assert_eq!(parse_proc_cpu(&stat_line("x", "abc", "0")), None);
    assert_eq!(parse_proc_cpu(&stat_line("x", "0", "-1")), None);
    let (max, over) = (u64::MAX.to_string(), (u64::MAX / 10_000 + 1).to_string());
    assert_eq!(parse_proc_cpu(&stat_line("x", &max, "1")), None);
    assert_eq!(parse_proc_cpu(&stat_line("x", &over, "0")), None);
}

#[test]
fn resident_memory_is_vmrss_in_bytes() {
    let status = "Name:\tccworld\nVmPeak:\t  9000 kB\nVmRSS:\t   26880 kB\nThreads:\t4\n";
    assert_eq!(parse_proc_rss(status), Some(26_880 * 1024));
    assert_eq!(parse_proc_rss("Name:\tx\n"), None);
    assert_eq!(parse_proc_rss("VmRSS:\tmany kB\n"), None);
    assert_eq!(parse_proc_rss("VmRSS:\t12\n"), None);
    assert_eq!(parse_proc_rss(&format!("VmRSS:\t{} kB\n", u64::MAX)), None);
}

#[test]
fn ps_output_is_cpu_time_and_kilobytes() {
    assert_eq!(
        parse_ps("  0:01.50  26880\n"),
        Some(Reading {
            cpu_us: 1_500_000,
            rss: 26_880 * 1024
        })
    );
    let cpu = |text| parse_ps(text).map(|r| r.cpu_us);
    // macOS counts minutes past 59 instead of hours.
    assert_eq!(cpu("550:51.97 56272"), Some(33_051_970_000));
    assert_eq!(cpu("1:02:03 10"), Some(3_723_000_000));
    assert_eq!(cpu("2-01:00:00 10"), Some(176_400_000_000));
    assert_eq!(cpu("0:00.1 10"), Some(100_000));
    assert_eq!(cpu("0:00.123456789 10"), Some(123_456));
    assert_eq!(cpu("0:05 10"), Some(5_000_000));
}

#[test]
fn ps_output_that_is_not_two_fields_of_the_right_shape_is_nothing() {
    for bad in [
        "",
        "0:01.50",
        "0:01.50 abc",
        "0:01.50 10 extra",
        "5 10",
        "1:2:3:4 10",
        "a:01.00 10",
        "0:0x.00 10",
        "0:01.x5 10",
        "x-0:01:00 10",
        "0:-1.00 10",
        "0:01.50 -5",
    ] {
        assert_eq!(parse_ps(bad), None, "{bad:?}");
    }
    assert_eq!(parse_ps(&format!("0:01.50 {}", u64::MAX)), None);
}

#[test]
fn a_proc_tree_is_read_through_self() {
    let dir = TempDir::new("proc-reader");
    dir.write("self/stat", &stat_line("ccworld", "200", "50"));
    dir.write("self/status", "Name:\tccworld\nVmRSS:\t 1000 kB\n");
    let reader = Reader::proc(dir.path());
    assert_eq!(
        reader.read(),
        Some(Reading {
            cpu_us: 2_500_000,
            rss: 1_024_000
        })
    );
    assert_eq!(
        (reader.name(), reader.spawns(), reader.every_s()),
        ("proc", false, 1)
    );
}

#[test]
fn a_proc_tree_missing_a_file_or_holding_junk_gives_no_reading() {
    let dir = TempDir::new("proc-reader-bad");
    assert_eq!(Reader::proc(dir.path()).read(), None);
    dir.write("self/stat", &stat_line("ccworld", "1", "1"));
    assert_eq!(Reader::proc(dir.path()).read(), None);
    dir.write("self/status", "nothing\n");
    assert_eq!(Reader::proc(dir.path()).read(), None);
    dir.write("self/status", "VmRSS: 4 kB\n");
    assert!(Reader::proc(dir.path()).read().is_some());
    dir.write("self/stat", "garbage");
    assert_eq!(Reader::proc(dir.path()).read(), None);
}

/// A `ps` that prints `answer` and records its arguments in a file beside it.
fn fake_ps(dir: &TempDir, answer: &str) -> PathBuf {
    let path = dir.path().join("ps");
    let script = format!(
        "#!/bin/sh\necho \"$@\" > '{}'\necho '{answer}'\n",
        dir.path().join("args").display()
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn ps_is_asked_for_cpu_time_and_memory_of_the_pid_and_its_answer_is_parsed() {
    let dir = TempDir::new("ps-reader");
    let ps = fake_ps(&dir, "  3:00.25  2048");
    let reader = Reader::ps(&ps, 4242);
    assert_eq!(
        reader.read(),
        Some(Reading {
            cpu_us: 180_250_000,
            rss: 2_048 * 1024
        })
    );
    let args = fs::read_to_string(dir.path().join("args")).unwrap();
    assert_eq!(args.trim(), "-o cputime=,rss= -p 4242");
    assert_eq!(
        (reader.name(), reader.spawns(), reader.every_s()),
        ("ps", true, PS_EVERY_S)
    );
}

#[test]
fn a_ps_that_prints_nonsense_or_is_missing_gives_no_reading() {
    let dir = TempDir::new("ps-reader-bad");
    let ps = fake_ps(&dir, "no such process");
    assert_eq!(Reader::ps(&ps, 1).read(), None);
    assert_eq!(Reader::ps(&dir.path().join("absent"), 1).read(), None);
}

#[test]
fn the_real_ps_reads_this_process() {
    let Some(ps) = ccworld_term::find_program("ps", Some("/bin:/usr/bin"), &|p| p.is_file()) else {
        return;
    };
    let got = Reader::ps(&ps, std::process::id()).read().unwrap();
    assert!(got.rss > 100_000, "{got:?}");
    assert!(got.cpu_us < 3_600_000_000, "{got:?}");
}

#[cfg(target_os = "linux")]
#[test]
fn the_real_proc_reads_this_process() {
    let got = Reader::proc(Path::new("/proc")).read().unwrap();
    assert!(got.rss > 100_000, "{got:?}");
}

#[test]
fn the_system_reader_prefers_proc_and_falls_back_to_ps() {
    let ps = Path::new("/bin/ps");
    let name = |reader: Option<Reader>| reader.map(|r| r.name());
    assert_eq!(name(Reader::system(true, Some(ps))), Some("proc"));
    assert_eq!(name(Reader::system(true, None)), Some("proc"));
    assert_eq!(name(Reader::system(false, Some(ps))), Some("ps"));
    assert_eq!(name(Reader::system(false, None)), None);
}
