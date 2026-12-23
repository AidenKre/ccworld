//! Feeds bytes a real ccworld wrote to a pty through the strict `Screen` and says what it left.
//! Used by `scripts/e2e-pty.py`; it needs the dev-dependency feature, so it is an example.
//!
//! Usage: `screen-check <bytes-file> <cols>x<rows>@<offset>... [--rows a,b,..]`. Each size
//! applies from its byte offset; the screen starts afresh at the first full repaint (the diff's
//! clear) at or after it. Prints `ok` or the first rejected sequence, then one line of
//! `alt=.. cursor=.. modes=..`, then `row N: text` for each requested row of the last screen.

use ccworld_term::graphics::QUERY;
use ccworld_term::testutil::Screen;
use ccworld_term::textsize::PROBE;
use std::io::{self, Write};

/// The diff's full repaint begins with this clear.
const CLEAR: &[u8] = b"\x1b[0m\x1b[2J";

/// Parses `CxR@OFFSET`.
fn size(arg: &str) -> Option<(u16, u16, usize)> {
    let (dims, at) = arg.split_once('@')?;
    let (cols, rows) = dims.split_once('x')?;
    Some((cols.parse().ok()?, rows.parse().ok()?, at.parse().ok()?))
}

/// Where `CLEAR` first occurs in `bytes` at or after `from`, or the end.
fn next_clear(bytes: &[u8], from: usize) -> usize {
    let tail = bytes.get(from..).unwrap_or_default();
    tail.windows(CLEAR.len())
        .position(|w| w == CLEAR)
        .map_or(bytes.len(), |p| from + p)
}

/// `bytes` without the graphics query and the text-size probe, which the model does not know:
/// they are questions for the terminal, not a picture.
fn without_questions(bytes: &[u8]) -> Vec<u8> {
    [QUERY, PROBE]
        .iter()
        .fold(bytes.to_vec(), |bytes, question| {
            match bytes.windows(question.len()).position(|w| w == *question) {
                Some(p) => [&bytes[..p], &bytes[p + question.len()..]].concat(),
                None => bytes,
            }
        })
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: screen-check <file> <CxR@N>... [--rows a,b]",
        )
    };
    let file = args.first().ok_or_else(usage)?;
    let bytes = std::fs::read(file)?;
    let split = args
        .iter()
        .position(|a| a == "--rows")
        .unwrap_or(args.len());
    let sizes: Vec<_> = args
        .get(1..split)
        .unwrap_or_default()
        .iter()
        .filter_map(|a| size(a))
        .collect();
    let rows: Vec<u16> = args
        .get(split + 1)
        .map_or_default(|r| r.split(',').filter_map(|n| n.parse().ok()).collect());
    let starts: Vec<usize> = sizes.iter().map(|s| next_clear(&bytes, s.2)).collect();
    let mut screen = Screen::new(1, 1);
    let mut verdict = String::from("ok");
    for (i, &(cols, height, _)) in sizes.iter().enumerate() {
        // The first segment also holds ENTER, which comes before its clear.
        let from = if i == 0 { 0 } else { starts[i] };
        let end = starts.get(i + 1).copied().unwrap_or(bytes.len());
        screen = Screen::new(cols, height);
        if let Err(e) =
            screen.try_play(&without_questions(bytes.get(from..end).unwrap_or_default()))
        {
            verdict = format!("rejected in segment {i}: {e}");
            break;
        }
    }
    let mut out = io::stdout().lock();
    writeln!(out, "{verdict}")?;
    let modes: Vec<String> = [25, 1004, 1049, 2026, 2048]
        .iter()
        .map(|&m| format!("{m}={}", u8::from(screen.mode(m))))
        .collect();
    writeln!(
        out,
        "alt={} cursor={} modes={}",
        u8::from(screen.alt_screen()),
        u8::from(screen.cursor_visible()),
        modes.join(",")
    )?;
    for r in rows {
        writeln!(out, "row {r}: {}", screen.row_text(r))?;
    }
    Ok(())
}
