//! The rules about what a person reads on the screen: a blocked session shows as blocked,
//! the views of a session agree, and the picture stays off the HUD (rules 2 to 4). They read
//! words, so they hold for any run that has a screen.
//!
//! Must not know: how the screen was written, or the app's types.

use ccworld_term::testutil::{Screen, width};

use super::place::Rect;

/// What the model says a session is doing, as a person would tell the states apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// At sea.
    Working,
    /// Resting at anchor, unvisited or visited.
    Idle,
    /// Waiting for a permission, an answer or a plan's approval.
    Blocked,
    /// The turn ended and its background agents still work.
    Ended,
    /// A turn finished and not yet looked at.
    Done,
    /// The plan's limit was hit.
    Limit,
    /// The turn ended in an error.
    Error,
}

impl State {
    /// Whether the person is being asked to act, as the top bar counts "need you".
    fn needs_you(self) -> bool {
        matches!(self, State::Blocked | State::Done | State::Error)
    }

    /// Whether entering the state may send a notice: R50 names Blocked and Error only. A
    /// finished turn sends none, and the plan limit's one notice per reset time is held to
    /// that count by rule 5 itself, not by entries.
    pub(crate) fn is_event(self) -> bool {
        matches!(self, State::Blocked | State::Error)
    }

    /// The words that follow the name under the ship; none for the quiet states.
    fn label_words(self) -> &'static [&'static str] {
        match self {
            State::Working | State::Ended | State::Idle => &[],
            State::Blocked => &["question", "permission", "plan"],
            State::Done => &["done"],
            State::Limit => &["limit"],
            State::Error => &["error"],
        }
    }

    /// The words the panel's first line starts with.
    fn panel_words(self) -> &'static [&'static str] {
        match self {
            State::Working => &["working"],
            State::Ended => &["turn ended"],
            State::Idle => &["idle"],
            State::Blocked => &["wants", "asks", "plan ready"],
            State::Done => &["finished"],
            State::Limit => &["limit"],
            State::Error => &["error"],
        }
    }
}

/// Whether a session's ship lies still or is on its way, as the app says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    /// At its place, or waiting for a route to the next.
    Moored,
    /// Sailing: its label lies under those of moored ships.
    Sailing,
}

/// One session as the model has it.
#[derive(Clone, Debug)]
pub(crate) struct Known {
    /// The name shown under the ship and on the panel.
    pub(crate) name: String,
    /// What it is doing.
    pub(crate) state: State,
    /// Whether the panel describes it.
    pub(crate) selected: bool,
    /// Other states it may show while the picture lags the events (spec R12); empty once
    /// settled.
    pub(crate) also: Vec<State>,
    /// Whether the picture has caught up, so that its label must be there.
    pub(crate) settled: bool,
    /// Whether the session may not be in the app yet, or no longer.
    pub(crate) maybe: bool,
    /// Whether the app says its ship is sailing, when rule 3 does not require its state word
    /// (docs/decisions/0231).
    pub(crate) way: Way,
}

impl Known {
    /// A session that has settled in `state`.
    pub(crate) fn sure(name: &str, state: State, selected: bool) -> Known {
        Known {
            name: name.to_string(),
            state,
            selected,
            also: Vec::new(),
            settled: true,
            maybe: false,
            way: Way::Moored,
        }
    }

    /// Whether the screen must show exactly `state`: settled, there and with no other choice.
    pub(crate) fn firm(&self) -> bool {
        self.settled && !self.maybe && self.also.is_empty()
    }

    /// Every state the session may show.
    fn states(&self) -> impl Iterator<Item = State> + '_ {
        std::iter::once(self.state).chain(self.also.iter().copied())
    }
}

/// The fewest and most sessions the app may hold, and the fewest and most that need the person.
pub(crate) fn ranges(known: &[Known]) -> ((usize, usize), (usize, usize)) {
    let sessions = (known.iter().filter(|k| !k.maybe).count(), known.len());
    let least = known
        .iter()
        .filter(|k| !k.maybe && k.states().all(State::needs_you))
        .count();
    let most = known
        .iter()
        .filter(|k| k.states().any(State::needs_you))
        .count();
    (sessions, (least, most))
}

/// Every state word a label can carry, to find one that must not be there.
const ALL_WORDS: [&str; 6] = ["question", "permission", "plan", "done", "error", "limit"];

