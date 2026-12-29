//! Tests for the demo: its story, and its loop over fake terminals.

use std::cell::Cell as Clock;
use std::time::Duration;

use ccworld_term::{Cell, Frame, Input, Key, Notification, Terminal};

use super::*;
use crate::app::fake::FakeTerminal;
use crate::app::state::NOBODY_WAITS;
use crate::model::types::Activity;

const NOW: u64 = 1_700_000_000_000;

/// What each ship is at, `t_ms` into the demo, in the order they are listed.
fn story(t_ms: u64) -> Vec<&'static str> {
    fleet(t_ms, NOW)
        .ships
        .iter()
        .map(|s| match s.activity {
            Activity::Working if s.subagents > 0 => "crew",
            Activity::Working => "works",
            Activity::Done { .. } => "done",
            Activity::Blocked { .. } => "asks",
            Activity::Error { .. } => "burns",
            Activity::Anchored { .. } => "rests",
            Activity::Limited { .. } | Activity::CutOff { .. } => "frozen",
            Activity::Background { .. } => "background",
        })
        .collect()
}

#[test]
fn the_story_takes_each_ship_through_its_states_and_back() {
    let start = ["works", "works", "works", "works", "rests"];
    for (at, want) in [
        (0, start),
        (4_000, ["crew", "works", "works", "works", "rests"]),
        (8_000, ["crew", "done", "works", "works", "rests"]),
        (13_000, ["crew", "done", "asks", "works", "rests"]),
        (19_000, ["crew", "done", "asks", "burns", "rests"]),
        (24_000, ["crew", "works", "asks", "burns", "rests"]),
        (29_000, ["crew", "works", "works", "burns", "rests"]),
        (31_000, ["works", "works", "works", "burns", "rests"]),
        (34_000, start),
        (LOOP_MS - 1, start),
        (LOOP_MS + 13_000, ["crew", "done", "asks", "works", "rests"]),
    ] {
        assert_eq!(story(at), want, "at {at}");
    }
}

#[test]
fn the_plan_windows_reset_at_one_time_however_long_the_demo_has_run() {
    let resets = |t_ms| {
        let usage = fleet(t_ms, NOW + t_ms).usage.unwrap();
        let (five, seven) = (usage.five_hour.unwrap(), usage.seven_day.unwrap());
        (
            five.used_pct,
            five.resets_at_s,
            seven.used_pct,
            seven.resets_at_s,
        )
    };
    let now_s = NOW / 1000;
    let want = (31, now_s + 10_800, 44, now_s + 259_200);
    assert_eq!([resets(0), resets(LOOP_MS + 1_234)], [want, want]);
}

#[test]
fn a_state_has_lasted_since_the_story_reached_it() {
    let view = fleet(LOOP_MS + 20_500, NOW);
    let since = |i: usize| view.ships[i].activity.since_ms().unwrap();
    assert_eq!(
        [since(1), since(2), since(3)],
        [NOW - 12_500, NOW - 7_500, NOW - 1_500]
    );
    assert_eq!(view.total, 5);
    assert!(view.hooks_installed);
}

/// A terminal whose waits pass on a clock the test reads, a key cutting one short after
/// 10 ms, and which can stop reading.
struct Timed<'a> {
    fake: FakeTerminal,
    clock: &'a Clock<u64>,
    /// The clock times between which it does not read.
    stalled: (u64, u64),
    /// When each whole frame was presented.
    shown_at: Vec<u64>,
    /// How long each wait for input was asked to be.
    waits: Vec<u64>,
    /// The clock time at which the wall clock steps back, and by how much; once.
    step_back: Option<(u64, u64)>,
}

impl<'a> Timed<'a> {
    fn new(clock: &'a Clock<u64>, size: (u16, u16)) -> Timed<'a> {
        let fake = FakeTerminal {
            size,
            ..FakeTerminal::default()
        };
        Timed {
            fake,
            clock,
            stalled: (0, 0),
            shown_at: Vec::new(),
            waits: Vec::new(),
            step_back: None,
        }
    }
}

impl Terminal for Timed<'_> {
    fn size(&self) -> (u16, u16) {
        self.fake.size
    }
    fn caps(&self) -> ccworld_term::Caps {
        self.fake.caps
    }
    fn poll_input(&mut self, wait: Duration) -> Vec<Input> {
        let waited = u64::try_from(wait.as_millis()).unwrap();
        self.waits.push(waited);
        let inputs = self.fake.poll_input(wait);
        let waited = if inputs.is_empty() {
            waited
        } else {
            waited.min(10)
        };
        self.clock.set(self.clock.get() + waited);
        if let Some((_, by)) = self.step_back.take_if(|(at, _)| self.clock.get() >= *at) {
            self.clock.set(self.clock.get() - by);
        }
        inputs
    }
    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        self.shown_at.push(self.clock.get().saturating_sub(NOW));
        self.fake.present(frame)
    }
    fn present_touched(&mut self, frame: &Frame, cells: &[(u16, u16)]) -> io::Result<()> {
        self.fake.present_touched(frame, cells)
    }
    fn keeping_up(&mut self) -> bool {
        let (from, to) = self.stalled;
        !(from..to).contains(&self.clock.get().saturating_sub(NOW))
    }
    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        self.fake.notify(n)
    }
    fn focus_session(&mut self, pid: u32) {
        self.fake.focus_session(pid);
    }
    fn request_focused(&mut self, pids: &[u32]) {
        self.fake.request_focused(pids);
    }
    fn remote_status(&self) -> Option<String> {
        None
    }
    fn signalled(&self) -> Option<i32> {
        None
    }
}

