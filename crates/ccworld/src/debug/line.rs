//! One log line: how an event becomes a JSON object on one line, and how such a line is read
//! back for people.
//!
//! Must not know: where lines are kept or what produces them.

pub use ccworld_json::Value;

use super::Level;
use super::redact::{clip, scrub};

/// Most bytes in one line. A line over it is written without its fields, so the files stay
/// within their cap and one event cannot fill a disk.
pub const MAX_LINE: usize = 16 * 1024;
/// Most characters of any one string field.
pub const MAX_STRING: usize = 4096;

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
        Value::Object(vec![
            ("t_ms".to_string(), Value::from(entry.t_ms)),
            ("level".to_string(), Value::from(entry.level.name())),
            ("area".to_string(), Value::from(clip(entry.area, 64))),
            ("event".to_string(), Value::from(clip(entry.event, 64))),
            ("fields".to_string(), Value::Object(fields)),
        ])
    };
    let line = head(fields).to_compact();
    if line.len() <= MAX_LINE {
        return line;
    }
    let size = u64::try_from(line.len()).unwrap_or(u64::MAX);
    head(vec![
        ("truncated".to_string(), Value::Bool(true)),
        ("bytes".to_string(), Value::from(size)),
    ])
    .to_compact()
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

/// A line as people read it: `  12.345s INFO  app  startup  key=value ...`. A line that is not
/// one of ours is returned as it is.
pub fn readable(line: &str) -> String {
    let Ok(value) = ccworld_json::parse(line) else {
        return line.to_string();
    };
    let (Some(t_ms), Some(level), Some(area), Some(event)) = (
        value.get("t_ms").and_then(Value::as_u64),
        value.get("level").and_then(Value::as_str),
        value.get("area").and_then(Value::as_str),
        value.get("event").and_then(Value::as_str),
    ) else {
        return line.to_string();
    };
    let mut out = format!(
        "{:>6}.{:03}s {:<5}  {area}  {event}",
        t_ms / 1000,
        t_ms % 1000,
        level.to_uppercase()
    );
    for (name, v) in value
        .get("fields")
        .and_then(Value::as_object)
        .unwrap_or_default()
    {
        let text = v.as_str().map_or_else(|| v.to_compact(), str::to_string);
        out.push_str("  ");
        out.push_str(name);
        out.push('=');
        out.push_str(&text);
    }
    out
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
}
