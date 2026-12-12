//! Planted pass and fail cases for each rule of the architecture matcher.

use super::*;

fn assert_clean(path: &str, text: &str) {
    assert_eq!(check(path, text), Vec::<Violation>::new(), "{path}");
}

fn rules_hit(path: &str, text: &str) -> Vec<&'static str> {
    check(path, text).iter().map(|v| v.rule).collect()
}

const MODEL: &str = "crates/ccworld/src/model/fleet.rs";

#[test]
fn grouped_imports_of_ui_are_caught_in_the_model() {
    for p in [
        "use crate::{ui, model::X};",
        "use crate::{model::X, ui::Y};",
        "use crate::{ model::X ,\n    ui::{hud, labels},\n};",
        "use crate::{a::{b, c}, ui::hud};",
        "use crate::{model::X, ui};",
    ] {
        assert_eq!(rules_hit(MODEL, p), ["model purity"], "{p}");
    }
    let v = check(
        MODEL,
        "use a;\nuse crate::{\n    model::X,\n    ui::Y,\n};\n",
    );
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].line, 2);
}

#[test]
fn grouped_imports_without_ui_pass_in_the_model() {
    for p in [
        "use crate::{model::X, uiish::Y};",
        "use crate::{a::{ui}, b};",
        "use crate::{text, types::{ui_like}};",
        "use crate::text;",
    ] {
        assert_clean(MODEL, p);
    }
    assert_clean(
        "crates/ccworld/src/app/run.rs",
        "use crate::{model::X, ui::Y};",
    );
}

#[test]
fn grouped_imports_of_term_are_caught_in_the_model() {
    for p in [
        "use ccworld_term::{Rgb, Style};",
        "use {ccworld_term::Rgb, std::fmt};",
        "use std::{fmt, ccworld_term::{Rgb}};",
    ] {
        assert_eq!(rules_hit(MODEL, p), ["model purity"], "{p}");
        assert_clean("crates/ccworld/src/app/run.rs", p);
    }
}

#[test]
fn env_is_read_only_in_main() {
    let text = "let v = std::env::var(\"A\");\n";
    assert_eq!(
        rules_hit("crates/ccworld/src/paths.rs", text),
        ["env only at the edge"]
    );
    assert_clean("crates/ccworld/src/main.rs", text);
    for p in ["env::vars", "env::home_dir", "env::temp_dir", "current_exe"] {
        assert_eq!(
            rules_hit("crates/term/src/rc.rs", p),
            ["env only at the edge"],
            "{p}"
        );
    }
}

#[test]
fn tty_is_confined_to_the_adapter_and_main() {
    for p in ["\"/dev/tty\"", "x.is_terminal(); use IsTerminal;"] {
        assert_eq!(
            rules_hit("crates/ccworld/src/app/run.rs", p),
            ["tty"],
            "{p}"
        );
        assert_clean("crates/term/src/tty.rs", p);
        assert_clean("crates/ccworld/src/main.rs", p);
    }
}

#[test]
fn spawning_is_confined_to_three_files() {
    let text = "Command::new(\"ps\")";
    assert_eq!(rules_hit("crates/ccworld/src/procs.rs", text), ["spawning"]);
    for ok in "crates/ccworld/src/sys.rs crates/ccworld/src/statusline.rs crates/term/src/tty.rs"
        .split(' ')
    {
        assert_clean(ok, text);
    }
}

#[test]
fn terminal_words_stay_in_the_term_crate() {
    for p in [
        "Kitty",
        "KITTY_WINDOW_ID",
        "\"\\x1b[0m\"",
        "'\\u{1b}'",
        "'\\u{9b}'",
        "'\\u{9d}'",
    ] {
        assert_eq!(
            rules_hit("crates/ccworld/src/ui/hud.rs", p),
            ["terminal words"],
            "{p}"
        );
        assert_clean("crates/term/src/diff.rs", p);
    }
}

#[test]
fn whole_file_reads_are_confined() {
    for p in ["fs::read_to_string(p)", "fs::read(p)"] {
        assert_eq!(
            rules_hit("crates/ccworld/src/names_file.rs", p),
            ["whole-file reads"]
        );
        assert_clean("crates/ccworld/src/sys.rs", p);
        assert_clean("crates/term/src/locate.rs", p);
    }
    assert_clean("crates/ccworld/src/names_file.rs", "fs::read_dir(p)");
}

#[test]
fn json_is_used_only_where_files_are_parsed() {
    let text = "use ccworld_json::Value;";
    assert_eq!(
        rules_hit("crates/ccworld/src/ui/hud.rs", text),
        ["JSON users"]
    );
    assert_eq!(rules_hit("crates/term/src/diff.rs", text), ["JSON users"]);
    for ok in "crates/ccworld/src/claude/sessions.rs crates/ccworld/src/events.rs crates/ccworld/src/events/reader.rs crates/ccworld/src/names_file.rs crates/ccworld/src/statusline.rs crates/ccworld/src/setup.rs crates/ccworld/src/setup/files.rs crates/ccworld/src/bench.rs crates/ccworld/src/bench/live.rs crates/ccworld/src/app/slow.rs crates/term/src/rc.rs crates/term/src/ls.rs crates/term/src/worker.rs".split(' ') {
        assert_clean(ok, text);
    }
}

