//! What a process started by ccworld is given, and what takes ccworld's place (see
//! `ccworld::allocator`). It is a test binary of its own because hiding a variable and a failed
//! replacement both change the whole process.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::{Command, Stdio, id};
use std::thread;
use std::time::{Duration, Instant};

use ccworld::sys::{replace_process, run_with_deadline, spawn_detached};

const LONG: Duration = Duration::from_secs(30);
/// Cargo sets it for every test binary, and nothing here reads it.
const VAR: &str = "CARGO_PKG_NAME";

#[test]
fn a_hidden_variable_reaches_no_child() {
    let dir = env::temp_dir().join(format!("ccw-hidden-{}", id()));
    std::fs::create_dir_all(&dir).unwrap();
    let inherited = || {
        let ran = run_with_deadline("/usr/bin/env", &[], None, LONG).unwrap();
        let ran_in_terminal =
            ccworld_term::tty::run_with_deadline("/usr/bin/env", &[], false, LONG).unwrap();
        [String::from_utf8(ran.stdout).unwrap(), ran_in_terminal]
    };
    // Handed over by name, as the keeper's command is given ccworld's environment.
    let handed = |file: &str| {
        let out = dir.join(file);
        let env = BTreeMap::from([
            (VAR.to_string(), "handed".to_string()),
            ("KEPT".to_string(), "yes".to_string()),
        ]);
        let script = "/usr/bin/env > \"$0.part\" && /bin/mv \"$0.part\" \"$0\"".to_string();
        let args = ["-c".to_string(), script, out.display().to_string()];
        spawn_detached(Path::new("/bin/sh"), &args, &dir, &env).unwrap();
        let end = Instant::now() + LONG;
        while !out.exists() {
            assert!(Instant::now() < end, "the child wrote nothing");
            thread::sleep(Duration::from_millis(5));
        }
        std::fs::read_to_string(out).unwrap()
    };
    let has = |env: &str, name: &str| env.lines().any(|l| l.starts_with(&format!("{name}=")));

    for env in inherited() {
        assert!(has(&env, VAR), "{env}");
    }
    assert!(has(&handed("before"), VAR));

    ccworld_term::hide_from_children(&[VAR]);
    for env in inherited() {
        assert!(!has(&env, VAR), "{env}");
        assert!(has(&env, "CARGO_MANIFEST_DIR"), "{env}");
    }
    let env = handed("after");
    assert!(!has(&env, VAR), "{env}");
    assert!(has(&env, "KEPT"), "{env}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_process_is_replaced_under_its_pid_with_the_name_and_variables_given() {
    const NAME: &str = "a_process_is_replaced_under_its_pid_with_the_name_and_variables_given";
    const STAGE: &str = "CCW_TEST_STAGE";
    let own = [NAME, "--exact", "--nocapture", "--test-threads=1"];
    let say = |line: String| {
        let mut out = std::io::stdout();
        writeln!(out, "\n{line}").unwrap();
        out.flush().unwrap();
    };
    match env::var(STAGE).as_deref() {
        Ok("replaced") => {
            let name = env::args_os().next().unwrap();
            let added = env::var("CCW_TEST_ADDED").unwrap();
            say(format!("after {} {} {added}", id(), name.display()));
        }
        Ok(_) => {
            say(format!("before {}", id()));
            let argv: Vec<OsString> = ["as-named"].iter().chain(&own).map(Into::into).collect();
            let vars = [(STAGE, "replaced"), ("CCW_TEST_ADDED", "yes")];
            let why = replace_process(&env::current_exe().unwrap(), &argv, &vars);
            panic!("not replaced: {why}");
        }
        Err(_) => {
            let ran = Command::new(env::current_exe().unwrap())
                .args(own)
                .env(STAGE, "first")
                .stderr(Stdio::inherit())
                .output()
                .unwrap();
            let out = String::from_utf8(ran.stdout).unwrap();
            let line = |start: &str| out.lines().find_map(|l| l.strip_prefix(start));
            let before = line("before ").expect(&out);
            assert_eq!(
                line("after ").expect(&out),
                format!("{before} as-named yes")
            );
            assert!(ran.status.success(), "{out}");
            // Last: a failed replacement can leave this process ended by a broken pipe.
            let missing = Path::new("/nonexistent/ccworld");
            let why = replace_process(missing, &[], &[]);
            assert_eq!(why.kind(), ErrorKind::NotFound);
        }
    }
}
