//! `Screen`: a strict model of the terminal as ccworld's own output leaves it. It knows the
//! frame diff's sequences, `tty::ENTER` and `tty::LEAVE`, `tty::TYPING_ON`, `tty::MARK` and `tty::UNMARK`, and OSC 99 notices; any other
//! sequence is an error, so the model also guards the output vocabulary. Writing any cell of
//! a wide or enlarged character erases all of it, as kitty does.
//!
//! Must not know: the app's types, or which module wrote a sequence.

use std::collections::BTreeSet;

use crate::Notification;
use crate::frame::{Rgb, Style};

/// What one cell shows: its char, its style and the index (row * cols + col) of the cell the
/// char was written at, which is the left half of a wide char and the top-left cell of an
/// enlarged one. `None` is a blank cell.
pub type Shown = Option<(char, Style, usize)>;

/// The DEC private modes ccworld sets: cursor shown (25), focus reports (1004), the alternate
/// screen (1049), bracketed paste (2004), synchronized update (2026), resize reports (2048) and
/// the mouse's button reports (1000) in their SGR form (1006).
const MODES: [u16; 8] = [25, 1000, 1004, 1006, 1049, 2004, 2026, 2048];
/// The OSC 99 keys `notify::notification_bytes` writes: id, chunk done, payload kind,
/// actions, occasion and sound.
const NOTICE_KEYS: [&str; 6] = ["i", "d", "p", "a", "o", "s"];
/// The largest enlargement OSC 66 allows, so no block is wider or taller.
const MAX_SIDE: usize = 7;

/// Cells `ch` takes in the model: 2 for the wide ranges `text::clean` in the app keeps (Hangul
/// Jamo, CJK punctuation, kana, CJK ideographs, Hangul syllables, CJK compatibility
/// ideographs, full-width forms), 1 for every other char, ASCII included.
pub fn width(ch: char) -> usize {
    match u32::from(ch) {
        0x1100..=0x115F
        | 0x3000..=0x303E
        | 0x3041..=0x3096
        | 0x309B..=0x30FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFF01..=0xFF60
        | 0xFFE0..=0xFFE6 => 2,
        _ => 1,
    }
}

/// A screen of `cols` x `rows` cells with a cursor, a pen, the DEC private modes and the
/// notices sent to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// Width in cells.
    cols: usize,
    /// Height in cells.
    rows: usize,
    /// Row by row.
    cells: Vec<Shown>,
    /// The cursor as (row, col), from 0.
    at: (usize, usize),
    /// The style text is written in; `None` until an SGR sets one and after a reset.
    pen: Option<Style>,
    /// The modes of [`MODES`] that are on.
    modes: BTreeSet<u16>,
    /// Every notice sent, oldest first.
    notices: Vec<Notification>,
    /// A notice's id and title waiting for its body chunk.
    title: Option<(String, String)>,
    /// Every char written as text, in order.
    typed: String,
    /// Whether the `ccworld` user variable is set.
    marked: bool,
    /// Keyboard protocol entries pushed and not popped.
    keyboard_pushed: usize,
    /// The window title set last; `None` for the one from before.
    window_title: Option<String>,
    /// The title stack.
    saved_titles: Vec<Option<String>>,
}

impl Screen {
    /// A blank screen on the main screen, cursor shown at the top left, no style set.
    pub fn new(cols: u16, rows: u16) -> Screen {
        let (cols, rows) = (usize::from(cols), usize::from(rows));
        Screen::from_cells(cols, vec![None; cols * rows])
    }

    /// A screen `cols` wide showing `cells` row by row, otherwise as [`Screen::new`]. Rows
    /// past the last whole one are dropped.
    pub fn from_cells(cols: usize, mut cells: Vec<Shown>) -> Screen {
        let rows = cells.len().checked_div(cols).unwrap_or(0);
        cells.truncate(cols * rows);
        Screen {
            cols,
            rows,
            cells,
            at: (0, 0),
            pen: None,
            modes: BTreeSet::from([25]),
            notices: Vec::new(),
            title: None,
            typed: String::new(),
            marked: false,
            keyboard_pushed: 0,
            window_title: None,
            saved_titles: Vec::new(),
        }
    }

    /// Plays `out` onto the screen, as [`Screen::try_play`].
    ///
    /// # Panics
    ///
    /// On anything `try_play` rejects, with its words, after playing what came before.
    #[track_caller]
    pub fn play(&mut self, out: &[u8]) {
        let played = self.try_play(out);
        assert!(played.is_ok(), "{}", played.err().unwrap_or_default());
    }

