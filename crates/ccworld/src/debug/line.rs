//! One log line: how an event becomes a JSON object on one line, and how such a line is read
//! back for people.
//!
//! The encoder is written out here, small, so that this module needs no JSON crate to write
//! and the log's lines cannot change shape when one changes.
//!
//! Must not know: where lines are kept or what produces them.

use super::Level;
use super::redact::{clip, scrub};
use crate::claude::compact::parse_settings;

/// Most bytes in one line. A line over it is written without its fields, so the files stay
/// within their cap and one event cannot fill a disk.
pub const MAX_LINE: usize = 16 * 1024;
/// Most characters of any one string field.
pub const MAX_STRING: usize = 4096;

/// A value in an event's fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// `true` or `false`.
    Bool(bool),
    /// A whole number.
    Number(u64),
    /// Text.
    String(String),
    /// A list.
    Array(Vec<Value>),
    /// Named values, in the order given.
    Object(Vec<(String, Value)>),
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::String(s.to_string())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::String(s)
    }
}

impl From<u64> for Value {
    fn from(n: u64) -> Self {
        Value::Number(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

/// What one event says.
pub struct Entry<'a> {
    /// Milliseconds since the run began.
    pub t_ms: u64,
    /// How noisy the event is.
    pub level: Level,
    /// The part of the app it comes from.
    pub area: &'a str,
    /// What happened.
    pub event: &'a str,
    /// Names and numbers that say more.
    pub fields: Vec<(String, Value)>,
}

/// The line for `entry` without its newline. Every string in it has `home` written as `~`
/// and is cut at `MAX_STRING` characters.
pub fn build(entry: Entry<'_>, home: &str) -> String {
    let fields: Vec<(String, Value)> = entry
        .fields
        .into_iter()
        .map(|(name, value)| (name, clean(value, home)))
        .collect();
    let head = |fields| {
        let mut out = format!(
            r#"{{"t_ms":{},"level":{},"area":{},"event":{},"fields":"#,
            entry.t_ms,
            quote(entry.level.name()),
            quote(&clip(entry.area, 64)),
            quote(&clip(entry.event, 64)),
        );
        encode(&Value::Object(fields), &mut out);
        out.push('}');
        out
    };
    let line = head(fields);
    if line.len() <= MAX_LINE {
        return line;
    }
    let size = u64::try_from(line.len()).unwrap_or(u64::MAX);
    head(vec![
        ("truncated".to_string(), Value::Bool(true)),
        ("bytes".to_string(), Value::Number(size)),
    ])
}

/// `text` as a JSON string literal: quotes, backslashes and control characters escaped,
/// everything else (non-ASCII too) as it is.
fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    quote_into(text, &mut out);
    out
}

/// Appends the literal `quote` gives.
fn quote_into(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let n = u32::from(c);
                out.push_str("\\u00");
                for shift in [4, 0] {
                    out.push(char::from_digit((n >> shift) & 0xf, 16).unwrap_or('0'));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Appends `value` as compact JSON.
fn encode(value: &Value, out: &mut String) {
    match value {
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => quote_into(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                encode(item, out);
            }
            out.push(']');
        }
        Value::Object(members) => {
            out.push('{');
            for (i, (name, item)) in members.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                quote_into(name, out);
                out.push(':');
                encode(item, out);
            }
            out.push('}');
        }
    }
}

/// `value` with its strings made safe to write.
fn clean(value: Value, home: &str) -> Value {
    match value {
        Value::String(s) => Value::String(clip(&scrub(&s, home), MAX_STRING)),
        Value::Array(items) => Value::Array(items.into_iter().map(|v| clean(v, home)).collect()),
        Value::Object(members) => Value::Object(
            members
                .into_iter()
                .map(|(name, v)| (name, clean(v, home)))
                .collect(),
        ),
        other => other,
    }
}

/// `text` safe to print on a terminal: every control character but the tab (an escape, a
/// carriage return, a bell, the 8-bit controls) is shown as `?`, so a log line can never move
/// the cursor, retitle the window or send the terminal a request.
pub fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() && c != '\t' { '?' } else { c })
        .collect()
}

/// A line as people read it: `  12.345s INFO  app  startup  key=value ...`. A line that is not
/// one of ours is returned as it is.
pub fn readable(line: &str) -> String {
    read(line).unwrap_or_else(|| line.to_string())
}

