//! Tests that a frame whose text plan is the last one's keeps the grid and draws what a frame
//! that writes it again draws, and that every input the text shows makes a frame write it.

use super::*;
use crate::model::types::{Usage, UsageWindow};
use crate::ui::compose::parts::text_cells;
use crate::ui::compose::text::TextKept;

/// Everything one frame of these tests is made from.
#[derive(Clone)]
pub(super) struct Moment {
    pub(super) view: FleetView,
    pub(super) selected: Option<&'static str>,
    pub(super) notices: Vec<String>,
    pub(super) rename: Option<RenameState>,
    pub(super) now_ms: u64,
    pub(super) size: (u16, u16),
    pub(super) answer: Option<String>,
    pub(super) light: bool,
}

impl Moment {
    pub(super) fn new() -> Moment {
        let mut v = two();
        v.keeper = Some(session("k", "keeper", Activity::Working));
        v.usage = Some(Usage {
            five_hour: Some(UsageWindow {
                used_pct: 61,
                resets_at_s: NOW_MS / 1000 + 3 * 3600 + 125,
            }),
            seven_day: None,
        });
        Moment {
            view: v,
            selected: None,
            notices: Vec::new(),
            rename: None,
            now_ms: NOW_MS,
            size: (136, 40),
            answer: None,
            light: false,
        }
    }

    pub(super) fn show(&self, c: &mut Composer, t_ms: u64) -> Frame {
        c.say_keeper(self.answer.clone());
        c.select_lighthouse(self.light);
        let input = ComposeInput {
            rename: self.rename.as_ref(),
            notices: &self.notices,
            now_ms: self.now_ms,
            t_ms,
            ..input(&self.view, self.selected)
        };
        c.compose(&input, self.size.0, self.size.1)
    }
}

/// What a run of frames left: the text and the frame of the last, and whether the second and
/// the last kept the grid.
struct Ran {
    text: Vec<TextCell>,
    before: Vec<TextCell>,
    frame: Frame,
    kept: (bool, bool),
}

/// Shows `base` twice and `then` once. With `wipe` the composer forgets its plan before the last
/// frame, so that frame writes the text in full.
fn run(base: &Moment, then: &Moment, wipe: bool) -> (Ran, Composer) {
    let mut c = warmed(&base.view);
    base.show(&mut c, T0);
    base.show(&mut c, T0 + 200);
    let (second, before) = (c.text_kept(), c.snowing.text().to_vec());
    if wipe {
        c.text_kept = TextKept::default();
    }
    let frame = then.show(&mut c, T0 + 400);
    let ran = Ran {
        text: c.snowing.text().to_vec(),
        before,
        frame,
        kept: (second, c.text_kept()),
    };
    (ran, c)
}

/// Checks that `then`, which differs from `base` in one thing the text shows, is drawn as it is
/// drawn by a composer that writes its text in full, and that it did not keep the grid.
fn assert_rewritten(base: &Moment, then: &Moment) -> Ran {
    let (kept, c) = run(base, then, false);
    let (fresh, _) = run(base, then, true);
    assert!(kept.kept.0, "the repeated frame keeps the grid");
    assert!(!kept.kept.1, "the changed frame writes the grid again");
    assert_eq!(kept.text, fresh.text);
    assert!(kept.frame == fresh.frame, "the frame is the same");
    assert_ne!(kept.text, kept.before, "the change shows in the text");
    let mut listed = Vec::new();
    text_cells(&c.text_grid, &mut listed);
    assert_eq!(kept.text, listed);
    kept
}

fn row0(text: &[TextCell]) -> String {
    text.iter().filter(|t| t.row == 0).map(|t| t.ch).collect()
}

#[test]
fn a_frame_with_the_text_of_the_last_keeps_the_grid_and_draws_the_same() {
    let mut m = Moment::new();
    m.selected = Some("s1");
    let mut kept = warmed(&m.view);
    let mut fresh = warmed(&m.view);
    for step in 0..4u64 {
        m.now_ms = NOW_MS + 200 * step;
        let a = m.show(&mut kept, T0 + 200 * step);
        if step == 3 {
            fresh.text_kept = TextKept::default();
        }
        let b = m.show(&mut fresh, T0 + 200 * step);
        assert!(a == b, "step {step}");
        assert_eq!(kept.snowing.text(), fresh.snowing.text(), "step {step}");
        if step > 0 {
            assert!(kept.text_kept(), "step {step} keeps the grid");
        }
    }
    assert!(!fresh.text_kept(), "the composer that forgot wrote it");
    assert!(kept.snowing.text().len() > 100);
}

