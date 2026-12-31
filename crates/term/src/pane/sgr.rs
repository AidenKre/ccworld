//! Reads one escape sequence: colours, attributes and the cursor; everything else is passed
//! over. A sequence that is cut off ends at the first character that cannot belong to it,
//! which is then read as text.
//!
//! Must not know: rows, cells, or widths.

use std::iter::Peekable;
use std::str::Chars;

use super::{PaneColor, PaneStyle};
use crate::Rgb;

/// The most parameter characters kept of one sequence; kitty's longest is far shorter.
const MAX_PARAMS: usize = 128;

/// The cursor: where it was last put, as (column, row) from 0, and whether it shows.
pub(super) type Cursor = (Option<(usize, usize)>, bool);

/// Reads what follows an ESC.
pub(super) fn sequence(
    chars: &mut Peekable<Chars>,
    style: &mut PaneStyle,
    underline: &mut PaneColor,
    cursor: &mut Cursor,
) {
    match chars.peek() {
        Some('[') => {
            chars.next();
            control(chars, style, underline, cursor);
        }
        // Strings (titles, links, notifications, images) are dropped whole.
        Some(']' | 'P' | '_' | '^' | 'X') => {
            chars.next();
            string(chars);
        }
        // Any other sequence: intermediates, then one final character.
        _ => {
            while chars.next_if(|c| (' '..='/').contains(c)).is_some() {}
            chars.next_if(|c| ('0'..='~').contains(c));
        }
    }
}

/// Drops a string up to its BEL or ESC backslash. A line end also ends it, so that a broken
/// one costs a row and not the screen.
fn string(chars: &mut Peekable<Chars>) {
    while let Some(c) = chars.next_if(|c| !matches!(c, '\r' | '\n')) {
        match c {
            '\x07' => return,
            '\x1b' => {
                chars.next_if_eq(&'\\');
                return;
            }
            _ => {}
        }
    }
}

fn control(
    chars: &mut Peekable<Chars>,
    style: &mut PaneStyle,
    underline: &mut PaneColor,
    cursor: &mut Cursor,
) {
    let mut params = String::new();
    while let Some(c) = chars.next_if(|c| (' '..='?').contains(c)) {
        if params.len() <= MAX_PARAMS {
            params.push(c);
        }
    }
    let Some(last) = chars.next_if(|c| ('@'..='~').contains(c)) else {
        return;
    };
    if params.len() > MAX_PARAMS {
        return;
    }
    match last {
        'm' if params
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b';' || b == b':') =>
        {
            attributes(&params, style, underline);
        }
        'H' => {
            if let Some((row, col)) = params.split_once(';')
                && let (Ok(row), Ok(col)) = (row.parse::<usize>(), col.parse::<usize>())
            {
                cursor.0 = col.checked_sub(1).zip(row.checked_sub(1));
            }
        }
        'h' if params == "?25" => cursor.1 = true,
        'l' if params == "?25" => cursor.1 = false,
        _ => {}
    }
}

/// A number of a parameter list; an empty one is 0, one too large is out of every range.
fn number(s: &str) -> u32 {
    if s.is_empty() {
        0
    } else {
        s.parse().unwrap_or(u32::MAX)
    }
}

/// Applies the parameters of one SGR.
fn attributes(params: &str, style: &mut PaneStyle, underline: &mut PaneColor) {
    let mut groups = params.split(';');
    while let Some(group) = groups.next() {
        // A group with colons is one parameter with its parts.
        let mut parts = group.split(':').map(number);
        let code = parts.next().unwrap_or_default();
        let rest: Vec<u32> = parts.collect();
        match code {
            0 => (*style, *underline) = (PaneStyle::default(), PaneColor::Default),
            1 => style.bold = true,
            2 => style.dim = true,
            22 => (style.bold, style.dim) = (false, false),
            7 => style.reverse = true,
            27 => style.reverse = false,
            30..=37 => style.fg = indexed(code - 30),
            39 => style.fg = PaneColor::Default,
            59 => *underline = PaneColor::Default,
            40..=47 => style.bg = indexed(code - 40),
            49 => style.bg = PaneColor::Default,
            90..=97 => style.fg = indexed(code - 90 + 8),
            100..=107 => style.bg = indexed(code - 100 + 8),
            38 | 48 | 58 => {
                let colour = if rest.is_empty() {
                    spread(&mut groups)
                } else {
                    joined(&rest)
                };
                match (code, colour) {
                    (38, Some(c)) => style.fg = c,
                    (48, Some(c)) => style.bg = c,
                    (58, Some(c)) => *underline = c,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn indexed(n: u32) -> PaneColor {
    u8::try_from(n).map_or(PaneColor::Default, PaneColor::Indexed)
}

fn rgb(r: u32, g: u32, b: u32) -> Option<PaneColor> {
    let byte = |n: u32| u8::try_from(n).ok();
    Some(PaneColor::Rgb(Rgb::new(byte(r)?, byte(g)?, byte(b)?)))
}

/// The colour of `38:5:n`, `38:2:r:g:b` or `38:2::r:g:b`, given what follows the 38.
fn joined(rest: &[u32]) -> Option<PaneColor> {
    match *rest {
        [5, n] => u8::try_from(n).ok().map(PaneColor::Indexed),
        [2, r, g, b] | [2, _, r, g, b] => rgb(r, g, b),
        _ => None,
    }
}

/// The same written `38;5;n` or `38;2;r;g;b`, taking those parameters from `groups`.
fn spread<'a>(groups: &mut impl Iterator<Item = &'a str>) -> Option<PaneColor> {
    let mut next = || groups.next().map(number);
    match next()? {
        5 => u8::try_from(next()?).ok().map(PaneColor::Indexed),
        2 => {
            let (r, g, b) = (next()?, next()?, next()?);
            rgb(r, g, b)
        }
        _ => None,
    }
}
