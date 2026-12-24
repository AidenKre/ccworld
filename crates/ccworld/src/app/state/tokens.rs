//! The token history as the app holds it: the worker that fills it, the newest totals it
//! sent, and the usage table opened over them. Taking the totals is a non-blocking look at a
//! channel, so no frame waits for a transcript; the table is worked out only while it is open,
//! and again only when what it is made from changes.
//!
//! Must not know: how transcripts are read, how the table is drawn.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use ccworld_term::{Frame, Key, Terminal};

use super::App;
use crate::app::sources::Sources;
use crate::clock::day_month;
use crate::model::types::FleetView;
use crate::tokens::ingest::{LiveSessions, Progress};
use crate::tokens::range::{Period, Range, Table, breakdown, query};
use crate::tokens::worker::{Feed, Snapshot};
use crate::tokens::{History, Label, Labels, hour_of};
use crate::ui::tokens::{TokensAction, TokensScreen, TokensView};

/// What a table was made from: when this is as it was, so is the table.
#[derive(Clone)]
struct Source {
    history: Option<Arc<History>>,
    range: Range,
    /// The hour of the clock: the ranges move with it.
    hour: u64,
    /// The live sessions, with the names the fleet shows for them.
    live: BTreeMap<String, String>,
    /// The session whose periods are open.
    detail: Option<String>,
}

impl PartialEq for Source {
    fn eq(&self, other: &Source) -> bool {
        let same = match (&self.history, &other.history) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same && self.range == other.range
            && self.hour == other.hour
            && self.live == other.live
            && self.detail == other.detail
    }
}

/// The open usage table: the screen, and the rows it shows.
pub(crate) struct UsageBox {
    screen: TokensScreen,
    table: Table,
    /// Where the history starts, when the range reaches before it.
    since: Option<String>,
    /// The periods of the open detail, newest first.
    periods: Vec<Period>,
    source: Option<Source>,
}

impl App {
    /// This app taking the token history from `feed`.
    #[must_use]
    pub fn with_tokens(mut self, feed: Feed) -> App {
        self.token_feed = Some(feed);
        self
    }

    /// The newest totals the worker has sent; `None` before the first, and for an app with no
    /// worker.
    pub fn tokens(&self) -> Option<&Snapshot> {
        self.tokens.as_ref()
    }

    /// Takes the newest snapshot that has arrived. From the first that says every transcript is
    /// up to date, each one's totals go to the fleet for the shares of usage, and the hours up
    /// to the one `now_ms` is in go to the fish rack, again when that hour changes.
    pub(crate) fn poll_tokens(&mut self, now_ms: u64) {
        let mut arrived = false;
        if let Some(latest) = self.token_feed.as_ref().and_then(Feed::latest) {
            // A saved history is marked as having read everything, yet lacks what was written
            // while ccworld was not running until this run has read it, oldest files first.
            self.tokens_caught_up |= latest.progress == Progress::Ready;
            if self.tokens_caught_up {
                self.fleet.take_history(Arc::clone(&latest.history));
            }
            self.tokens = Some(latest);
            arrived = true;
        }
        let hour = hour_of(now_ms);
        if arrived || hour != self.catch_hour {
            self.catch_hour = hour;
            let read = self.tokens.as_ref().filter(|_| self.tokens_caught_up);
            let catch = read.map(|s| s.history.recent_output(now_ms));
            self.composer.set_catch(catch.unwrap_or_default());
        }
    }

    /// Gives the worker the label of each live session in `view` when they changed since they
    /// were last given: the name the table shows for it, and the keeper's mark. The keeper's
    /// session has no name of its own to give.
    pub(crate) fn send_token_labels(&mut self, view: &FleetView) {
        let Some(feed) = &self.token_feed else {
            return;
        };
        if self.labels_are_current(view) {
            return;
        }
        let named = view.ships.iter().map(|ship| {
            let label = Label {
                name: ship.name.clone(),
                ..Label::default()
            };
            (ship.id.clone(), label)
        });
        let keeper = view.keeper.iter().map(|keeper| {
            let label = Label {
                keeper: true,
                ..Label::default()
            };
            (keeper.id.clone(), label)
        });
        let labels: Labels = named.chain(keeper).collect();
        if labels != self.token_labels {
            feed.label(labels.clone());
            self.token_labels = labels;
        }
    }

    /// Gives the worker the live sessions of `sources` and their transcripts when they
    /// changed since they were last given, so that it looks at those files every second.
    pub(crate) fn send_token_watch(&mut self, sources: &Sources) {
        let Some(feed) = &self.token_feed else {
            return;
        };
        let live = sources.live_transcripts();
        let given = self.token_live.as_ref().is_some_and(|kept| {
            kept.len() == live.len()
                && kept
                    .iter()
                    .map(|(id, path)| (id.as_str(), path.as_deref()))
                    .eq(live.iter().map(|(&id, &path)| (id, path)))
        });
        if !given {
            let live: LiveSessions = live
                .into_iter()
                .map(|(id, path)| (id.to_owned(), path.map(Path::to_path_buf)))
                .collect();
            feed.watch(live.clone());
            self.token_live = Some(live);
        }
    }