/// The rows between the top bar and the panel, where ships and labels are.
fn picture_rows(screen: &Screen, at: Rect) -> Vec<String> {
    (at.row + 1..at.panel())
        .filter_map(|r| u16::try_from(r).ok())
        .map(|r| screen.row_text(r))
        .collect()
}

/// The panel's title row, which names the selected session and says what it does.
fn panel_row(screen: &Screen, at: Rect) -> String {
    u16::try_from(at.panel()).map_or_else(|_| String::new(), |r| screen.row_text(r))
}

/// Rule 2: a blocked session the cap surely draws shows its ship's label with what it waits for
/// and, when selected, the panel says so.
pub(crate) fn blocked_shows(screen: &Screen, at: Rect, known: &[Known]) -> Result<(), String> {
    let rows = picture_rows(screen, at);
    for (i, k) in known.iter().enumerate() {
        if !k.firm() || k.state != State::Blocked || cap_draws(i, known) != Some(true) {
            continue;
        }
        let labelled = has_word(&rows, &k.name, k.state, known);
        if !labelled {
            return Err(format!("rule 2: blocked {:?} has no blocked label", k.name));
        }
        if k.selected && !panel_says(&panel_row(screen, at), &k.name, k.state) {
            return Err(format!(
                "rule 2: the panel does not say {:?} is blocked",
                k.name
            ));
        }
    }
    Ok(())
}

/// Cells of a name that must show, whole and in order, before a `…` that cuts the rest: the
/// label is cut to the room its ship has, which is as little as the 9 cells of a berth at the
/// gray dock, 8 of them the name, and not the 40 cells a name may take.
const CUT_KEEPS: usize = 8;

/// The text of `row` from cell `col` on: a wide char takes two cells but is one char.
fn from_cell(row: &str, col: usize) -> String {
    let mut at = 0;
    row.chars()
        .skip_while(|c| {
            let before = at;
            at += width(*c);
            before < col
        })
        .collect()
}

/// The ways `name` may be written on the screen: whole, or cut after at least `CUT_KEEPS`
/// cells and ended with `…`.
fn spellings(name: &str) -> Vec<String> {
    let mut out = vec![name.to_owned()];
    let mut head = String::new();
    let mut used = 0;
    for c in name.chars() {
        if used >= CUT_KEEPS {
            out.push(format!("{head}…"));
        }
        head.push(c);
        used += width(c);
    }
    out
}

/// Whether `after`, what follows `name` on its row, goes on as a longer name of the sessions
/// `known` does (`srv 2` after `srv`): then `name` is a plain name inside another, numbered one,
/// whose number may be covered by the label beside it.
fn continues(after: &str, name: &str, known: &[Known]) -> bool {
    let longer = format!("{name} ");
    after
        .strip_prefix(' ')
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with(' '))
        && known.iter().any(|k| k.name.starts_with(&longer))
}

/// Whether the picture holds a label that says `name` whole and then `word`: on one row, or with the
/// name on a row and the word starting the row under it, in the same column, as a label of two
/// lines does. The name is a whole word: it starts a word (the tail of a longer name, `e` in
/// `dockside`, is not the name) and no clash number follows it (`srv` is not the start of
/// `srv 2` of a session the model has).
fn says(rows: &[String], name: &str, word: &str, known: &[Known]) -> bool {
    says_as(rows, &[name.to_owned()], (name, word), known)
}

/// Like `says`, and a label that cuts the name short with `…` counts as well (`spellings`). Used
/// to find a label that must be there, not one that must not: a cut name is too short to tell
/// from the first line of another label that lies under it.
fn shows(rows: &[String], name: &str, word: &str, known: &[Known]) -> bool {
    says_as(rows, &spellings(name), (name, word), known)
}

/// Whether the picture holds one of `spelt`, as `name` is written, and then `word`.
fn says_as(rows: &[String], spelt: &[String], (name, word): (&str, &str), known: &[Known]) -> bool {
    rows.iter().enumerate().any(|(i, row)| {
        spelt.iter().any(|spelling| {
            row.match_indices(spelling.as_str()).any(|(at, _)| {
                let head = row.get(..at).unwrap_or_default();
                if head.chars().next_back().is_some_and(char::is_alphanumeric) {
                    return false;
                }
                let after = row.get(at + spelling.len()..).unwrap_or_default();
                if continues(after, name, known) {
                    return false;
                }
                let one = after
                    .strip_prefix(' ')
                    .is_some_and(|rest| rest.starts_with(word));
                let col: usize = head.chars().map(width).sum();
                let two = rows
                    .get(i + 1)
                    .is_some_and(|under| from_cell(under, col).starts_with(word));
                one || two
            })
        })
    })
}

