//! One line of a run file. A line is built only from numbers, flags and words fixed in the
//! program, so nothing a person wrote can reach a profile.
//!
//! Must not know: what the lines are for.

/// A JSON object being written on one line, `kind` first.
pub struct Line {
    /// The text so far, without the closing brace.
    text: String,
}

impl Line {
    /// A line of this kind.
    pub fn new(kind: &'static str) -> Line {
        let mut text = String::with_capacity(512);
        text.push_str("{\"kind\":");
        quote(kind, &mut text);
        Line { text }
    }

    /// Adds a whole number.
    #[must_use]
    pub fn num(mut self, name: &'static str, value: u64) -> Line {
        self.key(name);
        self.text.push_str(&value.to_string());
        self
    }

    /// Adds a number if there is one.
    #[must_use]
    pub fn opt(self, name: &'static str, value: Option<u64>) -> Line {
        match value {
            Some(value) => self.num(name, value),
            None => self,
        }
    }

    /// Adds `true` or `false`.
    #[must_use]
    pub fn flag(mut self, name: &'static str, value: bool) -> Line {
        self.key(name);
        self.text.push_str(if value { "true" } else { "false" });
        self
    }

    /// Adds a word. Only words fixed in the program are taken.
    #[must_use]
    pub fn word(mut self, name: &'static str, value: &'static str) -> Line {
        self.key(name);
        quote(value, &mut self.text);
        self
    }

    /// The finished line, without a newline.
    pub fn done(mut self) -> String {
        self.text.push('}');
        self.text
    }

    /// Starts a member.
    fn key(&mut self, name: &'static str) {
        self.text.push(',');
        quote(name, &mut self.text);
        self.text.push(':');
    }
}

/// Appends `text` as a JSON string. Names and words are fixed in the program and plain, but a
/// quote or a control character is still escaped so a later edit cannot break a line.
pub(super) fn quote(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => {
                let n = u32::from(c);
                out.push_str("\\u00");
                out.extend(
                    [n >> 4, n & 15]
                        .iter()
                        .filter_map(|d| char::from_digit(*d, 16)),
                );
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_come_in_the_order_given_after_the_kind() {
        let line = Line::new("sample")
            .num("t_ms", 1000)
            .flag("keeper", true)
            .flag("token_table", false)
            .word("cpu_source", "ps")
            .opt("rss", Some(7))
            .opt("cpu_us", None)
            .done();
        assert_eq!(
            line,
            r#"{"kind":"sample","t_ms":1000,"keeper":true,"token_table":false,"cpu_source":"ps","rss":7}"#
        );
    }

    #[test]
    fn a_line_with_only_a_kind_is_an_object() {
        assert_eq!(Line::new("run").done(), r#"{"kind":"run"}"#);
    }

    #[test]
    fn quotes_backslashes_and_control_characters_are_escaped() {
        let line = Line::new("a\"b").word("w\\", "x\ny\u{1b}").done();
        assert_eq!(line, r#"{"kind":"a\"b","w\\":"x\u000ay\u001b"}"#);
    }

    #[test]
    fn a_number_is_written_whole() {
        assert_eq!(
            Line::new("n").num("max", u64::MAX).done(),
            r#"{"kind":"n","max":18446744073709551615}"#
        );
    }
}
