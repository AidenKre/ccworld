//! The token usage screen: which range, sort column and row are chosen, what each key does to
//! them, and the table drawn over an already composed frame.
//!
//! Must not know: where the history comes from, how a window is switched to, files, terminal
//! bytes.

mod cols;
mod draw;
pub mod num;

use ccworld_term::Key;

use self::cols::sort_key;
pub(super) use self::cols::{aligned, who};
use crate::clock::Hours;
use crate::tokens::ingest::Progress;
use crate::tokens::range::{Period, Range, Row, Table};

/// The column the rows are ordered by, largest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    /// Output tokens.
    Output,
    /// Share of all output.
    Share,
    /// Input tokens.
    Input,
    /// Cache write tokens.
    CacheWrite,
    /// Cache read tokens.
    CacheRead,
    /// Share of requests that found the cache cold.
    Cold,
    /// Output tokens of subagents.
    Subagents,
}

impl Sort {
    /// Every sort column, left to right.
    const ALL: [Sort; 7] = [
        Sort::Output,
        Sort::Share,
        Sort::Input,
        Sort::CacheWrite,
        Sort::CacheRead,
        Sort::Cold,
        Sort::Subagents,
    ];

    /// The column `step` places to the right (negative: left); the ends stay.
    fn moved(self, step: isize) -> Sort {
        let at = Sort::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Sort::ALL[at.saturating_add_signed(step).min(Sort::ALL.len() - 1)]
    }
}

/// What a key did to the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokensAction {
    /// Nothing the caller needs to act on.
    None,
    /// The screen should close.
    Close,
    /// The window of this live session should be switched to.
    Go(String),
}

/// What the caller tells the screen about the world around it.
pub struct TokensView<'a> {
    /// The rows to show.
    pub table: &'a Table,
    /// How far the history has been read.
    pub progress: Progress,
    /// The date the history starts, such as `3 Nov`, when the range reaches further back.
    pub since: Option<&'a str>,
    /// The periods of the session whose detail is open, newest first; empty when none is.
    pub periods: &'a [Period],
    /// How the hour of a period's time is written.
    pub hours: Hours,
}

/// One session's periods, shown in place of the table.
struct Detail {
    /// The session's id.
    session: String,
    /// Who it is, as the table's row said it.
    who: String,
    /// The first period shown.
    top: usize,
}

/// The open screen.
pub struct TokensScreen {
    range: Range,
    sort: Sort,
    /// The chosen session, by id so that it stays chosen as the order changes.
    pick: Option<String>,
    /// The person chose `pick` with `j` or `k`; else it is the row that was shown as marked.
    by_hand: bool,
    /// The first row shown, as a position in the order.
    top: usize,
    /// A reason to show in place of the keys until the next key.
    note: Option<String>,
    /// The open detail of one session; the chosen row and scroll of the table wait behind it.
    detail: Option<Detail>,
}

impl TokensScreen {
    /// Opens on the default range, sorted by output, with the first row chosen.
    #[must_use]
    pub fn open() -> TokensScreen {
        TokensScreen {
            range: Range::DEFAULT,
            sort: Sort::Output,
            pick: None,
            by_hand: false,
            top: 0,
            note: None,
            detail: None,
        }
    }

    /// The range being shown.
    #[must_use]
    pub fn range(&self) -> Range {
        self.range
    }

    /// The sort column.
    #[must_use]
    pub fn sort(&self) -> Sort {
        self.sort
    }

    /// The id of the session whose periods are shown, when its detail is open.
    #[must_use]
    pub fn detail_session(&self) -> Option<&str> {
        self.detail.as_ref().map(|d| d.session.as_str())
    }

    /// Shows `why` in place of the keys until the next key.
    pub fn say(&mut self, why: &str) {
        self.note = Some(why.to_owned());
    }

    /// The positions of `table`'s rows in the order shown: largest first by the sort column,
    /// ties in the table's own order.
    fn order(&self, table: &Table) -> Vec<usize> {
        let mut order: Vec<usize> = (0..table.rows.len()).collect();
        order.sort_by(|&a, &b| {
            let (ka, kb) = (
                sort_key(self.sort, &table.rows[a]),
                sort_key(self.sort, &table.rows[b]),
            );
            kb.cmp(&ka).then(a.cmp(&b))
        });
        order
    }