/// Whether the picture holds `name` followed by one of the state's label words.
fn has_word(rows: &[String], name: &str, state: State, known: &[Known]) -> bool {
    state
        .label_words()
        .iter()
        .any(|w| shows(rows, name, w, known))
}

/// Whether the panel row names the session and then one of the state's panel words.
fn panel_says(row: &str, name: &str, state: State) -> bool {
    state
        .panel_words()
        .iter()
        .any(|w| row.contains(&format!("{name} ── {w}")))
}

/// The count written before `noun` in `text`, as in `3 sessions`.
fn count_before(text: &str, noun: &str) -> Option<usize> {
    let head = text.split(noun).next().filter(|h| h.len() < text.len())?;
    head.rsplit(|c: char| !c.is_ascii_digit() && c != ' ')
        .next()?
        .trim()
        .parse()
        .ok()
}

/// Rule 3: the ship's label, the panel and the top bar tell the same story, and the top bar's
/// totals are the sessions the model has. Past twelve, a label is demanded only of a ship the
/// cap surely draws, and a ship it surely hides must have none.
pub(crate) fn views_agree(screen: &Screen, at: Rect, known: &[Known]) -> Result<(), String> {
    let bar = u16::try_from(at.row).map_or_else(|_| String::new(), |r| screen.row_text(r));
    let ((few, many), (need_few, need_many)) = ranges(known);
    let total = count_before(&bar, " session");
    if !total.map_or(few == 0, |t| (few..=many).contains(&t)) {
        return Err(format!(
            "rule 3: top bar counts {total:?} sessions, the model has {few} to {many}"
        ));
    }
    let need = count_before(&bar, " need you");
    if !need.map_or(need_few == 0, |n| (need_few..=need_many).contains(&n)) {
        return Err(format!(
            "rule 3: top bar does not say {need_few} to {need_many} need you: {bar:?}"
        ));
    }
    hidden_counted(&bar, known)?;
    let rows = picture_rows(screen, at);
    for (i, k) in known.iter().enumerate() {
        if !k.firm() {
            let wrong = ALL_WORDS.iter().find(|w| {
                let allowed = k.states().any(|s| s.label_words().contains(w));
                !allowed && says(&rows, &k.name, w, known)
            });
            if let Some(w) = wrong {
                return Err(format!(
                    "rule 3: {:?} is {:?} or {:?} but its label says {w}",
                    k.name, k.state, k.also
                ));
            }
            continue;
        }
        let drawn = cap_draws(i, known);
        if k.state.label_words().is_empty() || drawn == Some(false) {
            let wrong = ALL_WORDS.iter().find(|w| says(&rows, &k.name, w, known));
            if let Some(w) = wrong {
                let is = if drawn == Some(false) {
                    "hidden past twelve".to_string()
                } else {
                    format!("{:?}", k.state)
                };
                return Err(format!(
                    "rule 3: {:?} is {is} but its label says {w}",
                    k.name
                ));
            }
        } else if k.state != State::Blocked && drawn == Some(true) {
            if k.way == Way::Sailing {
                let wrong = ALL_WORDS
                    .iter()
                    .find(|w| !k.state.label_words().contains(w) && says(&rows, &k.name, w, known));
                if let Some(w) = wrong {
                    return Err(format!(
                        "rule 3: {:?} is {:?} but its label says {w}",
                        k.name, k.state
                    ));
                }
            } else if !has_word(&rows, &k.name, k.state, known) {
                return Err(format!(
                    "rule 3: {:?} is {:?} but no label says so",
                    k.name, k.state
                ));
            }
        }
        if k.selected && !panel_says(&panel_row(screen, at), &k.name, k.state) {
            return Err(format!(
                "rule 3: the panel does not say {:?} is {:?}",
                k.name, k.state
            ));
        }
    }
    Ok(())
}

/// The most ships the sea shows (R35).
const MAX_SHIPS: usize = 12;

/// How the cap keeps a state, as the app ranks it (R35): Blocked and Error are kept first, then
/// Working, then Done, then Idle and Limit. The cap hides the ships of the highest rank.
fn keep_rank(state: State) -> u8 {
    match state {
        State::Blocked | State::Error => 0,
        State::Working | State::Ended => 1,
        State::Done => 2,
        State::Idle | State::Limit => 3,
    }
}

