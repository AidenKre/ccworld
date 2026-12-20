//! One POSIX shell word, written and read back, as the commands in a settings file need.
//!
//! Must not know: the settings file, which commands are ccworld's.

/// `s` as one POSIX shell word in single quotes.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The one word `s` stands for in a POSIX shell (quotes and backslashes undone); `None` if it
/// is not exactly one word.
pub fn shell_unquote(s: &str) -> Option<String> {
    let (word, rest) = next_word(s)?;
    rest.trim().is_empty().then_some(word)
}

/// The first word of `s` and what follows it; `None` if there is none or a quote is open.
fn next_word(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    if s.is_empty() {
        return None;
    }
    // Double quotes are read because a hand-edited command may use them and the shell runs it.
    let (mut word, mut quote, mut escaped) = (String::new(), None, false);
    for (i, c) in s.char_indices() {
        if escaped {
            // Inside double quotes a backslash only escapes these; elsewhere it keeps itself.
            if quote == Some('"') && !matches!(c, '\\' | '"' | '$' | '`') {
                word.push('\\');
            }
            word.push(c);
            escaped = false;
        } else if quote.is_some() {
            if quote == Some(c) {
                quote = None;
            } else if c == '\\' && quote == Some('"') {
                escaped = true;
            } else {
                word.push(c);
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
        } else if c == '\\' {
            escaped = true;
        } else if c.is_whitespace() {
            return Some((word, s.get(i..)?));
        } else {
            word.push(c);
        }
    }
    (quote.is_none() && !escaped).then_some((word, ""))
}

/// Every word of `cmd` as a POSIX shell splits it; `None` if a quote is open.
pub(super) fn split_words(cmd: &str) -> Option<Vec<String>> {
    let (mut words, mut rest) = (Vec::new(), cmd);
    // Every word takes at least one byte, so a command has no more words than bytes. The bound
    // keeps a `next_word` that does not move on (as cargo-mutants' replacements of it returning
    // a fixed tail do) from pushing words until the memory runs out, which took CI runners down.
    while !rest.trim().is_empty() && words.len() <= cmd.len() {
        let (word, tail) = next_word(rest)?;
        words.push(word);
        rest = tail;
    }
    rest.trim().is_empty().then_some(words)
}