    /// Where the chosen row stands in `order`; the first when none is chosen or it has left
    /// the table.
    fn at(&self, table: &Table, order: &[usize]) -> usize {
        let pick = self.pick.as_deref();
        order
            .iter()
            .position(|&i| Some(table.rows[i].session.as_str()) == pick)
            .unwrap_or(0)
    }

    /// The chosen row, if the table has one.
    fn chosen<'a>(&self, table: &'a Table) -> Option<&'a Row> {
        let order = self.order(table);
        order.get(self.at(table, &order)).map(|&i| &table.rows[i])
    }

    /// Applies one key to `table`, the rows as last shown.
    pub fn key(&mut self, k: Key, table: &Table) -> TokensAction {
        let before = (self.range, self.sort);
        let action = self.table_key(k, table);
        // A new range or sort starts at its top row, unless the person chose one.
        if (self.range, self.sort) != before && !self.by_hand {
            self.pick = None;
        }
        action
    }

    /// What `k` does, to the table or to the detail in its place.
    fn table_key(&mut self, k: Key, table: &Table) -> TokensAction {
        self.note = None;
        if self.detail.is_some() {
            return self.detail_key(k);
        }
        match k {
            Key::Esc | Key::Char('u' | 'q') => return TokensAction::Close,
            Key::Char('d') => self.open_detail(table),
            Key::Char('[') => self.range = self.range.prev(),
            Key::Char(']') => self.range = self.range.next(),
            Key::Char('h') | Key::Left => self.sort = self.sort.moved(-1),
            Key::Char('l') | Key::Right => self.sort = self.sort.moved(1),
            Key::Char('j') | Key::Down => self.step(table, 1),
            Key::Char('k') | Key::Up => self.step(table, -1),
            Key::Enter => return self.enter(table),
            _ => {}
        }
        TokensAction::None
    }

    /// `d`: opens the periods of the chosen session, if there is one.
    fn open_detail(&mut self, table: &Table) {
        if let Some(row) = self.chosen(table) {
            let who = cols::session_text(row, 40);
            let session = row.session.clone();
            self.detail = Some(Detail {
                session,
                who,
                top: 0,
            });
        }
    }

    /// A key while a session's periods are shown: `d` and `Esc` go back to the table, `u` and
    /// `q` close it, `[` and `]` change the range, `j` and `k` scroll.
    fn detail_key(&mut self, k: Key) -> TokensAction {
        match k {
            Key::Esc | Key::Char('d') => self.detail = None,
            Key::Char('u' | 'q') => return TokensAction::Close,
            Key::Char('[') => self.range = self.range.prev(),
            Key::Char(']') => self.range = self.range.next(),
            Key::Char('j') | Key::Down => self.scroll(1),
            Key::Char('k') | Key::Up => self.scroll(-1),
            _ => {}
        }
        TokensAction::None
    }

    /// Moves the first period shown `by` places down (negative: up); drawing keeps it in range.
    fn scroll(&mut self, by: isize) {
        if let Some(detail) = &mut self.detail {
            detail.top = detail.top.saturating_add_signed(by);
        }
    }

    /// Chooses the row `by` places down the order (negative: up); the ends stay.
    fn step(&mut self, table: &Table, by: isize) {
        let order = self.order(table);
        let Some(last) = order.len().checked_sub(1) else {
            return;
        };
        let to = self.at(table, &order).saturating_add_signed(by).min(last);
        self.pick = Some(table.rows[order[to]].session.clone());
        self.by_hand = true;
    }

    /// Enter: go to the chosen session's window if it has one, else say why not.
    fn enter(&mut self, table: &Table) -> TokensAction {
        let Some(row) = self.chosen(table) else {
            return TokensAction::None;
        };
        if row.live {
            return TokensAction::Go(row.session.clone());
        }
        let who = cols::session_text(row, 40);
        self.note = Some(format!("{who} has ended: there is no window to go to"));
        TokensAction::None
    }
}

#[cfg(test)]
mod detail_tests;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod tests;
