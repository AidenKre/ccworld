//! Tests for `profile report` and `profile clear` through `run_args`: the output of both
//! forms, the question of `clear`, and that nothing is made when there is nothing to read.

use super::*;

fn runs(w: &World) -> PathBuf {
    w.state().join("profile")
}

fn write_run(w: &World, start_s: u64, text: &str) -> PathBuf {
    w.dir.write(
        &format!(".local/state/ccworld/profile/run-{start_s:010}.jsonl"),
        text,
    )
}

fn sample(t_ms: u64, cpu: u64, fmean: u64) -> String {
    format!(
        r#"{{"kind":"sample","t_ms":{t_ms},"cpu_pct_x100":{cpu},"cpu_window_s":1,"rss":20000000,"cols":272,"rows":80,"frames":2,"bytes":2000,"frame_mean_us":{fmean},"ships":2,"working":1,"self_wall_us":0,"self_rss_est":0}}"#
    )
}

fn two_samples() -> String {
    let header = r#"{"kind":"run","interval_ms":1000}"#;
    format!(
        "{header}\n{}\n{}\n",
        sample(1000, 100, 1000),
        sample(2000, 300, 3000)
    )
}

#[test]
fn with_no_runs_the_report_says_so_in_one_line_and_makes_nothing() {
    let w = World::new();
    let done = run(&w, "", &["profile", "report"]);
    assert_eq!(done.code, 0);
    assert_eq!(
        done.out,
        "ccworld: no profile runs; start one with --profile\n"
    );
    assert_eq!(done.err, "");
    assert!(!runs(&w).exists());
    let json = run(&w, "", &["profile", "report", "--json"]);
    assert_eq!((json.code, json.out.as_str()), (0, "{\"runs\":0}\n"));
}

#[test]
fn the_report_prints_the_text_of_the_runs() {
    let w = World::new();
    write_run(&w, 1_699_999_000, &two_samples());
    let done = run(&w, "", &["profile", "report"]);
    assert_eq!((done.code, done.err.as_str()), (0, ""));
    assert!(
        done.out
            .starts_with("ccworld profile report: 1 run, 0h 00m 02s covered\n"),
        "{}",
        done.out
    );
    let cpu = done
        .out
        .lines()
        .find(|l| l.starts_with("CPU mean"))
        .unwrap();
    assert_eq!(
        cpu.split_whitespace().collect::<Vec<_>>(),
        ["CPU", "mean", "2.00%", "2.00%", "<", "2.00%", "over"]
    );
    // The run list is the last section, after the window sizes, and a run file from before the
    // header named its build says so.
    assert!(
        done.out.ends_with(
            "  present  -\n\
             \nWindow sizes (columns x rows): 272x80 100.00%; changed 0 times\n\
             \nRuns and their builds\n  run-1699999000.jsonl  unknown\n"
        ),
        "{}",
        done.out
    );
}

#[test]
fn the_json_form_is_the_same_rows_as_one_object() {
    let w = World::new();
    write_run(&w, 1_699_999_000, &two_samples());
    let done = run(&w, "", &["profile", "report", "--json"]);
    assert_eq!(done.code, 0);
    assert_eq!(done.out.lines().count(), 1);
    assert!(
        done.out
            .starts_with("{\"runs\":1,\"skipped\":0,\"time_ms\":2000,"),
        "{}",
        done.out
    );
    let figure = |name: &str| {
        let start = format!("{{\"name\":\"{name}\"");
        let tail = done.out.split(&start).nth(1).unwrap();
        format!("{start}{}}}", tail.split('}').next().unwrap())
    };
    assert_eq!(
        figure("cpu_mean"),
        r#"{"name":"cpu_mean","unit":"pct_x100","measured":200,"without_profiler":200,"budget":200,"verdict":"over","drawn_measured":null,"drawn_without_profiler":null,"drawn_verdict":"unknown"}"#
    );
    // Two frames a second at a mean of 2000 us, 1000 bytes a frame.
    assert_eq!(
        figure("frame_mean"),
        r#"{"name":"frame_mean","unit":"us","measured":2000,"without_profiler":null,"budget":3000,"verdict":"met","drawn_measured":null,"drawn_without_profiler":null,"drawn_verdict":"unknown"}"#
    );
    assert_eq!(
        figure("bytes_per_frame"),
        r#"{"name":"bytes_per_frame","unit":"bytes","measured":1000,"without_profiler":null,"budget":100000,"verdict":"met","drawn_measured":null,"drawn_without_profiler":null,"drawn_verdict":"unknown"}"#
    );
}

#[test]
fn last_and_since_choose_runs_by_the_clock_of_the_command() {
    let w = World::new();
    // The clock of these tests is 1_700_000_000 s.
    write_run(&w, 1_699_000_000, &two_samples());
    write_run(
        &w,
        1_699_999_000,
        &format!("{{\"kind\":\"run\"}}\n{}\n", sample(1000, 500, 100)),
    );
    let covered = |args: &[&str]| run(&w, "", args).out.lines().next().unwrap().to_string();
    let all = ["profile", "report"];
    assert!(covered(&all).contains("2 runs, 0h 00m 03s"));
    assert!(covered(&["profile", "report", "--last", "1"]).contains("1 run, 0h 00m 01s"));
    assert!(covered(&["profile", "report", "--since", "1d"]).contains("1 run, 0h 00m 01s"));
    assert!(covered(&["profile", "report", "--since", "2w"]).contains("2 runs"));
    let old = World::new();
    write_run(&old, 1_699_000_000, &two_samples());
    let none = run(&old, "", &["profile", "report", "--since", "1h", "--json"]);
    assert_eq!(none.out, "{\"runs\":0}\n");
}