#[test]
fn a_changed_token_rate_is_written() {
    let base = Moment::new();
    let mut then = base.clone();
    then.view.ships[1].tokens_per_min = 840;
    assert_rewritten(&base, &then);
}

#[test]
fn a_second_that_passes_is_written() {
    let base = Moment::new();
    let mut then = base.clone();
    then.now_ms += 1000;
    assert_rewritten(&base, &then);
}

#[test]
fn the_countdown_of_a_window_is_written() {
    let mut base = Moment::new();
    base.selected = None;
    let mut then = base.clone();
    then.now_ms += 1000;
    let ran = assert_rewritten(&base, &then);
    assert!(row0(&ran.text).contains("2m"), "{}", row0(&ran.text));
}

#[test]
fn the_reset_day_rolling_over_is_written() {
    let mut base = Moment::new();
    base.view.usage = Some(Usage {
        five_hour: Some(UsageWindow {
            used_pct: 61,
            resets_at_s: NOW_MS / 1000 + 100,
        }),
        seven_day: None,
    });
    base.now_ms = NOW_MS - 1000;
    let mut then = base.clone();
    then.now_ms = NOW_MS + 1000;
    let ran = assert_rewritten(&base, &then);
    assert!(row0(&ran.before).contains("resets Wed"));
    assert!(row0(&ran.text).contains("resets 00:01") && !row0(&ran.text).contains("Wed"));
}

#[test]
fn a_usage_figure_is_written() {
    let base = Moment::new();
    let mut then = base.clone();
    if let Some(w) = then.view.usage.as_mut().and_then(|u| u.five_hour.as_mut()) {
        w.used_pct = 62;
    }
    assert_rewritten(&base, &then);
}

#[test]
fn a_selection_and_its_marker_are_written() {
    let base = Moment::new();
    let mut then = base.clone();
    then.selected = Some("s1");
    assert_rewritten(&base, &then);
    let mut other = then.clone();
    other.selected = Some("s2");
    assert_rewritten(&then, &other);
}

#[test]
fn the_keepers_answer_is_written() {
    let base = Moment::new();
    let mut then = base.clone();
    then.answer = Some("the lock file is stale".to_string());
    let ran = assert_rewritten(&base, &then);
    assert!(ran.text.iter().any(|t| t.row == 1 && t.ch == 'l'));
}

#[test]
fn a_window_size_is_written() {
    let base = Moment::new();
    let mut then = base.clone();
    then.size = (150, 44);
    assert_rewritten(&base, &then);
}

#[test]
fn a_notice_is_written() {
    let base = Moment::new();
    let mut then = base.clone();
    then.notices = vec!["saved".to_string()];
    assert_rewritten(&base, &then);
}

#[test]
fn a_rename_buffer_is_written() {
    let mut base = Moment::new();
    base.selected = Some("s1");
    base.rename = Some(RenameState {
        id: "s1".into(),
        buffer: "ab".into(),
    });
    let mut then = base.clone();
    if let Some(r) = then.rename.as_mut() {
        r.buffer.push('c');
    }
    assert_rewritten(&base, &then);
}

#[test]
fn the_lighthouse_selected_is_written() {
    let base = Moment::new();
    let mut then = base.clone();
    then.light = true;
    assert_rewritten(&base, &then);
    let mut idle = base.clone();
    idle.view.keeper = None;
    let mut lit = idle.clone();
    lit.light = true;
    assert_rewritten(&idle, &lit);
}

#[test]
fn the_keepers_label_and_a_ships_name_are_written() {
    let base = Moment::new();
    let mut then = base.clone();
    if let Some(k) = then.view.keeper.as_mut() {
        k.tokens_per_min = 4_200;
    }
    assert_rewritten(&base, &then);
    let mut renamed = base.clone();
    renamed.view.ships[0].name = "api2".into();
    assert_rewritten(&base, &renamed);
}