/// The readable form of `line`, or `None` if it is not one of ours. Reading goes through the
/// parser ccworld already has for JSON objects.
fn read(line: &str) -> Option<String> {
    let value = parse_settings(line)?;
    let t_ms = value.get("t_ms")?.as_u64()?;
    let mut out = format!(
        "{:>6}.{:03}s {:<5}  {}  {}",
        t_ms / 1000,
        t_ms % 1000,
        value.get("level")?.as_str()?.to_uppercase(),
        value.get("area")?.as_str()?,
        value.get("event")?.as_str()?,
    );
    for (name, v) in value.get("fields")?.as_object()? {
        let text = v.as_str().map_or_else(|| v.to_compact(), str::to_string);
        out.push_str("  ");
        out.push_str(name);
        out.push('=');
        out.push_str(&text);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(fields: Vec<(String, Value)>) -> Entry<'static> {
        Entry {
            t_ms: 1234,
            level: Level::Warn,
            area: "app",
            event: "startup",
            fields,
        }
    }

    #[test]
    fn a_line_has_time_level_area_event_and_fields_in_that_order() {
        let fields = vec![
            ("version".to_string(), Value::from("1.2.3")),
            ("n".to_string(), Value::from(7_u64)),
            ("ok".to_string(), Value::Bool(true)),
        ];
        assert_eq!(
            build(entry(fields), "/work/ada"),
            r#"{"t_ms":1234,"level":"warn","area":"app","event":"startup","fields":{"version":"1.2.3","n":7,"ok":true}}"#
        );
    }

    #[test]
    fn the_home_directory_never_survives_in_a_string_at_any_depth() {
        let nested = Value::Array(vec![Value::from("see /work/ada/x")]);
        let object = Value::Object(vec![("p".to_string(), Value::from("/work/ada/y"))]);
        let fields = vec![
            ("a".to_string(), Value::from("/work/ada/z")),
            ("b".to_string(), nested),
            ("c".to_string(), object),
        ];
        let line = build(entry(fields), "/work/ada");
        assert!(!line.contains("/work/ada"), "{line}");
        assert!(line.contains(r#""a":"~/z""#), "{line}");
        assert!(line.contains(r#""b":["see ~/x"]"#), "{line}");
        assert!(line.contains(r#""c":{"p":"~/y"}"#), "{line}");
    }

    #[test]
    fn a_long_string_is_cut_and_an_oversized_line_loses_its_fields() {
        let long = "x".repeat(MAX_STRING + 10);
        let line = build(entry(vec![("s".to_string(), Value::from(long))]), "");
        assert!(line.contains(&format!("{}...", "x".repeat(MAX_STRING))));
        assert!(!line.contains(&"x".repeat(MAX_STRING + 1)));

        let many: Vec<(String, Value)> = (0..8)
            .map(|i| (format!("f{i}"), Value::from("y".repeat(MAX_STRING))))
            .collect();
        let line = build(entry(many), "");
        assert!(line.len() < 200, "{line}");
        assert!(
            line.contains(r#""fields":{"truncated":true,"bytes":"#),
            "{line}"
        );
        assert!(line.contains(r#""event":"startup""#));
    }

    #[test]
    fn a_line_reads_back_as_one_row_of_words() {
        let fields = vec![
            ("version".to_string(), Value::from("1.2.3")),
            ("n".to_string(), Value::from(7_u64)),
        ];
        let line = build(entry(fields), "");
        assert_eq!(
            readable(&line),
            "     1.234s WARN   app  startup  version=1.2.3  n=7"
        );
        let bare = r#"{"t_ms":61000,"level":"info","area":"a","event":"e","fields":{}}"#;
        assert_eq!(readable(bare), "    61.000s INFO   a  e");
    }

    #[test]
    fn text_that_is_not_one_of_our_lines_is_returned_unchanged() {
        for odd in ["", "not json", "{}", r#"{"t_ms":1,"level":"info"}"#, "[1]"] {
            assert_eq!(readable(odd), odd);
        }
    }

    #[test]
    fn strings_are_escaped_so_a_line_stays_one_line_of_valid_json() {
        let text = "q\" b\\ n\n r\r t\t bell\u{7} nul\u{0} esc\u{1b} é 日本 😀";
        let line = build(entry(vec![("s".to_string(), Value::from(text))]), "");
        assert_eq!(line.lines().count(), 1, "{line:?}");
        assert!(
            line.contains(r#""s":"q\" b\\ n\n r\r t\t bell\u0007 nul\u0000 esc\u001b é 日本 😀""#),
            "{line}"
        );
        // Another reader takes it back to the same text.
        let back = parse_settings(&line).unwrap();
        assert_eq!(
            back.get_path(&["fields", "s"]).and_then(|v| v.as_str()),
            Some(text)
        );
    }

    #[test]
    fn numbers_bools_arrays_and_nested_objects_are_written_in_order() {
        let fields = vec![
            ("big".to_string(), Value::from(u64::MAX)),
            ("zero".to_string(), Value::from(0_u64)),
            ("no".to_string(), Value::from(false)),
            (
                "list".to_string(),
                Value::Array(vec![
                    Value::from(1_u64),
                    Value::from("a"),
                    Value::Array(vec![]),
                ]),
            ),
            (
                "obj".to_string(),
                Value::Object(vec![
                    ("k\"".to_string(), Value::from(true)),
                    ("in".to_string(), Value::Object(vec![])),
                ]),
            ),
        ];
        let line = build(entry(fields), "");
        assert!(
            line.ends_with(
                r#""fields":{"big":18446744073709551615,"zero":0,"no":false,"list":[1,"a",[]],"obj":{"k\"":true,"in":{}}}}"#
            ),
            "{line}"
        );
    }

    #[test]
    fn a_line_of_multibyte_text_near_the_cap_stays_valid_and_within_it() {
        // 4096 three-byte characters in a field: under the string cap, a fifth of the line cap.
        let wide = "日".repeat(MAX_STRING);
        let one = build(
            entry(vec![("s".to_string(), Value::from(wide.clone()))]),
            "",
        );
        assert!(one.len() < MAX_LINE && one.contains(&wide));
        // Two more fields push the line over the cap, and it loses its fields whole.
        let fields: Vec<(String, Value)> = (0..2)
            .map(|i| (format!("f{i}"), Value::from("日".repeat(MAX_STRING + 10))))
            .chain([("g".to_string(), Value::from(wide))])
            .collect();
        let line = build(entry(fields), "");
        assert!(line.len() <= MAX_LINE);
        assert!(
            line.contains(r#""fields":{"truncated":true,"bytes":"#),
            "{line}"
        );
        assert!(parse_settings(&line).is_some());
        // A string over the string cap is cut between characters, never inside one.
        let cut = build(
            entry(vec![(
                "s".to_string(),
                Value::from("日".repeat(MAX_STRING + 1)),
            )]),
            "",
        );
        assert!(
            cut.contains(&format!("{}...\"", "日".repeat(MAX_STRING))),
            "{}",
            cut.len()
        );
    }
}
