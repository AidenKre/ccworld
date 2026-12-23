//! Which top-level module of ccworld may import which, held as a table and checked against the
//! source text (docs/decisions/0181). It knows module names, not what the modules do.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use super::{code_lines, root, source_files};

const SRC: &str = "crates/ccworld/src/";

/// Each module that imports others, and exactly which. A module with no row imports none.
/// `#[cfg(test)]` code is not counted. The order of the layers, and what is still tangled, is
/// in docs/decisions/0181.
const LAYERS: &[(&str, &str)] = &[
    ("allocator", "cli"),
    (
        "app",
        "claude clock debug events keeper_adopt keeper_launch logbook model names_file paths prefs procs statusline sys tokens ui",
    ),
    (
        "bench",
        "app claude clock events model names_file paths prefs procs profile sys tokens ui world",
    ),
    (
        "claude",
        "clock debug events jsonl paths procs sys text tokens",
    ),
    ("cli", "bench claude profile tokens"),
    ("clock", "sys"),
    (
        "commands",
        "app bench build claude cli clock debug hook keeper_launch keeper_profile logbook model names_file paths prefs procs profile setup status statusline sys tokens ui",
    ),
    ("debug", "claude paths sys"),
    ("events", "debug jsonl sys"),
    (
        "gallery",
        "app bench clock model prefs render tokens ui world",
    ),
    (
        "hook",
        "app claude clock events keeper_profile paths prefs status sys tokens",
    ),
    ("jsonl", "debug sys"),
    ("keeper_adopt", "claude events procs sys"),
    (
        "keeper_launch",
        "claude debug keeper_adopt keeper_profile paths procs sys",
    ),
    ("keeper_profile", "claude paths sys"),
    ("logbook", "debug events model paths sys"),
    ("model", "claude events text tokens"),
    ("names_file", "events model sys text"),
    ("prefs", "claude clock sys text world"),
    ("procs", "sys"),
    ("profile", "bench build sys"),
    ("render", "text world"),
    ("setup", "claude paths sys text"),
    (
        "status",
        "app claude keeper_profile model paths prefs sys text",
    ),
    ("statusline", "claude clock events model sys"),
    ("tokens", "claude clock jsonl paths text"),
    (
        "ui",
        "claude clock debug model prefs render text tokens world",
    ),
];

/// What to do about an import the table does not allow, or a row the source no longer needs.
const ADVICE: &str = "A new import between modules is a new edge in the layers \
(docs/decisions/0181). Turn it round: move what is shared below both modules, or have the \
caller pass it in. Only if the layers should really change, add it to LAYERS in \
crates/ccworld/tests/architecture/layers.rs and say why in the commit. A row entry that \
nothing imports any more is taken out, so the edge cannot come back unseen.";

/// An importer, the module it imports, and one place where it does.
type Edges = BTreeMap<(String, String), String>;

/// The leading identifier of `text`.
fn name(text: &str) -> &str {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_'));
    text.get(..end.unwrap_or(text.len())).unwrap_or("")
}

