//! Plain-text helpers shared by the model and the UI: `clean`, `truncate`, `ago`, `width`.
//!
//! Must not know: sessions, the terminal.

/// What `clean` does with one char.
enum Fate {
    Keep,
    Drop,
    Space,
    Wide,
}

fn fate(c: char) -> Fate {
    match u32::from(c) {
        0x0A | 0x09 => Fate::Space,
        0x00..=0x1F | 0x7F..=0x9F | 0x0300..=0x036F | 0xFE0F => Fate::Drop,
        0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x2069 | 0xFEFF => {
            Fate::Drop
        }
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD => Fate::Wide,
        _ => Fate::Keep,
    }
}

/// Makes text from another program safe to draw: removes controls, escapes, bidi and
/// zero-width characters and combining marks, turns newlines and tabs into spaces and wide
/// characters into `?`. Afterwards one char occupies exactly one cell.
#[must_use]
pub fn clean(s: &str) -> String {
    s.chars()
        .filter_map(|c| match fate(c) {
            Fate::Keep => Some(c),
            Fate::Drop => None,
            Fate::Space => Some(' '),
            Fate::Wide => Some('?'),
        })
        .collect()
}

/// Cuts `s` to at most `max_chars` chars, ending with `…` when something was cut.
/// A `max_chars` of 0 gives an empty string.
#[must_use]
pub fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

/// Formats an age in milliseconds as `40s`, `2m`, `3h` or `2d` (days from 48 hours).
#[must_use]
pub fn ago(ms: u64) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 48 * 3600 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86400)
    }
}

/// Cells a cleaned string occupies, which is its char count.
#[must_use]
pub fn width(s: &str) -> usize {
    s.chars().count()
}

#[cfg(test)]
mod tests;
