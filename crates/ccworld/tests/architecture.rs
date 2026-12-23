//! Fails when source code crosses a boundary the design relies on: the environment is read
//! only at the edge, terminal details stay in `ccworld-term`, the model stays pure, the art
//! uses integers, and nothing prints; `layers` holds which module may import which. It reads
//! source text only and knows no program types.

use std::fs;
use std::io;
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
            "crates/ccworld/src/prefs.rs",
            "crates/ccworld/src/prefs/",
            "crates/ccworld/src/statusline.rs",
            "crates/ccworld/src/status.rs",
            "crates/ccworld/src/setup.rs",
            "crates/ccworld/src/setup/",
            "crates/ccworld/src/bench.rs",
            "crates/ccworld/src/bench/",
            "crates/ccworld/src/app/slow.rs",
            "crates/ccworld/src/profile/report/read.rs",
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
        name: "time of day only through the clock",
        patterns: &[
            ":02}:{", "}:{:02", "%H", "%I", "%R", "%T", "%l", "%k", "%M", "%p", "%r", "%X", "%-",
        ],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&["crates/ccworld/src/clock.rs"]),
    },
    Rule {
        name: "hours chosen only by the setting",
        patterns: &["Hours::"],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&[
            "crates/ccworld/src/clock.rs",
            "crates/ccworld/src/prefs.rs",
            "crates/ccworld/src/prefs/",
            "crates/ccworld/src/ui/settings.rs",
            "crates/ccworld/src/ui/settings/",
            "crates/ccworld/src/ui/text/local.rs",
            "crates/ccworld/src/gallery/tokens.rs",
            "crates/ccworld/src/gallery/clock.rs",
            "crates/ccworld/src/ui/text/tests_dst.rs",
            "crates/ccworld/src/ui/text/tests_hours.rs",
            "crates/ccworld/src/ui/tokens/detail_tests.rs",
            "crates/ccworld/src/app/run/tests/settings/keeper.rs",
        ]),
    },
    Rule {
        name: "UTC clock only in bench, gallery and tests",
        patterns: &["LocalTime::utc"],
        word: false,
        any_case: false,
        scope: Scope::OnlyIn(&[
            "crates/ccworld/src/bench.rs",
            "crates/ccworld/src/bench/",
            "crates/ccworld/src/gallery/",
            "crates/ccworld/src/app/state/tests/",
            "crates/ccworld/src/ui/compose/snow_tests.rs",
            "crates/ccworld/src/ui/compose/tests/",
            "crates/ccworld/src/ui/text/tests_cold.rs",
            "crates/ccworld/src/ui/text/tests_dst.rs",
            "crates/ccworld/src/ui/text/tests_hours.rs",
            "crates/ccworld/src/ui/text/tests_keeper.rs",
            "crates/ccworld/src/ui/text/tests_rate.rs",
            "crates/ccworld/src/world/distress/tests/exact.rs",
        ]),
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
                let mut depth = 0_usize;
                i += 1;
                while i < lines.len() {
                    let opened = depth + lines[i].matches('{').count();
                    depth = opened.saturating_sub(lines[i].matches('}').count());
                    i += 1;
                    if depth == 0 {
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

/// The line of each `crate::{ .. }` group that names `ui` as a direct member, however the
/// group is spaced or split over lines. Whitespace is dropped so the walk sees plain tokens.
fn grouped_ui_imports(lines: &[(usize, &str)]) -> Vec<usize> {
    let mut flat = String::new();
    let mut line_of = Vec::new();
    for (n, line) in lines {
        for c in line.chars().filter(|c| !c.is_whitespace()) {
            flat.push(c);
            line_of.extend(std::iter::repeat_n(*n, c.len_utf8()));
        }
    }
    let mut hits = Vec::new();
    for (at, _) in flat.match_indices("crate::{") {
        let body = flat.get(at + "crate::{".len()..).unwrap_or("");
        let mut depth = 1_usize;
        let mut item_start = true;
        for (i, c) in body.char_indices() {
            if item_start && depth == 1 {
                let rest = body.get(i..).unwrap_or("");
                let after = rest.strip_prefix("ui").and_then(|r| r.chars().next());
                if after.is_none_or(|a| matches!(a, ':' | ',' | '}')) && rest.starts_with("ui") {
                    hits.push(line_of.get(at).copied().unwrap_or(0));
                }
            }
            item_start = matches!(c, '{' | ',');
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
        }
    }
    hits
}

/// Every rule broken by the file `path` (relative to the workspace root, `/` separated)
/// holding `text`.
fn check(path: &str, text: &str) -> Vec<Violation> {
    let mut found = Vec::new();
    let lines = code_lines(text);
    if path.starts_with("crates/ccworld/src/model/") {
        let mut hit_lines = grouped_ui_imports(&lines);
        hit_lines.dedup();
        for line in hit_lines {
            found.push(Violation {
                path: path.to_string(),
                line,
                rule: "model purity",
            });
        }
    }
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

/// The sorted entries of a directory.
fn children(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entries = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    entries.sort();
    Ok(entries)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for p in children(dir)? {
        if p.is_dir() {
            walk(&p, out)?;
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
    Ok(())
}

/// Every `crates/*/src/**/*.rs` as a `/`-separated path relative to the root.
fn source_files(root: &Path) -> io::Result<Vec<String>> {
    let mut files = Vec::new();
    for c in children(&root.join("crates"))? {
        let src = c.join("src");
        if src.is_dir() {
            walk(&src, &mut files)?;
        }
    }
    Ok(files
        .iter()
        .filter(|f| !is_test_file(f))
        .filter_map(|f| f.strip_prefix(root).ok())
        .map(|f| {
            f.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect())
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_tree_respects_every_boundary() {
    let root = root();
    let mut all = Vec::new();
    for path in source_files(&root).unwrap() {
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
    let files = source_files(&root()).unwrap();
    for expected in
        "crates/term/src/lib.rs crates/json/src/lib.rs crates/ccworld/src/lib.rs".split(' ')
    {
        assert!(files.iter().any(|f| f == expected), "missing {expected}");
    }
    assert!(!files.iter().any(|f| f.ends_with("/testutil.rs")));
}

#[path = "architecture/layers.rs"]
mod layers;

#[path = "architecture/matcher_tests.rs"]
mod matcher_tests;