fn text(frame: &Frame) -> String {
    let mut out = String::new();
    for row in 0..frame.rows() {
        for col in 0..frame.cols() {
            if let Some(Cell::Glyph { ch, .. } | Cell::Scaled { ch, .. }) = frame.get(col, row) {
                out.push(ch);
            }
        }
        out.push('\n');
    }
    out
}

/// Plays `ticks` ticks on a window of `size`, pressing each key of `keys` in turn, one a wait.
fn play(size: (u16, u16), keys: &[Key], ticks: u64) -> (FakeTerminal, Vec<u64>) {
    let clock = Clock::new(NOW);
    let mut term = Timed::new(&clock, size);
    term.fake.inputs = keys.iter().map(|k| vec![Input::Key(*k)]).collect();
    run(&mut term, &|| clock.get(), 0, Some(ticks)).unwrap();
    (term.fake, term.shown_at)
}

#[test]
fn the_picture_says_it_is_a_demo_and_what_to_run_next() {
    let clock = Clock::new(NOW);
    let mut term = Timed::new(&clock, (136, 40));
    // Two hours east: the reset shows as the person's clock will have it.
    run(&mut term, &|| clock.get(), 7_200, Some(2)).unwrap();
    let shown = text(term.fake.frames.last().unwrap());
    // NOW is 22:13:20 UTC, and the five-hour window resets three hours later.
    assert!(
        shown.contains("31%") && shown.contains("resets 03:13"),
        "{shown}"
    );
    assert!(shown.contains(BANNER), "{shown}");
    assert!(shown.contains("recipe-box"), "{shown}");
}

#[test]
fn enter_says_there_is_no_window_and_the_session_screens_say_they_are_not_here() {
    for (key, said) in [
        (Key::Enter, NO_WINDOW),
        (Key::Char('p'), NOT_HERE),
        (Key::Char('n'), NOBODY_WAITS),
        (Key::Char('s'), NOT_HERE),
        (Key::Char('u'), NOT_HERE),
        (Key::Char('w'), NOT_HERE),
        (Key::Char('r'), NOT_HERE),
    ] {
        let (term, _) = play((136, 40), &[key], 2);
        let shown = text(term.frames.last().unwrap());
        assert!(shown.contains(said), "{key:?}: {shown}");
        assert_eq!(term.switches, [] as [u32; 0]);
    }
    // What was said goes after its time.
    let ticks = FLASH_MS / TICK_MS + 2;
    let (term, _) = play((136, 40), &[Key::Enter], ticks);
    assert!(!text(term.frames.last().unwrap()).contains(NO_WINDOW));
}

/// The name of the ship in the panel after `keys`.
fn panel(keys: &[Key]) -> String {
    let clock = Clock::new(NOW);
    let mut term = Timed::new(&clock, (136, 40));
    // Six seconds of empty waits, so that the ships have sailed in when the keys arrive.
    term.fake.inputs = std::iter::repeat_n(vec![], 60)
        .chain(keys.iter().map(|k| vec![Input::Key(*k)]))
        .collect();
    run(&mut term, &|| clock.get(), 0, Some(35)).unwrap();
    let term = term.fake;
    let shown = text(term.frames.last().unwrap());
    let rows: Vec<&str> = shown.lines().collect();
    rows[rows.len() - 3].to_string()
}

#[test]
fn the_selection_moves_by_tab_by_direction_and_to_the_lighthouse() {
    let first = panel(&[]);
    assert!(first.contains("recipe-box"), "{first}");
    assert!(panel(&[Key::Char('L')]).contains("lighthouse"));
    let moved = [Key::Left, Key::Right, Key::Up, Key::Down]
        .iter()
        .any(|k| !panel(&[*k]).contains("recipe-box"));
    assert!(moved);
    // Nothing needs attention yet, so Tab has nowhere to go.
    assert_eq!(panel(&[Key::Tab]), first);
}

