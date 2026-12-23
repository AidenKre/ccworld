use super::*;
use crate::testutil::{TempDir, answered};

#[test]
fn etime_forms() {
    assert_eq!(parse_etime("05"), Some(5));
    assert_eq!(parse_etime("01:05"), Some(65));
    assert_eq!(parse_etime("02:01:05"), Some(7265));
    assert_eq!(parse_etime("3-02:01:05"), Some(3 * 86_400 + 7265));
    for bad in [
        "",
        "x",
        "1:2:3:4",
        "3-05",
        "3-01:05",
        "-02:01:05",
        "+5",
        "1:-2",
        "a-01:02:03",
        "1::2",
        "99999999999999999999",
    ] {
        assert_eq!(parse_etime(bad), None, "{bad}");
    }
}

#[test]
fn ps_output_becomes_start_times() {
    let out = "  12 01:05\n 345 3-02:01:05\nbad line\n7 xx\n9 05 extra\n  \n";
    let got = parse_ps_starts(out, 1_000_000);
    let want = BTreeMap::from([(12, 1_000_000 - 65), (345, 1_000_000 - 3 * 86_400 - 7265)]);
    assert_eq!(got, want);
    assert_eq!(parse_ps_starts("1 99:00:00", 5)[&1], 0);
}

fn stat_line(comm: &str, ticks: u64) -> String {
    // State is field 3, then 18 placeholders for fields 4..=21; field 22 follows.
    let mid = vec!["0"; 18].join(" ");
    format!("42 ({comm}) S {mid} {ticks} 0 0\n")
}

#[test]
fn proc_start_counts_from_the_last_paren() {
    assert_eq!(
        parse_proc_start(&stat_line("bash", 12_345), 1000),
        Some(1123)
    );
    assert_eq!(parse_proc_start(&stat_line("a) b (c", 500), 10), Some(15));
    assert_eq!(parse_proc_start("42 (x) S 1 2", 0), None);
    assert_eq!(parse_proc_start("no paren", 0), None);
    assert_eq!(
        parse_proc_start(&stat_line("x", 1).replace(" 1 0 0", " z"), 0),
        None
    );
}

#[test]
fn btime_is_found_among_lines() {
    assert_eq!(
        parse_btime("cpu 1 2\nbtime 1700000000\nprocesses 9\n"),
        Some(1_700_000_000)
    );
    assert_eq!(parse_btime("cpu 1 2\nbtimex 5\n"), None);
    assert_eq!(parse_btime("btime abc\n"), None);
}

#[test]
fn alive_honours_the_start_slack() {
    let starts = BTreeMap::from([(1, 100), (2, 100), (3, 100), (4, 100)]);
    let wanted = [
        (1, Some(110)),
        (2, Some(111)),
        (3, Some(90)),
        (4, None),
        (5, Some(100)),
        (6, None),
    ];
    assert_eq!(alive(&wanted, &starts), BTreeSet::from([1, 2, 3, 4]));
    assert_eq!(alive(&[(4, Some(89))], &starts), BTreeSet::new());
}

#[test]
fn alive_keeps_a_process_started_long_before_its_file() {
    // A session waiting at the trust-folder prompt writes its file only once the folder is
    // trusted, so its process is older than `startedAt` by the whole wait.
    let starts = BTreeMap::from([(1, 850)]);
    assert_eq!(alive(&[(1, Some(1_000))], &starts), BTreeSet::from([1]));
}

#[test]
fn alive_keeps_a_process_up_to_the_slack_after_its_file() {
    let at_slack = 100 + START_SLACK_S;
    let starts = BTreeMap::from([(1, at_slack), (2, at_slack + 1)]);
    assert_eq!(
        alive(&[(1, Some(100)), (2, Some(100))], &starts),
        BTreeSet::from([1])
    );
}

#[test]
fn probe_ps_finds_our_own_pid() {
    let me = std::process::id();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    // A pid that existed and was reaped is a valid argument to every `ps`; pid 0 is a syntax
    // error to procps, which then prints nothing at all.
    let mut gone = std::process::Command::new("true").spawn().unwrap();
    let gone_pid = gone.id();
    gone.wait().unwrap();
    let ps = ccworld_term::find_program("ps", Some("/bin:/usr/bin"), &|p| p.is_file());
    let got = probe_starts(&[me, gone_pid], now, false, ps.as_deref()).unwrap();
    assert_eq!(got.len(), 1);
    assert!(got[&me] <= now);
    assert!(got[&me] + 3600 > now);
    // Every pid gone is an answer, not a probe that failed to run.
    let none = probe_starts(&[gone_pid], now, false, ps.as_deref());
    assert_eq!(none, Some(BTreeMap::new()));
}

