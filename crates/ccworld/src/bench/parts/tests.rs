use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ccworld_term::Frame;

use super::{Spent, measure, row};
use crate::bench::each_input;
use crate::bench::scenario::{Fleet, Scenario, Sea};
use crate::bench::schedule::Schedule;
use crate::ui::compose::Composer;
use crate::world::mark::{Mark, Marks, Part};
use crate::world::scene::{Scene, SceneInput};
use crate::world::snowfall::Snow;

fn small() -> Scenario {
    Scenario {
        cols: 136,
        rows: 40,
        fleet: Fleet::Basic,
        sea: Sea::Open,
        schedule: Schedule::Fps5,
        snow: Snow::Normal,
    }
}

/// Marks that are kept in the list returned.
fn kept() -> (Rc<RefCell<Vec<Mark>>>, Marks) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let into = Rc::clone(&seen);
    (seen, Marks::new(move |m| into.borrow_mut().push(m)))
}

/// Three frames of [`small`].
fn frames(composer: &mut Composer) -> Vec<Frame> {
    let mut frames = Vec::new();
    each_input(3, small(), |_, input| {
        frames.push(composer.compose(input, 136, 40));
    });
    frames
}

#[test]
fn every_part_is_marked_once_a_frame_in_order() {
    let (seen, marks) = kept();
    let mut composer = Composer::new();
    composer.set_marks(marks);
    frames(&mut composer);
    let frame = |sea_ran| {
        [
            Mark::Ahead(Part::Encode),
            Mark::Ahead(Part::Fleet),
            Mark::of(sea_ran, Part::Sea),
            Mark::of(sea_ran, Part::Base),
            Mark::Ran(Part::Copy),
            Mark::Ran(Part::Fleet),
            Mark::Ran(Part::Light),
            Mark::Ran(Part::Snow),
            Mark::Ran(Part::Labels),
            Mark::Ran(Part::Encode),
            Mark::Ran(Part::Overlay),
        ]
    };
    // The sea steps in the first frame and not again within the next 400 ms.
    let expected = [frame(true), frame(false), frame(false)].concat();
    assert_eq!(*seen.borrow(), expected);
    // Without the work marked ahead, each part once a frame, in order.
    let reported: Vec<Part> = seen
        .borrow()
        .iter()
        .filter_map(|mark| match *mark {
            Mark::Ran(part) | Mark::Skipped(part) => Some(part),
            Mark::Ahead(_) => None,
        })
        .collect();
    let order = [
        Part::Sea,
        Part::Base,
        Part::Copy,
        Part::Fleet,
        Part::Light,
        Part::Snow,
        Part::Labels,
        Part::Encode,
        Part::Overlay,
    ];
    assert_eq!(reported, [order, order, order].concat());
}

#[test]
fn marks_say_whether_anyone_is_told() {
    assert_eq!(format!("{:?}", Marks::default()), "Marks(false)");
    assert_eq!(format!("{:?}", kept().1), "Marks(true)");
}

#[test]
fn new_ice_rebuilds_the_base_without_repainting_the_sea() {
    let mut scene = Scene::new(1);
    let (seen, mut marks) = kept();
    for (t_ms, ice) in [(0, 0), (200, 1000)] {
        let input = SceneInput {
            t_ms,
            ships: &[],
            spotlight: None,
            alarm: false,
            ice,
        };
        scene.paint_marked(&input, &mut marks);
    }
    let seen = seen.borrow();
    assert_eq!(
        seen[6..8],
        [Mark::Skipped(Part::Sea), Mark::Ran(Part::Base)]
    );
}

#[test]
fn frames_with_marks_are_the_frames_without() {
    let plain = frames(&mut Composer::new());
    let mut composer = Composer::new();
    composer.set_marks(kept().1);
    assert_eq!(frames(&mut composer), plain);
}

/// A clock that is 1000 ns later at every reading.
fn stepping() -> (Rc<Cell<u64>>, super::Clock) {
    let reads = Rc::new(Cell::new(0));
    let count = Rc::clone(&reads);
    let clock = Box::new(move || {
        count.set(count.get() + 1);
        count.get() * 1000
    });
    (reads, clock)
}

#[test]
fn each_part_gets_the_time_up_to_its_mark_and_a_skipped_one_none() {
    let (reads, clock) = stepping();
    let spent = measure(0, 3, small(), clock);
    // Fleet and encoding are marked twice a frame; sea and base ran once.
    let parts = [1, 1, 3, 6, 3, 3, 3, 6, 3, 3].map(|n| n * 1000);
    assert_eq!(
        spent,
        Spent {
            frames: 3,
            parts,
            total: 35_000,
        }
    );
    // One reading starts each frame, and none is made for a skipped part.
    assert_eq!(reads.get(), 3 + 35);
}

#[test]
fn the_warm_up_frames_are_not_counted() {
    let spent = measure(1, 3, small(), stepping().1);
    assert_eq!((spent.frames, spent.total), (2, 22_000));
    assert_eq!(spent.parts[..2], [0, 0]);
}

#[test]
fn the_table_gives_means_and_shares_that_add_up_to_the_whole() {
    let spent = Spent {
        frames: 2,
        parts: [3_000, 0, 0, 0, 0, 0, 0, 0, 0, 4_500],
        total: 9_000,
    };
    let mut out = Vec::new();
    spent.write("here", &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<Vec<&str>> = text
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    assert_eq!(lines.len(), 12);
    assert_eq!(lines[0][..3], ["parts", "·", "here"]);
    assert_eq!(lines[1], ["sky", "and", "sea", "1.5", "33.33%"]);
    assert_eq!(lines[10], ["diff", "2.2", "50.00%"]);
    assert_eq!(lines[11], ["other", "0.7", "16.67%"]);
    let shares: u64 = spent.rows().iter().map(|r| r.share).sum();
    assert_eq!(shares, 10_000);
    let figures = spent.figures("here");
    assert_eq!(figures.len(), 11);
    let of = |i: usize| (figures[i].key, figures[i].value, figures[i].budget);
    assert_eq!(of(9), ("part_diff_us", 2, None));
    assert_eq!(of(10), ("part_other_us", 0, None));
}

#[test]
fn a_row_of_the_matrix_ends_with_the_table_of_its_scenario() {
    let mut out = Vec::new();
    let figures = row(small(), 1, &mut out).unwrap();
    let table = &figures[figures.len() - 11..];
    assert!(table.iter().all(|f| f.scenario == "136x40/basic/open/5fps"));
    assert_eq!(table[9].key, "part_diff_us");
    assert!(table.iter().map(|f| f.value).sum::<u64>() > 0);
    assert!(figures.iter().any(|f| f.key == "bytes_per_frame"));
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("scenario 136x40/basic/open/5fps · "));
    assert!(text.contains("\nparts · 136x40/basic/open/5fps · "));
}