#[test]
fn a_key_is_drawn_before_the_next_tick() {
    let clock = Clock::new(NOW);
    let mut term = Timed::new(&clock, (136, 40));
    term.fake.inputs = [vec![], vec![Input::Key(Key::Enter)]].into();
    run(&mut term, &|| clock.get(), 0, Some(2)).unwrap();
    assert_eq!(term.shown_at, [0, 10, 200]);
}

#[test]
fn q_escape_and_control_c_quit_even_in_a_window_too_small() {
    for size in [(136, 40), (80, 24)] {
        for key in [Key::Char('q'), Key::Esc, Key::CtrlC] {
            let (term, _) = play(size, &[key], 50);
            assert_eq!(term.frames.len(), 0, "{key:?} {size:?}");
        }
    }
    // Every other key leaves a small window's message as it was.
    let (term, _) = play((80, 24), &[Key::Enter, Key::Tab], 4);
    assert!(term.frames.len() >= 4);
    let first = &term.frames[0];
    assert!(text(first).contains("window too small"));
    assert!(term.frames.iter().all(|f| f == first));
}

#[test]
fn ticks_fall_a_fifth_of_a_second_apart_and_the_snow_moves_between_them() {
    let (term, shown_at) = play((136, 40), &[], 5);
    assert_eq!(shown_at, [0, 200, 400, 600, 800]);
    assert_eq!(term.touched.len(), 4);
}

#[test]
fn nothing_is_drawn_while_the_terminal_does_not_read() {
    let clock = Clock::new(NOW);
    let mut term = Timed::new(&clock, (136, 40));
    term.stalled = (300, 2_000);
    run(&mut term, &|| clock.get(), 0, Some(12)).unwrap();
    assert_eq!(term.shown_at, [0, 200, 2_000, 2_200]);
    // One snow frame before the stall, and none during it.
    assert_eq!(term.fake.touched.len(), 2);
}

#[test]
fn a_clock_stepped_back_does_not_turn_the_story_back() {
    let mut term = FakeTerminal {
        size: (136, 40),
        ..FakeTerminal::default()
    };
    let mut demo = Demo::new(0);
    for now in [NOW, NOW + 200, NOW - 60_000, NOW - 59_800] {
        demo.tick(&mut term, now).unwrap();
    }
    assert_eq!(demo.anim_ms, 400);
}

#[test]
fn a_resized_window_is_drawn_at_its_new_size() {
    let mut term = FakeTerminal {
        size: (136, 40),
        ..FakeTerminal::default()
    };
    let mut demo = Demo::new(0);
    demo.tick(&mut term, NOW).unwrap();
    term.size = (200, 60);
    demo.tick(&mut term, NOW + 200).unwrap();
    let frame = term.frames.last().unwrap();
    assert_eq!((frame.cols(), frame.rows()), (200, 60));
}

/// A demo `t_ms` into its story that has drawn once on a window of `size`.
fn drawn_at(t_ms: u64, size: (u16, u16)) -> (Demo, FakeTerminal) {
    let mut term = FakeTerminal {
        size,
        ..FakeTerminal::default()
    };
    let mut demo = Demo::new(0);
    demo.anim_ms = t_ms;
    demo.tick(&mut term, NOW).unwrap();
    (demo, term)
}

fn press(demo: &mut Demo, term: &FakeTerminal, key: Key) {
    demo.handle(&Input::Key(key), term.size, NOW);
}

/// The text of the last frame after a tick at `now_ms`.
fn after(demo: &mut Demo, term: &mut FakeTerminal, now_ms: u64) -> String {
    demo.tick(term, now_ms).unwrap();
    text(term.frames.last().unwrap())
}

#[test]
fn n_goes_to_the_next_one_that_needs_you_and_switches_to_nothing() {
    // Twenty seconds in, one ship asks, one burns and one is done.
    let (mut demo, term) = drawn_at(20_000, (136, 40));
    let mut visited = vec![demo.selection.get().unwrap().to_string()];
    for _ in 0..3 {
        press(&mut demo, &term, Key::Char('n'));
        visited.push(demo.selection.get().unwrap().to_string());
    }
    let want = [
        "demo-star-atlas",
        "demo-tide-tables",
        "demo-weather-bot",
        "demo-star-atlas",
    ];
    assert_eq!(visited, want);
    assert_eq!(demo.flash, None);
    assert_eq!(term.switches, [] as [u32; 0]);
}