    /// Plays `out` onto the screen. Fails with plain words, leaving what came before played,
    /// on bytes that are not UTF-8, a control char outside a sequence, a bare ESC, a CSI or
    /// OSC the model does not know or that is cut off, text or an SGR that sets only some
    /// attributes before any style, and a write or move outside the screen, including a wide
    /// char split at the right edge.
    pub fn try_play(&mut self, out: &[u8]) -> Result<(), String> {
        let text = std::str::from_utf8(out).map_err(|e| format!("not UTF-8: {e}"))?;
        let mut rest = text;
        while !rest.is_empty() {
            rest = if let Some(body) = rest.strip_prefix('\x1b') {
                self.escape(body)?
            } else {
                let mut chars = rest.chars();
                if let Some(ch) = chars.next() {
                    self.text(ch)?;
                }
                chars.as_str()
            };
        }
        Ok(())
    }

    /// The text of `row`, from 0: a wide char once, an enlarged one once at its top-left cell
    /// with blanks over the rest of its block, trailing spaces trimmed. Empty past the last row.
    pub fn row_text(&self, row: u16) -> String {
        let line: String = self.row_chars(usize::from(row)).map(|(_, ch)| ch).collect();
        line.trim_end().to_owned()
    }

    /// (row, col) of the first cell where `needle` starts, rows top to bottom, each read as
    /// [`Screen::row_text`] reads it but untrimmed. `None` for an empty needle.
    pub fn find(&self, needle: &str) -> Option<(u16, u16)> {
        let want: Vec<char> = needle.chars().collect();
        if want.is_empty() {
            return None;
        }
        (0..self.rows).find_map(|row| {
            let line: Vec<(usize, char)> = self.row_chars(row).collect();
            let col = line
                .windows(want.len())
                .find(|w| w.iter().map(|(_, ch)| *ch).eq(want.iter().copied()))
                .and_then(|w| w.first())
                .map(|(col, _)| *col)?;
            Some((u16::try_from(row).ok()?, u16::try_from(col).ok()?))
        })
    }

    /// Whether the terminal is telling every key apart, as `tty::TYPING_ON` asks.
    pub fn keys_told_apart(&self) -> bool {
        self.keyboard_pushed > 0
    }

    /// Whether the window carries the `ccworld` user variable.
    pub fn marked(&self) -> bool {
        self.marked
    }

    /// The window title set last; `None` while it is the one from before the bytes played.
    pub fn window_title(&self) -> Option<&str> {
        self.window_title.as_deref()
    }

    /// Whether the alternate screen is showing.
    pub fn alt_screen(&self) -> bool {
        self.mode(1049)
    }

    /// Whether the cursor is shown.
    pub fn cursor_visible(&self) -> bool {
        self.mode(25)
    }

    /// Whether DEC private mode `n` is on; only those ccworld sets are tracked.
    pub fn mode(&self, n: u16) -> bool {
        self.modes.contains(&n)
    }

    /// Every notice sent, oldest first.
    pub fn notices(&self) -> &[Notification] {
        &self.notices
    }

    /// Every cell, row by row.
    pub fn cells(&self) -> &[Shown] {
        &self.cells
    }

    /// Every char written as text so far, in order, sequences left out.
    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// The cells of `row` as (col, char) in reading order: none for the right half of a wide
    /// char, a space for a blank cell and for an enlarged char's cells but its first.
    fn row_chars(&self, row: usize) -> impl Iterator<Item = (usize, char)> {
        let start = row * self.cols;
        let line = self.cells.get(start..start + self.cols).unwrap_or_default();
        line.iter().enumerate().filter_map(move |(col, cell)| {
            let here = start + col;
            match *cell {
                Some((ch, _, origin)) if origin == here => Some((col, ch)),
                Some((ch, _, origin)) if width(ch) == 2 && here.checked_sub(1) == Some(origin) => {
                    None
                }
                _ => Some((col, ' ')),
            }
        })
    }

