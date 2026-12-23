//! The watch as the app holds it: the open box, what the logbook said when it was last read,
//! and who each of its sessions is now. The file is read as the box opens, when its span
//! changes and then at most every [`REREAD_MS`]; a closed box costs nothing.
//!
//! Must not know: the logbook's file format, how the box is drawn or worded.

mod story;

use std::collections::BTreeMap;

use ccworld_term::{Frame, Key, Terminal};

use super::App;
use crate::model::types::{Activity, FleetView};
use crate::tokens::Label;
use crate::ui::text::LocalTime;
use crate::ui::watch::{Story, WatchAction, WatchScreen, WatchView};

/// How long what was read from the logbook is shown before it is read again.
const REREAD_MS: u64 = 10_000;
/// The offset from UTC only changes on a full or half hour, so one answer does for each.
const OFFSET_STEP_S: u64 = 1800;

/// The open box.
pub(crate) struct WatchBox {
    screen: WatchScreen,
    /// What happened; `None` when there is no logbook.
    story: Option<Story>,
    read_ms: u64,
    /// The offset from UTC of each half hour a shown time falls in, by its start. Drawing only
    /// looks here: `date` runs as the logbook is read.
    offsets: BTreeMap<u64, i32>,
    now_offset_s: i32,
}

fn step_of(epoch_s: u64) -> u64 {
    epoch_s - epoch_s % OFFSET_STEP_S
}

impl App {
    /// Whether the watch is open.
    pub fn watch_open(&self) -> bool {
        self.watch.is_some()
    }

    /// Opens the watch, on the last 12 hours.
    pub(crate) fn open_watch(&mut self, now_ms: u64) {
        self.watch = Some(WatchBox {
            screen: WatchScreen::open(),
            story: None,
            read_ms: now_ms,
            offsets: BTreeMap::new(),
            now_offset_s: 0,
        });
        self.read_watch(now_ms);
    }

    /// Reads the logbook again when the open box's reading is old.
    pub(crate) fn refresh_watch(&mut self, now_ms: u64) {
        let stale = |open: &WatchBox| now_ms.abs_diff(open.read_ms) >= REREAD_MS;
        if self.watch.as_ref().is_some_and(stale) {
            self.read_watch(now_ms);
        }
    }

    /// Reads the logbook and the offsets its times need.
    fn read_watch(&mut self, now_ms: u64) {
        let Some(open) = self.watch.as_mut() else {
            return;
        };
        let span_h = open.screen.span_h();
        open.story = self
            .logbook
            .as_ref()
            .and_then(|logbook| logbook.written(0, now_ms).ok())
            .and_then(|reading| story::happened(&reading, span_h, now_ms));
        open.read_ms = now_ms;
        let to_s = now_ms / 1000;
        open.now_offset_s = self.offsets.current(to_s, &*self.date);
        let Some(story) = &open.story else {
            return;
        };
        let from_s = to_s.saturating_sub(span_h * 3600);
        let start = step_of(from_s);
        let date = &*self.date;
        let offsets = &mut self.offsets;
        let from_offset = *open
            .offsets
            .entry(start)
            .or_insert_with(|| offsets.at(start, to_s, date));
        let shown = (story.rows.iter().map(|row| row.at_ms / 1000))
            .chain(story.gaps.iter().flat_map(|g| [g.0 / 1000, g.1 / 1000]))
            .chain(story.known_from_ms.map(|ms| ms / 1000))
            .chain(story.limits.iter().map(|hit| hit.at_ms / 1000))
            .chain(story.limits.iter().filter_map(|hit| hit.resets_at_s));
        for at in shown {
            // With one offset at both ends of the span there is nothing to ask inside it.
            let settled = from_offset == open.now_offset_s && (from_s..=to_s).contains(&at);
            let now_offset = open.now_offset_s;
            open.offsets.entry(step_of(at)).or_insert_with(|| {
                if settled {
                    now_offset
                } else {
                    offsets.at(step_of(at), to_s, date)
                }
            });
        }
    }

    /// Who session `id` is, as the usage table names it: what the token history holds, with a
    /// live session's own name over it.
    fn watch_label(&self, id: &str, view: Option<&FleetView>) -> Label {
        let history = self.tokens.as_ref().map(|s| &s.history);
        let mut label = history
            .and_then(|h| h.sessions.get(id))
            .map_or_default(|s| s.label.clone());
        if let Some(name) = self.fleet.name_of(id).filter(|n| !n.is_empty()) {
            label.name = name;
        }
        label.keeper |= view
            .and_then(|v| v.keeper.as_ref())
            .is_some_and(|k| k.id == id);
        label
    }

    /// A key while the watch is open.
    pub(crate) fn handle_watch(&mut self, key: Key, term: &mut dyn Terminal, now_ms: u64) {
        let Some(open) = self.watch.as_mut() else {
            return;
        };
        let rows = open.story.as_ref().map_or(&[][..], |s| &s.rows);
        match open.screen.key(key, rows) {
            WatchAction::None => {}
            WatchAction::Close => self.watch = None,
            WatchAction::Span => self.read_watch(now_ms),
            WatchAction::Go(id) => {
                if let Some(pid) = self.fleet.pid_of(&id) {
                    self.switch(id, pid, term);
                } else {
                    let label = self.watch_label(&id, None);
                    if let Some(open) = self.watch.as_mut() {
                        open.screen.say_ended(&id, &label);
                    }
                }
            }
        }
    }

    /// Draws the watch over `frame` if it is open.
    pub(crate) fn draw_watch(
        &mut self,
        frame: &mut Frame,
        view: &FleetView,
    ) -> Option<(u16, u16, u16, u16)> {
        let mut open = self.watch.take()?;
        let session = |id: &str| -> (Label, Option<Activity>) {
            let activity = view.session(id).map(|s| s.activity.clone());
            (self.watch_label(id, Some(view)), activity)
        };
        let now_offset = open.now_offset_s;
        let offsets = &open.offsets;
        let offset_at = |s: u64| offsets.get(&step_of(s)).copied().unwrap_or(now_offset);
        let shown = WatchView {
            story: open.story.as_ref(),
            session: &session,
            local: LocalTime::new(&offset_at, now_offset, self.prefs.hours),
        };
        let area = open.screen.draw(frame, &shown);
        self.watch = Some(open);
        area
    }
}