#[test]
fn the_question_mark_opens_the_legend_and_q_closes_it_without_quitting() {
    let (mut demo, mut term) = drawn_at(20_000, (136, 40));
    let selected = demo.selection.clone();
    for close in [Key::Char('q'), Key::Char('?'), Key::Esc] {
        press(&mut demo, &term, Key::Char('?'));
        let shown = after(&mut demo, &mut term, NOW);
        assert!(shown.contains("What you see"), "{shown}");
        // The porthole's keys are not the demo's.
        assert!(!shown.contains("porthole"), "{shown}");
        // A snow frame would draw over the box, and keys do not reach the map behind it.
        assert!(demo.held.is_none());
        for key in [Key::Tab, Key::Char('n'), Key::Char('p'), Key::Enter] {
            press(&mut demo, &term, key);
        }
        assert_eq!((&demo.selection, demo.flash), (&selected, None));
        press(&mut demo, &term, close);
        assert!(!after(&mut demo, &mut term, NOW).contains("What you see"));
        assert!(!demo.quit, "{close:?}");
        assert!(demo.held.is_some());
    }
}

#[test]
fn control_c_quits_from_the_legend_and_so_does_q_once_the_window_is_too_small() {
    for (key, size) in [(Key::CtrlC, (136, 40)), (Key::Char('q'), (80, 24))] {
        let (mut demo, mut term) = drawn_at(0, (136, 40));
        press(&mut demo, &term, Key::Char('?'));
        term.size = size;
        press(&mut demo, &term, key);
        assert!(demo.quit, "{key:?}");
    }
}

#[test]
fn tab_goes_forwards_through_those_that_need_you_and_back_tab_backwards() {
    let (mut demo, term) = drawn_at(20_000, (136, 40));
    let mut visited = Vec::new();
    for key in [Key::Tab, Key::BackTab, Key::BackTab] {
        press(&mut demo, &term, key);
        visited.push(demo.selection.get().unwrap().to_string());
    }
    let want = ["demo-tide-tables", "demo-star-atlas", "demo-weather-bot"];
    assert_eq!(visited, want);
}

#[test]
fn what_was_said_is_gone_exactly_when_its_time_is_up() {
    let (mut demo, mut term) = drawn_at(0, (136, 40));
    press(&mut demo, &term, Key::Enter);
    assert!(after(&mut demo, &mut term, NOW + FLASH_MS - 1).contains(NO_WINDOW));
    assert!(!after(&mut demo, &mut term, NOW + FLASH_MS).contains(NO_WINDOW));
}

#[test]
fn a_frame_is_held_only_where_a_snow_frame_may_patch_it() {
    let (demo, _) = drawn_at(0, (136, 40));
    assert!(demo.held.is_some());
    let (small, _) = drawn_at(0, (80, 24));
    assert!(small.held.is_none());
    let (mut demo, mut term) = drawn_at(0, (136, 40));
    demo.composer.set_snow(crate::world::snowfall::Snow::Off);
    demo.tick(&mut term, NOW + TICK_MS).unwrap();
    assert!(demo.held.is_none());
}

#[test]
fn a_snow_frame_is_at_the_moment_it_is_drawn() {
    let (mut demo, mut term) = drawn_at(1_000, (136, 40));
    demo.snow_frame(&mut term, NOW + 70).unwrap();
    assert_eq!(demo.snow_ms, 1_070);
}

#[test]
fn a_tick_up_to_a_tick_late_keeps_the_beat_and_a_later_one_starts_it_again() {
    let due = NOW;
    let ran = [due, due + TICK_MS, due + TICK_MS + 1];
    let want = [due + TICK_MS, due + TICK_MS, due + 2 * TICK_MS + 1];
    assert_eq!(ran.map(|now| next_due(due, now)), want);
}

#[test]
fn no_wait_is_longer_than_a_tick_after_the_clock_steps_back() {
    let clock = Clock::new(NOW);
    let mut term = Timed::new(&clock, (136, 40));
    term.step_back = Some((NOW + 300, 60_000));
    run(&mut term, &|| clock.get(), 0, Some(5)).unwrap();
    assert!(term.step_back.is_none());
    let longest = term.waits.iter().max().copied();
    assert_eq!(longest, Some(TICK_MS));
}

#[test]
fn only_a_ship_at_work_has_a_rate_a_turn_and_a_task() {
    // Twenty seconds in, some ships are at work and some are not.
    for ship in fleet(20_000, NOW).ships {
        let working = ship.activity == Activity::Working;
        assert_eq!(
            (
                ship.tokens_per_min > 0,
                ship.turn_started_ms.is_some(),
                ship.doing.is_some()
            ),
            (working, working, working),
            "{}",
            ship.name
        );
    }
}