/// Whether the cap of twelve (R35), if `known[i]` is there, surely draws it (`Some(true)`),
/// surely hides it (`Some(false)`), or cannot be told from the states alone (`None`): within a
/// rank the app hides the longest idle first, which the rules do not see. A ship is hidden when
/// fewer ships than the cap leaves out rank below it, so the count is bounded over every state
/// each session may be in and over the sessions that may not be there.
pub(crate) fn cap_draws(i: usize, known: &[Known]) -> Option<bool> {
    let k = &known[i];
    let most_out = known.len().saturating_sub(MAX_SHIPS);
    let least_out = known
        .iter()
        .filter(|o| !o.maybe)
        .count()
        .saturating_sub(MAX_SHIPS);
    let ranks = |o: &Known| o.states().map(keep_rank).collect::<Vec<u8>>();
    let mine = ranks(k);
    let (best, worst) = (mine.iter().min()?, mine.iter().max()?);
    let others = || {
        known
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, o)| o)
    };
    let surely_below = others()
        .filter(|o| !o.maybe && ranks(o).iter().all(|r| r > worst))
        .count();
    let maybe_below = others()
        .filter(|o| ranks(o).iter().any(|r| r >= best))
        .count();
    if surely_below >= most_out {
        Some(true)
    } else if maybe_below < least_out {
        Some(false)
    } else {
        None
    }
}

/// Rule 3, R35: past twelve ships the rest are not drawn, and the top bar counts them as
/// `+N hidden`. Judged when every session is settled: the bar then says exactly the ships past
/// twelve, whatever state they are in, and nothing when there are twelve or fewer. The count does
/// not depend on the zones: a full zone (R31) changes where ships are drawn, not how many the
/// cap leaves out. Which ships go is judged by `cap_draws`.
fn hidden_counted(bar: &str, known: &[Known]) -> Result<(), String> {
    if !known.iter().all(Known::firm) {
        return Ok(());
    }
    let hidden = known.len().saturating_sub(MAX_SHIPS);
    let said = count_before(bar, " hidden").unwrap_or(0);
    if said == hidden {
        return Ok(());
    }
    Err(format!(
        "rule 3: top bar says {said} hidden, the model leaves out {hidden} of {} ships: {bar:?}",
        known.len()
    ))
}

/// Whether `ch` is a glyph of the picture: octants, sextants or block elements. The rename
/// prompt's cursor `▏` (U+258F) is a block element the picture never draws.
fn is_picture(ch: char) -> bool {
    ch != '\u{258F}'
        && matches!(u32::from(ch), 0x2580..=0x259F | 0x1FB00..=0x1FB3B | 0x1CD00..=0x1CDE5)
}

/// Rule 4, "text stays intact": no HUD character is replaced by the picture. The sea shows
/// through the blank cells of the top bar, so there a run of fewer than `GAP` backdrop cells
/// between two text cells is a character that was overwritten (the bar's own gaps are `GAP`
/// wide or more); the panel's three rows are all text, frame included. The screen is `cols`
/// wide and `at` is the picture's block; columns and rows in the words are counted from its corner. A write outside the
/// screen is rule 1's, since the strict screen rejects it.
pub(crate) fn hud_is_clear(screen: &Screen, cols: usize, at: Rect) -> Result<(), String> {
    const GAP: usize = 3;
    let text = |row: usize, col: usize| {
        let cell = screen.cells().get(row * cols + col).copied().flatten();
        cell.is_some_and(|(ch, ..)| !is_picture(ch))
    };
    let mut run = 0;
    let mut seen_text = false;
    for col in at.col..at.col + at.cols {
        if text(at.row, col) {
            if seen_text && (1..GAP).contains(&run) {
                return Err(format!(
                    "rule 4: the top bar's text is overdrawn before col {}",
                    col - at.col
                ));
            }
            (seen_text, run) = (true, 0);
        } else {
            run += 1;
        }
    }
    for row in at.panel()..at.row + at.rows {
        if let Some(col) = (at.col..at.col + at.cols).find(|&c| !text(row, c)) {
            return Err(format!(
                "rule 4: the panel is overdrawn at row {} col {}",
                row - at.row,
                col - at.col
            ));
        }
    }
    Ok(())
}