#[test]
fn both_windows_are_an_error_with_the_usage() {
    let w = World::new();
    let done = run(
        &w,
        "",
        &["profile", "report", "--last", "2", "--since", "1d"],
    );
    assert_eq!((done.code, done.out.as_str()), (2, ""));
    assert!(
        done.err
            .starts_with("ccworld: --last and --since cannot be given together\nusage:"),
        "{}",
        done.err
    );
}

#[test]
fn without_a_home_both_commands_fail() {
    let w = World::new();
    for args in [&["profile", "report"][..], &["profile", "clear", "--yes"]] {
        let mut env = w.env();
        env.remove("HOME");
        let mut stdin: &[u8] = b"";
        let done = run_with(env, w.uid, &mut stdin, false, &no_terminal, args);
        assert_eq!(done.code, 1);
        assert_eq!(done.err, "ccworld: HOME is not set to an absolute path\n");
    }
}

fn clear_fixture() -> World {
    let w = World::new();
    write_run(&w, 1, "12345");
    write_run(&w, 2, "123");
    w.dir.write(".local/state/ccworld/profile/keep.txt", "k");
    w
}

#[test]
fn clear_lists_what_it_will_delete_and_deletes_it_on_yes() {
    let w = clear_fixture();
    let done = run(&w, "y\n", &["profile", "clear"]);
    assert_eq!(done.code, 0);
    assert_eq!(
        done.out,
        "This deletes 2 profile runs, 8 bytes.\nDelete them? [y/N]\nDeleted 2 of 2 runs.\n"
    );
    let left: Vec<_> = fs::read_dir(runs(&w))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["keep.txt"]);
}

#[test]
fn clear_accepts_yes_in_any_case_and_a_word_with_spaces() {
    for answer in ["YES\n", "  Y  \n", "yes"] {
        let w = clear_fixture();
        let done = run(&w, answer, &["profile", "clear"]);
        assert!(
            done.out.ends_with("Deleted 2 of 2 runs.\n"),
            "{answer}: {}",
            done.out
        );
    }
}

#[test]
fn clear_deletes_nothing_unless_the_answer_is_yes() {
    for answer in ["n\n", "\n", "", "no\n", "yess\n", "y e s\n", "maybe\n"] {
        let w = clear_fixture();
        let done = run(&w, answer, &["profile", "clear"]);
        assert_eq!(done.code, 0);
        assert!(
            done.out.ends_with("Delete them? [y/N]\nNothing deleted.\n"),
            "{answer}: {}",
            done.out
        );
        assert_eq!(fs::read_dir(runs(&w)).unwrap().count(), 3, "{answer}");
    }
}

#[test]
fn clear_with_yes_does_not_ask_and_does_not_read_standard_input() {
    let w = clear_fixture();
    let done = run(&w, "n\n", &["profile", "clear", "--yes"]);
    assert_eq!(
        done.out,
        "This deletes 2 profile runs, 8 bytes.\nDeleted 2 of 2 runs.\n"
    );
    assert!(!runs(&w).join("run-0000000001.jsonl").exists());
    assert!(runs(&w).join("keep.txt").exists());
}

#[test]
fn clear_says_one_run_in_the_singular_and_has_nothing_to_do_without_runs() {
    let w = World::new();
    write_run(&w, 1, "12");
    let done = run(&w, "", &["profile", "clear", "--yes"]);
    assert_eq!(
        done.out,
        "This deletes 1 profile run, 2 bytes.\nDeleted 1 of 1 runs.\n"
    );
    let none = run(&w, "", &["profile", "clear"]);
    assert_eq!(
        (none.code, none.out.as_str()),
        (0, "ccworld: no profile runs to delete\n")
    );
    let empty = World::new();
    assert_eq!(
        run(&empty, "", &["profile", "clear", "--yes"]).out,
        "ccworld: no profile runs to delete\n"
    );
    assert!(!runs(&empty).exists());
}

#[test]
fn clear_leaves_a_link_and_a_directory_named_like_a_run() {
    let w = World::new();
    write_run(&w, 1, "x");
    fs::create_dir(runs(&w).join("run-0000000009.jsonl")).unwrap();
    std::os::unix::fs::symlink(
        "run-0000000001.jsonl",
        runs(&w).join("run-0000000008.jsonl"),
    )
    .unwrap();
    run(&w, "", &["profile", "clear", "--yes"]);
    assert!(runs(&w).join("run-0000000009.jsonl").is_dir());
    assert!(
        runs(&w)
            .join("run-0000000008.jsonl")
            .symlink_metadata()
            .is_ok()
    );
}

#[test]
fn clear_refuses_an_answer_cut_at_the_cap_instead_of_taking_its_first_word() {
    let w = clear_fixture();
    let long = format!("y{}x\n", " ".repeat(70));
    let done = run(&w, &long, &["profile", "clear"]);
    assert!(done.out.ends_with("Nothing deleted.\n"), "{}", done.out);
    assert_eq!(std::fs::read_dir(runs(&w)).unwrap().count(), 3);
}
