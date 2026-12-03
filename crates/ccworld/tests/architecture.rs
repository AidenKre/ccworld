//! Fails when source code crosses a boundary the design relies on: the environment is read
//! only at the edge, terminal details stay in `ccworld-term`, the model stays pure, the art
//! uses integers, and nothing prints. It reads source text only and knows no program types.

use std::fs;
use std::path::{Path, PathBuf};

/// Where a rule applies.
enum Scope {
    /// The pattern may appear only in these places (empty: nowhere).
    OnlyIn(&'static [&'static str]),
    /// The pattern is forbidden in these places and free elsewhere.
    NotIn(&'static [&'static str]),
}

/// One boundary: forbidden patterns and the places that decide where they may appear.
/// A place ending in `/` is a directory prefix; any other is one exact file.
struct Rule {
    name: &'static str,
    patterns: &'static [&'static str],
    /// Match the pattern only as a whole word, so `f32` does not match `buf32`.
    word: bool,
    /// Compare ignoring ASCII case.
    any_case: bool,
    scope: Scope,
}

const RULES: &[Rule] = &[
    Rule {
        name: "env only at the edge",
        patterns: &[
            "env::var",
            "env::vars",
            "env::home_dir",
            "env::temp_dir",
            "current_exe",
        ],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&["crates/ccworld/src/main.rs"]),
    },
    Rule {
        name: "tty",
        patterns: &["/dev/tty", "IsTerminal"],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&["crates/term/src/tty.rs", "crates/ccworld/src/main.rs"]),
    },
    Rule {
        name: "spawning",
        patterns: &["Command::new"],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&[
            "crates/ccworld/src/sys.rs",
            "crates/ccworld/src/statusline.rs",
            "crates/term/src/tty.rs",
        ]),
    },
    Rule {
        name: "terminal words",
        patterns: &["kitty", "\\x1b", "\\u{1b}", "\\u{9b}", "\\u{9d}"],
        word: false,
        any_case: true,
        scope: Scope::OnlyIn(&["crates/term/src/"]),
    },
    Rule {
        name: "whole-file reads",
        patterns: &["fs::read_to_string", "fs::read("],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&["crates/ccworld/src/sys.rs", "crates/term/src/locate.rs"]),
    },
    Rule {
        name: "JSON users",
        patterns: &["ccworld_json"],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&[
            "crates/ccworld/src/claude/",
            "crates/ccworld/src/events.rs",
            "crates/ccworld/src/events/",
            "crates/ccworld/src/names_file.rs",
            "crates/ccworld/src/statusline.rs",
            "crates/ccworld/src/setup.rs",
            "crates/ccworld/src/setup/",
            "crates/ccworld/src/bench.rs",
            "crates/ccworld/src/bench/",
            "crates/ccworld/src/app/slow.rs",
            "crates/term/src/rc.rs",
            "crates/term/src/ls.rs",
            "crates/term/src/worker.rs",
        ]),
    },
    Rule {
        name: "model purity",
        patterns: &["crate::ui", "ccworld_term"],
        word: false,
        any_case: false,
        scope: Scope::NotIn(&["crates/ccworld/src/model/"]),
    },
    Rule {
        name: "integer art",
        patterns: &["f32", "f64"],
        word: true,
        any_case: false,
        scope: Scope::NotIn(&["crates/ccworld/src/world/", "crates/ccworld/src/render/"]),
    },
    Rule {
        name: "print",
        patterns: &["print!", "println!", "eprint!", "eprintln!", "dbg!"],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&[]),
    },
];

/// One broken rule at one place.
#[derive(Debug, PartialEq, Eq)]
struct Violation {
    path: String,
    line: usize,
    rule: &'static str,
}

fn in_places(path: &str, places: &[&str]) -> bool {
    places.iter().any(|p| {
        if p.ends_with('/') {
            path.starts_with(p)
        } else {
            path == *p
        }
    })
}

/// Whether `rule` forbids its patterns in the file at `path`.
fn applies(rule: &Rule, path: &str) -> bool {
    match rule.scope {
        Scope::OnlyIn(places) => !in_places(path, places),
        Scope::NotIn(places) => in_places(path, places),
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `line` holds `pat`, as a whole word when `word` is set.
fn contains(line: &str, pat: &str, word: bool, any_case: bool) -> bool {
    let (line, pat) = if any_case {
        (line.to_ascii_lowercase(), pat.to_ascii_lowercase())
    } else {
        (line.to_string(), pat.to_string())
    };
    if !word {
        return line.contains(&pat);
    }
    line.match_indices(&pat).any(|(at, _)| {
        let before = line.get(..at).and_then(|s| s.chars().next_back());
        let after = line.get(at + pat.len()..).and_then(|s| s.chars().next());
        !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
    })
}

/// The numbered lines that are real code: not comments, and not test-only modules.
fn code_lines(text: &str) -> Vec<(usize, &str)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim_end() == "#[cfg(test)]" {
            let next = lines.get(i + 1).copied().unwrap_or("");
            let decl = next.strip_prefix("pub ").unwrap_or(next);
            if decl.starts_with("mod ") && next.trim_end().ends_with(';') {
                i += 2;
            } else if decl.starts_with("mod ") && next.trim_end().ends_with('{') {
                let mut depth = 0_i32;
                i += 1;
                while i < lines.len() {
                    depth += lines[i].matches('{').count() as i32;
                    depth -= lines[i].matches('}').count() as i32;
                    i += 1;
                    if depth <= 0 {
                        break;
                    }
                }
            } else {
                i += 1;
            }
            continue;
        }
        if !line.trim_start().starts_with("//") {
            out.push((i + 1, line));
        }
        i += 1;
    }
    out
}