#[test]
fn probe_without_ps_could_not_run() {
    let me = std::process::id();
    assert_eq!(probe_starts(&[me], 0, false, None), None);
}

#[test]
fn probe_with_no_pids_is_empty() {
    assert_eq!(probe_starts(&[], 0, false, None), Some(BTreeMap::new()));
    assert_eq!(probe_starts(&[], 0, true, None), Some(BTreeMap::new()));
}

#[cfg(target_os = "linux")]
#[test]
fn probe_proc_finds_our_own_pid() {
    let me = std::process::id();
    let got = probe_starts(&[me], 0, true, None).unwrap();
    assert!(got[&me] > 1_000_000_000);
}

#[test]
fn probe_proc_reads_a_proc_shaped_tree() {
    let dir = TempDir::new("proc");
    dir.write("stat", "cpu 1\nbtime 1000\n");
    dir.write("42/stat", &stat_line("sh", 700));
    dir.write("43/stat", "garbage");
    let got = probe_proc(dir.path(), &[42, 43, 44]);
    assert_eq!(got, Some(BTreeMap::from([(42, 1007)])));
    let bare = TempDir::new("proc2");
    assert_eq!(probe_proc(bare.path(), &[42]), None);
}

#[test]
fn proc_read_caps_are_inclusive() {
    assert_eq!(MAX_PROC_STAT, 1_048_576);
    assert_eq!(MAX_PID_STAT, 4096);
    for (extra, found) in [(0, 1), (1, 0)] {
        let dir = TempDir::new("cap");
        let head = "btime 1000\n";
        let pad = "#".repeat(1_048_576 - head.len() + extra);
        dir.write("stat", &format!("{head}{pad}"));
        dir.write("42/stat", &stat_line("sh", 700));
        let got = probe_proc(dir.path(), &[42]);
        assert_eq!(got.map_or(0, |m| m.len()), found, "stat +{extra}");
    }
    for (extra, found) in [(0, 1), (1, 0)] {
        let dir = TempDir::new("cap2");
        dir.write("stat", "btime 1000\n");
        let body = stat_line("sh", 700);
        let pad = " ".repeat(4096 - body.len() + extra);
        dir.write("42/stat", &format!("{body}{pad}"));
        let got = probe_proc(dir.path(), &[42]);
        assert_eq!(got.map_or(0, |m| m.len()), found, "pid +{extra}");
    }
}

#[test]
fn a_ps_asked_aside_is_not_waited_for_and_answers_as_the_probe_does() {
    let dir = TempDir::new("ask");
    // It answers only once the test lets it, so an early answer would have waited.
    let go = dir.path().join("go");
    let body = format!(
        "while [ ! -e '{}' ]; do sleep 0.01; done\necho '42 00:05'",
        go.display()
    );
    let ps = dir.script("ps", &body);
    let mut asking = ask_starts(&[42], 100, Some(&ps));
    assert_eq!(asking.answer(), None);
    assert_eq!(asking.ran(), Duration::ZERO);
    dir.write("go", "");
    let answer = answered(|| asking.answer());
    assert_eq!(answer, Some(BTreeMap::from([(42, 95)])));
    assert!(asking.ran() > Duration::ZERO);
}

#[test]
fn a_ps_that_never_ends_says_nothing_once_its_deadline_passes() {
    let dir = TempDir::new("ask-hang");
    let ps = dir.script("ps", "exec sleep 30");
    let mut asking = ask_starts(&[42], 100, Some(&ps));
    assert_eq!(answered(|| asking.answer()), None);
}

#[test]
fn asking_without_a_ps_or_about_nobody_answers_at_once() {
    let missing = Path::new("/no/such/ps");
    assert_eq!(ask_starts(&[42], 100, None).answer(), Some(None));
    assert_eq!(ask_starts(&[42], 100, Some(missing)).answer(), Some(None));
    let mut nobody = ask_starts(&[], 100, Some(missing));
    assert_eq!(nobody.answer(), Some(Some(BTreeMap::new())));
    assert_eq!(nobody.ran(), Duration::ZERO);
}