    /// Plays the sequence after an ESC; returns what follows it.
    fn escape<'a>(&mut self, body: &'a str) -> Result<&'a str, String> {
        if let Some(csi) = body.strip_prefix('[') {
            let end = csi.find(|c: char| !('0'..='?').contains(&c));
            let (params, tail) = csi.split_at(end.unwrap_or(csi.len()));
            let mut tail = tail.chars();
            let last = tail.next().ok_or("unterminated CSI")?;
            self.csi(params, last)?;
            Ok(tail.as_str())
        } else if let Some(osc) = body.strip_prefix(']') {
            let bel = osc.find('\x07').map(|i| (i, 1));
            let st = osc.find("\x1b\\").map(|i| (i, 2));
            let (end, len) = bel.into_iter().chain(st).min().ok_or("unterminated OSC")?;
            let (payload, tail) = osc.split_at(end);
            self.osc(payload)?;
            Ok(tail.get(len..).unwrap_or_default())
        } else {
            Err(match body.chars().next() {
                Some(ch) => format!("bare ESC before {ch:?}"),
                None => "bare ESC at the end".to_owned(),
            })
        }
    }

    fn csi(&mut self, params: &str, last: char) -> Result<(), String> {
        let unknown = || format!("unknown CSI {params:?} {last:?}");
        match (params, last) {
            ("0", 'm') => self.pen = None,
            (_, 'm') => {
                let (bold, fg, bg) =
                    sgr(params).ok_or_else(|| format!("unknown SGR {params:?}"))?;
                let full = || {
                    Some(Style {
                        fg: fg?,
                        bg: bg?,
                        bold: bold?,
                    })
                };
                let old = self
                    .pen
                    .or_else(full)
                    .ok_or_else(|| format!("partial SGR {params:?} before any style"))?;
                self.pen = Some(Style {
                    fg: fg.unwrap_or(old.fg),
                    bg: bg.unwrap_or(old.bg),
                    bold: bold.unwrap_or(old.bold),
                });
            }
            (_, 'C') => {
                let n = params.parse::<usize>().ok().filter(|&n| n > 0);
                let col = self.at.1 + n.ok_or_else(unknown)?;
                if col >= self.cols {
                    let row = self.at.0 + 1;
                    return Err(format!(
                        "move outside the screen to row {row} col {}",
                        col + 1
                    ));
                }
                self.at.1 = col;
            }
            ("2", 'J') => self.cells.fill(None),
            ("22;2", 't') => self.saved_titles.push(self.window_title.clone()),
            ("23;2", 't') => {
                let kept = self.saved_titles.pop();
                self.window_title = kept.ok_or("a title popped that was never pushed")?;
            }
            ("", 'H') => self.at = (0, 0),
            (_, 'H') => {
                let (row, col) = params.split_once(';').ok_or_else(unknown)?;
                let num = |n: &str| n.parse::<usize>().map_err(|_| unknown());
                let (row, col) = (num(row)?, num(col)?);
                if !(1..=self.rows).contains(&row) || !(1..=self.cols).contains(&col) {
                    return Err(format!("move outside the screen to row {row} col {col}"));
                }
                self.at = (row - 1, col - 1);
            }
            (">1", 'u') => self.keyboard_pushed += 1,
            // Popping an empty stack does nothing.
            ("<", 'u') => self.keyboard_pushed = self.keyboard_pushed.saturating_sub(1),
            (_, 'h' | 'l') => {
                let mode = params.strip_prefix('?').and_then(|n| n.parse().ok());
                let mode = mode.filter(|m| MODES.contains(m)).ok_or_else(unknown)?;
                if mode == 1049 {
                    // Switching screens shows the other one: the alternate screen starts
                    // blank, and the shell's own screen is not modelled.
                    self.cells.fill(None);
                }
                if last == 'h' {
                    self.modes.insert(mode);
                } else {
                    self.modes.remove(&mode);
                }
            }
            _ => return Err(unknown()),
        }
        Ok(())
    }

    fn osc(&mut self, payload: &str) -> Result<(), String> {
        let unknown = || format!("unknown OSC {payload:?}");
        if let Some(rest) = payload.strip_prefix("66;") {
            let (meta, text) = rest.split_once(';').ok_or_else(unknown)?;
            let side = meta.strip_prefix("s=").and_then(|s| s.parse().ok());
            let side = side
                .filter(|s| (1..=MAX_SIDE).contains(s))
                .ok_or_else(|| format!("unknown OSC 66 {meta:?}"))?;
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) if ch.is_control() => Err(format!("raw control char {ch:?}")),
                (Some(ch), None) => self.put(ch, side, side),
                _ => Err(format!("unknown OSC 66 text {text:?}")),
            }
        } else if let Some(rest) = payload.strip_prefix("1337;SetUserVar=ccworld") {
            // Exactly the value `tty::MARK` sets, base64 of `1`, or none to remove it.
            match rest {
                "=MQ==" => self.marked = true,
                "" => self.marked = false,
                _ => return Err(unknown()),
            }
            Ok(())
        } else if let Some(title) = payload.strip_prefix("2;") {
            if title.chars().any(char::is_control) {
                return Err(format!("raw control char in the title {title:?}"));
            }
            self.window_title = Some(title.to_owned());
            Ok(())
        } else if let Some(rest) = payload.strip_prefix("99;") {
            let (meta, text) = rest.split_once(';').ok_or_else(unknown)?;
            self.notice(meta, text)
        } else {
            Err(unknown())
        }
    }

    /// One OSC 99 chunk, with only the keys `notification_bytes` writes: a title with `d=0` is
    /// held until the body with `d=1` and the same id, which records the notice. A second
    /// title while one waits is an error.
    fn notice(&mut self, meta: &str, text: &str) -> Result<(), String> {
        let unknown = || format!("unknown OSC 99 {meta:?}");
        let mut keys = Vec::new();
        for pair in meta.split(':') {
            let (name, value) = pair.split_once('=').ok_or_else(unknown)?;
            if !NOTICE_KEYS.contains(&name) {
                return Err(format!("unknown OSC 99 key {name:?} in {meta:?}"));
            }
            keys.push((name, value));
        }
        let key = |k: &str| keys.iter().find(|(name, _)| *name == k).map(|(_, v)| *v);
        let id = key("i").ok_or_else(unknown)?;
        match (key("p"), key("d")) {
            (Some("title"), Some("0")) => {
                if let Some((held, _)) = &self.title {
                    return Err(format!(
                        "notice title {id:?} while {held:?} waits for its body"
                    ));
                }
                self.title = Some((id.to_owned(), text.to_owned()));
            }
            (Some("body"), Some("1")) => match self.title.take() {
                Some((held, title)) if held == id => self.notices.push(Notification {
                    id: held,
                    title,
                    body: text.to_owned(),
                }),
                _ => return Err(format!("notice body without its title: {meta:?}")),
            },
            _ => return Err(unknown()),
        }
        Ok(())
    }

    fn text(&mut self, ch: char) -> Result<(), String> {
        if ch.is_control() {
            return Err(format!("raw control char {ch:?}"));
        }
        let w = width(ch);
        self.put(ch, w, 1)
    }

    /// Writes `ch` over `wide` x `high` cells at the cursor, clipped to the screen, erasing
    /// every wide or enlarged char it lands on, and moves the cursor `wide` cells right.
    fn put(&mut self, ch: char, wide: usize, high: usize) -> Result<(), String> {
        let style = self
            .pen
            .ok_or_else(|| format!("text {ch:?} before any style"))?;
        let (r0, c0) = self.at;
        if r0 >= self.rows || c0 >= self.cols {
            let (row, col) = (r0 + 1, c0 + 1);
            return Err(format!("write outside the screen at row {row} col {col}"));
        }
        if high == 1 && c0 + wide > self.cols {
            return Err(format!("{ch:?} split at the edge"));
        }
        let cols = self.cols;
        let block = |r: usize, c: usize, side: usize| {
            (r..(r + side).min(self.rows))
                .flat_map(move |y| (c..(c + side).min(cols)).map(move |x| y * cols + x))
        };
        let area: Vec<usize> = (r0..(r0 + high).min(self.rows))
            .flat_map(|y| (c0..(c0 + wide).min(cols)).map(move |x| y * cols + x))
            .collect();
        for &p in &area {
            if let Some((_, _, origin)) = self.cells[p] {
                for q in block(origin / cols, origin % cols, MAX_SIDE).collect::<Vec<_>>() {
                    if matches!(self.cells[q], Some((_, _, o)) if o == origin) {
                        self.cells[q] = None;
                    }
                }
            }
        }
        for &p in &area {
            self.cells[p] = Some((ch, style, r0 * cols + c0));
        }
        self.typed.push(ch);
        self.at = (r0, c0 + wide);
        Ok(())
    }
}

/// The attributes an SGR sets as the diff writes it, as (bold, foreground, background): at
/// least one of weight (1 bold, 22 normal), `38;2;r;g;b` and `48;2;r;g;b`, each at most once
/// and in that order. `None` for any other shape.
fn sgr(params: &str) -> Option<(Option<bool>, Option<Rgb>, Option<Rgb>)> {
    let nums: Vec<u8> = params
        .split(';')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    let (bold, rest) = match nums.as_slice() {
        [1, rest @ ..] => (Some(true), rest),
        [22, rest @ ..] => (Some(false), rest),
        rest => (None, rest),
    };
    let colour = |rest: &[u8], lead: u8| match *rest {
        [l, 2, r, g, b, ref tail @ ..] if l == lead => (Some(Rgb::new(r, g, b)), tail.to_vec()),
        _ => (None, rest.to_vec()),
    };
    let (fg, rest) = colour(rest, 38);
    let (bg, rest) = colour(&rest, 48);
    let any = bold.is_some() || fg.is_some() || bg.is_some();
    (any && rest.is_empty()).then_some((bold, fg, bg))
}