/// Every rule broken by the file `path` (relative to the workspace root, `/` separated)
/// holding `text`.
fn check(path: &str, text: &str) -> Vec<Violation> {
    let mut found = Vec::new();
    let lines = code_lines(text);
    for rule in RULES.iter().filter(|r| applies(r, path)) {
        for (n, line) in &lines {
            if rule
                .patterns
                .iter()
                .any(|p| contains(line, p, rule.word, rule.any_case))
            {
                found.push(Violation {
                    path: path.to_string(),
                    line: *n,
                    rule: rule.name,
                });
            }
        }
    }
    found
}

/// Whether a file holds test support and is skipped.
fn is_test_file(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|n| n.to_str()),
        Some("tests.rs" | "testutil.rs" | "fake.rs")
    )
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

/// Every `crates/*/src/**/*.rs` as a `/`-separated path relative to the root.
fn source_files(root: &Path) -> Vec<String> {
    let mut crates: Vec<PathBuf> = fs::read_dir(root.join("crates"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    crates.sort();
    let mut files = Vec::new();
    for c in crates {
        let src = c.join("src");
        if src.is_dir() {
            walk(&src, &mut files);
        }
    }
    files
        .iter()
        .filter(|f| !is_test_file(f))
        .map(|f| {
            f.strip_prefix(root)
                .unwrap()
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect()
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_tree_respects_every_boundary() {
    let root = root();
    let mut all = Vec::new();
    for path in source_files(&root) {
        let text = fs::read_to_string(root.join(&path)).unwrap();
        all.extend(check(&path, &text));
    }
    let report: Vec<String> = all
        .iter()
        .map(|v| format!("{}:{}: {}", v.path, v.line, v.rule))
        .collect();
    assert!(
        report.is_empty(),
        "boundary violations:\n{}",
        report.join("\n")
    );
}

#[test]
fn the_walker_sees_all_three_crates() {
    let files = source_files(&root());
    for expected in
        "crates/term/src/lib.rs crates/json/src/lib.rs crates/ccworld/src/lib.rs".split(' ')
    {
        assert!(files.iter().any(|f| f == expected), "missing {expected}");
    }
    assert!(!files.iter().any(|f| f.ends_with("/testutil.rs")));
}

fn rules_hit(path: &str, text: &str) -> Vec<&'static str> {
    check(path, text).iter().map(|v| v.rule).collect()
}

#[test]
fn env_is_read_only_in_main() {
    let text = "let v = std::env::var(\"A\");\n";
    assert_eq!(
        rules_hit("crates/ccworld/src/paths.rs", text),
        ["env only at the edge"]
    );
    assert!(check("crates/ccworld/src/main.rs", text).is_empty());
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
        assert!(check("crates/term/src/tty.rs", p).is_empty());
        assert!(check("crates/ccworld/src/main.rs", p).is_empty());
    }
}

#[test]
fn spawning_is_confined_to_three_files() {
    let text = "Command::new(\"ps\")";
    assert_eq!(rules_hit("crates/ccworld/src/procs.rs", text), ["spawning"]);
    for ok in "crates/ccworld/src/sys.rs crates/ccworld/src/statusline.rs crates/term/src/tty.rs"
        .split(' ')
    {
        assert!(check(ok, text).is_empty(), "{ok}");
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
        assert!(check("crates/term/src/diff.rs", p).is_empty(), "{p}");
    }
}

#[test]
fn whole_file_reads_are_confined() {
    for p in ["fs::read_to_string(p)", "fs::read(p)"] {
        assert_eq!(
            rules_hit("crates/ccworld/src/names_file.rs", p),
            ["whole-file reads"]
        );
        assert!(check("crates/ccworld/src/sys.rs", p).is_empty());
        assert!(check("crates/term/src/locate.rs", p).is_empty());
    }
    assert!(check("crates/ccworld/src/names_file.rs", "fs::read_dir(p)").is_empty());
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
        assert!(check(ok, text).is_empty(), "{ok}");
    }
}

#[test]
fn the_model_imports_neither_ui_nor_term() {
    for p in ["use crate::ui::hud;", "use ccworld_term::Rgb;"] {
        assert_eq!(
            rules_hit("crates/ccworld/src/model/fleet.rs", p),
            ["model purity"]
        );
        assert!(check("crates/ccworld/src/app/run.rs", p).is_empty());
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
    assert!(check("crates/ccworld/src/ui/compose.rs", text).is_empty());
    assert!(check("crates/ccworld/src/world/scene.rs", "let buf32 = 1; f320").is_empty());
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
    assert!(
        check(
            "crates/ccworld/src/ui/hud.rs",
            "    // kitty\n/// kitty\n//! kitty"
        )
        .is_empty()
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