#[test]
fn the_model_imports_neither_ui_nor_term() {
    for p in ["use crate::ui::hud;", "use ccworld_term::Rgb;"] {
        assert_eq!(
            rules_hit("crates/ccworld/src/model/fleet.rs", p),
            ["model purity"]
        );
        assert_clean("crates/ccworld/src/app/run.rs", p);
    }
}

#[test]
fn the_art_has_no_floats() {
    let text = "let x: f32 = 1;";
    assert_eq!(
        rules_hit("crates/ccworld/src/world/scene.rs", text),
        ["integer art"]
    );
    assert_eq!(
        rules_hit("crates/ccworld/src/render/octant.rs", "as f64"),
        ["integer art"]
    );
    assert_clean("crates/ccworld/src/ui/compose.rs", text);
    assert_clean("crates/ccworld/src/world/scene.rs", "let buf32 = 1; f320");
}

#[test]
fn nothing_prints() {
    for p in "print!(x) println!(x) eprint!(x) eprintln!(x) dbg!(x)".split(' ') {
        assert_eq!(rules_hit("crates/ccworld/src/main.rs", p), ["print"], "{p}");
        assert_eq!(rules_hit("crates/term/src/tty.rs", p), ["print"], "{p}");
    }
}

#[test]
fn comment_lines_are_ignored() {
    assert_clean(
        "crates/ccworld/src/ui/hud.rs",
        "    // kitty\n/// kitty\n//! kitty",
    );
    assert_eq!(
        rules_hit("crates/ccworld/src/ui/hud.rs", "let a = 1; // kitty"),
        ["terminal words"]
    );
}

#[test]
fn an_inline_test_module_is_skipped_by_brace_matching() {
    let text = "#[cfg(test)]\nmod t {\n    fn a() {\n        kitty();\n    }\n    kitty();\n}\nfn b() { kitty(); }\n";
    let v = check("crates/ccworld/src/ui/hud.rs", text);
    assert_eq!(
        v,
        [Violation {
            path: "crates/ccworld/src/ui/hud.rs".into(),
            line: 8,
            rule: "terminal words"
        }]
    );
}

#[test]
fn a_cfg_test_module_declaration_skips_only_itself() {
    let text = "#[cfg(test)]\npub mod testutil;\nlet v = env::var(\"A\");\n";
    let v = check("crates/ccworld/src/paths.rs", text);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].line, 3);
    let plain = "#[cfg(test)]\nmod tests;\nlet v = env::var(\"A\");\n";
    assert_eq!(check("crates/ccworld/src/paths.rs", plain)[0].line, 3);
}

#[test]
fn a_violation_names_file_line_and_rule() {
    let v = check(
        "crates/ccworld/src/paths.rs",
        "fn a() {}\nprintln!(\"x\");\n",
    );
    assert_eq!(
        v,
        [Violation {
            path: "crates/ccworld/src/paths.rs".into(),
            line: 2,
            rule: "print"
        }]
    );
}

const CLOCK: &str = "crates/ccworld/src/clock.rs";
const CALLER: &str = "crates/ccworld/src/ui/text.rs";

#[test]
fn a_hand_made_time_of_day_is_caught_outside_the_clock() {
    for p in [
        "format!(\"{:02}:{:02}\", h, m)",
        "format!(\"{hour:02}:{minute:02}\")",
        "format!(\"{}:{:02}\")",
        "date(&[\"+%H:%M\"])",
        "strftime(\"%I:%M %p\")",
        "date(&[\"+%R\"])",
        "date(&[\"+%M\"])",
        "strftime(\"%p\")",
        "date(&[\"+%r\"])",
        "date(&[\"+%X\"])",
        "date(&[\"+%-H\"])",
    ] {
        assert_eq!(
            rules_hit(CALLER, p),
            ["time of day only through the clock"],
            "{p}"
        );
        assert_clean(CLOCK, p);
    }
}

#[test]
fn other_padded_numbers_and_percentages_are_not_times() {
    for p in [
        "format!(\"{}.{:02}%\", a, b)",
        "format!(\"{}h {:02}m {:02}s\", h, m, s)",
        "format!(\"bench-session-{i:02}\")",
        "format!(\"{name}: {value}\")",
    ] {
        assert_clean(CALLER, p);
    }
}

#[test]
fn a_caller_that_picks_its_own_hours_is_caught() {
    for p in [
        "time_of_day(t, off, Hours::TwentyFour)",
        "let h = crate::clock::Hours::Twelve;",
    ] {
        assert_eq!(
            rules_hit(CALLER, p),
            ["hours chosen only by the setting"],
            "{p}"
        );
        assert_clean("crates/ccworld/src/prefs.rs", p);
        assert_clean("crates/ccworld/src/ui/text/local.rs", p);
    }
    assert_clean(CALLER, "time_of_day(t, off, local.hours)");
    assert_clean(CALLER, "// Hours::Twelve is chosen in the settings");
}

#[test]
fn the_utc_clock_is_kept_to_the_bench_gallery_and_tests() {
    let rule = ["UTC clock only in bench, gallery and tests"];
    assert_eq!(rules_hit(CALLER, "let l = LocalTime::utc();"), rule);
    for p in [
        "crates/ccworld/src/bench.rs",
        "crates/ccworld/src/gallery/clock.rs",
        "crates/ccworld/src/ui/text/tests_dst.rs",
    ] {
        assert_clean(p, "let l = LocalTime::utc();");
    }
    assert_clean(CALLER, "let l = LocalTime::new(&off, 0, hours);");
}