    /// Whether the labels last given to the worker are exactly those `view` would give, found
    /// without building them: nearly every tick changes nothing. Same size and every ship and
    /// the keeper present as built means the same map, since ids in `view` are told apart.
    pub(super) fn labels_are_current(&self, view: &FleetView) -> bool {
        let kept = &self.token_labels;
        kept.len() == view.ships.len() + usize::from(view.keeper.is_some())
            && view.ships.iter().all(|ship| {
                kept.get(&ship.id)
                    .is_some_and(|l| l.name == ship.name && l.folder.is_empty() && !l.keeper)
            })
            && view.keeper.iter().all(|keeper| {
                kept.get(&keeper.id)
                    .is_some_and(|l| l.name.is_empty() && l.folder.is_empty() && l.keeper)
            })
    }

    /// Stops the worker and waits for the pass it is in to end, so that nothing of it is left
    /// running.
    pub fn finish_tokens(&mut self) {
        if let Some(feed) = &mut self.token_feed {
            feed.finish();
        }
    }

    /// Whether the usage table is open.
    pub fn usage_open(&self) -> bool {
        self.usage.is_some()
    }

    /// Whether the token worker is reading transcripts: it was started and has not yet said
    /// that every transcript is up to date. An app with no worker has none busy.
    pub fn token_worker_busy(&self) -> bool {
        matches!(self.token_progress(), Progress::Reading { .. })
    }

    /// Opens the usage table, on the default range.
    pub(crate) fn open_usage(&mut self, now_ms: u64) {
        self.usage = Some(UsageBox {
            screen: TokensScreen::open(),
            table: Table {
                rows: Vec::new(),
                total: query(
                    &History::default(),
                    Range::DEFAULT,
                    0,
                    &BTreeSet::new(),
                    &|_| 0,
                )
                .total,
                covers_from_s: None,
                short: false,
            },
            since: None,
            periods: Vec::new(),
            source: None,
        });
        self.refresh_usage(now_ms);
    }

    /// A key while the usage table is open.
    pub(crate) fn handle_usage(&mut self, key: Key, term: &mut dyn Terminal, now_ms: u64) {
        let Some(open) = self.usage.as_mut() else {
            return;
        };
        match open.screen.key(key, &open.table) {
            TokensAction::None => {}
            TokensAction::Close => self.usage = None,
            TokensAction::Go(id) => match self.fleet.pid_of(&id) {
                Some(pid) => self.switch(id, pid, term),
                None => {
                    if let Some(open) = self.usage.as_mut() {
                        open.screen
                            .say("that session has ended: there is no window to go to");
                    }
                }
            },
        }
        self.refresh_usage(now_ms);
    }

    /// Works the table out again if the totals, the range, the hour or the live sessions
    /// changed since it was last worked out.
    pub(crate) fn refresh_usage(&mut self, now_ms: u64) {
        let Some((range, detail)) = self.usage.as_ref().map(|open| {
            (
                open.screen.range(),
                open.screen.detail_session().map(str::to_owned),
            )
        }) else {
            return;
        };
        let secs = now_ms / 1000;
        let live: BTreeMap<String, String> = self
            .fleet
            .live_ids()
            .into_iter()
            .map(|id| {
                let name = self.fleet.name_of(&id).unwrap_or_default();
                (id, name)
            })
            .collect();
        let source = Source {
            history: self.tokens.as_ref().map(|s| Arc::clone(&s.history)),
            range,
            hour: secs / 3600,
            live,
            detail,
        };
        if self
            .usage
            .as_ref()
            .is_some_and(|open| open.source.as_ref() == Some(&source))
        {
            return;
        }
        let now_offset_s = self.offsets.current(secs, &*self.date);
        let offsets = RefCell::new(std::mem::take(&mut self.offsets));
        let date = &*self.date;
        // Each second is a new instant to `at`, which would start `date` on the frame thread at
        // every refresh.
        let offset_at = |s: u64| {
            if s == secs {
                now_offset_s
            } else {
                offsets.borrow_mut().at(s, secs, date)
            }
        };
        let empty = History::default();
        let history = source.history.as_deref().unwrap_or(&empty);
        let ids: BTreeSet<String> = source.live.keys().cloned().collect();
        let mut table = query(history, range, secs, &ids, &offset_at);
        for row in &mut table.rows {
            if let Some(name) = source.live.get(&row.session).filter(|n| !n.is_empty()) {
                row.label.name.clone_from(name);
            }
        }
        let periods = source.detail.as_deref().map_or_else(Vec::new, |session| {
            breakdown(history, session, range, secs, &offset_at)
        });
        let since = table
            .covers_from_s
            .filter(|_| table.short)
            .map(|s| day_month(s, offset_at(s)));
        self.offsets = offsets.into_inner();
        if let Some(open) = self.usage.as_mut() {
            open.table = table;
            open.since = since;
            open.periods = periods;
            open.source = Some(source);
        }
    }

    /// How far the history has been read, as the table says it.
    fn token_progress(&self) -> Progress {
        match (&self.tokens, &self.token_feed) {
            (Some(held), _) => held.progress,
            (None, Some(_)) => Progress::Reading { done: 0, found: 0 },
            (None, None) => Progress::NoData,
        }
    }

    /// Draws the usage table over `frame` if it is open.
    pub(crate) fn draw_usage(&mut self, frame: &mut Frame) -> Option<(u16, u16, u16, u16)> {
        let progress = self.token_progress();
        if let Some(open) = self.usage.as_mut() {
            let view = TokensView {
                table: &open.table,
                progress,
                since: open.since.as_deref(),
                periods: &open.periods,
                hours: self.prefs.hours,
            };
            return open.screen.draw(frame, &view);
        }
        None
    }
}
