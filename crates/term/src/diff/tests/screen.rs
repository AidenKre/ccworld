//! A model of kitty's screen for the diff tests: splits output into the sequences the diff
//! writes, and plays them onto a grid where writing any cell of an enlarged character erases
//! all of it.

use crate::frame::{Rgb, Style};

/// `out` with every sequence the diff writes taken out, leaving the cell text.
pub(super) fn strip_known(out: &str) -> String {
    tokens(out)
        .into_iter()
        .filter_map(|t| match t {
            Tok::Text(ch) | Tok::Big(_, ch) => Some(ch),
            _ => None,
        })
        .collect()
}

#[derive(Debug, PartialEq)]
enum Tok {
    Sync,
    Reset,
    Clear,
    Move(usize, usize),
    Pen(Style),
    Big(usize, char),
    Text(char),
}

/// Splits `out` into the sequences the diff writes and the characters between them; panics
/// on any other escape sequence.
fn tokens(out: &str) -> Vec<Tok> {
    let mut toks = Vec::new();
    let mut rest = out;
    while !rest.is_empty() {
        if let Some(body) = rest.strip_prefix("\x1b]66;s=") {
            let (seq, after) = body.split_once('\x07').expect("BEL ends OSC 66");
            let (scale, text) = seq.split_once(';').unwrap();
            let mut text = text.chars();
            toks.push(Tok::Big(scale.parse().unwrap(), text.next().unwrap()));
            assert_eq!(text.next(), None);
            rest = after;
        } else if let Some(body) = rest.strip_prefix("\x1b[") {
            let last = body.chars().find(char::is_ascii_alphabetic).unwrap();
            let (params, after) = body.split_once(last).unwrap();
            toks.push(csi(params, last));
            rest = after;
        } else {
            let mut chars = rest.chars();
            let ch = chars.next().unwrap();
            assert!(!ch.is_control(), "raw control char {ch:?} in {out:?}");
            toks.push(Tok::Text(ch));
            rest = chars.as_str();
        }
    }
    toks
}

fn csi(params: &str, last: char) -> Tok {
    let nums = || params.split(';').map(|n| n.parse::<usize>().unwrap());
    let byte = |i: usize| u8::try_from(nums().nth(i).unwrap()).unwrap();
    let rgb = |i: usize| Rgb::new(byte(i), byte(i + 1), byte(i + 2));
    match (params, last) {
        ("?2026", 'h' | 'l') => Tok::Sync,
        ("0", 'm') => Tok::Reset,
        ("2", 'J') => Tok::Clear,
        (_, 'H') => Tok::Move(nums().next().unwrap(), nums().nth(1).unwrap()),
        (_, 'm') => {
            let shape: Vec<usize> = nums().collect();
            assert_eq!((shape.len(), shape[1], shape[2]), (11, 38, 2), "{params}");
            assert_eq!((shape[6], shape[7]), (48, 2), "{params}");
            let bold = match shape[0] {
                1 => true,
                22 => false,
                other => panic!("weight {other}"),
            };
            Tok::Pen(Style {
                fg: rgb(3),
                bg: rgb(8),
                bold,
            })
        }
        _ => panic!("unknown sequence {params:?} {last:?}"),
    }
}

/// What kitty shows: per cell, the char, its style, and the index of the cell its character
/// was written at (the top-left cell of its block for an enlarged one).
pub(super) type Screen = Vec<Option<(char, Style, usize)>>;

/// Plays `out` onto `screen`, `cols` wide, the way kitty would. Overwriting either half of a
/// wide char blanks the other, as overwriting any cell of an enlarged one blanks the rest.
pub(super) fn play(screen: &mut Screen, cols: usize, out: &str) {
    let rows = screen.len() / cols;
    let (mut at, mut pen) = ((0, 0), None);
    for tok in tokens(out) {
        let (ch, wide, high) = match tok {
            Tok::Sync | Tok::Reset => continue,
            Tok::Clear => {
                screen.fill(None);
                continue;
            }
            Tok::Move(r, c) => {
                at = (r - 1, c - 1);
                continue;
            }
            Tok::Pen(s) => {
                pen = Some(s);
                continue;
            }
            Tok::Text(ch) => (ch, cells(ch), 1),
            Tok::Big(side, ch) => (ch, side, side),
        };
        let (r0, c0) = at;
        assert!(r0 < rows && c0 < cols, "write outside the screen at {at:?}");
        assert!(high > 1 || c0 + wide <= cols, "{ch:?} split at the edge");
        let area: Vec<usize> = (r0..(r0 + high).min(rows))
            .flat_map(|r| (c0..(c0 + wide).min(cols)).map(move |c| r * cols + c))
            .collect();
        for &p in &area {
            if let Some((_, _, o)) = screen[p] {
                for c in screen.iter_mut() {
                    if matches!(c, Some((_, _, x)) if *x == o) {
                        *c = None;
                    }
                }
            }
        }
        let style = pen.expect("style set before text");
        for &p in &area {
            screen[p] = Some((ch, style, r0 * cols + c0));
        }
        at = (r0, c0 + wide);
    }
}

/// How many cells `ch` takes in the model: two for the one wide char the tests use.
pub(super) fn cells(ch: char) -> usize {
    if ch == '雪' { 2 } else { 1 }
}