/// The first segment of each path in `rest`, the text after a `crate::`: one name, or the
/// direct members of a `{ .. }` group.
fn members(rest: &str) -> Vec<&str> {
    let Some(body) = rest.strip_prefix('{') else {
        return vec![name(rest)];
    };
    let mut names = Vec::new();
    let mut depth = 1_usize;
    let mut item_start = true;
    for (i, c) in body.char_indices() {
        if item_start && depth == 1 {
            names.push(name(body.get(i..).unwrap_or("")));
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
    names
}

/// Where in `flat` a path from the crate root starts, as the text that follows: after
/// `crate::`, and after as many `super::` as the file is deep.
fn from_root(flat: &str, depth: usize) -> Vec<(usize, &str)> {
    let climb = "super::".repeat(depth);
    ["crate::", climb.as_str()]
        .into_iter()
        .flat_map(|prefix| {
            flat.match_indices(prefix).filter_map(move |(at, _)| {
                let before = flat.get(..at).unwrap_or("");
                let longer = prefix.starts_with("super::") && before.ends_with("super::");
                let rest = flat.get(at + prefix.len()..)?;
                (!longer).then_some((at, rest))
            })
        })
        .collect()
}

/// The text of `lines` without whitespace, and the line number of each of its bytes.
fn flatten(lines: &[(usize, &str)]) -> (String, Vec<usize>) {
    let mut flat = String::new();
    let mut line_of = Vec::new();
    for (n, line) in lines {
        // rustfmt puts a space before a trailing comment; a URL in a string has none.
        let code = line.split(" //").next().unwrap_or("");
        // `use crate::a as b` must not run into one word.
        for word in code.split_whitespace() {
            let word = if word == "as" { " as " } else { word };
            flat.push_str(word);
            line_of.extend(std::iter::repeat_n(*n, word.len()));
        }
    }
    (flat, line_of)
}

/// The files, and the directory prefixes, of the modules that `path` declares only for tests.
fn test_modules(path: &str, text: &str) -> Vec<String> {
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let stem = path.strip_suffix(".rs").unwrap_or(path);
    let home = if stem.ends_with("/mod") { dir } else { stem };
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    for (i, _) in lines
        .iter()
        .enumerate()
        .filter(|(_, l)| **l == "#[cfg(test)]")
    {
        let mut file = None;
        for line in lines.iter().skip(i + 1) {
            if let Some(attr) = line.strip_prefix("#[") {
                file = attr
                    .strip_prefix("path = \"")
                    .and_then(|p| p.strip_suffix("\"]"))
                    .or(file);
                continue;
            }
            let decl = line
                .strip_prefix("pub(crate) ")
                .or_else(|| line.strip_prefix("pub "))
                .unwrap_or(line);
            if let Some(module) = decl.strip_prefix("mod ").and_then(|d| d.strip_suffix(';')) {
                let file =
                    file.map_or_else(|| format!("{home}/{module}.rs"), |f| format!("{dir}/{f}"));
                let below = file.strip_suffix(".rs").unwrap_or(&file);
                found.push(format!("{below}/"));
                found.push(file);
            }
            break;
        }
    }
    found
}

/// The module path of the file at `path`, from the top module down.
fn segments(path: &str) -> Vec<&str> {
    let rel = path.strip_prefix(SRC).unwrap_or(path);
    let rel = rel.strip_suffix(".rs").unwrap_or(rel);
    rel.split('/').filter(|s| *s != "mod").collect()
}

/// Every import between two top modules in `files`, a list of paths and their texts.
fn edges(files: &[(String, String)]) -> Edges {
    let ours = || files.iter().filter(|(path, _)| path.starts_with(SRC));
    let tests: Vec<String> = ours().flat_map(|(p, t)| test_modules(p, t)).collect();
    let is_test = |path: &str| {
        tests
            .iter()
            .any(|t| path == t || (t.ends_with('/') && path.starts_with(t.as_str())))
    };
    let modules: BTreeSet<&str> = ours()
        .filter_map(|(path, _)| segments(path).first().copied())
        .filter(|m| !matches!(*m, "lib" | "main"))
        .collect();
    let mut found = Edges::new();
    for (path, text) in ours().filter(|(path, _)| !is_test(path)) {
        let parts = segments(path);
        let Some(&from) = parts.first().filter(|m| modules.contains(**m)) else {
            continue;
        };
        let (flat, line_of) = flatten(&code_lines(text));
        for (at, rest) in from_root(&flat, parts.len()) {
            for to in members(rest) {
                if to != from && modules.contains(to) {
                    let line = line_of.get(at).copied().unwrap_or(0);
                    found
                        .entry((from.to_string(), to.to_string()))
                        .or_insert_with(|| format!("{path}:{line}"));
                }
            }
        }
    }
    found
}

/// One line for each import `table` does not allow and each entry of it that nothing uses.
fn differences(table: &[(&str, &str)], found: &Edges) -> Vec<String> {
    let allowed: BTreeSet<(&str, &str)> = table
        .iter()
        .flat_map(|(from, to)| to.split_whitespace().map(move |to| (*from, to)))
        .collect();
    let new = found
        .iter()
        .filter(|((from, to), _)| !allowed.contains(&(from.as_str(), to.as_str())))
        .map(|((from, to), place)| format!("new edge {from} -> {to} at {place}"));
    let unused = allowed
        .iter()
        .filter(|(from, to)| !found.contains_key(&((*from).to_string(), (*to).to_string())))
        .map(|(from, to)| format!("unused entry {from} -> {to}"));
    new.chain(unused).collect()
}

#[test]
fn every_import_between_modules_is_in_the_layer_table() {
    let root = root();
    let files: Vec<(String, String)> = source_files(&root)
        .unwrap()
        .into_iter()
        .map(|path| {
            let text = fs::read_to_string(root.join(&path)).unwrap();
            (path, text)
        })
        .collect();
    let report = differences(LAYERS, &edges(&files));
    assert!(report.is_empty(), "{}\n\n{ADVICE}", report.join("\n"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, text: &str) -> (String, String) {
        (format!("{SRC}{path}"), text.to_string())
    }

    fn tree(path: &str, text: &str) -> Vec<(String, String)> {
        let mut files: Vec<_> = ["a.rs", "b.rs", "c.rs", "d.rs"]
            .iter()
            .map(|m| file(m, ""))
            .collect();
        files.push(file(path, text));
        files
    }

    fn imports(path: &str, text: &str) -> Vec<String> {
        edges(&tree(path, text))
            .into_keys()
            .map(|(from, to)| format!("{from}>{to}"))
            .collect()
    }

    #[test]
    fn a_path_from_the_root_is_an_import_however_it_is_written() {
        let text = "use crate::b::Thing;\nuse crate::{\n    c as other,\n    d::{self, E},\n};\n";
        assert_eq!(imports("a/x.rs", text), ["a>b", "a>c", "a>d"]);
        assert_eq!(imports("a/x.rs", "fn f() { crate::b::g(); }"), ["a>b"]);
        assert_eq!(imports("a/x.rs", "use super::super::b;"), ["a>b"]);
        assert_eq!(imports("a.rs", "use super::{b, c};"), ["a>b", "a>c"]);
    }

    #[test]
    fn a_path_inside_the_module_or_outside_the_crate_is_not_an_import() {
        let text = "use super::b;\nuse crate::a::c;\nuse ccworld_json::d;\nuse crate::nothing;\n";
        assert_eq!(imports("a/x.rs", text), [""; 0]);
        assert_eq!(imports("a/x/y.rs", "use super::super::b;"), [""; 0]);
    }

    #[test]
    fn comments_and_test_code_are_not_counted() {
        let text = "//! [`crate::b`]\nfn f() {} // crate::c\n#[cfg(test)]\nmod t {\n    use crate::d;\n}\n";
        assert_eq!(imports("a.rs", text), [""; 0]);
        let mut files = tree(
            "a.rs",
            "#[cfg(test)]\nmod one;\n#[cfg(test)]\n#[path = \"two.rs\"]\npub(crate) mod renamed;\n",
        );
        files.push(file("a/one.rs", "use crate::b;"));
        files.push(file("a/one/deeper.rs", "use crate::c;"));
        files.push(file("two.rs", "use crate::d;"));
        assert_eq!(edges(&files), Edges::new());
    }

    #[test]
    fn a_new_edge_and_an_unused_entry_are_both_reported_with_their_names() {
        let found = edges(&tree("a.rs", "\nuse crate::b;\n"));
        assert_eq!(differences(&[("a", "b")], &found), [""; 0]);
        assert_eq!(
            differences(&[("a", "c")], &found),
            [
                format!("new edge a -> b at {SRC}a.rs:2"),
                "unused entry a -> c".to_string()
            ]
        );
    }
}
